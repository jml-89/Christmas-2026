//! Low-poly meshes for the valley and everything in it. Machines face -Z (north) at rest.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::sim::Item;
use crate::world::{Ground, MAP, NodeKind, Tile, World, tile_hash};

/// Terrain is baked in square chunks this many tiles across.
pub const CHUNK: i32 = 16;
pub const CHUNKS_PER_SIDE: i32 = MAP / CHUNK;

type Rgb = [f32; 3];

const SNOW: Rgb = [0.93, 0.96, 1.0];
const SNOW_SHADE: Rgb = [0.70, 0.80, 0.97];
const PACKED: Rgb = [0.84, 0.88, 0.96];
const ICE: Rgb = [0.46, 0.68, 0.90];
const ROCK: Rgb = [0.36, 0.39, 0.48];
const PINE_DARK: Rgb = [0.10, 0.36, 0.24];
const PINE_LIGHT: Rgb = [0.17, 0.47, 0.30];
const BARK: Rgb = [0.36, 0.23, 0.14];
const WOOD: Rgb = [0.66, 0.45, 0.26];
const WOOD_DARK: Rgb = [0.46, 0.30, 0.17];
const RED: Rgb = [0.84, 0.13, 0.16];
const CANDY_WHITE: Rgb = [0.98, 0.97, 0.95];
const GOLD: Rgb = [1.0, 0.80, 0.28];
const IRON: Rgb = [0.25, 0.27, 0.33];
const STEEL: Rgb = [0.70, 0.74, 0.80];
const GREEN: Rgb = [0.16, 0.58, 0.32];
const SKIN: Rgb = [0.98, 0.80, 0.66];
const STAR_ROCK: Rgb = [0.24, 0.22, 0.40];
const STAR_GLOW: Rgb = [1.0, 0.86, 0.42];
const STAR_CYAN: Rgb = [0.50, 0.92, 1.0];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn shade(c: Rgb, k: f32) -> Rgb {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// A flat upward-facing quad between two XZ corners.
fn ground_quad(mb: &mut MeshBuilder, min: Vec2, max: Vec2, y: f32, color: Rgb) {
    mb.push_quad(
        Vec3::new(min.x, y, min.y),
        Vec3::new(min.x, y, max.y),
        Vec3::new(max.x, y, max.y),
        Vec3::new(max.x, y, min.y),
        color,
    );
}

// ---------------------------------------------------------------- terrain

pub fn chunk_index(tile: Tile) -> usize {
    ((tile.z / CHUNK) * CHUNKS_PER_SIDE + tile.x / CHUNK) as usize
}

/// One chunk of snow with its pines (and stumps) baked in.
pub fn build_chunk(world: &World, cx: i32, cz: i32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let centre = world.centre();
    for z in cz * CHUNK..(cz + 1) * CHUNK {
        for x in cx * CHUNK..(cx + 1) * CHUNK {
            let tile = Tile::new(x, z);
            let p00 = Vec3::new(x as f32, world.corner_height(x, z), z as f32);
            let p10 = Vec3::new(x as f32 + 1.0, world.corner_height(x + 1, z), z as f32);
            let p01 = Vec3::new(x as f32, world.corner_height(x, z + 1), z as f32 + 1.0);
            let p11 = Vec3::new(x as f32 + 1.0, world.corner_height(x + 1, z + 1), z as f32 + 1.0);
            let ground = world.ground(tile);
            let camp = tile.center().distance(centre) < 4.6;
            for (i, (a, b, c)) in [(p00, p11, p10), (p00, p01, p11)].into_iter().enumerate() {
                let n = (b - a).cross(c - a).normalize_or_zero();
                let jitter = 0.97 + 0.05 * tile_hash(world.seed, tile, 11 + i as u64);
                let color = match ground {
                    Ground::Ice => shade(mix(ICE, [0.62, 0.80, 0.96], tile_hash(world.seed, tile, 5)), jitter),
                    Ground::Rock if n.y > 0.86 => shade(mix(SNOW, SNOW_SHADE, 0.35), jitter),
                    Ground::Rock => shade(ROCK, 0.85 + 0.3 * tile_hash(world.seed, tile, 7 + i as u64)),
                    Ground::Snow if camp => shade(PACKED, jitter),
                    Ground::Snow => shade(mix(SNOW, SNOW_SHADE, (1.0 - n.y) * 9.0), jitter),
                };
                mb.push_triangle(a, b, c, color);
            }

            if let Some(node) = world.node_at(tile) {
                if node.kind == NodeKind::Pine {
                    let pos = tile.center();
                    let base = world.point(pos);
                    // A soft blue pool of shade grounds each tree.
                    add_shade_disc(&mut mb, world, pos, 0.62);
                    if node.amount > 0 {
                        let size = 0.85 + 0.45 * tile_hash(world.seed, tile, 3);
                        let turn = tile_hash(world.seed, tile, 4) * TAU;
                        add_pine(&mut mb, base, size, turn);
                    } else {
                        add_stump(&mut mb, base);
                    }
                }
            }
        }
    }
    mb.build()
}

fn add_shade_disc(mb: &mut MeshBuilder, world: &World, c: Vec2, r: f32) {
    let col: Rgb = [0.62, 0.72, 0.93];
    let segs = 6;
    let centre = world.point(c) + Vec3::Y * 0.03;
    for i in 0..segs {
        let a0 = i as f32 / segs as f32 * TAU;
        let a1 = (i + 1) as f32 / segs as f32 * TAU;
        let p0 = c + Vec2::new(a0.cos(), a0.sin()) * r;
        let p1 = c + Vec2::new(a1.cos(), a1.sin()) * r;
        mb.push_triangle(
            centre,
            world.point(p1) + Vec3::Y * 0.03,
            world.point(p0) + Vec3::Y * 0.03,
            col,
        );
    }
}

fn add_pine(mb: &mut MeshBuilder, base: Vec3, size: f32, turn: f32) {
    let rot = Mat4::from_translation(base) * Mat4::from_rotation_y(turn);
    mb.add_cylinder_transformed(rot, 0.10 * size, 0.07 * size, 0.62 * size, 5, BARK);
    let tiers = [
        (0.48, 0.62, 0.86, PINE_DARK),
        (0.95, 0.48, 0.74, PINE_LIGHT),
        (1.38, 0.33, 0.66, PINE_DARK),
    ];
    for (y, r, h, col) in tiers {
        let t = rot * Mat4::from_translation(Vec3::new(0.0, y * size, 0.0));
        mb.add_cylinder_transformed(t, r * size, 0.0, h * size, 6, col);
    }
    // Snow cap.
    let cap = rot * Mat4::from_translation(Vec3::new(0.0, 1.74 * size, 0.0));
    mb.add_cylinder_transformed(cap, 0.15 * size, 0.0, 0.32 * size, 6, SNOW);
}

fn add_stump(mb: &mut MeshBuilder, base: Vec3) {
    mb.add_cylinder(base, 0.13, 0.11, 0.16, 6, BARK);
    mb.add_cylinder(base + Vec3::Y * 0.16, 0.11, 0.0, 0.012, 6, [0.86, 0.72, 0.50]);
}

/// A fallen-star boulder, origin at its base, roughly one tile across.
pub fn build_ore() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut i = 0u32;
    mb.add_icosphere_colored(Vec3::new(0.0, 0.26, 0.0), 0.44, 1, |dir| {
        i += 1;
        let h = ((i.wrapping_mul(2_654_435_761)) >> 24) as f32 / 255.0;
        if dir.y > 0.1 && h > 0.80 {
            STAR_GLOW
        } else if dir.y > -0.2 && h < 0.07 {
            STAR_CYAN
        } else {
            shade(STAR_ROCK, 0.8 + h * 0.5)
        }
    });
    mb.add_icosphere(Vec3::new(0.30, 0.12, 0.18), 0.19, 0, shade(STAR_ROCK, 1.1));
    mb.add_icosphere(Vec3::new(-0.27, 0.10, -0.2), 0.15, 0, STAR_GLOW);
    mb.build()
}

