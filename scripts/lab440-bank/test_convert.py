"""Run with python3 -B scripts/lab440-bank/test_convert.py."""
import base64
import json
import math
import struct
import tempfile
import unittest
import zipfile
from pathlib import Path

from convert import convert
from patch import adapt, audio_path, period, voice, Layer


def fixture():
    signal = [math.sin(math.tau * i/128) for i in range(128)]
    wave = base64.b64encode(struct.pack("<128f", *signal)).decode()
    source = {"type": "Wave Source", "keyframes": [{"position": 0, "wave_data": wave}]}
    return {"preset_name": "Bank\tTest", "settings": {
        "osc_1_on": 1, "osc_1_level": 0., "osc_1_transpose": -24.,
        "wavetables": [{"groups": [{"components": [source]}]}],
        "modulations": [{"source": "env_2", "destination": "osc_1_level"},
                        {"source": "velocity", "destination": "modulation_1_amount"}],
        "modulation_2_amount": .5, "filter_2_on": 1, "osc_1_destination": 1,
        "env_1_attack": .5, "delay_on": 1, "delay_sync": 2., "delay_tempo": 9.,
    }}


class BankTests(unittest.TestCase):
    def test_sub_octave_sine_through_filter_b(self):
        p, info = adapt(fixture())
        self.assertNotIn("muted macro moved for audition", info["limits"])
        self.assertGreater(p[351], .99)
        self.assertGreater(p[191], .5)
        self.assertAlmostEqual(p[192], 0.)
        self.assertAlmostEqual(.001 * 2000**p[168], .0625)
        self.assertEqual(p[342], 4/8)
        word = round(p[277]*2097152)
        self.assertEqual(word & 31, 2)
        self.assertEqual((word >> 16 & 16) | (word >> 5 & 15), 20)
        self.assertTrue(all(math.isfinite(v) and 0 <= v <= 1 for v in p.values()))

    def test_sample_with_no_base_level(self):
        raw = fixture()
        settings = raw["settings"]
        settings.update(osc_1_on=0, sample_on=1, sample_level=0,
                        sample={"sample_rate": 6000,
                                "samples": base64.b64encode(struct.pack("<600h", *[
                                    round(16000*math.sin(math.tau*i/24)) for i in range(600)
                                ])).decode()})
        settings["modulations"][0]["destination"] = "sample_level"
        p, info = adapt(raw)
        self.assertIn("sample resynthesis", info["limits"])
        self.assertGreater(p[256], .25)
        self.assertGreater(p[351], .9)

    def test_disjoint_filters_keep_a_parallel_signal(self):
        raw = fixture()
        raw["settings"].update(osc_1_destination=0, filter_1_on=1, filter_1_cutoff=119,
                               filter_2_filter_input=1, filter_2_cutoff=28, filter_2_blend=1.)
        p, info = adapt(raw)
        self.assertIn("parallel first-filter return", info["limits"])
        bits = [round(p[i]*2097152) for i in range(273, 305)]
        self.assertTrue(any(word & 511 == (4 << 5 | 13) for word in bits))

    def test_one_shot_pitch_and_periodic_pitch_use_different_sources(self):
        raw = fixture()
        s = raw["settings"]
        s.update(osc_1_level=.8, osc_1_transpose=0, lfo_1_frequency=3, lfo_1_sync=0,
                 lfos=[{"points": [0, 1, 0, 0, .5, 0, .5, 1, 1, 1]}],
                 modulations=[{"source": "lfo_1", "destination": "osc_1_transpose"}],
                 modulation_1_amount=.125)
        for mode, bipolar, expected in [(2, 0, 20), (0, 0, 5), (2, 1, 5)]:
            s.update(lfo_1_sync_type=mode, modulation_1_bipolar=bipolar)
            p, _ = adapt(raw)
            pitch = [round(p[i]*2097152) & 31 for i in range(273, 305)
                     if p[i] and round(p[i]*2097152) & 511 in (5, 20)]
            self.assertEqual(pitch, [expected])
            if expected == 20:
                self.assertAlmostEqual(.001 * 2000**p[259], .0625)

    def test_dominant_partials_only_split_static_oscillators(self):
        raw = fixture()
        s = raw["settings"]
        s.update(osc_1_level=.4, osc_1_transpose=0, modulations=[])
        wave = [math.sin(2*x) + .8*math.sin(3*x) for x in (i*math.tau/128 for i in range(128))]
        frame = s["wavetables"][0]["groups"][0]["components"][0]["keyframes"][0]
        frame["wave_data"] = base64.b64encode(struct.pack("<128f", *wave)).decode()
        p, info = adapt(raw)
        self.assertEqual(info["vcos"], 3)
        intervals = sorted([24*p[188], 48*(p[192]-.5)])
        self.assertAlmostEqual(intervals[0], 12.)
        self.assertAlmostEqual(intervals[1], 12*math.log2(3))
        s.update(modulations=[{"source": "velocity", "destination": "osc_1_transpose"}],
                 modulation_1_amount=.125)
        self.assertEqual(adapt(raw)[1]["vcos"], 1)

    def test_direct_compressor_makeup_respects_headroom_and_filter_drive(self):
        raw = fixture()
        s = raw["settings"]
        s.update(osc_1_level=.3, osc_1_transpose=0, osc_2_level=.15, osc_2_on=1,
                 modulations=[], filter_2_on=0, compressor_on=1,
                 compressor_low_gain=16, compressor_band_gain=16, compressor_high_gain=16)
        s["wavetables"] *= 2
        p, _ = adapt(raw)
        self.assertAlmostEqual(p[256]/(2*p[187]-1), 2.)
        self.assertAlmostEqual(20*math.log10(p[256]/.3), 4.)
        self.assertAlmostEqual(48*p[349]-48, -20.)
        s["filter_2_on"] = 1
        self.assertAlmostEqual(adapt(raw)[0][256], .3)

    def test_filter_dry_path_retains_both_stages_in_series(self):
        settings = dict(filter_1_on=1, filter_2_on=1, filter_2_filter_input=1,
                        filter_1_mix=.75, filter_2_mix=.4, filter_2_blend=2.,
                        filter_2_cutoff=36., filter_1_cutoff=72., filter_1_keytrack=1.)
        p, wires = {}, {}
        audio_path(settings, [(0, 0)], p, wires, set())
        self.assertAlmostEqual(wires[0, 19], 1.)
        self.assertAlmostEqual(wires[13, 22], .75)
        self.assertAlmostEqual(wires[0, 22], .25)
        self.assertAlmostEqual(wires[13, 4], .45)
        self.assertAlmostEqual(wires[0, 4], .15)
        self.assertAlmostEqual(wires[19, 4], .4)
        self.assertAlmostEqual(30*(20000/30)**p[330], 440*2**((36-69)/12))
        self.assertAlmostEqual(30*(20000/30)**p[163]*2, 440*2**((72-69)/12))

    def test_parallel_dry_branches_recombine_without_duplication(self):
        settings = dict(filter_1_on=1, filter_2_on=1, filter_1_mix=.4, filter_2_mix=.2)
        wires = {}
        audio_path(settings, [(0, 2)], {}, wires, set())
        self.assertAlmostEqual(wires[0, 4], .7)
        self.assertAlmostEqual(wires[13, 4]*wires[0, 19]+wires[19, 4]*wires[0, 20], .3)

    def test_microtuning_uses_a_continuous_interval(self):
        layers = [Layer("a", .5, 0, (0, 0, 0), 0), Layer("b", .5, .13, (0, 0, 0), 0)]
        base, slots = voice(layers, set())
        self.assertEqual(base, 0.)
        self.assertNotEqual(slots[1], 1)

    def test_sync(self):
        self.assertEqual(period({"delay_sync": 3, "delay_tempo": 9}, "delay")[1], 1/3)

    def test_bank_without_extracting_and_duplicate(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            blob = json.dumps(fixture()).encode()
            (root / "patch.vital").write_bytes(blob + b"\x00")
            with zipfile.ZipFile(root / "archive.vitalbank", "w") as z:
                z.writestr("../escape.vital", blob)
                z.writestr("malformed.vital", b"{")
            self.assertEqual(convert(root, root/"out"), 1)
            audit = json.loads((root/"out/report.json").read_text())["summary"]
            self.assertEqual((audit["adapted"], audit["duplicate"], audit["failed"]), (1, 1, 1))
            result = (root/"out/adapted.tsv").read_text()
            self.assertEqual(len(result.split("\t")), 3)
            self.assertNotIn("wave_data", result)
            self.assertNotIn(" 0=", result)


if __name__ == "__main__":
    unittest.main()
