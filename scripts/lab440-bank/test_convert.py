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
from patch import adapt, period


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
        self.assertEqual((word >> 16 & 16) | (word >> 5 & 15), 16)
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
