//! Low-poly meshes for the board, the track pieces and the gift.
//!
//! Track meshes are built in cell-local space: the cell spans `0..1` in x and y, with y = 0
//! being the height a gift rolls at, and `0..DEPTH` in z coming out of the wall.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec2, Vec3};

use crate::levels::Level;
use crate::sim::{Board, Cargo, Cell, Dir, Piece};

/// How far track pieces stick out of the wall.
pub const DEPTH: f32 = 0.5;
pub const BALL_R: f32 = 0.27;
/// Track surfaces sit this far above the painted grid lines, so a shelf lies inside its tile.
pub const LIP: f32 = 0.1;
/// Height of the tray row's centre, below the board.
pub const TRAY_Y: f32 = -1.55;
pub const TRAY_H: f32 = 1.3;
/// Size a piece is drawn at in its tray slot.
pub const TRAY_SCALE: f32 = 0.68;

const CANDY_RED: [f32; 3] = [0.88, 0.15, 0.19];
const CANDY_WHITE: [f32; 3] = [0.97, 0.96, 0.93];
const STEEL: [f32; 3] = [0.50, 0.60, 0.72];
const STEEL_LIGHT: [f32; 3] = [0.74, 0.82, 0.90];
const GOLD: [f32; 3] = [1.0, 0.80, 0.24];
const WOOD: [f32; 3] = [0.62, 0.42, 0.24];
const WOOD_DARK: [f32; 3] = [0.36, 0.23, 0.13];
const RUBBER: [f32; 3] = [0.17, 0.19, 0.24];
const GLOW_GREEN: [f32; 3] = [0.45, 1.0, 0.55];

/// Stripe colours for a piece: the player's are candy cane, the level's own are frosted steel.
fn stripes(locked: bool) -> ([f32; 3], [f32; 3], [f32; 3]) {
    if locked {
        (STEEL, STEEL_LIGHT, [0.30, 0.38, 0.50])
    } else {
        (CANDY_RED, CANDY_WHITE, GOLD)
    }
}

fn striped_plank(mb: &mut MeshBuilder, from: Vec2, to: Vec2, locked: bool) {
    let (a, b, trim) = stripes(locked);
    let along = to - from;
    let len = along.length();
    let dir = along / len;
    let normal = Vec2::new(-dir.y, dir.x) * if dir.x >= 0.0 { 1.0 } else { -1.0 };
    let angle = dir.y.atan2(dir.x);
    const N: usize = 5;
    for i in 0..N {
        let mid = from + along * ((i as f32 + 0.5) / N as f32) - normal * 0.05;
        let m = Mat4::from_translation(Vec3::new(mid.x, mid.y, DEPTH * 0.5))
            * Mat4::from_rotation_z(angle);
        let color = if i % 2 == 0 { a } else { b };
        mb.add_box_transformed(m, Vec3::new(len / N as f32, 0.1, DEPTH), color);
    }
    // Back wall so the gift visibly rides a channel, and a low front lip.
    let mid = from + along * 0.5;
    let back = mid + normal * 0.09;
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(back.x, back.y, 0.035)) * Mat4::from_rotation_z(angle),
        Vec3::new(len, 0.18, 0.07),
        trim,
    );
    let lip = mid + normal * 0.02;
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(lip.x, lip.y, DEPTH - 0.03)) * Mat4::from_rotation_z(angle),
        Vec3::new(len, 0.05, 0.06),
        trim,
    );
}

