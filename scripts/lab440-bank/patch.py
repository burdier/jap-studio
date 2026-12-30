"""Offline voicing for the normalized Lab 440 parameter and cable protocol."""
import itertools
import math
from collections import Counter
from dataclasses import dataclass

from spectrum import table, table_partials, fit, unit, sample_body


def norm(value, low, high):
    return unit(math.log(max(value, low) / low) / math.log(high / low))


def period(s, key):
    # Vital's sync menu: 6 whole, 7 half, 8 quarter, 9 eighth.
    # https://github.com/mtytel/vital/blob/main/src/interface/look_and_feel/synth_strings.h
    sync = int(s.get(key+"_sync", 0))
    if not sync:
        return 2 ** -s.get(key+"_frequency", 1), None
    beats = 2 ** (8-s.get(key+"_tempo", 8)) * {2: 1.5, 3: 2/3}.get(sync, 1)
    return beats / 2, beats  # unsynced LFO reference = 120 BPM


def routes(s, limits):
    active = []
    # A number of banks route velocity or macros to the *depth* of an
    # envelope that opens a muted oscillator. Resolve depth controls first.
    for i, m in enumerate(s.get("modulations", []), 1):
        src, dst = m.get("source", ""), m.get("destination", "")
        k = f"modulation_{i}_"
        if not (dst.startswith("modulation_") and dst.endswith("_amount")) or s.get(k+"bypass"):
            continue
        v = s.get(src, 0.) if src.startswith("macro_control_") else {
            "velocity": .75, "mod_wheel": 0., "pressure": 0.
        }.get(src, .5)
        if s.get(k+"bipolar"):
            v -= .5
        s[dst] = max(-1., min(1., s.get(dst, 0.) + 2 * v * s.get(k+"amount", 0.)))
        limits.add("nested modulation depth frozen")
    for i, m in enumerate(s.get("modulations", []), 1):
        src, dst = m.get("source", ""), m.get("destination", "")
        k = f"modulation_{i}_"
        amount = s.get(k+"amount", 0)
        if not (amount and src and dst) or s.get(k+"bypass", 0):
            continue
        bipolar = s.get(k+"bipolar", 0) > .5
        if s.get(k+"power") or s.get(k+"stereo"):
            limits.add("linear mono modulation")
        if dst.startswith("modulation_") and dst.endswith("_amount"):
            continue
        if src.startswith("macro_control_"):
            limits.add("macro positions frozen")
            v = s.get(src, 0) - (.5 if bipolar else 0)
            ranges = {"cutoff": 128, "wave_frame": 256, "transpose": 96, "tune": 2,
                      "drive": 24, "attack": 2.38, "decay": 2.38, "release": 2.38}
            if dst in s and isinstance(s[dst], (float, int)):
                width = next((width for suffix, width in ranges.items()
                              if dst.endswith("_"+suffix)), 1)
                s[dst] += v * amount * width
        else:
            active.append((src, dst, amount, bipolar))
    return active


@dataclass
class Layer:
    name: str
    level: float
    pitch: float
    shape: tuple
    destination: int


