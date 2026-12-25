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
}

impl PerkId {
    pub const ALL: [PerkId; 10] = [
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
    ];

    pub fn name(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "Mega Split",
            PerkId::CandyRails => "Candy Guard Rails",
            PerkId::DominoFever => "Domino Fever",
            PerkId::GiantBoulder => "Giant Boulder",
            PerkId::CrackerParty => "Cracker Party",
            PerkId::BigBoom => "Big Boom",
            PerkId::TurboWax => "Turbo Hook Wax",
            PerkId::Aftershock => "Aftershock",
            PerkId::BonusRoll => "Extra Spare Ball",
            PerkId::GoldenFever => "Golden Fever",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "5x SPLIT",
            PerkId::CandyRails => "NO GUTTER",
            PerkId::DominoFever => "1.6x CHAIN",
            PerkId::GiantBoulder => "+22% SIZE",
            PerkId::CrackerParty => "+2 BOMBS",
            PerkId::BigBoom => "+40% BLAST",
            PerkId::TurboWax => "+SPIN/SPD",
            PerkId::Aftershock => "QUAKE",
            PerkId::BonusRoll => "+1 ROLL",
            PerkId::GoldenFever => "VIP GOLD",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PerkId::MegaSplit => "Triple Split spawns +2 extra balls (and other powers spawn 2 helper orbs!).",
            PerkId::CandyRails => "Bouncy candy-cane pinball rails guard every alley for bank shots.",
            PerkId::DominoFever => "Knocked elves slam into neighbors with +55% chain-reaction force.",
            PerkId::GiantBoulder => "All balls grow +22% wider and +45% heavier to bulldoze Heavy Bakers.",
            PerkId::CrackerParty => "Swaps 2 elves per rack into explosive Cracker Elves.",
            PerkId::BigBoom => "Bombs, Avalanche Slams & Cracker pops gain +40% blast radius & punch.",
            PerkId::TurboWax => "+16% throw velocity and +55% hook spin bite on every lane.",
            PerkId::Aftershock => "Every direct ball hit sends a seismic hop through nearby elves.",
            PerkId::BonusRoll => "Grants +1 extra roll per round so no lone elf escapes.",
            PerkId::GoldenFever => "Paints a VIP Golden Elf (+50 pts) and boosts Strike/Style bonuses +75%.",
        }
    }

    pub fn max_stacks(self) -> u8 {
        match self {
            PerkId::CandyRails => 1,
            PerkId::BonusRoll => 2,
            _ => 3,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerkLoadout {
    counts: [u8; 10],
    acquired_order: Vec<PerkId>,
}

impl PerkLoadout {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.counts = [0; 10];
        self.acquired_order.clear();
    }

    pub fn count(&self, perk: PerkId) -> u8 {
        self.counts[perk as usize]
    }

    pub fn add(&mut self, perk: PerkId) {
        let idx = perk as usize;
        if self.counts[idx] < perk.max_stacks() {
            self.counts[idx] += 1;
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

    pub fn has_candy_rails(&self) -> bool {
        self.count(PerkId::CandyRails) > 0
    }

    pub fn elf_chain_mult(&self) -> f32 {
        1.0 + 0.55 * (self.count(PerkId::DominoFever) as f32)
    }

    pub fn ball_radius_scale(&self) -> f32 {
        1.0 + 0.22 * (self.count(PerkId::GiantBoulder) as f32)
    }

    pub fn ball_mass_scale(&self) -> f32 {
        1.0 + 0.45 * (self.count(PerkId::GiantBoulder) as f32)
    }

    pub fn extra_crackers(&self) -> usize {
        (self.count(PerkId::CrackerParty) as usize) * 2
    }

    pub fn blast_scale(&self) -> f32 {
        1.0 + 0.40 * (self.count(PerkId::BigBoom) as f32)
    }

    pub fn speed_scale(&self) -> f32 {
        1.0 + 0.16 * (self.count(PerkId::TurboWax) as f32)
    }

    pub fn spin_scale(&self) -> f32 {
        1.0 + 0.55 * (self.count(PerkId::TurboWax) as f32)
    }

    pub fn aftershock_level(&self) -> u8 {
        self.count(PerkId::Aftershock)
    }

    pub fn max_rolls_per_round(&self) -> u8 {
        2 + self.count(PerkId::BonusRoll).min(2)
    }

    pub fn bonus_score_mult(&self) -> f32 {
        1.0 + 0.75 * (self.count(PerkId::GoldenFever) as f32)
    }

    pub fn golden_elf_count(&self) -> usize {
        self.count(PerkId::GoldenFever) as usize
    }

    /// Draft 3 distinct eligible perks for the Pro Shop screen.
    pub fn roll_shop_choices(&self, rng: &mut Rng) -> Vec<PerkId> {
        let mut pool: Vec<PerkId> = PerkId::ALL
            .into_iter()
            .filter(|&p| self.count(p) < p.max_stacks())
            .collect();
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
        loadout.add(PerkId::CandyRails); // capped at 1
        let mut rng = Rng::new(12345);
        for _ in 0..20 {
            let choices = loadout.roll_shop_choices(&mut rng);
            assert_eq!(choices.len(), 3);
            assert!(!choices.contains(&PerkId::CandyRails));
            assert_ne!(choices[0], choices[1]);
            assert_ne!(choices[1], choices[2]);
            assert_ne!(choices[0], choices[2]);
        }
    }
}
