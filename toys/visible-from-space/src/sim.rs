//! Visible From Space: the whole idle economy, in pure Rust.
//!
//! Glow is the currency. Lights earn glow every second, and draw power. Draw more than the
//! supply gives and the whole display browns out, earning proportionally less. Outshine the
//! rival next door and you may throw the Big Switch: the street transformer blows, and you move
//! to a grander street with your reputation (a permanent bonus) and nothing else.

use std::sync::OnceLock;

use engine::sim::Rng;

pub const GEN_COUNT: usize = 10;
/// Each light costs this much more than the last of its kind.
pub const COST_GROWTH: f64 = 1.13;
/// Glow bonus per point of reputation.
pub const REP_BONUS: f64 = 0.25;
/// Glow multiplier of each fame upgrade.
pub const FAME_MULT: f64 = 1.5;
/// Glow multiplier while the display is on the evening news.
pub const BUFF_MULT: f64 = 3.0;
pub const BUFF_SECS: f64 = 30.0;
/// Glow keeps accruing for this long while the game is closed.
pub const OFFLINE_CAP_SECS: f64 = 8.0 * 3600.0;
/// What the player starts each street with: enough for one string of lights.
pub const START_GLOW: f64 = 15.0;

pub struct GenDef {
    pub name: &'static str,
    pub blurb: &'static str,
    pub base_cost: f64,
    /// Glow per second, and kilowatts drawn, of one unit before upgrades.
    pub base_rate: f64,
}

pub const GENS: [GenDef; GEN_COUNT] = [
    GenDef {
        name: "Fairy Lights",
        blurb: "A string of bulbs, stapled wherever there is still house showing.",
        base_cost: 15.0,
        base_rate: 0.2,
    },
    GenDef {
        name: "Light-Up Reindeer",
        blurb: "Wire-frame, slightly startled, grazing on the lawn.",
        base_cost: 110.0,
        base_rate: 1.0,
    },
    GenDef {
        name: "Inflatable Snowman",
        blurb: "Lit from within. Each one is bigger than the last.",
        base_cost: 1_100.0,
        base_rate: 8.0,
    },
    GenDef {
        name: "Rooftop Santa",
        blurb: "Sleigh, reindeer and a structural engineer's letter of concern.",
        base_cost: 12_000.0,
        base_rate: 47.0,
    },
    GenDef {
        name: "Music Sync Rig",
        blurb: "Every bulb pulses to the beat. The beat does not stop.",
        base_cost: 130_000.0,
        base_rate: 260.0,
    },
    GenDef {
        name: "Laser Projector",
        blurb: "Sweeps festive beams across the house, the clouds and Gary's bedroom.",
        base_cost: 1_400_000.0,
        base_rate: 1_400.0,
    },
    GenDef {
        name: "Mega Tree",
        blurb: "A spiral of light on a pole. It grows.",
        base_cost: 20_000_000.0,
        base_rate: 7_800.0,
    },
    GenDef {
        name: "Searchlight",
        blurb: "Ex-military. Tells the whole county where Christmas is.",
        base_cost: 330_000_000.0,
        base_rate: 44_000.0,
    },
    GenDef {
        name: "Drone Swarm",
        blurb: "Hundreds of drones holding a tree-shaped formation over the roof.",
        base_cost: 5_100_000_000.0,
        base_rate: 260_000.0,
    },
    GenDef {
        name: "Orbital Mirror",
        blurb: "Borrows sunlight from the other side of the planet.",
        base_cost: 75_000_000_000.0,
        base_rate: 1_600_000.0,
    },
];

