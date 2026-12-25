//! 36 slotlu Envanter (9 hotbar + 27 çanta): yığın birleştirme, taşıma/bölme,
//! blok kırma ganimeti ve inşa malzeme tüketimi. `DebugHudCanvas` üzerine çizilir.

use mirugeng_render::hud::{
    DebugHudCanvas, HUD_BG, HUD_BORDER, HUD_BTN, HUD_BTN_HOVER, HUD_CYAN, HUD_GOLD, HUD_GREEN,
    HUD_HEIGHT, HUD_INPUT_BG, HUD_MUTED, HUD_RED, HUD_WHITE, HUD_WIDTH,
};
use mirugeng_voxel::material;

use crate::catalog::{
    armor_info_for_item, draw_item_icon, ArmorSlot, ArmorTier, CatalogCategory, CatalogKind,
    ItemRole, CATALOG_ITEMS,
};
use crate::ui_menu::{HUD_BADGE_GREEN, HUD_TAB_AMBER};

pub const INV_HOTBAR_SLOTS: usize = 9;
pub const INV_BACKPACK_SLOTS: usize = 27;
pub const INV_TOTAL_SLOTS: usize = INV_HOTBAR_SLOTS + INV_BACKPACK_SLOTS;
/// 1 eşya birimi = 0.50 m küp = 512 mikro-voksel (8×8×8 × 6.25 cm).
/// Böylece 0.50 m'lik bir inşa küpü tam 1 eşya eder; 1000 eşya = 125 m³ inşa hacmi.
pub const INV_VOXELS_PER_ITEM: u64 = 512;
/// 0.50 m kenarlı eşya biriminin oyun-ölçekli efektif hacmi (m³).
/// Fiziksel 0.125 m³ yerine 0.004 m³ (0.032×) kullanılır: 1 ahşap ~2.7 kg, 1 taş ~10 kg.
pub const INV_UNIT_VOLUME_M3: f32 = 0.004;
/// Envanter ve inspect UI'da fiziksel `mass_kg` değerini oyun-ölçekli KG'ye çeviren oran (`0.004 / 0.125`).
pub const GAME_DISPLAY_MASS_SCALE: f32 = INV_UNIT_VOLUME_M3 / 0.125;
/// Her envanter slotunun taşıyabileceği maksimum ağırlık (kg).
/// Lay of the Land tarzı yüksek blok stoğu: tek slotta 100.000 birim (~51.2M mikro-voksel) tutulabilir.
pub const INV_SLOT_CAPACITY_KG: f32 = 1_280_000.0;
/// Blok/eşya yığın alt ve üst sınırı.
pub const MIN_ITEM_STACK: u32 = 100;
pub const MAX_ITEM_STACK: u32 = 100_000;
/// Bandaj (`ITEM_BANDAGE`) kullaniminda yenilenen can miktari.
pub const BANDAGE_HEAL_HP: f32 = 25.0;
/// Deri yelek (`ITEM_LEATHER_VEST`) takiliyken alinan hasar azaltma orani (`%30`).
pub const LEATHER_VEST_DAMAGE_REDUCTION: f32 = 0.30;
/// Deri yelek (`ITEM_LEATHER_VEST`) takiliyken tasima kapasitesi carpani (`%140`).
#[allow(dead_code)]
pub const LEATHER_VEST_CARRY_BONUS: f32 = 1.40;

pub fn is_bandage_item(item: usize) -> bool {
    item == crate::catalog::ITEM_BANDAGE
}

#[allow(dead_code)]
pub fn is_leather_vest_item(item: usize) -> bool {
    item == crate::catalog::ITEM_LEATHER_VEST
}

pub const ARMOR_SLOTS: usize = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ArmorStats {
    pub damage_reduction: f32,
    pub carry_bonus_mult: f32,
    pub cold_insulation_c: i32,
    pub speed_bonus_mult: f32,
}

pub fn inventory_has_item(inv: &InventoryState, item: usize) -> bool {
    inv.count_item(item) > 0
}

#[allow(dead_code)]
pub fn damage_reduction_ratio(vest_equipped: bool) -> f32 {
    if vest_equipped {
        LEATHER_VEST_DAMAGE_REDUCTION
    } else {
        0.0
    }
}

/// Eşya mikro-voksel tabanlı inşa bloğu mu (hotbar'da ham voksel `12.2K` formatında gösterilir)?
pub fn is_voxel_block_item(item_idx: usize) -> bool {
    if let Some(entry) = CATALOG_ITEMS.get(item_idx) {
        if matches!(entry.role, ItemRole::Armor(_, _) | ItemRole::LeatherVest) {
            return false;
        }
    }
    if matches!(
        item_idx,
        crate::catalog::ITEM_CAMPFIRE
            | crate::catalog::ITEM_BED
            | crate::catalog::ITEM_DOOR
            | crate::catalog::ITEM_FURNACE
            | crate::catalog::ITEM_CHEST
            | crate::catalog::ITEM_WORKBENCH
            | crate::catalog::ITEM_BANDAGE
            | crate::catalog::ITEM_LEATHER_VEST
            | crate::catalog::ITEM_SHIELD
    ) {
        return false;
    }
    let Some(entry) = CATALOG_ITEMS.get(item_idx) else {
        return false;
    };
    if !matches!(entry.role, ItemRole::Standard) {
        return false;
    }
    !matches!(
        entry.kind,
        CatalogKind::DestroyPhysics | CatalogKind::LightOrb
    )
}

/// Lay of the Land tarzı kompakt miktar biçimlendirici (`512`, `12.2K`, `14K`, `1.5M`).
pub fn format_compact_count(n: u64) -> String {
    if n < 1_000 {
        format!("{n}")
    } else if n < 1_000_000 {
        let tenths = (n * 10 + 500) / 1_000;
        let whole = tenths / 10;
        let frac = tenths % 10;
        if frac == 0 || whole >= 100 {
            format!("{whole}K")
        } else {
            format!("{whole}.{frac}K")
        }
    } else {
        let tenths = (n * 10 + 500_000) / 1_000_000;
        let whole = tenths / 10;
        let frac = tenths % 10;
        if frac == 0 || whole >= 100 {
            format!("{whole}M")
        } else {
            format!("{whole}.{frac}M")
        }
    }
}

/// Slot rozet metni: bloklarda ve yiyeceklerde birleşik adet (`1`, `12`, `1.2K`), aletlerde boş.
pub fn format_stack_badge(st: ItemStack, _extra_voxels: u64) -> String {
    if is_voxel_block_item(st.item) {
        format_compact_count(st.count as u64)
    } else if max_stack_for(st.item) <= 1 {
        String::new()
    } else {
        format!("{}", st.count)
    }
}

const SLOT_SIZE: usize = 46;
const SLOT_GAP: usize = 5;
const SLOT_STRIDE: usize = SLOT_SIZE + SLOT_GAP;
const GRID_X: usize = (HUD_WIDTH - (9 * SLOT_SIZE + 8 * SLOT_GAP)) / 2;
const BACKPACK_Y: usize = 104;
const HOTBAR_Y: usize = 290;
const TAB_Y: usize = 56;
const TAB_H: usize = 24;
const TAB_ENVANTER_X: usize = 29;
const TAB_CRAFT_X: usize = 261;
const TAB_W: usize = 222;
#[allow(dead_code)]
pub(crate) const CRAFT_COLS: usize = 1;
#[allow(dead_code)]
pub(crate) const CRAFT_COL_GAP: usize = 0;
pub(crate) const CRAFT_X: usize = 24;
pub(crate) const CRAFT_FILTER_Y: usize = 86;
pub(crate) const CRAFT_FILTER_H: usize = 18;
pub(crate) const CRAFT_Y: usize = 110;
pub(crate) const CRAFT_W: usize = 210;
pub(crate) const CRAFT_H: usize = 32;
pub(crate) const CRAFT_ROW_GAP: usize = 3;
#[allow(dead_code)]
pub(crate) const CRAFT_STRIDE_X: usize = CRAFT_W + CRAFT_COL_GAP;
pub(crate) const CRAFT_STRIDE_Y: usize = CRAFT_H + CRAFT_ROW_GAP;
pub(crate) const CRAFT_VISIBLE_ROWS: usize = 8;
pub(crate) const CRAFT_PANEL_X: usize = 244;
pub(crate) const CRAFT_PANEL_W: usize = 244;
pub(crate) const CRAFT_PANEL_Y: usize = 110;
pub(crate) const CRAFT_PANEL_H: usize = 282;
pub(crate) const CRAFT_DETAIL_Y: usize = 400;
pub(crate) const CRAFT_DETAIL_H: usize = 64;

pub(crate) const CREATIVE_SEARCH_X: usize = 24;
pub(crate) const CREATIVE_SEARCH_Y: usize = 88;
pub(crate) const CREATIVE_SEARCH_W: usize = 218;
pub(crate) const CREATIVE_SEARCH_H: usize = 22;
pub(crate) const CREATIVE_CLEAR_X: usize = 222;
pub(crate) const CREATIVE_CLEAR_W: usize = 18;
pub(crate) const CREATIVE_GRID_Y: usize = 122;
pub(crate) const CREATIVE_ROWS: usize = 5;
pub(crate) const CREATIVE_COLS: usize = 9;
pub(crate) const CREATIVE_PER_PAGE: usize = CREATIVE_ROWS * CREATIVE_COLS;

pub(crate) fn craft_filter_rect(idx: usize) -> (usize, usize, usize, usize) {
    let total_w = 464usize;
    let gap = 6usize;
    let w = (total_w - gap * 3) / 4;
    let x = CRAFT_X + idx * (w + gap);
    (x, CRAFT_FILTER_Y, w, CRAFT_FILTER_H)
}

pub(crate) const fn craft_action_btn_rect(is_max: bool) -> (usize, usize, usize, usize) {
    let y = CRAFT_PANEL_Y + 232;
    let h = 32;
    if is_max {
        (CRAFT_PANEL_X + 126, y, 108, h)
    } else {
        (CRAFT_PANEL_X + 10, y, 108, h)
    }
}

pub(crate) const fn craft_scroll_btn_rect(down: bool) -> (usize, usize, usize, usize) {
    let w = 28usize;
    let h = 14usize;
    let y = CRAFT_DETAIL_Y - 10;
    if down {
        (CRAFT_X + CRAFT_W - w, y - 2, w, h)
    } else {
        (CRAFT_X + CRAFT_W - w * 2 - 4, y - 2, w, h)
    }
}

pub(crate) const fn creative_amount_pill_rect(idx: usize) -> (usize, usize, usize, usize) {
    // 0: "1", 1: "16", 2: "64", 3: "MAX", 4: "-", 5: "+"
    let y = CREATIVE_SEARCH_Y;
    let h = CREATIVE_SEARCH_H;
    match idx {
        0 => (248, y, 28, h),
        1 => (279, y, 32, h),
        2 => (314, y, 32, h),
        3 => (349, y, 42, h),
        4 => (395, y, 22, h),
        _ => (466, y, 22, h),
    }
}

pub(crate) fn creative_filtered_items(query: &str) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (0..CATALOG_ITEMS.len()).collect();
    }
    CATALOG_ITEMS
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let hit = e.name.to_ascii_lowercase().contains(&q)
                || e.short.to_ascii_lowercase().contains(&q)
                || e.subtitle.to_ascii_lowercase().contains(&q);
            hit.then_some(i)
        })
        .collect()
}

pub(crate) fn filtered_recipe_indices(filter: u8) -> Vec<usize> {
    crate::crafting::RECIPES
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let matches = match filter {
                0 => true,
                1 => r.category == crate::crafting::RecipeCategory::Tools,
                2 => r.category == crate::crafting::RecipeCategory::Survival,
                _ => r.category == crate::crafting::RecipeCategory::Building,
            };
            matches.then_some(i)
        })
        .collect()
}

pub(crate) fn filtered_recipe_indices_for_mode(
    inv: &InventoryState,
    filter: u8,
    is_creative: bool,
) -> Vec<usize> {
    filtered_recipe_indices(filter)
        .into_iter()
        .filter(|&i| is_creative || crate::crafting::is_recipe_discovered(inv, i))
        .collect()
}

