use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlleyId {
    PineLodge = 0,
    GlacierCavern = 1,
    SantasWorkshop = 2,
    CandyChicane = 3,
}

impl AlleyId {
    pub const ALL: [AlleyId; 4] = [
        AlleyId::PineLodge,
        AlleyId::GlacierCavern,
        AlleyId::SantasWorkshop,
        AlleyId::CandyChicane,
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
            AlleyId::GlacierCavern => "Glacier Curve",
            AlleyId::SantasWorkshop => "Workshop Sprint",
            AlleyId::CandyChicane => "Candy Chicane",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "Classic Maple • Straight",
            AlleyId::GlacierCavern => "Long Curved Ice • Turbo & Crystals",
            AlleyId::SantasWorkshop => "Short Oak • Bumpers & Moving Gift",
            AlleyId::CandyChicane => "Long S-Curve • Pinball Bumpers",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "elf_bowling_best_pine_lodge",
            AlleyId::GlacierCavern => "elf_bowling_best_glacier_cavern",
            AlleyId::SantasWorkshop => "elf_bowling_best_santas_workshop",
            AlleyId::CandyChicane => "elf_bowling_best_candy_chicane",
        }
    }

    pub fn layout(self) -> LaneLayout {
        match self {
            AlleyId::PineLodge => LaneLayout {
                head_pin_z: -12.2,
                deck_end_z: -14.05,
                curve_amp: 0.0,
                curve_cycles: 1.0,
            },
            AlleyId::GlacierCavern => LaneLayout {
                head_pin_z: -15.2,
                deck_end_z: -17.05,
                curve_amp: 0.82,
                curve_cycles: 1.0,
            },
            AlleyId::SantasWorkshop => LaneLayout {
                head_pin_z: -9.8,
                deck_end_z: -11.65,
                curve_amp: 0.0,
                curve_cycles: 1.0,
            },
            AlleyId::CandyChicane => LaneLayout {
                head_pin_z: -14.4,
                deck_end_z: -16.25,
                curve_amp: 0.72,
                curve_cycles: 2.0,
            },
        }
    }

    pub fn hazards(self) -> Vec<LaneHazard> {
        let layout = self.layout();
        match self {
            AlleyId::PineLodge => Vec::new(),
            AlleyId::GlacierCavern => {
                // Inside apex crystal bumper + outside bank bumper + glacial turbo strip!
                let z_boost = -5.4;
                let z_inner = -8.4;
                let z_outer = -11.2;
                vec![
                    LaneHazard {
                        kind: HazardKind::TurboBoost,
                        z: z_boost,
                        offset_x: 0.0,
                        radius: 0.34,
                        half_len_z: 0.78,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::CrystalBumper,
                        z: z_inner,
                        offset_x: -0.52,
                        radius: 0.21,
                        half_len_z: 0.21,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::CrystalBumper,
                        z: z_outer,
                        offset_x: 0.56,
                        radius: 0.21,
                        half_len_z: 0.21,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                ]
            }
            AlleyId::SantasWorkshop => {
                // Flanking peppermint bumpers + sliding gift-box blocker across mid-lane!
                let _ = layout;
                vec![
                    LaneHazard {
                        kind: HazardKind::PeppermintBumper,
                        z: -3.6,
                        offset_x: -0.54,
                        radius: 0.20,
                        half_len_z: 0.20,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::PeppermintBumper,
                        z: -3.6,
                        offset_x: 0.54,
                        radius: 0.20,
                        half_len_z: 0.20,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::MovingGift,
                        z: -6.2,
                        offset_x: 0.0,
                        radius: 0.24,
                        half_len_z: 0.18,
                        move_amp: 0.52,
                        move_speed: 1.55,
                        move_phase: 0.0,
                    },
                ]
            }
            AlleyId::CandyChicane => {
                // Bouncy peppermint pinball bumpers tucked on the S-curve apexes + mid-chicane boost!
                vec![
                    LaneHazard {
                        kind: HazardKind::PeppermintBumper,
                        z: -4.2,
                        offset_x: -0.46,
                        radius: 0.21,
                        half_len_z: 0.21,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::TurboBoost,
                        z: -7.1,
                        offset_x: 0.0,
                        radius: 0.32,
                        half_len_z: 0.72,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                    LaneHazard {
                        kind: HazardKind::PeppermintBumper,
                        z: -10.2,
                        offset_x: 0.46,
                        radius: 0.21,
                        half_len_z: 0.21,
                        move_amp: 0.0,
                        move_speed: 0.0,
                        move_phase: 0.0,
                    },
                ]
            }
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
                oil_end_z: -9.8,
                transition_len: 1.8,
                mu_oil: 0.020,
                mu_dry: 0.56,
                kickback_restitution: 0.68,
                roll_drag: 0.020,
            },
            AlleyId::SantasWorkshop => OilProfile {
                oil_end_z: -4.2,
                transition_len: 2.0,
                mu_oil: 0.072,
                mu_dry: 0.48,
                kickback_restitution: 0.54,
                roll_drag: 0.058,
            },
            AlleyId::CandyChicane => OilProfile {
                oil_end_z: -7.8,
                transition_len: 2.4,
                mu_oil: 0.040,
                mu_dry: 0.52,
                kickback_restitution: 0.64,
                roll_drag: 0.032,
            },
        }
    }

    pub fn visuals(self) -> AlleyVisuals {
        let layout = self.layout();
        let pin_z = layout.head_pin_z - 0.5;
        let mid_z = layout.head_pin_z * 0.45;
        let mid_cx = layout.center_x(mid_z);

        match self {
            AlleyId::PineLodge => AlleyVisuals {
                clear_color: [0.045, 0.085, 0.18],
                fog_color: [0.06, 0.11, 0.22],
                light_dir: Vec3::new(0.40, 0.88, 0.36).normalize(),
                key_color: [1.04, 0.96, 0.84],
                sky_color: [0.40, 0.58, 0.84],
                ground_color: [0.16, 0.22, 0.36],
                point_pos: [
                    Vec3::new(0.0, 2.15, pin_z),
                    Vec3::new(mid_cx - 1.85, 1.75, mid_z),
                    Vec3::new(mid_cx + 1.85, 1.75, mid_z),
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
                    Vec3::new(0.0, 2.25, pin_z),
                    Vec3::new(mid_cx - 1.90, 1.70, mid_z),
                    Vec3::new(mid_cx + 1.90, 1.70, mid_z),
                    Vec3::new(layout.center_x(layout.head_pin_z * 0.75), 1.65, layout.head_pin_z * 0.75),
                ],
                point_col: [
                    [0.45, 0.92, 1.15],
                    [0.52, 0.35, 0.98],
                    [0.28, 0.85, 1.05],
                    [0.62, 0.42, 0.96],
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
                    Vec3::new(0.0, 2.20, pin_z),
                    Vec3::new(-1.85, 1.75, mid_z),
                    Vec3::new(1.85, 1.75, mid_z),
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
                aurora_alpha: 0.0,
                snow_color: [1.0, 0.91, 0.68],
                trail_color: [1.0, 0.80, 0.36],
            },
            AlleyId::CandyChicane => AlleyVisuals {
                clear_color: [0.09, 0.05, 0.16],
                fog_color: [0.14, 0.08, 0.23],
                light_dir: Vec3::new(0.38, 0.88, 0.38).normalize(),
                key_color: [1.08, 0.92, 0.96],
                sky_color: [0.64, 0.42, 0.78],
                ground_color: [0.24, 0.18, 0.34],
                point_pos: [
                    Vec3::new(0.0, 2.20, pin_z),
                    Vec3::new(mid_cx - 1.9, 1.75, mid_z),
                    Vec3::new(mid_cx + 1.9, 1.75, mid_z),
                    Vec3::new(0.0, 1.60, 0.2),
                ],
                point_col: [
                    [1.05, 0.42, 0.68],
                    [0.32, 0.96, 0.76],
                    [1.00, 0.74, 0.28],
                    [0.45, 0.32, 0.65],
                ],
                lane_specular: 0.40,
                aurora_tint: [1.0, 0.42, 0.76],
                aurora_alpha: 0.36,
                snow_color: [1.0, 0.92, 0.98],
                trail_color: [1.0, 0.48, 0.78],
            },
        }
    }
}

/// Variable length and curved centerline geometry for an alley.
#[derive(Clone, Copy, Debug)]
pub struct LaneLayout {
    pub head_pin_z: f32,
    pub deck_end_z: f32,
    /// Lateral curve amplitude in meters (`0.0` = straight lane).
    pub curve_amp: f32,
    /// `1.0` = single sweeping C-curve, `2.0` = double S-curve chicane.
    pub curve_cycles: f32,
}

impl Default for LaneLayout {
    fn default() -> Self {
        AlleyId::PineLodge.layout()
    }
}

impl LaneLayout {
    /// Lateral lane center X at any world `z`.
    /// Approach (`z >= 0`) and pin deck (`z <= head_pin_z + 0.4`) stay aligned at `x = 0.0`.
    pub fn center_x(&self, z: f32) -> f32 {
        if self.curve_amp.abs() < 1e-4 {
            return 0.0;
        }
        let curve_start = 0.0_f32;
        let curve_end = self.head_pin_z + 0.4;
        if z >= curve_start || z <= curve_end {
            return 0.0;
        }
        let t = ((curve_start - z) / (curve_start - curve_end)).clamp(0.0, 1.0);
        let pi = std::f32::consts::PI;
        if self.curve_cycles <= 1.5 {
            // Smooth raised-cosine C-bend: zero slope at foul line and pin deck!
            let s = (t * pi).sin();
            self.curve_amp * s * s
        } else {
            // Smooth S-curve chicane bowing right then left, easing smoothly to 0 at both ends
            let envelope = (t * pi).sin();
            self.curve_amp * (t * 2.0 * pi).sin() * envelope
        }
    }

    /// Derivative `d(center_x)/dz` used for tangent orientation along curved gutters.
    pub fn slope_dx_dz(&self, z: f32) -> f32 {
        if self.curve_amp.abs() < 1e-4 {
            return 0.0;
        }
        let eps = 0.06;
        (self.center_x(z + eps) - self.center_x(z - eps)) / (2.0 * eps)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazardKind {
    PeppermintBumper,
    CrystalBumper,
    MovingGift,
    TurboBoost,
}

#[derive(Clone, Copy, Debug)]
pub struct LaneHazard {
    pub kind: HazardKind,
    pub z: f32,
    /// Lateral offset relative to `layout.center_x(z)`.
    pub offset_x: f32,
    pub radius: f32,
    pub half_len_z: f32,
    pub move_amp: f32,
    pub move_speed: f32,
    pub move_phase: f32,
}

impl LaneHazard {
    pub fn world_x(&self, layout: &LaneLayout, elapsed: f32) -> f32 {
        let base = layout.center_x(self.z) + self.offset_x;
        if self.move_amp.abs() > 1e-4 {
            base + (elapsed * self.move_speed + self.move_phase).sin() * self.move_amp
        } else {
            base
        }
    }

    pub fn world_vx(&self, elapsed: f32) -> f32 {
        if self.move_amp.abs() > 1e-4 {
            (elapsed * self.move_speed + self.move_phase).cos() * self.move_amp * self.move_speed
        } else {
            0.0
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
