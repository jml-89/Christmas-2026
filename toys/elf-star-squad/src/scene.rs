use std::f32::consts::{PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use engine::sim::Rng;
use glam::{Mat4, Quat, Vec3};

use crate::levels::LevelSpec;
use crate::sim::PITCH;

const SNOW_WHITE: [f32; 3] = [0.93, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.74, 0.83, 0.97];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const PINE_DARK: [f32; 3] = [0.07, 0.30, 0.19];
const PINE_MID: [f32; 3] = [0.11, 0.42, 0.26];
const PINE_LIGHT: [f32; 3] = [0.16, 0.50, 0.30];
const GOLD: [f32; 3] = [1.0, 0.80, 0.22];
const SKIN: [f32; 3] = [0.97, 0.79, 0.65];
const BOOT: [f32; 3] = [0.22, 0.13, 0.09];
const CANDY_RED: [f32; 3] = [0.90, 0.14, 0.18];
const WARM_WINDOW: [f32; 3] = [1.0, 0.82, 0.40];

pub const ELF_STYLES: usize = 4;
/// (tunic, hat, cape)
const ELF_PALETTE: [([f32; 3], [f32; 3], [f32; 3]); ELF_STYLES] = [
    ([0.14, 0.62, 0.30], [0.88, 0.14, 0.18], [0.88, 0.14, 0.18]),
    ([0.86, 0.16, 0.20], [0.14, 0.60, 0.30], [0.98, 0.80, 0.24]),
    ([0.20, 0.50, 0.88], [0.96, 0.96, 0.98], [0.88, 0.14, 0.18]),
    ([0.60, 0.30, 0.78], [0.98, 0.80, 0.24], [0.20, 0.82, 0.70]),
];

pub const BULB_COLORS: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.26],
    [1.0, 0.82, 0.22],
    [0.24, 0.95, 0.50],
    [0.38, 0.78, 1.0],
    [1.0, 0.50, 0.90],
];

#[derive(Clone, Copy, Debug)]
pub struct TreeTier {
    pub y: f32,
    pub radius: f32,
    pub height: f32,
}

/// Geometry of the great tree for a level: it stands just behind the elf tower.
#[derive(Clone, Debug)]
pub struct TreeLayout {
    pub z: f32,
    pub apex_y: f32,
    pub tiers: Vec<TreeTier>,
}

impl TreeLayout {
    pub fn new(spec: &LevelSpec) -> Self {
        let apex_y = spec.tower_height as f32 * PITCH + 0.55;
        let base_r = 0.14 * apex_y + 1.0;
        let trunk = 0.8;
        let count = ((apex_y - trunk) / 1.5).ceil().max(3.0) as usize;
        let step = (apex_y - trunk) / count as f32;
        let tiers = (0..count)
            .map(|i| {
                let frac = i as f32 / count as f32;
                TreeTier {
                    y: trunk + step * i as f32,
                    radius: base_r * (1.0 - frac) + 0.28,
                    height: if i + 1 == count { step } else { step * 1.7 },
                }
            })
            .collect();
        Self {
            z: -(base_r + 0.9),
            apex_y,
            tiers,
        }
    }

    /// Where the star belongs.
    pub fn star_pos(&self) -> Vec3 {
        Vec3::new(0.0, self.apex_y + 0.22, self.z)
    }

    /// Fairy-light bulbs strung round the rim of every tier: (position, colour index).
    pub fn bulbs(&self) -> Vec<(Vec3, usize)> {
        let mut out = Vec::new();
        let mut k = 0usize;
        for (ti, tier) in self.tiers.iter().enumerate() {
            let r = tier.radius * 0.90;
            let n = ((r * 3.2).round() as usize).max(3);
            for j in 0..n {
                // Only the camera-facing half of the tree needs lights.
                let a = PI * (j as f32 + 0.5 + 0.35 * (ti % 2) as f32) / n as f32;
                out.push((
                    Vec3::new(a.cos() * r, tier.y + tier.height * 0.10, self.z + a.sin() * r),
                    k % BULB_COLORS.len(),
                ));
                k += 1;
            }
        }
        out
    }
}

