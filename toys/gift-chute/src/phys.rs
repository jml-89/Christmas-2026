//! A small 2D rigid-body engine: circles and convex polygons, sequential impulses with warm
//! starting, Coulomb friction, restitution, conveyor surfaces and hinge joints.
//!
//! Everything is built from `+ - * /` and `sqrt` only (no libm trig in the step), so a run is
//! bit-for-bit repeatable and the native tests see exactly what the browser will play.

use glam::Vec2;

pub const GRAVITY: f32 = -10.0;
/// Contacts are created this far before two shapes actually touch.
const MARGIN: f32 = 0.02;
/// Penetration that is left uncorrected, so resting contacts stay alive from step to step.
const SLOP: f32 = 0.005;
const BAUMGARTE: f32 = 0.2;
const MAX_PUSH: f32 = 1.2;
const RESTITUTION_THRESHOLD: f32 = 1.0;
const ITERATIONS: usize = 10;
const MAX_SPEED: f32 = 30.0;
const MAX_SPIN: f32 = 40.0;

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

/// `w x r` for a scalar angular velocity.
fn cross_sv(w: f32, r: Vec2) -> Vec2 {
    Vec2::new(-w * r.y, w * r.x)
}

/// Sine and cosine from polynomials, identical on every platform.
pub fn sin_cos(angle: f32) -> (f32, f32) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let mut x = angle - (angle / TAU).round() * TAU;
    let mut flip = 1.0;
    if x > FRAC_PI_2 {
        x = PI - x;
        flip = -1.0;
    } else if x < -FRAC_PI_2 {
        x = -PI - x;
        flip = -1.0;
    }
    let x2 = x * x;
    let s = x
        * (1.0
            + x2 * (-1.0 / 6.0
                + x2 * (1.0 / 120.0
                    + x2 * (-1.0 / 5040.0
                        + x2 * (1.0 / 362_880.0 + x2 * (-1.0 / 39_916_800.0 + x2 * (1.0 / 6_227_020_800.0)))))));
    let c = 1.0
        + x2 * (-0.5
            + x2 * (1.0 / 24.0
                + x2 * (-1.0 / 720.0
                    + x2 * (1.0 / 40_320.0 + x2 * (-1.0 / 3_628_800.0 + x2 * (1.0 / 479_001_600.0))))));
    (s, c * flip)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rot {
    pub c: f32,
    pub s: f32,
}

impl Rot {
    pub const IDENTITY: Rot = Rot { c: 1.0, s: 0.0 };

    pub fn from_angle(angle: f32) -> Rot {
        let (s, c) = sin_cos(angle);
        Rot { c, s }.normalized()
    }

    fn normalized(self) -> Rot {
        let inv = 1.0 / (self.c * self.c + self.s * self.s).sqrt();
        Rot {
            c: self.c * inv,
            s: self.s * inv,
        }
    }

    pub fn apply(self, v: Vec2) -> Vec2 {
        Vec2::new(self.c * v.x - self.s * v.y, self.s * v.x + self.c * v.y)
    }

    pub fn apply_inv(self, v: Vec2) -> Vec2 {
        Vec2::new(self.c * v.x + self.s * v.y, -self.s * v.x + self.c * v.y)
    }

    /// Rotate by a small angle without trig (exact rotation by `2 atan(d / 2)`).
    fn advanced(self, d: f32) -> Rot {
        let h = d * 0.5;
        let k = 1.0 / (1.0 + h * h);
        let (dc, ds) = ((1.0 - h * h) * k, 2.0 * h * k);
        Rot {
            c: self.c * dc - self.s * ds,
            s: self.s * dc + self.c * ds,
        }
        .normalized()
    }

    /// For drawing only; uses libm.
    pub fn angle(self) -> f32 {
        self.s.atan2(self.c)
    }
}

#[derive(Clone, Debug)]
pub enum Geom {
    Circle {
        center: Vec2,
        radius: f32,
    },
    /// Convex, counter-clockwise.
    Poly {
        verts: Vec<Vec2>,
        normals: Vec<Vec2>,
    },
}

impl Geom {
    pub fn circle(center: Vec2, radius: f32) -> Geom {
        Geom::Circle { center, radius }
    }

    pub fn poly(verts: Vec<Vec2>) -> Geom {
        let n = verts.len();
        assert!(n >= 3, "polygon needs three corners");
        let normals = (0..n)
            .map(|i| {
                let e = verts[(i + 1) % n] - verts[i];
                assert!(e.length_squared() > 1e-10, "polygon has a zero-length edge");
                Vec2::new(e.y, -e.x).normalize()
            })
            .collect();
        Geom::Poly { verts, normals }
    }

    /// A box with half-extents `half`, centred on `center` and turned by `rot`.
    pub fn rect(center: Vec2, half: Vec2, rot: Rot) -> Geom {
        let corners = [
            Vec2::new(-half.x, -half.y),
            Vec2::new(half.x, -half.y),
            Vec2::new(half.x, half.y),
            Vec2::new(-half.x, half.y),
        ];
        Geom::poly(corners.iter().map(|c| center + rot.apply(*c)).collect())
    }

