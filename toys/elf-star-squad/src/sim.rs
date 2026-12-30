//! Pure-Rust simulation for Elf Star Squad.
//!
//! Hero elves parachute off a sweeping balloon onto each other's shoulders. The tower is a
//! single inverted pendulum pivoting at the anchor elf's boots: gravity pulls it toward its
//! (possibly lopsided) centre of mass while the elves below push back with a balancing torque
//! that is only so strong. Stack too far to one side, or let the gusts catch a tall tower, and
//! the correction saturates — the whole squad topples into the snow.

use engine::sim::Rng;
use glam::Vec2;

use crate::levels::{LevelId, LevelSpec};

/// Vertical distance between the boots of one stacked elf and the next.
pub const PITCH: f32 = 1.0;
/// Height of the balloon elf's boots above the top of the tower.
pub const DROP_HEIGHT: f32 = 3.0;
pub const GRAVITY: f32 = 16.0;
/// Fraction of the balloon's sideways speed a dropped elf keeps.
pub const INHERIT: f32 = 0.35;
/// Sideways acceleration of a falling elf per unit of wind.
pub const WIND_DRIFT: f32 = 0.5;
/// Landing this close to the centre of the shoulders below is a Perfect.
pub const PERFECT_WINDOW: f32 = 0.14;
/// Outside the catch window but within this margin the elf bonks off a shoulder.
pub const BONK_MARGIN: f32 = 0.3;
pub const START_LIVES: u32 = 3;
pub const MAX_COMBO: u32 = 8;

/// Pendulum gravity (tuned for a lively but readable sway).
const TOWER_G: f32 = 9.0;
/// Lean (rad) of the centre of mass past which a very tall tower can no longer be held.
/// Short towers are sturdier: see [`crit_lean`].
const CRIT_LEAN: f32 = 0.26;
/// Lean (rad) at which the tower is declared toppled.
const TOPPLE_ANGLE: f32 = 0.5;
const DAMPING_RATIO: f32 = 0.22;
const LAND_IMPULSE: f32 = 1.5;
const BONK_IMPULSE: f32 = 2.6;
const WIND_TORQUE: f32 = 0.2;
const RELOAD_TIME: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElfKind {
    Regular,
    /// Wide, heavy and easy to land on.
    Baker,
    /// Small, light and a narrow target.
    Apprentice,
}

impl ElfKind {
    pub fn mass(self) -> f32 {
        match self {
            ElfKind::Regular => 1.0,
            ElfKind::Baker => 1.7,
            ElfKind::Apprentice => 0.6,
        }
    }

    /// Relative shoulder width (also the visual X scale).
    pub fn width(self) -> f32 {
        match self {
            ElfKind::Regular => 1.0,
            ElfKind::Baker => 1.4,
            ElfKind::Apprentice => 0.75,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ElfKind::Regular => "Elf",
            ElfKind::Baker => "Baker",
            ElfKind::Apprentice => "Apprentice",
        }
    }
}