/// Names of the three doubling upgrades for each kind of light (at 10, 25 and 50 owned).
const GEN_UPGRADES: [[(&str, &str); 3]; GEN_COUNT] = [
    [
        ("LED Retrofit", "Twice the glow for the same watts."),
        ("Chasing Controller", "They chase. Nobody knows what."),
        ("Warm-White Snobbery", "A better class of bulb."),
    ],
    [
        ("Nodding Heads", "Motorised. Hypnotic."),
        ("Red Nose Kit", "One per reindeer. No favourites."),
        (
            "Full Herd Licence",
            "The council says nine is the limit. The council is asleep.",
        ),
    ],
    [
        ("Industrial Blower", "Stands up straight in any weather."),
        ("Internal Floodlight", "Glows like a small, cheerful sun."),
        ("Reinforced Guy Ropes", "After the incident."),
    ],
    [
        ("Waving Arm", "Left, right, left, right, forever."),
        ("Ho-Ho-Horn", "Audible from the bypass."),
        ("Roof Reinforcement", "Steel beams, lovingly hidden under more lights."),
    ],
    [
        ("Subwoofer", "The snow on the lawn now moves on its own."),
        ("Second Playlist", "There are now two songs."),
        ("Stadium Line Array", "Borrowed from a festival. Not returned."),
    ],
    [
        ("Fog Machine", "So you can see the beams properly."),
        ("Cloud Projection", "The weather now says SEASON'S GREETINGS."),
        ("Aviation Waiver", "Signed by someone, probably."),
    ],
    [
        ("Taller Pole", "And a taller ladder."),
        ("Pixel Mapping", "The tree can now display the news."),
        ("Aircraft Warning Beacon", "Legally required at this height."),
    ],
    [
        ("Xenon Lamps", "Do not look at them. Do not look near them."),
        ("Motorised Yokes", "They wave at aeroplanes."),
        ("Cooling Towers", "For the lamps. Lit up, obviously."),
    ],
    [
        ("Bigger Batteries", "They never have to land."),
        ("Formation Software", "Now does a reindeer. Roughly."),
        ("Second Swarm", "To light the first swarm."),
    ],
    [
        ("Polished Mirror", "A man with a very long cloth."),
        ("Tracking Motors", "Follows the house, wherever it is."),
        ("Mirror Constellation", "It is never night at your address again."),
    ],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UpgradeKind {
    /// Doubles one kind of light; needs this many of it.
    Gen { index: usize, need: u32 },
    /// Makes each flick of the switch worth more.
    Click,
    /// Multiplies all glow; unlocked by being visible from far enough away.
    Fame { tier: usize },
}

#[derive(Clone, Debug)]
pub struct UpgradeDef {
    pub name: &'static str,
    pub blurb: &'static str,
    pub kind: UpgradeKind,
    pub cost: f64,
}

/// Every upgrade in the game, in a stable order (save files index into it).
pub fn upgrades() -> &'static [UpgradeDef] {
    static DEFS: OnceLock<Vec<UpgradeDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let mut defs = Vec::new();
        for (index, names) in GEN_UPGRADES.iter().enumerate() {
            for (step, (name, blurb)) in names.iter().enumerate() {
                let (need, cost_mult) = [(10, 15.0), (25, 120.0), (50, 3_000.0)][step];
                defs.push(UpgradeDef {
                    name,
                    blurb,
                    kind: UpgradeKind::Gen { index, need },
                    cost: GENS[index].base_cost * cost_mult,
                });
            }
        }
        for (name, blurb, cost) in [
            (
                "Chunky Master Switch",
                "A satisfying clunk. Flicks are worth more.",
                400.0,
            ),
            ("Clap-On Module", "Clap on. Flicks are worth more still.", 60_000.0),
            ("Foot Pedal", "Frees both hands for more lights.", 9_000_000.0),
        ] {
            defs.push(UpgradeDef {
                name,
                blurb,
                kind: UpgradeKind::Click,
                cost,
            });
        }
        for (tier, name, blurb) in [
            (2, "Parish Newsletter Feature", "Page 4, next to the bin schedule."),
            (3, "Framed Council Complaint", "Hung in the hall, lit from three sides."),
            (4, "Traffic Report Mention", "\"Delays near the bright house.\""),
            (5, "Air Traffic Advisory", "You are now on the charts."),
            (
                6,
                "Wave From the Space Station",
                "They waved. You think. It was far away.",
            ),
            (7, "Lunar Postcard", "Wish you were here. We can see you from here."),
        ] {
            defs.push(UpgradeDef {
                name,
                blurb,
                kind: UpgradeKind::Fame { tier },
                cost: TIER_GPS[tier] * 600.0,
            });
        }
        defs
    })
}

/// Glow per second needed to be visible from each distance (see `flavour::VISIBLE_FROM`).
pub const TIER_GPS: [f64; 10] = [0.0, 1.0, 50.0, 2.5e3, 1.0e5, 5.0e6, 2.5e8, 2.0e10, 2.0e12, 1.0e15];
/// The tier at which the game earns its title.
pub const SPACE_TIER: usize = 6;

const GRID_NAMES: [&str; 11] = [
    "One Wall Socket",
    "Daisy-Chained Power Boards",
    "Upgraded Fuse Box",
    "Three-Phase Supply",
    "\"Borrowed\" Street Light Feed",
    "Backyard Diesel Generators",
    "Private Substation",
    "Decommissioned Power Station",
    "Small Modular Reactor",
    "Fusion Tokamak in the Shed",
    "Dyson Extension Lead",
];
const GRID_KW: [f64; 11] = [3.0, 15.0, 80.0, 500.0, 3.0e3, 2.0e4, 1.5e5, 1.2e6, 1.0e7, 1.0e8, 1.0e10];

pub fn grid_name(tier: u32) -> String {
    let i = tier as usize;
    if i < GRID_NAMES.len() {
        GRID_NAMES[i].to_string()
    } else {
        format!("Dyson Extension Lead Mk {}", i - GRID_NAMES.len() + 2)
    }
}

