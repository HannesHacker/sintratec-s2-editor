//! Print profiles ("material configurations") of Sintratec Central 2, read from its code
//! (see docs/central-menues.md). Choosing one sets material ID, layer height, build area,
//! shrink scaling, sensor spot and exposure values in the settings.

use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    S2,
    S3,
}

impl System {
    pub const ALL: [System; 2] = [System::S2, System::S3];
    pub fn label(self) -> &'static str {
        match self {
            System::S2 => "Sintratec S2 (10 W)",
            System::S3 => "Sintratec S3 (30 W)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    Mcu160NoRamps,
    Mcu160,
    Mcu220,
}

impl Module {
    pub const ALL: [Module; 3] = [Module::Mcu160NoRamps, Module::Mcu160, Module::Mcu220];
    pub fn label(self) -> &'static str {
        match self {
            Module::Mcu160NoRamps => "MCU-160 ohne Rampen",
            Module::Mcu160 => "MCU-160",
            Module::Mcu220 => "MCU-220",
        }
    }
    /// Diameter of the powder area in mm (hard limit; outside nothing is printed).
    pub fn powder_diameter(self) -> f64 {
        match self {
            Module::Mcu160NoRamps | Module::Mcu160 => 160.0,
            Module::Mcu220 => 220.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Pa12,
    Pa12Gf,
    Tpe,
    NoPowder,
}

impl Material {
    pub const ALL: [Material; 4] = [Material::Pa12, Material::Pa12Gf, Material::Tpe, Material::NoPowder];
    pub fn label(self) -> &'static str {
        match self {
            Material::Pa12 => "PA12",
            Material::Pa12Gf => "PA12-GF (glasgefüllt)",
            Material::Tpe => "TPE (flexibel)",
            Material::NoPowder => "Ohne Pulver (Testlauf)",
        }
    }
    /// (part density, powder bulk density) in g/cm³.
    pub fn densities(self) -> (f64, f64) {
        match self {
            Material::Pa12 => (0.98, 0.40),
            Material::Pa12Gf => (1.38, 0.67),
            Material::Tpe => (0.7896, 0.40),
            Material::NoPowder => (0.0, 0.0),
        }
    }
}

/// Exposure program: hatch inset from the contour (µm), hatch spacing (µm), hatch power (%),
/// hatch speed, contour offsets (µm, positive = inwards), contour power and speed.
#[derive(Clone, Copy, Debug)]
pub struct Exposure {
    pub key: &'static str,
    pub hatch_inset_um: f64,
    pub hatch_spacing_um: f64,
    pub hatch_power: i32,
    pub hatch_speed: i32,
    pub contours_um: &'static [f64],
    pub contour_power: i32,
    pub contour_speed: i32,
}

#[allow(clippy::too_many_arguments)] // one row of the profile table
const fn exp(key: &'static str, inset: f64, sp: f64, hp: i32, hs: i32, c: &'static [f64], cp: i32, cs: i32) -> Exposure {
    Exposure { key, hatch_inset_um: inset, hatch_spacing_um: sp, hatch_power: hp, hatch_speed: hs, contours_um: c, contour_power: cp, contour_speed: cs }
}

pub const P_STD: Exposure = exp("P-STD", 250.0, 130.0, 100, 3_000_000, &[190.0], 100, 3_000_000);
pub const P_220: Exposure = exp("P-220", 250.0, 130.0, 100, 3_000_000, &[190.0], 100, 3_000_000);
pub const P_MECH: Exposure = exp("P-MECH", 260.0, 100.0, 100, 2_700_000, &[200.0], 100, 2_200_000);
pub const P_UFD: Exposure = exp("P-UFD", 150.0, 100.0, 100, 7_000_000, &[145.0], 80, 4_800_000);
pub const P_S3: Exposure = exp("P-S3", 450.0, 175.0, 100, 10_000_000, &[190.0, 130.0], 40, 3_500_000);
pub const GF_160: Exposure = exp("GF-160", 250.0, 90.0, 100, 3_140_000, &[190.0], 35, 3_000_000);
pub const GF_220: Exposure = exp("GF-220", 250.0, 90.0, 100, 3_300_000, &[190.0], 35, 3_000_000);
pub const GF_S3: Exposure = exp("GF-S3", 420.0, 130.0, 90, 8_100_000, &[320.0, -130.0], 33, 3_000_000);
pub const GF_S3_220: Exposure = exp("GF-S3-220", 420.0, 130.0, 95, 8_100_000, &[320.0, -130.0], 38, 3_000_000);
pub const T_BAL: Exposure = exp("T-BAL", 300.0, 150.0, 100, 2_700_000, &[240.0], 100, 2_100_000);
pub const T_SOFT: Exposure = exp("T-SOFT", 250.0, 125.0, 100, 4_000_000, &[190.0], 100, 3_500_000);
pub const T_S3: Exposure = exp("T-S3", 300.0, 150.0, 80, 8_100_000, &[240.0, 0.0], 100, 6_300_000);

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub id: u32,
    pub system: System,
    pub module: Module,
    pub material: Material,
    pub mode: &'static str,
    pub layer_um: f64,
    /// Recommended build area: diameter × height in mm.
    pub area: (f64, f64),
    /// Shrink compensation X/Y and Z.
    pub scale: (f64, f64),
    pub exposure: Exposure,
    pub note: &'static str,
}

