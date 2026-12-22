//! 36 slotlu Envanter (9 hotbar + 27 çanta): yığın birleştirme, taşıma/bölme,
//! blok kırma ganimeti ve inşa malzeme tüketimi. `DebugHudCanvas` üzerine çizilir.

use mirugeng_render::hud::{
    DebugHudCanvas, HUD_BG, HUD_BORDER, HUD_BTN, HUD_BTN_HOVER, HUD_CYAN, HUD_GOLD, HUD_GREEN,
    HUD_HEIGHT, HUD_INPUT_BG, HUD_MUTED, HUD_RED, HUD_WHITE, HUD_WIDTH,
};
use mirugeng_voxel::material;

use crate::catalog::{draw_item_icon, CatalogCategory, CatalogKind, ItemRole, CATALOG_ITEMS};
use crate::ui_menu::{HUD_BADGE_GREEN, HUD_BADGE_MUTED, HUD_TAB_AMBER};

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

/// Eşya mikro-voksel tabanlı inşa bloğu mu (hotbar'da ham voksel `12.2K` formatında gösterilir)?
pub fn is_voxel_block_item(item_idx: usize) -> bool {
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

/// Slot rozet metni: bloklarda ham mikro-voksel (`12.2K`), aletlerde boş, yiyeceklerde düz adet.
pub fn format_stack_badge(st: ItemStack, extra_voxels: u64) -> String {
    if is_voxel_block_item(st.item) {
        let vox = st.count as u64 * INV_VOXELS_PER_ITEM + extra_voxels;
        format_compact_count(vox)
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
pub(crate) const CRAFT_COLS: usize = 2;
pub(crate) const CRAFT_COL_GAP: usize = 10;
pub(crate) const CRAFT_X: usize = TAB_ENVANTER_X;
pub(crate) const CRAFT_FILTER_Y: usize = 84;
pub(crate) const CRAFT_FILTER_H: usize = 16;
pub(crate) const CRAFT_Y: usize = 106;
pub(crate) const CRAFT_W: usize = TAB_W;
pub(crate) const CRAFT_H: usize = 36;
pub(crate) const CRAFT_ROW_GAP: usize = 5;
pub(crate) const CRAFT_STRIDE_X: usize = CRAFT_W + CRAFT_COL_GAP;
pub(crate) const CRAFT_STRIDE_Y: usize = CRAFT_H + CRAFT_ROW_GAP;
pub(crate) const CRAFT_DETAIL_Y: usize = 398;
pub(crate) const CRAFT_DETAIL_H: usize = 66;

pub(crate) fn craft_filter_rect(idx: usize) -> (usize, usize, usize, usize) {
    let total_w = CRAFT_COLS * CRAFT_W + (CRAFT_COLS - 1) * CRAFT_COL_GAP;
    let gap = 6usize;
    let w = (total_w - gap * 2) / 3;
    let x = CRAFT_X + idx * (w + gap);
    (x, CRAFT_FILTER_Y, w, CRAFT_FILTER_H)
}

pub(crate) fn filtered_recipe_indices(filter: u8) -> Vec<usize> {
    let cat = match filter {
        0 => crate::crafting::RecipeCategory::Tools,
        1 => crate::crafting::RecipeCategory::Survival,
        _ => crate::crafting::RecipeCategory::Building,
    };
    crate::crafting::RECIPES
        .iter()
        .enumerate()
        .filter_map(|(i, r)| (r.category == cat).then_some(i))
        .collect()
}

/// Tek kaynak: hem çizim (`draw_craft_tab`) hem tıklama/hover (`craft_recipe_hit_test`)
/// için tarif kartı dikdörtgeni `(x, y, w, h)`.
pub(crate) const fn craft_card_rect(ri: usize) -> (usize, usize, usize, usize) {
    let col = ri % CRAFT_COLS;
    let row = ri / CRAFT_COLS;
    let x = CRAFT_X + col * CRAFT_STRIDE_X;
    let y = CRAFT_Y + row * CRAFT_STRIDE_Y;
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
        | ItemRole::IronSword => return 3.5,
        ItemRole::ConsumableFood => return 0.25,
        ItemRole::WaterBucket => return 4.0,
        ItemRole::Standard => {}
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
            | ItemRole::WaterBucket => return 1,
            ItemRole::Standard => {
                if item_idx == crate::catalog::ITEM_IRON_INGOT {
                    return 64;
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
        ItemRole::ConsumableFood => return material::RED_FLOWER,
        ItemRole::WaterBucket => return material::WATER,
        ItemRole::Standard => {}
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
        material::AIR | material::WATER => None,
        material::COAL_ORE => Some(crate::catalog::ITEM_COAL),
        material::IRON_ORE => Some(crate::catalog::ITEM_IRON_ORE),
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
    /// 0 = ENVANTER, 1 = ATOLYE
    pub ui_tab: u8,
    pub hover_slot: Option<usize>,
    pub craft_hover: Option<usize>,
    /// 0 = ALETLER, 1 = HAYATTA KALMA, 2 = YAPI
    pub craft_filter: u8,
    /// Envanter açıkken imleçte taşınan yığın.
    pub cursor_stack: Option<ItemStack>,
    /// Eşya başına 512'ye tamamlanmayan artık voxel (0..511). İnşa harcaması ve kırma
    /// kazancı aynı havuzu kullandığı için koy-geri kır döngüsü birebir simetriktir.
    pub voxel_remainder: [u16; CATALOG_ITEMS.len()],
}

impl Default for InventoryState {
    fn default() -> Self {
        let mut inv = Self::empty();
        // Başlangıç / test yükü: hotbar'da bol inşa malzemesi (özellikle TAŞ 1000 adet).
        // 0=YIKIM, 1=TAS, 2=AHSAP, 3=KIZIL KUMTASI, 4=BAZALT, 5=TOPRAK, 6=CIMEN,
        // 7=KUM, 8=KAR, 9=BUZ, 10=ISIK KURESI, 11=AYNA, 12=PRIZMA
        let hotbar_items: [usize; 9] = [1, 5, 2, 6, 7, 8, 9, 3, 4];
        for (slot, &item) in hotbar_items.iter().enumerate() {
            inv.slots[slot] = Some(ItemStack::new(item, max_stack_for(item)));
        }
        let extras: [usize; 4] = [10, 11, 12, 0];
        for (i, &item) in extras.iter().enumerate() {
            inv.slots[INV_HOTBAR_SLOTS + i] =
                Some(ItemStack::new(item, max_stack_for(item)));
        }
        inv
    }
}

impl InventoryState {
    pub fn empty() -> Self {
        Self {
            slots: [None; INV_TOTAL_SLOTS],
            active_slot: 0,
            open: false,
            ui_tab: 0,
            hover_slot: None,
            craft_hover: None,
            craft_filter: 0,
            cursor_stack: None,
            voxel_remainder: [0; CATALOG_ITEMS.len()],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn clear(&mut self) {
        self.slots.fill(None);
        self.voxel_remainder.fill(0);
        self.cursor_stack = None;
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
        let max_stack = max_stack_for(item_idx);
        for slot in self.slots.iter_mut() {
            let Some(st) = slot else { continue };
            if st.item == item_idx && st.count < max_stack {
                let room = max_stack - st.count;
                let put = room.min(count);
                st.count += put;
                count -= put;
                if count == 0 {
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
                    return 0;
                }
            }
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
        // Alet dayanıklılık çubuğu (yalnızca hasar almış aletlerde görünür).
        let max_dur = crate::catalog::max_durability_for(entry.role);
        if st.durability > 0 && st.durability < max_dur {
            let dfrac = (st.durability as f32 / max_dur as f32).clamp(0.0, 1.0);
            let dw_total = SLOT_SIZE - 12;
            let dx = x + 4;
            let dy = y + SLOT_SIZE - 4;
            canvas.fill_rect(dx, dy, dw_total, 2, HUD_INPUT_BG);
            let dw = ((dw_total as f32) * dfrac).round().clamp(1.0, dw_total as f32) as usize;
            let dcol = if dfrac <= 0.25 {
                HUD_RED
            } else if dfrac <= 0.55 {
                HUD_GOLD
            } else {
                HUD_GREEN
            };
            canvas.fill_rect(dx, dy, dw, 2, dcol);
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

    // Üstte sade seçili eşya & mod etiketi (bloklarda ham voksel miktarı `12.2K VOX`)
    let banner = match inv.active_stack() {
        Some(st) => {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            if is_voxel_block_item(st.item) {
                let total_v = inv.total_voxels_for_item(st.item);
                format!(
                    "{} | {} ({} VOX)",
                    mode_label,
                    entry.name,
                    format_compact_count(total_v)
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

        // Yarı-saydam koyu kutu + ince çerçeve
        canvas.fill_rect(sx, y0, slot_w, slot_h, if is_act { HUD_BTN_HOVER } else { HUD_BG });
        canvas.draw_rect_border(sx, y0, slot_w, slot_h, 1, HUD_BORDER);

        // Aktif slotta 2. görseldeki gibi beyaz köşe braketleri + alt vurgu çizgisi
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
            canvas.fill_rect(sx + 8, y0 + slot_h + 3, slot_w - 16, 2, HUD_WHITE);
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
            draw_item_icon(canvas, sx + (slot_w - 20) / 2, y0 + 11, 20, entry);
            let extra_v = inv.voxel_remainder.get(st.item).copied().unwrap_or(0) as u64;
            let cs = format_stack_badge(st, extra_v);
            if !cs.is_empty() {
                let cx = sx + slot_w.saturating_sub(cs.chars().count() * 6 + 2);
                canvas.draw_text_at(cx, y0 + slot_h - 10, &cs, HUD_WHITE, 1);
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

fn draw_inventory_tabs(canvas: &mut DebugHudCanvas, inv: &InventoryState) {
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

fn draw_inventory_tab(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
) {
    canvas.draw_text_at(GRID_X, BACKPACK_Y - 16, "CANTASI", HUD_MUTED, 1);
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

    canvas.fill_rect(GRID_X, HOTBAR_Y - 24, 9 * SLOT_SIZE + 8 * SLOT_GAP, 1, HUD_BORDER);
    canvas.draw_text_at(GRID_X, HOTBAR_Y - 17, "HOTBAR (1-9)", HUD_MUTED, 1);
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

    let info_y = HOTBAR_Y + SLOT_SIZE + 14;
    let info = if let Some(st) = inv.cursor_stack {
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        let amt = if is_voxel_block_item(st.item) {
            format!("{} VOX", format_compact_count(st.count as u64 * INV_VOXELS_PER_ITEM))
        } else {
            format!("x{}", st.count)
        };
        format!("ELINDE: {} {} ({:.0} KG)", entry.name, amt, slot_mass_kg(st))
    } else if let Some(idx) = inv.hover_slot {
        if let Some(st) = inv.slots[idx] {
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            let cat = match entry.category {
                CatalogCategory::Tools => "ALET",
                CatalogCategory::Blocks => "BLOK",
                CatalogCategory::Special => "OZEL",
                CatalogCategory::Consumables => "YEMEK",
            };
            let amt = if is_voxel_block_item(st.item) {
                format!("{} VOX", format_compact_count(st.count as u64 * INV_VOXELS_PER_ITEM))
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
        "".to_string()
    };
    if !info.is_empty() {
        canvas.draw_text_at(GRID_X, info_y, &info, HUD_WHITE, 1);
    }
    let total_mass_kg: f32 = inv.slots.iter().flatten().map(|&st| slot_mass_kg(st)).sum();
    let grid_w = 9 * SLOT_SIZE + 8 * SLOT_GAP;
    canvas.fill_rect(GRID_X, HUD_HEIGHT - 36, grid_w, 1, HUD_BORDER);
    let status = format!(
        "{:.0} KG  |  SHIFT+TIK: TASI  |  Q: BIRAK  |  TAB: KAPAT",
        total_mass_kg
    );
    canvas.draw_text_at(GRID_X, HUD_HEIGHT - 28, &status, HUD_MUTED, 1);

    // İmleçte taşınan yığını fare konumunda küçük ikonla göster.
    if let Some(st) = inv.cursor_stack {
        let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
        let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
        let lx = cursor_x as i32 - ox - 14;
        let ly = cursor_y as i32 - oy - 14;
        if lx >= 0 && ly >= 0 && lx + 28 < HUD_WIDTH as i32 && ly + 28 < HUD_HEIGHT as i32 {
            let ux = lx as usize;
            let uy = ly as usize;
            canvas.fill_rect(ux, uy, 28, 28, HUD_INPUT_BG);
            canvas.draw_rect_border(ux, uy, 28, 28, 1, HUD_CYAN);
            let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
            draw_item_icon(canvas, ux + 2, uy + 2, 24, entry);
        }
    }
}

fn draw_craft_tab(canvas: &mut DebugHudCanvas, inv: &InventoryState, near_campfire: bool) {
    let mut total_mass_kg = 0.0f32;
    for item_idx in 0..CATALOG_ITEMS.len() {
        let count = inv.count_item(item_idx);
        if count > 0 {
            total_mass_kg += unit_mass_kg(item_idx) * count as f32;
        }
    }

    let total_filter_w = CRAFT_COLS * CRAFT_W + (CRAFT_COLS - 1) * CRAFT_COL_GAP;
    canvas.fill_rect(CRAFT_X, CRAFT_FILTER_Y + CRAFT_FILTER_H - 1, total_filter_w, 1, HUD_BORDER);
    let filter_labels = [
        format!("ALETLER ({})", filtered_recipe_indices(0).len()),
        format!("HAYATTA KALMA ({})", filtered_recipe_indices(1).len()),
        format!("YAPI ({})", filtered_recipe_indices(2).len()),
    ];
    for (fi, label) in filter_labels.iter().enumerate() {
        let (fx, fy, fw, fh) = craft_filter_rect(fi);
        let active = inv.craft_filter as usize == fi;
        if active {
            canvas.fill_rect(fx, fy + fh - 2, fw, 2, HUD_GOLD);
        }
        let tx = fx + fw.saturating_sub(label.len() * 6) / 2;
        canvas.draw_text_at(tx, fy + 4, label, if active { HUD_WHITE } else { HUD_MUTED }, 1);
    }

    let indices = filtered_recipe_indices(inv.craft_filter);
    for (vis_idx, &ri) in indices.iter().enumerate() {
        let recipe = &crate::crafting::RECIPES[ri];
        let (x, y, w, h) = craft_card_rect(vis_idx);
        let hover = inv.craft_hover == Some(ri);
        let has_inputs = inv.can_craft(ri);
        let max_crafts = inv.recipe_max_crafts(ri);
        let needs_fire = recipe.requires_campfire && !near_campfire;
        let craftable = max_crafts > 0 && !needs_fire;
        let inv_full = has_inputs && max_crafts == 0 && !needs_fire;
        let bg = if hover {
            HUD_BTN_HOVER
        } else if craftable {
            HUD_BTN
        } else {
            HUD_INPUT_BG
        };
        canvas.fill_rect(x, y, w, h, bg);
        canvas.draw_rect_border(x, y, w, h, 1, if hover { HUD_GOLD } else { HUD_BORDER });
        // Sol kenar 3px durum şeridi (yalnızca üretilebilir veya dolu kartlarda)
        if craftable {
            canvas.fill_rect(x + 1, y + 1, 3, h.saturating_sub(2), HUD_GREEN);
        } else if needs_fire {
            canvas.fill_rect(x + 1, y + 1, 3, h.saturating_sub(2), HUD_RED);
        } else if inv_full {
            canvas.fill_rect(x + 1, y + 1, 3, h.saturating_sub(2), HUD_GOLD);
        }
        // Gömülü ikon kuyusu
        canvas.fill_rect(x + 7, y + 5, 28, 28, HUD_INPUT_BG);
        canvas.draw_rect_border(x + 7, y + 5, 28, 28, 1, HUD_BORDER);
        let out_entry = &CATALOG_ITEMS[recipe.output];
        draw_item_icon(canvas, x + 9, y + 7, 24, out_entry);

        let (badge, badge_bg, badge_fg, badge_w) = if needs_fire {
            ("ATES GEREK", HUD_BADGE_MUTED, HUD_RED, 66usize)
        } else if craftable {
            ("URET", HUD_BADGE_GREEN, HUD_WHITE, 36usize)
        } else if inv_full {
            ("DOLU", HUD_TAB_AMBER, HUD_GOLD, 36usize)
        } else {
            ("EKSIK", HUD_BADGE_MUTED, HUD_MUTED, 38usize)
        };
        let badge_h = 15usize;
        let bx = x + w.saturating_sub(badge_w + 6);
        let by = y + (h.saturating_sub(badge_h)) / 2;
        canvas.fill_rect(bx, by, badge_w, badge_h, badge_bg);
        let btx = bx + badge_w.saturating_sub(badge.len() * 6) / 2;
        canvas.draw_text_at(btx, by + 4, badge, badge_fg, 1);

        let title_x = x + 41;
        let max_title_px = bx.saturating_sub(title_x + 5);
        let max_chars = (max_title_px / 6).max(1);
        let raw_title = format!("{} x{}", recipe.name, recipe.output_count);
        let title: String = if raw_title.chars().count() > max_chars {
            raw_title.chars().take(max_chars).collect()
        } else {
            raw_title
        };
        canvas.draw_text_at(
            title_x,
            y + 6,
            &title,
            if craftable { HUD_WHITE } else { HUD_MUTED },
            1,
        );

        let mut ix = title_x;
        let iy = y + 21;
        for &(item, need) in recipe.inputs {
            let have = inv.count_item(item);
            let short = CATALOG_ITEMS[item].short;
            let seg = format!("{} {}/{}", short, have, need);
            let seg_w = seg.chars().count() * 6;
            if ix + seg_w <= bx.saturating_sub(4) {
                canvas.draw_text_at(
                    ix,
                    iy,
                    &seg,
                    if have >= need { HUD_GREEN } else { HUD_RED },
                    1,
                );
                ix += seg_w + 7;
            }
        }
    }

    // Alt detay kartı (2 sütun toplam genişliği: x=29..483, y=398..464)
    let detail_x = CRAFT_X;
    let detail_w = CRAFT_COLS * CRAFT_W + (CRAFT_COLS - 1) * CRAFT_COL_GAP;
    canvas.fill_rect(detail_x, CRAFT_DETAIL_Y, detail_w, CRAFT_DETAIL_H, HUD_INPUT_BG);
    canvas.draw_rect_border(detail_x, CRAFT_DETAIL_Y, detail_w, CRAFT_DETAIL_H, 1, HUD_BORDER);

    if let Some(ri) = inv.craft_hover.filter(|&i| i < crate::crafting::RECIPES.len()) {
        let recipe = &crate::crafting::RECIPES[ri];
        let out_entry = &CATALOG_ITEMS[recipe.output];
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
            ItemRole::ConsumableFood => "YIYECEK (ACLIK/CAN)",
            ItemRole::WaterBucket => "SU DOK (SINIRLI AKIS)",
            ItemRole::Standard => out_entry.subtitle,
        };
        let tip = format!("{}: {}", recipe.name, role_hint);
        canvas.draw_text_at(detail_x + 10, CRAFT_DETAIL_Y + 8, &tip, HUD_CYAN, 1);

        let mut tx = detail_x + 10;
        let ty = CRAFT_DETAIL_Y + 26;
        for &(item, need) in recipe.inputs {
            let have = inv.count_item(item);
            let short = CATALOG_ITEMS[item].short;
            let seg = format!("{} {}/{}", short, have, need);
            let seg_w = seg.chars().count() * 6;
            if tx + seg_w <= detail_x + detail_w - 10 {
                canvas.draw_text_at(
                    tx,
                    ty,
                    &seg,
                    if have >= need { HUD_GREEN } else { HUD_RED },
                    1,
                );
                tx += seg_w + 10;
            }
        }
        canvas.draw_text_at(
            detail_x + 10,
            CRAFT_DETAIL_Y + 46,
            &format!("SOL TIK: 1 URET   SAG TIK: MAX URET   TOPLAM {:.0}KG", total_mass_kg),
            HUD_MUTED,
            1,
        );
    } else {
        canvas.draw_text_at(
            detail_x + 10,
            CRAFT_DETAIL_Y + 10,
            "TARIF KARTINA SOL TIK: 1 URET   SAG TIK: MAX URET",
            HUD_WHITE,
            1,
        );
        canvas.draw_text_at(
            detail_x + 10,
            CRAFT_DETAIL_Y + 28,
            "MALZEMELER SLOTLARIN AGIRLIK KAPASITESINDEN DUSER",
            HUD_MUTED,
            1,
        );
        canvas.draw_text_at(
            detail_x + 10,
            CRAFT_DETAIL_Y + 46,
            &format!("ENVANTER TOPLAM AGIRLIK: {:.0} KG", total_mass_kg),
            HUD_CYAN,
            1,
        );
    }
}

/// `Tab` ile açılan 512×480 Envanter / Atölye panelini çizer.
pub fn draw_inventory_menu(
    canvas: &mut DebugHudCanvas,
    inv: &InventoryState,
    ext_w: u32,
    ext_h: u32,
    cursor_x: f32,
    cursor_y: f32,
    near_campfire: bool,
) {
    canvas.draw_panel_frame(
        if inv.ui_tab == 0 { "ENVANTER" } else { "ATOLYE" },
        Some("TAB: KAPAT  SHIFT+SOL: TASI  SHIFT+SAG: TAMIR  Q: BIRAK"),
    );
    draw_inventory_tabs(canvas, inv);
    if inv.ui_tab == 0 {
        draw_inventory_tab(canvas, inv, ext_w, ext_h, cursor_x, cursor_y);
    } else {
        draw_craft_tab(canvas, inv, near_campfire);
    }
}

pub fn inventory_tab_hit_test(px: f32, py: f32, ext_w: u32, ext_h: u32) -> Option<u8> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    if ly < TAB_Y as i32 || ly >= (TAB_Y + TAB_H) as i32 {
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
    for ri in 0..recipe_count {
        let (x, y, w, h) = craft_card_rect(ri);
        if lx >= x as i32 && lx < (x + w) as i32 && ly >= y as i32 && ly < (y + h) as i32 {
            return Some(ri);
        }
    }
    None
}

pub fn inventory_hit_test(px: f32, py: f32, ext_w: u32, ext_h: u32) -> Option<usize> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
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
            self.menu_dirty = true;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        self.inventory.open = false;
        self.inventory.hover_slot = None;
        self.inventory.craft_hover = None;
        self.inventory.cursor_stack = None;
        self.apply_active_hotbar_item();
        self.set_cursor_lock(true);
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
        true
    }

    /// Envanter/Atölye ekranındaki tıklamayı ilgili sekmeye, tarif kartına veya slota yönlendirir.
    pub(crate) fn handle_inventory_screen_click(
        &mut self,
        ext_w: u32,
        ext_h: u32,
        right_click: bool,
        shift_held: bool,
    ) {
        if let Some(tab) = inventory_tab_hit_test(
            self.cursor_pos.0,
            self.cursor_pos.1,
            ext_w,
            ext_h,
        ) {
            if tab != self.inventory.ui_tab {
                // İmleçte eşya varken sekme değiştirme; önce eşyayı yerleştir.
                if self.inventory.cursor_stack.is_some() {
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                self.inventory.ui_tab = tab;
                self.inventory.hover_slot = None;
                self.inventory.craft_hover = None;
                self.audio.play(crate::audio::SoundId::UiClick);
                self.menu_dirty = true;
            }
            return;
        }
        if self.inventory.ui_tab == 1 {
            let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
            let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
            let lx = self.cursor_pos.0 as i32 - ox;
            let ly = self.cursor_pos.1 as i32 - oy;
            for fi in 0..3usize {
                let (fx, fy, fw, fh) = craft_filter_rect(fi);
                if lx >= fx as i32
                    && lx < (fx + fw) as i32
                    && ly >= fy as i32
                    && ly < (fy + fh) as i32
                {
                    if self.inventory.craft_filter != fi as u8 {
                        self.inventory.craft_filter = fi as u8;
                        self.inventory.craft_hover = None;
                        self.audio.play(crate::audio::SoundId::UiClick);
                        self.menu_dirty = true;
                    }
                    return;
                }
            }
            let indices = filtered_recipe_indices(self.inventory.craft_filter);
            let hit = craft_recipe_hit_test(
                self.cursor_pos.0,
                self.cursor_pos.1,
                ext_w,
                ext_h,
                indices.len(),
            )
            .and_then(|vis_idx| indices.get(vis_idx).copied());
            self.handle_craft_click(hit, right_click);
        } else {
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
            self.inventory.quick_transfer_slot(slot)
        } else {
            self.inventory.click_slot(slot, right_click)
        };
        if active_changed {
            self.apply_active_hotbar_item();
        }
        self.menu_dirty = true;
    }

    /// Aktif hotbar slotunda tüketilebilir yiyecek varsa 1 adet yer ve vitalleri yeniler.
    pub(crate) fn try_consume_active_food(&mut self) -> bool {
        let slot_idx = self.inventory.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let Some(st) = self.inventory.slots[slot_idx] else {
            return false;
        };
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        if entry.role != ItemRole::ConsumableFood {
            return false;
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
        if st.item == crate::catalog::ITEM_COOKED_FOOD {
            self.vitals.consume_food(70.0, 25.0, 35.0);
            self.chat.push_line(
                "+70 ACLIK  +25 SU  +35 CAN",
                crate::chat::ChatLineKind::Success,
            );
        } else {
            self.vitals.consume_food(35.0, 15.0, 10.0);
            self.chat.push_line(
                "+35 ACLIK  +15 SU  +10 CAN",
                crate::chat::ChatLineKind::Success,
            );
        }
        self.chat.show_timer = self.chat.show_timer.max(2.0);
        self.audio.play(crate::audio::SoundId::ItemPickup);
        self.menu_dirty = true;
        true
    }

    /// DestroyPhysics modunda `Q` tuşuyla aktif hotbar eşyasından 1 adet yere bırakır.
    pub(crate) fn drop_active_hotbar_item(&mut self) {
        let slot_idx = self.inventory.active_slot.min(INV_HOTBAR_SLOTS - 1);
        let Some(st) = self.inventory.slots[slot_idx] else {
            return;
        };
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
        self.debris
            .spawn_item_drop_with_delay(drop_pos, Some(drop_vel), mat, st.item, 1, 1.5);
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
        for filter in 0..3u8 {
            let indices = filtered_recipe_indices(filter);
            assert!(!indices.is_empty(), "kategori {filter} bos olmamali");
            for i in 0..indices.len() {
                let (x, y, w, h) = craft_card_rect(i);
                assert!(x + w <= HUD_WIDTH, "kart {i} HUD_WIDTH disinda");
                assert!(
                    y + h <= CRAFT_DETAIL_Y,
                    "filter {filter} kart {i} detay kartina tasiyor: {}",
                    y + h
                );
                let cx = (x + w / 2) as f32;
                let cy = (y + h / 2) as f32;
                assert_eq!(
                    craft_recipe_hit_test(cx, cy, HUD_WIDTH as u32, HUD_HEIGHT as u32, indices.len()),
                    Some(i)
                );
                for j in (i + 1)..indices.len() {
                    let (x2, y2, w2, h2) = craft_card_rect(j);
                    let overlap = x < x2 + w2 && x + w > x2 && y < y2 + h2 && y + h > y2;
                    assert!(!overlap, "kart {i} ve {j} cakisiyor");
                }
            }
        }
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
        assert_eq!(format_stack_badge(st, 0), "12.8M");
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
}
