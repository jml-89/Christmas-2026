//! Visible From Space: the whole idle economy, in pure Rust.
//!
//! Glow is not a currency: it is how bright the display is, and the only way to get more of it
//! is to put up more lights. Crews do that, steadily, for ever. The glow draws a crowd, the
//! crowd fills the tin by the gate, and the tin pays for more crew. Every light draws power;
//! ask the supply for more than it has and every bulb dims. There is no reset: the rivals are
//! one endless ladder, and each one outshone stays outshone.
//!
//! The game is played in stages, each seen from further away: the street, the suburb, the
//! skyline, orbit, the solar system, the galaxy. Each has a few crews of its own. Leaving a
//! stage folds everything built in it into one line that keeps hanging by itself.
//!
//! Nothing here has to be done by hand for long. You hang a bulb; then you hire a nephew to hang
//! them; then you hire an auntie to hire the nephews; then Nan rings the aunties. The same goes
//! for the coaches in the street: flag them down yourself, or hire a niece to, or hire someone
//! to send her more coaches.

use std::sync::OnceLock;

use engine::sim::Rng;

pub const GEN_COUNT: usize = 16;
/// Each hire costs this much more than the last of its kind.
pub const COST_GROWTH: f64 = 1.13;
/// Crowd multiplier of each fame upgrade.
pub const FAME_MULT: f64 = 1.5;
/// Crowd multiplier while the display is on the evening news.
pub const BUFF_MULT: f64 = 3.0;
pub const BUFF_SECS: f64 = 30.0;
/// Kilowatts drawn per unit of glow.
pub const KW_PER_GLOW: f64 = 0.05;
/// A bare-handed tap hangs one bulb: a fifth of a string of fairy lights.
pub const TAP_STRINGS: f64 = 0.2;
/// The crews keep working, and the tin keeps filling, for this long while the game is closed.
pub const OFFLINE_CAP_SECS: f64 = 7.0 * 24.0 * 3600.0;
/// What the player starts with: enough to hire one nephew.
pub const START_COINS: f64 = 15.0;

pub struct GenDef {
    /// The light.
    pub name: &'static str,
    /// Who puts it up (singular, plural).
    pub maker: &'static str,
    pub makers: &'static str,
    /// What they do to one of them ("hangs" for one maker, "hang" for several).
    pub puts_up: &'static str,
    pub put_up: &'static str,
    pub blurb: &'static str,
    /// Price of the first hire.
    pub base_cost: f64,
    /// Glow of one of these lights before upgrades.
    pub glow: f64,
    /// Seconds one crew member takes to put one up.
    pub secs: f64,
}

pub const GENS: [GenDef; GEN_COUNT] = [
    GenDef {
        name: "Fairy Lights",
        maker: "nephew with a staple gun",
        makers: "nephews with staple guns",
        puts_up: "hangs",
        put_up: "hang",
        blurb: "A string of bulbs, stapled wherever there is still house showing.",
        base_cost: 15.0,
        glow: 1.0,
        secs: 2.0,
    },
    GenDef {
        name: "Light-Up Reindeer",
        maker: "wire-bender in the garage",
        makers: "wire-benders in the garage",
        puts_up: "bends",
        put_up: "bend",
        blurb: "Wire-frame, slightly startled, grazing on the lawn.",
        base_cost: 150.0,
        glow: 25.0,
        secs: 6.0,
    },
    GenDef {
        name: "Inflatable Snowman",
        maker: "neighbour with a foot pump",
        makers: "neighbours with foot pumps",
        puts_up: "inflates",
        put_up: "inflate",
        blurb: "Lit from within. Each one is bigger than the last.",
        base_cost: 4_000.0,
        glow: 400.0,
        secs: 10.0,
    },
    GenDef {
        name: "Rooftop Santa",
        maker: "roofer, cash in hand",
        makers: "roofers, cash in hand",
        puts_up: "bolts down",
        put_up: "bolt down",
        blurb: "Sleigh, reindeer and a structural engineer's letter of concern.",
        base_cost: 120_000.0,
        glow: 5_500.0,
        secs: 15.0,
    },
    GenDef {
        name: "Music Sync Rig",
        maker: "roadie",
        makers: "roadies",
        puts_up: "wires up",
        put_up: "wire up",
        blurb: "Every bulb pulses to the beat. The beat does not stop.",
        base_cost: 4_000_000.0,
        glow: 65_000.0,
        secs: 20.0,
    },
    GenDef {
        name: "Laser Projector",
        maker: "laser technician",
        makers: "laser technicians",
        puts_up: "aligns",
        put_up: "align",
        blurb: "Sweeps festive beams across the house, the clouds and Gary's bedroom.",
        base_cost: 1.5e8,
        glow: 900_000.0,
        secs: 30.0,
    },
    GenDef {
        name: "Mega Tree",
        maker: "rigging gang",
        makers: "rigging gangs",
        puts_up: "raises",
        put_up: "raise",
        blurb: "A spiral of light on a pole. It grows.",
        base_cost: 6.0e9,
        glow: 11_000_000.0,
        secs: 40.0,
    },
    GenDef {
        name: "Searchlight",
        maker: "army surplus dealer",
        makers: "army surplus dealers",
        puts_up: "delivers",
        put_up: "deliver",
        blurb: "Ex-military. Tells the whole county where Christmas is.",
        base_cost: 1.400000e+14,
        glow: 1.200000e+11,
        secs: 60.0,
    },
    GenDef {
        name: "Drone Swarm",
        maker: "drone hangar",
        makers: "drone hangars",
        puts_up: "launches",
        put_up: "launch",
        blurb: "Hundreds of drones holding a tree-shaped formation over the roof.",
        base_cost: 2.000000e+15,
        glow: 1.100000e+12,
        secs: 90.0,
    },
    GenDef {
        name: "Orbital Mirror",
        maker: "launch pad",
        makers: "launch pads",
        puts_up: "launches",
        put_up: "launch",
        blurb: "Borrows sunlight from the other side of the planet.",
        base_cost: 3.000000e+16,
        glow: 8.600000e+12,
        secs: 120.0,
    },
    GenDef {
        name: "Mirror Constellation",
        maker: "orbital shipyard",
        makers: "orbital shipyards",
        puts_up: "assembles",
        put_up: "assemble",
        blurb: "A ring of mirrors, every one of them angled at your roof.",
        base_cost: 1.000000e+18,
        glow: 1.500000e+15,
        secs: 150.0,
    },
    GenDef {
        name: "Lunar Floodlight",
        maker: "moon base",
        makers: "moon bases",
        puts_up: "switches on",
        put_up: "switch on",
        blurb: "The Moon, repurposed as a lamp. It was only reflecting before.",
        base_cost: 4.000000e+19,
        glow: 1.600000e+16,
        secs: 180.0,
    },
    GenDef {
        name: "Fusion Lantern",
        maker: "lantern foundry",
        makers: "lantern foundries",
        puts_up: "ignites",
        put_up: "ignite",
        blurb: "Raw lumens, made on the spot from seawater and stubbornness.",
        base_cost: 1.000000e+25,
        glow: 1.500000e+21,
        secs: 240.0,
    },
    GenDef {
        name: "Tinsel Comet",
        maker: "comet tug",
        makers: "comet tugs",
        puts_up: "tows in",
        put_up: "tow in",
        blurb: "Parked in a slow loop round the house, tail and all.",
        base_cost: 2.500000e+26,
        glow: 1.300000e+22,
        secs: 300.0,
    },
    GenDef {
        name: "Artificial Sun",
        maker: "star forge",
        makers: "star forges",
        puts_up: "kindles",
        put_up: "kindle",
        blurb: "A small sun of your own. Then another. The plot is zoned for it now.",
        base_cost: 2.000000e+29,
        glow: 3.000000e+25,
        secs: 420.0,
    },
    GenDef {
        name: "Dyson Bauble",
        maker: "megastructure consortium",
        makers: "megastructure consortia",
        puts_up: "closes",
        put_up: "close",
        blurb: "A shell round a star, mirrored on the inside, with a hook on top.",
        base_cost: 8.000000e+30,
        glow: 3.800000e+26,
        secs: 600.0,
    },
];

/// Whoever rounds up more of a crew, so that you do not have to hire them yourself.
pub struct BossDef {
    pub name: &'static str,
    pub names: &'static str,
    pub blurb: &'static str,
}

pub const BOSSES: [BossDef; GEN_COUNT] = [
    BossDef {
        name: "auntie",
        names: "aunties",
        blurb: "Knows every nephew in three counties, and what each of them owes her.",
    },
    BossDef {
        name: "metalwork teacher",
        names: "metalwork teachers",
        blurb: "Sends the whole class round. It counts as coursework.",
    },
    BossDef {
        name: "residents' association chair",
        names: "residents' association chairs",
        blurb: "Puts it in the minutes. Attendance is not optional.",
    },
    BossDef {
        name: "bloke at the pub",
        names: "blokes at the pub",
        blurb: "Knows a bloke. Every time.",
    },
    BossDef {
        name: "tour manager",
        names: "tour managers",
        blurb: "The band split up. The crew still wants feeding.",
    },
    BossDef {
        name: "recruitment consultant",
        names: "recruitment consultants",
        blurb: "\"An exciting opportunity in the festive photonics space.\"",
    },
    BossDef {
        name: "gangmaster",
        names: "gangmasters",
        blurb: "Has a minibus and asks no questions.",
    },
    BossDef {
        name: "retired quartermaster",
        names: "retired quartermasters",
        blurb: "Handed in the uniform. Kept the address book.",
    },
    BossDef {
        name: "venture capitalist",
        names: "venture capitalists",
        blurb: "Funds anything with the word \"swarm\" in it.",
    },
    BossDef {
        name: "space agency",
        names: "space agencies",
        blurb: "A whole agency, building launch pads for one house.",
    },
    BossDef {
        name: "orbital consortium",
        names: "orbital consortia",
        blurb: "Nine nations and a hotel chain. They agree on nothing but the house.",
    },
    BossDef {
        name: "lunar governor",
        names: "lunar governors",
        blurb: "Elected unopposed. There was one voter.",
    },
    BossDef {
        name: "plasma physicist",
        names: "plasma physicists",
        blurb: "Thirty years from fusion for thirty years. Then you rang.",
    },
    BossDef {
        name: "comet wrangler",
        names: "comet wranglers",
        blurb: "Has a lasso. Declines to say what it is made of.",
    },
    BossDef {
        name: "stellar engineer",
        names: "stellar engineers",
        blurb: "Lights suns for a living. Bills by the aeon.",
    },
    BossDef {
        name: "galactic contractor",
        names: "galactic contractors",
        blurb: "Will be there between the Bronze Age and Thursday.",
    },
];

/// An organiser is offered once this many of the crew have been hired by hand.
pub const BOSS_AFTER: u32 = 10;
/// The first organiser of a crew costs this many times the crew's own first hire, and each
/// one after it this much more than the last.
pub const BOSS_COST: f64 = 100.0;
pub const BOSS_GROWTH: f64 = 1.6;
/// An organiser signs up one new crew member in the time that member takes to hang this many
/// lights: an auntie finds a nephew every two minutes, a space agency builds a launch pad every
/// two hours.
pub const RECRUIT_LIGHTS: f64 = 60.0;
/// Each of Nan's upgrades makes every organiser recruit this many times faster.
pub const RECRUIT_MULT: f64 = 2.0;
/// The niece in the hi-vis vest gives you this long to tap a visitor yourself.
pub const FLAG_SECS: f64 = 3.0;
/// With a tour operator on the books, visitors turn up this many times as often.
pub const TOURS_MULT: f64 = 2.0;

