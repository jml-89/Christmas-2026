//! Low-poly Victorian Christmas Eve parlor: the parade carpet, crackling hearth,
//! moonlit windows, heirloom display gallery, bespoke trinkets, toys, and mice.
//!
//! Every figure is one static mesh facing +X with its feet on y = 0; the app brings them to life
//! with bobs, leans, anticipation, recoils, and lunges.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Quat, Vec3};

use crate::units::{MouseKind, ToyKind, Trinket};

/// Distance from the centre line to each side's front slot, and between slots.
pub const FRONT: f32 = 0.85;
pub const SPACING: f32 = 1.14;
/// The heirloom display gallery behind the player's line, elevated cleanly above tall toys.
pub const SHELF_Z: f32 = -2.68;
pub const SHELF_Y: f32 = 2.16;
pub const WALL_Z: f32 = -4.20;
pub const WALL_X: f32 = 9.45;
/// Center of the crackling fireplace along the back wall.
pub const FIRE_X: f32 = 2.85;
/// Position of the toy chest holding the player's hearts on the left.
pub const CHEST_X: f32 = -6.72;

type Rgb = [f32; 3];

const WHITE: Rgb = [1.0, 1.0, 1.0];
const CREAM: Rgb = [0.96, 0.91, 0.80];
const RED: Rgb = [0.86, 0.14, 0.16];
const DEEP_RED: Rgb = [0.56, 0.08, 0.12];
const VELVET_RED: Rgb = [0.42, 0.06, 0.11];
const BLUE: Rgb = [0.16, 0.32, 0.68];
const NAVY: Rgb = [0.10, 0.16, 0.36];
const GOLD: Rgb = [1.0, 0.80, 0.24];
const BRASS: Rgb = [0.84, 0.62, 0.22];
const BLACK: Rgb = [0.09, 0.08, 0.10];
const SKIN: Rgb = [0.98, 0.78, 0.66];
const CHEEK: Rgb = [0.96, 0.48, 0.46];
const TIN: Rgb = [0.76, 0.80, 0.86];
const SILVER: Rgb = [0.86, 0.90, 0.96];
const WOOD: Rgb = [0.48, 0.29, 0.16];
const WOOD_DARK: Rgb = [0.28, 0.16, 0.09];
const WOOD_LIGHT: Rgb = [0.60, 0.39, 0.22];
const MAHOGANY: Rgb = [0.34, 0.15, 0.10];
const WAINSCOT: Rgb = [0.38, 0.23, 0.13];
const WAINSCOT_PANEL: Rgb = [0.31, 0.18, 0.10];
const GREEN: Rgb = [0.16, 0.54, 0.30];
const PINE_DARK: Rgb = [0.06, 0.27, 0.17];
const PINE_MID: Rgb = [0.10, 0.39, 0.23];
const PINE_TIP: Rgb = [0.14, 0.47, 0.27];
const TEDDY: Rgb = [0.68, 0.45, 0.24];
const TEDDY_LIGHT: Rgb = [0.88, 0.72, 0.50];
const PINK: Rgb = [1.0, 0.62, 0.78];
const IRON: Rgb = [0.20, 0.22, 0.27];
const FUR: Rgb = [0.58, 0.56, 0.62];
const FUR_DARK: Rgb = [0.35, 0.32, 0.36];
const FUR_LIGHT: Rgb = [0.82, 0.80, 0.84];
const EAR: Rgb = [0.94, 0.62, 0.66];
const CHEESE: Rgb = [1.0, 0.80, 0.22];
const WALL: Rgb = [0.25, 0.13, 0.20];
const WALL_STRIPE: Rgb = [0.21, 0.10, 0.17];
const BRICK: Rgb = [0.56, 0.24, 0.18];
const BRICK_DARK: Rgb = [0.40, 0.16, 0.12];
const HEARTH_STONE: Rgb = [0.34, 0.32, 0.36];
const RUG: Rgb = [0.52, 0.09, 0.14];
const RUG_MICE: Rgb = [0.16, 0.20, 0.35];
const CURTAIN: Rgb = [0.46, 0.09, 0.14];
const FROST: Rgb = [0.86, 0.93, 1.0];

pub const BULB_COLORS: [Rgb; 5] = [
    [1.0, 0.26, 0.28],
    [1.0, 0.84, 0.26],
    [0.26, 0.95, 0.52],
    [0.40, 0.82, 1.0],
    [1.0, 0.58, 0.24],
];

/// World X of a toy slot (0 = front).
pub fn toy_x(slot: f32) -> f32 {
    -(FRONT + slot * SPACING)
}

pub fn mouse_x(slot: f32) -> f32 {
    FRONT + slot * SPACING
}

/// World X of a shelf slot: slot 0 sits above the back of the line.
pub fn shelf_x(slot: usize) -> f32 {
    toy_x(4.0 - slot as f32)
}

fn rod(mb: &mut MeshBuilder, a: Vec3, b: Vec3, radius: f32, color: Rgb) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
    mb.add_cylinder_transformed(Mat4::from_rotation_translation(rot, a), radius, radius, len, 6, color);
}

/// A squashed or stretched low-poly ball.
fn blob(mb: &mut MeshBuilder, center: Vec3, radii: Vec3, subdiv: u32, color: Rgb) {
    let mut ball = MeshBuilder::new();
    ball.add_icosphere(Vec3::ZERO, 1.0, subdiv, color);
    mb.add_mesh(&ball.build(), Mat4::from_translation(center) * Mat4::from_scale(radii));
}

/// A wheel or disc whose axis runs along Z.
fn wheel(mb: &mut MeshBuilder, center: Vec3, radius: f32, width: f32, color: Rgb) {
    let m = Mat4::from_translation(center - Vec3::Z * (width * 0.5)) * Mat4::from_rotation_x(FRAC_PI_2);
    mb.add_cylinder_transformed(m, radius, radius, width, 12, color);
}

fn eyes(mb: &mut MeshBuilder, head: Vec3, forward: f32, spread: f32, size: f32) {
    for z in [-spread, spread] {
        mb.add_icosphere(head + Vec3::new(forward, 0.0, z), size, 0, BLACK);
    }
}

fn cheeks(mb: &mut MeshBuilder, head: Vec3, forward: f32, spread: f32, size: f32) {
    for z in [-spread, spread] {
        mb.add_icosphere(head + Vec3::new(forward, 0.0, z), size, 0, CHEEK);
    }
}

// --- The toys -------------------------------------------------------------------------------

fn build_soldier() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.31, 0.28, 0.06, 12, GREEN);
    mb.add_cylinder(Vec3::new(0.0, 0.055, 0.0), 0.285, 0.285, 0.018, 12, GOLD);
    for z in [-0.09, 0.09] {
        mb.add_box(Vec3::new(0.0, 0.26, z), Vec3::new(0.14, 0.42, 0.13), NAVY);
        mb.add_box(Vec3::new(0.03, 0.10, z), Vec3::new(0.22, 0.10, 0.14), BLACK);
    }
    // Tunic & cross-belt
    mb.add_box(Vec3::new(0.0, 0.66, 0.0), Vec3::new(0.25, 0.42, 0.37), RED);
    mb.add_box(Vec3::new(0.13, 0.66, 0.0), Vec3::new(0.02, 0.38, 0.06), WHITE);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.132, 0.67, 0.0)) * Mat4::from_rotation_x(0.62),
        Vec3::new(0.02, 0.42, 0.055),
        WHITE,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.132, 0.67, 0.0)) * Mat4::from_rotation_x(-0.62),
        Vec3::new(0.02, 0.42, 0.055),
        WHITE,
    );
    mb.add_box(Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.27, 0.065, 0.39), WHITE);
    mb.add_box(Vec3::new(0.14, 0.48, 0.0), Vec3::new(0.025, 0.08, 0.09), GOLD);
    for z in [-0.22, 0.22] {
        mb.add_box(Vec3::new(0.0, 0.83, z), Vec3::new(0.17, 0.065, 0.11), GOLD);
    }
    rod(
        &mut mb,
        Vec3::new(0.0, 0.80, -0.22),
        Vec3::new(0.02, 0.50, -0.24),
        0.05,
        RED,
    );
    rod(
        &mut mb,
        Vec3::new(0.0, 0.80, 0.22),
        Vec3::new(0.20, 0.62, 0.20),
        0.05,
        RED,
    );
    mb.add_icosphere(Vec3::new(0.0, 1.01, 0.0), 0.155, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 1.03, 0.0), 0.14, 0.06, 0.025);
    cheeks(&mut mb, Vec3::new(0.0, 0.98, 0.0), 0.125, 0.095, 0.026);
    mb.add_box(Vec3::new(0.135, 0.96, 0.0), Vec3::new(0.04, 0.03, 0.15), BLACK);
    // Shako with brass band, chin strap & tall red plume
    mb.add_cylinder(Vec3::new(0.0, 1.12, 0.0), 0.155, 0.145, 0.30, 10, BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.14, 0.0), 0.162, 0.162, 0.055, 10, GOLD);
    mb.add_box(Vec3::new(0.13, 1.13, 0.0), Vec3::new(0.12, 0.025, 0.22), BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.42, 0.0), 0.055, 0.02, 0.13, 6, RED);
    // Musket with gleaming bayonet levelled at the enemy.
    rod(
        &mut mb,
        Vec3::new(-0.10, 0.70, 0.24),
        Vec3::new(0.62, 0.74, 0.24),
        0.03,
        WOOD_DARK,
    );
    rod(
        &mut mb,
        Vec3::new(0.62, 0.74, 0.24),
        Vec3::new(0.84, 0.75, 0.24),
        0.014,
        SILVER,
    );
    mb.add_box(Vec3::new(0.24, 0.715, 0.24), Vec3::new(0.06, 0.045, 0.055), GOLD);
    mb.build()
}

fn build_nutcracker() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.37, 0.34, 0.075, 12, DEEP_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.07, 0.0), 0.345, 0.345, 0.022, 12, GOLD);
    for z in [-0.12, 0.12] {
        mb.add_box(Vec3::new(0.0, 0.34, z), Vec3::new(0.19, 0.52, 0.17), WHITE);
        mb.add_box(Vec3::new(0.02, 0.16, z), Vec3::new(0.26, 0.20, 0.19), BLACK);
        mb.add_box(Vec3::new(0.02, 0.26, z), Vec3::new(0.265, 0.03, 0.195), GOLD);
    }
    // Royal scarlet coat with gold braiding and coat tails
    mb.add_box(Vec3::new(0.0, 0.82, 0.0), Vec3::new(0.32, 0.48, 0.48), RED);
    mb.add_box(Vec3::new(-0.14, 0.52, 0.0), Vec3::new(0.08, 0.24, 0.44), DEEP_RED);
    mb.add_box(Vec3::new(0.0, 0.60, 0.0), Vec3::new(0.34, 0.085, 0.50), BLACK);
    mb.add_box(Vec3::new(0.17, 0.60, 0.0), Vec3::new(0.035, 0.11, 0.14), GOLD);
    for y in [0.73, 0.85, 0.97] {
        mb.add_box(Vec3::new(0.165, y, 0.0), Vec3::new(0.02, 0.028, 0.28), GOLD);
        for z in [-0.13, 0.13] {
            mb.add_icosphere(Vec3::new(0.175, y, z), 0.028, 0, GOLD);
        }
    }
    for z in [-0.29, 0.29] {
        mb.add_box(Vec3::new(0.0, 1.05, z), Vec3::new(0.25, 0.085, 0.17), GOLD);
        mb.add_box(Vec3::new(0.0, 0.80, z), Vec3::new(0.15, 0.44, 0.13), RED);
        mb.add_box(Vec3::new(0.0, 0.57, z), Vec3::new(0.165, 0.10, 0.145), WHITE);
        mb.add_box(Vec3::new(0.0, 0.62, z), Vec3::new(0.17, 0.03, 0.15), GOLD);
    }
    // The famous jaw, rosy cheeks, wide sculpted mustache & fluffy white hair.
    mb.add_box(Vec3::new(0.0, 1.28, 0.0), Vec3::new(0.36, 0.34, 0.38), SKIN);
    mb.add_box(Vec3::new(0.185, 1.17, 0.0), Vec3::new(0.03, 0.095, 0.26), WHITE);
    mb.add_box(Vec3::new(0.192, 1.17, 0.0), Vec3::new(0.03, 0.022, 0.26), BLACK);
    mb.add_box(Vec3::new(0.10, 1.03, 0.0), Vec3::new(0.26, 0.16, 0.34), WHITE);
    mb.add_box(Vec3::new(0.19, 1.27, 0.0), Vec3::new(0.055, 0.05, 0.34), BLACK);
    eyes(&mut mb, Vec3::new(0.0, 1.36, 0.0), 0.185, 0.09, 0.038);
    cheeks(&mut mb, Vec3::new(0.0, 1.31, 0.0), 0.175, 0.145, 0.042);
    for z in [-0.20, 0.20] {
        mb.add_box(Vec3::new(-0.04, 1.22, z), Vec3::new(0.30, 0.30, 0.045), WHITE);
    }
    // Tall shako & jeweled crown
    mb.add_cylinder(Vec3::new(0.0, 1.45, 0.0), 0.205, 0.225, 0.30, 10, BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.47, 0.0), 0.23, 0.23, 0.065, 10, GOLD);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU;
        let tip = Vec3::new(a.cos() * 0.175, 1.75, a.sin() * 0.175);
        mb.add_cylinder(tip, 0.048, 0.0, 0.14, 4, GOLD);
        let gem = if i % 2 == 0 { RED } else { GREEN };
        mb.add_icosphere(tip + Vec3::Y * 0.135, 0.026, 0, gem);
    }
    // Gleaming sabre held out front.
    rod(
        &mut mb,
        Vec3::new(0.05, 0.62, 0.33),
        Vec3::new(0.84, 1.12, 0.33),
        0.026,
        SILVER,
    );
    mb.add_box(Vec3::new(0.10, 0.65, 0.33), Vec3::new(0.06, 0.18, 0.07), GOLD);
    mb.build()
}

