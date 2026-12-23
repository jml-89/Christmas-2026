use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::sim::{BOMB_RADIUS, CATAPULT_PIVOT, SNOWBALL_RADIUS};

const SNOW_WHITE: [f32; 3] = [0.92, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.76, 0.86, 0.97];
const WOOD_DARK: [f32; 3] = [0.30, 0.18, 0.10];
const WOOD_MID: [f32; 3] = [0.54, 0.34, 0.18];
const GINGER: [f32; 3] = [0.70, 0.42, 0.19];
const GINGER_DARK: [f32; 3] = [0.55, 0.31, 0.13];
const ICING: [f32; 3] = [0.98, 0.96, 0.94];
const ICE_PALE: [f32; 3] = [0.64, 0.90, 1.0];
const ICE_DEEP: [f32; 3] = [0.38, 0.72, 0.94];
const CANDY_RED: [f32; 3] = [0.90, 0.16, 0.22];
const CANDY_WHITE: [f32; 3] = [0.98, 0.98, 0.99];
const PINE_DARK: [f32; 3] = [0.10, 0.36, 0.22];
const PINE_MID: [f32; 3] = [0.15, 0.48, 0.29];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const ROSY: [f32; 3] = [0.94, 0.42, 0.46];
const DARK_BOOT: [f32; 3] = [0.16, 0.11, 0.10];

pub struct SiegeGuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub target_outer: MeshData,
    pub target_inner: MeshData,
}

pub fn build_siege_world() -> MeshData {
    let mut mb = MeshBuilder::new();

    // Expansive snowy meadow floor (`top y = 0.0`)
    mb.add_box(Vec3::new(1.0, -0.25, -4.0), Vec3::new(66.0, 0.50, 44.0), SNOW_WHITE);

    // Subtle frosted cobblestone siege pads under the catapult and the fort!
    mb.add_box(
        Vec3::new(CATAPULT_PIVOT.x, 0.02, 0.0),
        Vec3::new(4.2, 0.05, 3.0),
        [0.74, 0.84, 0.94],
    );
    mb.add_box(
        Vec3::new(9.8, 0.02, 0.0),
        Vec3::new(9.8, 0.05, 3.2),
        [0.78, 0.86, 0.95],
    );

    // Gentle snow mounds in background & sides
    for &(x, z, rb, rt, h) in &[
        (-16.0_f32, -5.5_f32, 5.2_f32, 2.8_f32, 0.95_f32),
        (-3.5, -8.0, 6.2, 3.4, 1.15),
        (11.5, -9.2, 7.0, 3.6, 1.25),
        (20.5, -5.8, 5.8, 3.0, 1.05),
    ] {
        mb.add_cylinder(Vec3::new(x, 0.0, z), rb, rt, h, 7, SNOW_BLUE);
    }

    // Distant twilight mountain peaks behind the battlefield
    for &(x, z, rad, height) in &[
        (-22.0_f32, -23.0_f32, 7.6_f32, 10.5_f32),
        (-12.5, -26.0, 7.2, 12.8),
        (-2.2, -28.0, 7.8, 11.4),
        (8.4, -27.5, 7.4, 13.6),
        (18.5, -25.0, 7.8, 12.0),
        (27.5, -22.0, 7.2, 10.2),
    ] {
        let lower_h = height * 0.62;
        let mid_r = rad * 0.36;
        mb.add_cylinder(Vec3::new(x, -0.2, z), rad, mid_r, lower_h, 5, [0.16, 0.24, 0.44]);
        mb.add_cylinder(
            Vec3::new(x, lower_h - 0.26, z),
            mid_r * 1.05,
            0.0,
            height - lower_h + 0.06,
            5,
            SNOW_BLUE,
        );
    }

    // Snow-dusted pine forest framing the meadow behind the action
    for &(x, z, scale) in &[
        (-15.2_f32, -3.5_f32, 1.35_f32),
        (-12.4, -7.2, 1.65),
        (-7.4, -5.2, 1.25),
        (-3.2, -6.4, 1.45),
        (1.6, -5.6, 1.30),
        (4.8, -8.5, 1.70),
        (14.5, -6.2, 1.55),
        (17.8, -4.0, 1.40),
        (19.6, -9.0, 1.85),
    ] {
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), scale);
    }

    // Festive background lamp posts & candy canes along the ridge
    for &x in &[-13.5_f32, -5.5, 3.0, 15.8] {
        mb.add_cylinder(Vec3::new(x, 0.0, -3.6), 0.07, 0.06, 2.25, 6, WOOD_DARK);
        mb.add_box(Vec3::new(x, 2.25, -3.6), Vec3::new(0.22, 0.08, 0.22), GOLD);
    }

    // Little stack of spare snowballs next to the catapult!
    for &(dx, dy, dz) in &[
        (-1.45_f32, 0.28_f32, 0.85_f32),
        (-0.98, 0.28, 0.92),
        (-1.22, 0.68, 0.88),
    ] {
        mb.add_icosphere(
            Vec3::new(CATAPULT_PIVOT.x + dx, dy, dz),
            0.28,
            1,
            SNOW_WHITE,
        );
    }

    mb.build()
}

