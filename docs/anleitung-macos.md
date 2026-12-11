# S2 Druckjob-Editor auf dem Mac

Diese Anleitung erklärt Schritt für Schritt, wie der S2 Druckjob-Editor auf einem Mac läuft. Für Windows siehe die [README](../README.md).

Auf dem Mac ist nur der **Druckjob-Editor** sinnvoll. Der zweite Programmteil, der Central Launcher, braucht eine Windows-Installation von Sintratec Central und läuft auf dem Mac nicht.

## Was du brauchst

- macOS 11 (Big Sur) oder neuer
- Für Weg A: einen Mac mit **Apple-Chip** (M1, M2, M3, M4 …). Welchen Chip dein Mac hat, steht unter Apple-Menü  → **Über diesen Mac** bei „Chip“. Steht dort „Intel“, nimm Weg B.
- Für Weg B: ca. 3 GB freien Speicher und eine Internetverbindung

## Weg A: Fertiges Programm herunterladen (ohne Programmieren)

1. Die Seite [Releases](https://github.com/HannesHacker/sintratec-s2-editor/releases) öffnen und beim neuesten Eintrag unter **Assets** die Datei `S2-Druckjob-Editor-macOS.tar.gz` herunterladen.
2. Im Finder unter **Downloads** auf die Datei doppelklicken. Es entsteht die Datei `s2-druckjob-editor`.
3. Die Datei an einen festen Ort verschieben, z. B. in einen neuen Ordner `Programme/S2 Editor` in deinem Benutzerordner.
4. **Terminal** öffnen (Cmd+Leertaste, „Terminal“ tippen, Enter).
5. Das Programm freigeben. Das Programm ist nicht von Apple signiert, deshalb blockiert macOS es sonst mit „kann nicht geöffnet werden, da der Entwickler nicht verifiziert werden kann“. Tippe `xattr -c ` (mit Leerzeichen am Ende), ziehe dann die Datei `s2-druckjob-editor` aus dem Finder ins Terminal-Fenster und drücke Enter. Danach dasselbe mit `chmod +x `:

```bash
xattr -c ~/Programme/S2\ Editor/s2-druckjob-editor
chmod +x ~/Programme/S2\ Editor/s2-druckjob-editor
```

6. Starten: Doppelklick auf `s2-druckjob-editor` im Finder. Es öffnet sich zuerst ein Terminal-Fenster und kurz danach der Editor. Das Terminal-Fenster bitte offen lassen, solange du arbeitest; es zeigt bei Problemen Meldungen an.

Kommt beim Doppelklick trotzdem eine Warnung: **Systemeinstellungen → Datenschutz & Sicherheit**, ganz nach unten scrollen und bei „s2-druckjob-editor wurde blockiert“ auf **Trotzdem öffnen** klicken.

**Updates:** Ab Version 0.2.0 meldet der Editor neue Versionen beim Start selbst. „Jetzt aktualisieren“ tauscht die Programmdatei aus und startet neu, die Schritte 1 bis 5 sind dann nicht mehr nötig.

**Bequemer starten:** Datei im Finder mit Rechtsklick → **Alias erzeugen**, den Alias auf den Schreibtisch oder ins Dock ziehen.

**Neue Version:** Schritte 1 bis 5 mit der neuen Datei wiederholen und die alte Datei ersetzen.

## Weg B: Aus dem Quellcode bauen (Apple-Chip und Intel)

So bekommst du immer den neuesten Stand, auch wenn es noch kein Release dafür gibt.

### Einmalig vorbereiten

1. **Terminal** öffnen (Cmd+Leertaste, „Terminal“ tippen, Enter).
2. **Apple-Entwicklerwerkzeuge installieren** (enthalten Git und den Compiler):

```bash
xcode-select --install
```

   Im Dialog auf **Installieren** klicken und warten (einige Minuten). Kommt die Meldung „already installed“, ist alles schon da.

3. **Rust installieren:**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

   Bei der Frage `1` (Standardinstallation) tippen und Enter drücken.

4. Terminal komplett schließen (Cmd+Q) und neu öffnen, damit der Befehl `cargo` gefunden wird. Prüfen mit `cargo --version`; es sollte eine Versionsnummer erscheinen.

### Herunterladen und starten

```bash
cd ~/Documents
git clone https://github.com/HannesHacker/sintratec-s2-editor.git
cd sintratec-s2-editor/app
cargo run --release -- --editor
```

Der erste Build dauert einige Minuten (auf älteren Macs auch 10 bis 15), danach öffnet sich der Editor. Weitere Starts gehen schnell.

### Später wieder starten

Ohne neu zu bauen, direkt im Terminal:

```bash
~/Documents/sintratec-s2-editor/app/target/release/central2-launcher --editor
```

Für einen Doppelklick-Start die gebaute Datei mit „editor“ im Namen kopieren, dann startet sie ohne `--editor` direkt den Editor:

```bash
cp ~/Documents/sintratec-s2-editor/app/target/release/central2-launcher ~/Desktop/s2-druckjob-editor
```

Danach reicht ein Doppelklick auf `s2-druckjob-editor` auf dem Schreibtisch.

### Neuen Stand holen

```bash
cd ~/Documents/sintratec-s2-editor
git pull
cd app
cargo run --release -- --editor
```

Wer den Doppelklick-Start auf dem Schreibtisch nutzt, kopiert die Datei danach mit dem `cp`-Befehl von oben erneut.

### Ohne Git

Auf GitHub **Code → Download ZIP** klicken und entpacken. Im Finder den Ordner `app` mit Rechtsklick → **Dienste → Neues Terminal beim Ordner** öffnen und `cargo run --release -- --editor` ausführen. Die Entwicklerwerkzeuge und Rust (Schritte 2 und 3 oben) braucht es trotzdem.

## Bedienung auf dem Mac

Der Editor sieht aus und funktioniert wie unter Windows. Unterschiede gibt es nur bei den Tasten:

| Aktion | Windows | Mac |
|---|---|---|
| Rückgängig / Wiederholen | Strg+Z / Strg+Y | Cmd+Z / Cmd+Y |
| Alle Teile auswählen | Strg+A | Cmd+A |
| Projekt speichern | Strg+S | Cmd+S |
| Auswahl löschen | Entf | fn+Rückschritt (⌫) |
| Mehrere Teile anklicken | Strg+Klick | Cmd+Klick |

Die Einzeltasten ohne Cmd sind gleich: `O` Auto-Ausrichten, `A` Nesting / Anordnen, `M` Verschieben, `R` Drehen, `S` Skalieren, `F` Auf Fläche legen, `Q` Menge, `Esc` zurück zur Auswahl.

Teile laden geht über **Hinzufügen – STL/3MF laden** oder einfach per Drag & Drop: STL- oder 3MF-Dateien aus dem Finder ins Editor-Fenster ziehen. Der fertige Druckjob wird mit **Exportieren .amprint** gespeichert, z. B. auf einen USB-Stick, und dann an der Sintratec S2 bzw. in Sintratec Central geladen.

## Häufige Probleme

**„command not found: cargo“**: Terminal komplett schließen (Cmd+Q) und neu öffnen. Hilft das nicht, `source "$HOME/.cargo/env"` eingeben oder Rust (Schritt 3) erneut installieren.

**„xcrun: error: invalid active developer path“**: Die Apple-Entwicklerwerkzeuge fehlen, oft nach einem macOS-Update. `xcode-select --install` erneut ausführen.

**„kann nicht geöffnet werden, da der Entwickler nicht verifiziert werden kann“** oder **„ist beschädigt“**: Den `xattr -c`-Befehl aus Weg A, Schritt 5 ausführen, oder in **Systemeinstellungen → Datenschutz & Sicherheit** auf **Trotzdem öffnen** klicken.

**„Bad CPU type in executable“**: Du hast einen Intel-Mac, das fertige Programm ist nur für Apple-Chips gebaut. Nimm Weg B.

**Der Editor startet nicht, sondern der Central Launcher**: Der Dateiname enthält kein „editor“. Datei umbenennen (z. B. in `s2-druckjob-editor`) oder mit `--editor` starten.

**Der Build bricht mit einer Fehlermeldung ab**: Zuerst Rust aktualisieren mit `rustup update`, dann erneut `cargo run --release -- --editor`. Hilft das nicht, die letzte Fehlermeldung kopieren und melden.