fn add_rod(mb: &mut MeshBuilder, a: Vec3, b: Vec3, radius: f32, color: [f32; 3]) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
    mb.add_cylinder_transformed(
        Mat4::from_rotation_translation(rot, a),
        radius,
        radius,
        len,
        5,
        color,
    );
}

fn add_pine(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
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

fn add_cottage(mb: &mut MeshBuilder, c: Vec3, wall: [f32; 3]) {
    let (w, h, d) = (3.2, 2.0, 2.6);
    mb.add_box(c + Vec3::Y * (h * 0.5), Vec3::new(w, h, d), wall);
    let (hw, hd) = (w * 0.5 + 0.25, d * 0.5 + 0.25);
    let apex = c + Vec3::Y * (h + 1.5);
    let e = c + Vec3::Y * (h - 0.05);
    mb.push_quad(
        e + Vec3::new(hw, 0.0, hd),
        e + Vec3::new(hw, 0.0, -hd),
        apex + Vec3::new(0.0, 0.0, -hd),
        apex + Vec3::new(0.0, 0.0, hd),
        SNOW_WHITE,
    );
    mb.push_quad(
        e + Vec3::new(-hw, 0.0, -hd),
        e + Vec3::new(-hw, 0.0, hd),
        apex + Vec3::new(0.0, 0.0, hd),
        apex + Vec3::new(0.0, 0.0, -hd),
        SNOW_BLUE,
    );
    mb.push_triangle(
        e + Vec3::new(-hw, 0.0, hd),
        e + Vec3::new(hw, 0.0, hd),
        apex + Vec3::new(0.0, 0.0, hd),
        wall,
    );
    for x in [-0.8_f32, 0.8] {
        mb.add_box(
            c + Vec3::new(x, 1.1, d * 0.5 + 0.02),
            Vec3::new(0.6, 0.6, 0.06),
            WARM_WINDOW,
        );
    }
    mb.add_box(
        c + Vec3::new(0.9, h + 1.3, 0.0),
        Vec3::new(0.5, 1.2, 0.5),
        [0.55, 0.24, 0.20],
    );
}

pub fn build_world(spec: &LevelSpec) -> MeshData {
    let mut mb = MeshBuilder::new();
    let tree = TreeLayout::new(spec);

    // Snowfield + soft drifts
    mb.add_box(
        Vec3::new(0.0, -0.5, -14.0),
        Vec3::new(160.0, 1.0, 90.0),
        SNOW_WHITE,
    );
    let mut rng = Rng::new(0xE1F_5A0 + spec.tower_height as u64);
    for _ in 0..16 {
        let r = rng.range_f32(1.6, 4.2);
        let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
        let x = side * rng.range_f32(4.5, 24.0);
        let z = rng.range_f32(-22.0, 3.0);
        mb.add_icosphere(Vec3::new(x, -r * 0.72, z), r, 1, SNOW_BLUE);
    }
    // The landing snowbank either side of the tower
    for x in [-3.4_f32, 3.4] {
        mb.add_icosphere(Vec3::new(x, -1.55, 0.2), 1.9, 1, SNOW_WHITE);
    }

    // The great tree
    mb.add_cylinder(Vec3::new(0.0, 0.0, tree.z), 0.5, 0.38, 1.3, 7, WOOD_DARK);
    for (i, t) in tree.tiers.iter().enumerate() {
        let col = match i % 3 {
            0 => PINE_DARK,
            1 => PINE_MID,
            _ => PINE_LIGHT,
        };
        mb.add_cylinder(Vec3::new(0.0, t.y, tree.z), t.radius, 0.0, t.height, 9, col);
        // Snow dusting on the rim of each tier
        mb.add_cylinder(
            Vec3::new(0.0, t.y + t.height * 0.42, tree.z),
            t.radius * 0.60,
            0.0,
            t.height * 0.60,
            9,
            SNOW_WHITE,
        );
    }

    // Background forest and village
    for _ in 0..26 {
        let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
        let x = side * rng.range_f32(tree.z.abs() + 3.0, 34.0);
        let z = rng.range_f32(-30.0, -3.0);
        add_pine(&mut mb, Vec3::new(x, 0.0, z), rng.range_f32(1.0, 2.4));
    }
    add_cottage(&mut mb, Vec3::new(-10.5, 0.0, -9.0), [0.72, 0.30, 0.24]);
    add_cottage(&mut mb, Vec3::new(11.5, 0.0, -11.0), [0.32, 0.50, 0.62]);
    add_cottage(&mut mb, Vec3::new(-19.0, 0.0, -17.0), [0.86, 0.78, 0.60]);

    // Candy-cane lamp posts framing the drop zone
    for x in [-4.6_f32, 4.6] {
        for k in 0..6 {
            let col = if k % 2 == 0 { CANDY_RED } else { SNOW_WHITE };
            mb.add_cylinder(Vec3::new(x, k as f32 * 0.45, -0.8), 0.09, 0.09, 0.45, 6, col);
        }
        mb.add_icosphere(Vec3::new(x, 2.95, -0.8), 0.26, 1, WARM_WINDOW);
        mb.add_cylinder(Vec3::new(x, 3.15, -0.8), 0.3, 0.0, 0.25, 6, SNOW_WHITE);
    }

    mb.build()
}

pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(0x57A2_2026);
    for _ in 0..150 {
        let x = rng.range_f32(-70.0, 70.0);
        let y = rng.range_f32(3.0, 62.0);
        let s = rng.range_f32(0.08, 0.26);
        let col = if rng.next_f32() < 0.25 {
            [1.0, 0.92, 0.70]
        } else {
            [0.86, 0.92, 1.0]
        };
        mb.add_box(Vec3::new(x, y, -55.0), Vec3::splat(s), col);
    }
    mb.add_icosphere(Vec3::new(-17.0, 19.0, -54.0), 3.4, 2, [1.0, 0.97, 0.86]);
    mb.build()
}