use Material::*;
use Module::*;
use System::*;

const PA: (f64, f64) = (1.046, 1.020);
const GF: (f64, f64) = (1.036, 1.017);
const TP: (f64, f64) = (1.021, 1.0037);

#[allow(clippy::too_many_arguments)] // one row of the profile table
const fn pr(id: u32, system: System, module: Module, material: Material, mode: &'static str, layer_um: f64, area: (f64, f64), scale: (f64, f64), exposure: Exposure, note: &'static str) -> Profile {
    Profile { id, system, module, material, mode, layer_um, area, scale, exposure, note }
}

pub const PROFILES: [Profile; 25] = [
    pr(190101, S2, Mcu160NoRamps, Pa12, "Balanced", 100.0, (130.0, 360.0), PA, P_STD, "Standard"),
    pr(211223, S2, Mcu160NoRamps, Pa12, "Mechanical", 100.0, (130.0, 360.0), PA, P_MECH, "Vorschau, evtl. geringere Maßhaltigkeit"),
    pr(210607, S2, Mcu160NoRamps, Pa12Gf, "Balanced", 100.0, (130.0, 360.0), GF, GF_160, ""),
    pr(220323, S2, Mcu160NoRamps, Tpe, "Balanced", 100.0, (140.0, 120.0), TP, T_BAL, ""),
    pr(210120, S2, Mcu160NoRamps, Tpe, "Soft", 100.0, (140.0, 120.0), TP, T_SOFT, ""),
    pr(211215, S2, Mcu160NoRamps, NoPowder, "Dry Run", 100.0, (190.0, 340.0), (1.0421, 1.019), P_STD, "nur Testlauf, Laser abstecken"),
    pr(210312, S2, Mcu160, Pa12, "Balanced", 100.0, (130.0, 360.0), PA, P_STD, ""),
    pr(220309, S2, Mcu160, Pa12, "Mechanical", 100.0, (130.0, 360.0), PA, P_MECH, "Vorschau, evtl. geringere Maßhaltigkeit"),
    pr(230125, S2, Mcu160, Pa12, "Ultra Fine Detail", 50.0, (130.0, 360.0), PA, P_UFD, "neu, 50 µm Schichten"),
    pr(220914, S2, Mcu160, Pa12Gf, "Balanced", 100.0, (130.0, 360.0), GF, GF_160, ""),
    pr(210123, S2, Mcu160, Tpe, "Balanced", 100.0, (140.0, 300.0), TP, T_BAL, ""),
    pr(210122, S2, Mcu160, Tpe, "Soft", 100.0, (140.0, 300.0), TP, T_SOFT, ""),
    pr(210722, S2, Mcu220, Pa12, "Balanced", 100.0, (180.0, 340.0), PA, P_220, ""),
    pr(230130, S2, Mcu220, Pa12, "Mechanical", 100.0, (180.0, 340.0), PA, P_MECH, ""),
    pr(230126, S2, Mcu220, Pa12Gf, "Balanced", 100.0, (180.0, 340.0), GF, GF_220, "in Central „Coming Soon“"),
    pr(230118, S2, Mcu220, Tpe, "Balanced", 100.0, (180.0, 300.0), TP, T_BAL, ""),
    pr(230119, S2, Mcu220, Tpe, "Soft", 100.0, (180.0, 300.0), TP, T_SOFT, ""),
    pr(210629, S3, Mcu160NoRamps, Pa12, "Balanced", 100.0, (130.0, 360.0), PA, P_S3, ""),
    pr(221110, S3, Mcu160NoRamps, Pa12Gf, "Balanced", 100.0, (130.0, 360.0), GF, GF_S3, ""),
    pr(221112, S3, Mcu160NoRamps, Tpe, "Balanced", 100.0, (140.0, 120.0), TP, T_S3, ""),
    pr(210701, S3, Mcu160, Pa12, "Balanced", 100.0, (130.0, 360.0), PA, P_S3, ""),
    pr(221111, S3, Mcu160, Pa12Gf, "Balanced", 100.0, (130.0, 360.0), GF, GF_S3, ""),
    pr(221113, S3, Mcu160, Tpe, "Balanced", 100.0, (140.0, 300.0), TP, T_S3, ""),
    pr(230203, S3, Mcu220, Pa12, "Balanced", 100.0, (200.0, 340.0), PA, P_S3, ""),
    pr(230127, S3, Mcu220, Pa12Gf, "Balanced", 100.0, (200.0, 340.0), GF, GF_S3_220, "in Central „Coming Soon“"),
];

