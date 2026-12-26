//! Pure HUD view-models and HTML builders for Snowball Siege.
//!
//! The wasm app only pushes these strings into the DOM when they change. Everything is derived
//! generically from `FORTS` / `FortDef` / `Loadout` / `LevelResult`, so new forts, loadouts and
//! materials show up without touching this file. No browser types: tested natively.

use glam::Vec2;

use crate::ammo::{AmmoKind, Loadout};
use crate::campaign::{Campaign, RecordOutcome};
use crate::forts::{ElfKind, FORTS, FortDef, FortId};
use crate::scoring::{Challenge, LevelResult, UNUSED_SHOT_BONUS};

/// `12345` -> `12,345`.
pub fn fmt_num(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Minimal HTML escaping for names and briefing lines.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

// ---- Wind ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindView {
    /// -1 = blowing left (headwind), 0 = calm, 1 = blowing right (tailwind).
    pub dir: i8,
    /// 0..=[`WIND_BARS`] strength bars.
    pub bars: u8,
    pub label: &'static str,
}

pub const WIND_BARS: u8 = 4;

/// Arrow + strength bars instead of a raw m/s² number.
pub fn wind_view(wind_x: f32) -> WindView {
    let mag = if wind_x.is_finite() { wind_x.abs() } else { 0.0 };
    let bars = if mag < 0.12 {
        0
    } else if mag < 0.5 {
        1
    } else if mag < 0.9 {
        2
    } else if mag < 1.3 {
        3
    } else {
        4
    };
    let (dir, label) = if bars == 0 {
        (0, "CALM")
    } else if wind_x < 0.0 {
        (-1, "HEADWIND")
    } else {
        (1, "TAILWIND")
    };
    WindView { dir, bars, label }
}

/// Smallest wind change (m/s²) worth telling the player about.
pub const WIND_CHANGE_MIN: f32 = 0.12;

/// What to call the change from the last shot's wind to the next one's, or `None` when it is
/// too small to matter (constant-wind forts never get a note).
pub fn wind_change_label(before: f32, after: f32) -> Option<&'static str> {
    if !before.is_finite() || !after.is_finite() || (after - before).abs() <= WIND_CHANGE_MIN {
        return None;
    }
    Some(if before * after < 0.0 {
        "WIND TURNED"
    } else if after.abs() > before.abs() {
        "WIND PICKED UP"
    } else {
        "WIND EASED"
    })
}

pub fn wind_html(w: WindView) -> String {
    let mut bars = String::new();
    for i in 0..WIND_BARS {
        bars.push_str(if i < w.bars { "<i class=\"on\"></i>" } else { "<i></i>" });
    }
    let dir_cls = match w.dir {
        d if d < 0 => "dir-left",
        0 => "dir-calm",
        _ => "dir-right",
    };
    let arrow = if w.dir == 0 {
        "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"3.2\" fill=\"currentColor\"/></svg>"
    } else {
        "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M3 12h15M12 5l7 7-7 7\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>"
    };
    format!(
        "<span class=\"siege-wind-arrow {dir_cls}\">{arrow}</span>\
         <span class=\"siege-wind-meta\"><span class=\"siege-wind-bars\">{bars}</span>\
         <small>{}</small></span>",
        w.label
    )
}

// ---- Score count-up -----------------------------------------------------------------------

/// Eases a displayed number towards its target so the score visibly counts up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountUp {
    shown: f32,
    target: f32,
}

impl CountUp {
    pub fn new(value: u32) -> Self {
        Self {
            shown: value as f32,
            target: value as f32,
        }
    }

    pub fn set_target(&mut self, target: u32) {
        self.target = target as f32;
        if self.target < self.shown {
            // Scores only fall on a reset: snap.
            self.shown = self.target;
        }
    }

    pub fn snap(&mut self, value: u32) {
        self.shown = value as f32;
        self.target = value as f32;
    }

    pub fn tick(&mut self, dt: f32) {
        let gap = self.target - self.shown;
        if gap <= 0.0 {
            self.shown = self.target;
            return;
        }
        // Close most of the gap in about half a second, never slower than 400 points/s.
        let step = (gap * (1.0 - (-6.0 * dt).exp())).max(400.0 * dt);
        self.shown = (self.shown + step).min(self.target);
    }

    pub fn shown(&self) -> u32 {
        self.shown.round().max(0.0) as u32
    }

    pub fn is_counting(&self) -> bool {
        self.shown < self.target
    }
}

// ---- Miss callout -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    /// Came down in the snow before the fort, this many metres short.
    Short(f32),
    /// Came down in the snow beyond the fort.
    Long(f32),
    /// Left the battlefield without touching anything.
    Gone,
}

impl Landing {
    pub fn label(self) -> String {
        match self {
            Landing::Short(m) => format!("SHORT by {} m", m.round().max(1.0) as u32),
            Landing::Long(m) => format!("LONG by {} m", m.round().max(1.0) as u32),
            Landing::Gone => "WAY LONG!".to_string(),
        }
    }
}

/// Classify where a shot first came down relative to the fort's footprint (`fort_min_x..fort_max_x`,
/// as it stood when the shot was fired). `None` when it hit the fort (or nothing was fired).
pub fn classify_landing(
    first_impact: Option<Vec2>,
    path_end: Option<Vec2>,
    fort_min_x: f32,
    fort_max_x: f32,
) -> Option<Landing> {
    match first_impact {
        Some(hit) => {
            // Only a landing in the snow counts as a miss; touching a block or an elf does not.
            if hit.y > 0.75 {
                return None;
            }
            if hit.x < fort_min_x - 0.3 {
                Some(Landing::Short(fort_min_x - hit.x))
            } else if hit.x > fort_max_x + 0.3 {
                Some(Landing::Long(hit.x - fort_max_x))
            } else {
                None
            }
        }
        None => path_end.map(|_| Landing::Gone),
    }
}

// ---- Icons --------------------------------------------------------------------------------

