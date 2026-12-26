use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::ammo::{AmmoKind, SPLITTER_FRAGMENT};
use crate::sim::{BOMB_RADIUS, CATAPULT_PIVOT, SNOWBALL_RADIUS};

const SNOW_WHITE: [f32; 3] = [0.92, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.76, 0.86, 0.97];
const WOOD_DARK: [f32; 3] = [0.30, 0.18, 0.10];
const WOOD_MID: [f32; 3] = [0.54, 0.34, 0.18];
const GINGER: [f32; 3] = [0.70, 0.42, 0.19];
const GINGER_DARK: [f32; 3] = [0.52, 0.29, 0.12];
const ICING: [f32; 3] = [0.98, 0.96, 0.94];
const ICE_PALE: [f32; 3] = [0.42, 0.86, 1.0];
const ICE_DEEP: [f32; 3] = [0.12, 0.50, 0.92];
const ICE_GLINT: [f32; 3] = [0.86, 0.98, 1.0];
const CANDY_RED: [f32; 3] = [0.90, 0.16, 0.22];
const CANDY_WHITE: [f32; 3] = [0.98, 0.98, 0.99];
const FRUITCAKE_DARK: [f32; 3] = [0.28, 0.18, 0.24];
const FRUITCAKE_TRIM: [f32; 3] = [0.38, 0.26, 0.32];
const GEM_RUBY: [f32; 3] = [0.92, 0.18, 0.32];
const GEM_EMERALD: [f32; 3] = [0.16, 0.78, 0.46];
const GEM_AMBER: [f32; 3] = [0.96, 0.70, 0.16];
const MARSH_CREAM: [f32; 3] = [1.0, 0.72, 0.82];
const MARSH_BLUSH: [f32; 3] = [0.96, 0.46, 0.66];
const MARSH_SUGAR: [f32; 3] = [1.0, 0.93, 0.95];
const ROCK_DARK: [f32; 3] = [0.26, 0.30, 0.38];
const ROCK_MID: [f32; 3] = [0.36, 0.41, 0.50];
const ROCK_SHADE: [f32; 3] = [0.19, 0.22, 0.29];
const ROCK_FROST: [f32; 3] = [0.62, 0.70, 0.82];
const MINT: [f32; 3] = [0.56, 0.94, 0.74];
const MINT_DEEP: [f32; 3] = [0.22, 0.72, 0.50];
const PINE_DARK: [f32; 3] = [0.10, 0.36, 0.22];
const PINE_MID: [f32; 3] = [0.15, 0.48, 0.29];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const STEEL_GOLD: [f32; 3] = [0.90, 0.74, 0.28];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const ROSY: [f32; 3] = [0.94, 0.42, 0.46];
const DARK_BOOT: [f32; 3] = [0.16, 0.11, 0.10];

pub struct SiegeGuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub tip_outer: MeshData,
    pub tip_inner: MeshData,
    pub ghost_dot: MeshData,
}

