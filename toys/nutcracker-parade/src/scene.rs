//! Low-poly tabletop: the parade ground under the tree, the toys, the mice and the shelf.
//!
//! Every figure is one static mesh facing +X with its feet on y = 0; the app brings them to life
//! with bobs, leans and lunges.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Quat, Vec3};

use crate::units::{MouseKind, ToyKind};

/// Distance from the centre line to each side's front slot, and between slots.
pub const FRONT: f32 = 0.85;
pub const SPACING: f32 = 1.14;
/// The shelf the new toys wait on, behind the player's line.
pub const SHELF_Z: f32 = -2.35;
pub const SHELF_Y: f32 = 1.5;
pub const WALL_Z: f32 = -4.4;
pub const WALL_X: f32 = 10.2;

type Rgb = [f32; 3];

const WHITE: Rgb = [1.0, 1.0, 1.0];
const RED: Rgb = [0.84, 0.13, 0.15];
const DEEP_RED: Rgb = [0.58, 0.08, 0.12];
const BLUE: Rgb = [0.16, 0.30, 0.66];
const NAVY: Rgb = [0.10, 0.16, 0.36];
const GOLD: Rgb = [1.0, 0.80, 0.24];
const BLACK: Rgb = [0.09, 0.08, 0.10];
const SKIN: Rgb = [0.98, 0.78, 0.66];
const CHEEK: Rgb = [0.95, 0.52, 0.48];
const TIN: Rgb = [0.72, 0.76, 0.82];
const WOOD: Rgb = [0.52, 0.33, 0.19];
const WOOD_DARK: Rgb = [0.33, 0.20, 0.12];
const WOOD_LIGHT: Rgb = [0.63, 0.43, 0.26];
const GREEN: Rgb = [0.16, 0.52, 0.30];
const PINE_DARK: Rgb = [0.06, 0.28, 0.18];
const PINE_MID: Rgb = [0.10, 0.38, 0.23];
const TEDDY: Rgb = [0.66, 0.44, 0.24];
const TEDDY_LIGHT: Rgb = [0.86, 0.70, 0.48];
const PINK: Rgb = [1.0, 0.62, 0.76];
const IRON: Rgb = [0.20, 0.22, 0.27];
const FUR: Rgb = [0.56, 0.55, 0.60];
const FUR_DARK: Rgb = [0.34, 0.31, 0.34];
const FUR_LIGHT: Rgb = [0.80, 0.79, 0.82];
const EAR: Rgb = [0.93, 0.62, 0.66];
const CHEESE: Rgb = [1.0, 0.80, 0.22];
const WALL: Rgb = [0.24, 0.20, 0.30];
const WALL_STRIPE: Rgb = [0.21, 0.17, 0.27];
const SKIRTING: Rgb = [0.80, 0.76, 0.68];
const RUG: Rgb = [0.48, 0.10, 0.15];
const RUG_MICE: Rgb = [0.20, 0.22, 0.34];

pub const BULB_COLORS: [Rgb; 5] = [
    [1.0, 0.24, 0.26],
    [1.0, 0.82, 0.22],
    [0.24, 0.95, 0.50],
    [0.38, 0.78, 1.0],
    [1.0, 0.50, 0.90],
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
    mb.add_cylinder_transformed(m, radius, radius, width, 10, color);
}

fn eyes(mb: &mut MeshBuilder, head: Vec3, forward: f32, spread: f32, size: f32) {
    for z in [-spread, spread] {
        mb.add_icosphere(head + Vec3::new(forward, 0.0, z), size, 0, BLACK);
    }
}

// --- The toys -------------------------------------------------------------------------------

fn build_soldier() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.30, 0.27, 0.06, 10, GREEN);
    for z in [-0.09, 0.09] {
        mb.add_box(Vec3::new(0.0, 0.26, z), Vec3::new(0.14, 0.42, 0.13), NAVY);
        mb.add_box(Vec3::new(0.03, 0.10, z), Vec3::new(0.22, 0.09, 0.14), BLACK);
    }
    mb.add_box(Vec3::new(0.0, 0.66, 0.0), Vec3::new(0.24, 0.40, 0.36), RED);
    mb.add_box(Vec3::new(0.125, 0.66, 0.0), Vec3::new(0.02, 0.36, 0.06), WHITE);
    mb.add_box(Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.26, 0.06, 0.38), WHITE);
    for z in [-0.21, 0.21] {
        mb.add_box(Vec3::new(0.0, 0.82, z), Vec3::new(0.16, 0.06, 0.10), GOLD);
    }
    rod(&mut mb, Vec3::new(0.0, 0.80, -0.22), Vec3::new(0.02, 0.50, -0.24), 0.05, RED);
    rod(&mut mb, Vec3::new(0.0, 0.80, 0.22), Vec3::new(0.20, 0.62, 0.20), 0.05, RED);
    mb.add_icosphere(Vec3::new(0.0, 1.0, 0.0), 0.15, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 1.02, 0.0), 0.135, 0.06, 0.025);
    mb.add_box(Vec3::new(0.13, 0.95, 0.0), Vec3::new(0.04, 0.03, 0.14), BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.11, 0.0), 0.15, 0.14, 0.30, 8, BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.13, 0.0), 0.156, 0.156, 0.05, 8, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 1.46, 0.0), 0.06, 0, RED);
    // Musket, levelled at the enemy.
    rod(&mut mb, Vec3::new(-0.10, 0.70, 0.24), Vec3::new(0.62, 0.74, 0.24), 0.028, WOOD_DARK);
    rod(&mut mb, Vec3::new(0.62, 0.74, 0.24), Vec3::new(0.80, 0.75, 0.24), 0.012, TIN);
    mb.build()
}

