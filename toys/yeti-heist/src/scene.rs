use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use glam::{Mat4, Vec3};

use crate::world::{Building, GIFT_STYLES};

/// Half depth of every building along Z (the gameplay plane is `z = 0`).
pub const HALF_D: f32 = 1.7;
/// Lamp posts stand just behind the buildings and reach an arm over the swing plane.
pub const LAMP_Z: f32 = -2.5;
pub const MOUNTAIN_PERIOD: f32 = 90.0;
pub const TREE_PERIOD: f32 = 44.0;

const SNOW_WHITE: [f32; 3] = [0.93, 0.96, 1.0];
const SNOW_BLUE: [f32; 3] = [0.70, 0.80, 0.96];
const WOOD_DARK: [f32; 3] = [0.28, 0.17, 0.10];
const WOOD_MID: [f32; 3] = [0.52, 0.33, 0.18];
const BRICK: [f32; 3] = [0.62, 0.25, 0.20];
const PINE_DARK: [f32; 3] = [0.09, 0.33, 0.21];
const PINE_MID: [f32; 3] = [0.14, 0.45, 0.28];
const GOLD: [f32; 3] = [0.98, 0.78, 0.22];
const RED: [f32; 3] = [0.86, 0.12, 0.16];
const WARM_WINDOW: [f32; 3] = [1.0, 0.80, 0.38];
const FUR_WHITE: [f32; 3] = [0.90, 0.95, 1.0];
const FUR_ICE: [f32; 3] = [0.66, 0.82, 0.96];
const FUR_SHADE: [f32; 3] = [0.50, 0.66, 0.88];
const YETI_SKIN: [f32; 3] = [0.24, 0.34, 0.56];
const BURLAP: [f32; 3] = [0.56, 0.40, 0.22];
const BURLAP_DARK: [f32; 3] = [0.42, 0.29, 0.15];

const WALL_PALETTE: [([f32; 3], [f32; 3]); 5] = [
    ([0.58, 0.30, 0.26], [0.90, 0.86, 0.78]), // brick red + cream trim
    ([0.30, 0.44, 0.56], [0.92, 0.90, 0.84]), // slate blue
    ([0.72, 0.64, 0.50], [0.40, 0.20, 0.14]), // sandstone + oxblood
    ([0.40, 0.50, 0.38], [0.28, 0.18, 0.12]), // sage
    ([0.50, 0.42, 0.60], [0.22, 0.18, 0.34]), // plum
];

const BULB_COLORS: [[f32; 3]; 4] = [
    [1.0, 0.22, 0.24],
    [1.0, 0.80, 0.20],
    [0.22, 0.95, 0.50],
    [0.35, 0.78, 1.0],
];

const GIFT_PALETTE: [([f32; 3], [f32; 3]); GIFT_STYLES as usize] = [
    ([0.88, 0.14, 0.18], [0.98, 0.82, 0.26]),
    ([0.14, 0.62, 0.34], [0.96, 0.96, 0.98]),
    ([0.20, 0.46, 0.90], [0.98, 0.82, 0.26]),
    ([0.96, 0.78, 0.20], [0.86, 0.14, 0.18]),
    ([0.62, 0.26, 0.78], [0.80, 0.96, 0.98]),
    ([0.96, 0.96, 0.98], [0.14, 0.62, 0.34]),
];

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32) / (u32::MAX as f32)
    }
}

