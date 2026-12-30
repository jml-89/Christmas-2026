//! A bot that plays the endless polar night through the same commands a person has.
//!
//! It drives the spatial progression tests (can every valley be cleared from Camp -> Gremlin Pass
//! -> Yeti Crossing -> Starfall Basin -> Sleigh Liftoff?), the `?demo` attract mode, and verifies
//! that Christmas-light chains, friendly helpers, and trampolines carry the run.

use glam::Vec2;

use crate::sim::{
    BUILD_REACH, BuildError, CAMPFIRE_RADIUS, Gift, Goal, Item, Kind, LIGHT_CHAIN_RADIUS, Phase, Sim, WALK_SPEED,
    WORKSHOP_ORE_CAP, WORKSHOP_WOOD_CAP,
};
use crate::world::{HARVEST_REACH, NodeKind, Tile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// Full toyshop automation: Nutcrackers, Tin-Bots, Teddy Workshop, Christmas-light Braziers,
    /// and shared Trampoline chains opening both gates and using the Yeti Belly-Bounce Relay.
    Toyshop,
    /// One Teddy Toybox, and everything else carried in the elf's own two hands.
    HandOnly,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    kind: Kind,
    tile: Tile,
}

#[derive(Clone, Debug)]
pub struct Bot {
    pub strategy: Strategy,
    plan: Vec<Step>,
    step: usize,
    planned_zone: i8,
    warming: bool,
    stocking: bool,
    refuelling: bool,
    /// Hand-only: out filling its pockets with ore and wood before the walk back to the Teddy.
    hauling: bool,
    lighting_brazier: Option<Tile>,
    workshop: Option<Tile>,
    nutcrackers: Vec<Tile>,
    taken: Vec<Tile>,
    trampolines: Vec<Tile>,
    /// Build steps that could not be carried out.
    pub skipped: u32,
    /// Leave the North Wind's gifts unopened (for measuring what they are worth).
    pub refuse_gifts: bool,
}

impl Bot {
    pub fn new(strategy: Strategy) -> Self {
        Self {
            strategy,
            plan: Vec::new(),
            step: 0,
            planned_zone: -1,
            warming: false,
            stocking: false,
            refuelling: false,
            hauling: false,
            lighting_brazier: None,
            workshop: None,
            nutcrackers: Vec::new(),
            taken: Vec::new(),
            trampolines: Vec::new(),
            skipped: 0,
            refuse_gifts: false,
        }
    }

    pub fn plan_done(&self) -> bool {
        self.planned_zone >= 0 && self.step >= self.plan.len()
    }