/// What is left of a boulder once it is mined out.
pub fn build_rubble() -> MeshData {
    let mut mb = MeshBuilder::new();
    let grey: Rgb = [0.30, 0.31, 0.40];
    mb.add_icosphere(Vec3::new(0.0, 0.05, 0.0), 0.17, 0, grey);
    mb.add_icosphere(Vec3::new(0.22, 0.03, 0.12), 0.11, 0, shade(grey, 0.85));
    mb.add_icosphere(Vec3::new(-0.2, 0.03, -0.1), 0.09, 0, shade(grey, 1.15));
    mb.build()
}

/// Dashes on the snow marking the edge of a fire's warmth (world-space, hugs the terrain).
pub fn build_ring(world: &World, centre: Vec2, radius: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let dashes = ((radius * TAU) / 0.62).round().max(8.0) as i32;
    let white: Rgb = [1.0, 1.0, 1.0];
    for i in 0..dashes {
        let a0 = i as f32 / dashes as f32 * TAU;
        let a1 = (i as f32 + 0.55) / dashes as f32 * TAU;
        let lift = Vec3::Y * 0.07;
        let p = |a: f32, r: f32| world.point(centre + Vec2::new(a.cos(), a.sin()) * r) + lift;
        // Wound so the dash faces up.
        mb.push_quad(
            p(a0, radius - 0.07),
            p(a1, radius - 0.07),
            p(a1, radius + 0.07),
            p(a0, radius + 0.07),
            white,
        );
    }
    mb.build()
}

