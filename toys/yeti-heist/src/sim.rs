//! Pure-Rust rope-swing heist simulation: a yeti on a bungee rope with a loot sack that
//! gets heavier (and swings wider, hangs lower and reels slower) with every present.
//!
//! The rope is the momentum engine: it hooks on pre-stretched, slings the yeti toward the
//! lantern, squeezes shorter under load (pumping the swing) and rewards a well-timed
//! release with a fling. A winch keeps it taut: slack is spooled straight back in and the
//! line always pulls with at least a modest, force-limited tug, so a hooked yeti is never
//! left free-falling on a limp rope.

use glam::Vec2;

use crate::world::{Anchor, GiftKind, World, difficulty};

pub const GRAVITY: f32 = 20.0;
pub const YETI_R: f32 = 0.6;
pub const YETI_MASS: f32 = 1.5;
/// Longest rope the yeti can throw.
pub const MAX_REACH: f32 = 16.5;
pub const ROPE_MIN: f32 = 3.5;
/// The bungee's rest length never exceeds this, so a long throw hooks on already stretched.
pub const ROPE_REST_MAX: f32 = 9.0;
/// Fraction of the throw distance the rope relaxes to: every hook starts with a tug.
const ROPE_PRELOAD: f32 = 0.88;
const ROPE_K: f32 = 40.0;
const ROPE_C: f32 = 1.6;
/// Extra reel-in per metre of stretch: the rope squeezes hardest at the bottom of a swing.
const SQUEEZE: f32 = 0.5;
/// How fast the winch spools in slack line, in metres per second.
const WINCH_SPEED: f32 = 45.0;
/// The winch's own pull: the least tension a hooked rope carries. Well short of the yeti's
/// weight, so it steers a swing without ever hoisting the yeti on its own.
const WINCH_PULL: f32 = 20.0;
/// Quadratic air drag; only bites at silly speeds.
const AIR_DRAG: f32 = 0.012;
/// Slowest release that can still count as a fling.
pub const FLING_MIN_SPEED: f32 = 10.0;
/// Points for every homecoming, multiplied by how many sleds have been reached.
pub const HOME_BONUS: u32 = 40;
/// How close a paw has to get to snatch a present.
pub const GRAB_REACH: f32 = 1.05;
/// Half width and height of the homecoming beam above a sled.
pub const SLED_HALF_W: f32 = 2.6;
pub const SLED_BEAM_H: f32 = 4.5;
const BUMP_SPEED: f32 = 4.0;
/// The waking town never trails further behind than this.
pub const WAKE_LEASH: f32 = 30.0;
const SUBSTEPS: u32 = 4;
/// Targeting favours the lantern this far ahead of the yeti: a rope leaning well forward.
const TARGET_IDEAL_LEAD: f32 = 8.0;
/// Seconds of horizontal travel targeting looks ahead by.
const TARGET_LOOKAHEAD: f32 = 0.15;
const WAKE_BASE: f32 = 5.4;
const WAKE_RAMP: f32 = 3.0;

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
    /// `stretch` is how far past its rest length the rope was thrown.
    Hooked { anchor: Vec2, stretch: f32 },
    /// `flow` is the fling streak (0 for a plain let-go).
    Released { flow: u32, speed: f32 },
    /// Tapped with no lantern in reach.
    Whiff,
    /// Jumped from a standstill on a roof.
    Hopped,
    Collected { pos: Vec2, kind: GiftKind, style: u8 },
    /// Reached a getaway sled: `points` for the `count` presents stashed, plus a homecoming
    /// `bonus` that grows with every sled reached (`homes`).
    Banked { pos: Vec2, count: u32, points: u32, multiplier: f32, bonus: u32, homes: u32 },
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
    /// Getaway sleds reached this run.
    pub homes: u32,
    /// Consecutive well-timed releases.
    pub flow: u32,
    pub best_flow: u32,
    pub top_speed: f32,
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
    1.0 / (1.0 + 0.03 * weight)
}

