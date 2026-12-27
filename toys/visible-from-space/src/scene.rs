//! Low-poly meshes for the street: two houses, a lawn, and everything that can be plugged in.
//!
//! The player's house stands at the origin facing +Z (towards the road and the camera); the
//! rival's house is the same building further down the street at `RIVAL_X`.

use std::f32::consts::{PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use engine::sim::Rng;
use glam::{Mat4, Vec3};

use crate::sim::GEN_COUNT;

pub const RIVAL_X: f32 = -16.0;
/// The street transformer, on its pole between the two houses.
pub const POLE: Vec3 = Vec3::new(-8.3, 0.0, 9.0);
pub const POLE_TOP: f32 = 6.2;
pub const ROAD_Z: f32 = 12.2;
/// The mega tree goes up behind the house, where there is room for it to grow.
pub const MEGA_TREE: Vec3 = Vec3::new(4.4, 0.0, -4.6);
pub const LASER_ORIGIN: Vec3 = Vec3::new(-1.9, 0.5, 7.2);
pub const SEARCHLIGHTS: [Vec3; 4] = [
    Vec3::new(-8.6, 0.7, 3.8),
    Vec3::new(8.7, 0.7, 3.8),
    Vec3::new(-5.4, 0.7, 7.5),
    Vec3::new(4.6, 0.7, 7.6),
];
pub const MIRROR: Vec3 = Vec3::new(9.0, 27.0, -30.0);
pub const DRONES_CENTRE: Vec3 = Vec3::new(-3.8, 12.6, -1.0);

/// Inflatable snowmen: where each stands, how tall, and how many you must own to see it.
/// The last one does not fit on the lawn.
pub const SNOWMEN: [(Vec3, f32, u32); 5] = [
    (Vec3::new(-6.4, 0.0, 5.4), 1.9, 1),
    (Vec3::new(3.5, 0.0, 6.5), 2.5, 5),
    (Vec3::new(-3.3, 0.0, 6.7), 3.2, 15),
    (Vec3::new(-8.2, 0.0, 6.9), 4.3, 30),
    (Vec3::new(-1.5, 0.0, -5.5), 9.5, 50),
];

/// Bulbs are split into this many meshes so that each can twinkle on its own.
pub const BULB_GROUPS: usize = 10;
const BULB_COLORS: [[f32; 3]; 5] = [
    [1.0, 0.22, 0.2],
    [0.25, 1.0, 0.4],
    [1.0, 0.8, 0.22],
    [0.35, 0.6, 1.0],
    [1.0, 0.95, 0.85],
];
/// Bulbs lit by each string of fairy lights.
const BULBS_PER_STRING: usize = 5;

const SNOW: [f32; 3] = [0.80, 0.87, 0.97];
const WARM: [f32; 3] = [1.0, 0.9, 0.62];

struct Palette {
    wall: [f32; 3],
    trim: [f32; 3],
    door: [f32; 3],
}

const PALETTES: [Palette; 6] = [
    Palette {
        wall: [0.78, 0.70, 0.56],
        trim: [0.93, 0.92, 0.88],
        door: [0.62, 0.16, 0.16],
    },
    Palette {
        wall: [0.50, 0.62, 0.74],
        trim: [0.92, 0.94, 0.96],
        door: [0.20, 0.26, 0.45],
    },
    Palette {
        wall: [0.56, 0.66, 0.54],
        trim: [0.90, 0.90, 0.82],
        door: [0.42, 0.26, 0.14],
    },
    Palette {
        wall: [0.66, 0.40, 0.34],
        trim: [0.92, 0.88, 0.80],
        door: [0.16, 0.34, 0.26],
    },
    Palette {
        wall: [0.86, 0.85, 0.82],
        trim: [0.36, 0.38, 0.44],
        door: [0.16, 0.20, 0.30],
    },
    Palette {
        wall: [0.46, 0.48, 0.56],
        trim: [0.88, 0.80, 0.56],
        door: [0.52, 0.14, 0.20],
    },
];

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn add_house(mb: &mut MeshBuilder, origin: Vec3, pal: &Palette) {
    let o = origin;
    mb.add_box(o + at(0.0, 2.0, 0.0), at(9.0, 4.0, 6.0), pal.wall);
    // Snow-laden gable roof, ridge along X.
    let (efl, efr) = (o + at(-4.9, 3.85, 3.5), o + at(4.9, 3.85, 3.5));
    let (ebl, ebr) = (o + at(-4.9, 3.85, -3.5), o + at(4.9, 3.85, -3.5));
    let (rl, rr) = (o + at(-4.9, 6.4, 0.0), o + at(4.9, 6.4, 0.0));
    mb.push_quad(efl, efr, rr, rl, SNOW);
    mb.push_quad(ebr, ebl, rl, rr, SNOW);
    mb.push_triangle(
        o + at(-4.5, 4.0, -3.0),
        o + at(-4.5, 4.0, 3.0),
        o + at(-4.5, 6.2, 0.0),
        pal.wall,
    );
    mb.push_triangle(
        o + at(4.5, 4.0, 3.0),
        o + at(4.5, 4.0, -3.0),
        o + at(4.5, 6.2, 0.0),
        pal.wall,
    );
    mb.add_box(o + at(0.0, 3.82, 3.42), at(9.8, 0.16, 0.16), pal.trim);
    // Chimney with a cap of snow.
    mb.add_box(o + at(2.9, 5.7, -0.9), at(0.9, 2.4, 0.9), [0.52, 0.30, 0.26]);
    mb.add_box(o + at(2.9, 6.96, -0.9), at(1.05, 0.14, 1.05), SNOW);
    // Door, step and window frames (the panes themselves are a separate glowing mesh).
    mb.add_box(o + at(0.0, 1.1, 3.03), at(1.1, 2.2, 0.08), pal.door);
    mb.add_box(o + at(0.0, 0.08, 3.4), at(1.7, 0.16, 0.8), [0.60, 0.62, 0.68]);
    for wx in [-2.7, 2.7] {
        mb.add_box(o + at(wx, 2.3, 3.02), at(1.8, 1.7, 0.06), pal.trim);
    }
}

fn add_pine(mb: &mut MeshBuilder, base: Vec3, height: f32) {
    mb.add_cylinder(base, 0.16, 0.12, height * 0.25, 5, [0.30, 0.20, 0.14]);
    for (k, green) in [[0.10, 0.30, 0.22], [0.12, 0.36, 0.25], [0.70, 0.80, 0.88]]
        .into_iter()
        .enumerate()
    {
        let y = height * (0.2 + 0.26 * k as f32);
        let r = height * (0.34 - 0.09 * k as f32);
        mb.add_cylinder(base + Vec3::Y * y, r, 0.0, height * 0.42, 7, green);
    }
}

/// Everything that never changes on a street: ground, road, houses, pole, trees.
pub fn build_world(street: u32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let s = street as usize;
    let mut rng = Rng::new(2026_0000 + street as u64);

    // Snowy ground, pavement and road.
    mb.add_box(at(0.0, -0.25, 0.0), at(170.0, 0.5, 80.0), [0.72, 0.79, 0.90]);
    mb.add_box(at(0.0, 0.03, 9.0), at(170.0, 0.06, 1.3), [0.55, 0.58, 0.66]);
    mb.add_box(at(0.0, 0.02, ROAD_Z), at(170.0, 0.04, 5.2), [0.17, 0.18, 0.23]);
    for i in -14..14 {
        mb.add_box(
            at(i as f32 * 5.0 + 1.0, 0.05, ROAD_Z),
            at(1.8, 0.02, 0.12),
            [0.62, 0.62, 0.56],
        );
    }
    // Front path of the player's house.
    mb.add_box(at(0.0, 0.025, 5.7), at(1.3, 0.05, 5.4), [0.50, 0.53, 0.62]);

    add_house(&mut mb, Vec3::ZERO, &PALETTES[s % PALETTES.len()]);
    add_house(&mut mb, at(RIVAL_X, 0.0, 0.0), &PALETTES[(s + 3) % PALETTES.len()]);
    // The rest of the street keeps its curtains shut.
    for x in [17.0, 33.0, -32.0, -48.0] {
        add_house(
            &mut mb,
            at(x, 0.0, 0.0),
            &PALETTES[(s + (x as usize) % 5 + 1) % PALETTES.len()],
        );
    }

    // Picket fence along the front of the lawn, with a gap for the path.
    for i in 0..37 {
        let x = -9.0 + i as f32 * 0.5;
        if x.abs() > 0.9 {
            mb.add_box(at(x, 0.4, 8.0), at(0.12, 0.8, 0.06), [0.90, 0.90, 0.92]);
        }
    }
    for (x0, x1) in [(-9.0, -0.9), (0.9, 9.0)] {
        mb.add_box(
            at((x0 + x1) * 0.5, 0.55, 7.98),
            at(x1 - x0, 0.07, 0.05),
            [0.84, 0.85, 0.90],
        );
    }
    // Two shrubs by the door.
    for x in [-1.5, 1.5] {
        mb.add_cylinder(at(x, 0.0, 3.9), 0.55, 0.0, 1.5, 7, [0.12, 0.34, 0.24]);
    }

    // Utility pole and the long-suffering street transformer.
    mb.add_cylinder(POLE, 0.14, 0.11, 7.2, 6, [0.34, 0.25, 0.18]);
    mb.add_box(POLE + at(0.0, 6.9, 0.0), at(2.4, 0.14, 0.14), [0.34, 0.25, 0.18]);
    mb.add_cylinder(POLE + at(0.34, 5.3, 0.0), 0.32, 0.32, 1.0, 8, [0.52, 0.55, 0.58]);
    for (sx, target) in [(1.1, at(-4.4, 4.1, 3.2)), (-1.1, at(RIVAL_X + 4.4, 4.1, 3.2))] {
        let from = POLE + at(sx, 6.95, 0.0);
        let dir = target - from;
        let rot = glam::Quat::from_rotation_arc(Vec3::Y, dir.normalize());
        let m = Mat4::from_rotation_translation(rot, from + dir * 0.5);
        mb.add_box_transformed(m, at(0.04, dir.length(), 0.04), [0.08, 0.08, 0.10]);
    }

    // A dark line of pines behind the houses, and across the road.
    for i in 0..44 {
        let x = -62.0 + i as f32 * 2.9 + rng.range_f32(-0.8, 0.8);
        add_pine(&mut mb, at(x, 0.0, rng.range_f32(-11.5, -7.5)), rng.range_f32(3.2, 6.4));
    }
    mb.build()
}

/// The lit window panes of the two inhabited houses.
pub fn build_windows() -> MeshData {
    let mut mb = MeshBuilder::new();
    for ox in [0.0, RIVAL_X] {
        for wx in [-2.7, 2.7] {
            mb.add_box(at(ox + wx, 2.3, 3.05), at(1.5, 1.4, 0.06), [1.0, 0.82, 0.48]);
            mb.add_box(at(ox + wx, 2.3, 3.07), at(0.08, 1.4, 0.06), [0.5, 0.36, 0.2]);
        }
    }
    mb.build()
}

/// Stars and a moon on a far backdrop.
pub fn build_sky() -> (MeshData, MeshData) {
    let mut stars = MeshBuilder::new();
    let mut rng = Rng::new(2026_1224);
    for _ in 0..300 {
        let p = at(rng.range_f32(-110.0, 110.0), rng.range_f32(6.0, 78.0), -72.0);
        let s = rng.range_f32(0.07, 0.2);
        let b = rng.range_f32(0.6, 1.0);
        stars.push_quad(
            p + at(-s, 0.0, 0.0),
            p + at(0.0, -s, 0.0),
            p + at(s, 0.0, 0.0),
            p + at(0.0, s, 0.0),
            [b, b, b * 1.05],
        );
    }
    let mut moon = MeshBuilder::new();
    moon.add_icosphere(at(-34.0, 40.0, -70.0), 3.2, 1, [0.96, 0.96, 0.86]);
    (stars.build(), moon.build())
}

fn line(out: &mut Vec<Vec3>, a: Vec3, b: Vec3, n: usize) {
    for i in 0..n {
        let t = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.5 };
        out.push(a.lerp(b, t));
    }
}