pub fn build_siege_world() -> MeshData {
    let mut mb = MeshBuilder::new();

    // Expansive snowy meadow floor covering both close forts and extreme-range alpine keeps (`top y = 0.0`)
    mb.add_box(Vec3::new(9.0, -0.25, -4.0), Vec3::new(96.0, 0.50, 52.0), SNOW_WHITE);
    // ...and a vast apron beyond it so far-away (portrait) cameras never see the edge of the world.
    mb.add_box(Vec3::new(9.0, -0.27, 40.0), Vec3::new(900.0, 0.50, 700.0), SNOW_WHITE);

    // Subtle frosted cobblestone siege pad under the catapult
    mb.add_box(
        Vec3::new(CATAPULT_PIVOT.x, 0.02, 0.0),
        Vec3::new(4.4, 0.05, 3.0),
        [0.74, 0.84, 0.94],
    );

    // Diegetic candy-cane distance stakes along the snow ridge every 8m so varying fort ranges read immediately!
    for &x in &[-2.2_f32, 5.8, 13.8, 21.8, 29.8] {
        mb.add_cylinder(Vec3::new(x, 0.0, -2.35), 0.055, 0.05, 0.72, 6, CANDY_WHITE);
        mb.add_cylinder(Vec3::new(x, 0.22, -2.35), 0.06, 0.058, 0.18, 6, CANDY_RED);
        mb.add_cylinder(Vec3::new(x, 0.50, -2.35), 0.06, 0.058, 0.16, 6, CANDY_RED);
        mb.add_icosphere(Vec3::new(x, 0.78, -2.35), 0.075, 0, GOLD);
    }

    // Gentle snow mounds in background & sides spanning the full valley
    for &(x, z, rb, rt, h) in &[
        (-18.0_f32, -6.0_f32, 5.6_f32, 3.0_f32, 0.98_f32),
        (-4.5, -8.5, 6.4, 3.5, 1.15),
        (9.5, -9.8, 7.2, 3.8, 1.28),
        (22.5, -9.4, 7.6, 4.0, 1.35),
        (35.0, -6.8, 6.8, 3.4, 1.18),
    ] {
        mb.add_cylinder(Vec3::new(x, 0.0, z), rb, rt, h, 7, SNOW_BLUE);
    }

    // Distant twilight mountain peaks behind the entire siege valley
    for &(x, z, rad, height) in &[
        (-24.0_f32, -25.0_f32, 8.2_f32, 11.2_f32),
        (-13.0, -28.0, 7.6, 13.6),
        (-1.5, -30.0, 8.4, 12.2),
        (10.0, -29.5, 8.2, 14.8),
        (21.5, -28.5, 8.8, 15.6),
        (33.0, -27.0, 8.4, 13.8),
        (43.5, -24.5, 7.8, 11.6),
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

    // The far end of the valley, seen down-range when the camera rides along with a shot: more
    // peaks closing it off, well beyond the longest fort and clear of every side-on camera.
    for &(x, z, rad, height) in &[
        (58.0_f32, -19.0_f32, 8.6_f32, 13.2_f32),
        (66.0, -8.0, 9.4, 16.4),
        (70.0, 6.0, 9.0, 14.2),
        (64.0, 19.0, 8.4, 12.0),
        (52.0, 30.0, 8.0, 10.6),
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
    for &(x, z, scale) in &[
        (46.0_f32, -4.5_f32, 1.7_f32),
        (50.5, 2.5, 1.9),
        (48.0, 9.0, 1.6),
        (54.0, -9.0, 2.0),
        (55.5, 12.0, 1.8),
    ] {
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), scale);
    }

    // Snow-dusted pine forest framing the meadow behind the action
    for &(x, z, scale) in &[
        (-16.0_f32, -3.8_f32, 1.35_f32),
        (-12.6, -7.6, 1.65),
        (-7.4, -5.6, 1.25),
        (-2.6, -7.0, 1.45),
        (2.4, -6.2, 1.30),
        (7.2, -9.2, 1.75),
        (13.4, -7.4, 1.55),
        (19.0, -9.6, 1.85),
        (25.2, -7.2, 1.60),
        (31.5, -5.4, 1.50),
        (35.8, -8.5, 1.90),
    ] {
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), scale);
    }

    // Festive background lamp posts along the ridge
    for &x in &[-13.5_f32, -5.0, 4.5, 14.5, 24.5, 33.5] {
        mb.add_cylinder(Vec3::new(x, 0.0, -4.2), 0.07, 0.06, 2.35, 6, WOOD_DARK);
        mb.add_box(Vec3::new(x, 2.35, -4.2), Vec3::new(0.22, 0.08, 0.22), GOLD);
    }

    // Spare snowballs stacked beside the catapult
    for &(dx, dy, dz) in &[
        (-1.45_f32, 0.28_f32, 0.85_f32),
        (-0.98, 0.28, 0.92),
        (-1.22, 0.68, 0.88),
    ] {
        mb.add_icosphere(Vec3::new(CATAPULT_PIVOT.x + dx, dy, dz), 0.28, 1, SNOW_WHITE);
    }

    mb.build()
}

/// Unit frosted cobblestone pad placed dynamically beneath each fort regardless of distance/width.
pub fn build_fort_pad_unit() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(
        Vec3::new(0.0, 0.025, 0.0),
        Vec3::new(1.0, 0.05, 1.0),
        [0.76, 0.85, 0.95],
    );
    mb.add_box(
        Vec3::new(0.0, 0.015, 0.0),
        Vec3::new(1.04, 0.03, 1.06),
        [0.64, 0.75, 0.88],
    );
    mb.build()
}

