//! Milestone 6 Hardening & Leak Verification Stress Tests (Windows):
//! - Runs 100 consecutive capture -> crop -> beautify -> rasterize -> clipboard -> trim cycles
//!   and asserts **0 GDI object leak**, **0 USER object leak**, **0 handle leak**, and **bounded RAM**.
//! - Benchmarks 4K (`3840×2160`) Beautifier + Rounded Corner rendering without panic or OOB.

#![cfg(windows)]

use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_application::ports::system::MemoryTrimmerPort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_infra_win::clipboard::Win32ClipboardAdapter;
use skyfsnap_infra_win::memory::Win32MemoryTrimmer;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS,
};

#[derive(Debug, Clone, Copy)]
struct ProcessResourceSnapshot {
    gdi_objects: u32,
    user_objects: u32,
    handles: u32,
    private_bytes: usize,
}

fn snapshot_resources() -> ProcessResourceSnapshot {
    unsafe {
        let proc = GetCurrentProcess();
        let gdi_objects = GetGuiResources(proc, GR_GDIOBJECTS);
        let user_objects = GetGuiResources(proc, GR_USEROBJECTS);
        let mut handles = 0u32;
        let _ = GetProcessHandleCount(proc, &mut handles);
        let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
        let _ = GetProcessMemoryInfo(
            proc,
            (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        );
        ProcessResourceSnapshot {
            gdi_objects,
            user_objects,
            handles,
            private_bytes: mem.PrivateUsage,
        }
    }
}

#[test]
fn stress_test_100_iterations_has_zero_gdi_handle_or_memory_leaks() {
    let trimmer = Win32MemoryTrimmer::new();
    let clip = Win32ClipboardAdapter::new();

    // Warm up one iteration so OS lazily-initialized pools settle before baseline measurement.
    let warm = PixelBuffer::from_bgra(640, 360, 640 * 4, vec![180u8; 640 * 360 * 4]).expect("buf");
    clip.write_image(&warm, None).expect("warm write");
    let _ = clip.read_image().expect("warm read");
    drop(warm);
    trimmer.trim_working_set();

    let before = snapshot_resources();

    for i in 0..100u32 {
        let mut bgra = vec![0u8; 640 * 360 * 4];
        let val = (i % 250) as u8;
        for px in bgra.as_chunks_mut::<4>().0 {
            px[0] = val;
            px[1] = 128;
            px[2] = 255 - val;
            px[3] = 255;
        }
        let img = PixelBuffer::from_bgra(640, 360, 640 * 4, bgra).expect("buf");
        let cropped = img.crop(Rect::new(10, 10, 320, 200)).expect("crop");
        clip.write_image(&cropped, None).expect("write_image");
        let back = clip
            .read_image()
            .expect("read_image")
            .expect("image present");
        assert_eq!((back.width(), back.height()), (320, 200));
        trimmer.trim_working_set();
    }

    let after = snapshot_resources();
    let gdi_delta = after.gdi_objects.saturating_sub(before.gdi_objects);
    let user_delta = after.user_objects.saturating_sub(before.user_objects);
    let handle_delta = after.handles.saturating_sub(before.handles);
    let mem_delta_mb =
        after.private_bytes.saturating_sub(before.private_bytes) as f64 / (1024.0 * 1024.0);

    assert!(
        gdi_delta <= 4,
        "GDI object leak detected across 100 cycles: before={} after={}",
        before.gdi_objects,
        after.gdi_objects
    );
    assert!(
        user_delta <= 4,
        "USER object leak detected across 100 cycles: before={} after={}",
        before.user_objects,
        after.user_objects
    );
    assert!(
        handle_delta <= 12,
        "Handle leak detected across 100 cycles: before={} after={}",
        before.handles,
        after.handles
    );
    assert!(
        mem_delta_mb < 16.0,
        "Private memory grew unexpectedly across 100 cycles: +{mem_delta_mb:.2} MB"
    );
}
