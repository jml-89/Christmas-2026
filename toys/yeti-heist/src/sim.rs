//! Pure-Rust skyward rope-swing simulation: a yeti slings from star to star through an
//! open, non-linear alpine sky, building speed and altitude to surf high-sky streams of
//! presents — or plummeting headfirst into the snow to be run over by the North Pole Snowplow.

use glam::Vec2;

use crate::world::{
    Anchor, GiftKind, SNOW_Y, START_Y, StarKind, World, altitude_multiplier, altitude_zone_name,
};

pub const GRAVITY: f32 = 19.5;
pub const YETI_R: f32 = 0.6;
pub const YETI_MASS: f32 = 1.5;
/// Generous 2D reach so both horizontal and vertical star arrangements feel snappy.
pub const MAX_REACH: f32 = 19.5;
pub const ROPE_MIN: f32 = 3.2;
/// Bungee rest length ceiling so long throws hook on taut and sling you forward/upward.
pub const ROPE_REST_MAX: f32 = 10.5;
/// Every hook starts slightly pre-stretched for an immediate lively tug.
const ROPE_PRELOAD: f32 = 0.86;
const ROPE_K: f32 = 38.0;
const ROPE_C: f32 = 1.6;
/// Extra reel-in per metre of stretch: pumps the bottom of every swing.
const SQUEEZE: f32 = 0.45;
/// Winch spools slack right back in so a hooked yeti never falls on a limp line.
const WINCH_SPEED: f32 = 48.0;
const WINCH_PULL: f32 = 22.0;
/// Tangential swing pump (like pumping on a playground swing) so speed & height build smoothly.
const PUMP_ACCEL: f32 = 4.6;
/// Quadratic air drag — lets fast runs hit an exhilarating 32-44 m/s while staying readable.
const AIR_DRAG: f32 = 0.0046;
/// Top velocity cap to keep simulation rock-solid even on massive Boost + Flow chains.
const MAX_SPEED: f32 = 45.0;
/// Slowest release speed that still counts as a fling.
pub const FLING_MIN_SPEED: f32 = 9.0;
/// Generous grab reach so ripping through a present stream at 35 m/s vacuums them cleanly.
pub const GRAB_REACH: f32 = 1.45;
/// Maximum seconds you can dangle on a single star before its magic tether snaps.
pub const STAR_MAX_HOLD: f32 = 6.0;
/// Speed of the oncoming North Pole Snowplow after you stick in the snow.
pub const PLOW_SPEED: f32 = 36.0;
const SUBSTEPS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Perched on the snowy starting mountain peak, waiting for the first tap/hold.
    Ready,
    /// Soaring through the starlit sky.
    Playing,
    /// Plummeted headfirst into the snowbank — feet kicking as the snowplow barrels in!
    Stuck,
    /// Run over by the snowplow — run complete.
    Over,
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
    pub kind: StarKind,
    /// Rest length; the rope stretches past this under load.
    pub len: f32,
    /// Seconds spent attached to this star.
    pub age: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HeistEvent {
    Hooked {
        anchor: Vec2,
        kind: StarKind,
        stretch: f32,
    },
    /// `flow` is the consecutive fling streak (0 for a plain let-go).
    Released {
        flow: u32,
        speed: f32,
        boosted: bool,
        vertical: bool,
    },
    /// Stayed hanging on one star too long; its magic tether popped.
    RopeSnapped { anchor: Vec2 },
    /// Tapped with no star in reach.
    Whiff,
    /// Snatched a present from a sky stream.
    Collected {
        pos: Vec2,
        kind: GiftKind,
        style: u8,
        points: u32,
        mult: u32,
        combo: u32,
    },
    /// Climbed into a brand-new altitude multiplier zone this run.
    ZoneReached {
        pos: Vec2,
        mult: u32,
        name: &'static str,
        bonus: u32,
    },
    /// Faceplanted headfirst into the snowbank!
    StuckInSnow { pos: Vec2 },
    /// Plowed flat by the oncoming North Pole Snowplow!
    RunOver { pos: Vec2 },
}

