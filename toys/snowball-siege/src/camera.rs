//! Pure camera framing for Snowball Siege.
//!
//! Everything here is plain maths with no browser types so it can be tested natively:
//!
//! * [`fit_points`] solves, exactly, for the closest camera of a given orientation that keeps a
//!   set of world points inside the viewport minus HUD margins, on any aspect ratio.
//! * [`director_pose`] decides which points matter in each phase (aiming: catapult + whole fort +
//!   the preview arc; flight: the projectiles + the fort; impact: the close-up around the action).
//!
//! The gameplay plane is `z = 0`, x to the right, y up; the camera sits on the `+z` side.

use glam::{Vec2, Vec3};

/// Fractions of the viewport (0..0.45) that must stay clear on each side (HUD, ground strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewMargins {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl ViewMargins {
    pub const fn uniform(m: f32) -> Self {
        Self {
            left: m,
            right: m,
            top: m,
            bottom: m,
        }
    }

    fn sanitized(self) -> Self {
        let c = |v: f32| if v.is_finite() { v.clamp(0.0, 0.45) } else { 0.0 };
        Self {
            left: c(self.left),
            right: c(self.right),
            top: c(self.top),
            bottom: c(self.bottom),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub pos: Vec3,
    pub target: Vec3,
    pub fov_y_deg: f32,
}

impl CameraPose {
    pub fn distance(&self) -> f32 {
        self.pos.distance(self.target)
    }

    pub fn lerp(&self, other: &CameraPose, t: f32) -> CameraPose {
        CameraPose {
            pos: self.pos.lerp(other.pos, t),
            target: self.target.lerp(other.target, t),
            fov_y_deg: self.fov_y_deg + (other.fov_y_deg - self.fov_y_deg) * t,
        }
    }

    /// Camera basis `(right, up, forward)` for a y-up look-at.
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let f = (self.target - self.pos).normalize_or(Vec3::NEG_Z);
        let r = f.cross(Vec3::Y).normalize_or(Vec3::X);
        let u = r.cross(f);
        (r, u, f)
    }

    /// Project a world point to normalised device coordinates (x right, y up, both in -1..1 when
    /// on screen). `None` if the point is behind the camera.
    pub fn project(&self, aspect: f32, p: Vec3) -> Option<Vec2> {
        let (r, u, f) = self.basis();
        let d = p - self.pos;
        let z = d.dot(f);
        if z <= 1.0e-3 {
            return None;
        }
        let tv = (self.fov_y_deg.to_radians() * 0.5).tan();
        let th = tv * aspect.max(0.05);
        Some(Vec2::new(d.dot(r) / (z * th), d.dot(u) / (z * tv)))
    }
}

/// What [`fit_points`] should do.
#[derive(Clone, Copy, Debug)]
pub struct FitSpec {
    /// Rotation about the vertical axis; positive looks towards `+x` (camera shifts to `-x`).
    pub yaw: f32,
    /// Downward tilt (positive looks down).
    pub pitch: f32,
    pub fov_y_deg: f32,
    /// Viewport width / height.
    pub aspect: f32,
    pub margins: ViewMargins,
    /// Never get closer than this to the nearest point.
    pub min_distance: f32,
    /// 0 = lowest point sits on the bottom margin (ground anchored), 0.5 = vertically centred.
    pub vertical_anchor: f32,
}

impl FitSpec {
    pub fn side_on(aspect: f32, margins: ViewMargins) -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.07,
            fov_y_deg: 46.0,
            aspect,
            margins,
            min_distance: 9.0,
            vertical_anchor: 0.0,
        }
    }
}

fn basis_for(yaw: f32, pitch: f32) -> (Vec3, Vec3, Vec3) {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let f = Vec3::new(sy * cp, -sp, -cy * cp);
    let r = f.cross(Vec3::Y).normalize_or(Vec3::X);
    let u = r.cross(f);
    (r, u, f)
}

