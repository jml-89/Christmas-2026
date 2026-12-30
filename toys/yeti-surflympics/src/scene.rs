//! Meshes for Yeti Surflympics: the yeti and its board, the polar night around them, and the
//! wave itself, which is skinned afresh every frame from [`crate::shape`] cross-sections.

use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec2, Vec3};

use crate::shape;
use crate::sim::{SectionKind, SurfSim};

pub const STAR_SPAN: f32 = 150.0;
pub const AURORA_PERIOD: f32 = 140.0;
pub const BERG_PERIOD: f32 = 260.0;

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

/// Lip colours by section: what the wave ahead is good for, readable from a long way off.
pub const LIP_WALL: [f32; 3] = [0.86, 0.97, 1.0];
pub const LIP_BOWL: [f32; 3] = [1.0, 0.80, 0.26];
pub const LIP_BARREL: [f32; 3] = [0.74, 0.50, 1.0];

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

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.16), [1.0, 1.0, 1.0]);
    mb.build()
}

/// The polar night as a painted wall behind the wave: horizon glow fading up to space.
/// Faces the shore; spans `x` in -1..1 and `y` in 0..1 for the caller to scale.
pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    let stops: [(f32, [f32; 3]); 6] = [
        (0.0, [0.26, 0.44, 0.64]),
        (0.05, [0.16, 0.30, 0.56]),
        (0.16, [0.09, 0.17, 0.42]),
        (0.36, [0.05, 0.09, 0.28]),
        (0.65, [0.02, 0.04, 0.15]),
        (1.0, [0.01, 0.015, 0.06]),
    ];
    for w in stops.windows(2) {
        let n = 6;
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let (a, b) = (w[0].0 + (w[1].0 - w[0].0) * t0, w[0].0 + (w[1].0 - w[0].0) * t1);
            let col = mix(w[0].1, w[1].1, (t0 + t1) * 0.5);
            mb.push_quad(
                Vec3::new(-1.0, a, 0.0),
                Vec3::new(1.0, a, 0.0),
                Vec3::new(1.0, b, 0.0),
                Vec3::new(-1.0, b, 0.0),
                col,
            );
        }
    }
    mb.build()
}

/// One repeating period of aurora curtains, hung in the XY plane.
pub fn build_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 28;
    let step = AURORA_PERIOD / segs as f32;
    for ribbon in 0..2 {
        let base_y = if ribbon == 0 { 0.0 } else { 20.0 };
        let height = if ribbon == 0 { 26.0 } else { 34.0 };
        let phase = ribbon as f32 * 2.1;
        for i in 0..segs {
            let (x0, x1) = (i as f32 * step, (i + 1) as f32 * step);
            let a0 = (i as f32 / segs as f32) * TAU * 2.0 + phase;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU * 2.0 + phase;
            let (y0, y1) = (base_y + a0.sin() * 6.0, base_y + a1.sin() * 6.0);
            let blend = 0.5 + 0.5 * (a0 * 0.5).sin();
            let col = if ribbon == 0 {
                [0.14 + 0.22 * blend, 0.95 - 0.18 * blend, 0.62 + 0.32 * blend]
            } else {
                [0.42 + 0.38 * blend, 0.36 + 0.45 * (1.0 - blend), 0.98]
            };
            let z = ribbon as f32 * -2.0;
            mb.push_quad(
                Vec3::new(x0, y0, z),
                Vec3::new(x1, y1, z),
                Vec3::new(x1, y1 + height, z),
                Vec3::new(x0, y0 + height, z),
                col,
            );
        }
    }
    mb.build()
}

