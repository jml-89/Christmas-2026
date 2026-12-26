//! Low-poly dollhouse geometry: the long living room, its sleepy residents, and Santa in pieces
//! (so the app can pose him like a marionette).

use std::f32::consts::{PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Quat, Vec3};

use crate::levels::{LevelSpec, WatcherKind};

/// Depth of the back wall and of the things standing against it.
pub const WALL_Z: f32 = -3.4;
pub const WALL_H: f32 = 4.6;
/// Half-width of the carpet runner Santa walks along.
pub const LANE_HALF: f32 = 0.8;
pub const DOG_Z: f32 = -1.75;
pub const CAT_Z: f32 = -2.25;
pub const CAT_Y: f32 = 1.25;
pub const KID_Z: f32 = -2.75;
pub const KID_Y: f32 = 2.62;
pub const FIRE_X: f32 = -1.7;

const SANTA_RED: [f32; 3] = [0.86, 0.12, 0.14];
const FUR: [f32; 3] = [0.97, 0.97, 0.95];
const SKIN: [f32; 3] = [0.98, 0.78, 0.66];
const BOOT: [f32; 3] = [0.10, 0.08, 0.09];
const GOLD: [f32; 3] = [1.0, 0.80, 0.22];
const SACK: [f32; 3] = [0.52, 0.36, 0.20];
const WOOD: [f32; 3] = [0.46, 0.28, 0.16];
const WOOD_DARK: [f32; 3] = [0.30, 0.17, 0.10];
const WOOD_LIGHT: [f32; 3] = [0.56, 0.36, 0.21];
const WALLPAPER: [f32; 3] = [0.20, 0.30, 0.36];
const WALLPAPER_STRIPE: [f32; 3] = [0.17, 0.26, 0.32];
const WAINSCOT: [f32; 3] = [0.74, 0.70, 0.62];
const CARPET: [f32; 3] = [0.50, 0.10, 0.14];
const CARPET_TRIM: [f32; 3] = [0.82, 0.62, 0.22];
const BRICK: [f32; 3] = [0.52, 0.24, 0.18];
const BRICK_DARK: [f32; 3] = [0.38, 0.17, 0.13];
const PINE_DARK: [f32; 3] = [0.07, 0.30, 0.19];
const PINE_MID: [f32; 3] = [0.10, 0.40, 0.24];
const SOFA: [f32; 3] = [0.24, 0.36, 0.30];
const CHAIR: [f32; 3] = [0.56, 0.26, 0.26];
const DOG_FUR: [f32; 3] = [0.80, 0.58, 0.32];
const DOG_EAR: [f32; 3] = [0.50, 0.32, 0.18];
const CAT_FUR: [f32; 3] = [0.24, 0.24, 0.30];
const CAT_LIGHT: [f32; 3] = [0.90, 0.90, 0.92];
const PAJAMA: [f32; 3] = [0.30, 0.48, 0.86];
const PAJAMA_STRIPE: [f32; 3] = [0.92, 0.94, 1.0];

pub const BULB_COLORS: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.26],
    [1.0, 0.82, 0.22],
    [0.24, 0.95, 0.50],
    [0.38, 0.78, 1.0],
    [1.0, 0.50, 0.90],
];

pub fn tree_x(spec: &LevelSpec) -> f32 {
    spec.goal_x + 1.9
}

fn rod(mb: &mut MeshBuilder, a: Vec3, b: Vec3, radius: f32, color: [f32; 3]) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
    mb.add_cylinder_transformed(Mat4::from_rotation_translation(rot, a), radius, radius, len, 6, color);
}

/// Window centres along the back wall (kept clear of landings and tall furniture).
pub fn window_positions(spec: &LevelSpec) -> Vec<f32> {
    let mut out = Vec::new();
    let mut x = 2.6;
    while x < spec.goal_x - 1.0 {
        let near_kid = spec
            .watchers
            .iter()
            .any(|w| w.kind == WatcherKind::Kid && (w.x - x).abs() < 2.4);
        let near_tall = spec.safe_spots.iter().any(|s| *s > 0.0 && (s - x).abs() < 1.3);
        if !near_kid && !near_tall {
            out.push(x);
        }
        x += 3.4;
    }
    out
}

