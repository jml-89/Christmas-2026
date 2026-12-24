//! The cast: Santa's toys (the player's line) and the Mouse King's army.
//!
//! Everything here is plain data so the battle maths stays easy to read and to test.

/// A toy can absorb this many copies of itself before it is "gilded" and stops merging.
pub const MAX_COPIES: u8 = 7;
/// How many toys fit on the parade line.
pub const LINE_CAP: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToyKind {
    Soldier,
    Nutcracker,
    Cannon,
    Teddy,
    Jack,
    Drummer,
    Ballerina,
    Angel,
}

impl ToyKind {
    pub const ALL: [ToyKind; 8] = [
        ToyKind::Soldier,
        ToyKind::Nutcracker,
        ToyKind::Cannon,
        ToyKind::Teddy,
        ToyKind::Jack,
        ToyKind::Drummer,
        ToyKind::Ballerina,
        ToyKind::Angel,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            ToyKind::Soldier => "Tin Soldier",
            ToyKind::Nutcracker => "Nutcracker",
            ToyKind::Cannon => "Toy Cannon",
            ToyKind::Teddy => "Teddy Bear",
            ToyKind::Jack => "Jack-in-the-Box",
            ToyKind::Drummer => "Drummer Boy",
            ToyKind::Ballerina => "Ballerina",
            ToyKind::Angel => "Tree Angel",
        }
    }

    /// (hp, hp per extra copy, attack, attack per extra copy, beats between actions)
    fn base(self) -> (i32, i32, i32, i32, u8) {
        match self {
            ToyKind::Soldier => (7, 3, 2, 1, 2),
            ToyKind::Nutcracker => (10, 4, 4, 2, 3),
            ToyKind::Cannon => (6, 3, 4, 2, 4),
            ToyKind::Teddy => (13, 6, 1, 1, 2),
            ToyKind::Jack => (5, 2, 3, 1, 2),
            ToyKind::Drummer => (6, 3, 0, 0, 0),
            ToyKind::Ballerina => (7, 3, 1, 0, 1),
            ToyKind::Angel => (5, 2, 0, 0, 3),
        }
    }
}

pub fn star_for(copies: u8) -> u8 {
    match copies {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 3,
    }
}

/// A toy on the player's line. `copies` counts how many of that toy have been merged into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toy {
    pub kind: ToyKind,
    pub copies: u8,
}

impl Toy {
    pub fn new(kind: ToyKind) -> Self {
        Self { kind, copies: 1 }
    }

    pub fn star(self) -> u8 {
        star_for(self.copies)
    }

    fn extra(self) -> i32 {
        self.copies.saturating_sub(1) as i32
    }

    pub fn max_hp(self) -> i32 {
        let (hp, gain, ..) = self.kind.base();
        hp + gain * self.extra()
    }

    pub fn atk(self) -> i32 {
        let (_, _, atk, gain, _) = self.kind.base();
        atk + gain * self.extra()
    }

    pub fn cadence(self) -> u8 {
        self.kind.base().4
    }

    /// From how many slots back this toy can still reach the front mouse (0 = fires from anywhere).
    pub fn reach(self) -> usize {
        match self.kind {
            ToyKind::Soldier => 1 + self.star() as usize,
            ToyKind::Ballerina | ToyKind::Nutcracker | ToyKind::Jack => 2,
            ToyKind::Cannon | ToyKind::Angel | ToyKind::Drummer => 0,
            _ => 1,
        }
    }

    /// The size of the toy's special trick: aura, padding, heal, explosion or spin-up cap.
    pub fn power(self) -> i32 {
        let c = self.copies as i32;
        match self.kind {
            ToyKind::Drummer => [1, 2, 4][self.star() as usize - 1],
            ToyKind::Teddy => self.star() as i32,
            ToyKind::Angel => 2 + c,
            ToyKind::Jack => 3 + 2 * c,
            ToyKind::Ballerina => 2 + c,
            _ => 0,
        }
    }

