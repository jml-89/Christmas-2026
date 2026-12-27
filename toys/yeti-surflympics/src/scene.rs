use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

pub const WAVE_PERIOD: f32 = 12.0;
pub const BERG_PERIOD: f32 = 130.0;
pub const AURORA_PERIOD: f32 = 140.0;
pub const STAR_SPAN: f32 = 150.0;
/// Z of the painted sky-and-sea backdrop.
pub const BACK_Z: f32 = -30.0;

const WHITE: [f32; 3] = [0.95, 0.98, 1.0];
const ICE: [f32; 3] = [0.70, 0.86, 0.98];
const ICE_DEEP: [f32; 3] = [0.42, 0.66, 0.92];
const RED: [f32; 3] = [0.90, 0.15, 0.18];
const GOLD: [f32; 3] = [1.0, 0.82, 0.24];
const FUR_WHITE: [f32; 3] = [0.93, 0.97, 1.0];
const FUR_ICE: [f32; 3] = [0.70, 0.85, 0.98];
const FUR_SHADE: [f32; 3] = [0.52, 0.70, 0.92];
const SKIN: [f32; 3] = [0.24, 0.34, 0.56];
const INK: [f32; 3] = [0.05, 0.06, 0.10];

pub struct Lcg(pub u32);

impl Lcg {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32) / (u32::MAX as f32)
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The yeti in a surfer's crouch, facing +X, origin between its feet on the deck.
pub fn build_yeti() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x5EA5_1DE5);
    let mut fur = |_dir: Vec3| -> [f32; 3] {
        match (rng.next() * 3.0) as u32 {
            0 => FUR_WHITE,
            1 => FUR_ICE,
            _ => FUR_SHADE,
        }
    };
    // Wide stance: big feet fore and aft, bent legs.
    for (x, z) in [(0.42_f32, 0.08_f32), (-0.40, -0.08)] {
        mb.add_box(Vec3::new(x + 0.06, 0.07, z), Vec3::new(0.42, 0.14, 0.30), SKIN);
        mb.add_box(Vec3::new(x * 0.8, 0.30, z), Vec3::new(0.24, 0.36, 0.24), FUR_ICE);
    }
    // Board shorts, shaggy body and head.
    mb.add_box(Vec3::new(0.0, 0.50, 0.0), Vec3::new(0.74, 0.22, 0.60), RED);
    mb.add_box(Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.76, 0.06, 0.62), WHITE);
    mb.add_icosphere_colored(Vec3::new(0.02, 0.86, 0.0), 0.48, 1, &mut fur);
    mb.add_icosphere_colored(Vec3::new(0.12, 1.34, 0.0), 0.33, 1, &mut fur);
    // Face: muzzle, underbite, wraparound shades.
    mb.add_box(Vec3::new(0.36, 1.30, 0.0), Vec3::new(0.16, 0.26, 0.40), SKIN);
    for z in [-0.11_f32, 0.11] {
        mb.add_box(Vec3::new(0.45, 1.21, z), Vec3::new(0.04, 0.08, 0.05), WHITE);
    }
    mb.add_box(Vec3::new(0.42, 1.40, 0.0), Vec3::new(0.10, 0.11, 0.50), INK);
    mb.add_box(Vec3::new(0.22, 1.41, 0.0), Vec3::new(0.34, 0.05, 0.56), INK);
    // Stubby horns and a Santa hat blown back by the wind.
    for z in [-0.2_f32, 0.2] {
        let m = Mat4::from_translation(Vec3::new(0.08, 1.58, z)) * Mat4::from_rotation_x(z.signum() * 0.5);
        mb.add_cylinder_transformed(m, 0.07, 0.0, 0.22, 5, [0.84, 0.78, 0.64]);
    }
    let hat = Mat4::from_translation(Vec3::new(0.06, 1.62, 0.0)) * Mat4::from_rotation_z(0.9);
    mb.add_cylinder_transformed(hat, 0.17, 0.17, 0.07, 7, WHITE);
    mb.add_cylinder_transformed(hat * Mat4::from_translation(Vec3::Y * 0.07), 0.15, 0.0, 0.42, 7, RED);
    mb.add_icosphere(hat.transform_point3(Vec3::new(0.0, 0.52, 0.0)), 0.08, 0, WHITE);
    // Arms flung out for balance, one throwing a shaka.
    let fore = Mat4::from_translation(Vec3::new(0.34, 0.98, 0.30)) * Mat4::from_rotation_z(-0.5);
    mb.add_box_transformed(
        fore * Mat4::from_translation(Vec3::X * 0.28),
        Vec3::new(0.62, 0.18, 0.18),
        FUR_ICE,
    );
    mb.add_icosphere(fore.transform_point3(Vec3::new(0.64, 0.0, 0.0)), 0.13, 0, SKIN);
    let aft = Mat4::from_translation(Vec3::new(-0.30, 1.02, -0.30)) * Mat4::from_rotation_z(0.55);
    mb.add_box_transformed(
        aft * Mat4::from_translation(Vec3::X * -0.28),
        Vec3::new(0.62, 0.18, 0.18),
        FUR_SHADE,
    );
    let hand = aft.transform_point3(Vec3::new(-0.64, 0.0, 0.0));
    mb.add_icosphere(hand, 0.13, 0, SKIN);
    mb.add_box(hand + Vec3::new(-0.06, 0.16, 0.0), Vec3::new(0.06, 0.2, 0.06), SKIN);
    mb.add_box(hand + Vec3::new(-0.14, -0.04, 0.0), Vec3::new(0.2, 0.06, 0.06), SKIN);
    mb.build()
}