/// Everything in the room that never moves.
pub fn build_room(spec: &LevelSpec) -> MeshData {
    let mut mb = MeshBuilder::new();
    let x0 = -16.0;
    let x1 = spec.goal_x + 18.0;
    let len = x1 - x0;
    let mid = (x0 + x1) * 0.5;

    // Floorboards
    let mut i = 0;
    let mut z = WALL_Z;
    while z < 9.0 {
        let c = if i % 2 == 0 { WOOD } else { WOOD_LIGHT };
        mb.add_box(Vec3::new(mid, -0.05, z + 0.3), Vec3::new(len, 0.1, 0.6), c);
        z += 0.6;
        i += 1;
    }
    // Carpet runner with gold trim
    let run0 = -0.9;
    let run1 = spec.goal_x + 0.9;
    let run_mid = (run0 + run1) * 0.5;
    mb.add_box(
        Vec3::new(run_mid, 0.012, 0.0),
        Vec3::new(run1 - run0, 0.024, LANE_HALF * 2.0 + 0.3),
        CARPET_TRIM,
    );
    mb.add_box(
        Vec3::new(run_mid, 0.02, 0.0),
        Vec3::new(run1 - run0 - 0.16, 0.03, LANE_HALF * 2.0 + 0.1),
        CARPET,
    );

    // Back wall: striped wallpaper over panelled wainscot
    let mut sx = x0;
    let mut k = 0;
    while sx < x1 {
        let c = if k % 2 == 0 { WALLPAPER } else { WALLPAPER_STRIPE };
        mb.add_box(
            Vec3::new(sx + 0.5, WALL_H * 0.5, WALL_Z - 0.1),
            Vec3::new(1.0, WALL_H, 0.2),
            c,
        );
        sx += 1.0;
        k += 1;
    }
    // Shadowy upper wall so the camera never sees past the room
    mb.add_box(
        Vec3::new(mid, WALL_H + 3.0, WALL_Z - 0.1),
        Vec3::new(len, 6.0, 0.2),
        [0.10, 0.13, 0.17],
    );
    mb.add_box(Vec3::new(mid, 0.55, WALL_Z + 0.03), Vec3::new(len, 1.1, 0.08), WAINSCOT);
    mb.add_box(Vec3::new(mid, 1.13, WALL_Z + 0.06), Vec3::new(len, 0.08, 0.14), FUR);
    mb.add_box(Vec3::new(mid, 0.07, WALL_Z + 0.07), Vec3::new(len, 0.14, 0.14), FUR);
    // Crown moulding where the garland hangs
    mb.add_box(
        Vec3::new(mid, WALL_H - 0.1, WALL_Z + 0.05),
        Vec3::new(len, 0.2, 0.12),
        WOOD_DARK,
    );

    // Window frames (the panes are a separate glowing mesh)
    for wx in window_positions(spec) {
        let c = Vec3::new(wx, 2.55, WALL_Z + 0.04);
        mb.add_box(c + Vec3::new(0.0, 0.95, 0.0), Vec3::new(1.7, 0.12, 0.14), FUR);
        mb.add_box(c - Vec3::new(0.0, 0.95, 0.0), Vec3::new(1.9, 0.14, 0.22), FUR);
        mb.add_box(c + Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.12, 1.9, 0.14), FUR);
        mb.add_box(c - Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.12, 1.9, 0.14), FUR);
        mb.add_box(c + Vec3::new(0.0, 0.0, 0.02), Vec3::new(0.07, 1.8, 0.08), FUR);
        mb.add_box(c + Vec3::new(0.0, 0.0, 0.02), Vec3::new(1.5, 0.07, 0.08), FUR);
        // Snow heaped on the sill
        mb.add_box(
            c + Vec3::new(0.0, -0.84, 0.03),
            Vec3::new(1.5, 0.12, 0.06),
            [0.9, 0.94, 1.0],
        );
    }

    add_fireplace(&mut mb);
    add_tree(&mut mb, spec);

    // Hiding places between the watched stretches
    for (i, &s) in spec.safe_spots.iter().enumerate().skip(1) {
        if s > spec.goal_x - 2.4 {
            continue;
        }
        match i % 3 {
            1 => add_grandfather_clock(&mut mb, s),
            2 => add_sofa(&mut mb, s),
            _ => add_bookshelf(&mut mb, s),
        }
    }

    for w in &spec.watchers {
        match w.kind {
            WatcherKind::Dog => add_dog_bed(&mut mb, w.x),
            WatcherKind::Cat => add_armchair(&mut mb, w.x),
            WatcherKind::Kid => add_landing(&mut mb, w.x),
        }
    }

    // A plate of cookies and a glass of milk, left out by the tree
    let tx = spec.goal_x - 0.2;
    mb.add_cylinder(Vec3::new(tx, 0.0, -2.3), 0.07, 0.07, 0.7, 6, WOOD_DARK);
    mb.add_cylinder(Vec3::new(tx, 0.7, -2.3), 0.42, 0.42, 0.06, 10, WOOD);
    mb.add_cylinder(Vec3::new(tx - 0.1, 0.76, -2.3), 0.2, 0.2, 0.025, 10, FUR);
    mb.add_cylinder(
        Vec3::new(tx - 0.14, 0.785, -2.28),
        0.07,
        0.07,
        0.03,
        7,
        [0.78, 0.55, 0.30],
    );
    mb.add_cylinder(
        Vec3::new(tx - 0.04, 0.785, -2.36),
        0.07,
        0.07,
        0.03,
        7,
        [0.72, 0.50, 0.26],
    );
    mb.add_cylinder(Vec3::new(tx + 0.22, 0.76, -2.2), 0.06, 0.07, 0.18, 8, [0.96, 0.97, 1.0]);

    mb.build()
}

