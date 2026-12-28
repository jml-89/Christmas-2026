//! Names and newspaper headlines: everything in the game that is only words.

/// How far away the display can be seen from, by visibility tier.
pub const VISIBLE_FROM: [&str; 12] = [
    "the front step",
    "across the road",
    "the end of the street",
    "the next suburb",
    "the motorway",
    "passing aircraft",
    "low Earth orbit",
    "the Moon",
    "Mars",
    "a neighbouring star",
    "the far side of the galaxy",
    "the next galaxy over",
];

/// The name of the street. Nobody is leaving it.
pub const STREET: &str = "Maple Close";

/// The rival ladder: who, and what becomes of their audience when they are outshone.
const RIVALS: [(&str, &str); 11] = [
    ("Gary", "Gary's lights go off. His visitors cross the road to yours."),
    (
        "Gary, back from the shops",
        "Gary returns the receipts. The dog walkers are yours now.",
    ),
    (
        "Gary and his brother-in-law",
        "Keith goes home. Their combined audience does not.",
    ),
    (
        "Gary (second mortgage)",
        "Gary switches off for good, and brings a folding chair to your gate.",
    ),
    (
        "The garden centre",
        "The garden centre's grotto queue re-forms outside your house.",
    ),
    (
        "The shopping centre",
        "The shopping centre's car park empties in your direction.",
    ),
    (
        "The seaside illuminations",
        "Six miles of promenade lights concede. The coaches re-route.",
    ),
    ("The Strip", "A desert city dims respectfully. The tourists follow."),
    (
        "The aurora",
        "The northern lights are now a support act. Their watchers turn round.",
    ),
    (
        "The Moon",
        "The Moon is outshone. Everyone who was looking at it looks at you.",
    ),
    (
        "The Sun",
        "Daytime is now a matter of opinion. Sunbathers face the house.",
    ),
];

/// How many of the rivals are Gary, whose house is next door and can be seen.
pub const NEIGHBOUR_RIVALS: u32 = 4;

pub fn rival_name(index: u32) -> String {
    match RIVALS.get(index as usize) {
        Some((name, _)) => name.to_string(),
        None => format!("Gary's new star (No. {})", index as usize - RIVALS.len() + 1),
    }
}

/// What the news says when a rival is outshone.
pub fn rival_defeat(index: u32) -> String {
    match RIVALS.get(index as usize) {
        Some((_, line)) => line.to_string(),
        None => "Gary's star is outshone. Its planets apply to orbit your house.".to_string(),
    }
}

/// Local-news headlines for a visibility tier.
pub fn headlines(tier: usize) -> &'static [&'static str] {
    match tier {
        0 => &[
            "Tap the house to hang a bulb. Hire a nephew to hang more. Show Gary.",
            "LOCAL MAN FINDS BOX OF LIGHTS IN GARAGE, \"HAS IDEAS\"",
            "Gary's display described as \"tasteful\". You can do better than tasteful.",
        ],
        1 => &[
            "NEIGHBOUR SPOTTED ON LADDER AFTER DARK",
            "\"It's just a few lights,\" man tells wife, ordering more lights",
            "Gary seen at his window, counting your bulbs",
            "Hardware shop reports \"unusual run\" on extension leads",
        ],
        2 => &[
            "CUL-DE-SAC DISPLAY \"NOTICEABLE\", SAY DOG WALKERS",
            "Children ask to be driven past \"the bright house\" again",
            "Inflatable snowman \"watching us\", claims resident at number 9",
            "Collection tin by the gate described as \"heavy\"",
            "Auntie seen with her address book and a look of purpose",
        ],
        3 => &[
            "SUBURB DIVIDED OVER \"THE HOUSE\"",
            "Council receives its first formal complaint, and a request for the playlist",
            "Electricity retailer sends a thank-you hamper",
            "Local moths report \"best year ever\"",
        ],
        4 => &[
            "TRAFFIC REPORT: DELAYS ON THE MOTORWAY NEAR \"THAT GLOW\"",
            "Estate agent lists nearby home as \"naturally well lit\"",
            "Roosters three towns over now crowing at 11pm",
            "Nephews confirm they \"haven't been home since Tuesday\"",
            "Nan \"only made a few calls\"; four hundred more nephews report for duty",
        ],
        5 => &[
            "PILOTS ASKED TO STOP USING SUBURBAN HOUSE AS A WAYPOINT",
            "Airport considers second runway \"pointed the other way\"",
            "News helicopter refuses to leave, cites \"good light\"",
            "Night officially cancelled in three postcodes",
        ],
        6 => &[
            "ASTRONAUTS CONFIRM: HOUSE IS VISIBLE FROM SPACE",
            "Space station crew request blackout curtains",
            "Satellite imagery firm asks you to \"stop ruining the map\"",
            "Gary declines to comment",
        ],
        7 => &[
            "MOON NOW \"THE SECOND BRIGHTEST THING IN THE SKY\"",
            "Amateur astronomers form support group",
            "Tides reported \"confused\"",
            "Lunar rover casts a shadow for the first time at night",
        ],
        8 => &[
            "MARS PROBE PHOTOGRAPHS \"FESTIVE DOT\"",
            "Scientists revise the definition of \"daytime\"",
            "Power bill delivered by lorry",
            "Wise men report difficulty: \"too many stars to follow\"",
        ],
        _ => &[
            "DISTANT CIVILISATION SENDS MESSAGE: \"PLEASE DIM\"",
            "House reclassified as a main-sequence star",
            "Gary's descendants still not over it",
            "Christmas now observable in the cosmic background",
        ],
    }
}

/// Shown while lights hang dark for want of power.
pub const DARK_HEADLINES: [&str; 3] = [
    "More lights are up than the supply can light. Upgrade the power to switch the rest on.",
    "Crews \"still hanging them\" in the dark, by torchlight",
    "Fuse box making \"a noise\"",
];

/// Who stops for a look at each stage, and who comes to film it: as written in the news, and
/// (for the film crew) as shouted on the label that says to tap them.
pub const VISITORS: [(&str, &str, &str); 6] = [
    ("a coach party", "the news van", "NEWS VAN"),
    ("a coach party", "the news van", "NEWS VAN"),
    ("a charter flight", "the news helicopter", "NEWS HELICOPTER"),
    ("a capsule of space tourists", "a news satellite", "NEWS SATELLITE"),
    ("a passing survey probe", "a documentary probe", "DOCUMENTARY PROBE"),
    ("a tour saucer", "an alien news crew", "ALIEN NEWS CREW"),
];
