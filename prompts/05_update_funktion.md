# Prompt: Update-Funktion (alle Nutzer automatisch auf dem neuen Stand)

Die App holt neue Versionen aus den GitHub-Releases dieses Repositorys. Ein Release entsteht, wenn ein Tag `vX.Y.Z` gepusht wird (siehe README, Abschnitt „Neue Version veröffentlichen“). Nur den Block unten in Craft Anything einfügen.

```
Füge dem S2 Druckjob-Editor eine Update-Funktion hinzu, damit alle Nutzer automatisch die neueste Version bekommen. Quelle sind die GitHub-Releases des öffentlichen Repositorys HannesHacker/sintratec-s2-editor. Oberfläche auf Deutsch, Design wie bisher.

VERSION
- Die App kennt ihre eigene Version aus Cargo.toml (env!("CARGO_PKG_VERSION")). Anzeigen in "Datei → Über" und klein auf der Startseite ("Version 0.2.0").

PRÜFEN
- Beim Start (im Hintergrund, nie blockierend, Zeitlimit 5 s) und über "Datei → Nach Updates suchen":
  GET https://api.github.com/repos/HannesHacker/sintratec-s2-editor/releases/latest
  mit Header "User-Agent: S2-Druckjob-Editor" und "Accept: application/vnd.github+json". Ohne Netz oder bei Fehler still weitermachen (beim manuellen Prüfen eine kurze Meldung "Keine Verbindung zu GitHub").
- tag_name ist "vX.Y.Z". Vergleich als Versionsnummer (semver), nicht als Text. Entwürfe und Vorabversionen (draft, prerelease) ignorieren.
- Neuere Version vorhanden: dezenter Hinweisbalken oben "Version X.Y.Z ist verfügbar" mit den Knöpfen "Jetzt aktualisieren", "Was ist neu?" (zeigt den Release-Text body als Markdown) und "Später". "Später" blendet den Hinweis für diese Version bis zum nächsten Start aus.
- Einstellung "Beim Start nach Updates suchen" (Standard an) in den Prefs speichern.

HERUNTERLADEN UND ERSETZEN
- Passende Datei aus assets wählen: Windows "S2.Druckjob-Editor.exe" (GitHub ersetzt das Leerzeichen durch einen Punkt; zur Sicherheit auch "S2 Druckjob-Editor.exe" akzeptieren), macOS "S2-Druckjob-Editor-macOS.tar.gz". Fehlt die Datei: Hinweis und Link zur Release-Seite (html_url) im Browser öffnen.
- Download über browser_download_url mit Fortschrittsbalken und Abbrechen, in eine temporäre Datei neben der laufenden Programmdatei.
- Prüfsumme: Das Release enthält "SHA256SUMS-windows.txt" bzw. "SHA256SUMS-macos.txt" (Zeilen "<sha256>  <dateiname>"). Die heruntergeladene Datei muss den passenden SHA-256 haben, sonst löschen und "Download beschädigt, bitte erneut versuchen" melden. Größe zusätzlich mit asset.size vergleichen.
- Vor dem Ersetzen: ungespeicherte Änderungen im Projekt abfragen ("Speichern und aktualisieren" / "Abbrechen").
- Windows: Die laufende .exe kann nicht überschrieben, aber umbenannt werden. Laufende Datei in "<name>.old" umbenennen, neue Datei unter dem ursprünglichen Namen ablegen, neu starten (gleiche Argumente, z. B. --editor, und das zuletzt offene Projekt), alte Instanz beenden. Beim nächsten Start eine übrig gebliebene "<name>.old" löschen. Schlägt etwas fehl, alten Zustand wiederherstellen (".old" zurückbenennen) und den Fehler anzeigen.
- Beide Namen beachten: Läuft die App als "Central Launcher.exe" oder "central2-launcher.exe", den eigenen Dateinamen beibehalten (current_exe), nur den Inhalt austauschen.
- macOS: tar.gz entpacken, Programmdatei ersetzen, Ausführrecht setzen (chmod 755), neu starten.
- Kein Schreibrecht im Programmordner (z. B. unter C:\Program Files): Hinweis "Bitte die neue Version von der Release-Seite herunterladen" mit Link.

SICHERHEIT
- Nur von https://github.com/HannesHacker/sintratec-s2-editor/releases/ und den zugehörigen objects.githubusercontent.com / release-assets.githubusercontent.com-Weiterleitungen laden, keine anderen Hosts.
- Nie ohne Klick des Nutzers ersetzen.

TESTS
- Versionsvergleich (0.1.0 < 0.2.0 < 0.10.0, "v" vorne wird entfernt, Vorabversion wird ignoriert).
- Auswahl des richtigen Assets je Betriebssystem, inklusive Name mit Punkt statt Leerzeichen.
- SHA256SUMS-Datei lesen und prüfen (richtig, falsch, fehlende Zeile).
- Austausch-Logik mit einer Dummy-Datei in einem Temp-Ordner (umbenennen, ersetzen, .old aufräumen, Rückgängig bei Fehler).
MECHANICS.md um den Abschnitt "Update" ergänzen.
```