/// Tek kaynak: hem çizim (`draw_craft_tab`) hem tıklama/hover (`craft_recipe_hit_test`)
/// için görünür tarif satırı dikdörtgeni `(x, y, w, h)`.
pub(crate) const fn craft_card_rect(ri: usize) -> (usize, usize, usize, usize) {
    let x = CRAFT_X;
    let y = CRAFT_Y + ri * CRAFT_STRIDE_Y;
    (x, y, CRAFT_W, CRAFT_H)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemStack {
    pub item: usize,
    pub count: u32,
    pub durability: u16,
}

impl ItemStack {
    pub fn new(item: usize, count: u32) -> Self {
        let item = item.min(CATALOG_ITEMS.len() - 1);
        let durability = crate::catalog::max_durability_for(CATALOG_ITEMS[item].role);
        Self {
            item,
            count: count.min(max_stack_for(item)).max(1),
            durability,
        }
    }
}

/// Tek eşya biriminin kg ağırlığı: bloklarda malzeme yoğunluğu × oyun-ölçekli hacim (`INV_UNIT_VOLUME_M3`).
pub fn unit_mass_kg(item_idx: usize) -> f32 {
    let Some(entry) = CATALOG_ITEMS.get(item_idx) else {
        return 25.0;
    };
    match entry.role {
        ItemRole::WoodAxe | ItemRole::WoodPickaxe | ItemRole::WoodShovel | ItemRole::WoodSword => {
            return 1.8
        }
        ItemRole::StoneAxe
        | ItemRole::StonePickaxe
        | ItemRole::StoneShovel
        | ItemRole::StoneSword
        | ItemRole::IronAxe
        | ItemRole::IronPickaxe
        | ItemRole::IronShovel
        | ItemRole::IronSword
        | ItemRole::CopperAxe
        | ItemRole::CopperPickaxe
        | ItemRole::CopperShovel
        | ItemRole::CopperSword
        | ItemRole::GoldAxe
        | ItemRole::GoldPickaxe
        | ItemRole::GoldShovel
        | ItemRole::GoldSword
        | ItemRole::CrystalAxe
        | ItemRole::CrystalPickaxe
        | ItemRole::CrystalShovel
        | ItemRole::CrystalSword => return 3.5,
        ItemRole::ConsumableFood => return 0.25,
        ItemRole::WaterBucket => return 4.0,
        ItemRole::Bow => return 2.2,
        ItemRole::Bandage => return 0.1,
        ItemRole::LeatherVest => return 1.8,
        ItemRole::Armor(_, ArmorTier::Leather) => return 1.8,
        ItemRole::Armor(_, ArmorTier::Copper | ArmorTier::Iron) => return 3.2,
        ItemRole::Armor(_, ArmorTier::Gold) => return 3.8,
        ItemRole::Armor(_, ArmorTier::Crystal) => return 2.8,
        ItemRole::Shield => return 2.4,
        ItemRole::Standard => {
            if item_idx == crate::catalog::ITEM_BED {
                return 12.0;
            }
            if item_idx == crate::catalog::ITEM_DOOR || item_idx == crate::catalog::ITEM_FURNACE {
                return 8.0;
            }
            if item_idx == crate::catalog::ITEM_CHEST {
                return 4.0;
            }
            if item_idx == crate::catalog::ITEM_WORKBENCH {
                return 3.5;
            }
            if matches!(
                item_idx,
                crate::catalog::ITEM_FIBER
                    | crate::catalog::ITEM_SEEDS
                    | crate::catalog::ITEM_PETAL
                    | crate::catalog::ITEM_STICK
                    | crate::catalog::ITEM_LEATHER
                    | crate::catalog::ITEM_WOOL
                    | crate::catalog::ITEM_ARROW
                    | crate::catalog::ITEM_FIRE_ARROW
                    | crate::catalog::ITEM_CRYSTAL_ARROW
            ) {
                return 0.2;
            }
        }
    }
    match entry.kind {
        CatalogKind::DestroyPhysics => 12.0,
        CatalogKind::LightOrb => 8.0,
        CatalogKind::MirrorBlock => 40.0,
        CatalogKind::Block(mat) if mat == material::PRISM => 30.0,
        CatalogKind::Block(mat) => {
            material::props(mat).density_kg_m3 * INV_UNIT_VOLUME_M3
        }
    }
}

/// Slot kapasitesi (kg) içine sığan maksimum eşya adedi; aletler istiflenmez, yiyecek 64 istiflenir.
pub fn max_stack_for(item_idx: usize) -> u32 {
    if let Some(entry) = CATALOG_ITEMS.get(item_idx) {
        match entry.role {
            ItemRole::ConsumableFood => return 64,
            ItemRole::Bandage => return 16,
            ItemRole::WoodAxe
            | ItemRole::WoodPickaxe
            | ItemRole::WoodShovel
            | ItemRole::WoodSword
            | ItemRole::StoneAxe
            | ItemRole::StonePickaxe
            | ItemRole::StoneShovel
            | ItemRole::StoneSword
            | ItemRole::IronAxe
            | ItemRole::IronPickaxe
            | ItemRole::IronShovel
            | ItemRole::IronSword
            | ItemRole::CopperAxe
            | ItemRole::CopperPickaxe
            | ItemRole::CopperShovel
            | ItemRole::CopperSword
            | ItemRole::GoldAxe
            | ItemRole::GoldPickaxe
            | ItemRole::GoldShovel
            | ItemRole::GoldSword
            | ItemRole::CrystalAxe
            | ItemRole::CrystalPickaxe
            | ItemRole::CrystalShovel
            | ItemRole::CrystalSword
            | ItemRole::WaterBucket
            | ItemRole::Bow
            | ItemRole::LeatherVest
            | ItemRole::Armor(_, _)
            | ItemRole::Shield => return 1,
            ItemRole::Standard => {
                if matches!(
                    item_idx,
                    crate::catalog::ITEM_IRON_INGOT
                        | crate::catalog::ITEM_COPPER_INGOT
                        | crate::catalog::ITEM_GOLD_INGOT
                        | crate::catalog::ITEM_CRYSTAL_SHARD
                )
                    || matches!(
                        item_idx,
                        crate::catalog::ITEM_FIBER
                            | crate::catalog::ITEM_SEEDS
                            | crate::catalog::ITEM_PETAL
                            | crate::catalog::ITEM_STICK
                            | crate::catalog::ITEM_LEATHER
                            | crate::catalog::ITEM_WOOL
                            | crate::catalog::ITEM_ARROW
                            | crate::catalog::ITEM_FIRE_ARROW
                            | crate::catalog::ITEM_CRYSTAL_ARROW
                    )
                {
                    return 64;
                }
                if matches!(
                    item_idx,
                    crate::catalog::ITEM_BED
                        | crate::catalog::ITEM_DOOR
                        | crate::catalog::ITEM_FURNACE
                        | crate::catalog::ITEM_CHEST
                        | crate::catalog::ITEM_WORKBENCH
                ) {
                    return 16;
                }
                if matches!(entry.kind, CatalogKind::DestroyPhysics) {
                    return 1;
                }
            }
        }
    }
    let mass = unit_mass_kg(item_idx).max(0.05);
    ((INV_SLOT_CAPACITY_KG / mass).floor() as u32).clamp(MIN_ITEM_STACK, MAX_ITEM_STACK)
}

/// Envanter eşyası için yere düşen fiziksel küp rengine karşılık gelen voksel malzemesi.
pub fn material_for_item(item_idx: usize) -> u8 {
    let Some(entry) = CATALOG_ITEMS.get(item_idx) else {
        return material::STONE;
    };
    match entry.role {
        ItemRole::WoodAxe | ItemRole::WoodPickaxe | ItemRole::WoodShovel | ItemRole::WoodSword => {
            return material::WOOD
        }
        ItemRole::StoneAxe
        | ItemRole::StonePickaxe
        | ItemRole::StoneShovel
        | ItemRole::StoneSword => {
            return material::STONE;
        }
        ItemRole::IronAxe
        | ItemRole::IronPickaxe
        | ItemRole::IronShovel
        | ItemRole::IronSword => {
            return material::IRON_ORE;
        }
        ItemRole::CopperAxe
        | ItemRole::CopperPickaxe
        | ItemRole::CopperShovel
        | ItemRole::CopperSword => {
            return material::COPPER_ORE;
        }
        ItemRole::GoldAxe
        | ItemRole::GoldPickaxe
        | ItemRole::GoldShovel
        | ItemRole::GoldSword => {
            return material::GOLD_ORE;
        }
        ItemRole::CrystalAxe
        | ItemRole::CrystalPickaxe
        | ItemRole::CrystalShovel
        | ItemRole::CrystalSword => {
            return material::CRYSTAL_ORE;
        }
        ItemRole::ConsumableFood => return material::RED_FLOWER,
        ItemRole::WaterBucket => return material::WATER,
        ItemRole::Bow => return material::WOOD,
        ItemRole::Bandage => return material::SNOW,
        ItemRole::LeatherVest | ItemRole::Shield => return material::WOOD,
        ItemRole::Armor(_, ArmorTier::Leather) => return material::WOOD,
        ItemRole::Armor(_, ArmorTier::Copper) => return material::COPPER_ORE,
        ItemRole::Armor(_, ArmorTier::Iron) => return material::IRON_ORE,
        ItemRole::Armor(_, ArmorTier::Gold) => return material::GOLD_ORE,
        ItemRole::Armor(_, ArmorTier::Crystal) => return material::CRYSTAL_ORE,
        ItemRole::Standard => {
            if matches!(
                item_idx,
                crate::catalog::ITEM_BED
                    | crate::catalog::ITEM_DOOR
                    | crate::catalog::ITEM_CHEST
                    | crate::catalog::ITEM_WORKBENCH
            ) {
                return material::WOOD;
            }
            if item_idx == crate::catalog::ITEM_FURNACE {
                return material::STONE;
            }
            if item_idx == crate::catalog::ITEM_FIRE_ARROW {
                return material::CAMPFIRE_EMBER;
            }
            if item_idx == crate::catalog::ITEM_CRYSTAL_ARROW {
                return material::CRYSTAL_ORE;
            }
        }
    }
    match entry.kind {
        CatalogKind::Block(mat) => mat,
        CatalogKind::LightOrb => material::CAMPFIRE_EMBER,
        CatalogKind::MirrorBlock => material::CRYSTAL,
        CatalogKind::DestroyPhysics => material::BASALT,
    }
}

pub fn slot_mass_kg(stack: ItemStack) -> f32 {
    unit_mass_kg(stack.item) * stack.count as f32
}

pub fn slot_fill_fraction(stack: ItemStack) -> f32 {
    (slot_mass_kg(stack) / INV_SLOT_CAPACITY_KG).clamp(0.0, 1.0)
}

/// Kırılan malzemeden envantere eklenecek eşya türü.
pub fn item_for_material(mat: u8) -> Option<usize> {
    let find_block = |m: u8| {
        CATALOG_ITEMS
            .iter()
            .position(|e| matches!(e.kind, CatalogKind::Block(bm) if bm == m))
    };
    match mat {
        material::AIR | material::WATER | material::MANTLE_CRUST => None,
        material::COAL_ORE => Some(crate::catalog::ITEM_COAL),
        material::IRON_ORE => Some(crate::catalog::ITEM_IRON_ORE),
        material::COPPER_ORE => Some(crate::catalog::ITEM_COPPER_ORE),
        material::GOLD_ORE => Some(crate::catalog::ITEM_GOLD_ORE),
        material::CRYSTAL_ORE => Some(crate::catalog::ITEM_CRYSTAL_SHARD),
        material::DEEPSLATE => Some(crate::catalog::ITEM_DEEPSLATE_BLOCK),
        material::DRIPSTONE => Some(crate::catalog::ITEM_DRIPSTONE_BLOCK),
        material::GLOW_MUSHROOM => Some(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK),
        material::RED_FLOWER | material::YELLOW_FLOWER | material::PURPLE_FLOWER => {
            Some(crate::catalog::ITEM_BERRY)
        }
        material::STONE | material::MOSS_STONE | material::WET_GRAVEL => find_block(material::STONE),
        material::WOOD
        | material::PINE_WOOD
        | material::BIRCH_WOOD
        | material::TREE_WILLOW_WOOD
        | material::TREE_OAK_BRANCH
        | material::TREE_PINE_BRANCH
        | material::TREE_BIRCH_BRANCH
        | material::TREE_WILLOW_BRANCH => find_block(material::WOOD),
        material::BASALT => find_block(material::BASALT),
        material::SAND | material::VOLCANIC_SAND => find_block(material::SAND),
        material::SNOW => find_block(material::SNOW),
        material::PACKED_ICE | material::ICE_CORE => find_block(material::PACKED_ICE),
        material::RED_SANDSTONE => find_block(material::RED_SANDSTONE),
        material::PRISM => find_block(material::PRISM),
        material::CRYSTAL => CATALOG_ITEMS
            .iter()
            .position(|e| matches!(e.kind, CatalogKind::MirrorBlock)),
        material::CAMPFIRE_EMBER => CATALOG_ITEMS
            .iter()
            .position(|e| matches!(e.kind, CatalogKind::LightOrb)),
        material::GRASS
        | material::MOSS_TURF
        | material::LIGHT_GRASS
        | material::SAVANNA_GRASS
        | material::TAIGA_GRASS
        | material::JUNGLE_GRASS => find_block(material::GRASS),
        material::DIRT
        | material::LEAVES
        | material::PINE_LEAVES
        | material::BIRCH_LEAVES
        | material::AUTUMN_LEAVES
        | material::CHERRY_LEAVES
        | material::REED_LILY
        | material::MUSHROOM_CAP
        | material::CACTUS
        | material::TUNDRA_GROUND
        | material::TREE_OAK_LEAF_A
        | material::TREE_OAK_LEAF_B
        | material::TREE_PINE_LEAF_A
        | material::TREE_PINE_LEAF_B
        | material::TREE_BIRCH_LEAF_A
        | material::TREE_BIRCH_LEAF_B
        | material::TREE_WILLOW_LEAF_A
        | material::TREE_WILLOW_LEAF_B => find_block(material::DIRT),
        _ => find_block(material::STONE),
    }
}

/// Voxel sayısını eşya birimine çevirir (kırma ganimeti ve inşa maliyeti aynı ölçek).
pub fn item_amount_for_voxels(voxels: usize) -> u32 {
    if voxels == 0 {
        0
    } else {
        ((voxels as u64).div_ceil(INV_VOXELS_PER_ITEM)).max(1) as u32
    }
}

#[derive(Clone)]
pub struct InventoryState {
    /// 0..9 hotbar, 9..36 çanta.
    pub slots: [Option<ItemStack>; INV_TOTAL_SLOTS],
    pub active_slot: usize,
    pub open: bool,
    /// 0 = ENVANTER, 1 = ATOLYE, 2 = KATALOG (Creative)
    pub ui_tab: u8,
    pub hover_slot: Option<usize>,
    pub craft_hover: Option<usize>,
    /// 0 = TUMU, 1 = ALET, 2 = HAYAT, 3 = INSA
    pub craft_filter: u8,
    /// Atölye sağ birleştirme panelinde seçili tarif indeksi (`RECIPES`).
    pub craft_selected: Option<usize>,
    /// Atölye sol tarif listesi kaydırma ofseti.
    pub craft_scroll: usize,
    /// Creative katalog arama sorgusu.
    pub creative_search: String,
    /// Creative katalog arama kutusu klavye odağında mı?
    pub creative_search_focused: bool,
    /// Creative katalogtan alınacak adet (`u32::MAX` = yığın/MAX).
    pub creative_grab_amount: u32,
    /// Creative katalog sayfa indeksi.
    pub creative_page: usize,
    /// Envanter açıkken imleçte taşınan yığın.
    pub cursor_stack: Option<ItemStack>,
    /// Eşya başına 512'ye tamamlanmayan artık voxel (0..511). İnşa harcaması ve kırma
    /// kazancı aynı havuzu kullandığı için koy-geri kır döngüsü birebir simetriktir.
    pub voxel_remainder: [u16; CATALOG_ITEMS.len()],
    /// Sol el (offhand) slotu.
    pub offhand: Option<ItemStack>,
    /// 4 zırh slotu: Baş, Gövde, Bacak, Bot.
    pub armor: [Option<ItemStack>; ARMOR_SLOTS],
    /// Keşfedilmiş eşya bitmask'ı (0..128 eşya ID'leri).
    pub discovered_items: u128,
}

impl Default for InventoryState {
    fn default() -> Self {
        Self::empty()
    }
}

impl InventoryState {
    pub fn new_survival() -> Self {
        Self::empty()
    }

    pub fn empty() -> Self {
        Self {
            slots: [None; INV_TOTAL_SLOTS],
            active_slot: 0,
            open: false,
            ui_tab: 0,
            hover_slot: None,
            craft_hover: None,
            craft_filter: 0,
            craft_selected: None,
            craft_scroll: 0,
            creative_search: String::new(),
            creative_search_focused: false,
            creative_grab_amount: 64,
            creative_page: 0,
            cursor_stack: None,
            voxel_remainder: [0; CATALOG_ITEMS.len()],
            offhand: None,
            armor: [None; ARMOR_SLOTS],
            discovered_items: 0,
        }
    }

    pub fn discover_item(&mut self, item: usize) {
        if item < 128 {
            self.discovered_items |= 1u128 << item;
        }
    }

    pub fn is_item_discovered(&self, item: usize) -> bool {
        if item < 128 {
            (self.discovered_items & (1u128 << item)) != 0
        } else {
            false
        }
    }

    pub fn repair_slot_item(&mut self, slot: usize, fraction: f32) -> bool {
        let Some(st) = self.slots.get_mut(slot).and_then(|s| s.as_mut()) else {
            return false;
        };
        let Some(entry) = CATALOG_ITEMS.get(st.item) else {
            return false;
        };
        let max_d = crate::catalog::max_durability_for(entry.role);
        if max_d == 0 || st.durability >= max_d {
            return false;
        }
        let restore = (max_d as f32 * fraction.clamp(0.05, 1.0)).round() as u16;
        st.durability = st.durability.saturating_add(restore).min(max_d);
        true
    }

    pub fn total_carry_kg(&self) -> f32 {
        self.slots.iter().flatten().map(|st| slot_mass_kg(*st)).sum()
    }

    pub fn carry_speed_penalty(&self, legacy_vest_equipped: bool) -> f32 {
        let total = self.total_carry_kg();
        let max_kg = crate::gameplay_hud::BASE_HUD_CARRY_KG
            * self.armor_stats(legacy_vest_equipped).carry_bonus_mult;
        if total <= max_kg {
            1.0
        } else {
            let t = ((total - max_kg) / (0.5 * max_kg)).clamp(0.0, 1.0);
            (1.0 - 0.22 * t).clamp(0.78, 1.0)
        }
    }

    pub fn armor_stats(&self, legacy_vest_equipped: bool) -> ArmorStats {
        let mut dr = 0.0f32;
        let mut carry_mult = 1.0f32;
        let mut warmth = 0i32;
        let mut speed_mult = 1.0f32;

        let slot_weight = |slot: ArmorSlot| match slot {
            ArmorSlot::Head => 0.22,
            ArmorSlot::Chest => 0.36,
            ArmorSlot::Legs => 0.26,
            ArmorSlot::Boots => 0.16,
            ArmorSlot::Back => 0.0,
        };
        let tier_full_dr = |tier: ArmorTier| match tier {
            ArmorTier::Leather => 0.36,
            ArmorTier::Copper => 0.48,
            ArmorTier::Iron => 0.60,
            ArmorTier::Gold => 0.64,
            ArmorTier::Crystal => 0.76,
        };

        let mut has_chest = false;
        let mut has_boots = false;
        for st in self.armor.iter().flatten() {
            if let Some((slot, tier)) = armor_info_for_item(st.item) {
                if slot == ArmorSlot::Back {
                    if tier == ArmorTier::Crystal {
                        warmth += 2;
                    }
                    continue;
                }
                dr += tier_full_dr(tier) * slot_weight(slot);
                warmth += match tier {
                    ArmorTier::Leather => 3,
                    ArmorTier::Crystal => 2,
                    ArmorTier::Copper | ArmorTier::Iron | ArmorTier::Gold => 1,
                };
                if slot == ArmorSlot::Chest {
                    has_chest = true;
                    if tier == ArmorTier::Leather {
                        carry_mult += 0.40;
                    }
                }
                if slot == ArmorSlot::Boots {
                    has_boots = true;
                    speed_mult += match tier {
                        ArmorTier::Leather => 0.05,
                        ArmorTier::Copper => 0.06,
                        ArmorTier::Iron => 0.07,
                        ArmorTier::Gold => 0.10,
                        ArmorTier::Crystal => 0.12,
                    };
                }
            }
        }
        if !has_chest && legacy_vest_equipped {
            dr += LEATHER_VEST_DAMAGE_REDUCTION;
            carry_mult += 0.40;
            warmth += 4;
        }
        if has_boots {
            carry_mult += 0.10;
        }
        ArmorStats {
            damage_reduction: dr.clamp(0.0, 0.78),
            carry_bonus_mult: carry_mult,
            cold_insulation_c: warmth,
            speed_bonus_mult: speed_mult,
        }
    }

    pub fn equip_armor_from_slot(&mut self, slot: usize) -> Option<(usize, ArmorSlot)> {
        let st = self.slots.get(slot).copied().flatten()?;
        let (armor_slot, _) = armor_info_for_item(st.item)?;
        let idx = armor_slot as usize;
        let prev = self.armor[idx];
        self.armor[idx] = Some(ItemStack { count: 1, ..st });
        self.slots[slot] = if st.count > 1 {
            Some(ItemStack {
                count: st.count - 1,
                ..st
            })
        } else {
            prev
        };
        Some((st.item, armor_slot))
    }

    pub fn equipped_glider_tier(&self) -> Option<ArmorTier> {
        let st = self.armor.get(ArmorSlot::Back as usize).copied().flatten()?;
        match armor_info_for_item(st.item) {
            Some((ArmorSlot::Back, tier)) => Some(tier),
            _ => None,
        }
    }

    pub fn wear_equipped_glider(&mut self, amount: u16) -> Option<usize> {
        if amount == 0 {
            return None;
        }
        let slot = self.armor.get_mut(ArmorSlot::Back as usize)?;
        let st = slot.as_mut()?;
        let max_d = crate::catalog::max_durability_for(
            CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)].role,
        );
        if max_d == 0 || st.durability == 0 {
            return None;
        }
        st.durability = st.durability.saturating_sub(amount);
        if st.durability == 0 {
            let broken = st.item;
            *slot = None;
            Some(broken)
        } else {
            None
        }
    }

    pub fn wear_equipped_armor(&mut self, amount: u16) -> Vec<usize> {
        let mut broken = Vec::new();
        if amount == 0 {
            return broken;
        }
        for (i, slot) in self.armor.iter_mut().enumerate() {
            if i == ArmorSlot::Back as usize {
                continue;
            }
            let Some(st) = slot.as_mut() else {
                continue;
            };
            let max_d = crate::catalog::max_durability_for(
                CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)].role,
            );
            if max_d == 0 || st.durability == 0 {
                continue;
            }
            st.durability = st.durability.saturating_sub(amount);
            if st.durability == 0 {
                broken.push(st.item);
                *slot = None;
            }
        }
        broken
    }

    pub fn offhand_stack(&self) -> Option<ItemStack> {
        self.offhand
    }

    /// Aktif hotbar slotu ile sol el (offhand) slotunu değiştirir.
    /// İki slottan en az biri doluysa `true` döner.
    pub fn swap_offhand(&mut self) -> bool {
        let idx = self.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let changed = self.slots[idx].is_some() || self.offhand.is_some();
        std::mem::swap(&mut self.slots[idx], &mut self.offhand);
        changed
    }

    /// Sol eldeki kalkanın dayanıklılığını 1 azaltır; kırıldıysa `true` döner.
    pub fn wear_offhand_shield(&mut self) -> bool {
        let Some(mut st) = self.offhand else {
            return false;
        };
        if st.item != crate::catalog::ITEM_SHIELD || st.durability == 0 {
            return false;
        }
        st.durability = st.durability.saturating_sub(1);
        if st.durability == 0 {
            self.offhand = None;
            true
        } else {
            self.offhand = Some(st);
            false
        }
    }

    pub fn push_creative_search_char(&mut self, ch: char) {
        if self.creative_search.chars().count() < 20 && (ch.is_ascii_alphanumeric() || ch == ' ') {
            self.creative_search.push(ch.to_ascii_uppercase());
            self.creative_page = 0;
        }
    }

    pub fn pop_creative_search_char(&mut self) {
        self.creative_search.pop();
        self.creative_page = 0;
    }

    pub fn clear_creative_search(&mut self) {
        self.creative_search.clear();
        self.creative_page = 0;
    }

    /// Creative modda verilen eşyadan `creative_grab_amount` kadar (veya `right_click` ise 1) miktar hesaplar.
    pub fn effective_creative_grab_count(&self, item_idx: usize, right_click: bool) -> u32 {
        let max_s = max_stack_for(item_idx).max(1);
        if right_click {
            1
        } else if self.creative_grab_amount == u32::MAX {
            max_s
        } else {
            self.creative_grab_amount.clamp(1, max_s)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn clear(&mut self) {
        self.slots.fill(None);
        self.voxel_remainder.fill(0);
        self.cursor_stack = None;
        self.offhand = None;
        self.armor.fill(None);
    }

    pub fn active_stack(&self) -> Option<ItemStack> {
        self.slots[self.active_slot.min(INV_HOTBAR_SLOTS - 1)]
    }

    pub fn count_item(&self, item_idx: usize) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|s| s.item == item_idx)
            .map(|s| s.count)
            .sum()
    }

    #[allow(dead_code)]
    pub fn effective_carry_limit_kg(&self, vest_equipped: bool) -> f32 {
        if vest_equipped {
            INV_SLOT_CAPACITY_KG * LEATHER_VEST_CARRY_BONUS
        } else {
            INV_SLOT_CAPACITY_KG
        }
    }

    /// Bu eşyadan envantere daha kaç adet sığabileceğini döndürür.
    pub fn room_for_item(&self, item_idx: usize) -> u32 {
        if item_idx >= CATALOG_ITEMS.len() {
            return 0;
        }
        let max_stack = max_stack_for(item_idx);
        let mut room: u64 = 0;
        for slot in &self.slots {
            match slot {
                Some(st) if st.item == item_idx => {
                    room += max_stack.saturating_sub(st.count) as u64;
                }
                None => room += max_stack as u64,
                _ => {}
            }
        }
        room.min(u32::MAX as u64) as u32
    }

    /// Yığını mevcut yığınlara ekler, taşan kısmı boş slotlara koyar; sığmayan miktarı döndürür.
    pub fn add_item(&mut self, item_idx: usize, mut count: u32) -> u32 {
        if count == 0 || item_idx >= CATALOG_ITEMS.len() {
            return count;
        }
        let initial = count;
        let max_stack = max_stack_for(item_idx);
        for slot in self.slots.iter_mut() {
            let Some(st) = slot else { continue };
            if st.item == item_idx && st.count < max_stack {
                let room = max_stack - st.count;
                let put = room.min(count);
                st.count += put;
                count -= put;
                if count == 0 {
                    self.discover_item(item_idx);
                    return 0;
                }
            }
        }
        for slot in self.slots.iter_mut() {
            if slot.is_none() && count > 0 {
                let put = max_stack.min(count);
                *slot = Some(ItemStack {
                    item: item_idx,
                    count: put,
                    durability: crate::catalog::max_durability_for(
                        CATALOG_ITEMS[item_idx.min(CATALOG_ITEMS.len() - 1)].role,
                    ),
                });
                count -= put;
                if count == 0 {
                    self.discover_item(item_idx);
                    return 0;
                }
            }
        }
        if count < initial {
            self.discover_item(item_idx);
        }
        count
    }

    /// Önce çantadan, sonra hotbar'dan olmak üzere toplam yeterliyse eşyayı siler.
    pub fn remove_item(&mut self, item_idx: usize, mut amount: u32) -> bool {
        if amount == 0 {
            return true;
        }
        if self.count_item(item_idx) < amount {
            return false;
        }
        for pass in 0..2 {
            let (start, end) = if pass == 0 {
                (INV_HOTBAR_SLOTS, INV_TOTAL_SLOTS)
            } else {
                (0, INV_HOTBAR_SLOTS)
            };
            for idx in start..end {
                if amount == 0 {
                    return true;
                }
                let Some(st) = self.slots[idx].as_mut() else {
                    continue;
                };
                if st.item != item_idx {
                    continue;
                }
                let take = st.count.min(amount);
                st.count -= take;
                amount -= take;
                if st.count == 0 {
                    self.slots[idx] = None;
                }
            }
        }
        amount == 0
    }

    /// Bir eşyanın envanterdeki toplam voxel karşılığı: tam eşyalar + 64 altı artık.
    pub fn total_voxels_for_item(&self, item_idx: usize) -> u64 {
        if item_idx >= CATALOG_ITEMS.len() {
            return 0;
        }
        self.voxel_remainder[item_idx] as u64
            + self.count_item(item_idx) as u64 * INV_VOXELS_PER_ITEM
    }

    /// Kırma/geri alma kazancı: voxelleri 64'lük havuza ekler, taşan kısmı eşyaya çevirir.
    /// Dönen değer envantere sığmayan tam eşya adedidir (artık voxel havuzda korunur).
    pub fn grant_voxels_to_item(&mut self, item_idx: usize, voxels: u64) -> u32 {
        if voxels == 0 || item_idx >= CATALOG_ITEMS.len() {
            return 0;
        }
        let total = self.voxel_remainder[item_idx] as u64 + voxels;
        let units = (total / INV_VOXELS_PER_ITEM) as u32;
        self.voxel_remainder[item_idx] = (total % INV_VOXELS_PER_ITEM) as u16;
        if units > 0 {
            self.add_item(item_idx, units)
        } else {
            0
        }
    }

    /// İnşa harcaması: gereken voxelleri tam eşya + artık havuzundan düşer.
    pub fn consume_voxels_from_item(&mut self, item_idx: usize, voxels: u64) -> bool {
        if voxels == 0 {
            return true;
        }
        if item_idx >= CATALOG_ITEMS.len() {
            return false;
        }
        let total = self.total_voxels_for_item(item_idx);
        if total < voxels {
            return false;
        }
        let remaining = total - voxels;
        let current_units = self.count_item(item_idx);
        let target_units = (remaining / INV_VOXELS_PER_ITEM) as u32;
        let remove_units = current_units.saturating_sub(target_units);
        if remove_units > 0 && !self.remove_item(item_idx, remove_units) {
            return false;
        }
        self.voxel_remainder[item_idx] = (remaining % INV_VOXELS_PER_ITEM) as u16;
        true
    }

    /// Kırılan malzemeden eşya üretir; dönen değer envantere sığmayan artık miktardır.
    pub fn grant_material(&mut self, mat: u8, voxels: usize) -> u32 {
        let Some(item_idx) = item_for_material(mat) else {
            return 0;
        };
        if voxels == 0 {
            return 0;
        }
        self.grant_voxels_to_item(item_idx, voxels as u64)
    }

    /// Envanter açıkken slot tıklaması. `true` dönerse aktif hotbar eşyası değişti.
    pub fn click_slot(&mut self, slot: usize, right_click: bool) -> bool {
        if slot >= INV_TOTAL_SLOTS {
            return false;
        }
        let before_active_item = self.active_stack().map(|s| s.item);
        let cur = self.cursor_stack;
        let target = self.slots[slot];

        if right_click {
            match (cur, target) {
                (None, Some(st)) => {
                    let take = st.count.div_ceil(2);
                    self.cursor_stack = Some(ItemStack {
                        item: st.item,
                        count: take,
                        durability: st.durability,
                    });
                    self.slots[slot] = if st.count > take {
                        Some(ItemStack {
                            item: st.item,
                            count: st.count - take,
                            durability: st.durability,
                        })
                    } else {
                        None
                    };
                }
                (Some(c), None) => {
                    self.slots[slot] = Some(ItemStack {
                        item: c.item,
                        count: 1,
                        durability: c.durability,
                    });
                    self.cursor_stack = if c.count > 1 {
                        Some(ItemStack {
                            item: c.item,
                            count: c.count - 1,
                            durability: c.durability,
                        })
                    } else {
                        None
                    };
                }
                (Some(c), Some(t)) if c.item == t.item && t.count < max_stack_for(t.item) => {
                    self.slots[slot] = Some(ItemStack {
                        item: t.item,
                        count: t.count + 1,
                        durability: t.durability,
                    });
                    self.cursor_stack = if c.count > 1 {
                        Some(ItemStack {
                            item: c.item,
                            count: c.count - 1,
                            durability: c.durability,
                        })
                    } else {
                        None
                    };
                }
                _ => {}
            }
        } else {
            match (cur, target) {
                (None, Some(st)) => {
                    self.cursor_stack = Some(st);
                    self.slots[slot] = None;
                }
                (Some(c), None) => {
                    self.cursor_stack = None;
                    self.slots[slot] = Some(c);
                }
                (Some(c), Some(t)) if c.item == t.item => {
                    let max_stack = max_stack_for(t.item);
                    let room = max_stack.saturating_sub(t.count);
                    let put = room.min(c.count);
                    self.slots[slot] = Some(ItemStack {
                        item: t.item,
                        count: t.count + put,
                        durability: t.durability,
                    });
                    self.cursor_stack = if c.count > put {
                        Some(ItemStack {
                            item: c.item,
                            count: c.count - put,
                            durability: c.durability,
                        })
                    } else {
                        None
                    };
                }
                (Some(c), Some(t)) => {
                    self.cursor_stack = Some(t);
                    self.slots[slot] = Some(c);
                }
                (None, None) => {}
            }
        }
        before_active_item != self.active_stack().map(|s| s.item)
    }

    /// Shift + Sol Tık hızlı aktarım: hotbar (`0..9`) ↔ çanta (`9..36`).
    /// `true` dönerse aktif hotbar eşyası değişmiştir.
    pub fn quick_transfer_slot(&mut self, slot: usize) -> bool {
        if slot >= INV_TOTAL_SLOTS {
            return false;
        }
        let Some(stack) = self.slots[slot] else {
            return false;
        };
        let before_active_item = self.active_stack().map(|s| s.item);
        let (target_start, target_end) = if slot < INV_HOTBAR_SLOTS {
            (INV_HOTBAR_SLOTS, INV_TOTAL_SLOTS)
        } else {
            (0, INV_HOTBAR_SLOTS)
        };
        let max_stack = max_stack_for(stack.item);
        let mut remaining = stack.count;
        // 1. Geçiş: hedef bölgedeki mevcut kısmi yığınlara birleştir
        for idx in target_start..target_end {
            if remaining == 0 {
                break;
            }
            if let Some(dst) = self.slots[idx].as_mut() {
                if dst.item == stack.item && dst.count < max_stack {
                    let room = max_stack - dst.count;
                    let put = room.min(remaining);
                    dst.count += put;
                    remaining -= put;
                }
            }
        }
        // 2. Geçiş: kalanı hedef bölgedeki boş slotlara yerleştir
        for idx in target_start..target_end {
            if remaining == 0 {
                break;
            }
            if self.slots[idx].is_none() {
                let put = max_stack.min(remaining);
                self.slots[idx] = Some(ItemStack {
                    item: stack.item,
                    count: put,
                    durability: stack.durability,
                });
                remaining -= put;
            }
        }
        self.slots[slot] = if remaining > 0 {
            Some(ItemStack {
                item: stack.item,
                count: remaining,
                durability: stack.durability,
            })
        } else {
            None
        };
        before_active_item != self.active_stack().map(|s| s.item)
    }

    /// Bir yığını dayanıklılığını koruyarak envantere ekler; sığmayan kısmı döner.
    pub fn add_stack(&mut self, stack: ItemStack) -> Option<ItemStack> {
        if stack.count == 0 || stack.item >= CATALOG_ITEMS.len() {
            return Some(stack);
        }
        if max_stack_for(stack.item) == 1 {
            for slot in self.slots.iter_mut() {
                if slot.is_none() {
                    *slot = Some(stack);
                    return None;
                }
            }
            return Some(stack);
        }
        let leftover = self.add_item(stack.item, stack.count);
        if leftover == 0 {
            None
        } else {
            Some(ItemStack {
                count: leftover,
                ..stack
            })
        }
    }

    /// Envanter kapanırken imleçteki yığını çantaya geri koyar; sığmazsa `false`.
    pub fn return_cursor_to_inventory(&mut self) -> bool {
        let Some(cur) = self.cursor_stack else {
            return true;
        };
        match self.add_stack(cur) {
            None => {
                self.cursor_stack = None;
                true
            }
            Some(rest) => {
                self.cursor_stack = Some(rest);
                false
            }
        }
    }

    /// Aktif slottaki aletin dayanıklılığını düşürür; `0` olursa slotu boşaltıp kırılan `item_idx`'i döner.
    pub fn repair_tool_in_slot(&mut self, slot: usize) -> Result<(usize, usize), Option<usize>> {
        let Some(st) = self.slots.get(slot).and_then(|s| *s) else {
            return Err(None);
        };
        let role = CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)].role;
        let max_d = crate::catalog::max_durability_for(role);
        if max_d == 0 || st.durability >= max_d {
            return Err(None);
        }
        let mat = match role {
            ItemRole::WoodAxe | ItemRole::WoodPickaxe | ItemRole::WoodShovel | ItemRole::WoodSword => 2,
            ItemRole::StoneAxe | ItemRole::StonePickaxe | ItemRole::StoneShovel | ItemRole::StoneSword => 1,
            ItemRole::IronAxe | ItemRole::IronPickaxe | ItemRole::IronShovel | ItemRole::IronSword => {
                crate::catalog::ITEM_IRON_INGOT
            }
            ItemRole::CopperAxe
            | ItemRole::CopperPickaxe
            | ItemRole::CopperShovel
            | ItemRole::CopperSword => crate::catalog::ITEM_COPPER_INGOT,
            ItemRole::GoldAxe
            | ItemRole::GoldPickaxe
            | ItemRole::GoldShovel
            | ItemRole::GoldSword => crate::catalog::ITEM_GOLD_INGOT,
            ItemRole::CrystalAxe
            | ItemRole::CrystalPickaxe
            | ItemRole::CrystalShovel
            | ItemRole::CrystalSword => crate::catalog::ITEM_CRYSTAL_SHARD,
            ItemRole::Armor(_, ArmorTier::Leather) => crate::catalog::ITEM_LEATHER,
            ItemRole::Armor(_, ArmorTier::Copper) => crate::catalog::ITEM_COPPER_INGOT,
            ItemRole::Armor(_, ArmorTier::Iron) => crate::catalog::ITEM_IRON_INGOT,
            ItemRole::Armor(_, ArmorTier::Gold) => crate::catalog::ITEM_GOLD_INGOT,
            ItemRole::Armor(_, ArmorTier::Crystal) => crate::catalog::ITEM_CRYSTAL_SHARD,
            _ => return Err(None),
        };
        if !self.remove_item(mat, 1) {
            return Err(Some(mat));
        }
        if let Some(slot_mut) = self.slots[slot].as_mut() {
            slot_mut.durability = max_d;
        }
        Ok((st.item, mat))
    }

    pub fn damage_active_tool(&mut self, amount: u16) -> Option<usize> {
        if amount == 0 {
            return None;
        }
        let slot_idx = self.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let st = self.slots[slot_idx].as_mut()?;
        if st.durability == 0 {
            return None;
        }
        st.durability = st.durability.saturating_sub(amount);
        if st.durability == 0 {
            let broken = st.item;
            self.slots[slot_idx] = None;
            Some(broken)
        } else {
            None
        }
    }
}

