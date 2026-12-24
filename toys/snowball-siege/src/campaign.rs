//! Pure campaign progression and persistence: per-fort best score and stars, the unlock chain
//! (fort n+1 unlocks when fort n is cleared), total stars, and a versioned string encoding meant
//! for a single `localStorage` key ([`Campaign::STORAGE_KEY`]).

use crate::forts::FortId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FortRecord {
    pub cleared: bool,
    pub best_score: u32,
    /// 0..=3.
    pub best_stars: u8,
}

/// What [`Campaign::record`] changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct RecordOutcome {
    /// True if either the best score or the best star count improved.
    pub new_best: bool,
    pub new_best_score: bool,
    pub new_best_stars: bool,
    /// True the first time this fort is cleared.
    pub first_clear: bool,
    /// The fort that this clear unlocked, if any.
    pub unlocked: Option<FortId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Campaign {
    records: [FortRecord; FortId::COUNT],
}

impl Default for Campaign {
    fn default() -> Self {
        Self::new()
    }
}

impl Campaign {
    /// The one `localStorage` key holding [`Campaign::encode`]'s output.
    pub const STORAGE_KEY: &'static str = "snowball_siege_campaign";
    /// Format version written by [`Campaign::encode`].
    pub const VERSION: u32 = 1;

    /// A fresh campaign: only the first fort is unlocked.
    pub fn new() -> Self {
        Self {
            records: [FortRecord::default(); FortId::COUNT],
        }
    }

    pub fn record_for(&self, fort: FortId) -> FortRecord {
        self.records[fort.index()]
    }

    pub fn best_score(&self, fort: FortId) -> Option<u32> {
        let r = self.records[fort.index()];
        r.cleared.then_some(r.best_score)
    }

    pub fn best_stars(&self, fort: FortId) -> u8 {
        self.records[fort.index()].best_stars
    }

    pub fn is_cleared(&self, fort: FortId) -> bool {
        self.records[fort.index()].cleared
    }

    /// The first fort is always unlocked; fort n+1 unlocks when fort n has been cleared.
    pub fn is_unlocked(&self, fort: FortId) -> bool {
        match fort.prev() {
            None => true,
            Some(prev) => self.records[prev.index()].cleared,
        }
    }

    /// The furthest fort the player may select.
    pub fn highest_unlocked(&self) -> FortId {
        FortId::ALL
            .into_iter()
            .rev()
            .find(|&f| self.is_unlocked(f))
            .unwrap_or(FortId::ALL[0])
    }

    /// The next unlocked fort after `fort`, if any (no wrap-around).
    pub fn next_unlocked(&self, fort: FortId) -> Option<FortId> {
        fort.next().filter(|&f| self.is_unlocked(f))
    }

    pub fn total_stars(&self) -> u32 {
        self.records.iter().map(|r| r.best_stars as u32).sum()
    }

    pub const fn max_stars() -> u32 {
        (FortId::COUNT as u32) * 3
    }

    /// Record a cleared attempt (call on victory only). Bests only ever improve.
    pub fn record(&mut self, fort: FortId, score: u32, stars: u8) -> RecordOutcome {
        let stars = stars.min(3);
        let was_next_unlocked = fort.next().map(|n| self.is_unlocked(n));
        let r = &mut self.records[fort.index()];
        let first_clear = !r.cleared;
        let new_best_score = first_clear || score > r.best_score;
        let new_best_stars = stars > r.best_stars;
        r.cleared = true;
        if new_best_score {
            r.best_score = score;
        }
        if new_best_stars {
            r.best_stars = stars;
        }
        let unlocked = match (fort.next(), was_next_unlocked) {
            (Some(next), Some(false)) => Some(next),
            _ => None,
        };
        RecordOutcome {
            new_best: new_best_score || new_best_stars,
            new_best_score,
            new_best_stars,
            first_clear,
            unlocked,
        }
    }

    /// Versioned text form, e.g. `v1|1:4200:3|1:3100:2|0:0:0|...` (one `cleared:score:stars`
    /// triple per fort in campaign order).
    pub fn encode(&self) -> String {
        let mut out = format!("v{}", Self::VERSION);
        for r in &self.records {
            out.push_str(&format!(
                "|{}:{}:{}",
                if r.cleared { 1 } else { 0 },
                r.best_score,
                r.best_stars
            ));
        }
        out
    }

