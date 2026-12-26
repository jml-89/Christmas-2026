use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use engine::sim::Rng;
use glam::{Mat4, Vec3};

use crate::sim::{DECK_HALF, DECK_Y, GiftKind};

const SNOW: [f32; 3] = [0.90, 0.94, 1.0];
const SNOW_SHADE: [f32; 3] = [0.74, 0.82, 0.96];
const RED: [f32; 3] = [0.82, 0.12, 0.16];
const GOLD: [f32; 3] = [0.98, 0.78, 0.26];
const WHITE: [f32; 3] = [0.97, 0.97, 0.98];
const PINE: [f32; 3] = [0.10, 0.36, 0.24];
const BARK: [f32; 3] = [0.36, 0.24, 0.16];

pub const GIFT_DEPTH: f32 = 1.1;

fn squashed_sphere(mb: &mut MeshBuilder, center: Vec3, scale: Vec3, color: [f32; 3]) {
    let mut s = MeshBuilder::new();
    s.add_icosphere(Vec3::ZERO, 1.0, 1, color);
    mb.add_mesh(&s.build(), Mat4::from_translation(center) * Mat4::from_scale(scale));
}

fn pine(mb: &mut MeshBuilder, base: Vec3, height: f32) {
    mb.add_cylinder(base, 0.18, 0.14, height * 0.25, 6, BARK);
    for i in 0..3 {
        let f = i as f32 / 3.0;
        let y = base.y + height * (0.2 + f * 0.27);
        let r = height * (0.34 - f * 0.09);
        mb.add_cylinder(Vec3::new(base.x, y, base.z), r, 0.0, height * 0.42, 7, PINE);
        mb.add_cylinder(
            Vec3::new(base.x, y + height * 0.28, base.z),
            r * 0.42,
            0.0,
            height * 0.14,
            7,
            SNOW,
        );
    }
}

fn candy_pole(mb: &mut MeshBuilder, transform: Mat4, radius: f32, length: f32, bands: u32) {
    let band = length / bands as f32;
    for i in 0..bands {
        let col = if i % 2 == 0 { RED } else { WHITE };
        mb.add_cylinder_transformed(
            transform * Mat4::from_translation(Vec3::new(0.0, band * i as f32, 0.0)),
            radius,
            radius,
            band,
            8,
            col,
        );
    }
}

fn reindeer(mb: &mut MeshBuilder, at: Vec3, red_nose: bool) {
    let fur = [0.52, 0.36, 0.22];
    let dark = [0.30, 0.20, 0.13];
    let t = Mat4::from_translation(at);
    mb.add_box_transformed(
        t * Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
        Vec3::new(1.2, 0.55, 0.5),
        fur,
    );
    for (x, z) in [(-0.45, -0.17), (-0.45, 0.17), (0.45, -0.17), (0.45, 0.17)] {
        mb.add_box_transformed(
            t * Mat4::from_translation(Vec3::new(x, 0.38, z)),
            Vec3::new(0.14, 0.76, 0.14),
            dark,
        );
    }
    mb.add_box_transformed(
        t * Mat4::from_translation(Vec3::new(0.62, 1.38, 0.0)) * Mat4::from_rotation_z(-0.5),
        Vec3::new(0.26, 0.6, 0.28),
        fur,
    );
    mb.add_box_transformed(
        t * Mat4::from_translation(Vec3::new(0.92, 1.66, 0.0)),
        Vec3::new(0.5, 0.3, 0.32),
        fur,
    );
    let nose = if red_nose {
        [1.0, 0.12, 0.10]
    } else {
        [0.12, 0.10, 0.10]
    };
    mb.add_icosphere(at + Vec3::new(1.2, 1.64, 0.0), 0.09, 0, nose);
    for z in [-0.12_f32, 0.12] {
        mb.add_box_transformed(
            t * Mat4::from_translation(Vec3::new(0.82, 2.0, z)) * Mat4::from_rotation_x(z * 3.0),
            Vec3::new(0.06, 0.42, 0.06),
            [0.80, 0.72, 0.56],
        );
        mb.add_box_transformed(
            t * Mat4::from_translation(Vec3::new(0.94, 2.08, z * 1.8)) * Mat4::from_rotation_z(-0.9),
            Vec3::new(0.05, 0.26, 0.05),
            [0.80, 0.72, 0.56],
        );
    }
    mb.add_box_transformed(
        t * Mat4::from_translation(Vec3::new(-0.66, 1.16, 0.0)),
        Vec3::new(0.14, 0.2, 0.16),
        WHITE,
    );
    // Harness
    mb.add_box_transformed(
        t * Mat4::from_translation(Vec3::new(0.2, 1.0, 0.0)),
        Vec3::new(0.12, 0.6, 0.54),
        RED,
    );
    mb.add_icosphere(at + Vec3::new(0.2, 0.68, 0.0), 0.07, 0, GOLD);
}

