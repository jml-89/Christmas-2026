//! Pure HUD view-models and HTML builders for Snowball Siege.
//!
//! The wasm app only pushes these strings into the DOM when they change. Everything is derived
//! generically from `FORTS` / `FortDef` / `Loadout` / `LevelResult`, so new forts, loadouts and
//! materials show up without touching this file. No browser types: tested natively.

use glam::Vec2;

use crate::ammo::{AmmoKind, Loadout};
use crate::campaign::{Campaign, RecordOutcome};
use crate::forts::{ElfKind, FortDef, FortId, FORTS};
use crate::scoring::{Challenge, LevelResult, UNUSED_SHOT_BONUS};

/// `12345` -> `12,345`.
pub fn fmt_num(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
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
        _ => "<svg viewBox=\"0 0 40 40\" aria-hidden=\"true\"><circle cx=\"20\" cy=\"20\" r=\"13\" fill=\"#dfe8f5\"/></svg>",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElfHead {
    pub kind: ElfKind,
    pub knocked: bool,
    pub helmet: bool,
}

/// One head per garrison elf, crossed off when knocked out. Big garrisons collapse to a count.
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
        if captain {
            cls.push_str(" is-captain");
            if h.helmet && !h.knocked {
                cls.push_str(" has-helmet");
            }
        }
        if h.knocked {
            cls.push_str(" is-ko");
        }
        out.push_str(&format!("<i class=\"{cls}\"></i>"));
    }
    out
}

// ---- Ammo rack ----------------------------------------------------------------------------

/// The rack: one slot per ammo kind this fort issues, with live counts.
pub fn ammo_rack_html(issued: &Loadout, left: &Loadout, selected: AmmoKind, enabled: bool) -> String {
    let mut out = String::new();
    for kind in AmmoKind::ALL {
        if issued.count(kind) == 0 {
            continue;
        }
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
            key = kind.index() + 1,
        ));
    }
    out
}

/// Caption above the rack for the selected kind: name, what its tap does.
pub fn ammo_caption_html(selected: AmmoKind, touch: bool) -> String {
    let spec = selected.spec();
    let how = if touch { "tap in flight" } else { "tap / Space in flight" };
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
        tap = if touch { "Tap to start" } else { "Click or press Space to start" },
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
        rows.push_str(&format!(
            "<li><span>Shots fired</span><b>{shots}</b></li>"
        ));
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
        "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"retry\">\u{21bb} Try again</button>".to_string()
    } else if let Some(next) = v.next {
        format!(
            "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"next\" title=\"{}\">Next fort \u{25b8}</button>",
            esc(next.name)
        )
    } else if v.is_last_fort {
        "<button type=\"button\" class=\"siege-btn is-primary\" data-act=\"finish\">Finish \u{25b8}</button>".to_string()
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
            campaign.best_score(def.id).map(fmt_num).unwrap_or_else(|| "\u{2014}".to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoring::LevelStats;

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
        assert_eq!(wind_view(0.0), WindView { dir: 0, bars: 0, label: "CALM" });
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
            ElfHead { kind: ElfKind::Scout, knocked: false, helmet: false },
            ElfHead { kind: ElfKind::ArmoredCaptain, knocked: false, helmet: true },
            ElfHead { kind: ElfKind::Scout, knocked: true, helmet: false },
        ];
        let html = elf_heads_html(&heads);
        assert_eq!(html.matches("siege-elf").count(), 3);
        assert_eq!(html.matches("is-ko").count(), 1);
        assert_eq!(html.matches("has-helmet").count(), 1);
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
}
