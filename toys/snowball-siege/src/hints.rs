//! Pure first-run coaching: which contextual hint (if any) should be on screen right now.
//!
//! [`HintDirector`] is a small state machine fed a [`HintContext`] snapshot every frame. Each
//! [`HintId`] is shown at most [`MAX_SHOWS`] times per player (an interrupted tip gets one more
//! chance, never more); the "seen" set is a bitmask the app persists.
//! No browser types here, so the whole flow is tested natively.

use crate::ammo::{Ability, AmmoKind, Loadout};
use crate::forts::BlockMaterial;
use crate::sim::SiegePhase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintId {
    /// Press and pull back anywhere to aim.
    DragToAim,
    /// Let go to fire (or drag back to the start to cancel).
    ReleaseToFire,
    /// The ammo rack: more than one kind is available.
    PickAmmo,
    /// Tap in flight to use this ammo's ability (shown the first time each kind flies).
    Ability(AmmoKind),
    /// The wind indicator matters.
    Wind,
    /// What this material is weak to (shown the first time a fort contains it).
    Material(BlockMaterial),
    /// Hold / tap to fast-forward a long collapse.
    FastForward,
    /// Portrait phones: landscape gives a bigger view.
    Rotate,
}

impl HintId {
    /// Stable bit index in the persisted "seen" mask.
    pub fn bit(self) -> u32 {
        match self {
            HintId::DragToAim => 0,
            HintId::ReleaseToFire => 1,
            HintId::PickAmmo => 2,
            HintId::Wind => 3,
            HintId::FastForward => 4,
            HintId::Rotate => 5,
            HintId::Ability(k) => 8 + (k.index() as u32).min(7),
            HintId::Material(m) => 16 + (m.index() as u32).min(15),
        }
    }

    fn mask(self) -> u32 {
        1u32 << self.bit()
    }

    /// Longest a hint stays up if the player neither follows nor dismisses it.
    fn max_age(self) -> f32 {
        match self {
            HintId::DragToAim | HintId::ReleaseToFire => 30.0,
            HintId::Ability(_) => 6.0,
            HintId::FastForward => 5.0,
            HintId::Rotate => 5.0,
            _ => 7.0,
        }
    }

    /// Hints about a decision are worth the player's attention before they fire.
    fn min_age(self) -> f32 {
        match self {
            HintId::DragToAim | HintId::ReleaseToFire | HintId::Ability(_) => 0.0,
            _ => 1.2,
        }
    }
}

/// Snapshot of the game the hint logic reacts to.
#[derive(Clone, Copy, Debug)]
pub struct HintContext<'a> {
    pub phase: SiegePhase,
    /// An intro / results / fort-select card is covering the game: show nothing.
    pub modal_open: bool,
    pub dragging: bool,
    pub shots_fired: u32,
    /// How many ammo kinds still have shots.
    pub ammo_kinds_available: u32,
    /// The kind in the air whose ability can still be triggered.
    pub ability_ready: Option<AmmoKind>,
    pub wind_x: f32,
    /// Materials standing in the current fort.
    pub materials: &'a [BlockMaterial],
    /// The ammunition this fort issues (tips never recommend a kind the player was not given).
    pub loadout: Loadout,
    /// Seconds the current collapse has been settling.
    pub settling_for: f32,
    pub portrait: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ActiveHint {
    id: HintId,
    age: f32,
}

/// A hint that keeps being interrupted is offered this many times at most, then counts as seen.
pub const MAX_SHOWS: u8 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct HintDirector {
    seen: u32,
    /// How many times each hint (by bit) has been put on screen this session.
    shows: [u8; 32],
    active: Option<ActiveHint>,
    cooldown: f32,
}

impl HintDirector {
    pub fn new(seen_mask: u32) -> Self {
        Self {
            seen: seen_mask,
            shows: [0; 32],
            active: None,
            cooldown: 0.6,
        }
    }

    /// The player did what `id` teaches (e.g. picked an ammo): never nag about it again.
    pub fn mark_seen(&mut self, id: HintId) {
        self.seen |= id.mask();
        if self.active.is_some_and(|a| a.id == id) {
            self.active = None;
            self.cooldown = 0.6;
        }
    }

