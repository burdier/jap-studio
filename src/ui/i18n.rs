//! Standard internationalization backed by JSON files (`assets/locales/{es,en,pt,fr,ja,zh}.json`).
//! No extra dependencies: reuses `serde_json` + `include_str!` + `OnceLock` cache with
//! zero render allocations, automatic fallback (`lang → en → es → key`), and persistence in `~/.jaybu.profile`.
use super::profile;
use std::{
    collections::BTreeMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

static ACTIVE_LANGUAGE: AtomicU8 = AtomicU8::new(1);

pub(in crate::ui) fn set_active_language(lang: Language) {
    ACTIVE_LANGUAGE.store(lang.index() as u8, Ordering::Relaxed);
    // The component library uses regional tags for these two locales.
    gpui::component::set_locale(match lang {
        Language::Zh => "zh-CN",
        Language::Pt => "pt-BR",
        _ => lang.token(),
    });
}

pub(in crate::ui) fn active_language() -> Language {
    Language::ALL
        .get(ACTIVE_LANGUAGE.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

pub(super) const PROFILE_KEY: &str = "LANGUAGE";

const LOCALE_ES: &str = include_str!("../../assets/locales/es.json");
const LOCALE_EN: &str = include_str!("../../assets/locales/en.json");
const LOCALE_PT: &str = include_str!("../../assets/locales/pt.json");
const LOCALE_FR: &str = include_str!("../../assets/locales/fr.json");
const LOCALE_JA: &str = include_str!("../../assets/locales/ja.json");
const LOCALE_ZH: &str = include_str!("../../assets/locales/zh.json");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::ui) enum Language {
    Es,
    #[default]
    En,
    Pt,
    Fr,
    Ja,
    Zh,
}

impl Language {
    pub const ALL: [Self; 6] = [Self::Es, Self::En, Self::Pt, Self::Fr, Self::Ja, Self::Zh];

    fn index(self) -> usize {
        match self {
            Self::Es => 0,
            Self::En => 1,
            Self::Pt => 2,
            Self::Fr => 3,
            Self::Ja => 4,
            Self::Zh => 5,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
            Self::Pt => "pt",
            Self::Fr => "fr",
            Self::Ja => "ja",
            Self::Zh => "zh",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
            Self::Pt => "Português",
            Self::Fr => "Français",
            Self::Ja => "日本語",
            Self::Zh => "简体中文",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "es" | "es-es" | "es-la" | "es-419" | "spanish" | "espanol" | "español" => {
                Some(Self::Es)
            }
            "en" | "en-us" | "en-gb" | "english" | "ingles" | "inglés" => Some(Self::En),
            "pt" | "pt-br" | "pt-pt" | "portuguese" | "portugues" | "português" => Some(Self::Pt),
            "fr" | "fr-fr" | "french" | "frances" | "francés" | "français" => Some(Self::Fr),
            "ja" | "jp" | "ja-jp" | "japanese" | "japones" | "japonés" | "日本語" => {
                Some(Self::Ja)
            }
            "zh" | "zh-cn" | "zh_cn" | "zh-hans" | "zh-hans-cn" | "zh-sg" | "chinese"
            | "simplified chinese" | "chino" | "chino simplificado" | "中文" | "简体中文"
            | "中文简体" => Some(Self::Zh),
            _ => None,
        }
    }

    pub fn parse_profile(content: &str) -> Option<Self> {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("LANGUAGE=")
                && let Some(lang) = Self::parse(rest)
            {
                return Some(lang);
            }
        }
        None
    }

    pub fn load_saved() -> Option<Self> {
        let content = profile::load().ok()?;
        Self::parse_profile(&content)
    }

    pub fn load() -> Self {
        Self::load_saved().unwrap_or_default()
    }

    pub fn save(self) -> std::io::Result<()> {
        profile::save_values(&[(PROFILE_KEY, self.token().to_string())])
    }
}

fn parse_catalog(raw: &str, name: &str) -> BTreeMap<String, String> {
    serde_json::from_str(raw).unwrap_or_else(|e| panic!("Invalid JSON in locale {name}: {e}"))
}

fn catalogs() -> &'static [BTreeMap<String, String>; Language::ALL.len()] {
    static CATALOGS: OnceLock<[BTreeMap<String, String>; Language::ALL.len()]> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        [
            parse_catalog(LOCALE_ES, "es.json"),
            parse_catalog(LOCALE_EN, "en.json"),
            parse_catalog(LOCALE_PT, "pt.json"),
            parse_catalog(LOCALE_FR, "fr.json"),
            parse_catalog(LOCALE_JA, "ja.json"),
            parse_catalog(LOCALE_ZH, "zh.json"),
        ]
    })
}