/// Every place a fairy-light bulb can go on a house and its lawn, in the order they fill up.
pub fn fairy_slots() -> Vec<Vec3> {
    let mut s = Vec::with_capacity(560);
    // Eaves first, like everybody.
    line(&mut s, at(-4.9, 3.72, 3.56), at(4.9, 3.72, 3.56), 30);
    // Door frame.
    line(&mut s, at(-0.68, 0.2, 3.1), at(-0.68, 2.36, 3.1), 5);
    line(&mut s, at(-0.3, 2.36, 3.1), at(0.3, 2.36, 3.1), 2);
    line(&mut s, at(0.68, 2.36, 3.1), at(0.68, 0.2, 3.1), 5);
    // Window frames.
    for wx in [-2.7, 2.7] {
        line(&mut s, at(wx - 0.95, 1.4, 3.1), at(wx + 0.65, 1.4, 3.1), 4);
        line(&mut s, at(wx + 0.95, 1.4, 3.1), at(wx + 0.95, 2.9, 3.1), 3);
        line(&mut s, at(wx + 0.95, 3.2, 3.1), at(wx - 0.65, 3.2, 3.1), 4);
        line(&mut s, at(wx - 0.95, 3.2, 3.1), at(wx - 0.95, 1.7, 3.1), 3);
    }
    // Ridge and rakes.
    line(&mut s, at(-4.9, 6.5, 0.0), at(4.9, 6.5, 0.0), 30);
    for x in [-4.95, 4.95] {
        line(&mut s, at(x, 4.1, 3.2), at(x, 6.2, 0.35), 9);
    }
    // Wall corners.
    for x in [-4.56, 4.56] {
        line(&mut s, at(x, 0.3, 3.06), at(x, 3.5, 3.06), 8);
    }
    // Fence.
    line(&mut s, at(-9.0, 0.9, 8.03), at(-1.0, 0.9, 8.03), 22);
    line(&mut s, at(1.0, 0.9, 8.03), at(9.0, 0.9, 8.03), 22);
    // Path edging.
    for x in [-0.8, 0.8] {
        line(&mut s, at(x, 0.14, 3.9), at(x, 0.14, 7.7), 9);
    }
    // Chimney.
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        s.push(at(2.9 + a.cos() * 0.62, 6.75, -0.9 + a.sin() * 0.62));
    }
    // The shrubs by the door.
    for x in [-1.5, 1.5] {
        for i in 0..12 {
            let t = i as f32 / 12.0;
            let a = t * TAU * 2.5;
            let r = 0.55 * (1.0 - t) + 0.05;
            s.push(at(x + a.cos() * r, 0.1 + t * 1.4, 3.9 + a.sin() * r));
        }
    }
    // Then the roof itself, row by row...
    for row in 1..5 {
        let t = row as f32 / 5.0;
        line(
            &mut s,
            at(-4.6, 3.95 + 2.55 * t, 3.5 - 3.5 * t),
            at(4.6, 3.95 + 2.55 * t, 3.5 - 3.5 * t),
            30,
        );
    }
    // ...the walls...
    for y in [0.55, 3.45] {
        line(&mut s, at(-4.2, y, 3.06), at(-1.1, y, 3.06), 12);
        line(&mut s, at(1.1, y, 3.06), at(4.2, y, 3.06), 12);
    }
    // ...and finally the lawn.
    for row in 0..5 {
        let z = 4.3 + row as f32 * 0.78;
        line(&mut s, at(-8.6, 0.12, z), at(-1.4, 0.12, z), 11);
        line(&mut s, at(1.4, 0.12, z), at(8.6, 0.12, z), 11);
    }
    s
}