fn build_nutcracker() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.36, 0.33, 0.07, 10, DEEP_RED);
    for z in [-0.12, 0.12] {
        mb.add_box(Vec3::new(0.0, 0.33, z), Vec3::new(0.19, 0.52, 0.17), WHITE);
        mb.add_box(Vec3::new(0.02, 0.15, z), Vec3::new(0.25, 0.18, 0.19), BLACK);
    }
    mb.add_box(Vec3::new(0.0, 0.82, 0.0), Vec3::new(0.32, 0.48, 0.48), RED);
    mb.add_box(Vec3::new(0.0, 0.60, 0.0), Vec3::new(0.34, 0.08, 0.50), BLACK);
    mb.add_box(Vec3::new(0.17, 0.60, 0.0), Vec3::new(0.03, 0.10, 0.12), GOLD);
    for y in [0.74, 0.86, 0.98] {
        mb.add_icosphere(Vec3::new(0.17, y, 0.0), 0.035, 0, GOLD);
    }
    for z in [-0.29, 0.29] {
        mb.add_box(Vec3::new(0.0, 1.05, z), Vec3::new(0.24, 0.08, 0.16), GOLD);
        mb.add_box(Vec3::new(0.0, 0.80, z), Vec3::new(0.15, 0.44, 0.13), RED);
        mb.add_box(Vec3::new(0.0, 0.56, z), Vec3::new(0.16, 0.10, 0.14), WHITE);
    }
    // The famous jaw.
    mb.add_box(Vec3::new(0.0, 1.28, 0.0), Vec3::new(0.36, 0.34, 0.38), SKIN);
    mb.add_box(Vec3::new(0.185, 1.17, 0.0), Vec3::new(0.03, 0.09, 0.26), WHITE);
    mb.add_box(Vec3::new(0.19, 1.17, 0.0), Vec3::new(0.03, 0.02, 0.26), BLACK);
    mb.add_box(Vec3::new(0.10, 1.03, 0.0), Vec3::new(0.26, 0.16, 0.34), WHITE);
    mb.add_box(Vec3::new(0.19, 1.28, 0.0), Vec3::new(0.05, 0.05, 0.30), BLACK);
    eyes(&mut mb, Vec3::new(0.0, 1.36, 0.0), 0.185, 0.09, 0.04);
    for z in [-0.20, 0.20] {
        mb.add_box(Vec3::new(-0.04, 1.22, z), Vec3::new(0.30, 0.30, 0.04), WHITE);
    }
    mb.add_cylinder(Vec3::new(0.0, 1.45, 0.0), 0.20, 0.22, 0.30, 8, BLACK);
    mb.add_cylinder(Vec3::new(0.0, 1.47, 0.0), 0.225, 0.225, 0.06, 8, GOLD);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU;
        mb.add_cylinder(Vec3::new(a.cos() * 0.17, 1.75, a.sin() * 0.17), 0.045, 0.0, 0.13, 4, GOLD);
    }
    // Sabre held out front.
    rod(&mut mb, Vec3::new(0.05, 0.62, 0.33), Vec3::new(0.80, 1.08, 0.33), 0.025, TIN);
    mb.add_box(Vec3::new(0.10, 0.65, 0.33), Vec3::new(0.06, 0.16, 0.06), GOLD);
    mb.build()
}

fn build_cannon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(-0.10, 0.30, 0.0), Vec3::new(0.62, 0.12, 0.30), WOOD);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.46, 0.17, 0.0)) * Mat4::from_rotation_z(0.5),
        Vec3::new(0.44, 0.09, 0.16),
        WOOD_DARK,
    );
    for z in [-0.24, 0.24] {
        wheel(&mut mb, Vec3::new(0.0, 0.26, z), 0.26, 0.07, RED);
        wheel(&mut mb, Vec3::new(0.0, 0.26, z * 1.18), 0.08, 0.05, GOLD);
    }
    let tilt = Mat4::from_translation(Vec3::new(-0.26, 0.46, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2 + 0.42);
    mb.add_cylinder_transformed(tilt, 0.17, 0.12, 0.78, 10, IRON);
    mb.add_cylinder_transformed(tilt * Mat4::from_translation(Vec3::Y * 0.72), 0.15, 0.15, 0.08, 10, GOLD);
    mb.add_cylinder_transformed(tilt * Mat4::from_translation(Vec3::Y * 0.10), 0.18, 0.18, 0.07, 10, GOLD);
    mb.add_icosphere(Vec3::new(-0.30, 0.44, 0.0), 0.16, 0, IRON);
    // A little pyramid of cannonballs.
    for (x, z) in [(-0.42, 0.34), (-0.26, 0.34), (-0.34, 0.20)] {
        mb.add_icosphere(Vec3::new(x, 0.07, z), 0.07, 0, BLACK);
    }
    mb.build()
}

fn build_teddy() -> MeshData {
    let mut mb = MeshBuilder::new();
    blob(&mut mb, Vec3::new(0.0, 0.44, 0.0), Vec3::new(0.36, 0.40, 0.40), 1, TEDDY);
    blob(&mut mb, Vec3::new(0.20, 0.42, 0.0), Vec3::new(0.20, 0.26, 0.26), 1, TEDDY_LIGHT);
    mb.add_icosphere(Vec3::new(0.04, 0.98, 0.0), 0.28, 1, TEDDY);
    blob(&mut mb, Vec3::new(0.26, 0.92, 0.0), Vec3::new(0.12, 0.10, 0.13), 0, TEDDY_LIGHT);
    mb.add_icosphere(Vec3::new(0.36, 0.95, 0.0), 0.04, 0, BLACK);
    eyes(&mut mb, Vec3::new(0.04, 1.04, 0.0), 0.245, 0.10, 0.035);
    for z in [-0.22, 0.22] {
        mb.add_icosphere(Vec3::new(0.0, 1.22, z), 0.11, 0, TEDDY);
        mb.add_icosphere(Vec3::new(0.04, 1.22, z), 0.06, 0, TEDDY_LIGHT);
        blob(&mut mb, Vec3::new(0.16, 0.12, z * 0.9), Vec3::new(0.20, 0.12, 0.13), 0, TEDDY);
        mb.add_icosphere(Vec3::new(0.33, 0.12, z * 0.9), 0.07, 0, TEDDY_LIGHT);
        blob(&mut mb, Vec3::new(0.20, 0.62, z * 1.6), Vec3::new(0.22, 0.10, 0.11), 0, TEDDY);
    }
    // Bow tie.
    for z in [-0.09, 0.09] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(0.27, 0.74, 0.0)) * Mat4::from_rotation_x(if z > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }),
            0.0,
            0.09,
            0.15,
            4,
            RED,
        );
    }
    mb.add_icosphere(Vec3::new(0.28, 0.74, 0.0), 0.045, 0, DEEP_RED);
    mb.build()
}

