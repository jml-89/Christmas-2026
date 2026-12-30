use super::*;
use crate::forts::{FORTS, Mount};

const DT: f32 = STEP_DT;

fn empty_sim(seed: u64) -> SiegeSim {
    let mut sim = SiegeSim::new(seed);
    sim.blocks.clear();
    sim.elves.clear();
    sim.next_block_id = 0;
    sim
}

fn block(id: usize, x: f32, bottom: f32, w: f32, h: f32, material: BlockMaterial) -> BlockBody {
    BlockBody::from_spec(id, BlockSpec::new(x, bottom + h * 0.5, w, h, material))
}

fn add_block(sim: &mut SiegeSim, x: f32, bottom: f32, w: f32, h: f32, m: BlockMaterial) -> usize {
    let id = sim.next_block_id;
    sim.next_block_id += 1;
    sim.blocks.push(block(id, x, bottom, w, h, m));
    sim.blocks.len() - 1
}

fn add_elf(sim: &mut SiegeSim, kind: ElfKind, x: f32, feet_y: f32) -> usize {
    let id = sim.elves.len();
    sim.elves
        .push(ElfTarget::spawn(id, "Testy", 0, kind, Vec2::new(x, feet_y), 0.0));
    id
}

/// Put a projectile straight into the world (bypassing the catapult) as an open shot.
fn inject(sim: &mut SiegeSim, ammo: AmmoKind, pos: Vec2, vel: Vec2) {
    let mut p = Projectile::from_launch(LaunchCommand {
        angle_rad: 0.0,
        power: 0.5,
        ammo,
    });
    p.pos = pos;
    p.vel = vel;
    sim.projectiles = vec![p];
    sim.phase = SiegePhase::InFlight;
    sim.shot = ShotSummary {
        shot_index: 1,
        ammo: Some(ammo),
        ..ShotSummary::default()
    };
    sim.shot_open = true;
    sim.shot_timer = 0.0;
    sim.activity_timer = 0.0;
    sim.quiet_timer = 0.0;
}

fn run(sim: &mut SiegeSim, steps: usize) {
    for _ in 0..steps {
        sim.step(DT);
    }
}

/// Step until the shot has fully resolved (back to Aiming, or Victory / OutOfAmmo).
fn run_until_resolved(sim: &mut SiegeSim) -> Vec<SiegeEvent> {
    let mut events = Vec::new();
    for _ in 0..(40.0 / DT) as usize {
        sim.step(DT);
        events.extend(sim.drain_events());
        if !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            return events;
        }
    }
    panic!("shot never resolved (phase {:?})", sim.phase);
}

fn cmd(angle_deg: f32, power: f32, ammo: AmmoKind) -> LaunchCommand {
    LaunchCommand {
        angle_rad: angle_deg.to_radians(),
        power,
        ammo,
    }
}

// ---------------------------------------------------------------------------------------------
// Structure & materials (ported)
// ---------------------------------------------------------------------------------------------

#[test]
fn all_forts_have_zero_initial_overlap_and_stay_stable_even_when_awake() {
    for fort in FortId::ALL {
        let mut sim = SiegeSim::new(42);
        sim.load_fort(fort);

        for i in 0..sim.blocks.len() {
            for j in (i + 1)..sim.blocks.len() {
                if let Some(m) = sat_obb_obb_manifold(&sim.blocks[i], &sim.blocks[j]) {
                    let max_pen = m.pens[..m.count].iter().copied().fold(0.0_f32, f32::max);
                    assert!(
                        max_pen < 0.015,
                        "fort {fort:?} blocks {i} and {j} overlap by {max_pen:.4} at spawn"
                    );
                }
            }
        }

        // WAKE EVERY BLOCK AND ELF and simulate 2 full seconds under gravity: every fort must stand.
        let initial_positions: Vec<Vec2> = sim.blocks.iter().map(|b| b.pos).collect();
        let initial_angles: Vec<f32> = sim.blocks.iter().map(|b| b.angle).collect();
        sim.wake_all();
        run(&mut sim, 240);
        for ((b, init), init_angle) in sim
            .blocks
            .iter()
            .zip(initial_positions.iter())
            .zip(initial_angles.iter())
        {
            assert!(!b.destroyed, "fort {fort:?} block {} broke while standing!", b.id);
            let drift = b.pos.distance(*init);
            assert!(
                drift < 0.10,
                "fort {fort:?} block {} ({:?}) drifted {drift:.3}m when awake under gravity!",
                b.id,
                b.material
            );
            assert!(
                (b.angle - init_angle).abs() < 0.06,
                "fort {fort:?} block {} tipped {:.3} rad while standing!",
                b.id,
                b.angle - init_angle
            );
            if b.is_frozen() {
                assert_eq!(b.pos, *init, "terrain and pinned blocks never move");
                assert!(!b.awake);
            }
        }
        for e in &sim.elves {
            assert!(
                !e.knocked && e.hp == e.max_hp,
                "fort {fort:?} elf {} ({}) hurt while standing: pos={:?} home={:?} hp={:.1}",
                e.id,
                e.name,
                e.pos,
                e.home_pos,
                e.hp
            );
        }
        assert_eq!(sim.phase, SiegePhase::Aiming);
        // Every block built with a mount is still pinned, and the fort stays under the block cap
        // with room for shards.
        let bp = fort.blueprint();
        for (b, spec) in sim.blocks.iter().zip(&bp.blocks) {
            let should_pin = spec.mount != Mount::Free && !spec.material.is_static();
            assert_eq!(b.pinned, should_pin, "fort {fort:?} block {} let go", b.id);
        }
        assert!(bp.blocks.len() <= 60, "fort {fort:?} has {} blocks", bp.blocks.len());
        // Elves stand on something: their boots are within 2 cm of a block top or the snow.
        for e in &bp.elves {
            let supported = e.y.abs() < 0.02
                || bp
                    .blocks
                    .iter()
                    .any(|b| b.angle == 0.0 && (e.x - b.x).abs() <= b.w * 0.5 && (b.y + b.h * 0.5 - e.y).abs() < 0.02);
            assert!(supported, "fort {fort:?}: {} floats at ({}, {})", e.name, e.x, e.y);
        }
    }
}

#[test]
fn woken_pristine_forts_do_not_creep_over_a_minute() {
    // B11 (mitigated, not eliminated): a woken, untouched fort settles within ~12 cm, goes back
    // to sleep and then stays put (was 0.25 m and still moving on the Gate belfry).
    for fort in FortId::ALL {
        let mut sim = SiegeSim::new(7);
        sim.load_fort(fort);
        let initial: Vec<Vec2> = sim.blocks.iter().map(|b| b.pos).collect();
        sim.wake_all();
        run(&mut sim, 2 * 120);
        let settled: Vec<Vec2> = sim.blocks.iter().map(|b| b.pos).collect();
        run(&mut sim, 58 * 120);
        let mut creep = 0.0_f32;
        let mut total = 0.0_f32;
        for ((b, i), s) in sim.blocks.iter().zip(&initial).zip(&settled) {
            creep = creep.max(b.pos.distance(*s));
            total = total.max(b.pos.distance(*i));
        }
        assert!(creep < 0.08, "fort {fort:?} crept {creep:.3} m between t=2s and t=60s");
        assert!(total < 0.12, "fort {fort:?} moved {total:.3} m in 60 s");
        assert!(
            sim.blocks.iter().all(|b| !b.awake),
            "fort {fort:?} never went back to sleep"
        );
        assert_eq!(
            sim.remaining_elves(),
            sim.elves.len(),
            "fort {fort:?} lost an elf idling"
        );
    }
}

#[test]
fn ice_slides_much_further_than_gingerbread_due_to_low_friction() {
    let slide = |m: BlockMaterial| {
        let mut sim = empty_sim(1);
        let i = add_block(&mut sim, 0.0, 0.0, 0.8, 0.8, m);
        sim.blocks[i].wake();
        sim.blocks[i].vel = Vec2::new(6.0, 0.0);
        run(&mut sim, 360);
        sim.blocks[i].pos.x
    };
    let ice = slide(BlockMaterial::Ice);
    let ginger = slide(BlockMaterial::Gingerbread);
    assert!(
        ice > ginger * 2.0,
        "expected Ice ({ice:.2}m) to slide >2x further than Gingerbread ({ginger:.2}m)"
    );
}

#[test]
fn marshmallow_absorbs_snowball_damage_while_ice_shatters_into_shards() {
    let mut marsh = empty_sim(2);
    let m = add_block(&mut marsh, 0.0, 0.0, 0.8, 2.0, BlockMaterial::Marshmallow);
    inject(
        &mut marsh,
        AmmoKind::Snowball,
        Vec2::new(-1.2, 1.0),
        Vec2::new(12.0, 0.0),
    );
    run(&mut marsh, 30);
    assert!(
        !marsh.blocks[m].destroyed && marsh.blocks[m].hp > marsh.blocks[m].max_hp * 0.7,
        "marshmallow should absorb snowball damage, hp={}/{}",
        marsh.blocks[m].hp,
        marsh.blocks[m].max_hp
    );

    let mut ice = empty_sim(3);
    let i = add_block(&mut ice, 0.0, 0.0, 0.5, 2.0, BlockMaterial::Ice);
    inject(&mut ice, AmmoKind::Snowball, Vec2::new(-1.2, 1.0), Vec2::new(14.0, 0.0));
    run(&mut ice, 30);
    assert!(
        ice.blocks[i].destroyed,
        "ice pillar should shatter on fast snowball hit"
    );
    let spawned = ice.blocks.iter().filter(|b| b.is_shard).count();
    let alive = ice.blocks.iter().filter(|b| b.is_shard && !b.destroyed).count();
    assert_eq!(
        spawned, 2,
        "shattering tall ice pillar should fracture into 2 physical shards"
    );
    assert!(
        alive >= 1,
        "at least one ice shard should still be tumbling after 0.25s"
    );
}

#[test]
fn fruitcake_stone_resists_snowball_far_better_than_bomb_or_icicle() {
    let dmg_from = |ammo: AmmoKind| {
        let mut sim = empty_sim(4);
        let i = add_block(&mut sim, 0.0, 0.0, 0.7, 2.0, BlockMaterial::FruitcakeStone);
        inject(&mut sim, ammo, Vec2::new(-1.2, 1.0), Vec2::new(13.0, 0.0));
        run(&mut sim, 30);
        sim.blocks[i].max_hp - sim.blocks[i].hp
    };
    let sb = dmg_from(AmmoKind::Snowball);
    let bomb = dmg_from(AmmoKind::OrnamentBomb);
    let icicle = dmg_from(AmmoKind::Icicle);
    assert!(sb > 0.0);
    assert!(
        bomb > sb * 2.5,
        "bomb ({bomb:.1}) should vastly outperform snowball ({sb:.1}) vs stone"
    );
    assert!(
        icicle > sb * 4.0,
        "icicle ({icicle:.1}) should vastly outperform snowball ({sb:.1}) vs stone"
    );
}