fn add_bulb(mb: &mut MeshBuilder, p: Vec3, r: f32, color: [f32; 3]) {
    let (px, nx) = (p + Vec3::X * r, p - Vec3::X * r);
    let (py, ny) = (p + Vec3::Y * r, p - Vec3::Y * r);
    let (pz, nz) = (p + Vec3::Z * r, p - Vec3::Z * r);
    for (a, b, c) in [
        (py, pz, px),
        (py, px, nz),
        (py, nz, nx),
        (py, nx, pz),
        (ny, px, pz),
        (ny, nz, px),
        (ny, nx, nz),
        (ny, pz, nx),
    ] {
        mb.push_triangle(a, b, c, color);
    }
}

/// A wire-frame light-up reindeer about 1.5 tall, facing +X in its own space.
fn add_reindeer(mb: &mut MeshBuilder, m: Mat4, color: [f32; 3]) {
    let mut part = |center: Vec3, size: Vec3| {
        mb.add_box_transformed(m * Mat4::from_translation(center), size, color);
    };
    part(at(0.0, 0.85, 0.0), at(0.95, 0.34, 0.3));
    for (x, z) in [(-0.36, 0.1), (-0.36, -0.1), (0.36, 0.1), (0.36, -0.1)] {
        part(at(x, 0.35, z), at(0.08, 0.7, 0.08));
    }
    part(at(0.48, 1.12, 0.0), at(0.14, 0.42, 0.14));
    part(at(0.62, 1.36, 0.0), at(0.36, 0.2, 0.2));
    for z in [0.09, -0.09] {
        part(at(0.5, 1.6, z), at(0.05, 0.34, 0.05));
        part(at(0.42, 1.68, z * 2.2), at(0.05, 0.05, 0.16));
    }
    part(at(-0.5, 0.98, 0.0), at(0.1, 0.12, 0.1));
}

