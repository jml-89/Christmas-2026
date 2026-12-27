use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::balls::BallKind;
use crate::sim::{BALL_RADIUS, ElfKind, GUTTER_CENTER_X, LANE_HALF_WIDTH, PIT_HALF_WIDTH};
use crate::stages::{
    CrossSection, LaneLayout, LaneRamp, MogulBump, OVERKILL_MAX_LEVEL, RailSegment, StageId, SurfaceZone,
    SurfaceZoneKind, TrackGap,
};

const SNOW_WHITE: [f32; 3] = [0.92, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.76, 0.87, 0.98];
const DEEP_SNOW: [f32; 3] = [0.96, 0.98, 1.0];
const BLACK_ICE: [f32; 3] = [0.16, 0.44, 0.68];
const BLACK_ICE_SHEEN: [f32; 3] = [0.24, 0.58, 0.84];
const WOOD_LIGHT: [f32; 3] = [0.84, 0.63, 0.38];
const WOOD_MID: [f32; 3] = [0.74, 0.52, 0.30];
const WOOD_DRY: [f32; 3] = [0.90, 0.72, 0.46];
const WOOD_DARK: [f32; 3] = [0.28, 0.16, 0.09];
const GINGER_LIGHT: [f32; 3] = [0.74, 0.44, 0.24];
const GINGER_DARK: [f32; 3] = [0.56, 0.31, 0.16];
const FROSTING: [f32; 3] = [0.98, 0.94, 0.96];
const GUTTER_DARK: [f32; 3] = [0.12, 0.15, 0.24];
const CANDY_RED: [f32; 3] = [0.92, 0.17, 0.24];
const CANDY_WHITE: [f32; 3] = [0.98, 0.98, 0.99];
const CANDY_PINK: [f32; 3] = [0.98, 0.42, 0.68];
const MINT_LIGHT: [f32; 3] = [0.68, 0.95, 0.84];
const MINT_MID: [f32; 3] = [0.50, 0.86, 0.74];
const PINE_DARK: [f32; 3] = [0.10, 0.38, 0.23];
const PINE_MID: [f32; 3] = [0.16, 0.50, 0.30];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const GOLD_BRIGHT: [f32; 3] = [1.0, 0.90, 0.38];
const WARN_AMBER: [f32; 3] = [1.0, 0.74, 0.10];
const WARN_DARK: [f32; 3] = [0.16, 0.14, 0.22];
const ROYAL_PURPLE: [f32; 3] = [0.42, 0.16, 0.64];
const ROYAL_BLUE: [f32; 3] = [0.14, 0.24, 0.52];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const ROSY: [f32; 3] = [0.94, 0.44, 0.46];
const DARK_BOOT: [f32; 3] = [0.16, 0.12, 0.10];
const ICE_PALE: [f32; 3] = [0.72, 0.91, 1.0];
const ICE_MID: [f32; 3] = [0.52, 0.80, 0.96];
const ICE_DEEP: [f32; 3] = [0.22, 0.46, 0.78];
const CRYSTAL_GLOW: [f32; 3] = [0.42, 0.94, 1.0];
const ELECTRIC_BLUE: [f32; 3] = [0.18, 0.68, 0.98];
const SPRING_EMERALD: [f32; 3] = [0.16, 0.92, 0.56];
const VOID_BLACK: [f32; 3] = [0.05, 0.03, 0.10];
const VOID_GLOW: [f32; 3] = [0.70, 0.42, 1.0];

pub struct StageSceneMeshes {
    pub world: MeshData,
    /// The lane surface in pieces, each with the point it tumbles about, for a stage whose lane
    /// can break (empty everywhere else: the lane is then part of `world`).
    pub chunks: Vec<(MeshData, Vec3)>,
    pub lights: MeshData,
    pub aurora: MeshData,
    pub rails: MeshData,
    pub seesaw: Option<MeshData>,
}

pub struct ElfMeshSet {
    pub body: MeshData,
    pub left_arm: MeshData,
    pub right_arm: MeshData,
}

pub struct AimGuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub target_outer: MeshData,
    pub target_inner: MeshData,
    pub miss_outer: MeshData,
    pub miss_inner: MeshData,
}

pub const LEFT_SHOULDER: Vec3 = Vec3::new(-0.115, 0.40, 0.01);
pub const RIGHT_SHOULDER: Vec3 = Vec3::new(0.115, 0.40, 0.01);

/// Colours and set dressing of one stage.
struct StageLook {
    lane_a: [f32; 3],
    lane_b: [f32; 3],
    lane_dry: [f32; 3],
    trim: [f32; 3],
    snow_a: [f32; 3],
    snow_b: [f32; 3],
    decor: DecorStyle,
    /// Checkerboard laid over the pin deck (the Citadel's red carpet, the stadiums' centre court).
    deck_carpet: Option<([f32; 3], [f32; 3])>,
    lights: ([f32; 3], [f32; 3]),
    aurora: ([f32; 3], [f32; 3], f32),
}