pub fn build_siege_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Crescent winter moon + starfield
    mb.add_icosphere(Vec3::new(-16.0, 12.2, -26.0), 1.15, 1, [1.0, 0.95, 0.76]);
    for &(x, y, z) in &[
        (-11.0_f32, 13.8_f32, -27.0_f32),
        (-5.5, 12.4, -27.5),
        (1.2, 14.0, -27.5),
        (7.4, 13.0, -27.0),
        (14.0, 14.2, -26.5),
        (20.0, 12.2, -26.0),
    ] {
        mb.add_icosphere(Vec3::new(x, y, z), 0.14, 0, [1.0, 0.97, 0.88]);
    }
    // Glowing ridge lanterns
    let cols = [[1.0, 0.82, 0.28], [1.0, 0.30, 0.30], [0.24, 0.94, 0.62], [0.42, 0.86, 1.0]];
    for (i, &x) in [-13.5_f32, -5.5, 3.0, 15.8].iter().enumerate() {
        mb.add_icosphere(Vec3::new(x, 2.40, -3.6), 0.15, 1, cols[i % cols.len()]);
    }
    mb.build()
}

pub fn build_siege_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let col_a = [0.20, 0.96, 0.68];
    let col_b = [0.42, 0.68, 1.0];
    let segs = 22usize;
    for i in 0..segs {
        let t0 = (i as f32) / (segs as f32);
        let t1 = ((i + 1) as f32) / (segs as f32);
        let env0 = (t0 * std::f32::consts::PI).sin().powf(1.4);
        let env1 = (t1 * std::f32::consts::PI).sin().powf(1.4);
        let x0 = -24.0 + t0 * 50.0;
        let x1 = -24.0 + t1 * 50.0;
        let y0 = 9.2 + (t0 * 5.0).sin() * 0.9 + env0 * 0.9;
        let y1 = 9.2 + (t1 * 5.0).sin() * 0.9 + env1 * 0.9;
        let z0 = -24.0 + (t0 * std::f32::consts::TAU).sin() * 1.8;
        let z1 = -24.0 + (t1 * std::f32::consts::TAU).sin() * 1.8;
        let h0 = 3.2 * env0;
        let h1 = 3.2 * env1;
        if h0 < 0.05 && h1 < 0.05 {
            continue;
        }
        let mix = (t0 * 1.8).sin() * 0.5 + 0.5;
        let col = [
            col_a[0] * (1.0 - mix) + col_b[0] * mix,
            col_a[1] * (1.0 - mix) + col_b[1] * mix,
            col_a[2] * (1.0 - mix) + col_b[2] * mix,
        ];
        mb.push_quad(
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1 + h1, z1),
            Vec3::new(x0, y0 + h0, z0),
            col,
        );
    }
    mb.build()
}

