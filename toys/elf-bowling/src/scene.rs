use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::levels::AlleyId;
use crate::sim::{BALL_RADIUS, GUTTER_CENTER_X, LANE_HALF_WIDTH, PIT_BACK_Z, PIT_HALF_WIDTH};

const SNOW_WHITE: [f32; 3] = [0.91, 0.95, 0.99];
const SNOW_BLUE: [f32; 3] = [0.76, 0.86, 0.97];
const WOOD_LIGHT: [f32; 3] = [0.83, 0.62, 0.37];
const WOOD_MID: [f32; 3] = [0.74, 0.53, 0.31];
const WOOD_DRY: [f32; 3] = [0.88, 0.69, 0.44];
const WOOD_DARK: [f32; 3] = [0.30, 0.18, 0.10];
const WALNUT: [f32; 3] = [0.46, 0.28, 0.16];
const OAK_WARM: [f32; 3] = [0.66, 0.43, 0.22];
const GUTTER_DARK: [f32; 3] = [0.13, 0.16, 0.24];
const CANDY_RED: [f32; 3] = [0.89, 0.16, 0.21];
const CANDY_WHITE: [f32; 3] = [0.97, 0.97, 0.98];
const PINE_DARK: [f32; 3] = [0.10, 0.37, 0.23];
const PINE_MID: [f32; 3] = [0.15, 0.48, 0.29];
const GOLD: [f32; 3] = [0.96, 0.77, 0.26];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const ROSY: [f32; 3] = [0.94, 0.44, 0.46];
const DARK_BOOT: [f32; 3] = [0.17, 0.12, 0.10];
const ICE_PALE: [f32; 3] = [0.72, 0.91, 0.99];
const ICE_MID: [f32; 3] = [0.54, 0.80, 0.96];
const ICE_DEEP: [f32; 3] = [0.24, 0.48, 0.78];
const CRYSTAL_GLOW: [f32; 3] = [0.45, 0.94, 1.0];
const AURORA_VIOLET: [f32; 3] = [0.68, 0.38, 0.98];

/// All static meshes for one complete alley diorama.
pub struct AlleySceneMeshes {
    pub world: MeshData,
    pub lights: MeshData,
    pub aurora: MeshData,
    pub ball: MeshData,
}

/// Articulated low-poly elf mesh set: body (boots at y=0) + separate arms pivoted at shoulders.
pub struct ElfMeshSet {
    pub body: MeshData,
    pub left_arm: MeshData,
    pub right_arm: MeshData,
}

pub const LEFT_SHOULDER: Vec3 = Vec3::new(-0.115, 0.40, 0.01);
pub const RIGHT_SHOULDER: Vec3 = Vec3::new(0.115, 0.40, 0.01);

/// Build the full low-poly diorama (world, glowing lights, aurora curtain, themed bowling ball) for an alley.
pub fn build_alley_scene(alley: AlleyId) -> AlleySceneMeshes {
    match alley {
        AlleyId::PineLodge => AlleySceneMeshes {
            world: build_pine_lodge_world(alley.oil_profile().oil_end_z),
            lights: build_pine_lodge_lights(),
            aurora: build_tapered_aurora([0.18, 0.96, 0.64], [0.24, 0.78, 1.0], 5.2),
            ball: build_bowling_ball(alley),
        },
        AlleyId::GlacierCavern => AlleySceneMeshes {
            world: build_glacier_cavern_world(alley.oil_profile().oil_end_z),
            lights: build_glacier_lights(),
            aurora: build_tapered_aurora([0.74, 0.34, 1.0], [0.22, 0.96, 0.95], 5.0),
            ball: build_bowling_ball(alley),
        },
        AlleyId::SantasWorkshop => AlleySceneMeshes {
            world: build_workshop_world(alley.oil_profile().oil_end_z),
            lights: build_workshop_lights(),
            aurora: MeshData::default(),
            ball: build_bowling_ball(alley),
        },
    }
}