    pub fn update(&mut self, sim: &mut Sim) {
        if sim.phase != Phase::Playing {
            return;
        }
        // Take the North Wind's gift the moment it is offered.
        if let Some(offer) = sim.gift_offer()
            && !self.refuse_gifts
        {
            let wish = self.gift_wishes();
            let rank = |g: Gift| wish.iter().position(|w| *w == g).unwrap_or(wish.len());
            sim.choose_gift(usize::from(rank(offer[1]) < rank(offer[0])));
        }

        // Plan incrementally as each spatial zone unlocks!
        let cur_zone = sim.unlocked_zone() as i8;
        if cur_zone > self.planned_zone {
            self.plan_zone(sim, cur_zone);
            self.planned_zone = cur_zone;
        }

        // 1. Do not freeze.
        let pos = sim.player.pos;
        if let Some((gap, source)) = sim.nearest_warmth(pos) {
            let need = sim.chill() * (gap / (WALK_SPEED * 0.85)) + 15.0;
            if sim.player.warmth < need {
                self.warming = true;
            }
            if self.warming {
                if sim.player.warmth > 92.0 {
                    self.warming = false;
                } else {
                    let away = (pos - source).normalize_or(Vec2::X);
                    sim.set_goal(Goal::Walk(source + away * 1.2));
                    return;
                }
            }
        }

        // 2. Keep the campfire burning.
        let fuel = sim.campfire().fuel;
        if fuel < 2.5 {
            self.refuelling = true;
        }
        if self.refuelling {
            if fuel >= 5.0 {
                self.refuelling = false;
            } else if sim.player.wood >= 4 || (sim.player.wood > 0 && fuel < 0.8) {
                sim.set_goal(Goal::Use(sim.campfire_tile));
                return;
            } else {
                self.chop(sim);
                return;
            }
        }

        // 3. Hand-light any unlit Brazier once we aren't mid-stocking, so Christmas lights stay glowing!
        if !sim.yeti_unlocked() && !self.stocking {
            if let Some(bt) = self.lighting_brazier {
                if sim.structure_at(bt).is_none_or(|s| s.fuel >= 2.0) {
                    self.lighting_brazier = None;
                } else if sim.player.wood >= 2 {
                    sim.set_goal(Goal::Use(bt));
                    return;
                } else {
                    self.chop(sim);
                    return;
                }
            } else {
                let unlit = sim
                    .structures()
                    .filter(|s| s.kind == Kind::Brazier && s.fuel < 0.4)
                    .map(|s| s.tile)
                    .next();
                if let Some(bt) = unlit {
                    self.lighting_brazier = Some(bt);
                    if sim.player.wood >= 2 {
                        sim.set_goal(Goal::Use(bt));
                    } else {
                        self.chop(sim);
                    }
                    return;
                }
            }
        }

        // 4. Deliver baubles in pockets to an unsatisfied gatekeeper first, otherwise the Sleigh.
        //    With no trampolines, the Teddy beside the Sleigh hangs everything straight on it, so the
        //    hand-only elf takes a pocketful back whenever a gatekeeper is still waiting.
        if self.strategy == Strategy::HandOnly && sim.player.baubles == 0 {
            let gate = if !sim.gremlin_unlocked() {
                Some(sim.gremlin())
            } else if !sim.yeti_unlocked() {
                Some(sim.yeti())
            } else {
                None
            };
            let owed = gate.map_or(0, |g| g.demand().saturating_sub(g.offered));
            if owed > 0 && sim.delivered >= owed.min(sim.player.cap(Item::Bauble)) {
                sim.set_goal(Goal::Use(sim.sleigh_tile));
                return;
            }
        }
        if sim.player.baubles > 0 {
            if !sim.gremlin_unlocked() && sim.gremlin().offered < sim.gremlin().demand() {
                sim.set_goal(Goal::Use(sim.gremlin_tile));
            } else if sim.gremlin_unlocked() && !sim.yeti_unlocked() && sim.yeti().offered < sim.yeti().demand() {
                sim.set_goal(Goal::Use(sim.yeti_tile));
            } else {
                sim.set_goal(Goal::Use(sim.sleigh_tile));
            }
            return;
        }

        let workshop = self
            .workshop
            .and_then(|t| sim.structure_at(t).map(|s| (t, s.ore, s.wood, s.out)));
        // Hauling by hand, done as well as hands can: full pockets every trip, never one ore at a
        // time. Hand-only lives on it; the toyshop elf pitches in whenever the plan is built and the
        // Teddy is running short, rather than standing by the fire.
        let hand_only = self.strategy == Strategy::HandOnly;
        if self.plan_done()
            && let Some((tile, ore, wood, _)) = workshop
            && (hand_only || self.hauling || ore < 3)
        {
            let ore_left = sim
                .world
                .ore_nodes
                .iter()
                .map(|id| &sim.world.nodes[*id as usize])
                .any(|n| n.amount > 0 && sim.tile_unlocked(n.tile));
            if sim.player.ore == 0 && ore_left {
                self.hauling = true;
            }
            if self.hauling {
                if sim.player.room(Item::Ore) && ore_left {
                    self.mine(sim);
                    return;
                }
                if hand_only && sim.player.wood < sim.player.cap(Item::Ore) {
                    self.chop(sim);
                    return;
                }
                self.hauling = false;
            }
            let can_give_ore = sim.player.ore > 0 && ore < WORKSHOP_ORE_CAP;
            let can_give_wood = sim.player.wood > 0 && wood < WORKSHOP_WOOD_CAP;
            if can_give_ore || (can_give_wood && wood < ore.max(1)) {
                sim.set_goal(Goal::Use(tile));
                return;
            }
            if hand_only && wood == 0 && ore > 0 {
                self.chop(sim);
                return;
            }
        }

        let next_ore_cost = self.plan.get(self.step).map_or(0, |s| s.kind.cost().1);
        if let Some((tile, ore, _, _)) = workshop
            && sim.player.ore > next_ore_cost
            && ore < WORKSHOP_ORE_CAP
        {
            sim.set_goal(Goal::Use(tile));
            return;
        }

        // 5. Build the next planned step.
        if self.build_next(sim) {
            return;
        }

        // 6. Top up workshop by hand if anything is waiting or short.
        if let Some((tile, ore, wood, out)) = workshop {
            if out > 0 && !sim.has_route_from_tile(tile, Item::Bauble) {
                sim.set_goal(Goal::Use(tile));
                return;
            }
            if ore == 0 {
                if sim.player.ore > 0 {
                    sim.set_goal(Goal::Use(tile));
                } else {
                    self.mine(sim);
                }
                return;
            }
            if wood == 0 {
                if sim.player.wood >= 4 {
                    sim.set_goal(Goal::Use(tile));
                } else {
                    self.chop(sim);
                }
                return;
            }
        }

        // Idle warmly by the campfire.
        let rest = sim.campfire_tile.center() + Vec2::new(1.6, 0.4);
        sim.set_goal(Goal::Walk(rest));
    }

