//! Low-poly meshes for the valley, toyboxes, wind-up toys, and springy trampolines.
//! Structures and figures face -Z (north) at rest.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec2, Vec3};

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
const RED: Rgb = [0.86, 0.14, 0.17];
const DEEP_RED: Rgb = [0.58, 0.09, 0.12];
const CANDY_WHITE: Rgb = [0.98, 0.97, 0.95];
const GOLD: Rgb = [1.0, 0.80, 0.28];
const BRASS: Rgb = [0.88, 0.66, 0.24];
const IRON: Rgb = [0.25, 0.27, 0.33];
const STEEL: Rgb = [0.74, 0.78, 0.85];
const BLACK: Rgb = [0.10, 0.10, 0.14];
const GREEN: Rgb = [0.16, 0.58, 0.32];
const BOUNCE_GREEN: Rgb = [0.18, 0.78, 0.44];
const BOUNCE_DARK: Rgb = [0.09, 0.34, 0.22];
const COBALT: Rgb = [0.20, 0.40, 0.78];
const COBALT_DARK: Rgb = [0.12, 0.23, 0.48];
const TEDDY: Rgb = [0.66, 0.42, 0.22];
const TEDDY_LIGHT: Rgb = [0.88, 0.73, 0.52];
const SKIN: Rgb = [0.98, 0.80, 0.66];
const CHEEK: Rgb = [0.96, 0.50, 0.48];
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

            if let Some(node) = world.node_at(tile)
                && node.kind == NodeKind::Pine
            {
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
    mb.add_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(2.3, 0.18, 1.15), dark_red);
    mb.add_box(Vec3::new(0.0, 0.68, -0.56), Vec3::new(2.3, 0.40, 0.09), RED);
    mb.add_box(Vec3::new(0.0, 0.68, 0.56), Vec3::new(2.3, 0.40, 0.09), RED);
    mb.add_box(Vec3::new(-1.13, 0.86, 0.0), Vec3::new(0.09, 0.78, 1.15), RED);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(1.18, 0.74, 0.0)) * Mat4::from_rotation_z(-0.5),
        Vec3::new(0.09, 0.62, 1.15),
        RED,
    );
    mb.add_box(Vec3::new(0.0, 0.89, -0.56), Vec3::new(2.34, 0.05, 0.11), GOLD);
    mb.add_box(Vec3::new(0.0, 0.89, 0.56), Vec3::new(2.34, 0.05, 0.11), GOLD);
    mb.add_box(Vec3::new(-1.13, 1.27, 0.0), Vec3::new(0.11, 0.05, 1.19), GOLD);
    mb.add_box(
        Vec3::new(-0.55, 0.72, 0.0),
        Vec3::new(0.6, 0.12, 1.0),
        [0.30, 0.16, 0.10],
    );
    mb.add_icosphere(Vec3::new(0.35, 0.92, 0.0), 0.52, 1, [0.62, 0.20, 0.16]);
    mb.add_icosphere(Vec3::new(0.38, 1.38, 0.02), 0.2, 0, [0.52, 0.16, 0.13]);
    mb.add_box(Vec3::new(0.38, 1.26, 0.02), Vec3::new(0.3, 0.06, 0.3), GOLD);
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

/// Festive Yule Brazier with brass trim and holly accents.
pub fn build_brazier() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU;
        let t = Mat4::from_translation(Vec3::new(a.cos() * 0.3, 0.0, a.sin() * 0.3))
            * Mat4::from_rotation_y(-a)
            * Mat4::from_rotation_z(0.3);
        mb.add_cylinder_transformed(t, 0.042, 0.04, 0.5, 5, IRON);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.42, 0.0), 0.17, 0.37, 0.2, 8, IRON);
    mb.add_cylinder(Vec3::new(0.0, 0.62, 0.0), 0.39, 0.39, 0.045, 8, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.62, 0.0), 0.31, 0.31, 0.05, 8, [0.13, 0.10, 0.09]);
    // Festive holly berries on the rim.
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU + 0.4;
        mb.add_icosphere(Vec3::new(a.cos() * 0.38, 0.64, a.sin() * 0.38), 0.045, 0, RED);
    }
    mb.build()
}

// ------------------------------------------------------ trampolines & toyboxes

fn striped_post(mb: &mut MeshBuilder, base: Vec3, h: f32, r: f32) {
    let bands = 4;
    for i in 0..bands {
        let y = base.y + h * i as f32 / bands as f32;
        let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
        mb.add_cylinder(Vec3::new(base.x, y, base.z), r, r, h / bands as f32, 6, col);
    }
}

