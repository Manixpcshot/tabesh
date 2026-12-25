//! Cheats that games have of their own, for single player. Tabesh only types
//! them: nothing is loaded into the game, and the codes do nothing online.

/// One of a game's codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    pub id: &'static str,
    pub text: &'static str,
    pub group: &'static str,
    /// The shared name of what it does; empty for codes named one by one.
    pub label: &'static str,
    /// RDR2 accepts some only after the player has bought a certain newspaper.
    pub newspaper: bool,
}

/// How a code gets into the game: the keys (scan codes, held together) that
/// open its console or chat, whether Enter sends the code, and the keys that
/// close what would otherwise stay open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub open: &'static [u16],
    pub enter: bool,
    pub close: &'static [u16],
    /// Case does not matter, so Shift is left alone.
    pub lowercase: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Typed {
    /// Names the explanation shown with the codes.
    pub how: &'static str,
    pub entry: Entry,
    pub codes: &'static [Code],
}

impl Typed {
    pub fn code(&self, id: &str) -> Option<&'static Code> {
        self.codes.iter().find(|code| code.id == id)
    }
}

const fn entry(open: &'static [u16], enter: bool, close: &'static [u16]) -> Entry {
    Entry {
        open,
        enter,
        close,
        lowercase: true,
    }
}

/// The console key, below Escape.
const CONSOLE: &[u16] = &[0x29];
pub const ENTER_KEY: u16 = 0x1C;
const ESCAPE: &[u16] = &[0x01];
const F5: &[u16] = &[0x3F];
const SLASH: &[u16] = &[0x35];
/// Ctrl, Shift and C.
const SIMS: &[u16] = &[0x1D, 0x2A, 0x2E];

/// A console that stays open until its key is pressed again.
const STAYS: Entry = entry(CONSOLE, true, CONSOLE);
/// T, the console of Deus Ex.
const T_KEY: &[u16] = &[0x14];
/// Shift and the key below Escape, Jedi Academy's console.
const SHIFT_CONSOLE: &[u16] = &[0x2A, 0x29];
/// Ctrl, Alt and the key below Escape, DOOM 3's console.
const CTRL_ALT_CONSOLE: &[u16] = &[0x1D, 0x38, 0x29];
/// Ctrl and X, SimCity 4's cheat box.
const CTRL_X: &[u16] = &[0x1D, 0x2D];
/// Alt and the key below Escape, Bannerlord's console.
const ALT_CONSOLE: &[u16] = &[0x38, 0x29];
/// Letters pressed during play, with nothing to open or send.
const PLAIN: Entry = entry(&[], false, &[]);

const fn code(group: &'static str, id: &'static str, text: &'static str) -> Code {
    Code {
        id,
        text,
        group,
        label: "",
        newspaper: false,
    }
}

const fn printed(group: &'static str, id: &'static str, text: &'static str) -> Code {
    Code {
        id,
        text,
        group,
        label: "",
        newspaper: true,
    }
}

/// A code named by what it does.
const fn named(group: &'static str, label: &'static str, text: &'static str) -> Code {
    Code {
        id: label,
        text,
        group,
        label,
        newspaper: false,
    }
}

pub static GTA_V: Typed = Typed {
    how: "gta-v",
    entry: entry(CONSOLE, true, &[]),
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
    how: "rdr2",
    // The player opens the box first.
    entry: Entry {
        open: &[],
        enter: true,
        close: &[],
        lowercase: false,
    },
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

static HALF_LIFE: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("setup", "enable", "sv_cheats 1"),
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("combat", "all_weapons", "impulse 101"),
    ],
};

static PORTAL: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("setup", "enable", "sv_cheats 1"),
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("world", "portal_gun", "upgrade_portalgun"),
    ],
};

static LEFT_4_DEAD: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("setup", "enable", "sv_cheats 1"),
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "health", "give health"),
        named("combat", "ammo", "sv_infinite_ammo 1"),
        named("combat", "kill_all", "kill all"),
    ],
};

static SKYRIM: Typed = Typed {
    how: "bethesda",
    entry: STAYS,
    codes: &[
        named("player", "god", "tgm"),
        named("player", "noclip", "tcl"),
        named("player", "speed", "player.setav speedmult 200"),
        named("money", "money", "player.additem f 1000"),
        named("money", "carry", "player.modav carryweight 1000"),
        named("player", "stamina", "player.modav stamina 1000"),
        named("combat", "freeze_ai", "tai"),
        named("player", "spells", "psb"),
        named("combat", "kill_all", "killall"),
        named("world", "all_map", "tmm 1"),
    ],
};

