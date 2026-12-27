//! Twelve Nights — the rules. One elf, one crashed sleigh, one very cold night.
//!
//! Heat is the whole economy: fires keep the elf alive *and* thaw your wind-up toyboxes, fires
//! eat wood, and wood is also what every toybox and trampoline is built from. Automate the fuel
//! with Nutcracker toys and bouncing trampolines so you are free to walk further and bring home
//! the star ore the sleigh needs.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use glam::{Vec2, Vec3};

use crate::world::{Dir, MAP, NodeKind, ORE_HEAT_RADIUS, Tile, WALK_RADIUS, World};

/// Real seconds from dusk to dawn.
pub const NIGHT_SECS: f32 = 540.0;
/// Runners the sleigh needs before sunrise.
pub const PARTS_GOAL: u32 = 36;

pub const WOOD_CAP: u32 = 16;
pub const ORE_CAP: u32 = 8;
pub const PART_CAP: u32 = 8;

pub const WALK_SPEED: f32 = 4.2;
pub const USE_REACH: f32 = 1.3;
pub const BUILD_REACH: f32 = 8.5;

pub const CAMPFIRE_RADIUS: f32 = 7.0;
pub const EMBER_RADIUS: f32 = 3.0;
pub const BRAZIER_RADIUS: f32 = 5.0;
pub const FUEL_CAP: f32 = 12.0;
/// Seconds one log lasts in a fire.
pub const BURN_SECS: f32 = 10.0;

pub const CHOP_SECS: f32 = 0.7;
pub const MINE_SECS: f32 = 1.0;
pub const HAND_SECS: f32 = 0.16;

/// Seconds a clockwork Nutcracker spends chopping one log at a pine (2 per box).
pub const NUTCRACKER_WORK_SECS: f32 = 3.6;
/// Seconds a wind-up Tin-Bot spends chipping one star ore (2 per box).
pub const TINBOT_WORK_SECS: f32 = 4.4;
/// How fast wind-up toys march across the snow.
pub const TOY_WALK_SPEED: f32 = 2.7;
/// Number of wind-up toys inside each harvester toybox.
pub const TOYS_PER_BOX: u8 = 2;

/// Seconds the Teddy Toybox takes to hammer 1 wood + 1 ore into a sleigh runner.
pub const WORKSHOP_SECS: f32 = 4.0;

/// Radius (in tiles) a trampoline can catch from and bounce to in any direction.
pub const BOUNCE_RADIUS: f32 = 5.5;
/// Soft capacity of a trampoline pad for relayed cargo (prevents head-on deadlocks).
pub const TRAMPOLINE_CAP: usize = 3;
/// Base flight time plus per-tile duration of a trampoline arc.
pub const BOUNCE_BASE_SECS: f32 = 0.24;
pub const BOUNCE_PER_TILE_SECS: f32 = 0.085;
/// Brief squash-and-launch beat on a trampoline pad before firing.
pub const BOUNCE_DWELL_SECS: f32 = 0.14;
/// Minimum spacing between items popping out of a toybox onto a trampoline.
const TOYBOX_POP_SECS: f32 = 0.22;

pub const OUT_CAP: u8 = 4;
pub const WORKSHOP_WOOD_CAP: u8 = 6;
pub const WORKSHOP_ORE_CAP: u8 = 6;

pub const WARM_RATE: f32 = 16.0;
pub const BLACKOUT_PENALTY_SECS: f32 = 20.0;

const PLAYER_RADIUS: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Wood,
    Ore,
    Part,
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
            Kind::Sleigh | Kind::Campfire => (0, 0),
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

    pub fn is_producer(self) -> bool {
        matches!(self, Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop)
    }

    pub fn is_sink(self) -> bool {
        matches!(self, Kind::Campfire | Kind::Brazier | Kind::Workshop | Kind::Sleigh)
    }

    pub fn output_item(self) -> Option<Item> {
        match self {
            Kind::NutcrackerBox => Some(Item::Wood),
            Kind::MinerBox => Some(Item::Ore),
            Kind::Workshop => Some(Item::Part),
            _ => None,
        }
    }

    pub fn accepts(self, item: Item) -> bool {
        matches!(
            (self, item),
            (Kind::Campfire | Kind::Brazier, Item::Wood)
                | (Kind::Workshop, Item::Wood | Item::Ore)
                | (Kind::Sleigh, Item::Part)
        )
    }
}

