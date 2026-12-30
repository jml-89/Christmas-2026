//! Pure-Rust downhill getaway simulation. The yeti has swiped a sack of presents from the
//! summit workshop and is sledding for home with an avalanche on its heels.
//!
//! Two inputs, and the yeti is always in one of two worlds:
//!
//! * **On the snow** — hold TUCK to go heavy and pump the downslopes; press POP to spring off
//!   the snow (a lip thrown at speed goes a long way).
//! * **In the air** — hold DIVE (the tuck input) to drop like a stone, hold GLIDE (the pop
//!   input) to flare out and carry further at the cost of speed, or neither to float.
//!
//! Dive back onto a downslope for a "slick" landing; between the dive and the glide the
//! player picks where the sled comes down. Loot only counts once it is banked at a stash cave; slamming into an uphill face
//! spills it, and whatever is still in the sack when the avalanche wins is lost.
//!
//! Air is never a tax. A slick landing is paid as if the whole fall from the top of the flight
//! had been a dive, however late the dive began, and the avalanche hands back whatever ground
//! it made up while the sled was in the sky. Botch the landing and both are forfeit. That holds
//! even when the avalanche catches the sled up mid-flight: it cannot bury what is in the sky, so
//! it waits underneath and the landing decides. The rules this rests on are pinned as falsifiers
//! in `laws.rs`.

use glam::Vec2;

use crate::world::{Stash, World};

/// Gravity while floating (button released).
pub const GRAVITY: f32 = 20.0;
/// Gravity while diving (button held), in the air and on the snow: three times the float, so
/// the tuck is where all the speed comes from.
pub const DIVE_GRAVITY: f32 = 62.0;
/// Gravity at full glide (flared out at speed). The lift fades as the sled slows.
pub const GLIDE_GRAVITY: f32 = 9.0;
/// Forward speed at which a glide has all of its lift.
const GLIDE_FULL_SPEED: f32 = 18.0;
/// Forward speed a full flare sheds every second, on top of the air drag. A steady price, so
/// hang time costs the same per second at any pace and the reach it buys grows with speed.
pub const GLIDE_BRAKE: f32 = 3.5;
/// A pop throws the sled straight up at this speed, plus `POP_PER_SPEED` of its pace: the
/// faster the sled, the more of its momentum the pop turns into air.
pub const POP_BASE: f32 = 4.5;
pub const POP_PER_SPEED: f32 = 0.15;
/// Seconds on the snow before the legs are fully loaded again; an early pop is a weak one.
pub const POP_CHARGE_TIME: f32 = 0.35;
const POP_MIN_CHARGE: f32 = 0.35;
/// The autopilot pops where floating this long and then diving lands slick.
const AUTOPILOT_POP_FLOAT: f32 = 0.35;
/// A glide sets the sled down gently: the least speed a flared bump keeps.
const GLIDE_KEEP: f32 = 0.94;
/// The yeti always paddles back up to at least this speed on the snow.
pub const MIN_SPEED: f32 = 9.0;
/// The scramble floor rises with the avalanche so a stall is a scare, not an instant death.
const SCRAMBLE_FRACTION: f32 = 0.6;
/// Sled speed while tumbling out of a wipeout.
const TUMBLE_TIME: f32 = 0.8;
pub const MAX_SPEED: f32 = 60.0;
const GROUND_DRAG: f32 = 0.0030;
/// Constant snow friction: coasting alone is never fast enough to outrun the avalanche.
const SNOW_FRICTION: f32 = 1.3;
/// Air drag stretched out in a float.
const AIR_DRAG: f32 = 0.0020;
/// Air drag tucked into a ball: a dive holds on to nearly all of its forward speed.
const TUCK_DRAG: f32 = 0.0006;
/// Extra braking per unit slope when diving *up* a hill: the sled's nose digs in.
const DIG_BRAKE: f32 = 5.0;
/// A late release is forgiven: the nose only starts to dig after this long diving uphill.
const DIG_GRACE: f32 = 0.14;
/// Flights shorter than this are just skims: no landing call, no penalty.
const MIN_AIR_TIME: f32 = 0.30;
/// Impact speed into the snow that turns an uphill landing into a wipeout.
const WIPEOUT_IMPACT: f32 = 12.0;
pub const WIPEOUT_SLOPE: f32 = 0.10;
const THUD_IMPACT: f32 = 10.0;
/// Least speed a floated bump into a hill keeps.
const BUMP_KEEP: f32 = 0.84;
/// A belly flop loses its vertical speed and then this much of what is left.
const THUD_KEEP: f32 = 0.88;
/// A slick needs a real downslope under the sled.
pub const SLICK_SLOPE: f32 = -0.06;
/// Flights shorter than this that land slick are mere hops: speed kept, no multiplier.
pub const SLICK_MIN_AIR: f32 = 0.45;
/// Presents within this distance of the yeti are snatched.
pub const GRAB_RADIUS: f32 = 1.9;
pub const GIFT_POINTS: u32 = 10;
pub const GOLD_POINTS: u32 = 50;
/// Highest loot multiplier a slick streak can reach.
pub const MAX_MULT: u32 = 5;
/// Fraction of the sack that bursts out on a wipeout.
pub const SPILL_FRACTION: f32 = 0.35;
/// The avalanche never falls further behind than this.
pub const MAX_LEAD: f32 = 48.0;
/// The avalanche surges when the yeti is far ahead and labours when it is right on the sled's
/// tail: its speed runs from `CHASE_NEAR` × cruising at zero lead to `CHASE_FAR` × at
/// `MAX_LEAD`. The gap therefore settles where the yeti's pace puts it, mistakes cost metres
/// rather than the run, and only a pace below `CHASE_NEAR` × cruising gets buried.
const CHASE_NEAR: f32 = 0.82;
/// The avalanche has the sled once its front is this close behind.
const BURY_LEAD: f32 = 0.5;
const CHASE_FAR: f32 = 1.5;
const START_LEAD: f32 = 32.0;
/// Seconds the avalanche takes to get back up to speed after a stash holds it up.
const STASH_RESPITE: f32 = 4.5;
/// A wipeout's burst of presents holds the avalanche up for this long (it slows to a crawl),
/// so one mistake is a scare. It only works again after `STAGGER_COOLDOWN`: two in a row kill.
const STAGGER_TIME: f32 = 2.0;
const STAGGER_COOLDOWN: f32 = 7.0;
/// While the avalanche is giving back the ground it took during a cleanly landed flight, this
/// much of its advance goes to paying that off.
const REFUND_RATE: f32 = 0.8;
const SUBSTEPS: u32 = 2;

const AVA_BASE: f32 = 18.5;
const AVA_PER_LEG: f32 = 3.6;

/// Avalanche cruising speed during leg `leg` (0 = before the first stash).
pub fn avalanche_speed(leg: u32) -> f32 {
    AVA_BASE + AVA_PER_LEG * leg as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Perched at the summit with the sack, waiting for the first press.
    Ready,
    Playing,
    /// Swallowed by the avalanche: run over.
    Buried,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// Dived onto a downslope after real air: keeps all its speed (at least a full dive's worth
    /// from the top of the flight), gets a kick, grows the loot multiplier, and makes the
    /// avalanche give back the ground it took during the flight.
    Slick,
    /// Gentle touchdown, nothing gained or lost.
    Soft,
    /// Floated into flat or rising snow: sheds a little speed, nothing else. Never the
    /// player's press, so never a penalty beyond the physics.
    Bump,
    /// Dived belly-first onto flat snow: loses its vertical speed and a multiplier step.
    Thud,
    /// Dived into an uphill face: speed gone, sack burst, multiplier reset. Only a dive can
    /// cause this — floating into a hill is just a thud.
    Wipeout,
}

/// What the yeti's body is doing, from the two inputs. On the snow only `Dive` (the tuck)
/// changes the physics; in the air all three fly differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Neutral,
    /// Tucked and heavy.
    Dive,
    /// Flared out, riding the air.
    Glide,
}

