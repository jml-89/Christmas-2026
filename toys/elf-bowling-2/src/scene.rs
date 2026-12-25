use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::balls::BallKind;
use crate::sim::{BALL_RADIUS, ElfKind, GUTTER_CENTER_X, LANE_HALF_WIDTH, PIT_HALF_WIDTH};
use crate::stages::{LaneLayout, MogulBump, StageId};

const SNOW_WHITE: [f32; 3] = [0.92, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.76, 0.87, 0.98];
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

pub struct StageSceneMeshes {
    pub world: MeshData,
    pub lights: MeshData,
    pub aurora: MeshData,
    pub rails: MeshData,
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
}

pub const LEFT_SHOULDER: Vec3 = Vec3::new(-0.115, 0.40, 0.01);
pub const RIGHT_SHOULDER: Vec3 = Vec3::new(0.115, 0.40, 0.01);

pub fn build_stage_scene(stage: StageId) -> StageSceneMeshes {
    let layout = stage.layout();
    let oil_z = stage.oil_profile().oil_end_z;
    let moguls = stage.moguls();
    let rails = build_pinball_rails_mesh(&layout, &moguls);

    match stage {
        StageId::WorkshopKickoff => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                WOOD_LIGHT,
                WOOD_MID,
                WOOD_DRY,
                WOOD_DARK,
                SNOW_WHITE,
                SNOW_BLUE,
                DecorStyle::Workshop,
            ),
            lights: build_string_lights(&layout, [1.0, 0.82, 0.32], [0.98, 0.28, 0.28]),
            aurora: build_tapered_aurora([0.98, 0.56, 0.24], [0.24, 0.92, 0.64], 5.8),
            rails,
        },
        StageId::GingerbreadPinball => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                GINGER_LIGHT,
                GINGER_DARK,
                [0.82, 0.54, 0.30],
                FROSTING,
                [0.95, 0.88, 0.94],
                [0.82, 0.72, 0.88],
                DecorStyle::Gingerbread,
            ),
            lights: build_string_lights(&layout, [1.0, 0.42, 0.76], [0.32, 0.96, 0.82]),
            aurora: build_tapered_aurora([1.0, 0.38, 0.72], [0.46, 0.32, 1.0], 5.6),
            rails,
        },
        StageId::FrostyTwinSplit => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                ICE_PALE,
                ICE_MID,
                [0.84, 0.96, 1.0],
                ICE_DEEP,
                [0.82, 0.92, 0.99],
                [0.64, 0.80, 0.96],
                DecorStyle::Glacier,
            ),
            lights: build_string_lights(&layout, CRYSTAL_GLOW, [0.76, 0.42, 1.0]),
            aurora: build_tapered_aurora([0.24, 0.96, 0.96], [0.68, 0.34, 1.0], 5.6),
            rails,
        },
        StageId::CandyLaunchCarnival => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                MINT_LIGHT,
                MINT_MID,
                [0.84, 0.98, 0.92],
                CANDY_RED,
                [0.94, 0.96, 0.98],
                [0.82, 0.90, 0.96],
                DecorStyle::Carnival,
            ),
            lights: build_string_lights(&layout, CANDY_PINK, GOLD),
            aurora: build_tapered_aurora([1.0, 0.44, 0.72], [0.34, 0.96, 0.78], 5.6),
            rails,
        },
        StageId::AvalancheAlpine => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                [0.86, 0.93, 0.99],
                [0.74, 0.86, 0.97],
                [0.92, 0.96, 1.0],
                [0.24, 0.44, 0.76],
                SNOW_WHITE,
                SNOW_BLUE,
                DecorStyle::Alpine,
            ),
            lights: build_string_lights(&layout, [1.0, 0.76, 0.36], [0.44, 0.82, 1.0]),
            aurora: build_tapered_aurora([1.0, 0.62, 0.34], [0.42, 0.78, 1.0], 6.4),
            rails,
        },
        StageId::KingpinCitadel => StageSceneMeshes {
            world: build_lane_world(
                &layout,
                &moguls,
                oil_z,
                [0.24, 0.34, 0.62],
                [0.18, 0.26, 0.50],
                [0.32, 0.42, 0.72],
                GOLD,
                [0.84, 0.88, 0.98],
                [0.64, 0.72, 0.92],
                DecorStyle::Citadel,
            ),
            lights: build_string_lights(&layout, GOLD_BRIGHT, [0.72, 0.42, 1.0]),
            aurora: build_tapered_aurora([1.0, 0.82, 0.28], [0.64, 0.32, 1.0], 6.8),
            rails,
        },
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
}

