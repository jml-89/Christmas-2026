use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::courses::{Awning, Course, House, Snowman};
use crate::sim::GIFT_RADIUS;

/// Half depth of every house along Z (the gameplay plane is `z = 0`).
pub const HOUSE_HALF_D: f32 = 1.7;

const SNOW_WHITE: [f32; 3] = [0.93, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.72, 0.82, 0.96];
const ICE_ROAD: [f32; 3] = [0.62, 0.72, 0.90];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const WOOD_MID: [f32; 3] = [0.52, 0.33, 0.18];
const BRICK: [f32; 3] = [0.62, 0.25, 0.20];
const BRICK_DARK: [f32; 3] = [0.44, 0.17, 0.15];
const SOOT: [f32; 3] = [0.05, 0.05, 0.07];
const PINE_DARK: [f32; 3] = [0.09, 0.33, 0.21];
const PINE_MID: [f32; 3] = [0.14, 0.45, 0.28];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const SANTA_RED: [f32; 3] = [0.86, 0.12, 0.16];
const SKIN: [f32; 3] = [0.96, 0.78, 0.64];
const FUR: [f32; 3] = [0.55, 0.36, 0.20];
const FUR_DARK: [f32; 3] = [0.38, 0.24, 0.13];
const COAL: [f32; 3] = [0.08, 0.08, 0.10];
const CARROT: [f32; 3] = [0.98, 0.52, 0.12];
const WARM_WINDOW: [f32; 3] = [1.0, 0.80, 0.38];

const WALL_PALETTE: [([f32; 3], [f32; 3]); 7] = [
    ([0.90, 0.82, 0.66], [0.42, 0.20, 0.14]), // cream + oxblood trim
    ([0.70, 0.28, 0.24], [0.94, 0.92, 0.88]), // brick red + white trim
    ([0.30, 0.52, 0.62], [0.95, 0.93, 0.86]), // teal + cream trim
    ([0.48, 0.60, 0.42], [0.30, 0.18, 0.12]), // sage + walnut trim
    ([0.62, 0.56, 0.74], [0.24, 0.20, 0.36]), // lavender + plum trim
    // Elf depot huts (see `courses::DEPOT_STYLE_BASE`)
    ([0.80, 0.16, 0.18], [0.96, 0.94, 0.88]), // candy red + white trim
    ([0.12, 0.50, 0.30], [0.98, 0.80, 0.26]), // elf green + gold trim
];

const BULB_COLORS: [[f32; 3]; 4] = [
    [1.0, 0.22, 0.24],
    [1.0, 0.80, 0.20],
    [0.22, 0.95, 0.50],
    [0.35, 0.78, 1.0],
];

pub const GIFT_STYLES: usize = 6;
const GIFT_PALETTE: [([f32; 3], [f32; 3]); GIFT_STYLES] = [
    ([0.88, 0.14, 0.18], [0.98, 0.82, 0.26]),
    ([0.14, 0.62, 0.34], [0.96, 0.96, 0.98]),
    ([0.20, 0.46, 0.90], [0.98, 0.82, 0.26]),
    ([0.96, 0.78, 0.20], [0.86, 0.14, 0.18]),
    ([0.62, 0.26, 0.78], [0.80, 0.96, 0.98]),
    ([0.96, 0.96, 0.98], [0.14, 0.62, 0.34]),
];

