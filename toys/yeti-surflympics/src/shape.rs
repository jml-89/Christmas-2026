//! The wave's shape in space: where a point on the face is, which way the face leans there, and
//! the cross-sections the renderer skins. Pure geometry, shared by the scene and its tests.
//!
//! Axes: `x` runs along the wave (the way the yeti travels), `y` is up, and `z` points at the
//! shore, so the face rises away from the viewer towards `-z` and the flat water lies at `+z`.

use glam::{Vec2, Vec3};

/// Angle (radians) the face turns through from the trough to the lip: flat at the bottom, a
/// little short of vertical at the top.
pub const FACE_ARC: f32 = 1.4;
/// Radius of the thrown lip as a share of the face's own radius.
pub const CURL_RADIUS: f32 = 0.52;
/// How far round (radians) a fully thrown lip curls past the top of the face.
pub const CURL_ARC: f32 = 2.9;

/// Radius of the arc a face of length `face` (trough to lip) is bent to.
pub fn radius(face: f32) -> f32 {
    face / FACE_ARC
}

/// Height of the lip above the trough for a face of length `face`.
pub fn lip_height(face: f32) -> f32 {
    radius(face) * (1.0 - FACE_ARC.cos())
}

/// The point `u` metres up a face of length `face`, as `(z, y)`. Below zero is the flat water
/// in front of the wave.
pub fn face_point(face: f32, u: f32) -> Vec2 {
    if u <= 0.0 {
        return Vec2::new(-u, 0.0);
    }
    let r = radius(face);
    let a = u.min(face) / r;
    Vec2::new(-r * a.sin(), r * (1.0 - a.cos()))
}

/// Unit vectors at the point `u` up the face: up the face, and out of it.
pub fn face_frame(face: f32, u: f32) -> (Vec3, Vec3) {
    if u <= 0.0 {
        return (Vec3::NEG_Z, Vec3::Y);
    }
    let a = u.min(face) / radius(face);
    (Vec3::new(0.0, a.sin(), -a.cos()), Vec3::new(0.0, a.cos(), a.sin()))
}

/// A point on the thrown lip: `w` in 0..=1 runs from the top of the face round to the lip's
/// falling edge, for a lip thrown `throw` (0..=1) of the way over. `(z, y)`.
pub fn curl_point(face: f32, throw: f32, w: f32) -> Vec2 {
    let r = radius(face);
    let rc = r * CURL_RADIUS;
    let lip = face_point(face, face);
    let centre = Vec2::new(lip.x + rc * FACE_ARC.sin(), lip.y + rc * FACE_ARC.cos());
    let b = FACE_ARC + w * throw * CURL_ARC;
    Vec2::new(centre.x - rc * b.sin(), centre.y - rc * b.cos())
}

/// The broken wave: a mound of foam `along` (0..=1) of the way from its shoreward toe to its
/// back, for a wave whose face was `face` long. `(z, y)`.
pub fn foam_point(face: f32, along: f32) -> Vec2 {
    let r = radius(face);
    let z = r * (0.75 - 1.75 * along);
    let y = 0.62 * lip_height(face) * (std::f32::consts::PI * (0.08 + 0.84 * along)).sin().powf(0.7);
    Vec2::new(z, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_runs_from_flat_water_up_to_a_steep_lip() {
        let face = 8.5;
        assert_eq!(face_point(face, 0.0), Vec2::ZERO);
        assert_eq!(face_point(face, -2.0), Vec2::new(2.0, 0.0));
        let lip = face_point(face, face);
        assert!((lip.y - lip_height(face)).abs() < 1e-4);
        assert!(lip.y > 4.5 && lip.y < 5.5, "lip at {lip}");
        assert!(lip.x < -5.0, "lip at {lip}");
        // Arc length is honest: a step up the face moves that far in space.
        let (a, b) = (face_point(face, 4.0), face_point(face, 4.1));
        assert!(((b - a).length() - 0.1).abs() < 1e-3);
        // The frame is orthonormal and the normal faces the shore and the sky.
        for u in [-1.0, 0.0, 3.0, 8.5] {
            let (up, out) = face_frame(face, u);
            assert!(up.dot(out).abs() < 1e-5 && (up.length() - 1.0).abs() < 1e-5);
            assert!(out.y >= 0.0 && out.z >= 0.0);
        }
    }

    #[test]
    fn a_thrown_lip_starts_at_the_top_of_the_face_and_hangs_over_it() {
        let face = 8.5;
        let lip = face_point(face, face);
        assert!((curl_point(face, 1.0, 0.0) - lip).length() < 1e-4);
        assert!((curl_point(face, 0.0, 1.0) - lip).length() < 1e-4);
        let tip = curl_point(face, 1.0, 1.0);
        // Out over the middle of the face, above head height, and coming back down.
        assert!(tip.x > face_point(face, face * 0.5).x, "tip {tip}");
        assert!(
            tip.y > 2.5 && tip.y < lip.y + radius(face) * CURL_RADIUS * 2.0,
            "tip {tip}"
        );
        let top = curl_point(face, 1.0, 0.5);
        assert!(top.y > lip.y && top.y > tip.y);
    }

    #[test]
    fn foam_is_a_low_mound_that_spills_on_to_the_flats() {
        let face = 8.5;
        assert!(foam_point(face, 0.0).x > 0.0);
        assert!(foam_point(face, 1.0).x < face_point(face, face).x);
        let peak = (0..=10)
            .map(|i| foam_point(face, i as f32 / 10.0).y)
            .fold(0.0, f32::max);
        assert!(peak > 0.4 * lip_height(face) && peak < 0.7 * lip_height(face));
    }
}
