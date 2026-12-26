use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::levels::{AlleyId, ElevationProfile, LaneLayout, MogulBump};
use crate::sim::{BALL_RADIUS, GUTTER_CENTER_X, LANE_HALF_WIDTH, PIT_HALF_WIDTH};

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
const CANDY_PINK: [f32; 3] = [0.98, 0.44, 0.66];
const MINT_LIGHT: [f32; 3] = [0.68, 0.94, 0.84];
const MINT_MID: [f32; 3] = [0.52, 0.86, 0.74];
const MINT_DRY: [f32; 3] = [0.82, 0.98, 0.90];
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
const ALPINE_BLUE: [f32; 3] = [0.18, 0.46, 0.88];

pub struct AlleySceneMeshes {
    pub world: MeshData,
    pub lights: MeshData,
    pub aurora: MeshData,
    pub ball: MeshData,
}

pub struct ElfMeshSet {
    pub body: MeshData,
    pub left_arm: MeshData,
    pub right_arm: MeshData,
}

pub const LEFT_SHOULDER: Vec3 = Vec3::new(-0.115, 0.40, 0.01);
pub const RIGHT_SHOULDER: Vec3 = Vec3::new(0.115, 0.40, 0.01);

pub fn build_alley_scene(alley: AlleyId) -> AlleySceneMeshes {
    let layout = alley.layout();
    let oil_z = alley.oil_profile().oil_end_z;
    let moguls = alley.moguls();
    match alley {
        AlleyId::PineLodge => AlleySceneMeshes {
            world: build_pine_lodge_world(&layout, oil_z),
            lights: build_pine_lodge_lights(&layout),
            aurora: build_tapered_aurora([0.18, 0.96, 0.64], [0.24, 0.78, 1.0], 5.4),
            ball: build_bowling_ball(alley),
        },
        AlleyId::GlacierCavern => AlleySceneMeshes {
            world: build_glacier_cavern_world(&layout, oil_z),
            lights: build_glacier_lights(&layout),
            aurora: build_tapered_aurora([0.74, 0.34, 1.0], [0.22, 0.96, 0.95], 5.4),
            ball: build_bowling_ball(alley),
        },
        AlleyId::SantasWorkshop => AlleySceneMeshes {
            world: build_workshop_world(&layout, oil_z),
            lights: build_workshop_lights(&layout),
            aurora: MeshData::default(),
            ball: build_bowling_ball(alley),
        },
        AlleyId::CandyRamps => AlleySceneMeshes {
            world: build_candy_ramps_world(&layout, oil_z),
            lights: build_candy_ramps_lights(&layout),
            aurora: build_tapered_aurora([1.0, 0.42, 0.74], [0.34, 0.96, 0.78], 5.4),
            ball: build_bowling_ball(alley),
        },
        AlleyId::AlpineMoguls => AlleySceneMeshes {
            world: build_alpine_moguls_world(&layout, &moguls, oil_z),
            lights: build_alpine_moguls_lights(&layout),
            aurora: build_tapered_aurora([1.0, 0.64, 0.36], [0.46, 0.78, 1.0], 6.4),
            ball: build_bowling_ball(alley),
        },
        AlleyId::SkiJump => AlleySceneMeshes {
            world: build_ski_jump_world(&layout, oil_z),
            lights: build_ski_jump_lights(&layout),
            aurora: build_tapered_aurora([0.24, 0.98, 0.74], [1.0, 0.80, 0.30], 7.2),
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

    for side in [-1.0_f32, 1.0_f32] {
        body.add_box(
            Vec3::new(side * 0.055, 0.04, 0.02),
            Vec3::new(0.075, 0.08, 0.12),
            DARK_BOOT,
        );
        body.add_icosphere(Vec3::new(side * 0.055, 0.055, 0.082), 0.028, 0, GOLD);
    }

    body.add_cylinder(Vec3::new(-0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);
    body.add_cylinder(Vec3::new(0.052, 0.08, 0.0), 0.032, 0.034, 0.11, 6, CANDY_WHITE);

    body.add_cylinder(Vec3::new(0.0, 0.175, 0.0), 0.140, 0.132, 0.032, 7, CANDY_WHITE);
    body.add_cylinder(Vec3::new(0.0, 0.20, 0.0), 0.132, 0.095, 0.23, 7, tunic);

    body.add_cylinder(Vec3::new(0.0, 0.25, 0.0), 0.130, 0.124, 0.045, 7, DARK_BOOT);
    body.add_box(Vec3::new(0.0, 0.272, 0.122), Vec3::new(0.068, 0.055, 0.03), GOLD);

    body.add_cylinder(Vec3::new(0.0, 0.415, 0.0), 0.106, 0.086, 0.045, 7, scarf);
    body.add_icosphere(Vec3::new(0.0, 0.535, 0.0), 0.106, 1, SKIN);

    for side in [-1.0_f32, 1.0_f32] {
        let ear_xform =
            Mat4::from_translation(Vec3::new(side * 0.096, 0.54, -0.005)) * Mat4::from_rotation_z(side * -1.25);
        body.add_cylinder_transformed(ear_xform, 0.028, 0.0, 0.088, 4, SKIN);
    }

    body.add_icosphere(Vec3::new(0.0, 0.525, 0.104), 0.022, 0, ROSY);
    body.add_icosphere(Vec3::new(-0.056, 0.515, 0.088), 0.018, 0, [0.96, 0.58, 0.58]);
    body.add_icosphere(Vec3::new(0.056, 0.515, 0.088), 0.018, 0, [0.96, 0.58, 0.58]);
    body.add_box(
        Vec3::new(-0.038, 0.556, 0.095),
        Vec3::new(0.022, 0.024, 0.022),
        DARK_BOOT,
    );
    body.add_box(
        Vec3::new(0.038, 0.556, 0.095),
        Vec3::new(0.022, 0.024, 0.022),
        DARK_BOOT,
    );

    match archetype % 5 {
        2 => {
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.114, 0.105, 0.05, 7, CANDY_RED);
            body.add_icosphere(Vec3::new(0.0, 0.67, 0.0), 0.095, 1, hat);
            body.add_icosphere(Vec3::new(0.0, 0.77, 0.0), 0.038, 0, CANDY_RED);
            for side in [-1.0_f32, 1.0_f32] {
                body.add_icosphere(Vec3::new(side * 0.112, 0.545, 0.0), 0.038, 0, CANDY_RED);
            }
        }
        3 => {
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.112, 0.108, 0.04, 7, CANDY_RED);
            for (side, col) in [(-1.0_f32, CANDY_RED), (1.0_f32, [0.14, 0.62, 0.34])] {
                let prong =
                    Mat4::from_translation(Vec3::new(side * 0.035, 0.635, 0.0)) * Mat4::from_rotation_z(side * -0.52);
                body.add_cylinder_transformed(prong, 0.068, 0.0, 0.22, 5, col);
                let bell = prong.transform_point3(Vec3::new(0.0, 0.225, 0.0));
                body.add_icosphere(bell, 0.034, 0, GOLD);
            }
        }
        4 => {
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.110, 0.104, 0.04, 7, CANDY_RED);
            for side in [-1.0_f32, 1.0_f32] {
                let main_antler =
                    Mat4::from_translation(Vec3::new(side * 0.055, 0.63, 0.0)) * Mat4::from_rotation_z(side * -0.35);
                body.add_cylinder_transformed(main_antler, 0.018, 0.012, 0.19, 5, hat);
                let tine = main_antler
                    * Mat4::from_translation(Vec3::new(0.0, 0.09, 0.0))
                    * Mat4::from_rotation_z(side * 0.65);
                body.add_cylinder_transformed(tine, 0.012, 0.008, 0.085, 4, hat);
            }
        }
        _ => {
            body.add_cylinder(Vec3::new(0.0, 0.60, 0.0), 0.114, 0.108, 0.042, 7, CANDY_WHITE);
            let hat_xform = Mat4::from_translation(Vec3::new(0.0, 0.638, 0.0))
                * Mat4::from_rotation_z(-0.22)
                * Mat4::from_rotation_x(-0.12);
            body.add_cylinder_transformed(hat_xform, 0.095, 0.0, 0.245, 6, hat);
            let pom_pos = hat_xform.transform_point3(Vec3::new(0.0, 0.25, 0.0));
            body.add_icosphere(pom_pos, 0.038, 0, CANDY_WHITE);
        }
    }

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

/// Interactive hazard mesh 1: Bouncy red-and-white peppermint pinball bumper!
pub fn build_peppermint_bumper() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.21, 0.20, 0.10, 10, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.10, 0.0), 0.225, 0.225, 0.11, 10, CANDY_WHITE);
    mb.add_cylinder(Vec3::new(0.0, 0.21, 0.0), 0.20, 0.15, 0.08, 10, CANDY_RED);
    mb.add_icosphere(Vec3::new(0.0, 0.31, 0.0), 0.075, 1, GOLD);
    mb.build()
}

/// Interactive hazard mesh 2: Faceted glowing glacial ice-crystal bumper!
pub fn build_crystal_bumper() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.21, 0.19, 0.14, 6, ICE_DEEP);
    mb.add_cylinder(Vec3::new(0.0, 0.14, 0.0), 0.20, 0.0, 0.34, 6, CRYSTAL_GLOW);
    mb.add_icosphere(Vec3::new(0.0, 0.24, 0.0), 0.10, 0, [0.98, 0.28, 0.84]);
    mb.build()
}

/// Interactive hazard mesh 3: Sliding oversized wrapped gift blocker on wooden sleigh runners!
pub fn build_moving_gift_blocker() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Wooden sleigh runners
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 0.18, 0.025, 0.0),
            Vec3::new(0.05, 0.05, 0.34),
            WOOD_DARK,
        );
    }
    // Wrapped festive gift cube + gold ribbon + top bow
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.42, 0.34, 0.32), CANDY_RED);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.44, 0.36, 0.08), GOLD);
    mb.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.08, 0.36, 0.34), GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.42, 0.0), 0.075, 0, GOLD);
    mb.build()
}

/// Interactive hazard mesh 4: Glowing turbo chevron boost strip embedded on the lane!
pub fn build_turbo_boost_pad() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Glowing recessed backing strip
    mb.add_box(
        Vec3::new(0.0, 0.004, 0.0),
        Vec3::new(0.58, 0.008, 1.48),
        [0.10, 0.28, 0.48],
    );
    // 3 bright forward-pointing chevron arrows
    for &dz in &[0.42_f32, 0.0, -0.42] {
        for side in [-1.0_f32, 1.0_f32] {
            let xform = Mat4::from_translation(Vec3::new(side * 0.11, 0.010, dz)) * Mat4::from_rotation_y(side * -0.62);
            mb.add_box_transformed(xform, Vec3::new(0.24, 0.008, 0.075), CRYSTAL_GLOW);
        }
    }
    mb.build()
}

