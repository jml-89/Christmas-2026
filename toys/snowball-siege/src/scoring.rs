//! Pure scoring rules: KO causes, combo maths, per-shot summaries, star ratings and challenges.

use crate::ammo::AmmoKind;
use crate::forts::ElfKind;

/// Points for each unused shot when a fort is cleared.
pub const UNUSED_SHOT_BONUS: u32 = 400;
/// Flat bonus for knocking an elf out without the projectile (or its own blast) touching it.
pub const INDIRECT_KO_BONUS: u32 = 250;
/// Bonus per additional keg in one shot: the nth keg (n >= 2) pays `KEG_CHAIN_BONUS * (n - 1)`.
pub const KEG_CHAIN_BONUS: u32 = 200;

/// Points for popping a captain's helmet (so the first solid hit on a captain never reads "+0").
pub const HELMET_POP_POINTS: u32 = 150;

/// Points for a non-lethal hit of `amount` HP on an elf: 5 per HP, in steps of 5, 25..=200.
pub fn hurt_points(amount: f32) -> u32 {
    let pts = amount.max(0.0).round() as u32 * 5;
    pts.clamp(25, 200)
}

/// Who or what is dealing damage (single entry points: `SiegeSim::damage_block` / `damage_elf`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageSource {
    /// Direct projectile contact.
    Projectile(AmmoKind),
    /// Explosion; `keg` is true for fort kegs, false for the thrown bomb.
    Blast { keg: bool },
    /// A block (or the ground, for blocks) slamming into the victim.
    BlockImpact,
    /// Sustained squeeze between a load and a support.
    Crush,
    /// Landing after a fall.
    Fall,
    /// Elf-vs-elf collision.
    ElfCollision,
}

impl DamageSource {
    /// Minimum time between two damage applications from this source to the same elf.
    pub fn elf_cooldown(self) -> f32 {
        match self {
            DamageSource::Projectile(_) => 0.0, // guarded per projectile (once per contact)
            DamageSource::Blast { .. } => 0.0,  // one application per explosion by construction
            DamageSource::BlockImpact => 0.12,
            DamageSource::Crush => 0.0, // continuous, integrated with dt
            DamageSource::Fall => 0.35,
            DamageSource::ElfCollision => 0.20,
        }
    }

    pub(crate) fn slot(self) -> usize {
        match self {
            DamageSource::Projectile(_) => 0,
            DamageSource::Blast { .. } => 1,
            DamageSource::BlockImpact => 2,
            DamageSource::Crush => 3,
            DamageSource::Fall => 4,
            DamageSource::ElfCollision => 5,
        }
    }

    /// Whether a captain's helmet can absorb a hit from this source.
    pub fn helmet_blocks(self) -> bool {
        matches!(
            self,
            DamageSource::Projectile(_)
                | DamageSource::Blast { .. }
                | DamageSource::BlockImpact
                | DamageSource::ElfCollision
        )
    }
}

pub(crate) const DAMAGE_SLOTS: usize = 6;

/// Why an elf went down (drives the indirect bonus and popup tag).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KoCause {
    /// Hit by the projectile itself.
    Direct,
    /// Caught in the thrown bomb's blast.
    Bombed,
    /// Caught in a keg explosion.
    KegBlast,
    /// Hit by a flying or falling block.
    Clobbered,
    /// Squeezed or buried under rubble.
    Crushed,
    /// Fell (or was flung) and landed hard.
    Fall,
    /// Bowled over by another elf.
    Bowled,
}

impl KoCause {
    pub fn from_source(src: DamageSource) -> Self {
        match src {
            DamageSource::Projectile(_) => KoCause::Direct,
            DamageSource::Blast { keg: false } => KoCause::Bombed,
            DamageSource::Blast { keg: true } => KoCause::KegBlast,
            DamageSource::BlockImpact => KoCause::Clobbered,
            DamageSource::Crush => KoCause::Crushed,
            DamageSource::Fall => KoCause::Fall,
            DamageSource::ElfCollision => KoCause::Bowled,
        }
    }

    /// Indirect KOs (the projectile never touched the elf) earn [`INDIRECT_KO_BONUS`].
    pub fn is_indirect(self) -> bool {
        !matches!(self, KoCause::Direct | KoCause::Bombed)
    }

