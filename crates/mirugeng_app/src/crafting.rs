//! Atölye tarifleri: envanterdeki malzeme birimlerini işlenmiş bloklara/özel eşyalara dönüştürür.

use crate::inventory::InventoryState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeCategory {
    Tools,
    Survival,
    Building,
}

pub struct Recipe {
    pub name: &'static str,
    /// `CATALOG_ITEMS` indeksi.
    pub output: usize,
    pub output_count: u32,
    pub category: RecipeCategory,
    /// `true` ise uretim icin Survival modda 4.5 m icinde kamp atesi gerekir.
    pub requires_campfire: bool,
    /// Gereken `(item_idx, adet)` çiftleri.
    pub inputs: &'static [(usize, u32)],
}

// CATALOG_ITEMS: 1=Stone 2=Wood 3=RedSandstone 5=Dirt 6=Grass 7=Sand 8=Snow 9=PackedIce
// 10=LightOrb 11=MirrorBlock 12=Prism 13=StoneAxe 14=StonePickaxe 15=Berry
// 16=WoodAxe 17=WoodPickaxe 18=WoodShovel 19=StoneShovel 20=StoneSword 21=WoodSword
// 22=Campfire 23=Coal 24=IronOre 25=IronIngot 26=IronAxe 27=IronPickaxe 28=IronShovel 29=IronSword 30=CookedFood
// 31=WaterBucket 32=RawMeat 33=Bed 34=Door 35=Furnace 36=Fiber 37=Seeds 38=Petal 39=Stick 40=Leather 41=Wool 42=Bow 43=Arrow
// 44=Chest 45=Workbench 46=Bandage 47=LeatherVest 48=Shield
pub const RECIPES: [Recipe; 76] = [
    Recipe {
        name: "AHSAP BALTA",
        output: crate::catalog::ITEM_WOOD_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2)],
    },
    Recipe {
        name: "AHSAP KAZMA",
        output: crate::catalog::ITEM_WOOD_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2)],
    },
    Recipe {
        name: "AHSAP KUREK",
        output: crate::catalog::ITEM_WOOD_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1)],
    },
    Recipe {
        name: "AHSAP KILIC",
        output: crate::catalog::ITEM_WOOD_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2)],
    },
    Recipe {
        name: "TAS BALTA",
        output: crate::catalog::ITEM_STONE_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (1, 2)],
    },
    Recipe {
        name: "TAS KAZMA",
        output: crate::catalog::ITEM_STONE_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (1, 3)],
    },
    Recipe {
        name: "TAS KUREK",
        output: crate::catalog::ITEM_STONE_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (1, 1)],
    },
    Recipe {
        name: "TAS KILIC",
        output: crate::catalog::ITEM_STONE_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1), (1, 2)],
    },
    Recipe {
        name: "DEMIR BALTA",
        output: crate::catalog::ITEM_IRON_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_IRON_INGOT, 3)],
    },
    Recipe {
        name: "DEMIR KAZMA",
        output: crate::catalog::ITEM_IRON_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_IRON_INGOT, 3)],
    },
    Recipe {
        name: "DEMIR KUREK",
        output: crate::catalog::ITEM_IRON_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_IRON_INGOT, 1)],
    },
    Recipe {
        name: "DEMIR KILIC",
        output: crate::catalog::ITEM_IRON_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1), (crate::catalog::ITEM_IRON_INGOT, 2)],
    },
    Recipe {
        name: "MESALE",
        output: 10,
        output_count: 2,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(2, 1), (1, 1)],
    },
    Recipe {
        name: "KAMP ATESI",
        output: crate::catalog::ITEM_CAMPFIRE,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(2, 4), (1, 4)],
    },
    Recipe {
        name: "ORMAN MEYVESI",
        output: crate::catalog::ITEM_BERRY,
        output_count: 2,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(6, 2), (2, 1)],
    },
    Recipe {
        name: "PISMIS YEMEK",
        output: crate::catalog::ITEM_COOKED_FOOD,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[(crate::catalog::ITEM_BERRY, 2)],
    },
    Recipe {
        name: "DEMIR KULCE",
        output: crate::catalog::ITEM_IRON_INGOT,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[
            (crate::catalog::ITEM_IRON_ORE, 2),
            (crate::catalog::ITEM_COAL, 1),
        ],
    },
    Recipe {
        name: "BAKIR KULCE",
        output: crate::catalog::ITEM_COPPER_INGOT,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[
            (crate::catalog::ITEM_COPPER_ORE, 2),
            (crate::catalog::ITEM_COAL, 1),
        ],
    },
    Recipe {
        name: "ALTIN KULCE",
        output: crate::catalog::ITEM_GOLD_INGOT,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[
            (crate::catalog::ITEM_GOLD_ORE, 2),
            (crate::catalog::ITEM_COAL, 1),
        ],
    },
    Recipe {
        name: "BAKIR BALTA",
        output: crate::catalog::ITEM_COPPER_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_COPPER_INGOT, 3)],
    },
    Recipe {
        name: "BAKIR KAZMA",
        output: crate::catalog::ITEM_COPPER_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_COPPER_INGOT, 3)],
    },
    Recipe {
        name: "BAKIR KUREK",
        output: crate::catalog::ITEM_COPPER_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_COPPER_INGOT, 1)],
    },
    Recipe {
        name: "BAKIR KILIC",
        output: crate::catalog::ITEM_COPPER_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1), (crate::catalog::ITEM_COPPER_INGOT, 2)],
    },
    Recipe {
        name: "ALTIN BALTA",
        output: crate::catalog::ITEM_GOLD_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_GOLD_INGOT, 3)],
    },
    Recipe {
        name: "ALTIN KAZMA",
        output: crate::catalog::ITEM_GOLD_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_GOLD_INGOT, 3)],
    },
    Recipe {
        name: "ALTIN KUREK",
        output: crate::catalog::ITEM_GOLD_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_GOLD_INGOT, 1)],
    },
    Recipe {
        name: "ALTIN KILIC",
        output: crate::catalog::ITEM_GOLD_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1), (crate::catalog::ITEM_GOLD_INGOT, 2)],
    },
    Recipe {
        name: "KRISTAL BALTA",
        output: crate::catalog::ITEM_CRYSTAL_AXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_CRYSTAL_SHARD, 3)],
    },
    Recipe {
        name: "KRISTAL KAZMA",
        output: crate::catalog::ITEM_CRYSTAL_PICKAXE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_CRYSTAL_SHARD, 3)],
    },
    Recipe {
        name: "KRISTAL KUREK",
        output: crate::catalog::ITEM_CRYSTAL_SHOVEL,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 2), (crate::catalog::ITEM_CRYSTAL_SHARD, 1)],
    },
    Recipe {
        name: "KRISTAL KILIC",
        output: crate::catalog::ITEM_CRYSTAL_SWORD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 1), (crate::catalog::ITEM_CRYSTAL_SHARD, 2)],
    },
    Recipe {
        name: "SIKISTIRILMIS BUZ",
        output: 9,
        output_count: 4,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(8, 16)],
    },
    Recipe {
        name: "KIZIL KUMTASI",
        output: 3,
        output_count: 12,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(7, 12), (5, 8)],
    },
    Recipe {
        name: "AYNA / KROM",
        output: 11,
        output_count: 1,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(1, 16), (9, 8)],
    },
    Recipe {
        name: "PRIZMA",
        output: 12,
        output_count: 1,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(9, 8), (11, 2)],
    },
    Recipe {
        name: "SU KOVASI",
        output: crate::catalog::ITEM_WATER_BUCKET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_IRON_INGOT, 3)],
    },
    Recipe {
        name: "YATAK",
        output: crate::catalog::ITEM_BED,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(2, 4), (crate::catalog::ITEM_WOOL, 3)],
    },
    Recipe {
        name: "KAPI",
        output: crate::catalog::ITEM_DOOR,
        output_count: 1,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(2, 4)],
    },
    Recipe {
        name: "PISMIS ET",
        output: crate::catalog::ITEM_COOKED_FOOD,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[(crate::catalog::ITEM_RAW_MEAT, 1)],
    },
    Recipe {
        name: "TAS OCAK",
        output: crate::catalog::ITEM_FURNACE,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(1, 8)],
    },
    Recipe {
        name: "YAY",
        output: crate::catalog::ITEM_BOW,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_STICK, 3), (crate::catalog::ITEM_FIBER, 3)],
    },
    Recipe {
        name: "OK",
        output: crate::catalog::ITEM_ARROW,
        output_count: 4,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_STICK, 2), (1, 1)],
    },
    Recipe {
        name: "CUBUK",
        output: crate::catalog::ITEM_STICK,
        output_count: 4,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(2, 1)],
    },
    Recipe {
        name: "SANDIK",
        output: crate::catalog::ITEM_CHEST,
        output_count: 1,
        category: RecipeCategory::Building,
        requires_campfire: false,
        inputs: &[(2, 8)],
    },
    Recipe {
        name: "CALISMA MASASI",
        output: crate::catalog::ITEM_WORKBENCH,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(2, 4), (crate::catalog::ITEM_STICK, 2)],
    },
    Recipe {
        name: "BANDAJ",
        output: crate::catalog::ITEM_BANDAGE,
        output_count: 1,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_PETAL, 2), (crate::catalog::ITEM_FIBER, 2)],
    },
    Recipe {
        name: "DERI YELEK",
        output: crate::catalog::ITEM_LEATHER_VEST,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_LEATHER, 4), (crate::catalog::ITEM_FIBER, 2)],
    },
    Recipe {
        name: "AHSAP KALKAN",
        output: crate::catalog::ITEM_SHIELD,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(2, 5), (1, 2)],
    },
    Recipe {
        name: "DERI KASK",
        output: crate::catalog::ITEM_LEATHER_HELMET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_LEATHER, 4)],
    },
    Recipe {
        name: "DERI PANTOLON",
        output: crate::catalog::ITEM_LEATHER_LEGGINGS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_LEATHER, 6)],
    },
    Recipe {
        name: "DERI BOT",
        output: crate::catalog::ITEM_LEATHER_BOOTS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_LEATHER, 4)],
    },
    Recipe {
        name: "BAKIR KASK",
        output: crate::catalog::ITEM_COPPER_HELMET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_COPPER_INGOT, 4)],
    },
    Recipe {
        name: "BAKIR GOGUSLUK",
        output: crate::catalog::ITEM_COPPER_CHESTPLATE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_COPPER_INGOT, 7)],
    },
    Recipe {
        name: "BAKIR PANTOLON",
        output: crate::catalog::ITEM_COPPER_LEGGINGS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_COPPER_INGOT, 6)],
    },
    Recipe {
        name: "BAKIR BOT",
        output: crate::catalog::ITEM_COPPER_BOOTS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_COPPER_INGOT, 4)],
    },
    Recipe {
        name: "DEMIR KASK",
        output: crate::catalog::ITEM_IRON_HELMET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_IRON_INGOT, 4)],
    },
    Recipe {
        name: "DEMIR GOGUSLUK",
        output: crate::catalog::ITEM_IRON_CHESTPLATE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_IRON_INGOT, 7)],
    },
    Recipe {
        name: "DEMIR PANTOLON",
        output: crate::catalog::ITEM_IRON_LEGGINGS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_IRON_INGOT, 6)],
    },
    Recipe {
        name: "DEMIR BOT",
        output: crate::catalog::ITEM_IRON_BOOTS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_IRON_INGOT, 4)],
    },
    Recipe {
        name: "ALTIN KASK",
        output: crate::catalog::ITEM_GOLD_HELMET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_GOLD_INGOT, 4)],
    },
    Recipe {
        name: "ALTIN GOGUSLUK",
        output: crate::catalog::ITEM_GOLD_CHESTPLATE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_GOLD_INGOT, 7)],
    },
    Recipe {
        name: "ALTIN PANTOLON",
        output: crate::catalog::ITEM_GOLD_LEGGINGS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_GOLD_INGOT, 6)],
    },
    Recipe {
        name: "ALTIN BOT",
        output: crate::catalog::ITEM_GOLD_BOOTS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_GOLD_INGOT, 4)],
    },
    Recipe {
        name: "KRISTAL KASK",
        output: crate::catalog::ITEM_CRYSTAL_HELMET,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_CRYSTAL_SHARD, 4)],
    },
    Recipe {
        name: "KRISTAL GOGUSLUK",
        output: crate::catalog::ITEM_CRYSTAL_CHESTPLATE,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_CRYSTAL_SHARD, 7)],
    },
    Recipe {
        name: "KRISTAL PANTOLON",
        output: crate::catalog::ITEM_CRYSTAL_LEGGINGS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_CRYSTAL_SHARD, 6)],
    },
    Recipe {
        name: "KRISTAL BOT",
        output: crate::catalog::ITEM_CRYSTAL_BOOTS,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[(crate::catalog::ITEM_CRYSTAL_SHARD, 4)],
    },
    Recipe {
        name: "DERI KANAT",
        output: crate::catalog::ITEM_LEATHER_GLIDER,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_LEATHER, 6),
            (crate::catalog::ITEM_STICK, 4),
            (crate::catalog::ITEM_FIBER, 4),
        ],
    },
    Recipe {
        name: "KRISTAL KANAT",
        output: crate::catalog::ITEM_CRYSTAL_GLIDER,
        output_count: 1,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_LEATHER_GLIDER, 1),
            (crate::catalog::ITEM_CRYSTAL_SHARD, 4),
            (crate::catalog::ITEM_GOLD_INGOT, 2),
        ],
    },
    Recipe {
        name: "PARLAK MESALE",
        output: 10,
        output_count: 2,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1),
            (crate::catalog::ITEM_STICK, 1),
        ],
    },
    Recipe {
        name: "SARKIT OKU",
        output: crate::catalog::ITEM_ARROW,
        output_count: 6,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_DRIPSTONE_BLOCK, 1),
            (crate::catalog::ITEM_STICK, 2),
        ],
    },
    Recipe {
        name: "ATES OKU",
        output: crate::catalog::ITEM_FIRE_ARROW,
        output_count: 4,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_ARROW, 4),
            (crate::catalog::ITEM_COAL, 1),
        ],
    },
    Recipe {
        name: "KRISTAL OK",
        output: crate::catalog::ITEM_CRYSTAL_ARROW,
        output_count: 4,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_ARROW, 4),
            (crate::catalog::ITEM_CRYSTAL_SHARD, 1),
        ],
    },
    Recipe {
        name: "MAGARA YEMEGI",
        output: crate::catalog::ITEM_COOKED_FOOD,
        output_count: 3,
        category: RecipeCategory::Survival,
        requires_campfire: true,
        inputs: &[
            (crate::catalog::ITEM_RAW_MEAT, 1),
            (crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1),
        ],
    },
    Recipe {
        name: "KRISTAL BANDAJ",
        output: crate::catalog::ITEM_BANDAGE,
        output_count: 2,
        category: RecipeCategory::Survival,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_BERRY, 2),
            (crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1),
        ],
    },
    Recipe {
        name: "BAKIR OK",
        output: crate::catalog::ITEM_ARROW,
        output_count: 12,
        category: RecipeCategory::Tools,
        requires_campfire: false,
        inputs: &[
            (crate::catalog::ITEM_COPPER_INGOT, 1),
            (crate::catalog::ITEM_STICK, 2),
        ],
    },
];

