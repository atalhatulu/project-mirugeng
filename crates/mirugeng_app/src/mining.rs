//! Basılı tutarak kazma durumu ve malzeme sertliğine bağlı parça/oyma hızı.
//!
//! Tek tıkla büyük bir bölgeyi silmek yerine sol tuş basılı tutuldukça hedefe küçük
//! voxel parçaları kıra kıra ilerlenir; yumuşak malzemeler daha büyük ve sık, sert
//! kayalar daha küçük ve seyrek parçalar hâlinde oyulur.

use glam::{DVec3, Vec3};
use mirugeng_voxel::material;

/// Dikili bir ağacı devirmek için sol tık basılı tutularak gereken süre (aletsiz ~4.5 sn,
/// Ahşap Balta ~2.1 sn, Taş Balta ~1.3 sn).
pub const TREE_CHOP_TIME_S: f32 = 4.5;
/// Dikili ağaç kesiminin sayılabilir vuruş adımı (8 ritmik vuruş).
pub const TREE_CHOP_STEPS: u8 = 8;
/// Sol tık bırakılınca yarım kalan ağacın tamamen iyileşmesi için geçen süre (sn).
pub const TREE_HEAL_TIME_S: f32 = 18.0;
/// Yere düşen kütük parçasının MC tarzı kırılma süresi ve vuruş adımı.
pub const LOG_CHOP_TIME_S: f32 = 0.75;
pub const LOG_CHOP_STEPS: u8 = 3;

/// Survival modda oyuncunun elle/aletle kırabileceği maksimum alan indeksi (`CARVE_BOX_SIZES_M[3] = 0.50 m`).
pub const SURVIVAL_MAX_CARVE_IDX: usize = 3;
pub const SURVIVAL_MAX_CARVE_M: f32 = 0.50;

/// 2-nokta Alan Yıkma modu sınırları ve kare başına voksel bütçesi.
pub const AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M: f64 = 16.0;
pub const AREA_DEMOLISH_MAX_SPAN_CREATIVE_M: f64 = 32.0;
pub const AREA_DEMOLISH_VOXELS_PER_STEP: usize = 3_500;

/// Malzeme hasat sınıfı (#17 Alet Hasat Matrisi).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestClass {
    /// Toprak, çimen, kum, kar, çakıl — Kürek ideal.
    SoftSoil,
    /// Odun, kütük, ağaç gövdesi, dal — Balta ideal.
    Wood,
    /// Taş, yosunlu taş, kızıl kumtaşı, sıkı buz, kömür — Kazma ideal, kürek kıramaz.
    SoftRock,
    /// Bazalt, kristal, prizma, buz çekirdeği, demir/bakır cevheri — Taş/Bakır/Demir Kazma gerekli.
    HardRock,
    /// Derin kayrak, altın ve derin kristal cevheri — en az Demir Kazma gerekli.
    DeepRock,
    /// Yaprak, çiçek, ot, kamış — Kılıç veya el hızlı.
    Foliage,
    /// Diğer malzemeler.
    Other,
}

/// Alet seviyesi (tier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolHarvestTier {
    Hand = 0,
    Wood = 1,
    Stone = 2,
    Copper = 3,
    Iron = 4,
    Gold = 5,
    Crystal = 6,
}

/// Belirli bir alet + malzeme çifti için tek doğruluk kaynağı değerlendirmesi.
/// Hem `damage.rs` hem de `#8` etkileşimli nişangâh aynı sonucu kullanır.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HarvestEval {
    pub speed_mult: f32,
    pub can_harvest: bool,
    pub wrong_tool_penalty: bool,
    pub blocked_by_tool: bool,
    pub class: HarvestClass,
}

/// Aktif araçtaki eşyanın kürek olup olmadığını döndürür (#16 yumuşak malzeme filtresi için).
pub fn is_shovel_item(active_item: Option<usize>) -> bool {
    matches!(
        active_item,
        Some(
            crate::catalog::ITEM_WOOD_SHOVEL
                | crate::catalog::ITEM_STONE_SHOVEL
                | crate::catalog::ITEM_COPPER_SHOVEL
                | crate::catalog::ITEM_IRON_SHOVEL
                | crate::catalog::ITEM_GOLD_SHOVEL
                | crate::catalog::ITEM_CRYSTAL_SHOVEL
        )
    )
}