fn build_cannon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(-0.10, 0.30, 0.0), Vec3::new(0.64, 0.13, 0.32), WOOD);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.46, 0.17, 0.0)) * Mat4::from_rotation_z(0.5),
        Vec3::new(0.46, 0.10, 0.18),
        WOOD_DARK,
    );
    // Brass carriage plates
    for z in [-0.165, 0.165] {
        mb.add_box(Vec3::new(-0.08, 0.33, z), Vec3::new(0.58, 0.06, 0.02), BRASS);
    }
    for z in [-0.25, 0.25] {
        wheel(&mut mb, Vec3::new(0.0, 0.27, z), 0.27, 0.075, RED);
        wheel(&mut mb, Vec3::new(0.0, 0.27, z * 1.15), 0.18, 0.03, WOOD_DARK);
        wheel(&mut mb, Vec3::new(0.0, 0.27, z * 1.20), 0.085, 0.055, GOLD);
    }
    let tilt = Mat4::from_translation(Vec3::new(-0.26, 0.46, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2 + 0.42);
    mb.add_cylinder_transformed(tilt, 0.18, 0.13, 0.80, 12, IRON);
    mb.add_cylinder_transformed(
        tilt * Mat4::from_translation(Vec3::Y * 0.72),
        0.165,
        0.165,
        0.09,
        12,
        GOLD,
    );
    mb.add_cylinder_transformed(
        tilt * Mat4::from_translation(Vec3::Y * 0.42),
        0.162,
        0.162,
        0.055,
        12,
        GOLD,
    );
    mb.add_cylinder_transformed(
        tilt * Mat4::from_translation(Vec3::Y * 0.10),
        0.19,
        0.19,
        0.075,
        12,
        GOLD,
    );
    mb.add_icosphere(Vec3::new(-0.32, 0.44, 0.0), 0.17, 1, IRON);
    // Fuse with warm spark tip
    rod(
        &mut mb,
        Vec3::new(-0.32, 0.60, 0.0),
        Vec3::new(-0.44, 0.78, 0.03),
        0.018,
        CREAM,
    );
    mb.add_icosphere(Vec3::new(-0.45, 0.81, 0.03), 0.048, 0, [1.0, 0.65, 0.16]);
    // Neat pyramid of cannonballs.
    for (x, y, z) in [
        (-0.42, 0.07, 0.34),
        (-0.26, 0.07, 0.34),
        (-0.34, 0.07, 0.20),
        (-0.34, 0.18, 0.29),
    ] {
        mb.add_icosphere(Vec3::new(x, y, z), 0.072, 0, BLACK);
    }
    mb.build()
}

fn build_teddy() -> MeshData {
    let mut mb = MeshBuilder::new();
    blob(
        &mut mb,
        Vec3::new(0.0, 0.44, 0.0),
        Vec3::new(0.36, 0.40, 0.40),
        1,
        TEDDY,
    );
    blob(
        &mut mb,
        Vec3::new(0.20, 0.42, 0.0),
        Vec3::new(0.21, 0.27, 0.27),
        1,
        TEDDY_LIGHT,
    );
    mb.add_icosphere(Vec3::new(0.04, 0.98, 0.0), 0.285, 1, TEDDY);
    blob(
        &mut mb,
        Vec3::new(0.26, 0.92, 0.0),
        Vec3::new(0.13, 0.105, 0.14),
        1,
        TEDDY_LIGHT,
    );
    mb.add_icosphere(Vec3::new(0.37, 0.95, 0.0), 0.042, 0, BLACK);
    eyes(&mut mb, Vec3::new(0.04, 1.04, 0.0), 0.25, 0.105, 0.036);
    cheeks(&mut mb, Vec3::new(0.04, 0.97, 0.0), 0.24, 0.17, 0.036);
    for z in [-0.22, 0.22] {
        mb.add_icosphere(Vec3::new(0.0, 1.22, z), 0.115, 1, TEDDY);
        mb.add_icosphere(Vec3::new(0.045, 1.22, z), 0.065, 0, TEDDY_LIGHT);
        blob(
            &mut mb,
            Vec3::new(0.16, 0.12, z * 0.9),
            Vec3::new(0.20, 0.12, 0.135),
            1,
            TEDDY,
        );
        mb.add_icosphere(Vec3::new(0.33, 0.12, z * 0.9), 0.072, 0, TEDDY_LIGHT);
        blob(
            &mut mb,
            Vec3::new(0.20, 0.62, z * 1.6),
            Vec3::new(0.22, 0.105, 0.115),
            1,
            TEDDY,
        );
    }
    // Satin bow tie with golden center knot.
    for z in [-0.09, 0.09] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(0.27, 0.74, 0.0))
                * Mat4::from_rotation_x(if z > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }),
            0.0,
            0.10,
            0.16,
            4,
            RED,
        );
    }
    mb.add_icosphere(Vec3::new(0.285, 0.74, 0.0), 0.048, 0, GOLD);
    mb.build()
}

fn build_jack() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.52, 0.48, 0.52), BLUE);
    mb.add_box(Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.55, 0.04, 0.55), GOLD);
    mb.add_box(Vec3::new(0.0, 0.02, 0.0), Vec3::new(0.55, 0.04, 0.55), GOLD);
    for (x, z, c) in [
        (0.262, 0.0, GOLD),
        (0.0, 0.262, RED),
        (0.0, -0.262, RED),
        (-0.262, 0.0, GOLD),
    ] {
        let size = if x != 0.0 {
            Vec3::new(0.015, 0.28, 0.28)
        } else {
            Vec3::new(0.28, 0.28, 0.015)
        };
        mb.add_box(Vec3::new(x, 0.24, z), size, c);
    }
    // Lid flung open at the back.
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.32, 0.62, 0.0)) * Mat4::from_rotation_z(1.1),
        Vec3::new(0.50, 0.05, 0.52),
        BLUE,
    );
    // Crank.
    rod(
        &mut mb,
        Vec3::new(0.0, 0.26, 0.26),
        Vec3::new(0.0, 0.26, 0.39),
        0.022,
        GOLD,
    );
    mb.add_icosphere(Vec3::new(0.0, 0.31, 0.41), 0.05, 0, RED);
    // Spring coils.
    for i in 0..5 {
        let y = 0.50 + i as f32 * 0.085;
        let off = if i % 2 == 0 { 0.032 } else { -0.032 };
        mb.add_cylinder(Vec3::new(off, y, 0.0), 0.125, 0.125, 0.04, 10, SILVER);
    }
    // Ruffled collar with gold bell tips
    mb.add_cylinder(Vec3::new(0.02, 0.92, 0.0), 0.22, 0.10, 0.16, 8, RED);
    mb.add_cylinder(Vec3::new(0.02, 0.91, 0.0), 0.23, 0.20, 0.035, 8, GOLD);
    mb.add_icosphere(Vec3::new(0.04, 1.20, 0.0), 0.195, 1, WHITE);
    mb.add_icosphere(Vec3::new(0.235, 1.18, 0.0), 0.062, 0, RED);
    eyes(&mut mb, Vec3::new(0.04, 1.25, 0.0), 0.175, 0.075, 0.032);
    cheeks(&mut mb, Vec3::new(0.04, 1.17, 0.0), 0.16, 0.12, 0.032);
    for z in [-0.17, 0.17] {
        mb.add_icosphere(Vec3::new(0.0, 1.24, z), 0.095, 0, [1.0, 0.55, 0.15]);
        rod(
            &mut mb,
            Vec3::new(0.02, 0.98, z),
            Vec3::new(0.30, 1.02, z * 1.9),
            0.042,
            GOLD,
        );
        mb.add_icosphere(Vec3::new(0.32, 1.02, z * 1.9), 0.068, 0, WHITE);
    }
    mb.add_cylinder(Vec3::new(0.02, 1.34, 0.0), 0.155, 0.0, 0.35, 6, GREEN);
    mb.add_icosphere(Vec3::new(0.02, 1.71, 0.0), 0.055, 0, GOLD);
    mb.build()
}

fn build_drummer() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.29, 0.26, 0.06, 12, GREEN);
    mb.add_cylinder(Vec3::new(0.0, 0.055, 0.0), 0.265, 0.265, 0.018, 12, GOLD);
    for z in [-0.08, 0.08] {
        mb.add_box(Vec3::new(-0.04, 0.23, z), Vec3::new(0.13, 0.36, 0.12), WHITE);
        mb.add_box(Vec3::new(-0.02, 0.10, z), Vec3::new(0.20, 0.095, 0.13), BLACK);
    }
    mb.add_box(Vec3::new(-0.04, 0.58, 0.0), Vec3::new(0.22, 0.36, 0.32), BLUE);
    mb.add_box(Vec3::new(0.075, 0.58, 0.0), Vec3::new(0.02, 0.32, 0.20), GOLD);
    mb.add_icosphere(Vec3::new(-0.04, 0.90, 0.0), 0.16, 1, SKIN);
    eyes(&mut mb, Vec3::new(-0.04, 0.92, 0.0), 0.145, 0.065, 0.027);
    cheeks(&mut mb, Vec3::new(-0.04, 0.86, 0.0), 0.125, 0.105, 0.035);
    mb.add_cylinder(Vec3::new(-0.04, 1.00, 0.0), 0.175, 0.155, 0.15, 10, RED);
    mb.add_cylinder(Vec3::new(-0.04, 1.02, 0.0), 0.18, 0.18, 0.03, 10, GOLD);
    mb.add_box(Vec3::new(0.10, 1.01, 0.0), Vec3::new(0.14, 0.03, 0.22), BLACK);
    mb.add_icosphere(Vec3::new(-0.04, 1.18, 0.0), 0.055, 0, GOLD);
    // The drum, slung out front with brass rims.
    let drum = Mat4::from_translation(Vec3::new(0.24, 0.36, 0.0)) * Mat4::from_rotation_z(-0.35);
    mb.add_cylinder_transformed(drum, 0.205, 0.205, 0.24, 12, RED);
    mb.add_cylinder_transformed(
        drum * Mat4::from_translation(Vec3::Y * 0.24),
        0.215,
        0.215,
        0.03,
        12,
        CREAM,
    );
    mb.add_cylinder_transformed(
        drum * Mat4::from_translation(Vec3::Y * -0.02),
        0.22,
        0.22,
        0.04,
        12,
        GOLD,
    );
    mb.add_cylinder_transformed(
        drum * Mat4::from_translation(Vec3::Y * 0.20),
        0.22,
        0.22,
        0.04,
        12,
        GOLD,
    );
    for z in [-0.20, 0.20] {
        rod(
            &mut mb,
            Vec3::new(-0.02, 0.70, z),
            Vec3::new(0.20, 0.66, z * 0.8),
            0.045,
            BLUE,
        );
        rod(
            &mut mb,
            Vec3::new(0.20, 0.72, z * 0.8),
            Vec3::new(0.36, 0.60, z * 0.4),
            0.018,
            WOOD_LIGHT,
        );
        mb.add_icosphere(Vec3::new(0.36, 0.60, z * 0.4), 0.032, 0, CREAM);
    }
    mb.build()
}

