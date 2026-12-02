//! The cards each of HDT's counters is about (every printing), worked out from the
//! names in HDT's counter list and the card data. Generated; see counters.rs.
//! A few lists are for counters this tracker doesn't keep (Anachronos, Ashalon,
//! Animal Companion, self-damage, Deathwing).
#![allow(dead_code)]

pub const ABYSSAL_CURSE_TOKEN: &[&str] = &["TSC_955t"];
pub const DEFENSE_MATRIX: &[&str] = &["TTN_401e"];
pub const KILJAEDEN_PORTAL: &[&str] = &["GDB_145e"];
pub const MOON_CYCLE: &[&str] = &["EDR_895t"];
pub const JADE_SALES: &[&str] = &["TOY_803e"];
pub const JADE_DISPLAY_CARD: &[&str] = &["TOY_803"];
pub const WHEEL_OF_DEATH_COUNTER: &[&str] = &["TOY_529e1"];
pub const UNBLOCK_LEYLINE: &[&str] = &["MEND_501t2e"];
pub const DIVE_GOLAKKA: &[&str] = &["TLC_426"];
pub const POGO_HOPPER_CARD: &[&str] = &["BOT_283"];
pub const CHAOTIC_TENDRIL_CARD: &[&str] = &["YOG_514"];
pub const ELWYNN_BOAR_CARD: &[&str] = &["SW_075"];
pub const CAPTURED_ARCHMAGE_CARD: &[&str] = &["JAIL_974"];
pub const YSONDRE_CARD: &[&str] = &["EDR_465"];
pub const VOID_SOUL_CARD: &[&str] = &["JAIL_732"];
pub const EMBOLDENED: &[&str] = &["MEND_803e", "MEND_803e2"];
pub const RECRUITS_MIGHT: &[&str] = &["MEND_800e"];
pub const RECRUITS_RESILIENCE: &[&str] = &["MEND_801e"];
pub const ALDOR_ATTENDANT_E: &[&str] = &["BT_020e"];
pub const ALDOR_TRUTHSEEKER_E: &[&str] = &["BT_026e"];
pub const INTERSTELLAR_LIBRAM_E: &[&str] = &["GDB_726e"];

