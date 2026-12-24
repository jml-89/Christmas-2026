use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::world::{GIFT_STYLES, World};

pub const MOUNTAIN_PERIOD: f32 = 110.0;
pub const AURORA_PERIOD: f32 = 140.0;
/// Length of one terrain mesh chunk along the course.
pub const CHUNK_LEN: f32 = 40.0;
/// Z of the cut snow face nearest the camera.
pub const FRONT_Z: f32 = 1.6;

const SNOW_WHITE: [f32; 3] = [0.94, 0.97, 1.0];
const SNOW_BLUE: [f32; 3] = [0.72, 0.82, 0.97];
const ROCK_DARK: [f32; 3] = [0.18, 0.24, 0.38];
const ROCK_MID: [f32; 3] = [0.28, 0.36, 0.52];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const PINE_DARK: [f32; 3] = [0.09, 0.35, 0.22];
const PINE_MID: [f32; 3] = [0.14, 0.48, 0.30];
const GOLD: [f32; 3] = [1.0, 0.82, 0.24];
const RED: [f32; 3] = [0.88, 0.14, 0.18];
const FUR_WHITE: [f32; 3] = [0.92, 0.96, 1.0];
const FUR_ICE: [f32; 3] = [0.68, 0.84, 0.98];
const FUR_SHADE: [f32; 3] = [0.50, 0.68, 0.90];
const YETI_SKIN: [f32; 3] = [0.24, 0.34, 0.56];
const BURLAP: [f32; 3] = [0.58, 0.41, 0.23];
const BURLAP_DARK: [f32; 3] = [0.43, 0.30, 0.16];

const GIFT_PALETTE: [([f32; 3], [f32; 3]); GIFT_STYLES as usize] = [
    ([0.94, 0.16, 0.22], [1.0, 0.86, 0.26]), // crimson + gold
    ([0.14, 0.72, 0.42], [1.0, 0.98, 0.96]), // emerald + white
    ([0.22, 0.56, 0.98], [1.0, 0.86, 0.26]), // royal blue + gold
    ([1.0, 0.80, 0.18], [0.90, 0.16, 0.22]), // gold + crimson
    ([0.72, 0.30, 0.92], [0.70, 0.98, 1.0]), // violet + ice
    ([0.98, 0.98, 1.0], [0.92, 0.16, 0.24]), // frost white + red
];

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32) / (u32::MAX as f32)
    }
}