/// Candy-striped surfboard, nose along +X, origin on top of the deck at its middle.
pub fn build_board() -> MeshData {
    let mut mb = MeshBuilder::new();
    let t = 0.13;
    // Deck in tapering slabs so the outline reads as a board, not a plank.
    let slabs = [
        (-1.25_f32, 0.30_f32, 0.46_f32),
        (-0.95, 0.40, 0.66),
        (-0.40, 0.80, 0.80),
        (0.35, 0.80, 0.78),
        (0.95, 0.50, 0.62),
        (1.35, 0.36, 0.42),
        (1.62, 0.24, 0.22),
    ];
    for (i, (x, len, w)) in slabs.into_iter().enumerate() {
        let col = if i % 2 == 0 { RED } else { WHITE };
        let lift = if x > 1.2 { (x - 1.2) * 0.22 } else { 0.0 };
        mb.add_box(Vec3::new(x, -t * 0.5 + lift, 0.0), Vec3::new(len, t, w), col);
    }
    mb.add_box(Vec3::new(0.0, 0.005, 0.0), Vec3::new(2.5, 0.02, 0.10), GOLD);
    // Fin.
    let fin = Mat4::from_translation(Vec3::new(-0.95, -t, 0.0)) * Mat4::from_rotation_z(0.5);
    mb.add_box_transformed(
        fin * Mat4::from_translation(Vec3::Y * -0.16),
        Vec3::new(0.26, 0.36, 0.05),
        GOLD,
    );
    mb.build()
}

fn band(mb: &mut MeshBuilder, y0: f32, y1: f32, half: f32, z: f32, col: [f32; 3]) {
    mb.push_quad(
        Vec3::new(-half, y0, z),
        Vec3::new(half, y0, z),
        Vec3::new(half, y1, z),
        Vec3::new(-half, y1, z),
        col,
    );
}

/// Painted backdrop in world Y (glued to the camera in X): the sea below zero, the polar
/// night above it fading to space.
pub fn build_backdrop() -> MeshData {
    let mut mb = MeshBuilder::new();
    let half = 420.0;
    let sea: [(f32, [f32; 3]); 6] = [
        (0.0, [0.10, 0.52, 0.66]),
        (4.0, [0.06, 0.38, 0.58]),
        (14.0, [0.04, 0.25, 0.47]),
        (40.0, [0.03, 0.14, 0.33]),
        (110.0, [0.02, 0.07, 0.20]),
        (700.0, [0.01, 0.03, 0.10]),
    ];
    let sky: [(f32, [f32; 3]); 6] = [
        (0.0, [0.30, 0.42, 0.66]),
        (8.0, [0.17, 0.27, 0.54]),
        (30.0, [0.09, 0.15, 0.40]),
        (90.0, [0.05, 0.08, 0.26]),
        (220.0, [0.02, 0.03, 0.13]),
        (1200.0, [0.005, 0.01, 0.04]),
    ];
    for (stops, sign) in [(&sea, -1.0_f32), (&sky, 1.0)] {
        for w in stops.windows(2) {
            let n = 8;
            for i in 0..n {
                let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                // Ease so the bands bunch up near the surface where the colour moves fastest.
                let (e0, e1) = (t0 * t0, t1 * t1);
                let a = w[0].0 + (w[1].0 - w[0].0) * e0;
                let b = w[0].0 + (w[1].0 - w[0].0) * e1;
                let col = mix(w[0].1, w[1].1, (e0 + e1) * 0.5);
                let (lo, hi) = if sign < 0.0 { (-b, -a) } else { (a, b) };
                band(&mut mb, lo, hi, half, BACK_Z, col);
            }
        }
    }
    mb.build()
}

