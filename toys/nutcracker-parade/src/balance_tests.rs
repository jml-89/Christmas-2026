//! Whole-parade balance checks: hundreds of autopilot runs with different amounts of thought.
//! `cargo test -p nutcracker-parade balance_report -- --ignored --nocapture` prints the table.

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
    Outcome { cleared: run.cleared, crowned: run.crowned, hearts_at_crown, lost_on }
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
        if std::env::var("FULL").is_ok() { rows.push((format!("without {kind:?}"), Drafter::Without(kind))); }
    }
    for kind in ToyKind::ALL {
        if std::env::var("FULL").is_ok() { rows.push((format!("loves {kind:?}"), Drafter::Loves(kind))); }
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
    let planner = survey(80, Drafter::Planner);
    assert!(random.crown_rate < 0.05, "random tapping crowned {}", random.crown_rate);
    assert!(casual.mean_cleared > random.mean_cleared + 1.5, "{} vs {}", casual.mean_cleared, random.mean_cleared);
    assert!(casual.mean_cleared >= 5.0, "rule-of-thumb play only cleared {}", casual.mean_cleared);
    assert!(planner.crown_rate > casual.crown_rate + 0.2, "planner {} casual {}", planner.crown_rate, casual.crown_rate);
    assert!(planner.crown_rate >= 0.75, "a careful player should usually topple the King: {}", planner.crown_rate);
    // For rule-of-thumb play the King is neither a wall nor a pushover.
    assert!((0.05..=0.6).contains(&casual.crown_rate), "casual play crowned {}", casual.crown_rate);
}

#[test]
fn order_and_trinkets_both_matter() {
    let planner = survey(80, Drafter::Planner);
    let bare = survey(80, Drafter::NoTrinkets);
    let unsorted = survey(80, Drafter::NoReorder);
    assert!(bare.mean_cleared < planner.mean_cleared - 0.8, "trinkets: {} vs {}", bare.mean_cleared, planner.mean_cleared);
    assert!(unsorted.mean_cleared < planner.mean_cleared - 0.8, "order: {} vs {}", unsorted.mean_cleared, planner.mean_cleared);
}

#[test]
fn the_parade_ramps_up_and_always_ends() {
    let s = survey(80, Drafter::Planner);
    let early: u32 = s.losses_by_wave[1..=4].iter().sum();
    assert!(early <= 8, "the first waves should be gentle: {:?}", s.losses_by_wave);
    // The endless parade goes on past the King's first return, and does end.
    assert!(s.max_cleared > 14, "nobody got past wave 14: {}", s.max_cleared);
    assert!(s.max_cleared < 70, "someone marched forever: {}", s.max_cleared);
}

#[test]
fn no_toy_is_mandatory_and_none_is_a_trap() {
    let base = survey(60, Drafter::Planner).crown_rate;
    for kind in ToyKind::ALL {
        let without = survey(60, Drafter::Without(kind)).crown_rate;
        let loves = survey(60, Drafter::Loves(kind)).crown_rate;
        assert!(without >= base - 0.3, "the parade cannot do without {kind:?}: {without} vs {base}");
        assert!(loves >= base - 0.45, "always grabbing {kind:?} sinks the run: {loves} vs {base}");
    }
}
