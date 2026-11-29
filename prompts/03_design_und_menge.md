# Prompt: Design überarbeiten + Menge / Bauraum auffüllen

```
Überarbeite das Design der App, damit sie aufgeräumter, moderner und übersichtlicher wird. Funktionen bleiben erhalten.

DESIGN
- Einheitliches Design-System: dunkles Grundthema (Hintergrund #16181D, Panels #1F2228, Ränder #2C3038), eine Akzentfarbe (Grün #10B981) nur für Hauptaktionen und Auswahl. Abgerundete Ecken 8 px, Abstände im 8-px-Raster, eine Schrift (Inter), klare Größen: 13 px Standard, 15 px Überschriften.
- Kopfzeile auf das Nötigste reduzieren: links Logo + Projektname, Mitte die Tabs "Vorbereiten" / "Vorschau" als Segment-Schalter, rechts der große grüne Knopf "Bauraum slicen" (danach "Exportieren .amprint"). Neu/Öffnen/Speichern/Speichern unter/.amprint öffnen in ein Menü "Datei" (Burger-Symbol) verschieben, Rückgängig/Wiederholen als Pfeil-Symbole.
- Werkzeugleiste: EINE Zeile mit Symbolen statt Textknöpfen (Tooltip mit Name + Tastenkürzel), schwebend oben mittig über der 3D-Ansicht, in Gruppen mit Trennlinien: [Hinzufügen, Löschen] | [Verschieben, Drehen, Skalieren, Auf Fläche legen] | [Auto-Ausrichten, Nesting, Menge] | [Schneiden, Messen]. Aktives Werkzeug grün hinterlegt.
- Ansichtsknöpfe Iso/Oben/Vorne/Rechts durch einen kleinen klickbaren Ansichtswürfel oben rechts ersetzen.
- Linke Seitenleiste (feste Breite 320 px) mit zwei Tabs: "Einstellungen" und "Objekte". Einstellungen als einklappbare Karten (Bauraum, Qualität, Schraffur, Abstände, Sperrzylinder, Nesting, Ausrichtung) mit Symbol im Kartenkopf. Eingabefelder rechtsbündig, Einheit grau im Feld. Geänderte Werte mit orangem Punkt + Rücksetz-Symbol.
- Objekte-Tab: Liste als Karten mit kleinem 3D-Vorschaubild, Name, Maße (B×T×H), Stückzahl-Feld, Augen-Symbol (sichtbar), Schloss-Symbol (gesperrt). Leerer Zustand: große Drop-Zone mit Symbol "STL/3MF hierher ziehen".
- 3D-Ansicht: weicher Farbverlauf im Hintergrund, Bauraumboden mit feinem Gitter und Maßstab, Zylinderhülle dezent, Teile in hellem Grau mit sanfter Beleuchtung, ausgewähltes Teil mit grünem Umriss, Kollisionen rot. Sperrzylinder als graue massive Säule am Rand.
- Infobox unten rechts als halbtransparente Karte mit Symbolen je Kennzahl (Teile, Bauhöhe, Schichten, Packungsdichte als Fortschrittsbalken, Druckzeit, Pulverbedarf).
- Startseite: zentrierte Karte mit drei großen Kacheln mit Symbol ("Neues Projekt", "Projekt öffnen", ".amprint ansehen"), darunter "Zuletzt geöffnet" als Kacheln mit Vorschaubild und Datum. Hell/Dunkel-Schalter als Sonne/Mond-Symbol.

MENGE UND BAURAUM AUFFÜLLEN
Neue Funktion "Menge" (Werkzeugleiste und Rechtsklick auf ein Teil) mit Dialog für das ausgewählte Teil:
1. "Feste Anzahl": Eingabe "Ich brauche X Stück". Die App erzeugt die Kopien und nestet sie. Passt nicht alles in einen Bauraum, die Wahl anbieten: auf mehrere Druckjobs verteilen (Druckjob 1, 2, … im Dropdown oben) oder nur so viele wie passen.
2. "Bauraum maximal füllen": die App packt so viele Kopien dieses Teils wie möglich in den Bauraum, mit Abständen, Wandabstand und Sperrzylinder. Optional zusammen mit schon platzierten Teilen (die bleiben, die Lücken werden aufgefüllt). Optional eine maximale Bauhöhe vorgeben (z. B. "nur bis 60 mm füllen").
3. Ergebnis vor dem Übernehmen anzeigen: "38 Stück passen, Packungsdichte 21 %, Bauhöhe 172 mm, Druckzeit ca. 14 h". Knöpfe "Übernehmen" / "Abbrechen".
Berechnung im Web Worker mit Fortschritt und Abbrechen, Zeitlimit wie beim Nesting.
```
