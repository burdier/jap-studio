//! Optional signed audio sends into the same amplifier as the dry cable.
use super::Filter;
use crate::devices::lab440::graph::{Graph, Input};

#[derive(Clone, Copy, Default)]
struct Band {
    filter: Filter,
    g: f64,
    denominator: f64,
    scale: f64,
    low_weight: f32,
}

impl Band {
    fn configure(
        &mut self,
        connected: bool,
        low_weight: f32,
        rate: f64,
        hz: f64,
        q: f64,
        gain: f64,
    ) {
        self.low_weight = low_weight;
        if !connected && low_weight == 0. {
            *self = Self::default();
        } else if self.g == 0. {
            // The TPT state-variable band peaks at Q. Normalize before
            // applying the fixed send gain. Sample rate is fixed per voice.
            self.g = (std::f64::consts::PI * hz / rate).tan();
            self.denominator = 1. + self.g * (self.g + q.recip());
            self.scale = gain / q;
        }
    }

    #[inline]
    fn tick(&mut self, mut x: f32, low: Input, sum: &impl Fn(Input) -> f32) -> f32 {
        if self.low_weight != 0. {
            x += self.low_weight * sum(low);
        }
        let (_, band) = self.filter.step(f64::from(x), self.g, self.denominator);
        (self.scale * band) as f32
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sends {
    body: Band,
    presence: Band,
}

impl Sends {
    pub(super) fn new(rate: f64, graph: &Graph, note: f64) -> Self {
        let mut sends = Self::default();
        sends.configure(rate, graph, note);
        sends
    }

    pub(super) fn configure(&mut self, rate: f64, graph: &Graph, note: f64) {
        // Only the struck key sets the register. Bends and vibrato leave the
        // balance intact. Smoothstep has zero slope at both octave limits.
        let x = ((60. - note) as f32 / 12.).clamp(0., 1.);
        let weight = x * x * (3. - 2. * x);
        let low = |jack| if graph.connected(jack) { weight } else { 0. };
        self.body.configure(
            graph.connected(Input::Body),
            low(Input::BodyLow),
            rate,
            360.,
            0.75,
            2.,
        );
        self.presence.configure(
            graph.connected(Input::Presence),
            low(Input::PresenceLow),
            rate,
            2700.,
            0.95,
            5.,
        );
    }

    #[inline]
    pub(super) fn mix(&mut self, sum: impl Fn(Input) -> f32) -> f32 {
        let mut y = sum(Input::Vca);
        if self.body.g != 0. {
            y += self.body.tick(sum(Input::Body), Input::BodyLow, &sum);
        }
        if self.presence.g != 0. {
            y += self
                .presence
                .tick(sum(Input::Presence), Input::PresenceLow, &sum);
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::lab440::graph::Node;
    use std::f64::consts::TAU;

    #[test]
    fn signed_returns_have_their_peak_at_the_marked_frequency() {
        for rate in [8_000., 44_100., 48_000., 96_000.] {
            for (jack, hz, gain) in [(Input::Body, 360., 2.), (Input::Presence, 2700., 5.)] {
                let mut graph = Graph::empty();
                graph.connect(Node::Mix, jack, 1.).unwrap();
                let response = |freq: f64, amount: f32| {
                    let mut sends = Sends::new(rate, &graph, 48.);
                    let mut energy = 0.;
                    let mut dry = 0.;
                    for i in 0..(rate as usize / 5) {
                        let x = (TAU * freq * i as f64 / rate).sin() as f32;
                        let y = sends.mix(|input| if input == jack { amount * x } else { x });
                        if i >= rate as usize / 10 {
                            energy += f64::from(y).powi(2);
                            dry += f64::from(x).powi(2);
                        }
                    }
                    (energy / dry).sqrt()
                };
                assert!((response(hz, 1.) - (1. + gain)).abs() < 1e-5);
                // A return with opposite polarity should null a coherent
                // direct tone at the center, without a hidden phase delay.
                assert!(response(hz, -1. / gain as f32) < 1e-5);
                assert!(response(hz / 8., 1.) < 1.5);
                if rate > hz * 8. {
                    assert!(response(hz * 4., 1.) < 2.);
                }
            }
        }
    }

    #[test]
    fn low_returns_share_the_band_and_fade_during_the_octave_below_middle_c() {
        for (normal, low) in [
            (Input::Body, Input::BodyLow),
            (Input::Presence, Input::PresenceLow),
        ] {
            let mut graph = Graph::empty();
            graph.connect(Node::Vco1, low, -0.25).unwrap();
            graph.connect(Node::Vca, Input::Out, 1.).unwrap();
            assert!(graph.audible());
            for key in [60., 84.] {
                let mut high = Sends::new(48000., &graph, key);
                assert_eq!(
                    high.mix(|jack| {
                        assert_eq!(jack, Input::Vca);
                        0.1
                    }),
                    0.1
                );
            }
            graph.connect(Node::Vco2, normal, 0.25).unwrap();
            let mut direct = graph;
            direct.disconnect(Node::Vco1, low);
            for (key, weight) in [
                (24., 1.),
                (48., 1.),
                (51., 0.84375),
                (54., 0.5),
                (57., 0.15625),
                (60., 0.),
                (84., 0.),
            ] {
                let mut sends = Sends::new(48000., &graph, key);
                let mut reference = Sends::new(48000., &direct, key);
                for i in 0..128 {
                    let x = if i == 0 { 0.25 } else { 0. };
                    let result = sends.mix(|jack| {
                        if jack == normal {
                            x
                        } else if jack == low {
                            -x
                        } else {
                            0.
                        }
                    });
                    let expected = reference.mix(|jack| {
                        if jack == normal {
                            x * (1. - weight)
                        } else {
                            0.
                        }
                    });
                    assert_eq!(
                        result.to_bits(),
                        expected.to_bits(),
                        "key {key}, sample {i}"
                    );
                }
            }
        }
    }

    #[test]
    fn unplugged_bands_skip_their_inputs_and_discard_their_charge() {
        let mut graph = Graph::empty();
        let mut sends = Sends::new(48000., &graph, 48.);
        for jack in [Input::Body, Input::Presence] {
            graph.connect(Node::Vco1, jack, 1.).unwrap();
            sends.configure(48000., &graph, 48.);
            assert!(sends.mix(|j| f32::from(j == jack)) > 0.);
            graph.disconnect(Node::Vco1, jack);
            sends.configure(48000., &graph, 48.);
            let dry = sends.mix(|j| {
                assert_eq!(j, Input::Vca);
                -0.
            });
            assert_eq!(dry.to_bits(), (-0_f32).to_bits());
            graph.connect(Node::Vco1, jack, 1.).unwrap();
            sends.configure(48000., &graph, 48.);
            assert_eq!(sends.mix(|_| 0.), 0.);
            graph.disconnect(Node::Vco1, jack);
        }
    }
}