fn build_jack() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.52, 0.48, 0.52), BLUE);
    for (x, z, c) in [(0.262, 0.0, GOLD), (0.0, 0.262, RED), (0.0, -0.262, RED), (-0.262, 0.0, GOLD)] {
        let size = if x != 0.0 { Vec3::new(0.01, 0.30, 0.30) } else { Vec3::new(0.30, 0.30, 0.01) };
        mb.add_box(Vec3::new(x, 0.24, z), size, c);
    }
    // Lid flung open at the back.
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.32, 0.62, 0.0)) * Mat4::from_rotation_z(1.1),
        Vec3::new(0.50, 0.05, 0.52),
        BLUE,
    );
    // Crank.
    rod(&mut mb, Vec3::new(0.0, 0.26, 0.26), Vec3::new(0.0, 0.26, 0.38), 0.02, TIN);
    mb.add_icosphere(Vec3::new(0.0, 0.30, 0.40), 0.045, 0, RED);
    // Spring.
    for i in 0..5 {
        let y = 0.50 + i as f32 * 0.085;
        let off = if i % 2 == 0 { 0.03 } else { -0.03 };
        mb.add_cylinder(Vec3::new(off, y, 0.0), 0.12, 0.12, 0.04, 8, TIN);
    }
    mb.add_cylinder(Vec3::new(0.02, 0.92, 0.0), 0.20, 0.10, 0.16, 8, RED);
    mb.add_icosphere(Vec3::new(0.04, 1.20, 0.0), 0.19, 1, WHITE);
    mb.add_icosphere(Vec3::new(0.23, 1.18, 0.0), 0.06, 0, RED);
    eyes(&mut mb, Vec3::new(0.04, 1.25, 0.0), 0.17, 0.07, 0.03);
    for z in [-0.17, 0.17] {
        mb.add_icosphere(Vec3::new(0.0, 1.24, z), 0.09, 0, [1.0, 0.55, 0.15]);
        rod(&mut mb, Vec3::new(0.02, 0.98, z), Vec3::new(0.30, 1.02, z * 1.9), 0.04, GOLD);
        mb.add_icosphere(Vec3::new(0.32, 1.02, z * 1.9), 0.065, 0, WHITE);
    }
    mb.add_cylinder(Vec3::new(0.02, 1.34, 0.0), 0.15, 0.0, 0.34, 6, GREEN);
    mb.add_icosphere(Vec3::new(0.02, 1.70, 0.0), 0.05, 0, GOLD);
    mb.build()
}

fn build_drummer() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.28, 0.25, 0.06, 10, GREEN);
    for z in [-0.08, 0.08] {
        mb.add_box(Vec3::new(-0.04, 0.23, z), Vec3::new(0.13, 0.36, 0.12), WHITE);
        mb.add_box(Vec3::new(-0.02, 0.10, z), Vec3::new(0.20, 0.09, 0.13), BLACK);
    }
    mb.add_box(Vec3::new(-0.04, 0.58, 0.0), Vec3::new(0.22, 0.36, 0.32), BLUE);
    mb.add_box(Vec3::new(0.075, 0.58, 0.0), Vec3::new(0.02, 0.32, 0.20), GOLD);
    mb.add_icosphere(Vec3::new(-0.04, 0.90, 0.0), 0.16, 1, SKIN);
    eyes(&mut mb, Vec3::new(-0.04, 0.92, 0.0), 0.145, 0.065, 0.027);
    for z in [-0.11, 0.11] {
        mb.add_icosphere(Vec3::new(0.08, 0.86, z), 0.035, 0, CHEEK);
    }
    mb.add_cylinder(Vec3::new(-0.04, 1.00, 0.0), 0.17, 0.15, 0.14, 8, RED);
    mb.add_box(Vec3::new(0.10, 1.01, 0.0), Vec3::new(0.14, 0.03, 0.22), BLACK);
    mb.add_icosphere(Vec3::new(-0.04, 1.17, 0.0), 0.05, 0, GOLD);
    // The drum, slung out front.
    let drum = Mat4::from_translation(Vec3::new(0.24, 0.36, 0.0)) * Mat4::from_rotation_z(-0.35);
    mb.add_cylinder_transformed(drum, 0.20, 0.20, 0.24, 10, RED);
    mb.add_cylinder_transformed(drum * Mat4::from_translation(Vec3::Y * 0.24), 0.21, 0.21, 0.03, 10, WHITE);
    mb.add_cylinder_transformed(drum * Mat4::from_translation(Vec3::Y * -0.02), 0.21, 0.21, 0.04, 10, GOLD);
    mb.add_cylinder_transformed(drum * Mat4::from_translation(Vec3::Y * 0.20), 0.21, 0.21, 0.04, 10, GOLD);
    for z in [-0.20, 0.20] {
        rod(&mut mb, Vec3::new(-0.02, 0.70, z), Vec3::new(0.20, 0.66, z * 0.8), 0.045, BLUE);
        rod(&mut mb, Vec3::new(0.20, 0.72, z * 0.8), Vec3::new(0.36, 0.60, z * 0.4), 0.018, WOOD_LIGHT);
        mb.add_icosphere(Vec3::new(0.36, 0.60, z * 0.4), 0.03, 0, WOOD_LIGHT);
    }
    mb.build()
}