#[test]
fn ornament_kegs_detonate_in_delayed_chain_reaction_with_a_chain_bonus() {
    let mut sim = empty_sim(11);
    let k0 = add_block(&mut sim, 0.0, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    add_block(&mut sim, 1.6, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    sim.damage_block(k0, 1000.0, DamageSource::BlockImpact);

    let mut primed = 0usize;
    let mut explosion_ticks: Vec<usize> = Vec::new();
    let mut chain_popups: Vec<(u32, &'static str)> = Vec::new();
    for tick in 0..90 {
        sim.step(DT);
        for ev in sim.drain_events() {
            match ev {
                SiegeEvent::KegPrimed { .. } => primed += 1,
                SiegeEvent::Explosion { keg, radius, .. } => {
                    assert!(keg);
                    assert_eq!(radius, KEG_BLAST.radius);
                    explosion_ticks.push(tick);
                }
                SiegeEvent::ScorePopup { pts, tag, .. } => chain_popups.push((pts, tag)),
                _ => {}
            }
        }
    }
    assert_eq!(primed, 2, "both kegs should prime sequentially");
    assert_eq!(explosion_ticks.len(), 2, "both kegs should detonate");
    assert!(
        explosion_ticks[1] > explosion_ticks[0] + 6,
        "second keg should detonate after a fuse delay, ticks={explosion_ticks:?}"
    );
    assert_eq!(chain_popups, vec![(crate::scoring::KEG_CHAIN_BONUS, "CHAIN x2")]);
    assert_eq!(sim.shot_summary().kegs, 2);
    assert_eq!(sim.stats.best_keg_chain, 2);
    let keg_pts = BlockMaterial::OrnamentKeg.props().break_score;
    assert_eq!(sim.score, 2 * keg_pts + crate::scoring::KEG_CHAIN_BONUS);
}

#[test]
fn kegs_are_tamed_smaller_radius_than_the_bomb_and_far_kegs_do_not_chain() {
    const { assert!(KEG_BLAST.radius < BOMB_BLAST.radius && KEG_BLAST.radius <= 2.6) };
    let mut sim = empty_sim(11);
    let k0 = add_block(&mut sim, 0.0, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    let k1 = add_block(&mut sim, 3.6, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    sim.damage_block(k0, 1000.0, DamageSource::BlockImpact);
    run(&mut sim, 120);
    assert!(sim.blocks[k0].destroyed);
    assert!(
        !sim.blocks[k1].destroyed,
        "a keg 3.6 m away used to chain (old radius 3.95)"
    );
}

#[test]
fn falling_fruitcake_stone_crushes_brittle_ice_below() {
    let mut sim = empty_sim(12);
    let ice = add_block(&mut sim, 0.0, 0.0, 0.55, 0.8, BlockMaterial::Ice);
    let stone = add_block(&mut sim, 0.0, 3.0, 1.2, 0.8, BlockMaterial::FruitcakeStone);
    sim.wake_all();
    run(&mut sim, 180);
    assert!(
        sim.blocks[ice].destroyed,
        "falling heavy FruitcakeStone should crush/shatter the Ice block below, hp={:.1}",
        sim.blocks[ice].hp
    );
    assert!(
        !sim.blocks[stone].destroyed,
        "heavy FruitcakeStone should survive crushing Ice"
    );
}

#[test]
fn marshmallow_bounces_snowball_backwards_for_bank_shots_but_not_the_icicle() {
    let rebound = |ammo: AmmoKind| {
        let mut sim = empty_sim(13);
        let i = add_block(&mut sim, 0.0, 0.0, 0.8, 2.4, BlockMaterial::Marshmallow);
        sim.blocks[i].mass = 50.0;
        sim.blocks[i].inv_mass = 1.0 / 50.0;
        sim.blocks[i].inv_inertia = 0.01;
        sim.blocks[i].hp = 1.0e6; // isolate the bounce from the damage model
        inject(&mut sim, ammo, Vec2::new(-1.0, 1.2), Vec2::new(10.0, 0.0));
        run(&mut sim, 24);
        sim.projectiles[0].vel.x
    };
    let vx = rebound(AmmoKind::Snowball);
    assert!(
        vx < -4.0,
        "snowball should rebound sharply off marshmallow wall, got vx={vx:.2}"
    );
    let vx_icicle = rebound(AmmoKind::Icicle);
    assert!(
        vx_icicle > -1.5,
        "icicle must not trampoline off marshmallow, got vx={vx_icicle:.2}"
    );
}

#[test]
fn real_siege_bomb_demolishes_part_of_gingerbread_gate_and_triggers_the_keg() {
    let mut sim = SiegeSim::new(77);
    sim.load_fort(FortId::GingerbreadGate);
    let bombs_before = sim.ammo_count(AmmoKind::OrnamentBomb);
    assert!(bombs_before >= 1);
    // Aim at the keg bay using the sim's own predictor.
    let mut best = None;
    for a in (10..60).step_by(2) {
        for p in (20..=100).step_by(4) {
            let c = cmd(a as f32, p as f32 / 100.0, AmmoKind::OrnamentBomb);
            if let Some(hit) = sim.predict_flight(c).impact {
                let d = hit.distance(Vec2::new(6.2, 0.5));
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, c));
                }
            }
        }
    }
    let (_, shot) = best.unwrap();
    assert!(sim.fire(shot));
    let events = run_until_resolved(&mut sim);
    let explosions = events
        .iter()
        .filter(|e| matches!(e, SiegeEvent::Explosion { .. }))
        .count();
    assert!(
        explosions >= 2,
        "expected the bomb and the keg to explode, got {explosions}"
    );
    assert!(events.iter().any(|e| matches!(e, SiegeEvent::BlockBroken { .. })));
    assert!(
        sim.remaining_elves() < sim.elves.len(),
        "expected at least one elf knocked out"
    );
    assert_eq!(sim.ammo_count(AmmoKind::OrnamentBomb), bombs_before - 1);
    assert_eq!(sim.stats.bombs_used, 1);
}

#[test]
fn forts_vary_distance_from_catapult_and_all_are_reachable_under_their_worst_wind() {
    let mut min_dist = f32::MAX;
    let mut max_dist = 0.0_f32;
    let mut max_blocks = 0usize;
    for fort in FortId::ALL {
        let mut sim = SiegeSim::new(33);
        sim.load_fort(fort);
        let dist = sim.fort_distance();
        min_dist = min_dist.min(dist);
        max_dist = max_dist.max(dist);
        max_blocks = max_blocks.max(sim.blocks.len());

        // A full-power 44° shot of every kind must carry past the rear wall in the worst headwind.
        let target_x = sim.fort_max_x;
        sim.blocks.clear();
        sim.elves.clear();
        sim.wind_x = fort.def().wind_min;
        for ammo in AmmoKind::ALL {
            let pred = sim.predict_flight(cmd(44.0, 1.0, ammo));
            let reach = pred.impact.map(|p| p.x).unwrap_or(f32::MAX);
            assert!(
                reach >= target_x - 0.5,
                "fort {fort:?} rear wall at x={target_x:.1} unreachable by {ammo:?} under wind {:.2} (reached {reach:.1})",
                sim.wind_x
            );
        }
    }
    // Forts are compact (readable on one screen) but not all at the same range.
    assert!(
        max_dist - min_dist > 3.0,
        "fort distances should vary by >3m, got {min_dist:.1}..{max_dist:.1}"
    );
    assert!(max_dist < 27.0, "furthest fort centre is {max_dist:.1} m away");
    assert!(max_blocks >= 14, "largest fort has only {max_blocks} blocks");
    for fort in FortId::ALL {
        let bp = fort.blueprint();
        let far = bp.blocks.iter().map(|b| b.x + b.w * 0.5).fold(0.0_f32, f32::max);
        assert!(far <= 26.0, "fort {fort:?} extends to x={far:.1}");
    }
}

// ---------------------------------------------------------------------------------------------
// Elves: no more "touched = dead"
// ---------------------------------------------------------------------------------------------

#[test]
fn elf_capsule_headshot_flips_backwards_and_settles_flat_on_snow() {
    let mut sim = empty_sim(21);
    let e = add_elf(&mut sim, ElfKind::Scout, 2.0, 0.0);
    inject(
        &mut sim,
        AmmoKind::Snowball,
        Vec2::new(1.0, ELF_COM_Y + ELF_HEAD_LOCAL_Y),
        Vec2::new(12.0, 0.0),
    );
    let mut min_ang_vel = 0.0_f32;
    for _ in 0..420 {
        sim.step(DT);
        min_ang_vel = min_ang_vel.min(sim.elves[e].ang_vel);
    }
    let elf = &sim.elves[e];
    assert!(elf.knocked, "direct snowball headshot should KO Scout elf");
    assert_eq!(elf.ko_cause, Some(KoCause::Direct));
    assert!(
        min_ang_vel < -4.0,
        "headshot should spin the elf backwards, got {min_ang_vel:.2}"
    );
    assert!(
        elf.pos.y >= ELF_RADIUS - 0.03 && elf.pos.y <= ELF_RADIUS + 0.10,
        "fallen capsule elf should settle flat on the snow (y={:.3})",
        elf.pos.y
    );
    assert_eq!(sim.phase, SiegePhase::Victory, "last elf down = victory");
}

#[test]
fn elf_gentle_wobble_recovers_via_boot_balance() {
    let mut sim = empty_sim(22);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.0, 0.0);
    sim.elves[e].angle = 0.28;
    sim.elves[e].ang_vel = 0.4;
    sim.elves[e].wake();
    run(&mut sim, 240);
    assert!(
        !sim.elves[e].knocked && sim.elves[e].angle.abs() < 0.08,
        "mildly tilted elf should recover upright via boot balance, got angle={:.3}",
        sim.elves[e].angle
    );
}

#[test]
fn gentle_nudge_from_a_slow_projectile_does_not_ko_or_even_hurt() {
    // B4: a snowball drifting into an elf at 0.3-1.2 m/s used to KO it (damage floor 18, impulse
    // floor 4.5, applied every micro-step).
    for speed in [0.3_f32, 0.8, 1.2] {
        let mut sim = empty_sim(23);
        let e = add_elf(&mut sim, ElfKind::Scout, 2.0, 0.0);
        let r = AmmoKind::Snowball.spec().radius;
        inject(
            &mut sim,
            AmmoKind::Snowball,
            Vec2::new(2.0 - r - ELF_RADIUS - 0.05, r),
            Vec2::new(speed, 0.0),
        );
        run(&mut sim, 360);
        let elf = &sim.elves[e];
        assert!(!elf.knocked, "a {speed} m/s nudge must not KO");
        assert_eq!(elf.hp, elf.max_hp, "a {speed} m/s nudge must not hurt");
        assert!(elf.pos.distance(elf.home_pos) < 1.0, "a nudge must not hurl the elf");
    }
}

#[test]
fn projectile_damage_scales_with_speed_and_applies_once_per_contact() {
    let hp_after = |speed: f32| {
        let mut sim = empty_sim(24);
        let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 2.0, 0.0);
        sim.elves[e].helmet_intact = false;
        sim.elves[e].hp = 1000.0;
        sim.elves[e].max_hp = 1000.0;
        inject(
            &mut sim,
            AmmoKind::Snowball,
            Vec2::new(1.2, 0.47),
            Vec2::new(speed, 0.4),
        );
        run(&mut sim, 60);
        1000.0 - sim.elves[e].hp
    };
    let slow = hp_after(4.0);
    let fast = hp_after(16.0);
    assert!(
        slow > 0.0 && fast > slow * 3.0,
        "damage should scale with speed: {slow:.1} vs {fast:.1}"
    );
    let per_mps = AmmoKind::Snowball.spec().elf_dmg_per_mps;
    assert!(
        fast < 16.0 * per_mps * 1.6,
        "one contact must apply damage once, got {fast:.1} for a 16 m/s hit"
    );
}

#[test]
fn captain_helmet_matters_against_a_real_projectile_contact() {
    // B4: the helmet used to be irrelevant against projectiles. Same body shot, same speed:
    // a Scout is knocked out, a Captain loses the helmet and stays in the fight.
    let shoot = |kind: ElfKind| {
        let mut sim = empty_sim(25);
        let e = add_elf(&mut sim, kind, 2.0, 0.0);
        // A second elf far away keeps the level from ending.
        add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
        inject(&mut sim, AmmoKind::Snowball, Vec2::new(1.2, 0.47), Vec2::new(13.0, 0.4));
        let mut popped = false;
        for _ in 0..600 {
            sim.step(DT);
            popped |= sim
                .drain_events()
                .iter()
                .any(|ev| matches!(ev, SiegeEvent::HelmetPopped { .. }));
        }
        (sim.elves[e].clone(), popped)
    };
    let (scout, _) = shoot(ElfKind::Scout);
    assert!(scout.knocked, "a 13 m/s snowball to the body KOs a Scout");
    let (captain, popped) = shoot(ElfKind::ArmoredCaptain);
    assert!(popped && !captain.helmet_intact, "the helmet should pop");
    assert!(
        !captain.knocked,
        "the helmet should save the Captain from the first snowball"
    );
    assert!(captain.hp > 0.0 && captain.hp < captain.max_hp + 0.01);
    assert!(
        captain.angle.abs() < 0.3,
        "the surviving Captain should be back on his feet, angle {:.2}",
        captain.angle
    );
}

#[test]
fn armored_captain_helmet_absorbs_first_moderate_hit_via_damage_elf() {
    let mut sim = SiegeSim::new(5);
    sim.load_fort(FortId::CandyCitadel);
    sim.drain_events();
    let cap = sim
        .elves
        .iter()
        .position(|e| e.kind == ElfKind::ArmoredCaptain)
        .expect("CandyCitadel should have an ArmoredCaptain");
    assert!(sim.elves[cap].helmet_intact);

    // Tiny hits neither pop the helmet nor are absorbed.
    assert!(!sim.damage_elf(cap, 3.0, DamageSource::Projectile(AmmoKind::Snowball)));
    assert!(sim.elves[cap].helmet_intact);
    assert_eq!(sim.elves[cap].hp, CAPTAIN_HP - 3.0);

    // First moderate hit pops helmet without instant KO.
    assert!(!sim.damage_elf(cap, 18.0, DamageSource::Projectile(AmmoKind::Snowball)));
    assert!(!sim.elves[cap].helmet_intact && !sim.elves[cap].knocked);
    assert_eq!(sim.elves[cap].hp, CAPTAIN_HP - 3.0, "an 18 dmg hit is fully absorbed");
    let events = sim.drain_events();
    assert!(events.iter().any(|e| matches!(e, SiegeEvent::HelmetPopped { .. })));

    // Follow-up heavy hit knocks the unhelmeted captain out.
    assert!(sim.damage_elf(cap, 50.0, DamageSource::Projectile(AmmoKind::Snowball)));
    assert!(sim.elves[cap].knocked);

    // The helmet does not help against crushing or falls.
    let cap2 = sim
        .elves
        .iter()
        .position(|e| e.kind == ElfKind::ArmoredCaptain && !e.knocked)
        .unwrap();
    assert!(sim.damage_elf(cap2, 60.0, DamageSource::Fall));
    assert!(sim.elves[cap2].helmet_intact, "falls bypass (and keep) the helmet");
}

#[test]
fn damage_cooldowns_are_per_source() {
    let mut sim = empty_sim(26);
    let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 0.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.elves[e].helmet_intact = false;
    sim.damage_elf(e, 5.0, DamageSource::Fall);
    sim.damage_elf(e, 5.0, DamageSource::Fall); // inside the Fall cooldown: ignored
    assert_eq!(sim.elves[e].hp, CAPTAIN_HP - 5.0);
    sim.damage_elf(e, 5.0, DamageSource::BlockImpact); // other source: applies
    assert_eq!(sim.elves[e].hp, CAPTAIN_HP - 10.0);
    run(&mut sim, (DamageSource::Fall.elf_cooldown() / DT) as usize + 2);
    sim.damage_elf(e, 5.0, DamageSource::Fall);
    assert_eq!(sim.elves[e].hp, CAPTAIN_HP - 15.0);
}