fn add_fireplace(mb: &mut MeshBuilder) {
    let x = FIRE_X;
    let z = WALL_Z + 0.45;
    // Chimney breast
    mb.add_box(
        Vec3::new(x, WALL_H * 0.5, WALL_Z + 0.25),
        Vec3::new(2.5, WALL_H, 0.5),
        BRICK_DARK,
    );
    // Surround: two piers and a lintel around the dark firebox
    mb.add_box(Vec3::new(x - 1.05, 0.85, z + 0.25), Vec3::new(0.5, 1.7, 0.9), BRICK);
    mb.add_box(Vec3::new(x + 1.05, 0.85, z + 0.25), Vec3::new(0.5, 1.7, 0.9), BRICK);
    mb.add_box(Vec3::new(x, 1.5, z + 0.25), Vec3::new(1.6, 0.4, 0.9), BRICK);
    mb.add_box(
        Vec3::new(x, 0.65, z - 0.1),
        Vec3::new(1.6, 1.3, 0.1),
        [0.05, 0.04, 0.04],
    );
    // Mortar lines
    for (i, y) in [0.45, 0.9, 1.35].into_iter().enumerate() {
        let off = if i % 2 == 0 { 0.0 } else { 0.02 };
        mb.add_box(
            Vec3::new(x - 1.05, y, z + 0.71 + off),
            Vec3::new(0.5, 0.03, 0.02),
            BRICK_DARK,
        );
        mb.add_box(
            Vec3::new(x + 1.05, y, z + 0.71 + off),
            Vec3::new(0.5, 0.03, 0.02),
            BRICK_DARK,
        );
    }
    // Mantel shelf
    mb.add_box(Vec3::new(x, 1.78, z + 0.3), Vec3::new(2.9, 0.14, 1.1), WOOD_DARK);
    // Hearth stone and logs
    mb.add_box(
        Vec3::new(x, 0.04, z + 0.55),
        Vec3::new(2.7, 0.08, 1.5),
        [0.36, 0.34, 0.36],
    );
    rod(
        mb,
        Vec3::new(x - 0.5, 0.16, z + 0.2),
        Vec3::new(x + 0.5, 0.16, z + 0.3),
        0.09,
        WOOD_DARK,
    );
    rod(
        mb,
        Vec3::new(x - 0.45, 0.2, z + 0.42),
        Vec3::new(x + 0.45, 0.24, z + 0.12),
        0.08,
        WOOD,
    );
    // Stockings hung by the chimney with care
    for (i, c) in [[0.86, 0.14, 0.16], [0.14, 0.58, 0.30], [0.86, 0.14, 0.16]]
        .into_iter()
        .enumerate()
    {
        let sx = x - 0.9 + i as f32 * 0.9;
        mb.add_box(Vec3::new(sx, 1.62, z + 0.87), Vec3::new(0.2, 0.1, 0.05), FUR);
        mb.add_box(Vec3::new(sx, 1.42, z + 0.87), Vec3::new(0.17, 0.32, 0.05), c);
        mb.add_box(Vec3::new(sx + 0.08, 1.27, z + 0.87), Vec3::new(0.3, 0.13, 0.05), c);
    }
    // Candlesticks on the mantel
    for dx in [-1.15, 1.15] {
        mb.add_cylinder(Vec3::new(x + dx, 1.85, z + 0.35), 0.08, 0.05, 0.06, 6, GOLD);
        mb.add_cylinder(Vec3::new(x + dx, 1.91, z + 0.35), 0.035, 0.035, 0.3, 6, FUR);
    }
}

fn add_tree(mb: &mut MeshBuilder, spec: &LevelSpec) {
    let base = Vec3::new(tree_x(spec), 0.0, -1.5);
    mb.add_cylinder(base, 0.42, 0.36, 0.3, 8, [0.62, 0.20, 0.18]);
    mb.add_cylinder(base + Vec3::Y * 0.3, 0.14, 0.12, 0.5, 6, WOOD_DARK);
    for (i, (y, r, h)) in [(0.6, 1.25, 1.2), (1.3, 1.0, 1.1), (1.95, 0.75, 1.0), (2.55, 0.5, 0.9)]
        .into_iter()
        .enumerate()
    {
        let c = if i % 2 == 0 { PINE_DARK } else { PINE_MID };
        mb.add_cylinder(base + Vec3::Y * y, r, 0.0, h, 9, c);
    }
}

/// Fairy lights on the tree: (position, colour index).
pub fn tree_bulbs(spec: &LevelSpec) -> Vec<(Vec3, usize)> {
    let base = Vec3::new(tree_x(spec), 0.0, -1.5);
    let mut out = Vec::new();
    let mut k = 0;
    for (ti, (y, r, h)) in [
        (0.6_f32, 1.25_f32, 1.2_f32),
        (1.3, 1.0, 1.1),
        (1.95, 0.75, 1.0),
        (2.55, 0.5, 0.9),
    ]
    .into_iter()
    .enumerate()
    {
        let n = 3 + (r * 4.0) as usize;
        for j in 0..n {
            let a = PI * (j as f32 + 0.5 + 0.4 * (ti % 2) as f32) / n as f32;
            let up = 0.12 + 0.2 * ((j + ti) % 2) as f32;
            let rr = r * (1.0 - up / h) + 0.03;
            out.push((
                base + Vec3::new(a.cos() * rr, y + up, a.sin() * rr),
                k % BULB_COLORS.len(),
            ));
            k += 1;
        }
    }
    out
}