fn draw_slot(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    stack: Option<ItemStack>,
    active: bool,
    hovered: bool,
    number: Option<usize>,
) {
    canvas.fill_rect(x, y, SLOT_SIZE, SLOT_SIZE, if hovered { HUD_BTN_HOVER } else { HUD_INPUT_BG });
    let border_col = if hovered || active {
        HUD_GOLD
    } else {
        HUD_BORDER
    };
    canvas.draw_rect_border(x, y, SLOT_SIZE, SLOT_SIZE, 1, border_col);
    if active {
        canvas.fill_rect(x + 1, y + SLOT_SIZE - 2, SLOT_SIZE - 2, 2, HUD_GOLD);
    }

    if let Some(n) = number {
        let ns = format!("{}", n);
        canvas.draw_text_at(x + 4, y + 3, &ns, HUD_MUTED, 1);
    }
    if let Some(st) = stack {
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        draw_item_icon(canvas, x + (SLOT_SIZE - 24) / 2, y + 9, 24, entry);
        let cs = format_stack_badge(st, 0);
        if !cs.is_empty() {
            let cx = x + SLOT_SIZE.saturating_sub(cs.chars().count() * 6 + 8).max(3);
            canvas.draw_text_at(cx, y + SLOT_SIZE - 11, &cs, HUD_WHITE, 1);
        }
        // Sağ kenarda kg doluluk çubuğu (yeşil/camgöbeği -> altın -> kırmızı).
        let frac = slot_fill_fraction(st);
        let bar_x = x + SLOT_SIZE - 6;
        let bar_h_total = SLOT_SIZE - 8;
        canvas.fill_rect(bar_x, y + 4, 3, bar_h_total, HUD_INPUT_BG);
        let bar_h = ((bar_h_total as f32) * frac).round().clamp(1.0, bar_h_total as f32) as usize;
        let bar_col = if frac >= 0.92 {
            HUD_RED
        } else if frac >= 0.65 {
            HUD_GOLD
        } else {
            HUD_CYAN
        };
        canvas.fill_rect(bar_x, y + 4 + (bar_h_total - bar_h), 3, bar_h, bar_col);
        // Alet dayanıklılık çubuğu (dayanıklı tüm aletlerde dolu ve hasarlıyken görünür).
        let max_dur = crate::catalog::max_durability_for(entry.role);
        if max_dur > 0 {
            let dfrac = (st.durability as f32 / max_dur as f32).clamp(0.0, 1.0);
            let dw_total = SLOT_SIZE - 12;
            let dx = x + 4;
            let dy = y + SLOT_SIZE - 5;
            canvas.fill_rect(dx.saturating_sub(1), dy.saturating_sub(1), dw_total + 2, 4, HUD_BG);
            canvas.fill_rect(dx, dy, dw_total, 2, HUD_INPUT_BG);
            let dw = if dfrac <= 0.0 {
                0
            } else {
                ((dw_total as f32) * dfrac).round().clamp(1.0, dw_total as f32) as usize
            };
            let dcol = if dfrac > 0.60 {
                HUD_GREEN
            } else if dfrac >= 0.25 {
                HUD_GOLD
            } else {
                HUD_RED
            };
            if dw > 0 {
                canvas.fill_rect(dx, dy, dw, 2, dcol);
            }
        }
    }
}

/// 2. görsel tarzı piksel-sanat sırt çantası ikonu çizer.
fn draw_backpack_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize) {
    use mirugeng_render::hud::{HUD_ICON_BARK, HUD_ICON_WOOD};
    // Üst taşıma sapı
    canvas.fill_rect(x + 6, y, 6, 2, HUD_ICON_BARK);
    canvas.fill_rect(x + 5, y + 1, 2, 2, HUD_ICON_BARK);
    canvas.fill_rect(x + 11, y + 1, 2, 2, HUD_ICON_BARK);
    // Ana gövde
    canvas.fill_rect(x + 2, y + 3, 14, 13, HUD_ICON_WOOD);
    canvas.draw_rect_border(x + 2, y + 3, 14, 13, 1, HUD_ICON_BARK);
    // Üst kapak + altın toka
    canvas.fill_rect(x + 3, y + 4, 12, 4, HUD_ICON_BARK);
    canvas.fill_rect(x + 8, y + 7, 2, 3, HUD_GOLD);
    // Ön cep + yan şeritler
    canvas.fill_rect(x + 4, y + 10, 10, 4, HUD_ICON_BARK);
    canvas.fill_rect(x + 5, y + 11, 8, 2, HUD_ICON_WOOD);
}