pub fn grid_capacity(tier: u32) -> f64 {
    let i = tier as usize;
    if i < GRID_KW.len() {
        GRID_KW[i]
    } else {
        GRID_KW[GRID_KW.len() - 1] * 10f64.powi((i - GRID_KW.len() + 1) as i32)
    }
}

/// Price of the supply upgrade that takes you *to* `tier`.
pub fn grid_cost(tier: u32) -> f64 {
    10.0 * grid_capacity(tier).powf(1.15)
}

/// Glow per second of the rival's display on a given street.
pub fn rival_gps(street: u32) -> f64 {
    250.0 * 40f64.powi(street as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyAmount {
    One,
    Ten,
    Max,
}

impl BuyAmount {
    pub fn next(self) -> Self {
        match self {
            Self::One => Self::Ten,
            Self::Ten => Self::Max,
            Self::Max => Self::One,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::One => "×1",
            Self::Ten => "×10",
            Self::Max => "Max",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitorKind {
    /// A carload of gawkers: tap for a lump of glow.
    Car,
    /// The evening news: tap for a spell of tripled glow.
    NewsVan,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visitor {
    pub kind: VisitorKind,
    pub age: f64,
    pub life: f64,
}

impl Visitor {
    /// 0 as it turns into the street, 1 as it leaves.
    pub fn progress(&self) -> f64 {
        (self.age / self.life).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reward {
    Glow(f64),
    Buff,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Bought { index: usize, count: u32 },
    Upgraded(usize),
    GridUpgraded(u32),
    TierUp(usize),
    RivalBeaten,
    BrownoutStart,
    BrownoutEnd,
    VisitorArrived(VisitorKind),
    BuffEnded,
    Moved { rep_gain: u32 },
}

#[derive(Clone, Debug)]
pub struct Sim {
    pub glow: f64,
    /// Glow earned on this street, and ever.
    pub run_glow: f64,
    pub lifetime_glow: f64,
    pub owned: [u32; GEN_COUNT],
    /// Bit `i` set: upgrade `i` of `upgrades()` is bought.
    pub upgrade_bits: u64,
    pub grid_tier: u32,
    pub street: u32,
    pub rep: u32,
    /// Best steady glow per second reached on this street.
    pub peak_gps: f64,
    pub rival_beaten: bool,
    pub visitor: Option<Visitor>,
    pub buff_left: f64,
    pub flicks: u64,
    pub visitors_caught: u32,
    /// Seconds played (not counting time away).
    pub played: f64,
    visitor_timer: f64,
    brownout: bool,
    rng: Rng,
    events: Vec<Event>,
}

impl Default for Sim {
    fn default() -> Self {
        Self::new(2026_1227)
    }
}

impl Sim {
    pub fn new(seed: u64) -> Self {
        Self {
            glow: START_GLOW,
            run_glow: 0.0,
            lifetime_glow: 0.0,
            owned: [0; GEN_COUNT],
            upgrade_bits: 0,
            grid_tier: 0,
            street: 0,
            rep: 0,
            peak_gps: 0.0,
            rival_beaten: false,
            visitor: None,
            buff_left: 0.0,
            flicks: 0,
            visitors_caught: 0,
            played: 0.0,
            visitor_timer: 50.0,
            brownout: false,
            rng: Rng::new(seed),
            events: Vec::new(),
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // ---- Income ----------------------------------------------------------------------------

    pub fn has_upgrade(&self, index: usize) -> bool {
        index < 64 && self.upgrade_bits & (1 << index) != 0
    }

    fn count_upgrades(&self, pred: impl Fn(&UpgradeKind) -> bool) -> u32 {
        upgrades()
            .iter()
            .enumerate()
            .filter(|(i, def)| self.has_upgrade(*i) && pred(&def.kind))
            .count() as u32
    }

    /// Glow per second of one unit of a light, with its upgrades but no global bonuses.
    pub fn unit_rate(&self, index: usize) -> f64 {
        let doubles = self.count_upgrades(|k| matches!(k, UpgradeKind::Gen { index: i, .. } if *i == index));
        GENS[index].base_rate * 2f64.powi(doubles as i32)
    }

    /// Reputation and fame bonuses: everything that multiplies all glow, bar the news buff.
    pub fn global_mult(&self) -> f64 {
        let fame = self.count_upgrades(|k| matches!(k, UpgradeKind::Fame { .. }));
        (1.0 + REP_BONUS * self.rep as f64) * FAME_MULT.powi(fame as i32)
    }

    /// Kilowatts the display is trying to draw.
    pub fn load_kw(&self) -> f64 {
        (0..GEN_COUNT).map(|i| self.owned[i] as f64 * GENS[i].base_rate).sum()
    }

    pub fn capacity_kw(&self) -> f64 {
        grid_capacity(self.grid_tier)
    }

    /// Fraction of full brightness the supply can sustain (1 when it copes).
    pub fn throttle(&self) -> f64 {
        let load = self.load_kw();
        let cap = self.capacity_kw();
        if load > cap { cap / load } else { 1.0 }
    }

    /// Steady glow per second (no news buff).
    pub fn base_gps(&self) -> f64 {
        let raw: f64 = (0..GEN_COUNT).map(|i| self.owned[i] as f64 * self.unit_rate(i)).sum();
        raw * self.throttle() * self.global_mult()
    }

    pub fn buff_mult(&self) -> f64 {
        if self.buff_left > 0.0 { BUFF_MULT } else { 1.0 }
    }

    /// Glow per second right now.
    pub fn gps(&self) -> f64 {
        self.base_gps() * self.buff_mult()
    }

    /// What one of this light adds to the steady glow per second, as things stand.
    pub fn unit_gps(&self, index: usize) -> f64 {
        self.unit_rate(index) * self.throttle() * self.global_mult()
    }

    /// Glow from one flick of the switch.
    pub fn flick_value(&self) -> f64 {
        let clicks = self.count_upgrades(|k| matches!(k, UpgradeKind::Click));
        (self.global_mult() + 0.02 * (1 + clicks) as f64 * self.base_gps()) * self.buff_mult()
    }

    fn earn(&mut self, amount: f64) {
        self.glow += amount;
        self.run_glow += amount;
        self.lifetime_glow += amount;
    }

    pub fn flick(&mut self) -> f64 {
        let v = self.flick_value();
        self.earn(v);
        self.flicks += 1;
        v
    }

    /// Visibility tier of the display on this street.
    pub fn tier(&self) -> usize {
        TIER_GPS.iter().rposition(|&need| self.peak_gps >= need).unwrap_or(0)
    }

    // ---- Lights ----------------------------------------------------------------------------

    /// A light is offered once the one before it is owned, or you could nearly afford it.
    pub fn gen_unlocked(&self, index: usize) -> bool {
        index == 0 || self.owned[index] > 0 || self.owned[index - 1] > 0 || self.run_glow >= GENS[index].base_cost * 0.5
    }

    /// Price of the next `count` units.
    pub fn gen_cost(&self, index: usize, count: u32) -> f64 {
        let first = GENS[index].base_cost * COST_GROWTH.powi(self.owned[index] as i32);
        first * (COST_GROWTH.powi(count as i32) - 1.0) / (COST_GROWTH - 1.0)
    }

    pub fn max_affordable(&self, index: usize) -> u32 {
        let first = GENS[index].base_cost * COST_GROWTH.powi(self.owned[index] as i32);
        let n = (1.0 + self.glow * (COST_GROWTH - 1.0) / first).ln() / COST_GROWTH.ln();
        let mut n = n.floor().clamp(0.0, 10_000.0) as u32;
        // Guard the floating-point edge so the result is always genuinely affordable.
        while n > 0 && self.gen_cost(index, n) > self.glow {
            n -= 1;
        }
        n
    }

    /// How many units a press of the buy button would buy (at least 1, to price the button).
    pub fn buy_count(&self, index: usize, amount: BuyAmount) -> u32 {
        match amount {
            BuyAmount::One => 1,
            BuyAmount::Ten => 10,
            BuyAmount::Max => self.max_affordable(index).max(1),
        }
    }

    pub fn buy_gen(&mut self, index: usize, amount: BuyAmount) -> u32 {
        if !self.gen_unlocked(index) {
            return 0;
        }
        let count = self.buy_count(index, amount);
        let cost = self.gen_cost(index, count);
        if cost > self.glow {
            return 0;
        }
        self.glow -= cost;
        self.owned[index] += count;
        self.events.push(Event::Bought { index, count });
        self.after_change();
        count
    }

    // ---- Power -----------------------------------------------------------------------------

    pub fn next_grid_cost(&self) -> f64 {
        grid_cost(self.grid_tier + 1)
    }

    pub fn buy_grid(&mut self) -> bool {
        let cost = self.next_grid_cost();
        if cost > self.glow {
            return false;
        }
        self.glow -= cost;
        self.grid_tier += 1;
        self.events.push(Event::GridUpgraded(self.grid_tier));
        self.after_change();
        true
    }

    // ---- Upgrades --------------------------------------------------------------------------

    /// Unlocked and not yet bought.
    pub fn upgrade_available(&self, index: usize) -> bool {
        let Some(def) = upgrades().get(index) else {
            return false;
        };
        if self.has_upgrade(index) {
            return false;
        }
        match def.kind {
            UpgradeKind::Gen { index: g, need } => self.owned[g] >= need,
            UpgradeKind::Click => self.run_glow >= def.cost * 0.25,
            UpgradeKind::Fame { tier } => self.tier() >= tier,
        }
    }

    pub fn buy_upgrade(&mut self, index: usize) -> bool {
        if !self.upgrade_available(index) || upgrades()[index].cost > self.glow {
            return false;
        }
        self.glow -= upgrades()[index].cost;
        self.upgrade_bits |= 1 << index;
        self.events.push(Event::Upgraded(index));
        self.after_change();
        true
    }

    /// The cheapest upgrade on offer, if any.
    pub fn cheapest_upgrade(&self) -> Option<usize> {
        (0..upgrades().len())
            .filter(|&i| self.upgrade_available(i))
            .min_by(|&a, &b| upgrades()[a].cost.total_cmp(&upgrades()[b].cost))
    }

    // ---- The rival and moving street -----------------------------------------------------------

    pub fn rival_gps(&self) -> f64 {
        rival_gps(self.street)
    }

    pub fn can_move(&self) -> bool {
        self.rival_beaten
    }

    /// Reputation earned by moving now: a base for the street, plus more for every factor of
    /// ten by which the rival was outshone.
    pub fn rep_on_move(&self) -> u32 {
        if !self.can_move() {
            return 0;
        }
        let base = 4.0 + 2.0 * self.street as f64;
        let overshoot = (self.peak_gps / self.rival_gps()).max(1.0).log10();
        (base * (1.0 + overshoot)).floor() as u32
    }

    /// Throw the Big Switch: keep reputation, lose everything else, start on the next street.
    pub fn move_street(&mut self) -> u32 {
        let rep_gain = self.rep_on_move();
        if rep_gain == 0 {
            return 0;
        }
        self.rep += rep_gain;
        self.street += 1;
        self.glow = START_GLOW;
        self.run_glow = 0.0;
        self.owned = [0; GEN_COUNT];
        self.upgrade_bits = 0;
        self.grid_tier = 0;
        self.peak_gps = 0.0;
        self.rival_beaten = false;
        self.visitor = None;
        self.buff_left = 0.0;
        self.visitor_timer = 50.0;
        self.brownout = false;
        self.events.push(Event::Moved { rep_gain });
        rep_gain
    }

    // ---- Time ------------------------------------------------------------------------------

    /// Bookkeeping after anything that changes income or load.
    fn after_change(&mut self) {
        let brownout = self.throttle() < 1.0;
        if brownout != self.brownout {
            self.brownout = brownout;
            self.events.push(if brownout {
                Event::BrownoutStart
            } else {
                Event::BrownoutEnd
            });
        }
        let before = self.tier();
        let gps = self.base_gps();
        if gps > self.peak_gps {
            self.peak_gps = gps;
        }
        let after = self.tier();
        if after > before {
            self.events.push(Event::TierUp(after));
        }
        if !self.rival_beaten && gps >= self.rival_gps() {
            self.rival_beaten = true;
            self.events.push(Event::RivalBeaten);
        }
    }

    pub fn in_brownout(&self) -> bool {
        self.brownout
    }

    /// Advance by `dt` seconds of play. Exact for any `dt`, so a throttled background tab
    /// earns the same as a foreground one.
    pub fn advance(&mut self, dt: f64) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        self.played += dt;
        let base = self.base_gps();
        let buffed = dt.min(self.buff_left.max(0.0));
        self.earn(base * (dt + buffed * (BUFF_MULT - 1.0)));
        if self.buff_left > 0.0 {
            self.buff_left -= dt;
            if self.buff_left <= 0.0 {
                self.buff_left = 0.0;
                self.events.push(Event::BuffEnded);
            }
        }

        if let Some(v) = &mut self.visitor {
            v.age += dt;
            if v.age >= v.life {
                self.visitor = None;
            }
        } else {
            self.visitor_timer -= dt;
            if self.visitor_timer <= 0.0 {
                self.visitor_timer = self.rng.range_f32(40.0, 80.0) as f64;
                // Nobody drives past a dark house.
                if base >= 0.5 {
                    let news = self.tier() >= 3 && self.rng.next_f32() < 0.3;
                    let kind = if news { VisitorKind::NewsVan } else { VisitorKind::Car };
                    self.visitor = Some(Visitor {
                        kind,
                        age: 0.0,
                        life: 13.0,
                    });
                    self.events.push(Event::VisitorArrived(kind));
                }
            }
        }
    }

    /// Tap the passing visitor.
    pub fn collect_visitor(&mut self) -> Option<Reward> {
        let visitor = self.visitor.take()?;
        self.visitors_caught += 1;
        Some(match visitor.kind {
            VisitorKind::Car => {
                let lump = (self.base_gps() * 60.0).max(self.flick_value() * 20.0);
                self.earn(lump);
                Reward::Glow(lump)
            }
            VisitorKind::NewsVan => {
                self.buff_left = BUFF_SECS;
                Reward::Buff
            }
        })
    }

    /// Credit time spent away (the meter kept spinning). Returns the glow earned.
    pub fn credit_offline(&mut self, secs: f64) -> f64 {
        if secs.is_nan() || secs <= 0.0 {
            return 0.0;
        }
        let gain = self.base_gps() * secs.min(OFFLINE_CAP_SECS);
        self.earn(gain);
        gain
    }

    // ---- Saving ----------------------------------------------------------------------------

    pub fn save(&self) -> String {
        let owned: Vec<String> = self.owned.iter().map(u32::to_string).collect();
        format!(
            "VFS1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:x}|{}|{}|{}|{}",
            self.glow,
            self.run_glow,
            self.lifetime_glow,
            self.street,
            self.rep,
            self.grid_tier,
            self.peak_gps,
            u8::from(self.rival_beaten),
            owned.join(","),
            self.upgrade_bits,
            self.flicks,
            self.visitors_caught,
            self.played,
            self.buff_left,
        )
    }

    /// Rebuild a game from `save()` output. Anything malformed is refused rather than guessed.
    pub fn load(text: &str, seed: u64) -> Option<Self> {
        let parts: Vec<&str> = text.trim().split('|').collect();
        if parts.len() != 15 || parts[0] != "VFS1" {
            return None;
        }
        let num = |i: usize| -> Option<f64> {
            let v: f64 = parts[i].parse().ok()?;
            (v.is_finite() && v >= 0.0).then_some(v)
        };
        let mut sim = Self::new(seed);
        sim.glow = num(1)?;
        sim.run_glow = num(2)?;
        sim.lifetime_glow = num(3)?;
        sim.street = parts[4].parse().ok()?;
        sim.rep = parts[5].parse().ok()?;
        sim.grid_tier = parts[6].parse().ok()?;
        sim.peak_gps = num(7)?;
        sim.rival_beaten = parts[8] == "1";
        let owned: Vec<u32> = parts[9].split(',').map(|s| s.parse().ok()).collect::<Option<_>>()?;
        sim.owned = owned.try_into().ok()?;
        sim.upgrade_bits = u64::from_str_radix(parts[10], 16).ok()?;
        sim.flicks = parts[11].parse().ok()?;
        sim.visitors_caught = parts[12].parse().ok()?;
        sim.played = num(13)?;
        sim.buff_left = num(14)?.min(BUFF_SECS);
        // Out-of-range values would overflow the price curves.
        if sim.street > 10_000 || sim.grid_tier > 250 || sim.owned.iter().any(|&n| n > 100_000) {
            return None;
        }
        sim.upgrade_bits &= (1u64 << upgrades().len()) - 1;
        sim.brownout = sim.throttle() < 1.0;
        Some(sim)
    }
}

// ---- Number formatting ---------------------------------------------------------------------

const SUFFIXES: [&str; 12] = ["", "K", "M", "B", "T", "Qa", "Qi", "Sx", "Sp", "Oc", "No", "Dc"];

/// A count for the HUD: `7`, `0.4`, `12.5K`, `3.08M`, and so on up.
pub fn fmt_num(x: f64) -> String {
    if !x.is_finite() {
        return "∞".to_string();
    }
    let x = x.max(0.0);
    if x < 1000.0 {
        return if x < 100.0 && (x - x.round()).abs() > 0.049 {
            format!("{x:.1}")
        } else {
            format!("{x:.0}")
        };
    }
    let mut group = (x.log10() / 3.0).floor() as usize;
    let mut scaled = x / 1000f64.powi(group as i32);
    // 999.96K would otherwise print as "1000K".
    if scaled >= 999.5 {
        group += 1;
        scaled /= 1000.0;
    }
    if group >= SUFFIXES.len() {
        return format!("{x:.2e}");
    }
    let digits = if scaled < 9.995 {
        2
    } else if scaled < 99.95 {
        1
    } else {
        0
    };
    format!("{scaled:.digits$}{}", SUFFIXES[group])
}

/// Kilowatts as a power reading: `300 W`, `4.5 kW`, `12 MW`, ...
pub fn fmt_power(kw: f64) -> String {
    const UNITS: [&str; 8] = ["W", "kW", "MW", "GW", "TW", "PW", "EW", "ZW"];
    let mut value = kw.max(0.0) * 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let text = if value < 9.95 && (value - value.round()).abs() > 0.049 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    format!("{text} {}", UNITS[unit])
}

pub fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich() -> Sim {
        let mut sim = Sim::new(7);
        sim.glow = 1e30;
        sim
    }

    #[test]
    fn bulk_price_is_the_sum_of_single_prices() {
        let mut sim = rich();
        let bulk = sim.gen_cost(2, 10);
        let mut total = 0.0;
        for _ in 0..10 {
            total += sim.gen_cost(2, 1);
            sim.owned[2] += 1;
        }
        assert!((bulk - total).abs() / total < 1e-9, "{bulk} vs {total}");
    }

    #[test]
    fn max_buys_exactly_what_the_glow_covers() {
        for glow in [0.0, 14.9, 15.0, 100.0, 12_345.6, 9.9e9] {
            let mut sim = Sim::new(7);
            sim.glow = glow;
            let n = sim.max_affordable(0);
            if n > 0 {
                assert!(sim.gen_cost(0, n) <= glow);
            }
            assert!(sim.gen_cost(0, n + 1) > glow, "could afford more than {n} with {glow}");
            let bought = sim.buy_gen(0, BuyAmount::Max);
            assert_eq!(bought, n);
            assert!(sim.glow >= 0.0);
        }
    }

    #[test]
    fn cannot_buy_what_you_cannot_afford_or_have_not_unlocked() {
        let mut sim = Sim::new(7);
        assert_eq!(sim.buy_gen(0, BuyAmount::Ten), 0);
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 1);
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 0);
        sim.glow = 1e30;
        assert!(!sim.gen_unlocked(5));
        assert_eq!(sim.buy_gen(5, BuyAmount::One), 0);
        assert!(!sim.buy_upgrade(0), "needs ten strings first");
    }

    #[test]
    fn overloading_the_supply_throttles_income_until_the_grid_is_upgraded() {
        let mut sim = rich();
        sim.buy_gen(0, BuyAmount::Ten);
        assert_eq!(sim.throttle(), 1.0);
        let unthrottled = sim.base_gps();
        sim.buy_gen(0, BuyAmount::Ten);
        sim.buy_gen(0, BuyAmount::Ten);
        assert!(sim.in_brownout());
        assert!(sim.take_events().contains(&Event::BrownoutStart));
        // 30 strings want 6 kW from a 3 kW socket: half brightness.
        assert!((sim.throttle() - 0.5).abs() < 1e-9);
        assert!((sim.base_gps() - unthrottled * 1.5).abs() < 1e-9);
        assert!(sim.buy_grid());
        assert!(!sim.in_brownout());
        assert!((sim.base_gps() - unthrottled * 3.0).abs() < 1e-9);
        assert!(sim.take_events().contains(&Event::BrownoutEnd));
    }

    #[test]
    fn upgrades_double_their_light_and_cannot_be_bought_twice() {
        let mut sim = rich();
        sim.grid_tier = 5;
        sim.buy_gen(0, BuyAmount::Ten);
        let before = sim.base_gps();
        assert!(sim.upgrade_available(0));
        assert!(sim.buy_upgrade(0));
        assert!((sim.base_gps() - before * 2.0).abs() < 1e-9);
        assert!(!sim.buy_upgrade(0));
        assert!(!sim.upgrade_available(0));
    }

    #[test]
    fn upgrade_table_fits_the_save_format_and_has_unique_names() {
        let defs = upgrades();
        assert!(defs.len() < 64);
        for (i, a) in defs.iter().enumerate() {
            assert!(a.cost > 0.0);
            assert!(defs[i + 1..].iter().all(|b| b.name != a.name), "duplicate {}", a.name);
        }
    }

    #[test]
    fn advancing_in_one_leap_matches_many_small_steps() {
        let mut a = rich();
        a.buy_gen(0, BuyAmount::Ten);
        a.buff_left = 12.0;
        a.visitor_timer = 1e9;
        let mut b = a.clone();
        a.advance(100.0);
        for _ in 0..1000 {
            b.advance(0.1);
        }
        assert!((a.run_glow - b.run_glow).abs() / a.run_glow < 1e-6);
        assert_eq!(a.buff_left, 0.0);
        // 10 strings × 0.2 for 100 s, with 12 of those seconds tripled.
        assert!((a.run_glow - 2.0 * (100.0 + 12.0 * 2.0)).abs() < 1e-6);
    }

    #[test]
    fn visitors_arrive_and_pay_out() {
        let mut sim = rich();
        sim.grid_tier = 5;
        sim.buy_gen(0, BuyAmount::One);
        sim.buy_gen(1, BuyAmount::Ten);
        let mut caught = 0;
        for _ in 0..2000 {
            sim.advance(0.5);
            if sim.visitor.is_some() {
                let before = sim.run_glow;
                match sim.collect_visitor().unwrap() {
                    Reward::Glow(g) => {
                        assert!(g > 0.0);
                        assert!((sim.run_glow - before - g).abs() < 1e-6);
                    }
                    Reward::Buff => assert_eq!(sim.buff_mult(), BUFF_MULT),
                }
                caught += 1;
            }
        }
        assert!((8..=30).contains(&caught), "caught {caught} in 1000 s");
        assert!(sim.collect_visitor().is_none() || sim.visitor.is_none());
    }

    #[test]
    fn moving_street_keeps_reputation_and_nothing_else() {
        let mut sim = rich();
        sim.grid_tier = 6;
        sim.buy_gen(0, BuyAmount::Ten);
        sim.owned[3] = 20;
        assert_eq!(sim.rep_on_move(), 0);
        sim.buy_gen(3, BuyAmount::One);
        assert!(sim.rival_beaten, "21 rooftop Santas should outshine Gary");
        let gain = sim.rep_on_move();
        assert!(gain >= 4);
        assert_eq!(sim.move_street(), gain);
        assert_eq!((sim.street, sim.rep), (1, gain));
        assert_eq!(sim.owned, [0; GEN_COUNT]);
        assert_eq!((sim.glow, sim.grid_tier, sim.upgrade_bits), (START_GLOW, 0, 0));
        assert!(!sim.rival_beaten);
        assert!(sim.lifetime_glow >= 0.0);
        // Reputation pays on the next street.
        sim.buy_gen(0, BuyAmount::One);
        assert!((sim.base_gps() - 0.2 * (1.0 + REP_BONUS * gain as f64)).abs() < 1e-9);
    }

    #[test]
    fn time_away_is_credited_up_to_the_cap() {
        let mut sim = rich();
        sim.buy_gen(0, BuyAmount::Ten);
        let gps = sim.base_gps();
        assert_eq!(sim.credit_offline(-5.0), 0.0);
        assert!((sim.credit_offline(600.0) - gps * 600.0).abs() < 1e-9);
        assert!((sim.credit_offline(1e9) - gps * OFFLINE_CAP_SECS).abs() < 1e-6);
    }

    #[test]
    fn saves_round_trip() {
        let mut sim = rich();
        sim.grid_tier = 4;
        sim.buy_gen(0, BuyAmount::Ten);
        sim.buy_gen(1, BuyAmount::Ten);
        sim.buy_upgrade(0);
        sim.advance(33.3);
        sim.flick();
        sim.rep = 9;
        sim.street = 2;
        let loaded = Sim::load(&sim.save(), 1).expect("own save loads");
        assert_eq!(loaded.save(), sim.save());
        assert_eq!(loaded.base_gps(), sim.base_gps());
    }

    #[test]
    fn broken_saves_are_refused() {
        let good = Sim::new(1).save();
        assert!(Sim::load(&good, 1).is_some());
        for bad in [
            "",
            "VFS0|1|2",
            &good.replace("VFS1", "VFS9"),
            &good.replacen("15", "NaN", 1),
            &good.replacen("15", "-3", 1),
            &good.replacen("15", "inf", 1),
            &good.replace("0,0,0", "0,0"),
            &good.replace("0,0,0,0", "0,0,4000000000,0"),
            &format!("{good}|extra"),
        ] {
            assert!(Sim::load(bad, 1).is_none(), "accepted {bad:?}");
        }
    }

    #[test]
    fn numbers_read_well() {
        for (x, want) in [
            (0.0, "0"),
            (0.2, "0.2"),
            (7.0, "7"),
            (15.04, "15"),
            (99.5, "99.5"),
            (999.0, "999"),
            (1000.0, "1.00K"),
            (12_345.0, "12.3K"),
            (999_960.0, "1.00M"),
            (3.08e6, "3.08M"),
            (4.5e14, "450T"),
            (2.0e33, "2.00Dc"),
            (1.0e40, "1.00e40"),
        ] {
            assert_eq!(fmt_num(x), want, "{x}");
        }
        for (kw, want) in [
            (0.2, "200 W"),
            (3.0, "3 kW"),
            (4.5, "4.5 kW"),
            (80.0, "80 kW"),
            (1.2e6, "1.2 GW"),
        ] {
            assert_eq!(fmt_power(kw), want, "{kw}");
        }
        assert_eq!(fmt_duration(59.0), "59s");
        assert_eq!(fmt_duration(125.0), "2m 05s");
        assert_eq!(fmt_duration(3.0 * 3600.0 + 7.0 * 60.0), "3h 07m");
    }

    #[test]
    fn grid_prices_and_capacities_keep_climbing_past_the_named_tiers() {
        for tier in 0..40 {
            assert!(grid_capacity(tier + 1) > grid_capacity(tier) * 4.0);
            assert!(grid_cost(tier + 1) > grid_cost(tier));
            assert!(!grid_name(tier).is_empty());
        }
    }
}