static FALLOUT: Typed = Typed {
    how: "bethesda",
    entry: STAYS,
    codes: &[
        named("player", "god", "tgm"),
        named("player", "noclip", "tcl"),
        named("player", "speed", "player.setav speedmult 200"),
        named("money", "money", "player.additem f 1000"),
        named("money", "carry", "player.modav carryweight 1000"),
        named("combat", "freeze_ai", "tai"),
        named("combat", "kill_all", "killall"),
        named("world", "all_map", "tmm 1"),
    ],
};

static STARFIELD: Typed = Typed {
    how: "bethesda",
    entry: STAYS,
    codes: &[
        named("player", "god", "tgm"),
        named("player", "noclip", "tcl"),
        named("money", "money", "player.additem f 10000"),
        named("combat", "freeze_ai", "tai"),
        named("combat", "kill_all", "killall"),
    ],
};

/// F12, Max Payne's console.
const F12: &[u16] = &[0x58];

static MAX_PAYNE: Typed = Typed {
    how: "maxpayne",
    entry: entry(F12, true, F12),
    codes: &[
        named("player", "god", "god"),
        named("player", "health", "gethealth"),
        named("combat", "all_weapons", "getallweapons"),
        named("combat", "ammo", "getinfiniteammo"),
    ],
};

/// Enter, Subnautica's console.
const ENTER: &[u16] = &[ENTER_KEY];
/// Tab, ARK's console.
const TAB: &[u16] = &[0x0F];
/// F1, the console of 7 Days to Die.
const F1: &[u16] = &[0x3B];

static SUBNAUTICA: Typed = Typed {
    how: "subnautica",
    entry: entry(ENTER, true, &[]),
    codes: &[
        named("player", "god", "nodamage"),
        named("player", "oxygen", "oxygen"),
        named("player", "ghost", "invisible"),
        named("money", "free_craft", "nocost"),
        named("money", "instant_build", "fastbuild"),
        named("world", "day", "day"),
        named("world", "night", "night"),
    ],
};

static ARK: Typed = Typed {
    how: "ark",
    entry: entry(TAB, true, &[]),
    codes: &[
        named("player", "god", "god"),
        named("player", "infinite_stats", "infinitestats"),
        named("player", "fly", "fly"),
        named("player", "walk", "walk"),
    ],
};

static ISAAC: Typed = Typed {
    how: "isaac",
    entry: entry(CONSOLE, true, ESCAPE),
    codes: &[
        named("player", "god", "debug 3"),
        named("combat", "damage", "debug 4"),
        named("combat", "charges", "debug 8"),
        named("combat", "kill_all", "debug 10"),
    ],
};

static SEVEN_DAYS: Typed = Typed {
    how: "sevendays",
    entry: entry(F1, true, F1),
    codes: &[
        named("setup", "enable", "dm"),
        named("player", "creative", "cm"),
        named("player", "experience", "giveselfxp 1000"),
    ],
};

static FEAR: Typed = Typed {
    how: "fear",
    entry: entry(T_KEY, true, &[]),
    codes: &[
        named("player", "god", "god"),
        named("player", "health", "health"),
        named("player", "armor", "armor"),
        named("combat", "all_weapons", "kfa"),
    ],
};

static BLOODLINES: Typed = Typed {
    how: "bloodlines",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("player", "experience", "giftxp 1000"),
        named("money", "money", "money 1000"),
    ],
};

static UT_2004: Typed = Typed {
    how: "ut2004",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "fly", "fly"),
        named("player", "walk", "walk"),
        named("player", "noclip", "ghost"),
        named("combat", "all_weapons", "loaded"),
        named("combat", "ammo", "allammo"),
    ],
};

static QUAKE_3: Typed = Typed {
    how: "quake3",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("combat", "all_weapons", "give all"),
    ],
};

static CRUSADER_KINGS_2: Typed = Typed {
    how: "paradox",
    entry: STAYS,
    codes: &[
        named("money", "money", "cash 5000"),
        named("money", "prestige", "prestige 5000"),
        named("money", "piety", "piety 5000"),
    ],
};

static QUAKE: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("combat", "all_weapons", "impulse 9"),
    ],
};

static QUAKE_2: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("combat", "all_weapons", "give all"),
    ],
};

static DOOM: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "god", "iddqd"),
        named("player", "noclip", "idclip"),
        named("combat", "all_weapons", "idkfa"),
        named("combat", "ammo", "idfa"),
        named("world", "all_map", "iddt"),
    ],
};

static GTA_3: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "health", "GESUNDHEIT"),
        named("player", "armor", "TORTOISE"),
        named("combat", "all_weapons", "GUNSGUNSGUNS"),
        named("money", "money", "IFIWEREARICHMAN"),
        named("wanted", "no_wanted", "NOPOLICEPLEASE"),
        named("wanted", "wanted_up", "MOREPOLICEPLEASE"),
        named("vehicles", "tank", "GIVEUSATANK"),
    ],
};