/// Trampoline base: four coiled spring legs and a low candy-cane frame ring.
pub fn build_trampoline_base() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Low base ring resting on the snow.
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.44, 0.44, 0.04, 10, BOUNCE_DARK);
    // Coiled springs at four corners.
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU + std::f32::consts::FRAC_PI_4;
        let x = a.cos() * 0.33;
        let z = a.sin() * 0.33;
        mb.add_cylinder(Vec3::new(x, 0.03, z), 0.06, 0.06, 0.035, 6, GOLD);
        mb.add_cylinder(Vec3::new(x, 0.065, z), 0.045, 0.045, 0.04, 6, STEEL);
        mb.add_cylinder(Vec3::new(x, 0.105, z), 0.055, 0.055, 0.035, 6, GOLD);
    }
    // Centre spring coil.
    mb.add_cylinder(Vec3::new(0.0, 0.04, 0.0), 0.12, 0.10, 0.09, 8, STEEL);
    mb.build()
}

/// Trampoline bouncy mat + candy rim + omnidirectional golden starburst emblem.
/// Drawn separately from the base so it squashes and rebounds on every *BOING*.
pub fn build_trampoline_pad() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Candy-striped segmented rim around the drum.
    let segs = 8;
    for i in 0..segs {
        let a = i as f32 / segs as f32 * TAU;
        let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
        let m = Mat4::from_translation(Vec3::new(a.cos() * 0.38, 0.17, a.sin() * 0.38)) * Mat4::from_rotation_y(-a);
        mb.add_box_transformed(m, Vec3::new(0.09, 0.085, 0.31), col);
    }
    // Taut emerald-green bouncy surface (Gift Chute homage!).
    mb.add_cylinder(Vec3::new(0.0, 0.135, 0.0), 0.37, 0.37, 0.075, 10, BOUNCE_GREEN);
    mb.add_cylinder(
        Vec3::new(0.0, 0.21, 0.0),
        0.33,
        0.33,
        0.012,
        10,
        shade(BOUNCE_GREEN, 1.12),
    );
    // Omnidirectional golden starburst & bullseye ring painted on top.
    let y = 0.228;
    let ring_segs = 12;
    for i in 0..ring_segs {
        let a0 = i as f32 / ring_segs as f32 * TAU;
        let a1 = (i + 1) as f32 / ring_segs as f32 * TAU;
        let p = |a: f32, r: f32| Vec3::new(a.cos() * r, y, a.sin() * r);
        mb.push_quad(p(a0, 0.22), p(a1, 0.22), p(a1, 0.27), p(a0, 0.27), GOLD);
    }
    let points = 8;
    for i in 0..points {
        let a = i as f32 / points as f32 * TAU;
        let al = a - TAU / (points as f32 * 2.4);
        let ar = a + TAU / (points as f32 * 2.4);
        mb.push_triangle(
            Vec3::new(a.cos() * 0.19, y + 0.002, a.sin() * 0.19),
            Vec3::new(al.cos() * 0.08, y + 0.002, al.sin() * 0.08),
            Vec3::new(ar.cos() * 0.08, y + 0.002, ar.sin() * 0.08),
            GOLD,
        );
    }
    mb.add_cylinder(Vec3::new(0.0, 0.222, 0.0), 0.095, 0.095, 0.012, 8, GOLD);
    mb.build()
}

/// Classic brass butterfly wind-up key, origin at the shaft entry along +Z; spin about Z.
pub fn build_windup_key() -> MeshData {
    let mut mb = MeshBuilder::new();
    let shaft = Mat4::from_rotation_x(FRAC_PI_2);
    mb.add_cylinder_transformed(shaft, 0.028, 0.028, 0.18, 6, BRASS);
    // Two flat bow loops on either side of the key head.
    for x in [-0.11, 0.11] {
        let ring = Mat4::from_translation(Vec3::new(x, 0.0, 0.20)) * Mat4::from_rotation_x(FRAC_PI_2);
        mb.add_cylinder_transformed(ring, 0.095, 0.095, 0.032, 8, GOLD);
        let hole = Mat4::from_translation(Vec3::new(x, 0.0, 0.205)) * Mat4::from_rotation_x(FRAC_PI_2);
        mb.add_cylinder_transformed(hole, 0.042, 0.042, 0.036, 6, shade(BRASS, 0.65));
    }
    mb.add_box(Vec3::new(0.0, 0.0, 0.20), Vec3::new(0.16, 0.06, 0.038), GOLD);
    mb.build()
}

