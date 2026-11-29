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
| x, y | Koordinate, vermutlich µm, (0,0) = Bettmitte | Lampe: X −68,3…52,3 mm, Y ±60,4 mm |
| power | Laser beim Fahren zu diesem Punkt | 0 = Sprung, 100 = belichten |
| speed | Bewegungsparameter | 3000000; 30000000 bei Sprüngen innerhalb der Schraffur |
| type | Vektortyp | 200 = Schraffur, 300 = Kontur |

Kein Footer.

## Beobachtungen

- Je Schicht zuerst alle Schraffurpunkte, danach die Konturen. Konturen sind geschlossen.
- Schraffurabstand ca. 0,128 mm, Winkel wechselt je Schicht zwischen 135° und 45°.
- Schicht 0 ist die erste Schicht mit Geometrie (keine leeren Schichten).

## Offene Punkte

- Einheit µm nicht gesichert: Die Lampe reicht bis X = −68 mm, der Bauraum wird mit Ø 130 mm angegeben.
- Schichtdicke steht nicht in der Datei (Annahme 0,1 mm).
- Sperrzylinder in Sintratec Central am Rand, geschätzt X = +65 mm, Y = 0, Ø 20 mm.