/// Striped candy-carnival 3D wedge launch ramp!
/// Origin at `(center_x, 0, z_start)`, climbing along `-Z` to `z = -length, y = height`.
pub fn build_candy_ramp_mesh(half_width: f32, length: f32, height: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let stripes = 5usize;

    // Striped inclined top deck (alternating pink & cream with bright gold launch lip)
    for s in 0..stripes {
        let t0 = (s as f32) / (stripes as f32);
        let t1 = ((s + 1) as f32) / (stripes as f32);
        let z0 = -t0 * length;
        let z1 = -t1 * length;
        let y0 = t0 * height + 0.004;
        let y1 = t1 * height + 0.004;
        let col = if s == stripes - 1 {
            GOLD
        } else if s % 2 == 0 {
            CANDY_PINK
        } else {
            CANDY_WHITE
        };
        mb.push_quad(
            Vec3::new(-half_width, y0, z0),
            Vec3::new(half_width, y0, z0),
            Vec3::new(half_width, y1, z1),
            Vec3::new(-half_width, y1, z1),
            col,
        );
    }

    // Solid peppermint-red wedge side cheeks (tiny front height keeps non-degenerate quad normals)
    let front_lip = 0.008;
    // Left (-X) cheek
    mb.push_quad(
        Vec3::new(-half_width, 0.0, -length),
        Vec3::new(-half_width, 0.0, 0.0),
        Vec3::new(-half_width, front_lip, 0.0),
        Vec3::new(-half_width, height + 0.004, -length),
        CANDY_RED,
    );
    // Right (+X) cheek
    mb.push_quad(
        Vec3::new(half_width, 0.0, 0.0),
        Vec3::new(half_width, 0.0, -length),
        Vec3::new(half_width, height + 0.004, -length),
        Vec3::new(half_width, front_lip, 0.0),
        CANDY_RED,
    );
    // Back (-Z) vertical drop face
    mb.push_quad(
        Vec3::new(half_width, 0.0, -length),
        Vec3::new(-half_width, 0.0, -length),
        Vec3::new(-half_width, height + 0.004, -length),
        Vec3::new(half_width, height + 0.004, -length),
        CANDY_RED,
    );

    // Subtle raised gold launch rails flanking the sloped edges so the ramp pops from down-lane!
    let slope_len = (length * length + height * height).sqrt();
    let pitch = (height / length).atan();
    for side in [-1.0_f32, 1.0_f32] {
        let rx = side * (half_width - 0.022);
        let rail_xform =
            Mat4::from_translation(Vec3::new(rx, height * 0.5 + 0.018, -length * 0.5)) * Mat4::from_rotation_x(pitch);
        mb.add_box_transformed(rail_xform, Vec3::new(0.044, 0.032, slope_len), GOLD);
    }

    mb.build()
}

pub struct AimGuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub bead_outer: MeshData,
    pub bead_inner: MeshData,
    pub target_outer: MeshData,
    pub target_inner: MeshData,
}

/// High-contrast 3D aiming guide kit: every bright luminous indicator is framed by a dark
/// obsidian rim so Position / Direction / Spin / Power read crisply over snow, ice, mint, wood, or sky!
pub fn build_aim_guide_meshes() -> AimGuideMeshes {
    const RIM_DARK: [f32; 3] = [0.04, 0.06, 0.12];
    const CORE_WHITE: [f32; 3] = [1.0, 1.0, 1.0];

    // 1. Trajectory dash segment along Z (length = 1.0): dark outer casing + bright inner core
    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(Vec3::ZERO, Vec3::new(0.145, 0.042, 1.0), RIM_DARK);

    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::new(0.0, 0.008, 0.0), Vec3::new(0.076, 0.052, 0.90), CORE_WHITE);

    // 2. Junction / position bead: wide dark collar + bright spherical jewel core
    let mut bead_outer = MeshBuilder::new();
    bead_outer.add_cylinder(Vec3::new(0.0, -0.022, 0.0), 0.105, 0.095, 0.040, 10, RIM_DARK);
    bead_outer.add_icosphere(Vec3::ZERO, 0.074, 1, RIM_DARK);

    let mut bead_inner = MeshBuilder::new();
    bead_inner.add_icosphere(Vec3::new(0.0, 0.012, 0.0), 0.060, 1, CORE_WHITE);

    // 3. Landing target bullseye ring at the end of the predicted trajectory!
    let mut target_outer = MeshBuilder::new();
    let mut target_inner = MeshBuilder::new();
    let segs = 12usize;
    let ring_r = 0.255_f32;
    for i in 0..segs {
        let ang = (i as f32 + 0.5) * (std::f32::consts::TAU / segs as f32);
        let seg_len = 2.0 * ring_r * (std::f32::consts::PI / segs as f32) * 1.08;
        let xform =
            Mat4::from_translation(Vec3::new(ang.sin() * ring_r, 0.0, ang.cos() * ring_r)) * Mat4::from_rotation_y(ang);
        target_outer.add_box_transformed(xform, Vec3::new(seg_len, 0.046, 0.098), RIM_DARK);
        target_inner.add_box_transformed(
            xform * Mat4::from_translation(Vec3::new(0.0, 0.010, 0.0)),
            Vec3::new(seg_len * 0.92, 0.054, 0.048),
            CORE_WHITE,
        );
    }
    // Center bullseye dot inside the landing ring
    target_outer.add_cylinder(Vec3::new(0.0, -0.018, 0.0), 0.105, 0.095, 0.044, 10, RIM_DARK);
    target_inner.add_icosphere(Vec3::new(0.0, 0.016, 0.0), 0.068, 1, CORE_WHITE);

    AimGuideMeshes {
        dash_outer: dash_outer.build(),
        dash_inner: dash_inner.build(),
        bead_outer: bead_outer.build(),
        bead_inner: bead_inner.build(),
        target_outer: target_outer.build(),
        target_inner: target_inner.build(),
    }
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.036, 0, CANDY_WHITE);
    mb.build()
}

pub fn build_spark_particle() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.055, 0, CANDY_WHITE);
    mb.build()
}

fn build_bowling_ball(alley: AlleyId) -> MeshData {
    let mut mb = MeshBuilder::new();
    let hole_dir_1 = Vec3::new(0.18, 0.95, 0.24).normalize();
    let hole_dir_2 = Vec3::new(-0.18, 0.95, 0.24).normalize();
    let hole_dir_3 = Vec3::new(0.0, 0.88, -0.45).normalize();

    let (c_primary, c_ribbon, c_base) = match alley {
        AlleyId::PineLodge => ([0.86, 0.14, 0.22], [0.95, 0.78, 0.28], [0.14, 0.22, 0.44]),
        AlleyId::GlacierCavern => ([0.28, 0.86, 1.0], [0.92, 0.98, 1.0], [0.22, 0.16, 0.56]),
        AlleyId::SantasWorkshop => ([0.95, 0.72, 0.20], [0.96, 0.96, 0.96], [0.68, 0.11, 0.16]),
        AlleyId::CandyRamps => ([0.98, 0.34, 0.62], [0.98, 0.98, 0.99], [0.16, 0.76, 0.58]),
        AlleyId::AlpineMoguls => ([0.94, 0.22, 0.22], [0.98, 0.98, 1.0], [0.14, 0.36, 0.78]),
        AlleyId::SkiJump => ([0.98, 0.78, 0.18], [0.98, 0.98, 1.0], [0.84, 0.14, 0.24]),
    };

    mb.add_icosphere_colored(Vec3::ZERO, BALL_RADIUS, 2, |dir| {
        if dir.dot(hole_dir_1) > 0.965 || dir.dot(hole_dir_2) > 0.965 || dir.dot(hole_dir_3) > 0.955 {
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

fn build_tapered_aurora(col_a: [f32; 3], col_b: [f32; 3], base_y: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let layers = [
        (-20.0_f32, 20.0_f32, -33.0_f32, base_y, 3.6_f32, 0.0_f32),
        (-16.0_f32, 18.0_f32, -30.5_f32, base_y + 1.2, 2.7_f32, 1.7_f32),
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
            let z0 = z_base + (t0 * std::f32::consts::TAU + phase).sin() * 2.6;
            let z1 = z_base + (t1 * std::f32::consts::TAU + phase).sin() * 2.6;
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

fn add_horizon_mountains(mb: &mut MeshBuilder, rock_col: [f32; 3], cap_col: [f32; 3]) {
    let peaks = [
        (Vec3::new(-23.0, -0.3, -31.0), 6.8, 8.2),
        (Vec3::new(-15.5, -0.3, -34.0), 6.2, 9.6),
        (Vec3::new(-8.0, -0.3, -36.0), 5.8, 8.0),
        (Vec3::new(0.4, -0.3, -37.5), 6.4, 9.2),
        (Vec3::new(8.2, -0.3, -35.5), 5.8, 8.5),
        (Vec3::new(15.8, -0.3, -33.5), 6.4, 9.8),
        (Vec3::new(23.5, -0.3, -30.5), 6.8, 8.0),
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

fn add_night_sky_stars(mb: &mut MeshBuilder, moon_pos: Vec3, moon_col: [f32; 3]) {
    mb.add_icosphere(moon_pos, 0.95, 1, moon_col);
    let stars = [
        Vec3::new(-16.5, 10.2, -36.0),
        Vec3::new(-11.2, 12.4, -36.5),
        Vec3::new(-6.0, 11.6, -37.0),
        Vec3::new(-1.5, 13.1, -37.0),
        Vec3::new(4.4, 11.8, -36.5),
        Vec3::new(10.6, 12.8, -36.0),
        Vec3::new(16.8, 10.5, -36.0),
        Vec3::new(-13.4, 8.4, -35.5),
        Vec3::new(12.8, 8.8, -35.5),
    ];
    for s in stars {
        mb.add_icosphere(s, 0.12, 0, [1.0, 0.97, 0.86]);
    }
}

// ---------------------------------------------------------------------------
// ALLEY 1: NORTH POLE PINE LODGE (Classic 12.2m, Open Archway into Snowy Valley!)
// ---------------------------------------------------------------------------
fn build_pine_lodge_world(layout: &LaneLayout, oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Endless open snowy winter valley extending far past the back of the deck!
    mb.add_box(Vec3::new(0.0, -0.30, -16.0), Vec3::new(56.0, 0.32, 58.0), SNOW_WHITE);
    add_horizon_mountains(&mut mb, [0.16, 0.25, 0.42], SNOW_BLUE);

    for (pos, r_bot, r_top, h) in [
        (Vec3::new(-5.4, -0.14, -3.5), 3.3, 1.9, 0.32),
        (Vec3::new(5.5, -0.14, -5.0), 3.5, 2.1, 0.38),
        (Vec3::new(-6.2, -0.14, -14.5), 4.0, 2.2, 0.52),
        (Vec3::new(6.4, -0.14, -15.2), 4.0, 2.3, 0.56),
        (Vec3::new(-4.8, -0.14, -24.5), 4.5, 2.5, 0.65),
        (Vec3::new(5.2, -0.14, -25.0), 4.6, 2.6, 0.68),
    ] {
        mb.add_cylinder(pos, r_bot, r_top, h, 7, SNOW_BLUE);
    }

    add_curved_lane_planks(&mut mb, layout, oil_end_z, WOOD_LIGHT, WOOD_MID, WOOD_DRY, WOOD_LIGHT);
    add_curved_gutters(&mut mb, layout, GUTTER_DARK);
    add_curved_arrows(&mut mb, layout, CANDY_RED, GOLD, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, CANDY_RED, CANDY_WHITE);

    // OPEN timber archway (no backing wall — ball & elves fly straight through into the snow!)
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.54, 1.15, arch_z),
            Vec3::new(0.28, 2.45, 0.34),
            WOOD_DARK,
        );
        mb.add_box(
            Vec3::new(side * 1.54, 2.40, arch_z),
            Vec3::new(0.36, 0.14, 0.42),
            SNOW_WHITE,
        );
    }
    // Open gabled snowy roof beam spanning high above the pin deck
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.92, 2.45, arch_z)) * Mat4::from_rotation_z(0.34),
        Vec3::new(2.15, 0.22, 0.85),
        SNOW_WHITE,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.92, 2.45, arch_z)) * Mat4::from_rotation_z(-0.34),
        Vec3::new(2.15, 0.22, 0.85),
        SNOW_WHITE,
    );
    mb.add_box(Vec3::new(0.0, 2.02, arch_z), Vec3::new(3.15, 0.14, 0.24), WOOD_DARK);
    mb.add_icosphere(Vec3::new(0.0, 2.52, arch_z + 0.36), 0.22, 0, GOLD);

    // Fairy-light timber posts along lane
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            let px = cx + side * 1.66;
            mb.add_cylinder(Vec3::new(px, -0.14, pz), 0.055, 0.045, 1.60, 6, WOOD_DARK);
            mb.add_box(Vec3::new(px, 1.46, pz), Vec3::new(0.14, 0.06, 0.14), GOLD);
        }
    }

    // Snow-dusted pine forest framing the lane and the open yonder valley beyond
    for (pos, scale) in [
        (Vec3::new(-3.8, -0.14, -2.6), 1.05),
        (Vec3::new(3.6, -0.14, -3.2), 1.15),
        (Vec3::new(-4.5, -0.14, -8.2), 1.35),
        (Vec3::new(4.1, -0.14, -8.5), 1.25),
        (Vec3::new(-3.6, -0.14, -14.2), 1.45),
        (Vec3::new(3.7, -0.14, -14.6), 1.50),
        (Vec3::new(-6.8, -0.14, -11.5), 1.75),
        (Vec3::new(6.8, -0.14, -12.0), 1.65),
        (Vec3::new(-4.6, -0.14, -21.5), 1.85),
        (Vec3::new(4.8, -0.14, -22.2), 1.80),
    ] {
        add_pine_tree(&mut mb, pos, scale);
    }

    add_snowman(&mut mb, Vec3::new(-2.95, -0.14, -5.9), 0.48);
    add_giant_candy_cane(&mut mb, Vec3::new(2.55, -0.14, -6.4), -0.35);
    add_giant_candy_cane(&mut mb, Vec3::new(-2.45, -0.14, -11.4), 0.35);

    add_gift_box(&mut mb, Vec3::new(-2.25, 0.07, -13.9), 0.38, CANDY_RED, GOLD);
    add_gift_box(&mut mb, Vec3::new(2.35, 0.11, -13.6), 0.46, PINE_MID, CANDY_RED);
    add_gift_box(&mut mb, Vec3::new(2.05, 0.04, -2.0), 0.32, [0.22, 0.56, 0.88], GOLD);

    mb.build()
}

