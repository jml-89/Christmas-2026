#[cfg(target_arch = "wasm32")]
use glam::Vec3;

use crate::balls::BallKind;
use crate::sim::ElfKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StageId {
    WorkshopKickoff = 0,
    GingerbreadPinball = 1,
    FrostyTwinSplit = 2,
    CandyLaunchCarnival = 3,
    AvalancheAlpine = 4,
    KingpinCitadel = 5,
}

impl StageId {
    pub const ALL: [StageId; 6] = [
        StageId::WorkshopKickoff,
        StageId::GingerbreadPinball,
        StageId::FrostyTwinSplit,
        StageId::CandyLaunchCarnival,
        StageId::AvalancheAlpine,
        StageId::KingpinCitadel,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn round_number(self) -> usize {
        (self as usize) + 1
    }

    pub fn name(self) -> &'static str {
        match self {
            StageId::WorkshopKickoff => "Workshop Kickoff",
            StageId::GingerbreadPinball => "Gingerbread Pinball",
            StageId::FrostyTwinSplit => "Frosty Twin-Split",
            StageId::CandyLaunchCarnival => "Candy Launch Carnival",
            StageId::AvalancheAlpine => "Avalanche Alpine",
            StageId::KingpinCitadel => "Kingpin's Citadel",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            StageId::WorkshopKickoff => "10 Elves • Cracker Chain Intro",
            StageId::GingerbreadPinball => "12 Elves • Bouncy Bank-Shot Rails & Dodgers",
            StageId::FrostyTwinSplit => "13 Elves • Split Islands & Heavy Bakers",
            StageId::CandyLaunchCarnival => "14 Elves • Jump Ramp Over Moving Gift",
            StageId::AvalancheAlpine => "16 Elves • Downhill Snow Moguls & Phalanx",
            StageId::KingpinCitadel => "16 Elves • Giant Crowned Kingpin Boss!",
        }
    }

    pub fn recommended_ball(self) -> BallKind {
        match self {
            StageId::WorkshopKickoff => BallKind::CrackerBomb,
            StageId::GingerbreadPinball => BallKind::StarPinball,
            StageId::FrostyTwinSplit => BallKind::TripleSplit,
            StageId::CandyLaunchCarnival => BallKind::TripleSplit,
            StageId::AvalancheAlpine => BallKind::Avalanche,
            StageId::KingpinCitadel => BallKind::Avalanche,
        }
    }

    pub fn has_pinball_rails(self) -> bool {
        matches!(
            self,
            StageId::GingerbreadPinball
                | StageId::CandyLaunchCarnival
                | StageId::KingpinCitadel
        )
    }

    /// Snowball growth rate multiplier (extra fast on the Alpine snow run!).
    pub fn snow_growth_mult(self) -> f32 {
        match self {
            StageId::AvalancheAlpine => 1.65,
            StageId::FrostyTwinSplit | StageId::KingpinCitadel => 1.25,
            _ => 1.0,
        }
    }