/// The closest camera with the requested orientation that keeps every point inside the viewport
/// minus `margins`. Horizontal and vertical constraints are linear in the camera position, so the
/// fit is exact: at least one pair of opposite margins is touched by a point.
pub fn fit_points(points: &[Vec3], spec: &FitSpec) -> CameraPose {
    let (r, u, f) = basis_for(spec.yaw, spec.pitch.clamp(-1.2, 1.2));
    let m = spec.margins.sanitized();
    let aspect = if spec.aspect.is_finite() {
        spec.aspect.clamp(0.2, 5.0)
    } else {
        1.0
    };
    let tv = (spec.fov_y_deg.clamp(10.0, 100.0).to_radians() * 0.5).tan();
    let th = tv * aspect;
    let (tl, tr) = (th * (1.0 - 2.0 * m.left), th * (1.0 - 2.0 * m.right));
    let (tb, tt) = (tv * (1.0 - 2.0 * m.bottom), tv * (1.0 - 2.0 * m.top));

    let mut any = false;
    let (mut ah, mut bh) = (f32::NEG_INFINITY, f32::INFINITY);
    let (mut av, mut bv) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut min_zf = f32::INFINITY;
    let mut sum_zf = 0.0;
    let mut n = 0.0;
    for p in points {
        if !p.is_finite() {
            continue;
        }
        any = true;
        let (x, y, z) = (p.dot(r), p.dot(u), p.dot(f));
        ah = ah.max(x - tr * z);
        bh = bh.min(x + tl * z);
        av = av.max(y - tt * z);
        bv = bv.min(y + tb * z);
        min_zf = min_zf.min(z);
        sum_zf += z;
        n += 1.0;
    }
    if !any {
        return CameraPose {
            pos: Vec3::new(0.0, 5.0, 24.0),
            target: Vec3::new(0.0, 3.0, 0.0),
            fov_y_deg: spec.fov_y_deg,
        };
    }
    let cf_h = (bh - ah) / (tl + tr).max(1.0e-4);
    let cf_v = (bv - av) / (tb + tt).max(1.0e-4);
    let cf = cf_h.min(cf_v).min(min_zf - spec.min_distance.max(0.5));
    // Slack on the non-binding axis: centre horizontally, anchor vertically.
    let cr = 0.5 * ((ah + tr * cf) + (bh - tl * cf));
    let cu_hi = bv - tb * cf; // lowest point exactly on the bottom margin
    let cu_lo = av + tt * cf; // highest point exactly on the top margin
    let anchor = spec.vertical_anchor.clamp(0.0, 1.0);
    let cu = cu_hi + (cu_lo - cu_hi) * anchor;
    let pos = r * cr + u * cu + f * cf;
    let depth = (sum_zf / n - cf).max(1.0);
    CameraPose {
        pos,
        target: pos + f * depth,
        fov_y_deg: spec.fov_y_deg,
    }
}

/// The four corners of an axis-aligned box in the gameplay plane (slightly thick in z).
pub fn box_points(min: Vec2, max: Vec2, out: &mut Vec<Vec3>) {
    for &z in &[-0.6_f32, 0.6] {
        out.push(Vec3::new(min.x, min.y, z));
        out.push(Vec3::new(max.x, min.y, z));
        out.push(Vec3::new(min.x, max.y, z));
        out.push(Vec3::new(max.x, max.y, z));
    }
}

/// Which beat the camera is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraBeat {
    /// Establishing close-up of the fort while the intro card is up.
    Intro,
    /// Catapult + whole fort (+ preview arc and the last landing marker).
    Aiming,
    /// A projectile is in the air and has not touched anything yet.
    Flight,
    /// Close-up around the action after first contact, and while the rubble settles.
    Impact,
    /// Slow orbit of the fort behind the results card.
    Result,
}

/// A projectile the flight camera must keep on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackedShot {
    pub pos: Vec2,
    pub vel: Vec2,
}

/// Everything [`director_pose`] needs. Plain data so it can be built in tests.
#[derive(Clone, Debug)]
pub struct DirectorInput<'a> {
    pub beat: CameraBeat,
    pub aspect: f32,
    pub margins: ViewMargins,
    /// Seconds, for the gentle idle sway / orbit.
    pub time: f32,
    pub catapult_min: Vec2,
    pub catapult_max: Vec2,
    /// Bounds of everything standing at the fort (blocks, terrain, elves).
    pub fort_min: Vec2,
    pub fort_max: Vec2,
    /// Extra gameplay-plane points to keep visible while aiming (preview arc, landing marker).
    pub extra: &'a [Vec2],
    pub shots: &'a [TrackedShot],
    /// Points that must stay visible during flight and impact whatever happens (a mid-air
    /// ability trigger, an explosion, where a miss came down).
    pub keep: &'a [Vec2],
    /// Weighted centre of the destruction, for the impact close-up.
    pub focus: Vec2,
}

