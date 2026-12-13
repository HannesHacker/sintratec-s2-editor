# Dateiformat `.amprint` (Sintratec S2)

Analysiert an `samples/Lampe.amprint` (Ausgabe von Sintratec Central). Die Datei enthält **keine Mesh-Daten**, nur fertig geslicte Laservektoren. Referenzimplementierung: [`tools/amprint.py`](../tools/amprint.py).

## Container

ZIP (Deflate) mit drei Einträgen in dieser Reihenfolge:

1. `smdpIndex`: JSON-Index (UTF-8, 2 Leerzeichen Einrückung)
2. `s2pex/`: Verzeichniseintrag
3. `s2pex/payload`: Binärdaten

## `smdpIndex`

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

Alle Werte in `configuration` sind Strings. `checksum` = CRC32 über `s2pex/payload`, die 4 Bytes **little-endian** als Hex (CRC `0xCA52217E` → `"7e2152ca"`). An zwei Dateien verifiziert.

## `s2pex/payload` (Little-Endian)

| Offset | Typ | Inhalt |
|---|---|---|
| 0 | 4 Byte | Magic `5B 2C 39 31` |
| 4 | uint32 | Anzahl Schichten |
| 8 | uint32 | Material-ID (190101 = PA12) |

Danach je Schicht: `uint32 n`, dann `n` Datensätze à 20 Byte (`int32` × 5):

| Feld | Bedeutung | Beobachtete Werte |
|---|---|---|
| x, y | Koordinate in µm, (0,0) = Bettmitte | Lampe: X −68,3…52,3 mm, Y ±60,4 mm |
| power | Laser beim Fahren zu diesem Punkt | 0 = Sprung, 100 = belichten |
| speed | Bewegungsparameter | 3000000; 30000000 bei Sprüngen innerhalb der Schraffur |
| type | Vektortyp | 200 = Schraffur, 300 = Kontur |

Kein Footer.

## Beobachtungen

- Je Schicht zuerst alle Schraffurpunkte, danach die Konturen. Konturen sind geschlossen.
- Schraffurabstand ca. 0,128 mm, Winkel wechselt je Schicht zwischen 135° und 45°.
- Schicht 0 ist die erste Schicht mit Geometrie (keine leeren Schichten).

### Vergleich mit dem Editor (`samples/central/richtungstest_190101.amprint`, Dez. 2026)

Richtungstest-STL (Würfel 10 mm auf +X, 5 mm auf +Y, 2 mm im Ursprung) in Central 2 geslict, Profil 190101 (PA12 Balanced, MCU-160 ohne Rampen), in Central verschoben. Gemessen mit `app/src/compare.rs`:

- Achsen wie in der STL (nicht gespiegelt, nicht gedreht). Einheit **µm** bestätigt: Konturmaße = STL-Maß × 1,046 − 2 × 0,19 mm.
- Schrumpfausgleich 1,046 (XY, um die Mitte des ganzen STL) und 1,020 (Z): 10-mm-Würfel = 102 Schichten, 5 mm = 51, 2 mm = 20.
- Kontur 0,19 mm innerhalb der Außenkante, Schraffurenden 0,06 mm innerhalb der Kontur (also 0,25 mm Einzug), Schraffurabstand 0,130 mm, 45° in geraden und 135° in ungeraden Schichten, ein gemeinsames Raster für alle Teile einer Schicht.
- Linien je Scanlinie hin und her (Boustrophedon) über alle Teile hinweg. Die Scanrichtung der ersten Linie dreht sich jede Schicht um −90° (45°, 315°, 225°, 135°, …), die Linien folgen 90° im Uhrzeigersinn dazu aufeinander.
- Die Lage des Rasters wechselt von Schicht zu Schicht scheinbar zufällig (bei gleicher Geometrie und gleichem Winkel). Die erste Linie liegt 0–0,13 mm vom Rand, die letzte 0,13–0,26 mm: Central lässt die letzte Linie vor dem Rand weg.
- Jede Schraffurlinie hat **3 mm Vor- und Nachlauf ohne Laser** im Scan-Tempo (`power 0`, `speed 3000000`, Typ 200): Sprung (30000000) zum Anlaufpunkt, 3 mm anfahren, belichten, 3 mm auslaufen. Die erste Linie einer Schicht beginnt ohne Vorlauf. Dadurch reicht die Datei bis 3 mm über die Teile hinaus.
- Konturen gegen den Uhrzeigersinn, von oben nach unten (größtes Y zuerst). Der **Startpunkt der Kontur** springt von Schicht zu Schicht zufällig auf eine andere Ecke (Naht verteilen).
- Wegen der zufälligen Rasterlage und Naht kann keine zweite Software bitgleich dieselbe Datei erzeugen. Der Editor macht ab 0.3.5 dasselbe mit festem Pseudo-Zufall (gleicher Job = gleiche Datei).

## Offene Punkte

- Schichtdicke steht nicht in der Datei (Annahme 0,1 mm).
- Sperrzylinder in Sintratec Central am Rand, geschätzt X = +65 mm, Y = 0, Ø 20 mm.
