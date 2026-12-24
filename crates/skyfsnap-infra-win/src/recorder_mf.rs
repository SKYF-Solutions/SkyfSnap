//! Native Windows Media Foundation H.264 Hardware Video Recorder (`Win32MediaFoundationRecorder`).
//!
//! Zero FFmpeg bloat (~0 MB external codec):
//! - Uses `IMFSinkWriter` with `MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS` (NVENC / QSV / AMF GPU)
//!   and `MF_MPEG4SINK_MOOV_BEFORE_MDAT` (FastStart MP4 for instant playback in Zalo/Discord/Slack).
//! - Adaptive VFR static-frame skipping: when the captured region is unchanged, duplicate frames
//!   are skipped until visual content changes or a 500ms heartbeat elapses — slashing file size
//!   while keeping crisp UI text.
//! - Also supports `VideoPreset::GifCompact` via injected `GifEncoderPort`.
//! - Floating Light-Mode HiDPI Recording Mini-Bar uses `WDA_EXCLUDEFROMCAPTURE` so the controls
//!   are completely invisible in the recorded video.

use skyfsnap_domain::i18n::tr;
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::recording::{GifEncoderPort, GifFrame, VideoRecorderPort};
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::recording::{RecordingConfig, RecordingSummary, VideoPreset};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    GetDC, InvalidateRect, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFSinkWriter, MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL,
    MFMediaType_Audio, MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_H264,
    MFVideoFormat_RGB32, MFVideoInterlace_Progressive, MFSTARTUP_NOSOCKET,
    MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F9, VK_RETURN, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, DrawIconEx, GetClientRect,
    GetCursorInfo, GetIconInfo, GetMessageW, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, SetTimer, SetWindowDisplayAffinity, SetWindowPos,
    ShowWindow, SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW,
    CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO, IDC_ARROW, MSG, SPI_GETWORKAREA, SWP_NOZORDER,
    SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::audio_wasapi::WasapiLoopbackCapturer;
use crate::configure_window_theme_and_dpi;
use crate::encode_wide;

/// H.264 Main Profile (`eAVEncH264VProfile_Main = 77`) — 100% compatible with Discord/Zalo/Slack/iOS/Web.
const H264_PROFILE_MAIN: u32 = 77;
/// `MF_MPEG4SINK_MOOV_BEFORE_MDAT` GUID (`{275BE262-8425-42F7-8C15-E4108F96D519}`) for FastStart MP4.
const MF_MPEG4SINK_MOOV_BEFORE_MDAT: windows::core::GUID =
    windows::core::GUID::from_u128(0x275be262_8425_42f7_8c15_e4108f96d519);

const CMD_RUNNING: u8 = 0;
const CMD_PAUSED: u8 = 1;
const CMD_STOP: u8 = 2;
const CMD_CANCEL: u8 = 3;

const HUD_W: i32 = 500;
const HUD_H: i32 = 52;
const HUD_TIMER_ID: usize = 77;

pub struct Win32MediaFoundationRecorder {
    gif_encoder: Arc<dyn GifEncoderPort + Send + Sync>,
}

impl Win32MediaFoundationRecorder {
    pub fn new(gif_encoder: Arc<dyn GifEncoderPort + Send + Sync>) -> Self {
        Self { gif_encoder }
    }
}

impl VideoRecorderPort for Win32MediaFoundationRecorder {
    fn record_region_interactive(
        &self,
        region: Rect,
        config: &RecordingConfig,
        output_path: &Path,
    ) -> AppResult<Option<RecordingSummary>> {
        let control = Arc::new(RecordingControl::new());
        let worker_control = Arc::clone(&control);
        let cfg = *config;
        let out_path = output_path.to_path_buf();
        let gif_enc = Arc::clone(&self.gif_encoder);

        // Spawn high-priority capture & hardware encoding thread while the current thread pumps
        // the lightweight floating Mini-Bar HUD (`WDA_EXCLUDEFROMCAPTURE` invisible in video).
        let worker = std::thread::Builder::new()
            .name("skyfsnap-rec-worker".to_string())
            .spawn(move || {
                if cfg.preset == VideoPreset::GifCompact {
                    record_gif_loop(region, &cfg, &out_path, &worker_control, gif_enc.as_ref())
                } else {
                    record_mp4_mf_loop(region, &cfg, &out_path, &worker_control)
                }
            })
            .map_err(|e| ApplicationError::Recording(format!("spawn recorder thread: {e}")))?;

        // Run floating Mini-Bar until user clicks Stop (`Enter`/`F9`) or Cancel (`Esc`).
        let _ = run_recording_hud(region, config.preset, Arc::clone(&control));

        // Ensure worker stops if HUD exited unexpectedly.
        if control.command() == CMD_RUNNING || control.command() == CMD_PAUSED {
            control.set_command(CMD_STOP);
        }

        worker.join().map_err(|_| {
            ApplicationError::Recording("recorder worker thread panicked".to_string())
        })?
    }
}

struct RecordingControl {
    cmd: AtomicU8,
    elapsed_ms: AtomicU64,
    frames_encoded: AtomicU64,
    finished: AtomicBool,
}