/// The three pieces of named kit for each crew (at 10, 20 and 30 hired). After those, foremen.
const KIT: [[(&str, &str); 3]; GEN_COUNT] = [
    [
        ("Second Staple Gun", "One for each hand."),
        ("Taller Ladder", "Borrowed from Gary. Not returned."),
        ("Bulk Reel Dispenser", "Five hundred metres on a trolley."),
    ],
    [
        ("Bending Jig", "Every reindeer the same. Slightly startled."),
        ("Spot Welder", "The garage door stays shut now."),
        ("Antler Press", "Stamps out a pair every nine seconds."),
    ],
    [
        ("Electric Pump", "The foot pumps are retired with honours."),
        ("Industrial Blower", "Stands one up in any weather."),
        ("Leaf Blower Array", "Six at once, from one extension lead."),
    ],
    [
        ("Scaffold Tower", "Nobody asks about the permit."),
        ("Chimney Winch", "Sleighs go up. Roofers stay down."),
        ("Hired Crane", "Parked across two drives."),
    ],
    [
        ("Flight Cases", "Everything on wheels."),
        ("Truss Lift", "The rig goes up before the kettle boils."),
        ("Second Lorry", "It idles outside number 9."),
    ],
    [
        ("Alignment Rig", "Points them at the clouds, mostly."),
        ("Fog Machine", "So you can see where they went."),
        ("Aviation Waiver", "Signed by someone, probably."),
    ],
    [
        ("Cherry Picker", "And a man who is not afraid of it."),
        ("Pre-Wired Spirals", "Unroll, hoist, plug in."),
        ("Second Rigging Mast", "Two trees at once."),
    ],
    [
        ("Flatbed Trailer", "Three lamps a trip."),
        ("Bulk Auction Lot", "Sold as seen. Seen from miles off."),
        ("Motor Pool", "Requisitioned for Christmas."),
    ],
    [
        ("Charging Racks", "They never have to land for long."),
        ("Formation Software", "Now does a reindeer. Roughly."),
        ("Second Hangar", "Where the lawn used to be."),
    ],
    [
        ("Reusable Booster", "Lands on the Hendersons' lawn."),
        ("Mirror Folding Jig", "Origami, in aluminium."),
        ("Second Launch Tower", "The council has stopped writing."),
    ],
    [
        (
            "Zero-G Welding Rig",
            "Sparks go in every direction. So does the welder.",
        ),
        (
            "Mirror Polishing Drones",
            "You can see your house in them. That is the point.",
        ),
        ("Second Shipyard Ring", "Round the first one."),
    ],
    [
        ("Regolith Bulldozer", "Flat places for lamps, as far as the horizon."),
        ("Crater Reflectors", "Every crater a dish."),
        ("Far Side Annexe", "Mirrors bring it round the front."),
    ],
    [
        ("Bigger Magnets", "The answer was always bigger magnets."),
        ("Seawater Pipeline", "The tide is noticeably lower."),
        ("Lantern Assembly Line", "A new sun every shift."),
    ],
    [
        ("Longer Tow Rope", "Two comets a trip."),
        ("Tail Combing Rig", "For that just-brushed sparkle."),
        ("Oort Cloud Depot", "A trillion in stock. Free delivery."),
    ],
    [
        ("Hydrogen Scoop", "Jupiter will not miss it."),
        ("Ignition Checklist", "Step one: stand well back."),
        ("Twin Forge", "Binary stars are just buy-one-get-one."),
    ],
    [
        ("Mercury Quarry", "A whole planet of shell material."),
        ("Self-Building Panels", "They build the things that build them."),
        ("Really Big Hook", "For hanging it on the galaxy."),
    ],
];

/// Crew of a kind needed before its next piece of kit is offered: one piece per ten hired.
pub const KIT_EVERY: u32 = 10;

pub fn kit_name(index: usize, level: u32) -> (String, &'static str) {
    match KIT[index].get(level as usize) {
        Some((name, blurb)) => (name.to_string(), blurb),
        None => (
            format!("Foreman No. {}", level - 2),
            "Has a clipboard. Things happen faster near the clipboard.",
        ),
    }
}

/// Price of a crew's next piece of kit: about a dozen hires at the size it unlocks at.
pub fn kit_cost(index: usize, level: u32) -> f64 {
    GENS[index].base_cost * 40.0 * COST_GROWTH.powi((KIT_EVERY * level) as i32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UpgradeKind {
    /// Better ways of hanging lights by hand. The first makes a tap hang a whole string; the
    /// later ones are a whistle, at which every crew hangs a little extra on the spot.
    Tap,
    /// Publicity: more in the tin for the same glow. Unlocked by visibility tier.
    Fame { tier: usize },
    /// The electricity board upgrades the supply by itself whenever lights hang dark.
    AutoPower,
    /// Somebody to chivvy the organisers: all of them recruit faster.
    Recruit,
    /// Somebody at the kerb to flag down coaches and news vans without being asked.
    Steward,
    /// Somebody to send more coaches for the steward to flag down.
    Tours,
}

#[derive(Clone, Debug)]
pub struct UpgradeDef {
    pub name: &'static str,
    pub blurb: &'static str,
    pub kind: UpgradeKind,
    pub cost: f64,
}

/// With a staple gun of your own, a tap hangs this many times more: a whole string.
pub const TAP_MULT: f64 = 5.0;
/// Seconds of every crew's work that a tap calls forth, by number of tap upgrades owned.
pub const WHISTLE_SECS: [f64; 4] = [0.0, 0.0, 0.01, 0.03];

/// Every one-off upgrade in the game, in a stable order (save files index into it).
pub fn upgrades() -> &'static [UpgradeDef] {
    static DEFS: OnceLock<Vec<UpgradeDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let mut defs = Vec::new();
        for (name, blurb, cost) in [
            ("Your Own Staple Gun", "A whole string with every tap.", 300.0),
            (
                "Foreman's Whistle",
                "One blast and everybody finds another light to hang.",
                40_000.0,
            ),
            (
                "Megaphone",
                "\"FASTER.\" It carries as far as the launch pads.",
                6_000_000.0,
            ),
        ] {
            defs.push(UpgradeDef {
                name,
                blurb,
                kind: UpgradeKind::Tap,
                cost,
            });
        }
        for (tier, name, blurb) in [
            (2, "Parish Newsletter Feature", "Page 4, next to the bin schedule."),
            (3, "Brown Tourist Sign", "\"The Bright House, 400 yds.\""),
            (4, "Traffic Report Mention", "\"Delays near the bright house.\""),
            (5, "Coach Tour Lay-By", "Forty pensioners at a time."),
            (
                6,
                "Wave From the Space Station",
                "They waved. You think. It was far away.",
            ),
            (7, "Lunar Postcard", "Wish you were here. We can see you from here."),
            (8, "Martian Tourist Board", "Twinned with Olympus Mons."),
            (9, "Interstellar Travel Guide", "\"Mostly harmless. Extremely bright.\""),
            (10, "Galactic Listing", "Grade I. Do not attempt to dim."),
        ] {
            defs.push(UpgradeDef {
                name,
                blurb,
                kind: UpgradeKind::Fame { tier },
                // About ten minutes of the tin at the time it comes on offer.
                cost: TIER_GLOW[tier] * 15.0 * 2.25f64.powi(tier as i32 - 1),
            });
        }
        defs.push(UpgradeDef {
            name: "Standing Order",
            blurb: "The electricity board stops asking and just sends the van.",
            kind: UpgradeKind::AutoPower,
            cost: 500.0,
        });
        // Everything from here on was added after the first saves were written: new upgrades
        // go at the end, so that old saves keep the bits they have.
        for (name, blurb, kind, cost) in [
            (
                "Niece in a Hi-Vis Vest",
                "Stands in the road with a bucket. Nothing gets past her.",
                UpgradeKind::Steward,
                4_000.0,
            ),
            (
                "Nan",
                "Nan rings the aunties. The aunties ring everybody.",
                UpgradeKind::Recruit,
                2.0e6,
            ),
            (
                "Brenda's Coach Tours",
                "Brenda sends the coaches. Your niece does the rest.",
                UpgradeKind::Tours,
                3.0e6,
            ),
            (
                "Nan's Bridge Four",
                "Four Nans. Nobody has ever said no to all four.",
                UpgradeKind::Recruit,
                1.0e11,
            ),
            (
                "The Family Group Chat",
                "Two hundred relatives. Nan is the only admin.",
                UpgradeKind::Recruit,
                1.0e16,
            ),
        ] {
            defs.push(UpgradeDef {
                name,
                blurb,
                kind,
                cost,
            });
        }
        defs
    })
}

/// Something on offer in the upgrades list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// The next piece of kit for this crew.
    Kit(usize),
    /// An entry of `upgrades()`.
    Named(usize),
}

/// One stage of the game: a place to see the house from, and the crews that work there.
pub struct StageDef {
    pub name: &'static str,
    /// The visibility tier at which the stage begins.
    pub first_tier: usize,
    /// The crews of this stage: `GENS[gens.0..gens.1]`.
    pub gens: (usize, usize),
    /// What everything built up to and including this stage is called once it is folded up.
    pub legacy: &'static str,
    /// The one purchase that ends the stage, and what it says for itself.
    pub gate: &'static str,
    pub gate_blurb: &'static str,
}

pub const STAGES: [StageDef; 6] = [
    StageDef {
        name: "Maple Close",
        first_tier: 0,
        gens: (0, 4),
        legacy: "Maple Close",
        gate: "Residents' Committee",
        gate_blurb: "The street votes. Every crew on it now answers to one clipboard.",
    },
    StageDef {
        name: "The suburb",
        first_tier: 3,
        gens: (4, 7),
        legacy: "The Borough Illuminations",
        gate: "Council Events Licence",
        gate_blurb: "The borough adopts the display. It comes with a logo.",
    },
    StageDef {
        name: "The skyline",
        first_tier: 5,
        gens: (7, 10),
        legacy: "The National Display",
        gate: "Space Agency Partnership",
        gate_blurb: "The display is declared a navigational hazard and a national asset.",
    },
    StageDef {
        name: "Low orbit",
        first_tier: 6,
        gens: (10, 12),
        legacy: "Planet Earth (Festive)",
        gate: "Planetary Switch-On",
        gate_blurb: "One switch for the whole planet. It is by your front door.",
    },
    StageDef {
        name: "The solar system",
        first_tier: 8,
        gens: (12, 14),
        legacy: "The Solar System Display",
        gate: "Stellar Reclassification",
        gate_blurb: "Astronomers file the house under \"stars\". One form covers everything.",
    },
    StageDef {
        name: "The galaxy",
        first_tier: 9,
        gens: (14, 16),
        legacy: "The Solar System Display",
        gate: "",
        gate_blurb: "",
    },
];

/// The stage a crew belongs to.
pub fn stage_of_gen(index: usize) -> usize {
    STAGES.iter().position(|s| index < s.gens.1).unwrap_or(STAGES.len() - 1)
}

/// Leaving a stage folds its crews into one line that hangs this many times what they did:
/// one committee gets more done than a hundred foremen.
pub const FOLD_BONUS: f64 = 2.0;
/// The first doubling of the folded line costs this many seconds of the tin as it stood when
/// the stage was left, and each doubling after it this many times the last.
pub const LEGACY_COST_SECS: f64 = 400.0;
pub const LEGACY_GROWTH: f64 = 3.0;
pub const MAX_LEGACY_LEVEL: u32 = 300;

