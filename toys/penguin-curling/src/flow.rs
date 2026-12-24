//! Pure-Rust match mode selection and 2-player hot-seat turn handoff flow.
//! Kept free of `web_sys` so all state transitions and tactical callouts can be unit-tested natively.

use crate::ai::Skill;
use crate::sim::{CurlingSim, REGULATION_ENDS, STONES_PER_TEAM, Team};

/// Minimum time (ms) a hot-seat handoff card must stay visible before a tap/Space can dismiss it,
/// preventing leftover rapid-sweep taps from accidentally skipping the incoming player's turn card.
pub const HANDOFF_GUARD_MS: f64 = 380.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    CpuRookie,
    CpuChampion,
    TwoPlayer,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::CpuRookie => "1P • Rookie CPU",
            Mode::CpuChampion => "1P • Champ CPU",
            Mode::TwoPlayer => "2P Hot-Seat",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Mode::CpuRookie => "1P Rookie",
            Mode::CpuChampion => "1P Champ",
            Mode::TwoPlayer => "2P",
        }
    }

    pub fn skill(self) -> Option<Skill> {
        match self {
            Mode::CpuRookie => Some(Skill::Rookie),
            Mode::CpuChampion => Some(Skill::Champion),
            Mode::TwoPlayer => None,
        }
    }

    pub fn is_two_player(self) -> bool {
        matches!(self, Mode::TwoPlayer)
    }

    pub fn storage_tag(self) -> &'static str {
        match self {
            Mode::CpuRookie => "rookie",
            Mode::CpuChampion => "champion",
            Mode::TwoPlayer => "two-player",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Mode> {
        [Mode::CpuRookie, Mode::CpuChampion, Mode::TwoPlayer]
            .into_iter()
            .find(|m| m.storage_tag() == tag)
    }
}

/// Content shown on the 2-player hot-seat pass-and-play card before the next player's aim begins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffCard {
    pub team: Team,
    pub stone_number: u8,
    pub total_stones: u8,
    pub end_index: usize,
    pub is_extra_end: bool,
    pub has_hammer: bool,
    pub is_final_stone: bool,
    pub is_new_end: bool,
    pub eyebrow: String,
    pub headline: String,
    pub callout: String,
}

/// Build the tactical pass-and-play card for the current thrower in `sim`.
pub fn build_handoff_card(sim: &CurlingSim, is_new_end: bool) -> HandoffCard {
    let team = sim.current;
    let total_stones = STONES_PER_TEAM;
    let left = sim.stones_left[team.index()];
    let stone_number = total_stones.saturating_sub(left).saturating_add(1).min(total_stones);
    let end_index = sim.end_index();
    let is_extra_end = sim.is_extra_end();
    let has_hammer = sim.hammer == team;
    let is_final_stone = sim.stones_left[0] as u16 + sim.stones_left[1] as u16 == 1;

    let end_tag = if is_extra_end {
        "EXTRA END".to_string()
    } else {
        format!("END {}/{}", end_index + 1, REGULATION_ENDS)
    };

    let eyebrow = if is_final_stone && has_hammer {
        format!("{end_tag} • HAMMER — FINAL STONE")
    } else if is_extra_end && is_new_end {
        "EXTRA END • SUDDEN DEATH".to_string()
    } else if is_new_end {
        format!("{end_tag} • FIRST STONE")
    } else {
        format!("{end_tag} • PASS THE SCREEN")
    };

    let headline = format!("{}'S TURN", team.name().to_uppercase());

    let house = sim.house_count();
    let snowmen = sim.active_snowmen();
    let callout = if is_final_stone && has_hammer {
        match house.winner {
            Some(w) if w == team => {
                format!(
                    "You already lie {} — draw for another or guard the win!",
                    house.points
                )
            }
            Some(rival) => {
                format!(
                    "{} lies {} — last stone to steal the house!",
                    rival.name(),
                    house.points
                )
            }
            None => "House is wide open — drop it in the rings to score!".to_string(),
        }
    } else if is_new_end && snowmen > 0 {
        if snowmen == 1 {
            "Fresh ice with a grumpy snowman in the lane — curl around or blast it!".to_string()
        } else {
            format!("Fresh ice with {snowmen} grumpy snowmen guarding the house!")
        }
    } else {
        match house.winner {
            Some(w) if w == team => {
                if left == 1 {
                    format!(
                        "{} lies {} — final stone to lock it down!",
                        team.name(),
                        house.points
                    )
                } else {
                    format!(
                        "{} lies {} — guard the button or pile on!",
                        team.name(),
                        house.points
                    )
                }
            }
            Some(rival) => {
                format!(
                    "{} lies {} — draw closer or smash a takeout!",
                    rival.name(),
                    house.points
                )
            }
            None if is_new_end => {
                if has_hammer {
                    "Clean ice — you hold the Hammer this end!".to_string()
                } else {
                    format!(
                        "Clean ice — {} holds Hammer. Set the pace!",
                        sim.hammer.name()
                    )
                }
            }
            None => "House is wide open — draw right onto the button!".to_string(),
        }
    };

    HandoffCard {
        team,
        stone_number,
        total_stones,
        end_index,
        is_extra_end,
        has_hammer,
        is_final_stone,
        is_new_end,
        eyebrow,
        headline,
        callout,
    }
}