#[derive(Clone, Debug)]
pub struct HeistSim {
    pub phase: Phase,
    pub world: World,
    pub yeti: Body,
    pub sack: Body,
    pub rope: Option<Rope>,
    pub score: u32,
    pub gifts_collected: u32,
    /// Consecutive well-timed flings.
    pub flow: u32,
    pub best_flow: u32,
    /// Consecutive presents grabbed in a fast stream.
    pub stream_combo: u32,
    stream_timer: f32,
    /// Peak height (m), top speed (m/s), and horizontal distance (m) this run.
    pub max_altitude: f32,
    pub top_speed: f32,
    pub distance: f32,
    pub elapsed: f32,
    /// Highest altitude multiplier zone reached so far (1..=5).
    pub best_zone: u32,
    /// Oncoming snowplow state during `Stuck` and `Over`.
    pub plow_active: bool,
    pub plow_x: f32,
    pub stuck_timer: f32,
    /// Cached target anchor ID for gentle targeting hysteresis.
    current_target: Option<u32>,
    last_anchor: u32,
    last_anchor_timer: f32,
    events: Vec<HeistEvent>,
}

/// Visual radius of the trailing loot sack: puffs up cheerfully as you snag presents,
/// while staying physically featherweight so loot never weighs down your climb.
pub fn sack_visual_radius(collected: u32) -> f32 {
    (0.42 + 0.065 * (collected as f32).sqrt()).min(0.88)
}

/// Fling speed multiplier on a clean upswing release.
pub fn fling_boost(flow: u32, is_boost_star: bool) -> f32 {
    let base = 1.10 + 0.018 * flow.min(8) as f32;
    if is_boost_star { base + 0.11 } else { base }
}

impl HeistSim {
    pub fn new(seed: u64) -> Self {
        let world = World::new(seed);
        let start = Vec2::new(0.0, START_Y + YETI_R);
        let mut sim = Self {
            phase: Phase::Ready,
            world,
            yeti: Body {
                pos: start,
                vel: Vec2::ZERO,
            },
            sack: Body {
                pos: start + Vec2::new(-0.9, -0.2),
                vel: Vec2::ZERO,
            },
            rope: None,
            score: 0,
            gifts_collected: 0,
            flow: 0,
            best_flow: 0,
            stream_combo: 0,
            stream_timer: 0.0,
            max_altitude: start.y,
            top_speed: 0.0,
            distance: 0.0,
            elapsed: 0.0,
            best_zone: 1,
            plow_active: false,
            plow_x: -40.0,
            stuck_timer: 0.0,
            current_target: None,
            last_anchor: 0,
            last_anchor_timer: 0.0,
            events: Vec::new(),
        };
        sim.current_target = sim.compute_target_anchor().map(|a| a.id);
        sim
    }

    pub fn drain_events(&mut self) -> Vec<HeistEvent> {
        std::mem::take(&mut self.events)
    }

    /// How far the rope is stretched past its rest length right now.
    pub fn rope_stretch(&self) -> f32 {
        self.rope
            .map(|r| ((self.yeti.pos - r.anchor).length() - r.len).max(0.0))
            .unwrap_or(0.0)
    }

