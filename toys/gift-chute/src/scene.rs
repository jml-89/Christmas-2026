//! Low-poly meshes for the workshop wall, the parts and the cargo.
//!
//! Part meshes are built around the part's own origin in the x/y plane, with z running from
//! the wall (0) out towards the camera (`DEPTH`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec2, Vec3};

use crate::machine::{
    BOARD_H, BOARD_W, CargoKind, FAN_HALF_WIDTH, FAN_REACH, Kind, Level, SACK_HEIGHT, SACK_INNER_HALF,
};

/// How far parts stick out of the wall.
pub const DEPTH: f32 = 0.5;
/// Height of the tray row's centre, below the board.
pub const TRAY_Y: f32 = -1.15;
pub const TRAY_H: f32 = 1.3;

const CANDY_RED: [f32; 3] = [0.88, 0.15, 0.19];
const CANDY_WHITE: [f32; 3] = [0.97, 0.96, 0.93];
const GOLD: [f32; 3] = [1.0, 0.80, 0.24];
const WOOD: [f32; 3] = [0.62, 0.42, 0.24];
const WOOD_DARK: [f32; 3] = [0.36, 0.23, 0.13];
const RUBBER: [f32; 3] = [0.17, 0.19, 0.24];
const BELT: [f32; 3] = [0.38, 0.43, 0.54];
const STEEL: [f32; 3] = [0.62, 0.70, 0.80];
const GREEN: [f32; 3] = [0.13, 0.55, 0.30];
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A box lying in the x/y plane, turned by `angle` about z.
fn slab(mb: &mut MeshBuilder, center: Vec3, size: Vec3, angle: f32, color: [f32; 3]) {
    mb.add_box_transformed(
        Mat4::from_translation(center) * Mat4::from_rotation_z(angle),
        size,
        color,
    );
}

/// A cylinder whose axis points out of the wall.
fn puck(mb: &mut MeshBuilder, x: f32, y: f32, z0: f32, z1: f32, radius: f32, segments: u32, color: [f32; 3]) {
    let m = Mat4::from_translation(at(x, y, z0)) * Mat4::from_rotation_x(FRAC_PI_2);
    mb.add_cylinder_transformed(m, radius, radius, z1 - z0, segments, color);
}

fn striped_bar(mb: &mut MeshBuilder, half_len: f32, thickness: f32, stripes: usize, a: [f32; 3], b: [f32; 3]) {
    let step = half_len * 2.0 / stripes as f32;
    for i in 0..stripes {
        let x = -half_len + step * (i as f32 + 0.5);
        mb.add_box(
            at(x, 0.0, DEPTH * 0.5),
            Vec3::new(step, thickness, DEPTH),
            if i % 2 == 0 { a } else { b },
        );
    }
}

/// The moving plank of a seesaw, hinged at its origin.
pub fn build_seesaw_plank() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(
        at(0.0, 0.0, DEPTH * 0.5),
        Vec3::new(2.4, 0.12, DEPTH),
        [0.80, 0.60, 0.34],
    );
    for x in [-1.15, 1.15] {
        mb.add_box(at(x, 0.14, DEPTH * 0.5), Vec3::new(0.1, 0.28, DEPTH), CANDY_RED);
    }
    puck(&mut mb, 0.0, 0.0, DEPTH, DEPTH + 0.05, 0.09, 8, GOLD);
    mb.build()
}

/// The spinning part of a fan, centred on its hub with the axle along x.
pub fn build_fan_blades() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..3 {
        let m = Mat4::from_rotation_x(i as f32 * TAU / 3.0)
            * Mat4::from_translation(at(0.0, 0.16, 0.0))
            * Mat4::from_rotation_y(0.5);
        mb.add_box_transformed(m, Vec3::new(0.03, 0.3, 0.14), CANDY_WHITE);
    }
    mb.add_icosphere(Vec3::ZERO, 0.07, 0, GOLD);
    mb.build()
}

