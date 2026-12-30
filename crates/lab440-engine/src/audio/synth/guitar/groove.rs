//! Original two-bar auditions at 100 BPM, compiled once outside the callback.
use super::{A, D, E};
pub(super) const SHAPES: [[i32; 6]; 4] = [
    [0, 0, 0, 2, 3, -1],
    [2, 3, 2, 0, -1, -1],
    [0, 3, 0, 2, 2, 0],
    [2, 0, 2, 0, 2, -1],
];

pub(super) fn pattern(rate: u32, style: usize) -> Vec<(usize, E)> {
    let step_frames = rate as f64 * 0.15;
    let mut ev = Vec::new();
    let mut id = style as u64 * 256;
    for (bar, &chord) in SHAPES.iter().enumerate() {
        let root = [5, 4, 6, 5][bar];
        let mut hit = |step: f64, s: usize, f: i32, v: f32, len: f64, a: A, d: D| {
            let t = ((bar as f64 * 8. + step) * step_frames).round() as usize;
            id += 1;
            ev.push((
                t,
                E::NoteOn {
                    event_id: id,
                    pitch_semitones: super::ctl::OPEN[s - 1] as f32 + f as f32,
                    velocity: v,
                    articulation: a,
                    string: Some(s as u8),
                    fret: Some(f),
                    pick_direction: d,
                    harmonic_node: 0,
                },
            ));
            ev.push((
                t + (len * step_frames) as usize,
                E::NoteOff {
                    event_id: id,
                    release_velocity: 0.52,
                },
            ));
        };
        if style == 0 {
            hit(0.0, root, chord[root - 1], 0.65, 2.3, A::PalmMute, D::Thumb);
            hit(0.10, 3, chord[2], 0.54, 1.36, A::Normal, D::Finger);
            hit(1.09, 2, chord[1], 0.69, 1.6, A::Normal, D::Up);
            hit(2.0, 1, chord[0], 0.84, 1.17, A::Normal, D::Down);
            hit(2.05, 3, chord[2], 0.59, 1.0, A::Normal, D::Finger);
            hit(3.12, 2, chord[1], 0.42, 0.5, A::DeadNote, D::Up);
            hit(4.01, 3, chord[2], 0.57, 1.55, A::PalmMute, D::Down);
            if bar % 2 == 0 {
                hit(4.98, 1, 0, 0.77, 1.94, A::Normal, D::Up);
                hit(5.62, 1, 2, 0.68, 1.16, A::Hammer, D::Up);
                hit(6.06, 2, chord[1], 0.6, 1.08, A::Normal, D::Finger);
                hit(7.06, 1, 0, 0.56, 0.75, A::Normal, D::Up);
            } else {
                hit(5.08, 1, chord[0], 0.82, 0.99, A::Normal, D::Up);
                hit(5.14, 2, chord[1], 0.64, 0.88, A::Normal, D::Up);
                hit(6.03, 3, chord[2], 0.52, 0.45, A::DeadNote, D::Down);
                hit(
                    7.06,
                    2,
                    if bar == 1 { 3 } else { 0 },
                    0.68,
                    0.74,
                    A::Normal,
                    D::Finger,
                );
            }
        } else {
            for (step, strings, vel, duration, art) in [
                (0.0, &[root][..], 0.67, 1.25, A::PalmMute),
                (1.08, &[3, 2], 0.48, 0.41, A::DeadNote),
                (2.02, &[1, 2, 3], 0.81, 0.85, A::Normal),
                (3.15, &[3], 0.5, 0.54, A::PalmMute),
                (4.08, &[2], 0.48, 0.4, A::DeadNote),
                (5.04, &[3, 2, 1], 0.74, 0.74, A::Normal),
                (6.0, &[3, 2], 0.59, 0.75, A::PalmMute),
                (
                    7.1,
                    &[1, 2],
                    if bar % 2 == 0 { 0.41 } else { 0.74 },
                    0.61,
                    if bar % 2 == 0 { A::DeadNote } else { A::Normal },
                ),
            ] {
                for (j, &s) in strings.iter().enumerate() {
                    hit(
                        step + j as f64 * 0.044,
                        s,
                        chord[s - 1],
                        vel - j as f32 * 0.042,
                        duration,
                        art,
                        if strings[0] == 1 { D::Up } else { D::Down },
                    );
                }
            }
        }
    }
    ev.sort_by_key(|e| e.0);
    ev
}
