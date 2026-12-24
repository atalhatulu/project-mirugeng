//! Taş Ocak (`ITEM_FURNACE`) eritme/pişirme sistemi ve yiyecek yeme animasyon durumu.
//!
//! Bu modül yalnızca saf veri modelleri, yakıt/tarif tabloları ve birim testlerini içerir.
//! Çizim, kaydetme (`SHL3`) ve dünya etkileşimi `core-integrator` tarafından bağlanır.

use glam::{DVec3, Vec3};

use crate::catalog::{
    ITEM_BERRY, ITEM_COAL, ITEM_COOKED_FOOD, ITEM_COPPER_INGOT, ITEM_COPPER_ORE, ITEM_FURNACE,
    ITEM_GOLD_INGOT, ITEM_GOLD_ORE, ITEM_IRON_INGOT, ITEM_IRON_ORE, ITEM_RAW_MEAT, ITEM_STICK,
};

/// Ahşap blok katalog indeksi (`CATALOG_ITEMS[2]`).
pub const ITEM_WOOD_BLOCK: usize = 2;

/// Tek bir eritme/pişirme tarifinin sonucu ve süresi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmeltRecipe {
    pub output_item: usize,
    pub cook_duration: f32,
}

/// Yakıt olarak yakılabilen eşyanın saniye cinsinden yanma süresi.
pub fn fuel_burn_seconds(item_id: usize) -> Option<f32> {
    match item_id {
        ITEM_COAL => Some(40.0),
        ITEM_WOOD_BLOCK => Some(16.0),
        ITEM_STICK => Some(6.0),
        _ => None,
    }
}

/// Ocakta eritilebilen/pişirilebilen girdilerin tarif tablosu.
pub fn smelt_recipe(item_id: usize) -> Option<SmeltRecipe> {
    match item_id {
        ITEM_RAW_MEAT => Some(SmeltRecipe {
            output_item: ITEM_COOKED_FOOD,
            cook_duration: 6.0,
        }),
        ITEM_BERRY => Some(SmeltRecipe {
            output_item: ITEM_COOKED_FOOD,
            cook_duration: 5.0,
        }),
        ITEM_IRON_ORE => Some(SmeltRecipe {
            output_item: ITEM_IRON_INGOT,
            cook_duration: 8.0,
        }),
        ITEM_COPPER_ORE => Some(SmeltRecipe {
            output_item: ITEM_COPPER_INGOT,
            cook_duration: 7.0,
        }),
        ITEM_GOLD_ORE => Some(SmeltRecipe {
            output_item: ITEM_GOLD_INGOT,
            cook_duration: 9.0,
        }),
        ITEM_WOOD_BLOCK => Some(SmeltRecipe {
            output_item: ITEM_COAL,
            cook_duration: 7.0,
        }),
        _ => None,
    }
}

/// `PlacedFurnace::tick` çağrısının dış dünyaya bildirdiği olay özeti.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FurnaceTickResult {
    pub is_burning: bool,
    pub completed_smelts: u32,
    pub emit_ember: bool,
}

/// Dünyaya yerleştirilen tek bütün Taş Ocak (pişirme/eritme + `SHL3` kalıcılığı).
#[derive(Debug, Clone)]
pub struct PlacedFurnace {
    pub pos: DVec3,
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub yaw: u8,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
    pub input_item: Option<usize>,
    pub input_count: u32,
    pub fuel_item: Option<usize>,
    pub fuel_count: u32,
    pub output_item: Option<usize>,
    pub output_count: u32,
    pub burn_time_left: f32,
    pub burn_time_max: f32,
    pub cook_progress: f32,
    pub cook_duration: f32,
}

impl PlacedFurnace {
    pub fn new(
        pos: DVec3,
        aabb_min: DVec3,
        aabb_max: DVec3,
        yaw: u8,
        undo_edits: Vec<(i32, i32, i32, u8)>,
    ) -> Self {
        Self {
            pos,
            aabb_min,
            aabb_max,
            yaw,
            undo_edits,
            input_item: None,
            input_count: 0,
            fuel_item: None,
            fuel_count: 0,
            output_item: None,
            output_count: 0,
            burn_time_left: 0.0,
            burn_time_max: 0.0,
            cook_progress: 0.0,
            cook_duration: 6.0,
        }
    }