/// Highest thing the camera will chase; steeper lobs leave the top of the frame briefly.
pub const MAX_TRACK_Y: f32 = 24.0;
/// Yaw of the three-quarter view used on fully portrait screens (radians).
pub const TALL_YAW: f32 = 0.74;
/// ...and the most it swings round for the longest ranges.
pub const TALL_YAW_MAX: f32 = 0.92;
/// Fraction of the viewport height reserved for the snow under the scene.
pub const GROUND_STRIP: f32 = 0.17;

fn clamp_track(p: Vec2, d: &DirectorInput) -> Vec2 {
    Vec2::new(
        p.x.clamp(d.catapult_min.x - 6.0, d.fort_max.x + 9.0),
        p.y.clamp(0.0, MAX_TRACK_Y),
    )
}

/// Square-on close-up of the fort for the "scout" inset shown on tall screens while aiming:
/// the whole fort (plus `extra` points such as the predicted landing spot, if they are near it)
/// filling a viewport of the given aspect.
pub fn scout_pose(aspect: f32, fort_min: Vec2, fort_max: Vec2, extra: &[Vec2]) -> CameraPose {
    let mut pts: Vec<Vec3> = Vec::with_capacity(12);
    box_points(
        Vec2::new(fort_min.x - 0.3, 0.0),
        Vec2::new(fort_max.x + 0.3, fort_max.y + 0.8),
        &mut pts,
    );
    for e in extra {
        if e.x > fort_min.x - 4.0 && e.x < fort_max.x + 4.0 {
            pts.push(Vec3::new(e.x, e.y.clamp(0.0, fort_max.y + 3.0) + 0.4, 0.0));
        }
    }
    let mut spec = FitSpec::side_on(
        aspect,
        ViewMargins {
            left: 0.012,
            right: 0.012,
            top: 0.04,
            bottom: 0.09,
        },
    );
    spec.yaw = 0.10;
    spec.pitch = 0.10;
    spec.fov_y_deg = 36.0;
    spec.min_distance = 6.0;
    fit_points(&pts, &spec)
}

/// Clip-space transform that squeezes a full-viewport image into the pixel rectangle
/// `(x, y, w, h)` (top-left origin) of a `vw` x `vh` viewport. Multiply it in front of a
/// view-projection matrix to render (or project overlays) into an inset.
pub fn ndc_subrect(vw: f32, vh: f32, x: f32, y: f32, w: f32, h: f32) -> glam::Mat4 {
    let (vw, vh) = (vw.max(1.0), vh.max(1.0));
    let (sx, sy) = (w / vw, h / vh);
    let tx = 2.0 * (x + 0.5 * w) / vw - 1.0;
    let ty = 1.0 - 2.0 * (y + 0.5 * h) / vh;
    glam::Mat4::from_translation(Vec3::new(tx, ty, 0.0)) * glam::Mat4::from_scale(Vec3::new(sx, sy, 1.0))
}