/// Build an articulated low-poly elf in one of 5 festive character archetypes.
pub fn build_elf_archetype(archetype: u8) -> ElfMeshSet {
    let (tunic, hat, scarf, sleeve) = match archetype % 5 {
        0 => ([0.14, 0.62, 0.34], [0.14, 0.62, 0.34], CANDY_RED, [0.14, 0.62, 0.34]),
        1 => ([0.84, 0.16, 0.22], [0.84, 0.16, 0.22], CANDY_WHITE, [0.84, 0.16, 0.22]),
        2 => ([0.20, 0.56, 0.84], [0.92, 0.96, 1.0], CANDY_RED, [0.20, 0.56, 0.84]),
        3 => ([0.16, 0.55, 0.34], GOLD, GOLD, [0.86, 0.18, 0.24]),
        _ => ([0.52, 0.22, 0.62], [0.36, 0.22, 0.14], CANDY_WHITE, [0.52, 0.22, 0.62]),
    };

    let mut body = MeshBuilder::new();

    // Boots with festive curled-up toes
    for side in [-1.0_f32, 1.0_f32] {
        body.add_box(
            Vec3::new(side * 0.055, 0.04, 0.02),
            Vec3::new(0.075, 0.08, 0.12),
            DARK_BOOT,
        );
        body.add_icosphere(Vec3::new(side * 0.055, 0.055, 0.082), 0.028, 0, GOLD);
    }

    // Striped stockings / legs
    body.add_cylinder(Vec3::new(-0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);
    body.add_cylinder(Vec3::new(0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);

    // Tapered festive tunic + fur hem trim
    body.add_cylinder(Vec3::new(0.0, 0.175, 0.0), 0.140, 0.132, 0.032, 7, CANDY_WHITE);
    body.add_cylinder(Vec3::new(0.0, 0.20, 0.0), 0.132, 0.095, 0.23, 7, tunic);

    // Belt + shiny golden buckle
    body.add_cylinder(Vec3::new(0.0, 0.25, 0.0), 0.130, 0.124, 0.045, 7, DARK_BOOT);
    body.add_box(Vec3::new(0.0, 0.272, 0.122), Vec3::new(0.068, 0.055, 0.03), GOLD);

    // Cozy collar / scarf
    body.add_cylinder(Vec3::new(0.0, 0.415, 0.0), 0.106, 0.086, 0.045, 7, scarf);

    // Head
    body.add_icosphere(Vec3::new(0.0, 0.535, 0.0), 0.106, 1, SKIN);

    // Pointy elf ears
    for side in [-1.0_f32, 1.0_f32] {
        let ear_xform = Mat4::from_translation(Vec3::new(side * 0.096, 0.54, -0.005))
            * Mat4::from_rotation_z(side * -1.25);
        body.add_cylinder_transformed(ear_xform, 0.028, 0.0, 0.088, 4, SKIN);
    }

    // Rosy nose, rosy cheeks & expressive dark eyes facing +Z
    body.add_icosphere(Vec3::new(0.0, 0.525, 0.104), 0.022, 0, ROSY);
    body.add_icosphere(Vec3::new(-0.056, 0.515, 0.088), 0.018, 0, [0.96, 0.58, 0.58]);
    body.add_icosphere(Vec3::new(0.056, 0.515, 0.088), 0.018, 0, [0.96, 0.58, 0.58]);
    body.add_box(Vec3::new(-0.038, 0.556, 0.095), Vec3::new(0.022, 0.024, 0.022), DARK_BOOT);
    body.add_box(Vec3::new(0.038, 0.556, 0.095), Vec3::new(0.022, 0.024, 0.022), DARK_BOOT);

    // Archetype-specific headgear!
    match archetype % 5 {
        2 => {
            // Frosty Baker: fluffy white beanie + crimson earmuffs
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.114, 0.105, 0.05, 7, CANDY_RED);
            body.add_icosphere(Vec3::new(0.0, 0.67, 0.0), 0.095, 1, hat);
            body.add_icosphere(Vec3::new(0.0, 0.77, 0.0), 0.038, 0, CANDY_RED);
            for side in [-1.0_f32, 1.0_f32] {
                body.add_icosphere(Vec3::new(side * 0.112, 0.545, 0.0), 0.038, 0, CANDY_RED);
            }
        }
        3 => {
            // Jingle Jester: twin-prong festive jester cap with golden bells!
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.112, 0.108, 0.04, 7, CANDY_RED);
            for (side, col) in [(-1.0_f32, CANDY_RED), (1.0_f32, [0.14, 0.62, 0.34])] {
                let prong = Mat4::from_translation(Vec3::new(side * 0.035, 0.635, 0.0))
                    * Mat4::from_rotation_z(side * -0.52);
                body.add_cylinder_transformed(prong, 0.068, 0.0, 0.22, 5, col);
                let bell = prong.transform_point3(Vec3::new(0.0, 0.225, 0.0));
                body.add_icosphere(bell, 0.034, 0, GOLD);
            }
        }
        4 => {
            // Reindeer Wrangler: cozy holiday headband with cute low-poly antlers!
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.110, 0.104, 0.04, 7, CANDY_RED);
            for side in [-1.0_f32, 1.0_f32] {
                let main_antler = Mat4::from_translation(Vec3::new(side * 0.055, 0.63, 0.0))
                    * Mat4::from_rotation_z(side * -0.35);
                body.add_cylinder_transformed(main_antler, 0.018, 0.012, 0.19, 5, hat);
                let tine = main_antler
                    * Mat4::from_translation(Vec3::new(0.0, 0.09, 0.0))
                    * Mat4::from_rotation_z(side * 0.65);
                body.add_cylinder_transformed(tine, 0.012, 0.008, 0.085, 4, hat);
            }
        }
        _ => {
            // Classic Pine Toymaker & Santa Helper: fluffy white brim + tilted pointy hat + pom-pom
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.114, 0.108, 0.042, 7, CANDY_WHITE);
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.638, 0.0))
                * Mat4::from_rotation_z(-0.22)
                * Mat4::from_rotation_x(-0.12);
            body.add_cylinder_transformed(hat_xform, 0.095, 0.0, 0.245, 6, hat);
            let pom_pos = hat_xform.transform_point3(Vec3::new(0.0, 0.25, 0.0));
            body.add_icosphere(pom_pos, 0.038, 0, CANDY_WHITE);
        }
    }

    // Separate articulated arms (origin = shoulder socket, extending downward along -Y)
    let build_arm = |side: f32| {
        let mut arm = MeshBuilder::new();
        let xform = Mat4::from_translation(Vec3::new(side * 0.02, -0.075, 0.0));
        arm.add_box_transformed(xform, Vec3::new(0.056, 0.15, 0.056), sleeve);
        arm.add_icosphere(Vec3::new(side * 0.02, -0.155, 0.0), 0.040, 0, scarf);
        arm.build()
    };

    ElfMeshSet {
        body: body.build(),
        left_arm: build_arm(-1.0),
        right_arm: build_arm(1.0),
    }
}

/// Build a glowing low-poly aim-preview marker dot.
pub fn build_aim_dot() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.048, 0, GOLD);
    mb.build()
}

/// Build a tiny drifting snowflake / sparkle crystal.
pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.036, 0, CANDY_WHITE);
    mb.build()
}

/// Build a crisp diamond star particle for impact sparks & strike confetti.
pub fn build_spark_particle() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.055, 0, CANDY_WHITE);
    mb.build()
}