fn add_pine_tree(mb: &mut MeshBuilder, base: Vec3, scale: f32) {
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

fn add_house(mb: &mut MeshBuilder, h: &House) {
    let (wall, trim) = WALL_PALETTE[h.style as usize % WALL_PALETTE.len()];
    let d = HOUSE_HALF_D;
    let span = h.roof_half_span();
    let apex_y = h.wall_h + h.roof_h;

    // Walls + stone plinth
    mb.add_box(
        Vec3::new(h.x, h.wall_h * 0.5, 0.0),
        Vec3::new(h.half_w * 2.0, h.wall_h, d * 2.0),
        wall,
    );
    mb.add_box(
        Vec3::new(h.x, 0.18, 0.0),
        Vec3::new(h.half_w * 2.0 + 0.16, 0.36, d * 2.0 + 0.16),
        [0.46, 0.48, 0.56],
    );

    // Snow-laden pitched roof (ridge runs along Z so the gable faces the camera)
    let zo = d + 0.28;
    let eave_y = h.wall_h - 0.02;
    mb.push_quad(
        Vec3::new(h.x + span, eave_y, zo),
        Vec3::new(h.x + span, eave_y, -zo),
        Vec3::new(h.x, apex_y, -zo),
        Vec3::new(h.x, apex_y, zo),
        SNOW_WHITE,
    );
    mb.push_quad(
        Vec3::new(h.x - span, eave_y, -zo),
        Vec3::new(h.x - span, eave_y, zo),
        Vec3::new(h.x, apex_y, zo),
        Vec3::new(h.x, apex_y, -zo),
        SNOW_BLUE,
    );
    // Front bargeboard + inset gable, back gable
    mb.push_triangle(
        Vec3::new(h.x - span, eave_y, zo),
        Vec3::new(h.x + span, eave_y, zo),
        Vec3::new(h.x, apex_y, zo),
        trim,
    );
    let inset = 0.80;
    mb.push_triangle(
        Vec3::new(h.x - span * inset, eave_y + 0.04, zo + 0.02),
        Vec3::new(h.x + span * inset, eave_y + 0.04, zo + 0.02),
        Vec3::new(h.x, eave_y + 0.04 + h.roof_h * inset, zo + 0.02),
        wall,
    );
    mb.push_triangle(
        Vec3::new(h.x + span, eave_y, -zo),
        Vec3::new(h.x - span, eave_y, -zo),
        Vec3::new(h.x, apex_y, -zo),
        trim,
    );
    // Underside of the front overhang so the eaves read as solid
    mb.add_box(
        Vec3::new(h.x, eave_y - 0.06, d + 0.14),
        Vec3::new(span * 2.0, 0.12, 0.30),
        trim,
    );

    // Brick chimney: four walls around a sooty open flue, with a snowy stone rim
    let cw = h.chimney_w;
    let cd = 1.5;
    let lo = h
        .roof_y_at(h.chimney_x - cw * 0.5)
        .min(h.roof_y_at(h.chimney_x + cw * 0.5))
        - 0.3;
    let top = h.chimney_top - 0.16;
    let ch = top - lo;
    let cy = lo + ch * 0.5;
    let t = 0.24;
    mb.add_box(
        Vec3::new(h.chimney_x - cw * 0.5 + t * 0.5, cy, 0.0),
        Vec3::new(t, ch, cd),
        BRICK,
    );
    mb.add_box(
        Vec3::new(h.chimney_x + cw * 0.5 - t * 0.5, cy, 0.0),
        Vec3::new(t, ch, cd),
        BRICK_DARK,
    );
    mb.add_box(
        Vec3::new(h.chimney_x, cy, cd * 0.5 - t * 0.5),
        Vec3::new(cw, ch, t),
        BRICK,
    );
    mb.add_box(
        Vec3::new(h.chimney_x, cy, -cd * 0.5 + t * 0.5),
        Vec3::new(cw, ch, t),
        BRICK_DARK,
    );
    mb.add_box(
        Vec3::new(h.chimney_x, top - 0.55, 0.0),
        Vec3::new(cw - t * 2.0, 0.04, cd - t * 2.0),
        SOOT,
    );
    // Rim ring
    let rw = cw + 0.22;
    let rd = cd + 0.22;
    let ry = top + 0.08;
    mb.add_box(
        Vec3::new(h.chimney_x - rw * 0.5 + 0.17, ry, 0.0),
        Vec3::new(0.34, 0.16, rd),
        SNOW_WHITE,
    );
    mb.add_box(
        Vec3::new(h.chimney_x + rw * 0.5 - 0.17, ry, 0.0),
        Vec3::new(0.34, 0.16, rd),
        SNOW_WHITE,
    );
    mb.add_box(
        Vec3::new(h.chimney_x, ry, rd * 0.5 - 0.17),
        Vec3::new(rw, 0.16, 0.34),
        SNOW_WHITE,
    );
    mb.add_box(
        Vec3::new(h.chimney_x, ry, -rd * 0.5 + 0.17),
        Vec3::new(rw, 0.16, 0.34),
        SNOW_WHITE,
    );

    // Front door, step and window frames
    let zf = d + 0.03;
    mb.add_box(Vec3::new(h.x, 1.05, zf), Vec3::new(0.95, 1.75, 0.08), trim);
    mb.add_box(Vec3::new(h.x, 1.0, zf + 0.04), Vec3::new(0.75, 1.55, 0.06), WOOD_MID);
    mb.add_box(Vec3::new(h.x + 0.24, 1.0, zf + 0.09), Vec3::splat(0.09), GOLD);
    mb.add_box(Vec3::new(h.x, 0.12, d + 0.45), Vec3::new(1.3, 0.24, 0.7), SNOW_WHITE);
    for w in window_spots(h) {
        mb.add_box(
            Vec3::new(w.x, w.y, zf),
            Vec3::new(w.z + 0.2, w.z * 1.15 + 0.2, 0.08),
            trim,
        );
        mb.add_box(
            Vec3::new(w.x, w.y - w.z * 0.575 - 0.14, zf + 0.06),
            Vec3::new(w.z + 0.36, 0.12, 0.2),
            SNOW_WHITE,
        );
    }

    // Weathervane post (the spinning arrow is drawn dynamically)
    if h.has_vane {
        mb.add_cylinder(Vec3::new(h.x, apex_y - 0.05, 0.9), 0.04, 0.03, 0.9, 5, COAL);
    }
}

/// Window centres on the front wall as `(x, y, size)`.
fn window_spots(h: &House) -> Vec<Vec3> {
    let mut out = Vec::new();
    let off = (h.half_w * 0.58).max(1.2);
    let size = 0.72;
    let rows: &[f32] = if h.wall_h > 4.2 { &[0.36, 0.76] } else { &[0.56] };
    for &ry in rows {
        let y = (h.wall_h * ry).max(1.45);
        out.push(Vec3::new(h.x - off, y, size));
        out.push(Vec3::new(h.x + off, y, size));
    }
    if h.wall_h > 4.2 {
        out.push(Vec3::new(h.x, h.wall_h * 0.76, size));
    }
    out
}

pub fn vane_pivot(h: &House) -> Vec3 {
    Vec3::new(h.x, h.wall_h + h.roof_h + 0.85, 0.9)
}

fn add_snowman(mb: &mut MeshBuilder, s: &Snowman) {
    let body = s.body();
    let head = s.head();
    mb.add_icosphere(Vec3::new(body.x, body.y, 0.0), Snowman::BODY_R, 1, SNOW_WHITE);
    mb.add_icosphere(Vec3::new(head.x, head.y, 0.0), Snowman::HEAD_R, 1, SNOW_WHITE);
    // Coal buttons, eyes, carrot nose facing the camera
    for dy in [-0.15_f32, 0.2] {
        mb.add_box(
            Vec3::new(body.x, body.y + dy, Snowman::BODY_R - 0.04),
            Vec3::splat(0.11),
            COAL,
        );
    }
    for dx in [-0.17_f32, 0.17] {
        mb.add_box(
            Vec3::new(head.x + dx, head.y + 0.12, Snowman::HEAD_R - 0.06),
            Vec3::splat(0.09),
            COAL,
        );
    }
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(head.x, head.y, Snowman::HEAD_R - 0.05))
            * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
        0.09,
        0.0,
        0.42,
        5,
        CARROT,
    );
    // Top hat + scarf
    mb.add_cylinder(Vec3::new(head.x, head.y + 0.36, 0.0), 0.46, 0.46, 0.06, 8, COAL);
    mb.add_cylinder(Vec3::new(head.x, head.y + 0.40, 0.0), 0.30, 0.28, 0.42, 8, COAL);
    mb.add_cylinder(Vec3::new(head.x, head.y - 0.50, 0.0), 0.44, 0.40, 0.16, 8, SANTA_RED);
    // Stick arms
    for sx in [-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(body.x + sx * 0.95, body.y + 0.42, 0.0)) * Mat4::from_rotation_z(sx * 0.5),
            Vec3::new(0.7, 0.06, 0.06),
            WOOD_DARK,
        );
    }
}

