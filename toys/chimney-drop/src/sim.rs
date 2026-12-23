use glam::Vec2;

use crate::courses::{CHIMNEY_WALL, Course, CourseId, House, Snowman};

pub const GRAVITY: f32 = 15.0;
pub const GIFT_RADIUS: f32 = 0.36;
pub const SLEIGH_ALTITUDE: f32 = 14.2;
pub const DROP_COOLDOWN: f32 = 0.28;
pub const MAX_MULTIPLIER: u32 = 8;
const TURN_MARGIN: f32 = 7.0;
const MAX_LITTER: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Roof,
    Wall,
    Chimney,
    Awning,
    Snowman,
    Ground,
}

impl SurfaceKind {
    /// `(restitution, friction)`.
    fn material(self) -> (f32, f32) {
        match self {
            SurfaceKind::Roof => (0.38, 0.10),
            SurfaceKind::Wall => (0.30, 0.30),
            SurfaceKind::Chimney => (0.40, 0.30),
            SurfaceKind::Awning => (0.95, 0.20),
            SurfaceKind::Snowman => (0.92, 0.25),
            SurfaceKind::Ground => (0.22, 0.70),
        }
    }

    /// Springy surfaces always kick a gift back out with at least this speed.
    fn min_kick(self) -> f32 {
        match self {
            SurfaceKind::Awning => 8.5,
            SurfaceKind::Snowman => 7.5,
            _ => 0.0,
        }
    }