/// The 26th Central configuration (221114, S3 MCU-220 TPE) kept separate so the table above
/// stays sorted by system and module.
pub const EXTRA: Profile = pr(221114, S3, Mcu220, Tpe, "Balanced", 100.0, (200.0, 300.0), TP, T_S3, "");

pub fn all() -> impl Iterator<Item = &'static Profile> {
    PROFILES.iter().chain(std::iter::once(&EXTRA))
}

pub fn by_id(id: u32) -> Option<&'static Profile> {
    all().find(|p| p.id == id)
}

/// Print program of a Central configuration: the phases around the actual part layers
/// (system heat-up, powder heat-up, hot bed, part layers, top insulation, cooldown).
/// Values as in Central's code (layer heights in µm, temperatures in m°C, times in s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Program {
    pub name: &'static str,
    /// System heat-up: powder surface target, layer height, layer interval, powder multiplier.
    pub sys: (f64, f64, f64, f64),
    /// Powder heat-up: start surface, end surface, increase per layer, interval, layer height, multiplier.
    pub heat: (f64, f64, f64, f64, f64, f64),
    /// Hot bed: layers, interval, layer height, multiplier.
    pub bed: (f64, f64, f64, f64),
    /// Part layers: recoat speed in %, layer height, multiplier.
    pub exec: (f64, f64, f64),
    /// Top insulation: layers, interval, layer height, multiplier.
    pub top: (f64, f64, f64, f64),
    /// Powder cooldown in seconds per mm of build height.
    pub cool_s_per_mm: f64,
}

const fn prog(name: &'static str, sys: (f64, f64, f64, f64), heat: (f64, f64, f64, f64, f64, f64), bed: (f64, f64, f64, f64), exec: (f64, f64, f64), top: (f64, f64, f64, f64), cool_s_per_mm: f64) -> Program {
    Program { name, sys, heat, bed, exec, top, cool_s_per_mm }
}

