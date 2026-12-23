//! Depolama ve istasyon veri modelleri: 27 slotlu Sandık (`PlacedChest`),
//! Çalışma Masası (`PlacedWorkbench`) ve ekilebilir ekin (`PlantedCrop`).
//!
//! Bu modül yalnızca saf veri yapıları, envanter aktarım mantığı, büyüme/hasat
//! kuralları ve birim testlerini içerir. Çizim, yerleşim ve girdi bağlantıları
//! `main.rs` / `app_world.rs` / `app_render.rs` tarafından yapılır.

use glam::DVec3;

use crate::catalog::{CATALOG_ITEMS, ITEM_FIBER, ITEM_PETAL, ITEM_SEEDS};
use crate::inventory::{max_stack_for, InventoryState, ItemStack};

/// Sandık içindeki toplam slot sayısı (3x9).
pub const CHEST_SLOTS: usize = 27;

/// Ekinin her büyüme aşaması için gereken süre (saniye).
/// `0 -> 1 -> 2` (2 aşama) toplam ~60 saniyede olgunlaşır.
pub const CROP_STAGE_SECONDS: f32 = 30.0;

/// Ekinin olgun (hasat edilebilir) aşama indeksi.
pub const CROP_MATURE_STAGE: u8 = 2;

/// Ekin türü sabitleri.
pub const CROP_KIND_FIBER: u8 = 0;
pub const CROP_KIND_PETAL: u8 = 1;

/// Dünyaya yerleştirilen 27 slotlu Sandık (`ITEM_CHEST`).
#[derive(Debug, Clone)]
pub struct PlacedChest {
    pub pos: DVec3,
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub yaw: u8,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
    pub slots: [Option<ItemStack>; CHEST_SLOTS],
}

impl PlacedChest {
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
            slots: [None; CHEST_SLOTS],
        }
    }

    /// Eşyayı önce aynı türdeki kısmi yığınlarla birleştirir (`max_stack_for`),
    /// kalanı boş slotlara yerleştirir ve sığmayan miktarı döndürür.
    ///
    /// Aletler/yığınlanmayan eşyalar (`max_stack_for == 1`) mevcut slotlara
    /// birleştirilmez ve `durability` değeri korunarak boş slota konur.
    pub fn insert_item(&mut self, item: usize, mut count: u32, durability: u16) -> u32 {
        if count == 0 || item >= CATALOG_ITEMS.len() {
            return count;
        }
        let max_stack = max_stack_for(item).max(1);
        if max_stack > 1 {
            for slot in self.slots.iter_mut() {
                let Some(st) = slot.as_mut() else {
                    continue;
                };
                if st.item == item && st.count < max_stack {
                    let room = max_stack - st.count;
                    let put = room.min(count);
                    st.count += put;
                    count -= put;
                    if count == 0 {
                        return 0;
                    }
                }
            }
        }
        for slot in self.slots.iter_mut() {
            if slot.is_none() && count > 0 {
                let put = max_stack.min(count);
                *slot = Some(ItemStack {
                    item,
                    count: put,
                    durability,
                });
                count -= put;
                if count == 0 {
                    return 0;
                }
            }
        }
        count
    }

    /// Verilen slotu boşaltıp içindeki yığını döndürür.
    #[allow(dead_code)]
    pub fn take_slot(&mut self, slot: usize) -> Option<ItemStack> {
        if slot >= CHEST_SLOTS {
            return None;
        }
        self.slots[slot].take()
    }

    /// Sandık kırıldığında/kaldırıldığında tüm dolu slotları boşaltıp döndürür.
    pub fn drop_all_items(&mut self) -> Vec<ItemStack> {
        let mut drops = Vec::new();
        for slot in self.slots.iter_mut() {
            if let Some(st) = slot.take() {
                if st.count > 0 {
                    drops.push(st);
                }
            }
        }
        drops
    }

    /// Envanter slotundaki yığını (tam veya kısmi) sandığa taşır.
    /// Alet dayanıklılığı korunur; sandık tamamen doluysa veya slot geçersizse
    /// `false` döner ve hiçbir eşya kaybolmaz.
    pub fn shift_transfer_to_chest(&mut self, inv: &mut InventoryState, inv_slot: usize) -> bool {
        if inv_slot >= inv.slots.len() {
            return false;
        }
        let Some(st) = inv.slots[inv_slot] else {
            return false;
        };
        if st.count == 0 || st.item >= CATALOG_ITEMS.len() {
            return false;
        }
        let leftover = self.insert_item(st.item, st.count, st.durability);
        if leftover == st.count {
            return false;
        }
        if leftover == 0 {
            inv.slots[inv_slot] = None;
        } else {
            inv.slots[inv_slot] = Some(ItemStack {
                count: leftover,
                ..st
            });
        }
        true
    }

    /// Sandık slotundaki yığını (tam veya kısmi) envantere taşır.
    /// Alet dayanıklılığı korunur; envanter tamamen doluysa veya slot geçersizse
    /// `false` döner ve hiçbir eşya kaybolmaz.
    pub fn shift_transfer_from_chest(
        &mut self,
        chest_slot: usize,
        inv: &mut InventoryState,
    ) -> bool {
        if chest_slot >= CHEST_SLOTS {
            return false;
        }
        let Some(st) = self.slots[chest_slot] else {
            return false;
        };
        if st.count == 0 || st.item >= CATALOG_ITEMS.len() {
            return false;
        }
        match inv.add_stack(st) {
            None => {
                self.slots[chest_slot] = None;
                true
            }
            Some(rest) => {
                if rest.count == st.count {
                    false
                } else {
                    self.slots[chest_slot] = Some(rest);
                    true
                }
            }
        }
    }
}