/// Aktif araçtaki eşyanın kılıç olup olmadığını döndürür.
pub fn is_sword_item(active_item: Option<usize>) -> bool {
    matches!(
        active_item,
        Some(
            crate::catalog::ITEM_WOOD_SWORD
                | crate::catalog::ITEM_STONE_SWORD
                | crate::catalog::ITEM_COPPER_SWORD
                | crate::catalog::ITEM_IRON_SWORD
                | crate::catalog::ITEM_GOLD_SWORD
                | crate::catalog::ITEM_CRYSTAL_SWORD
        )
    )
}

/// Aktif araçtaki eşyanın seviyesini döndürür.
pub fn tool_tier(active_item: Option<usize>) -> ToolHarvestTier {
    match active_item {
        Some(
            crate::catalog::ITEM_CRYSTAL_AXE
                | crate::catalog::ITEM_CRYSTAL_PICKAXE
                | crate::catalog::ITEM_CRYSTAL_SHOVEL
                | crate::catalog::ITEM_CRYSTAL_SWORD,
        ) => ToolHarvestTier::Crystal,
        Some(
            crate::catalog::ITEM_GOLD_AXE
                | crate::catalog::ITEM_GOLD_PICKAXE
                | crate::catalog::ITEM_GOLD_SHOVEL
                | crate::catalog::ITEM_GOLD_SWORD,
        ) => ToolHarvestTier::Gold,
        Some(
            crate::catalog::ITEM_IRON_AXE
                | crate::catalog::ITEM_IRON_PICKAXE
                | crate::catalog::ITEM_IRON_SHOVEL
                | crate::catalog::ITEM_IRON_SWORD,
        ) => ToolHarvestTier::Iron,
        Some(
            crate::catalog::ITEM_COPPER_AXE
                | crate::catalog::ITEM_COPPER_PICKAXE
                | crate::catalog::ITEM_COPPER_SHOVEL
                | crate::catalog::ITEM_COPPER_SWORD,
        ) => ToolHarvestTier::Copper,
        Some(
            crate::catalog::ITEM_STONE_AXE
                | crate::catalog::ITEM_STONE_PICKAXE
                | crate::catalog::ITEM_STONE_SHOVEL
                | crate::catalog::ITEM_STONE_SWORD,
        ) => ToolHarvestTier::Stone,
        Some(
            crate::catalog::ITEM_WOOD_AXE
                | crate::catalog::ITEM_WOOD_PICKAXE
                | crate::catalog::ITEM_WOOD_SHOVEL
                | crate::catalog::ITEM_WOOD_SWORD,
        ) => ToolHarvestTier::Wood,
        _ => ToolHarvestTier::Hand,
    }
}

/// Malzemenin hasat sınıfını belirler.
pub fn harvest_class_of(mat: u8) -> HarvestClass {
    if is_shovel_material(mat) {
        HarvestClass::SoftSoil
    } else if material::is_wood(mat) {
        HarvestClass::Wood
    } else if matches!(
        mat,
        material::DEEPSLATE | material::GOLD_ORE | material::CRYSTAL_ORE | material::MANTLE_CRUST
    ) {
        HarvestClass::DeepRock
    } else if matches!(
        mat,
        material::BASALT
            | material::CRYSTAL
            | material::PRISM
            | material::ICE_CORE
            | material::IRON_ORE
            | material::COPPER_ORE
    ) {
        HarvestClass::HardRock
    } else if matches!(
        mat,
        material::STONE
            | material::MOSS_STONE
            | material::RED_SANDSTONE
            | material::PACKED_ICE
            | material::COAL_ORE
            | material::DRIPSTONE
    ) {
        HarvestClass::SoftRock
    } else if material::is_leaves(mat)
        || matches!(
            mat,
            material::RED_FLOWER
                | material::YELLOW_FLOWER
                | material::PURPLE_FLOWER
                | material::REED_LILY
                | material::MUSHROOM_CAP
                | material::GLOW_MUSHROOM
                | material::CACTUS
        )
    {
        HarvestClass::Foliage
    } else {
        HarvestClass::Other
    }
}