/// Unit quad in XY facing the camera, for the water tint and light shafts.
pub fn build_quad() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.push_quad(
        Vec3::new(-0.5, -0.5, 0.0),
        Vec3::new(0.5, -0.5, 0.0),
        Vec3::new(0.5, 0.5, 0.0),
        Vec3::new(-0.5, 0.5, 0.0),
        [1.0, 1.0, 1.0],
    );
    mb.build()
}

/// One period of rolling swell seen edge-on: a foam cap over a band of water.
pub fn build_wave_strip(foam: [f32; 3], water: [f32; 3], depth: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 24;
    let crest = |x: f32| {
        let a = x / WAVE_PERIOD * TAU;
        0.20 * a.sin() + 0.09 * (a * 3.0 + 0.7).sin()
    };
    for i in 0..n {
        let x0 = i as f32 / n as f32 * WAVE_PERIOD;
        let x1 = (i + 1) as f32 / n as f32 * WAVE_PERIOD;
        let (y0, y1) = (crest(x0), crest(x1));
        mb.push_quad(
            Vec3::new(x0, y0 - 0.16, 0.0),
            Vec3::new(x1, y1 - 0.16, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x0, y0, 0.0),
            foam,
        );
        mb.push_quad(
            Vec3::new(x0, -depth, 0.0),
            Vec3::new(x1, -depth, 0.0),
            Vec3::new(x1, y1 - 0.16, 0.0),
            Vec3::new(x0, y0 - 0.16, 0.0),
            water,
        );
    }
    mb.build()
}

/// One repeating period of icebergs on the horizon; origin at the waterline.
pub fn build_icebergs() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x1CE_BE26);
    for i in 0..7 {
        let x = (i as f32 + 0.5) / 7.0 * BERG_PERIOD + (rng.next() - 0.5) * 8.0;
        let h = 5.0 + rng.next() * 11.0;
        let r = 4.0 + rng.next() * 5.0;
        let z = -22.0 - rng.next() * 5.0;
        mb.add_cylinder(Vec3::new(x, -1.0, z), r, r * 0.25, h, 5, ICE_DEEP);
        mb.add_cylinder(
            Vec3::new(x + r * 0.2, -1.0 + h * 0.55, z + 0.5),
            r * 0.55,
            0.0,
            h * 0.7,
            5,
            WHITE,
        );
        mb.add_cylinder(Vec3::new(x - r * 0.7, -1.0, z + 1.0), r * 0.6, 0.0, h * 0.5, 4, ICE);
    }
    mb.build()
}

/// A drifting ice floe, origin at its top centre.
pub fn build_floe() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.7, 0.0), 2.3, 2.9, 0.7, 7, WHITE);
    mb.add_cylinder(Vec3::new(0.0, -2.0, 0.0), 1.4, 2.3, 1.3, 7, ICE_DEEP);
    mb.add_cylinder(Vec3::new(1.5, 0.0, -0.8), 0.7, 0.0, 1.1, 4, ICE);
    mb.build()
}