pub const PRG_PA160: Program = prog("PA12 MCU160_100um_v2", (170000.0, 150.0, 120.0, 1.0), (170000.0, 179000.0, 500.0, 1.0, 150.0, 1.0), (50.0, 20.0, 100.0, 1.0), (60.0, 100.0, 1.0), (20.0, 10.0, 150.0, 1.0), 110.0);
pub const PRG_PA160HS: Program = prog("PA12 MCU_HS_160_100um_v2", (170000.0, 150.0, 120.0, 1.0), (170000.0, 179000.0, 500.0, 1.0, 150.0, 1.0), (50.0, 20.0, 100.0, 1.0), (60.0, 100.0, 1.0), (20.0, 10.0, 150.0, 1.0), 110.0);
pub const PRG_PA160UFD: Program = prog("PA12 MCU_HS_160_50um_v1", (170000.0, 100.0, 120.0, 1.0), (170000.0, 179000.0, 500.0, 1.0, 100.0, 1.0), (50.0, 20.0, 50.0, 1.0), (60.0, 50.0, 1.0), (20.0, 10.0, 150.0, 1.0), 110.0);
pub const PRG_PA220: Program = prog("PA12 MCU220_100um_v1", (170000.0, 150.0, 120.0, 1.1), (170000.0, 178000.0, 500.0, 1.0, 150.0, 1.1), (80.0, 5.0, 100.0, 1.1), (60.0, 100.0, 1.0), (20.0, 10.0, 150.0, 1.0), 180.0);
pub const PRG_PA220B: Program = prog("PA12 MCU220_100um_v1 (GF)", (170000.0, 150.0, 120.0, 1.1), (170000.0, 182000.0, 500.0, 1.0, 150.0, 1.0), (80.0, 5.0, 100.0, 1.1), (60.0, 100.0, 1.1), (20.0, 10.0, 150.0, 1.1), 180.0);
pub const PRG_GF160: Program = prog("PA12 GF MCU160_100um_v1", (170000.0, 150.0, 120.0, 1.0), (170000.0, 182000.0, 500.0, 1.0, 150.0, 1.0), (20.0, 20.0, 100.0, 1.0), (60.0, 100.0, 1.0), (50.0, 20.0, 150.0, 1.0), 110.0);
pub const PRG_TPE160: Program = prog("TPE MCU_160_100um_v1", (80000.0, 150.0, 120.0, 1.0), (80000.0, 96000.0, 2000.0, 5.0, 100.0, 1.0), (50.0, 15.0, 100.0, 1.0), (60.0, 100.0, 1.0), (30.0, 10.0, 150.0, 1.0), 80.0);
pub const PRG_TPE160HS: Program = prog("TPE MCU_HS_160_100um_v1", (80000.0, 150.0, 120.0, 0.9), (81000.0, 96000.0, 50.0, 1.0, 25.0, 5.0), (50.0, 15.0, 100.0, 0.9), (60.0, 100.0, 0.9), (30.0, 10.0, 150.0, 0.9), 80.0);
pub const PRG_TPE220: Program = prog("TPE MCU_HS_220_100um_v1", (80000.0, 150.0, 120.0, 1.4), (81000.0, 98000.0, 50.0, 1.0, 25.0, 5.0), (50.0, 15.0, 100.0, 1.4), (60.0, 100.0, 1.03), (30.0, 10.0, 150.0, 1.0), 80.0);
pub const PRG_DRY: Program = prog("No Powder - Development Config", (40000.0, 150.0, 5.0, 1.0), (40000.0, 30000.0, 500.0, 1.0, 150.0, 1.0), (2.0, 5.0, 100.0, 1.0), (60.0, 100.0, 1.0), (2.0, 5.0, 150.0, 1.0), 20.0);

/// Correction of Central's heat-up time (system heat-up, powder heat-up, hot bed), measured on
/// test print v1 (14.12.2026, PA12, MCU-160, 51 layers): Central's formula gives 59.5 min, the
/// machine needed about 75 min.
pub const HEATUP_FACTOR: f64 = 75.0 / 59.47;
/// Correction of Central's time for part layers and top insulation, same test print: Central's
/// formula gives 17 + 66.7 = 83.7 min, the machine needed 183 − 75 = 108 min. With only one low
/// job it is unknown how the extra time splits between layers and top, so both get the same factor.
pub const PRINT_FACTOR: f64 = 108.0 / 83.67;