/// Chunky candy-cane timber catapult chassis centered at `(CATAPULT_PIVOT.x, 0.0, 0.0)`.
pub fn build_catapult_base() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Heavy sled base beams + festive red-and-gold trim
    mb.add_box(Vec3::new(0.0, 0.24, 0.0), Vec3::new(2.35, 0.24, 1.35), WOOD_DARK);
    mb.add_box(Vec3::new(0.0, 0.10, 0.62), Vec3::new(2.55, 0.14, 0.14), CANDY_RED);
    mb.add_box(Vec3::new(0.0, 0.10, -0.62), Vec3::new(2.55, 0.14, 0.14), CANDY_RED);

    // 4 chunky timber wheels
    for &wx in &[-0.85_f32, 0.85] {
        for &wz in &[-0.68_f32, 0.68] {
            let xform = Mat4::from_translation(Vec3::new(wx, 0.28, wz))
                * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
            mb.add_cylinder_transformed(xform, 0.30, 0.30, 0.14, 8, WOOD_MID);
            mb.add_icosphere(Vec3::new(wx, 0.28, wz + wz.signum() * 0.08), 0.09, 0, GOLD);
        }
    }

    // Twin A-frame uprights & stop crossbar
    for &uz in &[-0.48_f32, 0.48] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-0.35, 0.92, uz)) * Mat4::from_rotation_z(-0.28),
            Vec3::new(0.20, 1.48, 0.18),
            WOOD_MID,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.45, 0.92, uz)) * Mat4::from_rotation_z(0.28),
            Vec3::new(0.20, 1.48, 0.18),
            CANDY_RED,
        );
    }
    mb.add_box(Vec3::new(0.10, 1.56, 0.0), Vec3::new(0.24, 0.22, 1.24), GOLD);
    mb.add_box(Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.16, 0.16, 1.22), GOLD);

    mb.build()
}

/// Throwing arm pivoted at local `(0, 0, 0)` (which maps to `CATAPULT_PIVOT` in world space).
pub fn build_catapult_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Arm extends toward -X/+Y when resting cocked, whips clockwise toward +X/+Y on fire!
    mb.add_box(Vec3::new(-0.92, 0.0, 0.0), Vec3::new(2.05, 0.18, 0.20), WOOD_MID);
    // Gold counterweight endcap on +X side
    mb.add_box(Vec3::new(0.18, 0.0, 0.0), Vec3::new(0.32, 0.28, 0.32), GOLD);
    // Red-and-white striped launch scoop basket on -X tip
    mb.add_box(Vec3::new(-1.82, 0.16, 0.0), Vec3::new(0.62, 0.14, 0.62), CANDY_RED);
    mb.add_box(Vec3::new(-2.08, 0.32, 0.0), Vec3::new(0.12, 0.34, 0.62), CANDY_WHITE);
    mb.add_box(Vec3::new(-1.82, 0.30, 0.28), Vec3::new(0.56, 0.26, 0.08), CANDY_WHITE);
    mb.add_box(Vec3::new(-1.82, 0.30, -0.28), Vec3::new(0.56, 0.26, 0.08), CANDY_WHITE);
    mb.build()
}

/// Unit `1×1×1` Gingerbread cookie block with crisp white vanilla icing trim!
pub fn build_gingerbread_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), GINGER);
    // Raised icing trim bands near top & bottom + cozy biscuit border
    mb.add_box(Vec3::new(0.0, 0.45, 0.0), Vec3::new(1.03, 0.10, 1.03), ICING);
    mb.add_box(Vec3::new(0.0, -0.45, 0.0), Vec3::new(1.03, 0.08, 1.03), GINGER_DARK);
    mb.build()
}

/// Unit `1×1×1` Glacial Ice block with frosty bevel highlights!
pub fn build_ice_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), ICE_PALE);
    mb.add_box(Vec3::ZERO, Vec3::new(1.02, 0.86, 0.86), ICE_DEEP);
    mb.add_box(Vec3::new(0.0, 0.44, 0.0), Vec3::new(1.02, 0.12, 1.02), SNOW_WHITE);
    mb.build()
}