/// Ekranın alt ortasına (`hud_data` y = 380..480) 2. görsel tarzı 9-slotlu Hotbar + TAB Çanta slotu çizer.
pub fn draw_hotbar(canvas: &mut DebugHudCanvas, inv: &InventoryState, mode_label: &str) {
    canvas.fill_rect(0, 380, HUD_WIDTH, 100, 0);

    // Üstte sade seçili eşya & mod etiketi (bloklarda Atölye ile aynı BLOK birimi)
    let banner = match inv.active_stack() {
        Some(st) => {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            if is_voxel_block_item(st.item) {
                let total_blocks = inv.count_item(st.item) as u64;
                format!(
                    "{} | {} ({} BLOK)",
                    mode_label,
                    entry.name,
                    format_compact_count(total_blocks)
                )
            } else if max_stack_for(st.item) <= 1 {
                format!("{} | {}", mode_label, entry.name)
            } else {
                format!("{} | {} x{}", mode_label, entry.name, st.count)
            }
        }
        None => format!("{} | BOS", mode_label),
    };
    let bw = (banner.chars().count() * 6).min(HUD_WIDTH - 16);
    let bx = (HUD_WIDTH - bw) / 2;
    canvas.draw_text_at(bx, 392, &banner, HUD_WHITE, 1);

    let slot_w = 42usize;
    let slot_h = 42usize;
    let gap = 4usize;
    let bag_gap = 10usize;
    let bag_w = 44usize;
    let slots_w = INV_HOTBAR_SLOTS * slot_w + (INV_HOTBAR_SLOTS - 1) * gap;
    let total_w = slots_w + bag_gap + bag_w;
    let x_start = (HUD_WIDTH - total_w) / 2;
    let y0 = 422usize;

    for i in 0..INV_HOTBAR_SLOTS {
        let sx = x_start + i * (slot_w + gap);
        let is_act = i == inv.active_slot;
        let stack = inv.slots[i];

        // Yarı-saydam koyu kutu + kontrastlı çerçeve
        canvas.fill_rect(sx, y0, slot_w, slot_h, if is_act { HUD_BTN_HOVER } else { HUD_INPUT_BG });
        canvas.draw_rect_border(
            sx,
            y0,
            slot_w,
            slot_h,
            1,
            if is_act { HUD_GOLD } else { HUD_BORDER },
        );

        // Aktif slotta beyaz köşe braketleri + alt vurgu çizgisi
        if is_act {
            canvas.draw_corner_brackets(
                sx.saturating_sub(2),
                y0.saturating_sub(2),
                slot_w + 4,
                slot_h + 4,
                9,
                2,
                HUD_WHITE,
            );
            canvas.fill_rect(sx + 8, y0 + slot_h + 3, slot_w - 16, 2, HUD_GOLD);
        }

        // Sol-üst slot numarası (1..9)
        let num_s = format!("{}", i + 1);
        canvas.draw_text_at(
            sx + 4,
            y0 + 3,
            &num_s,
            if is_act { HUD_WHITE } else { HUD_MUTED },
            1,
        );

        if let Some(st) = stack {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            draw_item_icon(canvas, sx + (slot_w - 20) / 2, y0 + 10, 20, entry);
            let extra_v = inv.voxel_remainder.get(st.item).copied().unwrap_or(0) as u64;
            let cs = format_stack_badge(st, extra_v);
            if !cs.is_empty() {
                let cx = sx + slot_w.saturating_sub(cs.chars().count() * 6 + 2);
                canvas.draw_text_at(cx, y0 + slot_h - 10, &cs, HUD_WHITE, 1);
            }
            // Alet dayanıklılık çubuğu (dolu ve hasarlı tüm dayanıklı aletlerde görünür)
            let max_dur = crate::catalog::max_durability_for(entry.role);
            if max_dur > 0 {
                let dfrac = (st.durability as f32 / max_dur as f32).clamp(0.0, 1.0);
                let dw_total = slot_w - 10;
                let dx = sx + 5;
                let dy = y0 + slot_h - 5;
                canvas.fill_rect(dx.saturating_sub(1), dy.saturating_sub(1), dw_total + 2, 4, HUD_BG);
                canvas.fill_rect(dx, dy, dw_total, 2, HUD_INPUT_BG);
                let dw = if dfrac <= 0.0 {
                    0
                } else {
                    ((dw_total as f32) * dfrac).round().clamp(1.0, dw_total as f32) as usize
                };
                let dcol = if dfrac > 0.60 {
                    HUD_GREEN
                } else if dfrac >= 0.25 {
                    HUD_GOLD
                } else {
                    HUD_RED
                };
                if dw > 0 {
                    canvas.fill_rect(dx, dy, dw, 2, dcol);
                }
            }
        }
    }

    // Sağ tarafta ayrık "TAB" Çanta slotu (2. görsel)
    let bag_x = x_start + slots_w + bag_gap;
    canvas.draw_text_at(bag_x + (bag_w - 18) / 2, y0 - 11, "TAB", HUD_WHITE, 1);
    canvas.fill_rect(bag_x, y0, bag_w, slot_h, HUD_BG);
    canvas.draw_rect_border(bag_x, y0, bag_w, slot_h, 1, HUD_BORDER);
    draw_backpack_icon(canvas, bag_x + (bag_w - 18) / 2, y0 + 7);

    // Dolu slot sayısı ve alt doluluk çubuğu
    let used_slots = inv.slots.iter().filter(|s| s.is_some()).count();
    let bar_w = bag_w - 10;
    let fill_w = ((used_slots as f32 / INV_TOTAL_SLOTS as f32) * bar_w as f32).round() as usize;
    canvas.fill_rect(bag_x + 5, y0 + slot_h - 14, bar_w, 2, HUD_INPUT_BG);
    if fill_w > 0 {
        let bcol = if used_slots >= INV_TOTAL_SLOTS - 2 {
            HUD_RED
        } else {
            HUD_GOLD
        };
        canvas.fill_rect(bag_x + 5, y0 + slot_h - 14, fill_w.min(bar_w), 2, bcol);
    }
    let cnt_str = format!("{used_slots}/{INV_TOTAL_SLOTS}");
    let cw = cnt_str.len() * 6;
    canvas.draw_text_at(
        bag_x + bag_w.saturating_sub(cw) / 2,
        y0 + slot_h - 10,
        &cnt_str,
        HUD_WHITE,
        1,
    );
}

fn draw_inventory_tabs(canvas: &mut DebugHudCanvas, inv: &InventoryState, is_creative: bool) {
    if is_creative {
        let tabs = [("ENVANTER", 24usize, 152usize), ("ATOLYE", 180usize, 152usize), ("KATALOG", 336usize, 152usize)];
        for (i, &(label, x, w)) in tabs.iter().enumerate() {
            let active = inv.ui_tab as usize == i;
            canvas.fill_rect(x, TAB_Y, w, TAB_H, if active { HUD_TAB_AMBER } else { HUD_INPUT_BG });
            canvas.draw_rect_border(x, TAB_Y, w, TAB_H, 1, if active { HUD_GOLD } else { HUD_BORDER });
            if active {
                canvas.fill_rect(x + 1, TAB_Y + TAB_H - 2, w - 2, 2, if i == 2 { HUD_CYAN } else { HUD_GOLD });
            }
            let tw = label.chars().count() * 6;
            canvas.draw_text_at(x + (w.saturating_sub(tw)) / 2, TAB_Y + 8, label, if active { HUD_WHITE } else { HUD_MUTED }, 1);
        }
        return;
    }
    let tabs = [("ENVANTER", TAB_ENVANTER_X), ("ATOLYE", TAB_CRAFT_X)];
    for (i, &(label, x)) in tabs.iter().enumerate() {
        let active = inv.ui_tab as usize == i;
        canvas.fill_rect(
            x,
            TAB_Y,
            TAB_W,
            TAB_H,
            if active { HUD_TAB_AMBER } else { HUD_INPUT_BG },
        );
        canvas.draw_rect_border(
            x,
            TAB_Y,
            TAB_W,
            TAB_H,
            1,
            if active { HUD_GOLD } else { HUD_BORDER },
        );
        if active {
            canvas.fill_rect(x + 1, TAB_Y + TAB_H - 2, TAB_W - 2, 2, HUD_GOLD);
        }
        let tw = label.chars().count() * 6;
        canvas.draw_text_at(
            x + (TAB_W.saturating_sub(tw)) / 2,
            TAB_Y + 8,
            label,
            if active { HUD_WHITE } else { HUD_MUTED },
            1,
        );
    }
}

fn draw_cursor_stack_icon(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
) {
    if let Some(st) = inv.cursor_stack {
        let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
        let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
        let lx = cursor_x as i32 - ox - 14;
        let ly = cursor_y as i32 - oy - 14;
        if lx >= 0 && ly >= 0 && lx + 30 < HUD_WIDTH as i32 && ly + 30 < HUD_HEIGHT as i32 {
            let ux = lx as usize;
            let uy = ly as usize;
            canvas.fill_rect(ux, uy, 28, 28, HUD_INPUT_BG);
            canvas.draw_rect_border(ux, uy, 28, 28, 1, HUD_CYAN);
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            draw_item_icon(canvas, ux + 2, uy + 2, 24, entry);
            let cnt = if is_voxel_block_item(st.item) {
                format_compact_count(st.count as u64)
            } else if st.count > 1 {
                format!("{}", st.count)
            } else {
                String::new()
            };
            if !cnt.is_empty() {
                let cw = cnt.len() * 6;
                canvas.draw_text_at(ux + 28usize.saturating_sub(cw), uy + 20, &cnt, HUD_WHITE, 1);
            }
        }
    }
}

/// Envanter sekmesi altında tek tıkla erişilen hızlı üretim tarif şeridi (Minecraft/Hytale stili).
fn quick_craft_recipe_ids() -> [usize; 5] {
    let find = |out: usize, fallback: usize| {
        crate::crafting::RECIPES
            .iter()
            .position(|r| r.output == out)
            .unwrap_or(fallback)
    };
    [
        find(crate::catalog::ITEM_WOOD_AXE, 0),
        find(crate::catalog::ITEM_WOOD_PICKAXE, 1),
        find(10, 12), // MESALE
        find(crate::catalog::ITEM_CAMPFIRE, 13),
        find(crate::catalog::ITEM_BED, 22),
    ]
}

const OFFHAND_SLOT_SENTINEL: usize = INV_TOTAL_SLOTS;
const ARMOR_SLOT_SENTINEL_BASE: usize = INV_TOTAL_SLOTS + 1;

fn offhand_slot_rect() -> (usize, usize, usize, usize) {
    (29, 346, SLOT_SIZE, SLOT_SIZE)
}

fn armor_slot_rect(idx: usize) -> (usize, usize, usize, usize) {
    (29 + idx * 46, 430, SLOT_SIZE, SLOT_SIZE)
}

fn quick_craft_slot_rect(idx: usize) -> (usize, usize, usize, usize) {
    let x = 88 + idx * 79;
    (x, 352, 75, 36)
}

fn draw_inventory_tab(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
    near_campfire: bool,
) {
    canvas.draw_text_at(GRID_X, BACKPACK_Y - 14, "CANTA (27 SLOT)", HUD_MUTED, 1);
    for row in 0..3usize {
        let y = BACKPACK_Y + row * SLOT_STRIDE;
        for col in 0..9usize {
            let idx = INV_HOTBAR_SLOTS + row * 9 + col;
            let x = GRID_X + col * SLOT_STRIDE;
            draw_slot(
                canvas,
                x,
                y,
                inv.slots[idx],
                false,
                inv.hover_slot == Some(idx),
                None,
            );
        }
    }

    canvas.fill_rect(GRID_X, HOTBAR_Y - 22, 9 * SLOT_SIZE + 8 * SLOT_GAP, 1, HUD_BORDER);
    canvas.draw_text_at(GRID_X, HOTBAR_Y - 15, "HOTBAR (1-9)", HUD_MUTED, 1);
    for col in 0..9usize {
        let x = GRID_X + col * SLOT_STRIDE;
        draw_slot(
            canvas,
            x,
            HOTBAR_Y,
            inv.slots[col],
            col == inv.active_slot,
            inv.hover_slot == Some(col),
            Some(col + 1),
        );
    }

    // Sol El slotu (Tab envanter içinden sürükle/bırak veya tıkla/değiştir)
    let (ohx, ohy, _, _) = offhand_slot_rect();
    canvas.draw_text_at(ohx + 5, ohy - 9, "SOL EL", HUD_CYAN, 1);
    draw_slot(
        canvas,
        ohx,
        ohy,
        inv.offhand,
        false,
        inv.hover_slot == Some(OFFHAND_SLOT_SENTINEL),
        None,
    );

    // Minecraft / Hytale tarzı kompakt Hızlı Üretim şeridi
    canvas.fill_rect(84, 344, 404, 50, HUD_INPUT_BG);
    canvas.draw_rect_border(84, 344, 404, 50, 1, HUD_BORDER);
    canvas.draw_text_at(90, 345, "HIZLI URETIM", HUD_GOLD, 1);
    let q_ids = quick_craft_recipe_ids();
    for (qi, &ri) in q_ids.iter().enumerate() {
        let (qx, qy, qw, qh) = quick_craft_slot_rect(qi);
        let recipe = &crate::crafting::RECIPES[ri];
        let needs_fire = recipe.requires_campfire && !near_campfire;
        let ready = inv.recipe_max_crafts(ri) > 0 && !needs_fire;
        canvas.fill_rect(qx, qy + 3, qw, qh - 5, if ready { HUD_BTN } else { HUD_BG });
        canvas.draw_rect_border(
            qx,
            qy + 3,
            qw,
            qh - 5,
            1,
            if ready { HUD_GREEN } else { HUD_BORDER },
        );
        let out_entry = &CATALOG_ITEMS[recipe.output.min(CATALOG_ITEMS.len() - 1)];
        draw_item_icon(canvas, qx + 3, qy + 7, 20, out_entry);
        let short = out_entry.short;
        let lbl: String = short.chars().take(6).collect();
        canvas.draw_text_at(qx + 26, qy + 9, &lbl, if ready { HUD_WHITE } else { HUD_MUTED }, 1);
        let st_txt = if ready { "URET" } else if needs_fire { "ATES" } else { "EKSIK" };
        canvas.draw_text_at(qx + 26, qy + 20, st_txt, if ready { HUD_GREEN } else if needs_fire { HUD_RED } else { HUD_MUTED }, 1);
    }

    // Bilgi çubuğu
    let info_y = 406;
    let info = if let Some(st) = inv.cursor_stack {
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        let amt = if is_voxel_block_item(st.item) {
            format!("{} BLOK", format_compact_count(st.count as u64))
        } else {
            format!("x{}", st.count)
        };
        format!("ELINDE: {} {} ({:.0} KG)", entry.name, amt, slot_mass_kg(st))
    } else if inv.hover_slot == Some(OFFHAND_SLOT_SENTINEL) {
        if let Some(st) = inv.offhand {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            let amt = if is_voxel_block_item(st.item) {
                format!("{} BLOK", format_compact_count(st.count as u64))
            } else {
                format!("x{}", st.count)
            };
            format!("[SOL EL] {} {} - {} ({:.0} KG)", entry.name, amt, entry.subtitle, slot_mass_kg(st))
        } else {
            "SOL EL (BOS) - ESYA SURUKLE / TIKLA".to_string()
        }
    } else if let Some(idx) = inv.hover_slot {
        if let Some(st) = inv.slots.get(idx).copied().flatten() {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            let cat = match entry.category {
                CatalogCategory::Tools => "ALET",
                CatalogCategory::Blocks => "BLOK",
                CatalogCategory::Special => "OZEL",
                CatalogCategory::Consumables => "YEMEK",
            };
            let amt = if is_voxel_block_item(st.item) {
                format!("{} BLOK", format_compact_count(st.count as u64))
            } else {
                format!("x{}", st.count)
            };
            let dur_txt = {
                let max_d = crate::catalog::max_durability_for(entry.role);
                if max_d > 0 {
                    format!(" [{}/{}]", st.durability, max_d)
                } else {
                    String::new()
                }
            };
            format!(
                "[{}] {} {} - {}{} ({:.0} KG)",
                cat,
                entry.name,
                amt,
                entry.subtitle,
                dur_txt,
                slot_mass_kg(st),
            )
        } else {
            "BOS SLOT".to_string()
        }
    } else {
        "SLOT USTUNE GEL VEYA HIZLI URETIMDEN TIKLA".to_string()
    };
    canvas.fill_rect(24, info_y - 4, 464, 16, HUD_INPUT_BG);
    canvas.draw_rect_border(24, info_y - 4, 464, 16, 1, HUD_BORDER);
    let info_clip: String = info.chars().take(68).collect();
    canvas.draw_text_at(32, info_y, &info_clip, HUD_WHITE, 1);

    let total_mass_kg: f32 = inv.slots.iter().flatten().map(|&st| slot_mass_kg(st)).sum();
    // 5 ekipman slotu (Baş, Gövde, Bacak, Bot, Kanat) + canlı koruma/ısı/hız özeti
    const ARMOR_LABELS: [&str; ARMOR_SLOTS] = ["KASK", "ZIRH", "BACAK", "BOT", "KANAT"];
    for i in 0..ARMOR_SLOTS {
        let (ax, ay, _, _) = armor_slot_rect(i);
        canvas.draw_text_at(ax + 2, ay - 9, ARMOR_LABELS[i], HUD_GOLD, 1);
        draw_slot(
            canvas,
            ax,
            ay,
            inv.armor[i],
            false,
            inv.hover_slot == Some(ARMOR_SLOT_SENTINEL_BASE + i),
            None,
        );
    }
    let stats = inv.armor_stats(false);
    let summary = format!(
        "ZIRH:%{} +{}C +{}%HIZ {:.0}KG",
        (stats.damage_reduction * 100.0).round() as i32,
        stats.cold_insulation_c,
        ((stats.speed_bonus_mult - 1.0) * 100.0).round() as i32,
        total_mass_kg,
    );
    canvas.fill_rect(262, 434, 226, 30, HUD_INPUT_BG);
    canvas.draw_rect_border(262, 434, 226, 30, 1, HUD_BORDER);
    canvas.draw_text_at(268, 440, &summary, HUD_CYAN, 1);
    canvas.draw_text_at(268, 452, "SHIFT+TIK:GIY  TAB:KAPAT", HUD_MUTED, 1);

    draw_cursor_stack_icon(canvas, inv, ext_w, ext_h, cursor_x, cursor_y);
}