/// Build a themed swirled low-poly bowling ball with visible dark finger holes.
fn build_bowling_ball(alley: AlleyId) -> MeshData {
    let mut mb = MeshBuilder::new();
    let hole_dir_1 = Vec3::new(0.18, 0.95, 0.24).normalize();
    let hole_dir_2 = Vec3::new(-0.18, 0.95, 0.24).normalize();
    let hole_dir_3 = Vec3::new(0.0, 0.88, -0.45).normalize();

    let (c_primary, c_ribbon, c_base) = match alley {
        AlleyId::PineLodge => ([0.86, 0.14, 0.22], [0.95, 0.78, 0.28], [0.14, 0.22, 0.44]),
        AlleyId::GlacierCavern => ([0.28, 0.86, 1.0], [0.92, 0.98, 1.0], [0.22, 0.16, 0.56]),
        AlleyId::SantasWorkshop => ([0.95, 0.72, 0.20], [0.96, 0.96, 0.96], [0.68, 0.11, 0.16]),
    };

    mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
        if dir.dot(hole_dir_1) > 0.965
            || dir.dot(hole_dir_2) > 0.965
            || dir.dot(hole_dir_3) > 0.955
        {
            return [0.05, 0.06, 0.09];
        }
        let angle = dir.z.atan2(dir.x) + dir.y * 3.8;
        let stripe = (angle * 2.0).sin();
        if stripe > 0.25 {
            c_primary
        } else if stripe < -0.55 {
            c_ribbon
        } else {
            c_base
        }
    });
    mb.build()
}