    /// 0..=1 warning intensity when hanging too long on a single star.
    pub fn rope_snap_warning(&self) -> f32 {
        self.rope
            .map(|r| ((r.age - (STAR_MAX_HOLD - 1.8)) / 1.8).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    /// The star a tap/hold would hook right now: 2D velocity-aware targeting that seamlessly
    /// grabs high stars when climbing steeply and far-forward stars when racing horizontally.
    pub fn target_anchor(&self) -> Option<Anchor> {
        self.compute_target_anchor()
    }

    fn compute_target_anchor(&self) -> Option<Anchor> {
        if self.rope.is_some() || matches!(self.phase, Phase::Stuck | Phase::Over) {
            return None;
        }
        let p = self.yeti.pos;
        let v = self.yeti.vel;
        // 2D short lookahead: judge the swing from where momentum is carrying the yeti.
        let pred = p + Vec2::new(v.x.clamp(-6.0, 34.0), v.y.clamp(-14.0, 26.0)) * 0.16;

        // Detect whether the player is climbing steeply vs. racing horizontally.
        let climbing = v.y > 5.5 && v.y > v.x * 0.65;
        let ideal_dx = if climbing {
            (4.2 + v.x.clamp(0.0, 20.0) * 0.14).clamp(2.5, 10.5)
        } else {
            (7.5 + v.x.clamp(0.0, 34.0) * 0.16).clamp(7.0, 13.5)
        };
        let ideal_dy = if climbing { 10.5 } else { 8.8 };

        let score = |a: &Anchor| {
            let rel = a.pos - pred;
            let raw_dx = a.pos.x - p.x;
            let raw_dy = a.pos.y - p.y;

            let horiz = if raw_dx >= -1.5 {
                -(rel.x - ideal_dx).abs()
            } else {
                // Stars behind are a recovery fallback so you can save a stall.
                raw_dx * 2.4 - ideal_dx - 5.0
            };

            let vert = -(rel.y - ideal_dy).abs() * 0.72;
            // Gently prefer stars above the yeti rather than at eye-level.
            let below_pen = if raw_dy < 1.5 { (1.5 - raw_dy) * 3.0 } else { 0.0 };
            // Slight reward for higher stars when climbing & for Boost Comet Stars.
            let climb_bonus = if climbing && raw_dy > 4.0 {
                (raw_dy - 4.0).min(10.0) * 0.22
            } else {
                0.0
            };
            let boost_bonus = if a.kind == StarKind::Boost { 0.9 } else { 0.0 };
            let sticky_bonus = if self.current_target == Some(a.id) {
                1.1
            } else {
                0.0
            };

            horiz + vert - below_pen + climb_bonus + boost_bonus + sticky_bonus
        };

        let pick = |min_dy: f32| {
            self.world
                .anchors
                .iter()
                .filter(|a| {
                    let d = a.pos - p;
                    d.y >= min_dy
                        && d.length() <= MAX_REACH
                        && !(a.id == self.last_anchor && self.last_anchor_timer > 0.0)
                })
                .max_by(|a, b| score(a).total_cmp(&score(b)))
                .copied()
        };

        // First look for stars comfortably above/ahead; fall back to level stars if desperate.
        pick(-1.0).or_else(|| pick(-4.5))
    }

    /// Hook the targeted star if currently airborne/ready. Returns true if hooked.
    pub fn hook(&mut self) -> bool {
        if self.rope.is_some() || matches!(self.phase, Phase::Stuck | Phase::Over) {
            return false;
        }
        let Some(a) = self.target_anchor() else {
            self.events.push(HeistEvent::Whiff);
            return false;
        };
        let dist = a.pos.distance(self.yeti.pos);
        let rest_max = if a.kind == StarKind::Boost {
            ROPE_REST_MAX - 1.2
        } else {
            ROPE_REST_MAX
        };
        let len = (dist * ROPE_PRELOAD).clamp(ROPE_MIN, rest_max);
        self.rope = Some(Rope {
            anchor_id: a.id,
            anchor: a.pos,
            kind: a.kind,
            len,
            age: 0.0,
        });
        // Opening leap off the snowy peak (or from near-standstill) gives instant energy!
        if self.phase == Phase::Ready {
            self.yeti.vel = Vec2::new(8.5, 4.5);
            self.sack.vel = self.yeti.vel;
            self.phase = Phase::Playing;
        } else if self.yeti.vel.length() < 3.0 {
            self.yeti.vel += (a.pos - self.yeti.pos).normalize_or_zero() * 6.5;
        }
        self.events.push(HeistEvent::Hooked {
            anchor: a.pos,
            kind: a.kind,
            stretch: (dist - len).max(0.0),
        });
        true
    }

    /// Let go of the rope if currently hooked, applying a momentum fling boost on an upswing.
    pub fn release(&mut self) -> bool {
        let Some(rope) = self.rope.take() else {
            return false;
        };
        self.last_anchor = rope.anchor_id;
        self.last_anchor_timer = 0.30;

        let v = self.yeti.vel;
        let speed = v.length();
        let sin_angle = if speed > 1e-4 { v.y / speed } else { 0.0 };
        let is_boost = rope.kind == StarKind::Boost;
        // Both forward arcs AND steep vertical launches count as flings!
        let fling = speed >= FLING_MIN_SPEED && sin_angle >= 0.20 && v.x > -3.5;
        let vertical = sin_angle >= 0.72;

        if fling {
            self.flow += 1;
            self.best_flow = self.best_flow.max(self.flow);
            let boost = fling_boost(self.flow, is_boost);
            let new_speed = (speed * boost).min(MAX_SPEED);
            let scale = new_speed / speed.max(1e-4);
            self.yeti.vel *= scale;
            self.sack.vel *= scale;
            let mult = altitude_multiplier(self.yeti.pos.y);
            self.score += 10 * self.flow.min(10) * mult;
        } else {
            self.flow = 0;
        }

        self.events.push(HeistEvent::Released {
            flow: self.flow,
            speed: self.yeti.vel.length(),
            boosted: is_boost && fling,
            vertical,
        });
        true
    }

    /// Toggle button: hook the targeted star if free, or let go if currently swinging.
    pub fn tap(&mut self) {
        match self.phase {
            Phase::Stuck | Phase::Over => {}
            Phase::Ready | Phase::Playing => {
                if self.rope.is_some() {
                    self.release();
                } else {
                    self.hook();
                }
            }
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.phase == Phase::Ready {
            self.current_target = self.compute_target_anchor().map(|a| a.id);
            return;
        }
        self.elapsed += dt;
        self.last_anchor_timer = (self.last_anchor_timer - dt).max(0.0);
        if self.stream_timer > 0.0 {
            self.stream_timer = (self.stream_timer - dt).max(0.0);
            if self.stream_timer <= 0.0 {
                self.stream_combo = 0;
            }
        }

        match self.phase {
            Phase::Ready => {}
            Phase::Playing => {
                let h = dt / SUBSTEPS as f32;
                for _ in 0..SUBSTEPS {
                    self.substep_playing(h);
                    if self.phase != Phase::Playing {
                        break;
                    }
                }
                if self.phase == Phase::Playing {
                    self.distance = self.distance.max(self.yeti.pos.x);
                    self.max_altitude = self.max_altitude.max(self.yeti.pos.y);
                    self.top_speed = self.top_speed.max(self.yeti.vel.length());
                    self.check_altitude_zone();
                    self.collect_gifts();
                    self.world
                        .extend(self.yeti.pos.x + 85.0, self.max_altitude.max(self.yeti.pos.y));
                    let prune_x = (self.yeti.pos.x - 95.0).max(self.distance - 150.0);
                    self.world.prune(prune_x);
                    self.current_target = self.compute_target_anchor().map(|a| a.id);
                }
            }
            Phase::Stuck => {
                self.stuck_timer += dt;
                self.plow_x += PLOW_SPEED * dt;
                if self.plow_x >= self.yeti.pos.x - 2.1 {
                    self.phase = Phase::Over;
                    // Popped comical cartoon-style out of the snowbank as the plow blasts through!
                    self.yeti.pos.y = SNOW_Y + YETI_R;
                    self.yeti.vel = Vec2::new(15.0, 10.5);
                    self.sack.vel = Vec2::new(10.0, 12.5);
                    self.events.push(HeistEvent::RunOver { pos: self.yeti.pos });
                }
            }
            Phase::Over => {
                self.stuck_timer += dt;
                if self.plow_active {
                    self.plow_x += PLOW_SPEED * dt;
                }
                // Let the bonked yeti & sack tumble and settle comically in the snow.
                let h = dt / SUBSTEPS as f32;
                for _ in 0..SUBSTEPS {
                    self.substep_over(h);
                }
            }
        }
    }

    fn substep_playing(&mut self, h: f32) {
        let gravity = Vec2::new(0.0, -GRAVITY);
        let mut accel = gravity;
        let mut snapped: Option<Vec2> = None;

        if let Some(rope) = &mut self.rope {
            rope.age += h;
            if rope.age >= STAR_MAX_HOLD {
                snapped = Some(rope.anchor);
            } else {
                let d = self.yeti.pos - rope.anchor;
                let dist = d.length();
                let stretch = (dist - rope.len).max(0.0);
                let boost_mult = if rope.kind == StarKind::Boost { 1.35 } else { 1.0 };

                // Continuous reel-in pumps energy into the swing.
                rope.len = (rope.len - (1.15 * boost_mult) * (1.0 + SQUEEZE * stretch) * h)
                    .max(ROPE_MIN);
                // Winch eliminates slack instantaneously.
                if dist < rope.len {
                    rope.len = (rope.len - WINCH_SPEED * h).max(dist).max(ROPE_MIN);
                }
                if dist > ROPE_MIN && dist > 1e-4 {
                    let n = d / dist;
                    let spring =
                        ROPE_K * boost_mult * (dist - rope.len) + ROPE_C * self.yeti.vel.dot(n);
                    let pull = spring.max(WINCH_PULL * boost_mult);
                    accel -= n * (pull / YETI_MASS);

                    // Tangential swing pump: actively builds speed & upward arc while swinging!
                    let t_ccw = Vec2::new(-n.y, n.x);
                    let tang_v = self.yeti.vel.dot(t_ccw);
                    if n.y < 0.45 && tang_v > -1.0 {
                        let speed_fade = (1.0 - (tang_v / 38.0).clamp(0.0, 0.85)).max(0.15);
                        accel += t_ccw * (PUMP_ACCEL * boost_mult * speed_fade);
                    }
                }
            }
        }

        if let Some(anchor) = snapped {
            if let Some(r) = self.rope.take() {
                self.last_anchor = r.anchor_id;
                self.last_anchor_timer = 0.65;
            }
            self.flow = 0;
            self.events.push(HeistEvent::RopeSnapped { anchor });
        }

        let speed = self.yeti.vel.length();
        accel -= self.yeti.vel * (speed * AIR_DRAG);
        self.yeti.vel += accel * h;
        let new_speed = self.yeti.vel.length();
        if new_speed > MAX_SPEED {
            self.yeti.vel *= MAX_SPEED / new_speed;
        }

        self.sack.vel += gravity * h;
        let drag = 1.0 - 0.025 * h;
        self.yeti.vel *= drag;
        self.sack.vel *= drag;

        let mut yp = self.yeti.pos + self.yeti.vel * h;
        let mut sp = self.sack.pos + self.sack.vel * h;

        // Featherweight slapstick sack link: whips cheerfully behind without dragging you down.
        let d = sp - yp;
        let dist = d.length();
        let link = 1.15;
        if dist > link && dist > 1e-4 {
            let n = d / dist;
            let c = dist - link;
            // Mostly pull the sack so the yeti's flight arc stays silky smooth.
            yp += n * (c * 0.05);
            sp -= n * (c * 0.95);
        }
        self.yeti.vel = (yp - self.yeti.pos) / h;
        self.sack.vel = (sp - self.sack.pos) / h;
        self.yeti.pos = yp;
        self.sack.pos = sp;

        // Fail condition: miss the stars and plummet into the snowbank!
        if self.yeti.pos.y <= SNOW_Y + YETI_R {
            self.phase = Phase::Stuck;
            self.rope = None;
            self.flow = 0;
            self.yeti.pos.y = SNOW_Y;
            self.yeti.vel = Vec2::ZERO;
            self.sack.pos = Vec2::new(self.yeti.pos.x - 1.15, SNOW_Y + 0.45);
            self.sack.vel = Vec2::ZERO;
            self.stuck_timer = 0.0;
            self.plow_active = true;
            self.plow_x = self.yeti.pos.x - 28.0;
            self.events.push(HeistEvent::StuckInSnow { pos: self.yeti.pos });
        }
    }

    fn substep_over(&mut self, h: f32) {
        let g = Vec2::new(0.0, -GRAVITY);
        self.yeti.vel += g * h;
        self.sack.vel += g * h;
        self.yeti.pos += self.yeti.vel * h;
        self.sack.pos += self.sack.vel * h;

        for (body, r) in [(&mut self.yeti, YETI_R), (&mut self.sack, 0.45)] {
            if body.pos.y < SNOW_Y + r {
                body.pos.y = SNOW_Y + r;
                if body.vel.y < 0.0 {
                    body.vel.y = -body.vel.y * 0.28;
                }
                body.vel.x *= (1.0 - 5.5 * h).max(0.0);
            }
        }
    }

    fn check_altitude_zone(&mut self) {
        let mult = altitude_multiplier(self.yeti.pos.y);
        if mult > self.best_zone {
            self.best_zone = mult;
            let bonus = 50 * mult;
            self.score += bonus;
            self.events.push(HeistEvent::ZoneReached {
                pos: self.yeti.pos,
                mult,
                name: altitude_zone_name(self.yeti.pos.y),
                bonus,
            });
        }
    }

    fn collect_gifts(&mut self) {
        let yeti = self.yeti.pos;
        let sack = self.sack.pos;
        let sack_r = sack_visual_radius(self.gifts_collected);
        let mut taken = Vec::new();
        self.world.gifts.retain(|g| {
            let r = g.kind.radius();
            let hit =
                g.pos.distance(yeti) < GRAB_REACH + r || g.pos.distance(sack) < sack_r + r + 0.35;
            if hit {
                taken.push(*g);
            }
            !hit
        });
        for g in taken {
            self.gifts_collected += 1;
            self.stream_combo += 1;
            self.stream_timer = 1.25;
            let mult = altitude_multiplier(g.pos.y);
            let streak_bonus = 5 * self.stream_combo.saturating_sub(1).min(12);
            let points = g.kind.value() * mult + streak_bonus;
            self.score += points;

            // Present streams gently fuel your flight speed instead of weighing you down!
            let spd = self.yeti.vel.length();
            if spd > 6.0 && spd < 46.0 {
                let kick = 1.028;
                self.yeti.vel *= kick;
                self.sack.vel *= kick;
            }

            self.events.push(HeistEvent::Collected {
                pos: g.pos,
                kind: g.kind,
                style: g.style,
                points,
                mult,
                combo: self.stream_combo,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    /// Autopilot that swings forward and releases on high upswings to climb & build speed.
    fn bot_wants_tap(sim: &HeistSim, release_sin: f32, hook_vy_max: f32) -> bool {
        match sim.rope {
            Some(r) => {
                let v = sim.yeti.vel;
                let spd = v.length();
                let d = sim.yeti.pos - r.anchor;
                (spd > 9.0 && v.y / spd >= release_sin && d.x > 0.0)
                    || (d.x > 1.0 && v.x < 0.5)
            }
            None => match sim.target_anchor() {
                Some(a) => {
                    let d = a.pos - sim.yeti.pos;
                    sim.phase == Phase::Ready
                        || (sim.yeti.vel.y < hook_vy_max && d.x < 11.0 && d.y > 1.5)
                        || (sim.yeti.pos.y < 11.5 && d.y > 2.0)
                }
                None => false,
            },
        }
    }

    fn run_bot(seed: u64, secs: f32, release_sin: f32, hook_vy_max: f32) -> HeistSim {
        let mut sim = HeistSim::new(seed);
        for _ in 0..(secs / DT) as usize {
            if bot_wants_tap(&sim, release_sin, hook_vy_max) {
                sim.tap();
            }
            sim.step(DT);
            if matches!(sim.phase, Phase::Stuck | Phase::Over) {
                break;
            }
        }
        sim
    }

    #[test]
    fn waits_on_peak_until_first_tap_then_hooks_star() {
        let mut sim = HeistSim::new(1);
        let start = sim.yeti.pos;
        for _ in 0..120 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.yeti.pos, start);
        assert!(sim.target_anchor().is_some(), "first star must be in reach");
        sim.tap();
        assert_eq!(sim.phase, Phase::Playing);
        assert!(sim.rope.is_some());
    }

    #[test]
    fn winch_keeps_rope_taut_and_pump_builds_speed() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        let mut max_speed: f32 = 0.0;
        let mut max_slack: f32 = 0.0;
        for _ in 0..180 {
            sim.step(DT);
            max_speed = max_speed.max(sim.yeti.vel.length());
            if let Some(r) = sim.rope {
                let dist = sim.yeti.pos.distance(r.anchor);
                if dist > ROPE_MIN {
                    max_slack = max_slack.max(r.len - dist);
                }
            }
        }
        assert!(max_slack < 0.12, "rope went slack by {max_slack}");
        assert!(max_speed > 14.0, "swing should build brisk speed: {max_speed}");
    }

    #[test]
    fn both_horizontal_and_steep_vertical_releases_trigger_fling() {
        let test_release = |vel: Vec2, kind: StarKind| {
            let mut sim = HeistSim::new(1);
            sim.phase = Phase::Playing;
            sim.rope = Some(Rope {
                anchor_id: 99,
                anchor: sim.yeti.pos + Vec2::new(-1.0, 6.0),
                kind,
                len: 6.0,
                age: 0.5,
            });
            sim.yeti.vel = vel;
            sim.release();
            (sim.flow, sim.yeti.vel.length(), sim.drain_events())
        };
        // Forward arc fling
        let (flow, spd, evs) = test_release(Vec2::new(14.0, 10.0), StarKind::Normal);
        assert_eq!(flow, 1);
        assert!(spd > Vec2::new(14.0, 10.0).length() * 1.08);
        assert!(matches!(
            evs[0],
            HeistEvent::Released {
                flow: 1,
                vertical: false,
                ..
            }
        ));

        // Steep vertical sky-launch fling off a Boost Star!
        let (flow, spd, evs) = test_release(Vec2::new(2.0, 18.0), StarKind::Boost);
        assert_eq!(flow, 1);
        assert!(spd > Vec2::new(2.0, 18.0).length() * 1.18);
        assert!(matches!(
            evs[0],
            HeistEvent::Released {
                flow: 1,
                boosted: true,
                vertical: true,
                ..
            }
        ));
    }

    #[test]
    fn targeting_picks_higher_star_when_climbing_steeply() {
        let mut sim = HeistSim::new(1);
        sim.phase = Phase::Playing;
        sim.yeti.pos = Vec2::new(40.0, 22.0);
        sim.yeti.vel = Vec2::new(6.0, 18.0);
        sim.world.anchors = vec![
            Anchor {
                id: 1,
                pos: Vec2::new(48.0, 24.0),
                kind: StarKind::Normal,
            },
            Anchor {
                id: 2,
                pos: Vec2::new(46.0, 35.0),
                kind: StarKind::Boost,
            },
        ];
        assert_eq!(sim.target_anchor().map(|a| a.id), Some(2));
    }

    #[test]
    fn missing_stars_sticks_in_snow_then_gets_run_over_by_snowplow() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        sim.step(DT);
        sim.release();
        sim.world.anchors.clear();

        let mut saw_stuck = false;
        let mut saw_run_over = false;
        for _ in 0..800 {
            sim.step(DT);
            for ev in sim.drain_events() {
                if matches!(ev, HeistEvent::StuckInSnow { .. }) {
                    saw_stuck = true;
                    assert_eq!(sim.phase, Phase::Stuck);
                    assert!(sim.plow_active);
                    assert!(sim.plow_x < sim.yeti.pos.x - 10.0);
                }
                if matches!(ev, HeistEvent::RunOver { .. }) {
                    saw_run_over = true;
                    assert_eq!(sim.phase, Phase::Over);
                }
            }
            if saw_run_over {
                break;
            }
        }
        assert!(saw_stuck, "yeti must stick into the snowbank first");
        assert!(saw_run_over, "snowplow must barrel in and run over the stuck yeti");
    }

    #[test]
    fn hanging_forever_on_one_star_eventually_snaps() {
        let mut sim = HeistSim::new(1);
        sim.tap();
        let mut snapped = false;
        for _ in 0..((STAR_MAX_HOLD + 1.0) / DT) as usize {
            sim.step(DT);
            if sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, HeistEvent::RopeSnapped { .. }))
            {
                snapped = true;
                break;
            }
        }
        assert!(snapped, "hanging indefinitely on one star should snap the tether");
        assert!(sim.rope.is_none());
    }

    #[test]
    fn high_presents_score_higher_and_fuel_momentum() {
        let mut sim = HeistSim::new(1);
        sim.phase = Phase::Playing;
        sim.yeti.pos = Vec2::new(50.0, 75.0);
        sim.yeti.vel = Vec2::new(18.0, 4.0);
        sim.sack.pos = sim.yeti.pos - Vec2::X;
        sim.world.gifts.clear();
        sim.world.gifts.push(crate::world::Gift {
            id: 500,
            pos: sim.yeti.pos,
            kind: GiftKind::Big,
            style: 0,
            stream_id: 1,
        });
        let spd0 = sim.yeti.vel.length();
        sim.step(DT);
        assert_eq!(sim.gifts_collected, 1);
        // Aurora altitude (75m) gives 4x multiplier on Big (80) = 320 + zone bonus!
        assert!(sim.score >= 320, "expected aurora multiplier score: {}", sim.score);
        assert!(
            sim.yeti.vel.length() > spd0,
            "stream presents should lightly fuel speed rather than drag"
        );
    }

    #[test]
    fn autopilot_builds_speed_climbs_high_and_grabs_presents() {
        let mut total_dist = 0.0;
        let mut total_alt = 0.0;
        let mut total_spd = 0.0;
        let mut total_gifts = 0u32;
        for seed in 1..=12 {
            let sim = run_bot(seed, 45.0, 0.45, 2.0);
            total_dist += sim.distance;
            total_alt += sim.max_altitude;
            total_spd += sim.top_speed;
            total_gifts += sim.gifts_collected;
        }
        let avg_dist = total_dist / 12.0;
        let avg_alt = total_alt / 12.0;
        let avg_spd = total_spd / 12.0;
        let avg_gifts = total_gifts as f32 / 12.0;
        assert!(avg_dist > 180.0, "avg dist {avg_dist}");
        assert!(avg_alt > 34.0, "bot should reach upper tiers: avg max alt {avg_alt}");
        assert!(avg_spd > 24.0, "bot should build exciting speed: avg top speed {avg_spd}");
        assert!(avg_gifts >= 3.0, "bot should surf through presents: avg gifts {avg_gifts}");
    }

    #[test]
    #[ignore = "tuning aid: cargo test -p yeti-heist tuning_sky -- --ignored --nocapture"]
    fn tuning_sky() {
        for (rs, hvy) in [(0.35, 1.0), (0.48, 2.0), (0.62, 4.0), (0.72, 6.0)] {
            let (mut dist, mut alt, mut spd, mut gifts, mut score, mut flow, mut alive) =
                (0.0, 0.0, 0.0, 0u32, 0u32, 0u32, 0u32);
            for seed in 1..=12 {
                let sim = run_bot(seed, 45.0, rs, hvy);
                dist += sim.distance;
                alt += sim.max_altitude;
                spd += sim.top_speed;
                gifts += sim.gifts_collected;
                score += sim.score;
                flow += sim.best_flow;
                if sim.phase == Phase::Playing {
                    alive += 1;
                }
            }
            println!(
                "rs={rs:.2} hvy={hvy:.1}: dist={:.0}m alt={:.1}m top={:.1}m/s gifts={:.1} score={:.0} flow={:.1} alive={alive}/12",
                dist / 12.0,
                alt / 12.0,
                spd / 12.0,
                gifts as f32 / 12.0,
                score as f32 / 12.0,
                flow as f32 / 12.0,
            );
        }
    }
}
