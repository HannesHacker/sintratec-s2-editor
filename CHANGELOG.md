# Änderungen

Jede Version bekommt hier einen Abschnitt `## vX.Y.Z`. Der Text erscheint automatisch im GitHub-Release und im Editor unter „Was ist neu?“.

## v0.3.8

- **Druckzeit passt zum echten Drucker:** Beim ersten Testdruck (51 Schichten, 5,1 mm) brauchte der S2 3 h 03 min, der Editor hatte wie Central 2 h 23 min geschätzt. Das Aufheizen dauerte ca. 1 h 15 statt 59 min, Schichten und Deckschichten ca. 1 h 48 statt 1 h 24. Beide Teile der Schätzung sind jetzt entsprechend korrigiert (Aufheizen × 1,26, Druck × 1,29). Für denselben Job zeigt der Editor jetzt 3 h 03 min. Nach einem höheren Druck lässt sich noch genauer trennen, ob die Mehrzeit an den Schichten oder an den Deckschichten liegt.

## v0.3.7

- **Nesting probiert mehr in derselben Zeit:** Der Überlappungstest merkt sich, welches Nachbarteil zuletzt im Weg war, und springt über besetzte Bereiche hinweg. Im Test (60 Teile, 30 s) schafft das Nesting dadurch 2,5- bis 5-mal so viele Versuche, bei „nur Z“ sinkt die Bauhöhe von 137,7 auf 132–133 mm. Die Rechenzeit bleibt beim eingestellten Zeitlimit.
- **Neu: Überlappungs-Minimierung:** Die letzten 40 % der Nesting-Zeit senken die Zielhöhe Schritt für Schritt um einen Voxel. Teile darüber werden nach unten gedrückt, auch wenn sie sich dann überlappen, und einzeln so verschoben oder gedreht, dass die Überlappung verschwindet (Verfahren aus der Forschung zu Voxel-Nesting). Im Test mit 60 gemischten Teilen sinkt die Bauhöhe bei freier Drehung von 130,7 auf 120,7 mm, bei „nur Z“ von 134–135 auf 125–128 mm.
- **Neu: „Weiter verbessern“ (🔁, Umschalt+A):** Sucht vom aktuellen Stand aus weiter, statt neu anzufangen. Die Teile behalten ihre Ausrichtung als Startpunkt. Die neue Anordnung wird nur übernommen, wenn sie niedriger ist, sonst bleibt alles, wie es war.

## v0.3.6

- **Keine orangen Teile mehr nach dem Nesting:** Das Nesting hat den Schwundausgleich (+4,6 % / +2 %) anders gerechnet als Prüfung und Slicer. Bei gedrehten Teilen kamen sich deshalb einzelne Teile um ein paar Zehntel Millimeter zu nahe und wurden orange markiert. Jetzt rechnet das Nesting genau wie der Slicer.
- **Abstand auch bei schrägen Flächen exakt:** Die Feinverdichtung prüft den Abstand jetzt ohne Rundungsfehler und schiebt Teile, die nach der Grobsuche zu nah stehen, ein Stück auseinander. Im Test mit L-Winkel, U-Profil und Ring (75 Teile) gibt es keinen einzigen Hinweis mehr. Teile dürfen außerdem bis direkt an Wand und Boden, statt dort unnötig Platz zu lassen.
- **Schneller fertig:** Stehen alle Teile schon in einer Lage auf dem Boden, hört das Nesting sofort auf, statt das Zeitlimit abzuwarten.

## v0.3.5

- **Schraffur wie in Central:** Verglichen mit einer echten Central-Datei (Richtungstest-STL, PA12 Balanced) fährt der Editor die Schraffur jetzt genauso: Vor und nach jeder Linie 3 mm Vor- und Nachlauf ohne Laser, damit der Spiegel beim Belichten schon auf Tempo ist (neue Einstellung „Vor-/Nachlauf“ unter Schraffur). Die Scanrichtung dreht sich jede Schicht um 90° (45°, 315°, 225°, 135°), das Linienraster verschiebt sich jede Schicht ein Stück, und die letzte Linie vor dem Rand fällt weg wie in Central.
- **Naht verteilt:** Jede Kontur beginnt von Schicht zu Schicht an einer anderen Ecke, statt immer an derselben Stelle. Die Konturen laufen von oben nach unten (größtes Y zuerst), wie in Central.
- **Automatischer Vergleich mit Central:** Ein Test slict die Referenz-STLs in `samples/central/` und vergleicht das Ergebnis Merkmal für Merkmal mit dem Central-Export (Achsen, Maßstab, Konturmaße, Schichten, Schraffur, Tempo, Vorlauf, Naht). Weicht etwas ab, schlägt der Build fehl.
## v0.3.4