fn build_ballerina() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.30, 0.30, 0.14, 12, [0.56, 0.30, 0.62]);
    mb.add_cylinder(Vec3::new(0.0, 0.14, 0.0), 0.31, 0.31, 0.03, 12, GOLD);
    // Standing en pointe, the other leg out behind.
    rod(&mut mb, Vec3::new(0.0, 0.17, 0.0), Vec3::new(0.0, 0.62, 0.0), 0.04, SKIN);
    rod(&mut mb, Vec3::new(0.0, 0.62, 0.0), Vec3::new(-0.36, 0.50, 0.0), 0.04, SKIN);
    mb.add_icosphere(Vec3::new(0.0, 0.19, 0.0), 0.05, 0, PINK);
    mb.add_icosphere(Vec3::new(-0.38, 0.50, 0.0), 0.05, 0, PINK);
    mb.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.34, 0.10, 0.07, 10, PINK);
    mb.add_cylinder(Vec3::new(0.0, 0.64, 0.0), 0.26, 0.09, 0.06, 10, WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.66, 0.0), 0.09, 0.11, 0.26, 8, PINK);
    mb.add_icosphere(Vec3::new(0.0, 1.04, 0.0), 0.13, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 1.06, 0.0), 0.115, 0.05, 0.022);
    blob(&mut mb, Vec3::new(-0.04, 1.10, 0.0), Vec3::new(0.13, 0.11, 0.14), 0, [0.96, 0.82, 0.36]);
    mb.add_icosphere(Vec3::new(-0.08, 1.24, 0.0), 0.075, 0, [0.96, 0.82, 0.36]);
    // Arms in a hoop overhead.
    for z in [-1.0_f32, 1.0] {
        rod(&mut mb, Vec3::new(0.0, 0.90, z * 0.11), Vec3::new(0.04, 1.12, z * 0.26), 0.03, SKIN);
        rod(&mut mb, Vec3::new(0.04, 1.12, z * 0.26), Vec3::new(0.06, 1.36, z * 0.05), 0.03, SKIN);
    }
    mb.build()
}

fn build_angel() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.34, 0.09, 0.80, 10, [0.96, 0.96, 1.0]);
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.36, 0.34, 0.05, 10, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.94, 0.0), 0.15, 1, SKIN);
    eyes(&mut mb, Vec3::new(0.0, 0.96, 0.0), 0.135, 0.06, 0.024);
    blob(&mut mb, Vec3::new(-0.05, 0.98, 0.0), Vec3::new(0.15, 0.15, 0.17), 0, GOLD);
    // Wings.
    for z in [-1.0_f32, 1.0] {
        let root = Vec3::new(-0.12, 0.72, z * 0.06);
        let tip = Vec3::new(-0.34, 1.12, z * 0.46);
        let low = Vec3::new(-0.26, 0.42, z * 0.36);
        if z > 0.0 {
            mb.push_triangle(root, low, tip, WHITE);
            mb.push_triangle(root, tip, low, [0.86, 0.90, 1.0]);
        } else {
            mb.push_triangle(root, tip, low, WHITE);
            mb.push_triangle(root, low, tip, [0.86, 0.90, 1.0]);
        }
        rod(&mut mb, Vec3::new(0.0, 0.74, z * 0.10), Vec3::new(0.22, 0.62, z * 0.05), 0.035, [0.96, 0.96, 1.0]);
    }
    // A candle held out front.
    mb.add_cylinder(Vec3::new(0.24, 0.56, 0.0), 0.03, 0.03, 0.16, 6, WHITE);
    mb.add_cylinder(Vec3::new(0.24, 0.72, 0.0), 0.035, 0.0, 0.09, 5, [1.0, 0.72, 0.2]);
    mb.build()
}

fn build_doll() -> MeshData {
    let mut mb = MeshBuilder::new();
    // A matryoshka: a round body, a rounder head, a painted face and apron.
    blob(&mut mb, Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.40, 0.44, 0.40), 1, RED);
    blob(&mut mb, Vec3::new(0.0, 0.96, 0.0), Vec3::new(0.29, 0.30, 0.29), 1, RED);
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.34, 0.36, 0.08, 12, DEEP_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.70, 0.0), 0.31, 0.31, 0.05, 12, GOLD);
    blob(&mut mb, Vec3::new(0.19, 0.98, 0.0), Vec3::new(0.14, 0.20, 0.19), 1, SKIN);
    eyes(&mut mb, Vec3::new(0.19, 1.02, 0.0), 0.13, 0.07, 0.026);
    for z in [-0.11, 0.11] {
        mb.add_icosphere(Vec3::new(0.30, 0.93, z), 0.035, 0, CHEEK);
    }
    blob(&mut mb, Vec3::new(0.26, 0.42, 0.0), Vec3::new(0.17, 0.27, 0.24), 1, [0.98, 0.94, 0.84]);
    for (y, z, c) in [(0.52, 0.0, GOLD), (0.38, -0.09, GREEN), (0.38, 0.09, BLUE), (0.28, 0.0, PINK)] {
        mb.add_icosphere(Vec3::new(0.42, y, z), 0.045, 0, c);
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
    mb.add_box(Vec3::new(0.205, 0.66, 0.0), Vec3::new(0.02, 0.26, 0.32), [0.16, 0.24, 0.34]);
    for (z, c) in [(-0.10, RED), (0.0, GOLD), (0.10, GREEN)] {
        mb.add_icosphere(Vec3::new(0.22, 0.70, z), 0.04, 0, c);
    }
    for z in [-0.32, 0.32] {
        rod(&mut mb, Vec3::new(0.0, 0.80, z), Vec3::new(0.26, 0.56, z), 0.055, IRON);
        mb.add_box(Vec3::new(0.30, 0.54, z), Vec3::new(0.12, 0.12, 0.14), RED);
    }
    mb.add_box(Vec3::new(0.0, 1.10, 0.0), Vec3::new(0.34, 0.34, 0.40), [0.82, 0.86, 0.92]);
    for z in [-0.10, 0.10] {
        mb.add_icosphere(Vec3::new(0.17, 1.14, z), 0.06, 0, [1.0, 0.86, 0.3]);
        mb.add_icosphere(Vec3::new(0.215, 1.14, z), 0.028, 0, BLACK);
    }
    mb.add_box(Vec3::new(0.175, 1.00, 0.0), Vec3::new(0.02, 0.04, 0.22), BLACK);
    rod(&mut mb, Vec3::new(0.0, 1.27, 0.0), Vec3::new(0.0, 1.46, 0.0), 0.02, IRON);
    mb.add_icosphere(Vec3::new(0.0, 1.50, 0.0), 0.06, 0, RED);
    // The wind-up key in his back.
    rod(&mut mb, Vec3::new(-0.20, 0.66, 0.0), Vec3::new(-0.40, 0.66, 0.0), 0.03, GOLD);
    for y in [0.56, 0.76] {
        wheel(&mut mb, Vec3::new(-0.42, y, 0.0), 0.10, 0.04, GOLD);
    }
    mb.build()
}