fn build_pine_lodge_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    add_night_sky_stars(&mut mb, Vec3::new(-12.2, 9.2, -35.0), [1.0, 0.94, 0.72]);
    let palette = [
        [1.0, 0.25, 0.28],
        [1.0, 0.82, 0.25],
        [0.24, 0.92, 0.55],
        [0.42, 0.85, 1.0],
    ];
    let mut idx = 0;
    for &pz in &[-1.5_f32, -5.5, -9.5, -13.2] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(cx + side * 1.66, 1.56, pz), 0.09, 1, palette[idx % 4]);
            idx += 1;
        }
    }
    let arch_z = layout.deck_end_z - 0.02;
    for i in 0..7 {
        let t = (i as f32) / 6.0;
        let x = -1.32 + t * 2.64;
        let sag = (t * std::f32::consts::PI).sin() * 0.14;
        mb.add_icosphere(Vec3::new(x, 1.94 - sag, arch_z), 0.072, 1, palette[i % 4]);
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 2: GLACIER CURVE (Long 14.8m Single Sweeping Curve + Open Tundra Arch!)
// ---------------------------------------------------------------------------
fn build_glacier_cavern_world(layout: &LaneLayout, oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_x = layout.pin_deck_x();

    // Endless open frozen glacier valley extending far into the yonder!
    mb.add_box(
        Vec3::new(0.0, -0.30, -18.0),
        Vec3::new(60.0, 0.32, 62.0),
        [0.64, 0.80, 0.95],
    );
    add_horizon_mountains(&mut mb, [0.16, 0.30, 0.56], ICE_PALE);

    for (pos, r_bot, r_top, h) in [
        (Vec3::new(-6.4, -0.14, -4.0), 3.6, 1.8, 0.55),
        (Vec3::new(6.4, -0.14, -6.5), 3.8, 2.0, 0.62),
        (Vec3::new(-7.8, -0.14, -15.5), 4.2, 2.1, 0.80),
        (Vec3::new(6.2, -0.14, -16.0), 4.2, 2.1, 0.82),
        (Vec3::new(-6.8, -0.14, -26.5), 5.2, 2.8, 1.05),
        (Vec3::new(5.4, -0.14, -27.0), 5.4, 3.0, 1.10),
    ] {
        mb.add_cylinder(pos, r_bot, r_top, h, 6, ICE_MID);
    }

    // Sweeping single-curve glacial ice lane!
    add_curved_lane_planks(
        &mut mb,
        layout,
        oil_end_z,
        ICE_PALE,
        [0.64, 0.86, 0.98],
        [0.84, 0.95, 1.0],
        ICE_PALE,
    );
    add_curved_gutters(&mut mb, layout, [0.10, 0.18, 0.34]);
    add_curved_arrows(&mut mb, layout, [0.35, 0.88, 1.0], AURORA_VIOLET, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, ICE_DEEP, ICE_PALE);

    // OPEN Jagged Glacier Ice Archway centered cleanly on the offset pin deck!
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_cylinder(
            Vec3::new(deck_x + side * 1.58, -0.14, arch_z),
            0.34,
            0.16,
            2.70,
            5,
            ICE_MID,
        );
    }
    mb.add_box(Vec3::new(deck_x, 2.30, arch_z), Vec3::new(3.50, 0.34, 0.52), ICE_PALE);
    for i in -3_i32..=3 {
        let ix = deck_x + (i as f32) * 0.40;
        let len = 0.26 + ((i.abs() % 2) as f32) * 0.18;
        let icicle =
            Mat4::from_translation(Vec3::new(ix, 2.14, arch_z + 0.14)) * Mat4::from_rotation_x(std::f32::consts::PI);
        mb.add_cylinder_transformed(icicle, 0.055, 0.0, len, 4, CRYSTAL_GLOW);
    }

    // Towering Ice Crystal Stalagmites hugging the curved canyon
    for (pz, side_off, scale, tilt) in [
        (-2.2_f32, -3.2_f32, 1.15, 0.14),
        (-3.2, 3.3, 1.25, -0.16),
        (-7.6, -3.8, 1.55, 0.12),
        (-8.6, 3.9, 1.48, -0.14),
        (-13.5, -3.5, 1.75, 0.18),
        (-14.2, 3.6, 1.80, -0.18),
        (-18.5, -4.6, 2.05, 0.10),
        (-19.2, 4.8, 2.00, -0.12),
        (-24.5, -6.2, 2.35, 0.08),
        (-25.0, 6.4, 2.25, -0.08),
    ] {
        let px = layout.center_x(pz) + side_off;
        add_ice_crystal_cluster(&mut mb, Vec3::new(px, -0.14, pz), scale, tilt);
    }

    // Ice lantern pedestals following the curve!
    for &pz in &[-1.8_f32, -5.6, -9.6, -13.6, -16.4] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_cylinder(Vec3::new(cx + side * 1.68, -0.14, pz), 0.10, 0.05, 1.54, 5, ICE_DEEP);
        }
    }

    mb.build()
}

