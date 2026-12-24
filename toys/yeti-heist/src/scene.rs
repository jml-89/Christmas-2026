use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::world::{GIFT_STYLES, START_Y};

pub const MOUNTAIN_PERIOD: f32 = 110.0;
pub const CLOUD_PERIOD: f32 = 120.0;
pub const AURORA_PERIOD: f32 = 140.0;

const SNOW_WHITE: [f32; 3] = [0.94, 0.97, 1.0];
const SNOW_BLUE: [f32; 3] = [0.72, 0.82, 0.97];
const ROCK_DARK: [f32; 3] = [0.18, 0.24, 0.38];
const ROCK_MID: [f32; 3] = [0.28, 0.36, 0.52];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const PINE_DARK: [f32; 3] = [0.09, 0.35, 0.22];
const PINE_MID: [f32; 3] = [0.14, 0.48, 0.30];
const GOLD: [f32; 3] = [1.0, 0.82, 0.24];
const CYAN_STAR: [f32; 3] = [0.42, 0.98, 0.92];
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

/// Unit rope segment along +X from the origin.
pub fn build_rope() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.0, 0.09, 0.09), [1.0, 1.0, 1.0]);
    mb.build()
}

/// Radiant 5-pointed golden sky star centred on the origin.
pub fn build_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.30, 0, [1.0, 0.97, 0.76]);
    for i in 0..5 {
        let m = Mat4::from_rotation_z(i as f32 / 5.0 * TAU) * Mat4::from_translation(Vec3::Y * 0.14);
        mb.add_cylinder_transformed(m, 0.21, 0.0, 0.56, 4, GOLD);
    }
    mb.build()
}

/// Super 8-pointed Comet Star: aqua-crystal core with alternating radiant cyan & gold rays.
pub fn build_boost_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.38, 1, [0.85, 1.0, 0.98]);
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let long = i % 2 == 0;
        let len = if long { 0.78 } else { 0.52 };
        let rad = if long { 0.22 } else { 0.16 };
        let col = if long { CYAN_STAR } else { GOLD };
        let m = Mat4::from_rotation_z(a) * Mat4::from_translation(Vec3::Y * 0.16);
        mb.add_cylinder_transformed(m, rad, 0.0, len, 4, col);
    }
    mb.build()
}

/// Segmented ring marking the star a tap/hold will hook.
pub fn build_reticle() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let m = Mat4::from_rotation_z(a) * Mat4::from_translation(Vec3::X * 0.96);
        mb.add_box_transformed(m, Vec3::new(0.11, 0.42, 0.06), [1.0, 1.0, 1.0]);
    }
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

/// Snowy alpine launch crag at x = 0 rising up to START_Y so the yeti leaps off into open sky.
pub fn build_start_peak() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Main faceted mountain crag rising from y = -1 to START_Y - 0.15
    mb.add_cylinder(Vec3::new(0.0, -1.0, -0.3), 7.5, 2.2, START_Y + 0.6, 7, ROCK_DARK);
    mb.add_cylinder(
        Vec3::new(-1.8, -1.0, -1.6),
        6.2,
        1.4,
        START_Y - 1.2,
        6,
        ROCK_MID,
    );
    // Snowy summit perch cap
    mb.add_cylinder(
        Vec3::new(0.0, START_Y - 1.3, -0.2),
        2.6,
        2.1,
        1.3,
        7,
        SNOW_WHITE,
    );
    mb.add_icosphere(Vec3::new(-1.2, START_Y - 0.5, -0.8), 1.0, 0, SNOW_BLUE);
    // A cozy snow-dusted pine clinging to the left flank
    add_pine_tree(&mut mb, Vec3::new(-2.8, START_Y - 2.6, -1.3), 1.45);
    mb.build()
}

/// Deep snowy valley floor at y = 0 (only seen when you plummet low or crash!).
pub fn build_snow_floor() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -1.0, 6.0), Vec3::new(320.0, 2.0, 140.0), [0.76, 0.85, 0.98]);
    // Packed snowy plow-track along z = 0
    mb.add_box(Vec3::new(0.0, 0.02, 0.0), Vec3::new(300.0, 0.04, 4.6), [0.64, 0.74, 0.92]);
    // Soft snowbanks along the track borders
    let mut rng = Lcg(0x5A0B_0001);
    for i in -18..=18 {
        let x = i as f32 * 8.0 + (rng.next() - 0.5) * 2.5;
        let r = 1.4 + rng.next() * 1.1;
        mb.add_icosphere(Vec3::new(x, -0.2, -3.6 - rng.next() * 1.5), r, 0, SNOW_WHITE);
        mb.add_icosphere(Vec3::new(x + 3.0, -0.3, 3.6 + rng.next() * 1.2), r * 0.85, 0, SNOW_BLUE);
    }
    mb.build()
}