/// How many people can see the display at each visibility tier, at the moment it is reached.
/// From the Moon, that is everyone on Earth; after that, not all of them are from Earth.
pub const AUDIENCE: [f64; 12] = [
    2.0, 12.0, 150.0, 6.0e3, 9.0e4, 2.5e6, 4.0e8, 8.0e9, 8.01e9, 5.0e11, 1.0e15, 1.0e18,
];
pub const EVERYONE_ON_EARTH: f64 = 8.0e9;

/// Glow needed to be visible from each distance (see `flavour::VISIBLE_FROM`).
pub const TIER_GLOW: [f64; 12] = [
    0.0, 30.0, 1.5e3, 6.0e5, 8.0e8, 1.5e12, 1.0e16, 1.0e19, 1.0e22, 1.0e26, 1.0e30, 1.0e34,
];
/// The tier at which the game earns its title.
pub const SPACE_TIER: usize = 6;

const GRID_NAMES: [&str; 18] = [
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
    "Orbital Solar Farm",
    "Space Elevator Cable",
    "Lunar Helium Mine",
    "Tap on the Van Allen Belt",
    "Mercury Collector Swarm",
    "Solar Wind Turbine",
    "Star Lifting Rig",
    "Dyson Extension Lead",
];
/// Each named supply is upgraded in this many steps, every step doubling the capacity.
pub const GRID_STAGES: u32 = 4;
const GRID_BASE_KW: f64 = 3.0;
const GRID_BASE_COST: f64 = 8.0;
const GRID_COST_GROWTH: f64 = 2.2;

pub fn grid_name(level: u32) -> String {
    let i = (level / GRID_STAGES) as usize;
    let name = if i < GRID_NAMES.len() {
        GRID_NAMES[i].to_string()
    } else {
        format!("Dyson Extension Lead Mk {}", i - GRID_NAMES.len() + 2)
    };
    match level % GRID_STAGES {
        0 => name,
        s => format!("{name} +{s}"),
    }
}

pub fn grid_capacity(level: u32) -> f64 {
    GRID_BASE_KW * 2f64.powi(level as i32)
}

/// Price of the supply upgrade that takes you *to* `level`.
pub fn grid_cost(level: u32) -> f64 {
    GRID_BASE_COST * GRID_COST_GROWTH.powi(level as i32 - 1)
}

/// Glow of the first rivals on the ladder, spaced so that each takes about twice as long to
/// outshine as the one before. After these, every rival is `RIVAL_STEP` times the last.
const RIVAL_GLOW: [f64; 11] = [
    3.0e3, 1.2e5, 6.0e6, 9.0e8, 2.5e11, 5.0e13, 5.0e15, 2.0e18, 5.0e20, 2.0e23, 3.0e25,
];
const RIVAL_STEP: f64 = 30.0;

/// Glow of each rival on the ladder.
pub fn rival_glow(index: u32) -> f64 {
    let i = index as usize;
    match RIVAL_GLOW.get(i) {
        Some(&glow) => glow,
        None => RIVAL_GLOW[RIVAL_GLOW.len() - 1] * RIVAL_STEP.powi((i + 1 - RIVAL_GLOW.len()) as i32),
    }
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
    /// A coach party: tap for a lump of coins.
    Car,
    /// The evening news: tap, and the crowd triples for a spell.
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
    Coins(f64),
    Buff,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Hired {
        index: usize,
        count: u32,
    },
    Kitted {
        index: usize,
        level: u32,
    },
    Upgraded(usize),
    /// An organiser was taken on for this crew.
    Organised {
        index: usize,
    },
    /// The steward flagged down a visitor on your behalf.
    Flagged(Reward),
    GridUpgraded {
        level: u32,
        auto: bool,
    },
    TierUp(usize),
    /// The gate was bought: the game is now played at this stage.
    StageUp(usize),
    /// The folded line was doubled, to this level.
    LegacyDoubled(u32),
    /// The rival with this index on the ladder has been outshone.
    RivalBeaten(u32),
    /// More lights are hung than the supply can light.
    DarkStart,
    DarkEnd,
    VisitorArrived(VisitorKind),
    BuffEnded,
}

/// What happened while the game was closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AwayReport {
    /// Seconds credited (capped).
    pub secs: f64,
    pub glow_hung: f64,
    pub glow_lit: f64,
    pub coins: f64,
    /// Crew signed up by the organisers.
    pub recruits: f64,
    pub rivals: u32,
    pub grid_levels: u32,
}

#[derive(Clone, Debug)]
pub struct Sim {
    pub coins: f64,
    pub lifetime_coins: f64,
    /// Lights of each kind on the house.
    pub lights: [f64; GEN_COUNT],
    /// People (or launch pads) putting each kind up.
    pub crew: [u32; GEN_COUNT],
    /// Organisers taken on for each crew, and the crew they have signed up since. Recruits work
    /// like anyone else but cost nothing, and do not put up the price of hiring by hand.
    pub bosses: [u32; GEN_COUNT],
    pub recruits: [f64; GEN_COUNT],
    /// Pieces of kit each crew has.
    pub kit: [u32; GEN_COUNT],
    /// Bit `i` set: upgrade `i` of `upgrades()` is bought.
    pub upgrade_bits: u64,
    pub grid_level: u32,
    /// How many rungs of the rival ladder are behind us.
    pub rivals_beaten: u32,
    pub visitor: Option<Visitor>,
    pub buff_left: f64,
    pub taps: u64,
    pub visitors_caught: u32,
    /// Seconds played (not counting time away).
    pub played: f64,
    /// Which of `STAGES` the game is at.
    pub stage: usize,
    /// The folded line: glow a second before doublings, doublings bought, the price of the
    /// first doubling, and the glow it has hung so far.
    pub legacy_base: f64,
    pub legacy_level: u32,
    pub legacy_cost_base: f64,
    pub legacy_glow: f64,
    visitor_timer: f64,
    dark: bool,
    tier: usize,
    rng: Rng,
    events: Vec<Event>,
}

impl Default for Sim {
    fn default() -> Self {
        Self::new(2026_1227)
    }
}

/// Lights already up when the game begins: the string over the porch.
pub const START_STRINGS: f64 = 10.0;
/// A new hire turns up with this many seconds' worth of lights and puts them straight up.
pub const VANLOAD_SECS: f64 = 30.0;
/// Onlookers per unit of lit glow, and what each drops in the tin per second.
pub const CROWD_PER_GLOW: f64 = 0.5;
pub const TIP_PER_HEAD: f64 = 0.05;
/// Crowd multiplier for each rival outshone: their audience is yours now.
pub const RIVAL_CROWD: f64 = 1.5;