/// The clown that pops out of a jack-in-the-box, with its base at the origin pointing up +y.
pub fn build_jack_head() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH * 0.5;
    for (i, y) in [0.0, 0.09, 0.18, 0.27].into_iter().enumerate() {
        let r = if i % 2 == 0 { 0.13 } else { 0.09 };
        mb.add_cylinder(at(0.0, y, z), r, r, 0.05, 8, STEEL);
    }
    mb.add_icosphere(at(0.0, 0.48, z), 0.17, 1, [1.0, 0.82, 0.66]);
    mb.add_cylinder(at(0.0, 0.58, z), 0.16, 0.02, 0.26, 8, CANDY_RED);
    mb.add_icosphere(at(0.0, 0.86, z), 0.05, 0, CANDY_WHITE);
    mb.add_icosphere(at(0.0, 0.47, z + 0.17), 0.045, 0, CANDY_RED);
    mb.build()
}

/// The translucent stream in front of a fan, starting at the fan's mouth.
pub fn build_fan_stream() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH * 0.5;
    let x0 = 0.3;
    mb.push_quad(
        at(x0, -FAN_HALF_WIDTH * 0.7, z),
        at(x0 + FAN_REACH, -FAN_HALF_WIDTH, z),
        at(x0 + FAN_REACH, FAN_HALF_WIDTH, z),
        at(x0, FAN_HALF_WIDTH * 0.7, z),
        WHITE,
    );
    mb.build()
}

