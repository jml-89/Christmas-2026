//! Autopilots: they drive the `?demo` attract mode and the balance tests.
//!
//! Each one answers a single question, "what would you tap next?", so the demo can show its
//! working one tap at a time and the tests can run whole parades in a blink.

use engine::sim::Rng;

use crate::battle::simulate;
use crate::run::{Phase, Pick, Run, SlotAction};
use crate::units::{LINE_CAP, Member, MouseKind, Toy, ToyKind, Trinket};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Shelf(usize),
    Slot(usize),
    Go,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drafter {
    /// Taps whatever, wherever.
    Random,
    /// Picks by rule of thumb and lines toys up by role; never thinks a battle through.
    Casual,
    /// Plays every option out in its head against the coming wave.
    Planner,
    /// A Planner that never touches one kind of toy.
    Without(ToyKind),
    /// A Planner that grabs one kind of toy whenever it is on the shelf.
    Loves(ToyKind),
    /// A Planner that leaves the trinkets in the sack.
    NoTrinkets,
    /// A Planner that picks well but never rearranges the line.
    NoReorder,
}

impl Drafter {
    fn plans(self) -> bool {
        !matches!(self, Drafter::Random | Drafter::Casual)
    }
}

/// Where a toy likes to stand by rule of thumb: low numbers at the front.
fn rank(kind: ToyKind) -> u8 {
    match kind {
        ToyKind::Teddy => 0,
        ToyKind::Robot => 1,
        ToyKind::Doll => 2,
        ToyKind::Jack => 3,
        ToyKind::Nutcracker => 4,
        ToyKind::Ballerina => 5,
        ToyKind::Soldier => 6,
        ToyKind::Gingerbread => 6,
        ToyKind::Horse => 7,
        ToyKind::Drummer => 8,
        ToyKind::Angel => 9,
        ToyKind::Cannon => 10,
    }
}

/// Rule-of-thumb worth of a toy against the coming wave.
fn worth(run: &Run, toy: Toy) -> i32 {
    let count = |k: MouseKind| run.enemy.iter().filter(|m| m.kind == k).count() as i32;
    let v = match toy.kind {
        ToyKind::Nutcracker => 6 + 2 * count(MouseKind::Shield).min(2),
        ToyKind::Cannon => 4 + 2 * count(MouseKind::Slinger).min(2),
        ToyKind::Jack => 3 + count(MouseKind::Pip).min(3),
        ToyKind::Teddy | ToyKind::Robot => 6,
        ToyKind::Soldier | ToyKind::Doll => 5,
        _ => 4,
    };
    v + toy.atk() + toy.max_hp() / 2
}

/// How good a line is against the coming wave: winning matters most, then how comfortably,
/// then how much toy there is for the waves after.
fn value(run: &Run, line: &[Option<Member>; LINE_CAP]) -> i32 {
    let members: Vec<Member> = line.iter().flatten().copied().collect();
    let (won, margin) = simulate(&members, &run.enemy);
    let bulk: i32 = members.iter().map(|m| m.atk() + m.hp() + 3 * m.toy.star() as i32).sum();
    (if won { 10_000 } else { 0 }) + 4 * margin + 3 * bulk
}

pub(crate) fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn go(rest: &mut Vec<usize>, cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if rest.is_empty() {
            out.push(cur.clone());
            return;
        }
        for i in 0..rest.len() {
            let x = rest.remove(i);
            cur.push(x);
            go(rest, cur, out);
            cur.pop();
            rest.insert(i, x);
        }
    }
    let mut out = Vec::new();
    go(&mut (0..n).collect(), &mut Vec::new(), &mut out);
    out
}

/// The best order for the toys on the line (gaps closed), found by fighting every order out.
fn best_order(run: &Run, line: &[Option<Member>; LINE_CAP]) -> [Option<Member>; LINE_CAP] {
    let members: Vec<Member> = line.iter().flatten().copied().collect();
    let mut best = pack(&members);
    let mut best_value = value(run, &best);
    for perm in permutations(members.len()) {
        let order: Vec<Member> = perm.iter().map(|i| members[*i]).collect();
        let candidate = pack(&order);
        let v = value(run, &candidate);
        if v > best_value {
            best_value = v;
            best = candidate;
        }
    }
    best
}

