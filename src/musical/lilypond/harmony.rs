//! Common chord-mode triads and sevenths at sounding pitch.
use super::{Reader, events::interval};
impl Reader<'_> {
    pub(super) fn harmony(&mut self, root: (u8, bool)) -> Result<Vec<(u8, bool)>, String> {
        let quality = if self.eat(":")? { self.take()? } else { "" };
        let mut steps = match quality {
            "" | "maj" => vec![0, 4, 7],
            "m" => vec![0, 3, 7],
            "dim" => vec![0, 3, 6],
            "aug" => vec![0, 4, 8],
            "sus" => {
                self.eat("4")?;
                vec![0, 5, 7]
            }
            "7" if self.eat("+")? => vec![0, 4, 7, 11],
            "7" => vec![0, 4, 7, 10],
            "6" => vec![0, 4, 7, 9],
            "9" => vec![0, 4, 7, 10, 14],
            _ => return Err(format!("Unsupported chord quality {quality}")),
        };
        if matches!(quality, "m" | "maj" | "dim") && self.eat("7")? {
            steps.push(match quality {
                "maj" => 11,
                "dim" => 9,
                _ => 10,
            });
        }
        if quality == "m" && self.eat("5")? {
            self.expect("-")?;
            steps[2] = 6;
        }
        if quality == "6" {
            if self.eat(".")? {
                self.expect("9")?;
                steps.push(14);
            }
            if self.eat("^")? {
                match self.take()? {
                    "7" => {}
                    "5" => steps.retain(|&s| s != 7),
                    _ => return Err("Unsupported chord omission".into()),
                }
            }
        }
        let base = i32::from(root.0) + 12;
        if self.eat("/")? {
            let added = self.eat("+")?;
            let bass = interval(self.take()?, self.language)?;
            let step = (bass - base).rem_euclid(12);
            if !added {
                if steps.contains(&step) {
                    steps.retain(|&s| s != step);
                    for s in &mut steps {
                        if *s > step {
                            *s -= 12;
                        }
                    }
                }
            }
            steps.insert(0, step - 12);
        }
        steps
            .into_iter()
            .map(|s| {
                let p = base + s;
                if !(0..=127).contains(&p) {
                    return Err("Chord exceeds MIDI range".into());
                }
                Ok((p as u8, root.1))
            })
            .collect()
    }
}
