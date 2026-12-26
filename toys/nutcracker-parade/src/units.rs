//! The cast: Santa's toys (the player's line), the trinkets they can carry, and the Mouse
//! King's army.
//!
//! Everything here is plain data so the battle rules stay easy to read and to test. Every toy
//! has an attack, a health and exactly one trick; a trick is a trigger ("when hurt", "when the
//! toy ahead attacks", "when a friend faints"...) and an effect, and the fun is in how the
//! tricks of neighbours feed each other.

/// A toy can absorb this many copies of itself before it stops merging.
pub const MAX_COPIES: u8 = 6;
/// How many toys fit on the parade line.
pub const LINE_CAP: usize = 5;
/// The mouse line never grows past this.
pub const MOUSE_CAP: usize = 7;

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
    Doll,
    Robot,
    Horse,
    /// Never on the shelf: he hops out of a Gingerbread Cookie.
    Gingerbread,
}

impl ToyKind {
    /// The toys that can turn up on the shelf.
    pub const ALL: [ToyKind; 11] = [
        ToyKind::Soldier,
        ToyKind::Nutcracker,
        ToyKind::Cannon,
        ToyKind::Teddy,
        ToyKind::Jack,
        ToyKind::Drummer,
        ToyKind::Ballerina,
        ToyKind::Angel,
        ToyKind::Doll,
        ToyKind::Robot,
        ToyKind::Horse,
    ];
    /// Every toy that needs a model.
    pub const MODELS: [ToyKind; 12] = [
        ToyKind::Soldier,
        ToyKind::Nutcracker,
        ToyKind::Cannon,
        ToyKind::Teddy,
        ToyKind::Jack,
        ToyKind::Drummer,
        ToyKind::Ballerina,
        ToyKind::Angel,
        ToyKind::Doll,
        ToyKind::Robot,
        ToyKind::Horse,
        ToyKind::Gingerbread,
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
            ToyKind::Doll => "Nesting Doll",
            ToyKind::Robot => "Wind-up Robot",
            ToyKind::Horse => "Rocking Horse",
            ToyKind::Gingerbread => "Gingerbread Man",
        }
    }

    /// What the trick is called when it goes off.
    pub fn trick(self) -> &'static str {
        match self {
            ToyKind::Soldier => "Covering fire!",
            ToyKind::Nutcracker => "CRACK!",
            ToyKind::Cannon => "Opening salvo!",
            ToyKind::Teddy => "Big hug!",
            ToyKind::Jack => "BOING!",
            ToyKind::Drummer => "Fall in!",
            ToyKind::Ballerina => "Pirouette!",
            ToyKind::Angel => "Blessing!",
            ToyKind::Doll => "Surprise!",
            ToyKind::Robot => "Overheating!",
            ToyKind::Horse => "Giddy-up!",
            ToyKind::Gingerbread => "",
        }
    }

    /// (attack, attack per extra copy, health, health per extra copy)
    fn base(self) -> (i32, i32, i32, i32) {
        match self {
            ToyKind::Soldier => (2, 1, 3, 1),
            ToyKind::Nutcracker => (3, 1, 4, 2),
            ToyKind::Cannon => (2, 1, 3, 1),
            ToyKind::Teddy => (1, 1, 6, 2),
            ToyKind::Jack => (2, 1, 2, 1),
            ToyKind::Drummer => (1, 1, 3, 1),
            ToyKind::Ballerina => (3, 1, 4, 1),
            ToyKind::Angel => (1, 1, 3, 1),
            ToyKind::Doll => (2, 1, 4, 2),
            ToyKind::Robot => (2, 1, 5, 2),
            ToyKind::Horse => (3, 1, 5, 1),
            ToyKind::Gingerbread => (3, 0, 3, 0),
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

    pub fn atk(self) -> i32 {
        let (atk, gain, ..) = self.kind.base();
        atk + gain * self.extra()
    }

    pub fn max_hp(self) -> i32 {
        let (_, _, hp, gain) = self.kind.base();
        hp + gain * self.extra()
    }

    /// The size of the toy's trick, which grows with its stars.
    pub fn power(self) -> i32 {
        Self::power_at(self.kind, self.star())
    }

    /// The size of a `kind`'s trick at a given star.
    pub fn power_at(kind: ToyKind, star: u8) -> i32 {
        let s = star.clamp(1, 3) as usize - 1;
        match kind {
            ToyKind::Cannon => [4, 9, 15][s],
            ToyKind::Soldier => [1, 3, 5][s],
            ToyKind::Jack => [2, 4, 6][s],
            ToyKind::Gingerbread => 0,
            _ => [1, 2, 3][s],
        }
    }

    /// One line for the HUD: what this toy does at its current size.
    pub fn blurb(self) -> String {
        let p = self.power();
        match self.kind {
            ToyKind::Soldier => {
                format!("When the toy AHEAD of him attacks or does its trick, he shoots the weakest mouse for {p}")
            }
            ToyKind::Nutcracker => {
                format!("Ignores armor. Whenever ANY mouse faints while he is at the FRONT: +{p}/+{p}")
            }
            ToyKind::Cannon => format!("Start of battle: lobs {p} at the mouse at the BACK"),
            ToyKind::Teddy => format!("Each time he is hurt and still standing, he hugs the toy BEHIND him: +{p}/+{p}"),
            ToyKind::Jack => format!("When he faints: BOING! {p} to every mouse"),
            ToyKind::Drummer => format!("Start of battle: the two toys AHEAD of him get +{p}/+{p}"),
            ToyKind::Ballerina => format!(
                "After attacking she twirls to the BACK: +{p}/+{p} for her, +{}/+{} for the toy stepping up",
                2 * p,
                2 * p
            ),
            ToyKind::Angel => format!(
                "When a friend faints, the toy at the FRONT gains +{p}/+{} (one Angel at a time)",
                (p + 1) / 2
            ),
            ToyKind::Doll => {
                let times = ["once", "twice", "three times"][p as usize - 1];
                format!("When she faints a half-size doll pops out — {times}")
            }
            ToyKind::Robot => format!(
                "Hurt and still standing, or boosted by a friend, he winds up: +{} attack",
                2 * p
            ),
            ToyKind::Horse => format!("When a friend pops out mid-battle, it gets +{}/+{}", 2 * p, 2 * p),
            ToyKind::Gingerbread => "Fresh from the oven and spoiling for a fight".to_string(),
        }
    }
}

/// A trinket a toy can carry into battle. One each; a new one replaces the old.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trinket {
    Sword,
    Thimble,
    Cracker,
    Bubble,
    Cookie,
    Tinsel,
    Cocoa,
    Key,
}