pub fn build_bulb() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.13, 0, [1.0, 1.0, 1.0]);
    mb.build()
}

/// A caped hero elf, boots at the origin, arms raised to hold whoever stands on top.
pub fn build_elf(style: usize) -> MeshData {
    let (tunic, hat, cape) = ELF_PALETTE[style % ELF_STYLES];
    let mut mb = MeshBuilder::new();

    for sx in [-1.0_f32, 1.0] {
        mb.add_box(Vec3::new(sx * 0.13, 0.06, 0.04), Vec3::new(0.16, 0.12, 0.28), BOOT);
        mb.add_cylinder(Vec3::new(sx * 0.13, 0.08, 0.2), 0.06, 0.0, 0.14, 5, BOOT);
        mb.add_box(Vec3::new(sx * 0.13, 0.17, 0.0), Vec3::new(0.11, 0.10, 0.12), SNOW_WHITE);
        mb.add_box(Vec3::new(sx * 0.13, 0.27, 0.0), Vec3::new(0.11, 0.10, 0.12), CANDY_RED);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.30, 0.0), 0.27, 0.20, 0.36, 7, tunic);
    mb.add_cylinder(Vec3::new(0.0, 0.40, 0.0), 0.262, 0.248, 0.06, 7, [0.08, 0.08, 0.10]);
    mb.add_box(Vec3::new(0.0, 0.43, 0.25), Vec3::new(0.10, 0.08, 0.04), GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.63, 0.0), 0.23, 0.16, 0.05, 7, SNOW_WHITE);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.0, 0.42, -0.26)) * Mat4::from_rotation_x(0.28),
        Vec3::new(0.44, 0.52, 0.04),
        cape,
    );

    // Head, pointy ears, rosy nose
    mb.add_icosphere(Vec3::new(0.0, 0.81, 0.0), 0.17, 1, SKIN);
    for sx in [-1.0_f32, 1.0] {
        mb.add_cylinder_transformed(
            Mat4::from_translation(Vec3::new(sx * 0.14, 0.81, 0.0))
                * Mat4::from_rotation_z(-sx * 1.15),
            0.05,
            0.0,
            0.17,
            4,
            SKIN,
        );
        mb.add_box(Vec3::new(sx * 0.065, 0.84, 0.155), Vec3::splat(0.035), [0.08, 0.06, 0.08]);
    }
    mb.add_icosphere(Vec3::new(0.0, 0.79, 0.17), 0.038, 0, [0.98, 0.55, 0.50]);

    // Floppy hat, swept back out of the way of the boots above
    mb.add_cylinder(Vec3::new(0.0, 0.90, 0.0), 0.18, 0.17, 0.05, 7, SNOW_WHITE);
    let hat_tf = Mat4::from_translation(Vec3::new(0.0, 0.94, 0.0)) * Mat4::from_rotation_x(-1.2);
    mb.add_cylinder_transformed(hat_tf, 0.15, 0.03, 0.34, 6, hat);
    mb.add_icosphere(hat_tf.transform_point3(Vec3::Y * 0.37), 0.06, 0, SNOW_WHITE);

    // Arms up!
    for sx in [-1.0_f32, 1.0] {
        let tf = Mat4::from_translation(Vec3::new(sx * 0.22, 0.58, 0.0))
            * Mat4::from_rotation_z(-sx * 0.35);
        mb.add_cylinder_transformed(tf, 0.055, 0.05, 0.40, 5, tunic);
        mb.add_icosphere(tf.transform_point3(Vec3::Y * 0.42), 0.068, 0, SNOW_WHITE);
    }
    mb.build()
}