/// Painted wooden Nutcracker Toybox (chest base + front log chute), facing -Z.
pub fn build_nutcracker_box() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Base plinth.
    mb.add_box(Vec3::new(0.0, 0.06, 0.02), Vec3::new(0.84, 0.12, 0.78), WOOD_DARK);
    // Painted festive crimson walls around an open chest cavity.
    mb.add_box(Vec3::new(0.0, 0.29, 0.34), Vec3::new(0.78, 0.38, 0.08), RED);
    mb.add_box(Vec3::new(-0.35, 0.29, 0.02), Vec3::new(0.08, 0.38, 0.70), GREEN);
    mb.add_box(Vec3::new(0.35, 0.29, 0.02), Vec3::new(0.08, 0.38, 0.70), GREEN);
    // Front wall with little toy doorway opening & candy stripes.
    mb.add_box(Vec3::new(-0.23, 0.29, -0.30), Vec3::new(0.24, 0.38, 0.08), RED);
    mb.add_box(Vec3::new(0.23, 0.29, -0.30), Vec3::new(0.24, 0.38, 0.08), RED);
    mb.add_box(Vec3::new(0.0, 0.43, -0.30), Vec3::new(0.28, 0.10, 0.09), GOLD);
    // Cozy interior floor.
    mb.add_box(
        Vec3::new(0.0, 0.16, 0.02),
        Vec3::new(0.64, 0.08, 0.58),
        [0.18, 0.11, 0.09],
    );
    // Golden corner clasps & top rim.
    for (x, z) in [(-0.38, -0.32), (0.38, -0.32), (-0.38, 0.36), (0.38, 0.36)] {
        mb.add_box(Vec3::new(x, 0.29, z), Vec3::new(0.07, 0.40, 0.07), GOLD);
    }
    // Front output tray lip at -Z.
    mb.add_box(Vec3::new(0.0, 0.14, -0.43), Vec3::new(0.42, 0.07, 0.22), WOOD);
    mb.add_box(Vec3::new(0.0, 0.15, -0.53), Vec3::new(0.44, 0.08, 0.04), GOLD);
    mb.build()
}

/// Hinged lid for the Nutcracker Toybox. Origin is along the back hinge (pivots about X).
pub fn build_nutcracker_lid() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.04, -0.35), Vec3::new(0.84, 0.08, 0.76), RED);
    mb.add_box(Vec3::new(0.0, 0.09, -0.35), Vec3::new(0.76, 0.04, 0.68), GOLD);
    // Candy stripe across the top + little pine-crest emblem.
    mb.add_box(Vec3::new(0.0, 0.115, -0.35), Vec3::new(0.68, 0.025, 0.58), GREEN);
    mb.add_cylinder(Vec3::new(0.0, 0.125, -0.35), 0.12, 0.0, 0.20, 6, GOLD);
    mb.build()
}

/// Starry cobalt-and-brass Tin-Bot Toybox (chest base + front ore chute), facing -Z.
pub fn build_miner_box() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.06, 0.02), Vec3::new(0.84, 0.12, 0.78), IRON);
    mb.add_box(Vec3::new(0.0, 0.29, 0.34), Vec3::new(0.78, 0.38, 0.08), COBALT);
    mb.add_box(Vec3::new(-0.35, 0.29, 0.02), Vec3::new(0.08, 0.38, 0.70), COBALT);
    mb.add_box(Vec3::new(0.35, 0.29, 0.02), Vec3::new(0.08, 0.38, 0.70), COBALT);
    // Front tin doorway + rivets.
    mb.add_box(Vec3::new(-0.23, 0.29, -0.30), Vec3::new(0.24, 0.38, 0.08), COBALT_DARK);
    mb.add_box(Vec3::new(0.23, 0.29, -0.30), Vec3::new(0.24, 0.38, 0.08), COBALT_DARK);
    mb.add_box(Vec3::new(0.0, 0.43, -0.30), Vec3::new(0.28, 0.10, 0.09), GOLD);
    mb.add_box(
        Vec3::new(0.0, 0.16, 0.02),
        Vec3::new(0.64, 0.08, 0.58),
        [0.10, 0.13, 0.22],
    );
    // Silver riveted corners & glowing star emblems on the sides.
    for (x, z) in [(-0.38, -0.32), (0.38, -0.32), (-0.38, 0.36), (0.38, 0.36)] {
        mb.add_box(Vec3::new(x, 0.29, z), Vec3::new(0.07, 0.40, 0.07), STEEL);
    }
    for x in [-0.40, 0.40] {
        mb.add_icosphere(Vec3::new(x, 0.30, 0.02), 0.09, 0, STAR_GLOW);
    }
    // Output chute at -Z.
    mb.add_box(Vec3::new(0.0, 0.14, -0.43), Vec3::new(0.40, 0.07, 0.22), STEEL);
    mb.add_box(Vec3::new(0.0, 0.15, -0.53), Vec3::new(0.42, 0.08, 0.04), GOLD);
    mb.build()
}