/// Static snowy loading yard behind and around the sleigh.
pub fn build_world() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(0x51E1_6400);

    mb.add_box(Vec3::new(0.0, -0.5, -8.0), Vec3::new(160.0, 1.0, 70.0), SNOW);
    // Rolling drifts
    for (x, z, sx, sy) in [
        (-14.0, -9.0, 9.0, 1.6),
        (13.0, -11.0, 11.0, 2.2),
        (0.0, -16.0, 14.0, 2.6),
        (-26.0, -18.0, 12.0, 4.0),
        (27.0, -20.0, 13.0, 4.6),
        (-6.0, 5.5, 5.0, 0.5),
        (7.0, 6.5, 6.0, 0.45),
    ] {
        squashed_sphere(&mut mb, Vec3::new(x, -0.2, z), Vec3::new(sx, sy, sx * 0.55), SNOW_SHADE);
    }
    // The mound the runners sit in
    squashed_sphere(&mut mb, Vec3::new(0.0, -0.1, 0.0), Vec3::new(4.2, 0.34, 2.0), SNOW);

    for _ in 0..26 {
        let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
        let x = side * rng.range_f32(6.5, 30.0);
        let z = rng.range_f32(-22.0, -4.0);
        pine(&mut mb, Vec3::new(x, 0.0, z), rng.range_f32(3.0, 6.5));
    }
    for x in [-3.5_f32, 2.0, 4.8] {
        pine(&mut mb, Vec3::new(x, 0.6, -15.0), 5.0);
    }

    // Santa's workshop tucked in behind
    let wx = -9.0;
    let wz = -7.5;
    mb.add_box(Vec3::new(wx, 1.6, wz), Vec3::new(6.0, 3.2, 4.0), [0.58, 0.26, 0.20]);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx - 1.6, 3.9, wz)) * Mat4::from_rotation_z(0.6),
        Vec3::new(4.2, 0.4, 4.6),
        SNOW,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx + 1.6, 3.9, wz)) * Mat4::from_rotation_z(-0.6),
        Vec3::new(4.2, 0.4, 4.6),
        SNOW,
    );
    mb.add_box(Vec3::new(wx, 3.6, wz), Vec3::new(4.6, 1.2, 3.9), [0.58, 0.26, 0.20]);
    mb.add_box(
        Vec3::new(wx + 1.4, 5.2, wz),
        Vec3::new(0.8, 1.6, 0.8),
        [0.42, 0.20, 0.18],
    );
    mb.add_box(Vec3::new(wx + 1.4, 6.05, wz), Vec3::new(1.0, 0.2, 1.0), SNOW);
    mb.add_box(
        Vec3::new(wx, 1.0, wz + 2.02),
        Vec3::new(1.1, 2.0, 0.1),
        [0.22, 0.42, 0.30],
    );

    // Candy-cane fence posts and a stockpile of waiting parcels
    for i in 0..9 {
        let x = -12.0 + i as f32 * 3.0;
        if x.abs() < 4.0 {
            continue;
        }
        candy_pole(&mut mb, Mat4::from_translation(Vec3::new(x, 0.0, -3.2)), 0.1, 1.3, 5);
        mb.add_icosphere(Vec3::new(x, 1.42, -3.2), 0.16, 0, GOLD);
    }
    let pile = [
        (7.2, 0.45, -2.2, 0.9, RED),
        (8.3, 0.35, -2.0, 0.7, [0.18, 0.56, 0.86]),
        (7.7, 1.2, -2.2, 0.6, [0.26, 0.74, 0.42]),
        (9.2, 0.5, -2.6, 1.0, [0.95, 0.78, 0.26]),
    ];
    for (x, y, z, s, col) in pile {
        mb.add_box(Vec3::new(x, y, z), Vec3::splat(s), col);
        mb.add_box(Vec3::new(x, y, z), Vec3::new(s * 0.18, s * 1.02, s * 1.02), WHITE);
    }

    // The patient reindeer team, hitched ahead of the sleigh
    reindeer(&mut mb, Vec3::new(DECK_HALF + 2.6, 0.0, -0.5), false);
    reindeer(&mut mb, Vec3::new(DECK_HALF + 4.6, 0.0, 0.3), true);

    mb.build()
}