    pub fn layout(self) -> LaneLayout {
        match self {
            StageId::WorkshopKickoff => LaneLayout {
                head_pin_z: -11.8,
                deck_end_z: -14.1,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            StageId::GingerbreadPinball => LaneLayout {
                head_pin_z: -12.8,
                deck_end_z: -15.3,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            StageId::FrostyTwinSplit => LaneLayout {
                head_pin_z: -13.6,
                deck_end_z: -16.1,
                curve: CurveShape::SingleSweep { end_x: -0.78 },
                elevation: ElevationProfile::Flat,
            },
            StageId::CandyLaunchCarnival => LaneLayout {
                head_pin_z: -14.2,
                deck_end_z: -16.8,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
            StageId::AvalancheAlpine => LaneLayout {
                head_pin_z: -16.6,
                deck_end_z: -19.2,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::DownhillSlope {
                    slope_start_z: -0.8,
                    slope_end_z: -15.6,
                    deck_y: -2.05,
                },
            },
            StageId::KingpinCitadel => LaneLayout {
                head_pin_z: -15.0,
                deck_end_z: -17.9,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
            },
        }
    }

    pub fn oil_profile(self) -> OilProfile {
        match self {
            StageId::WorkshopKickoff => OilProfile {
                oil_end_z: -6.2,
                oil_mu: 0.042,
                dry_mu: 0.25,
                hook_strength: 1.05,
            },
            StageId::GingerbreadPinball => OilProfile {
                oil_end_z: -5.8,
                oil_mu: 0.036,
                dry_mu: 0.27,
                hook_strength: 1.15,
            },
            StageId::FrostyTwinSplit => OilProfile {
                oil_end_z: -8.6,
                oil_mu: 0.022,
                dry_mu: 0.30,
                hook_strength: 1.55,
            },
            StageId::CandyLaunchCarnival => OilProfile {
                oil_end_z: -7.2,
                oil_mu: 0.034,
                dry_mu: 0.27,
                hook_strength: 1.15,
            },
            StageId::AvalancheAlpine => OilProfile {
                oil_end_z: -9.8,
                oil_mu: 0.026,
                dry_mu: 0.24,
                hook_strength: 1.10,
            },
            StageId::KingpinCitadel => OilProfile {
                oil_end_z: -7.5,
                oil_mu: 0.028,
                dry_mu: 0.28,
                hook_strength: 1.25,
            },
        }
    }

    pub fn ramps(self) -> Vec<LaneRamp> {
        match self {
            StageId::CandyLaunchCarnival => vec![LaneRamp {
                z_start: -4.2,
                z_end: -5.8,
                offset_x: 0.0,
                half_width: 0.56,
                height: 0.30,
            }],
            StageId::KingpinCitadel => vec![LaneRamp {
                z_start: -5.2,
                z_end: -6.5,
                offset_x: 0.0,
                half_width: 0.44,
                height: 0.22,
            }],
            _ => Vec::new(),
        }
    }

    pub fn moguls(self) -> Vec<MogulBump> {
        match self {
            StageId::AvalancheAlpine => vec![
                MogulBump { z: -3.6, offset_x: -0.45, radius_x: 0.44, radius_z: 1.0, height: 0.16 },
                MogulBump { z: -5.8, offset_x:  0.46, radius_x: 0.44, radius_z: 1.0, height: 0.17 },
                MogulBump { z: -8.2, offset_x: -0.08, radius_x: 0.44, radius_z: 1.0, height: 0.17 },
                MogulBump { z: -10.6, offset_x: -0.50, radius_x: 0.44, radius_z: 1.0, height: 0.17 },
                MogulBump { z: -12.6, offset_x:  0.48, radius_x: 0.44, radius_z: 1.0, height: 0.16 },
            ],
            _ => Vec::new(),
        }
    }

    pub fn hazards(self) -> Vec<LaneHazard> {
        match self {
            StageId::WorkshopKickoff => vec![
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -5.4,
                    offset_x: -0.78,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -5.4,
                    offset_x: 0.78,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::GingerbreadPinball => vec![
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -4.4,
                    offset_x: 0.0,
                    radius: 0.22,
                    half_len_z: 0.22,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -7.9,
                    offset_x: -0.46,
                    radius: 0.20,
                    half_len_z: 0.20,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -7.9,
                    offset_x: 0.46,
                    radius: 0.20,
                    half_len_z: 0.20,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -6.1,
                    offset_x: -0.68,
                    radius: 0.28,
                    half_len_z: 0.75,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -6.1,
                    offset_x: 0.68,
                    radius: 0.28,
                    half_len_z: 0.75,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::FrostyTwinSplit => vec![
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -8.8,
                    offset_x: 0.0,
                    radius: 0.25,
                    half_len_z: 0.25,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -5.2,
                    offset_x: -0.48,
                    radius: 0.28,
                    half_len_z: 0.80,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -5.2,
                    offset_x: 0.48,
                    radius: 0.28,
                    half_len_z: 0.80,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::CandyLaunchCarnival => vec![
                LaneHazard {
                    kind: HazardKind::MovingGift,
                    z: -7.5,
                    offset_x: 0.0,
                    radius: 0.26,
                    half_len_z: 0.26,
                    move_amp: 0.56,
                    move_speed: 1.75,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -3.2,
                    offset_x: 0.0,
                    radius: 0.34,
                    half_len_z: 0.75,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -10.5,
                    offset_x: -0.76,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -10.5,
                    offset_x: 0.76,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::AvalancheAlpine => vec![
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -7.0,
                    offset_x: 0.0,
                    radius: 0.34,
                    half_len_z: 0.85,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -11.4,
                    offset_x: -0.78,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -11.4,
                    offset_x: 0.78,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::KingpinCitadel => vec![
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -9.6,
                    offset_x: -0.62,
                    radius: 0.21,
                    half_len_z: 0.21,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -9.6,
                    offset_x: 0.62,
                    radius: 0.21,
                    half_len_z: 0.21,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -3.6,
                    offset_x: 0.0,
                    radius: 0.34,
                    half_len_z: 0.80,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
        }
    }

    /// Custom elf formation for each round! Offsets are relative to `(pin_deck_x, head_pin_z)`.
    /// `dz` goes negative (further back on the deck).
    pub fn formation(self) -> Vec<ElfSpawnSpec> {
        use ElfKind::*;
        let mut out = Vec::new();
        let mut push = |dx: f32, dz: f32, kind: ElfKind, dodge_amp: f32, dodge_speed: f32| {
            out.push(ElfSpawnSpec {
                dx,
                dz,
                kind,
                dodge_amp,
                dodge_speed,
            });
        };

        match self {
            StageId::WorkshopKickoff => {
                // Classic 10-pin triangle, spiced with 2 Cracker Elves in row 2!
                push(0.0, 0.0, Regular, 0.0, 0.0);
                push(-0.24, -0.40, Cracker, 0.0, 0.0);
                push( 0.24, -0.40, Cracker, 0.0, 0.0);
                push(-0.48, -0.80, Regular, 0.0, 0.0);
                push( 0.00, -0.80, Regular, 0.0, 0.0);
                push( 0.48, -0.80, Regular, 0.0, 0.0);
                push(-0.72, -1.20, Regular, 0.0, 0.0);
                push(-0.24, -1.20, Regular, 0.0, 0.0);
                push( 0.24, -1.20, Regular, 0.0, 0.0);
                push( 0.72, -1.20, Regular, 0.0, 0.0);
            }
            StageId::GingerbreadPinball => {
                // 12-elf diamond + scurrying Dodger wings!
                push( 0.00,  0.00, Cracker, 0.0, 0.0);
                push(-0.34, -0.42, Regular, 0.0, 0.0);
                push( 0.34, -0.42, Regular, 0.0, 0.0);
                push(-0.62, -0.84, Dodger,  0.22, 2.3);
                push( 0.00, -0.84, Heavy,   0.0, 0.0);
                push( 0.62, -0.84, Dodger,  0.22, 2.5);
                push(-0.80, -1.28, Regular, 0.0, 0.0);
                push(-0.28, -1.28, Cracker, 0.0, 0.0);
                push( 0.28, -1.28, Regular, 0.0, 0.0);
                push( 0.80, -1.28, Regular, 0.0, 0.0);
                push(-0.46, -1.72, Regular, 0.0, 0.0);
                push( 0.46, -1.72, Regular, 0.0, 0.0);
            }
            StageId::FrostyTwinSplit => {
                // 13-elf Twin Islands begging for Triple Split or Bank Shots!
                // Left island (5 elves)
                push(-0.56,  0.00, Regular, 0.0, 0.0);
                push(-0.82, -0.44, Regular, 0.0, 0.0);
                push(-0.38, -0.44, Cracker, 0.0, 0.0);
                push(-0.66, -0.92, Heavy,   0.0, 0.0);
                push(-0.88, -1.36, Regular, 0.0, 0.0);
                // Right island (5 elves)
                push( 0.56,  0.00, Regular, 0.0, 0.0);
                push( 0.38, -0.44, Cracker, 0.0, 0.0);
                push( 0.82, -0.44, Regular, 0.0, 0.0);
                push( 0.66, -0.92, Heavy,   0.0, 0.0);
                push( 0.88, -1.36, Regular, 0.0, 0.0);
                // Center rear bridge (3 elves, including a scurrying Dodger!)
                push( 0.00, -1.00, Dodger,  0.26, 2.6);
                push(-0.34, -1.48, Regular, 0.0, 0.0);
                push( 0.34, -1.48, Regular, 0.0, 0.0);
            }
            StageId::CandyLaunchCarnival => {
                // 14-elf Staircase Fortress behind the moving gift box!
                push( 0.00,  0.00, Dodger,  0.34, 2.4);
                push(-0.32, -0.44, Cracker, 0.0, 0.0);
                push( 0.32, -0.44, Cracker, 0.0, 0.0);
                push(-0.68, -0.88, Regular, 0.0, 0.0);
                push(-0.22, -0.88, Heavy,   0.0, 0.0);
                push( 0.22, -0.88, Heavy,   0.0, 0.0);
                push( 0.68, -0.88, Regular, 0.0, 0.0);
                push(-0.86, -1.34, Regular, 0.0, 0.0);
                push(-0.42, -1.34, Regular, 0.0, 0.0);
                push( 0.00, -1.34, Cracker, 0.0, 0.0);
                push( 0.42, -1.34, Regular, 0.0, 0.0);
                push( 0.86, -1.34, Regular, 0.0, 0.0);
                push(-0.50, -1.78, Dodger,  0.24, 2.8);
                push( 0.50, -1.78, Regular, 0.0, 0.0);
            }
            StageId::AvalancheAlpine => {
                // 16-elf Grand Alpine Phalanx!
                push(-0.24,  0.00, Regular, 0.0, 0.0);
                push( 0.24,  0.00, Regular, 0.0, 0.0);
                push(-0.56, -0.44, Cracker, 0.0, 0.0);
                push( 0.00, -0.44, Heavy,   0.0, 0.0);
                push( 0.56, -0.44, Cracker, 0.0, 0.0);
                push(-0.84, -0.90, Dodger,  0.18, 2.5);
                push(-0.36, -0.90, Regular, 0.0, 0.0);
                push( 0.36, -0.90, Regular, 0.0, 0.0);
                push( 0.84, -0.90, Dodger,  0.18, 2.7);
                push(-0.64, -1.38, Heavy,   0.0, 0.0);
                push( 0.00, -1.38, Cracker, 0.0, 0.0);
                push( 0.64, -1.38, Heavy,   0.0, 0.0);
                push(-0.82, -1.84, Regular, 0.0, 0.0);
                push(-0.28, -1.84, Regular, 0.0, 0.0);
                push( 0.28, -1.84, Regular, 0.0, 0.0);
                push( 0.82, -1.84, Regular, 0.0, 0.0);
            }
            StageId::KingpinCitadel => {
                // 15 Royal Guards + THE GIANT CROWNED KINGPIN BOSS!
                push( 0.00,  0.00, Cracker, 0.0, 0.0);
                push(-0.44, -0.36, Dodger,  0.22, 2.7);
                push( 0.44, -0.36, Dodger,  0.22, 2.9);
                push(-0.78, -0.82, Heavy,   0.0, 0.0);
                // THE KINGPIN sits regally at the heart of the Citadel!
                push( 0.00, -0.92, Kingpin, 0.0, 0.0);
                push( 0.78, -0.82, Heavy,   0.0, 0.0);
                push(-0.56, -1.40, Cracker, 0.0, 0.0);
                push( 0.56, -1.40, Cracker, 0.0, 0.0);
                push(-0.90, -1.52, Regular, 0.0, 0.0);
                push( 0.90, -1.52, Regular, 0.0, 0.0);
                push(-0.28, -1.86, Heavy,   0.0, 0.0);
                push( 0.28, -1.86, Regular, 0.0, 0.0);
                push(-0.76, -2.02, Regular, 0.0, 0.0);
                push( 0.76, -2.02, Regular, 0.0, 0.0);
                push(-0.48, -2.26, Regular, 0.0, 0.0);
                push( 0.48, -2.26, Dodger,  0.24, 3.0);
            }
        }
        out
    }

    #[cfg(target_arch = "wasm32")]
    pub fn lighting(self) -> engine::gl::LightingEnv {
        let layout = self.layout();
        let px = layout.pin_deck_x();
        let py = layout.deck_y();
        let pz = layout.head_pin_z - 0.8;
        match self {
            StageId::WorkshopKickoff => engine::gl::LightingEnv {
                clear_color: [0.11, 0.06, 0.05],
                fog_color: [0.12, 0.07, 0.06],
                light_dir: Vec3::new(0.32, 0.92, 0.25).normalize(),
                key_color: [1.14, 0.96, 0.76],
                sky_color: [0.54, 0.40, 0.34],
                ground_color: [0.24, 0.14, 0.09],
                point_pos: [
                    Vec3::new(px, py + 2.3, pz),
                    Vec3::new(-1.8, 1.8, -5.0),
                    Vec3::new(1.8, 1.8, -5.0),
                    Vec3::new(0.0, 1.6, 0.6),
                ],
                point_col: [
                    [1.05, 0.78, 0.42],
                    [0.65, 0.35, 0.18],
                    [0.65, 0.35, 0.18],
                    [0.35, 0.26, 0.20],
                ],
            },
            StageId::GingerbreadPinball => engine::gl::LightingEnv {
                clear_color: [0.12, 0.05, 0.14],
                fog_color: [0.14, 0.06, 0.16],
                light_dir: Vec3::new(0.35, 0.90, 0.28).normalize(),
                key_color: [1.12, 0.96, 0.90],
                sky_color: [0.56, 0.34, 0.62],
                ground_color: [0.24, 0.12, 0.18],
                point_pos: [
                    Vec3::new(px, py + 2.4, pz),
                    Vec3::new(-1.9, 1.7, -4.5),
                    Vec3::new(1.9, 1.7, -8.5),
                    Vec3::new(0.0, 1.5, 0.5),
                ],
                point_col: [
                    [1.08, 0.78, 0.38],
                    [0.85, 0.26, 0.44],
                    [0.28, 0.86, 0.74],
                    [0.40, 0.28, 0.48],
                ],
            },
            StageId::FrostyTwinSplit => engine::gl::LightingEnv {
                clear_color: [0.03, 0.08, 0.18],
                fog_color: [0.04, 0.10, 0.21],
                light_dir: Vec3::new(-0.30, 0.88, 0.36).normalize(),
                key_color: [0.88, 0.98, 1.12],
                sky_color: [0.30, 0.62, 0.92],
                ground_color: [0.10, 0.22, 0.38],
                point_pos: [
                    Vec3::new(px, py + 2.4, pz),
                    Vec3::new(-1.8, 1.8, -6.5),
                    Vec3::new(1.5, 1.8, -8.8),
                    Vec3::new(0.0, 1.5, 0.6),
                ],
                point_col: [
                    [0.44, 0.92, 1.15],
                    [0.64, 0.32, 0.98],
                    [0.24, 0.96, 0.90],
                    [0.26, 0.44, 0.66],
                ],
            },
            StageId::CandyLaunchCarnival => engine::gl::LightingEnv {
                clear_color: [0.05, 0.12, 0.16],
                fog_color: [0.06, 0.14, 0.19],
                light_dir: Vec3::new(0.34, 0.91, 0.24).normalize(),
                key_color: [1.08, 0.98, 0.95],
                sky_color: [0.36, 0.68, 0.72],
                ground_color: [0.16, 0.26, 0.28],
                point_pos: [
                    Vec3::new(px, py + 2.5, pz),
                    Vec3::new(-1.6, 1.8, -5.2),
                    Vec3::new(1.6, 1.8, -9.8),
                    Vec3::new(0.0, 1.6, 0.5),
                ],
                point_col: [
                    [1.04, 0.84, 0.56],
                    [0.98, 0.38, 0.64],
                    [0.34, 0.96, 0.76],
                    [0.34, 0.46, 0.58],
                ],
            },
            StageId::AvalancheAlpine => engine::gl::LightingEnv {
                clear_color: [0.08, 0.12, 0.24],
                fog_color: [0.11, 0.16, 0.29],
                light_dir: Vec3::new(0.46, 0.84, 0.32).normalize(),
                key_color: [1.14, 0.95, 0.82],
                sky_color: [0.46, 0.62, 0.94],
                ground_color: [0.20, 0.28, 0.44],
                point_pos: [
                    Vec3::new(px, py + 2.5, pz),
                    Vec3::new(-1.8, 0.7, -5.5),
                    Vec3::new(1.8, -0.3, -11.5),
                    Vec3::new(0.0, 1.6, 0.6),
                ],
                point_col: [
                    [1.02, 0.84, 0.52],
                    [0.64, 0.78, 1.0],
                    [0.98, 0.66, 0.38],
                    [0.34, 0.44, 0.64],
                ],
            },
            StageId::KingpinCitadel => engine::gl::LightingEnv {
                clear_color: [0.07, 0.05, 0.16],
                fog_color: [0.09, 0.06, 0.19],
                light_dir: Vec3::new(0.36, 0.90, 0.30).normalize(),
                key_color: [1.15, 1.00, 0.78],
                sky_color: [0.44, 0.38, 0.84],
                ground_color: [0.18, 0.14, 0.28],
                point_pos: [
                    Vec3::new(px, py + 2.8, pz),
                    Vec3::new(-1.8, 1.9, -6.0),
                    Vec3::new(1.8, 1.9, -11.5),
                    Vec3::new(0.0, 1.6, 0.6),
                ],
                point_col: [
                    [1.22, 0.92, 0.32], // Royal golden throne spotlight!
                    [0.54, 0.34, 0.98],
                    [0.98, 0.72, 0.24],
                    [0.36, 0.36, 0.58],
                ],
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ElfSpawnSpec {
    pub dx: f32,
    pub dz: f32,
    pub kind: ElfKind,
    pub dodge_amp: f32,
    pub dodge_speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct OilProfile {
    pub oil_end_z: f32,
    pub oil_mu: f32,
    pub dry_mu: f32,
    pub hook_strength: f32,
}

impl Default for OilProfile {
    fn default() -> Self {
        StageId::WorkshopKickoff.oil_profile()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CurveShape {
    Straight,
    SingleSweep { end_x: f32 },
}

#[derive(Clone, Copy, Debug)]
pub enum ElevationProfile {
    Flat,
    DownhillSlope {
        slope_start_z: f32,
        slope_end_z: f32,
        deck_y: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct LaneRamp {
    pub z_start: f32,
    pub z_end: f32,
    pub offset_x: f32,
    pub half_width: f32,
    pub height: f32,
}

impl LaneRamp {
    pub fn world_x(&self, layout: &LaneLayout) -> f32 {
        layout.center_x(0.5 * (self.z_start + self.z_end)) + self.offset_x
    }

    pub fn length(&self) -> f32 {
        (self.z_start - self.z_end).abs().max(0.1)
    }

    pub fn surface_y_and_slope(&self, layout: &LaneLayout, x: f32, z: f32) -> Option<(f32, f32)> {
        if z > self.z_start || z < self.z_end {
            return None;
        }
        let cx = layout.center_x(z) + self.offset_x;
        if (x - cx).abs() > self.half_width {
            return None;
        }
        let len = self.length();
        let t = ((self.z_start - z) / len).clamp(0.0, 1.0);
        let y = self.height * t * t;
        let dy_dz = -(2.0 * self.height * t) / len;
        Some((y, dy_dz))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MogulBump {
    pub z: f32,
    pub offset_x: f32,
    pub radius_x: f32,
    pub radius_z: f32,
    pub height: f32,
}

impl MogulBump {
    pub fn sample(&self, local_x: f32, z: f32) -> (f32, f32, f32) {
        let dx = (local_x - self.offset_x) / self.radius_x;
        let dz = (z - self.z) / self.radius_z;
        let r2 = dx * dx + dz * dz;
        if r2 >= 1.0 {
            return (0.0, 0.0, 0.0);
        }
        let u = 1.0 - r2;
        let h = self.height * u * u;
        let factor = -4.0 * self.height * u;
        let dh_dx = factor * dx / self.radius_x;
        let dh_dz = factor * dz / self.radius_z;
        (h, dh_dx, dh_dz)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LaneLayout {
    pub head_pin_z: f32,
    pub deck_end_z: f32,
    pub curve: CurveShape,
    pub elevation: ElevationProfile,
}

impl Default for LaneLayout {
    fn default() -> Self {
        StageId::WorkshopKickoff.layout()
    }
}

impl LaneLayout {
    pub fn is_sloped(&self) -> bool {
        !matches!(self.elevation, ElevationProfile::Flat)
    }

    pub fn deck_y(&self) -> f32 {
        match self.elevation {
            ElevationProfile::Flat => 0.0,
            ElevationProfile::DownhillSlope { deck_y, .. } => deck_y,
        }
    }

    pub fn yonder_floor_y(&self) -> f32 {
        self.deck_y() - 0.14
    }

    pub fn base_elevation(&self, z: f32) -> (f32, f32) {
        match self.elevation {
            ElevationProfile::Flat => (0.0, 0.0),
            ElevationProfile::DownhillSlope {
                slope_start_z,
                slope_end_z,
                deck_y,
            } => {
                if z >= slope_start_z {
                    (0.0, 0.0)
                } else if z <= slope_end_z {
                    (deck_y, 0.0)
                } else {
                    let len = (slope_start_z - slope_end_z).max(0.5);
                    let t = ((slope_start_z - z) / len).clamp(0.0, 1.0);
                    let y = deck_y * (t * t * (3.0 - 2.0 * t));
                    let dy_dt = deck_y * (6.0 * t * (1.0 - t));
                    let dy_dz = dy_dt * (-1.0 / len);
                    (y, dy_dz)
                }
            }
        }
    }

    pub fn sample_surface(&self, x: f32, z: f32, moguls: &[MogulBump]) -> (f32, f32, f32) {
        let (base_y, base_dz) = self.base_elevation(z);
        if moguls.is_empty() {
            return (base_y, 0.0, base_dz);
        }
        let local_x = x - self.center_x(z);
        let mut h = base_y;
        let mut dh_dx = 0.0;
        let mut dh_dz = base_dz;
        for m in moguls {
            let (mh, mdx, mdz) = m.sample(local_x, z);
            h += mh;
            dh_dx += mdx;
            dh_dz += mdz;
        }
        (h, dh_dx, dh_dz)
    }

    pub fn center_x(&self, z: f32) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => {
                let z_start = -1.2_f32;
                let z_end = self.head_pin_z + 0.6;
                if z >= z_start {
                    0.0
                } else if z <= z_end {
                    end_x
                } else {
                    let t = ((z_start - z) / (z_start - z_end)).clamp(0.0, 1.0);
                    end_x * (t * t * (3.0 - 2.0 * t))
                }
            }
        }
    }

    pub fn center_dx_dz(&self, z: f32) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => {
                let z_start = -1.2_f32;
                let z_end = self.head_pin_z + 0.6;
                if z >= z_start || z <= z_end {
                    0.0
                } else {
                    let len = (z_start - z_end).max(0.1);
                    let t = ((z_start - z) / len).clamp(0.0, 1.0);
                    let ds_dt = 6.0 * t * (1.0 - t);
                    end_x * ds_dt * (-1.0 / len)
                }
            }
        }
    }

    pub fn pin_deck_x(&self) -> f32 {
        self.center_x(self.head_pin_z)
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
        let dynamic = if self.move_amp > 0.0 {
            (elapsed * self.move_speed + self.move_phase).sin() * self.move_amp
        } else {
            0.0
        };
        layout.center_x(self.z) + self.offset_x + dynamic
    }

    pub fn world_vx(&self, elapsed: f32) -> f32 {
        if self.move_amp > 0.0 {
            (elapsed * self.move_speed + self.move_phase).cos() * self.move_amp * self.move_speed
        } else {
            0.0
        }
    }
}
