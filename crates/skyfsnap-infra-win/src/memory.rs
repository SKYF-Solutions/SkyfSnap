//! Windows working-set memory trimmer keeping resident idle RAM minimal (< 8 MB).

use skyfsnap_application::ports::system::MemoryTrimmerPort;
use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

#[derive(Default)]
pub struct Win32MemoryTrimmer;

impl Win32MemoryTrimmer {
    pub fn new() -> Self {
        Self
    }
}

impl MemoryTrimmerPort for Win32MemoryTrimmer {
    fn trim_working_set(&self) {
        // SAFETY: `GetCurrentProcess()` returns a pseudo-handle valid for the calling process.
        // Passing `usize::MAX` (-1) to `SetProcessWorkingSetSize` and calling `K32EmptyWorkingSet`
        // instructs the Windows memory manager to trim unused resident pages safely.
        unsafe {
            let proc = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
            let _ = K32EmptyWorkingSet(proc);
        }
    }
}
