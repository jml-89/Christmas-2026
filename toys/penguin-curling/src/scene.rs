use std::f32::consts::{FRAC_PI_2, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec2, Vec3};

use crate::sim::{BACK_Y, HOG_Y, HOUSE_R, ICE_CELL, SHEET_END_Y, SHEET_HALF_W, SHEET_START_Y, STONE_R, TEE_Y, Team};

const SNOW_WHITE: [f32; 3] = [0.93, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.74, 0.83, 0.96];
const ICE: [f32; 3] = [0.70, 0.86, 0.97];
const ICE_DEEP: [f32; 3] = [0.50, 0.70, 0.90];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const PINE_DARK: [f32; 3] = [0.09, 0.33, 0.21];
const PINE_MID: [f32; 3] = [0.14, 0.45, 0.28];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const CANDY_RED: [f32; 3] = [0.86, 0.12, 0.16];
const COAL: [f32; 3] = [0.07, 0.07, 0.09];
const CARROT: [f32; 3] = [0.98, 0.52, 0.12];
const PENGUIN_DARK: [f32; 3] = [0.10, 0.12, 0.19];
const PENGUIN_BELLY: [f32; 3] = [0.96, 0.97, 1.0];
const BEAK: [f32; 3] = [1.0, 0.62, 0.14];

const RING_OUTER: [f32; 3] = [0.10, 0.58, 0.62];
const RING_MID: [f32; 3] = [0.90, 0.97, 1.0];
const RING_INNER: [f32; 3] = [0.99, 0.76, 0.24];
const RING_BUTTON: [f32; 3] = [1.0, 1.0, 1.0];

const BULB_COLORS: [[f32; 3]; 4] = [
    [1.0, 0.22, 0.24],
    [1.0, 0.80, 0.20],
    [0.22, 0.95, 0.50],
    [0.35, 0.78, 1.0],
];

pub fn team_color(team: Team) -> [f32; 3] {
    match team {
        Team::Red => [0.92, 0.14, 0.20],
        Team::Blue => [0.16, 0.42, 0.98],
    }
}

/// Sheet coordinates (x lateral, y down the ice) to world space (the sheet runs along -Z).
pub fn to_world(p: Vec2) -> Vec3 {
    Vec3::new(p.x, 0.0, -p.y)
}

fn xorshift(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed as f32) / (u32::MAX as f32)
}

/// Flat upward-facing ring (or disc when `r_inner` is zero) in the XZ plane.
fn add_annulus(mb: &mut MeshBuilder, center: Vec3, r_inner: f32, r_outer: f32, segments: u32, color: [f32; 3]) {
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * TAU;
        let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
        let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());
        if r_inner <= 1e-5 {
            mb.push_triangle(center, center + d1 * r_outer, center + d0 * r_outer, color);
        } else {
            mb.push_quad(
                center + d0 * r_inner,
                center + d1 * r_inner,
                center + d1 * r_outer,
                center + d0 * r_outer,
                color,
            );
        }
    }
}

/// Icosphere squashed into an ellipsoid, coloured by its unit direction.
fn add_ellipsoid<F>(mb: &mut MeshBuilder, center: Vec3, radii: Vec3, subdiv: u32, color_fn: F)
where
    F: FnMut(Vec3) -> [f32; 3],
{
    let mut ball = MeshBuilder::new();
    ball.add_icosphere_colored(Vec3::ZERO, 1.0, subdiv, color_fn);
    mb.add_mesh(&ball.build(), Mat4::from_translation(center) * Mat4::from_scale(radii));
}

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32, lights: bool) {
    mb.add_cylinder(base, 0.16 * scale, 0.12 * scale, 0.6 * scale, 5, WOOD_DARK);
    for (i, (r, h, y)) in [(1.05, 1.3, 0.45), (0.82, 1.15, 1.2), (0.56, 1.05, 1.9)]
        .into_iter()
        .enumerate()
    {
        let col = if i % 2 == 0 { PINE_DARK } else { PINE_MID };
        let layer = base + Vec3::Y * (y * scale);
        mb.add_cylinder(layer, r * scale, 0.0, h * scale, 7, col);
        mb.add_cylinder(
            layer + Vec3::Y * (h * scale * 0.55),
            r * scale * 0.5,
            0.0,
            h * scale * 0.5,
            7,
            SNOW_WHITE,
        );
        if lights {
            for k in 0..5 {
                let a = (k as f32 / 5.0) * TAU + i as f32 * 0.9;
                let p = layer + Vec3::new(a.cos(), 0.12, a.sin()) * (r * scale * 0.86);
                mb.add_icosphere(p, 0.07 * scale, 0, BULB_COLORS[(k + i) % 4]);
            }
        }
    }
    mb.add_icosphere(base + Vec3::Y * (3.05 * scale), 0.13 * scale, 0, GOLD);
}