/// Shortest cooldown before the parts can be taken out, in minutes.
pub const MIN_COOLDOWN_MIN: f64 = 60.0;

/// Time and powder estimate the way Central computes it, with the times corrected to the real
/// machine (`HEATUP_FACTOR`, `PRINT_FACTOR`), in minutes and mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    pub heatup_min: f64,
    pub layers_min: f64,
    pub top_min: f64,
    pub cooldown_min: f64,
    /// Powder height incl. heat-up, hot bed and top layers (with the powder multipliers).
    pub powder_height_mm: f64,
}

impl Estimate {
    /// Printer busy: heat-up + part layers + top insulation (Central "System occupation").
    pub fn print_min(&self) -> f64 {
        self.heatup_min + self.layers_min + self.top_min
    }
}

impl Program {
    /// `layers`: part layers, `density`: parts volume / (build area × job height) as fraction,
    /// `area_mm2`: build area, `job_mm`: job height.
    pub fn estimate(&self, layers: usize, density: f64, area_mm2: f64, job_mm: f64) -> Estimate {
        let (sys_t, sys_h, sys_iv, sys_m) = self.sys;
        let (h0, h1, hinc, h_iv, h_h, h_m) = self.heat;
        let (bed_n, bed_iv, bed_h, bed_m) = self.bed;
        let (speed, ex_h, ex_m) = self.exec;
        let (top_n, top_iv, top_h, top_m) = self.top;
        let heat_layers = ((h1 - h0) / hinc).floor().max(0.0);
        let heatup_min = (45.0 * (sys_t / 1000.0) / 180.0 + heat_layers * h_iv / 60.0 + bed_n * bed_iv / 60.0) * HEATUP_FACTOR;
        let recoat = 1.0 / 6.0 / 60.0 * speed;
        let expose = (0.133_333_34 / 13_273.229 * area_mm2 * density / 0.2).max(1.0 / 6.0);
        let layers_min = layers as f64 * (expose + recoat) * PRINT_FACTOR;
        let top_min = ((1.0 / 6.0 + top_iv / 60.0) * top_n + 60.0) * PRINT_FACTOR;
        // Central's formula (s per mm of build height) gives only minutes for low jobs; in practice
        // the parts stay in the machine at least an hour (Central also plans a 50 min system cooldown).
        let cooldown_min = (layers as f64 * ex_h / 1000.0 * self.cool_s_per_mm / 60.0).max(MIN_COOLDOWN_MIN);
        let sys_layers = (5400.0 / sys_iv).floor();
        let powder_height_mm = job_mm * ex_m
            + sys_layers * sys_h / 1000.0 * sys_m
            + heat_layers * h_h / 1000.0 * h_m
            + bed_n * bed_h / 1000.0 * bed_m
            + top_n * top_h / 1000.0 * top_m;
        Estimate { heatup_min, layers_min, top_min, cooldown_min, powder_height_mm }
    }
}

/// Sensor spot (pyrometer measuring area), identical in all Central configurations.
pub const SENSOR_X: f64 = 62.5;
pub const SENSOR_Y: f64 = 0.0;
pub const SENSOR_D: f64 = 22.0;

