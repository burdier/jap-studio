//! Headless Wine/Proton prefix discovery and yabridgectl configuration helpers.
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrefixSource {
    Yabridge,
    SteamProton,
    Wine,
    Custom,
}

impl PrefixSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Yabridge => "yabridge",
            Self::SteamProton => "Proton",
            Self::Wine => "Wine",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WinePrefix {
    pub path: PathBuf,
    pub display_path: String,
    pub name: String,
    pub source: PrefixSource,
    pub yabridge_linked: bool,
    pub installed_hints: Vec<String>,
}

impl WinePrefix {
    /// Wraps a user-selected or newly created folder as a `Custom` prefix entry.
    pub(crate) fn custom(path: &Path) -> Self {
        let clean = preferred_display_path(path);
        let mut hints = Vec::new();
        for std_dir in standard_vst_dirs(&clean) {
            scan_dir_plugins(&std_dir, &mut hints, 6);
        }
        Self {
            display_path: format_display_path(&clean),
            name: friendly_prefix_name(&clean),
            path: clean,
            source: PrefixSource::Custom,
            yabridge_linked: false,
            installed_hints: hints,
        }
    }
}

pub(crate) fn yabridgectl_config_path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join(".config")))
        .map(|cfg| cfg.join("yabridgectl/config.toml"))
}

pub(crate) fn load_yabridgectl_plugin_dirs() -> Vec<PathBuf> {
    let Some(path) = yabridgectl_config_path() else {
        return Vec::new();
    };
    fs::read_to_string(path)
        .map(|raw| parse_yabridgectl_plugin_dirs(&raw))
        .unwrap_or_default()
}

/// Extracts `plugin_dirs = [ ... ]` entries from `yabridgectl`'s TOML config.
pub(crate) fn parse_yabridgectl_plugin_dirs(content: &str) -> Vec<PathBuf> {
    let bytes = content.as_bytes();
    let Some(start) = find_plugin_dirs_array(content) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b']' => break,
            b'#' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'\'' | b'"' => {
                let quote = bytes[i];
                i += 1;
                let mut value = String::new();
                while i < bytes.len() {
                    let b = bytes[i];
                    if quote == b'"' && b == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                        value.push(bytes[i] as char);
                        i += 1;
                        continue;
                    }
                    if b == quote {
                        i += 1;
                        break;
                    }
                    value.push(b as char);
                    i += 1;
                }
                if !value.trim().is_empty() {
                    dirs.push(PathBuf::from(value.trim()));
                }
            }
            _ => i += 1,
        }
    }
    dirs
}

fn find_plugin_dirs_array(content: &str) -> Option<usize> {
    let mut offset = 0usize;
    for line in content.split_inclusive('\n') {
        let code = line.split('#').next().unwrap_or("");
        if let Some(eq_idx) = code.find('=') {
            let key = code[..eq_idx].trim();
            if key == "plugin_dirs" {
                let rest = &content[offset + eq_idx + 1..];
                if let Some(open) = rest.find('[') {
                    return Some(offset + eq_idx + 1 + open + 1);
                }
            }
        }
        offset += line.len();
    }
    None
}

pub(crate) fn prefix_from_plugin_dir(dir: &Path) -> Option<PathBuf> {
    let comps: Vec<_> = dir.components().collect();
    if let Some(pos) = comps
        .iter()
        .rposition(|c| matches!(c, Component::Normal(s) if s.eq_ignore_ascii_case("drive_c")))
        && pos > 0
    {
        let mut prefix = PathBuf::new();
        for comp in &comps[..pos] {
            prefix.push(comp.as_os_str());
        }
        return Some(prefix);
    }
    let mut cur = Some(dir);
    for _ in 0..6 {
        let candidate = cur?;
        if candidate.join("drive_c").is_dir() && candidate.join("system.reg").is_file() {
            return Some(candidate.to_path_buf());
        }
        cur = candidate.parent();
    }
    None
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn preferred_display_path(path: &Path) -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Ok(rest) = path.strip_prefix("/var/home") {
        let alt = Path::new("/home").join(rest);
        if alt.canonicalize().ok() == path.canonicalize().ok() {
            return alt;
        }
    }
    path.to_path_buf()
}

pub(crate) fn format_display_path(path: &Path) -> String {
    let clean = preferred_display_path(path);
    if let Some(home) = home_dir() {
        let clean_home = preferred_display_path(&home);
        if let Ok(rel) = clean.strip_prefix(&clean_home) {
            return if rel.as_os_str().is_empty() {
                "~".into()
            } else {
                format!("~/{}", rel.display())
            };
        }
    }
    clean.display().to_string()
}