/// One piece of cargo waiting on a trampoline pad for its next bounce.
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
    /// Outside every fire's glow (springs frozen stiff).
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
    /// Trampolines hold cargo briefly on the pad before springing it along the solved route.
    pub pad: VecDeque<PadItem>,
    pub progress: f32,
    pub status: Status,
    /// Seconds since this toybox/trampoline last launched or produced (for squash/boing kick).
    pub since_output: f32,
    /// 0 = shut (cold), 1 = open (warm & active), for toybox lids.
    pub lid_open: f32,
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
            pad: VecDeque::new(),
            progress: 0.0,
            status: Status::Idle,
            since_output: 9.0,
            lid_open: 0.0,
        }
    }

    pub fn lit(&self) -> bool {
        self.kind.is_fire() && self.fuel > 0.0
    }

    pub fn heat_radius(&self) -> f32 {
        match self.kind {
            Kind::Campfire if self.fuel > 0.0 => CAMPFIRE_RADIUS,
            Kind::Campfire => EMBER_RADIUS,
            Kind::Brazier if self.fuel > 0.0 => BRAZIER_RADIUS,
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

    /// Front item sitting on a trampoline pad, if any.
    pub fn item(&self) -> Option<Item> {
        self.pad.front().map(|p| p.item)
    }

    pub fn output_item(&self) -> Option<Item> {
        self.kind.output_item()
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
    Lost,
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
}

impl BuildError {
    pub fn message(self) -> &'static str {
        match self {
            BuildError::OutOfBounds | BuildError::BadGround => "Too steep or icy to place here",
            BuildError::Occupied => "Something is already there",
            BuildError::TooFar => "Too far away — walk closer",
            BuildError::NeedWood => "Not enough wood",
            BuildError::NeedOre => "Not enough star ore",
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
    /// A node's look changed (felled, regrown, or a boulder chipped smaller).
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
    Removed {
        tile: Tile,
        kind: Kind,
    },
    /// A toybox finished harvesting or crafting something.
    Produced {
        tile: Tile,
        item: Item,
    },
    /// A trampoline launched an item into the air.
    Bounce {
        from: Tile,
        to: Tile,
        item: Item,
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
    Won,
    Lost,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub wood_by_hand: u32,
    pub wood_by_toy: u32,
    pub ore_by_hand: u32,
    pub ore_by_toy: u32,
    pub parts_by_hand: u32,
    pub bounces: u32,
    pub built: u32,
    pub blackouts: u32,
    /// Seconds left on the clock when the last runner went in.
    pub time_to_spare: f32,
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
    pub parts: u32,
    pub action: Option<Action>,
    /// Progress through the current chop/mine/hand-over, 0..1.
    pub action_t: f32,
    pub in_warmth: bool,
}

impl Player {
    pub fn count(&self, item: Item) -> u32 {
        match item {
            Item::Wood => self.wood,
            Item::Ore => self.ore,
            Item::Part => self.parts,
        }
    }

    fn slot(&mut self, item: Item) -> &mut u32 {
        match item {
            Item::Wood => &mut self.wood,
            Item::Ore => &mut self.ore,
            Item::Part => &mut self.parts,
        }
    }

    pub fn cap(item: Item) -> u32 {
        match item {
            Item::Wood => WOOD_CAP,
            Item::Ore => ORE_CAP,
            Item::Part => PART_CAP,
        }
    }

    pub fn room(&self, item: Item) -> bool {
        self.count(item) < Self::cap(item)
    }
}

const NO_ID: u16 = u16::MAX;

#[derive(Clone, Debug)]
pub struct Sim {
    pub world: World,
    pub player: Player,
    pub phase: Phase,
    /// Seconds since dusk.
    pub time: f32,
    pub delivered: u32,
    pub goal: Goal,
    pub events: Vec<Event>,
    pub stats: Stats,
    pub sleigh_tile: Tile,
    pub campfire_tile: Tile,
    structures: Vec<Option<Structure>>,
    grid: Vec<u16>,
    free_ids: Vec<u16>,
    toys: Vec<Toy>,
    flying: Vec<FlyingItem>,
    heat: Vec<(Vec2, f32)>,
    move_input: Vec2,
    use_held: bool,
    /// What the hands are busy with, and for how long.
    use_target: Option<Tile>,
    use_timer: f32,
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
        let mut sim = Sim {
            player: Player {
                pos: camp.offset(0, 2).center() + Vec2::new(0.9, 0.3),
                vel: Vec2::ZERO,
                facing: Vec2::new(0.0, -1.0),
                warmth: 100.0,
                wood: 0,
                ore: 0,
                parts: 0,
                action: None,
                action_t: 0.0,
                in_warmth: true,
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
            structures: Vec::new(),
            grid: vec![NO_ID; (MAP * MAP) as usize],
            free_ids: Vec::new(),
            toys: Vec::new(),
            flying: Vec::new(),
            heat: Vec::new(),
            move_input: Vec2::ZERO,
            use_held: false,
            use_target: None,
            use_timer: 0.0,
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
        sim.rebuild_heat();
        sim
    }

    // ---------------------------------------------------------------- queries

    pub fn time_left(&self) -> f32 {
        (NIGHT_SECS - self.time).max(0.0)
    }

    /// 0 at dusk, 1 at dawn.
    pub fn night_progress(&self) -> f32 {
        (self.time / NIGHT_SECS).clamp(0.0, 1.0)
    }

    /// Warmth lost per second out in the open. The small hours bite hardest.
    pub fn chill(&self) -> f32 {
        let t = self.night_progress();
        2.6 + 3.0 * t * t.sqrt()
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

    pub fn campfire(&self) -> &Structure {
        self.structure_at(self.campfire_tile).expect("campfire")
    }

    /// Heat sources as `(centre, radius)`, refreshed every step.
    pub fn heat_sources(&self) -> &[(Vec2, f32)] {
        &self.heat
    }

    pub fn is_warm(&self, pos: Vec2) -> bool {
        self.heat.iter().any(|(c, r)| c.distance_squared(pos) <= r * r)
    }

    /// Distance to the nearest warm spot (0 if already warm) and the source to head for.
    pub fn nearest_warmth(&self, pos: Vec2) -> Option<(f32, Vec2)> {
        self.heat
            .iter()
            .map(|(c, r)| ((c.distance(pos) - r).max(0.0), *c))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Is anything standing on this tile (structure, tree or boulder)?
    pub fn occupied(&self, tile: Tile) -> bool {
        self.structure_id_at(tile).is_some() || self.world.node_id_at(tile).is_some()
    }

    /// Could a toybox or brazier go here, ignoring reach and cost?
    pub fn site_free(&self, tile: Tile) -> bool {
        self.world.buildable_ground(tile) && !self.occupied(tile)
    }

    /// Could a trampoline go here? Trampolines cope with slopes and lake ice; only bare rock stops them.
    pub fn trampoline_free(&self, tile: Tile) -> bool {
        self.world.trampoline_ground(tile) && !self.occupied(tile)
    }

    /// Whether two structures can exchange cargo through a trampoline bounce.
    fn structures_within_bounce(a: &Structure, b: &Structure) -> Option<(Tile, Tile, f32)> {
        if a.kind != Kind::Trampoline && b.kind != Kind::Trampoline {
            return None;
        }
        let ta = a.nearest_tile(b.centre());
        let tb = b.nearest_tile(a.centre());
        let d = ta.center().distance(tb.center());
        (d <= BOUNCE_RADIUS).then_some((ta, tb, d))
    }

    /// Whether a producer touches a sink closely enough for a direct hand-off without a trampoline.
    fn can_direct_handoff(producer: &Structure, sink: &Structure) -> bool {
        let tb = sink.nearest_tile(producer.tile.center());
        producer.tile.cheb(tb) <= 1
    }

    /// Structures that would connect to a hypothetical `kind` placed at `tile`, for build previews.
    pub fn bounce_links_for(&self, kind: Kind, tile: Tile) -> Vec<(Tile, Tile, Kind)> {
        let mut links = Vec::new();
        let probe = Structure::new(kind, tile, Dir::N);
        for s in self.structures() {
            if s.tile == tile {
                continue;
            }
            if let Some((ta, tb, _)) = Self::structures_within_bounce(&probe, s) {
                links.push((ta, tb, s.kind));
            } else if kind.is_producer()
                && kind.output_item().is_some_and(|it| s.kind.accepts(it))
                && Self::can_direct_handoff(&probe, s)
            {
                links.push((tile, s.nearest_tile(tile.center()), s.kind));
            } else if s.kind.is_producer()
                && s.kind.output_item().is_some_and(|it| kind.accepts(it))
                && Self::can_direct_handoff(s, &probe)
            {
                links.push((s.tile, tile, s.kind));
            }
        }
        links
    }

    /// All undirected links involving at least one trampoline, for rendering the bounce network.
    pub fn active_network_links(&self) -> Vec<(Tile, Tile)> {
        let mut links = Vec::new();
        for (i, slot) in self.structures.iter().enumerate() {
            let Some(a) = slot.as_ref() else {
                continue;
            };
            for b in self.structures[i + 1..].iter().flatten() {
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
                    && a.kind.output_item().is_some_and(|it| b.kind.accepts(it))
                    && Self::can_direct_handoff(a, b))
                || (b.kind.is_producer()
                    && b.kind.output_item().is_some_and(|it| a.kind.accepts(it))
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
            if u != start_id && us.kind != Kind::Trampoline {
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
                    && vs.kind.accepts(item)
                    && Self::can_direct_handoff(start, vs);
                let bounce = Self::structures_within_bounce(us, vs).is_some()
                    && (vs.kind == Kind::Trampoline || vs.kind.accepts(item));
                if !direct && !bounce {
                    continue;
                }
                if vs.kind.accepts(item) && v != start_id as usize {
                    return true;
                }
                if vs.kind == Kind::Trampoline {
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
        if !tile.in_bounds() {
            return Err(BuildError::OutOfBounds);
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
        if tile.center().distance(self.player.pos) > BUILD_REACH {
            return Err(BuildError::TooFar);
        }
        let (wood, ore) = kind.cost();
        if self.player.wood < wood {
            return Err(BuildError::NeedWood);
        }
        if self.player.ore < ore {
            return Err(BuildError::NeedOre);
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
        if let Some(n) = self.world.node_at(tile) {
            return n.amount > 0;
        }
        match self.structure_at(tile) {
            Some(s) if s.kind == Kind::Trampoline => !s.pad.is_empty(),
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
                // Face a nearby trampoline if one is already waiting; otherwise face camp.
                let nearest_pad = self
                    .structures()
                    .filter(|s| s.kind == Kind::Trampoline)
                    .map(|s| (s.tile.center().distance(c), s.tile.center()))
                    .filter(|(d, _)| *d <= BOUNCE_RADIUS)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, p)| p);
                let aim = nearest_pad.unwrap_or_else(|| self.campfire_tile.center());
                Dir::nearest(aim - c)
            }
            _ => Dir::N,
        }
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

    /// Pack a toybox, brazier, or trampoline back up: full refund, including anything inside,
    /// carried by its toys, or flying toward it.
    pub fn remove(&mut self, tile: Tile) -> bool {
        let Some(id) = self.structure_id_at(tile) else {
            return false;
        };
        let Some(s) = self.structures[id as usize].clone() else {
            return false;
        };
        if matches!(s.kind, Kind::Sleigh | Kind::Campfire) {
            return false;
        }
        if s.tile.center().distance(self.player.pos) > BUILD_REACH {
            return false;
        }
        let (wood, ore) = s.kind.cost();
        let mut wood = wood + s.wood as u32 + s.fuel.floor() as u32;
        let mut ore = ore + s.ore as u32;
        let mut parts = 0;

        for item in s.pad.iter().map(|p| p.item).chain(
            s.output_item()
                .into_iter()
                .flat_map(|i| std::iter::repeat_n(i, s.out as usize)),
        ) {
            match item {
                Item::Wood => wood += 1,
                Item::Ore => ore += 1,
                Item::Part => parts += 1,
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
                        Item::Part => parts += 1,
                    }
                }
            } else {
                kept_toys.push(toy);
            }
        }
        self.toys = kept_toys;

        // Catch any mid-air items currently heading straight for the removed structure,
        // and clear goals pointing at a removed sink so mid-route items re-route cleanly.
        let mut kept_flying = Vec::with_capacity(self.flying.len());
        for mut f in std::mem::take(&mut self.flying) {
            if f.to_id == id {
                match f.item {
                    Item::Wood => wood += 1,
                    Item::Ore => ore += 1,
                    Item::Part => parts += 1,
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

        // A refund may overfill your pockets; you just cannot pick up more until they empty.
        self.player.wood += wood;
        self.player.ore += ore;
        self.player.parts += parts;
        self.structures[id as usize] = None;
        self.grid[tile.idx()] = NO_ID;
        self.free_ids.push(id);
        self.events.push(Event::Removed { tile, kind: s.kind });
        self.rebuild_heat();
        true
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
    /// Returns an empty list if `from` touches `target` directly. Prefers reusing trampolines
    /// already placed or listed in `reuse`.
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
        let is_reusable =
            |t: Tile| self.structure_at(t).is_some_and(|s| s.kind == Kind::Trampoline) || reuse.contains(&t);
        let can_step = |t: Tile| {
            t.in_bounds() && t != from && (is_reusable(t) || (self.trampoline_free(t) && !avoid.contains(&t)))
        };

        const NEW_COST: u32 = 100;
        const REUSE_COST: u32 = 15;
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
        // Prefer longer jumps first for clean paths.
        offsets.sort_by_key(|a| Reverse(a.0 * a.0 + a.1 * a.1));

        let heuristic = |t: Tile| -> u32 {
            let d = target_dist(t);
            if d <= BOUNCE_RADIUS {
                return 0;
            }
            let hops_direct = ((d - BOUNCE_RADIUS) / BOUNCE_RADIUS).ceil() as u32;
            let mut h = hops_direct * NEW_COST;
            for &r in reuse {
                let dr = t.center().distance(r.center());
                let hops_r = if dr <= BOUNCE_RADIUS {
                    0
                } else {
                    ((dr - BOUNCE_RADIUS) / BOUNCE_RADIUS).ceil() as u32
                };
                h = h.min(hops_r * NEW_COST + REUSE_COST);
            }
            h
        };

        let mut best_cost = vec![u32::MAX; (MAP * MAP) as usize];
        let mut prev = vec![-2i32; (MAP * MAP) as usize];
        let mut open: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();

        // Seed with all valid first trampolines within BOUNCE_RADIUS of `from`.
        for &(dx, dz) in &offsets {
            let n = from.offset(dx, dz);
            if !can_step(n) {
                continue;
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
        }

        let mut budget = 4000;
        while let Some(Reverse((_, g, idx))) = open.pop() {
            if g > best_cost[idx] {
                continue;
            }
            let t = Tile::new(idx as i32 % MAP, idx as i32 / MAP);
            if target_dist(t) <= BOUNCE_RADIUS {
                let mut path = Vec::new();
                let mut cur = idx as i32;
                while cur >= 0 {
                    path.push(Tile::new(cur % MAP, cur / MAP));
                    cur = prev[cur as usize];
                }
                path.reverse();
                return Some(path);
            }
            budget -= 1;
            if budget == 0 {
                return None;
            }
            for &(dx, dz) in &offsets {
                let n = t.offset(dx, dz);
                if !can_step(n) {
                    continue;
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
        self.rebuild_heat();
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

        if self.delivered >= PARTS_GOAL {
            self.phase = Phase::Won;
            self.stats.time_to_spare = self.time_left();
            self.events.push(Event::Won);
        } else if self.time >= NIGHT_SECS {
            self.phase = Phase::Lost;
            self.events.push(Event::Lost);
        }
    }

    fn rebuild_heat(&mut self) {
        self.heat.clear();
        for s in self.structures.iter().flatten() {
            let r = s.heat_radius();
            if r > 0.0 {
                self.heat.push((s.centre(), r));
            }
        }
        for id in &self.world.ore_nodes {
            let n = &self.world.nodes[*id as usize];
            if n.amount > 0 {
                self.heat.push((n.tile.center(), ORE_HEAT_RADIUS));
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

    /// Count items anywhere in the trampoline network (mid-air or waiting on pads)
    /// already reserved for `sink_id`, optionally excluding one item whose goal is `exclude_goal`.
    fn reserved_for(&self, sink_id: u16, item: Item, exclude_goal: Option<u16>) -> usize {
        let mut count = self
            .flying
            .iter()
            .filter(|f| f.item == item && f.goal_id == Some(sink_id))
            .count();
        for s in self.structures.iter().flatten() {
            if s.kind == Kind::Trampoline {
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
    /// Lower tier/need is served first: urgent fires beat everything, then hungry workshops,
    /// then healthy fires, then workshop top-ups, then full fire top-ups.
    fn sink_priority(&self, sink_id: u16, item: Item, exclude_goal: Option<u16>) -> Option<(u8, u32)> {
        let s = self.structures.get(sink_id as usize)?.as_ref()?;
        if !s.kind.accepts(item) {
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
            (Kind::Sleigh, Item::Part) => Some((0, 0)),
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
                && s.kind == Kind::Trampoline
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
            // Only the start node (producer or trampoline) and relay trampolines expand onward.
            if u != start_id && us.kind != Kind::Trampoline {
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
                    && vs.kind.accepts(item)
                    && Self::can_direct_handoff(start, vs)
                {
                    Some(10)
                } else if let Some((_, _, d)) = Self::structures_within_bounce(us, vs) {
                    if vs.kind == Kind::Trampoline {
                        Some(100 + pad_load[v_idx] * 25 + (d * 2.0).round() as u32)
                    } else if vs.kind.accepts(item) {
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

        // Collect all reachable sinks that still have unreserved capacity.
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

        // Keep an in-transit item heading to its chosen sink unless a fire is critically low.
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
            (Kind::Sleigh, Item::Part) => true,
            _ => false,
        }
    }

    /// Deliver an item into structure `dest_id`.
    fn give_id(&mut self, dest_id: u16, item: Item, goal: Option<u16>) -> bool {
        let Some(s) = self.structures.get_mut(dest_id as usize).and_then(|s| s.as_mut()) else {
            return false;
        };
        match (s.kind, item) {
            (Kind::Trampoline, _) => {
                if s.pad.is_empty() {
                    s.progress = 0.0;
                }
                s.pad.push_back(PadItem { item, goal });
                s.since_output = 0.0;
                true
            }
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
            (Kind::Sleigh, Item::Part) => {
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
                Some(s) if s.kind == Kind::Trampoline => {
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
                // Ultimate safety net: nothing is ever lost even if both ends vanished.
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
            let warm = self.is_warm(home_tile.center());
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
                        toy.rest -= dt;
                        continue;
                    }
                    // Prefer a different tree/boulder from our box-mate so they fan out across the grove.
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
                    let step = TOY_WALK_SPEED * dt;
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
                        toy.work_timer += dt;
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
                        let step = TOY_WALK_SPEED * dt;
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
            let (kind, tile) = (s.kind, s.tile);
            match kind {
                Kind::Campfire | Kind::Brazier => {
                    let s = self.structures[id].as_mut().unwrap();
                    if s.fuel > 0.0 {
                        let before = s.fuel;
                        s.fuel = (s.fuel - dt / BURN_SECS).max(0.0);
                        if s.fuel <= 0.0 {
                            self.events.push(Event::FireOut { tile });
                        } else if before >= 2.0 && s.fuel < 2.0 {
                            self.events.push(Event::FireLow { tile });
                        }
                    }
                }
                Kind::NutcrackerBox | Kind::MinerBox => {
                    let warm = self.is_warm(tile.center());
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
                    let warm = self.is_warm(tile.center());
                    let s = self.structures[id].as_mut().unwrap();
                    let mut crafted = false;
                    s.status = if !warm {
                        Status::Cold
                    } else if s.out >= OUT_CAP {
                        Status::Blocked
                    } else if s.wood >= 1 && s.ore >= 1 {
                        s.timer += dt;
                        if s.timer >= WORKSHOP_SECS {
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
                        self.events.push(Event::Produced { tile, item: Item::Part });
                    }
                    self.push_output(id as u16, Item::Part);
                }
                Kind::Trampoline => {
                    let (front, ready, wait_secs) = {
                        let s = self.structures[id].as_mut().unwrap();
                        s.since_output += dt;
                        let Some(&front) = s.pad.front() else {
                            s.status = Status::Idle;
                            s.progress = 0.0;
                            s.timer = 0.0;
                            continue;
                        };
                        s.progress = (s.progress + dt / BOUNCE_DWELL_SECS).min(1.0);
                        (front, s.progress >= 1.0, s.timer)
                    };
                    if !ready {
                        continue;
                    }
                    if let Some((dest_id, hop_id)) = self.route_item(id as u16, front.item, front.goal, front.goal) {
                        let hop_is_tramp = self.structures[hop_id as usize]
                            .as_ref()
                            .is_some_and(|h| h.kind == Kind::Trampoline);
                        let can_launch = if hop_is_tramp {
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
                Kind::Sleigh => {}
            }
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
        let hop_is_tramp = self.structures[hop_id as usize]
            .as_ref()
            .is_some_and(|s| s.kind == Kind::Trampoline);
        if !hop_is_tramp && hop_id == dest_id {
            // Direct adjacent hand-off (e.g., Teddy Toybox beside the Sleigh).
            if self.give_id(dest_id, item, None) {
                self.structures[id as usize].as_mut().unwrap().out -= 1;
            }
            return;
        }
        if !hop_is_tramp || since_output < TOYBOX_POP_SECS {
            return;
        }
        // Only inject into an idle trampoline so producers never flood a chain.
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
        // --- where do the feet want to go?
        let mut wish = self.move_input;
        let mut use_tile = None;
        let manual = wish.length_squared() > 1e-4;
        if self.use_held && !manual {
            use_tile = self.focus();
        }
        if !manual && !self.use_held {
            // Somewhere that cannot be reached (inside a boulder, past the rim): stop trying.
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

        // --- hands
        match use_tile {
            Some(tile) => {
                if self.use_target != Some(tile) {
                    self.use_target = Some(tile);
                    self.use_timer = 0.0;
                    self.full_warned = false;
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
                self.player.action = None;
                self.player.action_t = 0.0;
            }
        }

        // --- feet
        let shiver = if self.player.warmth < 25.0 { 0.72 } else { 1.0 };
        let target_vel = wish * WALK_SPEED * shiver;
        let k = (dt * 14.0).min(1.0);
        self.player.vel += (target_vel - self.player.vel) * k;
        if use_tile.is_some() && !manual {
            self.player.vel = Vec2::ZERO;
        }
        let mut pos = self.player.pos + self.player.vel * dt;
        if self.player.vel.length_squared() > 0.25 && use_tile.is_none() {
            self.player.facing = self.player.vel.normalize();
        }
        pos = self.collide(pos);
        self.player.pos = self.world.clamp_walk(pos);

        // --- warmth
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
        if !t.in_bounds() || t.center().distance(self.world.centre()) > WALK_RADIUS {
            return true;
        }
        if let Some(n) = self.world.node_at(t) {
            // Pines only slow you down: there is room to brush past a trunk.
            return n.kind == NodeKind::StarOre;
        }
        self.structure_at(t).is_some_and(|s| s.kind != Kind::Trampoline)
    }

    fn nav_slow(&self, t: Tile) -> bool {
        self.world
            .node_at(t)
            .is_some_and(|n| n.kind == NodeKind::Pine && n.amount > 0)
    }

    /// A* over the tile grid. `use_tile` set: stop beside that thing; otherwise stop at `target`.
    /// Returns waypoints in reverse order (last one first), or `None` if there is no way.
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
        let h = |t: Tile| -> u32 {
            let dx = (t.x - goal_tile.x).unsigned_abs();
            let dz = (t.z - goal_tile.z).unsigned_abs();
            10 * dx.max(dz) + 4 * dx.min(dz)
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
        let mut budget = 6000;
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
                let walk_target = use_tile.is_none() && n == goal_tile;
                if self.nav_blocked(n) && !walk_target {
                    continue;
                }
                // No squeezing diagonally between two obstacles.
                if dx != 0 && dz != 0 && (self.nav_blocked(t.offset(dx, 0)) || self.nav_blocked(t.offset(0, dz))) {
                    continue;
                }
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

    /// Is the straight walk from `a` to `b` free of obstacles (with elbow room)?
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

    /// Pick the direction to walk in order to reach `target`, routing around obstacles.
    fn navigate(&mut self, target: Vec2, use_tile: Option<Tile>, dt: f32) -> Vec2 {
        let pos = self.player.pos;
        if !self.path_valid {
            self.path = self.find_path(target, use_tile).unwrap_or_default();
            self.path_valid = true;
        }
        // Cut corners: skip waypoints we can already walk straight past.
        while self.path.len() >= 2 && self.clear_line(pos, self.path[self.path.len() - 2]) {
            self.path.pop();
        }
        // A waypoint under a pine cannot be stood on (the trunk is in the way): near is enough.
        if self.path.last().is_some_and(|wp| {
            let near = if self.nav_slow(Tile::of(*wp)) { 0.6 } else { 0.22 };
            wp.distance(pos) < near
        }) {
            self.path.pop();
        }
        let aim = self.path.last().copied().unwrap_or(target);
        let dir = (aim - pos).normalize_or_zero();

        // Wedged against something the plan did not know about? Step aside and re-plan.
        self.stuck_timer += dt;
        if self.stuck_timer > 0.5 {
            if pos.distance(self.stuck_anchor) < 0.3 {
                self.sidestep = 0.45;
                self.side_sign = -self.side_sign;
                self.path_valid = false;
                // Only count it against the goal if we are no nearer than we have ever been.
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

    /// The point to walk at in order to use `tile` (the nearest tile of a big structure).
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

    fn collide(&self, mut pos: Vec2) -> Vec2 {
        let here = Tile::of(pos);
        for _ in 0..2 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let t = here.offset(dx, dz);
                    let r = if let Some(n) = self.world.node_at(t) {
                        match n.kind {
                            NodeKind::Pine if n.amount == 0 => 0.0,
                            NodeKind::Pine => 0.12,
                            NodeKind::StarOre => 0.36,
                        }
                    } else {
                        match self.structure_at(t).map(|s| s.kind) {
                            Some(Kind::Trampoline) | None => 0.0,
                            Some(Kind::Sleigh) => 0.52,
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
        pos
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
        // Trees and boulders.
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

        // What would one hand-over be?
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
                if s.out > 0 && p.room(Item::Part) {
                    Some(Move::Take(Item::Part))
                } else {
                    let want_ore = p.ore > 0 && s.ore < WORKSHOP_ORE_CAP;
                    let want_wood = p.wood > 0 && s.wood < WORKSHOP_WOOD_CAP;
                    match (want_ore, want_wood) {
                        (true, true) if s.wood < s.ore => Some(Move::Give(Item::Wood)),
                        (true, _) => Some(Move::Give(Item::Ore)),
                        (false, true) => Some(Move::Give(Item::Wood)),
                        (false, false) if s.out > 0 => Some(Move::Take(Item::Part)),
                        _ => None,
                    }
                }
            }
            Kind::Trampoline => s.item().map(Move::Take),
            Kind::Sleigh => (p.parts > 0).then_some(Move::Give(Item::Part)),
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
                let s = self.structures[id as usize].as_mut().unwrap();
                if s.kind == Kind::Trampoline {
                    s.pad.pop_front();
                    s.progress = 0.0;
                } else {
                    s.out -= 1;
                }
                *self.player.slot(item) += 1;
                self.events.push(Event::Took { tile, item });
            }
            Move::Give(item) => {
                *self.player.slot(item) -= 1;
                let s = self.structures[id as usize].as_mut().unwrap();
                match (s.kind, item) {
                    (Kind::Sleigh, _) => {
                        self.delivered += 1;
                        self.stats.parts_by_hand += 1;
                        self.events.push(Event::Delivered {
                            total: self.delivered,
                            by_hand: true,
                        });
                    }
                    (Kind::Workshop, Item::Wood) => s.wood += 1,
                    (Kind::Workshop, _) => s.ore += 1,
                    _ => s.fuel += 1.0,
                }
                self.events.push(Event::Gave { tile, item });
            }
        }
        true
    }

    fn blackout(&mut self) {
        self.stats.blackouts += 1;
        self.player.warmth = 55.0;
        self.player.wood = 0;
        self.player.ore = 0;
        self.player.parts = 0;
        self.player.vel = Vec2::ZERO;
        self.player.pos = self.campfire_tile.center() + Vec2::new(1.1, 0.6);
        self.goal = Goal::None;
        self.time = (self.time + BLACKOUT_PENALTY_SECS).min(NIGHT_SECS);
        self.events.push(Event::Blackout);
    }
}

fn toy_work_spot(home: Vec2, node: Vec2, kind: NodeKind, slot: u8) -> Vec2 {
    let from_node = (home - node).normalize_or(Vec2::X);
    let perp = Vec2::new(-from_node.y, from_node.x);
    let side = if slot == 0 { -0.22 } else { 0.22 };
    let stand = if kind == NodeKind::Pine { 0.56 } else { 0.68 };
    node + from_node * stand + perp * side
}