/// Verilen tarif indeksinin Survival modda calisma masasi (`ITEM_WORKBENCH`) gerektirip gerektirmedigini doner.
pub fn recipe_requires_workbench(recipe_idx: usize) -> bool {
    let Some(recipe) = RECIPES.get(recipe_idx) else {
        return false;
    };
    matches!(
        recipe.output,
        crate::catalog::ITEM_COPPER_AXE
            | crate::catalog::ITEM_COPPER_PICKAXE
            | crate::catalog::ITEM_COPPER_SHOVEL
            | crate::catalog::ITEM_COPPER_SWORD
            | crate::catalog::ITEM_IRON_AXE
            | crate::catalog::ITEM_IRON_PICKAXE
            | crate::catalog::ITEM_IRON_SHOVEL
            | crate::catalog::ITEM_IRON_SWORD
            | crate::catalog::ITEM_GOLD_AXE
            | crate::catalog::ITEM_GOLD_PICKAXE
            | crate::catalog::ITEM_GOLD_SHOVEL
            | crate::catalog::ITEM_GOLD_SWORD
            | crate::catalog::ITEM_CRYSTAL_AXE
            | crate::catalog::ITEM_CRYSTAL_PICKAXE
            | crate::catalog::ITEM_CRYSTAL_SHOVEL
            | crate::catalog::ITEM_CRYSTAL_SWORD
            | crate::catalog::ITEM_WATER_BUCKET
            | crate::catalog::ITEM_LEATHER_VEST
            | crate::catalog::ITEM_COPPER_HELMET
            | crate::catalog::ITEM_COPPER_CHESTPLATE
            | crate::catalog::ITEM_COPPER_LEGGINGS
            | crate::catalog::ITEM_COPPER_BOOTS
            | crate::catalog::ITEM_IRON_HELMET
            | crate::catalog::ITEM_IRON_CHESTPLATE
            | crate::catalog::ITEM_IRON_LEGGINGS
            | crate::catalog::ITEM_IRON_BOOTS
            | crate::catalog::ITEM_GOLD_HELMET
            | crate::catalog::ITEM_GOLD_CHESTPLATE
            | crate::catalog::ITEM_GOLD_LEGGINGS
            | crate::catalog::ITEM_GOLD_BOOTS
            | crate::catalog::ITEM_CRYSTAL_HELMET
            | crate::catalog::ITEM_CRYSTAL_CHESTPLATE
            | crate::catalog::ITEM_CRYSTAL_LEGGINGS
            | crate::catalog::ITEM_CRYSTAL_BOOTS
            | crate::catalog::ITEM_CRYSTAL_GLIDER
    )
}