/// Half-width of the shoulders an elf of `kind` offers to the next recruit.
pub fn catch_half_width(kind: ElfKind) -> f32 {
    0.34 + 0.22 * kind.width()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recruit {
    pub kind: ElfKind,
    pub style: u8,
    /// The Star Bearer: the final elf, carrying the treetop star.
    pub star: bool,
}

impl Recruit {
    pub fn recruit_label(&self) -> &'static str {
        self.kind.label()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StackedElf {
    /// Horizontal position of the elf in the tower's own (un-leaned) frame.
    pub offset: f32,
    pub recruit: Recruit,
    /// Seconds since this elf landed (drives the squash-and-cheer animation).
    pub land_age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallerState {
    /// Parachuting toward the tower; can still be caught.
    Live,
    /// Missed, bonked off, or thrown from a collapsing tower.
    Tumbling,
    /// Planted in the snow.
    Stuck,
}

#[derive(Clone, Copy, Debug)]
pub struct Faller {
    /// Position of the elf's boots.
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub spin: f32,
    pub recruit: Recruit,
    pub state: FallerState,
    /// Seconds spent stuck in the snow.
    pub stuck_age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Stacking,
    Collapsing,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Perfect,
    Good,
    Bonk,
    Miss,
}

#[derive(Clone, Copy, Debug)]
pub enum SquadEvent {
    Dropped,
    Landed {
        pos: Vec2,
        perfect: bool,
        points: u32,
        combo: u32,
        height: usize,
    },
    Bonk {
        pos: Vec2,
    },
    Missed {
        pos: Vec2,
        lives_left: u32,
    },
    Plop {
        pos: Vec2,
    },
    /// The tower just swayed into the danger zone.
    Teeter,
    Toppled,
    StarPlaced {
        pos: Vec2,
    },
    Finished {
        won: bool,
        stars: u8,
        bonus: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct DropPreview {
    /// Where the balloon elf's boots would end up if dropped right now.
    pub land: Vec2,
    /// Signed distance from the centre of the shoulders below at touchdown height.
    pub dx: f32,
    pub outcome: Landing,
}

#[derive(Clone, Debug)]
pub struct SquadSim {
    pub level: LevelId,
    pub spec: LevelSpec,
    pub phase: Phase,
    pub won: bool,
    pub elapsed: f32,

    pub tower: Vec<StackedElf>,
    /// Lean of the whole tower (rad); positive leans the top toward +X.
    pub lean: f32,
    pub lean_vel: f32,

    pub sweep_phase: f32,
    pub carrier_y: f32,
    pub next: Recruit,
    reload: f32,

    pub fallers: Vec<Faller>,
    pub lives: u32,
    pub score: u32,
    pub combo: u32,
    pub best_combo: u32,
    pub perfects: u32,
    pub misses: u32,
    pub stars: u8,

    pending_end: Option<bool>,
    end_timer: f32,
    teetering: bool,
    rng: Rng,
    events: Vec<SquadEvent>,
}

fn rotate(local: Vec2, lean: f32) -> Vec2 {
    let (s, c) = lean.sin_cos();
    Vec2::new(local.x * c + local.y * s, -local.x * s + local.y * c)
}

fn unrotate(world: Vec2, lean: f32) -> Vec2 {
    let (s, c) = lean.sin_cos();
    Vec2::new(world.x * c - world.y * s, world.x * s + world.y * c)
}

/// How far the centre of mass of an `n`-elf tower may lean before the squad loses it.
fn crit_lean(n: usize) -> f32 {
    CRIT_LEAN + 1.2 / n.max(1) as f32
}

pub fn classify(dx: f32, top: ElfKind) -> Landing {
    let catch = catch_half_width(top);
    let a = dx.abs();
    if a <= PERFECT_WINDOW {
        Landing::Perfect
    } else if a <= catch {
        Landing::Good
    } else if a <= catch + BONK_MARGIN {
        Landing::Bonk
    } else {
        Landing::Miss
    }
}

impl SquadSim {
    pub fn new(level: LevelId) -> Self {
        let spec = level.spec();
        let mut sim = Self {
            level,
            spec,
            phase: Phase::Stacking,
            won: false,
            elapsed: 0.0,
            tower: vec![StackedElf {
                offset: 0.0,
                recruit: Recruit {
                    kind: ElfKind::Baker,
                    style: 0,
                    star: false,
                },
                land_age: 10.0,
            }],
            lean: 0.0,
            lean_vel: 0.0,
            sweep_phase: -1.2,
            carrier_y: PITCH + DROP_HEIGHT,
            next: Recruit {
                kind: ElfKind::Regular,
                style: 1,
                star: false,
            },
            reload: 0.4,
            fallers: Vec::new(),
            lives: START_LIVES,
            score: 0,
            combo: 0,
            best_combo: 0,
            perfects: 0,
            misses: 0,
            stars: 0,
            pending_end: None,
            end_timer: 0.0,
            teetering: false,
            rng: Rng::new(0x5EED_E1F5 + level as u64 * 7919),
            events: Vec::new(),
        };
        sim.next = sim.roll_recruit();
        sim
    }

    pub fn drain_events(&mut self) -> Vec<SquadEvent> {
        std::mem::take(&mut self.events)
    }

    fn roll_recruit(&mut self) -> Recruit {
        let style = (self.rng.next_u64() % 4) as u8;
        let odd = self.rng.next_f32() < self.spec.odd_elf_chance;
        let baker = self.rng.next_f32() < 0.5;
        if self.tower.len() + 1 >= self.spec.tower_height {
            return Recruit {
                kind: ElfKind::Regular,
                style,
                star: true,
            };
        }
        let kind = match (odd, baker) {
            (false, _) => ElfKind::Regular,
            (true, true) => ElfKind::Baker,
            (true, false) => ElfKind::Apprentice,
        };
        Recruit {
            kind,
            style,
            star: false,
        }
    }

    /// Elves still needed to finish the tower.
    pub fn remaining(&self) -> usize {
        self.spec.tower_height.saturating_sub(self.tower.len())
    }

    /// Gust strength right now; positive blows toward +X.
    pub fn wind(&self) -> f32 {
        let t = self.elapsed;
        let ramp = (t / 3.0).min(1.0);
        self.spec.wind * ramp * (0.6 * (0.37 * t + 1.3).sin() + 0.4 * (0.91 * t + 0.4).sin())
    }

    fn sweep_rate(&self) -> f32 {
        self.spec.sweep_rate + self.spec.sweep_rate_per_elf * self.tower.len() as f32
    }

    pub fn carrier_x(&self) -> f32 {
        self.spec.sweep_amp * self.sweep_phase.sin()
    }

    pub fn carrier_vx(&self) -> f32 {
        self.spec.sweep_amp * self.sweep_phase.cos() * self.sweep_rate()
    }

    /// Whether a recruit is hanging under the balloon, ready to jump.
    pub fn recruit_ready(&self) -> bool {
        self.phase == Phase::Stacking
            && self.pending_end.is_none()
            && self.reload <= 0.0
            && !self.fallers.iter().any(|f| f.state == FallerState::Live)
    }

    /// World position of the boots of stacked elf `i`.
    pub fn elf_world(&self, i: usize) -> Vec2 {
        rotate(Vec2::new(self.tower[i].offset, i as f32 * PITCH), self.lean)
    }

    /// World position of the shoulders the next recruit has to land on.
    pub fn top_world(&self) -> Vec2 {
        rotate(self.top_local(), self.lean)
    }

    fn top_local(&self) -> Vec2 {
        let top = self.tower.last().map(|e| e.offset).unwrap_or(0.0);
        Vec2::new(top, self.tower.len() as f32 * PITCH)
    }

    fn top_kind(&self) -> ElfKind {
        self.tower.last().map(|e| e.recruit.kind).unwrap_or(ElfKind::Baker)
    }

    /// Total mass and centre of mass of the tower in its own frame.
    fn mass_and_com(&self) -> (f32, Vec2) {
        let mut m = 0.0;
        let mut com = Vec2::ZERO;
        for (i, e) in self.tower.iter().enumerate() {
            let em = e.recruit.kind.mass();
            m += em;
            com += Vec2::new(e.offset, (i as f32 + 0.5) * PITCH) * em;
        }
        if m > 0.0 {
            com /= m;
        }
        (m, com)
    }

    /// 0 = rock steady, 1 = at the very limit of what the elves below can hold.
    pub fn danger(&self) -> f32 {
        let (_, com) = self.mass_and_com();
        let tilt = self.lean + com.x.atan2(com.y.max(0.1));
        (tilt.sin().abs() / crit_lean(self.tower.len()).sin()).min(1.5)
    }

    pub fn drop_elf(&mut self) -> bool {
        if !self.recruit_ready() {
            return false;
        }
        self.fallers.push(Faller {
            pos: Vec2::new(self.carrier_x(), self.carrier_y),
            vel: Vec2::new(self.carrier_vx() * INHERIT, 0.0),
            angle: 0.0,
            spin: 0.0,
            recruit: self.next,
            state: FallerState::Live,
            stuck_age: 0.0,
        });
        self.reload = RELOAD_TIME;
        self.events.push(SquadEvent::Dropped);
        true
    }

    /// Where the balloon elf would land if dropped this instant (tower frozen mid-sway).
    pub fn predict_drop(&self) -> DropPreview {
        let mut pos = Vec2::new(self.carrier_x(), self.carrier_y);
        let mut vel = Vec2::new(self.carrier_vx() * INHERIT, 0.0);
        let wind = self.wind();
        let top = self.top_local();
        let dt = 1.0 / 120.0;
        for _ in 0..600 {
            vel.x += wind * WIND_DRIFT * dt;
            vel.y -= GRAVITY * dt;
            pos += vel * dt;
            let local = unrotate(pos, self.lean);
            if local.y <= top.y {
                let dx = local.x - top.x;
                let outcome = classify(dx, self.top_kind());
                if matches!(outcome, Landing::Perfect | Landing::Good) {
                    return DropPreview { land: pos, dx, outcome };
                }
                // Keep falling to the snow so the marker shows where the elf ends up.
                let t_ground = (pos.y / (-vel.y).max(0.1)).max(0.0);
                let land = Vec2::new(pos.x + vel.x * t_ground * 0.6, 0.0);
                return DropPreview { land, dx, outcome };
            }
        }
        DropPreview {
            land: pos,
            dx: f32::MAX,
            outcome: Landing::Miss,
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        for e in &mut self.tower {
            e.land_age += dt;
        }

        if self.phase == Phase::Stacking {
            self.sweep_phase += self.sweep_rate() * dt;
            if self.reload > 0.0 && !self.fallers.iter().any(|f| f.state == FallerState::Live) {
                self.reload -= dt;
            }
        }
        let target_y = self.tower.len() as f32 * PITCH + DROP_HEIGHT;
        self.carrier_y += (target_y - self.carrier_y) * (1.0 - (-4.0 * dt).exp());

        if self.phase != Phase::Collapsing {
            self.step_tower(dt);
        }
        self.step_fallers(dt);

        if let Some(won) = self.pending_end {
            self.end_timer += dt;
            let settled = self.fallers.iter().all(|f| f.state == FallerState::Stuck);
            if (settled && self.end_timer > 0.6) || self.end_timer > 5.0 {
                self.finish(won);
            }
        }
    }

    fn step_tower(&mut self, dt: f32) {
        if self.tower.is_empty() {
            return;
        }
        let (_, com) = self.mass_and_com();
        let l = com.y.max(0.5 * PITCH);
        let g_l = TOWER_G / l;
        let phi = com.x.atan2(l);
        let kp = 2.4 * g_l + 3.0;
        let mut kd = 2.0 * DAMPING_RATIO * (kp - g_l).sqrt();
        let mut limit = g_l * crit_lean(self.tower.len()).sin() + 0.05;
        let mut wind = self.wind() * WIND_TORQUE * (self.tower.len() as f32 / (self.tower.len() as f32 + 6.0));
        if self.won {
            // Mission accomplished: the squad locks arms and holds on tight.
            kd *= 4.0;
            limit = f32::MAX;
            wind = 0.0;
        }
        let balance = (-kp * self.lean - kd * self.lean_vel).clamp(-limit, limit);
        let accel = g_l * (self.lean + phi).sin() + balance + wind;
        self.lean_vel += accel * dt;
        self.lean += self.lean_vel * dt;

        if self.won {
            return;
        }
        if self.phase == Phase::Stacking && self.pending_end.is_none() {
            let danger = self.danger();
            if danger > 0.72 && !self.teetering {
                self.teetering = true;
                self.events.push(SquadEvent::Teeter);
            } else if danger < 0.45 {
                self.teetering = false;
            }
        }
        // A mission lost to misses leaves the tower standing, but it can still overbalance.
        if self.lean.abs() > TOPPLE_ANGLE {
            self.topple();
        }
    }

    fn topple(&mut self) {
        // Once the mission is over the squad just falls: there is no second ending to schedule.
        if self.phase != Phase::Finished {
            self.phase = Phase::Collapsing;
            self.pending_end = Some(false);
            self.end_timer = 0.0;
        }
        self.combo = 0;
        let (lean, w) = (self.lean, self.lean_vel);
        let n = self.tower.len();
        for f in &mut self.fallers {
            if f.state == FallerState::Live {
                f.state = FallerState::Tumbling;
            }
        }
        for (i, e) in self.tower.drain(..).enumerate() {
            let pos = rotate(Vec2::new(e.offset, i as f32 * PITCH), lean);
            // Rigid rotation about the pivot, plus a little scatter so they peel apart.
            let scatter = Vec2::new(
                self.rng.range_f32(-0.8, 0.8) + lean.signum() * (1.0 + i as f32 * 0.25),
                self.rng.range_f32(0.0, 2.2) * (i as f32 / n.max(1) as f32),
            );
            self.fallers.push(Faller {
                pos,
                vel: Vec2::new(pos.y, -pos.x) * w + scatter,
                angle: -lean,
                spin: -lean.signum() * self.rng.range_f32(1.5, 5.0),
                recruit: e.recruit,
                state: FallerState::Tumbling,
                stuck_age: 0.0,
            });
        }
        self.events.push(SquadEvent::Toppled);
    }

    fn step_fallers(&mut self, dt: f32) {
        let wind = self.wind();
        let top = self.top_local();
        let top_kind = self.top_kind();
        let mut landed: Option<(usize, f32)> = None;

        for (idx, f) in self.fallers.iter_mut().enumerate() {
            match f.state {
                FallerState::Stuck => {
                    f.stuck_age += dt;
                    continue;
                }
                FallerState::Live | FallerState::Tumbling => {}
            }
            f.vel.x += wind * WIND_DRIFT * dt;
            f.vel.y -= GRAVITY * dt;
            f.pos += f.vel * dt;
            f.angle += f.spin * dt;

            if f.state == FallerState::Live {
                let local = unrotate(f.pos, self.lean);
                if local.y <= top.y {
                    let dx = local.x - top.x;
                    match classify(dx, top_kind) {
                        Landing::Perfect | Landing::Good => {
                            landed = Some((idx, dx));
                            continue;
                        }
                        Landing::Bonk => {
                            f.state = FallerState::Tumbling;
                            f.vel = Vec2::new(dx.signum() * 3.2, 3.6);
                            f.spin = -dx.signum() * 7.0;
                            let m: f32 = self.tower.iter().map(|e| e.recruit.kind.mass()).sum();
                            self.lean_vel +=
                                dx.signum() * BONK_IMPULSE * f.recruit.kind.mass() / (m + f.recruit.kind.mass());
                            self.events.push(SquadEvent::Bonk { pos: f.pos });
                        }
                        Landing::Miss => {
                            f.state = FallerState::Tumbling;
                            f.spin = -f.vel.x.signum() * 2.5;
                        }
                    }
                    self.misses += 1;
                    self.combo = 0;
                    self.lives = self.lives.saturating_sub(1);
                    self.events.push(SquadEvent::Missed {
                        pos: f.pos,
                        lives_left: self.lives,
                    });
                    if self.lives == 0 && self.pending_end.is_none() {
                        self.pending_end = Some(false);
                        self.end_timer = 0.0;
                    }
                }
            }

            if f.pos.y <= 0.0 && f.state != FallerState::Stuck {
                f.pos.y = 0.0;
                f.vel = Vec2::ZERO;
                f.spin = 0.0;
                f.state = FallerState::Stuck;
                self.events.push(SquadEvent::Plop { pos: f.pos });
            }
        }

        if let Some((idx, dx)) = landed {
            let f = self.fallers.remove(idx);
            self.land(f, dx);
        }
        // Missed elves dig themselves out after a while (but a collapsed squad stays put).
        if self.phase == Phase::Stacking {
            self.fallers
                .retain(|f| !(f.state == FallerState::Stuck && f.stuck_age > 2.6));
        }
    }

    fn land(&mut self, f: Faller, dx: f32) {
        let perfect = dx.abs() <= PERFECT_WINDOW;
        let (mass, _) = self.mass_and_com();
        let m = f.recruit.kind.mass();
        let base = self.tower.last().map(|e| e.offset).unwrap_or(0.0);

        let offset = if perfect {
            // A perfect landing settles the squad: everyone shuffles back toward plumb.
            for e in &mut self.tower {
                e.offset *= 0.92;
            }
            self.lean_vel *= 0.45;
            base * 0.92 + dx * 0.25
        } else {
            self.lean_vel += LAND_IMPULSE * (dx + 0.08 * f.vel.x) * m / (mass + m);
            base + dx
        };
        self.tower.push(StackedElf {
            offset,
            recruit: f.recruit,
            land_age: 0.0,
        });

        let points = if perfect {
            self.combo = (self.combo + 1).min(MAX_COMBO);
            self.perfects += 1;
            100 * self.combo
        } else {
            self.combo = 0;
            50
        };
        self.best_combo = self.best_combo.max(self.combo);
        self.score += points;
        let pos = self.top_world();
        self.events.push(SquadEvent::Landed {
            pos,
            perfect,
            points,
            combo: self.combo,
            height: self.tower.len(),
        });

        if f.recruit.star {
            self.won = true;
            self.events.push(SquadEvent::StarPlaced { pos });
            self.finish(true);
        } else {
            self.next = self.roll_recruit();
        }
    }

    fn finish(&mut self, won: bool) {
        if self.phase == Phase::Finished {
            return;
        }
        self.phase = Phase::Finished;
        self.pending_end = None;
        self.won = won;
        let mut bonus = 0;
        self.stars = 0;
        if won {
            bonus = self.lives * 150;
            self.score += bonus;
            let landed = (self.spec.tower_height as u32).saturating_sub(1).max(1);
            self.stars = if self.misses == 0 && self.perfects * 10 >= landed * 6 {
                3
            } else if self.misses <= 1 {
                2
            } else {
                1
            };
        }
        self.events.push(SquadEvent::Finished {
            won,
            stars: self.stars,
            bonus,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    /// Plays the level by dropping whenever the preview promises a landing of `want` quality.
    fn auto_play(sim: &mut SquadSim, accept: impl Fn(&SquadSim, &DropPreview) -> bool, max_s: f32) {
        let steps = (max_s / DT) as usize;
        for _ in 0..steps {
            if sim.phase == Phase::Finished {
                break;
            }
            if sim.recruit_ready() {
                let p = sim.predict_drop();
                if accept(sim, &p) {
                    sim.drop_elf();
                }
            }
            sim.step(DT);
        }
    }

    #[test]
    fn perfect_bot_crowns_every_tree() {
        for id in LevelId::ALL {
            let mut sim = SquadSim::new(id);
            auto_play(&mut sim, |_, p| p.dx.abs() < 0.06, 400.0);
            assert_eq!(sim.phase, Phase::Finished, "{id:?} never finished");
            assert!(sim.won, "{id:?} lost: misses {} tower {}", sim.misses, sim.tower.len());
            assert_eq!(sim.tower.len(), sim.spec.tower_height);
            assert!(sim.tower.last().unwrap().recruit.star);
            assert_eq!(sim.stars, 3, "{id:?} perfects {}", sim.perfects);
        }
    }

    #[test]
    fn simulation_is_deterministic() {
        let run = || {
            let mut sim = SquadSim::new(LevelId::WorkshopPine);
            auto_play(
                &mut sim,
                |_, p| p.outcome != Landing::Miss && p.outcome != Landing::Bonk,
                200.0,
            );
            (sim.score, sim.tower.len(), sim.lean, sim.elapsed)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn wild_drop_misses_and_costs_a_life() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        // Wait for the balloon to swing out to the far edge of its sweep.
        while !(sim.recruit_ready() && sim.carrier_x().abs() > 2.0) {
            sim.step(DT);
        }
        assert_eq!(sim.predict_drop().outcome, Landing::Miss);
        assert!(sim.drop_elf());
        assert!(!sim.drop_elf(), "only one elf may be in the air");
        for _ in 0..360 {
            sim.step(DT);
        }
        assert_eq!(sim.lives, START_LIVES - 1);
        assert_eq!(sim.tower.len(), 1);
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(e, SquadEvent::Missed { .. })));
        assert!(evs.iter().any(|e| matches!(e, SquadEvent::Plop { .. })));
    }

    #[test]
    fn three_misses_end_the_mission() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        auto_play(&mut sim, |_, p| p.outcome == Landing::Miss, 120.0);
        assert_eq!(sim.phase, Phase::Finished);
        assert!(!sim.won);
        assert_eq!(sim.lives, 0);
        assert_eq!(sim.stars, 0);
    }

    fn stack_directly(sim: &mut SquadSim, offsets: &[f32]) {
        for &o in offsets {
            sim.tower.push(StackedElf {
                offset: o,
                recruit: Recruit {
                    kind: ElfKind::Regular,
                    style: 0,
                    star: false,
                },
                land_age: 1.0,
            });
        }
    }

    #[test]
    fn lopsided_staircase_topples_but_zigzag_stands() {
        let mut stairs = SquadSim::new(LevelId::CottageFir);
        let steps: Vec<f32> = (1..=9).map(|i| i as f32 * 0.42).collect();
        stack_directly(&mut stairs, &steps);
        for _ in 0..(8.0 / DT) as usize {
            stairs.step(DT);
        }
        assert_eq!(stairs.phase, Phase::Finished, "staircase should have collapsed");
        assert!(!stairs.won);
        assert!(stairs.tower.is_empty());
        assert_eq!(stairs.fallers.len(), 10);
        assert!(stairs.fallers.iter().all(|f| f.state == FallerState::Stuck));

        let mut zigzag = SquadSim::new(LevelId::CottageFir);
        let zz: Vec<f32> = (1..=9).map(|i| if i % 2 == 0 { 0.4 } else { -0.4 }).collect();
        stack_directly(&mut zigzag, &zz);
        for _ in 0..(8.0 / DT) as usize {
            zigzag.step(DT);
        }
        assert_eq!(zigzag.phase, Phase::Stacking);
        assert!(zigzag.lean.abs() < 0.1);
    }

    /// Running out of spare elves must not turn the tower into a rigid stick: a squad that
    /// loses its balance after the last miss still collapses into the snow instead of swinging
    /// on through the ground.
    #[test]
    fn a_tower_that_overbalances_after_the_last_miss_still_collapses() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        let steps: Vec<f32> = (1..=9).map(|i| i as f32 * 0.42).collect();
        stack_directly(&mut sim, &steps);
        sim.lives = 1;
        // The balloon starts far out on the other side from the staircase: a certain miss.
        while !sim.recruit_ready() {
            sim.step(DT);
        }
        assert_eq!(sim.predict_drop().outcome, Landing::Miss);
        assert!(sim.drop_elf());
        let mut lost_at_height = None;
        for _ in 0..(12.0 / DT) as usize {
            sim.step(DT);
            if sim.lives == 0 && lost_at_height.is_none() {
                lost_at_height = Some(sim.tower.len());
            }
            for i in 0..sim.tower.len() {
                let p = sim.elf_world(i);
                assert!(
                    p.y > -0.01,
                    "stacked elf {i} swung under the snow at {p:?} (lean {}, {:?})",
                    sim.lean,
                    sim.phase
                );
            }
        }
        assert_eq!(
            lost_at_height,
            Some(10),
            "the last life went while the tower still stood"
        );
        assert_eq!(sim.phase, Phase::Finished);
        assert!(!sim.won);
        assert!(sim.tower.is_empty(), "lean {}", sim.lean);
        assert_eq!(
            sim.drain_events()
                .iter()
                .filter(|e| matches!(e, SquadEvent::Finished { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn tower_leans_toward_its_heavy_side() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        stack_directly(&mut sim, &[0.15, 0.3, 0.45]);
        for _ in 0..(6.0 / DT) as usize {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Stacking);
        assert!(sim.lean > 0.01, "lean {}", sim.lean);
        assert!(sim.danger() > 0.2 && sim.danger() < 1.0);
    }

    #[test]
    fn perfect_landings_build_a_combo_and_straighten_the_tower() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        auto_play(&mut sim, |s, p| p.dx.abs() < 0.06 && s.tower.len() < 5, 60.0);
        assert!(sim.best_combo >= 3);
        assert!(sim.score >= 100 + 200 + 300);
        assert!(sim.tower.iter().all(|e| e.offset.abs() < 0.2));
    }

    #[test]
    fn balloon_rises_with_the_tower_and_final_recruit_bears_the_star() {
        let mut sim = SquadSim::new(LevelId::CottageFir);
        let y0 = sim.carrier_y;
        let mut saw_star_recruit = false;
        for _ in 0..(120.0 / DT) as usize {
            if sim.phase == Phase::Finished {
                break;
            }
            if sim.remaining() == 1 {
                assert!(sim.next.star);
                saw_star_recruit = true;
            } else {
                assert!(!sim.next.star);
            }
            if sim.recruit_ready() && sim.predict_drop().dx.abs() < 0.06 {
                sim.drop_elf();
            }
            sim.step(DT);
        }
        assert!(saw_star_recruit);
        assert!(sim.won);
        for _ in 0..240 {
            sim.step(DT);
        }
        assert!(sim.carrier_y > y0 + 4.0);
    }

    #[test]
    fn classify_respects_shoulder_width() {
        assert_eq!(classify(0.05, ElfKind::Regular), Landing::Perfect);
        assert_eq!(classify(-0.6, ElfKind::Baker), Landing::Good);
        assert_eq!(classify(-0.6, ElfKind::Apprentice), Landing::Bonk);
        assert_eq!(classify(1.4, ElfKind::Baker), Landing::Miss);
    }
}