/// Inline SVG for an ammo kind (unknown kinds get a neutral ball).
pub fn ammo_icon_svg(kind: AmmoKind) -> &'static str {
    match kind {
        AmmoKind::Snowball => {
            "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><circle cx=\"20\" cy=\"20\" r=\"14\" fill=\"#f4f9ff\"/><path d=\"M8 24a14 14 0 0 0 24 6 16 16 0 0 1-24-6z\" fill=\"#b9d3ee\"/><circle cx=\"15\" cy=\"14\" r=\"3.4\" fill=\"#fff\"/></svg>"
        }
        AmmoKind::Splitter => {
            "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><circle cx=\"13\" cy=\"26\" r=\"8\" fill=\"#8ff0c0\"/><circle cx=\"27\" cy=\"26\" r=\"8\" fill=\"#6fe0aa\"/><circle cx=\"20\" cy=\"13\" r=\"8\" fill=\"#b6f8d6\"/><path d=\"M20 21v4M16 23l-2 2M24 23l2 2\" stroke=\"#14734a\" stroke-width=\"2\" stroke-linecap=\"round\"/></svg>"
        }
        AmmoKind::OrnamentBomb => {
            "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><rect x=\"16\" y=\"3\" width=\"8\" height=\"7\" rx=\"2\" fill=\"#f6c453\"/><circle cx=\"20\" cy=\"23\" r=\"13\" fill=\"#e63946\"/><rect x=\"7\" y=\"20\" width=\"26\" height=\"6\" fill=\"#f6c453\"/><circle cx=\"15\" cy=\"16\" r=\"3\" fill=\"#ff9aa3\"/><path d=\"M22 3c2-3 6-3 8 0\" stroke=\"#ffb347\" stroke-width=\"2.4\" fill=\"none\" stroke-linecap=\"round\"/></svg>"
        }
        AmmoKind::Icicle => {
            "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><path d=\"M6 30 L30 6 L35 11 Z\" fill=\"#72d6ff\"/><path d=\"M6 30 L30 6 L32 8 Z\" fill=\"#d6f4ff\"/><path d=\"M27 9l5 5\" stroke=\"#fff\" stroke-width=\"2\" stroke-linecap=\"round\"/></svg>"
        }
        #[allow(unreachable_patterns)]
        _ => {
            "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><circle cx=\"20\" cy=\"20\" r=\"13\" fill=\"#dfe8f5\"/></svg>"
        }
    }
}

const LOCK_SVG: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><rect x=\"5\" y=\"10\" width=\"14\" height=\"10\" rx=\"2.5\" fill=\"currentColor\"/><path d=\"M8 10V7.5a4 4 0 0 1 8 0V10\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.4\"/></svg>";

fn star_row(earned: u8, animate: bool) -> String {
    let mut out = String::new();
    for i in 0..3u8 {
        let on = i < earned.min(3);
        let cls = match (on, animate) {
            (true, true) => "siege-star is-on is-stamp",
            (true, false) => "siege-star is-on",
            (false, _) => "siege-star",
        };
        out.push_str(&format!("<span class=\"{cls}\" style=\"--i:{i}\">\u{2605}</span>"));
    }
    out
}

// ---- Elf heads ----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElfHead {
    pub kind: ElfKind,
    pub knocked: bool,
    pub helmet: bool,
    /// Remaining health, 0..1.
    pub hp_frac: f32,
    /// Alive but flat on its back right now.
    pub down: bool,
    /// Took a hit within the last moment (drives the flash).
    pub flash: bool,
}

impl ElfHead {
    /// 0 = fresh, 1 = bruised, 2 = one more knock will do it.
    pub fn hurt_level(&self) -> u8 {
        if self.knocked || self.hp_frac >= 0.95 {
            0
        } else if self.hp_frac > 0.5 {
            1
        } else {
            2
        }
    }
}

/// One head per garrison elf: helmet on / popped, bruised, down, crossed off when knocked out.
/// Big garrisons collapse to a count.
pub fn elf_heads_html(heads: &[ElfHead]) -> String {
    let left = heads.iter().filter(|h| !h.knocked).count();
    if heads.len() > 10 {
        return format!(
            "<i class=\"siege-elf\"></i><b class=\"siege-elf-count\">{left}<small>/{}</small></b>",
            heads.len()
        );
    }
    let mut out = String::new();
    for h in heads {
        let mut cls = String::from("siege-elf");
        let captain = match h.kind {
            ElfKind::ArmoredCaptain => true,
            #[allow(unreachable_patterns)]
            _ => false,
        };
        let mut label = String::from(if captain { "Captain" } else { "Scout" });
        if captain {
            cls.push_str(" is-captain");
            if h.helmet && !h.knocked {
                cls.push_str(" has-helmet");
                label.push_str(", helmet on");
            } else if !h.knocked {
                cls.push_str(" lost-helmet");
                label.push_str(", helmet knocked off");
            }
        }
        if h.knocked {
            cls.push_str(" is-ko");
            label.push_str(", knocked out");
        } else {
            match h.hurt_level() {
                1 => {
                    cls.push_str(" is-hurt");
                    label.push_str(", hurt");
                }
                2 => {
                    cls.push_str(" is-hurt is-badly");
                    label.push_str(", badly hurt");
                }
                _ => {}
            }
            if h.down {
                cls.push_str(" is-down");
            }
            if h.flash {
                cls.push_str(" is-flash");
            }
        }
        // A health pip under every living head that has taken damage.
        let pip = if !h.knocked && h.hurt_level() > 0 {
            format!("<u style=\"width:{:.0}%\"></u>", (h.hp_frac * 100.0).clamp(8.0, 100.0))
        } else {
            String::new()
        };
        out.push_str(&format!("<i class=\"{cls}\" title=\"{label}\">{pip}</i>"));
    }
    out
}

// ---- Ammo rack ----------------------------------------------------------------------------

/// The rack: one slot per ammo kind this fort issues, with live counts.
pub fn ammo_rack_html(issued: &Loadout, left: &Loadout, selected: AmmoKind, enabled: bool) -> String {
    let mut out = String::new();
    let mut slot = 0;
    for kind in AmmoKind::ALL {
        if issued.count(kind) == 0 {
            continue;
        }
        slot += 1;
        let n = left.count(kind);
        let spec = kind.spec();
        let mut cls = String::from("siege-ammo");
        if kind == selected && n > 0 {
            cls.push_str(" is-selected");
        }
        if n == 0 {
            cls.push_str(" is-empty");
        }
        let disabled = if n == 0 || !enabled { " disabled" } else { "" };
        out.push_str(&format!(
            "<button type=\"button\" class=\"{cls}\" data-act=\"ammo:{idx}\" data-on=\"down\" \
             title=\"{title}\" aria-label=\"{name}, {n} left\"{disabled}>\
             <span class=\"siege-ammo-icon\">{icon}</span>\
             <span class=\"siege-ammo-count\">{n}</span>\
             <span class=\"siege-ammo-name\">{short}</span>\
             <span class=\"siege-ammo-key\">{key}</span></button>",
            idx = kind.index(),
            title = esc(spec.role),
            name = esc(spec.name),
            icon = ammo_icon_svg(kind),
            short = esc(spec.short_name),
            key = slot,
        ));
    }
    out
}

/// The ammo kind in rack slot `n` (0-based) for a fort's issued loadout: number keys follow the
/// rack as drawn (1, 2, ...) rather than fixed kind indices, so there are never gaps.
pub fn rack_slot_kind(issued: &Loadout, n: usize) -> Option<AmmoKind> {
    AmmoKind::ALL.iter().copied().filter(|k| issued.count(*k) > 0).nth(n)
}

/// Caption above the rack for the selected kind: name, what its tap does.
pub fn ammo_caption_html(selected: AmmoKind, touch: bool) -> String {
    let spec = selected.spec();
    let how = if touch {
        "tap in flight"
    } else {
        "tap / Space in flight"
    };
    format!(
        "<b>{}</b><span>{how}: <em>{}</em></span><small>{}</small>",
        esc(spec.name),
        esc(spec.ability_name),
        esc(spec.role)
    )
}

