//! A bot that plays the night through the same commands a person has.
//!
//! It exists for three reasons: the balance tests (is every crash site winnable? does
//! automating with toys & trampolines actually beat doing everything by hand?), the `?demo`
//! attract mode, and as a worked example of a sensible opening.

use glam::Vec2;

use crate::sim::{
    BUILD_REACH, BuildError, CAMPFIRE_RADIUS, Goal, Kind, Phase, Sim, WALK_SPEED, WOOD_CAP, WORKSHOP_ORE_CAP,
};
use crate::world::{Dir, HARVEST_REACH, MAP, NodeKind, Tile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// Nutcracker toyboxes bounce logs to the fire and Teddy workshop, Tin-Bots bounce star ore home,
    /// and the Teddy workshop drops finished runners straight into the sleigh.
    Toyshop,
    /// One Teddy Toybox, and everything else carried in the elf's own two hands.
    HandOnly,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    kind: Kind,
    tile: Tile,
    dir: Dir,
    reach: u8,
}

#[derive(Clone, Debug)]
pub struct Bot {
    pub strategy: Strategy,
    plan: Option<Vec<Step>>,
    step: usize,
    warming: bool,
    stocking: bool,
    refuelling: bool,
    workshop: Option<Tile>,
    nutcrackers: Vec<Tile>,
    /// Build steps that could not be carried out (a broken plan falls back to hand work).
    pub skipped: u32,
}

impl Bot {
    pub fn new(strategy: Strategy) -> Self {
        Self {
            strategy,
            plan: None,
            step: 0,
            warming: false,
            stocking: false,
            refuelling: false,
            workshop: None,
            nutcrackers: Vec::new(),
            skipped: 0,
        }
    }

    pub fn plan_done(&self) -> bool {
        self.plan.as_ref().is_some_and(|p| self.step >= p.len())
    }

