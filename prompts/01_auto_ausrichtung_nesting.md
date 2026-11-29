# Prompt für Craft Anything: Auto-Ausrichtung + 3D-Nesting (Sintratec S2)

> Alles unterhalb der Linie in Craft Anything einfügen.

---

Erweitere meine bestehende Sintratec-S2-App (SLS-Pulverdrucker, Material PA12, zylindrischer Bauraum). Die App soll **zwei neue Kernfunktionen** bekommen: **automatische Ausrichtung** der Teile und **automatisches 3D-Nesting** im Bauraum. Am Ende muss die App weiterhin eine `.amprint`-Datei erzeugen, die **bitgenau dem Format der Original-Software** entspricht (Spezifikation unten). Bestehende Funktionen bitte nicht kaputt machen.

## 0. Bedienung wie ein moderner Slicer (Vorbild: Bambu Studio)

Die App soll sich anfühlen wie ein moderner Desktop-Slicer im Stil von Bambu Studio / OrcaSlicer: gleiche Arbeitslogik und Bedienkonzepte, aber eigenes Design, eigener Name, keine fremden Logos. Konkret:

**Zwei Hauptansichten oben als Tabs:**
- **„Vorbereiten“**: 3D-Ansicht des Bauraums, Teile platzieren, ausrichten, nesten.
- **„Vorschau“**: Ergebnis nach dem Slicen, Schicht für Schicht.
- Großer Knopf **„Bauraum slicen“** oben rechts, danach wird daraus **„Exportieren (.amprint)“**.

**Layout „Vorbereiten“:**
- **Links oben: Druckeinstellungen** als Profil-Dropdowns (Drucker „Sintratec S2“, Material „PA12“, Prozessprofil „0,10 mm Standard“ usw.), darunter Parameter in Gruppen (Qualität, Schraffur, Abstände, Nesting). Umschalter „Einfach / Erweitert“ blendet Expertenparameter ein oder aus. Geänderte Werte farbig markieren, mit Rücksetz-Symbol je Wert.
- **Links unten: Objektliste** (Baumansicht mit Teilen und Kopien, Sichtbarkeit, Sperren, Stückzahl, Rechtsklickmenü: Duplizieren, Löschen, Ausrichten, Auf Fläche legen, Exportieren).
- **Mitte: 3D-Ansicht** mit dem zylindrischen Bauraum als Gitter am Boden und transparenter Hülle, Orbit/Pan/Zoom mit der Maus, Ansichtswürfel oben rechts (Oben, Vorne, Iso …).
- **Werkzeugleiste oben über der 3D-Ansicht** (Symbole mit Tooltip und Tastenkürzel): Hinzufügen, Löschen, **Auto-Ausrichten (Taste O)**, **Anordnen/Nesting (Taste A)**, Kopien hinzufügen, Verschieben (M), Drehen (R), Skalieren (S), **Auf Fläche legen (F)**, Schneiden, Messen.
- **Gizmos** direkt am Objekt: Pfeile zum Verschieben, Ringe zum Drehen, Griffe zum Skalieren. Daneben ein kleines Feld zur Eingabe exakter Zahlen.
- **„Auf Fläche legen“**: Teil anklicken, Flächen werden beim Überfahren hervorgehoben, Klick legt diese Fläche nach unten.
- **Unten rechts eine Infobox**: Teileanzahl, Bauhöhe, Schichten, Packungsdichte, geschätzte Druckzeit, Pulverbedarf.
- Drag & Drop von STL/3MF in das Fenster, Rückgängig/Wiederholen (Strg+Z / Strg+Y), Mehrfachauswahl mit Strg und Rahmenauswahl.

**Layout „Vorschau“:**
- **Rechts ein vertikaler Schichtregler** mit zwei Griffen (Bereich von–bis), Schichtnummer und Höhe in mm. Unten ein horizontaler Regler zum Abspielen der Laserbahnen innerhalb einer Schicht.
- **Legende links**: Farben nach Vektortyp (Schraffur, Kontur, Sprünge ein-/ausblendbar) oder nach Teil.
- Aktuelle Schicht als 2D-Draufsicht umschaltbar.
- Zusammenfassung: Schichtanzahl, Gesamtlänge der Belichtung, geschätzte Zeit, Hinweise und Warnungen (z. B. Teil außerhalb des Bauraums, Abstand unterschritten) als Liste, Klick springt zur betroffenen Stelle.

**Allgemein:** dunkles und helles Design umschaltbar, Akzentfarbe frei wählbar, Projekte als eigene Projektdatei speichern (Meshes, Positionen, Einstellungen), zuletzt geöffnete Projekte auf einer Startseite.

## 1. Ablauf für den Nutzer