pub fn build_siege_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(-14.0, 13.8, -28.0), 1.25, 1, [1.0, 0.95, 0.76]);
    for &(x, y, z) in &[
        (-11.0_f32, 15.2_f32, -29.0_f32),
        (-3.5, 13.6, -29.5),
        (5.2, 15.6, -29.5),
        (13.4, 14.2, -29.0),
        (22.0, 15.8, -28.5),
        (31.0, 14.0, -28.0),
        (39.0, 15.0, -27.5),
    ] {
        mb.add_icosphere(Vec3::new(x, y, z), 0.16, 0, [1.0, 0.97, 0.88]);
    }
    let cols = [
        [1.0, 0.82, 0.28],
        [1.0, 0.30, 0.30],
        [0.24, 0.94, 0.62],
        [0.42, 0.86, 1.0],
    ];
    for (i, &x) in [-13.5_f32, -5.0, 4.5, 14.5, 24.5, 33.5].iter().enumerate() {
        mb.add_icosphere(Vec3::new(x, 2.50, -4.2), 0.16, 1, cols[i % cols.len()]);
    }
    mb.build()
}

pub fn build_siege_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let col_a = [0.20, 0.96, 0.68];
    let col_b = [0.42, 0.68, 1.0];
    let segs = 28usize;
    for i in 0..segs {
        let t0 = (i as f32) / (segs as f32);
        let t1 = ((i + 1) as f32) / (segs as f32);
        let env0 = (t0 * std::f32::consts::PI).sin().powf(1.3);
        let env1 = (t1 * std::f32::consts::PI).sin().powf(1.3);
        let x0 = -26.0 + t0 * 74.0;
        let x1 = -26.0 + t1 * 74.0;
        let y0 = 10.6 + (t0 * 5.6).sin() * 1.1 + env0 * 1.1;
        let y1 = 10.6 + (t1 * 5.6).sin() * 1.1 + env1 * 1.1;
        let z0 = -26.5 + (t0 * std::f32::consts::TAU).sin() * 2.0;
        let z1 = -26.5 + (t1 * std::f32::consts::TAU).sin() * 2.0;
        let h0 = 3.8 * env0;
        let h1 = 3.8 * env1;
        if h0 < 0.05 && h1 < 0.05 {
            continue;
        }
        let mix = (t0 * 2.1).sin() * 0.5 + 0.5;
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
    mb.add_box(Vec3::new(0.0, 0.24, 0.0), Vec3::new(2.35, 0.24, 1.35), WOOD_DARK);
    mb.add_box(Vec3::new(0.0, 0.10, 0.62), Vec3::new(2.55, 0.14, 0.14), CANDY_RED);
    mb.add_box(Vec3::new(0.0, 0.10, -0.62), Vec3::new(2.55, 0.14, 0.14), CANDY_RED);

    for &wx in &[-0.85_f32, 0.85] {
        for &wz in &[-0.68_f32, 0.68] {
            let xform =
                Mat4::from_translation(Vec3::new(wx, 0.28, wz)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
            mb.add_cylinder_transformed(xform, 0.30, 0.30, 0.14, 8, WOOD_MID);
            mb.add_icosphere(Vec3::new(wx, 0.28, wz + wz.signum() * 0.08), 0.09, 0, GOLD);
        }
    }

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

/// Throwing arm pivoted at local `(0, 0, 0)`.
pub fn build_catapult_arm() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(-0.92, 0.0, 0.0), Vec3::new(2.05, 0.18, 0.20), WOOD_MID);
    mb.add_box(Vec3::new(0.18, 0.0, 0.0), Vec3::new(0.32, 0.28, 0.32), GOLD);
    mb.add_box(Vec3::new(-1.82, 0.16, 0.0), Vec3::new(0.62, 0.14, 0.62), CANDY_RED);
    mb.add_box(Vec3::new(-2.08, 0.32, 0.0), Vec3::new(0.12, 0.34, 0.62), CANDY_WHITE);
    mb.add_box(Vec3::new(-1.82, 0.30, 0.28), Vec3::new(0.56, 0.26, 0.08), CANDY_WHITE);
    mb.add_box(Vec3::new(-1.82, 0.30, -0.28), Vec3::new(0.56, 0.26, 0.08), CANDY_WHITE);
    mb.build()
}

/// Diegetic 3D wind pennant pole next to the catapult!
pub fn build_wind_pole() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.11, 0.08, 0.16, 6, WOOD_DARK);
    mb.add_cylinder(Vec3::new(0.0, 0.14, 0.0), 0.05, 0.04, 3.15, 6, WOOD_MID);
    mb.add_icosphere(Vec3::new(0.0, 3.34, 0.0), 0.10, 0, GOLD);
    mb.build()
}