/// The polished curling sheet itself (drawn with a strong specular sheen).
pub fn build_ice() -> MeshData {
    let mut mb = MeshBuilder::new();
    let len = SHEET_END_Y - SHEET_START_Y;
    let mid_z = -(SHEET_START_Y + SHEET_END_Y) * 0.5;
    mb.add_box(
        Vec3::new(0.0, -0.1, mid_z),
        Vec3::new(SHEET_HALF_W * 2.0, 0.2, len),
        ICE,
    );
    // Frosty lane shading: slightly deeper blue bands down the edges.
    for side in [-1.0_f32, 1.0] {
        mb.add_box(
            Vec3::new(side * (SHEET_HALF_W - 0.2), 0.001, mid_z),
            Vec3::new(0.4, 0.002, len),
            ICE_DEEP,
        );
    }
    mb.build()
}

/// Glowing house rings and painted lines, drawn emissive.
pub fn build_markings() -> MeshData {
    let mut mb = MeshBuilder::new();
    let tee = Vec3::new(0.0, 0.004, -TEE_Y);
    add_annulus(&mut mb, tee, HOUSE_R * 0.66, HOUSE_R, 40, RING_OUTER);
    add_annulus(&mut mb, tee, HOUSE_R * 0.36, HOUSE_R * 0.66, 40, RING_MID);
    add_annulus(&mut mb, tee, HOUSE_R * 0.12, HOUSE_R * 0.36, 32, RING_INNER);
    add_annulus(&mut mb, tee, 0.0, HOUSE_R * 0.12, 20, RING_BUTTON);

    let line = [0.16, 0.30, 0.56];
    let w = SHEET_HALF_W * 2.0;
    // Tee, back, hack, release and centre lines.
    mb.add_box(Vec3::new(0.0, 0.008, -TEE_Y), Vec3::new(w, 0.002, 0.035), line);
    mb.add_box(Vec3::new(0.0, 0.008, -BACK_Y), Vec3::new(w, 0.002, 0.05), line);
    let hack_z = 1.12;
    let center_len = BACK_Y + hack_z;
    mb.add_box(
        Vec3::new(0.0, 0.008, -(BACK_Y - hack_z) * 0.5),
        Vec3::new(0.03, 0.002, center_len),
        line,
    );
    // Subtle release line at y = 0 where the curler twists and lets go of the stone.
    mb.add_box(
        Vec3::new(0.0, 0.008, 0.0),
        Vec3::new(w, 0.002, 0.055),
        [0.34, 0.62, 0.88],
    );
    // Hack line behind the release point.
    mb.add_box(Vec3::new(0.0, 0.008, hack_z), Vec3::new(w, 0.002, 0.04), line);
    // Hog line: bold candy red, stones must fully cross it.
    mb.add_box(Vec3::new(0.0, 0.008, -HOG_Y), Vec3::new(w, 0.002, 0.14), CANDY_RED);
    // Hack footholds where the delivering penguin pushes off.
    for side in [-1.0_f32, 1.0] {
        mb.add_box(Vec3::new(side * 0.24, 0.025, hack_z), Vec3::new(0.18, 0.05, 0.32), COAL);
    }
    mb.build()
}

