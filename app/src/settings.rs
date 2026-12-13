//! Every print-job parameter, its default, and how the settings panel shows it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrientProfile {
    Fast,
    Quality,
    Balanced,
}

impl OrientProfile {
    pub const ALL: [OrientProfile; 3] = [OrientProfile::Fast, OrientProfile::Quality, OrientProfile::Balanced];
    pub fn label(self) -> &'static str {
        match self {
            OrientProfile::Fast => "Schnell (minimale Höhe)",
            OrientProfile::Quality => "Qualität (wenig Verzug, runde Bohrungen)",
            OrientProfile::Balanced => "Ausgewogen",
        }
    }
    /// Weights for height, flat areas, cross-section jumps, staircase/bores (estimated starting values).
    pub fn weights(self) -> [f64; 4] {
        match self {
            OrientProfile::Fast => [1.0, 0.1, 0.1, 0.1],
            OrientProfile::Quality => [0.3, 1.0, 0.5, 1.0],
            OrientProfile::Balanced => [0.6, 0.6, 0.4, 0.5],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NestRotation {
    ZOnly,
    Free,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub process_name: String,
    /// Central 2 print profile (material configuration) the values came from.
    pub profile_id: f64,
    // Bauraum
    pub build_diameter: f64,
    pub build_height: f64,
    /// Powder area of the build module: outside this nothing can be printed.
    pub powder_diameter: f64,
    /// Shrink compensation applied before slicing.
    pub scale_xy: f64,
    pub scale_z: f64,
    // Qualität
    pub layer_thickness: f64,
    pub material_id: f64,
    // Schraffur
    pub hatch_spacing: f64,
    pub hatch_angle_even: f64,
    pub hatch_angle_odd: f64,
    pub hatch_inset: f64,
    pub hatch_power: f64,
    /// Laser-off run-in before and overrun after every hatch line, at scan speed (Central: 3 mm).
    pub hatch_lead: f64,
    // Konturen
    pub contour_offset_1: f64,
    pub contour2: bool,
    pub contour_offset_2: f64,
    pub contour_power: f64,
    pub contour_speed: f64,
    // Abstände
    pub part_gap: f64,
    pub wall_gap: f64,
    pub floor_gap: f64,
    pub top_gap: f64,
    // Sensorfleck: the pyrometer's measuring spot, a cylinder where no part may be
    pub keepout_enabled: bool,
    pub keepout_x: f64,
    pub keepout_y: f64,
    pub keepout_diameter: f64,
    pub keepout_z_from: f64,
    pub keepout_z_to: f64,
    // Nesting
    pub nest_rotation: NestRotation,
    pub voxel_size: f64,
    pub nest_time_limit: f64,
    pub nest_angle_step: f64,
    pub nest_xy_step: f64,
    // Ausrichtung
    pub orient_profile: OrientProfile,
    pub w_height: f64,
    pub w_flat: f64,
    pub w_jumps: f64,
    pub w_stairs: f64,
    pub orient_candidates: f64,
    pub warp_tilt_deg: f64,
    // Export (Erweitert)
    pub scale_um_per_unit: f64,
    pub origin_x_um: f64,
    pub origin_y_um: f64,
    pub speed_normal: f64,
    pub speed_jump: f64,
    // Schätzung (Erweitert)
    pub recoat_s: f64,
    pub scan_speed_mm_s: f64,
    pub jump_speed_mm_s: f64,
    pub powder_density: f64,
    pub part_density: f64,
    /// Share of fresh powder in every fill (%): what a job really uses up.
    pub powder_refresh: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let w = OrientProfile::Balanced.weights();
        Settings {
            process_name: "Balanced 100".into(),
            profile_id: 190101.0,
            build_diameter: 130.0,
            build_height: 360.0,
            powder_diameter: 160.0,
            scale_xy: 1.046,
            scale_z: 1.020,
            layer_thickness: 0.1,
            material_id: 190101.0,
            hatch_spacing: 0.130,
            hatch_angle_even: 45.0,
            hatch_angle_odd: 135.0,
            hatch_inset: 0.25,
            hatch_power: 100.0,
            hatch_lead: 3.0,
            contour_offset_1: 0.19,
            contour2: false,
            contour_offset_2: 0.0,
            contour_power: 100.0,
            contour_speed: 3_000_000.0,
            part_gap: 4.0,
            wall_gap: 0.0,
            floor_gap: 3.0,
            top_gap: 3.0,
            // Sensor Spot Area from Central 2 (same in all configurations).
            keepout_enabled: true,
            keepout_x: crate::profiles::SENSOR_X,
            keepout_y: crate::profiles::SENSOR_Y,
            keepout_diameter: crate::profiles::SENSOR_D,
            keepout_z_from: 0.0,
            keepout_z_to: 360.0,
            nest_rotation: NestRotation::ZOnly,
            voxel_size: 1.0,
            nest_time_limit: 30.0,
            nest_angle_step: 30.0,
            nest_xy_step: 2.0,
            orient_profile: OrientProfile::Balanced,
            w_height: w[0],
            w_flat: w[1],
            w_jumps: w[2],
            w_stairs: w[3],
            orient_candidates: 500.0,
            warp_tilt_deg: 30.0,
            scale_um_per_unit: 1.0,
            origin_x_um: 0.0,
            origin_y_um: 0.0,
            speed_normal: crate::amprint::SPEED_NORMAL as f64,
            speed_jump: crate::amprint::SPEED_FAST as f64,
            recoat_s: 10.0,
            scan_speed_mm_s: 3000.0,
            jump_speed_mm_s: 10000.0,
            powder_density: 0.40,
            part_density: 0.98,
            powder_refresh: 30.0,
        }
    }
}

impl Settings {
    pub fn set_profile(&mut self, p: OrientProfile) {
        self.orient_profile = p;
        let w = p.weights();
        (self.w_height, self.w_flat, self.w_jumps, self.w_stairs) = (w[0], w[1], w[2], w[3]);
    }
    pub fn weights(&self) -> [f64; 4] {
        [self.w_height, self.w_flat, self.w_jumps, self.w_stairs]
    }
}

/// One number in the settings panel.
pub struct Field {
    pub group: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub advanced: bool,
    pub decimals: usize,
    pub range: (f64, f64),
    pub get: fn(&mut Settings) -> &mut f64,
    pub tip: &'static str,
}

macro_rules! field {
    ($g:expr, $l:expr, $u:expr, $adv:expr, $dec:expr, $lo:expr, $hi:expr, $f:ident, $tip:expr) => {
        Field { group: $g, label: $l, unit: $u, advanced: $adv, decimals: $dec, range: ($lo, $hi), get: |s| &mut s.$f, tip: $tip }
    };
}

pub fn fields() -> Vec<Field> {
    vec![
        field!("Bauraum", "Durchmesser", "mm", false, 1, 20.0, 500.0, build_diameter, "Empfohlener Bereich laut Druckprofil (Nesting bleibt darin)"),
        field!("Bauraum", "Höhe", "mm", false, 1, 10.0, 500.0, build_height, "Empfohlene Höhe laut Druckprofil"),
        field!("Bauraum", "Pulverfläche", "mm", true, 1, 20.0, 500.0, powder_diameter, "Harte Grenze des Baumoduls: außerhalb wird nichts gedruckt"),
        field!("Bauraum", "Schwund X/Y", "×", true, 4, 0.9, 1.1, scale_xy, "Teile werden vor dem Slicen so vergrößert (Central: PA12 1,046)"),
        field!("Bauraum", "Schwund Z", "×", true, 4, 0.9, 1.1, scale_z, "Central: PA12 1,020"),
        field!("Qualität", "Schichtdicke", "mm", false, 3, 0.02, 0.5, layer_thickness, ""),
        field!("Qualität", "Material-ID", "", true, 0, 0.0, 4.0e9, material_id, "190101 = PA12"),
        field!("Schraffur", "Linienabstand", "mm", false, 3, 0.01, 2.0, hatch_spacing, "Central PA12 Balanced: 0,130 mm"),
        field!("Schraffur", "Abstand Kontur", "mm", true, 3, 0.0, 2.0, hatch_inset, "Schraffur endet so weit innerhalb der Teilkontur (Central: 0,25 mm)"),
        field!("Schraffur", "Leistung", "%", true, 0, 0.0, 100.0, hatch_power, ""),
        field!("Schraffur", "Vor-/Nachlauf", "mm", true, 1, 0.0, 10.0, hatch_lead, "Spiegel läuft vor und nach jeder Linie so weit ohne Laser mit, damit er beim Belichten schon auf Tempo ist (Central: 3 mm)"),
        field!("Schraffur", "Geschwindigkeit", "", true, 0, 0.0, 1.0e9, speed_normal, "Feld speed (Central PA12: 3000000)"),
        field!("Schraffur", "Winkel gerade", "°", true, 1, 0.0, 180.0, hatch_angle_even, "Schicht 0, 2, 4 … (Originaldatei: 45°)"),
        field!("Schraffur", "Winkel ungerade", "°", true, 1, 0.0, 180.0, hatch_angle_odd, "Schicht 1, 3, 5 … (Originaldatei: 135°)"),
        field!("Konturen", "Versatz Kontur 1", "mm", true, 3, -2.0, 2.0, contour_offset_1, "Positiv = nach innen (Strahlausgleich, Central: 0,19 mm)"),
        field!("Konturen", "Versatz Kontur 2", "mm", true, 3, -2.0, 2.0, contour_offset_2, "Nur wenn 2. Kontur aktiv"),
        field!("Konturen", "Leistung", "%", true, 0, 0.0, 100.0, contour_power, ""),
        field!("Konturen", "Geschwindigkeit", "", true, 0, 0.0, 1.0e9, contour_speed, "Feld speed"),
        field!("Abstände", "Teil – Teil", "mm", false, 1, 0.0, 50.0, part_gap, "Central: 4 mm"),
        field!("Abstände", "Zur Zylinderwand", "mm", false, 1, 0.0, 50.0, wall_gap, "Gemessen vom Rand der empfohlenen Fläche (Central: 0 mm)"),
        field!("Abstände", "Zum Boden", "mm", false, 1, 0.0, 50.0, floor_gap, ""),
        field!("Abstände", "Zur Oberkante", "mm", false, 1, 0.0, 50.0, top_gap, ""),
        field!("Sensorfleck", "Mitte X", "mm", false, 1, -250.0, 250.0, keepout_x, "Messfleck des Pyrometers (Central: X 62,5 mm, 0/0 = Bettmitte)"),
        field!("Sensorfleck", "Mitte Y", "mm", false, 1, -250.0, 250.0, keepout_y, ""),
        field!("Sensorfleck", "Durchmesser", "mm", false, 1, 0.0, 500.0, keepout_diameter, "Central: 22 mm"),
        field!("Sensorfleck", "Von Höhe", "mm", true, 1, 0.0, 500.0, keepout_z_from, ""),
        field!("Sensorfleck", "Bis Höhe", "mm", true, 1, 0.0, 500.0, keepout_z_to, ""),
        field!("Nesting", "Zeitlimit", "s", false, 0, 1.0, 600.0, nest_time_limit, "Verbesserung durch Zufallsstarts"),
        field!("Nesting", "Voxelgröße", "mm", true, 2, 0.25, 5.0, voxel_size, "Feiner = genauer, aber langsamer"),
        field!("Nesting", "Drehschritt Z", "°", true, 0, 5.0, 180.0, nest_angle_step, ""),
        field!("Nesting", "Suchraster XY", "Voxel", true, 0, 1.0, 10.0, nest_xy_step, ""),
        field!("Ausrichtung", "Gewicht Bauhöhe", "", false, 2, 0.0, 5.0, w_height, ""),
        field!("Ausrichtung", "Gewicht große flache Flächen", "", false, 2, 0.0, 5.0, w_flat, "Verzug/Curling"),
        field!("Ausrichtung", "Gewicht Querschnittssprünge", "", false, 2, 0.0, 5.0, w_jumps, ""),
        field!("Ausrichtung", "Gewicht Treppeneffekt/Bohrungen", "", false, 2, 0.0, 5.0, w_stairs, ""),
        field!("Ausrichtung", "Kandidaten (Fibonacci)", "", true, 0, 20.0, 5000.0, orient_candidates, ""),
        field!("Ausrichtung", "Kippwinkel ohne Verzug", "°", true, 0, 5.0, 60.0, warp_tilt_deg, "Flächen ab diesem Winkel gelten als unkritisch"),
        field!("Export", "Skalierung", "µm/Einheit", true, 4, 0.001, 1000.0, scale_um_per_unit, "Kalibrierung nach Testdruck"),
        field!("Export", "Ursprung X", "µm", true, 0, -1.0e6, 1.0e6, origin_x_um, ""),
        field!("Export", "Ursprung Y", "µm", true, 0, -1.0e6, 1.0e6, origin_y_um, ""),
                field!("Export", "Geschwindigkeit Sprung", "", true, 0, 0.0, 1.0e9, speed_jump, "Feld speed, Originaldatei: 30000000"),
        field!("Schätzung", "Sprunggeschwindigkeit", "mm/s", true, 0, 1.0, 50000.0, jump_speed_mm_s, "geschätzt"),
        field!("Schätzung", "Pulver-Schüttdichte", "g/cm³", true, 2, 0.05, 2.0, powder_density, "Central PA12: 0,40"),
        field!("Schätzung", "Auffrischrate Pulver", "%", false, 0, 0.0, 100.0, powder_refresh, "Anteil Neupulver je Füllung (PA12 typisch 30–50 %); bestimmt den Pulververbrauch"),
        field!("Schätzung", "Teildichte", "g/cm³", true, 3, 0.1, 3.0, part_density, "Central PA12: 0,98"),
    ]
}

/// Small per-user state: theme, accent colour, recent projects.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub dark: bool,
    pub accent: [u8; 3],
    pub recent: Vec<String>,
    pub advanced: bool,
    pub auto_update: bool,
    pub printer_ip: String,
    pub mhs_ip: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { dark: true, accent: [0x10, 0xB9, 0x81], recent: Vec::new(), advanced: false, auto_update: true, printer_ip: String::new(), mhs_ip: String::new() }
    }
}

pub fn prefs_path() -> std::path::PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let base = if cfg!(windows) {
        home.join("AppData").join("Local")
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        home.join(".config")
    };
    base.join("s2-job-editor").join("prefs.json")
}

impl Prefs {
    pub fn load() -> Prefs {
        std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let p = prefs_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, t);
        }
    }
    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(10);
        self.save();
    }
}