/// Verilen tarif indeksinin Survival modda oyuncuya acik (kesfedilmis) olup olmadigini doner.
pub fn is_recipe_discovered(inv: &InventoryState, recipe_idx: usize) -> bool {
    let Some(recipe) = RECIPES.get(recipe_idx) else {
        return false;
    };
    let is_starter = matches!(
        recipe.output,
        crate::catalog::ITEM_WOOD_AXE
            | crate::catalog::ITEM_WOOD_PICKAXE
            | crate::catalog::ITEM_WOOD_SHOVEL
            | crate::catalog::ITEM_WOOD_SWORD
            | crate::catalog::ITEM_STICK
            | crate::catalog::ITEM_CAMPFIRE
            | 10 // MESALE
    );
    is_starter
        || inv.is_item_discovered(recipe.output)
        || (!recipe.inputs.is_empty()
            && recipe
                .inputs
                .iter()
                .all(|&(item, _)| inv.is_item_discovered(item)))
}

impl InventoryState {
    pub fn can_craft(&self, recipe_idx: usize) -> bool {
        let Some(recipe) = RECIPES.get(recipe_idx) else {
            return false;
        };
        recipe
            .inputs
            .iter()
            .all(|&(item, need)| self.count_item(item) >= need)
    }

    /// Girdiler ve çıktının (girdiler tüketildikten sonra) sığacağı slot alanıyla sınırlı maksimum üretim adedi.
    pub fn recipe_max_crafts(&self, recipe_idx: usize) -> u32 {
        let Some(recipe) = RECIPES.get(recipe_idx) else {
            return 0;
        };
        if recipe.output_count == 0 || recipe.inputs.is_empty() {
            return 0;
        }
        let mut max_by_input = u32::MAX;
        for &(item, need) in recipe.inputs {
            if need == 0 {
                continue;
            }
            max_by_input = max_by_input.min(self.count_item(item) / need);
        }
        if max_by_input == 0 || max_by_input == u32::MAX {
            return 0;
        }
        let limit = max_by_input.min(64);
        let mut sim = self.clone();
        let mut possible = 0u32;
        for _ in 0..limit {
            for &(item, need) in recipe.inputs {
                if !sim.remove_item(item, need) {
                    return possible;
                }
            }
            if sim.room_for_item(recipe.output) < recipe.output_count {
                return possible;
            }
            let leftover = sim.add_item(recipe.output, recipe.output_count);
            if leftover != 0 {
                return possible;
            }
            possible += 1;
        }
        possible
    }