    /// How many times `id` has been shown this session.
    pub fn shows(&self, id: HintId) -> u8 {
        self.shows[(id.bit() as usize).min(31)]
    }

    /// Bitmask to persist.
    pub fn seen_mask(&self) -> u32 {
        self.seen
    }

    pub fn has_seen(&self, id: HintId) -> bool {
        self.seen & id.mask() != 0
    }

    pub fn active(&self) -> Option<HintId> {
        self.active.map(|a| a.id)
    }

    /// Forget everything (a "replay tutorial" affordance).
    pub fn reset(&mut self) {
        self.seen = 0;
        self.shows = [0; 32];
        self.active = None;
        self.cooldown = 0.6;
    }

    /// The player tapped the hint away.
    pub fn dismiss(&mut self) {
        if let Some(a) = self.active.take() {
            self.seen |= a.id.mask();
            self.cooldown = 1.0;
        }
    }

    fn still_relevant(id: HintId, c: &HintContext) -> bool {
        let aiming = c.phase == SiegePhase::Aiming;
        match id {
            HintId::DragToAim => aiming && !c.dragging,
            HintId::ReleaseToFire => aiming && c.dragging,
            HintId::Ability(k) => c.ability_ready == Some(k),
            HintId::FastForward => c.phase == SiegePhase::Settling,
            HintId::PickAmmo | HintId::Wind | HintId::Material(_) | HintId::Rotate => aiming && !c.dragging,
        }
    }

    fn next_candidate(&self, c: &HintContext) -> Option<HintId> {
        let unseen = |id: HintId| !self.has_seen(id);
        match c.phase {
            SiegePhase::Aiming if c.dragging => unseen(HintId::ReleaseToFire).then_some(HintId::ReleaseToFire),
            SiegePhase::Aiming => {
                if unseen(HintId::DragToAim) {
                    return Some(HintId::DragToAim);
                }
                // What the fort is made of matters before the first shot: materials come first.
                if let Some(m) = c
                    .materials
                    .iter()
                    .copied()
                    .find(|m| material_tip(*m, &c.loadout).is_some() && unseen(HintId::Material(*m)))
                {
                    return Some(HintId::Material(m));
                }
                if c.wind_x.abs() > 0.3 && unseen(HintId::Wind) {
                    return Some(HintId::Wind);
                }
                if c.ammo_kinds_available > 1 && unseen(HintId::PickAmmo) {
                    return Some(HintId::PickAmmo);
                }
                if c.portrait && c.shots_fired >= 1 && unseen(HintId::Rotate) {
                    return Some(HintId::Rotate);
                }
                None
            }
            SiegePhase::InFlight => c.ability_ready.map(HintId::Ability).filter(|id| unseen(*id)),
            SiegePhase::Settling => {
                (c.settling_for > 1.2 && unseen(HintId::FastForward)).then_some(HintId::FastForward)
            }
            _ => None,
        }
    }

    /// Advance by `dt`. Returns true when the visible hint (or the seen mask) changed.
    pub fn update(&mut self, c: &HintContext, dt: f32) -> bool {
        let before = (self.active.map(|a| a.id), self.seen);
        self.cooldown = (self.cooldown - dt).max(0.0);

        if c.modal_open {
            // Cards own the screen. A hint cut short this way was not really read: show it again.
            if let Some(a) = self.active.take() {
                let n = &mut self.shows[(a.id.bit() as usize).min(31)];
                *n = n.saturating_sub(1);
            }
        } else if let Some(a) = &mut self.active {
            a.age += dt;
            let relevant = Self::still_relevant(a.id, c);
            if a.age >= a.id.max_age() || (!relevant && a.age >= a.id.min_age()) {
                self.seen |= a.id.mask();
                self.active = None;
                self.cooldown = 0.9;
            } else if !relevant {
                // Overtaken by events before it could be read (e.g. the player started dragging
                // while the wind tip was fading in): drop it quietly and offer it once more later,
                // but never more than `MAX_SHOWS` times in all.
                let id = a.id;
                if self.shows[(id.bit() as usize).min(31)] >= MAX_SHOWS {
                    self.seen |= id.mask();
                }
                self.active = None;
                self.cooldown = 0.3;
            }
        }

        if self.active.is_none() && !c.modal_open {
            // Reaction hints (release, ability) ignore the cooldown: they are only useful now.
            let urgent = c.dragging || c.phase == SiegePhase::InFlight;
            if self.cooldown <= 0.0 || urgent {
                if let Some(id) = self.next_candidate(c) {
                    let n = &mut self.shows[(id.bit() as usize).min(31)];
                    *n = n.saturating_add(1);
                    self.active = Some(ActiveHint { id, age: 0.0 });
                }
            }
        }
        before != (self.active.map(|a| a.id), self.seen)
    }
}

