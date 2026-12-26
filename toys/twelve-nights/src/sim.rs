//! Twelve Nights — the rules. One elf, one crashed sleigh, one very cold night.
//!
//! Heat is the whole economy: fires keep the elf alive *and* power the machines, fires eat
//! wood, and wood is also what every machine and belt is built from. Automate the fuel and
//! you are free to walk further; walk further and you find the star ore the sleigh needs.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use glam::Vec2;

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
pub const CUTTER_SECS: f32 = 3.0;
pub const DRILL_SECS: f32 = 3.4;
pub const BENCH_SECS: f32 = 4.0;
pub const BELT_SPEED: f32 = 1.7;
pub const OUT_CAP: u8 = 4;
pub const BENCH_WOOD_CAP: u8 = 6;
pub const BENCH_ORE_CAP: u8 = 6;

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
    Belt,
    Cutter,
    Drill,
    Brazier,
    Bench,
    Sleigh,
    Campfire,
}

impl Kind {
    /// What the player can build, in build-bar order.
    pub const BUILDABLE: [Kind; 5] = [
        Kind::Belt,
        Kind::Cutter,
        Kind::Brazier,
        Kind::Bench,
        Kind::Drill,
    ];

    /// `(wood, ore)` to build one.
    pub fn cost(self) -> (u32, u32) {
        match self {
            Kind::Belt => (1, 0),
            Kind::Cutter => (6, 0),
            Kind::Brazier => (5, 0),
            Kind::Bench => (8, 2),
            Kind::Drill => (8, 2),
            Kind::Sleigh | Kind::Campfire => (0, 0),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Belt => "Candy Belt",
            Kind::Cutter => "Woodcutter",
            Kind::Drill => "Star Drill",
            Kind::Brazier => "Brazier",
            Kind::Bench => "Tinker Bench",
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
        matches!(self, Kind::Cutter | Kind::Drill | Kind::Bench)
    }

    pub fn is_fire(self) -> bool {
        matches!(self, Kind::Brazier | Kind::Campfire)
    }
}

/// Why a machine is (not) running — drives the little status icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working,
    /// Outside every fire's glow.
    Cold,
    /// Nothing to harvest in reach, or missing ingredients.
    Starved,
    /// Output tray is full and the tile in front will not take it.
    Blocked,
    Idle,
}