    pub fn tag(self) -> &'static str {
        match self {
            KoCause::Direct => "BONK!",
            KoCause::Bombed => "BLASTED!",
            KoCause::KegBlast => "KEG KO!",
            KoCause::Clobbered => "CLOBBERED!",
            KoCause::Crushed => "CRUSHED!",
            KoCause::Fall => "LONG FALL!",
            KoCause::Bowled => "BOWLED!",
        }
    }
}

pub fn elf_base_points(kind: ElfKind) -> u32 {
    match kind {
        ElfKind::Scout => 500,
        ElfKind::ArmoredCaptain => 750,
    }
}

/// Points for the `nth` elf (1-based) knocked out within one shot: base × n, plus the indirect bonus.
pub fn ko_points(kind: ElfKind, nth_in_shot: u32, cause: KoCause) -> u32 {
    let combo = nth_in_shot.max(1);
    let bonus = if cause.is_indirect() {
        INDIRECT_KO_BONUS
    } else {
        0
    };
    elf_base_points(kind) * combo + bonus
}

/// Popup tag for the nth KO of a shot (cause tag for the first, combo tag afterwards).
pub fn ko_tag(nth_in_shot: u32, cause: KoCause) -> &'static str {
    match nth_in_shot {
        0 | 1 => cause.tag(),
        2 => "COMBO x2",
        3 => "COMBO x3",
        4 => "COMBO x4",
        5 => "COMBO x5",
        6 => "COMBO x6",
        7 => "COMBO x7",
        _ => "MEGA COMBO",
    }
}

/// Chain bonus for the `nth` keg (1-based) detonated within one shot.
pub fn keg_chain_points(nth_in_shot: u32) -> u32 {
    KEG_CHAIN_BONUS * nth_in_shot.saturating_sub(1)
}

pub fn keg_chain_tag(nth_in_shot: u32) -> &'static str {
    match nth_in_shot {
        0 | 1 => "KEG!",
        2 => "CHAIN x2",
        3 => "CHAIN x3",
        _ => "MEGA CHAIN",
    }
}

/// What one shot achieved (live via `SiegeSim::shot_summary`, final in `SiegeEvent::ShotResolved`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ShotSummary {
    /// 1-based shot number within this attempt (0 before the first shot).
    pub shot_index: u32,
    pub ammo: Option<AmmoKind>,
    pub ability_used: bool,
    pub kos: u32,
    pub indirect_kos: u32,
    pub helmets_popped: u32,
    pub blocks_broken: u32,
    pub kegs: u32,
    /// Points earned by this shot (KOs, combos, blocks, chains).
    pub points: u32,
}

/// Optional per-fort challenge that awards the third star.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Challenge {
    /// Clear without firing an Ornament Bomb.
    NoBombs,
    /// Knock out at least `n` elves with a single shot.
    MultiKo(u8),
    /// Set off at least `n` kegs with a single shot.
    KegChain(u8),
    /// Clear using at most `n` shots.
    ShotsAtMost(u8),
}

impl Challenge {
    pub fn is_met(self, stats: &LevelStats) -> bool {
        match self {
            Challenge::NoBombs => stats.bombs_used == 0,
            Challenge::MultiKo(n) => stats.best_multi_ko >= n as u32,
            Challenge::KegChain(n) => stats.best_keg_chain >= n as u32,
            Challenge::ShotsAtMost(n) => stats.shots_fired <= n as u32,
        }
    }

    pub fn describe(self) -> String {
        match self {
            Challenge::NoBombs => "Clear without Ornament Bombs".to_string(),
            Challenge::MultiKo(n) => format!("KO {n} elves with one shot"),
            Challenge::KegChain(n) => format!("Chain {n} kegs with one shot"),
            Challenge::ShotsAtMost(n) => format!("Clear in {n} shots or fewer"),
        }
    }
}

/// Running per-attempt statistics used for challenges and results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LevelStats {
    pub shots_fired: u32,
    pub bombs_used: u32,
    pub best_multi_ko: u32,
    pub best_keg_chain: u32,
    pub indirect_kos: u32,
}