fn build_horse() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Rockers.
    for z in [-0.20, 0.20] {
        let pts = [Vec3::new(-0.52, 0.16, z), Vec3::new(-0.28, 0.04, z), Vec3::new(0.28, 0.04, z), Vec3::new(0.52, 0.16, z)];
        for w in pts.windows(2) {
            rod(&mut mb, w[0], w[1], 0.04, RED);
        }
        for x in [-0.24, 0.24] {
            rod(&mut mb, Vec3::new(x, 0.06, z), Vec3::new(x * 0.8, 0.50, z * 0.7), 0.05, WOOD_LIGHT);
        }
    }
    blob(&mut mb, Vec3::new(0.0, 0.64, 0.0), Vec3::new(0.40, 0.22, 0.20), 1, WOOD_LIGHT);
    mb.add_box(Vec3::new(-0.02, 0.84, 0.0), Vec3::new(0.30, 0.06, 0.30), RED);
    mb.add_box(Vec3::new(-0.02, 0.87, 0.0), Vec3::new(0.20, 0.02, 0.32), GOLD);
    rod(&mut mb, Vec3::new(0.26, 0.70, 0.0), Vec3::new(0.42, 1.10, 0.0), 0.11, WOOD_LIGHT);
    blob(&mut mb, Vec3::new(0.52, 1.16, 0.0), Vec3::new(0.20, 0.12, 0.11), 1, WOOD_LIGHT);
    eyes(&mut mb, Vec3::new(0.50, 1.22, 0.0), 0.04, 0.10, 0.03);
    for z in [-0.07, 0.07] {
        mb.add_cylinder(Vec3::new(0.40, 1.24, z), 0.04, 0.0, 0.13, 4, WOOD);
    }
    for (i, y) in [0.80, 0.92, 1.04, 1.16].into_iter().enumerate() {
        mb.add_box(Vec3::new(0.24 + i as f32 * 0.04, y, 0.0), Vec3::new(0.10, 0.12, 0.05), WOOD_DARK);
    }
    rod(&mut mb, Vec3::new(-0.38, 0.70, 0.0), Vec3::new(-0.58, 0.44, 0.0), 0.04, WOOD_DARK);
    mb.build()
}

fn build_gingerbread() -> MeshData {
    let mut mb = MeshBuilder::new();
    const GINGER: Rgb = [0.70, 0.42, 0.20];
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
    mb.add_cylinder_transformed(Mat4::from_translation(Vec3::new(-0.07, 0.98, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2), 0.24, 0.24, 0.14, 10, GINGER);
    eyes(&mut mb, Vec3::new(0.0, 1.02, 0.0), 0.08, 0.09, 0.03);
    mb.add_box(Vec3::new(0.075, 0.90, 0.0), Vec3::new(0.02, 0.03, 0.16), WHITE);
    for (y, c) in [(0.64, RED), (0.50, GREEN), (0.36, WHITE)] {
        mb.add_icosphere(Vec3::new(0.08, y, 0.0), 0.04, 0, c);
    }
    for z in [-0.12, 0.12] {
        mb.add_box(Vec3::new(0.075, 0.06, z), Vec3::new(0.02, 0.03, 0.17), WHITE);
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
    let n = 12;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        rod(
            &mut mb,
            Vec3::new(a0.cos() * 0.15, 0.0, a0.sin() * 0.15),
            Vec3::new(a1.cos() * 0.15, 0.0, a1.sin() * 0.15),
            0.018,
            WHITE,
        );
    }
    mb.build()
}

// --- The mice -------------------------------------------------------------------------------

/// A mouse standing upright, facing +X. `fur`/`dark` let rats and the King differ.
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
    mb.add_icosphere(Vec3::new(0.39, 0.68, 0.0), 0.04, 0, EAR);
    eyes(mb, Vec3::new(0.06, 0.78, 0.0), 0.165, 0.09, 0.033);
    for z in [-0.20, 0.20] {
        blob(mb, Vec3::new(-0.02, 0.92, z), Vec3::new(0.04, 0.13, 0.13), 0, fur);
        blob(mb, Vec3::new(0.005, 0.92, z), Vec3::new(0.03, 0.09, 0.09), 0, EAR);
        blob(mb, Vec3::new(0.08, 0.06, z * 0.7), Vec3::new(0.13, 0.06, 0.08), 0, EAR);
        rod(mb, Vec3::new(0.06, 0.46, z * 0.9), Vec3::new(0.24, 0.40, z * 0.8), 0.04, fur);
    }
    // Tail curling up behind.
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
    // Paper hat and a pin for a sword.
    mb.add_cylinder(Vec3::new(0.04, 0.88, 0.0), 0.16, 0.0, 0.20, 4, [0.30, 0.52, 0.86]);
    rod(&mut mb, Vec3::new(0.22, 0.38, 0.17), Vec3::new(0.56, 0.62, 0.17), 0.014, TIN);
    mb.add_icosphere(Vec3::new(0.22, 0.38, 0.17), 0.035, 0, RED);
    mb.build()
}