/// What the autopilot wants pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Controls {
    pub tuck: bool,
    pub lift: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HeistEvent {
    Started,
    /// Left the snow on a real jump.
    Launched {
        pos: Vec2,
        speed: f32,
    },
    /// Sprang off the snow. `power` is 0..=1: how loaded the legs were.
    Popped {
        pos: Vec2,
        speed: f32,
        power: f32,
    },
    Landed {
        pos: Vec2,
        kind: Landing,
        mult: u32,
        speed: f32,
        air_time: f32,
        /// Hang-time bonus added to the sack.
        air_bonus: u32,
    },
    Collected {
        pos: Vec2,
        gold: bool,
        style: u8,
        points: u32,
        mult: u32,
    },
    Spilled {
        pos: Vec2,
        count: u32,
        points: u32,
    },
    Stashed {
        number: u32,
        pos: Vec2,
        loot: u32,
        bonus: u32,
        count: u32,
    },
    Buried {
        pos: Vec2,
        lost: u32,
    },
}

/// Where and how a dive started right now would land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiveForecast {
    pub pos: Vec2,
    pub kind: Landing,
    pub time: f32,
}

#[derive(Clone, Debug)]
pub struct HeistSim {
    pub phase: Phase,
    pub world: World,
    /// Bottom of the sled.
    pub pos: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    /// The tuck / dive input.
    pub hold: bool,
    /// The pop / glide input.
    pub lift: bool,
    /// With both inputs down, the one pressed last wins in the air.
    lift_latest: bool,
    /// Seconds on the snow since the last touchdown: loads the pop.
    pub ground_time: f32,
    pub pops: u32,
    pub air_time: f32,
    /// Highest point of the flight so far, and the sled's speed there.
    apex_y: f32,
    apex_speed: f32,
    /// The lead when the sled left the snow.
    takeoff_lead: f32,
    /// Metres the avalanche still owes the yeti for flights landed clean.
    refund: f32,
    /// The avalanche caught the sled up in the air and is waiting under it for the landing.
    overrun: bool,
    /// An overrun flight was botched: the avalanche takes the yeti where it came down.
    forfeit: bool,
    /// Consecutive slick landings without a flop or wipeout.
    pub streak: u32,
    /// Multiplier level 0..=4: up one per slick, down one per flop, zero on a wipeout.
    pub mult_level: u32,
    dig_time: f32,
    pub best_streak: u32,
    /// Unbanked loot riding in the sack.
    pub sack_points: u32,
    pub sack_count: u32,
    /// Loot safely stashed in caves: the score.
    pub banked: u32,
    pub stashes_reached: u32,
    pub gifts_collected: u32,
    pub spilled_points: u32,
    pub wipeouts: u32,
    pub slicks: u32,
    pub avalanche_x: f32,
    respite: f32,
    /// Counts down from `STAGGER_COOLDOWN` after a wipeout; the avalanche crawls for the
    /// first `STAGGER_TIME` of it.
    stagger: f32,
    pub distance: f32,
    pub top_speed: f32,
    pub elapsed: f32,
    /// Seconds of tumbling animation left after a wipeout.
    pub tumble: f32,
    events: Vec<HeistEvent>,
}

fn tangent(slope: f32) -> Vec2 {
    let c = 1.0 / (1.0 + slope * slope).sqrt();
    Vec2::new(c, slope * c)
}

/// Classify a touchdown. Returns the landing kind and the sled's speed along the snow after it.
pub fn classify_landing(vel: Vec2, slope: f32, stance: Stance, air_time: f32) -> (Landing, f32) {
    let diving = stance == Stance::Dive;
    let t = tangent(slope);
    let n = Vec2::new(-t.y, t.x);
    let along = vel.dot(t);
    let impact = (-vel.dot(n)).max(0.0);
    let speed = vel.length();
    if air_time < MIN_AIR_TIME || impact < 3.0 {
        return (Landing::Soft, along);
    }
    if diving && slope > WIPEOUT_SLOPE && impact > WIPEOUT_IMPACT {
        return (Landing::Wipeout, MIN_SPEED * 0.6);
    }
    if diving && slope < SLICK_SLOPE && impact < speed * 0.85 && air_time >= SLICK_MIN_AIR {
        // The longer the flight, the bigger the kick out of a clean landing.
        return (Landing::Slick, speed + slick_kick(air_time));
    }
    if impact > THUD_IMPACT {
        if diving {
            (Landing::Thud, along * THUD_KEEP)
        } else {
            // A float is forgiving: bumping a hill never costs more than a sixth of the speed,
            // and a flared-out glide sets down softer still.
            let keep = if stance == Stance::Glide { GLIDE_KEEP } else { BUMP_KEEP };
            (Landing::Bump, along.max(speed * keep))
        }
    } else {
        (Landing::Soft, along)
    }
}

/// The longer the flight, the bigger the kick out of a clean landing.
pub fn slick_kick(air_time: f32) -> f32 {
    2.5 + 4.0 * air_time.min(1.6)
}

/// Speed a sled arrives with after diving `fall` metres from an apex it crossed at `apex_speed`.
pub fn full_dive_speed(apex_speed: f32, fall: f32) -> f32 {
    (apex_speed * apex_speed + 2.0 * DIVE_GRAVITY * fall).sqrt()
}

pub fn multiplier(level: u32) -> u32 {
    (1 + level).min(MAX_MULT)
}

impl HeistSim {
    pub fn new(seed: u64) -> Self {
        let world = World::new(seed);
        Self {
            phase: Phase::Ready,
            pos: Vec2::new(0.0, world.height(0.0)),
            world,
            vel: Vec2::ZERO,
            grounded: true,
            hold: false,
            lift: false,
            lift_latest: false,
            ground_time: POP_CHARGE_TIME,
            pops: 0,
            air_time: 0.0,
            apex_y: 0.0,
            apex_speed: 0.0,
            takeoff_lead: START_LEAD,
            refund: 0.0,
            overrun: false,
            forfeit: false,
            streak: 0,
            mult_level: 0,
            dig_time: 0.0,
            best_streak: 0,
            sack_points: 0,
            sack_count: 0,
            banked: 0,
            stashes_reached: 0,
            gifts_collected: 0,
            spilled_points: 0,
            wipeouts: 0,
            slicks: 0,
            avalanche_x: -START_LEAD,
            respite: 0.0,
            stagger: 0.0,
            distance: 0.0,
            top_speed: 0.0,
            elapsed: 0.0,
            tumble: 0.0,
            events: Vec::new(),
        }
    }