/// Manages start/mode-selection visibility and 2-player hot-seat turn handoff gating.
#[derive(Clone, Debug)]
pub struct MatchFlow {
    pub menu_open: bool,
    pub has_started: bool,
    pub handoff: Option<HandoffCard>,
    handoff_opened_ms: f64,
    next_2p_hammer: Team,
    next_1p_hammer: Team,
}

impl Default for MatchFlow {
    fn default() -> Self {
        Self::new()
    }
}

impl MatchFlow {
    pub fn new() -> Self {
        Self {
            menu_open: true,
            has_started: false,
            handoff: None,
            handoff_opened_ms: 0.0,
            next_2p_hammer: Team::Blue,
            // Last stone scores most ends, so the human (Red) opens with it against the CPU.
            next_1p_hammer: Team::Red,
        }
    }

    pub fn open_menu(&mut self) {
        self.menu_open = true;
    }

    /// Close the menu without restarting, only allowed when a match is already underway.
    pub fn resume_match(&mut self) -> bool {
        if self.has_started && self.menu_open {
            self.menu_open = false;
            true
        } else {
            false
        }
    }

    /// Starting hammer for a new match. It alternates from match to match so neither side is
    /// stuck always throwing first: Blue opens with it in 2-player, the human (Red) against the
    /// CPU.
    pub fn take_starting_hammer(&mut self, mode: Mode) -> Team {
        let next = if mode.is_two_player() {
            &mut self.next_2p_hammer
        } else {
            &mut self.next_1p_hammer
        };
        let h = *next;
        *next = h.other();
        h
    }

    /// Peek which team will get Hammer in the next match against the CPU.
    pub fn upcoming_1p_hammer(&self) -> Team {
        self.next_1p_hammer
    }

    /// Peek which team will get Hammer on the next 2-player rematch.
    pub fn upcoming_2p_hammer(&self) -> Team {
        self.next_2p_hammer
    }

    /// Mark that a fresh match has begun and prepare the opening handoff if in 2-player mode.
    pub fn start_match(&mut self, mode: Mode, sim: &CurlingSim, now_ms: f64) {
        self.menu_open = false;
        self.has_started = true;
        self.handoff = None;
        if mode.is_two_player() {
            self.trigger_handoff(sim, true, now_ms);
        }
    }

    /// Open a pass-and-play turn card in 2-player mode.
    pub fn trigger_handoff(&mut self, sim: &CurlingSim, is_new_end: bool, now_ms: f64) {
        self.handoff = Some(build_handoff_card(sim, is_new_end));
        self.handoff_opened_ms = now_ms;
    }

    pub fn clear_handoff(&mut self) {
        self.handoff = None;
    }

    pub fn is_handoff_active(&self) -> bool {
        self.handoff.is_some()
    }

    pub fn can_dismiss_handoff(&self, now_ms: f64) -> bool {
        self.handoff.is_some() && (now_ms - self.handoff_opened_ms) >= HANDOFF_GUARD_MS
    }

    /// Attempt to dismiss the handoff card and hand control to the throw meter.
    /// Returns the team that is now taking control when dismissal succeeds.
    pub fn try_dismiss_handoff(&mut self, now_ms: f64) -> Option<Team> {
        if !self.can_dismiss_handoff(now_ms) {
            return None;
        }
        self.handoff.take().map(|card| card.team)
    }

    /// True only when neither the mode menu nor a hot-seat handoff gate is blocking live play.
    pub fn is_live_play(&self) -> bool {
        !self.menu_open && self.handoff.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DRAW_POWER, Shot};