fn draw_combining_slot(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    size: usize,
    item_idx: usize,
    badge: &str,
    sub_label: &str,
    border_col: u8,
    badge_col: u8,
) {
    canvas.fill_rect(x, y, size, size, HUD_BG);
    canvas.draw_rect_border(x, y, size, size, 1, border_col);
    let entry = &CATALOG_ITEMS[item_idx.min(CATALOG_ITEMS.len() - 1)];
    let icon_pad = 6usize;
    draw_item_icon(
        canvas,
        x + icon_pad,
        y + icon_pad,
        size.saturating_sub(icon_pad * 2),
        entry,
    );
    let bw = badge.chars().count() * 6;
    if !badge.is_empty() {
        canvas.draw_text_at(x + size.saturating_sub(bw + 2), y + size - 10, badge, badge_col, 1);
    }
    if !sub_label.is_empty() {
        let sw = sub_label.chars().count() * 6;
        canvas.draw_text_at(x + size.saturating_sub(sw) / 2, y + size + 4, sub_label, HUD_MUTED, 1);
    }
}

fn draw_craft_tab_icon(canvas: &mut DebugHudCanvas, idx: usize, x: usize, y: usize, active: bool) {
    let fg = if active { HUD_GOLD } else { HUD_MUTED };
    let hi = if active { HUD_WHITE } else { HUD_BORDER };
    match idx {
        // TUMU: 2x2 grid ikonu
        0 => {
            canvas.fill_rect(x, y + 1, 3, 3, fg);
            canvas.fill_rect(x + 4, y + 1, 3, 3, hi);
            canvas.fill_rect(x, y + 5, 3, 3, hi);
            canvas.fill_rect(x + 4, y + 5, 3, 3, fg);
        }
        // ALET: kompakt kazma/balta silueti
        1 => {
            canvas.fill_rect(x + 3, y + 1, 2, 7, fg);
            canvas.fill_rect(x, y, 7, 2, hi);
            canvas.set_pixel(x, y + 2, hi);
            canvas.set_pixel(x + 6, y + 2, hi);
        }
        // HAYAT: kompakt alev / kalp ikonu
        2 => {
            let flame = if active { HUD_RED } else { HUD_MUTED };
            canvas.fill_rect(x + 2, y + 2, 3, 6, flame);
            canvas.fill_rect(x + 1, y + 4, 5, 3, flame);
            canvas.fill_rect(x + 3, y + 4, 1, 2, if active { HUD_GOLD } else { HUD_BORDER });
            canvas.set_pixel(x + 3, y + 1, fg);
        }
        // INSA: kompakt küp / tuğla ikonu
        _ => {
            let blk = if active { HUD_CYAN } else { HUD_MUTED };
            canvas.fill_rect(x, y + 1, 7, 6, blk);
            canvas.fill_rect(x, y + 1, 7, 2, hi);
            canvas.fill_rect(x + 3, y + 3, 1, 4, HUD_INPUT_BG);
            canvas.fill_rect(x, y + 4, 7, 1, HUD_INPUT_BG);
        }
    }
}

fn draw_craft_tab(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    near_campfire: bool,
    is_creative: bool,
) {
    let mut total_mass_kg = 0.0f32;
    for item_idx in 0..CATALOG_ITEMS.len() {
        let count = inv.count_item(item_idx);
        if count > 0 {
            total_mass_kg += unit_mass_kg(item_idx) * count as f32;
        }
    }

    // Survival modda başlık sağ üstünde KESFEDILEN: X/Y rozeti
    let total_recipes = crate::crafting::RECIPES.len();
    let discovered_total = (0..total_recipes)
        .filter(|&i| crate::crafting::is_recipe_discovered(inv, i))
        .count();
    if !is_creative {
        let badge = format!("KESFEDILEN: {discovered_total}/{total_recipes}");
        let bw = badge.len() * 6 + 12;
        let bx = (CRAFT_X + 464).saturating_sub(bw);
        let by = 13usize;
        canvas.fill_rect(bx, by, bw, 16, HUD_INPUT_BG);
        canvas.draw_rect_border(bx, by, bw, 16, 1, HUD_GOLD);
        canvas.draw_text_at(bx + 6, by + 4, &badge, HUD_GOLD, 1);
    }

    // Kategori filtre çubuğu (TUMU, ALET, HAYAT, INSA) + piksel ikon + amber/altın alt çizgi
    canvas.fill_rect(CRAFT_X, CRAFT_FILTER_Y + CRAFT_FILTER_H - 1, 464, 1, HUD_BORDER);
    let tab_names = ["TUMU", "ALET", "HAYAT", "INSA"];
    for fi in 0..4usize {
        let (fx, fy, fw, fh) = craft_filter_rect(fi);
        let active = inv.craft_filter as usize == fi;
        let count = filtered_recipe_indices_for_mode(inv, fi as u8, is_creative).len();
        let label = format!("{} ({count})", tab_names[fi]);
        canvas.fill_rect(
            fx,
            fy,
            fw,
            fh.saturating_sub(1),
            if active { HUD_TAB_AMBER } else { HUD_INPUT_BG },
        );
        canvas.draw_rect_border(
            fx,
            fy,
            fw,
            fh.saturating_sub(1),
            1,
            if active { HUD_GOLD } else { HUD_BORDER },
        );
        if active {
            canvas.fill_rect(fx, fy + fh - 2, fw, 2, HUD_GOLD);
        }
        let icon_w = 10usize;
        let text_w = label.len() * 6;
        let content_w = icon_w + text_w;
        let start_x = fx + fw.saturating_sub(content_w) / 2;
        draw_craft_tab_icon(canvas, fi, start_x, fy + 4, active);
        canvas.draw_text_at(
            start_x + icon_w,
            fy + 4,
            &label,
            if active { HUD_WHITE } else { HUD_MUTED },
            1,
        );
    }

    let indices = filtered_recipe_indices_for_mode(inv, inv.craft_filter, is_creative);
    let max_scroll = indices.len().saturating_sub(CRAFT_VISIBLE_ROWS);
    let scroll = inv.craft_scroll.min(max_scroll);

    // Sol sütun: kaydırılabilir tarif listesi
    for (vis_idx, &ri) in indices.iter().skip(scroll).take(CRAFT_VISIBLE_ROWS).enumerate() {
        let recipe = &crate::crafting::RECIPES[ri];
        let (x, y, w, h) = craft_card_rect(vis_idx);
        let is_hover = inv.craft_hover == Some(ri);
        let is_sel = inv.craft_selected.or(inv.craft_hover) == Some(ri);
        let has_inputs = inv.can_craft(ri);
        let max_crafts = inv.recipe_max_crafts(ri);
        let needs_fire = recipe.requires_campfire && !near_campfire;
        let craftable = max_crafts > 0 && !needs_fire;
        let inv_full = has_inputs && max_crafts == 0 && !needs_fire;
        let bg = if is_sel || is_hover {
            HUD_BTN_HOVER
        } else if craftable {
            HUD_BTN
        } else {
            HUD_INPUT_BG
        };
        canvas.fill_rect(x, y, w, h, bg);
        canvas.draw_rect_border(x, y, w, h, 1, if is_sel { HUD_GOLD } else if is_hover { HUD_CYAN } else { HUD_BORDER });
        let stripe_col = if craftable {
            HUD_GREEN
        } else if needs_fire {
            HUD_RED
        } else if inv_full {
            HUD_GOLD
        } else {
            HUD_MUTED
        };
        canvas.fill_rect(x + 1, y + 1, 3, h.saturating_sub(2), stripe_col);
        let out_entry = &CATALOG_ITEMS[recipe.output.min(CATALOG_ITEMS.len() - 1)];
        draw_item_icon(canvas, x + 7, y + 5, 22, out_entry);

        let raw_title = format!("{}", recipe.name);
        let title: String = raw_title.chars().take(18).collect();
        canvas.draw_text_at(x + 34, y + 7, &title, if craftable { HUD_WHITE } else { HUD_MUTED }, 1);
        let status_s = if needs_fire {
            "ATES".to_string()
        } else if craftable {
            format!("HAZIR x{max_crafts}")
        } else if inv_full {
            "DOLU".to_string()
        } else {
            "EKSIK".to_string()
        };
        canvas.draw_text_at(x + 34, y + 18, &status_s, stripe_col, 1);
        let out_tag = format!("x{}", recipe.output_count);
        let ow = out_tag.len() * 6;
        canvas.draw_text_at(x + w - ow - 6, y + 12, &out_tag, if craftable { HUD_GOLD } else { HUD_MUTED }, 1);
    }

    if max_scroll > 0 {
        let (ux, uy, uw, uh) = craft_scroll_btn_rect(false);
        let (dx, dy, dw, dh) = craft_scroll_btn_rect(true);
        canvas.fill_rect(ux, uy, uw, uh, HUD_BTN);
        canvas.draw_rect_border(ux, uy, uw, uh, 1, HUD_BORDER);
        canvas.draw_text_at(ux + 11, uy + 3, "^", if scroll > 0 { HUD_WHITE } else { HUD_MUTED }, 1);
        canvas.fill_rect(dx, dy, dw, dh, HUD_BTN);
        canvas.draw_rect_border(dx, dy, dw, dh, 1, HUD_BORDER);
        canvas.draw_text_at(dx + 11, dy + 3, "v", if scroll < max_scroll { HUD_WHITE } else { HUD_MUTED }, 1);
    }

    // Sağ sütun: Görsel Eşya Birleştirme Tezgahı (Inputs + '+' -> Output)
    canvas.fill_rect(CRAFT_PANEL_X, CRAFT_PANEL_Y, CRAFT_PANEL_W, CRAFT_PANEL_H, HUD_INPUT_BG);
    canvas.draw_rect_border(CRAFT_PANEL_X, CRAFT_PANEL_Y, CRAFT_PANEL_W, CRAFT_PANEL_H, 1, HUD_BORDER);

    let active_ri = inv
        .craft_selected
        .filter(|&i| indices.contains(&i))
        .or_else(|| inv.craft_hover.filter(|&i| indices.contains(&i)))
        .or_else(|| indices.first().copied());

    if let Some(ri) = active_ri {
        let recipe = &crate::crafting::RECIPES[ri];
        let out_entry = &CATALOG_ITEMS[recipe.output.min(CATALOG_ITEMS.len() - 1)];
        let has_inputs = inv.can_craft(ri);
        let max_crafts = inv.recipe_max_crafts(ri);
        let needs_fire = recipe.requires_campfire && !near_campfire;
        let craftable = max_crafts > 0 && !needs_fire;
        let inv_full = has_inputs && max_crafts == 0 && !needs_fire;

        // Başlık
        let title_str: String = recipe.name.chars().take(24).collect();
        canvas.draw_text_at(CRAFT_PANEL_X + 10, CRAFT_PANEL_Y + 9, &title_str, HUD_WHITE, 1);
        let tag_s = if recipe.requires_campfire {
            "OCAK / ATES"
        } else if crate::crafting::recipe_requires_workbench(ri) {
            "TEZGAH"
        } else {
            "ELDE"
        };
        let tag_col = if recipe.requires_campfire {
            if near_campfire { HUD_GOLD } else { HUD_RED }
        } else if crate::crafting::recipe_requires_workbench(ri) {
            HUD_CYAN
        } else {
            HUD_GREEN
        };
        let tw = tag_s.len() * 6;
        canvas.draw_text_at(CRAFT_PANEL_X + CRAFT_PANEL_W - tw - 10, CRAFT_PANEL_Y + 9, tag_s, tag_col, 1);
        canvas.fill_rect(CRAFT_PANEL_X + 8, CRAFT_PANEL_Y + 23, CRAFT_PANEL_W - 16, 1, HUD_BORDER);

        // Görsel birleştirme diyagramı
        let diag_x = CRAFT_PANEL_X + 10;
        let diag_y = CRAFT_PANEL_Y + 32;
        let diag_w = CRAFT_PANEL_W - 20;
        let diag_h = 104usize;
        canvas.fill_rect(diag_x, diag_y, diag_w, diag_h, HUD_INPUT_BG);
        canvas.draw_rect_border(diag_x, diag_y, diag_w, diag_h, 1, HUD_BORDER);

        let n_in = recipe.inputs.len();
        if n_in == 1 {
            let (item, need) = recipe.inputs[0];
            let have = inv.count_item(item);
            let ok = have >= need;
            let short = CATALOG_ITEMS[item.min(CATALOG_ITEMS.len() - 1)].short;
            draw_combining_slot(
                canvas,
                diag_x + 30,
                diag_y + 22,
                46,
                item,
                &format!("{have}/{need}"),
                short,
                if ok { HUD_GREEN } else { HUD_RED },
                if ok { HUD_GREEN } else { HUD_RED },
            );
            canvas.draw_text_at(diag_x + 98, diag_y + 39, "=>", if craftable { HUD_GOLD } else { HUD_MUTED }, 2);
            draw_combining_slot(
                canvas,
                diag_x + 144,
                diag_y + 18,
                54,
                recipe.output,
                &format!("x{}", recipe.output_count),
                "CIKTI",
                if craftable { HUD_GOLD } else { HUD_BORDER },
                HUD_WHITE,
            );
        } else {
            // 2+ girdi: yan yana `[In1] + [In2] -> [Out]`
            let slot_sz = 42usize;
            let (i0, n0) = recipe.inputs[0];
            let h0 = inv.count_item(i0);
            let ok0 = h0 >= n0;
            draw_combining_slot(
                canvas,
                diag_x + 10,
                diag_y + 24,
                slot_sz,
                i0,
                &format!("{h0}/{n0}"),
                CATALOG_ITEMS[i0.min(CATALOG_ITEMS.len() - 1)].short,
                if ok0 { HUD_GREEN } else { HUD_RED },
                if ok0 { HUD_GREEN } else { HUD_RED },
            );
            canvas.draw_text_at(diag_x + 56, diag_y + 40, "+", HUD_GOLD, 1);

            let (i1, n1) = recipe.inputs[1];
            let h1 = inv.count_item(i1);
            let ok1 = h1 >= n1;
            draw_combining_slot(
                canvas,
                diag_x + 68,
                diag_y + 24,
                slot_sz,
                i1,
                &format!("{h1}/{n1}"),
                CATALOG_ITEMS[i1.min(CATALOG_ITEMS.len() - 1)].short,
                if ok1 { HUD_GREEN } else { HUD_RED },
                if ok1 { HUD_GREEN } else { HUD_RED },
            );
            canvas.draw_text_at(diag_x + 116, diag_y + 39, "=>", if craftable { HUD_GOLD } else { HUD_MUTED }, 2);
            draw_combining_slot(
                canvas,
                diag_x + 158,
                diag_y + 19,
                52,
                recipe.output,
                &format!("x{}", recipe.output_count),
                "CIKTI",
                if craftable { HUD_GOLD } else { HUD_BORDER },
                HUD_WHITE,
            );
        }

        // İstasyon durumu ve açıklama
        let st_y = CRAFT_PANEL_Y + 148;
        let (st_txt, st_col) = if needs_fire {
            ("ISTASYON: KAMP ATESI / OCAK GEREK (4.5M)", HUD_RED)
        } else if inv_full {
            ("DURUM: ENVANTERDE YER YOK", HUD_GOLD)
        } else if craftable {
            ("DURUM: URETIME HAZIR", HUD_GREEN)
        } else {
            ("DURUM: MALZEME EKSIK", HUD_MUTED)
        };
        canvas.draw_text_at(CRAFT_PANEL_X + 10, st_y, st_txt, st_col, 1);

        let desc_y = CRAFT_PANEL_Y + 170;
        canvas.fill_rect(CRAFT_PANEL_X + 8, desc_y - 4, CRAFT_PANEL_W - 16, 1, HUD_BORDER);
        let role_hint = match out_entry.role {
            ItemRole::WoodAxe => "BALTA (ODUN KESME HIZLI)",
            ItemRole::StoneAxe => "TAS BALTA (ODUN 3.4X)",
            ItemRole::WoodPickaxe => "KAZMA (TAS KIRMA HIZLI)",
            ItemRole::StonePickaxe => "TAS KAZMA (TAS 3.2X)",
            ItemRole::WoodShovel => "KUREK (GENIS KAZI 1.0M)",
            ItemRole::StoneShovel => "TAS KUREK (GENIS KAZI 1.5M)",
            ItemRole::WoodSword => "KILIC (YAKIN DOVUS)",
            ItemRole::StoneSword => "TAS KILIC (GUCLU DOVUS)",
            ItemRole::IronAxe => "DEMIR BALTA (ODUN 4.6X)",
            ItemRole::IronPickaxe => "DEMIR KAZMA (KAYA 4.6X)",
            ItemRole::IronShovel => "DEMIR KUREK (GENIS KAZI 2.0M)",
            ItemRole::IronSword => "DEMIR KILIC (GUCLU SILAH)",
            ItemRole::CopperAxe => "BAKIR BALTA (ODUN 3.9X)",
            ItemRole::CopperPickaxe => "BAKIR KAZMA (KAYA 3.9X)",
            ItemRole::CopperShovel => "BAKIR KUREK (GENIS KAZI 1.8M)",
            ItemRole::CopperSword => "BAKIR KILIC (BAKIR SILAH)",
            ItemRole::GoldAxe => "ALTIN BALTA (ODUN 5.8X)",
            ItemRole::GoldPickaxe => "ALTIN KAZMA (KAYA 5.8X)",
            ItemRole::GoldShovel => "ALTIN KUREK (GENIS KAZI 2.2M)",
            ItemRole::GoldSword => "ALTIN KILIC (ALTIN SILAH)",
            ItemRole::CrystalAxe => "KRISTAL BALTA (ODUN 6.4X)",
            ItemRole::CrystalPickaxe => "KRISTAL KAZMA (KAYA 6.4X)",
            ItemRole::CrystalShovel => "KRISTAL KUREK (GENIS KAZI 2.5M)",
            ItemRole::CrystalSword => "KRISTAL KILIC (UST SILAH)",
            ItemRole::ConsumableFood => "YIYECEK (ACLIK / CAN)",
            ItemRole::WaterBucket => "SU DOK (SINIRLI AKIS)",
            ItemRole::Bandage => "BANDAJ (+25 CAN)",
            ItemRole::LeatherVest => "ZIRH (-30% HASAR +40% YUK)",
            ItemRole::Armor(_, _) => out_entry.subtitle,
            _ => out_entry.subtitle,
        };
        canvas.draw_text_at(CRAFT_PANEL_X + 10, desc_y + 6, role_hint, HUD_CYAN, 1);
        let owned = inv.count_item(recipe.output);
        canvas.draw_text_at(
            CRAFT_PANEL_X + 10,
            desc_y + 24,
            &format!("ENVANTERDE: {} ADET", owned),
            HUD_WHITE,
            1,
        );

        // Açık Üret butonları: [URET x1] ve [MAX (N)]
        let (b1x, b1y, b1w, b1h) = craft_action_btn_rect(false);
        let (b2x, b2y, b2w, b2h) = craft_action_btn_rect(true);
        canvas.fill_rect(b1x, b1y, b1w, b1h, if craftable { HUD_BADGE_GREEN } else { HUD_BG });
        canvas.draw_rect_border(b1x, b1y, b1w, b1h, 1, if craftable { HUD_GREEN } else { HUD_BORDER });
        let l1 = "URET x1";
        canvas.draw_text_at(
            b1x + b1w.saturating_sub(l1.len() * 6) / 2,
            b1y + 12,
            l1,
            if craftable { HUD_WHITE } else { HUD_MUTED },
            1,
        );

        let max_lbl = format!("MAX ({max_crafts})");
        canvas.fill_rect(b2x, b2y, b2w, b2h, if craftable { HUD_TAB_AMBER } else { HUD_BG });
        canvas.draw_rect_border(b2x, b2y, b2w, b2h, 1, if craftable { HUD_GOLD } else { HUD_BORDER });
        canvas.draw_text_at(
            b2x + b2w.saturating_sub(max_lbl.len() * 6) / 2,
            b2y + 12,
            &max_lbl,
            if craftable { HUD_WHITE } else { HUD_MUTED },
            1,
        );
    }

    // Alt özet çubuğu
    canvas.fill_rect(24, CRAFT_DETAIL_Y, 464, CRAFT_DETAIL_H, HUD_INPUT_BG);
    canvas.draw_rect_border(24, CRAFT_DETAIL_Y, 464, CRAFT_DETAIL_H, 1, HUD_BORDER);
    let ready_count = crate::crafting::RECIPES
        .iter()
        .enumerate()
        .filter(|&(i, r)| inv.recipe_max_crafts(i) > 0 && (!r.requires_campfire || near_campfire))
        .count();
    canvas.draw_text_at(
        34,
        CRAFT_DETAIL_Y + 12,
        "LISTEDEN SEC -> MALZEME + MALZEME => CIKTI -> URET",
        HUD_WHITE,
        1,
    );
    canvas.draw_text_at(
        34,
        CRAFT_DETAIL_Y + 30,
        &format!("HAZIR TARIF: {ready_count}  |  TOPLAM AGIRLIK: {:.0} KG", total_mass_kg),
        HUD_CYAN,
        1,
    );
    canvas.draw_text_at(
        34,
        CRAFT_DETAIL_Y + 46,
        "SOL TIK: SEC / 1 URET  |  SAG TIK: MAX URET",
        HUD_MUTED,
        1,
    );
}

