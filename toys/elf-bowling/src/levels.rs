use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlleyId {
    PineLodge = 0,
    GlacierCavern = 1,
    SantasWorkshop = 2,
    CandyRamps = 3,
}

impl AlleyId {
    pub const ALL: [AlleyId; 4] = [
        AlleyId::PineLodge,
        AlleyId::GlacierCavern,
        AlleyId::SantasWorkshop,
        AlleyId::CandyRamps,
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
            AlleyId::CandyRamps => "Candy Ramps",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "Classic Maple • Straight",
            AlleyId::GlacierCavern => "Long Single Curve • Big Spin Hook",
            AlleyId::SantasWorkshop => "Short Oak • Bumpers & Moving Gift",
            AlleyId::CandyRamps => "Mint Carnival • Launch Ramps & Jumps",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "elf_bowling_best_pine_lodge",
            AlleyId::GlacierCavern => "elf_bowling_best_glacier_cavern",
            AlleyId::SantasWorkshop => "elf_bowling_best_santas_workshop",
            AlleyId::CandyRamps => "elf_bowling_best_candy_ramps",
        }
    }

    pub fn layout(self) -> LaneLayout {
        match self {
            AlleyId::PineLodge => LaneLayout {
                head_pin_z: -12.2,
                deck_end_z: -14.05,
                curve: CurveShape::Straight,
            },
            AlleyId::GlacierCavern => LaneLayout {
                head_pin_z: -14.8,
                deck_end_z: -16.65,
                // Single smooth leftward sweep to x = -1.15m: rewards big left-hook spin!
                curve: CurveShape::SingleSweep { end_x: -1.15 },
            },
            AlleyId::SantasWorkshop => LaneLayout {
                head_pin_z: -9.8,
                deck_end_z: -11.65,
                curve: CurveShape::Straight,
            },
            AlleyId::CandyRamps => LaneLayout {
                head_pin_z: -14.4,
                deck_end_z: -16.25,
                curve: CurveShape::Straight,
            },
        }
    }

    pub fn ramps(self) -> Vec<LaneRamp> {
        match self {
            AlleyId::CandyRamps => vec![
                // Big center launch ramp: clears the peppermint blocker behind it and arcs into the dry zone!
                LaneRamp {
                    z_start: -4.2,
                    z_end: -5.8,
                    offset_x: 0.0,
                    half_width: 0.50,
                    height: 0.30,
                },
                // Twin side mini-kickers for outside bypass / hook-jump lines!
                LaneRamp {
                    z_start: -9.6,
                    z_end: -10.8,
                    offset_x: -0.52,
                    half_width: 0.32,
                    height: 0.22,
                },
                LaneRamp {
                    z_start: -9.6,
                    z_end: -10.8,
                    offset_x: 0.52,
                    half_width: 0.32,
                    height: 0.22,
                },
            ],
            _ => Vec::new(),
        }
    }

    pub fn hazards(self) -> Vec<LaneHazard> {
        match self {
            AlleyId::PineLodge => Vec::new(),
            AlleyId::GlacierCavern => {
                // Inside-apex crystal bumper guards the straight shortcut, rewarding a sweeping left-hook spin around the bend!
                vec![LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -8.6,
                    offset_x: -0.62,
                    radius: 0.20,
                    half_len_z: 0.20,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                }]
            }
            AlleyId::SantasWorkshop => vec![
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
            ],
            AlleyId::CandyRamps => vec![
                // Turbo strip leading straight into the center launch ramp for huge air!
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -2.9,
                    offset_x: 0.0,
                    radius: 0.34,
                    half_len_z: 0.68,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                // Peppermint bumper tucked behind the center ramp: jump right over it, or bounce off if rolling low!
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -7.1,
                    offset_x: 0.0,
                    radius: 0.23,
                    half_len_z: 0.23,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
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
                // Slick front glide into high-grip frosted backend so big left-hook spin carves around the bend!
                oil_end_z: -5.2,
                transition_len: 2.2,
                mu_oil: 0.034,
                mu_dry: 0.72,
                kickback_restitution: 0.66,
                roll_drag: 0.022,
            },
            AlleyId::SantasWorkshop => OilProfile {
                oil_end_z: -4.2,
                transition_len: 2.0,
                mu_oil: 0.072,
                mu_dry: 0.48,
                kickback_restitution: 0.54,
                roll_drag: 0.058,
            },
            AlleyId::CandyRamps => OilProfile {
                oil_end_z: -8.6,
                transition_len: 2.4,
                mu_oil: 0.038,
                mu_dry: 0.44,
                kickback_restitution: 0.62,
                roll_drag: 0.030,
            },
        }
    }

    pub fn visuals(self) -> AlleyVisuals {
        let layout = self.layout();
        let pin_z = layout.head_pin_z - 0.5;
        let deck_x = layout.pin_deck_x();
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
                    Vec3::new(deck_x, 2.15, pin_z),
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
                    Vec3::new(deck_x, 2.25, pin_z),
                    Vec3::new(mid_cx - 1.90, 1.70, mid_z),
                    Vec3::new(mid_cx + 1.90, 1.70, mid_z),
                    Vec3::new(
                        layout.center_x(layout.head_pin_z * 0.75),
                        1.65,
                        layout.head_pin_z * 0.75,
                    ),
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
                    Vec3::new(deck_x, 2.20, pin_z),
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
            AlleyId::CandyRamps => AlleyVisuals {
                clear_color: [0.09, 0.05, 0.16],
                fog_color: [0.14, 0.08, 0.23],
                light_dir: Vec3::new(0.38, 0.88, 0.38).normalize(),
                key_color: [1.08, 0.92, 0.96],
                sky_color: [0.64, 0.42, 0.78],
                ground_color: [0.24, 0.18, 0.34],
                point_pos: [
                    Vec3::new(deck_x, 2.20, pin_z),
                    Vec3::new(-1.9, 1.75, mid_z),
                    Vec3::new(1.9, 1.75, mid_z),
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurveShape {
    Straight,
    /// Single smooth monotonic sweep from `x = 0.0` at approach to `x = end_x` at the pin deck!
    SingleSweep { end_x: f32 },
}

/// Variable length and centerline geometry for an alley.
#[derive(Clone, Copy, Debug)]
pub struct LaneLayout {
    pub head_pin_z: f32,
    pub deck_end_z: f32,
    pub curve: CurveShape,
}

impl Default for LaneLayout {
    fn default() -> Self {
        AlleyId::PineLodge.layout()
    }
}

impl LaneLayout {
    pub fn is_curved(&self) -> bool {
        !matches!(self.curve, CurveShape::Straight)
    }

    /// World X center of the pin deck (where the head elf and open archway are centered).
    pub fn pin_deck_x(&self) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => end_x,
        }
    }

    /// Lateral lane center X at any world `z`.
    pub fn center_x(&self, z: f32) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => {
                let curve_start = -1.2_f32;
                let curve_end = self.head_pin_z + 0.6;
                if z >= curve_start {
                    0.0
                } else if z <= curve_end {
                    end_x
                } else {
                    // Smoothstep ease-in-out: zero slope at approach, graceful single sweep into offset deck!
                    let t = ((curve_start - z) / (curve_start - curve_end)).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    end_x * s
                }
            }
        }
    }

    pub fn slope_dx_dz(&self, z: f32) -> f32 {
        if !self.is_curved() {
            return 0.0;
        }
        let eps = 0.06;
        (self.center_x(z + eps) - self.center_x(z - eps)) / (2.0 * eps)
    }
}