/// A spectator penguin, origin at its feet, looking toward the camera.
pub fn build_penguin() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(0.0, 0.48, 0.0), 0.42, 1, [0.10, 0.12, 0.20]);
    mb.add_icosphere(Vec3::new(0.0, 0.44, 0.17), 0.33, 1, WHITE);
    mb.add_icosphere(Vec3::new(0.0, 0.96, 0.0), 0.27, 1, [0.10, 0.12, 0.20]);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(0.0, 0.93, 0.2)) * Mat4::from_rotation_x(1.57),
        0.08,
        0.0,
        0.2,
        4,
        [1.0, 0.62, 0.15],
    );
    for x in [-0.09_f32, 0.09] {
        mb.add_box(Vec3::new(x, 1.02, 0.23), Vec3::splat(0.05), WHITE);
        mb.add_box(
            Vec3::new(x * 2.0, 0.03, 0.14),
            Vec3::new(0.16, 0.06, 0.26),
            [1.0, 0.62, 0.15],
        );
    }
    for x in [-0.42_f32, 0.42] {
        let m = Mat4::from_translation(Vec3::new(x, 0.62, 0.0)) * Mat4::from_rotation_z(x.signum() * 0.5);
        mb.add_box_transformed(m, Vec3::new(0.09, 0.46, 0.22), [0.10, 0.12, 0.20]);
    }
    mb.build()
}

/// Low-poly cloud puff, roughly 6 m across.
pub fn build_cloud() -> MeshData {
    let mut mb = MeshBuilder::new();
    for (x, y, r) in [
        (0.0_f32, 0.0_f32, 1.5_f32),
        (-1.7, -0.2, 1.1),
        (1.8, -0.1, 1.2),
        (0.6, 0.7, 1.0),
        (-0.7, 0.5, 0.9),
    ] {
        mb.add_icosphere(Vec3::new(x, y, 0.0), r, 1, [0.80, 0.86, 1.0]);
    }
    mb.build()
}

/// One repeating period of aurora curtains.
pub fn build_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 28;
    let step = AURORA_PERIOD / segs as f32;
    for ribbon in 0..2 {
        let base_y = if ribbon == 0 { 0.0 } else { 26.0 };
        let base_z = if ribbon == 0 { -20.0 } else { -25.0 };
        let height = if ribbon == 0 { 30.0 } else { 38.0 };
        let phase = ribbon as f32 * 2.1;
        for i in 0..segs {
            let x0 = i as f32 * step;
            let x1 = (i + 1) as f32 * step;
            let a0 = (i as f32 / segs as f32) * TAU * 2.0 + phase;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU * 2.0 + phase;
            let (y0, y1) = (base_y + a0.sin() * 7.0, base_y + a1.sin() * 7.0);
            let (z0, z1) = (base_z + (a0 * 1.5).cos() * 2.0, base_z + (a1 * 1.5).cos() * 2.0);
            let blend = 0.5 + 0.5 * (a0 * 0.5).sin();
            let col = if ribbon == 0 {
                [0.14 + 0.22 * blend, 0.95 - 0.18 * blend, 0.62 + 0.32 * blend]
            } else {
                [0.42 + 0.38 * blend, 0.36 + 0.45 * (1.0 - blend), 0.98]
            };
            mb.push_quad(
                Vec3::new(x0, y0, z0),
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y1 + height, z1),
                Vec3::new(x0, y0 + height, z0),
                col,
            );
        }
    }
    mb.build()
}

/// A square tile of stars centred on the origin.
pub fn build_stars() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x51AB_9999);
    for _ in 0..260 {
        let x = (rng.next() - 0.5) * STAR_SPAN;
        let y = (rng.next() - 0.5) * STAR_SPAN;
        let s = 0.10 + rng.next() * 0.22;
        let col = match (rng.next() * 4.0) as u32 {
            0 => [1.0, 0.90, 0.70],
            1 => [0.72, 0.96, 1.0],
            _ => [0.88, 0.94, 1.0],
        };
        mb.add_box(Vec3::new(x, y, 0.0), Vec3::new(s, s, 0.02), col);
    }
    mb.build()
}