fn add_awning(mb: &mut MeshBuilder, a: &Awning) {
    let delta = a.b - a.a;
    let len = delta.length();
    let ang = delta.y.atan2(delta.x);
    let mid = (a.a + a.b) * 0.5;
    let stripes = 5;
    let depth = 2.2;
    let sw = depth / stripes as f32;
    for i in 0..stripes {
        let z = -depth * 0.5 + sw * (i as f32 + 0.5);
        let col = if i % 2 == 0 { SANTA_RED } else { SNOW_WHITE };
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(mid.x, mid.y, z)) * Mat4::from_rotation_z(ang),
            Vec3::new(len, 0.12, sw),
            col,
        );
    }
    // Support struts back to the wall
    for z in [-depth * 0.5 + 0.08, depth * 0.5 - 0.08] {
        mb.add_box(Vec3::new(mid.x, a.b.y - 0.35, z), Vec3::new(len, 0.06, 0.06), WOOD_DARK);
    }
}

/// Static village: snowfield, street, houses, snowmen, awnings, trees and far mountains.
pub fn build_world(course: &Course) -> MeshData {
    let mut mb = MeshBuilder::new();
    let x0 = -46.0;
    let x1 = course.length + 46.0;
    let cx = (x0 + x1) * 0.5;
    let w = x1 - x0;

    mb.add_box(Vec3::new(cx, -0.25, -2.0), Vec3::new(w, 0.5, 100.0), SNOW_WHITE);
    mb.add_box(Vec3::new(cx, 0.015, 3.9), Vec3::new(w, 0.03, 2.4), ICE_ROAD);

    for h in &course.houses {
        add_house(&mut mb, h);
    }
    for s in &course.snowmen {
        add_snowman(&mut mb, s);
    }
    for a in &course.awnings {
        add_awning(&mut mb, a);
    }

    // Lamp posts in the gaps behind the gameplay plane + snow drifts
    for pair in course.houses.windows(2) {
        let gx = (pair[0].x + pair[0].half_w + pair[1].x - pair[1].half_w) * 0.5;
        mb.add_cylinder(Vec3::new(gx, 0.0, -2.4), 0.07, 0.05, 2.6, 6, COAL);
        mb.add_box(Vec3::new(gx, 2.62, -2.4), Vec3::new(0.34, 0.06, 0.34), COAL);
        mb.add_cylinder(Vec3::new(gx, 0.0, 2.3), 1.1, 0.5, 0.22, 7, SNOW_BLUE);
    }

    // Pine forest and rolling drifts behind the street
    let mut x = x0 + 3.0;
    let mut i = 0u32;
    while x < x1 {
        let jitter = ((i * 37 % 11) as f32) / 11.0;
        let z = -5.0 - jitter * 7.0;
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), 1.3 + jitter * 0.9);
        if i.is_multiple_of(3) {
            mb.add_cylinder(
                Vec3::new(x + 2.0, 0.0, -9.0 - jitter * 4.0),
                5.5,
                2.6,
                1.1,
                7,
                SNOW_BLUE,
            );
        }
        x += 3.4 + jitter * 2.6;
        i += 1;
    }

    // Twilight mountain range
    let mut x = x0;
    let mut i = 0u32;
    while x < x1 + 10.0 {
        let k = ((i * 53 % 7) as f32) / 7.0;
        let rad = 8.5 + k * 3.0;
        let height = 11.0 + k * 7.0;
        let z = -34.0 - k * 6.0;
        let lower = height * 0.62;
        mb.add_cylinder(Vec3::new(x, -0.2, z), rad, rad * 0.38, lower, 5, [0.15, 0.22, 0.42]);
        mb.add_cylinder(
            Vec3::new(x, lower - 0.26, z),
            rad * 0.40,
            0.0,
            height - lower,
            5,
            SNOW_BLUE,
        );
        x += 9.5 + k * 3.0;
        i += 1;
    }

    mb.build()
}

