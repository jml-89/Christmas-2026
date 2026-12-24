//! The Christmas Eve Route: the outer loop wrapped around the drop-timing kernel.
//!
//! One night is a chain of streets flown against a dawn clock. The sack of gifts and the
//! combo streak carry from street to street, a fully lit street buys back time and a visit
//! to the elf depot, and at the depot the perk is chosen the same way everything else in
//! the toy is done: by timing a drop down the right chimney.

use engine::sim::Rng;

use crate::courses::{Course, CourseId, CourseSpec};
use crate::sim::{DropPhase, DropSim, Loadout, Mods};

/// Flying seconds on the clock when the night begins.
pub const NIGHT_START: f32 = 80.0;
/// The clock never banks more than this, however well the night is going.
pub const CLOCK_CAP: f32 = 120.0;
/// Seconds bought back by lighting a whole street early in the night.
pub const STREET_TIME_BONUS: f32 = 10.0;
/// Extra seconds for lighting a street without losing a single gift.
pub const FLAWLESS_TIME_BONUS: f32 = 5.0;
pub const FLAWLESS_GIFT_BONUS: u32 = 1;
pub const STREET_POINTS: u32 = 200;
pub const FLAWLESS_POINTS: u32 = 300;
/// Spare gifts in the sack before the first street's manifest is loaded.
pub const START_SPARES: u32 = 3;
/// Spares the elves add on top of one gift per house at every street.
pub const STREET_SPARES: u32 = 1;
pub const SACK_CAP: u32 = 30;
pub const NIGHT_OWL_SECONDS: f32 = 20.0;
pub const COOKIE_POINTS: u32 = 1000;
/// The last stretch of the night, when the sky starts to lighten.
pub const DAWN_GLOW_SECONDS: f32 = 30.0;
const STREET_HOLD: f32 = 2.0;
const DEPOT_HOLD: f32 = 1.6;
/// A tap can cut an intermission short, but not before the result has registered.
const MIN_HOLD_BEFORE_SKIP: f32 = 0.45;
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
    HeavyRibbons,
    ChimneyMagnets,
    DecafReindeer,
    ComboMittens,
    HairpinHarness,
    BottomlessSack,
    NightOwl,
    GoldenWrapping,
    MilkAndCookies,
}

impl Perk {
    pub const ALL: [Perk; 9] = [
        Perk::HeavyRibbons,
        Perk::ChimneyMagnets,
        Perk::DecafReindeer,
        Perk::ComboMittens,
        Perk::HairpinHarness,
        Perk::BottomlessSack,
        Perk::NightOwl,
        Perk::GoldenWrapping,
        Perk::MilkAndCookies,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Perk::HeavyRibbons => "Lead Ribbons",
            Perk::ChimneyMagnets => "Chimney Magnets",
            Perk::DecafReindeer => "Decaf Reindeer",
            Perk::ComboMittens => "Combo Mittens",
            Perk::HairpinHarness => "Hairpin Harness",
            Perk::BottomlessSack => "Bigger Sack",
            Perk::NightOwl => "Night Owl",
            Perk::GoldenWrapping => "Golden Wrapping",
            Perk::MilkAndCookies => "Milk & Cookies",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Perk::HeavyRibbons => "Wind pushes gifts less",
            Perk::ChimneyMagnets => "Chimneys pull gifts in",
            Perk::DecafReindeer => "Slower, steadier sleigh",
            Perk::ComboMittens => "A miss per street keeps the combo",
            Perk::HairpinHarness => "Snappy turns at street ends",
            Perk::BottomlessSack => "+4 gifts right now",
            Perk::NightOwl => "+20 seconds before dawn",
            Perk::GoldenWrapping => "Swishes score +100",
            Perk::MilkAndCookies => "+1000 points right now",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Perk::HeavyRibbons => "🎀",
            Perk::ChimneyMagnets => "🧲",
            Perk::DecafReindeer => "🦌",
            Perk::ComboMittens => "🧤",
            Perk::HairpinHarness => "↩️",
            Perk::BottomlessSack => "🎁",
            Perk::NightOwl => "🦉",
            Perk::GoldenWrapping => "✨",
            Perk::MilkAndCookies => "🍪",
        }
    }

    /// How many times the perk can be stacked; `None` means it never runs out.
    pub fn max_stacks(self) -> Option<u8> {
        match self {
            Perk::HeavyRibbons
            | Perk::ChimneyMagnets
            | Perk::DecafReindeer
            | Perk::ComboMittens
            | Perk::NightOwl => Some(2),
            Perk::HairpinHarness => Some(1),
            Perk::BottomlessSack | Perk::GoldenWrapping | Perk::MilkAndCookies => None,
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
            wind_scale: 0.62_f32.powi(self.count(Perk::HeavyRibbons) as i32),
            magnet: 14.0 * self.count(Perk::ChimneyMagnets) as f32,
            combo_guards: self.count(Perk::ComboMittens) as u32,
            swish_bonus: 100 * self.count(Perk::GoldenWrapping) as u32,
            quick_turn: self.count(Perk::HairpinHarness) > 0,
            // Unused gifts stay in the sack for the next street instead of cashing out.
            spare_bonus: 0,
        }
    }

    fn sleigh_scale(&self) -> f32 {
        0.88_f32.powi(self.count(Perk::DecafReindeer) as i32)
    }
}