    pub fn craft_once(&mut self, recipe_idx: usize) -> bool {
        let Some(recipe) = RECIPES.get(recipe_idx) else {
            return false;
        };
        if !self.can_craft(recipe_idx) {
            return false;
        }
        // Önce girdilerin tüketilmesini simüle et: 36 slot doluyken bir girdi yığını
        // tamamen boşalırsa çıktı o boşalan slota sığabilir.
        let mut sim = self.clone();
        for &(item, need) in recipe.inputs {
            if !sim.remove_item(item, need) {
                return false;
            }
        }
        if sim.room_for_item(recipe.output) < recipe.output_count {
            return false;
        }
        for &(item, need) in recipe.inputs {
            if !self.remove_item(item, need) {
                return false;
            }
        }
        let leftover = self.add_item(recipe.output, recipe.output_count);
        debug_assert_eq!(leftover, 0, "craft output room precheck failed");
        leftover == 0
    }

    pub fn craft_max(&mut self, recipe_idx: usize) -> u32 {
        let max = self.recipe_max_crafts(recipe_idx);
        let mut done = 0u32;
        for _ in 0..max {
            if !self.craft_once(recipe_idx) {
                break;
            }
            done += 1;
        }
        done
    }
}

impl crate::MirugengApp {
    pub(crate) fn is_near_campfire(&self) -> bool {
        let p = self.player.feet_pos.as_vec3();
        self.placed_torches
            .iter()
            .any(|t| t.is_campfire && t.flame_pos.distance(p) <= 4.5)
    }

