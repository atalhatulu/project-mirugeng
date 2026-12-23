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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogKind {
    DestroyPhysics,
    Block(u8),
    LightOrb,
    MirrorBlock,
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
    ConsumableFood,
    WaterBucket,
    Bow,
    Bandage,
    LeatherVest,
}

/// Alet/eşya rolüne göre maksimum dayanıklılık (`0`: aşınmaz).
pub const fn max_durability_for(role: ItemRole) -> u16 {
    match role {
        ItemRole::WoodAxe | ItemRole::WoodPickaxe | ItemRole::WoodShovel | ItemRole::WoodSword => 40,
        ItemRole::StoneAxe
        | ItemRole::StonePickaxe
        | ItemRole::StoneShovel
        | ItemRole::StoneSword
        | ItemRole::Bow => 96,
        ItemRole::IronAxe
        | ItemRole::IronPickaxe
        | ItemRole::IronShovel
        | ItemRole::IronSword => 220,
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

pub const CATALOG_ITEMS: [CatalogEntry; 48] = [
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
];

/// 22×22 veya 28×28 küçük piksel-sanat eşya ikonu (blok, parlayan küre, ayna, araç veya meyve).
pub(crate) fn draw_item_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, size: usize, entry: &CatalogEntry) {
    match entry.role {
        ItemRole::WoodAxe | ItemRole::StoneAxe | ItemRole::IronAxe => {
            let is_wood = entry.role == ItemRole::WoodAxe;
            let is_iron = entry.role == ItemRole::IronAxe;
            let head_col = if is_wood {
                HUD_ICON_WOOD
            } else if is_iron {
                HUD_ICON_STEEL
            } else {
                HUD_ICON_STONE
            };
            let dark_col = if is_wood {
                HUD_ICON_BARK
            } else if is_iron {
                HUD_ICON_BASALT
            } else {
                HUD_ICON_STONE_DARK
            };
            let edge_col = if is_wood { HUD_ICON_YELLOW } else { HUD_WHITE };
            // Dikey voksel balta ikonu: ahşap sap + koyu deri sargı + X-ip + sol kavisli bıçak + sağ arka çekiç
            let cx = x + (size * 56 / 100);
            let sw = (size / 7).max(2);
            // Ahşap sap
            canvas.fill_rect(cx, y + 3, sw, size.saturating_sub(5), HUD_ICON_WOOD);
            // Koyu kahverengi deri sargı şeritleri (sapın orta-altı)
            let g1 = y + (size * 52 / 100);
            let g2 = y + (size * 68 / 100);
            canvas.fill_rect(cx, g1, sw, 2, HUD_ICON_BARK);
            canvas.fill_rect(cx, g2, sw, 2, HUD_ICON_BARK);
            // Sol tarafta kavisli bıçak (keskin parlak dış ağız)
            let bw = (size * 30 / 100).max(5);
            let bh = (size * 38 / 100).max(7);
            let bx = cx.saturating_sub(bw);
            let by = y + 3;
            canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(1), bh.saturating_sub(2), head_col);
            canvas.fill_rect(bx, by + 2, 2, bh.saturating_sub(4), edge_col);
            canvas.fill_rect(bx + bw.saturating_sub(2), by + 2, 2, bh.saturating_sub(4), dark_col);
            // Sağ tarafta küçük arka çekiç ucu
            canvas.fill_rect(cx + sw, by + 3, (bw / 2).max(2), (bh / 2).max(3), dark_col);
            // Üstte bej/altın X-ip bağlama sargısı
            canvas.fill_rect(cx.saturating_sub(1), by + 2, sw + 2, 2, HUD_GOLD);
            canvas.fill_rect(cx, by + 4, sw, 2, HUD_ICON_SAND);
            return;
        }
        ItemRole::WoodPickaxe | ItemRole::StonePickaxe | ItemRole::IronPickaxe => {
            let is_wood = entry.role == ItemRole::WoodPickaxe;
            let is_iron = entry.role == ItemRole::IronPickaxe;
            let head_col = if is_wood {
                HUD_ICON_WOOD
            } else if is_iron {
                HUD_ICON_STEEL
            } else {
                HUD_ICON_STONE
            };
            let dark_col = if is_wood {
                HUD_ICON_BARK
            } else if is_iron {
                HUD_ICON_BASALT
            } else {
                HUD_ICON_STONE_DARK
            };
            let edge_col = if is_wood { HUD_ICON_YELLOW } else { HUD_WHITE };
            // 2. görsel: dikey sap + koyu deri kavrama + bej X-ip + iki yana kavisli taş/ahşap kazma kolları
            let cx = x + size / 2 - 1;
            let sw = (size / 8).max(2);
            canvas.fill_rect(cx, y + 3, sw, size.saturating_sub(5), HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + (size * 58 / 100), sw, 3, HUD_ICON_BARK);
            canvas.fill_rect(cx, y + (size * 76 / 100), sw, 2, HUD_ICON_BARK);
            // Kavisli çift uçlu kazma kolu
            let top_y = y + 4;
            canvas.fill_rect(x + 4, top_y, size.saturating_sub(8), 3, head_col);
            canvas.fill_rect(x + 2, top_y + 2, 3, 3, dark_col);
            canvas.fill_rect(x + size.saturating_sub(5), top_y + 2, 3, 3, dark_col);
            canvas.fill_rect(x + 5, top_y, size.saturating_sub(10), 1, edge_col);
            // X-ip bağlama
            canvas.fill_rect(cx.saturating_sub(1), top_y, sw + 2, 3, HUD_GOLD);
            return;
        }
        ItemRole::WoodShovel | ItemRole::StoneShovel | ItemRole::IronShovel => {
            let is_wood = entry.role == ItemRole::WoodShovel;
            let is_iron = entry.role == ItemRole::IronShovel;
            let head_col = if is_wood {
                HUD_ICON_WOOD
            } else if is_iron {
                HUD_ICON_STEEL
            } else {
                HUD_ICON_STONE
            };
            let dark_col = if is_wood {
                HUD_ICON_BARK
            } else if is_iron {
                HUD_ICON_BASALT
            } else {
                HUD_ICON_STONE_DARK
            };
            let edge_col = if is_wood { HUD_ICON_YELLOW } else { HUD_WHITE };
            // 2. görsel: üstte T-sap + koyu deri sargı + altta sivri uçlu geniş kürek kepçesi
            let cx = x + size / 2 - 1;
            let sw = (size / 8).max(2);
            // Üst T-kabza
            canvas.fill_rect(cx.saturating_sub(3), y + 2, sw + 6, 3, HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + 4, sw, (size * 48 / 100).max(6), HUD_ICON_WOOD);
            canvas.fill_rect(cx, y + (size * 28 / 100), sw, 3, HUD_ICON_BARK);
            // Kepçe + X-ip sargısı
            let kw = (size * 42 / 100).max(8);
            let kh = (size * 40 / 100).max(8);
            let kx = x + (size - kw) / 2;
            let ky = y + size.saturating_sub(kh + 2);
            canvas.fill_rect(kx, ky, kw, kh.saturating_sub(2), head_col);
            canvas.fill_rect(kx + 2, ky + kh.saturating_sub(2), kw.saturating_sub(4), 2, edge_col);
            canvas.draw_rect_border(kx, ky, kw, kh.saturating_sub(1), 1, dark_col);
            canvas.fill_rect(cx.saturating_sub(1), ky.saturating_sub(1), sw + 2, 2, HUD_GOLD);
            return;
        }
        ItemRole::WoodSword | ItemRole::StoneSword | ItemRole::IronSword => {
            let is_wood = entry.role == ItemRole::WoodSword;
            let is_iron = entry.role == ItemRole::IronSword;
            let blade_col = if is_wood {
                HUD_ICON_WOOD
            } else if is_iron {
                HUD_ICON_STEEL
            } else {
                HUD_ICON_STONE
            };
            let dark_col = if is_wood {
                HUD_ICON_BARK
            } else if is_iron {
                HUD_ICON_BASALT
            } else {
                HUD_ICON_STONE_DARK
            };
            let edge_col = if is_wood { HUD_ICON_YELLOW } else { HUD_WHITE };
            // 2. görsel: dikey kılıç — üstte uzun sivri namlu + taş uçlu siperlik & X-ip + deri kabza + taş topuz
            let cx = x + size / 2 - 2;
            let bw = 4usize;
            let guard_y = y + (size * 64 / 100);
            // Uzun namlu
            canvas.fill_rect(cx, y + 3, bw, guard_y.saturating_sub(y + 3), blade_col);
            canvas.fill_rect(cx + 1, y + 2, 2, 2, edge_col);
            canvas.fill_rect(cx, y + 4, 1, guard_y.saturating_sub(y + 5), edge_col);
            canvas.fill_rect(cx + bw - 1, y + 4, 1, guard_y.saturating_sub(y + 5), dark_col);
            // Siperlik (crossguard) + ortada X-ip
            canvas.fill_rect(cx.saturating_sub(4), guard_y, bw + 8, 3, dark_col);
            canvas.fill_rect(cx.saturating_sub(2), guard_y, bw + 4, 3, HUD_ICON_WOOD);
            canvas.fill_rect(cx, guard_y, bw, 3, HUD_GOLD);
            // Deri kabza + alt taş topuz
            canvas.fill_rect(cx + 1, guard_y + 3, 2, size.saturating_sub((guard_y - y) + 6).max(3), HUD_ICON_BARK);
            canvas.fill_rect(cx, y + size - 4, bw, 2, blade_col);
            return;
        }
        ItemRole::ConsumableFood => {
            // Orman meyvesi salkımı: üstte yeşil yaprak + 3 kırmızı meyve + beyaz parlama
            let mid = size / 2;
            canvas.fill_rect(x + mid - 4, y + 3, 8, 3, HUD_GREEN);
            canvas.fill_rect(x + mid - 1, y + 2, 2, 3, HUD_ICON_GRASS);
            let r = (size as f32 * 0.22).max(3.0);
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
            // Metalik kova gövdesi + parlak cyan su yüzeyi + beyaz parlama
            let bx = x + 3;
            let by = y + (size * 34 / 100);
            let bw = size.saturating_sub(6);
            let bh = size.saturating_sub((size * 34 / 100) + 2);
            // Üst taşıma sapı (kulp)
            canvas.draw_rect_border(bx + 2, y + 2, bw.saturating_sub(4), (size * 30 / 100).max(4), 1, HUD_ICON_STEEL);
            // Kova gövdesi
            canvas.fill_rect(bx, by, bw, bh, HUD_ICON_STEEL);
            canvas.fill_rect(bx + 2, by + bh.saturating_sub(2), bw.saturating_sub(4), 2, HUD_ICON_STONE_DARK);
            canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_ICON_STONE_DARK);
            // İçindeki parlak cyan su + beyaz kenar parlaması
            let water_h = (bh * 45 / 100).max(3);
            canvas.fill_rect(bx + 2, by + 1, bw.saturating_sub(4), water_h, HUD_CYAN);
            canvas.fill_rect(bx + 3, by + 1, bw.saturating_sub(6), 1, HUD_WHITE);
            return;
        }
        ItemRole::Bow => {
            let mid_y = y + size / 2;
            let bow_x = x + size * 36 / 100;
            // Ahşap yay gövdesi (kavis)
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
            return;
        }
        ItemRole::Bandage => {
            // Rulo beyaz gazlı bez bandaj + kırmızı ilk yardım artısı
            let pad = 3;
            let bw = size.saturating_sub(pad * 2);
            let bh = (size * 64 / 100).max(8);
            let bx = x + pad;
            let by = y + (size - bh) / 2;
            canvas.fill_rect(bx, by, bw, bh, HUD_WHITE);
            canvas.fill_rect(bx, by + bh.saturating_sub(3), bw, 3, HUD_ICON_SNOW);
            canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_ICON_STONE);
            // Sağ kenar rulo kat çizgisi
            canvas.fill_rect(bx + bw.saturating_sub(4), by + 1, 1, bh.saturating_sub(2), HUD_ICON_STONE);
            // Merkezde kırmızı haç
            let mid_x = bx + bw / 2 - 2;
            let mid_y = by + bh / 2;
            let arm = (bh / 3).max(2);
            canvas.fill_rect(mid_x, mid_y.saturating_sub(1), 4, 2, HUD_RED);
            canvas.fill_rect(mid_x + 1, mid_y.saturating_sub(arm / 2 + 1), 2, arm + 2, HUD_RED);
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
            // Omuz askıları
            canvas.fill_rect(vx, vy, shoulder_w, 4, HUD_ICON_BARK);
            canvas.fill_rect(vx + vw - shoulder_w, vy, shoulder_w, 4, HUD_ICON_BARK);
            // Gövde
            let body_y = vy + 4;
            let body_h = vh.saturating_sub(4);
            canvas.fill_rect(vx + 1, body_y, vw.saturating_sub(2), body_h, HUD_ICON_BARK);
            canvas.fill_rect(vx + 3, body_y + 1, vw.saturating_sub(6), body_h.saturating_sub(3), HUD_ICON_WOOD);
            // Yaka altı açık bej deri astar / dikişler
            canvas.fill_rect(vx + shoulder_w, body_y, neck_w, 2, HUD_ICON_SAND);
            let mid_x = x + size / 2;
            canvas.fill_rect(mid_x.saturating_sub(1), body_y + 2, 2, body_h.saturating_sub(4), HUD_ICON_BARK);
            // Alt kemer ve altın toka
            let belt_y = vy + vh.saturating_sub(5);
            canvas.fill_rect(vx + 1, belt_y, vw.saturating_sub(2), 2, HUD_ICON_STONE_DARK);
            canvas.fill_rect(mid_x.saturating_sub(2), belt_y, 4, 2, HUD_GOLD);
            canvas.draw_rect_border(vx + 1, body_y, vw.saturating_sub(2), body_h, 1, HUD_INPUT_BG);
            return;
        }
        ItemRole::Standard => {
            if entry.name == "SANDIK" {
                let pad = 2;
                let bw = size.saturating_sub(pad * 2);
                let bh = (size * 76 / 100).max(10);
                let bx = x + pad;
                let by = y + (size - bh) / 2;
                canvas.fill_rect(bx, by, bw, bh, HUD_ICON_WOOD);
                // Kapak üst vurgusu
                canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(2), 2, HUD_ICON_SAND);
                // Yan çerçeveler ve kapak ayırıcı koyu çizgi
                canvas.fill_rect(bx, by, 2, bh, HUD_ICON_BARK);
                canvas.fill_rect(bx + bw.saturating_sub(2), by, 2, bh, HUD_ICON_BARK);
                let seam_y = by + bh * 40 / 100;
                canvas.fill_rect(bx, seam_y, bw, 2, HUD_ICON_BARK);
                canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
                // Altın kilit tokası
                let lx = bx + bw / 2 - 2;
                canvas.fill_rect(lx, seam_y.saturating_sub(1), 4, 5, HUD_GOLD);
                canvas.fill_rect(lx + 1, seam_y + 1, 2, 2, HUD_ICON_YELLOW);
                return;
            }
            if entry.name == "CALISMA MASASI" {
                let pad = 2;
                let bw = size.saturating_sub(pad * 2);
                let bx = x + pad;
                let by = y + 3;
                let bh = size.saturating_sub(6);
                let top_h = (bh * 42 / 100).max(5);
                // Üst tabla
                canvas.fill_rect(bx, by, bw, top_h, HUD_ICON_WOOD);
                canvas.fill_rect(bx + 1, by + 1, bw.saturating_sub(2), 1, HUD_ICON_SAND);
                // Üstte 2x2 çizgi ızgarası
                let gx = bx + bw / 4;
                let gy = by + 2;
                canvas.set_pixel(gx, gy, HUD_ICON_BARK);
                canvas.set_pixel(gx + 3, gy, HUD_ICON_BARK);
                canvas.set_pixel(gx, gy + 2, HUD_ICON_BARK);
                canvas.set_pixel(gx + 3, gy + 2, HUD_ICON_BARK);
                // Ön gövde ve ayaklar
                let body_y = by + top_h;
                let body_h = bh.saturating_sub(top_h);
                canvas.fill_rect(bx + 1, body_y, bw.saturating_sub(2), body_h, HUD_ICON_BARK);
                canvas.fill_rect(bx + 3, body_y + 1, bw.saturating_sub(6), body_h.saturating_sub(3), HUD_ICON_WOOD);
                // Çekiç / testere detayı (çelik ucu)
                canvas.fill_rect(bx + 4, body_y + 2, 3, 4, HUD_ICON_STEEL);
                canvas.fill_rect(bx + bw.saturating_sub(7), body_y + 2, 2, 5, HUD_ICON_STONE_DARK);
                canvas.draw_rect_border(bx, by, bw, bh, 1, HUD_INPUT_BG);
                return;
            }
        }
    }
    match entry.kind {
        CatalogKind::LightOrb => {
            // Minecraft tarzı Meşale ikonu: dikey ahşap çubuk + üstte sıcak alev başı
            let cx = x + size / 2;
            let stick_w = (size / 5).max(3);
            let sx = cx.saturating_sub(stick_w / 2);
            let stick_top = y + (size * 42 / 100);
            let stick_h = (y + size - 2).saturating_sub(stick_top);
            // Ahşap gövde + kenar gölgesi
            canvas.fill_rect(sx, stick_top, stick_w, stick_h, HUD_ICON_WOOD);
            canvas.fill_rect(sx + stick_w - 1, stick_top, 1, stick_h, HUD_ICON_BARK);
            // Kömürleşmiş boyun
            canvas.fill_rect(sx, stick_top, stick_w, 2, HUD_ICON_BASALT);
            // Alev başı (turuncu dış + sarı orta + beyaz çekirdek)
            let fw = (stick_w + 4).min(size - 4);
            let fx = cx.saturating_sub(fw / 2);
            let fy = stick_top.saturating_sub(fw.min(stick_top - y));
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
            // Parlak ayna/krom blok: parlak çerçeve + çapraz ışık yansıma şeritleri
            canvas.fill_rect(x + 2, y + 2, size - 4, size - 4, HUD_ICON_CRYSTAL);
            canvas.draw_rect_border(x + 2, y + 2, size - 4, size - 4, 2, HUD_WHITE);
            for i in 4..(size - 4) {
                let px = x + i;
                let py = y + size - 1 - i;
                canvas.set_pixel(px, py, HUD_WHITE);
                if px + 1 < x + size - 3 {
                    canvas.set_pixel(px + 1, py, HUD_WHITE);
                }
                if i + 4 < size - 4 {
                    canvas.set_pixel(x + i + 4, y + size - 1 - i, HUD_ICON_SNOW);
                }
            }
        }
        CatalogKind::DestroyPhysics => {
            // Çelik kazma / Gravity Gun enerji ikonu
            let mid = size / 2;
            // Çapraz sap
            for i in 3..(size - 3) {
                let px = x + i;
                let py = y + size - 1 - i;
                canvas.fill_rect(px, py.saturating_sub(1), 2, 2, HUD_ICON_WOOD);
            }
            // Üst çelik baş + cyan enerji ucu
            canvas.fill_rect(x + 3, y + 3, size - 7, 4, HUD_ICON_STEEL);
            canvas.fill_rect(x + size - 7, y + 3, 4, size - 8, HUD_ICON_STEEL);
            canvas.fill_rect(x + mid - 2, y + mid - 2, 4, 4, HUD_CYAN);
        }
        CatalogKind::Block(mat) if mat == material::PRISM => {
            // Prizma blok için çok renkli kozmik kırılma / elmas ikonu (Ayna bloğundan net ayrım)
            let pad = 2;
            let s = size - pad * 2;
            canvas.fill_rect(x + pad, y + pad, s, s, HUD_CYAN);
            let band = (s / 3).max(3);
            canvas.fill_rect(x + pad, y + pad, s, band, HUD_GOLD);
            canvas.fill_rect(x + pad + band, y + pad + band, s - band, band, HUD_GREEN);
            canvas.fill_rect(x + pad + 2, y + pad + 2, (s / 2).max(3), 2, HUD_WHITE);
            canvas.draw_rect_border(x + pad, y + pad, s, s, 1, HUD_WHITE);
        }
        CatalogKind::Block(_) => {
            // Şık 3B gölgeli voksel blok ikonu (üst açık, orta ana renk, alt/sağ koyu gölge)
            let pad = 2;
            let s = size - pad * 2;
            canvas.fill_rect(x + pad, y + pad, s, s, entry.primary_col);
            // Üst kenar ışık vurgusu
            canvas.fill_rect(x + pad, y + pad, s, (s / 4).max(2), entry.primary_col);
            canvas.fill_rect(x + pad, y + pad, s, 2, HUD_WHITE);
            // Sağ ve alt gölge yüzü
            let sh = (s / 4).max(3);
            canvas.fill_rect(x + pad + s - sh, y + pad + 2, sh, s - 2, entry.accent_col);
            canvas.fill_rect(x + pad, y + pad + s - sh, s, sh, entry.accent_col);
            canvas.draw_rect_border(x + pad, y + pad, s, s, 1, HUD_INPUT_BG);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_faz1_catalog_entries_and_durability() {
        assert_eq!(CATALOG_ITEMS.len(), 48);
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
}