// --------------------------------------------------------------- the camp

/// The wreck: three tiles wide (X), two deep (Z), origin at the middle of its footprint.
pub fn build_sleigh() -> MeshData {
    let mut mb = MeshBuilder::new();
    let dark_red = shade(RED, 0.72);
    // Runners.
    for z in [-0.52, 0.52] {
        mb.add_box(Vec3::new(0.0, 0.07, z), Vec3::new(2.5, 0.07, 0.09), GOLD);
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(1.36, 0.22, z)) * Mat4::from_rotation_z(0.9),
            Vec3::new(0.48, 0.07, 0.09),
            GOLD,
        );
        for x in [-0.8, 0.0, 0.8] {
            mb.add_box(Vec3::new(x, 0.21, z), Vec3::new(0.07, 0.24, 0.07), GOLD);
        }
    }
    // Tub.
    mb.add_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(2.3, 0.18, 1.15), dark_red);
    mb.add_box(Vec3::new(0.0, 0.68, -0.56), Vec3::new(2.3, 0.40, 0.09), RED);
    mb.add_box(Vec3::new(0.0, 0.68, 0.56), Vec3::new(2.3, 0.40, 0.09), RED);
    mb.add_box(Vec3::new(-1.13, 0.86, 0.0), Vec3::new(0.09, 0.78, 1.15), RED);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(1.18, 0.74, 0.0)) * Mat4::from_rotation_z(-0.5),
        Vec3::new(0.09, 0.62, 1.15),
        RED,
    );
    // Gold trim and the bench seat.
    mb.add_box(Vec3::new(0.0, 0.89, -0.56), Vec3::new(2.34, 0.05, 0.11), GOLD);
    mb.add_box(Vec3::new(0.0, 0.89, 0.56), Vec3::new(2.34, 0.05, 0.11), GOLD);
    mb.add_box(Vec3::new(-1.13, 1.27, 0.0), Vec3::new(0.11, 0.05, 1.19), GOLD);
    mb.add_box(
        Vec3::new(-0.55, 0.72, 0.0),
        Vec3::new(0.6, 0.12, 1.0),
        [0.30, 0.16, 0.10],
    );
    // The sack, slumped in the back.
    mb.add_icosphere(Vec3::new(0.35, 0.92, 0.0), 0.52, 1, [0.62, 0.20, 0.16]);
    mb.add_icosphere(Vec3::new(0.38, 1.38, 0.02), 0.2, 0, [0.52, 0.16, 0.13]);
    mb.add_box(Vec3::new(0.38, 1.26, 0.02), Vec3::new(0.3, 0.06, 0.3), GOLD);
    // Scale the whole wreck up so it visibly fills its 3x2 footprint.
    let mut big = MeshBuilder::new();
    big.add_mesh(&mb.build(), Mat4::from_scale(Vec3::new(1.12, 1.12, 1.4)));
    big.build()
}