/// Emissive night sky: moon and stars far behind the mountains.
pub fn build_sky(course: &Course) -> MeshData {
    let mut mb = MeshBuilder::new();
    let x0 = -60.0;
    let x1 = course.length + 60.0;
    mb.add_icosphere(
        Vec3::new(course.length * 0.5 + 12.0, 25.0, -52.0),
        3.2,
        1,
        [1.0, 0.97, 0.84],
    );
    let mut seed = 0x51AB_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32) / (u32::MAX as f32)
    };
    for _ in 0..140 {
        let x = x0 + next() * (x1 - x0);
        let y = 9.0 + next() * 30.0;
        let s = 0.10 + next() * 0.16;
        let tw = next();
        let col = if tw > 0.8 { [1.0, 0.9, 0.7] } else { [0.85, 0.92, 1.0] };
        mb.add_box(Vec3::new(x, y, -55.0), Vec3::new(s, s, 0.02), col);
    }
    mb.build()
}

/// Windows and fairy lights for one house (dim until its gift arrives).
pub fn build_house_glow(h: &House) -> MeshData {
    let mut mb = MeshBuilder::new();
    let zf = HOUSE_HALF_D + 0.09;
    for w in window_spots(h) {
        mb.add_box(Vec3::new(w.x, w.y, zf), Vec3::new(w.z, w.z * 1.15, 0.04), WARM_WINDOW);
        // Mullions
        mb.add_box(
            Vec3::new(w.x, w.y, zf + 0.02),
            Vec3::new(0.06, w.z * 1.15, 0.03),
            [0.5, 0.36, 0.2],
        );
        mb.add_box(
            Vec3::new(w.x, w.y, zf + 0.02),
            Vec3::new(w.z, 0.06, 0.03),
            [0.5, 0.36, 0.2],
        );
    }
    // Round attic window
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(h.x, h.wall_h + h.roof_h * 0.30, HOUSE_HALF_D + 0.30))
            * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
        0.34,
        0.34,
        0.05,
        8,
        WARM_WINDOW,
    );
    // Fairy lights strung along both bargeboards
    let span = h.roof_half_span();
    let z = HOUSE_HALF_D + 0.36;
    let per_side = ((span / 0.55) as usize).max(3);
    let mut k = h.style as usize;
    for side in [-1.0_f32, 1.0] {
        for i in 0..per_side {
            let f = (i as f32 + 0.5) / per_side as f32;
            let x = h.x + side * span * (1.0 - f);
            let y = h.wall_h + h.roof_h * f - 0.14;
            mb.add_icosphere(Vec3::new(x, y, z), 0.10, 0, BULB_COLORS[k % BULB_COLORS.len()]);
            k += 1;
        }
    }
    // Door wreath
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(h.x, 1.42, HOUSE_HALF_D + 0.10))
            * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
        0.24,
        0.24,
        0.06,
        8,
        [0.2, 0.9, 0.4],
    );
    mb.build()
}