fn build_shield_mouse() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, FUR, FUR_LIGHT);
    // Thimble helmet and a coat-button shield.
    mb.add_cylinder(Vec3::new(0.04, 0.84, 0.0), 0.19, 0.15, 0.22, 8, TIN);
    mb.add_cylinder(Vec3::new(0.04, 0.84, 0.0), 0.205, 0.205, 0.04, 8, [0.56, 0.60, 0.68]);
    let m = Mat4::from_translation(Vec3::new(0.30, 0.38, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2);
    mb.add_cylinder_transformed(m, 0.27, 0.27, 0.05, 10, [0.72, 0.30, 0.20]);
    mb.add_cylinder_transformed(m * Mat4::from_translation(Vec3::Y * 0.05), 0.20, 0.20, 0.015, 10, [0.86, 0.42, 0.28]);
    for (y, z) in [(0.44, 0.06), (0.44, -0.06), (0.32, 0.06), (0.32, -0.06)] {
        mb.add_icosphere(Vec3::new(0.37, y, z), 0.025, 0, BLACK);
    }
    mb.build()
}

fn build_slinger() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.62, 0.52, 0.42], [0.86, 0.78, 0.66]);
    // Bandana, slingshot and a wedge of ammunition.
    mb.add_cylinder(Vec3::new(0.06, 0.80, 0.0), 0.205, 0.19, 0.07, 8, RED);
    rod(&mut mb, Vec3::new(0.26, 0.30, 0.16), Vec3::new(0.26, 0.54, 0.16), 0.022, WOOD);
    rod(&mut mb, Vec3::new(0.26, 0.54, 0.16), Vec3::new(0.26, 0.70, 0.07), 0.018, WOOD);
    rod(&mut mb, Vec3::new(0.26, 0.54, 0.16), Vec3::new(0.26, 0.70, 0.25), 0.018, WOOD);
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
    mouse_body(&mut mb, FUR_DARK, [0.52, 0.46, 0.46]);
    // Eye patch, notched ear ring, and a matchstick club.
    mb.add_box(Vec3::new(0.215, 0.79, 0.09), Vec3::new(0.03, 0.08, 0.09), BLACK);
    mb.add_box(Vec3::new(0.10, 0.84, 0.0), Vec3::new(0.30, 0.025, 0.42), BLACK);
    mb.add_icosphere(Vec3::new(-0.02, 1.03, -0.20), 0.035, 0, GOLD);
    rod(&mut mb, Vec3::new(0.20, 0.34, 0.20), Vec3::new(0.50, 0.92, 0.20), 0.035, WOOD_LIGHT);
    mb.add_icosphere(Vec3::new(0.52, 0.96, 0.20), 0.08, 0, RED);
    for z in [-0.05, 0.05] {
        mb.add_box(Vec3::new(0.36, 0.62, z), Vec3::new(0.03, 0.06, 0.04), WHITE);
    }
    mb.build()
}

fn build_bomber() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.50, 0.46, 0.44], [0.78, 0.74, 0.70]);
    // Goggles, and a firecracker bigger than he is strapped to his back.
    mb.add_box(Vec3::new(0.10, 0.80, 0.0), Vec3::new(0.26, 0.05, 0.40), WOOD_DARK);
    for z in [-0.09, 0.09] {
        mb.add_icosphere(Vec3::new(0.24, 0.79, z), 0.055, 0, [0.5, 0.86, 1.0]);
    }
    let tilt = Mat4::from_translation(Vec3::new(-0.24, 0.18, 0.0)) * Mat4::from_rotation_z(0.25);
    mb.add_cylinder_transformed(tilt, 0.13, 0.13, 0.80, 8, RED);
    for y in [0.14, 0.40, 0.66] {
        mb.add_cylinder_transformed(tilt * Mat4::from_translation(Vec3::Y * y), 0.135, 0.135, 0.06, 8, GOLD);
    }
    rod(&mut mb, Vec3::new(-0.44, 0.95, 0.0), Vec3::new(-0.50, 1.14, 0.04), 0.015, WHITE);
    mb.add_icosphere(Vec3::new(-0.51, 1.17, 0.04), 0.05, 0, [1.0, 0.7, 0.2]);
    mb.build()
}