/// Dünyaya yerleştirilen Çalışma Masası (`ITEM_WORKBENCH`).
#[derive(Debug, Clone)]
pub struct PlacedWorkbench {
    pub pos: DVec3,
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub yaw: u8,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
}

impl PlacedWorkbench {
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
        }
    }

    /// Oyuncunun herhangi bir çalışma masasının `radius` metre içinde olup olmadığını kontrol eder.
    pub fn is_player_near(
        workbenches: &[PlacedWorkbench],
        player_pos: DVec3,
        radius: f64,
    ) -> bool {
        if !player_pos.is_finite() || !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let r2 = radius * radius;
        workbenches
            .iter()
            .any(|wb| wb.pos.is_finite() && wb.pos.distance_squared(player_pos) <= r2)
    }
}

/// Toprağa ekilen büyüyebilir ekin (`ITEM_SEEDS`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlantedCrop {
    pub pos: DVec3,
    /// `0` = filiz, `1` = büyüyor, `2` = olgun / hasat edilebilir.
    pub stage: u8,
    pub timer_s: f32,
    /// `0` = lif/ot (`CROP_KIND_FIBER`), `1` = çiçek/yaprak (`CROP_KIND_PETAL`).
    pub kind: u8,
}

impl PlantedCrop {
    pub fn new(pos: DVec3, kind: u8) -> Self {
        Self {
            pos,
            stage: 0,
            timer_s: 0.0,
            kind: kind.min(1),
        }
    }

    /// Tüm ekinlerin büyüme sayacını ilerletir; `NaN`/`Inf`/negatif `dt` veya sayaç değerlerini güvenli şekilde yoksayar/sıfırlar.
    pub fn tick_all(crops: &mut [PlantedCrop], dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        for crop in crops.iter_mut() {
            if !crop.timer_s.is_finite() || crop.timer_s < 0.0 {
                crop.timer_s = 0.0;
            }
            if crop.stage >= CROP_MATURE_STAGE {
                crop.stage = CROP_MATURE_STAGE;
                crop.timer_s = 0.0;
                continue;
            }
            crop.timer_s += dt;
            while crop.stage < CROP_MATURE_STAGE && crop.timer_s >= CROP_STAGE_SECONDS {
                crop.timer_s -= CROP_STAGE_SECONDS;
                crop.stage += 1;
            }
            if crop.stage >= CROP_MATURE_STAGE {
                crop.timer_s = 0.0;
            }
        }
    }

    pub fn is_mature(&self) -> bool {
        self.stage >= CROP_MATURE_STAGE
    }