/// Graceful double-wave Northern Lights plumes tapering smoothly to zero height at both ends.
fn build_tapered_aurora(col_a: [f32; 3], col_b: [f32; 3], base_y: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let layers = [
        (-18.0_f32, 18.0_f32, -27.5_f32, base_y, 3.4_f32, 0.0_f32),
        (-14.5_f32, 16.5_f32, -25.0_f32, base_y + 1.1, 2.5_f32, 1.7_f32),
    ];
    for (x_min, x_max, z_base, y_base, max_h, phase) in layers {
        let segs = 22;
        for i in 0..segs {
            let t0 = (i as f32) / (segs as f32);
            let t1 = ((i + 1) as f32) / (segs as f32);
            let env0 = (t0 * std::f32::consts::PI).sin().powf(1.45);
            let env1 = (t1 * std::f32::consts::PI).sin().powf(1.45);

            let x0 = x_min + t0 * (x_max - x_min);
            let x1 = x_min + t1 * (x_max - x_min);
            let z0 = z_base + (t0 * std::f32::consts::TAU + phase).sin() * 2.4;
            let z1 = z_base + (t1 * std::f32::consts::TAU + phase).sin() * 2.4;
            let y0 = y_base + (t0 * 4.5 + phase).sin() * 0.75 + env0 * 0.8;
            let y1 = y_base + (t1 * 4.5 + phase).sin() * 0.75 + env1 * 0.8;
            let h0 = max_h * env0 * (0.72 + 0.28 * (t0 * 7.0 + phase).cos().abs());
            let h1 = max_h * env1 * (0.72 + 0.28 * (t1 * 7.0 + phase).cos().abs());

            if h0 < 0.02 && h1 < 0.02 {
                continue;
            }
            let mix = (t0 * 1.5 + phase * 0.2).sin() * 0.5 + 0.5;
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
    }
    mb.build()
}

/// Distant faceted mountain peaks framing the horizon so snowfields meet the winter sky naturally.
fn add_horizon_mountains(mb: &mut MeshBuilder, rock_col: [f32; 3], cap_col: [f32; 3]) {
    let peaks = [
        (Vec3::new(-20.0, -0.3, -25.0), 6.2, 7.6),
        (Vec3::new(-13.5, -0.3, -27.5), 5.6, 8.8),
        (Vec3::new(-6.8, -0.3, -29.0), 5.2, 7.2),
        (Vec3::new(0.4, -0.3, -30.5), 5.8, 8.4),
        (Vec3::new(7.4, -0.3, -28.5), 5.4, 7.8),
        (Vec3::new(14.2, -0.3, -27.0), 5.8, 9.1),
        (Vec3::new(20.5, -0.3, -24.5), 6.2, 7.4),
    ];
    for (base, rad, height) in peaks {
        let lower_h = height * 0.64;
        let mid_rad = rad * 0.36;
        mb.add_cylinder(base, rad, mid_rad, lower_h, 5, rock_col);
        mb.add_cylinder(
            base + Vec3::new(0.0, lower_h - 0.05, 0.0),
            mid_rad * 1.04,
            0.0,
            height - lower_h + 0.05,
            5,
            cap_col,
        );
    }
}

/// Subtle starry sky & glowing winter moon placed behind the distant mountains.
fn add_night_sky_stars(mb: &mut MeshBuilder, moon_pos: Vec3, moon_col: [f32; 3]) {
    mb.add_icosphere(moon_pos, 0.85, 1, moon_col);
    let stars = [
        Vec3::new(-14.5, 9.2, -31.0),
        Vec3::new(-10.2, 11.4, -31.5),
        Vec3::new(-5.8, 10.6, -32.0),
        Vec3::new(-1.5, 12.1, -32.0),
        Vec3::new(4.2, 10.8, -31.5),
        Vec3::new(9.6, 11.8, -31.0),
        Vec3::new(14.8, 9.5, -31.0),
        Vec3::new(-12.4, 7.4, -30.5),
        Vec3::new(11.8, 7.8, -30.5),
    ];
    for s in stars {
        mb.add_icosphere(s, 0.11, 0, [1.0, 0.97, 0.86]);
    }
}

// ---------------------------------------------------------------------------
// ALLEY 1: NORTH POLE PINE LODGE
// ---------------------------------------------------------------------------
fn build_pine_lodge_world(oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Wide snowy clearing + tapered snow drifts + distant snow-capped alpine mountains
    mb.add_box(Vec3::new(0.0, -0.22, -8.5), Vec3::new(46.0, 0.32, 42.0), SNOW_WHITE);
    add_horizon_mountains(&mut mb, [0.16, 0.25, 0.42], SNOW_BLUE);

    for (pos, r_bot, r_top, h) in [
        (Vec3::new(-5.2, -0.06, -3.5), 3.3, 1.9, 0.32),
        (Vec3::new(5.4, -0.06, -5.0), 3.5, 2.1, 0.38),
        (Vec3::new(-5.8, -0.06, -13.5), 3.9, 2.2, 0.52),
        (Vec3::new(6.0, -0.06, -14.2), 4.0, 2.3, 0.56),
        (Vec3::new(0.0, -0.06, -24.5), 9.5, 6.2, 0.78),
    ] {
        mb.add_cylinder(pos, r_bot, r_top, h, 7, SNOW_BLUE);
    }

    // Two-zone waxed maple lane: oiled front + slightly warmer/brighter dry backend visual cue
    add_zoned_lane_planks(&mut mb, oil_end_z, WOOD_LIGHT, WOOD_MID, WOOD_DRY, WOOD_LIGHT);
    add_lane_gutters_and_pit(&mut mb, GUTTER_DARK);
    add_lane_arrows(&mut mb, CANDY_RED, GOLD, oil_end_z);

    // Candy-cane striped bumper rails
    add_striped_rails(&mut mb, CANDY_RED, CANDY_WHITE);

    // Cozy North Pole timber pin-house arch
    let back_z = PIT_BACK_Z - 0.25;
    mb.add_box(Vec3::new(0.0, 0.95, back_z), Vec3::new(3.2, 2.0, 0.35), WOOD_DARK);
    mb.add_box(
        Vec3::new(0.0, 0.85, back_z + 0.18),
        Vec3::new(2.75, 1.65, 0.06),
        [0.45, 0.09, 0.13],
    );
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.52, 1.15, back_z + 0.22),
            Vec3::new(0.28, 2.35, 0.35),
            WOOD_DARK,
        );
        mb.add_box(
            Vec3::new(side * 1.52, 2.38, back_z + 0.22),
            Vec3::new(0.34, 0.14, 0.42),
            SNOW_WHITE,
        );
    }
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
    mb.add_icosphere(Vec3::new(0.0, 2.42, back_z + 0.55), 0.22, 0, GOLD);

    // Fairy-light timber posts
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 1.62;
            mb.add_cylinder(Vec3::new(px, 0.0, pz), 0.055, 0.045, 1.45, 6, WOOD_DARK);
            mb.add_box(Vec3::new(px, 1.46, pz), Vec3::new(0.14, 0.06, 0.14), GOLD);
        }
    }

    // Snow-dusted pine forest
    for (pos, scale) in [
        (Vec3::new(-3.8, -0.05, -2.6), 1.05),
        (Vec3::new(3.6, -0.05, -3.2), 1.15),
        (Vec3::new(-4.4, -0.05, -8.2), 1.35),
        (Vec3::new(4.0, -0.05, -8.5), 1.25),
        (Vec3::new(-3.4, -0.05, -13.8), 1.45),
        (Vec3::new(3.5, -0.05, -14.2), 1.50),
        (Vec3::new(-6.6, 0.0, -11.0), 1.75),
        (Vec3::new(6.6, 0.0, -11.5), 1.65),
        (Vec3::new(-2.4, 0.0, -17.8), 1.80),
        (Vec3::new(2.6, 0.0, -18.0), 1.70),
    ] {
        add_pine_tree(&mut mb, pos, scale);
    }

    // Cheerful low-poly Snowman spectator positioned clearly to the left of the lamp posts!
    add_snowman(&mut mb, Vec3::new(-2.95, -0.02, -5.9), 0.48);
    // Giant candy canes + North Pole striped signpost
    add_giant_candy_cane(&mut mb, Vec3::new(2.55, -0.02, -6.4), -0.35);
    add_giant_candy_cane(&mut mb, Vec3::new(-2.45, -0.02, -11.4), 0.35);

    // Wrapped gifts
    add_gift_box(&mut mb, Vec3::new(-2.15, 0.19, -13.9), 0.38, CANDY_RED, GOLD);
    add_gift_box(&mut mb, Vec3::new(2.25, 0.23, -13.6), 0.46, PINE_MID, CANDY_RED);
    add_gift_box(&mut mb, Vec3::new(2.05, 0.16, -2.0), 0.32, [0.22, 0.56, 0.88], GOLD);

    mb.build()
}