pub fn build_moon() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x0000_C0DE);
    mb.add_icosphere_colored(Vec3::ZERO, 1.0, 2, |_| {
        if rng.next() > 0.8 {
            [0.86, 0.84, 0.74]
        } else {
            [1.0, 0.97, 0.86]
        }
    });
    for (x, y, r) in [
        (0.3_f32, 0.35_f32, 0.2_f32),
        (-0.4, -0.1, 0.26),
        (0.15, -0.5, 0.16),
        (-0.2, 0.55, 0.12),
    ] {
        let z = (1.0 - x * x - y * y).max(0.0).sqrt();
        mb.add_icosphere(Vec3::new(x, y, z) * 0.93, r, 1, [0.80, 0.78, 0.70]);
    }
    mb.build()
}

/// Santa's sleigh and a string of reindeer flying toward +X, origin at the sleigh.
pub fn build_sleigh() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(2.4, 0.8, 1.1), RED);
    mb.add_box(Vec3::new(-0.9, 1.1, 0.0), Vec3::new(0.5, 0.9, 1.1), RED);
    mb.add_box(Vec3::new(0.0, 0.92, 0.0), Vec3::new(2.5, 0.08, 1.2), GOLD);
    for z in [-0.45_f32, 0.45] {
        mb.add_box(Vec3::new(0.2, -0.05, z), Vec3::new(3.0, 0.08, 0.08), GOLD);
    }
    // Santa and his sack.
    mb.add_icosphere(Vec3::new(0.2, 1.25, 0.0), 0.45, 1, RED);
    mb.add_icosphere(Vec3::new(0.3, 1.8, 0.0), 0.26, 1, [0.98, 0.80, 0.70]);
    mb.add_icosphere(Vec3::new(0.42, 1.68, 0.0), 0.2, 0, WHITE);
    mb.add_cylinder(Vec3::new(0.3, 1.95, 0.0), 0.24, 0.0, 0.4, 6, RED);
    mb.add_icosphere(Vec3::new(-0.75, 1.5, 0.0), 0.55, 1, [0.50, 0.34, 0.18]);
    for k in 0..3 {
        let x = 3.2 + k as f32 * 2.1;
        let y = 0.5 + k as f32 * 0.25;
        mb.add_box(Vec3::new(x, y, 0.0), Vec3::new(1.1, 0.5, 0.42), [0.52, 0.34, 0.18]);
        mb.add_box(
            Vec3::new(x + 0.6, y + 0.45, 0.0),
            Vec3::new(0.3, 0.5, 0.3),
            [0.52, 0.34, 0.18],
        );
        mb.add_box(
            Vec3::new(x + 0.85, y + 0.62, 0.0),
            Vec3::new(0.3, 0.2, 0.24),
            [0.60, 0.42, 0.24],
        );
        for (dx, dz) in [(-0.4_f32, -0.14_f32), (0.4, 0.14)] {
            mb.add_box(
                Vec3::new(x + dx, y - 0.5, dz),
                Vec3::new(0.12, 0.6, 0.12),
                [0.36, 0.22, 0.12],
            );
        }
        for z in [-0.12_f32, 0.12] {
            mb.add_box(
                Vec3::new(x + 0.6, y + 0.95, z),
                Vec3::new(0.06, 0.5, 0.06),
                [0.84, 0.78, 0.64],
            );
        }
        mb.add_box(Vec3::new(x - 1.0, y - 0.05, 0.0), Vec3::new(1.0, 0.04, 0.04), GOLD);
        if k == 2 {
            mb.add_icosphere(Vec3::new(x + 1.02, y + 0.62, 0.0), 0.11, 0, [1.0, 0.2, 0.15]);
        }
    }
    mb.build()
}