/// Meshes for the player's display at its current size.
pub struct Display {
    /// Twinkling bulbs, by group.
    pub bulbs: Vec<MeshData>,
    /// A soft halo round every bulb, drawn translucent.
    pub halo: MeshData,
    /// Things that glow steadily (reindeer, the rooftop Santa, the tree's star).
    pub glow: MeshData,
    /// Unlit hardware (speakers, poles, lamp housings).
    pub solid: MeshData,
    pub tree_height: f32,
}

/// Height of the mega tree for a given number owned (0 when there is none).
pub fn tree_height(owned: u32) -> f32 {
    if owned == 0 {
        0.0
    } else {
        8.5 + 0.1 * owned.min(60) as f32
    }
}

pub fn build_display(owned: &[u32; GEN_COUNT]) -> Display {
    let mut groups: Vec<MeshBuilder> = (0..BULB_GROUPS).map(|_| MeshBuilder::new()).collect();
    let mut halo = MeshBuilder::new();
    let mut glow = MeshBuilder::new();
    let mut solid = MeshBuilder::new();
    let mut bulb_count = 0;
    let mut add = |p: Vec3, r: f32| {
        let color = BULB_COLORS[bulb_count % 5];
        let group = bulb_count % 5 + 5 * ((bulb_count / 5 + bulb_count / 3) % 2);
        add_bulb(&mut groups[group], p, r, color);
        add_bulb(&mut halo, p, r * 2.8, color);
        bulb_count += 1;
    };

    // Fairy lights.
    let slots = fairy_slots();
    for p in slots.iter().take(owned[0] as usize * BULBS_PER_STRING) {
        add(*p, 0.1);
    }

    // Mega tree: a spiral of bulbs round a pole, growing with every purchase.
    let h = tree_height(owned[6]);
    if owned[6] > 0 {
        let n = 40 + 5 * owned[6].min(60) as usize;
        let base_r = (h * 0.3).min(2.9);
        for i in 0..n {
            let t = i as f32 / n as f32;
            let a = t * h * 2.4;
            let r = base_r * (1.0 - t) + 0.05;
            add(MEGA_TREE + at(a.cos() * r, 0.5 + t * (h - 0.6), a.sin() * r), 0.11);
        }
        solid.add_cylinder(MEGA_TREE, 0.1, 0.06, h, 5, [0.30, 0.32, 0.36]);
        glow.add_icosphere(MEGA_TREE + Vec3::Y * (h + 0.3), 0.42, 0, [1.0, 0.86, 0.3]);
    }

    // Reindeer on the lawn.
    let spots = [
        (-4.6, 4.6, 0.3),
        (4.4, 4.8, 2.8),
        (-7.4, 4.3, 0.9),
        (2.6, 5.0, 2.4),
        (-5.4, 6.3, -0.4),
        (7.9, 4.4, 3.4),
        (-2.6, 5.0, 0.6),
        (5.6, 7.2, 2.6),
    ];
    for &(x, z, yaw) in spots.iter().take(owned[1] as usize) {
        let m = Mat4::from_translation(at(x, 0.0, z)) * Mat4::from_rotation_y(yaw);
        add_reindeer(&mut glow, m, WARM);
    }

    // Santa, sleigh and team along the ridge.
    if owned[3] > 0 {
        let ridge = at(2.0, 6.45, 0.0);
        glow.add_box(ridge + at(0.0, 0.42, 0.0), at(1.5, 0.5, 0.75), [1.0, 0.2, 0.18]);
        glow.add_box(ridge + at(-0.1, 0.12, 0.3), at(1.9, 0.07, 0.07), [1.0, 0.8, 0.25]);
        glow.add_box(ridge + at(-0.1, 0.12, -0.3), at(1.9, 0.07, 0.07), [1.0, 0.8, 0.25]);
        glow.add_box(ridge + at(0.1, 0.95, 0.0), at(0.5, 0.6, 0.5), [0.95, 0.16, 0.16]);
        glow.add_icosphere(ridge + at(0.1, 1.42, 0.0), 0.22, 0, [1.0, 0.82, 0.7]);
        glow.add_cylinder(ridge + at(0.1, 1.55, 0.0), 0.22, 0.0, 0.4, 6, [0.95, 0.16, 0.16]);
        let team = (1 + owned[3] / 3).min(4);
        for k in 0..team {
            let m = Mat4::from_translation(at(0.3 - 1.25 * k as f32, 6.45, 0.0))
                * Mat4::from_rotation_y(PI)
                * Mat4::from_scale(Vec3::splat(0.82));
            add_reindeer(&mut glow, m, WARM);
        }
    }

    // Speaker stacks.
    let stacks = [(-8.5, 7.3), (8.5, 7.3), (-5.0, 7.5), (2.2, 7.5)];
    let n_stacks = match owned[4] {
        0 => 0,
        1..=9 => 2,
        10..=24 => 3,
        _ => 4,
    };
    for &(x, z) in stacks.iter().take(n_stacks) {
        solid.add_box(at(x, 0.85, z), at(0.85, 1.7, 0.7), [0.09, 0.09, 0.11]);
        for y in [0.5, 1.25] {
            solid.add_box(at(x, y, z + 0.36), at(0.5, 0.5, 0.04), [0.26, 0.27, 0.32]);
        }
    }

    // Laser projector and searchlight housings (the beams are drawn live).
    if owned[5] > 0 {
        solid.add_box(LASER_ORIGIN - Vec3::Y * 0.25, at(0.7, 0.5, 0.5), [0.14, 0.15, 0.19]);
    }
    for base in SEARCHLIGHTS.iter().take(owned[7] as usize) {
        solid.add_cylinder(*base - Vec3::Y * 0.7, 0.42, 0.34, 0.7, 8, [0.22, 0.26, 0.24]);
    }

    Display {
        bulbs: groups.into_iter().map(MeshBuilder::build).collect(),
        halo: halo.build(),
        glow: glow.build(),
        solid: solid.build(),
        tree_height: h,
    }
}