fn stage_look(stage: StageId) -> StageLook {
    match stage {
        StageId::WorkshopKickoff => StageLook {
            lane_a: WOOD_LIGHT,
            lane_b: WOOD_MID,
            lane_dry: WOOD_DRY,
            trim: WOOD_DARK,
            snow_a: SNOW_WHITE,
            snow_b: SNOW_BLUE,
            decor: DecorStyle::Workshop,
            deck_carpet: None,
            lights: ([1.0, 0.82, 0.32], [0.98, 0.28, 0.28]),
            aurora: ([0.98, 0.56, 0.24], [0.24, 0.92, 0.64], 5.8),
        },
        StageId::GingerbreadPinball => StageLook {
            lane_a: GINGER_LIGHT,
            lane_b: GINGER_DARK,
            lane_dry: [0.82, 0.54, 0.30],
            trim: FROSTING,
            snow_a: [0.95, 0.88, 0.94],
            snow_b: [0.82, 0.72, 0.88],
            decor: DecorStyle::Gingerbread,
            deck_carpet: None,
            lights: ([1.0, 0.42, 0.76], [0.32, 0.96, 0.82]),
            aurora: ([1.0, 0.38, 0.72], [0.46, 0.32, 1.0], 5.6),
        },
        StageId::FrostyTwinSplit => StageLook {
            lane_a: ICE_PALE,
            lane_b: ICE_MID,
            lane_dry: [0.84, 0.96, 1.0],
            trim: ICE_DEEP,
            snow_a: [0.64, 0.78, 0.94],
            snow_b: [0.24, 0.38, 0.62],
            decor: DecorStyle::Glacier,
            deck_carpet: None,
            lights: (CRYSTAL_GLOW, [0.76, 0.42, 1.0]),
            aurora: ([0.24, 0.96, 0.96], [0.68, 0.34, 1.0], 5.6),
        },
        StageId::CandyLaunchCarnival => StageLook {
            lane_a: MINT_LIGHT,
            lane_b: MINT_MID,
            lane_dry: [0.84, 0.98, 0.92],
            trim: CANDY_RED,
            snow_a: [0.54, 0.70, 0.78],
            snow_b: [0.18, 0.30, 0.42],
            decor: DecorStyle::Carnival,
            deck_carpet: None,
            lights: (CANDY_PINK, GOLD),
            aurora: ([1.0, 0.44, 0.72], [0.34, 0.96, 0.78], 5.6),
        },
        StageId::AvalancheAlpine => StageLook {
            lane_a: [0.86, 0.93, 0.99],
            lane_b: [0.74, 0.86, 0.97],
            lane_dry: [0.92, 0.96, 1.0],
            trim: [0.24, 0.44, 0.76],
            snow_a: [0.68, 0.78, 0.92],
            snow_b: [0.24, 0.34, 0.56],
            decor: DecorStyle::Alpine,
            deck_carpet: None,
            lights: ([1.0, 0.76, 0.36], [0.44, 0.82, 1.0]),
            aurora: ([1.0, 0.62, 0.34], [0.42, 0.78, 1.0], 6.4),
        },
        StageId::KingpinCitadel => StageLook {
            lane_a: [0.24, 0.34, 0.62],
            lane_b: [0.18, 0.26, 0.50],
            lane_dry: [0.32, 0.42, 0.72],
            trim: GOLD,
            snow_a: [0.34, 0.40, 0.62],
            snow_b: [0.14, 0.18, 0.34],
            decor: DecorStyle::Citadel,
            deck_carpet: Some(([0.76, 0.14, 0.22], [0.66, 0.12, 0.20])),
            lights: (GOLD_BRIGHT, [0.72, 0.42, 1.0]),
            aurora: ([1.0, 0.82, 0.28], [0.64, 0.32, 1.0], 6.8),
        },
        StageId::JumboJamboree => StageLook {
            lane_a: [0.56, 0.40, 0.86],
            lane_b: [0.46, 0.32, 0.76],
            lane_dry: [0.66, 0.52, 0.94],
            trim: GOLD,
            snow_a: [0.50, 0.44, 0.74],
            snow_b: [0.20, 0.16, 0.38],
            decor: DecorStyle::Stadium,
            deck_carpet: Some(([0.98, 0.80, 0.30], [0.90, 0.66, 0.20])),
            lights: (GOLD_BRIGHT, CANDY_PINK),
            aurora: ([1.0, 0.50, 0.86], [0.40, 0.70, 1.0], 7.4),
        },
        StageId::TinselTwister => StageLook {
            lane_a: [0.70, 0.90, 0.80],
            lane_b: [0.56, 0.80, 0.70],
            lane_dry: [0.82, 0.96, 0.88],
            trim: [0.80, 0.84, 0.90],
            snow_a: [0.50, 0.74, 0.70],
            snow_b: [0.12, 0.32, 0.32],
            decor: DecorStyle::Glacier,
            deck_carpet: Some(([0.20, 0.62, 0.42], [0.16, 0.52, 0.36])),
            lights: ([0.90, 0.95, 1.0], [0.30, 0.96, 0.60]),
            aurora: ([0.40, 1.0, 0.60], [0.90, 0.95, 0.40], 7.4),
        },
        StageId::ElfpocalypseArena => StageLook {
            lane_a: [0.44, 0.30, 0.26],
            lane_b: [0.36, 0.24, 0.22],
            lane_dry: [0.54, 0.38, 0.30],
            trim: CANDY_RED,
            snow_a: [0.74, 0.62, 0.58],
            snow_b: [0.34, 0.20, 0.20],
            decor: DecorStyle::Stadium,
            deck_carpet: Some(([0.88, 0.84, 0.76], [0.20, 0.18, 0.20])),
            lights: ([1.0, 0.36, 0.20], GOLD_BRIGHT),
            aurora: ([1.0, 0.36, 0.20], [1.0, 0.78, 0.24], 8.2),
        },
        StageId::ColossusColiseum => StageLook {
            lane_a: [0.34, 0.16, 0.30],
            lane_b: [0.26, 0.12, 0.24],
            lane_dry: [0.44, 0.22, 0.38],
            trim: GOLD,
            snow_a: [0.50, 0.36, 0.52],
            snow_b: [0.20, 0.10, 0.22],
            decor: DecorStyle::Citadel,
            deck_carpet: Some(([0.70, 0.10, 0.16], [0.14, 0.10, 0.14])),
            lights: (GOLD_BRIGHT, [1.0, 0.30, 0.36]),
            aurora: ([1.0, 0.76, 0.24], [1.0, 0.24, 0.40], 9.0),
        },
        StageId::Overkill(level) => {
            // Arcade neon that goes from cool to red alert as the levels climb.
            let heat = (level.clamp(1, OVERKILL_MAX_LEVEL) as f32 - 1.0) / (OVERKILL_MAX_LEVEL as f32 - 1.0);
            let mix = |cool: [f32; 3], hot: [f32; 3]| {
                [
                    cool[0] + (hot[0] - cool[0]) * heat,
                    cool[1] + (hot[1] - cool[1]) * heat,
                    cool[2] + (hot[2] - cool[2]) * heat,
                ]
            };
            StageLook {
                lane_a: mix([0.14, 0.18, 0.36], [0.34, 0.12, 0.14]),
                lane_b: mix([0.10, 0.13, 0.28], [0.26, 0.09, 0.11]),
                lane_dry: mix([0.20, 0.26, 0.48], [0.44, 0.16, 0.16]),
                trim: mix([0.20, 0.90, 1.0], [1.0, 0.30, 0.16]),
                snow_a: mix([0.36, 0.42, 0.66], [0.60, 0.34, 0.32]),
                snow_b: mix([0.10, 0.12, 0.26], [0.26, 0.08, 0.10]),
                decor: DecorStyle::Stadium,
                deck_carpet: Some((
                    mix([0.20, 0.82, 0.92], [1.0, 0.62, 0.16]),
                    mix([0.08, 0.10, 0.22], [0.20, 0.06, 0.08]),
                )),
                lights: (
                    mix([0.30, 0.95, 1.0], [1.0, 0.80, 0.20]),
                    mix([1.0, 0.36, 0.86], [1.0, 0.24, 0.20]),
                ),
                aurora: (
                    mix([0.30, 0.90, 1.0], [1.0, 0.50, 0.16]),
                    mix([0.90, 0.36, 1.0], [1.0, 0.16, 0.24]),
                    8.0 + 3.0 * heat,
                ),
            }
        }
    }
}

pub fn build_stage_scene(stage: StageId) -> StageSceneMeshes {
    let layout = stage.layout();
    let oil_z = stage.oil_profile().oil_end_z;
    let moguls = stage.moguls();
    let gaps = stage.gaps();
    let surface_zones = stage.surface_zones();
    let ramps = stage.ramps();
    let rail_segments = stage.rail_segments();
    let look = stage_look(stage);
    // Only the Overkill lane is ever broken, so only it is built in pieces.
    let breakable = stage.overkill_level().is_some();
    let (world, chunks) = build_lane_world(&layout, &moguls, &gaps, &surface_zones, &ramps, oil_z, &look, breakable);

    StageSceneMeshes {
        world,
        chunks,
        lights: build_string_lights(&layout, &gaps, look.lights.0, look.lights.1),
        aurora: build_tapered_aurora(look.aurora.0, look.aurora.1, look.aurora.2),
        rails: build_tactical_rails_mesh(&layout, &moguls, &rail_segments),
        seesaw: build_seesaw_mesh(&layout),
    }
}

#[derive(Clone, Copy)]
enum DecorStyle {
    Workshop,
    Gingerbread,
    Glacier,
    Carnival,
    Alpine,
    Citadel,
    /// Floodlight towers around a flared stadium deck.
    Stadium,
}

/// Slices of lane per breakable chunk.
const CHUNK_SLICES: usize = 4;