impl RecordingControl {
    fn new() -> Self {
        Self {
            cmd: AtomicU8::new(CMD_RUNNING),
            elapsed_ms: AtomicU64::new(0),
            frames_encoded: AtomicU64::new(0),
            finished: AtomicBool::new(false),
        }
    }

    fn command(&self) -> u8 {
        self.cmd.load(Ordering::SeqCst)
    }

    fn set_command(&self, c: u8) {
        self.cmd.store(c, Ordering::SeqCst);
    }
}

/// Deterministic helper used by Layer 4 OS Contract Tests to verify real Windows Media Foundation
/// H.264 MP4 encoding end-to-end without requiring a live display or user interaction.
pub fn encode_synthetic_mp4_for_test(
    output_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u32,
) -> AppResult<u64> {
    let _com = init_com_mta()?;
    let _mf = init_mf()?;

    let bitrate = VideoPreset::ChatMp4.recommended_bitrate(width, height);
    let (writer, stream_idx, _audio_idx) =
        create_h264_sink_writer(output_path, width, height, fps, bitrate, None)?;

    let frame_duration_100ns = 10_000_000i64 / i64::from(fps.max(1));
    let byte_len = (width as usize) * (height as usize) * 4;
    let mut frame_buf = vec![0u8; byte_len];

    for i in 0..frame_count {
        let r = ((i * 15) % 255) as u8;
        let g = (120u8).wrapping_add((i * 7) as u8);
        let b = (220u8).wrapping_sub((i * 11) as u8);
        for px in frame_buf.as_chunks_mut::<4>().0 {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 255;
        }
        let ts = i64::from(i) * frame_duration_100ns;
        write_mf_video_sample(&writer, stream_idx, &frame_buf, ts, frame_duration_100ns)?;
    }

    // SAFETY: Finalizes MP4 container and flushes `moov` header to disk.
    unsafe { writer.Finalize() }
        .map_err(|e| ApplicationError::Recording(format!("IMFSinkWriter::Finalize: {e}")))?;

    let meta = std::fs::metadata(output_path)
        .map_err(|e| ApplicationError::Recording(format!("stat mp4: {e}")))?;
    Ok(meta.len())
}

/// Deterministic helper verifying real Windows Media Foundation H.264 + AAC Audio muxing end-to-end.
pub fn encode_synthetic_mp4_with_audio_for_test(
    output_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u32,
) -> AppResult<u64> {
    let _com = init_com_mta()?;
    let _mf = init_mf()?;

    let sample_rate = 48_000u32;
    let bitrate = VideoPreset::ChatMp4.recommended_bitrate(width, height);
    let (writer, v_stream, a_stream) =
        create_h264_sink_writer(output_path, width, height, fps, bitrate, Some(sample_rate))?;
    let a_stream =
        a_stream.ok_or_else(|| ApplicationError::Recording("AAC stream missing".to_string()))?;

    let frame_dur_100ns = 10_000_000i64 / i64::from(fps.max(1));
    let mut frame_buf = vec![0u8; (width as usize) * (height as usize) * 4];
    let audio_frames_per_video_frame = (sample_rate / fps.max(1)) as usize;
    let mut pcm_buf = vec![0u8; audio_frames_per_video_frame * 4];

    for i in 0..frame_count {
        for px in frame_buf.as_chunks_mut::<4>().0 {
            px[0] = ((i * 9) % 255) as u8;
            px[1] = 160;
            px[2] = 90;
            px[3] = 255;
        }
        for s in 0..audio_frames_per_video_frame {
            let t = (i as usize * audio_frames_per_video_frame + s) as f32 / sample_rate as f32;
            let sample = ((t * 440.0 * std::f32::consts::TAU).sin() * 4000.0) as i16;
            let b = sample.to_le_bytes();
            pcm_buf[s * 4] = b[0];
            pcm_buf[s * 4 + 1] = b[1];
            pcm_buf[s * 4 + 2] = b[0];
            pcm_buf[s * 4 + 3] = b[1];
        }
        let ts = i64::from(i) * frame_dur_100ns;
        write_mf_sample(&writer, v_stream, &frame_buf, ts, frame_dur_100ns)?;
        write_mf_sample(&writer, a_stream, &pcm_buf, ts, frame_dur_100ns)?;
    }

    unsafe { writer.Finalize() }
        .map_err(|e| ApplicationError::Recording(format!("IMFSinkWriter::Finalize: {e}")))?;

    let meta = std::fs::metadata(output_path)
        .map_err(|e| ApplicationError::Recording(format!("stat mp4: {e}")))?;
    Ok(meta.len())
}