/// Festive striped pennant attached at local `(0, 0, 0)` and extending along `+X` (rotated/scaled by wind).
pub fn build_wind_pennant() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.24, 0.0, 0.0), Vec3::new(0.48, 0.28, 0.05), CANDY_RED);
    mb.add_box(Vec3::new(0.64, 0.0, 0.0), Vec3::new(0.36, 0.22, 0.05), CANDY_WHITE);
    mb.add_box(Vec3::new(0.95, 0.0, 0.0), Vec3::new(0.28, 0.14, 0.045), GOLD);
    mb.build()
}

/// Unit `1×1×1` Gingerbread cookie block with crisp white vanilla icing trim.
pub fn build_gingerbread_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), GINGER);
    mb.add_box(Vec3::new(0.0, 0.45, 0.0), Vec3::new(1.03, 0.10, 1.03), ICING);
    mb.add_box(Vec3::new(0.0, -0.45, 0.0), Vec3::new(1.03, 0.08, 1.03), GINGER_DARK);
    mb.build()
}

/// Unit `1×1×1` Glacial Ice block with sharp crystal bevels.
pub fn build_ice_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), ICE_PALE);
    // Deep-blue core showing through the faces, with a diagonal glint so it reads as glassy ice
    // rather than as a pale snow or frosting block.
    mb.add_box(Vec3::ZERO, Vec3::new(1.02, 0.80, 0.80), ICE_DEEP);
    mb.add_box(Vec3::ZERO, Vec3::new(0.80, 1.02, 0.80), ICE_DEEP);
    for &z in &[0.515_f32, -0.515] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-0.16, 0.14, z)) * Mat4::from_rotation_z(0.78),
            Vec3::new(0.50, 0.07, 0.02),
            ICE_GLINT,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.14, -0.12, z)) * Mat4::from_rotation_z(0.78),
            Vec3::new(0.26, 0.05, 0.02),
            ICE_GLINT,
        );
    }
    mb.build()
}

/// Unit `1×1×1` Peppermint Candy-Cane horizontal beam.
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

/// Unit `1×1×1` Heavy Fruitcake Stone masonry studded with candied fruit jewels & frosted stone rim!
pub fn build_fruitcake_stone_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), FRUITCAKE_DARK);
    mb.add_box(Vec3::new(0.0, 0.43, 0.0), Vec3::new(1.03, 0.14, 1.03), SNOW_BLUE);
    mb.add_box(Vec3::new(0.0, -0.44, 0.0), Vec3::new(1.04, 0.12, 1.04), FRUITCAKE_TRIM);
    for &(gx, gy, col) in &[
        (-0.26_f32, 0.12_f32, GEM_RUBY),
        (0.24, -0.10, GEM_EMERALD),
        (0.02, 0.18, GEM_AMBER),
        (-0.18, -0.22, GEM_AMBER),
        (0.28, 0.16, GEM_RUBY),
    ] {
        mb.add_box(Vec3::new(gx, gy, 0.50), Vec3::new(0.14, 0.14, 0.05), col);
        mb.add_box(Vec3::new(-gx, gy, -0.50), Vec3::new(0.14, 0.14, 0.05), col);
    }
    mb.build()
}

/// Unit `1×1×1` Plump bouncy Marshmallow cushion block!
pub fn build_marshmallow_unit_block() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Unmistakably pink and pillowy, dusted with sugar on top.
    mb.add_box(Vec3::ZERO, Vec3::new(0.96, 0.94, 0.96), MARSH_CREAM);
    mb.add_box(Vec3::ZERO, Vec3::new(1.02, 0.72, 0.86), MARSH_CREAM);
    mb.add_box(Vec3::ZERO, Vec3::new(0.84, 1.00, 0.86), MARSH_CREAM);
    mb.add_box(Vec3::ZERO, Vec3::new(1.03, 0.26, 0.90), MARSH_BLUSH);
    mb.add_box(Vec3::new(0.0, 0.46, 0.0), Vec3::new(0.70, 0.10, 0.72), MARSH_SUGAR);
    mb.build()
}

/// Unit `1×1×1` Explosive Ornament Keg.
pub fn build_ornament_keg_unit() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.48, 0.0), 0.44, 0.44, 0.96, 10, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, -0.14, 0.0), 0.48, 0.48, 0.28, 10, GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.44, 0.0), 0.20, 0.18, 0.16, 8, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.64, 0.0), 0.14, 0, [1.0, 0.52, 0.12]);
    mb.build()
}

