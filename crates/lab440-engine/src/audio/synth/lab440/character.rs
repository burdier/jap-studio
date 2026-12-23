pub(super) use crate::primitives::lab440::character::Character;
#[cfg(test)]
mod tests {
    use crate::audio::synth::NativeSynthEngine;
    use crate::devices::lab440 as lab;
    #[test]
    fn lab440_character_renders_repeatably_and_velocity_changes_timbre() {
        fn play(block: usize, velocity: u8, depth: f32) -> Vec<f32> {
            let mut patch = lab::preset(lab::MEDIANOCHE);
            patch.set_param(lab::STRIKE, depth);
            let mut engine = NativeSynthEngine::new(patch, 48000);
            let mut a = vec![0.; 16384];
            let mut b = a.clone();
            engine.note_on(64, velocity, 0.);
            for (l, r) in a.chunks_mut(block).zip(b.chunks_mut(block)) {
                engine.render(l, r);
            }
            assert!(a.iter().zip(&b).any(|(&x, &y)| (x - y).abs() > 0.005));
            engine.control_param(lab::OUTPUT_CONNECTED, 0.);
            engine.render(&mut b[..1024], &mut [0.; 1024]);
            assert!(b[..1024].iter().all(|v| *v == 0.));
            a
        }
        let loud = play(64, 120, 0.7);
        assert_eq!(loud, play(373, 120, 0.7));
        let brightness = |a: &[f32]| {
            a.windows(2).map(|v| (v[1] - v[0]).powi(2)).sum::<f32>()
                / a.iter().map(|x| x * x).sum::<f32>()
        };
        assert!(brightness(&loud) > 1.3 * brightness(&play(128, 40, 0.7)));
        assert!(
            (brightness(&play(64, 40, 0.)) / brightness(&play(64, 120, 0.)) - 1.).abs() < 0.001
        );
    }
}
