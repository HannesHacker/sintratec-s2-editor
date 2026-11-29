# Central 2 Launcher – mechanics sheet

Original: `Central2_Launcher.exe` is a jpackage stub (MSVC, KERNEL32/SHELL32/USER32 only) that starts
`app/Central2_Launcher.jar` (Java 17, JavaFX 12) with main class `ch.sintratec.central.launcher.Launcher`.
All behaviour lives in that class plus `sintratec-central-framework-2.6.7.jar`. Sources below are
`Class.method` in those jars (read with java_method_show / constant-pool strings).

## Native starter — `Central2_Launcher.exe` (Ghidra, stock jpackage `jpackageapplauncherw`)
`Central2.exe` (inside Central2.zip) is the same starter: same code, the string `jpackageapplauncherw`
at the same address 0x140057ac4 (ev_ac542f16…); only resources/name differ.
| Address | Function (from its own strings) | Rule |
|---|---|---|
| 0x1400186f0 | WinLauncher `launchApp` / main | root = exe folder; runtime folder `root\runtime`; loads `runtime\bin\jli.dll`; `SetDllDirectory(runtime\bin)`; runs Java in its own process. Other branch: relaunch itself with `CreateProcessW(GetCommandLineW())`, wait, fail with "Child process exited with code N" if non-zero. |
| 0x1400048b0 | `AppLauncher::createJvmLauncher` | config file = `root\app\<exe name>.cfg`; in values `$APPDIR` = `root\app`, `$BINDIR` = exe folder, `$ROOTDIR` = root. Command-line arguments replace `[ArgOptions] arguments`. |
| 0x140005920 | `findJvmLib` | Java folder = `[Application] app.runtime` if set, else `root\runtime` (logs "Property … not found … Using Java runtime from …"); first existing JVM library wins, else error "Failed to find JVM in "…" directory." |
| 0x140018480 | JVM library path | `bin\server\jvm.dll` under the Java folder. |
| 0x1400135d0 | `Jvm::initFromConfigFile` | Java arguments in order: `--module-path` (app.modulepath), `-classpath` (all `app.classpath` joined), `-splash:<file>` (app.splash, if the file exists), each `java-options`, `-Djpackage.app-path=<exe>`, main module, `app.mainclass`, `-jar <app.mainjar>`, then the arguments. |
| 0x1400143f8 | `JLI_Launch` | hands the list to the JVM ("Failed to launch JVM" on error). |

Values in this package: `Central2_Launcher.cfg` → main class `ch.sintratec.central.launcher.Launcher`, 35 classpath jars, `java-options=-Djpackage.app-version=1.0`.
`Central2.cfg` → main class `ch.sintratec.desktop.central2.a`, 107 classpath jars, same java option.

Rebuild: one native program replaces both the starter and the Java launcher. It finds the
install package through `app/Central2_Launcher.cfg` (classpath jar holding `Central2.zip`), and where
`Central2.exe` can't run (macOS/Linux) it does what that starter does with `app/Central2.cfg`:
`java -classpath … -Djpackage.app-version=1.0 -Djpackage.app-path=… ch.sintratec.desktop.central2.a <args>`
(Java from `app.runtime`, else `runtime/bin`, else `$JAVA_HOME`/PATH; `:` as separator off Windows).
Splash, module path and `--module-path` are not used by these cfg files, so they are not rebuilt.

## Window — `Launcher.start(Stage)` (ev_38b1bb5d…)
| What | Value |
|---|---|
| Size | 300 × 210 (Scene) |
| Style | `StageStyle.TRANSPARENT` (no frame), title "Sintratec Central Launcher" (rebuild: neutral "Central Launcher") |
| Background | `#272731` (`launcher.css`, `#launcher-root-pane`) |
| Layout | VBox, `TOP_CENTER`: logo 120×120 (margin top 20), main label (margin top 15), secondary label (margin top 5, left/right 10) |
| Labels | monospaced, 16 px, white (`#main-label`) |
| Logo | `sintratec-cmyk-white_square-stroked.png` — rebuild draws a neutral placeholder (two outlined diamonds) |
| Moving | drag anywhere (`lambda$start$0/1`: press stores scene offset, drag sets stage X/Y) |

## Animation — `Launcher.lambda$start$2` (ev_0804b37f…)
- Timeline: one KeyFrame every **100 ms**, endless.
- `timeLineCounter = (timeLineCounter + 1) % 5`; the main text only changes when it is 0 → every **500 ms**.
- `points = points % 3 + 1` → 1,2,3,1,… ; text = state word + `" .  "`, `" .. "`, `" ..."` (concat recipes `\1 .  `, `\1 .. `, `\1 ...`).
- State words: LAUNCHING → "launching", UPDATING → "updating", EXTRACTING → "extracting".
- Secondary label: empty while launching/updating; while extracting the current zip entry name (updated every tick).
- Initial state LAUNCHING (`Launcher.<init>`), so the first text (after 100 ms) is "launching .  ".

