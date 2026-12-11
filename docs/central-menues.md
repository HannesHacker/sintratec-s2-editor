# Sintratec Central 2: alle Menüs und Auswahlmöglichkeiten

Ausgelesen aus der Original-Software (`Sintratec Central 2/app/Central2_Launcher.jar` → `Central2.zip` → `app/Sintratec_Central2.jar`, Stand 15.03.2023), per Dekompilierung (CFR) und den Texten in den Klassen. Klassennamen in Klammern sind die (verschleierten) Originalklassen, zum Nachprüfen.

Spalte **Editor**: ✅ vorhanden, 🟡 teilweise/geschätzt, ❌ fehlt.

## 1. Aufbau des Hauptfensters

Central hat eine Menüleiste (`FXMLMenuBar.fxml`: Datei → Schließen, Bearbeiten → Löschen, Hilfe → Über) und links eine Seitenleiste mit vier Bereichen. Die eigentlichen Funktionen liegen in den Bereichen, nicht in der Menüleiste.

| Bereich | Inhalt | Editor |
|---|---|---|
| **Prepare** (Vorbereiten) | Druckeinstellungen wählen, Teile laden, anordnen, nesten | 🟡 |
| **Analyse** | Dichte, Gewicht, Kosten, Probleme je Teil und Druckjob | ❌ |
| **Print** | Druckjob erzeugen, speichern, an Drucker senden | ✅ (ab 0.2.0) |
| **Connections** / Local Systems | Drucker im Netzwerk finden, verbinden, Druckjobs hochladen, starten, überwachen | ✅ (ab 0.2.0, ungetestet) |
| Support / License | Lizenzdatei, Support-Mail | nicht nötig |

## 2. Prepare → Settings (Druckeinstellungen, `desktop.central2.c.b.g.b`)

Drei Reiter: **Print Job Settings**, **Cost**, **Material Developer Settings**. Rechts eine Zusammenfassung (SETTINGS / SUMMARY) mit Bild.

### 2.1 Print Job Settings: vier abhängige Auswahllisten

Jede Liste filtert die nächste. Am Ende steht genau eine *Materialkonfiguration* mit eigener Material-ID.

| Auswahl | Optionen | Info, die Central anzeigt | Editor |
|---|---|---|---|
| **Fusion Module** (System) | Sintratec S2 (ID 11), Sintratec S3 (ID 12), Sintratec Material Developer (ID 99, nur mit Lizenz) | Laserleistung: S2 10 W, S3 30 W | ✅ |
| **Build Module** | MCU-160 no ramps (1), MCU-160 (3), MCU-200 (2), MCU-220 (4), Material Developer (99) | Pulverfläche 160/160/200/220 mm rund, Pulverhöhe 400 mm, Beschichter „blade“ (no ramps) bzw. „blade + ramps upgrade“ | ✅ (ohne MCU-200, hat kein Profil) |
| **Material** | PA12 (Polyamide 12), PA12-GF (glass filled), TPE (Thermoplastic Elastomer), No Powder, Generic, Developer material | Beschreibungstext je Material (siehe 2.3) | ✅ |
| **Printing configuration** (Druckmodus) | Balanced, Mechanical, Soft, Ultra Fine Detail, Dry Run | Druckmodus, Schichthöhe, max. Teilgröße (Ø), max. Teilhöhe, ggf. Hinweis („preview, might have reduced dimensional accuracy“, „New“, „Coming Soon“) | ✅ |

Knopf **Use Settings** übernimmt die Auswahl (gespeichert als `value.lastMaterialConfig`).

### 2.2 Alle Materialkonfigurationen (`embedded.c.b.a.c.c.a`…`z`)

Material-ID = Wert für `materialID` im `.amprint` (smdpIndex und Payload). Druckfläche = empfohlener Bereich (Ø × Höhe, ohne Skalierung). Skalierung = Schwundausgleich X/Y und Z, mit dem Central die Teile vor dem Slicen vergrößert.

