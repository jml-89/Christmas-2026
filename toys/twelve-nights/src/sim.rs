//! Twelve Nights — the rules. One elf, one crashed sleigh, one endless polar night.
//!
//! Spatial progression drives the valley: fires keep the elf alive *and* thaw your wind-up
//! toyboxes; lit fires within range string glowing chains of Christmas lights that warm the
//! paths between outposts; Teddy Toyboxes craft luminous glass Baubles from wood and fallen-star
//! ore; Gremlin and Yeti gatekeepers guard the deeper rings until their demands are met, then
//! become friendly helpers while live Starfalls rain fresh star ore into the dark.
//!
//! The run is twelve nights long. Every nightfall is colder and brings a choice of two gifts from
//! the North Wind; when the twelfth night ends, dawn ends the run whether or not the Sleigh flew.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use engine::sim::Rng;
use glam::{Vec2, Vec3};

use crate::world::{
    Dir, HARVEST_REACH, INNER_RIDGE_R, MAP, NodeKind, ORE_HEAT_RADIUS, OUTER_RIDGE_R, Tile, WALK_RADIUS, World,
};

/// Luminous baubles the sleigh needs to ignite and lift off into the aurora.
pub const BAUBLES_GOAL: u32 = 40;
/// Baubles the Gremlin Gate demands to open the pass into Mid-Valley (Zone 1).
pub const GREMLIN_DEMAND: u32 = 6;
/// Baubles the Yeti Crossing demands (along with a lit Christmas-light chain) to open Zone 2.
pub const YETI_DEMAND: u32 = 10;

/// The polar night is counted in twelve "nights": each one is colder than the last, and the
/// night the Sleigh lifts off on is the score.
pub const NIGHTS: u32 = 12;
/// Seconds one night lasts.
pub const NIGHT_SECS: f32 = 45.0;
/// Extra chill each new night adds, as a share of the first night's (it stops deepening after the twelfth).
pub const NIGHT_CHILL_STEP: f32 = 0.12;
/// Warmth lost per second out in the open on the first night, by ring (Inner, Mid-Valley, Outer Basin).
pub const ZONE_CHILL: [f32; 3] = [3.0, 6.0, 9.0];
/// Seconds the elf spends thawing by the campfire after freezing, unable to do anything.
pub const BLACKOUT_THAW_SECS: f32 = 8.0;
/// Walking-speed multiplier under a lit Christmas-light garland (trodden, lamplit snow).
pub const LIGHT_ROAD_BOOST: f32 = 1.3;
/// Seconds a toybox, brazier or trampoline takes to set up again after being moved.
pub const MOVE_SETUP_SECS: f32 = 2.5;
/// Seconds until dawn breaks on the thirteenth morning and the run is over.
pub const DAWN_SECS: f32 = NIGHT_SECS * NIGHTS as f32;
/// Lifting off on or before this night earns Gold.
pub const GOLD_NIGHT: u32 = 6;
/// Lifting off on or before this night earns Silver. Any later night up to the twelfth is Bronze.
pub const SILVER_NIGHT: u32 = 9;

pub const WOOD_CAP: u32 = 16;
pub const ORE_CAP: u32 = 8;
pub const BAUBLE_CAP: u32 = 8;

pub const WALK_SPEED: f32 = 4.3;
pub const USE_REACH: f32 = 1.45;
pub const BUILD_REACH: f32 = 8.5;

pub const CAMPFIRE_RADIUS: f32 = 7.0;
pub const EMBER_RADIUS: f32 = 3.0;
pub const BRAZIER_RADIUS: f32 = 5.0;
/// Cozy warmth aura radiated by the friendly Gremlin Tinker (also super-winds nearby toys).
pub const GREMLIN_HEAT_RADIUS: f32 = 6.0;
/// Speed multiplier granted to toys and workshops inside the friendly Gremlin's aura.
pub const GREMLIN_BOOST: f32 = 1.6;
/// Cozy warmth aura radiated by the friendly Yeti Belly-Bouncer.
pub const YETI_HEAT_RADIUS: f32 = 7.5;
/// Maximum distance between two light anchors for a sagging Christmas-light garland.
pub const LIGHT_CHAIN_RADIUS: f32 = 12.5;
/// Warmth corridor half-width beneath any lit Christmas-light strand.
pub const LIGHT_CORRIDOR_RADIUS: f32 = 2.4;

pub const FUEL_CAP: f32 = 12.0;
/// Seconds one log lasts in the main campfire.
pub const BURN_SECS: f32 = 12.0;
/// Seconds one log lasts in a Yule Brazier (longer so Christmas-light chains stay glowing!).
pub const BRAZIER_BURN_SECS: f32 = 22.0;

pub const CHOP_SECS: f32 = 0.7;
pub const MINE_SECS: f32 = 1.0;
pub const HAND_SECS: f32 = 0.16;

/// Seconds a clockwork Nutcracker spends chopping one log at a pine (2 per box).
pub const NUTCRACKER_WORK_SECS: f32 = 3.5;
/// Seconds a wind-up Tin-Bot spends chipping one star ore (2 per box).
pub const TINBOT_WORK_SECS: f32 = 4.2;
/// How fast wind-up toys march across the snow.
pub const TOY_WALK_SPEED: f32 = 2.8;
/// Number of wind-up toys inside each harvester toybox.
pub const TOYS_PER_BOX: u8 = 2;

/// Seconds the Teddy Toybox takes to craft 1 wood + 1 ore into a glowing Bauble.
pub const WORKSHOP_SECS: f32 = 3.8;

/// Radius (in tiles) a trampoline or friendly Gremlin can catch from and bounce to.
pub const BOUNCE_RADIUS: f32 = 5.5;
/// Long-range Belly-Bounce radius of the friendly Yeti once awakened.
pub const YETI_BOUNCE_RADIUS: f32 = 10.5;
/// Soft capacity of a relay pad for relayed cargo (prevents head-on deadlocks).
pub const TRAMPOLINE_CAP: usize = 3;
/// Base flight time plus per-tile duration of a trampoline arc.
pub const BOUNCE_BASE_SECS: f32 = 0.24;
pub const BOUNCE_PER_TILE_SECS: f32 = 0.075;
/// Brief squash-and-launch beat on a pad before firing.
pub const BOUNCE_DWELL_SECS: f32 = 0.13;
/// Minimum spacing between items popping out of a toybox onto a trampoline.
const TOYBOX_POP_SECS: f32 = 0.20;

/// Flight duration of a live Starfall meteor streaking across the night sky.
pub const STARFALL_FLIGHT_SECS: f32 = 2.4;

pub const OUT_CAP: u8 = 4;
pub const WORKSHOP_WOOD_CAP: u8 = 6;
pub const WORKSHOP_ORE_CAP: u8 = 6;

pub const WARM_RATE: f32 = 18.0;

const PLAYER_RADIUS: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
}

impl Medal {
    /// The medal for lifting off on `night`, if it was within the twelve.
    pub fn for_night(night: u32) -> Option<Medal> {
        match night {
            0 => None,
            n if n <= GOLD_NIGHT => Some(Medal::Gold),
            n if n <= SILVER_NIGHT => Some(Medal::Silver),
            n if n <= NIGHTS => Some(Medal::Bronze),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Medal::Gold => "Gold",
            Medal::Silver => "Silver",
            Medal::Bronze => "Bronze",
        }
    }
}

/// What the North Wind leaves at nightfall. Every night from the second on brings a choice of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gift {
    Snowshoes,
    DeepPockets,
    FurCoat,
    SeasonedLogs,
    OiledSprings,
    SilverThimble,
    TinselRoads,
    /// Instant: a Starfall in the deepest ring that is open.
    ShootingStar,
    /// Instant: every fire stoked to the brim and pockets full of wood.
    YuleLog,
}

impl Gift {
    /// Gifts that last the rest of the run; each can be taken once.
    pub const LASTING: [Gift; 7] = [
        Gift::Snowshoes,
        Gift::DeepPockets,
        Gift::FurCoat,
        Gift::SeasonedLogs,
        Gift::OiledSprings,
        Gift::SilverThimble,
        Gift::TinselRoads,
    ];
    /// Gifts that happen once, on the spot, and can turn up again.
    pub const INSTANT: [Gift; 2] = [Gift::ShootingStar, Gift::YuleLog];

    pub fn is_lasting(self) -> bool {
        !matches!(self, Gift::ShootingStar | Gift::YuleLog)
    }

    pub fn name(self) -> &'static str {
        match self {
            Gift::Snowshoes => "Snowshoes",
            Gift::DeepPockets => "Deep Pockets",
            Gift::FurCoat => "Fur Coat",
            Gift::SeasonedLogs => "Seasoned Logs",
            Gift::OiledSprings => "Oiled Springs",
            Gift::SilverThimble => "Silver Thimble",
            Gift::TinselRoads => "Tinsel Roads",
            Gift::ShootingStar => "Shooting Star",
            Gift::YuleLog => "Yule Log",
        }
    }

    /// One line on what it does, for the gift card.
    pub fn blurb(self) -> &'static str {
        match self {
            Gift::Snowshoes => "Walk 25% faster",
            Gift::DeepPockets => "Carry twice as much",
            Gift::FurCoat => "Cold bites half as hard; freezing spares your pockets",
            Gift::SeasonedLogs => "Fires burn twice as long and glow 2 tiles wider",
            Gift::OiledSprings => "Nutcrackers & Tin-Bots work 40% faster",
            Gift::SilverThimble => "Teddies craft 50% faster",
            Gift::TinselRoads => "Lit garlands: 60% faster, not 30%",
            Gift::ShootingStar => "A Starfall lands in your deepest ring, now",
            Gift::YuleLog => "Every fire stoked full, pockets full of wood",
        }
    }
}

pub const SNOWSHOES_SPEED: f32 = 1.25;
pub const FUR_COAT_CHILL: f32 = 0.5;
pub const SEASONED_BURN: f32 = 2.0;
/// Extra tiles of glow a burning fire throws with Seasoned Logs.
pub const SEASONED_GLOW: f32 = 2.0;
pub const OILED_SPRINGS_SPEED: f32 = 1.4;
pub const SILVER_THIMBLE_SPEED: f32 = 1.5;
pub const TINSEL_ROAD_BOOST: f32 = 1.6;

/// What kind of night it is. Every night after the first has its own weather, the valley's
/// calendar is seeded, and tomorrow's is forecast, so a night is something to get ready for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NightKind {
    /// Calm and clear: nothing but the cold.
    Still,
    /// A Starfall lands in the deepest open ring at nightfall, and another halfway through.
    FallingStars,
    /// The aurora winds every spring: Nutcrackers, Tin-Bots and Teddies all work faster.
    Aurora,
    /// Driving snow pulls every fire's glow in. Toyboxes left at the fringe go cold.
    Whiteout,
    /// The open snow bites much harder and every fire eats its logs faster.
    Bitter,
    /// The twelfth night: a Bitter night with dawn behind it.
    Longest,
}

impl NightKind {
    pub fn name(self) -> &'static str {
        match self {
            NightKind::Still => "Still Night",
            NightKind::FallingStars => "Falling Stars",
            NightKind::Aurora => "Northern Lights",
            NightKind::Whiteout => "Whiteout",
            NightKind::Bitter => "Bitter Frost",
            NightKind::Longest => "The Longest Night",
        }
    }

    /// One line on what the night does.
    pub fn blurb(self) -> &'static str {
        match self {
            NightKind::Still => "Calm and clear. Only the cold.",
            NightKind::FallingStars => "Star ore falls in your deepest ring, now and at midnight.",
            NightKind::Aurora => "The aurora winds every spring: all toys work 35% faster.",
            NightKind::Whiteout => "Every fire's glow is pulled in 2 tiles. Toyboxes at the fringe stop.",
            NightKind::Bitter => "The open snow bites 60% harder and fires eat logs 60% faster.",
            NightKind::Longest => "Bitter Frost to the end. Dawn comes when it is over.",
        }
    }

    /// What to do about it while it is still only forecast.
    pub fn prepare(self) -> &'static str {
        match self {
            NightKind::Still => "a quiet night to build in",
            NightKind::FallingStars => "have a Tin-Bot Toybox ready for the craters",
            NightKind::Aurora => "stock the Teddies so the fast hours are not wasted",
            NightKind::Whiteout => "pull toyboxes in close or light a Brazier beside them",
            NightKind::Bitter => "feed every fire and stay on the garlands",
            NightKind::Longest => "feed every fire: this is the last one",
        }
    }

    /// Does the night make things harder (rather than easier or neither)?
    pub fn is_harsh(self) -> bool {
        matches!(self, NightKind::Whiteout | NightKind::Bitter | NightKind::Longest)
    }

    fn frost(self) -> bool {
        matches!(self, NightKind::Bitter | NightKind::Longest)
    }
}

/// How much faster every toy works under the Northern Lights.
pub const AURORA_SPEED: f32 = 1.35;
/// Tiles a Whiteout takes off the glow of every fire (never below [`WHITEOUT_MIN_GLOW`]).
pub const WHITEOUT_GLOW_LOSS: f32 = 2.0;
pub const WHITEOUT_MIN_GLOW: f32 = 2.5;
/// How much harder the open snow bites on a Bitter Frost night, on top of the night's own chill.
pub const BITTER_CHILL: f32 = 1.6;
/// How much faster fires burn their logs on a Bitter Frost night.
pub const BITTER_BURN: f32 = 1.6;

/// The twelve nights of the valley `seed`. The first is always Still and the twelfth always the
/// Longest; nights 2-6 hold one of each other kind (the second never a harsh one), and nights
/// 7-11 the same again with a second Whiteout in place of the Still night.
pub fn night_calendar(seed: u64) -> [NightKind; NIGHTS as usize] {
    use NightKind::*;
    let mut rng = Rng::new(seed ^ 0x0012_4E16_4875);
    let mut shuffle = |bag: &mut [NightKind]| {
        for i in (1..bag.len()).rev() {
            bag.swap(i, (rng.next_u64() % (i as u64 + 1)) as usize);
        }
    };
    let mut early = [FallingStars, Aurora, Still, Whiteout, Bitter];
    shuffle(&mut early);
    if early[0].is_harsh() {
        let gentle = early.iter().position(|k| !k.is_harsh()).unwrap_or(0);
        early.swap(0, gentle);
    }
    let mut late = [FallingStars, Aurora, Whiteout, Whiteout, Bitter];
    shuffle(&mut late);
    let mut out = [Still; NIGHTS as usize];
    out[1..6].copy_from_slice(&early);
    out[6..11].copy_from_slice(&late);
    out[11] = Longest;
    out
}

/// The night a run is in after `secs` seconds (1-based; it keeps counting past the twelfth).
pub fn night_at(secs: f32) -> u32 {
    1 + (secs.max(0.0) / NIGHT_SECS) as u32
}

/// The whole seconds a lift-off at `clear_secs` goes on record as (the saved best time). Rounded
/// down, like the clock on the result card, so the record stays in the night it was flown on.
pub fn record_secs(clear_secs: f32) -> u32 {
    clear_secs.max(0.0).floor() as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Wood,
    Ore,
    Bauble,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Trampoline,
    NutcrackerBox,
    MinerBox,
    Brazier,
    Workshop,
    Sleigh,
    Campfire,
    GremlinGate,
    YetiGate,
}

impl Kind {
    /// What the player can build, in build-bar order.
    pub const BUILDABLE: [Kind; 5] = [
        Kind::Trampoline,
        Kind::NutcrackerBox,
        Kind::Brazier,
        Kind::Workshop,
        Kind::MinerBox,
    ];

    /// `(wood, ore)` to build one.
    pub fn cost(self) -> (u32, u32) {
        match self {
            Kind::Trampoline => (3, 0),
            Kind::NutcrackerBox => (6, 0),
            Kind::Brazier => (5, 0),
            Kind::Workshop => (8, 2),
            Kind::MinerBox => (8, 2),
            Kind::Sleigh | Kind::Campfire | Kind::GremlinGate | Kind::YetiGate => (0, 0),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Trampoline => "Trampoline",
            Kind::NutcrackerBox => "Nutcracker Toybox",
            Kind::MinerBox => "Tin-Bot Toybox",
            Kind::Brazier => "Yule Brazier",
            Kind::Workshop => "Teddy Toybox",
            Kind::Sleigh => "Sleigh",
            Kind::Campfire => "Campfire",
            Kind::GremlinGate => "Gremlin Gatekeeper",
            Kind::YetiGate => "Slumbering Yeti",
        }
    }

