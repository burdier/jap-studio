//! Four-point Lagrange interpolation for fractional taps. No additional
//! lookahead. When the newest neighbour is unavailable use the original pair.
#[inline]
pub(super) fn cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let slope = c - b;
    let curvature = (c - b) - (b - a);
    let third = (d - c) - (c - b) - curvature;
    b + t * (slope + (t - 1.) * (curvature * 0.5 + (t + 1.) * third / 6.))
}

#[inline]
pub(super) fn read(buf: &[f32], write: usize, delay: f32) -> f32 {
    let len = buf.len();
    let delay = delay.clamp(1., (len - 2) as f32);
    let n = delay as usize;
    let t = delay - n as f32;
    let pos = write + len - n;
    let b = buf[pos % len];
    if t == 0. {
        return b;
    }
    let c = buf[(pos - 1) % len];
    if n < 2 || n + 2 >= len {
        return b + (c - b) * t;
    }
    cubic(buf[(pos + 1) % len], b, c, buf[(pos - 2) % len], t)
}