/// The North Pole Snowplow: chunky red holiday plow with curved steel blade, treads & wreath!
/// Origin sits on the snow floor (`y = 0`), facing `+X`.
pub fn build_snowplow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let charcoal = [0.14, 0.16, 0.22];
    let steel = [0.72, 0.78, 0.88];
    let warn_yellow = [0.98, 0.76, 0.16];
    let window_ice = [0.64, 0.88, 1.0];

    // Heavy caterpillar treads / wheels on both sides
    for z in [-1.15_f32, 1.15] {
        mb.add_box(Vec3::new(-0.1, 0.42, z), Vec3::new(3.6, 0.78, 0.52), charcoal);
        for wx in [-1.25_f32, -0.1, 1.05] {
            let m = Mat4::from_translation(Vec3::new(wx, 0.42, z))
                * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
            mb.add_cylinder_transformed(m, 0.34, 0.34, 0.58, 8, [0.32, 0.36, 0.44]);
        }
    }
    // Lower chassis + bumper
    mb.add_box(Vec3::new(-0.1, 0.85, 0.0), Vec3::new(3.8, 0.42, 2.2), charcoal);
    // Engine hood + festive crimson cab
    mb.add_box(Vec3::new(1.05, 1.45, 0.0), Vec3::new(1.5, 0.95, 2.0), RED);
    mb.add_box(Vec3::new(-0.1, 2.0, 0.0), Vec3::new(1.85, 1.75, 2.1), RED);
    // Cab roof snow-cap + golden stripe
    mb.add_box(Vec3::new(-0.1, 2.94, 0.0), Vec3::new(2.0, 0.22, 2.25), SNOW_WHITE);
    mb.add_box(Vec3::new(0.2, 1.35, 0.0), Vec3::new(3.4, 0.16, 2.16), GOLD);
    // Windshield & side windows
    mb.add_box(Vec3::new(0.84, 2.22, 0.0), Vec3::new(0.12, 0.72, 1.72), window_ice);
    mb.add_box(Vec3::new(-0.05, 2.22, 0.0), Vec3::new(1.1, 0.72, 2.16), window_ice);
    // Rear snow-hopper bed
    mb.add_box(Vec3::new(-1.55, 1.52, 0.0), Vec3::new(1.35, 1.05, 2.05), [0.68, 0.14, 0.18]);
    mb.add_icosphere(Vec3::new(-1.55, 2.05, 0.0), 0.75, 0, SNOW_WHITE);
    // Exhaust smokestack
    mb.add_cylinder(Vec3::new(-0.92, 1.9, -0.92), 0.12, 0.15, 1.45, 6, charcoal);
    // Holiday wreath on front grille
    mb.add_icosphere(Vec3::new(1.82, 1.45, 0.0), 0.30, 0, PINE_MID);
    mb.add_box(Vec3::new(1.94, 1.65, 0.0), Vec3::new(0.12, 0.18, 0.24), RED);
    // Giant angled curved snowplow blade up front!
    let blade_m = Mat4::from_translation(Vec3::new(2.35, 0.85, 0.0)) * Mat4::from_rotation_z(-0.28);
    mb.add_box_transformed(blade_m, Vec3::new(0.32, 1.55, 2.95), warn_yellow);
    let edge_m = Mat4::from_translation(Vec3::new(2.58, 0.24, 0.0)) * Mat4::from_rotation_z(-0.42);
    mb.add_box_transformed(edge_m, Vec3::new(0.36, 0.45, 3.05), steel);
    // Blade push struts
    for z in [-0.75_f32, 0.75] {
        mb.add_box(Vec3::new(1.9, 0.75, z), Vec3::new(0.95, 0.16, 0.16), charcoal);
    }
    mb.build()
}

/// Blazing headlights + rooftop spinning warning beacon for the North Pole Snowplow.
pub fn build_snowplow_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    for z in [-0.68_f32, 0.68] {
        mb.add_icosphere(Vec3::new(1.85, 1.42, z), 0.22, 0, [1.0, 0.94, 0.55]);
    }
    mb.add_cylinder(Vec3::new(-0.05, 3.04, 0.0), 0.20, 0.16, 0.34, 7, [1.0, 0.35, 0.18]);
    mb.build()
}

/// Translucent twin headlight beams projecting ahead of the oncoming snowplow.
pub fn build_headlight_beam() -> MeshData {
    let mut mb = MeshBuilder::new();
    for z in [-0.68_f32, 0.68] {
        let m = Mat4::from_translation(Vec3::new(1.9, 1.38, z))
            * Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2 - 0.08);
        mb.add_cylinder_transformed(m, 0.22, 1.9, 9.5, 8, [1.0, 0.94, 0.62]);
    }
    mb.build()
}

/// One repeating period of fluffy faceted low-poly clouds floating through the Cloud Deck.
pub fn build_clouds() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xC10D_5555);
    let col_hi = [0.68, 0.78, 0.96];
    let col_lo = [0.46, 0.56, 0.78];
    for i in 0..10 {
        let cx = (i as f32 + 0.2 + rng.next() * 0.6) / 10.0 * CLOUD_PERIOD;
        let cy = 24.0 + rng.next() * 24.0;
        let cz = -12.0 - rng.next() * 16.0;
        let scale = 1.6 + rng.next() * 1.9;
        let puffs = [
            (Vec3::new(-1.3, -0.1, 0.0), 0.85, col_lo),
            (Vec3::new(0.0, 0.35, 0.2), 1.15, col_hi),
            (Vec3::new(1.35, -0.05, -0.1), 0.90, col_lo),
            (Vec3::new(0.55, 0.15, 0.35), 0.80, col_hi),
        ];
        for (off, r, col) in puffs {
            mb.add_icosphere(Vec3::new(cx, cy, cz) + off * scale, r * scale, 0, col);
        }
    }
    mb.build()
}

/// One repeating period of translucent shimmering Aurora Borealis curtains high in the sky!
pub fn build_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 28;
    let step = AURORA_PERIOD / segs as f32;
    for ribbon in 0..2 {
        let base_y = if ribbon == 0 { 58.0 } else { 88.0 };
        let base_z = if ribbon == 0 { -34.0 } else { -42.0 };
        let height = if ribbon == 0 { 26.0 } else { 32.0 };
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
    // Distant alpine evergreen ridge along the valley floor
    for i in 0..16 {
        let x = (i as f32 + rng.next() * 0.7) / 16.0 * MOUNTAIN_PERIOD;
        let z = -15.0 - rng.next() * 12.0;
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), 2.0 + rng.next() * 2.2);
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