## Folders — `OsFileTools` (framework) + `Launcher` constants
- Data folder = `user.home` + `AppData/Local` (Windows), `Library/Application Support` (macOS), `.local/share` (other).
- Home `Sintratec/Central2/`; main jar `app/Sintratec_Central2.jar`; libs `app/lib/`;
  full-update zip `Sintratec/Central2.zip`; partial update `Central2/update/update-vector.xml`,
  `update/app/Sintratec_Central2.jar`, `update/app/lib/`; native exe `Central2.exe`; runtime `runtime/bin/java.exe`.
- Settings: `Central2/etc/settings.config` (Java properties).

## Procedure — `Launcher.updateAndLaunch()` (ev_75e3eb64…), run on one worker thread (`Launcher$1.call`)
1. **First install** if neither main jar nor `Central2.zip` exist: state EXTRACTING; delete home folder (only succeeds when empty, `File.delete`), create it, unpack the `Central2.zip` that is embedded in the launcher jar into home, entry by entry (directories ending in `/` are created).
   Rebuild: the package is taken from `Central2.zip` next to the program, or from the original `Central2_Launcher.jar` next to it (or in `app/`).
2. **Full update** if `Sintratec/Central2.zip` exists: state EXTRACTING; recreate home, delete `app/` recursively, unpack the zip into home (existing files made writable first), then delete the zip.
3. **Else partial update** if `update-vector.xml` exists: state UPDATING; for each element:
   `<mainjar>` → copy `update/app/Sintratec_Central2.jar` over the main jar;
   `<lib n="…" operation="rm">` → delete `app/lib/…`; `operation="cp"` → copy `update/app/lib/…` to `app/lib/…`.
   Then delete the xml and the update folder (folder delete only succeeds when empty, as in the original).
4. **Launch** if the main jar exists: state LAUNCHING.
   - `getAdditionalJVMOptions`: if `settings.jvmOptions.maxHeap` is set → `-Xmx<value>M`; value `auto` → total RAM in MB × **70** / 100 (`percentageOfSystemMemoryForJVM = 70`, `<clinit>`).
   - No option → run `Central2.exe`; with option → `runtime/bin/java.exe <opt> -jar app/Sintratec_Central2.jar`. All launcher arguments are passed on. Working folder: home (estimated from the shared concat recipe).
   - `LAUNCH_IN_SAME_RUNTIME = false` (`<clinit>`), so the "launcher runtime" branch is dead code and not rebuilt.
   - The first line Central 2 prints hides the launcher window (`lambda$updateAndLaunch$4` → `primaryStage.hide`); the launcher keeps reading until Central 2 exits.
5. `Launcher$1.done`: stop timer, `Platform.exit()` → the launcher quits. Errors are only logged ("IOException in Update And Launch Procedure:").

## Settings precedence — `ConfigManager.<init>` (ev_0a713137…)
`dev.config` → `settings.config` → `internalsettings.config` (DESede/CBC encrypted) → runtime. First match wins.
Rebuild reads `dev.config` and `settings.config`; the encrypted file is not read.

## Deliberate differences (cross-platform)
- Without `Central2.exe` (macOS/Linux) Central 2 is started like that starter would (see "Native starter" above); with no `Central2.cfg` either, `java -jar app/Sintratec_Central2.jar`.
- **Dead update server.** The maker's server answers non-200 for `release/software/Central2/app/current-version.xml`
  (central2.log "Could not find resource …"). Central 2's update check (`updating.a.a`) then returns `d.c`,
  and `updating.c.a(d)` shows `updating.c.b()`: the "Auto Update Failed / contact support" alert, which has
  **no** off switch. Only an `UnknownHostException` in the download (`updating.a.b`, handler at pc 273) returns
  `d.b` → `updating.c.c()`, whose alert is skipped when `settings.hideNoInternetConnectionInfo` is true.
  Connection refused is an IOException → `d.c`, so a dead local port would not help; `update.doAutoUpdate=false`
  shows "Warning 73: Software updating disabled" on Windows (`updating.c.a()`), so that doesn't help either.
  Rebuild: before launching, append to `etc/settings.config` whichever of these keys are missing:
  `settings.hideNoInternetConnectionInfo = true`, `update.BASE_URL = http://central2-update.invalid`
  (`.invalid` never resolves, RFC 2606) and the other defaults from `defaultUpdateSettings.config`
  (PATH_S3_VERSION_XML, PATH_S3_LIB_DIR, PATH_S3_CENTRAL_JAR, PATH_S3_CENTRAL2_ZIP, forceUpdateJarAndLibs=false,
  forceMajorUpdate=false), because `updating.a.a` may skip loading those defaults once an `update.` key exists.
  To use a real update server again, delete the `update.` lines.