pub(crate) fn friendly_prefix_name(path: &Path) -> String {
    let clean = preferred_display_path(path);
    if clean
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("pfx"))
        && let Some(parent_name) = clean.parent().and_then(|p| p.file_name())
    {
        return parent_name.to_string_lossy().into_owned();
    }
    clean
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean.display().to_string())
}

pub(crate) fn prefix_looks_valid(path: &Path) -> bool {
    path.is_dir() && (path.join("system.reg").is_file() || path.join("drive_c").is_dir())
}

pub(crate) fn standard_vst_dirs(prefix: &Path) -> [PathBuf; 5] {
    [
        prefix.join("drive_c/Program Files/Common Files/VST3"),
        prefix.join("drive_c/Program Files/VstPlugins"),
        prefix.join("drive_c/Program Files/Steinberg/VstPlugins"),
        prefix.join("drive_c/Program Files (x86)/Common Files/VST3"),
        prefix.join("drive_c/Program Files (x86)/VstPlugins"),
    ]
}

/// Scans `dir` up to depth 3 for `.vst3` / `.dll` plugin names without executing Wine.
pub(crate) fn scan_dir_plugins(dir: &Path, out: &mut Vec<String>, limit: usize) {
    if !dir.is_dir() || out.len() >= limit {
        return;
    }
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut budget = 256usize;
    while let Some((cur, depth)) = stack.pop() {
        if budget == 0 || out.len() >= limit {
            break;
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        let mut children: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            if budget == 0 || out.len() >= limit {
                break;
            }
            budget -= 1;
            let ext = child
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if matches!(ext.as_deref(), Some("vst3") | Some("dll"))
                && let Some(stem) = child.file_stem().and_then(|s| s.to_str())
                && !out.iter().any(|seen| seen.eq_ignore_ascii_case(stem))
            {
                out.push(stem.to_string());
                continue;
            }
            if depth < 2 && child.is_dir() {
                stack.push((child, depth + 1));
            }
        }
    }
}