/// Translates a standard key (`"menu.file"`, `"drums.empty.title"`, etc.) without allocating.
/// Automatic fallback: active language → English → Spanish → literal key.
pub(in crate::ui) fn tr(lang: Language, key: &'static str) -> &'static str {
    let tables = catalogs();
    tables[lang.index()]
        .get(key)
        .or_else(|| tables[Language::En.index()].get(key))
        .or_else(|| tables[Language::Es.index()].get(key))
        .map(String::as_str)
        .unwrap_or(key)
}

/// Translates a key with standard `{name}` interpolation (e.g. `tr_fmt(lang, "mpc.bank_tooltip", &[("bank", "A")])`).
pub(in crate::ui) fn tr_fmt(lang: Language, key: &'static str, args: &[(&str, &str)]) -> String {
    let mut out = tr(lang, key).to_owned();
    for (name, value) in args {
        let placeholder = format!("{{{name}}}");
        out = out.replace(&placeholder, value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn parses_language_aliases_and_profile() {
        assert_eq!(Language::parse("es"), Some(Language::Es));
        assert_eq!(Language::parse("EN-US"), Some(Language::En));
        assert_eq!(Language::parse("pt-BR"), Some(Language::Pt));
        assert_eq!(Language::parse("fr"), Some(Language::Fr));
        assert_eq!(Language::parse("ja"), Some(Language::Ja));
        assert_eq!(Language::parse("日本語"), Some(Language::Ja));
        assert_eq!(Language::parse("klingon"), None);

        let profile = "THEME=dark\nLANGUAGE=ja\nSHORTCUT_PRESET=ableton\n";
        assert_eq!(Language::parse_profile(profile), Some(Language::Ja));
    }

    #[test]
    fn simplified_chinese_and_saved_choices_use_the_same_catalog() {
        for (index, lang) in Language::ALL.into_iter().enumerate() {
            assert_eq!(lang.index(), index);
            assert_eq!(Language::parse(lang.label()), Some(lang));
            let profile = format!("THEME=dark\nLANGUAGE={}\n", lang.token());
            assert_eq!(Language::parse_profile(&profile), Some(lang));
        }
        for alias in ["zh", "zh-CN", "zh_CN", "zh-Hans", "简体中文", "chino"] {
            assert_eq!(Language::parse(alias), Some(Language::Zh));
        }
        assert_eq!(tr(Language::Zh, "menu.file"), "文件");
        assert_eq!(
            tr_fmt(
                Language::Zh,
                "workspace.track_target",
                &[("index", "3"), ("name", "鼓组")]
            ),
            "音轨 3 · 鼓组"
        );
    }

    #[test]
    fn all_locale_json_files_have_100_percent_key_parity_and_non_empty_values() {
        let tables = catalogs();
        let reference_keys: BTreeSet<&str> = tables[Language::En.index()]
            .keys()
            .map(String::as_str)
            .collect();
        assert!(
            reference_keys.len() >= 150,
            "expected at least 150 keys in en.json, found {}",
            reference_keys.len()
        );
        let placeholders = |text: &str| {
            let mut names = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
                .collect::<Vec<_>>();
            names.sort_unstable();
            names
        };
        for lang in Language::ALL {
            let table = &tables[lang.index()];
            let keys: BTreeSet<&str> = table.keys().map(String::as_str).collect();
            let missing: Vec<&str> = reference_keys.difference(&keys).copied().collect();
            let extra: Vec<&str> = keys.difference(&reference_keys).copied().collect();
            assert!(
                missing.is_empty(),
                "locale {}.json is missing keys: {:?}",
                lang.token(),
                missing
            );
            assert!(
                extra.is_empty(),
                "locale {}.json has extra keys: {:?}",
                lang.token(),
                extra
            );
            for (k, v) in table {
                assert_eq!(
                    placeholders(v),
                    placeholders(&tables[Language::En.index()][k]),
                    "locale {}.json changed placeholders in {k}",
                    lang.token()
                );
                assert!(
                    !v.trim().is_empty(),
                    "locale {}.json has an empty value for key {k}",
                    lang.token()
                );
            }
        }
    }

    #[test]
    fn tr_and_tr_fmt_interpolate_and_fallback_cleanly() {
        assert_eq!(tr(Language::En, "menu.file"), "File");
        assert_eq!(tr(Language::Ja, "menu.file"), "ファイル");
        assert_eq!(tr(Language::Es, "nonexistent.key"), "nonexistent.key");
        assert_eq!(
            tr_fmt(
                Language::En,
                "mpc.bank_tooltip",
                &[("bank", "B"), ("start", "17"), ("end", "32")]
            ),
            "Bank B (pads 17–32)"
        );
    }
}