fn build_king() -> MeshData {
    let mut mb = MeshBuilder::new();
    mouse_body(&mut mb, [0.42, 0.38, 0.46], [0.70, 0.66, 0.72]);
    // Ermine cape.
    mb.add_cylinder(Vec3::new(-0.10, 0.02, 0.0), 0.36, 0.20, 0.62, 8, DEEP_RED);
    mb.add_cylinder(Vec3::new(-0.10, 0.02, 0.0), 0.375, 0.36, 0.07, 8, WHITE);
    mb.add_cylinder(Vec3::new(-0.02, 0.56, 0.0), 0.22, 0.24, 0.07, 8, WHITE);
    // Crown.
    mb.add_cylinder(Vec3::new(0.04, 0.88, 0.0), 0.17, 0.19, 0.10, 8, GOLD);
    for i in 0..5 {
        let a = i as f32 / 5.0 * TAU;
        mb.add_cylinder(Vec3::new(0.04 + a.cos() * 0.15, 0.97, a.sin() * 0.15), 0.045, 0.0, 0.13, 4, GOLD);
        mb.add_icosphere(Vec3::new(0.04 + a.cos() * 0.15, 1.10, a.sin() * 0.15), 0.025, 0, RED);
    }
    // Sceptre: a fork stolen from the dinner table.
    rod(&mut mb, Vec3::new(0.26, 0.04, 0.22), Vec3::new(0.26, 0.98, 0.22), 0.022, TIN);
    for z in [0.16, 0.22, 0.28] {
        rod(&mut mb, Vec3::new(0.26, 0.98, z), Vec3::new(0.26, 1.18, z), 0.014, TIN);
    }
    mb.add_box(Vec3::new(0.26, 0.98, 0.22), Vec3::new(0.03, 0.03, 0.16), TIN);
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
        ToyKind::Jack => 1.8,
        ToyKind::Soldier => 1.5,
        ToyKind::Cannon => 0.8,
        ToyKind::Ballerina => 1.5,
        ToyKind::Robot => 1.6,
        ToyKind::Doll | ToyKind::Gingerbread => 1.3,
        _ => 1.4,
    }
}

pub fn mouse_height(kind: MouseKind) -> f32 {
    0.98 * mouse_scale(kind) + 0.05
}

// --- The room -------------------------------------------------------------------------------

/// Tree position: in the far corner, visible from both camera angles.
pub const TREE: Vec3 = Vec3::new(7.4, 0.0, -2.9);

pub fn tree_bulbs() -> Vec<(Vec3, usize)> {
    let mut out = Vec::new();
    let tiers = [(0.9, 2.3), (2.0, 1.8), (3.1, 1.3), (4.1, 0.85)];
    let mut ci = 0;
    for (ti, (y, r)) in tiers.iter().enumerate() {
        let n = 9 - ti * 2;
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU + ti as f32 * 0.6;
            // Only the half of the tree that faces into the room.
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            if dir.x > 0.55 && dir.z < 0.2 {
                continue;
            }
            out.push((TREE + Vec3::new(dir.x * r * 0.86, *y + 0.12, dir.z * r * 0.86), ci % BULB_COLORS.len()));
            ci += 1;
        }
    }
    out
}

pub fn tree_top() -> Vec3 {
    TREE + Vec3::new(0.0, 6.05, 0.0)
}

fn present(mb: &mut MeshBuilder, pos: Vec3, size: Vec3, yaw: f32, paper: Rgb, ribbon: Rgb) {
    let m = Mat4::from_translation(pos + Vec3::Y * size.y * 0.5) * Mat4::from_rotation_y(yaw);
    mb.add_box_transformed(m, size, paper);
    mb.add_box_transformed(m, Vec3::new(size.x + 0.03, size.y + 0.03, size.z * 0.16), ribbon);
    mb.add_box_transformed(m, Vec3::new(size.x * 0.16, size.y + 0.03, size.z + 0.03), ribbon);
    mb.add_icosphere(pos + Vec3::Y * (size.y + 0.08), size.x * 0.14, 0, ribbon);
}