/// Hinged lid for the Tin-Bot Toybox, pivoting along its back hinge about X.
pub fn build_miner_lid() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.04, -0.35), Vec3::new(0.84, 0.08, 0.76), COBALT);
    mb.add_box(Vec3::new(0.0, 0.09, -0.35), Vec3::new(0.76, 0.04, 0.68), GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.16, -0.35), 0.11, 0, STAR_GLOW);
    mb.build()
}

/// Teddy Toybox (Tinker Workshop): an opened festive toy chest with candy-striped canopy,
/// mini workbench, anvil, and golden front runner slide at -Z.
pub fn build_workshop() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Toybox chest base.
    mb.add_box(Vec3::new(0.0, 0.20, 0.02), Vec3::new(0.84, 0.38, 0.76), WOOD);
    mb.add_box(Vec3::new(0.0, 0.08, 0.02), Vec3::new(0.88, 0.14, 0.80), DEEP_RED);
    for (x, z) in [(-0.40, -0.34), (0.40, -0.34), (-0.40, 0.38), (0.40, 0.38)] {
        mb.add_box(Vec3::new(x, 0.20, z), Vec3::new(0.07, 0.40, 0.07), GOLD);
    }
    // Bench tabletop.
    mb.add_box(Vec3::new(0.0, 0.42, 0.02), Vec3::new(0.90, 0.08, 0.78), WOOD_DARK);
    // Low back rail & candy-striped canopy posts (open-backed so the Clockwork Teddy is always visible!).
    mb.add_box(Vec3::new(0.0, 0.52, 0.37), Vec3::new(0.84, 0.14, 0.06), RED);
    striped_post(&mut mb, Vec3::new(-0.39, 0.46, 0.35), 0.76, 0.045);
    striped_post(&mut mb, Vec3::new(0.39, 0.46, 0.35), 0.76, 0.045);
    for i in 0..5 {
        let x = -0.36 + i as f32 * 0.18;
        let col = if i % 2 == 0 { RED } else { CANDY_WHITE };
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(x, 1.24, 0.12)) * Mat4::from_rotation_x(-0.40),
            Vec3::new(0.18, 0.05, 0.64),
            col,
        );
    }
    // Mini anvil and golden output runner chute.
    mb.add_box(Vec3::new(-0.14, 0.51, -0.14), Vec3::new(0.28, 0.10, 0.18), IRON);
    mb.add_box(Vec3::new(0.0, 0.39, -0.44), Vec3::new(0.42, 0.06, 0.16), GOLD);
    mb.build()
}

/// Clockwork Teddy Bear sitting behind the Teddy Toybox anvil, facing -Z.
pub fn build_teddy() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Plump fuzzy torso & cream belly.
    mb.add_icosphere(Vec3::new(0.0, 0.20, 0.0), 0.17, 1, TEDDY);
    mb.add_icosphere(Vec3::new(0.0, 0.19, -0.11), 0.10, 1, TEDDY_LIGHT);
    // Festive red bow tie!
    mb.add_box(Vec3::new(-0.07, 0.33, -0.13), Vec3::new(0.08, 0.06, 0.04), RED);
    mb.add_box(Vec3::new(0.07, 0.33, -0.13), Vec3::new(0.08, 0.06, 0.04), RED);
    mb.add_icosphere(Vec3::new(0.0, 0.33, -0.14), 0.03, 0, GOLD);
    // Round bear head, ears, cream muzzle, button eyes & brass tinker goggles.
    mb.add_icosphere(Vec3::new(0.0, 0.46, 0.0), 0.15, 1, TEDDY);
    mb.add_icosphere(Vec3::new(0.0, 0.43, -0.13), 0.065, 1, TEDDY_LIGHT);
    mb.add_icosphere(Vec3::new(0.0, 0.45, -0.19), 0.028, 0, BLACK);
    for x in [-0.12, 0.12] {
        mb.add_icosphere(Vec3::new(x, 0.58, 0.0), 0.055, 0, TEDDY);
        mb.add_icosphere(Vec3::new(x, 0.58, -0.025), 0.032, 0, TEDDY_LIGHT);
        // Button eyes.
        mb.add_icosphere(Vec3::new(x * 0.46, 0.49, -0.135), 0.022, 0, BLACK);
        // Brass tinker goggles on forehead!
        mb.add_icosphere(Vec3::new(x * 0.48, 0.55, -0.12), 0.042, 0, GOLD);
        mb.add_icosphere(Vec3::new(x * 0.48, 0.55, -0.145), 0.026, 0, STAR_CYAN);
    }
    // Left paw steadying the work.
    mb.add_icosphere(Vec3::new(-0.17, 0.24, -0.10), 0.065, 0, TEDDY);
    mb.build()
}