#[test]
fn flung_elf_takes_fall_damage_once_on_landing_scaled_by_impact_speed() {
    // B5: any elf faster than 6.2 m/s used to take 28 damage per substep and die mid-air.
    let mut sim = empty_sim(27);
    let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 0.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.elves[e].hp = 1000.0;
    sim.elves[e].max_hp = 1000.0;
    sim.elves[e].wake();
    sim.elves[e].vel = Vec2::new(7.5, 6.0);
    sim.elves[e].grounded = false;
    let mut airborne_dmg = 0.0;
    let mut landed = false;
    for _ in 0..600 {
        sim.step(DT);
        let el = &sim.elves[e];
        if !landed && el.pos.y > 0.6 {
            airborne_dmg = 1000.0 - el.hp;
        }
        if el.pos.y < 0.45 && el.vel.y.abs() < 3.0 {
            landed = true;
        }
    }
    assert_eq!(airborne_dmg, 0.0, "no damage while flying");
    let low = 1000.0 - sim.elves[e].hp;
    assert!(low > 5.0 && low < 80.0, "one landing's worth of damage, got {low:.1}");

    // A much harder landing hurts more; a hop hurts not at all.
    let landing_dmg = |vy: f32| {
        let mut sim = empty_sim(27);
        let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 0.0, 0.0);
        add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
        sim.elves[e].hp = 1000.0;
        sim.elves[e].wake();
        sim.elves[e].pos.y = 0.5;
        sim.elves[e].vel = Vec2::new(0.0, -vy);
        sim.elves[e].grounded = false;
        run(&mut sim, 300);
        1000.0 - sim.elves[e].hp
    };
    assert_eq!(landing_dmg(1.0), 0.0, "a small hop is free");
    assert!(landing_dmg(12.0) > landing_dmg(7.0) + 20.0);
    assert!(landing_dmg(7.0) > 10.0);
}

#[test]
fn long_fall_knocks_out_a_scout_as_an_indirect_ko() {
    let mut sim = empty_sim(28);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.0, 4.5);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.elves[e].wake();
    sim.elves[e].grounded = false;
    let mut events = Vec::new();
    for _ in 0..360 {
        sim.step(DT);
        events.extend(sim.drain_events());
    }
    assert!(sim.elves[e].knocked);
    assert_eq!(sim.elves[e].ko_cause, Some(KoCause::Fall));
    let pts = events.iter().find_map(|ev| match ev {
        SiegeEvent::ScorePopup { pts, tag, .. } => Some((*pts, *tag)),
        _ => None,
    });
    assert_eq!(pts, Some((500 + crate::scoring::INDIRECT_KO_BONUS, "WIPEOUT!")));
    assert_eq!(sim.shot_summary().indirect_kos, 1);
}

#[test]
fn knocked_down_is_out_except_for_one_helmet_save() {
    // "Knocked down = out": a scout shoved flat (no damage at all) is knocked out; a captain
    // loses his helmet instead, clambers back up, and is out the second time.
    let shove = |sim: &mut SiegeSim, e: usize| {
        sim.elves[e].wake();
        sim.elves[e].ang_vel = -7.0; // hard enough to topple, with no damage
        sim.elves[e].vel = Vec2::new(1.5, 0.0);
    };
    let mut sim = empty_sim(29);
    let scout = add_elf(&mut sim, ElfKind::Scout, 0.0, 0.0);
    let cap = add_elf(&mut sim, ElfKind::ArmoredCaptain, 6.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0); // keeps the level going
    shove(&mut sim, scout);
    shove(&mut sim, cap);
    let mut events = Vec::new();
    for _ in 0..(5.0 / DT) as usize {
        sim.step(DT);
        events.extend(sim.drain_events());
    }
    assert!(sim.elves[scout].knocked, "a floored scout is out");
    assert_eq!(sim.elves[scout].hp_frac(), 0.0);
    let c = &sim.elves[cap];
    assert!(!c.knocked && !c.helmet_intact, "the helmet buys one reprieve");
    assert!(
        c.angle.abs() < 0.15 && (c.pos.y - ELF_COM_Y).abs() < 0.05,
        "the captain is back on his feet (angle {:.2}, y {:.3})",
        c.angle,
        c.pos.y
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, SiegeEvent::HelmetPopped { elf_id, .. } if *elf_id == cap))
            .count(),
        1
    );
    shove(&mut sim, cap);
    run(&mut sim, (4.0 / DT) as usize);
    assert!(sim.elves[cap].knocked, "floored again without a helmet: out");
}

#[test]
fn elf_that_rides_a_collapse_down_from_its_perch_is_out() {
    // An elf on a 3 m pillar that is whisked away lands on its feet?  Still out: it fell.
    let mut sim = empty_sim(291);
    let pillar = add_block(&mut sim, 0.0, 0.0, 1.0, 1.6, BlockMaterial::Gingerbread);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.0, 1.6);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    // Lower the elf gently: the pillar sinks away under it far slower than any fall damage.
    sim.blocks[pillar].destroyed = true;
    sim.elves[e].wake();
    let mut max_speed = 0.0_f32;
    for _ in 0..(4.0 / DT) as usize {
        // Cap the fall speed so that landing damage alone could never explain the KO.
        if sim.elves[e].vel.y < -3.0 {
            sim.elves[e].vel.y = -3.0;
        }
        sim.step(DT);
        max_speed = max_speed.max(sim.elves[e].vel.length());
    }
    assert!(max_speed < SAFE_LANDING_SPEED);
    assert!(sim.elves[e].knocked, "1.6 m below its perch: out");
    assert_eq!(sim.elves[e].ko_cause, Some(KoCause::Fall));

    // A small step down is fine.
    let mut sim = empty_sim(292);
    let step = add_block(&mut sim, 0.0, 0.0, 1.0, 0.6, BlockMaterial::Gingerbread);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.0, 0.6);
    sim.blocks[step].destroyed = true;
    sim.elves[e].wake();
    run(&mut sim, (4.0 / DT) as usize);
    assert!(!sim.elves[e].knocked, "a 0.6 m hop down is survivable");
}

#[test]
fn elf_pinned_under_a_heavy_slab_is_crushed() {
    let mut sim = empty_sim(30);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    let slab = add_block(&mut sim, 0.0, 0.9, 1.6, 0.6, BlockMaterial::FruitcakeStone);
    sim.blocks[slab].wake();
    run(&mut sim, 480);
    assert!(sim.elves[e].knocked, "a stone slab landing on an elf should KO it");
    assert!(
        matches!(sim.elves[e].ko_cause, Some(KoCause::Crushed | KoCause::Clobbered)),
        "cause {:?}",
        sim.elves[e].ko_cause
    );
    assert_eq!(sim.shot_summary().indirect_kos, 1);
}

// ---------------------------------------------------------------------------------------------
// Sleeping bodies (B2)
// ---------------------------------------------------------------------------------------------

#[test]
fn falling_block_collides_with_a_sleeping_elf_instead_of_passing_through() {
    let mut sim = empty_sim(31);
    let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 0.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.elves[e].hp = 1.0e6; // keep it alive: this is about contact, not damage
    assert!(!sim.elves[e].awake);
    let b = add_block(&mut sim, 0.0, 2.0, 0.5, 0.5, BlockMaterial::Gingerbread);
    sim.blocks[b].wake();
    let mut woke = false;
    let mut min_gap = f32::MAX;
    for _ in 0..200 {
        sim.step(DT);
        woke |= sim.elves[e].awake;
        // While the block is still above the elf's hips it must not sink into the capsule.
        let blk = &sim.blocks[b];
        if (blk.pos.x - sim.elves[e].pos.x).abs() < 0.2 {
            let (_, head) = sim.elves[e].capsule_endpoints();
            min_gap = min_gap.min((blk.pos.y - blk.half.y) - (head.y + ELF_RADIUS));
        }
    }
    assert!(woke, "the sleeping elf must wake when a block lands on it");
    assert!(min_gap > -0.12, "block sank {:.3} m into a sleeping elf", -min_gap);
    assert!(sim.elves[e].hp < 1.0e6, "the elf should have felt the block");
}

#[test]
fn sleepers_do_not_float_when_their_supporter_slides_away() {
    // A sleeping block and a sleeping elf sit on a sleeping ice slab. The slab is yanked away
    // sideways: the contact's normal velocity is zero, which used to leave both floating.
    let mut sim = empty_sim(32);
    let slab = add_block(&mut sim, 0.0, 0.0, 2.0, 0.5, BlockMaterial::Ice);
    let rider = add_block(&mut sim, -0.5, 0.5, 0.5, 0.5, BlockMaterial::Gingerbread);
    let e = add_elf(&mut sim, ElfKind::ArmoredCaptain, 0.5, 0.5);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.elves[e].hp = 1.0e6;
    run(&mut sim, 30);
    assert!(
        !sim.blocks[rider].awake && !sim.elves[e].awake,
        "everything starts asleep"
    );

    sim.blocks[slab].wake();
    sim.blocks[slab].vel = Vec2::new(9.0, 0.0);
    run(&mut sim, 360);
    assert!(sim.blocks[slab].pos.x > 2.5, "the slab should have slid away");
    let rider_bottom = sim.blocks[rider].pos.y - sim.blocks[rider].half.y.min(sim.blocks[rider].half.x);
    assert!(
        rider_bottom < 0.12 || (sim.blocks[rider].pos.x - sim.blocks[slab].pos.x).abs() < 1.2,
        "rider block left floating at y={:.2}",
        sim.blocks[rider].pos.y
    );
    let elf = &sim.elves[e];
    let on_slab = (elf.pos.x - sim.blocks[slab].pos.x).abs() < 1.1;
    assert!(
        on_slab || elf.pos.y < ELF_COM_Y + 0.08,
        "elf left floating at y={:.2} (slab at x={:.2})",
        elf.pos.y,
        sim.blocks[slab].pos.x
    );
}

// ---------------------------------------------------------------------------------------------
// Solver & blast correctness (B6, B9, B10)
// ---------------------------------------------------------------------------------------------

#[test]
fn block_restitution_actually_bounces() {
    // B6: the bounce bias was only applied on the first solver iteration and then cancelled.
    let bounce_height = |m: BlockMaterial| {
        let mut sim = empty_sim(40);
        let i = add_block(&mut sim, 0.0, 1.5, 0.8, 0.8, m);
        sim.blocks[i].hp = 1.0e6;
        sim.blocks[i].wake();
        let mut hit = false;
        let mut peak = 0.0_f32;
        for _ in 0..240 {
            sim.step(DT);
            let bottom = sim.blocks[i].pos.y - 0.4;
            if bottom < 0.01 {
                hit = true;
            }
            if hit {
                peak = peak.max(bottom);
            }
        }
        peak
    };
    let marsh = bounce_height(BlockMaterial::Marshmallow); // e = 0.80
    let stone = bounce_height(BlockMaterial::FruitcakeStone); // e = 0.05
    // Ideal rebound height is e^2 * h = 0.64 * 1.5 = 0.96 m for marshmallow.
    assert!(
        marsh > 0.55 && marsh < 1.1,
        "marshmallow block should bounce ~0.9 m, got {marsh:.3}"
    );
    assert!(stone < 0.05, "fruitcake stone should thud, got {stone:.3}");
}

#[test]
fn blast_velocity_is_capped_for_light_blocks_and_uses_closest_point_distance() {
    // B9: a 0.45 kg marshmallow next to a blast used to leave at 46 m/s.
    let mut sim = empty_sim(41);
    let light = add_block(&mut sim, 0.6, 0.0, 0.5, 0.5, BlockMaterial::Marshmallow);
    sim.blocks[light].hp = 1.0e6;
    // A long beam whose centre is outside the blast radius but whose end is right next to it.
    let beam = add_block(&mut sim, -4.6, 0.0, 8.0, 0.4, BlockMaterial::CandyBeam);
    let beam_hp = sim.blocks[beam].hp;
    assert!(sim.blocks[beam].pos.distance(Vec2::new(0.0, 0.3)) > BOMB_BLAST.radius);
    sim.pending_blasts.push(PendingBlast {
        pos: Vec2::new(0.0, 0.3),
        spec: BOMB_BLAST,
        keg: false,
    });
    sim.step(DT);
    let v = sim.blocks[light].vel.length();
    assert!(
        v > 3.0 && v <= MAX_BLAST_DV + 0.6,
        "light block blast speed {v:.1} must be capped"
    );
    assert!(
        sim.blocks[beam].hp < beam_hp,
        "the blast must reach the near end of a long beam"
    );

    // Elves are capped too.
    let mut sim = empty_sim(41);
    let e = add_elf(&mut sim, ElfKind::Scout, 0.3, 0.0);
    sim.pending_blasts.push(PendingBlast {
        pos: Vec2::new(0.0, 0.3),
        spec: BlastSpec {
            force: 500.0,
            ..BOMB_BLAST
        },
        keg: false,
    });
    sim.step(DT);
    assert!(sim.elves[e].vel.length() <= MAX_BLAST_DV_ELF + 0.6);
}

#[test]
fn ground_rolling_friction_is_time_based_not_per_microstep() {
    // B10: `vel.x *= 0.965` ran once per micro-step, so a faster ball (more micro-steps) decayed
    // faster per second. Now the decay rate over a fixed time is the same regardless of speed.
    let ratio_after = |v0: f32| {
        let mut sim = empty_sim(42);
        let r = AmmoKind::Snowball.spec().radius;
        inject(&mut sim, AmmoKind::Snowball, Vec2::new(0.0, r), Vec2::new(v0, 0.0));
        sim.wind_x = 0.0;
        run(&mut sim, 12);
        sim.projectiles[0].vel.x / v0
    };
    let slow = ratio_after(2.0);
    let fast = ratio_after(20.0);
    assert!(slow < 0.95, "rolling should slow the ball, ratio {slow:.3}");
    assert!(
        (slow - fast).abs() < 0.02,
        "decay must not depend on micro-step count: {slow:.3} vs {fast:.3}"
    );
}

// ---------------------------------------------------------------------------------------------
// Static terrain
// ---------------------------------------------------------------------------------------------

