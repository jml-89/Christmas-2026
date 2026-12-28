use engine::sim::Rng;

/// Stackable Pro Shop upgrades drafted between rounds in Championship & Endless modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PerkId {
    MegaSplit = 0,
    CandyRails = 1,
    DominoFever = 2,
    GiantBoulder = 3,
    CrackerParty = 4,
    BigBoom = 5,
    TurboWax = 6,
    Aftershock = 7,
    BonusRoll = 8,
    GoldenFever = 9,
    SecondWind = 10,
    PopcornRack = 11,
    SnowballEffect = 12,
    PartingGift = 13,
}

const PERK_COUNT: usize = 14;

impl PerkId {
    pub const ALL: [PerkId; PERK_COUNT] = [
        PerkId::MegaSplit,
        PerkId::CandyRails,
        PerkId::DominoFever,
        PerkId::GiantBoulder,
        PerkId::CrackerParty,
        PerkId::BigBoom,
        PerkId::TurboWax,
        PerkId::Aftershock,
        PerkId::BonusRoll,
        PerkId::GoldenFever,
        PerkId::SecondWind,
        PerkId::PopcornRack,
        PerkId::SnowballEffect,
        PerkId::PartingGift,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "Mega Split",
            PerkId::CandyRails => "Edge Bumper Shield",
            PerkId::DominoFever => "Domino Fever",
            PerkId::GiantBoulder => "Giant Boulder",
            PerkId::CrackerParty => "Cracker Party",
            PerkId::BigBoom => "Big Boom",
            PerkId::TurboWax => "Turbo Hook Wax",
            PerkId::Aftershock => "Aftershock",
            PerkId::BonusRoll => "Extra Spare Ball",
            PerkId::GoldenFever => "Golden Fever",
            PerkId::SecondWind => "Second Wind",
            PerkId::PopcornRack => "Popcorn Rack",
            PerkId::SnowballEffect => "Snowball Effect",
            PerkId::PartingGift => "Parting Gift",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "+2 SPLIT",
            PerkId::CandyRails => "+1 SAVE",
            PerkId::DominoFever => "+30% CHAIN",
            PerkId::GiantBoulder => "+12% SIZE",
            PerkId::CrackerParty => "+1 BOMB",
            PerkId::BigBoom => "+22% BLAST",
            PerkId::TurboWax => "+SPIN/SPD",
            PerkId::Aftershock => "QUAKE",
            PerkId::BonusRoll => "+1 ROLL",
            PerkId::GoldenFever => "VIP GOLD",
            PerkId::SecondWind => "6TH TAP",
            PerkId::PopcornRack => "POP POP",
            PerkId::SnowballEffect => "GROW/HIT",
            PerkId::PartingGift => "LAST BANG",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "Triple Split spawns +2 extra orbs (and other 5th-tap powers launch 1 helper orb).",
            PerkId::CandyRails => "Grants +1 Edge-Save bounce per throw off gutters and sky-bridge cliffs.",
            PerkId::DominoFever => "Knocked elves slam into neighbors with +30% chain-reaction force.",
            PerkId::GiantBoulder => "Balls grow +12% wider and +25% heavier — cuts crosswind & Heavy Bakers.",
            PerkId::CrackerParty => "Swaps 1 elf per rack into an explosive Cracker Elf.",
            PerkId::BigBoom => "Bombs, Avalanche Slams & Cracker pops gain +22% blast radius & punch.",
            PerkId::TurboWax => "+10% throw velocity and +30% hook spin bite on dry wood & camber.",
            PerkId::Aftershock => "Hard ball hits send a tight shockwave hop through adjacent elves.",
            PerkId::BonusRoll => "Grants +1 extra roll per round (up to 3 total) for clutch spares.",
            PerkId::GoldenFever => "Paints a VIP Golden Elf (+50 pts) and boosts Strike/Style bonuses +45%.",
            PerkId::SecondWind => {
                "Your mid-roll power recharges once: tap again for a second Split, Slam, Blast or Embiggen."
            }
            PerkId::PopcornRack => {
                "Every few elves knocked over, one pops with a mini-blast. Big racks cook themselves."
            }
            PerkId::SnowballEffect => {
                "Every elf a ball touches makes that ball bigger and heavier for the rest of the roll."
            }
            PerkId::PartingGift => {
                "A ball that rolls off the back of the deck goes out with a bang into the back rows."
            }
        }
    }

    pub fn max_stacks(self) -> u8 {
        match self {
            PerkId::BonusRoll | PerkId::SecondWind => 1,
            PerkId::CandyRails | PerkId::MegaSplit => 2,
            _ => 3,
        }
    }

    /// Overkill's "no caps": the stack where another copy would stop doing anything at all, so the
    /// Pro Shop never deals a dead card.
    pub fn uncapped_max_stacks(self) -> u8 {
        match self {
            // See `max_rolls_per_round`, `power_charges` and `popcorn_every`.
            PerkId::BonusRoll | PerkId::SecondWind => 4,
            PerkId::PopcornRack => 5,
            _ => 40,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerkLoadout {
    counts: [u8; PERK_COUNT],
    acquired_order: Vec<PerkId>,
    /// Overkill mode: every perk stacks without limit.
    uncapped: bool,
}

impl PerkLoadout {
    pub fn new() -> Self {
        Self::default()
    }

    /// A loadout with no stack limits at all, for Overkill mode.
    pub fn uncapped() -> Self {
        Self {
            uncapped: true,
            ..Self::default()
        }
    }

    pub fn clear(&mut self) {
        self.counts = [0; PERK_COUNT];
        self.acquired_order.clear();
    }

    /// Whether this perk can be taken again.
    pub fn can_stack(&self, perk: PerkId) -> bool {
        let count = self.count(perk);
        if self.uncapped {
            count < perk.uncapped_max_stacks()
        } else {
            count < perk.max_stacks()
        }
    }

    pub fn count(&self, perk: PerkId) -> u8 {
        self.counts[perk as usize]
    }

    pub fn add(&mut self, perk: PerkId) {
        if self.can_stack(perk) {
            self.counts[perk as usize] += 1;
            self.acquired_order.push(perk);
        }
    }

    pub fn total_perks(&self) -> usize {
        self.acquired_order.len()
    }

    /// Returns unique perks owned alongside their stack count in acquisition order.
    pub fn summary_badges(&self) -> Vec<(PerkId, u8)> {
        let mut out = Vec::new();
        for &p in &self.acquired_order {
            if !out.iter().any(|(existing, _)| *existing == p) {
                out.push((p, self.count(p)));
            }
        }
        out
    }

    pub fn extra_split_balls(&self) -> usize {
        (self.count(PerkId::MegaSplit) as usize) * 2
    }

    /// Extra edge-save bounces per throw granted by Edge Bumper Shield!
    pub fn bonus_edge_saves(&self) -> u8 {
        self.count(PerkId::CandyRails)
    }

    pub fn elf_chain_mult(&self) -> f32 {
        1.0 + 0.30 * (self.count(PerkId::DominoFever) as f32)
    }

    pub fn ball_radius_scale(&self) -> f32 {
        1.0 + 0.12 * (self.count(PerkId::GiantBoulder) as f32)
    }

    pub fn ball_mass_scale(&self) -> f32 {
        1.0 + 0.25 * (self.count(PerkId::GiantBoulder) as f32)
    }

    pub fn extra_crackers(&self) -> usize {
        self.count(PerkId::CrackerParty) as usize
    }

    pub fn blast_scale(&self) -> f32 {
        1.0 + 0.22 * (self.count(PerkId::BigBoom) as f32)
    }

    pub fn speed_scale(&self) -> f32 {
        1.0 + 0.10 * (self.count(PerkId::TurboWax) as f32)
    }

    pub fn spin_scale(&self) -> f32 {
        1.0 + 0.30 * (self.count(PerkId::TurboWax) as f32)
    }

    pub fn aftershock_level(&self) -> u8 {
        self.count(PerkId::Aftershock)
    }

    pub fn max_rolls_per_round(&self) -> u8 {
        2 + self.count(PerkId::BonusRoll).min(4)
    }

    /// 5th-tap power charges per roll (Second Wind adds a 6th tap, and more when uncapped).
    pub fn power_charges(&self) -> u8 {
        1 + self.count(PerkId::SecondWind).min(4)
    }

    /// Popcorn Rack: every Nth elf knocked over pops (`None` without the perk).
    pub fn popcorn_every(&self) -> Option<u32> {
        match self.count(PerkId::PopcornRack) {
            0 => None,
            n => Some(7u32.saturating_sub(n as u32).max(2)),
        }
    }

    /// Snowball Effect: fraction a ball grows for every new elf it touches.
    pub fn growth_per_hit(&self) -> f32 {
        0.035 * (self.count(PerkId::SnowballEffect) as f32)
    }

    pub fn parting_gift_level(&self) -> u8 {
        self.count(PerkId::PartingGift)
    }

    pub fn bonus_score_mult(&self) -> f32 {
        1.0 + 0.45 * (self.count(PerkId::GoldenFever) as f32)
    }

    pub fn golden_elf_count(&self) -> usize {
        self.count(PerkId::GoldenFever) as usize
    }

    /// Draft 3 distinct eligible perks for the Pro Shop screen.
    pub fn roll_shop_choices(&self, rng: &mut Rng) -> Vec<PerkId> {
        let mut pool: Vec<PerkId> = PerkId::ALL.into_iter().filter(|&p| self.can_stack(p)).collect();
        if pool.is_empty() {
            pool = vec![PerkId::DominoFever, PerkId::BigBoom, PerkId::GoldenFever];
        }
        // Fisher-Yates shuffle with deterministic RNG
        for i in (1..pool.len()).rev() {
            let j = ((rng.next_u64() >> 20) as usize) % (i + 1);
            pool.swap(i, j);
        }
        pool.truncate(3);
        pool
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_choices_are_distinct_and_respect_caps() {
        let mut loadout = PerkLoadout::new();
        loadout.add(PerkId::BonusRoll); // capped at 1
        let mut rng = Rng::new(12345);
        for _ in 0..20 {
            let choices = loadout.roll_shop_choices(&mut rng);
            assert_eq!(choices.len(), 3);
            assert!(!choices.contains(&PerkId::BonusRoll));
            assert_ne!(choices[0], choices[1]);
            assert_ne!(choices[1], choices[2]);
            assert_ne!(choices[0], choices[2]);
        }
    }

    #[test]
    fn overkill_loadout_stacks_past_every_cap() {
        let mut capped = PerkLoadout::new();
        let mut wild = PerkLoadout::uncapped();
        for _ in 0..8 {
            capped.add(PerkId::GiantBoulder);
            capped.add(PerkId::SecondWind);
            wild.add(PerkId::GiantBoulder);
            wild.add(PerkId::SecondWind);
        }
        assert_eq!(capped.count(PerkId::GiantBoulder), 3);
        assert_eq!(capped.power_charges(), 2);
        assert_eq!(wild.count(PerkId::GiantBoulder), 8);
        assert!(wild.ball_radius_scale() > 1.9);
        assert_eq!(wild.power_charges(), 5);
        assert_eq!(wild.popcorn_every(), None);
        wild.add(PerkId::PopcornRack);
        assert_eq!(wild.popcorn_every(), Some(6));
    }

    /// Even uncapped, a perk stops being offered once another copy would change nothing.
    #[test]
    fn overkill_never_deals_a_dead_card() {
        for perk in [PerkId::BonusRoll, PerkId::SecondWind, PerkId::PopcornRack] {
            let mut wild = PerkLoadout::uncapped();
            let effect = |l: &PerkLoadout| (l.max_rolls_per_round(), l.power_charges(), l.popcorn_every());
            while wild.can_stack(perk) {
                let before = effect(&wild);
                wild.add(perk);
                assert_ne!(before, effect(&wild), "{perk:?} x{} did nothing", wild.count(perk));
            }
            let mut rng = Rng::new(9);
            for _ in 0..40 {
                assert!(!wild.roll_shop_choices(&mut rng).contains(&perk));
            }
        }
    }
}