/// Crisp dark fracture crack lines rendered slightly proud of damaged blocks!
pub fn build_crack_overlay_unit() -> MeshData {
    const CRACK: [f32; 3] = [0.06, 0.07, 0.11];
    let mut mb = MeshBuilder::new();
    for &z in &[0.52_f32, -0.52_f32] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-0.14, 0.14, z)) * Mat4::from_rotation_z(0.62),
            Vec3::new(0.46, 0.055, 0.03),
            CRACK,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.12, -0.06, z)) * Mat4::from_rotation_z(-0.55),
            Vec3::new(0.50, 0.055, 0.03),
            CRACK,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-0.08, -0.22, z)) * Mat4::from_rotation_z(0.35),
            Vec3::new(0.34, 0.045, 0.03),
            CRACK,
        );
    }
    mb.build()
}

pub fn build_snowball_projectile() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere_colored(Vec3::ZERO, SNOWBALL_RADIUS, 2, |dir| {
        if dir.y > 0.25 { SNOW_WHITE } else { [0.82, 0.91, 0.99] }
    });
    mb.build()
}

pub fn build_ornament_bomb_projectile() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere_colored(Vec3::ZERO, BOMB_RADIUS, 2, |dir| {
        if dir.y.abs() < 0.22 { GOLD } else { CANDY_RED }
    });
    mb.add_cylinder(Vec3::new(0.0, BOMB_RADIUS * 0.88, 0.0), 0.12, 0.11, 0.14, 7, GOLD);
    mb.add_icosphere(Vec3::new(0.0, BOMB_RADIUS + 0.16, 0.0), 0.11, 0, [1.0, 0.64, 0.14]);
    mb.build()
}

/// Chunky low-poly garrison elf with boots resting at `y = 0.0` (rendered around `ELF_COM_Y`).
pub fn build_garrison_elf(archetype: u8) -> MeshData {
    let (tunic, hat, scarf) = match archetype % 5 {
        0 => ([0.14, 0.62, 0.34], [0.14, 0.62, 0.34], CANDY_RED),
        1 => (CANDY_RED, CANDY_RED, CANDY_WHITE),
        2 => ([0.20, 0.56, 0.86], SNOW_WHITE, CANDY_RED),
        3 => ([0.16, 0.55, 0.34], GOLD, GOLD),
        _ => ([0.56, 0.24, 0.68], [0.38, 0.22, 0.14], CANDY_WHITE),
    };

    let mut mb = MeshBuilder::new();
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 0.075, 0.05, 0.02),
            Vec3::new(0.095, 0.10, 0.14),
            DARK_BOOT,
        );
    }
    mb.add_cylinder(Vec3::new(0.0, 0.10, 0.0), 0.18, 0.12, 0.32, 7, tunic);
    mb.add_cylinder(Vec3::new(0.0, 0.22, 0.0), 0.165, 0.155, 0.055, 7, DARK_BOOT);
    mb.add_cylinder(Vec3::new(0.0, 0.40, 0.0), 0.135, 0.11, 0.055, 7, scarf);

    for side in [-1.0_f32, 1.0_f32] {
        let arm = Mat4::from_translation(Vec3::new(side * 0.17, 0.38, 0.0)) * Mat4::from_rotation_z(side * -0.95);
        mb.add_box_transformed(arm, Vec3::new(0.075, 0.20, 0.075), tunic);
        mb.add_icosphere(Vec3::new(side * 0.26, 0.46, 0.0), 0.052, 0, scarf);
    }

    mb.add_icosphere(Vec3::new(0.0, 0.56, 0.0), 0.14, 1, SKIN);
    mb.add_icosphere(Vec3::new(-0.12, 0.55, 0.04), 0.032, 0, ROSY);
    mb.add_box(Vec3::new(-0.11, 0.59, 0.06), Vec3::new(0.032, 0.032, 0.032), DARK_BOOT);
    mb.add_box(Vec3::new(-0.11, 0.59, -0.06), Vec3::new(0.032, 0.032, 0.032), DARK_BOOT);
    mb.add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.15, 0.14, 0.05, 7, CANDY_WHITE);
    let hat_xf = Mat4::from_translation(Vec3::new(0.0, 0.69, 0.0)) * Mat4::from_rotation_z(-0.22);
    mb.add_cylinder_transformed(hat_xf, 0.125, 0.0, 0.32, 6, hat);
    mb.add_icosphere(
        hat_xf.transform_point3(Vec3::new(0.0, 0.33, 0.0)),
        0.048,
        0,
        CANDY_WHITE,
    );

    mb.build()
}