def sources(s, mods, limits):
    layers = []
    upper = []
    noise = 0
    get = s.get
    for i in range(1, 4):
        k = f"osc_{i}_"
        if not get(k+"on", 0):
            continue
        level = unit(get(k+"level", .7))
        if level < .02:
            level = unit(max([0.] + [abs(a)*.5 for _, d, a, _ in mods if d == k+"level"]))
        if level < .005:
            continue
        h = None
        try:
            h = table_partials(s["wavetables"][i-1], get(k+"wave_frame", 0), limits)
            wave = fit(h)
        except (ValueError, KeyError, IndexError, TypeError):
            limits.add("unreadable table replaced with saw")
            h = None
            wave = (0., 1., 0.)
        if get(k+"distortion_type", 0) or get(k+"spectral_morph_type", 0):
            limits.add("spectral warping omitted")
        if not get(k+"midi_track", 1):
            limits.add("fixed oscillator now tracks MIDI")
        pitch = get(k+"transpose", 0) + get(k+"tune", 0)
        layers.append(Layer(k, level, pitch, wave, int(get(k+"destination", 0))))
        # A basis with a mandatory fundamental can turn an overtone-led
        # wavetable into a sub. Reserve spare VCOs for its dominant partials.
        # Only split static layers so the original pitch routes stay intact.
        if h and h[0] < 0.25 * max(h) and not any(d.startswith(k) for _, d, _, _ in mods):
            for harmonic in (2, 3, 4):
                strength = h[harmonic-1] / max(h)
                if strength >= 0.65:
                    upper.append((strength*level, len(layers)-1, harmonic))
    if get("sample_on", 0):
        gain = unit(get("sample_level", .25))
        if not layers:
            # Some one-shots and blown instruments use the modulation
            # envelope as the entire sample level.
            if gain < .05:
                depth = max([0.] + [abs(a) for _, d, a, _ in mods if d == "sample_level"])
                gain = max(.32, unit(depth * .75))
                limits.add("sample gain estimated from modulation")
            limits.add("sample resynthesis")
            try:
                pitch, shape, hiss = sample_body(s["sample"])
                layers.append(Layer("sample_", max(.03, gain*(1-hiss)),
                                    pitch + get("sample_transpose", 0) + get("sample_tune", 0),
                                    shape, int(get("sample_destination", 0))))
                noise = hiss * gain
            except (ValueError, KeyError, TypeError, IndexError):
                limits.add("missing sample replaced with noise")
                noise = max(.2, gain)
        else:
            limits.add("sample layer approximated with noise")
            noise = gain * .35
    if not layers and not noise:
        # The saved macro position may mute every oscillator. Use their
        # programmed level modulation ranges as an audition position.
        for i in range(1, 4):
            k = f"osc_{i}_"
            if not get(k+"on", 0):
                continue
            amounts = [abs(get(f"modulation_{j}_amount", 0))
                       for j, m in enumerate(get("modulations", []), 1)
                       if m.get("destination") == k+"level" and not get(f"modulation_{j}_bypass")]
            if amounts:
                limits.add("muted macro moved for audition")
                wave = table(s["wavetables"][i-1], get(k+"wave_frame", 0), limits)
                layers.append(Layer(k, max(.15, max(amounts)), get(k+"transpose", 0)
                                    + get(k+"tune", 0), wave, int(get(k+"destination", 0))))
        if not layers:
            raise ValueError("no active source")
    shift = get("voice_transpose", 0) + get("voice_tune", 0)
    for layer in layers:
        layer.pitch += shift
    # Never spend a spare oscillator at the cost of an existing pitch.
    for strength, index, harmonic in sorted(upper, reverse=True):
        if len(layers) >= 4:
            break
        original = layers[index]
        extra = Layer(original.name, strength, original.pitch + 12*math.log2(harmonic),
                      (0., 0.8, 0.85), original.destination)
        trial = layers + [extra]
        check = set()
        voice(trial, check)
        if check:
            continue
        layers.append(extra)
        limits.add("upper partials on spare VCOs")
    return layers, noise


def voice(layers, limits):
    # VCO2's interval is unsigned. Assign VCOs to minimize weighted tuning
    # error first, then prefer slots 1+2 so the native SIMD pair can run.
    ranges = [(0, 0), (0, 24), (-24, 24), (-24, 24)]
    candidates = {0., -12., 12.}
    for layer in layers:
        for bound in (-24, 0, 24):
            candidates.add(max(-12., min(12., layer.pitch - bound)))
    def cost(assignment):
        base, slots = assignment
        loss = sum(o.level * max(0., ranges[j][0] - o.pitch + base,
                                 o.pitch - base - ranges[j][1])**2
                   for o, j in zip(layers, slots))
        # Slot 2 rounds to semitones. Keep intentional beating on a
        # continuously tunable oscillator when one is available.
        loss += sum(o.level * (o.pitch-base-round(o.pitch-base))**2
                    for o, j in zip(layers, slots) if j == 1)
        return round(loss, 8), sum(slots), abs(base), slots, base
    base, slots = min(itertools.product(sorted(candidates),
                                        itertools.permutations(range(4), len(layers))), key=cost)
    if cost((base, slots))[0] > .001:
        limits.add("pitch interval limited")
    return base, slots


