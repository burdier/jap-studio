//! File-based discovery; does not load plugin code or launch Wine.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct InstalledInstrument {
    pub name: String,
    pub bundle: PathBuf,
    pub bridged: bool,
    pub class_id: String,
    pub instrument: bool,
}

impl InstalledInstrument {
    pub fn matches(&self, query: &str) -> bool {
        let description = format!(
            "{} vst3 {} {}",
            self.name,
            if self.instrument {
                "instrument"
            } else {
                "effect"
            },
            if self.bridged {
                "yabridge wine"
            } else {
                "native"
            }
        );
        super::normalize(&description).contains(&super::normalize(query))
    }
}

/// Enumerates candidate bundles without executing code. The audio adapter queries
/// the factory in a separate process before exposing its classes in the catalog.
pub fn discover_instruments() -> Vec<InstalledInstrument> {
    let roots = crate::paths::AppPaths::effective_paths(crate::paths::PathGroup::Vst3);
    let mut seen = HashSet::new();
    let mut instruments = Vec::new();
    let mut budget = 8192;
    for root in roots {
        visit(&root, 0, &mut budget, &mut seen, &mut instruments);
    }
    instruments.sort_by(|a, b| a.name.cmp(&b.name).then(a.bundle.cmp(&b.bundle)));
    instruments
}

fn vst3_binary_exists(bundle: &Path, name: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        bundle
            .join("Contents")
            .join(format!("{}-linux", std::env::consts::ARCH))
            .join(format!("{name}.so"))
            .is_file()
    }
    #[cfg(target_os = "windows")]
    {
        if bundle.is_file() {
            return true;
        }
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x86_64-win",
            "aarch64" => "arm64-win",
            other => other,
        };
        bundle
            .join("Contents")
            .join(arch)
            .join(format!("{name}.vst3"))
            .is_file()
    }
    #[cfg(target_os = "macos")]
    {
        bundle.join("Contents").join("MacOS").join(name).is_file()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (bundle, name);
        false
    }
}

fn visit(
    path: &Path,
    depth: usize,
    budget: &mut usize,
    seen: &mut HashSet<PathBuf>,
    instruments: &mut Vec<InstalledInstrument>,
) {
    if depth > 12 || *budget == 0 {
        return;
    }
    *budget -= 1;
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if !seen.insert(canonical.clone()) {
        return;
    }
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vst3"))
    {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if vst3_binary_exists(path, &name) {
            let bridged = path
                .components()
                .chain(canonical.components())
                .any(|component| component.as_os_str() == "yabridge");
            instruments.push(InstalledInstrument {
                name: name.into_owned(),
                bundle: canonical,
                bridged,
                class_id: String::new(),
                instrument: false,
            });
            return;
        }
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        visit(&entry.path(), depth + 1, budget, seen, instruments);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_binary(bundle: &Path, name: &str) {
        #[cfg(target_os = "linux")]
        let bin = bundle
            .join("Contents")
            .join(format!("{}-linux", std::env::consts::ARCH))
            .join(format!("{name}.so"));
        #[cfg(target_os = "windows")]
        let bin = {
            let arch = match std::env::consts::ARCH {
                "x86_64" => "x86_64-win",
                "aarch64" => "arm64-win",
                other => other,
            };
            bundle
                .join("Contents")
                .join(arch)
                .join(format!("{name}.vst3"))
        };
        #[cfg(target_os = "macos")]
        let bin = bundle.join("Contents").join("MacOS").join(name);
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(bin, b"stub").unwrap();
    }

    #[test]
    fn visit_recurses_into_nested_vst3_when_outer_dir_has_no_binary() {
        let root = std::env::temp_dir().join(format!("hay-vst3-nested-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let nested = root
            .join("yabridge")
            .join("Outer.vst3")
            .join("Contents")
            .join("x86_64-win")
            .join("Inner.vst3");
        create_test_binary(&nested, "Inner");

        let mut seen = HashSet::new();
        let mut instruments = Vec::new();
        let mut budget = 1024;
        visit(&root, 0, &mut budget, &mut seen, &mut instruments);
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(instruments.len(), 1);
        assert_eq!(instruments[0].name, "Inner");
        assert!(instruments[0].bridged);
    }
}