fn build_glacier_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_x = layout.pin_deck_x();
    add_night_sky_stars(&mut mb, Vec3::new(12.4, 9.4, -35.0), [0.82, 0.94, 1.0]);
    let palette = [
        [0.98, 0.24, 0.84],
        [0.62, 0.26, 1.00],
        [0.12, 0.95, 0.82],
        [0.26, 0.56, 1.00],
    ];
    let mut idx = 0;
    for &pz in &[-1.8_f32, -5.6, -9.6, -13.6, -16.4] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(cx + side * 1.68, 1.54, pz), 0.115, 0, palette[idx % 4]);
            idx += 1;
        }
    }
    mb.add_icosphere(Vec3::new(deck_x, 2.62, layout.deck_end_z - 0.12), 0.24, 0, CRYSTAL_GLOW);
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 3: SANTA'S WORKSHOP SPRINT (Short 9.8m + Open Arch into Toy Loading Bay!)
// ---------------------------------------------------------------------------
fn build_workshop_world(layout: &LaneLayout, oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();

    // Extended warm timber hall floor so balls & elves roll cleanly past the open workshop arch!
    mb.add_box(
        Vec3::new(0.0, -0.30, -14.0),
        Vec3::new(22.0, 0.32, 42.0),
        [0.28, 0.16, 0.11],
    );
    mb.add_box(
        Vec3::new(-3.8, -0.135, -10.5),
        Vec3::new(3.8, 0.03, 30.0),
        [0.54, 0.11, 0.15],
    );
    mb.add_box(
        Vec3::new(3.8, -0.135, -10.5),
        Vec3::new(3.8, 0.03, 30.0),
        [0.54, 0.11, 0.15],
    );

    // Enclosing warm timber walls far back (z = -28) so the rear loading bay feels open & deep!
    let wall_timber = [0.34, 0.19, 0.12];
    let wall_wainscot = [0.46, 0.12, 0.15];
    for side in [-1.0_f32, 1.0_f32] {
        let wx = side * 6.8;
        mb.add_box(Vec3::new(wx, 2.5, -12.0), Vec3::new(0.45, 5.4, 38.0), wall_timber);
        mb.add_box(
            Vec3::new(wx - side * 0.20, 0.85, -12.0),
            Vec3::new(0.12, 1.9, 37.5),
            wall_wainscot,
        );
        for &wz in &[-2.5_f32, -8.0, -13.5, -19.0] {
            mb.add_box(
                Vec3::new(wx - side * 0.25, 2.4, wz),
                Vec3::new(0.35, 5.2, 0.35),
                WOOD_DARK,
            );
        }
        for &wz in &[-5.1_f32, -10.6, -16.1] {
            mb.add_box(
                Vec3::new(wx - side * 0.26, 2.85, wz),
                Vec3::new(0.14, 1.55, 1.85),
                WOOD_DARK,
            );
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
    // Far-back workshop wall well beyond the open pin-deck arch (15m behind the pins!)
    mb.add_box(Vec3::new(0.0, 2.8, -28.0), Vec3::new(14.2, 6.2, 0.5), wall_timber);
    mb.add_box(Vec3::new(0.0, 0.9, -27.7), Vec3::new(13.8, 2.1, 0.15), wall_wainscot);
    for &bx in &[-4.2_f32, 0.0, 4.2] {
        mb.add_box(Vec3::new(bx, 3.1, -27.70), Vec3::new(2.10, 1.70, 0.12), WOOD_DARK);
        mb.add_box(Vec3::new(bx, 3.1, -27.54), Vec3::new(0.10, 1.55, 0.05), WOOD_DARK);
        mb.add_box(Vec3::new(bx, 3.1, -27.54), Vec3::new(1.95, 0.10, 0.05), WOOD_DARK);
    }
    for &rz in &[-3.5_f32, -9.5, -15.5, -21.5] {
        mb.add_box(Vec3::new(0.0, 5.25, rz), Vec3::new(14.0, 0.32, 0.32), WOOD_DARK);
    }

    add_curved_lane_planks(
        &mut mb,
        layout,
        oil_end_z,
        OAK_WARM,
        WALNUT,
        [0.78, 0.56, 0.30],
        OAK_WARM,
    );
    add_curved_gutters(&mut mb, layout, [0.16, 0.09, 0.08]);
    add_curved_arrows(&mut mb, layout, GOLD, CANDY_RED, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, CANDY_RED, GOLD);

    // OPEN Santa's Workshop Garland Archway (no back curtain — balls & elves sail into the toy bay!)
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.56, 1.15, arch_z),
            Vec3::new(0.30, 2.55, 0.36),
            WOOD_DARK,
        );
        mb.add_box(Vec3::new(side * 1.56, 2.40, arch_z), Vec3::new(0.38, 0.16, 0.44), GOLD);
    }
    mb.add_box(Vec3::new(0.0, 2.20, arch_z), Vec3::new(3.45, 0.32, 0.38), PINE_DARK);
    mb.add_icosphere(Vec3::new(0.0, 2.42, arch_z + 0.25), 0.24, 0, GOLD);

    // Peppermint lamp posts along the short sprint lane
    for &pz in &[-1.6_f32, -5.0, -8.4, -11.2] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 1.66;
            mb.add_cylinder(Vec3::new(px, -0.14, pz), 0.05, 0.05, 1.52, 6, CANDY_WHITE);
            mb.add_box(Vec3::new(px, 1.40, pz), Vec3::new(0.16, 0.06, 0.16), GOLD);
        }
    }

    // Gift towers & decorated trees flanking the hall and rear loading bay
    add_gift_box(&mut mb, Vec3::new(-2.8, 0.28, -3.0), 0.84, CANDY_RED, GOLD);
    add_gift_box(&mut mb, Vec3::new(-2.8, 0.94, -3.0), 0.52, PINE_MID, CANDY_WHITE);
    add_gift_box(&mut mb, Vec3::new(2.9, 0.32, -3.5), 0.92, [0.18, 0.48, 0.82], GOLD);
    add_gift_box(&mut mb, Vec3::new(2.9, 1.04, -3.5), 0.54, CANDY_RED, CANDY_WHITE);

    add_gift_box(&mut mb, Vec3::new(-3.2, 0.38, -7.8), 1.04, PINE_DARK, GOLD);
    add_gift_box(&mut mb, Vec3::new(-3.2, 1.20, -7.8), 0.62, [0.76, 0.24, 0.54], GOLD);
    add_gift_box(&mut mb, Vec3::new(3.3, 0.36, -8.2), 1.00, CANDY_RED, CANDY_WHITE);
    add_gift_box(&mut mb, Vec3::new(3.3, 1.14, -8.2), 0.58, GOLD, CANDY_RED);

    add_gift_box(
        &mut mb,
        Vec3::new(-5.1, 0.46, -5.8),
        1.20,
        [0.22, 0.52, 0.82],
        CANDY_WHITE,
    );
    add_gift_box(&mut mb, Vec3::new(5.2, 0.46, -6.2), 1.20, PINE_MID, GOLD);
    add_pine_tree(&mut mb, Vec3::new(-4.0, -0.14, -13.5), 1.45);
    add_pine_tree(&mut mb, Vec3::new(4.1, -0.14, -13.8), 1.50);
    // Distant festive gift stacks visible straight through the open arch!
    add_gift_box(&mut mb, Vec3::new(-3.2, 0.44, -20.5), 1.15, CANDY_RED, GOLD);
    add_gift_box(
        &mut mb,
        Vec3::new(3.4, 0.44, -21.0),
        1.15,
        [0.20, 0.54, 0.84],
        CANDY_WHITE,
    );

    mb.build()
}

fn build_workshop_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    for side in [-1.0_f32, 1.0_f32] {
        let wx = side * 6.44;
        for &wz in &[-5.1_f32, -10.6, -16.1] {
            mb.add_box(Vec3::new(wx, 2.85, wz), Vec3::new(0.06, 1.32, 1.60), [1.0, 0.80, 0.38]);
        }
    }
    for &bx in &[-4.2_f32, 0.0, 4.2] {
        mb.add_box(
            Vec3::new(bx, 3.1, -27.61),
            Vec3::new(1.88, 1.48, 0.06),
            [1.0, 0.80, 0.38],
        );
    }
    let palette = [[1.0, 0.78, 0.24], [1.0, 0.34, 0.24]];
    let mut idx = 0;
    for &pz in &[-1.6_f32, -5.0, -8.4, -11.2] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 1.66, 1.54, pz), 0.11, 1, palette[idx % 2]);
            idx += 1;
        }
    }
    let arch_z = layout.deck_end_z - 0.02;
    for i in 0..9 {
        let t = (i as f32) / 8.0;
        let x = -1.45 + t * 2.90;
        let sag = (t * std::f32::consts::PI).sin() * 0.14;
        mb.add_icosphere(Vec3::new(x, 2.02 - sag, arch_z), 0.068, 1, [1.0, 0.84, 0.32]);
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 4: CANDY RAMPS (Straight 14.4m Mint Carnival + 3D Launch Ramps & Jumps!)
// ---------------------------------------------------------------------------
fn build_candy_ramps_world(layout: &LaneLayout, oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_x = layout.pin_deck_x();

    // Frosted sugar-snow carnival meadow extending endlessly into the yonder!
    mb.add_box(
        Vec3::new(0.0, -0.30, -17.0),
        Vec3::new(58.0, 0.32, 62.0),
        [0.95, 0.90, 0.97],
    );
    add_horizon_mountains(&mut mb, [0.34, 0.18, 0.44], [0.96, 0.86, 0.96]);

    for (pos, r_bot, r_top, h) in [
        (Vec3::new(-5.8, -0.14, -4.5), 3.4, 1.9, 0.40),
        (Vec3::new(6.2, -0.14, -6.2), 3.6, 2.0, 0.44),
        (Vec3::new(-6.4, -0.14, -14.8), 4.0, 2.2, 0.56),
        (Vec3::new(6.4, -0.14, -15.4), 4.2, 2.3, 0.58),
    ] {
        mb.add_cylinder(pos, r_bot, r_top, h, 7, [0.88, 0.78, 0.94]);
    }

    // Mint-and-cream carnival lane!
    add_curved_lane_planks(&mut mb, layout, oil_end_z, MINT_LIGHT, MINT_MID, MINT_DRY, MINT_LIGHT);
    add_curved_gutters(&mut mb, layout, [0.22, 0.12, 0.30]);
    add_curved_arrows(&mut mb, layout, CANDY_PINK, GOLD, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, CANDY_PINK, CANDY_WHITE);

    // OPEN Peppermint Carnival Archway at the pin deck
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        for seg in 0..5 {
            let col = if seg % 2 == 0 { CANDY_RED } else { CANDY_WHITE };
            mb.add_cylinder(
                Vec3::new(deck_x + side * 1.56, -0.14 + (seg as f32) * 0.50, arch_z),
                0.15,
                0.15,
                0.505,
                8,
                col,
            );
        }
    }
    mb.add_box(Vec3::new(deck_x, 2.32, arch_z), Vec3::new(3.55, 0.28, 0.42), CANDY_PINK);
    mb.add_box(
        Vec3::new(deck_x, 2.50, arch_z),
        Vec3::new(3.70, 0.12, 0.48),
        CANDY_WHITE,
    );
    mb.add_icosphere(Vec3::new(deck_x, 2.72, arch_z + 0.12), 0.24, 0, GOLD);

    // Giant Peppermint Lollipops & Candy Canes framing the jump carnival!
    let lollipop_colors = [CANDY_PINK, [0.26, 0.88, 0.72], GOLD, CANDY_RED];
    for (idx, &(pz, side_off)) in [
        (-2.4_f32, -2.7_f32),
        (-3.2, 2.9),
        (-6.8, -3.1),
        (-7.4, 3.0),
        (-11.2, -2.8),
        (-11.8, 3.1),
        (-16.5, -3.6),
        (-17.0, 3.8),
    ]
    .iter()
    .enumerate()
    {
        let px = layout.center_x(pz) + side_off;
        if idx % 2 == 0 {
            add_giant_lollipop(&mut mb, Vec3::new(px, -0.14, pz), lollipop_colors[idx % 4]);
        } else {
            add_giant_candy_cane(
                &mut mb,
                Vec3::new(px, -0.14, pz),
                if side_off < 0.0 { 0.4 } else { -0.4 },
            );
        }
    }

    // Sugar-frosted pines in the carnival clearing
    for (pos, scale) in [
        (Vec3::new(-5.4, -0.14, -4.0), 1.15),
        (Vec3::new(5.6, -0.14, -5.0), 1.20),
        (Vec3::new(-5.8, -0.14, -13.5), 1.50),
        (Vec3::new(6.0, -0.14, -14.0), 1.48),
        (Vec3::new(-4.8, -0.14, -22.5), 1.75),
        (Vec3::new(5.0, -0.14, -23.0), 1.70),
    ] {
        add_pine_tree(&mut mb, pos, scale);
    }

    // Carnival lamp posts lining the ramp jump runway!
    for &pz in &[-1.8_f32, -5.6, -9.4, -13.2, -15.6] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_cylinder(
                Vec3::new(cx + side * 1.66, -0.14, pz),
                0.055,
                0.05,
                1.54,
                6,
                CANDY_WHITE,
            );
        }
    }

    mb.build()
}

