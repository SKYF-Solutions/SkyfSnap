//! Zero-dependency native Windows WASAPI Loopback System Audio Capturer (`WasapiLoopbackCapturer`).
//!
//! Captures desktop system audio directly from the default render endpoint in shared loopback mode
//! and converts it cleanly into 16-bit stereo PCM ready for Media Foundation AAC muxing.
//! Gracefully returns `Err` on headless machines with no audio device so video recording never fails.

use skyfsnap_application::error::{AppResult, ApplicationError};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;

pub struct WasapiLoopbackCapturer {
    audio_client: IAudioClient,
    capture_client: IAudioCaptureClient,
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    is_float: bool,
}

impl WasapiLoopbackCapturer {
    /// Open default Windows audio playback device in WASAPI Loopback mode.
    pub fn start_default_loopback() -> AppResult<Self> {
        let err = |msg: String| ApplicationError::Recording(format!("WASAPI: {msg}"));

        // SAFETY: Instantiates COM MMDeviceEnumerator and starts shared loopback capture.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| err(format!("CoCreateInstance MMDeviceEnumerator: {e}")))?;

            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| err(format!("GetDefaultAudioEndpoint: {e}")))?;

            let audio_client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| err(format!("IMMDevice::Activate IAudioClient: {e}")))?;

            let mix_ptr = audio_client
                .GetMixFormat()
                .map_err(|e| err(format!("GetMixFormat: {e}")))?;
            if mix_ptr.is_null() {
                return Err(err("GetMixFormat returned null".to_string()));
            }

            let mix = *mix_ptr;
            let sample_rate = mix.nSamplesPerSec;
            let channels = mix.nChannels.max(1);
            let bits_per_sample = mix.wBitsPerSample;

            // Detect float32 mix format (standard on Windows Vista+ shared WASAPI).
            let is_float = if mix.wFormatTag == WAVE_FORMAT_IEEE_FLOAT {
                true
            } else if mix.wFormatTag == WAVE_FORMAT_EXTENSIBLE_TAG && bits_per_sample == 32 {
                // WAVEFORMATEXTENSIBLE SubFormat GUID starts with 0x00000003 for IEEE_FLOAT.
                let raw = std::slice::from_raw_parts(
                    mix_ptr.cast::<u8>(),
                    std::mem::size_of::<WAVEFORMATEX>() + usize::from(mix.cbSize),
                );
                raw.len() >= 28 && u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]) == 3
            } else {
                false
            };

            let init_res = audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1_000_000, // 100 ms ring buffer
                0,
                mix_ptr,
                None,
            );
            CoTaskMemFree(Some(mix_ptr.cast()));
            init_res.map_err(|e| err(format!("IAudioClient::Initialize: {e}")))?;

            let capture_client: IAudioCaptureClient = audio_client
                .GetService()
                .map_err(|e| err(format!("GetService IAudioCaptureClient: {e}")))?;

            audio_client
                .Start()
                .map_err(|e| err(format!("IAudioClient::Start: {e}")))?;

            Ok(Self {
                audio_client,
                capture_client,
                sample_rate,
                channels,
                bits_per_sample,
                is_float,
            })
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Drains all available WASAPI packets and appends interleaved 16-bit stereo PCM frames into `out`.
    /// Returns the total number of stereo frames appended.
    pub fn drain_pcm16_stereo(&mut self, out: &mut Vec<u8>) -> usize {
        let mut total_frames = 0usize;
        // SAFETY: Reads captured audio packets from active WASAPI loopback client and releases each buffer.
        unsafe {
            loop {
                let Ok(packet_frames) = self.capture_client.GetNextPacketSize() else {
                    break;
                };
                if packet_frames == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if self
                    .capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }

                let frames = num_frames as usize;
                let silent =
                    (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();

                if silent {
                    out.resize(out.len() + frames * 4, 0);
                } else {
                    let ch = usize::from(self.channels);
                    let bps = usize::from(self.bits_per_sample / 8).max(1);
                    let slice = std::slice::from_raw_parts(data_ptr, frames * ch * bps);
                    convert_to_pcm16_stereo(
                        slice,
                        frames,
                        ch,
                        self.bits_per_sample,
                        self.is_float,
                        out,
                    );
                }

                let _ = self.capture_client.ReleaseBuffer(num_frames);
                total_frames += frames;
            }
        }
        total_frames
    }
}

impl Drop for WasapiLoopbackCapturer {
    fn drop(&mut self) {
        // SAFETY: Stops active WASAPI audio client cleanly on teardown.
        let _ = unsafe { self.audio_client.Stop() };
    }
}

fn convert_to_pcm16_stereo(
    src: &[u8],
    frames: usize,
    channels: usize,
    bits_per_sample: u16,
    is_float: bool,
    out: &mut Vec<u8>,
) {
    out.reserve(frames * 4);
    if is_float && bits_per_sample == 32 {
        let stride = channels * 4;
        for f in 0..frames {
            let base = f * stride;
            let l = f32::from_le_bytes([src[base], src[base + 1], src[base + 2], src[base + 3]]);
            let r = if channels >= 2 {
                f32::from_le_bytes([src[base + 4], src[base + 5], src[base + 6], src[base + 7]])
            } else {
                l
            };
            let ls = (l.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let rs = (r.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            out.extend_from_slice(&ls.to_le_bytes());
            out.extend_from_slice(&rs.to_le_bytes());
        }
    } else if bits_per_sample == 16 {
        let stride = channels * 2;
        for f in 0..frames {
            let base = f * stride;
            let ls = i16::from_le_bytes([src[base], src[base + 1]]);
            let rs = if channels >= 2 {
                i16::from_le_bytes([src[base + 2], src[base + 3]])
            } else {
                ls
            };
            out.extend_from_slice(&ls.to_le_bytes());
            out.extend_from_slice(&rs.to_le_bytes());
        }
    } else {
        out.resize(out.len() + frames * 4, 0);
    }
}