#[allow(clippy::too_many_arguments)]
fn build_lane_world(
    layout: &LaneLayout,
    moguls: &[MogulBump],
    gaps: &[TrackGap],
    surface_zones: &[SurfaceZone],
    ramps: &[LaneRamp],
    oil_z: f32,
    look: &StageLook,
    breakable: bool,
) -> (MeshData, Vec<(MeshData, Vec3)>) {
    let StageLook {
        lane_a,
        lane_b,
        lane_dry,
        trim,
        snow_a,
        snow_b,
        decor,
        deck_carpet,
        ..
    } = *look;
    let mut world = MeshBuilder::new();
    let mut chunks: Vec<(MeshData, Vec3)> = Vec::new();
    let mut chunk = MeshBuilder::new();
    let pit_hw = layout.deck_half_width() + (PIT_HALF_WIDTH - LANE_HALF_WIDTH);
    let mb = &mut world;

    // Wide surrounding winter valley far below (extra deep on sky-track SMB courses!)
    let valley_y = layout.yonder_floor_y() - 0.04;
    mb.add_box(
        Vec3::new(0.0, valley_y - 0.16, -15.0),
        Vec3::new(56.0, 0.30, 62.0),
        snow_b,
    );
    mb.add_box(
        Vec3::new(0.0, valley_y - 0.02, -16.0),
        Vec3::new(30.0, 0.06, 52.0),
        snow_a,
    );

    // High-resolution segmented lane surface supporting curves, width pinches,
    // half-pipes, convex ridges, banked tilts, chasms, center voids, black ice & deep snow!
    let z_start = 1.65_f32;
    let z_end = layout.deck_end_z;
    let z_steps = 64usize;
    let x_strips = if layout.deck_flare.is_some() { 22usize } else { 14 };
    let deck_thickness = if layout.sky_edges { 0.24 } else { 0.14 };

    // Foul line stripe at z = 0.0 (it goes down with the first chunk of a breakable lane)
    let fy = layout.base_elevation(0.0).0 + 0.009;
    let foul_line_target = if breakable { &mut chunk } else { &mut *mb };
    foul_line_target.add_box(
        Vec3::new(0.0, fy, 0.0),
        Vec3::new(LANE_HALF_WIDTH * 2.0, 0.012, 0.08),
        CANDY_RED,
    );

    for iz in 0..z_steps {
        // A breakable lane is built in separate pieces; any other lane goes straight into the world.
        if breakable && iz > 0 && iz % CHUNK_SLICES == 0 {
            let z_piece = z_start + (z_end - z_start) * ((iz as f32 - CHUNK_SLICES as f32 * 0.5) / z_steps as f32);
            let pivot = Vec3::new(layout.center_x(z_piece), layout.base_elevation(z_piece).0, z_piece);
            chunks.push((std::mem::take(&mut chunk).build(), pivot));
        }
        let mb = if breakable { &mut chunk } else { &mut *mb };

        let t0 = iz as f32 / z_steps as f32;
        let t1 = (iz + 1) as f32 / z_steps as f32;
        let z0 = z_start + (z_end - z_start) * t0;
        let z1 = z_start + (z_end - z_start) * t1;
        let z_mid = 0.5 * (z0 + z1);

        // Skip the live seesaw Z-band (rendered as its own animated rocking mesh!)
        if layout.is_in_seesaw_band(z_mid) {
            continue;
        }

        // Skip full chasm slices completely!
        let in_full_chasm = gaps.iter().any(|g| match *g {
            TrackGap::FullChasm { z_start, z_end } => z_mid < z_start && z_mid > z_end,
            _ => false,
        });
        if in_full_chasm {
            continue;
        }

        let cx0 = layout.center_x(z0);
        let cx1 = layout.center_x(z1);
        let hw0 = layout.half_width_at(z0);
        let hw1 = layout.half_width_at(z1);
        let hw_mid = 0.5 * (hw0 + hw1);

        let is_dry = z_mid < oil_z;
        let is_deck = z_mid < layout.head_pin_z + 0.55;

        // Check if this slice is right at a chasm brink for high-visibility caution striping!
        let near_chasm_brink = gaps.iter().any(|g| match *g {
            TrackGap::FullChasm { z_start, z_end } => (z_mid - z_start).abs() < 0.32 || (z_mid - z_end).abs() < 0.32,
            _ => false,
        });

        for ix in 0..x_strips {
            let u0 = -1.0 + 2.0 * (ix as f32 / x_strips as f32);
            let u1 = -1.0 + 2.0 * ((ix + 1) as f32 / x_strips as f32);
            let u_mid = 0.5 * (u0 + u1);
            let local_x_mid = u_mid * hw_mid;

            // Skip CenterVoid cells to sculpt genuine Twin Sky-Bridges!
            if gaps.iter().any(|g| g.contains(local_x_mid, z_mid)) {
                continue;
            }

            let x00 = cx0 + u0 * hw0;
            let x10 = cx0 + u1 * hw0;
            let x01 = cx1 + u0 * hw1;
            let x11 = cx1 + u1 * hw1;

            let mut y00 = layout.sample_surface_at(x00, z0, moguls, 0.0).0;
            let mut y10 = layout.sample_surface_at(x10, z0, moguls, 0.0).0;
            let mut y01 = layout.sample_surface_at(x01, z1, moguls, 0.0).0;
            let mut y11 = layout.sample_surface_at(x11, z1, moguls, 0.0).0;

            let zone = surface_zones
                .iter()
                .find(|sz| sz.contains(local_x_mid, z_mid))
                .map(|sz| sz.kind);

            // Slightly raise deep snowdrifts visually so players can spot them from afar!
            if zone == Some(SurfaceZoneKind::DeepSnow) {
                y00 += 0.025;
                y10 += 0.025;
                y01 += 0.025;
                y11 += 0.025;
            }

            // Detect inner bridge rim next to a CenterVoid for gold/amber cliff stripes
            let adj_void = gaps.iter().any(|g| match *g {
                TrackGap::CenterVoid {
                    z_start,
                    z_end,
                    half_width,
                } => {
                    z_mid < z_start
                        && z_mid > z_end
                        && (local_x_mid.abs() - half_width).abs() < (hw_mid / x_strips as f32) * 1.4
                }
                _ => false,
            });
            let is_outer_strip = ix == 0 || ix + 1 == x_strips;

            let mut col = if near_chasm_brink {
                if ix % 2 == 0 { WARN_AMBER } else { WARN_DARK }
            } else if layout.sky_edges && (is_outer_strip || adj_void) && !is_deck {
                // Classic Super Monkey Ball yellow/dark cliff-edge warning checkerboard!
                if (ix + iz) % 2 == 0 { WARN_AMBER } else { trim }
            } else if zone == Some(SurfaceZoneKind::BlackIce) {
                if (ix + iz) % 2 == 0 { BLACK_ICE } else { BLACK_ICE_SHEEN }
            } else if zone == Some(SurfaceZoneKind::DeepSnow) {
                if (ix + iz) % 2 == 0 { DEEP_SNOW } else { SNOW_BLUE }
            } else if is_deck
                && ix >= 2
                && ix + 2 < x_strips
                && let Some((carpet_a, carpet_b)) = deck_carpet
            {
                if (ix + iz) % 2 == 0 { carpet_a } else { carpet_b }
            } else if is_dry {
                if (ix + iz) % 2 == 0 { lane_dry } else { lane_a }
            } else if ix % 2 == 0 {
                lane_a
            } else {
                lane_b
            };

            // Highlight convex spine crest or mogul crests so slope geometry reads at a glance!
            if matches!(layout.cross_section, CrossSection::ConvexCrown { .. })
                && (ix == x_strips / 2 || ix + 1 == x_strips / 2)
                && !is_deck
                && zone.is_none()
            {
                col = SNOW_WHITE;
            }
            if !moguls.is_empty() {
                let base_y = layout.base_elevation(z_mid).0;
                let avg_y = 0.25 * (y00 + y10 + y01 + y11);
                if avg_y > base_y + 0.10 {
                    col = SNOW_WHITE;
                }
            }

            mb.push_quad(
                Vec3::new(x00, y00, z0),
                Vec3::new(x10, y10, z0),
                Vec3::new(x11, y11, z1),
                Vec3::new(x01, y01, z1),
                col,
            );

            // Inner vertical cliff wall along CenterVoid rims on Twin Bridges!
            if adj_void && layout.sky_edges {
                let rim_x0 = if u_mid > 0.0 { x00 } else { x10 };
                let rim_x1 = if u_mid > 0.0 { x01 } else { x11 };
                let rim_y0 = if u_mid > 0.0 { y00 } else { y10 };
                let rim_y1 = if u_mid > 0.0 { y01 } else { y11 };
                if u_mid > 0.0 {
                    mb.push_quad(
                        Vec3::new(rim_x0, rim_y0 - deck_thickness, z0),
                        Vec3::new(rim_x0, rim_y0, z0),
                        Vec3::new(rim_x1, rim_y1, z1),
                        Vec3::new(rim_x1, rim_y1 - deck_thickness, z1),
                        trim,
                    );
                } else {
                    mb.push_quad(
                        Vec3::new(rim_x0, rim_y0, z0),
                        Vec3::new(rim_x0, rim_y0 - deck_thickness, z0),
                        Vec3::new(rim_x1, rim_y1 - deck_thickness, z1),
                        Vec3::new(rim_x1, rim_y1, z1),
                        trim,
                    );
                }
            }
        }

        // Outer edges: Sky-track side skirts (on SMB floating stages) OR classic gutters + trim aprons!
        if layout.sky_edges {
            for side in [-1.0_f32, 1.0_f32] {
                let ex0 = cx0 + side * hw0;
                let ex1 = cx1 + side * hw1;
                let ey0 = layout.sample_surface_at(ex0, z0, moguls, 0.0).0;
                let ey1 = layout.sample_surface_at(ex1, z1, moguls, 0.0).0;
                let skirt_col = if iz % 2 == 0 { trim } else { GUTTER_DARK };
                if side > 0.0 {
                    mb.push_quad(
                        Vec3::new(ex0, ey0 - deck_thickness, z0),
                        Vec3::new(ex1, ey1 - deck_thickness, z1),
                        Vec3::new(ex1, ey1, z1),
                        Vec3::new(ex0, ey0, z0),
                        skirt_col,
                    );
                } else {
                    mb.push_quad(
                        Vec3::new(ex0, ey0, z0),
                        Vec3::new(ex1, ey1, z1),
                        Vec3::new(ex1, ey1 - deck_thickness, z1),
                        Vec3::new(ex0, ey0 - deck_thickness, z0),
                        skirt_col,
                    );
                }
            }
        } else {
            let y_g0 = layout.base_elevation(z0).0 - 0.065;
            let y_g1 = layout.base_elevation(z1).0 - 0.065;
            let y_t0 = layout.base_elevation(z0).0 + 0.035;
            let y_t1 = layout.base_elevation(z1).0 + 0.035;
            let gutter_w = GUTTER_CENTER_X + 0.16 - LANE_HALF_WIDTH;
            let curb_w = PIT_HALF_WIDTH + 0.18 - LANE_HALF_WIDTH;

            for side in [-1.0_f32, 1.0_f32] {
                let inner0 = cx0 + side * hw0;
                let inner1 = cx1 + side * hw1;
                let gut_out0 = cx0 + side * (hw0 + gutter_w);
                let gut_out1 = cx1 + side * (hw1 + gutter_w);
                let curb_out0 = cx0 + side * (hw0 + curb_w);
                let curb_out1 = cx1 + side * (hw1 + curb_w);

                if side > 0.0 {
                    mb.push_quad(
                        Vec3::new(inner0, y_g0, z0),
                        Vec3::new(gut_out0, y_g0, z0),
                        Vec3::new(gut_out1, y_g1, z1),
                        Vec3::new(inner1, y_g1, z1),
                        GUTTER_DARK,
                    );
                    mb.push_quad(
                        Vec3::new(gut_out0, y_t0, z0),
                        Vec3::new(curb_out0, y_t0, z0),
                        Vec3::new(curb_out1, y_t1, z1),
                        Vec3::new(gut_out1, y_t1, z1),
                        trim,
                    );
                } else {
                    mb.push_quad(
                        Vec3::new(gut_out0, y_g0, z0),
                        Vec3::new(inner0, y_g0, z0),
                        Vec3::new(inner1, y_g1, z1),
                        Vec3::new(gut_out1, y_g1, z1),
                        GUTTER_DARK,
                    );
                    mb.push_quad(
                        Vec3::new(curb_out0, y_t0, z0),
                        Vec3::new(gut_out0, y_t0, z0),
                        Vec3::new(gut_out1, y_t1, z1),
                        Vec3::new(curb_out1, y_t1, z1),
                        trim,
                    );
                }
            }
        }
    }

    if breakable {
        let z_piece = z_start + (z_end - z_start) * (1.0 - CHUNK_SLICES as f32 * 0.5 / z_steps as f32);
        let pivot = Vec3::new(layout.center_x(z_piece), layout.base_elevation(z_piece).0, z_piece);
        chunks.push((std::mem::take(&mut chunk).build(), pivot));
    }

    // Bake all stage Launch Ramps cleanly into the world mesh conforming to curve & elevation!
    for ramp in ramps {
        add_baked_candy_ramp(mb, layout, ramp);
    }

    // Dramatic North Pole Goal Arch behind the pin deck (as wide and as tall as the deck demands)
    let deck_x = layout.pin_deck_x();
    let deck_y = layout.deck_y();
    let arch_z = layout.deck_end_z.min(layout.head_pin_z - 2.6);
    let arch_s = (pit_hw / PIT_HALF_WIDTH).sqrt();
    for side in [-1.0_f32, 1.0_f32] {
        let pillar_x = deck_x + side * (pit_hw + 0.35);
        mb.add_cylinder(
            Vec3::new(pillar_x, deck_y - 0.1, arch_z),
            0.18 * arch_s,
            0.16 * arch_s,
            2.65 * arch_s,
            8,
            if matches!(decor, DecorStyle::Citadel) {
                GOLD
            } else {
                CANDY_RED
            },
        );
        mb.add_icosphere(
            Vec3::new(pillar_x, deck_y + 2.62 * arch_s, arch_z),
            0.22 * arch_s,
            1,
            GOLD_BRIGHT,
        );
    }
    mb.add_box(
        Vec3::new(deck_x, deck_y + 2.52 * arch_s, arch_z),
        Vec3::new((pit_hw + 0.45) * 2.0, 0.24 * arch_s, 0.26 * arch_s),
        trim,
    );

    // Support pillars under sky-tracks + side landmarks!
    for idx in 0..9usize {
        let pz = -1.5 - 3.0 * idx as f32;
        if pz < layout.deck_end_z - 1.5 {
            continue;
        }
        // Landmarks stand clear of the lane, however far a stadium deck flares out.
        let side_hw = layout.half_width_at(pz).max(LANE_HALF_WIDTH) + (PIT_HALF_WIDTH - LANE_HALF_WIDTH);
        let cx = layout.center_x(pz);
        let py = if layout.sky_edges {
            valley_y
        } else {
            layout.base_elevation(pz).0 - 0.12
        };

        // Sky-track floating support pylons (skip chasm zones!)
        if layout.sky_edges {
            let over_chasm = gaps.iter().any(|g| match *g {
                TrackGap::FullChasm { z_start, z_end } => pz < z_start + 0.3 && pz > z_end - 0.3,
                _ => false,
            });
            if !over_chasm && !layout.is_in_seesaw_band(pz) {
                let top_y = layout.base_elevation(pz).0 - deck_thickness;
                let h = (top_y - valley_y).max(0.4);
                let hw = layout.half_width_at(pz);
                for side in [-1.0_f32, 1.0_f32] {
                    mb.add_cylinder(Vec3::new(cx + side * (hw * 0.72), valley_y, pz), 0.16, 0.12, h, 6, trim);
                }
            }
        }

        for side in [-1.0_f32, 1.0_f32] {
            let px = cx + side * (side_hw + 1.55 + ((idx % 2) as f32) * 0.65);
            match decor {
                DecorStyle::Workshop => {
                    add_pine_tree(mb, Vec3::new(px, py, pz), 1.0 + (idx % 2) as f32 * 0.28);
                    let gx = cx + side * (side_hw + 0.55);
                    let gift_col = if (idx + (side > 0.0) as usize).is_multiple_of(2) {
                        CANDY_RED
                    } else {
                        GOLD
                    };
                    mb.add_box(
                        Vec3::new(gx, py + 0.24, pz + 0.5),
                        Vec3::new(0.42, 0.42, 0.42),
                        gift_col,
                    );
                }
                DecorStyle::Gingerbread => {
                    let pole_col = if idx % 2 == 0 { CANDY_RED } else { CANDY_PINK };
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.14, 0.14, 1.9, 7, pole_col);
                    mb.add_icosphere(Vec3::new(px, py + 2.02, pz), 0.24, 1, FROSTING);
                    let gx = cx + side * (side_hw + 0.55);
                    mb.add_cylinder(Vec3::new(gx, py, pz + 0.4), 0.24, 0.18, 0.34, 7, MINT_MID);
                }
                DecorStyle::Glacier => {
                    let h = 2.6 + (idx % 3) as f32 * 0.65;
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.36, 0.0, h, 5, ICE_MID);
                    mb.add_cylinder(
                        Vec3::new(px + side * 0.38, py, pz - 0.4),
                        0.24,
                        0.0,
                        h * 0.72,
                        5,
                        CRYSTAL_GLOW,
                    );
                }
                DecorStyle::Carnival => {
                    add_pine_tree(mb, Vec3::new(px + side * 0.6, py, pz), 1.45);
                    let cx_p = cx + side * (side_hw + 0.95);
                    mb.add_cylinder(Vec3::new(cx_p, py, pz), 0.14, 0.14, 3.2, 6, CANDY_WHITE);
                    mb.add_icosphere(Vec3::new(cx_p, py + 3.35, pz), 0.24, 1, CANDY_PINK);
                }
                DecorStyle::Alpine => {
                    add_pine_tree(mb, Vec3::new(px + side * 0.5, py, pz), 1.55 + (idx % 2) as f32 * 0.35);
                    let top_y = layout.base_elevation(pz).0;
                    let fx = cx + side * (layout.half_width_at(pz) + 0.32);
                    let flag_col = if idx % 2 == 0 { CANDY_RED } else { ELECTRIC_BLUE };
                    mb.add_cylinder(Vec3::new(fx, top_y - 0.08, pz), 0.032, 0.032, 1.15, 5, CANDY_WHITE);
                    mb.add_box(
                        Vec3::new(fx + side * 0.20, top_y + 0.96, pz),
                        Vec3::new(0.38, 0.24, 0.04),
                        flag_col,
                    );
                }
                DecorStyle::Citadel => {
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.28, 0.22, 4.4, 6, ROYAL_BLUE);
                    mb.add_cylinder(Vec3::new(px, py + 4.4, pz), 0.32, 0.28, 0.22, 6, GOLD);
                    mb.add_icosphere(Vec3::new(px, py + 4.78, pz), 0.22, 0, GOLD_BRIGHT);
                }
                DecorStyle::Stadium => {
                    // Floodlight tower: a tall mast, a banner, and a bank of six lamps leaning over the lane.
                    let top = layout.base_elevation(pz).0.max(deck_y) + 5.4 + (idx % 2) as f32 * 0.9;
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.20, 0.12, top - py, 6, WARN_DARK);
                    mb.add_box(
                        Vec3::new(px - side * 0.30, top + 0.10, pz),
                        Vec3::new(0.95, 0.62, 0.20),
                        trim,
                    );
                    for lamp in 0..6 {
                        let lx = px - side * (0.02 + 0.28 * (lamp % 3) as f32);
                        let ly = top - 0.05 + 0.30 * (lamp / 3) as f32;
                        mb.add_icosphere(Vec3::new(lx, ly, pz + 0.14), 0.11, 0, GOLD_BRIGHT);
                    }
                    mb.add_box(
                        Vec3::new(px, py + (top - py) * 0.45, pz),
                        Vec3::new(0.08, 1.5, 0.9),
                        if idx % 2 == 0 { trim } else { CANDY_WHITE },
                    );
                }
            }
        }
    }

    // Background snowy mountain silhouettes far beyond the pin deck
    for (mx, mz, rad, h) in [
        (-9.5_f32, layout.deck_end_z - 12.5, 5.5_f32, 7.6_f32),
        (0.0_f32, layout.deck_end_z - 15.5, 6.8_f32, 9.2_f32),
        (9.5_f32, layout.deck_end_z - 12.0, 5.8_f32, 7.8_f32),
    ] {
        mb.add_cylinder(Vec3::new(mx, valley_y, mz), rad, 0.0, h, 5, [0.22, 0.32, 0.50]);
        mb.add_cylinder(
            Vec3::new(mx, valley_y + h * 0.62, mz),
            rad * 0.39,
            0.0,
            h * 0.39,
            5,
            SNOW_WHITE,
        );
    }

    (world.build(), chunks)
}

