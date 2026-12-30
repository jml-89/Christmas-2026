//! Pure, deterministic curling simulation: sliding penguin "stones", curl spin, elastic caroms,
//! a dynamic ice sheet that sweeping polishes slick, grumpy snowman obstacles, and full
//! end-by-end curling scoring. Sheet coordinates are 2D: `x` is lateral, `y` runs down the ice
//! from the release point (`y = 0`) towards the house.

use glam::Vec2;

pub const SHEET_HALF_W: f32 = 2.3;
pub const SHEET_START_Y: f32 = -2.2;
pub const SHEET_END_Y: f32 = 23.6;
pub const HOG_Y: f32 = 12.0;
pub const TEE_Y: f32 = 20.0;
pub const HOUSE_R: f32 = 1.9;
pub const BACK_Y: f32 = TEE_Y + HOUSE_R;
pub const STONE_R: f32 = 0.30;
pub const SNOWMAN_R: f32 = 0.36;
pub const STONES_PER_TEAM: u8 = 4;
pub const REGULATION_ENDS: usize = 4;
/// Sudden-death extra ends played before a still-level match is called a draw.
pub const MAX_EXTRA_ENDS: usize = 3;
/// Largest aim angle (radians off the centre line) the delivery can take.
pub const AIM_MAX: f32 = 0.12;
/// Meter power that stops an unswept stone at the front of the house; sweeping carries it in.
pub const DRAW_POWER: f32 = 0.5;

pub const ICE_COLS: usize = 12;
pub const ICE_ROWS: usize = 60;
pub const ICE_CELL: f32 = 0.4;

const FRICTION: f32 = 0.55;
const SLICK_FRICTION_CUT: f32 = 0.14;
const SLICK_CURL_CUT: f32 = 0.7;
const SLICK_HALF_LIFE: f32 = 18.0;
const CURL_K: f32 = 0.075;
const CURL_V0: f32 = 0.55;
const SPIN_REF: f32 = 1.5;
const SPIN_DAMP: f32 = 0.04;
const RESTITUTION: f32 = 0.9;
const STOP_SPEED: f32 = 0.03;
const SWEEP_PER_TAP: f32 = 0.3;
const SWEEP_DECAY: f32 = 1.2;
const SETTLE_TIME: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Team {
    Red,
    Blue,
}

impl Team {
    pub fn index(self) -> usize {
        match self {
            Team::Red => 0,
            Team::Blue => 1,
        }
    }