fn loadout_html(loadout: &Loadout) -> String {
    let mut out = String::new();
    for kind in AmmoKind::ALL {
        let n = loadout.count(kind);
        if n == 0 {
            continue;
        }
        out.push_str(&format!(
            "<span class=\"siege-load\" title=\"{}\">{}<b>\u{00d7}{n}</b><small>{}</small></span>",
            esc(kind.spec().role),
            ammo_icon_svg(kind),
            esc(kind.spec().short_name)
        ));
    }
    out
}

// ---- Star goals ---------------------------------------------------------------------------

/// What the third star asks for on this fort (mirrors `scoring::star_rating`).
pub fn third_star_text(par_shots: u32, challenge: Option<Challenge>) -> String {
    match challenge {
        Some(c) => c.describe(),
        None => format!("Clear in {} shots or fewer", par_shots.saturating_sub(1).max(1)),
    }
}

pub fn par_text(par_shots: u32) -> String {
    if par_shots == 1 {
        "Clear with 1 shot".to_string()
    } else {
        format!("Clear in {par_shots} shots or fewer")
    }
}

/// One-line objective for the HUD: `PAR 3 · ★ Clear without Ornament Bombs`.
pub fn goal_line_html(def: &FortDef) -> String {
    format!(
        "<b>PAR {}</b><span class=\"siege-goal-star\">\u{2605}</span><span>{}</span>",
        def.par_shots,
        esc(&third_star_text(def.par_shots as u32, def.challenge))
    )
}

/// Label for the fort button in the top bar.
pub fn fort_button_html(def: &FortDef, campaign: &Campaign) -> String {
    format!(
        "<span class=\"siege-fort-num\">{}</span><span class=\"siege-fort-name\">{}</span>\
         <span class=\"siege-fort-stars\">{}</span>",
        def.id.index() + 1,
        esc(def.name),
        star_row(campaign.best_stars(def.id), false)
    )
}

// ---- Cards --------------------------------------------------------------------------------

/// Fort briefing shown when a fort loads. Any input dismisses it.
pub fn intro_card_html(def: &FortDef, campaign: &Campaign, touch: bool) -> String {
    let best = match campaign.best_score(def.id) {
        Some(b) => format!(
            "<div class=\"siege-intro-best\">{} <span>Best {}</span></div>",
            star_row(campaign.best_stars(def.id), false),
            fmt_num(b)
        ),
        None => String::new(),
    };
    format!(
        "<div class=\"siege-card siege-intro\" data-act=\"intro\" role=\"dialog\" aria-label=\"Fort briefing\">\
           <div class=\"siege-eyebrow\">Fort {num} of {total}</div>\
           <h2>{name}</h2>\
           <p class=\"siege-sub\">{sub}</p>\
           <p class=\"siege-gimmick\">{intro}</p>\
           <div class=\"siege-loadout\">{loadout}</div>\
           <ul class=\"siege-goals\">\
             <li><span class=\"siege-star is-on\">\u{2605}</span>Knock out every elf</li>\
             <li><span class=\"siege-star is-on\">\u{2605}</span>{par}</li>\
             <li><span class=\"siege-star is-on\">\u{2605}</span>{third}</li>\
           </ul>\
           {best}\
           <div class=\"siege-tap\">{tap}</div>\
         </div>",
        num = def.id.index() + 1,
        total = FORTS.len(),
        name = esc(def.name),
        sub = esc(def.subtitle),
        intro = esc(def.intro),
        loadout = loadout_html(&def.loadout),
        par = esc(&par_text(def.par_shots as u32)),
        third = esc(&third_star_text(def.par_shots as u32, def.challenge)),
        tap = if touch {
            "Tap to start"
        } else {
            "Click or press Space to start"
        },
    )
}

/// What the results card needs beyond the sim's own `LevelResult`.
#[derive(Clone, Copy, Debug)]
pub struct ResultsView<'a> {
    pub def: &'a FortDef,
    pub result: LevelResult,
    /// `Campaign::record`'s verdict (all-false on a defeat).
    pub outcome: RecordOutcome,
    /// Best score before this attempt, if the fort had been cleared.
    pub previous_best: Option<u32>,
    /// The fort the Next button leads to (None on the last fort or while it is still locked).
    pub next: Option<&'a FortDef>,
    /// True when this was the final fort of the campaign.
    pub is_last_fort: bool,
    pub elves_total: u32,
}