/// Short title + one sentence for a hint. `touch` picks finger wording over mouse / keyboard.
pub fn hint_text(id: HintId, touch: bool, loadout: &Loadout) -> (String, String) {
    let (title, body): (&str, String) = match id {
        HintId::DragToAim => (
            "Pull back to aim",
            if touch {
                "Press anywhere, drag back and down like a slingshot.".to_string()
            } else {
                "Press anywhere and drag back like a slingshot (or use the arrow keys).".to_string()
            },
        ),
        HintId::ReleaseToFire => (
            "Let go to fire",
            "Longer pull = more power. Slide back to where you started to cancel.".to_string(),
        ),
        HintId::PickAmmo => (
            "Pick your ammo",
            if touch {
                "Tap the rack below: each kind cracks different materials.".to_string()
            } else {
                "Click the rack below (or press 1-4): each kind cracks different materials.".to_string()
            },
        ),
        HintId::Ability(kind) => {
            let spec = kind.spec();
            let what = match spec.ability {
                Ability::Boost { .. } => "for a burst of speed",
                Ability::Split { .. } => "to split it into three",
                Ability::Detonate => "to blow it up right there",
                Ability::Dive { .. } => "to dive straight down",
                #[allow(unreachable_patterns)]
                _ => "to use its ability",
            };
            let verb = if touch { "Tap anywhere" } else { "Click or press Space" };
            return (
                format!("{}!", spec.ability_name.to_uppercase()),
                format!("{verb} while the {} is flying {what}.", spec.name),
            );
        }
        HintId::Wind => (
            "Mind the wind",
            "The arrow up top shows this shot's wind. The dotted arc already allows for it.".to_string(),
        ),
        HintId::Material(m) => {
            return material_tip(m, loadout)
                .map(|(t, b)| (t.to_string(), b))
                .unwrap_or(("Know your target".to_string(), "Try a different ammo.".to_string()));
        }
        HintId::FastForward => (
            "In a hurry?",
            if touch {
                "Tap SKIP (or hold anywhere) to fast-forward the collapse.".to_string()
            } else {
                "Click SKIP or hold Space to fast-forward the collapse.".to_string()
            },
        ),
        HintId::Rotate => (
            "Tip",
            "Turn your phone sideways for a bigger view of the fort.".to_string(),
        ),
    };
    (title.to_string(), body)
}