fn build_pine_lodge_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_night_sky_stars(&mut mb, Vec3::new(-11.2, 8.6, -30.0), [1.0, 0.94, 0.72]);
    let palette = [
        [1.0, 0.25, 0.28],
        [1.0, 0.82, 0.25],
        [0.24, 0.92, 0.55],
        [0.42, 0.85, 1.0],
    ];
    let mut idx = 0;
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 1.62, 1.56, pz), 0.09, 1, palette[idx % 4]);
            idx += 1;
        }
    }
    let back_z = PIT_BACK_Z + 0.14;
    for i in 0..7 {
        let t = (i as f32) / 6.0;
        let x = -1.32 + t * 2.64;
        let sag = (t * std::f32::consts::PI).sin() * 0.16;
        mb.add_icosphere(Vec3::new(x, 1.92 - sag, back_z), 0.072, 1, palette[i % 4]);
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 2: GLACIER ICE CAVERN
// ---------------------------------------------------------------------------
fn build_glacier_cavern_world(oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Frozen glacier floor + glacial snow ridges + jagged icy mountain range
    mb.add_box(Vec3::new(0.0, -0.22, -8.5), Vec3::new(46.0, 0.32, 42.0), [0.64, 0.80, 0.95]);
    add_horizon_mountains(&mut mb, [0.16, 0.30, 0.56], ICE_PALE);

    for (pos, r_bot, r_top, h) in [
        (Vec3::new(-5.5, -0.06, -4.0), 3.6, 1.8, 0.55),
        (Vec3::new(5.6, -0.06, -5.2), 3.8, 2.0, 0.62),
        (Vec3::new(-6.0, -0.06, -13.5), 4.2, 2.1, 0.80),
        (Vec3::new(6.2, -0.06, -14.0), 4.2, 2.1, 0.82),
        (Vec3::new(0.0, -0.06, -24.5), 10.0, 5.5, 1.25),
    ] {
        mb.add_cylinder(pos, r_bot, r_top, h, 6, ICE_MID);
    }

    // Frosted glacial ice lane: glassy cyan front, crisp snow-frosted dry backend
    add_zoned_lane_planks(
        &mut mb,
        oil_end_z,
        ICE_PALE,
        [0.64, 0.86, 0.98],
        [0.84, 0.95, 1.0],
        ICE_PALE,
    );
    add_lane_gutters_and_pit(&mut mb, [0.10, 0.18, 0.34]);
    add_lane_arrows(&mut mb, [0.35, 0.88, 1.0], AURORA_VIOLET, oil_end_z);

    // Frosted crystal-blue & ice-white curbs
    add_striped_rails(&mut mb, ICE_DEEP, ICE_PALE);

    // Jagged Glacier Ice Cavern Arch behind the pin deck
    let back_z = PIT_BACK_Z - 0.25;
    mb.add_box(Vec3::new(0.0, 0.95, back_z), Vec3::new(3.4, 2.1, 0.40), [0.14, 0.28, 0.48]);
    mb.add_box(
        Vec3::new(0.0, 0.85, back_z + 0.21),
        Vec3::new(2.8, 1.65, 0.06),
        [0.10, 0.20, 0.40],
    );
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_cylinder(
            Vec3::new(side * 1.56, 0.0, back_z + 0.20),
            0.34,
            0.16,
            2.55,
            5,
            ICE_MID,
        );
    }
    mb.add_box(Vec3::new(0.0, 2.28, back_z + 0.22), Vec3::new(3.45, 0.34, 0.55), ICE_PALE);
    for i in -3_i32..=3 {
        let ix = (i as f32) * 0.40;
        let len = 0.28 + ((i.abs() % 2) as f32) * 0.18;
        let icicle = Mat4::from_translation(Vec3::new(ix, 2.12, back_z + 0.36))
            * Mat4::from_rotation_x(std::f32::consts::PI);
        mb.add_cylinder_transformed(icicle, 0.055, 0.0, len, 4, CRYSTAL_GLOW);
    }

    // Towering faceted Ice Crystal Stalagmites flanking the cavern
    for (pos, scale, tilt) in [
        (Vec3::new(-3.1, -0.05, -2.2), 1.15, 0.14),
        (Vec3::new(3.2, -0.05, -3.0), 1.25, -0.16),
        (Vec3::new(-3.7, -0.05, -7.4), 1.55, 0.12),
        (Vec3::new(3.8, -0.05, -8.2), 1.48, -0.14),
        (Vec3::new(-3.2, -0.05, -13.6), 1.75, 0.18),
        (Vec3::new(3.4, -0.05, -14.0), 1.80, -0.18),
        (Vec3::new(-5.8, 0.0, -10.8), 2.15, 0.10),
        (Vec3::new(6.0, 0.0, -11.4), 2.05, -0.12),
        (Vec3::new(-2.4, 0.0, -18.0), 2.25, 0.08),
        (Vec3::new(2.6, 0.0, -18.2), 2.15, -0.08),
    ] {
        add_ice_crystal_cluster(&mut mb, pos, scale, tilt);
    }

    // Ice lantern pedestals
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_cylinder(Vec3::new(side * 1.62, 0.0, pz), 0.10, 0.05, 1.38, 5, ICE_DEEP);
        }
    }

    mb.build()
}

