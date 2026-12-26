//! Whole-parade balance checks: hundreds of autopilot runs with different amounts of thought.
//! `cargo test -p nutcracker-parade balance_report -- --ignored --nocapture` prints the table,
//! and `power_report` prints what each toy, trinket and wave is worth without an autopilot's
//! tastes in the way.

use engine::sim::Rng;

use crate::ai::{Drafter, advance};
use crate::run::Run;
use crate::units::ToyKind;

struct Outcome {
    cleared: u32,
    crowned: bool,
    hearts_at_crown: u8,
    /// The wave each heart was lost on.
    lost_on: Vec<u32>,
}

fn play(seed: u64, drafter: Drafter) -> Outcome {
    let mut run = Run::new(seed);
    let mut rng = Rng::new(seed.wrapping_mul(7919) + 13);
    let mut hearts_at_crown = 0;
    let mut lost_on = Vec::new();
    let mut hearts = run.hearts;
    let mut guard = 0;
    while advance(&mut run, drafter, &mut rng) {
        if run.hearts < hearts {
            hearts = run.hearts;
            lost_on.push(run.wave);
        }
        if run.crowned && hearts_at_crown == 0 {
            hearts_at_crown = run.hearts;
        }
        guard += 1;
        assert!(guard < 20_000, "seed {seed} never ended (wave {})", run.wave);
    }
    Outcome {
        cleared: run.cleared,
        crowned: run.crowned,
        hearts_at_crown,
        lost_on,
    }
}

struct Summary {
    crown_rate: f32,
    mean_cleared: f32,
    max_cleared: u32,
    losses_by_wave: [u32; 22],
    mean_hearts: f32,
}

fn survey(n: u64, drafter: Drafter) -> Summary {
    let mut crowns = 0;
    let mut cleared = 0;
    let mut max_cleared = 0;
    let mut hearts = 0;
    let mut losses_by_wave = [0u32; 22];
    for seed in 1..=n {
        let o = play(seed, drafter);
        crowns += o.crowned as u32;
        cleared += o.cleared;
        max_cleared = max_cleared.max(o.cleared);
        hearts += o.hearts_at_crown as u32;
        for w in o.lost_on {
            losses_by_wave[(w as usize).min(21)] += 1;
        }
    }
    Summary {
        crown_rate: crowns as f32 / n as f32,
        mean_cleared: cleared as f32 / n as f32,
        max_cleared,
        losses_by_wave,
        mean_hearts: hearts as f32 / crowns.max(1) as f32,
    }
}

/// The careful player's 80 parades, which several checks lean on: played once and shared.
fn planner_survey() -> &'static Summary {
    static SURVEY: std::sync::OnceLock<Summary> = std::sync::OnceLock::new();
    SURVEY.get_or_init(|| survey(80, Drafter::Planner))
}

#[test]
#[ignore]
fn balance_report() {
    let mut rows: Vec<(String, Drafter)> = vec![
        ("random".into(), Drafter::Random),
        ("casual".into(), Drafter::Casual),
        ("planner".into(), Drafter::Planner),
        ("planner, no trinkets".into(), Drafter::NoTrinkets),
        ("planner, no reorder".into(), Drafter::NoReorder),
    ];
    for kind in ToyKind::ALL {
        if std::env::var("FULL").is_ok() {
            rows.push((format!("without {kind:?}"), Drafter::Without(kind)));
        }
    }
    for kind in ToyKind::ALL {
        if std::env::var("FULL").is_ok() {
            rows.push((format!("loves {kind:?}"), Drafter::Loves(kind)));
        }
    }
    for (name, drafter) in rows {
        let s = survey(100, drafter);
        println!(
            "{name:22} crown {:>5.1}%  cleared avg {:>5.2} max {:>2}  hearts@crown {:.2}  losses/wave {:?}",
            s.crown_rate * 100.0,
            s.mean_cleared,
            s.max_cleared,
            s.mean_hearts,
            s.losses_by_wave
        );
    }
}