fn build_candy_ramps_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_x = layout.pin_deck_x();
    add_night_sky_stars(&mut mb, Vec3::new(-11.8, 9.4, -35.0), [1.0, 0.88, 0.96]);
    let palette = [
        [1.0, 0.36, 0.68],
        [0.24, 0.98, 0.78],
        [1.0, 0.84, 0.28],
        [0.64, 0.48, 1.0],
    ];
    let mut idx = 0;
    for &pz in &[-1.8_f32, -5.6, -9.4, -13.2, -15.6] {
        let cx = layout.center_x(pz);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(cx + side * 1.66, 1.52, pz), 0.105, 1, palette[idx % 4]);
            idx += 1;
        }
    }
    let arch_z = layout.deck_end_z - 0.02;
    for i in 0..7 {
        let t = (i as f32) / 6.0;
        let x = deck_x - 1.32 + t * 2.64;
        let sag = (t * std::f32::consts::PI).sin() * 0.14;
        mb.add_icosphere(Vec3::new(x, 2.08 - sag, arch_z), 0.075, 1, palette[i % 4]);
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 5: ALPINE MOGULS (Long 18.2m Downhill Snow Slope + 3D Moguls!)
// ---------------------------------------------------------------------------
fn build_alpine_moguls_world(layout: &LaneLayout, moguls: &[MogulBump], oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_y = layout.deck_y();
    let valley_y = layout.yonder_floor_y();

    // Sloped snowy alpine mountainside flanking BOTH sides of the downhill run!
    let hill_segs = 28usize;
    let z_top = 5.0_f32;
    let z_bot = layout.deck_end_z;
    for s in 0..hill_segs {
        let t0 = (s as f32) / (hill_segs as f32);
        let t1 = ((s + 1) as f32) / (hill_segs as f32);
        let z0 = z_top + (z_bot - z_top) * t0;
        let z1 = z_top + (z_bot - z_top) * t1;
        let y0 = layout.base_y(z0).unwrap_or(deck_y) - 0.14;
        let y1 = layout.base_y(z1).unwrap_or(deck_y) - 0.14;
        let snow_col = if s % 2 == 0 { SNOW_WHITE } else { [0.88, 0.93, 0.99] };

        // Left mountainside rising gently upward away from the chute
        mb.push_quad(
            Vec3::new(-28.0, y0 + 2.4, z0),
            Vec3::new(-1.45, y0, z0),
            Vec3::new(-1.45, y1, z1),
            Vec3::new(-28.0, y1 + 2.4, z1),
            snow_col,
        );
        // Right mountainside rising gently upward away from the chute
        mb.push_quad(
            Vec3::new(1.45, y0, z0),
            Vec3::new(28.0, y0 + 2.4, z0),
            Vec3::new(28.0, y1 + 2.4, z1),
            Vec3::new(1.45, y1, z1),
            snow_col,
        );
        // Solid snow bed underneath the lane chute
        mb.push_quad(
            Vec3::new(-1.6, y0 - 0.05, z0),
            Vec3::new(1.6, y0 - 0.05, z0),
            Vec3::new(1.6, y1 - 0.05, z1),
            Vec3::new(-1.6, y1 - 0.05, z1),
            SNOW_BLUE,
        );
    }

    // Broad open alpine snow valley extending far past the open finish archway!
    mb.add_box(
        Vec3::new(0.0, valley_y - 0.16, z_bot - 20.0),
        Vec3::new(66.0, 0.32, 42.0),
        SNOW_WHITE,
    );

    // Towering snow-capped Alpine peaks framing the distant valley
    for (base, rad, height) in [
        (Vec3::new(-24.0, valley_y - 0.2, -38.0), 8.2, 11.5),
        (Vec3::new(-14.5, valley_y - 0.2, -43.0), 7.8, 13.8),
        (Vec3::new(-4.8, valley_y - 0.2, -46.0), 7.4, 12.2),
        (Vec3::new(5.5, valley_y - 0.2, -45.5), 7.6, 13.4),
        (Vec3::new(15.2, valley_y - 0.2, -42.5), 8.0, 14.0),
        (Vec3::new(24.5, valley_y - 0.2, -37.5), 8.4, 11.2),
    ] {
        let lower_h = height * 0.62;
        let mid_rad = rad * 0.38;
        mb.add_cylinder(base, rad, mid_rad, lower_h, 5, [0.22, 0.30, 0.48]);
        mb.add_cylinder(
            base + Vec3::new(0.0, lower_h - 0.06, 0.0),
            mid_rad * 1.05,
            0.0,
            height - lower_h + 0.06,
            5,
            SNOW_WHITE,
        );
    }

    // Sculpted downhill groomed corduroy snow run WITH 3D mogul domes!
    add_sloped_lane_planks(
        &mut mb,
        layout,
        moguls,
        oil_end_z,
        [0.80, 0.90, 0.98],
        [0.72, 0.84, 0.96],
        [0.86, 0.94, 0.99],
        [0.77, 0.88, 0.97],
    );
    add_curved_gutters(&mut mb, layout, [0.16, 0.28, 0.46]);
    add_curved_arrows(&mut mb, layout, CANDY_RED, ALPINE_BLUE, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, CANDY_RED, ALPINE_BLUE);

    // Olympic Slalom Gate Flags lining every mogul zone along the downhill run!
    for (idx, m) in moguls.iter().enumerate() {
        let by = layout.base_y(m.z).unwrap_or(0.0) - 0.10;
        let side = if m.offset_x < 0.0 { -1.0_f32 } else { 1.0_f32 };
        let col = if idx % 2 == 0 { CANDY_RED } else { ALPINE_BLUE };
        add_slalom_flag(&mut mb, Vec3::new(side * 1.66, by, m.z), side, col);
        // Companion marker gate on opposite edge slightly staggered
        add_slalom_flag(
            &mut mb,
            Vec3::new(-side * 1.66, by, m.z - 0.45),
            -side,
            if idx % 2 == 0 { ALPINE_BLUE } else { CANDY_RED },
        );
    }

    // OPEN Alpine Ski-Chalet Finish Archway at the bottom of the mountain (`deck_y`)!
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(
            Vec3::new(side * 1.56, deck_y + 1.18, arch_z),
            Vec3::new(0.30, 2.52, 0.36),
            WOOD_DARK,
        );
        mb.add_box(
            Vec3::new(side * 1.56, deck_y + 2.46, arch_z),
            Vec3::new(0.40, 0.14, 0.44),
            SNOW_WHITE,
        );
    }
    mb.add_box(
        Vec3::new(0.0, deck_y + 2.18, arch_z),
        Vec3::new(3.50, 0.34, 0.32),
        CANDY_RED,
    );
    // Checkered alpine finish stripe across banner beam
    for i in -3_i32..=3 {
        if i % 2 != 0 {
            mb.add_box(
                Vec3::new((i as f32) * 0.42, deck_y + 2.18, arch_z + 0.17),
                Vec3::new(0.38, 0.24, 0.04),
                CANDY_WHITE,
            );
        }
    }
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-0.96, deck_y + 2.66, arch_z)) * Mat4::from_rotation_z(0.32),
        Vec3::new(2.20, 0.22, 0.80),
        SNOW_WHITE,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.96, deck_y + 2.66, arch_z)) * Mat4::from_rotation_z(-0.32),
        Vec3::new(2.20, 0.22, 0.80),
        SNOW_WHITE,
    );
    mb.add_icosphere(Vec3::new(0.0, deck_y + 2.74, arch_z + 0.32), 0.22, 0, GOLD);

    // Snow-laden evergreens descending both alpine hillsides + valley floor beyond finish
    for &(px, pz, scale) in &[
        (-3.6_f32, -2.5_f32, 1.15_f32),
        (3.8, -3.2, 1.20),
        (-4.5, -7.2, 1.35),
        (4.4, -7.8, 1.30),
        (-4.0, -12.4, 1.45),
        (4.2, -13.0, 1.50),
        (-3.8, -17.6, 1.55),
        (3.9, -18.2, 1.55),
        (-7.4, -10.0, 1.85),
        (7.6, -10.8, 1.80),
        (-5.4, -25.5, 1.95),
        (5.8, -26.2, 1.90),
    ] {
        let base_y = if pz >= z_bot {
            let slope_y = layout.base_y(pz).unwrap_or(deck_y) - 0.14;
            let bank_lift = ((px.abs() - 1.45).max(0.0) / 26.55) * 2.4;
            slope_y + bank_lift
        } else {
            valley_y
        };
        add_pine_tree(&mut mb, Vec3::new(px, base_y, pz), scale);
    }

    // Alpine ski-run trail lantern posts following the downhill slope
    for &pz in &[-2.2_f32, -6.8, -11.4, -16.0, -19.2] {
        let y = layout.base_y(pz).unwrap_or(deck_y) - 0.12;
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_cylinder(Vec3::new(side * 1.82, y, pz), 0.055, 0.045, 1.65, 6, WOOD_DARK);
            mb.add_box(Vec3::new(side * 1.82, y + 1.66, pz), Vec3::new(0.14, 0.06, 0.14), GOLD);
        }
    }

    mb.build()
}