/// A few gifts thrown clear of the wreck, baked relative to the sleigh's centre.
pub fn build_spilled_gifts() -> MeshData {
    let mut mb = MeshBuilder::new();
    let gifts: [(Vec3, f32, Rgb, Rgb, f32); 5] = [
        (Vec3::new(-1.9, 0.14, 0.9), 0.28, GREEN, GOLD, 0.4),
        (Vec3::new(-2.3, 0.11, -0.2), 0.22, [0.25, 0.48, 0.90], CANDY_WHITE, 1.1),
        (Vec3::new(1.95, 0.13, -1.25), 0.26, RED, CANDY_WHITE, 0.7),
        (Vec3::new(2.2, 0.10, 0.35), 0.2, [0.80, 0.42, 0.86], GOLD, 0.2),
        (Vec3::new(-1.2, 0.12, -1.4), 0.24, GOLD, RED, 2.0),
    ];
    for (pos, s, col, ribbon, turn) in gifts {
        let t = Mat4::from_translation(pos) * Mat4::from_rotation_y(turn);
        mb.add_box_transformed(t, Vec3::splat(s), col);
        mb.add_box_transformed(t, Vec3::new(s * 1.04, s * 1.04, s * 0.22), ribbon);
        mb.add_box_transformed(t, Vec3::new(s * 0.22, s * 1.04, s * 1.04), ribbon);
    }
    mb.build()
}

pub fn build_campfire() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let p = Vec3::new(a.cos() * 0.4, 0.07, a.sin() * 0.4);
        mb.add_icosphere(
            p,
            0.12,
            0,
            shade([0.45, 0.47, 0.55], 0.85 + 0.3 * ((i * 7) % 5) as f32 / 5.0),
        );
    }
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU + 0.3;
        let t = Mat4::from_translation(Vec3::new(a.cos() * 0.26, 0.05, a.sin() * 0.26))
            * Mat4::from_rotation_y(-a)
            * Mat4::from_rotation_z(FRAC_PI_2 + 0.55);
        mb.add_cylinder_transformed(t, 0.065, 0.055, 0.5, 5, WOOD_DARK);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.01, 0.0), 0.3, 0.3, 0.03, 8, [0.14, 0.11, 0.10]);
    mb.build()
}

/// A flame about 0.6 tall, origin at its base. Draw emissive and flickering.
pub fn build_flame() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.2, 0.0, 0.6, 5, [1.0, 0.45, 0.10]);
    mb.add_cylinder(Vec3::new(0.05, 0.0, 0.03), 0.12, 0.0, 0.42, 5, [1.0, 0.82, 0.25]);
    mb.add_cylinder(Vec3::new(-0.09, 0.0, -0.05), 0.09, 0.0, 0.34, 4, [1.0, 0.62, 0.15]);
    mb.build()
}

/// A glowing bed of embers for a fire that has burnt down.
pub fn build_embers() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(0.0, 0.05, 0.0), 0.12, 0, [1.0, 0.32, 0.10]);
    mb.add_icosphere(Vec3::new(0.12, 0.04, 0.08), 0.07, 0, [0.9, 0.22, 0.08]);
    mb.add_icosphere(Vec3::new(-0.1, 0.04, -0.07), 0.06, 0, [1.0, 0.5, 0.12]);
    mb.build()
}

