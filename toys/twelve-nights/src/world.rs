//! The crash site: a seeded valley of snow, frozen lakes, pine groves and fallen-star ore,
//! ringed by mountains. Pure data + maths so it runs (and is tested) natively.

use std::f32::consts::TAU;

use engine::sim::Rng;
use glam::{Vec2, Vec3};

/// The valley is `MAP` x `MAP` tiles, one world unit each.
pub const MAP: i32 = 96;
/// The player can roam this far from the centre before the mountains turn them back.
pub const WALK_RADIUS: f32 = 41.0;
/// Machines reach this many tiles in every direction (a 5x5 square).
pub const HARVEST_REACH: i32 = 2;

pub const PINE_WOOD: u8 = 5;
pub const PINE_REGROW_SECS: f32 = 70.0;
pub const NEAR_ORE: u8 = 12;
pub const FAR_ORE: u8 = 18;
/// Fallen-star ore glows warm for as long as there is any left in the boulder.
pub const ORE_HEAT_RADIUS: f32 = 3.0;

const LAKE_LEVEL: f32 = -1.15;
const BASE_Y: f32 = 2.0;
const NO_NODE: u16 = u16::MAX;
/// A tile is flat enough to build on when its corners differ by no more than this.
const BUILD_SLOPE: f32 = 0.48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tile {
    pub x: i32,
    pub z: i32,
}

impl Tile {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    pub fn of(pos: Vec2) -> Self {
        Self::new(pos.x.floor() as i32, pos.y.floor() as i32)
    }

    pub fn in_bounds(self) -> bool {
        self.x >= 0 && self.z >= 0 && self.x < MAP && self.z < MAP
    }

    pub fn idx(self) -> usize {
        (self.z * MAP + self.x) as usize
    }

    pub fn center(self) -> Vec2 {
        Vec2::new(self.x as f32 + 0.5, self.z as f32 + 0.5)
    }

    pub fn step(self, dir: Dir) -> Self {
        let (dx, dz) = dir.delta();
        Self::new(self.x + dx, self.z + dz)
    }

    pub fn offset(self, dx: i32, dz: i32) -> Self {
        Self::new(self.x + dx, self.z + dz)
    }

    /// Chebyshev (king-move) distance.
    pub fn cheb(self, other: Tile) -> i32 {
        (self.x - other.x).abs().max((self.z - other.z).abs())
    }

    pub fn dist(self, other: Tile) -> f32 {
        self.center().distance(other.center())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    N,
    E,
    S,
    W,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];

    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::N => (0, -1),
            Dir::E => (1, 0),
            Dir::S => (0, 1),
            Dir::W => (-1, 0),
        }
    }

    pub fn vec(self) -> Vec2 {
        let (dx, dz) = self.delta();
        Vec2::new(dx as f32, dz as f32)
    }

    pub fn cw(self) -> Dir {
        match self {
            Dir::N => Dir::E,
            Dir::E => Dir::S,
            Dir::S => Dir::W,
            Dir::W => Dir::N,
        }
    }

    pub fn opposite(self) -> Dir {
        self.cw().cw()
    }

    /// Rotation about +Y that turns a model facing -Z (north) to face this way.
    pub fn yaw(self) -> f32 {
        match self {
            Dir::N => 0.0,
            Dir::E => -TAU * 0.25,
            Dir::S => TAU * 0.5,
            Dir::W => TAU * 0.25,
        }
    }

    /// The direction of a single-tile step from `a` to `b`, if they are orthogonal neighbours.
    pub fn between(a: Tile, b: Tile) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| a.step(*d) == b)
    }

    /// The compass direction closest to a free vector.
    pub fn nearest(v: Vec2) -> Dir {
        if v.x.abs() > v.y.abs() {
            if v.x > 0.0 { Dir::E } else { Dir::W }
        } else if v.y > 0.0 {
            Dir::S
        } else {
            Dir::N
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Snow,
    Ice,
    Rock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Pine,
    StarOre,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub tile: Tile,
    pub amount: u8,
    pub max: u8,
    /// Seconds a felled pine has spent growing back.
    pub regrow: f32,
}

#[derive(Clone, Debug)]
pub struct World {
    pub seed: u64,
    /// Corner heights, `(MAP + 1)^2`.
    heights: Vec<f32>,
    ground: Vec<Ground>,
    buildable: Vec<bool>,
    pub nodes: Vec<Node>,
    node_grid: Vec<u16>,
    /// Indices of the star-ore nodes (they are heat sources, so the sim walks them every step).
    pub ore_nodes: Vec<u16>,
    /// Centres of the ore deposits, nearest first.
    pub deposits: Vec<Tile>,
    pub camp: Tile,
}

fn hash2(seed: u64, x: i32, z: i32) -> f32 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / (1u32 << 24) as f32
}