static VICE_CITY: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "health", "ASPIRINE"),
        named("player", "armor", "PRECIOUSPROTECTION"),
        named("combat", "weapons_1", "THUGSTOOLS"),
        named("combat", "weapons_2", "PROFESSIONALTOOLS"),
        named("combat", "weapons_3", "NUTTERTOOLS"),
        named("wanted", "no_wanted", "LEAVEMEALONE"),
        named("wanted", "wanted_up", "YOUWONTTAKEMEALIVE"),
        named("vehicles", "tank", "PANZER"),
    ],
};

static SAN_ANDREAS: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "health_money", "HESOYAM"),
        named("player", "god", "BAGUVIX"),
        named("combat", "weapons_1", "LXGIWYL"),
        named("combat", "weapons_2", "KJKSZPJ"),
        named("combat", "weapons_3", "UZUMYMW"),
        named("combat", "ammo", "FULLCLIP"),
        named("wanted", "no_wanted", "AEZAKMI"),
        named("wanted", "wanted_down", "ASNAEB"),
        named("vehicles", "jetpack", "ROCKETMAN"),
        named("vehicles", "tank", "AIWPRTON"),
        named("vehicles", "jet", "JUMPJET"),
    ],
};

static VALHEIM: Typed = Typed {
    how: "valheim",
    entry: entry(F5, true, F5),
    codes: &[
        named("setup", "enable", "devcommands"),
        named("player", "god", "god"),
        named("player", "ghost", "ghost"),
        named("player", "health", "heal"),
        named("combat", "kill_all", "killall"),
        named("world", "all_map", "exploremap"),
        named("world", "day", "tod 0.5"),
    ],
};

static SIMS_4: Typed = Typed {
    how: "sims",
    entry: entry(SIMS, true, ESCAPE),
    codes: &[
        named("setup", "enable", "testingcheats true"),
        named("money", "money", "motherlode"),
        named("money", "money_small", "kaching"),
        named("money", "free_build", "freerealestate on"),
        named("world", "build_anything", "bb.moveobjects on"),
    ],
};

static AGE_OF_EMPIRES_2: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "food", "cheese steak jimmy's"),
        named("money", "wood", "lumberjack"),
        named("money", "gold", "robin hood"),
        named("money", "stone", "rock on"),
        named("world", "all_map", "marco"),
        named("world", "no_fog", "polo"),
        named("world", "instant_build", "aegis"),
        named("combat", "car", "how do you turn this on"),
        named("combat", "win", "i r winner"),
    ],
};

static TRUCK_SIMULATOR: Typed = Typed {
    how: "truck",
    entry: STAYS,
    codes: &[
        named("world", "traffic_off", "g_traffic 0"),
        named("world", "traffic_on", "g_traffic 1"),
        named("world", "noon", "g_set_time 12"),
        named("world", "midnight", "g_set_time 0"),
        named("world", "time_fast", "warp 5"),
        named("world", "time_normal", "warp 1"),
    ],
};

static SIMS_3: Typed = Typed {
    how: "sims",
    entry: entry(SIMS, true, &[]),
    codes: &[
        named("setup", "enable", "testingcheatsenabled true"),
        named("money", "money", "motherlode"),
        named("money", "money_small", "kaching"),
        named("money", "free_build", "freerealestate on"),
        named("world", "build_anything", "moveobjects on"),
    ],
};

static SIMS_2: Typed = Typed {
    how: "simbox",
    entry: entry(SIMS, true, &[]),
    codes: &[
        named("money", "money", "motherlode"),
        named("money", "money_small", "kaching"),
        named("world", "build_anything", "moveobjects on"),
    ],
};

static SIMS_1: Typed = Typed {
    how: "simbox",
    entry: entry(SIMS, true, &[]),
    codes: &[
        named("money", "money_small", "rosebud"),
        named("world", "build_anything", "move_objects on"),
    ],
};

static SIMCITY_4: Typed = Typed {
    how: "simcity",
    entry: entry(CTRL_X, true, &[]),
    codes: &[
        named("money", "money_small", "weaknesspays"),
        named("world", "free_power", "fightthepower"),
        named("world", "free_water", "howdryiam"),
        named("money", "unlock_rewards", "you don't deserve it"),
    ],
};

static STARCRAFT: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "money", "show me the money"),
        named("player", "god", "power overwhelming"),
        named("world", "instant_build", "operation cwal"),
        named("world", "all_map", "black sheep wall"),
        named("combat", "win", "there is no cow level"),
    ],
};

static WARCRAFT_3: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("player", "god", "whosyourdaddy"),
        named("money", "gold", "keysersoze 1000"),
        named("money", "wood", "leafittome 1000"),
        named("world", "instant_build", "warpten"),
        named("world", "all_map", "iseedeadpeople"),
    ],
};