def oscillators(s, layers, slots, base, noise, p, limits):
    p.update({160: .5 + base/24, 256: 0., 187: .5, 191: .5, 195: .5, 263: noise})
    mass = sum(o.level for o in layers) or 1
    headroom = max(1., mass + noise)
    if len(layers) > 1:
        limits.add("global saw, sine and unison")
    p[351] = sum(o.level * o.shape[0] for o in layers) / mass
    weight = sum(o.level * (1-o.shape[0]) for o in layers)
    p[306] = sum(o.level * (1-o.shape[0]) * o.shape[1] for o in layers) / max(1e-9, weight)
    for o, j in zip(layers, slots):
        level = o.level / headroom
        mix = o.shape[2]
        if not j:
            p.update({256: level, 161: .5, 162: mix})
        else:
            start = 187 + (j-1)*4
            interval = (o.pitch-base)/24 if j == 1 else .5 + (o.pitch-base)/48
            p.update({start: .5 + level/2, start+1: unit(interval), start+2: .5, start+3: mix})
    if layers:
        leader = max(layers, key=lambda o: o.level * math.sqrt(max(1, s.get(o.name+"unison_voices", 1))))
        prefix = leader.name
        n = max(1, round(s.get(prefix+"unison_voices", 1)))
        if n > 4:
            limits.add("unison capped at 4")
        p[268] = (min(4, n)-1)/3
        p[269] = unit(s.get(prefix+"unison_detune", 0)**2 * s.get(prefix+"detune_range", 2)/100)
        p[270] = unit(s.get(prefix+"stereo_spread", 1))
        p[323] = unit(s.get(prefix+"random_phase", 0))
        p[328] = 1.


def envelope(s, key, start, p, limits):
    for i, (part, default) in enumerate(zip(("attack", "decay", "sustain", "release"),
                                            (.1495, 1., 1., .5476))):
        value = s.get(key+"_"+part, default)
        if i == 2:
            p[start+i] = unit(value)
            continue
        # Vital stores the fourth root of seconds. The Lab discharge pots
        # specify RC time constants, so match the time to 95% of the move.
        seconds = max(0., value)**4
        if part != "attack":
            power = s.get(key+"_"+part+"_power", -2)
            seconds /= max(1., 2. + abs(power)*.5)
        if part == "decay":
            seconds += max(0., s.get(key+"_hold", 0))**4
        low, high = (.001, 2.) if i == 0 else (.01, 4.)
        if seconds > high:
            limits.add("envelope range limited")
        p[start+i] = norm(seconds, low, high)
    if s.get(key+"_delay") or s.get(key+"_hold"):
        limits.add("delay/hold folded into ADSR")


def effects(s, p, limits):
    get = s.get
    for name in ("eq", "flanger", "phaser", "filter_fx"):
        if get(name+"_on"):
            limits.add(name + " omitted")
    if get("chorus_on"):
        limits.add("chorus via ensemble")
        p[310] = unit(get("chorus_dry_wet", .5))
        p[311] = unit((1 / period(s, "chorus")[0] - .08) / 1.5)
    if get("delay_on"):
        seconds, beats = period(s, "delay")
        options = (.25, 1/3, .5, .75, 1., 1.5, 2., 4.)
        index = options.index(beats)+1 if beats in options else 0
        if beats and not index:
            limits.add("unsupported delay division at 120 BPM")
        if get("delay_style") == 1:
            limits.add("one delay time for both channels")
        p.update({339: unit(get("delay_dry_wet", .5)), 340: norm(seconds, .01, 2),
                  341: unit(get("delay_feedback", .5)/.94), 342: index/8,
                  343: float(get("delay_style", 0) >= 2)})
    if get("reverb_on"):
        limits.add("native reverb")
        p.update({344: unit(get("reverb_dry_wet", .5)),
                  345: norm(get("reverb_decay_time", 2), .25, 10),
                  346: unit(1. - get("reverb_pre_high_cutoff", 110)/144 -
                            get("reverb_high_shelf_gain", -1)/48),
                  347: unit(get("reverb_size", .5))})
    if get("compressor_on"):
        limits.add("linked two-band downward compressor")
        bands = ("low", "band", "high")
        threshold = sum(get(f"compressor_{b}_upper_threshold", -24) for b in bands)/3
        slope = sum(get(f"compressor_{b}_upper_ratio", .5) for b in bands)/3
        p.update({348: unit(get("compressor_mix", 1)), 349: unit((threshold + 48) / 48),
                  350: norm(1/max(.0625, 1-slope), 1, 16)})