#[test]
fn thinking_it_through_beats_rules_of_thumb_beats_luck() {
    let random = survey(80, Drafter::Random);
    let casual = survey(80, Drafter::Casual);
    let planner = planner_survey();
    assert!(random.crown_rate < 0.05, "random tapping crowned {}", random.crown_rate);
    assert!(
        casual.mean_cleared > random.mean_cleared + 1.5,
        "{} vs {}",
        casual.mean_cleared,
        random.mean_cleared
    );
    assert!(
        casual.mean_cleared >= 5.0,
        "rule-of-thumb play only cleared {}",
        casual.mean_cleared
    );
    assert!(
        planner.crown_rate > casual.crown_rate + 0.2,
        "planner {} casual {}",
        planner.crown_rate,
        casual.crown_rate
    );
    assert!(
        planner.crown_rate >= 0.75,
        "a careful player should usually topple the King: {}",
        planner.crown_rate
    );
    // For rule-of-thumb play the King is neither a wall nor a pushover.
    assert!(
        (0.05..=0.6).contains(&casual.crown_rate),
        "casual play crowned {}",
        casual.crown_rate
    );
}

#[test]
fn order_and_trinkets_both_matter() {
    let planner = planner_survey();
    let bare = survey(80, Drafter::NoTrinkets);
    let unsorted = survey(80, Drafter::NoReorder);
    assert!(
        bare.mean_cleared < planner.mean_cleared - 0.8,
        "trinkets: {} vs {}",
        bare.mean_cleared,
        planner.mean_cleared
    );
    assert!(
        unsorted.mean_cleared < planner.mean_cleared - 0.8,
        "order: {} vs {}",
        unsorted.mean_cleared,
        planner.mean_cleared
    );
}

#[test]
fn the_parade_ramps_up_and_always_ends() {
    let s = planner_survey();
    let early: u32 = s.losses_by_wave[1..=4].iter().sum();
    assert!(early <= 8, "the first waves should be gentle: {:?}", s.losses_by_wave);
    // The endless parade goes on past the King's first return, and does end.
    assert!(s.max_cleared > 14, "nobody got past wave 14: {}", s.max_cleared);
    assert!(s.max_cleared < 70, "someone marched forever: {}", s.max_cleared);
}

#[test]
fn no_toy_is_mandatory_and_none_is_a_trap() {
    // Two dozen independent surveys: by far the heaviest check here, so spread it over the cores.
    let drafters: Vec<Drafter> = std::iter::once(Drafter::Planner)
        .chain(
            ToyKind::ALL
                .into_iter()
                .flat_map(|kind| [Drafter::Without(kind), Drafter::Loves(kind)]),
        )
        .collect();
    let rates = crown_rates_in_parallel(60, &drafters);
    let base = rates[0];
    for (kind, pair) in ToyKind::ALL.into_iter().zip(rates[1..].as_chunks::<2>().0) {
        let [without, loves] = *pair;
        assert!(
            without >= base - 0.3,
            "the parade cannot do without {kind:?}: {without} vs {base}"
        );
        assert!(
            loves >= base - 0.45,
            "always grabbing {kind:?} sinks the run: {loves} vs {base}"
        );
    }
}

/// The crown rate of each drafter over `n` seeds, surveyed on as many threads as there are cores.
fn crown_rates_in_parallel(n: u64, drafters: &[Drafter]) -> Vec<f32> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let next = AtomicUsize::new(0);
    let rates = Mutex::new(vec![0.0; drafters.len()]);
    let workers = std::thread::available_parallelism()
        .map_or(1, |p| p.get())
        .min(drafters.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&drafter) = drafters.get(i) else { break };
                    let rate = survey(n, drafter).crown_rate;
                    rates.lock().unwrap()[i] = rate;
                }
            });
        }
    });
    rates.into_inner().unwrap()
}