/// The yeti, centred on its collision circle, facing +X with one arm raised along +Y.
pub fn build_yeti() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xBEEF_1234);
    let mut fur = |_dir: Vec3| -> [f32; 3] {
        match (rng.next() * 3.0) as u32 {
            0 => FUR_WHITE,
            1 => FUR_ICE,
            _ => FUR_SHADE,
        }
    };
    // Shaggy pear-shaped body + head
    mb.add_icosphere_colored(Vec3::new(0.0, -0.08, 0.0), 0.50, 1, &mut fur);
    mb.add_icosphere_colored(Vec3::new(0.06, 0.42, 0.0), 0.34, 1, &mut fur);
    // Face: dark muzzle plate, glowing eyes, toothy underbite
    mb.add_box(Vec3::new(0.30, 0.40, 0.10), Vec3::new(0.16, 0.26, 0.38), YETI_SKIN);
    for z in [0.02_f32, 0.24] {
        mb.add_box(Vec3::new(0.385, 0.47, z), Vec3::new(0.04, 0.07, 0.08), [1.0, 0.92, 0.4]);
        mb.add_box(Vec3::new(0.39, 0.30, z), Vec3::new(0.04, 0.08, 0.05), SNOW_WHITE);
    }
    // Stubby horns
    for z in [-0.2_f32, 0.2] {
        let m = Mat4::from_translation(Vec3::new(0.02, 0.66, z))
            * Mat4::from_rotation_x(z.signum() * 0.5);
        mb.add_cylinder_transformed(m, 0.07, 0.0, 0.22, 5, [0.84, 0.78, 0.64]);
    }
    // A Santa hat that is clearly too small
    let hat = Mat4::from_translation(Vec3::new(0.02, 0.70, 0.0)) * Mat4::from_rotation_z(0.5);
    mb.add_cylinder_transformed(hat, 0.16, 0.16, 0.07, 7, SNOW_WHITE);
    mb.add_cylinder_transformed(
        hat * Mat4::from_translation(Vec3::Y * 0.07),
        0.14,
        0.0,
        0.34,
        7,
        RED,
    );
    mb.add_icosphere(
        hat.transform_point3(Vec3::new(0.0, 0.43, 0.0)),
        0.07,
        0,
        SNOW_WHITE,
    );
    // Raised rope arm and a trailing arm clutching the sack strap
    mb.add_box(Vec3::new(0.0, 0.62, 0.36), Vec3::new(0.18, 0.62, 0.18), FUR_ICE);
    mb.add_icosphere(Vec3::new(0.0, 0.95, 0.36), 0.13, 0, YETI_SKIN);
    let back = Mat4::from_translation(Vec3::new(-0.26, 0.02, -0.34)) * Mat4::from_rotation_z(0.9);
    mb.add_box_transformed(back, Vec3::new(0.18, 0.5, 0.18), FUR_SHADE);
    // Dangling legs with big yeti feet (extra funny when sticking straight up out of snow!)
    for (x, z) in [(0.14_f32, 0.2_f32), (-0.1, -0.2)] {
        mb.add_box(Vec3::new(x, -0.56, z), Vec3::new(0.22, 0.34, 0.22), FUR_ICE);
        mb.add_box(
            Vec3::new(x + 0.09, -0.74, z),
            Vec3::new(0.38, 0.14, 0.26),
            YETI_SKIN,
        );
    }
    mb.build()
}

/// Unit-radius loot sack with its tied neck pointing along +Y.
pub fn build_sack() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x5AC0_0001);
    mb.add_icosphere_colored(Vec3::ZERO, 1.0, 1, |_| {
        if rng.next() > 0.7 {
            BURLAP_DARK
        } else {
            BURLAP
        }
    });
    mb.add_cylinder(Vec3::new(0.0, 0.8, 0.0), 0.5, 0.26, 0.42, 6, BURLAP_DARK);
    mb.add_cylinder(Vec3::new(0.0, 1.16, 0.0), 0.3, 0.42, 0.22, 6, BURLAP);
    mb.add_box(
        Vec3::new(0.2, -0.1, 0.9),
        Vec3::new(0.5, 0.5, 0.12),
        [0.84, 0.24, 0.22],
    );
    mb.build()
}

/// Wrapped present sized for a radius of 1 (scale by the present's radius).
pub fn build_gift(style: usize) -> MeshData {
    let (paper, ribbon) = GIFT_PALETTE[style % GIFT_PALETTE.len()];
    let s = 1.66;
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(s), paper);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 0.24, s * 1.05, s * 1.05), ribbon);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 1.05, s * 1.05, s * 0.24), ribbon);
    for dx in [-0.32_f32, 0.32] {
        mb.add_icosphere(Vec3::new(dx, s * 0.5 + 0.18, 0.0), 0.30, 0, ribbon);
    }
    mb.build()
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    mb.add_cylinder(base, 0.16 * scale, 0.12 * scale, 0.6 * scale, 5, WOOD_DARK);
    for (i, (r, h, y)) in [(1.05, 1.3, 0.45), (0.82, 1.15, 1.2), (0.56, 1.05, 1.9)]
        .into_iter()
        .enumerate()
    {
        let col = if i % 2 == 0 { PINE_DARK } else { PINE_MID };
        mb.add_cylinder(base + Vec3::Y * (y * scale), r * scale, 0.0, h * scale, 6, col);
    }
    mb.add_cylinder(
        base + Vec3::Y * (2.55 * scale),
        0.30 * scale,
        0.0,
        0.45 * scale,
        6,
        SNOW_WHITE,
    );
}

