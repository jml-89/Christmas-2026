//! Level design aid: run a layout and write an SVG strobe picture of what happened.
//!
//!   cargo run -p gift-chute --example trace -- <level number> [out.svg] ["plank 2 5 -2; snowball 1 8"]
//!
//! With no layout the level's stored solution is used ("-" for an empty board).

use gift_chute::levels::LEVELS;
use gift_chute::machine::*;
use glam::Vec2;

fn parse(spec: &str) -> Vec<Part> {
    spec.split(';')
        .filter(|s| !s.trim().is_empty() && s.trim() != "-")
        .map(|s| {
            let t: Vec<&str> = s.split_whitespace().collect();
            let kind = Kind::ALL
                .into_iter()
                .find(|k| k.name().to_lowercase().starts_with(&t[0].to_lowercase()))
                .unwrap_or_else(|| panic!("unknown part {}", t[0]));
            let num = |i: usize| t.get(i).map_or(0.0, |v| v.parse::<f32>().unwrap());
            let mut p = Part::new(kind, num(1), num(2)).rot(num(3) as i32);
            p.flip = t.get(4).is_some();
            p
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(1);
    let level = &LEVELS[n - 1];
    let out = args.get(1).cloned().unwrap_or_else(|| "trace.svg".into());
    let parts = args.get(2).map_or_else(|| level.solution.to_vec(), |s| parse(s));
    let mut m = Machine::new(level, &parts);
    let conflicts = m.conflicts();

    let s = 80.0;
    let y = |v: f32| (BOARD_H - v) * s;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><rect width="100%" height="100%" fill="#14202e"/>"##,
        BOARD_W * s,
        BOARD_H * s
    );
    for i in 0..=(BOARD_W as i32) {
        svg += &format!(
            r##"<line x1="{0}" y1="0" x2="{0}" y2="{1}" stroke="#2a3a4e"/><text x="{0}" y="12" fill="#789" font-size="11">{i}</text>"##,
            i as f32 * s,
            BOARD_H * s
        );
    }
    for i in 0..=(BOARD_H as i32) {
        svg += &format!(
            r##"<line x1="0" y1="{0}" x2="{1}" y2="{0}" stroke="#2a3a4e"/><text x="2" y="{0}" fill="#789" font-size="11">{i}</text>"##,
            y(i as f32),
            BOARD_W * s
        );
    }
    let draw = |m: &Machine, svg: &mut String, opacity: f32, only_moving: bool| {
        for a in &m.actors {
            let b = &m.world.bodies[a.body];
            if !b.alive || a.role == Role::Frame || (only_moving && !b.is_dynamic()) {
                continue;
            }
            let color = match a.role {
                Role::Cargo(_) => "#ff5060",
                Role::Wall(_) => "#8a6a44",
                Role::Sack => "#c03040",
                Role::Part(Kind::Snowball) => "#e8f0ff",
                Role::Part(Kind::Balloon) => "#60c0ff",
                Role::Part(Kind::Trampoline) => "#50e080",
                Role::Part(Kind::Conveyor) => "#a0a0b0",
                Role::Part(Kind::JackBox) => "#e0a030",
                Role::Part(Kind::Fan) => "#40b0b0",
                _ => "#e8d8b0",
            };
            for sh in &b.shapes {
                match &sh.geom {
                    gift_chute::phys::Geom::Circle { center, radius } => {
                        let c = b.world_point(*center);
                        let e = b.world_point(*center + Vec2::X * *radius);
                        *svg += &format!(
                            r##"<circle cx="{}" cy="{}" r="{}" fill="{color}" fill-opacity="{opacity}"/><line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#000" stroke-opacity="{opacity}"/>"##,
                            c.x * s,
                            y(c.y),
                            radius * s,
                            c.x * s,
                            y(c.y),
                            e.x * s,
                            y(e.y)
                        );
                    }
                    gift_chute::phys::Geom::Poly { verts, .. } => {
                        let pts: String = verts
                            .iter()
                            .map(|v| {
                                let p = b.world_point(*v);
                                format!("{},{} ", p.x * s, y(p.y))
                            })
                            .collect();
                        *svg += &format!(r##"<polygon points="{pts}" fill="{color}" fill-opacity="{opacity}"/>"##);
                    }
                }
            }
        }
    };
    draw(&m, &mut svg, 1.0, false);
    for b in &m.bells {
        svg += &format!(
            r##"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="#ffd040" stroke-width="3"/>"##,
            b.x * s,
            y(b.y),
            0.2 * s
        );
    }
    let mut step = 0;
    let mut log = Vec::new();
    while m.outcome.is_none() {
        m.step();
        for e in &m.events {
            match e {
                Event::Thud { .. } | Event::Bounce { .. } => {}
                e => log.push(format!("{:.2}s {:?}", m.time, e)),
            }
        }
        step += 1;
        if step % 24 == 0 && m.time < 12.0 {
            draw(&m, &mut svg, 0.22, true);
        }
    }
    draw(&m, &mut svg, 0.9, true);
    svg += "</svg>";
    std::fs::write(&out, svg).unwrap();
    println!(
        "level {n} '{}': {:?} at {:.2}s, bells {}/{}, parts {}, stars {}, conflicts {:?}",
        level.name,
        m.outcome.unwrap(),
        m.time,
        m.bells_rung(),
        m.bells.len(),
        parts.len(),
        stars(level, &m),
        conflicts.iter().skip(m.fixed_count).collect::<Vec<_>>()
    );
    for id in &m.cargo_bodies {
        println!("  cargo ends at {:?}", m.world.bodies[*id].pos);
    }
    for l in log {
        println!("  {l}");
    }
}