/// Emissive stars and moon far behind the yard.
pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(0xA57A_1224);
    for _ in 0..240 {
        let x = rng.range_f32(-70.0, 70.0);
        let y = rng.range_f32(3.0, 95.0);
        let s = rng.range_f32(0.08, 0.26);
        let warm = rng.next_f32();
        mb.add_box(
            Vec3::new(x, y, -42.0),
            Vec3::splat(s),
            [1.0, 0.94 + 0.06 * warm, 0.80 + 0.2 * warm],
        );
    }
    mb.add_icosphere(Vec3::new(-17.0, 17.0, -41.0), 2.6, 2, [1.0, 0.97, 0.84]);
    mb.build()
}

/// Sleigh with its origin at the deck-top pivot.
pub fn build_sleigh() -> MeshData {
    let mut mb = MeshBuilder::new();
    let depth = 2.0;
    // Cargo bed
    mb.add_box(Vec3::new(0.0, -0.13, 0.0), Vec3::new(DECK_HALF * 2.0, 0.26, depth), RED);
    mb.add_box(
        Vec3::new(0.0, -0.06, 0.0),
        Vec3::new(DECK_HALF * 2.0 + 0.1, 0.07, depth + 0.1),
        GOLD,
    );
    mb.add_box(
        Vec3::new(0.0, -0.42, 0.0),
        Vec3::new(DECK_HALF * 1.7, 0.36, depth * 0.86),
        [0.60, 0.08, 0.12],
    );
    // Curled prow and tail (below deck level so they never block a gift)
    for (sx, len) in [(1.0_f32, 0.9_f32), (-1.0, 0.6)] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(sx * (DECK_HALF + 0.22), -0.36, 0.0)) * Mat4::from_rotation_z(sx * 0.9),
            Vec3::new(len, 0.2, depth * 0.86),
            RED,
        );
        mb.add_icosphere(Vec3::new(sx * (DECK_HALF + 0.42), -0.12, 0.0), 0.17, 1, GOLD);
    }
    // Runners
    let runner_y = -DECK_Y + 0.16;
    for z in [-0.78_f32, 0.78] {
        mb.add_box(
            Vec3::new(0.0, runner_y, z),
            Vec3::new(DECK_HALF * 2.2, 0.12, 0.14),
            GOLD,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(DECK_HALF * 1.1 + 0.3, runner_y + 0.28, z)) * Mat4::from_rotation_z(0.85),
            Vec3::new(0.9, 0.12, 0.14),
            GOLD,
        );
        for x in [-1.6_f32, 0.0, 1.6] {
            mb.add_cylinder(
                Vec3::new(x, runner_y, z),
                0.06,
                0.06,
                -runner_y - 0.5,
                6,
                [0.72, 0.56, 0.2],
            );
        }
    }
    // Suspension springs (purely decorative)
    for x in [-1.9_f32, 1.9] {
        for k in 0..4 {
            mb.add_cylinder(
                Vec3::new(x, runner_y + 0.14 + k as f32 * 0.13, 0.0),
                0.2,
                0.2,
                0.05,
                8,
                [0.72, 0.74, 0.80],
            );
        }
    }
    mb.build()
}

fn ribbon_box(mb: &mut MeshBuilder, w: f32, h: f32, body: [f32; 3], ribbon: [f32; 3]) {
    let d = GIFT_DEPTH;
    mb.add_box(Vec3::ZERO, Vec3::new(w, h, d), body);
    mb.add_box(Vec3::ZERO, Vec3::new(w.min(h) * 0.2, h + 0.03, d + 0.03), ribbon);
    mb.add_box(Vec3::ZERO, Vec3::new(w + 0.03, h + 0.03, d * 0.18), ribbon);
    for s in [-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(s * 0.13, h * 0.5 + 0.08, 0.0)) * Mat4::from_rotation_z(s * 0.6),
            Vec3::new(0.26, 0.12, 0.16),
            ribbon,
        );
    }
}

