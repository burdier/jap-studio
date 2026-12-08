//! Out-of-process factory probing outside the UI process. The catalog only enumerates files.
use super::module::Module;
use elevate::catalog::plugins::{InstalledInstrument, discover_instruments};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub(crate) fn worker() -> bool {
    let mut args = std::env::args_os();
    if args.nth(1).as_deref() != Some(std::ffi::OsStr::new("--vst3-inspect")) {
        return false;
    }
    let result = args
        .next()
        .ok_or("Missing bundle".to_owned())
        .and_then(|path| {
            let module = Module::open(std::path::Path::new(&path))?;
            for class in module.classes()? {
                println!(
                    "HAY_VST3\t{}\t{}\t{}",
                    class.id(),
                    u8::from(class.instrument),
                    class.name.replace(['\t', '\n', '\r'], " ")
                );
            }
            Ok(())
        });
    if let Err(error) = result {
        eprintln!("VST3: {error}");
    }
    true
}

type ScanCache = HashMap<PathBuf, (Option<std::time::SystemTime>, Vec<InstalledInstrument>)>;

fn scan_cache() -> &'static Mutex<ScanCache> {
    static CACHE: OnceLock<Mutex<ScanCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn scan_errors() -> &'static Mutex<HashMap<PathBuf, String>> {
    static ERRORS: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    ERRORS.get_or_init(Default::default)
}

pub(crate) fn clear_cache() {
    if let Ok(mut cache) = scan_cache().lock() {
        cache.clear();
    }
    if let Ok(mut errors) = scan_errors().lock() {
        errors.clear();
    }
}

