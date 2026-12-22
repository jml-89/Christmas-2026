#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollOutcome {
    pub knocked: u8,
    pub is_strike: bool,
    pub is_spare: bool,
    pub is_gutter: bool,
    pub needs_full_rack: bool,
    pub game_over: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameView {
    /// 1-based frame number (`1..=10`).
    pub number: usize,
    /// Display strings for roll slots (2 slots for frames 1-9, 3 slots for frame 10).
    pub slots: [String; 3],
    pub slot_count: usize,
    /// Cumulative score through this frame once resolved.
    pub cumulative: Option<u16>,
    pub is_current: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scoreboard {
    rolls: Vec<u8>,
}

impl Scoreboard {
    pub fn new() -> Self {
        Self {
            rolls: Vec::with_capacity(21),
        }
    }

    pub fn reset(&mut self) {
        self.rolls.clear();
    }

    pub fn rolls(&self) -> &[u8] {
        &self.rolls
    }

    /// Current 1-based frame (`1..=10`), or 10 if game over.
    pub fn current_frame(&self) -> usize {
        let (frame, _, _) = self.cursor();
        frame.min(10)
    }

    /// Current 1-based roll within the active frame (`1..=3`).
    pub fn current_roll_in_frame(&self) -> usize {
        let (_, roll, _) = self.cursor();
        roll
    }

    pub fn is_game_over(&self) -> bool {
        let (_, _, done) = self.cursor();
        done
    }

    /// Remaining pins currently standing before the next roll.
    pub fn pins_remaining_in_rack(&self) -> u8 {
        if self.is_game_over() {
            return 0;
        }
        let (frame, roll_in_frame, _) = self.cursor();
        if roll_in_frame == 1 {
            return 10;
        }
        if frame < 10 {
            let prev = *self.rolls.last().unwrap_or(&0);
            10_u8.saturating_sub(prev)
        } else {
            // Frame 10
            let f10_start = self.frame_10_start_index();
            let f10 = &self.rolls[f10_start..];
            match f10.len() {
                0 => 10,
                1 => {
                    if f10[0] == 10 {
                        10
                    } else {
                        10 - f10[0]
                    }
                }
                2 => {
                    if f10[0] == 10 {
                        if f10[1] == 10 {
                            10
                        } else {
                            10 - f10[1]
                        }
                    } else {
                        // Must be a spare to get a 3rd roll
                        10
                    }
                }
                _ => 0,
            }
        }
    }

    /// Record the number of pins knocked down on this roll and return its bowling outcome.
    pub fn record_roll(&mut self, pins_knocked: u8) -> RollOutcome {
        if self.is_game_over() {
            return RollOutcome {
                knocked: 0,
                is_strike: false,
                is_spare: false,
                is_gutter: false,
                needs_full_rack: true,
                game_over: true,
            };
        }

        let max_allowed = self.pins_remaining_in_rack();
        let knocked = pins_knocked.min(max_allowed);
        let (frame, roll_in_frame, _) = self.cursor();

        let is_strike;
        let is_spare;
        if frame < 10 {
            is_strike = roll_in_frame == 1 && knocked == 10;
            is_spare = roll_in_frame == 2 && knocked == max_allowed && max_allowed > 0;
        } else {
            // Frame 10
            let f10_start = self.frame_10_start_index();
            let f10_len = self.rolls.len() - f10_start;
            match f10_len {
                0 => {
                    is_strike = knocked == 10;
                    is_spare = false;
                }
                1 => {
                    let r1 = self.rolls[f10_start];
                    is_strike = r1 == 10 && knocked == 10;
                    is_spare = r1 < 10 && r1 + knocked == 10;
                }
                _ => {
                    let r1 = self.rolls[f10_start];
                    let r2 = self.rolls[f10_start + 1];
                    if r1 == 10 && r2 < 10 {
                        is_strike = false;
                        is_spare = r2 + knocked == 10;
                    } else {
                        is_strike = knocked == 10;
                        is_spare = false;
                    }
                }
            }
        }

        self.rolls.push(knocked);

        let game_over = self.is_game_over();
        let needs_full_rack = game_over || self.pins_remaining_in_rack() == 10;

        RollOutcome {
            knocked,
            is_strike,
            is_spare,
            is_gutter: knocked == 0,
            needs_full_rack,
            game_over,
        }
    }

    /// Compute the 10-frame scoreboard view for HUD rendering.
    pub fn frames(&self) -> Vec<FrameView> {
        let mut out = Vec::with_capacity(10);
        let (cur_frame, _, done) = self.cursor();
        let mut idx = 0usize;
        let mut running_total: u16 = 0;

        for frame_num in 1..=10 {
            let is_current = !done && cur_frame == frame_num;
            if frame_num < 10 {
                let mut slots = [String::new(), String::new(), String::new()];
                let mut cumulative = None;

                if idx < self.rolls.len() {
                    let r1 = self.rolls[idx];
                    if r1 == 10 {
                        slots[1] = "X".to_string();
                        if idx + 2 < self.rolls.len() {
                            running_total +=
                                10 + (self.rolls[idx + 1] as u16) + (self.rolls[idx + 2] as u16);
                            cumulative = Some(running_total);
                        }
                        idx += 1;
                    } else {
                        slots[0] = fmt_roll(r1);
                        if idx + 1 < self.rolls.len() {
                            let r2 = self.rolls[idx + 1];
                            if r1 + r2 == 10 {
                                slots[1] = "/".to_string();
                                if idx + 2 < self.rolls.len() {
                                    running_total += 10 + (self.rolls[idx + 2] as u16);
                                    cumulative = Some(running_total);
                                }
                            } else {
                                slots[1] = fmt_roll(r2);
                                running_total += (r1 + r2) as u16;
                                cumulative = Some(running_total);
                            }
                            idx += 2;
                        } else {
                            idx += 1;
                        }
                    }
                }

                out.push(FrameView {
                    number: frame_num,
                    slots,
                    slot_count: 2,
                    cumulative,
                    is_current,
                });
            } else {
                // Frame 10 (up to 3 rolls)
                let mut slots = [String::new(), String::new(), String::new()];
                let mut cumulative = None;
                let rem = &self.rolls[idx.min(self.rolls.len())..];

                if !rem.is_empty() {
                    let r1 = rem[0];
                    slots[0] = if r1 == 10 { "X".to_string() } else { fmt_roll(r1) };

                    if rem.len() >= 2 {
                        let r2 = rem[1];
                        if r1 == 10 {
                            slots[1] = if r2 == 10 { "X".to_string() } else { fmt_roll(r2) };
                        } else if r1 + r2 == 10 {
                            slots[1] = "/".to_string();
                        } else {
                            slots[1] = fmt_roll(r2);
                            running_total += (r1 + r2) as u16;
                            cumulative = Some(running_total);
                        }

                        if rem.len() >= 3 {
                            let r3 = rem[2];
                            if r1 == 10 && r2 < 10 && r2 + r3 == 10 {
                                slots[2] = "/".to_string();
                            } else if r3 == 10 {
                                slots[2] = "X".to_string();
                            } else {
                                slots[2] = fmt_roll(r3);
                            }
                            running_total += (r1 + r2 + r3) as u16;
                            cumulative = Some(running_total);
                        }
                    }
                }

                out.push(FrameView {
                    number: 10,
                    slots,
                    slot_count: 3,
                    cumulative,
                    is_current,
                });
            }
        }

        out
    }

    /// Best known cumulative score so far.
    pub fn current_total(&self) -> u16 {
        self.frames()
            .into_iter()
            .filter_map(|f| f.cumulative)
            .last()
            .unwrap_or(0)
    }

    fn frame_10_start_index(&self) -> usize {
        let mut idx = 0usize;
        for _ in 1..=9 {
            if idx >= self.rolls.len() {
                return idx;
            }
            if self.rolls[idx] == 10 {
                idx += 1;
            } else {
                idx = (idx + 2).min(self.rolls.len());
            }
        }
        idx
    }

    /// Returns `(current_frame_1_based, current_roll_in_frame_1_based, is_game_over)`.
    fn cursor(&self) -> (usize, usize, bool) {
        let mut idx = 0usize;
        for frame in 1..=9 {
            if idx >= self.rolls.len() {
                return (frame, 1, false);
            }
            let r1 = self.rolls[idx];
            if r1 == 10 {
                idx += 1;
            } else if idx + 1 >= self.rolls.len() {
                return (frame, 2, false);
            } else {
                idx += 2;
            }
        }

        // Frame 10
        let rem = &self.rolls[idx..];
        match rem.len() {
            0 => (10, 1, false),
            1 => (10, 2, false),
            2 => {
                if rem[0] == 10 || rem[0] + rem[1] == 10 {
                    (10, 3, false)
                } else {
                    (10, 2, true)
                }
            }
            _ => (10, 3, true),
        }
    }
}

fn fmt_roll(pins: u8) -> String {
    if pins == 0 {
        "-".to_string()
    } else {
        pins.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_game_scores_300() {
        let mut sb = Scoreboard::new();
        for i in 0..12 {
            let out = sb.record_roll(10);
            assert!(out.is_strike);
            assert!(out.needs_full_rack);
            assert_eq!(out.game_over, i == 11);
        }
        assert!(sb.is_game_over());
        assert_eq!(sb.current_total(), 300);
        let frames = sb.frames();
        assert_eq!(frames[9].slots, ["X", "X", "X"]);
        assert_eq!(frames[9].cumulative, Some(300));
    }

    #[test]
    fn all_gutters_scores_zero() {
        let mut sb = Scoreboard::new();
        for i in 0..20 {
            let out = sb.record_roll(0);
            assert!(out.is_gutter);
            assert_eq!(out.game_over, i == 19);
        }
        assert!(sb.is_game_over());
        assert_eq!(sb.current_total(), 0);
    }

    #[test]
    fn all_five_spares_scores_150() {
        let mut sb = Scoreboard::new();
        for i in 0..21 {
            let out = sb.record_roll(5);
            if i < 20 && i % 2 == 0 {
                assert!(!out.needs_full_rack);
                assert!(!out.is_spare);
            } else if i < 20 && i % 2 == 1 {
                assert!(out.is_spare);
                assert!(out.needs_full_rack);
            }
        }
        assert!(sb.is_game_over());
        assert_eq!(sb.current_total(), 150);
        let frames = sb.frames();
        assert_eq!(frames[9].slots, ["5", "/", "5"]);
    }

    #[test]
    fn tenth_frame_strike_then_spare_resets_correctly() {
        let mut sb = Scoreboard::new();
        for _ in 0..18 {
            sb.record_roll(0);
        }
        assert_eq!(sb.current_frame(), 10);
        let r1 = sb.record_roll(10);
        assert!(r1.is_strike);
        assert!(r1.needs_full_rack);
        assert!(!r1.game_over);

        let r2 = sb.record_roll(7);
        assert!(!r2.is_strike);
        assert!(!r2.needs_full_rack);
        assert_eq!(sb.pins_remaining_in_rack(), 3);

        let r3 = sb.record_roll(3);
        assert!(r3.is_spare);
        assert!(r3.game_over);
        assert_eq!(sb.current_total(), 20);
        assert_eq!(sb.frames()[9].slots, ["X", "7", "/"]);
    }

    #[test]
    fn open_frame_keeps_remaining_pins_between_rolls() {
        let mut sb = Scoreboard::new();
        let r1 = sb.record_roll(6);
        assert!(!r1.needs_full_rack);
        assert_eq!(sb.current_frame(), 1);
        assert_eq!(sb.current_roll_in_frame(), 2);
        assert_eq!(sb.pins_remaining_in_rack(), 4);

        let r2 = sb.record_roll(2);
        assert!(r2.needs_full_rack);
        assert_eq!(sb.current_frame(), 2);
        assert_eq!(sb.current_total(), 8);
    }
}
