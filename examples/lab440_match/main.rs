//! Calibrate local Lab programs against isolated note renders, offline.
//! See scripts/lab440-bank/README.md for the reference format.
mod articulation;
mod contour;
mod family;
mod paired;
mod register;
mod spectrum;
mod voice;
use lab440_engine::devices::{lab440 as lab, synth::SynthParams};
use spectrum::{Analyzer, Frame};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::Path,
};

fn decode(row: &str) -> Option<SynthParams> {
    let mut fields = row.splitn(3, '\t');
    let mut patch = lab::preset(lab::MEDIANOCHE);
    patch.preset_name = fields.next()?.to_owned();
    fields.next()?;
    let mut seen = [false; 352];
    for pair in fields.next()?.split_whitespace() {
        let (key, value) = pair.split_once('=')?;
        let id = key.parse::<u16>().ok()?;
        let value = value.parse::<f32>().ok()?;
        if !matches!(id,9..=11|159..=199|256..=351)
            || seen[id as usize]
            || !(0.0..=1.0).contains(&value)
        {
            return None;
        }
        seen[id as usize] = true;
        patch.set_param(id, value);
    }
    let g = lab::LabPatch::from_params(&patch).graph;
    let used = (lab::WIRE_BASE..lab::CUSTOM_GRAPH)
        .filter(|&i| patch.get_param(i) != 0.)
        .count();
    (seen.iter().filter(|&&x| x).count() == lab::COUNT + 3
        && g.audible()
        && !g.is_legacy()
        && g.iter().count() == used)
        .then_some(patch)
}
fn read_note(path: &Path) -> Option<Vec<Frame>> {
    if fs::metadata(path).ok()?.len() != 48000 * 8 {
        return None;
    }
    let data = fs::read(path).ok()?;
    let frames: Vec<_> = data
        .chunks_exact(8)
        .map(|p| {
            [
                f32::from_le_bytes(p[..4].try_into().unwrap()),
                f32::from_le_bytes(p[4..].try_into().unwrap()),
            ]
        })
        .collect();
    (frames.len() == 48000
        && frames
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 100.))
    .then_some(frames)
}
fn encode(row: &str, original: &SynthParams, fitted: &SynthParams) -> String {
    let mut fields = row.splitn(3, '\t');
    let mut out = format!("{}\t{}\t", fields.next().unwrap(), fields.next().unwrap());
    for (num, pair) in fields.next().unwrap().split_whitespace().enumerate() {
        if num != 0 {
            out.push(' ');
        }
        let id = pair.split_once('=').unwrap().0.parse::<u16>().unwrap();
        let v = fitted.get_param(id);
        if v == original.get_param(id) {
            out.push_str(pair);
        } else {
            out.push_str(&format!("{id}={v}"));
        }
    }
    out
}
fn manifest_names<'a>(manifest: &'a str, wanted: &str) -> HashMap<usize, &'a str> {
    manifest
        .lines()
        .filter_map(|l| {
            let mut fields = l.split('\t');
            let j = fields.next()?.parse().ok()?;
            let name = fields.next()?;
            (fields.next()? == wanted).then_some((j, name))
        })
        .collect()
}
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let paired = args.get(2).is_some_and(|s| s == "--paired");
    if args.len() != if paired { 6 } else { 5 } {
        return Err(io::Error::other(
            "expected BASE.tsv CONVERTED.tsv REFERENCE_DIR NEW.tsv or BASE.tsv --paired C4 NEW.tsv C3",
        ));
    }
    let old = fs::read_to_string(&args[1])?;
    let converted = if matches!(
        args[2].as_str(),
        "-" | "--low" | "--attack" | "--attack-low" | "--family" | "--paired"
    ) {
        old.clone()
    } else {
        fs::read_to_string(&args[2])?
    };
    let folder = Path::new(&args[3]);
    let manifest = fs::read_to_string(folder.join("status.tsv"))?;
    let rows: Vec<_> = old.lines().collect();
    let (wanted, floors) = if args[2] == "--family" {
        ("rejected", family::floors(&rows, &manifest, folder))
    } else {
        ("ok", HashMap::new())
    };
    let names = manifest_names(&manifest, wanted);
    let low_manifest = if paired {
        fs::read_to_string(Path::new(&args[5]).join("status.tsv"))?
    } else {
        String::new()
    };
    let low_names = manifest_names(&low_manifest, "ok");
    let by_name: HashMap<_, _> = converted
        .lines()
        .filter_map(|r| Some((r.split_once('\t')?.0, r)))
        .collect();
    let jobs = std::thread::available_parallelism()?.get().min(5);
    let mut result = rows.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let cursor = std::sync::atomic::AtomicUsize::new(0);
    let result = std::sync::Mutex::new(&mut result);
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                let analyzer = Analyzer::new();
                loop {
                    let j = cursor.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(row) = rows.get(j) else { break };
                    let Some(&name) = names.get(&j) else { continue };
                    if row.split('\t').next() != Some(name) {
                        continue;
                    }
                    let Some(base) = decode(row) else { continue };
                    let Some(new) = by_name.get(name).and_then(|line| decode(line)) else {
                        continue;
                    };
                    if args[2] == "--family" {
                        if let Some(&floor) = row.split('\t').nth(1).and_then(|k| floors.get(k))
                            && let Some(fitted) = family::refine(&analyzer, &base, floor)
                        {
                            result.lock().unwrap()[j] = encode(row, &base, &fitted);
                            eprintln!("{j}\t{name}");
                        }
                        continue;
                    }
                    let Some(reference) = read_note(&folder.join(format!("{j}.f32"))) else {
                        continue;
                    };
                    let fitted = if paired {
                        if low_names.get(&j) != Some(&name) {
                            continue;
                        }
                        let Some(low) = read_note(&Path::new(&args[5]).join(format!("{j}.f32")))
                        else {
                            continue;
                        };
                        paired::improve(&analyzer, &reference, &low, &base)
                    } else if args[2] == "--attack" || args[2] == "--attack-low" {
                        articulation::restore(
                            &analyzer,
                            &reference,
                            &base,
                            args[2] == "--attack-low",
                        )
                        .unwrap_or_else(|| base.clone())
                    } else if args[2] == "--low" {
                        register::refine(&analyzer, &reference, &base)
                            .unwrap_or_else(|| base.clone())
                    } else {
                        let candidate = if args[2] == "-" {
                            base.clone()
                        } else {
                            voice::fit(&analyzer, &reference, &base, &new)
                        };
                        contour::refine(&analyzer, &reference, &candidate).unwrap_or(candidate)
                    };
                    if fitted.lab != base.lab {
                        let line = encode(row, &base, &fitted);
                        assert_eq!(decode(&line).unwrap().lab, fitted.lab);
                        result.lock().unwrap()[j] = line;
                        eprintln!("{j}\t{name}");
                    }
                }
            });
        }
    });
    let mut out = io::BufWriter::new(fs::File::create_new(&args[4])?);
    for line in result.into_inner().unwrap() {
        writeln!(out, "{line}")?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab::graph::{Input, Node};

    fn fixture() -> String {
        let mut p = lab::preset(0);
        let mut graph = lab::graph::Graph::empty();
        for (src, dst) in [
            (Node::Vco1, Input::Mix),
            (Node::Mix, Input::Vca),
            (Node::Env, Input::Gain),
            (Node::Vca, Input::Out),
        ] {
            graph.connect(src, dst, 1.).unwrap();
        }
        p.set_param(lab::CUSTOM_GRAPH, 1.);
        p.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
            .copy_from_slice(&graph.encoded());
        let values = (9..=11)
            .chain(159..=199)
            .chain(256..=351)
            .map(|k| format!("{k}={}", p.get_param(k)))
            .collect::<Vec<_>>()
            .join(" ");
        format!("Probe\tLead\t{values}")
    }
    #[test]
    fn native_cable_adjustments_preserve_program_identity_and_level() {
        let row = fixture();
        let base = decode(&row).unwrap();
        let adjusted = contour::sends(&base, [0.84, -0.12, 0.28]).unwrap();
        let saved = encode(&row, &base, &adjusted);
        assert!(saved.starts_with("Probe\tLead\t"));
        let loaded = decode(&saved).unwrap();
        assert_eq!(loaded.lab, adjusted.lab);
        assert_eq!((loaded.touch, loaded.gain), (base.touch, base.gain));
        let g = lab::LabPatch::from_params(&loaded).graph;
        assert_eq!(g.amount(Node::Mix, Input::Presence), 0.28);
        assert_eq!(g.amount(Node::Mix, Input::Body), -0.12);
        assert_eq!(g.amount(Node::Env, Input::Gain), 1.);
        assert_ne!(voice::render(&loaded, 9600), voice::render(&base, 9600));
    }
    #[test]
    fn bad_banks_and_silent_references_leave_the_source_alone() {
        let row = fixture();
        let base = decode(&row).unwrap();
        assert!(decode(&format!("{row} 170=0")).is_none());
        assert!(decode(&row.replace(" 351=", " 351=NaN ")).is_none());
        assert!(decode("Probe\tBass\t9=0").is_none());
        let zero = vec![[0.; 2]; 48000];
        let a = Analyzer::new();
        assert!(contour::refine(&a, &zero, &base).is_none());
        assert!(register::refine(&a, &zero, &base).is_none());
        let tone = voice::render(&base, 48000);
        assert_eq!(paired::improve(&a, &tone, &zero, &base).lab, base.lab);
        assert_eq!(paired::improve(&a, &zero, &tone, &base).lab, base.lab);
        assert_eq!(encode(&row, &base, &base), row);
    }
}