pub const ABYSSAL_CURSE: &[&str] = &[
    "TSC_924", "TSC_955", "TSC_955t", "TSC_956", "TSC_959",
];
pub const AMOUNT_HEALED_THIS_GAME: &[&str] = &[
    "DAL_799",
];
pub const ANACHRONOS_TURN: &[&str] = &[
    "CORE_RLK_919", "RLK_919", "RLK_919e",
];
pub const ANIMAL_COMPANION: &[&str] = &[
    "CORE_NEW1_031", "CORE_OG_211", "DMF_123", "EDR_853", "LOEA02_10a", "LOEA02_10c", "LOOT_217", "MEND_300",
    "MEND_301", "MEND_303", "MEND_307", "NEW1_031", "NEW1_032", "NEW1_033", "NEW1_034", "OG_211",
    "TOY_353", "TUTR_NEW1_034", "VAN_NEW1_031", "VAN_NEW1_032", "VAN_NEW1_033", "VAN_NEW1_034",
];
pub const ASHALON_RIDGE_GUARDIAN: &[&str] = &[
    "TLC_229t14", "TLC_229t14e",
];
pub const ASTEROID_EXTRA_DAMAGE: &[&str] = &[
    "GDB_430",
];
pub const ASTRAL_AUTOMATON: &[&str] = &[
    "TTN_401", "TTN_401e",
];
pub const AVIANA_ELUNES_CHOSEN_TURN: &[&str] = &[
    "EDR_895", "EDR_895t",
];
pub const BEASTS_SUMMONED_THIS_GAME: &[&str] = &[
    "AT_041", "AV_291", "WON_003",
];
pub const BLOOD_RUNES_PLAYED: &[&str] = &[
    "BE_287",
];
pub const CAPTURED_ARCHMAGE: &[&str] = &[
    "JAIL_974",
];
pub const CARDS_DRAWN_THIS_GAME: &[&str] = &[
    "TOY_530",
];
pub const CARDS_DRAWN_THIS_TURN: &[&str] = &[
    "SW_037", "SW_454", "TOY_519", "TTN_841", "TTN_844", "YOG_402",
];
pub const CARDS_PLAYED_FOR2_MANA: &[&str] = &[
    "JAIL_470", "JAIL_474",
];
pub const CARDS_PLAYED_THIS_TURN: &[&str] = &[
    "AV_134", "CORE_ICC_910", "CORE_MAW_020", "CORE_REV_750", "CORE_REV_940", "DMF_519", "EX1_613", "FIR_919",
    "HERO_03m", "ICC_910", "JAIL_909", "MAW_020", "REV_750", "REV_940", "UNG_063", "VAN_EX1_613",
    "YOD_017",
];
pub const CARDS_THAT_DIDNT_START_IN_DECK_PLAYED: &[&str] = &[
    "DINO_409",
];
pub const CHAOTIC_TENDRIL: &[&str] = &[
    "YOG_514",
];
pub const COLOSSUS: &[&str] = &[
    "SC_758", "SC_762",
];
pub const CTHUN_ABILITIES_TRIGGERED: &[&str] = &[
    "BE_013", "BE_013t1", "BE_013t2", "BE_013t3", "BE_013t4", "BE_013t6",
];
pub const CTHUN: &[&str] = &[
    "HERO_06ah", "OG_280", "WON_135",
];
pub const DEATHRATTLE_MINIONS_SUMMONED_THIS_GAME: &[&str] = &[
    "BE_017",
];
pub const DEATHWING_DISCOUNT: &[&str] = &[
    "CATA_190h", "CATA_497", "CATA_497e",
];
pub const DISCOVERS_THIS_GAME: &[&str] = &[
    "GDB_237",
];
pub const DIVE_THE_GOLAKKA_DEPTHS_BUFF: &[&str] = &[
    "TLC_426",
];
pub const ELEMENTAL_TURN_SEQUENCE: &[&str] = &[
    "DRG_324", "WW_025", "WW_026", "WW_424",
];
pub const ELWYNN_BOAR: &[&str] = &[
    "SW_075",
];
pub const EXCAVATE_TIER: &[&str] = &[
    "DEEP_009", "DEEP_018", "DEEP_033", "DEEP_999t1", "DEEP_999t2", "DEEP_999t3", "DEEP_999t4", "DEEP_999t5",
    "LOE_016t", "MIS_916a", "WW_001", "WW_001t", "WW_001t11", "WW_001t12", "WW_001t13", "WW_001t14",
    "WW_001t16", "WW_001t17", "WW_001t18", "WW_001t2", "WW_001t23", "WW_001t24", "WW_001t25", "WW_001t26",
    "WW_001t27", "WW_001t3", "WW_001t4", "WW_001t5", "WW_001t7", "WW_001t8", "WW_001t9", "WW_002",
    "WW_009", "WW_322", "WW_334", "WW_352", "WW_378", "WW_380", "WW_412", "WW_417",
    "WW_426", "WW_442",
];
pub const EXPENSIVE_SPELLS_PLAYED: &[&str] = &[
    "LOOT_535",
];
pub const EXTRA_ANIMAL_COMPANION: &[&str] = &[
    "MEND_304",
];
pub const FATIGUE: &[&str] = &[
    "ETC_068", "ETC_069", "ETC_070", "ONY_034", "ONY_034t", "RLK_Prologue_BT_601", "Story_10_Illidan_003p", "Story_10_SkullofGuldan",
    "Story_10_SkullofGuldanSpell", "TB_HunterPrince_02", "TOY_401t", "YOG_301",
];
pub const FRIENDLY_ATTACKS_THIS_GAME: &[&str] = &[
    "CATA_568",
];
pub const FRIENDLY_MINIONS_DIED_THIS_GAME: &[&str] = &[
    "EDR_430", "EDR_888", "EDR_941",
];
pub const GALAKROND: &[&str] = &[
    "DRG_600", "DRG_610", "DRG_620", "DRG_650", "DRG_660",
];
pub const HERALD: &[&str] = &[
    "CATA_150", "CATA_151", "CATA_153", "CATA_154", "CATA_155", "CATA_156", "CATA_158", "CATA_160",
    "CATA_190h", "CATA_492", "CATA_497", "CATA_525", "CATA_530", "CATA_561", "CATA_565", "CATA_580",
    "CATA_722", "CATA_725", "CATA_726", "CATA_780", "CATA_785", "HERO_03bk",
];
pub const HERO_POWERS_THIS_GAME: &[&str] = &[
    "EDR_477",
];
pub const HOLY_SPELLS_PLAYED: &[&str] = &[
    "MIS_918",
];
pub const IMBUE: &[&str] = &[
    "EDR_445p", "EDR_448p", "EDR_449p", "EDR_845", "EDR_847p", "EDR_850p", "EDR_851p", "EDR_888",
    "END_000p", "END_003p", "HERO_06f",
];
pub const INFEST_THE_SCULLERY: &[&str] = &[
    "JAIL_200",
];
pub const JADE_DISPLAY: &[&str] = &[
    "TOY_803", "TOY_803e",
];
pub const JADE_GOLEM: &[&str] = &[
    "CFM_312", "CFM_343", "CFM_602", "CFM_690", "CFM_691", "CFM_707", "CFM_712_t01", "CFM_712_t04",
    "CFM_712_t07", "CFM_712_t20", "CFM_713", "CFM_715", "CFM_717", "CFM_902", "HERO_03by", "JAIL_504tt01",
    "JAIL_504tt04", "JAIL_504tt07", "JAIL_504tt20", "WON_067", "WON_070", "WON_078", "WON_082", "WON_084",
    "WON_118", "WON_136", "WON_303",
];
pub const KILJAEDEN: &[&str] = &[
    "GDB_145", "GDB_145e",
];
pub const LEYLINE_COST_REDUCTION: &[&str] = &[
    "MEND_501", "MEND_501t2e", "MEND_505",
];
pub const LEYLINE_EFFECT_INCREASE: &[&str] = &[
    "MEND_505", "MEND_506",
];
pub const LEYLINE_EXTRA_TRIGGER: &[&str] = &[
    "MEND_503", "MEND_505",
];
pub const LIBRAM_COST_REDUCTION: &[&str] = &[
    "BT_011", "BT_020", "BT_020e", "BT_024", "BT_025", "BT_026e", "GDB_137", "GDB_138",
    "GDB_139", "GDB_726e", "YOP_011",
];
pub const MANA_SPENT_ON_MINIONS_THIS_GAME: &[&str] = &[
    "BE_784",
];
pub const MINION_TYPES_PLAYED_THIS_GAME: &[&str] = &[
    "ETC_408", "ETC_409", "TLC_229", "TLC_464",
];
pub const MINIONS_DIED_THIS_GAME: &[&str] = &[
    "WW_373",
];
pub const MINIONS_DIED_THIS_TURN: &[&str] = &[
    "BRM_009", "END_004",
];
pub const OVERLOAD_THIS_GAME: &[&str] = &[
    "END_030",
];
pub const PALADIN_CARDS_PLAYED: &[&str] = &[
    "TID_077",
];
pub const PLAYED_DRAGONS: &[&str] = &[
    "ONY_005", "TOY_385",
];
pub const PLAYED_SPELL_SCHOOLS: &[&str] = &[
    "AV_200", "DED_524", "TSC_648", "TTN_071", "TTN_085", "TTN_476", "TTN_478", "TTN_480",
    "VAC_301", "VAC_308",
];
pub const PLAYED_SPELLS: &[&str] = &[
    "CORE_DMF_060", "DMF_004", "DMF_060", "KAR_711", "OG_134", "TLC_817t", "TLC_817t2", "TRL_408",
    "YOG_411", "YOG_518", "YOG_521", "YOG_528",
];
pub const POGO_HOPPER: &[&str] = &[
    "BOT_283",
];
pub const PROTOSS_MINION_COST_REDUCTION: &[&str] = &[
    "HERO_03bc", "HERO_06ba", "HERO_08bg", "HERO_09ba", "SC_753", "SC_754", "SC_755e", "SC_764",
];
pub const SELF_DAMAGE: &[&str] = &[
    "TTN_462", "VAC_945",
];
pub const SILVER_HAND_RECRUIT_BUFF: &[&str] = &[
    "MEND_800", "MEND_800e", "MEND_801", "MEND_801e", "MEND_803", "MEND_803e", "MEND_803e2",
];
pub const SPELLS_PLAYED_IN_CHARACTERS: &[&str] = &[
    "VAC_558",
];
pub const SUMMONED_DRAGONS: &[&str] = &[
    "WW_825",
];
pub const THE_CEASELESS_EXPANSE: &[&str] = &[
    "GDB_142",
];
pub const TIMETHIEF_RAFAAM: &[&str] = &[
    "HERO_07bk", "TIME_005", "TIME_005t1", "TIME_005t2", "TIME_005t3", "TIME_005t4", "TIME_005t5", "TIME_005t6",
    "TIME_005t7", "TIME_005t8", "TIME_005t9",
];
pub const TYRANDE_SPELLS_PLAYED: &[&str] = &[
    "EDR_464", "EDR_464e2",
];
pub const VOID_SOUL: &[&str] = &[
    "JAIL_730", "JAIL_732", "JAIL_733", "JAIL_891",
];
pub const WHEEL_OF_DEATH_TURNS: &[&str] = &[
    "TOY_529", "TOY_529e1",
];
pub const YSONDRE: &[&str] = &[
    "EDR_465",
];