fn record_mp4_mf_loop(
    region: Rect,
    config: &RecordingConfig,
    output_path: &Path,
    control: &RecordingControl,
) -> AppResult<Option<RecordingSummary>> {
    let _com = init_com_mta()?;
    let _mf = init_mf()?;

    let width = region.width;
    let height = region.height;
    let fps = config.preset.target_fps();
    let bitrate = config.preset.recommended_bitrate(width, height);

    let mut audio_cap = if config.record_audio {
        WasapiLoopbackCapturer::start_default_loopback()
            .ok()
            .filter(|c| matches!(c.sample_rate(), 44_100 | 48_000))
    } else {
        None
    };
    let audio_sr = audio_cap.as_ref().map(|c| c.sample_rate());

    let (writer, stream_idx, audio_stream_idx) =
        create_h264_sink_writer(output_path, width, height, fps, bitrate, audio_sr)?;
    if audio_stream_idx.is_none() {
        audio_cap = None;
    }

    let mut capturer = ReusableRegionCapturer::new(region, false)?; // bottom-up for MFVideoFormat_RGB32
    let tick_dur = Duration::from_micros(1_000_000 / u64::from(fps.max(1)));
    let default_frame_100ns = 10_000_000i64 / i64::from(fps.max(1));
    let heartbeat_100ns: i64 = 5_000_000; // 500ms heartbeat for static screens

    let mut active_ms_acc: u64 = 0;
    let mut last_tick = Instant::now();
    let mut last_hash: Option<u64> = None;
    let mut last_written_ts_100ns: i64 = -heartbeat_100ns;
    let mut frames_encoded: u64 = 0;
    let mut frames_skipped_static: u64 = 0;
    let mut pcm_scratch: Vec<u8> = Vec::with_capacity(16_384);
    let mut audio_frames_written: u64 = 0;

    loop {
        let cmd = control.command();
        if cmd == CMD_CANCEL {
            drop(writer);
            let _ = std::fs::remove_file(output_path);
            control.finished.store(true, Ordering::SeqCst);
            return Ok(None);
        }
        if cmd == CMD_STOP {
            break;
        }
        if cmd == CMD_PAUSED {
            if let Some(ref mut cap) = audio_cap {
                pcm_scratch.clear();
                let _ = cap.drain_pcm16_stereo(&mut pcm_scratch);
            }
            std::thread::sleep(Duration::from_millis(40));
            last_tick = Instant::now();
            continue;
        }

        let iter_start = Instant::now();
        let delta_ms = iter_start.duration_since(last_tick).as_millis() as u64;
        last_tick = iter_start;
        active_ms_acc += delta_ms;
        control.elapsed_ms.store(active_ms_acc, Ordering::Relaxed);

        let bytes = capturer.capture_frame(config.show_cursor)?;
        let hash = fast_sampled_hash(bytes);
        let ts_100ns = (active_ms_acc as i64) * 10_000;
        let since_last_100ns = ts_100ns - last_written_ts_100ns;

        let changed = last_hash != Some(hash);
        if frames_encoded == 0 || changed || since_last_100ns >= heartbeat_100ns {
            let sample_dur = since_last_100ns.max(default_frame_100ns);
            write_mf_sample(&writer, stream_idx, bytes, ts_100ns, sample_dur)?;
            last_hash = Some(hash);
            last_written_ts_100ns = ts_100ns;
            frames_encoded += 1;
            control
                .frames_encoded
                .store(frames_encoded, Ordering::Relaxed);
        } else {
            frames_skipped_static += 1;
        }

        if let (Some(ref mut cap), Some(a_idx)) = (audio_cap.as_mut(), audio_stream_idx) {
            pcm_scratch.clear();
            let nf = cap.drain_pcm16_stereo(&mut pcm_scratch) as u64;
            if nf > 0 {
                let sr = u64::from(cap.sample_rate().max(1));
                let a_ts = ((audio_frames_written * 10_000_000) / sr) as i64;
                let a_dur = ((nf * 10_000_000) / sr).max(1) as i64;
                let _ = write_mf_sample(&writer, a_idx, &pcm_scratch, a_ts, a_dur);
                audio_frames_written += nf;
            }
        }

        let spent = iter_start.elapsed();
        if spent < tick_dur {
            std::thread::sleep(tick_dur - spent);
        }
    }

    if frames_encoded == 0 {
        let bytes = capturer.capture_frame(config.show_cursor)?;
        let _ = write_mf_sample(&writer, stream_idx, bytes, 0, default_frame_100ns);
        frames_encoded = 1;
    }

    // SAFETY: Finalizes MP4 file header and flushes hardware encoder buffers.
    unsafe { writer.Finalize() }
        .map_err(|e| ApplicationError::Recording(format!("IMFSinkWriter::Finalize: {e}")))?;

    control.finished.store(true, Ordering::SeqCst);
    let file_bytes = std::fs::metadata(output_path).map_or(0, |m| m.len());

    Ok(Some(RecordingSummary {
        output_path: output_path.to_path_buf(),
        region,
        duration_ms: active_ms_acc.max(100),
        file_bytes,
        frames_encoded,
        frames_skipped_static,
    }))
}