fn build_alpine_moguls_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_y = layout.deck_y();
    add_night_sky_stars(&mut mb, Vec3::new(14.0, 10.6, -42.0), [1.0, 0.94, 0.78]);

    let palette = [[1.0, 0.78, 0.28], [1.0, 0.30, 0.28], [0.34, 0.84, 1.0]];
    let mut idx = 0;
    for &pz in &[-2.2_f32, -6.8, -11.4, -16.0, -19.2] {
        let y = layout.base_y(pz).unwrap_or(deck_y) - 0.12;
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(
                Vec3::new(side * 1.82, y + 1.76, pz),
                0.095,
                1,
                palette[idx % palette.len()],
            );
            idx += 1;
        }
    }
    let arch_z = layout.deck_end_z - 0.02;
    for i in 0..7 {
        let t = (i as f32) / 6.0;
        let x = -1.32 + t * 2.64;
        let sag = (t * std::f32::consts::PI).sin() * 0.12;
        mb.add_icosphere(
            Vec3::new(x, deck_y + 1.96 - sag, arch_z),
            0.072,
            1,
            palette[i % palette.len()],
        );
    }
    mb.build()
}

// ---------------------------------------------------------------------------
// ALLEY 6 (GRAND FINALE): NORTH POLE SKI JUMP (Inrun Tower + 7.8m Chasm + Stadium!)
// ---------------------------------------------------------------------------
fn build_ski_jump_world(layout: &LaneLayout, oil_end_z: f32) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_y = layout.deck_y();
    let valley_y = layout.yonder_floor_y();

    let (lip_z, lip_y, landing_start_z, landing_top_y) = match layout.elevation {
        ElevationProfile::SkiJump {
            lip_z,
            lip_y,
            landing_start_z,
            landing_top_y,
            ..
        } => (lip_z, lip_y, landing_start_z, landing_top_y),
        _ => (-9.4, -1.52, -17.2, -2.65),
    };

    // Vast deep snowy valley floor beneath the ski jump trestle, chasm, and stadium!
    mb.add_box(
        Vec3::new(0.0, valley_y - 0.16, -24.0),
        Vec3::new(72.0, 0.32, 74.0),
        [0.86, 0.92, 0.98],
    );

    // Colossal distant Olympic mountain skyline surrounding the stadium valley
    for (base, rad, height) in [
        (Vec3::new(-28.0, valley_y - 0.2, -44.0), 9.4, 14.5),
        (Vec3::new(-16.5, valley_y - 0.2, -50.0), 9.0, 17.5),
        (Vec3::new(-5.2, valley_y - 0.2, -53.0), 8.6, 15.8),
        (Vec3::new(6.0, valley_y - 0.2, -52.5), 8.8, 16.8),
        (Vec3::new(17.2, valley_y - 0.2, -49.5), 9.2, 17.8),
        (Vec3::new(28.5, valley_y - 0.2, -43.5), 9.4, 14.2),
    ] {
        let lower_h = height * 0.62;
        let mid_rad = rad * 0.36;
        mb.add_cylinder(base, rad, mid_rad, lower_h, 5, [0.16, 0.22, 0.42]);
        mb.add_cylinder(
            base + Vec3::new(0.0, lower_h - 0.06, 0.0),
            mid_rad * 1.05,
            0.0,
            height - lower_h + 0.06,
            5,
            SNOW_BLUE,
        );
    }

    // Elevated Ski Jump Inrun + Gap + Lower Landing Hill & Pin Deck!
    add_sloped_lane_planks(
        &mut mb,
        layout,
        &[],
        oil_end_z,
        ICE_PALE,
        [0.64, 0.86, 0.98],
        SNOW_WHITE,
        [0.82, 0.91, 0.98],
    );
    add_curved_gutters(&mut mb, layout, [0.12, 0.20, 0.36]);
    add_curved_arrows(&mut mb, layout, CANDY_RED, GOLD, oil_end_z);
    add_curved_striped_rails(&mut mb, layout, CANDY_RED, GOLD);

    // Towering cross-braced Ski-Jump Inrun Trestle Piers holding the inrun high over the snowy valley!
    for &pz in &[1.2_f32, -2.0, -5.2, -8.8] {
        let top_y = layout.base_y(pz).unwrap_or(0.0) - 0.14;
        add_ski_jump_trestle_pier(&mut mb, pz, top_y, valley_y);
    }

    // Twin Olympic Torch Braziers flanking the exact takeoff lip (`lip_z = -9.4`)!
    for side in [-1.0_f32, 1.0_f32] {
        add_torch_brazier(&mut mb, Vec3::new(side * 1.72, lip_y - 0.08, lip_z));
    }

    // Open-Air Chasm Pine Trees far below the flight path (`y = valley_y = -4.15`)!
    // Keeps peaks safely below y = -2.2 so soaring balls glide dramatically over the treetops!
    for &(px, pz, scale) in &[
        (-1.1_f32, -12.6_f32, 0.72_f32),
        (1.2, -13.8, 0.76),
        (-0.2, -14.8, 0.68),
        (-3.2, -11.4, 1.15),
        (3.4, -12.0, 1.20),
        (-3.6, -15.4, 1.25),
        (3.8, -15.8, 1.22),
        (-6.2, -13.2, 1.65),
        (6.5, -13.6, 1.60),
    ] {
        add_pine_tree(&mut mb, Vec3::new(px, valley_y, pz), scale);
    }

    // Glowing Stadium Distance Marker Pylons flanking the 7.8m flight chasm!
    for &(pz, col) in &[(-11.8_f32, ALPINE_BLUE), (-14.8, GOLD)] {
        for side in [-1.0_f32, 1.0_f32] {
            let px = side * 3.1;
            mb.add_box(Vec3::new(px, valley_y + 1.6, pz), Vec3::new(0.24, 3.2, 0.24), WOOD_DARK);
            mb.add_box(
                Vec3::new(px - side * 0.35, valley_y + 2.85, pz),
                Vec3::new(0.75, 0.42, 0.14),
                col,
            );
        }
    }

    // Sculpted Snow-Bank Landing Hill Sides & Front Apron (`landing_start_z` down to `deck_end_z`)!
    let land_segs = 14usize;
    let z_end = layout.deck_end_z;
    for s in 0..land_segs {
        let t0 = (s as f32) / (land_segs as f32);
        let t1 = ((s + 1) as f32) / (land_segs as f32);
        let z0 = landing_start_z + (z_end - landing_start_z) * t0;
        let z1 = landing_start_z + (z_end - landing_start_z) * t1;
        let y0 = layout.base_y(z0).unwrap_or(deck_y) - 0.14;
        let y1 = layout.base_y(z1).unwrap_or(deck_y) - 0.14;
        let col = if s % 2 == 0 { SNOW_BLUE } else { SNOW_WHITE };

        // Left snow embankment sloping down from landing rail to valley floor
        mb.push_quad(
            Vec3::new(-4.8, valley_y, z0),
            Vec3::new(-1.46, y0, z0),
            Vec3::new(-1.46, y1, z1),
            Vec3::new(-4.8, valley_y, z1),
            col,
        );
        // Right snow embankment sloping down from landing rail to valley floor
        mb.push_quad(
            Vec3::new(1.46, y0, z0),
            Vec3::new(4.8, valley_y, z0),
            Vec3::new(4.8, valley_y, z1),
            Vec3::new(1.46, y1, z1),
            col,
        );
    }
    // Steep snow lip at the front of the landing hill (`landing_start_z`) facing +Z toward the jump!
    mb.push_quad(
        Vec3::new(-1.55, valley_y, landing_start_z + 1.15),
        Vec3::new(1.55, valley_y, landing_start_z + 1.15),
        Vec3::new(1.48, landing_top_y - 0.06, landing_start_z),
        Vec3::new(-1.48, landing_top_y - 0.06, landing_start_z),
        SNOW_BLUE,
    );

    // Olympic Stadium Floodlight Towers flanking the landing hill!
    for &pz in &[-18.8_f32, -23.6] {
        for side in [-1.0_f32, 1.0_f32] {
            add_stadium_floodlight(&mut mb, Vec3::new(side * 4.2, valley_y, pz), side);
        }
    }

    // GRAND FINALE OPEN SKI-JUMP ARCHWAY behind the elves (`deck_y = -3.35`)!
    let arch_z = layout.deck_end_z - 0.15;
    for side in [-1.0_f32, 1.0_f32] {
        for seg in 0..6 {
            let col = if seg % 2 == 0 { CANDY_RED } else { CANDY_WHITE };
            mb.add_cylinder(
                Vec3::new(side * 1.60, deck_y - 0.14 + (seg as f32) * 0.50, arch_z),
                0.17,
                0.16,
                0.505,
                8,
                col,
            );
        }
    }
    mb.add_box(
        Vec3::new(0.0, deck_y + 2.75, arch_z),
        Vec3::new(3.85, 0.42, 0.44),
        CANDY_RED,
    );
    mb.add_box(Vec3::new(0.0, deck_y + 3.04, arch_z), Vec3::new(4.05, 0.16, 0.50), GOLD);
    mb.add_icosphere(Vec3::new(0.0, deck_y + 3.38, arch_z + 0.12), 0.30, 0, GOLD);

    // Distant pine forest & stadium perimeter trees
    for &(px, pz, scale) in &[
        (-7.5_f32, -21.0_f32, 1.75_f32),
        (7.8, -21.5, 1.70),
        (-5.8, -32.0, 2.05),
        (6.2, -32.5, 2.00),
        (-11.0, -28.0, 2.20),
        (11.4, -28.5, 2.15),
    ] {
        add_pine_tree(&mut mb, Vec3::new(px, valley_y, pz), scale);
    }

    mb.build()
}