pub fn build_brazier() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU;
        let t = Mat4::from_translation(Vec3::new(a.cos() * 0.3, 0.0, a.sin() * 0.3))
            * Mat4::from_rotation_y(-a)
            * Mat4::from_rotation_z(0.3);
        mb.add_cylinder_transformed(t, 0.04, 0.04, 0.5, 4, IRON);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.42, 0.0), 0.16, 0.36, 0.2, 8, IRON);
    mb.add_cylinder(Vec3::new(0.0, 0.62, 0.0), 0.38, 0.38, 0.04, 8, shade(IRON, 1.4));
    mb.add_cylinder(Vec3::new(0.0, 0.62, 0.0), 0.3, 0.3, 0.05, 8, [0.13, 0.10, 0.09]);
    mb.build()
}

// --------------------------------------------------------------- machines

fn striped_post(mb: &mut MeshBuilder, base: Vec3, h: f32, r: f32) {
    let bands = 4;
    for i in 0..bands {
        let y = base.y + h * i as f32 / bands as f32;
        let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
        mb.add_cylinder(Vec3::new(base.x, y, base.z), r, r, h / bands as f32, 6, col);
    }
}

/// A candy-striped belt tile: runs toward -Z.
pub fn build_belt() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.78, 0.10, 1.0),
        [0.20, 0.22, 0.28],
    );
    // Rails.
    for x in [-0.41, 0.41] {
        for i in 0..4 {
            let z = -0.375 + i as f32 * 0.25;
            let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
            mb.add_box(Vec3::new(x, 0.09, z), Vec3::new(0.08, 0.18, 0.25), col);
        }
    }
    // Chevrons showing which way it runs.
    let chev = [0.62, 0.66, 0.74];
    for z in [0.24, -0.18] {
        let tip = Vec3::new(0.0, 0.105, z - 0.2);
        let l = Vec3::new(-0.24, 0.105, z + 0.02);
        let r = Vec3::new(0.24, 0.105, z + 0.02);
        let li = Vec3::new(-0.24, 0.105, z + 0.14);
        let ri = Vec3::new(0.24, 0.105, z + 0.14);
        let ti = Vec3::new(0.0, 0.105, z - 0.08);
        mb.push_quad(tip, l, li, ti, chev);
        mb.push_quad(tip, ti, ri, r, chev);
    }
    mb.build()
}

pub fn build_cutter() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.28, 0.08), Vec3::new(0.72, 0.56, 0.62), WOOD);
    mb.add_box(Vec3::new(0.0, 0.10, 0.08), Vec3::new(0.78, 0.2, 0.68), WOOD_DARK);
    // Pitched green roof.
    for (x, rot) in [(-0.2, 0.6), (0.2, -0.6)] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x, 0.7, 0.08)) * Mat4::from_rotation_z(rot),
            Vec3::new(0.56, 0.07, 0.78),
            GREEN,
        );
    }
    mb.add_box(Vec3::new(0.0, 0.86, 0.08), Vec3::new(0.1, 0.06, 0.8), SNOW);
    // Output chute at the front.
    mb.add_box(Vec3::new(0.0, 0.2, -0.36), Vec3::new(0.4, 0.1, 0.24), IRON);
    // Arm that carries the saw out to the side.
    mb.add_box(Vec3::new(0.46, 0.42, 0.08), Vec3::new(0.24, 0.08, 0.1), IRON);
    mb.build()
}