    pub fn footprint(self) -> (i32, i32) {
        match self {
            Kind::Sleigh => (3, 2),
            _ => (1, 1),
        }
    }

    pub fn needs_heat(self) -> bool {
        matches!(self, Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop)
    }

    pub fn is_fire(self) -> bool {
        matches!(self, Kind::Brazier | Kind::Campfire)
    }

    pub fn is_movable(self) -> bool {
        matches!(
            self,
            Kind::Trampoline | Kind::NutcrackerBox | Kind::MinerBox | Kind::Brazier | Kind::Workshop
        )
    }

    pub fn is_gate(self) -> bool {
        matches!(self, Kind::GremlinGate | Kind::YetiGate)
    }

    pub fn is_light_anchor(self) -> bool {
        matches!(
            self,
            Kind::Campfire | Kind::Brazier | Kind::GremlinGate | Kind::YetiGate
        )
    }

    pub fn is_producer(self) -> bool {
        matches!(self, Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop)
    }

    pub fn output_item(self) -> Option<Item> {
        match self {
            Kind::NutcrackerBox => Some(Item::Wood),
            Kind::MinerBox => Some(Item::Ore),
            Kind::Workshop => Some(Item::Bauble),
            _ => None,
        }
    }

    pub fn accepts(self, item: Item) -> bool {
        matches!(
            (self, item),
            (Kind::Campfire | Kind::Brazier, Item::Wood)
                | (Kind::Workshop, Item::Wood | Item::Ore)
                | (Kind::Sleigh | Kind::GremlinGate | Kind::YetiGate, Item::Bauble)
        )
    }
}

/// One piece of cargo waiting on a relay pad for its next bounce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadItem {
    pub item: Item,
    /// Target sink structure this item is currently routed toward.
    pub goal: Option<u16>,
}

/// Why a toybox or trampoline is (not) running — drives the status gems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working,
    /// Outside every fire/light/star glow (springs frozen stiff).
    Cold,
    /// Nothing to harvest in reach, or missing ingredients.
    Starved,
    /// Output tray is full or no storage in reach has room.
    Blocked,
    Idle,
}

#[derive(Clone, Debug)]
pub struct Structure {
    pub kind: Kind,
    pub tile: Tile,
    /// Cosmetic orientation (chosen automatically on placement).
    pub dir: Dir,
    pub timer: f32,
    pub wood: u8,
    pub ore: u8,
    pub out: u8,
    pub fuel: f32,
    /// Baubles offered to a Gremlin or Yeti gatekeeper so far.
    pub offered: u32,
    /// True once a Gremlin or Yeti gatekeeper has been satisfied and turned friendly.
    pub unlocked: bool,
    /// Relays (trampolines & friendly gatekeepers) hold cargo briefly before springing it onward.
    pub pad: VecDeque<PadItem>,
    pub progress: f32,
    pub status: Status,
    /// Seconds since this toybox/relay last launched or produced (for squash/boing kick).
    pub since_output: f32,
    /// 0 = shut (cold), 1 = open (warm & active), for toybox lids.
    pub lid_open: f32,
    /// Seconds left before a just-moved structure works again (no heat, light, work or bounces).
    pub setup: f32,
}

impl Structure {
    fn new(kind: Kind, tile: Tile, dir: Dir) -> Self {
        Self {
            kind,
            tile,
            dir,
            timer: 0.0,
            wood: 0,
            ore: 0,
            out: 0,
            fuel: 0.0,
            offered: 0,
            unlocked: false,
            pad: VecDeque::new(),
            progress: 0.0,
            status: Status::Idle,
            since_output: 9.0,
            lid_open: 0.0,
            setup: 0.0,
        }
    }

    pub fn lit(&self) -> bool {
        match self.kind {
            Kind::Campfire | Kind::Brazier => self.fuel > 0.0 && self.setup <= 0.0,
            Kind::GremlinGate | Kind::YetiGate => self.unlocked,
            _ => false,
        }
    }

    /// True while a just-moved structure is still being set up again.
    pub fn setting_up(&self) -> bool {
        self.setup > 0.0
    }

    pub fn friendly(&self) -> bool {
        self.kind.is_gate() && self.unlocked
    }

    /// True if this structure relays cargo across bounce arcs (trampolines and friendly helpers).
    pub fn is_relay(&self) -> bool {
        self.kind == Kind::Trampoline || self.friendly()
    }

    /// Bounce catch/launch radius of this structure (0 if not a relay).
    pub fn bounce_radius(&self) -> f32 {
        match self.kind {
            Kind::Trampoline => BOUNCE_RADIUS,
            Kind::GremlinGate if self.unlocked => BOUNCE_RADIUS,
            Kind::YetiGate if self.unlocked => YETI_BOUNCE_RADIUS,
            _ => 0.0,
        }
    }

    pub fn demand(&self) -> u32 {
        match self.kind {
            Kind::GremlinGate => GREMLIN_DEMAND,
            Kind::YetiGate => YETI_DEMAND,
            _ => 0,
        }
    }

    /// Whether this structure currently wants to accept `item` as a sink.
    pub fn accepts_sink(&self, item: Item) -> bool {
        match (self.kind, item) {
            (Kind::Campfire | Kind::Brazier, Item::Wood) => true,
            (Kind::Workshop, Item::Wood | Item::Ore) => true,
            (Kind::Sleigh, Item::Bauble) => true,
            (Kind::GremlinGate, Item::Bauble) => !self.unlocked && self.offered < GREMLIN_DEMAND,
            (Kind::YetiGate, Item::Bauble) => !self.unlocked && self.offered < YETI_DEMAND,
            _ => false,
        }
    }

    pub fn heat_radius(&self) -> f32 {
        match self.kind {
            Kind::Campfire if self.fuel > 0.0 => CAMPFIRE_RADIUS,
            Kind::Campfire => EMBER_RADIUS,
            Kind::Brazier if self.lit() => BRAZIER_RADIUS,
            Kind::GremlinGate if self.unlocked => GREMLIN_HEAT_RADIUS,
            Kind::YetiGate if self.unlocked => YETI_HEAT_RADIUS,
            _ => 0.0,
        }
    }

    /// Centre of the structure's footprint.
    pub fn centre(&self) -> Vec2 {
        let (w, d) = self.kind.footprint();
        Vec2::new(self.tile.x as f32 + w as f32 * 0.5, self.tile.z as f32 + d as f32 * 0.5)
    }

    /// The tile within this structure's footprint closest to `from`.
    pub fn nearest_tile(&self, from: Vec2) -> Tile {
        let (w, d) = self.kind.footprint();
        if w == 1 && d == 1 {
            return self.tile;
        }
        let mut best = self.tile;
        let mut best_d = f32::MAX;
        for dz in 0..d {
            for dx in 0..w {
                let t = self.tile.offset(dx, dz);
                let dist = t.center().distance_squared(from);
                if dist < best_d {
                    best_d = dist;
                    best = t;
                }
            }
        }
        best
    }

    /// Front item sitting on a relay pad, if any.
    pub fn item(&self) -> Option<Item> {
        self.pad.front().map(|p| p.item)
    }

    pub fn output_item(&self) -> Option<Item> {
        self.kind.output_item()
    }
}

/// A sagging garland of Christmas lights strung between two fire/gate anchors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightLink {
    pub a: Tile,
    pub b: Tile,
    pub lit: bool,
}

/// A live Starfall meteor streaking across the polar night to spawn a fresh star-ore crater.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallingStar {
    pub start: Vec3,
    pub target: Tile,
    /// 0 at sky entry, 1 at impact.
    pub t: f32,
    pub duration: f32,
    pub zone: u8,
    pub boulders: u8,
    pub amount_each: u8,
}

impl FallingStar {
    pub fn world_pos(&self, world: &World) -> Vec3 {
        let end = world.point(self.target.center()) + Vec3::Y * 0.25;
        let u = self.t.clamp(0.0, 1.0);
        // Slight accelerating streak into the snow.
        let ease = u * u * 0.35 + u * 0.65;
        self.start.lerp(end, ease)
    }
}

/// An item mid-flight in a parabolic arc between structures in the bounce network.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyingItem {
    pub item: Item,
    pub from: Tile,
    pub to: Tile,
    pub from_id: u16,
    pub to_id: u16,
    /// Target sink structure this item is ultimately routed toward.
    pub goal_id: Option<u16>,
    /// 0 at launch, 1 at landing.
    pub t: f32,
    pub duration: f32,
    /// Peak height above the straight segment from `from` to `to`.
    pub arc: f32,
}