| Material-ID | System | Baumodul | Material | Druckmodus | Schicht | Druckfläche Ø × H | Skalierung XY / Z | Belichtung | Hinweis |
|---|---|---|---|---|---|---|---|---|---|
| **190101** | S2 | MCU-160 no ramps | PA12 | Balanced | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-STD | Standard, = Lampe.amprint |
| 210120 | S2 | MCU-160 no ramps | TPE | Soft | 100 µm | 140 × 120 mm | 1,021 / 1,0037 | T-SOFT | |
| 210122 | S2 | MCU-160 | TPE | Soft | 100 µm | 140 × 300 mm | 1,021 / 1,0037 | T-SOFT | |
| 210123 | S2 | MCU-160 | TPE | Balanced | 100 µm | 140 × 300 mm | 1,021 / 1,0037 | T-BAL | |
| 210312 | S2 | MCU-160 | PA12 | Balanced | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-STD | |
| 210607 | S2 | MCU-160 no ramps | PA12-GF | Balanced | 100 µm | 130 × 360 mm | 1,036 / 1,017 | GF-160 | |
| 210722 | S2 | MCU-220 | PA12 | Balanced | 100 µm | 180 × 340 mm | 1,046 / 1,020 | P-220 | |
| 211215 | S2 | MCU-160 no ramps | No Powder | Dry Run | 100 µm | 190 × 340 mm | 1,0421 / 1,019 | P-STD | nur Entwickler, Laser abstecken |
| 211223 | S2 | MCU-160 no ramps | PA12 | Mechanical | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-MECH | „preview, might have reduced dimensional accuracy“ |
| 220309 | S2 | MCU-160 | PA12 | Mechanical | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-MECH | wie oben |
| 220323 | S2 | MCU-160 no ramps | TPE | Balanced | 100 µm | 140 × 120 mm | 1,021 / 1,0037 | T-BAL | |
| 220914 | S2 | MCU-160 | PA12-GF | Balanced | 100 µm | 130 × 360 mm | 1,036 / 1,017 | GF-160 | |
| 230118 | S2 | MCU-220 | TPE | Balanced | 100 µm | 180 × 300 mm | 1,021 / 1,0037 | T-BAL | |
| 230119 | S2 | MCU-220 | TPE | Soft | 100 µm | 180 × 300 mm | 1,021 / 1,0037 | T-SOFT | |
| 230125 | S2 | MCU-160 | PA12 | Ultra Fine Detail | **50 µm** | 130 × 360 mm | 1,046 / 1,020 | P-UFD | „New“, Beta-Lizenz |
| 230126 | S2 | MCU-220 | PA12-GF | Balanced | 100 µm | 180 × 340 mm | 1,036 / 1,017 | GF-220 | „Coming Soon“ |
| 230130 | S2 | MCU-220 | PA12 | Mechanical | 100 µm | 180 × 340 mm | 1,046 / 1,020 | P-MECH | |
| 210629 | S3 | MCU-160 no ramps | PA12 | Balanced | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-S3 | |
| 210701 | S3 | MCU-160 | PA12 | Balanced | 100 µm | 130 × 360 mm | 1,046 / 1,020 | P-S3 | |
| 221110 | S3 | MCU-160 no ramps | PA12-GF | Balanced | 100 µm | 130 × 360 mm | 1,036 / 1,017 | GF-S3 | |
| 221111 | S3 | MCU-160 | PA12-GF | Balanced | 100 µm | 130 × 360 mm | 1,036 / 1,017 | GF-S3 | |
| 221112 | S3 | MCU-160 no ramps | TPE | Balanced | 100 µm | 140 × 120 mm | 1,021 / 1,0037 | T-S3 | |
| 221113 | S3 | MCU-160 | TPE | Balanced | 100 µm | 140 × 300 mm | 1,021 / 1,0037 | T-S3 | |
| 221114 | S3 | MCU-220 | TPE | Balanced | 100 µm | 200 × 300 mm | 1,021 / 1,0037 | T-S3 | |
| 230127 | S3 | MCU-220 | PA12-GF | Balanced | 100 µm | 200 × 340 mm | 1,036 / 1,017 | GF-S3-220 | „Coming Soon“ |
| 230203 | S3 | MCU-220 | PA12 | Balanced | 100 µm | 200 × 340 mm | 1,046 / 1,020 | P-S3 | |
| 210223 | Material Developer | Material Developer | Developer material | aus eigenen JSON-Dateien | | | | | nur mit Lizenz |

Alle Konfigurationen haben denselben **Sensorfleck** (siehe 2.4). Die maximale Teilhöhe rechnet Central zusätzlich aus dem Pulvervorrat nach (400 mm Pulverhöhe minus Zuführ-Reserve, geteilt durch den Pulverbedarf je Schicht).

### 2.3 Grundmaterialien (`embedded.c.b.a.c.a.b`…`g`)

