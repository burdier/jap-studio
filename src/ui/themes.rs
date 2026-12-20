//! Built-in light and dark color palettes for Hay DAW.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::ui) enum ThemePreset {
    Cyberpunk,
    #[default]
    DaylightStudio,
    DaylightDark,
    Cuaderno,
    CuadernoOscuro,
    Sevenpitch,
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct ThemePalette {
    pub bg: u32,
    pub panel: u32,
    pub panel_hover: u32,
    pub panel_dark: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_dim: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    pub cyan: u32,
    pub orange: u32,
    pub pink: u32,
    pub grid: u32,
}

impl ThemePreset {
    // Legacy profile tokens remain readable, but the current studio themes are offered.
    pub const ALL: [Self; 3] = [Self::Sevenpitch, Self::DaylightStudio, Self::DaylightDark];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sevenpitch => "Sevenpitch",
            Self::Cyberpunk => "Cyberpunk Studio",
            Self::DaylightStudio => "Daylight Studio",
            Self::DaylightDark => "Nightly Studio",
            Self::Cuaderno => "Cuaderno Light",
            Self::CuadernoOscuro => "Cuaderno Dark",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Sevenpitch => "sevenpitch",
            Self::Cyberpunk => "cyberpunk",
            Self::DaylightStudio => "daylight",
            Self::DaylightDark => "daylight-dark",
            Self::Cuaderno => "cuaderno",
            Self::CuadernoOscuro => "cuaderno-oscuro",
        }
    }

    pub fn from_token(raw: &str) -> Self {
        let cleaned = raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_ascii_lowercase();
        match cleaned.as_str() {
            "sevenpitch" => Self::Sevenpitch,
            "daylight" | "daylight-studio" | "daylight studio" | "daylight_studio"
            | "daylightlatte" | "latte" | "light" | "claro" => Self::DaylightStudio,
            "nightly" | "nightly studio" | "nightly-studio" | "nightly_studio"
            | "daylight-dark" | "daylight dark" | "daylight_dark" | "daylight-night"
            | "daylight-oscuro" | "daylight oscuro" | "daynight" | "daynight-studio"
            | "daynight studio" | "daynight_studio" => Self::DaylightDark,
            "cuaderno" | "cuaderno-claro" | "cuaderno claro" | "cuaderno_claro" | "sketchbook"
            | "sketchbook-light" | "sketchbook light" | "paper" | "papel" => Self::Cuaderno,
            "cuaderno-oscuro" | "cuaderno oscuro" | "cuaderno_oscuro" | "cuaderno-dark"
            | "cuaderno dark" | "sketchbook-dark" | "sketchbook dark" | "pizarra" => {
                Self::CuadernoOscuro
            }
            "cyberpunk" | "cyberpunk studio" | "cyberpunk-studio" => Self::Cyberpunk,
            _ => Self::default(),
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::Sevenpitch => ThemePalette {
                bg: 0xf7f5ee,
                panel: 0xfffdf7,
                panel_hover: 0xf0eee5,
                panel_dark: 0xebe9df,
                border: 0xcbcac2,
                text: 0x191917,
                muted: 0x585851,
                accent: 0xbf390d,
                accent_dim: 0xffdccd,
                success: 0x28634c,
                warning: 0x945200,
                danger: 0xbb273c,
                cyan: 0x4c508f,
                orange: 0xff5729,
                pink: 0x854277,
                grid: 0xd9d7cf,
            },
            Self::Cyberpunk => ThemePalette {
                // Continuous matte indigo-obsidian chassis: controls emerge from the same base.
                bg: 0x171522,
                panel: 0x191725,
                panel_hover: 0x221f33,
                panel_dark: 0x110f1a,
                border: 0x2c2742,
                text: 0xf4f2fc,
                muted: 0x9990b8,
                accent: 0xff2e93,
                accent_dim: 0x421633,
                success: 0x00e699,
                warning: 0xffc43d,
                danger: 0xff3b5c,
                cyan: 0x00e5ff,
                orange: 0xff7a2f,
                pink: 0xd86bff,
                grid: 0x262238,
            },
            Self::DaylightStudio => ThemePalette {
                // Continuous matte aluminum/ceramic chassis (Dieter Rams / Soft UI):
                // bg and panel share the same material so every button emerges from the base.
                bg: 0xe3e7ee,
                panel: 0xe5e9f0,
                panel_hover: 0xedf0f5,
                panel_dark: 0xd5dbe5,
                border: 0xc4ccd9,
                text: 0x171b24,
                muted: 0x5c6578,
                accent: 0x2563eb,
                accent_dim: 0xdbeafe,
                success: 0x0fa958,
                warning: 0xe08200,
                danger: 0xe63946,
                cyan: 0x0284c7,
                orange: 0xff5a1f,
                pink: 0x9333ea,
                grid: 0xcbd1de,
            },
            Self::DaylightDark => ThemePalette {
                // Continuous matte anodized graphite chassis: dark counterpart to Daylight Studio.
                bg: 0x222429,
                panel: 0x282b31,
                panel_hover: 0x31353d,
                panel_dark: 0x181a1e,
                border: 0x3a3f49,
                text: 0xe6e8ec,
                muted: 0xa1a9b7,
                accent: 0x4b87e8,
                accent_dim: 0x21314a,
                success: 0x24b869,
                warning: 0xe6982e,
                danger: 0xe85a64,
                cyan: 0x36b2e0,
                orange: 0xea7138,
                pink: 0xa66be8,
                grid: 0x2f333b,
            },
            Self::Cuaderno => ThemePalette {
                // Light sketchbook (landing/index.html): cream paper, graphite, and warm inks.
                bg: 0xf1e8d4,
                panel: 0xf4ecda,
                panel_hover: 0xfbf4de,
                panel_dark: 0xe4d9c0,
                border: 0xc9bba0,
                text: 0x3a3835,
                muted: 0x6b6458,
                accent: 0xc84c14,
                accent_dim: 0xf2d7c2,
                success: 0x357547,
                warning: 0x9c6b0e,
                danger: 0xb8321f,
                cyan: 0x2f4f7a,
                orange: 0xba5e14,
                pink: 0x8f3f6c,
                grid: 0xd8cfbc,
            },
            Self::CuadernoOscuro => ThemePalette {
                // Dark sketchbook (landing/index.html dark): warm charcoal paper and chalk strokes.
                bg: 0x1b1a18,
                panel: 0x211f1c,
                panel_hover: 0x2c2925,
                panel_dark: 0x141311,
                border: 0x3d3832,
                text: 0xe8e0d2,
                muted: 0xa39b8e,
                accent: 0xff8243,
                accent_dim: 0x4a2919,
                success: 0x6fbe82,
                warning: 0xe6bf55,
                danger: 0xee6b57,
                cyan: 0x7ca7db,
                orange: 0xe8a454,
                pink: 0xd67fa8,
                grid: 0x302c27,
            },
        }
    }
}
