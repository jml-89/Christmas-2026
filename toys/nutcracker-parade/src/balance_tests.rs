//! Whole-parade balance checks: hundreds of autopilot runs with different amounts of skill.
//! `cargo test -p nutcracker-parade balance_report -- --ignored --nocapture` prints the table.

use engine::sim::Rng;

use crate::ai::{Drafter, Drummer, advance};
use crate::run::{KING_WAVE, Run};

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
    losses_by_wave: [u32; 12],
    mean_hearts: f32,
}

fn survey(n: u64, drafter: Drafter, drummer: Drummer) -> Summary {
    let mut crowns = 0;
    let mut cleared = 0;
    let mut max_cleared = 0;
    let mut hearts = 0;
    let mut losses_by_wave = [0u32; 12];
    for seed in 1..=n {
        let o = play(seed, drafter, drummer);
        crowns += o.crowned as u32;
        cleared += o.cleared;
        max_cleared = max_cleared.max(o.cleared);
        hearts += o.hearts_at_crown as u32;
        for w in o.lost_on {
            losses_by_wave[(w as usize).min(11)] += 1;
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
    for (name, drafter, drummer) in rows {
        let s = survey(300, drafter, drummer);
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
    let random = survey(120, Drafter::Random, Drummer::Silent);
    let sensible = survey(120, Drafter::Sensible, Drummer::Silent);
    assert!(sensible.mean_cleared > random.mean_cleared + 1.0, "{} vs {}", sensible.mean_cleared, random.mean_cleared);
    assert!(random.crown_rate < 0.25, "random drafting crowned {}", random.crown_rate);
}

#[test]
fn the_drum_is_worth_learning_but_not_required() {
    let silent = survey(120, Drafter::Sensible, Drummer::Silent);
    let ace = survey(120, Drafter::Sensible, Drummer::Skilled(0.9));
    let masher = survey(120, Drafter::Sensible, Drummer::Masher);
    assert!(ace.crown_rate > silent.crown_rate + 0.15, "ace {} silent {}", ace.crown_rate, silent.crown_rate);
    assert!(silent.crown_rate >= 0.25, "a careful planner can topple the King without the drum: {}", silent.crown_rate);
    assert!(ace.crown_rate >= 0.6, "a good player should usually topple the King: {}", ace.crown_rate);
    assert!(silent.mean_cleared >= 5.0, "a planner who ignores the drum still gets somewhere: {}", silent.mean_cleared);
    assert!(masher.crown_rate < ace.crown_rate - 0.1, "mashing {} should not match timing {}", masher.crown_rate, ace.crown_rate);
}

#[test]
fn the_early_waves_are_gentle_and_the_parade_always_ends() {
    let s = survey(120, Drafter::Sensible, Drummer::Skilled(0.4));
    assert!(s.losses_by_wave[1] + s.losses_by_wave[2] <= 6, "early losses {:?}", s.losses_by_wave);
    assert!(s.max_cleared >= KING_WAVE);
    assert!(s.max_cleared < 60, "someone marched forever: {}", s.max_cleared);
}
