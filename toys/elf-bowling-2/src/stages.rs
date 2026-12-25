#[cfg(target_arch = "wasm32")]
use glam::Vec3;

use crate::balls::BallKind;
use crate::sim::{ElfKind, LANE_HALF_WIDTH};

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
            StageId::WorkshopKickoff => "10 Elves • Black Ice Strip & Sweeping Gift",
            StageId::GingerbreadPinball => "12 Elves • Half-Pipe Dogleg & Orbit Bumpers",
            StageId::FrostyTwinSplit => "13 Elves • Twin Sky-Bridges, Center Void & Crosswind",
            StageId::CandyLaunchCarnival => "14 Elves • Abyss Chasm, Sliding Gate & Seesaw Deck",
            StageId::AvalancheAlpine => "16 Elves • Downhill S-Curve, Convex Spine & Snowdrifts",
            StageId::KingpinCitadel => "16 Elves • Sky Gauntlet, Chasm Jump & Armored Kingpin!",
        }
    }

    /// Concise course condition pills rendered in the HUD so players can read the track before throwing.
    pub fn condition_tags(self) -> &'static [&'static str] {
        match self {
            StageId::WorkshopKickoff => &["BLACK ICE", "SWEEPING GIFT", "NARROW WAIST"],
            StageId::GingerbreadPinball => &["HALF-PIPE", "DOGLEG", "CORNER RAILS", "ORBITERS"],
            StageId::FrostyTwinSplit => &["TWIN BRIDGES", "CENTER VOID", "CROSSWIND", "SKY EDGES"],
            StageId::CandyLaunchCarnival => &["ABYSS CHASM", "SLIDING GATE", "SEESAW TILT", "SKY EDGES"],
            StageId::AvalancheAlpine => &["S-CURVE", "CONVEX RIDGE", "SNOWDRIFTS", "SKY EDGES"],
            StageId::KingpinCitadel => &["CHASM JUMP", "PISTON GATE", "BANKED TILT", "ARMOR x2 BOSS"],
        }
    }

    /// Minimum fraction of the rack that must be cleared in Championship to keep all hearts.
    pub fn clear_quota_ratio(self) -> f32 {
        match self {
            StageId::WorkshopKickoff | StageId::GingerbreadPinball => 0.65,
            StageId::FrostyTwinSplit | StageId::CandyLaunchCarnival => 0.70,
            StageId::AvalancheAlpine | StageId::KingpinCitadel => 0.75,
        }
    }

    /// Difficulty multiplier applied to the 4-tap meter oscillation speed.
    pub fn meter_speed_mult(self) -> f32 {
        match self {
            StageId::WorkshopKickoff => 1.00,
            StageId::GingerbreadPinball => 1.07,
            StageId::FrostyTwinSplit => 1.13,
            StageId::CandyLaunchCarnival => 1.19,
            StageId::AvalancheAlpine => 1.25,
            StageId::KingpinCitadel => 1.32,
        }
    }

    /// Fraction of lane length shown by the launch aim-guide (shorter on harder stages so you read the course!).
    pub fn preview_length_ratio(self) -> f32 {
        match self {
            StageId::WorkshopKickoff => 0.50,
            StageId::GingerbreadPinball => 0.45,
            StageId::FrostyTwinSplit => 0.42,
            StageId::CandyLaunchCarnival => 0.40,
            StageId::AvalancheAlpine => 0.38,
            StageId::KingpinCitadel => 0.36,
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

    /// Whether the stage has full-length bouncy rails (now none by default — stages use tactical partial rails!).
    pub fn has_full_pinball_rails(self) -> bool {
        false
    }

    /// Tactical partial bumper-rail segments on specific corners/edges (Super Monkey Ball style!).
    pub fn rail_segments(self) -> Vec<RailSegment> {
        match self {
            StageId::GingerbreadPinball => vec![
                // Outer left bank wall guiding around the dogleg kick, plus a short right corner bumper!
                RailSegment { z_start: -4.0, z_end: -8.6, side: -1 },
                RailSegment { z_start: -8.2, z_end: -11.2, side: 1 },
            ],
            StageId::KingpinCitadel => vec![
                // Short royal bumper rail catching the downhill side of the banked landing right before the throne!
                RailSegment { z_start: -12.2, z_end: -15.4, side: -1 },
            ],
            _ => Vec::new(),
        }
    }

    /// Snowball growth rate multiplier (extra fast on the Alpine snow run!).
    pub fn snow_growth_mult(self) -> f32 {
        match self {
            StageId::AvalancheAlpine => 1.55,
            StageId::FrostyTwinSplit | StageId::KingpinCitadel => 1.20,
            _ => 1.0,
        }
    }

    pub fn layout(self) -> LaneLayout {
        match self {
            StageId::WorkshopKickoff => LaneLayout {
                head_pin_z: -12.0,
                deck_end_z: -14.4,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
                cross_section: CrossSection::Flat,
                width_pinch: Some(WidthPinch {
                    z_start: -4.4,
                    z_end: -8.6,
                    half_width: 0.78,
                    blend: 1.1,
                }),
                sky_edges: false,
            },
            StageId::GingerbreadPinball => LaneLayout {
                head_pin_z: -13.2,
                deck_end_z: -15.8,
                curve: CurveShape::Dogleg {
                    bend_z: -3.6,
                    end_x: 0.78,
                },
                elevation: ElevationProfile::Flat,
                cross_section: CrossSection::HalfPipe {
                    z_start: -2.4,
                    z_end: -11.0,
                    depth: 0.14,
                },
                width_pinch: None,
                sky_edges: false,
            },
            StageId::FrostyTwinSplit => LaneLayout {
                head_pin_z: -14.0,
                deck_end_z: -16.6,
                curve: CurveShape::SingleSweep { end_x: -0.52 },
                elevation: ElevationProfile::Flat,
                cross_section: CrossSection::Flat,
                width_pinch: None,
                sky_edges: true,
            },
            StageId::CandyLaunchCarnival => LaneLayout {
                head_pin_z: -15.2,
                deck_end_z: -17.8,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::Flat,
                cross_section: CrossSection::Seesaw {
                    z_start: -9.2,
                    z_end: -13.4,
                    max_slope: 0.27,
                    speed: 1.75,
                    phase: 0.4,
                },
                width_pinch: Some(WidthPinch {
                    z_start: -9.2,
                    z_end: -13.4,
                    half_width: 0.84,
                    blend: 0.5,
                }),
                sky_edges: true,
            },
            StageId::AvalancheAlpine => LaneLayout {
                head_pin_z: -17.0,
                deck_end_z: -19.8,
                curve: CurveShape::SCurve {
                    amp_x: 0.86,
                    cycles: 1.0,
                    end_x: 0.0,
                },
                elevation: ElevationProfile::DownhillSlope {
                    slope_start_z: -0.8,
                    slope_end_z: -15.8,
                    deck_y: -2.25,
                },
                cross_section: CrossSection::ConvexCrown {
                    z_start: -2.0,
                    z_end: -14.8,
                    height: 0.16,
                },
                width_pinch: Some(WidthPinch {
                    z_start: -7.2,
                    z_end: -12.6,
                    half_width: 0.68,
                    blend: 1.4,
                }),
                sky_edges: true,
            },
            StageId::KingpinCitadel => LaneLayout {
                head_pin_z: -16.8,
                deck_end_z: -19.8,
                curve: CurveShape::Straight,
                elevation: ElevationProfile::RollerCoaster {
                    start_z: -1.0,
                    end_z: -15.6,
                    amp_y: 0.22,
                    waves: 1.5,
                    end_y: 0.32,
                },
                cross_section: CrossSection::BankedTilt {
                    z_start: -10.4,
                    z_end: -15.4,
                    slope: 0.19,
                },
                width_pinch: Some(WidthPinch {
                    z_start: -2.0,
                    z_end: -6.2,
                    half_width: 0.62,
                    blend: 0.9,
                }),
                sky_edges: true,
            },
        }
    }

    pub fn oil_profile(self) -> OilProfile {
        match self {
            StageId::WorkshopKickoff => OilProfile {
                oil_end_z: -6.4,
                oil_mu: 0.040,
                dry_mu: 0.25,
                hook_strength: 1.08,
            },
            StageId::GingerbreadPinball => OilProfile {
                oil_end_z: -6.0,
                oil_mu: 0.032,
                dry_mu: 0.27,
                hook_strength: 1.25,
            },
            StageId::FrostyTwinSplit => OilProfile {
                oil_end_z: -9.2,
                oil_mu: 0.020,
                dry_mu: 0.29,
                hook_strength: 1.45,
            },
            StageId::CandyLaunchCarnival => OilProfile {
                oil_end_z: -7.4,
                oil_mu: 0.032,
                dry_mu: 0.26,
                hook_strength: 1.20,
            },
            StageId::AvalancheAlpine => OilProfile {
                oil_end_z: -10.4,
                oil_mu: 0.024,
                dry_mu: 0.25,
                hook_strength: 1.35,
            },
            StageId::KingpinCitadel => OilProfile {
                oil_end_z: -8.0,
                oil_mu: 0.026,
                dry_mu: 0.28,
                hook_strength: 1.35,
            },
        }
    }

    pub fn gaps(self) -> Vec<TrackGap> {
        match self {
            StageId::FrostyTwinSplit => vec![TrackGap::CenterVoid {
                z_start: -3.4,
                z_end: -9.8,
                half_width: 0.36,
            }],
            StageId::CandyLaunchCarnival => vec![TrackGap::FullChasm {
                z_start: -6.1,
                z_end: -8.9,
            }],
            StageId::KingpinCitadel => vec![TrackGap::FullChasm {
                z_start: -7.5,
                z_end: -10.1,
            }],
            _ => Vec::new(),
        }
    }

    pub fn surface_zones(self) -> Vec<SurfaceZone> {
        match self {
            StageId::WorkshopKickoff => vec![SurfaceZone {
                kind: SurfaceZoneKind::BlackIce,
                z_start: -3.6,
                z_end: -7.4,
                offset_x: 0.0,
                half_width: 0.42,
            }],
            StageId::FrostyTwinSplit => vec![SurfaceZone {
                kind: SurfaceZoneKind::BlackIce,
                z_start: -3.6,
                z_end: -9.6,
                offset_x: -0.70,
                half_width: 0.34,
            }],
            StageId::AvalancheAlpine => vec![
                SurfaceZone {
                    kind: SurfaceZoneKind::DeepSnow,
                    z_start: -4.2,
                    z_end: -6.6,
                    offset_x: 0.56,
                    half_width: 0.34,
                },
                SurfaceZone {
                    kind: SurfaceZoneKind::DeepSnow,
                    z_start: -10.6,
                    z_end: -13.0,
                    offset_x: -0.52,
                    half_width: 0.34,
                },
            ],
            StageId::KingpinCitadel => vec![SurfaceZone {
                kind: SurfaceZoneKind::BlackIce,
                z_start: -10.6,
                z_end: -14.2,
                offset_x: 0.28,
                half_width: 0.46,
            }],
            _ => Vec::new(),
        }
    }

    pub fn wind_zones(self) -> Vec<WindZone> {
        match self {
            StageId::FrostyTwinSplit => vec![WindZone {
                z_start: -3.0,
                z_end: -10.4,
                base_force_x: 1.55,
                gust_amp: 0.75,
                gust_speed: 1.35,
            }],
            StageId::AvalancheAlpine => vec![WindZone {
                z_start: -7.0,
                z_end: -14.5,
                base_force_x: -1.25,
                gust_amp: 0.70,
                gust_speed: 1.65,
            }],
            _ => Vec::new(),
        }
    }

    pub fn ramps(self) -> Vec<LaneRamp> {
        match self {
            StageId::CandyLaunchCarnival => vec![
                LaneRamp {
                    z_start: -4.5,
                    z_end: -6.0,
                    offset_x: -0.52,
                    half_width: 0.38,
                    height: 0.24,
                },
                LaneRamp {
                    z_start: -4.5,
                    z_end: -6.0,
                    offset_x: 0.52,
                    half_width: 0.38,
                    height: 0.24,
                },
            ],
            StageId::KingpinCitadel => vec![LaneRamp {
                z_start: -5.9,
                z_end: -7.4,
                offset_x: 0.0,
                half_width: 0.46,
                height: 0.27,
            }],
            _ => Vec::new(),
        }
    }

    pub fn moguls(self) -> Vec<MogulBump> {
        match self {
            StageId::AvalancheAlpine => vec![
                MogulBump { z: -3.8, offset_x: -0.38, radius_x: 0.40, radius_z: 0.95, height: 0.16 },
                MogulBump { z: -6.4, offset_x:  0.34, radius_x: 0.38, radius_z: 0.95, height: 0.17 },
                MogulBump { z: -9.6, offset_x:  0.00, radius_x: 0.38, radius_z: 0.95, height: 0.18 },
                MogulBump { z: -13.2, offset_x: 0.42, radius_x: 0.40, radius_z: 0.95, height: 0.17 },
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
                    offset_x: -0.58,
                    radius: 0.18,
                    half_len_z: 0.18,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -5.4,
                    offset_x: 0.58,
                    radius: 0.18,
                    half_len_z: 0.18,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::MovingGift,
                    z: -8.9,
                    offset_x: 0.0,
                    radius: 0.23,
                    half_len_z: 0.23,
                    move_amp: 0.48,
                    move_speed: 1.55,
                    move_phase: 0.0,
                },
            ],
            StageId::GingerbreadPinball => vec![
                LaneHazard {
                    kind: HazardKind::OrbitBumper,
                    z: -5.2,
                    offset_x: 0.0,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.34,
                    move_speed: 2.05,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::OrbitBumper,
                    z: -8.6,
                    offset_x: 0.0,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.36,
                    move_speed: -2.35,
                    move_phase: 1.5,
                },
                LaneHazard {
                    kind: HazardKind::PeppermintBumper,
                    z: -10.5,
                    offset_x: 0.44,
                    radius: 0.20,
                    half_len_z: 0.20,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -6.2,
                    offset_x: -0.66,
                    radius: 0.26,
                    half_len_z: 0.72,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::FrostyTwinSplit => vec![
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -6.4,
                    offset_x: 0.70,
                    radius: 0.25,
                    half_len_z: 0.75,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -10.8,
                    offset_x: 0.0,
                    radius: 0.24,
                    half_len_z: 0.24,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::MovingGift,
                    z: -11.9,
                    offset_x: 0.0,
                    radius: 0.22,
                    half_len_z: 0.22,
                    move_amp: 0.52,
                    move_speed: 1.85,
                    move_phase: 1.1,
                },
            ],
            StageId::CandyLaunchCarnival => vec![
                LaneHazard {
                    kind: HazardKind::SlidingGate,
                    z: -3.4,
                    offset_x: 0.0,
                    radius: 0.44, // half-width of gate bar
                    half_len_z: 0.16,
                    move_amp: 0.56,
                    move_speed: 1.90,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -2.2,
                    offset_x: -0.52,
                    radius: 0.26,
                    half_len_z: 0.65,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -2.2,
                    offset_x: 0.52,
                    radius: 0.26,
                    half_len_z: 0.65,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::SpringPad,
                    z: -11.2,
                    offset_x: 0.0,
                    radius: 0.26,
                    half_len_z: 0.26,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::AvalancheAlpine => vec![
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -8.6,
                    offset_x: 0.0,
                    radius: 0.28,
                    half_len_z: 0.78,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -11.8,
                    offset_x: -0.44,
                    radius: 0.19,
                    half_len_z: 0.19,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::CrystalBumper,
                    z: -14.2,
                    offset_x: 0.46,
                    radius: 0.20,
                    half_len_z: 0.20,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
            ],
            StageId::KingpinCitadel => vec![
                LaneHazard {
                    kind: HazardKind::SlidingGate,
                    z: -3.2,
                    offset_x: 0.0,
                    radius: 0.34,
                    half_len_z: 0.16,
                    move_amp: 0.34,
                    move_speed: 2.15,
                    move_phase: 0.3,
                },
                LaneHazard {
                    kind: HazardKind::TurboBoost,
                    z: -4.8,
                    offset_x: 0.0,
                    radius: 0.30,
                    half_len_z: 0.75,
                    move_amp: 0.0,
                    move_speed: 0.0,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::OrbitBumper,
                    z: -12.4,
                    offset_x: -0.36,
                    radius: 0.18,
                    half_len_z: 0.18,
                    move_amp: 0.24,
                    move_speed: 2.35,
                    move_phase: 0.0,
                },
                LaneHazard {
                    kind: HazardKind::OrbitBumper,
                    z: -12.4,
                    offset_x: 0.36,
                    radius: 0.18,
                    half_len_z: 0.18,
                    move_amp: 0.24,
                    move_speed: -2.35,
                    move_phase: 3.14,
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
                // Tightened 10-pin triangle: 1 Heavy Baker anchoring the 5-pin, 1 agile Dodger, 1 Cracker in row 3.
                push(0.0, 0.0, Regular, 0.0, 0.0);
                push(-0.26, -0.42, Regular, 0.0, 0.0);
                push( 0.26, -0.42, Regular, 0.0, 0.0);
                push(-0.54, -0.84, Dodger, 0.18, 2.2);
                push( 0.00, -0.84, Heavy, 0.0, 0.0);
                push( 0.54, -0.84, Cracker, 0.0, 0.0);
                push(-0.76, -1.28, Regular, 0.0, 0.0);
                push(-0.26, -1.28, Regular, 0.0, 0.0);
                push( 0.26, -1.28, Regular, 0.0, 0.0);
                push( 0.76, -1.28, Regular, 0.0, 0.0);
            }
            StageId::GingerbreadPinball => {
                // 12-elf fortified diamond with twin Heavy anchors & scurrying Dodger wings!
                push( 0.00,  0.00, Regular, 0.0, 0.0);
                push(-0.36, -0.44, Regular, 0.0, 0.0);
                push( 0.36, -0.44, Regular, 0.0, 0.0);
                push(-0.64, -0.88, Dodger,  0.24, 2.5);
                push( 0.00, -0.88, Heavy,   0.0, 0.0);
                push( 0.64, -0.88, Dodger,  0.24, 2.7);
                push(-0.82, -1.32, Regular, 0.0, 0.0);
                push(-0.30, -1.32, Cracker, 0.0, 0.0);
                push( 0.30, -1.32, Heavy,   0.0, 0.0);
                push( 0.82, -1.32, Regular, 0.0, 0.0);
                push(-0.48, -1.76, Regular, 0.0, 0.0);
                push( 0.48, -1.76, Regular, 0.0, 0.0);
            }
            StageId::FrostyTwinSplit => {
                // 13-elf Twin Islands begging for Twin-Bridge navigation or timed Triple Split!
                // Left island (5 elves)
                push(-0.58,  0.00, Regular, 0.0, 0.0);
                push(-0.84, -0.46, Regular, 0.0, 0.0);
                push(-0.38, -0.46, Heavy,   0.0, 0.0);
                push(-0.66, -0.94, Cracker, 0.0, 0.0);
                push(-0.88, -1.40, Regular, 0.0, 0.0);
                // Right island (5 elves)
                push( 0.58,  0.00, Regular, 0.0, 0.0);
                push( 0.38, -0.46, Heavy,   0.0, 0.0);
                push( 0.84, -0.46, Regular, 0.0, 0.0);
                push( 0.66, -0.94, Cracker, 0.0, 0.0);
                push( 0.88, -1.40, Regular, 0.0, 0.0);
                // Center rear bridge (3 elves, including two weaving Dodgers!)
                push( 0.00, -0.96, Dodger,  0.26, 2.8);
                push(-0.34, -1.50, Regular, 0.0, 0.0);
                push( 0.34, -1.50, Dodger,  0.22, 3.0);
            }
            StageId::CandyLaunchCarnival => {
                // 14-elf Staircase Fortress behind the chasm & seesaw!
                push( 0.00,  0.00, Dodger,  0.34, 2.7);
                push(-0.34, -0.46, Regular, 0.0, 0.0);
                push( 0.34, -0.46, Regular, 0.0, 0.0);
                push(-0.70, -0.90, Regular, 0.0, 0.0);
                push(-0.24, -0.90, Heavy,   0.0, 0.0);
                push( 0.24, -0.90, Heavy,   0.0, 0.0);
                push( 0.70, -0.90, Regular, 0.0, 0.0);
                push(-0.86, -1.36, Regular, 0.0, 0.0);
                push(-0.42, -1.36, Cracker, 0.0, 0.0);
                push( 0.00, -1.36, Regular, 0.0, 0.0);
                push( 0.42, -1.36, Cracker, 0.0, 0.0);
                push( 0.86, -1.36, Regular, 0.0, 0.0);
                push(-0.50, -1.80, Dodger,  0.24, 3.0);
                push( 0.50, -1.80, Regular, 0.0, 0.0);
            }
            StageId::AvalancheAlpine => {
                // 16-elf Grand Alpine Phalanx!
                push(-0.26,  0.00, Regular, 0.0, 0.0);
                push( 0.26,  0.00, Regular, 0.0, 0.0);
                push(-0.58, -0.46, Dodger,  0.20, 2.8);
                push( 0.00, -0.46, Heavy,   0.0, 0.0);
                push( 0.58, -0.46, Dodger,  0.20, 2.9);
                push(-0.86, -0.92, Regular, 0.0, 0.0);
                push(-0.36, -0.92, Cracker, 0.0, 0.0);
                push( 0.36, -0.92, Cracker, 0.0, 0.0);
                push( 0.86, -0.92, Regular, 0.0, 0.0);
                push(-0.64, -1.40, Heavy,   0.0, 0.0);
                push( 0.00, -1.40, Regular, 0.0, 0.0);
                push( 0.64, -1.40, Heavy,   0.0, 0.0);
                push(-0.82, -1.86, Regular, 0.0, 0.0);
                push(-0.28, -1.86, Dodger,  0.22, 3.1);
                push( 0.28, -1.86, Regular, 0.0, 0.0);
                push( 0.82, -1.86, Regular, 0.0, 0.0);
            }
            StageId::KingpinCitadel => {
                // 15 Royal Guards + THE ARMORED GIANT CROWNED KINGPIN BOSS!
                push( 0.00,  0.00, Heavy,   0.0, 0.0);
                push(-0.46, -0.38, Dodger,  0.24, 3.0);
                push( 0.46, -0.38, Dodger,  0.24, 3.1);
                push(-0.78, -0.84, Heavy,   0.0, 0.0);
                // THE KINGPIN sits regally at the heart of the Citadel with Armor x2!
                push( 0.00, -0.96, Kingpin, 0.0, 0.0);
                push( 0.78, -0.84, Heavy,   0.0, 0.0);
                push(-0.56, -1.42, Cracker, 0.0, 0.0);
                push( 0.56, -1.42, Cracker, 0.0, 0.0);
                push(-0.90, -1.54, Regular, 0.0, 0.0);
                push( 0.90, -1.54, Regular, 0.0, 0.0);
                push(-0.28, -1.90, Heavy,   0.0, 0.0);
                push( 0.28, -1.90, Regular, 0.0, 0.0);
                push(-0.76, -2.06, Regular, 0.0, 0.0);
                push( 0.76, -2.06, Regular, 0.0, 0.0);
                push(-0.48, -2.30, Regular, 0.0, 0.0);
                push( 0.48, -2.30, Dodger,  0.26, 3.2);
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
                    Vec3::new(1.6, 1.8, -10.8),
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
                    [1.22, 0.92, 0.32],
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
    Dogleg { bend_z: f32, end_x: f32 },
    SCurve { amp_x: f32, cycles: f32, end_x: f32 },
}

#[derive(Clone, Copy, Debug)]
pub enum ElevationProfile {
    Flat,
    DownhillSlope {
        slope_start_z: f32,
        slope_end_z: f32,
        deck_y: f32,
    },
    RollerCoaster {
        start_z: f32,
        end_z: f32,
        amp_y: f32,
        waves: f32,
        end_y: f32,
    },
}

/// Super Monkey Ball cross-sectional camber / half-pipe / spine / live seesaw profiles!
#[derive(Clone, Copy, Debug)]
pub enum CrossSection {
    Flat,
    /// Constant lateral tilt: `dy = slope * local_x` (positive slope tilts high on +X, low on -X).
    BankedTilt {
        z_start: f32,
        z_end: f32,
        slope: f32,
    },
    /// Unstable SMB spine/ridge: center is raised, edges slope away toward the abyss.
    ConvexCrown {
        z_start: f32,
        z_end: f32,
        height: f32,
    },
    /// U-shaped SMB half-pipe chute: edges curl upward, slinging off-center balls back and forth.
    HalfPipe {
        z_start: f32,
        z_end: f32,
        depth: f32,
    },
    /// Dynamic rocking seesaw deck synced to simulation time!
    Seesaw {
        z_start: f32,
        z_end: f32,
        max_slope: f32,
        speed: f32,
        phase: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct WidthPinch {
    pub z_start: f32,
    pub z_end: f32,
    pub half_width: f32,
    pub blend: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum TrackGap {
    /// Bottomless chasm slicing all the way across the lane (`z_start > z_end`).
    FullChasm { z_start: f32, z_end: f32 },
    /// Split twin-catwalk void down the center (`|local_x| < half_width` is open abyss!).
    CenterVoid {
        z_start: f32,
        z_end: f32,
        half_width: f32,
    },
}

impl TrackGap {
    pub fn contains(&self, local_x: f32, z: f32) -> bool {
        match *self {
            TrackGap::FullChasm { z_start, z_end } => z < z_start && z > z_end,
            TrackGap::CenterVoid {
                z_start,
                z_end,
                half_width,
            } => z < z_start && z > z_end && local_x.abs() < half_width,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceZoneKind {
    BlackIce,
    DeepSnow,
}

#[derive(Clone, Copy, Debug)]
pub struct SurfaceZone {
    pub kind: SurfaceZoneKind,
    pub z_start: f32,
    pub z_end: f32,
    pub offset_x: f32,
    pub half_width: f32,
}

impl SurfaceZone {
    pub fn contains(&self, local_x: f32, z: f32) -> bool {
        z <= self.z_start && z >= self.z_end && (local_x - self.offset_x).abs() <= self.half_width
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WindZone {
    pub z_start: f32,
    pub z_end: f32,
    pub base_force_x: f32,
    pub gust_amp: f32,
    pub gust_speed: f32,
}

impl WindZone {
    pub fn force_x(&self, z: f32, elapsed: f32) -> f32 {
        if z > self.z_start || z < self.z_end {
            return 0.0;
        }
        self.base_force_x + (elapsed * self.gust_speed).sin() * self.gust_amp
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RailSegment {
    pub z_start: f32,
    pub z_end: f32,
    /// `-1` for left rail, `+1` for right rail, `0` for both sides.
    pub side: i8,
}

impl RailSegment {
    pub fn guards(&self, z: f32, ball_side: f32) -> bool {
        if z > self.z_start || z < self.z_end {
            return false;
        }
        self.side == 0 || (self.side as f32) * ball_side > 0.0
    }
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
    pub cross_section: CrossSection,
    pub width_pinch: Option<WidthPinch>,
    /// True on Super Monkey Ball floating sky-tracks: rolling off the edge drops you into the abyss!
    pub sky_edges: bool,
}

impl Default for LaneLayout {
    fn default() -> Self {
        StageId::WorkshopKickoff.layout()
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn zone_blend(z: f32, z_start: f32, z_end: f32, ramp: f32) -> f32 {
    if z >= z_start || z <= z_end {
        return 0.0;
    }
    let b_in = smoothstep(0.0, ramp, z_start - z);
    let b_out = smoothstep(0.0, ramp, z - z_end);
    b_in.min(b_out)
}

impl LaneLayout {
    pub fn is_sloped(&self) -> bool {
        !matches!(self.elevation, ElevationProfile::Flat)
    }

    pub fn deck_y(&self) -> f32 {
        match self.elevation {
            ElevationProfile::Flat => 0.0,
            ElevationProfile::DownhillSlope { deck_y, .. } => deck_y,
            ElevationProfile::RollerCoaster { end_y, .. } => end_y,
        }
    }

    pub fn yonder_floor_y(&self) -> f32 {
        if self.sky_edges {
            self.deck_y() - 3.6
        } else {
            self.deck_y() - 0.14
        }
    }

    /// Lane half-width at world `z`, smoothly narrowing through SMB catwalk pinches!
    pub fn half_width_at(&self, z: f32) -> f32 {
        let Some(p) = self.width_pinch else {
            return LANE_HALF_WIDTH;
        };
        if z >= p.z_start + p.blend || z <= p.z_end - p.blend {
            return LANE_HALF_WIDTH;
        }
        let b_in = smoothstep(p.z_start + p.blend, p.z_start, z);
        let b_out = smoothstep(p.z_end - p.blend, p.z_end, z);
        let w = b_in.min(b_out);
        LANE_HALF_WIDTH + (p.half_width - LANE_HALF_WIDTH) * w
    }

    /// Returns `(z_start, z_end, current_slope)` if this layout has a live Seesaw deck.
    pub fn seesaw_state(&self, elapsed: f32) -> Option<(f32, f32, f32)> {
        match self.cross_section {
            CrossSection::Seesaw {
                z_start,
                z_end,
                max_slope,
                speed,
                phase,
            } => {
                let slope = (elapsed * speed + phase).sin() * max_slope;
                Some((z_start, z_end, slope))
            }
            _ => None,
        }
    }

    pub fn is_in_seesaw_band(&self, z: f32) -> bool {
        match self.cross_section {
            CrossSection::Seesaw { z_start, z_end, .. } => z <= z_start && z >= z_end,
            _ => false,
        }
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
            ElevationProfile::RollerCoaster {
                start_z,
                end_z,
                amp_y,
                waves,
                end_y,
            } => {
                if z >= start_z {
                    (0.0, 0.0)
                } else if z <= end_z {
                    (end_y, 0.0)
                } else {
                    let len = (start_z - end_z).max(0.5);
                    let t = ((start_z - z) / len).clamp(0.0, 1.0);
                    let smooth = t * t * (3.0 - 2.0 * t);
                    let ds_dt = 6.0 * t * (1.0 - t);
                    let env = (t * std::f32::consts::PI).sin();
                    let denv_dt = std::f32::consts::PI * (t * std::f32::consts::PI).cos();
                    let k = waves * std::f32::consts::TAU;
                    let wave = (t * k).sin();
                    let dwave_dt = k * (t * k).cos();

                    let y = end_y * smooth + amp_y * env * wave;
                    let dy_dt = end_y * ds_dt + amp_y * (denv_dt * wave + env * dwave_dt);
                    let dy_dz = dy_dt * (-1.0 / len);
                    (y, dy_dz)
                }
            }
        }
    }

    /// Cross-sectional height offset and lateral derivative `(dy, dy_dx)` at `(local_x, z, elapsed)`.
    pub fn cross_section_sample(&self, local_x: f32, z: f32, elapsed: f32) -> (f32, f32) {
        match self.cross_section {
            CrossSection::Flat => (0.0, 0.0),
            CrossSection::BankedTilt {
                z_start,
                z_end,
                slope,
            } => {
                let b = zone_blend(z, z_start, z_end, 0.85);
                if b <= 0.0 {
                    return (0.0, 0.0);
                }
                let s = slope * b;
                (s * local_x, s)
            }
            CrossSection::ConvexCrown {
                z_start,
                z_end,
                height,
            } => {
                let b = zone_blend(z, z_start, z_end, 1.0);
                if b <= 0.0 {
                    return (0.0, 0.0);
                }
                let hw = self.half_width_at(z).max(0.35);
                let u = (local_x / hw).clamp(-1.2, 1.2);
                let dy = height * b * (1.0 - u * u);
                let dy_dx = (-2.0 * height * b * u) / hw;
                (dy, dy_dx)
            }
            CrossSection::HalfPipe {
                z_start,
                z_end,
                depth,
            } => {
                let b = zone_blend(z, z_start, z_end, 1.0);
                if b <= 0.0 {
                    return (0.0, 0.0);
                }
                let hw = self.half_width_at(z).max(0.35);
                let u = (local_x / hw).clamp(-1.2, 1.2);
                let dy = depth * b * (u * u);
                let dy_dx = (2.0 * depth * b * u) / hw;
                (dy, dy_dx)
            }
            CrossSection::Seesaw {
                z_start,
                z_end,
                max_slope,
                speed,
                phase,
            } => {
                if z > z_start || z < z_end {
                    return (0.0, 0.0);
                }
                let slope = (elapsed * speed + phase).sin() * max_slope;
                (slope * local_x, slope)
            }
        }
    }

    pub fn sample_surface(&self, x: f32, z: f32, moguls: &[MogulBump]) -> (f32, f32, f32) {
        self.sample_surface_at(x, z, moguls, 0.0)
    }

    pub fn sample_surface_at(
        &self,
        x: f32,
        z: f32,
        moguls: &[MogulBump],
        elapsed: f32,
    ) -> (f32, f32, f32) {
        let (base_y, base_dz) = self.base_elevation(z);
        let local_x = x - self.center_x(z);
        let (cs_y, cs_dx) = self.cross_section_sample(local_x, z, elapsed);
        let mut h = base_y + cs_y;
        let mut dh_dx = cs_dx;
        let mut dh_dz = base_dz - cs_dx * self.center_dx_dz(z);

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
                let z_end = self.head_pin_z + 0.8;
                if z >= z_start {
                    0.0
                } else if z <= z_end {
                    end_x
                } else {
                    let t = ((z_start - z) / (z_start - z_end)).clamp(0.0, 1.0);
                    end_x * (t * t * (3.0 - 2.0 * t))
                }
            }
            CurveShape::Dogleg { bend_z, end_x } => {
                let z_end = self.head_pin_z + 1.0;
                if z >= bend_z {
                    0.0
                } else if z <= z_end {
                    end_x
                } else {
                    let t = ((bend_z - z) / (bend_z - z_end)).clamp(0.0, 1.0);
                    end_x * (t * t * (3.0 - 2.0 * t))
                }
            }
            CurveShape::SCurve {
                amp_x,
                cycles,
                end_x,
            } => {
                let z_start = -1.2_f32;
                let z_end = self.head_pin_z + 1.2;
                if z >= z_start {
                    0.0
                } else if z <= z_end {
                    end_x
                } else {
                    let t = ((z_start - z) / (z_start - z_end)).clamp(0.0, 1.0);
                    let env = (t * std::f32::consts::PI).sin();
                    let wave = (t * cycles * std::f32::consts::TAU).sin();
                    let base = end_x * (t * t * (3.0 - 2.0 * t));
                    base + amp_x * env * wave
                }
            }
        }
    }

    pub fn center_dx_dz(&self, z: f32) -> f32 {
        match self.curve {
            CurveShape::Straight => 0.0,
            CurveShape::SingleSweep { end_x } => {
                let z_start = -1.2_f32;
                let z_end = self.head_pin_z + 0.8;
                if z >= z_start || z <= z_end {
                    0.0
                } else {
                    let len = (z_start - z_end).max(0.1);
                    let t = ((z_start - z) / len).clamp(0.0, 1.0);
                    let ds_dt = 6.0 * t * (1.0 - t);
                    end_x * ds_dt * (-1.0 / len)
                }
            }
            CurveShape::Dogleg { bend_z, end_x } => {
                let z_end = self.head_pin_z + 1.0;
                if z >= bend_z || z <= z_end {
                    0.0
                } else {
                    let len = (bend_z - z_end).max(0.1);
                    let t = ((bend_z - z) / len).clamp(0.0, 1.0);
                    let ds_dt = 6.0 * t * (1.0 - t);
                    end_x * ds_dt * (-1.0 / len)
                }
            }
            CurveShape::SCurve {
                amp_x,
                cycles,
                end_x,
            } => {
                let z_start = -1.2_f32;
                let z_end = self.head_pin_z + 1.2;
                if z >= z_start || z <= z_end {
                    0.0
                } else {
                    let len = (z_start - z_end).max(0.1);
                    let t = ((z_start - z) / len).clamp(0.0, 1.0);
                    let env = (t * std::f32::consts::PI).sin();
                    let denv_dt = std::f32::consts::PI * (t * std::f32::consts::PI).cos();
                    let k = cycles * std::f32::consts::TAU;
                    let wave = (t * k).sin();
                    let dwave_dt = k * (t * k).cos();
                    let ds_dt = 6.0 * t * (1.0 - t);
                    let dx_dt = end_x * ds_dt + amp_x * (denv_dt * wave + env * dwave_dt);
                    dx_dt * (-1.0 / len)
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
    /// Wide sliding barrier gate sweeping laterally across the lane!
    SlidingGate,
    /// Circular bumper orbiting around `(offset_x, z)` at radius `move_amp`!
    OrbitBumper,
    /// Bouncy spring launch pad popping the ball upward!
    SpringPad,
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
    pub fn world_pos_xz(&self, layout: &LaneLayout, elapsed: f32) -> (f32, f32) {
        match self.kind {
            HazardKind::OrbitBumper => {
                let a = elapsed * self.move_speed + self.move_phase;
                let z = self.z + a.sin() * self.move_amp;
                let x = layout.center_x(z) + self.offset_x + a.cos() * self.move_amp;
                (x, z)
            }
            _ => {
                let dynamic = if self.move_amp > 0.0 {
                    (elapsed * self.move_speed + self.move_phase).sin() * self.move_amp
                } else {
                    0.0
                };
                (layout.center_x(self.z) + self.offset_x + dynamic, self.z)
            }
        }
    }

    pub fn world_vel_xz(&self, elapsed: f32) -> (f32, f32) {
        match self.kind {
            HazardKind::OrbitBumper => {
                let a = elapsed * self.move_speed + self.move_phase;
                (
                    -a.sin() * self.move_amp * self.move_speed,
                    a.cos() * self.move_amp * self.move_speed,
                )
            }
            _ => {
                if self.move_amp > 0.0 {
                    (
                        (elapsed * self.move_speed + self.move_phase).cos()
                            * self.move_amp
                            * self.move_speed,
                        0.0,
                    )
                } else {
                    (0.0, 0.0)
                }
            }
        }
    }

    pub fn world_x(&self, layout: &LaneLayout, elapsed: f32) -> f32 {
        self.world_pos_xz(layout, elapsed).0
    }
}