1. STL- oder 3MF-Dateien laden (mehrere gleichzeitig, Stückzahl pro Teil einstellbar).
2. Knopf **„Auto-Ausrichten“**: jedes Teil bekommt seine beste Orientierung.
3. Knopf **„Auto-Nesting“**: alle Teile werden kollisionsfrei und möglichst dicht im zylindrischen Bauraum gepackt.
4. 3D-Vorschau des Bauraums (Zylinder als transparente Hülle, Teile farbig, Kollisionen rot). Teile bleiben danach manuell verschiebbar/drehbar, „Sperren“ pro Teil möglich (gesperrte Teile werden vom Nesting nicht bewegt).
5. Slicen und `.amprint` exportieren.

Rechenintensive Schritte (Ausrichten, Nesting, Slicen) in einem Web Worker laufen lassen, mit Fortschrittsbalken und „Abbrechen“. Die Oberfläche darf nicht einfrieren.

## 2. Automatische Ausrichtung (SLS-spezifisch)

Bei SLS gibt es **keine Stützstrukturen**, das Pulverbett trägt das Teil. Die Ausrichtung optimiert daher nicht Überhänge wie beim FDM, sondern:

- **Bauhöhe (Z) klein halten** → weniger Schichten, kürzere Druckzeit, weniger Pulver.
- **Große ebene Flächen nicht parallel zur Schicht legen** (Verzug/Curling). Große Platten um ca. 30–45° kippen.
- **Querschnittsfläche pro Schicht gleichmäßig** halten (keine riesigen Flächensprünge zwischen Schichten).
- **Runde Bohrungen/Zylinder möglichst parallel zur Z-Achse** stellen (werden dann rund statt treppig).
- Optional: eine vom Nutzer markierte **„Sichtfläche“** nach oben bzw. senkrecht stellen (beste Oberfläche).

Algorithmus:
- Kandidaten-Orientierungen: Normalen der größten Flächen der konvexen Hülle + ca. 500 gleichmäßig verteilte Richtungen (Fibonacci-Kugel), jeweils zusätzlich um Z gedreht so, dass die Grundfläche minimal wird.
- Für jeden Kandidaten einen gewichteten Score berechnen (Bauhöhe, Anteil großer horizontaler Flächen, Varianz der Querschnittsfläche, Bohrungsausrichtung).
- **Profile zur Auswahl**: „Schnell (minimale Höhe)“, „Qualität (wenig Verzug, runde Bohrungen)“, „Ausgewogen“ (Standard). Gewichte im Einstellungsdialog sichtbar und änderbar.
- Ergebnis pro Teil anzeigen (Score, Bauhöhe) mit Möglichkeit, die zweit- und drittbeste Orientierung durchzuklicken.

## 3. Automatisches 3D-Nesting

Bei SLS kann im ganzen Volumen gestapelt werden, Teile dürfen frei im Pulver „schweben“.

Randbedingungen (alle einstellbar):
- Bauraum: **Zylinder Ø 130 mm × 180 mm Höhe** (Standard, änderbar).
- Mindestabstand Teil–Teil: **3 mm** (Standard).
- Mindestabstand zur Zylinderwand: **5 mm**, zum Boden und zur Oberkante: **3 mm**.
- **Sperrzylinder (wie im Original Sintratec Central):** senkrechte Säule über die volle Bauhöhe **am Rand des Bauraums, nicht in der Mitte**. Standard: Mitte **X = +65 mm, Y = 0 mm, Ø 20 mm** (Werte einstellbar, in der 3D-Ansicht als graue Säule anzeigen, die die Zylinderwand schneidet). Kein Teil darf hinein, der Mindestabstand Teil–Teil gilt auch zur Säule. Nesting und Prüfung vor dem Export müssen das berücksichtigen.
- Erlaubte Rotation beim Nesting: „nur um Z“ (Ausrichtung bleibt erhalten, Standard) oder „frei“ (Ausrichtung darf geändert werden).

Algorithmus:
- Teile voxelisieren (Standard 1 mm, einstellbar), um den halben Mindestabstand aufdicken.
- Zylinder als Voxelmaske, Platzierung in Reihenfolge „größtes Volumen zuerst“, Heuristik „möglichst tief (Z), dann möglichst nah an der Mitte“, jeweils mit mehreren Drehwinkeln um Z (z. B. 0/30/60/…/330°).
- Danach Verbesserung per Simulated Annealing bzw. mehreren Zufallsstarts innerhalb eines Zeitlimits (Standard 30 s).
- Ziel: **minimale Gesamt-Bauhöhe** (→ weniger Schichten), sekundär hohe Packungsdichte.
- Passt nicht alles hinein: Teile, die nicht passen, klar auflisten und optional auf einen zweiten Druckjob verteilen.
- Kennzahlen anzeigen: Packungsdichte in %, Bauhöhe in mm, Schichtanzahl, Teileanzahl, geschätzte Druckzeit.
- Abschließend exakte Kollisionsprüfung auf Mesh-Ebene (nicht nur Voxel).

## 4. Slicen