fn build_ballerina() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Ornate music-box plinth
    mb.add_cylinder(Vec3::ZERO, 0.32, 0.30, 0.14, 12, [0.52, 0.24, 0.58]);
    mb.add_cylinder(Vec3::new(0.0, 0.14, 0.0), 0.32, 0.32, 0.035, 12, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.01, 0.0), 0.33, 0.33, 0.03, 12, GOLD);
    // Standing en pointe, the other leg out behind.
    rod(
        &mut mb,
        Vec3::new(0.0, 0.17, 0.0),
        Vec3::new(0.0, 0.62, 0.0),
        0.04,
        SKIN,
    );
    rod(
        &mut mb,
        Vec3::new(0.0, 0.62, 0.0),
        Vec3::new(-0.36, 0.50, 0.0),
        0.04,
        SKIN,
    );
    mb.add_icosphere(Vec3::new(0.0, 0.19, 0.0), 0.052, 0, PINK);
    mb.add_icosphere(Vec3::new(-0.38, 0.50, 0.0), 0.052, 0, PINK);
    // Layered shimmering tutu
    mb.add_cylinder(Vec3::new(0.0, 0.59, 0.0), 0.36, 0.10, 0.07, 12, PINK);
    mb.add_cylinder(Vec3::new(0.0, 0.63, 0.0), 0.28, 0.09, 0.06, 12, WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.18, 0.09, 0.04, 12, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.66, 0.0), 0.095, 0.115, 0.26, 10, PINK);
    mb.add_icosphere(Vec3::new(0.0, 1.04, 0.0), 0.135, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 1.06, 0.0), 0.12, 0.05, 0.022);
    cheeks(&mut mb, Vec3::new(0.0, 1.01, 0.0), 0.105, 0.085, 0.022);
    blob(
        &mut mb,
        Vec3::new(-0.04, 1.10, 0.0),
        Vec3::new(0.135, 0.115, 0.145),
        1,
        [0.96, 0.82, 0.36],
    );
    mb.add_icosphere(Vec3::new(-0.08, 1.24, 0.0), 0.075, 0, [0.96, 0.82, 0.36]);
    // Delicate golden tiara
    mb.add_cylinder(Vec3::new(0.06, 1.16, 0.0), 0.06, 0.0, 0.07, 4, GOLD);
    // Arms in a hoop overhead.
    for z in [-1.0_f32, 1.0] {
        rod(
            &mut mb,
            Vec3::new(0.0, 0.90, z * 0.11),
            Vec3::new(0.04, 1.12, z * 0.26),
            0.03,
            SKIN,
        );
        rod(
            &mut mb,
            Vec3::new(0.04, 1.12, z * 0.26),
            Vec3::new(0.06, 1.36, z * 0.05),
            0.03,
            SKIN,
        );
    }
    mb.build()
}

fn build_angel() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.35, 0.09, 0.82, 12, [0.96, 0.96, 1.0]);
    mb.add_cylinder(Vec3::ZERO, 0.37, 0.35, 0.055, 12, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.56, 0.0), 0.18, 0.16, 0.045, 10, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.95, 0.0), 0.155, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 0.97, 0.0), 0.14, 0.06, 0.024);
    cheeks(&mut mb, Vec3::new(0.0, 0.92, 0.0), 0.125, 0.095, 0.024);
    blob(
        &mut mb,
        Vec3::new(-0.05, 0.99, 0.0),
        Vec3::new(0.155, 0.155, 0.175),
        1,
        GOLD,
    );
    // Layered sculpted feathered wings (3 overlapping blades per side).
    for z in [-1.0_f32, 1.0] {
        let feathers = [
            (
                Vec3::new(-0.14, 0.84, z * 0.22),
                Vec3::new(0.05, 0.12, 0.38),
                0.45,
                WHITE,
            ),
            (
                Vec3::new(-0.19, 0.70, z * 0.26),
                Vec3::new(0.045, 0.11, 0.34),
                0.15,
                [0.92, 0.95, 1.0],
            ),
            (
                Vec3::new(-0.20, 0.55, z * 0.22),
                Vec3::new(0.04, 0.09, 0.26),
                -0.18,
                [0.88, 0.92, 1.0],
            ),
        ];
        for (pos, size, roll, col) in feathers {
            let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(-z * 0.38) * Mat4::from_rotation_x(z * roll);
            mb.add_box_transformed(m, size, col);
        }
        rod(
            &mut mb,
            Vec3::new(0.0, 0.75, z * 0.10),
            Vec3::new(0.22, 0.63, z * 0.05),
            0.035,
            [0.96, 0.96, 1.0],
        );
    }
    // Candle held out front.
    mb.add_cylinder(Vec3::new(0.24, 0.56, 0.0), 0.055, 0.04, 0.03, 8, GOLD);
    mb.add_cylinder(Vec3::new(0.24, 0.59, 0.0), 0.03, 0.03, 0.15, 8, CREAM);
    mb.add_cylinder(Vec3::new(0.24, 0.74, 0.0), 0.038, 0.0, 0.10, 6, [1.0, 0.76, 0.22]);
    mb.build()
}

fn build_doll() -> MeshData {
    let mut mb = MeshBuilder::new();
    blob(&mut mb, Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.40, 0.44, 0.40), 1, RED);
    blob(&mut mb, Vec3::new(0.0, 0.96, 0.0), Vec3::new(0.29, 0.30, 0.29), 1, RED);
    mb.add_cylinder(Vec3::ZERO, 0.35, 0.37, 0.08, 12, DEEP_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.70, 0.0), 0.315, 0.315, 0.055, 12, GOLD);
    blob(
        &mut mb,
        Vec3::new(0.19, 0.98, 0.0),
        Vec3::new(0.145, 0.20, 0.195),
        1,
        SKIN,
    );
    eyes(&mut mb, Vec3::new(0.19, 1.02, 0.0), 0.135, 0.07, 0.026);
    cheeks(&mut mb, Vec3::new(0.19, 0.94, 0.0), 0.12, 0.11, 0.036);
    blob(
        &mut mb,
        Vec3::new(0.26, 0.42, 0.0),
        Vec3::new(0.175, 0.27, 0.245),
        1,
        CREAM,
    );
    for (y, z, c) in [
        (0.52, 0.0, GOLD),
        (0.38, -0.09, GREEN),
        (0.38, 0.09, BLUE),
        (0.28, 0.0, PINK),
    ] {
        mb.add_icosphere(Vec3::new(0.425, y, z), 0.048, 0, c);
    }
    mb.build()
}

fn build_robot() -> MeshData {
    let mut mb = MeshBuilder::new();
    for z in [-0.14, 0.14] {
        mb.add_box(Vec3::new(0.0, 0.16, z), Vec3::new(0.18, 0.32, 0.16), IRON);
        mb.add_box(Vec3::new(0.05, 0.05, z), Vec3::new(0.30, 0.10, 0.20), TIN);
    }
    mb.add_box(Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.40, 0.56, 0.52), TIN);
    mb.add_box(
        Vec3::new(0.205, 0.66, 0.0),
        Vec3::new(0.025, 0.28, 0.34),
        [0.14, 0.22, 0.32],
    );
    for (z, c) in [(-0.10, RED), (0.0, GOLD), (0.10, GREEN)] {
        mb.add_icosphere(Vec3::new(0.225, 0.70, z), 0.042, 0, c);
    }
    for z in [-0.32, 0.32] {
        rod(&mut mb, Vec3::new(0.0, 0.80, z), Vec3::new(0.26, 0.56, z), 0.055, IRON);
        mb.add_box(Vec3::new(0.30, 0.54, z), Vec3::new(0.12, 0.12, 0.14), RED);
    }
    mb.add_box(Vec3::new(0.0, 1.10, 0.0), Vec3::new(0.34, 0.34, 0.40), SILVER);
    for z in [-0.10, 0.10] {
        mb.add_icosphere(Vec3::new(0.17, 1.14, z), 0.062, 0, [1.0, 0.86, 0.3]);
        mb.add_icosphere(Vec3::new(0.22, 1.14, z), 0.028, 0, BLACK);
    }
    mb.add_box(Vec3::new(0.175, 1.00, 0.0), Vec3::new(0.02, 0.045, 0.24), BLACK);
    rod(
        &mut mb,
        Vec3::new(0.0, 1.27, 0.0),
        Vec3::new(0.0, 1.46, 0.0),
        0.022,
        IRON,
    );
    mb.add_icosphere(Vec3::new(0.0, 1.50, 0.0), 0.065, 0, RED);
    // The wind-up key in his back.
    rod(
        &mut mb,
        Vec3::new(-0.20, 0.66, 0.0),
        Vec3::new(-0.42, 0.66, 0.0),
        0.032,
        GOLD,
    );
    for y in [0.55, 0.77] {
        wheel(&mut mb, Vec3::new(-0.44, y, 0.0), 0.105, 0.042, GOLD);
    }
    mb.build()
}

fn build_horse() -> MeshData {
    let mut mb = MeshBuilder::new();
    for z in [-0.20, 0.20] {
        let pts = [
            Vec3::new(-0.52, 0.16, z),
            Vec3::new(-0.28, 0.04, z),
            Vec3::new(0.28, 0.04, z),
            Vec3::new(0.52, 0.16, z),
        ];
        for w in pts.windows(2) {
            rod(&mut mb, w[0], w[1], 0.042, RED);
        }
        for x in [-0.24, 0.24] {
            rod(
                &mut mb,
                Vec3::new(x, 0.06, z),
                Vec3::new(x * 0.8, 0.50, z * 0.7),
                0.052,
                WOOD_LIGHT,
            );
        }
    }
    blob(
        &mut mb,
        Vec3::new(0.0, 0.64, 0.0),
        Vec3::new(0.41, 0.22, 0.20),
        1,
        WOOD_LIGHT,
    );
    mb.add_box(Vec3::new(-0.02, 0.84, 0.0), Vec3::new(0.32, 0.065, 0.31), RED);
    mb.add_box(Vec3::new(-0.02, 0.875, 0.0), Vec3::new(0.22, 0.025, 0.33), GOLD);
    rod(
        &mut mb,
        Vec3::new(0.26, 0.70, 0.0),
        Vec3::new(0.42, 1.10, 0.0),
        0.115,
        WOOD_LIGHT,
    );
    blob(
        &mut mb,
        Vec3::new(0.52, 1.16, 0.0),
        Vec3::new(0.21, 0.125, 0.115),
        1,
        WOOD_LIGHT,
    );
    eyes(&mut mb, Vec3::new(0.50, 1.22, 0.0), 0.04, 0.105, 0.03);
    for z in [-0.07, 0.07] {
        mb.add_cylinder(Vec3::new(0.40, 1.24, z), 0.042, 0.0, 0.135, 4, WOOD);
    }
    for (i, y) in [0.80, 0.92, 1.04, 1.16].into_iter().enumerate() {
        mb.add_box(
            Vec3::new(0.24 + i as f32 * 0.04, y, 0.0),
            Vec3::new(0.105, 0.125, 0.055),
            WOOD_DARK,
        );
    }
    rod(
        &mut mb,
        Vec3::new(-0.38, 0.70, 0.0),
        Vec3::new(-0.59, 0.44, 0.0),
        0.045,
        WOOD_DARK,
    );
    mb.build()
}

fn build_gingerbread() -> MeshData {
    let mut mb = MeshBuilder::new();
    const GINGER: Rgb = [0.72, 0.43, 0.20];
    mb.add_box(Vec3::new(0.0, 0.52, 0.0), Vec3::new(0.14, 0.46, 0.40), GINGER);
    for z in [-0.12, 0.12] {
        mb.add_box(Vec3::new(0.0, 0.16, z), Vec3::new(0.14, 0.32, 0.17), GINGER);
    }
    for z in [-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.0, 0.62, z * 0.33)) * Mat4::from_rotation_x(z * 0.5),
            Vec3::new(0.14, 0.15, 0.34),
            GINGER,
        );
    }
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-0.07, 0.98, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2),
        0.24,
        0.24,
        0.14,
        12,
        GINGER,
    );
    eyes(&mut mb, Vec3::new(0.0, 1.02, 0.0), 0.08, 0.09, 0.032);
    cheeks(&mut mb, Vec3::new(0.0, 0.96, 0.0), 0.075, 0.14, 0.028);
    mb.add_box(Vec3::new(0.075, 0.90, 0.0), Vec3::new(0.02, 0.03, 0.16), WHITE);
    for (y, c) in [(0.64, RED), (0.50, GREEN), (0.36, WHITE)] {
        mb.add_icosphere(Vec3::new(0.08, y, 0.0), 0.042, 0, c);
    }
    for z in [-0.12, 0.12] {
        mb.add_box(Vec3::new(0.075, 0.06, z), Vec3::new(0.02, 0.032, 0.17), WHITE);
    }
    mb.build()
}