    /// Parse [`Campaign::encode`]'s output. Returns `None` for unknown versions or malformed
    /// text (callers fall back to [`Campaign::new`]). Extra forts are ignored and missing ones
    /// are left locked, so adding forts later does not wipe saves. Records that break the unlock
    /// chain (a cleared fort after an uncleared one) are dropped.
    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('|');
        let version = parts.next()?.strip_prefix('v')?.parse::<u32>().ok()?;
        if version != Self::VERSION {
            return None;
        }
        let mut campaign = Self::new();
        for (i, part) in parts.enumerate() {
            if i >= FortId::COUNT {
                break;
            }
            let mut fields = part.split(':');
            let cleared = match fields.next()? {
                "1" => true,
                "0" => false,
                _ => return None,
            };
            let best_score = fields.next()?.parse::<u32>().ok()?;
            let best_stars = fields.next()?.parse::<u8>().ok()?;
            if fields.next().is_some() || best_stars > 3 {
                return None;
            }
            if cleared {
                campaign.records[i] = FortRecord {
                    cleared,
                    best_score,
                    best_stars: best_stars.max(1),
                };
            }
        }
        // Enforce the unlock chain.
        let mut chain_open = true;
        for r in &mut campaign.records {
            if !chain_open {
                *r = FortRecord::default();
            }
            chain_open = chain_open && r.cleared;
        }
        Some(campaign)
    }

    /// Decode, falling back to a fresh campaign on any error or missing save.
    pub fn decode_or_new(text: Option<&str>) -> Self {
        text.and_then(Self::decode).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_campaign_unlocks_only_the_first_fort() {
        let c = Campaign::new();
        assert!(c.is_unlocked(FortId::GingerbreadGate));
        for f in FortId::ALL.into_iter().skip(1) {
            assert!(!c.is_unlocked(f), "{f:?} should start locked");
        }
        assert_eq!(c.highest_unlocked(), FortId::GingerbreadGate);
        assert_eq!(c.total_stars(), 0);
        assert_eq!(c.best_score(FortId::GingerbreadGate), None);
        assert_eq!(c.next_unlocked(FortId::GingerbreadGate), None);
    }

    #[test]
    fn clearing_unlocks_the_next_fort_and_bests_only_improve() {
        let mut c = Campaign::new();
        let first = c.record(FortId::GingerbreadGate, 3000, 2);
        assert!(
            first.new_best && first.first_clear && first.new_best_score && first.new_best_stars
        );
        assert_eq!(first.unlocked, Some(FortId::FrostingTower));
        assert!(c.is_unlocked(FortId::FrostingTower));
        assert!(!c.is_unlocked(FortId::MarshmallowBastion));
        assert_eq!(
            c.next_unlocked(FortId::GingerbreadGate),
            Some(FortId::FrostingTower)
        );

        // Worse replay: nothing changes, nothing newly unlocked.
        let worse = c.record(FortId::GingerbreadGate, 2000, 1);
        assert_eq!(worse, RecordOutcome::default());
        assert_eq!(c.best_score(FortId::GingerbreadGate), Some(3000));
        assert_eq!(c.best_stars(FortId::GingerbreadGate), 2);

        // Better stars but lower score: stars improve, score stays.
        let stars = c.record(FortId::GingerbreadGate, 2500, 3);
        assert!(stars.new_best && stars.new_best_stars && !stars.new_best_score);
        assert_eq!(stars.unlocked, None);
        assert_eq!(c.best_score(FortId::GingerbreadGate), Some(3000));
        assert_eq!(c.best_stars(FortId::GingerbreadGate), 3);

        let score = c.record(FortId::GingerbreadGate, 3500, 1);
        assert!(score.new_best && score.new_best_score && !score.new_best_stars);
        assert_eq!(c.total_stars(), 3);

        // The last fort unlocks nothing.
        for f in FortId::ALL {
            c.record(f, 100, 1);
        }
        assert_eq!(c.highest_unlocked(), FortId::KrampusKeep);
        assert_eq!(c.record(FortId::KrampusKeep, 999_999, 3).unlocked, None);
        assert_eq!(c.next_unlocked(FortId::KrampusKeep), None);
        assert!(c.total_stars() <= Campaign::max_stars());
    }

    #[test]
    fn encode_decode_round_trips() {
        let mut c = Campaign::new();
        c.record(FortId::GingerbreadGate, 4200, 3);
        c.record(FortId::FrostingTower, 3100, 2);
        c.record(FortId::MarshmallowBastion, 0, 1);
        let text = c.encode();
        assert!(text.starts_with("v1|"), "{text}");
        assert_eq!(Campaign::decode(&text), Some(c.clone()));
        assert_eq!(Campaign::decode_or_new(Some(&text)), c);
        assert_eq!(
            Campaign::decode(&Campaign::new().encode()),
            Some(Campaign::new())
        );
    }

    #[test]
    fn decode_rejects_garbage_and_repairs_broken_chains() {
        assert_eq!(Campaign::decode(""), None);
        assert_eq!(
            Campaign::decode("4200"),
            None,
            "legacy bare score is not a campaign"
        );
        assert_eq!(Campaign::decode("v2|1:1:1"), None, "unknown version");
        assert_eq!(Campaign::decode("v1|1:abc:1"), None);
        assert_eq!(Campaign::decode("v1|1:10:9"), None, "stars out of range");
        assert_eq!(Campaign::decode("v1|2:10:1"), None);
        assert_eq!(Campaign::decode_or_new(Some("nonsense")), Campaign::new());
        assert_eq!(Campaign::decode_or_new(None), Campaign::new());

        // Fewer forts than today: the rest stay locked.
        let short = Campaign::decode("v1|1:500:2").unwrap();
        assert!(short.is_unlocked(FortId::FrostingTower));
        assert!(!short.is_unlocked(FortId::MarshmallowBastion));

        // A cleared fort after an uncleared one is impossible: dropped.
        let broken = Campaign::decode("v1|1:500:2|0:0:0|1:900:3").unwrap();
        assert!(!broken.is_cleared(FortId::MarshmallowBastion));
        assert_eq!(broken.total_stars(), 2);

        // More forts than today: extras ignored.
        let long = Campaign::decode(&format!("v1{}", "|1:1:1".repeat(FortId::COUNT + 3))).unwrap();
        assert_eq!(long.total_stars(), FortId::COUNT as u32);
    }
}
