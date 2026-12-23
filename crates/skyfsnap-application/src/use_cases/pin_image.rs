//! Use Case: Pin an image directly to screen (Always-on-Top + Ghost Click-Through),
//! either from the Preview Editor or directly from the OS Clipboard (`Ctrl+Shift+T`).

use skyfsnap_domain::image::PixelBuffer;

use crate::error::AppResult;
use crate::ports::capture::ClipboardPort;
use crate::ports::system::MemoryTrimmerPort;
use crate::ports::utilities::PinWindowPort;

pub struct PinImageUseCase<'a, Clip, Pin, Mem>
where
    Clip: ClipboardPort,
    Pin: PinWindowPort,
    Mem: MemoryTrimmerPort,
{
    clipboard: &'a Clip,
    pin_window: &'a Pin,
    memory_trimmer: &'a Mem,
}

impl<'a, Clip, Pin, Mem> PinImageUseCase<'a, Clip, Pin, Mem>
where
    Clip: ClipboardPort,
    Pin: PinWindowPort,
    Mem: MemoryTrimmerPort,
{
    pub fn new(clipboard: &'a Clip, pin_window: &'a Pin, memory_trimmer: &'a Mem) -> Self {
        Self {
            clipboard,
            pin_window,
            memory_trimmer,
        }
    }

    /// Pin an existing captured or edited image buffer immediately.
    pub fn pin_image(&self, image: PixelBuffer) -> AppResult<()> {
        let res = self.pin_window.spawn_pin_window(image);
        self.memory_trimmer.trim_working_set();
        res
    }

    /// Read the current image from the OS clipboard and pin it to the screen.
    /// Returns `Ok(true)` if an image was found and pinned, `Ok(false)` if clipboard has no image.
    pub fn pin_from_clipboard(&self) -> AppResult<bool> {
        let Some(image) = self.clipboard.read_image()? else {
            return Ok(false);
        };
        self.pin_window.spawn_pin_window(image)?;
        self.memory_trimmer.trim_working_set();
        Ok(true)
    }
}