/// Alet + malzeme hasat matrisi değerlendirmesi (#17).
pub fn evaluate_harvest(active_item: Option<usize>, mat: u8) -> HarvestEval {
    let class = harvest_class_of(mat);
    let tier = tool_tier(active_item);
    let is_axe = matches!(
        active_item,
        Some(
            crate::catalog::ITEM_WOOD_AXE
                | crate::catalog::ITEM_STONE_AXE
                | crate::catalog::ITEM_COPPER_AXE
                | crate::catalog::ITEM_IRON_AXE
                | crate::catalog::ITEM_GOLD_AXE
                | crate::catalog::ITEM_CRYSTAL_AXE
        )
    );
    let is_pick = matches!(
        active_item,
        Some(
            crate::catalog::ITEM_WOOD_PICKAXE
                | crate::catalog::ITEM_STONE_PICKAXE
                | crate::catalog::ITEM_COPPER_PICKAXE
                | crate::catalog::ITEM_IRON_PICKAXE
                | crate::catalog::ITEM_GOLD_PICKAXE
                | crate::catalog::ITEM_CRYSTAL_PICKAXE
        )
    );
    let is_shovel = is_shovel_item(active_item);
    let is_sword = is_sword_item(active_item);

    if mat == material::MANTLE_CRUST {
        return HarvestEval {
            speed_mult: 0.0,
            can_harvest: false,
            wrong_tool_penalty: true,
            blocked_by_tool: true,
            class: HarvestClass::DeepRock,
        };
    }

    match class {
        HarvestClass::SoftSoil => {
            let speed_mult = if is_shovel {
                match tier {
                    ToolHarvestTier::Crystal => 6.4,
                    ToolHarvestTier::Gold => 5.8,
                    ToolHarvestTier::Iron => 4.6,
                    ToolHarvestTier::Copper => 4.1,
                    ToolHarvestTier::Stone => 3.8,
                    ToolHarvestTier::Wood => 2.6,
                    ToolHarvestTier::Hand => 1.0,
                }
            } else {
                1.0
            };
            HarvestEval {
                speed_mult,
                can_harvest: true,
                wrong_tool_penalty: false,
                blocked_by_tool: false,
                class,
            }
        }
        HarvestClass::Wood => {
            if is_axe {
                let speed_mult = match tier {
                    ToolHarvestTier::Crystal => 6.4,
                    ToolHarvestTier::Gold => 5.8,
                    ToolHarvestTier::Iron => 4.6,
                    ToolHarvestTier::Copper => 3.9,
                    ToolHarvestTier::Stone => 3.4,
                    ToolHarvestTier::Wood => 2.1,
                    ToolHarvestTier::Hand => 1.0,
                };
                HarvestEval {
                    speed_mult,
                    can_harvest: true,
                    wrong_tool_penalty: false,
                    blocked_by_tool: false,
                    class,
                }
            } else if is_pick || is_shovel || is_sword {
                HarvestEval {
                    speed_mult: 0.65,
                    can_harvest: true,
                    wrong_tool_penalty: true,
                    blocked_by_tool: false,
                    class,
                }
            } else {
                HarvestEval {
                    speed_mult: 1.0,
                    can_harvest: true,
                    wrong_tool_penalty: false,
                    blocked_by_tool: false,
                    class,
                }
            }
        }
        HarvestClass::SoftRock => {
            if is_pick {
                let speed_mult = match tier {
                    ToolHarvestTier::Crystal => 6.4,
                    ToolHarvestTier::Gold => 5.8,
                    ToolHarvestTier::Iron => 4.6,
                    ToolHarvestTier::Copper => 3.9,
                    ToolHarvestTier::Stone => 3.2,
                    ToolHarvestTier::Wood => 2.2,
                    ToolHarvestTier::Hand => 1.0,
                };
                HarvestEval {
                    speed_mult,
                    can_harvest: true,
                    wrong_tool_penalty: false,
                    blocked_by_tool: false,
                    class,
                }
            } else if is_shovel {
                // #16: Kürek sert taşı kıramaz / envantere doldurmaz.
                HarvestEval {
                    speed_mult: 0.25,
                    can_harvest: false,
                    wrong_tool_penalty: true,
                    blocked_by_tool: true,
                    class,
                }
            } else {
                HarvestEval {
                    speed_mult: 1.0,
                    can_harvest: true,
                    wrong_tool_penalty: true,
                    blocked_by_tool: false,
                    class,
                }
            }
        }
        HarvestClass::HardRock => {
            if is_pick && tier >= ToolHarvestTier::Stone {
                let speed_mult = match tier {
                    ToolHarvestTier::Crystal => 6.4,
                    ToolHarvestTier::Gold => 5.8,
                    ToolHarvestTier::Iron => 4.6,
                    ToolHarvestTier::Copper => 3.9,
                    _ => 3.2,
                };
                HarvestEval {
                    speed_mult,
                    can_harvest: true,
                    wrong_tool_penalty: false,
                    blocked_by_tool: false,
                    class,
                }
            } else if is_pick {
                HarvestEval {
                    speed_mult: 0.45,
                    can_harvest: false,
                    wrong_tool_penalty: true,
                    blocked_by_tool: true,
                    class,
                }
            } else if is_shovel {
                HarvestEval {
                    speed_mult: 0.25,
                    can_harvest: false,
                    wrong_tool_penalty: true,
                    blocked_by_tool: true,
                    class,
                }
            } else {
                HarvestEval {
                    speed_mult: 0.35,
                    can_harvest: false,
                    wrong_tool_penalty: true,
                    blocked_by_tool: true,
                    class,
                }
            }
        }
        HarvestClass::DeepRock => {
            if is_pick && tier >= ToolHarvestTier::Iron {
                let speed_mult = match tier {
                    ToolHarvestTier::Crystal => 6.2,
                    ToolHarvestTier::Gold => 5.2,
                    _ => 4.0,
                };
                HarvestEval {
                    speed_mult,
                    can_harvest: true,
                    wrong_tool_penalty: false,
                    blocked_by_tool: false,
                    class,
                }
            } else {
                HarvestEval {
                    speed_mult: 0.28,
                    can_harvest: false,
                    wrong_tool_penalty: true,
                    blocked_by_tool: true,
                    class,
                }
            }
        }
        HarvestClass::Foliage => {
            let speed_mult = if is_sword {
                match tier {
                    ToolHarvestTier::Crystal => 3.4,
                    ToolHarvestTier::Gold => 3.1,
                    ToolHarvestTier::Iron => 2.6,
                    ToolHarvestTier::Copper => 2.4,
                    ToolHarvestTier::Stone => 2.2,
                    ToolHarvestTier::Wood => 1.8,
                    ToolHarvestTier::Hand => 1.3,
                }
            } else {
                1.3
            };
            HarvestEval {
                speed_mult,
                can_harvest: true,
                wrong_tool_penalty: false,
                blocked_by_tool: false,
                class,
            }
        }
        HarvestClass::Other => HarvestEval {
            speed_mult: 1.0,
            can_harvest: true,
            wrong_tool_penalty: false,
            blocked_by_tool: false,
            class,
        },
    }
}