impl Sim {
    pub fn new(seed: u64) -> Self {
        let mut lights = [0.0; GEN_COUNT];
        lights[0] = START_STRINGS;
        Self {
            coins: START_COINS,
            lifetime_coins: 0.0,
            lights,
            crew: [0; GEN_COUNT],
            bosses: [0; GEN_COUNT],
            recruits: [0.0; GEN_COUNT],
            kit: [0; GEN_COUNT],
            upgrade_bits: 0,
            grid_level: 0,
            rivals_beaten: 0,
            visitor: None,
            buff_left: 0.0,
            taps: 0,
            visitors_caught: 0,
            played: 0.0,
            stage: 0,
            legacy_base: 0.0,
            legacy_level: 0,
            legacy_cost_base: 0.0,
            legacy_glow: 0.0,
            visitor_timer: 50.0,
            dark: false,
            tier: 0,
            rng: Rng::new(seed),
            events: Vec::new(),
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // ---- Light ---------------------------------------------------------------------------------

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

    /// Glow of everything hung, lit or not.
    pub fn glow_hung(&self) -> f64 {
        (0..GEN_COUNT).map(|i| self.lights[i] * GENS[i].glow).sum::<f64>() + self.legacy_glow
    }

    /// Glow the supply can light.
    pub fn glow_capacity(&self) -> f64 {
        self.capacity_kw() / KW_PER_GLOW
    }

    /// The glow of the display: what is hung, as far as the supply stretches. It never falls.
    pub fn glow(&self) -> f64 {
        self.glow_hung().min(self.glow_capacity())
    }

    /// Fraction of the lights that are lit (1 when the supply copes).
    pub fn lit_fraction(&self) -> f64 {
        let hung = self.glow_hung();
        if hung > 0.0 { self.glow() / hung } else { 1.0 }
    }

    /// Kilowatts the whole display would draw if all of it were lit.
    pub fn load_kw(&self) -> f64 {
        self.glow_hung() * KW_PER_GLOW
    }

    pub fn capacity_kw(&self) -> f64 {
        grid_capacity(self.grid_level)
    }

    /// True while lights hang dark for want of power.
    pub fn in_the_dark(&self) -> bool {
        self.dark
    }

    /// While lights hang dark, the tin is kept for the electricity board: nobody is hired and
    /// no kit is bought until everything hung is lit. Otherwise cheap hires would for ever
    /// undercut the power that makes them worth having.
    pub fn power_first(&self) -> bool {
        self.dark && self.grid_level < MAX_GRID_LEVEL
    }

    /// Lights of a kind one crew member puts up per second, with the crew's kit.
    pub fn member_rate(&self, index: usize) -> f64 {
        2f64.powi(self.kit[index] as i32) / GENS[index].secs
    }

    /// Everyone putting up lights of a kind: those you hired and those found for you.
    pub fn crew_size(&self, index: usize) -> f64 {
        self.crew[index] as f64 + self.recruits[index]
    }

    /// Lights of a kind going up per second.
    pub fn install_rate(&self, index: usize) -> f64 {
        self.crew_size(index) * self.member_rate(index)
    }

    /// Crew of a kind one organiser signs up per second.
    pub fn boss_rate(&self, index: usize) -> f64 {
        let nans = self.count_upgrades(|k| matches!(k, UpgradeKind::Recruit));
        RECRUIT_MULT.powi(nans as i32) / (GENS[index].secs * RECRUIT_LIGHTS)
    }

    /// Crew of a kind being signed up per second by its organisers.
    pub fn recruit_rate(&self, index: usize) -> f64 {
        self.bosses[index] as f64 * self.boss_rate(index)
    }

    /// How fast `hang_rate` is itself rising, thanks to the organisers.
    pub fn hang_accel(&self) -> f64 {
        (0..GEN_COUNT)
            .map(|i| self.recruit_rate(i) * self.member_glow_rate(i))
            .sum()
    }

    /// Glow being hung per second by the crews of this stage.
    pub fn crew_hang_rate(&self) -> f64 {
        (0..GEN_COUNT).map(|i| self.install_rate(i) * GENS[i].glow).sum()
    }

    /// Glow being hung per second by everybody: the crews, and everything folded up behind them.
    pub fn hang_rate(&self) -> f64 {
        self.crew_hang_rate() + self.legacy_rate()
    }

    /// Glow one more hire of a kind would hang per second.
    pub fn member_glow_rate(&self, index: usize) -> f64 {
        self.member_rate(index) * GENS[index].glow
    }

    /// Visibility tier of the display.
    pub fn tier(&self) -> usize {
        self.tier
    }

    // ---- The crowd and the tin -----------------------------------------------------------------

    /// How far word has spread: publicity bought, and rivals whose audience came over.
    pub fn reach(&self) -> f64 {
        let fame = self.count_upgrades(|k| matches!(k, UpgradeKind::Fame { .. }));
        FAME_MULT.powi(fame as i32) * RIVAL_CROWD.powi(self.rivals_beaten.min(1000) as i32)
    }

    pub fn buff_mult(&self) -> f64 {
        if self.buff_left > 0.0 { BUFF_MULT } else { 1.0 }
    }

    /// The glow that earns: no more than can be seen from where the game is being played.
    /// Past the brightness that would be visible from the next stage, everyone who can see the
    /// house from here is already looking.
    pub fn earning_glow(&self) -> f64 {
        match self.gate_glow() {
            Some(cap) => self.glow().min(cap),
            None => self.glow(),
        }
    }

    /// True while more glow would bring no more into the tin until the gate is bought.
    pub fn audience_full(&self) -> bool {
        self.gate_glow().is_some_and(|cap| self.glow() >= cap)
    }

    /// What the tin runs on: the glow that earns, and how far word of it has spread.
    pub fn crowd(&self) -> f64 {
        self.earning_glow() * CROWD_PER_GLOW * self.reach() * self.buff_mult()
    }

    /// People who can see the display right now: a head count, for show. It climbs from one
    /// visibility tier's worth to the next as the glow does.
    pub fn audience(&self) -> f64 {
        let glow = self.earning_glow();
        let tier = self.tier;
        let Some(&next) = TIER_GLOW.get(tier + 1) else {
            return AUDIENCE[tier] * (glow / TIER_GLOW[tier]).max(1.0).sqrt();
        };
        let from = TIER_GLOW[tier].max(10.0);
        let t = ((glow.max(from) / from).ln() / (next / from).ln()).clamp(0.0, 1.0);
        AUDIENCE[tier] * (AUDIENCE[tier + 1] / AUDIENCE[tier]).powf(t)
    }

    /// Coins a second going into the tin right now.
    pub fn coin_rate(&self) -> f64 {
        self.crowd() * TIP_PER_HEAD
    }

    fn earn(&mut self, amount: f64) {
        self.coins += amount;
        self.lifetime_coins += amount;
    }

    // ---- Hanging lights by hand ----------------------------------------------------------------

    fn tap_level(&self) -> usize {
        self.count_upgrades(|k| matches!(k, UpgradeKind::Tap)) as usize
    }

    /// Strings of fairy lights one tap hangs by hand. A bare-handed tap is a single bulb.
    pub fn tap_strings(&self) -> f64 {
        if self.tap_level() > 0 {
            TAP_STRINGS * TAP_MULT
        } else {
            TAP_STRINGS
        }
    }

    /// Seconds of work every crew does on the spot when you tap (0 without a whistle).
    pub fn whistle_secs(&self) -> f64 {
        WHISTLE_SECS[self.tap_level().min(WHISTLE_SECS.len() - 1)]
    }

    /// Hang lights by hand. Returns the glow of what went up.
    pub fn tap(&mut self) -> f64 {
        let before = self.glow_hung();
        self.lights[0] += self.tap_strings();
        let whistle = self.whistle_secs();
        if whistle > 0.0 {
            for i in 0..GEN_COUNT {
                self.lights[i] += self.install_rate(i) * whistle;
            }
            self.legacy_glow += self.legacy_rate() * whistle;
        }
        self.taps += 1;
        self.after_change(false);
        self.glow_hung() - before
    }

    // ---- Crews ---------------------------------------------------------------------------------

    /// A crew is offered at its own stage: the first one straight away, the others once the
    /// one before is hired, or you could nearly afford them.
    pub fn gen_unlocked(&self, index: usize) -> bool {
        stage_of_gen(index) == self.stage
            && (index == STAGES[self.stage].gens.0
                || self.crew[index] > 0
                || self.crew[index - 1] > 0
                || self.lifetime_coins >= GENS[index].base_cost * 0.5)
    }

    // ---- Stages --------------------------------------------------------------------------------

    /// The brightest visibility tier that can be reached without leaving this stage.
    pub fn top_tier(&self) -> usize {
        match STAGES.get(self.stage + 1) {
            Some(next) => next.first_tier - 1,
            None => TIER_GLOW.len() - 1,
        }
    }

    /// Glow at which the next stage can be seen from, if there is a next stage.
    pub fn gate_glow(&self) -> Option<f64> {
        STAGES.get(self.stage + 1).map(|next| TIER_GLOW[next.first_tier])
    }

    /// The gate is on offer: the display is bright enough to be seen from the next stage.
    pub fn gate_ready(&self) -> bool {
        self.gate_glow().is_some_and(|glow| self.glow() >= glow)
    }

    /// Price of the gate out of this stage: a couple of minutes of the tin at the time.
    pub fn gate_cost(&self) -> f64 {
        match STAGES.get(self.stage + 1) {
            Some(next) => TIER_GLOW[next.first_tier] * 3.0 * 2.25f64.powi(next.first_tier as i32 - 1),
            None => f64::INFINITY,
        }
    }

    /// Leave the stage. Everything built in it is folded into one line, which goes on hanging
    /// what those crews were hanging (and then some) with nobody to manage.
    pub fn buy_gate(&mut self) -> bool {
        let cost = self.gate_cost();
        if !self.gate_ready() || cost > self.coins {
            return false;
        }
        self.coins -= cost;
        let rate = self.legacy_rate() + FOLD_BONUS * self.crew_hang_rate();
        let tin = self.coin_rate() / self.buff_mult();
        for i in 0..GEN_COUNT {
            self.crew[i] = 0;
            self.bosses[i] = 0;
            self.recruits[i] = 0.0;
            self.kit[i] = 0;
        }
        self.legacy_base = rate;
        self.legacy_level = 0;
        self.legacy_cost_base = (tin * LEGACY_COST_SECS).max(1.0);
        self.stage += 1;
        self.events.push(Event::StageUp(self.stage));
        self.after_change(false);
        true
    }

    /// Glow a second hung by everything folded up behind this stage.
    pub fn legacy_rate(&self) -> f64 {
        self.legacy_base * 2f64.powi(self.legacy_level as i32)
    }

    /// Price of doubling the folded line.
    pub fn legacy_cost(&self) -> f64 {
        self.legacy_cost_base * LEGACY_GROWTH.powi(self.legacy_level as i32)
    }

    pub fn buy_legacy(&mut self) -> bool {
        let cost = self.legacy_cost();
        if self.stage == 0 || cost > self.coins || self.power_first() || self.legacy_level >= MAX_LEGACY_LEVEL {
            return false;
        }
        self.coins -= cost;
        self.legacy_level += 1;
        self.events.push(Event::LegacyDoubled(self.legacy_level));
        true
    }

    /// Price of the next `count` hires.
    pub fn gen_cost(&self, index: usize, count: u32) -> f64 {
        let first = GENS[index].base_cost * COST_GROWTH.powi(self.crew[index] as i32);
        first * (COST_GROWTH.powi(count as i32) - 1.0) / (COST_GROWTH - 1.0)
    }

    pub fn max_affordable(&self, index: usize) -> u32 {
        let first = GENS[index].base_cost * COST_GROWTH.powi(self.crew[index] as i32);
        let n = (1.0 + self.coins * (COST_GROWTH - 1.0) / first).ln() / COST_GROWTH.ln();
        let mut n = n.floor().clamp(0.0, 10_000.0) as u32;
        // Guard the floating-point edge so the result is always genuinely affordable.
        while n > 0 && self.gen_cost(index, n) > self.coins {
            n -= 1;
        }
        n
    }

    /// How many hires a press of the button would make (at least 1, to price the button).
    pub fn buy_count(&self, index: usize, amount: BuyAmount) -> u32 {
        match amount {
            BuyAmount::One => 1,
            BuyAmount::Ten => 10,
            BuyAmount::Max => self.max_affordable(index).max(1),
        }
    }

    /// Lights a new hire of a kind brings along: half a minute's work, and never less than one
    /// whole light.
    pub fn vanload(&self, index: usize) -> f64 {
        (self.member_rate(index) * VANLOAD_SECS).max(1.0)
    }

    /// Hire crew. Each arrives with a vanload of lights and puts them straight up.
    pub fn buy_gen(&mut self, index: usize, amount: BuyAmount) -> u32 {
        if !self.gen_unlocked(index) || self.power_first() {
            return 0;
        }
        let count = self.buy_count(index, amount);
        let cost = self.gen_cost(index, count);
        if cost > self.coins || self.crew[index] > 100_000 - count {
            return 0;
        }
        self.coins -= cost;
        self.crew[index] += count;
        self.lights[index] += count as f64 * self.vanload(index);
        self.events.push(Event::Hired { index, count });
        self.after_change(false);
        count
    }

    // ---- Organisers ----------------------------------------------------------------------------

    /// An organiser is offered once you have hired enough of the crew to know what you want.
    pub fn boss_unlocked(&self, index: usize) -> bool {
        self.bosses[index] > 0 || self.crew[index] >= BOSS_AFTER
    }

    pub fn boss_cost(&self, index: usize) -> f64 {
        GENS[index].base_cost * BOSS_COST * BOSS_GROWTH.powi(self.bosses[index] as i32)
    }

    /// Take on an organiser, who will hire that crew for you from now on.
    pub fn buy_boss(&mut self, index: usize) -> bool {
        let cost = self.boss_cost(index);
        if !self.boss_unlocked(index) || cost > self.coins || self.power_first() || self.bosses[index] >= MAX_BOSSES {
            return false;
        }
        self.coins -= cost;
        self.bosses[index] += 1;
        self.events.push(Event::Organised { index });
        true
    }

    // ---- Visitors ------------------------------------------------------------------------------

    /// Somebody is flagging the coaches down for you.
    pub fn has_steward(&self) -> bool {
        self.count_upgrades(|k| matches!(k, UpgradeKind::Steward)) > 0
    }

    fn tours_mult(&self) -> f64 {
        TOURS_MULT.powi(self.count_upgrades(|k| matches!(k, UpgradeKind::Tours)) as i32)
    }

    // ---- Power ---------------------------------------------------------------------------------

    pub fn next_grid_cost(&self) -> f64 {
        grid_cost(self.grid_level + 1)
    }

    /// Price of the next `count` supply upgrades.
    pub fn grid_cost_for(&self, count: u32) -> f64 {
        (1..=count).map(|k| grid_cost(self.grid_level + k)).sum()
    }

    /// How many supply upgrades a press of the power button buys: as many doublings as it
    /// takes to light everything hung, or as many of those as the tin covers. At least 1, to
    /// price the button; there is no sense in paying for power nobody is using.
    pub fn grid_buy_count(&self) -> u32 {
        let mut n = 0;
        let mut cost = 0.0;
        while self.grid_level + n < MAX_GRID_LEVEL && grid_capacity(self.grid_level + n) < self.load_kw() {
            cost += grid_cost(self.grid_level + n + 1);
            if cost > self.coins {
                break;
            }
            n += 1;
        }
        n.max(1)
    }

    /// Upgrade the supply. Returns the number of doublings bought.
    pub fn buy_grid(&mut self) -> u32 {
        let count = self.grid_buy_count();
        let cost = self.grid_cost_for(count);
        if cost > self.coins || self.grid_level + count > MAX_GRID_LEVEL {
            return 0;
        }
        self.coins -= cost;
        self.grid_level += count;
        self.events.push(Event::GridUpgraded {
            level: self.grid_level,
            auto: false,
        });
        self.after_change(false);
        count
    }

    pub fn auto_power(&self) -> bool {
        self.count_upgrades(|k| matches!(k, UpgradeKind::AutoPower)) > 0
    }

    // ---- Upgrades ------------------------------------------------------------------------------

    /// The next piece of kit for a crew is on offer.
    pub fn kit_available(&self, index: usize) -> bool {
        self.kit[index] < MAX_KIT && self.crew[index] >= KIT_EVERY * (self.kit[index] + 1)
    }

    pub fn next_kit_cost(&self, index: usize) -> f64 {
        kit_cost(index, self.kit[index])
    }

    pub fn buy_kit(&mut self, index: usize) -> bool {
        let cost = self.next_kit_cost(index);
        if !self.kit_available(index) || cost > self.coins || self.power_first() {
            return false;
        }
        self.coins -= cost;
        self.kit[index] += 1;
        self.events.push(Event::Kitted {
            index,
            level: self.kit[index],
        });
        true
    }

    /// Unlocked and not yet bought.
    pub fn upgrade_available(&self, index: usize) -> bool {
        let Some(def) = upgrades().get(index) else {
            return false;
        };
        if self.has_upgrade(index) {
            return false;
        }
        match def.kind {
            // These build on one another: no megaphone before the whistle, and nobody for
            // Nan to ring until there is an organiser.
            UpgradeKind::Tap | UpgradeKind::Recruit => {
                self.lifetime_coins >= def.cost * 0.25
                    && (def.kind == UpgradeKind::Tap || self.bosses.iter().any(|&n| n > 0))
                    && upgrades()[..index]
                        .iter()
                        .enumerate()
                        .all(|(i, d)| d.kind != def.kind || self.has_upgrade(i))
            }
            UpgradeKind::AutoPower | UpgradeKind::Steward => self.lifetime_coins >= def.cost * 0.25,
            UpgradeKind::Tours => self.has_steward() && self.lifetime_coins >= def.cost * 0.25,
            UpgradeKind::Fame { tier } => self.tier() >= tier,
        }
    }

    pub fn buy_upgrade(&mut self, index: usize) -> bool {
        if !self.upgrade_available(index) || upgrades()[index].cost > self.coins {
            return false;
        }
        self.coins -= upgrades()[index].cost;
        self.upgrade_bits |= 1 << index;
        self.events.push(Event::Upgraded(index));
        true
    }

    pub fn offer_cost(&self, offer: Offer) -> f64 {
        match offer {
            Offer::Kit(i) => self.next_kit_cost(i),
            Offer::Named(i) => upgrades()[i].cost,
        }
    }

    /// Everything in the upgrades list right now, cheapest first.
    pub fn offers(&self) -> Vec<Offer> {
        let mut offers: Vec<Offer> = (0..GEN_COUNT)
            .filter(|&i| self.kit_available(i))
            .map(Offer::Kit)
            .chain(
                (0..upgrades().len())
                    .filter(|&i| self.upgrade_available(i))
                    .map(Offer::Named),
            )
            .collect();
        offers.sort_by(|&a, &b| self.offer_cost(a).total_cmp(&self.offer_cost(b)));
        offers
    }

    pub fn buy_offer(&mut self, offer: Offer) -> bool {
        match offer {
            Offer::Kit(i) => self.buy_kit(i),
            Offer::Named(i) => self.buy_upgrade(i),
        }
    }

    // ---- The rivals ----------------------------------------------------------------------------

    /// Glow of the rival currently being chased.
    pub fn rival_glow(&self) -> f64 {
        rival_glow(self.rivals_beaten)
    }

    // ---- Time ----------------------------------------------------------------------------------

    /// Bookkeeping after anything that changes what is hung or what is lit. `away`: nobody is
    /// watching, so the electricity board (if on standing order) may act on its own.
    fn after_change(&mut self, away_or_tick: bool) {
        if away_or_tick && self.auto_power() {
            let mut bought = false;
            while self.load_kw() > self.capacity_kw()
                && self.next_grid_cost() <= self.coins
                && self.grid_level < MAX_GRID_LEVEL
            {
                self.coins -= self.next_grid_cost();
                self.grid_level += 1;
                bought = true;
            }
            if bought {
                self.events.push(Event::GridUpgraded {
                    level: self.grid_level,
                    auto: true,
                });
            }
        }
        let dark = self.load_kw() > self.capacity_kw() * (1.0 + 1e-9);
        if dark != self.dark {
            self.dark = dark;
            self.events.push(if dark { Event::DarkStart } else { Event::DarkEnd });
        }
        let glow = self.glow();
        while self.tier < self.top_tier() && glow >= TIER_GLOW[self.tier + 1] {
            self.tier += 1;
            self.events.push(Event::TierUp(self.tier));
        }
        while self.rivals_beaten < MAX_RIVALS && glow >= self.rival_glow() {
            self.events.push(Event::RivalBeaten(self.rivals_beaten));
            self.rivals_beaten += 1;
        }
    }

    /// One slice of time, short enough that the tin can be filled by the trapezium rule.
    fn step(&mut self, dt: f64) {
        let before = self.coin_rate();
        for i in 0..GEN_COUNT {
            // The crew grows through the slice, so the lights hung in it go by its middle.
            let joined = self.recruit_rate(i) * dt;
            self.lights[i] += (self.crew_size(i) + 0.5 * joined) * self.member_rate(i) * dt;
            self.recruits[i] = (self.recruits[i] + joined).min(MAX_RECRUITS);
        }
        self.legacy_glow += self.legacy_rate() * dt;
        let after = self.coin_rate();
        self.earn(0.5 * (before + after) * dt);
        if self.buff_left > 0.0 {
            self.buff_left -= dt;
            if self.buff_left <= 1e-9 {
                self.buff_left = 0.0;
                self.events.push(Event::BuffEnded);
            }
        }
        self.after_change(true);
    }

    /// Run the crews and the tin for `dt` seconds, in slices of at most a second (coarser when
    /// catching up on a long absence).
    fn run(&mut self, dt: f64) {
        let mut left = dt;
        let slice = (dt / 4000.0).max(1.0);
        while left > 1e-12 {
            let mut h = left.min(slice);
            // Land exactly on the moment the news van leaves, and on the moment the supply
            // runs out, so that neither is smeared across a slice.
            if self.buff_left > 0.0 {
                h = h.min(self.buff_left);
            }
            let rate = self.hang_rate();
            let room = self.glow_capacity() - self.glow_hung();
            if room > 0.0 && rate > 0.0 && room / rate < h {
                h = (room / rate).max(1e-6).min(h);
            }
            self.step(h);
            left -= h;
        }
    }

    /// Advance by `dt` seconds of play. A throttled background tab earns the same as a
    /// foreground one.
    pub fn advance(&mut self, dt: f64) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        self.played += dt;
        self.run(dt);

        if let Some(v) = &mut self.visitor {
            v.age += dt;
            let (age, life) = (v.age, v.life);
            if age >= FLAG_SECS && self.has_steward() {
                if let Some(reward) = self.collect_visitor() {
                    self.events.push(Event::Flagged(reward));
                }
            } else if age >= life {
                self.visitor = None;
            }
        } else {
            self.visitor_timer -= dt;
            if self.visitor_timer <= 0.0 {
                self.visitor_timer = self.rng.range_f32(40.0, 80.0) as f64 / self.tours_mult();
                // Nobody drives past a dark house.
                if self.glow() >= 20.0 {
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
                // A coachload tips what the gate crowd would in forty seconds.
                let lump = (self.coin_rate() / self.buff_mult() * 40.0).max(10.0);
                self.earn(lump);
                Reward::Coins(lump)
            }
            VisitorKind::NewsVan => {
                self.buff_left = BUFF_SECS;
                Reward::Buff
            }
        })
    }

    /// Credit time spent away: the crews kept hanging and the tin kept filling.
    pub fn credit_offline(&mut self, secs: f64) -> AwayReport {
        let secs = if secs.is_nan() {
            0.0
        } else {
            secs.clamp(0.0, OFFLINE_CAP_SECS)
        };
        let (hung, lit, coins) = (self.glow_hung(), self.glow(), self.lifetime_coins);
        let (rivals, grid) = (self.rivals_beaten, self.grid_level);
        let recruits: f64 = self.recruits.iter().sum();
        if secs > 0.0 {
            // The cameras left with you, and whoever was driving past drove on.
            self.buff_left = 0.0;
            self.visitor = None;
            self.run(secs);
        }
        AwayReport {
            secs,
            glow_hung: self.glow_hung() - hung,
            glow_lit: self.glow() - lit,
            coins: self.lifetime_coins - coins,
            recruits: self.recruits.iter().sum::<f64>() - recruits,
            rivals: self.rivals_beaten - rivals,
            grid_levels: self.grid_level - grid,
        }
    }

    // ---- What the scene shows ------------------------------------------------------------------

    /// How much of each kind of light to draw. Whole lights at first, then (there being only
    /// so much house) one more for every further doubling.
    pub fn shown(&self) -> [u32; GEN_COUNT] {
        std::array::from_fn(|i| shown_units(self.lights[i]))
    }

    // ---- Saving --------------------------------------------------------------------------------

    pub fn save(&self) -> String {
        fn join<T: ToString>(items: &[T]) -> String {
            items.iter().map(T::to_string).collect::<Vec<_>>().join(",")
        }
        format!(
            "VFS4|{}|{}|{}|{}|{}|{}|{}|{:x}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.coins,
            self.lifetime_coins,
            self.grid_level,
            self.rivals_beaten,
            join(&self.crew),
            join(&self.kit),
            join(&self.lights),
            self.upgrade_bits,
            self.taps,
            self.visitors_caught,
            self.played,
            self.buff_left,
            join(&self.bosses),
            join(&self.recruits),
            self.stage,
            self.legacy_base,
            self.legacy_level,
            self.legacy_cost_base,
            self.legacy_glow,
        )
    }

    /// Rebuild a game from `save()` output. Anything malformed is refused rather than guessed,
    /// and so is anything from before the game was played in stages.
    pub fn load(text: &str, seed: u64) -> Option<Self> {
        let parts: Vec<&str> = text.trim().split('|').collect();
        if parts[0] != "VFS4" || parts.len() != 20 {
            return None;
        }
        let num = |s: &str| -> Option<f64> {
            let v: f64 = s.parse().ok()?;
            (v.is_finite() && v >= 0.0).then_some(v)
        };
        fn list<T: std::str::FromStr>(s: &str) -> Option<[T; GEN_COUNT]> {
            let v: Vec<T> = s.split(',').map(|x| x.parse().ok()).collect::<Option<_>>()?;
            v.try_into().ok()
        }
        let mut sim = Self::new(seed);
        sim.coins = num(parts[1])?;
        sim.lifetime_coins = num(parts[2])?;
        sim.grid_level = parts[3].parse().ok()?;
        sim.rivals_beaten = parts[4].parse().ok()?;
        sim.crew = list(parts[5])?;
        sim.kit = list(parts[6])?;
        let lights: [f64; GEN_COUNT] = list(parts[7])?;
        if lights.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return None;
        }
        sim.lights = lights;
        sim.upgrade_bits = u64::from_str_radix(parts[8], 16).ok()?;
        sim.taps = parts[9].parse().ok()?;
        sim.visitors_caught = parts[10].parse().ok()?;
        sim.played = num(parts[11])?;
        sim.buff_left = num(parts[12])?.min(BUFF_SECS);
        sim.bosses = list(parts[13])?;
        let recruits: [f64; GEN_COUNT] = list(parts[14])?;
        if recruits.iter().any(|v| !(0.0..=MAX_RECRUITS).contains(v)) {
            return None;
        }
        sim.recruits = recruits;
        sim.stage = parts[15].parse().ok()?;
        sim.legacy_base = num(parts[16])?;
        sim.legacy_level = parts[17].parse().ok()?;
        sim.legacy_cost_base = num(parts[18])?;
        sim.legacy_glow = num(parts[19])?;
        // Out-of-range values would overflow the price curves.
        if sim.grid_level > MAX_GRID_LEVEL
            || sim.rivals_beaten > MAX_RIVALS
            || sim.stage >= STAGES.len()
            || sim.legacy_level > MAX_LEGACY_LEVEL
            || sim.legacy_base > MAX_GLOW
            || sim.legacy_cost_base > MAX_GLOW
            || sim.crew.iter().any(|&n| n > 100_000)
            || sim.bosses.iter().any(|&n| n > MAX_BOSSES)
            || (0..GEN_COUNT).any(|i| sim.kit[i] > sim.crew[i] / KIT_EVERY || sim.kit[i] > MAX_KIT)
            // Only the crews of the stage being played are on the books.
            || (0..GEN_COUNT)
                .any(|i| stage_of_gen(i) != sim.stage && (sim.crew[i] > 0 || sim.bosses[i] > 0 || sim.recruits[i] > 0.0))
            || (sim.stage == 0 && (sim.legacy_base > 0.0 || sim.legacy_glow > 0.0))
            || sim.glow_hung() > MAX_GLOW
        {
            return None;
        }
        sim.upgrade_bits &= (1u64 << upgrades().len()) - 1;
        sim.settle();
        Some(sim)
    }