pub fn build_piece(piece: Piece, locked: bool) -> MeshData {
    let mut mb = MeshBuilder::new();
    let (_, _, trim) = stripes(locked);
    let brace = if locked { [0.24, 0.30, 0.40] } else { [0.52, 0.10, 0.13] };
    match piece {
        Piece::Ramp(dir) => {
            let (hi, lo) = match dir {
                Dir::Right => (Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)),
                Dir::Left => (Vec2::new(1.0, 1.0), Vec2::new(0.0, 0.0)),
            };
            // Triangular brace filling the space under the slope.
            let inset = FRAC_1_SQRT_2 * 0.1;
            let corner = Vec3::new(hi.x, lo.y - LIP, 0.03);
            let top = Vec3::new(hi.x, hi.y - inset * 2.0, 0.03);
            let toe = Vec3::new(lo.x - (lo.x - hi.x) * inset * 2.0, lo.y - LIP, 0.03);
            if dir == Dir::Right {
                mb.push_triangle(corner, toe, top, brace);
            } else {
                mb.push_triangle(corner, top, toe, brace);
            }
            striped_plank(&mut mb, hi, lo, locked);
        }
        Piece::Shelf => {
            striped_plank(&mut mb, Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), locked);
            for x in [0.2, 0.8] {
                mb.add_box(Vec3::new(x, 0.21, 0.03), Vec3::new(0.08, 0.14, 0.06), trim);
            }
        }
        Piece::Booster(dir) => {
            mb.add_box(Vec3::new(0.5, -0.05, DEPTH * 0.5), Vec3::new(1.0, 0.1, DEPTH), RUBBER);
            for x in [0.14, 0.5, 0.86] {
                let m = Mat4::from_translation(Vec3::new(x, -0.05, 0.0))
                    * Mat4::from_rotation_x(FRAC_PI_2);
                mb.add_cylinder_transformed(m, 0.075, 0.075, DEPTH + 0.02, 6, trim);
            }
            mb.add_box(Vec3::new(0.5, 0.3, 0.025), Vec3::new(1.0, 0.6, 0.05), [0.10, 0.14, 0.20]);
            let glow = if locked { [0.55, 0.85, 1.0] } else { GLOW_GREEN };
            for x0 in [0.16, 0.44, 0.72] {
                let z = 0.06;
                let (back, tip) = match dir {
                    Dir::Right => (x0, x0 + 0.2),
                    Dir::Left => (x0 + 0.2, x0),
                };
                let a = Vec3::new(back, 0.12, z);
                let b = Vec3::new(tip, 0.3, z);
                let c = Vec3::new(back, 0.48, z);
                if dir == Dir::Right {
                    mb.push_triangle(a, b, c, glow);
                } else {
                    mb.push_triangle(a, c, b, glow);
                }
            }
        }
        Piece::Spring => {
            let z = DEPTH * 0.5;
            mb.add_box(Vec3::new(0.5, -0.05, z), Vec3::new(0.9, 0.1, DEPTH), trim);
            for (i, y) in [0.02, 0.09, 0.16].into_iter().enumerate() {
                let r = if i % 2 == 0 { 0.2 } else { 0.15 };
                mb.add_cylinder(Vec3::new(0.5, y, z), r, r, 0.045, 8, [0.72, 0.76, 0.82]);
            }
            let pad = if locked { STEEL } else { CANDY_RED };
            mb.add_cylinder(Vec3::new(0.5, 0.23, z), 0.36, 0.36, 0.07, 10, pad);
        }
    }
    mb.build()
}

pub fn build_gift(cargo: Cargo) -> MeshData {
    let mut mb = MeshBuilder::new();
    match cargo {
        Cargo::Present => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_R, 2, |d| {
                if d.x.abs() < 0.2 || d.z.abs() < 0.2 {
                    GOLD
                } else {
                    [0.86, 0.13, 0.20]
                }
            });
            mb.add_icosphere(Vec3::new(0.0, BALL_R * 0.98, 0.0), 0.07, 0, GOLD);
        }
        Cargo::Bauble => {
            mb.add_icosphere_colored(Vec3::ZERO, BALL_R, 2, |d| {
                if d.y.abs() < 0.16 {
                    [0.96, 0.98, 1.0]
                } else if d.y > 0.0 {
                    [0.30, 0.74, 1.0]
                } else {
                    [0.20, 0.52, 0.92]
                }
            });
            mb.add_cylinder(Vec3::new(0.0, BALL_R * 0.9, 0.0), 0.07, 0.06, 0.09, 6, GOLD);
        }
    }
    mb.build()
}

pub fn build_bell() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.1, 0.0), 0.19, 0.07, 0.22, 8, GOLD);
    mb.add_cylinder(Vec3::new(0.0, -0.13, 0.0), 0.22, 0.19, 0.04, 8, [1.0, 0.9, 0.5]);
    mb.add_icosphere(Vec3::new(0.0, 0.14, 0.0), 0.05, 0, [1.0, 0.9, 0.5]);
    mb.add_icosphere(Vec3::new(0.0, -0.15, 0.0), 0.06, 0, [0.78, 0.5, 0.12]);
    mb.build()
}

