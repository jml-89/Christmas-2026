//! Pure simulation for "Not a Creature Was Stirring".
//!
//! Santa crosses the room on his own. The player's only verb is *stop*: one tap freezes him
//! mid-step, the next lets him go. Anything that looks at him while he is still moving catches
//! him — so every tap is a timing call against a twitching ear or a sweeping flashlight.
//!
//! Momentum is the spice: the longer Santa walks, the faster he scurries; the faster he
//! scurries, the longer he skids when told to stop and the louder the bells on his sack jingle.

use std::f32::consts::TAU;

use engine::sim::Rng;

use crate::levels::{LevelId, LevelSpec, WatcherKind, WatcherSpec};

pub const START_COOKIES: u8 = 3;

/// Careful first steps after a standstill.
pub const TIPTOE_SPEED: f32 = 1.0;
/// Flat-out scurry once he has built up nerve.
pub const SCURRY_SPEED: f32 = 2.4;
/// Seconds of tiptoeing before he starts to speed up.
pub const RAMP_DELAY: f32 = 0.55;
pub const RAMP_ACCEL: f32 = 1.0;
const START_ACCEL: f32 = 11.0;
/// Deceleration when told to freeze: a tiptoe stops almost dead, a scurry skids.
pub const BRAKE: f32 = 10.0;
/// How much harder a flat-out scurry is to stop: the brake fades to BRAKE / (1 + SKID_GAIN).
pub const SKID_GAIN: f32 = 0.65;

/// Deceleration available when the freeze was called at `speed`.
pub fn brake_from(speed: f32) -> f32 {
    let hurry = ((speed - TIPTOE_SPEED) / (SCURRY_SPEED - TIPTOE_SPEED)).clamp(0.0, 1.0);
    BRAKE / (1.0 + SKID_GAIN * hurry)
}
/// Below this speed Santa passes for a Christmas decoration.
pub const MOVING_EPS: f32 = 0.25;
/// How long a watcher must see him moving before the game is up.
pub const GRACE: f32 = 0.12;
/// Stopping from above this speed sets the sack bells jingling.
pub const JINGLE_SPEED: f32 = 2.15;

/// Seconds Santa can hold a pose before his balance starts to go.
pub const WOBBLE_START: f32 = 5.0;
/// ...and how long until he has to take a stumbling step.
pub const WOBBLE_FALL: f32 = 8.0;
const STUMBLE_TIME: f32 = 0.4;
const STUMBLE_SPEED: f32 = 1.0;

const CLOSE_WINDOW: f32 = 0.45;
/// A freeze only counts as nerve if it ended at least this much honest walking.
const EARNED_WALK: f32 = 0.4;
/// Each watcher pays out at most this many close calls (and getaways) per run: no farming.
const PAYOUTS_PER_WATCHER: u8 = 3;

/// Repeat business with the same watcher pays less each time: 100%, 50%, 25%.
fn taper(paid: u8) -> f32 {
    0.5_f32.powi(paid as i32)
}
const SLICK_WINDOW: f32 = 0.4;
const CAUGHT_TIME: f32 = 1.7;
const DELIVER_TIME: f32 = 2.2;
const INVESTIGATE_TIME: f32 = 1.6;
const STRIDE: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Sneaking,
    Frozen,
    /// Lost his balance after holding a pose too long: a forced, noisy step.
    Stumbling,
    Caught,
    Delivering,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gaze {
    Asleep,
    Stirring,
    Alert,
}