pub fn tree_top(spec: &LevelSpec) -> Vec3 {
    Vec3::new(tree_x(spec), 3.55, -1.5)
}

/// Garland bulbs swagged along the crown moulding.
pub fn garland_bulbs(spec: &LevelSpec) -> Vec<(Vec3, usize)> {
    let mut out = Vec::new();
    let mut x = -12.0;
    let mut k = 0;
    while x < spec.goal_x + 14.0 {
        let sag = 0.22 * (x * 1.4).sin().abs();
        out.push((Vec3::new(x, WALL_H - 0.32 - sag, WALL_Z + 0.14), k % BULB_COLORS.len()));
        x += 0.75;
        k += 1;
    }
    out
}

fn add_grandfather_clock(mb: &mut MeshBuilder, x: f32) {
    let z = WALL_Z + 0.4;
    mb.add_box(Vec3::new(x, 0.15, z), Vec3::new(0.8, 0.3, 0.55), WOOD_DARK);
    mb.add_box(Vec3::new(x, 1.2, z), Vec3::new(0.6, 1.8, 0.45), WOOD);
    mb.add_box(Vec3::new(x, 2.45, z), Vec3::new(0.8, 0.8, 0.55), WOOD_DARK);
    mb.add_box(Vec3::new(x, 2.9, z), Vec3::new(0.9, 0.12, 0.62), WOOD);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(x, 2.45, z + 0.28)) * Mat4::from_rotation_x(PI * 0.5),
        0.28,
        0.28,
        0.03,
        12,
        [0.96, 0.93, 0.82],
    );
    mb.add_box(Vec3::new(x, 2.53, z + 0.32), Vec3::new(0.03, 0.2, 0.02), BOOT);
    mb.add_box(Vec3::new(x + 0.06, 2.45, z + 0.32), Vec3::new(0.14, 0.03, 0.02), BOOT);
    mb.add_box(
        Vec3::new(x, 1.2, z + 0.23),
        Vec3::new(0.36, 1.3, 0.02),
        [0.10, 0.07, 0.06],
    );
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(x, 0.8, z + 0.25)) * Mat4::from_rotation_x(PI * 0.5),
        0.12,
        0.12,
        0.03,
        8,
        GOLD,
    );
    mb.add_box(Vec3::new(x, 1.3, z + 0.25), Vec3::new(0.03, 0.9, 0.02), GOLD);
}

fn add_sofa(mb: &mut MeshBuilder, x: f32) {
    let z = WALL_Z + 0.75;
    mb.add_box(Vec3::new(x, 0.3, z), Vec3::new(2.2, 0.4, 0.95), SOFA);
    mb.add_box(Vec3::new(x, 0.85, z - 0.35), Vec3::new(2.2, 0.9, 0.28), SOFA);
    mb.add_box(Vec3::new(x - 1.2, 0.5, z), Vec3::new(0.3, 0.8, 1.0), [0.20, 0.31, 0.26]);
    mb.add_box(Vec3::new(x + 1.2, 0.5, z), Vec3::new(0.3, 0.8, 1.0), [0.20, 0.31, 0.26]);
    mb.add_box(
        Vec3::new(x - 0.5, 0.56, z + 0.05),
        Vec3::new(0.95, 0.14, 0.8),
        [0.30, 0.44, 0.36],
    );
    mb.add_box(
        Vec3::new(x + 0.5, 0.56, z + 0.05),
        Vec3::new(0.95, 0.14, 0.8),
        [0.30, 0.44, 0.36],
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(x - 0.75, 0.86, z - 0.1)) * Mat4::from_rotation_z(0.3),
        Vec3::new(0.42, 0.42, 0.16),
        [0.86, 0.20, 0.20],
    );
    for dx in [-1.2, 1.2] {
        mb.add_box(Vec3::new(x + dx, 0.05, z + 0.4), Vec3::new(0.14, 0.1, 0.14), WOOD_DARK);
    }
    // Framed picture above
    mb.add_box(Vec3::new(x, 2.6, WALL_Z + 0.05), Vec3::new(1.3, 0.9, 0.08), GOLD);
    mb.add_box(
        Vec3::new(x, 2.6, WALL_Z + 0.08),
        Vec3::new(1.1, 0.7, 0.06),
        [0.30, 0.46, 0.62],
    );
    mb.add_cylinder(Vec3::new(x - 0.2, 2.28, WALL_Z + 0.12), 0.3, 0.0, 0.45, 4, FUR);
}

