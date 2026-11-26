#!/usr/bin/env python3
"""Tests for the pure helpers of audio_gate_build_sets.py.

Run from the repository root: <venv>/bin/python -I tests/tools/test_audio_gate_build_sets.py
(needs numpy, scipy and soundfile, like the builder).
"""

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

SPEC = importlib.util.spec_from_file_location("gate_build", Path(__file__).with_name("audio_gate_build_sets.py"))
gate = importlib.util.module_from_spec(SPEC)
sys.modules["gate_build"] = gate
SPEC.loader.exec_module(gate)


class Helpers(unittest.TestCase):
    def test_splits_alternate(self):
        self.assertEqual([gate.split_for(i) for i in range(4)], ["tune", "held_out", "tune", "held_out"])

    def test_trim_cuts_quiet_edges_only(self):
        x = np.zeros(16000 * 3)
        x[16000 : 16000 * 2] = 0.5
        y = gate.trim(x)
        self.assertLess(abs(len(y) - (16000 + int(0.15 * 16000))), 5)
        self.assertEqual(float(np.max(np.abs(y))), 0.5)

    def test_scale_to_sets_the_rms(self):
        rng = np.random.default_rng(1)
        x = gate.scale_to(gate.pink(rng, 16000), -40.0)
        self.assertAlmostEqual(20 * np.log10(gate.rms(x)), -40.0, places=3)

    def test_probes_are_reproducible_and_the_muted_ones_are_silent(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
            clips_a, clips_b = [], []
            gate.build_probes(Path(a), clips_a)
            gate.build_probes(Path(b), clips_b)
            self.assertEqual(
                [gate.sha256(Path(a) / c["wav"]) for c in clips_a],
                [gate.sha256(Path(b) / c["wav"]) for c in clips_b],
            )
            zeros = gate.read_wav(Path(a) / "probe_muted" / "muted_zeros.wav")
            self.assertEqual(float(np.max(np.abs(zeros))), 0.0)
            # Every probe is in both languages and marked non-speech.
            self.assertEqual({c["language"] for c in clips_a}, {"en", "vi"})
            self.assertTrue(all(c["kind"] == "nonspeech" for c in clips_a))


if __name__ == "__main__":
    unittest.main()
