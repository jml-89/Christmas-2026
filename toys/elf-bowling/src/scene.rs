use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::sim::{BALL_RADIUS, GUTTER_CENTER_X, LANE_HALF_WIDTH, PIT_BACK_Z, PIT_HALF_WIDTH};

const SNOW_WHITE: [f32; 3] = [0.89, 0.94, 0.99];
const SNOW_BLUE: [f32; 3] = [0.76, 0.85, 0.96];
const WOOD_LIGHT: [f32; 3] = [0.82, 0.61, 0.37];
const WOOD_MID: [f32; 3] = [0.74, 0.53, 0.31];
const WOOD_DARK: [f32; 3] = [0.32, 0.19, 0.11];
const GUTTER_DARK: [f32; 3] = [0.14, 0.17, 0.25];
const CANDY_RED: [f32; 3] = [0.88, 0.16, 0.21];
const CANDY_WHITE: [f32; 3] = [0.97, 0.97, 0.98];
const PINE_DARK: [f32; 3] = [0.11, 0.38, 0.24];
const PINE_MID: [f32; 3] = [0.15, 0.47, 0.29];
const GOLD: [f32; 3] = [0.96, 0.77, 0.26];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const ROSY: [f32; 3] = [0.92, 0.48, 0.48];
const DARK_BOOT: [f32; 3] = [0.18, 0.13, 0.11];