fn build_glacier_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_night_sky_stars(&mut mb, Vec3::new(11.4, 8.8, -30.0), [0.82, 0.94, 1.0]);
    // High-contrast aurora crystal hues so every lantern pops vividly against the snowfield
    let palette = [
        [0.98, 0.24, 0.84], // Vivid magenta
        [0.62, 0.26, 1.00], // Deep aurora violet
        [0.12, 0.95, 0.82], // Electric glacier teal
        [0.26, 0.56, 1.00], // Bright sapphire
    ];
    let mut idx = 0;
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 1.62, 1.52, pz), 0.115, 0, palette[idx % 4]);
            idx += 1;
        }
    }
    mb.add_icosphere(Vec3::new(0.0, 2.58, PIT_BACK_Z + 0.20), 0.24, 0, CRYSTAL_GLOW);
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 3: SANTA'S WORKSHOP DECK (Cozy Enclosed Toy Factory!)
// ---------------------------------------------------------------------------
fn build_workshop_world(oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Warm cozy workshop timber floor + crimson festive carpet runners
    mb.add_box(Vec3::new(0.0, -0.22, -7.5), Vec3::new(20.0, 0.32, 26.0), [0.28, 0.16, 0.11]);
    mb.add_box(Vec3::new(-3.8, -0.055, -7.0), Vec3::new(3.8, 0.03, 21.0), [0.54, 0.11, 0.15]);
    mb.add_box(Vec3::new(3.8, -0.055, -7.0), Vec3::new(3.8, 0.03, 21.0), [0.54, 0.11, 0.15]);

    // Cozy enclosing log-cabin workshop walls on left, right, and back!
    let wall_timber = [0.34, 0.19, 0.12];
    let wall_wainscot = [0.46, 0.12, 0.15];
    for side in [-1.0_f32, 1.0_f32] {
        let wx = side * 6.8;
        mb.add_box(Vec3::new(wx, 2.5, -7.5), Vec3::new(0.45, 5.2, 26.0), wall_timber);
        mb.add_box(Vec3::new(wx - side * 0.20, 0.9, -7.5), Vec3::new(0.12, 1.8, 25.5), wall_wainscot);
        // Timber wall pillars & 4-pane window frames
        for &wz in &[-2.5_f32, -8.0, -13.5] {
            mb.add_box(Vec3::new(wx - side * 0.25, 2.4, wz), Vec3::new(0.35, 5.0, 0.35), WOOD_DARK);
        }
        for &wz in &[-5.1_f32, -10.6] {
            // Outer dark timber frame recessed against wall
            mb.add_box(
                Vec3::new(wx - side * 0.26, 2.85, wz),
                Vec3::new(0.14, 1.55, 1.85),
                WOOD_DARK,
            );
            // Crossed 4-pane mullions cleanly proud of the glass pane
            mb.add_box(
                Vec3::new(wx - side * 0.42, 2.85, wz),
                Vec3::new(0.05, 1.40, 0.09),
                WOOD_DARK,
            );
            mb.add_box(
                Vec3::new(wx - side * 0.42, 2.85, wz),
                Vec3::new(0.05, 0.09, 1.70),
                WOOD_DARK,
            );
        }
    }
    // Back timber workshop wall with festive wainscot, 4-pane window frames & overhead rafters
    mb.add_box(Vec3::new(0.0, 2.8, -19.2), Vec3::new(14.2, 6.0, 0.5), wall_timber);
    mb.add_box(Vec3::new(0.0, 1.0, -18.9), Vec3::new(13.8, 2.0, 0.15), wall_wainscot);
    for &bx in &[-4.4_f32, 4.4] {
        mb.add_box(Vec3::new(bx, 3.0, -18.90), Vec3::new(2.10, 1.70, 0.12), WOOD_DARK);
        mb.add_box(Vec3::new(bx, 3.0, -18.74), Vec3::new(0.10, 1.55, 0.05), WOOD_DARK);
        mb.add_box(Vec3::new(bx, 3.0, -18.74), Vec3::new(1.95, 0.10, 0.05), WOOD_DARK);
    }
    // Overhead workshop ceiling beams framing the top of the hall
    for &rz in &[-3.5_f32, -9.5, -15.5] {
        mb.add_box(Vec3::new(0.0, 5.25, rz), Vec3::new(14.0, 0.32, 0.32), WOOD_DARK);
    }

    // Grippy antique oak & walnut planks (early dry-backend visual transition!)
    add_zoned_lane_planks(&mut mb, oil_end_z, OAK_WARM, WALNUT, [0.78, 0.56, 0.30], OAK_WARM);
    add_lane_gutters_and_pit(&mut mb, [0.16, 0.09, 0.08]);
    add_lane_arrows(&mut mb, GOLD, CANDY_RED, oil_end_z);

    // Festive red-and-gold workshop rail bumpers
    add_striped_rails(&mut mb, CANDY_RED, GOLD);

    // Cozy Santa's Workshop Hearth & Toy Archway
    let back_z = PIT_BACK_Z - 0.25;
    mb.add_box(Vec3::new(0.0, 1.25, back_z), Vec3::new(4.4, 2.6, 0.40), [0.44, 0.12, 0.14]);
    mb.add_box(
        Vec3::new(0.0, 0.85, back_z + 0.21),
        Vec3::new(2.75, 1.65, 0.06),
        [0.24, 0.08, 0.08],
    );
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.56, 1.20, back_z + 0.22),
            Vec3::new(0.30, 2.45, 0.36),
            WOOD_DARK,
        );
        mb.add_box(
            Vec3::new(side * 1.56, 2.38, back_z + 0.22),
            Vec3::new(0.38, 0.16, 0.44),
            GOLD,
        );
    }
    mb.add_box(Vec3::new(0.0, 2.18, back_z + 0.32), Vec3::new(3.4, 0.32, 0.38), PINE_DARK);
    mb.add_icosphere(Vec3::new(0.0, 2.38, back_z + 0.55), 0.24, 0, GOLD);

    // Giant Peppermint Lollipop Posts lining the lane
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 1.62;
            mb.add_cylinder(Vec3::new(px, 0.0, pz), 0.05, 0.05, 1.38, 6, CANDY_WHITE);
            mb.add_box(Vec3::new(px, 1.40, pz), Vec3::new(0.16, 0.06, 0.16), GOLD);
        }
    }

    // Oversized Wrapped Gift Towers & Toy Drums flanking the alley
    add_gift_box(&mut mb, Vec3::new(-2.8, 0.42, -3.2), 0.84, CANDY_RED, GOLD);
    add_gift_box(&mut mb, Vec3::new(-2.8, 1.08, -3.2), 0.52, PINE_MID, CANDY_WHITE);
    add_gift_box(&mut mb, Vec3::new(2.9, 0.46, -3.8), 0.92, [0.18, 0.48, 0.82], GOLD);
    add_gift_box(&mut mb, Vec3::new(2.9, 1.18, -3.8), 0.54, CANDY_RED, CANDY_WHITE);

    add_gift_box(&mut mb, Vec3::new(-3.2, 0.52, -8.2), 1.04, PINE_DARK, GOLD);
    add_gift_box(&mut mb, Vec3::new(-3.2, 1.34, -8.2), 0.62, [0.76, 0.24, 0.54], GOLD);
    add_gift_box(&mut mb, Vec3::new(3.3, 0.50, -8.6), 1.00, CANDY_RED, CANDY_WHITE);
    add_gift_box(&mut mb, Vec3::new(3.3, 1.28, -8.6), 0.58, GOLD, CANDY_RED);

    // Extra toy stacks along outer workshop walls so the room feels bustling & cozy
    add_gift_box(&mut mb, Vec3::new(-5.1, 0.60, -5.8), 1.20, [0.22, 0.52, 0.82], CANDY_WHITE);
    add_gift_box(&mut mb, Vec3::new(5.2, 0.60, -6.2), 1.20, PINE_MID, GOLD);
    add_giant_candy_cane(&mut mb, Vec3::new(-4.8, -0.02, -11.5), 0.4);
    add_giant_candy_cane(&mut mb, Vec3::new(4.9, -0.02, -11.8), -0.4);

    // Indoor decorated Christmas trees in back corners
    add_pine_tree(&mut mb, Vec3::new(-3.8, -0.05, -14.2), 1.45);
    add_pine_tree(&mut mb, Vec3::new(3.9, -0.05, -14.4), 1.50);
    add_gift_box(&mut mb, Vec3::new(-2.3, 0.26, -13.5), 0.52, GOLD, CANDY_RED);
    add_gift_box(&mut mb, Vec3::new(2.3, 0.28, -13.4), 0.56, PINE_MID, GOLD);

    mb.build()
}