#[test]
fn bedrock_is_static_indestructible_and_supports_things() {
    let mut sim = empty_sim(50);
    // A floating ledge: it must not fall.
    let ledge = add_block(&mut sim, 5.0, 2.0, 3.0, 0.5, BlockMaterial::Bedrock);
    let crate_ = add_block(&mut sim, 5.0, 3.5, 0.6, 0.6, BlockMaterial::Gingerbread);
    sim.blocks[crate_].hp = 1.0e6; // this test is about the terrain, not the crate
    let e = add_elf(&mut sim, ElfKind::Scout, 4.2, 2.5);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    let ledge_pos = sim.blocks[ledge].pos;
    assert!(sim.blocks[ledge].is_static() && sim.blocks[ledge].inv_mass == 0.0);

    sim.wake_all();
    assert!(!sim.blocks[ledge].awake, "static terrain is never woken");
    // Bomb it, shoot it with an icicle, damage it directly.
    sim.pending_blasts.push(PendingBlast {
        pos: Vec2::new(5.0, 1.6),
        spec: BOMB_BLAST,
        keg: false,
    });
    assert!(!sim.damage_block(ledge, 1.0e9, DamageSource::Blast { keg: false }));
    inject(&mut sim, AmmoKind::Icicle, Vec2::new(2.0, 2.25), Vec2::new(22.0, 0.0));
    run(&mut sim, 600);

    let l = &sim.blocks[ledge];
    assert!(!l.destroyed && !l.awake && l.hp == l.max_hp);
    assert_eq!(l.pos, ledge_pos, "bedrock never moves");
    assert_eq!((l.vel, l.angle, l.ang_vel), (Vec2::ZERO, 0.0, 0.0));
    // The crate dropped onto the ledge and rests on top of it (not through it).
    let c = &sim.blocks[crate_];
    assert!(!c.destroyed);
    if (c.pos.x - 5.0).abs() < 1.5 {
        assert!(c.pos.y > 2.5, "crate fell through bedrock: y={:.2}", c.pos.y);
    }
    // The elf standing on it was supported until the blast threw it around; never below ground.
    assert!(sim.elves[e].pos.y > 0.0);
    // The icicle stopped at the ledge instead of piercing it.
    assert!(sim.projectiles.is_empty() || sim.projectiles[0].pos.x < 6.6);
}

#[test]
fn bedrock_is_excluded_from_fort_bounds() {
    use crate::forts::{ElfSpawn, FortBlueprint};
    let bp = FortBlueprint {
        blocks: vec![
            BlockSpec::new(-5.0, 1.0, 30.0, 2.0, BlockMaterial::Bedrock),
            BlockSpec::new(6.0, 2.5, 1.0, 1.0, BlockMaterial::Ice),
        ],
        elves: vec![ElfSpawn {
            x: 6.0,
            y: 3.0,
            name: "A",
            archetype: 0,
            kind: ElfKind::Scout,
        }],
    };
    let (min_x, max_x, max_y) = bp.bounds();
    assert!((min_x - 5.5).abs() < 1e-4 && (max_x - 6.5).abs() < 1e-4 && (max_y - 4.0).abs() < 1e-4);
}

// ---------------------------------------------------------------------------------------------
// Wind, aiming, preview, flight path, reproducibility
// ---------------------------------------------------------------------------------------------

#[test]
fn reset_is_fully_reproducible() {
    // B7: load_fort did not reset `elapsed` (gust phase) nor reseed the rng.
    let play = |sim: &mut SiegeSim| {
        sim.load_fort(FortId::KrampusKeep);
        let winds = [sim.current_wind_x()];
        assert!(sim.fire(cmd(41.0, 0.93, AmmoKind::Snowball)));
        run_until_resolved(sim);
        let blocks: Vec<(Vec2, f32, bool)> = sim.blocks.iter().map(|b| (b.pos, b.angle, b.destroyed)).collect();
        let elves: Vec<(Vec2, bool)> = sim.elves.iter().map(|e| (e.pos, e.knocked)).collect();
        (
            winds,
            blocks,
            elves,
            sim.score,
            sim.last_flight_path.clone(),
            sim.current_wind_x(),
        )
    };
    let mut sim = SiegeSim::new(2026);
    // Dirty the state first: idle for a while on another fort, fire something.
    sim.load_fort(FortId::CandyCitadel);
    run(&mut sim, 500);
    sim.fire(cmd(30.0, 0.8, AmmoKind::OrnamentBomb));
    run(&mut sim, 333);
    let first = play(&mut sim);
    run(&mut sim, 777);
    let second = play(&mut sim);
    assert_eq!(
        first, second,
        "same fort + same inputs must replay identically after a reset"
    );

    let mut fresh = SiegeSim::new(2026);
    let third = play(&mut fresh);
    assert_eq!(first, third, "a fresh sim with the same seed must match too");
}

#[test]
fn wind_is_latched_per_shot_constant_in_flight_and_within_the_fort_range() {
    for fort in FortId::ALL {
        let def = fort.def();
        let mut sim = SiegeSim::new(99);
        sim.load_fort(fort);
        let mut winds = Vec::new();
        for shot in 0..3 {
            let w = sim.current_wind_x();
            assert!(
                w >= def.wind_min - 1e-6 && w <= def.wind_max + 1e-6,
                "{fort:?} wind {w} outside [{}, {}]",
                def.wind_min,
                def.wind_max
            );
            assert_eq!(w, SiegeSim::wind_for_shot(99, fort, shot));
            // Idling while aiming never changes it (no gust sine).
            run(&mut sim, 240);
            assert_eq!(sim.current_wind_x(), w);
            winds.push(w);
            let ammo = sim.ammo_left.first_available().unwrap();
            assert!(sim.fire(cmd(50.0, 0.3, ammo)));
            let mut resolved = false;
            for _ in 0..(40.0 / DT) as usize {
                sim.step(DT);
                if matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
                    assert_eq!(sim.current_wind_x(), w, "wind changed mid-shot");
                } else {
                    resolved = true;
                    break;
                }
            }
            assert!(resolved);
            if sim.phase != SiegePhase::Aiming {
                break;
            }
        }
        if winds.len() >= 2 {
            let varied = winds.windows(2).any(|w| w[0] != w[1]);
            assert_eq!(
                varied,
                def.wind_per_shot && def.wind_max - def.wind_min > 0.1,
                "{fort:?} wind_per_shot {} but winds {winds:?}",
                def.wind_per_shot
            );
        }
    }
    // Calm fort is exactly calm.
    assert_eq!(SiegeSim::new(1).current_wind_x(), 0.0);
}

#[test]
fn wind_changed_event_announces_each_new_latch() {
    let mut sim = SiegeSim::new(5);
    sim.load_fort(FortId::GlacialFortress);
    sim.drain_events();
    assert!(sim.fire(cmd(70.0, 0.1, AmmoKind::Snowball)));
    let events = run_until_resolved(&mut sim);
    assert_eq!(sim.phase, SiegePhase::Aiming);
    let latched: Vec<f32> = events
        .iter()
        .filter_map(|e| match e {
            SiegeEvent::WindChanged { wind_x } => Some(*wind_x),
            _ => None,
        })
        .collect();
    assert_eq!(latched, vec![sim.current_wind_x()]);
}

#[test]
fn headwind_shortens_and_tailwind_lengthens_identical_shots() {
    let land = |wind: f32| {
        let mut sim = empty_sim(1);
        sim.fort_max_x = 40.0;
        sim.wind_x = wind;
        sim.predict_flight(cmd(42.0, 0.65, AmmoKind::Snowball))
            .impact
            .unwrap()
            .x
    };
    assert!(land(-1.0) < land(0.0) - 0.8);
    assert!(land(1.0) > land(0.0) + 0.8);
    // The heavy icicle is less wind-sensitive than the snowball.
    let land_icicle = |wind: f32| {
        let mut sim = empty_sim(1);
        sim.fort_max_x = 40.0;
        sim.wind_x = wind;
        sim.predict_flight(cmd(42.0, 0.65, AmmoKind::Icicle)).impact.unwrap().x
    };
    assert!((land_icicle(-1.0) - land_icicle(0.0)).abs() < (land(-1.0) - land(0.0)).abs());
}

#[test]
fn preview_matches_real_flight_within_30cm_under_wind_for_every_ammo() {
    // B8: the preview ignored wind (2-4.4 m landing error). Now it shares the integrator.
    for fort in [FortId::CandyCitadel, FortId::GlacialFortress, FortId::KrampusKeep] {
        for ammo in AmmoKind::ALL {
            for (angle, power) in [(28.0, 0.9), (45.0, 0.75), (62.0, 1.0)] {
                let mut sim = SiegeSim::new(404);
                sim.load_fort(fort);
                sim.ammo_left = Loadout::new(9, 9, 9, 9);
                assert!(sim.current_wind_x().abs() > 0.4, "test needs real wind");
                let c = cmd(angle, power, ammo);
                let pred = sim.predict_flight(c);
                assert!(sim.fire(c));
                for _ in 0..(12.0 / DT) as usize {
                    sim.step(DT);
                    if sim.first_impact_pos.is_some() {
                        break;
                    }
                }
                let ctx = format!("{fort:?} {ammo:?} {angle}°/{power}");
                // 1. The landing / first-impact point.
                match (pred.impact, sim.first_impact_pos) {
                    (Some(p), Some(real)) => assert!(
                        p.distance(real) < 0.30,
                        "{ctx}: predicted impact {p:?} vs real {real:?} ({:.2} m)",
                        p.distance(real)
                    ),
                    (None, None) => {}
                    other => panic!("{ctx}: prediction and flight disagree: {other:?}"),
                }
                // 2. Every sampled point along the way (same sampling clock on both sides).
                let flown = &sim.last_flight_path;
                let n = flown.len().min(pred.points.len() - 1);
                assert!(n >= 10, "{ctx}: path too short ({n})");
                for i in 0..n {
                    let d = flown[i].distance(pred.points[i]);
                    assert!(d < 0.30, "{ctx}: path point {i} diverged by {d:.2} m");
                }
            }
        }
    }
}

#[test]
fn preview_covers_the_whole_arc_on_fort_one_and_a_fraction_later() {
    let c = cmd(42.0, 0.6, AmmoKind::Snowball);
    let mut sim = SiegeSim::new(8);
    let pred = sim.predict_flight(c);
    assert_eq!(
        sim.preview_path(c),
        pred.points,
        "fort 1 shows the full arc incl. the impact point"
    );
    assert_eq!(pred.points.last().copied(), pred.impact);
    assert!((pred.flight_time - (pred.points.len() - 1) as f32 * PATH_SAMPLE_DT).abs() < 2.0 * PATH_SAMPLE_DT);

    for def in FORTS.iter().skip(1) {
        sim.load_fort(def.id);
        let pred = sim.predict_flight(c);
        let shown = sim.preview_path(c);
        let frac = shown.len() as f32 / pred.points.len() as f32;
        assert!(
            (frac - def.preview_fraction).abs() < 0.05,
            "{:?}: preview shows {frac:.2} of the flight, wanted {}",
            def.id,
            def.preview_fraction
        );
        assert!((0.7..0.9).contains(&frac), "later forts show most, not all, of the arc");
        assert_eq!(shown[..], pred.points[..shown.len()], "the shown part is the true path");
    }
}

#[test]
fn predicted_range_grows_with_power() {
    let mut sim = empty_sim(1);
    sim.fort_max_x = 40.0;
    let span = |p: f32| {
        let pred = sim.predict_flight(cmd(38.0, p, AmmoKind::Snowball));
        pred.impact.unwrap().x - LAUNCH_ORIGIN.x
    };
    assert!(span(0.96) > span(0.22) * 1.8, "{} vs {}", span(0.96), span(0.22));
    // Playtest: power was compressed into a sliver of the bar. Range is now (drag aside) linear
    // in power: every tenth of the bar moves the landing point by about the same distance, from
    // just short of the nearest fort to beyond the farthest.
    let steps: Vec<f32> = (0..10)
        .map(|i| span((i + 1) as f32 / 10.0) - span(i as f32 / 10.0))
        .collect();
    let (lo, hi) = steps
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
    assert!(lo > 1.8 && hi < 3.6, "uneven power steps: {steps:?}");
    assert!(hi / lo < 1.35, "uneven power steps: {steps:?}");
    let far = FORTS.iter().map(|d| d.id.blueprint().bounds().1).fold(0.0, f32::max);
    let near = FORTS.iter().map(|d| d.id.blueprint().bounds().0).fold(99.0, f32::min);
    let land = |p: f32| span(p) + LAUNCH_ORIGIN.x;
    assert!(land(0.0) < near && land(0.0) > near - 6.0, "0% lands at {}", land(0.0));
    assert!(
        land(1.0) > far + 2.0,
        "100% lands at {}, farthest fort ends at {far}",
        land(1.0)
    );
}

#[test]
fn last_flight_path_records_the_real_flown_path_and_first_impact() {
    let mut sim = SiegeSim::new(3);
    assert!(sim.last_flight_path.is_empty());
    let c = cmd(40.0, 0.0, AmmoKind::Snowball); // lands short on the snow, then bounces and rolls
    assert!(sim.fire(c));
    assert_eq!(sim.last_flight_path, vec![LAUNCH_ORIGIN]);
    run_until_resolved(&mut sim);
    let path = sim.last_flight_path.clone();
    assert!(path.len() > 30);
    let impact = sim.first_impact_pos.expect("it hit the snow");
    assert!(impact.y < 0.5 && impact.x > LAUNCH_ORIGIN.x + 3.0 && impact.x < sim.fort_min_x);
    // The path passes through the impact point and continues beyond it (the real bounce/roll).
    assert!(path.iter().any(|p| p.distance(impact) < 0.6));
    assert!(
        path.last().unwrap().x > impact.x + 0.2,
        "ghost should include the roll-out"
    );
    assert!(
        path.windows(2).all(|w| w[0].distance(w[1]) < 1.0),
        "no gaps in the trail"
    );
    // Kept while aiming the next shot, replaced by the next fire.
    assert_eq!(sim.phase, SiegePhase::Aiming);
    assert_eq!(sim.last_flight_path, path);
    assert!(sim.fire(c));
    assert_eq!(sim.last_flight_path, vec![LAUNCH_ORIGIN]);
}

// ---------------------------------------------------------------------------------------------
// Ammo: loadouts and abilities
// ---------------------------------------------------------------------------------------------

