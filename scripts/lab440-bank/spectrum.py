"""Extract a compact analog approximation. No source audio leaves the converter."""
import base64
import cmath
import math
import struct
from bisect import bisect_right

N = 128
KERNEL = [[cmath.exp(-2j * math.pi * k * n / N) for n in range(N)]
          for k in range(1, 17)]


def unit(x):
    return max(0., min(1., x))


def pcm(data, code):
    raw = base64.b64decode(data, validate=True)
    return struct.unpack(f"<{len(raw) // struct.calcsize(code)}{code}", raw)


def cycle(data, start, size):
    if size <= 0 or len(data) < 2:
        raise ValueError("missing wave data")
    return [data[int(start + size * i / N) % len(data)] for i in range(N)]


def frame(component, key):
    if "wave_data" in key:
        data = pcm(key["wave_data"], "f")
        return cycle(data, 0, len(data))
    if "line" in key:
        pts = key["line"]["points"]
        xs = pts[::2]
        ys = pts[1::2]
        result = []
        for i in range(N):
            x = i / N
            j = max(0, min(len(xs) - 2, bisect_right(xs, x) - 1))
            blend = unit((x - xs[j]) / max(1e-8, xs[j+1] - xs[j]))
            result.append((1-blend) * ys[j] + blend * ys[j+1])
        return result
    data = pcm(component["audio_file"], "h")
    return cycle(data, key["start_position"], key.get("window_size", component.get("window_size", 2048)))


def partials(wave):
    # Magnitudes are invariant to a circular shift of the waveform.
    return [abs(sum(x * y for x, y in zip(wave, row))) for row in KERNEL]


def fit(h):
    """Project harmonic magnitudes onto four source families, preserving brightness."""
    if not all(math.isfinite(x) for x in h) or max(h) <= 1e-9:
        raise ValueError("silent wave frame")
    # Perceptual tilt limits the influence of high, isolated partials.
    norm = max(h[0], max(h) * 0.7)
    residual = [min(x / norm, 1.) for x in h]
    gains = [0.] * 4
    bases = [[1. if k == 1 else 0. for k in range(1, 17)],
             [k % 2 / k**2 for k in range(1, 17)],
             [k % 2 / k for k in range(1, 17)],
             [1 / k for k in range(1, 17)]]
    # Cyclic nonnegative least squares, coordinate updates after removing the
    # common fundamental so the sine term directly absorbs the remainder.
    for _ in range(12):
        for j in (3, 2, 1):
            b = bases[j][1:]
            delta = sum(x * y for x, y in zip(b, residual[1:])) / sum(x*x for x in b)
            delta = max(-gains[j], delta)
            gains[j] += delta
            for k, value in enumerate(b, 1):
                residual[k] -= value * delta
    gains[0] = max(0., 1. - sum(gains))
    sine, triangle, pulse, saw = gains
    mix = pulse / max(1e-9, triangle + pulse)
    return sine, saw / max(1e-9, sum(gains[1:])), mix


def table_partials(wavetable, position, limits):
    spectra = []
    for group in wavetable.get("groups", []):
        components = group.get("components", [])
        if len(components) > 1:
            limits.add("table modifiers omitted")
        if not components or not components[0].get("keyframes"):
            continue
        comp = components[0]
        keys = sorted(comp["keyframes"], key=lambda k: k["position"])
        index = bisect_right([k["position"] for k in keys], position)
        left, right = keys[max(0, index-1)], keys[min(len(keys)-1, index)]
        h = partials(frame(comp, left))
        if right is not left:
            t = unit((position - left["position"]) / max(1, right["position"] - left["position"]))
            h = [(1-t)*a + t*b for a, b in zip(h, partials(frame(comp, right)))]
        spectra.append(h)
    if not spectra:
        raise ValueError("empty table")
    return [sum(band) for band in zip(*spectra)]


def table(wavetable, position, limits):
    return fit(table_partials(wavetable, position, limits))


def sample_body(sample):
    """Estimate pitch and periodic energy from an active 120 ms region."""
    data = pcm(sample["samples"], "h")
    step = max(1, round(sample["sample_rate"] / 6000))
    rate = sample["sample_rate"] / step
    data = data[::step]
    if len(data) < 64:
        raise ValueError("short sample")
    window = min(len(data), int(rate * .12))
    start = max(range(0, len(data) - window + 1, max(1, window // 2)),
                key=lambda i: sum(x*x for x in data[i:i+window]))
    segment = data[start:start+window]
    mean = sum(segment) / window
    x = [v - mean for v in segment]
    scores = []
    for lag in range(1, min(window // 3, round(rate / 30))):
        a, b = x[lag:], x[:-lag]
        dot = sum(v*w for v, w in zip(a, b))
        scores.append(dot / max(1., math.sqrt(sum(v*v for v in a) * sum(w*w for w in b))))
    peaks = [(c, i+1) for i, c in enumerate(scores)
             if 2 < i < len(scores)-1 and scores[i-1] < c >= scores[i+1]]
    high = max([c for c, _ in peaks], default=0)
    if high < .3:
        return 0., (0., 0., 0.), 1.
    score, lag = next(p for p in peaks if p[0] >= .9 * high)
    key = 69 + 12 * math.log2(rate / lag / 440)
    return key - 60, fit(partials(cycle(x, 0, lag))), unit(1. - score)