pub fn build_part(kind: Kind, flip: bool) -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH * 0.5;
    match kind {
        Kind::Plank => {
            striped_bar(&mut mb, 1.0, 0.16, 8, CANDY_RED, CANDY_WHITE);
            for x in [-0.9, 0.9] {
                puck(&mut mb, x, 0.0, DEPTH, DEPTH + 0.03, 0.045, 6, GOLD);
            }
        }
        Kind::Peg => {
            puck(&mut mb, 0.0, 0.0, 0.0, DEPTH, 0.15, 10, GOLD);
            puck(&mut mb, 0.0, 0.0, DEPTH, DEPTH + 0.03, 0.07, 8, CANDY_RED);
        }
        Kind::Trampoline => {
            mb.add_box(at(0.0, 0.07, z), Vec3::new(1.1, 0.06, DEPTH), [0.20, 0.86, 0.48]);
            mb.add_box(at(0.0, 0.0, z), Vec3::new(1.2, 0.09, DEPTH * 0.9), [0.10, 0.30, 0.22]);
            for x in [-0.52, 0.52] {
                mb.add_box(at(x, -0.03, z), Vec3::new(0.16, 0.14, DEPTH + 0.04), STEEL);
            }
        }
        Kind::Conveyor => {
            mb.add_box(at(0.0, 0.0, z), Vec3::new(1.72, 0.28, DEPTH), BELT);
            for x in [-0.86, 0.86] {
                puck(&mut mb, x, 0.0, 0.0, DEPTH, 0.14, 10, BELT);
                puck(&mut mb, x, 0.0, DEPTH, DEPTH + 0.03, 0.08, 8, STEEL);
            }
            // Chevrons on the face show which way the top of the belt runs.
            let dir = if flip { -1.0 } else { 1.0 };
            for x0 in [-0.5, -0.1, 0.3] {
                let x = (x0 + 0.1) * dir;
                let (a, b, c) = (
                    at(x - 0.1 * dir, -0.09, DEPTH + 0.01),
                    at(x + 0.1 * dir, 0.0, DEPTH + 0.01),
                    at(x - 0.1 * dir, 0.09, DEPTH + 0.01),
                );
                if flip {
                    mb.push_triangle(a, c, b, [0.45, 1.0, 0.55]);
                } else {
                    mb.push_triangle(a, b, c, [0.45, 1.0, 0.55]);
                }
            }
        }
        Kind::Fan => {
            mb.add_box(at(-0.12, 0.0, z), Vec3::new(0.36, 0.7, DEPTH), [0.16, 0.42, 0.62]);
            mb.add_box(at(0.19, 0.31, z), Vec3::new(0.22, 0.08, DEPTH), STEEL);
            mb.add_box(at(0.19, -0.31, z), Vec3::new(0.22, 0.08, DEPTH), STEEL);
            mb.push_triangle(
                at(-0.2, -0.14, DEPTH + 0.01),
                at(0.0, 0.0, DEPTH + 0.01),
                at(-0.2, 0.14, DEPTH + 0.01),
                GOLD,
            );
        }
        Kind::JackBox => {
            mb.add_box(at(0.0, -0.02, z), Vec3::new(0.6, 0.56, DEPTH), [0.20, 0.36, 0.78]);
            mb.add_box(at(0.0, 0.27, z), Vec3::new(0.64, 0.06, DEPTH + 0.04), GOLD);
            slab(
                &mut mb,
                at(0.0, -0.1, DEPTH + 0.01),
                Vec3::new(0.2, 0.2, 0.02),
                FRAC_PI_4,
                GOLD,
            );
            // An arrow on the face shows which way it punches.
            mb.push_triangle(
                at(-0.13, 0.08, DEPTH + 0.025),
                at(0.13, 0.08, DEPTH + 0.025),
                at(0.0, 0.24, DEPTH + 0.025),
                CANDY_WHITE,
            );
            // The crank.
            mb.add_box(at(0.0, -0.33, z), Vec3::new(0.3, 0.05, 0.1), STEEL);
        }
        Kind::Seesaw => {
            let (a, b, c) = (at(-0.3, -0.5, 0.0), at(0.3, -0.5, 0.0), at(0.0, -0.06, 0.0));
            let front = Vec3::Z * DEPTH;
            mb.push_triangle(a + front, b + front, c + front, GREEN);
            mb.push_quad(a, a + front, c + front, c, [0.10, 0.44, 0.24]);
            mb.push_quad(c, c + front, b + front, b, [0.10, 0.44, 0.24]);
        }
        Kind::Snowball => {
            mb.add_icosphere_colored(at(0.0, 0.0, z), 0.3, 2, |d| {
                if (d.x * 7.0).sin() * (d.y * 5.0).cos() > 0.55 {
                    [0.80, 0.88, 0.98]
                } else {
                    [0.96, 0.98, 1.0]
                }
            });
        }
        Kind::Balloon => {
            mb.add_icosphere_colored(at(0.0, 0.02, z), 0.34, 2, |d| {
                if d.x + d.y > 1.0 {
                    [1.0, 0.72, 0.76]
                } else {
                    [0.95, 0.22, 0.36]
                }
            });
            mb.add_cylinder(at(0.0, -0.4, z), 0.07, 0.02, 0.08, 6, [0.75, 0.14, 0.24]);
            mb.add_box(at(0.0, -0.58, z), Vec3::new(0.02, 0.34, 0.02), CANDY_WHITE);
        }
        Kind::Nutcracker => {
            mb.add_box(at(0.0, -0.39, z), Vec3::new(0.22, 0.12, DEPTH * 0.7), RUBBER);
            mb.add_box(at(0.0, -0.21, z), Vec3::new(0.2, 0.24, DEPTH * 0.6), [0.18, 0.26, 0.62]);
            mb.add_box(at(0.0, 0.03, z), Vec3::new(0.22, 0.26, DEPTH * 0.64), CANDY_RED);
            mb.add_box(at(0.0, 0.03, z + DEPTH * 0.33), Vec3::new(0.05, 0.22, 0.02), GOLD);
            mb.add_box(at(0.0, 0.23, z), Vec3::new(0.2, 0.16, DEPTH * 0.56), [1.0, 0.82, 0.66]);
            mb.add_box(at(0.0, 0.2, z + DEPTH * 0.29), Vec3::new(0.14, 0.05, 0.03), CANDY_WHITE);
            mb.add_box(at(0.0, 0.38, z), Vec3::new(0.22, 0.14, DEPTH * 0.6), RUBBER);
            mb.add_box(at(0.0, 0.33, z + DEPTH * 0.3), Vec3::new(0.22, 0.03, 0.03), GOLD);
        }
        Kind::Crate => {
            mb.add_box(at(0.0, 0.0, z), Vec3::splat(0.58).with_z(DEPTH * 0.9), WOOD);
            let front = DEPTH * 0.95;
            for (x, y, w, h) in [
                (0.0, 0.26, 0.6, 0.08),
                (0.0, -0.26, 0.6, 0.08),
                (-0.26, 0.0, 0.08, 0.6),
                (0.26, 0.0, 0.08, 0.6),
            ] {
                mb.add_box(at(x, y, front), Vec3::new(w, h, 0.04), WOOD_DARK);
            }
            slab(
                &mut mb,
                at(0.0, 0.0, front),
                Vec3::new(0.66, 0.07, 0.03),
                FRAC_PI_4,
                WOOD_DARK,
            );
        }
    }
    mb.build()
}

