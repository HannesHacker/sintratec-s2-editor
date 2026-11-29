# Sintratec S2 Druckjob-Editor

Eigener Druckjob-Editor für den SLS-Drucker Sintratec S2 (PA12): Teile laden, automatisch ausrichten, im zylindrischen Bauraum nesten und als `.amprint` exportieren, kompatibel zu Sintratec Central.

Die App wird mit Craft Anything gebaut (Rust + egui). Dieses Repository enthält den App-Code, die Prompts, das Formatwissen und Prüfwerkzeuge.

## Zwei Programme in einem

Der Code in `app/` ergibt **ein** Programm, das je nach Aufruf eine von zwei Oberflächen startet:

| Datei | Startet | Wofür |
|---|---|---|
| `S2 Druckjob-Editor.exe` (neu) | Druckjob-Editor (`app/src/editor.rs`) | STL/3MF laden, auto-ausrichten, nesten, slicen, `.amprint` exportieren |
| `Central Launcher.exe` (alt) | Nachbau des Sintratec-Central-Launchers (`app/src/launcher.rs`) | startet und aktualisiert eine installierte Sintratec Central |

Beide Dateien sind bitgleich. Steht „editor“ im Dateinamen oder wird `--editor` übergeben, startet der Editor, sonst der Launcher. Aus dem Quellcode: `cargo run --release -- --editor` für den Editor, `cargo run --release` für den Launcher.

## Starten

**Variante 1, ohne Programmieren:** Unter [Releases](https://github.com/HannesHacker/sintratec-s2-editor/releases/latest) `S2 Druckjob-Editor.exe` herunterladen und doppelklicken (Windows 10/11, keine Installation). Windows SmartScreen meldet beim ersten Start evtl. „Unbekannter Herausgeber“: „Weitere Informationen“ → „Trotzdem ausführen“.

**Variante 2, aus dem Quellcode (Windows 10/11):**

*Einmalig vorbereiten:*

1. **Git installieren:** https://git-scm.com/download/win herunterladen, Installer mit den Standardeinstellungen durchklicken.
2. **Visual Studio Build Tools installieren:** https://visualstudio.microsoft.com/de/visual-cpp-build-tools/ herunterladen, im Installer **„Desktopentwicklung mit C++“** anhaken und installieren (ca. 5 GB, Rust braucht davon den Linker).
3. **Rust installieren:** https://rustup.rs → `rustup-init.exe` herunterladen, starten, bei der Frage `1` (Standardinstallation) und Enter drücken.
4. Alle offenen Eingabeaufforderungen bzw. PowerShell-Fenster schließen, damit `git` und `cargo` gefunden werden.

Wer `winget` hat, kann die Schritte 1–3 auch in einer PowerShell erledigen:

```powershell
winget install --id Git.Git -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install --id Rustlang.Rustup -e
```

*Klonen und starten:*

1. Startmenü → **„PowerShell“** öffnen.
2. In einen Ordner wechseln, z. B. Dokumente, und das Repository holen:

```powershell
cd $HOME\Documents
git clone https://github.com/HannesHacker/sintratec-s2-editor.git
cd sintratec-s2-editor\app
cargo run --release -- --editor
```

Der erste Build dauert einige Minuten, danach öffnet sich der Editor. Die fertige Datei liegt unter `app\target\release\central2-launcher.exe`. Kopiert man sie und benennt sie in `S2 Druckjob-Editor.exe` um, startet sie per Doppelklick direkt den Editor. Ohne `--editor` bzw. mit anderem Namen startet der Central Launcher (braucht eine installierte Sintratec Central).

*Neuen Stand holen:* in `sintratec-s2-editor` per PowerShell `git pull` ausführen, dann wieder `cd app` und `cargo run --release -- --editor`.

Ohne Git geht es auch: auf GitHub **Code → Download ZIP**, entpacken, PowerShell im Ordner `app` öffnen (im Explorer in die Adresszeile `powershell` tippen, Enter) und `cargo run --release -- --editor` ausführen.

**Variante 3, aus dem Quellcode (macOS):**

*Einmalig vorbereiten:*

1. **Terminal** öffnen (Programme → Dienstprogramme → Terminal, oder Cmd+Leertaste und „Terminal“ tippen).
2. **Apple-Entwicklerwerkzeuge installieren** (enthält Git und den Compiler):

```bash
xcode-select --install
```

   Im Dialog auf „Installieren“ klicken und warten. Kommt die Meldung „already installed“, ist alles schon da.
3. **Rust installieren**, bei der Frage `1` (Standardinstallation) und Enter drücken:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

4. Terminal schließen und neu öffnen, damit `cargo` gefunden wird.

*Klonen und starten:*

```bash
cd ~/Documents
git clone https://github.com/HannesHacker/sintratec-s2-editor.git
cd sintratec-s2-editor/app
cargo run --release -- --editor
```

Der erste Build dauert einige Minuten, danach öffnet sich der Editor. Die fertige Datei liegt unter `app/target/release/central2-launcher`. Später reicht im Terminal `~/Documents/sintratec-s2-editor/app/target/release/central2-launcher --editor`.

*Neuen Stand holen:* `cd ~/Documents/sintratec-s2-editor && git pull`, dann wieder `cd app && cargo run --release -- --editor`.

Hinweis: Der Launcher-Teil ist für die Windows-Installation von Sintratec Central gedacht. Auf dem Mac ist vor allem der Editor (`--editor`) sinnvoll.

Bei jedem Push baut GitHub Actions die Programme für Windows und macOS automatisch (unter Actions → letzter Lauf → Artifacts herunterladbar). Ein neues Release entsteht mit einem Tag, z. B. `git tag v0.2.0 && git push origin v0.2.0`.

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
