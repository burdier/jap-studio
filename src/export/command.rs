use crate::actions::tokenize;
// Shared parser: preserves case/paths, supports quotes, and rejects ignored options.
use super::{BitDepth, ExportOptions, Format, Mp3Mode, Target};

impl ExportOptions {
    pub fn parse(command: &str) -> Result<Self, String> {
        Self::parse_with_defaults(command, &Self::default())
    }

    /// Explicit arguments override only the specified preferences.
    pub fn parse_with_defaults(command: &str, defaults: &Self) -> Result<Self, String> {
        let tokens = tokenize(command.trim().trim_start_matches(':'))?;
        if !tokens
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("export"))
        {
            return Err("Expected export".into());
        }
        let mut options = defaults.clone();
        let mut args = tokens.iter().skip(1);
        let mut target = None;
        let mut mp3_mode = false;
        while let Some(arg) = args.next() {
            let flag = arg.to_ascii_lowercase();
            if matches!(flag.as_str(), "-master" | "-individuals") {
                let selected = if flag == "-master" {
                    Target::Master
                } else {
                    Target::Individuals
                };
                if target.is_some_and(|old| old != selected) {
                    return Err("Choose either -master or -individuals for each export".into());
                }
                target = Some(selected);
                options.target = selected;
                continue;
            }
            if matches!(flag.as_str(), "-mono" | "-stereo") {
                options.mono = flag == "-mono";
                continue;
            }
            let value = args
                .next()
                .ok_or_else(|| format!("Missing value for {arg}"))?;
            match flag.as_str() {
                "-n" => {
                    let (name, suffix) = value
                        .rsplit_once('.')
                        .ok_or("Use -n name.wav or name.[mp3,wave]")?;
                    let suffix = suffix
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(suffix);
                    let mut formats = Vec::new();
                    for format in suffix.split(',') {
                        let format = match format.trim().to_ascii_lowercase().as_str() {
                            "wav" | "wave" => Format::Wav,
                            "aif" | "aiff" => Format::Aiff,
                            "flac" => Format::Flac,
                            "mp3" => Format::Mp3,
                            other => return Err(format!("Unknown format: {other}")),
                        };
                        if !formats.contains(&format) {
                            formats.push(format);
                        }
                    }
                    options.name = name.into();
                    options.formats = formats;
                }
                "-out" => options.directory = value.into(),
                "-sr" => {
                    options.sample_rate = value.parse().map_err(|_| "Use -sr 48000 (integer Hz)")?
                }
                "-bits" => {
                    options.bits = match value.to_ascii_lowercase().as_str() {
                        "16" => BitDepth::Int16,
                        "24" => BitDepth::Int24,
                        "32" => BitDepth::Int32,
                        "32f" => BitDepth::Float32,
                        _ => return Err("Bit depth: 16, 24, 32, or 32f".into()),
                    }
                }
                "-bitrate" | "-vbr" => {
                    if mp3_mode {
                        return Err("Choose either -bitrate (CBR) or -vbr, once".into());
                    }
                    mp3_mode = true;
                    options.mp3 = if flag == "-vbr" {
                        Mp3Mode::Vbr(value.parse().map_err(|_| "VBR: 0–9")?)
                    } else {
                        Mp3Mode::Cbr(
                            value
                                .parse()
                                .map_err(|_| "Bitrate in kbps: for example 320")?,
                        )
                    };
                }
                "-start" => options.start_beat = number(value)?,
                "-length" => {
                    options.length_beats = if value.eq_ignore_ascii_case("all") {
                        None
                    } else {
                        Some(number(value)?)
                    }
                }
                "-tail" => options.tail_seconds = number(value)?,
                "-master-fx" => {
                    options.master_fx = match value.to_ascii_lowercase().as_str() {
                        "on" => Some(true),
                        "off" => Some(false),
                        "auto" => None,
                        _ => return Err("Use -master-fx on|off|auto".into()),
                    }
                }
                "-lufs" => {
                    options.normalize_lufs = if value.eq_ignore_ascii_case("off") {
                        None
                    } else {
                        Some(number(value)?)
                    };
                }
                "-tp" | "-true-peak" => {
                    options.true_peak_limit_db = if value.eq_ignore_ascii_case("off") {
                        None
                    } else {
                        Some(number(value)?)
                    };
                }
                "-tracks" => {
                    options.tracks.clear();
                    if value.eq_ignore_ascii_case("all") {
                        continue;
                    }
                    for track in value.split(',') {
                        let index = track
                            .parse::<usize>()
                            .ok()
                            .and_then(|n| n.checked_sub(1))
                            .ok_or("Tracks are 1-based: -tracks 1,3")?;
                        if !options.tracks.contains(&index) {
                            options.tracks.push(index);
                        }
                    }
                }
                _ => return Err(format!("Unknown option: {arg}; see :export.help")),
            }
        }
        options.validate()?;
        Ok(options)
    }
}

fn number(value: &str) -> Result<f64, String> {
    value
        .parse()
        .map_err(|_| format!("Invalid number: {value}"))
}