/// Everything around the sheet: snow, candy-cane boards, banks, pines, lanterns, igloo.
pub fn build_surroundings() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut seed = 0xC0A1_u32;
    let len = SHEET_END_Y - SHEET_START_Y;
    let mid_z = -(SHEET_START_Y + SHEET_END_Y) * 0.5;

    // Snowfield
    mb.add_box(Vec3::new(0.0, -0.22, mid_z), Vec3::new(90.0, 0.4, 110.0), SNOW_BLUE);

    // Candy-cane side boards and end bumpers.
    let board_x = SHEET_HALF_W + 0.09;
    let segs = 36;
    let seg_len = len / segs as f32;
    for i in 0..segs {
        let col = if i % 2 == 0 { CANDY_RED } else { SNOW_WHITE };
        let z = -SHEET_START_Y - (i as f32 + 0.5) * seg_len;
        for side in [-1.0_f32, 1.0] {
            mb.add_box(Vec3::new(side * board_x, 0.09, z), Vec3::new(0.18, 0.22, seg_len), col);
        }
    }
    for (z, col) in [(-SHEET_END_Y - 0.09, CANDY_RED), (-SHEET_START_Y + 0.09, SNOW_WHITE)] {
        mb.add_box(
            Vec3::new(0.0, 0.09, z),
            Vec3::new(board_x * 2.0 + 0.18, 0.22, 0.18),
            col,
        );
    }

    // Lumpy snowbanks hugging the boards.
    for side in [-1.0_f32, 1.0] {
        let mut z = 3.0;
        while z > -SHEET_END_Y - 3.0 {
            let r = 0.55 + xorshift(&mut seed) * 0.5;
            let x = side * (SHEET_HALF_W + 2.3 + xorshift(&mut seed) * 0.9);
            let col = if xorshift(&mut seed) > 0.5 {
                SNOW_WHITE
            } else {
                [0.86, 0.91, 0.99]
            };
            add_ellipsoid(
                &mut mb,
                Vec3::new(x, -0.05, z),
                Vec3::new(r * 1.5, r * 0.62, r * 1.3),
                1,
                |_| col,
            );
            z -= 1.1 + xorshift(&mut seed) * 0.6;
        }
    }
    // Packed-snow spectator terraces beside the house.
    for side in [-1.0_f32, 1.0] {
        mb.add_box(
            Vec3::new(side * (SHEET_HALF_W + 1.0), 0.02, -(TEE_Y - 1.2)),
            Vec3::new(1.3, 0.12, 8.6),
            SNOW_WHITE,
        );
    }

    // Pine forest, denser behind the house.
    for i in 0..26 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let x = side * (SHEET_HALF_W + 6.5 + xorshift(&mut seed) * 10.0);
        let z = 6.0 - xorshift(&mut seed) * (SHEET_END_Y + 14.0);
        let s = 0.9 + xorshift(&mut seed) * 0.9;
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), s, i % 3 == 0);
    }
    for i in 0..9 {
        let x = -12.0 + i as f32 * 3.0 + xorshift(&mut seed) * 1.2;
        let z = -SHEET_END_Y - 7.5 - xorshift(&mut seed) * 6.0;
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), 1.3 + xorshift(&mut seed), i % 2 == 0);
    }

    // Igloo clubhouse behind the back boards.
    let igloo = Vec3::new(0.0, 0.0, -SHEET_END_Y - 3.6);
    add_ellipsoid(&mut mb, igloo, Vec3::new(2.3, 1.7, 2.3), 2, |d| {
        if ((d.y * 5.0).floor() as i32 + ((d.x.atan2(d.z) * 3.0).floor() as i32)) % 2 == 0 {
            SNOW_WHITE
        } else {
            [0.82, 0.89, 0.98]
        }
    });
    mb.add_box(igloo + Vec3::new(0.0, 0.5, 2.2), Vec3::new(1.2, 1.0, 1.0), SNOW_WHITE);
    mb.add_box(
        igloo + Vec3::new(0.0, 0.42, 2.72),
        Vec3::new(0.7, 0.84, 0.05),
        [1.0, 0.78, 0.36],
    );

    // Lantern posts flanking the house and the hack delivery zone, strung with fairy lights.
    for (x, z) in [
        (-(SHEET_HALF_W + 0.42), -(TEE_Y - 3.4)),
        (SHEET_HALF_W + 0.42, -(TEE_Y - 3.4)),
        (-(SHEET_HALF_W + 0.42), -(TEE_Y + 2.6)),
        (SHEET_HALF_W + 0.42, -(TEE_Y + 2.6)),
        (-(SHEET_HALF_W + 0.42), 1.15),
        (SHEET_HALF_W + 0.42, 1.15),
    ] {
        let base = Vec3::new(x, 0.0, z);
        for k in 0..6 {
            let col = if k % 2 == 0 { CANDY_RED } else { SNOW_WHITE };
            mb.add_cylinder(base + Vec3::Y * (k as f32 * 0.4), 0.06, 0.06, 0.4, 6, col);
        }
        mb.add_box(base + Vec3::Y * 2.55, Vec3::splat(0.3), [1.0, 0.86, 0.50]);
        mb.add_cylinder(base + Vec3::Y * 2.7, 0.26, 0.0, 0.22, 4, WOOD_DARK);
    }
    for side in [-1.0_f32, 1.0] {
        let x = side * (SHEET_HALF_W + 0.42);
        for k in 0..13 {
            let t = k as f32 / 12.0;
            let z = -(TEE_Y - 3.4) - t * 6.0;
            let sag = (t - 0.5) * (t - 0.5) * 2.0;
            mb.add_icosphere(Vec3::new(x, 1.95 + sag, z), 0.075, 0, BULB_COLORS[k % 4]);
        }
    }
    mb.build()
}