fn draw_creative_catalog_tab(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
) {
    // 1. Arama kutusu
    canvas.fill_rect(CREATIVE_SEARCH_X, CREATIVE_SEARCH_Y, CREATIVE_SEARCH_W, CREATIVE_SEARCH_H, HUD_INPUT_BG);
    canvas.draw_rect_border(
        CREATIVE_SEARCH_X,
        CREATIVE_SEARCH_Y,
        CREATIVE_SEARCH_W,
        CREATIVE_SEARCH_H,
        1,
        if inv.creative_search_focused { HUD_CYAN } else { HUD_BORDER },
    );
    let cursor_ch = if inv.creative_search_focused { "_" } else { "" };
    let search_txt = if inv.creative_search.is_empty() && !inv.creative_search_focused {
        "ARA: ESYA ADI...".to_string()
    } else {
        format!("ARA: {}{}", inv.creative_search, cursor_ch)
    };
    let clipped: String = search_txt.chars().take(31).collect();
    canvas.draw_text_at(
        CREATIVE_SEARCH_X + 6,
        CREATIVE_SEARCH_Y + 7,
        &clipped,
        if inv.creative_search.is_empty() && !inv.creative_search_focused { HUD_MUTED } else { HUD_WHITE },
        1,
    );
    if !inv.creative_search.is_empty() {
        canvas.fill_rect(CREATIVE_CLEAR_X, CREATIVE_SEARCH_Y + 2, CREATIVE_CLEAR_W, CREATIVE_SEARCH_H - 4, HUD_BG);
        canvas.draw_text_at(CREATIVE_CLEAR_X + 6, CREATIVE_SEARCH_Y + 7, "X", HUD_RED, 1);
    }

    // 2. Miktar seçici hapları (`1`, `16`, `64`, `MAX`, `-`, `[qty]`, `+`)
    let pills: [(usize, &str, bool); 6] = [
        (0, "1", inv.creative_grab_amount == 1),
        (1, "16", inv.creative_grab_amount == 16),
        (2, "64", inv.creative_grab_amount == 64),
        (3, "YIGIN", inv.creative_grab_amount == u32::MAX),
        (4, "-", false),
        (5, "+", false),
    ];
    for (idx, lbl, active) in pills {
        let (px, py, pw, ph) = creative_amount_pill_rect(idx);
        canvas.fill_rect(px, py, pw, ph, if active { HUD_TAB_AMBER } else { HUD_BTN });
        canvas.draw_rect_border(px, py, pw, ph, 1, if active { HUD_GOLD } else { HUD_BORDER });
        let tx = px + pw.saturating_sub(lbl.len() * 6) / 2;
        canvas.draw_text_at(tx, py + 7, lbl, if active { HUD_WHITE } else { HUD_MUTED }, 1);
    }
    let qty_s = if inv.creative_grab_amount == u32::MAX {
        "MAX".to_string()
    } else {
        format!("{}", inv.creative_grab_amount)
    };
    canvas.fill_rect(419, CREATIVE_SEARCH_Y, 45, CREATIVE_SEARCH_H, HUD_INPUT_BG);
    canvas.draw_rect_border(419, CREATIVE_SEARCH_Y, 45, CREATIVE_SEARCH_H, 1, HUD_CYAN);
    canvas.draw_text_at(419 + 45usize.saturating_sub(qty_s.len() * 6) / 2, CREATIVE_SEARCH_Y + 7, &qty_s, HUD_CYAN, 1);

    // 3. Katalog ızgarası (9×5 = 45 slot)
    let items = creative_filtered_items(&inv.creative_search);
    let total_pages = items.len().max(1).div_ceil(CREATIVE_PER_PAGE);
    let page = inv.creative_page.min(total_pages - 1);
    let start = page * CREATIVE_PER_PAGE;
    for (gi, &item_idx) in items.iter().skip(start).take(CREATIVE_PER_PAGE).enumerate() {
        let row = gi / CREATIVE_COLS;
        let col = gi % CREATIVE_COLS;
        let x = GRID_X + col * SLOT_STRIDE;
        let y = CREATIVE_GRID_Y + row * SLOT_STRIDE;
        let hovered = inv.hover_slot == Some(1000 + gi);
        let entry = &CATALOG_ITEMS[item_idx];
        canvas.fill_rect(x, y, SLOT_SIZE, SLOT_SIZE, if hovered { HUD_BTN_HOVER } else { HUD_INPUT_BG });
        canvas.draw_rect_border(x, y, SLOT_SIZE, SLOT_SIZE, 1, if hovered { HUD_CYAN } else { HUD_BORDER });
        draw_item_icon(canvas, x + 7, y + 4, 32, entry);
        let short: String = entry.short.chars().take(6).collect();
        let sw = short.len() * 6;
        canvas.draw_text_at(x + SLOT_SIZE.saturating_sub(sw) / 2, y + 36, &short, if hovered { HUD_WHITE } else { HUD_MUTED }, 1);
    }
    if items.is_empty() {
        let msg = "ARAMA SONUCU BULUNAMADI";
        canvas.draw_text_at((HUD_WIDTH - msg.len() * 6) / 2, CREATIVE_GRID_Y + 96, msg, HUD_MUTED, 1);
    }

    // 4. Alt bilgi & sayfalama
    canvas.fill_rect(24, CRAFT_DETAIL_Y, 464, CRAFT_DETAIL_H, HUD_INPUT_BG);
    canvas.draw_rect_border(24, CRAFT_DETAIL_Y, 464, CRAFT_DETAIL_H, 1, HUD_BORDER);
    let info = if let Some(h) = inv.hover_slot.and_then(|s| s.checked_sub(1000)) {
        if let Some(&item_idx) = items.get(start + h) {
            let e = &CATALOG_ITEMS[item_idx];
            format!("{} ({}) - {}  [AL: {}]", e.name, e.subtitle, e.short, inv.effective_creative_grab_count(item_idx, false))
        } else {
            format!("KATALOG: {} ESYA  |  SAYFA {}/{}", items.len(), page + 1, total_pages)
        }
    } else {
        format!("KATALOG: {} ESYA  |  SAYFA {}/{}", items.len(), page + 1, total_pages)
    };
    canvas.draw_text_at(32, CRAFT_DETAIL_Y + 12, &info, HUD_WHITE, 1);
    canvas.draw_text_at(
        32,
        CRAFT_DETAIL_Y + 32,
        "SOL TIK: SECILI MIKTAR AL  |  SAG TIK: 1 AL  |  SHIFT+TIK: CANTAYA EKLE",
        HUD_CYAN,
        1,
    );
    canvas.draw_text_at(
        32,
        CRAFT_DETAIL_Y + 48,
        "ARAMA ICIN KUTUYA TIKLA  |  TEKERLEK / < >: SAYFA",
        HUD_MUTED,
        1,
    );
    if total_pages > 1 {
        let (px, py, pw, ph) = creative_page_btn_rect(false);
        let (nx, ny, nw, nh) = creative_page_btn_rect(true);
        canvas.fill_rect(px, py, pw, ph, HUD_BTN);
        canvas.draw_rect_border(px, py, pw, ph, 1, if page > 0 { HUD_CYAN } else { HUD_BORDER });
        canvas.draw_text_at(px + 9, py + 6, "<", if page > 0 { HUD_WHITE } else { HUD_MUTED }, 1);
        canvas.fill_rect(nx, ny, nw, nh, HUD_BTN);
        canvas.draw_rect_border(nx, ny, nw, nh, 1, if page + 1 < total_pages { HUD_CYAN } else { HUD_BORDER });
        canvas.draw_text_at(nx + 9, ny + 6, ">", if page + 1 < total_pages { HUD_WHITE } else { HUD_MUTED }, 1);
        let pg = format!("{}/{}", page + 1, total_pages);
        canvas.draw_text_at(px + pw + 4, py + 6, &pg, HUD_CYAN, 1);
    }

    draw_cursor_stack_icon(canvas, inv, ext_w, ext_h, cursor_x, cursor_y);
}

/// `Tab` ile açılan 512×480 Envanter / Atölye / Creative Katalog panelini çizer.
#[allow(dead_code)]
pub fn draw_inventory_menu(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
    near_campfire: bool,
) {
    draw_inventory_menu_ex(canvas, inv, ext_w, ext_h, cursor_x, cursor_y, near_campfire, false);
}

pub fn draw_inventory_menu_ex(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
    near_campfire: bool,
    is_creative: bool,
) {
    let title = match inv.ui_tab {
        1 => "ATOLYE",
        2 if is_creative => "CREATIVE KATALOG",
        _ => "ENVANTER",
    };
    let sub = if is_creative {
        "TAB: KAPAT  |  KATALOG: ARAMA & MIKTAR  |  SHIFT+TIK: HIZLI EKLE"
    } else {
        "TAB: KAPAT  SHIFT+SOL: TASI  SHIFT+SAG: TAMIR  Q: BIRAK"
    };
    canvas.draw_panel_frame(title, Some(sub));
    draw_inventory_tabs(canvas, inv, is_creative);
    if inv.ui_tab == 2 && is_creative {
        draw_creative_catalog_tab(canvas, inv, ext_w, ext_h, cursor_x, cursor_y);
    } else if inv.ui_tab == 1 {
        draw_craft_tab(canvas, inv, near_campfire, is_creative);
    } else {
        draw_inventory_tab(canvas, inv, ext_w, ext_h, cursor_x, cursor_y, near_campfire);
    }
}

#[allow(dead_code)]
pub fn inventory_tab_hit_test(px: f32, py: f32, ext_w: u32, ext_h: u32) -> Option<u8> {
    inventory_tab_hit_test_ex(px, py, ext_w, ext_h, false)
}

pub fn inventory_tab_hit_test_ex(
    px: f32,
    py: f32,
    ext_w: u32,
    ext_h: u32,
    is_creative: bool,
) -> Option<u8> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    if ly < TAB_Y as i32 || ly >= (TAB_Y + TAB_H) as i32 {
        return None;
    }
    if is_creative {
        if (24..176).contains(&lx) {
            return Some(0);
        }
        if (180..332).contains(&lx) {
            return Some(1);
        }
        if (336..488).contains(&lx) {
            return Some(2);
        }
        return None;
    }
    if lx >= TAB_ENVANTER_X as i32 && lx < (TAB_ENVANTER_X + TAB_W) as i32 {
        return Some(0);
    }
    if lx >= TAB_CRAFT_X as i32 && lx < (TAB_CRAFT_X + TAB_W) as i32 {
        return Some(1);
    }
    None
}

pub fn craft_recipe_hit_test(
    px: f32,
    py: f32,
    ext_w: u32,
    ext_h: u32,
    recipe_count: usize,
) -> Option<usize> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    let vis_count = recipe_count.min(CRAFT_VISIBLE_ROWS);
    for ri in 0..vis_count {
        let (x, y, w, h) = craft_card_rect(ri);
        if lx >= x as i32 && lx < (x + w) as i32 && ly >= y as i32 && ly < (y + h) as i32 {
            return Some(ri);
        }
    }
    None
}

pub(crate) const fn creative_page_btn_rect(next: bool) -> (usize, usize, usize, usize) {
    let y = CRAFT_DETAIL_Y + 34;
    if next {
        (456, y, 24, 20)
    } else {
        (402, y, 24, 20)
    }
}

pub fn creative_catalog_hit_test(px: f32, py: f32, ext_w: u32, ext_h: u32) -> Option<usize> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    let grid_w = (CREATIVE_COLS * SLOT_SIZE + (CREATIVE_COLS - 1) * SLOT_GAP) as i32;
    let grid_h = (CREATIVE_ROWS * SLOT_STRIDE) as i32;
    if lx < GRID_X as i32 || lx >= GRID_X as i32 + grid_w {
        return None;
    }
    if ly < CREATIVE_GRID_Y as i32 || ly >= CREATIVE_GRID_Y as i32 + grid_h {
        return None;
    }
    let rel_x = lx - GRID_X as i32;
    let rel_y = ly - CREATIVE_GRID_Y as i32;
    let col = (rel_x / SLOT_STRIDE as i32) as usize;
    let row = (rel_y / SLOT_STRIDE as i32) as usize;
    if col >= CREATIVE_COLS
        || row >= CREATIVE_ROWS
        || (rel_x % SLOT_STRIDE as i32) >= SLOT_SIZE as i32
        || (rel_y % SLOT_STRIDE as i32) >= SLOT_SIZE as i32
    {
        return None;
    }
    Some(row * CREATIVE_COLS + col)
}

pub fn inventory_hit_test(px: f32, py: f32, ext_w: u32, ext_h: u32) -> Option<usize> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    let (ohx, ohy, ohw, ohh) = offhand_slot_rect();
    if lx >= ohx as i32 && lx < (ohx + ohw) as i32 && ly >= ohy as i32 && ly < (ohy + ohh) as i32 {
        return Some(OFFHAND_SLOT_SENTINEL);
    }
    for i in 0..ARMOR_SLOTS {
        let (ax, ay, aw, ah) = armor_slot_rect(i);
        if lx >= ax as i32 && lx < (ax + aw) as i32 && ly >= ay as i32 && ly < (ay + ah) as i32 {
            return Some(ARMOR_SLOT_SENTINEL_BASE + i);
        }
    }
    let grid_w = (9 * SLOT_SIZE + 8 * SLOT_GAP) as i32;
    if lx < GRID_X as i32 || lx >= GRID_X as i32 + grid_w {
        return None;
    }
    let rel_x = lx - GRID_X as i32;
    let col = (rel_x / SLOT_STRIDE as i32) as usize;
    if col >= 9 || (rel_x % SLOT_STRIDE as i32) >= SLOT_SIZE as i32 {
        return None;
    }
    let bp_top = BACKPACK_Y as i32;
    if ly >= bp_top && ly < bp_top + (3 * SLOT_STRIDE) as i32 {
        let rel_y = ly - bp_top;
        let row = (rel_y / SLOT_STRIDE as i32) as usize;
        if row < 3 && (rel_y % SLOT_STRIDE as i32) < SLOT_SIZE as i32 {
            return Some(INV_HOTBAR_SLOTS + row * 9 + col);
        }
        return None;
    }
    let hb_top = HOTBAR_Y as i32;
    if ly >= hb_top && ly < hb_top + SLOT_SIZE as i32 {
        return Some(col);
    }
    None
}

impl crate::MirugengApp {
    pub(crate) fn select_hotbar_slot(&mut self, slot: usize) {
        let s = slot.min(INV_HOTBAR_SLOTS - 1);
        self.inventory.active_slot = s;
        self.bow_drawing = false;
        self.bow_draw_secs = 0.0;
        self.apply_active_hotbar_item();
        self.menu_dirty = true;
    }

    pub(crate) fn apply_active_hotbar_item(&mut self) {
        self.stop_hold_mining();
        // Her eşya inşa malzemesi olarak kullanılabilir (Survival + Creative):
        // seçili eşya türü hangi malzemeye karşılık geliyorsa onunla inşa edilir ve
        // stok sınırı envanterdeki aynı eşya adedidir. Boş el / fizik aleti = kazma modu.
        self.build.drag_start = None;
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        let Some(st) = self.inventory.active_stack() else {
            self.build.active_item = None;
            self.build.eraser_mode = false;
            self.carve_size_idx = self.carve_size_idx.min(self.max_carve_size_idx());
            return;
        };
        // Kürek seçildiğinde Survival geniş kazı boyutunu otomatik aç; başka eşyaya geçince üst sınıra indir
        if self.game_mode == crate::chat::GameMode::Survival {
            match st.item {
                crate::catalog::ITEM_WOOD_SHOVEL => self.carve_size_idx = 4, // 1.00 m
                crate::catalog::ITEM_STONE_SHOVEL => self.carve_size_idx = 5, // 1.50 m
                crate::catalog::ITEM_IRON_SHOVEL => self.carve_size_idx = 6, // 2.00 m
                _ => self.carve_size_idx = self.carve_size_idx.min(self.max_carve_size_idx()),
            }
        }
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        match entry.kind {
            CatalogKind::DestroyPhysics => {
                self.build.active_item = None;
                self.build.eraser_mode = false;
            }
            CatalogKind::Block(mat) => {
                self.build.active_item = Some(st.item);
                self.build.set_material(mat);
            }
            CatalogKind::LightOrb => {
                self.build.active_item = Some(st.item);
                self.build.set_material(material::CAMPFIRE_EMBER);
            }
            CatalogKind::MirrorBlock => {
                self.build.active_item = Some(st.item);
                self.build.set_material(material::CRYSTAL);
            }
        }
    }