/// Rough half-extents of a part in its own frame, for picking it up and framing it.
pub fn part_half_extents(kind: Kind) -> Vec2 {
    match kind {
        Kind::Plank => Vec2::new(1.0, 0.08),
        Kind::Peg => Vec2::splat(0.15),
        Kind::Trampoline => Vec2::new(0.6, 0.1),
        Kind::Conveyor => Vec2::new(1.0, 0.14),
        Kind::Fan => Vec2::new(0.3, 0.35),
        Kind::JackBox => Vec2::splat(0.3),
        Kind::Seesaw => Vec2::new(1.2, 0.5),
        Kind::Snowball => Vec2::splat(0.3),
        Kind::Balloon => Vec2::splat(0.34),
        Kind::Nutcracker => Vec2::new(0.11, 0.45),
        Kind::Crate => Vec2::splat(0.3),
    }
}

pub fn build_cargo(kind: CargoKind) -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH * 0.5;
    match kind {
        CargoKind::Present => {
            mb.add_icosphere_colored(at(0.0, 0.0, z), 0.25, 2, |d| {
                if d.x.abs() < 0.2 || d.y.abs() < 0.2 {
                    GOLD
                } else {
                    [0.86, 0.13, 0.20]
                }
            });
            mb.add_icosphere(at(0.0, 0.0, z + 0.25), 0.06, 0, GOLD);
        }
        CargoKind::Parcel => {
            mb.add_box(at(0.0, 0.0, z), Vec3::new(0.48, 0.48, DEPTH * 0.9), [0.16, 0.62, 0.36]);
            mb.add_box(at(0.0, 0.0, z), Vec3::new(0.1, 0.49, DEPTH * 0.92), GOLD);
            mb.add_box(at(0.0, 0.0, z), Vec3::new(0.49, 0.1, DEPTH * 0.92), GOLD);
            mb.add_icosphere(at(0.0, 0.0, DEPTH * 0.97), 0.07, 0, GOLD);
        }
        CargoKind::Bauble => {
            mb.add_icosphere_colored(at(0.0, 0.0, z), 0.22, 2, |d| {
                if d.y.abs() < 0.16 {
                    [0.96, 0.98, 1.0]
                } else if d.y > 0.0 {
                    [0.30, 0.74, 1.0]
                } else {
                    [0.20, 0.52, 0.92]
                }
            });
            mb.add_cylinder(at(0.0, 0.2, z), 0.06, 0.05, 0.08, 6, GOLD);
        }
    }
    mb.build()
}