fn build_workshop_lights() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Warm glowing amber cottage windows cleanly offset between frame and mullions (zero z-fighting)
    for side in [-1.0_f32, 1.0_f32] {
        let wx = side * 6.44;
        for &wz in &[-5.1_f32, -10.6] {
            mb.add_box(Vec3::new(wx, 2.85, wz), Vec3::new(0.06, 1.32, 1.60), [1.0, 0.80, 0.38]);
        }
    }
    for &bx in &[-4.4_f32, 4.4] {
        mb.add_box(Vec3::new(bx, 3.0, -18.81), Vec3::new(1.88, 1.48, 0.06), [1.0, 0.80, 0.38]);
    }

    let palette = [[1.0, 0.78, 0.24], [1.0, 0.34, 0.24]];
    let mut idx = 0;
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 1.62, 1.54, pz), 0.11, 1, palette[idx % 2]);
            idx += 1;
        }
    }
    // Warm golden garland bulbs across the workshop arch
    let back_z = PIT_BACK_Z + 0.18;
    for i in 0..9 {
        let t = (i as f32) / 8.0;
        let x = -1.45 + t * 2.90;
        let sag = (t * std::f32::consts::PI).sin() * 0.14;
        mb.add_icosphere(Vec3::new(x, 2.02 - sag, back_z), 0.068, 1, [1.0, 0.84, 0.32]);
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// SHARED LANE & PROP BUILDERS
// ---------------------------------------------------------------------------
fn add_zoned_lane_planks(
    mb: &mut MeshBuilder,
    oil_end_z: f32,
    oil_a: [f32; 3],
    oil_b: [f32; 3],
    dry_a: [f32; 3],
    dry_b: [f32; 3],
) {
    let start_z = 3.0_f32;
    let end_z = -15.05_f32;
    let split_z = oil_end_z.clamp(end_z + 2.0, start_z - 2.0);
    let front_len = start_z - split_z;
    let front_center = (start_z + split_z) * 0.5;
    let back_len = split_z - end_z;
    let back_center = (split_z + end_z) * 0.5;

    let planks = 8;
    let plank_w = (LANE_HALF_WIDTH * 2.0) / (planks as f32);
    for i in 0..planks {
        let x = -LANE_HALF_WIDTH + plank_w * (i as f32 + 0.5);
        let col_front = if i % 2 == 0 { oil_a } else { oil_b };
        let col_back = if i % 2 == 0 { dry_a } else { dry_b };
        mb.add_box(
            Vec3::new(x, -0.04, front_center),
            Vec3::new(plank_w - 0.004, 0.08, front_len),
            col_front,
        );
        mb.add_box(
            Vec3::new(x, -0.04, back_center),
            Vec3::new(plank_w - 0.004, 0.08, back_len),
            col_back,
        );
    }
}

fn add_lane_gutters_and_pit(mb: &mut MeshBuilder, gutter_col: [f32; 3]) {
    let lane_len = 18.05;
    let lane_center_z = -6.025;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * GUTTER_CENTER_X, -0.085, lane_center_z),
            Vec3::new(0.38, 0.06, lane_len),
            gutter_col,
        );
    }
    mb.add_box(
        Vec3::new(0.0, -0.075, PIT_BACK_Z - 0.1),
        Vec3::new(PIT_HALF_WIDTH * 2.0, 0.05, 0.75),
        gutter_col,
    );
}

fn add_lane_arrows(mb: &mut MeshBuilder, foul_col: [f32; 3], arrow_col: [f32; 3], oil_end_z: f32) {
    mb.add_box(
        Vec3::new(0.0, 0.003, 0.0),
        Vec3::new(LANE_HALF_WIDTH * 2.0, 0.006, 0.08),
        foul_col,
    );
    // Subtle oil-breakpoint line markers at outer edges of the lane so skilled players can read the hook zone!
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * (LANE_HALF_WIDTH - 0.11), 0.004, oil_end_z),
            Vec3::new(0.18, 0.005, 0.05),
            arrow_col,
        );
    }
    for i in -2_i32..=2 {
        let ax = (i as f32) * 0.32;
        let az = -3.4 - (i.abs() as f32) * 0.28;
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(ax, 0.004, az))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Vec3::new(0.11, 0.006, 0.11),
            arrow_col,
        );
    }
}

