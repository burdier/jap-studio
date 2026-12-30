//! Ableton Live 12-style tag classification, multi-term ranking, and persistent Stars/Recents.
use super::entry::PaletteEntry;
use elevate::catalog::EntryKind;
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const STATE_HEADER: &str = "# Hay browser v1: fav:<hex> | rec:<hex>\n";
const MAX_RECENTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) enum BrowserTag {
    Native,
    Vst3,
    Lua,
    SynthKeys,
    Sampler,
    Dynamics,
    SpaceTime,
    ToneFilter,
    ModUtility,
    Commands,
}

impl BrowserTag {
    pub const ALL: [Self; 10] = [
        Self::Native,
        Self::Vst3,
        Self::Lua,
        Self::SynthKeys,
        Self::Sampler,
        Self::Dynamics,
        Self::SpaceTime,
        Self::ToneFilter,
        Self::ModUtility,
        Self::Commands,
    ];

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Native => "palette.tag_native",
            Self::Vst3 => "palette.tag_vst3",
            Self::Lua => "palette.tag_lua",
            Self::SynthKeys => "palette.tag_synth_keys",
            Self::Sampler => "palette.tag_sampler",
            Self::Dynamics => "palette.tag_dynamics",
            Self::SpaceTime => "palette.tag_space_time",
            Self::ToneFilter => "palette.tag_tone_filter",
            Self::ModUtility => "palette.tag_mod_utility",
            Self::Commands => "palette.tag_commands",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::Vst3 => "VST3",
            Self::Lua => "Lua",
            Self::SynthKeys => "Synth / Keys",
            Self::Sampler => "Sampler",
            Self::Dynamics => "Dynamics",
            Self::SpaceTime => "Space / Time",
            Self::ToneFilter => "Filter / Drive",
            Self::ModUtility => "Mod / Utility",
            Self::Commands => "Commands",
        }
    }
}

pub(super) fn entry_tags(entry: &PaletteEntry) -> Vec<BrowserTag> {
    let mut tags = Vec::with_capacity(3);
    if entry.plugin.is_some() {
        tags.push(BrowserTag::Vst3);
    } else if entry.is_tool || entry.component_id.is_some() {
        tags.push(BrowserTag::Lua);
        if entry.id.contains("hay.") || entry.id.contains("hey.") {
            tags.push(BrowserTag::Native);
        }
    } else {
        tags.push(BrowserTag::Native);
    }

    let id = entry.id.to_ascii_lowercase();
    if entry.kind == EntryKind::Instrument {
        let lower = format!(
            "{id} {} {}",
            entry.name.to_ascii_lowercase(),
            entry.summary.to_ascii_lowercase()
        );
        if id.contains("sampler") || lower.contains("sfizz") || lower.contains("sample") {
            tags.push(BrowserTag::Sampler);
        } else {
            tags.push(BrowserTag::SynthKeys);
        }
        return tags;
    }

    if entry.kind == EntryKind::Action && !entry.is_fx_action() {
        tags.push(BrowserTag::Commands);
        return tags;
    }

    let text = normalize_query(&format!("{} {}", entry.name, entry.summary));
    let has_word = |needle: &str| text.split_whitespace().any(|w| w == needle);

    if has_word("comp")
        || text.contains("compress")
        || has_word("ott")
        || text.contains("limit")
        || text.contains("transient")
        || text.contains("duck")
    {
        tags.push(BrowserTag::Dynamics);
    }
    if text.contains("grain")
        || text.contains("reverb")
        || text.contains("echo")
        || text.contains("delay")
    {
        tags.push(BrowserTag::SpaceTime);
    }
    if text.contains("filter")
        || text.contains("saturat")
        || text.contains("erosion")
        || text.contains("convolv")
        || has_word("clip")
        || text.contains("cabinet")
        || has_word("drive")
    {
        tags.push(BrowserTag::ToneFilter);
    }
    if has_word("lfo")
        || has_word("mod")
        || text.contains("modulat")
        || text.contains("shaper")
        || text.contains("disperser")
        || text.contains("utility")
        || text.contains("spectrum")
        || text.contains("volume")
        || text.contains("chorus")
        || text.contains("flanger")
        || text.contains("phaser")
    {
        tags.push(BrowserTag::ModUtility);
    }
    tags
}