/// Emissive night sky: moon, stars and aurora ribbons beyond the pines.
pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(-19.0, 25.0, -78.0), 3.4, 1, [1.0, 0.97, 0.84]);
    let mut seed = 0x51AB_u32;
    for _ in 0..150 {
        let x = -75.0 + xorshift(&mut seed) * 150.0;
        let y = 7.0 + xorshift(&mut seed) * 42.0;
        let s = 0.12 + xorshift(&mut seed) * 0.2;
        let col = if xorshift(&mut seed) > 0.8 {
            [1.0, 0.9, 0.7]
        } else {
            [0.85, 0.92, 1.0]
        };
        mb.add_box(Vec3::new(x, y, -84.0), Vec3::splat(s), col);
    }
    mb.build()
}

/// One vertical aurora curtain segment (drawn translucent, many times, with wavy offsets).
pub fn build_aurora_strip() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.push_quad(
        Vec3::new(-0.5, 0.0, 0.0),
        Vec3::new(0.5, 0.0, 0.0),
        Vec3::new(0.5, 1.0, 0.0),
        Vec3::new(-0.5, 1.0, 0.0),
        [1.0, 1.0, 1.0],
    );
    mb.build()
}

fn add_penguin_head(mb: &mut MeshBuilder, center: Vec3, r: f32) {
    // Faces -Z: white cheeks low on the front of a dark head.
    mb.add_icosphere_colored(center, r, 1, |d| {
        if d.z < -0.35 && d.y < 0.45 {
            PENGUIN_BELLY
        } else {
            PENGUIN_DARK
        }
    });
    let beak =
        Mat4::from_translation(center + Vec3::new(0.0, -r * 0.12, -r * 0.82)) * Mat4::from_rotation_x(-FRAC_PI_2);
    mb.add_cylinder_transformed(beak, r * 0.36, 0.0, r * 0.9, 5, BEAK);
    for side in [-1.0_f32, 1.0] {
        let eye = center + Vec3::new(side * r * 0.42, r * 0.28, -r * 0.80);
        mb.add_icosphere(eye, r * 0.2, 0, [1.0, 1.0, 1.0]);
        mb.add_icosphere(eye + Vec3::new(0.0, 0.0, -r * 0.14), r * 0.1, 0, COAL);
    }
}

fn add_team_hat(mb: &mut MeshBuilder, head: Vec3, r: f32, team: Team) {
    let col = team_color(team);
    match team {
        Team::Red => {
            // Floppy Santa hat
            mb.add_cylinder(head + Vec3::Y * (r * 0.55), r * 0.95, r * 0.95, r * 0.3, 8, SNOW_WHITE);
            let cone = Mat4::from_translation(head + Vec3::Y * (r * 0.8)) * Mat4::from_rotation_x(0.5);
            mb.add_cylinder_transformed(cone, r * 0.82, 0.0, r * 1.5, 7, col);
            mb.add_icosphere(head + Vec3::new(0.0, r * 2.05, r * 0.75), r * 0.3, 0, SNOW_WHITE);
        }
        Team::Blue => {
            // Bobble beanie
            mb.add_cylinder(
                head + Vec3::Y * (r * 0.5),
                r * 0.98,
                r * 0.98,
                r * 0.3,
                8,
                [0.80, 0.90, 1.0],
            );
            add_ellipsoid(
                mb,
                head + Vec3::Y * (r * 0.78),
                Vec3::new(r * 0.9, r * 0.7, r * 0.9),
                1,
                |_| col,
            );
            mb.add_icosphere(head + Vec3::Y * (r * 1.55), r * 0.34, 0, [0.90, 0.96, 1.0]);
        }
    }
}