    /// Hasat edildiğinde düşecek `(item_id, adet)` listesi.
    /// Olgun değilse ekilen tohumu geri verir (erken kırmada kayıp yaşanmaz).
    pub fn harvest_drops(&self) -> Vec<(usize, u32)> {
        if !self.is_mature() {
            return vec![(ITEM_SEEDS, 1)];
        }
        match self.kind {
            CROP_KIND_PETAL => vec![(ITEM_PETAL, 2), (ITEM_SEEDS, 2)],
            _ => vec![(ITEM_FIBER, 2), (ITEM_SEEDS, 2)],
        }
    }
}

/// `max_dist` metre içindeki en yakın sandığın indeksini döndürür.
#[allow(dead_code)]
pub fn find_nearest_chest(chests: &[PlacedChest], pos: DVec3, max_dist: f64) -> Option<usize> {
    if !pos.is_finite() || !max_dist.is_finite() || max_dist < 0.0 {
        return None;
    }
    let mut best_idx = None;
    let mut best_d2 = max_dist * max_dist;
    for (i, c) in chests.iter().enumerate() {
        if !c.pos.is_finite() {
            continue;
        }
        let d2 = c.pos.distance_squared(pos);
        if d2 <= best_d2 {
            best_d2 = d2;
            best_idx = Some(i);
        }
    }
    best_idx
}