/// Gleaming gold-tin kettle helmet worn by Armored Captain elves (local origin at helmet brim for easy pop-off!).
pub fn build_captain_helmet() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.22, 0.21, 0.06, 9, STEEL_GOLD);
    mb.add_cylinder(Vec3::new(0.0, 0.06, 0.0), 0.18, 0.13, 0.19, 9, GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.27, 0.0), 0.07, 1, CANDY_RED);
    mb.build()
}

/// Tiny gleaming star orbiting KO'd elves' heads!
pub fn build_dizzy_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.065, 0, GOLD);
    mb.build()
}

/// Expanding 3D blast shockwave ring (unit radius 1.0 in XY plane).
pub fn build_blast_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 18usize;
    let r = 1.0_f32;
    for i in 0..segs {
        let ang = (i as f32 + 0.5) * (std::f32::consts::TAU / segs as f32);
        let seg_len = 2.0 * r * (std::f32::consts::PI / segs as f32) * 1.12;
        let xform = Mat4::from_translation(Vec3::new(ang.cos() * r, ang.sin() * r, 0.22)) * Mat4::from_rotation_z(ang);
        mb.add_box_transformed(xform, Vec3::new(0.11, seg_len, 0.08), [1.0, 0.86, 0.32]);
    }
    mb.build()
}

/// Crisp dark-rimmed 3D parabolic trajectory dashes, leading directional chevron tip, and previous-shot ghost dots!
pub fn build_siege_guides() -> SiegeGuideMeshes {
    const RIM_DARK: [f32; 3] = [0.04, 0.06, 0.12];
    const CORE_WHITE: [f32; 3] = [1.0, 1.0, 1.0];

    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(Vec3::ZERO, Vec3::new(1.0, 0.21, 0.12), RIM_DARK);

    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::new(0.0, 0.0, 0.02), Vec3::new(0.88, 0.12, 0.12), CORE_WHITE);

    // Directional cone/arrowhead tip oriented along `+X`
    let tip_rot = Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    let mut tip_outer = MeshBuilder::new();
    tip_outer.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-0.20, 0.0, 0.0)) * tip_rot,
        0.24,
        0.0,
        0.58,
        6,
        RIM_DARK,
    );

    let mut tip_inner = MeshBuilder::new();
    tip_inner.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-0.14, 0.0, 0.02)) * tip_rot,
        0.16,
        0.0,
        0.46,
        6,
        CORE_WHITE,
    );

    let mut ghost_dot = MeshBuilder::new();
    ghost_dot.add_icosphere(Vec3::ZERO, 0.085, 1, [1.0, 1.0, 1.0]);

    SiegeGuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        tip_outer: tip_outer.build(),
        tip_inner: tip_inner.build(),
        ghost_dot: ghost_dot.build(),
    }
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.06, 0, CANDY_WHITE);
    mb.build()
}

pub fn build_debris_chunk() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.15), CANDY_WHITE);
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

/// Unit `1×1×1` snow-capped bedrock: static terrain that must read as unbreakable.
pub fn build_bedrock_unit_block() -> MeshData {
    // Bare layered rock: no icing, no sprinkles, nothing that reads as breakable. Terrain pieces
    // come in every size, so the detail is kept to full-width strata that survive stretching.
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), ROCK_DARK);
    mb.add_box(Vec3::new(0.0, -0.30, 0.0), Vec3::new(1.012, 0.20, 1.03), ROCK_MID);
    mb.add_box(Vec3::new(0.0, 0.04, 0.0), Vec3::new(1.008, 0.10, 1.02), ROCK_SHADE);
    mb.add_box(Vec3::new(0.0, 0.28, 0.0), Vec3::new(1.012, 0.14, 1.03), ROCK_MID);
    // Frost rime catching the light on the front face.
    mb.add_box(Vec3::new(-0.18, 0.41, 0.50), Vec3::new(0.52, 0.06, 0.03), ROCK_FROST);
    mb.add_box(Vec3::new(0.24, -0.12, 0.50), Vec3::new(0.38, 0.05, 0.03), ROCK_FROST);
    mb.build()
}