    pub(crate) fn toggle_inventory(&mut self) {
        self.bow_drawing = false;
        self.bow_draw_secs = 0.0;
        if self.inventory.open {
            let _ = self.close_inventory();
            return;
        }
        if self.menu_open {
            self.menu_open = false;
        }
        self.stop_hold_mining();
        self.inventory.open = true;
        self.inventory.hover_slot = None;
        self.inventory.craft_hover = None;
        self.build.paint_held = false;
        self.set_cursor_lock(false);
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    /// Envanteri kapatır; imleçteki yığın çantaya sığmazsa açık kalır ve false döner.
    pub(crate) fn close_inventory(&mut self) -> bool {
        if !self.inventory.open {
            return true;
        }
        if !self.inventory.return_cursor_to_inventory() {
            if self.inventory.ui_tab == 2 && self.game_mode == crate::chat::GameMode::Creative {
                self.inventory.cursor_stack = None;
            } else {
                self.menu_dirty = true;
                self.audio.play(crate::audio::SoundId::UiClick);
                return false;
            }
        }
        self.inventory.open = false;
        self.inventory.hover_slot = None;
        self.inventory.craft_hover = None;
        self.inventory.creative_search_focused = false;
        self.inventory.cursor_stack = None;
        self.apply_active_hotbar_item();
        self.set_cursor_lock(true);
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
        true
    }

    /// Envanter/Atölye/Creative Katalog ekranındaki tıklamayı ilgili sekmeye, tarif kartına veya slota yönlendirir.
    pub(crate) fn handle_inventory_screen_click(
        &mut self,
        ext_w: u32,
        ext_h: u32,
        right_click: bool,
        shift_held: bool,
    ) {
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if let Some(tab) = inventory_tab_hit_test_ex(
            self.cursor_pos.0,
            self.cursor_pos.1,
            ext_w,
            ext_h,
            is_creative,
        ) {
            if tab != self.inventory.ui_tab {
                // İmleçte eşya varken sekme değiştirme; ancak Creative Katalog (ui_tab == 2)
                // üzerinde envanter ızgarası görünmediği için imleçteki yığını çantaya döndür/temizle.
                if self.inventory.cursor_stack.is_some() {
                    if self.inventory.ui_tab == 2 && is_creative {
                        if !self.inventory.return_cursor_to_inventory() {
                            self.inventory.cursor_stack = None;
                        }
                    } else {
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return;
                    }
                }
                self.inventory.ui_tab = tab;
                self.inventory.hover_slot = None;
                self.inventory.craft_hover = None;
                self.inventory.creative_search_focused = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                self.menu_dirty = true;
            }
            return;
        }
        let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
        let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
        let lx = self.cursor_pos.0 as i32 - ox;
        let ly = self.cursor_pos.1 as i32 - oy;

        if self.inventory.ui_tab == 2 && is_creative {
            // Arama kutusu & temizleme `[X]`
            if lx >= CREATIVE_SEARCH_X as i32
                && lx < (CREATIVE_SEARCH_X + CREATIVE_SEARCH_W) as i32
                && ly >= CREATIVE_SEARCH_Y as i32
                && ly < (CREATIVE_SEARCH_Y + CREATIVE_SEARCH_H) as i32
            {
                if !self.inventory.creative_search.is_empty()
                    && lx >= CREATIVE_CLEAR_X as i32
                    && lx < (CREATIVE_CLEAR_X + CREATIVE_CLEAR_W) as i32
                {
                    self.inventory.clear_creative_search();
                    self.inventory.creative_search_focused = true;
                } else {
                    self.inventory.creative_search_focused = true;
                }
                self.audio.play(crate::audio::SoundId::UiClick);
                self.menu_dirty = true;
                return;
            }
            self.inventory.creative_search_focused = false;
            // Miktar seçici hapları (`1 / 16 / 64 / YIGIN / - / +`)
            for idx in 0..6usize {
                let (px, py, pw, ph) = creative_amount_pill_rect(idx);
                if lx >= px as i32 && lx < (px + pw) as i32 && ly >= py as i32 && ly < (py + ph) as i32 {
                    self.inventory.creative_grab_amount = match idx {
                        0 => 1,
                        1 => 16,
                        2 => 64,
                        3 => u32::MAX,
                        4 => {
                            let cur = if self.inventory.creative_grab_amount == u32::MAX {
                                64
                            } else {
                                self.inventory.creative_grab_amount
                            };
                            cur.saturating_sub(if cur > 64 { 16 } else if cur > 16 { 8 } else { 1 }).max(1)
                        }
                        _ => {
                            let cur = if self.inventory.creative_grab_amount == u32::MAX {
                                64
                            } else {
                                self.inventory.creative_grab_amount
                            };
                            cur.saturating_add(if cur >= 64 { 16 } else if cur >= 16 { 8 } else { 1 }).min(MAX_ITEM_STACK)
                        }
                    };
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                    return;
                }
            }
            // Sayfalama dugmeleri (`<` / `>`)
            {
                let items = creative_filtered_items(&self.inventory.creative_search);
                let total_pages = items.len().max(1).div_ceil(CREATIVE_PER_PAGE);
                if total_pages > 1 {
                    let (px, py, pw, ph) = creative_page_btn_rect(false);
                    let (nx, ny, nw, nh) = creative_page_btn_rect(true);
                    if lx >= px as i32
                        && lx < (px + pw) as i32
                        && ly >= py as i32
                        && ly < (py + ph) as i32
                    {
                        self.inventory.creative_page = self.inventory.creative_page.saturating_sub(1);
                        self.audio.play(crate::audio::SoundId::UiClick);
                        self.menu_dirty = true;
                        return;
                    }
                    if lx >= nx as i32
                        && lx < (nx + nw) as i32
                        && ly >= ny as i32
                        && ly < (ny + nh) as i32
                    {
                        self.inventory.creative_page =
                            (self.inventory.creative_page + 1).min(total_pages - 1);
                        self.audio.play(crate::audio::SoundId::UiClick);
                        self.menu_dirty = true;
                        return;
                    }
                }
            }
            // Katalog eşya tıklaması
            if let Some(gi) = creative_catalog_hit_test(self.cursor_pos.0, self.cursor_pos.1, ext_w, ext_h) {
                let items = creative_filtered_items(&self.inventory.creative_search);
                let total_pages = items.len().max(1).div_ceil(CREATIVE_PER_PAGE);
                let page = self.inventory.creative_page.min(total_pages - 1);
                if let Some(&item_idx) = items.get(page * CREATIVE_PER_PAGE + gi) {
                    let _ = shift_held;
                    let qty = self.inventory.effective_creative_grab_count(item_idx, right_click);
                    let stack = ItemStack::new(item_idx, qty);
                    let leftover = self.inventory.add_stack(stack);
                    let added = stack.count.saturating_sub(leftover.map_or(0, |r| r.count));
                    let name = CATALOG_ITEMS[item_idx].short;
                    if added > 0 {
                        self.toasts.push(format!("+{added} {name}"), HUD_CYAN);
                    } else {
                        self.toasts.push(format!("ENVANTER DOLU: {name}"), HUD_RED);
                    }
                    self.audio.play(crate::audio::SoundId::ItemPickup);
                    self.menu_dirty = true;
                }
            }
            return;
        }

        if self.inventory.ui_tab == 1 {
            for fi in 0..4usize {
                let (fx, fy, fw, fh) = craft_filter_rect(fi);
                if lx >= fx as i32
                    && lx < (fx + fw) as i32
                    && ly >= fy as i32
                    && ly < (fy + fh) as i32
                {
                    if self.inventory.craft_filter != fi as u8 {
                        self.inventory.craft_filter = fi as u8;
                        self.inventory.craft_hover = None;
                        self.inventory.craft_selected = None;
                        self.inventory.craft_scroll = 0;
                        self.audio.play(crate::audio::SoundId::UiClick);
                        self.menu_dirty = true;
                    }
                    return;
                }
            }
            let indices = filtered_recipe_indices_for_mode(
                &self.inventory,
                self.inventory.craft_filter,
                is_creative,
            );
            let max_scroll = indices.len().saturating_sub(CRAFT_VISIBLE_ROWS);
            let scroll = self.inventory.craft_scroll.min(max_scroll);
            if max_scroll > 0 {
                let (ux, uy, uw, uh) = craft_scroll_btn_rect(false);
                if lx >= ux as i32 && lx < (ux + uw) as i32 && ly >= uy as i32 && ly < (uy + uh) as i32 {
                    self.inventory.craft_scroll = scroll.saturating_sub(1);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                    return;
                }
                let (dx, dy, dw, dh) = craft_scroll_btn_rect(true);
                if lx >= dx as i32 && lx < (dx + dw) as i32 && ly >= dy as i32 && ly < (dy + dh) as i32 {
                    self.inventory.craft_scroll = (scroll + 1).min(max_scroll);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                    return;
                }
            }
            // Sağ panel [URET x1] / [MAX] butonları
            let active_ri = self
                .inventory
                .craft_selected
                .filter(|&i| indices.contains(&i))
                .or_else(|| self.inventory.craft_hover.filter(|&i| indices.contains(&i)))
                .or_else(|| indices.first().copied());
            for is_max in [false, true] {
                let (bx, by, bw, bh) = craft_action_btn_rect(is_max);
                if lx >= bx as i32 && lx < (bx + bw) as i32 && ly >= by as i32 && ly < (by + bh) as i32 {
                    self.handle_craft_click(active_ri, is_max || right_click);
                    return;
                }
            }
            // Sol liste satırları
            let hit = craft_recipe_hit_test(
                self.cursor_pos.0,
                self.cursor_pos.1,
                ext_w,
                ext_h,
                indices.len().saturating_sub(scroll),
            )
            .and_then(|vis_idx| indices.get(scroll + vis_idx).copied());
            if let Some(ri) = hit {
                if right_click || self.inventory.craft_selected == Some(ri) {
                    self.inventory.craft_selected = Some(ri);
                    self.handle_craft_click(Some(ri), right_click);
                } else {
                    self.inventory.craft_selected = Some(ri);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
            }
        } else {
            // Hızlı üretim şeridi (5 başlangıç tarifi)
            let q_ids = quick_craft_recipe_ids();
            for (qi, &ri) in q_ids.iter().enumerate() {
                let (qx, qy, qw, qh) = quick_craft_slot_rect(qi);
                if lx >= qx as i32 && lx < (qx + qw) as i32 && ly >= qy as i32 && ly < (qy + qh) as i32 {
                    self.handle_craft_click(Some(ri), right_click);
                    return;
                }
            }
            let hit =
                inventory_hit_test(self.cursor_pos.0, self.cursor_pos.1, ext_w, ext_h);
            self.handle_inventory_click(hit, right_click, shift_held);
        }
    }

    pub(crate) fn handle_inventory_click(
        &mut self,
        slot: Option<usize>,
        right_click: bool,
        shift_held: bool,
    ) {
        let Some(slot) = slot else {
            return;
        };
        if (ARMOR_SLOT_SENTINEL_BASE..ARMOR_SLOT_SENTINEL_BASE + ARMOR_SLOTS).contains(&slot) {
            let a_idx = slot - ARMOR_SLOT_SENTINEL_BASE;
            self.audio.play(crate::audio::SoundId::UiClick);
            if shift_held && !right_click {
                if let Some(st) = self.inventory.armor[a_idx].take() {
                    self.inventory.armor[a_idx] = self.inventory.add_stack(st);
                }
            } else {
                let valid = self
                    .inventory
                    .cursor_stack
                    .is_none_or(|cur| {
                        armor_info_for_item(cur.item)
                            .is_some_and(|(s, _)| s as usize == a_idx)
                    });
                if valid {
                    std::mem::swap(&mut self.inventory.armor[a_idx], &mut self.inventory.cursor_stack);
                } else {
                    self.toasts.push("BU ZIRH BU SLOTA UYMUYOR", HUD_RED);
                }
            }
            self.menu_dirty = true;
            return;
        }
        if slot == OFFHAND_SLOT_SENTINEL {
            self.audio.play(crate::audio::SoundId::UiClick);
            if shift_held && !right_click {
                if let Some(st) = self.inventory.offhand.take() {
                    self.inventory.offhand = self.inventory.add_stack(st);
                }
            } else if right_click {
                match (self.inventory.offhand, self.inventory.cursor_stack) {
                    (Some(mut st), None) => {
                        let take = st.count.div_ceil(2);
                        let rem = st.count - take;
                        self.inventory.cursor_stack = Some(ItemStack { count: take, ..st });
                        st.count = rem;
                        self.inventory.offhand = if rem > 0 { Some(st) } else { None };
                    }
                    (None, Some(mut cur)) => {
                        self.inventory.offhand = Some(ItemStack { count: 1, ..cur });
                        cur.count -= 1;
                        self.inventory.cursor_stack = if cur.count > 0 { Some(cur) } else { None };
                    }
                    (Some(mut st), Some(mut cur))
                        if st.item == cur.item && max_stack_for(st.item) > 1 && st.count < max_stack_for(st.item) =>
                    {
                        st.count += 1;
                        cur.count -= 1;
                        self.inventory.offhand = Some(st);
                        self.inventory.cursor_stack = if cur.count > 0 { Some(cur) } else { None };
                    }
                    (a, b) => {
                        self.inventory.offhand = b;
                        self.inventory.cursor_stack = a;
                    }
                }
            } else {
                match (self.inventory.offhand, self.inventory.cursor_stack) {
                    (Some(mut st), Some(mut cur)) if st.item == cur.item && max_stack_for(st.item) > 1 => {
                        let space = max_stack_for(st.item).saturating_sub(st.count);
                        let add = cur.count.min(space);
                        if add > 0 {
                            st.count += add;
                            cur.count -= add;
                            self.inventory.offhand = Some(st);
                            self.inventory.cursor_stack = if cur.count > 0 { Some(cur) } else { None };
                        } else {
                            self.inventory.offhand = Some(cur);
                            self.inventory.cursor_stack = Some(st);
                        }
                    }
                    (a, b) => {
                        self.inventory.offhand = b;
                        self.inventory.cursor_stack = a;
                    }
                }
            }
            self.apply_active_hotbar_item();
            self.menu_dirty = true;
            return;
        }
        if shift_held && right_click {
            match self.inventory.repair_tool_in_slot(slot) {
                Ok((item_idx, _)) => {
                    let name = CATALOG_ITEMS[item_idx.min(CATALOG_ITEMS.len() - 1)].name;
                    self.toasts.push(format!("TAMIR EDILDI: {name}"), HUD_GREEN);
                    self.audio.play(crate::audio::SoundId::ItemPickup);
                }
                Err(Some(mat_idx)) => {
                    let mat_name = CATALOG_ITEMS[mat_idx.min(CATALOG_ITEMS.len() - 1)].short;
                    self.toasts.push(format!("TAMIR ICIN 1 {mat_name} GEREK"), HUD_GOLD);
                    self.audio.play(crate::audio::SoundId::UiClick);
                }
                Err(None) => {
                    self.audio.play(crate::audio::SoundId::UiClick);
                }
            }
            self.menu_dirty = true;
            return;
        }
        self.audio.play(crate::audio::SoundId::UiClick);
        let active_changed = if shift_held && !right_click {
            if self
                .inventory
                .slots
                .get(slot)
                .copied()
                .flatten()
                .is_some_and(|st| armor_info_for_item(st.item).is_some())
            {
                self.inventory.equip_armor_from_slot(slot).is_some()
            } else {
                self.inventory.quick_transfer_slot(slot)
            }
        } else {
            self.inventory.click_slot(slot, right_click)
        };
        if active_changed {
            self.apply_active_hotbar_item();
        }
        self.menu_dirty = true;
    }

    /// Aktif hotbar slotunda tüketilebilir yiyecek varsa yeme animasyonunu başlatır.
    pub(crate) fn try_consume_active_food(&mut self) -> bool {
        let slot_idx = self.inventory.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let Some(st) = self.inventory.slots[slot_idx] else {
            return false;
        };
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        if entry.role != ItemRole::ConsumableFood {
            return false;
        }
        if !self.eat_state.is_eating() {
            self.eat_state.start(slot_idx, st.item);
            self.menu_dirty = true;
        }
        true
    }

    /// DestroyPhysics modunda `Q` tuşuyla aktif hotbar eşyasından 1 adet yere bırakır.
    pub(crate) fn drop_active_hotbar_item(&mut self) {
        let slot_idx = self.inventory.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let Some(st) = self.inventory.slots[slot_idx] else {
            return;
        };
        let role = CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)].role;
        let max_d = crate::catalog::max_durability_for(role);
        if max_d > 0 && st.durability < max_d {
            self.toasts.push(
                "HASARLI ALET YERE ATILAMAZ (SHIFT+SAG: TAMIR)",
                HUD_GOLD,
            );
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return;
        }
        if st.count > 1 {
            self.inventory.slots[slot_idx] = Some(ItemStack {
                item: st.item,
                count: st.count - 1,
                durability: st.durability,
            });
        } else {
            self.inventory.slots[slot_idx] = None;
            self.apply_active_hotbar_item();
        }
        let (fwd, _, _) = self.player.basis();
        let eye = self.player.eye_position();
        let drop_pos = eye + fwd * 0.9 - glam::Vec3::Y * 0.25;
        let drop_vel = fwd * 3.4 + glam::Vec3::new(0.0, 1.3, 0.0);
        let mat = material_for_item(st.item);
        self.debris.spawn_item_drop_with_durability(
            drop_pos,
            Some(drop_vel),
            mat,
            st.item,
            1,
            1.5,
            st.durability,
        );
        self.audio.play(crate::audio::SoundId::UiClick);
        self.menu_dirty = true;
    }

