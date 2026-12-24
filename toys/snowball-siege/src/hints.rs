//! Pure first-run coaching: which contextual hint (if any) should be on screen right now.
//!
//! [`HintDirector`] is a small state machine fed a [`HintContext`] snapshot every frame. Each
//! [`HintId`] is shown at most once per player; the "seen" set is a bitmask the app persists.
//! No browser types here, so the whole flow is tested natively.

use crate::ammo::{Ability, AmmoKind};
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
    /// Seconds the current collapse has been settling.
    pub settling_for: f32,
    pub portrait: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ActiveHint {
    id: HintId,
    age: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HintDirector {
    seen: u32,
    active: Option<ActiveHint>,
    cooldown: f32,
}

impl HintDirector {
    pub fn new(seen_mask: u32) -> Self {
        Self {
            seen: seen_mask,
            active: None,
            cooldown: 0.6,
        }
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
            SiegePhase::Aiming if c.dragging => {
                unseen(HintId::ReleaseToFire).then_some(HintId::ReleaseToFire)
            }
            SiegePhase::Aiming => {
                if unseen(HintId::DragToAim) {
                    return Some(HintId::DragToAim);
                }
                if c.wind_x.abs() > 0.3 && unseen(HintId::Wind) {
                    return Some(HintId::Wind);
                }
                if c.ammo_kinds_available > 1 && unseen(HintId::PickAmmo) {
                    return Some(HintId::PickAmmo);
                }
                if let Some(m) = c
                    .materials
                    .iter()
                    .copied()
                    .find(|m| material_tip(*m).is_some() && unseen(HintId::Material(*m)))
                {
                    return Some(HintId::Material(m));
                }
                if c.portrait && c.shots_fired >= 1 && unseen(HintId::Rotate) {
                    return Some(HintId::Rotate);
                }
                None
            }
            SiegePhase::InFlight => c
                .ability_ready
                .map(HintId::Ability)
                .filter(|id| unseen(*id)),
            SiegePhase::Settling => {
                (c.settling_for > 2.5 && unseen(HintId::FastForward)).then_some(HintId::FastForward)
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
            self.active = None;
        } else if let Some(a) = &mut self.active {
            a.age += dt;
            let relevant = Self::still_relevant(a.id, c);
            if a.age >= a.id.max_age() || (!relevant && a.age >= a.id.min_age()) {
                self.seen |= a.id.mask();
                self.active = None;
                self.cooldown = 0.9;
            } else if !relevant {
                // Overtaken by events before it could be read (e.g. the player started dragging
                // while the wind tip was fading in): drop it quietly and offer it again later.
                self.active = None;
                self.cooldown = 0.3;
            }
        }

        if self.active.is_none() && !c.modal_open {
            // Reaction hints (release, ability) ignore the cooldown: they are only useful now.
            let urgent = c.dragging || c.phase == SiegePhase::InFlight;
            if self.cooldown <= 0.0 || urgent {
                if let Some(id) = self.next_candidate(c) {
                    self.active = Some(ActiveHint { id, age: 0.0 });
                }
            }
        }
        before != (self.active.map(|a| a.id), self.seen)
    }
}

/// Short title + one sentence for a hint. `touch` picks finger wording over mouse / keyboard.
pub fn hint_text(id: HintId, touch: bool) -> (String, String) {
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
                Ability::Boost { .. } => "a burst of speed",
                Ability::Split { .. } => "to split into three",
                Ability::Detonate => "to blow it up right there",
                Ability::Dive { .. } => "to dive straight down",
                #[allow(unreachable_patterns)]
                _ => "to use its ability",
            };
            let verb = if touch { "Tap anywhere" } else { "Click or press Space" };
            return (
                format!("{}!", spec.ability_name.to_uppercase()),
                format!("{verb} while the {} is flying for {what}.", spec.name),
            );
        }
        HintId::Wind => (
            "Mind the wind",
            "The arrow up top shows this shot's wind. The dotted arc already allows for it.".to_string(),
        ),
        HintId::Material(m) => {
            let (title, body) = material_tip(m).unwrap_or(("Know your target", "Try a different ammo."));
            return (title.to_string(), body.to_string());
        }
        HintId::FastForward => (
            "In a hurry?",
            if touch {
                "Hold anywhere to fast-forward the collapse.".to_string()
            } else {
                "Hold the mouse button (or Space) to fast-forward the collapse.".to_string()
            },
        ),
        HintId::Rotate => (
            "Tip",
            "Turn your phone sideways for a bigger view of the fort.".to_string(),
        ),
    };
    (title.to_string(), body)
}

/// What a material is weak to, or `None` if there is nothing worth teaching.
pub fn material_tip(m: BlockMaterial) -> Option<(&'static str, &'static str)> {
    match m {
        BlockMaterial::Gingerbread => None,
        BlockMaterial::Ice => Some((
            "Blue = ice",
            "Ice is brittle: Snowballs and Splitters shatter it. Knock out a support and the roof follows.",
        )),
        BlockMaterial::CandyBeam => Some((
            "Striped = candy beams",
            "Candy beams shrug off snow. An Icicle snaps them.",
        )),
        BlockMaterial::FruitcakeStone => Some((
            "Dark = fruitcake stone",
            "Stone shrugs off snowballs and soaks up blasts. Dive an Icicle into it or knock out what holds it up.",
        )),
        BlockMaterial::Marshmallow => Some((
            "Pink = marshmallow",
            "Marshmallow bounces snowballs away. Icicles punch through; bombs roast it.",
        )),
        BlockMaterial::OrnamentKeg => Some((
            "Red barrels = kegs",
            "Kegs explode when hit hard and set each other off. Chain them for bonus points.",
        )),
        BlockMaterial::Bedrock => Some((
            "Snowy rock = solid",
            "Rock never breaks and shields whatever is behind it from blasts. Lob over it or drop something on top.",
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
        // Read for a couple of seconds, then the player aims: now it is remembered.
        run(&mut d, &c, 2.0);
        c.dragging = true;
        d.update(&c, 0.05);
        assert!(d.has_seen(HintId::Wind));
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
            let (title, body) = hint_text(id, true);
            assert!(!title.is_empty() && !body.is_empty());
            let (_, desk) = hint_text(id, false);
            assert!(!desk.is_empty());
        }
    }
}