pub(crate) fn discover_prefixes(last_used: Option<&Path>) -> Vec<WinePrefix> {
    let mut by_canon: BTreeMap<PathBuf, WinePrefix> = BTreeMap::new();
    let yabridge_dirs = load_yabridgectl_plugin_dirs();
    let mut yabridge_extra_dirs: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();

    for dir in &yabridge_dirs {
        if let Some(prefix) = prefix_from_plugin_dir(dir)
            && prefix.is_dir()
            && let Ok(canon) = prefix.canonicalize()
        {
            yabridge_extra_dirs
                .entry(canon.clone())
                .or_default()
                .push(dir.clone());
            register_prefix(&mut by_canon, &prefix, canon, PrefixSource::Yabridge, true);
        }
    }

    if let Some(last) = last_used
        && last.is_dir()
        && let Ok(canon) = last.canonicalize()
    {
        let src = classify_prefix(&canon, false);
        register_prefix(&mut by_canon, last, canon, src, false);
    }

    if let Some(env_prefix) = std::env::var_os("WINEPREFIX")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        && prefix_looks_valid(&env_prefix)
        && let Ok(canon) = env_prefix.canonicalize()
    {
        let src = classify_prefix(&canon, false);
        register_prefix(&mut by_canon, &env_prefix, canon, src, false);
    }

    if let Some(managed_root) = super::tools::managed_prefixes_root()
        && let Ok(entries) = fs::read_dir(managed_root)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && let Ok(canon) = p.canonicalize()
            {
                register_prefix(&mut by_canon, &p, canon, PrefixSource::Wine, false);
            }
        }
    }

    for candidate in standard_candidate_dirs() {
        if prefix_looks_valid(&candidate)
            && let Ok(canon) = candidate.canonicalize()
        {
            let src = classify_prefix(&canon, false);
            register_prefix(&mut by_canon, &candidate, canon, src, false);
        }
    }

    for (canon, entry) in &mut by_canon {
        let mut hints = Vec::new();
        if let Some(extras) = yabridge_extra_dirs.get(canon) {
            for extra in extras {
                scan_dir_plugins(extra, &mut hints, 6);
            }
        }
        for std_dir in standard_vst_dirs(&entry.path) {
            scan_dir_plugins(&std_dir, &mut hints, 6);
        }
        entry.installed_hints = hints;
    }

    let last_canon = last_used.and_then(|p| p.canonicalize().ok());
    let mut list: Vec<WinePrefix> = by_canon.into_values().collect();
    list.sort_by(|a, b| {
        let a_last = last_canon
            .as_ref()
            .is_some_and(|l| a.path.canonicalize().ok().as_ref() == Some(l));
        let b_last = last_canon
            .as_ref()
            .is_some_and(|l| b.path.canonicalize().ok().as_ref() == Some(l));
        b_last
            .cmp(&a_last)
            .then_with(|| b.yabridge_linked.cmp(&a.yabridge_linked))
            .then_with(|| {
                b.installed_hints
                    .is_empty()
                    .cmp(&a.installed_hints.is_empty())
            })
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    list
}

fn register_prefix(
    map: &mut BTreeMap<PathBuf, WinePrefix>,
    raw_path: &Path,
    canon: PathBuf,
    source: PrefixSource,
    yabridge_linked: bool,
) {
    if let Some(existing) = map.get_mut(&canon) {
        if yabridge_linked {
            existing.yabridge_linked = true;
            existing.source = PrefixSource::Yabridge;
        }
        return;
    }
    let clean = preferred_display_path(raw_path);
    map.insert(
        canon,
        WinePrefix {
            display_path: format_display_path(&clean),
            name: friendly_prefix_name(&clean),
            path: clean,
            source,
            yabridge_linked,
            installed_hints: Vec::new(),
        },
    );
}

fn classify_prefix(canon: &Path, yabridge_linked: bool) -> PrefixSource {
    if yabridge_linked {
        PrefixSource::Yabridge
    } else if canon
        .components()
        .any(|c| matches!(c, Component::Normal(s) if s == "compatdata"))
    {
        PrefixSource::SteamProton
    } else {
        PrefixSource::Wine
    }
}

fn standard_candidate_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_unique = |p: PathBuf| {
        if seen.insert(p.clone()) {
            out.push(p);
        }
    };
    let Some(home) = home_dir() else {
        return out;
    };
    if let Ok(entries) = fs::read_dir(&home) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s == ".wine" || s.starts_with(".wine-") || s.starts_with("Wine") {
                push_unique(entry.path());
            }
        }
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    for container in [
        data_home.join("wineprefixes"),
        data_home.join("bottles/bottles"),
    ] {
        if let Ok(entries) = fs::read_dir(container) {
            for entry in entries.flatten() {
                push_unique(entry.path());
            }
        }
    }
    for steam_root in [
        data_home.join("Steam/steamapps/compatdata"),
        home.join(".steam/steam/steamapps/compatdata"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata"),
    ] {
        if let Ok(entries) = fs::read_dir(steam_root) {
            for entry in entries.flatten() {
                push_unique(entry.path().join("pfx"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yabridgectl_plugin_dirs_and_maps_prefixes() {
        let raw = r#"
# comment
plugin_dirs = [
    '/var/home/user/.local/share/Steam/steamapps/compatdata/standardclip_test/pfx/drive_c/Pianoteq 9',
    "/home/user/.wine-vst/drive_c/Program Files/Common Files/VST3", # trailing
]
vst2_location = 'centralized'
"#;
        let dirs = parse_yabridgectl_plugin_dirs(raw);
        assert_eq!(dirs.len(), 2);
        let p0 = prefix_from_plugin_dir(&dirs[0]).unwrap();
        assert_eq!(
            p0,
            PathBuf::from(
                "/var/home/user/.local/share/Steam/steamapps/compatdata/standardclip_test/pfx"
            )
        );
        assert_eq!(friendly_prefix_name(&p0), "standardclip_test");
        let p1 = prefix_from_plugin_dir(&dirs[1]).unwrap();
        assert_eq!(p1, PathBuf::from("/home/user/.wine-vst"));
        assert_eq!(friendly_prefix_name(&p1), ".wine-vst");
    }

    #[test]
    fn scans_vst_plugins_without_duplicates() {
        let root = std::env::temp_dir().join(format!("hay-wine-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let vst3 = root.join("drive_c/Program Files/Common Files/VST3");
        fs::create_dir_all(vst3.join("SIR Audio Tools")).unwrap();
        fs::write(vst3.join("SIR Audio Tools/StandardCLIP.vst3"), b"").unwrap();
        fs::write(vst3.join("OtherPlugin.vst3"), b"").unwrap();
        let mut hints = Vec::new();
        scan_dir_plugins(&vst3, &mut hints, 6);
        let _ = fs::remove_dir_all(&root);
        assert!(hints.contains(&"StandardCLIP".to_string()));
        assert!(hints.contains(&"OtherPlugin".to_string()));
    }
}