/// The woodcutter's blade: a disc in the YZ plane centred on the origin, spun about X.
pub fn build_saw() -> MeshData {
    let mut mb = MeshBuilder::new();
    let t = Mat4::from_rotation_z(FRAC_PI_2) * Mat4::from_translation(Vec3::new(0.0, -0.02, 0.0));
    mb.add_cylinder_transformed(t, 0.3, 0.3, 0.04, 10, STEEL);
    for i in 0..5 {
        let a = i as f32 / 5.0 * TAU;
        mb.add_box_transformed(
            Mat4::from_rotation_x(a) * Mat4::from_translation(Vec3::new(0.0, 0.31, 0.0)),
            Vec3::new(0.05, 0.1, 0.1),
            shade(STEEL, 0.75),
        );
    }
    mb.add_box(Vec3::ZERO, Vec3::new(0.07, 0.12, 0.12), RED);
    mb.build()
}

pub fn build_drill() -> MeshData {
    let mut mb = MeshBuilder::new();
    let blue: Rgb = [0.22, 0.42, 0.78];
    mb.add_box(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.8, 0.16, 0.8), IRON);
    for (x, z) in [(-0.3, -0.3), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)] {
        let lean = Mat4::from_translation(Vec3::new(x, 0.14, z))
            * Mat4::from_quat(Quat::from_rotation_arc(
                Vec3::Y,
                Vec3::new(-x * 0.55, 1.0, -z * 0.55).normalize(),
            ));
        mb.add_cylinder_transformed(lean, 0.045, 0.04, 0.82, 4, blue);
    }
    mb.add_box(Vec3::new(0.0, 0.92, 0.0), Vec3::new(0.42, 0.2, 0.42), blue);
    mb.add_box(Vec3::new(0.0, 1.04, 0.0), Vec3::new(0.46, 0.05, 0.46), GOLD);
    mb.add_box(Vec3::new(0.0, 0.2, -0.4), Vec3::new(0.36, 0.1, 0.2), shade(IRON, 1.3));
    mb.build()
}

/// The drill's bit: points down, origin at the top of the shaft.
pub fn build_drill_bit() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.36, 0.0), 0.07, 0.07, 0.36, 6, STEEL);
    let flip = Mat4::from_translation(Vec3::new(0.0, -0.36, 0.0)) * Mat4::from_rotation_x(std::f32::consts::PI);
    mb.add_cylinder_transformed(flip, 0.17, 0.0, 0.36, 6, GOLD);
    mb.add_box(Vec3::new(0.0, -0.4, 0.0), Vec3::new(0.36, 0.04, 0.05), shade(GOLD, 0.8));
    mb.build()
}

pub fn build_bench() -> MeshData {
    let mut mb = MeshBuilder::new();
    for (x, z) in [(-0.34, -0.26), (0.34, -0.26), (-0.34, 0.3), (0.34, 0.3)] {
        mb.add_box(Vec3::new(x, 0.2, z), Vec3::new(0.09, 0.4, 0.09), WOOD_DARK);
    }
    mb.add_box(Vec3::new(0.0, 0.44, 0.02), Vec3::new(0.86, 0.09, 0.74), WOOD);
    // Back board with tools, and a striped awning.
    mb.add_box(Vec3::new(0.0, 0.76, 0.36), Vec3::new(0.86, 0.62, 0.06), WOOD_DARK);
    striped_post(&mut mb, Vec3::new(-0.38, 0.48, 0.34), 0.72, 0.045);
    striped_post(&mut mb, Vec3::new(0.38, 0.48, 0.34), 0.72, 0.045);
    for i in 0..5 {
        let x = -0.36 + i as f32 * 0.18;
        let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x, 1.2, 0.12)) * Mat4::from_rotation_x(-0.42),
            Vec3::new(0.18, 0.05, 0.62),
            col,
        );
    }
    // An anvil and the output lip.
    mb.add_box(Vec3::new(-0.12, 0.54, -0.02), Vec3::new(0.3, 0.1, 0.2), IRON);
    mb.add_box(Vec3::new(0.0, 0.4, -0.42), Vec3::new(0.4, 0.06, 0.14), shade(IRON, 1.3));
    mb.build()
}