#[allow(clippy::too_many_arguments)]
fn build_lane_world(
    layout: &LaneLayout,
    moguls: &[MogulBump],
    oil_z: f32,
    lane_a: [f32; 3],
    lane_b: [f32; 3],
    lane_dry: [f32; 3],
    trim: [f32; 3],
    snow_a: [f32; 3],
    snow_b: [f32; 3],
    decor: DecorStyle,
) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Wide surrounding winter valley ground
    let valley_y = layout.yonder_floor_y() - 0.02;
    mb.add_box(Vec3::new(0.0, valley_y - 0.16, -15.0), Vec3::new(48.0, 0.30, 56.0), snow_b);
    mb.add_box(Vec3::new(0.0, valley_y - 0.02, -16.0), Vec3::new(26.0, 0.06, 46.0), snow_a);

    // Segmented lane surface (supports curves, downhill slopes, and sculpted 3D snow moguls!)
    let z_start = 1.65_f32;
    let z_end = layout.deck_end_z;
    let z_steps = if !moguls.is_empty() { 48 } else { 32 };
    let x_strips = if !moguls.is_empty() { 10 } else { 6 };

    for iz in 0..z_steps {
        let t0 = iz as f32 / z_steps as f32;
        let t1 = (iz + 1) as f32 / z_steps as f32;
        let z0 = z_start + (z_end - z_start) * t0;
        let z1 = z_start + (z_end - z_start) * t1;
        let z_mid = 0.5 * (z0 + z1);
        let cx0 = layout.center_x(z0);
        let cx1 = layout.center_x(z1);

        let is_dry = z_mid < oil_z;
        let is_deck = z_mid < layout.head_pin_z + 0.55;

        for ix in 0..x_strips {
            let u0 = -1.0 + 2.0 * (ix as f32 / x_strips as f32);
            let u1 = -1.0 + 2.0 * ((ix + 1) as f32 / x_strips as f32);
            let x00 = cx0 + u0 * LANE_HALF_WIDTH;
            let x10 = cx0 + u1 * LANE_HALF_WIDTH;
            let x01 = cx1 + u0 * LANE_HALF_WIDTH;
            let x11 = cx1 + u1 * LANE_HALF_WIDTH;

            let y00 = layout.sample_surface(x00, z0, moguls).0;
            let y10 = layout.sample_surface(x10, z0, moguls).0;
            let y01 = layout.sample_surface(x01, z1, moguls).0;
            let y11 = layout.sample_surface(x11, z1, moguls).0;

            let mut col = if is_deck && matches!(decor, DecorStyle::Citadel) && ix >= 1 && ix + 1 < x_strips {
                // Royal crimson throne carpet on Kingpin's deck!
                if (ix + iz) % 2 == 0 { [0.76, 0.14, 0.22] } else { [0.66, 0.12, 0.20] }
            } else if is_dry {
                if (ix + iz) % 2 == 0 { lane_dry } else { lane_a }
            } else if ix % 2 == 0 {
                lane_a
            } else {
                lane_b
            };

            // Highlight mogul crests with crisp bright snow!
            if !moguls.is_empty() {
                let base_y = layout.base_elevation(z_mid).0;
                let avg_y = 0.25 * (y00 + y10 + y01 + y11);
                if avg_y > base_y + 0.04 {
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
        }

        // Gutters + outer wooden/ice trim aprons on both sides
        let y_g0 = layout.base_elevation(z0).0 - 0.065;
        let y_g1 = layout.base_elevation(z1).0 - 0.065;
        let y_t0 = layout.base_elevation(z0).0 + 0.035;
        let y_t1 = layout.base_elevation(z1).0 + 0.035;

        for side in [-1.0_f32, 1.0_f32] {
            let inner0 = cx0 + side * LANE_HALF_WIDTH;
            let inner1 = cx1 + side * LANE_HALF_WIDTH;
            let gut_out0 = cx0 + side * (GUTTER_CENTER_X + 0.16);
            let gut_out1 = cx1 + side * (GUTTER_CENTER_X + 0.16);
            let curb_out0 = cx0 + side * (PIT_HALF_WIDTH + 0.18);
            let curb_out1 = cx1 + side * (PIT_HALF_WIDTH + 0.18);

            // Gutter trough floor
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

    // Foul line stripe at z = 0.0
    let fy = layout.base_elevation(0.0).0 + 0.008;
    mb.add_box(Vec3::new(0.0, fy, 0.0), Vec3::new(LANE_HALF_WIDTH * 2.0, 0.012, 0.08), CANDY_RED);

    // Stage-themed side scenery & framing landmarks!
    let deck_x = layout.pin_deck_x();
    let deck_y = layout.deck_y();
    let arch_z = layout.head_pin_z - 2.6;

    // Dramatic North Pole Goal Arch behind the pin deck
    for side in [-1.0_f32, 1.0_f32] {
        let pillar_x = deck_x + side * (PIT_HALF_WIDTH + 0.35);
        mb.add_cylinder(
            Vec3::new(pillar_x, deck_y - 0.1, arch_z),
            0.18,
            0.16,
            2.65,
            8,
            if matches!(decor, DecorStyle::Citadel) { GOLD } else { CANDY_RED },
        );
        mb.add_icosphere(
            Vec3::new(pillar_x, deck_y + 2.62, arch_z),
            0.22,
            1,
            GOLD_BRIGHT,
        );
    }
    mb.add_box(
        Vec3::new(deck_x, deck_y + 2.52, arch_z),
        Vec3::new((PIT_HALF_WIDTH + 0.45) * 2.0, 0.24, 0.26),
        trim,
    );

    // Side props along the alley
    let prop_zs = [-1.5_f32, -4.5, -7.5, -10.5, -13.5, -16.5];
    for (idx, &pz) in prop_zs.iter().enumerate() {
        if pz < layout.deck_end_z - 1.5 {
            continue;
        }
        let cx = layout.center_x(pz);
        let py = layout.base_elevation(pz).0 - 0.12;
        for side in [-1.0_f32, 1.0_f32] {
            let px = cx + side * (PIT_HALF_WIDTH + 1.35 + ((idx % 2) as f32) * 0.55);
            match decor {
                DecorStyle::Workshop => {
                    add_pine_tree(&mut mb, Vec3::new(px, py, pz), 1.0 + (idx % 2) as f32 * 0.28);
                    let gx = cx + side * (PIT_HALF_WIDTH + 0.55);
                    let gift_col = if (idx + (side > 0.0) as usize) % 2 == 0 { CANDY_RED } else { GOLD };
                    mb.add_box(Vec3::new(gx, py + 0.24, pz + 0.5), Vec3::new(0.42, 0.42, 0.42), gift_col);
                }
                DecorStyle::Gingerbread => {
                    // Giant candy canes & gumdrops!
                    let pole_col = if idx % 2 == 0 { CANDY_RED } else { CANDY_PINK };
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.14, 0.14, 1.9, 7, pole_col);
                    mb.add_icosphere(Vec3::new(px, py + 2.02, pz), 0.24, 1, FROSTING);
                    let gx = cx + side * (PIT_HALF_WIDTH + 0.55);
                    mb.add_cylinder(Vec3::new(gx, py, pz + 0.4), 0.24, 0.18, 0.34, 7, MINT_MID);
                }
                DecorStyle::Glacier => {
                    // Faceted ice crystal spires!
                    let h = 1.6 + (idx % 3) as f32 * 0.45;
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.32, 0.0, h, 5, ICE_MID);
                    mb.add_cylinder(Vec3::new(px + side * 0.35, py, pz - 0.4), 0.22, 0.0, h * 0.72, 5, CRYSTAL_GLOW);
                }
                DecorStyle::Carnival => {
                    add_pine_tree(&mut mb, Vec3::new(px + side * 0.5, py, pz), 1.15);
                    let cx_p = cx + side * (PIT_HALF_WIDTH + 0.65);
                    mb.add_cylinder(Vec3::new(cx_p, py, pz), 0.12, 0.12, 1.7, 6, CANDY_WHITE);
                    mb.add_icosphere(Vec3::new(cx_p, py + 1.82, pz), 0.20, 1, CANDY_PINK);
                }
                DecorStyle::Alpine => {
                    add_pine_tree(&mut mb, Vec3::new(px + side * 0.4, py, pz), 1.35 + (idx % 2) as f32 * 0.3);
                    // Alpine slalom gate flags!
                    let fx = cx + side * (PIT_HALF_WIDTH + 0.35);
                    let flag_col = if idx % 2 == 0 { CANDY_RED } else { ELECTRIC_BLUE };
                    mb.add_cylinder(Vec3::new(fx, py + 0.1, pz), 0.035, 0.035, 1.25, 5, CANDY_WHITE);
                    mb.add_box(Vec3::new(fx + side * 0.22, py + 1.10, pz), Vec3::new(0.42, 0.26, 0.04), flag_col);
                }
                DecorStyle::Citadel => {
                    // Royal palace columns topped with golden crowns!
                    mb.add_cylinder(Vec3::new(px, py, pz), 0.24, 0.20, 2.55, 6, ROYAL_BLUE);
                    mb.add_cylinder(Vec3::new(px, py + 2.55, pz), 0.28, 0.26, 0.18, 6, GOLD);
                    mb.add_icosphere(Vec3::new(px, py + 2.86, pz), 0.18, 0, GOLD_BRIGHT);
                }
            }
        }
    }

    // Background snowy mountain silhouettes far beyond the pin deck
    for (mx, mz, rad, h) in [
        (-8.5_f32, layout.deck_end_z - 12.0, 5.2_f32, 6.8_f32),
        ( 0.0_f32, layout.deck_end_z - 15.0, 6.4_f32, 8.2_f32),
        ( 9.0_f32, layout.deck_end_z - 11.5, 5.5_f32, 7.0_f32),
    ] {
        mb.add_cylinder(Vec3::new(mx, valley_y, mz), rad, 0.0, h, 5, [0.22, 0.32, 0.50]);
        mb.add_cylinder(Vec3::new(mx, valley_y + h * 0.62, mz), rad * 0.39, 0.0, h * 0.39, 5, SNOW_WHITE);
    }

    mb.build()
}

/// Striped red-and-white bouncy Pinball Guard Rails that follow the lane's curve & elevation!
pub fn build_pinball_rails_mesh(layout: &LaneLayout, moguls: &[MogulBump]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let z_start = 0.25_f32;
    let z_end = layout.deck_end_z + 0.15;
    let segs = 28;

    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let z0 = z_start + (z_end - z_start) * t0;
        let z1 = z_start + (z_end - z_start) * t1;
        let cx0 = layout.center_x(z0);
        let cx1 = layout.center_x(z1);
        let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };

        for side in [-1.0_f32, 1.0_f32] {
            let rx0 = cx0 + side * (LANE_HALF_WIDTH + 0.055);
            let rx1 = cx1 + side * (LANE_HALF_WIDTH + 0.055);
            let y0 = layout.sample_surface(rx0, z0, moguls).0 + 0.11;
            let y1 = layout.sample_surface(rx1, z1, moguls).0 + 0.11;

            let p0 = Vec3::new(rx0, y0, z0);
            let p1 = Vec3::new(rx1, y1, z1);
            let mid = 0.5 * (p0 + p1);
            let diff = p1 - p0;
            let len = diff.length().max(0.05);
            let yaw = diff.x.atan2(diff.z);
            let pitch = (-diff.y).atan2((diff.x * diff.x + diff.z * diff.z).sqrt().max(1e-4));
            let xform = Mat4::from_translation(mid)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_x(pitch);
            mb.add_box_transformed(xform, Vec3::new(0.11, 0.18, len + 0.03), col);
        }
    }
    mb.build()
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    mb.add_cylinder(base, 0.12 * scale, 0.09 * scale, 0.55 * scale, 5, WOOD_DARK);
    mb.add_cylinder(base + Vec3::new(0.0, 0.45 * scale, 0.0), 0.72 * scale, 0.0, 1.15 * scale, 6, PINE_DARK);
    mb.add_cylinder(base + Vec3::new(0.0, 1.05 * scale, 0.0), 0.56 * scale, 0.0, 0.98 * scale, 6, PINE_MID);
    mb.add_cylinder(base + Vec3::new(0.0, 1.58 * scale, 0.0), 0.36 * scale, 0.0, 0.72 * scale, 6, SNOW_WHITE);
}