pub fn build_toy(kind: ToyKind) -> MeshData {
    match kind {
        ToyKind::Soldier => build_soldier(),
        ToyKind::Nutcracker => build_nutcracker(),
        ToyKind::Cannon => build_cannon(),
        ToyKind::Teddy => build_teddy(),
        ToyKind::Jack => build_jack(),
        ToyKind::Drummer => build_drummer(),
        ToyKind::Ballerina => build_ballerina(),
        ToyKind::Angel => build_angel(),
        ToyKind::Doll => build_doll(),
        ToyKind::Robot => build_robot(),
        ToyKind::Horse => build_horse(),
        ToyKind::Gingerbread => build_gingerbread(),
    }
}

/// Angel's halo, drawn separately so it can glow.
pub fn build_halo() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 14;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        rod(
            &mut mb,
            Vec3::new(a0.cos() * 0.16, 0.0, a0.sin() * 0.16),
            Vec3::new(a1.cos() * 0.16, 0.0, a1.sin() * 0.16),
            0.02,
            WHITE,
        );
    }
    mb.build()
}

// --- 8 Bespoke 3D Trinkets ------------------------------------------------------------------

pub fn build_trinket(trinket: Trinket) -> MeshData {
    let mut mb = MeshBuilder::new();
    match trinket {
        Trinket::Sword => {
            // Peppermint Sword: candy-cane striped blade + gold hilt standing upright on a slight heroic tilt.
            let m = Mat4::from_translation(Vec3::new(0.0, 0.08, 0.0)) * Mat4::from_rotation_z(-0.22);
            mb.add_cylinder_transformed(m, 0.055, 0.045, 0.22, 8, DEEP_RED);
            mb.add_icosphere(m.transform_point3(Vec3::ZERO), 0.068, 0, GOLD);
            mb.add_box_transformed(
                m * Mat4::from_translation(Vec3::Y * 0.22),
                Vec3::new(0.38, 0.065, 0.09),
                GOLD,
            );
            for i in 0..5 {
                let c = if i % 2 == 0 { RED } else { WHITE };
                mb.add_box_transformed(
                    m * Mat4::from_translation(Vec3::Y * (0.31 + i as f32 * 0.115)),
                    Vec3::new(0.11 - i as f32 * 0.008, 0.115, 0.042),
                    c,
                );
            }
            mb.add_cylinder_transformed(m * Mat4::from_translation(Vec3::Y * 0.84), 0.065, 0.0, 0.18, 4, RED);
        }
        Trinket::Thimble => {
            // Thimble Helmet: gleaming metallic upturned thimble with gold rim & festive red plume.
            mb.add_cylinder(Vec3::new(0.0, 0.02, 0.0), 0.30, 0.29, 0.075, 14, GOLD);
            mb.add_cylinder(Vec3::new(0.0, 0.09, 0.0), 0.28, 0.21, 0.44, 14, SILVER);
            blob(
                &mut mb,
                Vec3::new(0.0, 0.53, 0.0),
                Vec3::new(0.21, 0.12, 0.21),
                1,
                SILVER,
            );
            // Embossed metallic dimples around crown
            for row in [0.22, 0.36] {
                let r = if row < 0.3 { 0.265 } else { 0.24 };
                for i in 0..8 {
                    let a = i as f32 / 8.0 * TAU + row;
                    mb.add_icosphere(Vec3::new(a.cos() * r, row, a.sin() * r), 0.028, 0, TIN);
                }
            }
            mb.add_cylinder(Vec3::new(0.0, 0.64, 0.0), 0.06, 0.015, 0.16, 6, RED);
        }
        Trinket::Cracker => {
            // Party Cracker: tilted festive crimson-and-gold pinched Christmas cracker.
            let m = Mat4::from_translation(Vec3::new(0.0, 0.36, 0.0)) * Mat4::from_rotation_z(-0.55);
            mb.add_cylinder_transformed(m * Mat4::from_translation(Vec3::Y * -0.22), 0.15, 0.15, 0.44, 10, RED);
            mb.add_cylinder_transformed(m * Mat4::from_translation(Vec3::Y * -0.05), 0.16, 0.16, 0.10, 10, GOLD);
            // Pinched necks & flared scalloped ends
            for sign in [-1.0_f32, 1.0] {
                let neck = m * Mat4::from_translation(Vec3::Y * (sign * 0.22));
                let dir = if sign > 0.0 { 1.0 } else { -1.0 };
                mb.add_cylinder_transformed(
                    neck * Mat4::from_translation(Vec3::Y * (if dir > 0.0 { 0.0 } else { -0.08 })),
                    if dir > 0.0 { 0.14 } else { 0.055 },
                    if dir > 0.0 { 0.055 } else { 0.14 },
                    0.08,
                    10,
                    GOLD,
                );
                mb.add_cylinder_transformed(
                    neck * Mat4::from_translation(Vec3::Y * (if dir > 0.0 { 0.08 } else { -0.26 })),
                    if dir > 0.0 { 0.055 } else { 0.18 },
                    if dir > 0.0 { 0.18 } else { 0.055 },
                    0.18,
                    10,
                    if sign > 0.0 { RED } else { DEEP_RED },
                );
            }
        }
        Trinket::Bubble => {
            // Bubble Wrap: tilted cluster of glossy cyan/ice air cushions in a sky-blue sheet.
            let m = Mat4::from_translation(Vec3::new(0.0, 0.38, 0.0)) * Mat4::from_rotation_x(-0.22);
            mb.add_box_transformed(m, Vec3::new(0.62, 0.56, 0.08), [0.38, 0.78, 0.98]);
            for ix in -1..=1 {
                for iy in -1..=1 {
                    let p = m.transform_point3(Vec3::new(ix as f32 * 0.17, iy as f32 * 0.16, 0.06));
                    mb.add_icosphere(p, 0.082, 1, [0.74, 0.95, 1.0]);
                    let p2 = m.transform_point3(Vec3::new(ix as f32 * 0.17, iy as f32 * 0.16, -0.06));
                    mb.add_icosphere(p2, 0.075, 0, [0.58, 0.88, 1.0]);
                }
            }
        }
        Trinket::Cookie => {
            // Gingerbread Cookie: chunky iced cookie figure medallion on a gold pastry doily!
            const GINGER: Rgb = [0.74, 0.44, 0.20];
            mb.add_cylinder(Vec3::ZERO, 0.32, 0.32, 0.03, 12, CREAM);
            let m = Mat4::from_translation(Vec3::new(0.0, 0.03, 0.0));
            mb.add_box_transformed(
                m * Mat4::from_translation(Vec3::new(0.0, 0.28, 0.0)),
                Vec3::new(0.30, 0.30, 0.11),
                GINGER,
            );
            for x in [-0.08, 0.08] {
                mb.add_box_transformed(
                    m * Mat4::from_translation(Vec3::new(x, 0.09, 0.0)),
                    Vec3::new(0.11, 0.18, 0.11),
                    GINGER,
                );
            }
            for x in [-0.21, 0.21] {
                mb.add_box_transformed(
                    m * Mat4::from_translation(Vec3::new(x, 0.34, 0.0)),
                    Vec3::new(0.18, 0.10, 0.11),
                    GINGER,
                );
            }
            mb.add_cylinder_transformed(
                m * Mat4::from_translation(Vec3::new(0.0, 0.56, -0.055)) * Mat4::from_rotation_x(FRAC_PI_2),
                0.17,
                0.17,
                0.11,
                12,
                GINGER,
            );
            // Icing face & gumdrops facing +Z so it reads clearly on the shelf
            for x in [-0.055, 0.055] {
                mb.add_icosphere(Vec3::new(x, 0.61, 0.065), 0.024, 0, WHITE);
            }
            mb.add_box(Vec3::new(0.0, 0.52, 0.065), Vec3::new(0.11, 0.024, 0.02), WHITE);
            for (y, c) in [(0.38, RED), (0.28, GREEN), (0.18, GOLD)] {
                mb.add_icosphere(Vec3::new(0.0, y, 0.065), 0.034, 0, c);
            }
        }
        Trinket::Tinsel => {
            // Tinsel Whip: festive handle + glittering coiled emerald & silver garland spiral!
            rod(
                &mut mb,
                Vec3::new(-0.18, 0.04, 0.0),
                Vec3::new(-0.08, 0.42, 0.0),
                0.045,
                RED,
            );
            mb.add_icosphere(Vec3::new(-0.18, 0.04, 0.0), 0.055, 0, GOLD);
            let n = 16;
            for i in 0..n {
                let u = i as f32 / (n - 1) as f32;
                let a = u * TAU * 1.65;
                let r = 0.22 * (1.0 - 0.35 * u);
                let p = Vec3::new(0.06 + a.cos() * r, 0.28 + u * 0.52, a.sin() * r * 0.7);
                let c = if i % 3 == 0 {
                    SILVER
                } else if i % 3 == 1 {
                    [0.22, 0.94, 0.50]
                } else {
                    GOLD
                };
                mb.add_icosphere(p, 0.062 - 0.015 * u, 0, c);
            }
        }
        Trinket::Cocoa => {
            // Hot Cocoa: cozy crimson mug, handle, rich cocoa top, floating marshmallows & candy cane!
            mb.add_cylinder(Vec3::ZERO, 0.24, 0.26, 0.46, 12, RED);
            mb.add_cylinder(Vec3::new(0.0, 0.43, 0.0), 0.27, 0.27, 0.045, 12, GOLD);
            mb.add_cylinder(Vec3::new(0.0, 0.45, 0.0), 0.225, 0.225, 0.025, 12, [0.26, 0.13, 0.08]);
            // Handle on +X
            rod(
                &mut mb,
                Vec3::new(0.24, 0.36, 0.0),
                Vec3::new(0.38, 0.32, 0.0),
                0.036,
                RED,
            );
            rod(
                &mut mb,
                Vec3::new(0.38, 0.32, 0.0),
                Vec3::new(0.38, 0.14, 0.0),
                0.036,
                RED,
            );
            rod(
                &mut mb,
                Vec3::new(0.38, 0.14, 0.0),
                Vec3::new(0.23, 0.10, 0.0),
                0.036,
                RED,
            );
            // Marshmallows
            for (x, z) in [(-0.07, 0.05), (0.08, 0.04), (0.0, -0.08)] {
                mb.add_cylinder(Vec3::new(x, 0.47, z), 0.055, 0.055, 0.075, 8, WHITE);
            }
            // Candy cane stirrer poking out
            rod(
                &mut mb,
                Vec3::new(-0.06, 0.46, -0.02),
                Vec3::new(-0.20, 0.72, 0.0),
                0.025,
                WHITE,
            );
            rod(
                &mut mb,
                Vec3::new(-0.20, 0.72, 0.0),
                Vec3::new(-0.27, 0.67, 0.0),
                0.025,
                RED,
            );
        }
        Trinket::Key => {
            // Wind-up Key: oversized gleaming antique brass clockwork butterfly key!
            mb.add_cylinder(Vec3::ZERO, 0.075, 0.075, 0.09, 10, BRASS);
            mb.add_cylinder(Vec3::new(0.0, 0.09, 0.0), 0.045, 0.045, 0.42, 10, GOLD);
            for x in [-0.19, 0.19] {
                wheel(&mut mb, Vec3::new(x, 0.56, 0.0), 0.18, 0.06, GOLD);
                wheel(&mut mb, Vec3::new(x, 0.56, 0.0), 0.09, 0.072, MAHOGANY);
            }
            mb.add_icosphere(Vec3::new(0.0, 0.52, 0.0), 0.08, 0, GOLD);
        }
    }
    mb.build()
}

// --- The mice -------------------------------------------------------------------------------