/// SplitMix64 finaliser: decorrelates per-stop seeds drawn from one night seed.
fn mix(seed: u64, salt: u64) -> u64 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// How many laps of the four street archetypes lie behind `stop` (0-based), capped.
pub fn tier(stop: u32) -> u32 {
    (stop / 4).min(6)
}

/// Seconds a fully lit street at 0-based `stop` puts back on the clock. Each lap of the
/// archetypes buys a little less, so however sharp the timing, dawn always comes.
pub fn street_time_bonus(stop: u32, flawless: bool) -> f32 {
    let lap = (stop / 4) as f32;
    let base = (STREET_TIME_BONUS - 2.0 * lap).max(2.0);
    let extra = (FLAWLESS_TIME_BONUS - 1.5 * lap).max(0.0);
    if flawless { base + extra } else { base }
}

/// The street flown at 0-based `stop` of a night: the four archetypes in rotation, a little
/// longer each stop and a little meaner each lap.
pub fn street_spec(night_seed: u64, stop: u32, perks: &Perks) -> (CourseId, CourseSpec) {
    let id = CourseId::ALL[stop as usize % CourseId::ALL.len()];
    let lap = tier(stop) as f32;
    let mut spec = id.spec();
    spec.name = STREET_NAMES[stop as usize % STREET_NAMES.len()];
    spec.seed = mix(night_seed, stop as u64 + 1);
    spec.houses = (5 + (stop as usize + 1) / 2).min(9);
    spec.spare_gifts = STREET_SPARES;
    spec.sleigh_speed *= (1.0 + 0.08 * lap) * perks.sleigh_scale();
    spec.wind_base *= 1.0 + 0.15 * lap;
    spec.wind_gust += 0.5 * lap;
    spec.chimney_w = (spec.chimney_w - 0.05 * lap).max(1.8);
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
        seconds: f32,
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
    hold: f32,
    hold_elapsed: f32,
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
            offer: [Perk::BottomlessSack, Perk::GoldenWrapping, Perk::MilkAndCookies],
            serial: 0,
            sack: START_SPARES,
            streak: 0,
            banked: false,
            hold: 0.0,
            hold_elapsed: 0.0,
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

    /// The combo multiplier the night is carrying (depot drops don't touch it).
    pub fn multiplier(&self, sim: &DropSim) -> u32 {
        if self.stage == Stage::Depot {
            (self.streak + 1).min(crate::sim::MAX_MULTIPLIER)
        } else {
            sim.multiplier()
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
        if self.in_intermission() && self.hold_elapsed >= MIN_HOLD_BEFORE_SKIP {
            self.hold = f32::MIN_POSITIVE;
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
            self.clock = (self.clock - dt).max(0.0);
            while self.warned < DAWN_WARNINGS.len()
                && self.clock <= DAWN_WARNINGS[self.warned] as f32
            {
                self.events.push(NightEvent::DawnWarning {
                    seconds: DAWN_WARNINGS[self.warned],
                });
                self.warned += 1;
            }
            if self.clock <= 0.0 {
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
            let seconds = street_time_bonus(self.stop, flawless);
            let (gifts, points) = if flawless {
                (FLAWLESS_GIFT_BONUS, STREET_POINTS + FLAWLESS_POINTS)
            } else {
                (0, STREET_POINTS)
            };
            self.streets_lit += 1;
            self.add_time(seconds);
            self.sack = (self.sack + gifts).min(SACK_CAP);
            self.score += points;
            self.events.push(NightEvent::StreetLit {
                flawless,
                seconds,
                gifts,
                points,
            });
            self.next = Stage::Depot;
        } else {
            let dark = (sim.lit.len() - sim.lit_count()) as u32;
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
                    Perk::BottomlessSack => self.sack = (self.sack + 4).min(SACK_CAP),
                    Perk::NightOwl => self.add_time(NIGHT_OWL_SECONDS),
                    Perk::MilkAndCookies => self.score += COOKIE_POINTS,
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

    fn add_time(&mut self, seconds: f32) {
        self.clock = (self.clock + seconds).min(CLOCK_CAP);
        // Re-arm any warning the clock has climbed back above.
        while self.warned > 0 && self.clock > DAWN_WARNINGS[self.warned - 1] as f32 {
            self.warned -= 1;
        }
    }

    fn open_street(&mut self) -> DropSim {
        let (id, spec) = street_spec(self.seed, self.stop, &self.perks);
        let course = Course::from_spec(id, spec);
        self.sack = (self.sack + course.houses.len() as u32 + spec.spare_gifts).min(SACK_CAP);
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
        let mut pool: Vec<Perk> = Perk::ALL
            .into_iter()
            .filter(|p| !self.perks.is_maxed(*p))
            .collect();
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

    /// Lights every house on the active street with teleported, perfectly aimed drops.
    fn light_street(night: &mut Night, sim: &mut DropSim) -> Vec<NightEvent> {
        let serial = night.serial;
        let mut events = Vec::new();
        for house in 0..sim.course.houses.len() {
            assert!(aim_at(sim, house, 1.0), "house {house} unreachable");
            assert!(sim.drop_gift());
            events.extend(run(night, sim, 2.5));
            if night.serial != serial {
                return events;
            }
        }
        for _ in 0..(6.0 / DT) as usize {
            if night.serial != serial {
                break;
            }
            night.step(sim, DT);
            events.extend(night.drain_events());
        }
        events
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
        let mut maxed = Perks::default();
        for p in [Perk::DecafReindeer, Perk::DecafReindeer, Perk::ChimneyMagnets, Perk::ChimneyMagnets] {
            maxed.add(p);
        }
        for seed in 0..2u64 {
            for stop in [0u32, 2, 3, 7, 14, 27] {
                for perks in [Perks::default(), maxed] {
                    let (id, spec) = street_spec(seed * 7919 + 1, stop, &perks);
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
                        Loadout { gifts: 9, streak: 0, mods: perks.mods() },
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
                Loadout { gifts: 1, streak: 0, mods: Mods::default() },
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
        assert!(events.contains(&NightEvent::StreetLit {
            flawless: true,
            seconds: STREET_TIME_BONUS + FLAWLESS_TIME_BONUS,
            gifts: FLAWLESS_GIFT_BONUS,
            points: STREET_POINTS + FLAWLESS_POINTS,
        }));
        assert!(events.contains(&NightEvent::DepotOpen));
        assert_eq!(night.stage, Stage::Depot);
        assert!(sim.course.depot);
        assert_eq!(night.streets_lit, 1);
        assert_eq!(night.houses_lit, houses);
        assert_eq!(night.best_streak, houses);
        let score_before_depot = night.total_score(&sim);
        let clock = night.clock;
        assert!(clock > NIGHT_START - 20.0 && clock <= CLOCK_CAP);

        // The depot is off the clock and its gift is free.
        run(&mut night, &mut sim, 5.0);
        assert_eq!(night.clock, clock);
        assert_eq!(sim.gifts_left, 1);

        let want = night.offer[1];
        assert!(aim_at(&mut sim, 1, 1.0));
        assert!(sim.drop_gift());
        let events = run(&mut night, &mut sim, 6.0);
        assert!(events.contains(&NightEvent::PerkGained { perk: want, hut: 1 }));
        assert!(events.contains(&NightEvent::StreetStart { number: 2 }));
        assert_eq!(night.perks.count(want), 1);
        assert_eq!(night.stage, Stage::Street);
        assert_eq!(night.total_score(&sim), score_before_depot, "depot drops score nothing");

        // Sack and combo carry on to street two.
        let mut carried = START_SPARES + STREET_SPARES + FLAWLESS_GIFT_BONUS;
        if want == Perk::BottomlessSack {
            carried += 4;
        }
        assert_eq!(sim.gifts_left, carried + sim.course.houses.len() as u32 + STREET_SPARES);
        assert_eq!(sim.streak, houses);
        assert_eq!(sim.multiplier(), (houses + 1).min(crate::sim::MAX_MULTIPLIER));
    }

    #[test]
    fn missing_the_depot_chimneys_earns_nothing_and_the_night_goes_on() {
        let (mut night, mut sim) = Night::begin(42);
        light_street(&mut night, &mut sim);
        assert_eq!(night.stage, Stage::Depot);
        sim.sleigh_x = -14.0;
        sim.sleigh_vx = 0.0;
        assert!(sim.drop_gift());
        let events = run(&mut night, &mut sim, 8.0);
        assert!(events.contains(&NightEvent::PerkMissed));
        assert_eq!(night.perks.total(), 0);
        assert_eq!(night.stage, Stage::Street);
        assert_eq!(night.street_number(), 2);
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
    fn an_empty_sack_moves_on_without_a_depot_or_a_bonus() {
        let (mut night, mut sim) = Night::begin(99);
        let clock = night.clock;
        let mut events = Vec::new();
        // Dump the whole sack into the snow beside the street.
        while night.serial == 1 {
            sim.sleigh_x = -14.0;
            sim.sleigh_vx = 0.0;
            sim.drop_gift();
            events.extend(run(&mut night, &mut sim, 0.5));
        }
        let dark = Course::from_spec(
            street_spec(99, 0, &Perks::default()).0,
            street_spec(99, 0, &Perks::default()).1,
        )
        .houses
        .len() as u32;
        assert!(events.contains(&NightEvent::StreetLeftDark { dark }));
        assert!(!events.contains(&NightEvent::DepotOpen));
        assert_eq!(night.stage, Stage::Street);
        assert_eq!(night.street_number(), 2);
        assert_eq!(night.streets_lit, 0);
        assert!(night.clock < clock, "no time bonus for a dark street");
        assert_eq!(sim.gifts_left, sim.course.houses.len() as u32 + STREET_SPARES);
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
        assert!(night.clock >= STREET_TIME_BONUS);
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
        night.step(&mut sim, DT);
        assert_eq!(night.serial, serial + 1);
        assert_eq!(night.stage, Stage::Depot);
    }

    #[test]
    fn offers_are_distinct_and_skip_maxed_perks() {
        let (mut night, _sim) = Night::begin(11);
        night.perks.add(Perk::HairpinHarness);
        night.perks.add(Perk::HeavyRibbons);
        night.perks.add(Perk::HeavyRibbons);
        for _ in 0..200 {
            let offer = night.roll_offer();
            assert!(offer[0] != offer[1] && offer[1] != offer[2] && offer[0] != offer[2]);
            assert!(!offer.contains(&Perk::HairpinHarness));
            assert!(!offer.contains(&Perk::HeavyRibbons));
        }
    }

    /// Plays whole nights with a bot that taps when the bombsight shows an unlit chimney,
    /// up to `lag` seconds late (a different reaction time on every tap). Returns
    /// `(streets started, streets lit, flying seconds)`.
    fn bot_night(seed: u64, lag: f32) -> (u32, u32, f32) {
        let (mut night, mut sim) = Night::begin(seed);
        let mut nerves = Rng::new(seed ^ 0xB07);
        let mut pending: Option<f32> = None;
        let mut flown = 0.0;
        while night.stage != Stage::Over && flown < 1200.0 {
            if sim.phase == DropPhase::Flying && sim.can_drop() {
                let green = match sim.predict_drop().outcome {
                    PreviewOutcome::Chimney(i) => !sim.lit[i],
                    _ => false,
                };
                // Don't throw a second gift at a house one is already falling toward.
                if green && pending.is_none() && sim.live_gifts() == 0 {
                    pending = Some(lag * nerves.next_f32());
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
        (night.street_number(), night.streets_lit, flown)
    }

    #[test]
    fn every_night_reaches_dawn_and_sharper_timing_goes_further() {
        let mut sharp_total = 0;
        let mut sloppy_total = 0;
        for seed in [2u64, 3] {
            let (sharp_streets, sharp_lit, sharp_time) = bot_night(seed, 0.0);
            let (sloppy_streets, _, sloppy_time) = bot_night(seed, 0.2);
            assert!(sharp_time < 1200.0, "seed {seed}: even a frame-perfect bot must meet the dawn");
            assert!(sloppy_time < 1200.0);
            assert!(sharp_lit >= 4, "seed {seed}: a frame-perfect bot lit only {sharp_lit}");
            sharp_total += sharp_streets;
            sloppy_total += sloppy_streets;
        }
        assert!(
            sharp_total > sloppy_total,
            "timing should matter: sharp {sharp_total} vs sloppy {sloppy_total}"
        );
    }

    #[test]
    fn depot_deliveries_never_touch_the_night_combo() {
        let (mut night, mut sim) = Night::begin(21);
        light_street(&mut night, &mut sim);
        let streak = night.streak;
        assert!(streak > 0);
        sim.sleigh_x = -14.0;
        sim.sleigh_vx = 0.0;
        sim.drop_gift();
        let mut missed = false;
        for _ in 0..(8.0 / DT) as usize {
            night.step(&mut sim, DT);
            missed |= sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, DropEvent::Missed { .. }));
        }
        assert!(missed);
        assert_eq!(sim.streak, streak, "a fluffed depot drop must not cost the combo");
    }
}