    pub fn is_burning(&self) -> bool {
        self.burn_time_left > 0.0
    }

    pub fn burn_ratio(&self) -> f32 {
        if self.burn_time_max <= 0.0 {
            0.0
        } else {
            (self.burn_time_left / self.burn_time_max).clamp(0.0, 1.0)
        }
    }

    pub fn cook_ratio(&self) -> f32 {
        if self.cook_duration <= 0.0 {
            0.0
        } else {
            (self.cook_progress / self.cook_duration).clamp(0.0, 1.0)
        }
    }

    /// Ocak ön yüzündeki kor/duman efektlerinin çıkacağı dünya koordinatı.
    pub fn flame_pos(&self) -> Vec3 {
        let forward = match self.yaw & 3 {
            0 => Vec3::new(0.0, 0.0, 1.0),
            1 => Vec3::new(1.0, 0.0, 0.0),
            2 => Vec3::new(0.0, 0.0, -1.0),
            _ => Vec3::new(-1.0, 0.0, 0.0),
        };
        let center = ((self.aabb_min + self.aabb_max) * 0.5).as_vec3();
        Vec3::new(center.x, self.aabb_min.y as f32 + 0.35, center.z) + forward * 0.56
    }

    pub fn can_load_input(&self, item_id: usize) -> bool {
        let Some(recipe) = smelt_recipe(item_id) else {
            return false;
        };
        let input_ok = self.input_count == 0 || self.input_item == Some(item_id);
        let output_ok = self.output_count == 0 || self.output_item == Some(recipe.output_item);
        input_ok && output_ok
    }

    pub fn can_load_fuel(&self, item_id: usize) -> bool {
        if fuel_burn_seconds(item_id).is_none() {
            return false;
        }
        self.fuel_count == 0 || self.fuel_item == Some(item_id)
    }

    /// Girdi yuvasına en fazla `count` adet eşya yükler, kabul edilen adedi döndürür.
    pub fn load_input(&mut self, item_id: usize, count: u32) -> u32 {
        if count == 0 || !self.can_load_input(item_id) {
            return 0;
        }
        let max_stack = 64u32;
        let room = max_stack.saturating_sub(self.input_count);
        let take = count.min(room);
        if take == 0 {
            return 0;
        }
        self.input_item = Some(item_id);
        self.input_count += take;
        if let Some(recipe) = smelt_recipe(item_id) {
            self.cook_duration = recipe.cook_duration;
        }
        take
    }

    /// Yakıt yuvasına en fazla `count` adet yakıt yükler, kabul edilen adedi döndürür.
    pub fn load_fuel(&mut self, item_id: usize, count: u32) -> u32 {
        if count == 0 || !self.can_load_fuel(item_id) {
            return 0;
        }
        let max_stack = 64u32;
        let room = max_stack.saturating_sub(self.fuel_count);
        let take = count.min(room);
        if take == 0 {
            return 0;
        }
        self.fuel_item = Some(item_id);
        self.fuel_count += take;
        take
    }

    /// Hazır çıktıyı alır ve yuvayı temizler.
    pub fn take_output(&mut self) -> Option<(usize, u32)> {
        let item = self.output_item?;
        if self.output_count == 0 {
            self.output_item = None;
            return None;
        }
        let count = self.output_count;
        self.output_item = None;
        self.output_count = 0;
        Some((item, count))
    }

    /// Ocak kırıldığında kendisini ve içindeki tüm eşyaları düşürmek için toplar.
    pub fn drop_all_items(&mut self) -> Vec<(usize, u32)> {
        let mut drops = vec![(ITEM_FURNACE, 1)];
        if let Some(item) = self.input_item.take() {
            if self.input_count > 0 {
                drops.push((item, self.input_count));
            }
        }
        self.input_count = 0;
        if let Some(item) = self.fuel_item.take() {
            if self.fuel_count > 0 {
                drops.push((item, self.fuel_count));
            }
        }
        self.fuel_count = 0;
        if let Some(item) = self.output_item.take() {
            if self.output_count > 0 {
                drops.push((item, self.output_count));
            }
        }
        self.output_count = 0;
        drops
    }