/// Krampus on his rocket sled, flying toward +X with one claw out for the pot. Origin at the
/// middle of the sled.
pub fn build_krampus() -> MeshData {
    const HIDE: [f32; 3] = [0.20, 0.13, 0.16];
    const HIDE_DARK: [f32; 3] = [0.11, 0.07, 0.10];
    const HORN: [f32; 3] = [0.86, 0.80, 0.62];
    const IRON: [f32; 3] = [0.30, 0.32, 0.38];
    const EMBER: [f32; 3] = [1.0, 0.36, 0.10];
    const EYE: [f32; 3] = [1.0, 0.92, 0.20];
    let mut mb = MeshBuilder::new();
    // The sled: a black iron plank on runners with a fat rocket strapped underneath.
    mb.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(3.2, 0.16, 1.1), HIDE_DARK);
    for z in [-0.5_f32, 0.5] {
        mb.add_box(Vec3::new(0.2, -0.42, z), Vec3::new(3.6, 0.09, 0.09), IRON);
        mb.add_box(Vec3::new(1.9, -0.22, z), Vec3::new(0.09, 0.42, 0.09), IRON);
        mb.add_box(Vec3::new(-1.1, -0.22, z), Vec3::new(0.09, 0.42, 0.09), IRON);
    }
    let rocket = Mat4::from_translation(Vec3::new(-1.7, -0.2, 0.0)) * Mat4::from_rotation_z(-TAU / 4.0);
    mb.add_cylinder_transformed(rocket, 0.30, 0.30, 2.2, 7, RED);
    mb.add_cylinder_transformed(rocket * Mat4::from_translation(Vec3::Y * 2.2), 0.30, 0.0, 0.55, 7, GOLD);
    mb.add_cylinder_transformed(
        rocket * Mat4::from_translation(Vec3::Y * -0.3),
        0.42,
        0.26,
        0.3,
        7,
        IRON,
    );
    mb.add_icosphere(Vec3::new(-2.2, -0.2, 0.0), 0.34, 0, EMBER);
    // Hunched shaggy body leaning into the wind, and the loot sack behind him.
    mb.add_icosphere(Vec3::new(-1.0, 0.75, 0.0), 0.62, 1, [0.44, 0.28, 0.14]);
    mb.add_box(Vec3::new(-1.0, 1.32, 0.0), Vec3::new(0.3, 0.18, 0.3), GOLD);
    mb.add_icosphere(Vec3::new(0.1, 0.72, 0.0), 0.66, 1, HIDE);
    mb.add_icosphere(Vec3::new(0.55, 1.22, 0.0), 0.5, 1, HIDE_DARK);
    // Goat head: long muzzle, red tongue, burning eyes.
    mb.add_icosphere(Vec3::new(1.15, 1.62, 0.0), 0.40, 1, HIDE);
    mb.add_box(Vec3::new(1.55, 1.48, 0.0), Vec3::new(0.5, 0.26, 0.34), HIDE_DARK);
    mb.add_box(Vec3::new(1.72, 1.30, 0.0), Vec3::new(0.34, 0.07, 0.16), RED);
    for z in [-0.2_f32, 0.2] {
        mb.add_icosphere(Vec3::new(1.36, 1.72, z), 0.09, 0, EYE);
        mb.add_box(Vec3::new(1.66, 1.36, z * 0.7), Vec3::new(0.06, 0.12, 0.05), WHITE);
        // Great swept-back horns in two segments.
        let root = Mat4::from_translation(Vec3::new(1.0, 1.9, z))
            * Mat4::from_rotation_x(z.signum() * 0.35)
            * Mat4::from_rotation_z(0.7);
        mb.add_cylinder_transformed(root, 0.13, 0.09, 0.6, 5, HORN);
        let curl = root * Mat4::from_translation(Vec3::Y * 0.6) * Mat4::from_rotation_z(0.9);
        mb.add_cylinder_transformed(curl, 0.09, 0.0, 0.6, 5, HORN);
    }
    // One arm stretched out in front, claws open.
    let arm = Mat4::from_translation(Vec3::new(0.7, 1.05, 0.42)) * Mat4::from_rotation_z(-0.12);
    mb.add_box_transformed(
        arm * Mat4::from_translation(Vec3::X * 0.75),
        Vec3::new(1.5, 0.2, 0.2),
        HIDE,
    );
    let paw = arm.transform_point3(Vec3::new(1.6, 0.0, 0.0));
    mb.add_icosphere(paw, 0.2, 0, HIDE_DARK);
    for dy in [-0.14_f32, 0.0, 0.14] {
        mb.add_box(paw + Vec3::new(0.26, dy, 0.0), Vec3::new(0.26, 0.05, 0.05), HORN);
    }
    // A birch switch held high in the other hand, and a chain trailing behind.
    let switch = Mat4::from_translation(Vec3::new(0.2, 1.3, -0.45)) * Mat4::from_rotation_z(0.5);
    mb.add_box_transformed(
        switch * Mat4::from_translation(Vec3::Y * 0.6),
        Vec3::new(0.07, 1.3, 0.07),
        [0.62, 0.48, 0.30],
    );
    for k in 0..4 {
        mb.add_box(
            Vec3::new(-0.6 - k as f32 * 0.32, 0.2 - (k as f32 * 0.9).sin() * 0.08, 0.5),
            Vec3::new(0.22, 0.1, 0.06),
            IRON,
        );
    }
    mb.build()
}