/// Star rating, pure: 0 for a defeat; 1 for clearing; +1 for clearing within par shots;
/// +1 for the fort's challenge (or, on forts without one, for beating par by a shot).
pub fn star_rating(
    victory: bool,
    shots_used: u32,
    par_shots: u32,
    challenge: Option<Challenge>,
    stats: &LevelStats,
) -> u8 {
    if !victory {
        return 0;
    }
    let mut stars = 1;
    if shots_used <= par_shots {
        stars += 1;
    }
    let third = match challenge {
        Some(c) => c.is_met(stats),
        None => shots_used < par_shots,
    };
    if third {
        stars += 1;
    }
    stars
}

/// Outcome of a fort attempt, produced by the sim on victory or defeat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelResult {
    pub victory: bool,
    /// Final score including `ammo_bonus`.
    pub score: u32,
    /// 0 on defeat, 1..=3 on victory.
    pub stars: u8,
    pub shots_used: u32,
    pub par_shots: u32,
    pub within_par: bool,
    pub challenge: Option<Challenge>,
    pub challenge_met: bool,
    /// `UNUSED_SHOT_BONUS` × unused shots (0 on defeat).
    pub ammo_bonus: u32,
    pub elves_left: u32,
    pub stats: LevelStats,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_multiplies_base_and_indirect_kos_get_a_bonus() {
        assert_eq!(ko_points(ElfKind::Scout, 1, KoCause::Direct), 500);
        assert_eq!(ko_points(ElfKind::Scout, 2, KoCause::Direct), 1000);
        assert_eq!(ko_points(ElfKind::ArmoredCaptain, 3, KoCause::Bombed), 2250);
        assert_eq!(
            ko_points(ElfKind::Scout, 1, KoCause::Crushed),
            500 + INDIRECT_KO_BONUS
        );
        assert_eq!(
            ko_points(ElfKind::Scout, 2, KoCause::Fall),
            1000 + INDIRECT_KO_BONUS
        );
        assert!(KoCause::KegBlast.is_indirect() && !KoCause::Bombed.is_indirect());
        assert_eq!(ko_tag(1, KoCause::Crushed), "CRUSHED!");
        assert_eq!(ko_tag(3, KoCause::Crushed), "COMBO x3");
        assert_eq!(keg_chain_points(1), 0);
        assert_eq!(keg_chain_points(3), 2 * KEG_CHAIN_BONUS);
    }

    #[test]
    fn star_rating_is_one_for_clear_plus_par_plus_challenge() {
        let base = LevelStats {
            shots_fired: 4,
            ..Default::default()
        };
        assert_eq!(star_rating(false, 2, 3, Some(Challenge::NoBombs), &base), 0);
        // Over par, challenge failed.
        let bombs = LevelStats {
            bombs_used: 1,
            ..base
        };
        assert_eq!(star_rating(true, 4, 3, Some(Challenge::NoBombs), &bombs), 1);
        // Over par, challenge met.
        assert_eq!(star_rating(true, 4, 3, Some(Challenge::NoBombs), &base), 2);
        // Within par, challenge failed.
        assert_eq!(star_rating(true, 3, 3, Some(Challenge::NoBombs), &bombs), 2);
        // Within par and challenge met.
        assert_eq!(star_rating(true, 3, 3, Some(Challenge::NoBombs), &base), 3);
        // No challenge: third star for beating par by a shot.
        assert_eq!(star_rating(true, 3, 3, None, &base), 2);
        assert_eq!(star_rating(true, 2, 3, None, &base), 3);
    }

    #[test]
    fn each_challenge_reads_the_right_stat() {
        let s = LevelStats {
            shots_fired: 3,
            bombs_used: 0,
            best_multi_ko: 2,
            best_keg_chain: 1,
            indirect_kos: 0,
        };
        assert!(Challenge::NoBombs.is_met(&s));
        assert!(Challenge::MultiKo(2).is_met(&s) && !Challenge::MultiKo(3).is_met(&s));
        assert!(Challenge::KegChain(1).is_met(&s) && !Challenge::KegChain(2).is_met(&s));
        assert!(Challenge::ShotsAtMost(3).is_met(&s) && !Challenge::ShotsAtMost(2).is_met(&s));
        assert!(Challenge::MultiKo(2).describe().contains('2'));
    }
}