/// Results card for a win or a loss. The score element (`#siege-result-score`) starts at 0 and is
/// counted up by the app; buttons carry `data-act` = `retry` / `next` / `finish` / `forts`.
pub fn results_card_html(v: &ResultsView) -> String {
    let r = &v.result;
    let par = r.par_shots;
    let third = third_star_text(par, r.challenge);
    let shots = r.shots_used;
    let shot_word = if shots == 1 { "shot" } else { "shots" };

    let mut rows = String::new();
    if r.victory {
        let base = r.score.saturating_sub(r.ammo_bonus);
        rows.push_str(&format!(
            "<li><span>Knockouts, combos &amp; rubble</span><b>{}</b></li>",
            fmt_num(base)
        ));
        let unused = r.ammo_bonus / UNUSED_SHOT_BONUS.max(1);
        if r.ammo_bonus > 0 {
            rows.push_str(&format!(
                "<li><span>Unused shots \u{00d7}{unused}</span><b>+{}</b></li>",
                fmt_num(r.ammo_bonus)
            ));
        }
        rows.push_str("<li class=\"is-met\"><span><i>\u{2713}</i>Fort cleared</span><b>\u{2605}</b></li>");
        rows.push_str(&format!(
            "<li class=\"{cls}\"><span><i>{mark}</i>Par {par} \u{2014} you took {shots} {shot_word}</span><b>{star}</b></li>",
            cls = if r.within_par { "is-met" } else { "is-missed" },
            mark = if r.within_par { "\u{2713}" } else { "\u{2717}" },
            star = if r.within_par { "\u{2605}" } else { "\u{2606}" },
        ));
        rows.push_str(&format!(
            "<li class=\"{cls}\"><span><i>{mark}</i>{}</span><b>{star}</b></li>",
            esc(&third),
            cls = if r.challenge_met { "is-met" } else { "is-missed" },
            mark = if r.challenge_met { "\u{2713}" } else { "\u{2717}" },
            star = if r.challenge_met { "\u{2605}" } else { "\u{2606}" },
        ));
    } else {
        let down = v.elves_total.saturating_sub(r.elves_left);
        rows.push_str(&format!(
            "<li><span>Elves knocked out</span><b>{down} / {}</b></li>",
            v.elves_total
        ));
        rows.push_str(&format!("<li><span>Shots fired</span><b>{shots}</b></li>"));
        if r.stats.best_multi_ko >= 2 {
            rows.push_str(&format!(
                "<li><span>Best multi-KO</span><b>\u{00d7}{}</b></li>",
                r.stats.best_multi_ko
            ));
        }
        rows.push_str(&format!(
            "<li class=\"siege-tip\"><span>Tip: {}</span></li>",
            esc(v.def.intro)
        ));
    }

    let badge = if r.victory && v.outcome.new_best_score && v.previous_best.is_some() {
        "<div class=\"siege-newbest\">NEW BEST!</div>".to_string()
    } else if r.victory && v.outcome.first_clear {
        "<div class=\"siege-newbest\">FIRST CLEAR!</div>".to_string()
    } else {
        match v.previous_best {
            Some(b) => format!("<div class=\"siege-prevbest\">Best {}</div>", fmt_num(b)),
            None => String::new(),
        }
    };

    let unlocked = match (r.victory, v.outcome.unlocked) {
        (true, Some(f)) => format!(
            "<div class=\"siege-unlocked\">Unlocked: <b>{}</b></div>",
            esc(f.def().name)
        ),
        _ => String::new(),
    };

    let primary = if !r.victory {
        "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"retry\">\u{21bb} Try again</button>"
            .to_string()
    } else if let Some(next) = v.next {
        format!(
            "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"next\" title=\"{}\">Next fort \u{25b8}</button>",
            esc(next.name)
        )
    } else if v.is_last_fort {
        "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"finish\">Finish \u{25b8}</button>"
            .to_string()
    } else {
        "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"forts\">Forts \u{25b8}</button>".to_string()
    };
    let retry = if r.victory {
        "<button type=\"button\" class=\"siege-btn\" data-act=\"retry\">\u{21bb} Retry</button>"
    } else {
        ""
    };

    let (title, sub) = if r.victory {
        ("FORT CLEARED!".to_string(), String::new())
    } else {
        (
            "OUT OF AMMO".to_string(),
            format!(
                "<p class=\"siege-sub\">{} {} still standing</p>",
                r.elves_left,
                if r.elves_left == 1 { "elf" } else { "elves" }
            ),
        )
    };

    format!(
        "<div class=\"siege-backdrop\">\
           <div class=\"siege-card siege-result {kind}\" role=\"dialog\" aria-label=\"Results\">\
             <div class=\"siege-eyebrow\">{name}</div>\
             <h2>{title}</h2>{sub}\
             <div class=\"siege-stars\">{stars}</div>\
             <div class=\"siege-score-big\"><span id=\"siege-result-score\">0</span><small>points</small></div>\
             {badge}\
             <ul class=\"siege-breakdown\">{rows}</ul>\
             {unlocked}\
             <div class=\"siege-btns\">{retry}\
               <button type=\"button\" class=\"siege-btn\" data-act=\"forts\">Forts</button>\
               {primary}\
             </div>\
           </div>\
         </div>",
        kind = if r.victory { "is-win" } else { "is-loss" },
        name = esc(v.def.name),
        stars = star_row(r.stars, true),
    )
}

/// Fort-select overlay: every fort with stars, best score and lock state.
pub fn fort_select_html(campaign: &Campaign, current: FortId) -> String {
    let mut grid = String::new();
    for def in FORTS.iter() {
        let unlocked = campaign.is_unlocked(def.id);
        let mut cls = String::from("siege-fort");
        if def.id == current {
            cls.push_str(" is-current");
        }
        if campaign.is_cleared(def.id) {
            cls.push_str(" is-cleared");
        }
        if unlocked {
            let best = match campaign.best_score(def.id) {
                Some(b) => format!("Best {}", fmt_num(b)),
                None => "Not cleared yet".to_string(),
            };
            grid.push_str(&format!(
                "<button type=\"button\" class=\"{cls}\" data-act=\"fort:{idx}\">\
                   <span class=\"siege-fort-num\">{num}</span>\
                   <span class=\"siege-fort-body\"><b>{name}</b><small>{sub}</small></span>\
                   <span class=\"siege-fort-meta\"><span class=\"siege-fort-stars\">{stars}</span><small>{best}</small></span>\
                 </button>",
                idx = def.id.index(),
                num = def.id.index() + 1,
                name = esc(def.name),
                sub = esc(def.subtitle),
                stars = star_row(campaign.best_stars(def.id), false),
            ));
        } else {
            let gate = def
                .id
                .prev()
                .map(|p| format!("Clear {} to unlock", esc(p.def().name)))
                .unwrap_or_else(|| "Locked".to_string());
            grid.push_str(&format!(
                "<button type=\"button\" class=\"{cls} is-locked\" disabled>\
                   <span class=\"siege-fort-num\">{LOCK_SVG}</span>\
                   <span class=\"siege-fort-body\"><b>{name}</b><small>{gate}</small></span>\
                 </button>",
                name = esc(def.name),
            ));
        }
    }
    format!(
        "<div class=\"siege-backdrop\" data-act=\"close\">\
           <div class=\"siege-card siege-forts\" data-act=\"noop\" role=\"dialog\" aria-label=\"Choose a fort\">\
             <div class=\"siege-forts-head\">\
               <h2>Choose a fort</h2>\
               <div class=\"siege-total\"><span class=\"siege-star is-on\">\u{2605}</span>{stars} / {max}</div>\
             </div>\
             <div class=\"siege-fort-grid\">{grid}</div>\
             <div class=\"siege-btns\">\
               <button type=\"button\" class=\"siege-btn\" data-act=\"tips\">Replay tips</button>\
               {summary}\
               <button type=\"button\" class=\"siege-btn is-primary\" data-act=\"close\">Back to the siege</button>\
             </div>\
           </div>\
         </div>",
        stars = campaign.total_stars(),
        max = Campaign::max_stars(),
        // Once every fort has fallen the campaign summary can be reopened from here.
        summary = if FORTS.iter().all(|d| campaign.is_cleared(d.id)) {
            "<button type=\"button\" class=\"siege-btn\" data-act=\"summary\">Campaign summary</button>"
        } else {
            ""
        },
    )
}

/// End-of-campaign screen shown after the last fort instead of silently wrapping around.
pub fn campaign_complete_html(campaign: &Campaign) -> String {
    let total_score: u32 = FORTS
        .iter()
        .filter_map(|d| campaign.best_score(d.id))
        .fold(0u32, |a, b| a.saturating_add(b));
    let stars = campaign.total_stars();
    let max = Campaign::max_stars();
    let mut rows = String::new();
    for def in FORTS.iter() {
        rows.push_str(&format!(
            "<li><span>{}</span><span class=\"siege-fort-stars\">{}</span><b>{}</b></li>",
            esc(def.name),
            star_row(campaign.best_stars(def.id), false),
            campaign
                .best_score(def.id)
                .map(fmt_num)
                .unwrap_or_else(|| "\u{2014}".to_string())
        ));
    }
    let verdict = if stars >= max {
        "Every star earned. The North Pole surrenders!".to_string()
    } else {
        format!(
            "{} {} still up for grabs \u{2014} replay any fort to chase them.",
            max - stars,
            if max - stars == 1 { "star" } else { "stars" }
        )
    };
    format!(
        "<div class=\"siege-backdrop\">\
           <div class=\"siege-card siege-complete\" role=\"dialog\" aria-label=\"Campaign complete\">\
             <div class=\"siege-eyebrow\">All {n} forts have fallen</div>\
             <h2>CAMPAIGN COMPLETE!</h2>\
             <div class=\"siege-complete-stats\">\
               <div><b><span class=\"siege-star is-on\">\u{2605}</span>{stars}<small>/{max}</small></b><span>stars</span></div>\
               <div><b>{score}</b><span>total best score</span></div>\
             </div>\
             <ul class=\"siege-breakdown siege-complete-list\">{rows}</ul>\
             <p class=\"siege-sub\">{verdict}</p>\
             <div class=\"siege-btns\">\
               <button type=\"button\" class=\"siege-btn\" data-act=\"retry\">\u{21bb} Replay this fort</button>\
               <button type=\"button\" class=\"siege-btn is-primary\" data-act=\"forts\">Choose a fort \u{25b8}</button>\
             </div>\
           </div>\
         </div>",
        n = FORTS.len(),
        score = fmt_num(total_score),
    )
}

