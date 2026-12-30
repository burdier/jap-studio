//! Hay Guitar editor actions. Only patch lanes belong to the project.
use super::DawApp;
use elevate::devices::synth::{SynthParams, guitar as g};
use gpui::{Bounds, Context, Pixels, Point};

#[derive(Default)]
pub(super) struct Panel {
    pub playing: bool,
    pub pick: bool,
    pub size: (f32, f32),
    pub last: Option<(usize, u8)>,
    drag: Option<Drag>,
}
#[derive(Clone, Copy)]
enum Drag {
    Capo,
    Pick,
    Soundhole,
}

pub(super) fn fret_x(f: u8) -> f32 {
    201. + 861. * 2f32.powf(-(f as f32) / 12.)
}
pub(super) fn spacing(x: f32) -> f32 {
    13. - 5. * (x - 201.) / 861.
}
pub(super) fn name(n: u8) -> &'static str {
    [
        "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
    ][n as usize % 12]
}
pub(super) fn chord(i: usize, capo: u8) -> String {
    format!(
        "{}{}",
        name([0, 2, 4, 11][i] + capo),
        ["maj7", "", "m7", "m7"][i]
    )
}

impl DawApp {
    pub(super) fn guitar_param(&mut self, id: u16, v: f32) {
        if self.synth.params.get_param(id) == v {
            return;
        }
        self.set_synth_voice_param(id, v);
        self.synth_ui.guitar.last = None;
        self.refresh_project_dirty();
    }
    pub(super) fn guitar_command(&mut self, cmd: u16, value: f32) {
        let id = self.active_synth_id;
        if !self.is_guitar(id) {
            return;
        }
        if let Some(player) = &self.player
            && player.has_instrument(id)
        {
            if !player.send_synth_control(id, cmd, value) {
                self.status_message = "Hay Guitar · audio queue full".into();
                return;
            }
        } else {
            let Some(track) = self.synth_track() else {
                return;
            };
            if cmd != g::MUTE
                && let Err(e) = self.synth.start(
                    self.track_gain(track),
                    self.utility.clone(),
                    self.track_pan(track),
                    self.track_fx_gain(track),
                )
            {
                self.report_audio_output_error(format!("Hay Guitar · {e}"));
                return;
            }
            self.synth.update_live_voice_param(cmd, value);
        }
        if cmd == g::PLAY || cmd == g::MUTE {
            self.synth_ui.guitar.playing = cmd == g::PLAY && value > 0.;
            self.synth_ui.guitar.last = None;
        }
        if cmd == g::STRUM {
            self.synth_ui.guitar.last = None;
        }
    }
    pub(super) fn stop_guitar_preview(&mut self) {
        if self.synth_ui.guitar.playing {
            self.guitar_command(g::MUTE, 0.);
        }
        self.synth_ui.guitar = Panel::default();
    }
    pub(super) fn guitar_pluck(&mut self, s: usize, relative: u8) {
        self.guitar_command(g::PLUCK, (s * 32 + relative as usize) as f32);
        self.synth_ui.guitar.last = Some((s, relative));
    }
    pub(super) fn end_guitar_touch(&mut self) {
        self.synth_ui.guitar.drag = None;
    }
    pub(super) fn guitar_touch(&mut self, b: Bounds<Pixels>, point: Point<Pixels>, down: bool) {
        let scale = (f32::from(b.size.width) / 1250.).min(f32::from(b.size.height) / 436.);
        if scale <= 0. {
            return;
        }
        let x = 625. + (f32::from(point.x - b.origin.x) - f32::from(b.size.width) * 0.5) / scale;
        let y = (f32::from(point.y - b.origin.y) - f32::from(b.size.height) * 0.5) / scale;
        let panel = &mut self.synth_ui.guitar;
        if down {
            panel.last = None;
            panel.drag = if panel.pick && (fret_x(20) - 2.0..1080.).contains(&x) && y.abs() < 44. {
                Some(Drag::Pick)
            } else if (fret_x(12) - 17.0..1090.).contains(&x) && y.abs() < 87. {
                Some(Drag::Capo)
            } else if (168.0..fret_x(12) - 17.).contains(&x) && y.abs() < 78. {
                Some(Drag::Soundhole)
            } else {
                None
            };
        }
        let fret = (12. * (861. / (x - 201.).max(1.)).log2())
            .ceil()
            .clamp(0., 20.) as u8;
        let string = (y / spacing(x) + 2.5).round() as i32;
        let capo = g::capo(&self.synth.params);
        match panel.drag {
            Some(Drag::Capo) => self.guitar_param(
                g::CAPO,
                if x > 1058. {
                    0.
                } else {
                    fret.clamp(1, 12) as f32 / 12.
                },
            ),
            Some(Drag::Pick) if fret >= capo => {
                let s = string.clamp(0, 5) as usize;
                if panel.last != Some((s, fret - capo)) {
                    self.guitar_pluck(s, fret - capo);
                }
            }
            Some(Drag::Soundhole) if (0..6).contains(&string) => {
                let mut previous = panel.last.map_or(string - 1, |(s, _)| s as i32);
                while previous != string {
                    previous += (string - previous).signum();
                    self.guitar_pluck(previous as usize, 0);
                }
            }
            _ => {}
        }
    }
    pub(super) fn save_guitar_loop(&mut self, cx: &mut Context<Self>) {
        let params = self.synth.snapshot();
        let dir = dirs::audio_dir()
            .filter(|p| p.is_dir())
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&dir, Some("Hay Guitar - 100 BPM.wav"));
        let worker = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let message = match prompt.await {
                Ok(Ok(Some(mut path))) => {
                    if path.extension().is_none() {
                        path.set_extension("wav");
                    }
                    worker
                        .spawn(async move {
                            match super::clip_actions::write_new_wav_f32(
                                &path,
                                48000,
                                &loop_frames(params),
                            ) {
                                Ok(()) => format!("Hay Guitar · {}", path.display()),
                                Err(e) => format!("Hay Guitar · {e}"),
                            }
                        })
                        .await
                }
                Ok(Ok(None)) => return,
                _ => "Hay Guitar · no se pudo abrir el diálogo de guardado".into(),
            };
            let _ = this.update(cx, |this, cx| {
                this.status_message = message;
                cx.notify();
            });
        })
        .detach();
    }
}

// Print a complete second pass so the first beat contains the preceding tail.
fn loop_frames(p: SynthParams) -> Vec<[f32; 2]> {
    let mut engine = lab440_engine::audio::synth::NativeSynthEngine::new(p, 48000);
    engine.control_param(g::PLAY, 1.);
    let mut l = vec![0.; 230400];
    let mut r = l.clone();
    for _ in 0..2 {
        engine.render(&mut l, &mut r);
    }
    l.into_iter().zip(r).map(|(a, b)| [a, b]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guitar_loop_is_two_bars_of_stereo_and_changes_with_the_patch() {
        let mut p = g::preset();
        let steel = loop_frames(p.clone());
        p.body = 1.;
        let nylon = loop_frames(p.clone());
        p.motion = 1.;
        let funk = loop_frames(p);
        for take in [&steel, &nylon, &funk] {
            assert_eq!(take.len(), 8 * 60 * 48000 / 100);
            assert!(take.iter().flatten().all(|x| x.is_finite() && x.abs() < 1.));
            assert!(take.iter().any(|[l, r]| (l - r).abs() > 0.001));
            assert!(
                take.chunks(28800)
                    .all(|beat| beat.iter().flatten().any(|x| x.abs() > 0.01))
            );
        }
        assert!(steel != nylon && nylon != funk);
    }
}
