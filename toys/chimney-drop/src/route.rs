//! The Christmas Eve Route: the outer loop wrapped around the drop-timing kernel.
//!
//! One night is a chain of streets flown against a dawn clock. The sack of gifts and the
//! combo streak carry from street to street, a fully lit street buys back time and a visit
//! to the elf depot, and at the depot the perk is chosen the same way everything else in
//! the toy is done: by timing a drop down the right chimney.

use engine::sim::Rng;

use crate::courses::{Course, CourseId, CourseSpec};
use crate::sim::{DropPhase, DropSim, Loadout, MAGNET_PER_STACK, MAX_MULTIPLIER, Mods};

/// Flying seconds on the clock when the night begins.
pub const NIGHT_START: f32 = 60.0;
/// Street bonuses never bank the clock above this (a Night Owl perk may).
pub const CLOCK_CAP: f32 = 90.0;
/// Spare gifts in the sack before the first street's manifest is loaded.
pub const START_SPARES: u32 = 3;
/// Spares the elves add on top of one gift per house at every street.
pub const STREET_SPARES: u32 = 1;
/// Extra spares handed over after a street was left dark, to break a losing run.
pub const CONSOLATION_SPARES: u32 = 2;
pub const FLAWLESS_GIFT_BONUS: u32 = 1;
pub const SACK_CAP: u32 = 30;
pub const NIGHT_OWL_SECONDS: f32 = 15.0;
/// Milk & Cookies pays this for every street fully lit so far tonight.
pub const COOKIE_POINTS: u32 = 500;
/// The last stretch of the night, when the sky starts to lighten.
pub const DAWN_GLOW_SECONDS: f32 = 30.0;
/// An idle depot waves the sleigh on after this long, so a night can't be parked forever.
pub const DEPOT_PATIENCE: f32 = 45.0;
const STREET_HOLD: f32 = 2.0;
const DEPOT_HOLD: f32 = 1.6;
/// A tap can cut an intermission short, but not before the result has registered.
const MIN_HOLD_BEFORE_SKIP: f32 = 0.45;
/// A skipped intermission still takes this long, so the picture can fade out.
const SKIP_HOLD: f32 = 0.25;
const DAWN_WARNINGS: [u32; 2] = [30, 10];