pub(crate) fn recent_errors() -> Vec<(PathBuf, String)> {
    let Ok(errors) = scan_errors().lock() else {
        return Vec::new();
    };
    let mut out: Vec<_> = errors
        .iter()
        .map(|(path, err)| (path.clone(), err.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn record_scan_result(bundle: &Path, result: &Result<Vec<InstalledInstrument>, String>) {
    let Ok(mut errors) = scan_errors().lock() else {
        return;
    };
    match result {
        Ok(_) => {
            errors.remove(bundle);
        }
        Err(err) => {
            errors.insert(bundle.to_path_buf(), err.clone());
        }
    }
}

pub(crate) fn discover() -> Vec<InstalledInstrument> {
    // Cache avoids starting Wine every time [+] is opened. Invalidated by mtime.
    let mut result = Vec::new();
    for candidate in discover_instruments() {
        let modified = std::fs::metadata(&candidate.bundle)
            .and_then(|m| m.modified())
            .ok();
        let cached = scan_cache().lock().ok().and_then(|cache| {
            cache
                .get(&candidate.bundle)
                .filter(|(time, _)| *time == modified)
                .map(|(_, entries)| entries.clone())
        });
        if let Some(entries) = cached {
            if let Ok(mut errors) = scan_errors().lock() {
                errors.remove(&candidate.bundle);
            }
            result.extend(entries);
            continue;
        }
        let inspected = inspect(&candidate);
        record_scan_result(&candidate.bundle, &inspected);
        match inspected {
            Ok(entries) => {
                if let Ok(mut cache) = scan_cache().lock() {
                    cache.insert(candidate.bundle.clone(), (modified, entries.clone()));
                }
                result.extend(entries);
            }
            Err(error) => eprintln!("Scan {}: {error}", candidate.bundle.display()),
        }
    }
    result
}

/// Probes one `.vst3` bundle out-of-process bypassing the scan cache.
pub(crate) fn probe_bundle(bundle: &Path) -> Result<Vec<InstalledInstrument>, String> {
    let name = bundle
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let bridged = bundle
        .components()
        .any(|component| component.as_os_str() == "yabridge");
    let candidate = InstalledInstrument {
        name,
        bundle: bundle.to_path_buf(),
        bridged,
        class_id: String::new(),
        instrument: false,
    };
    let result = inspect(&candidate);
    record_scan_result(bundle, &result);
    if let Ok(entries) = &result
        && let Ok(mut cache) = scan_cache().lock()
    {
        let modified = std::fs::metadata(bundle).and_then(|m| m.modified()).ok();
        cache.insert(bundle.to_path_buf(), (modified, entries.clone()));
    }
    result
}

pub(crate) fn inspect(candidate: &InstalledInstrument) -> Result<Vec<InstalledInstrument>, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "hay-scan-{}-{}.log",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let run = (|| {
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .arg("--vst3-inspect")
            .arg(&candidate.bundle)
            .stdin(Stdio::null())
            .stdout(file.try_clone().map_err(|e| e.to_string())?)
            .stderr(file)
            .spawn()
            .map_err(|e| e.to_string())?;
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    let content = std::fs::read_to_string(&path).unwrap_or_default();
                    return Err(summarize_scan_log(
                        &content,
                        &format!("Scan process exited with {status}"),
                    ));
                }
                break;
            }
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                return Err(summarize_scan_log(&content, "Scan timed out (30s)"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let entries: Vec<_> = content
            .lines()
            .filter_map(|line| {
                let mut fields = line.strip_prefix("HAY_VST3\t")?.splitn(3, '\t');
                let mut entry = candidate.clone();
                entry.class_id = fields.next()?.into();
                entry.instrument = fields.next()? == "1";
                entry.name = fields.next()?.into();
                Some(entry)
            })
            .collect();
        if entries.is_empty() && content.lines().any(is_important_error_line) {
            return Err(summarize_scan_log(&content, "No VST3 classes reported"));
        }
        Ok(entries)
    })();
    let _ = std::fs::remove_file(path);
    run
}

fn strip_yabridge_prefix(line: &str) -> &str {
    let trimmed = line.trim();
    if let Some((_, rest)) = trimmed.split_once("[Wine STDERR]") {
        return rest.trim();
    }
    if trimmed.as_bytes().get(2) == Some(&b':')
        && trimmed.as_bytes().get(5) == Some(&b':')
        && trimmed.as_bytes().get(9) == Some(&b'[')
        && let Some(end) = trimmed.find(']')
    {
        return trimmed[end + 1..].trim();
    }
    trimmed
}

fn is_noise_line(line: &str) -> bool {
    line.contains("MESA-EGL:")
        || line.contains("pci id for fd")
        || line.contains(":fixme:")
        || line.starts_with("Enabled features:")
        || line.starts_with("- ")
        || line.starts_with("Initializing yabridge")
        || line.starts_with("library:")
        || line.starts_with("host:")
        || line.starts_with("plugin:")
        || line.starts_with("plugin type:")
        || line.starts_with("realtime:")
        || line.starts_with("sockets:")
        || line.starts_with("wine prefix:")
        || line.starts_with("wine version:")
        || line.starts_with("config from:")
        || line.starts_with("hosting mode:")
        || line.starts_with("other options:")
        || line.starts_with("Preparing to load")
        || line.starts_with("The Wine host process has exited")
}

fn is_important_error_line(line: &str) -> bool {
    line.contains(":err:")
        || line.contains("err:module:")
        || line.contains("not found")
        || line.contains("LoadLibray")
        || line.contains("LoadLibrary")
        || line.contains("Could not load")
        || line.contains("Error while initializing")
        || line.starts_with("VST3:")
}

pub(crate) fn summarize_scan_log(log: &str, fallback: &str) -> String {
    let cleaned: Vec<String> = log
        .lines()
        .map(strip_yabridge_prefix)
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    let important: Vec<String> = cleaned
        .iter()
        .filter(|l| is_important_error_line(l))
        .take(3)
        .cloned()
        .collect();
    if !important.is_empty() {
        return important.join("\n");
    }
    let tail: Vec<String> = cleaned
        .into_iter()
        .filter(|l| !is_noise_line(l))
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if tail.is_empty() {
        fallback.to_string()
    } else {
        tail.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::summarize_scan_log;

    #[test]
    fn summarizes_wine_import_dll_error_over_mesa_noise() {
        let log = "\
00:10:31 [Rhino3-3CLNUbcv] [Wine STDERR] MESA-EGL: warning: pci id for fd 42: 10de:25a2, driver (null)
00:10:31 [Rhino3-3CLNUbcv] [Wine STDERR] 0024:err:module:import_dll Library R2RINET.dll (which is needed by Rhino3.vst3) not found
00:10:31 [Rhino3-3CLNUbcv] [Wine STDERR] Could not load the VST3 module: LoadLibray failed: Module not found.
00:10:31 [Rhino3-3CLNUbcv] The Wine host process has exited unexpectedly.
";
        let summary = summarize_scan_log(log, "Scan process exited with 134");
        assert!(summary.contains("R2RINET.dll"));
        assert!(!summary.contains("MESA-EGL"));
    }

    #[test]
    fn falls_back_when_scan_log_empty() {
        assert_eq!(summarize_scan_log("", "Scan exited"), "Scan exited");
    }
}