    pub(crate) fn is_near_workbench(&self) -> bool {
        crate::storage::PlacedWorkbench::is_player_near(
            &self.placed_workbenches,
            self.player.feet_pos,
            4.5,
        )
    }

    pub(crate) fn handle_craft_click(&mut self, recipe_idx: Option<usize>, max: bool) {
        let Some(idx) = recipe_idx else {
            return;
        };
        let active_before = self.inventory.active_stack().map(|s| s.item);
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if !is_creative && RECIPES[idx].requires_campfire && !self.is_near_campfire() {
            self.toasts.push(
                "ATES GEREK (4.5M)".to_string(),
                mirugeng_render::hud::HUD_RED,
            );
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return;
        }
        if !is_creative && recipe_requires_workbench(idx) && !self.is_near_workbench() {
            self.toasts.push(
                "TEZGAH GEREK (4.5M)".to_string(),
                mirugeng_render::hud::HUD_RED,
            );
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return;
        }
        let crafted = if is_creative {
            let recipe = &RECIPES[idx];
            if self.inventory.room_for_item(recipe.output) >= recipe.output_count
                && self.inventory.add_item(recipe.output, recipe.output_count) == 0
            {
                1
            } else {
                0
            }
        } else if max {
            self.inventory.craft_max(idx)
        } else if self.inventory.craft_once(idx) {
            1
        } else {
            0
        };
        if crafted > 0 {
            let out_item = RECIPES[idx].output;
            // Yeni üretilen bir hasat/kazı aleti (balta/kazma/kürek) hotbar'daysa doğrudan ele al.
            if matches!(
                crate::catalog::CATALOG_ITEMS.get(out_item).map(|e| e.role),
                Some(
                    crate::catalog::ItemRole::WoodAxe
                        | crate::catalog::ItemRole::WoodPickaxe
                        | crate::catalog::ItemRole::WoodShovel
                        | crate::catalog::ItemRole::WoodSword
                        | crate::catalog::ItemRole::StoneAxe
                        | crate::catalog::ItemRole::StonePickaxe
                        | crate::catalog::ItemRole::StoneShovel
                        | crate::catalog::ItemRole::StoneSword
                        | crate::catalog::ItemRole::CopperAxe
                        | crate::catalog::ItemRole::CopperPickaxe
                        | crate::catalog::ItemRole::CopperShovel
                        | crate::catalog::ItemRole::CopperSword
                        | crate::catalog::ItemRole::IronAxe
                        | crate::catalog::ItemRole::IronPickaxe
                        | crate::catalog::ItemRole::IronShovel
                        | crate::catalog::ItemRole::IronSword
                        | crate::catalog::ItemRole::GoldAxe
                        | crate::catalog::ItemRole::GoldPickaxe
                        | crate::catalog::ItemRole::GoldShovel
                        | crate::catalog::ItemRole::GoldSword
                        | crate::catalog::ItemRole::CrystalAxe
                        | crate::catalog::ItemRole::CrystalPickaxe
                        | crate::catalog::ItemRole::CrystalShovel
                        | crate::catalog::ItemRole::CrystalSword
                        | crate::catalog::ItemRole::WaterBucket
                        | crate::catalog::ItemRole::Bow
                )
            ) {
                if let Some(slot) = self.inventory.slots[..crate::inventory::INV_HOTBAR_SLOTS]
                    .iter()
                    .position(|s| s.is_some_and(|st| st.item == out_item))
                {
                    self.inventory.active_slot = slot;
                }
            }
            let active_after = self.inventory.active_stack().map(|s| s.item);
            if active_after != active_before {
                self.apply_active_hotbar_item();
            }
            let total_out = crafted.saturating_mul(RECIPES[idx].output_count);
            self.toasts.push(
                format!("+{} {}", total_out, RECIPES[idx].name),
                mirugeng_render::hud::HUD_GOLD,
            );
            self.audio.play(crate::audio::SoundId::ItemPickup);
            println!("[Mirugeng] Uretildi: {} x{}", RECIPES[idx].name, crafted);
            self.menu_dirty = true;
        } else {
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe_idx_for(output: usize) -> usize {
        RECIPES
            .iter()
            .position(|r| r.output == output)
            .expect("tarif bulunamadi")
    }

    #[test]
    fn test_craft_once_consumes_inputs_and_outputs_result() {
        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        inv.add_item(8, 16); // Snow
        let ice_r = recipe_idx_for(9);
        assert!(inv.can_craft(ice_r));
        assert!(inv.craft_once(ice_r));
        assert_eq!(inv.count_item(8), 0);
        assert_eq!(inv.count_item(9), 4); // PackedIce x4
        assert!(!inv.craft_once(ice_r));
    }

    #[test]
    fn test_craft_max_limited_by_inputs_and_affordability() {
        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        let torch_r = recipe_idx_for(10);
        inv.add_item(2, 2);
        inv.add_item(1, 2);
        assert_eq!(inv.recipe_max_crafts(torch_r), 2);
        assert_eq!(inv.craft_max(torch_r), 2);
        assert_eq!(inv.count_item(2), 0);
        assert_eq!(inv.count_item(1), 0);
        assert_eq!(inv.count_item(10), 4);
        assert!(!inv.can_craft(torch_r));
        assert_eq!(inv.craft_max(torch_r), 0);
    }

    #[test]
    fn test_chained_recipe_uses_crafted_intermediate() {
        let mut inv = InventoryState::default();
        inv.slots.fill(None);
        inv.add_item(8, 96); // 6 crafts -> 24 PackedIce
        inv.add_item(1, 32); // 2 Mirror crafts
        let ice_r = recipe_idx_for(9);
        let mirror_r = recipe_idx_for(11);
        let prism_r = recipe_idx_for(12);
        assert_eq!(inv.craft_max(ice_r), 6);
        assert_eq!(inv.count_item(9), 24);
        assert_eq!(inv.craft_max(mirror_r), 2);
        assert_eq!(inv.count_item(11), 2);
        assert_eq!(inv.count_item(9), 8);
        assert!(inv.can_craft(prism_r)); // Prizma: 8 PackedIce + 2 Mirror
        assert!(inv.craft_once(prism_r));
        assert_eq!(inv.count_item(12), 1);
        assert_eq!(inv.count_item(11), 0);
        assert_eq!(inv.count_item(9), 0);
    }

    #[test]
    fn test_starter_wood_tools_craft_from_wood_only() {
        let mut inv = InventoryState::empty();
        inv.add_item(2, 5); // Wood x5 (Balta 2 + Kazma 2 + Kürek 1)
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_WOOD_AXE)));
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_WOOD_PICKAXE)));
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_WOOD_SHOVEL)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_WOOD_AXE), 1);
        assert_eq!(inv.count_item(crate::catalog::ITEM_WOOD_PICKAXE), 1);
        assert_eq!(inv.count_item(crate::catalog::ITEM_WOOD_SHOVEL), 1);
        assert_eq!(inv.count_item(2), 0);
    }

    #[test]
    fn test_full_inventory_craft_succeeds_when_input_slot_empties() {
        let mut inv = InventoryState::empty();
        for s in 0..34 {
            inv.slots[s] = Some(crate::inventory::ItemStack::new(5, crate::inventory::max_stack_for(5)));
        }
        inv.slots[34] = Some(crate::inventory::ItemStack::new(2, 2)); // Wood x2
        inv.slots[35] = Some(crate::inventory::ItemStack::new(1, 2)); // Stone x2

        let axe_r = recipe_idx_for(crate::catalog::ITEM_STONE_AXE);
        assert!(inv.can_craft(axe_r));
        assert_eq!(inv.recipe_max_crafts(axe_r), 1);
        assert!(inv.craft_once(axe_r));
        assert_eq!(inv.count_item(crate::catalog::ITEM_STONE_AXE), 1);
        assert_eq!(inv.count_item(2), 0);
        assert_eq!(inv.count_item(1), 0);
    }

    #[test]
    fn test_full_inventory_craft_blocked_when_no_slot_frees() {
        let mut inv = InventoryState::empty();
        for s in 0..34 {
            inv.slots[s] = Some(crate::inventory::ItemStack::new(5, crate::inventory::max_stack_for(5)));
        }
        inv.slots[34] = Some(crate::inventory::ItemStack::new(2, 10)); // Wood x10
        inv.slots[35] = Some(crate::inventory::ItemStack::new(1, 10)); // Stone x10

        let axe_r = recipe_idx_for(crate::catalog::ITEM_STONE_AXE);
        assert!(inv.can_craft(axe_r));
        assert_eq!(inv.recipe_max_crafts(axe_r), 0);
        assert!(!inv.craft_once(axe_r));
        assert_eq!(inv.count_item(2), 10);
        assert_eq!(inv.count_item(1), 10);
    }

    #[test]
    fn test_orphan_items_are_used_in_recipes() {
        // ITEM_SEEDS ekim (storage::PlantedCrop) icin kullanilir; diger tum yetim esyalar
        // dogrudan en az bir uretim tarifinin girdisidir.
        let recipe_items = [
            crate::catalog::ITEM_FIBER,
            crate::catalog::ITEM_PETAL,
            crate::catalog::ITEM_STICK,
            crate::catalog::ITEM_LEATHER,
            crate::catalog::ITEM_WOOL,
        ];
        for item in recipe_items {
            assert!(
                RECIPES
                    .iter()
                    .any(|r| r.inputs.iter().any(|&(in_item, _)| in_item == item)),
                "esya {item} hicbir tarifte kullanilmiyor"
            );
        }
        assert!(crate::catalog::CATALOG_ITEMS[crate::catalog::ITEM_SEEDS].name == "TOHUM");
    }

    #[test]
    fn test_new_faz1_recipes_craft_properly() {
        // Wood -> Stick x4
        let mut inv = InventoryState::empty();
        inv.add_item(2, 1);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_STICK)));
        assert_eq!(inv.count_item(2), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 4);

        // Chest: Wood x8
        let mut inv = InventoryState::empty();
        inv.add_item(2, 8);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_CHEST)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_CHEST), 1);
        assert_eq!(inv.count_item(2), 0);

        // Workbench: Wood x4 + Stick x2
        let mut inv = InventoryState::empty();
        inv.add_item(2, 4);
        inv.add_item(crate::catalog::ITEM_STICK, 2);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_WORKBENCH)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_WORKBENCH), 1);
        assert_eq!(inv.count_item(2), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);

        // Bandage: Petal x2 + Fiber x2
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_PETAL, 2);
        inv.add_item(crate::catalog::ITEM_FIBER, 2);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_BANDAGE)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_BANDAGE), 1);
        assert_eq!(inv.count_item(crate::catalog::ITEM_PETAL), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_FIBER), 0);

        // Leather Vest: Leather x4 + Fiber x2
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_LEATHER, 4);
        inv.add_item(crate::catalog::ITEM_FIBER, 2);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_LEATHER_VEST)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_LEATHER_VEST), 1);
        assert_eq!(inv.count_item(crate::catalog::ITEM_LEATHER), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_FIBER), 0);

        // Bed: Wood x4 + Wool x3
        let mut inv = InventoryState::empty();
        inv.add_item(2, 4);
        inv.add_item(crate::catalog::ITEM_WOOL, 3);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_BED)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_BED), 1);
        assert_eq!(inv.count_item(2), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_WOOL), 0);

        // Bow: Stick x3 + Fiber x3
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_STICK, 3);
        inv.add_item(crate::catalog::ITEM_FIBER, 3);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_BOW)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_BOW), 1);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_FIBER), 0);

        // Arrow x4: Stick x2 + Stone x1
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_STICK, 2);
        inv.add_item(1, 1);
        assert!(inv.craft_once(recipe_idx_for(crate::catalog::ITEM_ARROW)));
        assert_eq!(inv.count_item(crate::catalog::ITEM_ARROW), 4);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);
        assert_eq!(inv.count_item(1), 0);
    }

    #[test]
    fn test_recipe_requires_workbench_tiers() {
        for iron_item in [
            crate::catalog::ITEM_IRON_AXE,
            crate::catalog::ITEM_IRON_PICKAXE,
            crate::catalog::ITEM_IRON_SHOVEL,
            crate::catalog::ITEM_IRON_SWORD,
            crate::catalog::ITEM_WATER_BUCKET,
            crate::catalog::ITEM_LEATHER_VEST,
        ] {
            assert!(
                recipe_requires_workbench(recipe_idx_for(iron_item)),
                "esya {iron_item} calisma masasi gerektirmeli"
            );
        }
        for starter in [
            crate::catalog::ITEM_WOOD_AXE,
            crate::catalog::ITEM_STONE_PICKAXE,
            crate::catalog::ITEM_STICK,
            crate::catalog::ITEM_CHEST,
            crate::catalog::ITEM_WORKBENCH,
            crate::catalog::ITEM_BANDAGE,
            crate::catalog::ITEM_BED,
            crate::catalog::ITEM_BOW,
            crate::catalog::ITEM_ARROW,
        ] {
            assert!(
                !recipe_requires_workbench(recipe_idx_for(starter)),
                "esya {starter} elde uretilebilmeli"
            );
        }
        assert!(!recipe_requires_workbench(usize::MAX));
    }

    #[test]
    fn test_is_recipe_discovered_starters_and_unlocks() {
        let mut inv = InventoryState::new_survival();
        // Yeni survival oyuncusunda temel ahşap aletler, çubuk, kamp ateşi ve meşale açık olmalı
        for starter in [
            crate::catalog::ITEM_WOOD_AXE,
            crate::catalog::ITEM_WOOD_PICKAXE,
            crate::catalog::ITEM_WOOD_SHOVEL,
            crate::catalog::ITEM_WOOD_SWORD,
            crate::catalog::ITEM_STICK,
            crate::catalog::ITEM_CAMPFIRE,
            10, // MESALE
        ] {
            assert!(
                is_recipe_discovered(&inv, recipe_idx_for(starter)),
                "baslangic tarifi {starter} acik olmali"
            );
        }
        let iron_ingot_r = recipe_idx_for(crate::catalog::ITEM_IRON_INGOT);
        let iron_sword_r = recipe_idx_for(crate::catalog::ITEM_IRON_SWORD);
        let leather_vest_r = recipe_idx_for(crate::catalog::ITEM_LEATHER_VEST);
        assert!(!is_recipe_discovered(&inv, iron_ingot_r));
        assert!(!is_recipe_discovered(&inv, iron_sword_r));
        assert!(!is_recipe_discovered(&inv, leather_vest_r));
        assert!(!is_recipe_discovered(&inv, usize::MAX));

        // Sadece odun keşfetmek demir kılıcı AÇMAMALI (eksik malzeme gizli kalmalı)
        inv.discover_item(2);
        assert!(!is_recipe_discovered(&inv, iron_sword_r));

        // Sadece demir cevheri keşfetmek demir külçeyi AÇMAMALI (kömür de gerekli)
        inv.discover_item(crate::catalog::ITEM_IRON_ORE);
        assert!(!is_recipe_discovered(&inv, iron_ingot_r));
        inv.discover_item(crate::catalog::ITEM_COAL);
        assert!(is_recipe_discovered(&inv, iron_ingot_r));

        // Demir külçe de keşfedilince demir kılıç açılır
        inv.discover_item(crate::catalog::ITEM_IRON_INGOT);
        assert!(is_recipe_discovered(&inv, iron_sword_r));
        assert!(!is_recipe_discovered(&inv, leather_vest_r));

        // Deri + lif keşfedilince deri yelek açılır
        inv.discover_item(crate::catalog::ITEM_LEATHER);
        assert!(!is_recipe_discovered(&inv, leather_vest_r));
        inv.discover_item(crate::catalog::ITEM_FIBER);
        assert!(is_recipe_discovered(&inv, leather_vest_r));
    }

    #[test]
    fn test_cave_block_recipes_craft_and_consume() {
        assert_eq!(RECIPES.len(), 76);
        assert_eq!(RECIPES[69].name, "PARLAK MESALE");
        assert_eq!(RECIPES[70].name, "SARKIT OKU");

        // PARLAK MESALE: GlowMushroom x1 + Stick x1 -> Torch(10) x2
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1);
        inv.add_item(crate::catalog::ITEM_STICK, 1);
        assert!(inv.can_craft(69));
        assert!(inv.craft_once(69));
        assert_eq!(inv.count_item(10), 2);
        assert_eq!(inv.count_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);

        // SARKIT OKU: Dripstone x1 + Stick x2 -> Arrow x6
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_DRIPSTONE_BLOCK, 1);
        inv.add_item(crate::catalog::ITEM_STICK, 2);
        assert!(inv.can_craft(70));
        assert!(inv.craft_once(70));
        assert_eq!(inv.count_item(crate::catalog::ITEM_ARROW), 6);
        assert_eq!(inv.count_item(crate::catalog::ITEM_DRIPSTONE_BLOCK), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);
    }

    #[test]
    fn test_fire_and_crystal_arrow_recipes_craft_and_consume() {
        assert_eq!(RECIPES[71].name, "ATES OKU");
        assert_eq!(RECIPES[72].name, "KRISTAL OK");

        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_ARROW, 4);
        inv.add_item(crate::catalog::ITEM_COAL, 1);
        assert!(inv.can_craft(71));
        assert!(inv.craft_once(71));
        assert_eq!(inv.count_item(crate::catalog::ITEM_FIRE_ARROW), 4);
        assert_eq!(inv.count_item(crate::catalog::ITEM_ARROW), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_COAL), 0);

        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_ARROW, 4);
        inv.add_item(crate::catalog::ITEM_CRYSTAL_SHARD, 1);
        assert!(inv.can_craft(72));
        assert!(inv.craft_once(72));
        assert_eq!(inv.count_item(crate::catalog::ITEM_CRYSTAL_ARROW), 4);
        assert_eq!(inv.count_item(crate::catalog::ITEM_ARROW), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_CRYSTAL_SHARD), 0);
    }

    #[test]
    fn test_survival_and_cave_extra_recipes_craft_and_consume() {
        assert_eq!(RECIPES[73].name, "MAGARA YEMEGI");
        assert!(RECIPES[73].requires_campfire);
        assert_eq!(RECIPES[74].name, "KRISTAL BANDAJ");
        assert!(!RECIPES[74].requires_campfire);
        assert_eq!(RECIPES[75].name, "BAKIR OK");
        assert!(!RECIPES[75].requires_campfire);

        // MAGARA YEMEGI: RawMeat x1 + GlowMushroom x1 -> CookedFood x3
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_RAW_MEAT, 1);
        inv.add_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1);
        assert!(inv.can_craft(73));
        assert!(inv.craft_once(73));
        assert_eq!(inv.count_item(crate::catalog::ITEM_COOKED_FOOD), 3);
        assert_eq!(inv.count_item(crate::catalog::ITEM_RAW_MEAT), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK), 0);

        // KRISTAL BANDAJ: Berry x2 + GlowMushroom x1 -> Bandage x2
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_BERRY, 2);
        inv.add_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK, 1);
        assert!(inv.can_craft(74));
        assert!(inv.craft_once(74));
        assert_eq!(inv.count_item(crate::catalog::ITEM_BANDAGE), 2);
        assert_eq!(inv.count_item(crate::catalog::ITEM_BERRY), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_GLOW_MUSHROOM_BLOCK), 0);

        // BAKIR OK: CopperIngot x1 + Stick x2 -> Arrow x12
        let mut inv = InventoryState::empty();
        inv.add_item(crate::catalog::ITEM_COPPER_INGOT, 1);
        inv.add_item(crate::catalog::ITEM_STICK, 2);
        assert!(inv.can_craft(75));
        assert!(inv.craft_once(75));
        assert_eq!(inv.count_item(crate::catalog::ITEM_ARROW), 12);
        assert_eq!(inv.count_item(crate::catalog::ITEM_COPPER_INGOT), 0);
        assert_eq!(inv.count_item(crate::catalog::ITEM_STICK), 0);
    }
}