/// Weathervane arrow pointing along local +X, pivoting about its origin.
pub fn build_vane() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::new(1.1, 0.05, 0.05), GOLD);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(0.50, 0.0, 0.0)) * Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2),
        0.16,
        0.0,
        0.30,
        4,
        GOLD,
    );
    mb.add_box(Vec3::new(-0.48, 0.0, 0.0), Vec3::new(0.22, 0.30, 0.03), GOLD);
    mb.add_icosphere(Vec3::new(0.0, 0.14, 0.0), 0.09, 0, GOLD);
    mb.build()
}

/// Santa's sleigh facing +X with its origin at the gift hatch.
pub fn build_sleigh() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Runners
    for z in [-0.52_f32, 0.52] {
        mb.add_box(Vec3::new(0.0, -0.62, z), Vec3::new(2.9, 0.08, 0.08), GOLD);
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(1.62, -0.42, z)) * Mat4::from_rotation_z(0.9),
            Vec3::new(0.6, 0.08, 0.08),
            GOLD,
        );
        for x in [-0.8_f32, 0.6] {
            mb.add_box(Vec3::new(x, -0.44, z), Vec3::new(0.08, 0.30, 0.08), GOLD);
        }
    }
    // Hull
    mb.add_box(Vec3::new(0.0, -0.08, 0.0), Vec3::new(2.5, 0.50, 1.2), SANTA_RED);
    mb.add_box(Vec3::new(-1.08, 0.48, 0.0), Vec3::new(0.34, 0.70, 1.2), SANTA_RED);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(1.22, 0.34, 0.0)) * Mat4::from_rotation_z(-0.5),
        Vec3::new(0.26, 0.62, 1.2),
        SANTA_RED,
    );
    mb.add_box(Vec3::new(0.0, 0.19, 0.61), Vec3::new(2.5, 0.07, 0.04), GOLD);
    mb.add_box(Vec3::new(0.0, 0.19, -0.61), Vec3::new(2.5, 0.07, 0.04), GOLD);
    mb.add_box(Vec3::new(-1.08, 0.86, 0.0), Vec3::new(0.40, 0.08, 1.26), GOLD);
    // Toy sack
    mb.add_icosphere(Vec3::new(-0.52, 0.62, 0.0), 0.62, 1, [0.20, 0.52, 0.30]);
    mb.add_cylinder(Vec3::new(-0.52, 1.10, 0.0), 0.20, 0.30, 0.22, 6, GOLD);
    mb.add_box(Vec3::new(-0.20, 1.02, 0.18), Vec3::splat(0.30), [0.20, 0.46, 0.90]);
    // Santa
    mb.add_icosphere(Vec3::new(0.45, 0.50, 0.0), 0.46, 1, SANTA_RED);
    mb.add_cylinder(Vec3::new(0.45, 0.34, 0.0), 0.48, 0.48, 0.10, 8, COAL);
    mb.add_icosphere(Vec3::new(0.52, 1.08, 0.0), 0.27, 1, SKIN);
    mb.add_icosphere(Vec3::new(0.66, 0.92, 0.0), 0.24, 0, SNOW_WHITE);
    mb.add_cylinder(Vec3::new(0.50, 1.24, 0.0), 0.29, 0.29, 0.09, 8, SNOW_WHITE);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(0.50, 1.30, 0.0)) * Mat4::from_rotation_z(0.45),
        0.25,
        0.0,
        0.55,
        6,
        SANTA_RED,
    );
    mb.add_icosphere(Vec3::new(0.24, 1.78, 0.0), 0.10, 0, SNOW_WHITE);
    // Arms holding the reins
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.86, 0.62, 0.0)) * Mat4::from_rotation_z(-0.3),
        Vec3::new(0.55, 0.16, 0.9),
        SANTA_RED,
    );
    // Lantern on the prow
    mb.add_box(Vec3::new(1.45, 0.72, 0.0), Vec3::splat(0.18), [1.0, 0.86, 0.45]);
    mb.build()
}