fn add_baked_candy_ramp(mb: &mut MeshBuilder, layout: &LaneLayout, ramp: &LaneRamp) {
    let segs = 10usize;
    let len = ramp.length();
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let z0 = ramp.z_start - t0 * len;
        let z1 = ramp.z_start - t1 * len;
        let cx0 = layout.center_x(z0) + ramp.offset_x;
        let cx1 = layout.center_x(z1) + ramp.offset_x;
        let by0 = layout.base_elevation(z0).0;
        let by1 = layout.base_elevation(z1).0;
        let y0 = by0 + ramp.height * t0 * t0;
        let y1 = by1 + ramp.height * t1 * t1;
        let hw = ramp.half_width;
        let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };

        mb.push_quad(
            Vec3::new(cx0 - hw, y0, z0),
            Vec3::new(cx0 + hw, y0, z0),
            Vec3::new(cx1 + hw, y1, z1),
            Vec3::new(cx1 - hw, y1, z1),
            col,
        );
        mb.push_quad(
            Vec3::new(cx1 - hw, by1, z1),
            Vec3::new(cx0 - hw, by0, z0),
            Vec3::new(cx0 - hw, y0, z0),
            Vec3::new(cx1 - hw, y1, z1),
            CANDY_PINK,
        );
        mb.push_quad(
            Vec3::new(cx0 + hw, by0, z0),
            Vec3::new(cx1 + hw, by1, z1),
            Vec3::new(cx1 + hw, y1, z1),
            Vec3::new(cx0 + hw, y0, z0),
            CANDY_PINK,
        );
    }
    // Lip chevron back face
    let cx_e = layout.center_x(ramp.z_end) + ramp.offset_x;
    let by_e = layout.base_elevation(ramp.z_end).0;
    let hw = ramp.half_width;
    mb.push_quad(
        Vec3::new(cx_e + hw, by_e, ramp.z_end),
        Vec3::new(cx_e - hw, by_e, ramp.z_end),
        Vec3::new(cx_e - hw, by_e + ramp.height, ramp.z_end),
        Vec3::new(cx_e + hw, by_e + ramp.height, ramp.z_end),
        GOLD_BRIGHT,
    );
}