    pub fn update(&mut self, sim: &mut Sim) {
        if sim.phase != Phase::Playing {
            return;
        }
        if self.plan.is_none() {
            self.plan = Some(self.make_plan(sim));
        }

        // 1. Do not freeze.
        let pos = sim.player.pos;
        if let Some((gap, source)) = sim.nearest_warmth(pos) {
            let need = sim.chill() * (gap / (WALK_SPEED * 0.85)) + 14.0;
            if sim.player.warmth < need {
                self.warming = true;
            }
            if self.warming {
                if sim.player.warmth > 93.0 {
                    self.warming = false;
                } else {
                    let away = (pos - source).normalize_or(Vec2::X);
                    sim.set_goal(Goal::Walk(source + away * 1.5));
                    return;
                }
            }
        }

        // 2. Keep the campfire in.
        let fuel = sim.campfire().fuel;
        if fuel < 2.5 {
            self.refuelling = true;
        }
        if self.refuelling {
            if fuel >= 5.0 {
                self.refuelling = false;
            } else if sim.player.wood >= 4 || (sim.player.wood > 0 && fuel < 0.6) {
                sim.set_goal(Goal::Use(sim.campfire_tile));
                return;
            } else {
                self.chop(sim);
                return;
            }
        }

        // 3. Pockets: runners go in the sleigh, spare ore goes in the Teddy workshop.
        if sim.player.parts > 0 {
            sim.set_goal(Goal::Use(sim.sleigh_tile));
            return;
        }
        let workshop = self
            .workshop
            .and_then(|t| sim.structure_at(t).map(|s| (t, s.ore, s.wood, s.out)));
        let next_ore_cost = self
            .plan
            .as_ref()
            .and_then(|p| p.get(self.step))
            .map_or(0, |s| s.kind.cost().1);
        if let Some((tile, ore, _, _)) = workshop
            && sim.player.ore > next_ore_cost
            && ore < WORKSHOP_ORE_CAP
        {
            sim.set_goal(Goal::Use(tile));
            return;
        }

        // 4. Build the next thing.
        if self.build_next(sim) {
            return;
        }

        // 5. Nothing left to build: top up whatever the Teddy workshop is short of by hand.
        if let Some((tile, ore, wood, out)) = workshop {
            if out > 0 && sim.structure_at(tile.step(Dir::N)).is_none() {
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
        // Idle by the fire.
        let rest = sim.campfire_tile.center() + Vec2::new(1.6, 0.4);
        sim.set_goal(Goal::Walk(rest));
    }

    /// Returns `true` while there is still building (or shopping for it) to do.
    fn build_next(&mut self, sim: &mut Sim) -> bool {
        let Some(plan) = self.plan.as_ref() else {
            return false;
        };
        loop {
            let Some(step) = plan.get(self.step).copied() else {
                return false;
            };
            if sim.structure_at(step.tile).is_some_and(|s| s.kind == step.kind) {
                self.step += 1;
                continue;
            }
            let (wood, ore) = step.kind.cost();
            // Stock up for a run of trampolines in one trip to the pines.
            let run = plan[self.step..]
                .iter()
                .take_while(|s| s.kind == Kind::Trampoline)
                .count() as u32;
            let want_wood = if step.kind == Kind::Trampoline {
                (run * wood).min(WOOD_CAP)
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
            let res = if step.kind == Kind::Trampoline {
                sim.build_trampoline(step.tile, step.dir, step.reach)
            } else {
                sim.build(step.kind, step.tile, step.dir)
            };
            match res {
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
            .filter(|n| n.kind == NodeKind::Pine && n.amount > 0)
            // Leave the Nutcrackers' groves to the Nutcrackers.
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
            .filter(|n| n.amount > 0)
            .map(|n| (n.tile.center().distance(pos), n.tile))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, tile)) = best {
            sim.set_goal(Goal::Use(tile));
        }
    }

    // ------------------------------------------------------------ planning

    fn make_plan(&mut self, sim: &Sim) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        let mut taken: Vec<Tile> = Vec::new();

        // The Teddy Toybox sits against the sleigh and pops runners straight into it.
        let sleigh = sim.sleigh_tile;
        let workshop_tile = (0..3).rev().map(|dx| sleigh.offset(dx, 2)).find(|t| sim.site_free(*t));
        self.workshop = workshop_tile;
        if let Some(t) = workshop_tile {
            taken.push(t);
        }
        let workshop_step = workshop_tile.map(|tile| Step {
            kind: Kind::Workshop,
            tile,
            dir: Dir::N,
            reach: 1,
        });

        if self.strategy == Strategy::HandOnly {
            steps.extend(workshop_step);
            return steps;
        }

        // A Nutcracker Toybox bouncing logs to keep the campfire burning.
        let fire = sim.campfire_tile;
        if let Some(chain) = self.plan_nutcrackers(sim, fire, &taken) {
            taken.extend(chain.iter().map(|s| s.tile));
            self.nutcrackers.push(chain[0].tile);
            steps.extend(chain);
        }
        steps.extend(workshop_step);
        if let Some(workshop) = workshop_tile {
            // A second Nutcracker Toybox bouncing logs to the Teddy Toybox.
            if let Some(chain) = self.plan_nutcrackers(sim, workshop, &taken) {
                taken.extend(chain.iter().map(|s| s.tile));
                self.nutcrackers.push(chain[0].tile);
                steps.extend(chain);
            }
            // A Tin-Bot Toybox on the nearest fallen star, bounced all the way home by trampolines.
            if let Some(chain) = self.plan_miners(sim, workshop, &taken) {
                steps.extend(chain);
            }
        }
        steps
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

    fn plan_nutcrackers(&self, sim: &Sim, target: Tile, taken: &[Tile]) -> Option<Vec<Step>> {
        let fire = sim.campfire().centre();
        let mut sites: Vec<(u32, f32, Tile)> = Vec::new();
        let r = CAMPFIRE_RADIUS.ceil() as i32;
        for dz in -r..=r {
            for dx in -r..=r {
                let t = sim.campfire_tile.offset(dx, dz);
                if !sim.site_free(t) || taken.contains(&t) || t.center().distance(fire) > CAMPFIRE_RADIUS - 0.4 {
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
            .find_map(|(_, _, site)| plan_feed(sim, Kind::NutcrackerBox, site, target, taken))
    }

    fn plan_miners(&self, sim: &Sim, target: Tile, taken: &[Tile]) -> Option<Vec<Step>> {
        let deposit = *sim.world.deposits.first()?;
        let mut sites: Vec<(u32, f32, Tile)> = Vec::new();
        for dz in -3..=3 {
            for dx in -3..=3 {
                let t = deposit.offset(dx, dz);
                if !sim.site_free(t) || taken.contains(&t) || !sim.is_warm(t.center()) {
                    continue;
                }
                let ore = sim.world.count_in_reach(t, NodeKind::StarOre);
                if ore >= 3 {
                    sites.push((ore, t.dist(target), t));
                }
            }
        }
        sites.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        sites
            .into_iter()
            .take(12)
            .find_map(|(_, _, site)| plan_feed(sim, Kind::MinerBox, site, target, taken))
    }
}

/// A toybox on `site` plus the trampolines that bounce its output into `target`.
fn plan_feed(sim: &Sim, kind: Kind, site: Tile, target: Tile, taken: &[Tile]) -> Option<Vec<Step>> {
    let mut avoid: Vec<Tile> = taken.to_vec();
    avoid.push(site);
    let target_id = sim.structure_id_at(target);
    let mut best: Option<Vec<Step>> = None;
    for dir in Dir::ALL {
        let front = site.step(dir);
        if !front.in_bounds() || front.x >= MAP {
            continue;
        }
        let touches = match target_id {
            Some(id) => sim.structure_id_at(front) == Some(id),
            None => front == target,
        };
        let mut steps = vec![Step {
            kind,
            tile: site,
            dir,
            reach: 1,
        }];
        if !touches {
            let Some(route) = sim.route_trampolines(front, target, &avoid) else {
                continue;
            };
            steps.extend(route.into_iter().map(|(tile, dir, reach)| Step {
                kind: Kind::Trampoline,
                tile,
                dir,
                reach,
            }));
        }
        if best.as_ref().is_none_or(|b| steps.len() < b.len()) {
            best = Some(steps);
        }
    }
    best
}

impl Bot {
    /// One-line state summary for test traces.
    pub fn debug(&self) -> String {
        format!(
            "step {}/{} warming {} stocking {} refuelling {} next {:?}",
            self.step,
            self.plan.as_ref().map_or(0, |p| p.len()),
            self.warming,
            self.stocking,
            self.refuelling,
            self.plan.as_ref().and_then(|p| p.get(self.step))
        )
    }
}
