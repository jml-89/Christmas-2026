//! CPU skip: samples candidate shots, plays each one out on a silent fork of the real
//! simulation, and keeps the best. Planning is incremental so the app can spread it over a
//! few frames while the CPU penguin "thinks".

use engine::sim::Rng;

use crate::sim::{AIM_MAX, CurlingSim, DRAW_POWER, HOG_Y, HOUSE_R, Phase, Shot, TEE_Y, Team};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    Rookie,
    Champion,
}

impl Skill {
    fn candidates(self) -> usize {
        match self {
            Skill::Rookie => 28,
            Skill::Champion => 110,
        }
    }

    /// (aim, power) execution wobble applied when the CPU actually throws.
    fn wobble(self) -> (f32, f32) {
        match self {
            Skill::Rookie => (0.016, 0.05),
            Skill::Champion => (0.005, 0.015),
        }
    }
}

const PLAN_DT: f32 = 1.0 / 60.0;

/// How good the sheet looks for `team` once everything has stopped.
pub fn evaluate(sim: &CurlingSim, team: Team) -> f32 {
    let count = sim.house_count();
    let mut score = match count.winner {
        Some(t) if t == team => 100.0 * count.points as f32,
        Some(_) => -100.0 * count.points as f32,
        None => 0.0,
    };
    let far = HOUSE_R + 1.2;
    let mut best = [far; 2];
    for b in sim.bodies.iter().filter(|b| b.in_play) {
        let Some(t) = b.team() else { continue };
        let d = b.tee_distance().min(far);
        best[t.index()] = best[t.index()].min(d);
        // Stones left in play (guards, backing) are worth a little even outside the rings.
        score += if t == team { 3.0 } else { -3.0 };
    }
    score + (best[team.other().index()] - best[team.index()]) * 14.0
}

fn outcome_of(base: &CurlingSim, team: Team, shot: Shot) -> f32 {
    let mut s = base.fork();
    if !s.throw(shot) {
        return f32::NEG_INFINITY;
    }
    s.run_to_rest(PLAN_DT);
    if matches!(s.phase, Phase::EndOver | Phase::GameOver) {
        // The end was just scored: only the points on the board matter now.
        let r = s.ends.last().copied().unwrap_or(s.house_count());
        return match r.winner {
            Some(t) if t == team => 100.0 * r.points as f32,
            Some(_) => -100.0 * r.points as f32,
            None => 0.0,
        } + evaluate(&s, team) * 0.01;
    }
    evaluate(&s, team)
}

pub struct Planner {
    base: CurlingSim,
    team: Team,
    skill: Skill,
    rng: Rng,
    tried: usize,
    best: (f32, Shot),
}

impl Planner {
    pub fn new(sim: &CurlingSim, skill: Skill, seed: u64) -> Self {
        Self {
            base: sim.fork(),
            team: sim.current,
            skill,
            rng: Rng::new(seed),
            tried: 0,
            best: (
                f32::NEG_INFINITY,
                Shot {
                    aim: 0.0,
                    power: DRAW_POWER,
                    handle: 1.0,
                    sweep_until: Some(HOG_Y),
                },
            ),
        }
    }

    pub fn is_done(&self) -> bool {
        self.tried >= self.skill.candidates()
    }

    fn candidate(&mut self) -> Shot {
        let i = self.tried;
        let handle = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        // Open with two honest centre-line draws so there is always a sane fallback.
        if i < 2 {
            return Shot {
                aim: -handle * 0.045,
                power: DRAW_POWER,
                handle,
                sweep_until: Some(HOG_Y),
            };
        }
        let aim = self.rng.range_f32(-AIM_MAX * 0.85, AIM_MAX * 0.85);
        let power = if self.rng.next_f32() < 0.6 {
            self.rng.range_f32(DRAW_POWER - 0.10, DRAW_POWER + 0.10)
        } else {
            self.rng.range_f32(0.68, 1.0)
        };
        let sweep_until = match (self.rng.next_f32() * 3.0) as u32 {
            0 => None,
            1 => Some(HOG_Y + 2.0),
            _ => Some(TEE_Y + HOUSE_R),
        };
        Shot {
            aim,
            power,
            handle,
            sweep_until,
        }
    }