pub fn build_bell() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(at(0.0, -0.1, 0.0), 0.19, 0.07, 0.22, 8, GOLD);
    mb.add_cylinder(at(0.0, -0.13, 0.0), 0.22, 0.19, 0.04, 8, [1.0, 0.9, 0.5]);
    mb.add_icosphere(at(0.0, 0.14, 0.0), 0.05, 0, [1.0, 0.9, 0.5]);
    mb.add_icosphere(at(0.0, -0.15, 0.0), 0.06, 0, [0.78, 0.5, 0.12]);
    mb.build()
}

/// A flat rectangular frame one unit across, centred on the origin.
pub fn build_frame(thickness: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let t = thickness;
    mb.add_box(at(0.0, 0.5 - t * 0.5, 0.0), Vec3::new(1.0, t, 0.02), WHITE);
    mb.add_box(at(0.0, -0.5 + t * 0.5, 0.0), Vec3::new(1.0, t, 0.02), WHITE);
    mb.add_box(at(-0.5 + t * 0.5, 0.0, 0.0), Vec3::new(t, 1.0 - 2.0 * t, 0.02), WHITE);
    mb.add_box(at(0.5 - t * 0.5, 0.0, 0.0), Vec3::new(t, 1.0 - 2.0 * t, 0.02), WHITE);
    mb.build()
}

/// A round push button of diameter 1 facing the camera.
pub fn build_button() -> MeshData {
    let mut mb = MeshBuilder::new();
    puck(&mut mb, 0.0, 0.0, 0.0, 0.22, 0.5, 18, WHITE);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.13, 0.13, 0.03), WHITE);
    mb.build()
}

/// Breadcrumb dots along the last attempt's path.
pub fn build_trail(points: &[Vec2]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH + 0.05;
    for p in points {
        let r = 0.06;
        let c = at(p.x, p.y, z);
        mb.push_quad(
            c + at(-r, 0.0, 0.0),
            c + at(0.0, -r, 0.0),
            c + at(r, 0.0, 0.0),
            c + at(0.0, r, 0.0),
            WHITE,
        );
    }
    mb.build()
}

/// Where the tray's slots sit: the level's part kinds, then the GO button.
#[derive(Clone, Debug)]
pub struct TrayLayout {
    pub slot_w: f32,
    left: f32,
    pub slots: usize,
}

impl TrayLayout {
    pub fn new(kinds: usize) -> Self {
        let slots = kinds + 1;
        let slot_w = ((BOARD_W + 0.5) / slots as f32).min(1.5);
        Self {
            slot_w,
            left: BOARD_W * 0.5 - slot_w * slots as f32 * 0.5,
            slots,
        }
    }

    pub fn center(&self, slot: usize) -> Vec2 {
        Vec2::new(self.left + self.slot_w * (slot as f32 + 0.5), TRAY_Y)
    }

    /// Which slot a world-space point is over. The last slot is the GO button.
    pub fn slot_at(&self, p: Vec2) -> Option<usize> {
        if (p.y - TRAY_Y).abs() > TRAY_H * 0.5 {
            return None;
        }
        let i = ((p.x - self.left) / self.slot_w).floor();
        (i >= 0.0 && (i as usize) < self.slots).then_some(i as usize)
    }

    /// Scale to draw a part at so it fits its slot.
    pub fn icon_scale(&self, kind: Kind) -> f32 {
        let half = part_half_extents(kind);
        ((self.slot_w - 0.3) / (half.x * 2.0))
            .min((TRAY_H - 0.55) / (half.y * 2.0))
            .min(1.0)
    }
}