def compressor_headroom(s, p, limits):
    # The source compressor has output trims on each band. Lab's mix has
    # no separate makeup knob. For direct patches, spend available VCO
    # headroom and shift the threshold with it. Preserve all layer ratios.
    # Leave filter drive, noise balance and audio-rate pitch routes alone.
    if (not s.get("compressor_on") or s.get("filter_1_on") or s.get("filter_2_on")
            or p[263] or not p.get(348)):
        return
    trim = min(s.get(f"compressor_{b}_gain", 0) for b in ("low", "band", "high"))
    if trim <= 0:
        return
    levels = {k: 2*p[k]-1 for k in (187, 191, 195)}
    levels[256] = p[256]
    peak = max(abs(x) for x in levels.values())
    if not 0 < peak < 1:
        return
    # Limit pre-drive to 4 dB, even for extreme upward-compression patches.
    boost = min(4., 0.5 * trim * p[348], -20*math.log10(peak))
    gain = 10**(boost/20)
    for k, value in levels.items():
        p[k] = unit(value*gain if k == 256 else .5 + .5*value*gain)
    p[349] = unit(p[349] + boost/48)
    limits.add("bounded compressor makeup at mixer")


def filter_returns(wires, inputs, mixes, limits):
    # Split at the output of the filter, preserving its input drive.
    # Visit the downstream filter first so its dry share still goes through
    # the upstream mix. Two dry branches may meet at the same destination.
    for node in reversed(inputs):
        mix = mixes[node]
        if mix >= 1.:
            continue
        incoming = [(src, gain) for (src, jack), gain in wires.items() if jack == inputs[node]]
        outgoing = [(dst, gain) for (src, dst), gain in wires.items() if src == node]
        for dst, gain in outgoing:
            wires[node, dst] = gain * mix
            for src, level in incoming:
                value = wires.get((src, dst), 0.) + level * gain * (1.-mix)
                if value > 1.0001:
                    limits.add("dry filter return limited")
                wires[src, dst] = unit(value)
        limits.add("parallel dry filter return")


