//! Compare independent MIDI references, imported event lists and compiled notation.
use elevate::musical::fidelity::{Event, compare, midi};
use std::{fs, io, path::Path};

fn read(path: &Path) -> Result<Vec<Event>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if path.extension().is_some() {
        return midi(&bytes);
    }
    String::from_utf8(bytes)
        .map_err(|e| e.to_string())?
        .lines()
        .map(|l| {
            let mut fields = l.split_whitespace();
            Ok((
                fields.next().and_then(|s| s.parse().ok()).ok_or("start")?,
                fields.next().and_then(|s| s.parse().ok()).ok_or("pitch")?,
                fields
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("duration")?,
            ))
        })
        .collect()
}

fn main() -> io::Result<()> {
    for line in io::stdin().lines() {
        let line = line?;
        let (a, b) = line
            .split_once('\t')
            .ok_or_else(|| io::Error::other("Missing input"))?;
        match (read(Path::new(a)), read(Path::new(b))) {
            (Ok(a), Ok(b)) => {
                let c = compare(&a, &b);
                println!(
                    "{}\t{}\t{}\t{}\t{:?}\t{:?}",
                    c.expected,
                    c.actual,
                    c.attacks,
                    c.exact,
                    c.missing.first(),
                    c.extra.first()
                );
            }
            (Err(e), _) | (_, Err(e)) => println!("error {e}"),
        }
    }
    Ok(())
}