/// Opaque body of one building: walls, snowy flat roof and chimney.
pub fn build_building(b: &Building) -> MeshData {
    let (wall, trim) = WALL_PALETTE[b.style as usize % WALL_PALETTE.len()];
    let mut mb = MeshBuilder::new();
    let w = b.x1 - b.x0;
    let cx = (b.x0 + b.x1) * 0.5;
    mb.add_box(
        Vec3::new(cx, b.top * 0.5 - 1.0, 0.0),
        Vec3::new(w, b.top + 2.0, HALF_D * 2.0),
        wall,
    );
    // Cornice + snow slab whose top face is the collision surface.
    mb.add_box(
        Vec3::new(cx, b.top - 0.36, 0.0),
        Vec3::new(w + 0.16, 0.24, HALF_D * 2.0 + 0.24),
        trim,
    );
    mb.add_box(
        Vec3::new(cx, b.top - 0.12, 0.0),
        Vec3::new(w + 0.26, 0.24, HALF_D * 2.0 + 0.34),
        SNOW_WHITE,
    );
    // Snow drifts so the roofs don't read as billiard tables.
    let mut rng = Lcg(b.id.wrapping_mul(2654435761).max(1));
    for _ in 0..3 {
        let x = b.x0 + 0.8 + rng.next() * (w - 1.6).max(0.1);
        let z = -HALF_D + 0.5 + rng.next() * 0.7;
        mb.add_icosphere(Vec3::new(x, b.top - 0.12, z), 0.35 + rng.next() * 0.3, 0, SNOW_BLUE);
    }
    if let Some(c) = b.chimney {
        mb.add_box(
            Vec3::new(c.x, b.top + c.h * 0.5 - 0.1, 0.0),
            Vec3::new(c.half_w * 2.0, c.h - 0.2, 1.3),
            BRICK,
        );
        mb.add_box(
            Vec3::new(c.x, b.top + c.h - 0.1, 0.0),
            Vec3::new(c.half_w * 2.0 + 0.16, 0.2, 1.46),
            SNOW_WHITE,
        );
    }
    // Window frames (the glowing panes live in a separate mesh).
    for p in window_spots(b) {
        mb.add_box(p - Vec3::Z * 0.02, Vec3::new(0.84, 1.04, 0.06), trim);
    }
    mb.build()
}

fn window_spots(b: &Building) -> Vec<Vec3> {
    let w = b.x1 - b.x0;
    let cols = ((w - 0.8) / 1.5).floor().max(1.0) as i32;
    let pitch = w / cols as f32;
    let mut out = Vec::new();
    let mut y = b.top - 1.5;
    while y > 0.4 {
        for c in 0..cols {
            out.push(Vec3::new(b.x0 + pitch * (c as f32 + 0.5), y, HALF_D + 0.03));
        }
        y -= 1.7;
    }
    out
}

/// Window panes: dim while the house sleeps, blazing once the town wakes.
pub fn build_building_windows(b: &Building) -> MeshData {
    let mut mb = MeshBuilder::new();
    for p in window_spots(b) {
        mb.add_box(p + Vec3::Z * 0.02, Vec3::new(0.66, 0.86, 0.04), WARM_WINDOW);
        mb.add_box(p + Vec3::Z * 0.05, Vec3::new(0.06, 0.86, 0.02), [0.3, 0.2, 0.1]);
    }
    mb.build()
}

/// Fairy lights strung along the front cornice (always twinkling).
pub fn build_building_lights(b: &Building) -> MeshData {
    let mut mb = MeshBuilder::new();
    let w = b.x1 - b.x0;
    let n = (w / 0.7).floor() as usize;
    for i in 0..n {
        let f = (i as f32 + 0.5) / n as f32;
        let sag = 0.14 * (f * TAU * 2.0).cos();
        mb.add_icosphere(
            Vec3::new(b.x0 + w * f, b.top - 0.58 + sag, HALF_D + 0.18),
            0.085,
            0,
            BULB_COLORS[(i + b.id as usize) % BULB_COLORS.len()],
        );
    }
    mb.build()
}