    /// Kırılan malzemeden envantere eşya ekler (sığmayan kısım düşer) ve HUD'u tazeler.
    pub(crate) fn grant_break_drops(&mut self, mat: u8, voxels: usize) {
        let leftover = self.inventory.grant_material(mat, voxels);
        if leftover > 0 {
            println!("[Mirugeng] Envanter dolu: {leftover} malzeme sigmadi.");
        }
        self.menu_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_item_amount_for_voxels_matches_build_scale() {
        assert_eq!(item_amount_for_voxels(0), 0);
        assert_eq!(item_amount_for_voxels(1), 1);
        assert_eq!(item_amount_for_voxels(512), 1); // 0.50 m küp = 1 eşya
        assert_eq!(item_amount_for_voxels(513), 2);
        assert_eq!(item_amount_for_voxels(4096), 8); // 1 m³ = 8 eşya
    }

    #[test]
    fn test_inventory_add_merge_and_remove_across_slots() {
        let mut inv = InventoryState::default();
        let stone = 1usize;
        let before = inv.count_item(stone);
        assert_eq!(inv.add_item(stone, 10), 0);
        assert_eq!(inv.count_item(stone), before + 10);

        // Kg kapasiteli yığın dolunca yeni slota taşmalı
        let overflow = inv.add_item(stone, 200);
        assert_eq!(overflow, 0);
        assert_eq!(inv.count_item(stone), before + 210);

        let total = inv.count_item(stone);
        assert!(inv.remove_item(stone, total / 2));
        assert_eq!(inv.count_item(stone), total - total / 2);
        assert!(!inv.remove_item(stone, total + 100));
    }

    #[test]
    fn test_inventory_click_move_swap_split_and_return_cursor() {
        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        inv.slots[0] = Some(ItemStack::new(1, 20));
        inv.slots[9] = Some(ItemStack::new(2, 10));

        // Sol tık: aktif slottaki yığını al (aktif eşya değişti), boş slota bırak
        assert!(inv.click_slot(0, false));
        assert_eq!(inv.cursor_stack, Some(ItemStack::new(1, 20)));
        assert!(inv.slots[0].is_none());
        inv.click_slot(10, false);
        assert_eq!(inv.slots[10], Some(ItemStack::new(1, 20)));
        assert!(inv.cursor_stack.is_none());

        // Sağ tık: yığının yarısını ayır
        inv.click_slot(9, true);
        assert_eq!(inv.cursor_stack, Some(ItemStack::new(2, 5)));
        assert_eq!(inv.slots[9], Some(ItemStack::new(2, 5)));

        // Farklı türle sol tık -> takas
        inv.click_slot(10, false);
        assert_eq!(inv.cursor_stack, Some(ItemStack::new(1, 20)));
        assert_eq!(inv.slots[10], Some(ItemStack::new(2, 5)));

        // Kapatmadan önce imleçteki yığın çantaya dönmeli
        assert!(inv.return_cursor_to_inventory());
        assert!(inv.cursor_stack.is_none());
        assert_eq!(inv.count_item(1), 20);
        assert_eq!(inv.count_item(2), 10);
    }

    #[test]
    fn test_return_cursor_preserves_tool_durability() {
        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        inv.cursor_stack = Some(ItemStack {
            item: crate::catalog::ITEM_STONE_AXE,
            count: 1,
            durability: 17,
        });
        assert!(inv.return_cursor_to_inventory());
        assert!(inv.cursor_stack.is_none());
        let found = inv
            .slots
            .iter()
            .flatten()
            .find(|s| s.item == crate::catalog::ITEM_STONE_AXE)
            .expect("balta envantere donmeli");
        assert_eq!(found.durability, 17);
    }

    #[test]
    fn test_slot_capacity_is_mass_based_not_fixed_64() {
        let stone = 1usize;
        let wood = 2usize;
        let snow = 8usize;
        let dirt = 5usize;
        // Yığın sınırı 200 yerine 1000'e çıktı.
        for item in [stone, wood, snow, dirt] {
            let stack = max_stack_for(item);
            assert_eq!(
                stack, MAX_ITEM_STACK,
                "item {item} yigin siniri 1000 olmali: {stack}"
            );
            let st = ItemStack::new(item, stack);
            assert!(slot_mass_kg(st) <= INV_SLOT_CAPACITY_KG + 1e-3);
        }
        // DestroyPhysics aleti istiflenmez
        assert_eq!(max_stack_for(0), 1);
        // Başlangıç envanteri kg sınırlarını aşmamalı
        let inv = InventoryState::default();
        for st in inv.slots.iter().flatten() {
            assert!(slot_mass_kg(*st) <= INV_SLOT_CAPACITY_KG + 1e-3);
        }
    }

    #[test]
    fn test_inventory_material_roundtrip_and_consumption() {
        assert_eq!(item_for_material(material::CAMPFIRE_EMBER), Some(10));
        assert_eq!(item_for_material(material::CRYSTAL), Some(11));
        assert_eq!(item_for_material(material::WATER), None);
        // Çimen kırılınca toprak değil çimen eşyası dönmeli (inşa ile simetrik).
        assert_eq!(
            item_for_material(material::GRASS),
            Some(6),
            "GRASS -> CIMEN esyasi donmeli"
        );

        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        let wood = item_for_material(material::WOOD).unwrap();
        inv.grant_material(material::WOOD, 4096);
        assert_eq!(inv.count_item(wood), 8); // 1 m³ = 8 eşya
        assert!(inv.remove_item(wood, 4));
        assert_eq!(inv.count_item(wood), 4);
        assert!(!inv.remove_item(wood, 5));
        assert_eq!(inv.count_item(wood), 4);
    }

    #[test]
    fn test_build_consume_and_break_grant_are_exactly_symmetric() {
        let mut inv = InventoryState::empty();
        let item = 6usize; // CIMEN
        inv.add_item(item, 2); // 1024 voxel
        assert_eq!(inv.total_voxels_for_item(item), 1024);
        // 100 voxel harca: 1 tam eşya gider, 412 voxel artık havuzda kalır.
        assert!(inv.consume_voxels_from_item(item, 100));
        assert_eq!(inv.count_item(item), 1);
        assert_eq!(inv.voxel_remainder[item], 412);
        assert_eq!(inv.total_voxels_for_item(item), 924);
        assert!(!inv.consume_voxels_from_item(item, 925));
        // Aynı 100 voxeli kırınca (parça parça 10 x 10 olsa bile) tam 2 eşyaya döner.
        for _ in 0..10 {
            inv.grant_voxels_to_item(item, 10);
        }
        assert_eq!(inv.count_item(item), 2);
        assert_eq!(inv.voxel_remainder[item], 0);
        assert_eq!(inv.total_voxels_for_item(item), 1024);
    }

    #[test]
    fn test_shift_click_quick_transfer_between_hotbar_and_backpack() {
        let mut inv = InventoryState::empty();
        inv.active_slot = 0;
        inv.slots[0] = Some(ItemStack::new(1, 30)); // Hotbar 0: Stone x30
        inv.slots[9] = Some(ItemStack::new(1, 20)); // Backpack 9: Stone x20

        // Hotbar -> Backpack: mevcut yığınla birleşmeli ve aktif slot değişmeli
        assert!(inv.quick_transfer_slot(0));
        assert!(inv.slots[0].is_none());
        assert_eq!(inv.slots[9], Some(ItemStack::new(1, 50)));

        // Backpack -> Hotbar: boş slot 0'a geri taşınmalı ve aktif slot tekrar değişmeli
        assert!(inv.quick_transfer_slot(9));
        assert!(inv.slots[9].is_none());
        assert_eq!(inv.slots[0], Some(ItemStack::new(1, 50)));
    }

    #[test]
    fn test_craft_tab_recipes_fit_inside_hud_height() {
        for filter in 0..4u8 {
            let indices = filtered_recipe_indices(filter);
            assert!(!indices.is_empty(), "kategori {filter} bos olmamali");
            let vis = indices.len().min(CRAFT_VISIBLE_ROWS);
            for i in 0..vis {
                let (x, y, w, h) = craft_card_rect(i);
                assert!(x + w <= CRAFT_PANEL_X, "satir {i} birlestirme paneline tasiyor");
                assert!(
                    y + h <= CRAFT_DETAIL_Y,
                    "filter {filter} satir {i} detay kartina tasiyor: {}",
                    y + h
                );
                let cx = (x + w / 2) as f32;
                let cy = (y + h / 2) as f32;
                assert_eq!(
                    craft_recipe_hit_test(cx, cy, HUD_WIDTH as u32, HUD_HEIGHT as u32, vis),
                    Some(i)
                );
                for j in (i + 1)..vis {
                    let (x2, y2, w2, h2) = craft_card_rect(j);
                    let overlap = x < x2 + w2 && x + w > x2 && y < y2 + h2 && y + h > y2;
                    assert!(!overlap, "satir {i} ve {j} cakisiyor");
                }
            }
        }
    }

    #[test]
    fn test_creative_search_and_grab_amount_logic() {
        let mut inv = InventoryState::empty();
        assert_eq!(creative_filtered_items("").len(), CATALOG_ITEMS.len());
        let stone_hits = creative_filtered_items("tas");
        assert!(stone_hits.contains(&1));
        inv.push_creative_search_char('k');
        inv.push_creative_search_char('a');
        inv.push_creative_search_char('z');
        assert_eq!(inv.creative_search, "KAZ");
        inv.pop_creative_search_char();
        assert_eq!(inv.creative_search, "KA");
        inv.clear_creative_search();
        assert!(inv.creative_search.is_empty());

        inv.creative_grab_amount = 16;
        assert_eq!(inv.effective_creative_grab_count(1, false), 16);
        assert_eq!(inv.effective_creative_grab_count(1, true), 1);
        inv.creative_grab_amount = u32::MAX;
        assert_eq!(inv.effective_creative_grab_count(1, false), max_stack_for(1));
    }

    #[test]
    fn test_format_compact_count_and_high_voxel_stack() {
        assert_eq!(format_compact_count(512), "512");
        assert_eq!(format_compact_count(12_200), "12.2K");
        assert_eq!(format_compact_count(14_000), "14K");
        assert_eq!(format_compact_count(42_500), "42.5K");
        assert_eq!(format_compact_count(1_500_000), "1.5M");

        let st = ItemStack::new(1, 25_000);
        assert_eq!(st.count, 25_000);
        assert_eq!(format_stack_badge(st, 0), "25K");
        assert_eq!(format_stack_badge(ItemStack::new(0, 1), 0), "");
    }

    #[test]
    fn test_tool_durability_init_damage_and_break() {
        let axe = ItemStack::new(crate::catalog::ITEM_WOOD_AXE, 1);
        assert_eq!(axe.durability, 40);
        let stone_pick = ItemStack::new(crate::catalog::ITEM_STONE_PICKAXE, 1);
        assert_eq!(stone_pick.durability, 96);
        let block = ItemStack::new(1, 5);
        assert_eq!(block.durability, 0);

        let mut inv = InventoryState::empty();
        inv.active_slot = 0;
        // Boş slotta no-op
        assert_eq!(inv.damage_active_tool(1), None);
        // Blok slotta no-op
        inv.slots[0] = Some(block);
        assert_eq!(inv.damage_active_tool(1), None);
        assert_eq!(inv.slots[0].unwrap().count, 5);
        // Alet aşınır ve 0'a inince kırılır
        inv.slots[0] = Some(ItemStack {
            item: crate::catalog::ITEM_WOOD_AXE,
            count: 1,
            durability: 2,
        });
        assert_eq!(inv.damage_active_tool(1), None);
        assert_eq!(inv.slots[0].unwrap().durability, 1);
        assert_eq!(inv.damage_active_tool(1), Some(crate::catalog::ITEM_WOOD_AXE));
        assert!(inv.slots[0].is_none());
    }

    #[test]
    fn test_faz1_items_stack_mass_and_helpers() {
        for id in [
            crate::catalog::ITEM_CHEST,
            crate::catalog::ITEM_WORKBENCH,
            crate::catalog::ITEM_BANDAGE,
            crate::catalog::ITEM_LEATHER_VEST,
        ] {
            assert!(!is_voxel_block_item(id), "item {id} voksel blok olmamali");
        }
        assert_eq!(max_stack_for(crate::catalog::ITEM_CHEST), 16);
        assert_eq!(max_stack_for(crate::catalog::ITEM_WORKBENCH), 16);
        assert_eq!(max_stack_for(crate::catalog::ITEM_BANDAGE), 16);
        assert_eq!(max_stack_for(crate::catalog::ITEM_LEATHER_VEST), 1);

        assert!((unit_mass_kg(crate::catalog::ITEM_CHEST) - 4.0).abs() < 1e-4);
        assert!((unit_mass_kg(crate::catalog::ITEM_WORKBENCH) - 3.5).abs() < 1e-4);
        assert!((unit_mass_kg(crate::catalog::ITEM_BANDAGE) - 0.1).abs() < 1e-4);
        assert!((unit_mass_kg(crate::catalog::ITEM_LEATHER_VEST) - 1.8).abs() < 1e-4);

        assert!(is_bandage_item(crate::catalog::ITEM_BANDAGE));
        assert!(!is_bandage_item(crate::catalog::ITEM_BERRY));
        assert!(is_leather_vest_item(crate::catalog::ITEM_LEATHER_VEST));
        assert!(!is_leather_vest_item(crate::catalog::ITEM_CHEST));

        let mut inv = InventoryState::empty();
        assert!(!inventory_has_item(&inv, crate::catalog::ITEM_BANDAGE));
        inv.add_item(crate::catalog::ITEM_BANDAGE, 3);
        assert!(inventory_has_item(&inv, crate::catalog::ITEM_BANDAGE));
        assert_eq!(
            format_stack_badge(ItemStack::new(crate::catalog::ITEM_BANDAGE, 3), 0),
            "3"
        );
        assert_eq!(
            format_stack_badge(ItemStack::new(crate::catalog::ITEM_LEATHER_VEST, 1), 0),
            ""
        );

        assert_eq!(damage_reduction_ratio(false), 0.0);
        assert!((damage_reduction_ratio(true) - LEATHER_VEST_DAMAGE_REDUCTION).abs() < 1e-6);
        assert!((inv.effective_carry_limit_kg(false) - INV_SLOT_CAPACITY_KG).abs() < 1e-3);
        assert!(
            (inv.effective_carry_limit_kg(true) - INV_SLOT_CAPACITY_KG * LEATHER_VEST_CARRY_BONUS)
                .abs()
                < 1e-2
        );
    }

    #[test]
    fn test_swap_offhand_preserves_durability_and_count() {
        let mut inv = InventoryState::empty();
        inv.active_slot = 2;
        assert!(!inv.swap_offhand());
        assert!(inv.offhand_stack().is_none());

        let tool = ItemStack {
            item: crate::catalog::ITEM_STONE_PICKAXE,
            count: 1,
            durability: 31,
        };
        let torch = ItemStack {
            item: 10,
            count: 12,
            durability: 0,
        };
        inv.slots[2] = Some(tool);
        assert!(inv.swap_offhand());
        assert_eq!(inv.offhand_stack(), Some(tool));
        assert!(inv.slots[2].is_none());

        inv.slots[2] = Some(torch);
        assert!(inv.swap_offhand());
        assert_eq!(inv.offhand_stack(), Some(torch));
        assert_eq!(inv.slots[2], Some(tool));
    }

    #[test]
    fn test_discover_item_bitmask_and_bounds() {
        let mut inv = InventoryState::empty();
        assert!(!inv.is_item_discovered(1));
        assert!(!inv.is_item_discovered(84));
        inv.discover_item(1);
        inv.discover_item(63);
        inv.discover_item(84);
        inv.discover_item(128); // out of u128 range -> ignored safely
        assert!(inv.is_item_discovered(1));
        assert!(inv.is_item_discovered(63));
        assert!(inv.is_item_discovered(84));
        assert!(!inv.is_item_discovered(128));
        assert!(!inv.is_item_discovered(2));

        inv.add_item(5, 3);
        assert!(inv.is_item_discovered(5));
    }

    #[test]
    fn test_armor_equip_stats_and_wear() {
        let mut inv = InventoryState::empty();
        inv.slots[0] = Some(ItemStack::new(crate::catalog::ITEM_CRYSTAL_HELMET, 1));
        inv.slots[1] = Some(ItemStack::new(crate::catalog::ITEM_CRYSTAL_CHESTPLATE, 1));
        inv.slots[2] = Some(ItemStack::new(crate::catalog::ITEM_CRYSTAL_LEGGINGS, 1));
        inv.slots[3] = Some(ItemStack::new(crate::catalog::ITEM_CRYSTAL_BOOTS, 1));
        for s in 0..4 {
            assert!(inv.equip_armor_from_slot(s).is_some());
        }
        let st = inv.armor_stats(false);
        assert!((st.damage_reduction - 0.76).abs() < 1e-4);
        assert_eq!(st.cold_insulation_c, 8);
        assert!((st.speed_bonus_mult - 1.12).abs() < 1e-4);
        assert!((st.carry_bonus_mult - 1.10).abs() < 1e-4);

        // Durability wear breaks item at 0
        if let Some(h) = inv.armor[0].as_mut() {
            h.durability = 2;
        }
        assert!(inv.wear_equipped_armor(1).is_empty());
        let broken = inv.wear_equipped_armor(1);
        assert_eq!(broken, vec![crate::catalog::ITEM_CRYSTAL_HELMET]);
        assert!(inv.armor[0].is_none());
    }

    #[test]
    fn test_cave_block_items_and_carry_speed_penalty() {
        assert_eq!(
            item_for_material(material::DEEPSLATE),
            Some(crate::catalog::ITEM_DEEPSLATE_BLOCK)
        );
        assert_eq!(
            item_for_material(material::DRIPSTONE),
            Some(crate::catalog::ITEM_DRIPSTONE_BLOCK)
        );
        assert_eq!(
            item_for_material(material::GLOW_MUSHROOM),
            Some(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK)
        );

        let mut inv = InventoryState::empty();
        // Fill past BASE_HUD_CARRY_KG (120.0 kg) with stone blocks
        let stone_item = item_for_material(material::STONE).unwrap();
        let per_stone = unit_mass_kg(stone_item);
        let count_each = (35.0 / per_stone).ceil() as u32;
        for s in 0..4 {
            inv.slots[s] = Some(ItemStack::new(stone_item, count_each));
        }
        let total = inv.total_carry_kg();
        assert!(total > crate::gameplay_hud::BASE_HUD_CARRY_KG);
        let penalty_bare = inv.carry_speed_penalty(false);
        assert!(penalty_bare < 1.0 && penalty_bare >= 0.78);

        // Leather Chestplate grants carry bonus and reduces encumbrance penalty
        inv.armor[1] = Some(ItemStack::new(crate::catalog::ITEM_LEATHER_VEST, 1));
        let penalty_vest = inv.carry_speed_penalty(false);
        assert!(penalty_vest > penalty_bare);
    }

    #[test]
    fn test_repair_slot_item_partial_full_and_non_durable() {
        let mut inv = InventoryState::empty();
        // Empty slot -> false
        assert!(!inv.repair_slot_item(0, 0.5));
        // Out of bounds slot -> false
        assert!(!inv.repair_slot_item(INV_TOTAL_SLOTS, 0.5));

        // Non-durable item (stone) -> false
        inv.slots[0] = Some(ItemStack::new(1, 10));
        assert!(!inv.repair_slot_item(0, 0.5));

        // Durable tool at full durability -> false
        let pick_item = crate::catalog::ITEM_STONE_PICKAXE;
        let max_d = crate::catalog::max_durability_for(CATALOG_ITEMS[pick_item].role);
        assert!(max_d > 0);
        inv.slots[1] = Some(ItemStack::new(pick_item, 1));
        assert!(!inv.repair_slot_item(1, 0.5));

        // Partial repair restores rounded fraction
        inv.slots[1].as_mut().unwrap().durability = 10;
        let expected_restore = (max_d as f32 * 0.25).round() as u16;
        assert!(inv.repair_slot_item(1, 0.25));
        assert_eq!(
            inv.slots[1].unwrap().durability,
            (10 + expected_restore).min(max_d)
        );

        // Full / over-repair clamps to max_durability
        assert!(inv.repair_slot_item(1, 1.5));
        assert_eq!(inv.slots[1].unwrap().durability, max_d);
    }
}