/// The bench's mallet: pivots about its origin (the end of the handle), head toward -Z.
pub fn build_hammer() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.0, -0.17), Vec3::new(0.04, 0.04, 0.34), WOOD);
    mb.add_box(Vec3::new(0.0, 0.0, -0.34), Vec3::new(0.2, 0.12, 0.12), STEEL);
    mb.build()
}

// ------------------------------------------------------------------ items

pub fn build_item(item: Item) -> MeshData {
    let mut mb = MeshBuilder::new();
    match item {
        Item::Wood => {
            let t = Mat4::from_translation(Vec3::new(-0.19, 0.07, 0.0)) * Mat4::from_rotation_z(-FRAC_PI_2);
            mb.add_cylinder_transformed(t, 0.075, 0.075, 0.38, 6, WOOD);
            mb.add_box(
                Vec3::new(0.0, 0.07, 0.0),
                Vec3::new(0.385, 0.09, 0.09),
                [0.86, 0.70, 0.46],
            );
        }
        Item::Ore => {
            mb.add_icosphere_colored(Vec3::new(0.0, 0.11, 0.0), 0.13, 0, |d| {
                if d.y > 0.2 {
                    STAR_GLOW
                } else if d.x > 0.3 {
                    STAR_CYAN
                } else {
                    STAR_ROCK
                }
            });
        }
        Item::Part => {
            // A sleigh runner: a pine rail shod in star-iron.
            mb.add_box(Vec3::new(0.0, 0.05, 0.0), Vec3::new(0.12, 0.06, 0.4), GOLD);
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(0.0, 0.11, -0.22)) * Mat4::from_rotation_x(0.8),
                Vec3::new(0.12, 0.06, 0.18),
                GOLD,
            );
            mb.add_box(Vec3::new(0.0, 0.12, 0.05), Vec3::new(0.07, 0.1, 0.07), RED);
        }
    }
    mb.build()
}

// -------------------------------------------------------------------- elf

/// Pip the elf mechanic, about 0.95 tall, facing -Z. Legs and the tool arm are separate.
pub fn build_elf_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Tunic.
    mb.add_cylinder(Vec3::new(0.0, 0.26, 0.0), 0.22, 0.14, 0.34, 7, GREEN);
    mb.add_cylinder(Vec3::new(0.0, 0.24, 0.0), 0.235, 0.235, 0.05, 7, [0.20, 0.13, 0.10]);
    mb.add_box(Vec3::new(0.0, 0.265, -0.225), Vec3::new(0.07, 0.07, 0.03), GOLD);
    // Scarf.
    mb.add_cylinder(Vec3::new(0.0, 0.58, 0.0), 0.16, 0.16, 0.06, 7, RED);
    mb.add_box(Vec3::new(0.1, 0.5, 0.13), Vec3::new(0.07, 0.2, 0.04), RED);
    // Head, ears, nose.
    mb.add_icosphere(Vec3::new(0.0, 0.73, 0.0), 0.155, 1, SKIN);
    mb.add_box(
        Vec3::new(0.0, 0.71, -0.16),
        Vec3::new(0.04, 0.04, 0.05),
        [0.95, 0.62, 0.52],
    );
    for x in [-1.0f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x * 0.165, 0.75, 0.0)) * Mat4::from_rotation_z(-x * 0.6),
            Vec3::new(0.035, 0.13, 0.06),
            SKIN,
        );
        mb.add_box(
            Vec3::new(x * 0.055, 0.755, -0.142),
            Vec3::new(0.028, 0.035, 0.02),
            [0.10, 0.10, 0.14],
        );
    }
    // Hat with a bobble that flops backward.
    mb.add_cylinder(Vec3::new(0.0, 0.83, 0.0), 0.16, 0.16, 0.05, 7, CANDY_WHITE);
    let hat = Mat4::from_translation(Vec3::new(0.0, 0.87, 0.0)) * Mat4::from_rotation_x(0.38);
    mb.add_cylinder_transformed(hat, 0.145, 0.0, 0.3, 7, RED);
    mb.add_icosphere(Vec3::new(0.0, 1.13, 0.11), 0.05, 0, CANDY_WHITE);
    // The off arm, and a little pack.
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.2, 0.44, 0.0)) * Mat4::from_rotation_z(-0.22),
        Vec3::new(0.07, 0.24, 0.08),
        GREEN,
    );
    mb.add_box(
        Vec3::new(0.0, 0.44, 0.17),
        Vec3::new(0.24, 0.26, 0.12),
        [0.56, 0.36, 0.20],
    );
    mb.build()
}