    /// Bring the derived state (tier, rivals outshone, darkness) in line after loading, quietly.
    fn settle(&mut self) {
        self.after_change(false);
        self.events.clear();
    }
}

/// Supply upgrades and rivals beyond these would overflow the price curves.
pub const MAX_GRID_LEVEL: u32 = 600;
pub const MAX_RIVALS: u32 = 150;
/// A crew cannot be given more kit than this, nor a save hold more glow.
pub const MAX_KIT: u32 = 400;
pub const MAX_GLOW: f64 = 1e250;
/// Organisers of one crew, and the crew they can sign up between them.
pub const MAX_BOSSES: u32 = 400;
pub const MAX_RECRUITS: f64 = 1e15;

/// See `Sim::shown`.
pub fn shown_units(lights: f64) -> u32 {
    const WHOLE: f64 = 8.0;
    let n = lights.max(0.0).floor();
    if n <= WHOLE {
        n as u32
    } else {
        (WHOLE + 8.0 * (n / WHOLE).log2()).floor().min(400.0) as u32
    }
}

// ---- Number formatting ---------------------------------------------------------------------

const SUFFIXES: [&str; 22] = [
    "", "K", "M", "B", "T", "Qa", "Qi", "Sx", "Sp", "Oc", "No", "Dc", "UDc", "DDc", "TDc", "QaDc", "QiDc", "SxDc",
    "SpDc", "OcDc", "NoDc", "Vg",
];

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
    const UNITS: [&str; 11] = ["W", "kW", "MW", "GW", "TW", "PW", "EW", "ZW", "YW", "RW", "QW"];
    let mut value = kw.max(0.0) * 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let text = if value >= 999.5 {
        fmt_num(value)
    } else if value < 9.95 && (value - value.round()).abs() > 0.049 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    format!("{text} {}", UNITS[unit])
}