/// A team penguin belly-sliding on a team-coloured ice saucer: this is the curling "stone".
/// Local frame: nose towards -Z (down the sheet), origin on the ice under its centre.
pub fn build_slider(team: Team) -> MeshData {
    let mut mb = MeshBuilder::new();
    let col = team_color(team);
    let pale = [0.55 + col[0] * 0.45, 0.55 + col[1] * 0.45, 0.55 + col[2] * 0.45];
    // Saucer: bold team rim, pale top with a team bullseye so ownership reads from above.
    mb.add_cylinder(Vec3::ZERO, STONE_R * 0.9, STONE_R, 0.05, 14, col);
    mb.add_cylinder(Vec3::Y * 0.05, STONE_R, STONE_R * 0.94, 0.035, 14, col);
    add_annulus(&mut mb, Vec3::Y * 0.086, 0.0, STONE_R * 0.86, 14, pale);

    // Body on its belly
    add_ellipsoid(
        &mut mb,
        Vec3::new(0.0, 0.2, 0.03),
        Vec3::new(0.165, 0.13, 0.24),
        1,
        |d| if d.y < -0.25 { PENGUIN_BELLY } else { PENGUIN_DARK },
    );
    // Flippers flung out like wings
    for side in [-1.0_f32, 1.0] {
        let m = Mat4::from_translation(Vec3::new(side * 0.2, 0.19, 0.02))
            * Mat4::from_rotation_y(side * -0.5)
            * Mat4::from_rotation_z(side * -0.2);
        mb.add_box_transformed(m, Vec3::new(0.2, 0.03, 0.1), PENGUIN_DARK);
    }
    // Feet trailing behind
    for side in [-1.0_f32, 1.0] {
        mb.add_box(Vec3::new(side * 0.07, 0.14, 0.28), Vec3::new(0.07, 0.03, 0.1), BEAK);
    }
    // Scarf collar + head + hat
    let neck = Mat4::from_translation(Vec3::new(0.0, 0.215, -0.185)) * Mat4::from_rotation_x(-FRAC_PI_2);
    mb.add_cylinder_transformed(neck, 0.125, 0.115, 0.06, 8, col);
    mb.add_box(Vec3::new(0.11, 0.2, -0.1), Vec3::new(0.05, 0.03, 0.16), col);
    let head = Vec3::new(0.0, 0.255, -0.27);
    add_penguin_head(&mut mb, head, 0.115);
    add_team_hat(&mut mb, head, 0.115, team);
    mb.build()
}

/// Upright penguin (sweepers and spectators). Faces -Z, origin at its feet.
pub fn build_standing_penguin(scarf: [f32; 3], hat: Option<Team>) -> MeshData {
    let mut mb = MeshBuilder::new();
    add_ellipsoid(
        &mut mb,
        Vec3::new(0.0, 0.27, 0.0),
        Vec3::new(0.17, 0.25, 0.16),
        1,
        |d| {
            if d.z < -0.25 && d.y < 0.6 {
                PENGUIN_BELLY
            } else {
                PENGUIN_DARK
            }
        },
    );
    for side in [-1.0_f32, 1.0] {
        let m = Mat4::from_translation(Vec3::new(side * 0.17, 0.3, -0.02)) * Mat4::from_rotation_z(side * 0.35);
        mb.add_box_transformed(m, Vec3::new(0.04, 0.24, 0.1), PENGUIN_DARK);
        mb.add_box(Vec3::new(side * 0.07, 0.02, -0.06), Vec3::new(0.09, 0.04, 0.14), BEAK);
    }
    mb.add_cylinder(Vec3::new(0.0, 0.44, 0.0), 0.135, 0.125, 0.06, 8, scarf);
    mb.add_box(Vec3::new(0.08, 0.36, -0.12), Vec3::new(0.05, 0.16, 0.03), scarf);
    let head = Vec3::new(0.0, 0.6, -0.01);
    add_penguin_head(&mut mb, head, 0.125);
    if let Some(team) = hat {
        add_team_hat(&mut mb, head, 0.125, team);
    }
    mb.build()
}

