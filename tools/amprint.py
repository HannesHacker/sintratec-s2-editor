"""Lesen, Schreiben und Prüfen von Sintratec-S2-Druckjobs (.amprint).

Aufruf:
    python tools/amprint.py info  Datei.amprint
    python tools/amprint.py check Datei.amprint      # Checksumme + Struktur prüfen
    python tools/amprint.py roundtrip Datei.amprint  # lesen, neu schreiben, bitgenau vergleichen
"""
from __future__ import annotations

import io
import json
import struct
import sys
import zipfile
import zlib
from dataclasses import dataclass, field

MAGIC = bytes.fromhex("5b2c3931")
RECORD = struct.Struct("<5i")  # x, y, power, speed, type
HATCH, CONTOUR = 200, 300


@dataclass
class Job:
    name: str
    material_id: int = 190101
    calibration_version: str = "1"
    layers: list[list[tuple[int, int, int, int, int]]] = field(default_factory=list)


def checksum(payload: bytes) -> str:
    """CRC32 des Payloads, Bytes in Little-Endian-Reihenfolge als Hex."""
    return struct.pack("<I", zlib.crc32(payload)).hex()


def parse_payload(payload: bytes) -> tuple[int, list]:
    if payload[:4] != MAGIC:
        raise ValueError(f"Unbekanntes Magic {payload[:4].hex()}")
    n_layers, material = struct.unpack_from("<II", payload, 4)
    off, layers = 12, []
    for _ in range(n_layers):
        (n,) = struct.unpack_from("<I", payload, off)
        off += 4
        layers.append([RECORD.unpack_from(payload, off + i * 20) for i in range(n)])
        off += n * 20
    if off != len(payload):
        raise ValueError(f"{len(payload) - off} Byte nach der letzten Schicht")
    return material, layers


def build_payload(job: Job) -> bytes:
    buf = io.BytesIO()
    buf.write(MAGIC)
    buf.write(struct.pack("<II", len(job.layers), job.material_id))
    for layer in job.layers:
        buf.write(struct.pack("<I", len(layer)))
        for rec in layer:
            buf.write(RECORD.pack(*rec))
    return buf.getvalue()


def index_json(job: Job, payload: bytes) -> str:
    idx = {
        "format": "smdp",
        "version": "1",
        "modules": [{
            "id": "s2pex",
            "version": "2",
            "configuration": {
                "name": job.name,
                "checksum": checksum(payload),
                "numberOfLayers": str(len(job.layers)),
                "materialID": str(job.material_id),
                "targetLaserCalibrationVersion": job.calibration_version,
            },
        }],
    }
    return json.dumps(idx, indent=2, ensure_ascii=False)


def read(path: str) -> tuple[Job, dict, bytes]:
    with zipfile.ZipFile(path) as z:
        idx = json.loads(z.read("smdpIndex"))
        payload = z.read("s2pex/payload")
    cfg = idx["modules"][0]["configuration"]
    material, layers = parse_payload(payload)
    job = Job(cfg["name"], material, cfg.get("targetLaserCalibrationVersion", "1"), layers)
    return job, idx, payload


def write(job: Job, path: str) -> bytes:
    payload = build_payload(job)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("smdpIndex", index_json(job, payload))
        z.writestr(zipfile.ZipInfo("s2pex/"), b"")
        z.writestr("s2pex/payload", payload)
    return payload


def check(path: str) -> list[str]:
    job, idx, payload = read(path)
    cfg = idx["modules"][0]["configuration"]
    errors = []
    if cfg["checksum"] != checksum(payload):
        errors.append(f"Checksumme {cfg['checksum']} != {checksum(payload)}")
    if int(cfg["numberOfLayers"]) != len(job.layers):
        errors.append("numberOfLayers passt nicht zur Schichtanzahl im Payload")
    if int(cfg["materialID"]) != job.material_id:
        errors.append("materialID im Index passt nicht zum Payload")
    for i, layer in enumerate(job.layers):
        for rec in layer:
            if rec[2] not in (0, 100) or rec[4] not in (HATCH, CONTOUR):
                errors.append(f"Schicht {i}: unbekannter Datensatz {rec}")
                break
    return errors


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[1] not in ("info", "check", "roundtrip"):
        print(__doc__)
        return 2
    cmd, path = argv[1], argv[2]
    job, idx, payload = read(path)
    if cmd == "info":
        pts = [r for layer in job.layers for r in layer]
        xs, ys = [r[0] for r in pts], [r[1] for r in pts]
        print(f"Name: {job.name}\nSchichten: {len(job.layers)}\nMaterial: {job.material_id}")
        print(f"Punkte: {len(pts)}\nX: {min(xs)/1000:.2f} .. {max(xs)/1000:.2f} mm")
        print(f"Y: {min(ys)/1000:.2f} .. {max(ys)/1000:.2f} mm\nChecksumme: {checksum(payload)}")
        return 0
    if cmd == "check":
        errors = check(path)
        print("\n".join(errors) or "OK")
        return 1 if errors else 0
    out = io.BytesIO()
    new_payload = write(job, out)
    same = new_payload == payload
    print("bitgenau identisch" if same else "ABWEICHUNG im Payload")
    return 0 if same else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