    /// Gifts in the order this strategy wants them: a toyshop speeds its toys up first, an elf
    /// working by hand looks after its own legs and pockets.
    fn gift_wishes(&self) -> [Gift; 9] {
        match self.strategy {
            Strategy::Toyshop => [
                Gift::OiledSprings,
                Gift::SilverThimble,
                Gift::Snowshoes,
                Gift::DeepPockets,
                Gift::ShootingStar,
                Gift::TinselRoads,
                Gift::SeasonedLogs,
                Gift::FurCoat,
                Gift::YuleLog,
            ],
            Strategy::HandOnly => [
                Gift::DeepPockets,
                Gift::Snowshoes,
                Gift::SilverThimble,
                Gift::ShootingStar,
                Gift::FurCoat,
                Gift::TinselRoads,
                Gift::YuleLog,
                Gift::SeasonedLogs,
                Gift::OiledSprings,
            ],
        }
    }

    fn build_next(&mut self, sim: &mut Sim) -> bool {
        loop {
            let Some(mut step) = self.plan.get(self.step).copied() else {
                return false;
            };
            if sim.structure_at(step.tile).is_some_and(|s| s.kind == step.kind) {
                self.step += 1;
                continue;
            }
            // If a live Starfall boulder landed on a planned tile, sidestep 1 tile over!
            if sim.occupied(step.tile) {
                let alt = (-1..=1)
                    .flat_map(|dz| (-1..=1).map(move |dx| step.tile.offset(dx, dz)))
                    .find(|t| {
                        if step.kind == Kind::Trampoline {
                            sim.trampoline_free(*t)
                        } else {
                            sim.site_free(*t) && !self.taken.contains(t)
                        }
                    });
                if let Some(t) = alt {
                    step.tile = t;
                    self.plan[self.step].tile = t;
                }
            }
            let (wood, ore) = step.kind.cost();
            let run = self.plan[self.step..]
                .iter()
                .take_while(|s| s.kind == Kind::Trampoline)
                .count() as u32;
            let want_wood = if step.kind == Kind::Trampoline {
                (run * wood).min(sim.player.cap(Item::Wood))
            } else {
                wood
            };
            if sim.player.wood < wood {
                self.stocking = true;
            }
            if self.stocking {
                if sim.player.wood >= want_wood {
                    self.stocking = false;
                } else {
                    self.chop(sim);
                    return true;
                }
            }
            if sim.player.ore < ore {
                self.mine(sim);
                return true;
            }
            match sim.build(step.kind, step.tile) {
                Ok(()) => {
                    self.step += 1;
                    continue;
                }
                Err(BuildError::TooFar) => {
                    let to = step.tile.center() - sim.player.pos;
                    let stop = step.tile.center() - to.normalize_or_zero() * (BUILD_REACH - 2.0);
                    sim.set_goal(Goal::Walk(stop));
                    return true;
                }
                // Frozen stiff: the site is fine, it just has to wait for the thaw.
                Err(BuildError::Thawing) => return true,
                Err(_) => {
                    self.skipped += 1;
                    self.step += 1;
                    continue;
                }
            }
        }
    }

