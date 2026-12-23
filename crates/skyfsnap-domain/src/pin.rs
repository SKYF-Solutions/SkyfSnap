//! Domain state & invariants for floating Always-on-Top Pinned Screenshots (`Pin to Screen`)
//! including Ghost Click-Through Mode.

/// Zoom, opacity, and Ghost Click-Through state for a floating pinned screenshot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinnedWindowState {
    /// Zoom factor in `[0.2, 5.0]`.
    pub zoom: f32,
    /// Window opacity in `[0.15, 1.0]`.
    pub opacity: f32,
    /// When true, mouse clicks pass straight through the pinned image (`WS_EX_TRANSPARENT`).
    pub ghost_click_through: bool,
    /// Saved opacity before entering Ghost Mode so exiting restores the user's exact opacity.
    saved_opacity_before_ghost: f32,
}

impl Default for PinnedWindowState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            opacity: 1.0,
            ghost_click_through: false,
            saved_opacity_before_ghost: 1.0,
        }
    }
}

impl PinnedWindowState {
    pub const MIN_ZOOM: f32 = 0.2;
    pub const MAX_ZOOM: f32 = 5.0;
    pub const MIN_OPACITY: f32 = 0.15;
    pub const MAX_OPACITY: f32 = 1.0;
    pub const GHOST_DEFAULT_OPACITY: f32 = 0.52;

    /// Zoom in (`steps > 0`) or out (`steps < 0`) in crisp 10% multiplicative steps.
    pub fn zoom_by_steps(&mut self, steps: i32) {
        if steps == 0 {
            return;
        }
        let factor = if steps > 0 {
            1.1_f32.powi(steps)
        } else {
            (1.0 / 1.1_f32).powi(-steps)
        };
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
    }

    /// Adjust opacity by `delta` (e.g. `+0.1` or `-0.1`), clamped to `[0.15, 1.0]`.
    pub fn adjust_opacity(&mut self, delta: f32) {
        self.opacity = (self.opacity + delta).clamp(Self::MIN_OPACITY, Self::MAX_OPACITY);
    }

    /// Toggle Ghost Click-Through Mode (`WS_EX_TRANSPARENT`). Automatically lowers opacity
    /// to `0.52` if currently opaque so the user can clearly see windows underneath.
    pub fn toggle_ghost(&mut self) -> bool {
        if !self.ghost_click_through {
            self.saved_opacity_before_ghost = self.opacity;
            self.ghost_click_through = true;
            if self.opacity > 0.70 {
                self.opacity = Self::GHOST_DEFAULT_OPACITY;
            }
        } else {
            self.ghost_click_through = false;
            self.opacity = self
                .saved_opacity_before_ghost
                .clamp(Self::MIN_OPACITY, Self::MAX_OPACITY);
        }
        self.ghost_click_through
    }

    /// Compute scaled pixel dimensions clamped to at least 48×48 so a pin never vanishes.
    pub fn scaled_dimensions(&self, base_w: u32, base_h: u32) -> (u32, u32) {
        let w = ((base_w as f32) * self.zoom).round().max(48.0) as u32;
        let h = ((base_h as f32) * self.zoom).round().max(48.0) as u32;
        (w, h)
    }

    /// Alpha byte (`0..=255`) suitable for Win32 `SetLayeredWindowAttributes`.
    pub fn alpha_byte(&self) -> u8 {
        (self.opacity.clamp(Self::MIN_OPACITY, Self::MAX_OPACITY) * 255.0).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_and_opacity_clamp_within_safe_bounds() {
        let mut s = PinnedWindowState::default();
        s.zoom_by_steps(100);
        assert!((s.zoom - PinnedWindowState::MAX_ZOOM).abs() < 1e-4);
        s.zoom_by_steps(-200);
        assert!((s.zoom - PinnedWindowState::MIN_ZOOM).abs() < 1e-4);

        s.adjust_opacity(-5.0);
        assert!((s.opacity - PinnedWindowState::MIN_OPACITY).abs() < 1e-4);
        s.adjust_opacity(5.0);
        assert!((s.opacity - PinnedWindowState::MAX_OPACITY).abs() < 1e-4);
    }

    #[test]
    fn ghost_mode_lowers_and_restores_opacity() {
        let mut s = PinnedWindowState::default();
        assert!(!s.ghost_click_through);
        assert!(s.toggle_ghost());
        assert!(s.ghost_click_through);
        assert!((s.opacity - PinnedWindowState::GHOST_DEFAULT_OPACITY).abs() < 1e-4);

        assert!(!s.toggle_ghost());
        assert!(!s.ghost_click_through);
        assert!((s.opacity - 1.0).abs() < 1e-4);
    }
}
