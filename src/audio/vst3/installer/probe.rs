//! Live out-of-process VST3 bundle probing matched against a Wine/Proton prefix.
use crate::audio::vst3::scan;
use elevate::catalog::plugins::{InstalledInstrument, discover_instruments};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub(crate) struct Vst3ProbeItem {
    pub name: String,
    pub bundle: PathBuf,
    pub bridged: bool,
    pub ok: bool,
    pub detail: String,
}

fn bundle_belongs_to_prefix(bundle: &Path, prefix_canon: &Path) -> bool {
    let contents = bundle.join("Contents");
    for sub in ["x86_64-win", "x86-win", "Resources"] {
        let dir = contents.join(sub);
        if let Ok(target) = fs::read_link(&dir) {
            let resolved = if target.is_absolute() {
                target
            } else {
                contents.join(target)
            };
            if resolved
                .canonicalize()
                .ok()
                .is_some_and(|c| c.starts_with(prefix_canon))
            {
                return true;
            }
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(target) = fs::read_link(&p) {
                let resolved = if target.is_absolute() {
                    target
                } else {
                    dir.join(target)
                };
                if resolved
                    .canonicalize()
                    .ok()
                    .is_some_and(|c| c.starts_with(prefix_canon))
                {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn prefix_vst3_bundles(prefix: &Path) -> Vec<InstalledInstrument> {
    let prefix_canon = prefix
        .canonicalize()
        .unwrap_or_else(|_| prefix.to_path_buf());
    discover_instruments()
        .into_iter()
        .filter(|entry| bundle_belongs_to_prefix(&entry.bundle, &prefix_canon))
        .collect()
}

fn run_probes(bundles: Vec<InstalledInstrument>) -> Vec<Vst3ProbeItem> {
    let mut results = Vec::with_capacity(bundles.len());
    for entry in bundles {
        match scan::probe_bundle(&entry.bundle) {
            Ok(classes) if !classes.is_empty() => {
                let labels: Vec<String> = classes
                    .iter()
                    .map(|c| {
                        let role = if c.instrument { "Instrument" } else { "FX" };
                        format!("{} ({role})", c.name)
                    })
                    .collect();
                results.push(Vst3ProbeItem {
                    name: entry.name,
                    bundle: entry.bundle,
                    bridged: entry.bridged,
                    ok: true,
                    detail: labels.join(" · "),
                });
            }
            Ok(_) => results.push(Vst3ProbeItem {
                name: entry.name,
                bundle: entry.bundle,
                bridged: entry.bridged,
                ok: false,
                detail: "No VST3 audio/instrument classes exposed".into(),
            }),
            Err(err) => results.push(Vst3ProbeItem {
                name: entry.name,
                bundle: entry.bundle,
                bridged: entry.bridged,
                ok: false,
                detail: err,
            }),
        }
    }
    results.sort_by(|a, b| {
        a.ok.cmp(&b.ok).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    results
}

/// Probes every bridged `.vst3` bundle mapped to `prefix`.
pub(crate) fn probe_prefix(prefix: &Path) -> Vec<Vst3ProbeItem> {
    run_probes(prefix_vst3_bundles(prefix))
}

/// Probes newly installed `.vst3` bundles matching `names` inside `prefix`.
#[cfg(target_os = "linux")]
pub(crate) fn probe_matching_plugins(prefix: &Path, names: &[String]) -> Vec<Vst3ProbeItem> {
    if names.is_empty() {
        return Vec::new();
    }
    let matched: Vec<_> = prefix_vst3_bundles(prefix)
        .into_iter()
        .filter(|entry| {
            names
                .iter()
                .any(|new_name| entry.name.eq_ignore_ascii_case(new_name))
        })
        .collect();
    run_probes(matched)
}