/// The Teddy's golden toy mallet: pivots about its origin (end of handle), head toward -Z.
pub fn build_hammer() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.0, -0.15), Vec3::new(0.04, 0.04, 0.30), WOOD);
    mb.add_box(Vec3::new(0.0, 0.0, -0.30), Vec3::new(0.18, 0.11, 0.11), GOLD);
    mb.build()
}

// --------------------------------------------------------- live wind-up toys

/// Clockwork Nutcracker body (scarlet coat, gold braid, white beard, tall black shako), facing -Z.
/// Origin at feet level (`y = 0`), legs & axe arm attached separately.
pub fn build_nutcracker_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Royal scarlet coat & black belt with gold buckle.
    mb.add_box(Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.24, 0.26, 0.18), RED);
    mb.add_box(Vec3::new(0.0, 0.23, 0.0), Vec3::new(0.25, 0.05, 0.19), BLACK);
    mb.add_box(Vec3::new(0.0, 0.23, -0.095), Vec3::new(0.07, 0.06, 0.025), GOLD);
    for y in [0.31, 0.38, 0.44] {
        mb.add_box(Vec3::new(0.0, y, -0.092), Vec3::new(0.16, 0.02, 0.02), GOLD);
    }
    // Gold epaulets & off arm.
    for x in [-0.145, 0.145] {
        mb.add_box(Vec3::new(x, 0.46, 0.0), Vec3::new(0.09, 0.045, 0.11), GOLD);
    }
    mb.add_box(Vec3::new(-0.145, 0.34, 0.0), Vec3::new(0.065, 0.21, 0.075), RED);
    mb.add_box(Vec3::new(-0.145, 0.23, 0.0), Vec3::new(0.07, 0.045, 0.08), CANDY_WHITE);
    // Wooden head, sculpted white beard, mustache, rosy cheeks & eyes.
    mb.add_box(Vec3::new(0.0, 0.56, 0.0), Vec3::new(0.20, 0.18, 0.19), SKIN);
    mb.add_box(Vec3::new(0.0, 0.46, -0.06), Vec3::new(0.18, 0.10, 0.14), CANDY_WHITE);
    mb.add_box(Vec3::new(0.0, 0.53, -0.10), Vec3::new(0.17, 0.032, 0.03), BLACK);
    for x in [-0.05, 0.05] {
        mb.add_icosphere(Vec3::new(x, 0.59, -0.098), 0.022, 0, BLACK);
        mb.add_icosphere(Vec3::new(x * 1.45, 0.56, -0.092), 0.024, 0, CHEEK);
    }
    // Tall black shako with gold band & bright red plume!
    mb.add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.11, 0.12, 0.22, 8, BLACK);
    mb.add_cylinder(Vec3::new(0.0, 0.67, 0.0), 0.124, 0.124, 0.04, 8, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.87, 0.0), 0.045, 0.015, 0.11, 6, RED);
    mb.build()
}

/// One marching Nutcracker leg (white trouser + black boot with gold cuff), hip at origin.
pub fn build_nutcracker_leg() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.085, 0.14, 0.09), CANDY_WHITE);
    mb.add_box(Vec3::new(0.0, -0.17, -0.02), Vec3::new(0.095, 0.08, 0.14), BLACK);
    mb.add_box(Vec3::new(0.0, -0.135, -0.01), Vec3::new(0.10, 0.02, 0.10), GOLD);
    mb.build()
}