/// The rival's display: tasteful, monochrome, and a little bigger on every street.
pub fn build_rival_lights(street: u32) -> (MeshData, MeshData) {
    let mut bulbs = MeshBuilder::new();
    let mut halo = MeshBuilder::new();
    let count = [70, 150, 250, 380, 560][(street as usize).min(4)];
    for (i, p) in fairy_slots().into_iter().take(count).enumerate() {
        let color = if i % 3 == 0 { [0.7, 0.86, 1.0] } else { [1.0, 0.97, 0.9] };
        let p = p + at(RIVAL_X, 0.0, 0.0);
        add_bulb(&mut bulbs, p, 0.1, color);
        add_bulb(&mut halo, p, 0.28, color);
    }
    (bulbs.build(), halo.build())
}

/// An inflatable snowman one unit tall, standing on the origin.
pub fn build_snowman() -> MeshData {
    let mut mb = MeshBuilder::new();
    let white = [0.97, 0.98, 1.0];
    mb.add_icosphere(at(0.0, 0.26, 0.0), 0.27, 1, white);
    mb.add_icosphere(at(0.0, 0.60, 0.0), 0.2, 1, white);
    mb.add_icosphere(at(0.0, 0.84, 0.0), 0.14, 1, white);
    mb.add_cylinder(at(0.0, 0.94, 0.0), 0.16, 0.16, 0.02, 8, [0.1, 0.1, 0.12]);
    mb.add_cylinder(at(0.0, 0.95, 0.0), 0.1, 0.1, 0.12, 8, [0.1, 0.1, 0.12]);
    mb.add_box(at(0.0, 0.73, 0.0), at(0.3, 0.05, 0.3), [0.9, 0.15, 0.15]);
    let nose = Mat4::from_translation(at(0.0, 0.84, 0.13)) * Mat4::from_rotation_x(PI * 0.5);
    mb.add_cylinder_transformed(nose, 0.03, 0.0, 0.14, 5, [1.0, 0.5, 0.1]);
    for x in [-0.05, 0.05] {
        mb.add_box(at(x, 0.88, 0.125), at(0.025, 0.025, 0.02), [0.05, 0.05, 0.06]);
    }
    for y in [0.5, 0.6, 0.7] {
        mb.add_box(at(0.0, y, 0.2), at(0.03, 0.03, 0.02), [0.05, 0.05, 0.06]);
    }
    mb.build()
}