- **Abstände wie in Central:** Neue Standardwerte 4 mm zwischen Teilen und 0 mm zur Wand (bisher 3 mm und 5 mm), genau wie im Nesting von Sintratec Central 2. Die empfohlene Fläche (Ø130 mm) hat selbst schon Reserve zum Pulverrand. Im Test wird der Bauraum dadurch etwas dichter als mit 3/5 mm, beim Auffüllen passen 141 statt 120 Teile. Bestehende Projekte behalten ihre gespeicherten Abstände.
- **Abstände stimmen jetzt wirklich:** Bisher lagen Teile nach dem Nesting teils nur 2 bis 2,5 mm auseinander, obwohl 3 mm eingestellt waren (die Prüfung meldete dann „Abstand Teil–Teil unter 3,0 mm“). Jetzt hält das Nesting den eingestellten Abstand zu Teilen, Wand und Sensorfleck sicher ein. Bei gleicher Einstellung wird der Bauraum dadurch etwas höher. Wer enger packen will, stellt den Abstand Teil–Teil kleiner (z. B. 2 mm).
- **Nesting nutzt alle Prozessorkerne:** Voxelisieren, erste Platzierung und das Verbessern laufen parallel. Beim Auffüllen des Bauraums passen dadurch in derselben Zeit deutlich mehr Teile hinein (Test: 174 statt 119 Teile in 20 s).
- **Verbessern sucht gezielt und schneller:** Die Suche merkt sich die beste Lösung, probiert verschiedene Startreihenfolgen (nach Volumen, Höhe, Grundfläche) und variiert neben der Reihenfolge auch die Drehung einzelner Teile. Die übrigen Teile behalten dabei ihre Drehung, und gleiche Drehungen symmetrischer Teile werden nur einmal geprüft. Dadurch schafft das Nesting bei freier Drehung rund 170 statt 9 Versuche in 30 s, bei nur Z-Drehung rund 200 statt 11.
- **Teile legen sich an:** Bei gleicher Höhe wählt das Nesting den Platz, an dem das Teil an Nachbarteilen oder der Wand anliegt, statt möglichst nah zur Mitte. So bleiben weniger Lücken.
- **Feinverdichtung:** Zum Schluss rutschen die Teile auf einem viermal feineren Raster (0,25 mm) nach unten und, wenn sie dadurch weiter fallen, zur Seite. Das spart im Test 9 bis 13 mm Bauhöhe.
- **Fehlalarm Sensorfleck behoben:** Die Prüfung meldete „Teil ragt in den Sensorfleck“ bei Teilen, deren senkrechte Seitenfläche genau auf Höhe Y = 0 lag, auch wenn sie weit weg waren.

## v0.3.3

- **Rückfrage bei Problemen:** Liegt ein Teil außerhalb des Bauraums oder kollidieren Teile (rot markiert), fragt der Editor vor dem Exportieren und Hochladen nach, statt den Druckjob still rauszugeben.
- **Offene STLs erkennen:** Beim Laden zählt der Editor offene Kanten. Nicht wasserdichte Teile werden orange markiert und in der Problemliste genannt, weil die Schraffur dort fehlen oder überstehen kann.
- **Flüssiger bei großen Modellen:** Die Maße der Teile werden zwischengespeichert statt bei jedem Bild aus allen Dreiecken neu gerechnet. Die automatische Prüfung kopiert die Netze nicht mehr im Fenster-Thread, der Auswahl-Umriss und die Mausauswahl rechnen deutlich weniger.
- **Saubere Konturen bei filigranen Teilen:** Der Versatz von Kontur und Schraffur nach innen rechnet jetzt mit der Polygon-Bibliothek Clipper2. Bei dünnen Wänden und spitzen Ecken kann der Laser dadurch nicht mehr über die Teilkante hinausfahren. Wände dünner als der doppelte Versatz bekommen dort keine Kontur bzw. Schraffur mehr, statt einer verdrehten Bahn. Überlappende Körper eines Teils (mehrere Körper in einer STL) werden zusammengefasst und auch im Überlapp schraffiert.
- **3D-Ansicht auf der Grafikkarte:** „Vorbereiten“ zeichnet die Teile jetzt mit der GPU und Tiefenpuffer statt in Software. Jedes Netz wird einmal hochgeladen, auch große STLs mit Hunderttausenden Dreiecken werden vollständig (ohne Ausdünnen) gezeichnet und lassen sich flüssig drehen. Ohne passende Grafik fällt der Editor automatisch auf die bisherige Software-Ansicht zurück.
- **Vorschau flüssiger:** Der Schichtstapel der 3D-Vorschau liegt als Linien auf der GPU und wird nur neu gebaut, wenn sich Schichtbereich, Farben oder Druckjob ändern. Drehen und Abspielen rechnen nur noch die oberste Schicht.
- **Schnelleres Programm:** Das Release wird mit voller Optimierung und LTO gebaut, Slicen und Nesting laufen dadurch etwas schneller.