    #[test]
    fn initial_state_opens_mode_picker_without_resume() {
        let mut flow = MatchFlow::new();
        assert!(flow.menu_open);
        assert!(!flow.has_started);
        assert!(!flow.is_live_play());
        assert!(!flow.resume_match(), "cannot resume before a match has started");
    }

    #[test]
    fn single_player_starts_directly_without_handoff() {
        let mut flow = MatchFlow::new();
        assert_eq!(flow.upcoming_1p_hammer(), Team::Red);
        let sim = CurlingSim::new_with_hammer(flow.take_starting_hammer(Mode::CpuRookie));
        assert_eq!(sim.hammer, Team::Red, "the human opens the first CPU match with last stone");
        assert_eq!(sim.current, Team::Blue);
        assert_eq!(flow.take_starting_hammer(Mode::CpuChampion), Team::Blue, "then it alternates");
        assert_eq!(flow.upcoming_2p_hammer(), Team::Blue, "2P rotation is tracked separately");
        flow.start_match(Mode::CpuRookie, &sim, 1000.0);
        assert!(!flow.menu_open);
        assert!(flow.has_started);
        assert!(!flow.is_handoff_active());
        assert!(flow.is_live_play());

        // Mid-game menu can be opened and safely resumed.
        flow.open_menu();
        assert!(!flow.is_live_play());
        assert!(flow.resume_match());
        assert!(flow.is_live_play());
    }

    #[test]
    fn two_player_triggers_guarded_handoff_and_alternates_hammer() {
        let mut flow = MatchFlow::new();
        let h1 = flow.take_starting_hammer(Mode::TwoPlayer);
        assert_eq!(h1, Team::Blue);
        let sim = CurlingSim::new_with_hammer(h1);
        flow.start_match(Mode::TwoPlayer, &sim, 500.0);

        assert!(flow.is_handoff_active());
        assert!(!flow.is_live_play());
        let card = flow.handoff.as_ref().unwrap();
        assert_eq!(card.team, Team::Red);
        assert_eq!(card.stone_number, 1);
        assert!(card.is_new_end);
        assert!(!card.has_hammer);

        // Accidental tap too soon (e.g. from sweeping) is ignored.
        assert_eq!(flow.try_dismiss_handoff(500.0 + HANDOFF_GUARD_MS - 10.0), None);
        assert!(flow.is_handoff_active());

        // After guard delay, player confirms ready and enters live aiming.
        assert_eq!(flow.try_dismiss_handoff(500.0 + HANDOFF_GUARD_MS + 20.0), Some(Team::Red));
        assert!(!flow.is_handoff_active());
        assert!(flow.is_live_play());

        // Second match alternates hammer to Red so Blue throws first.
        let h2 = flow.take_starting_hammer(Mode::TwoPlayer);
        assert_eq!(h2, Team::Red);
        let sim2 = CurlingSim::new_with_hammer(h2);
        flow.start_match(Mode::TwoPlayer, &sim2, 2000.0);
        let card2 = flow.handoff.as_ref().unwrap();
        assert_eq!(card2.team, Team::Blue);
        assert!(!card2.has_hammer);
    }

    #[test]
    fn handoff_callout_reflects_live_house_and_hammer_final_stone() {
        let mut sim = CurlingSim::new();
        // Red throws a nice draw into the house.
        assert!(sim.throw(Shot {
            aim: -0.05,
            power: DRAW_POWER + 0.05,
            handle: 1.0,
            sweep_until: Some(18.0),
        }));
        sim.run_to_rest(1.0 / 120.0);
        assert_eq!(sim.current, Team::Blue);

        let card = build_handoff_card(&sim, false);
        assert_eq!(card.team, Team::Blue);
        assert_eq!(card.stone_number, 1);
        assert!(card.has_hammer);
        assert!(
            card.callout.contains("Red lies") || card.callout.contains("House is wide open"),
            "unexpected callout: {}",
            card.callout
        );

        // Burn down to the very last stone of the end (Blue's hammer).
        while sim.stones_left[0] as u16 + sim.stones_left[1] as u16 > 1 {
            assert!(sim.throw(Shot {
                aim: 0.0,
                power: 0.1,
                handle: 1.0,
                sweep_until: None,
            }));
            sim.run_to_rest(1.0 / 120.0);
        }
        let final_card = build_handoff_card(&sim, false);
        assert!(final_card.is_final_stone);
        assert!(final_card.has_hammer);
        assert!(final_card.eyebrow.contains("HAMMER"));
    }
}