/// Wedge-shaped 3D launch ramp sitting on the lane surface, climbing from `z_start` up to `z_end` (`z_end < z_start`).
#[derive(Clone, Copy, Debug)]
pub struct LaneRamp {
    pub z_start: f32,
    pub z_end: f32,
    pub offset_x: f32,
    pub half_width: f32,
    pub height: f32,
}

impl LaneRamp {
    pub fn length(&self) -> f32 {
        (self.z_start - self.z_end).abs().max(0.1)
    }

    pub fn slope(&self) -> f32 {
        self.height / self.length()
    }

    pub fn world_x(&self, layout: &LaneLayout) -> f32 {
        let z_mid = (self.z_start + self.z_end) * 0.5;
        layout.center_x(z_mid) + self.offset_x
    }

    /// If `(x, z)` lies within this ramp's horizontal footprint, returns `(surface_y, climb_slope)`.
    pub fn sample(&self, layout: &LaneLayout, x: f32, z: f32) -> Option<(f32, f32)> {
        if z > self.z_start || z < self.z_end {
            return None;
        }
        let cx = self.world_x(layout);
        if (x - cx).abs() > self.half_width {
            return None;
        }
        let t = ((self.z_start - z) / self.length()).clamp(0.0, 1.0);
        Some((t * self.height, self.slope()))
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
