//! Small persisted player preferences (separate from campaign progress): mute, the fort last
//! played, and which first-run hints have been seen. Pure text encoding for one `localStorage` key.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Prefs {
    pub muted: bool,
    /// Index into `FORTS` of the fort last played.
    pub last_fort: usize,
    /// `HintDirector::seen_mask`.
    pub hints_seen: u32,
}

impl Prefs {
    pub const STORAGE_KEY: &'static str = "snowball_siege_prefs";
    pub const VERSION: u32 = 1;

    /// e.g. `p1|m=1|f=3|h=1023`.
    pub fn encode(&self) -> String {
        format!(
            "p{}|m={}|f={}|h={}",
            Self::VERSION,
            u8::from(self.muted),
            self.last_fort,
            self.hints_seen
        )
    }

    /// Tolerant parse: unknown keys are ignored, missing ones keep their defaults, and anything
    /// malformed or from another version yields the defaults.
    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('|');
        let version = parts.next()?.strip_prefix('p')?.parse::<u32>().ok()?;
        if version != Self::VERSION {
            return None;
        }
        let mut prefs = Self::default();
        for part in parts {
            let (key, value) = part.split_once('=')?;
            match key {
                "m" => prefs.muted = value == "1",
                "f" => prefs.last_fort = value.parse().ok()?,
                "h" => prefs.hints_seen = value.parse().ok()?,
                _ => {}
            }
        }
        Some(prefs)
    }

    pub fn decode_or_default(text: Option<&str>) -> Self {
        text.and_then(Self::decode).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let p = Prefs {
            muted: true,
            last_fort: 4,
            hints_seen: 0b1011_0000_0111,
        };
        assert_eq!(Prefs::decode(&p.encode()), Some(p));
        assert_eq!(
            Prefs::decode_or_default(Some(&Prefs::default().encode())),
            Prefs::default()
        );
    }

    #[test]
    fn tolerates_garbage_and_future_keys() {
        assert_eq!(Prefs::decode_or_default(None), Prefs::default());
        assert_eq!(Prefs::decode_or_default(Some("")), Prefs::default());
        assert_eq!(Prefs::decode_or_default(Some("p2|m=1")), Prefs::default());
        assert_eq!(Prefs::decode_or_default(Some("p1|f=banana")), Prefs::default());
        let p = Prefs::decode("p1|m=1|zzz=9|h=3").unwrap();
        assert!(p.muted);
        assert_eq!((p.last_fort, p.hints_seen), (0, 3));
    }
}