/// Separate dynamic rocking Seesaw deck mesh built around local pivot `(0, 0, 0)`!
fn build_seesaw_mesh(layout: &LaneLayout) -> Option<MeshData> {
    let CrossSection::Seesaw { z_start, z_end, .. } = layout.cross_section else {
        return None;
    };
    let mut mb = MeshBuilder::new();
    let len = (z_start - z_end).abs();
    let half_len = len * 0.5;
    let hw = layout.half_width_at(0.5 * (z_start + z_end));
    let segs_z = 8usize;
    let strips_x = 8usize;

    for iz in 0..segs_z {
        let z0 = half_len - len * (iz as f32 / segs_z as f32);
        let z1 = half_len - len * ((iz + 1) as f32 / segs_z as f32);
        for ix in 0..strips_x {
            let x0 = -hw + 2.0 * hw * (ix as f32 / strips_x as f32);
            let x1 = -hw + 2.0 * hw * ((ix + 1) as f32 / strips_x as f32);
            let is_edge = ix == 0 || ix + 1 == strips_x;
            let is_spine = ix == strips_x / 2 || ix + 1 == strips_x / 2;
            let col = if is_edge {
                if iz % 2 == 0 { WARN_AMBER } else { CANDY_RED }
            } else if is_spine {
                GOLD_BRIGHT
            } else if (ix + iz) % 2 == 0 {
                MINT_LIGHT
            } else {
                CANDY_WHITE
            };
            mb.push_quad(
                Vec3::new(x0, 0.0, z0),
                Vec3::new(x1, 0.0, z0),
                Vec3::new(x1, 0.0, z1),
                Vec3::new(x0, 0.0, z1),
                col,
            );
        }
    }

    // Thick underside slab & golden central seesaw pivot axle!
    mb.add_box(Vec3::new(0.0, -0.10, 0.0), Vec3::new(hw * 2.0, 0.18, len), CANDY_RED);
    mb.add_box(
        Vec3::new(0.0, -0.22, 0.0),
        Vec3::new(0.18, 0.14, len + 0.16),
        GOLD_BRIGHT,
    );

    Some(mb.build())
}

/// Tactical partial candy-cane bumper rails built ONLY along each stage's `RailSegment`s!
pub fn build_tactical_rails_mesh(layout: &LaneLayout, moguls: &[MogulBump], segments: &[RailSegment]) -> MeshData {
    let mut mb = MeshBuilder::new();
    for seg in segments {
        let segs = 12usize;
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let z0 = seg.z_start + (seg.z_end - seg.z_start) * t0;
            let z1 = seg.z_start + (seg.z_end - seg.z_start) * t1;
            let cx0 = layout.center_x(z0);
            let cx1 = layout.center_x(z1);
            let hw0 = layout.half_width_at(z0);
            let hw1 = layout.half_width_at(z1);
            let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };

            let sides: &[f32] = match seg.side {
                -1 => &[-1.0],
                1 => &[1.0],
                _ => &[-1.0, 1.0],
            };
            for &side in sides {
                let rx0 = cx0 + side * (hw0 + 0.055);
                let rx1 = cx1 + side * (hw1 + 0.055);
                let y0 = layout.sample_surface_at(rx0, z0, moguls, 0.0).0 + 0.11;
                let y1 = layout.sample_surface_at(rx1, z1, moguls, 0.0).0 + 0.11;

                let p0 = Vec3::new(rx0, y0, z0);
                let p1 = Vec3::new(rx1, y1, z1);
                let mid = 0.5 * (p0 + p1);
                let diff = p1 - p0;
                let len = diff.length().max(0.05);
                let yaw = diff.x.atan2(diff.z);
                let pitch = (-diff.y).atan2((diff.x * diff.x + diff.z * diff.z).sqrt().max(1e-4));
                let xform = Mat4::from_translation(mid) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(pitch);
                mb.add_box_transformed(xform, Vec3::new(0.11, 0.20, len + 0.03), col);
            }
        }
    }
    mb.build()
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    mb.add_cylinder(base, 0.12 * scale, 0.09 * scale, 0.55 * scale, 5, WOOD_DARK);
    mb.add_cylinder(
        base + Vec3::new(0.0, 0.45 * scale, 0.0),
        0.72 * scale,
        0.0,
        1.15 * scale,
        6,
        PINE_DARK,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.05 * scale, 0.0),
        0.56 * scale,
        0.0,
        0.98 * scale,
        6,
        PINE_MID,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.58 * scale, 0.0),
        0.36 * scale,
        0.0,
        0.72 * scale,
        6,
        SNOW_WHITE,
    );
}

fn build_string_lights(layout: &LaneLayout, gaps: &[TrackGap], col_a: [f32; 3], col_b: [f32; 3]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let count = 13;
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        let z = 0.4 + (layout.deck_end_z - 0.4) * t;
        let in_chasm = gaps.iter().any(|g| match *g {
            TrackGap::FullChasm { z_start, z_end } => z < z_start && z > z_end,
            _ => false,
        });
        if in_chasm || layout.is_in_seesaw_band(z) {
            continue;
        }
        let cx = layout.center_x(z);
        let hw = layout.half_width_at(z);
        let y = layout.base_elevation(z).0 + 0.16;
        let col = if i % 2 == 0 { col_a } else { col_b };
        let offset = if layout.sky_edges {
            hw + 0.08
        } else {
            hw + (PIT_HALF_WIDTH - LANE_HALF_WIDTH) + 0.14
        };
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(cx + side * offset, y, z), 0.062, 0, col);
        }
    }
    mb.build()
}