def audio_path(s, sources, p, wires, limits):
    """Preserve destinations per oscillator, including bypass, series and parallel."""
    active = [i for i in (1, 2) if s.get(f"filter_{i}_on")]
    serial = next((i for i in active if s.get(f"filter_{i}_filter_input")), None)
    targets = {}
    inputs, mixes = {}, {}
    for i in sorted(active, key=lambda i: i == serial):
        k = f"filter_{i}_"
        blend = s.get(k+"blend", 0.)
        style = s.get(k+"style", 0)
        node = 13 if i == 1 else 19
        model = .5 if blend > .5 else float(style > 0)
        jack = 5 if i == 1 else 16
        if blend > 1.5:
            jack, model = 20+i, 0.
            limits.add("high-pass via two-pole VCF")
        elif blend < .5 and style == 0 and s.get(k+"model", 0) == 0:
            jack, model = 18+i, 0.
        inputs[node] = jack
        mixes[node] = unit(s.get(k+"mix", 1.))
        hz = 440 * 2**((s.get(k+"cutoff", 96)-69)/12)
        # Lab uses C3 as the key-tracking pivot and Vital uses C4.
        hz /= 2**unit(s.get(k+"keytrack", 0))
        # The four-pole ladder can otherwise suppress the whole voice if
        # the original opened via a second LFO or a filter-mix modulation.
        if hz < 155 and blend <= 1.5:
            limits.add("audition cutoff floor with key tracking")
            hz = 155.
            s[k+"keytrack"] = max(.75, s.get(k+"keytrack", 0))
        ids = (180, 163, 164, 172, 167) if i == 1 else (329, 330, 331, 332, 335)
        values = (model, norm(hz, 30, 20000), unit(s.get(k+"resonance", .3)),
                  unit(s.get(k+"drive", 0)/24), unit(s.get(k+"keytrack", 0)))
        p.update(zip(ids, values))
        targets.update({k+"cutoff": (6 if i == 1 else 17, 128/48),
                        k+"resonance": (7 if i == 1 else 18, 1.)})
    for node, destination in sources:
        selected = [i for i in active if destination in (i-1, 2)]
        if selected:
            for i in selected:
                wires[node, inputs[13 if i == 1 else 19]] = 1 / len(selected)
        else:
            wires[node, 4] = 1.
    if serial and len(active) == 2:
        first = 13 if serial == 2 else 19
        wires[first, inputs[19 if serial == 2 else 13]] = 1.
        # Two band-limited stages separated by several octaves have almost
        # no common passband. Retain the first stage on a parallel return.
        if abs(p[163] - p[330]) > .35 and .5 in (p[180], p[329]):
            wires[first, 4] = .24
            limits.add("parallel first-filter return")
        elif p[163] < .26 and p[330] < .26 and .5 in (p[180], p[329]):
            wires[first, 4] = .34
            limits.add("parallel first-filter return")
    for i in active:
        if not serial or len(active) == 1 or serial == i:
            wires[13 if i == 1 else 19, 4] = 1.
    filter_returns(wires, inputs, mixes, limits)
    if s.get("distortion_on") and s.get("distortion_mix", 1) > 0:
        limits.add("drive via native saturator")
        mix = unit(s.get("distortion_mix", 1))
        p[264] = unit((s.get("distortion_drive", 0)+12)/48)
        wires[12, 8] = 1.
        wires[14, 12] = mix
        wires[12, 12] = 1-mix
        targets["distortion_drive"] = (9, 1.)
    else:
        wires[12, 12] = 1.
    wires[6, 13] = 1.
    wires[16, 14] = 1.
    return targets


def pulse_width(s, name):
    # An envelope-mode LFO with an initial high plateau followed by silence
    # fires once per key. Its falling edge is a fraction of the whole cycle.
    if s.get(name+"_sync_type") != 2 or s.get(name+"_delay_time") or s.get(name+"_phase"):
        return None
    points = s["lfos"][int(name[4:])-1].get("points", [])
    pairs = list(zip(points[::2], points[1::2]))
    if pairs and pairs[0] == (0, 1):
        pairs.pop(0)
    if len(pairs) != 4 or pairs[0] != (0, 0) or pairs[-1] != (1, 1):
        return None
    (end, high), (fall, low) = pairs[1:3]
    if high != 0 or low != 1 or abs(fall-end) > 0.01:
        return None
    width = period(s, name)[0] * end
    return width if 0.001 <= width <= 2. else None