pub fn wake_speed(x: f32) -> f32 {
    WAKE_BASE + WAKE_RAMP * difficulty(x)
}

/// Speed multiplier for a well-timed release; grows a little with the streak.
pub fn fling_boost(flow: u32) -> f32 {
    1.08 + 0.015 * flow.min(6) as f32
}

/// Homecoming bonus for reaching the `homes`-th sled.
pub fn home_bonus(homes: u32) -> u32 {
    HOME_BONUS * homes.min(10)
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
            homes: 0,
            flow: 0,
            best_flow: 0,
            top_speed: 0.0,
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

    /// The lantern a tap would hook right now: the one that promises the best forward
    /// swing, not merely the closest.
    pub fn target_anchor(&self) -> Option<Anchor> {
        if self.rope.is_some() || self.phase == Phase::Over {
            return None;
        }
        let p = self.yeti.pos;
        // Judge the swing from where the yeti will be by the time the rope bites.
        let lead_from = p.x + self.yeti.vel.x.clamp(0.0, 25.0) * TARGET_LOOKAHEAD;
        let score = |a: &Anchor| {
            let lead = a.pos.x - lead_from;
            if lead >= 0.0 {
                // A lantern well out in front swings far; one overhead just dangles.
                -(lead - TARGET_IDEAL_LEAD).abs()
            } else {
                // Lanterns behind are a last resort so a stranded yeti can recover.
                lead * 3.0 - TARGET_IDEAL_LEAD
            }
        };
        self.world
            .anchors
            .iter()
            .filter(|a| {
                let d = a.pos - p;
                d.y >= 1.5
                    && d.length() <= MAX_REACH
                    && !(a.id == self.last_anchor && self.last_anchor_timer > 0.0)
            })
            .max_by(|a, b| score(a).total_cmp(&score(b)))
            .copied()
    }

    /// The one button: hook the targeted lantern, or let go of the rope.
    pub fn tap(&mut self) {
        match self.phase {
            Phase::Over => {}
            Phase::Ready | Phase::Playing => {
                if let Some(rope) = self.rope.take() {
                    self.last_anchor = rope.anchor_id;
                    self.last_anchor_timer = 0.35;
                    // Let go while rising forward at speed and the rope flings the yeti on.
                    let v = self.yeti.vel;
                    let speed = v.length();
                    let fling = speed >= FLING_MIN_SPEED
                        && v.x > 0.0
                        && (0.26..=0.93).contains(&(v.y / speed));
                    if fling {
                        self.flow += 1;
                        self.best_flow = self.best_flow.max(self.flow);
                        let boost = fling_boost(self.flow);
                        self.yeti.vel *= boost;
                        self.sack.vel *= boost;
                        self.banked_points += 5 * self.flow.min(10);
                    } else {
                        self.flow = 0;
                    }
                    self.events.push(HeistEvent::Released {
                        flow: self.flow,
                        speed: self.yeti.vel.length(),
                    });
                } else if let Some(a) = self.target_anchor() {
                    let dist = a.pos.distance(self.yeti.pos);
                    let len = (dist * ROPE_PRELOAD).clamp(ROPE_MIN, ROPE_REST_MAX);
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
                    self.events.push(HeistEvent::Hooked {
                        anchor: a.pos,
                        stretch: (dist - len).max(0.0),
                    });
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
        self.top_speed = self.top_speed.max(self.yeti.vel.length());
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
            let stretch = (dist - rope.len).max(0.0);
            rope.len = (rope.len - reel_rate(w) * (1.0 + SQUEEZE * stretch) * h).max(ROPE_MIN);
            // The winch never lets the line hang limp: slack is spooled in as it appears.
            if dist < rope.len {
                rope.len = (rope.len - WINCH_SPEED * h).max(dist).max(ROPE_MIN);
            }
            if dist > ROPE_MIN && dist > 1e-4 {
                let n = d / dist;
                let spring = ROPE_K * (dist - rope.len) + ROPE_C * self.yeti.vel.dot(n);
                let pull = spring.max(WINCH_PULL);
                accel -= n * (pull / YETI_MASS);
            }
        }
        accel -= self.yeti.vel * (self.yeti.vel.length() * AIR_DRAG);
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
                self.flow = 0;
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
        let yeti = self.yeti.pos;
        let sack = self.sack.pos;
        let in_beam = |s: &crate::world::Sled, p: Vec2| {
            (p.x - s.pos.x).abs() < SLED_HALF_W && p.y - s.pos.y < SLED_BEAM_H
        };
        let Some(sled) = self
            .world
            .sleds
            .iter_mut()
            .find(|s| !s.visited && (in_beam(s, yeti) || in_beam(s, sack)))
        else {
            return;
        };
        sled.visited = true;
        let pos = sled.pos + Vec2::new(0.0, 0.8);

        let count = self.carried.len() as u32;
        let multiplier = haul_multiplier(count);
        let points = self.haul_value();
        self.homes += 1;
        let bonus = home_bonus(self.homes);
        self.banked_points += points + bonus;
        self.banked_count += count;
        self.best_haul = self.best_haul.max(count);
        self.carried.clear();

        // Home is safe: the town settles back down and the sled springs the yeti onward.
        self.wake_x = self.wake_x.min(yeti.x - WAKE_LEASH * 0.9);
        self.yeti.vel.x = self.yeti.vel.x.max(11.0);
        self.yeti.vel.y = self.yeti.vel.y.max(15.0);
        self.sack.vel = self.yeti.vel;
        self.bump_cooldown = self.bump_cooldown.max(0.4);

        self.events.push(HeistEvent::Banked {
            pos,
            count,
            points,
            multiplier,
            bonus,
            homes: self.homes,
        });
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
        assert!(max_stretch > 0.5, "the bungee should visibly stretch: {max_stretch}");
        assert!(max_stretch < 4.5, "rope over-stretched: {max_stretch}");
        assert!(sim.rope.unwrap().len < rope.len, "the yeti should reel in");
    }

    #[test]
    fn the_winch_never_leaves_the_rope_slack() {
        // Hook while racing toward (and under) the lantern: the old rope went limp here.
        let mut sim = HeistSim::new(1);
        sim.phase = Phase::Playing;
        let anchor = Vec2::new(40.0, 40.0);
        sim.yeti.pos = anchor + Vec2::new(-9.0, -8.0);
        sim.yeti.vel = Vec2::new(16.0, 6.0);
        sim.sack.pos = sim.yeti.pos - Vec2::X * 0.8;
        sim.sack.vel = sim.yeti.vel;
        sim.rope = Some(Rope { anchor_id: 0, anchor, len: ROPE_REST_MAX });
        let mut max_slack: f32 = 0.0;
        for _ in 0..240 {
            sim.step(DT);
            let r = sim.rope.unwrap();
            let dist = sim.yeti.pos.distance(r.anchor);
            if dist > ROPE_MIN {
                max_slack = max_slack.max(r.len - dist);
            }
        }
        assert!(max_slack < 0.1, "rope went slack by {max_slack}");
        assert!(sim.rope.unwrap().len < ROPE_REST_MAX - 1.0, "the winch should take line in");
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
            // Reeling shortens the rope, so compare stretch rather than height; average
            // out the bungee's bounce.
            let mut total = 0.0;
            for i in 0..480 {
                sim.step(DT);
                if i >= 240 {
                    total += sim.rope_stretch();
                }
            }
            total / 240.0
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

        let lead = sim.yeti.pos.x - sim.wake_x;
        let sled_pos = sim.yeti.pos - Vec2::Y * 2.0;
        sim.world.sleds.push(crate::world::Sled { id: 9003, pos: sled_pos, visited: false });
        sim.step(DT);
        assert!(sim.carried.is_empty());
        assert_eq!(sim.banked_points, 77 + HOME_BONUS);
        assert_eq!(sim.banked_count, 2);
        assert_eq!(sim.homes, 1);
        assert!(sim.yeti.pos.x - sim.wake_x > lead, "home pushes the town back");
        assert!(sim.yeti.vel.y >= 14.0, "the sled springs the yeti onward");
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(e, HeistEvent::Banked { count: 2, homes: 1, .. })));

        // A sled only pays out once.
        sim.step(DT);
        assert_eq!(sim.homes, 1);
        assert_eq!(sim.banked_points, 77 + HOME_BONUS);
    }

    #[test]
    fn a_well_timed_release_flings_the_yeti() {
        let release = |vel: Vec2| {
            let mut sim = HeistSim::new(1);
            sim.tap();
            sim.step(DT);
            sim.drain_events();
            sim.yeti.vel = vel;
            sim.tap();
            (sim.yeti.vel.length(), sim.flow, sim.drain_events())
        };
        let (speed, flow, evs) = release(Vec2::new(10.0, 9.0));
        assert_eq!(flow, 1);
        assert!(speed > Vec2::new(10.0, 9.0).length() * 1.05);
        assert!(matches!(evs[0], HeistEvent::Released { flow: 1, .. }));

        // Too slow, or heading down: no fling.
        assert_eq!(release(Vec2::new(3.0, 3.0)).1, 0);
        let (speed, flow, _) = release(Vec2::new(12.0, -6.0));
        assert_eq!(flow, 0);
        assert!((speed - Vec2::new(12.0, -6.0).length()).abs() < 1e-3);
    }

    #[test]
    fn a_long_throw_hooks_on_stretched_and_slings_the_yeti_in() {
        let mut sim = HeistSim::new(1);
        sim.phase = Phase::Playing;
        let a = sim.world.anchors[2];
        sim.yeti.pos = a.pos + Vec2::new(-12.0, -9.0);
        sim.yeti.vel = Vec2::new(6.0, 0.0);
        sim.sack.pos = sim.yeti.pos - Vec2::X * 0.8;
        sim.sack.vel = sim.yeti.vel;
        sim.world.anchors.retain(|x| x.id == a.id);
        sim.tap();
        let rope = sim.rope.expect("lantern in reach");
        assert_eq!(rope.anchor_id, a.id);
        assert!(rope.len <= ROPE_REST_MAX);
        assert!(sim.rope_stretch() > 4.0);
        let mut top_speed: f32 = 0.0;
        for _ in 0..180 {
            sim.step(DT);
            top_speed = top_speed.max(sim.yeti.vel.length());
        }
        assert!(top_speed > 14.0, "the bungee should sling the yeti: {top_speed}");
    }

    #[test]
    fn targeting_prefers_the_lantern_with_the_better_swing() {
        let mut sim = HeistSim::new(1);
        sim.phase = Phase::Playing;
        sim.yeti.pos = Vec2::new(50.0, 8.0);
        sim.yeti.vel = Vec2::new(8.0, -2.0);
        let lantern = |id, x: f32| Anchor {
            id,
            pos: Vec2::new(x, 16.0),
        };
        // Nearly overhead vs. well out in front: the nearer one would only dangle.
        sim.world.anchors = vec![lantern(1, 50.5), lantern(2, 62.0)];
        assert_eq!(sim.target_anchor().map(|a| a.id), Some(2));
        // The far one out of reach: take what is there.
        sim.world.anchors = vec![lantern(1, 53.0), lantern(2, 70.0)];
        assert_eq!(sim.target_anchor().map(|a| a.id), Some(1));
        // Only one behind left: still hookable so the yeti can recover.
        sim.world.anchors = vec![lantern(1, 44.0)];
        assert_eq!(sim.target_anchor().map(|a| a.id), Some(1));
        // Behind loses to anything ahead.
        sim.world.anchors = vec![lantern(1, 48.0), lantern(2, 64.0)];
        assert_eq!(sim.target_anchor().map(|a| a.id), Some(2));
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
        assert_eq!(sim.flow, 0);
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
    #[ignore = "tuning aid: flight envelope"]
    fn tuning_envelope() {
        for (rf, hd) in [(0.45, 4.0), (0.55, 5.0), (0.55, 6.5)] {
            let (mut n, mut sum_v, mut sum_y, mut max_y, mut hi, mut top, mut dist, mut time, mut flow, mut homes, mut sleds) =
                (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0u32, 0u32, 0u32);
            for seed in 1..=12 {
                let mut sim = HeistSim::new(seed);
                for _ in 0..(90.0 / DT) as usize {
                    if bot_wants_tap(&sim, rf, hd) {
                        sim.tap();
                    }
                    sim.step(DT);
                    if sim.phase == Phase::Over {
                        break;
                    }
                    n += 1.0;
                    sum_v += sim.yeti.vel.length();
                    sum_y += sim.yeti.pos.y;
                    max_y = max_y.max(sim.yeti.pos.y);
                    if sim.yeti.pos.y > 19.0 {
                        hi += 1.0;
                    }
                }
                top = top.max(sim.top_speed);
                dist += sim.distance;
                time += sim.elapsed;
                flow += sim.best_flow;
                homes += sim.homes;
                sleds += (sim.distance / 140.0) as u32;
            }
            println!(
                "rf {rf} hd {hd}: {:.1} m/s fwd, mean speed {:.1}, top {:.1}, mean y {:.1}, max y {:.1}, above19 {:.1}%, avg dist {:.0}, best flow avg {:.1}, homes {homes} of ~{sleds}",
                dist / time, sum_v / n, top, sum_y / n, max_y, 100.0 * hi / n, dist / 12.0, flow as f32 / 12.0
            );
        }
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
    /// A skilled-player proxy: every few frames, tries "tap now" against "wait" by rolling
    /// both futures forward under the crude autopilot and keeping the better one.
    fn run_skilled(seed: u64, secs: f32) -> HeistSim {
        let rollout = |mut s: HeistSim, tap: bool| {
            let x0 = s.yeti.pos.x;
            if tap {
                s.tap();
            }
            let mut best = f32::MIN;
            for (rf, hd) in [(0.45, 4.0), (0.7, 6.5)] {
                let mut r = s.clone();
                for _ in 0..(3.0 / DT) as usize / 2 {
                    r.step(DT * 2.0);
                    if r.phase == Phase::Over {
                        break;
                    }
                    if bot_wants_tap(&r, rf, hd) {
                        r.tap();
                    }
                }
                let alive = if r.phase == Phase::Over { -100.0 } else { 0.0 };
                best = best.max(r.yeti.pos.x - x0 + alive);
            }
            best
        };
        let mut sim = HeistSim::new(seed);
        sim.tap();
        for i in 0..(secs / DT) as usize {
            if i % 6 == 0 && rollout(sim.clone(), true) > rollout(sim.clone(), false) + 0.5 {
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
    #[ignore = "tuning aid: how far a skilled player gets"]
    fn tuning_skilled() {
        let (mut dist, mut time, mut flow, mut over) = (0.0, 0.0, 0, 0);
        let mut line = String::new();
        for seed in 1..=32 {
            let sim = run_skilled(seed, 120.0);
            dist += sim.distance;
            time += sim.elapsed;
            flow += sim.best_flow;
            over += (sim.phase == Phase::Over) as u32;
            line += &format!(" {:.0}", sim.distance);
        }
        println!(
            "skilled:{line}  avg {:.0}m, {:.1} m/s, flow {:.1}, ended {over}/32",
            dist / 32.0,
            dist / time,
            flow as f32 / 32.0
        );
    }
}