/// Everything that never moves: floor, rug, walls, the tree, presents, the shelf, the rail.
pub fn build_room() -> MeshData {
    let mut mb = MeshBuilder::new();
    let (x0, x1) = (-22.0, WALL_X);
    let mid = (x0 + x1) * 0.5;
    let len = x1 - x0;

    // Floorboards running along the parade.
    let mut z = WALL_Z;
    let mut i = 0;
    while z < 16.0 {
        let c = if i % 2 == 0 { WOOD } else { WOOD_LIGHT };
        mb.add_box(Vec3::new(mid, -0.05, z + 0.35), Vec3::new(len, 0.1, 0.7), c);
        z += 0.7;
        i += 1;
    }
    // The parade rug: red for the toys, slate for the mice, gold trim and a centre line.
    let half = 1.15;
    mb.add_box(Vec3::new(-3.6, 0.012, 0.0), Vec3::new(7.2, 0.024, half * 2.0), RUG);
    mb.add_box(Vec3::new(4.4, 0.012, 0.0), Vec3::new(8.8, 0.024, half * 2.0), RUG_MICE);
    for z in [-half, half] {
        mb.add_box(Vec3::new(0.8, 0.016, z), Vec3::new(16.0, 0.03, 0.10), GOLD);
    }
    mb.add_box(Vec3::new(0.0, 0.018, 0.0), Vec3::new(0.08, 0.03, half * 2.0), GOLD);
    for s in 0..5 {
        mb.add_cylinder(Vec3::new(toy_x(s as f32), 0.022, 0.0), 0.40, 0.40, 0.01, 14, [0.60, 0.15, 0.19]);
    }

    // Back wall with striped paper and a skirting board.
    mb.add_box(Vec3::new(mid, 6.0, WALL_Z - 0.1), Vec3::new(len, 12.0, 0.2), WALL);
    let mut x = x0 + 0.6;
    while x < x1 {
        mb.add_box(Vec3::new(x, 6.4, WALL_Z + 0.01), Vec3::new(0.5, 11.2, 0.02), WALL_STRIPE);
        x += 1.6;
    }
    mb.add_box(Vec3::new(mid, 0.4, WALL_Z + 0.06), Vec3::new(len, 0.8, 0.12), SKIRTING);
    // End wall, with the mouse hole the army pours out of.
    mb.add_box(Vec3::new(WALL_X + 0.1, 6.0, 5.8), Vec3::new(0.2, 12.0, 20.6), WALL);
    mb.add_box(Vec3::new(WALL_X - 0.06, 0.4, 5.8), Vec3::new(0.12, 0.8, 20.6), SKIRTING);
    mb.add_box(Vec3::new(WALL_X - 0.13, 0.55, 0.0), Vec3::new(0.02, 1.1, 1.5), BLACK);
    let arch = Mat4::from_translation(Vec3::new(WALL_X - 0.14, 1.1, 0.0)) * Mat4::from_rotation_z(FRAC_PI_2);
    mb.add_cylinder_transformed(arch, 0.75, 0.75, 0.02, 14, BLACK);

    // The tree in the corner.
    mb.add_cylinder(TREE, 0.34, 0.28, 1.0, 8, WOOD_DARK);
    mb.add_cylinder(TREE + Vec3::Y * 0.0, 1.5, 1.7, 0.12, 12, DEEP_RED);
    for (i, (y, r, h)) in [(0.7, 2.5, 1.7), (1.8, 2.0, 1.6), (2.9, 1.5, 1.5), (3.9, 1.0, 1.4), (4.8, 0.6, 1.2)]
        .into_iter()
        .enumerate()
    {
        let c = if i % 2 == 0 { PINE_DARK } else { PINE_MID };
        mb.add_cylinder(TREE + Vec3::Y * y, r, 0.12, h, 9, c);
    }
    // Presents round the tree and along the back wall.
    let gifts: [(f32, f32, Vec3, f32, Rgb, Rgb); 8] = [
        (4.6, -3.2, Vec3::new(1.5, 1.2, 1.2), 0.3, RED, GOLD),
        (3.1, -3.5, Vec3::new(1.1, 1.9, 1.0), -0.2, [0.18, 0.50, 0.80], WHITE),
        (9.2, -3.6, Vec3::new(1.2, 0.9, 1.3), 0.5, GREEN, RED),
        (9.3, -2.2, Vec3::new(1.0, 1.5, 1.0), 0.1, [0.62, 0.30, 0.70], GOLD),
        (1.6, -3.6, Vec3::new(1.2, 0.8, 0.9), 0.15, [0.92, 0.62, 0.18], RED),
        (-7.9, -3.3, Vec3::new(1.6, 1.3, 1.2), -0.25, GREEN, GOLD),
        (-9.6, -2.6, Vec3::new(1.2, 2.2, 1.2), 0.4, RED, WHITE),
        (-11.4, -3.4, Vec3::new(1.4, 0.8, 1.1), -0.3, [0.18, 0.50, 0.80], GOLD),
    ];
    for (x, z, size, yaw, paper, ribbon) in gifts {
        present(&mut mb, Vec3::new(x, 0.0, z), size, yaw, paper, ribbon);
    }

    // The display shelf the new toys and trinkets wait on.
    let (sx0, sx1) = (shelf_x(0) - 0.75, shelf_x(4) + 0.75);
    let smid = (sx0 + sx1) * 0.5;
    mb.add_box(Vec3::new(smid, SHELF_Y - 0.06, SHELF_Z), Vec3::new(sx1 - sx0, 0.12, 1.1), WOOD_LIGHT);
    mb.add_box(Vec3::new(smid, SHELF_Y - 0.14, SHELF_Z + 0.52), Vec3::new(sx1 - sx0, 0.10, 0.06), GOLD);
    mb.add_box(Vec3::new(smid, SHELF_Y + 0.8, SHELF_Z - 0.56), Vec3::new(sx1 - sx0, 1.9, 0.08), [0.30, 0.22, 0.34]);
    for x in [sx0 + 0.08, sx1 - 0.08] {
        mb.add_box(Vec3::new(x, SHELF_Y * 0.5 + 0.4, SHELF_Z), Vec3::new(0.16, SHELF_Y + 0.9, 1.1), WOOD);
    }
    // The toy chest spare toys go back into.
    mb.add_box(Vec3::new(toy_x(5.6), 0.36, 0.0), Vec3::new(1.2, 0.72, 1.5), [0.26, 0.42, 0.62]);
    mb.add_box(Vec3::new(toy_x(5.6), 0.36, 0.0), Vec3::new(1.24, 0.12, 1.54), GOLD);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(toy_x(5.6) - 0.62, 1.05, 0.0)) * Mat4::from_rotation_z(-0.5),
        Vec3::new(0.10, 0.9, 1.5),
        [0.22, 0.36, 0.54],
    );
    mb.build()
}

// --- Props and effects ----------------------------------------------------------------------

/// A wrapped present about 0.6 across, white paper and ribbon so both can be tinted.
pub fn build_gift() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.26, 0.0), Vec3::new(0.56, 0.52, 0.56), WHITE);
    mb.add_box(Vec3::new(0.0, 0.54, 0.0), Vec3::new(0.62, 0.10, 0.62), [0.92, 0.92, 0.92]);
    mb.build()
}

/// The ribbon and bow that go on a gift (drawn separately so it keeps its own colour).
pub fn build_ribbon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.30, 0.0), Vec3::new(0.64, 0.61, 0.12), WHITE);
    mb.add_box(Vec3::new(0.0, 0.30, 0.0), Vec3::new(0.12, 0.61, 0.64), WHITE);
    for z in [-0.10, 0.10] {
        blob(&mut mb, Vec3::new(0.0, 0.67, z), Vec3::new(0.07, 0.07, 0.12), 0, WHITE);
    }
    mb.build()
}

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

pub fn build_unit_box() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::ONE, WHITE);
    mb.build()
}

/// A "+" lying flat: squeeze a toy in here.
pub fn build_plus() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.56, 0.03, 0.16), WHITE);
    mb.add_box(Vec3::ZERO, Vec3::new(0.16, 0.03, 0.56), WHITE);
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

pub fn build_cheese() -> MeshData {
    let mut mb = MeshBuilder::new();
    let (a, b, c) = (Vec3::new(-0.12, -0.07, -0.08), Vec3::new(0.14, -0.07, -0.08), Vec3::new(-0.12, -0.07, 0.10));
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