#[test]
fn firing_an_empty_slot_is_refused_with_no_silent_substitution() {
    let mut sim = SiegeSim::new(10);
    sim.load_fort(FortId::GingerbreadGate);
    assert_eq!(sim.ammo_left, FortId::GingerbreadGate.def().loadout);
    assert_eq!(sim.ammo_count(AmmoKind::Icicle), 0);
    let shots = sim.shots_left();
    assert!(!sim.fire(cmd(40.0, 0.5, AmmoKind::Icicle)), "no icicles on fort 1");
    assert_eq!(sim.phase, SiegePhase::Aiming);
    assert_eq!((sim.shots_left(), sim.shots_fired), (shots, 0));
    assert!(sim.projectiles.is_empty());

    assert!(sim.fire(cmd(40.0, 0.2, AmmoKind::OrnamentBomb)));
    assert_eq!(sim.primary_projectile().unwrap().ammo, AmmoKind::OrnamentBomb);
    assert!(!sim.fire(cmd(40.0, 0.2, AmmoKind::Snowball)), "cannot fire mid-flight");
    run_until_resolved(&mut sim);
    assert_eq!(sim.ammo_count(AmmoKind::OrnamentBomb), 0);
    assert!(
        !sim.fire(cmd(40.0, 0.2, AmmoKind::OrnamentBomb)),
        "bombs are spent: refused"
    );
    assert_eq!(sim.shots_left(), shots - 1);
}

#[test]
fn snowball_ability_is_a_single_speed_boost() {
    let mut sim = empty_sim(60);
    assert!(!sim.trigger_ability(), "nothing in flight");
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(0.0, 6.0), Vec2::new(10.0, 2.0));
    assert!(sim.ability_ready());
    let before = sim.projectiles[0].vel;
    assert!(sim.trigger_ability());
    let after = sim.projectiles[0].vel;
    let Ability::Boost {
        mult,
        min_speed,
        max_speed,
    } = AmmoKind::Snowball.spec().ability
    else {
        panic!("snowball ability should be Boost");
    };
    let want = (before.length() * mult).max(min_speed).min(max_speed);
    assert!((after.length() - want).abs() < 1e-3);
    assert!(after.length() >= 20.0, "a boosted snowball is a fast, flat dart");
    assert!(
        after.normalize().dot(before.normalize()) > 0.9999,
        "boost keeps the heading"
    );
    assert!(!sim.ability_ready());
    assert!(!sim.trigger_ability(), "once per shot");
    assert_eq!(sim.projectiles[0].vel, after);
    assert!(sim.shot_summary().ability_used);
    assert!(sim.drain_events().iter().any(|e| matches!(
        e,
        SiegeEvent::AbilityTriggered {
            ammo: AmmoKind::Snowball,
            ..
        }
    )));
}

#[test]
fn abilities_are_unavailable_after_first_contact() {
    let mut sim = empty_sim(61);
    let r = AmmoKind::Snowball.spec().radius;
    inject(
        &mut sim,
        AmmoKind::Snowball,
        Vec2::new(0.0, r + 0.05),
        Vec2::new(6.0, -3.0),
    );
    run(&mut sim, 10);
    assert!(sim.projectiles[0].impacted);
    assert!(!sim.ability_ready() && !sim.trigger_ability());
}

#[test]
fn splitter_ability_splits_into_three_fanned_fragments() {
    let mut sim = empty_sim(62);
    inject(&mut sim, AmmoKind::Splitter, Vec2::new(0.0, 6.0), Vec2::new(12.0, 0.0));
    assert!(sim.trigger_ability());
    assert_eq!(sim.projectiles.len(), 3);
    let Ability::Split { fan_rad, .. } = AmmoKind::Splitter.spec().ability else {
        panic!();
    };
    let mut headings: Vec<f32> = sim.projectiles.iter().map(|p| p.vel.y.atan2(p.vel.x)).collect();
    // The primary (first) projectile is the middle fragment, flying straight on.
    assert!(headings[0].abs() < 1e-4);
    headings.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!((headings[0] + fan_rad).abs() < 1e-3 && (headings[2] - fan_rad).abs() < 1e-3);
    for p in &sim.projectiles {
        assert!(p.is_fragment && p.active && !p.can_use_ability());
        assert_eq!(p.radius, SPLITTER_FRAGMENT.radius);
        assert!((p.vel.length() - 12.0).abs() < 1e-3);
        assert_eq!(p.ammo, AmmoKind::Splitter);
    }
    assert!(!sim.trigger_ability(), "fragments cannot split again");

    // All three land separately and the shot still resolves.
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    run_until_resolved(&mut sim);
    assert!(sim.projectiles.is_empty());
}

#[test]
fn splitter_fragments_shred_ice_and_exposed_elves_but_not_stone() {
    // Three ice pickets in a column, one per fragment.
    let mut sim = empty_sim(63);
    for (i, y) in [0.0_f32, 1.3, 2.6].into_iter().enumerate() {
        add_block(&mut sim, 6.0, y, 0.4, 1.2, BlockMaterial::Ice);
        sim.blocks[i].inv_mass = 0.0; // hold them in place: one target per fragment
        sim.blocks[i].inv_inertia = 0.0;
    }
    sim.wind_x = 0.0;
    inject(&mut sim, AmmoKind::Splitter, Vec2::new(0.0, 2.2), Vec2::new(18.0, 2.0));
    assert!(sim.trigger_ability());
    run(&mut sim, 120);
    let broken = sim.blocks.iter().take(3).filter(|b| b.destroyed).count();
    assert!(
        broken >= 2,
        "fragments should shatter several ice blocks, broke {broken}"
    );

    // The same volley against stone barely scratches it.
    let mut sim = empty_sim(63);
    let s = add_block(&mut sim, 6.0, 0.0, 0.6, 4.0, BlockMaterial::FruitcakeStone);
    sim.wind_x = 0.0;
    inject(&mut sim, AmmoKind::Splitter, Vec2::new(0.0, 2.2), Vec2::new(18.0, 2.0));
    assert!(sim.trigger_ability());
    run(&mut sim, 120);
    assert!(
        sim.blocks[s].damage_ratio() < 0.1,
        "stone took {:.2}",
        sim.blocks[s].damage_ratio()
    );

    // A fragment still knocks out an exposed Scout.
    let mut sim = empty_sim(63);
    let e = add_elf(&mut sim, ElfKind::Scout, 3.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.wind_x = 0.0;
    inject(
        &mut sim,
        AmmoKind::Splitter,
        Vec2::new(0.0, ELF_COM_Y + 0.1),
        Vec2::new(16.0, 0.6),
    );
    assert!(sim.trigger_ability());
    run(&mut sim, 120);
    assert!(sim.elves[e].knocked, "a fragment at 16 m/s should KO an exposed Scout");
}

#[test]
fn bomb_explodes_on_contact_and_on_tap() {
    // Contact with a block.
    let mut sim = empty_sim(64);
    let wall = add_block(&mut sim, 3.0, 0.0, 0.6, 2.0, BlockMaterial::Marshmallow);
    inject(
        &mut sim,
        AmmoKind::OrnamentBomb,
        Vec2::new(1.0, 1.0),
        Vec2::new(10.0, 0.0),
    );
    let mut explosions = Vec::new();
    for _ in 0..60 {
        sim.step(DT);
        for ev in sim.drain_events() {
            if let SiegeEvent::Explosion { pos, radius, keg } = ev {
                explosions.push((pos, radius, keg));
            }
        }
    }
    assert_eq!(explosions.len(), 1);
    assert!(explosions[0].0.x < 3.0 && explosions[0].0.x > 2.2);
    assert_eq!((explosions[0].1, explosions[0].2), (BOMB_BLAST.radius, false));
    assert!(sim.blocks[wall].destroyed, "blasts roast marshmallow");
    assert!(sim.primary_projectile().is_none());

    // Tap: mid-air detonation exactly where it is.
    let mut sim = empty_sim(64);
    inject(
        &mut sim,
        AmmoKind::OrnamentBomb,
        Vec2::new(0.0, 8.0),
        Vec2::new(5.0, 0.0),
    );
    run(&mut sim, 12);
    let at = sim.projectiles[0].pos;
    assert!(sim.trigger_ability());
    sim.step(DT);
    let ev = sim.drain_events();
    let boom = ev.iter().find_map(|e| match e {
        SiegeEvent::Explosion { pos, .. } => Some(*pos),
        _ => None,
    });
    assert_eq!(boom, Some(at));
    assert_eq!(sim.first_impact_pos, Some(at));
    assert!(!sim.trigger_ability());
}

#[test]
fn bomb_is_never_silently_wasted() {
    // B12: a slow / grazing touchdown used to produce no explosion at all.
    let explosions_for = |pos: Vec2, vel: Vec2| {
        let mut sim = SiegeSim::new(65);
        sim.blocks.clear();
        inject(&mut sim, AmmoKind::OrnamentBomb, pos, vel);
        let mut n = Vec::new();
        for _ in 0..(12.0 / DT) as usize {
            sim.step(DT);
            for ev in sim.drain_events() {
                if let SiegeEvent::Explosion { pos, .. } = ev {
                    n.push(pos);
                }
            }
        }
        (n, sim)
    };
    let r = AmmoKind::OrnamentBomb.spec().radius;
    // Gentle roll onto the snow (vertical impact far below the old 1.8 m/s threshold).
    let (slow, _) = explosions_for(Vec2::new(0.0, r + 0.02), Vec2::new(3.0, -0.2));
    assert_eq!(slow.len(), 1, "a slow touchdown must still explode");
    // Overshoot far past the fort: explodes where it comes down or leaves play.
    let (over, sim) = explosions_for(Vec2::new(8.0, 9.0), Vec2::new(24.0, 6.0));
    assert_eq!(over.len(), 1, "an overshot bomb must still explode");
    assert!(over[0].x > sim.fort_max_x);
    assert!(sim.projectiles.iter().all(|p| !p.active));
}

#[test]
fn icicle_dive_redirects_steeply_downward() {
    let mut sim = empty_sim(66);
    inject(&mut sim, AmmoKind::Icicle, Vec2::new(0.0, 9.0), Vec2::new(11.0, 1.0));
    assert!(sim.trigger_ability());
    let v = sim.projectiles[0].vel;
    let Ability::Dive { angle_rad, min_speed } = AmmoKind::Icicle.spec().ability else {
        panic!();
    };
    assert!(v.x > 0.0 && v.y < 0.0, "keeps heading, now descending: {v:?}");
    assert!(((-v.y).atan2(v.x) - angle_rad).abs() < 1e-3);
    assert!(angle_rad.to_degrees() > 60.0, "a dive is steep");
    assert!(v.length() >= min_speed - 1e-3);
    assert!(!sim.trigger_ability());
}

#[test]
fn icicle_dive_breaks_a_stone_roof_that_shrugs_off_a_snowball() {
    let drop_on_roof = |ammo: AmmoKind| {
        let mut sim = empty_sim(67);
        add_block(&mut sim, 4.0, 0.0, 0.5, 2.0, BlockMaterial::FruitcakeStone);
        add_block(&mut sim, 6.0, 0.0, 0.5, 2.0, BlockMaterial::FruitcakeStone);
        let roof = add_block(&mut sim, 5.0, 2.0, 2.6, 0.36, BlockMaterial::FruitcakeStone);
        let e = add_elf(&mut sim, ElfKind::Scout, 5.0, 0.0);
        add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
        sim.wind_x = 0.0;
        inject(&mut sim, ammo, Vec2::new(4.7, 8.0), Vec2::new(10.0, 0.0));
        sim.trigger_ability(); // icicle dives; snowball boosts
        run(&mut sim, 600);
        (sim.blocks[roof].destroyed, sim.elves[e].knocked)
    };
    let (roof_broken, elf_out) = drop_on_roof(AmmoKind::Icicle);
    assert!(roof_broken, "a diving icicle should break a fruitcake roof slab");
    assert!(elf_out, "...and get the elf sheltering under it");
    let (roof_broken, elf_out) = drop_on_roof(AmmoKind::Snowball);
    assert!(!roof_broken && !elf_out, "a snowball must not break a stone roof");
}

#[test]
fn snowball_loses_most_momentum_shattering_a_block_but_the_icicle_punches_through() {
    // The headline balance bug: a snowball used to keep 58% of its momentum through every
    // shatter and bulldoze whole forts. Three ice walls in a row:
    let walls_broken = |ammo: AmmoKind| {
        let mut sim = empty_sim(68);
        for x in [4.0_f32, 7.5, 11.0] {
            let i = add_block(&mut sim, x, 0.0, 0.45, 4.0, BlockMaterial::Ice);
            // Anchored, so that toppling walls cannot domino into each other: only the
            // projectile itself can break the next one.
            sim.blocks[i].inv_mass = 0.0;
            sim.blocks[i].inv_inertia = 0.0;
        }
        sim.wind_x = 0.0;
        inject(&mut sim, ammo, Vec2::new(1.0, 1.5), Vec2::new(19.0, 4.0));
        let mut speed_after_first = None;
        let mut max_x = 0.0_f32;
        for _ in 0..360 {
            sim.step(DT);
            if let Some(p) = sim.projectiles.first() {
                max_x = max_x.max(p.pos.x);
                if speed_after_first.is_none() && sim.blocks[0].destroyed {
                    speed_after_first = Some(p.vel.length());
                }
            }
        }
        let n = sim.blocks.iter().take(3).filter(|b| b.destroyed).count();
        (n, speed_after_first.unwrap_or(0.0), max_x)
    };
    let (snow_n, snow_v, snow_x) = walls_broken(AmmoKind::Snowball);
    assert!(snow_n >= 1, "a snowball shatters the first ice wall");
    assert!(
        snow_v < 19.0 * 0.4,
        "snowball kept {snow_v:.1} m/s of 19 after a shatter"
    );
    assert!(
        snow_x < 7.5,
        "...and never gets past the second wall (reached x={snow_x:.1})"
    );
    let (icicle_n, icicle_v, icicle_x) = walls_broken(AmmoKind::Icicle);
    assert_eq!(icicle_n, 3, "the icicle pierces all three");
    assert!(icicle_v > 19.0 * 0.7);
    assert!(icicle_x > 11.5);
}

#[test]
fn icicle_punches_through_marshmallow_that_stops_a_snowball() {
    let through = |ammo: AmmoKind| {
        let mut sim = empty_sim(69);
        let wall = add_block(&mut sim, 4.0, 0.0, 0.7, 2.4, BlockMaterial::Marshmallow);
        // A braced rampart: heavy enough that a bounce does not simply shove it into the elf.
        sim.blocks[wall].mass = 40.0;
        sim.blocks[wall].inv_mass = 1.0 / 40.0;
        sim.blocks[wall].inv_inertia = 0.01;
        let e = add_elf(&mut sim, ElfKind::Scout, 5.6, 0.0);
        add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
        sim.wind_x = 0.0;
        inject(&mut sim, ammo, Vec2::new(1.0, 0.6), Vec2::new(17.0, 0.5));
        run(&mut sim, 240);
        (sim.blocks[wall].destroyed, sim.elves[e].knocked)
    };
    assert_eq!(
        through(AmmoKind::Icicle),
        (true, true),
        "icicle goes through marshmallow into the elf"
    );
    assert_eq!(
        through(AmmoKind::Snowball),
        (false, false),
        "snowball bounces off marshmallow"
    );
}

// ---------------------------------------------------------------------------------------------
// Rules: settle, victory, scoring, results
// ---------------------------------------------------------------------------------------------

#[test]
fn combo_scoring_multiplies_within_a_shot_and_resets_on_the_next() {
    let mut sim = empty_sim(70);
    for i in 0..3 {
        add_elf(&mut sim, ElfKind::Scout, i as f32 * 2.0, 0.0);
    }
    add_elf(&mut sim, ElfKind::ArmoredCaptain, 20.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.shot_open = true;
    sim.phase = SiegePhase::Settling;
    let src = DamageSource::Projectile(AmmoKind::Snowball);
    assert!(sim.damage_elf(0, 100.0, src));
    assert!(sim.damage_elf(1, 100.0, src));
    assert!(sim.damage_elf(2, 100.0, DamageSource::Fall));
    assert_eq!(sim.score, 500 + 1000 + 1500 + crate::scoring::INDIRECT_KO_BONUS);
    let ev = sim.drain_events();
    let popups: Vec<(u32, &str)> = ev
        .iter()
        .filter_map(|e| match e {
            SiegeEvent::ScorePopup { pts, tag, .. } => Some((*pts, *tag)),
            _ => None,
        })
        .collect();
    assert_eq!(popups, vec![(500, "BONK!"), (1000, "COMBO x2"), (1750, "COMBO x3")]);
    let combos: Vec<u32> = ev
        .iter()
        .filter_map(|e| match e {
            SiegeEvent::ElfKnocked { combo, .. } => Some(*combo),
            _ => None,
        })
        .collect();
    assert_eq!(combos, vec![1, 2, 3]);
    let s = sim.shot_summary();
    assert_eq!((s.kos, s.indirect_kos, s.points), (3, 1, sim.score));
    assert_eq!(sim.stats.best_multi_ko, 3);

    // Resolve, then the next shot starts a fresh combo.
    sim.ammo_left = Loadout::new(2, 0, 0, 0);
    let events = run_until_resolved(&mut sim);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SiegeEvent::ShotResolved { summary } if summary.kos == 3))
    );
    assert_eq!(sim.last_shot_summary.unwrap().kos, 3);
    assert!(sim.fire(cmd(70.0, 0.0, AmmoKind::Snowball)));
    assert_eq!(sim.shot_summary().kos, 0);
    let before = sim.score;
    assert!(sim.damage_elf(3, 1000.0, DamageSource::Blast { keg: true }));
    assert_eq!(
        sim.score - before,
        750 + crate::scoring::INDIRECT_KO_BONUS,
        "captain, first KO of the shot, keg blast"
    );
    assert_eq!(sim.stats.best_multi_ko, 3, "best multi-KO is kept");
}