/// The yeti, centred on its collision circle, facing +X with one arm raised along +Y.
pub fn build_yeti() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xBEEF_1234);
    let mut fur = |_dir: Vec3| -> [f32; 3] {
        match (rng.next() * 3.0) as u32 {
            0 => FUR_WHITE,
            1 => FUR_ICE,
            _ => FUR_SHADE,
        }
    };
    // Shaggy pear-shaped body + head
    mb.add_icosphere_colored(Vec3::new(0.0, -0.08, 0.0), 0.50, 1, &mut fur);
    mb.add_icosphere_colored(Vec3::new(0.06, 0.42, 0.0), 0.34, 1, &mut fur);
    // Face: dark muzzle plate, glowing eyes, toothy underbite
    mb.add_box(Vec3::new(0.30, 0.40, 0.10), Vec3::new(0.16, 0.26, 0.38), YETI_SKIN);
    for z in [0.02_f32, 0.24] {
        mb.add_box(Vec3::new(0.385, 0.47, z), Vec3::new(0.04, 0.07, 0.08), [1.0, 0.92, 0.4]);
        mb.add_box(Vec3::new(0.39, 0.30, z), Vec3::new(0.04, 0.08, 0.05), SNOW_WHITE);
    }
    // Stubby horns
    for z in [-0.2_f32, 0.2] {
        let m = Mat4::from_translation(Vec3::new(0.02, 0.66, z))
            * Mat4::from_rotation_x(z.signum() * 0.5);
        mb.add_cylinder_transformed(m, 0.07, 0.0, 0.22, 5, [0.82, 0.76, 0.62]);
    }
    // A Santa hat that is clearly too small
    let hat = Mat4::from_translation(Vec3::new(0.02, 0.70, 0.0)) * Mat4::from_rotation_z(0.5);
    mb.add_cylinder_transformed(hat, 0.16, 0.16, 0.07, 7, SNOW_WHITE);
    mb.add_cylinder_transformed(
        hat * Mat4::from_translation(Vec3::Y * 0.07),
        0.14,
        0.0,
        0.34,
        7,
        RED,
    );
    mb.add_icosphere(hat.transform_point3(Vec3::new(0.0, 0.43, 0.0)), 0.07, 0, SNOW_WHITE);
    // Raised rope arm and a trailing arm that clutches the sack strap
    mb.add_box(Vec3::new(0.0, 0.62, 0.36), Vec3::new(0.18, 0.62, 0.18), FUR_ICE);
    mb.add_icosphere(Vec3::new(0.0, 0.95, 0.36), 0.13, 0, YETI_SKIN);
    let back = Mat4::from_translation(Vec3::new(-0.26, 0.02, -0.34)) * Mat4::from_rotation_z(0.9);
    mb.add_box_transformed(back, Vec3::new(0.18, 0.5, 0.18), FUR_SHADE);
    // Dangling legs with big feet
    for (x, z) in [(0.14_f32, 0.2_f32), (-0.1, -0.2)] {
        mb.add_box(Vec3::new(x, -0.56, z), Vec3::new(0.2, 0.3, 0.2), FUR_ICE);
        mb.add_box(Vec3::new(x + 0.08, -0.72, z), Vec3::new(0.34, 0.12, 0.24), YETI_SKIN);
    }
    mb.build()
}

/// Unit-radius loot sack with its tied neck pointing along +Y.
pub fn build_sack() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x5AC0_0001);
    mb.add_icosphere_colored(Vec3::ZERO, 1.0, 1, |_| {
        if rng.next() > 0.7 { BURLAP_DARK } else { BURLAP }
    });
    mb.add_cylinder(Vec3::new(0.0, 0.8, 0.0), 0.5, 0.26, 0.42, 6, BURLAP_DARK);
    mb.add_cylinder(Vec3::new(0.0, 1.16, 0.0), 0.3, 0.42, 0.22, 6, BURLAP);
    mb.add_box(Vec3::new(0.2, -0.1, 0.9), Vec3::new(0.5, 0.5, 0.12), [0.80, 0.24, 0.22]);
    mb.build()
}

/// Unit rope segment along +X from the origin.
pub fn build_rope() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.0, 0.07, 0.07), [1.0, 1.0, 1.0]);
    mb.build()
}

/// Candy-striped lamp post whose arm tip (the hook point) is the origin.
pub fn build_lamp() -> MeshData {
    let mut mb = MeshBuilder::new();
    let post_top = 0.7;
    let segs = 15;
    let seg_h = 1.3;
    for i in 0..segs {
        let col = if i % 2 == 0 { [0.94, 0.94, 0.96] } else { RED };
        mb.add_cylinder(
            Vec3::new(0.0, post_top - seg_h * (i as f32 + 1.0), LAMP_Z),
            0.13,
            0.13,
            seg_h,
            6,
            col,
        );
    }
    mb.add_box(
        Vec3::new(0.0, post_top - 0.06, LAMP_Z * 0.5),
        Vec3::new(0.12, 0.12, -LAMP_Z + 0.12),
        WOOD_DARK,
    );
    mb.add_icosphere(Vec3::new(0.0, post_top + 0.1, LAMP_Z), 0.2, 0, SNOW_WHITE);
    mb.add_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.04, 0.4, 0.04), WOOD_DARK);
    mb.build()
}