| Material | Langname | Teildichte | Schüttdichte Pulver | Beschreibung (Kurzfassung) |
|---|---|---|---|---|
| PA12 | Polyamide 12 | 0,98 g/cm³ | 0,40 g/cm³ | meistgenutztes SLS-Material, fest und langlebig |
| PA12-GF | Polyamide 12 glass filled | 1,38 g/cm³ | 0,67 g/cm³ | glasgefüllt, sehr steif, maßhaltig |
| TPE | Thermoplastic Elastomer | 0,7896 g/cm³ | 0,40 g/cm³ | flexibel, gummiartig, Bruchdehnung bis 438 % |
| No Powder | No Powder | 0 | 0 | nur Entwicklung: Heizer 40 °C, Pulver 0 °C, Laser abstecken |
| Generic | Generic Polymer | 1,0 | 0,5 | 100 % Skalierung, nicht zum Drucken |
| Developer material | Developer material | 1,0 | 0,5 | Werte aus eigenen Konfigurationsdateien |

### 2.4 Sensorfleck statt Sperrzylinder

Was der Editor als „Sperrzylinder“ schätzt, heißt in Central **Sensor Spot Area** (Prüfschritt „Checking Sensor Spot Area“, `desktop.central2.d.d`). Werte in **jeder** Konfiguration: Zylinder **Ø 22 mm**, Mitte **X = 62,5 mm, Y = 0** (von der Bettmitte), über die **ganze Druckhöhe**. Es ist die Stelle, auf die das Pyrometer die Pulvertemperatur misst; dort darf kein Teil liegen. (Editor bis 0.1.0: Ø 20 mm bei X = 55 mm, geschätzt; ab 0.2.0 ✅.) Am 11.12.2026 mit einem Central-Export geprüft: Die `.amprint`-Achsen sind die STL-Achsen, die Säule steht in Central auf +X, also liegt der Fleck auch in der Datei bei X = +62,5 mm.

### 2.5 Belichtungsprogramme (`g.a.a.a.*`)

Werte in Einheiten der `.amprint`-Datensätze (Leistung in %, Geschwindigkeit im Feld `speed`, Abstände in µm). Schraffur „90° Rotating Hatching“ (`Hatch4x90`): Winkel 45°, −45°, −135°, 135° je Schicht reihum (als Linienrichtung = 45°/135° abwechselnd, wie im Editor). Sprünge in der Schraffur immer 30 000 000.

| Kürzel | Verwendet für | Schraffur: Abstand zur Kontur / Linienabstand / Leistung / Speed | Konturen: Versatz / Leistung / Speed | Zusatzkonturen |
|---|---|---|---|---|
| P-STD | PA12 Balanced, Dry Run | 250 / **130** / 100 % / 3 000 000 | 190 / 100 % / 3 000 000 | – |
| P-220 | PA12 MCU-220 (S2) | 250 / 130 / 100 % / 3 000 000 | 190 / 100 % / 3 000 000 | 3 Ringe (−400/200/200 µm), 25 %, 9 000 000 |
| P-MECH | PA12 Mechanical | 260 / 100 / 100 % / 2 700 000 | 200 / 100 % / 2 200 000 | 3 Ringe, 25 %, 9 000 000 |
| P-UFD | PA12 Ultra Fine Detail | 150 / 100 / 100 % / 7 000 000 | 145 / 80 % / 4 800 000 | 3 Ringe, 12 %, 9 000 000 |
| P-S3 | PA12 auf S3 | 450 / 175 / 100 % / 10 000 000 | 190 und 130 / 40 % / 3 500 000 | 3 Ringe (−350/−150/0), 20/19/18 %, 9 000 000 |
| GF-160 | PA12-GF MCU-160 (S2) | 250 / 90 / 100 % / 3 140 000 | 190 / 35 % / 3 000 000 | 3 Ringe, 25 %, 6 500 000 |
| GF-220 | PA12-GF MCU-220 (S2) | 250 / 90 / 100 % / 3 300 000 | 190 / 35 % / 3 000 000 | 3 Ringe (−400/200/200), 25 %, 6 500 000 |
| GF-S3 | PA12-GF S3 | 420 / 130 / 90 % / 8 100 000 | 320 und −130 / 33 % / 3 000 000 | – |
| GF-S3-220 | PA12-GF S3 MCU-220 | 420 / 130 / 95 % / 8 100 000 | 320 und −130 / 38 % / 3 000 000 | 3 Ringe (−350/−150/0), 20/19/18 % |
| T-BAL | TPE Balanced | 300 / 150 / 100 % / 2 700 000 | 240 / 100 % / 2 100 000 | – |
| T-SOFT | TPE Soft | 250 / 125 / 100 % / 4 000 000 | 190 / 100 % / 3 500 000 | – |
| T-S3 | TPE auf S3 | 300 / 150 / 80 % / 8 100 000 | 240 und 0 / 100 % / 6 300 000 | – |