/// Gift mesh centred on its bounding box centre, sized to match its physics spec.
pub fn build_gift(kind: GiftKind) -> MeshData {
    let mut mb = MeshBuilder::new();
    let spec = kind.spec();
    let (w, h, d) = (spec.w, spec.h, GIFT_DEPTH);
    match kind {
        GiftKind::Present => ribbon_box(&mut mb, w, h, [0.86, 0.14, 0.20], GOLD),
        GiftKind::LongBox => ribbon_box(&mut mb, w, h, [0.16, 0.62, 0.36], [0.97, 0.94, 0.86]),
        GiftKind::TallBox => ribbon_box(&mut mb, w, h, [0.20, 0.44, 0.88], [0.98, 0.56, 0.72]),
        GiftKind::Fruitcake => {
            mb.add_box(
                Vec3::new(0.0, -0.04, 0.0),
                Vec3::new(w, h - 0.08, d * 0.8),
                [0.42, 0.24, 0.12],
            );
            mb.add_box(
                Vec3::new(0.0, h * 0.5 - 0.06, 0.0),
                Vec3::new(w * 0.96, 0.12, d * 0.76),
                [0.98, 0.96, 0.9],
            );
            let dots = [[0.9, 0.12, 0.2], [0.2, 0.7, 0.3], [1.0, 0.76, 0.2]];
            for i in 0..7 {
                let x = -w * 0.4 + w * 0.8 * (i as f32 / 6.0);
                let y = if i % 2 == 0 { 0.06 } else { -0.12 };
                mb.add_box(Vec3::new(x, y, d * 0.4), Vec3::splat(0.1), dots[i % 3]);
                mb.add_icosphere(
                    Vec3::new(x, h * 0.5 + 0.02, (i as f32 * 1.7).sin() * 0.25),
                    0.07,
                    0,
                    dots[(i + 1) % 3],
                );
            }
        }
        GiftKind::Snowman => {
            let base_r = w * 0.5;
            let head_r = 0.3;
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + base_r * 0.94, 0.0), base_r, 1, SNOW);
            mb.add_icosphere(Vec3::new(0.0, 0.22, 0.0), head_r, 1, WHITE);
            mb.add_cylinder(Vec3::new(0.0, 0.42, 0.0), 0.3, 0.3, 0.05, 8, [0.1, 0.1, 0.12]);
            mb.add_cylinder(Vec3::new(0.0, 0.45, 0.0), 0.2, 0.2, 0.22, 8, [0.1, 0.1, 0.12]);
            mb.add_cylinder(Vec3::new(0.0, 0.47, 0.0), 0.21, 0.21, 0.06, 8, RED);
            mb.add_cylinder_transformed(
                Mat4::from_translation(Vec3::new(0.0, 0.22, head_r * 0.9)) * Mat4::from_rotation_x(FRAC_PI_2),
                0.06,
                0.0,
                0.26,
                6,
                [1.0, 0.5, 0.1],
            );
            for s in [-1.0_f32, 1.0] {
                mb.add_box(
                    Vec3::new(s * 0.11, 0.3, head_r * 0.88),
                    Vec3::splat(0.06),
                    [0.08, 0.08, 0.1],
                );
            }
            mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.3, 0.33, 0.1, 8, [0.2, 0.62, 0.4]);
            for i in 0..2 {
                mb.add_box(
                    Vec3::new(0.0, -0.18 - i as f32 * 0.2, base_r * 0.93),
                    Vec3::splat(0.07),
                    [0.08, 0.08, 0.1],
                );
            }
        }
        GiftKind::IceBlock => {
            mb.add_box(Vec3::ZERO, Vec3::new(w, h, d), [0.62, 0.86, 1.0]);
            mb.add_box(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(w * 0.6, h * 0.6, d + 0.02),
                [0.80, 0.95, 1.0],
            );
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(-w * 0.2, h * 0.12, d * 0.5 + 0.02)) * Mat4::from_rotation_z(0.7),
                Vec3::new(0.34, 0.05, 0.02),
                WHITE,
            );
            mb.add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w * 0.9, 0.05, d * 0.9), WHITE);
        }
        GiftKind::Crate => {
            let wood = [0.72, 0.52, 0.30];
            let plank = [0.52, 0.34, 0.18];
            mb.add_box(Vec3::ZERO, Vec3::new(w, h, d), wood);
            for sx in [-1.0_f32, 1.0] {
                mb.add_box(
                    Vec3::new(sx * (w * 0.5 - 0.07), 0.0, 0.0),
                    Vec3::new(0.14, h + 0.04, d + 0.04),
                    plank,
                );
            }
            for sy in [-1.0_f32, 1.0] {
                mb.add_box(
                    Vec3::new(0.0, sy * (h * 0.5 - 0.07), 0.0),
                    Vec3::new(w + 0.04, 0.14, d + 0.04),
                    plank,
                );
            }
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(0.0, 0.0, d * 0.5 + 0.01)) * Mat4::from_rotation_z(0.62),
                Vec3::new(w * 1.05, 0.13, 0.03),
                plank,
            );
            mb.add_box(Vec3::new(0.0, 0.0, d * 0.5 + 0.03), Vec3::new(0.5, 0.3, 0.02), RED);
        }
        GiftKind::Sack => {
            let cloth = [0.62, 0.14, 0.16];
            squashed_sphere(
                &mut mb,
                Vec3::new(0.0, -h * 0.08, 0.0),
                Vec3::new(w * 0.5, h * 0.42, d * 0.5),
                cloth,
            );
            mb.add_box(
                Vec3::new(0.0, -h * 0.5 + 0.09, 0.0),
                Vec3::new(w * 0.8, 0.18, d * 0.8),
                cloth,
            );
            mb.add_cylinder(Vec3::new(0.0, h * 0.36, 0.0), 0.16, 0.24, 0.2, 8, [0.74, 0.2, 0.2]);
            mb.add_cylinder(Vec3::new(0.0, h * 0.30, 0.0), 0.19, 0.19, 0.07, 8, GOLD);
            mb.add_box(
                Vec3::new(0.0, -h * 0.1, d * 0.5 - 0.02),
                Vec3::new(0.34, 0.3, 0.06),
                WHITE,
            );
        }
    }
    mb.build()
}