// ---- Score popups & overlay layout ---------------------------------------------------------

/// How long a popup stays up after its last score was added.
pub const POPUP_LIFE: f32 = 1.5;
/// Scores landing this soon after the previous one join the same accumulating popup.
pub const POPUP_MERGE_WINDOW: f32 = 0.9;
/// DOM nodes kept for popups (one combo popup + a couple of ability call-outs).
pub const POPUP_SLOTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popup {
    /// World anchor (where the first score of the burst happened).
    pub pos: Vec2,
    /// Points accumulated so far (0 for an ability call-out).
    pub pts: u32,
    pub tag: &'static str,
    /// Scores merged into this popup.
    pub hits: u32,
    /// Seconds since it appeared.
    pub age: f32,
    /// Seconds since the last score was merged in (drives the re-pop and the fade).
    pub since_bump: f32,
    /// Stable index of the DOM node showing it.
    pub slot: usize,
}

impl Popup {
    pub fn is_combo(&self) -> bool {
        self.hits > 1 || self.pts >= 1000 || self.tag.contains("COMBO") || self.tag.contains("CHAIN")
    }

    /// 1 -> 0 over the last third of its life.
    pub fn alpha(&self) -> f32 {
        ((POPUP_LIFE - self.since_bump) / (POPUP_LIFE * 0.3)).clamp(0.0, 1.0)
    }

    /// Pops in with a little overshoot, and again whenever points are added.
    pub fn scale(&self) -> f32 {
        let t = self.since_bump.min(self.age);
        let grow = (t / 0.14).clamp(0.0, 1.0);
        0.6 + 0.55 * grow - 0.15 * ((t - 0.14) / 0.12).clamp(0.0, 1.0)
    }

    /// Text under the number: the tag, with a hit count once several damage ticks have merged.
    pub fn label(&self) -> String {
        // Only repeated damage ticks get a count: a KO tag with "3 HITS" would read as three KOs
        // (several KOs arrive as their own "COMBO xN" tag).
        if self.hits > 1 && self.tag.contains("OUCH") {
            format!("{} \u{00b7} {} HITS", self.tag, self.hits)
        } else {
            self.tag.to_string()
        }
    }
}

/// Which of two tags headlines a merged popup: combos and chains beat single-hit tags, which
/// beat the small "OUCH!" damage tick.
fn tag_rank(tag: &str) -> u8 {
    if tag.contains("CHAIN") || tag.contains("COMBO") {
        4
    } else if tag.contains("OUCH") {
        1
    } else if tag.contains("HELMET") {
        // A popped helmet must not rename the knockout it shares a popup with.
        2
    } else {
        3
    }
}

/// Live score popups. Every score of a burst merges into ONE accumulating popup, so a multi-KO
/// reads as a single growing "+2,750 COMBO x3" instead of a pile of overlapping labels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PopupBoard {
    pops: Vec<Popup>,
}

impl PopupBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn popups(&self) -> &[Popup] {
        &self.pops
    }

    pub fn clear(&mut self) {
        self.pops.clear();
    }

    fn free_slot(&mut self) -> usize {
        if self.pops.len() >= POPUP_SLOTS {
            // Recycle the oldest call-out, never the accumulating score popup if avoidable.
            let idx = self
                .pops
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    let key = |p: &Popup| (u8::from(p.pts == 0), p.since_bump);
                    key(a.1).partial_cmp(&key(b.1)).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            return self.pops.remove(idx).slot;
        }
        (0..POPUP_SLOTS)
            .find(|s| self.pops.iter().all(|p| p.slot != *s))
            .unwrap_or(0)
    }

    /// A score (or, with `pts == 0`, an ability call-out) happened at `pos`.
    pub fn add(&mut self, pos: Vec2, pts: u32, tag: &'static str) {
        if pts > 0 {
            if let Some(p) = self
                .pops
                .iter_mut()
                .find(|p| p.pts > 0 && p.since_bump < POPUP_MERGE_WINDOW)
            {
                p.pts = p.pts.saturating_add(pts);
                p.hits += 1;
                if tag_rank(tag) >= tag_rank(p.tag) {
                    p.tag = tag;
                }
                p.since_bump = 0.0;
                return;
            }
        }
        let slot = self.free_slot();
        self.pops.push(Popup {
            pos,
            pts,
            tag,
            hits: 1,
            age: 0.0,
            since_bump: 0.0,
            slot,
        });
    }

    pub fn tick(&mut self, dt: f32) {
        for p in &mut self.pops {
            p.age += dt;
            p.since_bump += dt;
            p.pos.y += dt * 0.5;
        }
        self.pops
            .retain(|p| p.since_bump < if p.pts == 0 { POPUP_LIFE * 0.7 } else { POPUP_LIFE });
    }
}

/// Screen rectangle in CSS px (top-left origin).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// A `w` x `h` box whose bottom-centre sits at `(cx, bottom)`.
    pub fn above(cx: f32, bottom: f32, w: f32, h: f32) -> Self {
        Self::new(cx - 0.5 * w, bottom - h, w, h)
    }

    pub fn overlaps(&self, o: &Rect, pad: f32) -> bool {
        self.x < o.x + o.w + pad
            && o.x < self.x + self.w + pad
            && self.y < o.y + o.h + pad
            && o.y < self.y + self.h + pad
    }

    pub fn bottom_centre(&self) -> (f32, f32) {
        (self.x + 0.5 * self.w, self.y + self.h)
    }

    fn clamped(mut self, b: &Rect) -> Self {
        self.x = self.x.clamp(b.x, (b.x + b.w - self.w).max(b.x));
        self.y = self.y.clamp(b.y, (b.y + b.h - self.h).max(b.y));
        self
    }
}