- Schichtdicke einstellbar (Standard 0,1 mm), Material-ID Standard 190101 (PA12).
- Pro Schicht: Schnittkonturen berechnen, Innenfläche schraffieren, dann Konturen fahren.
- Schraffur: Linienabstand **0,128 mm** (aus Originaldatei abgeleitet), Winkel **wechselnd 135° / 45° von Schicht zu Schicht** (Schicht 1 = 135°, Schicht 2 = 45° usw.).
- Reihenfolge innerhalb einer Schicht: **zuerst alle Schraffurpunkte (Typ 200), danach alle Konturpunkte (Typ 300)**.
- Schichten, die kein Teil schneiden (z. B. unter dem tiefsten Teil), nicht exportieren: Schicht 0 ist die erste Schicht mit Geometrie. Die Bauhöhe ergibt sich also aus dem Nesting.

## 5. Ausgabeformat `.amprint` (muss exakt eingehalten werden)

Die `.amprint`-Datei ist ein **ZIP-Archiv** (Deflate) mit genau diesen drei Einträgen in dieser Reihenfolge:

1. `smdpIndex` (Datei ohne Endung, JSON-Text, UTF-8)
2. `s2pex/` (Verzeichniseintrag, 0 Byte)
3. `s2pex/payload` (Binärdaten)

### 5.1 `smdpIndex`

JSON mit 2 Leerzeichen Einrückung, **alle Werte in `configuration` als Strings**:

```json
{
  "format": "smdp",
  "version": "1",
  "modules": [
    {
      "id": "s2pex",
      "version": "2",
      "configuration": {
        "name": "Lampe",
        "checksum": "7e2152ca",
        "numberOfLayers": "327",
        "materialID": "190101",
        "targetLaserCalibrationVersion": "1"
      }
    }
  ]
}
```

- `name` = Jobname (Dateiname ohne Endung).
- `checksum` = **CRC32 der kompletten Datei `s2pex/payload`, die 4 Bytes in Little-Endian-Reihenfolge als 8 Hex-Zeichen klein geschrieben**. Beispiel: CRC32 = `0xCA52217E` → `"7e2152ca"`.
- `numberOfLayers` = Anzahl Schichten im Payload.
- `materialID` = `"190101"` (PA12), `targetLaserCalibrationVersion` = `"1"`.

### 5.2 `s2pex/payload` (alles Little-Endian)

Kopf (12 Byte):

| Offset | Typ | Inhalt |
|---|---|---|
| 0 | 4 Byte | Magic `5B 2C 39 31` (konstant) |
| 4 | uint32 | Anzahl Schichten (identisch mit `numberOfLayers`) |
| 8 | uint32 | Material-ID (190101) |

Danach für **jede Schicht** nacheinander:

- `uint32 n` = Anzahl Punkte dieser Schicht
- `n` Datensätze à **20 Byte**, je fünf `int32`:

| Feld | Bedeutung | Werte |
|---|---|---|
| x | X-Koordinate | Einheit µm, (0,0) = Bettmitte |
| y | Y-Koordinate | Einheit µm |
| power | Laser beim Fahren **zu diesem Punkt** | `0` = aus (Sprung), `100` = an (Belichten) |
| speed | Bewegungsparameter | `3000000` normal; `30000000` beim ersten Sprung einer Schicht und bei Sprüngen innerhalb der Schraffur |
| type | Vektortyp | `200` = Schraffur/Füllung, `300` = Kontur |

Jeder Linienzug beginnt mit einem Punkt `power=0` (Sprung zum Startpunkt), gefolgt von Punkten `power=100`. Konturen sind geschlossen: letzter Punkt = erster Punkt. Die Datei endet direkt nach dem letzten Datensatz der letzten Schicht (kein Footer).

### 5.3 Kompatibilität sicherstellen

- **Import-Funktion für `.amprint`**: vorhandene Dateien öffnen und Schicht für Schicht als 2D-Vektoren anzeigen (Schraffur und Kontur unterschiedlich gefärbt, Bettkreis eingeblendet). Damit kann ich die Ausgabe der App direkt mit der Originaldatei vergleichen.
- **Selbsttest**: eine geladene Original-`.amprint` unverändert wieder schreiben. Payload und Checksumme müssen bitgenau identisch sein.
- **Prüfung vor dem Export**: CRC32 neu berechnen, Schichtanzahl im Kopf = `numberOfLayers`, alle Punkte innerhalb des Bettkreises, sonst Export mit klarer Fehlermeldung blockieren.
- Skalierung (µm pro Einheit, Standard 1) und Ursprung als Einstellung unter „Erweitert“ anlegen, damit ich nach einem Testdruck kalibrieren kann.
- Große Dateien (70 MB Payload und mehr) mit `ArrayBuffer`/`DataView` schreiben, nicht mit Strings oder JSON.

## 6. Einstellungen speichern

Alle Parameter (Bauraum, Abstände, Schichtdicke, Schraffurabstand, Ausrichtungsprofil, Gewichte, Nesting-Zeitlimit) als Profil speichern und laden, mit „Auf Standard zurücksetzen“.