    fn chop(&self, sim: &mut Sim) {
        let pos = sim.player.pos;
        let fire = sim.campfire().centre();
        let best = sim
            .world
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Pine && n.amount > 0 && sim.tile_unlocked(n.tile))
            .filter(|n| self.nutcrackers.iter().all(|c| c.cheb(n.tile) > HARVEST_REACH))
            .map(|n| {
                let c = n.tile.center();
                let cold = (c.distance(fire) - CAMPFIRE_RADIUS).max(0.0);
                (c.distance(pos) + cold * 1.5, n.tile)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, tile)) = best {
            sim.set_goal(Goal::Use(tile));
        }
    }

    fn mine(&self, sim: &mut Sim) {
        let pos = sim.player.pos;
        let best = sim
            .world
            .ore_nodes
            .iter()
            .map(|id| &sim.world.nodes[*id as usize])
            .filter(|n| n.amount > 0 && sim.tile_unlocked(n.tile))
            .map(|n| (n.tile.center().distance(pos), n.tile))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, tile)) = best {
            sim.set_goal(Goal::Use(tile));
        }
    }

    // ------------------------------------------------------------ spatial zone planning

    fn plan_zone(&mut self, sim: &Sim, zone: i8) {
        match zone {
            0 => self.plan_zone_0(sim),
            1 => self.plan_zone_1(sim),
            2 => self.plan_zone_2(sim),
            _ => {}
        }
    }

    fn plan_zone_0(&mut self, sim: &Sim) {
        let sleigh = sim.sleigh_tile;
        let workshop_tile = (0..3).rev().map(|dx| sleigh.offset(dx, 2)).find(|t| sim.site_free(*t));
        self.workshop = workshop_tile;
        if let Some(t) = workshop_tile {
            self.taken.push(t);
        }
        let workshop_step = workshop_tile.map(|tile| Step {
            kind: Kind::Workshop,
            tile,
        });

        if self.strategy == Strategy::HandOnly {
            self.plan.extend(workshop_step);
            return;
        }

        // 1. Nutcracker feeding campfire.
        let fire = sim.campfire_tile;
        if let Some(chain) = self.plan_nutcrackers(sim, fire) {
            let box_tile = chain[0].tile;
            self.record_chain(&chain);
            self.nutcrackers.push(box_tile);
        }
        self.plan.extend(workshop_step);

        if let Some(workshop) = workshop_tile {
            // 2. Second Nutcracker feeding the shared wood network.
            if let Some(chain) = self.plan_nutcrackers(sim, workshop) {
                let box_tile = chain[0].tile;
                self.record_chain(&chain);
                self.nutcrackers.push(box_tile);
            }
            // 3. Tin-Bot on Zone 0 starter ore, bounced to Workshop.
            if let Some(&starter) = sim.world.deposits.first()
                && let Some(chain) = self.plan_miners_at(sim, starter, workshop)
            {
                self.record_chain(&chain);
            }
            // 4. Trampoline spur from Workshop to the Gremlin Gate so 6 Baubles bounce straight in!
            if let Some(route) = sim.route_trampolines(workshop, sim.gremlin_tile, &self.taken, &self.trampolines) {
                let steps: Vec<Step> = route
                    .into_iter()
                    .map(|tile| Step {
                        kind: Kind::Trampoline,
                        tile,
                    })
                    .collect();
                self.record_chain(&steps);
            }
        }
    }

    /// A free tile beside the Sleigh, as close to the first Teddy Toybox as possible and inside
    /// the same trampolines' rings, for a second one.
    fn second_workshop_site(&self, sim: &Sim, first: Tile) -> Option<Tile> {
        let sleigh = sim.sleigh_tile;
        (-1..=2)
            .flat_map(|dz| (-1..=3).map(move |dx| sleigh.offset(dx, dz)))
            .filter(|t| sim.site_free(*t) && !self.taken.contains(t) && sim.is_warm(t.center()))
            .filter(|t| {
                let links = sim.bounce_links_for(Kind::Workshop, *t);
                links.iter().any(|l| l.2 == Kind::Sleigh) && links.iter().any(|l| l.2 == Kind::Trampoline)
            })
            .min_by(|a, b| a.dist(first).total_cmp(&b.dist(first)).then(a.cmp(b)))
    }

    fn plan_zone_1(&mut self, sim: &Sim) {
        let Some(workshop) = self.workshop else {
            return;
        };

        // 0. One Teddy cannot keep up with a valley of Tin-Bots: a second one beside the Sleigh.
        if self.strategy == Strategy::Toyshop
            && let Some(site) = self.second_workshop_site(sim, workshop)
        {
            self.taken.push(site);
            self.plan.push(Step {
                kind: Kind::Workshop,
                tile: site,
            });
        }

        // 1. String a Christmas-light Brazier chain from Campfire -> Friendly Gremlin -> Yeti Gate!
        // Friendly Gremlin sits at r ≈ 18.2 from Campfire (dist ~18) — one Brazier midway between
        // Campfire and Gremlin connects Campfire -> Brazier -> Gremlin (each hop <= 12.5)!
        let mut last_anchor = sim.campfire_tile;
        let mut brazier_tiles = Vec::new();
        for target_anchor in [sim.gremlin_tile, sim.yeti_tile] {
            while last_anchor.dist(target_anchor) > LIGHT_CHAIN_RADIUS - 0.8 {
                let d = last_anchor.dist(target_anchor);
                let frac = ((LIGHT_CHAIN_RADIUS - 2.2) / d).clamp(0.25, 0.85);
                let ideal = last_anchor.center().lerp(target_anchor.center(), frac);
                if let Some(b_tile) = self.find_brazier_near(sim, ideal, last_anchor) {
                    self.taken.push(b_tile);
                    self.plan.push(Step {
                        kind: Kind::Brazier,
                        tile: b_tile,
                    });
                    brazier_tiles.push(b_tile);
                    last_anchor = b_tile;
                } else {
                    break;
                }
            }
            last_anchor = target_anchor;
        }
        if self.strategy == Strategy::HandOnly {
            // The lights still have to reach the Yeti; the elf keeps them fed by hand.
            return;
        }

        // Link every placed Brazier into the wood-producing trampoline network so Nutcrackers keep
        // the whole Christmas-light chain blazing all night!
        let wood_src = self.nutcrackers.first().copied().unwrap_or(sim.campfire_tile);
        for bt in brazier_tiles {
            if let Some(route) = sim.route_trampolines(wood_src, bt, &self.taken, &self.trampolines) {
                let steps: Vec<Step> = route
                    .into_iter()
                    .map(|tile| Step {
                        kind: Kind::Trampoline,
                        tile,
                    })
                    .collect();
                self.record_chain(&steps);
            }
        }

        // 2. Link trampolines to the Yeti Gate so 10 Baubles bounce straight to him!
        if let Some(route) = sim.route_trampolines(workshop, sim.yeti_tile, &self.taken, &self.trampolines) {
            let steps: Vec<Step> = route
                .into_iter()
                .map(|tile| Step {
                    kind: Kind::Trampoline,
                    tile,
                })
                .collect();
            self.record_chain(&steps);
        }

        // 3. Put a Tin-Bot Toybox on every Zone 1 star-ore deposit (natural + Starfall #1)!
        let z1_deposits: Vec<Tile> = sim
            .world
            .deposits
            .iter()
            .copied()
            .filter(|d| sim.world.zone_of(d.center()) == 1)
            .collect();
        for dep in z1_deposits {
            if let Some(chain) = self.plan_miners_at(sim, dep, workshop) {
                self.record_chain(&chain);
            }
        }
    }

    fn plan_zone_2(&mut self, sim: &Sim) {
        if self.strategy == Strategy::HandOnly {
            return;
        }
        let Some(workshop) = self.workshop else {
            return;
        };
        // Put Tin-Bot Toyboxes on the rich Zone 2 Starfall Basin deposits and route them straight
        // through the friendly Yeti's 10.5-tile Belly-Bounce Relay!
        let mut z2_deposits: Vec<Tile> = sim
            .world
            .deposits
            .iter()
            .copied()
            .filter(|d| sim.world.zone_of(d.center()) == 2)
            .collect();
        z2_deposits.sort_by(|a, b| a.dist(sim.yeti_tile).total_cmp(&b.dist(sim.yeti_tile)));
        for dep in z2_deposits.into_iter().take(2) {
            if let Some(chain) = self.plan_miners_at(sim, dep, workshop) {
                self.record_chain(&chain);
            }
        }
    }

    fn find_brazier_near(&self, sim: &Sim, ideal: Vec2, anchor: Tile) -> Option<Tile> {
        let base = Tile::of(ideal);
        let mut best: Option<(f32, Tile)> = None;
        for dz in -4..=4 {
            for dx in -4..=4 {
                let t = base.offset(dx, dz);
                if !sim.site_free(t)
                    || self.taken.contains(&t)
                    || t.dist(anchor) > LIGHT_CHAIN_RADIUS - 0.5
                    || t.dist(anchor) < 3.0
                {
                    continue;
                }
                let d = t.center().distance(ideal);
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, t));
                }
            }
        }
        best.map(|(_, t)| t)
    }

    fn fresh_pines(&self, sim: &Sim, site: Tile) -> u32 {
        let mut n = 0;
        for dz in -HARVEST_REACH..=HARVEST_REACH {
            for dx in -HARVEST_REACH..=HARVEST_REACH {
                let t = site.offset(dx, dz);
                if sim.world.node_at(t).is_some_and(|n| n.kind == NodeKind::Pine)
                    && self.nutcrackers.iter().all(|c| c.cheb(t) > HARVEST_REACH)
                {
                    n += 1;
                }
            }
        }
        n
    }

    fn plan_nutcrackers(&self, sim: &Sim, target: Tile) -> Option<Vec<Step>> {
        let fire = sim.campfire().centre();
        let mut sites: Vec<(u32, f32, Tile)> = Vec::new();
        let r = CAMPFIRE_RADIUS.ceil() as i32;
        for dz in -r..=r {
            for dx in -r..=r {
                let t = sim.campfire_tile.offset(dx, dz);
                if !sim.site_free(t) || self.taken.contains(&t) || t.center().distance(fire) > CAMPFIRE_RADIUS - 0.4 {
                    continue;
                }
                let pines = self.fresh_pines(sim, t);
                if pines >= 4 {
                    sites.push((pines, t.dist(target), t));
                }
            }
        }
        sites.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        sites
            .into_iter()
            .take(12)
            .find_map(|(_, _, site)| plan_feed(sim, Kind::NutcrackerBox, site, target, &self.taken, &self.trampolines))
    }

    fn plan_miners_at(&self, sim: &Sim, deposit: Tile, target: Tile) -> Option<Vec<Step>> {
        let mut sites: Vec<(u32, f32, Tile)> = Vec::new();
        for dz in -3..=3 {
            for dx in -3..=3 {
                let t = deposit.offset(dx, dz);
                if !sim.site_free(t) || self.taken.contains(&t) || !sim.is_warm(t.center()) {
                    continue;
                }
                let ore = sim.world.count_in_reach(t, NodeKind::StarOre);
                if ore >= 2 {
                    sites.push((ore, t.dist(target), t));
                }
            }
        }
        sites.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        sites
            .into_iter()
            .take(12)
            .find_map(|(_, _, site)| plan_feed(sim, Kind::MinerBox, site, target, &self.taken, &self.trampolines))
    }

    fn record_chain(&mut self, chain: &[Step]) {
        for &step in chain {
            if step.kind == Kind::Trampoline {
                if self.trampolines.contains(&step.tile) {
                    continue;
                }
                self.trampolines.push(step.tile);
            }
            if !self.taken.contains(&step.tile) {
                self.taken.push(step.tile);
            }
            self.plan.push(step);
        }
    }

    /// One-line state summary for test traces.
    pub fn debug(&self) -> String {
        format!(
            "zone {} step {}/{} warming {} stocking {} refuelling {} next {:?}",
            self.planned_zone,
            self.step,
            self.plan.len(),
            self.warming,
            self.stocking,
            self.refuelling,
            self.plan.get(self.step)
        )
    }
}

/// A toybox on `site` plus the trampolines that link its output into `target`.
fn plan_feed(sim: &Sim, kind: Kind, site: Tile, target: Tile, taken: &[Tile], reuse: &[Tile]) -> Option<Vec<Step>> {
    let mut avoid: Vec<Tile> = taken.to_vec();
    avoid.push(site);
    let route = sim.route_trampolines(site, target, &avoid, reuse)?;
    let mut steps = vec![Step { kind, tile: site }];
    steps.extend(route.into_iter().map(|tile| Step {
        kind: Kind::Trampoline,
        tile,
    }));
    Some(steps)
}
