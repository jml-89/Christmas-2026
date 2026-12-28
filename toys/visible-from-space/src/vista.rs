//! Low-poly meshes for the views from further away: the suburb, the skyline, orbit, the solar
//! system and the galaxy.
//!
//! Each is a table-top model a couple of dozen units across, with the house (or what can be
//! seen of it) at `home`. Nothing here is to scale with anything else here.

use std::f32::consts::TAU;

use engine::mesh::{MeshBuilder, MeshData};
use engine::sim::Rng;
use glam::{Mat4, Vec3};

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A small eight-sided gem: a light seen from a long way off.
fn add_dot(mb: &mut MeshBuilder, p: Vec3, r: f32, color: [f32; 3]) {
    let (px, nx) = (p + Vec3::X * r, p - Vec3::X * r);
    let (py, ny) = (p + Vec3::Y * r, p - Vec3::Y * r);
    let (pz, nz) = (p + Vec3::Z * r, p - Vec3::Z * r);
    for (a, b, c) in [
        (py, pz, px),
        (py, px, nz),
        (py, nz, nx),
        (py, nx, pz),
        (ny, px, pz),
        (ny, nz, px),
        (ny, nx, nz),
        (ny, pz, nx),
    ] {
        mb.push_triangle(a, b, c, color);
    }
}

/// A unit ball, for planets, moons and every size of glow.
pub fn build_ball() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 1.0, 3, [1.0, 1.0, 1.0]);
    mb.build()
}

/// A thin hoop of unit radius lying flat: an orbit, or one rib of a bauble.
pub fn build_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 48;
    for i in 0..segs {
        let a = (i as f32 + 0.5) / segs as f32 * TAU;
        let m = Mat4::from_translation(at(a.cos(), 0.0, a.sin())) * Mat4::from_rotation_y(-a);
        mb.add_box_transformed(m, at(0.012, 0.012, TAU / segs as f32 * 1.05), [1.0, 1.0, 1.0]);
    }
    mb.build()
}

/// One suburban house about 1.6 wide, standing on the origin.
fn add_small_house(mb: &mut MeshBuilder, o: Vec3, yaw: f32, wall: [f32; 3], roof: [f32; 3]) {
    let m = Mat4::from_translation(o) * Mat4::from_rotation_y(yaw);
    mb.add_box_transformed(m * Mat4::from_translation(at(0.0, 0.4, 0.0)), at(1.6, 0.8, 1.1), wall);
    let p = |x: f32, y: f32, z: f32| m.transform_point3(at(x, y, z));
    mb.push_quad(
        p(-0.9, 0.75, 0.65),
        p(0.9, 0.75, 0.65),
        p(0.9, 1.3, 0.0),
        p(-0.9, 1.3, 0.0),
        roof,
    );
    mb.push_quad(
        p(0.9, 0.75, -0.65),
        p(-0.9, 0.75, -0.65),
        p(-0.9, 1.3, 0.0),
        p(0.9, 1.3, 0.0),
        roof,
    );
    mb.push_triangle(p(-0.8, 0.8, -0.55), p(-0.8, 0.8, 0.55), p(-0.8, 1.25, 0.0), wall);
    mb.push_triangle(p(0.8, 0.8, 0.55), p(0.8, 0.8, -0.55), p(0.8, 1.25, 0.0), wall);
}

/// Distance between streets in the suburb.
pub const BLOCK: f32 = 5.0;
/// Where the motorway runs past the suburb.
pub const MOTORWAY_Z: f32 = -19.0;