/// Build the static North Pole bowling alley, candy-cane gutters, snowfield, pine trees, and lodge arch.
pub fn build_north_pole_alley() -> MeshData {
    let mut mb = MeshBuilder::new();

    // Wide snowy winter clearing surrounding the alley
    mb.add_box(Vec3::new(0.0, -0.22, -6.5), Vec3::new(36.0, 0.32, 34.0), SNOW_WHITE);

    // Tapered low-poly snow mounds flanking the lane (kept cleanly outside pit bounds)
    let mounds = [
        (Vec3::new(-5.2, -0.06, -3.5), 3.3, 1.9, 0.32),
        (Vec3::new(5.4, -0.06, -5.0), 3.5, 2.1, 0.38),
        (Vec3::new(-5.8, -0.06, -13.5), 3.9, 2.2, 0.52),
        (Vec3::new(6.0, -0.06, -14.2), 4.0, 2.3, 0.56),
        (Vec3::new(0.0, -0.06, -24.5), 9.5, 6.2, 0.78),
    ];
    for (pos, r_bot, r_top, h) in mounds {
        mb.add_cylinder(pos, r_bot, r_top, h, 7, SNOW_BLUE);
    }

    // Waxed wooden bowling lane planks (z from +3.0 to -15.05 so pit deck meets the lodge cleanly)
    let lane_len = 18.05;
    let lane_center_z = -6.025;
    let planks = 8;
    let plank_w = (LANE_HALF_WIDTH * 2.0) / (planks as f32);
    for i in 0..planks {
        let x = -LANE_HALF_WIDTH + plank_w * (i as f32 + 0.5);
        let col = if i % 2 == 0 { WOOD_LIGHT } else { WOOD_MID };
        mb.add_box(
            Vec3::new(x, -0.04, lane_center_z),
            Vec3::new(plank_w - 0.004, 0.08, lane_len),
            col,
        );
    }
    // Dark recessed pin-pit apron behind the wood deck right up to the lodge curtain
    mb.add_box(
        Vec3::new(0.0, -0.075, PIT_BACK_Z - 0.1),
        Vec3::new(PIT_HALF_WIDTH * 2.0, 0.05, 0.75),
        GUTTER_DARK,
    );

    // Foul line & golden target arrows on the lane
    mb.add_box(
        Vec3::new(0.0, 0.003, 0.0),
        Vec3::new(LANE_HALF_WIDTH * 2.0, 0.006, 0.08),
        CANDY_RED,
    );
    for i in -2_i32..=2 {
        let ax = (i as f32) * 0.32;
        let az = -3.4 - (i.abs() as f32) * 0.28;
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(ax, 0.004, az))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Vec3::new(0.11, 0.006, 0.11),
            GOLD,
        );
    }

    // Recessed gutters on both sides
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * GUTTER_CENTER_X, -0.085, lane_center_z),
            Vec3::new(0.38, 0.06, lane_len),
            GUTTER_DARK,
        );
    }

    // Striped candy-cane rails along outer edges
    let rail_segments = 18;
    let seg_len = lane_len / (rail_segments as f32);
    for side in [-1.0_f32, 1.0_f32] {
        let rx = side * (PIT_HALF_WIDTH + 0.08);
        for s in 0..rail_segments {
            let rz = 3.0 - (s as f32 + 0.5) * seg_len;
            let col = if s % 2 == 0 { CANDY_RED } else { CANDY_WHITE };
            mb.add_box(
                Vec3::new(rx, 0.09, rz),
                Vec3::new(0.16, 0.22, seg_len - 0.01),
                col,
            );
        }
    }

    // Festive wooden North Pole pin-house backdrop arch behind the pin deck
    let back_z = PIT_BACK_Z - 0.25;
    mb.add_box(Vec3::new(0.0, 0.95, back_z), Vec3::new(3.2, 2.0, 0.35), WOOD_DARK);
    // Warm crimson pin-pit curtain panel
    mb.add_box(
        Vec3::new(0.0, 0.85, back_z + 0.18),
        Vec3::new(2.75, 1.65, 0.06),
        [0.45, 0.09, 0.13],
    );
    // Side pillars
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.52, 1.15, back_z + 0.22),
            Vec3::new(0.28, 2.35, 0.35),
            WOOD_DARK,
        );
        // Pillar snow cap
        mb.add_box(
            Vec3::new(side * 1.52, 2.38, back_z + 0.22),
            Vec3::new(0.34, 0.14, 0.42),
            SNOW_WHITE,
        );
    }
    // Pitched snowy lodge roof over the pin deck
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.92, 2.38, back_z + 0.2))
            * Mat4::from_rotation_z(0.36),
        Vec3::new(2.15, 0.22, 1.15),
        SNOW_WHITE,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.92, 2.38, back_z + 0.2))
            * Mat4::from_rotation_z(-0.36),
        Vec3::new(2.15, 0.22, 1.15),
        SNOW_WHITE,
    );
    // Gold star emblem on the lodge gable
    mb.add_icosphere(Vec3::new(0.0, 2.42, back_z + 0.55), 0.22, 0, GOLD);

    // Fairy-light posts lining the lane
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 1.62;
            mb.add_cylinder(Vec3::new(px, 0.0, pz), 0.055, 0.045, 1.45, 6, WOOD_DARK);
            mb.add_box(Vec3::new(px, 1.46, pz), Vec3::new(0.14, 0.06, 0.14), GOLD);
        }
    }

    // Low-poly snow-dusted pine trees framing the clearing
    let trees = [
        (Vec3::new(-3.2, -0.05, -2.5), 1.05),
        (Vec3::new(3.4, -0.05, -3.2), 1.15),
        (Vec3::new(-3.9, -0.05, -7.8), 1.35),
        (Vec3::new(3.8, -0.05, -8.5), 1.25),
        (Vec3::new(-3.3, -0.05, -13.8), 1.45),
        (Vec3::new(3.5, -0.05, -14.2), 1.50),
        (Vec3::new(-6.2, 0.0, -11.0), 1.75),
        (Vec3::new(6.4, 0.0, -11.5), 1.65),
        (Vec3::new(-2.2, 0.0, -17.5), 1.80),
        (Vec3::new(2.4, 0.0, -17.8), 1.70),
    ];
    for (pos, scale) in trees {
        add_pine_tree(&mut mb, pos, scale);
    }

    // Festive wrapped gift boxes beside the approach & pit
    add_gift_box(&mut mb, Vec3::new(-2.15, 0.19, -13.9), 0.38, CANDY_RED, GOLD);
    add_gift_box(&mut mb, Vec3::new(2.25, 0.23, -13.6), 0.46, PINE_MID, CANDY_RED);
    add_gift_box(&mut mb, Vec3::new(2.05, 0.16, -2.0), 0.32, [0.22, 0.56, 0.88], GOLD);

    mb.build()
}