fn add_striped_rails(mb: &mut MeshBuilder, col_a: [f32; 3], col_b: [f32; 3]) {
    let lane_len = 18.05;
    let rail_segments = 18;
    let seg_len = lane_len / (rail_segments as f32);
    for side in [-1.0_f32, 1.0_f32] {
        let rx = side * (PIT_HALF_WIDTH + 0.08);
        for s in 0..rail_segments {
            let rz = 3.0 - (s as f32 + 0.5) * seg_len;
            let col = if s % 2 == 0 { col_a } else { col_b };
            mb.add_box(
                Vec3::new(rx, 0.09, rz),
                Vec3::new(0.16, 0.22, seg_len - 0.01),
                col,
            );
        }
    }
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
    mb.add_cylinder(base, 0.13 * scale, 0.10 * scale, 0.55 * scale, 5, WOOD_DARK);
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

fn add_snowman(mb: &mut MeshBuilder, base: Vec3, yaw: f32) {
    let rot = Mat4::from_translation(base) * Mat4::from_rotation_y(yaw);
    let mut tmp = MeshBuilder::new();
    // 3 stacked snowballs
    tmp.add_icosphere(Vec3::new(0.0, 0.34, 0.0), 0.38, 1, SNOW_WHITE);
    tmp.add_icosphere(Vec3::new(0.0, 0.84, 0.0), 0.28, 1, SNOW_WHITE);
    tmp.add_icosphere(Vec3::new(0.0, 1.24, 0.0), 0.20, 1, SNOW_WHITE);
    // Crimson scarf
    tmp.add_cylinder(Vec3::new(0.0, 1.03, 0.0), 0.22, 0.20, 0.08, 7, CANDY_RED);
    // Carrot nose + coal eyes & buttons
    let nose = Mat4::from_translation(Vec3::new(0.0, 1.24, 0.18))
        * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    tmp.add_cylinder_transformed(nose, 0.036, 0.0, 0.16, 5, [0.96, 0.48, 0.10]);
    for sx in [-0.07_f32, 0.07] {
        tmp.add_icosphere(Vec3::new(sx, 1.30, 0.17), 0.024, 0, DARK_BOOT);
    }
    for by in [0.76_f32, 0.88] {
        tmp.add_icosphere(Vec3::new(0.0, by, 0.26), 0.028, 0, DARK_BOOT);
    }
    // Jaunty top hat
    tmp.add_cylinder(Vec3::new(0.0, 1.39, 0.0), 0.24, 0.24, 0.04, 7, DARK_BOOT);
    tmp.add_cylinder(Vec3::new(0.0, 1.43, 0.0), 0.16, 0.17, 0.26, 7, DARK_BOOT);
    tmp.add_cylinder(Vec3::new(0.0, 1.43, 0.0), 0.168, 0.168, 0.055, 7, CANDY_RED);
    // Stick arms waving happily
    for side in [-1.0_f32, 1.0_f32] {
        let arm = Mat4::from_translation(Vec3::new(side * 0.24, 0.90, 0.0))
            * Mat4::from_rotation_z(side * -1.05);
        tmp.add_cylinder_transformed(arm, 0.022, 0.014, 0.42, 4, WOOD_DARK);
    }
    mb.add_mesh(&tmp.build(), rot);
}

fn add_giant_candy_cane(mb: &mut MeshBuilder, base: Vec3, yaw: f32) {
    let rot = Mat4::from_translation(base) * Mat4::from_rotation_y(yaw);
    let mut tmp = MeshBuilder::new();
    for i in 0..6 {
        let col = if i % 2 == 0 { CANDY_RED } else { CANDY_WHITE };
        tmp.add_cylinder(Vec3::new(0.0, (i as f32) * 0.22, 0.0), 0.065, 0.065, 0.225, 6, col);
    }
    // Curved cane hook at top
    let crook1 = Mat4::from_translation(Vec3::new(0.06, 1.38, 0.0)) * Mat4::from_rotation_z(-0.75);
    tmp.add_cylinder_transformed(crook1, 0.062, 0.062, 0.22, 6, CANDY_RED);
    let crook2 = Mat4::from_translation(Vec3::new(0.22, 1.44, 0.0)) * Mat4::from_rotation_z(-1.75);
    tmp.add_cylinder_transformed(crook2, 0.060, 0.060, 0.22, 6, CANDY_WHITE);
    let crook3 = Mat4::from_translation(Vec3::new(0.32, 1.32, 0.0)) * Mat4::from_rotation_z(-2.65);
    tmp.add_cylinder_transformed(crook3, 0.058, 0.055, 0.20, 6, CANDY_RED);
    mb.add_mesh(&tmp.build(), rot);
}

fn add_ice_crystal_cluster(mb: &mut MeshBuilder, base: Vec3, scale: f32, tilt: f32) {
    let main_x = Mat4::from_translation(base) * Mat4::from_rotation_z(tilt);
    mb.add_cylinder_transformed(main_x, 0.42 * scale, 0.0, 2.25 * scale, 5, ICE_MID);
    let side_a = Mat4::from_translation(base + Vec3::new(0.32 * scale, 0.0, 0.22 * scale))
        * Mat4::from_rotation_z(tilt - 0.28);
    mb.add_cylinder_transformed(side_a, 0.26 * scale, 0.0, 1.45 * scale, 5, ICE_PALE);
    let side_b = Mat4::from_translation(base + Vec3::new(-0.28 * scale, 0.0, -0.18 * scale))
        * Mat4::from_rotation_z(tilt + 0.30);
    mb.add_cylinder_transformed(side_b, 0.22 * scale, 0.0, 1.15 * scale, 5, ICE_DEEP);
}

fn add_gift_box(
    mb: &mut MeshBuilder,
    center: Vec3,
    size: f32,
    box_col: [f32; 3],
    ribbon_col: [f32; 3],
) {
    mb.add_box(center, Vec3::splat(size), box_col);
    mb.add_box(
        center,
        Vec3::new(size + 0.02, size + 0.02, size * 0.2),
        ribbon_col,
    );
    mb.add_box(
        center,
        Vec3::new(size * 0.2, size + 0.02, size + 0.02),
        ribbon_col,
    );
}