Die Ringe der Zusatzkonturen hängen zum Teil von der Teilgeometrie ab (`-n6, n5, n5`); die Zahlen oben sind die festen Fälle.

### 2.6 Cost (Reiter)

Kostenmodell-Name, Materialkosten pro kg, Altpulver-Mischrate, Systemauslastung, Erfolgsquote, Kosten Lasersystem / Materialhandling / Nachbearbeitung, Abschreibungsdauer, Servicevertrag, Softwarelizenz, Verbrauchsmaterial pro Jahr. Drei mitgelieferte Modelle (`cost-config-descriptions/`):

- **PA12 Part Volume Factor**: Kosten = Teilvolumen × A
- **PA12 Total Powder Fill**: Kosten = Pulver × Auffrischrate × Teilvolumen / Volumen aller Teile
- **PA12 AMS**: Preisschätzung des Sintratec-Druckservices

Editor: ❌.

### 2.7 Material Developer Settings (Reiter, nur mit Lizenz)

Arbeitsordner wählen, alle Konfigurationsdateien prüfen („Check“), Vorlagen erzeugen: **Print Agent Config**, **Mesh Edit Config**, **Slicing Options**, **Exposure Program**, **Heat Ring** (`PrintAgentConfig.json`, `MeshEditConfig.json`, `SlicingOptions.json`, `ExposureProgramFunction.json`, `HeatRingConfig.json`). Prüfgrenzen u. a.: Schichtdicke 0,01–2 mm, Bauraum Ø 50–220 mm, Höhe 50–400 mm, Skalierung 0,1–3 %, Laserleistung 0–100 %. Editor: ❌ (optional).

## 3. Prepare → Werkzeuge und Kontextmenü (`desktop.central2.c.b.f.b`, `b.a.d.g`)

| Werkzeug | Optionen | Editor |
|---|---|---|
| **Welcome / Import** | STL per Drag & Drop, „import file“, `.stec`-Projekte, „export arrangement“ | ✅ (STL/3MF) |
| **Select parts** | select all, select inverse, **select twins** (Doppelklick), **select big parts**, **select small parts**, clear selection, **save selection** → benannte **Auswahlgruppen** („SAVED SELECTION GROUPS“) | 🟡 |
| **Move parts** | X/Y/Z move, **move to zero point**, **move to pre-import coordinates**, **drop part** (auf Boden) | 🟡 |
| **Rotate parts** | X/Y/Z rotation, 3D-Drehwerkzeug („accept rotation“), **reset orientation**, **Automatically rotate parts** („smart rotating“) | ✅ |
| **Copy parts** | COPY (Anzahl, „Auto place parts after copy“), **COPY IN GRID** (Raster X-Y-Z, Abstand mm), **COPY AND STACK TIGHTLY** (stack on top) | 🟡 (Menge) |
| **Nest parts** | BASIC PARTS PACKING („simple bounding box packing“) oder ADVANCED NESTING (Lizenz); Optionen: **Ausrichtung je Teil** (free, keep current upright, lying flat, standing up, slanted), **individual nesting options**, **minimal distance between parts**, **minimal distance from walls**, **minimal down skin**, **limit build density** (%), **limit nesting height** (mm), **automatically stop**, Live-Anzeige „density / height / status“, stop nesting | 🟡 |
| **Analyze parts** | Check for intersection, **Check selected parts only**, **Check with high resolution**; Ergebnis farbig (orange = Überschneidung, rot = nicht prüfbar) | ✅ |
| Kontextmenü (Rechtsklick) | copy and auto place (Strg+C/V), copy and don't auto place, delete selected (Entf), **delete all parts**, **delete parts outside build volume**, **freeze part**, allow translation only, nesting options, undo/redo | 🟡 |
| Ansicht | Kamera links/rechts drehen, Draufsicht, Startposition, **Perspektive ↔ Parallel**, Zoom +/− | 🟡 |
| Warnungen | „Models outside of recommended volume“ (empfohlener Bereich, Qualitätsverlust), „Not all models inside printer“ (wird abgeschnitten) | 🟡 |

## 4. Analyse (`desktop.central2.c.b.a.d`)