fn add_bookshelf(mb: &mut MeshBuilder, x: f32) {
    let z = WALL_Z + 0.35;
    mb.add_box(Vec3::new(x, 1.3, z), Vec3::new(1.5, 2.6, 0.5), WOOD_DARK);
    let spines = [
        [0.76, 0.20, 0.20],
        [0.20, 0.46, 0.66],
        [0.86, 0.66, 0.24],
        [0.24, 0.52, 0.34],
        [0.56, 0.30, 0.60],
    ];
    for row in 0..4 {
        let y = 0.42 + row as f32 * 0.6;
        mb.add_box(
            Vec3::new(x, y + 0.02, z + 0.2),
            Vec3::new(1.3, 0.46, 0.14),
            [0.12, 0.08, 0.06],
        );
        let mut bx = x - 0.6;
        let mut k = row;
        while bx < x + 0.55 {
            let w = 0.09 + 0.04 * ((k * 7) % 3) as f32;
            let h = 0.30 + 0.05 * ((k * 5) % 3) as f32;
            mb.add_box(
                Vec3::new(bx + w * 0.5, y - 0.2 + h * 0.5, z + 0.24),
                Vec3::new(w, h, 0.12),
                spines[k % spines.len()],
            );
            bx += w + 0.015;
            k += 1;
        }
    }
}

fn add_dog_bed(mb: &mut MeshBuilder, x: f32) {
    mb.add_cylinder(Vec3::new(x, 0.0, DOG_Z), 0.95, 0.95, 0.03, 14, [0.30, 0.42, 0.62]);
    mb.add_cylinder(Vec3::new(x, 0.03, DOG_Z), 0.78, 0.84, 0.12, 14, [0.84, 0.76, 0.62]);
    // A well-chewed bone
    let b = Vec3::new(x + 0.85, 0.06, DOG_Z + 0.75);
    rod(mb, b - Vec3::X * 0.16, b + Vec3::X * 0.16, 0.035, FUR);
    mb.add_icosphere(b - Vec3::X * 0.17, 0.06, 0, FUR);
    mb.add_icosphere(b + Vec3::X * 0.17, 0.06, 0, FUR);
}

fn add_armchair(mb: &mut MeshBuilder, x: f32) {
    let z = CAT_Z - 0.1;
    mb.add_box(Vec3::new(x, 0.28, z + 0.2), Vec3::new(1.2, 0.36, 1.0), CHAIR);
    mb.add_box(
        Vec3::new(x, 0.55, z + 0.25),
        Vec3::new(0.86, 0.16, 0.8),
        [0.66, 0.34, 0.32],
    );
    mb.add_box(Vec3::new(x, 0.75, z - 0.12), Vec3::new(1.2, 1.0, 0.32), CHAIR);
    mb.add_box(
        Vec3::new(x - 0.62, 0.5, z + 0.2),
        Vec3::new(0.26, 0.72, 1.0),
        [0.48, 0.22, 0.22],
    );
    mb.add_box(
        Vec3::new(x + 0.62, 0.5, z + 0.2),
        Vec3::new(0.26, 0.72, 1.0),
        [0.48, 0.22, 0.22],
    );
    for (dx, dz) in [(-0.55, 0.6), (0.55, 0.6)] {
        mb.add_box(Vec3::new(x + dx, 0.05, z + dz), Vec3::new(0.12, 0.1, 0.12), WOOD_DARK);
    }
}

/// Upstairs landing with a banister: the kid peers through it.
fn add_landing(mb: &mut MeshBuilder, x: f32) {
    let y = KID_Y - 0.08;
    mb.add_box(Vec3::new(x, y, WALL_Z + 0.6), Vec3::new(2.6, 0.16, 1.2), WOOD);
    for dx in [-1.1, 1.1] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x + dx, y - 0.45, WALL_Z + 0.4)) * Mat4::from_rotation_x(-0.7),
            Vec3::new(0.12, 0.12, 1.1),
            WOOD_DARK,
        );
    }
    // Dark doorway behind
    mb.add_box(
        Vec3::new(x, y + 1.0, WALL_Z + 0.02),
        Vec3::new(1.1, 1.85, 0.06),
        [0.05, 0.05, 0.08],
    );
    mb.add_box(Vec3::new(x, y + 1.96, WALL_Z + 0.04), Vec3::new(1.3, 0.1, 0.1), FUR);
    // Banister
    let front = WALL_Z + 1.14;
    mb.add_box(Vec3::new(x, y + 0.78, front), Vec3::new(2.6, 0.08, 0.1), WOOD_DARK);
    let mut bx = x - 1.2;
    while bx <= x + 1.21 {
        if (bx - x).abs() > 0.3 {
            mb.add_box(Vec3::new(bx, y + 0.42, front), Vec3::new(0.06, 0.68, 0.06), FUR);
        }
        bx += 0.3;
    }
}