/// Five-pointed star lantern centred on the origin.
pub fn build_star() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.24, 0, [1.0, 0.95, 0.7]);
    for i in 0..5 {
        let m = Mat4::from_rotation_z(i as f32 / 5.0 * TAU) * Mat4::from_translation(Vec3::Y * 0.12);
        mb.add_cylinder_transformed(m, 0.17, 0.0, 0.42, 4, GOLD);
    }
    mb.build()
}

/// Segmented ring that marks the lantern a tap would hook.
pub fn build_reticle() -> MeshData {
    let mut mb = MeshBuilder::new();
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let m = Mat4::from_rotation_z(a) * Mat4::from_translation(Vec3::X * 0.78);
        mb.add_box_transformed(m, Vec3::new(0.09, 0.34, 0.05), [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// Wrapped present sized for a radius of 1 (scale by the present's radius).
pub fn build_gift(style: usize) -> MeshData {
    let (paper, ribbon) = GIFT_PALETTE[style % GIFT_PALETTE.len()];
    let s = 1.62;
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, Vec3::splat(s), paper);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 0.22, s * 1.04, s * 1.04), ribbon);
    mb.add_box(Vec3::ZERO, Vec3::new(s * 1.04, s * 1.04, s * 0.22), ribbon);
    for dx in [-0.3_f32, 0.3] {
        mb.add_icosphere(Vec3::new(dx, s * 0.5 + 0.16, 0.0), 0.28, 0, ribbon);
    }
    mb.build()
}

/// Balloon + string; the present hangs at the origin.
pub fn build_balloon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.03, 1.0, 0.03), [0.9, 0.9, 0.95]);
    mb.add_icosphere(Vec3::new(0.0, 1.7, 0.0), 0.48, 1, RED);
    mb.add_cylinder(Vec3::new(0.0, 1.16, 0.0), 0.0, 0.1, 0.1, 5, RED);
    mb.build()
}

/// The getaway sled with an open loot crate; origin on the roof surface.
pub fn build_sled() -> MeshData {
    let mut mb = MeshBuilder::new();
    for z in [-0.55_f32, 0.55] {
        mb.add_box(Vec3::new(0.0, 0.08, z), Vec3::new(3.0, 0.1, 0.1), [0.75, 0.78, 0.84]);
        let curl = Mat4::from_translation(Vec3::new(1.6, 0.26, z)) * Mat4::from_rotation_z(0.9);
        mb.add_box_transformed(curl, Vec3::new(0.5, 0.1, 0.1), [0.75, 0.78, 0.84]);
        for x in [-0.9_f32, 0.8] {
            mb.add_box(Vec3::new(x, 0.24, z), Vec3::new(0.1, 0.3, 0.1), WOOD_DARK);
        }
    }
    mb.add_box(Vec3::new(0.0, 0.44, 0.0), Vec3::new(2.7, 0.12, 1.3), WOOD_MID);
    // Open crate
    for (c, s) in [
        (Vec3::new(-0.2, 0.9, 0.6), Vec3::new(1.7, 0.8, 0.1)),
        (Vec3::new(-0.2, 0.9, -0.6), Vec3::new(1.7, 0.8, 0.1)),
        (Vec3::new(-1.05, 0.9, 0.0), Vec3::new(0.1, 0.8, 1.2)),
        (Vec3::new(0.65, 0.9, 0.0), Vec3::new(0.1, 0.8, 1.2)),
    ] {
        mb.add_box(c, s, WOOD_DARK);
    }
    mb.add_box(Vec3::new(-0.2, 0.92, 0.66), Vec3::new(0.9, 0.3, 0.04), [0.30, 0.95, 0.55]);
    // A few presents already stashed
    mb.add_box(Vec3::new(-0.6, 1.2, 0.1), Vec3::splat(0.5), RED);
    mb.add_box(Vec3::new(0.1, 1.15, -0.1), Vec3::splat(0.42), [0.2, 0.46, 0.9]);
    // Signal lantern on a pole
    mb.add_box(Vec3::new(1.15, 1.3, 0.0), Vec3::new(0.08, 1.7, 0.08), WOOD_DARK);
    mb.build()
}

