//! Pure-Rust rope-swing heist simulation: a yeti on a springy rope with a loot sack that
//! gets heavier (and swings wider, hangs lower and reels slower) with every present.

use glam::Vec2;

use crate::world::{Anchor, GiftKind, World, difficulty};

pub const GRAVITY: f32 = 20.0;
pub const YETI_R: f32 = 0.6;
pub const YETI_MASS: f32 = 1.5;
/// Longest rope the yeti can throw.
pub const MAX_REACH: f32 = 11.0;
pub const ROPE_MIN: f32 = 3.0;
const ROPE_K: f32 = 230.0;
const ROPE_C: f32 = 9.0;
/// How close a paw has to get to snatch a present.
pub const GRAB_REACH: f32 = 1.05;
pub const SLED_REACH: f32 = 2.5;
const BUMP_SPEED: f32 = 4.0;
/// The waking town never trails further behind than this.
pub const WAKE_LEASH: f32 = 30.0;
const SUBSTEPS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Perched on the start tower, waiting for the first tap.
    Ready,
    Playing,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Fell into the street.
    Splat,
    /// The waking town caught up.
    Caught,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    pub pos: Vec2,
    pub vel: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub struct Rope {
    pub anchor_id: u32,
    pub anchor: Vec2,
    /// Rest length; the rope stretches past this under load.
    pub len: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HeistEvent {
    Hooked { anchor: Vec2 },
    Released,
    /// Tapped with no lantern in reach.
    Whiff,
    /// Jumped from a standstill on a roof.
    Hopped,
    Collected { pos: Vec2, kind: GiftKind, style: u8 },
    Banked { pos: Vec2, count: u32, points: u32, multiplier: f32 },
    /// Clattered into a roof; `spilled` presents fell out of the sack.
    Bumped { pos: Vec2, impact: f32, spilled: Vec<GiftKind> },
    SackDrag { pos: Vec2 },
    Ended { reason: EndReason, lost: u32 },
}

#[derive(Clone, Debug)]
pub struct HeistSim {
    pub phase: Phase,
    pub end_reason: Option<EndReason>,
    pub world: World,
    pub yeti: Body,
    pub sack: Body,
    pub rope: Option<Rope>,
    pub carried: Vec<GiftKind>,
    pub banked_points: u32,
    pub banked_count: u32,
    pub best_haul: u32,
    pub wake_x: f32,
    pub elapsed: f32,
    pub distance: f32,
    last_anchor: u32,
    last_anchor_timer: f32,
    bump_cooldown: f32,
    drag_cooldown: f32,
    events: Vec<HeistEvent>,
}

pub fn sack_mass(weight: f32) -> f32 {
    0.2 + 0.05 * weight
}

pub fn sack_radius(weight: f32) -> f32 {
    0.36 + 0.05 * weight.sqrt()
}

/// The sack is drawn plumper than it collides so a big haul looks suitably absurd.
pub fn sack_visual_radius(weight: f32) -> f32 {
    0.42 + 0.12 * weight.sqrt()
}

pub fn sack_link(weight: f32) -> f32 {
    (1.0 + 0.015 * weight).min(2.3)
}

/// The yeti hauls rope in as it swings (which pumps the swing); a heavy sack slows the haul.
pub fn reel_rate(weight: f32) -> f32 {
    1.25 / (1.0 + 0.03 * weight)
}

pub fn wake_speed(x: f32) -> f32 {
    4.2 + 2.2 * difficulty(x)
}

/// Bonus for banking a big haul in one go.
pub fn haul_multiplier(count: u32) -> f32 {
    (1.0 + 0.1 * count.saturating_sub(1) as f32).min(3.0)
}

/// Circle vs axis-aligned box: outward normal and penetration depth.
fn circle_box(c: Vec2, r: f32, min: Vec2, max: Vec2) -> Option<(Vec2, f32)> {
    let closest = c.clamp(min, max);
    let d = c - closest;
    let dist2 = d.length_squared();
    if dist2 > r * r {
        return None;
    }
    if dist2 > 1e-8 {
        let dist = dist2.sqrt();
        return Some((d / dist, r - dist));
    }
    // Centre is inside the box: leave through the nearest face.
    let faces = [
        (Vec2::Y, max.y - c.y),
        (Vec2::NEG_X, c.x - min.x),
        (Vec2::X, max.x - c.x),
    ];
    let (n, depth) = faces
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    Some((n, depth + r))
}

impl HeistSim {
    pub fn new(seed: u64) -> Self {
        let world = World::new(seed);
        let start = Vec2::new(0.0, crate::world::START_TOP + YETI_R);
        Self {
            phase: Phase::Ready,
            end_reason: None,
            world,
            yeti: Body { pos: start, vel: Vec2::ZERO },
            sack: Body {
                pos: start + Vec2::new(-0.9, -YETI_R + sack_radius(0.0)),
                vel: Vec2::ZERO,
            },
            rope: None,
            carried: Vec::new(),
            banked_points: 0,
            banked_count: 0,
            best_haul: 0,
            wake_x: -16.0,
            elapsed: 0.0,
            distance: 0.0,
            last_anchor: 0,
            last_anchor_timer: 0.0,
            bump_cooldown: 0.0,
            drag_cooldown: 0.0,
            events: Vec::new(),
        }
    }

    pub fn drain_events(&mut self) -> Vec<HeistEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn weight(&self) -> u32 {
        self.carried.iter().map(|k| k.weight()).sum()
    }

    pub fn carried_value(&self) -> u32 {
        self.carried.iter().map(|k| k.value()).sum()
    }

    /// What the sack would bank for right now, haul bonus included.
    pub fn haul_value(&self) -> u32 {
        let mult = haul_multiplier(self.carried.len() as u32);
        (self.carried_value() as f32 * mult).round() as u32
    }

    /// How far the rope is stretched past its rest length right now.
    pub fn rope_stretch(&self) -> f32 {
        self.rope
            .map(|r| ((self.yeti.pos - r.anchor).length() - r.len).max(0.0))
            .unwrap_or(0.0)
    }

    /// The lantern a tap would hook right now.
    pub fn target_anchor(&self) -> Option<Anchor> {
        if self.rope.is_some() || self.phase == Phase::Over {
            return None;
        }
        let p = self.yeti.pos;
        let usable = |a: &&Anchor| {
            let d = a.pos - p;
            d.y >= 1.5
                && d.length() <= MAX_REACH
                && !(a.id == self.last_anchor && self.last_anchor_timer > 0.0)
        };
        let nearest = |it: &mut dyn Iterator<Item = &Anchor>| {
            it.min_by(|a, b| a.pos.distance(p).total_cmp(&b.pos.distance(p)))
                .copied()
        };
        // Prefer lanterns ahead; fall back to one behind so a stranded yeti can recover.
        nearest(
            &mut self
                .world
                .anchors
                .iter()
                .filter(usable)
                .filter(|a| a.pos.x - p.x >= -1.5),
        )
        .or_else(|| nearest(&mut self.world.anchors.iter().filter(usable)))
    }

    /// The one button: hook the targeted lantern, or let go of the rope.
    pub fn tap(&mut self) {
        match self.phase {
            Phase::Over => {}
            Phase::Ready | Phase::Playing => {
                if let Some(rope) = self.rope.take() {
                    self.last_anchor = rope.anchor_id;
                    self.last_anchor_timer = 0.35;
                    self.events.push(HeistEvent::Released);
                } else if let Some(a) = self.target_anchor() {
                    let len = a.pos.distance(self.yeti.pos).max(ROPE_MIN);
                    self.rope = Some(Rope {
                        anchor_id: a.id,
                        anchor: a.pos,
                        len,
                    });
                    // From a standstill the yeti leaps at the lantern instead of being dragged.
                    if self.yeti.vel.length() < 2.0 {
                        self.yeti.vel += (a.pos - self.yeti.pos).normalize_or_zero() * 6.0;
                    }
                    self.phase = Phase::Playing;
                    self.events.push(HeistEvent::Hooked { anchor: a.pos });
                } else if self.phase == Phase::Playing
                    && self.yeti.vel.length() < 2.5
                    && !self.contacts(self.yeti.pos, YETI_R + 0.15).is_empty()
                {
                    // Stranded on a roof with no lantern in reach: scramble onward.
                    self.yeti.vel = Vec2::new(4.0, 10.5);
                    self.events.push(HeistEvent::Hopped);
                } else {
                    self.events.push(HeistEvent::Whiff);
                }
            }
        }
    }

    fn end(&mut self, reason: EndReason) {
        if self.phase == Phase::Over {
            return;
        }
        self.phase = Phase::Over;
        self.end_reason = Some(reason);
        self.rope = None;
        let lost = self.carried.len() as u32;
        self.events.push(HeistEvent::Ended { reason, lost });
    }

    pub fn step(&mut self, dt: f32) {
        if self.phase == Phase::Ready {
            return;
        }
        self.elapsed += dt;
        self.last_anchor_timer = (self.last_anchor_timer - dt).max(0.0);
        self.bump_cooldown = (self.bump_cooldown - dt).max(0.0);
        self.drag_cooldown = (self.drag_cooldown - dt).max(0.0);

        let h = dt / SUBSTEPS as f32;
        for _ in 0..SUBSTEPS {
            self.substep(h);
        }

        if self.phase != Phase::Playing {
            return;
        }
        self.distance = self.distance.max(self.yeti.pos.x);
        self.collect_gifts();
        self.check_sleds();

        self.wake_x += wake_speed(self.yeti.pos.x) * dt;
        self.wake_x = self.wake_x.max(self.yeti.pos.x - WAKE_LEASH);
        if self.yeti.pos.x < self.wake_x {
            self.end(EndReason::Caught);
        }

        self.world.extend(self.yeti.pos.x + 60.0);
        self.world.prune(self.wake_x - 45.0);
    }

    fn substep(&mut self, h: f32) {
        let w = self.weight() as f32;
        let m_s = sack_mass(w);
        let gravity = Vec2::new(0.0, -GRAVITY);

        let mut accel = gravity;
        if let Some(rope) = &mut self.rope {
            let d = self.yeti.pos - rope.anchor;
            let dist = d.length();
            rope.len = (rope.len - reel_rate(w) * h).max(ROPE_MIN);
            if dist > rope.len && dist > 1e-4 {
                let n = d / dist;
                let pull = (ROPE_K * (dist - rope.len) + ROPE_C * self.yeti.vel.dot(n)).max(0.0);
                accel -= n * (pull / YETI_MASS);
            }
        }
        self.yeti.vel += accel * h;
        self.sack.vel += gravity * h;
        let drag = 1.0 - 0.03 * h;
        self.yeti.vel *= drag;
        self.sack.vel *= drag;

        let mut yp = self.yeti.pos + self.yeti.vel * h;
        let mut sp = self.sack.pos + self.sack.vel * h;

        // The sack hangs off the yeti on a short strap: an inelastic link that lets the
        // sack's momentum tug the yeti around.
        let d = sp - yp;
        let dist = d.length();
        let link = sack_link(w);
        if dist > link && dist > 1e-4 {
            let n = d / dist;
            let c = dist - link;
            let wy = 1.0 / YETI_MASS;
            let ws = 1.0 / m_s;
            yp += n * (c * wy / (wy + ws));
            sp -= n * (c * ws / (wy + ws));
        }
        self.yeti.vel = (yp - self.yeti.pos) / h;
        self.sack.vel = (sp - self.sack.pos) / h;
        self.yeti.pos = yp;
        self.sack.pos = sp;

        self.collide_yeti(h);
        self.collide_sack(h, sack_radius(w));
    }

    /// Solid contacts for a circle: roofs, walls, chimneys and the street.
    fn contacts(&self, c: Vec2, r: f32) -> Vec<(Vec2, f32, bool)> {
        let mut out = Vec::new();
        for b in &self.world.buildings {
            if b.x1 < c.x - r - 1.0 || b.x0 > c.x + r + 1.0 {
                continue;
            }
            let min = Vec2::new(b.x0, -20.0);
            let max = Vec2::new(b.x1, b.top);
            if let Some((n, depth)) = circle_box(c, r, min, max) {
                out.push((n, depth, false));
            }
            if let Some(ch) = b.chimney {
                let min = Vec2::new(ch.x - ch.half_w, b.top - 0.2);
                let max = Vec2::new(ch.x + ch.half_w, b.top + ch.h);
                if let Some((n, depth)) = circle_box(c, r, min, max) {
                    out.push((n, depth, false));
                }
            }
        }
        if c.y < r {
            out.push((Vec2::Y, r - c.y, true));
        }
        out
    }

    fn collide_yeti(&mut self, h: f32) {
        for (n, depth, street) in self.contacts(self.yeti.pos, YETI_R) {
            self.yeti.pos += n * depth;
            let vn = self.yeti.vel.dot(n);
            let impact = (-vn).max(0.0);
            if vn < 0.0 {
                self.yeti.vel -= n * (vn * 1.35);
            }
            let vt = self.yeti.vel - n * self.yeti.vel.dot(n);
            self.yeti.vel -= vt * (7.0 * h).min(1.0);

            if street {
                if self.phase == Phase::Playing {
                    self.end(EndReason::Splat);
                }
                continue;
            }
            if self.phase == Phase::Playing && impact > BUMP_SPEED && self.bump_cooldown <= 0.0 {
                self.bump_cooldown = 0.5;
                let n_spill = if self.carried.is_empty() {
                    0
                } else {
                    1 + self.carried.len() / 4
                };
                let keep = self.carried.len() - n_spill;
                let spilled = self.carried.split_off(keep);
                self.events.push(HeistEvent::Bumped {
                    pos: self.yeti.pos - n * YETI_R,
                    impact,
                    spilled,
                });
            }
        }
    }

    fn collide_sack(&mut self, h: f32, r: f32) {
        for (n, depth, _) in self.contacts(self.sack.pos, r) {
            self.sack.pos += n * depth;
            let vn = self.sack.vel.dot(n);
            if vn < 0.0 {
                self.sack.vel -= n * (vn * 1.1);
            }
            // A dragging sack snags hard, which is what makes an overloaded yeti stall.
            let vt = self.sack.vel - n * self.sack.vel.dot(n);
            let scrape = vt.length();
            self.sack.vel -= vt * (9.0 * h).min(1.0);
            if scrape > 3.5 && self.drag_cooldown <= 0.0 && self.phase == Phase::Playing {
                self.drag_cooldown = 0.22;
                self.events.push(HeistEvent::SackDrag {
                    pos: self.sack.pos - n * r,
                });
            }
        }
    }

    fn collect_gifts(&mut self) {
        let yeti = self.yeti.pos;
        let sack = self.sack.pos;
        let sack_r = sack_radius(self.weight() as f32);
        let mut taken = Vec::new();
        self.world.gifts.retain(|g| {
            let r = g.kind.radius();
            let hit = g.pos.distance(yeti) < GRAB_REACH + r || g.pos.distance(sack) < sack_r + r + 0.15;
            if hit {
                taken.push(*g);
            }
            !hit
        });
        for g in taken {
            self.carried.push(g.kind);
            self.events.push(HeistEvent::Collected {
                pos: g.pos,
                kind: g.kind,
                style: g.style,
            });
        }
    }

    fn check_sleds(&mut self) {
        if self.carried.is_empty() {
            return;
        }
        let yeti = self.yeti.pos;
        let sack = self.sack.pos;
        let hit = self.world.sleds.iter().find(|s| {
            let p = s.pos + Vec2::new(0.0, 0.8);
            p.distance(yeti) < SLED_REACH || p.distance(sack) < SLED_REACH
        });
        if let Some(sled) = hit {
            let count = self.carried.len() as u32;
            let multiplier = haul_multiplier(count);
            let points = self.haul_value();
            self.banked_points += points;
            self.banked_count += count;
            self.best_haul = self.best_haul.max(count);
            self.carried.clear();
            self.events.push(HeistEvent::Banked {
                pos: sled.pos + Vec2::new(0.0, 0.8),
                count,
                points,
                multiplier,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    /// A simple autopilot: hook when falling toward a lantern, let go on the upswing.
    fn bot_wants_tap(sim: &HeistSim, release_frac: f32, hook_dx: f32) -> bool {
        match sim.rope {
            Some(r) => {
                let d = sim.yeti.pos - r.anchor;
                (d.x > release_frac * r.len && sim.yeti.vel.y > 0.0)
                    || (d.x > 0.5 && sim.yeti.vel.x < 0.8)
            }
            None => match sim.target_anchor() {
                Some(a) => {
                    let d = a.pos - sim.yeti.pos;
                    sim.phase == Phase::Ready
                        || (sim.yeti.vel.y < 1.0 && (d.x < hook_dx || d.y > 7.0))
                }
                None => false,
            },
        }
    }

    fn run_bot(seed: u64, secs: f32, release_frac: f32, hook_dx: f32) -> HeistSim {
        let mut sim = HeistSim::new(seed);
        let steps = (secs / DT) as usize;
        for _ in 0..steps {
            if bot_wants_tap(&sim, release_frac, hook_dx) {
                sim.tap();
            }
            sim.step(DT);
            if sim.phase == Phase::Over {
                break;
            }
        }
        sim
    }

    #[test]
    fn waits_on_the_perch_until_the_first_tap() {
        let mut sim = HeistSim::new(1);
        let start = sim.yeti.pos;
        for _ in 0..240 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.yeti.pos, start);
        assert!(sim.target_anchor().is_some(), "first lantern must be in reach");
        sim.tap();
        assert_eq!(sim.phase, Phase::Playing);
        assert!(sim.rope.is_some());
    }

    #[test]
    fn rope_holds_the_yeti_near_its_length() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        let rope = sim.rope.unwrap();
        let mut max_stretch: f32 = 0.0;
        for _ in 0..200 {
            sim.step(DT);
            let Some(r) = sim.rope else { break };
            max_stretch = max_stretch.max(sim.yeti.pos.distance(r.anchor) - r.len);
        }
        assert!(max_stretch < 1.2, "rope over-stretched: {max_stretch}");
        assert!(sim.rope.unwrap().len < rope.len, "the yeti should reel in");
    }

    #[test]
    fn a_heavier_sack_stretches_the_rope_further() {
        let hang = |gifts: usize| {
            let mut sim = HeistSim::new(1);
            sim.phase = Phase::Playing;
            sim.carried = vec![GiftKind::Big; gifts];
            let anchor = Vec2::new(40.0, 30.0);
            sim.yeti.pos = anchor - Vec2::Y * 5.0;
            sim.sack.pos = sim.yeti.pos - Vec2::Y;
            sim.rope = Some(Rope { anchor_id: 0, anchor, len: 5.0 });
            for _ in 0..360 {
                sim.step(DT);
            }
            // Reeling shortens the rope, so compare stretch rather than height.
            sim.rope_stretch()
        };
        let (light, heavy) = (hang(0), hang(5));
        assert!(light > 0.05 && heavy > light * 1.4, "light {light} heavy {heavy}");
    }

    #[test]
    fn releasing_then_falling_into_the_street_ends_the_run() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        for _ in 0..40 {
            sim.step(DT);
        }
        sim.tap();
        assert!(sim.rope.is_none());
        for _ in 0..4000 {
            sim.step(DT);
            if sim.phase == Phase::Over {
                break;
            }
        }
        assert_eq!(sim.phase, Phase::Over);
        assert!(sim.end_reason.is_some());
    }

    #[test]
    fn dawdling_gets_the_yeti_caught() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        for _ in 0..(40.0 / DT) as usize {
            sim.step(DT);
        }
        assert_eq!(sim.end_reason, Some(EndReason::Caught));
    }

    #[test]
    fn grabbing_and_banking_scores_with_a_haul_bonus() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        sim.step(DT);
        let pos = sim.yeti.pos;
        let mk = |id, kind| crate::world::Gift { id, pos, kind, style: 0, balloon: true };
        sim.world.gifts.push(mk(9001, GiftKind::Small));
        sim.world.gifts.push(mk(9002, GiftKind::Big));
        sim.step(DT);
        assert_eq!(sim.carried.len(), 2);
        assert_eq!(sim.weight(), 5);
        assert_eq!(sim.haul_value(), 77);

        sim.world.sleds.push(crate::world::Sled { id: 9003, pos: sim.yeti.pos });
        sim.step(DT);
        assert!(sim.carried.is_empty());
        assert_eq!(sim.banked_points, 77);
        assert_eq!(sim.banked_count, 2);
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(e, HeistEvent::Banked { count: 2, .. })));
    }

    #[test]
    fn a_hard_roof_landing_spills_presents() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        sim.step(DT);
        sim.tap();
        sim.carried = vec![GiftKind::Small; 8];
        sim.world.gifts.clear();
        let b = sim.world.buildings[2].clone();
        sim.yeti.pos = Vec2::new((b.x0 + b.x1) * 0.5, b.top + 3.0);
        sim.yeti.vel = Vec2::new(0.0, -9.0);
        sim.sack.pos = sim.yeti.pos + Vec2::new(0.0, 1.0);
        sim.sack.vel = sim.yeti.vel;
        for _ in 0..120 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Playing, "a roof landing is survivable");
        assert_eq!(sim.carried.len(), 5, "1 + 8/4 presents spill");
    }

    #[test]
    fn a_stranded_yeti_can_hop_off_a_roof() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        sim.step(DT);
        sim.tap();
        sim.world.anchors.clear();
        let b = sim.world.buildings[2].clone();
        sim.yeti.pos = Vec2::new(b.x0 + 1.5, b.top + YETI_R);
        sim.yeti.vel = Vec2::ZERO;
        sim.sack.pos = sim.yeti.pos - Vec2::X * 0.8;
        sim.sack.vel = Vec2::ZERO;
        for _ in 0..30 {
            sim.step(DT);
        }
        sim.drain_events();
        sim.tap();
        assert_eq!(sim.drain_events(), vec![HeistEvent::Hopped]);
        assert!(sim.yeti.vel.y > 5.0);
        // No double jump in mid-air.
        for _ in 0..20 {
            sim.step(DT);
        }
        sim.tap();
        assert_eq!(sim.drain_events(), vec![HeistEvent::Whiff]);
    }

    #[test]
    fn autopilot_can_travel_the_skyline_unloaded() {
        // The level must be traversable: a crude bot should get a decent way on most seeds.
        let mut total = 0.0;
        for seed in 1..=12 {
            let sim = run_bot(seed, 90.0, 0.55, 5.0);
            total += sim.distance;
        }
        let avg = total / 12.0;
        assert!(avg > 150.0, "bot average distance only {avg}");
    }

    #[test]
    #[ignore = "tuning aid: weight sweep"]
    fn tuning_weight_sweep() {
        for bigs in [0usize, 2, 4, 6, 8, 12] {
            let mut line = format!("weight {:>2}:", bigs * 4);
            let mut tot = 0.0;
            for seed in 1..=12 {
                let mut sim = HeistSim::new(seed);
                for _ in 0..(60.0 / DT) as usize {
                    sim.world.gifts.clear();
                    sim.world.sleds.clear();
                    if sim.yeti.pos.x > 30.0 {
                        sim.carried = vec![GiftKind::Big; bigs];
                    }
                    if bot_wants_tap(&sim, 0.55, 6.5) {
                        sim.tap();
                    }
                    sim.step(DT);
                    if sim.phase == Phase::Over {
                        break;
                    }
                }
                tot += sim.distance;
                line += &format!(" {:.0}/{:.0}s", sim.distance, sim.elapsed);
            }
            println!("{line}  avg {:.0}", tot / 12.0);
        }
    }

    #[test]
    #[ignore = "tuning aid: cargo test -p yeti-heist tuning -- --ignored --nocapture"]
    fn tuning_report() {
        for (rf, hd) in [(0.45, 4.0), (0.55, 5.0), (0.65, 5.0), (0.55, 6.5), (0.7, 3.5)] {
            let mut line = format!("release {rf} hook {hd}:");
            for seed in 1..=10 {
                let sim = run_bot(seed, 120.0, rf, hd);
                line += &format!(
                    " {:.0}m/{:.0}s/{}g/{}b{}",
                    sim.distance,
                    sim.elapsed,
                    sim.carried.len(),
                    sim.banked_count,
                    match sim.end_reason {
                        Some(EndReason::Splat) => "S",
                        Some(EndReason::Caught) => "C",
                        None => "-",
                    }
                );
            }
            println!("{line}");
        }
    }
}
