//! Envanter eşya tanımları ve 2B piksel-sanat ikon çizimleri.

use mirugeng_render::hud::{
    DebugHudCanvas, HUD_CYAN, HUD_GOLD, HUD_GREEN, HUD_ICON_BARK, HUD_ICON_BASALT,
    HUD_ICON_CRYSTAL, HUD_ICON_FLAME, HUD_ICON_GRASS, HUD_ICON_SAND, HUD_ICON_SNOW,
    HUD_ICON_STEEL, HUD_ICON_STONE, HUD_ICON_STONE_DARK, HUD_ICON_WOOD, HUD_ICON_YELLOW,
    HUD_INPUT_BG, HUD_RED, HUD_WHITE,
};
use mirugeng_voxel::material;

pub const ITEM_STONE_AXE: usize = 13;
pub const ITEM_STONE_PICKAXE: usize = 14;
pub const ITEM_BERRY: usize = 15;
pub const ITEM_WOOD_AXE: usize = 16;
pub const ITEM_WOOD_PICKAXE: usize = 17;
pub const ITEM_WOOD_SHOVEL: usize = 18;
pub const ITEM_STONE_SHOVEL: usize = 19;
pub const ITEM_STONE_SWORD: usize = 20;
pub const ITEM_WOOD_SWORD: usize = 21;
pub const ITEM_CAMPFIRE: usize = 22;
pub const ITEM_COAL: usize = 23;
pub const ITEM_IRON_ORE: usize = 24;
pub const ITEM_IRON_INGOT: usize = 25;
pub const ITEM_IRON_AXE: usize = 26;
pub const ITEM_IRON_PICKAXE: usize = 27;
pub const ITEM_IRON_SHOVEL: usize = 28;
pub const ITEM_IRON_SWORD: usize = 29;
pub const ITEM_COOKED_FOOD: usize = 30;
pub const ITEM_WATER_BUCKET: usize = 31;
pub const ITEM_RAW_MEAT: usize = 32;
pub const ITEM_BED: usize = 33;
pub const ITEM_DOOR: usize = 34;
pub const ITEM_FURNACE: usize = 35;
pub const ITEM_FIBER: usize = 36;
pub const ITEM_SEEDS: usize = 37;
pub const ITEM_PETAL: usize = 38;
pub const ITEM_STICK: usize = 39;
pub const ITEM_LEATHER: usize = 40;
pub const ITEM_WOOL: usize = 41;
pub const ITEM_BOW: usize = 42;
pub const ITEM_ARROW: usize = 43;
pub const ITEM_CHEST: usize = 44;
pub const ITEM_WORKBENCH: usize = 45;
pub const ITEM_BANDAGE: usize = 46;
pub const ITEM_LEATHER_VEST: usize = 47;
pub const ITEM_SHIELD: usize = 48;
pub const ITEM_COPPER_ORE: usize = 49;
pub const ITEM_COPPER_INGOT: usize = 50;
pub const ITEM_COPPER_AXE: usize = 51;
pub const ITEM_COPPER_PICKAXE: usize = 52;
pub const ITEM_COPPER_SHOVEL: usize = 53;
pub const ITEM_COPPER_SWORD: usize = 54;
pub const ITEM_GOLD_ORE: usize = 55;
pub const ITEM_GOLD_INGOT: usize = 56;
pub const ITEM_GOLD_AXE: usize = 57;
pub const ITEM_GOLD_PICKAXE: usize = 58;
pub const ITEM_GOLD_SHOVEL: usize = 59;
pub const ITEM_GOLD_SWORD: usize = 60;
pub const ITEM_CRYSTAL_SHARD: usize = 61;
pub const ITEM_CRYSTAL_AXE: usize = 62;
pub const ITEM_CRYSTAL_PICKAXE: usize = 63;
pub const ITEM_CRYSTAL_SHOVEL: usize = 64;
pub const ITEM_CRYSTAL_SWORD: usize = 65;
pub const ITEM_LEATHER_HELMET: usize = 66;
pub const ITEM_LEATHER_LEGGINGS: usize = 67;
pub const ITEM_LEATHER_BOOTS: usize = 68;
pub const ITEM_COPPER_HELMET: usize = 69;
pub const ITEM_COPPER_CHESTPLATE: usize = 70;
pub const ITEM_COPPER_LEGGINGS: usize = 71;
pub const ITEM_COPPER_BOOTS: usize = 72;
pub const ITEM_IRON_HELMET: usize = 73;
pub const ITEM_IRON_CHESTPLATE: usize = 74;
pub const ITEM_IRON_LEGGINGS: usize = 75;
pub const ITEM_IRON_BOOTS: usize = 76;
pub const ITEM_GOLD_HELMET: usize = 77;
pub const ITEM_GOLD_CHESTPLATE: usize = 78;
pub const ITEM_GOLD_LEGGINGS: usize = 79;
pub const ITEM_GOLD_BOOTS: usize = 80;
pub const ITEM_CRYSTAL_HELMET: usize = 81;
pub const ITEM_CRYSTAL_CHESTPLATE: usize = 82;
pub const ITEM_CRYSTAL_LEGGINGS: usize = 83;
pub const ITEM_CRYSTAL_BOOTS: usize = 84;
pub const ITEM_LEATHER_GLIDER: usize = 85;
pub const ITEM_CRYSTAL_GLIDER: usize = 86;
pub const ITEM_DEEPSLATE_BLOCK: usize = 87;
pub const ITEM_DRIPSTONE_BLOCK: usize = 88;
pub const ITEM_GLOW_MUSHROOM_BLOCK: usize = 89;
pub const ITEM_FIRE_ARROW: usize = 90;
pub const ITEM_CRYSTAL_ARROW: usize = 91;