/// A unit beam along +Y: `spread` is how many times wider it is at the far end.
pub fn build_beam(spread: f32, color: [f32; 3]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 8;
    for i in 0..segs {
        let a0 = i as f32 / segs as f32 * TAU;
        let a1 = (i + 1) as f32 / segs as f32 * TAU;
        let (b0, b1) = (at(a0.cos(), 0.0, a0.sin()), at(a1.cos(), 0.0, a1.sin()));
        let (t0, t1) = (b0 * spread + Vec3::Y, b1 * spread + Vec3::Y);
        mb.push_quad(b1, b0, t0, t1, color);
    }
    mb.build()
}

/// The drone swarm's formation: a Christmas tree with a star, drawn in lights.
pub fn build_drones(owned: u32) -> MeshData {
    let mut mb = MeshBuilder::new();
    if owned == 0 {
        return mb.build();
    }
    let mut outline = Vec::new();
    // Tree silhouette: three tiers and a trunk, in the XY plane, about 7 tall.
    let pts = [
        (0.0, 3.4),
        (-1.2, 1.8),
        (-0.6, 1.8),
        (-2.0, 0.0),
        (-1.2, 0.0),
        (-2.8, -2.0),
        (-0.5, -2.0),
        (-0.5, -3.0),
        (0.5, -3.0),
        (0.5, -2.0),
        (2.8, -2.0),
        (1.2, 0.0),
        (2.0, 0.0),
        (0.6, 1.8),
        (1.2, 1.8),
        (0.0, 3.4),
    ];
    for w in pts.windows(2) {
        let a = at(w[0].0, w[0].1, 0.0);
        let b = at(w[1].0, w[1].1, 0.0);
        let n = ((b - a).length() / 0.42).ceil() as usize;
        for i in 0..n {
            outline.push(a.lerp(b, i as f32 / n as f32));
        }
    }
    let shown = (12 + owned as usize * 4).min(outline.len());
    let step = outline.len() as f32 / shown as f32;
    for i in 0..shown {
        let p = outline[(i as f32 * step) as usize];
        add_bulb(&mut mb, p, 0.13, [0.3, 1.0, 0.5]);
    }
    // The star on top.
    for i in 0..5 {
        let a = i as f32 / 5.0 * TAU + PI * 0.5;
        add_bulb(
            &mut mb,
            at(a.cos() * 0.55, 4.0 + a.sin() * 0.55, 0.0),
            0.14,
            [1.0, 0.85, 0.3],
        );
    }
    mb.build()
}