/// Nutcracker's working right arm holding a woodcutter's hatchet, shoulder at origin.
pub fn build_nutcracker_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.09, 0.0), Vec3::new(0.065, 0.20, 0.075), RED);
    mb.add_box(Vec3::new(0.0, -0.19, 0.0), Vec3::new(0.07, 0.045, 0.08), CANDY_WHITE);
    // Hatchet pointing -Z.
    mb.add_box(Vec3::new(0.0, -0.20, -0.13), Vec3::new(0.032, 0.032, 0.30), WOOD);
    mb.add_box(Vec3::new(0.0, -0.18, -0.27), Vec3::new(0.028, 0.14, 0.09), STEEL);
    mb.build()
}

/// Retro wind-up Tin-Bot body (cobalt & silver tin torso, glowing golden visor eyes, star antenna), facing -Z.
pub fn build_tinbot_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Chunky cobalt & silver tin torso with chest gauge.
    mb.add_box(Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.28, 0.26, 0.22), COBALT);
    mb.add_box(Vec3::new(0.0, 0.35, -0.112), Vec3::new(0.18, 0.14, 0.025), STEEL);
    mb.add_icosphere(Vec3::new(0.0, 0.35, -0.13), 0.045, 0, STAR_GLOW);
    mb.add_box(Vec3::new(0.0, 0.21, 0.0), Vec3::new(0.24, 0.05, 0.18), GOLD);
    // Left tin arm.
    mb.add_box(Vec3::new(-0.18, 0.34, 0.0), Vec3::new(0.075, 0.22, 0.08), STEEL);
    mb.add_box(Vec3::new(-0.18, 0.22, -0.03), Vec3::new(0.06, 0.05, 0.10), RED);
    // Boxy silver robot head with glowing golden visor + antenna.
    mb.add_box(Vec3::new(0.0, 0.56, 0.0), Vec3::new(0.22, 0.17, 0.20), STEEL);
    mb.add_box(Vec3::new(0.0, 0.57, -0.104), Vec3::new(0.17, 0.06, 0.025), STAR_GLOW);
    for x in [-0.12, 0.12] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(x, 0.56, 0.0)) * Mat4::from_rotation_z(FRAC_PI_2),
            0.035,
            0.035,
            0.03,
            6,
            GOLD,
        );
    }
    // Antenna with glowing cyan star tip.
    mb.add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.018, 0.014, 0.16, 5, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.83, 0.0), 0.05, 0, STAR_CYAN);
    mb.build()
}

/// One stomping Tin-Bot leg, hip at origin.
pub fn build_tinbot_leg() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.085, 0.13, 0.09), STEEL);
    mb.add_box(Vec3::new(0.0, -0.165, -0.02), Vec3::new(0.11, 0.07, 0.16), RED);
    mb.build()
}

/// Tin-Bot's working right arm holding a golden star-ore pickaxe, shoulder at origin.
pub fn build_tinbot_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.09, 0.0), Vec3::new(0.075, 0.20, 0.08), STEEL);
    mb.add_box(Vec3::new(0.0, -0.19, -0.14), Vec3::new(0.032, 0.032, 0.32), WOOD);
    // Double-pointed golden pickaxe head.
    mb.add_box(Vec3::new(0.0, -0.19, -0.29), Vec3::new(0.04, 0.24, 0.06), GOLD);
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
        Item::Bauble => {
            // A glossy faceted Christmas bauble: crimson glass orb with a gold meridian & crown cap.
            mb.add_icosphere_colored(Vec3::new(0.0, 0.16, 0.0), 0.145, 1, |d| {
                if d.y.abs() < 0.22 {
                    GOLD
                } else if d.y > 0.55 {
                    [1.0, 0.42, 0.36]
                } else {
                    RED
                }
            });
            mb.add_cylinder(Vec3::new(0.0, 0.285, 0.0), 0.055, 0.048, 0.055, 6, GOLD);
            mb.add_box(Vec3::new(0.0, 0.335, 0.0), Vec3::new(0.055, 0.045, 0.022), GOLD);
        }
    }
    mb.build()
}

// -------------------------------------------------- gatekeepers & helpers