#[test]
fn victory_is_detected_the_moment_the_last_elf_goes_down_in_any_phase() {
    for phase in [
        SiegePhase::Aiming,
        SiegePhase::InFlight,
        SiegePhase::Settling,
        SiegePhase::OutOfAmmo,
    ] {
        let mut sim = SiegeSim::new(71);
        sim.load_fort(FortId::GingerbreadGate);
        sim.drain_events();
        sim.phase = phase;
        sim.shots_fired = 2;
        sim.stats.shots_fired = 2;
        sim.ammo_left = Loadout::new(1, 0, 0, 0);
        for id in 0..sim.elves.len() {
            sim.damage_elf(id, 1.0e4, DamageSource::Fall);
        }
        assert_eq!(sim.phase, phase, "the phase flips on the next step");
        sim.step(DT);
        assert_eq!(sim.phase, SiegePhase::Victory, "from {phase:?}");
        let events = sim.drain_events();
        let result = events
            .iter()
            .find_map(|e| match e {
                SiegeEvent::Victory { result } => Some(*result),
                _ => None,
            })
            .expect("Victory event");
        assert_eq!(sim.result, Some(result));
        assert!(result.victory && result.elves_left == 0);
        assert_eq!(result.ammo_bonus, UNUSED_SHOT_BONUS);
        assert_eq!(result.score, sim.score);
        assert_eq!(result.shots_used, 2);
        // Exactly once.
        run(&mut sim, 240);
        assert!(
            !sim.drain_events()
                .iter()
                .any(|e| matches!(e, SiegeEvent::Victory { .. }))
        );
        assert_eq!(sim.phase, SiegePhase::Victory);
    }
}

#[test]
fn out_of_ammo_is_final_and_the_world_is_held_between_shots() {
    let mut sim = empty_sim(72);
    let e = add_elf(&mut sim, ElfKind::Scout, 5.0, 0.0);
    sim.ammo_left = Loadout::new(2, 0, 0, 0);
    assert!(!sim.world_held(), "not held before the first shot");
    assert!(sim.fire(cmd(75.0, 0.0, AmmoKind::Snowball))); // lands harmlessly near the catapult
    run_until_resolved(&mut sim);
    assert_eq!(sim.phase, SiegePhase::Aiming);
    assert!(sim.world_held(), "the world is frozen while the player aims");

    // Something left hanging in the air stays there, however long the player aims...
    let slab = add_block(&mut sim, 5.0, 3.0, 1.6, 0.6, BlockMaterial::FruitcakeStone);
    sim.blocks[slab].wake();
    let y0 = sim.blocks[slab].pos.y;
    run(&mut sim, (6.0 / DT) as usize);
    assert_eq!(sim.blocks[slab].pos.y, y0);
    assert!(!sim.elves[e].knocked && sim.drain_events().is_empty());

    // ...and comes down as soon as the next shot is under way.
    assert!(sim.fire(cmd(75.0, 0.0, AmmoKind::Snowball)));
    assert!(!sim.world_held());
    let events = run_until_resolved(&mut sim);
    assert!(sim.elves[e].knocked, "the slab fell during the second shot");
    assert_eq!(sim.phase, SiegePhase::Victory);
    assert!(events.iter().any(|e| matches!(e, SiegeEvent::Victory { .. })));
    assert!(!sim.world_held(), "rubble keeps falling for the celebration");

    // Out of ammo is final: nothing moves, scores or gets knocked out afterwards.
    let mut sim = empty_sim(73);
    let e = add_elf(&mut sim, ElfKind::Scout, 5.0, 0.0);
    sim.ammo_left = Loadout::new(1, 0, 0, 0);
    assert!(sim.fire(cmd(75.0, 0.0, AmmoKind::Snowball)));
    let events = run_until_resolved(&mut sim);
    assert_eq!(sim.phase, SiegePhase::OutOfAmmo);
    let defeat = events
        .iter()
        .find_map(|e| match e {
            SiegeEvent::OutOfAmmo { result } => Some(*result),
            _ => None,
        })
        .unwrap();
    assert!(!defeat.victory && defeat.stars == 0 && defeat.elves_left == 1);
    let slab = add_block(&mut sim, 5.0, 3.0, 1.6, 0.6, BlockMaterial::FruitcakeStone);
    sim.blocks[slab].wake();
    let score = sim.score;
    run(&mut sim, (6.0 / DT) as usize);
    assert!(sim.world_held() && !sim.elves[e].knocked);
    assert_eq!((sim.phase, sim.score), (SiegePhase::OutOfAmmo, score));
    assert_eq!(sim.result, Some(defeat));
    assert!(sim.drain_events().is_empty());
}

#[test]
fn shot_does_not_resolve_while_the_fort_is_still_collapsing() {
    // B3: the shot used to resolve after a hard 9 s cap counted from launch, mid-collapse.
    // Rubble keeps arriving here for 11 s after the projectile is gone (one block per second).
    let mut sim = empty_sim(73);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.ammo_left = Loadout::new(2, 0, 0, 0);
    let n = 11;
    for k in 1..=n {
        let t = k as f32;
        let h = 0.5 * GRAVITY * t * t; // lands after ~k seconds
        let i = add_block(&mut sim, k as f32 * 1.5, h, 0.6, 0.6, BlockMaterial::FruitcakeStone);
        sim.blocks[i].hp = 1.0e6;
        sim.blocks[i].wake();
    }
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(-12.0, 0.5), Vec2::new(0.0, 0.0));
    let mut resolved_at = None;
    let mut last_landed_at = None;
    for step in 0..(40.0 / DT) as usize {
        sim.step(DT);
        let t = step as f32 * DT;
        if last_landed_at.is_none() && sim.blocks[n - 1].pos.y < 1.0 {
            last_landed_at = Some(t);
        }
        if sim.phase == SiegePhase::Aiming {
            resolved_at = Some(t);
            break;
        }
    }
    let resolved = resolved_at.expect("the shot should resolve eventually");
    let landed = last_landed_at.expect("resolved while the last block was still in the air");
    assert!(landed > 9.5, "test needs a long collapse, took {landed:.1}s");
    assert!(
        resolved > landed,
        "resolved at {resolved:.1}s but rubble fell until {landed:.1}s"
    );
    assert!(
        resolved < landed + 4.0,
        "should resolve promptly once calm ({resolved:.1}s vs {landed:.1}s)"
    );
}

#[test]
fn level_result_stars_follow_par_and_challenge() {
    // Marshmallow Bastion: challenge NoBombs.
    let fort = FortId::MarshmallowBastion;
    let def = fort.def();
    assert_eq!(def.challenge, Some(Challenge::NoBombs));
    let finish = |shots: u32, bombs: u32| {
        let mut sim = SiegeSim::new(74);
        sim.load_fort(fort);
        sim.shots_fired = shots;
        sim.stats.shots_fired = shots;
        sim.stats.bombs_used = bombs;
        for id in 0..sim.elves.len() {
            sim.damage_elf(id, 1.0e4, DamageSource::Fall);
        }
        sim.step(DT);
        sim.result.unwrap()
    };
    let par = def.par_shots as u32;
    let r = finish(par + 1, 1);
    assert_eq!((r.stars, r.within_par, r.challenge_met), (1, false, false));
    let r = finish(par, 1);
    assert_eq!((r.stars, r.within_par, r.challenge_met), (2, true, false));
    let r = finish(par + 1, 0);
    assert_eq!((r.stars, r.within_par, r.challenge_met), (2, false, true));
    let r = finish(par, 0);
    assert_eq!((r.stars, r.within_par, r.challenge_met), (3, true, true));
    assert_eq!(r.par_shots, par);
    assert_eq!(r.challenge, Some(Challenge::NoBombs));
}

#[test]
fn keg_chain_already_burning_when_the_last_elf_falls_still_earns_the_challenge() {
    // Gingerbread Gate's third star: "Chain 2 kegs with one shot".
    let mut sim = empty_sim(77);
    assert_eq!(sim.fort.def().challenge, Some(Challenge::KegChain(2)));
    let k0 = add_block(&mut sim, 0.0, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    let k1 = add_block(&mut sim, 1.6, 0.0, 0.68, 0.78, BlockMaterial::OrnamentKeg);
    // The only elf stands next to the first keg: its blast knocks him out and lights the second.
    add_elf(&mut sim, ElfKind::Scout, -0.8, 0.0);
    sim.damage_block(k0, 1000.0, DamageSource::BlockImpact);

    let mut result = None;
    for _ in 0..90 {
        sim.step(DT);
        if let Some(r) = sim.result {
            result = Some(r);
            break;
        }
    }
    let result = result.expect("the first keg's blast should clear the fort");
    assert!(result.victory);
    assert_eq!(sim.elves[0].ko_cause, Some(KoCause::KegBlast));
    assert!(
        !sim.blocks[k1].destroyed && sim.blocks[k1].fuse_timer.is_some(),
        "the second keg should be lit but not yet gone when the fort is cleared"
    );
    assert!(
        result.challenge_met && result.stats.best_keg_chain == 2,
        "a 2-keg chain whose second fuse is already burning counts: {result:?}"
    );
    // ...and it does go off: the chain really happened in this shot.
    run(&mut sim, 60);
    assert!(sim.blocks[k1].destroyed);
    assert_eq!(sim.stats.best_keg_chain, 2);
    assert_eq!(sim.result, Some(result), "the result itself stays final");
}

#[test]
fn score_is_frozen_once_the_fort_is_cleared() {
    let mut sim = SiegeSim::new(75);
    for id in 0..sim.elves.len() {
        sim.damage_elf(id, 1.0e4, DamageSource::Fall);
    }
    sim.step(DT);
    let final_score = sim.result.unwrap().score;
    // Wreck the rest of the fort after the fact.
    for i in 0..sim.blocks.len() {
        sim.damage_block(i, 1.0e6, DamageSource::BlockImpact);
    }
    run(&mut sim, 360);
    assert_eq!(sim.score, final_score);
}

#[test]
fn out_of_ammo_only_after_the_last_shot_has_fully_resolved() {
    let mut sim = SiegeSim::new(76);
    sim.ammo_left = Loadout::new(1, 0, 0, 0);
    assert!(sim.fire(cmd(75.0, 0.0, AmmoKind::Snowball)));
    assert_eq!(sim.shots_left(), 0);
    let mut saw_settling = false;
    let mut events = Vec::new();
    for _ in 0..(40.0 / DT) as usize {
        sim.step(DT);
        saw_settling |= sim.phase == SiegePhase::Settling;
        events.extend(sim.drain_events());
        if sim.phase == SiegePhase::OutOfAmmo {
            break;
        }
    }
    assert!(saw_settling);
    assert_eq!(sim.phase, SiegePhase::OutOfAmmo);
    let order: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            SiegeEvent::ShotResolved { .. } => Some("resolved"),
            SiegeEvent::OutOfAmmo { .. } => Some("out"),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec!["resolved", "out"]);
    assert!(!sim.fire(cmd(40.0, 0.5, AmmoKind::Snowball)));
}