impl Profile {
    /// The print program Central uses for this configuration.
    pub fn program(&self) -> &'static Program {
        match self.id {
            190101 | 210629 | 211223 => &PRG_PA160,
            210312 | 210701 | 220309 => &PRG_PA160HS,
            230125 => &PRG_PA160UFD,
            210722 | 230130 | 230203 => &PRG_PA220,
            230126 | 230127 => &PRG_PA220B,
            210607 | 221110 | 220914 | 221111 => &PRG_GF160,
            210120 | 220323 | 221112 => &PRG_TPE160,
            210122 | 210123 | 221113 => &PRG_TPE160HS,
            221114 | 230118 | 230119 => &PRG_TPE220,
            211215 => &PRG_DRY,
            _ => &PRG_PA160,
        }
    }

    /// Writes everything this profile defines into the settings.
    pub fn apply(&self, s: &mut Settings) {
        let e = &self.exposure;
        s.profile_id = self.id as f64;
        s.material_id = self.id as f64;
        s.process_name = format!("{} {}", self.mode, self.layer_um);
        s.layer_thickness = self.layer_um / 1000.0;
        s.build_diameter = self.area.0;
        s.build_height = self.area.1;
        s.powder_diameter = self.module.powder_diameter();
        s.scale_xy = self.scale.0;
        s.scale_z = self.scale.1;
        s.keepout_enabled = true;
        s.keepout_x = SENSOR_X;
        s.keepout_y = SENSOR_Y;
        s.keepout_diameter = SENSOR_D;
        s.keepout_z_from = 0.0;
        s.keepout_z_to = self.area.1;
        s.hatch_spacing = e.hatch_spacing_um / 1000.0;
        s.hatch_inset = e.hatch_inset_um / 1000.0;
        s.hatch_power = e.hatch_power as f64;
        s.speed_normal = e.hatch_speed as f64;
        s.contour_offset_1 = e.contours_um[0] / 1000.0;
        s.contour2 = e.contours_um.len() > 1;
        s.contour_offset_2 = e.contours_um.get(1).map(|v| v / 1000.0).unwrap_or(0.0);
        s.contour_power = e.contour_power as f64;
        s.contour_speed = e.contour_speed as f64;
        let (part, bulk) = self.material.densities();
        s.part_density = part;
        s.powder_density = bulk;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn central_time_and_powder_estimate() {
        // L test part: 51 layers, 2.2 % density, Ø130 area scaled 1.046, 8.1 mm high.
        let area = std::f64::consts::PI * (130.0 * 1.046 / 2.0f64).powi(2);
        let e = by_id(190101).unwrap().program().estimate(51, 0.022, area, 8.1);
        // Central: heat-up 42.5 + 18 × 1 s + 50 × 20 s = 59.47 min; per layer 10 s + 10 s; top 66.7 min,
        // together 2 h 23. Corrected to test print v1 (51 layers): heat-up 75 min, total 3 h 03.
        assert!((e.heatup_min - 75.0).abs() < 0.1, "{}", e.heatup_min);
        assert!((e.layers_min - 17.0 * PRINT_FACTOR).abs() < 0.1, "{}", e.layers_min);
        assert!((e.top_min - 66.67 * PRINT_FACTOR).abs() < 0.1, "{}", e.top_min);
        assert!((e.print_min() - 183.0).abs() < 0.5, "{}", e.print_min());
        // Central's formula gives 9.35 min here, but the cooldown is at least one hour.
        assert_eq!(e.cooldown_min, 60.0);
        let tall = by_id(190101).unwrap().program().estimate(1000, 0.1, area, 100.0);
        assert!((tall.cooldown_min - 110.0 * 100.0 / 60.0).abs() < 0.01);
        // 45 × 0.15 + 18 × 0.15 + 50 × 0.1 + 20 × 0.15 = 17.45 mm on top of the job.
        assert!((e.powder_height_mm - (8.1 + 17.45)).abs() < 1e-9);
        // Every profile has a program.
        for p in all() {
            assert!(!p.program().name.is_empty());
        }
    }

    #[test]
    fn all_26_profiles_unique_and_default_is_190101() {
        let ids: Vec<u32> = all().map(|p| p.id).collect();
        assert_eq!(ids.len(), 26);
        let mut u = ids.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), 26);
        let mut s = Settings::default();
        let before = s.clone();
        by_id(190101).unwrap().apply(&mut s);
        assert_eq!(s.material_id, 190101.0);
        assert_eq!(s.build_diameter, before.build_diameter);
        assert_eq!(s.keepout_x, before.keepout_x);
        assert_eq!(s.hatch_spacing, before.hatch_spacing);
    }
}