/// A flat square picture frame, one cell across, centred on the origin.
pub fn build_frame(thickness: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let t = thickness;
    let white = [1.0, 1.0, 1.0];
    mb.add_box(Vec3::new(0.0, 0.5 - t * 0.5, 0.0), Vec3::new(1.0, t, 0.02), white);
    mb.add_box(Vec3::new(0.0, -0.5 + t * 0.5, 0.0), Vec3::new(1.0, t, 0.02), white);
    mb.add_box(Vec3::new(-0.5 + t * 0.5, 0.0, 0.0), Vec3::new(t, 1.0 - 2.0 * t, 0.02), white);
    mb.add_box(Vec3::new(0.5 - t * 0.5, 0.0, 0.0), Vec3::new(t, 1.0 - 2.0 * t, 0.02), white);
    mb.build()
}

/// The big GO button, centred on the origin.
pub fn build_button() -> MeshData {
    let mut mb = MeshBuilder::new();
    let white = [1.0, 1.0, 1.0];
    let m = Mat4::from_rotation_x(FRAC_PI_2);
    mb.add_cylinder_transformed(m, 0.5, 0.46, 0.22, 16, white);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.13, 0.13, 0.03), [1.0, 1.0, 1.0]);
    mb.build()
}

/// Breadcrumb dots along the last attempt's path.
pub fn build_trail(points: &[Vec2]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = DEPTH * 0.5;
    for p in points {
        let r = 0.045;
        let c = Vec3::new(p.x, p.y, z);
        mb.push_quad(
            c + Vec3::new(-r, 0.0, 0.0),
            c + Vec3::new(0.0, -r, 0.0),
            c + Vec3::new(r, 0.0, 0.0),
            c + Vec3::new(0.0, r, 0.0),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

/// World-space x of the left edge of column `x`.
pub fn board_x(board: &Board, x: f32) -> f32 {
    x - board.w as f32 * 0.5
}

/// Where the tray's slots sit: the level's pieces, then the GO button.
#[derive(Clone, Debug)]
pub struct TrayLayout {
    pub slot_w: f32,
    left: f32,
    pub slots: usize,
}

impl TrayLayout {
    pub fn new(board: &Board, pieces: usize) -> Self {
        let slots = pieces + 1;
        let slot_w = (board.w as f32 + 0.6) / slots as f32;
        let slot_w = slot_w.min(1.45);
        Self { slot_w, left: -slot_w * slots as f32 * 0.5, slots }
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
}

fn add_crate(mb: &mut MeshBuilder, x: f32, y: f32) {
    let z = DEPTH * 0.5;
    mb.add_box(Vec3::new(x + 0.5, y + 0.45, z), Vec3::new(0.98, 1.1, DEPTH), WOOD);
    let front = DEPTH + 0.01;
    for (cx, cy, sx, sy) in [
        (0.5, 0.93, 0.98, 0.12),
        (0.5, -0.03, 0.98, 0.12),
        (0.07, 0.45, 0.12, 0.84),
        (0.93, 0.45, 0.12, 0.84),
    ] {
        mb.add_box(Vec3::new(x + cx, y + cy, front), Vec3::new(sx, sy, 0.04), WOOD_DARK);
    }
    let m = Mat4::from_translation(Vec3::new(x + 0.5, y + 0.45, front))
        * Mat4::from_rotation_z(FRAC_PI_4);
    mb.add_box_transformed(m, Vec3::new(1.08, 0.1, 0.03), WOOD_DARK);
}

fn add_hopper(mb: &mut MeshBuilder, x: f32, y: f32) {
    let c = Vec3::new(x + 0.5, y, DEPTH * 0.5);
    mb.add_cylinder(c + Vec3::Y * 0.02, 0.3, 0.3, 0.16, 8, GOLD);
    mb.add_cylinder(c + Vec3::Y * 0.18, 0.3, 0.5, 0.56, 8, [0.13, 0.55, 0.30]);
    mb.add_cylinder(c + Vec3::Y * 0.74, 0.54, 0.54, 0.1, 8, GOLD);
    mb.add_cylinder(c + Vec3::Y * 0.40, 0.42, 0.44, 0.1, 8, CANDY_WHITE);
}

fn add_sack(mb: &mut MeshBuilder, x: f32, y: f32) {
    let c = Vec3::new(x + 0.5, y - LIP, DEPTH * 0.5);
    mb.add_cylinder(c, 0.36, 0.46, 0.5, 9, [0.72, 0.12, 0.16]);
    mb.add_cylinder(c + Vec3::Y * 0.5, 0.5, 0.5, 0.12, 9, CANDY_WHITE);
    mb.add_cylinder(c + Vec3::Y * 0.62, 0.44, 0.44, 0.01, 9, [0.25, 0.05, 0.07]);
    // A gold star tag on the front.
    let tag = Vec3::new(x + 0.5, y + 0.14, DEPTH * 0.5 + 0.41);
    mb.add_box_transformed(
        Mat4::from_translation(tag) * Mat4::from_rotation_z(FRAC_PI_4),
        Vec3::new(0.17, 0.17, 0.03),
        GOLD,
    );
    mb.add_box(tag, Vec3::new(0.17, 0.17, 0.03), GOLD);
}

/// Everything about a level that never moves: wall, grid, crates, hopper, sack, the level's
/// own track pieces and the tray plates.
pub fn build_level(level: &Level, board: &Board, tray: &TrayLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let w = board.w as f32;
    let h = board.h as f32;

    // Workshop wall and the wooden frame of the pegboard.
    mb.add_box(Vec3::new(0.0, h * 0.5 - 1.5, -0.6), Vec3::new(60.0, 44.0, 0.2), [0.09, 0.14, 0.22]);
    mb.add_box(
        Vec3::new(0.0, h * 0.5 - LIP, -0.22),
        Vec3::new(w + 0.5, h + 0.5, 0.3),
        WOOD_DARK,
    );
    // Grid tiles: a soft checkerboard so every cell reads as its own square.
    for y in 0..board.h {
        for x in 0..board.w {
            let shade = if (x + y) % 2 == 0 { [0.20, 0.33, 0.42] } else { [0.17, 0.29, 0.38] };
            let cx = board_x(board, x as f32) + 0.5;
            let cy = y as f32 + 0.5 - LIP;
            mb.add_box(Vec3::new(cx, cy, -0.06), Vec3::new(0.94, 0.94, 0.04), shade);
        }
    }
    // Workshop floor the board stands on.
    mb.add_box(Vec3::new(0.0, -LIP - 0.13, 0.2), Vec3::new(w + 0.9, 0.26, 1.3), WOOD);

    for y in 0..board.h {
        for x in 0..board.w {
            let wx = board_x(board, x as f32);
            let wy = y as f32;
            match board.get(x, y) {
                Cell::Block => add_crate(&mut mb, wx, wy),
                Cell::Hopper => add_hopper(&mut mb, wx, wy),
                Cell::Goal => add_sack(&mut mb, wx, wy),
                Cell::Track { piece, locked: true } => {
                    let mesh = build_piece(piece, true);
                    mb.add_mesh(&mesh, Mat4::from_translation(Vec3::new(wx, wy, 0.0)));
                }
                _ => {}
            }
        }
    }

    // Tray plates.
    let plate = if level.cargo == Cargo::Bauble { [0.14, 0.20, 0.36] } else { [0.15, 0.22, 0.31] };
    for slot in 0..tray.slots {
        let c = tray.center(slot);
        mb.add_box(
            Vec3::new(c.x, c.y, -0.1),
            Vec3::new(tray.slot_w - 0.12, TRAY_H - 0.1, 0.16),
            plate,
        );
    }
    mb.build()
}

/// Offset from the gift's touch-down point to its centre for a path heading along `along`.
pub fn ride_offset(along: Vec2, on_slope: bool) -> Vec2 {
    if on_slope && along.length_squared() > 1e-6 {
        let d = along.normalize();
        let n = Vec2::new(-d.y, d.x);
        (if n.y < 0.0 { -n } else { n }) * BALL_R
    } else {
        Vec2::new(0.0, BALL_R)
    }
}