/// The suburb from above: every house but one, with its curtains shut. Returns the solid
/// model and the few lit windows there are.
pub fn build_suburb() -> (MeshData, MeshData) {
    let mut mb = MeshBuilder::new();
    let mut lit = MeshBuilder::new();
    let mut rng = Rng::new(2026_0301);
    let snow = [0.60, 0.67, 0.80];
    let road = [0.13, 0.14, 0.19];
    mb.add_box(at(0.0, -0.25, 0.0), at(90.0, 0.5, 90.0), snow);
    for i in -6..=6 {
        let c = (i as f32 + 0.5) * BLOCK;
        mb.add_box(at(c, 0.01, 0.0), at(0.9, 0.02, 90.0), road);
        mb.add_box(at(0.0, 0.012, c), at(90.0, 0.02, 0.9), road);
    }
    mb.add_box(at(0.0, 0.02, MOTORWAY_Z), at(90.0, 0.03, 2.6), [0.10, 0.11, 0.15]);
    mb.add_box(at(0.0, 0.035, MOTORWAY_Z), at(90.0, 0.02, 0.08), [0.5, 0.5, 0.45]);
    let walls = [
        [0.42, 0.38, 0.34],
        [0.30, 0.36, 0.44],
        [0.34, 0.40, 0.34],
        [0.42, 0.30, 0.28],
        [0.46, 0.46, 0.48],
    ];
    for gx in -6..=6 {
        for gz in -6..=6 {
            let centre = at(gx as f32 * BLOCK, 0.0, gz as f32 * BLOCK);
            if (centre.z - MOTORWAY_Z).abs() < 2.4 {
                continue;
            }
            for (k, off) in [at(-1.1, 0.0, 0.9), at(1.1, 0.0, -0.9)].into_iter().enumerate() {
                // The middle of the middle block is ours.
                if gx == 0 && gz == 0 && k == 0 {
                    continue;
                }
                let o = centre + off + at(rng.range_f32(-0.2, 0.2), 0.0, rng.range_f32(-0.2, 0.2));
                let yaw = if rng.next_f32() < 0.5 { 0.0 } else { TAU * 0.25 };
                let wall = walls[(rng.next_f32() * walls.len() as f32) as usize % walls.len()];
                add_small_house(&mut mb, o, yaw, wall, [0.74, 0.80, 0.90]);
                if rng.next_f32() < 0.3 {
                    add_dot(&mut lit, o + at(0.0, 0.45, 0.6), 0.1, [1.0, 0.8, 0.45]);
                }
            }
            if rng.next_f32() < 0.7 {
                let p = centre + at(rng.range_f32(-1.6, 1.6), 0.0, 0.2 - rng.range_f32(0.4, 1.6));
                if p.length() > 2.5 {
                    mb.add_cylinder(p, 0.35, 0.0, rng.range_f32(0.8, 1.5), 6, [0.10, 0.26, 0.20]);
                }
            }
        }
    }
    // A street lamp at every other corner.
    for i in -6..=6 {
        for j in -6..=6 {
            if (i + j) % 2 == 0 {
                let p = at((i as f32 + 0.5) * BLOCK + 0.5, 0.5, (j as f32 + 0.5) * BLOCK + 0.5);
                add_dot(&mut lit, p, 0.07, [1.0, 0.9, 0.7]);
            }
        }
    }
    (mb.build(), lit.build())
}

/// The house as the suburb sees it: one more roof, and every inch of it wired. Returns the
/// building and its lights.
pub fn build_home() -> (MeshData, MeshData) {
    let mut mb = MeshBuilder::new();
    let mut lights = MeshBuilder::new();
    add_small_house(&mut mb, Vec3::ZERO, 0.0, [0.78, 0.70, 0.56], [0.86, 0.90, 0.98]);
    let colors = [
        [1.0, 0.22, 0.2],
        [0.25, 1.0, 0.4],
        [1.0, 0.8, 0.22],
        [0.35, 0.6, 1.0],
        [1.0, 0.95, 0.85],
    ];
    let mut n = 0;
    let mut bulb = |p: Vec3| {
        add_dot(&mut lights, p, 0.07, colors[n % colors.len()]);
        n += 1;
    };
    for i in 0..13 {
        let x = -0.9 + 0.15 * i as f32;
        bulb(at(x, 0.76, 0.68));
        bulb(at(x, 0.76, -0.68));
        bulb(at(x, 1.33, 0.0));
    }
    for i in 0..5 {
        let t = i as f32 / 4.0;
        for sx in [-0.92, 0.92] {
            bulb(at(sx, 0.76 + 0.55 * t, 0.66 * (1.0 - t)));
            bulb(at(sx, 0.76 + 0.55 * t, -0.66 * (1.0 - t)));
        }
    }
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU;
        bulb(at(a.cos() * 1.5, 0.08, a.sin() * 1.25));
    }
    (mb.build(), lights.build())
}