fn record_gif_loop(
    region: Rect,
    config: &RecordingConfig,
    output_path: &Path,
    control: &RecordingControl,
    gif_encoder: &dyn GifEncoderPort,
) -> AppResult<Option<RecordingSummary>> {
    let fps = config.preset.target_fps();
    let tick_dur = Duration::from_micros(1_000_000 / u64::from(fps.max(1)));
    let base_delay_cs = (100 / fps.max(1)).max(4) as u16;

    let mut capturer = ReusableRegionCapturer::new(region, true)?; // top-down for PixelBuffer
    let mut frames: Vec<GifFrame> = Vec::with_capacity(120);
    let mut active_ms_acc: u64 = 0;
    let mut last_tick = Instant::now();
    let mut last_hash: Option<u64> = None;
    let mut frames_skipped_static: u64 = 0;

    loop {
        let cmd = control.command();
        if cmd == CMD_CANCEL {
            control.finished.store(true, Ordering::SeqCst);
            return Ok(None);
        }
        if cmd == CMD_STOP {
            break;
        }
        if cmd == CMD_PAUSED {
            std::thread::sleep(Duration::from_millis(40));
            last_tick = Instant::now();
            continue;
        }

        let iter_start = Instant::now();
        active_ms_acc += iter_start.duration_since(last_tick).as_millis() as u64;
        last_tick = iter_start;
        control.elapsed_ms.store(active_ms_acc, Ordering::Relaxed);

        let bytes = capturer.capture_frame(config.show_cursor)?;
        let hash = fast_sampled_hash(bytes);

        if last_hash == Some(hash) {
            if let Some(prev) = frames.last_mut() {
                prev.delay_cs = prev.delay_cs.saturating_add(base_delay_cs).min(300);
                frames_skipped_static += 1;
            }
        } else {
            let img = PixelBuffer::from_bgra(
                region.width,
                region.height,
                region.width * 4,
                bytes.to_vec(),
            )?;
            frames.push(GifFrame {
                image: img,
                delay_cs: base_delay_cs,
            });
            last_hash = Some(hash);
            control
                .frames_encoded
                .store(frames.len() as u64, Ordering::Relaxed);
        }

        // Safety cap to prevent unbounded RAM if user forgets GIF recording running for minutes.
        if frames.len() >= 450 {
            break;
        }

        let spent = iter_start.elapsed();
        if spent < tick_dur {
            std::thread::sleep(tick_dur - spent);
        }
    }

    if frames.is_empty() {
        return Ok(None);
    }

    let gif_bytes = gif_encoder.encode_gif(&frames)?;
    let frames_encoded = frames.len() as u64;
    drop(frames);

    std::fs::write(output_path, &gif_bytes)
        .map_err(|e| ApplicationError::Storage(format!("write GIF failed: {e}")))?;

    control.finished.store(true, Ordering::SeqCst);
    Ok(Some(RecordingSummary {
        output_path: output_path.to_path_buf(),
        region,
        duration_ms: active_ms_acc.max(100),
        file_bytes: gif_bytes.len() as u64,
        frames_encoded,
        frames_skipped_static,
    }))
}

fn create_h264_sink_writer(
    output_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    audio_sample_rate: Option<u32>,
) -> AppResult<(IMFSinkWriter, u32, Option<u32>)> {
    let err = |msg: String| ApplicationError::Recording(msg);
    let url_wide = encode_wide(&output_path.to_string_lossy());

    let mut attrs: Option<IMFAttributes> = None;
    // SAFETY: Allocates MF attributes enabling hardware GPU encoding and FastStart MP4 layout.
    unsafe { MFCreateAttributes(&mut attrs, 4) }
        .map_err(|e| err(format!("MFCreateAttributes: {e}")))?;
    let attrs = attrs.ok_or_else(|| err("MFCreateAttributes returned null".to_string()))?;

    unsafe {
        let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
        let _ = attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1);
        let _ = attrs.SetUINT32(&MF_MPEG4SINK_MOOV_BEFORE_MDAT, 1);
    }

    // SAFETY: Creates MP4 Sink Writer targeting `output_path`.
    let writer = unsafe { MFCreateSinkWriterFromURL(PCWSTR(url_wide.as_ptr()), None, &attrs) }
        .map_err(|e| err(format!("MFCreateSinkWriterFromURL: {e}")))?;

    let frame_size = pack_u32_pair(width, height);
    let frame_rate = pack_u32_pair(fps.max(1), 1);
    let aspect_ratio = pack_u32_pair(1, 1);

    // 1. Configure Output Stream (H.264 Main Profile, Progressive)
    let out_type =
        unsafe { MFCreateMediaType() }.map_err(|e| err(format!("MFCreateMediaType out: {e}")))?;
    unsafe {
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| err(format!("out major: {e}")))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
            .map_err(|e| err(format!("out subtype: {e}")))?;
        out_type
            .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
            .map_err(|e| err(format!("out bitrate: {e}")))?;
        out_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| err(format!("out interlace: {e}")))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_SIZE, frame_size)
            .map_err(|e| err(format!("out size: {e}")))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_RATE, frame_rate)
            .map_err(|e| err(format!("out fps: {e}")))?;
        out_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, aspect_ratio)
            .map_err(|e| err(format!("out par: {e}")))?;
        let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, H264_PROFILE_MAIN);
    }

    let stream_idx =
        unsafe { writer.AddStream(&out_type) }.map_err(|e| err(format!("AddStream H264: {e}")))?;

    // 2. Configure Input Stream (RGB32 / BGRA bottom-up, Media Foundation handles YUV420p conversion)
    let in_type =
        unsafe { MFCreateMediaType() }.map_err(|e| err(format!("MFCreateMediaType in: {e}")))?;
    unsafe {
        in_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| err(format!("in major: {e}")))?;
        in_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| err(format!("in subtype: {e}")))?;
        in_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| err(format!("in interlace: {e}")))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_SIZE, frame_size)
            .map_err(|e| err(format!("in size: {e}")))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_RATE, frame_rate)
            .map_err(|e| err(format!("in fps: {e}")))?;
        in_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, aspect_ratio)
            .map_err(|e| err(format!("in par: {e}")))?;
    }

    unsafe { writer.SetInputMediaType(stream_idx, &in_type, None) }
        .map_err(|e| err(format!("SetInputMediaType RGB32: {e}")))?;

    let audio_stream_idx = if let Some(sr) = audio_sample_rate {
        try_add_aac_audio_stream(&writer, sr).ok()
    } else {
        None
    };

    unsafe { writer.BeginWriting() }.map_err(|e| err(format!("BeginWriting: {e}")))?;

    Ok((writer, stream_idx, audio_stream_idx))
}