/// Glowing window panes: drawn emissive and tinted from deep night to dawn.
pub fn build_windows(spec: &LevelSpec) -> MeshData {
    let mut mb = MeshBuilder::new();
    for wx in window_positions(spec) {
        mb.add_box(
            Vec3::new(wx, 2.55, WALL_Z + 0.01),
            Vec3::new(1.5, 1.8, 0.04),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

// ---------------------------------------------------------------------------------------------
// Santa, in pieces. He faces +X. Origins: body at the floor, limbs at their joints.
// ---------------------------------------------------------------------------------------------

pub const HIP_Y: f32 = 0.52;
pub const HIP_Z: f32 = 0.14;
pub const SHOULDER_Y: f32 = 1.04;
pub const SHOULDER_Z: f32 = 0.37;
pub const SACK_ANCHOR: Vec3 = Vec3::new(-0.22, 1.10, 0.0);

pub fn build_santa_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.48, 0.0), 0.41, 0.31, 0.66, 9, SANTA_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.42, 0.0), 0.44, 0.43, 0.12, 9, FUR);
    mb.add_cylinder(Vec3::new(0.0, 0.70, 0.0), 0.395, 0.375, 0.10, 9, BOOT);
    mb.add_box(Vec3::new(0.38, 0.75, 0.0), Vec3::new(0.04, 0.13, 0.15), GOLD);
    // Fur placket down the front
    mb.add_box(Vec3::new(0.35, 0.96, 0.0), Vec3::new(0.06, 0.34, 0.10), FUR);
    // Head, beard, nose, eyes
    mb.add_icosphere(Vec3::new(0.03, 1.31, 0.0), 0.215, 1, SKIN);
    mb.add_icosphere(Vec3::new(0.13, 1.19, 0.0), 0.18, 1, FUR);
    mb.add_icosphere(Vec3::new(0.02, 1.26, 0.0), 0.225, 1, FUR);
    mb.add_icosphere(Vec3::new(0.25, 1.31, 0.0), 0.045, 0, [0.95, 0.52, 0.48]);
    for z in [-0.085, 0.085] {
        mb.add_box(Vec3::new(0.215, 1.38, z), Vec3::new(0.03, 0.045, 0.035), BOOT);
    }
    // Hat: fur brim, floppy cone, pom-pom
    mb.add_cylinder(Vec3::new(0.02, 1.43, 0.0), 0.235, 0.225, 0.09, 9, FUR);
    let tilt = Mat4::from_translation(Vec3::new(0.02, 1.51, 0.0)) * Mat4::from_rotation_z(0.62);
    mb.add_cylinder_transformed(tilt, 0.21, 0.04, 0.46, 8, SANTA_RED);
    mb.add_icosphere(tilt.transform_point3(Vec3::new(0.0, 0.5, 0.0)), 0.085, 0, FUR);
    mb.build()
}

/// Leg hanging down from the hip joint at the origin.
pub fn build_santa_leg() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.40, 0.0), 0.115, 0.13, 0.42, 7, SANTA_RED);
    mb.add_cylinder(Vec3::new(0.0, -0.42, 0.0), 0.13, 0.13, 0.07, 7, FUR);
    mb.add_box(Vec3::new(0.06, -0.47, 0.0), Vec3::new(0.32, 0.12, 0.20), BOOT);
    mb.build()
}

/// Arm hanging down from the shoulder joint at the origin.
pub fn build_santa_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.34, 0.0), 0.085, 0.10, 0.36, 7, SANTA_RED);
    mb.add_cylinder(Vec3::new(0.0, -0.40, 0.0), 0.105, 0.105, 0.07, 7, FUR);
    mb.add_icosphere(Vec3::new(0.0, -0.47, 0.0), 0.095, 0, [0.16, 0.50, 0.28]);
    mb.build()
}

/// The sack, hanging from its anchor at the origin, with two sleigh bells tied on.
pub fn build_sack() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(-0.16, -0.36, 0.0), 0.37, 1, SACK);
    mb.add_cylinder(Vec3::new(-0.08, -0.10, 0.0), 0.16, 0.08, 0.16, 7, SACK);
    mb.add_cylinder(Vec3::new(-0.08, -0.04, 0.0), 0.10, 0.10, 0.04, 7, GOLD);
    mb.add_box(
        Vec3::new(-0.34, -0.22, 0.2),
        Vec3::new(0.2, 0.2, 0.06),
        [0.64, 0.46, 0.26],
    );
    // A present poking out and the bells
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.2, 0.0, -0.1)) * Mat4::from_rotation_z(0.4),
        Vec3::new(0.2, 0.2, 0.2),
        [0.20, 0.62, 0.86],
    );
    for z in [-0.24, 0.24] {
        mb.add_icosphere(Vec3::new(-0.02, -0.5, z * 0.9), 0.07, 0, GOLD);
    }
    mb.build()
}

// ---------------------------------------------------------------------------------------------
// The residents
// ---------------------------------------------------------------------------------------------