fn build_ski_jump_lights(layout: &LaneLayout) -> MeshData {
    let mut mb = MeshBuilder::new();
    let deck_y = layout.deck_y();
    let valley_y = layout.yonder_floor_y();
    let (lip_z, lip_y) = match layout.elevation {
        ElevationProfile::SkiJump { lip_z, lip_y, .. } => (lip_z, lip_y),
        _ => (-9.4, -1.52),
    };

    add_night_sky_stars(&mut mb, Vec3::new(-14.5, 11.4, -46.0), [1.0, 0.95, 0.80]);

    // Glowing runway guide beacons descending the ski jump inrun!
    for &pz in &[-0.6_f32, -3.2, -5.8, -8.2] {
        let y = layout.base_y(pz).unwrap_or(0.0);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 1.44, y + 0.30, pz), 0.085, 0, CRYSTAL_GLOW);
        }
    }

    // Blazing Olympic Torch Flames at the takeoff lip!
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_icosphere(Vec3::new(side * 1.72, lip_y + 1.38, lip_z), 0.17, 0, [1.0, 0.56, 0.16]);
        mb.add_icosphere(Vec3::new(side * 1.72, lip_y + 1.56, lip_z), 0.11, 0, [1.0, 0.90, 0.36]);
    }

    // Chasm distance beacon lamps
    for &(pz, col) in &[(-11.8_f32, CRYSTAL_GLOW), (-14.8, [1.0, 0.84, 0.28])] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_icosphere(Vec3::new(side * 3.1, valley_y + 3.32, pz), 0.14, 0, col);
        }
    }

    // Stadium floodlight banks
    for &pz in &[-18.8_f32, -23.6] {
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_box(
                Vec3::new(side * 3.85, valley_y + 4.90, pz),
                Vec3::new(0.24, 0.52, 0.95),
                [1.0, 0.97, 0.86],
            );
        }
    }

    // Grand finale archway string lights
    let arch_z = layout.deck_end_z - 0.02;
    let palette = [
        [1.0, 0.84, 0.26],
        [1.0, 0.28, 0.30],
        [0.26, 0.96, 0.72],
        [0.44, 0.86, 1.0],
    ];
    for i in 0..9 {
        let t = (i as f32) / 8.0;
        let x = -1.44 + t * 2.88;
        let sag = (t * std::f32::consts::PI).sin() * 0.14;
        mb.add_icosphere(Vec3::new(x, deck_y + 2.48 - sag, arch_z), 0.082, 1, palette[i % 4]);
    }

    mb.build()
}

// ---------------------------------------------------------------------------
// CURVED / SLOPED / MOGUL / SKI-JUMP MULTI-SEGMENT LANE GEOMETRY BUILDERS
// ---------------------------------------------------------------------------
const LANE_SEGMENTS: usize = 32;

/// Returns contiguous solid `(z_start, z_end, segments)` ranges along the lane (splitting across the Ski Jump chasm!).
fn solid_lane_ranges(layout: &LaneLayout, default_segs: usize) -> Vec<(f32, f32, usize)> {
    match layout.elevation {
        ElevationProfile::SkiJump {
            lip_z, landing_start_z, ..
        } => vec![(3.0, lip_z, 32), (landing_start_z, layout.deck_end_z, 26)],
        ElevationProfile::DownhillSlope { .. } => vec![(3.0, layout.deck_end_z, default_segs.max(68))],
        ElevationProfile::Flat => vec![(3.0, layout.deck_end_z, default_segs)],
    }
}

fn add_curved_lane_planks(
    mb: &mut MeshBuilder,
    layout: &LaneLayout,
    oil_end_z: f32,
    oil_a: [f32; 3],
    oil_b: [f32; 3],
    dry_a: [f32; 3],
    dry_b: [f32; 3],
) {
    add_sloped_lane_planks(mb, layout, &[], oil_end_z, oil_a, oil_b, dry_a, dry_b);
}

#[allow(clippy::too_many_arguments)]
fn add_sloped_lane_planks(
    mb: &mut MeshBuilder,
    layout: &LaneLayout,
    moguls: &[MogulBump],
    oil_end_z: f32,
    oil_a: [f32; 3],
    oil_b: [f32; 3],
    dry_a: [f32; 3],
    dry_b: [f32; 3],
) {
    let planks = if !moguls.is_empty() { 12usize } else { 8usize };
    let plank_w = (LANE_HALF_WIDTH * 2.0) / (planks as f32);
    let ranges = solid_lane_ranges(layout, LANE_SEGMENTS);
    let lip_z_opt = layout.ski_jump_lip_z();

    for (range_start, range_end, segs) in ranges {
        for s in 0..segs {
            let t0 = (s as f32) / (segs as f32);
            let t1 = ((s + 1) as f32) / (segs as f32);
            let z0 = range_start + (range_end - range_start) * t0;
            let z1 = range_start + (range_end - range_start) * t1;
            let cx0 = layout.center_x(z0);
            let cx1 = layout.center_x(z1);
            let by0 = layout.base_y(z0).unwrap_or(0.0);
            let by1 = layout.base_y(z1).unwrap_or(0.0);
            let z_mid = (z0 + z1) * 0.5;
            let is_dry = z_mid < oil_end_z;

            // Special takeoff lip & K-point painted markers on the Ski Jump!
            let is_takeoff_lip = lip_z_opt.map(|lz| z_mid >= lz && z_mid <= lz + 0.85).unwrap_or(false);
            let is_kpoint_line =
                layout.is_ski_jump() && ((z_mid - (-19.8)).abs() < 0.24 || (z_mid - (-21.6)).abs() < 0.24);

            for p in 0..planks {
                let lx0 = -LANE_HALF_WIDTH + (p as f32) * plank_w + 0.002;
                let lx1 = -LANE_HALF_WIDTH + ((p + 1) as f32) * plank_w - 0.002;

                let y00 = layout.sample_surface(cx0 + lx0, z0, moguls).map(|v| v.0).unwrap_or(by0);
                let y10 = layout.sample_surface(cx0 + lx1, z0, moguls).map(|v| v.0).unwrap_or(by0);
                let y11 = layout.sample_surface(cx1 + lx1, z1, moguls).map(|v| v.0).unwrap_or(by1);
                let y01 = layout.sample_surface(cx1 + lx0, z1, moguls).map(|v| v.0).unwrap_or(by1);

                let avg_mogul = ((y00 - by0) + (y10 - by0) + (y11 - by1) + (y01 - by1)) * 0.25;

                let mut col = if is_takeoff_lip {
                    if p % 2 == 0 { GOLD } else { CANDY_RED }
                } else if is_kpoint_line {
                    if (z_mid - (-19.8)).abs() < 0.24 {
                        [0.24, 0.84, 1.0]
                    } else {
                        CANDY_RED
                    }
                } else if is_dry {
                    if p % 2 == 0 { dry_a } else { dry_b }
                } else if p % 2 == 0 {
                    oil_a
                } else {
                    oil_b
                };

                // Highlight fresh powder mogul crests so every 3D snow bump reads crisply!
                if avg_mogul > 0.025 {
                    let lift = (avg_mogul / 0.16).clamp(0.0, 1.0);
                    col = [
                        col[0] + (0.98 - col[0]) * lift * 0.72,
                        col[1] + (0.99 - col[1]) * lift * 0.72,
                        col[2] + (1.00 - col[2]) * lift * 0.65,
                    ];
                }

                mb.push_quad(
                    Vec3::new(cx0 + lx0, y00, z0),
                    Vec3::new(cx0 + lx1, y10, z0),
                    Vec3::new(cx1 + lx1, y11, z1),
                    Vec3::new(cx1 + lx0, y01, z1),
                    col,
                );
            }

            // Left & right deck aprons dropping down into the recessed gutters
            let side_col = oil_b;
            let bot0 = by0 - 0.09;
            let bot1 = by1 - 0.09;
            mb.push_quad(
                Vec3::new(cx1 - LANE_HALF_WIDTH, bot1, z1),
                Vec3::new(cx0 - LANE_HALF_WIDTH, bot0, z0),
                Vec3::new(cx0 - LANE_HALF_WIDTH, by0, z0),
                Vec3::new(cx1 - LANE_HALF_WIDTH, by1, z1),
                side_col,
            );
            mb.push_quad(
                Vec3::new(cx0 + LANE_HALF_WIDTH, bot0, z0),
                Vec3::new(cx1 + LANE_HALF_WIDTH, bot1, z1),
                Vec3::new(cx1 + LANE_HALF_WIDTH, by1, z1),
                Vec3::new(cx0 + LANE_HALF_WIDTH, by0, z0),
                side_col,
            );
        }

        // Back vertical end-cap of this solid deck section facing -Z
        let cx_end = layout.center_x(range_end);
        let y_end = layout.base_y(range_end).unwrap_or(0.0);
        mb.push_quad(
            Vec3::new(cx_end + LANE_HALF_WIDTH, y_end - 0.12, range_end),
            Vec3::new(cx_end - LANE_HALF_WIDTH, y_end - 0.12, range_end),
            Vec3::new(cx_end - LANE_HALF_WIDTH, y_end, range_end),
            Vec3::new(cx_end + LANE_HALF_WIDTH, y_end, range_end),
            if lip_z_opt.map(|lz| (range_end - lz).abs() < 0.05).unwrap_or(false) {
                CANDY_RED
            } else {
                oil_b
            },
        );
    }
}

fn add_curved_gutters(mb: &mut MeshBuilder, layout: &LaneLayout, gutter_col: [f32; 3]) {
    let half_w = 0.21_f32;
    let ranges = solid_lane_ranges(layout, LANE_SEGMENTS);

    for (range_start, range_end, segs) in ranges {
        for s in 0..segs {
            let t0 = (s as f32) / (segs as f32);
            let t1 = ((s + 1) as f32) / (segs as f32);
            let z0 = range_start + (range_end - range_start) * t0;
            let z1 = range_start + (range_end - range_start) * t1;
            let cx0 = layout.center_x(z0);
            let cx1 = layout.center_x(z1);
            let gy0 = layout.base_y(z0).unwrap_or(0.0) - 0.06;
            let gy1 = layout.base_y(z1).unwrap_or(0.0) - 0.06;

            for side in [-1.0_f32, 1.0_f32] {
                let gc = side * GUTTER_CENTER_X;
                mb.push_quad(
                    Vec3::new(cx0 + gc - half_w, gy0, z0),
                    Vec3::new(cx0 + gc + half_w, gy0, z0),
                    Vec3::new(cx1 + gc + half_w, gy1, z1),
                    Vec3::new(cx1 + gc - half_w, gy1, z1),
                    gutter_col,
                );
            }
        }
    }
}

fn add_curved_striped_rails(mb: &mut MeshBuilder, layout: &LaneLayout, col_a: [f32; 3], col_b: [f32; 3]) {
    let inner_r = PIT_HALF_WIDTH;
    let outer_r = PIT_HALF_WIDTH + 0.17;
    let ranges = solid_lane_ranges(layout, 24);
    let mut stripe_idx = 0usize;

    for (range_start, range_end, segs) in ranges {
        let rail_segs = segs.min(36);
        for s in 0..rail_segs {
            let t0 = (s as f32) / (rail_segs as f32);
            let t1 = ((s + 1) as f32) / (rail_segs as f32);
            let z0 = range_start + (range_end - range_start) * t0;
            let z1 = range_start + (range_end - range_start) * t1;
            let cx0 = layout.center_x(z0);
            let cx1 = layout.center_x(z1);
            let by0 = layout.base_y(z0).unwrap_or(0.0);
            let by1 = layout.base_y(z1).unwrap_or(0.0);
            let bot0 = by0 - 0.14;
            let bot1 = by1 - 0.14;
            let top0 = by0 + 0.20;
            let top1 = by1 + 0.20;
            let col = if stripe_idx.is_multiple_of(2) { col_a } else { col_b };
            stripe_idx += 1;

            for side in [-1.0_f32, 1.0_f32] {
                let (lx0, lx1) = if side < 0.0 {
                    (-outer_r, -inner_r)
                } else {
                    (inner_r, outer_r)
                };
                mb.push_quad(
                    Vec3::new(cx0 + lx0, top0, z0),
                    Vec3::new(cx0 + lx1, top0, z0),
                    Vec3::new(cx1 + lx1, top1, z1),
                    Vec3::new(cx1 + lx0, top1, z1),
                    col,
                );
                mb.push_quad(
                    Vec3::new(cx1 + lx0, bot1, z1),
                    Vec3::new(cx0 + lx0, bot0, z0),
                    Vec3::new(cx0 + lx0, top0, z0),
                    Vec3::new(cx1 + lx0, top1, z1),
                    col,
                );
                mb.push_quad(
                    Vec3::new(cx0 + lx1, bot0, z0),
                    Vec3::new(cx1 + lx1, bot1, z1),
                    Vec3::new(cx1 + lx1, top1, z1),
                    Vec3::new(cx0 + lx1, top0, z0),
                    col,
                );
            }
        }
    }
}