/// Bütçeli 2-nokta alan yıkma işi (#4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaCarveJob {
    pub min_v: [i32; 3],
    pub max_v: [i32; 3],
    pub cursor_vz: i32,
    pub soft_only: bool,
    pub carved_total: usize,
    pub hit_hard_rock: bool,
}

/// `DestroyPhysics` içinde 2-nokta Alan Seçip Yıkma modu (#4).
#[derive(Debug, Clone, Copy, Default)]
pub struct AreaDemolishState {
    pub active: bool,
    pub start: Option<DVec3>,
    pub start_normal: Option<Vec3>,
    pub end: Option<DVec3>,
    pub extra_y: i32,
    pub creative: bool,
    pub pending_job: Option<AreaCarveJob>,
}

impl AreaDemolishState {
    pub fn toggle(&mut self) -> bool {
        self.active = !self.active;
        if !self.active {
            self.start = None;
            self.start_normal = None;
            self.end = None;
            self.extra_y = 0;
        }
        self.active
    }

    pub fn cancel(&mut self) {
        self.start = None;
        self.start_normal = None;
        self.end = None;
        self.extra_y = 0;
    }

    pub fn set_start(&mut self, pos: DVec3, normal: glam::Vec3) {
        self.start = Some(pos);
        self.start_normal = Some(normal);
        self.end = Some(pos);
        self.extra_y = 0;
    }

    pub fn update_end(&mut self, raw_end: DVec3, creative: bool) {
        self.creative = creative;
        let Some(s) = self.start else {
            return;
        };
        let max_span = if creative {
            AREA_DEMOLISH_MAX_SPAN_CREATIVE_M
        } else {
            AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M
        };
        let d = raw_end - s;
        let clamped = DVec3::new(
            s.x + d.x.clamp(-max_span, max_span),
            s.y + d.y.clamp(-max_span, max_span),
            s.z + d.z.clamp(-max_span, max_span),
        );
        self.end = Some(clamped);
    }

    pub fn adjust_extra_y(&mut self, delta: i32) {
        self.extra_y = (self.extra_y + delta).clamp(-16, 32);
    }