static AGE_OF_EMPIRES_2_HD: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "food", "cheese steak jimmy's"),
        named("money", "wood", "lumberjack"),
        named("money", "gold", "robin hood"),
        named("money", "stone", "rock on"),
        named("world", "all_map", "marco"),
        named("world", "no_fog", "polo"),
        named("world", "instant_build", "aegis"),
        named("combat", "win", "i r winner"),
    ],
};

static HEARTS_OF_IRON_4: Typed = Typed {
    how: "paradox",
    entry: STAYS,
    codes: &[
        named("money", "political_power", "pp 999"),
        named("money", "manpower", "manpower 1000000"),
        named("world", "all_map", "fow"),
        named("world", "instant_build", "instantconstruction"),
    ],
};

static CRUSADER_KINGS_3: Typed = Typed {
    how: "paradox",
    entry: STAYS,
    codes: &[
        named("money", "money", "gold 5000"),
        named("money", "prestige", "prestige 5000"),
        named("money", "piety", "piety 5000"),
    ],
};

static EUROPA_4: Typed = Typed {
    how: "paradox",
    entry: STAYS,
    codes: &[
        named("money", "money", "cash 5000"),
        named("money", "manpower", "manpower 1000"),
        named("money", "admin_power", "adm 999"),
        named("money", "diplo_power", "dip 999"),
        named("money", "military_power", "mil 999"),
    ],
};

static STELLARIS: Typed = Typed {
    how: "paradox",
    entry: STAYS,
    codes: &[
        named("money", "energy", "cash 5000"),
        named("money", "influence", "influence 500"),
        named("money", "research_all", "research_technologies"),
        named("world", "instant_build", "instant_build"),
        named("world", "all_map", "survey"),
    ],
};

static FACTORIO: Typed = Typed {
    how: "factorio",
    entry: STAYS,
    codes: &[
        named("player", "creative", "/c game.player.cheat_mode=true"),
        named("money", "research_all", "/c game.player.force.research_all_technologies()"),
        named("player", "speed", "/c game.player.character_running_speed_modifier=1"),
    ],
};

static DONT_STARVE: Typed = Typed {
    how: "dontstarve",
    entry: entry(CONSOLE, true, &[]),
    codes: &[
        named("player", "god", "c_godmode()"),
        named("money", "free_craft", "c_freecrafting()"),
        named("player", "health", "c_sethealth(1)"),
    ],
};

static BANNERLORD: Typed = Typed {
    how: "bannerlord",
    entry: entry(ALT_CONSOLE, true, ALT_CONSOLE),
    codes: &[
        named("money", "money", "campaign.add_gold_to_hero 100000"),
    ],
};

static WITCHER_3: Typed = Typed {
    how: "witcher",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "health", "healme"),
        named("money", "money", "addmoney(10000)"),
        named("player", "level_up", "levelup"),
    ],
};

static GARRYS_MOD: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("setup", "enable", "sv_cheats 1"),
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
    ],
};

static AGE_OF_EMPIRES_1: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "food", "pepperoni pizza"),
        named("money", "wood", "woodstock"),
        named("money", "gold", "coinage"),
        named("money", "stone", "quarry"),
        named("world", "all_map", "reveal map"),
        named("world", "no_fog", "no fog"),
        named("world", "instant_build", "steroids"),
    ],
};

static AGE_OF_EMPIRES_3: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "food", "medium rare please"),
        named("money", "gold", "give me liberty or give me coin"),
        named("world", "all_map", "x marks the spot"),
        named("world", "instant_build", "speed always wins"),
    ],
};

static AGE_OF_MYTHOLOGY: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "food", "junk food night"),
        named("money", "wood", "trojan horse for sale"),
        named("money", "gold", "atm of erebus"),
        named("money", "favor", "mount olympus"),
        named("world", "all_map", "lay of the land"),
    ],
};

static WARCRAFT_2: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "money", "glittering prizes"),
        named("player", "god", "it is a good day to die"),
        named("world", "all_map", "on screen"),
    ],
};

static EMPIRE_EARTH: Typed = Typed {
    how: "aoe",
    entry: entry(&[ENTER_KEY], true, &[]),
    codes: &[
        named("money", "resources", "all your base are belong to us"),
        named("money", "gold", "atm"),
        named("world", "all_map", "asus drivers"),
    ],
};

static DUKE_3D: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "god", "dncornholio"),
        named("combat", "all_items", "dnstuff"),
        named("player", "noclip", "dnclip"),
    ],
};

static HERETIC: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "god", "quicken"),
        named("combat", "all_weapons", "rambo"),
        named("player", "noclip", "kitty"),
        named("player", "health", "ponce"),
    ],
};

static HEXEN: Typed = Typed {
    how: "classic",
    entry: PLAIN,
    codes: &[
        named("player", "god", "satan"),
        named("combat", "all_weapons", "nra"),
        named("player", "noclip", "casper"),
        named("player", "health", "clubmed"),
    ],
};