/// Delivering penguin in the classic low one-leg curling lunge: front foot sliding, back foot
/// trailed behind, right flipper reaching forward to guide/twist the saucer, left flipper
/// holding a stabilizer broom gliding along the ice. Faces -Z, origin on the ice under center.
pub fn build_curler_lunge(team: Team) -> MeshData {
    let mut mb = MeshBuilder::new();
    let scarf = team_color(team);

    // Forward-pitched torso in a low curling glide.
    let mut torso = MeshBuilder::new();
    torso.add_icosphere_colored(Vec3::ZERO, 1.0, 1, |d| {
        if d.z < -0.22 && d.y < 0.55 {
            PENGUIN_BELLY
        } else {
            PENGUIN_DARK
        }
    });
    let torso_xf = Mat4::from_translation(Vec3::new(0.0, 0.24, 0.04))
        * Mat4::from_rotation_x(-0.62)
        * Mat4::from_scale(Vec3::new(0.175, 0.25, 0.165));
    mb.add_mesh(&torso.build(), torso_xf);

    // Front sliding foot planted flat on the ice.
    mb.add_box(Vec3::new(-0.07, 0.024, -0.10), Vec3::new(0.095, 0.045, 0.16), BEAK);
    // Trailing hack leg & foot stretched sleekly behind.
    let trail_leg = Mat4::from_translation(Vec3::new(0.07, 0.11, 0.28)) * Mat4::from_rotation_x(-1.12);
    mb.add_box_transformed(trail_leg, Vec3::new(0.085, 0.26, 0.09), PENGUIN_DARK);
    let trail_foot = Mat4::from_translation(Vec3::new(0.07, 0.036, 0.45)) * Mat4::from_rotation_x(-0.22);
    mb.add_box_transformed(trail_foot, Vec3::new(0.095, 0.042, 0.15), BEAK);

    // Right flipper extended forward to push & twist the curling saucer.
    let push_flipper = Mat4::from_translation(Vec3::new(0.12, 0.22, -0.22))
        * Mat4::from_rotation_x(-1.18)
        * Mat4::from_rotation_y(-0.24);
    mb.add_box_transformed(push_flipper, Vec3::new(0.055, 0.26, 0.10), PENGUIN_DARK);

    // Left flipper braced out to the side on a curling stabilizer broom.
    let brace_flipper = Mat4::from_translation(Vec3::new(-0.22, 0.24, -0.04))
        * Mat4::from_rotation_z(-0.78)
        * Mat4::from_rotation_x(-0.25);
    mb.add_box_transformed(brace_flipper, Vec3::new(0.05, 0.24, 0.10), PENGUIN_DARK);

    // Stabilizer broom held in the left flipper, trailing lightly on the ice.
    let from = Vec3::new(-0.26, 0.26, -0.12);
    let to = Vec3::new(-0.46, 0.045, 0.46);
    let dir = to - from;
    let len = dir.length();
    let yaw = (-dir.x).atan2(-dir.z);
    let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt();
    let pitch = dir.y.atan2(horiz);
    let shaft_xf =
        Mat4::from_translation((from + to) * 0.5) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(pitch);
    mb.add_box_transformed(shaft_xf, Vec3::new(0.028, 0.028, len), [0.78, 0.60, 0.36]);
    mb.add_box(Vec3::new(-0.47, 0.036, 0.48), Vec3::new(0.22, 0.06, 0.09), scarf);
    mb.add_box(Vec3::new(-0.47, 0.010, 0.48), Vec3::new(0.20, 0.016, 0.075), SNOW_WHITE);

    // Scarf collar + trailing scarf tail streaming back over the shoulder.
    let neck = Mat4::from_translation(Vec3::new(0.0, 0.34, -0.11)) * Mat4::from_rotation_x(-0.45);
    mb.add_cylinder_transformed(neck, 0.13, 0.12, 0.06, 8, scarf);
    let tail = Mat4::from_translation(Vec3::new(0.09, 0.35, 0.10))
        * Mat4::from_rotation_x(-1.25)
        * Mat4::from_rotation_z(-0.18);
    mb.add_box_transformed(tail, Vec3::new(0.055, 0.24, 0.032), scarf);

    // Head lifted forward, eyes fixed on the house.
    let head = Vec3::new(0.0, 0.47, -0.20);
    add_penguin_head(&mut mb, head, 0.125);
    add_team_hat(&mut mb, head, 0.125, team);
    mb.build()
}

/// Curling broom held out in front (-Z) of a sweeper; scrubbed side to side by the app.
pub fn build_broom(team: Team) -> MeshData {
    let mut mb = MeshBuilder::new();
    let from = Vec3::new(0.0, 0.36, -0.12);
    let to = Vec3::new(0.0, 0.05, -0.52);
    let dir = to - from;
    let len = dir.length();
    let m = Mat4::from_translation((from + to) * 0.5) * Mat4::from_rotation_x(dir.y.atan2(-dir.z));
    mb.add_box_transformed(m, Vec3::new(0.03, 0.03, len), [0.78, 0.60, 0.36]);
    mb.add_box(
        Vec3::new(0.0, 0.035, -0.54),
        Vec3::new(0.26, 0.07, 0.1),
        team_color(team),
    );
    mb.add_box(Vec3::new(0.0, 0.008, -0.54), Vec3::new(0.24, 0.016, 0.08), SNOW_WHITE);
    mb.build()
}

