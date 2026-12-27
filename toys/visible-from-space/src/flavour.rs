//! Names and newspaper headlines: everything in the game that is only words.

/// How far away the display can be seen from, by visibility tier.
pub const VISIBLE_FROM: [&str; 10] = [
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
];

const STREETS: [&str; 6] = [
    "Maple Close",
    "Birchwood Avenue",
    "Summit Ridge Estates",
    "Grand Boulevard",
    "Regent's Crescent",
    "Billionaires' Row",
];

const RIVALS: [&str; 6] = [
    "Gary",
    "The Hendersons",
    "Councillor Pryce",
    "Brenda from the HOA",
    "Sir Nigel",
    "A Hedge Fund",
];

pub fn street_name(street: u32) -> String {
    let i = street as usize;
    if i < STREETS.len() {
        STREETS[i].to_string()
    } else {
        format!("Orbital Habitat, Ring {}", i - STREETS.len() + 1)
    }
}

pub fn rival_name(street: u32) -> String {
    let i = street as usize;
    if i < RIVALS.len() {
        RIVALS[i].to_string()
    } else {
        "Gary (he followed you)".to_string()
    }
}

/// Local-news headlines for a visibility tier.
pub fn headlines(tier: usize) -> &'static [&'static str] {
    match tier {
        0 => &[
            "Tap the house to flick the switch. Buy a string of lights. Show Gary.",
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
            "Street's shared fuse described as \"warm to the touch\"",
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
            "Family confirms dad \"hasn't come down off the roof since Tuesday\"",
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

/// Shown while the grid is overloaded.
pub const BROWNOUT_HEADLINES: [&str; 3] = [
    "BROWNOUT: your lights are drawing more than the supply can give. Upgrade the power.",
    "Street's lights dip every time your snowman inflates",
    "Fuse box making \"a noise\"",
];