/// The county at night from a flight path: fields, and the lights of every town that is not
/// the house. Returns the ground and the lights.
pub fn build_region() -> (MeshData, MeshData) {
    let mut mb = MeshBuilder::new();
    let mut lit = MeshBuilder::new();
    let mut rng = Rng::new(2026_0502);
    mb.add_box(at(0.0, -0.25, 0.0), at(110.0, 0.5, 110.0), [0.10, 0.13, 0.20]);
    for _ in 0..90 {
        let p = at(rng.range_f32(-36.0, 36.0), 0.01, rng.range_f32(-36.0, 36.0));
        let tone = rng.range_f32(0.8, 1.5);
        mb.add_box(
            p,
            at(rng.range_f32(3.0, 8.0), 0.02, rng.range_f32(3.0, 8.0)),
            [0.09 * tone, 0.13 * tone, 0.17 * tone],
        );
    }
    // A river, to give the county something else to talk about.
    for i in 0..40 {
        let x = -38.0 + i as f32 * 2.0;
        let z = 9.0 + (x * 0.17).sin() * 3.0 + (x * 0.05).cos() * 4.0;
        mb.add_box(at(x, 0.03, z), at(2.3, 0.02, 0.8), [0.05, 0.09, 0.2]);
    }
    // Towns: clumps of sodium yellow.
    for _ in 0..26 {
        let c = at(rng.range_f32(-34.0, 34.0), 0.0, rng.range_f32(-34.0, 34.0));
        if c.length() < 5.0 {
            continue;
        }
        let size = rng.range_f32(0.6, 2.4);
        for _ in 0..(size * 14.0) as usize {
            let a = rng.range_f32(0.0, TAU);
            let d = rng.range_f32(0.0, 1.0).powi(2) * size * 1.6;
            let warm = rng.range_f32(0.6, 1.0);
            add_dot(
                &mut lit,
                c + at(a.cos() * d, 0.06, a.sin() * d),
                rng.range_f32(0.04, 0.08),
                [1.0, 0.78 * warm + 0.1, 0.4 * warm],
            );
        }
    }
    // Roads into the middle, picked out in headlights.
    for k in 0..5 {
        let a = k as f32 / 5.0 * TAU + 0.4;
        for i in 0..44 {
            let d = 2.5 + i as f32 * 0.8;
            let bend = (d * 0.12 + k as f32).sin() * 1.2;
            let p = at(a.cos() * d - a.sin() * bend, 0.05, a.sin() * d + a.cos() * bend);
            add_dot(&mut lit, p, 0.035, [0.95, 0.95, 1.0]);
        }
    }
    (mb.build(), lit.build())
}

/// A lump of cloud about three across.
pub fn build_cloud() -> MeshData {
    let mut mb = MeshBuilder::new();
    for (x, z, r) in [(0.0, 0.0, 1.0), (1.1, 0.2, 0.75), (-1.0, -0.2, 0.8), (0.3, 0.6, 0.6)] {
        mb.add_icosphere(at(x, 0.0, z), r, 1, [0.82, 0.86, 0.95]);
    }
    mb.build()
}

/// An airliner about 2 long, nose towards -X.
pub fn build_plane() -> MeshData {
    let mut mb = MeshBuilder::new();
    let white = [0.90, 0.92, 0.96];
    let roll = Mat4::from_rotation_z(TAU * 0.25);
    mb.add_cylinder_transformed(
        Mat4::from_translation(at(1.0, 0.0, 0.0)) * roll,
        0.16,
        0.16,
        1.7,
        8,
        white,
    );
    mb.add_cylinder_transformed(
        Mat4::from_translation(at(-0.7, 0.0, 0.0)) * roll,
        0.16,
        0.02,
        0.35,
        8,
        white,
    );
    mb.add_box(at(0.1, -0.03, 0.0), at(0.45, 0.04, 2.2), white);
    mb.add_box(at(0.9, 0.02, 0.0), at(0.25, 0.04, 0.8), white);
    mb.add_box(at(0.92, 0.25, 0.0), at(0.3, 0.45, 0.04), [0.85, 0.2, 0.2]);
    mb.build()
}

/// The night side of the Earth, nine units in radius, and the lights of everywhere else.
pub const EARTH_R: f32 = 9.0;

fn is_land(d: Vec3) -> bool {
    let n = (d.x * 3.1 + 1.3).sin() * (d.y * 2.7 - 0.4).cos() + (d.z * 4.3 + d.x * 1.9).sin() * 0.6 + d.y * 0.3;
    n > 0.25
}