/// Unit `1×1×1` Peppermint Candy-Cane horizontal beam!
pub fn build_candy_unit_beam() -> MeshData {
    let mut mb = MeshBuilder::new();
    let stripes = 5usize;
    let sw = 1.0 / (stripes as f32);
    for i in 0..stripes {
        let x = -0.5 + (i as f32 + 0.5) * sw;
        let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };
        mb.add_box(Vec3::new(x, 0.0, 0.0), Vec3::new(sw + 0.005, 1.0, 1.0), col);
    }
    mb.add_box(Vec3::new(-0.48, 0.0, 0.0), Vec3::new(0.06, 1.06, 1.06), GOLD);
    mb.add_box(Vec3::new(0.48, 0.0, 0.0), Vec3::new(0.06, 1.06, 1.06), GOLD);
    mb.build()
}

/// Unit `1×1×1` Explosive Ornament Keg!
pub fn build_ornament_keg_unit() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.48, 0.0), 0.44, 0.44, 0.96, 10, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, -0.14, 0.0), 0.48, 0.48, 0.28, 10, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.44, 0.0), 0.20, 0.18, 0.16, 8, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.64, 0.0), 0.14, 0, [1.0, 0.52, 0.12]);
    mb.build()
}

pub fn build_snowball_projectile() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere_colored(Vec3::ZERO, SNOWBALL_RADIUS, 2, |dir| {
        if dir.y > 0.25 {
            SNOW_WHITE
        } else {
            [0.82, 0.91, 0.99]
        }
    });
    mb.build()
}

pub fn build_ornament_bomb_projectile() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere_colored(Vec3::ZERO, BOMB_RADIUS, 2, |dir| {
        if dir.y.abs() < 0.22 {
            GOLD
        } else {
            CANDY_RED
        }
    });
    mb.add_cylinder(Vec3::new(0.0, BOMB_RADIUS * 0.88, 0.0), 0.12, 0.11, 0.14, 7, GOLD);
    mb.add_icosphere(Vec3::new(0.0, BOMB_RADIUS + 0.16, 0.0), 0.11, 0, [1.0, 0.64, 0.14]);
    mb.build()
}

/// Chunky low-poly garrison elf centered at `y = 0.0` (matching circle `radius = 0.34`, height ~0.78).
pub fn build_garrison_elf(archetype: u8) -> MeshData {
    let (tunic, hat, scarf) = match archetype % 5 {
        0 => ([0.14, 0.62, 0.34], [0.14, 0.62, 0.34], CANDY_RED),
        1 => (CANDY_RED, CANDY_RED, CANDY_WHITE),
        2 => ([0.20, 0.56, 0.86], SNOW_WHITE, CANDY_RED),
        3 => ([0.16, 0.55, 0.34], GOLD, GOLD),
        _ => ([0.56, 0.24, 0.68], [0.38, 0.22, 0.14], CANDY_WHITE),
    };

    let mut mb = MeshBuilder::new();
    // Boots & tunic
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(Vec3::new(side * 0.075, 0.05, 0.02), Vec3::new(0.095, 0.10, 0.14), DARK_BOOT);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.10, 0.0), 0.18, 0.12, 0.32, 7, tunic);
    mb.add_cylinder(Vec3::new(0.0, 0.22, 0.0), 0.165, 0.155, 0.055, 7, DARK_BOOT);
    mb.add_cylinder(Vec3::new(0.0, 0.40, 0.0), 0.135, 0.11, 0.055, 7, scarf);

    // Raised heckling arms!
    for side in [-1.0_f32, 1.0_f32] {
        let arm = Mat4::from_translation(Vec3::new(side * 0.17, 0.38, 0.0))
            * Mat4::from_rotation_z(side * -0.95);
        mb.add_box_transformed(arm, Vec3::new(0.075, 0.20, 0.075), tunic);
        mb.add_icosphere(
            Vec3::new(side * 0.26, 0.46, 0.0),
            0.052,
            0,
            scarf,
        );
    }

    // Head, ears, rosy nose, eyes, festive pointed hat
    mb.add_icosphere(Vec3::new(0.0, 0.56, 0.0), 0.14, 1, SKIN);
    mb.add_icosphere(Vec3::new(-0.12, 0.55, 0.04), 0.032, 0, ROSY);
    mb.add_box(Vec3::new(-0.11, 0.59, 0.06), Vec3::new(0.032, 0.032, 0.032), DARK_BOOT);
    mb.add_box(Vec3::new(-0.11, 0.59, -0.06), Vec3::new(0.032, 0.032, 0.032), DARK_BOOT);
    mb.add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.15, 0.14, 0.05, 7, CANDY_WHITE);
    let hat_xf = Mat4::from_translation(Vec3::new(0.0, 0.69, 0.0)) * Mat4::from_rotation_z(-0.22);
    mb.add_cylinder_transformed(hat_xf, 0.125, 0.0, 0.32, 6, hat);
    mb.add_icosphere(hat_xf.transform_point3(Vec3::new(0.0, 0.33, 0.0)), 0.048, 0, CANDY_WHITE);

    mb.build()
}

