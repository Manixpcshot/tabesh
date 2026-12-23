//! GTA V and Red Dead Redemption 2 have cheats of their own for story mode.
//! Tabesh only types them: nothing is loaded into the game, and the codes do
//! nothing online.

/// One of a game's codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    pub id: &'static str,
    pub text: &'static str,
    pub group: &'static str,
    /// RDR2 accepts some only after the player has bought a certain newspaper.
    pub newspaper: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Typed {
    /// Whether the game has a console that a key opens (GTA V). Otherwise the
    /// player opens the game's text box first (RDR2).
    pub console: bool,
    pub codes: &'static [Code],
}

impl Typed {
    pub fn code(&self, id: &str) -> Option<&'static Code> {
        self.codes.iter().find(|code| code.id == id)
    }
}

const fn code(group: &'static str, id: &'static str, text: &'static str) -> Code {
    Code {
        id,
        text,
        group,
        newspaper: false,
    }
}

const fn printed(group: &'static str, id: &'static str, text: &'static str) -> Code {
    Code {
        id,
        text,
        group,
        newspaper: true,
    }
}

pub static GTA_V: Typed = Typed {
    console: true,
    codes: &[
        code("player", "painkiller", "PAINKILLER"),
        code("player", "turtle", "TURTLE"),
        code("player", "powerup", "POWERUP"),
        code("player", "toolup", "TOOLUP"),
        code("player", "skydive", "SKYDIVE"),
        code("player", "catchme", "CATCHME"),
        code("player", "gotgills", "GOTGILLS"),
        code("player", "hoptoit", "HOPTOIT"),
        code("wanted", "lawyerup", "LAWYERUP"),
        code("wanted", "fugitive", "FUGITIVE"),
        code("combat", "highex", "HIGHEX"),
        code("combat", "incendiary", "INCENDIARY"),
        code("combat", "hothands", "HOTHANDS"),
        code("combat", "deadeye", "DEADEYE"),
        code("world", "slowmo", "SLOWMO"),
        code("world", "floater", "FLOATER"),
        code("world", "makeitrain", "MAKEITRAIN"),
        code("world", "snowday", "SNOWDAY"),
        code("world", "liquor", "LIQUOR"),
        code("world", "skyfall", "SKYFALL"),
        code("vehicles", "buzzoff", "BUZZOFF"),
        code("vehicles", "comet", "COMET"),
        code("vehicles", "rapidgt", "RAPIDGT"),
        code("vehicles", "rocket", "ROCKET"),
        code("vehicles", "offroad", "OFFROAD"),
        code("vehicles", "bandit", "BANDIT"),
        code("vehicles", "vinewood", "VINEWOOD"),
        code("vehicles", "trashed", "TRASHED"),
        code("vehicles", "holein1", "HOLEIN1"),
        code("vehicles", "flyspray", "FLYSPRAY"),
        code("vehicles", "barnstorm", "BARNSTORM"),
        // These three work once the vehicle has been unlocked in the story.
        code("vehicles", "deathcar", "DEATHCAR"),
        code("vehicles", "extinct", "EXTINCT"),
        code("vehicles", "bubbles", "BUBBLES"),
    ],
};

pub static RDR2: Typed = Typed {
    console: false,
    codes: &[
        code("player", "flourish", "You flourish before you die"),
        code("player", "bounty", "Seek all the bounty of this place"),
        code("player", "deadeye", "Be greedy only for foresight"),
        code("player", "deadeye_1", "Guide me better"),
        code("player", "deadeye_2", "Make me better"),
        code("player", "deadeye_3", "I shall be better"),
        code("player", "deadeye_4", "I still seek more"),
        code("player", "deadeye_5", "I seek and I find"),
        printed("player", "stamina", "The lucky be strong evermore"),
        printed("player", "cores", "You seek more than the world offers"),
        printed("combat", "ammo", "Abundance is the dullest desire"),
        code("combat", "weapons_basic", "A simple life, a beautiful death"),
        code("combat", "weapons_stealth", "Death is silence"),
        code("combat", "weapons_gunslinger", "History is written by fools"),
        printed("combat", "weapons_heavy", "Greed is American virtue"),
        code("money", "money", "Greed is now a virtue"),
        code("wanted", "wanted_down", "You want freedom"),
        code("wanted", "bounty_clear", "You want everyone to go away"),
        code("wanted", "wanted_up", "You want punishment"),
        printed("wanted", "honor_max", "Virtue unearned is not virtue"),
        code("wanted", "honor_reset", "Balance. All is balance"),
        code("wanted", "honor_min", "You revel in your disgrace, I see"),
        code("horses", "horse_random", "You want something new"),
        code("horses", "horse_race", "Run! Run! Run!"),
        code("horses", "horse_superior", "You want more than you have"),
        code("horses", "horse_call", "Better than my dog"),
        code("horses", "horse_bond", "My kingdom is a horse"),
        printed("horses", "horse_war", "You are a beast built for war"),
        code("horses", "wagon", "The best of the old ways"),
        code("horses", "buggy", "Keep your dreams light"),
        code("horses", "wagon_simple", "Keep your dreams simple"),
        printed("horses", "wagon_circus", "Would you be happier as a clown?"),
        code("world", "recipes", "Eat of knowledge"),
        code("world", "camp", "Share"),
        code("world", "outfits", "Vanity. All is vanity"),
        printed("world", "map", "You long for sight and see nothing"),
        code("world", "drunk", "A fool on command"),
    ],
};

/// The console key, below Escape.
pub const CONSOLE_KEY: u16 = 0x29;
pub const ENTER_KEY: u16 = 0x1C;

/// The keys that type `text` on a US keyboard: scan code, and whether Shift is
/// held. `None` for a character no code uses.
pub fn keystrokes(text: &str) -> Option<Vec<(u16, bool)>> {
    text.chars()
        .map(|c| {
            let rows: [(&str, u16); 4] = [
                ("1234567890", 0x02),
                ("qwertyuiop", 0x10),
                ("asdfghjkl", 0x1E),
                ("zxcvbnm,./", 0x2C),
            ];
            let lower = c.to_ascii_lowercase();
            if let Some(key) = rows.iter().find_map(|(row, first)| {
                row.find(lower).map(|at| first + at as u16)
            }) {
                return Some((key, c.is_ascii_uppercase()));
            }
            match c {
                ' ' => Some((0x39, false)),
                '!' => Some((0x02, true)),
                '?' => Some((0x35, true)),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_can_be_typed_and_has_its_own_id() {
        for typed in [&GTA_V, &RDR2] {
            for code in typed.codes {
                assert!(keystrokes(code.text).is_some(), "{}", code.text);
                assert_eq!(typed.code(code.id), Some(code), "{}", code.id);
            }
        }
    }

    #[test]
    fn has_every_code_of_the_games() {
        assert_eq!(GTA_V.codes.len(), 34);
        assert_eq!(RDR2.codes.len(), 37);
    }

    #[test]
    fn types_like_a_us_keyboard() {
        assert_eq!(
            keystrokes("Qa1! ?.,"),
            Some(vec![
                (0x10, true),
                (0x1E, false),
                (0x02, false),
                (0x02, true),
                (0x39, false),
                (0x35, true),
                (0x34, false),
                (0x33, false),
            ])
        );
        assert_eq!(keystrokes("é"), None);
    }
}