static UNREAL: Typed = Typed {
    how: "source",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("combat", "ammo", "allammo"),
        named("player", "fly", "fly"),
        named("player", "noclip", "ghost"),
        named("player", "walk", "walk"),
    ],
};

static DEUS_EX: Typed = Typed {
    how: "deusex",
    entry: entry(T_KEY, true, &[]),
    codes: &[
        named("setup", "enable", "set DeusEx.JCDentonMale bCheatsEnabled True"),
        named("player", "god", "god"),
        named("combat", "ammo", "allammo"),
        named("combat", "all_weapons", "allweapons"),
    ],
};

static MORROWIND: Typed = Typed {
    how: "bethesda",
    entry: STAYS,
    codes: &[
        named("player", "god", "tgm"),
        named("player", "noclip", "tcl"),
        named("combat", "freeze_ai", "tai"),
        named("world", "all_map", "fillmap"),
    ],
};

static NEVERWINTER: Typed = Typed {
    how: "neverwinter",
    entry: STAYS,
    codes: &[
        named("setup", "enable", "DebugMode 1"),
        named("player", "god", "dm_god"),
        named("money", "money", "dm_givegold 10000"),
        named("player", "level_up", "dm_givelevel 1"),
    ],
};

static KOTOR: Typed = Typed {
    how: "kotor",
    entry: STAYS,
    codes: &[
        named("player", "health", "heal"),
        named("money", "money", "givecredits 1000"),
        named("player", "experience", "addexp 1000"),
    ],
};

static JEDI_ACADEMY: Typed = Typed {
    how: "jedi",
    entry: entry(SHIFT_CONSOLE, true, SHIFT_CONSOLE),
    codes: &[
        named("setup", "enable", "helpusobi 1"),
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("combat", "all_weapons", "give all"),
    ],
};

static DOOM_3: Typed = Typed {
    how: "idtech",
    entry: entry(CTRL_ALT_CONSOLE, true, CTRL_ALT_CONSOLE),
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("combat", "all_weapons", "give all"),
    ],
};

static CALL_OF_DUTY: Typed = Typed {
    how: "cod",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("player", "fly", "ufo"),
        named("combat", "all_weapons", "give all"),
    ],
};

static CRYSIS: Typed = Typed {
    how: "crysis",
    entry: STAYS,
    codes: &[
        named("player", "god", "i_godmode 1"),
        named("player", "armor", "g_suitarmorhealthvalue = 9999"),
        named("combat", "ammo", "i_unlimitedammo 1"),
        named("combat", "all_weapons", "i_noweaponlimit 1"),
    ],
};

/// Ctrl and Space, the console of the Infinity Engine games.
const CTRL_SPACE: &[u16] = &[0x1D, 0x39];

static INFINITY_ENGINE: Typed = Typed {
    how: "bg",
    // Lua is case-sensitive here, so the letters are typed as written.
    entry: Entry {
        open: CTRL_SPACE,
        enter: true,
        close: CTRL_SPACE,
        lowercase: false,
    },
    codes: &[
        named("player", "health", "C:HealParty()"),
        named("money", "money", "C:GiveGold(5000)"),
        named("player", "experience", "C:SetCurrentXP(5000)"),
    ],
};

static WOLFENSTEIN: Typed = Typed {
    how: "wolf",
    entry: STAYS,
    codes: &[
        named("player", "god", "god"),
        named("player", "noclip", "noclip"),
        named("player", "notarget", "notarget"),
        named("combat", "all_weapons", "give all"),
    ],
};

static MEDAL_OF_HONOR: Typed = Typed {
    how: "moh",
    entry: STAYS,
    codes: &[
        named("player", "god", "wuss"),
        named("player", "noclip", "noclip"),
    ],
};

pub static INZOI: Typed = Typed {
    how: "inzoi",
    entry: Entry {
        open: SIMS,
        enter: true,
        close: &[],
        lowercase: false,
    },
    codes: &[
        named("money", "money", "addMoney 500000"),
        named("money", "meow_coins", "addMeowCoin 1000"),
        named("money", "resort_coins", "addResortCoin 500"),
        named("money", "no_bills", "stopUtilitybills true"),
    ],
};

pub static MINECRAFT_JAVA: Typed = Typed {
    how: "minecraft",
    entry: entry(SLASH, true, &[]),
    codes: &[
        named("player", "creative", "gamemode creative"),
        named("player", "survival", "gamemode survival"),
        named("player", "spectator", "gamemode spectator"),
        named("player", "night_vision", "effect give @s night_vision 3600"),
        named("money", "diamonds", "give @s diamond 64"),
        named("world", "day", "time set day"),
        named("world", "noon", "time set noon"),
        named("world", "night", "time set night"),
        named("world", "clear_sky", "weather clear"),
        named("world", "rain", "weather rain"),
    ],
};