- Placeholder logo is turned by 180° (the person's request).
- On an error the message stays visible for 8 s before the launcher quits (original quit silently).
- `--screenshot <file.png>` only shows the window (state it would enter, no files touched), saves a picture after 120 frames and exits.

# S2 print-job editor (`--editor`, or the copy "S2 Druckjob-Editor.exe")

## .amprint (checked against Lampe.amprint and printJob.amprint written by Central 2)
- ZIP: `smdpIndex` (deflate), `s2pex/` (stored dir), `s2pex/payload` (deflate). Index JSON exactly as written
  (2-space indent, string values, no trailing newline). checksum = CRC32(payload) as 4 little-endian bytes in
  lowercase hex (Lampe: CRC 0xCA52217E → "7e2152ca", verified).
- Payload: magic `5B 2C 39 31`, u32 layers, u32 material (190101), per layer u32 n + n × 5 int32
  (x µm, y µm, power 0/100, speed, type 200 hatch / 300 contour). No footer. Lampe: 327 layers, 70 272 900 bytes.
- Self-test `real_file_roundtrip` (AMPRINT_SAMPLE=…Lampe.amprint): decode → encode is bit-identical, checksum matches.
- Observed in the originals: layer 0 hatches at **45°**, layer 1 at **135°** (even/odd); first record of a layer is a
  jump with speed 30 000 000; hatch first, then contours. The originals also contain many hatch jumps with speed
  3 000 000 and runs of several jumps; the rebuild follows the person's rule (all hatch jumps 30 000 000).

## Slicing
Cut planes at (k + 0.5) × layer height; layer 0 = first plane cutting a part (leading/trailing empty layers dropped).
Hatch: global scan grid, spacing 0.128 mm, even–odd fill, boustrophedon. Contours closed (last = first).
File units: (mm × 1000 + origin µm) / scale (µm per unit, default 1).

## Orientation (estimated scoring, lower = better)
Candidates: 20 largest planar normal clusters face-down + N Fibonacci directions (default 500); final Z rotation =
minimum-area bounding rectangle of the 2D hull. Terms: height / bbox diagonal; Σ large planar regions (≥5 % area)
× max(0, 1 − tilt/30°); mean |ΔA| between 32 cross-sections / max A; staircase Σ area·sin2θ. Profiles (weights
height, flat, jumps, stairs): Schnell 1/0.1/0.1/0.1, Qualität 0.3/1/0.5/1, Ausgewogen 0.6/0.6/0.4/0.5 (estimated).

## Nesting
Voxels (1 mm), parts thickened by gap/2; cylinder mask r = D/2 − wall + gap/2, z ∈ [floor − gap/2, H − top + gap/2].
Largest volume first; each part tries Z angles every 30° (free mode also 6 face-down bases), lowest top, then
nearest the axis; XY search step 2 voxels. Random order swaps until the time limit (30 s). Then exact check:
triangle–triangle SAT intersections, vertex–triangle distance < gap, vertices outside/near the cylinder.

## Estimates (marked "geschätzt" in the app, editable)
Recoat 10 s/layer, scan 3000 mm/s, powder bulk density 0.45 g/cm³.

## Not built yet
Cut and Measure tools (shown disabled), on-object drag handles (drag in the view with M/R/S instead; exact numbers
in the field row), user-marked "Sichtfläche", 3MF <components>.

## Sperrzylinder (keep-out cylinder)
Requested by the person ("in der Original-Software ist im Bauraum ein Zylinder, in dem kein Bauteil sein darf").
Its size and position were **not found** in Central 2's code: the jar has no build-volume geometry; the machine
reports its own values at run time (HeatRingConfig: numberOfRings, outerRimRadius, ringOffset; build envelope:
buildEnvelopeDiameter, buildEnvelopeHeight; temperatures "Center Cylinder", "Center Platform", "Table Rim").
The real Lampe/printJob jobs have points from r = 0.17 mm to 66.4 mm, so no free centre shows there.
Rebuild: settings group "Sperrzylinder" (on by default): centre X/Y 0/0, Ø 20 mm, height 0–180 mm — all **estimated**,
editable. Nesting marks it forbidden (radius + gap/2); the exact check reports parts inside it (red) or closer
than the part gap; the 3D views and the 2D layer view draw it in red.
Side note: the real jobs reach r = 66.4 mm, beyond the 65 mm default bed radius used by the export check.
