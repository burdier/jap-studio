//! 97-tap Blackman-windowed sinc. Cutoff is 0.222 cycles at 2x.
//! The narrower transition rejects partials just over the host Nyquist
//! frequency before they can fold into the audible band.
//! h[k] = sinc(2 fc k) (0.42 + 0.5 cos(πk/48) + 0.08 cos(πk/24)),
//! normalized to unity DC. Store the symmetric half, including the center.
const TAPS: [f64; 49] = [
    7.6439855748932588e-20,
    1.0536294838426384e-06,
    1.0432409192070621e-05,
    -1.5624070776082122e-06,
    -4.5422545191922545e-05,
    -2.1105511730121635e-05,
    9.9099224317600256e-05,
    9.4066765930565842e-05,
    -1.4701235159720526e-04,
    -2.3842986772941311e-04,
    1.4434324076239755e-04,
    4.5710552544590458e-04,
    -2.9519456159176038e-05,
    -7.2079229438310366e-04,
    -2.6394812985516234e-04,
    9.5605269967503827e-04,
    7.8613699230145324e-04,
    -1.0412290432063750e-03,
    -1.5416860806028783e-03,
    8.1625044732104503e-04,
    2.4586955750852350e-03,
    -1.1043828779649061e-04,
    -3.3644967478479197e-03,
    -1.2117693257858609e-03,
    3.9786039247691985e-03,
    3.1927950745981779e-03,
    -3.9315051029668114e-03,
    -5.7224779059762559e-03,
    2.8130174889385681e-03,
    8.4910429150393436e-03,
    -2.4654043397576733e-04,
    -1.0967114427072010e-02,
    -4.0225399926849658e-03,
    1.2406598596434108e-02,
    1.0042490425726837e-02,
    -1.1884454049171945e-02,
    -1.7595748575323880e-02,
    8.3165003196277731e-03,
    2.6182631886506248e-02,
    -3.8503491625358242e-04,
    -3.5058849615189208e-02,
    -1.3880215286039863e-02,
    4.3326031736998963e-02,
    3.8832124644025592e-02,
    -5.0062048466272421e-02,
    -9.0226450389260915e-02,
    5.4467589622382684e-02,
    3.1284724577990192e-01,
    4.4400096456937260e-01,
];

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Output {
    ring: [f64; 194],
    head: usize,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            ring: [0.; 194],
            head: 0,
        }
    }
}
impl Output {
    #[inline]
    fn push(&mut self, x: f64) {
        self.head = if self.head == 0 { 96 } else { self.head - 1 };
        self.ring[self.head] = x;
        self.ring[self.head + 97] = x;
    }
    #[inline]
    pub(super) fn down(&mut self, a: f64, b: f64) -> f64 {
        self.push(a);
        let s = &self.ring[self.head..self.head + 97];
        let mut acc = [0.; 4];
        for i in (0..48).step_by(4) {
            for j in 0..4 {
                acc[j] += TAPS[i + j] * (s[i + j] + s[96 - i - j]);
            }
        }
        let result = (acc[0] + acc[1]) + (acc[2] + acc[3]) + TAPS[48] * s[48];
        self.push(b);
        result
    }
}
