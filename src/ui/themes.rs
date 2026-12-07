//! Built-in light and dark color palettes for Hay DAW.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::ui) enum ThemePreset {
    #[default]
    Cyberpunk,
    DaylightStudio,
    DaylightDark,
    Cuaderno,
    CuadernoOscuro,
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
    pub const ALL: [Self; 5] = [
        Self::Cyberpunk,
        Self::DaylightStudio,
        Self::DaylightDark,
        Self::Cuaderno,
        Self::CuadernoOscuro,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cyberpunk => "Cyberpunk Studio",
            Self::DaylightStudio => "Daylight Studio",
            Self::DaylightDark => "Daylight Dark",
            Self::Cuaderno => "Cuaderno Light",
            Self::CuadernoOscuro => "Cuaderno Dark",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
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
            "daylight" | "daylight-studio" | "daylight studio" | "daylight_studio"
            | "daylightlatte" | "latte" | "light" | "claro" => Self::DaylightStudio,
            "daylight-dark" | "daylight dark" | "daylight_dark" | "daylight-night"
            | "daylight-oscuro" | "daylight oscuro" | "daynight" | "daynight-studio"
            | "daynight studio" | "daynight_studio" => Self::DaylightDark,
            "cuaderno" | "cuaderno-claro" | "cuaderno claro" | "cuaderno_claro" | "sketchbook"
            | "sketchbook-light" | "sketchbook light" | "paper" | "papel" => Self::Cuaderno,
            "cuaderno-oscuro" | "cuaderno oscuro" | "cuaderno_oscuro" | "cuaderno-dark"
            | "cuaderno dark" | "sketchbook-dark" | "sketchbook dark" | "pizarra" => {
                Self::CuadernoOscuro
            }
            _ => Self::Cyberpunk,
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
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
                // Continuous matte anodized aluminum-slate chassis: dark counterpart to Daylight Studio.
                bg: 0x1d2129,
                panel: 0x222731,
                panel_hover: 0x2c323f,
                panel_dark: 0x161920,
                border: 0x353c4b,
                text: 0xe8ecf4,
                muted: 0x8f99ad,
                accent: 0x4f8df7,
                accent_dim: 0x1e3252,
                success: 0x22c56e,
                warning: 0xf59e2d,
                danger: 0xf25c66,
                cyan: 0x38bdf8,
                orange: 0xf97338,
                pink: 0xb06bf7,
                grid: 0x2a303c,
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