/// Glowing parts of the sled: the green signal lantern.
pub fn build_sled_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(1.15, 2.3, 0.0), 0.26, 1, [0.35, 1.0, 0.6]);
    mb.build()
}

/// Soft beacon column above the sled (drawn translucent).
pub fn build_beam() -> MeshData {
    let mut mb = MeshBuilder::new();
    // Matches the sim's homecoming zone (`SLED_HALF_W` x `SLED_BEAM_H`).
    mb.add_cylinder(Vec3::new(0.0, 0.1, 0.0), 2.6, 2.2, 4.6, 12, [0.35, 1.0, 0.6]);
    mb.build()
}

/// Curtain of lamplight marking the edge of the waking town (drawn translucent).
pub fn build_wake_curtain() -> MeshData {
    let mut mb = MeshBuilder::new();
    for (i, w) in [0.5_f32, 1.6, 3.4].into_iter().enumerate() {
        mb.add_box(
            Vec3::new(-w * 0.5, 14.0, 0.0),
            Vec3::new(w, 32.0, 7.0 + i as f32),
            [1.0, 0.82, 0.45],
        );
    }
    mb.build()
}

/// Moon and stars; drawn glued to the camera so they sit at infinity.
pub fn build_sky() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(16.0, 27.0, -58.0), 3.4, 1, [1.0, 0.97, 0.84]);
    let mut rng = Lcg(0x51AB);
    for _ in 0..150 {
        let x = -85.0 + rng.next() * 170.0;
        let y = 8.0 + rng.next() * 36.0;
        let s = 0.10 + rng.next() * 0.17;
        let col = if rng.next() > 0.8 { [1.0, 0.9, 0.7] } else { [0.85, 0.92, 1.0] };
        mb.add_box(Vec3::new(x, y, -60.0), Vec3::new(s, s, 0.02), col);
    }
    mb.build()
}

/// One period of distant snowy peaks.
pub fn build_mountains() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0xA1B2_C3D4);
    let n = 9;
    for i in 0..n {
        let x = (i as f32 + 0.5) / n as f32 * MOUNTAIN_PERIOD + (rng.next() - 0.5) * 4.0;
        let h = 10.0 + rng.next() * 9.0;
        let r = 8.0 + rng.next() * 5.0;
        let z = -40.0 - rng.next() * 8.0;
        mb.add_cylinder(Vec3::new(x, -1.0, z), r, 0.0, h, 5, [0.16, 0.22, 0.40]);
        mb.add_cylinder(
            Vec3::new(x, -1.0 + h * 0.66, z),
            r * 0.36,
            0.0,
            h * 0.36,
            5,
            [0.62, 0.72, 0.92],
        );
    }
    mb.build()
}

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

/// One period of the pine belt and far-off dark houses behind the street.
pub fn build_backdrop() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Lcg(0x7EE5_0001);
    let n = 12;
    for i in 0..n {
        let x = (i as f32 + rng.next() * 0.7) / n as f32 * TREE_PERIOD;
        let z = -9.0 - rng.next() * 9.0;
        add_pine_tree(&mut mb, Vec3::new(x, 0.0, z), 2.2 + rng.next() * 2.4);
    }
    for i in 0..4 {
        let x = (i as f32 + 0.3 + rng.next() * 0.4) / 4.0 * TREE_PERIOD;
        let h = 3.0 + rng.next() * 4.0;
        let w = 4.0 + rng.next() * 3.0;
        mb.add_box(Vec3::new(x, h * 0.5, -22.0), Vec3::new(w, h, 4.0), [0.14, 0.17, 0.30]);
        mb.add_box(Vec3::new(x, h + 0.1, -22.0), Vec3::new(w + 0.3, 0.3, 4.3), SNOW_BLUE);
    }
    mb.build()
}

/// Snowy street slab that slides along under the camera.
pub fn build_ground() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, -0.5, 10.0), Vec3::new(300.0, 1.0, 140.0), [0.66, 0.76, 0.94]);
    mb.add_box(Vec3::new(0.0, 0.01, 0.0), Vec3::new(260.0, 0.02, 4.2), [0.50, 0.60, 0.82]);
    mb.build()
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