// ---------------------------------------------------------------------------------------------
// Pinned and hung blocks, tilted blocks, blast cover
// ---------------------------------------------------------------------------------------------

fn add_spec(sim: &mut SiegeSim, spec: BlockSpec) -> usize {
    let id = sim.next_block_id;
    sim.next_block_id += 1;
    sim.blocks.push(BlockBody::from_spec(id, spec));
    let idx = sim.blocks.len() - 1;
    if let Some((anchor, _)) = sim.blocks[idx].hung_from {
        let home = sim.blocks[anchor].pos;
        sim.blocks[idx].hung_from = Some((anchor, home));
    }
    idx
}

#[test]
fn fixed_blocks_float_and_support_things_until_they_are_destroyed() {
    let mut sim = empty_sim(60);
    let shelf = add_spec(&mut sim, BlockSpec::new(5.0, 3.0, 2.0, 0.3, BlockMaterial::Ice).fixed());
    let crate_ = add_block(&mut sim, 5.0, 3.15, 0.6, 0.6, BlockMaterial::FruitcakeStone);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    let home = sim.blocks[shelf].pos;
    sim.blocks[shelf].hp = 1.0e6; // phase one is about movement, not damage
    assert!(sim.blocks[shelf].pinned && sim.blocks[shelf].is_frozen());
    assert!(!sim.blocks[shelf].is_static(), "pinned is not terrain: it can break");

    sim.wake_all();
    assert!(!sim.blocks[shelf].awake, "a pinned block is never woken");
    // A blast right under it shoves nothing.
    sim.pending_blasts.push(PendingBlast {
        pos: Vec2::new(5.0, 1.2),
        spec: BlastSpec {
            block_dmg: 1.0,
            ..BOMB_BLAST
        },
        keg: false,
    });
    run(&mut sim, 360);
    let s = &sim.blocks[shelf];
    assert!(!s.destroyed);
    assert_eq!((s.pos, s.vel, s.ang_vel), (home, Vec2::ZERO, 0.0));
    assert!(
        sim.blocks[crate_].pos.y > 3.3,
        "the crate rests on the shelf (y={:.2})",
        sim.blocks[crate_].pos.y
    );
    assert!(
        !sim.blocks[crate_].awake,
        "a block resting on a pinned block falls asleep"
    );

    // Break the shelf: the crate drops to the snow.
    assert!(sim.damage_block(shelf, 1.0e7, DamageSource::Blast { keg: false }));
    run(&mut sim, 360);
    assert!(sim.blocks[shelf].destroyed);
    assert!(
        sim.blocks[crate_].pos.y < 0.5,
        "the crate fell (y={:.2})",
        sim.blocks[crate_].pos.y
    );
}

#[test]
fn blocks_resting_on_terrain_fall_asleep() {
    // Regression: touching terrain used to count as "touching a sleeper" and reset the sleep
    // timer every substep, so anything on Bedrock stayed awake forever.
    let mut sim = empty_sim(61);
    add_block(&mut sim, 5.0, 0.0, 4.0, 1.5, BlockMaterial::Bedrock);
    let b = add_block(&mut sim, 5.0, 1.5, 0.5, 0.9, BlockMaterial::Gingerbread);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.wake_all();
    run(&mut sim, 3 * 120);
    assert!(!sim.blocks[b].awake && !sim.blocks[b].destroyed);
    assert!((sim.blocks[b].pos.y - 1.95).abs() < 0.03);
}

/// A captain under a fruitcake weight hanging from an ice rope tied to a rock arm.
fn gallows(seed: u64) -> (SiegeSim, usize, usize, usize) {
    let mut sim = empty_sim(seed);
    add_block(&mut sim, 6.0, 6.0, 4.0, 0.5, BlockMaterial::Bedrock);
    let rope = add_spec(&mut sim, BlockSpec::new(6.0, 5.0, 0.2, 2.0, BlockMaterial::Ice).fixed());
    let weight = add_spec(
        &mut sim,
        BlockSpec::new(6.0, 3.4, 1.2, 1.2, BlockMaterial::FruitcakeStone).hung_from(rope),
    );
    let cap = add_elf(&mut sim, ElfKind::ArmoredCaptain, 6.0, 0.0);
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    (sim, rope, weight, cap)
}

#[test]
fn hung_weight_holds_until_its_rope_is_cut_then_flattens_the_captain() {
    let (mut sim, rope, weight, cap) = gallows(62);
    let home = sim.blocks[weight].pos;
    sim.wake_all();
    run(&mut sim, 5 * 120);
    assert!(sim.blocks[weight].pinned && sim.blocks[weight].pos == home);
    assert!(!sim.elves[cap].knocked);

    // A direct snowball on the captain only pops the helmet...
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(2.0, 0.6), Vec2::new(16.0, 0.0));
    run_until_resolved(&mut sim);
    assert!(!sim.elves[cap].knocked && !sim.elves[cap].helmet_intact);
    assert!(sim.blocks[weight].pinned, "the weight is still hanging");

    // ...cutting the rope does the job, as an indirect KO, and the shot waits for it.
    let (mut sim, _, weight, cap) = gallows(62);
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(2.0, 5.0), Vec2::new(14.0, 0.0));
    let events = run_until_resolved(&mut sim);
    assert!(sim.blocks[rope].destroyed, "the snowball cut the rope");
    assert!(!sim.blocks[weight].pinned && sim.blocks[weight].hung_from.is_none());
    assert!(sim.blocks[weight].pos.y < 1.5, "the weight came down");
    assert!(sim.elves[cap].knocked, "the weight flattened the captain");
    assert!(sim.elves[cap].ko_cause.unwrap().is_indirect());
    assert!(events.iter().any(|e| matches!(
        e,
        SiegeEvent::ElfKnocked { elf_id, .. } if *elf_id == cap
    )));
}

#[test]
fn hung_weight_shrugs_off_blasts_and_taps_but_a_solid_hit_tears_it_loose() {
    let (mut sim, rope, weight, cap) = gallows(63);
    let home = sim.blocks[weight].pos;
    // (A full-strength bomb this close would cut the ice rope; this is about the shove.)
    sim.pending_blasts.push(PendingBlast {
        pos: Vec2::new(4.9, 3.4),
        spec: BlastSpec {
            block_dmg: 5.0,
            ..BOMB_BLAST
        },
        keg: false,
    });
    // A slow lob that merely taps the weight does nothing either.
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(3.6, 3.4), Vec2::new(3.0, 0.0));
    run(&mut sim, 240);
    let w = &sim.blocks[weight];
    assert!(w.pinned && !w.destroyed && !w.awake);
    assert_eq!((w.pos, w.vel, w.ang_vel), (home, Vec2::ZERO, 0.0));

    // Playtest: "a hit weight is perfectly rigid". A solid hit on the weight itself now snaps
    // the rope: the weight drops at once, exactly as if the rope had been cut.
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(2.0, 3.4), Vec2::new(16.0, 0.0));
    run_until_resolved(&mut sim);
    let w = &sim.blocks[weight];
    assert!(!w.pinned && w.hung_from.is_none() && w.pos.y < home.y - 1.0);
    assert!(sim.blocks[rope].destroyed, "the rope goes with it");
    assert!(sim.elves[cap].knocked, "and the captain underneath is flattened");
}

#[test]
fn weight_torn_loose_while_its_cut_rope_is_still_letting_go_leaves_no_pending_release() {
    let (mut sim, rope, weight, _) = gallows(65);
    // The rope is cut: the weight lets go after a short beat...
    assert!(sim.damage_block(rope, 1.0e6, DamageSource::Blast { keg: false }));
    run(&mut sim, 2);
    assert!(sim.blocks[rope].destroyed && sim.blocks[weight].pinned);
    // ...and within that beat a solid hit tears it loose.
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(4.6, 3.4), Vec2::new(16.0, 0.0));
    run(&mut sim, 12);
    assert!(
        !sim.blocks[weight].pinned && sim.blocks[weight].hung_from.is_none(),
        "the hit tore the weight loose"
    );
    run_until_resolved(&mut sim);
    assert!(!sim.blocks[weight].destroyed);

    // Nothing is waiting to drop any more, so a later harmless shot settles the ordinary way:
    // the world goes quiet and the quiet period resolves it.
    assert_eq!(sim.phase, SiegePhase::Aiming);
    inject(&mut sim, AmmoKind::Snowball, Vec2::new(-8.0, 0.6), Vec2::new(0.5, 0.0));
    sim.set_world_hold(false);
    let mut saw_quiet = false;
    for _ in 0..(20.0 / DT) as usize {
        sim.step(DT);
        if !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            break;
        }
        saw_quiet |= sim.is_quiet() && sim.settle_progress() > 0.5;
    }
    assert!(
        saw_quiet,
        "a weight that already fell must not keep the fort 'about to drop something' for ever"
    );
}

#[test]
fn hung_block_drops_when_its_free_anchor_is_knocked_away() {
    let mut sim = empty_sim(64);
    // A beam resting on two rock posts with a lantern hung under it.
    add_block(&mut sim, 4.0, 0.0, 0.6, 3.0, BlockMaterial::Bedrock);
    add_block(&mut sim, 8.0, 0.0, 0.6, 3.0, BlockMaterial::Bedrock);
    let beam = add_block(&mut sim, 6.0, 3.0, 4.6, 0.4, BlockMaterial::FruitcakeStone);
    let lantern = add_spec(
        &mut sim,
        BlockSpec::new(6.0, 2.6, 0.5, 0.8, BlockMaterial::Gingerbread).hung_from(beam),
    );
    add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
    sim.wake_all();
    run(&mut sim, 3 * 120);
    assert!(sim.blocks[lantern].pinned, "small settling must not drop it");

    sim.blocks[beam].wake();
    sim.blocks[beam].vel = Vec2::new(6.0, 3.0);
    run(&mut sim, 4 * 120);
    assert!(!sim.blocks[lantern].pinned);
    assert!(sim.blocks[lantern].pos.y < 1.0, "the lantern fell");
}

#[test]
fn tilted_fixed_ice_makes_a_slide_and_a_chock_holds_the_keg_until_broken() {
    let mut sim = SiegeSim::new(65);
    sim.load_fort(FortId::GlacialFortress);
    let keg = sim
        .blocks
        .iter()
        .position(|b| b.material == BlockMaterial::OrnamentKeg && b.angle != 0.0)
        .expect("a keg on the slide");
    let chock = sim.blocks.iter().position(|b| b.gimmick).expect("the chock");
    assert_eq!(sim.gimmick_targets().len(), 1);
    assert!(
        sim.blocks[chock].half.y > sim.blocks[keg].half.y * 1.5,
        "the chock stands well clear of the keg"
    );
    let keg_home = sim.blocks[keg].pos;
    let alive = sim.remaining_elves();

    // Held: wide awake for ten seconds, the keg does not creep past the chock.
    sim.wake_all();
    run(&mut sim, 10 * 120);
    assert!(sim.blocks[keg].pos.distance(keg_home) < 0.05);
    assert_eq!(sim.remaining_elves(), alive);

    // Break the chock: the keg sleds down, flies off the end and blows up among the garrison.
    sim.phase = SiegePhase::Settling;
    sim.shot_open = true;
    sim.damage_block(chock, 1.0e4, DamageSource::Projectile(AmmoKind::Snowball));
    let events = run_until_resolved(&mut sim);
    let booms: Vec<Vec2> = events
        .iter()
        .filter_map(|e| match e {
            SiegeEvent::Explosion { pos, keg: true, .. } => Some(*pos),
            _ => None,
        })
        .collect();
    assert!(!booms.is_empty(), "the sledding keg exploded");
    assert!(
        booms[0].x < keg_home.x - 3.0,
        "it travelled down the slide before exploding (went off at x={:.1}, started at {:.1})",
        booms[0].x,
        keg_home.x
    );
    assert!(sim.gimmick_targets().is_empty(), "the trick has been sprung");
    assert!(booms.len() >= 2, "and set off the vault keg");
    assert!(sim.remaining_elves() <= alive - 2, "the vault garrison is out");
}

#[test]
fn stone_and_rock_shield_elves_from_blasts_but_marshmallow_does_not() {
    let hp_after = |cover: Option<BlockMaterial>| {
        let mut sim = empty_sim(66);
        if let Some(m) = cover {
            let b = add_block(&mut sim, 5.0, 0.0, 0.6, 2.0, m);
            sim.blocks[b].hp = 1.0e6;
        }
        let e = add_elf(&mut sim, ElfKind::Scout, 6.2, 0.0);
        add_elf(&mut sim, ElfKind::Scout, -15.0, 0.0);
        sim.elves[e].hp = 1000.0;
        sim.pending_blasts.push(PendingBlast {
            pos: Vec2::new(4.2, 0.4),
            spec: BOMB_BLAST,
            keg: false,
        });
        sim.step(DT);
        1000.0 - sim.elves[e].hp
    };
    let open = hp_after(None);
    let marsh = hp_after(Some(BlockMaterial::Marshmallow));
    let stone = hp_after(Some(BlockMaterial::FruitcakeStone));
    let rock = hp_after(Some(BlockMaterial::Bedrock));
    assert!(open > 15.0, "test needs a real blast, got {open:.1}");
    assert!((marsh - open).abs() < 0.01, "marshmallow is no cover");
    assert!((stone - open * BLAST_COVER_DAMAGE).abs() < 0.01);
    assert!((rock - open * BLAST_COVER_DAMAGE).abs() < 0.01);

    // A blast on top of a slab does not count the slab it sits on as cover for elves beside it,
    // but does for elves underneath.
    let mut sim = empty_sim(67);
    let slab = add_block(&mut sim, 5.0, 1.5, 4.0, 0.5, BlockMaterial::Bedrock);
    let _ = slab;
    let above = add_elf(&mut sim, ElfKind::Scout, 6.0, 2.0);
    let below = add_elf(&mut sim, ElfKind::Scout, 5.0, 0.0);
    assert!(!sim.blast_is_covered(Vec2::new(5.0, 2.0), sim.elves[above].pos));
    assert!(sim.blast_is_covered(Vec2::new(5.0, 2.0), sim.elves[below].pos));
}