/// One reindeer facing +X; `lead` gets the famous red nose.
pub fn build_reindeer(lead: bool) -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.05, 0.46, 0.42), FUR);
    mb.add_box(Vec3::new(-0.50, 0.12, 0.0), Vec3::new(0.14, 0.16, 0.14), SNOW_WHITE);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.52, 0.30, 0.0)) * Mat4::from_rotation_z(-0.6),
        Vec3::new(0.26, 0.62, 0.28),
        FUR,
    );
    mb.add_box(Vec3::new(0.78, 0.60, 0.0), Vec3::new(0.46, 0.28, 0.30), FUR);
    let nose = if lead { [1.0, 0.16, 0.14] } else { COAL };
    mb.add_icosphere(Vec3::new(1.04, 0.58, 0.0), if lead { 0.11 } else { 0.07 }, 0, nose);
    for z in [-0.11_f32, 0.11] {
        mb.add_box(Vec3::new(0.86, 0.68, z * 1.3), Vec3::splat(0.05), COAL);
        // Antlers
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.66, 0.92, z * 1.4)) * Mat4::from_rotation_z(0.35),
            Vec3::new(0.05, 0.42, 0.05),
            [0.80, 0.70, 0.52],
        );
        mb.add_box(
            Vec3::new(0.70, 1.02, z * 1.4),
            Vec3::new(0.22, 0.05, 0.05),
            [0.80, 0.70, 0.52],
        );
    }
    // Galloping legs
    for (x, rot) in [(-0.38_f32, 0.55_f32), (0.36, -0.55)] {
        for z in [-0.14_f32, 0.14] {
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(x - rot * 0.3, -0.42, z)) * Mat4::from_rotation_z(rot),
                Vec3::new(0.10, 0.50, 0.10),
                FUR_DARK,
            );
        }
    }
    // Harness with a sleigh bell
    mb.add_box(Vec3::new(0.22, 0.0, 0.0), Vec3::new(0.12, 0.50, 0.46), SANTA_RED);
    mb.add_icosphere(Vec3::new(0.34, -0.22, 0.0), 0.07, 0, GOLD);
    mb.build()
}