fn build_tapered_aurora(col_a: [f32; 3], col_b: [f32; 3], height: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 16;
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let x0 = -16.0 + 32.0 * t0;
        let x1 = -16.0 + 32.0 * t1;
        let z0 = -29.0 + (t0 * TAU).sin() * 3.0;
        let z1 = -29.0 + (t1 * TAU).sin() * 3.0;
        let taper0 = (t0 * std::f32::consts::PI).sin();
        let taper1 = (t1 * std::f32::consts::PI).sin();
        let y0 = height + (t0 * TAU * 1.5).cos() * 0.9;
        let y1 = height + (t1 * TAU * 1.5).cos() * 0.9;
        let h0 = 2.8 * taper0;
        let h1 = 2.8 * taper1;
        let mix = 0.5 * (t0 + t1);
        let col = [
            col_a[0] * (1.0 - mix) + col_b[0] * mix,
            col_a[1] * (1.0 - mix) + col_b[1] * mix,
            col_a[2] * (1.0 - mix) + col_b[2] * mix,
        ];
        mb.push_quad(
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1 + h1, z1),
            Vec3::new(x0, y0 + h0, z0),
            col,
        );
    }
    mb.build()
}

/// Build one of the 6 visually unmistakable Special Workshop Balls (normalized to `BALL_RADIUS` so runtime scaling works cleanly!).
pub fn build_ball_mesh(kind: BallKind) -> MeshData {
    let mut mb = MeshBuilder::new();
    match kind {
        BallKind::TripleSplit => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                let band = dir.y.abs() < 0.22 || dir.x.abs() < 0.16;
                if band {
                    CANDY_WHITE
                } else if dir.x * dir.z >= 0.0 {
                    ELECTRIC_BLUE
                } else {
                    [0.10, 0.36, 0.88]
                }
            });
            for i in 0..3 {
                let a = (i as f32 / 3.0) * TAU;
                mb.add_icosphere(
                    Vec3::new(a.cos() * BALL_RADIUS * 0.95, 0.0, a.sin() * BALL_RADIUS * 0.95),
                    0.042,
                    0,
                    CRYSTAL_GLOW,
                );
            }
        }
        BallKind::Avalanche => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                if (dir.x * 3.0 + dir.y * 2.0 + dir.z * 3.0).sin() > 0.25 {
                    SNOW_WHITE
                } else {
                    ICE_PALE
                }
            });
            for dir in [
                Vec3::new(1.0, 0.3, 0.2),
                Vec3::new(-0.9, -0.2, 0.4),
                Vec3::new(0.2, 0.9, -0.3),
                Vec3::new(-0.3, -0.8, -0.5),
            ] {
                mb.add_icosphere(dir.normalize() * (BALL_RADIUS * 0.86), 0.048, 0, CANDY_WHITE);
            }
        }
        BallKind::CrackerBomb => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                let stripe = ((dir.x.atan2(dir.z) * 4.0).sin()) > 0.0;
                if dir.y.abs() < 0.20 {
                    GOLD_BRIGHT
                } else if stripe {
                    CANDY_RED
                } else {
                    [0.16, 0.14, 0.20]
                }
            });
            mb.add_cylinder(Vec3::new(0.0, BALL_RADIUS * 0.88, 0.0), 0.055, 0.045, 0.045, 6, GOLD);
            mb.add_icosphere(Vec3::new(0.0, BALL_RADIUS * 1.24, 0.0), 0.045, 0, [1.0, 0.72, 0.16]);
        }
        BallKind::StarPinball => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                if dir.y.abs() > 0.58 || dir.x.abs() > 0.75 {
                    GOLD_BRIGHT
                } else {
                    [0.94, 0.62, 0.12]
                }
            });
            for axis in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
                mb.add_icosphere(axis * (BALL_RADIUS * 0.94), 0.036, 0, CANDY_WHITE);
            }
        }
        BallKind::BlackHole => {
            // A bauble of night sky with a glowing accretion ring.
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                if dir.y.abs() < 0.10 {
                    VOID_GLOW
                } else if (dir.x * 9.0).sin() * (dir.z * 9.0).cos() > 0.82 {
                    CANDY_WHITE
                } else {
                    VOID_BLACK
                }
            });
            for i in 0..10 {
                let a = (i as f32 / 10.0) * TAU;
                let col = if i % 2 == 0 { VOID_GLOW } else { CANDY_PINK };
                mb.add_icosphere(Vec3::new(a.cos(), 0.0, a.sin()) * (BALL_RADIUS * 1.16), 0.026, 0, col);
            }
        }
        BallKind::JumboJingle => {
            // A giant jingle bell in beach-ball stripes: gold cap, dark slot, six fat segments.
            mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
                if dir.y > 0.80 {
                    GOLD_BRIGHT
                } else if dir.y < -0.35 && dir.x.abs() < 0.10 {
                    WARN_DARK
                } else if ((dir.x.atan2(dir.z) / TAU + 1.0) * 6.0) as i32 % 2 == 0 {
                    SPRING_EMERALD
                } else {
                    CANDY_WHITE
                }
            });
            mb.add_cylinder(Vec3::new(0.0, BALL_RADIUS * 0.92, 0.0), 0.040, 0.040, 0.05, 6, GOLD);
            mb.add_icosphere(Vec3::new(0.0, BALL_RADIUS * 1.26, 0.0), 0.040, 0, GOLD_BRIGHT);
        }
    }
    mb.build()
}