pub(in crate::ui) fn entry_vendor_and_format(entry: &PaletteEntry) -> (&'static str, &'static str) {
    if let Some(plugin) = &entry.plugin {
        return (
            if plugin.bridged {
                "yabridge · Wine VST3"
            } else {
                "External · Native VST3"
            },
            if plugin.instrument {
                "VST3 Instrument"
            } else {
                "VST3 Effect"
            },
        );
    }
    if entry.component_id.is_some() {
        return ("Hay Audio · DSP Component", "Audio FX");
    }
    if entry.is_tool {
        return ("User / Bundled Lua", "MIDI Tool");
    }
    match entry.id.as_str() {
        "instrument.synth" => ("Hay Audio · Vitalis", "Instrument"),
        "instrument.guitar" => ("Hay Audio · Acoustic guitar", "Instrument"),
        "instrument.choir" => ("Hay Audio · Vocal ensemble", "Instrument"),
        "instrument.lab440" => ("Sevenpitch · RC circuit", "Instrument"),
        "instrument.coopiano" => ("Sevenpitch · Physical model", "Instrument"),
        "instrument.piano" => ("FreePats · RustySynth SF2", "Instrument"),
        "instrument.chop" => ("Hay Audio · Chop", "Instrument"),
        "instrument.sampler" => ("Hay Audio · sfizz Engine", "Instrument"),
        _ => match entry.kind {
            EntryKind::Instrument => ("Hay Audio", "Instrument"),
            EntryKind::Component => ("Hay Audio · Native FX", "Audio FX"),
            EntryKind::Primitive => ("Elevate FunDSP", "DSP Primitive"),
            EntryKind::Action => ("Jap Studio", "Command"),
        },
    }
}

pub(super) fn entry_match_score(entry: &PaletteEntry, raw_query: &str) -> Option<(u8, u8)> {
    let query = normalize_query(raw_query);
    if query.is_empty() {
        return Some((0, kind_rank(entry)));
    }
    let name = normalize_query(&entry.name);
    let score = if name.starts_with(&query) {
        0
    } else if name.split_whitespace().any(|w| w.starts_with(&query)) {
        1
    } else if name.contains(&query) {
        2
    } else {
        let keywords = entry
            .builtin
            .map(|b| b.keywords.join(" "))
            .unwrap_or_default();
        let tags_text: String = entry_tags(entry)
            .into_iter()
            .map(BrowserTag::label)
            .collect::<Vec<_>>()
            .join(" ");
        let haystack = normalize_query(&format!(
            "{} {} {} {} {} {}",
            entry.name,
            entry.id,
            entry.summary,
            keywords,
            tags_text,
            entry.kind.label()
        ));
        let terms: Vec<_> = query.split_whitespace().collect();
        if terms.is_empty() || !terms.iter().all(|term| haystack.contains(term)) {
            return None;
        }
        3
    };
    Some((score, kind_rank(entry)))
}

fn kind_rank(entry: &PaletteEntry) -> u8 {
    match entry.kind {
        EntryKind::Instrument => 0,
        EntryKind::Component => 1,
        EntryKind::Primitive => 2,
        EntryKind::Action => 3,
    }
}

pub(super) fn normalize_query(input: &str) -> String {
    let mut normalized = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' | 'ã' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            'ñ' => Some('n'),
            'ç' => Some('c'),
            c if c.is_alphanumeric() => Some(c.to_lowercase().next().unwrap_or(c)),
            _ => Some(' '),
        };
        let Some(ch) = mapped else { continue };
        if ch == ' ' {
            if !normalized.is_empty() && !normalized.ends_with(' ') {
                normalized.push(' ');
            }
        } else {
            normalized.push(ch);
        }
    }
    normalized.trim_end().to_string()
}

pub(super) fn default_state_file() -> Option<PathBuf> {
    elevate::paths::config_base_dir().map(|dir| dir.join("hay-daw").join("browser.state"))
}

pub(super) fn push_recent(recents: &mut Vec<String>, id: &str) {
    recents.retain(|item| item != id);
    recents.insert(0, id.to_string());
    recents.truncate(MAX_RECENTS);
}

pub(super) fn load_browser_state(file: &Path) -> (HashSet<String>, Vec<String>) {
    let Ok(text) = fs::read_to_string(file) else {
        return (HashSet::new(), Vec::new());
    };
    let mut favorites = HashSet::new();
    let mut recents = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if let Some(hex) = line.strip_prefix("fav:") {
            if let Some(id) = decode_hex(hex) {
                favorites.insert(id);
            }
        } else if let Some(hex) = line.strip_prefix("rec:")
            && let Some(id) = decode_hex(hex)
            && !recents.contains(&id)
        {
            recents.push(id);
        }
    }
    recents.truncate(MAX_RECENTS);
    (favorites, recents)
}

pub(super) fn save_browser_state(file: &Path, favorites: &HashSet<String>, recents: &[String]) {
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::from(STATE_HEADER);
    let mut favs: Vec<_> = favorites.iter().collect();
    favs.sort();
    for id in favs {
        out.push_str("fav:");
        push_hex(&mut out, id.as_bytes());
        out.push('\n');
    }
    for id in recents.iter().take(MAX_RECENTS) {
        out.push_str("rec:");
        push_hex(&mut out, id.as_bytes());
        out.push('\n');
    }
    let tmp = file.with_extension("state.tmp");
    if let Ok(mut f) = fs::File::create(&tmp)
        && f.write_all(out.as_bytes()).is_ok()
    {
        let _ = fs::rename(&tmp, file);
    }
}

fn push_hex(dst: &mut String, bytes: &[u8]) {
    use std::fmt::Write;
    for byte in bytes {
        let _ = write!(dst, "{byte:02x}");
    }
}

fn decode_hex(hex: &str) -> Option<String> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}