/// A Thimble Guard's armor: this much comes off every hit (but a hit always does at least 1).
pub const MOUSE_ARMOR: i32 = 2;

// Trinkets grow with the toy that carries them: one entry per star of the holder. (A flat
// bonus that is a bargain on wave 3 would be a rounding error by wave 15.)
/// Thimble armor: this much comes off every hit (but a hit always does at least 1).
pub const THIMBLE_ARMOR: [i32; 3] = [2, 3, 4];
pub const SWORD_ATTACK: [i32; 3] = [3, 5, 7];
pub const CRACKER_BONUS: [i32; 3] = [8, 12, 16];
pub const COCOA_MEND: [i32; 3] = [3, 4, 5];
/// The Gingerbread Man's attack and health.
pub const COOKIE_SIZE: [i32; 3] = [3, 6, 9];

/// Look a trinket's size up for a holder with this many stars.
pub fn by_star(table: [i32; 3], star: u8) -> i32 {
    table[(star.clamp(1, 3) - 1) as usize]
}

impl Trinket {
    pub const ALL: [Trinket; 8] = [
        Trinket::Sword,
        Trinket::Thimble,
        Trinket::Cracker,
        Trinket::Bubble,
        Trinket::Cookie,
        Trinket::Tinsel,
        Trinket::Cocoa,
        Trinket::Key,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Trinket::Sword => "Peppermint Sword",
            Trinket::Thimble => "Thimble Helmet",
            Trinket::Cracker => "Party Cracker",
            Trinket::Bubble => "Bubble Wrap",
            Trinket::Cookie => "Gingerbread Cookie",
            Trinket::Tinsel => "Tinsel Whip",
            Trinket::Cocoa => "Hot Cocoa",
            Trinket::Key => "Wind-up Key",
        }
    }

    /// A word short enough for the tag under a toy.
    pub fn short(self) -> &'static str {
        match self {
            Trinket::Sword => "Sword",
            Trinket::Thimble => "Thimble",
            Trinket::Cracker => "Cracker",
            Trinket::Bubble => "Bubble",
            Trinket::Cookie => "Cookie",
            Trinket::Tinsel => "Tinsel",
            Trinket::Cocoa => "Cocoa",
            Trinket::Key => "Key",
        }
    }

    /// What the trinket does, for the shelf: sizes are listed for a 1, 2 and 3 star holder.
    pub fn blurb(self) -> &'static str {
        match self {
            Trinket::Sword => "+3 attack (+5 / +7 on a 2 / 3 star toy)",
            Trinket::Thimble => "Takes 2 less from every hit, never less than 1 (3 / 4 on a 2 / 3 star toy)",
            Trinket::Cracker => "POP! The holder's first attack each battle hits for +8 (+12 / +16 at 2 / 3 stars)",
            Trinket::Bubble => "The first hit ON the holder each battle does nothing at all",
            Trinket::Cookie => "When the holder faints a 3/3 Gingerbread Man hops in (6/6, 9/9 at 2 / 3 stars)",
            Trinket::Tinsel => "Attacks also lash the mouse behind the target for half",
            Trinket::Cocoa => "After every clash the holder mends up to 3 health (4 / 5 at 2 / 3 stars)",
            Trinket::Key => "The holder's trick goes off TWICE: the encore is one star smaller",
        }
    }

    /// What the trinket does in the hands of a toy with this many stars.
    pub fn blurb_at(self, star: u8) -> String {
        match self {
            Trinket::Sword => format!("+{} attack", by_star(SWORD_ATTACK, star)),
            Trinket::Thimble => format!(
                "Takes {} less from every hit (never less than 1)",
                by_star(THIMBLE_ARMOR, star)
            ),
            Trinket::Cracker => format!(
                "POP! Its first attack of each battle hits for +{}",
                by_star(CRACKER_BONUS, star)
            ),
            Trinket::Cookie => {
                let size = by_star(COOKIE_SIZE, star);
                format!("When it faints, a {size}/{size} Gingerbread Man hops into the gap")
            }
            Trinket::Cocoa => format!(
                "After every clash it mends up to {} health, wherever it stands",
                by_star(COCOA_MEND, star)
            ),
            Trinket::Key if star <= 1 => "Its own trick goes off TWICE".to_string(),
            Trinket::Key => format!("Its own trick goes off TWICE: the encore is {}-star size", star - 1),
            Trinket::Bubble | Trinket::Tinsel => self.blurb().to_string(),
        }
    }

    /// The bauble colour that marks a toy carrying this trinket.
    pub fn color(self) -> [f32; 3] {
        match self {
            Trinket::Sword => [1.0, 0.30, 0.34],
            Trinket::Thimble => [0.74, 0.80, 0.92],
            Trinket::Cracker => [1.0, 0.80, 0.22],
            Trinket::Bubble => [0.52, 0.90, 1.0],
            Trinket::Cookie => [0.78, 0.50, 0.24],
            Trinket::Tinsel => [0.40, 1.0, 0.56],
            Trinket::Cocoa => [0.62, 0.36, 0.26],
            Trinket::Key => [1.0, 0.56, 0.92],
        }
    }
}