/// What a material is weak to, or `None` if there is nothing worth teaching. Only ammunition the
/// fort actually issues (`loadout`) is ever recommended.
pub fn material_tip(m: BlockMaterial, loadout: &Loadout) -> Option<(&'static str, String)> {
    let has = |k: AmmoKind| loadout.count(k) > 0;
    let (icicle, bomb, split) = (
        has(AmmoKind::Icicle),
        has(AmmoKind::OrnamentBomb),
        has(AmmoKind::Splitter),
    );
    match m {
        BlockMaterial::Gingerbread => None,
        BlockMaterial::Ice => Some((
            "Blue = ice",
            format!(
                "Ice is brittle: {} it. Knock out a support and the roof follows.",
                if split {
                    "Snowballs and Splitters shatter"
                } else {
                    "a Snowball shatters"
                }
            ),
        )),
        BlockMaterial::CandyBeam => Some((
            "Striped = candy beams",
            format!(
                "Candy beams shrug off snow. {}",
                if icicle {
                    "An Icicle snaps them."
                } else if bomb {
                    "A bomb blast snaps them."
                } else {
                    "Knock out what they rest on."
                }
            ),
        )),
        BlockMaterial::FruitcakeStone => Some((
            "Dark = fruitcake stone",
            format!(
                "Stone shrugs off snowballs and soaks up blasts. {}",
                if icicle {
                    "Dive an Icicle into it or knock out what holds it up."
                } else {
                    "Knock out what holds it up instead."
                }
            ),
        )),
        BlockMaterial::Marshmallow => Some((
            "Pink = marshmallow",
            format!(
                "Marshmallow bounces snowballs away. {}",
                match (icicle, bomb) {
                    (true, true) => "Icicles punch through; bombs roast it.",
                    (true, false) => "Icicles punch through.",
                    (false, true) => "Bombs roast it.",
                    (false, false) => "Lob over it instead.",
                }
            ),
        )),
        BlockMaterial::OrnamentKeg => Some((
            "Red barrels = kegs",
            "Kegs explode when hit hard and set each other off. Chain them for bonus points.".to_string(),
        )),
        BlockMaterial::Bedrock => Some((
            "Snowy rock = solid",
            "Rock never breaks and shields whatever is behind it from blasts. Lob over it or drop something on top."
                .to_string(),
        )),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATERIALS: [BlockMaterial; 3] = [
        BlockMaterial::Gingerbread,
        BlockMaterial::Ice,
        BlockMaterial::OrnamentKeg,
    ];

    fn ctx<'a>(phase: SiegePhase) -> HintContext<'a> {
        HintContext {
            phase,
            modal_open: false,
            dragging: false,
            shots_fired: 0,
            ammo_kinds_available: 2,
            ability_ready: None,
            wind_x: 0.0,
            materials: &MATERIALS,
            loadout: Loadout::new(3, 1, 1, 0),
            settling_for: 0.0,
            portrait: false,
        }
    }

    fn run(d: &mut HintDirector, c: &HintContext, secs: f32) {
        let steps = (secs / 0.05).ceil() as usize;
        for _ in 0..steps {
            d.update(c, 0.05);
        }
    }

    #[test]
    fn first_run_teaches_drag_then_release_then_ability() {
        let mut d = HintDirector::new(0);
        let mut c = ctx(SiegePhase::Aiming);
        run(&mut d, &c, 1.0);
        assert_eq!(d.active(), Some(HintId::DragToAim));

        // The player starts pulling: the drag hint is done, the release hint replaces it at once.
        c.dragging = true;
        d.update(&c, 0.016);
        assert!(d.has_seen(HintId::DragToAim));
        d.update(&c, 0.016);
        assert_eq!(d.active(), Some(HintId::ReleaseToFire));

        // Fired: ability hint for the kind in the air, immediately.
        c.dragging = false;
        c.phase = SiegePhase::InFlight;
        c.shots_fired = 1;
        c.ability_ready = Some(AmmoKind::Snowball);
        d.update(&c, 0.016);
        assert!(d.has_seen(HintId::ReleaseToFire));
        d.update(&c, 0.016);
        assert_eq!(d.active(), Some(HintId::Ability(AmmoKind::Snowball)));

        // Used it: gone and remembered.
        c.ability_ready = None;
        d.update(&c, 0.016);
        assert_eq!(d.active(), None);
        assert!(d.has_seen(HintId::Ability(AmmoKind::Snowball)));
    }

    #[test]
    fn every_hint_is_shown_at_most_once_and_the_mask_round_trips() {
        let mut d = HintDirector::new(0);
        let mut c = ctx(SiegePhase::Aiming);
        c.wind_x = -0.9;
        let mut shown = Vec::new();
        for _ in 0..4000 {
            d.update(&c, 0.05);
            if let Some(id) = d.active() {
                if shown.last() != Some(&id) {
                    assert!(!shown.contains(&id), "{id:?} shown twice");
                    shown.push(id);
                }
            }
        }
        assert!(shown.contains(&HintId::DragToAim));
        assert!(shown.contains(&HintId::Wind));
        assert!(shown.contains(&HintId::PickAmmo));
        assert!(shown.contains(&HintId::Material(BlockMaterial::Ice)));
        assert!(shown.contains(&HintId::Material(BlockMaterial::OrnamentKeg)));
        // Gingerbread has no tip.
        assert!(!shown.contains(&HintId::Material(BlockMaterial::Gingerbread)));

        // A returning player with the saved mask sees none of them again.
        let mut again = HintDirector::new(d.seen_mask());
        for _ in 0..600 {
            again.update(&c, 0.05);
            assert_eq!(again.active(), None);
        }
    }

    #[test]
    fn cards_suppress_hints_without_burning_them() {
        let mut d = HintDirector::new(0);
        let mut c = ctx(SiegePhase::Aiming);
        c.modal_open = true;
        run(&mut d, &c, 5.0);
        assert_eq!(d.active(), None);
        assert_eq!(d.seen_mask(), 0);
        c.modal_open = false;
        run(&mut d, &c, 1.0);
        assert_eq!(d.active(), Some(HintId::DragToAim));
        // A card opening over a visible hint hides it but it comes back afterwards.
        c.modal_open = true;
        d.update(&c, 0.05);
        assert_eq!(d.active(), None);
        assert!(!d.has_seen(HintId::DragToAim));
    }

    #[test]
    fn calm_single_ammo_forts_skip_wind_and_rack_hints() {
        let mut d = HintDirector::new(HintId::DragToAim.mask() | HintId::ReleaseToFire.mask());
        let mut c = ctx(SiegePhase::Aiming);
        c.ammo_kinds_available = 1;
        c.materials = &[BlockMaterial::Gingerbread];
        run(&mut d, &c, 20.0);
        assert_eq!(d.active(), None);
        assert!(!d.has_seen(HintId::Wind));
        assert!(!d.has_seen(HintId::PickAmmo));
    }

    #[test]
    fn interrupted_tip_is_offered_again_but_a_read_one_is_not() {
        let seen = HintId::DragToAim.mask() | HintId::ReleaseToFire.mask();
        let mut d = HintDirector::new(seen);
        let mut c = ctx(SiegePhase::Aiming);
        c.wind_x = 1.0;
        c.materials = &[BlockMaterial::Gingerbread];
        run(&mut d, &c, 0.8);
        assert_eq!(d.active(), Some(HintId::Wind));
        // Interrupted after a fraction of a second: not counted as seen.
        c.dragging = true;
        d.update(&c, 0.05);
        assert_eq!(d.active(), None);
        assert!(!d.has_seen(HintId::Wind));
        c.dragging = false;
        run(&mut d, &c, 1.0);
        assert_eq!(d.active(), Some(HintId::Wind));
        // Interrupted a second time: that was its last chance, it is never shown a third time.
        c.dragging = true;
        d.update(&c, 0.05);
        assert!(d.has_seen(HintId::Wind));
        assert_eq!(d.shows(HintId::Wind), MAX_SHOWS);
        c.dragging = false;
        for _ in 0..400 {
            d.update(&c, 0.05);
            assert_ne!(d.active(), Some(HintId::Wind));
        }
    }

    #[test]
    fn dismiss_and_fast_forward_and_bits_are_distinct() {
        let mut d = HintDirector::new(0);
        let c = ctx(SiegePhase::Aiming);
        run(&mut d, &c, 1.0);
        d.dismiss();
        assert_eq!(d.active(), None);
        assert!(d.has_seen(HintId::DragToAim));

        let mut s = ctx(SiegePhase::Settling);
        s.settling_for = 3.0;
        // (materials come first while aiming, but this is the settling phase)
        run(&mut d, &s, 1.5);
        assert_eq!(d.active(), Some(HintId::FastForward));

        let mut bits = std::collections::HashSet::new();
        let mut all = vec![
            HintId::DragToAim,
            HintId::ReleaseToFire,
            HintId::PickAmmo,
            HintId::Wind,
            HintId::FastForward,
            HintId::Rotate,
        ];
        all.extend(AmmoKind::ALL.iter().map(|k| HintId::Ability(*k)));
        all.extend(MATERIALS.iter().map(|m| HintId::Material(*m)));
        all.push(HintId::Material(BlockMaterial::Bedrock));
        for id in all {
            assert!(id.bit() < 32);
            assert!(bits.insert(id.bit()), "{id:?} shares a bit");
            let lo = Loadout::new(3, 1, 1, 1);
            let (title, body) = hint_text(id, true, &lo);
            assert!(!title.is_empty() && !body.is_empty());
            let (_, desk) = hint_text(id, false, &lo);
            assert!(!desk.is_empty());
            assert!(!body.contains("for to") && !desk.contains("for to"), "{body}");
        }
    }

    #[test]
    fn picking_ammo_retires_the_rack_hint_and_materials_come_before_it() {
        let seen = HintId::DragToAim.mask() | HintId::ReleaseToFire.mask();
        let mut d = HintDirector::new(seen);
        let c = ctx(SiegePhase::Aiming);
        run(&mut d, &c, 1.0);
        // Ice is in the fort: that is taught before the rack.
        assert_eq!(d.active(), Some(HintId::Material(BlockMaterial::Ice)));
        d.mark_seen(HintId::PickAmmo);
        let mut shown = Vec::new();
        for _ in 0..2000 {
            d.update(&c, 0.05);
            if let Some(id) = d.active() {
                shown.push(id);
            }
        }
        assert!(!shown.contains(&HintId::PickAmmo));
        // Marking the hint that is on screen takes it down at once.
        let mut e = HintDirector::new(
            seen | HintId::Material(BlockMaterial::Ice).mask() | HintId::Material(BlockMaterial::OrnamentKeg).mask(),
        );
        run(&mut e, &c, 1.0);
        assert_eq!(e.active(), Some(HintId::PickAmmo));
        e.mark_seen(HintId::PickAmmo);
        assert_eq!(e.active(), None);
    }

    #[test]
    fn no_hint_is_ever_shown_more_than_twice_however_often_it_is_interrupted() {
        let mut d = HintDirector::new(HintId::DragToAim.mask() | HintId::ReleaseToFire.mask());
        let mut c = ctx(SiegePhase::Aiming);
        c.wind_x = 1.0;
        let mut starts: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut prev = None;
        // The player drags every 0.8 s, before any tip can be read.
        for i in 0..6000 {
            c.dragging = (i % 20) >= 16;
            d.update(&c, 0.05);
            let now = d.active();
            if now != prev {
                if let Some(id) = now {
                    *starts.entry(id.bit()).or_default() += 1;
                }
                prev = now;
            }
        }
        for (bit, n) in starts {
            assert!(n <= MAX_SHOWS as u32, "hint bit {bit} was shown {n} times");
        }
    }

    #[test]
    fn material_tips_only_recommend_ammo_the_fort_issues() {
        let all = [
            BlockMaterial::Ice,
            BlockMaterial::CandyBeam,
            BlockMaterial::FruitcakeStone,
            BlockMaterial::Marshmallow,
            BlockMaterial::OrnamentKeg,
            BlockMaterial::Bedrock,
        ];
        for def in crate::forts::FORTS.iter() {
            for m in all {
                let Some((_, body)) = material_tip(m, &def.loadout) else {
                    continue;
                };
                for (kind, words) in [
                    (AmmoKind::Icicle, &["Icicle"][..]),
                    (AmmoKind::OrnamentBomb, &["bomb", "Bomb"][..]),
                    (AmmoKind::Splitter, &["Splitter"][..]),
                ] {
                    if def.loadout.count(kind) == 0 {
                        for w in words {
                            assert!(!body.contains(w), "{}: {m:?} tip mentions {w}: {body}", def.name);
                        }
                    }
                }
            }
        }
    }
}