/// Separate emissive fairy-light bulbs so they can glow warmly in the renderer.
pub fn build_fairy_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    let palette = [
        [1.0, 0.25, 0.28],
        [1.0, 0.82, 0.25],
        [0.24, 0.92, 0.55],
        [0.42, 0.85, 1.0],
    ];
    let mut idx = 0;

    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 1.62;
            mb.add_icosphere(Vec3::new(px, 1.56, pz), 0.09, 1, palette[idx % palette.len()]);
            idx += 1;
        }
    }

    // String of bulbs across the pin-house arch
    let back_z = PIT_BACK_Z + 0.14;
    for i in 0..7 {
        let t = (i as f32) / 6.0;
        let x = -1.32 + t * 2.64;
        let sag = (t * std::f32::consts::PI).sin() * 0.16;
        let y = 1.92 - sag;
        mb.add_icosphere(Vec3::new(x, y, back_z), 0.07, 1, palette[i % palette.len()]);
    }

    mb.build()
}

/// Build a swirled low-poly festive bowling ball with dark finger holes so spin is super visible.
pub fn build_bowling_ball() -> MeshData {
    let mut mb = MeshBuilder::new();
    let hole_dir_1 = Vec3::new(0.18, 0.95, 0.24).normalize();
    let hole_dir_2 = Vec3::new(-0.18, 0.95, 0.24).normalize();
    let hole_dir_3 = Vec3::new(0.0, 0.88, -0.45).normalize();

    mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
        if dir.dot(hole_dir_1) > 0.965
            || dir.dot(hole_dir_2) > 0.965
            || dir.dot(hole_dir_3) > 0.955
        {
            return [0.06, 0.07, 0.10];
        }
        // Candy-cane / holiday spiral band so rolling & hook spin read clearly
        let angle = dir.z.atan2(dir.x) + dir.y * 3.8;
        let stripe = (angle * 2.0).sin();
        if stripe > 0.25 {
            [0.86, 0.14, 0.22] // Festive crimson
        } else if stripe < -0.55 {
            [0.95, 0.78, 0.28] // Gold ribbon
        } else {
            [0.14, 0.22, 0.44] // Midnight winter blue
        }
    });
    mb.build()
}