    /// (area, centroid, second moment about the body origin per unit density)
    fn mass_props(&self) -> (f32, Vec2, f32) {
        match self {
            Geom::Circle { center, radius } => {
                let area = std::f32::consts::PI * radius * radius;
                (area, *center, area * (0.5 * radius * radius + center.length_squared()))
            }
            Geom::Poly { verts, .. } => {
                let mut area = 0.0;
                let mut centroid = Vec2::ZERO;
                let mut inertia = 0.0;
                for i in 0..verts.len() {
                    let (a, b) = (verts[i], verts[(i + 1) % verts.len()]);
                    let d = cross(a, b);
                    area += 0.5 * d;
                    centroid += (a + b) * (d / 6.0);
                    inertia += d * (a.dot(a) + a.dot(b) + b.dot(b)) / 12.0;
                }
                (area, centroid / area, inertia)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub geom: Geom,
    pub friction: f32,
    pub restitution: f32,
    /// Surface speed, clockwise around the shape (so the top face moves towards +x).
    pub belt: f32,
    /// Free for the game to use.
    pub tag: u32,
}

impl Shape {
    pub fn new(geom: Geom) -> Shape {
        Shape {
            geom,
            friction: 0.5,
            restitution: 0.1,
            belt: 0.0,
            tag: 0,
        }
    }

    pub fn friction(mut self, f: f32) -> Shape {
        self.friction = f;
        self
    }

    pub fn restitution(mut self, r: f32) -> Shape {
        self.restitution = r;
        self
    }

    pub fn belt(mut self, b: f32) -> Shape {
        self.belt = b;
        self
    }

    pub fn tag(mut self, t: u32) -> Shape {
        self.tag = t;
        self
    }
}

#[derive(Clone, Debug)]
pub struct Body {
    pub pos: Vec2,
    pub rot: Rot,
    /// Running total of rotation, for joint limits.
    pub angle: f32,
    pub vel: Vec2,
    pub omega: f32,
    pub mass: f32,
    pub inv_mass: f32,
    pub inv_inertia: f32,
    pub shapes: Vec<Shape>,
    pub gravity_scale: f32,
    pub lin_damp: f32,
    pub ang_damp: f32,
    /// Bodies sharing a non-zero group never collide with each other.
    pub group: u32,
    /// Free for the game to use.
    pub tag: u32,
    pub alive: bool,
}

impl Body {
    pub fn fixed(pos: Vec2, angle: f32, shapes: Vec<Shape>) -> Body {
        Body {
            pos,
            rot: Rot::from_angle(angle),
            angle,
            vel: Vec2::ZERO,
            omega: 0.0,
            mass: 0.0,
            inv_mass: 0.0,
            inv_inertia: 0.0,
            shapes,
            gravity_scale: 1.0,
            lin_damp: 0.0,
            ang_damp: 0.0,
            group: 0,
            tag: 0,
            alive: true,
        }
    }

    /// A moving body. Shapes should be arranged around the origin, which is taken as the
    /// centre of mass.
    pub fn dynamic(pos: Vec2, angle: f32, shapes: Vec<Shape>, density: f32) -> Body {
        let mut mass = 0.0;
        let mut inertia = 0.0;
        for s in &shapes {
            let (area, _, i) = s.geom.mass_props();
            mass += area * density;
            inertia += i * density;
        }
        assert!(
            mass > 0.0 && inertia > 0.0,
            "dynamic body needs counter-clockwise shapes and a density"
        );
        let mut b = Body::fixed(pos, angle, shapes);
        b.mass = mass;
        b.inv_mass = 1.0 / mass;
        b.inv_inertia = 1.0 / inertia;
        b.lin_damp = 0.02;
        b.ang_damp = 0.25;
        b
    }

    pub fn is_dynamic(&self) -> bool {
        self.inv_mass > 0.0
    }

    pub fn world_point(&self, local: Vec2) -> Vec2 {
        self.pos + self.rot.apply(local)
    }

    pub fn local_dir(&self, world: Vec2) -> Vec2 {
        self.rot.apply_inv(world)
    }

    pub fn velocity_at(&self, world: Vec2) -> Vec2 {
        self.vel + cross_sv(self.omega, world - self.pos)
    }
}

/// A hinge pinning a point of body `b` to a point of body `a`, with optional angle limits.
#[derive(Clone, Debug)]
pub struct Hinge {
    pub a: usize,
    pub b: usize,
    pub local_a: Vec2,
    pub local_b: Vec2,
    /// Allowed range of `b.angle - a.angle`.
    pub limits: Option<(f32, f32)>,
    impulse: Vec2,
    limit_impulse: f32,
}

impl Hinge {
    pub fn new(a: usize, b: usize, local_a: Vec2, local_b: Vec2, limits: Option<(f32, f32)>) -> Hinge {
        Hinge {
            a,
            b,
            local_a,
            local_b,
            limits,
            impulse: Vec2::ZERO,
            limit_impulse: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct ContactPoint {
    /// World-space contact position.
    p: Vec2,
    sep: f32,
    id: u32,
    pn: f32,
    pt: f32,
    mass_n: f32,
    mass_t: f32,
    target: f32,
    ra: Vec2,
    rb: Vec2,
}

#[derive(Clone, Debug)]
struct Manifold {
    a: usize,
    b: usize,
    sa: usize,
    sb: usize,
    /// Points from `a` towards `b`.
    normal: Vec2,
    points: [ContactPoint; 2],
    count: usize,
    friction: f32,
    restitution: f32,
    belt: f32,
}

/// What the game gets to know about a touching pair after a step.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub a: usize,
    pub b: usize,
    pub tag_a: u32,
    pub tag_b: u32,
    pub point: Vec2,
    /// From `a` towards `b`.
    pub normal: Vec2,
    /// How fast the two were closing before the solver stepped in (positive = closing).
    pub approach: f32,
    pub impulse: f32,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub bodies: Vec<Body>,
    pub hinges: Vec<Hinge>,
    manifolds: Vec<Manifold>,
    pub touches: Vec<Touch>,
}

struct WorldShape {
    aabb_min: Vec2,
    aabb_max: Vec2,
    geom: Geom,
}

fn to_world(body: &Body, geom: &Geom) -> WorldShape {
    match geom {
        Geom::Circle { center, radius } => {
            let c = body.world_point(*center);
            WorldShape {
                aabb_min: c - Vec2::splat(*radius),
                aabb_max: c + Vec2::splat(*radius),
                geom: Geom::Circle {
                    center: c,
                    radius: *radius,
                },
            }
        }
        Geom::Poly { verts, normals } => {
            let v: Vec<Vec2> = verts.iter().map(|p| body.world_point(*p)).collect();
            let n: Vec<Vec2> = normals.iter().map(|p| body.rot.apply(*p)).collect();
            let mut lo = v[0];
            let mut hi = v[0];
            for p in &v[1..] {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
            WorldShape {
                aabb_min: lo,
                aabb_max: hi,
                geom: Geom::Poly { verts: v, normals: n },
            }
        }
    }
}

struct RawManifold {
    normal: Vec2,
    points: [(Vec2, f32, u32); 2],
    count: usize,
}

fn collide(a: &Geom, b: &Geom) -> Option<RawManifold> {
    match (a, b) {
        (Geom::Circle { center: ca, radius: ra }, Geom::Circle { center: cb, radius: rb }) => {
            let d = *cb - *ca;
            let dist = d.length();
            let sep = dist - ra - rb;
            if sep > MARGIN {
                return None;
            }
            let normal = if dist > 1e-6 { d / dist } else { Vec2::Y };
            let p = *ca + normal * (*ra + sep * 0.5);
            Some(RawManifold {
                normal,
                points: [(p, sep, 0), (p, sep, 0)],
                count: 1,
            })
        }
        (Geom::Poly { verts, normals }, Geom::Circle { center, radius }) => {
            poly_circle(verts, normals, *center, *radius)
        }
        (Geom::Circle { center, radius }, Geom::Poly { verts, normals }) => {
            poly_circle(verts, normals, *center, *radius).map(|mut m| {
                m.normal = -m.normal;
                m
            })
        }
        (Geom::Poly { verts: va, normals: na }, Geom::Poly { verts: vb, normals: nb }) => poly_poly(va, na, vb, nb),
    }
}

fn poly_circle(verts: &[Vec2], normals: &[Vec2], center: Vec2, radius: f32) -> Option<RawManifold> {
    let n = verts.len();
    let mut best = 0;
    let mut best_sep = f32::MIN;
    for i in 0..n {
        let s = normals[i].dot(center - verts[i]);
        if s > best_sep {
            best_sep = s;
            best = i;
        }
    }
    if best_sep > radius + MARGIN {
        return None;
    }
    let (v1, v2) = (verts[best], verts[(best + 1) % n]);
    let edge = v2 - v1;
    let t = (center - v1).dot(edge) / edge.length_squared();
    let (normal, dist) = if best_sep < 1e-5 {
        // Centre is inside the polygon: push out through the nearest face.
        (normals[best], best_sep)
    } else {
        let closest = v1 + edge * t.clamp(0.0, 1.0);
        let d = center - closest;
        let len = d.length();
        if len > radius + MARGIN || (len > radius && !(0.0..=1.0).contains(&t)) {
            return None;
        }
        (if len > 1e-6 { d / len } else { normals[best] }, len)
    };
    let sep = dist - radius;
    let p = center - normal * (radius + sep * 0.5);
    Some(RawManifold {
        normal,
        points: [(p, sep, 0), (p, sep, 0)],
        count: 1,
    })
}

fn max_separation(va: &[Vec2], na: &[Vec2], vb: &[Vec2]) -> (usize, f32) {
    let mut best = 0;
    let mut best_sep = f32::MIN;
    for i in 0..va.len() {
        let mut min = f32::MAX;
        for p in vb {
            min = min.min(na[i].dot(*p - va[i]));
        }
        if min > best_sep {
            best_sep = min;
            best = i;
        }
    }
    (best, best_sep)
}

fn poly_poly(va: &[Vec2], na: &[Vec2], vb: &[Vec2], nb: &[Vec2]) -> Option<RawManifold> {
    let (ea, sa) = max_separation(va, na, vb);
    if sa > MARGIN {
        return None;
    }
    let (eb, sb) = max_separation(vb, nb, va);
    if sb > MARGIN {
        return None;
    }
    // Prefer A's face unless B's is clearly the shallower one, to keep the choice stable.
    let flip = sb > sa + 0.002;
    match poly_poly_ref(va, na, vb, nb, ea, eb, flip) {
        Ok(m) => m,
        Err(()) => poly_poly_ref(va, na, vb, nb, ea, eb, !flip).unwrap_or(None),
    }
}

fn poly_poly_ref(
    va: &[Vec2],
    na: &[Vec2],
    vb: &[Vec2],
    nb: &[Vec2],
    ea: usize,
    eb: usize,
    flip: bool,
) -> Result<Option<RawManifold>, ()> {
    let (rv, rn, iv, inorm, re) = if flip {
        (vb, nb, va, na, eb)
    } else {
        (va, na, vb, nb, ea)
    };
    let normal = rn[re];
    // Incident face: the one on the other polygon facing most against the reference normal.
    let mut ie = 0;
    let mut min_dot = f32::MAX;
    for (i, n) in inorm.iter().enumerate() {
        let d = n.dot(normal);
        if d < min_dot {
            min_dot = d;
            ie = i;
        }
    }
    let ie2 = (ie + 1) % iv.len();
    let mut seg = [(iv[ie], ie as u32), (iv[ie2], ie2 as u32)];
    let (r1, r2) = (rv[re], rv[(re + 1) % rv.len()]);
    let tangent = (r2 - r1).normalize();
    // Clip the incident face to the sides of the reference face.
    for (plane_n, plane_o) in [(-tangent, r1), (tangent, r2)] {
        let d0 = plane_n.dot(seg[0].0 - plane_o);
        let d1 = plane_n.dot(seg[1].0 - plane_o);
        if d0 > 0.0 && d1 > 0.0 {
            return Ok(None);
        }
        if d0 > 0.0 {
            seg[0] = (seg[0].0 + (seg[1].0 - seg[0].0) * (d0 / (d0 - d1)), seg[0].1 + 16);
        } else if d1 > 0.0 {
            seg[1] = (seg[1].0 + (seg[0].0 - seg[1].0) * (d1 / (d1 - d0)), seg[1].1 + 16);
        }
    }
    if (seg[0].0 - seg[1].0).length_squared() < 0.01 * 0.01 {
        return Err(());
    }
    let mut out = RawManifold {
        normal: if flip { -normal } else { normal },
        points: [(Vec2::ZERO, 0.0, 0); 2],
        count: 0,
    };
    for (p, feature) in seg {
        let sep = normal.dot(p - r1);
        if sep <= MARGIN {
            let id = (re as u32) << 8 | feature | if flip { 1 << 16 } else { 0 };
            // Report the point midway between the two surfaces.
            out.points[out.count] = (p - normal * (sep * 0.5), sep, id);
            out.count += 1;
        }
    }
    Ok((out.count > 0).then_some(out))
}

impl World {
    pub fn new() -> World {
        World::default()
    }

    pub fn add(&mut self, body: Body) -> usize {
        self.bodies.push(body);
        self.bodies.len() - 1
    }

    /// Deepest overlap between two bodies' shapes right now (negative = overlapping), ignoring
    /// collision groups. `None` if they are not even close.
    pub fn penetration(&self, a: usize, b: usize) -> Option<f32> {
        let (ba, bb) = (&self.bodies[a], &self.bodies[b]);
        let mut deepest: Option<f32> = None;
        for sa in &ba.shapes {
            let wa = to_world(ba, &sa.geom);
            for sb in &bb.shapes {
                let wb = to_world(bb, &sb.geom);
                if let Some(m) = collide(&wa.geom, &wb.geom) {
                    for (_, sep, _) in &m.points[..m.count] {
                        deepest = Some(deepest.map_or(*sep, |d| d.min(*sep)));
                    }
                }
            }
        }
        deepest
    }

    /// Does anything fixed (other than body `skip`) lie across the straight line from `from`
    /// to `to`?
    pub fn fixed_between(&self, from: Vec2, to: Vec2, skip: usize) -> bool {
        let d = to - from;
        for (i, body) in self.bodies.iter().enumerate() {
            if i == skip || !body.alive || body.is_dynamic() {
                continue;
            }
            for shape in &body.shapes {
                match &shape.geom {
                    Geom::Circle { center, radius } => {
                        let c = body.world_point(*center);
                        let t = ((c - from).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                        if (from + d * t - c).length() < *radius {
                            return true;
                        }
                    }
                    Geom::Poly { verts, .. } => {
                        for k in 0..verts.len() {
                            let a = body.world_point(verts[k]);
                            let e = body.world_point(verts[(k + 1) % verts.len()]) - a;
                            let denom = cross(d, e);
                            if denom.abs() < 1e-9 {
                                continue;
                            }
                            let t = cross(a - from, e) / denom;
                            let u = cross(a - from, d) / denom;
                            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    }

    fn find_manifolds(&mut self) {
        let old = std::mem::take(&mut self.manifolds);
        let shapes: Vec<Vec<WorldShape>> = self
            .bodies
            .iter()
            .map(|b| {
                if b.alive {
                    b.shapes.iter().map(|s| to_world(b, &s.geom)).collect()
                } else {
                    Vec::new()
                }
            })
            .collect();
        let bounds: Vec<(Vec2, Vec2)> = shapes
            .iter()
            .map(|ws| {
                let mut lo = Vec2::splat(f32::MAX);
                let mut hi = Vec2::splat(f32::MIN);
                for s in ws {
                    lo = lo.min(s.aabb_min);
                    hi = hi.max(s.aabb_max);
                }
                (lo - Vec2::splat(MARGIN), hi + Vec2::splat(MARGIN))
            })
            .collect();
        let n = self.bodies.len();
        for a in 0..n {
            for b in a + 1..n {
                let (ba, bb) = (&self.bodies[a], &self.bodies[b]);
                if !ba.alive || !bb.alive || (!ba.is_dynamic() && !bb.is_dynamic()) {
                    continue;
                }
                if ba.group != 0 && ba.group == bb.group {
                    continue;
                }
                let ((alo, ahi), (blo, bhi)) = (bounds[a], bounds[b]);
                if alo.x > bhi.x || blo.x > ahi.x || alo.y > bhi.y || blo.y > ahi.y {
                    continue;
                }
                for (sa, wa) in shapes[a].iter().enumerate() {
                    for (sb, wb) in shapes[b].iter().enumerate() {
                        if wa.aabb_min.x > wb.aabb_max.x + MARGIN
                            || wb.aabb_min.x > wa.aabb_max.x + MARGIN
                            || wa.aabb_min.y > wb.aabb_max.y + MARGIN
                            || wb.aabb_min.y > wa.aabb_max.y + MARGIN
                        {
                            continue;
                        }
                        let Some(raw) = collide(&wa.geom, &wb.geom) else {
                            continue;
                        };
                        let (ma, mb) = (&ba.shapes[sa], &bb.shapes[sb]);
                        let mut m = Manifold {
                            a,
                            b,
                            sa,
                            sb,
                            normal: raw.normal,
                            points: [ContactPoint::default(); 2],
                            count: raw.count,
                            friction: (ma.friction * mb.friction).sqrt(),
                            restitution: ma.restitution.max(mb.restitution),
                            belt: ma.belt + mb.belt,
                        };
                        for i in 0..raw.count {
                            let (p, sep, id) = raw.points[i];
                            m.points[i] = ContactPoint {
                                p,
                                sep,
                                id,
                                ..Default::default()
                            };
                        }
                        // Carry last step's impulses over for warm starting.
                        if let Some(prev) = old.iter().find(|o| o.a == a && o.b == b && o.sa == sa && o.sb == sb) {
                            for p in &mut m.points[..raw.count] {
                                if let Some(q) = prev.points[..prev.count].iter().find(|q| q.id == p.id) {
                                    p.pn = q.pn;
                                    p.pt = q.pt;
                                }
                            }
                        }
                        self.manifolds.push(m);
                    }
                }
            }
        }
    }

    pub fn step(&mut self, dt: f32) {
        for b in &mut self.bodies {
            if b.alive && b.is_dynamic() {
                b.vel.y += GRAVITY * b.gravity_scale * dt;
                b.vel *= 1.0 / (1.0 + dt * b.lin_damp);
                b.omega *= 1.0 / (1.0 + dt * b.ang_damp);
            }
        }

        self.find_manifolds();
        let inv_dt = 1.0 / dt;
        let bodies = &mut self.bodies;

        // Prepare contacts and replay last step's impulses.
        let mut approaches = Vec::with_capacity(self.manifolds.len());
        for m in &mut self.manifolds {
            let n = m.normal;
            let t = Vec2::new(n.y, -n.x);
            let mut approach: f32 = 0.0;
            for p in &mut m.points[..m.count] {
                let (a, b) = (&bodies[m.a], &bodies[m.b]);
                p.ra = p.p - a.pos;
                p.rb = p.p - b.pos;
                let (rna, rnb) = (cross(p.ra, n), cross(p.rb, n));
                let kn = a.inv_mass + b.inv_mass + a.inv_inertia * rna * rna + b.inv_inertia * rnb * rnb;
                p.mass_n = 1.0 / kn;
                let (rta, rtb) = (cross(p.ra, t), cross(p.rb, t));
                let kt = a.inv_mass + b.inv_mass + a.inv_inertia * rta * rta + b.inv_inertia * rtb * rtb;
                p.mass_t = 1.0 / kt;

                let vn = (b.velocity_at(p.p) - a.velocity_at(p.p)).dot(n);
                approach = approach.max(-vn);
                // The normal speed the solver aims for.
                p.target = if p.sep > 0.0 {
                    -p.sep * inv_dt
                } else {
                    (BAUMGARTE * inv_dt * (-p.sep - SLOP).max(0.0)).min(MAX_PUSH)
                };
                if vn < -RESTITUTION_THRESHOLD && p.sep + vn * dt < 0.0 {
                    // Bounce off the speed it arrived with, less the pull gravity added this step.
                    let arrive = (-vn + GRAVITY * dt).max(0.0);
                    p.target = p.target.max(m.restitution * arrive);
                }
            }
            approaches.push(approach);
        }
        for m in &mut self.manifolds {
            let n = m.normal;
            let t = Vec2::new(n.y, -n.x);
            for p in &mut m.points[..m.count] {
                let (a, b) = (&bodies[m.a], &bodies[m.b]);
                let impulse = n * p.pn + t * p.pt;
                let (ima, iia, imb, iib) = (a.inv_mass, a.inv_inertia, b.inv_mass, b.inv_inertia);
                let (ra, rb) = (p.ra, p.rb);
                bodies[m.a].vel -= impulse * ima;
                bodies[m.a].omega -= iia * cross(ra, impulse);
                bodies[m.b].vel += impulse * imb;
                bodies[m.b].omega += iib * cross(rb, impulse);
            }
        }

        for h in &mut self.hinges {
            if !bodies[h.a].alive || !bodies[h.b].alive {
                continue;
            }
            let (ra, rb) = (bodies[h.a].rot.apply(h.local_a), bodies[h.b].rot.apply(h.local_b));
            let (p, l) = (h.impulse, h.limit_impulse);
            let (ima, iia, imb, iib) = (
                bodies[h.a].inv_mass,
                bodies[h.a].inv_inertia,
                bodies[h.b].inv_mass,
                bodies[h.b].inv_inertia,
            );
            bodies[h.a].vel -= p * ima;
            bodies[h.a].omega -= iia * (cross(ra, p) + l);
            bodies[h.b].vel += p * imb;
            bodies[h.b].omega += iib * (cross(rb, p) + l);
        }

        for _ in 0..ITERATIONS {
            for h in &mut self.hinges {
                if !bodies[h.a].alive || !bodies[h.b].alive {
                    continue;
                }
                let (ima, iia, imb, iib) = (
                    bodies[h.a].inv_mass,
                    bodies[h.a].inv_inertia,
                    bodies[h.b].inv_mass,
                    bodies[h.b].inv_inertia,
                );
                // Angle limits, as one-sided angular constraints.
                if let Some((lo, hi)) = h.limits {
                    let k = iia + iib;
                    if k > 0.0 {
                        let rel = bodies[h.b].angle - bodies[h.a].angle;
                        let w = bodies[h.b].omega - bodies[h.a].omega;
                        let old = h.limit_impulse;
                        // Stop exactly at a limit rather than overshooting and being shoved back.
                        if rel + w * dt <= lo {
                            let want = ((lo - rel) * inv_dt).min(MAX_PUSH);
                            h.limit_impulse = (old - (w - want) / k).max(0.0);
                        } else if rel + w * dt >= hi {
                            let want = ((hi - rel) * inv_dt).max(-MAX_PUSH);
                            h.limit_impulse = (old - (w - want) / k).min(0.0);
                        } else {
                            h.limit_impulse = 0.0;
                        }
                        let d = h.limit_impulse - old;
                        bodies[h.a].omega -= iia * d;
                        bodies[h.b].omega += iib * d;
                    }
                }
                // The pin itself: a 2x2 solve.
                let (ra, rb) = (bodies[h.a].rot.apply(h.local_a), bodies[h.b].rot.apply(h.local_b));
                let err = bodies[h.b].pos + rb - bodies[h.a].pos - ra;
                let dv = bodies[h.b].vel + cross_sv(bodies[h.b].omega, rb)
                    - bodies[h.a].vel
                    - cross_sv(bodies[h.a].omega, ra);
                let rhs = -(dv + (err * (BAUMGARTE * inv_dt)).clamp_length_max(MAX_PUSH));
                let k11 = ima + imb + iia * ra.y * ra.y + iib * rb.y * rb.y;
                let k12 = -iia * ra.x * ra.y - iib * rb.x * rb.y;
                let k22 = ima + imb + iia * ra.x * ra.x + iib * rb.x * rb.x;
                let det = k11 * k22 - k12 * k12;
                if det.abs() < 1e-9 {
                    continue;
                }
                let p = Vec2::new(k22 * rhs.x - k12 * rhs.y, k11 * rhs.y - k12 * rhs.x) / det;
                h.impulse += p;
                bodies[h.a].vel -= p * ima;
                bodies[h.a].omega -= iia * cross(ra, p);
                bodies[h.b].vel += p * imb;
                bodies[h.b].omega += iib * cross(rb, p);
            }

            for m in &mut self.manifolds {
                let n = m.normal;
                let t = Vec2::new(n.y, -n.x);
                let (ima, iia, imb, iib) = (
                    bodies[m.a].inv_mass,
                    bodies[m.a].inv_inertia,
                    bodies[m.b].inv_mass,
                    bodies[m.b].inv_inertia,
                );
                for p in &mut m.points[..m.count] {
                    // Friction (and conveyor drive) first, clamped by the current normal load.
                    let dv = bodies[m.b].velocity_at(p.p) - bodies[m.a].velocity_at(p.p);
                    let vt = dv.dot(t) - m.belt;
                    let max_f = m.friction * p.pn;
                    let new_pt = (p.pt - p.mass_t * vt).clamp(-max_f, max_f);
                    let d = t * (new_pt - p.pt);
                    p.pt = new_pt;
                    bodies[m.a].vel -= d * ima;
                    bodies[m.a].omega -= iia * cross(p.ra, d);
                    bodies[m.b].vel += d * imb;
                    bodies[m.b].omega += iib * cross(p.rb, d);

                    let dv = bodies[m.b].velocity_at(p.p) - bodies[m.a].velocity_at(p.p);
                    let vn = dv.dot(n);
                    let new_pn = (p.pn - p.mass_n * (vn - p.target)).max(0.0);
                    let d = n * (new_pn - p.pn);
                    p.pn = new_pn;
                    bodies[m.a].vel -= d * ima;
                    bodies[m.a].omega -= iia * cross(p.ra, d);
                    bodies[m.b].vel += d * imb;
                    bodies[m.b].omega += iib * cross(p.rb, d);
                }
            }
        }

        for b in bodies.iter_mut() {
            if !b.alive || !b.is_dynamic() {
                continue;
            }
            let speed = b.vel.length();
            if speed > MAX_SPEED {
                b.vel *= MAX_SPEED / speed;
            }
            b.omega = b.omega.clamp(-MAX_SPIN, MAX_SPIN);
            b.pos += b.vel * dt;
            let d = b.omega * dt;
            // Matches the exact turn `advanced` makes, 2 atan(d / 2), to fifth order.
            b.angle += d - d * d * d / 12.0 + d * d * d * d * d / 80.0;
            b.rot = b.rot.advanced(d);
        }

        self.touches.clear();
        for (m, approach) in self.manifolds.iter().zip(approaches) {
            let pts = &m.points[..m.count];
            let impulse: f32 = pts.iter().map(|p| p.pn).sum();
            if impulse <= 0.0 && pts.iter().all(|p| p.sep > 0.0) {
                continue;
            }
            let point = pts.iter().map(|p| p.p).sum::<Vec2>() / m.count as f32;
            self.touches.push(Touch {
                a: m.a,
                b: m.b,
                tag_a: self.bodies[m.a].shapes[m.sa].tag,
                tag_b: self.bodies[m.b].shapes[m.sb].tag,
                point,
                normal: m.normal,
                approach,
                impulse,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 240.0;

    fn ground(world: &mut World) -> usize {
        world.add(Body::fixed(
            Vec2::new(0.0, -0.5),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(20.0, 0.5), Rot::IDENTITY))],
        ))
    }

    fn ball(pos: Vec2, r: f32) -> Body {
        Body::dynamic(pos, 0.0, vec![Shape::new(Geom::circle(Vec2::ZERO, r))], 1.0)
    }

    fn crate_box(pos: Vec2, half: Vec2) -> Body {
        Body::dynamic(
            pos,
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, half, Rot::IDENTITY))],
            1.0,
        )
    }

    fn run(world: &mut World, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            world.step(DT);
        }
    }

    #[test]
    fn trig_matches_libm() {
        for i in -720..=720 {
            let a = i as f32 * 0.0173;
            let (s, c) = sin_cos(a);
            assert!(
                (s - a.sin()).abs() < 2e-5 && (c - a.cos()).abs() < 2e-5,
                "angle {a}: {s} {c}"
            );
        }
    }

    #[test]
    fn a_ball_comes_to_rest_on_the_ground() {
        let mut w = World::new();
        ground(&mut w);
        let b = w.add(ball(Vec2::new(0.0, 2.0), 0.25));
        run(&mut w, 3.0);
        let body = &w.bodies[b];
        assert!((body.pos.y - 0.25).abs() < 0.02, "rests at {}", body.pos.y);
        assert!(body.vel.length() < 0.05);
    }

    #[test]
    fn a_stack_of_crates_stays_put() {
        let mut w = World::new();
        ground(&mut w);
        let ids: Vec<usize> = (0..5)
            .map(|i| w.add(crate_box(Vec2::new(0.0, 0.3 + 0.6 * i as f32), Vec2::splat(0.3))))
            .collect();
        run(&mut w, 5.0);
        for (i, id) in ids.iter().enumerate() {
            let b = &w.bodies[*id];
            assert!(b.pos.x.abs() < 0.02, "crate {i} slid to {}", b.pos.x);
            assert!(
                (b.pos.y - (0.3 + 0.6 * i as f32)).abs() < 0.03,
                "crate {i} at {}",
                b.pos.y
            );
            assert!(b.rot.s.abs() < 0.02);
        }
    }

    #[test]
    fn a_ball_rolls_down_a_slope_and_a_box_sticks() {
        let mut w = World::new();
        let (s, c) = sin_cos(-0.3);
        w.add(Body::fixed(
            Vec2::ZERO,
            -0.3,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(5.0, 0.1), Rot::IDENTITY)).friction(0.9)],
        ));
        let up = Vec2::new(-s, c);
        let b = w.add(ball(up * 0.35, 0.25));
        let bx = w.add(Body::dynamic(
            Vec2::new(c, s) * -2.0 + up * 0.3,
            -0.3,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::splat(0.2), Rot::IDENTITY)).friction(0.9)],
            1.0,
        ));
        let box_start = w.bodies[bx].pos;
        run(&mut w, 1.0);
        assert!(w.bodies[b].pos.x > 0.8, "ball only reached {}", w.bodies[b].pos.x);
        // Rolling without slipping: spin matches travel.
        let ball = &w.bodies[b];
        assert!((ball.omega * 0.25 + ball.vel.length()).abs() < 0.3 * ball.vel.length());
        assert!((w.bodies[bx].pos - box_start).length() < 0.05, "box slid");
    }

    #[test]
    fn bouncy_surfaces_return_most_of_the_height() {
        let mut w = World::new();
        w.add(Body::fixed(
            Vec2::new(0.0, -0.5),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(5.0, 0.5), Rot::IDENTITY)).restitution(0.8)],
        ));
        let b = w.add(ball(Vec2::new(0.0, 2.25), 0.25));
        let mut peak: f32 = 0.0;
        let mut bounced = false;
        for _ in 0..(2.0 / DT) as usize {
            w.step(DT);
            let body = &w.bodies[b];
            if body.vel.y > 0.0 {
                bounced = true;
            }
            if bounced {
                peak = peak.max(body.pos.y - 0.25);
            }
        }
        assert!(peak > 1.0 && peak < 1.5, "peak {peak}");
    }