/// Grumpy snowman obstacle. Scowls back up the sheet (+Z) at whoever is throwing.
pub fn build_snowman() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_ellipsoid(&mut mb, Vec3::new(0.0, 0.27, 0.0), Vec3::new(0.36, 0.3, 0.36), 1, |d| {
        if d.y < -0.3 { SNOW_BLUE } else { SNOW_WHITE }
    });
    mb.add_icosphere(Vec3::new(0.0, 0.68, 0.0), 0.23, 1, SNOW_WHITE);
    // Coal buttons, eyes and a deep frown
    for y in [0.22, 0.36] {
        mb.add_icosphere(Vec3::new(0.0, y, 0.34), 0.04, 0, COAL);
    }
    for side in [-1.0_f32, 1.0] {
        mb.add_icosphere(Vec3::new(side * 0.085, 0.73, 0.2), 0.036, 0, COAL);
        let brow = Mat4::from_translation(Vec3::new(side * 0.09, 0.8, 0.205)) * Mat4::from_rotation_z(side * -0.55);
        mb.add_box_transformed(brow, Vec3::new(0.12, 0.03, 0.03), COAL);
        mb.add_icosphere(Vec3::new(side * 0.075, 0.585, 0.205), 0.02, 0, COAL);
        // Stick arms planted on hips
        let arm = Mat4::from_translation(Vec3::new(side * 0.38, 0.4, 0.02)) * Mat4::from_rotation_z(side * 0.9);
        mb.add_box_transformed(arm, Vec3::new(0.03, 0.3, 0.03), WOOD_DARK);
    }
    mb.add_icosphere(Vec3::new(0.0, 0.6, 0.22), 0.02, 0, COAL);
    let nose = Mat4::from_translation(Vec3::new(0.0, 0.67, 0.21)) * Mat4::from_rotation_x(FRAC_PI_2);
    mb.add_cylinder_transformed(nose, 0.04, 0.0, 0.2, 5, CARROT);
    // Battered top hat
    mb.add_cylinder(Vec3::new(0.0, 0.87, 0.0), 0.24, 0.24, 0.03, 9, COAL);
    mb.add_cylinder(Vec3::new(0.0, 0.9, 0.0), 0.16, 0.17, 0.07, 9, CANDY_RED);
    mb.add_cylinder(Vec3::new(0.0, 0.97, 0.0), 0.17, 0.18, 0.16, 9, COAL);
    mb.build()
}

/// Unit strip lying on the ice along Z (length 1), for the path preview.
pub fn build_dash() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.02, 0.0), Vec3::new(0.09, 0.012, 1.0), [1.0, 1.0, 1.0]);
    mb.build()
}

/// Landing ring the size of a stone, for the path preview end marker.
pub fn build_target_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_annulus(
        &mut mb,
        Vec3::Y * 0.022,
        STONE_R * 0.72,
        STONE_R * 1.05,
        20,
        [1.0, 1.0, 1.0],
    );
    add_annulus(&mut mb, Vec3::Y * 0.022, 0.0, STONE_R * 0.2, 8, [1.0, 1.0, 1.0]);
    mb.build()
}

/// One swept-ice cell: a glossy patch laid just above the sheet.
pub fn build_slick_patch() -> MeshData {
    let mut mb = MeshBuilder::new();
    let h = ICE_CELL * 0.5;
    mb.push_quad(
        Vec3::new(-h, 0.013, -h),
        Vec3::new(-h, 0.013, h),
        Vec3::new(h, 0.013, h),
        Vec3::new(h, 0.013, -h),
        [1.0, 1.0, 1.0],
    );
    mb.build()
}

/// Soft halo disc hovering over the house.
pub fn build_house_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    add_annulus(&mut mb, Vec3::ZERO, 0.0, 1.0, 28, [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.05), [1.0, 1.0, 1.0]);
    mb.build()
}

pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(0.07), [1.0, 1.0, 1.0]);
    mb.build()
}