fn build_string_lights(layout: &LaneLayout, col_a: [f32; 3], col_b: [f32; 3]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let count = 12;
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        let z = 0.4 + (layout.deck_end_z - 0.4) * t;
        let cx = layout.center_x(z);
        let y = layout.base_elevation(z).0 + 0.16;
        let col = if i % 2 == 0 { col_a } else { col_b };
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(
                Vec3::new(cx + side * (PIT_HALF_WIDTH + 0.14), y, z),
                0.065,
                0,
                col,
            );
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

/// Build one of the 4 visually unmistakable Special Workshop Balls (normalized to `BALL_RADIUS` so runtime scaling works cleanly!).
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
            // 3 bright cyan power nodes around the equator!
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
            // Chunky snow bumps so its rolling rotation is super readable!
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
            // Festive brass fuse collar & glowing spark tip!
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
            // 6 sparkling star-studs around the ball!
            for axis in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
                mb.add_icosphere(axis * (BALL_RADIUS * 0.94), 0.036, 0, CANDY_WHITE);
            }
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
        body.add_icosphere(Vec3::new(side * 0.055 * width_mul, 0.055, 0.082) * scale, 0.028 * scale, 0, GOLD);
    }

    // Legs
    body.add_cylinder(Vec3::new(-0.052 * width_mul, 0.08, 0.0) * scale, 0.032 * scale, 0.034 * scale, 0.11 * scale, 6, CANDY_WHITE);
    body.add_cylinder(Vec3::new( 0.052 * width_mul, 0.08, 0.0) * scale, 0.032 * scale, 0.034 * scale, 0.11 * scale, 6, CANDY_WHITE);

    // Tunic & belt
    body.add_cylinder(Vec3::new(0.0, 0.175, 0.0) * scale, 0.140 * width_mul * scale, 0.132 * width_mul * scale, 0.032 * scale, 7, CANDY_WHITE);
    body.add_cylinder(Vec3::new(0.0, 0.20, 0.0) * scale, 0.132 * width_mul * scale, 0.095 * width_mul * scale, 0.23 * scale, 7, tunic);
    body.add_cylinder(Vec3::new(0.0, 0.25, 0.0) * scale, 0.132 * width_mul * scale, 0.126 * width_mul * scale, 0.045 * scale, 7, DARK_BOOT);
    body.add_box(Vec3::new(0.0, 0.272, 0.124 * width_mul) * scale, Vec3::new(0.07, 0.056, 0.03) * scale, GOLD);

    // Scarf & Head
    body.add_cylinder(Vec3::new(0.0, 0.415, 0.0) * scale, 0.106 * scale, 0.088 * scale, 0.045 * scale, 7, scarf);
    body.add_icosphere(Vec3::new(0.0, 0.535, 0.0) * scale, 0.106 * scale, 1, SKIN);

    // Pointy elf ears
    for side in [-1.0_f32, 1.0_f32] {
        let ear_xform = Mat4::from_translation(Vec3::new(side * 0.096, 0.54, -0.005) * scale)
            * Mat4::from_rotation_z(side * -1.25);
        body.add_cylinder_transformed(ear_xform, 0.028 * scale, 0.0, 0.088 * scale, 4, SKIN);
    }

    // Face
    body.add_icosphere(Vec3::new(0.0, 0.525, 0.104) * scale, 0.022 * scale, 0, ROSY);
    body.add_box(Vec3::new(-0.038, 0.556, 0.095) * scale, Vec3::new(0.022, 0.024, 0.022) * scale, DARK_BOOT);
    body.add_box(Vec3::new( 0.038, 0.556, 0.095) * scale, Vec3::new(0.022, 0.024, 0.022) * scale, DARK_BOOT);

    // Distinctive Unit Gear!
    match kind {
        ElfKind::Regular => {
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0) * scale, 0.114 * scale, 0.108 * scale, 0.042 * scale, 7, CANDY_WHITE);
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.638, 0.0) * scale)
                * Mat4::from_rotation_z(-0.22)
                * Mat4::from_rotation_x(-0.12);
            body.add_cylinder_transformed(hat_xform, 0.095 * scale, 0.0, 0.245 * scale, 6, hat);
            let pom = hat_xform.transform_point3(Vec3::new(0.0, 0.25 * scale, 0.0));
            body.add_icosphere(pom, 0.038 * scale, 0, CANDY_WHITE);
        }
        ElfKind::Dodger => {
            // Aviator racing goggles + winged speed helmet!
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0) * scale, 0.114 * scale, 0.106 * scale, 0.05 * scale, 7, hat);
            body.add_icosphere(Vec3::new(0.0, 0.64, 0.0) * scale, 0.095 * scale, 1, hat);
            for side in [-1.0_f32, 1.0_f32] {
                body.add_icosphere(Vec3::new(side * 0.046, 0.605, 0.096) * scale, 0.032 * scale, 0, CRYSTAL_GLOW);
                // Side speed wings!
                body.add_box(Vec3::new(side * 0.135, 0.64, -0.02) * scale, Vec3::new(0.09, 0.035, 0.05) * scale, GOLD_BRIGHT);
            }
        }
        ElfKind::Heavy => {
            // Tall puffy white baker chef hat + giant dense Christmas Fruitcake held in front!
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0) * scale, 0.118 * scale, 0.122 * scale, 0.10 * scale, 8, CANDY_WHITE);
            body.add_icosphere(Vec3::new(0.0, 0.72, 0.0) * scale, 0.125 * scale, 1, CANDY_WHITE);
            // Brick-like Fruitcake shield!
            body.add_box(Vec3::new(0.0, 0.31, 0.17) * scale, Vec3::new(0.24, 0.14, 0.11) * scale, GINGER_DARK);
            body.add_box(Vec3::new(0.0, 0.385, 0.17) * scale, Vec3::new(0.25, 0.032, 0.12) * scale, FROSTING);
            body.add_icosphere(Vec3::new(-0.05, 0.41, 0.18) * scale, 0.024 * scale, 0, CANDY_RED);
            body.add_icosphere(Vec3::new( 0.05, 0.41, 0.18) * scale, 0.024 * scale, 0, PINE_MID);
        }
        ElfKind::Cracker => {
            // Party-cracker dynamite backpack + glowing yellow fuse + bright striped cap!
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0) * scale, 0.114 * scale, 0.108 * scale, 0.045 * scale, 7, CANDY_RED);
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.64, 0.0) * scale);
            body.add_cylinder_transformed(hat_xform, 0.092 * scale, 0.0, 0.22 * scale, 6, GOLD_BRIGHT);
            // Cracker canister strapped visibly on the elf's back & peeking above the shoulder!
            body.add_cylinder(Vec3::new(0.0, 0.24, -0.13) * scale, 0.075 * scale, 0.075 * scale, 0.34 * scale, 7, CANDY_RED);
            body.add_cylinder(Vec3::new(0.0, 0.37, -0.13) * scale, 0.080 * scale, 0.080 * scale, 0.07 * scale, 7, GOLD_BRIGHT);
            body.add_icosphere(Vec3::new(0.0, 0.63, -0.13) * scale, 0.052 * scale, 0, [1.0, 0.78, 0.18]);
        }
        ElfKind::Kingpin => {
            // Royal white fluffy beard + flowing crimson cape + fur collar! (Crown is rendered separately so it can POP off!)
            body.add_cylinder(Vec3::new(0.0, 0.40, 0.0) * scale, 0.155 * scale, 0.125 * scale, 0.065 * scale, 8, CANDY_WHITE);
            body.add_icosphere(Vec3::new(0.0, 0.47, 0.075) * scale, 0.078 * scale, 0, CANDY_WHITE);
            // Royal crimson cape behind him
            body.add_box(Vec3::new(0.0, 0.27, -0.12) * scale, Vec3::new(0.28, 0.36, 0.045) * scale, CANDY_RED);
            // Velvet royal cap base under the detachable crown
            body.add_cylinder(Vec3::new(0.0, 0.59, 0.0) * scale, 0.112 * scale, 0.105 * scale, 0.055 * scale, 8, CANDY_RED);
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

/// Separate gleaming golden crown for the Giant Kingpin Boss so it physically pops off when his armor breaks!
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

pub fn build_moving_gift_blocker() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.46, 0.44, 0.46), CANDY_RED);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.48, 0.46, 0.10), GOLD_BRIGHT);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.10, 0.46, 0.48), GOLD_BRIGHT);
    mb.add_icosphere(Vec3::new(0.0, 0.49, 0.0), 0.09, 0, GOLD_BRIGHT);
    mb.build()
}