/// A mouse standing upright, facing +X. `fur`/`belly` let rats and the King differ.
fn mouse_body(mb: &mut MeshBuilder, fur: Rgb, belly: Rgb) {
    blob(mb, Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.24, 0.30, 0.25), 1, fur);
    blob(mb, Vec3::new(0.12, 0.32, 0.0), Vec3::new(0.15, 0.22, 0.18), 0, belly);
    mb.add_icosphere(Vec3::new(0.06, 0.72, 0.0), 0.20, 1, fur);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(0.18, 0.68, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2),
        0.12,
        0.03,
        0.20,
        6,
        fur,
    );
    mb.add_icosphere(Vec3::new(0.39, 0.68, 0.0), 0.042, 0, EAR);
    eyes(mb, Vec3::new(0.06, 0.78, 0.0), 0.165, 0.09, 0.033);
    for z in [-0.20, 0.20] {
        blob(mb, Vec3::new(-0.02, 0.92, z), Vec3::new(0.04, 0.13, 0.13), 0, fur);
        blob(mb, Vec3::new(0.005, 0.92, z), Vec3::new(0.03, 0.09, 0.09), 0, EAR);
        blob(mb, Vec3::new(0.08, 0.06, z * 0.7), Vec3::new(0.13, 0.06, 0.08), 0, EAR);
        rod(
            mb,
            Vec3::new(0.06, 0.46, z * 0.9),
            Vec3::new(0.24, 0.40, z * 0.8),
            0.04,
            fur,
        );
    }
    let pts = [
        Vec3::new(-0.20, 0.14, 0.0),
        Vec3::new(-0.42, 0.10, 0.04),
        Vec3::new(-0.56, 0.24, 0.02),
        Vec3::new(-0.52, 0.42, -0.02),
    ];
    for w in pts.windows(2) {
        rod(mb, w[0], w[1], 0.025, EAR);
    }
}

fn build_mouse() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, FUR, FUR_LIGHT);
    mb.add_cylinder(Vec3::new(0.04, 0.88, 0.0), 0.16, 0.0, 0.20, 4, [0.30, 0.54, 0.88]);
    rod(
        &mut mb,
        Vec3::new(0.22, 0.38, 0.17),
        Vec3::new(0.56, 0.62, 0.17),
        0.015,
        SILVER,
    );
    mb.add_icosphere(Vec3::new(0.22, 0.38, 0.17), 0.038, 0, RED);
    mb.build()
}

fn build_shield_mouse() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, FUR, FUR_LIGHT);
    mb.add_cylinder(Vec3::new(0.04, 0.84, 0.0), 0.195, 0.155, 0.23, 10, SILVER);
    mb.add_cylinder(Vec3::new(0.04, 0.84, 0.0), 0.21, 0.21, 0.042, 10, GOLD);
    let m = Mat4::from_translation(Vec3::new(0.30, 0.38, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2);
    mb.add_cylinder_transformed(m, 0.28, 0.28, 0.055, 12, [0.68, 0.24, 0.18]);
    mb.add_cylinder_transformed(
        m * Mat4::from_translation(Vec3::Y * 0.055),
        0.21,
        0.21,
        0.016,
        12,
        [0.84, 0.38, 0.26],
    );
    for (y, z) in [(0.44, 0.06), (0.44, -0.06), (0.32, 0.06), (0.32, -0.06)] {
        mb.add_icosphere(Vec3::new(0.375, y, z), 0.025, 0, BLACK);
    }
    mb.build()
}

fn build_slinger() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.64, 0.54, 0.44], [0.88, 0.80, 0.68]);
    mb.add_cylinder(Vec3::new(0.06, 0.80, 0.0), 0.205, 0.19, 0.07, 10, RED);
    rod(
        &mut mb,
        Vec3::new(0.26, 0.30, 0.16),
        Vec3::new(0.26, 0.54, 0.16),
        0.022,
        WOOD,
    );
    rod(
        &mut mb,
        Vec3::new(0.26, 0.54, 0.16),
        Vec3::new(0.26, 0.70, 0.07),
        0.018,
        WOOD,
    );
    rod(
        &mut mb,
        Vec3::new(0.26, 0.54, 0.16),
        Vec3::new(0.26, 0.70, 0.25),
        0.018,
        WOOD,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.16, 0.70, 0.16)) * Mat4::from_rotation_z(0.4),
        Vec3::new(0.12, 0.09, 0.10),
        CHEESE,
    );
    mb.add_box(Vec3::new(0.10, 0.06, -0.26), Vec3::new(0.20, 0.12, 0.16), CHEESE);
    mb.build()
}

fn build_brute() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, FUR_DARK, [0.54, 0.48, 0.48]);
    mb.add_box(Vec3::new(0.215, 0.79, 0.09), Vec3::new(0.03, 0.08, 0.09), BLACK);
    mb.add_box(Vec3::new(0.10, 0.84, 0.0), Vec3::new(0.30, 0.025, 0.42), BLACK);
    mb.add_icosphere(Vec3::new(-0.02, 1.03, -0.20), 0.038, 0, GOLD);
    rod(
        &mut mb,
        Vec3::new(0.20, 0.34, 0.20),
        Vec3::new(0.50, 0.92, 0.20),
        0.038,
        WOOD_LIGHT,
    );
    mb.add_icosphere(Vec3::new(0.52, 0.96, 0.20), 0.085, 0, RED);
    for z in [-0.05, 0.05] {
        mb.add_box(Vec3::new(0.36, 0.62, z), Vec3::new(0.03, 0.06, 0.04), WHITE);
    }
    mb.build()
}

fn build_bomber() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.52, 0.48, 0.46], [0.80, 0.76, 0.72]);
    mb.add_box(Vec3::new(0.10, 0.80, 0.0), Vec3::new(0.26, 0.05, 0.40), WOOD_DARK);
    for z in [-0.09, 0.09] {
        mb.add_icosphere(Vec3::new(0.24, 0.79, z), 0.058, 0, [0.52, 0.88, 1.0]);
    }
    let tilt = Mat4::from_translation(Vec3::new(-0.24, 0.18, 0.0)) * Mat4::from_rotation_z(0.25);
    mb.add_cylinder_transformed(tilt, 0.135, 0.135, 0.82, 10, RED);
    for y in [0.14, 0.40, 0.66] {
        mb.add_cylinder_transformed(tilt * Mat4::from_translation(Vec3::Y * y), 0.142, 0.142, 0.06, 10, GOLD);
    }
    rod(
        &mut mb,
        Vec3::new(-0.44, 0.96, 0.0),
        Vec3::new(-0.50, 1.15, 0.04),
        0.016,
        WHITE,
    );
    mb.add_icosphere(Vec3::new(-0.51, 1.18, 0.04), 0.055, 0, [1.0, 0.72, 0.2]);
    mb.build()
}

fn build_king() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.40, 0.36, 0.46], [0.72, 0.68, 0.76]);
    // Fierce amber eyes
    for z in [-0.09, 0.09] {
        mb.add_icosphere(Vec3::new(0.23, 0.785, z), 0.036, 0, [1.0, 0.78, 0.20]);
    }
    // Royal velvet ermine-trimmed cloak with black ermine spots
    mb.add_cylinder(Vec3::new(-0.10, 0.02, 0.0), 0.39, 0.21, 0.65, 10, DEEP_RED);
    mb.add_cylinder(Vec3::new(-0.10, 0.02, 0.0), 0.405, 0.39, 0.08, 10, WHITE);
    mb.add_cylinder(Vec3::new(-0.02, 0.58, 0.0), 0.24, 0.26, 0.08, 10, WHITE);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU;
        mb.add_icosphere(Vec3::new(-0.10 + a.cos() * 0.39, 0.06, a.sin() * 0.39), 0.018, 0, BLACK);
    }
    // Jeweled royal crown with crimson velvet cap
    mb.add_cylinder(Vec3::new(0.04, 0.88, 0.0), 0.175, 0.205, 0.11, 10, GOLD);
    blob(
        &mut mb,
        Vec3::new(0.04, 0.99, 0.0),
        Vec3::new(0.14, 0.09, 0.14),
        0,
        DEEP_RED,
    );
    for i in 0..5 {
        let a = i as f32 / 5.0 * TAU;
        let base = Vec3::new(0.04 + a.cos() * 0.16, 0.98, a.sin() * 0.16);
        mb.add_cylinder(base, 0.048, 0.0, 0.15, 4, GOLD);
        mb.add_icosphere(base + Vec3::Y * 0.15, 0.028, 0, RED);
    }
    // Sceptre: gleaming four-tine silver dinner-fork trident.
    rod(
        &mut mb,
        Vec3::new(0.26, 0.04, 0.22),
        Vec3::new(0.26, 0.99, 0.22),
        0.024,
        SILVER,
    );
    for z in [0.14, 0.193, 0.247, 0.30] {
        rod(
            &mut mb,
            Vec3::new(0.26, 0.99, z),
            Vec3::new(0.26, 1.22, z),
            0.013,
            SILVER,
        );
    }
    mb.add_box(Vec3::new(0.26, 0.99, 0.22), Vec3::new(0.032, 0.038, 0.19), SILVER);
    mb.build()
}

pub fn build_mouse_kind(kind: MouseKind) -> MeshData {
    match kind {
        MouseKind::Mouse | MouseKind::Pip => build_mouse(),
        MouseKind::Shield => build_shield_mouse(),
        MouseKind::Slinger => build_slinger(),
        MouseKind::Brute => build_brute(),
        MouseKind::Bomber => build_bomber(),
        MouseKind::King => build_king(),
    }
}

/// How much bigger than a trooper each mouse is drawn.
pub fn mouse_scale(kind: MouseKind) -> f32 {
    match kind {
        MouseKind::Pip => 0.66,
        MouseKind::Brute => 1.55,
        MouseKind::Bomber => 0.9,
        MouseKind::King => 1.9,
        _ => 1.0,
    }
}

/// Rough height of a figure's head, for bars and popups.
pub fn toy_height(kind: ToyKind) -> f32 {
    match kind {
        ToyKind::Nutcracker => 1.95,
        ToyKind::Jack => 1.80,
        ToyKind::Soldier => 1.55,
        ToyKind::Cannon => 0.85,
        ToyKind::Ballerina => 1.50,
        ToyKind::Robot => 1.58,
        ToyKind::Doll | ToyKind::Gingerbread => 1.30,
        _ => 1.40,
    }
}

pub fn mouse_height(kind: MouseKind) -> f32 {
    0.98 * mouse_scale(kind) + 0.05
}

// --- The Victorian Christmas Eve Parlor -----------------------------------------------------

/// Tree position: right corner, framed clearly with its topper below the top-right UI buttons.
pub const TREE: Vec3 = Vec3::new(8.05, 0.0, -2.55);

/// Twinkling bulbs across both the Christmas tree AND the draped parlor garlands.
pub fn tree_bulbs() -> Vec<(Vec3, usize)> {
    let mut out = Vec::new();
    let tiers = [(0.85, 2.05), (1.75, 1.62), (2.65, 1.22), (3.48, 0.82), (4.22, 0.45)];
    let mut ci = 0;
    for (ti, (y, r)) in tiers.iter().enumerate() {
        let n = 10usize.saturating_sub(ti * 2).max(4);
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU + ti as f32 * 0.55;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            if dir.x > 0.5 && dir.z < 0.25 {
                continue;
            }
            out.push((
                TREE + Vec3::new(dir.x * r * 0.88, *y + 0.10, dir.z * r * 0.88),
                ci % BULB_COLORS.len(),
            ));
            ci += 1;
        }
    }
    // Warm fairy lights along the heirloom gallery top cornice.
    let (sx0, sx1) = (shelf_x(0) - 0.72, shelf_x(4) + 0.72);
    for i in 0..9 {
        let u = i as f32 / 8.0;
        let x = sx0 + (sx1 - sx0) * u;
        let sag = -0.08 * (u * PI * 4.0).sin().abs();
        out.push((
            Vec3::new(x, SHELF_Y + 1.98 + sag, SHELF_Z - 0.28),
            (ci + i) % BULB_COLORS.len(),
        ));
    }
    // Fairy lights draped along the upper parlor cornice across the fireplace & windows.
    for i in 0..14 {
        let u = i as f32 / 13.0;
        let x = -8.8 + u * 16.2;
        let sag = -0.18 * (u * PI * 5.0).sin().abs();
        out.push((Vec3::new(x, 5.05 + sag, WALL_Z + 0.22), (ci + i) % BULB_COLORS.len()));
    }
    // Mantel garland fairy lights.
    for i in 0..7 {
        let u = i as f32 / 6.0;
        let x = FIRE_X - 1.32 + u * 2.64;
        let sag = -0.07 * (u * PI * 2.0).sin().abs();
        out.push((
            Vec3::new(x, 2.02 + sag, WALL_Z + 1.02),
            (ci + i * 2) % BULB_COLORS.len(),
        ));
    }
    out
}