/// One repeating period of translucent shimmering Aurora Borealis curtains high in the sky!
pub fn build_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 28;
    let step = AURORA_PERIOD / segs as f32;
    for ribbon in 0..2 {
        let base_y = if ribbon == 0 { 6.0 } else { 20.0 };
        let base_z = if ribbon == 0 { -34.0 } else { -42.0 };
        let height = if ribbon == 0 { 16.0 } else { 20.0 };
        let phase = ribbon as f32 * 2.1;
        for i in 0..segs {
            let x0 = i as f32 * step;
            let x1 = (i + 1) as f32 * step;
            let a0 = (i as f32 / segs as f32) * TAU * 2.0 + phase;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU * 2.0 + phase;
            let y0 = base_y + a0.sin() * 5.5;
            let y1 = base_y + a1.sin() * 5.5;
            let z0 = base_z + (a0 * 1.5).cos() * 4.0;
            let z1 = base_z + (a1 * 1.5).cos() * 4.0;

            let blend = 0.5 + 0.5 * (a0 * 0.5).sin();
            let col = if ribbon == 0 {
                [0.14 + 0.22 * blend, 0.95 - 0.18 * blend, 0.62 + 0.32 * blend]
            } else {
                [0.42 + 0.38 * blend, 0.36 + 0.45 * (1.0 - blend), 0.98]
            };
            let p0 = Vec3::new(x0, y0, z0);
            let p1 = Vec3::new(x1, y1, z1);
            let p2 = Vec3::new(x1, y1 + height, z1);
            let p3 = Vec3::new(x0, y0 + height, z0);
            mb.push_quad(p0, p1, p2, p3, col);
            mb.push_quad(p1, p0, p3, p2, col);
        }
    }
    mb.build()
}

/// Moon and deep-sky starfield; drawn glued to the camera so they sit at infinity.
pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(20.0, 26.0, -68.0), 4.2, 1, [1.0, 0.97, 0.85]);
    let mut rng = Lcg(0x51AB_9999);
    for _ in 0..220 {
        let x = -110.0 + rng.next() * 220.0;
        let y = -28.0 + rng.next() * 92.0;
        let s = 0.11 + rng.next() * 0.20;
        let col = match (rng.next() * 4.0) as u32 {
            0 => [1.0, 0.90, 0.70],
            1 => [0.72, 0.96, 1.0],
            _ => [0.88, 0.94, 1.0],
        };
        mb.add_box(Vec3::new(x, y, -70.0), Vec3::new(s, s, 0.02), col);
    }
    mb.build()
}

/// One repeating period of distant snowy alpine peaks + twilight pine silhouettes.
pub fn build_mountains() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xA1B2_C3D4);
    let n = 10;
    for i in 0..n {
        let x = (i as f32 + 0.5) / n as f32 * MOUNTAIN_PERIOD + (rng.next() - 0.5) * 5.0;
        let h = 13.0 + rng.next() * 14.0;
        let r = 9.0 + rng.next() * 6.5;
        let z = -44.0 - rng.next() * 10.0;
        mb.add_cylinder(Vec3::new(x, -1.0, z), r, 0.0, h, 5, [0.15, 0.22, 0.40]);
        mb.add_cylinder(
            Vec3::new(x, -1.0 + h * 0.64, z),
            r * 0.38,
            0.0,
            h * 0.38,
            5,
            [0.64, 0.75, 0.94],
        );
    }
    mb.build()
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.08), [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.14), [1.0, 1.0, 1.0]);
    mb.build()
}

