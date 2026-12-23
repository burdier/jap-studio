mod icons {
    use gpui::{Svg, prelude::*, px, rgb, svg};
    pub fn render_svg_icon(bytes: &'static [u8], size: f32, color: u32) -> Svg {
        svg().data(bytes).size(px(size)).text_color(rgb(color))
    }
}
mod design {
    pub fn blend_color(a: u32, b: u32, p: u32) -> u32 {
        let f = |i: u32| (((a >> i) & 255) * (100 - p) + ((b >> i) & 255) * p) / 100;
        f(16) << 16 | f(8) << 8 | f(0)
    }
}
use design::blend_color;
#[derive(Clone, Copy)]
struct DesignSystem {
    colors: themes::ThemePalette,
    font_size_xs: f32,
    radius_sm: f32,
    radius_md: f32,
    radius_lg: f32,
    control_bar_height: f32,
}
impl std::ops::Deref for DesignSystem {
    type Target = themes::ThemePalette;
    fn deref(&self) -> &Self::Target {
        &self.colors
    }
}
impl Default for DesignSystem {
    fn default() -> Self {
        Self {
            colors: themes::ThemePreset::DaylightDark.palette(),
            font_size_xs: 12.,
            radius_sm: 3.,
            radius_md: 5.,
            radius_lg: 8.,
            control_bar_height: 6.,
        }
    }
}
impl DesignSystem {
    fn is_dark(&self) -> bool {
        true
    }
    fn studio(&self) -> bool {
        true
    }
    fn sevenpitch(&self) -> bool {
        false
    }
    fn caption(&self) -> f32 {
        11.
    }
    fn focus_ink(&self) -> u32 {
        blend_color(self.accent, self.text, 36)
    }
    fn mix_switch(&self, solo: bool) -> u32 {
        if solo { 0xffda70 } else { 0xe6a045 }
    }
    fn selection_background(&self) -> u32 {
        blend_color(self.panel, self.text, 22)
    }
    fn frame_border(&self) -> u32 {
        blend_color(self.panel, self.border, 72)
    }
    fn module_border(&self) -> u32 {
        self.border
    }
    fn surface_top(&self, c: u32) -> u32 {
        c
    }
    fn surface_bottom(&self, c: u32) -> u32 {
        c
    }
}
impl std::ops::DerefMut for DesignSystem {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.colors
    }
}