pub fn tree_top() -> Vec3 {
    TREE + Vec3::new(0.0, 5.15, 0.0)
}

/// World positions of animated flames: fireplace fire tongues + mantel candles + gallery lanterns.
pub fn flame_spots() -> Vec<(Vec3, f32, bool)> {
    let fz = WALL_Z + 0.52;
    let (sx0, sx1) = (shelf_x(0) - 0.76, shelf_x(4) + 0.76);
    vec![
        // Crackling fireplace flames (large, warm hearth)
        (Vec3::new(FIRE_X, 0.34, fz), 0.34, true),
        (Vec3::new(FIRE_X - 0.30, 0.28, fz + 0.05), 0.24, true),
        (Vec3::new(FIRE_X + 0.30, 0.28, fz + 0.03), 0.25, true),
        (Vec3::new(FIRE_X - 0.14, 0.36, fz - 0.04), 0.22, true),
        (Vec3::new(FIRE_X + 0.15, 0.34, fz - 0.03), 0.21, true),
        // Mantel candlestick flames
        (Vec3::new(FIRE_X - 1.15, 2.50, WALL_Z + 0.80), 0.11, false),
        (Vec3::new(FIRE_X + 1.15, 2.50, WALL_Z + 0.80), 0.11, false),
        // Toyshop gallery brass sconce lanterns
        (Vec3::new(sx0 - 0.08, SHELF_Y + 1.48, SHELF_Z - 0.24), 0.13, false),
        (Vec3::new(sx1 + 0.08, SHELF_Y + 1.48, SHELF_Z - 0.24), 0.13, false),
    ]
}

fn present(mb: &mut MeshBuilder, pos: Vec3, size: Vec3, yaw: f32, paper: Rgb, ribbon: Rgb) {
    let m = Mat4::from_translation(pos + Vec3::Y * size.y * 0.5) * Mat4::from_rotation_y(yaw);
    mb.add_box_transformed(m, size, paper);
    // Slightly overhanging gift lid
    let lid = Mat4::from_translation(pos + Vec3::Y * (size.y - 0.06)) * Mat4::from_rotation_y(yaw);
    mb.add_box_transformed(lid, Vec3::new(size.x + 0.05, 0.14, size.z + 0.05), paper);
    // Crisp cross ribbons
    mb.add_box_transformed(m, Vec3::new(size.x + 0.06, size.y + 0.03, size.z * 0.16), ribbon);
    mb.add_box_transformed(m, Vec3::new(size.x * 0.16, size.y + 0.03, size.z + 0.06), ribbon);
    // Sculpted double-loop bow on top
    let bow = Mat4::from_translation(pos + Vec3::Y * (size.y + 0.08)) * Mat4::from_rotation_y(yaw);
    for side in [-1.0_f32, 1.0] {
        let bm = bow
            * Mat4::from_translation(Vec3::new(side * size.x * 0.13, 0.02, 0.0))
            * Mat4::from_rotation_z(-side * 0.45);
        mb.add_box_transformed(bm, Vec3::new(size.x * 0.22, 0.09, size.z * 0.14), ribbon);
    }
    mb.add_icosphere(pos + Vec3::Y * (size.y + 0.08), size.x.min(size.z) * 0.09, 0, ribbon);
}

fn add_fireplace(mb: &mut MeshBuilder) {
    let x = FIRE_X;
    let z = WALL_Z + 0.45;
    // Tall brick chimney breast reaching crown molding
    mb.add_box(
        Vec3::new(x, 2.75, WALL_Z + 0.24),
        Vec3::new(2.75, 5.5, 0.50),
        BRICK_DARK,
    );
    // Flanking brick piers & lintel
    mb.add_box(Vec3::new(x - 1.08, 0.96, z + 0.26), Vec3::new(0.56, 1.92, 0.90), BRICK);
    mb.add_box(Vec3::new(x + 1.08, 0.96, z + 0.26), Vec3::new(0.56, 1.92, 0.90), BRICK);
    mb.add_box(Vec3::new(x, 1.66, z + 0.26), Vec3::new(1.66, 0.52, 0.90), BRICK);
    // Dark recessed firebox & warm ember glow bed
    mb.add_box(
        Vec3::new(x, 0.72, z - 0.10),
        Vec3::new(1.64, 1.44, 0.14),
        [0.05, 0.03, 0.03],
    );
    mb.add_box(
        Vec3::new(x, 0.11, z + 0.16),
        Vec3::new(1.42, 0.08, 0.56),
        [0.46, 0.12, 0.04],
    );
    // Mortar lines on piers
    for (i, y) in [0.42, 0.86, 1.30, 1.72].into_iter().enumerate() {
        let off = if i % 2 == 0 { 0.0 } else { 0.01 };
        mb.add_box(
            Vec3::new(x - 1.08, y, z + 0.72 + off),
            Vec3::new(0.56, 0.032, 0.02),
            BRICK_DARK,
        );
        mb.add_box(
            Vec3::new(x + 1.08, y, z + 0.72 + off),
            Vec3::new(0.56, 0.032, 0.02),
            BRICK_DARK,
        );
    }
    // Carved mahogany mantel shelf & brass inlay
    mb.add_box(Vec3::new(x, 2.02, z + 0.34), Vec3::new(3.15, 0.16, 1.08), MAHOGANY);
    mb.add_box(Vec3::new(x, 1.92, z + 0.84), Vec3::new(2.96, 0.06, 0.06), BRASS);
    // Stone hearth slab & crossed logs
    mb.add_box(Vec3::new(x, 0.045, z + 0.62), Vec3::new(3.05, 0.09, 1.48), HEARTH_STONE);
    mb.add_box(
        Vec3::new(x, 0.095, z + 0.62),
        Vec3::new(2.90, 0.02, 1.34),
        [0.42, 0.39, 0.42],
    );
    rod(
        mb,
        Vec3::new(x - 0.54, 0.19, z + 0.16),
        Vec3::new(x + 0.54, 0.20, z + 0.26),
        0.095,
        WOOD_DARK,
    );
    rod(
        mb,
        Vec3::new(x - 0.46, 0.24, z + 0.34),
        Vec3::new(x + 0.48, 0.28, z + 0.06),
        0.085,
        WOOD,
    );
    // Wrought-iron andirons
    for dx in [-0.58, 0.58] {
        mb.add_cylinder(Vec3::new(x + dx, 0.10, z + 0.46), 0.04, 0.03, 0.38, 6, IRON);
        mb.add_icosphere(Vec3::new(x + dx, 0.50, z + 0.46), 0.065, 0, BRASS);
    }
    // Pine garland across mantel front
    for i in 0..9 {
        let gx = x - 1.32 + i as f32 * 0.33;
        let sag = -0.06 * ((i as f32 / 8.0) * PI * 2.0).sin().abs();
        blob(
            mb,
            Vec3::new(gx, 1.98 + sag, z + 0.88),
            Vec3::new(0.22, 0.11, 0.11),
            0,
            if i % 2 == 0 { PINE_DARK } else { PINE_MID },
        );
    }
    // 3 Christmas stockings hung by the chimney
    for (i, c) in [RED, GREEN, DEEP_RED].into_iter().enumerate() {
        let sx = x - 0.86 + i as f32 * 0.86;
        mb.add_box(Vec3::new(sx, 1.82, z + 0.90), Vec3::new(0.22, 0.10, 0.06), WHITE);
        mb.add_box(Vec3::new(sx, 1.60, z + 0.90), Vec3::new(0.18, 0.34, 0.055), c);
        mb.add_box(Vec3::new(sx + 0.08, 1.44, z + 0.90), Vec3::new(0.32, 0.14, 0.055), c);
    }
    // Brass candlesticks on the mantel
    for dx in [-1.15, 1.15] {
        mb.add_cylinder(Vec3::new(x + dx, 2.10, z + 0.35), 0.095, 0.055, 0.08, 8, GOLD);
        mb.add_cylinder(Vec3::new(x + dx, 2.18, z + 0.35), 0.04, 0.04, 0.28, 8, CREAM);
    }
    // Lush evergreen Christmas wreath centered above the mantel
    let wy = 3.22;
    let wz = WALL_Z + 0.52;
    let n = 12;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let p = Vec3::new(x + a.cos() * 0.56, wy + a.sin() * 0.56, wz);
        blob(
            mb,
            p,
            Vec3::new(0.18, 0.18, 0.11),
            0,
            if i % 2 == 0 { PINE_DARK } else { PINE_MID },
        );
        if i % 2 == 0 {
            mb.add_icosphere(
                p + Vec3::new(0.0, 0.0, 0.11),
                0.052,
                0,
                if i % 4 == 0 { RED } else { GOLD },
            );
        }
    }
    // Red velvet wreath bow at bottom
    mb.add_icosphere(Vec3::new(x, wy - 0.56, wz + 0.10), 0.09, 0, RED);
    for s in [-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x + s * 0.15, wy - 0.54, wz + 0.09)) * Mat4::from_rotation_z(-s * 0.35),
            Vec3::new(0.24, 0.12, 0.07),
            RED,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x + s * 0.10, wy - 0.78, wz + 0.08)) * Mat4::from_rotation_z(s * 0.2),
            Vec3::new(0.10, 0.34, 0.05),
            DEEP_RED,
        );
    }
}

fn add_window(mb: &mut MeshBuilder, wx: f32) {
    let c = Vec3::new(wx, 3.05, WALL_Z + 0.04);
    // Cream wooden window frame & deep sill
    mb.add_box(c + Vec3::new(0.0, 1.12, 0.04), Vec3::new(1.96, 0.14, 0.18), CREAM);
    mb.add_box(c - Vec3::new(0.0, 1.12, -0.06), Vec3::new(2.14, 0.15, 0.28), CREAM);
    mb.add_box(c + Vec3::new(0.92, 0.0, 0.04), Vec3::new(0.14, 2.24, 0.16), CREAM);
    mb.add_box(c - Vec3::new(0.92, 0.0, -0.04), Vec3::new(0.14, 2.24, 0.16), CREAM);
    // Cross mullions
    mb.add_box(c + Vec3::new(0.0, 0.0, 0.06), Vec3::new(0.08, 2.12, 0.09), CREAM);
    mb.add_box(c + Vec3::new(0.0, 0.12, 0.06), Vec3::new(1.74, 0.08, 0.09), CREAM);
    mb.add_box(c + Vec3::new(0.0, -0.52, 0.06), Vec3::new(1.74, 0.07, 0.09), CREAM);
    // Heaped snow drift on bottom panes
    mb.add_box(c + Vec3::new(0.0, -0.98, 0.05), Vec3::new(1.72, 0.18, 0.08), FROST);
    // Brass curtain rod & draped crimson velvet side curtains
    mb.add_box(c + Vec3::new(0.0, 1.28, 0.14), Vec3::new(2.65, 0.07, 0.07), GOLD);
    for side in [-1.0_f32, 1.0] {
        mb.add_icosphere(c + Vec3::new(side * 1.36, 1.28, 0.14), 0.09, 0, GOLD);
        mb.add_box(
            c + Vec3::new(side * 1.06, 0.05, 0.14),
            Vec3::new(0.36, 2.48, 0.16),
            CURTAIN,
        );
        mb.add_box(
            c + Vec3::new(side * 1.06, -0.32, 0.18),
            Vec3::new(0.40, 0.08, 0.16),
            GOLD,
        );
    }
}

/// Separate glowing winter-night window panes + moon glow drawn with subtle emissive.
pub fn build_window_panes() -> MeshData {
    let mut mb = MeshBuilder::new();
    for wx in [-8.05_f32, 5.60] {
        let c = Vec3::new(wx, 3.05, WALL_Z + 0.02);
        // Deep winter twilight gradient (two vertical strips)
        mb.add_box(
            c + Vec3::new(0.0, 0.45, 0.0),
            Vec3::new(1.72, 1.15, 0.04),
            [0.10, 0.22, 0.46],
        );
        mb.add_box(
            c + Vec3::new(0.0, -0.52, 0.0),
            Vec3::new(1.72, 1.00, 0.04),
            [0.18, 0.34, 0.62],
        );
        // Snowy moonlight glint / soft snow dots outside
        for (dx, dy, r) in [
            (-0.42, 0.56, 0.055),
            (0.38, 0.72, 0.045),
            (-0.18, 0.24, 0.04),
            (0.48, -0.18, 0.045),
            (-0.52, -0.34, 0.04),
        ] {
            mb.add_icosphere(c + Vec3::new(dx, dy, 0.04), r, 0, [0.85, 0.94, 1.0]);
        }
        // Crescent moon visible through the right window
        if wx > 0.0 {
            mb.add_icosphere(c + Vec3::new(0.44, 0.60, 0.04), 0.16, 0, [1.0, 0.96, 0.78]);
        }
    }
    mb.build()
}