    /// Normalleştirilmiş `(min, max)` dünya koordinatları (önizleme kutusu için).
    pub fn preview_bounds(&self) -> Option<(DVec3, DVec3)> {
        let s = self.start?;
        let e = self.end.unwrap_or(s);
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let step_y = 0.25_f64;
        let mut bmin = DVec3::new(s.x.min(e.x), s.y.min(e.y), s.z.min(e.z));
        let mut bmax = DVec3::new(s.x.max(e.x), s.y.max(e.y), s.z.max(e.z));
        let max_span = if self.creative {
            AREA_DEMOLISH_MAX_SPAN_CREATIVE_M
        } else {
            AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M
        };
        if self.extra_y > 0 {
            bmax.y = (bmax.y + self.extra_y as f64 * step_y).min(bmin.y + max_span);
        } else if self.extra_y < 0 {
            bmin.y = (bmin.y + self.extra_y as f64 * step_y).max(bmax.y - max_span);
        }
        if (bmax.x - bmin.x) < vox {
            bmax.x = bmin.x + vox;
        }
        if (bmax.y - bmin.y) < vox {
            bmax.y = bmin.y + vox;
        }
        if (bmax.z - bmin.z) < vox {
            bmax.z = bmin.z + vox;
        }
        Some((bmin, bmax))
    }

    /// Seçimi bütçeli `AreaCarveJob` olarak onaylar ve seçimi sıfırlar.
    pub fn confirm(&mut self, soft_only: bool, creative: bool) -> Option<AreaCarveJob> {
        if self.pending_job.is_some() {
            return None;
        }
        self.creative = creative;
        let (bmin, bmax) = self.preview_bounds()?;
        let max_span = if creative {
            AREA_DEMOLISH_MAX_SPAN_CREATIVE_M
        } else {
            AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M
        };
        let clamped_max = DVec3::new(
            bmin.x + (bmax.x - bmin.x).min(max_span),
            bmin.y + (bmax.y - bmin.y).min(max_span),
            bmin.z + (bmax.z - bmin.z).min(max_span),
        );
        let inv_vox = 1.0 / mirugeng_voxel::MICRO_VOXEL_M as f64;
        let min_v = [
            (bmin.x * inv_vox).floor() as i32,
            ((bmin.y * inv_vox).floor() as i32).max(1),
            (bmin.z * inv_vox).floor() as i32,
        ];
        let max_v = [
            ((clamped_max.x * inv_vox).ceil() as i32 - 1).max(min_v[0]),
            ((clamped_max.y * inv_vox).ceil() as i32 - 1).max(min_v[1]),
            ((clamped_max.z * inv_vox).ceil() as i32 - 1).max(min_v[2]),
        ];
        let job = AreaCarveJob {
            min_v,
            max_v,
            cursor_vz: min_v[2],
            soft_only,
            carved_total: 0,
            hit_hard_rock: false,
        };
        self.pending_job = Some(job);
        self.cancel();
        Some(job)
    }