/// A stolen candy-striped toboggan, origin at the middle of its underside, nose along +X.
pub fn build_sled() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.12, 0.0), Vec3::new(2.1, 0.14, 0.95), RED);
    for (i, x) in [-0.7_f32, -0.1, 0.5].into_iter().enumerate() {
        let col = if i % 2 == 0 { SNOW_WHITE } else { GOLD };
        mb.add_box(Vec3::new(x, 0.125, 0.0), Vec3::new(0.2, 0.16, 0.97), col);
    }
    // Curled nose
    let nose = Mat4::from_translation(Vec3::new(1.2, 0.34, 0.0)) * Mat4::from_rotation_z(0.9);
    mb.add_box_transformed(nose, Vec3::new(0.62, 0.13, 0.95), RED);
    let tip = Mat4::from_translation(Vec3::new(1.34, 0.66, 0.0)) * Mat4::from_rotation_z(1.9);
    mb.add_box_transformed(tip, Vec3::new(0.36, 0.12, 0.95), GOLD);
    // Runners
    for z in [-0.4_f32, 0.4] {
        mb.add_box(Vec3::new(0.0, 0.03, z), Vec3::new(2.2, 0.07, 0.09), [0.75, 0.80, 0.90]);
    }
    mb.build()
}

/// Golden jackpot present sized for a radius of 1, crowned with a star.
pub fn build_gold_gift() -> MeshData {
    let s = 1.66;
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(s), [1.0, 0.80, 0.16]);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 0.24, s * 1.05, s * 1.05), SNOW_WHITE);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 1.05, s * 1.05, s * 0.24), SNOW_WHITE);
    for i in 0..5 {
        let m = Mat4::from_translation(Vec3::Y * (s * 0.5 + 0.45))
            * Mat4::from_rotation_z(i as f32 / 5.0 * TAU)
            * Mat4::from_translation(Vec3::Y * 0.12);
        mb.add_cylinder_transformed(m, 0.2, 0.0, 0.5, 4, [1.0, 0.95, 0.6]);
    }
    mb.build()
}

/// One chunk of the snow slope in chunk-local coordinates (origin at `(x0, base_y, 0)`), with
/// a cut face toward the camera and snow-dusted pines and rocks behind the racing line.
pub fn build_terrain_chunk(world: &World, index: i32, base_y: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let x0 = index as f32 * CHUNK_LEN;
    let n = 32;
    let step = CHUNK_LEN / n as f32;
    let back_z = -22.0;
    for i in 0..n {
        let (xa, xb) = (i as f32 * step, (i + 1) as f32 * step);
        let (ha, hb) = (
            world.height(x0 + xa) - base_y,
            world.height(x0 + xb) - base_y,
        );
        let stripe = (index * n + i).rem_euclid(2) == 0;
        // The snow itself is colour-coded: mint where a dive lands slick (downhill), rose
        // where a dive wipes out (uphill faces).
        let slope = world.slope(x0 + (xa + xb) * 0.5);
        let (top, crust) = if slope < crate::sim::SLICK_SLOPE {
            (
                if stripe { [0.80, 1.0, 0.90] } else { [0.70, 0.95, 0.84] },
                if stripe { [0.42, 1.0, 0.66] } else { [0.34, 0.90, 0.58] },
            )
        } else if slope > crate::sim::WIPEOUT_SLOPE {
            (
                if stripe { [1.0, 0.88, 0.90] } else { [0.96, 0.80, 0.84] },
                if stripe { [1.0, 0.50, 0.52] } else { [0.92, 0.42, 0.46] },
            )
        } else {
            (
                if stripe { SNOW_WHITE } else { [0.86, 0.91, 0.99] },
                if stripe { [0.97, 0.99, 1.0] } else { [0.88, 0.93, 1.0] },
            )
        };
        // Snow surface
        mb.push_quad(
            Vec3::new(xa, ha, FRONT_Z),
            Vec3::new(xb, hb, FRONT_Z),
            Vec3::new(xb, hb, back_z),
            Vec3::new(xa, ha, back_z),
            top,
        );
        // Cut face: bright crust, pale ice, deep blue mountain.
        let bands = [
            (0.0, 0.7, crust),
            (0.7, 3.2, [0.56, 0.70, 0.93]),
            (3.2, 9.0, [0.36, 0.50, 0.80]),
            (9.0, 70.0, [0.20, 0.30, 0.58]),
        ];
        for (d0, d1, col) in bands {
            mb.push_quad(
                Vec3::new(xa, ha - d1, FRONT_Z),
                Vec3::new(xb, hb - d1, FRONT_Z),
                Vec3::new(xb, hb - d0, FRONT_Z),
                Vec3::new(xa, ha - d0, FRONT_Z),
                col,
            );
        }
    }
    let mut rng = Lcg(0x9E37_79B9 ^ (index as u32).wrapping_mul(0x85EB_CA6B) | 1);
    rng.next();
    for _ in 0..5 {
        let x = rng.next() * CHUNK_LEN;
        let z = -4.5 - rng.next() * 15.0;
        let y = world.height(x0 + x) - base_y;
        if x0 + x < 6.0 || world.stashes.iter().any(|s| (s.x - x0 - x).abs() < 9.0) {
            continue;
        }
        if rng.next() < 0.72 {
            add_pine_tree(&mut mb, Vec3::new(x, y - 0.3, z), 1.3 + rng.next() * 1.5);
        } else {
            let r = 0.9 + rng.next() * 1.2;
            mb.add_icosphere(Vec3::new(x, y + r * 0.2, z), r, 0, ROCK_MID);
            mb.add_icosphere(Vec3::new(x, y + r * 0.95, z), r * 0.62, 0, SNOW_WHITE);
        }
    }
    mb.build()
}

