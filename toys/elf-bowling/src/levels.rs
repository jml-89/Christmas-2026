use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlleyId {
    PineLodge = 0,
    GlacierCavern = 1,
    SantasWorkshop = 2,
}

impl AlleyId {
    pub const ALL: [AlleyId; 3] = [
        AlleyId::PineLodge,
        AlleyId::GlacierCavern,
        AlleyId::SantasWorkshop,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::from_index((self as usize) + 1)
    }

    pub fn name(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "Pine Lodge",
            AlleyId::GlacierCavern => "Glacier Ice",
            AlleyId::SantasWorkshop => "Workshop Deck",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "Balanced Maple House Shot",
            AlleyId::GlacierCavern => "Slick Ice • Sharp Late Snap",
            AlleyId::SantasWorkshop => "Grippy Oak • Early Hook",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "elf_bowling_best_pine_lodge",
            AlleyId::GlacierCavern => "elf_bowling_best_glacier_cavern",
            AlleyId::SantasWorkshop => "elf_bowling_best_santas_workshop",
        }
    }

    pub fn oil_profile(self) -> OilProfile {
        match self {
            AlleyId::PineLodge => OilProfile {
                oil_end_z: -6.5,
                transition_len: 2.2,
                mu_oil: 0.045,
                mu_dry: 0.42,
                kickback_restitution: 0.58,
                roll_drag: 0.045,
            },
            AlleyId::GlacierCavern => OilProfile {
                oil_end_z: -8.0,
                transition_len: 1.5,
                mu_oil: 0.020,
                mu_dry: 0.54,
                kickback_restitution: 0.68,
                roll_drag: 0.022,
            },
            AlleyId::SantasWorkshop => OilProfile {
                oil_end_z: -4.7,
                transition_len: 2.5,
                mu_oil: 0.072,
                mu_dry: 0.48,
                kickback_restitution: 0.52,
                roll_drag: 0.062,
            },
        }
    }

    pub fn visuals(self) -> AlleyVisuals {
        match self {
            AlleyId::PineLodge => AlleyVisuals {
                clear_color: [0.045, 0.085, 0.18],
                fog_color: [0.06, 0.11, 0.22],
                light_dir: Vec3::new(0.40, 0.88, 0.36).normalize(),
                key_color: [1.04, 0.96, 0.84],
                sky_color: [0.40, 0.58, 0.84],
                ground_color: [0.16, 0.22, 0.36],
                point_pos: [
                    Vec3::new(0.0, 2.15, -12.6),
                    Vec3::new(-1.85, 1.75, -5.5),
                    Vec3::new(1.85, 1.75, -5.5),
                    Vec3::new(0.0, 1.55, 0.2),
                ],
                point_col: [
                    [0.95, 0.72, 0.38],
                    [0.52, 0.38, 0.20],
                    [0.52, 0.38, 0.20],
                    [0.24, 0.34, 0.50],
                ],
                lane_specular: 0.30,
                aurora_tint: [0.24, 0.95, 0.68],
                aurora_alpha: 0.34,
                snow_color: [0.97, 0.98, 1.0],
                trail_color: [0.85, 0.96, 1.0],
            },
            AlleyId::GlacierCavern => AlleyVisuals {
                clear_color: [0.04, 0.07, 0.17],
                fog_color: [0.07, 0.13, 0.28],
                light_dir: Vec3::new(-0.32, 0.90, 0.38).normalize(),
                key_color: [0.86, 0.98, 1.12],
                sky_color: [0.36, 0.66, 0.96],
                ground_color: [0.15, 0.25, 0.44],
                point_pos: [
                    Vec3::new(0.0, 2.25, -12.5),
                    Vec3::new(-1.90, 1.70, -5.5),
                    Vec3::new(1.90, 1.70, -5.5),
                    Vec3::new(0.0, 1.65, -9.2),
                ],
                point_col: [
                    [0.45, 0.92, 1.15],
                    [0.46, 0.35, 0.95],
                    [0.28, 0.85, 1.05],
                    [0.55, 0.42, 0.92],
                ],
                lane_specular: 0.58,
                aurora_tint: [0.64, 0.42, 1.0],
                aurora_alpha: 0.40,
                snow_color: [0.78, 0.96, 1.0],
                trail_color: [0.45, 0.94, 1.0],
            },
            AlleyId::SantasWorkshop => AlleyVisuals {
                clear_color: [0.12, 0.06, 0.09],
                fog_color: [0.16, 0.08, 0.11],
                light_dir: Vec3::new(0.36, 0.88, 0.42).normalize(),
                key_color: [1.14, 0.92, 0.72],
                sky_color: [0.62, 0.42, 0.44],
                ground_color: [0.28, 0.16, 0.16],
                point_pos: [
                    Vec3::new(0.0, 2.20, -12.6),
                    Vec3::new(-1.85, 1.75, -5.2),
                    Vec3::new(1.85, 1.75, -5.2),
                    Vec3::new(0.0, 1.60, 0.2),
                ],
                point_col: [
                    [1.15, 0.72, 0.30],
                    [0.82, 0.44, 0.18],
                    [0.82, 0.44, 0.18],
                    [0.55, 0.36, 0.20],
                ],
                lane_specular: 0.34,
                aurora_tint: [1.0, 0.74, 0.28],
                aurora_alpha: 0.22,
                snow_color: [1.0, 0.91, 0.68],
                trail_color: [1.0, 0.80, 0.36],
            },
        }
    }
}

/// Physical lane friction and bounce characteristics per alley.
#[derive(Clone, Copy, Debug)]
pub struct OilProfile {
    pub oil_end_z: f32,
    pub transition_len: f32,
    pub mu_oil: f32,
    pub mu_dry: f32,
    pub kickback_restitution: f32,
    pub roll_drag: f32,
}

impl Default for OilProfile {
    fn default() -> Self {
        AlleyId::PineLodge.oil_profile()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AlleyVisuals {
    pub clear_color: [f32; 3],
    pub fog_color: [f32; 3],
    pub light_dir: Vec3,
    pub key_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub point_pos: [Vec3; 4],
    pub point_col: [[f32; 3]; 4],
    pub lane_specular: f32,
    pub aurora_tint: [f32; 3],
    pub aurora_alpha: f32,
    pub snow_color: [f32; 3],
    pub trail_color: [f32; 3],
}