fn add_display_gallery(mb: &mut MeshBuilder) {
    let (sx0, sx1) = (shelf_x(0) - 0.74, shelf_x(4) + 0.74);
    let smid = (sx0 + sx1) * 0.5;
    let sw = sx1 - sx0;

    // Carved mahogany shelf deck & gilded brass front rail
    mb.add_box(
        Vec3::new(smid, SHELF_Y - 0.07, SHELF_Z),
        Vec3::new(sw + 0.16, 0.14, 1.24),
        MAHOGANY,
    );
    mb.add_box(
        Vec3::new(smid, SHELF_Y - 0.16, SHELF_Z + 0.56),
        Vec3::new(sw + 0.12, 0.11, 0.08),
        GOLD,
    );
    mb.add_box(
        Vec3::new(smid, SHELF_Y - 0.24, SHELF_Z + 0.46),
        Vec3::new(sw, 0.09, 0.24),
        WOOD_DARK,
    );

    // Sculpted corbel brackets supporting the wall-mounted gallery (no floor legs obstructing toys!)
    for bx in [sx0 + 0.22, smid, sx1 - 0.22] {
        mb.add_box(
            Vec3::new(bx, SHELF_Y - 0.48, SHELF_Z - 0.20),
            Vec3::new(0.22, 0.66, 0.76),
            MAHOGANY,
        );
        mb.add_box(
            Vec3::new(bx, SHELF_Y - 0.78, SHELF_Z - 0.44),
            Vec3::new(0.18, 0.34, 0.36),
            WOOD_DARK,
        );
        mb.add_box(
            Vec3::new(bx, SHELF_Y - 0.36, SHELF_Z + 0.20),
            Vec3::new(0.12, 0.32, 0.10),
            GOLD,
        );
    }

    // Plush deep-crimson velvet showcase backdrop (recessed behind toys so tall portrait cameras never occlude!)
    mb.add_box(
        Vec3::new(smid, SHELF_Y + 0.98, SHELF_Z - 0.62),
        Vec3::new(sw, 2.00, 0.10),
        VELVET_RED,
    );
    // Sleek back-mounted flanking mahogany pilasters with brass capitals
    for px in [sx0 - 0.02, sx1 + 0.02] {
        mb.add_box(
            Vec3::new(px, SHELF_Y + 0.98, SHELF_Z - 0.44),
            Vec3::new(0.20, 2.12, 0.42),
            MAHOGANY,
        );
        mb.add_box(
            Vec3::new(px, SHELF_Y + 1.94, SHELF_Z - 0.22),
            Vec3::new(0.26, 0.14, 0.14),
            GOLD,
        );
        mb.add_box(
            Vec3::new(px, SHELF_Y + 0.06, SHELF_Z - 0.22),
            Vec3::new(0.24, 0.12, 0.14),
            GOLD,
        );
    }
    // Open-top gilded cornice bar flush against the velvet backdrop (no overhang!)
    mb.add_box(
        Vec3::new(smid, SHELF_Y + 2.04, SHELF_Z - 0.48),
        Vec3::new(sw + 0.44, 0.18, 0.36),
        MAHOGANY,
    );
    mb.add_box(
        Vec3::new(smid, SHELF_Y + 2.12, SHELF_Z - 0.30),
        Vec3::new(sw + 0.50, 0.09, 0.12),
        GOLD,
    );

    // Individual velvet/gold bay trim & raised circular brass pedestals under each of the 5 shelf slots
    for s in 0..5 {
        let x = shelf_x(s);
        mb.add_cylinder(Vec3::new(x, SHELF_Y, SHELF_Z), 0.40, 0.37, 0.045, 14, BRASS);
        mb.add_cylinder(Vec3::new(x, SHELF_Y + 0.042, SHELF_Z), 0.34, 0.34, 0.015, 14, DEEP_RED);
        if s < 4 {
            let div_x = (shelf_x(s) + shelf_x(s + 1)) * 0.5;
            mb.add_box(
                Vec3::new(div_x, SHELF_Y + 0.98, SHELF_Z - 0.55),
                Vec3::new(0.055, 1.92, 0.06),
                BRASS,
            );
        }
    }

    // Two warm brass wall-sconce lanterns mounted on the outer pilasters
    for (px, dir) in [(sx0 - 0.08, -1.0_f32), (sx1 + 0.08, 1.0)] {
        mb.add_box(
            Vec3::new(px - dir * 0.04, SHELF_Y + 1.32, SHELF_Z - 0.24),
            Vec3::new(0.18, 0.06, 0.06),
            BRASS,
        );
        mb.add_cylinder(
            Vec3::new(px, SHELF_Y + 1.24, SHELF_Z - 0.24),
            0.06,
            0.11,
            0.14,
            6,
            BRASS,
        );
        mb.add_cylinder(
            Vec3::new(px, SHELF_Y + 1.56, SHELF_Z - 0.24),
            0.14,
            0.02,
            0.12,
            6,
            BRASS,
        );
    }

    // Subtle pine garland drape along the back cornice bar
    for i in 0..13 {
        let u = i as f32 / 12.0;
        let gx = sx0 + u * sw;
        let sag = -0.08 * (u * PI * 4.0).sin().abs();
        blob(
            mb,
            Vec3::new(gx, SHELF_Y + 1.96 + sag, SHELF_Z - 0.32),
            Vec3::new(0.24, 0.09, 0.09),
            0,
            if i % 2 == 0 { PINE_DARK } else { PINE_MID },
        );
    }
}

fn add_christmas_tree(mb: &mut MeshBuilder) {
    // Crimson & gold tree skirt
    mb.add_cylinder(TREE, 1.75, 1.55, 0.06, 16, DEEP_RED);
    mb.add_cylinder(TREE + Vec3::Y * 0.05, 1.78, 1.74, 0.025, 16, GOLD);
    mb.add_cylinder(TREE, 0.34, 0.28, 0.95, 8, WOOD_DARK);

    // 5 sculpted overlapping pine bough tiers (sized so topper stays below top-right UI)
    let tiers = [
        (0.62, 2.25, 1.48),
        (1.52, 1.82, 1.38),
        (2.38, 1.38, 1.28),
        (3.20, 0.96, 1.15),
        (3.92, 0.56, 1.05),
    ];
    for (i, (y, r, h)) in tiers.into_iter().enumerate() {
        let c = match i % 3 {
            0 => PINE_DARK,
            1 => PINE_MID,
            _ => PINE_TIP,
        };
        let rot = Mat4::from_translation(TREE + Vec3::Y * y) * Mat4::from_rotation_y(i as f32 * 0.38);
        mb.add_cylinder_transformed(rot, r, 0.12, h, 10, c);
        // Spiraling golden garland beads ringing each tier
        let beads = 12usize.saturating_sub(i * 2).max(5);
        for b in 0..beads {
            let a = b as f32 / beads as f32 * TAU + i as f32 * 0.5;
            let br = r * 0.80;
            let by = y + 0.28 + 0.08 * (a * 3.0).sin();
            mb.add_icosphere(TREE + Vec3::new(a.cos() * br, by, a.sin() * br), 0.055, 0, GOLD);
        }
        // Glossy hanging red/gold ornaments on front-facing boughs
        if i < 4 {
            for o in 0..4 {
                let a = (o as f32 / 4.0) * PI + 0.2 + i as f32 * 0.35;
                let or = r * 0.84;
                let oc = if (o + i) % 2 == 0 { RED } else { GOLD };
                mb.add_icosphere(TREE + Vec3::new(a.cos() * or, y + 0.18, a.sin() * or), 0.11, 0, oc);
            }
        }
    }
}