    /// Ocağı `dt` saniye ilerletir: yakıt tüketir, eritme yapar ve kor efekt sinyali üretir.
    pub fn tick(&mut self, dt: f32) -> FurnaceTickResult {
        if !self.burn_time_left.is_finite() || self.burn_time_left < 0.0 {
            self.burn_time_left = 0.0;
        }
        if !self.burn_time_max.is_finite() || self.burn_time_max < 0.0 {
            self.burn_time_max = 0.0;
        }
        if !self.cook_progress.is_finite() || self.cook_progress < 0.0 {
            self.cook_progress = 0.0;
        }
        if !self.cook_duration.is_finite() || self.cook_duration <= 0.0 {
            self.cook_duration = 6.0;
        }
        let mut res = FurnaceTickResult::default();
        if !dt.is_finite() || dt <= 0.0 {
            res.is_burning = self.is_burning();
            return res;
        }
        let mut remaining = dt;
        // Çok uzun karelerde bile kararlı adım (güvenlik sınırı).
        let mut guard = 0usize;
        while remaining > 0.0 && guard < 128 {
            guard += 1;
            let recipe = self
                .input_item
                .filter(|_| self.input_count > 0)
                .and_then(smelt_recipe)
                .filter(|r| self.output_count == 0 || self.output_item == Some(r.output_item));

            if let Some(r) = recipe {
                self.cook_duration = r.cook_duration;
                if self.burn_time_left <= 0.0 {
                    if let Some(fuel_id) = self.fuel_item.filter(|_| self.fuel_count > 0) {
                        if let Some(burn_s) = fuel_burn_seconds(fuel_id) {
                            self.fuel_count -= 1;
                            if self.fuel_count == 0 {
                                self.fuel_item = None;
                            }
                            self.burn_time_left = burn_s;
                            self.burn_time_max = burn_s;
                        }
                    }
                }
            }

            if self.burn_time_left <= 0.0 {
                self.burn_time_left = 0.0;
                // Ateş sönünce pişme ilerlemesi yavaşça soğur.
                self.cook_progress = (self.cook_progress - remaining * 0.5).max(0.0);
                break;
            }

            let step = remaining.min(self.burn_time_left);
            self.burn_time_left -= step;
            remaining -= step;
            res.is_burning = true;

            if let Some(r) = recipe {
                self.cook_progress += step;
                if self.cook_progress >= r.cook_duration {
                    self.cook_progress -= r.cook_duration;
                    self.input_count = self.input_count.saturating_sub(1);
                    if self.input_count == 0 {
                        self.input_item = None;
                        self.cook_progress = 0.0;
                    }
                    self.output_item = Some(r.output_item);
                    self.output_count = self.output_count.saturating_add(1);
                    res.completed_smelts += 1;
                }
            } else {
                self.cook_progress = (self.cook_progress - step * 0.5).max(0.0);
            }
        }
        res.is_burning = self.is_burning() || res.is_burning;
        res.emit_ember = res.is_burning;
        res
    }

    /// Crosshair altındaki bağlamsal `[E]` etkileşim ipucunu döndürür.
    pub fn smart_interact_hint(&self, active_item: Option<usize>) -> &'static str {
        if self.output_count > 0 {
            return "[E] PISENI AL";
        }
        if let Some(item) = active_item {
            if self.can_load_input(item) && self.input_count < 64 {
                return "[E] OCAGA KOY";
            }
            if self.can_load_fuel(item) && self.fuel_count < 64 {
                return "[E] YAKIT EKLE";
            }
        }
        if self.is_burning() {
            "OCAK YANIYOR"
        } else {
            "TAS OCAK (YAKIT/GIDA EKLE)"
        }
    }
}

/// Yiyecek yeme sırasında üretilecek kırıntı parçacığı türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EatCrumbKind {
    Berry,
    CookedMeat,
    RawMeat,
}

pub const EAT_DURATION_S: f32 = 1.15;
pub const EAT_BITE_INTERVAL_S: f32 = 0.30;