pub fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        match (s % 3600) / 60 {
            0 => format!("{}h", s / 3600),
            m => format!("{}h {m:02}m", s / 3600),
        }
    } else if s >= 60 {
        match s % 60 {
            0 => format!("{}m", s / 60),
            r => format!("{}m {r:02}s", s / 60),
        }
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich() -> Sim {
        let mut sim = Sim::new(7);
        sim.coins = 1e30;
        sim
    }

    /// A game with crews at work and no passing traffic.
    fn busy() -> Sim {
        let mut sim = rich();
        sim.grid_level = 12;
        sim.buy_gen(0, BuyAmount::Ten);
        sim.buy_gen(1, BuyAmount::Ten);
        sim.visitor_timer = 1e12;
        sim.take_events();
        sim
    }

    #[test]
    fn glow_is_exactly_the_lights_that_are_hung_and_lit() {
        let mut sim = Sim::new(7);
        assert_eq!(sim.glow(), START_STRINGS * GENS[0].glow);
        sim.lights[2] = 3.0;
        assert_eq!(sim.glow_hung(), START_STRINGS + 3.0 * GENS[2].glow);
        // A 3 kW socket lights 60 glow and not a bulb more.
        assert_eq!(sim.glow(), sim.glow_capacity());
        assert!((sim.lit_fraction() - 60.0 / 1210.0).abs() < 1e-12);
        sim.grid_level = 10;
        assert_eq!(sim.glow(), sim.glow_hung());
    }

    #[test]
    fn glow_only_rises_when_a_light_goes_up_or_comes_on() {
        let mut sim = rich();
        let mut last = sim.glow();
        let mut check = |sim: &Sim, what: &str, may_rise: bool| {
            let glow = sim.glow();
            assert!(glow >= last, "{what} lowered the glow");
            assert!(may_rise || glow == last, "{what} raised the glow from nothing");
            last = glow;
        };
        sim.buy_gen(0, BuyAmount::Ten);
        check(&sim, "hiring", true);
        sim.buy_kit(0);
        check(&sim, "kit", false);
        sim.bosses[0] = 1;
        check(&sim, "an organiser", false);
        for i in 0..upgrades().len() {
            sim.lifetime_coins = 1e30;
            sim.coins = 1e60;
            sim.tier = TIER_GLOW.len() - 1;
            assert!(sim.buy_upgrade(i));
            check(&sim, upgrades()[i].name, false);
        }
        sim.advance(600.0);
        check(&sim, "time", true);
        sim.buy_grid();
        check(&sim, "power", true);
        sim.tap();
        check(&sim, "a tap", true);
        sim.buff_left = 10.0;
        check(&sim, "the news", false);
        sim.collect_visitor();
        check(&sim, "a visitor", false);
    }

    #[test]
    fn crews_hang_lights_at_their_stated_pace() {
        let mut sim = busy();
        let before = sim.lights;
        assert!((sim.install_rate(0) - 10.0 / GENS[0].secs).abs() < 1e-12);
        sim.advance(60.0);
        assert!((sim.lights[0] - before[0] - 60.0 * 10.0 / GENS[0].secs).abs() < 1e-6);
        assert!((sim.lights[1] - before[1] - 60.0 * 10.0 / GENS[1].secs).abs() < 1e-6);
        assert_eq!(sim.lights[2], 0.0);
    }

    #[test]
    fn a_new_hire_brings_a_vanload() {
        let mut sim = rich();
        sim.grid_level = 20;
        let before = sim.glow();
        sim.buy_gen(0, BuyAmount::One);
        sim.buy_gen(1, BuyAmount::One);
        let want = VANLOAD_SECS * (GENS[0].glow / GENS[0].secs + GENS[1].glow / GENS[1].secs);
        assert!((sim.glow() - before - want).abs() < 1e-6);
        // Slow crews still bring one whole light, never a quarter of a mirror.
        sim.buy_gen(2, BuyAmount::One);
        sim.buy_gen(3, BuyAmount::One);
        assert_eq!(sim.lights[3], 2.0);
    }

    #[test]
    fn kit_doubles_a_crew_and_comes_one_piece_per_ten_hired() {
        let mut sim = rich();
        sim.grid_level = 12;
        sim.buy_gen(0, BuyAmount::One);
        assert!(!sim.kit_available(0) && !sim.buy_kit(0));
        for _ in 0..9 {
            sim.buy_gen(0, BuyAmount::One);
        }
        let rate = sim.install_rate(0);
        assert!(sim.offers().contains(&Offer::Kit(0)));
        assert!(sim.buy_offer(Offer::Kit(0)));
        assert!((sim.install_rate(0) - rate * 2.0).abs() < 1e-12);
        assert!(!sim.buy_kit(0), "the next piece needs twenty");
        sim.buy_gen(0, BuyAmount::Ten);
        assert!(sim.buy_kit(0));
        assert_eq!(kit_name(0, 0).0, "Second Staple Gun");
        assert_eq!(kit_name(4, 3).0, "Foreman No. 1");
        assert!(kit_cost(2, 5) > kit_cost(2, 4) * 3.0);
    }

    #[test]
    fn nobody_is_hired_while_lights_hang_dark() {
        let mut sim = rich();
        while !sim.in_the_dark() {
            assert_eq!(sim.buy_gen(0, BuyAmount::Ten), 10);
        }
        let crew = sim.crew[0];
        assert!(sim.power_first());
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 0, "the tin is kept for power");
        assert!(!sim.buy_kit(0));
        assert!(sim.buy_grid() >= 1);
        assert!(!sim.power_first());
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 1);
        assert_eq!(sim.crew[0], crew + 1);
    }

    #[test]
    fn the_tin_fills_in_step_with_the_crowd() {
        let mut sim = rich();
        sim.grid_level = 12;
        sim.buy_gen(0, BuyAmount::Ten);
        sim.visitor_timer = 1e12;
        let (g0, rate) = (sim.glow(), sim.hang_rate());
        let per_glow = CROWD_PER_GLOW * TIP_PER_HEAD;
        assert!((sim.coin_rate() - g0 * per_glow).abs() < 1e-9);
        let before = sim.lifetime_coins;
        sim.advance(100.0);
        // Glow rose in a straight line, so the tin took the average of start and finish.
        let want = per_glow * (g0 * 100.0 + 0.5 * rate * 100.0 * 100.0);
        assert!((sim.lifetime_coins - before - want).abs() / want < 1e-9);
    }

    #[test]
    fn an_auntie_hires_the_nephews_for_you() {
        let mut sim = busy();
        sim.crew[0] = 9;
        assert!(
            !sim.boss_unlocked(0) && !sim.buy_boss(0),
            "no auntie before ten nephews"
        );
        sim.crew[0] = 10;
        let price = sim.gen_cost(0, 1);
        let first = sim.boss_cost(0);
        assert!(sim.buy_boss(0) && sim.buy_boss(0));
        assert!((sim.boss_cost(0) / first - BOSS_GROWTH * BOSS_GROWTH).abs() < 1e-9);
        assert_eq!(sim.take_events(), vec![Event::Organised { index: 0 }; 2]);
        // Two aunties find a nephew every two minutes each.
        let lights = sim.lights[0];
        sim.advance(600.0);
        assert!((sim.recruits[0] - 10.0).abs() < 1e-9, "{}", sim.recruits[0]);
        assert!((sim.crew_size(0) - 20.0).abs() < 1e-9);
        // Ten nephews all along, and ten more who joined at an even pace: 5 on average.
        let hung = (10.0 + 5.0) * sim.member_rate(0) * 600.0;
        assert!((sim.lights[0] - lights - hung).abs() < 1e-6);
        // The recruits are free, and do not count towards the price of hiring or towards kit.
        assert_eq!(sim.gen_cost(0, 1), price);
        assert!(!sim.kit_available(1) || sim.crew[1] >= KIT_EVERY);
        sim.crew[0] = 19;
        sim.recruits[0] = 500.0;
        sim.kit[0] = 1;
        assert!(
            !sim.kit_available(0),
            "kit is earned by hiring, not by being sent nephews"
        );
    }

    #[test]
    fn nan_rings_the_aunties() {
        let mut sim = busy();
        let nan = upgrades().iter().position(|d| d.kind == UpgradeKind::Recruit).unwrap();
        sim.lifetime_coins = 1e15;
        assert!(!sim.upgrade_available(nan), "Nan has nobody to ring yet");
        assert!(sim.buy_boss(1));
        let slow = sim.recruit_rate(1);
        assert_eq!(slow, 1.0 / (GENS[1].secs * RECRUIT_LIGHTS));
        assert!(sim.upgrade_available(nan) && !sim.upgrade_available(nan + 2));
        assert!(sim.buy_upgrade(nan));
        assert_eq!(sim.recruit_rate(1), slow * RECRUIT_MULT);
        assert_eq!(sim.hang_accel(), sim.recruit_rate(1) * sim.member_glow_rate(1));
    }

    #[test]
    fn the_niece_flags_down_what_you_do_not() {
        let steward = upgrades().iter().position(|d| d.kind == UpgradeKind::Steward).unwrap();
        let tours = upgrades().iter().position(|d| d.kind == UpgradeKind::Tours).unwrap();
        let mut sim = busy();
        sim.lifetime_coins = 1e9;
        assert!(
            !sim.upgrade_available(tours),
            "no coaches to send until someone can stop them"
        );
        assert!(sim.buy_upgrade(steward) && sim.buy_upgrade(tours));
        sim.take_events();
        sim.visitor = Some(Visitor {
            kind: VisitorKind::Car,
            age: 0.0,
            life: 13.0,
        });
        sim.advance(FLAG_SECS - 0.5);
        assert!(sim.visitor.is_some(), "you get first go");
        let coins = sim.lifetime_coins;
        sim.advance(1.0);
        assert!(sim.visitor.is_none() && sim.visitors_caught == 1 && sim.lifetime_coins > coins + 9.0);
        assert!(
            sim.take_events()
                .iter()
                .any(|e| matches!(e, Event::Flagged(Reward::Coins(_))))
        );
        // Brenda's coaches come twice as often.
        let mut plain = busy();
        let mut toured = sim.clone();
        (plain.visitor_timer, toured.visitor_timer) = (0.5, 0.5);
        let count = |sim: &mut Sim| {
            sim.take_events();
            for _ in 0..40_000 {
                sim.advance(1.0);
                sim.collect_visitor();
            }
            let events = sim.take_events();
            events.iter().filter(|e| matches!(e, Event::VisitorArrived(_))).count() as f64
        };
        let ratio = count(&mut toured) / count(&mut plain);
        assert!((1.8..=2.2).contains(&ratio), "{ratio}");
    }

    #[test]
    fn advancing_in_one_leap_matches_many_small_steps() {
        let mut a = busy();
        assert!(a.buy_boss(0) && a.buy_boss(1));
        a.grid_level = 6;
        a.buff_left = 12.0;
        let mut b = a.clone();
        a.advance(300.0);
        for _ in 0..3000 {
            b.advance(0.1);
        }
        assert!(a.in_the_dark(), "the test should run into the supply limit");
        // A rival is outshone on the way, and the crowd it brings arrives within the slice.
        assert!((a.lifetime_coins - b.lifetime_coins).abs() / a.lifetime_coins < 1e-3);
        assert!((a.glow_hung() - b.glow_hung()).abs() / a.glow_hung() < 1e-9);
        assert_eq!(a.buff_left, 0.0);
    }

    #[test]
    fn lights_past_the_supply_hang_dark_until_power_is_bought() {
        let mut sim = Sim::new(7);
        sim.coins = 1e6;
        sim.lights[0] = 200.0;
        sim.tap();
        assert!(sim.in_the_dark());
        assert!(sim.take_events().contains(&Event::DarkStart));
        assert_eq!(sim.glow(), 60.0);
        // One press buys every doubling needed to light the lot, and no more.
        assert_eq!(sim.grid_buy_count(), 2);
        assert_eq!(sim.buy_grid(), 2);
        assert!(!sim.in_the_dark());
        assert!((sim.glow() - 200.2).abs() < 1e-9);
        assert!(sim.take_events().contains(&Event::DarkEnd));
        assert_eq!(sim.grid_buy_count(), 1);
        // Short of coins, it buys what the tin covers.
        sim.lights[0] = 1e6;
        sim.coins = sim.grid_cost_for(3) + 1.0;
        assert_eq!(sim.buy_grid(), 3);
        assert!(sim.in_the_dark());
    }

    #[test]
    fn a_standing_order_keeps_the_lights_on_unattended() {
        let mut sim = busy();
        sim.grid_level = 4;
        let auto = upgrades()
            .iter()
            .position(|u| u.kind == UpgradeKind::AutoPower)
            .unwrap();
        sim.lifetime_coins = 1e9;
        assert!(sim.buy_upgrade(auto));
        sim.advance(3600.0);
        assert!(!sim.in_the_dark());
        assert!(sim.grid_level > 4);
        assert!(
            sim.take_events()
                .iter()
                .any(|e| matches!(e, Event::GridUpgraded { auto: true, .. }))
        );
    }

    #[test]
    fn rivals_are_outshone_for_good_and_bring_their_crowd() {
        let mut sim = Sim::new(7);
        sim.grid_level = 30;
        let reach = sim.reach();
        sim.lights[0] = rival_glow(1) + 1.0;
        sim.tap();
        assert_eq!(sim.rivals_beaten, 2);
        let events = sim.take_events();
        assert!(events.contains(&Event::RivalBeaten(0)) && events.contains(&Event::RivalBeaten(1)));
        assert!((sim.reach() - reach * RIVAL_CROWD * RIVAL_CROWD).abs() < 1e-12);
        assert!(
            sim.reach() > reach * 2.0,
            "an outshone rival must bring a crowd worth having"
        );
        assert_eq!(sim.rival_glow(), rival_glow(2));
        for i in 0..40 {
            assert!(rival_glow(i + 1) > rival_glow(i) * 5.0);
            // A new view and a beaten rival never land on the same glow: each gets its headline.
            assert!(TIER_GLOW.iter().all(|&t| t != rival_glow(i)));
        }
    }

    #[test]
    fn taps_hang_bulbs_and_better_tools_hang_more() {
        let mut sim = Sim::new(7);
        sim.coins = 1e9;
        sim.lifetime_coins = 1e9;
        let before = sim.lights[0];
        assert!((sim.tap() - TAP_STRINGS).abs() < 1e-12);
        assert!((sim.lights[0] - before - TAP_STRINGS).abs() < 1e-12);
        assert!(
            !sim.upgrade_available(1) && !sim.buy_upgrade(2),
            "no megaphone before the staple gun"
        );
        assert!(sim.buy_upgrade(0));
        assert!((sim.tap() - TAP_STRINGS * TAP_MULT).abs() < 1e-12);
        assert_eq!(sim.taps, 2);
        // With a whistle, every crew hangs a hundredth of a second's work as well.
        sim.grid_level = 20;
        sim.buy_gen(0, BuyAmount::Ten);
        sim.buy_gen(1, BuyAmount::Ten);
        assert!(sim.buy_upgrade(1));
        let want = TAP_STRINGS * TAP_MULT + 0.01 * sim.hang_rate();
        assert!((sim.tap() - want).abs() < 1e-9);
    }

    #[test]
    fn bulk_price_is_the_sum_of_single_prices() {
        let mut sim = rich();
        let bulk = sim.gen_cost(2, 10);
        let mut total = 0.0;
        for _ in 0..10 {
            total += sim.gen_cost(2, 1);
            sim.crew[2] += 1;
        }
        assert!((bulk - total).abs() / total < 1e-9, "{bulk} vs {total}");
    }

    #[test]
    fn max_buys_exactly_what_the_tin_covers() {
        for coins in [0.0, 14.9, 15.0, 100.0, 12_345.6, 9.9e9] {
            let mut sim = Sim::new(7);
            sim.coins = coins;
            let n = sim.max_affordable(0);
            if n > 0 {
                assert!(sim.gen_cost(0, n) <= coins);
            }
            assert!(
                sim.gen_cost(0, n + 1) > coins,
                "could afford more than {n} with {coins}"
            );
            assert_eq!(sim.buy_gen(0, BuyAmount::Max), n);
            assert!(sim.coins >= 0.0);
        }
    }

    #[test]
    fn cannot_buy_what_you_cannot_afford_or_have_not_unlocked() {
        let mut sim = Sim::new(7);
        assert_eq!(sim.buy_gen(0, BuyAmount::Ten), 0);
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 1);
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 0);
        assert_eq!(sim.buy_grid(), 0);
        sim.coins = 1e30;
        assert!(!sim.gen_unlocked(5));
        assert_eq!(sim.buy_gen(5, BuyAmount::One), 0);
        assert!(!sim.buy_upgrade(0), "nothing earned yet");
    }

    #[test]
    fn upgrade_table_fits_the_save_format_and_has_unique_names() {
        let defs = upgrades();
        assert!(defs.len() < 64);
        for (i, a) in defs.iter().enumerate() {
            assert!(a.cost > 0.0);
            assert!(defs[i + 1..].iter().all(|b| b.name != a.name), "duplicate {}", a.name);
        }
        let fame: Vec<f64> = defs
            .iter()
            .filter(|d| matches!(d.kind, UpgradeKind::Fame { .. }))
            .map(|d| d.cost)
            .collect();
        assert!(fame.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn visitors_arrive_and_pay_out() {
        let mut sim = busy();
        sim.visitor_timer = 10.0;
        sim.tier = 3;
        let mut caught = 0;
        for _ in 0..2000 {
            sim.advance(0.5);
            if sim.visitor.is_some() {
                let before = sim.lifetime_coins;
                match sim.collect_visitor().unwrap() {
                    Reward::Coins(c) => {
                        assert!(c >= 10.0);
                        assert!((sim.lifetime_coins - before - c).abs() <= c * 1e-9);
                    }
                    Reward::Buff => assert_eq!(sim.buff_mult(), BUFF_MULT),
                }
                caught += 1;
            }
        }
        assert!((8..=30).contains(&caught), "caught {caught} in 1000 s");
        assert!(sim.collect_visitor().is_none());
    }

    #[test]
    fn time_away_is_credited_up_to_the_cap() {
        let mut sim = busy();
        let rate = sim.hang_rate();
        assert_eq!(sim.credit_offline(-5.0).secs, 0.0);
        assert_eq!(sim.credit_offline(f64::NAN).coins, 0.0);
        let played = sim.played;
        let report = sim.credit_offline(600.0);
        assert!((report.glow_hung - rate * 600.0).abs() / report.glow_hung < 1e-9);
        assert!(report.coins > 0.0);
        assert_eq!(sim.played, played, "time away is not time played");
        assert!(sim.visitor.is_none());
        let report = sim.credit_offline(1e9);
        assert_eq!(report.secs, OFFLINE_CAP_SECS);
        assert!((report.glow_hung - rate * OFFLINE_CAP_SECS).abs() / report.glow_hung < 1e-9);
        // Lights hung in the dark still count as hung, and say so.
        assert!(report.glow_lit < report.glow_hung);
    }

    #[test]
    fn saves_round_trip() {
        let mut sim = busy();
        sim.lifetime_coins = 1e9;
        sim.lights[2] = 20.0;
        sim.tap();
        assert!(sim.buy_kit(0) && sim.buy_upgrade(0) && sim.buy_upgrade(3));
        assert!(sim.buy_boss(0) && sim.buy_boss(0));
        sim.advance(33.3);
        sim.tap();
        sim.buff_left = 7.5;
        assert!(sim.rivals_beaten > 0 && sim.tier() >= 2);
        let loaded = Sim::load(&sim.save(), 1).expect("own save loads");
        assert_eq!(loaded.save(), sim.save());
        assert_eq!(loaded.glow(), sim.glow());
        assert_eq!(loaded.tier(), sim.tier());
        assert_eq!(loaded.rivals_beaten, sim.rivals_beaten);
        assert_eq!(loaded.in_the_dark(), sim.in_the_dark());
        assert!(loaded.has_upgrade(0) && loaded.has_upgrade(3) && !loaded.has_upgrade(1));
        assert_eq!((loaded.kit[0], loaded.buff_left), (1, 7.5));
        assert_eq!(loaded.bosses[0], 2);
        assert!(loaded.recruits[0] > 0.25 && loaded.recruits[0] == sim.recruits[0]);
        assert!(loaded.events.is_empty());
    }

    #[test]
    fn broken_saves_are_refused() {
        let good = Sim::new(1).save();
        assert!(Sim::load(&good, 1).is_some());
        for bad in [
            "",
            "VFS0|1|2",
            &good.replace("VFS4", "VFS9"),
            // Saves from before the stages are not carried over.
            &good.replace("VFS4", "VFS3"),
            good.rsplitn(6, '|').last().unwrap(),
            good.rsplit_once('|').unwrap().0,
            &format!("{}|-1", good.rsplit_once('|').unwrap().0),
            // A stage that does not exist, or a folded line before anything was folded.
            &format!("{}|9|0|0|0|0", good.rsplitn(6, '|').last().unwrap()),
            &format!("{}|0|5|0|0|0", good.rsplitn(6, '|').last().unwrap()),
            // Crews of a stage that is not being played.
            &good.replacen("|0,0,0,0,0,0,", "|0,0,0,0,0,3,", 1),
            // More recruits than there are people.
            &format!(
                "{}|1e16,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0|0|0|0|0|0",
                good.rsplitn(7, '|').last().unwrap()
            ),
            &good.replacen("15", "NaN", 1),
            &good.replacen("15", "-3", 1),
            &good.replacen("15", "inf", 1),
            &good.replacen("0,0,0", "0,0", 1),
            &good.replacen("0,0,0,0", "0,0,4000000000,0", 1),
            // Kit without the crew to use it.
            &good.replacen(
                "|0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0|0,",
                "|0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0|3,",
                1,
            ),
            &good.replacen("|10,0,", "|-10,0,", 1),
            &good.replacen("|10,0,", "|NaN,0,", 1),
            &good.replacen("|10,0,", "|1e300,0,", 1),
            // More kit than any crew could carry: the pace would be infinite.
            &good.replacen(
                "|0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0|0,",
                "|10000,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0|9000,",
                1,
            ),
            &format!("{good}|extra"),
        ] {
            assert!(Sim::load(bad, 1).is_none(), "accepted {bad:?}");
        }
    }

    /// A game at the end of the street stage, with the gate on offer and the money for it.
    fn at_the_gate() -> Sim {
        let mut sim = busy();
        sim.grid_level = 30;
        sim.lights[3] = 200.0;
        sim.coins = 1e12;
        sim.after_change(false);
        sim.take_events();
        sim
    }

    #[test]
    fn a_stage_holds_the_tier_and_the_tin_until_its_gate_is_bought() {
        let mut sim = at_the_gate();
        let gate = sim.gate_glow().expect("the street has a gate");
        assert!(sim.glow() > gate && sim.gate_ready() && sim.audience_full());
        // Bright enough for the next suburb, but still being looked at from the street.
        assert_eq!((sim.stage, sim.tier()), (0, 2));
        assert_eq!(sim.earning_glow(), gate);
        assert!((sim.audience() - AUDIENCE[3]).abs() < 1e-6);
        let tin = sim.coin_rate();
        sim.lights[3] *= 2.0;
        assert_eq!(sim.coin_rate(), tin, "more glow, same audience");
        // Nothing of the next stage is for sale yet.
        sim.lifetime_coins = 1e30;
        assert!(!sim.gen_unlocked(4) && sim.buy_gen(4, BuyAmount::One) == 0);

        assert!(sim.buy_gate());
        assert_eq!((sim.stage, sim.tier()), (1, 3));
        assert!(sim.coin_rate() > tin);
        assert!(sim.take_events().contains(&Event::StageUp(1)));
        assert!(sim.gen_unlocked(4) && !sim.gen_unlocked(0));
        assert_eq!(sim.buy_gen(0, BuyAmount::One), 0);
    }

    #[test]
    fn the_gate_wants_the_glow_and_the_coins() {
        let mut sim = busy();
        sim.coins = 1e30;
        assert!(!sim.gate_ready() && !sim.buy_gate());
        let mut sim = at_the_gate();
        sim.coins = sim.gate_cost() - 1.0;
        assert!(!sim.buy_gate());
        sim.coins += 1.0;
        assert!(sim.buy_gate() && sim.coins < 1e-6);
        // The last stage has no gate.
        sim.stage = STAGES.len() - 1;
        assert!(sim.gate_glow().is_none() && !sim.gate_ready() && !sim.audience_full());
        assert_eq!(sim.top_tier(), TIER_GLOW.len() - 1);
    }

    #[test]
    fn leaving_a_stage_folds_its_crews_into_one_line() {
        let mut sim = at_the_gate();
        assert!(sim.buy_boss(0));
        let (hung, crews) = (sim.glow_hung(), sim.crew_hang_rate());
        assert!(crews > 0.0 && sim.legacy_rate() == 0.0 && !sim.buy_legacy());
        assert!(sim.buy_gate());
        // Nothing hung is lost; nobody is left to manage; the line hangs more than they did.
        assert_eq!(sim.glow_hung(), hung);
        assert_eq!(
            (sim.crew, sim.bosses, sim.kit),
            ([0; GEN_COUNT], [0; GEN_COUNT], [0; GEN_COUNT])
        );
        assert_eq!(sim.crew_hang_rate(), 0.0);
        assert!((sim.legacy_rate() - FOLD_BONUS * crews).abs() < 1e-9);
        assert_eq!(sim.hang_rate(), sim.legacy_rate());
        sim.grid_level = 60;
        sim.advance(10.0);
        assert!((sim.glow_hung() - hung - 10.0 * FOLD_BONUS * crews).abs() < 1e-6 * hung);

        // Doubling it is the only thing left to do with it.
        let (rate, cost) = (sim.legacy_rate(), sim.legacy_cost());
        sim.coins = cost;
        assert!(sim.buy_legacy() && sim.coins < 1e-6);
        assert_eq!(sim.legacy_rate(), 2.0 * rate);
        assert!((sim.legacy_cost() - cost * LEGACY_GROWTH).abs() < 1e-6 * cost);
        assert!(!sim.buy_legacy());
        // A whistle reaches the committee too.
        sim.upgrade_bits = 0b111;
        let before = sim.legacy_glow;
        sim.tap();
        assert!((sim.legacy_glow - before - sim.legacy_rate() * sim.whistle_secs()).abs() < 1e-9 * before);
    }

    #[test]
    fn the_next_fold_takes_the_old_line_with_it() {
        let mut sim = at_the_gate();
        assert!(sim.buy_gate());
        sim.coins = 1e40;
        sim.lifetime_coins = 1e40;
        sim.grid_level = 80;
        assert!(sim.buy_legacy() && sim.buy_legacy());
        assert_eq!(sim.buy_gen(4, BuyAmount::Ten), 10);
        sim.lights[6] = 1e6;
        sim.after_change(false);
        assert!(sim.gate_ready());
        let want = sim.legacy_rate() + FOLD_BONUS * sim.crew_hang_rate();
        assert!(sim.buy_gate());
        assert_eq!((sim.stage, sim.legacy_level), (2, 0));
        assert!((sim.legacy_rate() - want).abs() < 1e-9 * want);
        assert!(sim.gen_unlocked(7) && !sim.gen_unlocked(4));
        let loaded = Sim::load(&sim.save(), 1).expect("a staged save loads");
        assert_eq!(loaded.save(), sim.save());
        assert_eq!((loaded.stage, loaded.tier()), (sim.stage, sim.tier()));
    }

    #[test]
    fn every_crew_has_a_stage_and_every_stage_a_gate() {
        let mut next = 0;
        for (i, stage) in STAGES.iter().enumerate() {
            assert_eq!(stage.gens.0, next, "{} leaves a gap", stage.name);
            assert!(stage.gens.1 > stage.gens.0);
            next = stage.gens.1;
            assert!((stage.gens.0..stage.gens.1).all(|g| stage_of_gen(g) == i));
            assert!(i == 0 || stage.first_tier > STAGES[i - 1].first_tier);
            assert_eq!(stage.gate.is_empty(), i + 1 == STAGES.len());
        }
        assert_eq!(next, GEN_COUNT);
        assert!(STAGES[3].first_tier == SPACE_TIER);
        assert!(AUDIENCE.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn the_head_count_climbs_with_the_glow() {
        let mut sim = Sim::new(1);
        assert!((sim.audience() - AUDIENCE[0]).abs() < 1e-9);
        let mut last = sim.audience();
        for lights in [40.0, 400.0, 4_000.0, 40_000.0] {
            sim.lights[0] = lights;
            sim.grid_level = 20;
            sim.after_change(false);
            assert!(sim.audience() > last);
            last = sim.audience();
        }
        assert!(last < AUDIENCE[3]);
    }

    #[test]
    fn the_scene_shows_whole_lights_then_only_doublings() {
        assert_eq!(shown_units(0.9), 0);
        assert_eq!(shown_units(3.7), 3);
        assert_eq!(shown_units(8.0), 8);
        assert_eq!(shown_units(16.0), 16);
        assert_eq!(shown_units(1024.0), 64);
        assert!(shown_units(1e300) <= 400);
        let mut last = 0;
        for k in 0..200 {
            let n = shown_units(1.3f64.powi(k));
            assert!(n >= last);
            last = n;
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
            (1.0e40, "10.0DDc"),
            (1.0e70, "1.00e70"),
        ] {
            assert_eq!(fmt_num(x), want, "{x}");
        }
        for (kw, want) in [
            (0.2, "200 W"),
            (3.0, "3 kW"),
            (4.5, "4.5 kW"),
            (80.0, "80 kW"),
            (1.2e6, "1.2 GW"),
            (2.0e27, "2 QW"),
            (3.0e33, "3.00M QW"),
        ] {
            assert_eq!(fmt_power(kw), want, "{kw}");
        }
        assert_eq!(fmt_duration(59.0), "59s");
        assert_eq!(fmt_duration(60.0), "1m");
        assert_eq!(fmt_duration(125.0), "2m 05s");
        assert_eq!(fmt_duration(7200.0), "2h");
        assert_eq!(fmt_duration(3.0 * 3600.0 + 7.0 * 60.0), "3h 07m");
    }

    #[test]
    fn supply_prices_and_capacities_keep_climbing() {
        for level in 0..MAX_GRID_LEVEL {
            assert_eq!(grid_capacity(level + 1), grid_capacity(level) * 2.0);
            assert!(grid_cost(level + 2) > grid_cost(level + 1) * 2.0);
            assert!(grid_cost(level + 1).is_finite());
            assert!(!grid_name(level).is_empty());
        }
        assert_eq!(grid_name(0), "One Wall Socket");
        assert_eq!(grid_name(5), "Daisy-Chained Power Boards +1");
        let mut sim = Sim::new(1);
        sim.coins = f64::MAX;
        sim.grid_level = MAX_GRID_LEVEL - 5;
        sim.lights[0] = 1e300;
        assert_eq!(sim.buy_grid(), 5);
        assert_eq!(sim.buy_grid(), 0);
        assert!(rival_glow(MAX_RIVALS).is_finite());
    }
}