    pub fn is_springy(self) -> bool {
        matches!(self, SurfaceKind::Awning | SurfaceKind::Snowman)
    }
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    /// Capsule segment.
    Seg { a: Vec2, b: Vec2, radius: f32 },
    Ball { c: Vec2, radius: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Collider {
    shape: Shape,
    kind: SurfaceKind,
    /// House the collider belongs to (for chimney rim-in bookkeeping).
    house: Option<usize>,
}

impl Collider {
    /// Returns `(outward normal, penetration depth)` when a gift at `p` overlaps.
    fn contact(&self, p: Vec2) -> Option<(Vec2, f32)> {
        let (closest, radius) = match self.shape {
            Shape::Seg { a, b, radius } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                (a + ab * t, radius)
            }
            Shape::Ball { c, radius } => (c, radius),
        };
        let d = p - closest;
        let reach = GIFT_RADIUS + radius;
        let dist_sq = d.length_squared();
        if dist_sq >= reach * reach {
            return None;
        }
        let dist = dist_sq.sqrt();
        let n = if dist > 1e-5 { d / dist } else { Vec2::Y };
        Some((n, reach - dist))
    }
}

fn build_colliders(course: &Course) -> Vec<Collider> {
    let mut out = Vec::new();
    for (i, h) in course.houses.iter().enumerate() {
        let span = h.roof_half_span();
        let apex = h.apex();
        let eave_l = Vec2::new(h.x - span, h.wall_h);
        let eave_r = Vec2::new(h.x + span, h.wall_h);
        for (a, b) in [(eave_l, apex), (apex, eave_r)] {
            out.push(Collider {
                shape: Shape::Seg { a, b, radius: 0.06 },
                kind: SurfaceKind::Roof,
                house: Some(i),
            });
        }
        for sx in [-1.0_f32, 1.0] {
            let x = h.x + sx * h.half_w;
            out.push(Collider {
                shape: Shape::Seg {
                    a: Vec2::new(x, 0.0),
                    b: Vec2::new(x, h.wall_h),
                    radius: 0.05,
                },
                kind: SurfaceKind::Wall,
                house: Some(i),
            });
            let cx = h.chimney_x + sx * (h.chimney_w * 0.5 - CHIMNEY_WALL);
            out.push(Collider {
                shape: Shape::Seg {
                    a: Vec2::new(cx, h.roof_y_at(cx) - 0.3),
                    b: Vec2::new(cx, h.chimney_top - CHIMNEY_WALL),
                    radius: CHIMNEY_WALL,
                },
                kind: SurfaceKind::Chimney,
                house: Some(i),
            });
        }
    }
    for s in &course.snowmen {
        out.push(Collider {
            shape: Shape::Ball {
                c: s.body(),
                radius: Snowman::BODY_R,
            },
            kind: SurfaceKind::Snowman,
            house: None,
        });
        out.push(Collider {
            shape: Shape::Ball {
                c: s.head(),
                radius: Snowman::HEAD_R,
            },
            kind: SurfaceKind::Snowman,
            house: None,
        });
    }
    for a in &course.awnings {
        out.push(Collider {
            shape: Shape::Seg {
                a: a.a,
                b: a.b,
                radius: 0.07,
            },
            kind: SurfaceKind::Awning,
            house: None,
        });
    }
    out
}

/// Index of the house whose open flue contains point `p`, if any.
fn flue_at(houses: &[House], p: Vec2) -> Option<usize> {
    houses.iter().position(|h| {
        (p.x - h.chimney_x).abs() < h.flue_half()
            && p.y < h.chimney_top - 0.12
            && p.y > h.chimney_top - 1.3
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftState {
    /// Still in play: can score.
    Live,
    /// Missed; lies around as festive litter.
    Spent,
}

#[derive(Clone, Debug)]
pub struct Gift {
    pub id: u32,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub state: GiftState,
    pub age: f32,
    pub style: u8,
    pub asleep: bool,
    bounces: u32,
    /// Bounced off something other than the rim of the chimney it fell into.
    banked: bool,
    springy: bool,
    still_time: f32,
    last_bounce_age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotKind {
    /// Straight down the flue without touching anything.
    Swish,
    /// Rattled in off the chimney's own rim.
    RimIn,
    /// Bounced off a roof or wall first.
    BankShot,
    /// Bounced off a snowman or awning first.
    TrickShot,
}

impl ShotKind {
    pub fn bonus(self) -> u32 {
        match self {
            ShotKind::Swish => 50,
            ShotKind::RimIn => 0,
            ShotKind::BankShot => 100,
            ShotKind::TrickShot => 250,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ShotKind::Swish => "SWISH!",
            ShotKind::RimIn => "Rattled in!",
            ShotKind::BankShot => "BANK SHOT!",
            ShotKind::TrickShot => "TRICK SHOT!!",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropEvent {
    Dropped,
    Bounce {
        pos: Vec2,
        speed: f32,
        kind: SurfaceKind,
    },
    Delivered {
        house: usize,
        pos: Vec2,
        points: u32,
        multiplier: u32,
        shot: ShotKind,
        /// House already had its gift; a small bonus only.
        repeat: bool,
    },
    Missed {
        pos: Vec2,
        streak_lost: u32,
    },
    Finished {
        stars: u8,
        bonus: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPhase {
    Flying,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewOutcome {
    Chimney(usize),
    Surface,
    Ground,
}

#[derive(Clone, Debug)]
pub struct DropPreview {
    pub points: Vec<Vec2>,
    pub outcome: PreviewOutcome,
}

#[derive(Clone, Debug)]
pub struct DropSim {
    pub course: Course,
    pub lit: Vec<bool>,
    pub sleigh_x: f32,
    pub sleigh_vx: f32,
    pub sleigh_dir: f32,
    pub gifts: Vec<Gift>,
    pub gifts_left: u32,
    pub score: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub phase: DropPhase,
    pub stars: u8,
    pub elapsed: f32,
    drop_cooldown: f32,
    finish_timer: f32,
    next_gift_id: u32,
    colliders: Vec<Collider>,
    events: Vec<DropEvent>,
}

impl DropSim {
    pub fn new(id: CourseId) -> Self {
        let course = Course::generate(id);
        let colliders = build_colliders(&course);
        let speed = course.spec.sleigh_speed;
        Self {
            lit: vec![false; course.houses.len()],
            gifts_left: course.houses.len() as u32 + course.spec.spare_gifts,
            sleigh_x: -9.0,
            sleigh_vx: speed,
            sleigh_dir: 1.0,
            gifts: Vec::new(),
            score: 0,
            streak: 0,
            best_streak: 0,
            phase: DropPhase::Flying,
            stars: 0,
            elapsed: 0.0,
            drop_cooldown: 0.0,
            finish_timer: 0.0,
            next_gift_id: 0,
            colliders,
            events: Vec::new(),
            course,
        }
    }

    pub fn drain_events(&mut self) -> Vec<DropEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn lit_count(&self) -> usize {
        self.lit.iter().filter(|l| **l).count()
    }

    pub fn multiplier(&self) -> u32 {
        (self.streak + 1).min(MAX_MULTIPLIER)
    }

    pub fn live_gifts(&self) -> usize {
        self.gifts
            .iter()
            .filter(|g| g.state == GiftState::Live)
            .count()
    }

    /// Horizontal wind acceleration at time `t` (positive blows toward +X).
    pub fn wind_at(&self, t: f32) -> f32 {
        let s = &self.course.spec;
        s.wind_base + s.wind_gust * (0.62 * (0.55 * t + 0.4).sin() + 0.38 * (1.37 * t + 2.1).sin())
    }

    pub fn wind(&self) -> f32 {
        self.wind_at(self.elapsed)
    }

    pub fn sleigh_y(&self) -> f32 {
        SLEIGH_ALTITUDE + 0.3 * (self.elapsed * 1.4).sin()
    }

    fn drop_origin(&self) -> (Vec2, Vec2) {
        (
            Vec2::new(self.sleigh_x, self.sleigh_y() - 0.85),
            Vec2::new(self.sleigh_vx, -1.5),
        )
    }

    pub fn can_drop(&self) -> bool {
        self.phase == DropPhase::Flying && self.gifts_left > 0 && self.drop_cooldown <= 0.0
    }

    /// Release a gift from the sleigh. Returns whether one was actually dropped.
    pub fn drop_gift(&mut self) -> bool {
        if !self.can_drop() {
            return false;
        }
        let (pos, vel) = self.drop_origin();
        let id = self.next_gift_id;
        self.next_gift_id += 1;
        self.gifts_left -= 1;
        self.drop_cooldown = DROP_COOLDOWN;
        self.gifts.push(Gift {
            id,
            pos,
            vel,
            angle: 0.0,
            ang_vel: -vel.x * 0.55 + ((id % 5) as f32 - 2.0) * 0.9,
            state: GiftState::Live,
            age: 0.0,
            style: (id % 6) as u8,
            asleep: false,
            bounces: 0,
            banked: false,
            springy: false,
            still_time: 0.0,
            last_bounce_age: -1.0,
        });
        self.events.push(DropEvent::Dropped);
        true
    }

    /// Ballistic preview of a gift dropped right now, assuming the wind holds.
    pub fn predict_drop(&self) -> DropPreview {
        let (mut pos, mut vel) = self.drop_origin();
        let wind = self.wind();
        let dt = 1.0 / 120.0;
        let mut points = vec![pos];
        for step in 1..=600 {
            vel.y -= GRAVITY * dt;
            vel.x += wind * dt;
            pos += vel * dt;
            let outcome = if let Some(i) = flue_at(&self.course.houses, pos) {
                Some(PreviewOutcome::Chimney(i))
            } else if pos.y <= GIFT_RADIUS {
                Some(PreviewOutcome::Ground)
            } else if self.colliders.iter().any(|c| c.contact(pos).is_some()) {
                Some(PreviewOutcome::Surface)
            } else {
                None
            };
            if let Some(outcome) = outcome {
                points.push(pos);
                return DropPreview { points, outcome };
            }
            if step % 8 == 0 {
                points.push(pos);
            }
        }
        DropPreview {
            points,
            outcome: PreviewOutcome::Ground,
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        self.drop_cooldown = (self.drop_cooldown - dt).max(0.0);
        self.step_sleigh(dt);

        let wind = self.wind();
        let mut delivered: Vec<(usize, usize)> = Vec::new();
        for gi in 0..self.gifts.len() {
            if self.gifts[gi].asleep {
                continue;
            }
            if let Some(house) = self.step_gift(gi, dt, wind) {
                delivered.push((gi, house));
            }
        }
        for &(gi, house) in &delivered {
            self.score_delivery(gi, house);
        }
        if !delivered.is_empty() {
            let mut idx = 0;
            self.gifts.retain(|_| {
                let keep = !delivered.iter().any(|(gi, _)| *gi == idx);
                idx += 1;
                keep
            });
        }
        while self.gifts.iter().filter(|g| g.state == GiftState::Spent).count() > MAX_LITTER {
            if let Some(i) = self.gifts.iter().position(|g| g.state == GiftState::Spent) {
                self.gifts.remove(i);
            }
        }

        if self.phase == DropPhase::Flying {
            let all_lit = self.lit.iter().all(|l| *l);
            if (all_lit || self.gifts_left == 0) && self.live_gifts() == 0 {
                self.finish_timer += dt;
                if self.finish_timer >= 0.7 {
                    self.finish(all_lit);
                }
            } else {
                self.finish_timer = 0.0;
            }
        }
    }

    fn step_sleigh(&mut self, dt: f32) {
        let speed = self.course.spec.sleigh_speed;
        if self.sleigh_x > self.course.length + TURN_MARGIN {
            self.sleigh_dir = -1.0;
        } else if self.sleigh_x < -TURN_MARGIN {
            self.sleigh_dir = 1.0;
        }
        let target = self.sleigh_dir * speed;
        let max_dv = speed * 2.4 * dt;
        self.sleigh_vx += (target - self.sleigh_vx).clamp(-max_dv, max_dv);
        self.sleigh_x += self.sleigh_vx * dt;
    }

    /// Advances one gift; returns the house index if it dropped down a flue.
    fn step_gift(&mut self, gi: usize, dt: f32, wind: f32) -> Option<usize> {
        let street = (-TURN_MARGIN - 20.0)..(self.course.length + TURN_MARGIN + 20.0);
        let g = &mut self.gifts[gi];
        g.age += dt;
        g.vel.y -= GRAVITY * dt;
        if g.state == GiftState::Live {
            g.vel.x += wind * dt;
        }
        g.pos += g.vel * dt;
        g.angle += g.ang_vel * dt;

        let mut touching_ground = false;
        let mut hits: Vec<(f32, SurfaceKind, Option<usize>)> = Vec::new();
        for c in &self.colliders {
            if let Some((n, depth)) = c.contact(g.pos) {
                if let Some(speed) = resolve_contact(g, n, depth, c.kind) {
                    hits.push((speed, c.kind, c.house));
                }
            }
        }
        if g.pos.y < GIFT_RADIUS {
            touching_ground = true;
            let depth = GIFT_RADIUS - g.pos.y;
            if let Some(speed) = resolve_contact(g, Vec2::Y, depth, SurfaceKind::Ground) {
                hits.push((speed, SurfaceKind::Ground, None));
            }
            // Rolling resistance in the snow.
            let damp = (1.0 - 3.5 * dt).max(0.0);
            g.vel.x *= damp;
            g.ang_vel *= damp;
        }

        let flue = if g.state == GiftState::Live {
            flue_at(&self.course.houses, g.pos)
        } else {
            None
        };

        for (speed, kind, house) in hits {
            if speed < 0.9 {
                continue;
            }
            g.bounces += 1;
            if kind.is_springy() {
                g.springy = true;
            }
            // A rim-in only stays "clean" if every touch was a chimney.
            if kind != SurfaceKind::Chimney || house.is_none() {
                g.banked = true;
            }
            if speed > 1.6 && g.age - g.last_bounce_age > 0.07 {
                g.last_bounce_age = g.age;
                self.events.push(DropEvent::Bounce {
                    pos: g.pos,
                    speed,
                    kind,
                });
            }
        }

        if flue.is_some() {
            return flue;
        }

        let slow = g.vel.length_squared() < 0.12;
        g.still_time = if slow { g.still_time + dt } else { 0.0 };

        if g.state == GiftState::Live {
            let lost = touching_ground
                || g.still_time > 0.9
                || g.age > 12.0
                || !street.contains(&g.pos.x);
            if lost {
                g.state = GiftState::Spent;
                let pos = g.pos;
                let streak_lost = self.streak;
                self.streak = 0;
                self.events.push(DropEvent::Missed { pos, streak_lost });
            }
        } else if g.still_time > 0.5 || g.age > 20.0 {
            g.asleep = true;
            g.vel = Vec2::ZERO;
            g.ang_vel = 0.0;
        }
        None
    }

    fn score_delivery(&mut self, gi: usize, house: usize) {
        let g = &self.gifts[gi];
        let shot = if g.bounces == 0 {
            ShotKind::Swish
        } else if g.springy {
            ShotKind::TrickShot
        } else if g.banked {
            ShotKind::BankShot
        } else {
            ShotKind::RimIn
        };
        let h = &self.course.houses[house];
        let pos = Vec2::new(h.chimney_x, h.chimney_top);
        let repeat = self.lit[house];
        let multiplier = self.multiplier();
        let points = if repeat {
            25 + shot.bonus() / 2
        } else {
            (100 + shot.bonus()) * multiplier
        };
        if !repeat {
            self.lit[house] = true;
            self.streak += 1;
            self.best_streak = self.best_streak.max(self.streak);
        }
        self.score += points;
        self.events.push(DropEvent::Delivered {
            house,
            pos,
            points,
            multiplier,
            shot,
            repeat,
        });
    }

    fn finish(&mut self, all_lit: bool) {
        let total = self.lit.len().max(1);
        let ratio = self.lit_count() as f32 / total as f32;
        self.stars = if all_lit {
            3
        } else if ratio >= 0.7 {
            2
        } else if ratio >= 0.4 {
            1
        } else {
            0
        };
        let bonus = if all_lit { self.gifts_left * 50 } else { 0 };
        self.score += bonus;
        self.phase = DropPhase::Finished;
        self.events.push(DropEvent::Finished {
            stars: self.stars,
            bonus,
        });
    }
}

/// Pushes the gift out of a surface and applies bounce + Coulomb friction with spin.
/// Returns the approach speed along the normal when the gift was moving into the surface.
fn resolve_contact(g: &mut Gift, n: Vec2, depth: f32, kind: SurfaceKind) -> Option<f32> {
    g.pos += n * depth;
    let vn = g.vel.dot(n);
    if vn >= 0.0 {
        return None;
    }
    let approach = -vn;
    let (restitution, friction) = kind.material();
    let mut out_speed = if approach < 1.2 { 0.0 } else { approach * restitution };
    if approach > 1.2 {
        out_speed = out_speed.max(kind.min_kick());
    }
    let jn = approach + out_speed;
    g.vel += n * jn;

    // Tangential slip at the contact point, treating the gift as a solid disc.
    let t = Vec2::new(-n.y, n.x);
    let slip = g.vel.dot(t) - g.ang_vel * GIFT_RADIUS;
    let jt = (-slip / 3.0).clamp(-friction * jn, friction * jn);
    g.vel += t * jt;
    g.ang_vel -= 2.0 * jt / GIFT_RADIUS;
    Some(approach)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn run(sim: &mut DropSim, seconds: f32) -> Vec<DropEvent> {
        let mut events = Vec::new();
        for _ in 0..(seconds / DT) as usize {
            sim.step(DT);
            events.extend(sim.drain_events());
        }
        events
    }

    /// Parks the sleigh where the preview says a drop swishes into `house`.
    fn aim_at(sim: &mut DropSim, house: usize) -> bool {
        let h = sim.course.houses[house].clone();
        let mut x = h.x - 14.0;
        while x < h.x + 14.0 {
            sim.sleigh_x = x;
            if sim.predict_drop().outcome == PreviewOutcome::Chimney(house) {
                // Nudge toward the middle of the window for a clean swish.
                let start = x;
                while sim.predict_drop().outcome == PreviewOutcome::Chimney(house) {
                    sim.sleigh_x += 0.02;
                }
                sim.sleigh_x = (start + sim.sleigh_x) * 0.5;
                return true;
            }
            x += 0.02;
        }
        false
    }

    #[test]
    fn swish_lights_the_house_and_builds_a_streak() {
        let mut sim = DropSim::new(CourseId::CalmSuburbia);
        assert!(aim_at(&mut sim, 0));
        assert!(sim.drop_gift());
        let events = run(&mut sim, 3.0);
        assert!(sim.lit[0], "house 0 should be lit");
        assert_eq!(sim.streak, 1);
        assert!(events.iter().any(|e| matches!(
            e,
            DropEvent::Delivered { house: 0, shot: ShotKind::Swish, points: 150, repeat: false, .. }
        )));

        assert!(aim_at(&mut sim, 1));
        assert!(sim.drop_gift());
        let events = run(&mut sim, 3.0);
        assert!(events.iter().any(|e| matches!(
            e,
            DropEvent::Delivered { house: 1, multiplier: 2, points: 300, .. }
        )));
        assert_eq!(sim.score, 450);
    }

    #[test]
    fn every_chimney_on_every_course_is_reachable_per_the_preview() {
        for id in CourseId::ALL {
            let mut sim = DropSim::new(id);
            for house in 0..sim.course.houses.len() {
                assert!(aim_at(&mut sim, house), "{id:?} house {house} unreachable");
            }
        }
    }

    #[test]
    fn gift_in_the_snow_is_a_miss_and_resets_the_streak() {
        let mut sim = DropSim::new(CourseId::CalmSuburbia);
        assert!(aim_at(&mut sim, 0));
        sim.drop_gift();
        run(&mut sim, 3.0);
        assert_eq!(sim.streak, 1);

        // Far left of the street: nothing but snow below.
        sim.sleigh_x = -12.0;
        sim.sleigh_vx = 0.0;
        sim.drop_gift();
        let events = run(&mut sim, 4.0);
        assert!(events
            .iter()
            .any(|e| matches!(e, DropEvent::Missed { streak_lost: 1, .. })));
        assert_eq!(sim.streak, 0);
        assert_eq!(sim.live_gifts(), 0);
    }

    #[test]
    fn drop_cooldown_and_gift_budget_are_enforced() {
        let mut sim = DropSim::new(CourseId::CalmSuburbia);
        let budget = sim.gifts_left;
        assert!(sim.drop_gift());
        assert!(!sim.drop_gift(), "cooldown should block an instant second drop");
        let mut dropped = 1;
        for _ in 0..20_000 {
            sim.step(DT);
            if sim.drop_gift() {
                dropped += 1;
            }
            if sim.phase == DropPhase::Finished {
                break;
            }
        }
        assert_eq!(dropped, budget);
        assert_eq!(sim.phase, DropPhase::Finished);
        assert!(!sim.drop_gift());
    }

    #[test]
    fn lighting_every_house_finishes_with_three_stars_and_spare_gift_bonus() {
        let mut sim = DropSim::new(CourseId::CalmSuburbia);
        let mut finished = None;
        for house in 0..sim.course.houses.len() {
            assert!(aim_at(&mut sim, house));
            assert!(sim.drop_gift());
            for e in run(&mut sim, 3.0) {
                if let DropEvent::Finished { stars, bonus } = e {
                    finished = Some((stars, bonus));
                }
            }
        }
        let spare = sim.course.spec.spare_gifts;
        assert_eq!(finished, Some((3, spare * 50)));
        assert_eq!(sim.best_streak as usize, sim.course.houses.len());
    }

    #[test]
    fn sleigh_turns_around_at_both_ends_of_the_street() {
        let mut sim = DropSim::new(CourseId::ReindeerBlitz);
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut saw_left = false;
        for _ in 0..(60.0 / DT) as usize {
            sim.step(DT);
            min_x = min_x.min(sim.sleigh_x);
            max_x = max_x.max(sim.sleigh_x);
            saw_left |= sim.sleigh_vx < -1.0;
        }
        assert!(saw_left);
        assert!(max_x < sim.course.length + 14.0);
        assert!(min_x > -14.0);
    }

    #[test]
    fn gifts_never_tunnel_into_houses_or_explode() {
        for id in CourseId::ALL {
            let mut sim = DropSim::new(id);
            for _ in 0..(90.0 / DT) as usize {
                sim.step(DT);
                sim.drop_gift();
                for g in &sim.gifts {
                    assert!(g.pos.is_finite() && g.vel.length() < 60.0, "{id:?}: {g:?}");
                    assert!(g.pos.y > -0.01);
                    for h in &sim.course.houses {
                        let inside = (g.pos.x - h.x).abs() < h.half_w - 0.3
                            && g.pos.y < h.roof_y_at(g.pos.x) - 0.5
                            && (g.pos.x - h.chimney_x).abs() > h.chimney_w * 0.5;
                        assert!(!inside, "{id:?}: gift tunnelled into a house: {g:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn springy_snowmen_can_set_up_trick_shots() {
        // Brute-force: somewhere on a snowman course a drop must boing off a snowman.
        let mut sim = DropSim::new(CourseId::AlpineRoofs);
        assert!(!sim.course.snowmen.is_empty());
        sim.sleigh_x = sim.course.snowmen[0].x;
        sim.sleigh_vx = 0.0;
        sim.course.spec.wind_base = 0.0;
        sim.course.spec.wind_gust = 0.0;
        sim.course.spec.sleigh_speed = 0.0;
        sim.drop_gift();
        let events = run(&mut sim, 2.5);
        let boing = events.iter().find_map(|e| match e {
            DropEvent::Bounce { kind: SurfaceKind::Snowman, speed, .. } => Some(*speed),
            _ => None,
        });
        assert!(boing.is_some(), "expected a snowman bounce, got {events:?}");
    }
}