    /// One line for the HUD: what this toy does at its current size.
    pub fn blurb(self) -> String {
        let (atk, p) = (self.atk(), self.power());
        match self.kind {
            ToyKind::Soldier => format!(
                "Fires {atk} at the front mouse every 2 beats, from the first {} slots",
                self.reach()
            ),
            ToyKind::Nutcracker => {
                let extra = match self.star() {
                    1 => "",
                    2 => " and breaks it for good",
                    _ => ", breaks it and stuns",
                };
                format!("CRACK! {atk} every 3 beats from the first 2 slots. Ignores armor{extra}")
            }
            ToyKind::Cannon => {
                let extra = match self.star() {
                    1 => "",
                    2 => ", half to the next",
                    _ => " AND the next one",
                };
                format!("Lobs {atk} at the BACK mouse every 4 beats{extra}. Ignores armor")
            }
            ToyKind::Teddy => format!("Big and soft: shrugs {p} off every hit. Swats for {atk} at the front"),
            ToyKind::Jack => format!("Bops for {atk} from the first 2 slots. When he breaks: BOING! {p} to the first 3 mice"),
            ToyKind::Drummer => {
                format!("No attack. Toys next to him hit +{p}. While he stands your drum rests 2 beats, not 3")
            }
            ToyKind::Ballerina => format!(
                "Twirls every beat from the first 2 slots: 1, 2, 3… up to {} damage",
                1 + p
            ),
            ToyKind::Angel => format!("Every 3 beats mends {p} on your most battered toy"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKind {
    Mouse,
    Pip,
    Shield,
    Slinger,
    Brute,
    King,
}

impl MouseKind {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            MouseKind::Mouse => "Mouse Trooper",
            MouseKind::Pip => "Pip-squeak",
            MouseKind::Shield => "Thimble Guard",
            MouseKind::Slinger => "Cheese Slinger",
            MouseKind::Brute => "Sewer Rat",
            MouseKind::King => "The Mouse King",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            MouseKind::Mouse => "Mouse Troopers bite the front toy",
            MouseKind::Pip => "Pip-squeaks nibble every beat, two at a time — soak them up or blow them up",
            MouseKind::Shield => "Thimble Guards shrug 2 off every hit — crack them or shell them",
            MouseKind::Slinger => "Cheese Slingers pelt your BACK toy — shell them or guard the rear",
            MouseKind::Brute => "The Sewer Rat hits like a brick every 3 beats",
            MouseKind::King => "The Mouse King sweeps your front two toys and whistles up troopers to hide behind",
        }
    }

    /// (hp, attack, cadence, armor)
    fn base(self) -> (i32, i32, u8, i32) {
        match self {
            MouseKind::Mouse => (5, 2, 2, 0),
            MouseKind::Pip => (2, 1, 1, 0),
            MouseKind::Shield => (7, 2, 2, 2),
            MouseKind::Slinger => (4, 2, 3, 0),
            MouseKind::Brute => (22, 6, 3, 0),
            MouseKind::King => (60, 3, 3, 1),
        }
    }

    pub fn reach(self) -> usize {
        match self {
            MouseKind::Pip => 2,
            MouseKind::Slinger => 0,
            MouseKind::King => 3,
            _ => 1,
        }
    }
}

/// One mouse in a wave. `tier` toughens it up for the endless parade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub tier: u8,
}

impl Mouse {
    pub fn new(kind: MouseKind, tier: u8) -> Self {
        Self { kind, tier }
    }

    pub fn max_hp(self) -> i32 {
        let hp = self.kind.base().0;
        hp + (hp * 3 * self.tier as i32 + 5) / 10
    }

    pub fn atk(self) -> i32 {
        let atk = self.kind.base().1;
        atk + (atk * self.tier as i32 + 2) / 4
    }

    pub fn cadence(self) -> u8 {
        self.kind.base().2
    }

    pub fn armor(self) -> i32 {
        self.kind.base().3 + if self.kind == MouseKind::Shield { self.tier as i32 / 3 } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_always_make_a_toy_stronger() {
        for kind in ToyKind::ALL {
            let mut prev = Toy::new(kind);
            for copies in 2..=MAX_COPIES {
                let toy = Toy { kind, copies };
                assert!(toy.max_hp() > prev.max_hp(), "{kind:?} hp at {copies}");
                assert!(toy.atk() >= prev.atk());
                assert!(toy.power() >= prev.power());
                assert!(
                    toy.atk() > prev.atk() || toy.power() > prev.power() || toy.star() == prev.star(),
                    "{kind:?} gains nothing but hp at {copies}"
                );
                prev = toy;
            }
        }
    }

    #[test]
    fn stars_come_at_two_and_four_copies() {
        assert_eq!([1, 2, 3, 4, 7].map(star_for), [1, 2, 2, 3, 3]);
    }

    #[test]
    fn tiers_toughen_mice() {
        for kind in [MouseKind::Mouse, MouseKind::Pip, MouseKind::Brute, MouseKind::King] {
            let a = Mouse::new(kind, 0);
            let b = Mouse::new(kind, 4);
            assert!(b.max_hp() > a.max_hp());
            assert!(b.atk() >= a.atk());
        }
    }

    #[test]
    fn blurbs_fit_the_banner() {
        for kind in ToyKind::ALL {
            for copies in [1, 2, 4, MAX_COPIES] {
                let text = Toy { kind, copies }.blurb();
                assert!(text.len() <= 96, "{kind:?}: {text}");
            }
        }
    }
}
