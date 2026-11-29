# Sintratec S2 Druckjob-Editor

Eigener Druckjob-Editor für den SLS-Drucker Sintratec S2 (PA12): Teile laden, automatisch ausrichten, im zylindrischen Bauraum nesten und als `.amprint` exportieren, kompatibel zu Sintratec Central.

Die App wird mit Craft Anything gebaut (Rust + egui). Dieses Repository enthält den App-Code, die Prompts, das Formatwissen und Prüfwerkzeuge.

## Inhalt

- `app/`: Rust-Quellcode der App (Druckjob-Editor und Launcher), bauen mit `cargo build --release` in `app/`
- `prompts/`: die Prompts für Craft Anything, in Reihenfolge nummeriert
- `docs/amprint-format.md`: Aufbau des `.amprint`-Formats
- `tools/amprint.py`: Python-Werkzeug zum Lesen, Schreiben und Prüfen von `.amprint`
- `samples/`: Beispieldateien aus der Original-Software
- `tests/`: Tests (`python -m pytest tests`)

## .amprint aus der App prüfen

```
python tools/amprint.py info  job.amprint
python tools/amprint.py check job.amprint
python tools/amprint.py roundtrip samples/Lampe.amprint
```

`check` prüft Checksumme, Schichtanzahl und Datensätze. Eine Datei, die hier `OK` meldet, hat die gleiche Struktur wie die Ausgabe von Sintratec Central.