/// One toy on the line together with what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub toy: Toy,
    pub trinket: Option<Trinket>,
}

impl Member {
    pub fn new(kind: ToyKind) -> Self {
        Self {
            toy: Toy::new(kind),
            trinket: None,
        }
    }

    pub fn with(kind: ToyKind, copies: u8, trinket: Option<Trinket>) -> Self {
        Self {
            toy: Toy { kind, copies },
            trinket,
        }
    }

    /// Attack as it will be in battle, trinket included.
    pub fn atk(self) -> i32 {
        self.toy.atk()
            + if self.trinket == Some(Trinket::Sword) {
                by_star(SWORD_ATTACK, self.toy.star())
            } else {
                0
            }
    }

    pub fn hp(self) -> i32 {
        self.toy.max_hp()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKind {
    Mouse,
    Pip,
    Shield,
    Slinger,
    Brute,
    Bomber,
    King,
}

impl MouseKind {
    pub const ALL: [MouseKind; 7] = [
        MouseKind::Mouse,
        MouseKind::Pip,
        MouseKind::Shield,
        MouseKind::Slinger,
        MouseKind::Brute,
        MouseKind::Bomber,
        MouseKind::King,
    ];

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
            MouseKind::Bomber => "Firecracker Mouse",
            MouseKind::King => "The Mouse King",
        }
    }