Druckjob-Übersicht: Job-Name, Anzahl Teile, Schichten, **Average Density** (Packungsdichte), **System Occupation** (Belegungszeit), **Time to Part** (bis zur Entnahme), **Total Powder**, **Total Parts Weight**, **Material Cost** (änderbar, pro kg), **Total Parts Material Cost**, Probleme (Intersections, Out of bounds, Processing Errors).
Teiletabelle: Name, Part ID, Volumen (cm³), Gewicht (g), **Pulver je Teil**, **Kosten je Teil**, Probleme.
**Generate Density Chart**: Packungsdichte [%] je Schicht als Diagramm.
Knöpfe „Back to Arrange“, „Export Print Job“. Editor: ❌ (nur Infobox mit Schätzungen).

## 5. Print (`desktop.central2.c.b.b.b`)

Zusammenfassung: Fusing System, Material Core, Material, Print Mode, Print Height, „%d layers (%.1f mm height)“.
1. **Generate Print Job** → „Create and Save Print Job“ (`.amprint`, Ordner `export.printjobdirectory`), Schritte: Slicing parts, Calculating Powder Usage, Checking Print Range, Checking Sensor Spot Area, Finding Part Intersections, Generating Laser Paths.
2. **Send to Printer** → „Show Local Systems“ (öffnet Connections).
Schichtvorschau mit Regler „Layer x/y“ und Schalter **draw jumps**. Editor: ✅ Export und Vorschau, ❌ Senden, 🟡 Sprünge anzeigen.

## 6. Connections / Local Systems (`desktop.central2.c.b.c.*`, `g.b.a.*`)

| Bereich | Optionen | Editor |
|---|---|---|
| **LOCAL FLEET** | Liste der Drucker: **automatically add remote Sintratec devices** (Netzwerksuche), **manually add remote Sintratec devices** (IP oder Hostname, z. B. 123.123.123.123), **refresh list**, „last refresh: HH:mm“; Status je Gerät: online, offline, connecting, connection refused; Module: Fusion Module (LSS), Material Handling Module (MHS), Build Module; entfernen | ❌ |
| Gerät öffnen | **Device Information** (Name, Modul, IP), **Live Stream** (Kamerabild), **Live Print Job** (Material, Schichten, verstrichene Zeit, Restbelegung, Zeit bis Entnahme, Phase), **abort print job** (mit Rückfrage) | ❌ |
| **PRINT STORAGE** | Druckjobs auf dem Drucker: Liste (Name, Material, Schichten), freier Speicher in GB, **upload** (`.amprint`, `.pex`, `.smdp`), entfernen, **start this print** | ❌ |
| Druckphasen (Anzeige) | preparing to print, heating up the printer, raising the powder temperature, creating hot powder bed, fusing parts, creating insulation bed, controlling cool down, passive cool down, print finished, print failed or was aborted | ❌ |

Technik (aus dem Code, mit echtem Drucker **nicht** getestet):
- Suche per mDNS: Dienst `_http._tcp.local.`, Name enthält `Sintratec_Remote_Machine`. Gespeicherte Geräte in `RemoteSystemMeta.json`.
- REST über HTTP, Port **35997**: `GET common/machinemeta` (familyName, moduleName, moduleSubtype, uniqueName), `GET common/active`, `GET common/mcu/status` (mcuState), `GET common/printjobstorage/available | freespace | listmetas | loading-metas`, `POST common/printjobstorage/upload?filename=…` (Datei als `application/octet-stream`), `POST common/printjobstorage/remove?filename=…`, `GET lss/printagent/status` (printing, success, progressInPercentage, timePrintingElapsed, timeEstimatedUntilFinished, timeEstimatedUntilSystemCooldownFinished, agentState, blueprintMeta), `POST lss/printagent/start` (Text: Dateiname), `POST lss/printagent/abort` (Text `ABORT`), `POST lss/printagent/acknowledge-finish` (Text `ACKNOWLEDGE_FINISH`).
- Kamerabild: Port **4570**, `image_sinks/sinks/images/get_image`.
- Job-Metadaten auf dem Drucker: jobName, numberOfLayers, materialConfigID, hash, absolutePath; Ladeinfo: feederCapacityUM, printHeight, materialName, mcuMustMatch, requiredMCUTypeID.

## 7. Nicht übernehmen

Login (nicht implementiert), Lizenzdatei/Lizenzanfrage, Auto-Update, Firmware-Update der Druckermodule, Generic-Konfigurationen fremder Drucker (Kit, Fuse, Formiga, HP; „not used for printing“).