/// Mischievous Gremlin Gatekeeper beside an offering bowl, facing -Z.
pub fn build_gremlin() -> MeshData {
    let mut mb = MeshBuilder::new();
    let fur: Rgb = [0.24, 0.52, 0.30];
    let belly: Rgb = [0.46, 0.68, 0.42];
    let eye: Rgb = [1.0, 0.90, 0.24];

    // Wooden offering bowl sitting in front of the Gremlin.
    mb.add_cylinder(Vec3::new(0.0, 0.0, -0.34), 0.22, 0.28, 0.18, 8, WOOD);
    mb.add_cylinder(Vec3::new(0.0, 0.14, -0.34), 0.24, 0.24, 0.05, 8, GOLD);

    // Hunched goblin body & plump tummy.
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.14), 0.24, 0.19, 0.44, 7, fur);
    mb.add_icosphere(Vec3::new(0.0, 0.26, 0.05), 0.18, 1, belly);
    // Little scarf.
    mb.add_cylinder(Vec3::new(0.0, 0.42, 0.12), 0.21, 0.20, 0.08, 7, RED);

    // Big mischievous head & huge pointy ears.
    mb.add_icosphere(Vec3::new(0.0, 0.64, 0.10), 0.22, 1, fur);
    for x in [-1.0f32, 1.0] {
        let ear = Mat4::from_translation(Vec3::new(x * 0.27, 0.66, 0.11)) * Mat4::from_rotation_z(-x * 1.15);
        mb.add_cylinder_transformed(ear, 0.08, 0.0, 0.28, 5, fur);
        // Oversized glowing yellow eyes.
        mb.add_icosphere(Vec3::new(x * 0.085, 0.67, -0.09), 0.052, 0, eye);
        mb.add_box(Vec3::new(x * 0.085, 0.67, -0.135), Vec3::new(0.024, 0.036, 0.02), BLACK);
        // Grinning paws.
        mb.add_box(Vec3::new(x * 0.22, 0.34, -0.04), Vec3::new(0.09, 0.10, 0.18), fur);
    }
    // Crooked festive knit cap with gold pom-pom.
    mb.add_cylinder(Vec3::new(0.0, 0.78, 0.10), 0.21, 0.21, 0.06, 7, CANDY_WHITE);
    let hat = Mat4::from_translation(Vec3::new(0.02, 0.82, 0.11))
        * Mat4::from_rotation_z(-0.32)
        * Mat4::from_rotation_x(0.28);
    mb.add_cylinder_transformed(hat, 0.18, 0.0, 0.36, 7, RED);
    mb.add_icosphere(Vec3::new(0.14, 1.14, 0.20), 0.065, 0, GOLD);

    // Little brass lantern post beside him (lights up when friendly!).
    striped_post(&mut mb, Vec3::new(0.36, 0.0, 0.18), 1.38, 0.042);
    mb.add_box(Vec3::new(0.36, 1.44, 0.18), Vec3::new(0.14, 0.16, 0.14), GOLD);
    mb.build()
}

/// Chunky snow-white Yeti Crossing guardian & friendly Belly-Bounce helper, facing -Z.
pub fn build_yeti() -> MeshData {
    let mut mb = MeshBuilder::new();
    let fur: Rgb = [0.90, 0.95, 1.0];
    let shade_fur: Rgb = [0.70, 0.82, 0.94];
    let face: Rgb = [0.56, 0.74, 0.90];
    let horn: Rgb = [0.92, 0.80, 0.56];

    // Broad snowy legs & big round belly (a natural trampoline!).
    for x in [-0.24f32, 0.24] {
        mb.add_cylinder(Vec3::new(x, 0.0, 0.04), 0.18, 0.15, 0.44, 7, shade_fur);
    }
    mb.add_icosphere(Vec3::new(0.0, 0.72, 0.02), 0.48, 1, fur);
    mb.add_icosphere(Vec3::new(0.0, 0.66, -0.22), 0.34, 1, [0.97, 0.99, 1.0]);
    // Festive red-and-gold sash around the belly.
    mb.add_cylinder(Vec3::new(0.0, 0.52, 0.02), 0.47, 0.48, 0.10, 10, RED);
    mb.add_box(Vec3::new(0.0, 0.57, -0.46), Vec3::new(0.16, 0.12, 0.06), GOLD);

    // Hulking furry arms.
    for x in [-1.0f32, 1.0] {
        let arm = Mat4::from_translation(Vec3::new(x * 0.50, 0.86, -0.02))
            * Mat4::from_rotation_z(-x * 0.35)
            * Mat4::from_rotation_x(-0.28);
        mb.add_box_transformed(arm, Vec3::new(0.22, 0.56, 0.24), fur);
        mb.add_icosphere(Vec3::new(x * 0.58, 0.54, -0.14), 0.14, 0, face);
    }

    // Friendly Yeti head, icy face, rosy nose, and curved horns.
    mb.add_icosphere(Vec3::new(0.0, 1.28, -0.02), 0.31, 1, fur);
    mb.add_icosphere(Vec3::new(0.0, 1.24, -0.22), 0.20, 1, face);
    mb.add_icosphere(Vec3::new(0.0, 1.22, -0.40), 0.065, 0, [0.95, 0.45, 0.48]);
    for x in [-1.0f32, 1.0] {
        mb.add_icosphere(Vec3::new(x * 0.095, 1.30, -0.37), 0.042, 0, [0.10, 0.14, 0.24]);
        let h = Mat4::from_translation(Vec3::new(x * 0.24, 1.48, 0.0)) * Mat4::from_rotation_z(-x * 0.55);
        mb.add_cylinder_transformed(h, 0.075, 0.01, 0.24, 6, horn);
    }

    // Candy-striped Christmas-light anchor pole right beside the Yeti!
    striped_post(&mut mb, Vec3::new(0.56, 0.0, -0.14), 1.65, 0.05);
    mb.add_icosphere(Vec3::new(0.56, 1.72, -0.14), 0.09, 0, GOLD);
    mb.build()
}