fn try_add_aac_audio_stream(writer: &IMFSinkWriter, sample_rate: u32) -> AppResult<u32> {
    let err = |msg: String| ApplicationError::Recording(msg);
    unsafe {
        let out_a = MFCreateMediaType().map_err(|e| err(format!("MFCreateMediaType aac: {e}")))?;
        out_a
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| err(e.to_string()))?;
        out_a
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
            .map_err(|e| err(e.to_string()))?;
        out_a
            .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
            .map_err(|e| err(e.to_string()))?;
        out_a
            .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate)
            .map_err(|e| err(e.to_string()))?;
        out_a
            .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
            .map_err(|e| err(e.to_string()))?;
        out_a
            .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)
            .map_err(|e| err(e.to_string()))?;

        let a_idx = writer
            .AddStream(&out_a)
            .map_err(|e| err(format!("AddStream AAC: {e}")))?;

        let in_a = MFCreateMediaType().map_err(|e| err(format!("MFCreateMediaType pcm: {e}")))?;
        in_a.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)
            .map_err(|e| err(e.to_string()))?;
        in_a.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, sample_rate * 4)
            .map_err(|e| err(e.to_string()))?;

        writer
            .SetInputMediaType(a_idx, &in_a, None)
            .map_err(|e| err(format!("SetInputMediaType PCM: {e}")))?;
        Ok(a_idx)
    }
}

fn write_mf_sample(
    writer: &IMFSinkWriter,
    stream_idx: u32,
    payload: &[u8],
    timestamp_100ns: i64,
    duration_100ns: i64,
) -> AppResult<()> {
    let err = |msg: String| ApplicationError::Recording(msg);
    let len = payload.len() as u32;

    // SAFETY: Allocates MF memory buffer, copies sample bytes, attaches to sample, and writes.
    unsafe {
        let buffer =
            MFCreateMemoryBuffer(len).map_err(|e| err(format!("MFCreateMemoryBuffer: {e}")))?;
        let mut dst: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut dst, None, None)
            .map_err(|e| err(format!("IMFMediaBuffer::Lock: {e}")))?;
        std::ptr::copy_nonoverlapping(payload.as_ptr(), dst, payload.len());
        let _ = buffer.Unlock();
        buffer
            .SetCurrentLength(len)
            .map_err(|e| err(format!("SetCurrentLength: {e}")))?;

        let sample = MFCreateSample().map_err(|e| err(format!("MFCreateSample: {e}")))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| err(format!("AddBuffer: {e}")))?;
        sample
            .SetSampleTime(timestamp_100ns)
            .map_err(|e| err(format!("SetSampleTime: {e}")))?;
        sample
            .SetSampleDuration(duration_100ns)
            .map_err(|e| err(format!("SetSampleDuration: {e}")))?;

        writer
            .WriteSample(stream_idx, &sample)
            .map_err(|e| err(format!("WriteSample: {e}")))?;
    }
    Ok(())
}

fn write_mf_video_sample(
    writer: &IMFSinkWriter,
    stream_idx: u32,
    pixels: &[u8],
    timestamp_100ns: i64,
    duration_100ns: i64,
) -> AppResult<()> {
    write_mf_sample(writer, stream_idx, pixels, timestamp_100ns, duration_100ns)
}

#[inline]
const fn pack_u32_pair(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | (low as u64)
}

/// Fast sampled FNV-1a hash (< 0.15ms on 1080p) to detect unchanged static desktop frames for Adaptive VFR.
fn fast_sampled_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0usize;
    let step = 64usize;
    while i + 8 <= bytes.len() {
        let word = u64::from_ne_bytes([
            bytes[i],
            bytes[i + 1],
            bytes[i + 2],
            bytes[i + 3],
            bytes[i + 4],
            bytes[i + 5],
            bytes[i + 6],
            bytes[i + 7],
        ]);
        hash ^= word;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        i += step;
    }
    hash
}