    #[test]
    fn a_conveyor_carries_a_box_along() {
        let mut w = World::new();
        w.add(Body::fixed(
            Vec2::new(0.0, -0.15),
            0.0,
            vec![
                Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(6.0, 0.15), Rot::IDENTITY))
                    .belt(2.0)
                    .friction(0.9),
            ],
        ));
        let b = w.add(crate_box(Vec2::new(0.0, 0.3), Vec2::splat(0.3)));
        run(&mut w, 2.0);
        let body = &w.bodies[b];
        assert!((body.vel.x - 2.0).abs() < 0.1, "speed {}", body.vel.x);
        assert!(body.pos.x > 3.0);
    }

    #[test]
    fn a_hinged_plank_swings_and_respects_its_limits() {
        let mut w = World::new();
        let base = w.add(Body::fixed(Vec2::new(0.0, 1.0), 0.0, vec![]));
        let plank = w.add(crate_box(Vec2::new(0.0, 1.0), Vec2::new(1.2, 0.06)));
        w.hinges
            .push(Hinge::new(base, plank, Vec2::ZERO, Vec2::ZERO, Some((-0.4, 0.4))));
        // A weight dropped on the right end tips it clockwise.
        w.add(ball(Vec2::new(1.0, 1.6), 0.2));
        run(&mut w, 2.0);
        let p = &w.bodies[plank];
        assert!(
            (p.pos - Vec2::new(0.0, 1.0)).length() < 0.02,
            "pin drifted to {:?}",
            p.pos
        );
        assert!((p.angle + 0.4).abs() < 0.05, "angle {}", p.angle);
    }

    #[test]
    fn fast_balls_do_not_tunnel_through_planks() {
        for speed in [10.0, 20.0, 29.0] {
            let mut w = World::new();
            w.add(Body::fixed(
                Vec2::ZERO,
                0.0,
                vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(2.0, 0.08), Rot::IDENTITY))],
            ));
            let b = w.add(ball(Vec2::new(0.0, 3.0), 0.25));
            w.bodies[b].vel.y = -speed;
            run(&mut w, 1.0);
            assert!(w.bodies[b].pos.y > 0.0, "tunnelled at {speed}");
        }
    }

    #[test]
    fn a_tall_stack_with_gaps_settles_instead_of_exploding() {
        let mut w = World::new();
        ground(&mut w);
        let ids: Vec<usize> = (0..10)
            .map(|i| w.add(crate_box(Vec2::new(0.0, 0.3 + 0.61 * i as f32), Vec2::splat(0.3))))
            .collect();
        run(&mut w, 6.0);
        for (i, id) in ids.iter().enumerate() {
            let b = &w.bodies[*id];
            assert!(
                b.pos.x.abs() < 0.05 && b.vel.length() < 0.2,
                "crate {i} at {:?} moving {:?}",
                b.pos,
                b.vel
            );
        }
    }

    #[test]
    fn seams_between_planks_do_not_trip_boxes_or_launch_balls() {
        let mut w = World::new();
        for i in 0..10 {
            w.add(Body::fixed(
                Vec2::new(i as f32, -0.08),
                0.0,
                vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(0.5, 0.08), Rot::IDENTITY)).friction(0.1)],
            ));
        }
        let bx = w.add(Body::dynamic(
            Vec2::new(0.0, 0.2),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(0.3, 0.2), Rot::IDENTITY)).friction(0.1)],
            1.0,
        ));
        w.bodies[bx].vel.x = 6.0;
        let b = w.add(ball(Vec2::new(2.0, 0.25), 0.25));
        w.bodies[b].vel.x = 6.0;
        w.bodies[b].omega = -24.0;
        let mut ball_top: f32 = 0.0;
        for _ in 0..240 {
            w.step(DT);
            ball_top = ball_top.max(w.bodies[b].pos.y);
        }
        assert!(w.bodies[bx].pos.x > 4.5, "box tripped at {}", w.bodies[bx].pos.x);
        assert!(w.bodies[bx].rot.s.abs() < 0.05, "box tumbled");
        assert!(ball_top < 0.3, "ball hopped to {ball_top}");
    }

    #[test]
    fn a_heavy_crate_comes_to_rest_on_a_light_ball() {
        let mut w = World::new();
        ground(&mut w);
        w.add(Body::fixed(
            Vec2::new(-0.3, 0.5),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(0.05, 0.5), Rot::IDENTITY))],
        ));
        w.add(Body::fixed(
            Vec2::new(0.3, 0.5),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(0.05, 0.5), Rot::IDENTITY))],
        ));
        let b = w.add(ball(Vec2::new(0.0, 0.25), 0.25));
        let c = w.add(Body::dynamic(
            Vec2::new(0.0, 2.5),
            0.0,
            vec![Shape::new(Geom::rect(Vec2::ZERO, Vec2::new(0.6, 0.4), Rot::IDENTITY))],
            4.0,
        ));
        run(&mut w, 8.0);
        assert!(
            w.bodies[c].vel.length() < 0.1 && w.bodies[b].vel.length() < 0.1,
            "still bouncing: {:?}",
            w.bodies[c].vel
        );
    }

    #[test]
    fn runs_repeat_exactly() {
        let build = || {
            let mut w = World::new();
            ground(&mut w);
            for i in 0..6 {
                w.add(crate_box(
                    Vec2::new(i as f32 * 0.31 - 1.0, 0.5 + i as f32 * 0.7),
                    Vec2::new(0.3, 0.2),
                ));
                w.add(ball(Vec2::new(i as f32 * 0.2, 5.0 + i as f32 * 0.6), 0.2));
            }
            run(&mut w, 4.0);
            w.bodies
                .iter()
                .map(|b| (b.pos.x.to_bits(), b.pos.y.to_bits(), b.rot.s.to_bits()))
                .collect::<Vec<_>>()
        };
        assert_eq!(build(), build());
    }
}