/// Curled-up dog body, nose toward -X (the fireplace end). Origin on the bed.
pub fn build_dog_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.05, 0.30, 0.0), Vec3::new(0.95, 0.36, 0.5), DOG_FUR);
    mb.add_icosphere(Vec3::new(0.42, 0.32, 0.0), 0.30, 1, DOG_FUR);
    mb.add_icosphere(Vec3::new(-0.32, 0.32, 0.0), 0.27, 1, DOG_FUR);
    for z in [-0.17, 0.17] {
        mb.add_box(Vec3::new(-0.62, 0.17, z), Vec3::new(0.42, 0.12, 0.13), DOG_FUR);
        mb.add_box(Vec3::new(0.50, 0.17, z * 1.6), Vec3::new(0.3, 0.14, 0.14), DOG_EAR);
    }
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-0.34, 0.33, 0.0)) * Mat4::from_rotation_z(PI * 0.5),
        0.285,
        0.285,
        0.07,
        8,
        [0.86, 0.14, 0.16],
    );
    mb.build()
}

/// Dog head, neck joint at the origin, nose toward -X.
pub fn build_dog_head() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(-0.14, 0.06, 0.0), 0.23, 1, DOG_FUR);
    mb.add_box(
        Vec3::new(-0.38, 0.0, 0.0),
        Vec3::new(0.24, 0.15, 0.18),
        [0.90, 0.72, 0.48],
    );
    mb.add_icosphere(Vec3::new(-0.50, 0.04, 0.0), 0.05, 0, BOOT);
    for z in [-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-0.08, 0.06, z * 0.22)) * Mat4::from_rotation_x(z * 0.35),
            Vec3::new(0.16, 0.30, 0.05),
            DOG_EAR,
        );
    }
    mb.build()
}

pub fn build_dog_tail() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.06, 0.03, 0.42, 5, DOG_FUR);
    mb.build()
}

/// A closed-or-open eye: a small sphere the app squashes flat to shut it.
pub fn build_eye() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 1, [1.0, 1.0, 1.0]);
    mb.build()
}

/// Loafing cat, facing the camera (+Z). Origin under its belly.
pub fn build_cat_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(0.0, 0.17, 0.0), 0.2, 1, CAT_FUR);
    mb.add_icosphere(Vec3::new(0.2, 0.16, -0.02), 0.19, 1, CAT_FUR);
    mb.add_icosphere(Vec3::new(-0.2, 0.16, -0.02), 0.19, 1, CAT_FUR);
    mb.add_box(Vec3::new(0.0, 0.05, 0.1), Vec3::new(0.5, 0.1, 0.22), CAT_FUR);
    for x in [-0.14, 0.14] {
        mb.add_icosphere(Vec3::new(x, 0.05, 0.22), 0.055, 0, CAT_LIGHT);
    }
    mb.add_icosphere(Vec3::new(0.0, 0.14, 0.17), 0.09, 0, CAT_LIGHT);
    mb.build()
}

/// Cat head, facing +Z, origin at the neck.
pub fn build_cat_head() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(0.0, 0.13, 0.0), 0.16, 1, CAT_FUR);
    for x in [-1.0_f32, 1.0] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(x * 0.10, 0.23, 0.0)) * Mat4::from_rotation_z(-x * 0.3),
            0.065,
            0.0,
            0.14,
            4,
            CAT_FUR,
        );
    }
    mb.add_icosphere(Vec3::new(0.0, 0.09, 0.14), 0.05, 0, CAT_LIGHT);
    mb.add_icosphere(Vec3::new(0.0, 0.11, 0.18), 0.02, 0, [0.95, 0.55, 0.60]);
    mb.build()
}

/// Cat tail dangling from the origin.
pub fn build_cat_tail() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.42, 0.0), 0.035, 0.045, 0.42, 5, CAT_FUR);
    mb.add_icosphere(Vec3::new(0.0, -0.43, 0.0), 0.045, 0, CAT_LIGHT);
    mb.build()
}

/// The kid in pyjamas, facing +Z, clutching a flashlight. Origin at the feet.
pub fn build_kid() -> MeshData {
    let mut mb = MeshBuilder::new();
    for x in [-0.09, 0.09] {
        mb.add_cylinder(Vec3::new(x, 0.0, 0.0), 0.07, 0.08, 0.36, 6, PAJAMA);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.34, 0.0), 0.2, 0.16, 0.42, 7, PAJAMA);
    mb.add_cylinder(Vec3::new(0.0, 0.44, 0.0), 0.2, 0.19, 0.05, 7, PAJAMA_STRIPE);
    mb.add_cylinder(Vec3::new(0.0, 0.58, 0.0), 0.185, 0.175, 0.05, 7, PAJAMA_STRIPE);
    mb.add_icosphere(Vec3::new(0.0, 0.93, 0.0), 0.19, 1, SKIN);
    mb.add_icosphere(Vec3::new(0.0, 0.99, -0.04), 0.195, 1, [0.36, 0.22, 0.12]);
    for x in [-0.07, 0.07] {
        mb.add_box(Vec3::new(x, 0.94, 0.18), Vec3::new(0.035, 0.05, 0.02), BOOT);
    }
    // Both arms reach forward round the flashlight
    for x in [-0.17, 0.17] {
        rod(
            &mut mb,
            Vec3::new(x, 0.7, 0.0),
            Vec3::new(x * 0.4, 0.62, 0.26),
            0.055,
            PAJAMA,
        );
    }
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(0.0, 0.62, 0.22)) * Mat4::from_rotation_x(PI * 0.5),
        0.05,
        0.08,
        0.22,
        7,
        [0.92, 0.78, 0.20],
    );
    mb.build()
}