/// One leg, hanging from the hip at the origin.
pub fn build_elf_leg() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(
        Vec3::new(0.0, -0.12, 0.0),
        Vec3::new(0.085, 0.24, 0.09),
        [0.16, 0.30, 0.22],
    );
    mb.add_box(
        Vec3::new(0.0, -0.235, -0.035),
        Vec3::new(0.095, 0.06, 0.17),
        [0.20, 0.13, 0.10],
    );
    mb.build()
}

/// The working arm with a hatchet, hanging from the shoulder at the origin.
pub fn build_elf_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.11, 0.0), Vec3::new(0.07, 0.24, 0.08), GREEN);
    mb.add_icosphere(Vec3::new(0.0, -0.24, 0.0), 0.045, 0, SKIN);
    mb.add_box(Vec3::new(0.0, -0.24, -0.15), Vec3::new(0.035, 0.035, 0.34), WOOD);
    mb.add_box(Vec3::new(0.0, -0.21, -0.3), Vec3::new(0.03, 0.14, 0.09), STEEL);
    mb.build()
}

// ---------------------------------------------------------------- markers

/// A flat arrow lying on the ground pointing -Z, one tile long.
pub fn build_arrow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let w: Rgb = [1.0, 1.0, 1.0];
    let y = 0.0;
    mb.push_triangle(
        Vec3::new(0.0, y, -0.5),
        Vec3::new(-0.3, y, -0.1),
        Vec3::new(0.3, y, -0.1),
        w,
    );
    ground_quad(&mut mb, Vec2::new(-0.11, -0.1), Vec2::new(0.11, 0.4), y, w);
    mb.build()
}

/// The outline of a square `size` tiles across, centred on the origin.
pub fn build_square_outline(size: f32, thickness: f32) -> MeshData {
    build_rect_outline(size, size, thickness)
}

/// The outline of a `width` (X) by `depth` (Z) rectangle lying flat, centred on the origin.
pub fn build_rect_outline(width: f32, depth: f32, thickness: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let w: Rgb = [1.0, 1.0, 1.0];
    let (hx, hz) = (width * 0.5, depth * 0.5);
    let t = thickness;
    ground_quad(&mut mb, Vec2::new(-hx, -hz), Vec2::new(hx, -hz + t), 0.0, w);
    ground_quad(&mut mb, Vec2::new(-hx, hz - t), Vec2::new(hx, hz), 0.0, w);
    ground_quad(&mut mb, Vec2::new(-hx, -hz + t), Vec2::new(-hx + t, hz - t), 0.0, w);
    ground_quad(&mut mb, Vec2::new(hx - t, -hz + t), Vec2::new(hx, hz - t), 0.0, w);
    mb.build()
}

/// A downward-pointing bobbing marker.
pub fn build_marker() -> MeshData {
    let mut mb = MeshBuilder::new();
    let flip = Mat4::from_rotation_x(std::f32::consts::PI);
    mb.add_cylinder_transformed(flip, 0.14, 0.0, 0.26, 4, [1.0, 1.0, 1.0]);
    mb.build()
}

/// A little gem for machine status lights and snowflakes.
pub fn build_gem() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 0, [1.0, 1.0, 1.0]);
    mb.build()
}