/// Zero-allocation reusable GDI region capturer (keeps one DIB buffer alive for the whole recording).
struct ReusableRegionCapturer {
    region: Rect,
    screen_dc: HDC,
    mem_dc: HDC,
    hbmp: windows::Win32::Graphics::Gdi::HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    byte_len: usize,
}

impl ReusableRegionCapturer {
    fn new(region: Rect, top_down: bool) -> AppResult<Self> {
        let err = |msg: String| ApplicationError::Recording(msg);
        unsafe {
            let screen_dc = GetDC(HWND::default());
            if screen_dc.is_invalid() {
                return Err(err("GetDC(NULL) failed".to_string()));
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_invalid() {
                ReleaseDC(HWND::default(), screen_dc);
                return Err(err("CreateCompatibleDC failed".to_string()));
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: region.width as i32,
                    biHeight: if top_down {
                        -(region.height as i32)
                    } else {
                        region.height as i32
                    },
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let hbmp = match CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    ReleaseDC(HWND::default(), screen_dc);
                    return Err(err(format!("CreateDIBSection: {e}")));
                }
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(hbmp.0));
                let _ = DeleteDC(mem_dc);
                ReleaseDC(HWND::default(), screen_dc);
                return Err(err("CreateDIBSection null bits".to_string()));
            }

            let old_obj = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
            let byte_len = (region.width as usize) * (region.height as usize) * 4;
            Ok(Self {
                region,
                screen_dc,
                mem_dc,
                hbmp,
                old_obj,
                bits: bits.cast::<u8>(),
                byte_len,
            })
        }
    }

    fn capture_frame(&mut self, draw_cursor: bool) -> AppResult<&[u8]> {
        unsafe {
            BitBlt(
                self.mem_dc,
                0,
                0,
                self.region.width as i32,
                self.region.height as i32,
                self.screen_dc,
                self.region.x,
                self.region.y,
                SRCCOPY,
            )
            .map_err(|e| ApplicationError::Recording(format!("BitBlt frame: {e}")))?;

            if draw_cursor {
                draw_system_cursor_on_dc(self.mem_dc, self.region);
            }

            Ok(std::slice::from_raw_parts(self.bits, self.byte_len))
        }
    }
}

impl Drop for ReusableRegionCapturer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
            let _ = DeleteDC(self.mem_dc);
            ReleaseDC(HWND::default(), self.screen_dc);
        }
    }
}

unsafe fn draw_system_cursor_on_dc(dc: HDC, region: Rect) {
    let mut ci = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetCursorInfo(&mut ci) }.is_ok() && (ci.flags.0 & CURSOR_SHOWING.0) != 0 {
        let mut info = ICONINFO::default();
        let (hx, hy) = if unsafe { GetIconInfo(ci.hCursor, &mut info) }.is_ok() {
            if !info.hbmColor.is_invalid() {
                let _ = unsafe { DeleteObject(HGDIOBJ(info.hbmColor.0)) };
            }
            if !info.hbmMask.is_invalid() {
                let _ = unsafe { DeleteObject(HGDIOBJ(info.hbmMask.0)) };
            }
            (info.xHotspot as i32, info.yHotspot as i32)
        } else {
            (0, 0)
        };
        let cx = ci.ptScreenPos.x - region.x - hx;
        let cy = ci.ptScreenPos.y - region.y - hy;
        let _ = unsafe { DrawIconEx(dc, cx, cy, ci.hCursor, 0, 0, 0, None, DI_NORMAL) };
    }
}

// ============================================================================
// Floating Light-Mode Recording Mini-Bar HUD (`WDA_EXCLUDEFROMCAPTURE`)
// ============================================================================

struct HudGfx {
    rt: ID2D1HwndRenderTarget,
    font_bold: IDWriteTextFormat,
    font_btn: IDWriteTextFormat,
}

struct HudState {
    preset: VideoPreset,
    region: Rect,
    control: Arc<RecordingControl>,
    dpi_scale: f32,
    client_w: f32,
    client_h: f32,
    gfx: HudGfx,
}

