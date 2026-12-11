# Prompt: Optionen aus Sintratec Central übernehmen (Profile, Sensorfleck, Verbindung, Analyse)

Grundlage: [docs/central-menues.md](../docs/central-menues.md) (aus der Original-Central 2 ausgelesen). Nur den Block unten in Craft Anything einfügen.

```
Erweitere den S2 Druckjob-Editor um die Optionen, die Sintratec Central 2 hat und die noch fehlen. Alle Werte unten stammen aus dem Code der Original-Central 2 (Version vom 15.03.2023), nicht geschätzt, außer wo "ungetestet" steht. Bestehende Funktionen bleiben erhalten. Oberfläche auf Deutsch, Design wie bisher.

1. DRUCKPROFIL WIE IN CENTRAL (ersetzt die Dropdowns Drucker/Material/Prozess)
Vier abhängige Auswahllisten in der Karte "Druckprofil" oben in den Einstellungen, jede filtert die nächste:
- System: Sintratec S2 (Laser 10 W), Sintratec S3 (Laser 30 W)
- Baumodul: MCU-160 ohne Rampen (Beschichter "blade", Pulverfläche Ø160, 400 mm), MCU-160 (blade + Rampen, Ø160, 400 mm), MCU-220 (blade + Rampen, Ø220, 400 mm). MCU-200 nur anzeigen, wenn es dafür ein Profil gibt (aktuell keins).
- Material: PA12, PA12-GF, TPE (+ "Ohne Pulver" nur im Modus Erweitert)
- Druckmodus: Balanced, Mechanical, Soft, Ultra Fine Detail, Dry Run
Darunter eine Infokarte wie in Central: Material-ID, Schichthöhe, max. Teilgröße (Ø), max. Teilhöhe, Skalierung, Hinweistext. Standard ist das erste Profil (190101). Auswahl im Projekt speichern.

Profiltabelle (Material-ID | System | Baumodul | Material | Modus | Schicht µm | Druckfläche Ø x H mm | Skalierung XY / Z | Belichtung | Hinweis):
190101 | S2 | MCU-160 ohne Rampen | PA12 | Balanced | 100 | 130 x 360 | 1.046 / 1.020 | P-STD |
210312 | S2 | MCU-160 | PA12 | Balanced | 100 | 130 x 360 | 1.046 / 1.020 | P-STD |
211223 | S2 | MCU-160 ohne Rampen | PA12 | Mechanical | 100 | 130 x 360 | 1.046 / 1.020 | P-MECH | Vorschau, Maßhaltigkeit evtl. geringer
220309 | S2 | MCU-160 | PA12 | Mechanical | 100 | 130 x 360 | 1.046 / 1.020 | P-MECH | Vorschau, Maßhaltigkeit evtl. geringer
230125 | S2 | MCU-160 | PA12 | Ultra Fine Detail | 50 | 130 x 360 | 1.046 / 1.020 | P-UFD | Neu (in Central nur mit Beta-Lizenz)
210722 | S2 | MCU-220 | PA12 | Balanced | 100 | 180 x 340 | 1.046 / 1.020 | P-220 |
230130 | S2 | MCU-220 | PA12 | Mechanical | 100 | 180 x 340 | 1.046 / 1.020 | P-MECH |
210607 | S2 | MCU-160 ohne Rampen | PA12-GF | Balanced | 100 | 130 x 360 | 1.036 / 1.017 | GF-160 |
220914 | S2 | MCU-160 | PA12-GF | Balanced | 100 | 130 x 360 | 1.036 / 1.017 | GF-160 |
230126 | S2 | MCU-220 | PA12-GF | Balanced | 100 | 180 x 340 | 1.036 / 1.017 | GF-220 | in Central "Coming Soon"
210120 | S2 | MCU-160 ohne Rampen | TPE | Soft | 100 | 140 x 120 | 1.021 / 1.0037 | T-SOFT |
220323 | S2 | MCU-160 ohne Rampen | TPE | Balanced | 100 | 140 x 120 | 1.021 / 1.0037 | T-BAL |
210122 | S2 | MCU-160 | TPE | Soft | 100 | 140 x 300 | 1.021 / 1.0037 | T-SOFT |
210123 | S2 | MCU-160 | TPE | Balanced | 100 | 140 x 300 | 1.021 / 1.0037 | T-BAL |
230118 | S2 | MCU-220 | TPE | Balanced | 100 | 180 x 300 | 1.021 / 1.0037 | T-BAL |
230119 | S2 | MCU-220 | TPE | Soft | 100 | 180 x 300 | 1.021 / 1.0037 | T-SOFT |
211215 | S2 | MCU-160 ohne Rampen | Ohne Pulver | Dry Run | 100 | 190 x 340 | 1.0421 / 1.019 | P-STD | nur Entwicklung: Laser abstecken!
210629 | S3 | MCU-160 ohne Rampen | PA12 | Balanced | 100 | 130 x 360 | 1.046 / 1.020 | P-S3 |
210701 | S3 | MCU-160 | PA12 | Balanced | 100 | 130 x 360 | 1.046 / 1.020 | P-S3 |
230203 | S3 | MCU-220 | PA12 | Balanced | 100 | 200 x 340 | 1.046 / 1.020 | P-S3 |
221110 | S3 | MCU-160 ohne Rampen | PA12-GF | Balanced | 100 | 130 x 360 | 1.036 / 1.017 | GF-S3 |
221111 | S3 | MCU-160 | PA12-GF | Balanced | 100 | 130 x 360 | 1.036 / 1.017 | GF-S3 |
230127 | S3 | MCU-220 | PA12-GF | Balanced | 100 | 200 x 340 | 1.036 / 1.017 | GF-S3-220 | in Central "Coming Soon"
221112 | S3 | MCU-160 ohne Rampen | TPE | Balanced | 100 | 140 x 120 | 1.021 / 1.0037 | T-S3 |
221113 | S3 | MCU-160 | TPE | Balanced | 100 | 140 x 300 | 1.021 / 1.0037 | T-S3 |
221114 | S3 | MCU-220 | TPE | Balanced | 100 | 200 x 300 | 1.021 / 1.0037 | T-S3 |

Ein Profil setzt automatisch:
- materialID im smdpIndex und im Payload-Kopf
- Schichtdicke (Feld bleibt im Modus Erweitert änderbar, mit orangem Punkt und Warnung "weicht vom Profil ab")
- empfohlene Druckfläche: Bauraum-Durchmesser und -Höhe (bisher 130 x 180 geschätzt). Teile außerhalb: gelbe Warnung "Teile außerhalb des empfohlenen Bereichs, Qualitätsverlust möglich". Außerhalb der Pulverfläche des Baumoduls (Ø160/220): rote Warnung "Teile außerhalb des Druckers, werden abgeschnitten", Export blockieren.
- Skalierung (Schwundausgleich): beim Slicen jedes Teil um die Bettmitte mit XY-Faktor und Z-Faktor vergrößern. Die Größen in der 3D-Ansicht und im Objekte-Tab bleiben die Nennmaße. Im Modus Erweitert änderbar.
- Belichtung (siehe 3) und Dichten (siehe 4).

2. SENSORFLECK STATT GESCHÄTZTEM SPERRZYLINDER
Der Sperrzylinder heißt in Central "Sensor Spot Area" (Messfleck des Pyrometers) und ist in allen Profilen gleich: Ø 22 mm, Mitte X = 62,5 mm, Y = 0 (von der Bettmitte), über die ganze Druckhöhe. Karte umbenennen in "Sensorfleck (Pyrometer)", diese Werte als Standard, Hinweis "aus Central übernommen". Die Felder bleiben änderbar (Modus Erweitert), dazu ein Schalter "X spiegeln", falls die Richtung am Drucker anders ist (ungetestet, ob +X in Central gleich +X im .amprint ist). Nesting, Prüfung und Anzeige wie bisher.

3. BELICHTUNG JE PROFIL
Neue Karte "Belichtung" (Modus Erweitert), Werte kommen aus dem Profil, einzeln änderbar. Werte in Datei-Einheiten: Leistung in %, Geschwindigkeit = Feld speed, Abstände in µm.
- Schraffur: Abstand zur Kontur (Schraffurfläche um diesen Betrag nach innen versetzt), Linienabstand, Leistung, Geschwindigkeit, Sprunggeschwindigkeit 30000000, Winkel 45°/135° abwechselnd (wie bisher).
- Konturen: Liste von Versätzen (eine Kontur je Eintrag, positiv = nach innen), Leistung, Geschwindigkeit. Reihenfolge wie im Original: erst Schraffur, dann Konturen.
- Zusatzkonturen (optional, Schalter): drei Ringe mit Versatz -400/+200/+200 µm (bzw. -350/-150/0), geringe Leistung, hohe Geschwindigkeit.
Programme (Schraffur Abstand zur Kontur / Linienabstand / Leistung / Speed | Konturen Versätze / Leistung / Speed | Zusatzkonturen):
P-STD: 250 / 130 / 100 / 3000000 | 190 / 100 / 3000000 | keine
P-220: 250 / 130 / 100 / 3000000 | 190 / 100 / 3000000 | -400,200,200 / 25 / 9000000
P-MECH: 260 / 100 / 100 / 2700000 | 200 / 100 / 2200000 | -400,200,200 / 25 / 9000000
P-UFD: 150 / 100 / 100 / 7000000 | 145 / 80 / 4800000 | -400,200,200 / 12 / 9000000
P-S3: 450 / 175 / 100 / 10000000 | 190,130 / 40 / 3500000 | -350,-150,0 / 20,19,18 / 9000000
GF-160: 250 / 90 / 100 / 3140000 | 190 / 35 / 3000000 | -400,200,200 / 25 / 6500000
GF-220: 250 / 90 / 100 / 3300000 | 190 / 35 / 3000000 | -400,200,200 / 25 / 6500000
GF-S3: 420 / 130 / 90 / 8100000 | 320,-130 / 33 / 3000000 | keine
GF-S3-220: 420 / 130 / 95 / 8100000 | 320,-130 / 38 / 3000000 | -350,-150,0 / 20,19,18 / 9000000
T-BAL: 300 / 150 / 100 / 2700000 | 240 / 100 / 2100000 | keine
T-SOFT: 250 / 125 / 100 / 4000000 | 190 / 100 / 3500000 | keine
T-S3: 300 / 150 / 80 / 8100000 | 240,0 / 100 / 6300000 | keine
Achtung: der bisherige Standard-Linienabstand 0,128 mm wird für 190101 zu 0,130 mm (Original-Wert). Die Selbsttests mit Lampe.amprint (Lesen/Schreiben bitgleich) dürfen sich dadurch nicht ändern.

4. MATERIALDATEN UND ANALYSE
Dichten je Material (Teil / Pulver-Schüttdichte, g/cm³): PA12 0,98 / 0,40; PA12-GF 1,38 / 0,67; TPE 0,7896 / 0,40. Beschreibung je Material als Tooltip/Infotext:
- PA12: meistgenutztes SLS-Material, feste und langlebige Teile für Prototypen und Endanwendungen.
- PA12-GF: glasgefülltes PA12, sehr steif und schlagzäh, maßhaltig, für mechanische Anwendungen.
- TPE: thermoplastisches Elastomer, flexible gummiartige Teile, Bruchdehnung bis 438 %.
Neuer Tab "Analyse" neben Vorbereiten/Vorschau:
- Druckjob: Teile, Schichten, durchschnittliche Packungsdichte, Bauhöhe, Gesamtpulver, Gesamtgewicht Teile, Materialkosten (Preis pro kg eingeben, gespeichert in den Einstellungen), Probleme (Überschneidungen, außerhalb, Sensorfleck, Slice-Fehler).
- Tabelle je Teil: Name, Volumen (cm³), Gewicht (g, Volumen x Teildichte), Pulveranteil, Kosten. Sortierbar.
- Diagramm "Packungsdichte je Schicht" (% der Fläche je Schicht, aus den geslicten Schichten).
- Kostenmodell wählbar: "Teilvolumen x Faktor" (Kosten = Volumen x A) oder "Anteil am Gesamtpulver" (Kosten = Pulver x Auffrischrate x Teilvolumen / Volumen aller Teile), Felder A, Auffrischrate, Preis pro kg.

5. WERKZEUGE WIE IN CENTRAL
- Auswahl: Alle, Umkehren, Gleiche Teile (Doppelklick), große Teile, kleine Teile, Auswahl aufheben, Auswahl als Gruppe speichern (benannte Auswahlgruppen im Objekte-Tab).
- Verschieben: "Auf Nullpunkt", "Auf Importposition zurück", "Auf Boden absetzen".
- Drehen: "Ausrichtung zurücksetzen".
- Kopieren: "Im Raster kopieren" (Anzahl X-Y-Z und Abstand in mm), "Kopieren und eng stapeln" (auf vorhandene Teile stapeln), Schalter "Nach dem Kopieren automatisch platzieren".
- Rechtsklick-Menü zusätzlich: "Alle Teile löschen", "Teile außerhalb des Bauraums löschen", "Teil einfrieren" (= Sperren), "Nur verschieben erlauben" (Nesting darf das Teil nicht drehen).
- Nesting-Optionen: Ausrichtung je Teil (frei, aktuelle Lage beibehalten, liegend, stehend, schräg), Packungsdichte begrenzen ("höchstens … %", überzählige Teile werden entfernt, Meldung wie viele, wie in Central), Nesting-Höhe begrenzen, Mindestabstand Teile/Wand (bestehende Felder), "minimale Downskin-Fläche" (Ausrichtung mit möglichst wenig nach unten zeigender Fläche bevorzugen), "Einfaches Packen (Hüllquader)" als schnelle Alternative, "automatisch stoppen", Live-Anzeige Dichte/Höhe während des Nestings.
- Prüfen: "nur ausgewählte Teile", "hohe Auflösung".
- Ansicht: Umschalter Perspektive/Parallel. Vorschau: Schalter "Sprünge anzeigen".

6. VERBINDUNG ZUM DRUCKER (neues Fenster "Verbindungen", Symbol in der Kopfzeile)
Protokoll aus dem Central-Code gelesen, mit echtem Drucker noch ungetestet. Alles mit klaren Fehlermeldungen, Zeitlimit 5 s, nie den Editor blockieren (eigener Thread).
- Geräteliste "Lokale Drucker": "Automatisch suchen" (mDNS, Dienst _http._tcp.local., Name enthält "Sintratec_Remote_Machine"), "Manuell hinzufügen" (IP oder Hostname, z. B. 192.168.1.50; bei Hostname Rückfrage mit aufgelöster IP), "Aktualisieren" mit Uhrzeit der letzten Aktualisierung, Entfernen. Geräte in den Einstellungen speichern. Status je Gerät: online / offline / verbindet / Verbindung abgelehnt (Hinweis: "Netzwerkzugriff in den Druckereinstellungen erlauben").
- REST über http://<ip>:35997/ : GET common/machinemeta (familyName, moduleName, moduleSubtype, uniqueName; moduleName "LSS" oder "Fusion Module" = Lasermodul, "MHS" oder "Material Handling Module" = Materialmodul), GET common/active, GET common/mcu/status (mcuState).
- Geräteansicht: Geräteinfo (Name, Modul, IP), Druckjob-Speicher: GET common/printjobstorage/available, GET common/printjobstorage/freespace (Bytes, als GB anzeigen), GET common/printjobstorage/listmetas (Liste mit jobName, numberOfLayers, materialConfigID, hash, absolutePath). Knöpfe "Hochladen" (POST common/printjobstorage/upload?filename=<name.amprint>, Datei als application/octet-stream, Antwort true/false) und "Entfernen" (POST common/printjobstorage/remove?filename=<name>, Text). Vor dem Hochladen warnen, wenn materialConfigID des Jobs nicht zum gewählten Profil passt.
- Laufender Druck: GET lss/printagent/status alle 5 s (printing, success, progressInPercentage, timePrintingElapsed, timeEstimatedUntilFinished, timeEstimatedUntilSystemCooldownFinished, agentState, blueprintMeta). Anzeige: Job, Material, Fortschrittsbalken, verstrichene Zeit, Restzeit, Zeit bis Entnahme. Phasen deutsch: Vorbereiten, Drucker aufheizen, Pulvertemperatur erhöhen, heißes Pulverbett, Teile sintern, Isolationsschicht, gesteuertes Abkühlen, passives Abkühlen, fertig, fehlgeschlagen/abgebrochen.
- "Druck starten" (POST lss/printagent/start, Text = Dateiname) und "Druck abbrechen" (POST lss/printagent/abort, Text "ABORT") nur nach Bestätigungsdialog mit Jobname und Gerät. Nach Druckende "Fertig bestätigen" (POST lss/printagent/acknowledge-finish, Text "ACKNOWLEDGE_FINISH").
- Kamerabild: http://<ip>:4570/image_sinks/sinks/images/get_image alle 2 s laden und anzeigen, wenn erreichbar.
- Nach "Exportieren .amprint" zusätzlich Knopf "An Drucker senden" (öffnet die Geräteauswahl und lädt hoch).

NICHT ÜBERNEHMEN: Login, Lizenzdateien, Auto-Update, Firmware-Update, fremde Drucker (Kit, Fuse, Formiga, HP), Material-Developer-Vorlagen.

Tests: Profilwechsel setzt materialID/Schicht/Bauraum/Belichtung; Skalierung wird beim Slicen angewendet, nicht in der Anzeige; Sensorfleck-Standardwerte; Lampe.amprint-Roundtrip bleibt bitgleich; REST-Aufrufe gegen einen kleinen Test-Server (Mock) für machinemeta, listmetas, upload und status. MECHANICS.md um alles Neue ergänzen, mit Quelle "Central 2 Code".
```
