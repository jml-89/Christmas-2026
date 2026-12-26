//! Level design aid: throw random layouts at a level and report the ones that deliver.
//!
//!   cargo run --release -p gift-chute --example search -- <level> [tries] [max parts] [seed]
//!
//! Prints how often blind luck wins (a rough measure of how open the level is) and the
//! cheapest winners in `trace` layout syntax.

use gift_chute::levels::LEVELS;
use gift_chute::machine::*;
use glam::Vec2;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
}

pub fn spec(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|p| {
            format!(
                "{} {} {} {}{}",
                p.kind.name().split('-').next().unwrap().to_lowercase(),
                p.pos.x,
                p.pos.y,
                p.rot,
                if p.flip { " f" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(1);
    let tries: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(20_000);
    let level = &LEVELS[n - 1];
    let pool: Vec<Kind> = level
        .tray
        .iter()
        .flat_map(|(k, c)| std::iter::repeat_n(*k, *c as usize))
        .collect();
    let max_parts: usize = args
        .get(2)
        .and_then(|a| a.parse().ok())
        .unwrap_or(pool.len())
        .min(pool.len());
    let mut rng = Rng(args
        .get(3)
        .and_then(|a| a.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15));

    let empty = Machine::new(level, &[]).run_to_end();
    println!("level {n} '{}': empty board -> {empty:?}", level.name);
    let mut wins: Vec<(usize, usize, f32, Vec<Part>)> = Vec::new();
    let mut ran = 0;
    let mut by_count = vec![(0usize, 0usize); max_parts + 1];
    for _ in 0..tries {
        let count = 1 + rng.below(max_parts as u64) as usize;
        let mut bag = pool.clone();
        let mut parts = Vec::new();
        for _ in 0..count {
            let kind = bag.swap_remove(rng.below(bag.len() as u64) as usize);
            let mut p = Part::new(
                kind,
                rng.below((BOARD_W / SNAP) as u64 - 1) as f32 * SNAP + SNAP,
                rng.below((BOARD_H / SNAP) as u64 - 1) as f32 * SNAP + SNAP,
            );
            if kind.rotatable() {
                p.rot = rng.below(ROT_STEPS as u64) as i32;
            }
            if kind.flippable() {
                p.flip = rng.below(2) == 1;
            }
            parts.push(p);
        }
        let mut m = Machine::new(level, &parts);
        if m.conflicts().iter().any(|c| *c) {
            continue;
        }
        ran += 1;
        by_count[count].0 += 1;
        while m.outcome.is_none() && m.time < 15.0 {
            m.step();
        }
        if m.outcome == Some(Outcome::Won) {
            by_count[count].1 += 1;
            wins.push((count, m.bells.len() - m.bells_rung(), m.time, parts));
        }
    }
    println!(
        "{} wins from {ran} legal layouts ({:.2}%)",
        wins.len(),
        wins.len() as f32 * 100.0 / ran.max(1) as f32
    );
    for (c, (r, w)) in by_count.iter().enumerate().skip(1) {
        println!("  {c} parts: {w}/{r}");
    }
    wins.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    wins.dedup_by(|a, b| a.3 == b.3);
    // Score the cheapest winners by how well they survive every part being nudged a notch.
    let mut scored: Vec<(usize, usize, usize, f32, &Vec<Part>)> = wins
        .iter()
        .take(60)
        .map(|(count, missed, time, parts)| {
            let mut ok = 0;
            for _ in 0..16 {
                let jig: Vec<Part> = parts
                    .iter()
                    .map(|p| {
                        let mut q = *p;
                        q.pos += Vec2::new(rng.below(3) as f32 - 1.0, rng.below(3) as f32 - 1.0) * SNAP;
                        q.snapped()
                    })
                    .collect();
                let mut m = Machine::new(level, &jig);
                if m.conflicts().iter().any(|c| *c) {
                    continue;
                }
                while m.outcome.is_none() && m.time < 15.0 {
                    m.step();
                }
                ok += (m.outcome == Some(Outcome::Won)) as usize;
            }
            (*count, *missed, 16 - ok, *time, parts)
        })
        .collect();
    scored.sort_by(|a, b| (a.1, a.2, a.0).cmp(&(b.1, b.2, b.0)));
    for (count, missed, fragile, time, parts) in scored.iter().take(8) {
        println!(
            "  {count} parts, {missed} bells missed, sturdy {}/16, {time:.1}s: \"{}\"",
            16 - fragile,
            spec(parts)
        );
    }
    let _ = Vec2::ZERO;
}