/// Everything about a level that never moves: wall, pegboard, blocks, the sack and the tray.
pub fn build_level(level: &Level, tray: &TrayLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let (w, h) = (BOARD_W, BOARD_H);

    // Workshop wall, the wooden frame and the pegboard itself.
    mb.add_box(
        at(w * 0.5, h * 0.5 - 1.5, -0.6),
        Vec3::new(60.0, 44.0, 0.2),
        [0.09, 0.14, 0.22],
    );
    mb.add_box(at(w * 0.5, h * 0.5, -0.22), Vec3::new(w + 0.5, h + 0.5, 0.3), WOOD_DARK);
    mb.add_box(at(w * 0.5, h * 0.5, -0.08), Vec3::new(w, h, 0.06), [0.17, 0.29, 0.38]);
    // Peg holes on the half-unit, brighter on the whole unit, so distances are easy to judge.
    for iy in 1..(h * 2.0) as i32 {
        for ix in 1..(w * 2.0) as i32 {
            let whole = ix % 2 == 0 && iy % 2 == 0;
            let (s, c) = if whole {
                (0.07, [0.27, 0.42, 0.52])
            } else {
                (0.04, [0.21, 0.34, 0.44])
            };
            mb.add_box(at(ix as f32 * 0.5, iy as f32 * 0.5, -0.045), Vec3::new(s, s, 0.02), c);
        }
    }
    // Floor the board stands on.
    mb.add_box(at(w * 0.5, -0.14, 0.2), Vec3::new(w + 0.9, 0.28, 1.3), WOOD);

    for wall in level.walls {
        let c = at(wall.x + wall.w * 0.5, wall.y + wall.h * 0.5, DEPTH * 0.5);
        mb.add_box(c, Vec3::new(wall.w, wall.h, DEPTH), WOOD);
        // A darker border on the front face.
        let t = 0.06_f32.min(wall.w * 0.25).min(wall.h * 0.25);
        let front = DEPTH + 0.005;
        mb.add_box(
            at(c.x, wall.y + wall.h - t * 0.5, front),
            Vec3::new(wall.w, t, 0.02),
            WOOD_DARK,
        );
        mb.add_box(at(c.x, wall.y + t * 0.5, front), Vec3::new(wall.w, t, 0.02), WOOD_DARK);
        mb.add_box(at(wall.x + t * 0.5, c.y, front), Vec3::new(t, wall.h, 0.02), WOOD_DARK);
        mb.add_box(
            at(wall.x + wall.w - t * 0.5, c.y, front),
            Vec3::new(t, wall.h, 0.02),
            WOOD_DARK,
        );
    }

    // Santa's sack: red cloth with a white cuff and a gold tag.
    let (sx, sy) = level.sack;
    let outer = SACK_INNER_HALF + 0.05;
    let cloth = [0.72, 0.12, 0.16];
    for side in [-1.0, 1.0] {
        mb.add_box(
            at(sx + side * outer, sy + SACK_HEIGHT * 0.5, DEPTH * 0.5),
            Vec3::new(0.1, SACK_HEIGHT, DEPTH + 0.1),
            cloth,
        );
        mb.add_box(
            at(sx + side * outer, sy + SACK_HEIGHT - 0.06, DEPTH * 0.5),
            Vec3::new(0.16, 0.14, DEPTH + 0.16),
            CANDY_WHITE,
        );
    }
    mb.add_box(
        at(sx, sy + 0.05, DEPTH * 0.5),
        Vec3::new(outer * 2.0 + 0.1, 0.1, DEPTH + 0.1),
        cloth,
    );
    mb.add_box(
        at(sx, sy + SACK_HEIGHT * 0.5, 0.01),
        Vec3::new(outer * 2.0, SACK_HEIGHT, 0.02),
        [0.40, 0.07, 0.10],
    );
    let tag = at(sx, sy + 0.34, 0.03);
    slab(&mut mb, tag, Vec3::new(0.26, 0.26, 0.02), FRAC_PI_4, GOLD);
    slab(&mut mb, tag, Vec3::new(0.26, 0.26, 0.02), 0.0, GOLD);

    // Tray plates.
    for slot in 0..tray.slots {
        let c = tray.center(slot);
        mb.add_box(
            at(c.x, c.y, -0.1),
            Vec3::new(tray.slot_w - 0.12, TRAY_H - 0.1, 0.16),
            [0.15, 0.22, 0.31],
        );
    }
    mb.build()
}