/// Snow on an exposed rock top. Unit width and depth, real-world heights (the app scales x / z
/// to the rock and leaves y alone). The sheet's top is flush with the rock's physics surface so
/// whatever stands on the rock stands ON the snow; the drift is banked along the back edge,
/// behind the gameplay plane, and a lip droops over the front face.
pub fn build_bedrock_snowcap_unit() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Flush sheet (top at +0.015 m).
    mb.add_box(Vec3::new(0.0, -0.035, 0.0), Vec3::new(1.03, 0.10, 1.05), SNOW_WHITE);
    // Drift banked against the back edge (z < -0.28: behind anything standing on the rock).
    mb.add_box(Vec3::new(-0.12, 0.09, -0.41), Vec3::new(0.70, 0.20, 0.22), SNOW_WHITE);
    mb.add_box(Vec3::new(0.30, 0.06, -0.43), Vec3::new(0.34, 0.14, 0.18), SNOW_BLUE);
    // Snow slumping over the front face.
    mb.add_box(Vec3::new(-0.30, -0.11, 0.51), Vec3::new(0.24, 0.20, 0.06), SNOW_WHITE);
    mb.add_box(Vec3::new(0.16, -0.08, 0.51), Vec3::new(0.16, 0.14, 0.06), SNOW_WHITE);
    mb.add_box(Vec3::new(0.40, -0.13, 0.51), Vec3::new(0.12, 0.24, 0.06), SNOW_BLUE);
    mb.build()
}

/// Unit rope (1 wide, 1 tall, 1 deep; the app scales it thin and to length): a frosted hemp cord
/// with darker twists, so a hung weight visibly hangs from something you can cut.
pub fn build_rope_unit() -> MeshData {
    const HEMP: [f32; 3] = [0.86, 0.74, 0.52];
    const HEMP_DARK: [f32; 3] = [0.56, 0.42, 0.26];
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, -0.5, 0.0), 0.5, 0.5, 1.0, 6, HEMP);
    for i in 0..5 {
        let y = -0.4 + 0.2 * i as f32;
        mb.add_cylinder(
            Vec3::new(0.0, y - 0.025, 0.0),
            0.56,
            0.56,
            0.05,
            6,
            if i % 2 == 0 { HEMP_DARK } else { ICE_GLINT },
        );
    }
    mb.build()
}

/// Flat unit-radius disc for soft contact shadows (drawn translucent, tinted per theme).
pub fn build_shadow_blob() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 16usize;
    for i in 0..segs {
        let a0 = (i as f32) * std::f32::consts::TAU / segs as f32;
        let a1 = ((i + 1) as f32) * std::f32::consts::TAU / segs as f32;
        mb.push_triangle(
            Vec3::ZERO,
            Vec3::new(a1.cos(), 0.0, a1.sin()),
            Vec3::new(a0.cos(), 0.0, a0.sin()),
            [1.0, 1.0, 1.0],
        );
    }
    mb.build()
}

/// Flat unit-radius ring in the XY plane (white; tinted by the app) for aim / dive markers.
pub fn build_marker_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 20usize;
    let (r0, r1) = (0.72_f32, 1.0_f32);
    for i in 0..segs {
        let a0 = (i as f32) * std::f32::consts::TAU / segs as f32;
        let a1 = ((i + 1) as f32) * std::f32::consts::TAU / segs as f32;
        let p = |a: f32, r: f32| Vec3::new(a.cos() * r, a.sin() * r, 0.0);
        mb.push_quad(p(a0, r0), p(a0, r1), p(a1, r1), p(a1, r0), [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// Unit link used for ropes and brackets: a 1 x 1 x 1 dark iron box.
pub fn build_iron_unit() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), [0.20, 0.22, 0.27]);
    mb.build()
}

/// Icicle projectile: a long faceted crystal pointing along `+X` (the app aligns it to velocity).
pub fn build_icicle_projectile() -> MeshData {
    let r = AmmoKind::Icicle.spec().radius;
    let mut mb = MeshBuilder::new();
    let along_x = Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    // Long tapering point.
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-r * 0.9, 0.0, 0.0)) * along_x,
        r * 0.92,
        0.0,
        r * 4.4,
        6,
        ICE_PALE,
    );
    // Stubby faceted butt end.
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(-r * 0.9, 0.0, 0.0)) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2),
        r * 0.92,
        r * 0.42,
        r * 1.1,
        6,
        ICE_DEEP,
    );
    // Bright core glint along the spine.
    mb.add_box(
        Vec3::new(r * 0.6, r * 0.34, 0.0),
        Vec3::new(r * 2.2, r * 0.14, r * 0.14),
        ICE_GLINT,
    );
    mb.build()
}

