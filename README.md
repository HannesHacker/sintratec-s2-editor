# Sintratec S2 Druckjob-Editor

Eigener Druckjob-Editor für den SLS-Drucker Sintratec S2 (PA12): Teile laden, automatisch ausrichten, im zylindrischen Bauraum nesten und als `.amprint` exportieren, kompatibel zu Sintratec Central.

Die App wird mit Craft Anything gebaut (Rust + egui). Dieses Repository enthält den App-Code, die Prompts, das Formatwissen und Prüfwerkzeuge.

## Starten (für Kollegen)

**Variante 1, ohne Programmieren:** Unter [Releases](https://github.com/HannesHacker/sintratec-s2-editor/releases/latest) `S2 Druckjob-Editor.exe` herunterladen und doppelklicken (Windows 10/11, keine Installation). Windows SmartScreen meldet beim ersten Start evtl. „Unbekannter Herausgeber“: „Weitere Informationen“ → „Trotzdem ausführen“.

**Variante 2, aus dem Quellcode:**

1. Rust installieren: https://rustup.rs (Standardeinstellungen, unter Windows mit den „Visual Studio Build Tools“, die der Installer anbietet)
2. Repository klonen und starten:

```
git clone https://github.com/HannesHacker/sintratec-s2-editor.git
cd sintratec-s2-editor/app
cargo run --release -- --editor
```

Der erste Build dauert einige Minuten. Ohne `--editor` startet stattdessen der Central Launcher (braucht eine installierte Sintratec Central). Dasselbe Programm startet den Editor auch, wenn sein Dateiname „editor“ enthält.

Bei jedem Push baut GitHub Actions die Windows-Programme automatisch. Ein neues Release entsteht mit einem Tag, z. B. `git tag v0.2.0 && git push origin v0.2.0`.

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
