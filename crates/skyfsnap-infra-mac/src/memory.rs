//! macOS memory trimmer stub (reclaims autorelease pools in AppKit frames in M1+).

use skyfsnap_application::ports::system::MemoryTrimmerPort;

#[derive(Default)]
pub struct MacOsMemoryTrimmer;

impl MacOsMemoryTrimmer {
    pub fn new() -> Self {
        Self
    }
}

impl MemoryTrimmerPort for MacOsMemoryTrimmer {
    fn trim_working_set(&self) {
        // macOS compresses idle pages automatically; M1 will wrap capture frames in objc2 autoreleasepool.
    }
}