#[derive(Clone, Debug)]
pub struct Structure {
    pub kind: Kind,
    pub tile: Tile,
    pub dir: Dir,
    pub timer: f32,
    pub wood: u8,
    pub ore: u8,
    pub out: u8,
    pub fuel: f32,
    /// Belts carry one item at a time.
    pub item: Option<Item>,
    pub progress: f32,
    /// Which way the belt's item came from (for drawing side-loads).
    pub from: Dir,
    pub status: Status,
    /// Seconds since this machine last produced something (for a visual kick).
    pub since_output: f32,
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
            item: None,
            progress: 0.0,
            from: dir.opposite(),
            status: Status::Idle,
            since_output: 9.0,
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
        Vec2::new(
            self.tile.x as f32 + w as f32 * 0.5,
            self.tile.z as f32 + d as f32 * 0.5,
        )
    }

    pub fn output_item(&self) -> Option<Item> {
        match self.kind {
            Kind::Cutter => Some(Item::Wood),
            Kind::Drill => Some(Item::Ore),
            Kind::Bench => Some(Item::Part),
            _ => None,
        }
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
            BuildError::OutOfBounds | BuildError::BadGround => "Too steep or icy to build here",
            BuildError::Occupied => "Something is already there",
            BuildError::TooFar => "Too far away — walk closer",
            BuildError::NeedWood => "Not enough wood",
            BuildError::NeedOre => "Not enough star ore",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Chop { tile: Tile },
    Mine { tile: Tile },
    /// A node's look changed (felled, regrown, or a boulder chipped smaller).
    NodeChanged { tile: Tile },
    /// The player put an item into a structure.
    Gave { tile: Tile, item: Item },
    /// The player took an item out of a structure.
    Took { tile: Tile, item: Item },
    Built { tile: Tile, kind: Kind },
    Removed { tile: Tile, kind: Kind },
    /// A machine harvested or crafted something.
    Produced { tile: Tile, item: Item },
    Delivered { total: u32, by_hand: bool },
    PocketsFull { item: Item },
    FireLow { tile: Tile },
    FireOut { tile: Tile },
    Blackout,
    Won,
    Lost,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub wood_by_hand: u32,
    pub wood_by_machine: u32,
    pub ore_by_hand: u32,
    pub ore_by_machine: u32,
    pub parts_by_hand: u32,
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

    pub fn campfire(&self) -> &Structure {
        self.structure_at(self.campfire_tile).expect("campfire")
    }

    /// Heat sources as `(centre, radius)`, refreshed every step.
    pub fn heat_sources(&self) -> &[(Vec2, f32)] {
        &self.heat
    }

    pub fn is_warm(&self, pos: Vec2) -> bool {
        self.heat
            .iter()
            .any(|(c, r)| c.distance_squared(pos) <= r * r)
    }

    /// Distance to the nearest warm spot (0 if already warm) and the source to head for.
    pub fn nearest_warmth(&self, pos: Vec2) -> Option<(f32, Vec2)> {
        self.heat
            .iter()
            .map(|(c, r)| ((c.distance(pos) - r).max(0.0), *c))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Is anything standing on this tile (machine, tree or boulder)?
    pub fn occupied(&self, tile: Tile) -> bool {
        self.structure_id_at(tile).is_some() || self.world.node_id_at(tile).is_some()
    }

    /// Could a machine go here, ignoring reach and cost?
    pub fn site_free(&self, tile: Tile) -> bool {
        self.world.buildable_ground(tile) && !self.occupied(tile)
    }

    /// Could a belt go here? Belts are less fussy: slopes and lake ice are fine.
    pub fn belt_free(&self, tile: Tile) -> bool {
        self.world.belt_ground(tile) && !self.occupied(tile)
    }

    pub fn can_build(&self, kind: Kind, tile: Tile) -> Result<(), BuildError> {
        if !tile.in_bounds() {
            return Err(BuildError::OutOfBounds);
        }
        let ground_ok = if kind == Kind::Belt {
            self.world.belt_ground(tile)
        } else {
            self.world.buildable_ground(tile)
        };
        if !ground_ok {
            return Err(BuildError::BadGround);
        }
        if self.world.node_id_at(tile).is_some() {
            return Err(BuildError::Occupied);
        }
        let relay = match self.structure_at(tile) {
            // Laying a belt over a belt just re-aims it.
            Some(s) if s.kind == Kind::Belt && kind == Kind::Belt => true,
            Some(_) => return Err(BuildError::Occupied),
            None => false,
        };
        if tile.center().distance(self.player.pos) > BUILD_REACH {
            return Err(BuildError::TooFar);
        }
        if !relay {
            let (wood, ore) = kind.cost();
            if self.player.wood < wood {
                return Err(BuildError::NeedWood);
            }
            if self.player.ore < ore {
                return Err(BuildError::NeedOre);
            }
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
            Some(s) if s.kind == Kind::Belt => s.item.is_some(),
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
        if let (Goal::Walk(a), Goal::Walk(b)) = (self.goal, goal) {
            if a.distance(b) < 0.6 {
                return;
            }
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

    pub fn build(&mut self, kind: Kind, tile: Tile, dir: Dir) -> Result<(), BuildError> {
        self.can_build(kind, tile)?;
        if let Some(id) = self.structure_id_at(tile) {
            // Re-aim an existing belt.
            if let Some(s) = self.structures[id as usize].as_mut() {
                s.dir = dir;
            }
            return Ok(());
        }
        let (wood, ore) = kind.cost();
        self.player.wood -= wood;
        self.player.ore -= ore;
        self.place(Structure::new(kind, tile, dir));
        self.stats.built += 1;
        self.events.push(Event::Built { tile, kind });
        self.rebuild_heat();
        Ok(())
    }

    /// Pack a machine back up: full refund, and anything inside it goes into your pockets.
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
        for item in s.item.into_iter().chain(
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

    fn place(&mut self, s: Structure) {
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
    }

    /// Shortest run of free tiles from `from` to a tile beside `target`, as belts to lay.
    /// `from` itself is the first belt; the last belt points into `target`.
    pub fn route_belts(&self, from: Tile, target: Tile, avoid: &[Tile]) -> Option<Vec<(Tile, Dir)>> {
        let target_id = self.structure_id_at(target);
        let is_target = |t: Tile| match target_id {
            Some(id) => self.structure_id_at(t) == Some(id),
            None => t == target,
        };
        let free = |t: Tile| self.belt_free(t) && !avoid.contains(&t);
        if !free(from) {
            return None;
        }
        let mut prev: Vec<i32> = vec![-2; (MAP * MAP) as usize];
        let mut queue = VecDeque::new();
        prev[from.idx()] = -1;
        queue.push_back(from);
        while let Some(t) = queue.pop_front() {
            for dir in Dir::ALL {
                let n = t.step(dir);
                if !n.in_bounds() {
                    continue;
                }
                if is_target(n) {
                    // Walk the chain back.
                    let mut path = vec![(t, dir)];
                    let mut cur = t;
                    while prev[cur.idx()] >= 0 {
                        let p = prev[cur.idx()];
                        let pt = Tile::new(p % MAP, p / MAP);
                        path.push((pt, Dir::between(pt, cur).expect("adjacent")));
                        cur = pt;
                    }
                    path.reverse();
                    return Some(path);
                }
                if prev[n.idx()] == -2 && free(n) {
                    prev[n.idx()] = t.idx() as i32;
                    queue.push_back(n);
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

    /// Offer an item to whatever stands on `tile`.
    fn give(&mut self, tile: Tile, item: Item, from: Dir) -> bool {
        let Some(id) = self.structure_id_at(tile) else {
            return false;
        };
        let Some(s) = self.structures[id as usize].as_mut() else {
            return false;
        };
        match (s.kind, item) {
            (Kind::Belt, _) if s.item.is_none() => {
                s.item = Some(item);
                s.progress = 0.0;
                s.from = from;
                true
            }
            (Kind::Brazier | Kind::Campfire, Item::Wood) if s.fuel <= FUEL_CAP - 1.0 => {
                s.fuel += 1.0;
                true
            }
            (Kind::Bench, Item::Wood) if s.wood < BENCH_WOOD_CAP => {
                s.wood += 1;
                true
            }
            (Kind::Bench, Item::Ore) if s.ore < BENCH_ORE_CAP => {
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

    fn step_structures(&mut self, dt: f32) {
        for id in 0..self.structures.len() {
            let Some(s) = self.structures[id].as_ref() else {
                continue;
            };
            let (kind, tile, dir) = (s.kind, s.tile, s.dir);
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
                Kind::Cutter | Kind::Drill => {
                    let warm = self.is_warm(tile.center());
                    let (want, period, item) = if kind == Kind::Cutter {
                        (NodeKind::Pine, CUTTER_SECS, Item::Wood)
                    } else {
                        (NodeKind::StarOre, DRILL_SECS, Item::Ore)
                    };
                    let out = self.structures[id].as_ref().unwrap().out;
                    let mut status = Status::Working;
                    let mut harvested = None;
                    if !warm {
                        status = Status::Cold;
                    } else if out >= OUT_CAP {
                        status = Status::Blocked;
                    } else if let Some(nid) = self.world.best_node_in_reach(tile, want) {
                        let s = self.structures[id].as_mut().unwrap();
                        s.timer += dt;
                        if s.timer >= period {
                            s.timer = 0.0;
                            s.out += 1;
                            s.since_output = 0.0;
                            harvested = Some(nid);
                        }
                    } else {
                        status = Status::Starved;
                    }
                    if let Some(nid) = harvested {
                        let node_tile = self.world.nodes[nid as usize].tile;
                        let emptied = self.world.take_from(nid);
                        if emptied || item == Item::Ore {
                            self.events.push(Event::NodeChanged { tile: node_tile });
                        }
                        match item {
                            Item::Wood => self.stats.wood_by_machine += 1,
                            _ => self.stats.ore_by_machine += 1,
                        }
                        self.events.push(Event::Produced { tile, item });
                    }
                    self.push_output(id, tile, dir, item);
                    let s = self.structures[id].as_mut().unwrap();
                    s.status = status;
                    s.since_output += dt;
                }
                Kind::Bench => {
                    let warm = self.is_warm(tile.center());
                    let s = self.structures[id].as_mut().unwrap();
                    let mut crafted = false;
                    s.status = if !warm {
                        Status::Cold
                    } else if s.out >= OUT_CAP {
                        Status::Blocked
                    } else if s.wood >= 1 && s.ore >= 1 {
                        s.timer += dt;
                        if s.timer >= BENCH_SECS {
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
                    if crafted {
                        self.events.push(Event::Produced {
                            tile,
                            item: Item::Part,
                        });
                    }
                    self.push_output(id, tile, dir, Item::Part);
                }
                Kind::Belt => {
                    let s = self.structures[id].as_mut().unwrap();
                    let Some(item) = s.item else { continue };
                    s.progress = (s.progress + BELT_SPEED * dt).min(1.0);
                    if s.progress >= 1.0 && self.give(tile.step(dir), item, dir.opposite()) {
                        let s = self.structures[id].as_mut().unwrap();
                        s.item = None;
                        s.progress = 0.0;
                    }
                }
                Kind::Sleigh => {}
            }
        }
    }

    fn push_output(&mut self, id: usize, tile: Tile, dir: Dir, item: Item) {
        if self.structures[id].as_ref().is_some_and(|s| s.out > 0)
            && self.give(tile.step(dir), item, dir.opposite())
        {
            self.structures[id].as_mut().unwrap().out -= 1;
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
        self.structure_at(t).is_some_and(|s| s.kind != Kind::Belt)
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
                if dx != 0
                    && dz != 0
                    && (self.nav_blocked(t.offset(dx, 0)) || self.nav_blocked(t.offset(0, dz)))
                {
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
                            Some(Kind::Belt) | None => 0.0,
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
            Kind::Cutter | Kind::Drill => s
                .output_item()
                .filter(|_| s.out > 0)
                .map(Move::Take),
            Kind::Bench => {
                if s.out > 0 && p.room(Item::Part) {
                    Some(Move::Take(Item::Part))
                } else {
                    let want_ore = p.ore > 0 && s.ore < BENCH_ORE_CAP;
                    let want_wood = p.wood > 0 && s.wood < BENCH_WOOD_CAP;
                    match (want_ore, want_wood) {
                        (true, true) if s.wood < s.ore => Some(Move::Give(Item::Wood)),
                        (true, _) => Some(Move::Give(Item::Ore)),
                        (false, true) => Some(Move::Give(Item::Wood)),
                        (false, false) if s.out > 0 => Some(Move::Take(Item::Part)),
                        _ => None,
                    }
                }
            }
            Kind::Belt => s.item.map(Move::Take),
            Kind::Sleigh => (p.parts > 0).then_some(Move::Give(Item::Part)),
        };
        let Some(next) = next else {
            return false;
        };
        if let Move::Take(item) = next {
            if !self.player.room(item) {
                self.pick_up(item);
                return false;
            }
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
                if s.kind == Kind::Belt {
                    s.item = None;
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
                    (Kind::Bench, Item::Wood) => s.wood += 1,
                    (Kind::Bench, _) => s.ore += 1,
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
