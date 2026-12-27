//! Tuning tool: plays one heat with the skilled bot and prints every Krampus chase second by
//! second (fuse, margin over the fall to the sea, pot). `cargo run --example trace -- <seed>`.

use yeti_surflympics::controls::DemoBot;
use yeti_surflympics::sim::*;
fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(31337);
    let dt = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    sim.start();
    let mut bot = DemoBot::new();
    let mut t = 0.0f32;
    let mut next = 0.0;
    while sim.phase != Phase::Done && t < 170.0 {
        let hold = bot.decide(dt, &sim);
        if hold != sim.grip {
            sim.set_hold(hold);
        }
        sim.step(dt);
        t += dt;
        for e in sim.drain_events() {
            match e {
                SurfEvent::KrampusWake => println!("{t:6.2} WAKE y={:.0} mult={:.1}", sim.pos.y, sim.combo_mult),
                SurfEvent::KrampusSnatch { lost_points, .. } => {
                    println!("{t:6.2} SNATCH lost={lost_points} y={:.0}", sim.pos.y)
                }
                SurfEvent::Splashed(r) => println!(
                    "{t:6.2} SPLASH pts={} esc={} shave={:.2}",
                    r.points, r.escaped, r.close_shave
                ),
                SurfEvent::RailSnap { kind, .. } => println!("{t:6.2}   snap {kind:?} y={:.0}", sim.pos.y),
                SurfEvent::RailDerail { .. } => println!("{t:6.2}   derail"),
                _ => {}
            }
        }
        if sim.krampus.hunting && t >= next {
            next = t + 0.5;
            println!(
                "{t:6.2}     {:?} y={:.0} v=({:.0},{:.0}) fuse={:.1} margin={:.1} mult={:.1} pot={}",
                sim.motion,
                sim.pos.y,
                sim.vel.x,
                sim.vel.y,
                sim.krampus.fuse,
                sim.dive_margin().unwrap_or(0.0),
                sim.combo_mult,
                sim.unbanked_value()
            );
        }
    }
    println!("score {}", sim.score);
}