/// `max_dist` metre içindeki en yakın ekinin indeksini döndürür.
pub fn find_nearest_crop(crops: &[PlantedCrop], pos: DVec3, max_dist: f64) -> Option<usize> {
    if !pos.is_finite() || !max_dist.is_finite() || max_dist < 0.0 {
        return None;
    }
    let mut best_idx = None;
    let mut best_d2 = max_dist * max_dist;
    for (i, c) in crops.iter().enumerate() {
        if !c.pos.is_finite() {
            continue;
        }
        let d2 = c.pos.distance_squared(pos);
        if d2 <= best_d2 {
            best_d2 = d2;
            best_idx = Some(i);
        }
    }
    best_idx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ITEM_STONE_PICKAXE, ITEM_WOOD_AXE};

    fn empty_chest(pos: DVec3) -> PlacedChest {
        PlacedChest::new(pos, pos - DVec3::splat(0.4), pos + DVec3::splat(0.4), 0, Vec::new())
    }

    fn total_item_in_chest(chest: &PlacedChest, item: usize) -> u32 {
        chest
            .slots
            .iter()
            .flatten()
            .filter(|s| s.item == item)
            .map(|s| s.count)
            .sum()
    }

    #[test]
    fn test_chest_insert_merge_and_overflow() {
        let mut chest = empty_chest(DVec3::ZERO);
        let max_s = max_stack_for(ITEM_FIBER); // 64
        assert_eq!(chest.insert_item(ITEM_FIBER, 40, 0), 0);
        assert_eq!(chest.slots[0], Some(ItemStack { item: ITEM_FIBER, count: 40, durability: 0 }));

        // Merges into slot 0 up to 64, remainder spills to slot 1.
        assert_eq!(chest.insert_item(ITEM_FIBER, 50, 0), 0);
        assert_eq!(chest.slots[0].map(|s| s.count), Some(max_s));
        assert_eq!(chest.slots[1].map(|s| s.count), Some(26));

        // Fill remaining capacity completely and verify leftover.
        let capacity_left = (CHEST_SLOTS as u32) * max_s - 90;
        let leftover = chest.insert_item(ITEM_FIBER, capacity_left + 17, 0);
        assert_eq!(leftover, 17);
        assert_eq!(total_item_in_chest(&chest, ITEM_FIBER), (CHEST_SLOTS as u32) * max_s);

        // Out-of-bounds item id and zero count return untouched.
        assert_eq!(chest.insert_item(999_999, 5, 0), 5);
        assert_eq!(chest.insert_item(ITEM_FIBER, 0, 0), 0);

        let dropped = chest.drop_all_items();
        assert_eq!(dropped.len(), CHEST_SLOTS);
        assert!(chest.slots.iter().all(Option::is_none));
    }

    #[test]
    fn test_chest_shift_transfer_partial_full_and_tool_durability() {
        let mut chest = empty_chest(DVec3::ZERO);
        let mut inv = InventoryState::empty();

        // Tool transfer to chest and back must preserve durability exactly.
        let tool = ItemStack {
            item: ITEM_STONE_PICKAXE,
            count: 1,
            durability: 37,
        };
        inv.slots[0] = Some(tool);
        assert!(chest.shift_transfer_to_chest(&mut inv, 0));
        assert!(inv.slots[0].is_none());
        assert_eq!(chest.slots[0], Some(tool));

        assert!(chest.shift_transfer_from_chest(0, &mut inv));
        assert!(chest.slots[0].is_none());
        assert_eq!(inv.slots[0], Some(tool));

        // Partial transfer TO chest when only 1 slot with 20 room remains (zero item loss).
        let max_s = max_stack_for(ITEM_FIBER); // 64
        for i in 0..(CHEST_SLOTS - 1) {
            chest.slots[i] = Some(ItemStack { item: ITEM_FIBER, count: max_s, durability: 0 });
        }
        chest.slots[CHEST_SLOTS - 1] = Some(ItemStack {
            item: ITEM_FIBER,
            count: max_s - 20,
            durability: 0,
        });
        inv.slots[1] = Some(ItemStack { item: ITEM_FIBER, count: 50, durability: 0 });
        assert!(chest.shift_transfer_to_chest(&mut inv, 1));
        assert_eq!(inv.slots[1].map(|s| s.count), Some(30));
        assert_eq!(chest.slots[CHEST_SLOTS - 1].map(|s| s.count), Some(max_s));
        // Now chest is completely full -> transfer returns false and preserves stack.
        assert!(!chest.shift_transfer_to_chest(&mut inv, 1));
        assert_eq!(inv.slots[1].map(|s| s.count), Some(30));

        // Partial transfer FROM chest when inventory has only 14 room left (zero item loss).
        let mut full_inv = InventoryState::empty();
        for i in 0..full_inv.slots.len() {
            full_inv.slots[i] = Some(ItemStack {
                item: ITEM_FIBER,
                count: max_s,
                durability: 0,
            });
        }
        full_inv.slots[5] = Some(ItemStack {
            item: ITEM_FIBER,
            count: max_s - 14,
            durability: 0,
        });
        let before_chest = total_item_in_chest(&chest, ITEM_FIBER);
        let before_inv = full_inv.count_item(ITEM_FIBER);
        assert!(chest.shift_transfer_from_chest(0, &mut full_inv));
        assert_eq!(chest.slots[0].map(|s| s.count), Some(max_s - 14));
        assert_eq!(full_inv.slots[5].map(|s| s.count), Some(max_s));
        assert_eq!(
            total_item_in_chest(&chest, ITEM_FIBER) + full_inv.count_item(ITEM_FIBER),
            before_chest + before_inv
        );
        // Now inventory is completely full -> transfer returns false and keeps chest stack intact.
        assert!(!chest.shift_transfer_from_chest(0, &mut full_inv));
        assert_eq!(chest.slots[0].map(|s| s.count), Some(max_s - 14));

        // Invalid slots and empty slots return false.
        assert!(!chest.shift_transfer_to_chest(&mut inv, 999));
        assert!(!chest.shift_transfer_to_chest(&mut inv, 5));
        assert!(!chest.shift_transfer_from_chest(999, &mut inv));
        assert!(chest.take_slot(999).is_none());

        // Second tool must NOT merge with an existing tool slot.
        let mut c2 = empty_chest(DVec3::ZERO);
        let axe1 = ItemStack { item: ITEM_WOOD_AXE, count: 1, durability: 12 };
        let axe2 = ItemStack { item: ITEM_WOOD_AXE, count: 1, durability: 44 };
        assert_eq!(c2.insert_item(axe1.item, axe1.count, axe1.durability), 0);
        assert_eq!(c2.insert_item(axe2.item, axe2.count, axe2.durability), 0);
        assert_eq!(c2.slots[0], Some(axe1));
        assert_eq!(c2.slots[1], Some(axe2));
    }

    #[test]
    fn test_workbench_proximity_and_nearest_helpers() {
        let wb = PlacedWorkbench::new(
            DVec3::new(10.0, 70.0, 0.0),
            DVec3::new(9.5, 70.0, -0.5),
            DVec3::new(10.5, 71.0, 0.5),
            1,
            vec![(1, 2, 3, 0)],
        );
        let list = [wb];
        assert!(PlacedWorkbench::is_player_near(&list, DVec3::new(12.0, 70.0, 0.0), 3.0));
        assert!(!PlacedWorkbench::is_player_near(&list, DVec3::new(14.0, 70.0, 0.0), 3.0));
        assert!(!PlacedWorkbench::is_player_near(&list, DVec3::new(f64::NAN, 0.0, 0.0), 5.0));
        assert!(!PlacedWorkbench::is_player_near(&list, DVec3::new(10.0, 70.0, 0.0), -1.0));
        assert!(!PlacedWorkbench::is_player_near(&list, DVec3::new(10.0, 70.0, 0.0), f64::INFINITY));

        let chests = [
            empty_chest(DVec3::new(5.0, 70.0, 0.0)),
            empty_chest(DVec3::new(1.5, 70.0, 0.0)),
        ];
        assert_eq!(find_nearest_chest(&chests, DVec3::new(0.0, 70.0, 0.0), 2.0), Some(1));
        assert_eq!(find_nearest_chest(&chests, DVec3::new(0.0, 70.0, 0.0), 1.0), None);
        assert_eq!(find_nearest_chest(&chests, DVec3::new(f64::NAN, 0.0, 0.0), 10.0), None);
    }

    #[test]
    fn test_crop_growth_nonfinite_dt_safety_and_harvest_drops() {
        let mut crops = [
            PlantedCrop::new(DVec3::new(0.0, 70.0, 0.0), CROP_KIND_FIBER),
            PlantedCrop::new(DVec3::new(2.0, 70.0, 0.0), CROP_KIND_PETAL),
        ];

        assert!(!crops[0].is_mature());
        assert_eq!(crops[0].harvest_drops(), vec![(ITEM_SEEDS, 1)]);

        // Non-finite and negative dt must be ignored.
        PlantedCrop::tick_all(&mut crops, f32::NAN);
        PlantedCrop::tick_all(&mut crops, f32::INFINITY);
        PlantedCrop::tick_all(&mut crops, -10.0);
        assert_eq!(crops[0].stage, 0);
        assert_eq!(crops[0].timer_s, 0.0);

        // Corrupt timer is sanitized instead of poisoning stage progression.
        crops[0].timer_s = f32::NAN;
        PlantedCrop::tick_all(&mut crops, 15.0);
        assert_eq!(crops[0].stage, 0);
        assert!((crops[0].timer_s - 15.0).abs() < 1e-4);

        // Advance past stage 1 (30s total) into stage 1.
        PlantedCrop::tick_all(&mut crops, 20.0);
        assert_eq!(crops[0].stage, 1);
        assert!((crops[0].timer_s - 5.0).abs() < 1e-4);
        assert_eq!(crops[1].stage, 1);
        assert!(!crops[0].is_mature());

        // Large valid dt advances both to mature stage 2 cleanly with timer reset to 0.
        PlantedCrop::tick_all(&mut crops, 100.0);
        assert!(crops[0].is_mature());
        assert_eq!(crops[0].stage, CROP_MATURE_STAGE);
        assert_eq!(crops[0].timer_s, 0.0);
        assert!(crops[1].is_mature());

        assert_eq!(crops[0].harvest_drops(), vec![(ITEM_FIBER, 2), (ITEM_SEEDS, 2)]);
        assert_eq!(crops[1].harvest_drops(), vec![(ITEM_PETAL, 2), (ITEM_SEEDS, 2)]);

        assert_eq!(find_nearest_crop(&crops, DVec3::new(1.8, 70.0, 0.0), 1.0), Some(1));
        assert_eq!(find_nearest_crop(&crops, DVec3::new(10.0, 70.0, 0.0), 1.0), None);
    }
}
