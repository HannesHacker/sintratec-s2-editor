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
    // Bauraum
    pub build_diameter: f64,
    pub build_height: f64,
    // Qualität
    pub layer_thickness: f64,
    pub material_id: f64,
    // Schraffur
    pub hatch_spacing: f64,
    pub hatch_angle_even: f64,
    pub hatch_angle_odd: f64,
    // Abstände
    pub part_gap: f64,
    pub wall_gap: f64,
    pub floor_gap: f64,
    pub top_gap: f64,
    // Sperrzylinder: a cylinder inside the build volume where no part may be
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
}

impl Default for Settings {
    fn default() -> Self {
        let w = OrientProfile::Balanced.weights();
        Settings {
            process_name: "0,10 mm Standard".into(),
            build_diameter: 130.0,
            build_height: 180.0,
            layer_thickness: 0.1,
            material_id: 190101.0,
            hatch_spacing: 0.128,
            hatch_angle_even: 45.0,
            hatch_angle_odd: 135.0,
            part_gap: 3.0,
            wall_gap: 5.0,
            floor_gap: 3.0,
            top_gap: 3.0,
            // ponytail: estimated position/size (not found in Central 2's code); check against the printer.
            keepout_enabled: true,
            // the person: "graue massive Säule am Rand" → at the wall; side and size still estimated
            keepout_x: 130.0 / 2.0 - 10.0,
            keepout_y: 0.0,
            keepout_diameter: 20.0,
            keepout_z_from: 0.0,
            keepout_z_to: 180.0,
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
            powder_density: 0.45,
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
    /// Process presets offered in the profile dropdown.
    pub fn process_presets() -> Vec<(&'static str, f64)> {
        vec![("0,10 mm Standard", 0.1), ("0,12 mm Schnell", 0.12), ("0,08 mm Fein", 0.08)]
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
        field!("Bauraum", "Durchmesser", "mm", false, 1, 20.0, 500.0, build_diameter, "Zylindrischer Bauraum"),
        field!("Bauraum", "Höhe", "mm", false, 1, 10.0, 500.0, build_height, ""),
        field!("Qualität", "Schichtdicke", "mm", false, 3, 0.02, 0.5, layer_thickness, ""),
        field!("Qualität", "Material-ID", "", true, 0, 0.0, 4.0e9, material_id, "190101 = PA12"),
        field!("Schraffur", "Linienabstand", "mm", false, 3, 0.01, 2.0, hatch_spacing, "Aus der Originaldatei abgeleitet: 0,128 mm"),
        field!("Schraffur", "Winkel gerade Schichten", "°", true, 1, 0.0, 180.0, hatch_angle_even, "Schicht 0, 2, 4 … (Originaldatei: 45°)"),
        field!("Schraffur", "Winkel ungerade Schichten", "°", true, 1, 0.0, 180.0, hatch_angle_odd, "Schicht 1, 3, 5 … (Originaldatei: 135°)"),
        field!("Abstände", "Teil – Teil", "mm", false, 1, 0.0, 50.0, part_gap, ""),
        field!("Abstände", "Zur Zylinderwand", "mm", false, 1, 0.0, 50.0, wall_gap, ""),
        field!("Abstände", "Zum Boden", "mm", false, 1, 0.0, 50.0, floor_gap, ""),
        field!("Abstände", "Zur Oberkante", "mm", false, 1, 0.0, 50.0, top_gap, ""),
        field!("Sperrzylinder", "Mitte X", "mm", false, 1, -250.0, 250.0, keepout_x, "Lage im Bauraum (0/0 = Bettmitte) – bitte am Drucker prüfen"),
        field!("Sperrzylinder", "Mitte Y", "mm", false, 1, -250.0, 250.0, keepout_y, ""),
        field!("Sperrzylinder", "Durchmesser", "mm", false, 1, 0.0, 500.0, keepout_diameter, "geschätzt – bitte am Drucker prüfen"),
        field!("Sperrzylinder", "Von Höhe", "mm", true, 1, 0.0, 500.0, keepout_z_from, ""),
        field!("Sperrzylinder", "Bis Höhe", "mm", true, 1, 0.0, 500.0, keepout_z_to, ""),
        field!("Nesting", "Zeitlimit", "s", false, 0, 1.0, 600.0, nest_time_limit, "Verbesserung durch Zufallsstarts"),
        field!("Nesting", "Voxelgröße", "mm", true, 2, 0.25, 5.0, voxel_size, "Feiner = genauer, aber langsamer"),
        field!("Nesting", "Drehwinkel-Schritt um Z", "°", true, 0, 5.0, 180.0, nest_angle_step, ""),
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
        field!("Export", "Geschwindigkeit normal", "", true, 0, 0.0, 1.0e9, speed_normal, "Feld speed, Originaldatei: 3000000"),
        field!("Export", "Geschwindigkeit Sprung", "", true, 0, 0.0, 1.0e9, speed_jump, "Feld speed, Originaldatei: 30000000"),
        field!("Schätzung", "Beschichten pro Schicht", "s", true, 1, 0.0, 120.0, recoat_s, "geschätzt"),
        field!("Schätzung", "Scangeschwindigkeit", "mm/s", true, 0, 1.0, 20000.0, scan_speed_mm_s, "geschätzt"),
        field!("Schätzung", "Sprunggeschwindigkeit", "mm/s", true, 0, 1.0, 50000.0, jump_speed_mm_s, "geschätzt"),
        field!("Schätzung", "Pulver-Schüttdichte", "g/cm³", true, 2, 0.05, 2.0, powder_density, "geschätzt"),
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
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { dark: true, accent: [0x10, 0xB9, 0x81], recent: Vec::new(), advanced: false }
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