const HUD_ICON_COPPER: u8 = HUD_ICON_FLAME;
const HUD_ICON_COPPER_DARK: u8 = HUD_ICON_BARK;
const HUD_ICON_GOLD_DARK: u8 = HUD_ICON_WOOD;
const HUD_ICON_CRYSTAL_DARK: u8 = HUD_ICON_CRYSTAL;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogKind {
    DestroyPhysics,
    Block(u8),
    LightOrb,
    MirrorBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorSlot {
    Head = 0,
    Chest = 1,
    Legs = 2,
    Boots = 3,
    Back = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorTier {
    Leather,
    Copper,
    Iron,
    Gold,
    Crystal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemRole {
    Standard,
    WoodAxe,
    WoodPickaxe,
    WoodShovel,
    StoneAxe,
    StonePickaxe,
    StoneShovel,
    WoodSword,
    StoneSword,
    IronAxe,
    IronPickaxe,
    IronShovel,
    IronSword,
    CopperAxe,
    CopperPickaxe,
    CopperShovel,
    CopperSword,
    GoldAxe,
    GoldPickaxe,
    GoldShovel,
    GoldSword,
    CrystalAxe,
    CrystalPickaxe,
    CrystalShovel,
    CrystalSword,
    ConsumableFood,
    WaterBucket,
    Bow,
    Bandage,
    LeatherVest,
    Armor(ArmorSlot, ArmorTier),
    Shield,
}

/// Eşya bir zırh parçasıysa `(slot, seviye)` döndürür (eski `ITEM_LEATHER_VEST` dahil).
pub const fn armor_info_for_item(item_idx: usize) -> Option<(ArmorSlot, ArmorTier)> {
    if item_idx >= CATALOG_ITEMS.len() {
        return None;
    }
    match CATALOG_ITEMS[item_idx].role {
        ItemRole::LeatherVest => Some((ArmorSlot::Chest, ArmorTier::Leather)),
        ItemRole::Armor(slot, tier) => Some((slot, tier)),
        _ => None,
    }
}

/// Alet/eşya rolüne göre maksimum dayanıklılık (`0`: aşınmaz).
pub const fn max_durability_for(role: ItemRole) -> u16 {
    match role {
        ItemRole::WoodAxe | ItemRole::WoodPickaxe | ItemRole::WoodShovel | ItemRole::WoodSword => 40,
        ItemRole::StoneAxe
        | ItemRole::StonePickaxe
        | ItemRole::StoneShovel
        | ItemRole::StoneSword => 96,
        ItemRole::Bow => 120,
        ItemRole::IronAxe
        | ItemRole::IronPickaxe
        | ItemRole::IronShovel
        | ItemRole::IronSword => 220,
        ItemRole::CopperAxe
        | ItemRole::CopperPickaxe
        | ItemRole::CopperShovel
        | ItemRole::CopperSword => 150,
        ItemRole::GoldAxe
        | ItemRole::GoldPickaxe
        | ItemRole::GoldShovel
        | ItemRole::GoldSword => 160,
        ItemRole::CrystalAxe
        | ItemRole::CrystalPickaxe
        | ItemRole::CrystalShovel
        | ItemRole::CrystalSword => 420,
        ItemRole::Shield => 120,
        ItemRole::Armor(ArmorSlot::Back, ArmorTier::Leather) => 160,
        ItemRole::Armor(ArmorSlot::Back, ArmorTier::Crystal) => 420,
        ItemRole::Armor(_, ArmorTier::Leather) => 110,
        ItemRole::Armor(_, ArmorTier::Copper) => 170,
        ItemRole::Armor(_, ArmorTier::Iron) => 260,
        ItemRole::Armor(_, ArmorTier::Gold) => 190,
        ItemRole::Armor(_, ArmorTier::Crystal) => 460,
        ItemRole::Standard
        | ItemRole::ConsumableFood
        | ItemRole::WaterBucket
        | ItemRole::Bandage
        | ItemRole::LeatherVest => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogCategory {
    Tools,
    Blocks,
    Special,
    Consumables,
}

#[derive(Debug, Clone, Copy)]
pub struct CatalogEntry {
    pub name: &'static str,
    pub short: &'static str,
    pub subtitle: &'static str,
    pub kind: CatalogKind,
    pub role: ItemRole,
    pub category: CatalogCategory,
    pub primary_col: u8,
    pub accent_col: u8,
}

pub const CATALOG_ITEMS: [CatalogEntry; 92] = [
    CatalogEntry {
        name: "YIKIM / FIZIK",
        short: "YIKIM",
        subtitle: "GRAVITY GUN",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_CYAN,
    },
    CatalogEntry {
        name: "TAS BLOK",
        short: "TAS",
        subtitle: "2600 KG/M3",
        kind: CatalogKind::Block(material::STONE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "AHSAP BLOK",
        short: "AHSAP",
        subtitle: "680 KG/M3",
        kind: CatalogKind::Block(material::WOOD),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "KIZIL KUMTASI",
        short: "KUMTS",
        subtitle: "2250 KG/M3",
        kind: CatalogKind::Block(material::RED_SANDSTONE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_FLAME,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "BAZALT KAYA",
        short: "BAZLT",
        subtitle: "2900 KG/M3",
        kind: CatalogKind::Block(material::BASALT),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_BASALT,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "TOPRAK",
        short: "TOPRA",
        subtitle: "1500 KG/M3",
        kind: CatalogKind::Block(material::DIRT),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "CIMEN",
        short: "CIMEN",
        subtitle: "1450 KG/M3",
        kind: CatalogKind::Block(material::GRASS),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_GRASS,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "KUM",
        short: "KUM",
        subtitle: "1650 KG/M3",
        kind: CatalogKind::Block(material::SAND),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_SAND,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "KAR",
        short: "KAR",
        subtitle: "450 KG/M3",
        kind: CatalogKind::Block(material::SNOW),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_SNOW,
        accent_col: HUD_CYAN,
    },
    CatalogEntry {
        name: "BUZ BLOK",
        short: "BUZ",
        subtitle: "920 KG/M3",
        kind: CatalogKind::Block(material::PACKED_ICE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_CRYSTAL,
        accent_col: HUD_ICON_SNOW,
    },
    CatalogEntry {
        name: "MESALE",
        short: "MESALE",
        subtitle: "SICAK ATES ISIGI",
        kind: CatalogKind::LightOrb,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_FLAME,
    },
    CatalogEntry {
        name: "AYNA / KROM",
        short: "AYNA",
        subtitle: "PARLAK YANSIMA",
        kind: CatalogKind::MirrorBlock,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_CRYSTAL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "PRIZMA BLOK",
        short: "PRIZMA",
        subtitle: "KOZMIK KIRILMA",
        kind: CatalogKind::Block(material::PRISM),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_CRYSTAL,
        accent_col: HUD_CYAN,
    },
    CatalogEntry {
        name: "TAS BALTA",
        short: "BALTA",
        subtitle: "ODUN 3.4X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::StoneAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "TAS KAZMA",
        short: "KAZMA",
        subtitle: "KAYA 3.2X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::StonePickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "ORMAN MEYVESI",
        short: "MEYVE",
        subtitle: "+35 ACLIK +15 SU",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::ConsumableFood,
        category: CatalogCategory::Consumables,
        primary_col: HUD_RED,
        accent_col: HUD_GREEN,
    },
    CatalogEntry {
        name: "AHSAP BALTA",
        short: "A.BLT",
        subtitle: "ODUN 2.1X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::WoodAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "AHSAP KAZMA",
        short: "A.KZM",
        subtitle: "KAYA 2.2X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::WoodPickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "AHSAP KUREK",
        short: "A.KRK",
        subtitle: "GENIS KAZI 1.0M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::WoodShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "TAS KUREK",
        short: "T.KRK",
        subtitle: "GENIS KAZI 1.5M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::StoneShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "TAS KILIC",
        short: "T.KLC",
        subtitle: "TAS SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::StoneSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "AHSAP KILIC",
        short: "A.KLC",
        subtitle: "AHSAP SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::WoodSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "KAMP ATESI",
        short: "ATES",
        subtitle: "ISINMA + PISIRME",
        kind: CatalogKind::Block(material::CAMPFIRE_EMBER),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_FLAME,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "KOMUR",
        short: "KOMUR",
        subtitle: "YAKIT / ERITME",
        kind: CatalogKind::Block(material::COAL_ORE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_BASALT,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "DEMIR CEVHERI",
        short: "D.CEV",
        subtitle: "HAM DEMIR CEVHERI",
        kind: CatalogKind::Block(material::IRON_ORE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "DEMIR KULCE",
        short: "DEMIR",
        subtitle: "ISLENMIS METAL",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR BALTA",
        short: "D.BLT",
        subtitle: "ODUN 4.6X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::IronAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR KAZMA",
        short: "D.KZM",
        subtitle: "KAYA 4.6X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::IronPickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR KUREK",
        short: "D.KRK",
        subtitle: "GENIS KAZI 2.0M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::IronShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR KILIC",
        short: "D.KLC",
        subtitle: "DEMIR SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::IronSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "PISMIS YEMEK",
        short: "YEMEK",
        subtitle: "+70 ACLIK +35 CAN",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::ConsumableFood,
        category: CatalogCategory::Consumables,
        primary_col: HUD_GOLD,
        accent_col: HUD_ICON_FLAME,
    },
    CatalogEntry {
        name: "SU KOVASI",
        short: "SU",
        subtitle: "SU DOK / AKIS",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::WaterBucket,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_ICON_STEEL,
    },
    CatalogEntry {
        name: "CIG ET",
        short: "C.ET",
        subtitle: "+12 ACLIK +2 CAN",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::ConsumableFood,
        category: CatalogCategory::Consumables,
        primary_col: HUD_RED,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "YATAK",
        short: "YATAK",
        subtitle: "UYU / DOGUS NOKTASI",
        kind: CatalogKind::Block(material::WOOD),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_RED,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "KAPI",
        short: "KAPI",
        subtitle: "AHSAP KAPI AC/KAPA",
        kind: CatalogKind::Block(material::WOOD),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "TAS OCAK",
        short: "OCAK",
        subtitle: "PISIRME + ERITME",
        kind: CatalogKind::Block(material::STONE),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_FLAME,
    },
    CatalogEntry {
        name: "BITKI LIFI",
        short: "LIF",
        subtitle: "IP / YAY MALZEMESI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_GRASS,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "TOHUM",
        short: "TOHUM",
        subtitle: "BITKI TOHUMU",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_YELLOW,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "CICEK YAPRAGI",
        short: "YAPRAK",
        subtitle: "RENKLI BOYA / OT",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_RED,
        accent_col: HUD_ICON_YELLOW,
    },
    CatalogEntry {
        name: "CUBUK",
        short: "CUBUK",
        subtitle: "ALET / OK SAPI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_WOOD,
    },
    CatalogEntry {
        name: "DERI",
        short: "DERI",
        subtitle: "HAYVAN DERISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "YUN",
        short: "YUN",
        subtitle: "KOYUN YUNU",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_WHITE,
        accent_col: HUD_ICON_SNOW,
    },
    CatalogEntry {
        name: "YAY",
        short: "YAY",
        subtitle: "SAG TIK GER / AT",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Bow,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "OK",
        short: "OK",
        subtitle: "YAY CEPHANESI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "SANDIK",
        short: "SANDIK",
        subtitle: "27 SLOT DEPOLAMA",
        kind: CatalogKind::Block(material::WOOD),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_GOLD,
    },
    CatalogEntry {
        name: "CALISMA MASASI",
        short: "TEZGAH",
        subtitle: "ILERI URETIM MASASI",
        kind: CatalogKind::Block(material::WOOD),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_BARK,
    },
    CatalogEntry {
        name: "BANDAJ",
        short: "BANDAJ",
        subtitle: "+25 CAN IYILESTIR",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Bandage,
        category: CatalogCategory::Consumables,
        primary_col: HUD_WHITE,
        accent_col: HUD_RED,
    },
    CatalogEntry {
        name: "DERI YELEK",
        short: "YELEK",
        subtitle: "-30% HASAR +40% YUK",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::LeatherVest,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "AHSAP KALKAN",
        short: "KALKAN",
        subtitle: "SAG TIK BLOK (SOL EL)",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Shield,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_WOOD,
        accent_col: HUD_ICON_STEEL,
    },
    CatalogEntry {
        name: "BAKIR CEVHERI",
        short: "B.CEV",
        subtitle: "HAM BAKIR CEVHERI",
        kind: CatalogKind::Block(material::COPPER_ORE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_ICON_COPPER,
    },
    CatalogEntry {
        name: "BAKIR KULCE",
        short: "BAKIR",
        subtitle: "ISLENMIS METAL",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR BALTA",
        short: "B.BLT",
        subtitle: "ODUN 3.9X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CopperAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR KAZMA",
        short: "B.KZM",
        subtitle: "KAYA 3.9X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CopperPickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR KUREK",
        short: "B.KRK",
        subtitle: "GENIS KAZI 1.8M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CopperShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR KILIC",
        short: "B.KLC",
        subtitle: "BAKIR SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CopperSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "ALTIN CEVHERI",
        short: "A.CEV",
        subtitle: "HAM ALTIN CEVHERI",
        kind: CatalogKind::Block(material::GOLD_ORE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_STONE,
        accent_col: HUD_GOLD,
    },
    CatalogEntry {
        name: "ALTIN KULCE",
        short: "ALTIN",
        subtitle: "DEGERLI METAL",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN BALTA",
        short: "A.BLT",
        subtitle: "ODUN 5.8X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::GoldAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN KAZMA",
        short: "A.KZM",
        subtitle: "KAYA 5.8X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::GoldPickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN KUREK",
        short: "A.KRK",
        subtitle: "GENIS KAZI 2.2M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::GoldShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN KILIC",
        short: "A.KLC",
        subtitle: "ALTIN SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::GoldSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DERIN KRISTAL",
        short: "KRST",
        subtitle: "PARLAYAN DERIN PARCA",
        kind: CatalogKind::Block(material::CRYSTAL_ORE),
        role: ItemRole::Standard,
        category: CatalogCategory::Special,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL BALTA",
        short: "K.BLT",
        subtitle: "ODUN 6.4X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CrystalAxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL KAZMA",
        short: "K.KZM",
        subtitle: "KAYA 6.4X HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CrystalPickaxe,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL KUREK",
        short: "K.KRK",
        subtitle: "GENIS KAZI 2.5M",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CrystalShovel,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL KILIC",
        short: "K.KLC",
        subtitle: "UST SEVIYE SILAH",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::CrystalSword,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DERI KASK",
        short: "D.KSK",
        subtitle: "ZIRH +8% +3C ISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Head, ArmorTier::Leather),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "DERI PANTOLON",
        short: "D.PNT",
        subtitle: "ZIRH +9% +3C ISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Legs, ArmorTier::Leather),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "DERI BOT",
        short: "D.BOT",
        subtitle: "ZIRH +6% +5% HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Leather),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR KASK",
        short: "B.KSK",
        subtitle: "ZIRH +11%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Head, ArmorTier::Copper),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR GOGUSLUK",
        short: "B.GOG",
        subtitle: "ZIRH +17%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Chest, ArmorTier::Copper),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR PANTOLON",
        short: "B.PNT",
        subtitle: "ZIRH +12%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Legs, ArmorTier::Copper),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "BAKIR BOT",
        short: "B.BOT",
        subtitle: "ZIRH +8% +6% HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Copper),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_COPPER,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "DEMIR KASK",
        short: "DM.KS",
        subtitle: "ZIRH +13%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Head, ArmorTier::Iron),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR GOGUSLUK",
        short: "DM.GG",
        subtitle: "ZIRH +22%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Chest, ArmorTier::Iron),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR PANTOLON",
        short: "DM.PN",
        subtitle: "ZIRH +16%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Legs, ArmorTier::Iron),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DEMIR BOT",
        short: "DM.BT",
        subtitle: "ZIRH +10% +7% HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Iron),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_STEEL,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN KASK",
        short: "A.KSK",
        subtitle: "ZIRH +14%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Head, ArmorTier::Gold),
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN GOGUSLUK",
        short: "A.GOG",
        subtitle: "ZIRH +23%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Chest, ArmorTier::Gold),
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN PANTOLON",
        short: "A.PNT",
        subtitle: "ZIRH +17%",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Legs, ArmorTier::Gold),
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ALTIN BOT",
        short: "A.BOT",
        subtitle: "ZIRH +10% +10% HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Gold),
        category: CatalogCategory::Tools,
        primary_col: HUD_GOLD,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL KASK",
        short: "K.KSK",
        subtitle: "ZIRH +17% +2C ISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Head, ArmorTier::Crystal),
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL GOGUSLUK",
        short: "K.GOG",
        subtitle: "ZIRH +27% +2C ISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Chest, ArmorTier::Crystal),
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL PANTOLON",
        short: "K.PNT",
        subtitle: "ZIRH +20% +2C ISI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Legs, ArmorTier::Crystal),
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "KRISTAL BOT",
        short: "K.BOT",
        subtitle: "ZIRH +12% +12% HIZ",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Crystal),
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DERI KANAT",
        short: "D.KNT",
        subtitle: "HAVADA SPACE: SUZUL",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Back, ArmorTier::Leather),
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_BARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "KRISTAL KANAT",
        short: "K.KNT",
        subtitle: "YUKSEK SUZULME VERIMI",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Armor(ArmorSlot::Back, ArmorTier::Crystal),
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "DERIN KAYRAK",
        short: "KYRK",
        subtitle: "DERIN MAGARA BLOKU",
        kind: CatalogKind::Block(material::DEEPSLATE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_BASALT,
        accent_col: HUD_ICON_STONE_DARK,
    },
    CatalogEntry {
        name: "SARKIT TASI",
        short: "SRKT",
        subtitle: "MAGARA SARKIT BLOKU",
        kind: CatalogKind::Block(material::DRIPSTONE),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_ICON_STONE_DARK,
        accent_col: HUD_ICON_SAND,
    },
    CatalogEntry {
        name: "ISIK MANTARI",
        short: "MNTR",
        subtitle: "MAGARA PARLAK BLOK",
        kind: CatalogKind::Block(material::GLOW_MUSHROOM),
        role: ItemRole::Standard,
        category: CatalogCategory::Blocks,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
    CatalogEntry {
        name: "ATES OKU",
        short: "A.OK",
        subtitle: "YAY CEPHANESI / ISIK",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Tools,
        primary_col: HUD_ICON_FLAME,
        accent_col: HUD_ICON_YELLOW,
    },
    CatalogEntry {
        name: "KRISTAL OK",
        short: "K.OK",
        subtitle: "ZIRH DELEN OK",
        kind: CatalogKind::DestroyPhysics,
        role: ItemRole::Standard,
        category: CatalogCategory::Tools,
        primary_col: HUD_CYAN,
        accent_col: HUD_WHITE,
    },
];

/// 22×22 veya 28×28 küçük piksel-sanat eşya ikonu (blok, parlayan küre, ayna, araç, yiyecek, düşen eşya veya istasyon).
pub(crate) fn draw_item_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, size: usize, entry: &CatalogEntry) {
    if size < 4 {
        canvas.fill_rect(x, y, size.max(1), size.max(1), entry.primary_col);
        return;
    }
    match entry.role {
        ItemRole::Shield => {
            let m = (size / 6).max(1);
            let iw = size.saturating_sub(m * 2).max(2);
            let ih = size.saturating_sub(m * 2).max(2);
            // Dış koyu demir çerçeve
            canvas.fill_rect(x + m, y + m, iw, ih.saturating_sub(2).max(2), HUD_ICON_BASALT);
            // Alt V-sivri uç
            if ih > 4 {
                let tip_w = (iw / 2).max(2);
                canvas.fill_rect(x + m + (iw - tip_w) / 2, y + m + ih.saturating_sub(3), tip_w, 3, HUD_ICON_BASALT);
            }
            // İç ahşap gövde
            let pad = 2usize.min(iw / 2);
            if iw > pad * 2 && ih > pad * 2 {
                canvas.fill_rect(x + m + pad, y + m + pad, iw - pad * 2, (ih - pad * 2).saturating_sub(1).max(1), HUD_ICON_WOOD);
                // Metal orta şerit ve göbek
                let cx = x + size / 2;
                let cy = y + size / 2;
                canvas.fill_rect(cx.saturating_sub(1), y + m + pad, 2, (ih - pad * 2).saturating_sub(1).max(1), HUD_ICON_STEEL);
                canvas.fill_rect(cx.saturating_sub(2), cy.saturating_sub(2), 4, 4, HUD_GOLD);
            }
            return;
        }
        ItemRole::WoodAxe
        | ItemRole::StoneAxe
        | ItemRole::CopperAxe
        | ItemRole::IronAxe
        | ItemRole::GoldAxe
        | ItemRole::CrystalAxe => {
            let (head_col, dark_col, edge_col) = match entry.role {
                ItemRole::WoodAxe => (HUD_ICON_WOOD, HUD_ICON_BARK, HUD_ICON_YELLOW),
                ItemRole::CopperAxe => (HUD_ICON_COPPER, HUD_ICON_COPPER_DARK, HUD_ICON_SAND),
                ItemRole::IronAxe => (HUD_ICON_STEEL, HUD_ICON_BASALT, HUD_WHITE),
                ItemRole::GoldAxe => (HUD_GOLD, HUD_ICON_GOLD_DARK, HUD_WHITE),
                ItemRole::CrystalAxe => (HUD_CYAN, HUD_ICON_CRYSTAL_DARK, HUD_WHITE),
                _ => (HUD_ICON_STONE, HUD_ICON_STONE_DARK, HUD_WHITE),
            };
            // Dikey voksel balta ikonu: koyu siluet kontur + ahşap sap + deri sargı + X-ip + kavisli bıçak
            let cx = x + (size * 56 / 100);
            let sw = (size / 7).max(2);
            let sh = size.saturating_sub(5);
            canvas.fill_rect(cx.saturating_sub(1), y + 2, sw + 2, sh + 2, HUD_INPUT_BG);
            canvas.fill_rect(cx, y + 3, sw, sh, HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + 3, 1, sh, HUD_ICON_SAND);
            let g1 = y + (size * 52 / 100);
            let g2 = y + (size * 68 / 100);
            canvas.fill_rect(cx, g1, sw, 2, HUD_ICON_BARK);
            canvas.fill_rect(cx, g2, sw, 2, HUD_ICON_BARK);
            // Sol kavisli bıçak + koyu kontur
            let bw = (size * 34 / 100).max(5);
            let bh = (size * 40 / 100).max(7);
            let bx = cx.saturating_sub(bw);
            let by = y + 3;
            canvas.fill_rect(bx.saturating_sub(1), by, bw + 2, bh, HUD_INPUT_BG);
            canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(1), bh.saturating_sub(2), head_col);
            canvas.fill_rect(bx, by + 2, 2, bh.saturating_sub(4), edge_col);
            canvas.fill_rect(bx + bw.saturating_sub(2), by + 2, 2, bh.saturating_sub(4), dark_col);
            // Sağ arka çekiç ucu
            let pw = (bw / 2).max(2);
            let ph = (bh / 2).max(3);
            canvas.fill_rect(cx + sw, by + 2, pw + 1, ph + 2, HUD_INPUT_BG);
            canvas.fill_rect(cx + sw, by + 3, pw, ph, dark_col);
            // Altın X-ip bağlama
            canvas.fill_rect(cx.saturating_sub(1), by + 2, sw + 2, 2, HUD_GOLD);
            canvas.fill_rect(cx, by + 4, sw, 2, HUD_ICON_SAND);
            return;
        }
        ItemRole::WoodPickaxe
        | ItemRole::StonePickaxe
        | ItemRole::CopperPickaxe
        | ItemRole::IronPickaxe
        | ItemRole::GoldPickaxe
        | ItemRole::CrystalPickaxe => {
            let (head_col, dark_col, edge_col) = match entry.role {
                ItemRole::WoodPickaxe => (HUD_ICON_WOOD, HUD_ICON_BARK, HUD_ICON_YELLOW),
                ItemRole::CopperPickaxe => (HUD_ICON_COPPER, HUD_ICON_COPPER_DARK, HUD_ICON_SAND),
                ItemRole::IronPickaxe => (HUD_ICON_STEEL, HUD_ICON_BASALT, HUD_WHITE),
                ItemRole::GoldPickaxe => (HUD_GOLD, HUD_ICON_GOLD_DARK, HUD_WHITE),
                ItemRole::CrystalPickaxe => (HUD_CYAN, HUD_ICON_CRYSTAL_DARK, HUD_WHITE),
                _ => (HUD_ICON_STONE, HUD_ICON_STONE_DARK, HUD_WHITE),
            };
            // Dikey sap + koyu kontur + deri kavrama + X-ip + kavisli çift uçlu kazma başı
            let cx = x + (size / 2).saturating_sub(1);
            let sw = (size / 8).max(2);
            let sh = size.saturating_sub(5);
            canvas.fill_rect(cx.saturating_sub(1), y + 2, sw + 2, sh + 2, HUD_INPUT_BG);
            canvas.fill_rect(cx, y + 3, sw, sh, HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + 3, 1, sh, HUD_ICON_SAND);
            canvas.fill_rect(cx, y + (size * 58 / 100), sw, 3, HUD_ICON_BARK);
            canvas.fill_rect(cx, y + (size * 76 / 100), sw, 2, HUD_ICON_BARK);
            let top_y = y + 4;
            let hw = size.saturating_sub(8);
            canvas.fill_rect(x + 3, top_y.saturating_sub(1), hw + 2, 5, HUD_INPUT_BG);
            canvas.fill_rect(x + 4, top_y, hw, 3, head_col);
            canvas.fill_rect(x + 1, top_y + 1, 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(x + 2, top_y + 2, 3, 3, dark_col);
            canvas.fill_rect(x + size.saturating_sub(5), top_y + 1, 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(x + size.saturating_sub(5), top_y + 2, 3, 3, dark_col);
            canvas.fill_rect(x + 5, top_y, size.saturating_sub(10), 1, edge_col);
            canvas.fill_rect(cx.saturating_sub(1), top_y, sw + 2, 3, HUD_GOLD);
            return;
        }
        ItemRole::WoodShovel
        | ItemRole::StoneShovel
        | ItemRole::CopperShovel
        | ItemRole::IronShovel
        | ItemRole::GoldShovel
        | ItemRole::CrystalShovel => {
            let (head_col, dark_col, edge_col) = match entry.role {
                ItemRole::WoodShovel => (HUD_ICON_WOOD, HUD_ICON_BARK, HUD_ICON_YELLOW),
                ItemRole::CopperShovel => (HUD_ICON_COPPER, HUD_ICON_COPPER_DARK, HUD_ICON_SAND),
                ItemRole::IronShovel => (HUD_ICON_STEEL, HUD_ICON_BASALT, HUD_WHITE),
                ItemRole::GoldShovel => (HUD_GOLD, HUD_ICON_GOLD_DARK, HUD_WHITE),
                ItemRole::CrystalShovel => (HUD_CYAN, HUD_ICON_CRYSTAL_DARK, HUD_WHITE),
                _ => (HUD_ICON_STONE, HUD_ICON_STONE_DARK, HUD_WHITE),
            };
            // Üst T-sap + koyu kontur + deri sargı + geniş sivri kepçe
            let cx = x + (size / 2).saturating_sub(1);
            let sw = (size / 8).max(2);
            canvas.fill_rect(cx.saturating_sub(4), y + 1, sw + 8, 5, HUD_INPUT_BG);
            canvas.fill_rect(cx.saturating_sub(3), y + 2, sw + 6, 3, HUD_ICON_WOOD);
            let sh = (size * 48 / 100).max(5);
            canvas.fill_rect(cx.saturating_sub(1), y + 4, sw + 2, sh, HUD_INPUT_BG);
            canvas.fill_rect(cx, y + 4, sw, sh, HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + (size * 28 / 100), sw, 3, HUD_ICON_BARK);
            let kw = (size * 44 / 100).max(8);
            let kh = (size * 40 / 100).max(7);
            let kx = x + size.saturating_sub(kw) / 2;
            let ky = y + size.saturating_sub(kh + 2);
            canvas.fill_rect(kx.saturating_sub(1), ky.saturating_sub(1), kw + 2, kh + 1, HUD_INPUT_BG);
            canvas.fill_rect(kx, ky, kw, kh.saturating_sub(2), head_col);
            canvas.fill_rect(kx + 1, ky + 1, kw.saturating_sub(4), 1, edge_col);
            canvas.fill_rect(kx + 2, ky + kh.saturating_sub(2), kw.saturating_sub(4), 2, edge_col);
            canvas.draw_rect_border(kx, ky, kw, kh.saturating_sub(1), 1, dark_col);
            canvas.fill_rect(cx.saturating_sub(1), ky.saturating_sub(1), sw + 2, 2, HUD_GOLD);
            return;
        }
        ItemRole::WoodSword
        | ItemRole::StoneSword
        | ItemRole::CopperSword
        | ItemRole::IronSword
        | ItemRole::GoldSword
        | ItemRole::CrystalSword => {
            let (blade_col, dark_col, edge_col) = match entry.role {
                ItemRole::WoodSword => (HUD_ICON_WOOD, HUD_ICON_BARK, HUD_ICON_YELLOW),
                ItemRole::CopperSword => (HUD_ICON_COPPER, HUD_ICON_COPPER_DARK, HUD_ICON_SAND),
                ItemRole::IronSword => (HUD_ICON_STEEL, HUD_ICON_BASALT, HUD_WHITE),
                ItemRole::GoldSword => (HUD_GOLD, HUD_ICON_GOLD_DARK, HUD_WHITE),
                ItemRole::CrystalSword => (HUD_CYAN, HUD_ICON_CRYSTAL_DARK, HUD_WHITE),
                _ => (HUD_ICON_STONE, HUD_ICON_STONE_DARK, HUD_WHITE),
            };
            // Dikey kılıç: koyu kontur + parlak sivri namlu + siperlik + kabza + topuz
            let cx = x + (size / 2).saturating_sub(2);
            let bw = 4usize;
            let guard_y = y + (size * 64 / 100);
            let blade_h = guard_y.saturating_sub(y + 3);
            canvas.fill_rect(cx.saturating_sub(1), y + 1, bw + 2, blade_h + 3, HUD_INPUT_BG);
            canvas.fill_rect(cx, y + 3, bw, blade_h, blade_col);
            canvas.fill_rect(cx + 1, y + 2, 2, 2, edge_col);
            canvas.fill_rect(cx, y + 4, 1, blade_h.saturating_sub(2), edge_col);
            canvas.fill_rect(cx + bw - 1, y + 4, 1, blade_h.saturating_sub(2), dark_col);
            // Siperlik
            canvas.fill_rect(cx.saturating_sub(5), guard_y.saturating_sub(1), bw + 10, 5, HUD_INPUT_BG);
            canvas.fill_rect(cx.saturating_sub(4), guard_y, bw + 8, 3, dark_col);
            canvas.fill_rect(cx.saturating_sub(2), guard_y, bw + 4, 3, HUD_ICON_WOOD);
            canvas.fill_rect(cx, guard_y, bw, 3, HUD_GOLD);
            // Deri kabza + topuz
            let grip_h = size.saturating_sub((guard_y - y) + 6).max(3);
            canvas.fill_rect(cx, guard_y + 3, bw, grip_h, HUD_INPUT_BG);
            canvas.fill_rect(cx + 1, guard_y + 3, 2, grip_h, HUD_ICON_BARK);
            canvas.fill_rect(cx, y + size.saturating_sub(4), bw, 2, blade_col);
            return;
        }
        ItemRole::ConsumableFood => {
            if entry.name == "PISMIS YEMEK" {
                // Kızarmış sıcak biftek/yemek: koyu kenar + altın-kahve et + ızgara çizgileri + parlama
                let pad = 2;
                let mw = size.saturating_sub(pad * 2);
                let mh = (size * 66 / 100).max(8);
                let mx = x + pad;
                let my = y + size.saturating_sub(mh) / 2 + 1;
                canvas.fill_rect(mx, my, mw, mh, HUD_ICON_BARK);
                canvas.fill_rect(mx + 1, my + 1, mw.saturating_sub(2), mh.saturating_sub(2), HUD_ICON_WOOD);
                canvas.fill_rect(mx + 2, my + 2, mw.saturating_sub(5), mh.saturating_sub(5), HUD_GOLD);
                // Koyu ızgara izleri
                let g1 = mx + mw / 3;
                let g2 = mx + (mw * 2) / 3;
                canvas.fill_rect(g1, my + 2, 1, mh.saturating_sub(4), HUD_ICON_BARK);
                canvas.fill_rect(g2, my + 2, 1, mh.saturating_sub(4), HUD_ICON_BARK);
                // Üst parlama + küçük kemik ucu
                canvas.fill_rect(mx + 3, my + 2, (mw / 3).max(2), 1, HUD_ICON_YELLOW);
                canvas.fill_rect(mx + mw.saturating_sub(4), my + mh / 2 - 1, 3, 3, HUD_WHITE);
                canvas.draw_rect_border(mx, my, mw, mh, 1, HUD_INPUT_BG);
                return;
            }
            if entry.name == "CIG ET" {
                // Çiğ kırmızı et: koyu kontur + parlak kırmızı gövde + açık yağ damarları + beyaz kemik
                let pad = 2;
                let mw = size.saturating_sub(pad * 2);
                let mh = (size * 64 / 100).max(8);
                let mx = x + pad;
                let my = y + size.saturating_sub(mh) / 2 + 1;
                canvas.fill_rect(mx, my, mw, mh, HUD_RED);
                canvas.fill_rect(mx, my + mh.saturating_sub(3), mw, 3, HUD_ICON_BARK);
                // Yağ damarı ve kemik ucu
                canvas.fill_rect(mx + 3, my + 2, mw.saturating_sub(8), 2, HUD_ICON_SNOW);
                canvas.fill_rect(mx + 2, my + mh / 2, (mw / 2).max(3), 1, HUD_WHITE);
                canvas.fill_rect(mx + mw.saturating_sub(5), my + mh / 2 - 2, 4, 4, HUD_WHITE);
                canvas.draw_rect_border(mx, my, mw, mh, 1, HUD_INPUT_BG);
                return;
            }
            // Orman meyvesi salkımı: üstte yeşil yaprak + koyu gölgeli 3 kırmızı meyve + parlama
            let mid = size / 2;
            canvas.fill_rect(x + mid.saturating_sub(4), y + 3, 8, 3, HUD_GREEN);
            canvas.fill_rect(x + mid.saturating_sub(1), y + 2, 2, 3, HUD_ICON_GRASS);
            let r = (size as f32 * 0.22).max(3.0);
            let r_out = r + 0.7;
            let centers = [
                (x as f32 + size as f32 * 0.36, y as f32 + size as f32 * 0.56),
                (x as f32 + size as f32 * 0.64, y as f32 + size as f32 * 0.56),
                (x as f32 + size as f32 * 0.50, y as f32 + size as f32 * 0.72),
            ];
            for &(cx, cy) in &centers {
                for py in y..(y + size) {
                    for px in x..(x + size) {
                        let dx = px as f32 + 0.5 - cx;
                        let dy = py as f32 + 0.5 - cy;
                        let d2 = dx * dx + dy * dy;
                        if d2 <= r_out * r_out {
                            canvas.set_pixel(px, py, HUD_INPUT_BG);
                        }
                    }
                }
            }
            for &(cx, cy) in &centers {
                for py in y..(y + size) {
                    for px in x..(x + size) {
                        let dx = px as f32 + 0.5 - cx;
                        let dy = py as f32 + 0.5 - cy;
                        let d2 = dx * dx + dy * dy;
                        if d2 <= r * r {
                            canvas.set_pixel(px, py, HUD_RED);
                        }
                    }
                }
                let sx = (cx - r * 0.35).round().max(x as f32) as usize;
                let sy = (cy - r * 0.35).round().max(y as f32) as usize;
                canvas.set_pixel(sx, sy, HUD_WHITE);
            }
            return;
        }
        ItemRole::WaterBucket => {
            // Metalik kova gövdesi + koyu dış kontur + parlak cyan su yüzeyi + beyaz parlama
            let bx = x + 3;
            let by = y + (size * 34 / 100);
            let bw = size.saturating_sub(6);
            let bh = size.saturating_sub((size * 34 / 100) + 2);
            canvas.draw_rect_border(bx + 2, y + 2, bw.saturating_sub(4), (size * 30 / 100).max(4), 1, HUD_ICON_STEEL);
            canvas.fill_rect(bx, by, bw, bh, HUD_ICON_STEEL);
            canvas.fill_rect(bx + 1, by + 1, 2, bh.saturating_sub(2), HUD_WHITE);
            canvas.fill_rect(bx + 2, by + bh.saturating_sub(2), bw.saturating_sub(4), 2, HUD_ICON_STONE_DARK);
            canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
            let water_h = (bh * 45 / 100).max(3);
            canvas.fill_rect(bx + 2, by + 1, bw.saturating_sub(4), water_h, HUD_CYAN);
            canvas.fill_rect(bx + 3, by + 1, bw.saturating_sub(6), 1, HUD_WHITE);
            return;
        }
        ItemRole::Bow => {
            let mid_y = y + size / 2;
            let bow_x = x + size * 36 / 100;
            // Koyu kontur + ahşap yay kavisi
            canvas.fill_rect(bow_x + 2, y + 1, 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(bow_x, y + 4, 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(bow_x.saturating_sub(1), mid_y.saturating_sub(4), 4, 8, HUD_INPUT_BG);
            canvas.fill_rect(bow_x, y + size.saturating_sub(10), 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(bow_x + 2, y + size.saturating_sub(7), 4, 5, HUD_INPUT_BG);
            canvas.fill_rect(bow_x + 3, y + 2, 2, 4, HUD_ICON_WOOD);
            canvas.fill_rect(bow_x + 1, y + 5, 2, 4, HUD_ICON_WOOD);
            canvas.fill_rect(bow_x, mid_y.saturating_sub(3), 2, 6, HUD_ICON_BARK);
            canvas.fill_rect(bow_x + 1, y + size.saturating_sub(9), 2, 4, HUD_ICON_WOOD);
            canvas.fill_rect(bow_x + 3, y + size.saturating_sub(6), 2, 4, HUD_ICON_WOOD);
            // Gergin kiriş
            let str_x = x + size * 68 / 100;
            canvas.fill_rect(str_x, y + 3, 1, size.saturating_sub(6), HUD_WHITE);
            // Hazır ok
            canvas.fill_rect(bow_x + 1, mid_y, size.saturating_sub(size * 38 / 100), 1, HUD_ICON_SAND);
            canvas.fill_rect(x + size.saturating_sub(5), mid_y.saturating_sub(1), 3, 3, HUD_ICON_STONE);
            canvas.set_pixel(x + size.saturating_sub(3), mid_y, HUD_WHITE);
            return;
        }
        ItemRole::Bandage => {
            // Rulo beyaz gazlı bez bandaj + koyu dış kontur + kırmızı ilk yardım artısı
            let pad = 3;
            let bw = size.saturating_sub(pad * 2);
            let bh = (size * 64 / 100).max(8);
            let bx = x + pad;
            let by = y + size.saturating_sub(bh) / 2;
            canvas.fill_rect(bx, by, bw, bh, HUD_WHITE);
            canvas.fill_rect(bx, by + bh.saturating_sub(3), bw, 3, HUD_ICON_SNOW);
            canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
            canvas.fill_rect(bx + bw.saturating_sub(4), by + 1, 1, bh.saturating_sub(2), HUD_ICON_STONE);
            let mid_x = bx + (bw / 2).saturating_sub(2);
            let mid_y = by + bh / 2;
            let arm = (bh / 3).max(2);
            canvas.fill_rect(mid_x, mid_y.saturating_sub(1), 4, 2, HUD_RED);
            canvas.fill_rect(mid_x + 1, mid_y.saturating_sub(arm / 2 + 1), 2, arm + 2, HUD_RED);
            return;
        }
        ItemRole::Armor(slot, tier) => {
            let (main_col, dark_col, hi_col) = match tier {
                ArmorTier::Leather => (HUD_ICON_WOOD, HUD_ICON_BARK, HUD_ICON_SAND),
                ArmorTier::Copper => (HUD_ICON_COPPER, HUD_ICON_COPPER_DARK, HUD_ICON_SAND),
                ArmorTier::Iron => (HUD_ICON_STEEL, HUD_ICON_BASALT, HUD_WHITE),
                ArmorTier::Gold => (HUD_GOLD, HUD_ICON_GOLD_DARK, HUD_WHITE),
                ArmorTier::Crystal => (HUD_CYAN, HUD_ICON_CRYSTAL_DARK, HUD_WHITE),
            };
            let pad = (size / 6).max(2);
            match slot {
                ArmorSlot::Head => {
                    let w = size.saturating_sub(pad * 2).max(6);
                    let h = (size * 68 / 100).max(6);
                    let hx = x + (size - w) / 2;
                    let hy = y + (size - h) / 2;
                    canvas.fill_rect(hx, hy, w, h, dark_col);
                    canvas.fill_rect(hx + 1, hy + 1, w.saturating_sub(2), h.saturating_sub(2), main_col);
                    canvas.fill_rect(hx + 2, hy + 1, w.saturating_sub(4), 2, hi_col);
                    canvas.fill_rect(hx + 2, hy + h / 2, w.saturating_sub(4), 3, HUD_INPUT_BG);
                    canvas.draw_rect_border(hx, hy, w, h, 1, HUD_INPUT_BG);
                }
                ArmorSlot::Chest => {
                    let vx = x + pad;
                    let vy = y + 3;
                    let vw = size.saturating_sub(pad * 2).max(6);
                    let vh = size.saturating_sub(6).max(6);
                    let sh_w = (vw / 3).max(3);
                    canvas.fill_rect(vx, vy, sh_w, 4, dark_col);
                    canvas.fill_rect(vx + vw.saturating_sub(sh_w), vy, sh_w, 4, dark_col);
                    canvas.fill_rect(vx + 1, vy + 3, vw.saturating_sub(2), vh.saturating_sub(3), dark_col);
                    canvas.fill_rect(vx + 2, vy + 4, vw.saturating_sub(4), vh.saturating_sub(5), main_col);
                    canvas.fill_rect(vx + 2, vy + 4, vw.saturating_sub(4), 2, hi_col);
                    canvas.fill_rect(vx + 1, vy + vh.saturating_sub(5), vw.saturating_sub(2), 2, dark_col);
                    canvas.draw_rect_border(vx + 1, vy + 3, vw.saturating_sub(2), vh.saturating_sub(3), 1, HUD_INPUT_BG);
                }
                ArmorSlot::Legs => {
                    let w = size.saturating_sub(pad * 2).max(6);
                    let lx = x + (size - w) / 2;
                    let ly = y + 4;
                    let h = size.saturating_sub(7).max(6);
                    let leg_w = (w / 2).saturating_sub(1).max(2);
                    canvas.fill_rect(lx, ly, w, 4, dark_col);
                    canvas.fill_rect(lx + 1, ly + 1, w.saturating_sub(2), 2, hi_col);
                    canvas.fill_rect(lx, ly + 3, leg_w, h.saturating_sub(3), main_col);
                    canvas.fill_rect(lx + w - leg_w, ly + 3, leg_w, h.saturating_sub(3), main_col);
                    canvas.draw_rect_border(lx, ly, w, h, 1, HUD_INPUT_BG);
                }
                ArmorSlot::Boots => {
                    let bw = (size / 3).max(4);
                    let bh = (size * 52 / 100).max(5);
                    let by = y + size.saturating_sub(bh + 3);
                    let lx = x + 3;
                    let rx = x + size.saturating_sub(bw + 3);
                    canvas.fill_rect(lx, by, bw, bh, dark_col);
                    canvas.fill_rect(lx + 1, by + 1, bw.saturating_sub(2), bh.saturating_sub(2), main_col);
                    canvas.fill_rect(lx + 1, by + 1, bw.saturating_sub(2), 2, hi_col);
                    canvas.draw_rect_border(lx, by, bw, bh, 1, HUD_INPUT_BG);
                    canvas.fill_rect(rx, by, bw, bh, dark_col);
                    canvas.fill_rect(rx + 1, by + 1, bw.saturating_sub(2), bh.saturating_sub(2), main_col);
                    canvas.fill_rect(rx + 1, by + 1, bw.saturating_sub(2), 2, hi_col);
                    canvas.draw_rect_border(rx, by, bw, bh, 1, HUD_INPUT_BG);
                }
                ArmorSlot::Back => {
                    let mid_x = x + size / 2;
                    let top_y = y + 4;
                    let wing_w = (size * 42 / 100).max(5);
                    let wing_h = (size * 58 / 100).max(7);
                    // Sol ve sağ kanat siluetleri + merkez kayış
                    canvas.fill_rect(mid_x.saturating_sub(wing_w + 1), top_y + 2, wing_w, wing_h.saturating_sub(2), dark_col);
                    canvas.fill_rect(mid_x.saturating_sub(wing_w), top_y + 3, wing_w.saturating_sub(2), wing_h.saturating_sub(5), main_col);
                    canvas.fill_rect(mid_x.saturating_sub(wing_w), top_y + 3, wing_w.saturating_sub(2), 2, hi_col);
                    canvas.fill_rect(mid_x + 1, top_y + 2, wing_w, wing_h.saturating_sub(2), dark_col);
                    canvas.fill_rect(mid_x + 2, top_y + 3, wing_w.saturating_sub(2), wing_h.saturating_sub(5), main_col);
                    canvas.fill_rect(mid_x + 2, top_y + 3, wing_w.saturating_sub(2), 2, hi_col);
                    canvas.fill_rect(mid_x.saturating_sub(2), top_y + 1, 4, wing_h, HUD_INPUT_BG);
                    canvas.fill_rect(mid_x.saturating_sub(1), top_y + 3, 2, 4, hi_col);
                }
            }
            return;
        }
        ItemRole::LeatherVest => {
            // Kahverengi deri zırh yeleği: omuz askıları + yaka boşluğu + açık dikiş + altın toka
            let pad = (size / 6).max(2);
            let vx = x + pad;
            let vy = y + 3;
            let vw = size.saturating_sub(pad * 2);
            let vh = size.saturating_sub(6);
            let shoulder_w = (vw / 3).max(4);
            let neck_w = vw.saturating_sub(shoulder_w * 2).max(2);
            canvas.fill_rect(vx, vy, shoulder_w, 4, HUD_ICON_BARK);
            canvas.fill_rect(vx + vw.saturating_sub(shoulder_w), vy, shoulder_w, 4, HUD_ICON_BARK);
            let body_y = vy + 4;
            let body_h = vh.saturating_sub(4);
            canvas.fill_rect(vx + 1, body_y, vw.saturating_sub(2), body_h, HUD_ICON_BARK);
            canvas.fill_rect(vx + 3, body_y + 1, vw.saturating_sub(6), body_h.saturating_sub(3), HUD_ICON_WOOD);
            canvas.fill_rect(vx + shoulder_w, body_y, neck_w, 2, HUD_ICON_SAND);
            let mid_x = x + size / 2;
            canvas.fill_rect(mid_x.saturating_sub(1), body_y + 2, 2, body_h.saturating_sub(4), HUD_ICON_BARK);
            let belt_y = vy + vh.saturating_sub(5);
            canvas.fill_rect(vx + 1, belt_y, vw.saturating_sub(2), 2, HUD_ICON_STONE_DARK);
            canvas.fill_rect(mid_x.saturating_sub(2), belt_y, 4, 2, HUD_GOLD);
            canvas.draw_rect_border(vx + 1, body_y, vw.saturating_sub(2), body_h, 1, HUD_INPUT_BG);
            return;
        }
        ItemRole::Standard => match entry.name {
            "SANDIK" => {
                let pad = 2;
                let bw = size.saturating_sub(pad * 2);
                let bh = (size * 76 / 100).max(10);
                let bx = x + pad;
                let by = y + size.saturating_sub(bh) / 2;
                canvas.fill_rect(bx, by, bw, bh, HUD_ICON_WOOD);
                canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(2), 2, HUD_ICON_SAND);
                canvas.fill_rect(bx, by, 2, bh, HUD_ICON_BARK);
                canvas.fill_rect(bx + bw.saturating_sub(2), by, 2, bh, HUD_ICON_BARK);
                let seam_y = by + bh * 40 / 100;
                canvas.fill_rect(bx, seam_y, bw, 2, HUD_ICON_BARK);
                canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
                let lx = bx + (bw / 2).saturating_sub(2);
                canvas.fill_rect(lx, seam_y.saturating_sub(1), 4, 5, HUD_GOLD);
                canvas.fill_rect(lx + 1, seam_y + 1, 2, 2, HUD_ICON_YELLOW);
                return;
            }
            "CALISMA MASASI" => {
                let pad = 2;
                let bw = size.saturating_sub(pad * 2);
                let bx = x + pad;
                let by = y + 3;
                let bh = size.saturating_sub(6);
                let top_h = (bh * 42 / 100).max(5);
                canvas.fill_rect(bx, by, bw, top_h, HUD_ICON_WOOD);
                canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(2), 1, HUD_ICON_SAND);
                let gx = bx + bw / 4;
                let gy = by + 2;
                canvas.set_pixel(gx, gy, HUD_ICON_BARK);
                canvas.set_pixel(gx + 3, gy, HUD_ICON_BARK);
                canvas.set_pixel(gx, gy + 2, HUD_ICON_BARK);
                canvas.set_pixel(gx + 3, gy + 2, HUD_ICON_BARK);
                let body_y = by + top_h;
                let body_h = bh.saturating_sub(top_h);
                canvas.fill_rect(bx + 1, body_y, bw.saturating_sub(2), body_h, HUD_ICON_BARK);
                canvas.fill_rect(bx + 3, body_y + 1, bw.saturating_sub(6), body_h.saturating_sub(3), HUD_ICON_WOOD);
                canvas.fill_rect(bx + 4, body_y + 2, 3, 4, HUD_ICON_STEEL);
                canvas.fill_rect(bx + bw.saturating_sub(7), body_y + 2, 2, 5, HUD_ICON_STONE_DARK);
                canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
                return;
            }
            "KAMP ATESI" => {
                // Çapraz odunlar + altta taş halkası + katmanlı sıcak alev
                let cx = x + size / 2;
                let base_y = y + size.saturating_sub(5);
                canvas.fill_rect(x + 3, base_y.saturating_sub(1), size.saturating_sub(6), 3, HUD_ICON_BARK);
                canvas.fill_rect(x + 4, base_y, size.saturating_sub(8), 2, HUD_ICON_WOOD);
                canvas.fill_rect(x + 3, base_y + 1, 3, 2, HUD_ICON_STONE);
                canvas.fill_rect(x + size.saturating_sub(6), base_y + 1, 3, 2, HUD_ICON_STONE);
                let fw = (size * 52 / 100).max(6);
                let fh = (size * 58 / 100).max(7);
                let fx = cx.saturating_sub(fw / 2);
                let fy = base_y.saturating_sub(fh);
                canvas.fill_rect(fx.saturating_sub(1), fy + 1, fw + 2, fh, HUD_INPUT_BG);
                canvas.fill_rect(fx, fy + 2, fw, fh.saturating_sub(2), HUD_ICON_FLAME);
                if fw >= 6 {
                    canvas.fill_rect(fx + 2, fy + 4, fw - 4, fh.saturating_sub(4), HUD_ICON_YELLOW);
                }
                if fw >= 8 {
                    canvas.fill_rect(fx + 3, fy + fh / 2, fw - 6, (fh / 3).max(2), HUD_WHITE);
                }
                canvas.set_pixel(cx, fy, HUD_ICON_YELLOW);
                return;
            }
            "DEMIR KULCE" => {
                // 3 ton gölgeli demir külçe çubuğu
                let pad = 2;
                let iw = size.saturating_sub(pad * 2);
                let ih = (size * 54 / 100).max(7);
                let ix = x + pad;
                let iy = y + size.saturating_sub(ih) / 2 + 1;
                canvas.fill_rect(ix, iy, iw, ih, HUD_ICON_STEEL);
                canvas.fill_rect(ix + 2, iy, iw.saturating_sub(4), 3, HUD_WHITE);
                canvas.fill_rect(ix, iy + ih.saturating_sub(3), iw, 3, HUD_ICON_BASALT);
                canvas.fill_rect(ix + iw.saturating_sub(3), iy + 2, 3, ih.saturating_sub(2), HUD_ICON_STONE_DARK);
                canvas.draw_rect_border(ix, iy, iw, ih, 1, HUD_INPUT_BG);
                return;
            }
            "YATAK" => {
                // Ahşap karyola + beyaz yastık + kırmızı yorgan
                let pad = 2;
                let bw = size.saturating_sub(pad * 2);
                let bh = (size * 58 / 100).max(8);
                let bx = x + pad;
                let by = y + size.saturating_sub(bh) / 2 + 2;
                // Ahşap gövde ve ayaklar
                canvas.fill_rect(bx, by + bh.saturating_sub(4), bw, 3, HUD_ICON_WOOD);
                canvas.fill_rect(bx, by + bh.saturating_sub(1), 2, 2, HUD_ICON_BARK);
                canvas.fill_rect(bx + bw.saturating_sub(2), by + bh.saturating_sub(1), 2, 2, HUD_ICON_BARK);
                // Beyaz yastık
                let pw = (bw * 34 / 100).max(4);
                canvas.fill_rect(bx + 1, by, pw, bh.saturating_sub(4), HUD_WHITE);
                canvas.fill_rect(bx + 1, by, pw, 1, HUD_ICON_SNOW);
                // Kırmızı yorgan
                let qx = bx + 1 + pw;
                let qw = bw.saturating_sub(pw + 2);
                canvas.fill_rect(qx, by, qw, bh.saturating_sub(3), HUD_RED);
                canvas.fill_rect(qx, by, qw, 2, HUD_ICON_SNOW);
                canvas.draw_rect_border(bx, by, bw, bh.saturating_sub(1), 1, HUD_INPUT_BG);
                return;
            }
            "KAPI" => {
                // Dikey ahşap kapı: koyu panel çerçeve + pencere girintisi + altın kol
                let dw = (size * 58 / 100).max(8);
                let dh = size.saturating_sub(4);
                let dx = x + size.saturating_sub(dw) / 2;
                let dy = y + 2;
                canvas.fill_rect(dx, dy, dw, dh, HUD_ICON_WOOD);
                canvas.fill_rect(dx + 2, dy + 2, dw.saturating_sub(4), (dh / 3).max(3), HUD_ICON_BARK);
                canvas.fill_rect(dx + 3, dy + 3, dw.saturating_sub(6), (dh / 4).max(2), HUD_INPUT_BG);
                canvas.fill_rect(dx + dw / 2, dy + dh / 2, 1, dh / 2 - 2, HUD_ICON_BARK);
                canvas.fill_rect(dx + dw.saturating_sub(4), dy + dh / 2, 2, 2, HUD_GOLD);
                canvas.draw_rect_border(dx, dy, dw, dh, 1, HUD_INPUT_BG);
                return;
            }
            "TAS OCAK" => {
                // Taş fırın: gri gövde + kemerli ateş ağzı + parlayan kor
                let pad = 2;
                let s = size.saturating_sub(pad * 2);
                let fx = x + pad;
                let fy = y + pad;
                canvas.fill_rect(fx, fy, s, s, HUD_ICON_STONE);
                canvas.fill_rect(fx, fy, s, 2, HUD_WHITE);
                canvas.fill_rect(fx, fy + s.saturating_sub(3), s, 3, HUD_ICON_STONE_DARK);
                canvas.fill_rect(fx + s.saturating_sub(3), fy + 2, 3, s.saturating_sub(2), HUD_ICON_STONE_DARK);
                // Ateş ağzı
                let ow = (s * 54 / 100).max(6);
                let oh = (s * 44 / 100).max(5);
                let ox = fx + s.saturating_sub(ow) / 2;
                let oy = fy + s.saturating_sub(oh + 2);
                canvas.fill_rect(ox, oy, ow, oh, HUD_INPUT_BG);
                canvas.fill_rect(ox + 1, oy + 2, ow.saturating_sub(2), oh.saturating_sub(3), HUD_ICON_FLAME);
                canvas.fill_rect(ox + 2, oy + 3, ow.saturating_sub(4), (oh / 2).max(2), HUD_ICON_YELLOW);
                canvas.draw_rect_border(fx, fy, s, s, 1, HUD_INPUT_BG);
                return;
            }
            "BITKI LIFI" => {
                // Bağlanmış yeşil/bej bitki lifi demeti
                let cx = x + size / 2;
                canvas.fill_rect(cx.saturating_sub(4), y + 4, 2, size.saturating_sub(8), HUD_ICON_GRASS);
                canvas.fill_rect(cx.saturating_sub(1), y + 3, 2, size.saturating_sub(6), HUD_GREEN);
                canvas.fill_rect(cx + 2, y + 4, 2, size.saturating_sub(8), HUD_ICON_SAND);
                // Orta bağ ipi
                canvas.fill_rect(cx.saturating_sub(5), y + size / 2 - 1, 10, 3, HUD_ICON_BARK);
                canvas.fill_rect(cx.saturating_sub(4), y + size / 2, 8, 1, HUD_GOLD);
                return;
            }
            "TOHUM" => {
                // Altın-kahve tohum taneleri kümesi
                let coords = [
                    (x + size * 30 / 100, y + size * 42 / 100),
                    (x + size * 56 / 100, y + size * 34 / 100),
                    (x + size * 44 / 100, y + size * 64 / 100),
                    (x + size * 66 / 100, y + size * 62 / 100),
                ];
                for &(sx, sy) in &coords {
                    canvas.fill_rect(sx.saturating_sub(1), sy.saturating_sub(1), 5, 5, HUD_INPUT_BG);
                    canvas.fill_rect(sx, sy, 3, 3, HUD_ICON_BARK);
                    canvas.fill_rect(sx, sy, 2, 2, HUD_ICON_YELLOW);
                }
                return;
            }
            "CICEK YAPRAGI" => {
                // Canlı kırmızı/altın çiçek yaprağı
                let cx = x + size / 2;
                let cy = y + size / 2;
                let p = (size / 5).max(3);
                canvas.fill_rect(cx.saturating_sub(p + 1), cy.saturating_sub(p + 1), p * 2 + 2, p * 2 + 2, HUD_INPUT_BG);
                canvas.fill_rect(cx.saturating_sub(p), cy.saturating_sub(p), p * 2, p * 2, HUD_RED);
                canvas.fill_rect(cx.saturating_sub(p / 2), cy.saturating_sub(p + 2), p, p + 4, HUD_RED);
                canvas.fill_rect(cx.saturating_sub(p + 2), cy.saturating_sub(p / 2), p + 4, p, HUD_RED);
                canvas.fill_rect(cx.saturating_sub(2), cy.saturating_sub(2), 4, 4, HUD_ICON_YELLOW);
                return;
            }
            "CUBUK" => {
                // Çapraz ahşap çubuk + koyu kontur
                let steps = size.saturating_sub(6).max(3);
                for i in 0..steps {
                    let px = x + 3 + i;
                    let py = y + size.saturating_sub(5 + i);
                    canvas.fill_rect(px.saturating_sub(1), py, 4, 3, HUD_INPUT_BG);
                }
                for i in 0..steps {
                    let px = x + 3 + i;
                    let py = y + size.saturating_sub(5 + i);
                    canvas.fill_rect(px, py, 2, 2, HUD_ICON_WOOD);
                    canvas.set_pixel(px, py, HUD_ICON_SAND);
                }
                return;
            }
            "DERI" => {
                // Tabaklanmış hayvan derisi postu
                let pad = 3;
                let lw = size.saturating_sub(pad * 2);
                let lh = size.saturating_sub(pad * 2 + 2);
                let lx = x + pad;
                let ly = y + pad + 1;
                canvas.fill_rect(lx, ly + 2, lw, lh.saturating_sub(4), HUD_ICON_BARK);
                canvas.fill_rect(lx + 2, ly, lw.saturating_sub(4), lh, HUD_ICON_BARK);
                canvas.fill_rect(lx + 3, ly + 2, lw.saturating_sub(6), lh.saturating_sub(4), HUD_ICON_WOOD);
                canvas.fill_rect(lx + 4, ly + 3, (lw / 3).max(2), 2, HUD_ICON_SAND);
                canvas.draw_rect_border(lx + 2, ly, lw.saturating_sub(4), lh, 1, HUD_INPUT_BG);
                return;
            }
            "YUN" => {
                // Yumuşak kabarık beyaz yün yumağı
                let pad = 3;
                let ww = size.saturating_sub(pad * 2);
                let wh = (size * 68 / 100).max(8);
                let wx = x + pad;
                let wy = y + size.saturating_sub(wh) / 2;
                canvas.fill_rect(wx + 2, wy, ww.saturating_sub(4), wh, HUD_WHITE);
                canvas.fill_rect(wx, wy + 2, ww, wh.saturating_sub(4), HUD_WHITE);
                canvas.fill_rect(wx + 1, wy + wh.saturating_sub(4), ww.saturating_sub(2), 3, HUD_ICON_SNOW);
                canvas.fill_rect(wx + 3, wy + 2, 2, 2, HUD_ICON_SNOW);
                canvas.draw_rect_border(wx + 1, wy + 1, ww.saturating_sub(2), wh.saturating_sub(2), 1, HUD_INPUT_BG);
                return;
            }
            "OK" => {
                // Çapraz ok: taş uç + ahşap gövde + beyaz tüy
                let steps = size.saturating_sub(6).max(4);
                for i in 0..steps {
                    let px = x + 3 + i;
                    let py = y + size.saturating_sub(5 + i);
                    canvas.fill_rect(px, py, 2, 2, HUD_ICON_WOOD);
                }
                // Beyaz tüy (sol-alt)
                canvas.fill_rect(x + 2, y + size.saturating_sub(6), 3, 2, HUD_WHITE);
                canvas.fill_rect(x + 3, y + size.saturating_sub(4), 2, 2, HUD_WHITE);
                // Taş sivri ok ucu (sağ-üst)
                let tx = x + size.saturating_sub(6);
                let ty = y + 2;
                canvas.fill_rect(tx, ty, 4, 4, HUD_INPUT_BG);
                canvas.fill_rect(tx + 1, ty, 3, 3, HUD_ICON_STONE);
                canvas.set_pixel(tx + 3, ty, HUD_WHITE);
                return;
            }
            "ATES OKU" => {
                // Çapraz ok: alevli uç + ahşap gövde + beyaz tüy
                let steps = size.saturating_sub(6).max(4);
                for i in 0..steps {
                    let px = x + 3 + i;
                    let py = y + size.saturating_sub(5 + i);
                    canvas.fill_rect(px, py, 2, 2, HUD_ICON_WOOD);
                }
                canvas.fill_rect(x + 2, y + size.saturating_sub(6), 3, 2, HUD_WHITE);
                canvas.fill_rect(x + 3, y + size.saturating_sub(4), 2, 2, HUD_ICON_FLAME);
                let tx = x + size.saturating_sub(6);
                let ty = y + 2;
                canvas.fill_rect(tx.saturating_sub(1), ty, 5, 5, HUD_ICON_FLAME);
                canvas.fill_rect(tx + 1, ty, 3, 3, HUD_ICON_YELLOW);
                canvas.set_pixel(tx + 3, ty, HUD_WHITE);
                return;
            }
            "KRISTAL OK" => {
                // Çapraz ok: parlayan camgöbeği kristal uç + ahşap gövde + açık tüy
                let steps = size.saturating_sub(6).max(4);
                for i in 0..steps {
                    let px = x + 3 + i;
                    let py = y + size.saturating_sub(5 + i);
                    canvas.fill_rect(px, py, 2, 2, HUD_ICON_WOOD);
                }
                canvas.fill_rect(x + 2, y + size.saturating_sub(6), 3, 2, HUD_WHITE);
                canvas.fill_rect(x + 3, y + size.saturating_sub(4), 2, 2, HUD_ICON_CRYSTAL);
                let tx = x + size.saturating_sub(6);
                let ty = y + 2;
                canvas.fill_rect(tx.saturating_sub(1), ty, 5, 5, HUD_ICON_CRYSTAL);
                canvas.fill_rect(tx + 1, ty, 3, 3, HUD_CYAN);
                canvas.set_pixel(tx + 3, ty, HUD_WHITE);
                return;
            }
            _ => {}
        },
    }
    match entry.kind {
        CatalogKind::LightOrb => {
            // Meşale ikonu: koyu kontur + dikey ahşap çubuk + kömür boyun + katmanlı sıcak alev
            let cx = x + size / 2;
            let stick_w = (size / 5).max(3);
            let sx = cx.saturating_sub(stick_w / 2);
            let stick_top = y + (size * 42 / 100);
            let stick_h = (y + size.saturating_sub(2)).saturating_sub(stick_top);
            canvas.fill_rect(sx.saturating_sub(1), stick_top, stick_w + 2, stick_h + 1, HUD_INPUT_BG);
            canvas.fill_rect(sx, stick_top, stick_w, stick_h, HUD_ICON_WOOD);
            canvas.fill_rect(sx + stick_w - 1, stick_top, 1, stick_h, HUD_ICON_BARK);
            canvas.fill_rect(sx, stick_top, stick_w, 2, HUD_ICON_BASALT);
            let fw = (stick_w + 4).min(size.saturating_sub(4));
            let fx = cx.saturating_sub(fw / 2);
            let fy = stick_top.saturating_sub(fw.min(stick_top.saturating_sub(y)));
            canvas.fill_rect(fx.saturating_sub(1), fy, fw + 2, fw, HUD_INPUT_BG);
            canvas.fill_rect(fx, fy + 1, fw, fw.saturating_sub(1), HUD_ICON_FLAME);
            if fw >= 5 {
                canvas.fill_rect(fx + 1, fy + 2, fw - 2, fw - 3, HUD_ICON_YELLOW);
            }
            if fw >= 7 {
                canvas.fill_rect(fx + 2, fy + 3, fw - 4, fw - 5, HUD_WHITE);
            }
            canvas.set_pixel(cx, fy, HUD_ICON_YELLOW);
        }
        CatalogKind::MirrorBlock => {
            // Parlak ayna/krom blok: koyu dış çerçeve + beyaz kenar + çapraz ışık şeritleri
            let pad = 2;
            let s = size.saturating_sub(pad * 2);
            canvas.fill_rect(x + pad, y + pad, s, s, HUD_ICON_CRYSTAL);
            canvas.draw_rect_border(x + pad + 1, y + pad + 1, s.saturating_sub(2), s.saturating_sub(2), 1, HUD_WHITE);
            for i in 4..size.saturating_sub(4) {
                let px = x + i;
                let py = y + size.saturating_sub(1 + i);
                canvas.set_pixel(px, py, HUD_WHITE);
                if px + 1 < x + size.saturating_sub(3) {
                    canvas.set_pixel(px + 1, py, HUD_WHITE);
                }
                if i + 4 < size.saturating_sub(4) {
                    canvas.set_pixel(x + i + 4, y + size.saturating_sub(1 + i), HUD_ICON_SNOW);
                }
            }
            canvas.draw_rect_border(x + pad, y + pad, s, s, 1, HUD_INPUT_BG);
        }
        CatalogKind::DestroyPhysics => {
            // Çelik kazma / Gravity Gun enerji ikonu
            let mid = size / 2;
            for i in 3..size.saturating_sub(3) {
                let px = x + i;
                let py = y + size.saturating_sub(1 + i);
                canvas.fill_rect(px.saturating_sub(1), py.saturating_sub(1), 4, 3, HUD_INPUT_BG);
            }
            for i in 3..size.saturating_sub(3) {
                let px = x + i;
                let py = y + size.saturating_sub(1 + i);
                canvas.fill_rect(px, py.saturating_sub(1), 2, 2, HUD_ICON_WOOD);
            }
            canvas.fill_rect(x + 3, y + 3, size.saturating_sub(7), 4, HUD_ICON_STEEL);
            canvas.fill_rect(x + size.saturating_sub(7), y + 3, 4, size.saturating_sub(8), HUD_ICON_STEEL);
            canvas.fill_rect(x + mid.saturating_sub(2), y + mid.saturating_sub(2), 4, 4, HUD_CYAN);
            canvas.set_pixel(x + mid.saturating_sub(1), y + mid.saturating_sub(1), HUD_WHITE);
        }
        CatalogKind::Block(mat) if mat == material::PRISM => {
            let pad = 2;
            let s = size.saturating_sub(pad * 2);
            canvas.fill_rect(x + pad, y + pad, s, s, HUD_CYAN);
            let band = (s / 3).max(3);
            canvas.fill_rect(x + pad, y + pad, s, band, HUD_GOLD);
            canvas.fill_rect(x + pad + band, y + pad + band, s.saturating_sub(band), band, HUD_GREEN);
            canvas.fill_rect(x + pad + 2, y + pad + 2, (s / 2).max(3), 2, HUD_WHITE);
            canvas.draw_rect_border(x + pad + 1, y + pad + 1, s.saturating_sub(2), s.saturating_sub(2), 1, HUD_WHITE);
            canvas.draw_rect_border(x + pad, y + pad, s, s, 1, HUD_INPUT_BG);
        }
        CatalogKind::Block(mat) => {
            // 3B gölgeli voksel blok ikonu + malzemeye özel piksel dokusu
            let pad = 2;
            let s = size.saturating_sub(pad * 2);
            let bx = x + pad;
            let by = y + pad;
            let sh = (s / 4).max(3);
            if mat == material::GRASS {
                // Altı zengin toprak, üstü taşan yeşil çimen
                canvas.fill_rect(bx, by, s, s, HUD_ICON_BARK);
                canvas.fill_rect(bx, by + s.saturating_sub(sh), s, sh, HUD_INPUT_BG);
                let top_h = (s * 38 / 100).max(4);
                canvas.fill_rect(bx, by, s, top_h, HUD_ICON_GRASS);
                canvas.fill_rect(bx, by, s, 2, HUD_GREEN);
                canvas.fill_rect(bx + 2, by + top_h, 2, 2, HUD_ICON_GRASS);
                canvas.fill_rect(bx + s / 2, by + top_h, 3, 2, HUD_ICON_GRASS);
                canvas.fill_rect(bx + s.saturating_sub(4), by + top_h, 2, 2, HUD_ICON_GRASS);
                canvas.draw_rect_border(bx, by, s, s, 1, HUD_INPUT_BG);
                return;
            }
            canvas.fill_rect(bx, by, s, s, entry.primary_col);
            canvas.fill_rect(bx, by, s, 2, HUD_WHITE);
            canvas.fill_rect(bx + s.saturating_sub(sh), by + 2, sh, s.saturating_sub(2), entry.accent_col);
            canvas.fill_rect(bx, by + s.saturating_sub(sh), s, sh, entry.accent_col);
            // Malzeme bazlı belirgin doku detayları
            match mat {
                material::WOOD => {
                    canvas.fill_rect(bx + 1, by + s / 3, s.saturating_sub(2), 1, HUD_ICON_BARK);
                    canvas.fill_rect(bx + 1, by + (s * 2) / 3, s.saturating_sub(2), 1, HUD_ICON_BARK);
                }
                material::RED_SANDSTONE => {
                    canvas.fill_rect(bx + 1, by + s / 3, s.saturating_sub(2), 2, HUD_ICON_SAND);
                    canvas.fill_rect(bx + 1, by + (s * 2) / 3, s.saturating_sub(2), 1, HUD_ICON_BARK);
                }
                material::STONE => {
                    canvas.fill_rect(bx + 3, by + 4, 3, 2, HUD_ICON_STONE_DARK);
                    canvas.fill_rect(bx + s / 2, by + s / 2, 4, 2, HUD_ICON_STONE_DARK);
                    canvas.set_pixel(bx + 5, by + s / 2, HUD_WHITE);
                }
                material::BASALT => {
                    canvas.fill_rect(bx + s / 3, by + 2, 1, s.saturating_sub(4), HUD_INPUT_BG);
                    canvas.fill_rect(bx + (s * 2) / 3, by + 2, 1, s.saturating_sub(4), HUD_INPUT_BG);
                }
                material::COAL_ORE => {
                    canvas.fill_rect(bx, by, s, s, HUD_ICON_STONE);
                    canvas.fill_rect(bx, by, s, 2, HUD_WHITE);
                    canvas.fill_rect(bx + 3, by + 4, 4, 3, HUD_INPUT_BG);
                    canvas.fill_rect(bx + s.saturating_sub(8), by + s / 2, 4, 4, HUD_INPUT_BG);
                    canvas.fill_rect(bx + 4, by + s.saturating_sub(7), 3, 3, HUD_ICON_BASALT);
                }
                material::IRON_ORE => {
                    canvas.fill_rect(bx, by, s, s, HUD_ICON_STONE);
                    canvas.fill_rect(bx, by, s, 2, HUD_WHITE);
                    canvas.fill_rect(bx + 3, by + 4, 4, 3, HUD_ICON_SAND);
                    canvas.fill_rect(bx + s.saturating_sub(8), by + s / 2, 4, 3, HUD_ICON_WOOD);
                    canvas.fill_rect(bx + 4, by + s.saturating_sub(7), 3, 3, HUD_GOLD);
                }
                material::COPPER_ORE => {
                    canvas.fill_rect(bx, by, s, s, HUD_ICON_STONE);
                    canvas.fill_rect(bx, by, s, 2, HUD_WHITE);
                    canvas.fill_rect(bx + 3, by + 4, 4, 3, HUD_ICON_COPPER);
                    canvas.fill_rect(bx + s.saturating_sub(8), by + s / 2, 4, 3, HUD_ICON_COPPER_DARK);
                    canvas.fill_rect(bx + 4, by + s.saturating_sub(7), 3, 3, HUD_ICON_SAND);
                }
                material::GOLD_ORE => {
                    canvas.fill_rect(bx, by, s, s, HUD_ICON_STONE);
                    canvas.fill_rect(bx, by, s, 2, HUD_WHITE);
                    canvas.fill_rect(bx + 3, by + 4, 4, 3, HUD_GOLD);
                    canvas.fill_rect(bx + s.saturating_sub(8), by + s / 2, 4, 3, HUD_ICON_GOLD_DARK);
                    canvas.fill_rect(bx + 4, by + s.saturating_sub(7), 3, 3, HUD_WHITE);
                }
                material::CRYSTAL_ORE => {
                    canvas.fill_rect(bx, by, s, s, HUD_ICON_BASALT);
                    canvas.fill_rect(bx, by, s, 2, HUD_CYAN);
                    canvas.fill_rect(bx + 3, by + 4, 4, 4, HUD_CYAN);
                    canvas.fill_rect(bx + s.saturating_sub(8), by + s / 2, 4, 4, HUD_WHITE);
                    canvas.fill_rect(bx + 4, by + s.saturating_sub(7), 3, 3, HUD_ICON_CRYSTAL_DARK);
                }
                material::PACKED_ICE => {
                    canvas.fill_rect(bx + 2, by + 3, 4, 2, HUD_WHITE);
                    canvas.fill_rect(bx + s / 2, by + s / 2, 3, 2, HUD_WHITE);
                }
                material::SAND => {
                    canvas.set_pixel(bx + 3, by + 5, HUD_ICON_BARK);
                    canvas.set_pixel(bx + s / 2, by + 4, HUD_WHITE);
                    canvas.set_pixel(bx + s.saturating_sub(5), by + s / 2, HUD_ICON_BARK);
                }
                material::DIRT => {
                    canvas.fill_rect(bx + 3, by + 5, 2, 2, HUD_INPUT_BG);
                    canvas.fill_rect(bx + s / 2, by + s / 2, 2, 2, HUD_ICON_WOOD);
                }
                material::DEEPSLATE => {
                    canvas.fill_rect(bx + 2, by + 5, s.saturating_sub(4), 1, HUD_ICON_STONE_DARK);
                    canvas.fill_rect(bx + 2, by + s / 2 + 1, s.saturating_sub(4), 1, HUD_INPUT_BG);
                    canvas.set_pixel(bx + 4, by + 7, HUD_ICON_STEEL);
                    canvas.set_pixel(bx + s.saturating_sub(5), by + s.saturating_sub(4), HUD_ICON_STEEL);
                }
                material::DRIPSTONE => {
                    canvas.fill_rect(bx + 3, by + 4, 2, s.saturating_sub(7), HUD_ICON_SAND);
                    canvas.fill_rect(bx + s / 2, by + 3, 2, s.saturating_sub(6), HUD_ICON_BARK);
                    canvas.fill_rect(bx + s.saturating_sub(5), by + 5, 2, s.saturating_sub(8), HUD_ICON_SAND);
                    canvas.set_pixel(bx + s / 2, by + s.saturating_sub(3), HUD_WHITE);
                }
                material::GLOW_MUSHROOM => {
                    let cap_y = by + 3;
                    canvas.fill_rect(bx + 2, cap_y, s.saturating_sub(4), 4, HUD_CYAN);
                    canvas.fill_rect(bx + 4, cap_y + 1, 2, 2, HUD_WHITE);
                    canvas.fill_rect(bx + s.saturating_sub(6), cap_y + 1, 2, 2, HUD_WHITE);
                    canvas.fill_rect(bx + s / 2 - 1, cap_y + 4, 2, s.saturating_sub(8), HUD_ICON_SAND);
                }
                _ => {}
            }
            canvas.draw_rect_border(bx, by, s, s, 1, HUD_INPUT_BG);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_faz1_catalog_entries_and_durability() {
        assert_eq!(CATALOG_ITEMS.len(), 92);
        assert_eq!(ITEM_SHIELD, 48);
        assert_eq!(ITEM_LEATHER_HELMET, 66);
        assert_eq!(ITEM_CRYSTAL_BOOTS, 84);
        assert_eq!(ITEM_LEATHER_GLIDER, 85);
        assert_eq!(ITEM_CRYSTAL_GLIDER, 86);
        assert_eq!(ITEM_DEEPSLATE_BLOCK, 87);
        assert_eq!(ITEM_DRIPSTONE_BLOCK, 88);
        assert_eq!(ITEM_GLOW_MUSHROOM_BLOCK, 89);
        assert_eq!(ITEM_FIRE_ARROW, 90);
        assert_eq!(ITEM_CRYSTAL_ARROW, 91);
        assert_eq!(max_durability_for(ItemRole::Bow), 120);
        assert_eq!(max_durability_for(ItemRole::Armor(ArmorSlot::Back, ArmorTier::Leather)), 160);
        assert_eq!(max_durability_for(ItemRole::Armor(ArmorSlot::Back, ArmorTier::Crystal)), 420);
        assert_eq!(max_durability_for(ItemRole::Armor(ArmorSlot::Head, ArmorTier::Leather)), 110);
        assert_eq!(max_durability_for(ItemRole::Armor(ArmorSlot::Chest, ArmorTier::Iron)), 260);
        assert_eq!(max_durability_for(ItemRole::Armor(ArmorSlot::Boots, ArmorTier::Crystal)), 460);
        assert_eq!(armor_info_for_item(ITEM_LEATHER_VEST), Some((ArmorSlot::Chest, ArmorTier::Leather)));
        assert_eq!(armor_info_for_item(ITEM_CRYSTAL_BOOTS), Some((ArmorSlot::Boots, ArmorTier::Crystal)));
        assert_eq!(armor_info_for_item(ITEM_SHIELD), None);
        assert_eq!(ITEM_COPPER_ORE, 49);
        assert_eq!(ITEM_COPPER_SWORD, 54);
        assert_eq!(ITEM_GOLD_ORE, 55);
        assert_eq!(ITEM_GOLD_SWORD, 60);
        assert_eq!(ITEM_CRYSTAL_SHARD, 61);
        assert_eq!(ITEM_CRYSTAL_SWORD, 65);
        assert_eq!(max_durability_for(ItemRole::CopperPickaxe), 150);
        assert_eq!(max_durability_for(ItemRole::GoldPickaxe), 160);
        assert_eq!(max_durability_for(ItemRole::CrystalPickaxe), 420);
        assert_eq!(CATALOG_ITEMS[ITEM_COPPER_ORE].name, "BAKIR CEVHERI");
        assert_eq!(CATALOG_ITEMS[ITEM_GOLD_ORE].name, "ALTIN CEVHERI");
        assert_eq!(CATALOG_ITEMS[ITEM_CRYSTAL_SHARD].name, "DERIN KRISTAL");
        assert_eq!(CATALOG_ITEMS[ITEM_CRYSTAL_SWORD].role, ItemRole::CrystalSword);
        assert_eq!(max_durability_for(ItemRole::Shield), 120);
        assert_eq!(CATALOG_ITEMS[ITEM_CHEST].name, "SANDIK");
        assert_eq!(CATALOG_ITEMS[ITEM_WORKBENCH].name, "CALISMA MASASI");
        assert_eq!(CATALOG_ITEMS[ITEM_BANDAGE].name, "BANDAJ");
        assert_eq!(CATALOG_ITEMS[ITEM_LEATHER_VEST].name, "DERI YELEK");
        assert_eq!(CATALOG_ITEMS[ITEM_BANDAGE].role, ItemRole::Bandage);
        assert_eq!(CATALOG_ITEMS[ITEM_LEATHER_VEST].role, ItemRole::LeatherVest);
        for id in [ITEM_CHEST, ITEM_WORKBENCH, ITEM_BANDAGE, ITEM_LEATHER_VEST] {
            assert_eq!(max_durability_for(CATALOG_ITEMS[id].role), 0);
        }
    }

    #[test]
    fn test_draw_item_icon_all_items_and_bounds_safe() {
        let mut canvas = DebugHudCanvas::new();
        for (i, entry) in CATALOG_ITEMS.iter().enumerate() {
            let x = (i % 12) * 32;
            let y = (i / 12) * 32;
            draw_item_icon(&mut canvas, x, y, 24, entry);
            // Küçük boyut ve out-of-range fallback güvenli olmalı
            draw_item_icon(&mut canvas, 0, 0, 2, entry);
        }
        let fallback = &CATALOG_ITEMS[48usize.min(CATALOG_ITEMS.len() - 1)];
        draw_item_icon(&mut canvas, 10, 10, 20, fallback);
    }
}