    #[allow(dead_code)]
    pub fn is_busy(&self) -> bool {
        self.pending_job.is_some()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MiningState {
    pub held: bool,
    pub timer: f32,
    pub hit_fx_timer: f32,
    pub interval: f32,
    pub last_mat: u8,
    pub chip_count: u64,
    /// Basılı tutarak kırma başladığında kilitlenen hedef merkez (dünya koordinatı).
    pub target_center: Option<DVec3>,
    /// Kilitli hedefin yarı boyutu (m).
    pub target_half_m: f32,
    /// Kilitli hedefin küre mi kutu mu olduğu.
    pub target_sphere: bool,
}

impl Default for MiningState {
    fn default() -> Self {
        Self {
            held: false,
            timer: 0.0,
            hit_fx_timer: 0.0,
            interval: break_duration_s(material::DIRT, SURVIVAL_MAX_CARVE_M, None),
            last_mat: material::DIRT,
            chip_count: 0,
            target_center: None,
            target_half_m: SURVIVAL_MAX_CARVE_M * 0.5,
            target_sphere: false,
        }
    }
}

impl MiningState {
    /// Verilen dünya temas noktası (`hit_pos`) kilitli kırma alanının içinde mi (hafif yüzey payı dahil)?
    pub fn is_point_inside_target(&self, hit_pos: DVec3) -> bool {
        let Some(center) = self.target_center else {
            return false;
        };
        // Yüzeyde nişangâhın 1 mikro-voksel kadar kaymasını tolere et, alan dışına çıkınca iptal et.
        let pad = (mirugeng_voxel::MICRO_VOXEL_M as f64) * 1.35;
        let half = (self.target_half_m as f64) + pad;
        let d = (hit_pos - center).abs();
        if self.target_sphere {
            d.length_squared() <= half * half
        } else {
            d.x <= half && d.y <= half && d.z <= half
        }
    }

    /// Aktif basılı tutarak kırma ilerlemesi (`0.0..=1.0`).
    pub fn progress_01(&self) -> f32 {
        if self.held && self.target_center.is_some() && self.interval > 1e-4 {
            (self.timer / self.interval).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Malzeme sertliğine göre iki kazma tıkı arasındaki süre (saniye).
pub fn hardness_interval(mat: u8) -> f32 {
    let h = material::props(mat).hardness.max(0.4);
    (0.09 + h * 0.024).clamp(0.11, 0.34)
}

/// Kazma (Stone Pickaxe) bonusu alan kaya/sert mineral malzemeleri.
#[allow(dead_code)]
pub fn is_pickaxe_material(mat: u8) -> bool {
    matches!(
        mat,
        material::STONE
            | material::MOSS_STONE
            | material::WET_GRAVEL
            | material::BASALT
            | material::RED_SANDSTONE
            | material::PACKED_ICE
            | material::ICE_CORE
            | material::CRYSTAL
            | material::PRISM
            | material::COAL_ORE
            | material::IRON_ORE
            | material::COPPER_ORE
            | material::GOLD_ORE
            | material::CRYSTAL_ORE
            | material::DEEPSLATE
            | material::DRIPSTONE
    )
}

/// Kürek (Wood/Stone Shovel) geniş kazı ve hız bonusu alan yumuşak zemin malzemeleri.
pub fn is_shovel_material(mat: u8) -> bool {
    matches!(
        mat,
        material::DIRT
            | material::GRASS
            | material::LIGHT_GRASS
            | material::SAVANNA_GRASS
            | material::TAIGA_GRASS
            | material::JUNGLE_GRASS
            | material::MOSS_TURF
            | material::SAND
            | material::VOLCANIC_SAND
            | material::SNOW
            | material::TUNDRA_GROUND
            | material::WET_GRAVEL
    )
}

/// Aktif hotbar aletine ve hedef malzemeye göre kazma/kesme hız çarpanı.
/// - Ahşap Balta: odun/ağaç/kütük üzerinde `2.1x`, Taş Balta: `3.4x`, Demir Balta: `4.6x`
/// - Ahşap Kazma: taş/bazalt/sert kaya üzerinde `2.2x`, Taş Kazma: `3.2x`, Demir Kazma: `4.6x`
/// - Ahşap Kürek: toprak/çimen/kum/kar üzerinde `2.6x`, Taş Kürek: `3.8x`, Demir Kürek: `4.6x`
/// - Diğer durumlar: `evaluate_harvest` matrisine göre hesaplanır.
pub fn tool_speed_multiplier(active_item: Option<usize>, mat: u8) -> f32 {
    let ev = evaluate_harvest(active_item, mat);
    if ev.wrong_tool_penalty || ev.blocked_by_tool {
        1.0
    } else {
        ev.speed_mult.max(1.0)
    }
}

/// Aktif alet çarpanı uygulanmış kazma tıkı aralığı (saniye — Creative/hızlı kırma).
pub fn effective_hardness_interval(mat: u8, active_item: Option<usize>) -> f32 {
    let mult = tool_speed_multiplier(active_item, mat).max(1.0);
    (hardness_interval(mat) / mult).clamp(0.045, 0.34)
}

/// Survival modda seçili kırma boyutuna (`size_m`), malzeme sertliğine ve aktif alete göre
/// basılı tutarak kırma süresi (saniye).
/// - Sert taş/kaya malzemelerinde kazma kullanılmazsa `2.3x` sertlik cezası uygulanır;
///   böylece Ahşap Kazma ilk yapıldığında taş kazımında ~5 kat hız sıçraması hissedilir.
/// - Demir cevheri ve sert kayalarda Taş/Demir Kazma yoksa `3.5x` ceza uygulanır.
/// - 1 mikro-voksel (`0.0625 m`) boyuta orantılı olarak çok daha hızlı kırılır.
pub fn break_duration_s(mat: u8, size_m: f32, active_item: Option<usize>) -> f32 {
    let h = material::props(mat).hardness.max(0.4);
    let base_half_m = (0.55 + h * 0.16).clamp(0.60, 2.20);
    let size_ratio = (size_m / SURVIVAL_MAX_CARVE_M).clamp(0.125, 10.0);
    let size_scale = if size_ratio <= 1.0 {
        size_ratio.powf(0.68)
    } else {
        1.0 + (size_ratio - 1.0) * 0.35
    };
    let ev = evaluate_harvest(active_item, mat);
    let mult = ev.speed_mult.max(0.25);
    let bare_rock_penalty = if ev.blocked_by_tool {
        3.5
    } else if matches!(ev.class, HarvestClass::SoftRock | HarvestClass::HardRock)
        && ev.wrong_tool_penalty
    {
        2.3
    } else {
        1.0
    };
    ((base_half_m * size_scale * bare_rock_penalty) / mult).clamp(0.08, 4.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mining_speeds_follow_material_hardness() {
        assert!(hardness_interval(material::SNOW) < hardness_interval(material::DIRT));
        assert!(hardness_interval(material::DIRT) < hardness_interval(material::STONE));
        assert!(hardness_interval(material::STONE) < hardness_interval(material::BASALT));
        assert!(
            break_duration_s(material::STONE, 0.0625, None)
                < break_duration_s(material::STONE, 0.25, None)
        );
        assert!(
            break_duration_s(material::STONE, 0.25, None)
                < break_duration_s(material::STONE, 0.50, None)
        );
        assert!(
            break_duration_s(
                material::STONE,
                0.50,
                Some(crate::catalog::ITEM_STONE_PICKAXE)
            ) < break_duration_s(material::STONE, 0.50, None)
        );
    }

    #[test]
    fn test_tool_speed_multipliers_for_axe_and_pickaxe() {
        let wood_axe = Some(crate::catalog::ITEM_WOOD_AXE);
        let wood_pick = Some(crate::catalog::ITEM_WOOD_PICKAXE);
        let wood_shovel = Some(crate::catalog::ITEM_WOOD_SHOVEL);
        let axe = Some(crate::catalog::ITEM_STONE_AXE);
        let pick = Some(crate::catalog::ITEM_STONE_PICKAXE);
        let shovel = Some(crate::catalog::ITEM_STONE_SHOVEL);

        assert!((tool_speed_multiplier(wood_axe, material::WOOD) - 2.1).abs() < 1e-5);
        assert!((tool_speed_multiplier(wood_pick, material::STONE) - 2.2).abs() < 1e-5);
        assert!((tool_speed_multiplier(wood_shovel, material::DIRT) - 2.6).abs() < 1e-5);
        assert!((tool_speed_multiplier(axe, material::WOOD) - 3.4).abs() < 1e-5);
        assert!((tool_speed_multiplier(axe, material::PINE_WOOD) - 3.4).abs() < 1e-5);
        assert!((tool_speed_multiplier(axe, material::STONE) - 1.0).abs() < 1e-5);

        assert!((tool_speed_multiplier(pick, material::STONE) - 3.2).abs() < 1e-5);
        assert!((tool_speed_multiplier(pick, material::BASALT) - 3.2).abs() < 1e-5);
        assert!((tool_speed_multiplier(pick, material::WOOD) - 1.0).abs() < 1e-5);
        assert!((tool_speed_multiplier(shovel, material::GRASS) - 3.8).abs() < 1e-5);
        assert!((tool_speed_multiplier(None, material::STONE) - 1.0).abs() < 1e-5);

        // Kazmasız taş kırma, Ahşap Kazma ile kırmaya göre belirgin (> 4x) yavaş olmalı
        let bare_stone = break_duration_s(material::STONE, 0.50, None);
        let wood_pick_stone = break_duration_s(material::STONE, 0.50, wood_pick);
        let stone_pick_stone = break_duration_s(material::STONE, 0.50, pick);
        assert!(bare_stone > wood_pick_stone * 4.0);
        assert!(stone_pick_stone < wood_pick_stone);

        assert!(
            effective_hardness_interval(material::STONE, pick)
                < effective_hardness_interval(material::STONE, None)
        );
        assert!(
            effective_hardness_interval(material::WOOD, axe)
                < effective_hardness_interval(material::WOOD, None)
        );
    }

    #[test]
    fn test_mining_target_lock_allows_drift_inside_and_cancels_outside() {
        let mut m = MiningState::default();
        m.held = true;
        m.interval = 1.0;
        m.timer = 0.5;
        m.target_center = Some(DVec3::new(10.0, 5.0, 10.0));
        m.target_half_m = 0.25;
        m.target_sphere = false;

        assert!((m.progress_01() - 0.5).abs() < 1e-5);
        // Alan içinde hafifçe başka voksele kayma geçerli kalır
        assert!(m.is_point_inside_target(DVec3::new(10.20, 5.15, 9.85)));
        // Alan dışına çıkınca iptal sinyali verir
        assert!(!m.is_point_inside_target(DVec3::new(10.60, 5.0, 10.0)));

        m.target_sphere = true;
        assert!(m.is_point_inside_target(DVec3::new(10.15, 5.15, 10.0)));
        assert!(!m.is_point_inside_target(DVec3::new(10.40, 5.40, 10.0)));
    }

    #[test]
    fn test_harvest_matrix_blocks_shovel_on_rock_and_requires_tier_for_hard_rock() {
        let shovel = Some(crate::catalog::ITEM_STONE_SHOVEL);
        let wood_pick = Some(crate::catalog::ITEM_WOOD_PICKAXE);
        let stone_pick = Some(crate::catalog::ITEM_STONE_PICKAXE);
        let iron_pick = Some(crate::catalog::ITEM_IRON_PICKAXE);
        let iron_axe = Some(crate::catalog::ITEM_IRON_AXE);
        let stone_sword = Some(crate::catalog::ITEM_STONE_SWORD);

        // Kürek yumuşak toprakta hızlı, taş ve sert kayada engelli (#16, #17)
        let sh_dirt = evaluate_harvest(shovel, material::DIRT);
        assert!(sh_dirt.can_harvest && !sh_dirt.blocked_by_tool && sh_dirt.speed_mult > 3.0);
        let sh_gravel = evaluate_harvest(shovel, material::WET_GRAVEL);
        assert!(sh_gravel.can_harvest && !sh_gravel.blocked_by_tool);
        let sh_stone = evaluate_harvest(shovel, material::STONE);
        assert!(!sh_stone.can_harvest && sh_stone.blocked_by_tool);
        let sh_iron = evaluate_harvest(shovel, material::IRON_ORE);
        assert!(!sh_iron.can_harvest && sh_iron.blocked_by_tool);

        // Sert kaya ve demir cevheri: Ahşap Kazma/El hasat edemez, Taş/Demir Kazma edebilir
        assert!(evaluate_harvest(None, material::IRON_ORE).blocked_by_tool);
        assert!(evaluate_harvest(wood_pick, material::IRON_ORE).blocked_by_tool);
        assert!(evaluate_harvest(stone_pick, material::IRON_ORE).can_harvest);
        assert!(evaluate_harvest(iron_pick, material::BASALT).can_harvest);
        assert!(evaluate_harvest(Some(crate::catalog::ITEM_COPPER_PICKAXE), material::COPPER_ORE).can_harvest);
        assert!(evaluate_harvest(Some(crate::catalog::ITEM_COPPER_PICKAXE), material::GOLD_ORE).blocked_by_tool);
        assert!(evaluate_harvest(iron_pick, material::GOLD_ORE).can_harvest);
        assert!(evaluate_harvest(Some(crate::catalog::ITEM_CRYSTAL_PICKAXE), material::CRYSTAL_ORE).can_harvest);
        assert!(evaluate_harvest(Some(crate::catalog::ITEM_CRYSTAL_PICKAXE), material::MANTLE_CRUST).blocked_by_tool);

        // Balta odunda hızlı, kılıç yapraklarda hızlı
        assert!(evaluate_harvest(iron_axe, material::WOOD).speed_mult > 4.0);
        assert!(evaluate_harvest(stone_sword, material::LEAVES).speed_mult > 2.0);
    }

    #[test]
    fn test_area_demolish_bounds_and_confirm_job() {
        let mut st = AreaDemolishState::default();
        assert!(st.toggle());
        st.set_start(DVec3::new(0.0, 10.0, 0.0), Vec3::Y);
        st.update_end(DVec3::new(40.0, 10.0, -40.0), false);
        let (bmin, bmax) = st.preview_bounds().unwrap();
        assert!((bmax.x - bmin.x - AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M).abs() < 1e-6);
        assert!((bmax.z - bmin.z - AREA_DEMOLISH_MAX_SPAN_SURVIVAL_M).abs() < 1e-6);

        st.adjust_extra_y(4);
        let (_bmin2, bmax2) = st.preview_bounds().unwrap();
        assert!(bmax2.y > bmax.y);

        let job = st.confirm(true, false).expect("job created");
        assert!(job.soft_only);
        assert!(job.min_v[1] >= 1);
        assert_eq!(job.cursor_vz, job.min_v[2]);
        assert!(st.is_busy());
        assert!(st.start.is_none());
    }
}
