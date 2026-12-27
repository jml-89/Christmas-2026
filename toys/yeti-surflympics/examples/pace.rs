//! Tuning tool: one heat with a bot, sampled every two seconds (altitude, speed, zone, pot).
//! `cargo run --example pace -- <seed>`.

use yeti_surflympics::controls::DemoBot;
use yeti_surflympics::sim::*;
fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(31337);
    let dt = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    sim.start();
    let mut bot = DemoBot::new();
    let (mut t, mut next) = (0.0f32, 0.0);
    while sim.phase != Phase::Done && t < 170.0 {
        let hold = bot.decide(dt, &sim);
        if hold != sim.grip {
            sim.set_hold(hold);
        }
        sim.step(dt);
        t += dt;
        for e in sim.drain_events() {
            match e {
                SurfEvent::Landmark { index } => println!("{t:6.2} LANDMARK {}", LANDMARKS[index].1),
                SurfEvent::KrampusSnatch { lost_points, .. } => println!("{t:6.2} SNATCH lost={lost_points}"),
                SurfEvent::Splashed(r) => println!("{t:6.2} SPLASH pts={} apex={:.0}", r.points, r.apex),
                _ => {}
            }
        }
        if t >= next {
            next = t + 2.0;
            println!(
                "{t:6.2} {:<10} y={:<4.0} v={:<4.0} {:?} mult={:.1} pot={} score={}",
                sim.zone().name(),
                sim.pos.y,
                sim.speed(),
                sim.motion,
                sim.combo_mult,
                sim.unbanked_value(),
                sim.score
            );
        }
    }
    println!("score {} rails {} top {:.0}", sim.score, sim.total_rails, sim.top_speed);
}