def modulate(s, mods, targets, p, wires, limits):
    weights = Counter()
    for src, dst, amt, _ in mods:
        if dst in targets:
            weights[src] += abs(amt)
    cv = {"env_1": 6, "pressure": 8, "aftertouch": 8, "slide": 9, "velocity": 10, "mod_wheel": 11}
    for name, _ in weights.most_common():
        if name.startswith("env_") and name != "env_1" and 7 not in cv.values() and 20 not in cv.values():
            cv[name] = 7
            envelope(s, name, 259, p, limits)
        if name.startswith("lfo_") and 5 not in cv.values():
            width = pulse_width(s, name)
            if width and 7 not in cv.values() and 20 not in cv.values() and not any(
                    bipolar for src, _, _, bipolar in mods if src == name):
                cv[name] = 20
                p[259] = norm(width, .001, 2.)
                limits.add("single pulse via modulation attack")
                continue
            cv[name] = 5
            seconds, beats = period(s, name)
            p[257] = norm(1 / seconds, .05, 40)
            shape = s.get("lfos", [])[int(name[4:])-1]
            pts = shape.get("points", [])
            p[258] = unit(sum(abs(pts[j]-pts[j-2]) > .6 and pts[j-1]-pts[j-3] < .02
                              for j in range(3, len(pts), 2)) / 2)
            if beats:
                limits.add("LFO rate at 120 BPM")
            limits.add("analog LFO shape")
    p[265] = 1.
    ignored = []
    for src, dst, amount, bipolar in mods:
        if src not in cv or dst not in targets:
            ignored.append(f"{src}>{dst}")
            continue
        jack, width = targets[dst]
        depth = amount * width
        if cv[src] == 5:
            if not bipolar:
                limits.add("unipolar LFO recentered")
                if jack in (6, 17):
                    cutoff = 163 if jack == 6 else 330
                    p[cutoff] = unit(p[cutoff] + depth*2/math.log2(20000/30))
            depth /= 2
        if abs(depth) > 1:
            limits.add("CV depth limited")
        wires[cv[src], jack] = max(-1., min(1., wires.get((cv[src], jack), 0.) + depth))
    return ignored


def pack(wires):
    # Wire::packed (graph.rs). A binary power-of-two denominator preserves
    # every bit in f32. Input bit 4 lives above the signed amount.
    slots = []
    for (src, jack), amount in sorted(wires.items(), key=lambda p: p[0][::-1]):
        value = round(amount * 1000)
        if value:
            bits = (jack & 16) << 16 | (1001 + value) << 9 | (jack & 15) << 5 | src
            slots.append(bits / 2097152)
    if len(slots) > 32:
        raise ValueError("too many cables")
    return slots


def adapt(raw):
    s = raw["settings"].copy()
    limits = {"static spectral fit"}
    mods = routes(s, limits)
    layers, noise = sources(s, mods, limits)
    base, slots = voice(layers, limits)
    # Fully specify the state so a future factory-program change is harmless.
    p = dict.fromkeys([9, 10, 11, *range(159, 200), *range(256, 352)], 0.)
    p.update({9: unit(s.get("velocity_track", 0)), 11: .76, 173: .684818, 174: .5,
              175: .5, 176: 1., 177: 1., 178: 1., 179: 1., 181: .5, 182: .4, 185: .5,
              192: .5, 193: .5, 196: .5, 197: .5, 272: unit((s.get("pitch_bend_range", 2)-1)/95),
              305: 1., 336: .5, 337: .4})
    p.update(enumerate((.5, .5, .5, .5, .5, 0., .4, .5), 313))
    if s.get("portamento_time", -10) > -9:
        p[10] = unit(math.sqrt(max(0., (2**s["portamento_time"] - .015)/.38)))
        limits.add("portamento approximate")
    if s.get("polyphony") == 1:
        limits.add("polyphonic engine")
    envelope(s, "env_1", 168, p, limits)
    oscillators(s, layers, slots, base, noise, p, limits)
    effects(s, p, limits)
    compressor_headroom(s, p, limits)
    wires = {}
    inputs = [(j, o.destination) for o, j in zip(layers, slots)]
    if noise:
        inputs.append((4, int(s.get("sample_destination", 0))))
    targets = audio_path(s, inputs, p, wires, limits)
    for o, j in zip(layers, slots):
        targets[o.name+"transpose"] = (j, 96/24)
        targets[o.name+"tune"] = (j, 2/24)
    skipped = modulate(s, mods, targets, p, wires, limits)
    cables = pack(wires)
    p.update(enumerate(cables, 273))
    if not all(0 <= x <= 1 for x in p.values()):
        raise ValueError("out-of-range parameter")
    return p, {"limits": sorted(limits), "omitted_routes": skipped, "cables": len(cables),
               "vcos": len(layers), "mapped_routes": len(mods)-len(skipped)}