fn by_rank(line: &[Option<Member>; LINE_CAP]) -> [Option<Member>; LINE_CAP] {
    let mut members: Vec<Member> = line.iter().flatten().copied().collect();
    members.sort_by_key(|m| rank(m.toy.kind));
    pack(&members)
}

fn pack(members: &[Member]) -> [Option<Member>; LINE_CAP] {
    let mut line = [None; LINE_CAP];
    for (i, m) in members.iter().take(LINE_CAP).enumerate() {
        line[i] = Some(*m);
    }
    line
}

/// The line as it would stand after tapping `slot` with shelf toy `shelf` in hand.
fn after_place(run: &Run, shelf: usize, slot: usize) -> Option<[Option<Member>; LINE_CAP]> {
    let mut trial = run.clone();
    trial.picked = Some(Pick::Shelf(shelf));
    match trial.tap_slot(slot) {
        SlotAction::Place | SlotAction::Merge | SlotAction::Replace => Some(trial.line),
        _ => None,
    }
}

/// The best (shelf toy, slot) to take next, if any is worth taking.
fn best_pick(run: &Run, drafter: Drafter) -> Option<(usize, usize)> {
    let mut best: Option<(i32, usize, usize)> = None;
    let stay = if run.toy_count() == 0 {
        i32::MIN
    } else {
        value(run, &by_rank(&run.line))
    };
    for shelf in 0..run.shelf.len() {
        let Some(offer) = run.shelf[shelf] else { continue };
        let bias = match drafter {
            Drafter::Without(k) if k == offer.kind => continue,
            Drafter::Loves(k) if k == offer.kind => 100_000,
            _ => 0,
        };
        for slot in 0..LINE_CAP {
            let Some(line) = after_place(run, shelf, slot) else {
                continue;
            };
            let v = value(run, &by_rank(&line)).max(value(run, &line)) + bias;
            if best.is_none_or(|(bv, ..)| v > bv) {
                best = Some((v, shelf, slot));
            }
        }
    }
    best.filter(|(v, ..)| *v > stay).map(|(_, shelf, slot)| (shelf, slot))
}

fn casual_pick(run: &Run) -> Option<(usize, usize)> {
    let owned = |k: ToyKind| run.line.iter().flatten().any(|m| m.toy.kind == k);
    let full = run.toy_count() >= LINE_CAP;
    let shelf = (0..run.shelf.len())
        .filter(|s| run.shelf[*s].is_some())
        .max_by_key(|s| {
            let offer = run.shelf[*s].expect("filtered");
            let bonus = if owned(offer.kind) {
                6
            } else if full {
                -8
            } else {
                0
            };
            (worth(run, offer.toy()) + bonus, std::cmp::Reverse(*s))
        })?;
    let offer = run.shelf[shelf]?;
    let merge = (0..LINE_CAP)
        .find(|i| after_place(run, shelf, *i).is_some() && run.line[*i].is_some_and(|m| m.toy.kind == offer.kind));
    let empty = (0..LINE_CAP).find(|i| run.line[*i].is_none());
    let weakest = (0..LINE_CAP).min_by_key(|i| run.line[*i].map(|m| worth(run, m.toy)).unwrap_or(0));
    let slot = merge
        .or(empty)
        .or(weakest.filter(|i| run.line[*i].is_some_and(|m| worth(run, offer.toy()) > worth(run, m.toy) + 2)))?;
    Some((shelf, slot))
}

/// The best (trinket, slot) to hand out.
fn best_gift(run: &Run) -> Option<(usize, usize)> {
    let mut best: Option<(i32, usize, usize)> = None;
    for gift in 0..run.gifts.len() {
        let Some(trinket) = run.gifts[gift] else { continue };
        for slot in 0..LINE_CAP {
            let Some(member) = run.line[slot] else { continue };
            let mut line = run.line;
            line[slot] = Some(Member {
                trinket: Some(trinket),
                ..member
            });
            // A trinket in the hand of a toy that already had one is worth a little less.
            let v = value(run, &line) - if member.trinket.is_some() { 6 } else { 0 };
            if best.is_none_or(|(bv, ..)| v > bv) {
                best = Some((v, gift, slot));
            }
        }
    }
    best.map(|(_, gift, slot)| (gift, slot))
}