    pub fn trick(self) -> &'static str {
        match self {
            MouseKind::Slinger => "Cheese!",
            MouseKind::Brute => "Grrr!",
            MouseKind::Bomber => "BANG!",
            MouseKind::King => "To me, Pip-squeaks!",
            _ => "",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            MouseKind::Mouse => "No tricks: bites whoever is at the front",
            MouseKind::Pip => "Tiny, but somebody still has to spend a whole swing on it",
            MouseKind::Shield => "Thimble armor: takes 2 less from every hit (never less than 1)",
            MouseKind::Slinger => "When the mouse AHEAD of it attacks, pelts your BACK toy",
            MouseKind::Brute => "Every time it is hurt and survives it gets angrier: +1 attack",
            MouseKind::Bomber => "When it faints: BANG! Hurts your first two toys",
            MouseKind::King => "Sweeps your first TWO toys. When a mouse faints he whistles up a Pip-squeak (a few)",
        }
    }

    /// (attack, health, armor)
    fn base(self) -> (i32, i32, i32) {
        match self {
            MouseKind::Mouse => (2, 3, 0),
            MouseKind::Pip => (1, 1, 0),
            MouseKind::Shield => (2, 4, MOUSE_ARMOR),
            MouseKind::Slinger => (2, 2, 0),
            MouseKind::Brute => (4, 9, 0),
            MouseKind::Bomber => (2, 2, 0),
            MouseKind::King => (4, 22, 0),
        }
    }
}

/// One mouse in a wave. `tier` toughens it up as the parade goes on.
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
        let hp = self.kind.base().1;
        hp + (hp * 3 * self.tier as i32 + 5) / 10
    }

    pub fn atk(self) -> i32 {
        let atk = self.kind.base().0;
        atk + (atk * self.tier as i32 + 2) / 5
    }

    pub fn armor(self) -> i32 {
        self.kind.base().2
    }

    /// The size of the mouse's trick: the Firecracker's bang, the King's spare Pip-squeaks.
    pub fn power(self) -> i32 {
        match self.kind {
            MouseKind::Bomber => 2 + self.tier as i32 / 2,
            MouseKind::King => 3 + self.tier as i32 / 4,
            _ => 1,
        }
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
                assert!(toy.atk() > prev.atk(), "{kind:?} attack at {copies}");
                assert!(toy.power() >= prev.power());
                if toy.star() > prev.star() {
                    assert!(toy.power() > prev.power(), "{kind:?} gains no trick at {copies}");
                }
                prev = toy;
            }
        }
    }

    #[test]
    fn stars_come_at_two_and_four_copies() {
        assert_eq!([1, 2, 3, 4, MAX_COPIES].map(star_for), [1, 2, 2, 3, 3]);
    }

    #[test]
    fn every_unit_can_hurt_something() {
        // A clash always costs both sides health, which is what guarantees a battle ends.
        for kind in ToyKind::MODELS {
            assert!(Toy::new(kind).atk() >= 1 && Toy::new(kind).max_hp() >= 1);
        }
        for kind in MouseKind::ALL {
            assert!(Mouse::new(kind, 0).atk() >= 1 && Mouse::new(kind, 0).max_hp() >= 1);
        }
    }

    #[test]
    fn tiers_toughen_mice() {
        for kind in MouseKind::ALL {
            let a = Mouse::new(kind, 0);
            let b = Mouse::new(kind, 5);
            assert!(b.max_hp() > a.max_hp());
            assert!(b.atk() > a.atk());
        }
    }

    #[test]
    fn blurbs_fit_the_card() {
        for kind in ToyKind::MODELS {
            for copies in [1, 2, 4, MAX_COPIES] {
                let text = Toy { kind, copies }.blurb();
                assert!(text.len() <= 96, "{kind:?}: {text}");
            }
        }
        for t in Trinket::ALL {
            assert!(t.blurb().len() <= 84 && t.short().len() <= 7, "{t:?}");
            for star in 1..=3 {
                assert!(t.blurb_at(star).len() <= 80, "{t:?}");
            }
        }
    }

    #[test]
    fn trinkets_never_shrink_as_their_holder_grows() {
        for table in [THIMBLE_ARMOR, SWORD_ATTACK, CRACKER_BONUS, COCOA_MEND, COOKIE_SIZE] {
            assert!(table[0] < table[1] && table[1] < table[2]);
            assert_eq!(
                [0, 1, 2, 3, 9].map(|star| by_star(table, star)),
                [table[0], table[0], table[1], table[2], table[2]]
            );
        }
        // The Key's encore is never bigger than the trick itself.
        for kind in ToyKind::ALL {
            for star in 1..=3 {
                assert!(Toy::power_at(kind, star - 1) <= Toy::power_at(kind, star));
            }
        }
    }
}
