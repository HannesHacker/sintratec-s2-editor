"""Tests: python -m pytest tests  (Beispieldateien in samples/ ablegen, sonst werden sie übersprungen)."""
import glob
import io
import os
import sys

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "tools"))
import amprint  # noqa: E402

SAMPLES = glob.glob(os.path.join(os.path.dirname(__file__), "..", "samples", "*.amprint"))


def test_checksum_byte_order():
    assert amprint.checksum(b"") == "00000000"


def test_write_read_small_job():
    job = amprint.Job("Test", layers=[[(0, 0, 0, 30000000, 200), (1000, 0, 100, 3000000, 200)]])
    buf = io.BytesIO()
    payload = amprint.write(job, buf)
    buf.seek(0)
    back, idx, p2 = amprint.read(buf)
    assert p2 == payload and back.layers == job.layers
    assert idx["modules"][0]["configuration"]["checksum"] == amprint.checksum(payload)


@pytest.mark.parametrize("path", SAMPLES)
def test_samples_roundtrip(path):
    assert amprint.check(path) == []
    job, _, payload = amprint.read(path)
    assert amprint.build_payload(job) == payload