impl FlyingItem {
    /// World-space 3D position along the parabolic bounce arc.
    pub fn world_pos(&self, world: &World) -> Vec3 {
        let a = world.point(self.from.center()) + Vec3::Y * 0.24;
        let b = world.point(self.to.center()) + Vec3::Y * 0.24;
        let u = self.t.clamp(0.0, 1.0);
        a.lerp(b, u) + Vec3::Y * (4.0 * u * (1.0 - u) * self.arc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToyKind {
    Nutcracker,
    TinBot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToyState {
    /// Tucked inside the toybox (resting, cold, blocked, or starved).
    Inside,
    /// Marching out across the snow to a pine or fallen star.
    GoingOut,
    /// Chopping wood or chipping star ore.
    Working,
    /// Carrying harvested wood/ore back to the toybox.
    Returning,
}

/// A live clockwork toy belonging to a harvester toybox.
#[derive(Clone, Debug)]
pub struct Toy {
    pub home_id: u16,
    pub home_tile: Tile,
    pub kind: ToyKind,
    pub slot: u8,
    pub state: ToyState,
    pub pos: Vec2,
    pub facing: Vec2,
    pub target_node: Option<u16>,
    pub work_pos: Vec2,
    pub work_timer: f32,
    pub work_duration: f32,
    pub carrying: Option<Item>,
    pub walk_phase: f32,
    pub rest: f32,
}

impl Toy {
    fn new(home_id: u16, home_tile: Tile, kind: ToyKind, slot: u8) -> Self {
        let work_duration = match kind {
            ToyKind::Nutcracker => NUTCRACKER_WORK_SECS,
            ToyKind::TinBot => TINBOT_WORK_SECS,
        };
        Self {
            home_id,
            home_tile,
            kind,
            slot,
            state: ToyState::Inside,
            pos: home_tile.center(),
            facing: Vec2::new(0.0, -1.0),
            target_node: None,
            work_pos: home_tile.center(),
            work_timer: 0.0,
            work_duration,
            carrying: None,
            walk_phase: slot as f32 * 2.1,
            // Stagger the pair so one marches out right away and the second follows on beat.
            rest: if slot == 0 { 0.05 } else { 1.35 },
        }
    }

    pub fn work_progress(&self) -> f32 {
        (self.work_timer / self.work_duration.max(0.01)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Playing,
    Won,
    /// Dawn broke after the twelfth night with the Sleigh still in the snow.
    Dawn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    None,
    Walk(Vec2),
    /// Walk to a tile and use whatever is on it until there is nothing left to do.
    Use(Tile),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Chop,
    Mine,
    Hand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildError {
    OutOfBounds,
    BadGround,
    Occupied,
    TooFar,
    NeedWood,
    NeedOre,
    ZoneLocked,
    /// The elf froze and is still thawing by the campfire: its hands are as numb as its feet.
    Thawing,
}

impl BuildError {
    pub fn message(self) -> &'static str {
        match self {
            BuildError::OutOfBounds | BuildError::BadGround => "Too steep, rocky, or icy to place here",
            BuildError::Occupied => "Something is already there",
            BuildError::TooFar => "Too far away \u{2014} walk closer",
            BuildError::NeedWood => "Not enough wood",
            BuildError::NeedOre => "Not enough star ore",
            BuildError::ZoneLocked => "Pass is still locked \u{2014} satisfy the gatekeeper first",
            BuildError::Thawing => "Still thawing out by the fire",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Chop {
        tile: Tile,
    },
    Mine {
        tile: Tile,
    },
    /// A node's look changed (felled, regrown, mined, or spawned by Starfall).
    NodeChanged {
        tile: Tile,
    },
    /// The player put an item into a structure.
    Gave {
        tile: Tile,
        item: Item,
    },
    /// The player took an item out of a structure.
    Took {
        tile: Tile,
        item: Item,
    },
    Built {
        tile: Tile,
        kind: Kind,
    },
    Moved {
        from: Tile,
        to: Tile,
        kind: Kind,
    },
    Removed {
        tile: Tile,
        kind: Kind,
    },
    /// A toybox finished harvesting or crafting something.
    Produced {
        tile: Tile,
        item: Item,
    },
    /// A relay launched an item into the air.
    Bounce {
        from: Tile,
        to: Tile,
        item: Item,
    },
    /// A Bauble was offered to a Gremlin or Yeti gatekeeper.
    GateOffered {
        tile: Tile,
        kind: Kind,
        offered: u32,
        demand: u32,
    },
    /// A Gremlin or Yeti gatekeeper's demands were satisfied — the pass opens and they turn friendly!
    GateOpened {
        tile: Tile,
        kind: Kind,
    },
    /// The elf bumped against a locked pass barrier.
    GateBlocked {
        zone: u8,
    },
    /// A Starfall meteor began streaking across the night sky.
    StarfallStarted {
        target: Tile,
        zone: u8,
    },
    /// A Starfall meteor crashed into the snow and spawned glowing star ore.
    StarfallLanded {
        tile: Tile,
        zone: u8,
        boulders: u8,
    },
    Delivered {
        total: u32,
        by_hand: bool,
    },
    PocketsFull {
        item: Item,
    },
    FireLow {
        tile: Tile,
    },
    FireOut {
        tile: Tile,
    },
    Blackout,
    /// A new night began: the whole valley just got colder.
    Nightfall {
        night: u32,
        kind: NightKind,
    },
    /// The North Wind left two gifts to choose between.
    GiftOffered,
    GiftTaken {
        gift: Gift,
    },
    Won,
    /// The twelfth night ended before the Sleigh could fly.
    Dawn,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub wood_by_hand: u32,
    pub wood_by_toy: u32,
    pub ore_by_hand: u32,
    pub ore_by_toy: u32,
    pub baubles_by_hand: u32,
    pub bounces: u32,
    pub built: u32,
    pub blackouts: u32,
    pub starfalls: u32,
    /// Elapsed seconds when the sleigh ignited and lifted off.
    pub clear_secs: f32,
    /// The night the sleigh lifted off on (0 until it does).
    pub clear_night: u32,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub pos: Vec2,
    pub vel: Vec2,
    /// Unit vector the elf faces.
    pub facing: Vec2,
    pub warmth: f32,
    pub wood: u32,
    pub ore: u32,
    pub baubles: u32,
    pub action: Option<Action>,
    /// Progress through the current chop/mine/hand-over, 0..1.
    pub action_t: f32,
    pub in_warmth: bool,
    /// True while walking a lit Christmas-light garland (faster going).
    pub on_lights: bool,
    /// Seconds left thawing by the campfire after freezing; the elf can do nothing until it runs out.
    pub thaw: f32,
    /// Pocket-size multiplier (Deep Pockets doubles it).
    pub pockets: u32,
}

impl Player {
    pub fn count(&self, item: Item) -> u32 {
        match item {
            Item::Wood => self.wood,
            Item::Ore => self.ore,
            Item::Bauble => self.baubles,
        }
    }

    fn slot(&mut self, item: Item) -> &mut u32 {
        match item {
            Item::Wood => &mut self.wood,
            Item::Ore => &mut self.ore,
            Item::Bauble => &mut self.baubles,
        }
    }

    pub fn cap(&self, item: Item) -> u32 {
        self.pockets
            * match item {
                Item::Wood => WOOD_CAP,
                Item::Ore => ORE_CAP,
                Item::Bauble => BAUBLE_CAP,
            }
    }

    pub fn room(&self, item: Item) -> bool {
        self.count(item) < self.cap(item)
    }
}

const NO_ID: u16 = u16::MAX;

#[derive(Clone, Debug)]
pub struct Sim {
    pub world: World,
    pub player: Player,
    pub phase: Phase,
    /// Elapsed seconds in the endless polar night.
    pub time: f32,
    pub delivered: u32,
    pub goal: Goal,
    pub events: Vec<Event>,
    pub stats: Stats,
    pub sleigh_tile: Tile,
    pub campfire_tile: Tile,
    pub gremlin_tile: Tile,
    pub yeti_tile: Tile,
    /// True whenever a connected chain of lit Christmas lights reaches the Yeti Crossing from camp.
    pub yeti_lit: bool,
    structures: Vec<Option<Structure>>,
    grid: Vec<u16>,
    free_ids: Vec<u16>,
    toys: Vec<Toy>,
    flying: Vec<FlyingItem>,
    falling_stars: Vec<FallingStar>,
    heat: Vec<(Vec2, f32)>,
    light_links: Vec<LightLink>,
    warm_segments: Vec<(Vec2, Vec2)>,
    starfall_stage: u8,
    starfall_timer: f32,
    starfall_salt: u64,
    rescue_starfall_cd: f32,
    gate_warn_cd: f32,
    night: u32,
    calendar: [NightKind; NIGHTS as usize],
    /// True once tonight's midnight Starfall has fallen (Falling Stars nights only).
    midnight_star: bool,
    /// Lasting gifts taken so far, in the order they were chosen.
    gifts: Vec<Gift>,
    /// The two gifts on offer right now, if the North Wind has called.
    gift_offer: Option<[Gift; 2]>,
    /// Nightfalls whose gift has not been chosen yet (they queue; none is ever lost).
    gifts_waiting: u32,
    gift_rolls: u64,
    /// True while the campfire is down to embers: warm enough for an elf, not for clockwork.
    embers: bool,
    move_input: Vec2,
    use_held: bool,
    /// What the hands are busy with, and for how long.
    use_target: Option<Tile>,
    use_timer: f32,
    /// True when the current Sleigh interaction started empty-handed (withdrawing baubles).
    sleigh_take: bool,
    full_warned: bool,
    /// Waypoints still to walk, last one first.
    path: Vec<Vec2>,
    path_valid: bool,
    stuck_timer: f32,
    /// How many times in a row the elf has been wedged on the way to the current goal.
    stuck_count: u8,
    /// The closest the elf was to its goal the last time it got wedged.
    stuck_best: f32,
    stuck_anchor: Vec2,
    sidestep: f32,
    side_sign: f32,
    regrown: Vec<Tile>,
}

impl Sim {
    pub fn new(seed: u64) -> Self {
        let world = World::generate(seed);
        let camp = world.camp;
        let sleigh_tile = camp.offset(-1, -3);
        let campfire_tile = camp.offset(0, 1);
        let gremlin_tile = world.gremlin_tile;
        let yeti_tile = world.yeti_tile;
        let gremlin_dir = Dir::nearest(camp.center() - gremlin_tile.center());
        let yeti_dir = Dir::nearest(camp.center() - yeti_tile.center());

        let mut sim = Sim {
            player: Player {
                pos: camp.offset(0, 2).center() + Vec2::new(0.9, 0.3),
                vel: Vec2::ZERO,
                facing: Vec2::new(0.0, -1.0),
                warmth: 100.0,
                wood: 0,
                ore: 0,
                baubles: 0,
                action: None,
                action_t: 0.0,
                in_warmth: true,
                on_lights: false,
                thaw: 0.0,
                pockets: 1,
            },
            world,
            phase: Phase::Playing,
            time: 0.0,
            delivered: 0,
            goal: Goal::None,
            events: Vec::new(),
            stats: Stats::default(),
            sleigh_tile,
            campfire_tile,
            gremlin_tile,
            yeti_tile,
            yeti_lit: false,
            structures: Vec::new(),
            grid: vec![NO_ID; (MAP * MAP) as usize],
            free_ids: Vec::new(),
            toys: Vec::new(),
            flying: Vec::new(),
            falling_stars: Vec::new(),
            heat: Vec::new(),
            light_links: Vec::new(),
            warm_segments: Vec::new(),
            starfall_stage: 0,
            starfall_timer: 0.0,
            starfall_salt: 1,
            rescue_starfall_cd: 0.0,
            gate_warn_cd: 0.0,
            night: 1,
            calendar: night_calendar(seed),
            midnight_star: false,
            gifts: Vec::new(),
            gift_offer: None,
            gifts_waiting: 0,
            gift_rolls: 0,
            embers: false,
            move_input: Vec2::ZERO,
            use_held: false,
            use_target: None,
            use_timer: 0.0,
            sleigh_take: false,
            full_warned: false,
            path: Vec::new(),
            path_valid: false,
            stuck_timer: 0.0,
            stuck_count: 0,
            stuck_best: f32::MAX,
            stuck_anchor: Vec2::ZERO,
            sidestep: 0.0,
            side_sign: 1.0,
            regrown: Vec::new(),
        };
        sim.place(Structure::new(Kind::Sleigh, sleigh_tile, Dir::S));
        let mut fire = Structure::new(Kind::Campfire, campfire_tile, Dir::S);
        fire.fuel = 9.0;
        sim.place(fire);
        sim.place(Structure::new(Kind::GremlinGate, gremlin_tile, gremlin_dir));
        sim.place(Structure::new(Kind::YetiGate, yeti_tile, yeti_dir));
        sim.rebuild_heat();
        sim
    }

    // ---------------------------------------------------------------- queries

    pub fn gremlin(&self) -> &Structure {
        self.structure_at(self.gremlin_tile).expect("gremlin gate")
    }

    pub fn yeti(&self) -> &Structure {
        self.structure_at(self.yeti_tile).expect("yeti gate")
    }

    pub fn gremlin_unlocked(&self) -> bool {
        self.gremlin().unlocked
    }

    pub fn yeti_unlocked(&self) -> bool {
        self.yeti().unlocked
    }

    /// Highest spatial ring currently open to the elf (0 = Inner, 1 = Mid-Valley, 2 = Outer Basin).
    pub fn unlocked_zone(&self) -> u8 {
        if self.yeti_unlocked() {
            2
        } else if self.gremlin_unlocked() {
            1
        } else {
            0
        }
    }

    /// 0..1 overall spatial progression across the endless night (drives sky aurora shifts).
    pub fn spatial_progress(&self) -> f32 {
        let gate_p = (self.gremlin_unlocked() as u8 + self.yeti_unlocked() as u8) as f32 * 0.28;
        let sleigh_p = (self.delivered as f32 / BAUBLES_GOAL as f32).min(1.0) * 0.44;
        (gate_p + sleigh_p).clamp(0.0, 1.0)
    }

    pub fn tile_unlocked(&self, tile: Tile) -> bool {
        self.world.zone_of(tile.center()) <= self.unlocked_zone()
    }

    /// The night the run is in (1-based; it keeps counting past the twelfth).
    pub fn night(&self) -> u32 {
        self.night
    }

    /// 0..1 through the current night.
    pub fn night_progress(&self) -> f32 {
        (self.time / NIGHT_SECS).fract()
    }

    /// What kind of night `night` is (1-based; anything past the twelfth is the Longest).
    pub fn night_kind(&self, night: u32) -> NightKind {
        match night {
            0 => NightKind::Still,
            n => self.calendar.get(n as usize - 1).copied().unwrap_or(NightKind::Longest),
        }
    }

    /// Tonight's weather.
    pub fn tonight(&self) -> NightKind {
        self.night_kind(self.night)
    }

    /// Tomorrow night's weather, if there is a tomorrow night.
    pub fn forecast(&self) -> Option<NightKind> {
        (self.night < NIGHTS).then(|| self.night_kind(self.night + 1))
    }

    /// Make tonight (and only tonight) a night of `kind`: for tests and the sandbox.
    pub fn set_tonight(&mut self, kind: NightKind) {
        if let Some(slot) = self.calendar.get_mut(self.night as usize - 1) {
            *slot = kind;
        }
        self.rebuild_heat();
    }

    /// Replace the whole calendar: for tests that want the weather out of the way.
    pub fn set_calendar(&mut self, calendar: [NightKind; NIGHTS as usize]) {
        self.calendar = calendar;
        self.rebuild_heat();
    }

    /// Speed multiplier the sky gives every toy tonight.
    pub fn aurora_speed(&self) -> f32 {
        if self.tonight() == NightKind::Aurora {
            AURORA_SPEED
        } else {
            1.0
        }
    }

    /// How much harder the cold bites tonight than on the first night.
    pub fn night_chill(&self) -> f32 {
        1.0 + NIGHT_CHILL_STEP * (self.night.min(NIGHTS) - 1) as f32
    }

    /// The medal a lift-off right now would earn.
    pub fn medal(&self) -> Option<Medal> {
        Medal::for_night(self.night)
    }

    /// Warmth lost per second out in the open at `pos`. Deeper rings and later nights bite harder.
    pub fn chill_at(&self, pos: Vec2) -> f32 {
        let coat = if self.has_gift(Gift::FurCoat) {
            FUR_COAT_CHILL
        } else {
            1.0
        };
        let frost = if self.tonight().frost() { BITTER_CHILL } else { 1.0 };
        ZONE_CHILL[self.world.zone_of(pos).min(2) as usize] * self.night_chill() * coat * frost
    }

    /// Seconds left until dawn ends the run.
    pub fn secs_to_dawn(&self) -> f32 {
        (DAWN_SECS - self.time).max(0.0)
    }

    /// Lasting gifts taken so far, in the order they were chosen.
    pub fn gifts(&self) -> &[Gift] {
        &self.gifts
    }

    pub fn has_gift(&self, gift: Gift) -> bool {
        self.gifts.contains(&gift)
    }

    /// The two gifts waiting to be chosen between, if any.
    pub fn gift_offer(&self) -> Option<[Gift; 2]> {
        self.gift_offer
    }

    /// How many nightfall gifts are waiting to be chosen (the one on offer included).
    pub fn gifts_waiting(&self) -> u32 {
        self.gifts_waiting
    }

    /// How fast the elf walks on open snow.
    pub fn walk_speed(&self) -> f32 {
        WALK_SPEED
            * if self.has_gift(Gift::Snowshoes) {
                SNOWSHOES_SPEED
            } else {
                1.0
            }
    }

    /// Walking-speed multiplier under a lit garland.
    pub fn road_boost(&self) -> f32 {
        if self.has_gift(Gift::TinselRoads) {
            TINSEL_ROAD_BOOST
        } else {
            LIGHT_ROAD_BOOST
        }
    }

    /// Seconds one log lasts in a fire of `kind`.
    pub fn burn_secs(&self, kind: Kind) -> f32 {
        let base = if kind == Kind::Brazier {
            BRAZIER_BURN_SECS
        } else {
            BURN_SECS
        };
        let seasoned = if self.has_gift(Gift::SeasonedLogs) {
            SEASONED_BURN
        } else {
            1.0
        };
        let frost = if self.tonight().frost() { BITTER_BURN } else { 1.0 };
        base * seasoned / frost
    }

    /// How far `s` throws its warmth right now (0 if it gives none).
    pub fn glow_radius(&self, s: &Structure) -> f32 {
        let r = s.heat_radius();
        if !s.kind.is_fire() || s.fuel <= 0.0 || r <= 0.0 {
            return r;
        }
        let r = if self.has_gift(Gift::SeasonedLogs) {
            r + SEASONED_GLOW
        } else {
            r
        };
        if self.tonight() == NightKind::Whiteout {
            (r - WHITEOUT_GLOW_LOSS).max(WHITEOUT_MIN_GLOW)
        } else {
            r
        }
    }

    /// Seconds a Teddy Toybox takes over one Bauble (before the Gremlin's boost).
    pub fn workshop_secs(&self) -> f32 {
        WORKSHOP_SECS
            / if self.has_gift(Gift::SilverThimble) {
                SILVER_THIMBLE_SPEED
            } else {
                1.0
            }
    }

    /// Is the campfire down to embers? They keep an elf warm, but no toybox runs on them.
    pub fn embers(&self) -> bool {
        self.embers
    }

    /// Is `pos` warm enough to keep clockwork wound? Like [`Self::is_warm`], but the campfire's
    /// embers do not count: a toyshop needs a fire that is actually burning.
    pub fn winds_toys(&self, pos: Vec2) -> bool {
        if !self.embers {
            return self.is_warm(pos);
        }
        let camp = self.campfire_tile.center();
        self.heat
            .iter()
            .any(|(c, r)| *c != camp && c.distance_squared(pos) <= r * r)
            || self.on_lit_path(pos)
    }

    /// Is `pos` on the trodden snow under a lit Christmas-light garland?
    pub fn on_lit_path(&self, pos: Vec2) -> bool {
        let r2 = LIGHT_CORRIDOR_RADIUS * LIGHT_CORRIDOR_RADIUS;
        self.warm_segments
            .iter()
            .any(|&(a, b)| point_segment_dist_sq(pos, a, b) <= r2)
    }

    /// Warmth lost per second at the elf's current position.
    pub fn chill(&self) -> f32 {
        self.chill_at(self.player.pos)
    }

    pub fn structure_id_at(&self, tile: Tile) -> Option<u16> {
        if !tile.in_bounds() {
            return None;
        }
        let id = self.grid[tile.idx()];
        (id != NO_ID).then_some(id)
    }

    pub fn structure_at(&self, tile: Tile) -> Option<&Structure> {
        self.structure_id_at(tile)
            .and_then(|id| self.structures[id as usize].as_ref())
    }

    pub fn structures(&self) -> impl Iterator<Item = &Structure> {
        self.structures.iter().flatten()
    }

    pub fn toys(&self) -> &[Toy] {
        &self.toys
    }

    pub fn flying(&self) -> &[FlyingItem] {
        &self.flying
    }

    pub fn falling_stars(&self) -> &[FallingStar] {
        &self.falling_stars
    }

    pub fn light_links(&self) -> &[LightLink] {
        &self.light_links
    }

    pub fn campfire(&self) -> &Structure {
        self.structure_at(self.campfire_tile).expect("campfire")
    }

    /// Heat sources as `(centre, radius)`, refreshed every step.
    pub fn heat_sources(&self) -> &[(Vec2, f32)] {
        &self.heat
    }

    /// Speed multiplier at `pos` from the friendly Gremlin Tinker's aura.
    pub fn gremlin_speed_at(&self, pos: Vec2) -> f32 {
        if self.gremlin_unlocked() && pos.distance(self.gremlin_tile.center()) <= GREMLIN_HEAT_RADIUS {
            GREMLIN_BOOST
        } else {
            1.0
        }
    }

    pub fn is_warm(&self, pos: Vec2) -> bool {
        self.heat.iter().any(|(c, r)| c.distance_squared(pos) <= r * r) || self.on_lit_path(pos)
    }

    /// Distance to the nearest warm spot (0 if already warm) and the point to head for.
    pub fn nearest_warmth(&self, pos: Vec2) -> Option<(f32, Vec2)> {
        let mut best: Option<(f32, Vec2)> = self
            .heat
            .iter()
            .map(|&(c, r)| ((c.distance(pos) - r).max(0.0), c))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        for &(a, b) in &self.warm_segments {
            let p = closest_point_on_segment(pos, a, b);
            let gap = (pos.distance(p) - LIGHT_CORRIDOR_RADIUS).max(0.0);
            if best.is_none_or(|(bg, _)| gap < bg) {
                best = Some((gap, p));
            }
        }
        best
    }

    /// Light-anchor tiles a hypothetical Brazier placed at `tile` would string Christmas lights to,
    /// paired with whether that anchor is already connected/lit.
    pub fn light_preview_links(&self, tile: Tile) -> Vec<(Tile, bool)> {
        self.light_preview_links_ignoring(tile, None)
    }

    /// Like [`Self::light_preview_links`], optionally ignoring an existing structure at `ignore`
    /// (used while dragging a Brazier to a new tile).
    pub fn light_preview_links_ignoring(&self, tile: Tile, ignore: Option<Tile>) -> Vec<(Tile, bool)> {
        let c = tile.center();
        self.structures()
            .filter(|s| s.kind.is_light_anchor() && s.tile != tile && Some(s.tile) != ignore)
            .filter(|s| s.centre().distance(c) <= LIGHT_CHAIN_RADIUS)
            .map(|s| (s.tile, s.lit() || s.kind == Kind::YetiGate))
            .collect()
    }

    /// Is anything standing on this tile (structure, tree or boulder)?
    pub fn occupied(&self, tile: Tile) -> bool {
        self.structure_id_at(tile).is_some() || self.world.node_id_at(tile).is_some()
    }

    /// Could a toybox or brazier go here, ignoring reach and cost?
    pub fn site_free(&self, tile: Tile) -> bool {
        self.world.buildable_ground(tile) && !self.occupied(tile) && self.tile_unlocked(tile)
    }

    /// Could a trampoline go here? Trampolines cope with slopes and lake ice; only bare rock,
    /// ridge walls, and locked zones stop them.
    pub fn trampoline_free(&self, tile: Tile) -> bool {
        self.world.trampoline_ground(tile) && !self.occupied(tile) && self.tile_unlocked(tile)
    }

    /// Whether two structures can exchange cargo through a trampoline or friendly-helper bounce.
    fn structures_within_bounce(a: &Structure, b: &Structure) -> Option<(Tile, Tile, f32)> {
        let radius = a.bounce_radius().max(b.bounce_radius());
        if radius <= 0.0 {
            return None;
        }
        let ta = a.nearest_tile(b.centre());
        let tb = b.nearest_tile(a.centre());
        let d = ta.center().distance(tb.center());
        (d <= radius).then_some((ta, tb, d))
    }

    /// Whether a producer touches a sink closely enough for a direct hand-off without a relay.
    fn can_direct_handoff(producer: &Structure, sink: &Structure) -> bool {
        let tb = sink.nearest_tile(producer.tile.center());
        producer.tile.cheb(tb) <= 1
    }

    /// Structures that would connect to a hypothetical `kind` placed at `tile`, for build previews.
    pub fn bounce_links_for(&self, kind: Kind, tile: Tile) -> Vec<(Tile, Tile, Kind)> {
        self.bounce_links_for_ignoring(kind, tile, None)
    }

    /// Like [`Self::bounce_links_for`], optionally ignoring an existing structure at `ignore`
    /// (used while dragging a building to a new tile).
    pub fn bounce_links_for_ignoring(&self, kind: Kind, tile: Tile, ignore: Option<Tile>) -> Vec<(Tile, Tile, Kind)> {
        let mut links = Vec::new();
        let probe = Structure::new(kind, tile, Dir::N);
        for s in self.structures() {
            if s.tile == tile || Some(s.tile) == ignore {
                continue;
            }
            if let Some((ta, tb, _)) = Self::structures_within_bounce(&probe, s) {
                links.push((ta, tb, s.kind));
            } else if kind.is_producer()
                && kind.output_item().is_some_and(|it| s.accepts_sink(it))
                && Self::can_direct_handoff(&probe, s)
            {
                links.push((tile, s.nearest_tile(tile.center()), s.kind));
            } else if s.kind.is_producer()
                && s.kind.output_item().is_some_and(|it| probe.accepts_sink(it))
                && Self::can_direct_handoff(s, &probe)
            {
                links.push((s.tile, tile, s.kind));
            }
        }
        links
    }

    /// All undirected links involving at least one active relay, for rendering the bounce network.
    pub fn active_network_links(&self) -> Vec<(Tile, Tile)> {
        self.active_network_links_ignoring(None)
    }

    /// Like [`Self::active_network_links`], optionally hiding links attached to `ignore`.
    pub fn active_network_links_ignoring(&self, ignore: Option<Tile>) -> Vec<(Tile, Tile)> {
        let mut links = Vec::new();
        for (i, slot) in self.structures.iter().enumerate() {
            let Some(a) = slot.as_ref() else {
                continue;
            };
            if Some(a.tile) == ignore {
                continue;
            }
            for b in self.structures[i + 1..].iter().flatten() {
                if Some(b.tile) == ignore {
                    continue;
                }
                if let Some((ta, tb, _)) = Self::structures_within_bounce(a, b) {
                    links.push((ta, tb));
                }
            }
        }
        links
    }

    /// Structures linked to whatever sits on `tile` (for inspection tooltips).
    pub fn linked_structures(&self, tile: Tile) -> Vec<(Tile, Kind)> {
        let Some(id) = self.structure_id_at(tile) else {
            return Vec::new();
        };
        let Some(a) = self.structures[id as usize].as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (j, slot) in self.structures.iter().enumerate() {
            if j == id as usize {
                continue;
            }
            let Some(b) = slot.as_ref() else {
                continue;
            };
            let connected = Self::structures_within_bounce(a, b).is_some()
                || (a.kind.is_producer()
                    && a.kind.output_item().is_some_and(|it| b.accepts_sink(it))
                    && Self::can_direct_handoff(a, b))
                || (b.kind.is_producer()
                    && b.kind.output_item().is_some_and(|it| a.accepts_sink(it))
                    && Self::can_direct_handoff(b, a));
            if connected {
                out.push((b.tile, b.kind));
            }
        }
        out
    }

    /// Whether any compatible storage/sink is topologically reachable from `tile` for `item`
    /// (ignoring whether those sinks are currently full).
    pub fn has_route_from_tile(&self, tile: Tile, item: Item) -> bool {
        let Some(start_id) = self.structure_id_at(tile) else {
            return false;
        };
        self.has_route_from(start_id, item)
    }

    fn has_route_from(&self, start_id: u16, item: Item) -> bool {
        let n = self.structures.len();
        let Some(start) = self.structures.get(start_id as usize).and_then(|s| s.as_ref()) else {
            return false;
        };
        let mut seen = vec![false; n];
        let mut queue = VecDeque::new();
        seen[start_id as usize] = true;
        queue.push_back(start_id);
        while let Some(u) = queue.pop_front() {
            let Some(us) = self.structures[u as usize].as_ref() else {
                continue;
            };
            if u != start_id && !us.is_relay() {
                continue;
            }
            for (v, slot) in self.structures.iter().enumerate() {
                if seen[v] {
                    continue;
                }
                let Some(vs) = slot.as_ref() else {
                    continue;
                };
                let direct = u == start_id
                    && start.kind.is_producer()
                    && vs.accepts_sink(item)
                    && Self::can_direct_handoff(start, vs);
                let bounce =
                    Self::structures_within_bounce(us, vs).is_some() && (vs.is_relay() || vs.accepts_sink(item));
                if !direct && !bounce {
                    continue;
                }
                if vs.accepts_sink(item) && v != start_id as usize {
                    return true;
                }
                if vs.is_relay() {
                    seen[v] = true;
                    queue.push_back(v as u16);
                }
            }
        }
        false
    }

    /// Peak height for a parabolic bounce from `from` to `to`, high enough to sail over pines and ridges.
    pub fn bounce_arc_height(&self, from: Tile, to: Tile) -> f32 {
        let dist = from.center().distance(to.center()).max(1.0);
        let a = self.world.tile_height(from) + 0.24;
        let b = self.world.tile_height(to) + 0.24;
        let samples = (dist.ceil() as i32 * 2).max(2);
        let mut max_bump = 0.0f32;
        for i in 1..samples {
            let u = i as f32 / samples as f32;
            let p = from.center().lerp(to.center(), u);
            let line_y = a + (b - a) * u;
            let ground_y = self.world.height_at(p);
            let tree_top = if self
                .world
                .node_at(Tile::of(p))
                .is_some_and(|n| n.kind == NodeKind::Pine && n.amount > 0)
            {
                1.35
            } else {
                0.0
            };
            max_bump = max_bump.max((ground_y + tree_top) - line_y);
        }
        (0.95 + dist * 0.36).max(max_bump + 0.7)
    }

    pub fn can_build(&self, kind: Kind, tile: Tile) -> Result<(), BuildError> {
        if self.player.thaw > 0.0 {
            return Err(BuildError::Thawing);
        }
        if !tile.in_bounds() {
            return Err(BuildError::OutOfBounds);
        }
        if !self.tile_unlocked(tile) {
            return Err(BuildError::ZoneLocked);
        }
        let ground_ok = if kind == Kind::Trampoline {
            self.world.trampoline_ground(tile)
        } else {
            self.world.buildable_ground(tile)
        };
        if !ground_ok {
            return Err(BuildError::BadGround);
        }
        if self.occupied(tile) {
            return Err(BuildError::Occupied);
        }
        let (wood, ore) = kind.cost();
        if self.player.wood < wood {
            return Err(BuildError::NeedWood);
        }
        if self.player.ore < ore {
            return Err(BuildError::NeedOre);
        }
        if tile.center().distance(self.player.pos) > BUILD_REACH {
            return Err(BuildError::TooFar);
        }
        Ok(())
    }

    /// Whether a player-built structure on `from` can be dragged to `to`.
    pub fn can_move(&self, from: Tile, to: Tile) -> Result<(), BuildError> {
        let Some(s) = self.structure_at(from) else {
            return Err(BuildError::BadGround);
        };
        if !s.kind.is_movable() {
            return Err(BuildError::BadGround);
        }
        if self.player.thaw > 0.0 {
            return Err(BuildError::Thawing);
        }
        if from == to {
            return Ok(());
        }
        if !to.in_bounds() {
            return Err(BuildError::OutOfBounds);
        }
        if !self.tile_unlocked(to) {
            return Err(BuildError::ZoneLocked);
        }
        let ground_ok = if s.kind == Kind::Trampoline {
            self.world.trampoline_ground(to)
        } else {
            self.world.buildable_ground(to)
        };
        if !ground_ok {
            return Err(BuildError::BadGround);
        }
        if self.occupied(to) {
            return Err(BuildError::Occupied);
        }
        // The elf carries it: both ends have to be within reach.
        if from.center().distance(self.player.pos) > BUILD_REACH || to.center().distance(self.player.pos) > BUILD_REACH
        {
            return Err(BuildError::TooFar);
        }
        Ok(())
    }

    /// Whether the thing on `tile` can be packed up from where the elf stands.
    pub fn can_remove(&self, tile: Tile) -> Result<(), BuildError> {
        let Some(s) = self.structure_at(tile) else {
            return Err(BuildError::BadGround);
        };
        if !s.kind.is_movable() {
            return Err(BuildError::BadGround);
        }
        if self.player.thaw > 0.0 {
            return Err(BuildError::Thawing);
        }
        if s.centre().distance(self.player.pos) > BUILD_REACH {
            return Err(BuildError::TooFar);
        }
        Ok(())
    }

    /// The thing within arm's reach the elf would use right now (nearest, biased to in front).
    pub fn focus(&self) -> Option<Tile> {
        let here = Tile::of(self.player.pos);
        let mut best: Option<(f32, Tile)> = None;
        for dz in -2..=2 {
            for dx in -2..=2 {
                let t = here.offset(dx, dz);
                if !self.usable(t) {
                    continue;
                }
                let to = t.center() - self.player.pos;
                let d = to.length();
                if d > USE_REACH {
                    continue;
                }
                let score = d - 0.45 * to.normalize_or_zero().dot(self.player.facing);
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, t));
                }
            }
        }
        best.map(|(_, t)| t)
    }

    /// Is there something on this tile the elf can interact with?
    pub fn usable(&self, tile: Tile) -> bool {
        if !self.tile_unlocked(tile) {
            return false;
        }
        if let Some(n) = self.world.node_at(tile) {
            return n.amount > 0;
        }
        match self.structure_at(tile) {
            Some(s) if s.kind == Kind::Trampoline => !s.pad.is_empty(),
            Some(s) if s.kind.is_gate() => !s.unlocked || !s.pad.is_empty(),
            Some(s) if s.kind == Kind::Sleigh => self.player.baubles > 0 || self.delivered > 0,
            Some(_) => true,
            None => false,
        }
    }

    // --------------------------------------------------------------- commands

    /// Free movement (keyboard / stick). Any push cancels a tap-to-walk goal.
    pub fn set_input(&mut self, move_dir: Vec2, use_held: bool) {
        self.move_input = move_dir.clamp_length_max(1.0);
        self.use_held = use_held;
        if self.move_input.length_squared() > 1e-4 || use_held {
            self.goal = Goal::None;
        }
    }

    pub fn set_goal(&mut self, goal: Goal) {
        // A walk target that only drifted a little is the same errand.
        if let (Goal::Walk(a), Goal::Walk(b)) = (self.goal, goal)
            && a.distance(b) < 0.6
        {
            return;
        }
        let goal = match goal {
            Goal::Walk(p) => Goal::Walk(self.world.clamp_walk(p)),
            other => other,
        };
        if self.goal != goal {
            self.goal = goal;
            self.path_valid = false;
            self.stuck_timer = 0.0;
            self.stuck_count = 0;
            self.stuck_best = f32::MAX;
            self.stuck_anchor = self.player.pos;
            self.sidestep = 0.0;
        }
    }

    /// Pick a natural cosmetic facing direction for a structure placed at `tile`.
    pub fn preview_dir(&self, kind: Kind, tile: Tile) -> Dir {
        let c = tile.center();
        match kind {
            Kind::Workshop => {
                if let Some(sleigh) = self.structure_at(self.sleigh_tile) {
                    let near = sleigh.nearest_tile(c);
                    if tile.cheb(near) <= 1 {
                        return Dir::nearest(near.center() - c);
                    }
                }
                Dir::S
            }
            Kind::NutcrackerBox | Kind::MinerBox => {
                let nearest_pad = self
                    .structures()
                    .filter(|s| s.is_relay())
                    .map(|s| (s.tile.center().distance(c), s.tile.center(), s.bounce_radius()))
                    .filter(|(d, _, r)| *d <= *r)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, p, _)| p);
                let aim = nearest_pad.unwrap_or_else(|| self.campfire_tile.center());
                Dir::nearest(aim - c)
            }
            _ => Dir::N,
        }
    }

    /// Take one of the two gifts on offer (`0` or `1`). Returns what was taken.
    pub fn choose_gift(&mut self, which: usize) -> Option<Gift> {
        if self.phase != Phase::Playing {
            return None;
        }
        let gift = *self.gift_offer?.get(which)?;
        self.gift_offer = None;
        self.gifts_waiting = self.gifts_waiting.saturating_sub(1);
        self.grant_gift(gift);
        self.events.push(Event::GiftTaken { gift });
        self.roll_gift_offer();
        Some(gift)
    }

    /// Hand the elf a gift outright, offer or no offer.
    pub fn grant_gift(&mut self, gift: Gift) {
        match gift {
            Gift::ShootingStar => {
                let amount = [4, 5, 8][self.unlocked_zone() as usize];
                for zone in (0..=self.unlocked_zone()).rev() {
                    if self.trigger_starfall(zone, 3, amount).is_some() {
                        break;
                    }
                }
            }
            Gift::YuleLog => {
                self.player.wood = self.player.wood.max(self.player.cap(Item::Wood));
                for s in self.structures.iter_mut().flatten() {
                    if s.kind.is_fire() {
                        s.fuel = FUEL_CAP;
                    }
                }
                self.rebuild_heat();
            }
            lasting if self.has_gift(lasting) => {}
            lasting => {
                self.gifts.push(lasting);
                if lasting == Gift::DeepPockets {
                    self.player.pockets = 2;
                }
            }
        }
    }

    /// Put the next waiting gift on offer: two different gifts, never a lasting one already taken.
    fn roll_gift_offer(&mut self) {
        if self.gift_offer.is_some() || self.gifts_waiting == 0 {
            return;
        }
        let mut pool: Vec<Gift> = Gift::LASTING
            .into_iter()
            .filter(|g| !self.has_gift(*g))
            .chain(Gift::INSTANT)
            .collect();
        let mut rng = Rng::new(self.world.seed ^ 0x61F7_5EED ^ self.gift_rolls.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        self.gift_rolls += 1;
        let a = pool.swap_remove((rng.next_u64() % pool.len() as u64) as usize);
        let b = pool.swap_remove((rng.next_u64() % pool.len() as u64) as usize);
        self.gift_offer = Some([a, b]);
        self.events.push(Event::GiftOffered);
    }

    pub fn build(&mut self, kind: Kind, tile: Tile) -> Result<(), BuildError> {
        self.can_build(kind, tile)?;
        let (wood, ore) = kind.cost();
        self.player.wood -= wood;
        self.player.ore -= ore;
        let dir = self.preview_dir(kind, tile);
        let id = self.place(Structure::new(kind, tile, dir));
        if matches!(kind, Kind::NutcrackerBox | Kind::MinerBox) {
            let toy_kind = if kind == Kind::NutcrackerBox {
                ToyKind::Nutcracker
            } else {
                ToyKind::TinBot
            };
            for slot in 0..TOYS_PER_BOX {
                self.toys.push(Toy::new(id, tile, toy_kind, slot));
            }
        }
        self.stats.built += 1;
        self.events.push(Event::Built { tile, kind });
        self.rebuild_heat();
        Ok(())
    }

    /// Relocate a player-built toybox, brazier, or trampoline to `to`, keeping its fuel, stock,
    /// relay pad, and wind-up toys intact.
    pub fn move_structure(&mut self, from: Tile, to: Tile) -> Result<(), BuildError> {
        self.can_move(from, to)?;
        if from == to {
            return Ok(());
        }
        let id = self.structure_id_at(from).expect("checked in can_move");
        let kind = self.structures[id as usize].as_ref().expect("structure").kind;
        let dir = self.preview_dir(kind, to);

        self.grid[from.idx()] = NO_ID;
        self.grid[to.idx()] = id;
        if let Some(s) = self.structures[id as usize].as_mut() {
            s.tile = to;
            s.dir = dir;
            s.since_output = 0.0;
            s.setup = MOVE_SETUP_SECS;
        }

        for toy in &mut self.toys {
            if toy.home_id == id {
                toy.home_tile = to;
                if toy.state == ToyState::Inside {
                    toy.pos = to.center();
                } else if let Some(nid) = toy.target_node
                    && self.world.nodes[nid as usize].tile.cheb(to) > HARVEST_REACH
                {
                    toy.target_node = None;
                    toy.state = ToyState::Returning;
                }
            }
        }

        for f in &mut self.flying {
            if f.to_id == id {
                f.to = to;
            }
            if f.goal_id == Some(id) {
                f.goal_id = None;
            }
        }
        for other in self.structures.iter_mut().flatten() {
            for slot in &mut other.pad {
                if slot.goal == Some(id) {
                    slot.goal = None;
                }
            }
        }
        if self.goal == Goal::Use(from) {
            self.goal = Goal::None;
        }

        self.events.push(Event::Moved { from, to, kind });
        self.rebuild_heat();
        Ok(())
    }

    /// Pack a toybox, brazier, or trampoline within reach back up: full refund, including anything
    /// inside, carried by its toys, or flying toward it. Logs already on a fire are not coming back.
    pub fn remove(&mut self, tile: Tile) -> bool {
        if self.can_remove(tile).is_err() {
            return false;
        }
        let Some(id) = self.structure_id_at(tile) else {
            return false;
        };
        let Some(s) = self.structures[id as usize].clone() else {
            return false;
        };
        if !s.kind.is_movable() {
            return false;
        }
        let (wood, ore) = s.kind.cost();
        let mut wood = wood + s.wood as u32;
        let mut ore = ore + s.ore as u32;
        let mut baubles = 0;

        for item in s.pad.iter().map(|p| p.item).chain(
            s.output_item()
                .into_iter()
                .flat_map(|i| std::iter::repeat_n(i, s.out as usize)),
        ) {
            match item {
                Item::Wood => wood += 1,
                Item::Ore => ore += 1,
                Item::Bauble => baubles += 1,
            }
        }

        // Pack any wind-up toys back into the box (refunding anything in their hands).
        let mut kept_toys = Vec::with_capacity(self.toys.len());
        for toy in self.toys.drain(..) {
            if toy.home_id == id {
                if let Some(item) = toy.carrying {
                    match item {
                        Item::Wood => wood += 1,
                        Item::Ore => ore += 1,
                        Item::Bauble => baubles += 1,
                    }
                }
            } else {
                kept_toys.push(toy);
            }
        }
        self.toys = kept_toys;

        // Catch any mid-air items currently heading straight for the removed structure.
        let mut kept_flying = Vec::with_capacity(self.flying.len());
        for mut f in std::mem::take(&mut self.flying) {
            if f.to_id == id {
                match f.item {
                    Item::Wood => wood += 1,
                    Item::Ore => ore += 1,
                    Item::Bauble => baubles += 1,
                }
            } else {
                if f.goal_id == Some(id) {
                    f.goal_id = None;
                }
                kept_flying.push(f);
            }
        }
        self.flying = kept_flying;

        for other in self.structures.iter_mut().flatten() {
            for slot in &mut other.pad {
                if slot.goal == Some(id) {
                    slot.goal = None;
                }
            }
        }

        self.player.wood += wood;
        self.player.ore += ore;
        self.player.baubles += baubles;
        self.structures[id as usize] = None;
        self.grid[tile.idx()] = NO_ID;
        self.free_ids.push(id);
        self.events.push(Event::Removed { tile, kind: s.kind });
        self.rebuild_heat();
        true
    }

    /// Manually trigger a Starfall in `zone` (1 or 2). Returns the landing tile if a site was found.
    pub fn trigger_starfall(&mut self, zone: u8, boulders: u8, amount_each: u8) -> Option<Tile> {
        let salt = self.starfall_salt;
        self.starfall_salt = self.starfall_salt.wrapping_add(1);
        let target = self.world.find_starfall_site(zone, salt, |t| self.occupied(t))?;
        let end = self.world.point(target.center());
        // Streak in diagonally across the night sky from high above.
        let ang = (salt as f32 * 1.9 + self.world.seed as f32 * 0.1).sin();
        let start = end + Vec3::new(14.0 * ang.cos(), 28.0, -12.0 + 6.0 * ang.sin());
        self.falling_stars.push(FallingStar {
            start,
            target,
            t: 0.0,
            duration: STARFALL_FLIGHT_SECS,
            zone,
            boulders,
            amount_each,
        });
        self.events.push(Event::StarfallStarted { target, zone });
        Some(target)
    }

    fn place(&mut self, s: Structure) -> u16 {
        let id = self.free_ids.pop().unwrap_or_else(|| {
            self.structures.push(None);
            (self.structures.len() - 1) as u16
        });
        let (w, d) = s.kind.footprint();
        for dz in 0..d {
            for dx in 0..w {
                self.grid[s.tile.offset(dx, dz).idx()] = id;
            }
        }
        self.structures[id as usize] = Some(s);
        id
    }

    /// Shortest chain of trampoline tiles linking a producer on `from` to storage on `target`.
    /// Returns an empty list if `from` touches `target` directly (or already links via friendly helpers).
    /// Prefers reusing trampolines and friendly gatekeepers already placed or listed in `reuse`.
    pub fn route_trampolines(&self, from: Tile, target: Tile, avoid: &[Tile], reuse: &[Tile]) -> Option<Vec<Tile>> {
        let target_tiles: Vec<Tile> = match self.structure_at(target) {
            Some(s) => {
                let (w, d) = s.kind.footprint();
                (0..d)
                    .flat_map(|dz| (0..w).map(move |dx| s.tile.offset(dx, dz)))
                    .collect()
            }
            None => vec![target],
        };
        if target_tiles.iter().any(|tt| from.cheb(*tt) <= 1) {
            return Some(Vec::new());
        }

        let target_dist = |t: Tile| -> f32 {
            target_tiles
                .iter()
                .map(|tt| t.center().distance(tt.center()))
                .fold(f32::MAX, f32::min)
        };
        let relay_radius = |t: Tile| -> f32 {
            if let Some(s) = self.structure_at(t)
                && s.is_relay()
            {
                return s.bounce_radius();
            }
            BOUNCE_RADIUS
        };
        let is_reusable = |t: Tile| self.structure_at(t).is_some_and(Structure::is_relay) || reuse.contains(&t);
        let can_step = |t: Tile| {
            t.in_bounds()
                && t != from
                && self.tile_unlocked(t)
                && (is_reusable(t) || (self.trampoline_free(t) && !avoid.contains(&t)))
        };

        const NEW_COST: u32 = 100;
        const REUSE_COST: u32 = 12;
        let max_r = BOUNCE_RADIUS.floor() as i32;
        let max_r2 = BOUNCE_RADIUS * BOUNCE_RADIUS;

        let mut offsets: Vec<(i32, i32)> = Vec::new();
        for dz in -max_r..=max_r {
            for dx in -max_r..=max_r {
                if (dx != 0 || dz != 0) && (dx * dx + dz * dz) as f32 <= max_r2 {
                    offsets.push((dx, dz));
                }
            }
        }
        offsets.sort_by_key(|a| Reverse(a.0 * a.0 + a.1 * a.1));

        // Also allow long-range leaps to/from the friendly Yeti Belly-Bouncer!
        let yeti_relay = self.yeti_unlocked().then_some(self.yeti_tile);

        let heuristic = |t: Tile| -> u32 {
            let r = relay_radius(t);
            let d = target_dist(t);
            if d <= r {
                return 0;
            }
            let hops_direct = ((d - r) / BOUNCE_RADIUS).ceil() as u32;
            let mut h = hops_direct * NEW_COST;
            for &ru in reuse {
                let dr = t.center().distance(ru.center());
                let hops_r = if dr <= r {
                    0
                } else {
                    ((dr - r) / BOUNCE_RADIUS).ceil() as u32
                };
                h = h.min(hops_r * NEW_COST + REUSE_COST);
            }
            h
        };

        let mut best_cost = vec![u32::MAX; (MAP * MAP) as usize];
        let mut prev = vec![-2i32; (MAP * MAP) as usize];
        let mut open: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();

        let seed_step =
            |n: Tile, best_cost: &mut [u32], prev: &mut [i32], open: &mut BinaryHeap<Reverse<(u32, u32, usize)>>| {
                if !can_step(n) {
                    return;
                }
                let step_cost = if is_reusable(n) { REUSE_COST } else { NEW_COST };
                let tie = (from.center().distance(n.center()) * 0.5) as u32;
                let g = step_cost + tie;
                let idx = n.idx();
                if g < best_cost[idx] {
                    best_cost[idx] = g;
                    prev[idx] = -1;
                    open.push(Reverse((g + heuristic(n), g, idx)));
                }
            };

        for &(dx, dz) in &offsets {
            seed_step(from.offset(dx, dz), &mut best_cost, &mut prev, &mut open);
        }
        if let Some(yt) = yeti_relay
            && from.dist(yt) <= YETI_BOUNCE_RADIUS
        {
            seed_step(yt, &mut best_cost, &mut prev, &mut open);
        }

        let mut budget = 6000;
        while let Some(Reverse((_, g, idx))) = open.pop() {
            if g > best_cost[idx] {
                continue;
            }
            let t = Tile::new(idx as i32 % MAP, idx as i32 / MAP);
            if target_dist(t) <= relay_radius(t) {
                let mut path = Vec::new();
                let mut cur = idx as i32;
                while cur >= 0 {
                    let tile = Tile::new(cur % MAP, cur / MAP);
                    // Skip friendly gates from the build list — they're already standing!
                    if !self.structure_at(tile).is_some_and(Structure::friendly) {
                        path.push(tile);
                    }
                    cur = prev[cur as usize];
                }
                path.reverse();
                return Some(path);
            }
            budget -= 1;
            if budget == 0 {
                return None;
            }
            let cur_r = relay_radius(t);
            let mut try_next = |n: Tile| {
                if !can_step(n) {
                    return;
                }
                let step_cost = if is_reusable(n) { REUSE_COST } else { NEW_COST };
                let tie = (t.center().distance(n.center()) * 0.5) as u32;
                let ng = g + step_cost + tie;
                let nidx = n.idx();
                if ng < best_cost[nidx] {
                    best_cost[nidx] = ng;
                    prev[nidx] = idx as i32;
                    open.push(Reverse((ng + heuristic(n), ng, nidx)));
                }
            };
            if cur_r > BOUNCE_RADIUS + 0.5 {
                // Friendly Yeti leaps up to YETI_BOUNCE_RADIUS!
                let yr = cur_r.floor() as i32;
                let yr2 = cur_r * cur_r;
                for dz in -yr..=yr {
                    for dx in -yr..=yr {
                        if (dx != 0 || dz != 0) && (dx * dx + dz * dz) as f32 <= yr2 {
                            try_next(t.offset(dx, dz));
                        }
                    }
                }
            } else {
                for &(dx, dz) in &offsets {
                    try_next(t.offset(dx, dz));
                }
                if let Some(yt) = yeti_relay
                    && t.dist(yt) <= YETI_BOUNCE_RADIUS
                {
                    try_next(yt);
                }
            }
        }
        None
    }

    // ------------------------------------------------------------------- step

    pub fn step(&mut self, dt: f32) {
        if self.phase != Phase::Playing {
            return;
        }
        self.time += dt;
        if self.time >= DAWN_SECS {
            self.phase = Phase::Dawn;
            self.stats.clear_secs = self.time;
            self.gift_offer = None;
            self.events.push(Event::Dawn);
            return;
        }
        let night = night_at(self.time);
        if night != self.night {
            self.night = night;
            self.midnight_star = false;
            let kind = self.tonight();
            self.events.push(Event::Nightfall { night, kind });
            self.gifts_waiting += 1;
            self.roll_gift_offer();
            if kind == NightKind::FallingStars {
                self.night_starfall();
            }
        }
        if self.tonight() == NightKind::FallingStars && !self.midnight_star && self.night_progress() >= 0.5 {
            self.midnight_star = true;
            self.night_starfall();
        }
        self.gate_warn_cd = (self.gate_warn_cd - dt).max(0.0);
        self.rebuild_heat();
        self.step_starfalls(dt);
        self.step_flying(dt);
        self.step_toys(dt);
        self.step_structures(dt);

        let mut regrown = std::mem::take(&mut self.regrown);
        regrown.clear();
        self.world.regrow(dt, &mut regrown);
        for tile in &regrown {
            self.events.push(Event::NodeChanged { tile: *tile });
        }
        self.regrown = regrown;

        self.step_player(dt);

        if self.delivered >= BAUBLES_GOAL {
            self.phase = Phase::Won;
            self.stats.clear_secs = self.time;
            self.stats.clear_night = self.night;
            self.events.push(Event::Won);
        }
    }

    /// A Falling Stars night's Starfall: three boulders in the deepest ring that is open.
    fn night_starfall(&mut self) {
        let amount = [3, 4, 6][self.unlocked_zone() as usize];
        for zone in (0..=self.unlocked_zone()).rev() {
            if self.trigger_starfall(zone, 3, amount).is_some() {
                break;
            }
        }
    }

    fn step_starfalls(&mut self, dt: f32) {
        // Spatial story Starfall triggers!
        match self.starfall_stage {
            0 => {
                // Starfall #1: Mid-Valley tease as soon as you build a Teddy Toybox (or at 40s).
                let has_ws = self.structures().any(|s| s.kind == Kind::Workshop);
                if has_ws || self.time >= 40.0 {
                    self.starfall_stage = 1;
                    self.starfall_timer = 0.0;
                    self.trigger_starfall(1, 3, 4);
                }
            }
            1 => {
                // Starfall #2: Outer Basin beacon shortly after opening the Gremlin Pass!
                if self.gremlin_unlocked() {
                    self.starfall_timer += dt;
                    if self.starfall_timer >= 3.5 {
                        self.starfall_stage = 2;
                        self.starfall_timer = 0.0;
                        self.trigger_starfall(2, 4, 6);
                    }
                }
            }
            2 => {
                // Starfall #3: Celebration shower right after awakening the Yeti!
                if self.yeti_unlocked() {
                    self.starfall_timer += dt;
                    if self.starfall_timer >= 2.5 {
                        self.starfall_stage = 3;
                        self.starfall_timer = 0.0;
                        self.trigger_starfall(2, 4, 8);
                    }
                }
            }
            3..=5 => {
                // Occasional extra meteors in the Outer Basin so the night sky stays alive.
                self.starfall_timer += dt;
                if self.starfall_timer >= 90.0 {
                    self.starfall_stage += 1;
                    self.starfall_timer = 0.0;
                    self.trigger_starfall(2, 3, 6);
                }
            }
            _ => {}
        }

        // Anti-softlock safeguard: if finite ore/baubles were lost (e.g. to blackouts) so the
        // current gate or Sleigh goal is no longer reachable, drop a rescue Starfall in the
        // player's current unlocked ring.
        self.rescue_starfall_cd = (self.rescue_starfall_cd - dt).max(0.0);
        if self.falling_stars.is_empty() && self.rescue_starfall_cd <= 0.0 {
            let rescue = if !self.gremlin_unlocked() {
                let need = GREMLIN_DEMAND.saturating_sub(self.gremlin().offered);
                (self.reachable_bauble_potential(0, true) < need).then_some((0u8, 3u8, 4u8))
            } else if !self.yeti_unlocked() {
                let need = YETI_DEMAND.saturating_sub(self.yeti().offered);
                (self.starfall_stage >= 1 && self.reachable_bauble_potential(1, true) < need).then_some((1u8, 3u8, 4u8))
            } else {
                let need = BAUBLES_GOAL.saturating_sub(self.delivered);
                (self.reachable_bauble_potential(2, false) < need).then_some((2u8, 3u8, 6u8))
            };
            if let Some((zone, boulders, amount)) = rescue {
                self.rescue_starfall_cd = 6.0;
                self.trigger_starfall(zone, boulders, amount);
            }
        }

        // Advance active falling stars and spawn glowing craters on impact.
        let mut landed = Vec::new();
        let mut i = 0;
        while i < self.falling_stars.len() {
            self.falling_stars[i].t += dt / self.falling_stars[i].duration.max(0.2);
            if self.falling_stars[i].t >= 1.0 {
                landed.push(self.falling_stars.swap_remove(i));
            } else {
                i += 1;
            }
        }
        for star in landed {
            let occupied_grid = &self.grid;
            let spawned =
                self.world
                    .spawn_starfall_crater(star.target, star.boulders as usize, star.amount_each, |t| {
                        t.in_bounds() && occupied_grid[t.idx()] != NO_ID
                    });
            if !spawned.is_empty() {
                self.stats.starfalls += 1;
                for tile in &spawned {
                    self.events.push(Event::NodeChanged { tile: *tile });
                }
                self.events.push(Event::StarfallLanded {
                    tile: star.target,
                    zone: star.zone,
                    boulders: spawned.len() as u8,
                });
                self.rebuild_heat();
            }
        }
    }

    /// Count baubles plus craftable star-ore currently accessible in zones `<= max_zone`.
    fn reachable_bauble_potential(&self, max_zone: u8, include_delivered: bool) -> u32 {
        let mut ore = self.player.ore;
        let mut baubles = self.player.baubles + if include_delivered { self.delivered } else { 0 };

        for id in &self.world.ore_nodes {
            let n = &self.world.nodes[*id as usize];
            if n.amount > 0 && self.world.zone_of(n.tile.center()) <= max_zone {
                ore += n.amount as u32;
            }
        }
        for s in self.structures() {
            // Ore sunk into a toybox comes straight back when it is packed up, so it is not lost.
            ore += s.kind.cost().1;
            if s.kind == Kind::Workshop {
                ore += s.ore as u32;
                baubles += s.out as u32;
            } else if s.kind == Kind::MinerBox {
                ore += s.out as u32;
            }
            for slot in &s.pad {
                match slot.item {
                    Item::Ore => ore += 1,
                    Item::Bauble => baubles += 1,
                    Item::Wood => {}
                }
            }
        }
        for toy in &self.toys {
            if toy.carrying == Some(Item::Ore) {
                ore += 1;
            }
        }
        for f in &self.flying {
            match f.item {
                Item::Ore => ore += 1,
                Item::Bauble => baubles += 1,
                Item::Wood => {}
            }
        }
        // One Teddy Toybox has to stand (and keep its ore) for anything to be crafted at all.
        baubles + ore.saturating_sub(Kind::Workshop.cost().1)
    }

    fn rebuild_heat(&mut self) {
        self.heat.clear();
        self.light_links.clear();
        self.warm_segments.clear();
        self.embers = self.campfire().fuel <= 0.0;

        // Collect all light-anchor structures (Campfire, Braziers, Gremlin, Yeti).
        let mut anchors: Vec<(Tile, Vec2, Kind, bool)> = Vec::new();
        for s in self.structures.iter().flatten() {
            let r = self.glow_radius(s);
            if r > 0.0 {
                self.heat.push((s.centre(), r));
            }
            if s.kind.is_light_anchor() {
                anchors.push((s.tile, s.centre(), s.kind, s.lit()));
            }
        }
        for id in &self.world.ore_nodes {
            let n = &self.world.nodes[*id as usize];
            if n.amount > 0 {
                self.heat.push((n.tile.center(), ORE_HEAT_RADIUS));
            }
        }

        // BFS from the lit Campfire through lit anchors within LIGHT_CHAIN_RADIUS.
        let n = anchors.len();
        let mut camp_connected = vec![false; n];
        if let Some(camp_i) = anchors.iter().position(|a| a.2 == Kind::Campfire && a.3) {
            let mut q = VecDeque::new();
            camp_connected[camp_i] = true;
            q.push_back(camp_i);
            while let Some(u) = q.pop_front() {
                for v in 0..n {
                    if camp_connected[v] || !anchors[v].3 {
                        continue;
                    }
                    if anchors[u].1.distance(anchors[v].1) <= LIGHT_CHAIN_RADIUS {
                        camp_connected[v] = true;
                        q.push_back(v);
                    }
                }
            }
        }

        // Check whether a connected lit Christmas-light chain reaches the Yeti Crossing!
        self.yeti_lit = false;
        let yeti_idx = anchors.iter().position(|a| a.2 == Kind::YetiGate);
        if let Some(yi) = yeti_idx {
            if anchors[yi].3 {
                self.yeti_lit = true;
            } else {
                for (i, a) in anchors.iter().enumerate() {
                    if camp_connected[i] && a.1.distance(anchors[yi].1) <= LIGHT_CHAIN_RADIUS {
                        self.yeti_lit = true;
                        break;
                    }
                }
            }
        }

        // Build all visible Christmas-light strands between anchors within LIGHT_CHAIN_RADIUS.
        for i in 0..n {
            for j in (i + 1)..n {
                let a = anchors[i];
                let b = anchors[j];
                if a.1.distance(b.1) > LIGHT_CHAIN_RADIUS {
                    continue;
                }
                let a_locked_gate = a.2.is_gate() && !a.3;
                let b_locked_gate = b.2.is_gate() && !b.3;
                // Don't string wires to the locked Gremlin (he only wants baubles) or between two locked gates.
                if (a.2 == Kind::GremlinGate && !a.3)
                    || (b.2 == Kind::GremlinGate && !b.3)
                    || (a_locked_gate && b_locked_gate)
                {
                    continue;
                }
                let lit = if a.2 == Kind::YetiGate && !a.3 {
                    camp_connected[j]
                } else if b.2 == Kind::YetiGate && !b.3 {
                    camp_connected[i]
                } else {
                    a.3 && b.3
                };
                self.light_links.push(LightLink { a: a.0, b: b.0, lit });
                if lit {
                    self.warm_segments.push((a.1, b.1));
                }
            }
        }
    }

    /// Count items already flying directly toward structure `dest_id`.
    fn incoming_count(&self, dest_id: u16, filter: Option<Item>) -> usize {
        self.flying
            .iter()
            .filter(|f| f.to_id == dest_id && filter.is_none_or(|want| f.item == want))
            .count()
    }

    /// Count items anywhere in the relay network (mid-air or waiting on pads)
    /// already reserved for `sink_id`, optionally excluding one item whose goal is `exclude_goal`.
    fn reserved_for(&self, sink_id: u16, item: Item, exclude_goal: Option<u16>) -> usize {
        let mut count = self
            .flying
            .iter()
            .filter(|f| f.item == item && f.goal_id == Some(sink_id))
            .count();
        for s in self.structures.iter().flatten() {
            if s.is_relay() {
                count += s
                    .pad
                    .iter()
                    .filter(|p| p.item == item && p.goal == Some(sink_id))
                    .count();
            }
        }
        if exclude_goal == Some(sink_id) {
            count = count.saturating_sub(1);
        }
        count
    }

    /// If `sink_id` still has unreserved room for `item`, return `(priority_tier, need_tiebreak)`.
    /// Lower tier/need is served first: urgent fires beat everything, unsatisfied gates beat the
    /// Sleigh so connecting a trampoline chain automatically unlocks Gremlin/Yeti first!
    fn sink_priority(&self, sink_id: u16, item: Item, exclude_goal: Option<u16>) -> Option<(u8, u32)> {
        let s = self.structures.get(sink_id as usize)?.as_ref()?;
        if !s.accepts_sink(item) {
            return None;
        }
        let res = self.reserved_for(sink_id, item, exclude_goal);
        match (s.kind, item) {
            (Kind::Campfire | Kind::Brazier, Item::Wood) => {
                let eff = s.fuel + res as f32;
                if eff > FUEL_CAP - 1.0 {
                    return None;
                }
                let kind_bias = u32::from(s.kind != Kind::Campfire);
                let need = (eff * 10.0).round() as u32 * 2 + kind_bias;
                let tier = if eff < 3.5 {
                    0
                } else if eff < 7.5 {
                    2
                } else {
                    4
                };
                Some((tier, need))
            }
            (Kind::Workshop, Item::Wood) => {
                let eff = s.wood as usize + res;
                if eff >= WORKSHOP_WOOD_CAP as usize {
                    return None;
                }
                let tier = if eff < 2 { 1 } else { 3 };
                Some((tier, eff as u32))
            }
            (Kind::Workshop, Item::Ore) => {
                let eff = s.ore as usize + res;
                if eff >= WORKSHOP_ORE_CAP as usize {
                    return None;
                }
                Some((0, eff as u32))
            }
            (Kind::GremlinGate | Kind::YetiGate, Item::Bauble) => {
                let eff = s.offered as usize + res;
                if s.unlocked || eff >= s.demand() as usize {
                    return None;
                }
                // Unsatisfied gatekeepers get tier 0 (higher priority than Sleigh at tier 1!).
                Some((0, eff as u32))
            }
            (Kind::Sleigh, Item::Bauble) => Some((1, 0)),
            _ => None,
        }
    }

    /// Solve for the best reachable storage destination for `item` starting at `start_id`,
    /// returning `(dest_sink_id, next_hop_id)`.
    fn route_item(
        &self,
        start_id: u16,
        item: Item,
        prefer_dest: Option<u16>,
        exclude_goal: Option<u16>,
    ) -> Option<(u16, u16)> {
        let n = self.structures.len();
        let start = self.structures.get(start_id as usize)?.as_ref()?;

        let mut pad_load = vec![0u32; n];
        for (i, slot) in self.structures.iter().enumerate() {
            if let Some(s) = slot
                && s.is_relay()
            {
                pad_load[i] = (s.pad.len() + self.incoming_count(i as u16, None)) as u32;
            }
        }

        let mut dist = vec![u32::MAX; n];
        let mut first_hop = vec![NO_ID; n];
        let mut open: BinaryHeap<Reverse<(u32, u16)>> = BinaryHeap::new();
        dist[start_id as usize] = 0;
        open.push(Reverse((0, start_id)));

        while let Some(Reverse((g, u))) = open.pop() {
            if g > dist[u as usize] {
                continue;
            }
            let Some(us) = self.structures[u as usize].as_ref() else {
                continue;
            };
            if u != start_id && !us.is_relay() {
                continue;
            }
            for (v_idx, slot) in self.structures.iter().enumerate() {
                let v = v_idx as u16;
                if v == u || v == start_id {
                    continue;
                }
                let Some(vs) = slot.as_ref() else {
                    continue;
                };
                let edge_cost = if u == start_id
                    && start.kind.is_producer()
                    && vs.accepts_sink(item)
                    && Self::can_direct_handoff(start, vs)
                {
                    Some(10)
                } else if let Some((_, _, d)) = Self::structures_within_bounce(us, vs) {
                    if vs.is_relay() {
                        Some(100 + pad_load[v_idx] * 25 + (d * 2.0).round() as u32)
                    } else if vs.accepts_sink(item) {
                        Some(100 + (d * 2.0).round() as u32)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let Some(w) = edge_cost else {
                    continue;
                };
                let ng = g + w;
                if ng < dist[v_idx] {
                    dist[v_idx] = ng;
                    first_hop[v_idx] = if u == start_id { v } else { first_hop[u as usize] };
                    open.push(Reverse((ng, v)));
                }
            }
        }

        let mut best: Option<((u8, u32, u32, u16), u16, u16)> = None;
        let mut pref_candidate: Option<(u8, u16, u16)> = None;
        let mut any_critical = false;

        for v_idx in 0..n {
            if dist[v_idx] == u32::MAX || v_idx == start_id as usize {
                continue;
            }
            let v = v_idx as u16;
            let Some((tier, need)) = self.sink_priority(v, item, exclude_goal) else {
                continue;
            };
            if tier == 0 {
                any_critical = true;
            }
            let hop = first_hop[v_idx];
            if hop == NO_ID {
                continue;
            }
            if prefer_dest == Some(v) {
                pref_candidate = Some((tier, v, hop));
            }
            let key = (tier, need, dist[v_idx], v);
            if best.is_none_or(|(bk, _, _)| key < bk) {
                best = Some((key, v, hop));
            }
        }

        if let Some((tier, dest, hop)) = pref_candidate
            && (tier == 0 || !any_critical)
        {
            return Some((dest, hop));
        }
        best.map(|(_, dest, hop)| (dest, hop))
    }

    /// Whether a direct sink `dest_id` can accept `item` once a final bounce lands.
    fn can_sink_receive_after_flight(&self, dest_id: u16, item: Item) -> bool {
        let Some(s) = self.structures.get(dest_id as usize).and_then(|s| s.as_ref()) else {
            return false;
        };
        match (s.kind, item) {
            (Kind::Brazier | Kind::Campfire, Item::Wood) => {
                let inc = self.incoming_count(dest_id, Some(Item::Wood)) as f32;
                s.fuel + inc <= FUEL_CAP - 1.0
            }
            (Kind::Workshop, Item::Wood) => {
                (s.wood as usize) + self.incoming_count(dest_id, Some(Item::Wood)) < WORKSHOP_WOOD_CAP as usize
            }
            (Kind::Workshop, Item::Ore) => {
                (s.ore as usize) + self.incoming_count(dest_id, Some(Item::Ore)) < WORKSHOP_ORE_CAP as usize
            }
            (Kind::GremlinGate | Kind::YetiGate, Item::Bauble) => {
                !s.unlocked
                    && (s.offered as usize) + self.incoming_count(dest_id, Some(Item::Bauble)) < s.demand() as usize
            }
            (Kind::Sleigh, Item::Bauble) => true,
            _ => false,
        }
    }

    /// Deliver an item into structure `dest_id`.
    fn give_id(&mut self, dest_id: u16, item: Item, goal: Option<u16>) -> bool {
        let Some(s) = self.structures.get_mut(dest_id as usize).and_then(|s| s.as_mut()) else {
            return false;
        };
        if s.is_relay() {
            if s.pad.is_empty() {
                s.progress = 0.0;
            }
            s.pad.push_back(PadItem { item, goal });
            s.since_output = 0.0;
            return true;
        }
        match (s.kind, item) {
            (Kind::Brazier | Kind::Campfire, Item::Wood) if s.fuel <= FUEL_CAP - 1.0 => {
                s.fuel += 1.0;
                true
            }
            (Kind::Workshop, Item::Wood) if s.wood < WORKSHOP_WOOD_CAP => {
                s.wood += 1;
                true
            }
            (Kind::Workshop, Item::Ore) if s.ore < WORKSHOP_ORE_CAP => {
                s.ore += 1;
                true
            }
            (Kind::GremlinGate | Kind::YetiGate, Item::Bauble) if !s.unlocked && s.offered < s.demand() => {
                s.offered += 1;
                s.since_output = 0.0;
                let tile = s.tile;
                let kind = s.kind;
                let offered = s.offered;
                let demand = s.demand();
                self.events.push(Event::GateOffered {
                    tile,
                    kind,
                    offered,
                    demand,
                });
                self.try_unlock_gate(dest_id);
                true
            }
            (Kind::Sleigh, Item::Bauble) => {
                self.delivered += 1;
                self.events.push(Event::Delivered {
                    total: self.delivered,
                    by_hand: false,
                });
                true
            }
            _ => false,
        }
    }

    fn try_unlock_gate(&mut self, gate_id: u16) {
        let Some(s) = self.structures.get(gate_id as usize).and_then(|s| s.as_ref()) else {
            return;
        };
        if s.unlocked {
            return;
        }
        let ready = match s.kind {
            Kind::GremlinGate => s.offered >= GREMLIN_DEMAND,
            Kind::YetiGate => s.offered >= YETI_DEMAND && self.yeti_lit,
            _ => false,
        };
        if !ready {
            return;
        }
        let (tile, kind) = {
            let s = self.structures[gate_id as usize].as_mut().unwrap();
            s.unlocked = true;
            s.since_output = 0.0;
            (s.tile, s.kind)
        };
        self.events.push(Event::GateOpened { tile, kind });
        self.rebuild_heat();
    }

    fn launch_flight(&mut self, from_id: u16, to_id: u16, item: Item, goal_id: Option<u16>) {
        let Some(from_s) = self.structures[from_id as usize].as_ref() else {
            return;
        };
        let Some(to_s) = self.structures[to_id as usize].as_ref() else {
            return;
        };
        let from = from_s.nearest_tile(to_s.centre());
        let to = to_s.nearest_tile(from.center());
        let dist = from.center().distance(to.center()).max(1.0);
        let arc = self.bounce_arc_height(from, to);
        let duration = BOUNCE_BASE_SECS + dist * BOUNCE_PER_TILE_SECS;
        self.flying.push(FlyingItem {
            item,
            from,
            to,
            from_id,
            to_id,
            goal_id,
            t: 0.0,
            duration,
            arc,
        });
        self.stats.bounces += 1;
        self.events.push(Event::Bounce { from, to, item });
    }

    fn step_flying(&mut self, dt: f32) {
        let mut landed = Vec::new();
        let mut i = 0;
        while i < self.flying.len() {
            self.flying[i].t += dt / self.flying[i].duration.max(0.05);
            if self.flying[i].t >= 1.0 {
                landed.push(self.flying.swap_remove(i));
            } else {
                i += 1;
            }
        }
        for f in landed {
            if self.give_id(f.to_id, f.item, f.goal_id) {
                continue;
            }
            // Receiver filled up mid-air: bounce back to sender's pad/chute so nothing is lost.
            let returned = match self.structures.get_mut(f.from_id as usize).and_then(|s| s.as_mut()) {
                Some(s) if s.is_relay() => {
                    if s.pad.is_empty() {
                        s.progress = 0.0;
                    }
                    s.pad.push_back(PadItem {
                        item: f.item,
                        goal: None,
                    });
                    true
                }
                Some(s) if s.kind.is_producer() && s.output_item() == Some(f.item) => {
                    s.out = s.out.saturating_add(1);
                    true
                }
                _ => false,
            };
            if !returned {
                *self.player.slot(f.item) += 1;
            }
        }
    }

    fn step_toys(&mut self, dt: f32) {
        let n_toys = self.toys.len();
        for idx in 0..n_toys {
            let home_id = self.toys[idx].home_id;
            let Some(home) = self.structures.get(home_id as usize).and_then(|s| s.as_ref()) else {
                continue;
            };
            let home_tile = home.tile;
            let home_out = home.out;
            let warm = !home.setting_up() && self.winds_toys(home_tile.center());
            let oiled = if self.has_gift(Gift::OiledSprings) {
                OILED_SPRINGS_SPEED
            } else {
                1.0
            };
            let gremlin = self.gremlin_speed_at(home_tile.center());
            let boost = gremlin * oiled * self.aurora_speed();
            let walk_boost = if gremlin > 1.0 { 1.25 } else { 1.0 } * oiled;
            let kind = self.toys[idx].kind;
            let slot = self.toys[idx].slot;
            let (want, item) = match kind {
                ToyKind::Nutcracker => (NodeKind::Pine, Item::Wood),
                ToyKind::TinBot => (NodeKind::StarOre, Item::Ore),
            };

            let state = self.toys[idx].state;
            match state {
                ToyState::Inside => {
                    let toy = &mut self.toys[idx];
                    toy.pos = home_tile.center();
                    toy.carrying = None;
                    if !warm || home_out >= OUT_CAP {
                        toy.rest = 0.2;
                        continue;
                    }
                    if toy.rest > 0.0 {
                        toy.rest -= dt * boost;
                        continue;
                    }
                    let sibling_target = self
                        .toys
                        .iter()
                        .enumerate()
                        .find(|(j, other)| *j != idx && other.home_id == home_id)
                        .and_then(|(_, other)| other.target_node);
                    if let Some(nid) = self.world.best_node_in_reach_excluding(home_tile, want, sibling_target) {
                        let node_c = self.world.nodes[nid as usize].tile.center();
                        let work_pos = toy_work_spot(home_tile.center(), node_c, want, slot);
                        let toy = &mut self.toys[idx];
                        toy.target_node = Some(nid);
                        toy.work_pos = work_pos;
                        toy.work_timer = 0.0;
                        toy.state = ToyState::GoingOut;
                    }
                }
                ToyState::GoingOut => {
                    if !warm {
                        let toy = &mut self.toys[idx];
                        toy.target_node = None;
                        toy.state = ToyState::Returning;
                        continue;
                    }
                    let still_good = self.toys[idx]
                        .target_node
                        .is_some_and(|nid| self.world.nodes[nid as usize].amount > 0);
                    if !still_good {
                        let sibling_target = self
                            .toys
                            .iter()
                            .enumerate()
                            .find(|(j, other)| *j != idx && other.home_id == home_id)
                            .and_then(|(_, other)| other.target_node);
                        if let Some(nid) = self.world.best_node_in_reach_excluding(home_tile, want, sibling_target) {
                            let node_c = self.world.nodes[nid as usize].tile.center();
                            let work_pos = toy_work_spot(home_tile.center(), node_c, want, slot);
                            let toy = &mut self.toys[idx];
                            toy.target_node = Some(nid);
                            toy.work_pos = work_pos;
                        } else {
                            let toy = &mut self.toys[idx];
                            toy.target_node = None;
                            toy.state = ToyState::Returning;
                            continue;
                        }
                    }
                    let nid = self.toys[idx].target_node.expect("live target");
                    let node_c = self.world.nodes[nid as usize].tile.center();
                    let toy = &mut self.toys[idx];
                    let to = toy.work_pos - toy.pos;
                    let d = to.length();
                    let step = TOY_WALK_SPEED * walk_boost * dt;
                    if d <= step + 0.04 {
                        toy.pos = toy.work_pos;
                        toy.facing = (node_c - toy.pos).normalize_or(toy.facing);
                        toy.work_timer = 0.0;
                        toy.state = ToyState::Working;
                    } else {
                        let dir = to / d;
                        toy.pos += dir * step;
                        toy.facing = dir;
                        toy.walk_phase += step * 5.2;
                    }
                }
                ToyState::Working => {
                    if !warm {
                        let toy = &mut self.toys[idx];
                        toy.target_node = None;
                        toy.state = ToyState::Returning;
                        continue;
                    }
                    let Some(nid) = self.toys[idx].target_node else {
                        self.toys[idx].state = ToyState::Returning;
                        continue;
                    };
                    if self.world.nodes[nid as usize].amount == 0 {
                        self.toys[idx].target_node = None;
                        self.toys[idx].state = ToyState::GoingOut;
                        continue;
                    }
                    let node_tile = self.world.nodes[nid as usize].tile;
                    let node_c = node_tile.center();
                    let finished = {
                        let toy = &mut self.toys[idx];
                        toy.facing = (node_c - toy.pos).normalize_or(toy.facing);
                        toy.work_timer += dt * boost;
                        toy.work_timer >= toy.work_duration
                    };
                    if finished {
                        let emptied = self.world.take_from(nid);
                        if emptied || item == Item::Ore {
                            self.events.push(Event::NodeChanged { tile: node_tile });
                        }
                        let toy = &mut self.toys[idx];
                        toy.carrying = Some(item);
                        toy.target_node = None;
                        toy.work_timer = 0.0;
                        toy.state = ToyState::Returning;
                    }
                }
                ToyState::Returning => {
                    let home_c = home_tile.center();
                    let arrived = {
                        let toy = &mut self.toys[idx];
                        let to = home_c - toy.pos;
                        let d = to.length();
                        let step = TOY_WALK_SPEED * walk_boost * dt;
                        if d <= step + 0.08 {
                            toy.pos = home_c;
                            true
                        } else {
                            let dir = to / d;
                            toy.pos += dir * step;
                            toy.facing = dir;
                            toy.walk_phase += step * 5.2;
                            false
                        }
                    };
                    if arrived {
                        let carried = self.toys[idx].carrying.take();
                        self.toys[idx].state = ToyState::Inside;
                        self.toys[idx].rest = 0.25;
                        if let Some(delivered_item) = carried {
                            if let Some(home) = self.structures[home_id as usize].as_mut() {
                                home.out = home.out.saturating_add(1);
                                home.since_output = 0.0;
                            }
                            match delivered_item {
                                Item::Wood => self.stats.wood_by_toy += 1,
                                _ => self.stats.ore_by_toy += 1,
                            }
                            self.events.push(Event::Produced {
                                tile: home_tile,
                                item: delivered_item,
                            });
                        }
                    }
                }
            }
        }
    }

    fn step_structures(&mut self, dt: f32) {
        for id in 0..self.structures.len() {
            let Some(s) = self.structures[id].as_ref() else {
                continue;
            };
            let (kind, tile, unlocked) = (s.kind, s.tile, s.unlocked);
            let setting_up = s.setting_up();
            if setting_up {
                let s = self.structures[id].as_mut().unwrap();
                s.setup = (s.setup - dt).max(0.0);
            }
            match kind {
                Kind::Campfire | Kind::Brazier => {
                    let burn = self.burn_secs(kind);
                    let s = self.structures[id].as_mut().unwrap();
                    if s.fuel > 0.0 {
                        let before = s.fuel;
                        s.fuel = (s.fuel - dt / burn).max(0.0);
                        if s.fuel <= 0.0 {
                            self.events.push(Event::FireOut { tile });
                        } else if before >= 2.0 && s.fuel < 2.0 {
                            self.events.push(Event::FireLow { tile });
                        }
                    }
                }
                Kind::NutcrackerBox | Kind::MinerBox => {
                    let warm = !setting_up && self.winds_toys(tile.center());
                    let (want, item) = if kind == Kind::NutcrackerBox {
                        (NodeKind::Pine, Item::Wood)
                    } else {
                        (NodeKind::StarOre, Item::Ore)
                    };
                    self.structures[id].as_mut().unwrap().since_output += dt;
                    self.push_output(id as u16, item);
                    let out = self.structures[id].as_ref().unwrap().out;
                    let any_active = self
                        .toys
                        .iter()
                        .any(|t| t.home_id == id as u16 && t.state != ToyState::Inside);
                    let has_node = self.world.best_node_in_reach(tile, want).is_some();
                    let status = if !warm {
                        Status::Cold
                    } else if out >= OUT_CAP && !any_active {
                        Status::Blocked
                    } else if any_active || has_node {
                        Status::Working
                    } else {
                        Status::Starved
                    };
                    let s = self.structures[id].as_mut().unwrap();
                    s.status = status;
                    let target_lid = if warm { 1.0 } else { 0.0 };
                    s.lid_open += (target_lid - s.lid_open) * (dt * 7.0).min(1.0);
                }
                Kind::Workshop => {
                    let warm = !setting_up && self.winds_toys(tile.center());
                    let boost = self.gremlin_speed_at(tile.center()) * self.aurora_speed();
                    let craft_secs = self.workshop_secs();
                    let s = self.structures[id].as_mut().unwrap();
                    let mut crafted = false;
                    s.status = if !warm {
                        Status::Cold
                    } else if s.out >= OUT_CAP {
                        Status::Blocked
                    } else if s.wood >= 1 && s.ore >= 1 {
                        s.timer += dt * boost;
                        if s.timer >= craft_secs {
                            s.timer = 0.0;
                            s.wood -= 1;
                            s.ore -= 1;
                            s.out += 1;
                            s.since_output = 0.0;
                            crafted = true;
                        }
                        Status::Working
                    } else {
                        Status::Starved
                    };
                    s.since_output += dt;
                    let target_lid = if warm { 1.0 } else { 0.0 };
                    s.lid_open += (target_lid - s.lid_open) * (dt * 7.0).min(1.0);
                    if crafted {
                        self.events.push(Event::Produced {
                            tile,
                            item: Item::Bauble,
                        });
                    }
                    self.push_output(id as u16, Item::Bauble);
                }
                Kind::GremlinGate | Kind::YetiGate if !unlocked => {
                    self.structures[id].as_mut().unwrap().since_output += dt;
                    self.try_unlock_gate(id as u16);
                }
                Kind::Trampoline | Kind::GremlinGate | Kind::YetiGate => {
                    if setting_up {
                        self.structures[id].as_mut().unwrap().status = Status::Idle;
                    } else {
                        self.step_relay(id, dt);
                    }
                }
                Kind::Sleigh => {}
            }
        }
    }

    fn step_relay(&mut self, id: usize, dt: f32) {
        let (front, ready, wait_secs) = {
            let s = self.structures[id].as_mut().unwrap();
            s.since_output += dt;
            let Some(&front) = s.pad.front() else {
                s.status = Status::Idle;
                s.progress = 0.0;
                s.timer = 0.0;
                return;
            };
            s.progress = (s.progress + dt / BOUNCE_DWELL_SECS).min(1.0);
            (front, s.progress >= 1.0, s.timer)
        };
        if !ready {
            return;
        }
        if let Some((dest_id, hop_id)) = self.route_item(id as u16, front.item, front.goal, front.goal) {
            let hop_is_relay = self.structures[hop_id as usize]
                .as_ref()
                .is_some_and(Structure::is_relay);
            let can_launch = if hop_is_relay {
                let h = self.structures[hop_id as usize].as_ref().unwrap();
                let load = h.pad.len() + self.incoming_count(hop_id, None);
                let limit = if wait_secs > 0.25 {
                    TRAMPOLINE_CAP + 2
                } else {
                    TRAMPOLINE_CAP
                };
                load < limit
            } else {
                self.can_sink_receive_after_flight(hop_id, front.item)
            };
            if can_launch {
                let s = self.structures[id].as_mut().unwrap();
                s.pad.pop_front();
                s.progress = 0.0;
                s.timer = 0.0;
                s.since_output = 0.0;
                s.status = Status::Working;
                self.launch_flight(id as u16, hop_id, front.item, Some(dest_id));
            } else {
                let s = self.structures[id].as_mut().unwrap();
                s.timer += dt;
                s.status = Status::Blocked;
            }
        } else {
            let s = self.structures[id].as_mut().unwrap();
            if let Some(p) = s.pad.front_mut() {
                p.goal = None;
            }
            s.timer += dt;
            s.status = Status::Blocked;
        }
    }

    fn push_output(&mut self, id: u16, item: Item) {
        let Some((out, since_output)) = self.structures[id as usize].as_ref().map(|s| (s.out, s.since_output)) else {
            return;
        };
        if out == 0 {
            return;
        }
        let Some((dest_id, hop_id)) = self.route_item(id, item, None, None) else {
            return;
        };
        let hop_is_relay = self.structures[hop_id as usize]
            .as_ref()
            .is_some_and(Structure::is_relay);
        if !hop_is_relay && hop_id == dest_id {
            // Direct adjacent hand-off (e.g., Teddy Toybox beside the Sleigh).
            if self.give_id(dest_id, item, None) {
                self.structures[id as usize].as_mut().unwrap().out -= 1;
            }
            return;
        }
        if !hop_is_relay || since_output < TOYBOX_POP_SECS {
            return;
        }
        let load = self.structures[hop_id as usize]
            .as_ref()
            .map_or(TRAMPOLINE_CAP, |h| h.pad.len() + self.incoming_count(hop_id, None));
        if load == 0 {
            let s = self.structures[id as usize].as_mut().unwrap();
            s.out -= 1;
            s.since_output = 0.0;
            self.launch_flight(id, hop_id, item, Some(dest_id));
        }
    }

    fn step_player(&mut self, dt: f32) {
        let thawing = self.player.thaw > 0.0;
        if thawing {
            self.player.thaw = (self.player.thaw - dt).max(0.0);
            self.goal = Goal::None;
        }
        let mut wish = if thawing { Vec2::ZERO } else { self.move_input };
        let mut use_tile = None;
        let manual = wish.length_squared() > 1e-4;
        if self.use_held && !manual && !thawing {
            use_tile = self.focus();
        }
        if !manual && !self.use_held && !thawing {
            if self.stuck_count >= 3 {
                self.goal = Goal::None;
                self.stuck_count = 0;
            }
            match self.goal {
                Goal::None => {}
                Goal::Walk(target) => {
                    let to = target - self.player.pos;
                    if to.length() < 0.18 {
                        self.goal = Goal::None;
                    } else {
                        wish = self.navigate(target, None, dt);
                    }
                }
                Goal::Use(tile) => {
                    let aim = self.use_point(tile);
                    let to = aim - self.player.pos;
                    if to.length() <= USE_REACH - 0.08 {
                        use_tile = Some(self.use_tile_near(tile));
                    } else {
                        wish = self.navigate(aim, Some(tile), dt);
                    }
                }
            }
        }

        match use_tile {
            Some(tile) => {
                if self.use_target != Some(tile) {
                    self.use_target = Some(tile);
                    self.use_timer = 0.0;
                    self.full_warned = false;
                    self.sleigh_take = self.structure_at(tile).is_some_and(|s| s.kind == Kind::Sleigh)
                        && self.player.baubles == 0
                        && self.delivered > 0;
                }
                let to = tile.center() - self.player.pos;
                if to.length_squared() > 1e-4 {
                    self.player.facing = to.normalize();
                }
                let busy = self.use_tick(tile, dt);
                if !busy {
                    self.player.action = None;
                    self.player.action_t = 0.0;
                    if matches!(self.goal, Goal::Use(_)) {
                        self.goal = Goal::None;
                    }
                }
            }
            None => {
                self.use_target = None;
                self.use_timer = 0.0;
                self.sleigh_take = false;
                self.player.action = None;
                self.player.action_t = 0.0;
            }
        }

        let shiver = if self.player.warmth < 25.0 { 0.72 } else { 1.0 };
        self.player.on_lights = self.on_lit_path(self.player.pos);
        let road = if self.player.on_lights { self.road_boost() } else { 1.0 };
        let target_vel = wish * self.walk_speed() * shiver * road;
        let k = (dt * 14.0).min(1.0);
        self.player.vel += (target_vel - self.player.vel) * k;
        if use_tile.is_some() && !manual {
            self.player.vel = Vec2::ZERO;
        }
        let mut pos = self.player.pos + self.player.vel * dt;
        if self.player.vel.length_squared() > 0.25 && use_tile.is_none() {
            self.player.facing = self.player.vel.normalize();
        }
        let (collided, blocked_zone) = self.collide(pos);
        pos = collided;
        if let Some(z) = blocked_zone
            && self.gate_warn_cd <= 0.0
        {
            self.gate_warn_cd = 2.8;
            self.events.push(Event::GateBlocked { zone: z });
        }
        self.player.pos = self.world.clamp_walk(pos);

        let warm = self.is_warm(self.player.pos);
        self.player.in_warmth = warm;
        if warm {
            self.player.warmth = (self.player.warmth + WARM_RATE * dt).min(100.0);
        } else {
            self.player.warmth -= self.chill() * dt;
            if self.player.warmth <= 0.0 {
                self.blackout();
            }
        }
    }

    /// Can a walker not pass through this tile?
    fn nav_blocked(&self, t: Tile) -> bool {
        if !t.in_bounds()
            || t.center().distance(self.world.centre()) > WALK_RADIUS
            || self.world.is_ridge_wall(t)
            || !self.tile_unlocked(t)
        {
            return true;
        }
        if let Some(n) = self.world.node_at(t) {
            return n.kind == NodeKind::StarOre;
        }
        self.structure_at(t).is_some_and(|s| s.kind != Kind::Trampoline)
    }

    fn nav_slow(&self, t: Tile) -> bool {
        self.world
            .node_at(t)
            .is_some_and(|n| n.kind == NodeKind::Pine && n.amount > 0)
    }

    fn find_path(&self, target: Vec2, use_tile: Option<Tile>) -> Option<Vec<Vec2>> {
        let start = Tile::of(self.player.pos);
        if !start.in_bounds() {
            return None;
        }
        let goal_tile = Tile::of(target);
        let use_id = use_tile.and_then(|t| self.structure_id_at(t));
        let beside = |t: Tile| -> bool {
            let Some(ut) = use_tile else {
                return t == goal_tile;
            };
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let n = t.offset(dx, dz);
                    let hit = match use_id {
                        Some(id) => self.structure_id_at(n) == Some(id),
                        None => n == ut,
                    };
                    if hit {
                        return true;
                    }
                }
            }
            false
        };
        // Scaled to the cheapest step (lit garland snow), so the estimate never overshoots.
        let h = |t: Tile| -> u32 {
            let dx = (t.x - goal_tile.x).unsigned_abs();
            let dz = (t.z - goal_tile.z).unsigned_abs();
            (10 * dx.max(dz) + 4 * dx.min(dz)) * 3 / 4
        };
        const NEIGHBOURS: [(i32, i32, u32); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (1, -1, 14),
            (-1, 1, 14),
            (-1, -1, 14),
        ];
        let mut cost = vec![u32::MAX; (MAP * MAP) as usize];
        let mut prev = vec![u32::MAX; (MAP * MAP) as usize];
        let mut open = BinaryHeap::new();
        cost[start.idx()] = 0;
        open.push(Reverse((h(start), start.idx() as u32)));
        let mut budget = 12000;
        while let Some(Reverse((_, idx))) = open.pop() {
            let t = Tile::new(idx as i32 % MAP, idx as i32 / MAP);
            if beside(t) && (t == start || !self.nav_blocked(t) || use_tile.is_none()) {
                let mut path = Vec::new();
                let mut cur = idx;
                while cur != start.idx() as u32 {
                    path.push(Tile::new(cur as i32 % MAP, cur as i32 / MAP).center());
                    cur = prev[cur as usize];
                }
                return Some(path);
            }
            budget -= 1;
            if budget == 0 {
                return None;
            }
            let g = cost[idx as usize];
            for (dx, dz, step) in NEIGHBOURS {
                let n = t.offset(dx, dz);
                let walk_target = use_tile.is_none() && n == goal_tile && self.tile_unlocked(n);
                if self.nav_blocked(n) && !walk_target {
                    continue;
                }
                if dx != 0 && dz != 0 && (self.nav_blocked(t.offset(dx, 0)) || self.nav_blocked(t.offset(0, dz))) {
                    continue;
                }
                // Lit garlands are quicker going, so a walk bends to follow them.
                let step = if self.on_lit_path(n.center()) {
                    step * 3 / 4
                } else {
                    step
                };
                let ng = g + step + if self.nav_slow(n) { 18 } else { 0 };
                if ng < cost[n.idx()] {
                    cost[n.idx()] = ng;
                    prev[n.idx()] = idx;
                    open.push(Reverse((ng + h(n), n.idx() as u32)));
                }
            }
        }
        None
    }

    fn clear_line(&self, a: Vec2, b: Vec2) -> bool {
        let len = a.distance(b);
        let n = (len / 0.2).ceil().max(1.0) as i32;
        const R: f32 = 0.3;
        for i in 0..=n {
            let p = a.lerp(b, i as f32 / n as f32);
            for (ox, oz) in [(0.0, 0.0), (R, R), (R, -R), (-R, R), (-R, -R)] {
                let t = Tile::of(p + Vec2::new(ox, oz));
                if self.nav_blocked(t) || self.nav_slow(t) {
                    return false;
                }
            }
        }
        true
    }

    fn navigate(&mut self, target: Vec2, use_tile: Option<Tile>, dt: f32) -> Vec2 {
        let pos = self.player.pos;
        if !self.path_valid {
            self.path = self.find_path(target, use_tile).unwrap_or_default();
            self.path_valid = true;
        }
        while self.path.len() >= 2 && self.clear_line(pos, self.path[self.path.len() - 2]) {
            self.path.pop();
        }
        if self.path.last().is_some_and(|wp| {
            let near = if self.nav_slow(Tile::of(*wp)) { 0.6 } else { 0.22 };
            wp.distance(pos) < near
        }) {
            self.path.pop();
        }
        let aim = self.path.last().copied().unwrap_or(target);
        let dir = (aim - pos).normalize_or_zero();

        self.stuck_timer += dt;
        if self.stuck_timer > 0.5 {
            if pos.distance(self.stuck_anchor) < 0.3 {
                self.sidestep = 0.45;
                self.side_sign = -self.side_sign;
                self.path_valid = false;
                let left = pos.distance(target);
                if left < self.stuck_best - 0.5 {
                    self.stuck_best = left;
                    self.stuck_count = 0;
                } else {
                    self.stuck_count = self.stuck_count.saturating_add(1);
                }
            }
            self.stuck_anchor = pos;
            self.stuck_timer = 0.0;
        }
        if self.sidestep > 0.0 {
            self.sidestep -= dt;
            let perp = Vec2::new(-dir.y, dir.x) * self.side_sign;
            (perp * 0.95 + dir * 0.25).normalize_or_zero()
        } else {
            dir
        }
    }

    fn use_point(&self, tile: Tile) -> Vec2 {
        self.use_tile_near(tile).center()
    }

    fn use_tile_near(&self, tile: Tile) -> Tile {
        let Some(s) = self.structure_at(tile) else {
            return tile;
        };
        let (w, d) = s.kind.footprint();
        let mut best = tile;
        let mut best_d = f32::MAX;
        for dz in 0..d {
            for dx in 0..w {
                let t = s.tile.offset(dx, dz);
                let dist = t.center().distance_squared(self.player.pos);
                if dist < best_d {
                    best_d = dist;
                    best = t;
                }
            }
        }
        best
    }

    fn collide(&self, mut pos: Vec2) -> (Vec2, Option<u8>) {
        let mut blocked_zone = None;
        let here = Tile::of(pos);
        for _ in 0..2 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let t = here.offset(dx, dz);
                    let r = if self.world.is_ridge_wall(t) {
                        0.48
                    } else if let Some(n) = self.world.node_at(t) {
                        match n.kind {
                            NodeKind::Pine if n.amount == 0 => 0.0,
                            NodeKind::Pine => 0.12,
                            NodeKind::StarOre => 0.36,
                        }
                    } else {
                        match self.structure_at(t).map(|s| s.kind) {
                            Some(Kind::Trampoline) | None => 0.0,
                            Some(Kind::Sleigh) => 0.52,
                            Some(Kind::GremlinGate | Kind::YetiGate) => 0.45,
                            Some(_) => 0.4,
                        }
                    };
                    if r <= 0.0 {
                        continue;
                    }
                    let min = r + PLAYER_RADIUS;
                    let d = pos - t.center();
                    let len = d.length();
                    if len < min {
                        let n = if len > 1e-4 { d / len } else { Vec2::X };
                        pos = t.center() + n * min;
                    }
                }
            }
        }

        // Enforce locked spatial rings cleanly even under manual WASD input.
        let unlocked = self.unlocked_zone();
        let max_r = match unlocked {
            0 => INNER_RIDGE_R - 0.15,
            1 => OUTER_RIDGE_R - 0.15,
            _ => WALK_RADIUS,
        };
        let c = self.world.centre();
        let rel = pos - c;
        let dist = rel.length();
        if dist > max_r {
            pos = c + (rel / dist) * max_r;
            if unlocked < 2 {
                blocked_zone = Some(unlocked + 1);
            }
        }
        (pos, blocked_zone)
    }

    fn pick_up(&mut self, item: Item) -> bool {
        if self.player.room(item) {
            *self.player.slot(item) += 1;
            true
        } else {
            if !self.full_warned {
                self.full_warned = true;
                self.events.push(Event::PocketsFull { item });
            }
            false
        }
    }

    /// Spend `dt` using the thing on `tile`. Returns `false` once there is nothing left to do.
    fn use_tick(&mut self, tile: Tile, dt: f32) -> bool {
        if !self.tile_unlocked(tile) {
            return false;
        }
        if let Some(nid) = self.world.node_id_at(tile) {
            let node = &self.world.nodes[nid as usize];
            let (item, period, action) = match node.kind {
                NodeKind::Pine => (Item::Wood, CHOP_SECS, Action::Chop),
                NodeKind::StarOre => (Item::Ore, MINE_SECS, Action::Mine),
            };
            if node.amount == 0 {
                return false;
            }
            if !self.player.room(item) {
                self.pick_up(item);
                return false;
            }
            self.player.action = Some(action);
            self.use_timer += dt;
            self.player.action_t = (self.use_timer / period).min(1.0);
            if self.use_timer >= period {
                self.use_timer = 0.0;
                let emptied = self.world.take_from(nid);
                *self.player.slot(item) += 1;
                match item {
                    Item::Wood => {
                        self.stats.wood_by_hand += 1;
                        self.events.push(Event::Chop { tile });
                    }
                    _ => {
                        self.stats.ore_by_hand += 1;
                        self.events.push(Event::Mine { tile });
                    }
                }
                if emptied || item == Item::Ore {
                    self.events.push(Event::NodeChanged { tile });
                }
                return !emptied;
            }
            return true;
        }

        let Some(id) = self.structure_id_at(tile) else {
            return false;
        };
        let Some(s) = self.structures[id as usize].as_ref() else {
            return false;
        };

        #[derive(Clone, Copy)]
        enum Move {
            Take(Item),
            Give(Item),
        }
        let p = &self.player;
        let next = match s.kind {
            Kind::Campfire | Kind::Brazier => {
                (p.wood > 0 && s.fuel <= FUEL_CAP - 1.0).then_some(Move::Give(Item::Wood))
            }
            Kind::NutcrackerBox | Kind::MinerBox => s.output_item().filter(|_| s.out > 0).map(Move::Take),
            Kind::Workshop => {
                if s.out > 0 && p.room(Item::Bauble) {
                    Some(Move::Take(Item::Bauble))
                } else {
                    let want_ore = p.ore > 0 && s.ore < WORKSHOP_ORE_CAP;
                    let want_wood = p.wood > 0 && s.wood < WORKSHOP_WOOD_CAP;
                    match (want_ore, want_wood) {
                        (true, true) if s.wood < s.ore => Some(Move::Give(Item::Wood)),
                        (true, _) => Some(Move::Give(Item::Ore)),
                        (false, true) => Some(Move::Give(Item::Wood)),
                        (false, false) if s.out > 0 => Some(Move::Take(Item::Bauble)),
                        _ => None,
                    }
                }
            }
            Kind::Trampoline => s.item().map(Move::Take),
            Kind::GremlinGate | Kind::YetiGate => {
                if !s.unlocked && s.offered < s.demand() && p.baubles > 0 {
                    Some(Move::Give(Item::Bauble))
                } else if s.unlocked {
                    s.item().map(Move::Take)
                } else {
                    None
                }
            }
            Kind::Sleigh => {
                if self.sleigh_take {
                    (self.delivered > 0).then_some(Move::Take(Item::Bauble))
                } else {
                    (p.baubles > 0).then_some(Move::Give(Item::Bauble))
                }
            }
        };
        let Some(next) = next else {
            return false;
        };
        if let Move::Take(item) = next
            && !self.player.room(item)
        {
            self.pick_up(item);
            return false;
        }

        self.player.action = Some(Action::Hand);
        self.use_timer += dt;
        self.player.action_t = (self.use_timer / HAND_SECS).min(1.0);
        if self.use_timer < HAND_SECS {
            return true;
        }
        self.use_timer = 0.0;
        match next {
            Move::Take(item) => {
                let kind = self.structures[id as usize].as_ref().unwrap().kind;
                if kind == Kind::Sleigh {
                    self.delivered = self.delivered.saturating_sub(1);
                } else {
                    let s = self.structures[id as usize].as_mut().unwrap();
                    if s.is_relay() {
                        s.pad.pop_front();
                        s.progress = 0.0;
                    } else {
                        s.out -= 1;
                    }
                }
                *self.player.slot(item) += 1;
                self.events.push(Event::Took { tile, item });
            }
            Move::Give(item) => {
                *self.player.slot(item) -= 1;
                let kind = self.structures[id as usize].as_ref().unwrap().kind;
                match (kind, item) {
                    (Kind::Sleigh, _) => {
                        self.delivered += 1;
                        self.stats.baubles_by_hand += 1;
                        self.events.push(Event::Delivered {
                            total: self.delivered,
                            by_hand: true,
                        });
                    }
                    (Kind::GremlinGate | Kind::YetiGate, Item::Bauble) => {
                        let (offered, demand) = {
                            let s = self.structures[id as usize].as_mut().unwrap();
                            s.offered += 1;
                            s.since_output = 0.0;
                            (s.offered, s.demand())
                        };
                        self.events.push(Event::GateOffered {
                            tile,
                            kind,
                            offered,
                            demand,
                        });
                        self.try_unlock_gate(id);
                    }
                    (Kind::Workshop, Item::Wood) => {
                        self.structures[id as usize].as_mut().unwrap().wood += 1;
                    }
                    (Kind::Workshop, _) => {
                        self.structures[id as usize].as_mut().unwrap().ore += 1;
                    }
                    _ => {
                        self.structures[id as usize].as_mut().unwrap().fuel += 1.0;
                    }
                }
                self.events.push(Event::Gave { tile, item });
            }
        }
        true
    }

    fn blackout(&mut self) {
        self.stats.blackouts += 1;
        self.player.warmth = 60.0;
        if !self.has_gift(Gift::FurCoat) {
            self.player.wood = 0;
            self.player.ore = 0;
            self.player.baubles = 0;
        }
        self.player.vel = Vec2::ZERO;
        self.player.pos = self.campfire_tile.center() + Vec2::new(1.1, 0.6);
        self.player.thaw = BLACKOUT_THAW_SECS;
        self.player.action = None;
        self.goal = Goal::None;
        self.events.push(Event::Blackout);
    }
}

fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-6 {
        return a;
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    a + ab * t
}

fn point_segment_dist_sq(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    p.distance_squared(closest_point_on_segment(p, a, b))
}

fn toy_work_spot(home: Vec2, node: Vec2, kind: NodeKind, slot: u8) -> Vec2 {
    let from_node = (home - node).normalize_or(Vec2::X);
    let perp = Vec2::new(-from_node.y, from_node.x);
    let side = if slot == 0 { -0.22 } else { 0.22 };
    let stand = if kind == NodeKind::Pine { 0.56 } else { 0.68 };
    node + from_node * stand + perp * side
}