    pub fn drain_events(&mut self) -> Vec<HeistEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn mult(&self) -> u32 {
        multiplier(self.mult_level)
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    /// Metres between the yeti and the avalanche front.
    pub fn lead(&self) -> f32 {
        self.pos.x - self.avalanche_x
    }

    /// Metres of lead the avalanche still owes for flights landed clean: it crawls until they
    /// are paid back.
    pub fn refund_owed(&self) -> f32 {
        self.refund
    }

    /// Current avalanche speed, including the slow restart after a stash.
    pub fn avalanche_speed_now(&self) -> f32 {
        let ease = 1.0 - 0.8 * (self.respite / STASH_RESPITE).clamp(0.0, 1.0);
        let chase = CHASE_NEAR + (CHASE_FAR - CHASE_NEAR) * (self.lead() / MAX_LEAD).clamp(0.0, 1.0);
        let stall = if self.stagger > STAGGER_COOLDOWN - STAGGER_TIME {
            0.3
        } else {
            1.0
        };
        avalanche_speed(self.stashes_reached) * ease * chase * stall
    }

    pub fn next_stash(&self) -> Option<Stash> {
        self.world
            .stashes
            .iter()
            .find(|s| s.number > self.stashes_reached)
            .copied()
    }

    /// Height of the sled above the snow.
    pub fn altitude(&self) -> f32 {
        (self.pos.y - self.world.height(self.pos.x)).max(0.0)
    }

    /// Tuck / dive input only, leaving the pop / glide input up.
    pub fn set_hold(&mut self, hold: bool) {
        self.set_input(hold, false);
    }

    /// Feed both inputs. `tuck` is held: heavy on the snow, a dive in the air. `lift` pops off
    /// the snow on the press and glides while held in the air. The first press of either
    /// starts the getaway.
    pub fn set_input(&mut self, tuck: bool, lift: bool) {
        match self.phase {
            Phase::Ready => {
                if tuck || lift {
                    self.phase = Phase::Playing;
                    self.hold = tuck;
                    self.lift = lift;
                    self.lift_latest = lift && !tuck;
                    self.vel = tangent(self.world.slope(self.pos.x)) * 7.0;
                    self.events.push(HeistEvent::Started);
                }
            }
            Phase::Playing => {
                let lift_pressed = lift && !self.lift;
                if lift_pressed {
                    self.lift_latest = true;
                } else if tuck && !self.hold {
                    self.lift_latest = false;
                }
                self.hold = tuck;
                self.lift = lift;
                if lift_pressed {
                    self.pop();
                }
            }
            Phase::Buried => {
                self.hold = false;
                self.lift = false;
            }
        }
    }

    pub fn stance(&self) -> Stance {
        match (self.hold, self.lift) {
            (true, true) if self.lift_latest => Stance::Glide,
            (true, _) => Stance::Dive,
            (false, true) => Stance::Glide,
            (false, false) => Stance::Neutral,
        }
    }

    /// How loaded the legs are for a pop right now, 0..=1.
    pub fn pop_charge(&self) -> f32 {
        if !self.grounded || self.tumble > 0.0 {
            return 0.0;
        }
        (self.ground_time / POP_CHARGE_TIME).clamp(POP_MIN_CHARGE, 1.0)
    }

    fn take_off(&mut self) {
        self.grounded = false;
        self.air_time = 0.0;
        self.apex_y = self.pos.y;
        self.apex_speed = self.speed();
        self.takeoff_lead = self.lead();
        self.overrun = false;
    }

    /// Spring off the snow. Does nothing in the air or mid-tumble.
    fn pop(&mut self) {
        let power = self.pop_charge();
        if power <= 0.0 {
            return;
        }
        let s = self.speed();
        self.vel = self.popped_velocity(power);
        self.take_off();
        self.ground_time = 0.0;
        self.dig_time = 0.0;
        self.pops += 1;
        self.events.push(HeistEvent::Popped {
            pos: self.pos,
            speed: s,
            power,
        });
    }

    /// One airborne integration step of `vel` in the given stance.
    ///
    /// The three stances trade speed differently. Tucked, the yeti is heavy and slippery: it
    /// plunges and keeps its forward speed. Floating, it is slowed by the air. Flared, it is
    /// held up by the air and pays for that with a steady loss of forward speed; the lift and
    /// its price both fade together once the sled is slow.
    fn air_step(vel: &mut Vec2, stance: Stance, h: f32) {
        let (g, drag, brake) = match stance {
            Stance::Dive => (DIVE_GRAVITY, TUCK_DRAG, 0.0),
            Stance::Neutral => (GRAVITY, AIR_DRAG, 0.0),
            Stance::Glide => {
                let lift = (vel.x / GLIDE_FULL_SPEED).clamp(0.0, 1.0);
                (GRAVITY - (GRAVITY - GLIDE_GRAVITY) * lift, AIR_DRAG, GLIDE_BRAKE * lift)
            }
        };
        vel.y -= g * h;
        *vel -= *vel * (vel.length() * drag * h);
        vel.x -= brake * h;
    }

    /// If airborne: where a dive held from this instant would come down, and how.
    pub fn dive_forecast(&self) -> Option<DiveForecast> {
        self.forecast_after(Stance::Dive, 0.0)
    }

    /// Like [`Self::dive_forecast`], for a dive that starts after floating `float_time` more
    /// seconds — what a player reading the marker's approach is anticipating.
    pub fn dive_forecast_after(&self, float_time: f32) -> Option<DiveForecast> {
        self.forecast_after(Stance::Dive, float_time)
    }

    /// If airborne: where the sled comes down if both inputs stay up, and how.
    pub fn float_forecast(&self) -> Option<DiveForecast> {
        self.forecast_after(Stance::Neutral, 0.0)
    }

    /// If airborne: where a glide held from this instant would come down — the far end of
    /// the stretch of slope the yeti can still reach.
    pub fn glide_forecast(&self) -> Option<DiveForecast> {
        self.forecast_after(Stance::Glide, 0.0)
    }

    /// Where the sled lands if it floats for `float_time` and then holds `stance`.
    pub fn forecast_after(&self, stance: Stance, float_time: f32) -> Option<DiveForecast> {
        if self.grounded || self.phase != Phase::Playing {
            return None;
        }
        self.forecast_from(self.pos, self.vel, self.air_time, stance, float_time)
    }

    /// On the snow: where a pop thrown right now, floated for `float_time` and then dived,
    /// would come down.
    pub fn pop_forecast(&self, float_time: f32) -> Option<DiveForecast> {
        let power = self.pop_charge();
        if self.phase != Phase::Playing || power <= 0.0 {
            return None;
        }
        self.forecast_from(self.pos, self.popped_velocity(power), 0.0, Stance::Dive, float_time)
    }

    fn popped_velocity(&self, power: f32) -> Vec2 {
        let t = tangent(self.world.slope(self.pos.x));
        let s = self.vel.dot(t).max(0.0);
        t * s + Vec2::Y * ((POP_BASE + POP_PER_SPEED * s) * power)
    }

    fn forecast_from(
        &self,
        pos: Vec2,
        vel: Vec2,
        air_time: f32,
        stance: Stance,
        float_time: f32,
    ) -> Option<DiveForecast> {
        self.fly(pos, vel, air_time, stance, float_time, |_, _| {})
    }

    /// Fly a flight forward from `pos` and `vel` (floating for `float_time`, then holding
    /// `stance`) until it meets the snow. `visit` sees the time and place of every step.
    fn fly(
        &self,
        mut pos: Vec2,
        mut vel: Vec2,
        air_time: f32,
        stance: Stance,
        float_time: f32,
        mut visit: impl FnMut(f32, Vec2),
    ) -> Option<DiveForecast> {
        let h = 1.0 / 240.0;
        let mut t = 0.0;
        while t < 6.0 {
            let now = if t >= float_time { stance } else { Stance::Neutral };
            Self::air_step(&mut vel, now, h);
            pos += vel * h;
            t += h;
            let ground = self.world.height(pos.x);
            if pos.y <= ground {
                let (kind, _) = classify_landing(vel, self.world.slope(pos.x), now, air_time + t);
                return Some(DiveForecast {
                    pos: Vec2::new(pos.x, ground),
                    kind,
                    time: t,
                });
            }
            visit(t, pos);
        }
        None
    }

    /// If airborne: the rest of the flight as the yeti is flying it right now — where it comes
    /// down if nothing changes. `path` is refilled with a point for every `every` seconds of
    /// flight. The points are timed off the flight's own clock, so they hang still in the air
    /// while the sled flies through them, and they bunch up where the sled is slow.
    pub fn flight_path(&self, every: f32, path: &mut Vec<Vec2>) -> Option<DiveForecast> {
        path.clear();
        if self.grounded || self.phase != Phase::Playing {
            return None;
        }
        let mut next = ((self.air_time / every).floor() + 1.0) * every - self.air_time;
        self.fly(self.pos, self.vel, self.air_time, self.stance(), 0.0, |t, pos| {
            if t >= next {
                next += every;
                path.push(pos);
            }
        })
    }

    /// The one-input line: tuck on the way down, and in the air dive only when the landing
    /// marker promises a slick. Never pops or glides.
    pub fn autopilot_hold(&self) -> bool {
        if self.grounded {
            self.world.slope(self.pos.x) < -0.03
        } else {
            matches!(self.dive_forecast(), Some(f) if f.kind == Landing::Slick)
        }
    }

    /// What a competent player would be doing with both inputs right now. Drives the `?demo`
    /// attract mode and the bots in the tests: tuck down the faces, pop wherever a pop can be
    /// dived into a slick, dive onto green snow, and glide over a hill a float would bump.
    pub fn autopilot(&self) -> Controls {
        let slick = |f: Option<DiveForecast>| matches!(f, Some(f) if f.kind == Landing::Slick);
        if self.grounded {
            // Only pop where the dive has a wide window: slick whether it starts early or late.
            let pop = self.pop_charge() >= 1.0
                && self.speed() > 14.0
                && slick(self.pop_forecast(AUTOPILOT_POP_FLOAT - 0.15))
                && slick(self.pop_forecast(AUTOPILOT_POP_FLOAT + 0.2));
            Controls {
                tuck: self.world.slope(self.pos.x) < -0.03,
                lift: pop,
            }
        } else if slick(self.dive_forecast()) {
            Controls {
                tuck: true,
                lift: false,
            }
        } else {
            let bumps = |f: Option<DiveForecast>| matches!(f, Some(f) if f.kind == Landing::Bump);
            Controls {
                tuck: false,
                lift: bumps(self.float_forecast()) && !bumps(self.glide_forecast()),
            }
        }
    }

    /// Slowest the yeti ever scoots on the snow this leg.
    pub fn scramble_speed(&self) -> f32 {
        (avalanche_speed(self.stashes_reached) * SCRAMBLE_FRACTION).max(MIN_SPEED)
    }

    pub fn step(&mut self, dt: f32) {
        match self.phase {
            Phase::Ready => {}
            Phase::Playing => {
                self.elapsed += dt;
                self.tumble = (self.tumble - dt).max(0.0);
                self.respite = (self.respite - dt).max(0.0);
                self.stagger = (self.stagger - dt).max(0.0);
                let h = dt / SUBSTEPS as f32;
                for _ in 0..SUBSTEPS {
                    self.substep(h);
                }
                self.distance = self.distance.max(self.pos.x);
                self.top_speed = self.top_speed.max(self.speed());
                self.collect_gifts();
                self.check_stash();

                let ava = self.avalanche_x;
                let advance = self.avalanche_speed_now() * dt;
                let repaid = self.refund.min(advance * REFUND_RATE);
                self.refund -= repaid;
                self.avalanche_x += advance - repaid;
                self.avalanche_x = self.avalanche_x.max(self.pos.x - MAX_LEAD);
                let caught = self.avalanche_x >= self.pos.x - BURY_LEAD;
                if self.forfeit || (caught && self.grounded) {
                    self.phase = Phase::Buried;
                    self.hold = false;
                    self.lift = false;
                    let lost = self.sack_points;
                    self.events.push(HeistEvent::Buried { pos: self.pos, lost });
                } else if caught {
                    // Nothing is buried in the sky: the avalanche waits under the sled, and
                    // the landing decides (a clean one is owed all of this ground back).
                    self.avalanche_x = ava.max(self.pos.x - BURY_LEAD);
                    self.overrun = true;
                }
                self.world.extend(self.pos.x + 170.0);
                self.world.prune(self.avalanche_x.min(self.pos.x) - 130.0);
            }
            Phase::Buried => {
                self.elapsed += dt;
                // The avalanche rolls on over the yeti, then settles.
                let over = self.avalanche_x - self.pos.x;
                let v = (16.0 * (1.0 - over / 28.0)).clamp(0.0, 16.0);
                self.avalanche_x += v * dt;
                self.vel = Vec2::ZERO;
                self.grounded = true;
                self.pos.y = self.world.height(self.pos.x);
            }
        }
    }

    fn substep(&mut self, h: f32) {
        let g = if self.hold { DIVE_GRAVITY } else { GRAVITY };
        if self.grounded {
            self.ground_time += h;
            let slope = self.world.slope(self.pos.x);
            let t = tangent(slope);
            let mut s = self.vel.dot(t).max(0.0);
            let mut a = -g * t.y - GROUND_DRAG * s * s - SNOW_FRICTION;
            if self.hold && slope > 0.0 {
                self.dig_time += h;
                let bite = ((self.dig_time - DIG_GRACE) / 0.15).clamp(0.0, 1.0);
                a -= DIG_BRAKE * bite * slope * s;
            } else {
                self.dig_time = 0.0;
            }
            s += a * h;
            if self.tumble > 0.0 {
                // A tumbling sled can be stopped dead by the hill, but it never slides back up it.
                s = s.clamp(0.0, self.scramble_speed() * 0.6);
            } else {
                let floor = self.scramble_speed();
                if s < floor {
                    // Paddle back up to a scoot so a botched hill never strands the yeti.
                    s = (s.max(0.0) + 30.0 * h).min(floor);
                }
            }
            s = s.min(MAX_SPEED);

            // Stay on the snow only while it can push back: over a crest at speed, the slope
            // falls away faster than the sled does and the yeti takes off.
            let curv = self.world.second_derivative(self.pos.x) * t.x * t.x * t.x;
            let normal_accel = s * s * curv + g * t.x;
            if normal_accel < 0.0 {
                self.vel = t * s;
                self.take_off();
                if self.vel.y > 4.0 {
                    self.events.push(HeistEvent::Launched {
                        pos: self.pos,
                        speed: s,
                    });
                }
                self.pos += self.vel * h;
            } else {
                self.pos.x += s * t.x * h;
                self.pos.y = self.world.height(self.pos.x);
                self.vel = tangent(self.world.slope(self.pos.x)) * s;
            }
        } else {
            self.air_time += h;
            let stance = self.stance();
            Self::air_step(&mut self.vel, stance, h);
            self.pos += self.vel * h;
            if self.pos.y > self.apex_y {
                self.apex_y = self.pos.y;
                self.apex_speed = self.speed();
            }
            let ground = self.world.height(self.pos.x);
            if self.pos.y <= ground {
                self.pos.y = ground;
                self.land();
            }
        }
    }

    fn land(&mut self) {
        let slope = self.world.slope(self.pos.x);
        let (kind, mut after) = classify_landing(self.vel, slope, self.stance(), self.air_time);
        let air_time = self.air_time;
        if kind == Landing::Slick {
            let fall = (self.apex_y - self.pos.y).max(0.0);
            after = after.max(full_dive_speed(self.apex_speed, fall) + slick_kick(air_time));
            // Whatever the avalanche made up while the sled was in the sky, it gives back.
            self.refund += (self.takeoff_lead - self.lead()).max(0.0);
        } else {
            // A flight the avalanche overran is charged in full unless it lands clean.
            self.forfeit |= self.overrun;
        }
        self.overrun = false;
        let skim = air_time < MIN_AIR_TIME;
        self.grounded = true;
        self.air_time = 0.0;
        self.ground_time = 0.0;
        let s = after.clamp(0.0, MAX_SPEED);
        self.vel = tangent(slope) * s;

        match kind {
            Landing::Slick => {
                self.streak += 1;
                self.mult_level = (self.mult_level + 1).min(MAX_MULT - 1);
                self.slicks += 1;
                self.best_streak = self.best_streak.max(self.streak);
            }
            Landing::Soft => {}
            Landing::Bump => {}
            Landing::Thud => {
                self.streak = 0;
                self.mult_level = self.mult_level.saturating_sub(1);
            }
            Landing::Wipeout => {
                self.streak = 0;
                self.mult_level = 0;
                self.wipeouts += 1;
                self.tumble = TUMBLE_TIME;
                if self.stagger <= 0.0 {
                    self.stagger = STAGGER_COOLDOWN;
                }
                self.spill();
            }
        }
        if skim && kind == Landing::Soft {
            return;
        }
        // Hang-time bonus, paid only for sticking a slick landing at the end of it.
        let mut air_bonus = 0;
        if kind == Landing::Slick && air_time > 0.8 {
            air_bonus = 10 * ((air_time - 0.8) * 10.0).round() as u32 * self.mult();
            self.sack_points += air_bonus;
        }
        self.events.push(HeistEvent::Landed {
            pos: self.pos,
            kind,
            mult: self.mult(),
            speed: s,
            air_time,
            air_bonus,
        });
    }

    fn spill(&mut self) {
        if self.sack_count == 0 && self.sack_points == 0 {
            return;
        }
        let count = ((self.sack_count as f32 * SPILL_FRACTION).ceil() as u32).min(self.sack_count);
        let points = (self.sack_points as f32 * SPILL_FRACTION).ceil() as u32;
        self.sack_count -= count;
        self.sack_points -= points.min(self.sack_points);
        self.spilled_points += points;
        self.events.push(HeistEvent::Spilled {
            pos: self.pos,
            count,
            points,
        });
    }

    fn collect_gifts(&mut self) {
        let centre = self.pos + Vec2::Y * 0.9;
        let mult = self.mult();
        let mut taken = Vec::new();
        self.world.gifts.retain(|g| {
            let hit = g.pos.distance_squared(centre) < GRAB_RADIUS * GRAB_RADIUS;
            if hit {
                taken.push(*g);
            }
            !hit
        });
        for g in taken {
            let points = if g.gold { GOLD_POINTS } else { GIFT_POINTS } * mult;
            self.sack_points += points;
            self.sack_count += 1;
            self.gifts_collected += 1;
            self.events.push(HeistEvent::Collected {
                pos: g.pos,
                gold: g.gold,
                style: g.style,
                points,
                mult,
            });
        }
    }

    fn check_stash(&mut self) {
        let Some(stash) = self.next_stash() else {
            return;
        };
        if self.pos.x < stash.x {
            return;
        }
        let bonus = 100 * stash.number;
        let loot = self.sack_points;
        let count = self.sack_count;
        self.banked += loot + bonus;
        self.sack_points = 0;
        self.sack_count = 0;
        self.stashes_reached = stash.number;
        self.respite = STASH_RESPITE;
        self.events.push(HeistEvent::Stashed {
            number: stash.number,
            pos: Vec2::new(stash.x, stash.y),
            loot,
            bonus,
            count,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::sim::Rng;

    const DT: f32 = 1.0 / 120.0;

    #[derive(Clone, Copy, Debug)]
    enum Bot {
        Never,
        Always,
        Mash,
        /// Dives on downslopes and whenever falling; never looks ahead.
        Naive,
        /// Holds always, except while climbing on the snow (reaction delay in seconds).
        Simple(f32),
        /// Follows the landing marker, with a human reaction delay in seconds.
        Marker(f32),
        /// Anticipates like a person watching the marker approach: timing error of ± this
        /// many seconds on every press and release.
        Human(f32),
    }

    fn wants_hold(sim: &HeistSim, bot: Bot, rng: &mut Rng, current: bool) -> bool {
        match bot {
            Bot::Never => sim.phase == Phase::Ready,
            Bot::Always => true,
            Bot::Mash => {
                if rng.next_f32() < 0.035 {
                    !current
                } else {
                    current
                }
            }
            Bot::Naive => {
                if sim.grounded {
                    sim.world.slope(sim.pos.x) < -0.03
                } else {
                    sim.vel.y < -2.0
                }
            }
            Bot::Simple(_) => !(sim.grounded && sim.world.slope(sim.pos.x) > 0.0),
            Bot::Marker(_) => sim.autopilot_hold(),
            Bot::Human(err) => {
                let off = rng.range_f32(0.0, 2.0 * err);
                if sim.grounded {
                    sim.world.slope(sim.pos.x + sim.speed() * off) < -0.03
                } else {
                    let slick = |t: f32| matches!(sim.dive_forecast_after(t), Some(f) if f.kind == Landing::Slick);
                    // Aim a little inside the green zone, not at its very edge.
                    slick(off) && (current || slick(off + 0.08))
                }
            }
        }
    }

    fn run_bot(seed: u64, bot: Bot, max_secs: f32) -> HeistSim {
        run_bot_traced(seed, bot, max_secs, None).0
    }

    /// Runs a bot, sampling the lead every step. `wipe_leg` forces one dive into the first
    /// uphill landing found a little way into that leg.
    fn run_bot_traced(seed: u64, bot: Bot, max_secs: f32, wipe_leg: Option<u32>) -> (HeistSim, Vec<f32>) {
        let mut leads = Vec::new();
        let mut leg_start = 0.0;
        let mut last_leg = 0;
        let mut sim = HeistSim::new(seed);
        let mut rng = Rng::new(seed * 7919 + 13);
        let delay = match bot {
            Bot::Marker(d) | Bot::Simple(d) | Bot::Human(d) => d,
            Bot::Naive => 0.10,
            _ => 0.0,
        };
        let mut hold = true;
        let mut pending: Option<(bool, f32)> = None;
        sim.set_hold(true);
        for _ in 0..(max_secs / DT) as usize {
            let want = wants_hold(&sim, bot, &mut rng, hold);
            if want != hold {
                match pending {
                    Some((w, _)) if w == want => {}
                    _ => {
                        let jitter = if matches!(bot, Bot::Human(_)) {
                            1.0
                        } else {
                            rng.range_f32(0.7, 1.4)
                        };
                        pending = Some((want, delay * jitter));
                    }
                }
            } else {
                pending = None;
            }
            if let Some((w, t)) = pending {
                if t <= 0.0 {
                    hold = w;
                    pending = None;
                } else {
                    pending = Some((w, t - DT));
                }
            }
            let mut press = hold;
            if sim.stashes_reached != last_leg {
                last_leg = sim.stashes_reached;
                leg_start = sim.pos.x;
            }
            if wipe_leg == Some(sim.stashes_reached)
                && sim.wipeouts == 0
                && sim.pos.x > leg_start + 60.0
                && matches!(sim.dive_forecast(), Some(f) if f.kind == Landing::Wipeout)
            {
                press = true;
            }
            sim.set_hold(press);
            sim.step(DT);
            leads.push(sim.lead());
            sim.drain_events();
            if sim.phase == Phase::Buried {
                break;
            }
        }
        (sim, leads)
    }

    struct Stats {
        stashes: f32,
        secs: f32,
        banked: f32,
        speed: f32,
        wipeouts: f32,
        slicks: f32,
        best_streak: f32,
        min_stashes: u32,
        max_stashes: u32,
    }

    fn stats(bot: Bot, seeds: std::ops::RangeInclusive<u64>, max_secs: f32) -> Stats {
        let n = seeds.clone().count() as f32;
        let mut s = Stats {
            stashes: 0.0,
            secs: 0.0,
            banked: 0.0,
            speed: 0.0,
            wipeouts: 0.0,
            slicks: 0.0,
            best_streak: 0.0,
            min_stashes: u32::MAX,
            max_stashes: 0,
        };
        for seed in seeds {
            let sim = run_bot(seed, bot, max_secs);
            s.stashes += sim.stashes_reached as f32 / n;
            s.secs += sim.elapsed / n;
            s.banked += sim.banked as f32 / n;
            s.speed += sim.distance / sim.elapsed.max(0.1) / n;
            s.wipeouts += sim.wipeouts as f32 / n;
            s.slicks += sim.slicks as f32 / n;
            s.best_streak += sim.best_streak as f32 / n;
            s.min_stashes = s.min_stashes.min(sim.stashes_reached);
            s.max_stashes = s.max_stashes.max(sim.stashes_reached);
        }
        s
    }

    #[test]
    fn waits_at_the_summit_until_the_first_press() {
        let mut sim = HeistSim::new(1);
        let start = sim.pos;
        for _ in 0..240 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.pos, start);
        assert_eq!(sim.avalanche_x, -START_LEAD);
        sim.set_hold(false);
        assert_eq!(sim.phase, Phase::Ready);
        sim.set_hold(true);
        assert_eq!(sim.phase, Phase::Playing);
        assert_eq!(sim.drain_events(), vec![HeistEvent::Started]);
    }

    #[test]
    fn diving_downhill_is_much_faster_than_coasting() {
        let run = |hold: bool| {
            let mut sim = HeistSim::new(3);
            sim.set_hold(true);
            sim.set_hold(hold);
            let mut v: f32 = 0.0;
            while sim.pos.x < 26.0 {
                sim.step(DT);
                v = v.max(sim.speed());
            }
            v
        };
        let (dive, coast) = (run(true), run(false));
        assert!(dive > coast * 1.35, "dive {dive} vs coast {coast}");
        assert!(dive > 24.0, "opening plunge should feel fast: {dive}");
    }

    #[test]
    fn diving_uphill_digs_in_and_releasing_takes_off() {
        let run = |hold_up: bool| {
            let mut sim = HeistSim::new(3);
            sim.set_hold(true);
            let mut launched = false;
            while sim.pos.x < 47.0 && sim.grounded {
                let uphill = sim.world.slope(sim.pos.x) > 0.0;
                sim.set_hold(!uphill || hold_up);
                sim.step(DT);
                launched |= sim
                    .drain_events()
                    .iter()
                    .any(|e| matches!(e, HeistEvent::Launched { .. }));
            }
            (launched, sim.speed())
        };
        let (launched_release, v_release) = run(false);
        let (_, v_hold) = run(true);
        assert!(launched_release, "letting go up the ramp must launch the yeti");
        assert!(v_release > v_hold + 4.0, "release {v_release} vs hold {v_hold}");
    }

    #[test]
    fn landing_classes_follow_the_rules() {
        // Dive aligned onto a downslope: slick, all speed kept plus a kick.
        let v = Vec2::new(22.0, -16.0);
        let (kind, s) = classify_landing(v, -0.5, Stance::Dive, 1.0);
        assert_eq!(kind, Landing::Slick);
        assert!(s > v.length());
        // Same touchdown without diving is merely soft/thud and only keeps the tangent part.
        let (kind, s) = classify_landing(v, -0.5, Stance::Neutral, 1.0);
        assert_ne!(kind, Landing::Slick);
        assert!(s < v.length());
        // Diving into an uphill face: wipeout. Floating into it is only a thud.
        let (kind, s) = classify_landing(v, 0.45, Stance::Dive, 1.0);
        assert_eq!(kind, Landing::Wipeout);
        assert!(s < 12.0);
        assert_eq!(classify_landing(v, 0.45, Stance::Neutral, 1.0).0, Landing::Bump);
        // A float into a hill is forgiving: at least 84% of the speed survives.
        let (kind, s) = classify_landing(Vec2::new(24.0, -14.0), 0.6, Stance::Neutral, 1.0);
        assert_eq!(kind, Landing::Bump);
        assert!(s >= Vec2::new(24.0, -14.0).length() * BUMP_KEEP - 1e-3);
        // A quick hop onto a downslope is no slick.
        assert_ne!(classify_landing(v, -0.5, Stance::Dive, 0.3).0, Landing::Slick);
        // Belly-flop on the flat: thud, most of the horizontal speed survives.
        let (kind, s) = classify_landing(Vec2::new(20.0, -18.0), 0.0, Stance::Dive, 1.0);
        assert_eq!(kind, Landing::Thud);
        assert!((s - 20.0 * THUD_KEEP).abs() < 1e-3);
        // Tiny skims never count against you.
        let (kind, _) = classify_landing(Vec2::new(20.0, -18.0), 0.4, Stance::Dive, 0.1);
        assert_eq!(kind, Landing::Soft);
    }

    #[test]
    fn slick_streak_multiplies_loot_and_wipeout_spills_it() {
        let mut sim = HeistSim::new(1);
        sim.set_hold(true);
        sim.mult_level = 2;
        sim.world.gifts.clear();
        sim.world.gifts.push(crate::world::Gift {
            id: 9000,
            pos: sim.pos + Vec2::Y,
            gold: true,
            style: 0,
        });
        sim.step(DT);
        assert_eq!(sim.sack_points, GOLD_POINTS * 3);
        assert_eq!(sim.sack_count, 1);
        assert_eq!(sim.banked, 0, "loot is not score until it is stashed");

        sim.sack_points = 1000;
        sim.sack_count = 20;
        sim.spill();
        assert_eq!(sim.sack_count, 13);
        assert_eq!(sim.sack_points, 650);
        assert_eq!(sim.spilled_points, 350);
    }

    #[test]
    fn a_wiped_out_sled_never_slides_back_up_the_mountain() {
        // Dive into the first uphill face (x 30..47) and keep the dive held through the tumble.
        let mut sim = HeistSim::new(1);
        sim.set_hold(true);
        sim.grounded = false;
        sim.air_time = 1.0;
        sim.pos = Vec2::new(34.0, sim.world.height(34.0) + 3.0);
        sim.vel = Vec2::new(15.0, -20.0);
        sim.avalanche_x = sim.pos.x - 40.0;
        let mut x = sim.pos.x;
        let mut tumbled = false;
        for _ in 0..(1.2 / DT) as usize {
            sim.step(DT);
            tumbled |= sim.tumble > 0.0;
            assert!(sim.pos.x >= x, "slid back from {x} to {}", sim.pos.x);
            assert!(sim.vel.x >= 0.0, "moving backwards at {:?}", sim.vel);
            x = sim.pos.x;
        }
        assert_eq!(sim.wipeouts, 1);
        assert!(tumbled && sim.phase == Phase::Playing);
    }

    #[test]
    fn reaching_a_stash_banks_the_sack_and_holds_up_the_avalanche() {
        let mut sim = HeistSim::new(4);
        sim.set_hold(true);
        let stash = sim.next_stash().expect("first stash exists");
        sim.pos = Vec2::new(stash.x - 1.0, stash.y);
        sim.vel = Vec2::new(20.0, 0.0);
        sim.avalanche_x = sim.pos.x - 30.0;
        sim.sack_points = 420;
        sim.sack_count = 12;
        sim.world.gifts.clear();
        let before = sim.avalanche_speed_now();
        for _ in 0..12 {
            sim.step(DT);
        }
        assert_eq!(sim.stashes_reached, 1);
        let evs = sim.drain_events();
        assert_eq!(sim.banked, 420 + 100, "{evs:?}");
        assert_eq!(sim.sack_points, 0);
        assert!(sim.avalanche_speed_now() < before * 0.5, "avalanche should be held up");
        assert!(evs.iter().any(|e| matches!(
            e,
            HeistEvent::Stashed {
                number: 1,
                loot: 420,
                ..
            }
        )));
        sim.world.extend(sim.pos.x + 900.0);
        assert_eq!(sim.next_stash().map(|s| s.number), Some(2));
    }

    #[test]
    fn avalanche_buries_a_dawdler_and_the_sack_is_lost() {
        let mut sim = HeistSim::new(2);
        sim.set_hold(true);
        sim.sack_points = 230;
        sim.avalanche_x = sim.pos.x - 2.0;
        let mut lost = None;
        for _ in 0..240 {
            sim.step(DT);
            for e in sim.drain_events() {
                if let HeistEvent::Buried { lost: l, .. } = e {
                    lost = Some(l);
                }
            }
        }
        assert_eq!(sim.phase, Phase::Buried);
        assert_eq!(lost, Some(230));
        assert_eq!(sim.banked, 0);
    }

    #[test]
    fn avalanche_gets_faster_every_leg_and_never_trails_too_far() {
        for leg in 0..12 {
            assert!(avalanche_speed(leg + 1) > avalanche_speed(leg));
        }
        let sim = run_bot(6, Bot::Marker(0.0), 20.0);
        assert!(sim.lead() <= MAX_LEAD + 0.01);
    }

    #[test]
    fn dive_forecast_matches_what_actually_happens() {
        let mut checked = 0;
        let mut agreed = 0;
        for seed in 1..=6 {
            let mut sim = HeistSim::new(seed);
            sim.set_hold(true);
            let mut forecast: Option<DiveForecast> = None;
            for _ in 0..(25.0 / DT) as usize {
                if sim.grounded {
                    sim.set_hold(sim.world.slope(sim.pos.x) < 0.0);
                    forecast = None;
                } else if forecast.is_none() && sim.vel.y < 0.0 && sim.air_time > 0.3 {
                    forecast = sim.dive_forecast();
                    sim.set_hold(true);
                }
                sim.step(DT);
                for e in sim.drain_events() {
                    if let (HeistEvent::Landed { pos, kind, .. }, Some(f)) = (&e, forecast) {
                        assert!((pos.x - f.pos.x).abs() < 1.0, "landing spot drifted");
                        agreed += (*kind == f.kind) as u32;
                        checked += 1;
                    }
                    if matches!(e, HeistEvent::Landed { .. }) {
                        forecast = None;
                        sim.set_hold(false);
                    }
                }
                if sim.phase == Phase::Buried {
                    break;
                }
            }
        }
        assert!(checked >= 10, "only {checked} forecasts verified");
        assert!(agreed * 20 >= checked * 19, "forecast kind wrong: {agreed}/{checked}");
    }

    #[test]
    fn doing_nothing_or_mashing_loses_and_skill_goes_far() {
        let seeds = 1..=16;
        let never = stats(Bot::Never, seeds.clone(), 600.0);
        let always = stats(Bot::Always, seeds.clone(), 600.0);
        let mash = stats(Bot::Mash, seeds.clone(), 600.0);
        let human = stats(Bot::Marker(0.25), seeds.clone(), 600.0);
        let ace = stats(Bot::Marker(0.03), seeds.clone(), 600.0);
        assert!(never.stashes < 1.0, "coasting reached {}", never.stashes);
        assert!(always.stashes < 1.0, "always-hold reached {}", always.stashes);
        assert!(mash.stashes < 1.6, "mashing reached {}", mash.stashes);
        assert!(human.min_stashes >= 1, "a decent player always banks once");
        assert!(human.stashes >= 3.0, "decent play reached {}", human.stashes);
        assert!(ace.stashes > human.stashes + 1.0, "skill ceiling too low");
        assert!(ace.banked > mash.banked * 8.0 + 500.0);
        assert!(ace.max_stashes < 40, "every run must end eventually");
        // Soaring and reading the marker must beat staying low, on survival and on score.
        let low = stats(Bot::Simple(0.1), seeds.clone(), 600.0);
        let reader = stats(Bot::Human(0.12), seeds.clone(), 600.0);
        assert!(
            reader.stashes > low.stashes + 2.0,
            "{} vs {}",
            reader.stashes,
            low.stashes
        );
        assert!(reader.banked > low.banked * 3.0);
    }

    /// Plays both inputs off [`HeistSim::autopilot`], each with a reaction delay.
    fn run_two_handed(seed: u64, delay: f32, max_secs: f32) -> HeistSim {
        let mut sim = HeistSim::new(seed);
        let mut rng = Rng::new(seed * 104_729 + 7);
        let mut held = Controls {
            tuck: true,
            lift: false,
        };
        let mut pending: Option<(Controls, f32)> = None;
        sim.set_input(true, false);
        for _ in 0..(max_secs / DT) as usize {
            let want = sim.autopilot();
            if want != held {
                match pending {
                    Some((w, _)) if w == want => {}
                    _ => pending = Some((want, delay * rng.range_f32(0.7, 1.4))),
                }
            } else {
                pending = None;
            }
            if let Some((w, t)) = pending {
                if t <= 0.0 {
                    held = w;
                    pending = None;
                } else {
                    pending = Some((w, t - DT));
                }
            }
            sim.set_input(held.tuck, held.lift);
            sim.step(DT);
            sim.drain_events();
            if sim.phase == Phase::Buried {
                break;
            }
        }
        sim
    }

    /// A sim cruising along flat-ish snow at `speed`, ready to pop.
    fn cruising(seed: u64, speed: f32) -> HeistSim {
        let mut sim = HeistSim::new(seed);
        sim.set_input(true, false);
        sim.set_input(false, false);
        sim.avalanche_x = sim.pos.x - MAX_LEAD;
        sim.vel = tangent(sim.world.slope(sim.pos.x)) * speed;
        sim.drain_events();
        sim
    }

    #[test]
    fn either_input_starts_the_getaway_without_popping() {
        let mut sim = HeistSim::new(1);
        sim.set_input(false, true);
        assert_eq!(sim.phase, Phase::Playing);
        assert!(sim.grounded, "the starting press is not a pop");
        assert_eq!(sim.drain_events(), vec![HeistEvent::Started]);
    }

    #[test]
    fn pop_springs_off_the_snow_only_on_the_press_and_faster_goes_higher() {
        let air = |speed: f32| {
            let mut sim = cruising(2, speed);
            sim.set_input(false, true);
            assert!(!sim.grounded, "pop must leave the snow");
            assert!(matches!(
                sim.drain_events().as_slice(),
                [HeistEvent::Popped { power, .. }] if *power == 1.0
            ));
            // Let go at once so this is a pure pop, not a glide.
            sim.set_input(false, false);
            let mut peak: f32 = 0.0;
            while !sim.grounded {
                sim.step(DT);
                peak = peak.max(sim.altitude());
            }
            peak
        };
        let (slow, fast) = (air(12.0), air(34.0));
        assert!(slow > 0.5, "even a slow pop clears the snow: {slow}");
        assert!(fast > slow * 1.5, "speed makes the pop: {fast} vs {slow}");

        // Holding the input down is one pop, not a pogo stick.
        let mut sim = cruising(2, 20.0);
        sim.set_input(false, true);
        for _ in 0..(6.0 / DT) as usize {
            sim.set_input(false, true);
            sim.step(DT);
        }
        assert_eq!(sim.pops, 1);
        // And in the air the press is a glide, never a double jump.
        let mut sim = cruising(2, 20.0);
        sim.set_input(false, true);
        sim.set_input(false, false);
        sim.step(DT);
        let vy = sim.vel.y;
        sim.set_input(false, true);
        assert!(sim.vel.y <= vy);
        assert_eq!(sim.pops, 1);
    }

    #[test]
    fn a_pop_straight_after_landing_is_weak() {
        let mut sim = cruising(2, 24.0);
        sim.ground_time = 0.0;
        sim.set_input(false, true);
        assert!(matches!(
            sim.drain_events().as_slice(),
            [HeistEvent::Popped { power, .. }] if *power < 0.5
        ));
    }

    #[test]
    fn in_the_air_dive_lands_short_glide_lands_long_and_glide_costs_speed() {
        let fly = |tuck: bool, lift: bool| {
            let mut sim = HeistSim::new(5);
            sim.set_input(true, false);
            sim.set_input(false, false);
            sim.avalanche_x = -1000.0;
            sim.grounded = false;
            sim.pos = Vec2::new(40.0, sim.world.height(40.0) + 14.0);
            sim.vel = Vec2::new(26.0, 6.0);
            let predicted = match (tuck, lift) {
                (true, _) => sim.dive_forecast(),
                (_, true) => sim.glide_forecast(),
                _ => sim.float_forecast(),
            }
            .expect("airborne");
            sim.set_input(tuck, lift);
            let mut speed = sim.speed();
            while !sim.grounded {
                speed = sim.speed();
                sim.step(DT);
            }
            assert!((sim.pos.x - predicted.pos.x).abs() < 1.0, "forecast drifted");
            (sim.pos.x, speed)
        };
        let (dive, _) = fly(true, false);
        let (float, float_v) = fly(false, false);
        let (glide, glide_v) = fly(false, true);
        assert!(dive + 6.0 < float, "dive {dive} float {float}");
        assert!(float + 6.0 < glide, "float {float} glide {glide}");
        assert!(
            glide_v < float_v - 2.0,
            "hang time is paid for in speed: {glide_v} vs {float_v}"
        );
    }

    /// A flight over open air from `vel`, held in `stance` for `secs`. Returns the velocity
    /// at the end.
    fn flown(vel: Vec2, stance: Stance, secs: f32) -> Vec2 {
        let mut v = vel;
        for _ in 0..(secs * 240.0) as usize {
            HeistSim::air_step(&mut v, stance, 1.0 / 240.0);
        }
        v
    }

    #[test]
    fn tucked_holds_forward_speed_floating_sheds_some_and_a_flare_sheds_most() {
        for pace in [20.0, 32.0, 44.0] {
            let launch = Vec2::new(pace, 10.0);
            let tuck = flown(launch, Stance::Dive, 1.0);
            let float = flown(launch, Stance::Neutral, 1.0);
            let flare = flown(launch, Stance::Glide, 1.0);
            assert!(tuck.x > float.x && float.x > flare.x, "{pace}: {tuck} {float} {flare}");
            assert!(
                tuck.x > pace * 0.96,
                "a dive keeps its forward speed: {} of {pace}",
                tuck.x
            );
            // The dive is also where speed is made: it comes down far faster than it went up.
            assert!(tuck.length() > launch.length() + 15.0);
            assert!(flare.y > float.y, "a flare sinks slower than a float");
        }
    }

    #[test]
    fn a_flare_costs_about_the_same_every_second_whatever_the_pace() {
        // What a second of flare costs over and above floating for that second.
        let price = |pace: f32| {
            let launch = Vec2::new(pace, 0.0);
            flown(launch, Stance::Neutral, 1.0).x - flown(launch, Stance::Glide, 1.0).x
        };
        for pace in [20.0, 30.0, 40.0, 50.0] {
            let p = price(pace);
            assert!((p - GLIDE_BRAKE).abs() < 0.6, "flare at {pace} m/s costs {p} m/s");
        }
        // A quick flare to stretch a fast jump is cheap, not a handbrake.
        let fast = Vec2::new(44.0, 12.0);
        assert!(flown(fast, Stance::Glide, 0.5).x > 39.0);
        // Out of speed there is no lift left to pay for: the flare stops braking.
        assert!(flown(Vec2::new(3.0, 0.0), Stance::Glide, 3.0).x > 0.5);
    }

    #[test]
    fn flight_path_ends_at_the_landing_and_its_dots_hold_still() {
        let mut sim = HeistSim::new(5);
        sim.set_input(true, false);
        sim.set_input(false, false);
        sim.avalanche_x = -1000.0;
        sim.grounded = false;
        sim.pos = Vec2::new(40.0, sim.world.height(40.0) + 14.0);
        sim.vel = Vec2::new(26.0, 6.0);
        let mut path = Vec::new();
        let land = sim.flight_path(0.1, &mut path).expect("airborne");
        assert_eq!(Some(land), sim.float_forecast());
        assert!(path.len() >= 10 && path.len() <= (land.time / 0.1) as usize + 1);
        assert!(path.windows(2).all(|w| w[1].x > w[0].x), "dots run forwards");
        assert!(path.iter().all(|p| p.x < land.pos.x && p.y > sim.world.height(p.x)));
        // A quarter of a second on, the dots still to come are where they were.
        for _ in 0..30 {
            sim.step(DT);
        }
        let mut later = Vec::new();
        sim.flight_path(0.1, &mut later).expect("still airborne");
        let skipped = path.len() - later.len();
        assert!((2..=3).contains(&skipped), "flew through {skipped} dots");
        for (a, b) in path[skipped..].iter().zip(&later) {
            assert!(a.distance(*b) < 0.2, "dot moved: {a} -> {b}");
        }
        // Changing stance redraws the path to the new landing.
        sim.set_input(true, false);
        let dive = sim.flight_path(0.1, &mut later).expect("airborne");
        assert_eq!(Some(dive), sim.dive_forecast());
        assert!(dive.pos.x < land.pos.x - 6.0);
        // On the snow there is no flight to show.
        while !sim.grounded {
            sim.step(DT);
        }
        assert!(sim.flight_path(0.1, &mut later).is_none() && later.is_empty());
    }

    #[test]
    fn with_both_inputs_down_the_latest_press_wins() {
        let mut sim = cruising(3, 20.0);
        sim.set_input(true, false);
        // Tuck held, pop pressed on top: springs up and flares.
        sim.set_input(true, true);
        assert!(!sim.grounded);
        assert_eq!(sim.stance(), Stance::Glide);
        // Let the pop go with the tuck still down: straight into the dive.
        sim.set_input(true, false);
        assert_eq!(sim.stance(), Stance::Dive);
        // Glide held, dive pressed on top: the dive wins.
        sim.set_input(false, true);
        assert_eq!(sim.stance(), Stance::Glide);
        sim.set_input(true, true);
        assert_eq!(sim.stance(), Stance::Dive);
    }

    #[test]
    fn glide_sets_down_softer_than_a_float_and_never_scores_or_wipes_out() {
        let v = Vec2::new(24.0, -14.0);
        let (kind, glide) = classify_landing(v, 0.6, Stance::Glide, 1.0);
        let (_, float) = classify_landing(v, 0.6, Stance::Neutral, 1.0);
        assert_eq!(kind, Landing::Bump);
        assert!(glide > float);
        assert_ne!(
            classify_landing(Vec2::new(22.0, -16.0), -0.5, Stance::Glide, 1.0).0,
            Landing::Slick
        );
    }

    #[test]
    fn two_handed_play_goes_at_least_as_far_as_one_handed() {
        let seeds = 1..=16u64;
        let n = seeds.clone().count() as f32;
        let (mut stashes, mut banked, mut pops) = (0.0, 0.0, 0.0);
        for seed in seeds.clone() {
            let sim = run_two_handed(seed, 0.16, 600.0);
            stashes += sim.stashes_reached as f32 / n;
            banked += sim.banked as f32 / n;
            pops += sim.pops as f32 / n;
        }
        let one = stats(Bot::Marker(0.16), seeds, 600.0);
        assert!(pops >= 1.0, "the autopilot should be popping: {pops}");
        assert!(stashes >= one.stashes * 0.85, "{stashes} vs {}", one.stashes);
        assert!(banked >= one.banked * 0.85, "{banked} vs {}", one.banked);
    }

    #[test]
    #[ignore = "tuning aid: cargo test -p yeti-heist tuning_table -- --ignored --nocapture"]
    fn tuning_table() {
        for bot in [
            Bot::Never,
            Bot::Always,
            Bot::Mash,
            Bot::Naive,
            Bot::Simple(0.2),
            Bot::Simple(0.1),
            Bot::Human(0.12),
            Bot::Human(0.08),
            Bot::Human(0.04),
            Bot::Marker(0.30),
            Bot::Marker(0.25),
            Bot::Marker(0.20),
            Bot::Marker(0.16),
            Bot::Marker(0.08),
            Bot::Marker(0.0),
        ] {
            let s = stats(bot, 1..=24, 900.0);
            println!(
                "{:<14} stashes={:>5.2} [{:>2}..{:>2}] secs={:>6.1} banked={:>7.0} avg_v={:>5.1} wipeouts={:>5.1} slicks={:>6.1} streak={:>5.1}",
                format!("{bot:?}"),
                s.stashes,
                s.min_stashes,
                s.max_stashes,
                s.secs,
                s.banked,
                s.speed,
                s.wipeouts,
                s.slicks,
                s.best_streak,
            );
        }
        for delay in [0.25, 0.16, 0.03] {
            let (mut st, mut bk, mut pops, mut v, mut slicks) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for seed in 1..=24u64 {
                let sim = run_two_handed(seed, delay, 900.0);
                st += sim.stashes_reached as f32 / 24.0;
                bk += sim.banked as f32 / 24.0;
                pops += sim.pops as f32 / 24.0;
                slicks += sim.slicks as f32 / 24.0;
                v += sim.distance / sim.elapsed.max(0.1) / 24.0;
            }
            println!(
                "TwoHanded({delay}) stashes={st:.2} banked={bk:.0} avg_v={v:.1} pops={pops:.1} slicks={slicks:.1}"
            );
        }
        // Chase feel: how the lead is spread, and whether one wipeout is survivable.
        for bot in [Bot::Human(0.12), Bot::Marker(0.16), Bot::Marker(0.03)] {
            let (mut capped, mut close, mut total, mut sum) = (0.0, 0.0, 0.0, 0.0);
            for seed in 1..=12u64 {
                let (_, leads) = run_bot_traced(seed, bot, 900.0, None);
                for l in leads {
                    total += 1.0;
                    sum += l;
                    capped += (l > MAX_LEAD - 0.5) as u32 as f32;
                    close += (l < 16.0) as u32 as f32;
                }
            }
            println!(
                "{:<14} mean_lead={:.1} capped={:.0}% close={:.0}%",
                format!("{bot:?}"),
                sum / total,
                100.0 * capped / total,
                100.0 * close / total
            );
        }
        for leg in [0u32, 2, 4, 6, 8, 10] {
            let mut ok = 0;
            let mut n = 0;
            for seed in 1..=30u64 {
                let (sim, _) = run_bot_traced(seed, Bot::Marker(0.10), 900.0, Some(leg));
                if sim.wipeouts > 0 {
                    n += 1;
                    ok += (sim.stashes_reached > leg) as u32;
                }
            }
            println!("forced wipeout in leg {leg}: survived to next cave {ok}/{n}");
        }
    }
}

#[cfg(test)]
#[path = "laws.rs"]
mod laws;