pub fn build_mirror() -> MeshData {
    let mut mb = MeshBuilder::new();
    let m = Mat4::from_rotation_x(PI * 0.5);
    mb.add_cylinder_transformed(m, 1.6, 1.6, 0.1, 10, [1.0, 0.98, 0.88]);
    mb.add_box(Vec3::ZERO, at(5.4, 0.12, 0.12), [0.7, 0.78, 0.9]);
    mb.add_box(Vec3::ZERO, at(0.12, 5.4, 0.12), [0.7, 0.78, 0.9]);
    mb.build()
}

/// Onlookers gathering on the pavement.
pub fn build_crowd(people: usize) -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(2026_4242);
    let coats = [
        [0.72, 0.20, 0.20],
        [0.20, 0.36, 0.62],
        [0.82, 0.62, 0.20],
        [0.30, 0.52, 0.36],
        [0.50, 0.30, 0.56],
        [0.80, 0.80, 0.84],
    ];
    for i in 0..people {
        let x = rng.range_f32(-11.5, 11.5);
        let z = rng.range_f32(8.7, 9.5);
        let tall = rng.range_f32(0.75, 1.1);
        let coat = coats[i % coats.len()];
        mb.add_box(at(x, 0.5 * tall, z), at(0.36, tall, 0.26), coat);
        mb.add_icosphere(at(x, tall + 0.19, z), 0.2, 0, [0.92, 0.76, 0.64]);
        mb.add_cylinder(at(x, tall + 0.33, z), 0.15, 0.0, 0.26, 6, coats[(i + 2) % coats.len()]);
    }
    mb.build()
}