/// A line of the size a player would have by `wave`: random toys, grown more than sprawled,
/// with a random trinket from each wave so far.
fn random_line(wave: u32, below: &mut dyn FnMut(usize) -> usize) -> Vec<crate::units::Member> {
    use crate::run::{gift_pool, pool};
    use crate::units::{LINE_CAP, MAX_COPIES, Member};
    let mut line: Vec<Member> = Vec::new();
    let picks = 3 + 2 * (wave - 1);
    for p in 0..picks {
        let w = (p.saturating_sub(3) / 2 + 1).min(wave);
        let kind = pool(w)[below(pool(w).len())];
        let gilded = if w >= 5 && below(8) == 0 { 2 } else { 1 };
        let same: Vec<usize> = (0..line.len())
            .filter(|i| line[*i].toy.kind == kind && line[*i].toy.copies < MAX_COPIES)
            .collect();
        if line.len() >= LINE_CAP || (!line.is_empty() && below(100) < 55) {
            let open: Vec<usize> = (0..line.len()).filter(|i| line[*i].toy.copies < MAX_COPIES).collect();
            if let Some(&i) = same.first().or(open.get(below(open.len().max(1)))) {
                line[i].toy.copies = (line[i].toy.copies + gilded).min(MAX_COPIES);
            }
        } else {
            line.push(Member::with(kind, gilded, None));
        }
    }
    for w in 1..wave {
        let t = gift_pool(w)[below(gift_pool(w).len())];
        let i = below(line.len());
        line[i].trinket = Some(t);
    }
    line
}

fn wins_in_some_order(line: &[crate::units::Member], mice: &[crate::units::Mouse], perms: &[Vec<Vec<usize>>]) -> bool {
    perms[line.len()].iter().any(|perm| {
        let order: Vec<crate::units::Member> = perm.iter().map(|i| line[*i]).collect();
        crate::battle::simulate(&order, mice).0
    })
}

fn all_orders() -> Vec<Vec<Vec<usize>>> {
    (0..=crate::units::LINE_CAP).map(crate::ai::permutations).collect()
}

/// How often random lines of the right size win `wave` (in their best order), and how much
/// better or worse the lines holding each kind of toy do than that, in percentage points.
fn gauntlet_at(wave: u32, n: u32) -> (f32, [f32; 11]) {
    let (mice, perms) = (crate::run::wave_mice(wave), all_orders());
    let mut rng = Rng::new(wave as u64 * 977 + 5);
    let mut below = |n: usize| (rng.next_u64() % n as u64) as usize;
    let (mut with, mut wins, mut total) = ([0u32; 11], [0u32; 11], 0);
    for _ in 0..n {
        let line = random_line(wave, &mut below);
        let won = wins_in_some_order(&line, &mice, &perms);
        total += won as u32;
        for k in ToyKind::ALL {
            if line.iter().any(|m| m.toy.kind == k) {
                with[k.index()] += 1;
                wins[k.index()] += won as u32;
            }
        }
    }
    let base = 100.0 * total as f32 / n as f32;
    (
        base,
        std::array::from_fn(|i| 100.0 * wins[i] as f32 / with[i].max(1) as f32 - base),
    )
}

/// What one more trinket is worth on `wave`: the same random lines, each handed one extra
/// trinket in the best hands and fought in the best order. Percentage points of wins gained.
fn trinket_worth_at(wave: u32, n: u32) -> (f32, [f32; 8]) {
    use crate::units::Trinket;
    let (mice, perms) = (crate::run::wave_mice(wave), all_orders());
    let mut rng = Rng::new(wave as u64 * 977 + 5);
    let mut below = |n: usize| (rng.next_u64() % n as u64) as usize;
    let (mut base, mut wins) = (0u32, [0u32; 8]);
    for _ in 0..n {
        let line = random_line(wave, &mut below);
        base += wins_in_some_order(&line, &mice, &perms) as u32;
        for t in Trinket::ALL {
            let won = (0..line.len()).any(|i| {
                let mut l = line.clone();
                l[i].trinket = Some(t);
                wins_in_some_order(&l, &mice, &perms)
            });
            wins[t.index()] += won as u32;
        }
    }
    let pct = |w: u32| 100.0 * w as f32 / n as f32;
    (pct(base), std::array::from_fn(|i| pct(wins[i]) - pct(base)))
}