/// The games found in stores that have codes, by their titles as [`plain`]
/// leaves them.
static BY_TITLE: &[(&str, &[&str], &Typed)] = &[
    (
        "Subnautica · Below Zero",
        &["subnautica", "subnauticabelowzero"],
        &SUBNAUTICA,
    ),
    (
        "ARK: Survival Evolved",
        &["arksurvivalevolved"],
        &ARK,
    ),
    (
        "The Binding of Isaac: Rebirth",
        &["thebindingofisaacrebirth"],
        &ISAAC,
    ),
    (
        "7 Days to Die",
        &["7daystodie"],
        &SEVEN_DAYS,
    ),
    (
        "F.E.A.R.",
        &["fear", "fearultimateshooteredition", "fearplatinum"],
        &FEAR,
    ),
    (
        "Vampire: The Masquerade · Bloodlines",
        &["vampirethemasqueradebloodlines"],
        &BLOODLINES,
    ),
    (
        "Unreal Tournament · Unreal Tournament 2004",
        &[
            "unrealtournament",
            "unrealtournamentgameoftheyear",
            "unrealtournamentgameoftheyearedition",
            "unrealtournament2004",
            "unrealtournament2004editorschoiceedition",
        ],
        &UT_2004,
    ),
    (
        "Quake III Arena",
        &["quakeiiiarena", "quake3arena"],
        &QUAKE_3,
    ),
    (
        "Crusader Kings II",
        &["crusaderkingsii"],
        &CRUSADER_KINGS_2,
    ),
    (
        "Max Payne · Max Payne 2",
        &["maxpayne", "maxpayne2thefallofmaxpayne"],
        &MAX_PAYNE,
    ),
    (
        "Half-Life · Half-Life 2 · Black Mesa",
        &["halflife", "halflife2", "halflife2episodeone", "halflife2episodetwo", "blackmesa", "halflifeopposingforce", "halflifeblueshift"],
        &HALF_LIFE,
    ),
    (
        "Portal · Portal 2",
        &["portal", "portal2"],
        &PORTAL,
    ),
    (
        "Left 4 Dead · Left 4 Dead 2",
        &["left4dead", "left4dead2"],
        &LEFT_4_DEAD,
    ),
    (
        "The Elder Scrolls V: Skyrim",
        &["theelderscrollsvskyrim", "theelderscrollsvskyrimspecialedition"],
        &SKYRIM,
    ),
    (
        "Fallout 3 · New Vegas · Fallout 4 · Oblivion",
        &[
            "fallout3",
            "fallout3gameoftheyearedition",
            "falloutnewvegas",
            "fallout4",
            "theelderscrollsivoblivion",
            "theelderscrollsivobliviongameoftheyearedition",
            "theelderscrollsivobliviongameoftheyeareditiondeluxe",
            "theelderscrollsivoblivionremastered",
        ],
        &FALLOUT,
    ),
    (
        "Starfield",
        &["starfield"],
        &STARFIELD,
    ),
    (
        "Quake",
        &["quake"],
        &QUAKE,
    ),
    (
        "Quake II",
        &["quakeii", "quake2"],
        &QUAKE_2,
    ),
    (
        "DOOM (1993) · DOOM II",
        &["doom1993", "doomii", "theultimatedoom", "ultimatedoom", "doomdoomii", "doomiihellonearth"],
        &DOOM,
    ),
    (
        "Grand Theft Auto III",
        &["grandtheftautoiii", "grandtheftauto3", "grandtheftautoiiithedefinitiveedition"],
        &GTA_3,
    ),
    (
        "Grand Theft Auto: Vice City",
        &["grandtheftautovicecity", "grandtheftautovicecitythedefinitiveedition"],
        &VICE_CITY,
    ),
    (
        "Grand Theft Auto: San Andreas",
        &["grandtheftautosanandreas", "grandtheftautosanandreasthedefinitiveedition"],
        &SAN_ANDREAS,
    ),
    (
        "Valheim",
        &["valheim"],
        &VALHEIM,
    ),
    (
        "The Sims 4",
        &["thesims4"],
        &SIMS_4,
    ),
    (
        "Age of Empires II: Definitive Edition · Age of Empires IV",
        &["ageofempiresiidefinitiveedition", "ageofempiresiv", "ageofempiresivanniversaryedition"],
        &AGE_OF_EMPIRES_2,
    ),
    (
        "Euro Truck Simulator 2",
        &["eurotrucksimulator2"],
        &TRUCK_SIMULATOR,
    ),
    (
        "American Truck Simulator",
        &["americantrucksimulator"],
        &TRUCK_SIMULATOR,
    ),
    (
        "The Sims 3",
        &["thesims3"],
        &SIMS_3,
    ),
    (
        "The Sims 2",
        &["thesims2", "thesims2legacycollection"],
        &SIMS_2,
    ),
    (
        "The Sims (1)",
        &["thesims", "thesimslegacycollection"],
        &SIMS_1,
    ),
    (
        "SimCity 4",
        &["simcity4", "simcity4deluxe", "simcity4deluxeedition"],
        &SIMCITY_4,
    ),
    (
        "StarCraft · StarCraft: Remastered",
        &["starcraft", "starcraftremastered"],
        &STARCRAFT,
    ),
    (
        "Warcraft III",
        &["warcraftiii", "warcraftiiireforged"],
        &WARCRAFT_3,
    ),
    (
        "Age of Empires II: HD Edition",
        &["ageofempiresii2013", "ageofempiresiihdedition"],
        &AGE_OF_EMPIRES_2_HD,
    ),
    (
        "Hearts of Iron IV",
        &["heartsofironiv"],
        &HEARTS_OF_IRON_4,
    ),
    (
        "Crusader Kings III",
        &["crusaderkingsiii"],
        &CRUSADER_KINGS_3,
    ),
    (
        "Europa Universalis IV",
        &["europauniversalisiv"],
        &EUROPA_4,
    ),
    (
        "Stellaris",
        &["stellaris"],
        &STELLARIS,
    ),
    (
        "Factorio",
        &["factorio"],
        &FACTORIO,
    ),
    (
        "Don't Starve",
        &["dontstarve"],
        &DONT_STARVE,
    ),
    (
        "Mount & Blade II: Bannerlord",
        &["mountbladeiibannerlord"],
        &BANNERLORD,
    ),
    (
        "The Witcher 3: Wild Hunt",
        &["thewitcher3wildhunt", "thewitcher3wildhuntcompleteedition", "thewitcher3wildhuntgameoftheyearedition"],
        &WITCHER_3,
    ),
    (
        "Garry's Mod",
        &["garrysmod"],
        &GARRYS_MOD,
    ),
    (
        "Age of Empires: Definitive Edition",
        &["ageofempiresdefinitiveedition"],
        &AGE_OF_EMPIRES_1,
    ),
    (
        "Age of Empires III",
        &["ageofempiresiii", "ageofempiresiiidefinitiveedition", "ageofempiresiiicompletecollection"],
        &AGE_OF_EMPIRES_3,
    ),
    (
        "Age of Mythology",
        &["ageofmythology", "ageofmythologyextendededition"],
        &AGE_OF_MYTHOLOGY,
    ),
    (
        "Warcraft II",
        &["warcraftii", "warcraftiiremastered", "warcraftiibattlenetedition"],
        &WARCRAFT_2,
    ),
    (
        "Empire Earth",
        &["empireearth", "empireearthgoldedition"],
        &EMPIRE_EARTH,
    ),
    (
        "Duke Nukem 3D",
        &["dukenukem3d", "dukenukem3datomicedition", "dukenukem3d20thanniversaryworldtour"],
        &DUKE_3D,
    ),
    (
        "Heretic",
        &["heretic", "hereticshadowoftheserpentriders"],
        &HERETIC,
    ),
    (
        "Hexen",
        &["hexen", "hexenbeyondheretic"],
        &HEXEN,
    ),
    (
        "Unreal Gold",
        &["unreal", "unrealgold"],
        &UNREAL,
    ),
    (
        "Deus Ex",
        &["deusex", "deusexgameoftheyearedition"],
        &DEUS_EX,
    ),
    (
        "The Elder Scrolls III: Morrowind",
        &["theelderscrollsiiimorrowind", "theelderscrollsiiimorrowindgameoftheyearedition"],
        &MORROWIND,
    ),
    (
        "Neverwinter Nights: Enhanced Edition · Neverwinter Nights 2",
        &["neverwinternightsenhancededition", "neverwinternights2", "neverwinternights2complete"],
        &NEVERWINTER,
    ),
    (
        "STAR WARS: Knights of the Old Republic · Knights of the Old Republic II",
        &[
            "starwarsknightsoftheoldrepublic",
            "starwarsknightsoftheoldrepublicii",
            "starwarsknightsoftheoldrepubliciithesithlords",
        ],
        &KOTOR,
    ),
    (
        "STAR WARS Jedi Knight: Jedi Outcast · Jedi Academy",
        &["starwarsjediknightiijedioutcast", "starwarsjediknightjediacademy"],
        &JEDI_ACADEMY,
    ),
    (
        "DOOM 3 · Quake 4",
        &["doom3", "quake4"],
        &DOOM_3,
    ),
    (
        "Call of Duty · Call of Duty: Modern Warfare · Call of Duty: World at War",
        &[
            "callofduty",
            "callofduty2",
            "callofduty4modernwarfare",
            "callofdutymodernwarfare",
            "callofdutymodernwarfare2",
            "callofdutymodernwarfare2remastered",
            "callofdutymodernwarfare3",
            "callofduty5worldatwar",
            "callofdutyworldatwar",
        ],
        &CALL_OF_DUTY,
    ),
    (
        "Crysis · Crysis Warhead",
        &["crysis", "crysiswarhead", "crysisremastered"],
        &CRYSIS,
    ),
    (
        "Baldur's Gate: Enhanced Edition · Icewind Dale: Enhanced Edition · Planescape: Torment Enhanced Edition",
        &[
            "baldursgateenhancededition",
            "baldursgateiienhancededition",
            "baldursgate2enhancededition",
            "icewinddaleenhancededition",
            "planescapetormentenhancededition",
        ],
        &INFINITY_ENGINE,
    ),
    (
        "Return to Castle Wolfenstein",
        &["returntocastlewolfenstein"],
        &WOLFENSTEIN,
    ),
    (
        "Medal of Honor: Allied Assault",
        &[
            "medalofhonoralliedassault",
            "medalofhonoralliedassaultspearhead",
            "medalofhonoralliedassaultbreakthrough",
        ],
        &MEDAL_OF_HONOR,
    ),
];

