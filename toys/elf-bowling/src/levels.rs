use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlleyId {
    PineLodge = 0,
    GlacierCavern = 1,
    SantasWorkshop = 2,
    CandyRamps = 3,
    AlpineMoguls = 4,
    SkiJump = 5,
}

impl AlleyId {
    pub const ALL: [AlleyId; 6] = [
        AlleyId::PineLodge,
        AlleyId::GlacierCavern,
        AlleyId::SantasWorkshop,
        AlleyId::CandyRamps,
        AlleyId::AlpineMoguls,
        AlleyId::SkiJump,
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
            AlleyId::AlpineMoguls => "Alpine Moguls",
            AlleyId::SkiJump => "North Pole Ski Jump",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "Classic Maple • Straight",
            AlleyId::GlacierCavern => "Long Single Curve • Big Spin Hook",
            AlleyId::SantasWorkshop => "Short Oak • Bumpers & Moving Gift",
            AlleyId::CandyRamps => "Mint Carnival • Launch Ramps & Jumps",
            AlleyId::AlpineMoguls => "Downhill Mountain Run • 3D Snow Moguls",
            AlleyId::SkiJump => "Grand Finale • Big Air Olympic Ski Jump",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            AlleyId::PineLodge => "elf_bowling_best_pine_lodge",
            AlleyId::GlacierCavern => "elf_bowling_best_glacier_cavern",
            AlleyId::SantasWorkshop => "elf_bowling_best_santas_workshop",
            AlleyId::CandyRamps => "elf_bowling_best_candy_ramps",
            AlleyId::AlpineMoguls => "elf_bowling_best_alpine_moguls",
            AlleyId::SkiJump => "elf_bowling_best_ski_jump",
        }
    }

    pub fn layout(self) -> LaneLayout {
        match self {
            AlleyId::PineLodge => LaneLayout {
                head_pin_z: -12.2,
                deck_end_z: -14.05,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            AlleyId::GlacierCavern => LaneLayout {
                head_pin_z: -14.8,
                deck_end_z: -16.65,
                // Single smooth leftward sweep to x = -1.15m: rewards big left-hook spin!
                curve: CurveShape::SingleSweep { end_x: -1.15 },
                elevation: ElevationProfile::Flat,
            },
            AlleyId::SantasWorkshop => LaneLayout {
                head_pin_z: -9.8,
                deck_end_z: -11.65,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            AlleyId::CandyRamps => LaneLayout {
                head_pin_z: -14.4,
                deck_end_z: -16.25,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            AlleyId::AlpineMoguls => LaneLayout {
                head_pin_z: -18.2,
                deck_end_z: -20.1,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::DownhillSlope {
                    slope_start_z: -0.6,
                    slope_end_z: -17.3,
                    deck_y: -2.35,
                },
            },
            AlleyId::SkiJump => LaneLayout {
                head_pin_z: -23.8,
                deck_end_z: -25.8,
                curve: CurveShape::Straight,
                // Steep downhill inrun -> curved upward takeoff lip -> 7.8m open-air pine chasm -> landing hill & elf deck!
                elevation: ElevationProfile::SkiJump {
                    inrun_start_z: -0.4,
                    bottom_z: -6.8,
                    bottom_y: -1.95,
                    lip_z: -9.4,
                    lip_y: -1.52,
                    landing_start_z: -17.2,
                    landing_top_y: -2.65,
                    deck_start_z: -22.2,
                    deck_y: -3.35,
                },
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

    pub fn moguls(self) -> Vec<MogulBump> {
        match self {
            AlleyId::AlpineMoguls => vec![
                // 7 sculpted low-poly snow moguls staggered in an alpine slalom rhythm!
                MogulBump {
                    z: -3.8,
                    offset_x: -0.42,
                    radius_x: 0.44,
                    radius_z: 1.05,
                    height: 0.17,
                },
                MogulBump {
                    z: -5.8,
                    offset_x: 0.44,
                    radius_x: 0.44,
                    radius_z: 1.05,
                    height: 0.18,
                },
                MogulBump {
                    z: -8.0,
                    offset_x: -0.05,
                    radius_x: 0.42,
                    radius_z: 0.98,
                    height: 0.19,
                },
                MogulBump {
                    z: -10.3,
                    offset_x: -0.48,
                    radius_x: 0.44,
                    radius_z: 1.02,
                    height: 0.18,
                },
                MogulBump {
                    z: -11.9,
                    offset_x: 0.45,
                    radius_x: 0.44,
                    radius_z: 1.02,
                    height: 0.19,
                },
                MogulBump {
                    z: -14.2,
                    offset_x: -0.26,
                    radius_x: 0.42,
                    radius_z: 0.96,
                    height: 0.17,
                },
                MogulBump {
                    z: -15.6,
                    offset_x: 0.38,
                    radius_x: 0.40,
                    radius_z: 0.92,
                    height: 0.16,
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
            // Alpine Moguls and North Pole Ski Jump let pure 3D terrain physics shine!
            AlleyId::AlpineMoguls | AlleyId::SkiJump => Vec::new(),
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
            AlleyId::AlpineMoguls => OilProfile {
                // Packed alpine snow: responsive carving grip through the moguls without killing downhill speed!
                oil_end_z: -7.5,
                transition_len: 3.5,
                mu_oil: 0.065,
                mu_dry: 0.40,
                kickback_restitution: 0.52,
                roll_drag: 0.032,
            },
            AlleyId::SkiJump => OilProfile {
                // Fast iced Olympic inrun track + grippy packed snow landing hill!
                oil_end_z: -16.8,
                transition_len: 1.8,
                mu_oil: 0.024,
                mu_dry: 0.36,
                kickback_restitution: 0.55,
                roll_drag: 0.015,
            },
        }
    }

    pub fn visuals(self) -> AlleyVisuals {
        let layout = self.layout();
        let pin_z = layout.head_pin_z - 0.5;
        let deck_x = layout.pin_deck_x();
        let deck_y = layout.deck_y();
        let mid_z = layout.head_pin_z * 0.45;
        let mid_cx = layout.center_x(mid_z);
        let mid_y = layout.base_y(mid_z).unwrap_or(deck_y * 0.5);

        match self {
            AlleyId::PineLodge => AlleyVisuals {
                clear_color: [0.045, 0.085, 0.18],
                fog_color: [0.06, 0.11, 0.22],
                light_dir: Vec3::new(0.40, 0.88, 0.36).normalize(),
                key_color: [1.04, 0.96, 0.84],
                sky_color: [0.40, 0.58, 0.84],
                ground_color: [0.16, 0.22, 0.36],
                point_pos: [
                    Vec3::new(deck_x, deck_y + 2.15, pin_z),
                    Vec3::new(mid_cx - 1.85, mid_y + 1.75, mid_z),
                    Vec3::new(mid_cx + 1.85, mid_y + 1.75, mid_z),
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
                    Vec3::new(deck_x, deck_y + 2.25, pin_z),
                    Vec3::new(mid_cx - 1.90, mid_y + 1.70, mid_z),
                    Vec3::new(mid_cx + 1.90, mid_y + 1.70, mid_z),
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
                    Vec3::new(deck_x, deck_y + 2.20, pin_z),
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
                    Vec3::new(deck_x, deck_y + 2.20, pin_z),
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
            AlleyId::AlpineMoguls => AlleyVisuals {
                // Crisp sunlit alpine dusk: crisp blue-violet sky + golden sunset key light sculpting every mogul bump!
                clear_color: [0.09, 0.16, 0.32],
                fog_color: [0.16, 0.24, 0.42],
                light_dir: Vec3::new(0.62, 0.72, 0.32).normalize(),
                key_color: [1.14, 0.97, 0.84],
                sky_color: [0.46, 0.68, 0.96],
                ground_color: [0.20, 0.28, 0.46],
                point_pos: [
                    Vec3::new(deck_x, deck_y + 2.35, pin_z),
                    Vec3::new(-2.1, mid_y + 1.85, -6.0),
                    Vec3::new(2.1, mid_y + 1.35, -12.5),
                    Vec3::new(0.0, 1.65, 0.0),
                ],
                point_col: [
                    [1.05, 0.78, 0.38],
                    [0.95, 0.42, 0.28],
                    [0.36, 0.78, 1.05],
                    [0.52, 0.56, 0.72],
                ],
                lane_specular: 0.26,
                aurora_tint: [0.98, 0.68, 0.42],
                aurora_alpha: 0.22,
                snow_color: [0.98, 0.99, 1.0],
                trail_color: [0.92, 0.97, 1.0],
            },
            AlleyId::SkiJump => AlleyVisuals {
                // Grand Finale Olympic Night Stadium: deep royal indigo sky, dazzling stadium floodlights & golden-emerald aurora!
                clear_color: [0.04, 0.06, 0.16],
                fog_color: [0.08, 0.11, 0.24],
                light_dir: Vec3::new(0.44, 0.84, 0.34).normalize(),
                key_color: [1.06, 0.98, 0.92],
                sky_color: [0.36, 0.54, 0.92],
                ground_color: [0.14, 0.20, 0.36],
                point_pos: [
                    Vec3::new(deck_x, deck_y + 2.85, pin_z),
                    Vec3::new(0.0, -0.25, -9.4),
                    Vec3::new(0.0, -0.80, -18.5),
                    Vec3::new(0.0, 1.80, -2.0),
                ],
                point_col: [
                    [1.15, 0.88, 0.40],
                    [1.10, 0.52, 0.24],
                    [0.42, 0.94, 1.15],
                    [0.62, 0.74, 1.05],
                ],
                lane_specular: 0.48,
                aurora_tint: [0.34, 0.98, 0.74],
                aurora_alpha: 0.42,
                snow_color: [0.96, 0.98, 1.0],
                trail_color: [1.0, 0.84, 0.36],
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurveShape {
    Straight,
    /// Single smooth monotonic sweep from `x = 0.0` at approach to `x = end_x` at the pin deck!
    SingleSweep {
        end_x: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ElevationProfile {
    Flat,
    /// Continuous smooth downhill alpine slope flattening out at `deck_y` for the elf pin deck.
    DownhillSlope {
        slope_start_z: f32,
        slope_end_z: f32,
        deck_y: f32,
    },
    /// Olympic Ski Jump: downhill inrun -> curved upward takeoff lip -> open-air chasm -> lower landing hill & elf deck!
    SkiJump {
        inrun_start_z: f32,
        bottom_z: f32,
        bottom_y: f32,
        lip_z: f32,
        lip_y: f32,
        landing_start_z: f32,
        landing_top_y: f32,
        deck_start_z: f32,
        deck_y: f32,
    },
}

/// Sculpted low-poly snow mogul dome sitting on top of the downhill lane surface.
#[derive(Clone, Copy, Debug)]
pub struct MogulBump {
    pub z: f32,
    pub offset_x: f32,
    pub radius_x: f32,
    pub radius_z: f32,
    pub height: f32,
}

impl MogulBump {
    /// Returns `(delta_y, dh_dx, dh_dz)` for this mogul bump at world `(x, z)`.
    pub fn sample(&self, layout: &LaneLayout, x: f32, z: f32) -> (f32, f32, f32) {
        let cx = layout.center_x(self.z) + self.offset_x;
        let dx = (x - cx) / self.radius_x;
        let dz = (z - self.z) / self.radius_z;
        let r2 = dx * dx + dz * dz;
        if r2 >= 1.0 {
            return (0.0, 0.0, 0.0);
        }
        let u = 1.0 - r2;
        let h = self.height * u * u;
        let coeff = -4.0 * self.height * u;
        (h, coeff * dx / self.radius_x, coeff * dz / self.radius_z)
    }
}

/// Variable length, centerline curve, and 3D elevation geometry for an alley.
#[derive(Clone, Copy, Debug)]
pub struct LaneLayout {
    pub head_pin_z: f32,
    pub deck_end_z: f32,
    pub curve: CurveShape,
    pub elevation: ElevationProfile,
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

    pub fn is_sloped(&self) -> bool {
        !matches!(self.elevation, ElevationProfile::Flat)
    }

    pub fn is_ski_jump(&self) -> bool {
        matches!(self.elevation, ElevationProfile::SkiJump { .. })
    }

    /// World X center of the pin deck (where the head elf and open archway are centered).
    pub fn pin_deck_x(&self) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => end_x,
        }
    }

    /// World Y height of the level pin deck where the 10 elves stand.
    pub fn deck_y(&self) -> f32 {
        match self.elevation {
            ElevationProfile::Flat => 0.0,
            ElevationProfile::DownhillSlope { deck_y, .. } => deck_y,
            ElevationProfile::SkiJump { deck_y, .. } => deck_y,
        }
    }

    /// World Y height of the outer snowy valley floor (in the ski-jump chasm or past the open back edge).
    pub fn yonder_floor_y(&self) -> f32 {
        match self.elevation {
            ElevationProfile::Flat => -0.14,
            ElevationProfile::DownhillSlope { deck_y, .. } => deck_y - 0.14,
            ElevationProfile::SkiJump { deck_y, .. } => deck_y - 0.80,
        }
    }

    /// Ski-jump takeoff lip Z coordinate, if this alley is a ski jump.
    pub fn ski_jump_lip_z(&self) -> Option<f32> {
        match self.elevation {
            ElevationProfile::SkiJump { lip_z, .. } => Some(lip_z),
            _ => None,
        }
    }

    /// Base lane elevation `y` at world `z`, or `None` when `z` lies over an open-air gap (ski jump chasm)!
    pub fn base_y(&self, z: f32) -> Option<f32> {
        match self.elevation {
            ElevationProfile::Flat => Some(0.0),
            ElevationProfile::DownhillSlope {
                slope_start_z,
                slope_end_z,
                deck_y,
            } => {
                if z >= slope_start_z {
                    Some(0.0)
                } else if z <= slope_end_z {
                    Some(deck_y)
                } else {
                    let t = ((slope_start_z - z) / (slope_start_z - slope_end_z)).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    Some(deck_y * s)
                }
            }
            ElevationProfile::SkiJump {
                inrun_start_z,
                bottom_z,
                bottom_y,
                lip_z,
                lip_y,
                landing_start_z,
                landing_top_y,
                deck_start_z,
                deck_y,
            } => {
                if z >= inrun_start_z {
                    Some(0.0)
                } else if z >= bottom_z {
                    let t = ((inrun_start_z - z) / (inrun_start_z - bottom_z)).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    Some(bottom_y * s)
                } else if z >= lip_z {
                    // Smooth upward quadratic ski-jump takeoff curve: zero slope at bottom_z, crisp upward launch at lip_z!
                    let u = ((bottom_z - z) / (bottom_z - lip_z)).clamp(0.0, 1.0);
                    Some(bottom_y + (lip_y - bottom_y) * u * u)
                } else if z > landing_start_z {
                    // Open-air chasm! No lane floor underneath!
                    None
                } else if z >= deck_start_z {
                    let t = ((landing_start_z - z) / (landing_start_z - deck_start_z)).clamp(0.0, 1.0);
                    let s = t * (2.0 - t); // Smooth deceleration ease-out into the flat pin deck
                    Some(landing_top_y + (deck_y - landing_top_y) * s)
                } else {
                    Some(deck_y)
                }
            }
        }
    }

    /// Analytical derivative `dy / dz` of `base_y(z)` (note: moving down-lane is `-Z`, so downhill means `dy/dz > 0`!).
    pub fn base_dy_dz(&self, z: f32) -> f32 {
        match self.elevation {
            ElevationProfile::Flat => 0.0,
            ElevationProfile::DownhillSlope {
                slope_start_z,
                slope_end_z,
                deck_y,
            } => {
                if z >= slope_start_z || z <= slope_end_z {
                    0.0
                } else {
                    let len = slope_start_z - slope_end_z;
                    let t = ((slope_start_z - z) / len).clamp(0.0, 1.0);
                    // d(s)/dt = 6t(1-t), dt/dz = -1/len
                    -deck_y * 6.0 * t * (1.0 - t) / len
                }
            }
            ElevationProfile::SkiJump {
                inrun_start_z,
                bottom_z,
                bottom_y,
                lip_z,
                lip_y,
                landing_start_z,
                landing_top_y,
                deck_start_z,
                deck_y,
            } => {
                if z >= inrun_start_z {
                    0.0
                } else if z >= bottom_z {
                    let len = inrun_start_z - bottom_z;
                    let t = ((inrun_start_z - z) / len).clamp(0.0, 1.0);
                    -bottom_y * 6.0 * t * (1.0 - t) / len
                } else if z >= lip_z {
                    let len = bottom_z - lip_z;
                    let u = ((bottom_z - z) / len).clamp(0.0, 1.0);
                    // y = bottom_y + (lip_y - bottom_y) * u^2, du/dz = -1/len
                    -(lip_y - bottom_y) * 2.0 * u / len
                } else if z > landing_start_z {
                    0.0
                } else if z >= deck_start_z {
                    let len = landing_start_z - deck_start_z;
                    let t = ((landing_start_z - z) / len).clamp(0.0, 1.0);
                    -(deck_y - landing_top_y) * (2.0 - 2.0 * t) / len
                } else {
                    0.0
                }
            }
        }
    }

    /// Combined lane surface `(y, dy_dx, dy_dz)` including any sculpted mogul domes at `(x, z)`.
    pub fn sample_surface(&self, x: f32, z: f32, moguls: &[MogulBump]) -> Option<(f32, f32, f32)> {
        let mut y = self.base_y(z)?;
        let mut dy_dx = 0.0_f32;
        let mut dy_dz = self.base_dy_dz(z);
        for m in moguls {
            let (mh, mx, mz) = m.sample(self, x, z);
            y += mh;
            dy_dx += mx;
            dy_dz += mz;
        }
        Some((y, dy_dx, dy_dz))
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