/// Build an articulated Elf Pin mesh tailored to its `ElfKind` & variant!
pub fn build_elf_mesh(kind: ElfKind, variant: u8) -> ElfMeshSet {
    let scale = kind.visual_scale();
    let (tunic, hat, scarf, sleeve) = match kind {
        ElfKind::Regular => match variant % 3 {
            0 => ([0.14, 0.62, 0.34], [0.14, 0.62, 0.34], CANDY_RED, [0.14, 0.62, 0.34]),
            1 => ([0.84, 0.16, 0.22], [0.84, 0.16, 0.22], CANDY_WHITE, [0.84, 0.16, 0.22]),
            _ => ([0.20, 0.56, 0.86], [0.20, 0.56, 0.86], GOLD, [0.20, 0.56, 0.86]),
        },
        ElfKind::Dodger => ([0.12, 0.76, 0.64], [0.10, 0.68, 0.86], GOLD_BRIGHT, [0.12, 0.76, 0.64]),
        ElfKind::Heavy => ([0.92, 0.94, 0.96], CANDY_WHITE, CANDY_RED, [0.86, 0.20, 0.24]),
        ElfKind::Cracker => ([0.92, 0.22, 0.18], GOLD_BRIGHT, GOLD_BRIGHT, [0.92, 0.22, 0.18]),
        ElfKind::Kingpin => (ROYAL_PURPLE, GOLD_BRIGHT, CANDY_RED, ROYAL_PURPLE),
        ElfKind::Colossus => ([0.62, 0.08, 0.12], GOLD_BRIGHT, ROYAL_PURPLE, [0.62, 0.08, 0.12]),
    };

    let mut body = MeshBuilder::new();
    let width_mul = if kind == ElfKind::Heavy { 1.24 } else { 1.0 };

    // Boots
    for side in [-1.0_f32, 1.0_f32] {
        body.add_box(
            Vec3::new(side * 0.055 * width_mul, 0.04, 0.02) * scale,
            Vec3::new(0.075 * width_mul, 0.08, 0.12) * scale,
            DARK_BOOT,
        );
        body.add_icosphere(
            Vec3::new(side * 0.055 * width_mul, 0.055, 0.082) * scale,
            0.028 * scale,
            0,
            GOLD,
        );
    }

    // Legs
    body.add_cylinder(
        Vec3::new(-0.052 * width_mul, 0.08, 0.0) * scale,
        0.032 * scale,
        0.034 * scale,
        0.11 * scale,
        6,
        CANDY_WHITE,
    );
    body.add_cylinder(
        Vec3::new(0.052 * width_mul, 0.08, 0.0) * scale,
        0.032 * scale,
        0.034 * scale,
        0.11 * scale,
        6,
        CANDY_WHITE,
    );

    // Tunic & belt
    body.add_cylinder(
        Vec3::new(0.0, 0.175, 0.0) * scale,
        0.140 * width_mul * scale,
        0.132 * width_mul * scale,
        0.032 * scale,
        7,
        CANDY_WHITE,
    );
    body.add_cylinder(
        Vec3::new(0.0, 0.20, 0.0) * scale,
        0.132 * width_mul * scale,
        0.095 * width_mul * scale,
        0.23 * scale,
        7,
        tunic,
    );
    body.add_cylinder(
        Vec3::new(0.0, 0.25, 0.0) * scale,
        0.132 * width_mul * scale,
        0.126 * width_mul * scale,
        0.045 * scale,
        7,
        DARK_BOOT,
    );
    body.add_box(
        Vec3::new(0.0, 0.272, 0.124 * width_mul) * scale,
        Vec3::new(0.07, 0.056, 0.03) * scale,
        GOLD,
    );

    // Scarf & Head
    body.add_cylinder(
        Vec3::new(0.0, 0.415, 0.0) * scale,
        0.106 * scale,
        0.088 * scale,
        0.045 * scale,
        7,
        scarf,
    );
    body.add_icosphere(Vec3::new(0.0, 0.535, 0.0) * scale, 0.106 * scale, 1, SKIN);

    // Pointy elf ears
    for side in [-1.0_f32, 1.0_f32] {
        let ear_xform =
            Mat4::from_translation(Vec3::new(side * 0.096, 0.54, -0.005) * scale) * Mat4::from_rotation_z(side * -1.25);
        body.add_cylinder_transformed(ear_xform, 0.028 * scale, 0.0, 0.088 * scale, 4, SKIN);
    }

    // Face
    body.add_icosphere(Vec3::new(0.0, 0.525, 0.104) * scale, 0.022 * scale, 0, ROSY);
    body.add_box(
        Vec3::new(-0.038, 0.556, 0.095) * scale,
        Vec3::new(0.022, 0.024, 0.022) * scale,
        DARK_BOOT,
    );
    body.add_box(
        Vec3::new(0.038, 0.556, 0.095) * scale,
        Vec3::new(0.022, 0.024, 0.022) * scale,
        DARK_BOOT,
    );

    match kind {
        ElfKind::Regular => {
            body.add_cylinder(
                Vec3::new(0.0, 0.60, 0.0) * scale,
                0.114 * scale,
                0.108 * scale,
                0.042 * scale,
                7,
                CANDY_WHITE,
            );
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.638, 0.0) * scale)
                * Mat4::from_rotation_z(-0.22)
                * Mat4::from_rotation_x(-0.12);
            body.add_cylinder_transformed(hat_xform, 0.095 * scale, 0.0, 0.245 * scale, 6, hat);
            let pom = hat_xform.transform_point3(Vec3::new(0.0, 0.25 * scale, 0.0));
            body.add_icosphere(pom, 0.038 * scale, 0, CANDY_WHITE);
        }
        ElfKind::Dodger => {
            body.add_cylinder(
                Vec3::new(0.0, 0.60, 0.0) * scale,
                0.114 * scale,
                0.106 * scale,
                0.05 * scale,
                7,
                hat,
            );
            body.add_icosphere(Vec3::new(0.0, 0.64, 0.0) * scale, 0.095 * scale, 1, hat);
            for side in [-1.0_f32, 1.0_f32] {
                body.add_icosphere(
                    Vec3::new(side * 0.046, 0.605, 0.096) * scale,
                    0.032 * scale,
                    0,
                    CRYSTAL_GLOW,
                );
                body.add_box(
                    Vec3::new(side * 0.135, 0.64, -0.02) * scale,
                    Vec3::new(0.09, 0.035, 0.05) * scale,
                    GOLD_BRIGHT,
                );
            }
        }
        ElfKind::Heavy => {
            body.add_cylinder(
                Vec3::new(0.0, 0.60, 0.0) * scale,
                0.118 * scale,
                0.122 * scale,
                0.10 * scale,
                8,
                CANDY_WHITE,
            );
            body.add_icosphere(Vec3::new(0.0, 0.72, 0.0) * scale, 0.125 * scale, 1, CANDY_WHITE);
            body.add_box(
                Vec3::new(0.0, 0.31, 0.17) * scale,
                Vec3::new(0.24, 0.14, 0.11) * scale,
                GINGER_DARK,
            );
            body.add_box(
                Vec3::new(0.0, 0.385, 0.17) * scale,
                Vec3::new(0.25, 0.032, 0.12) * scale,
                FROSTING,
            );
            body.add_icosphere(Vec3::new(-0.05, 0.41, 0.18) * scale, 0.024 * scale, 0, CANDY_RED);
            body.add_icosphere(Vec3::new(0.05, 0.41, 0.18) * scale, 0.024 * scale, 0, PINE_MID);
        }
        ElfKind::Cracker => {
            body.add_cylinder(
                Vec3::new(0.0, 0.60, 0.0) * scale,
                0.114 * scale,
                0.108 * scale,
                0.045 * scale,
                7,
                CANDY_RED,
            );
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.64, 0.0) * scale);
            body.add_cylinder_transformed(hat_xform, 0.092 * scale, 0.0, 0.22 * scale, 6, GOLD_BRIGHT);
            body.add_cylinder(
                Vec3::new(0.0, 0.24, -0.13) * scale,
                0.075 * scale,
                0.075 * scale,
                0.34 * scale,
                7,
                CANDY_RED,
            );
            body.add_cylinder(
                Vec3::new(0.0, 0.37, -0.13) * scale,
                0.080 * scale,
                0.080 * scale,
                0.07 * scale,
                7,
                GOLD_BRIGHT,
            );
            body.add_icosphere(Vec3::new(0.0, 0.63, -0.13) * scale, 0.052 * scale, 0, [1.0, 0.78, 0.18]);
        }
        ElfKind::Kingpin | ElfKind::Colossus => {
            let cape = if kind == ElfKind::Colossus {
                ROYAL_PURPLE
            } else {
                CANDY_RED
            };
            if kind == ElfKind::Colossus {
                // Golden pauldrons and a breastplate over the ermine.
                for side in [-1.0_f32, 1.0_f32] {
                    body.add_icosphere(Vec3::new(side * 0.135, 0.405, 0.0) * scale, 0.062 * scale, 1, GOLD);
                }
                body.add_box(
                    Vec3::new(0.0, 0.335, 0.105) * scale,
                    Vec3::new(0.15, 0.11, 0.03) * scale,
                    GOLD_BRIGHT,
                );
                body.add_icosphere(Vec3::new(0.0, 0.335, 0.125) * scale, 0.024 * scale, 0, CANDY_RED);
            }
            body.add_cylinder(
                Vec3::new(0.0, 0.40, 0.0) * scale,
                0.155 * scale,
                0.125 * scale,
                0.065 * scale,
                8,
                CANDY_WHITE,
            );
            body.add_icosphere(Vec3::new(0.0, 0.47, 0.075) * scale, 0.078 * scale, 0, CANDY_WHITE);
            body.add_box(
                Vec3::new(0.0, 0.27, -0.12) * scale,
                Vec3::new(0.28, 0.36, 0.045) * scale,
                cape,
            );
            body.add_cylinder(
                Vec3::new(0.0, 0.59, 0.0) * scale,
                0.112 * scale,
                0.105 * scale,
                0.055 * scale,
                8,
                CANDY_RED,
            );
        }
    }

    let build_arm = |side: f32| {
        let mut arm = MeshBuilder::new();
        let xform = Mat4::from_translation(Vec3::new(side * 0.02, -0.075, 0.0) * scale);
        arm.add_box_transformed(xform, Vec3::new(0.056, 0.15, 0.056) * scale, sleeve);
        arm.add_icosphere(Vec3::new(side * 0.02, -0.155, 0.0) * scale, 0.040 * scale, 0, scarf);
        arm.build()
    };

    ElfMeshSet {
        body: body.build(),
        left_arm: build_arm(-1.0),
        right_arm: build_arm(1.0),
    }
}

pub fn build_kingpin_crown() -> MeshData {
    let mut mb = MeshBuilder::new();
    let s = ElfKind::Kingpin.visual_scale();
    mb.add_cylinder(Vec3::ZERO, 0.118 * s, 0.128 * s, 0.065 * s, 8, GOLD_BRIGHT);
    for i in 0..5 {
        let a = (i as f32 / 5.0) * TAU;
        let px = a.cos() * 0.105 * s;
        let pz = a.sin() * 0.105 * s;
        mb.add_cylinder(Vec3::new(px, 0.06 * s, pz), 0.032 * s, 0.0, 0.095 * s, 4, GOLD_BRIGHT);
        mb.add_icosphere(Vec3::new(px, 0.16 * s, pz), 0.022 * s, 0, CANDY_RED);
    }
    mb.build()
}

