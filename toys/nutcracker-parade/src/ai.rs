//! A simple autopilot: drafts sensibly, lines toys up by role and rolls the drum on the big
//! beats. It drives the `?demo` attract mode and the balance tests.

use engine::sim::Rng;

use crate::battle::{Battle, Grade};
use crate::run::{Phase, Run, Stop};
use crate::units::{LINE_CAP, MAX_COPIES, MouseKind, Toy, ToyKind};

/// Where a toy likes to stand: low numbers at the front.
fn rank(kind: ToyKind) -> u8 {
    match kind {
        ToyKind::Teddy => 0,
        ToyKind::Nutcracker => 1,
        ToyKind::Jack => 2,
        ToyKind::Ballerina => 3,
        ToyKind::Soldier => 4,
        ToyKind::Drummer => 5,
        ToyKind::Cannon => 6,
        ToyKind::Angel => 7,
    }
}

fn worth(run: &Run, toy: Toy) -> i32 {
    let count = |k: MouseKind| run.enemy.iter().filter(|m| m.kind == k).count() as i32;
    let has = |k: ToyKind| run.line.iter().any(|t| t.kind == k);
    let big = count(MouseKind::Brute) + count(MouseKind::King);
    let mut v = match toy.kind {
        ToyKind::Soldier => 5,
        ToyKind::Nutcracker => 6 + 2 * count(MouseKind::Shield).min(2),
        ToyKind::Cannon => 5 + 2 * count(MouseKind::Slinger).min(2),
        ToyKind::Teddy => 5 + count(MouseKind::Pip).min(3),
        ToyKind::Jack => 3 + count(MouseKind::Pip).min(3),
        ToyKind::Drummer => 3,
        ToyKind::Ballerina => 4 + 2 * big - count(MouseKind::Shield).min(2),
        ToyKind::Angel => 3 + big,
    };
    let fighters = run.line.iter().filter(|t| t.atk() > 0).count();
    if matches!(toy.kind, ToyKind::Drummer | ToyKind::Angel) && fighters < 2 {
        v -= 6;
    }
    if matches!(toy.kind, ToyKind::Teddy | ToyKind::Nutcracker) && !has(ToyKind::Teddy) && !has(ToyKind::Nutcracker) {
        v += 3;
    }
    v + 3 * (toy.copies as i32 - 1)
}

/// Which shelf slot to grab.
pub fn pick_offer(run: &Run) -> Option<usize> {
    pick_offer_biased(run, |_| 0)
}

fn pick_offer_biased(run: &Run, bias: impl Fn(ToyKind) -> i32) -> Option<usize> {
    let full = run.line.len() >= LINE_CAP;
    run.shelf_stops().into_iter().max_by_key(|slot| {
        let offer = run.shelf[*slot].expect("shelf stop has an offer");
        let owned = run.line.iter().any(|t| t.kind == offer.kind && t.copies < MAX_COPIES);
        let mut v = worth(run, offer.toy()) * 2 + bias(offer.kind);
        if owned {
            v += 5;
        } else if full {
            v -= 9;
        }
        // Earlier slots win ties so the choice is stable.
        (v, std::cmp::Reverse(*slot))
    })
}

/// Which of the current stops to drop the held toy on.
pub fn pick_stop(run: &Run) -> Option<usize> {
    let offer = run.held?;
    let find = |want: Stop| run.stops.iter().position(|s| *s == want);
    if let Some(i) = run.stops.iter().position(|s| matches!(s, Stop::Merge(_))) {
        return Some(i);
    }
    if run.stops.iter().any(|s| matches!(s, Stop::Insert(_))) {
        let gap = run
            .line
            .iter()
            .position(|t| rank(offer.kind) < rank(t.kind))
            .unwrap_or(run.line.len());
        return find(Stop::Insert(gap));
    }
    // Full line, nothing to merge with: swap out the least useful toy if this one is better.
    let (weakest, value) = run
        .line
        .iter()
        .enumerate()
        .map(|(i, t)| (i, worth(run, *t)))
        .min_by_key(|(_, v)| *v)?;
    if worth(run, offer.toy()) > value + 1 {
        find(Stop::Replace(weakest))
    } else {
        find(Stop::Discard)
    }
}