    /// Evaluate up to `n` more candidates. Returns `true` once planning is complete.
    pub fn work(&mut self, n: usize) -> bool {
        for _ in 0..n {
            if self.is_done() {
                break;
            }
            let shot = self.candidate();
            self.tried += 1;
            let mut value = outcome_of(&self.base, self.team, shot);
            if self.skill == Skill::Champion && value > self.best.0 {
                // Prefer shots that still work when the release is a touch off.
                let (da, dp) = self.skill.wobble();
                let hi = Shot {
                    aim: shot.aim + da,
                    power: shot.power + dp,
                    ..shot
                };
                let lo = Shot {
                    aim: shot.aim - da,
                    power: shot.power - dp,
                    ..shot
                };
                value = value * 0.5
                    + outcome_of(&self.base, self.team, hi) * 0.25
                    + outcome_of(&self.base, self.team, lo) * 0.25;
            }
            if value > self.best.0 {
                self.best = (value, shot);
            }
        }
        self.is_done()
    }

    /// The chosen shot as the CPU will actually deliver it, release wobble included.
    pub fn decide(&mut self) -> Shot {
        let (da, dp) = self.skill.wobble();
        let shot = self.best.1;
        Shot {
            aim: (shot.aim + self.rng.range_f32(-da, da)).clamp(-AIM_MAX, AIM_MAX),
            power: (shot.power + self.rng.range_f32(-dp, dp)).clamp(0.0, 1.0),
            ..shot
        }
    }

    pub fn planned(&self) -> Shot {
        self.best.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::REGULATION_ENDS;

    fn plan(sim: &CurlingSim, skill: Skill, seed: u64) -> Planner {
        let mut p = Planner::new(sim, skill, seed);
        let mut guard = 0;
        while !p.work(8) {
            guard += 1;
            assert!(guard < 100);
        }
        p
    }

    #[test]
    fn champion_draws_into_an_empty_house() {
        let sim = CurlingSim::new();
        let p = plan(&sim, Skill::Champion, 7);
        let mut s = sim.fork();
        assert!(s.throw(p.planned()));
        s.run_to_rest(1.0 / 120.0);
        let r = s.house_count();
        assert_eq!(r.winner, Some(Team::Red), "planned shot {:?}", p.planned());
        assert_eq!(r.points, 1);
    }

    #[test]
    fn planning_is_deterministic_for_a_seed() {
        let sim = CurlingSim::new();
        let a = plan(&sim, Skill::Rookie, 42).decide();
        let b = plan(&sim, Skill::Rookie, 42).decide();
        assert_eq!(a, b);
    }

    #[test]
    fn champion_beats_a_player_who_throws_everything_away() {
        let mut sim = CurlingSim::new();
        let mut seed = 1;
        let mut guard = 0;
        while sim.phase != Phase::GameOver {
            guard += 1;
            assert!(guard < 200);
            match sim.phase {
                Phase::Aiming => {
                    let shot = if sim.current == Team::Blue {
                        seed += 1;
                        plan(&sim, Skill::Champion, seed).decide()
                    } else {
                        Shot {
                            aim: 0.0,
                            power: 0.0,
                            handle: 1.0,
                            sweep_until: None,
                        }
                    };
                    assert!(sim.throw(shot));
                    sim.run_to_rest(1.0 / 120.0);
                }
                Phase::EndOver => {
                    sim.next_end();
                }
                _ => unreachable!(),
            }
        }
        assert_eq!(sim.ends.len(), REGULATION_ENDS);
        assert_eq!(sim.leader(), Some(Team::Blue));
        assert!(
            sim.totals[1] >= 6,
            "champion should pile up points, got {:?}",
            sim.totals
        );
    }
}