/// Where the flashlight sits relative to the kid's feet.
pub const KID_TORCH: Vec3 = Vec3::new(0.0, 0.62, 0.46);

// ---------------------------------------------------------------------------------------------
// Light, signs and sparkle
// ---------------------------------------------------------------------------------------------

/// Cone of light: apex at the origin, unit circle at y = -1. The app shears it onto the floor.
pub fn build_light_cone() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 20;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        mb.push_triangle(
            Vec3::ZERO,
            Vec3::new(a0.cos(), -1.0, a0.sin()),
            Vec3::new(a1.cos(), -1.0, a1.sin()),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

/// Gaze pyramid: apex at the origin, a 2x2 square at y = -1.
pub fn build_gaze_pyramid() -> MeshData {
    let mut mb = MeshBuilder::new();
    let c = [
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, -1.0, -1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(-1.0, -1.0, 1.0),
    ];
    for i in 0..4 {
        mb.push_triangle(Vec3::ZERO, c[i], c[(i + 1) % 4], [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// Flat unit disc on the floor (radius 1).
pub fn build_disc() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 1.0, 1.0, 0.01, 24, [1.0, 1.0, 1.0]);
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
        mb.push_quad(o1, o0, o0 * inner, o1 * inner, [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// Unit cube centred on the origin (zone strips, dust motes).
pub fn build_unit_box() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::ONE, [1.0, 1.0, 1.0]);
    mb.build()
}

fn glyph_bar(mb: &mut MeshBuilder, x: f32, y: f32, w: f32, h: f32) {
    mb.add_box(Vec3::new(x, y, 0.0), Vec3::new(w, h, 0.07), [1.0, 1.0, 1.0]);
}

/// A snoozy "Z".
pub fn build_glyph_z() -> MeshData {
    let mut mb = MeshBuilder::new();
    glyph_bar(&mut mb, 0.0, 0.2, 0.36, 0.09);
    glyph_bar(&mut mb, 0.0, -0.2, 0.36, 0.09);
    mb.add_box_transformed(Mat4::from_rotation_z(0.87), Vec3::new(0.5, 0.09, 0.07), [1.0, 1.0, 1.0]);
    mb.build()
}

/// "?" — something stirred.
pub fn build_glyph_question() -> MeshData {
    let mut mb = MeshBuilder::new();
    glyph_bar(&mut mb, 0.0, 0.26, 0.30, 0.09);
    glyph_bar(&mut mb, 0.125, 0.16, 0.09, 0.22);
    glyph_bar(&mut mb, 0.06, 0.05, 0.2, 0.09);
    glyph_bar(&mut mb, 0.0, -0.04, 0.09, 0.14);
    glyph_bar(&mut mb, 0.0, -0.26, 0.1, 0.1);
    mb.build()
}

/// "!" — wide awake.
pub fn build_glyph_bang() -> MeshData {
    let mut mb = MeshBuilder::new();
    glyph_bar(&mut mb, 0.0, 0.1, 0.12, 0.42);
    glyph_bar(&mut mb, 0.0, -0.26, 0.12, 0.12);
    mb.build()
}

pub fn build_bulb() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.075, 0, [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.09, 0.09, 0.02), [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_flame() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.2, 0.0, 0.6, 5, [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 5;
    let c = [1.0, 0.86, 0.3];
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
                mb.push_triangle(hub, l, tip, c);
                mb.push_triangle(hub, tip, r, c);
            } else {
                mb.push_triangle(hub, tip, l, c);
                mb.push_triangle(hub, r, tip, c);
            }
        }
    }
    mb.build()
}

pub const PRESENT_STYLES: usize = 3;

/// A wrapped present sitting on the floor.
pub fn build_present(style: usize) -> MeshData {
    let (size, paper, ribbon) = match style % PRESENT_STYLES {
        0 => (Vec3::new(0.5, 0.36, 0.42), [0.86, 0.16, 0.20], GOLD),
        1 => (Vec3::new(0.34, 0.5, 0.34), [0.18, 0.56, 0.84], FUR),
        _ => (Vec3::new(0.42, 0.26, 0.5), [0.20, 0.66, 0.36], [0.92, 0.22, 0.26]),
    };
    let mut mb = MeshBuilder::new();
    let c = Vec3::new(0.0, size.y * 0.5, 0.0);
    mb.add_box(c, size, paper);
    mb.add_box(c, Vec3::new(size.x + 0.02, size.y + 0.02, 0.08), ribbon);
    mb.add_box(c, Vec3::new(0.08, size.y + 0.02, size.z + 0.02), ribbon);
    mb.add_icosphere(Vec3::new(0.0, size.y + 0.05, 0.0), 0.07, 0, ribbon);
    mb.build()
}