/// Dark-rimmed 3D parabolic guide dashes & target reticle matching Elf Bowling's high-contrast style!
pub fn build_siege_guides() -> SiegeGuideMeshes {
    const RIM_DARK: [f32; 3] = [0.04, 0.06, 0.12];
    const CORE_WHITE: [f32; 3] = [1.0, 1.0, 1.0];

    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(Vec3::ZERO, Vec3::new(1.0, 0.22, 0.14), RIM_DARK);

    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::new(0.0, 0.0, 0.025), Vec3::new(0.88, 0.115, 0.14), CORE_WHITE);

    // Target bullseye facing +Z toward the side-view camera!
    let mut target_outer = MeshBuilder::new();
    let mut target_inner = MeshBuilder::new();
    let segs = 12usize;
    let ring_r = 0.42_f32;
    for i in 0..segs {
        let ang = (i as f32 + 0.5) * (std::f32::consts::TAU / segs as f32);
        let seg_len = 2.0 * ring_r * (std::f32::consts::PI / segs as f32) * 1.08;
        let xform = Mat4::from_translation(Vec3::new(ang.cos() * ring_r, ang.sin() * ring_r, 0.0))
            * Mat4::from_rotation_z(ang);
        target_outer.add_box_transformed(xform, Vec3::new(0.14, seg_len, 0.12), RIM_DARK);
        target_inner.add_box_transformed(
            xform * Mat4::from_translation(Vec3::new(0.0, 0.0, 0.03)),
            Vec3::new(0.072, seg_len * 0.92, 0.10),
            CORE_WHITE,
        );
    }
    target_outer.add_icosphere(Vec3::ZERO, 0.16, 1, RIM_DARK);
    target_inner.add_icosphere(Vec3::new(0.0, 0.0, 0.05), 0.10, 1, CORE_WHITE);

    SiegeGuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        target_outer: target_outer.build(),
        target_inner: target_inner.build(),
    }
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.06, 0, CANDY_WHITE);
    mb.build()
}

pub fn build_debris_chunk() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.16), CANDY_WHITE);
    mb.build()
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    mb.add_cylinder(base, 0.14 * scale, 0.10 * scale, 0.60 * scale, 5, WOOD_DARK);
    mb.add_cylinder(
        base + Vec3::new(0.0, 0.45 * scale, 0.0),
        0.84 * scale,
        0.08 * scale,
        1.05 * scale,
        6,
        PINE_DARK,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.15 * scale, 0.0),
        0.65 * scale,
        0.06 * scale,
        0.92 * scale,
        6,
        PINE_MID,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.78 * scale, 0.0),
        0.46 * scale,
        0.0,
        0.78 * scale,
        6,
        SNOW_WHITE,
    );
}