/// A churning lump of the avalanche, unit radius.
pub fn build_boulder() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xA7A1_0001);
    mb.add_icosphere_colored(Vec3::ZERO, 1.0, 1, |_| {
        let r = rng.next();
        if r < 0.55 {
            SNOW_WHITE
        } else if r < 0.85 {
            SNOW_BLUE
        } else {
            [0.55, 0.66, 0.90]
        }
    });
    mb.add_icosphere(Vec3::new(0.7, 0.5, 0.4), 0.45, 0, SNOW_WHITE);
    mb.add_icosphere(Vec3::new(-0.5, 0.7, -0.3), 0.5, 0, SNOW_BLUE);
    mb.build()
}

/// Yeti stash cave: rocky den with a glowing mouth, sitting behind the racing line. Origin on
/// the snow at the stash line.
pub fn build_cave() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = -8.5;
    mb.add_icosphere(Vec3::new(0.0, 2.0, z - 1.0), 6.4, 1, ROCK_DARK);
    mb.add_icosphere(Vec3::new(-5.0, 1.0, z), 3.8, 0, ROCK_MID);
    mb.add_icosphere(Vec3::new(5.2, 0.8, z + 0.5), 3.4, 0, ROCK_MID);
    mb.add_icosphere(Vec3::new(0.5, 7.4, z - 1.0), 3.0, 0, SNOW_WHITE);
    mb.add_icosphere(Vec3::new(-4.6, 4.2, z), 1.9, 0, SNOW_WHITE);
    // Dark mouth
    mb.add_icosphere(Vec3::new(0.0, 1.2, z + 4.6), 3.1, 1, [0.05, 0.06, 0.12]);
    // Candy-cane finish posts on the racing line with a bunting of flags
    for (i, zz) in [-2.6_f32, FRONT_Z - 0.3].into_iter().enumerate() {
        for k in 0..7 {
            let col = if k % 2 == 0 { RED } else { SNOW_WHITE };
            mb.add_cylinder(Vec3::new(0.0, k as f32 * 0.8, zz), 0.2, 0.2, 0.8, 6, col);
        }
        mb.add_icosphere(Vec3::new(0.0, 5.85, zz), 0.36, 0, GOLD);
        let _ = i;
    }
    for k in 0..6 {
        let t = (k as f32 + 0.5) / 6.0;
        let zz = -2.6 + (FRONT_Z - 0.3 + 2.6) * t;
        let sag = 0.55 * (1.0 - (2.0 * t - 1.0).powi(2));
        let col = [RED, GOLD, PINE_MID][k % 3];
        mb.add_box(Vec3::new(0.0, 5.3 - sag, zz), Vec3::new(0.06, 0.5, 0.42), col);
    }
    mb.build()
}