/// A car (or the news van) about 2.6 long, facing -X, wheels on the ground.
pub fn build_car(van: bool, paint: [f32; 3]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let glass = [0.55, 0.75, 0.95];
    if van {
        mb.add_box(at(0.0, 0.95, 0.0), at(2.9, 1.4, 1.25), paint);
        mb.add_box(at(-1.2, 1.2, 0.0), at(0.52, 0.5, 1.1), glass);
        mb.add_box(at(0.2, 0.9, 0.0), at(2.0, 0.22, 1.27), [0.85, 0.14, 0.14]);
        mb.add_cylinder(at(0.6, 1.65, 0.0), 0.06, 0.06, 0.5, 5, [0.5, 0.5, 0.55]);
        mb.add_cylinder(at(0.6, 2.1, 0.0), 0.1, 0.55, 0.25, 8, [0.86, 0.88, 0.92]);
    } else {
        mb.add_box(at(0.0, 0.55, 0.0), at(2.6, 0.6, 1.15), paint);
        mb.add_box(at(0.15, 1.05, 0.0), at(1.4, 0.5, 1.05), glass);
        mb.add_box(at(0.15, 1.32, 0.0), at(1.3, 0.06, 1.0), paint);
    }
    let len = if van { 1.45 } else { 1.3 };
    for x in [-0.85, 0.85] {
        for z in [-0.55, 0.55] {
            mb.add_icosphere(at(x, 0.26, z), 0.26, 0, [0.07, 0.07, 0.08]);
        }
    }
    for z in [-0.38, 0.38] {
        mb.add_box(at(-len - 0.01, 0.6, z), at(0.06, 0.16, 0.24), [1.0, 0.95, 0.6]);
        mb.add_box(at(len + 0.01, 0.6, z), at(0.06, 0.14, 0.22), [1.0, 0.15, 0.12]);
    }
    mb.build()
}

/// The news helicopter, nose towards -X.
pub fn build_heli() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.75, 1, [0.86, 0.2, 0.2]);
    mb.add_box(at(1.3, 0.1, 0.0), at(1.9, 0.22, 0.22), [0.86, 0.2, 0.2]);
    mb.add_box(at(2.2, 0.45, 0.0), at(0.2, 0.7, 0.08), [0.9, 0.9, 0.94]);
    mb.add_box(at(0.0, 0.85, 0.0), at(3.6, 0.05, 0.2), [0.2, 0.2, 0.24]);
    mb.add_box(at(0.0, 0.85, 0.0), at(0.2, 0.05, 3.6), [0.2, 0.2, 0.24]);
    mb.add_box(at(-0.1, -0.8, 0.4), at(1.4, 0.06, 0.06), [0.2, 0.2, 0.24]);
    mb.add_box(at(-0.1, -0.8, -0.4), at(1.4, 0.06, 0.06), [0.2, 0.2, 0.24]);
    mb.build()
}

/// A slab of falling snow `SNOW_HEIGHT` tall; drawn twice, scrolling, it never runs out.
pub const SNOW_HEIGHT: f32 = 26.0;

pub fn build_snow(seed: u64) -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(seed);
    for _ in 0..170 {
        let p = at(
            rng.range_f32(-26.0, 22.0),
            rng.range_f32(0.0, SNOW_HEIGHT),
            rng.range_f32(-6.0, 17.0),
        );
        add_bulb(&mut mb, p, rng.range_f32(0.035, 0.07), [0.95, 0.97, 1.0]);
    }
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_bulb(&mut mb, Vec3::ZERO, 1.0, [1.0, 1.0, 1.0]);
    mb.build()
}
