//! Batch adapter for scripts/fidelity. Output is generated notation, never source text.
use elevate::musical::{lilypond, notation::Score};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

fn project(source: &Path, dir: &Path) -> Result<(), String> {
    let data = fs::read_to_string(source).map_err(|e| e.to_string())?;
    let score = lilypond::parse(&data, "Audit")?;
    let mut notes = String::new();
    let mut music = String::from("\\version \"2.24.0\"\n\\score { <<\n");
    for part in &score.parts {
        for n in part.pattern.notes() {
            notes.push_str(&format!("{} {} {}\n", n.start.0, n.pitch, n.duration.0));
        }
        let reading = part.reading;
        let text = Score::project(
            &part.pattern,
            score.meter.unwrap_or_default(),
            reading.bass,
            None,
            reading.piano,
        )
        .lilypond(false)?;
        let (_, body) = text.split_once("\n\\new ").ok_or("Missing staff")?;
        music.push_str("\\new ");
        music.push_str(body);
    }
    music.push_str(">> \\layout {} \\midi {} }\n");
    fs::write(dir.join("notes"), notes).map_err(|e| e.to_string())?;
    fs::write(dir.join("score.ly"), music).map_err(|e| e.to_string())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    for line in io::stdin().lines() {
        let name = line?;
        let path = Path::new(&name);
        if !path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err(io::Error::other("Invalid corpus path"));
        }
        let dir = Path::new(&args[2]).join(path);
        fs::create_dir_all(&dir)?;
        let result = project(&Path::new(&args[1]).join(path), &dir);
        writeln!(
            io::stdout(),
            "{}\t{}",
            name,
            result.err().unwrap_or_default().replace(['\n', '\t'], " ")
        )?;
    }
    Ok(())
}