/// A stable 0..1 hash of a tile, for cosmetic variety (tree size, boulder turn).
pub fn tile_hash(seed: u64, tile: Tile, salt: u64) -> f32 {
    hash2(seed ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93), tile.x, tile.z)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0.0, 1.0))
}

fn value_noise(seed: u64, x: f32, z: f32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = smooth(x - x0);
    let fz = smooth(z - z0);
    let (xi, zi) = (x0 as i32, z0 as i32);
    let a = hash2(seed, xi, zi);
    let b = hash2(seed, xi + 1, zi);
    let c = hash2(seed, xi, zi + 1);
    let d = hash2(seed, xi + 1, zi + 1);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fz
}

fn fbm(seed: u64, x: f32, z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += amp * value_noise(seed.wrapping_add(o as u64 * 7919), x * freq, z * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

impl World {
    pub fn generate(seed: u64) -> World {
        let mut rng = Rng::new(seed ^ 0x51E1_6400_C0FF_EE00);
        for _ in 0..8 {
            rng.next_u64();
        }
        let camp = Tile::new(MAP / 2, MAP / 2);
        let centre = Vec2::splat(MAP as f32 * 0.5);
        let n1 = MAP + 1;

        let mut heights = vec![0.0f32; (n1 * n1) as usize];
        for cz in 0..n1 {
            for cx in 0..n1 {
                let p = Vec2::new(cx as f32, cz as f32);
                let d = p.distance(centre);
                let n = fbm(seed, p.x * 0.05, p.y * 0.05, 4);
                let mut h = (n - 0.5) * 8.5;
                // The sleigh ploughed a flat shelf into the snow.
                let camp_k = 1.0 - smoothstep(5.5, 12.0, d);
                h *= 1.0 - camp_k;
                h = h.max(LAKE_LEVEL);
                // Mountains close the valley in.
                let edge = smoothstep(39.5, 48.0, d);
                let crag = hash2(seed ^ 0xABCD, cx, cz);
                h += edge * edge * (13.0 + crag * 5.0) + edge * crag * 1.2;
                heights[(cz * n1 + cx) as usize] = h + BASE_Y;
            }
        }

        let corner = |cx: i32, cz: i32| heights[(cz * n1 + cx) as usize];
        let mut ground = vec![Ground::Snow; (MAP * MAP) as usize];
        let mut buildable = vec![false; (MAP * MAP) as usize];
        for z in 0..MAP {
            for x in 0..MAP {
                let hs = [corner(x, z), corner(x + 1, z), corner(x, z + 1), corner(x + 1, z + 1)];
                let lo = hs.iter().cloned().fold(f32::MAX, f32::min);
                let hi = hs.iter().cloned().fold(f32::MIN, f32::max);
                let t = Tile::new(x, z);
                let d = t.center().distance(centre);
                let g = if hi <= LAKE_LEVEL + BASE_Y + 1e-3 {
                    Ground::Ice
                } else if hi - lo > 0.8 || d > WALK_RADIUS + 1.5 {
                    Ground::Rock
                } else {
                    Ground::Snow
                };
                ground[t.idx()] = g;
                buildable[t.idx()] = g == Ground::Snow && hi - lo <= BUILD_SLOPE && d < WALK_RADIUS;
            }
        }

        let mut world = World {
            seed,
            heights,
            ground,
            buildable,
            nodes: Vec::new(),
            node_grid: vec![NO_NODE; (MAP * MAP) as usize],
            ore_nodes: Vec::new(),
            deposits: Vec::new(),
            camp,
        };

        // Tiles nothing natural may grow on: the camp itself and the ore deposits.
        let mut reserved = vec![false; (MAP * MAP) as usize];
        for z in 0..MAP {
            for x in 0..MAP {
                let t = Tile::new(x, z);
                if t.center().distance(centre) < 4.6 {
                    reserved[t.idx()] = true;
                }
            }
        }

        // One deposit within a brisk (cold) walk, richer ones further out.
        world.place_deposit(&mut rng, &mut reserved, 15.0, 18.5, 5, NEAR_ORE);
        for _ in 0..4 {
            world.place_deposit(&mut rng, &mut reserved, 25.0, 37.0, 6, FAR_ORE);
        }

        // Two guaranteed pine groves inside the campfire's glow so a woodcutter always has a home.
        let a0 = rng.range_f32(0.0, TAU);
        let a1 = a0 + rng.range_f32(0.6, 1.4) * TAU * 0.5;
        for a in [a0, a1] {
            let c = Tile::of(centre + Vec2::new(a.cos(), a.sin()) * 7.6);
            let mut spots: Vec<Tile> = Vec::new();
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let t = c.offset(dx, dz);
                    if world.can_grow(t, &reserved) {
                        spots.push(t);
                    }
                }
            }
            // Shuffle deterministically, then plant most of them.
            for i in (1..spots.len()).rev() {
                let j = (rng.next_u64() % (i as u64 + 1)) as usize;
                spots.swap(i, j);
            }
            let want = (spots.len() * 3 / 5).max(9).min(spots.len());
            for t in spots.into_iter().take(want) {
                world.add_node(NodeKind::Pine, t, PINE_WOOD);
            }
        }

        // The rest of the forest follows a noise field: dense woods, open snowfields.
        for z in 0..MAP {
            for x in 0..MAP {
                let t = Tile::new(x, z);
                if !world.can_grow(t, &reserved) {
                    continue;
                }
                let f = fbm(seed ^ 0xF0_4E57, x as f32 * 0.085, z as f32 * 0.085, 3);
                let p = smoothstep(0.50, 0.70, f) * 0.46 + 0.012;
                if rng.next_f32() < p {
                    world.add_node(NodeKind::Pine, t, PINE_WOOD);
                }
            }
        }

        world
    }

    fn can_grow(&self, t: Tile, reserved: &[bool]) -> bool {
        t.in_bounds()
            && !reserved[t.idx()]
            && self.ground[t.idx()] == Ground::Snow
            && self.node_grid[t.idx()] == NO_NODE
            && t.center().distance(Vec2::splat(MAP as f32 * 0.5)) < WALK_RADIUS + 3.0
    }

    fn add_node(&mut self, kind: NodeKind, tile: Tile, amount: u8) {
        let id = self.nodes.len() as u16;
        self.nodes.push(Node {
            kind,
            tile,
            amount,
            max: amount,
            regrow: 0.0,
        });
        self.node_grid[tile.idx()] = id;
        if kind == NodeKind::StarOre {
            self.ore_nodes.push(id);
        }
    }

    fn place_deposit(
        &mut self,
        rng: &mut Rng,
        reserved: &mut [bool],
        min_d: f32,
        max_d: f32,
        boulders: usize,
        amount: u8,
    ) {
        let centre = Vec2::splat(MAP as f32 * 0.5);
        let ok_site = |w: &World, c: Tile, strict: bool| -> bool {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let t = c.offset(dx, dz);
                    if !t.in_bounds() || reserved[t.idx()] {
                        return false;
                    }
                    if strict && !w.buildable[t.idx()] {
                        return false;
                    }
                }
            }
            w.ground[c.idx()] == Ground::Snow && w.deposits.iter().all(|d| d.dist(c) >= 11.0)
        };

        let mut site = None;
        for attempt in 0..400 {
            let a = rng.range_f32(0.0, TAU);
            let d = rng.range_f32(min_d, max_d);
            let c = Tile::of(centre + Vec2::new(a.cos(), a.sin()) * d);
            if ok_site(self, c, attempt < 300) {
                site = Some(c);
                break;
            }
        }
        // Pathological seed (lakes everywhere): take the first workable tile in the ring.
        if site.is_none() {
            'scan: for z in 0..MAP {
                for x in 0..MAP {
                    let c = Tile::new(x, z);
                    let d = c.center().distance(centre);
                    if d >= min_d && d <= max_d && ok_site(self, c, false) {
                        site = Some(c);
                        break 'scan;
                    }
                }
            }
        }
        let Some(c) = site else { return };

        let mut ring: Vec<Tile> = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .filter(|&(dx, dz)| (dx, dz) != (0, 0))
            .map(|(dx, dz)| c.offset(dx, dz))
            .filter(|t| self.ground[t.idx()] == Ground::Snow)
            .collect();
        for i in (1..ring.len()).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            ring.swap(i, j);
        }
        self.add_node(NodeKind::StarOre, c, amount);
        for t in ring.into_iter().take(boulders.saturating_sub(1)) {
            self.add_node(NodeKind::StarOre, t, amount);
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                let t = c.offset(dx, dz);
                if t.in_bounds() {
                    reserved[t.idx()] = true;
                }
            }
        }
        self.deposits.push(c);
    }

    pub fn centre(&self) -> Vec2 {
        Vec2::splat(MAP as f32 * 0.5)
    }

    pub fn corner_height(&self, cx: i32, cz: i32) -> f32 {
        let n1 = MAP + 1;
        let cx = cx.clamp(0, MAP);
        let cz = cz.clamp(0, MAP);
        self.heights[(cz * n1 + cx) as usize]
    }

    /// Terrain height under a point, matching the rendered triangles exactly.
    pub fn height_at(&self, pos: Vec2) -> f32 {
        let x = pos.x.clamp(0.0, MAP as f32 - 1e-3);
        let z = pos.y.clamp(0.0, MAP as f32 - 1e-3);
        let (tx, tz) = (x.floor() as i32, z.floor() as i32);
        let (fx, fz) = (x - tx as f32, z - tz as f32);
        let h00 = self.corner_height(tx, tz);
        let h10 = self.corner_height(tx + 1, tz);
        let h01 = self.corner_height(tx, tz + 1);
        let h11 = self.corner_height(tx + 1, tz + 1);
        if fx > fz {
            h00 + (h10 - h00) * fx + (h11 - h10) * fz
        } else {
            h00 + (h11 - h01) * fx + (h01 - h00) * fz
        }
    }

    pub fn tile_height(&self, tile: Tile) -> f32 {
        self.height_at(tile.center())
    }

    pub fn point(&self, pos: Vec2) -> Vec3 {
        Vec3::new(pos.x, self.height_at(pos), pos.y)
    }

    pub fn ground(&self, tile: Tile) -> Ground {
        if tile.in_bounds() {
            self.ground[tile.idx()]
        } else {
            Ground::Rock
        }
    }

    /// Flat snow inside the valley: somewhere a machine could stand (ignores what is on it).
    pub fn buildable_ground(&self, tile: Tile) -> bool {
        tile.in_bounds() && self.buildable[tile.idx()]
    }

    /// Trampolines cope with slopes and lake ice; only bare rock stops them.
    pub fn trampoline_ground(&self, tile: Tile) -> bool {
        tile.in_bounds()
            && self.ground[tile.idx()] != Ground::Rock
            && tile.center().distance(self.centre()) < WALK_RADIUS
    }

    pub fn node_id_at(&self, tile: Tile) -> Option<u16> {
        if !tile.in_bounds() {
            return None;
        }
        let id = self.node_grid[tile.idx()];
        (id != NO_NODE).then_some(id)
    }

    pub fn node_at(&self, tile: Tile) -> Option<&Node> {
        self.node_id_at(tile).map(|id| &self.nodes[id as usize])
    }

    /// The fullest node of `kind` a toybox standing on `tile` can reach, optionally
    /// preferring a different node from `avoid` so paired toys spread out.
    pub fn best_node_in_reach_excluding(&self, tile: Tile, kind: NodeKind, avoid: Option<u16>) -> Option<u16> {
        let mut best: Option<(bool, u8, u16)> = None;
        for dz in -HARVEST_REACH..=HARVEST_REACH {
            for dx in -HARVEST_REACH..=HARVEST_REACH {
                let Some(id) = self.node_id_at(tile.offset(dx, dz)) else {
                    continue;
                };
                let n = &self.nodes[id as usize];
                if n.kind == kind && n.amount > 0 {
                    let fresh = avoid != Some(id);
                    if best.is_none_or(|(bf, ba, _)| (fresh, n.amount) > (bf, ba)) {
                        best = Some((fresh, n.amount, id));
                    }
                }
            }
        }
        best.map(|(_, _, id)| id)
    }

    /// The fullest node of `kind` a toybox standing on `tile` can reach.
    pub fn best_node_in_reach(&self, tile: Tile, kind: NodeKind) -> Option<u16> {
        self.best_node_in_reach_excluding(tile, kind, None)
    }

    /// How many nodes of `kind` (standing or not) a machine on `tile` would reach.
    pub fn count_in_reach(&self, tile: Tile, kind: NodeKind) -> u32 {
        let mut n = 0;
        for dz in -HARVEST_REACH..=HARVEST_REACH {
            for dx in -HARVEST_REACH..=HARVEST_REACH {
                if let Some(node) = self.node_at(tile.offset(dx, dz))
                    && node.kind == kind
                    && (kind == NodeKind::Pine || node.amount > 0)
                {
                    n += 1;
                }
            }
        }
        n
    }

    /// Take one unit from a node. Returns `true` if that emptied it.
    pub fn take_from(&mut self, id: u16) -> bool {
        let n = &mut self.nodes[id as usize];
        if n.amount == 0 {
            return false;
        }
        n.amount -= 1;
        n.regrow = 0.0;
        n.amount == 0
    }

    /// Grow felled pines back. Returns the tiles that just came back.
    pub fn regrow(&mut self, dt: f32, regrown: &mut Vec<Tile>) {
        for n in &mut self.nodes {
            if n.kind == NodeKind::Pine && n.amount == 0 {
                n.regrow += dt;
                if n.regrow >= PINE_REGROW_SECS {
                    n.amount = n.max;
                    n.regrow = 0.0;
                    regrown.push(n.tile);
                }
            }
        }
    }

    /// Keep a walker inside the valley.
    pub fn clamp_walk(&self, pos: Vec2) -> Vec2 {
        let c = self.centre();
        let d = pos - c;
        let len = d.length();
        if len > WALK_RADIUS {
            c + d / len * WALK_RADIUS
        } else {
            pos
        }
    }

    /// Where a ray first meets the snow.
    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<Vec3> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO {
            return None;
        }
        let inside = |p: Vec3| p.x >= 0.0 && p.z >= 0.0 && p.x < MAP as f32 && p.z < MAP as f32;
        let below = |p: Vec3| inside(p) && p.y <= self.height_at(Vec2::new(p.x, p.z));
        let step = 0.25;
        let mut t = 0.0;
        let mut prev = 0.0;
        while t < 160.0 {
            let p = origin + dir * t;
            if below(p) {
                let (mut lo, mut hi) = (prev, t);
                for _ in 0..10 {
                    let mid = (lo + hi) * 0.5;
                    if below(origin + dir * mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                return Some(origin + dir * hi);
            }
            prev = t;
            t += step;
        }
        None
    }
}