/// The desired camera for the current beat. The caller eases towards it.
pub fn director_pose(d: &DirectorInput) -> CameraPose {
    let aspect = if d.aspect.is_finite() && d.aspect > 0.0 {
        d.aspect
    } else {
        1.0
    };
    // Portrait screens look square-on (every pixel of width matters); wide screens can afford a
    // touch of 3/4 angle for depth.
    let wide = ((aspect - 0.8) / 0.8).clamp(0.0, 1.0);
    // Tall screens cannot fit the whole range side-on at a readable size, but they have height
    // to burn: swing round to a long-lens three-quarter view so the range runs diagonally and
    // every metre gets more pixels.
    let tall = ((0.86 - aspect) / 0.36).clamp(0.0, 1.0);
    // The longer the range, the further round it swings (a far fort needs the pixels most).
    let span = (d.fort_max.x - d.catapult_min.x).max(1.0);
    let tall_yaw = (TALL_YAW + (span - 26.0) * 0.016).clamp(TALL_YAW, TALL_YAW_MAX) * tall;
    let tall_pitch = 0.24 * tall;
    let tall_fov = 30.0 * tall;
    let mut margins = d.margins;
    margins.bottom = margins.bottom.max(GROUND_STRIP);
    let mut pts: Vec<Vec3> = Vec::with_capacity(48);
    let fort_lo = Vec2::new(d.fort_min.x - 0.8, 0.0);
    let fort_hi = Vec2::new(d.fort_max.x + 0.8, d.fort_max.y + 1.3);

    match d.beat {
        CameraBeat::Aiming => {
            box_points(d.catapult_min, d.catapult_max, &mut pts);
            box_points(fort_lo, fort_hi, &mut pts);
            for e in d.extra {
                let c = clamp_track(*e, d);
                pts.push(Vec3::new(c.x, c.y + 0.5, 0.0));
            }
            let mut spec = FitSpec::side_on(aspect, margins);
            spec.yaw = 0.035 * wide + tall_yaw;
            spec.pitch += tall_pitch;
            spec.fov_y_deg -= tall_fov;
            let mut pose = fit_points(&pts, &spec);
            // Subtle living sway, scaled so it never pushes anything off a phone screen.
            let sway = 0.006 * pose.distance() * wide;
            pose.pos += Vec3::new((d.time * 0.42).sin() * sway, (d.time * 0.65).cos() * sway * 0.6, 0.0);
            pose
        }
        CameraBeat::Intro => {
            box_points(fort_lo, fort_hi, &mut pts);
            let mut spec = FitSpec::side_on(aspect, margins);
            spec.yaw = 0.24 * wide + 0.06;
            spec.pitch = 0.10;
            spec.fov_y_deg = 44.0;
            // The caller's margins already leave room for the briefing card.
            fit_points(&pts, &spec)
        }
        CameraBeat::Flight => {
            box_points(fort_lo, fort_hi, &mut pts);
            for s in d.shots {
                let here = clamp_track(s.pos, d);
                let lead = clamp_track(s.pos + s.vel * 0.32, d);
                pts.push(Vec3::new(here.x - 1.2, (here.y - 1.0).max(0.0), 0.0));
                pts.push(Vec3::new(here.x + 1.2, here.y + 1.4, 0.0));
                pts.push(Vec3::new(lead.x, lead.y + 0.8, 0.0));
            }
            for k in d.keep {
                let c = clamp_track(*k, d);
                pts.push(Vec3::new(c.x, c.y + 0.9, 0.0));
                pts.push(Vec3::new(c.x, (c.y - 0.9).max(0.0), 0.0));
            }
            let mut spec = FitSpec::side_on(aspect, margins);
            spec.yaw = 0.16 * wide + tall_yaw;
            spec.pitch = 0.09 + tall_pitch;
            spec.fov_y_deg = 46.0 - tall_fov;
            fit_points(&pts, &spec)
        }
        CameraBeat::Impact => {
            // The 3/4 close-up of the whole fort: every block and elf stays inside the safe
            // rectangle (the caller's margins cover the HUD, a hint card and the dock), so the
            // player never loses a roof elf under the HUD or half a fort off the side.
            box_points(fort_lo, fort_hi, &mut pts);
            let (lo_x, hi_x) = (d.fort_min.x - 6.0, d.fort_max.x + 7.0);
            for s in d.shots {
                let c = clamp_track(s.pos, d);
                // Only chase debris-range projectiles; one rolling off into the distance is ignored.
                if c.x > lo_x && c.x < hi_x {
                    pts.push(Vec3::new(c.x, c.y + 0.6, 0.0));
                }
            }
            for k in d.keep {
                let c = clamp_track(*k, d);
                pts.push(Vec3::new(c.x, c.y + 0.9, 0.0));
            }
            let mut spec = FitSpec::side_on(aspect, margins);
            spec.yaw = 0.27 * wide + 0.05;
            spec.pitch = 0.13;
            spec.fov_y_deg = 43.0;
            spec.min_distance = 8.0;
            // Tall screens fit the fort by width and have height to spare: lift it towards the
            // middle of the safe area rather than leaving it sitting on the dock.
            spec.vertical_anchor = 0.35 * tall;
            let mut pose = fit_points(&pts, &spec);
            // A gentle drift, small enough that nothing leaves the safe rectangle.
            pose.pos.x += 0.004 * pose.distance() * (d.time * 0.55).sin() * wide;
            pose
        }
        CameraBeat::Result => {
            box_points(fort_lo, fort_hi, &mut pts);
            let mut spec = FitSpec::side_on(aspect, margins);
            spec.yaw = 0.10 + 0.16 * (d.time * 0.45).sin() * (0.4 + 0.6 * wide);
            spec.pitch = 0.14;
            spec.fov_y_deg = 44.0;
            fit_points(&pts, &spec)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECTS: [f32; 6] = [390.0 / 844.0, 820.0 / 1180.0, 1.0, 1280.0 / 720.0, 844.0 / 390.0, 3.2];

    fn margins() -> ViewMargins {
        ViewMargins {
            left: 0.04,
            right: 0.05,
            top: 0.16,
            bottom: 0.17,
        }
    }

    /// NDC rectangle left free by the margins.
    fn safe_rect(m: ViewMargins) -> (Vec2, Vec2) {
        (
            Vec2::new(-1.0 + 2.0 * m.left, -1.0 + 2.0 * m.bottom),
            Vec2::new(1.0 - 2.0 * m.right, 1.0 - 2.0 * m.top),
        )
    }

    fn assert_inside(pose: &CameraPose, aspect: f32, m: ViewMargins, p: Vec3, what: &str) {
        let (lo, hi) = safe_rect(m);
        let ndc = pose
            .project(aspect, p)
            .unwrap_or_else(|| panic!("{what}: {p:?} is behind the camera"));
        let eps = 2.0e-3;
        assert!(
            ndc.x >= lo.x - eps && ndc.x <= hi.x + eps && ndc.y >= lo.y - eps && ndc.y <= hi.y + eps,
            "{what}: {p:?} projects to {ndc:?}, outside {lo:?}..{hi:?} at aspect {aspect}"
        );
    }

    fn sample_points() -> Vec<Vec3> {
        let mut pts = Vec::new();
        box_points(Vec2::new(-13.4, 0.0), Vec2::new(-8.6, 3.4), &mut pts);
        box_points(Vec2::new(6.0, 0.0), Vec2::new(19.0, 9.5), &mut pts);
        pts
    }

    #[test]
    fn fit_keeps_every_point_inside_the_margins_on_every_aspect() {
        let pts = sample_points();
        for &aspect in &ASPECTS {
            for &(yaw, pitch) in &[(0.0_f32, 0.07_f32), (0.3, 0.13), (-0.2, 0.0), (0.5, 0.3)] {
                let mut spec = FitSpec::side_on(aspect, margins());
                spec.yaw = yaw;
                spec.pitch = pitch;
                let pose = fit_points(&pts, &spec);
                for p in &pts {
                    assert_inside(&pose, aspect, margins(), *p, "fit");
                }
            }
        }
    }

    #[test]
    fn fit_is_tight_and_ground_anchored() {
        let pts = sample_points();
        for &aspect in &ASPECTS {
            let spec = FitSpec::side_on(aspect, margins());
            let pose = fit_points(&pts, &spec);
            let (lo, hi) = safe_rect(margins());
            let ndc: Vec<Vec2> = pts.iter().map(|p| pose.project(aspect, *p).unwrap()).collect();
            let min_x = ndc.iter().map(|n| n.x).fold(f32::INFINITY, f32::min);
            let max_x = ndc.iter().map(|n| n.x).fold(f32::NEG_INFINITY, f32::max);
            let min_y = ndc.iter().map(|n| n.y).fold(f32::INFINITY, f32::min);
            let max_y = ndc.iter().map(|n| n.y).fold(f32::NEG_INFINITY, f32::max);
            let h_tight = (min_x - lo.x).abs() < 0.01 && (max_x - hi.x).abs() < 0.01;
            let v_tight = (min_y - lo.y).abs() < 0.01 && (max_y - hi.y).abs() < 0.01;
            assert!(h_tight || v_tight, "aspect {aspect}: fit is loose on both axes");
            // The ground line sits on the bottom margin, not in the middle of the screen.
            assert!((min_y - lo.y).abs() < 0.01, "aspect {aspect}: ground at ndc {min_y}");
        }
    }

    #[test]
    fn fit_survives_degenerate_input() {
        let spec = FitSpec::side_on(f32::NAN, ViewMargins::uniform(0.9));
        let pose = fit_points(&[], &spec);
        assert!(pose.pos.is_finite() && pose.target.is_finite());
        let pose = fit_points(&[Vec3::new(1.0, 2.0, 0.0), Vec3::splat(f32::NAN)], &spec);
        assert!(pose.pos.is_finite() && pose.target.is_finite());
        assert!(pose.distance() >= 1.0);
    }

    fn director<'a>(beat: CameraBeat, aspect: f32, extra: &'a [Vec2], shots: &'a [TrackedShot]) -> DirectorInput<'a> {
        DirectorInput {
            beat,
            aspect,
            margins: margins(),
            time: 3.7,
            catapult_min: Vec2::new(-13.4, 0.0),
            catapult_max: Vec2::new(-8.8, 3.4),
            fort_min: Vec2::new(8.0, 0.0),
            fort_max: Vec2::new(21.0, 10.5),
            extra,
            shots,
            keep: &[],
            focus: Vec2::new(14.0, 4.0),
        }
    }

    #[test]
    fn aiming_frames_catapult_and_whole_fort_on_phones_tablets_and_desktops() {
        for &aspect in &ASPECTS {
            let extra = [Vec2::new(-2.0, 13.0), Vec2::new(26.0, 0.4)];
            let d = director(CameraBeat::Aiming, aspect, &extra, &[]);
            let pose = director_pose(&d);
            let m = ViewMargins {
                left: 0.02,
                right: 0.02,
                top: margins().top - 0.02,
                bottom: GROUND_STRIP - 0.02,
            };
            for p in [
                Vec3::new(-13.4, 0.0, 0.0),
                Vec3::new(-8.8, 3.4, 0.0),
                Vec3::new(8.0, 0.0, 0.0),
                Vec3::new(21.0, 10.5, 0.0),
                Vec3::new(-2.0, 13.0, 0.0),
                Vec3::new(26.0, 0.4, 0.0),
            ] {
                assert_inside(&pose, aspect, m, p, "aiming");
            }
            // The snow line is in the bottom fifth of the screen, not the middle.
            let ground = pose.project(aspect, Vec3::new(0.0, 0.0, 0.0)).unwrap();
            let from_bottom = (ground.y + 1.0) * 0.5;
            assert!(
                (0.12..=0.24).contains(&from_bottom),
                "aspect {aspect}: ground is {from_bottom} of the way up the screen"
            );
        }
    }

    #[test]
    fn flight_keeps_every_projectile_and_the_fort_in_frame() {
        for &aspect in &ASPECTS {
            // Along a lob, including a short miss, an overshoot and a three-way split.
            let cases: [&[TrackedShot]; 5] = [
                &[TrackedShot {
                    pos: Vec2::new(-9.0, 3.5),
                    vel: Vec2::new(14.0, 14.0),
                }],
                &[TrackedShot {
                    pos: Vec2::new(1.0, 12.5),
                    vel: Vec2::new(13.0, 0.5),
                }],
                &[TrackedShot {
                    pos: Vec2::new(2.0, 0.6),
                    vel: Vec2::new(4.0, -6.0),
                }],
                &[TrackedShot {
                    pos: Vec2::new(27.5, 2.0),
                    vel: Vec2::new(12.0, -9.0),
                }],
                &[
                    TrackedShot {
                        pos: Vec2::new(5.0, 9.0),
                        vel: Vec2::new(12.0, 3.0),
                    },
                    TrackedShot {
                        pos: Vec2::new(5.0, 8.6),
                        vel: Vec2::new(12.5, 0.4),
                    },
                    TrackedShot {
                        pos: Vec2::new(5.0, 8.2),
                        vel: Vec2::new(12.0, -2.2),
                    },
                ],
            ];
            for shots in cases {
                let d = director(CameraBeat::Flight, aspect, &[], shots);
                let pose = director_pose(&d);
                let m = ViewMargins {
                    left: 0.0,
                    right: 0.0,
                    top: margins().top - 0.02,
                    bottom: 0.1,
                };
                for s in shots {
                    assert_inside(&pose, aspect, m, Vec3::new(s.pos.x, s.pos.y, 0.0), "flight ball");
                }
                assert_inside(&pose, aspect, m, Vec3::new(8.0, 0.2, 0.0), "flight fort base");
                assert_inside(&pose, aspect, m, Vec3::new(21.0, 10.5, 0.0), "flight fort crown");
            }
        }
    }

    #[test]
    fn flight_closes_in_on_the_fort_as_the_ball_arrives() {
        let aspect = 16.0 / 9.0;
        let far = [TrackedShot {
            pos: Vec2::new(-9.0, 3.5),
            vel: Vec2::new(14.0, 14.0),
        }];
        let near = [TrackedShot {
            pos: Vec2::new(10.0, 8.0),
            vel: Vec2::new(9.0, -8.0),
        }];
        let far_pose = director_pose(&director(CameraBeat::Flight, aspect, &[], &far));
        let near_pose = director_pose(&director(CameraBeat::Flight, aspect, &[], &near));
        assert!(
            near_pose.pos.z < far_pose.pos.z - 0.5,
            "{} vs {}",
            near_pose.pos.z,
            far_pose.pos.z
        );
        let impact = director_pose(&director(CameraBeat::Impact, aspect, &[], &near));
        assert!(
            impact.distance() <= near_pose.distance() * 1.15,
            "the impact close-up is no wider than the arriving flight shot"
        );
    }

    #[test]
    fn impact_keeps_the_whole_fort_inside_the_safe_rect_on_every_screen() {
        // Margins as the app builds them: HUD + a hint card on top, the dock underneath.
        for &aspect in &ASPECTS {
            for top in [0.12_f32, 0.22, 0.30] {
                for focus_x in [6.0_f32, 14.0, 23.0] {
                    let m = ViewMargins {
                        left: 0.035,
                        right: 0.045,
                        top,
                        bottom: 0.2,
                    };
                    let mut d = director(CameraBeat::Impact, aspect, &[], &[]);
                    d.margins = m;
                    d.focus = Vec2::new(focus_x, 1.0);
                    let pose = director_pose(&d);
                    // The drift is tiny: allow it a hair of slack.
                    let slack = ViewMargins {
                        left: m.left - 0.012,
                        right: m.right - 0.012,
                        top: m.top,
                        bottom: m.bottom,
                    };
                    for p in [
                        Vec3::new(8.0, 0.0, 0.0),
                        Vec3::new(21.0, 0.0, 0.0),
                        Vec3::new(8.0, 10.5, 0.0),
                        Vec3::new(21.0, 10.5, 0.0),
                    ] {
                        assert_inside(&pose, aspect, slack, p, "impact fort corner");
                    }
                    // ...and it is a close-up: the fort fills most of one axis of the safe rect.
                    let a = pose.project(aspect, Vec3::new(8.0, 0.0, 0.0)).unwrap();
                    let b = pose.project(aspect, Vec3::new(21.0, 10.5, 0.0)).unwrap();
                    let (lo, hi) = safe_rect(m);
                    let fill_x = (b.x - a.x) / (hi.x - lo.x);
                    let fill_y = (b.y - a.y) / (hi.y - lo.y);
                    assert!(fill_x.max(fill_y) > 0.7, "aspect {aspect}: fills {fill_x} x {fill_y}");
                }
            }
        }
    }

    #[test]
    fn scout_inset_fills_its_box_with_the_fort_and_maps_to_its_rectangle() {
        let (vw, vh) = (390.0, 844.0);
        let (x, y, w, h) = (8.0, 132.0, 374.0, 210.0);
        let pose = scout_pose(
            w / h,
            Vec2::new(24.0, 0.0),
            Vec2::new(38.0, 8.0),
            &[Vec2::new(30.0, 5.0), Vec2::new(-5.0, 0.0)],
        );
        let sub = ndc_subrect(vw, vh, x, y, w, h);
        let mut width_px = 0.0;
        for (i, p) in [Vec3::new(24.0, 0.0, 0.0), Vec3::new(38.0, 8.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            let ndc = pose.project(w / h, p).unwrap();
            assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0, "{p:?} -> {ndc:?}");
            let q = sub.transform_point3(Vec3::new(ndc.x, ndc.y, 0.0));
            let (px, py) = ((q.x * 0.5 + 0.5) * vw, (1.0 - (q.y * 0.5 + 0.5)) * vh);
            assert!(px >= x && px <= x + w && py >= y && py <= y + h, "({px}, {py})");
            width_px = if i == 0 { -px } else { width_px + px };
        }
        // 14 m of fort across most of the inset: a 0.9 m elf is comfortably over 14 px.
        assert!(width_px / 14.0 * 0.9 > 14.0, "{width_px}");
        // Corners of clip space land on the rectangle's corners.
        let tl = sub.transform_point3(Vec3::new(-1.0, 1.0, 0.0));
        assert!(((tl.x * 0.5 + 0.5) * vw - x).abs() < 0.01 && ((1.0 - (tl.y * 0.5 + 0.5)) * vh - y).abs() < 0.01);
    }

    #[test]
    fn mid_air_triggers_and_miss_landings_stay_on_screen() {
        for &aspect in &ASPECTS {
            for beat in [CameraBeat::Flight, CameraBeat::Impact] {
                // A bomb detonated half way there, and a snowball that fell well short.
                let keep = [Vec2::new(-1.0, 9.0), Vec2::new(-3.5, 0.4)];
                let mut d = director(beat, aspect, &[], &[]);
                d.keep = &keep;
                let pose = director_pose(&d);
                let m = ViewMargins::uniform(0.0);
                for k in keep {
                    assert_inside(&pose, aspect, m, Vec3::new(k.x, k.y, 0.0), "kept point");
                }
            }
        }
    }

    #[test]
    fn intro_and_result_frame_the_fort() {
        for &aspect in &ASPECTS {
            for beat in [CameraBeat::Intro, CameraBeat::Result] {
                let pose = director_pose(&director(beat, aspect, &[], &[]));
                let m = ViewMargins::uniform(0.0);
                assert_inside(&pose, aspect, m, Vec3::new(8.0, 0.0, 0.0), "fort base");
                assert_inside(&pose, aspect, m, Vec3::new(21.0, 10.5, 0.0), "fort crown");
            }
        }
    }

    #[test]
    fn portrait_three_quarter_view_beats_side_on_for_scale() {
        // On a phone held upright the diagonal view must show the fort larger than a side-on fit
        // of the same points would, and still keep catapult and fort on screen.
        let margins = ViewMargins {
            left: 0.04,
            right: 0.05,
            top: 0.15,
            bottom: 0.27,
        };
        let aspect = 390.0 / 844.0;
        let input = DirectorInput {
            beat: CameraBeat::Aiming,
            aspect,
            margins,
            time: 0.0,
            catapult_min: Vec2::new(-13.4, 0.0),
            catapult_max: Vec2::new(-9.1, 3.6),
            fort_min: Vec2::new(24.0, 0.0),
            fort_max: Vec2::new(34.0, 9.0),
            extra: &[],
            shots: &[],
            keep: &[],
            focus: Vec2::new(29.0, 3.0),
        };
        let pose = director_pose(&input);
        let px_per_m = |pose: &CameraPose| {
            let a = pose.project(aspect, Vec3::new(29.0, 0.0, 0.0)).unwrap();
            let b = pose.project(aspect, Vec3::new(29.0, 1.0, 0.0)).unwrap();
            (a.y - b.y).abs()
        };
        let mut pts = Vec::new();
        box_points(input.catapult_min, input.catapult_max, &mut pts);
        box_points(Vec2::new(23.2, 0.0), Vec2::new(34.8, 10.3), &mut pts);
        let side = fit_points(&pts, &FitSpec::side_on(aspect, margins));
        assert!(
            px_per_m(&pose) > px_per_m(&side) * 1.4,
            "diagonal {} vs side-on {}",
            px_per_m(&pose),
            px_per_m(&side)
        );
        for p in [
            Vec3::new(-13.4, 0.0, 0.0),
            Vec3::new(34.0, 9.0, 0.0),
            Vec3::new(-9.1, 3.6, 0.0),
        ] {
            let ndc = pose.project(aspect, p).expect("in front of the camera");
            assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0, "{p:?} -> {ndc:?}");
        }
    }
}