/// Yeme animasyonu durumu (sağ tık -> ağza götürme -> ritmik çiğneme -> tüketme).
#[derive(Debug, Clone, Copy, Default)]
pub struct EatingState {
    pub active_item: Option<usize>,
    pub slot_idx: usize,
    pub elapsed: f32,
    pub bite_count: u8,
}

/// `EatingState::tick` çıktısı.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EatTickResult {
    pub finished: bool,
    pub item_consumed: Option<usize>,
    pub bite_triggered: bool,
    pub phase_01: f32,
    pub camera_pitch_dip: f32,
    pub crumb_kind: EatCrumbKind,
}

impl EatingState {
    pub const fn new() -> Self {
        Self {
            active_item: None,
            slot_idx: 0,
            elapsed: 0.0,
            bite_count: 0,
        }
    }

    pub fn is_eating(&self) -> bool {
        self.active_item.is_some()
    }

    pub fn phase_01(&self) -> f32 {
        if !self.is_eating() {
            0.0
        } else {
            (self.elapsed / EAT_DURATION_S).clamp(0.0, 1.0)
        }
    }

    /// `hud_data` `(509, 951)` baytı için `0..=255` kodlanmış faz.
    pub fn phase_u8(&self) -> u8 {
        (self.phase_01() * 255.0).round() as u8
    }

    pub fn start(&mut self, slot_idx: usize, item_id: usize) {
        self.active_item = Some(item_id);
        self.slot_idx = slot_idx;
        self.elapsed = 0.0;
        self.bite_count = 0;
    }

    pub fn cancel(&mut self) {
        self.active_item = None;
        self.elapsed = 0.0;
        self.bite_count = 0;
    }

    pub fn crumb_kind_for(item_id: usize) -> EatCrumbKind {
        match item_id {
            ITEM_COOKED_FOOD => EatCrumbKind::CookedMeat,
            ITEM_RAW_MEAT => EatCrumbKind::RawMeat,
            _ => EatCrumbKind::Berry,
        }
    }