/// Put `want` as close to where it asked to be as possible while staying inside `bounds` and
/// clear of every obstacle: tries the spot itself, then steps up, down and sideways. `None` when
/// there is no free spot nearby (the caller hides the element rather than cover something).
pub fn place_clear(want: Rect, obstacles: &[Rect], bounds: Rect) -> Option<Rect> {
    let free = |r: &Rect| obstacles.iter().all(|o| !r.overlaps(o, 4.0));
    let step_y = want.h * 0.5 + 6.0;
    let step_x = want.w * 0.5 + 8.0;
    for ring in 0..7 {
        let k = ring as f32;
        for (dx, dy) in [(0.0, -k), (0.0, k), (-k, 0.0), (k, 0.0), (-k, -k), (k, -k)] {
            let cand = Rect::new(want.x + dx * step_x, want.y + dy * step_y, want.w, want.h);
            let c = cand.clamped(&bounds);
            // A candidate the clamp had to drag a long way is not "near" any more.
            if (c.x - cand.x).abs() > 1.0 || (c.y - cand.y).abs() > 1.0 {
                if ring == 0 && free(&c) {
                    return Some(c);
                }
                continue;
            }
            if free(&c) {
                return Some(c);
            }
        }
    }
    None
}

/// Rough on-screen size of a speech bubble holding `chars` characters (0.76rem bold, wrapping at
/// `max_w`). An over-estimate is fine: it is only used to keep things from overlapping.
pub fn bubble_size(chars: usize, max_w: f32) -> (f32, f32) {
    let text_w = chars as f32 * 6.9 + 26.0;
    let w = text_w.min(max_w);
    let lines = (text_w / max_w).ceil().max(1.0);
    (w, lines * 16.0 + 16.0)
}

// ---- Aim landing marker -------------------------------------------------------------------

/// What the aim UI draws where the current aim is predicted to come down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimMarker {
    /// Centre of the marker in the gameplay plane.
    pub pos: Vec2,
    /// Half-width of the "about here" bar in metres (0 = an exact crosshair ring).
    pub half_width: f32,
    /// The shot is predicted to strike the fort (a block or an elf) rather than the snow.
    pub on_fort: bool,
}

impl AimMarker {
    /// From the sim's landing hint: `point`, `spread` (0 = exact) and whether it strikes the fort.
    /// A fuzzy hint is drawn as a ground-level range bar (the height is not given away); an exact
    /// one sits on whatever it will hit.
    pub fn from_hint(point: Vec2, spread: f32, hits_fort: bool) -> Self {
        let spread = if spread.is_finite() { spread.max(0.0) } else { 0.0 };
        Self {
            pos: if spread > 0.0 {
                Vec2::new(point.x, point.y.max(0.0))
            } else {
                point
            },
            half_width: spread,
            on_fort: hits_fort,
        }
    }

    /// Ends of the bar to draw (a minimum visible width even when exact).
    pub fn span(&self) -> (f32, f32) {
        let hw = self.half_width.max(0.35);
        (self.pos.x - hw, self.pos.x + hw)
    }
}