fn casual_gift(run: &Run) -> Option<(usize, usize)> {
    let gift = (0..run.gifts.len()).find(|g| run.gifts[*g].is_some())?;
    let trinket = run.gifts[gift]?;
    let bare = |i: &usize| run.line[*i].is_some_and(|m| m.trinket.is_none());
    let occupied: Vec<usize> = (0..LINE_CAP).filter(|i| run.line[*i].is_some()).collect();
    let front = occupied.iter().copied().find(bare).or(occupied.first().copied());
    let hitter = occupied
        .iter()
        .copied()
        .filter(bare)
        .max_by_key(|i| run.line[*i].map(|m| m.atk()).unwrap_or(0));
    let slot = match trinket {
        Trinket::Thimble | Trinket::Bubble | Trinket::Cocoa | Trinket::Cookie => front,
        _ => hitter.or(front),
    }?;
    Some((gift, slot))
}

/// One tap toward turning the line into `target`.
fn reorder_step(run: &Run, target: &[Option<Member>; LINE_CAP]) -> Option<Action> {
    if let Some(Pick::Slot(from)) = run.picked {
        let to = (0..LINE_CAP).find(|i| run.line[*i] != target[*i] && target[*i] == run.line[from]);
        return Some(Action::Slot(to.unwrap_or(from)));
    }
    let to = (0..LINE_CAP).find(|i| run.line[*i] != target[*i] && target[*i].is_some())?;
    let from = (0..LINE_CAP).find(|j| run.line[*j] == target[to] && target[*j] != run.line[*j])?;
    Some(Action::Slot(from))
}

fn random_below(rng: &mut Rng, n: usize) -> usize {
    (rng.next_u64() % n.max(1) as u64) as usize
}

/// The next tap this autopilot would make while planning (`None` outside the planning phases).
pub fn next_action(run: &Run, drafter: Drafter, rng: &mut Rng) -> Option<Action> {
    let order = |run: &Run| match drafter {
        Drafter::Random | Drafter::NoReorder => None,
        Drafter::Casual => reorder_step(run, &by_rank(&run.line)),
        _ => reorder_step(run, &best_order(run, &run.line)),
    };
    match run.phase {
        Phase::Recruit => {
            if let Some(Pick::Slot(_)) = run.picked {
                return order(run).or(Some(Action::Go));
            }
            if drafter == Drafter::Random {
                if let Some(Pick::Shelf(_)) = run.picked {
                    return Some(Action::Slot(random_below(rng, LINE_CAP)));
                }
                let stops: Vec<usize> = (0..run.shelf.len()).filter(|s| run.shelf[*s].is_some()).collect();
                if run.picks_left > 0 && !stops.is_empty() {
                    return Some(Action::Shelf(stops[random_below(rng, stops.len())]));
                }
                return Some(Action::Go);
            }
            let choice = if run.picks_left == 0 {
                None
            } else if drafter.plans() {
                best_pick(run, drafter)
            } else {
                casual_pick(run)
            };
            match (choice, run.picked) {
                (Some((shelf, slot)), Some(Pick::Shelf(held))) if held == shelf => Some(Action::Slot(slot)),
                (Some((shelf, _)), _) => Some(Action::Shelf(shelf)),
                // Holding something not worth placing: put it back.
                (None, Some(Pick::Shelf(held))) => Some(Action::Shelf(held)),
                (None, _) => order(run).or(Some(Action::Go)),
            }
        }
        Phase::Equip => {
            if let Some(Pick::Slot(_)) = run.picked {
                return order(run).or(Some(Action::Go));
            }
            let choice = match drafter {
                _ if run.gift_picks_left == 0 => None,
                Drafter::NoTrinkets => None,
                Drafter::Random => {
                    let occupied: Vec<usize> = (0..LINE_CAP).filter(|i| run.line[*i].is_some()).collect();
                    Some((
                        random_below(rng, run.gifts.len()),
                        occupied[random_below(rng, occupied.len())],
                    ))
                }
                Drafter::Casual => casual_gift(run),
                _ => best_gift(run),
            };
            match (choice, run.picked) {
                (Some((gift, slot)), Some(Pick::Shelf(held))) if held == gift => Some(Action::Slot(slot)),
                (Some((gift, _)), _) => Some(Action::Shelf(gift)),
                (None, _) => order(run).or(Some(Action::Go)),
            }
        }
        _ => None,
    }
}