    /// Aktif slot değişirse veya eşya biterse yemeyi tüketmeden iptal eder.
    pub fn tick(
        &mut self,
        dt: f32,
        current_slot: usize,
        current_item: Option<usize>,
    ) -> EatTickResult {
        let Some(item_id) = self.active_item else {
            return EatTickResult {
                finished: false,
                item_consumed: None,
                bite_triggered: false,
                phase_01: 0.0,
                camera_pitch_dip: 0.0,
                crumb_kind: EatCrumbKind::Berry,
            };
        };
        if current_slot != self.slot_idx || current_item != Some(item_id) {
            self.cancel();
            return EatTickResult {
                finished: false,
                item_consumed: None,
                bite_triggered: false,
                phase_01: 0.0,
                camera_pitch_dip: 0.0,
                crumb_kind: Self::crumb_kind_for(item_id),
            };
        }

        fn chew_pitch_offset(phase: f32) -> f32 {
            if (0.18..0.90).contains(&phase) {
                let env = ((phase - 0.18) / 0.72 * std::f32::consts::PI).sin();
                -env * (phase * std::f32::consts::TAU * 3.5).sin().abs() * 0.008
            } else {
                0.0
            }
        }
        let prev_phase = (self.elapsed / EAT_DURATION_S).clamp(0.0, 1.0);
        let dt_safe = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.elapsed += dt_safe;
        let phase = (self.elapsed / EAT_DURATION_S).clamp(0.0, 1.0);
        let expected_bites = ((self.elapsed / EAT_BITE_INTERVAL_S).floor() as u8).min(4);
        let mut bite_triggered = false;
        if self.elapsed >= 0.18 && expected_bites > self.bite_count && phase < 0.96 {
            self.bite_count = expected_bites;
            bite_triggered = true;
        }
        // Çiğneme sırasında sıfır-toplamlı hafif kamera eğim salınımı (kalıcı kayma yok).
        let camera_pitch_dip = chew_pitch_offset(phase) - chew_pitch_offset(prev_phase);

        if self.elapsed >= EAT_DURATION_S {
            self.cancel();
            return EatTickResult {
                finished: true,
                item_consumed: Some(item_id),
                bite_triggered,
                phase_01: 1.0,
                camera_pitch_dip,
                crumb_kind: Self::crumb_kind_for(item_id),
            };
        }
        EatTickResult {
            finished: false,
            item_consumed: None,
            bite_triggered,
            phase_01: phase,
            camera_pitch_dip,
            crumb_kind: Self::crumb_kind_for(item_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_furnace() -> PlacedFurnace {
        PlacedFurnace::new(
            DVec3::ZERO,
            DVec3::new(-0.5, 0.0, -0.5),
            DVec3::new(0.5, 1.0, 0.5),
            0,
            Vec::new(),
        )
    }

    #[test]
    fn test_furnace_smelts_raw_meat_with_wood_fuel() {
        let mut f = test_furnace();
        assert_eq!(f.load_input(ITEM_RAW_MEAT, 2), 2);
        assert_eq!(f.load_fuel(ITEM_WOOD_BLOCK, 1), 1);

        let r1 = f.tick(3.0);
        assert!(r1.is_burning);
        assert_eq!(r1.completed_smelts, 0);
        assert!(f.cook_ratio() > 0.4 && f.cook_ratio() < 0.6);

        let r2 = f.tick(3.1);
        assert_eq!(r2.completed_smelts, 1);
        assert_eq!(f.output_item, Some(ITEM_COOKED_FOOD));
        assert_eq!(f.output_count, 1);
        assert_eq!(f.input_count, 1);

        let taken = f.take_output();
        assert_eq!(taken, Some((ITEM_COOKED_FOOD, 1)));
        assert_eq!(f.output_item, None);
    }

    #[test]
    fn test_furnace_smelts_wood_to_coal_and_iron_ore_to_ingot() {
        let mut f = test_furnace();
        assert_eq!(f.load_input(ITEM_WOOD_BLOCK, 1), 1);
        assert_eq!(f.load_fuel(ITEM_COAL, 1), 1);
        let r = f.tick(7.2);
        assert_eq!(r.completed_smelts, 1);
        assert_eq!(f.take_output(), Some((ITEM_COAL, 1)));

        assert_eq!(f.load_input(ITEM_IRON_ORE, 1), 1);
        let r2 = f.tick(8.2);
        assert_eq!(r2.completed_smelts, 1);
        assert_eq!(f.take_output(), Some((ITEM_IRON_INGOT, 1)));
    }

    #[test]
    fn test_furnace_drop_all_items_includes_furnace_and_contents() {
        let mut f = test_furnace();
        f.load_input(ITEM_BERRY, 3);
        f.load_fuel(ITEM_STICK, 2);
        f.output_item = Some(ITEM_COOKED_FOOD);
        f.output_count = 1;
        let drops = f.drop_all_items();
        assert!(drops.contains(&(ITEM_FURNACE, 1)));
        assert!(drops.contains(&(ITEM_BERRY, 3)));
        assert!(drops.contains(&(ITEM_STICK, 2)));
        assert!(drops.contains(&(ITEM_COOKED_FOOD, 1)));
        assert_eq!(f.input_count, 0);
        assert_eq!(f.fuel_count, 0);
        assert_eq!(f.output_count, 0);
    }

    #[test]
    fn test_eating_state_bites_completion_and_cancel() {
        let mut eat = EatingState::new();
        assert!(!eat.is_eating());
        eat.start(2, ITEM_BERRY);
        assert!(eat.is_eating());

        let t1 = eat.tick(0.32, 2, Some(ITEM_BERRY));
        assert!(!t1.finished);
        assert!(t1.bite_triggered);
        assert_eq!(t1.crumb_kind, EatCrumbKind::Berry);

        // Slot değişirse tüketmeden iptal etmeli.
        let t_cancel = eat.tick(0.1, 3, Some(ITEM_COOKED_FOOD));
        assert!(!t_cancel.finished);
        assert_eq!(t_cancel.item_consumed, None);
        assert!(!eat.is_eating());

        eat.start(0, ITEM_COOKED_FOOD);
        let t_done = eat.tick(EAT_DURATION_S + 0.05, 0, Some(ITEM_COOKED_FOOD));
        assert!(t_done.finished);
        assert_eq!(t_done.item_consumed, Some(ITEM_COOKED_FOOD));
        assert!(!eat.is_eating());
    }
}