/// Balloon cluster + trapeze bar; origin is the boots of the elf hanging underneath.
pub fn build_balloon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 1.02, 0.0), Vec3::new(0.95, 0.05, 0.05), CANDY_RED);
    let balloons = [
        (Vec3::new(-0.50, 2.45, 0.0), 0.52, CANDY_RED),
        (Vec3::new(0.50, 2.50, 0.0), 0.52, [0.16, 0.66, 0.34]),
        (Vec3::new(0.0, 3.05, 0.12), 0.58, GOLD),
    ];
    for (c, r, col) in balloons {
        mb.add_icosphere(c, r, 1, col);
        let knot = c - Vec3::Y * (r + 0.02);
        mb.add_cylinder(knot - Vec3::Y * 0.1, 0.07, 0.0, 0.12, 4, col);
        let anchor = Vec3::new(c.x.signum() * 0.4 * (c.x.abs() > 0.1) as i32 as f32, 1.04, 0.0);
        add_rod(&mut mb, anchor, knot, 0.012, SNOW_WHITE);
    }
    mb.build()
}

/// Chunky five-point treetop star centred on the origin, facing the camera.
pub fn build_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    let (outer, inner, d) = (0.46, 0.20, 0.07);
    let pts: Vec<Vec3> = (0..10)
        .map(|k| {
            let a = PI * 0.5 + k as f32 * TAU / 10.0;
            let r = if k % 2 == 0 { outer } else { inner };
            Vec3::new(a.cos() * r, a.sin() * r, 0.0)
        })
        .collect();
    let front = Vec3::Z * d;
    for k in 0..10 {
        let (a, b) = (pts[k], pts[(k + 1) % 10]);
        let col = if k % 2 == 0 { GOLD } else { [1.0, 0.90, 0.45] };
        mb.push_triangle(front * 2.4, a + front, b + front, col);
        mb.push_triangle(-front * 2.4, b - front, a - front, col);
        mb.push_quad(a + front, a - front, b - front, b + front, [0.92, 0.66, 0.14]);
    }
    mb.build()
}

/// Flat ring in the XY plane (landing marker), unit radius.
pub fn build_ring(inner: f32, outer: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let n = 18;
    for k in 0..n {
        let a0 = k as f32 * TAU / n as f32;
        let a1 = (k + 1) as f32 * TAU / n as f32;
        let (d0, d1) = (
            Vec3::new(a0.cos(), a0.sin(), 0.0),
            Vec3::new(a1.cos(), a1.sin(), 0.0),
        );
        mb.push_quad(d0 * inner, d0 * outer, d1 * outer, d1 * inner, [1.0, 1.0, 1.0]);
    }
    mb.build()
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.07), [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(0.14, 0.14, 0.03), [1.0, 1.0, 1.0]);
    mb.build()
}