/// Index of the last point of a predicted flight (`n` samples) to draw for a fort that shows
/// `fraction` of the arc: never less than `min_fraction` (so the arc always runs well past the
/// apex) and always at least two points.
pub fn arc_visible_points(n: usize, fraction: f32, min_fraction: f32) -> usize {
    let f = fraction.max(min_fraction).clamp(0.05, 1.0);
    (((n as f32) * f).ceil() as usize).clamp(2.min(n), n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoring::LevelStats;

    #[test]
    fn wind_change_is_only_called_out_when_it_matters() {
        assert_eq!(wind_change_label(-0.6, -0.6), None);
        assert_eq!(wind_change_label(-0.6, -0.55), None);
        assert_eq!(wind_change_label(-0.5, -0.9), Some("WIND PICKED UP"));
        assert_eq!(wind_change_label(1.0, 0.5), Some("WIND EASED"));
        assert_eq!(wind_change_label(-0.3, 0.3), Some("WIND TURNED"));
        assert_eq!(wind_change_label(f32::NAN, 0.3), None);
    }

    #[test]
    fn numbers_and_escaping() {
        assert_eq!(fmt_num(0), "0");
        assert_eq!(fmt_num(999), "999");
        assert_eq!(fmt_num(1000), "1,000");
        assert_eq!(fmt_num(11878), "11,878");
        assert_eq!(fmt_num(1234567), "1,234,567");
        assert_eq!(esc("a<b> & \"c\""), "a&lt;b&gt; &amp; &quot;c&quot;");
    }

    #[test]
    fn wind_is_an_arrow_and_bars_never_a_raw_number() {
        assert_eq!(
            wind_view(0.0),
            WindView {
                dir: 0,
                bars: 0,
                label: "CALM"
            }
        );
        assert_eq!(wind_view(-0.05).bars, 0);
        let head = wind_view(-0.8);
        assert_eq!((head.dir, head.bars, head.label), (-1, 2, "HEADWIND"));
        let tail = wind_view(1.45);
        assert_eq!((tail.dir, tail.bars, tail.label), (1, 4, "TAILWIND"));
        assert_eq!(wind_view(f32::NAN).bars, 0);
        let mut last = 0;
        for i in 0..40 {
            let v = wind_view(i as f32 * 0.05);
            assert!(v.bars >= last && v.bars <= WIND_BARS);
            last = v.bars;
        }
        let html = wind_html(head);
        assert_eq!(html.matches("class=\"on\"").count(), 2);
        assert!(html.contains("dir-left") && html.contains("HEADWIND"));
        assert!(!html.contains("0.8"));
    }

    #[test]
    fn count_up_reaches_the_target_and_snaps_down() {
        let mut c = CountUp::new(0);
        c.set_target(1500);
        let mut prev = 0;
        let mut frames = 0;
        while c.is_counting() {
            c.tick(1.0 / 60.0);
            assert!(c.shown() >= prev);
            prev = c.shown();
            frames += 1;
            assert!(frames < 600, "count-up never finished");
        }
        assert_eq!(c.shown(), 1500);
        assert!(frames > 10, "count-up should be visible, took {frames} frames");
        c.set_target(0);
        assert_eq!(c.shown(), 0);
    }

    #[test]
    fn landings_are_classified_against_the_fort_footprint() {
        let short = classify_landing(Some(Vec2::new(2.0, 0.42)), None, 8.0, 14.0);
        assert_eq!(short, Some(Landing::Short(6.0)));
        assert_eq!(short.unwrap().label(), "SHORT by 6 m");
        let long = classify_landing(Some(Vec2::new(17.4, 0.3)), None, 8.0, 14.0);
        assert_eq!(long.unwrap().label(), "LONG by 3 m");
        // Hit a block high up, or landed inside the footprint: not a miss.
        assert_eq!(classify_landing(Some(Vec2::new(2.0, 3.0)), None, 8.0, 14.0), None);
        assert_eq!(classify_landing(Some(Vec2::new(10.0, 0.4)), None, 8.0, 14.0), None);
        // Flew off the map.
        assert_eq!(
            classify_landing(None, Some(Vec2::new(40.0, 9.0)), 8.0, 14.0),
            Some(Landing::Gone)
        );
        assert_eq!(classify_landing(None, None, 8.0, 14.0), None);
    }

    #[test]
    fn rack_lists_only_issued_kinds_with_selected_and_empty_states() {
        for def in FORTS.iter() {
            let mut left = def.loadout;
            let first = left.first_available().unwrap_or(AmmoKind::Snowball);
            let html = ammo_rack_html(&def.loadout, &left, first, true);
            let issued = AmmoKind::ALL.iter().filter(|k| def.loadout.count(**k) > 0).count();
            assert_eq!(html.matches("data-act=\"ammo:").count(), issued, "{}", def.name);
            assert_eq!(html.matches("is-selected").count(), usize::from(issued > 0));
            // Spend everything of the first kind: it shows as empty and disabled, not selected.
            while left.take(first) {}
            let html = ammo_rack_html(&def.loadout, &left, first, true);
            assert_eq!(html.matches("is-empty").count(), 1);
            assert!(!html.contains("is-selected"));
            assert!(html.contains("disabled"));
        }
        assert!(ammo_caption_html(AmmoKind::Icicle, true).contains("Dive"));
    }

    #[test]
    fn elf_heads_cross_off_and_big_garrisons_collapse() {
        let heads = [
            ElfHead {
                kind: ElfKind::Scout,
                knocked: false,
                helmet: false,
                hp_frac: 1.0,
                down: false,
                flash: false,
            },
            ElfHead {
                kind: ElfKind::ArmoredCaptain,
                knocked: false,
                helmet: true,
                hp_frac: 1.0,
                down: false,
                flash: false,
            },
            ElfHead {
                kind: ElfKind::Scout,
                knocked: true,
                helmet: false,
                hp_frac: 0.0,
                down: false,
                flash: false,
            },
        ];
        let html = elf_heads_html(&heads);
        assert_eq!(html.matches("class=\"siege-elf").count(), 3);
        assert_eq!(html.matches("is-ko").count(), 1);
        assert_eq!(html.matches("has-helmet").count(), 1);
        assert!(!html.contains("is-hurt") && !html.contains("<u"));
        // A captain who lost the helmet and half her health, flat on her back, just hit.
        let hurt = [ElfHead {
            kind: ElfKind::ArmoredCaptain,
            knocked: false,
            helmet: false,
            hp_frac: 0.4,
            down: true,
            flash: true,
        }];
        let html = elf_heads_html(&hurt);
        for cls in ["lost-helmet", "is-hurt", "is-badly", "is-down", "is-flash", "width:40%"] {
            assert!(html.contains(cls), "{cls}: {html}");
        }
        assert!(!html.contains("has-helmet"));
        let bruised = [ElfHead {
            hp_frac: 0.8,
            down: false,
            flash: false,
            ..hurt[0]
        }];
        let html = elf_heads_html(&bruised);
        assert!(html.contains("is-hurt") && !html.contains("is-badly"));
        let many = vec![heads[0]; 14];
        let html = elf_heads_html(&many);
        assert!(html.contains("14<small>/14"));
    }

    fn result(victory: bool, def: &FortDef, stars: u8) -> LevelResult {
        LevelResult {
            victory,
            score: if victory { 5200 } else { 900 },
            stars,
            shots_used: 3,
            par_shots: def.par_shots as u32,
            within_par: victory && stars >= 2,
            challenge: def.challenge,
            challenge_met: victory && stars >= 3,
            ammo_bonus: if victory { 800 } else { 0 },
            elves_left: if victory { 0 } else { 2 },
            stats: LevelStats::default(),
        }
    }

    #[test]
    fn every_fort_gets_intro_results_and_select_cards() {
        let mut campaign = Campaign::new();
        for (i, def) in FORTS.iter().enumerate() {
            let intro = intro_card_html(def, &campaign, i % 2 == 0);
            assert!(intro.contains(&esc(def.name)));
            assert!(intro.contains(&esc(def.intro)));
            assert!(intro.contains(&format!("Fort {} of {}", i + 1, FORTS.len())));
            assert_eq!(intro.matches("siege-star is-on").count(), 3);
            assert!(goal_line_html(def).contains(&format!("PAR {}", def.par_shots)));

            let previous_best = campaign.best_score(def.id);
            let res = result(true, def, 3);
            let outcome = campaign.record(def.id, res.score, res.stars);
            let next = def.id.next().map(|n| n.def());
            let is_last = def.id.next().is_none();
            let win = results_card_html(&ResultsView {
                def,
                result: res,
                outcome,
                previous_best,
                next,
                is_last_fort: is_last,
                elves_total: 4,
            });
            assert!(win.contains("FORT CLEARED!"));
            assert_eq!(win.matches("is-stamp").count(), 3);
            assert!(win.contains("data-act=\"retry\""));
            assert!(win.contains("FIRST CLEAR!"));
            assert!(win.contains("Unused shots"));
            if is_last {
                // No silent wrap-around after the final fort.
                assert!(win.contains("data-act=\"finish\"") && !win.contains("data-act=\"next\""));
            } else {
                assert!(win.contains("data-act=\"next\"") && win.contains("Unlocked:"));
            }

            let loss = results_card_html(&ResultsView {
                def,
                result: result(false, def, 0),
                outcome: RecordOutcome::default(),
                previous_best: campaign.best_score(def.id),
                next: None,
                is_last_fort: is_last,
                elves_total: 4,
            });
            assert!(loss.contains("OUT OF AMMO") && loss.contains("2 elves still standing"));
            assert!(!loss.contains("is-stamp"));
            assert!(loss.contains("data-act=\"retry\"") && !loss.contains("data-act=\"next\""));
            assert!(loss.contains("Elves knocked out</span><b>2 / 4"));
        }
        let done = campaign_complete_html(&campaign);
        assert!(done.contains("CAMPAIGN COMPLETE!"));
        assert!(done.contains("Every star earned"));
        assert_eq!(done.matches("<li>").count(), FORTS.len());
    }

    #[test]
    fn new_best_badge_needs_a_previous_best() {
        let def = &FORTS[0];
        let mut campaign = Campaign::new();
        campaign.record(def.id, 1000, 1);
        let previous_best = campaign.best_score(def.id);
        let res = result(true, def, 2);
        let outcome = campaign.record(def.id, res.score, res.stars);
        let html = results_card_html(&ResultsView {
            def,
            result: res,
            outcome,
            previous_best,
            next: def.id.next().map(|n| n.def()),
            is_last_fort: false,
            elves_total: 3,
        });
        assert!(html.contains("NEW BEST!") && !html.contains("Unlocked:"));
        assert!(html.contains("is-missed"));
    }

    #[test]
    fn fort_select_shows_locks_stars_and_totals() {
        let mut campaign = Campaign::new();
        let html = fort_select_html(&campaign, FORTS[0].id);
        assert_eq!(html.matches("data-act=\"fort:").count(), 1);
        assert_eq!(html.matches("is-locked").count(), FORTS.len() - 1);
        assert!(html.contains(&format!("0 / {}", Campaign::max_stars())));
        assert!(html.contains("to unlock"));
        campaign.record(FORTS[0].id, 4200, 2);
        let html = fort_select_html(&campaign, FORTS[0].id);
        assert_eq!(html.matches("data-act=\"fort:").count(), 2.min(FORTS.len()));
        assert!(html.contains("Best 4,200"));
        assert!(html.contains("is-current is-cleared"));
        assert!(campaign_complete_html(&campaign).contains("still up for grabs"));
    }

    #[test]
    fn rack_keys_follow_the_rack_with_no_gaps() {
        for def in FORTS.iter() {
            let html = ammo_rack_html(&def.loadout, &def.loadout, AmmoKind::Snowball, true);
            let issued: Vec<AmmoKind> = AmmoKind::ALL
                .iter()
                .copied()
                .filter(|k| def.loadout.count(*k) > 0)
                .collect();
            for (i, kind) in issued.iter().enumerate() {
                assert!(
                    html.contains(&format!("siege-ammo-key\">{}</span>", i + 1)),
                    "{}",
                    def.name
                );
                assert_eq!(rack_slot_kind(&def.loadout, i), Some(*kind));
            }
            assert!(!html.contains(&format!("siege-ammo-key\">{}</span>", issued.len() + 1)));
            assert_eq!(rack_slot_kind(&def.loadout, issued.len()), None);
        }
    }

    #[test]
    fn a_burst_of_scores_merges_into_one_accumulating_popup() {
        let mut b = PopupBoard::new();
        b.add(Vec2::new(10.0, 2.0), 500, "BONK!");
        b.tick(0.2);
        b.add(Vec2::new(11.0, 3.0), 750, "BOWLED!");
        b.tick(0.1);
        b.add(Vec2::new(11.0, 3.0), 1250, "COMBO x2");
        b.tick(0.05);
        b.add(Vec2::new(12.0, 3.0), 40, "OUCH!");
        assert_eq!(b.popups().len(), 1, "one popup, not four on top of each other");
        let p = b.popups()[0];
        assert_eq!((p.pts, p.hits, p.tag), (2540, 4, "COMBO x2"));
        assert!(p.is_combo());
        assert_eq!(p.label(), "COMBO x2");
        // It stays where the burst started rather than jumping around.
        assert!((p.pos.x - 10.0).abs() < 0.01);
        // Bumped popups restart their life, then fade and go.
        assert!(p.alpha() > 0.99 && p.scale() < 0.8);
        b.tick(POPUP_LIFE - 0.1);
        assert_eq!(b.popups().len(), 1);
        assert!(b.popups()[0].alpha() < 0.4);
        b.tick(0.2);
        assert!(b.popups().is_empty());

        // A later, separate score starts a new popup; ability call-outs never merge and the node
        // slots stay stable and distinct.
        b.add(Vec2::new(5.0, 1.0), 300, "BONK!");
        b.tick(POPUP_MERGE_WINDOW + 0.1);
        b.add(Vec2::new(9.0, 1.0), 300, "BONK!");
        b.add(Vec2::new(2.0, 6.0), 0, "Split");
        assert_eq!(b.popups().len(), 3);
        let mut slots: Vec<usize> = b.popups().iter().map(|p| p.slot).collect();
        slots.sort_unstable();
        assert_eq!(slots, vec![0, 1, 2]);
        b.add(Vec2::new(2.0, 6.0), 0, "Dive");
        assert_eq!(b.popups().len(), POPUP_SLOTS);
        assert!(b.popups().iter().any(|p| p.tag == "Dive"));
        assert!(
            b.popups().iter().filter(|p| p.pts > 0).count() >= 1,
            "the score popup is kept"
        );
        let single = Popup {
            pos: Vec2::ZERO,
            pts: 80,
            tag: "OUCH!",
            hits: 2,
            age: 0.0,
            since_bump: 0.0,
            slot: 0,
        };
        assert_eq!(single.label(), "OUCH! \u{00b7} 2 HITS");
    }

    #[test]
    fn overlays_are_placed_clear_of_each_other_and_inside_the_safe_rect() {
        let bounds = Rect::new(8.0, 90.0, 374.0, 600.0);
        let hint = Rect::new(40.0, 96.0, 310.0, 70.0);
        // A popup that wants to sit under the hint card is moved off it.
        let want = Rect::above(195.0, 150.0, 150.0, 56.0);
        assert!(want.overlaps(&hint, 0.0));
        let placed = place_clear(want, &[hint], bounds).unwrap();
        assert!(!placed.overlaps(&hint, 0.0));
        assert!(placed.x >= bounds.x && placed.x + placed.w <= bounds.x + bounds.w);
        assert!(placed.y >= bounds.y && placed.y + placed.h <= bounds.y + bounds.h);
        // A bubble avoids both the hint and the popup.
        let (bw, bh) = bubble_size(38, 300.0);
        let bubble = place_clear(Rect::above(200.0, 220.0, bw, bh), &[hint, placed], bounds).unwrap();
        assert!(!bubble.overlaps(&hint, 0.0) && !bubble.overlaps(&placed, 0.0));
        // Something already clear is left exactly where it asked to be.
        let free = Rect::above(200.0, 500.0, 120.0, 40.0);
        assert_eq!(place_clear(free, &[hint, placed], bounds), Some(free));
        // Off-screen requests are clamped into the bounds.
        let off = place_clear(Rect::new(-200.0, 20.0, 120.0, 40.0), &[], bounds).unwrap();
        assert!(off.x >= bounds.x && off.y >= bounds.y);
        // No room at all: nothing is returned (the caller hides it).
        let wall = Rect::new(0.0, 0.0, 400.0, 900.0);
        assert_eq!(place_clear(free, &[wall], bounds), None);
        // Long lines wrap instead of growing wider than the cap.
        let (w, h) = bubble_size(90, 240.0);
        assert!(w <= 240.0 && h > 40.0);
    }

    #[test]
    fn aim_marker_is_exact_or_a_ground_range_bar_and_the_arc_passes_the_apex() {
        let exact = AimMarker::from_hint(Vec2::new(12.0, 4.5), 0.0, true);
        assert_eq!(exact.pos, Vec2::new(12.0, 4.5));
        assert!(exact.on_fort);
        let (a, b) = exact.span();
        assert!(b - a >= 0.69 && b - a < 0.75);
        let fuzzy = AimMarker::from_hint(Vec2::new(20.0, 3.0), 0.5, false);
        assert_eq!(fuzzy.span(), (19.5, 20.5));
        assert_eq!(fuzzy.half_width, 0.5);
        assert_eq!(
            AimMarker::from_hint(Vec2::new(1.0, -0.2), f32::NAN, false).half_width,
            0.0
        );
        // 60%-information forts still show the arc to 80% (well past the apex at 50%).
        assert_eq!(arc_visible_points(100, 0.6, 0.8), 80);
        assert_eq!(arc_visible_points(100, 1.0, 0.8), 100);
        assert_eq!(arc_visible_points(3, 0.1, 0.1), 2);
        assert_eq!(arc_visible_points(1, 0.5, 0.8), 1);
    }
}