/// Letters and digits only, in lower case: stores differ in the rest.
fn plain(title: &str) -> String {
    title
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The codes of a game known only by its title.
pub fn for_title(title: &str) -> Option<&'static Typed> {
    let title = plain(title);
    BY_TITLE
        .iter()
        .find(|(_, names, _)| names.contains(&title.as_str()))
        .map(|&(_, _, typed)| typed)
}

/// The names of those games, to show what has codes.
pub fn supported() -> impl Iterator<Item = &'static str> {
    BY_TITLE.iter().map(|&(shown, _, _)| shown)
}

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
                '-' => Some((0x0C, false)),
                '_' => Some((0x0C, true)),
                '\'' => Some((0x28, false)),
                '"' => Some((0x28, true)),
                ';' => Some((0x27, false)),
                ':' => Some((0x27, true)),
                '[' => Some((0x1A, false)),
                '{' => Some((0x1A, true)),
                ']' => Some((0x1B, false)),
                '}' => Some((0x1B, true)),
                '\\' => Some((0x2B, false)),
                '|' => Some((0x2B, true)),
                '`' => Some((0x29, false)),
                '~' => Some((0x29, true)),
                '@' => Some((0x03, true)),
                '!' => Some((0x02, true)),
                '#' => Some((0x04, true)),
                '$' => Some((0x05, true)),
                '%' => Some((0x06, true)),
                '^' => Some((0x07, true)),
                '&' => Some((0x08, true)),
                '*' => Some((0x09, true)),
                '(' => Some((0x0A, true)),
                ')' => Some((0x0B, true)),
                '=' => Some((0x0D, false)),
                '+' => Some((0x0D, true)),
                '<' => Some((0x33, true)),
                '>' => Some((0x34, true)),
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
        let found = BY_TITLE.iter().map(|&(_, _, typed)| typed);
        for typed in found.chain([&GTA_V, &RDR2, &MINECRAFT_JAVA, &INZOI]) {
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
    fn knows_games_by_their_titles() {
        assert_eq!(for_title("The Elder Scrolls V: Skyrim Special Edition"), Some(&SKYRIM));
        assert_eq!(for_title("Grand Theft Auto: San Andreas \u{2013} The Definitive Edition"), Some(&SAN_ANDREAS));
        assert_eq!(for_title("Portal\u{2122} 2"), Some(&PORTAL));
        assert_eq!(for_title("Call of Duty 4: Modern Warfare"), Some(&CALL_OF_DUTY));
        assert_eq!(for_title("Crysis Warhead"), Some(&CRYSIS));
        assert_eq!(for_title("Baldur's Gate: Enhanced Edition"), Some(&INFINITY_ENGINE));
        assert_eq!(for_title("Medal of Honor: Allied Assault"), Some(&MEDAL_OF_HONOR));
        assert_eq!(for_title("Age of Empires IV"), Some(&AGE_OF_EMPIRES_2));
        assert_eq!(for_title("Unreal Tournament"), Some(&UT_2004));
        assert_eq!(for_title("Neverwinter Nights 2: Complete"), Some(&NEVERWINTER));
        assert_eq!(for_title("Portal Knights"), None);
        assert_eq!(for_title("DOOM"), None);
    }

    #[test]
    fn types_like_a_us_keyboard() {
        assert_eq!(
            keystrokes("Qa1! ?.,_"),
            Some(vec![
                (0x10, true),
                (0x1E, false),
                (0x02, false),
                (0x02, true),
                (0x39, false),
                (0x35, true),
                (0x34, false),
                (0x33, false),
                (0x0C, true),
            ])
        );
        assert_eq!(keystrokes("é"), None);
        // The punctuation of a console command sentence.
        assert_eq!(
            keystrokes("C:x();"),
            Some(vec![(0x2E, true), (0x27, true), (0x2D, false), (0x0A, true), (0x0B, true), (0x27, false)])
        );
    }
}