/// A small fish swimming toward +X.
pub fn build_fish(body: [f32; 3]) -> MeshData {
    let mut mb = MeshBuilder::new();
    let m = Mat4::from_scale(Vec3::new(1.0, 0.55, 0.32));
    let mut sphere = MeshBuilder::new();
    sphere.add_icosphere(Vec3::ZERO, 0.5, 0, body);
    mb.add_mesh(&sphere.build(), m);
    mb.push_triangle(
        Vec3::new(-0.4, 0.0, 0.0),
        Vec3::new(-0.8, -0.3, 0.0),
        Vec3::new(-0.8, 0.3, 0.0),
        body,
    );
    mb.push_triangle(
        Vec3::new(-0.4, 0.0, 0.0),
        Vec3::new(-0.8, 0.3, 0.0),
        Vec3::new(-0.8, -0.3, 0.0),
        body,
    );
    mb.add_box(Vec3::new(0.3, 0.06, 0.15), Vec3::splat(0.07), INK);
    mb.build()
}

pub fn build_bubble() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.12, 0, [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.16), [1.0, 1.0, 1.0]);
    mb.build()
}

/// Unit-length (`x in [0, 1]`) faceted Star Rail beam segment, tinted per altitude tier
/// and pulsed gold along the final-32% Super Lip launch zone.
pub fn build_rail_segment() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Main prismatic rail core.
    mb.add_box(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.04, 0.24, 0.32), [0.92, 0.96, 1.0]);
    // Bright gleaming top grind edge.
    mb.add_box(Vec3::new(0.5, 0.14, 0.0), Vec3::new(1.06, 0.09, 0.22), [1.0, 1.0, 1.0]);
    // Faceted ice-crystal underside keel for silhouette depth.
    mb.add_box(
        Vec3::new(0.5, -0.15, 0.0),
        Vec3::new(1.00, 0.10, 0.16),
        [0.76, 0.86, 1.0],
    );
    mb.build()
}

/// Faceted 3D star crystal for Star Rail anchor posts, mid-nodes, and the golden lip beacon.
pub fn build_star_crystal() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.34, 0, [1.0, 1.0, 1.0]);
    // Vertical + horizontal + diagonal star spikes.
    for rot in [
        Mat4::IDENTITY,
        Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4),
        Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4),
    ] {
        mb.add_cylinder_transformed(rot, 0.14, 0.0, 0.78, 4, [1.0, 0.98, 0.92]);
        mb.add_cylinder_transformed(
            rot * Mat4::from_rotation_z(std::f32::consts::PI),
            0.14,
            0.0,
            0.78,
            4,
            [0.92, 0.96, 1.0],
        );
    }
    mb.build()
}

/// Crisp 4-corner targeting reticle in the XY plane (unit radius) for Star Rail lock-on
/// and Water Skim surface targeting.
pub fn build_reticle() -> MeshData {
    let mut mb = MeshBuilder::new();
    let r = 1.0_f32;
    let arm = 0.42_f32;
    let thick = 0.16_f32;
    for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        mb.add_box(
            Vec3::new(sx * (r - arm * 0.5), sy * r, 0.0),
            Vec3::new(arm, thick, 0.08),
            [1.0, 1.0, 1.0],
        );
        mb.add_box(
            Vec3::new(sx * r, sy * (r - arm * 0.5), 0.0),
            Vec3::new(thick, arm, 0.08),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

/// Thin ring in the XY plane, unit radius, for splash ripples, skim rings, and air halos.
pub fn build_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 20;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        let (p0, p1) = (Vec3::new(a0.cos(), a0.sin(), 0.0), Vec3::new(a1.cos(), a1.sin(), 0.0));
        mb.push_quad(p0 * 0.88, p1 * 0.88, p1, p0, [1.0, 1.0, 1.0]);
    }
    mb.build()
}