/// Splitter projectile: three mint snowballs frozen together with a ribbon band.
pub fn build_splitter_projectile() -> MeshData {
    let r = AmmoKind::Splitter.spec().radius;
    let lobe = r * 0.62;
    let mut mb = MeshBuilder::new();
    for i in 0..3 {
        let a = std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::TAU / 3.0;
        let c = Vec3::new(a.cos() * r * 0.46, a.sin() * r * 0.46, 0.0);
        mb.add_icosphere_colored(c, lobe, 1, |dir| if dir.y > 0.2 { [0.82, 1.0, 0.90] } else { MINT });
    }
    // Candy ribbon holding the cluster together.
    mb.add_box(Vec3::ZERO, Vec3::new(r * 1.9, r * 0.22, r * 0.5), MINT_DEEP);
    mb.add_box(Vec3::ZERO, Vec3::new(r * 0.22, r * 1.9, r * 0.5), MINT_DEEP);
    mb.add_icosphere(Vec3::new(0.0, 0.0, r * 0.3), r * 0.2, 0, GOLD);
    mb.build()
}

/// One shard of a split Splitter.
pub fn build_splitter_fragment() -> MeshData {
    let r = SPLITTER_FRAGMENT.radius;
    let mut mb = MeshBuilder::new();
    mb.add_icosphere_colored(
        Vec3::ZERO,
        r,
        1,
        |dir| if dir.y > 0.2 { [0.82, 1.0, 0.90] } else { MINT },
    );
    mb.add_box(Vec3::ZERO, Vec3::new(r * 2.02, r * 0.3, r * 0.6), MINT_DEEP);
    mb.build()
}

/// Soft unit puff (radius 1) for translucent snow bursts, trails and KO poofs.
pub fn build_puff() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 1, [1.0, 1.0, 1.0]);
    mb.build()
}

/// Unit-radius impact crater lying on the snow: a shadowed dish with a ragged raised rim.
pub fn build_crater_decal() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.004, 0.0), 0.72, 0.62, 0.02, 10, [0.60, 0.70, 0.86]);
    mb.add_cylinder(Vec3::new(0.0, 0.006, 0.0), 0.40, 0.34, 0.025, 8, [0.48, 0.59, 0.78]);
    for i in 0..9 {
        let a = (i as f32) * std::f32::consts::TAU / 9.0 + 0.2;
        let rr = if i % 2 == 0 { 0.92 } else { 0.84 };
        let s = if i % 3 == 0 { 0.20 } else { 0.14 };
        mb.add_icosphere(Vec3::new(a.cos() * rr, 0.02, a.sin() * rr * 0.9), s, 0, SNOW_WHITE);
    }
    mb.build()
}

/// Landing marker: a little candy-striped flag planted where the last miss came down.
pub fn build_landing_flag() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.05, 0.04, 1.5, 6, CANDY_WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.35, 0.0), 0.055, 0.055, 0.22, 6, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.85, 0.0), 0.055, 0.055, 0.22, 6, CANDY_RED);
    mb.push_triangle(
        Vec3::new(0.04, 1.50, 0.0),
        Vec3::new(0.04, 1.02, 0.0),
        Vec3::new(0.78, 1.26, 0.0),
        GOLD,
    );
    mb.push_triangle(
        Vec3::new(0.04, 1.02, 0.0),
        Vec3::new(0.04, 1.50, 0.0),
        Vec3::new(0.78, 1.26, 0.0),
        GOLD,
    );
    mb.add_icosphere(Vec3::new(0.0, 1.56, 0.0), 0.08, 0, GOLD);
    mb.build()
}

/// Flat unit-radius ring lying on the snow (landing marker halo).
pub fn build_ground_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 20usize;
    for i in 0..segs {
        let ang = (i as f32 + 0.5) * (std::f32::consts::TAU / segs as f32);
        let seg_len = std::f32::consts::TAU / segs as f32 * 1.1;
        let xform = Mat4::from_translation(Vec3::new(ang.cos(), 0.03, ang.sin())) * Mat4::from_rotation_y(-ang);
        mb.add_box_transformed(xform, Vec3::new(0.10, 0.03, seg_len), [1.0, 0.86, 0.32]);
    }
    mb.build()
}
