//! Ammo kinds, their tuning table and per-fort loadouts (pure data, no physics).
//!
//! Every place in the sim that used to `match` on [`AmmoKind`] now reads an [`AmmoSpec`] obtained
//! from [`AmmoKind::spec`], so adding or retuning an ammo type is a one-table change.

use crate::forts::BlockMaterial;

/// Number of selectable ammo kinds (length of [`AmmoKind::ALL`] and of [`Loadout::counts`]).
pub const AMMO_KINDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmmoKind {
    /// Generalist. Tap in flight: one speed boost.
    Snowball = 0,
    /// Tap in flight: splits into three small balls in a fan. Great vs ice and exposed elves, weak vs stone.
    Splitter = 1,
    /// Explodes on contact, on tap, or when it would otherwise be wasted.
    OrnamentBomb = 2,
    /// Heavy piercing roof-breaker. Tap in flight: steep dive.
    Icicle = 3,
}

/// What a tap does while the projectile is in flight (see `SiegeSim::trigger_ability`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ability {
    /// A dart along the current heading: speed is multiplied by `mult`, raised to at least
    /// `min_speed` and capped at `max_speed`, so the rest of the flight is fast and nearly flat
    /// (under overhangs, through gaps) and hits harder.
    Boost {
        mult: f32,
        min_speed: f32,
        max_speed: f32,
    },
    /// Replace the projectile by `count` fragments fanned `fan_rad` apart around the current heading.
    Split { count: u8, fan_rad: f32 },
    /// Explode right here.
    Detonate,
    /// Redirect the velocity to `angle_rad` below the horizon (keeping heading; the Icicle's is
    /// within a couple of degrees of straight down), at least `min_speed`.
    Dive { angle_rad: f32, min_speed: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlastSpec {
    pub radius: f32,
    /// Impulse scale (N·s at the centre); the resulting velocity change is capped by the sim.
    pub force: f32,
    /// Block damage at the centre (scaled by falloff and the material's `blast_dmg_mult`).
    pub block_dmg: f32,
    /// Elf damage at the centre (scaled by falloff).
    pub elf_dmg: f32,
}

/// Blast of a thrown Ornament Bomb.
pub const BOMB_BLAST: BlastSpec = BlastSpec {
    radius: 3.0,
    force: 27.0,
    block_dmg: 54.0,
    elf_dmg: 62.0,
};

/// The burst of shards where a *dived* Icicle's dive ends (see `Ability::Dive`): small, but
/// enough to knock out a scout standing next to it.
pub const DIVE_SHATTER: BlastSpec = BlastSpec {
    radius: 1.7,
    force: 8.0,
    block_dmg: 8.0,
    elf_dmg: 50.0,
};
/// A dived Icicle shatters once something has slowed it below this speed (m/s).
pub const DIVE_SHATTER_SPEED: f32 = 7.0;

/// Blast of a fort Ornament Keg (deliberately smaller than the thrown bomb).
pub const KEG_BLAST: BlastSpec = BlastSpec {
    radius: 2.45,
    force: 22.0,
    block_dmg: 46.0,
    elf_dmg: 52.0,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmmoSpec {
    pub kind: AmmoKind,
    pub name: &'static str,
    pub short_name: &'static str,
    /// One-line tactical role for menus/tooltips.
    pub role: &'static str,
    /// Name of the tap ability for the HUD prompt.
    pub ability_name: &'static str,
    pub ability: Ability,
    pub radius: f32,
    pub mass: f32,
    /// Block damage per m/s of normal impact speed (before the per-material multiplier).
    pub block_dmg_per_mps: f32,
    /// Elf damage per m/s of normal impact speed.
    pub elf_dmg_per_mps: f32,
    /// Damage multiplier per [`BlockMaterial`] (indexed by `BlockMaterial::index`).
    pub vs_material: [f32; BlockMaterial::COUNT],
    /// Fraction of its velocity the projectile keeps after shattering a block.
    pub shatter_keep: f32,
    /// How many blocks it may shatter at `shatter_keep` before it is spent (then it keeps 25%).
    pub max_pierce: u8,
    /// Lower bound of the bounce restitution against blocks (the block material may raise it).
    pub min_restitution: f32,
    /// If true the material's restitution is ignored (no marshmallow trampoline).
    pub ignores_bounce: bool,
    /// Multiplier on the wind acceleration.
    pub wind_scale: f32,
    /// Linear air drag (1/s).
    pub drag: f32,
    /// Contact / tap explosion.
    pub blast: Option<BlastSpec>,
}

//                                   Ginger  Ice   Candy Stone Marsh  Keg  Bedrock
const VS_SNOWBALL: [f32; 7] = [1.00, 1.90, 0.90, 0.30, 0.15, 0.60, 0.0];
const VS_SPLITTER: [f32; 7] = [0.80, 1.90, 0.70, 0.22, 0.12, 0.70, 0.0];
const VS_FRAGMENT: [f32; 7] = [0.55, 2.60, 0.45, 0.12, 0.10, 1.00, 0.0];
const VS_BOMB: [f32; 7] = [0.0; 7];
const VS_ICICLE: [f32; 7] = [1.30, 2.00, 1.90, 1.70, 3.20, 1.50, 0.0];

const SNOWBALL: AmmoSpec = AmmoSpec {
    kind: AmmoKind::Snowball,
    name: "Snowball",
    short_name: "Snow",
    role: "Generalist: cracks ice and gingerbread, bonks elves. Tap for a fast, flat dart.",
    ability_name: "Boost",
    ability: Ability::Boost {
        mult: 1.5,
        min_speed: 21.0,
        max_speed: 32.0,
    },
    radius: 0.42,
    mass: 1.3,
    block_dmg_per_mps: 3.2,
    elf_dmg_per_mps: 2.6,
    vs_material: VS_SNOWBALL,
    shatter_keep: 0.22,
    max_pierce: 1,
    min_restitution: 0.18,
    ignores_bounce: false,
    wind_scale: 1.0,
    drag: 0.026,
    blast: None,
};

const SPLITTER: AmmoSpec = AmmoSpec {
    kind: AmmoKind::Splitter,
    name: "Splitter",
    short_name: "Split",
    role: "Splits into three on tap (or on impact): shreds ice and exposed elves, useless on stone.",
    ability_name: "Split",
    ability: Ability::Split {
        count: 3,
        fan_rad: 0.20,
    },
    radius: 0.36,
    mass: 1.1,
    block_dmg_per_mps: 2.4,
    elf_dmg_per_mps: 2.2,
    vs_material: VS_SPLITTER,
    shatter_keep: 0.25,
    max_pierce: 1,
    min_restitution: 0.18,
    ignores_bounce: false,
    wind_scale: 1.0,
    drag: 0.026,
    blast: None,
};

/// Spec of one Splitter fragment (not selectable; produced by the Split ability).
pub const SPLITTER_FRAGMENT: AmmoSpec = AmmoSpec {
    kind: AmmoKind::Splitter,
    name: "Splitter shard",
    short_name: "Shard",
    role: "",
    ability_name: "",
    ability: Ability::Split {
        count: 0,
        fan_rad: 0.0,
    },
    radius: 0.24,
    mass: 0.4,
    block_dmg_per_mps: 1.5,
    elf_dmg_per_mps: 2.3,
    vs_material: VS_FRAGMENT,
    shatter_keep: 0.45,
    max_pierce: 1,
    min_restitution: 0.18,
    ignores_bounce: false,
    wind_scale: 1.0,
    drag: 0.026,
    blast: None,
};

const ORNAMENT_BOMB: AmmoSpec = AmmoSpec {
    kind: AmmoKind::OrnamentBomb,
    name: "Ornament Bomb",
    short_name: "Bomb",
    role: "Area blast: roasts marshmallow, cracks stone, sets off kegs.",
    ability_name: "Detonate",
    ability: Ability::Detonate,
    radius: 0.37,
    mass: 1.2,
    block_dmg_per_mps: 0.0,
    elf_dmg_per_mps: 0.0,
    vs_material: VS_BOMB,
    shatter_keep: 0.0,
    max_pierce: 0,
    min_restitution: 0.18,
    ignores_bounce: false,
    wind_scale: 1.0,
    drag: 0.026,
    blast: Some(BOMB_BLAST),
};

const ICICLE: AmmoSpec = AmmoSpec {
    kind: AmmoKind::Icicle,
    name: "Icicle",
    short_name: "Icicle",
    role: "Heavy piercer: punches through marshmallow and beams. Tap to dive straight down through stone.",
    ability_name: "Dive",
    ability: Ability::Dive {
        angle_rad: 1.535,
        min_speed: 19.0,
    },
    radius: 0.27,
    mass: 2.4,
    block_dmg_per_mps: 5.0,
    elf_dmg_per_mps: 3.4,
    vs_material: VS_ICICLE,
    shatter_keep: 0.80,
    max_pierce: 3,
    min_restitution: 0.05,
    ignores_bounce: true,
    wind_scale: 0.6,
    drag: 0.018,
    blast: None,
};

impl AmmoKind {
    pub const ALL: [AmmoKind; AMMO_KINDS] = [
        AmmoKind::Snowball,
        AmmoKind::Splitter,
        AmmoKind::OrnamentBomb,
        AmmoKind::Icicle,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Option<AmmoKind> {
        Self::ALL.get(idx).copied()
    }

    /// The single tuning table for this ammo kind.
    pub const fn spec(self) -> &'static AmmoSpec {
        match self {
            AmmoKind::Snowball => &SNOWBALL,
            AmmoKind::Splitter => &SPLITTER,
            AmmoKind::OrnamentBomb => &ORNAMENT_BOMB,
            AmmoKind::Icicle => &ICICLE,
        }
    }
}

/// Slowest and fastest catapult muzzle speeds (m/s).
pub const LAUNCH_SPEED_MIN: f32 = 12.8;
pub const LAUNCH_SPEED_MAX: f32 = 23.8;

/// Catapult muzzle speed (m/s) for a normalised power in `[0, 1]`; identical for every ammo kind so
/// the player's sense of range carries over between them.
///
/// The mapping is linear in speed *squared*, i.e. (drag aside) linear in range: every percent of
/// power moves the landing point by about the same distance (~0.3 m at 45 degrees), with 0% landing
/// just short of the nearest fort and 100% just past the farthest, so the whole bar is usable.
#[inline]
pub fn launch_speed(power: f32) -> f32 {
    let (lo, hi) = (
        LAUNCH_SPEED_MIN * LAUNCH_SPEED_MIN,
        LAUNCH_SPEED_MAX * LAUNCH_SPEED_MAX,
    );
    (lo + power.clamp(0.0, 1.0) * (hi - lo)).sqrt()
}

/// Explicit per-fort ammunition: how many shots of each kind the player gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Loadout {
    pub counts: [u8; AMMO_KINDS],
}

impl Loadout {
    pub const fn new(snowballs: u8, splitters: u8, bombs: u8, icicles: u8) -> Self {
        Self {
            counts: [snowballs, splitters, bombs, icicles],
        }
    }

    #[inline]
    pub fn count(&self, kind: AmmoKind) -> u8 {
        self.counts[kind.index()]
    }

    pub fn total(&self) -> u32 {
        self.counts.iter().map(|&c| c as u32).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Consume one shot of `kind`; returns false (and changes nothing) if the slot is empty.
    pub fn take(&mut self, kind: AmmoKind) -> bool {
        let c = &mut self.counts[kind.index()];
        if *c == 0 {
            false
        } else {
            *c -= 1;
            true
        }
    }

    /// First kind with shots left, in `AmmoKind::ALL` order.
    pub fn first_available(&self) -> Option<AmmoKind> {
        AmmoKind::ALL.into_iter().find(|&k| self.count(k) > 0)
    }

    /// Next kind with shots left after `current` (wrapping; returns `current` if it is the only one,
    /// `None` if the loadout is empty).
    pub fn next_available(&self, current: AmmoKind) -> Option<AmmoKind> {
        (1..=AMMO_KINDS)
            .map(|step| AmmoKind::ALL[(current.index() + step) % AMMO_KINDS])
            .find(|&k| self.count(k) > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_table_is_consistent_and_roles_are_distinct() {
        for kind in AmmoKind::ALL {
            let s = kind.spec();
            assert_eq!(s.kind, kind);
            assert!(s.radius > 0.1 && s.mass > 0.1);
            assert_eq!(AmmoKind::from_index(kind.index()), Some(kind));
        }
        let stone = BlockMaterial::FruitcakeStone.index();
        let ice = BlockMaterial::Ice.index();
        let dmg = |s: &AmmoSpec, m: usize| s.block_dmg_per_mps * s.vs_material[m];
        // Icicle is the stone breaker; Splitter fragments are the ice shredders and hopeless on stone.
        assert!(dmg(AmmoKind::Icicle.spec(), stone) > 5.0 * dmg(AmmoKind::Snowball.spec(), stone));
        assert!(dmg(&SPLITTER_FRAGMENT, stone) < 0.3 * dmg(AmmoKind::Snowball.spec(), stone));
        assert!(3.0 * dmg(&SPLITTER_FRAGMENT, ice) > dmg(AmmoKind::Snowball.spec(), ice));
        // Only the bomb explodes; only the icicle keeps most of its momentum through a shatter.
        assert!(AmmoKind::OrnamentBomb.spec().blast.is_some());
        assert!(
            AmmoKind::ALL
                .iter()
                .filter(|k| k.spec().blast.is_some())
                .count()
                == 1
        );
        assert!(AmmoKind::Icicle.spec().shatter_keep > 0.7);
        assert!(AmmoKind::Snowball.spec().shatter_keep < 0.4);
        // The plain snowball is no longer heavier than the masonry it hits.
        assert!(AmmoKind::Snowball.spec().mass <= 3.5);
    }

    #[test]
    fn loadout_take_refuses_empty_slots_and_cycles_available_kinds() {
        let mut l = Loadout::new(1, 0, 1, 0);
        assert_eq!(l.total(), 2);
        assert!(!l.take(AmmoKind::Splitter));
        assert_eq!(
            l.next_available(AmmoKind::Snowball),
            Some(AmmoKind::OrnamentBomb)
        );
        assert_eq!(
            l.next_available(AmmoKind::OrnamentBomb),
            Some(AmmoKind::Snowball)
        );
        assert!(l.take(AmmoKind::Snowball));
        assert!(!l.take(AmmoKind::Snowball));
        assert_eq!(l.first_available(), Some(AmmoKind::OrnamentBomb));
        assert_eq!(
            l.next_available(AmmoKind::OrnamentBomb),
            Some(AmmoKind::OrnamentBomb)
        );
        assert!(l.take(AmmoKind::OrnamentBomb));
        assert!(l.is_empty());
        assert_eq!(l.next_available(AmmoKind::Snowball), None);
    }
}