    pub fn other(self) -> Team {
        match self {
            Team::Red => Team::Blue,
            Team::Blue => Team::Red,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Team::Red => "Red",
            Team::Blue => "Blue",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Stone(Team),
    Snowman,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub id: u32,
    pub kind: BodyKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub omega: f32,
    pub radius: f32,
    pub in_play: bool,
    inv_mass: f32,
    friction_scale: f32,
}

impl Body {
    pub fn team(&self) -> Option<Team> {
        match self.kind {
            BodyKind::Stone(t) => Some(t),
            BodyKind::Snowman => None,
        }
    }

    pub fn is_moving(&self) -> bool {
        self.vel.length_squared() > 0.0
    }

    pub fn tee_distance(&self) -> f32 {
        self.pos.distance(Vec2::new(0.0, TEE_Y))
    }

    pub fn in_house(&self) -> bool {
        self.in_play && self.tee_distance() <= HOUSE_R + self.radius
    }
}

/// Grid of "slickness" (0 = pebbled ice, 1 = freshly swept) that slowly refreezes.
#[derive(Clone, Debug)]
pub struct IceSheet {
    slick: Vec<f32>,
    decay_clock: f32,
}

impl IceSheet {
    fn new() -> Self {
        Self {
            slick: vec![0.0; ICE_COLS * ICE_ROWS],
            decay_clock: 0.0,
        }
    }

    pub fn cell(&self, col: usize, row: usize) -> f32 {
        self.slick[row * ICE_COLS + col]
    }

    pub fn cell_center(col: usize, row: usize) -> Vec2 {
        Vec2::new(
            (col as f32 + 0.5 - ICE_COLS as f32 * 0.5) * ICE_CELL,
            (row as f32 + 0.5) * ICE_CELL,
        )
    }

    /// Bilinear slickness lookup; off-sheet reads as plain ice.
    pub fn sample(&self, p: Vec2) -> f32 {
        let fx = p.x / ICE_CELL + ICE_COLS as f32 * 0.5 - 0.5;
        let fy = p.y / ICE_CELL - 0.5;
        let x0 = fx.floor();
        let y0 = fy.floor();
        let tx = fx - x0;
        let ty = fy - y0;
        let get = |cx: f32, cy: f32| -> f32 {
            if cx < 0.0 || cy < 0.0 || cx >= ICE_COLS as f32 || cy >= ICE_ROWS as f32 {
                0.0
            } else {
                self.slick[cy as usize * ICE_COLS + cx as usize]
            }
        };
        let a = get(x0, y0) * (1.0 - tx) + get(x0 + 1.0, y0) * tx;
        let b = get(x0, y0 + 1.0) * (1.0 - tx) + get(x0 + 1.0, y0 + 1.0) * tx;
        a * (1.0 - ty) + b * ty
    }

    fn paint(&mut self, p: Vec2, radius: f32, level: f32) {
        let c0 = ((p.x - radius) / ICE_CELL + ICE_COLS as f32 * 0.5).floor().max(0.0) as usize;
        let c1 = ((p.x + radius) / ICE_CELL + ICE_COLS as f32 * 0.5).ceil().max(0.0) as usize;
        let r0 = ((p.y - radius) / ICE_CELL).floor().max(0.0) as usize;
        let r1 = ((p.y + radius) / ICE_CELL).ceil().max(0.0) as usize;
        for row in r0..r1.min(ICE_ROWS) {
            for col in c0..c1.min(ICE_COLS) {
                let d = Self::cell_center(col, row).distance(p);
                if d < radius {
                    let v = level * (1.0 - 0.35 * d / radius);
                    let cell = &mut self.slick[row * ICE_COLS + col];
                    if v > *cell {
                        *cell = v;
                    }
                }
            }
        }
    }

    fn decay(&mut self, dt: f32) {
        self.decay_clock += dt;
        if self.decay_clock >= 0.25 {
            let k = 0.5_f32.powf(self.decay_clock / SLICK_HALF_LIFE);
            for c in &mut self.slick {
                *c = if *c < 0.02 { 0.0 } else { *c * k };
            }
            self.decay_clock = 0.0;
        }
    }

    fn clear(&mut self) {
        self.slick.fill(0.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Angle off the centre line in radians (positive aims right, towards +x).
    pub aim: f32,
    /// Meter power in 0..=1.
    pub power: f32,
    /// Curl handle: `+1.0` curls right, `-1.0` curls left.
    pub handle: f32,
    /// Auto-sweep at full effort until the stone passes this `y` (used by the CPU and tests).
    pub sweep_until: Option<f32>,
}

/// Release speed for a meter power in 0..=1.
pub fn launch_speed(power: f32) -> f32 {
    // Gentle around draw weight (the middle of the meter) and steep towards the extremes,
    // so the house is a forgiving target while full power is a proper takeout.
    let d = power.clamp(0.0, 1.0) - DRAW_POWER;
    4.45 + 2.2 * d + 12.4 * d * d * d
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the current team to deliver a stone.
    Aiming,
    /// Bodies are in motion.
    Sliding,
    /// Everything stopped; brief pause before the next turn.
    Settling,
    /// The end has been scored; call [`CurlingSim::next_end`] to carry on.
    EndOver,
    GameOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutReason {
    SideBoard,
    BackLine,
    Hogged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndResult {
    pub winner: Option<Team>,
    pub points: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CurlEvent {
    Thrown {
        team: Team,
        power: f32,
    },
    Collision {
        pos: Vec2,
        intensity: f32,
        snowman: bool,
    },
    Out {
        id: u32,
        kind: BodyKind,
        pos: Vec2,
        vel: Vec2,
        angle: f32,
        reason: OutReason,
    },
    Stopped {
        id: u32,
        team: Team,
        pos: Vec2,
        tee_distance: f32,
    },
    TurnReady {
        team: Team,
    },
    EndScored {
        end: usize,
        result: EndResult,
    },
    GameOver {
        winner: Option<Team>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewOutcome {
    Stops,
    Hits,
    LeavesSheet,
}

/// Where the stone being swept is heading: its resting spot if the brooms lift right now, and
/// if they scrub flat out the rest of the way. `None` means that line ends off the ice (through
/// the back, into the boards, or short of the hog line).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepForecast {
    pub coast: Option<Vec2>,
    pub swept: Option<Vec2>,
}

#[derive(Clone, Debug)]
pub struct Preview {
    pub points: Vec<Vec2>,
    pub outcome: PreviewOutcome,
}

#[derive(Clone, Debug)]
pub struct CurlingSim {
    pub bodies: Vec<Body>,
    pub ice: IceSheet,
    pub phase: Phase,
    pub current: Team,
    pub hammer: Team,
    pub stones_left: [u8; 2],
    pub totals: [u32; 2],
    pub ends: Vec<EndResult>,
    pub sweep_level: f32,
    pub elapsed: f32,
    delivered: Option<u32>,
    delivered_touched: bool,
    auto_sweep_until: Option<f32>,
    settle_t: f32,
    next_id: u32,
    events: Vec<CurlEvent>,
    record_events: bool,
}

impl Default for CurlingSim {
    fn default() -> Self {
        Self::new()
    }
}

impl CurlingSim {
    pub fn new() -> Self {
        Self::new_with_hammer(Team::Blue)
    }

    pub fn new_with_hammer(hammer: Team) -> Self {
        let mut sim = Self {
            bodies: Vec::with_capacity(12),
            ice: IceSheet::new(),
            phase: Phase::Aiming,
            current: hammer.other(),
            hammer,
            stones_left: [STONES_PER_TEAM; 2],
            totals: [0, 0],
            ends: Vec::new(),
            sweep_level: 0.0,
            elapsed: 0.0,
            delivered: None,
            delivered_touched: false,
            auto_sweep_until: None,
            settle_t: 0.0,
            next_id: 1,
            events: Vec::new(),
            record_events: true,
        };
        sim.setup_end();
        sim
    }

    /// Number of snowmen currently still in play on the sheet.
    pub fn active_snowmen(&self) -> usize {
        self.bodies
            .iter()
            .filter(|b| b.in_play && b.kind == BodyKind::Snowman)
            .count()
    }

    /// Index of the end currently being played (0-based).
    pub fn end_index(&self) -> usize {
        match self.phase {
            Phase::EndOver | Phase::GameOver => self.ends.len().saturating_sub(1),
            _ => self.ends.len(),
        }
    }

    pub fn is_extra_end(&self) -> bool {
        self.end_index() >= REGULATION_ENDS
    }

    pub fn delivered_body(&self) -> Option<&Body> {
        let id = self.delivered?;
        self.bodies.iter().find(|b| b.id == id && b.in_play)
    }

    /// The stone the sweepers are currently escorting, if it is still gliding.
    pub fn sweepable(&self) -> Option<&Body> {
        if self.phase != Phase::Sliding {
            return None;
        }
        self.delivered_body().filter(|b| b.is_moving() && b.pos.y < BACK_Y)
    }

    pub fn drain_events(&mut self) -> Vec<CurlEvent> {
        std::mem::take(&mut self.events)
    }

    fn emit(&mut self, ev: CurlEvent) {
        if self.record_events {
            self.events.push(ev);
        }
    }

    fn setup_end(&mut self) {
        self.bodies.clear();
        self.ice.clear();
        self.stones_left = [STONES_PER_TEAM; 2];
        self.delivered = None;
        self.sweep_level = 0.0;
        self.current = self.hammer.other();
        let layout: &[(f32, f32)] = match self.ends.len() {
            1 => &[(0.0, 15.6)],
            2 => &[(-0.95, 18.8), (0.95, 18.8)],
            3 => &[(0.0, TEE_Y)],
            _ => &[],
        };
        for &(x, y) in layout {
            let id = self.next_id;
            self.next_id += 1;
            self.bodies.push(Body {
                id,
                kind: BodyKind::Snowman,
                pos: Vec2::new(x, y),
                vel: Vec2::ZERO,
                angle: 0.0,
                omega: 0.0,
                radius: SNOWMAN_R,
                in_play: true,
                inv_mass: 1.0 / 1.8,
                friction_scale: 2.0,
            });
        }
        self.phase = Phase::Aiming;
        self.emit(CurlEvent::TurnReady { team: self.current });
    }

    /// Deliver the current team's next stone. Returns `false` if it is not time to throw.
    pub fn throw(&mut self, shot: Shot) -> bool {
        if self.phase != Phase::Aiming || self.stones_left[self.current.index()] == 0 {
            return false;
        }
        let team = self.current;
        self.stones_left[team.index()] -= 1;
        let aim = shot.aim.clamp(-AIM_MAX, AIM_MAX);
        let speed = launch_speed(shot.power);
        let handle = if shot.handle < 0.0 { -1.0 } else { 1.0 };
        let id = self.next_id;
        self.next_id += 1;
        self.bodies.push(Body {
            id,
            kind: BodyKind::Stone(team),
            pos: Vec2::ZERO,
            vel: Vec2::new(aim.sin(), aim.cos()) * speed,
            angle: 0.0,
            omega: handle * SPIN_REF,
            radius: STONE_R,
            in_play: true,
            inv_mass: 1.0,
            friction_scale: 1.0,
        });
        self.delivered = Some(id);
        self.delivered_touched = false;
        self.auto_sweep_until = shot.sweep_until;
        self.sweep_level = 0.0;
        self.phase = Phase::Sliding;
        self.emit(CurlEvent::Thrown {
            team,
            power: shot.power,
        });
        true
    }

    /// One frantic broom stroke. Returns `true` if there was a stone to sweep for.
    pub fn sweep_tap(&mut self) -> bool {
        if self.sweepable().is_none() {
            return false;
        }
        self.sweep_level = (self.sweep_level + SWEEP_PER_TAP).min(1.0);
        true
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        self.ice.decay(dt);
        match self.phase {
            Phase::Sliding => {
                self.step_physics(dt);
                if self.bodies.iter().all(|b| !b.in_play || !b.is_moving()) {
                    self.on_all_stopped();
                }
            }
            Phase::Settling => {
                self.settle_t += dt;
                if self.settle_t >= SETTLE_TIME {
                    self.finish_turn();
                }
            }
            Phase::Aiming | Phase::EndOver | Phase::GameOver => {}
        }
    }

    fn step_physics(&mut self, dt: f32) {
        // Sweepers polish the ice just ahead of the delivered stone.
        if let Some((pos, vel)) = self.sweepable().map(|b| (b.pos, b.vel)) {
            if self.auto_sweep_until.is_some_and(|until| pos.y < until) {
                self.sweep_level = 1.0;
            }
            if self.sweep_level > 0.03 {
                let dir = vel.normalize_or_zero();
                self.ice.paint(pos + dir * 0.5, 0.55, self.sweep_level);
            }
        }
        self.sweep_level = (self.sweep_level - SWEEP_DECAY * dt).max(0.0);

        for b in self.bodies.iter_mut().filter(|b| b.in_play) {
            let speed = b.vel.length();
            if speed > 1e-5 {
                let dir = b.vel / speed;
                let slick = self.ice.sample(b.pos + dir * 0.2);
                let decel = FRICTION * b.friction_scale * (1.0 - SLICK_FRICTION_CUT * slick);
                let mut new_speed = speed - decel * dt;
                if new_speed < STOP_SPEED {
                    new_speed = 0.0;
                }
                // Curl: the path bends towards the handle, hardest as the stone slows down.
                let spin = (b.omega / SPIN_REF).clamp(-1.0, 1.0);
                let turn = CURL_K * spin * (1.0 - SLICK_CURL_CUT * slick) / (CURL_V0 + speed) * dt;
                let (s, c) = (-turn).sin_cos();
                let dir = Vec2::new(dir.x * c - dir.y * s, dir.x * s + dir.y * c);
                b.vel = dir * new_speed;
                b.pos += b.vel * dt;
                b.omega *= 1.0 - SPIN_DAMP * dt;
            } else {
                b.vel = Vec2::ZERO;
                b.omega *= (1.0 - 4.0 * dt).max(0.0);
            }
            b.angle += b.omega * dt;
        }

        self.resolve_collisions();
        self.remove_escapees();
    }

    fn resolve_collisions(&mut self) {
        let n = self.bodies.len();
        for i in 0..n {
            for j in (i + 1)..n {
                if !self.bodies[i].in_play || !self.bodies[j].in_play {
                    continue;
                }
                let d = self.bodies[j].pos - self.bodies[i].pos;
                let min_dist = self.bodies[i].radius + self.bodies[j].radius;
                let dist_sq = d.length_squared();
                if dist_sq >= min_dist * min_dist || dist_sq < 1e-10 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = d / dist;
                let (wi, wj) = (self.bodies[i].inv_mass, self.bodies[j].inv_mass);
                let pen = min_dist - dist;
                self.bodies[i].pos -= normal * pen * wi / (wi + wj);
                self.bodies[j].pos += normal * pen * wj / (wi + wj);

                let rel = self.bodies[j].vel - self.bodies[i].vel;
                let vn = rel.dot(normal);
                if vn >= 0.0 {
                    continue;
                }
                let impulse = -(1.0 + RESTITUTION) * vn / (wi + wj);
                self.bodies[i].vel -= normal * impulse * wi;
                self.bodies[j].vel += normal * impulse * wj;
                // Glancing blows trade a little spin, so caromed stones wander off curling.
                let vt = rel.dot(Vec2::new(-normal.y, normal.x));
                self.bodies[i].omega += vt * 0.5 * wi;
                self.bodies[j].omega += vt * 0.5 * wj;

                if let Some(id) = self.delivered
                    && (self.bodies[i].id == id || self.bodies[j].id == id)
                {
                    self.delivered_touched = true;
                }
                let pos = self.bodies[i].pos + normal * self.bodies[i].radius;
                let snowman = self.bodies[i].kind == BodyKind::Snowman || self.bodies[j].kind == BodyKind::Snowman;
                self.emit(CurlEvent::Collision {
                    pos,
                    intensity: impulse,
                    snowman,
                });
            }
        }
    }

    fn remove_escapees(&mut self) {
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.in_play {
                continue;
            }
            let reason = if b.pos.x.abs() + b.radius > SHEET_HALF_W {
                OutReason::SideBoard
            } else if b.pos.y - b.radius > BACK_Y || b.pos.y < SHEET_START_Y {
                OutReason::BackLine
            } else {
                continue;
            };
            self.take_out(i, reason);
        }
    }

    fn take_out(&mut self, index: usize, reason: OutReason) {
        let b = &mut self.bodies[index];
        b.in_play = false;
        let ev = CurlEvent::Out {
            id: b.id,
            kind: b.kind,
            pos: b.pos,
            vel: b.vel,
            angle: b.angle,
            reason,
        };
        b.vel = Vec2::ZERO;
        self.emit(ev);
    }

    fn on_all_stopped(&mut self) {
        // Stones that fail to fully cross the hog line are pulled off the ice.
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if b.in_play && b.team().is_some() && b.pos.y - b.radius < HOG_Y {
                self.take_out(i, OutReason::Hogged);
            }
        }
        if let Some(b) = self.delivered_body()
            && let Some(team) = b.team()
        {
            let ev = CurlEvent::Stopped {
                id: b.id,
                team,
                pos: b.pos,
                tee_distance: b.tee_distance(),
            };
            self.emit(ev);
        }
        self.sweep_level = 0.0;
        self.settle_t = 0.0;
        self.phase = Phase::Settling;
    }

    fn finish_turn(&mut self) {
        if self.stones_left == [0, 0] {
            self.score_end();
            return;
        }
        let next = self.current.other();
        if self.stones_left[next.index()] > 0 {
            self.current = next;
        }
        self.phase = Phase::Aiming;
        self.emit(CurlEvent::TurnReady { team: self.current });
    }

    /// Who is lying shot right now, and with how many counting stones.
    pub fn house_count(&self) -> EndResult {
        let mut best = [f32::INFINITY; 2];
        for b in self.bodies.iter().filter(|b| b.in_house()) {
            if let Some(t) = b.team() {
                best[t.index()] = best[t.index()].min(b.tee_distance());
            }
        }
        let winner = if best[0] < best[1] {
            Team::Red
        } else if best[1] < best[0] {
            Team::Blue
        } else {
            return EndResult {
                winner: None,
                points: 0,
            };
        };
        let rival_best = best[winner.other().index()];
        let points = self
            .bodies
            .iter()
            .filter(|b| b.in_house() && b.team() == Some(winner) && b.tee_distance() < rival_best)
            .count() as u8;
        EndResult {
            winner: Some(winner),
            points,
        }
    }

    fn score_end(&mut self) {
        let result = self.house_count();
        if let Some(w) = result.winner {
            self.totals[w.index()] += result.points as u32;
            // The team that scores gives up last-stone advantage.
            self.hammer = w.other();
        }
        self.ends.push(result);
        let end = self.ends.len() - 1;
        self.emit(CurlEvent::EndScored { end, result });

        let played = self.ends.len();
        let tied = self.totals[0] == self.totals[1];
        // Level after regulation: sudden-death extra ends until somebody scores. Blank extra
        // ends replay (the hammer stays put) up to a cap, so a stalemate still terminates.
        if played >= REGULATION_ENDS && (!tied || played >= REGULATION_ENDS + MAX_EXTRA_ENDS) {
            self.phase = Phase::GameOver;
            self.emit(CurlEvent::GameOver { winner: self.leader() });
        } else {
            self.phase = Phase::EndOver;
        }
    }

    pub fn leader(&self) -> Option<Team> {
        if self.totals[0] > self.totals[1] {
            Some(Team::Red)
        } else if self.totals[1] > self.totals[0] {
            Some(Team::Blue)
        } else {
            None
        }
    }

    /// Clear the ice and start the next end (only valid once the previous end is scored).
    pub fn next_end(&mut self) -> bool {
        if self.phase != Phase::EndOver {
            return false;
        }
        self.setup_end();
        true
    }

    /// Silent copy for look-ahead (previews and CPU planning).
    pub fn fork(&self) -> CurlingSim {
        let mut s = self.clone();
        s.events.clear();
        s.record_events = false;
        s
    }

    /// Step until the throw has fully played out and the turn (or end) has been resolved.
    pub fn run_to_rest(&mut self, dt: f32) {
        for _ in 0..4000 {
            if !matches!(self.phase, Phase::Sliding | Phase::Settling) {
                break;
            }
            self.step(dt);
        }
    }

    /// Live read on the gliding stone for the sweepers: where it stops if nobody sweeps another
    /// stroke, and where flat-out sweeping would carry it. `None` when there is nothing to sweep.
    pub fn sweep_forecast(&self) -> Option<SweepForecast> {
        self.sweepable()?;
        let id = self.delivered?;
        let rest = |sweep: bool| -> Option<Vec2> {
            let mut s = self.fork();
            s.sweep_level = 0.0;
            s.auto_sweep_until = sweep.then_some(BACK_Y);
            for _ in 0..1500 {
                if s.phase != Phase::Sliding {
                    break;
                }
                s.step(1.0 / 60.0);
            }
            s.bodies.iter().find(|b| b.id == id && b.in_play).map(|b| b.pos)
        };
        Some(SweepForecast {
            coast: rest(false),
            swept: rest(true),
        })
    }

    /// Unswept path of the delivered stone for `shot`, up to its first touch or stop.
    pub fn predict(&self, shot: Shot) -> Preview {
        let mut s = self.fork();
        let mut points = vec![Vec2::ZERO];
        if !s.throw(Shot {
            sweep_until: None,
            ..shot
        }) {
            return Preview {
                points,
                outcome: PreviewOutcome::Stops,
            };
        }
        let dt = 1.0 / 60.0;
        let mut outcome = PreviewOutcome::Stops;
        for step in 0..1500 {
            // Swept ice refreezes under the stone on its way, exactly as in a real `step`.
            s.ice.decay(dt);
            s.step_physics(dt);
            let Some(b) = s.delivered_body() else {
                outcome = PreviewOutcome::LeavesSheet;
                break;
            };
            let pos = b.pos;
            let moving = b.is_moving();
            if s.delivered_touched {
                points.push(pos);
                outcome = PreviewOutcome::Hits;
                break;
            }
            if !moving {
                points.push(pos);
                break;
            }
            if step % 5 == 4 {
                points.push(pos);
            }
        }
        Preview { points, outcome }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn shot(aim: f32, power: f32, handle: f32) -> Shot {
        Shot {
            aim,
            power,
            handle,
            sweep_until: None,
        }
    }

    fn throw_and_rest(sim: &mut CurlingSim, s: Shot) {
        assert!(sim.throw(s), "throw rejected in phase {:?}", sim.phase);
        sim.run_to_rest(DT);
    }

    fn place(sim: &mut CurlingSim, team: Team, x: f32, y: f32) -> u32 {
        let id = sim.next_id;
        sim.next_id += 1;
        sim.bodies.push(Body {
            id,
            kind: BodyKind::Stone(team),
            pos: Vec2::new(x, y),
            vel: Vec2::ZERO,
            angle: 0.0,
            omega: 0.0,
            radius: STONE_R,
            in_play: true,
            inv_mass: 1.0,
            friction_scale: 1.0,
        });
        id
    }

    fn last_stone(sim: &CurlingSim) -> &Body {
        sim.bodies.iter().rev().find(|b| b.team().is_some()).unwrap()
    }

    #[test]
    fn draw_weight_stops_at_front_of_house_and_sweeping_carries_it_deeper() {
        let mut plain = CurlingSim::new();
        throw_and_rest(&mut plain, shot(0.0, DRAW_POWER, 1.0));
        let unswept = last_stone(&plain).clone();
        assert!(unswept.in_play);
        assert!(
            unswept.pos.y > TEE_Y - HOUSE_R - 0.6 && unswept.pos.y < TEE_Y - 0.5,
            "unswept draw should sit at the front of the house, got y={}",
            unswept.pos.y
        );

        let mut swept = CurlingSim::new();
        throw_and_rest(
            &mut swept,
            Shot {
                sweep_until: Some(99.0),
                ..shot(0.0, DRAW_POWER, 1.0)
            },
        );
        let swept_stone = last_stone(&swept);
        let gain = swept_stone.pos.y - unswept.pos.y;
        assert!(gain > 1.5, "hard sweeping should add real distance, gained {gain}");
        assert!(swept_stone.in_play, "a swept draw should still stay on the sheet");
    }

    #[test]
    fn handle_sets_curl_direction_and_sweeping_straightens_it() {
        let mut right = CurlingSim::new();
        throw_and_rest(&mut right, shot(0.0, DRAW_POWER, 1.0));
        let xr = last_stone(&right).pos.x;
        let mut left = CurlingSim::new();
        throw_and_rest(&mut left, shot(0.0, DRAW_POWER, -1.0));
        let xl = last_stone(&left).pos.x;
        assert!(xr > 0.6 && xr < 1.8, "right handle should curl right, got {xr}");
        assert!((xr + xl).abs() < 1e-3, "curl should be mirror symmetric: {xr} vs {xl}");

        // Sweep the same distance of ice: the swept path must bend less by the tee line.
        let mut swept = CurlingSim::new();
        assert!(swept.throw(Shot {
            sweep_until: Some(99.0),
            ..shot(0.0, DRAW_POWER, 1.0)
        }));
        let mut plain = CurlingSim::new();
        assert!(plain.throw(shot(0.0, DRAW_POWER + 0.08, 1.0)));
        let x_at = |sim: &mut CurlingSim, y: f32| {
            for _ in 0..4000 {
                sim.step(DT);
                let b = last_stone(sim);
                if b.pos.y >= y || !b.is_moving() {
                    break;
                }
            }
            last_stone(sim).pos.x
        };
        let y_mark = TEE_Y - 2.0;
        let xs = x_at(&mut swept, y_mark);
        let xp = x_at(&mut plain, y_mark);
        assert!(
            xs < xp,
            "sweeping should hold the line straighter: swept {xs} vs plain {xp}"
        );
    }

    #[test]
    fn manual_sweep_taps_extend_the_glide() {
        let run = |taps: bool| {
            let mut sim = CurlingSim::new();
            assert!(sim.throw(shot(0.0, DRAW_POWER, 1.0)));
            let mut i = 0;
            while sim.phase == Phase::Sliding {
                // Roughly six taps a second.
                if taps && i % 20 == 0 {
                    sim.sweep_tap();
                }
                sim.step(DT);
                i += 1;
            }
            last_stone(&sim).pos.y
        };
        assert!(run(true) > run(false) + 1.0);
    }

    #[test]
    fn swept_ice_stays_slick_for_the_next_stone() {
        let mut sim = CurlingSim::new();
        throw_and_rest(
            &mut sim,
            Shot {
                sweep_until: Some(10.0),
                ..shot(0.0, 0.2, 1.0)
            },
        );
        assert!(
            sim.ice.sample(Vec2::new(0.0, 5.0)) > 0.5,
            "swept lane should remain polished"
        );
        assert_eq!(sim.ice.sample(Vec2::new(1.8, 5.0)), 0.0);
    }

    #[test]
    fn light_throw_is_hogged() {
        let mut sim = CurlingSim::new();
        throw_and_rest(&mut sim, shot(0.0, 0.1, 1.0));
        assert!(!last_stone(&sim).in_play);
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(
            e,
            CurlEvent::Out {
                reason: OutReason::Hogged,
                ..
            }
        )));
        assert_eq!(sim.current, Team::Blue);
    }

    #[test]
    fn heavy_throw_sails_through_the_back() {
        let mut sim = CurlingSim::new();
        throw_and_rest(&mut sim, shot(0.0, 1.0, 1.0));
        assert!(!last_stone(&sim).in_play);
        assert!(sim.drain_events().iter().any(|e| matches!(
            e,
            CurlEvent::Out {
                reason: OutReason::BackLine,
                ..
            }
        )));
    }

    #[test]
    fn takeout_knocks_rival_off_the_button() {
        let mut sim = CurlingSim::new();
        let rival = place(&mut sim, Team::Blue, 0.0, TEE_Y);
        // Plan the hit with the preview: find an aim whose path strikes the rival.
        let mut best = None;
        for i in -40..=40 {
            let s = shot(i as f32 * 0.002, 0.9, 1.0);
            let p = sim.predict(s);
            if p.outcome == PreviewOutcome::Hits {
                let end = *p.points.last().unwrap();
                let off = (end.x).abs();
                if best.is_none_or(|(o, _)| off < o) {
                    best = Some((off, s));
                }
            }
        }
        let (_, s) = best.expect("some aim should hit a stone on the button");
        throw_and_rest(&mut sim, s);
        let rival_body = sim.bodies.iter().find(|b| b.id == rival).unwrap();
        assert!(
            !rival_body.in_play,
            "a nose hit at takeout weight should remove the rival"
        );
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(e, CurlEvent::Collision { .. })));
    }

    #[test]
    fn head_on_hit_conserves_momentum() {
        let mut sim = CurlingSim::new();
        place(&mut sim, Team::Blue, 0.0, 14.0);
        let id = place(&mut sim, Team::Red, 0.0, 13.0);
        sim.bodies.iter_mut().find(|b| b.id == id).unwrap().vel = Vec2::new(0.0, 3.0);
        sim.phase = Phase::Sliding;
        let before: Vec2 = sim.bodies.iter().map(|b| b.vel).sum();
        for _ in 0..30 {
            sim.resolve_collisions();
            for b in &mut sim.bodies {
                b.pos += b.vel * DT;
            }
        }
        let after: Vec2 = sim.bodies.iter().map(|b| b.vel).sum();
        assert!((before - after).length() < 1e-4);
        let target = &sim.bodies[0];
        assert!(
            target.vel.y > 2.7,
            "target should carry most of the speed, got {}",
            target.vel.y
        );
    }

    #[test]
    fn stone_touching_side_board_is_removed() {
        let mut sim = CurlingSim::new();
        throw_and_rest(&mut sim, shot(AIM_MAX, 0.75, 1.0));
        assert!(!last_stone(&sim).in_play);
        assert!(sim.drain_events().iter().any(|e| matches!(
            e,
            CurlEvent::Out {
                reason: OutReason::SideBoard,
                ..
            }
        )));
    }

    #[test]
    fn house_count_scores_stones_closer_than_rivals_best() {
        let mut sim = CurlingSim::new();
        place(&mut sim, Team::Red, 0.1, TEE_Y);
        place(&mut sim, Team::Red, -0.6, TEE_Y + 0.3);
        place(&mut sim, Team::Blue, 1.0, TEE_Y - 0.5);
        place(&mut sim, Team::Red, 1.6, TEE_Y + 0.6);
        // Biting the edge of the house does not help if it is not in it at all.
        place(&mut sim, Team::Red, 0.0, TEE_Y - HOUSE_R - STONE_R - 0.2);
        assert_eq!(
            sim.house_count(),
            EndResult {
                winner: Some(Team::Red),
                points: 2
            }
        );
    }

    #[test]
    fn empty_house_is_a_blank_end_and_hammer_stays() {
        let mut sim = CurlingSim::new();
        assert_eq!(sim.hammer, Team::Blue);
        for _ in 0..8 {
            throw_and_rest(&mut sim, shot(0.0, 0.05, 1.0));
        }
        assert_eq!(sim.phase, Phase::EndOver);
        assert_eq!(
            sim.ends,
            vec![EndResult {
                winner: None,
                points: 0
            }]
        );
        assert!(sim.next_end());
        assert_eq!(sim.hammer, Team::Blue);
        assert_eq!(sim.current, Team::Red);
    }

    #[test]
    fn full_game_alternates_throws_scores_ends_and_finishes() {
        let mut sim = CurlingSim::new();
        let mut throws = 0;
        let mut guard = 0;
        while sim.phase != Phase::GameOver {
            guard += 1;
            assert!(guard < 200, "game failed to terminate");
            match sim.phase {
                Phase::Aiming => {
                    let before = sim.current;
                    // Red draws to the house, Blue throws everything away.
                    let s = if before == Team::Red {
                        Shot {
                            sweep_until: Some(16.0),
                            ..shot(-0.03, DRAW_POWER, 1.0)
                        }
                    } else {
                        shot(0.0, 0.0, 1.0)
                    };
                    throw_and_rest(&mut sim, s);
                    throws += 1;
                    if sim.phase == Phase::Aiming {
                        assert_eq!(sim.current, before.other(), "teams must alternate");
                    }
                }
                Phase::EndOver => {
                    assert!(sim.next_end());
                }
                other => panic!("unexpected phase {other:?}"),
            }
        }
        assert_eq!(sim.ends.len(), REGULATION_ENDS);
        assert_eq!(throws, REGULATION_ENDS * 8);
        assert!(sim.totals[0] > 0, "red should have scored: {:?}", sim.ends);
        assert_eq!(sim.totals[1], 0);
        assert_eq!(sim.leader(), Some(Team::Red));
        // Red scored the opening end, so Blue kept the hammer after it.
        assert_eq!(sim.ends[0].winner, Some(Team::Red));
    }

    #[test]
    fn blank_extra_ends_replay_until_the_cap_then_draw() {
        let mut sim = CurlingSim::new();
        let last = REGULATION_ENDS + MAX_EXTRA_ENDS - 1;
        for end in 0..=last {
            for _ in 0..8 {
                throw_and_rest(&mut sim, shot(0.0, 0.0, 1.0));
            }
            if end < last {
                assert_eq!(sim.phase, Phase::EndOver, "end {end} should not finish a tied game");
                assert!(sim.next_end());
                assert_eq!(sim.is_extra_end(), end + 1 >= REGULATION_ENDS);
            }
        }
        assert_eq!(sim.phase, Phase::GameOver);
        assert_eq!(sim.leader(), None);
        assert_eq!(sim.ends.len(), REGULATION_ENDS + MAX_EXTRA_ENDS);
    }

    #[test]
    fn extra_end_is_sudden_death_for_whoever_scores() {
        let mut sim = CurlingSim::new();
        for _ in 0..REGULATION_ENDS {
            for _ in 0..8 {
                throw_and_rest(&mut sim, shot(0.0, 0.0, 1.0));
            }
            assert!(sim.next_end());
        }
        assert!(sim.is_extra_end());
        // Red draws into the open house; everything else is hogged.
        let draw = Shot {
            aim: -0.045,
            power: DRAW_POWER,
            handle: 1.0,
            sweep_until: Some(BACK_Y),
        };
        throw_and_rest(&mut sim, draw);
        for _ in 0..7 {
            throw_and_rest(&mut sim, shot(0.0, 0.0, 1.0));
        }
        assert_eq!(sim.phase, Phase::GameOver);
        assert_eq!(sim.leader(), Some(Team::Red));
        assert_eq!(sim.ends.len(), REGULATION_ENDS + 1);
    }

    #[test]
    fn sweep_forecast_brackets_where_the_stone_really_stops() {
        let s = shot(-0.045, DRAW_POWER, 1.0);
        let mut sim = CurlingSim::new();
        assert_eq!(sim.sweep_forecast(), None, "nothing to forecast before a throw");
        assert!(sim.throw(s));
        for _ in 0..240 {
            sim.step(DT);
        }
        let f = sim.sweep_forecast().expect("stone is gliding");
        let (coast, swept) = (f.coast.unwrap(), f.swept.unwrap());
        assert!(
            swept.y > coast.y + 1.5,
            "sweeping buys real distance: {coast:?} -> {swept:?}"
        );

        // Leave it alone and it stops on the coast mark...
        let mut idle = sim.clone();
        idle.run_to_rest(DT);
        assert!(last_stone(&idle).pos.distance(coast) < 0.15);
        // ...sweep flat out and it reaches the swept mark.
        let mut busy = sim.clone();
        for _ in 0..4000 {
            if busy.phase != Phase::Sliding {
                break;
            }
            busy.sweep_tap();
            busy.sweep_tap();
            busy.sweep_tap();
            busy.sweep_tap();
            busy.step(DT);
        }
        assert!(last_stone(&busy).pos.distance(swept) < 0.15);

        // A stone already too heavy has no resting spot: the forecast says so.
        let mut heavy = CurlingSim::new();
        assert!(heavy.throw(shot(0.0, 0.9, 1.0)));
        heavy.step(DT);
        assert_eq!(heavy.sweep_forecast().unwrap().coast, None);
    }

    #[test]
    fn snowman_on_the_button_can_be_evicted() {
        let mut sim = CurlingSim::new();
        sim.ends = vec![
            EndResult {
                winner: None,
                points: 0
            };
            3
        ];
        sim.setup_end();
        let snowman = sim.bodies.iter().find(|b| b.kind == BodyKind::Snowman).unwrap();
        assert!(snowman.tee_distance() < 0.01);
        // Straight-handled heavy hit on the nose, found via the preview.
        let s = (-40..=40)
            .map(|i| shot(i as f32 * 0.002, 0.95, 1.0))
            .filter(|s| sim.predict(*s).outcome == PreviewOutcome::Hits)
            .min_by(|a, b| {
                let ex = |s: &Shot| sim.predict(*s).points.last().unwrap().x.abs();
                ex(a).total_cmp(&ex(b))
            })
            .expect("an aim that hits the snowman");
        throw_and_rest(&mut sim, s);
        assert!(
            !sim.bodies.iter().any(|b| b.kind == BodyKind::Snowman && b.in_play),
            "a full-weight nose hit should bowl the snowman out of the back"
        );
    }

    #[test]
    fn preview_allows_for_swept_ice_refreezing_under_the_next_stone() {
        // Polish the whole centre lane with a heavy stone that sails out of the back.
        let mut sim = CurlingSim::new();
        throw_and_rest(
            &mut sim,
            Shot {
                sweep_until: Some(99.0),
                ..shot(0.0, 0.8, 1.0)
            },
        );
        assert_eq!(sim.phase, Phase::Aiming);
        assert!(sim.ice.sample(Vec2::new(0.0, 10.0)) > 0.5, "lane should be slick");

        // The slick refreezes while the next stone is on its way, and the preview has to
        // reckon with that just as the real throw does.
        for power in [0.5, 0.6] {
            let s = shot(0.0, power, 1.0);
            let preview = sim.predict(s);
            let mut real = sim.clone();
            throw_and_rest(&mut real, s);
            let stone = last_stone(&real);
            assert_eq!(
                preview.outcome == PreviewOutcome::Stops,
                stone.in_play,
                "power {power}: preview says {:?} but the stone {}",
                preview.outcome,
                if stone.in_play {
                    "stayed in play"
                } else {
                    "left the sheet"
                }
            );
            if stone.in_play {
                let end = *preview.points.last().unwrap();
                assert!(
                    end.distance(stone.pos) < 0.1,
                    "power {power}: preview {end:?} vs real {:?}",
                    stone.pos
                );
            }
        }
    }

    #[test]
    fn preview_matches_the_real_unswept_throw() {
        let sim = CurlingSim::new();
        let s = shot(0.04, 0.55, -1.0);
        let preview = sim.predict(s);
        assert_eq!(preview.outcome, PreviewOutcome::Stops);
        let mut real = sim.clone();
        throw_and_rest(&mut real, s);
        let end = *preview.points.last().unwrap();
        assert!(
            end.distance(last_stone(&real).pos) < 0.25,
            "preview {end:?} vs real {:?}",
            last_stone(&real).pos
        );
    }
}
