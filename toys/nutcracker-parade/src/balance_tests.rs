//! Whole-parade balance checks: hundreds of autopilot runs with different amounts of skill.
//! `cargo test -p nutcracker-parade balance_report -- --ignored --nocapture` prints the table.

use engine::sim::Rng;

use crate::ai::{Drafter, Drummer, advance};
use crate::run::Run;

struct Outcome {
    cleared: u32,
    crowned: bool,
    hearts_at_crown: u8,
    /// Hearts left when each of the first ten waves was first reached.
    lost_on: Vec<u32>,
}

fn play(seed: u64, drafter: Drafter, drummer: Drummer) -> Outcome {
    let mut run = Run::new(seed);
    let mut rng = Rng::new(seed.wrapping_mul(7919) + 13);
    let mut hearts_at_crown = 0;
    let mut lost_on = Vec::new();
    let mut hearts = run.hearts;
    let mut guard = 0;
    while advance(&mut run, drafter, drummer, &mut rng) {
        if run.hearts < hearts {
            hearts = run.hearts;
            lost_on.push(run.wave);
        }
        if run.crowned && hearts_at_crown == 0 {
            hearts_at_crown = run.hearts;
        }
        guard += 1;
        assert!(guard < 50_000, "seed {seed} never ended (wave {})", run.wave);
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

fn survey(n: u64, drafter: Drafter, drummer: Drummer) -> Summary {
    let mut crowns = 0;
    let mut cleared = 0;
    let mut max_cleared = 0;
    let mut hearts = 0;
    let mut losses_by_wave = [0u32; 22];
    for seed in 1..=n {
        let o = play(seed, drafter, drummer);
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
    let rows = [
        ("random draft, no drum", Drafter::Random, Drummer::Silent),
        ("random draft, masher", Drafter::Random, Drummer::Masher),
        ("random draft, ace drum", Drafter::Random, Drummer::Skilled(0.9)),
        ("sensible, no drum", Drafter::Sensible, Drummer::Silent),
        ("sensible, masher", Drafter::Sensible, Drummer::Masher),
        ("sensible, ok drum", Drafter::Sensible, Drummer::Skilled(0.4)),
        ("sensible, ace drum", Drafter::Sensible, Drummer::Skilled(0.9)),
    ];
    let mut rows: Vec<(String, Drafter, Drummer)> = rows.iter().map(|(n, d, r)| (n.to_string(), *d, *r)).collect();
    rows.push(("casual draft, ok drum".into(), Drafter::Casual, Drummer::Skilled(0.4)));
    rows.push(("casual draft, masher".into(), Drafter::Casual, Drummer::Masher));
    for kind in crate::units::ToyKind::ALL {
        rows.push((format!("without {kind:?}"), Drafter::Without(kind), Drummer::Skilled(0.4)));
    }
    for kind in crate::units::ToyKind::ALL {
        rows.push((format!("loves {kind:?}"), Drafter::Loves(kind), Drummer::Skilled(0.4)));
    }
    for (name, drafter, drummer) in rows {
        let s = survey(200, drafter, drummer);
        println!(
            "{name:24} crown {:>5.1}%  cleared avg {:>5.2} max {:>2}  hearts@crown {:.2}  losses/wave {:?}",
            s.crown_rate * 100.0,
            s.mean_cleared,
            s.max_cleared,
            s.mean_hearts,
            s.losses_by_wave
        );
    }
}

#[test]
fn planning_matters_more_than_luck() {
    let random = survey(150, Drafter::Random, Drummer::Silent);
    let casual = survey(150, Drafter::Casual, Drummer::Skilled(0.4));
    let sensible = survey(150, Drafter::Sensible, Drummer::Silent);
    assert!(sensible.mean_cleared > random.mean_cleared + 4.0, "{} vs {}", sensible.mean_cleared, random.mean_cleared);
    assert!(random.crown_rate < 0.05, "random drafting crowned {}", random.crown_rate);
    // Grabbing whatever comes but lining it up properly gets a beginner well into the parade.
    assert!(casual.mean_cleared >= 7.0, "casual play only cleared {}", casual.mean_cleared);
    assert!(casual.crown_rate < sensible.crown_rate, "drafting should matter");
}

#[test]
fn the_drum_is_worth_learning_but_not_required() {
    let silent = survey(150, Drafter::Sensible, Drummer::Silent);
    let ok = survey(150, Drafter::Sensible, Drummer::Skilled(0.4));
    let ace = survey(150, Drafter::Sensible, Drummer::Skilled(0.9));
    let masher = survey(150, Drafter::Sensible, Drummer::Masher);
    assert!((0.35..=0.8).contains(&silent.crown_rate), "silent planner crowned {}", silent.crown_rate);
    assert!(ok.crown_rate > silent.crown_rate + 0.15, "ok {} silent {}", ok.crown_rate, silent.crown_rate);
    assert!(ace.crown_rate >= 0.85, "a good player should usually topple the King: {}", ace.crown_rate);
    assert!(masher.crown_rate < ok.crown_rate - 0.08, "mashing {} should not match timing {}", masher.crown_rate, ok.crown_rate);
    assert!(ace.mean_cleared > ok.mean_cleared, "precision should carry a run further");
}

#[test]
fn the_parade_ramps_up_and_always_ends() {
    let s = survey(150, Drafter::Sensible, Drummer::Skilled(0.4));
    let early: u32 = s.losses_by_wave[1..=5].iter().sum();
    assert!(early <= 6, "the first five waves should be gentle: {:?}", s.losses_by_wave);
    let middle: u32 = s.losses_by_wave[6..=9].iter().sum();
    assert!(middle >= 8, "waves 6-9 should bite a little: {:?}", s.losses_by_wave);
    // The King is the hardest wave of the first ten, but most runs get past him.
    let king = s.losses_by_wave[10];
    assert!(s.losses_by_wave[1..10].iter().all(|l| *l < king), "{:?}", s.losses_by_wave);
    assert!(s.crown_rate >= 0.7, "crowned {}", s.crown_rate);
    // The endless parade goes on past the King's first return, and does end.
    assert!(s.max_cleared > 15, "nobody got past wave 15: {}", s.max_cleared);
    assert!(s.max_cleared < 60, "someone marched forever: {}", s.max_cleared);
}

#[test]
fn no_toy_is_mandatory_and_none_is_a_trap() {
    let base = survey(150, Drafter::Sensible, Drummer::Skilled(0.4)).crown_rate;
    for kind in crate::units::ToyKind::ALL {
        let without = survey(150, Drafter::Without(kind), Drummer::Skilled(0.4)).crown_rate;
        let loves = survey(150, Drafter::Loves(kind), Drummer::Skilled(0.4)).crown_rate;
        assert!(without >= 0.25, "the parade cannot do without {kind:?}: {without}");
        assert!(without <= base + 0.1, "the parade is better off without {kind:?}: {without} vs {base}");
        assert!(loves >= base - 0.3, "always grabbing {kind:?} sinks the run: {loves} vs {base}");
    }
}