pub fn apply(run: &mut Run, action: Action) {
    match action {
        Action::Shelf(slot) => {
            run.tap_shelf(slot);
        }
        Action::Slot(slot) => {
            run.tap_slot(slot);
        }
        Action::Go => {
            run.go();
        }
    }
}

/// Make the next decision instantly and resolve any battle on the spot.
/// Returns false once the parade is over.
pub fn advance(run: &mut Run, drafter: Drafter, rng: &mut Rng) -> bool {
    match run.phase {
        Phase::Title => {
            run.go();
        }
        Phase::Recruit | Phase::Equip => {
            // A phase never needs more than a few dozen taps; the cap only guards against a
            // drafter that dithers.
            for _ in 0..60 {
                let Some(action) = next_action(run, drafter, rng) else {
                    break;
                };
                apply(run, action);
                if action == Action::Go {
                    return true;
                }
            }
            run.picked = None;
            run.go();
        }
        Phase::March { .. } => run.step(0.25),
        Phase::Battle => run.skip_battle(),
        Phase::Aftermath { .. } => {
            run.step(crate::run::AFTERMATH_GUARD);
            run.go();
        }
        Phase::GameOver { .. } => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Offer;

    fn planning(seed: u64) -> Run {
        let mut run = Run::new(seed);
        run.go();
        run
    }

    #[test]
    fn the_planner_takes_what_helps_and_puts_the_tank_in_front() {
        let mut run = planning(9);
        let mut rng = Rng::new(1);
        run.shelf = [None; crate::run::SHELF];
        run.shelf[2] = Some(Offer {
            kind: ToyKind::Soldier,
            copies: 1,
        });
        run.line[0] = Some(Member::new(ToyKind::Soldier));
        run.line[1] = Some(Member::new(ToyKind::Teddy));
        run.picks_left = 1;
        assert_eq!(next_action(&run, Drafter::Planner, &mut rng), Some(Action::Shelf(2)));
        let mut taps = 0;
        loop {
            match next_action(&run, Drafter::Planner, &mut rng) {
                Some(Action::Go) | None => break,
                Some(a) => apply(&mut run, a),
            }
            taps += 1;
            assert!(taps < 12, "the planner dithers");
        }
        assert_eq!(run.picks_left, 0);
        // Teddy in front so a soldier covers him.
        assert_eq!(run.line[0].unwrap().toy.kind, ToyKind::Teddy);
        assert_eq!(run.line[1].unwrap().toy.kind, ToyKind::Soldier);
    }

    #[test]
    fn every_autopilot_plays_a_whole_parade() {
        for drafter in [
            Drafter::Random,
            Drafter::Casual,
            Drafter::Planner,
            Drafter::NoTrinkets,
            Drafter::NoReorder,
        ] {
            let mut run = Run::new(11);
            let mut rng = Rng::new(11);
            let mut guard = 0;
            while advance(&mut run, drafter, &mut rng) {
                guard += 1;
                assert!(guard < 5_000, "{drafter:?} never finished (wave {})", run.wave);
            }
            assert_eq!(run.hearts, 0);
            assert!(run.toy_count() <= LINE_CAP && run.toy_count() >= 1);
        }
    }

    #[test]
    fn reordering_reaches_any_target() {
        let mut run = planning(3);
        let kinds = [ToyKind::Teddy, ToyKind::Soldier, ToyKind::Jack, ToyKind::Angel];
        for (i, k) in kinds.iter().enumerate() {
            run.line[i] = Some(Member::new(*k));
        }
        let target = pack(&[
            Member::new(ToyKind::Angel),
            Member::new(ToyKind::Jack),
            Member::new(ToyKind::Teddy),
            Member::new(ToyKind::Soldier),
        ]);
        let mut taps = 0;
        while let Some(Action::Slot(s)) = reorder_step(&run, &target) {
            run.tap_slot(s);
            taps += 1;
            assert!(taps <= 2 * LINE_CAP);
        }
        assert_eq!(run.line, target);
    }
}