/// Build a chunky low-poly Christmas elf standing with base at y=0, facing +Z (toward the bowler).
pub fn build_elf_mesh(variant: u8) -> MeshData {
    let (tunic, hat, scarf) = match variant % 3 {
        0 => ([0.14, 0.62, 0.34], [0.14, 0.62, 0.34], CANDY_RED),
        1 => ([0.84, 0.17, 0.23], [0.84, 0.17, 0.23], GOLD),
        _ => ([0.18, 0.50, 0.78], [0.84, 0.17, 0.23], CANDY_WHITE),
    };

    let mut mb = MeshBuilder::new();

    // Boots
    mb.add_box(Vec3::new(-0.055, 0.04, 0.02), Vec3::new(0.075, 0.08, 0.12), DARK_BOOT);
    mb.add_box(Vec3::new(0.055, 0.04, 0.02), Vec3::new(0.075, 0.08, 0.12), DARK_BOOT);

    // Striped stockings / legs
    mb.add_cylinder(Vec3::new(-0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);
    mb.add_cylinder(Vec3::new(0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);

    // Tapered festive tunic body
    mb.add_cylinder(Vec3::new(0.0, 0.18, 0.0), 0.135, 0.095, 0.25, 7, tunic);

    // Belt + shiny golden buckle
    mb.add_cylinder(Vec3::new(0.0, 0.24, 0.0), 0.13, 0.124, 0.045, 7, DARK_BOOT);
    mb.add_box(Vec3::new(0.0, 0.262, 0.12), Vec3::new(0.065, 0.055, 0.03), GOLD);

    // Cozy collar / scarf
    mb.add_cylinder(Vec3::new(0.0, 0.41, 0.0), 0.105, 0.085, 0.045, 7, scarf);

    // Cheeky outstretched arms + mittens
    for side in [-1.0_f32, 1.0_f32] {
        let arm_xform = Mat4::from_translation(Vec3::new(side * 0.115, 0.39, 0.01))
            * Mat4::from_rotation_z(side * -0.58)
            * Mat4::from_rotation_x(0.22);
        mb.add_box_transformed(arm_xform, Vec3::new(0.055, 0.16, 0.055), tunic);
        let mitten_pos = arm_xform.transform_point3(Vec3::new(0.0, -0.095, 0.0));
        mb.add_icosphere(mitten_pos, 0.042, 0, scarf);
    }

    // Head
    mb.add_icosphere(Vec3::new(0.0, 0.53, 0.0), 0.105, 1, SKIN);

    // Pointy elf ears
    for side in [-1.0_f32, 1.0_f32] {
        let ear_xform = Mat4::from_translation(Vec3::new(side * 0.095, 0.535, -0.005))
            * Mat4::from_rotation_z(side * -1.25);
        mb.add_cylinder_transformed(ear_xform, 0.028, 0.0, 0.085, 4, SKIN);
    }

    // Rosy nose + dark button eyes facing +Z
    mb.add_icosphere(Vec3::new(0.0, 0.52, 0.102), 0.022, 0, ROSY);
    mb.add_box(Vec3::new(-0.038, 0.55, 0.094), Vec3::new(0.022, 0.022, 0.022), DARK_BOOT);
    mb.add_box(Vec3::new(0.038, 0.55, 0.094), Vec3::new(0.022, 0.022, 0.022), DARK_BOOT);

    // White fluffy hat brim
    mb.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.112, 0.108, 0.04, 7, CANDY_WHITE);

    // Tall tilted pointy elf hat + pom-pom
    let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.635, 0.0))
        * Mat4::from_rotation_z(-0.22)
        * Mat4::from_rotation_x(-0.12);
    mb.add_cylinder_transformed(hat_xform, 0.095, 0.0, 0.24, 6, hat);
    let pom_pos = hat_xform.transform_point3(Vec3::new(0.0, 0.245, 0.0));
    mb.add_icosphere(pom_pos, 0.036, 0, CANDY_WHITE);

    mb.build()
}

/// Build a glowing low-poly aim-preview marker dot.
pub fn build_aim_dot() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.048, 0, GOLD);
    mb.build()
}

/// Build a tiny drifting snowflake crystal.
pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.038, 0, CANDY_WHITE);
    mb.build()
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    // Trunk
    mb.add_cylinder(base, 0.13 * scale, 0.10 * scale, 0.55 * scale, 5, WOOD_DARK);
    // 3 stacked low-poly foliage cones with snow-tipped top tier
    mb.add_cylinder(
        base + Vec3::new(0.0, 0.42 * scale, 0.0),
        0.78 * scale,
        0.08 * scale,
        0.95 * scale,
        6,
        PINE_DARK,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.05 * scale, 0.0),
        0.62 * scale,
        0.06 * scale,
        0.85 * scale,
        6,
        PINE_MID,
    );
    mb.add_cylinder(
        base + Vec3::new(0.0, 1.62 * scale, 0.0),
        0.44 * scale,
        0.0,
        0.72 * scale,
        6,
        SNOW_WHITE,
    );
}

fn add_gift_box(mb: &mut MeshBuilder, center: Vec3, size: f32, box_col: [f32; 3], ribbon_col: [f32; 3]) {
    mb.add_box(center, Vec3::splat(size), box_col);
    mb.add_box(center, Vec3::new(size + 0.02, size + 0.02, size * 0.2), ribbon_col);
    mb.add_box(center, Vec3::new(size * 0.2, size + 0.02, size + 0.02), ribbon_col);
}