thread_local! {
    static HUD_PTR: RefCell<Option<*mut HudState>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HudHit {
    PauseResume,
    StopCopy,
    Cancel,
}

fn hud_buttons(cw: f32) -> [(D2D_RECT_F, HudHit); 3] {
    let cancel_r = D2D_RECT_F {
        left: cw - 70.0,
        top: 9.0,
        right: cw - 10.0,
        bottom: 43.0,
    };
    let stop_r = D2D_RECT_F {
        left: cancel_r.left - 114.0,
        top: 9.0,
        right: cancel_r.left - 6.0,
        bottom: 43.0,
    };
    let pause_r = D2D_RECT_F {
        left: stop_r.left - 86.0,
        top: 9.0,
        right: stop_r.left - 6.0,
        bottom: 43.0,
    };
    [
        (pause_r, HudHit::PauseResume),
        (stop_r, HudHit::StopCopy),
        (cancel_r, HudHit::Cancel),
    ]
}

fn run_recording_hud(
    region: Rect,
    preset: VideoPreset,
    control: Arc<RecordingControl>,
) -> AppResult<()> {
    let class_name = format!(
        "skyfSnap_RecHud_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("skyfSnap Recording");

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(hud_wnd_proc),
        hInstance: hinstance,
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Ok(());
    }
    let _class_guard = ClassGuard {
        class_wide: class_wide.clone(),
        hinstance,
    };

    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };

    let init_x =
        (region.x + (region.width as i32 - HUD_W) / 2).clamp(work.left + 8, work.right - HUD_W - 8);
    let init_y = if region.bottom() + HUD_H + 14 <= work.bottom {
        region.bottom() + 10
    } else if region.y - HUD_H - 14 >= work.top {
        region.y - HUD_H - 10
    } else {
        work.bottom - HUD_H - 16
    };

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_POPUP,
            init_x,
            init_y,
            HUD_W,
            HUD_H,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateWindowExW HUD: {e}")))?;

    // CRITICAL: Exclude HUD mini-bar from screen capture so it NEVER appears inside the recorded video!
    let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };

    let dpi = configure_window_theme_and_dpi(hwnd, false);
    let dpi_scale = dpi / 96.0;
    let phys_w = ((HUD_W as f32) * dpi_scale).round() as i32;
    let phys_h = ((HUD_H as f32) * dpi_scale).round() as i32;
    let hx = (region.x + (region.width as i32 - phys_w) / 2)
        .clamp(work.left + 8, (work.right - phys_w - 8).max(work.left));
    let hy = if region.bottom() + phys_h + 14 <= work.bottom {
        region.bottom() + 10
    } else if region.y - phys_h - 14 >= work.top {
        region.y - phys_h - 10
    } else {
        work.bottom - phys_h - 16
    };
    let _ = unsafe { SetWindowPos(hwnd, None, hx, hy, phys_w, phys_h, SWP_NOZORDER) };

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let cw = (client.right - client.left).max(1) as u32;
    let ch = (client.bottom - client.top).max(1) as u32;

    let gfx = create_hud_gfx(hwnd, cw, ch, dpi)?;
    let mut state = HudState {
        preset,
        region,
        control,
        dpi_scale,
        client_w: cw as f32 / dpi_scale,
        client_h: ch as f32 / dpi_scale,
        gfx,
    };

    HUD_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut HudState));
    let _slot_guard = HudSlotGuard;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
        let _ = SetTimer(hwnd, HUD_TIMER_ID, 250, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn create_hud_gfx(hwnd: HWND, w: u32, h: u32, dpi: f32) -> AppResult<HudGfx> {
    let err = |msg: String| ApplicationError::Overlay(msg);
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err(format!("D2D1CreateFactory HUD: {e}")))?;
    let rt = unsafe {
        factory.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            },
        )
    }
    .map_err(|e| err(format!("CreateHwndRenderTarget HUD: {e}")))?;

    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err(format!("DWriteCreateFactory HUD: {e}")))?;

    let font_bold = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            13.5,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err(format!("CreateTextFormat HUD: {e}")))?;

    // One line only; the label must fit even at 3840×2160.
    let _ = unsafe { font_bold.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) };

    let font_btn = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.5,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err(format!("CreateTextFormat HUD btn: {e}")))?;
    let _ = unsafe { font_btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };

    Ok(HudGfx {
        rt,
        font_bold,
        font_btn,
    })
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = HUD_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true,
            WM_TIMER if wparam.0 == HUD_TIMER_ID => {
                if state.control.finished.load(Ordering::SeqCst) {
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else {
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
                for (r, hit) in hud_buttons(state.client_w) {
                    if x >= r.left && x <= r.right && y >= r.top && y <= r.bottom {
                        match hit {
                            HudHit::PauseResume => {
                                let cur = state.control.command();
                                if cur == CMD_RUNNING {
                                    state.control.set_command(CMD_PAUSED);
                                } else if cur == CMD_PAUSED {
                                    state.control.set_command(CMD_RUNNING);
                                }
                                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                            }
                            HudHit::StopCopy => {
                                state.control.set_command(CMD_STOP);
                                let _ = unsafe { DestroyWindow(hwnd) };
                            }
                            HudHit::Cancel => {
                                state.control.set_command(CMD_CANCEL);
                                let _ = unsafe { DestroyWindow(hwnd) };
                            }
                        }
                        break;
                    }
                }
                true
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if vk == VK_ESCAPE.0 {
                    state.control.set_command(CMD_CANCEL);
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else if vk == VK_RETURN.0 || vk == VK_F9.0 {
                    state.control.set_command(CMD_STOP);
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else if vk == VK_SPACE.0 {
                    let cur = state.control.command();
                    state.control.set_command(if cur == CMD_RUNNING {
                        CMD_PAUSED
                    } else {
                        CMD_RUNNING
                    });
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    paint_hud(state);
                    let _ = EndPaint(hwnd, &ps);
                }
                true
            }
            WM_CLOSE => {
                state.control.set_command(CMD_STOP);
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_DESTROY => {
                let _ = unsafe { KillTimer(hwnd, HUD_TIMER_ID) };
                unsafe { PostQuitMessage(0) };
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

unsafe fn paint_hud(state: &HudState) {
    let rt = &state.gfx.rt;
    let cw = state.client_w;
    let ch = state.client_h;
    let paused = state.control.command() == CMD_PAUSED;
    let elapsed_secs = state.control.elapsed_ms.load(Ordering::Relaxed) / 1000;
    let mm = elapsed_secs / 60;
    let ss = elapsed_secs % 60;

    let bg = hud_brush(rt, 1.0, 1.0, 1.0, 1.0);
    let border = hud_brush(rt, 0.80, 0.85, 0.91, 1.0);
    let red = hud_brush(rt, 0.90, 0.22, 0.27, 1.0);
    let amber = hud_brush(rt, 0.96, 0.62, 0.04, 1.0);
    let btn_idle = hud_brush(rt, 0.92, 0.94, 0.97, 1.0);
    let dark_txt = hud_brush(rt, 0.09, 0.13, 0.20, 1.0);
    let white = hud_brush(rt, 1.0, 1.0, 1.0, 1.0);

    unsafe {
        rt.BeginDraw();
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: cw,
                bottom: ch,
            },
            &bg,
        );
        rt.DrawRectangle(
            &D2D_RECT_F {
                left: 1.0,
                top: 1.0,
                right: cw - 1.0,
                bottom: ch - 1.0,
            },
            &border,
            1.5,
            None,
        );

        // Recording indicator dot
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: 20.0,
                    y: ch * 0.5,
                },
                radiusX: 6.0,
                radiusY: 6.0,
            },
            if paused { &amber } else { &red },
        );

        let tag = if state.preset == VideoPreset::GifCompact {
            "GIF"
        } else {
            "MP4"
        };
        let label = format!(
            "{mm:02}:{ss:02}  •  {tag}  ({}×{})",
            state.region.width, state.region.height
        );
        draw_hud_text(
            rt,
            &state.gfx.font_bold,
            &dark_txt,
            &label,
            D2D_RECT_F {
                left: 34.0,
                top: 16.0,
                right: cw - 274.0,
                bottom: ch - 6.0,
            },
        );

        for (r, hit) in hud_buttons(cw) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 6.0,
                radiusY: 6.0,
            };
            match hit {
                HudHit::PauseResume => {
                    rt.FillRoundedRectangle(&rr, &btn_idle);
                    draw_hud_text(
                        rt,
                        &state.gfx.font_btn,
                        &dark_txt,
                        if paused {
                            tr("Tiếp", "Resume")
                        } else {
                            tr("Tạm dừng", tr("Pause", "Pause"))
                        },
                        D2D_RECT_F {
                            left: r.left,
                            top: r.top + 8.0,
                            right: r.right,
                            bottom: r.bottom,
                        },
                    );
                }
                HudHit::StopCopy => {
                    rt.FillRoundedRectangle(&rr, &red);
                    draw_hud_text(
                        rt,
                        &state.gfx.font_btn,
                        &white,
                        tr("Dừng & Copy", "Stop & copy"),
                        D2D_RECT_F {
                            left: r.left,
                            top: r.top + 8.0,
                            right: r.right,
                            bottom: r.bottom,
                        },
                    );
                }
                HudHit::Cancel => {
                    rt.FillRoundedRectangle(&rr, &btn_idle);
                    draw_hud_text(
                        rt,
                        &state.gfx.font_btn,
                        &dark_txt,
                        tr("Hủy", "Cancel"),
                        D2D_RECT_F {
                            left: r.left,
                            top: r.top + 8.0,
                            right: r.right,
                            bottom: r.bottom,
                        },
                    );
                }
            }
        }

        let _ = rt.EndDraw(None, None);
    }
}

fn hud_brush(rt: &ID2D1RenderTarget, r: f32, g: f32, b: f32, a: f32) -> ID2D1SolidColorBrush {
    unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
        .expect("HUD D2D brush failed")
}

unsafe fn draw_hud_text(
    rt: &ID2D1RenderTarget,
    font: &IDWriteTextFormat,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    rect: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            font,
            &rect,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn init_com_mta() -> AppResult<Option<ComGuard>> {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if hr.is_ok() {
        Ok(Some(ComGuard))
    } else {
        Ok(None)
    }
}

struct MfGuard;
impl Drop for MfGuard {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

fn init_mf() -> AppResult<MfGuard> {
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }
        .map_err(|e| ApplicationError::Recording(format!("MFStartup failed: {e}")))?;
    Ok(MfGuard)
}

struct HudSlotGuard;
impl Drop for HudSlotGuard {
    fn drop(&mut self) {
        HUD_PTR.with(|slot| *slot.borrow_mut() = None);
    }
}

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}