## v0.3.2

- **Abkühlzeit mindestens 1 Stunde:** „bis Entnahme“ rechnet jetzt mit mindestens einer Stunde Abkühlen im Bauraum. Die Central-Formel (110 s je mm Bauhöhe bei PA12) ergab bei niedrigen Teilen nur wenige Minuten, in der Praxis bleiben die Teile aber mindestens eine Stunde in der Maschine. Hohe Jobs rechnen weiter nach der Formel, wenn sie länger ist.

## v0.3.1

- **Druckzeit wie in Central:** Bisher zählte der Editor nur die Teile-Schichten (ein 8-mm-Teil ergab 9 Minuten). Central rechnet zusätzlich Aufheizen des Systems (ca. 43 min), Pulver aufheizen, das Heißbett (50 Schichten) und die Isolierschichten oben (ca. 67 min) dazu. Das ist jetzt auch im Editor so, mit den Werten des gewählten Profils (PA12, GF, TPE, 50 µm, MCU-220). Pro Schicht rechnet Central mit 10 s Beschichten plus mindestens 10 s Belichten.
- **Neu: „bis Entnahme“:** Druckzeit plus Abkühlen im Bauraum (110 s je mm Bauhöhe bei PA12).
- **Pulvermenge:** Das Pulver für Aufheizschichten, Heißbett und Isolierschichten wird mitgezählt. Das 8-mm-Teil braucht damit rund 0,2 kg statt 0,09 kg im Bauraum, der Verbrauch an Neupulver steigt entsprechend.
- Die Einstellungen „Beschichten pro Schicht“ und „Scangeschwindigkeit“ entfallen, weil sie nicht mehr gebraucht werden.

## v0.3.0

- **Aufgeräumte Oberfläche:** Der leere Streifen unter der oberen Leiste ist weg. „Druckjob“ sitzt jetzt links neben Rückgängig/Wiederholen, der Umschalter Vorbereiten/Vorschau überdeckt in der Vorschau nichts mehr, und der Knopf heißt kurz „⬆ Hochladen“. Die Infobox unten rechts ist breiter und wird nicht mehr abgeschnitten, Pulver und Teilegewicht haben eigene Symbole.
- **Einstellungen lesbar:** Lange Namen laufen nicht mehr unter das Eingabefeld, sie werden gekürzt (z. B. „Schwund X/Y“), der volle Name steht im Tooltip.
- **Warnungen in Farbe:** In der Vorschau stehen Hinweise orange und Probleme rot statt grün.
- **Unter der Haube:** Alle Hinweise der Rust-Codeprüfung (clippy) beseitigt, veraltete Bildschirmfotos ersetzt.

## v0.2.7

- **Reinigungsstation ansehen:** Im Druckerfenster (🖧) hat die Reinigungsstation jetzt einen eigenen aufklappbaren Bereich mit online/offline, Zustand der Steuerung und allen Angaben, die das Gerät meldet (Name, Modul, Variante usw.), dazu das Kamerabild, falls sie eins hat. Sie wird auch abgefragt, wenn keine Drucker-Adresse eingetragen ist.

## v0.2.6

- **Version wählen:** Unter Datei → „Version wählen…“ stehen alle veröffentlichten Versionen mit Datum und Beschreibung. Jede davon lässt sich mit einem Klick installieren, auch eine ältere, falls eine neue Version Probleme macht. Die Datei wird wie beim Update geprüft (Prüfsumme). Versionen vor 0.2.0 haben keine Prüfsumme und sind deshalb nicht auswählbar.

## v0.2.5

- **Mac: richtige App statt Terminal:** Die Mac-Version kommt als „S2 Druckjob-Editor.app“. Sie startet per Doppelklick ohne Terminal-Fenster, und das Schließen eines Terminals beendet den Editor nicht mehr. Wer 0.2.0 bis 0.2.4 auf dem Mac hat, lädt die App einmal neu herunter (siehe Mac-Anleitung).

## v0.2.4

- **Drucker und Reinigungsstation gespeichert:** Im Druckerfenster (🖧) gibt es zwei Adressen, eine für den Drucker (Lasermodul) und eine für die Reinigungsstation (MHS). Beide bleiben gespeichert. Die Netzwerksuche erkennt, welches Gerät was ist, und trägt die Adressen selbst ein. Für die Reinigungsstation wird der Status angezeigt.
- **Hochladen direkt:** „Auf Drucker hochladen“ schickt den Job sofort an den gespeicherten Drucker, ohne dass sich ein Fenster öffnet. Das Ergebnis steht unten in der Statuszeile.