/// Faceted glacial crystal barricade sealing a locked pass until the gatekeeper is satisfied.
pub fn build_gate_barrier() -> MeshData {
    let mut mb = MeshBuilder::new();
    let ice_a: Rgb = [0.58, 0.84, 1.0];
    let ice_b: Rgb = [0.78, 0.93, 1.0];
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.36, 0.08, 1.35, 5, ice_a);
    let left = Mat4::from_translation(Vec3::new(-0.28, 0.0, 0.08)) * Mat4::from_rotation_z(0.28);
    mb.add_cylinder_transformed(left, 0.24, 0.04, 0.92, 5, ice_b);
    let right = Mat4::from_translation(Vec3::new(0.26, 0.0, -0.06)) * Mat4::from_rotation_z(-0.24);
    mb.add_cylinder_transformed(right, 0.22, 0.04, 0.84, 5, ice_b);
    mb.build()
}

/// Thin dark wire segment along +Y from 0..1, stretched between sagging Christmas-light bulbs.
pub fn build_wire_seg() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.018, 0.018, 1.0, 4, [0.12, 0.16, 0.22]);
    mb.build()
}

// -------------------------------------------------------------------- elf

/// Pip the elf mechanic, about 0.95 tall, facing -Z. Legs and the tool arm are separate.
pub fn build_elf_body() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.26, 0.0), 0.22, 0.14, 0.34, 7, GREEN);
    mb.add_cylinder(Vec3::new(0.0, 0.24, 0.0), 0.235, 0.235, 0.05, 7, [0.20, 0.13, 0.10]);
    mb.add_box(Vec3::new(0.0, 0.265, -0.225), Vec3::new(0.07, 0.07, 0.03), GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.58, 0.0), 0.16, 0.16, 0.06, 7, RED);
    mb.add_box(Vec3::new(0.1, 0.5, 0.13), Vec3::new(0.07, 0.2, 0.04), RED);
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
            BLACK,
        );
    }
    mb.add_cylinder(Vec3::new(0.0, 0.83, 0.0), 0.16, 0.16, 0.05, 7, CANDY_WHITE);
    let hat = Mat4::from_translation(Vec3::new(0.0, 0.87, 0.0)) * Mat4::from_rotation_x(0.38);
    mb.add_cylinder_transformed(hat, 0.145, 0.0, 0.3, 7, RED);
    mb.add_icosphere(Vec3::new(0.0, 1.13, 0.11), 0.05, 0, CANDY_WHITE);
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

/// A flat glowing circular landing ring on the ground for trampoline link previews.
pub fn build_landing_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let w: Rgb = [1.0, 1.0, 1.0];
    let segs = 14;
    for i in 0..segs {
        let a0 = i as f32 / segs as f32 * TAU;
        let a1 = (i + 1) as f32 / segs as f32 * TAU;
        let p = |a: f32, r: f32| Vec3::new(a.cos() * r, 0.0, a.sin() * r);
        mb.push_quad(p(a0, 0.30), p(a1, 0.30), p(a1, 0.43), p(a0, 0.43), w);
    }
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

/// A little gem for status lights, bounce arc beads, sparkle trails, and snowflakes.
pub fn build_gem() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 0, [1.0, 1.0, 1.0]);
    mb.build()
}