/// Everything that never moves: floor, ornate rug, walls, fireplace, windows, tree, presents, gallery, chest.
pub fn build_room() -> MeshData {
    let mut mb = MeshBuilder::new();
    let (x0, x1) = (-20.0, WALL_X);
    let mid = (x0 + x1) * 0.5;
    let len = x1 - x0;

    // Warm polished hardwood floorboards running along the parade.
    let mut z = WALL_Z;
    let mut i = 0;
    while z < 16.0 {
        let c = match i % 3 {
            0 => WOOD,
            1 => WOOD_LIGHT,
            _ => [0.54, 0.34, 0.19],
        };
        mb.add_box(Vec3::new(mid, -0.05, z + 0.34), Vec3::new(len, 0.1, 0.68), c);
        z += 0.68;
        i += 1;
    }

    // --- Ornate Royal Parade Carpet Runner ---
    let half = 1.22;
    // Toy crimson side
    mb.add_box(Vec3::new(-3.15, 0.012, 0.0), Vec3::new(6.30, 0.024, half * 2.0), RUG);
    // Mouse midnight-velvet side
    mb.add_box(
        Vec3::new(4.45, 0.012, 0.0),
        Vec3::new(8.90, 0.024, half * 2.0),
        RUG_MICE,
    );
    // Gilded outer trim & cream inner pinstripe on toy rug; silver trim on mouse rug
    for rz in [-half, half] {
        mb.add_box(Vec3::new(-3.15, 0.018, rz), Vec3::new(6.30, 0.032, 0.11), GOLD);
        mb.add_box(Vec3::new(-3.15, 0.019, rz * 0.87), Vec3::new(6.14, 0.026, 0.035), CREAM);
        mb.add_box(Vec3::new(4.45, 0.018, rz), Vec3::new(8.90, 0.032, 0.11), TIN);
        mb.add_box(
            Vec3::new(4.45, 0.019, rz * 0.87),
            Vec3::new(8.72, 0.026, 0.035),
            [0.46, 0.54, 0.72],
        );
    }
    // Left & right rug border bars + woven golden fringe tassels
    mb.add_box(Vec3::new(-6.26, 0.018, 0.0), Vec3::new(0.10, 0.032, half * 2.08), GOLD);
    mb.add_box(Vec3::new(8.86, 0.018, 0.0), Vec3::new(0.10, 0.032, half * 2.08), TIN);
    for t_idx in 0..11 {
        let tz = -half + 0.12 + t_idx as f32 * ((half * 2.0 - 0.24) / 10.0);
        mb.add_box(Vec3::new(-6.40, 0.010, tz), Vec3::new(0.22, 0.016, 0.06), GOLD);
        mb.add_box(Vec3::new(9.00, 0.010, tz), Vec3::new(0.22, 0.016, 0.06), TIN);
    }
    // Center battle divider & ornate golden clash crest
    mb.add_box(Vec3::new(0.0, 0.020, 0.0), Vec3::new(0.10, 0.032, half * 2.12), GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.022, 0.0), 0.34, 0.34, 0.014, 8, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.028, 0.0), 0.24, 0.24, 0.012, 8, DEEP_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.034, 0.0), 0.11, 0.11, 0.012, 8, GOLD);

    // 5 Toy position medallions (slot 0 = gilded vanguard spot!)
    for s in 0..5 {
        let x = toy_x(s as f32);
        let outer = if s == 0 { GOLD } else { BRASS };
        mb.add_cylinder(Vec3::new(x, 0.020, 0.0), 0.43, 0.43, 0.012, 16, outer);
        mb.add_cylinder(
            Vec3::new(x, 0.024, 0.0),
            0.37,
            0.37,
            0.012,
            16,
            if s == 0 { [0.68, 0.14, 0.18] } else { [0.60, 0.13, 0.18] },
        );
        if s == 0 {
            // Subtle gilded inner ring & forward chevron marking the FRONT vanguard
            mb.add_cylinder(Vec3::new(x, 0.028, 0.0), 0.24, 0.24, 0.010, 14, GOLD);
            mb.add_cylinder(Vec3::new(x, 0.031, 0.0), 0.19, 0.19, 0.010, 14, [0.68, 0.14, 0.18]);
        }
    }
    // Subtle silver-slate floor medallions on the mouse side
    for s in 0..7 {
        let x = mouse_x(s as f32);
        mb.add_cylinder(Vec3::new(x, 0.020, 0.0), 0.38, 0.38, 0.010, 14, [0.26, 0.32, 0.48]);
        mb.add_cylinder(Vec3::new(x, 0.023, 0.0), 0.32, 0.32, 0.010, 14, [0.20, 0.24, 0.40]);
    }

    // --- Back Wall: Striped Victorian Damask Wallpaper + Paneled Oak Wainscoting ---
    mb.add_box(Vec3::new(mid, 5.6, WALL_Z - 0.12), Vec3::new(len, 11.4, 0.24), WALL);
    let mut wx = x0 + 0.5;
    while wx < x1 {
        mb.add_box(
            Vec3::new(wx, 5.8, WALL_Z + 0.008),
            Vec3::new(0.46, 10.6, 0.02),
            WALL_STRIPE,
        );
        wx += 1.25;
    }
    // Paneled oak wainscoting (y = 0..1.28)
    mb.add_box(
        Vec3::new(mid, 0.64, WALL_Z + 0.05),
        Vec3::new(len, 1.28, 0.10),
        WAINSCOT,
    );
    let mut px = x0 + 0.8;
    while px < x1 - 0.5 {
        mb.add_box(
            Vec3::new(px, 0.66, WALL_Z + 0.105),
            Vec3::new(0.95, 0.78, 0.03),
            WAINSCOT_PANEL,
        );
        px += 1.45;
    }
    // Cream skirting baseboard & beveled chair rail
    mb.add_box(Vec3::new(mid, 0.11, WALL_Z + 0.09), Vec3::new(len, 0.22, 0.16), CREAM);
    mb.add_box(
        Vec3::new(mid, 1.29, WALL_Z + 0.09),
        Vec3::new(len, 0.11, 0.18),
        MAHOGANY,
    );
    mb.add_box(Vec3::new(mid, 1.35, WALL_Z + 0.12), Vec3::new(len, 0.04, 0.12), BRASS);
    // Crown molding & draped upper pine garland
    mb.add_box(
        Vec3::new(mid, 5.32, WALL_Z + 0.08),
        Vec3::new(len, 0.26, 0.22),
        MAHOGANY,
    );
    mb.add_box(Vec3::new(mid, 5.18, WALL_Z + 0.14), Vec3::new(len, 0.06, 0.12), GOLD);
    for i in 0..24 {
        let u = i as f32 / 23.0;
        let gx = -9.0 + u * 16.8;
        let sag = -0.18 * (u * PI * 5.0).sin().abs();
        blob(
            &mut mb,
            Vec3::new(gx, 5.08 + sag, WALL_Z + 0.16),
            Vec3::new(0.42, 0.15, 0.12),
            0,
            if i % 2 == 0 { PINE_DARK } else { PINE_MID },
        );
    }

    // --- End Wall on Right + Charming Arched Mouse Hole ---
    mb.add_box(Vec3::new(WALL_X + 0.12, 5.6, 5.8), Vec3::new(0.24, 11.4, 20.6), WALL);
    mb.add_box(
        Vec3::new(WALL_X - 0.05, 0.64, 5.8),
        Vec3::new(0.10, 1.28, 20.6),
        WAINSCOT,
    );
    mb.add_box(Vec3::new(WALL_X - 0.09, 0.11, 5.8), Vec3::new(0.16, 0.22, 20.6), CREAM);
    mb.add_box(
        Vec3::new(WALL_X - 0.09, 1.29, 5.8),
        Vec3::new(0.18, 0.11, 20.6),
        MAHOGANY,
    );
    // Mouse hole archway with wooden trim frame
    mb.add_box(
        Vec3::new(WALL_X - 0.16, 0.54, 0.0),
        Vec3::new(0.06, 1.08, 1.56),
        WOOD_DARK,
    );
    mb.add_box(Vec3::new(WALL_X - 0.18, 0.50, 0.0), Vec3::new(0.04, 1.00, 1.36), BLACK);
    let arch = Mat4::from_translation(Vec3::new(WALL_X - 0.19, 1.00, 0.0)) * Mat4::from_rotation_z(FRAC_PI_2);
    mb.add_cylinder_transformed(arch, 0.76, 0.76, 0.04, 14, WOOD_DARK);
    mb.add_cylinder_transformed(
        arch * Mat4::from_translation(Vec3::Y * 0.02),
        0.68,
        0.68,
        0.04,
        14,
        BLACK,
    );

    // Architectural centerpiece elements
    add_display_gallery(&mut mb);
    add_fireplace(&mut mb);
    add_window(&mut mb, -8.05);
    add_window(&mut mb, 5.60);
    add_christmas_tree(&mut mb);

    // Presents clustered warmly around the tree, fireplace, and left parlor corner.
    let gifts: [(f32, f32, Vec3, f32, Rgb, Rgb); 9] = [
        (6.45, -2.95, Vec3::new(1.30, 1.05, 1.10), 0.28, RED, GOLD),
        (
            5.45,
            -3.35,
            Vec3::new(0.95, 1.55, 0.90),
            -0.18,
            [0.16, 0.46, 0.78],
            CREAM,
        ),
        (8.85, -3.30, Vec3::new(1.10, 0.85, 1.15), 0.45, GREEN, RED),
        (8.75, -1.75, Vec3::new(0.95, 1.25, 0.95), 0.14, [0.58, 0.24, 0.66], GOLD),
        (4.75, -3.25, Vec3::new(0.88, 0.70, 0.80), 0.22, [0.92, 0.62, 0.16], RED),
        (0.75, -3.35, Vec3::new(1.05, 0.82, 0.92), -0.22, GREEN, GOLD),
        (-7.35, -3.25, Vec3::new(1.35, 1.15, 1.05), -0.25, GREEN, GOLD),
        (-8.85, -2.55, Vec3::new(1.10, 1.85, 1.05), 0.36, RED, CREAM),
        (
            -6.60,
            -2.30,
            Vec3::new(0.82, 0.62, 0.78),
            0.42,
            [0.18, 0.48, 0.78],
            GOLD,
        ),
    ];
    for (x, z, size, yaw, paper, ribbon) in gifts {
        present(&mut mb, Vec3::new(x, 0.0, z), size, yaw, paper, ribbon);
    }

    // Heirloom Toy Chest on the left (clearly visible in frame, holding the player's safe hearts).
    let chest = Mat4::from_translation(Vec3::new(CHEST_X, 0.0, 0.0)) * Mat4::from_rotation_y(0.18);
    mb.add_box_transformed(
        chest * Mat4::from_translation(Vec3::new(0.0, 0.34, 0.0)),
        Vec3::new(1.12, 0.68, 1.48),
        [0.22, 0.36, 0.58],
    );
    mb.add_box_transformed(
        chest * Mat4::from_translation(Vec3::new(0.0, 0.34, 0.0)),
        Vec3::new(1.16, 0.10, 1.52),
        GOLD,
    );
    // Plush crimson velvet cushion visible inside the open rim
    mb.add_box_transformed(
        chest * Mat4::from_translation(Vec3::new(0.0, 0.69, 0.0)),
        Vec3::new(0.96, 0.06, 1.32),
        VELVET_RED,
    );
    // 4 gilded rim bars framing the velvet interior
    for z in [-0.71, 0.71] {
        mb.add_box_transformed(
            chest * Mat4::from_translation(Vec3::new(0.0, 0.72, z)),
            Vec3::new(1.16, 0.08, 0.10),
            GOLD,
        );
    }
    for x in [-0.53, 0.53] {
        mb.add_box_transformed(
            chest * Mat4::from_translation(Vec3::new(x, 0.72, 0.0)),
            Vec3::new(0.10, 0.08, 1.34),
            GOLD,
        );
    }
    // Hinged lid propped open at the back-left
    mb.add_box_transformed(
        chest * Mat4::from_translation(Vec3::new(-0.56, 1.04, 0.0)) * Mat4::from_rotation_z(-0.52),
        Vec3::new(0.11, 0.88, 1.48),
        [0.18, 0.30, 0.50],
    );
    mb.add_box_transformed(
        chest * Mat4::from_translation(Vec3::new(-0.56, 1.04, 0.0)) * Mat4::from_rotation_z(-0.52),
        Vec3::new(0.14, 0.12, 1.52),
        GOLD,
    );

    mb.build()
}

// --- Props and VFX meshes -------------------------------------------------------------------

/// Flat ring on the floor: outer radius 1, inner `inner`.
pub fn build_ring(inner: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 32;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        let (o0, o1) = (Vec3::new(a0.cos(), 0.0, a0.sin()), Vec3::new(a1.cos(), 0.0, a1.sin()));
        mb.push_quad(o1, o0, o0 * inner, o1 * inner, WHITE);
    }
    mb.build()
}

pub fn build_disc() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 1.0, 1.0, 0.01, 20, WHITE);
    mb.build()
}

/// An arrow pointing down (-Y), tip at the origin.
pub fn build_arrow() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.0, 0.20, 0.30, 4, WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.30, 0.0), 0.08, 0.08, 0.30, 4, WHITE);
    mb.build()
}

pub fn build_bulb() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.085, 0, WHITE);
    mb.build()
}

pub fn build_ball() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 1, WHITE);
    mb.build()
}

/// Faceted teardrop flame for fireplace, candles, and sconces.
pub fn build_flame() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.35, 0.55, 0.42, 6, [1.0, 0.42, 0.08]);
    mb.add_cylinder(Vec3::new(0.0, 0.42, 0.0), 0.55, 0.0, 1.15, 6, [1.0, 0.86, 0.25]);
    mb.build()
}

/// Sweeping curved blade/whip crescent in the XY plane for combat slashes & Mouse King sweeps.
pub fn build_slash() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 12;
    for i in 0..segs {
        let u0 = i as f32 / segs as f32;
        let u1 = (i + 1) as f32 / segs as f32;
        let a0 = -1.15 + u0 * 2.30;
        let a1 = -1.15 + u1 * 2.30;
        let w0 = 0.26 * (u0 * PI).sin();
        let w1 = 0.26 * (u1 * PI).sin();
        let r_out = 1.0;
        let p0_o = Vec3::new(a0.cos() * r_out, a0.sin() * r_out, 0.0);
        let p1_o = Vec3::new(a1.cos() * r_out, a1.sin() * r_out, 0.0);
        let p0_i = Vec3::new(a0.cos() * (r_out - w0), a0.sin() * (r_out - w0), 0.0);
        let p1_i = Vec3::new(a1.cos() * (r_out - w1), a1.sin() * (r_out - w1), 0.0);
        mb.push_quad(p0_o, p1_o, p1_i, p0_i, WHITE);
    }
    mb.build()
}

pub fn build_cheese() -> MeshData {
    let mut mb = MeshBuilder::new();
    let (a, b, c) = (
        Vec3::new(-0.12, -0.07, -0.08),
        Vec3::new(0.14, -0.07, -0.08),
        Vec3::new(-0.12, -0.07, 0.10),
    );
    let up = Vec3::Y * 0.14;
    mb.push_triangle(a, b, c, CHEESE);
    mb.push_triangle(a + up, c + up, b + up, CHEESE);
    mb.push_quad(a, a + up, b + up, b, CHEESE);
    mb.push_quad(b, b + up, c + up, c, [0.94, 0.70, 0.16]);
    mb.push_quad(c, c + up, a + up, a, CHEESE);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.10, 0.10, 0.025), WHITE);
    mb.build()
}

/// A five-pointed star standing in the XY plane, radius ~0.3.
pub fn build_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 5;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + PI * 0.5;
        let a0 = a - TAU / (2.0 * n as f32);
        let a1 = a + TAU / (2.0 * n as f32);
        let tip = Vec3::new(a.cos(), a.sin(), 0.0) * 0.3;
        let l = Vec3::new(a0.cos(), a0.sin(), 0.0) * 0.13;
        let r = Vec3::new(a1.cos(), a1.sin(), 0.0) * 0.13;
        for z in [0.07, -0.07] {
            let hub = Vec3::new(0.0, 0.0, z);
            if z > 0.0 {
                mb.push_triangle(hub, l, tip, WHITE);
                mb.push_triangle(hub, tip, r, WHITE);
            } else {
                mb.push_triangle(hub, tip, l, WHITE);
                mb.push_triangle(hub, r, tip, WHITE);
            }
        }
    }
    mb.build()
}

/// A heart standing in the XY plane.
pub fn build_heart() -> MeshData {
    let mut mb = MeshBuilder::new();
    for x in [-0.09, 0.09] {
        mb.add_icosphere(Vec3::new(x, 0.06, 0.0), 0.12, 0, WHITE);
    }
    let m = Mat4::from_translation(Vec3::new(0.0, 0.07, 0.0)) * Mat4::from_rotation_z(PI);
    mb.add_cylinder_transformed(m, 0.19, 0.0, 0.28, 4, WHITE);
    mb.build()
}