/// A Black Hole Bauble's open singularity: a dark core inside two tilted rings of sparks (unit radius).
pub fn build_singularity() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.30, 2, VOID_BLACK);
    for ring in 0..2 {
        let tilt = Mat4::from_rotation_x(0.45 - 0.9 * ring as f32);
        let count = 14;
        for i in 0..count {
            let a = (i as f32 / count as f32) * TAU;
            let r = 0.62 + 0.30 * ring as f32;
            let p = tilt.transform_point3(Vec3::new(a.cos() * r, 0.0, a.sin() * r));
            let col = if (i + ring) % 2 == 0 { VOID_GLOW } else { CANDY_PINK };
            mb.add_icosphere(p, 0.05 + 0.02 * ((i % 3) as f32), 0, col);
        }
    }
    mb.build()
}

pub fn build_peppermint_bumper() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.21, 0.20, 0.11, 10, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.11, 0.0), 0.20, 0.19, 0.11, 10, CANDY_WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.22, 0.0), 0.19, 0.17, 0.08, 10, CANDY_RED);
    mb.add_icosphere(Vec3::new(0.0, 0.34, 0.0), 0.08, 0, GOLD_BRIGHT);
    mb.build()
}

pub fn build_crystal_bumper() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.23, 0.14, 0.36, 6, ICE_MID);
    mb.add_cylinder(Vec3::new(0.0, 0.36, 0.0), 0.14, 0.0, 0.22, 6, CRYSTAL_GLOW);
    mb.build()
}

pub fn build_orbit_bumper() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.20, 0.17, 0.24, 8, WARN_AMBER);
    mb.add_cylinder(Vec3::new(0.0, 0.24, 0.0), 0.18, 0.14, 0.14, 8, CANDY_RED);
    mb.add_icosphere(Vec3::new(0.0, 0.44, 0.0), 0.085, 0, CRYSTAL_GLOW);
    mb.build()
}

pub fn build_moving_gift_blocker() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.46, 0.44, 0.46), CANDY_RED);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.48, 0.46, 0.10), GOLD_BRIGHT);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.10, 0.46, 0.48), GOLD_BRIGHT);
    mb.add_icosphere(Vec3::new(0.0, 0.49, 0.0), 0.09, 0, GOLD_BRIGHT);
    mb.build()
}

/// Unit-half-width Sliding Gate barrier (`half_x = 1.0`, scaled along X by `h.radius` at draw time).
pub fn build_sliding_gate_mesh() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 5;
    let seg_w = 2.0 / segs as f32;
    for i in 0..segs {
        let cx = -1.0 + (i as f32 + 0.5) * seg_w;
        let col = if i % 2 == 0 { CANDY_RED } else { WARN_AMBER };
        mb.add_box(Vec3::new(cx, 0.20, 0.0), Vec3::new(seg_w, 0.36, 0.28), col);
    }
    mb.add_box(Vec3::new(0.0, 0.40, 0.0), Vec3::new(2.02, 0.06, 0.30), CANDY_WHITE);
    mb.build()
}

pub fn build_turbo_boost_pad() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(
        Vec3::new(0.0, 0.012, 0.0),
        Vec3::new(0.52, 0.022, 1.40),
        [0.12, 0.56, 0.78],
    );
    for i in 0..3 {
        let z = 0.40 - (i as f32) * 0.40;
        mb.push_triangle(
            Vec3::new(0.0, 0.028, z - 0.18),
            Vec3::new(-0.18, 0.028, z + 0.08),
            Vec3::new(0.18, 0.028, z + 0.08),
            CRYSTAL_GLOW,
        );
    }
    mb.build()
}

pub fn build_spring_pad_mesh() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.26, 0.24, 0.05, 10, WARN_DARK);
    mb.add_cylinder(Vec3::new(0.0, 0.05, 0.0), 0.16, 0.16, 0.06, 8, GOLD_BRIGHT);
    mb.add_cylinder(Vec3::new(0.0, 0.11, 0.0), 0.25, 0.22, 0.05, 10, SPRING_EMERALD);
    mb.build()
}

pub fn build_wind_streak_mesh() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Sleek glowing cyan wind ribbon + chevron tip pointing along +X (flipped by dir_sign in app.rs)
    mb.add_box(Vec3::new(-0.12, 0.0, 0.0), Vec3::new(0.76, 0.045, 0.075), CRYSTAL_GLOW);
    mb.push_triangle(
        Vec3::new(0.46, 0.024, 0.0),
        Vec3::new(0.22, 0.024, 0.14),
        Vec3::new(0.22, 0.024, -0.14),
        SNOW_WHITE,
    );
    mb.push_triangle(
        Vec3::new(0.46, 0.024, 0.0),
        Vec3::new(0.22, 0.024, -0.14),
        Vec3::new(0.22, 0.024, 0.14),
        SNOW_WHITE,
    );
    mb.build()
}

pub fn build_shockwave_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 24;
    let r_in = 0.78_f32;
    let r_out = 1.00_f32;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        mb.push_quad(
            Vec3::new(c0 * r_in, 0.06, s0 * r_in),
            Vec3::new(c0 * r_out, 0.06, s0 * r_out),
            Vec3::new(c1 * r_out, 0.06, s1 * r_out),
            Vec3::new(c1 * r_in, 0.06, s1 * r_in),
            GOLD_BRIGHT,
        );
    }
    mb.build()
}

pub fn build_aim_guide_meshes() -> AimGuideMeshes {
    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(Vec3::ZERO, Vec3::new(0.085, 0.014, 0.24), [0.06, 0.10, 0.18]);
    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::new(0.0, 0.005, 0.0), Vec3::new(0.056, 0.016, 0.20), GOLD_BRIGHT);

    let mut target_outer = MeshBuilder::new();
    target_outer.add_cylinder(Vec3::ZERO, 0.18, 0.18, 0.016, 14, [0.06, 0.10, 0.18]);
    let mut target_inner = MeshBuilder::new();
    target_inner.add_cylinder(Vec3::new(0.0, 0.006, 0.0), 0.13, 0.13, 0.018, 14, GOLD_BRIGHT);

    // Lost-throw marker: a flat X where the ball gutters, falls off or is turned back.
    let mut miss_outer = MeshBuilder::new();
    let mut miss_inner = MeshBuilder::new();
    for turn in [0.25_f32, -0.25] {
        let spin = Mat4::from_rotation_y(turn * std::f32::consts::PI);
        miss_outer.add_box_transformed(spin, Vec3::new(0.115, 0.016, 0.46), [0.06, 0.10, 0.18]);
        miss_inner.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.0, 0.006, 0.0)) * spin,
            Vec3::new(0.075, 0.018, 0.40),
            CANDY_RED,
        );
    }

    AimGuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        target_outer: target_outer.build(),
        target_inner: target_inner.build(),
        miss_outer: miss_outer.build(),
        miss_inner: miss_inner.build(),
    }
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.036, 0, SNOW_WHITE);
    mb.build()
}

pub fn build_spark_particle() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.075, 0.075, 0.075), CANDY_WHITE);
    mb.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_stage_ball_and_elf_meshes_are_non_empty() {
        for stage in StageId::ALL
            .into_iter()
            .chain([StageId::Overkill(1), StageId::Overkill(OVERKILL_MAX_LEVEL)])
        {
            let s = build_stage_scene(stage);
            assert!(s.world.vertex_count() > 100);
            // Only the Overkill lane comes in breakable pieces, each with its own geometry.
            assert_eq!(s.chunks.is_empty(), stage.overkill_level().is_none());
            assert!(
                s.chunks
                    .iter()
                    .all(|(mesh, pivot)| mesh.vertex_count() > 0 && pivot.is_finite())
            );
            assert!(s.lights.vertex_count() > 0);
            assert!(s.aurora.vertex_count() > 0);
            if stage == StageId::CandyLaunchCarnival {
                assert!(s.seesaw.as_ref().is_some_and(|m| m.vertex_count() > 0));
            }
            if !stage.rail_segments().is_empty() {
                assert!(s.rails.vertex_count() > 0);
            }
        }
        for &ball in &BallKind::ALL {
            assert!(build_ball_mesh(ball).vertex_count() > 100);
        }
        for kind in [
            ElfKind::Regular,
            ElfKind::Dodger,
            ElfKind::Heavy,
            ElfKind::Cracker,
            ElfKind::Kingpin,
            ElfKind::Colossus,
        ] {
            let e = build_elf_mesh(kind, 0);
            assert!(e.body.vertex_count() > 100);
            assert!(e.left_arm.vertex_count() > 0);
            assert!(e.right_arm.vertex_count() > 0);
        }
        assert!(build_kingpin_crown().vertex_count() > 0);
        assert!(build_sliding_gate_mesh().vertex_count() > 0);
        assert!(build_orbit_bumper().vertex_count() > 0);
        assert!(build_spring_pad_mesh().vertex_count() > 0);
        assert!(build_wind_streak_mesh().vertex_count() > 0);
        assert!(build_shockwave_ring().vertex_count() > 0);
        assert!(build_singularity().vertex_count() > 0);
    }
}