pub fn build_turbo_boost_pad() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.012, 0.0), Vec3::new(0.56, 0.022, 1.45), [0.12, 0.56, 0.78]);
    for i in 0..3 {
        let z = 0.42 - (i as f32) * 0.42;
        mb.push_triangle(
            Vec3::new(0.0, 0.028, z - 0.18),
            Vec3::new(-0.20, 0.028, z + 0.08),
            Vec3::new(0.20, 0.028, z + 0.08),
            CRYSTAL_GLOW,
        );
    }
    mb.build()
}

pub fn build_candy_ramp_mesh(half_width: f32, length: f32, height: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 10;
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let z0 = -t0 * length;
        let z1 = -t1 * length;
        let y0 = height * t0 * t0;
        let y1 = height * t1 * t1;
        let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };

        // Top curved surface
        mb.push_quad(
            Vec3::new(-half_width, y0, z0),
            Vec3::new( half_width, y0, z0),
            Vec3::new( half_width, y1, z1),
            Vec3::new(-half_width, y1, z1),
            col,
        );
        // Side walls
        mb.push_quad(
            Vec3::new(-half_width, 0.0, z1),
            Vec3::new(-half_width, 0.0, z0),
            Vec3::new(-half_width, y0, z0),
            Vec3::new(-half_width, y1, z1),
            CANDY_PINK,
        );
        mb.push_quad(
            Vec3::new(half_width, 0.0, z0),
            Vec3::new(half_width, 0.0, z1),
            Vec3::new(half_width, y1, z1),
            Vec3::new(half_width, y0, z0),
            CANDY_PINK,
        );
    }
    // Back vertical face
    mb.push_quad(
        Vec3::new( half_width, 0.0, -length),
        Vec3::new(-half_width, 0.0, -length),
        Vec3::new(-half_width, height, -length),
        Vec3::new( half_width, height, -length),
        GOLD,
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
    target_outer.add_cylinder(Vec3::ZERO, 0.22, 0.22, 0.016, 14, [0.06, 0.10, 0.18]);
    let mut target_inner = MeshBuilder::new();
    target_inner.add_cylinder(Vec3::new(0.0, 0.006, 0.0), 0.17, 0.17, 0.018, 14, GOLD_BRIGHT);

    AimGuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        target_outer: target_outer.build(),
        target_inner: target_inner.build(),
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
        for &stage in &StageId::ALL {
            let s = build_stage_scene(stage);
            assert!(s.world.vertex_count() > 100);
            assert!(s.lights.vertex_count() > 0);
            assert!(s.aurora.vertex_count() > 0);
            assert!(s.rails.vertex_count() > 0);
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
        ] {
            let e = build_elf_mesh(kind, 0);
            assert!(e.body.vertex_count() > 100);
            assert!(e.left_arm.vertex_count() > 0);
            assert!(e.right_arm.vertex_count() > 0);
        }
        assert!(build_kingpin_crown().vertex_count() > 0);
        assert!(build_shockwave_ring().vertex_count() > 0);
    }
}