fn add_curved_arrows(
    mb: &mut MeshBuilder,
    layout: &LaneLayout,
    foul_col: [f32; 3],
    arrow_col: [f32; 3],
    oil_end_z: f32,
) {
    let foul_y = layout.base_y(0.0).unwrap_or(0.0) + 0.004;
    mb.add_box(
        Vec3::new(0.0, foul_y, 0.0),
        Vec3::new(LANE_HALF_WIDTH * 2.0, 0.006, 0.08),
        foul_col,
    );
    // Oil-breakpoint edge markers following the curved/sloped centerline (skipped if over a gap)
    if let Some(oil_y) = layout.base_y(oil_end_z) {
        let oil_cx = layout.center_x(oil_end_z);
        for side in [-1.0_f32, 1.0_f32] {
            mb.add_box(
                Vec3::new(oil_cx + side * (LANE_HALF_WIDTH - 0.11), oil_y + 0.006, oil_end_z),
                Vec3::new(0.18, 0.005, 0.05),
                arrow_col,
            );
        }
    }
    for i in -2_i32..=2 {
        let az = -2.4 - (i.abs() as f32) * 0.25;
        if let Some(ay) = layout.base_y(az) {
            let ax = layout.center_x(az) + (i as f32) * 0.30;
            let slope_pitch = -layout.base_dy_dz(az).atan();
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(ax, ay + 0.008, az))
                    * Mat4::from_rotation_x(slope_pitch)
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4),
                Vec3::new(0.11, 0.006, 0.11),
                arrow_col,
            );
        }
    }
}

fn add_slalom_flag(mb: &mut MeshBuilder, base: Vec3, side: f32, flag_col: [f32; 3]) {
    let tilt = Mat4::from_translation(base) * Mat4::from_rotation_z(-side * 0.12);
    mb.add_cylinder_transformed(tilt, 0.026, 0.020, 1.25, 5, flag_col);
    let flag_xform = tilt * Mat4::from_translation(Vec3::new(-side * 0.16, 1.02, 0.0));
    mb.add_box_transformed(flag_xform, Vec3::new(0.32, 0.24, 0.025), flag_col);
    let stripe_xform = tilt * Mat4::from_translation(Vec3::new(-side * 0.16, 1.02, 0.015));
    mb.add_box_transformed(stripe_xform, Vec3::new(0.28, 0.06, 0.015), CANDY_WHITE);
}

fn add_ski_jump_trestle_pier(mb: &mut MeshBuilder, z: f32, top_y: f32, valley_y: f32) {
    let h = (top_y - valley_y).max(0.4);
    let mid_y = valley_y + h * 0.5;
    for side in [-1.0_f32, 1.0_f32] {
        mb.add_box(Vec3::new(side * 1.26, mid_y, z), Vec3::new(0.22, h, 0.22), CANDY_RED);
    }
    // Horizontal timber crossbeam under the deck + mid-height X-brace
    mb.add_box(Vec3::new(0.0, top_y - 0.10, z), Vec3::new(2.85, 0.20, 0.26), WOOD_DARK);
    if h > 1.4 {
        mb.add_box(Vec3::new(0.0, mid_y, z), Vec3::new(2.45, 0.14, 0.14), WOOD_DARK);
        let diag_len = (2.45_f32 * 2.45 + (h * 0.65) * (h * 0.65)).sqrt();
        let ang = (h * 0.65 / 2.45_f32).atan();
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.0, mid_y, z)) * Mat4::from_rotation_z(ang),
            Vec3::new(diag_len, 0.09, 0.09),
            GOLD,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.0, mid_y, z)) * Mat4::from_rotation_z(-ang),
            Vec3::new(diag_len, 0.09, 0.09),
            GOLD,
        );
    }
}

fn add_torch_brazier(mb: &mut MeshBuilder, base: Vec3) {
    mb.add_cylinder(base, 0.11, 0.08, 1.15, 6, WOOD_DARK);
    mb.add_cylinder(base + Vec3::new(0.0, 1.08, 0.0), 0.12, 0.22, 0.22, 7, GOLD);
}

fn add_stadium_floodlight(mb: &mut MeshBuilder, base: Vec3, side: f32) {
    mb.add_cylinder(base, 0.16, 0.10, 4.95, 6, [0.22, 0.26, 0.36]);
    mb.add_box(
        base + Vec3::new(-side * 0.18, 4.90, 0.0),
        Vec3::new(0.42, 0.68, 1.12),
        [0.14, 0.18, 0.26],
    );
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
    tmp.add_icosphere(Vec3::new(0.0, 0.34, 0.0), 0.38, 1, SNOW_WHITE);
    tmp.add_icosphere(Vec3::new(0.0, 0.84, 0.0), 0.28, 1, SNOW_WHITE);
    tmp.add_icosphere(Vec3::new(0.0, 1.24, 0.0), 0.20, 1, SNOW_WHITE);
    tmp.add_cylinder(Vec3::new(0.0, 1.03, 0.0), 0.22, 0.20, 0.08, 7, CANDY_RED);
    let nose = Mat4::from_translation(Vec3::new(0.0, 1.24, 0.18)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    tmp.add_cylinder_transformed(nose, 0.036, 0.0, 0.16, 5, [0.96, 0.48, 0.10]);
    for sx in [-0.07_f32, 0.07] {
        tmp.add_icosphere(Vec3::new(sx, 1.30, 0.17), 0.024, 0, DARK_BOOT);
    }
    for by in [0.76_f32, 0.88] {
        tmp.add_icosphere(Vec3::new(0.0, by, 0.26), 0.028, 0, DARK_BOOT);
    }
    tmp.add_cylinder(Vec3::new(0.0, 1.39, 0.0), 0.24, 0.24, 0.04, 7, DARK_BOOT);
    tmp.add_cylinder(Vec3::new(0.0, 1.43, 0.0), 0.16, 0.17, 0.26, 7, DARK_BOOT);
    tmp.add_cylinder(Vec3::new(0.0, 1.43, 0.0), 0.168, 0.168, 0.055, 7, CANDY_RED);
    for side in [-1.0_f32, 1.0_f32] {
        let arm = Mat4::from_translation(Vec3::new(side * 0.24, 0.90, 0.0)) * Mat4::from_rotation_z(side * -1.05);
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
    // Seamless curved cane crook connected with tiny spherical joints
    let p0 = Vec3::new(0.0, 1.31, 0.0);
    let p1 = Vec3::new(0.11, 1.47, 0.0);
    let p2 = Vec3::new(0.28, 1.47, 0.0);
    tmp.add_icosphere(p0, 0.064, 0, CANDY_RED);
    tmp.add_cylinder_transformed(
        Mat4::from_translation(p0) * Mat4::from_rotation_z(-0.62),
        0.064,
        0.064,
        0.20,
        6,
        CANDY_RED,
    );
    tmp.add_icosphere(p1, 0.063, 0, CANDY_WHITE);
    tmp.add_cylinder_transformed(
        Mat4::from_translation(p1) * Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2),
        0.063,
        0.063,
        0.18,
        6,
        CANDY_WHITE,
    );
    tmp.add_icosphere(p2, 0.062, 0, CANDY_RED);
    tmp.add_cylinder_transformed(
        Mat4::from_translation(p2) * Mat4::from_rotation_z(-2.55),
        0.062,
        0.058,
        0.22,
        6,
        CANDY_RED,
    );
    mb.add_mesh(&tmp.build(), rot);
}

fn add_giant_lollipop(mb: &mut MeshBuilder, base: Vec3, candy_col: [f32; 3]) {
    mb.add_cylinder(base, 0.05, 0.05, 1.45, 6, CANDY_WHITE);
    let disc =
        Mat4::from_translation(base + Vec3::new(0.0, 1.72, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    mb.add_cylinder_transformed(disc, 0.42, 0.42, 0.12, 10, candy_col);
    mb.add_cylinder_transformed(
        Mat4::from_translation(base + Vec3::new(0.0, 1.72, 0.02)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
        0.24,
        0.24,
        0.15,
        8,
        CANDY_WHITE,
    );
}

fn add_ice_crystal_cluster(mb: &mut MeshBuilder, base: Vec3, scale: f32, tilt: f32) {
    let main_x = Mat4::from_translation(base) * Mat4::from_rotation_z(tilt);
    mb.add_cylinder_transformed(main_x, 0.42 * scale, 0.0, 2.25 * scale, 5, ICE_MID);
    let side_a =
        Mat4::from_translation(base + Vec3::new(0.32 * scale, 0.0, 0.22 * scale)) * Mat4::from_rotation_z(tilt - 0.28);
    mb.add_cylinder_transformed(side_a, 0.26 * scale, 0.0, 1.45 * scale, 5, ICE_PALE);
    let side_b = Mat4::from_translation(base + Vec3::new(-0.28 * scale, 0.0, -0.18 * scale))
        * Mat4::from_rotation_z(tilt + 0.30);
    mb.add_cylinder_transformed(side_b, 0.22 * scale, 0.0, 1.15 * scale, 5, ICE_DEEP);
}

fn add_gift_box(mb: &mut MeshBuilder, center: Vec3, size: f32, box_col: [f32; 3], ribbon_col: [f32; 3]) {
    mb.add_box(center, Vec3::splat(size), box_col);
    mb.add_box(center, Vec3::new(size + 0.02, size + 0.02, size * 0.2), ribbon_col);
    mb.add_box(center, Vec3::new(size * 0.2, size + 0.02, size + 0.02), ribbon_col);
}