/// Candy-cane crane hook; origin where the gift attaches, cane curling up to the cable.
pub fn build_hook() -> MeshData {
    let mut mb = MeshBuilder::new();
    candy_pole(&mut mb, Mat4::from_translation(Vec3::new(0.0, 0.0, 0.0)), 0.07, 0.7, 6);
    let r = 0.2;
    let n = 7;
    for i in 0..n {
        let a0 = PI * (i as f32 / n as f32);
        let p = Vec3::new(-r + r * a0.cos(), 0.7 + r * a0.sin(), 0.0);
        let seg = PI * r / n as f32;
        mb.add_cylinder_transformed(
            Mat4::from_translation(p) * Mat4::from_rotation_z(a0),
            0.07,
            0.07,
            seg * 1.15,
            8,
            if i % 2 == 0 { WHITE } else { RED },
        );
    }
    mb.add_box(Vec3::new(0.0, -0.12, 0.0), Vec3::new(0.3, 0.1, 0.3), GOLD);
    mb.build()
}

/// Unit cable segment from y = 0 up to y = 1.
pub fn build_cable() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.05, 1.0, 0.05), [0.75, 0.78, 0.84]);
    mb.build()
}

/// Gantry trolley that rides along with the hook at the top of the cable.
pub fn build_trolley() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.9, 0.36, 0.7), [0.20, 0.50, 0.34]);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(1.0, 0.08, 0.8), GOLD);
    for x in [-0.3_f32, 0.3] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(x, 0.32, -0.42)) * Mat4::from_rotation_x(FRAC_PI_2),
            0.16,
            0.16,
            0.84,
            8,
            [0.16, 0.16, 0.2],
        );
    }
    mb.build()
}

/// Candy-striped gantry rail, centred, spanning 1 unit in x (scaled at draw time).
pub fn build_rail() -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 16;
    for i in 0..n {
        let x = -0.5 + (i as f32 + 0.5) / n as f32;
        mb.add_box(
            Vec3::new(x, 0.0, 0.0),
            Vec3::new(1.0 / n as f32, 0.22, 0.22),
            if i % 2 == 0 { RED } else { WHITE },
        );
    }
    mb.build()
}

pub struct GuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub target_outer: MeshData,
    pub target_inner: MeshData,
}

/// Dark-rimmed drop-line dashes and a landing marker.
pub fn build_guides() -> GuideMeshes {
    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(
        Vec3::new(0.0, 0.0, -0.04),
        Vec3::new(1.0, 0.18, 0.04),
        [0.02, 0.03, 0.08],
    );
    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::ZERO, Vec3::new(0.86, 0.09, 0.06), [1.0, 1.0, 1.0]);

    let ring = |mb: &mut MeshBuilder, r: f32, w: f32, z: f32, col: [f32; 3]| {
        let n = 12;
        for i in 0..n {
            let a = (i as f32 / n as f32) * TAU;
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(a.cos() * r, a.sin() * r, z)) * Mat4::from_rotation_z(a + FRAC_PI_2),
                Vec3::new(r * 0.56, w, 0.05),
                col,
            );
        }
    };
    let mut target_outer = MeshBuilder::new();
    ring(&mut target_outer, 0.32, 0.18, -0.04, [0.02, 0.03, 0.08]);
    let mut target_inner = MeshBuilder::new();
    ring(&mut target_inner, 0.32, 0.09, 0.0, [1.0, 1.0, 1.0]);
    target_inner.add_box(Vec3::ZERO, Vec3::new(0.12, 0.12, 0.06), [1.0, 1.0, 1.0]);

    GuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        target_outer: target_outer.build(),
        target_inner: target_inner.build(),
    }
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.07), [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.13), [1.0, 1.0, 1.0]);
    mb.build()
}
