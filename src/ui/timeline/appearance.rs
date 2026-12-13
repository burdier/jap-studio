//! Arrangement surfaces derived from the active theme.
use crate::ui::{DesignSystem, design::blend_color};

impl DesignSystem {
    pub(in crate::ui) fn arrangement_surface(&self) -> u32 {
        if self.studio() {
            return if self.is_dark() {
                blend_color(self.bg, self.panel_dark, 40)
            } else {
                blend_color(self.bg, 0xffffff, 56)
            };
        }
        let brightness = |color: u32| {
            54 * ((color >> 16) & 255) + 183 * ((color >> 8) & 255) + 19 * (color & 255)
        };
        if brightness(self.text) > brightness(self.panel) {
            let base = blend_color(self.panel, self.text, 17);
            let slate = blend_color(base, self.accent, 12);
            blend_color(self.bg, slate, 56)
        } else {
            self.bg
        }
    }

    pub(in crate::ui) fn arrangement_header(&self) -> u32 {
        blend_color(self.panel, self.arrangement_surface(), 40)
    }

    pub(in crate::ui) fn arrangement_selection(&self, base: u32) -> u32 {
        blend_color(
            base,
            self.accent,
            (self.selection_contrast * 85.0).round() as u32,
        )
    }
}
