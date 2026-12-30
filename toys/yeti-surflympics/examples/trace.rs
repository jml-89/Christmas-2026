//! Tuning tool: one heat with a bot, logging every judged move and a sample each second.
//! `cargo run --example trace -- <seed> [complete|turns|airs|cruise|human|metronome]`.

use yeti_surflympics::controls::{Hands, Style, Surfer};
use yeti_surflympics::sim::*;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_SEED);
    let mode = args.next();
    let human = mode.as_deref() == Some("human");
    let mut hands = Hands::new(seed);
    let style = match mode.as_deref() {
        Some("turns") => Style::TurnsOnly,
        Some("airs") => Style::AirsOnly,
        Some("cruise") => Style::Cruise,
        _ => Style::Complete,
    };
    let dt = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    let mut bot = if human {
        Surfer::careful(style)
    } else {
        Surfer::new(style)
    };
    let mut next = 0.0;
    for _ in 0..(400.0 / dt) as usize {
        if sim.phase == Phase::Done {
            break;
        }
        let mut down = bot.decide(&sim);
        if human {
            down = hands.play(down, dt);
        }
        // A blind rhythm, for seeing what the wave does to someone who is not looking at it.
        if mode.as_deref() == Some("metronome") && sim.riding() {
            down = (sim.ride.time % 2.2) < 1.0;
        }
        sim.set_hold(down);
        sim.step(dt);
        let t = sim.ride.time;
        for e in sim.drain_events() {
            match e {
                SurfEvent::DropIn { wave } => {
                    next = 0.0;
                    let w = sim.current_wave();
                    let plan: Vec<String> = w
                        .sections
                        .iter()
                        .map(|s| format!("{} {:.0}", s.kind.name(), s.x1 - s.x0))
                        .collect();
                    println!(
                        "--- wave {} face {:.1} m, {:.0} m: {}",
                        wave + 1,
                        w.face,
                        w.length,
                        plan.join(", ")
                    );
                }
                SurfEvent::BottomTurn { .. } | SurfEvent::SpinQueued { .. } | SurfEvent::TubeEnter => {}
                other => println!("{t:6.2} {other:?}"),
            }
        }
        if sim.riding() && t >= next {
            next += 1.0;
            let j = sim.judges();
            println!(
                "{t:6.2} x={:<4.0} gap={:<5.1} share={:.2} v={:<4.1} {:<6} {} rip {:.1} loft {:.1} deep {:.1}",
                sim.ride.x,
                sim.ride.gap(),
                sim.face_share(),
                sim.ride.speed,
                sim.current_wave().section_at(sim.ride.x).kind.name(),
                if sim.in_air() {
                    "AIR "
                } else if sim.ride.in_tube {
                    "TUBE"
                } else {
                    "    "
                },
                j[0],
                j[1],
                j[2],
            );
        }
    }
    println!(
        "heat {:.1} from {:?}",
        sim.total() as f32 / 10.0,
        sim.cards.iter().map(|c| c.tenths).collect::<Vec<_>>()
    );
}
