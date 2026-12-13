# Sintratec S2 Druckjob-Editor

Eigener Druckjob-Editor für den SLS-Drucker Sintratec S2 (PA12): Teile laden, automatisch ausrichten, im zylindrischen Bauraum nesten und als `.amprint` exportieren, kompatibel zu Sintratec Central.

Die App ist in Rust (egui) geschrieben. Dieses Repository enthält den App-Code, die Prompts, das Formatwissen und Prüfwerkzeuge. Was sich in jeder Version geändert hat, steht in [CHANGELOG.md](CHANGELOG.md).

## Installation (ohne Programmieren)

**Windows 10/11:**

1. Die Seite [neueste Version](https://github.com/HannesHacker/sintratec-s2-editor/releases/latest) öffnen.
2. Unter **Assets** die Datei `S2.Druckjob-Editor.exe` herunterladen (GitHub ersetzt das Leerzeichen im Namen durch einen Punkt).
3. Die Datei in einen eigenen Ordner legen, z. B. `Dokumente\S2 Editor`, und doppelklicken. Eine Installation ist nicht nötig.
4. Windows SmartScreen meldet beim ersten Start evtl. „Der Computer wurde durch Windows geschützt“: auf **Weitere Informationen** → **Trotzdem ausführen** klicken.

Der Dateiname muss „Editor“ enthalten, sonst startet der Central Launcher (siehe unten).

**macOS:** Unter **Assets** `S2-Druckjob-Editor-macOS.tar.gz` herunterladen, entpacken und die App **S2 Druckjob-Editor** in den Programme-Ordner ziehen. Beim ersten Start Rechtsklick → Öffnen, weil die App nicht von Apple signiert ist. Details: [docs/anleitung-macos.md](docs/anleitung-macos.md) (Weg A).

**Updates:** Ab Version 0.2.0 sucht der Editor beim Start nach einer neuen Version und zeigt oben einen Hinweis. „Jetzt aktualisieren“ lädt sie, prüft die Prüfsumme und startet neu. Unter „Was ist neu?“ steht die Beschreibung der Version. Von Hand prüfen: **Datei → Nach Updates suchen**. Wer noch 0.1.0 hat, lädt 0.2.0 oder neuer einmal wie oben herunter.

## Zwei Programme in einem

Der Code in `app/` ergibt **ein** Programm, das je nach Aufruf eine von zwei Oberflächen startet:

| Datei | Startet | Wofür |
|---|---|---|
| `S2 Druckjob-Editor.exe` (neu) | Druckjob-Editor (`app/src/editor.rs`) | STL/3MF laden, auto-ausrichten, nesten, slicen, `.amprint` exportieren |
| `Central Launcher.exe` (alt) | Nachbau des Sintratec-Central-Launchers (`app/src/launcher.rs`) | startet und aktualisiert eine installierte Sintratec Central |

Beide Dateien sind bitgleich. Steht „editor“ im Dateinamen oder wird `--editor` übergeben, startet der Editor, sonst der Launcher. Aus dem Quellcode: `cargo run --release -- --editor` für den Editor, `cargo run --release` für den Launcher.

## Starten

**Variante 1, ohne Programmieren:** siehe [Installation](#installation-ohne-programmieren) oben.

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

**Mac:** Für macOS gibt es eine eigene Schritt-für-Schritt-Anleitung: [docs/anleitung-macos.md](docs/anleitung-macos.md) (fertiges Programm herunterladen oder aus dem Quellcode bauen, Tastenkürzel, häufige Probleme).

Bei jedem Push baut GitHub Actions die Programme für Windows und macOS automatisch (unter Actions → letzter Lauf → Artifacts herunterladbar).

### Neue Version veröffentlichen

Die App sucht beim Start nach dem neuesten Release und bietet das Update an (ab Prompt 05). So entsteht ein Release:

1. In `app/Cargo.toml` die Version erhöhen, z. B. `version = "0.2.0"`.
2. In `CHANGELOG.md` oben einen Abschnitt `## v0.2.0` mit einer kurzen Beschreibung ergänzen und pushen.
3. Release mit Tag `v0.2.0` auf `main` anlegen (GitHub → Releases → Draft a new release) oder `git tag v0.2.0 && git push origin v0.2.0`.
4. GitHub Actions baut Windows und macOS und legt Programme, Prüfsummen (`SHA256SUMS-*.txt`) und den Text aus `CHANGELOG.md` ins Release. Passt der Tag nicht zur Version in `Cargo.toml` oder fehlt der Abschnitt im Changelog, bricht der Build ab.

## Inhalt

- `app/`: Rust-Quellcode der App (Druckjob-Editor und Launcher), bauen mit `cargo build --release` in `app/`
- `CHANGELOG.md`: Beschreibung jeder Version (wird zum Release-Text)
- `prompts/`: die Prompts für Craft Anything, in Reihenfolge nummeriert
- `docs/central-menues.md`: alle Menüs, Profile und Optionen der Original-Central 2
- `docs/anleitung-macos.md`: Anleitung für den Mac
- `docs/amprint-format.md`: Aufbau des `.amprint`-Formats
- `tools/amprint.py`: Python-Werkzeug zum Lesen, Schreiben und Prüfen von `.amprint`
- `samples/`: Beispieldateien aus der Original-Software
- `samples/central/`: Vergleichspaare STL + Central-Export (`<name>_<Profil-ID>.amprint`). `cargo test central_reference -- --nocapture` in `app/` slict jede STL mit dem Editor und zeigt Merkmal für Merkmal, wo er von Central abweicht
- `tests/`: Tests (`python -m pytest tests`)

## .amprint aus der App prüfen

```
python tools/amprint.py info  job.amprint
python tools/amprint.py check job.amprint
python tools/amprint.py roundtrip samples/Lampe.amprint
```

`check` prüft Checksumme, Schichtanzahl und Datensätze. Eine Datei, die hier `OK` meldet, hat die gleiche Struktur wie die Ausgabe von Sintratec Central.