pub fn build_earth() -> (MeshData, MeshData) {
    let mut mb = MeshBuilder::new();
    let mut lit = MeshBuilder::new();
    mb.add_icosphere_colored(Vec3::ZERO, EARTH_R, 4, |d| {
        if d.y.abs() > 0.92 {
            [0.55, 0.62, 0.72]
        } else if is_land(d) {
            [0.12, 0.27, 0.17]
        } else {
            [0.05, 0.13, 0.36]
        }
    });
    let mut rng = Rng::new(2026_0603);
    let mut placed = 0;
    while placed < 420 {
        let d = at(
            rng.range_f32(-1.0, 1.0),
            rng.range_f32(-0.8, 0.8),
            rng.range_f32(-1.0, 1.0),
        );
        if d.length() > 1.0 || d.length() < 0.2 {
            continue;
        }
        let d = d.normalize();
        placed += 1;
        if is_land(d) {
            add_dot(
                &mut lit,
                d * (EARTH_R + 0.02),
                rng.range_f32(0.03, 0.07),
                [1.0, 0.8, 0.45],
            );
        }
    }
    (mb.build(), lit.build())
}

/// Stars on a shell all the way round, for anywhere there is no ground.
pub fn build_starfield() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(2026_0704);
    let mut placed = 0;
    while placed < 500 {
        let d = at(
            rng.range_f32(-1.0, 1.0),
            rng.range_f32(-1.0, 1.0),
            rng.range_f32(-1.0, 1.0),
        );
        if d.length() > 1.0 || d.length() < 0.2 {
            continue;
        }
        placed += 1;
        let b = rng.range_f32(0.45, 1.0);
        add_dot(
            &mut mb,
            d.normalize() * 70.0,
            rng.range_f32(0.1, 0.26),
            [b, b, b * 1.08],
        );
    }
    mb.build()
}

/// A satellite, or a probe, or a space station seen from far enough off.
pub fn build_sat() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::ZERO, at(0.5, 0.4, 0.4), [0.85, 0.80, 0.55]);
    for sx in [-1.0, 1.0] {
        mb.add_box(at(sx * 0.95, 0.0, 0.0), at(1.2, 0.04, 0.5), [0.20, 0.32, 0.70]);
    }
    mb.add_cylinder(at(0.0, 0.2, 0.0), 0.02, 0.02, 0.4, 4, [0.8, 0.8, 0.8]);
    mb.build()
}

/// A visitor from further away still.
pub fn build_saucer() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(at(0.0, -0.1, 0.0), 0.5, 1.0, 0.14, 12, [0.60, 0.66, 0.74]);
    mb.add_cylinder(at(0.0, 0.04, 0.0), 1.0, 0.45, 0.16, 12, [0.72, 0.78, 0.86]);
    mb.add_icosphere(at(0.0, 0.26, 0.0), 0.36, 1, [0.55, 1.0, 0.8]);
    mb.build()
}

/// Where the house is in the galaxy, before the galaxy turns.
pub const GALAXY_HOME: Vec3 = Vec3::new(5.2, 0.0, 1.6);

/// A spiral galaxy about 13 in radius, lying flat: every star in it but one.
pub fn build_galaxy() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(2026_0905);
    for i in 0..900 {
        let core = i % 5 == 0;
        let (p, color) = if core {
            let a = rng.range_f32(0.0, TAU);
            let d = rng.range_f32(0.0, 1.0).powi(2) * 2.6;
            (
                at(a.cos() * d, rng.range_f32(-0.5, 0.5) * (1.0 - d / 3.0), a.sin() * d),
                [1.0, 0.86, 0.62],
            )
        } else {
            let arm = (i % 2) as f32 * TAU * 0.5;
            let d = 1.5 + rng.range_f32(0.0, 1.0).powf(0.7) * 11.5;
            let a = arm + d * 0.42 + rng.range_f32(-0.34, 0.34);
            let blue = rng.range_f32(0.0, 1.0);
            (
                at(a.cos() * d, rng.range_f32(-0.18, 0.18), a.sin() * d),
                [0.72 + 0.28 * (1.0 - blue), 0.8, 0.78 + 0.22 * blue],
            )
        };
        if p.distance(GALAXY_HOME) < 0.7 {
            continue;
        }
        add_dot(&mut mb, p, rng.range_f32(0.045, 0.11), color);
    }
    mb.build()
}