/// How dangerous a stretch of floor is right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Threat {
    Clear,
    Stirring,
    Watching,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LossReason {
    Caught,
    Sunrise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SneakEvent {
    Step {
        scurry: bool,
    },
    Froze {
        loudness: f32,
    },
    Resumed,
    Stirring {
        idx: usize,
    },
    LookStart {
        idx: usize,
    },
    LookEnd {
        idx: usize,
    },
    DoubleTake {
        idx: usize,
    },
    Investigate {
        idx: usize,
    },
    /// Froze a heartbeat before the look landed.
    CloseCall {
        points: u32,
        combo: u32,
    },
    /// Set off again the instant the coast was clear.
    Slick {
        points: u32,
        combo: u32,
    },
    ZoneCleared {
        idx: usize,
        ghosted: bool,
        points: u32,
    },
    Wobble,
    Stumble,
    /// `skidding`: he had already been told to freeze but was still sliding.
    Caught {
        idx: usize,
        cookies_left: u8,
        skidding: bool,
    },
    Respawned,
    Arrived,
    Finished {
        won: bool,
        stars: u8,
        reason: Option<LossReason>,
        time_bonus: u32,
        cookie_bonus: u32,
    },
}

#[derive(Clone, Debug)]
pub struct Watcher {
    pub spec: WatcherSpec,
    pub state: Gaze,
    pub timer: f32,
    /// Kid: where the pool of light is on the floor.
    pub beam_x: f32,
    pub beam_v: f32,
    beam_phase: f32,
    /// Kid: seconds left pointing the light at a noise.
    pub investigate: f32,
    investigate_x: f32,
    look_bonus: f32,
    next_telegraph: f32,
    /// Seconds since the last state change (drives animation).
    pub state_age: f32,
    was_seeing: bool,
    cleared: bool,
    froze_inside: bool,
    /// This look was provoked by a noise, so freezing before it is no feat.
    noise_woken: bool,
    /// Cat: eyes only half shut — a double-take is coming.
    pub peeking: bool,
    phews_paid: u8,
    slicks_paid: u8,
}

impl Watcher {
    fn new(spec: WatcherSpec, rng: &mut Rng) -> Self {
        let mut w = Self {
            spec,
            state: Gaze::Asleep,
            timer: 0.0,
            beam_x: spec.zone_mid(),
            beam_v: 0.0,
            beam_phase: spec.phase,
            investigate: 0.0,
            investigate_x: 0.0,
            look_bonus: 0.0,
            next_telegraph: spec.telegraph,
            state_age: 0.0,
            was_seeing: false,
            cleared: false,
            froze_inside: false,
            noise_woken: false,
            peeking: false,
            phews_paid: 0,
            slicks_paid: 0,
        };
        w.settle(rng);
        if spec.first_sleep > 0.0 {
            w.timer = spec.first_sleep;
        }
        w
    }

    /// Back to sleep with a fresh timer (level start and after Santa is sent back).
    fn settle(&mut self, rng: &mut Rng) {
        self.was_seeing = false;
        self.noise_woken = false;
        self.peeking = false;
        self.investigate = 0.0;
        self.look_bonus = 0.0;
        self.next_telegraph = self.spec.telegraph;
        self.state_age = 0.0;
        if self.spec.kind == WatcherKind::Kid {
            self.state = Gaze::Alert;
            self.beam_x = self.sweep_x();
            self.beam_v = 0.0;
        } else {
            self.state = Gaze::Asleep;
            self.timer = rng.range_f32(self.spec.sleep.0, self.spec.sleep.1);
        }
    }

    /// Where the sweep will have carried the pool of light `ahead` seconds from now.
    pub fn beam_in(&self, ahead: f32) -> f32 {
        if self.investigate > ahead {
            return self.beam_x;
        }
        let phase = self.beam_phase + TAU / self.spec.sweep_period * ahead;
        self.spec.zone_mid() + self.sweep_amp() * phase.sin()
    }

    fn sweep_amp(&self) -> f32 {
        (self.spec.zone.1 - self.spec.zone.0) * 0.5 - self.spec.beam_half
    }

    fn sweep_x(&self) -> f32 {
        self.spec.zone_mid() + self.sweep_amp() * self.beam_phase.sin()
    }

    /// Is this watcher looking at floor position `x` right now?
    pub fn sees(&self, x: f32) -> bool {
        match self.spec.kind {
            WatcherKind::Kid => (x - self.beam_x).abs() < self.spec.beam_half,
            _ => self.state == Gaze::Alert && x > self.spec.zone.0 && x < self.spec.zone.1,
        }
    }

    /// Threat this watcher poses to floor position `x`.
    pub fn threat_at(&self, x: f32) -> Threat {
        match self.spec.kind {
            WatcherKind::Kid => {
                let d = (x - self.beam_x).abs();
                if d < self.spec.beam_half {
                    Threat::Watching
                } else if d < self.spec.beam_half + 1.3 {
                    Threat::Stirring
                } else {
                    Threat::Clear
                }
            }
            _ => {
                if x <= self.spec.zone.0 || x >= self.spec.zone.1 {
                    Threat::Clear
                } else {
                    match self.state {
                        Gaze::Asleep => Threat::Clear,
                        Gaze::Stirring => Threat::Stirring,
                        Gaze::Alert => Threat::Watching,
                    }
                }
            }
        }
    }

    fn set_state(&mut self, state: Gaze) {
        self.state = state;
        self.state_age = 0.0;
    }

    fn step(&mut self, idx: usize, dt: f32, rng: &mut Rng, events: &mut Vec<SneakEvent>) {
        self.state_age += dt;
        if self.spec.kind == WatcherKind::Kid {
            self.beam_phase = (self.beam_phase + TAU / self.spec.sweep_period * dt) % TAU;
            let lo = self.spec.zone.0 + self.spec.beam_half;
            let hi = self.spec.zone.1 - self.spec.beam_half;
            let target = if self.investigate > 0.0 {
                self.investigate -= dt;
                // A beat of "what was that?" before the light swings over.
                if self.investigate > INVESTIGATE_TIME - 0.35 {
                    self.beam_x
                } else {
                    self.investigate_x.clamp(lo, hi)
                }
            } else {
                self.sweep_x()
            };
            let max_step = if self.investigate > 0.0 { 4.0 } else { 7.0 } * dt;
            let prev = self.beam_x;
            self.beam_x += (target - self.beam_x).clamp(-max_step, max_step);
            self.beam_v = (self.beam_x - prev) / dt;
            return;
        }
        self.timer -= dt;
        if self.timer > 0.0 {
            return;
        }
        match self.state {
            Gaze::Asleep => {
                self.peeking = false;
                self.set_state(Gaze::Stirring);
                self.timer = self.next_telegraph;
                self.next_telegraph = self.spec.telegraph;
                events.push(SneakEvent::Stirring { idx });
            }
            Gaze::Stirring => {
                self.set_state(Gaze::Alert);
                self.timer = rng.range_f32(self.spec.look.0, self.spec.look.1) + self.look_bonus;
                self.look_bonus = 0.0;
                events.push(SneakEvent::LookStart { idx });
            }
            Gaze::Alert => {
                self.set_state(Gaze::Asleep);
                self.noise_woken = false;
                events.push(SneakEvent::LookEnd { idx });
                if self.spec.fakeout > 0.0 && rng.next_f32() < self.spec.fakeout {
                    // Double-take: eyes barely shut before they snap open again.
                    self.timer = 0.45;
                    self.peeking = true;
                    self.next_telegraph = (self.spec.telegraph * 0.7).max(0.4);
                    events.push(SneakEvent::DoubleTake { idx });
                } else {
                    self.timer = rng.range_f32(self.spec.sleep.0, self.spec.sleep.1);
                }
            }
        }
    }

    /// React to a noise at `x` that carries `radius` metres.
    fn hear(&mut self, idx: usize, x: f32, radius: f32, events: &mut Vec<SneakEvent>) {
        match self.spec.kind {
            WatcherKind::Cat => {}
            WatcherKind::Dog => {
                if (self.spec.x - x).abs() > radius {
                    return;
                }
                match self.state {
                    Gaze::Asleep => {
                        self.set_state(Gaze::Stirring);
                        self.timer = self.spec.telegraph.min(0.4);
                        self.look_bonus = 0.8;
                        self.noise_woken = true;
                        events.push(SneakEvent::Stirring { idx });
                    }
                    Gaze::Stirring => self.look_bonus = 0.8,
                    Gaze::Alert => self.timer = (self.timer + 0.7).min(3.0),
                }
            }
            WatcherKind::Kid => {
                if x > self.spec.zone.0 - radius && x < self.spec.zone.1 + radius {
                    self.investigate = INVESTIGATE_TIME;
                    self.investigate_x = x;
                    events.push(SneakEvent::Investigate { idx });
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct SneakSim {
    pub level: LevelId,
    pub spec: LevelSpec,
    pub watchers: Vec<Watcher>,
    pub mode: Mode,

    pub x: f32,
    pub speed: f32,
    /// Seconds of uninterrupted walking (drives the tiptoe → scurry ramp).
    pub walk_time: f32,
    /// Distance-driven walk cycle phase, in strides.
    pub stride: f32,
    /// Seconds since the last freeze command.
    pub freeze_age: f32,
    /// Seconds spent holding the current pose (decays while walking).
    pub hold_time: f32,
    /// Which silly pose he struck this time.
    pub pose: u8,
    /// Swing of the sack on his back (radians) and its angular velocity.
    pub sack_angle: f32,
    pub sack_vel: f32,
    /// Seconds a watcher has seen him moving.
    pub exposure: f32,
    /// Brake strength locked in at the moment of the freeze.
    brake: f32,
    mode_timer: f32,
    /// Who caught him, for the camera and the sound effects.
    pub caught_by: Option<usize>,

    pub cookies: u8,
    pub time_left: f32,
    pub elapsed: f32,
    pub score: u32,
    pub combo: u32,
    pub best_combo: u32,
    pub close_calls: u32,
    pub checkpoint: f32,
    pub won: bool,
    pub stars: u8,
    pub loss: Option<LossReason>,

    seen_this_freeze: bool,
    close_awarded: bool,
    /// The current freeze ended a real stretch of walking (not a stutter-step).
    earned_freeze: bool,
    /// Who looked at him during this freeze.
    seen_by_idx: Option<usize>,
    /// Just sent back to a hiding place: the clock and his balance wait for the next tap.
    pub resting: bool,
    unseen_age: f32,
    wobble_warned: bool,
    attempts: u32,
    rng: Rng,
    events: Vec<SneakEvent>,
}

impl SneakSim {
    pub fn new(level: LevelId) -> Self {
        Self::with_seed(level, 0)
    }

    /// `salt` varies the creatures' timing between attempts without touching the layout.
    pub fn with_seed(level: LevelId, salt: u64) -> Self {
        let spec = level.spec();
        let mut rng = Rng::new(spec.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let watchers = spec.watchers.iter().map(|w| Watcher::new(*w, &mut rng)).collect();
        Self {
            level,
            watchers,
            mode: Mode::Frozen,
            x: 0.0,
            speed: 0.0,
            walk_time: 0.0,
            stride: 0.0,
            freeze_age: 10.0,
            hold_time: 0.0,
            pose: 0,
            sack_angle: 0.0,
            sack_vel: 0.0,
            exposure: 0.0,
            brake: BRAKE,
            mode_timer: 0.0,
            caught_by: None,
            cookies: START_COOKIES,
            time_left: spec.time_limit,
            elapsed: 0.0,
            score: 0,
            combo: 0,
            best_combo: 0,
            close_calls: 0,
            checkpoint: 0.0,
            won: false,
            stars: 0,
            loss: None,
            seen_this_freeze: false,
            close_awarded: false,
            earned_freeze: false,
            seen_by_idx: None,
            resting: false,
            unseen_age: 10.0,
            wobble_warned: false,
            attempts: 0,
            rng,
            events: Vec::new(),
            spec,
        }
    }

    pub fn drain_events(&mut self) -> Vec<SneakEvent> {
        std::mem::take(&mut self.events)
    }

    /// True until the player's very first tap of the run: the clock waits in the hearth.
    pub fn waiting_to_start(&self) -> bool {
        self.mode == Mode::Frozen && self.x == 0.0 && self.attempts == 0
    }

    pub fn is_moving(&self) -> bool {
        self.speed > MOVING_EPS
    }

    pub fn is_frozen(&self) -> bool {
        self.mode == Mode::Frozen
    }

    /// 0 = rock steady, 1 = about to topple.
    pub fn wobble(&self) -> f32 {
        ((self.hold_time - WOBBLE_START) / (WOBBLE_FALL - WOBBLE_START)).clamp(0.0, 1.0)
    }

    /// 0 = tiptoe, 1 = flat-out scurry.
    pub fn hurry(&self) -> f32 {
        ((self.speed - TIPTOE_SPEED) / (SCURRY_SPEED - TIPTOE_SPEED)).clamp(0.0, 1.0)
    }

    /// Would stopping right now set the bells jingling?
    pub fn jingle_risk(&self) -> bool {
        self.mode == Mode::Sneaking && self.speed > JINGLE_SPEED
    }

    /// The worst threat covering floor position `x`.
    pub fn threat_at(&self, x: f32) -> Threat {
        self.watchers
            .iter()
            .map(|w| w.threat_at(x))
            .max()
            .unwrap_or(Threat::Clear)
    }

    /// The worst threat on the stretch Santa is standing on or about to step into.
    pub fn threat_ahead(&self) -> Threat {
        self.threat_at(self.x).max(self.threat_at(self.x + 0.6))
    }

    /// Freeze if sneaking, set off again if frozen. Returns true if the tap did anything.
    pub fn tap(&mut self) -> bool {
        match self.mode {
            Mode::Sneaking => self.freeze(),
            Mode::Frozen => self.resume(),
            _ => false,
        }
    }

    pub fn freeze(&mut self) -> bool {
        if self.mode != Mode::Sneaking {
            return false;
        }
        self.mode = Mode::Frozen;
        self.brake = brake_from(self.speed);
        self.freeze_age = 0.0;
        self.seen_this_freeze = false;
        self.seen_by_idx = None;
        self.close_awarded = false;
        self.earned_freeze = self.walk_time >= EARNED_WALK;
        self.pose = (self.rng.next_u64() % 4) as u8;
        let loudness = ((self.speed - JINGLE_SPEED) / (SCURRY_SPEED - JINGLE_SPEED)).clamp(0.0, 1.0);
        let loudness = if self.speed > JINGLE_SPEED {
            0.35 + 0.65 * loudness
        } else {
            0.0
        };
        if loudness > 0.0 {
            // Jingling is the opposite of nerve: it dents the streak and forfeits the close call.
            self.combo /= 2;
            self.close_awarded = true;
            self.make_noise(3.0 + 3.5 * loudness);
        }
        let x = self.x;
        for w in &mut self.watchers {
            if x > w.spec.zone.0 && x < w.spec.zone.1 {
                w.froze_inside = true;
            }
        }
        self.events.push(SneakEvent::Froze { loudness });
        true
    }

    pub fn resume(&mut self) -> bool {
        if self.mode != Mode::Frozen {
            return false;
        }
        self.mode = Mode::Sneaking;
        self.walk_time = 0.0;
        self.attempts = self.attempts.max(1);
        self.resting = false;
        let watched = self.watchers.iter().any(|w| w.sees(self.x));
        if let Some(idx) = self.seen_by_idx {
            let w = &self.watchers[idx];
            let payable = w.slicks_paid < PAYOUTS_PER_WATCHER && w.investigate <= 0.0;
            if self.earned_freeze && payable && !watched && self.unseen_age < SLICK_WINDOW {
                let share = taper(w.slicks_paid);
                self.watchers[idx].slicks_paid += 1;
                let closeness = 1.0 - self.unseen_age / SLICK_WINDOW;
                self.bump_combo();
                let points = round10((30.0 + 90.0 * closeness) * share) * self.multiplier();
                self.score += points;
                self.events.push(SneakEvent::Slick {
                    points,
                    combo: self.combo,
                });
            }
        }
        self.seen_by_idx = None;
        self.seen_this_freeze = false;
        self.events.push(SneakEvent::Resumed);
        true
    }

    fn bump_combo(&mut self) {
        self.combo += 1;
        self.best_combo = self.best_combo.max(self.combo);
    }

    fn multiplier(&self) -> u32 {
        self.combo.clamp(1, 3)
    }

    fn make_noise(&mut self, radius: f32) {
        let x = self.x;
        for (idx, w) in self.watchers.iter_mut().enumerate() {
            w.hear(idx, x, radius, &mut self.events);
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        self.step_sack(dt, 0.0);
        match self.mode {
            Mode::Finished => return,
            Mode::Caught => {
                self.mode_timer -= dt;
                for w in &mut self.watchers {
                    w.state_age += dt;
                }
                if self.mode_timer <= 0.0 {
                    if self.cookies == 0 {
                        self.finish(false, Some(LossReason::Caught));
                    } else {
                        self.respawn();
                    }
                }
                return;
            }
            Mode::Delivering => {
                self.mode_timer -= dt;
                if self.mode_timer <= 0.0 {
                    self.finish(true, None);
                }
                return;
            }
            _ => {}
        }
        if self.waiting_to_start() {
            return;
        }

        if !self.resting {
            self.time_left -= dt;
        }
        if self.time_left <= 0.0 {
            self.time_left = 0.0;
            self.finish(false, Some(LossReason::Sunrise));
            return;
        }

        // --- Santa ---
        let prev_speed = self.speed;
        self.freeze_age += dt;
        match self.mode {
            Mode::Sneaking => {
                self.walk_time += dt;
                let target = if self.walk_time < RAMP_DELAY {
                    TIPTOE_SPEED
                } else {
                    (TIPTOE_SPEED + RAMP_ACCEL * (self.walk_time - RAMP_DELAY)).min(SCURRY_SPEED)
                };
                self.speed = if self.speed < target {
                    (self.speed + START_ACCEL * dt).min(target)
                } else {
                    // Set off again mid-skid: he is still shedding the speed he had, no faster
                    // than the skid itself was.
                    (self.speed - self.brake * dt).max(target)
                };
                self.hold_time = (self.hold_time - 3.0 * dt).max(0.0);
                self.wobble_warned = self.hold_time > WOBBLE_START;
            }
            Mode::Frozen => {
                self.speed = (self.speed - self.brake * dt).max(0.0);
                if self.speed == 0.0 && !self.resting {
                    self.hold_time += dt;
                    if self.hold_time > WOBBLE_START && !self.wobble_warned {
                        self.wobble_warned = true;
                        self.events.push(SneakEvent::Wobble);
                    }
                    // Nobody topples while being stared at: adrenaline holds the pose.
                    let watched = self.watchers.iter().any(|w| w.sees(self.x));
                    if watched {
                        // ...and he gets his balance back for a moment once the stare lifts.
                        self.hold_time = self.hold_time.min(WOBBLE_START + 0.5);
                    }
                    if self.hold_time >= WOBBLE_FALL {
                        self.mode = Mode::Stumbling;
                        self.mode_timer = STUMBLE_TIME;
                        self.combo = 0;
                        self.make_noise(5.0);
                        self.events.push(SneakEvent::Stumble);
                    }
                }
            }
            Mode::Stumbling => {
                self.speed = STUMBLE_SPEED;
                self.mode_timer -= dt;
                if self.mode_timer <= 0.0 {
                    self.mode = Mode::Frozen;
                    // A stumbling step is slow: it stops dead, whatever the last skid was like.
                    self.brake = BRAKE;
                    self.freeze_age = 0.0;
                    self.close_awarded = true;
                    self.hold_time = WOBBLE_START * 0.5;
                    self.wobble_warned = false;
                }
            }
            _ => {}
        }
        self.x += self.speed * dt;
        if self.speed > 0.0 {
            let before = self.stride.floor();
            self.stride += self.speed * dt / STRIDE;
            if self.stride.floor() > before {
                self.events.push(SneakEvent::Step {
                    scurry: self.speed > JINGLE_SPEED,
                });
            }
        }
        self.step_sack(0.0, (self.speed - prev_speed) / dt);

        // --- Watchers ---
        for (idx, w) in self.watchers.iter_mut().enumerate() {
            w.step(idx, dt, &mut self.rng, &mut self.events);
        }

        // --- Detection ---
        // "Moving" means trying to move: a step that has barely started still counts, so
        // drumming on the button under a stare gets him nowhere.
        let moving = self.is_moving() || (self.mode == Mode::Sneaking && self.speed > 0.05);
        let mut seen_by = None;
        for idx in 0..self.watchers.len() {
            let sees = self.watchers[idx].sees(self.x);
            let rising = sees && !self.watchers[idx].was_seeing;
            self.watchers[idx].was_seeing = sees;
            if !sees {
                continue;
            }
            seen_by.get_or_insert(idx);
            let w = &self.watchers[idx];
            if rising
                && self.mode == Mode::Frozen
                && !moving
                && self.earned_freeze
                && !self.close_awarded
                && !w.noise_woken
                && w.investigate <= 0.0
                && w.phews_paid < PAYOUTS_PER_WATCHER
                && self.freeze_age < CLOSE_WINDOW
            {
                let share = taper(w.phews_paid);
                self.watchers[idx].phews_paid += 1;
                self.close_awarded = true;
                self.close_calls += 1;
                self.bump_combo();
                let closeness = 1.0 - self.freeze_age / CLOSE_WINDOW;
                let points = round10((40.0 + 160.0 * closeness) * share) * self.multiplier();
                self.score += points;
                self.events.push(SneakEvent::CloseCall {
                    points,
                    combo: self.combo,
                });
            }
        }
        if let Some(idx) = seen_by {
            self.unseen_age = 0.0;
            if self.mode == Mode::Frozen {
                self.seen_this_freeze = true;
                self.seen_by_idx = Some(idx);
            }
            if moving {
                self.exposure += dt;
                if self.exposure >= GRACE {
                    self.get_caught(idx);
                    return;
                }
            }
            // No forgiveness while the stare lasts: glimpses add up.
        } else {
            self.unseen_age += dt;
            self.exposure = (self.exposure - dt).max(0.0);
        }

        // --- Progress ---
        for (idx, w) in self.watchers.iter_mut().enumerate() {
            // A skid or a stumble that carries him into a zone leaves him standing in it just
            // the same as a freeze called inside it.
            if self.mode == Mode::Frozen && self.x > w.spec.zone.0 && self.x < w.spec.zone.1 {
                w.froze_inside = true;
            }
            if !w.cleared && self.x >= w.spec.zone.1 {
                w.cleared = true;
                let ghosted = !w.froze_inside;
                let points = if ghosted { 250 } else { 100 };
                self.score += points;
                self.events.push(SneakEvent::ZoneCleared { idx, ghosted, points });
            }
        }
        for &s in &self.spec.safe_spots {
            if self.x >= s && s > self.checkpoint {
                self.checkpoint = s;
            }
        }
        if self.x >= self.spec.goal_x {
            self.x = self.spec.goal_x;
            self.speed = 0.0;
            self.mode = Mode::Delivering;
            self.mode_timer = DELIVER_TIME;
            self.events.push(SneakEvent::Arrived);
        }
    }

    /// Damped pendulum for the sack: it lags behind when Santa lurches and swings on when he stops.
    fn step_sack(&mut self, dt: f32, accel: f32) {
        if dt > 0.0 {
            let k = 46.0;
            let c = 3.4;
            self.sack_vel += (-k * self.sack_angle - c * self.sack_vel) * dt;
            self.sack_angle = (self.sack_angle + self.sack_vel * dt).clamp(-1.1, 1.1);
        } else {
            // Impulse from Santa's own acceleration (called once per step with dt folded in).
            self.sack_vel -= accel * 0.011;
        }
    }

    fn get_caught(&mut self, idx: usize) {
        let skidding = self.mode == Mode::Frozen;
        self.mode = Mode::Caught;
        self.mode_timer = CAUGHT_TIME;
        self.speed = 0.0;
        self.exposure = 0.0;
        self.combo = 0;
        self.cookies = self.cookies.saturating_sub(1);
        self.caught_by = Some(idx);
        let x = self.x;
        for w in &mut self.watchers {
            if x > w.spec.zone.0 && x < w.spec.zone.1 {
                w.froze_inside = true;
            }
        }
        // Everyone nearby sits bolt upright.
        let w = &mut self.watchers[idx];
        if w.spec.kind != WatcherKind::Kid {
            w.set_state(Gaze::Alert);
            w.timer = CAUGHT_TIME;
        } else {
            w.investigate = CAUGHT_TIME;
            w.investigate_x = self.x;
        }
        self.events.push(SneakEvent::Caught {
            idx,
            cookies_left: self.cookies,
            skidding,
        });
    }

    fn respawn(&mut self) {
        self.attempts += 1;
        self.x = self.checkpoint;
        self.speed = 0.0;
        self.mode = Mode::Frozen;
        self.freeze_age = 10.0;
        self.hold_time = 0.0;
        self.wobble_warned = false;
        self.close_awarded = true;
        self.earned_freeze = false;
        self.seen_by_idx = None;
        self.resting = true;
        self.seen_this_freeze = false;
        self.caught_by = None;
        for w in &mut self.watchers {
            w.settle(&mut self.rng);
        }
        self.events.push(SneakEvent::Respawned);
    }

    fn finish(&mut self, won: bool, reason: Option<LossReason>) {
        self.mode = Mode::Finished;
        self.won = won;
        self.loss = reason;
        let (mut time_bonus, mut cookie_bonus) = (0, 0);
        if won {
            time_bonus = round10(self.time_left * 50.0);
            cookie_bonus = self.cookies as u32 * 300;
            self.score += time_bonus + cookie_bonus;
            let brisk = self.time_left >= self.spec.time_limit * 0.36;
            self.stars = if self.cookies == START_COOKIES && brisk {
                3
            } else if self.cookies >= START_COOKIES - 1 {
                2
            } else {
                1
            };
        }
        self.events.push(SneakEvent::Finished {
            won,
            stars: self.stars,
            reason,
            time_bonus,
            cookie_bonus,
        });
    }

    /// What a sensible sneak would do this instant: `true` = be frozen.
    /// `nerve` in 0..1 trims the safety margins (1 = cuts it as fine as possible) and `reaction`
    /// is how late the sneak's hands are, so it can lead the things it is able to see coming.
    pub fn advice(&self, nerve: f32, reaction: f32) -> bool {
        let margin = 0.5 - 0.4 * nerve.clamp(0.0, 1.0);
        let walking = self.mode == Mode::Sneaking;
        // He is still picking up pace while my hands catch up.
        let v = if walking {
            (self.speed.max(TIPTOE_SPEED) + RAMP_ACCEL * reaction).min(SCURRY_SPEED)
        } else {
            TIPTOE_SPEED
        };
        let brake = brake_from(v);
        let stop_time = reaction + v / brake;
        let stop_dist = v * reaction + v * v / (2.0 * brake);
        for w in &self.watchers {
            match w.spec.kind {
                WatcherKind::Kid => {
                    let reach = w.spec.beam_half + margin;
                    // The light is swinging over to a noise I just made: play statue.
                    if w.investigate > 0.0 && (self.x - w.investigate_x).abs() < reach + 0.8 {
                        return true;
                    }
                    if walking {
                        // Stop if carrying on means meeting the light before I could halt.
                        let horizon = stop_time + 0.25;
                        for i in 0..=8 {
                            let t = horizon * i as f32 / 8.0;
                            let sx = self.x + (v * t).min(stop_dist + 0.1);
                            if (sx - w.beam_in(t)).abs() < reach {
                                return true;
                            }
                        }
                    } else {
                        // Stay put unless there is room for a few clear steps.
                        for i in 0..=10 {
                            let t = (reaction + 0.7) * i as f32 / 10.0;
                            let sx = self.x + TIPTOE_SPEED * (t - reaction).max(0.0);
                            if (sx - w.beam_in(t)).abs() < reach {
                                return true;
                            }
                        }
                    }
                }
                _ => {
                    if w.state == Gaze::Asleep {
                        continue;
                    }
                    if self.x + stop_dist + margin > w.spec.zone.0 && self.x < w.spec.zone.1 {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn round10(v: f32) -> u32 {
    ((v / 10.0).round() as u32) * 10
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn run(sim: &mut SneakSim, secs: f32) {
        let steps = (secs / DT).round() as usize;
        for _ in 0..steps {
            sim.step(DT);
        }
    }

    /// A room with nobody in it but the listed watchers.
    fn room(watchers: Vec<WatcherSpec>) -> SneakSim {
        let mut sim = SneakSim::new(LevelId::Cottage);
        sim.spec.watchers = watchers.clone();
        sim.spec.safe_spots = vec![0.0];
        let mut rng = Rng::new(7);
        sim.watchers = watchers.iter().map(|w| Watcher::new(*w, &mut rng)).collect();
        sim
    }

    fn test_dog() -> WatcherSpec {
        LevelId::Cottage.spec().watchers[0]
    }

    /// Plays with a fixed reaction delay; returns the finished sim.
    fn play_bot(level: LevelId, salt: u64, reaction: f32, nerve: f32) -> SneakSim {
        let mut sim = SneakSim::with_seed(level, salt);
        let delay = (reaction / DT).round() as usize;
        let mut wants = std::collections::VecDeque::new();
        sim.tap();
        for _ in 0..(200.0 / DT) as usize {
            wants.push_back(sim.advice(nerve, reaction));
            if wants.len() > delay {
                let want = wants.pop_front().unwrap();
                if want != sim.is_frozen() && matches!(sim.mode, Mode::Sneaking | Mode::Frozen) {
                    sim.tap();
                }
            }
            let (pm, ps, ph) = (sim.mode, sim.speed, sim.hold_time);
            sim.step(DT);
            if std::env::var("SN_TRACE").is_ok() && sim.mode == Mode::Caught && pm != Mode::Caught {
                let i = sim.caught_by.unwrap();
                println!(
                    "  caught {level:?} salt {salt} by #{i} {:?} at x={:.2} mode {pm:?} speed {ps:.2} hold {ph:.1}",
                    sim.watchers[i].spec.kind, sim.x
                );
            }
            if sim.mode == Mode::Finished {
                break;
            }
        }
        sim
    }

    #[test]
    fn clock_waits_for_the_first_tap() {
        let mut sim = SneakSim::new(LevelId::Cottage);
        run(&mut sim, 3.0);
        assert_eq!(sim.x, 0.0);
        assert_eq!(sim.time_left, sim.spec.time_limit);
        assert!(sim.tap());
        run(&mut sim, 1.0);
        assert!(sim.x > 1.0);
        assert!(sim.time_left < sim.spec.time_limit);
    }

    #[test]
    fn empty_room_is_a_stroll_to_the_tree() {
        let mut sim = room(vec![]);
        sim.tap();
        run(&mut sim, 20.0);
        assert_eq!(sim.mode, Mode::Finished);
        assert!(sim.won);
        assert_eq!(sim.stars, 3);
    }

    #[test]
    fn santa_builds_speed_and_skids_further_from_a_scurry() {
        let mut slow = room(vec![]);
        slow.tap();
        run(&mut slow, 0.4);
        assert!((slow.speed - TIPTOE_SPEED).abs() < 0.01);
        let x0 = slow.x;
        slow.tap();
        run(&mut slow, 0.5);
        let slow_skid = slow.x - x0;

        let mut fast = room(vec![]);
        fast.tap();
        run(&mut fast, 2.5);
        assert!((fast.speed - SCURRY_SPEED).abs() < 0.01);
        let x0 = fast.x;
        fast.tap();
        run(&mut fast, 0.5);
        let fast_skid = fast.x - x0;

        assert_eq!(slow.speed, 0.0);
        assert_eq!(fast.speed, 0.0);
        assert!(fast_skid > slow_skid * 3.0, "skid {fast_skid} vs {slow_skid}");
    }

    #[test]
    fn a_frozen_santa_is_just_a_decoration() {
        let mut sim = room(vec![test_dog()]);
        sim.tap();
        run(&mut sim, 0.1);
        sim.x = 7.0;
        sim.tap();
        run(&mut sim, 0.3);
        sim.watchers[0].state = Gaze::Alert;
        sim.watchers[0].timer = 2.0;
        run(&mut sim, 1.5);
        assert_eq!(sim.mode, Mode::Frozen);
        assert_eq!(sim.cookies, START_COOKIES);
    }

    #[test]
    fn moving_under_a_stare_gets_caught_after_the_grace_period() {
        let mut sim = room(vec![test_dog()]);
        sim.tap();
        run(&mut sim, 0.1);
        sim.x = 6.0;
        sim.watchers[0].state = Gaze::Alert;
        sim.watchers[0].timer = 2.0;
        run(&mut sim, GRACE * 0.5);
        assert_eq!(sim.mode, Mode::Sneaking, "the grace period forgives a blink");
        run(&mut sim, GRACE);
        assert_eq!(sim.mode, Mode::Caught);
        assert_eq!(sim.cookies, START_COOKIES - 1);
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(e, SneakEvent::Caught { idx: 0, .. })));
    }

    #[test]
    fn tiptoe_stop_beats_the_grace_period_but_a_scurry_skid_does_not() {
        for (walk, expect_caught) in [(0.4, false), (2.6, true)] {
            let mut sim = room(vec![test_dog()]);
            sim.watchers[0].timer = 100.0;
            sim.tap();
            run(&mut sim, walk);
            sim.x = 6.0;
            // The look lands and the player reacts on the very same frame.
            sim.watchers[0].state = Gaze::Alert;
            sim.watchers[0].timer = 2.0;
            sim.tap();
            run(&mut sim, 1.0);
            assert_eq!(sim.mode == Mode::Caught, expect_caught, "walked {walk}s");
        }
    }

    #[test]
    fn jingling_bells_wake_the_dog() {
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        sim.tap();
        run(&mut sim, 2.6);
        sim.x = 6.0;
        assert!(sim.jingle_risk());
        sim.tap();
        let evs = sim.drain_events();
        assert!(
            evs.iter()
                .any(|e| matches!(e, SneakEvent::Froze { loudness } if *loudness > 0.5))
        );
        assert_eq!(sim.watchers[0].state, Gaze::Stirring);
        assert!(sim.watchers[0].timer <= 0.4);

        // A tiptoe stop is silent.
        let mut quiet = room(vec![test_dog()]);
        quiet.watchers[0].timer = 100.0;
        quiet.tap();
        run(&mut quiet, 0.4);
        quiet.x = 6.0;
        quiet.tap();
        assert_eq!(quiet.watchers[0].state, Gaze::Asleep);
    }

    #[test]
    fn freezing_just_in_time_scores_a_close_call_and_leaving_promptly_is_slick() {
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        sim.tap();
        run(&mut sim, 0.5);
        sim.x = 6.0;
        sim.watchers[0].state = Gaze::Stirring;
        sim.watchers[0].timer = 0.2;
        sim.tap();
        run(&mut sim, 0.4);
        assert_eq!(sim.close_calls, 1);
        assert_eq!(sim.combo, 1);
        let after_close = sim.score;
        assert!(after_close >= 40);
        // Wait out the stare, then go the moment it ends.
        while sim.watchers[0].state == Gaze::Alert {
            sim.step(DT);
        }
        run(&mut sim, 0.1);
        sim.tap();
        assert_eq!(sim.combo, 2);
        assert!(sim.score > after_close);
    }

    #[test]
    fn caught_santa_returns_to_his_last_hiding_place_and_three_strikes_end_the_night() {
        let mut sim = SneakSim::new(LevelId::Cottage);
        sim.tap();
        run(&mut sim, 0.1);
        for strike in 1..=3u8 {
            sim.x = 13.0;
            sim.checkpoint = 11.5;
            sim.mode = Mode::Sneaking;
            sim.watchers[1].state = Gaze::Alert;
            sim.watchers[1].timer = 2.0;
            run(&mut sim, 0.3);
            assert_eq!(sim.mode, Mode::Caught);
            assert_eq!(sim.cookies, START_COOKIES - strike);
            run(&mut sim, CAUGHT_TIME + 0.1);
            if strike < 3 {
                assert_eq!(sim.mode, Mode::Frozen);
                assert_eq!(sim.x, 11.5);
                assert!(sim.watchers.iter().all(|w| w.state == Gaze::Asleep));
            }
        }
        assert_eq!(sim.mode, Mode::Finished);
        assert!(!sim.won);
        assert_eq!(sim.loss, Some(LossReason::Caught));
    }

    #[test]
    fn hiding_forever_loses_to_the_sunrise_and_long_poses_wobble() {
        let mut sim = SneakSim::new(LevelId::Cottage);
        sim.tap();
        run(&mut sim, 0.3);
        sim.tap();
        run(&mut sim, WOBBLE_FALL + 0.6);
        let evs = sim.drain_events();
        assert!(evs.contains(&SneakEvent::Wobble));
        assert!(evs.contains(&SneakEvent::Stumble));
        run(&mut sim, 200.0);
        assert_eq!(sim.mode, Mode::Finished);
        assert!(!sim.won);
        // Either the stumbles got him spotted or the sun came up; camping never wins.
        assert!(sim.loss.is_some());
    }

    #[test]
    fn flashlight_sweeps_within_its_zone_and_snaps_to_noise() {
        let spec = LevelId::Townhouse.spec().watchers[0];
        let mut sim = room(vec![spec]);
        sim.tap();
        sim.tap();
        sim.attempts = 1;
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..(10.0 / DT) as usize {
            sim.watchers[0].step(0, DT, &mut Rng::new(1), &mut Vec::new());
            lo = lo.min(sim.watchers[0].beam_x - spec.beam_half);
            hi = hi.max(sim.watchers[0].beam_x + spec.beam_half);
        }
        assert!(lo >= spec.zone.0 - 1e-3 && hi <= spec.zone.1 + 1e-3);
        assert!(hi - lo > (spec.zone.1 - spec.zone.0) * 0.95);

        sim.x = 5.0;
        sim.make_noise(5.0);
        for _ in 0..(1.5 / DT) as usize {
            sim.watchers[0].step(0, DT, &mut Rng::new(1), &mut Vec::new());
        }
        assert!(
            (sim.watchers[0].beam_x - 5.0).abs() < 0.1,
            "beam should point at the noise"
        );
    }

    #[test]
    fn a_sleepwalker_who_never_stops_rarely_reaches_the_tree() {
        for id in LevelId::ALL {
            let mut wins = 0;
            for salt in 0..20 {
                let mut sim = SneakSim::with_seed(id, salt);
                sim.tap();
                for _ in 0..(150.0 / DT) as usize {
                    if sim.mode == Mode::Frozen {
                        sim.tap();
                    }
                    sim.step(DT);
                }
                wins += sim.won as u32;
            }
            assert!(wins <= 2, "{id:?}: walked straight through {wins}/20 times");
        }
    }

    #[test]
    fn the_first_dog_always_stirs_during_the_first_crossing() {
        for salt in 0..10 {
            let mut sim = SneakSim::with_seed(LevelId::Cottage, salt);
            sim.tap();
            while sim.watchers[0].state == Gaze::Asleep {
                sim.step(DT);
            }
            let zone = sim.watchers[0].spec.zone;
            assert!(
                sim.x > zone.0 + 0.5 && sim.x < zone.1 - 3.0,
                "stirred with Santa at {}",
                sim.x
            );
        }
    }

    #[test]
    fn drumming_on_the_button_under_a_stare_gets_caught() {
        // 70 ms of go, 110 ms of stop, forever: the rhythm that used to slip past every look.
        for (go, stop) in [(0.05, 0.1), (0.07, 0.11), (0.067, 0.2)] {
            let mut sim = room(vec![test_dog()]);
            sim.tap();
            run(&mut sim, 0.1);
            sim.x = 6.0;
            sim.watchers[0].state = Gaze::Alert;
            sim.watchers[0].timer = 30.0;
            sim.tap();
            run(&mut sim, 0.5);
            let x0 = sim.x;
            for _ in 0..60 {
                sim.tap();
                run(&mut sim, go);
                sim.tap();
                run(&mut sim, stop);
                if sim.mode == Mode::Caught {
                    break;
                }
            }
            assert_eq!(
                sim.mode,
                Mode::Caught,
                "go {go}s / stop {stop}s crept {} m unseen",
                sim.x - x0
            );
        }
    }

    #[test]
    fn stutter_steps_and_jingles_earn_no_close_calls() {
        // A tap-tap "freeze" with no real walking before it is not nerve.
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        sim.tap();
        run(&mut sim, 0.6);
        sim.x = 6.0;
        sim.tap();
        run(&mut sim, 0.2);
        sim.tap();
        run(&mut sim, 0.07);
        sim.watchers[0].state = Gaze::Stirring;
        sim.watchers[0].timer = 0.15;
        sim.tap();
        run(&mut sim, 0.5);
        assert_eq!(sim.watchers[0].state, Gaze::Alert);
        assert_eq!(sim.close_calls, 0);

        // Waking the dog with the bells and then "bravely" standing still pays nothing either.
        let mut loud = room(vec![test_dog()]);
        loud.watchers[0].timer = 100.0;
        loud.tap();
        run(&mut loud, 2.6);
        loud.x = 6.0;
        loud.combo = 2;
        loud.tap();
        assert_eq!(loud.combo, 1, "a jingle dents the streak");
        run(&mut loud, 1.0);
        assert_eq!(loud.watchers[0].state, Gaze::Alert);
        assert_eq!(loud.close_calls, 0);
        assert_eq!(loud.score, 0);
    }

    #[test]
    fn no_ghost_bonus_for_a_zone_he_was_caught_in() {
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        sim.tap();
        run(&mut sim, 0.1);
        sim.x = 6.0;
        sim.watchers[0].state = Gaze::Alert;
        sim.watchers[0].timer = 1.0;
        run(&mut sim, 0.5);
        assert_eq!(sim.mode, Mode::Caught);
        run(&mut sim, 3.0);
        assert!(sim.resting);
        let clock = sim.time_left;
        run(&mut sim, 9.0);
        assert_eq!(sim.time_left, clock, "the clock waits in the hiding place");
        assert_eq!(sim.mode, Mode::Frozen, "and nobody topples while resting");
        sim.watchers[0].timer = 100.0;
        sim.watchers[0].state = Gaze::Asleep;
        sim.tap();
        sim.drain_events();
        run(&mut sim, 8.0);
        let evs = sim.drain_events();
        assert!(evs.iter().any(|e| matches!(
            e,
            SneakEvent::ZoneCleared {
                ghosted: false,
                points: 100,
                ..
            }
        )));
    }

    #[test]
    fn a_stumble_after_a_hard_stop_is_not_an_automatic_catch() {
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        sim.tap();
        run(&mut sim, 2.6);
        sim.x = 6.0;
        sim.tap();
        // Let the dog's noise-woken look pass, then hold until he topples.
        run(&mut sim, 0.1);
        sim.watchers[0].state = Gaze::Asleep;
        sim.watchers[0].timer = 100.0;
        run(&mut sim, WOBBLE_FALL + 3.0);
        assert!(sim.drain_events().contains(&SneakEvent::Stumble));
        assert_eq!(
            sim.cookies, START_COOKIES,
            "the stumble's own noise must not be a death sentence"
        );
    }

    #[test]
    fn a_second_thought_mid_skid_does_not_shed_the_momentum() {
        let mut plain = room(vec![]);
        plain.tap();
        run(&mut plain, 2.5);
        let x0 = plain.x;
        plain.tap();
        run(&mut plain, 1.0);
        let skid = plain.x - x0;

        // Stop, go, stop, as fast as a finger can drum: he is still the same scurrying Santa.
        let mut drum = room(vec![]);
        drum.tap();
        run(&mut drum, 2.5);
        let x0 = drum.x;
        for _ in 0..3 {
            drum.tap();
            for _ in 0..6 {
                let before = drum.speed;
                drum.step(DT);
                assert!(
                    before - drum.speed <= BRAKE * DT + 1e-4,
                    "lost {} m/s in one step: nothing stops him harder than the brake",
                    before - drum.speed
                );
            }
        }
        run(&mut drum, 1.0);
        assert_eq!(drum.speed, 0.0);
        let drummed = drum.x - x0;
        assert!(
            drummed > skid * 0.75,
            "drumming stopped him in {drummed} m, an honest skid takes {skid} m"
        );
    }

    #[test]
    fn no_ghost_bonus_for_a_zone_he_skidded_into_and_stood_in() {
        let mut sim = room(vec![test_dog()]);
        sim.watchers[0].timer = 100.0;
        let zone = sim.watchers[0].spec.zone;
        sim.tap();
        // A brisk walk, short of the speed that jingles: the dog sleeps through all of it.
        run(&mut sim, 1.6);
        assert!(!sim.jingle_risk());
        sim.x = zone.0 - 0.05;
        sim.tap();
        run(&mut sim, 1.0);
        assert!(sim.speed == 0.0 && sim.x > zone.0 + 0.1, "stopped at {}", sim.x);
        assert_eq!(sim.watchers[0].state, Gaze::Asleep);
        sim.tap();
        sim.drain_events();
        run(&mut sim, 6.0);
        let evs = sim.drain_events();
        assert!(
            evs.iter().any(|e| matches!(
                e,
                SneakEvent::ZoneCleared {
                    ghosted: false,
                    points: 100,
                    ..
                }
            )),
            "{evs:?}"
        );
    }

    #[test]
    fn a_careful_sneak_can_finish_every_house() {
        for id in LevelId::ALL {
            let mut wins = 0;
            for salt in 0..12 {
                let sim = play_bot(id, salt, 0.18, 0.2);
                if sim.won {
                    wins += 1;
                }
            }
            assert!(wins >= 10, "{id:?}: careful bot won only {wins}/12");
        }
    }

    #[test]
    #[ignore = "tuning report: cargo test -p silent-night -- --ignored --nocapture"]
    fn tuning_report() {
        for id in LevelId::ALL {
            for (reaction, nerve) in [(0.10, 0.9), (0.18, 0.5), (0.25, 0.3), (0.33, 0.2), (0.42, 0.0)] {
                let n = 40;
                let (mut wins, mut caught, mut time, mut score, mut stars, mut sunrise) = (0, 0, 0.0, 0, 0, 0);
                for salt in 0..n {
                    let sim = play_bot(id, salt, reaction, nerve);
                    caught += (START_COOKIES - sim.cookies) as u32;
                    if sim.won {
                        wins += 1;
                        time += sim.spec.time_limit - sim.time_left;
                        score += sim.score;
                        stars += sim.stars as u32;
                    } else if sim.loss == Some(LossReason::Sunrise) {
                        sunrise += 1;
                    }
                }
                let w = wins.max(1) as f32;
                println!(
                    "{:<12} react {reaction:.2} nerve {nerve:.1}: win {wins:>2}/{n} sunrise {sunrise:>2} caught/run {:.2} time {:>5.1}/{:.0}s score {:>5.0} stars {:.2}",
                    id.name(),
                    caught as f32 / n as f32,
                    time / w,
                    sim_limit(id),
                    score as f32 / w,
                    stars as f32 / w,
                );
            }
        }
    }

    fn sim_limit(id: LevelId) -> f32 {
        id.spec().time_limit
    }
}