/// Should the drum roll on the beat that is about to land?
pub fn drum_wants(battle: &Battle) -> bool {
    if !battle.drum_ready() || battle.in_lead_in() {
        return false;
    }
    let next = battle.toy_power_next();
    next > 0 && next >= battle.toy_power_peak(battle.drum_interval())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drummer {
    /// Never touches the drum.
    Silent,
    /// Rolls on the best beat and nails it this often (otherwise a good, sometimes a fumble).
    Skilled(f32),
    /// Mashes the drum whenever it is ready, mostly off the beat.
    Masher,
}

impl Drummer {
    pub fn roll(self, battle: &Battle, rng: &mut Rng) -> Option<Grade> {
        match self {
            Drummer::Silent => None,
            Drummer::Skilled(p) => {
                if !drum_wants(battle) {
                    return None;
                }
                let r = rng.next_f32();
                Some(if r < p {
                    Grade::Perfect
                } else if r < p + (1.0 - p) * 0.75 {
                    Grade::Good
                } else {
                    Grade::Fumble
                })
            }
            Drummer::Masher => {
                let r = rng.next_f32();
                Some(if r < 0.18 {
                    Grade::Perfect
                } else if r < 0.4 {
                    Grade::Good
                } else {
                    Grade::Fumble
                })
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drafter {
    /// Grabs and drops wherever the claw happens to be.
    Random,
    Sensible,
    /// Sensible, but never touches one kind of toy.
    Without(ToyKind),
    /// Sensible, but grabs one kind of toy whenever it is on the shelf.
    Loves(ToyKind),
    /// Grabs at random, but merges and lines toys up sensibly.
    Casual,
}

/// Make the next decision instantly (no claw timing) and run any battle to its end.
/// Returns false once the parade is over.
pub fn advance(run: &mut Run, drafter: Drafter, drummer: Drummer, rng: &mut Rng) -> bool {
    match run.phase {
        Phase::Title => {
            run.tap(0.0);
        }
        Phase::Browse => {
            let stops = run.shelf_stops();
            let slot = match drafter {
                Drafter::Random | Drafter::Casual => {
                    stops.get((rng.next_u64() % stops.len().max(1) as u64) as usize).copied()
                }
                Drafter::Sensible => pick_offer(run),
                Drafter::Without(kind) => pick_offer_biased(run, |k| if k == kind { -1000 } else { 0 }),
                Drafter::Loves(kind) => pick_offer_biased(run, |k| if k == kind { 1000 } else { 0 }),
            };
            if let Some(slot) = slot {
                run.grab(slot);
            }
        }
        Phase::Place => {
            let idx = match drafter {
                Drafter::Random => Some((rng.next_u64() % run.stops.len().max(1) as u64) as usize),
                _ => pick_stop(run),
            };
            run.place(idx.unwrap_or(0));
        }
        Phase::Battle => {
            if let Some(battle) = &mut run.battle {
                while battle.outcome.is_none() {
                    let roll = if battle.drum_ready() && !battle.in_lead_in() {
                        drummer.roll(battle, rng)
                    } else {
                        None
                    };
                    match roll {
                        Some(Grade::Fumble) => {
                            // A fumble rests the drum a beat longer than a clean roll.
                            for _ in 0..=battle.drum_interval() {
                                battle.force_beat(None);
                            }
                        }
                        other => battle.force_beat(other),
                    }
                }
            }
            run.step(0.0);
        }
        Phase::Aftermath { .. } => {
            run.step(crate::run::AFTERMATH_GUARD);
            run.tap(0.0);
        }
        Phase::GameOver { .. } => return false,
        Phase::Grab { .. } | Phase::Drop { .. } | Phase::March { .. } => run.step(0.25),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Offer;

    #[test]
    fn the_autopilot_merges_and_orders_by_role() {
        let mut run = Run::new(9);
        run.line = vec![Toy::new(ToyKind::Teddy), Toy::new(ToyKind::Cannon)];
        run.phase = Phase::Place;
        run.held = Some(Offer { kind: ToyKind::Soldier, copies: 1 });
        run.stops = crate::run::stops_for(&run.line, run.held.unwrap());
        assert_eq!(run.stops[pick_stop(&run).unwrap()], Stop::Insert(1));
        run.held = Some(Offer { kind: ToyKind::Cannon, copies: 1 });
        run.stops = crate::run::stops_for(&run.line, run.held.unwrap());
        assert_eq!(run.stops[pick_stop(&run).unwrap()], Stop::Merge(1));
    }

    #[test]
    fn the_autopilot_plays_a_whole_parade() {
        let mut run = Run::new(11);
        let mut rng = Rng::new(11);
        let mut guard = 0;
        while advance(&mut run, Drafter::Sensible, Drummer::Skilled(0.7), &mut rng) {
            guard += 1;
            assert!(guard < 20_000, "parade never ended at wave {}", run.wave);
        }
        assert_eq!(run.hearts, 0);
        assert!(run.cleared >= 3, "only cleared {}", run.cleared);
        assert!(run.line.len() <= LINE_CAP);
    }
}