const STREET_NAMES: [&str; 12] = [
    "Holly Lane",
    "Tinsel Terrace",
    "Mistletoe Mews",
    "Gingerbread Row",
    "Nutcracker Close",
    "Candy Cane Court",
    "Sleighbell Street",
    "Frostfall Way",
    "Yule Log Yard",
    "Starlight Rise",
    "Snowglobe Square",
    "Comet Crescent",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perk {
    ChimneyMagnets,
    DecafReindeer,
    ComboMittens,
    NightOwl,
    GoldenWrapping,
    BiggerSack,
    JingleBells,
    MilkAndCookies,
}

impl Perk {
    pub const ALL: [Perk; 8] = [
        Perk::ChimneyMagnets,
        Perk::DecafReindeer,
        Perk::ComboMittens,
        Perk::NightOwl,
        Perk::GoldenWrapping,
        Perk::BiggerSack,
        Perk::JingleBells,
        Perk::MilkAndCookies,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Perk::ChimneyMagnets => "Chimney Magnets",
            Perk::DecafReindeer => "Decaf Reindeer",
            Perk::ComboMittens => "Combo Mittens",
            Perk::NightOwl => "Night Owl",
            Perk::GoldenWrapping => "Golden Wrapping",
            Perk::BiggerSack => "Bigger Sack",
            Perk::JingleBells => "Jingle Bells",
            Perk::MilkAndCookies => "Milk & Cookies",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Perk::ChimneyMagnets => "Near-misses curve into the chimney",
            Perk::DecafReindeer => "Slower sleigh, and the clock slows with it",
            Perk::ComboMittens => "One miss per street keeps the combo",
            Perk::NightOwl => "+15 seconds before dawn",
            Perk::GoldenWrapping => "Swishes score half as much again",
            Perk::BiggerSack => "+1 spare gift at every street",
            Perk::JingleBells => "Combo can climb one step higher",
            Perk::MilkAndCookies => "+500 points per street lit so far",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Perk::ChimneyMagnets => "🧲",
            Perk::DecafReindeer => "🦌",
            Perk::ComboMittens => "🧤",
            Perk::NightOwl => "🦉",
            Perk::GoldenWrapping => "✨",
            Perk::BiggerSack => "🎁",
            Perk::JingleBells => "🔔",
            Perk::MilkAndCookies => "🍪",
        }
    }

    /// How many times the perk can be stacked; `None` means it never runs out.
    pub fn max_stacks(self) -> Option<u8> {
        match self {
            Perk::ChimneyMagnets | Perk::DecafReindeer | Perk::ComboMittens | Perk::NightOwl => Some(2),
            Perk::GoldenWrapping => Some(3),
            Perk::BiggerSack | Perk::JingleBells | Perk::MilkAndCookies => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Perks {
    counts: [u8; Perk::ALL.len()],
}

impl Perks {
    pub fn count(&self, perk: Perk) -> u8 {
        self.counts[perk as usize]
    }

    pub fn total(&self) -> u32 {
        self.counts.iter().map(|c| *c as u32).sum()
    }

    pub fn is_maxed(&self, perk: Perk) -> bool {
        perk.max_stacks().is_some_and(|max| self.count(perk) >= max)
    }

    fn add(&mut self, perk: Perk) {
        let slot = &mut self.counts[perk as usize];
        *slot = slot.saturating_add(1);
    }

    /// Owned perks with their stack counts, in a stable display order.
    pub fn owned(&self) -> impl Iterator<Item = (Perk, u8)> + '_ {
        Perk::ALL
            .into_iter()
            .map(|p| (p, self.count(p)))
            .filter(|(_, n)| *n > 0)
    }

    pub fn mods(&self) -> Mods {
        Mods {
            magnet: MAGNET_PER_STACK * self.count(Perk::ChimneyMagnets) as f32,
            combo_guards: self.count(Perk::ComboMittens) as u32,
            // The plain swish bonus is 50, so each stack is worth half of it again.
            swish_bonus: 25 * self.count(Perk::GoldenWrapping) as u32,
            max_multiplier: MAX_MULTIPLIER + self.count(Perk::JingleBells) as u32,
            // Unused gifts stay in the sack for the next street instead of cashing out.
            spare_bonus: 0,
        }
    }

    /// Decaf slows the sleigh and the dawn clock by the same factor: every drop window
    /// lasts longer, and a pass costs no more of the night than it did.
    pub fn pace(&self) -> f32 {
        0.88_f32.powi(self.count(Perk::DecafReindeer) as i32)
    }

    fn street_spares(&self) -> u32 {
        STREET_SPARES + self.count(Perk::BiggerSack) as u32
    }
}

/// SplitMix64 finaliser: decorrelates per-stop seeds drawn from one night seed.
fn mix(seed: u64, salt: u64) -> u64 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Seconds a fully lit street at 0-based `stop` puts back on the clock. Every stop buys a
/// little less, so however sharp the timing, dawn always comes.
pub fn street_time_bonus(stop: u32, flawless: bool) -> f32 {
    let stop = stop as f32;
    let base = (9.0 - 0.7 * stop).max(2.0);
    let extra = (4.0 - 0.4 * stop).max(1.0);
    if flawless { base + extra } else { base }
}

/// Points for lighting the whole street at 0-based `stop`: worth more the deeper the night.
pub fn street_points(stop: u32, flawless: bool) -> u32 {
    (stop + 1) * if flawless { 500 } else { 200 }
}

/// The street flown at 0-based `stop` of a night: the four archetypes in rotation, a little
/// longer and a little quicker each stop. The ramp tops out so that late streets stay
/// within human reach; from there the shrinking time bonus does the squeezing.
pub fn street_spec(night_seed: u64, stop: u32, perks: &Perks) -> (CourseId, CourseSpec) {
    let id = CourseId::ALL[stop as usize % CourseId::ALL.len()];
    let ramp = (stop as f32 / 4.0).min(3.0);
    let mut spec = id.spec();
    spec.name = STREET_NAMES[stop as usize % STREET_NAMES.len()];
    spec.seed = mix(night_seed, stop as u64 + 1);
    spec.houses = (5 + (stop as usize + 1) / 2).min(9);
    spec.spare_gifts = perks.street_spares();
    spec.sleigh_speed = (spec.sleigh_speed * (1.0 + 0.08 * ramp)).min(12.0) * perks.pace();
    // Scaled, not added: a still street stays still, as its description promises.
    spec.wind_base *= 1.0 + 0.15 * ramp;
    spec.wind_gust *= 1.0 + 0.15 * ramp;
    (id, spec)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Street,
    Depot,
    /// Dawn has broken; the night is scored and done.
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NightEvent {
    StreetStart {
        /// 1-based street number.
        number: u32,
    },
    StreetLit {
        flawless: bool,
        /// Seconds actually put back on the clock (less than the bonus if it was full).
        seconds: f32,
        /// Bonus gifts actually added to the sack.
        gifts: u32,
        points: u32,
    },
    /// The sack ran dry with houses still dark: no depot, no bonus.
    StreetLeftDark {
        dark: u32,
    },
    DepotOpen,
    PerkGained {
        perk: Perk,
        /// Depot hut whose chimney took the gift.
        hut: usize,
    },
    PerkMissed,
    DawnWarning {
        seconds: u32,
    },
    Dawn,
}

#[derive(Clone, Debug)]
pub struct Night {
    pub seed: u64,
    /// 0-based index of the street being flown (or the one just left, at the depot).
    pub stop: u32,
    pub stage: Stage,
    /// Flying seconds left before dawn.
    pub clock: f32,
    /// Points banked from finished streets (the street in progress keeps its own).
    pub score: u32,
    pub houses_lit: u32,
    /// Streets with every house lit.
    pub streets_lit: u32,
    pub best_streak: u32,
    pub perks: Perks,
    /// The three perks on the depot's chimneys, hut by hut.
    pub offer: [Perk; 3],
    /// Bumps every time the active [`DropSim`] is swapped for a new street or depot.
    pub serial: u32,
    sack: u32,
    streak: u32,
    /// The active street's results are already folded into the totals.
    banked: bool,
    /// The last street was left dark, so the next one comes with consolation spares.
    consolation: bool,
    hold: f32,
    hold_elapsed: f32,
    depot_time: f32,
    next: Stage,
    warned: usize,
    rng: Rng,
    events: Vec<NightEvent>,
}

impl Night {
    /// Starts a night and returns it with its first street.
    pub fn begin(seed: u64) -> (Self, DropSim) {
        let mut night = Self {
            seed,
            stop: 0,
            stage: Stage::Street,
            clock: NIGHT_START,
            score: 0,
            houses_lit: 0,
            streets_lit: 0,
            best_streak: 0,
            perks: Perks::default(),
            offer: [Perk::BiggerSack, Perk::JingleBells, Perk::MilkAndCookies],
            serial: 0,
            sack: START_SPARES,
            streak: 0,
            banked: false,
            consolation: false,
            hold: 0.0,
            hold_elapsed: 0.0,
            depot_time: 0.0,
            next: Stage::Street,
            warned: 0,
            rng: Rng::new(mix(seed, 0xD3_9A7)),
            events: Vec::new(),
        };
        let sim = night.open_street();
        (night, sim)
    }

    pub fn drain_events(&mut self) -> Vec<NightEvent> {
        std::mem::take(&mut self.events)
    }

    /// 1-based number of the street being flown.
    pub fn street_number(&self) -> u32 {
        self.stop + 1
    }

    /// Night score including whatever the street in progress has earned so far.
    pub fn total_score(&self, sim: &DropSim) -> u32 {
        if self.banked {
            self.score
        } else {
            self.score + sim.score
        }
    }

    /// Houses lit tonight including the street in progress.
    pub fn total_houses(&self, sim: &DropSim) -> u32 {
        if self.banked {
            self.houses_lit
        } else {
            self.houses_lit + sim.lit_count() as u32
        }
    }

    /// Gifts in the sack right now (the depot's free gift is not part of it).
    pub fn gifts(&self, sim: &DropSim) -> u32 {
        if self.banked { self.sack } else { sim.gifts_left }
    }

    /// The combo multiplier the night is carrying (depot drops don't touch it).
    pub fn multiplier(&self, sim: &DropSim) -> u32 {
        if self.banked {
            (self.streak + 1).min(self.perks.mods().max_multiplier)
        } else {
            sim.multiplier()
        }
    }

    /// 0 for most of the night, rising to 1 as the last seconds before dawn run out.
    pub fn dawn_glow(&self) -> f32 {
        match self.stage {
            Stage::Over => 1.0,
            _ => (1.0 - self.clock / DAWN_GLOW_SECONDS).clamp(0.0, 1.0),
        }
    }

    /// True while a finished street or depot is being shown before the sleigh moves on.
    pub fn in_intermission(&self) -> bool {
        self.stage != Stage::Over && self.hold > 0.0
    }

    /// Seconds until the sleigh moves on (0 outside an intermission).
    pub fn intermission_left(&self) -> f32 {
        if self.in_intermission() { self.hold } else { 0.0 }
    }

    /// Cuts the intermission short. Returns whether it did anything.
    pub fn skip_intermission(&mut self) -> bool {
        if self.in_intermission() && self.hold_elapsed >= MIN_HOLD_BEFORE_SKIP && self.hold > SKIP_HOLD {
            self.hold = SKIP_HOLD;
            true
        } else {
            false
        }
    }

    /// Advances the night and its active street by one fixed step.
    pub fn step(&mut self, sim: &mut DropSim, dt: f32) {
        let was_flying = sim.phase == DropPhase::Flying;
        sim.step(dt);
        if self.stage == Stage::Over {
            return;
        }

        // The clock only runs while there is still something to deliver on a street.
        if self.stage == Stage::Street && was_flying && !sim.is_closed() && !sim.all_lit() {
            self.clock = (self.clock - dt * self.perks.pace()).max(0.0);
            while self.warned < DAWN_WARNINGS.len() && self.clock <= DAWN_WARNINGS[self.warned] as f32 {
                self.events.push(NightEvent::DawnWarning {
                    seconds: DAWN_WARNINGS[self.warned],
                });
                self.warned += 1;
            }
            if self.clock <= 0.0 {
                sim.call_time();
            }
        }

        // The depot is off the clock, but the elves won't wait all night.
        if self.stage == Stage::Depot && was_flying && !sim.is_closed() {
            self.depot_time += dt;
            if self.depot_time >= DEPOT_PATIENCE {
                sim.call_time();
            }
        }

        if was_flying && sim.phase == DropPhase::Finished {
            match self.stage {
                Stage::Street => self.close_street(sim),
                Stage::Depot => self.close_depot(sim),
                Stage::Over => {}
            }
        }

        if self.in_intermission() {
            self.hold -= dt;
            self.hold_elapsed += dt;
            if self.hold <= 0.0 {
                self.hold = 0.0;
                *sim = match self.next {
                    Stage::Depot => self.open_depot(),
                    _ => {
                        self.stop += 1;
                        self.open_street()
                    }
                };
            }
        }
    }

    fn close_street(&mut self, sim: &DropSim) {
        self.score += sim.score;
        self.houses_lit += sim.lit_count() as u32;
        self.best_streak = self.best_streak.max(sim.best_streak);
        self.streak = sim.streak;
        self.sack = sim.gifts_left;
        self.banked = true;

        if sim.all_lit() {
            let flawless = sim.misses == 0;
            let points = street_points(self.stop, flawless);
            let before = self.clock;
            self.clock = self
                .clock
                .max((self.clock + street_time_bonus(self.stop, flawless)).min(CLOCK_CAP));
            self.rearm_warnings();
            let gifts = if flawless {
                self.add_gifts(FLAWLESS_GIFT_BONUS)
            } else {
                0
            };
            self.streets_lit += 1;
            self.score += points;
            self.consolation = false;
            self.events.push(NightEvent::StreetLit {
                flawless,
                seconds: self.clock - before,
                gifts,
                points,
            });
            self.next = Stage::Depot;
        } else {
            let dark = (sim.lit.len() - sim.lit_count()) as u32;
            self.consolation = true;
            self.events.push(NightEvent::StreetLeftDark { dark });
            self.next = Stage::Street;
        }

        // A street finished at the buzzer earns its time back and the night goes on.
        if self.clock <= 0.0 {
            self.stage = Stage::Over;
            self.hold = 0.0;
            self.events.push(NightEvent::Dawn);
        } else {
            self.begin_hold(STREET_HOLD);
        }
    }

    fn close_depot(&mut self, sim: &DropSim) {
        match sim.lit.iter().position(|l| *l) {
            Some(hut) => {
                let perk = self.offer[hut.min(self.offer.len() - 1)];
                self.perks.add(perk);
                match perk {
                    Perk::NightOwl => {
                        // The owl is rare enough to be allowed past the cap.
                        self.clock += NIGHT_OWL_SECONDS;
                        self.rearm_warnings();
                    }
                    Perk::MilkAndCookies => self.score += COOKIE_POINTS * self.streets_lit,
                    _ => {}
                }
                self.events.push(NightEvent::PerkGained { perk, hut });
            }
            None => self.events.push(NightEvent::PerkMissed),
        }
        self.next = Stage::Street;
        self.begin_hold(DEPOT_HOLD);
    }

    fn begin_hold(&mut self, seconds: f32) {
        self.hold = seconds;
        self.hold_elapsed = 0.0;
    }

    /// Adds to the sack up to its cap; returns how many actually went in.
    fn add_gifts(&mut self, gifts: u32) -> u32 {
        let before = self.sack;
        self.sack = (self.sack + gifts).min(SACK_CAP);
        self.sack - before
    }

    /// Re-arms any dawn warning the clock has climbed back above.
    fn rearm_warnings(&mut self) {
        while self.warned > 0 && self.clock > DAWN_WARNINGS[self.warned - 1] as f32 {
            self.warned -= 1;
        }
    }

    fn open_street(&mut self) -> DropSim {
        let (id, spec) = street_spec(self.seed, self.stop, &self.perks);
        let course = Course::from_spec(id, spec);
        let mut manifest = course.houses.len() as u32 + spec.spare_gifts;
        if std::mem::take(&mut self.consolation) {
            manifest += CONSOLATION_SPARES;
        }
        self.add_gifts(manifest);
        // Whatever the cap, a street always starts with a gift for every house.
        self.sack = self.sack.max(course.houses.len() as u32);
        self.stage = Stage::Street;
        self.banked = false;
        self.serial += 1;
        self.events.push(NightEvent::StreetStart {
            number: self.street_number(),
        });
        DropSim::from_course(
            course,
            Loadout {
                gifts: self.sack,
                streak: self.streak,
                mods: self.perks.mods(),
            },
        )
    }

    fn open_depot(&mut self) -> DropSim {
        self.offer = self.roll_offer();
        self.stage = Stage::Depot;
        self.banked = true;
        self.depot_time = 0.0;
        self.serial += 1;
        self.events.push(NightEvent::DepotOpen);
        let course = Course::depot(mix(self.seed, 0xDE_907 + self.stop as u64));
        DropSim::from_course(
            course,
            Loadout {
                // One gift on the house: it is the choice, not part of the sack.
                gifts: 1,
                streak: 0,
                mods: Mods {
                    spare_bonus: 0,
                    ..Mods::default()
                },
            },
        )
    }

    /// Three different perks that can still be taken.
    fn roll_offer(&mut self) -> [Perk; 3] {
        let mut pool: Vec<Perk> = Perk::ALL.into_iter().filter(|p| !self.perks.is_maxed(*p)).collect();
        let mut pick = || {
            let i = (self.rng.next_u64() % pool.len() as u64) as usize;
            pool.swap_remove(i)
        };
        [pick(), pick(), pick()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DropEvent, PreviewOutcome, tests::aim_at};

    const DT: f32 = 1.0 / 120.0;

    fn run(night: &mut Night, sim: &mut DropSim, seconds: f32) -> Vec<NightEvent> {
        let mut events = Vec::new();
        for _ in 0..(seconds / DT) as usize {
            night.step(sim, DT);
            events.extend(night.drain_events());
        }
        events
    }

    fn run_until_swap(night: &mut Night, sim: &mut DropSim) -> Vec<NightEvent> {
        let serial = night.serial;
        let mut events = Vec::new();
        for _ in 0..(10.0 / DT) as usize {
            if night.serial != serial || night.stage == Stage::Over {
                break;
            }
            night.step(sim, DT);
            events.extend(night.drain_events());
        }
        events
    }

    /// Lights every house on the active street with teleported, perfectly aimed drops,
    /// then flies on to whatever comes next.
    fn light_street(night: &mut Night, sim: &mut DropSim) -> Vec<NightEvent> {
        let mut events = Vec::new();
        for house in 0..sim.course.houses.len() {
            assert!(aim_at(sim, house, 1.0), "house {house} unreachable");
            assert!(sim.drop_gift());
            for _ in 0..(3.0 / DT) as usize {
                night.step(sim, DT);
                events.extend(night.drain_events());
                if sim.lit[house] {
                    break;
                }
            }
        }
        events.extend(run_until_swap(night, sim));
        events
    }

    fn dump_one_in_the_snow(sim: &mut DropSim) -> bool {
        sim.sleigh_x = -14.0;
        sim.sleigh_vx = 0.0;
        sim.drop_gift()
    }

    #[test]
    fn perk_pool_always_fills_an_offer() {
        let unlimited = Perk::ALL.iter().filter(|p| p.max_stacks().is_none()).count();
        assert!(unlimited >= 3, "an offer needs three perks even with everything maxed");
        for (i, p) in Perk::ALL.into_iter().enumerate() {
            assert_eq!(p as usize, i, "Perk::ALL must be in discriminant order");
        }
    }

    #[test]
    fn route_streets_are_well_formed_and_reachable_both_ways() {
        let mut loaded = Perks::default();
        for p in [
            Perk::DecafReindeer,
            Perk::DecafReindeer,
            Perk::ChimneyMagnets,
            Perk::ChimneyMagnets,
        ] {
            loaded.add(p);
        }
        for (seed, perks) in [(1u64, Perks::default()), (7920, loaded)] {
            for stop in [0u32, 2, 3, 7, 14, 27] {
                let (id, spec) = street_spec(seed, stop, &perks);
                assert!(spec.sleigh_speed <= 12.0);
                let course = Course::from_spec(id, spec);
                let mut prev_right = 0.0;
                for h in &course.houses {
                    assert!(h.x - h.half_w > prev_right);
                    prev_right = h.x + h.half_w;
                    assert!((h.chimney_x - h.x).abs() + h.chimney_w * 0.5 <= h.half_w + 1e-3);
                    assert!(h.chimney_top <= 10.6);
                    assert!(h.flue_half() * 2.0 > 1.2);
                    for edge in [-0.5, 0.5] {
                        let x = h.chimney_x + edge * h.chimney_w;
                        assert!(h.chimney_top > h.roof_y_at(x) + 0.9);
                    }
                }
                let mut sim = DropSim::from_course(
                    course,
                    Loadout {
                        gifts: 9,
                        streak: 0,
                        mods: perks.mods(),
                    },
                );
                for house in 0..sim.course.houses.len() {
                    for dir in [1.0, -1.0] {
                        assert!(
                            aim_at(&mut sim, house, dir),
                            "seed {seed} stop {stop} house {house} dir {dir} unreachable"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn calm_streets_stay_calm_and_late_streets_stay_within_reach() {
        let perks = Perks::default();
        for stop in (0..40).step_by(4) {
            let (id, spec) = street_spec(5, stop, &perks);
            assert_eq!(id, CourseId::CalmSuburbia);
            assert_eq!(
                (spec.wind_base, spec.wind_gust),
                (0.0, 0.0),
                "\"still air\" must stay true"
            );
        }
        let early = street_spec(5, 3, &perks).1;
        let late = street_spec(5, 39, &perks).1;
        assert!(late.sleigh_speed >= early.sleigh_speed);
        assert_eq!(late.chimney_w, early.chimney_w);
        // The narrowest green window of the night is still several frames long.
        let window = (late.chimney_w - 0.48) / late.sleigh_speed;
        assert!(window > 0.12, "late Blitz window is only {window}s");
    }

    #[test]
    fn depot_huts_are_reachable_and_spaced_apart() {
        for seed in 0..12u64 {
            let course = Course::depot(mix(seed, 5));
            assert!(course.depot);
            assert_eq!(course.houses.len(), 3);
            for pair in course.houses.windows(2) {
                assert!(pair[1].chimney_x - pair[0].chimney_x > 5.0);
            }
            let mut sim = DropSim::from_course(
                course,
                Loadout {
                    gifts: 1,
                    streak: 0,
                    mods: Mods::default(),
                },
            );
            for hut in 0..3 {
                for dir in [1.0, -1.0] {
                    assert!(aim_at(&mut sim, hut, dir), "seed {seed} hut {hut} unreachable");
                }
            }
        }
    }

    #[test]
    fn lit_street_buys_time_then_the_depot_drop_picks_the_perk() {
        let (mut night, mut sim) = Night::begin(0xC0FFEE);
        assert_eq!(night.drain_events(), vec![NightEvent::StreetStart { number: 1 }]);
        let houses = sim.course.houses.len() as u32;
        assert_eq!(sim.gifts_left, START_SPARES + houses + STREET_SPARES);

        let events = light_street(&mut night, &mut sim);
        let lit = events
            .iter()
            .find_map(|e| match e {
                NightEvent::StreetLit {
                    flawless,
                    seconds,
                    gifts,
                    points,
                } => Some((*flawless, *seconds, *gifts, *points)),
                _ => None,
            })
            .expect("street lit");
        assert_eq!(
            (lit.0, lit.2, lit.3),
            (true, FLAWLESS_GIFT_BONUS, street_points(0, true))
        );
        assert!((lit.1 - street_time_bonus(0, true)).abs() < 1e-3);
        assert!(events.contains(&NightEvent::DepotOpen));
        assert_eq!(night.stage, Stage::Depot);
        assert!(sim.course.depot);
        assert_eq!(
            (night.streets_lit, night.houses_lit, night.best_streak),
            (1, houses, houses)
        );
        assert_eq!(night.gifts(&sim), START_SPARES + STREET_SPARES + FLAWLESS_GIFT_BONUS);
        assert_eq!(night.multiplier(&sim), houses + 1);
        let score_before_depot = night.total_score(&sim);
        let clock = night.clock;

        // The depot is off the clock and its gift is free.
        run(&mut night, &mut sim, 5.0);
        assert_eq!(night.clock, clock);
        assert_eq!(sim.gifts_left, 1);

        let want = night.offer[1];
        assert!(aim_at(&mut sim, 1, 1.0));
        assert!(sim.drop_gift());
        let events = run_until_swap(&mut night, &mut sim);
        assert!(events.contains(&NightEvent::PerkGained { perk: want, hut: 1 }));
        assert!(events.contains(&NightEvent::StreetStart { number: 2 }));
        assert_eq!(night.perks.count(want), 1);
        assert_eq!(night.stage, Stage::Street);
        let cookies = if want == Perk::MilkAndCookies { COOKIE_POINTS } else { 0 };
        assert_eq!(
            night.total_score(&sim),
            score_before_depot + cookies,
            "depot drops score nothing"
        );

        // Sack and combo carry on to street two.
        let carried = START_SPARES + STREET_SPARES + FLAWLESS_GIFT_BONUS;
        let spares = STREET_SPARES + u32::from(want == Perk::BiggerSack);
        assert_eq!(sim.gifts_left, carried + sim.course.houses.len() as u32 + spares);
        assert_eq!(sim.streak, houses);
    }

    #[test]
    fn a_fluffed_depot_drop_earns_nothing_and_costs_nothing() {
        let (mut night, mut sim) = Night::begin(42);
        light_street(&mut night, &mut sim);
        assert_eq!(night.stage, Stage::Depot);
        let combo = night.multiplier(&sim);
        assert!(combo > 1);
        assert!(dump_one_in_the_snow(&mut sim));

        let mut missed = false;
        let mut events = Vec::new();
        while night.stage == Stage::Depot {
            night.step(&mut sim, DT);
            events.extend(night.drain_events());
            if night.stage == Stage::Depot {
                missed |= sim.drain_events().iter().any(|e| matches!(e, DropEvent::Missed { .. }));
                assert_eq!(night.multiplier(&sim), combo, "the depot must not touch the combo");
            }
        }
        assert!(missed);
        assert!(events.contains(&NightEvent::PerkMissed));
        assert_eq!(night.perks.total(), 0);
        assert_eq!((night.stage, night.street_number()), (Stage::Street, 2));
        assert_eq!(sim.multiplier(), combo);
    }

    #[test]
    fn an_idle_depot_eventually_waves_the_sleigh_on() {
        let (mut night, mut sim) = Night::begin(42);
        light_street(&mut night, &mut sim);
        assert_eq!(night.stage, Stage::Depot);
        let events = run(&mut night, &mut sim, DEPOT_PATIENCE + 4.0);
        assert!(events.contains(&NightEvent::PerkMissed));
        assert_eq!(night.stage, Stage::Street);
    }

    #[test]
    fn dawn_ends_the_night_and_nothing_moves_afterwards() {
        let (mut night, mut sim) = Night::begin(7);
        let events = run(&mut night, &mut sim, NIGHT_START + 3.0);
        let warnings: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                NightEvent::DawnWarning { seconds } => Some(*seconds),
                _ => None,
            })
            .collect();
        assert_eq!(warnings, vec![30, 10]);
        assert_eq!(events.iter().filter(|e| **e == NightEvent::Dawn).count(), 1);
        assert_eq!(night.stage, Stage::Over);
        assert_eq!(night.dawn_glow(), 1.0);
        assert!(!sim.can_drop() && !sim.drop_gift());
        assert!(!night.in_intermission() && !night.skip_intermission());

        let serial = night.serial;
        assert!(run(&mut night, &mut sim, 10.0).is_empty());
        assert_eq!(night.serial, serial);
        assert_eq!(night.stage, Stage::Over);
    }

    #[test]
    fn an_empty_sack_moves_on_without_a_depot_or_a_bonus_but_with_consolation() {
        let (mut night, mut sim) = Night::begin(99);
        let houses = sim.course.houses.len() as u32;
        let mut events = Vec::new();
        let mut flown = 0.0;
        while night.serial == 1 {
            if dump_one_in_the_snow(&mut sim) {
                // Only the flight of each dumped gift is on the clock here.
            }
            events.extend(run(&mut night, &mut sim, 0.5));
            flown += 0.5;
        }
        assert!(events.contains(&NightEvent::StreetLeftDark { dark: houses }));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, NightEvent::DepotOpen | NightEvent::StreetLit { .. }))
        );
        assert_eq!(
            (night.stage, night.street_number(), night.streets_lit),
            (Stage::Street, 2, 0)
        );
        assert!(night.clock <= NIGHT_START && night.clock > NIGHT_START - flown - 0.1);
        assert_eq!(
            sim.gifts_left,
            sim.course.houses.len() as u32 + STREET_SPARES + CONSOLATION_SPARES
        );
        assert_eq!(sim.streak, 0);
    }

    #[test]
    fn a_street_finished_at_the_buzzer_keeps_the_night_alive() {
        let (mut night, mut sim) = Night::begin(0xBEEF);
        let last = sim.course.houses.len() - 1;
        for house in 0..last {
            assert!(aim_at(&mut sim, house, 1.0));
            assert!(sim.drop_gift());
            run(&mut night, &mut sim, 2.5);
        }
        // The last gift is in the air when the clock runs out.
        assert!(aim_at(&mut sim, last, 1.0));
        assert!(sim.drop_gift());
        night.clock = 0.05;
        let events = run(&mut night, &mut sim, 5.0);
        assert!(events.iter().any(|e| matches!(e, NightEvent::StreetLit { .. })));
        assert!(!events.contains(&NightEvent::Dawn));
        assert_ne!(night.stage, Stage::Over);
        assert!(night.clock >= street_time_bonus(0, true) - 0.01);
    }

    #[test]
    fn bonuses_report_what_was_actually_banked() {
        let (mut night, mut sim) = Night::begin(5);
        night.clock = CLOCK_CAP - 2.0;
        let events = light_street(&mut night, &mut sim);
        let seconds = events
            .iter()
            .find_map(|e| match e {
                NightEvent::StreetLit { seconds, .. } => Some(*seconds),
                _ => None,
            })
            .unwrap();
        assert!(seconds > 0.0 && seconds < street_time_bonus(0, true), "got {seconds}");
        assert!((night.clock - CLOCK_CAP).abs() < 1e-3);

        // A Night Owl is allowed to push past the cap, and a later street never claws it back.
        night.offer = [Perk::NightOwl; 3];
        assert!(aim_at(&mut sim, 0, 1.0));
        assert!(sim.drop_gift());
        run_until_swap(&mut night, &mut sim);
        assert!((night.clock - (CLOCK_CAP + NIGHT_OWL_SECONDS)).abs() < 1e-3);
    }

    #[test]
    fn time_bonuses_shrink_with_every_stop_but_never_vanish() {
        for stop in 0..40 {
            for flawless in [false, true] {
                let now = street_time_bonus(stop, flawless);
                let next = street_time_bonus(stop + 1, flawless);
                assert!(next <= now && next >= 2.0);
            }
            assert!(street_time_bonus(stop, true) > street_time_bonus(stop, false));
            assert!(street_points(stop + 1, true) > street_points(stop, true));
        }
    }

    #[test]
    fn decaf_slows_the_sleigh_and_the_clock_together() {
        let mut perks = Perks::default();
        let plain = street_spec(3, 0, &perks).1.sleigh_speed;
        perks.add(Perk::DecafReindeer);
        assert!((street_spec(3, 0, &perks).1.sleigh_speed / plain - 0.88).abs() < 1e-4);

        let (mut night, mut sim) = Night::begin(3);
        night.perks.add(Perk::DecafReindeer);
        let clock = night.clock;
        run(&mut night, &mut sim, 10.0);
        assert!((clock - night.clock - 8.8).abs() < 0.05);
    }

    #[test]
    fn a_tap_can_skip_the_intermission_but_not_instantly() {
        let (mut night, mut sim) = Night::begin(3);
        let serial = night.serial;
        for house in 0..sim.course.houses.len() {
            assert!(aim_at(&mut sim, house, 1.0));
            assert!(sim.drop_gift());
            for _ in 0..(2.5 / DT) as usize {
                night.step(&mut sim, DT);
                if night.in_intermission() {
                    break;
                }
            }
        }
        assert!(night.in_intermission());
        assert!(!night.skip_intermission(), "too soon to have read the result");
        run(&mut night, &mut sim, MIN_HOLD_BEFORE_SKIP + 0.05);
        assert_eq!(night.serial, serial);
        assert!(night.skip_intermission());
        assert!(!night.skip_intermission(), "a second tap has nothing left to skip");
        run(&mut night, &mut sim, SKIP_HOLD + 0.05);
        assert_eq!(night.serial, serial + 1);
        assert_eq!(night.stage, Stage::Depot);
    }

    #[test]
    fn offers_are_distinct_and_skip_maxed_perks() {
        let (mut night, _sim) = Night::begin(11);
        for p in [Perk::GoldenWrapping, Perk::GoldenWrapping, Perk::GoldenWrapping] {
            night.perks.add(p);
        }
        night.perks.add(Perk::ChimneyMagnets);
        night.perks.add(Perk::ChimneyMagnets);
        for _ in 0..200 {
            let offer = night.roll_offer();
            assert!(offer[0] != offer[1] && offer[1] != offer[2] && offer[0] != offer[2]);
            assert!(!offer.contains(&Perk::GoldenWrapping));
            assert!(!offer.contains(&Perk::ChimneyMagnets));
        }
    }

    /// Plays a whole night with a bot that aims for the middle of each green window and
    /// is off by up to `err` seconds either way on every tap. Returns
    /// `(streets lit, flying seconds, whether dawn came)`.
    fn bot_night(seed: u64, err: f32) -> (u32, f32, bool) {
        let (mut night, mut sim) = Night::begin(seed);
        let mut nerves = Rng::new(seed ^ 0xB07);
        let mut pending: Option<f32> = None;
        // Houses a gift is already on its way to, so several can be in the air at once.
        let mut claimed: Vec<bool> = Vec::new();
        let mut serial = 0;
        let mut flown = 0.0;
        let mut tick = 0u32;
        while night.stage != Stage::Over && flown < 900.0 {
            tick += 1;
            if night.serial != serial || sim.live_gifts() == 0 {
                serial = night.serial;
                claimed = vec![false; sim.course.houses.len()];
            }
            // Polling the bombsight every other step is plenty for a bot.
            if tick % 2 == 0 && pending.is_none() && sim.can_drop() {
                if let PreviewOutcome::Chimney(i) = sim.predict_drop().outcome {
                    if !sim.lit[i] && !claimed[i] {
                        claimed[i] = true;
                        let speed = sim.sleigh_vx.abs().max(1.0);
                        let half_window = sim.course.houses[i].flue_half() / speed;
                        pending = Some((half_window + err * (2.0 * nerves.next_f32() - 1.0)).max(0.0));
                    }
                }
            }
            if let Some(t) = pending.as_mut() {
                *t -= DT;
                if *t <= 0.0 {
                    sim.drop_gift();
                    pending = None;
                }
            }
            night.step(&mut sim, DT);
            night.drain_events();
            sim.drain_events();
            flown += DT;
        }
        (night.streets_lit, flown, night.stage == Stage::Over)
    }

    #[test]
    fn every_night_reaches_dawn_and_sharper_timing_goes_further() {
        let (mut sharp_total, mut sloppy_total) = (0, 0);
        for seed in [2u64, 3, 5] {
            let (sharp, sharp_time, sharp_over) = bot_night(seed, 0.0);
            let (sloppy, sloppy_time, sloppy_over) = bot_night(seed, 0.2);
            assert!(sharp_over && sloppy_over, "seed {seed}: dawn must always come");
            assert!(sharp_time < 600.0, "seed {seed}: a perfect night ran {sharp_time}s");
            assert!(sloppy_time >= NIGHT_START - 1.0);
            assert!(sharp >= 6, "seed {seed}: a frame-perfect bot lit only {sharp} streets");
            sharp_total += sharp;
            sloppy_total += sloppy;
        }
        assert!(
            sharp_total >= sloppy_total * 2,
            "timing should matter: sharp {sharp_total} vs sloppy {sloppy_total}"
        );
    }
}