/// Warm emissive bits of the cave: fire glow in the mouth and lanterns.
pub fn build_cave_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = -8.5;
    mb.add_icosphere(Vec3::new(0.0, 0.6, z + 6.6), 1.25, 0, [1.0, 0.62, 0.22]);
    for x in [-3.3_f32, 3.3] {
        mb.add_cylinder(Vec3::new(x, 0.0, z + 6.4), 0.09, 0.09, 2.3, 5, WOOD_DARK);
        mb.add_icosphere(Vec3::new(x, 2.5, z + 6.4), 0.36, 0, [1.0, 0.86, 0.42]);
    }
    mb.build()
}

/// Santa's summit workshop the sack was swiped from; origin on the snow.
pub fn build_workshop() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = -7.5;
    mb.add_box(Vec3::new(0.0, 2.0, z), Vec3::new(9.0, 4.0, 6.0), [0.62, 0.18, 0.16]);
    let roof_l = Mat4::from_translation(Vec3::new(-2.4, 5.1, z)) * Mat4::from_rotation_z(0.62);
    let roof_r = Mat4::from_translation(Vec3::new(2.4, 5.1, z)) * Mat4::from_rotation_z(-0.62);
    mb.add_box_transformed(roof_l, Vec3::new(6.4, 0.5, 6.8), SNOW_WHITE);
    mb.add_box_transformed(roof_r, Vec3::new(6.4, 0.5, 6.8), SNOW_WHITE);
    mb.add_box(Vec3::new(0.0, 5.0, z), Vec3::new(7.0, 2.4, 5.6), [0.52, 0.14, 0.14]);
    mb.add_box(Vec3::new(2.6, 6.6, z - 1.0), Vec3::new(1.1, 2.6, 1.1), ROCK_MID);
    mb.add_box(Vec3::new(0.0, 1.3, z + 3.05), Vec3::new(1.5, 2.6, 0.1), WOOD_DARK);
    // Alarm bell post
    mb.add_cylinder(Vec3::new(-6.2, 0.0, z + 2.0), 0.16, 0.16, 5.2, 6, WOOD_DARK);
    mb.add_box(Vec3::new(-5.6, 5.1, z + 2.0), Vec3::new(1.6, 0.16, 0.16), WOOD_DARK);
    mb.add_cylinder(Vec3::new(-5.1, 4.2, z + 2.0), 0.5, 0.22, 0.75, 7, GOLD);
    add_pine_tree(&mut mb, Vec3::new(7.0, -0.2, z - 1.0), 2.4);
    add_pine_tree(&mut mb, Vec3::new(-9.5, -0.2, z - 3.0), 2.9);
    mb.build()
}

/// Lit windows of the workshop.
pub fn build_workshop_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let z = -7.5 + 3.06;
    for x in [-3.0_f32, 3.0] {
        mb.add_box(Vec3::new(x, 2.3, z), Vec3::new(1.3, 1.3, 0.08), [1.0, 0.84, 0.42]);
    }
    mb.add_box(Vec3::new(0.0, 5.2, z - 0.22), Vec3::new(1.0, 1.0, 0.08), [1.0, 0.84, 0.42]);
    mb.build()
}

/// Landing marker lying in the XZ plane: a chunky chevron pad pointing along +X.
pub fn build_marker() -> MeshData {
    let mut mb = MeshBuilder::new();
    for (x, w) in [(-0.9_f32, 1.5_f32), (0.0, 1.15), (0.9, 0.8)] {
        mb.add_box(Vec3::new(x, 0.0, 0.0), Vec3::new(0.5, 0.12, w), [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// Soft round shadow blob lying in the XZ plane, unit radius.
pub fn build_blob() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 1.0, 1.0, 0.03, 10, [1.0, 1.0, 1.0]);
    mb.build()
}