## v0.2.3

- **Gewicht und Pulvermenge korrigiert:** Die Pulvermenge rechnet jetzt mit der ganzen Pulverfläche des Baumoduls (Ø 160 bzw. 220 mm) statt mit dem kleineren empfohlenen Bereich (Ø 130 mm) und mit der Schüttdichte des Profils (PA12 0,40 g/cm³). Vorher war sie um etwa ein Drittel zu niedrig.
- **Neu: Teilegewicht** in der Infobox (Volumen × Teildichte, PA12 0,98 g/cm³).
- **Neu: Pulververbrauch** in der Infobox: das Neupulver, das ein Job wirklich verbraucht (Auffrischrate × Pulver im Bauraum, mindestens das Teilegewicht). Die Auffrischrate ist unter Einstellungen → Schätzung einstellbar (Standard 30 %).
- **Name des Druckjobs** kommt jetzt von der geladenen STL- oder 3MF-Datei (z. B. „Halter“, bei mehreren Teilen „Halter + 2 weitere“). Er wird für Export, Hochladen und den Namen in der .amprint verwendet.
- Bauhöhe, Schichten, Packungsdichte, Gewicht und Druckzeit berücksichtigen den Schwundausgleich, also die Teile so, wie sie gedruckt werden.
- Weiterhin eine Schätzung: Die Zuführ-Reserve, die die Central zusätzlich einplant, ist nicht bekannt und nicht enthalten.

## v0.2.2

- **Auf Drucker hochladen:** Neuer Knopf neben „Exportieren .amprint“. Er schickt den gesliceten Druckjob direkt an den Drucker, der unter 🖧 gewählt ist, ohne ihn vorher als Datei zu speichern. Das Ergebnis erscheint im Druckerfenster, dort kann der Druck dann gestartet werden.
- **Kein Konsolenfenster mehr:** Unter Windows öffnet sich beim Start kein schwarzes Eingabeaufforderungs-Fenster mehr neben dem Editor.
- **Release-Beschreibungen:** Jede Version bringt eine kurze Beschreibung mit. Sie steht im GitHub-Release und im Editor unter „Was ist neu?“.

## v0.2.1

- **Vorschau zeigt alle Teile:** Bei großen Druckjobs hat die 3D-Vorschau Linien ausgelassen, deshalb waren nur einzelne Striche statt der ganzen Teile zu sehen. Jetzt werden alle Konturen vollständig gezeichnet.
- **Nesting mit Schwundausgleich:** Nesting und Prüfung rechnen mit den vergrößerten Teilen (PA12 +4,6 %). Der eingestellte Abstand zwischen den Teilen bleibt dadurch auch nach dem Vergrößern erhalten.
- **Sensorfleck:** Das Nesting hält etwas mehr Abstand zum Sensorfleck. Die Hinweise „Abstand zum Sensorfleck unter 3,0 mm“ fallen weg.

## v0.2.0

- **Druckprofile wie in der Central:** Alle 26 Profile, ausgewählt über Drucker (S2/S3), Baumodul (MCU-160 mit/ohne Rampen, MCU-220), Material (PA12, PA12-GF, TPE, ohne Pulver) und Druckmodus (Balanced, Mechanical, Soft, Ultra Fine Detail, Dry Run).
- **Slicer rechnet wie die Central** (an einem Central-Export geprüft): Schwundausgleich (PA12 ×1,046 / ×1,020), Kontur 0,19 mm nach innen versetzt, Schraffur 0,25 mm innerhalb der Teilkante, Linienabstand 0,130 mm, Leistung und Geschwindigkeit aus dem Profil.
- **Sensorfleck statt Sperrzylinder:** Ø 22 mm bei X = +62,5 mm über die ganze Höhe, wie in der Central (vorher geschätzt).
- **Bauraum** aus dem Profil, z. B. Ø 130 × 360 mm. Der Export prüft gegen die Pulverfläche (Ø 160 bzw. 220 mm).
- **Update-Funktion:** Der Editor meldet beim Start neue Versionen und aktualisiert sich nach einem Klick selbst (Datei → Nach Updates suchen).
- **Drucker im Netzwerk** (🖧): Drucker suchen oder IP eingeben, Status, Druckjobs hochladen, starten und abbrechen, Kamerabild. Noch nicht mit einem echten Drucker getestet.

## v0.1.0

- Erste Version: Teile laden (STL/3MF), ausrichten, im Bauraum nesten, slicen und als .amprint exportieren.