/// The planner-free view, for tuning: `cargo test -p nutcracker-parade --release power_report
/// -- --ignored --nocapture`. Random lines do not care what the autopilot likes, so this shows
/// what a toy, a trinket or a wave is worth on its own.
#[test]
#[ignore]
fn power_report() {
    use crate::units::Trinket;
    let cells = |names: Vec<String>, values: &[f32]| -> String {
        names
            .iter()
            .zip(values)
            .map(|(n, v)| format!("{n:.5}{v:+4.0}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    for wave in 4..=27 {
        let (base, toys) = gauntlet_at(wave, 2000);
        println!(
            "wave {wave:>2} win {base:>5.1}% | {}",
            cells(ToyKind::ALL.iter().map(|k| format!("{k:?}")).collect(), &toys)
        );
    }
    for wave in [7, 9, 10, 12, 14, 15, 17, 19, 20] {
        let (base, gifts) = trinket_worth_at(wave, 400);
        println!(
            "wave {wave:>2} win {base:>5.1}% | {}",
            cells(Trinket::ALL.iter().map(|t| format!("{t:?}")).collect(), &gifts)
        );
    }
}

#[test]
fn no_trinket_outshines_the_rest() {
    use crate::units::Trinket;
    // The King, his first return, and deep in the second lap: where trinkets decide battles.
    let mut worth = [0.0f32; 8];
    for wave in [10, 15, 19] {
        let (_, gains) = trinket_worth_at(wave, 250);
        for t in Trinket::ALL {
            assert!(gains[t.index()] > 2.0, "{t:?} does nothing for wave {wave}: {gains:?}");
            worth[t.index()] += gains[t.index()];
        }
    }
    let best = worth.iter().cloned().fold(f32::MIN, f32::max);
    let worst = worth.iter().cloned().fold(f32::MAX, f32::min);
    assert!(best <= 3.0 * worst, "one trinket is worth three of another: {worth:?}");
    // The Wind-up Key in particular used to be worth every other trinket put together.
    let others = Trinket::ALL
        .iter()
        .filter(|t| **t != Trinket::Key)
        .map(|t| worth[t.index()])
        .fold(f32::MIN, f32::max);
    assert!(
        worth[Trinket::Key.index()] <= 1.3 * others,
        "the Key is the only pick again: {worth:?}"
    );
}

#[test]
fn no_toy_drags_a_line_down_or_carries_it() {
    let waves = [10, 15, 18, 20];
    let mut mean = [0.0f32; 11];
    for wave in waves {
        let (_, edge) = gauntlet_at(wave, 1500);
        for k in ToyKind::ALL {
            mean[k.index()] += edge[k.index()] / waves.len() as f32;
        }
    }
    for k in ToyKind::ALL {
        let edge = mean[k.index()];
        assert!(
            edge > -10.0,
            "lines with a {k:?} lose far more often ({edge:+.1} points): {mean:?}"
        );
        assert!(
            edge < 18.0,
            "lines with a {k:?} win far more often ({edge:+.1} points): {mean:?}"
        );
    }
}

#[test]
fn the_endless_parade_climbs_steadily() {
    // Three laps past the King. Every lap opens easier than the lap before ended (a breather),
    // then climbs to the King's return without a free wave or a cliff on the way.
    let odds: Vec<f32> = (11..=25).map(|wave| gauntlet_at(wave, 500).0).collect();
    let laps: Vec<&[f32]> = odds.chunks(5).collect();
    for (i, lap) in laps.iter().enumerate() {
        assert!(lap[0] < 97.0, "lap {i} opens with a free wave: {odds:?}");
        assert!(
            lap[4] < lap[0],
            "the King's return is no harder than the wave that opens lap {i}: {odds:?}"
        );
        for pair in lap.windows(2) {
            assert!(
                pair[1] < pair[0] + 5.0,
                "lap {i} gets easier on the way to the King: {odds:?}"
            );
            assert!(pair[1] > pair[0] - 35.0, "lap {i} has a cliff in it: {odds:?}");
        }
    }
    let mean = |lap: &[f32]| lap.iter().sum::<f32>() / lap.len() as f32;
    assert!(
        mean(laps[0]) > mean(laps[1]) + 10.0 && mean(laps[1]) > mean(laps[2]) + 10.0,
        "{odds:?}"
    );
    assert!(
        mean(laps[0]) > 65.0,
        "the first lap past the King is already a wall: {odds:?}"
    );
    assert!(
        mean(laps[2]) < 35.0,
        "three laps in and the mice are still no threat: {odds:?}"
    );
}