/// One repeating period of icebergs for the horizon behind the wave; origin at the waterline.
pub fn build_icebergs() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x1CE_BE26);
    for i in 0..6 {
        let x = (i as f32 + 0.5) / 6.0 * BERG_PERIOD + (rng.next() - 0.5) * 16.0;
        let h = 9.0 + rng.next() * 20.0;
        let r = 8.0 + rng.next() * 10.0;
        let z = -rng.next() * 30.0;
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

/// A soft round blob lying in the XZ plane, for the yeti's shadow on the water.
pub fn build_blob() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 10;
    for i in 0..n {
        let (a0, a1) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
        mb.push_triangle(
            Vec3::ZERO,
            Vec3::new(a1.cos(), 0.0, -a1.sin()),
            Vec3::new(a0.cos(), 0.0, -a0.sin()),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

/// The three layers the wave is drawn in.
pub struct WaveMeshes {
    /// Flat water, face, foam and the back of the wave.
    pub water: MeshData,
    /// The lip line, coloured by section and drawn bright enough to read through the haze.
    pub lip: MeshData,
    /// The thrown lip of a barrel: see-through, so the yeti can be watched inside it.
    pub veil: MeshData,
}

/// Metres between the cross-sections the wave is skinned from.
pub const SLICE: f32 = 2.0;
const FACE_SEGS: usize = 9;
const CURL_SEGS: usize = 6;
/// Flats (2 points), the face, then the back of the wave (2 points).
const PROFILE: usize = 2 + FACE_SEGS + 1 + 2;

struct Slice {
    x: f32,
    /// `(z, y)` from far out on the flats, up the face, and down the back.
    pts: [Vec2; PROFILE],
    curl: [Vec2; CURL_SEGS + 1],
    throw: f32,
    foam: f32,
    bowl: f32,
    barrel: f32,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn slice(sim: &SurfSim, x: f32, time: f32) -> Slice {
    let wave = sim.current_wave();
    let gap = x - sim.ride.curl_x;
    let face = sim.face_at(x).max(0.3);
    let foam = 1.0 - smoothstep(-3.5, 0.6, gap);
    // The foam pile sinks away behind the curl.
    let settle = 1.0 - 0.55 * smoothstep(4.0, 45.0, -gap);
    let throw = sim.lip_throw(x);
    let r = shape::radius(face);
    let lip = shape::face_point(face, face);

    let mut pts = [Vec2::ZERO; PROFILE];
    pts[0] = Vec2::new(60.0, 0.0);
    pts[1] = Vec2::new(11.0, 0.0);
    for k in 0..=FACE_SEGS {
        let v = k as f32 / FACE_SEGS as f32;
        let clean = shape::face_point(face, face * v);
        let mut broken = shape::foam_point(face, v);
        let churn = (x * 1.9 + time * 6.0 + v * 9.0).sin() * (x * 0.7 - time * 4.0 + v * 4.0).cos();
        broken.y = (broken.y * settle * (1.0 + 0.22 * churn)).max(0.0);
        pts[2 + k] = clean.lerp(broken, foam);
    }
    let top = pts[2 + FACE_SEGS];
    let back = Vec2::new(lip.x - 2.4 * r - 5.0, 0.0);
    pts[PROFILE - 2] = Vec2::new((top.x + back.x) * 0.5 + 0.4 * r, top.y * 0.42);
    pts[PROFILE - 1] = back;

    let mut curl = [lip; CURL_SEGS + 1];
    if throw > 0.0 {
        for (k, p) in curl.iter_mut().enumerate() {
            *p = shape::curl_point(face, throw, k as f32 / CURL_SEGS as f32);
        }
    }
    Slice {
        x,
        pts,
        curl,
        throw,
        foam,
        bowl: wave.amount(SectionKind::Bowl, x),
        barrel: wave.amount(SectionKind::Barrel, x),
    }
}

fn at(x: f32, p: Vec2) -> Vec3 {
    Vec3::new(x, p.y, p.x)
}

/// Skin the wave between `x0` and `x1` as it stands right now.
pub fn build_wave(sim: &SurfSim, x0: f32, x1: f32, time: f32) -> WaveMeshes {
    const DEEP: [f32; 3] = [0.03, 0.15, 0.30];
    const TROUGH: [f32; 3] = [0.04, 0.24, 0.38];
    const MID: [f32; 3] = [0.07, 0.48, 0.58];
    const HIGH: [f32; 3] = [0.30, 0.82, 0.80];
    const FOAM: [f32; 3] = [0.92, 0.98, 1.0];
    const BACK: [f32; 3] = [0.03, 0.12, 0.26];

    let (mut water, mut lip, mut veil) = (MeshBuilder::new(), MeshBuilder::new(), MeshBuilder::new());
    let first = (x0 / SLICE).floor() as i32;
    let count = ((x1 - x0) / SLICE).ceil() as i32;
    let mut prev = slice(sim, first as f32 * SLICE, time);
    for i in 1..=count {
        let n = first + i;
        let next = slice(sim, n as f32 * SLICE, time);
        let (a, b) = (&prev, &next);
        // Alternate bands a shade apart, so the water visibly streams past.
        let band = if n.rem_euclid(2) == 0 { 1.0 } else { 0.9 };
        let foam = (a.foam + b.foam) * 0.5;
        let (bowl, barrel) = ((a.bowl + b.bowl) * 0.5, (a.barrel + b.barrel) * 0.5);
        for j in 0..PROFILE - 1 {
            let quad = [
                at(a.x, a.pts[j]),
                at(b.x, b.pts[j]),
                at(b.x, b.pts[j + 1]),
                at(a.x, a.pts[j + 1]),
            ];
            let is_lip = j == 2 + FACE_SEGS - 1;
            let base = if j < 2 {
                mix(DEEP, TROUGH, j as f32)
            } else if j >= 2 + FACE_SEGS {
                BACK
            } else {
                let v = (j - 2) as f32 / (FACE_SEGS - 1) as f32;
                let col = if v < 0.5 {
                    mix(TROUGH, MID, v * 2.0)
                } else {
                    mix(MID, HIGH, v * 2.0 - 1.0)
                };
                // Barrels run darker and hollower, bowls a touch brighter.
                let col = mix(col, [0.04, 0.26, 0.46], 0.35 * barrel);
                mix(col, [0.30, 0.74, 0.70], 0.25 * bowl)
            };
            // Foam whitens the broken wave, but not the far flats or the back.
            let whiten = if (1..2 + FACE_SEGS).contains(&j) { foam } else { 0.0 };
            let mut col = mix(base, FOAM, whiten);
            col = [col[0] * band, col[1] * band, col[2] * band];
            if is_lip && foam < 0.5 {
                let section = mix(mix(LIP_WALL, LIP_BOWL, bowl), LIP_BARREL, barrel);
                lip.push_quad(quad[0], quad[1], quad[2], quad[3], section);
            } else {
                water.push_quad(quad[0], quad[1], quad[2], quad[3], col);
            }
        }
        if a.throw > 0.01 || b.throw > 0.01 {
            for k in 0..CURL_SEGS {
                let shade = 1.0 - 0.3 * k as f32 / CURL_SEGS as f32;
                veil.push_quad(
                    at(a.x, a.curl[k]),
                    at(b.x, b.curl[k]),
                    at(b.x, b.curl[k + 1]),
                    at(a.x, a.curl[k + 1]),
                    [0.62 * shade, 0.90 * shade, 1.0 * shade],
                );
            }
        }
        prev = next;
    }
    WaveMeshes {
        water: water.build(),
        lip: lip.build(),
        veil: veil.build(),
    }
}