#[test]
fn helmet_also_absorbs_a_falling_comrade() {
    let mut sim = empty_sim(68);
    let cap = add_elf(&mut sim, ElfKind::ArmoredCaptain, 5.0, 0.0);
    assert!(!sim.damage_elf(cap, 45.0, DamageSource::ElfCollision));
    assert!(!sim.elves[cap].helmet_intact && !sim.elves[cap].knocked);
    assert_eq!(sim.elves[cap].hp, CAPTAIN_HP - (45.0 - HELMET_ABSORB));
}

// ---------------------------------------------------------------------------------------------
// Fix pass 3A: HUD/aim-UI facing API
// ---------------------------------------------------------------------------------------------

#[test]
fn elf_condition_reports_health_helmet_and_stance_and_hits_emit_hurt_events_with_points() {
    let mut sim = empty_sim(301);
    let scout = add_elf(&mut sim, ElfKind::Scout, 3.0, 0.0);
    let cap = add_elf(&mut sim, ElfKind::ArmoredCaptain, 6.0, 0.0);
    sim.drain_events();
    assert_eq!(
        sim.elves[scout].condition(),
        ElfCondition {
            hp_frac: 1.0,
            helmet: None,
            stance: ElfStance::Standing
        }
    );
    assert_eq!(sim.elves[cap].condition().helmet, Some(true));

    // A solid non-lethal hit: ElfHurt + an "OUCH!" popup worth points.
    let before = sim.score;
    assert!(!sim.damage_elf(scout, 10.0, DamageSource::Projectile(AmmoKind::Snowball)));
    let ev = sim.drain_events();
    let hurt = ev.iter().find_map(|e| match e {
        SiegeEvent::ElfHurt {
            elf_id,
            amount,
            hp_frac,
            ..
        } => Some((*elf_id, *amount, *hp_frac)),
        _ => None,
    });
    let (id, amount, frac) = hurt.expect("non-lethal hit emits ElfHurt");
    assert_eq!(id, scout);
    assert!((amount - 10.0).abs() < 1e-4);
    assert!((frac - (SCOUT_HP - 10.0) / SCOUT_HP).abs() < 1e-4);
    assert!((sim.elves[scout].hp_frac() - frac).abs() < 1e-6);
    assert_eq!(sim.score - before, hurt_points(10.0));
    assert!(
        ev.iter()
            .any(|e| matches!(e, SiegeEvent::ScorePopup { tag: "OUCH!", pts, .. } if *pts > 0))
    );

    // Popping a helmet scores too, and a fully absorbed hit emits no ElfHurt.
    let before = sim.score;
    assert!(!sim.damage_elf(cap, 20.0, DamageSource::Projectile(AmmoKind::Snowball)));
    let ev = sim.drain_events();
    assert!(ev.iter().any(|e| matches!(e, SiegeEvent::HelmetPopped { .. })));
    assert!(!ev.iter().any(|e| matches!(e, SiegeEvent::ElfHurt { .. })));
    assert_eq!(sim.score - before, HELMET_POP_POINTS);
    assert_eq!(sim.elves[cap].condition().helmet, Some(false));
    assert_eq!(sim.elves[cap].condition().hp_frac, 1.0);

    // Tiny scratches are silent.
    assert!(!sim.damage_elf(cap, 1.0, DamageSource::Fall));
    assert!(sim.drain_events().is_empty());

    // Stance follows the pose; a KO zeroes the health fraction.
    sim.elves[cap].angle = 1.4;
    assert_eq!(sim.elves[cap].stance(), ElfStance::Down);
    assert!(sim.damage_elf(scout, 100.0, DamageSource::Fall));
    let c = sim.elves[scout].condition();
    assert_eq!((c.hp_frac, c.stance), (0.0, ElfStance::KnockedOut));
}

#[test]
fn landing_hint_matches_the_real_first_impact_at_the_forts_information_level() {
    for def in FORTS.iter() {
        let mut sim = SiegeSim::new(2026);
        sim.load_fort(def.id);
        let ammo = def.loadout.first_available().unwrap();
        for (angle, power) in [(30.0, 0.45), (45.0, 0.6), (58.0, 0.75)] {
            let mut s = sim.clone();
            let c = cmd(angle, power, ammo);
            let Some(hint) = s.predict_landing(c) else {
                continue;
            };
            assert_eq!(hint.spread, def.landing_spread);
            assert!(s.fire(c));
            let mut guard = 0;
            while s.first_impact_pos.is_none() && guard < 2000 {
                s.step(DT);
                guard += 1;
            }
            let real = s.first_impact_pos.expect("the hint promised a contact");
            let tol = 0.3 + hint.spread * 0.5;
            assert!(
                (real.x - hint.point.x).abs() <= tol && (real.y - hint.point.y).abs() <= 0.3,
                "{}: hint {:?} vs real {real:?}",
                def.name,
                hint.point
            );
            if hint.spread > 0.0 {
                let cells = hint.point.x / hint.spread;
                assert!((cells - cells.round()).abs() < 1e-3, "coarse hints sit on the grid");
            }
        }
    }
}

#[test]
fn dive_landing_prediction_matches_the_dive_that_follows() {
    let mut sim = empty_sim(302);
    add_block(&mut sim, 8.0, 0.0, 3.0, 1.0, BlockMaterial::Bedrock);
    assert!(sim.predict_dive_landing().is_none(), "nothing in flight");
    sim.ammo_left = Loadout::new(1, 0, 0, 1);
    assert!(sim.fire(cmd(50.0, 0.6, AmmoKind::Icicle)));
    run(&mut sim, 90);
    let hint = sim.predict_dive_landing().expect("an icicle is in flight");
    assert!(hint.time_to_impact > 0.0);
    assert!(sim.trigger_ability());
    assert!(sim.predict_dive_landing().is_none(), "the dive is spent");
    let mut guard = 0;
    while sim.first_impact_pos.is_none() && guard < 2000 {
        sim.step(DT);
        guard += 1;
    }
    let real = sim.first_impact_pos.unwrap();
    assert!(real.distance(hint.point) < 0.15, "hint {:?} real {real:?}", hint.point);

    // Other ammo has no dive to predict.
    let mut sim = empty_sim(303);
    assert!(sim.fire(cmd(50.0, 0.6, AmmoKind::Snowball)));
    run(&mut sim, 30);
    assert!(sim.predict_dive_landing().is_none());
}

#[test]
fn quiet_signal_is_false_in_flight_and_true_just_before_the_shot_resolves() {
    let mut sim = SiegeSim::new(2026);
    assert!(!sim.is_quiet(), "aiming is not 'quiet settling'");
    assert_eq!(sim.settle_progress(), 0.0);
    assert!(sim.fire(cmd(70.0, 0.05, AmmoKind::Snowball)));
    run(&mut sim, 30);
    assert!(!sim.is_quiet() && sim.settle_progress() == 0.0);
    let mut saw_quiet = false;
    let mut last_progress = 0.0;
    for _ in 0..(20.0 / DT) as usize {
        sim.step(DT);
        if sim.phase == SiegePhase::Aiming {
            break;
        }
        if sim.is_quiet() {
            saw_quiet = true;
            last_progress = sim.settle_progress();
        }
    }
    assert_eq!(sim.phase, SiegePhase::Aiming);
    assert!(saw_quiet && last_progress > 0.9, "progress reached {last_progress}");
    assert!(!sim.is_quiet());
}

#[test]
fn per_shot_wind_draws_are_independent_and_uniform() {
    // B4: consecutive shots used to be 0.99-correlated. Over many seeds the wind of shot n and
    // shot n+1 must be uncorrelated, each uniform over the fort's range.
    let fort = FortId::KrampusKeep;
    let def = fort.def();
    assert!(def.wind_per_shot);
    let span = def.wind_max - def.wind_min;
    let n = 4000u64;
    for (a, b) in [(0u32, 1u32), (1, 2), (0, 5)] {
        let (mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut buckets = [0u32; 8];
        for seed in 0..n {
            let x = ((SiegeSim::wind_for_shot(seed, fort, a) - def.wind_min) / span) as f64;
            let y = ((SiegeSim::wind_for_shot(seed, fort, b) - def.wind_min) / span) as f64;
            assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y));
            buckets[((x * 8.0) as usize).min(7)] += 1;
            sx += x;
            sy += y;
            sxx += x * x;
            syy += y * y;
            sxy += x * y;
        }
        let nf = n as f64;
        let cov = sxy / nf - (sx / nf) * (sy / nf);
        let corr = cov / ((sxx / nf - (sx / nf).powi(2)) * (syy / nf - (sy / nf).powi(2))).sqrt();
        assert!(corr.abs() < 0.06, "shots {a},{b}: correlation {corr:.3}");
        assert!((sx / nf - 0.5).abs() < 0.03, "mean {:.3}", sx / nf);
        let var = sxx / nf - (sx / nf).powi(2);
        assert!((var - 1.0 / 12.0).abs() < 0.01, "variance {var:.4}");
        for (i, c) in buckets.iter().enumerate() {
            assert!((400..=600).contains(c), "bucket {i}: {c} of {n} (expected ~500)");
        }
    }
    // Within one seed the sequence also really varies shot to shot...
    let seq: Vec<f32> = (0..6).map(|i| SiegeSim::wind_for_shot(2026, fort, i)).collect();
    let (lo, hi) = seq.iter().fold((f32::MAX, f32::MIN), |(l, h), &w| (l.min(w), h.max(w)));
    assert!(hi - lo > 0.25 * span, "seed 2026 sequence barely varies: {seq:?}");
    // ...but is the same for every attempt, and constant on forts that say so.
    assert_eq!(seq[3], SiegeSim::wind_for_shot(2026, fort, 3));
    let calm = FortId::FrostingTower;
    assert!(!calm.def().wind_per_shot);
    assert_eq!(SiegeSim::wind_for_shot(7, calm, 0), SiegeSim::wind_for_shot(7, calm, 4));
}

#[test]
fn first_wind_is_announced_when_a_fort_loads() {
    for fort in FortId::ALL {
        let mut sim = SiegeSim::new(11);
        sim.load_fort(fort);
        let ev = sim.drain_events();
        assert_eq!(
            ev,
            vec![SiegeEvent::WindChanged {
                wind_x: sim.current_wind_x()
            }],
            "{fort:?}"
        );
    }
}

#[test]
fn every_elf_and_block_sleeps_after_being_woken_on_every_fort() {
    // B1: elves standing on rock or on blocks used to stay awake forever (never "grounded").
    for fort in FortId::ALL {
        let mut sim = SiegeSim::new(3);
        sim.load_fort(fort);
        let before: Vec<(Vec2, f32)> = sim.elves.iter().map(|e| (e.pos, e.angle)).collect();
        sim.wake_all();
        run(&mut sim, (10.0 / DT) as usize);
        for (e, (pos, angle)) in sim.elves.iter().zip(&before) {
            assert!(!e.awake && !e.knocked, "{fort:?}: {} still awake", e.name);
            assert_eq!((e.pos, e.angle), (*pos, *angle), "{fort:?}: {} drifted", e.name);
        }
        assert!(sim.blocks.iter().all(|b| !b.awake), "{fort:?}: a block is still awake");
    }
}

#[test]
fn outcome_does_not_depend_on_time_spent_aiming_or_on_a_harmless_miss() {
    // Playtest #20: the same input gave different results run to run. An attempt is a pure
    // function of its shots; idling between them, or a first shot that touches nothing, must
    // not change what the next shot does (on forts whose wind does not change per shot).
    let fort = FortId::GingerbreadGate;
    let opener = cmd(41.0, 0.33, AmmoKind::Snowball);
    let play = |idle_steps: usize, miss_first: bool| {
        let mut sim = SiegeSim::new(2026);
        sim.load_fort(fort);
        if miss_first {
            assert!(sim.fire(cmd(75.0, 0.0, AmmoKind::Snowball)));
            run_until_resolved(&mut sim);
            assert!(sim.first_impact_pos.unwrap().x < 0.0, "the miss lands well short");
        }
        run(&mut sim, idle_steps);
        assert!(sim.fire(opener));
        run_until_resolved(&mut sim);
        run(&mut sim, idle_steps * 2);
        if sim.phase == SiegePhase::Aiming {
            assert!(sim.fire(cmd(36.0, 0.5, AmmoKind::Snowball)));
            run_until_resolved(&mut sim);
        }
        let blocks: Vec<(Vec2, f32, bool)> = sim.blocks.iter().map(|b| (b.pos, b.angle, b.destroyed)).collect();
        let elves: Vec<(Vec2, bool)> = sim.elves.iter().map(|e| (e.pos, e.knocked)).collect();
        (blocks, elves, sim.score)
    };
    let base = play(0, false);
    assert!(base.2 > 0, "the reference shots should hit the fort");
    assert_eq!(play(37, false), base, "aiming for a while changed the outcome");
    assert_eq!(play(1000, false), base);
    assert_eq!(play(0, true), base, "a harmless miss changed the outcome");
    assert_eq!(play(123, true), base);
}