/// Thin leather rein spanning local X from 0 to 1.
pub fn build_rein() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.0, 0.03, 0.03), WOOD_DARK);
    mb.build()
}

/// Wrapped gift box centred on its origin, sized to match the physics radius.
pub fn build_gift(style: usize) -> MeshData {
    let (paper, ribbon) = GIFT_PALETTE[style % GIFT_STYLES];
    let s = GIFT_RADIUS * 1.62;
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(s), paper);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 0.22, s * 1.04, s * 1.04), ribbon);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 1.04, s * 1.04, s * 0.22), ribbon);
    for dx in [-0.11_f32, 0.11] {
        mb.add_icosphere(Vec3::new(dx, s * 0.5 + 0.06, 0.0), 0.10, 0, ribbon);
    }
    mb.build()
}

pub struct GuideMeshes {
    pub dash_outer: MeshData,
    pub dash_inner: MeshData,
    pub target_outer: MeshData,
    pub target_inner: MeshData,
}

/// Dark-rimmed bombsight dashes + landing marker.
pub fn build_guides() -> GuideMeshes {
    let mut dash_outer = MeshBuilder::new();
    dash_outer.add_box(
        Vec3::new(0.0, 0.0, -0.04),
        Vec3::new(1.0, 0.20, 0.04),
        [0.02, 0.03, 0.08],
    );
    let mut dash_inner = MeshBuilder::new();
    dash_inner.add_box(Vec3::ZERO, Vec3::new(0.86, 0.10, 0.06), [1.0, 1.0, 1.0]);

    let ring = |mb: &mut MeshBuilder, r: f32, w: f32, z: f32, col: [f32; 3]| {
        let n = 12;
        for i in 0..n {
            let a = (i as f32 / n as f32) * std::f32::consts::TAU;
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(a.cos() * r, a.sin() * r, z))
                    * Mat4::from_rotation_z(a + std::f32::consts::FRAC_PI_2),
                Vec3::new(r * 0.56, w, 0.05),
                col,
            );
        }
    };
    let mut target_outer = MeshBuilder::new();
    ring(&mut target_outer, 0.36, 0.20, -0.04, [0.02, 0.03, 0.08]);
    let mut target_inner = MeshBuilder::new();
    ring(&mut target_inner, 0.36, 0.10, 0.0, [1.0, 1.0, 1.0]);
    target_inner.add_box(Vec3::ZERO, Vec3::new(0.14, 0.14, 0.06), [1.0, 1.0, 1.0]);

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

pub fn build_puff() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.5, 1, [1.0, 1.0, 1.0]);
    mb.build()
}
