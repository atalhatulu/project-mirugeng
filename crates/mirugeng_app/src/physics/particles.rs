//! Küçük 6.25 cm uçuşan enkaz parçacıkları (kırma, aşınma ve ağaç kıymıkları).

use glam::{DVec3, Vec3};
use mirugeng_render::flora::{
    FloraInstance, DROP_SPECIES_COUNT, FLORA_SPECIES_COUNT, SPECIES_DROP_BASE, SPECIES_DROP_BLOCK,
    SPECIES_DROP_FOOD, SPECIES_DROP_LOG, SPECIES_DROP_STONE, SPECIES_DROP_TOOL, SPECIES_DROP_TORCH,
    SPECIES_PARTICLE_CUBE,
};
use mirugeng_voxel::material;

use crate::catalog::{
    ITEM_BERRY, ITEM_CAMPFIRE, ITEM_COAL, ITEM_COOKED_FOOD, ITEM_COPPER_AXE, ITEM_COPPER_ORE,
    ITEM_COPPER_PICKAXE, ITEM_COPPER_SHOVEL, ITEM_COPPER_SWORD, ITEM_CRYSTAL_AXE,
    ITEM_CRYSTAL_PICKAXE, ITEM_CRYSTAL_SHARD, ITEM_CRYSTAL_SHOVEL, ITEM_CRYSTAL_SWORD,
    ITEM_GOLD_AXE, ITEM_GOLD_ORE, ITEM_GOLD_PICKAXE, ITEM_GOLD_SHOVEL, ITEM_GOLD_SWORD,
    ITEM_IRON_AXE, ITEM_IRON_ORE, ITEM_IRON_PICKAXE, ITEM_IRON_SHOVEL, ITEM_IRON_SWORD,
    ITEM_RAW_MEAT, ITEM_STONE_AXE, ITEM_STONE_PICKAXE, ITEM_STONE_SHOVEL, ITEM_STONE_SWORD,
    ITEM_WOOD_AXE, ITEM_WOOD_PICKAXE, ITEM_WOOD_SHOVEL, ITEM_WOOD_SWORD,
};

const SPECIES_DROP_PICKAXE: usize = 69;
const SPECIES_DROP_SWORD: usize = 70;
const SPECIES_DROP_SHOVEL: usize = 71;
const SPECIES_DROP_MEAT: usize = 72;

use super::{DebrisSystem, GRAVITY_MPS2};

/// `SPECIES_PARTICLE_CUBE` 0.14 m genişlikli küptür; tam 6.25 cm (`0.0625 m`) voksel ölçeği:
const VOXEL_PARTICLE_SCALE: f32 = 0.0625 / 0.14;
const MAX_DEBRIS_CUBES: usize = 1024;
const MAX_ITEM_DROPS: usize = 192;
const ITEM_DROP_MAX_AGE_S: f32 = 300.0;

#[derive(Clone, Copy)]
pub(super) struct DebrisCube {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    yaw_vel: f32,
    base_scale: f32,
    color: [f32; 3],
    end_color: [f32; 3],
    gravity_scale: f32,
    age: f32,
    max_age: f32,
}

#[derive(Clone, Copy)]
pub(super) struct ItemDrop {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub yaw_vel: f32,
    pub item: usize,
    pub item_idx: Option<usize>,
    pub mat: u8,
    pub count: u32,
    pub durability: u16,
    color: [f32; 3],
    pub age: f32,
    pub pickup_delay: f32,
}

/// Yerdeki eşyayı (`item` + `mat`) uygun 3B drop flora slotuna yönlendirir.
/// Önce spesifik eşya rolleri (alet, yiyecek, meşale/kamp ateşi), ardından blok/malzeme türü kontrol edilir.
pub fn drop_species_for_item(item: usize, mat: u8) -> usize {
    if matches!(
        item,
        ITEM_WOOD_PICKAXE
            | ITEM_STONE_PICKAXE
            | ITEM_COPPER_PICKAXE
            | ITEM_IRON_PICKAXE
            | ITEM_GOLD_PICKAXE
            | ITEM_CRYSTAL_PICKAXE
    ) {
        return SPECIES_DROP_PICKAXE;
    }
    if matches!(
        item,
        ITEM_WOOD_SWORD
            | ITEM_STONE_SWORD
            | ITEM_COPPER_SWORD
            | ITEM_IRON_SWORD
            | ITEM_GOLD_SWORD
            | ITEM_CRYSTAL_SWORD
    ) {
        return SPECIES_DROP_SWORD;
    }
    if matches!(
        item,
        ITEM_WOOD_SHOVEL
            | ITEM_STONE_SHOVEL
            | ITEM_COPPER_SHOVEL
            | ITEM_IRON_SHOVEL
            | ITEM_GOLD_SHOVEL
            | ITEM_CRYSTAL_SHOVEL
    ) {
        return SPECIES_DROP_SHOVEL;
    }
    if matches!(
        item,
        0 | ITEM_WOOD_AXE
            | ITEM_STONE_AXE
            | ITEM_COPPER_AXE
            | ITEM_IRON_AXE
            | ITEM_GOLD_AXE
            | ITEM_CRYSTAL_AXE
    ) {
        return SPECIES_DROP_TOOL;
    }
    if matches!(item, ITEM_RAW_MEAT | ITEM_COOKED_FOOD) {
        return SPECIES_DROP_MEAT;
    }
    if item == ITEM_BERRY {
        return SPECIES_DROP_FOOD;
    }
    if matches!(item, 10 | ITEM_CAMPFIRE) {
        return SPECIES_DROP_TORCH;
    }
    if item == 2
        || matches!(
            mat,
            material::WOOD
                | material::PINE_WOOD
                | material::BIRCH_WOOD
                | material::TREE_WILLOW_WOOD
        )
    {
        return SPECIES_DROP_LOG;
    }
    if matches!(
        item,
        1 | 3 | 4 | ITEM_COAL | ITEM_IRON_ORE | ITEM_COPPER_ORE | ITEM_GOLD_ORE | ITEM_CRYSTAL_SHARD
    ) || matches!(
        mat,
        material::STONE
            | material::BASALT
            | material::DEEPSLATE
            | material::MANTLE_CRUST
            | material::RED_SANDSTONE
            | material::COAL_ORE
            | material::IRON_ORE
            | material::COPPER_ORE
            | material::GOLD_ORE
            | material::CRYSTAL_ORE
            | material::MOSS_STONE
            | material::WET_GRAVEL
            | material::DRIPSTONE
    ) {
        return SPECIES_DROP_STONE;
    }
    SPECIES_DROP_BLOCK
}

impl DebrisSystem {
    #[inline]
    fn next_f32(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    #[inline]
    fn push_cube(&mut self, cube: DebrisCube) {
        if self.cubes.len() >= MAX_DEBRIS_CUBES {
            // En eski (en yüksek age) parçacığı çıkar; swap_remove(0) bir önceki ekleneni silerdi.
            let oldest = self
                .cubes
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.age.total_cmp(&b.age))
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.cubes.swap_remove(oldest);
        }
        self.cubes.push(cube);
        self.dirty_gpu = true;
    }

    /// Kırılan kütük parçasından yere düşen fiziksel eşya (item) oluşturur.
    pub fn spawn_item_drop(&mut self, pos: Vec3, mat: u8, item: usize, count: u32) {
        self.spawn_item_drop_with_delay(pos, None, mat, item, count, 0.45);
    }

    /// Özel başlangıç hızı ve toplama gecikmesi (`pickup_delay`) ile fiziksel eşya düşürür.
    /// Oyuncu bırakması (`Q`) veya taşma durumunda `pickup_delay = 1.5` kullanılır.
    pub fn spawn_item_drop_with_delay(
        &mut self,
        pos: Vec3,
        vel_override: Option<Vec3>,
        mat: u8,
        item: usize,
        count: u32,
        pickup_delay: f32,
    ) {
        let default_dur = crate::catalog::CATALOG_ITEMS
            .get(item)
            .map(|e| crate::catalog::max_durability_for(e.role))
            .unwrap_or(0);
        self.spawn_item_drop_with_durability(
            pos,
            vel_override,
            mat,
            item,
            count,
            pickup_delay,
            default_dur,
        );
    }

    /// Dayanıklılık bilgisini (`durability`) koruyarak fiziksel eşya düşürür.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_item_drop_with_durability(
        &mut self,
        pos: Vec3,
        vel_override: Option<Vec3>,
        mat: u8,
        item: usize,
        count: u32,
        pickup_delay: f32,
        durability: u16,
    ) {
        if count == 0 {
            return;
        }
        let ang = self.next_f32() * std::f32::consts::TAU;
        let out = 0.55 + self.next_f32() * 0.75;
        let base = material_debris_color(mat);
        let tone = 0.92 + self.next_f32() * 0.21;
        let vy = 1.6 + self.next_f32() * 1.1;
        let yaw = self.next_f32() * std::f32::consts::TAU;
        let yaw_vel = (self.next_f32() - 0.5) * 5.0;
        let vel = vel_override.unwrap_or_else(|| Vec3::new(ang.cos() * out, vy, ang.sin() * out));
        let drop = ItemDrop {
            pos: pos + Vec3::new(0.0, 0.18, 0.0),
            vel,
            yaw,
            yaw_vel,
            item,
            item_idx: Some(item),
            mat,
            count,
            durability,
            color: [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ],
            age: 0.0,
            pickup_delay: pickup_delay.max(0.0),
        };
        if self.drops.len() >= MAX_ITEM_DROPS {
            let oldest = self
                .drops
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.age.total_cmp(&b.age))
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.drops.swap_remove(oldest);
        }
        self.drops.push(drop);
        self.dirty_gpu = true;
    }

    /// Yere düşen eşyaların yerçekimi + zemin çarpışmasını günceller.
    /// Yalnızca en az bir eşya gerçekten hareket ettiyse veya döndüyse `dirty_gpu` işaretlenir.
    pub fn update_item_drops<F>(&mut self, dt: f32, is_solid_at: F) -> bool
    where
        F: Fn(DVec3) -> bool,
    {
        if self.drops.is_empty() {
            return false;
        }
        let step_dt = dt.clamp(0.0, 0.05);
        let bodies = &self.falling_bodies;
        let solid = |p: DVec3| -> bool {
            if is_solid_at(p) {
                return true;
            }
            bodies.iter().any(|b| {
                b.resting
                    && !b.held
                    && b.crumble_stage == 0
                    && b.contains_world_point(p.x, p.y, p.z)
            })
        };
        let mut any_moved = false;
        let mut drop_idx = 0;
        while drop_idx < self.drops.len() {
            let d = &mut self.drops[drop_idx];
            d.age += step_dt;
            if d.age >= ITEM_DROP_MAX_AGE_S {
                self.drops.swap_remove(drop_idx);
                any_moved = true;
                continue;
            }
            let prev_pos = d.pos;
            let prev_yaw = d.yaw;
            // Hızlı düşen eşyaların tek voksel (6.25 cm) zeminlerden tünellememesi için
            // hareketi en fazla 3 cm'lik alt adımlara böl.
            let mut rem = step_dt;
            let mut sub_iters = 0u32;
            while rem > 1e-6 && sub_iters < 48 {
                sub_iters += 1;
                let speed = d.vel.abs().max_element().clamp(0.01, 32.0);
                let sub_dt = (0.03 / speed).min(rem);
                d.vel.y = (d.vel.y + GRAVITY_MPS2 * sub_dt).max(-24.0);
                let nx = d.pos.x + d.vel.x * sub_dt;
                if solid(DVec3::new(nx as f64, d.pos.y as f64, d.pos.z as f64)) {
                    d.vel.x *= -0.2;
                } else {
                    d.pos.x = nx;
                }
                let nz = d.pos.z + d.vel.z * sub_dt;
                if solid(DVec3::new(d.pos.x as f64, d.pos.y as f64, nz as f64)) {
                    d.vel.z *= -0.2;
                } else {
                    d.pos.z = nz;
                }
                let ny = d.pos.y + d.vel.y * sub_dt;
                if d.vel.y <= 0.0
                    && solid(DVec3::new(d.pos.x as f64, (ny - 0.18) as f64, d.pos.z as f64))
                {
                    if d.vel.y.abs() > 1.8 {
                        d.vel.y = -d.vel.y * 0.22;
                    } else {
                        d.vel.y = 0.0;
                    }
                    let damp = 0.55f32.powf((sub_dt / step_dt.max(1e-5)).clamp(0.0, 1.0));
                    d.vel.x *= damp;
                    d.vel.z *= damp;
                    if d.vel.x.abs() < 0.005 {
                        d.vel.x = 0.0;
                    }
                    if d.vel.z.abs() < 0.005 {
                        d.vel.z = 0.0;
                    }
                    // Yere inince vitrin hızına (1.45 rad/sn) yumuşak geçiş yap, durma!
                    let blend = (sub_dt / step_dt.max(1e-5)).clamp(0.0, 1.0) * 0.20;
                    d.yaw_vel = d.yaw_vel * (1.0 - blend) + 1.45 * blend;
                } else {
                    d.pos.y = ny;
                }
                rem -= sub_dt;
            }
            // Zeminin altına/içine gömülme koruması: taban noktası katıysa yukarı çıkar
            for _ in 0..4 {
                if solid(DVec3::new(d.pos.x as f64, (d.pos.y - 0.15) as f64, d.pos.z as f64)) {
                    d.pos.y += 0.0625;
                    if d.vel.y < 0.0 {
                        d.vel.y = 0.0;
                    }
                } else {
                    break;
                }
            }
            // Sürekli 360 derece vitrin dönüşü
            let spin = if d.yaw_vel.abs() > 0.2 { d.yaw_vel } else { 1.45 };
            d.yaw = (d.yaw + spin * step_dt).rem_euclid(std::f32::consts::TAU);
            if (d.pos - prev_pos).length_squared() > 1e-8 || (d.yaw - prev_yaw).abs() > 1e-5 {
                any_moved = true;
            }
            drop_idx += 1;
        }
        // Aynı türdeki yakın düşmüş eşyaları birbirine çekip tek yığında birleştir
        const MERGE_DIST: f32 = 0.78;
        const PULL_DIST: f32 = 2.10;
        let mut i = 0;
        while i < self.drops.len() {
            if self.drops[i].age < 0.20 {
                i += 1;
                continue;
            }
            let item_i = self.drops[i].item_idx.unwrap_or(self.drops[i].item);
            let mut j = i + 1;
            while j < self.drops.len() {
                if self.drops[j].age < 0.20 {
                    j += 1;
                    continue;
                }
                let item_j = self.drops[j].item_idx.unwrap_or(self.drops[j].item);
                let durable_or_unstackable = self.drops[i].durability > 0
                    || self.drops[j].durability > 0
                    || crate::inventory::max_stack_for(item_i) <= 1;
                if item_i == item_j && !durable_or_unstackable {
                    let delta = self.drops[i].pos - self.drops[j].pos;
                    let d2 = delta.length_squared();
                    if d2 <= MERGE_DIST * MERGE_DIST {
                        let add_cnt = self.drops[j].count;
                        let delay_j = self.drops[j].pickup_delay;
                        self.drops[i].count = self.drops[i].count.saturating_add(add_cnt);
                        self.drops[i].pickup_delay = self.drops[i].pickup_delay.min(delay_j);
                        self.drops.swap_remove(j);
                        any_moved = true;
                        continue;
                    } else if d2 <= PULL_DIST * PULL_DIST {
                        let dist = d2.sqrt().max(0.01);
                        let dir = delta / dist;
                        let pull = 2.4 * step_dt;
                        let cand_x = self.drops[j].pos.x + dir.x * pull;
                        let cand_z = self.drops[j].pos.z + dir.z * pull;
                        let cand_y = self.drops[j].pos.y;
                        if !solid(DVec3::new(cand_x as f64, cand_y as f64, cand_z as f64)) {
                            self.drops[j].pos.x = cand_x;
                            self.drops[j].pos.z = cand_z;
                            any_moved = true;
                        }
                    }
                }
                j += 1;
            }
            i += 1;
        }
        if any_moved {
            self.dirty_gpu = true;
        }
        any_moved
    }

    /// Yere düşmüş aktif meşale (`item == 10`) eşyalarının dünya konumlarını döndürür.
    pub fn torch_drop_positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.drops
            .iter()
            .filter(|d| d.item_idx.unwrap_or(d.item) == 10)
            .map(|d| d.pos)
    }

    /// Oyuncunun yakınındaki yere düşmüş eşyaları toplar; `(item_idx, adet, durability)` listesi döner.
    pub fn collect_nearby_drops(&mut self, player_pos: Vec3, radius: f32) -> Vec<(usize, u32, u16)> {
        let r2 = radius * radius;
        let mut out: Vec<(usize, u32, u16)> = Vec::new();
        let mut i = 0;
        while i < self.drops.len() {
            let d = self.drops[i];
            if d.age >= d.pickup_delay
                && (d.pos - player_pos).length_squared() <= r2
            {
                let item_id = d.item_idx.unwrap_or(d.item);
                let can_merge =
                    d.durability == 0 && crate::inventory::max_stack_for(item_id) > 1;
                if can_merge {
                    if let Some((_, cnt, _)) = out
                        .iter_mut()
                        .find(|(it, _, dur)| *it == item_id && *dur == 0)
                    {
                        *cnt += d.count;
                    } else {
                        out.push((item_id, d.count, 0));
                    }
                } else {
                    out.push((item_id, d.count, d.durability));
                }
                self.drops.swap_remove(i);
                self.dirty_gpu = true;
            } else {
                i += 1;
            }
        }
        out
    }

    /// Kırılan arazi veya blok voksellerinden doğal, yerçekimli 6.25 cm enkaz küpleri üretir.
    pub fn spawn_carve_debris(&mut self, samples: &[([f32; 3], u8)], center: Vec3) {
        for &(p, mat) in samples {
            let pos = Vec3::from_array(p);
            let out = (pos - center).normalize_or_zero();
            let rx = (self.next_f32() - 0.5) * 1.4;
            let rz = (self.next_f32() - 0.5) * 1.4;
            let up = 0.6 + self.next_f32() * 1.9;
            let spd = 0.55 + self.next_f32() * 1.25;
            let vel = Vec3::new(out.x * spd + rx, out.y * 0.4 + up, out.z * spd + rz);
            let tone = 0.86 + self.next_f32() * 0.24;
            let base = material_debris_color(mat);
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos,
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 7.5,
                base_scale: VOXEL_PARTICLE_SCALE * (0.90 + self.next_f32() * 0.25),
                color: col,
                end_color: col,
                gravity_scale: 1.0,
                age: 0.0,
                max_age: 1.7 + self.next_f32() * 1.3,
            };
            self.push_cube(cube);
        }
    }

    /// Kazma tıkında hedef noktadan her yöne fırlayan irili ufaklı voxel parçaları + ince toz üretir.
    pub fn spawn_mining_burst(
        &mut self,
        center: Vec3,
        mat: u8,
        count: usize,
        forward_xz: Vec3,
    ) {
        let base = material_debris_color(mat);
        for i in 0..count {
            let rx = (self.next_f32() - 0.5) * 2.0;
            let ry = (self.next_f32() - 0.28) * 1.7;
            let rz = (self.next_f32() - 0.5) * 2.0;
            let dir = Vec3::new(rx, ry, rz).normalize_or_zero();
            let rad = 0.04 + self.next_f32() * 0.20;
            let pos = center + dir * rad;
            let spd = 0.55 + self.next_f32() * 1.55;
            let vel = Vec3::new(
                dir.x * spd - forward_xz.x * (0.25 + self.next_f32() * 0.35),
                0.42 + self.next_f32() * 1.75 + dir.y.abs() * 0.55,
                dir.z * spd - forward_xz.z * (0.25 + self.next_f32() * 0.35),
            );
            let tone = 0.84 + self.next_f32() * 0.30;
            // Her 4. parça daha ince toz, diğerleri 3/4..tam voxel boyutunda kıymıklar.
            let size_mul = if i % 4 == 0 {
                0.30 + self.next_f32() * 0.28
            } else {
                0.68 + self.next_f32() * 0.48
            };
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos,
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 8.5,
                base_scale: VOXEL_PARTICLE_SCALE * size_mul,
                color: col,
                end_color: col,
                gravity_scale: 1.0,
                age: 0.0,
                max_age: 0.65 + self.next_f32() * 1.45,
            };
            self.push_cube(cube);
        }
    }

    /// Gravity Gun ile sürüklenen bloğun zemine/duvara sürtünmesinden ince toz & kıymık parçacıkları üretir.
    pub fn spawn_scrape_dust(&mut self, center: Vec3, mat: u8, base_vel: Vec3, count: usize) {
        let base = material_debris_color(mat);
        for _ in 0..count {
            let rx = (self.next_f32() - 0.5) * 1.3;
            let rz = (self.next_f32() - 0.5) * 1.3;
            let pos = center
                + Vec3::new(rx * 0.16, 0.03 + self.next_f32() * 0.06, rz * 0.16);
            let vel = Vec3::new(
                base_vel.x * 0.30 + rx * 0.55,
                0.25 + self.next_f32() * 0.75,
                base_vel.z * 0.30 + rz * 0.55,
            );
            let tone = 0.84 + self.next_f32() * 0.30;
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos,
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 5.0,
                base_scale: VOXEL_PARTICLE_SCALE * (0.42 + self.next_f32() * 0.34),
                color: col,
                end_color: col,
                gravity_scale: 1.0,
                age: 0.0,
                max_age: 0.55 + self.next_f32() * 0.55,
            };
            self.push_cube(cube);
        }
    }

    /// Su sıçraması ve suda yürüme için hafif beyaz voksel köpük küpleri üretir.
    pub fn spawn_water_foam_cubes(&mut self, center: Vec3, vel_scale: f32, count: usize) {
        let base = material_debris_color(material::SNOW);
        for _ in 0..count {
            let ang = self.next_f32() * std::f32::consts::TAU;
            let spread = 0.22 + self.next_f32() * 0.58;
            let pos = center
                + Vec3::new(
                    ang.cos() * spread * 0.55,
                    self.next_f32() * 0.08,
                    ang.sin() * spread * 0.55,
                );
            let out_spd = (0.35 + self.next_f32() * 0.85) * vel_scale;
            let vel = Vec3::new(
                ang.cos() * out_spd,
                (0.75 + self.next_f32() * 1.05) * vel_scale,
                ang.sin() * out_spd,
            );
            let tone = 0.90 + self.next_f32() * 0.14;
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos,
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 6.0,
                base_scale: VOXEL_PARTICLE_SCALE * (0.54 + self.next_f32() * 0.36),
                color: col,
                end_color: col,
                gravity_scale: 0.72,
                age: 0.0,
                max_age: 0.42 + self.next_f32() * 0.53,
            };
            self.push_cube(cube);
        }
    }

    /// Havada asılı kalıp bağlantısı kopan voksel kümesini tam 6.25 cm grid konumundan yerçekimiyle düşürür.
    pub fn spawn_falling_cluster(&mut self, voxels: &[([f32; 3], u8)]) {
        if voxels.is_empty() {
            return;
        }
        // Çok büyük kopmalarda (örn. 384 voksel) tamponu taşırmadan dengeli örnekleme yap
        let max_spawn = 256usize;
        let stride = (voxels.len() / max_spawn).max(1);
        for (i, &(p, mat)) in voxels.iter().enumerate() {
            if i % stride != 0 {
                continue;
            }
            let tone = 0.90 + self.next_f32() * 0.16;
            let base = material_debris_color(mat);
            let jx = (self.next_f32() - 0.5) * 0.35;
            let jz = (self.next_f32() - 0.5) * 0.35;
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos: Vec3::from_array(p),
                vel: Vec3::new(jx, -0.35 - self.next_f32() * 0.4, jz),
                yaw: (self.next_f32() - 0.5) * 0.25,
                yaw_vel: (self.next_f32() - 0.5) * 3.8,
                base_scale: VOXEL_PARTICLE_SCALE * if stride > 1 { 1.18 } else { 1.0 },
                color: col,
                end_color: col,
                gravity_scale: 1.0,
                age: 0.0,
                max_age: 2.6 + self.next_f32() * 1.4,
            };
            self.push_cube(cube);
        }
    }

    /// Devrilen ağacın çarpma anında kopan dal/yaprak parçalarını, gövdenin o anki
    /// hızını/dönüşünü miras alarak yerçekimiyle düşen animasyonlu enkaza çevirir.
    pub fn spawn_tree_shed_debris(&mut self, samples: &[([f32; 3], u8, Vec3)]) {
        if samples.is_empty() {
            return;
        }
        let max_spawn = 512usize;
        let stride = (samples.len() / max_spawn).max(1);
        for (i, &(p, mat, inherited_vel)) in samples.iter().enumerate() {
            if i % stride != 0 {
                continue;
            }
            let tone = 0.86 + self.next_f32() * 0.24;
            let base = material_debris_color(mat);
            let jx = (self.next_f32() - 0.5) * 0.9;
            let jz = (self.next_f32() - 0.5) * 0.9;
            let po = self.next_f32();
            let vel = (inherited_vel.clamp_length_max(6.5)
                + Vec3::new(jx, 0.15 + po * 0.55, jz))
                .clamp_length_max(8.5);
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos: Vec3::from_array(p),
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 5.5,
                base_scale: VOXEL_PARTICLE_SCALE * if stride > 1 { 1.22 } else { 1.0 },
                color: col,
                end_color: col,
                gravity_scale: 1.0,
                age: 0.0,
                max_age: 2.8 + self.next_f32() * 1.8,
            };
            self.push_cube(cube);
        }
    }

    /// Ağaç kesilirken taçtan dökülen, düşük yerçekimiyle sağa-sola süzülerek inen yaprak parçacıkları.
    pub fn spawn_falling_leaves(&mut self, samples: &[([f32; 3], u8, Vec3)]) {
        if samples.is_empty() {
            return;
        }
        for &(p, mat, inherited_vel) in samples {
            let tone = 0.84 + self.next_f32() * 0.28;
            let base = material_debris_color(mat);
            let jx = (self.next_f32() - 0.5) * 1.1;
            let jz = (self.next_f32() - 0.5) * 1.1;
            let vel = (inherited_vel + Vec3::new(jx, -0.15 - self.next_f32() * 0.35, jz))
                .clamp_length_max(3.2);
            let col = [
                (base[0] * tone).clamp(0.0, 1.0),
                (base[1] * tone).clamp(0.0, 1.0),
                (base[2] * tone).clamp(0.0, 1.0),
            ];
            let cube = DebrisCube {
                pos: Vec3::from_array(p),
                vel,
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 4.2,
                base_scale: VOXEL_PARTICLE_SCALE * (0.82 + self.next_f32() * 0.42),
                color: col,
                end_color: col,
                gravity_scale: 0.16 + self.next_f32() * 0.09,
                age: 0.0,
                max_age: 3.6 + self.next_f32() * 2.0,
            };
            self.push_cube(cube);
        }
    }

    /// Kamp ateşinden yükselen ince kıvılcım ve hafif duman parçacıkları üretir.
    /// Ana 3B alev `SPECIES_CAMPFIRE` mesh/shader animasyonu tarafından çizilir.
    pub fn spawn_campfire_flame(&mut self, base_pos: Vec3, wind_xz: Vec3) {
        let jx = (self.next_f32() - 0.5) * 0.22;
        let jz = (self.next_f32() - 0.5) * 0.22;
        let spark = DebrisCube {
            pos: base_pos + Vec3::new(jx, 0.08 + self.next_f32() * 0.14, jz),
            vel: Vec3::new(
                wind_xz.x * 0.22 + (self.next_f32() - 0.5) * 0.20,
                0.70 + self.next_f32() * 0.45,
                wind_xz.z * 0.22 + (self.next_f32() - 0.5) * 0.20,
            ),
            yaw: self.next_f32() * std::f32::consts::TAU,
            yaw_vel: (self.next_f32() - 0.5) * 4.0,
            base_scale: VOXEL_PARTICLE_SCALE * 0.42,
            color: [1.0, 0.86, 0.30],
            end_color: [1.0, 0.38, 0.05],
            gravity_scale: -0.18,
            age: 0.0,
            max_age: 0.42 + self.next_f32() * 0.28,
        };
        self.push_cube(spark);
        if self.next_f32() < 0.45 {
            let sx = (self.next_f32() - 0.5) * 0.18;
            let sz = (self.next_f32() - 0.5) * 0.18;
            let smoke = DebrisCube {
                pos: base_pos + Vec3::new(sx, 0.30 + self.next_f32() * 0.10, sz),
                vel: Vec3::new(
                    wind_xz.x * 0.30 + (self.next_f32() - 0.5) * 0.14,
                    0.85 + self.next_f32() * 0.40,
                    wind_xz.z * 0.30 + (self.next_f32() - 0.5) * 0.14,
                ),
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 1.8,
                base_scale: VOXEL_PARTICLE_SCALE * 0.65,
                color: [0.24, 0.22, 0.21],
                end_color: [0.12, 0.12, 0.12],
                gravity_scale: -0.10,
                age: 0.0,
                max_age: 0.75 + self.next_f32() * 0.45,
            };
            self.push_cube(smoke);
        }
    }

    /// Meşale çanağından yükselen dolgun 3B alev, kıvılcım ve duman parçacıkları üretir (kaldırma kuvveti + rüzgar).
    pub fn spawn_torch_flame(&mut self, base_pos: Vec3, wind_xz: Vec3) {
        for layer in 0..2 {
            let spread = if layer == 0 { 0.05 } else { 0.09 };
            let jx = (self.next_f32() - 0.5) * spread;
            let jz = (self.next_f32() - 0.5) * spread;
            let flame = DebrisCube {
                pos: base_pos + Vec3::new(jx, 0.01 + self.next_f32() * 0.04, jz),
                vel: Vec3::new(
                    wind_xz.x * 0.14 + (self.next_f32() - 0.5) * 0.16,
                    if layer == 0 { 0.48 } else { 0.62 } + self.next_f32() * 0.34,
                    wind_xz.z * 0.14 + (self.next_f32() - 0.5) * 0.16,
                ),
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 4.5,
                base_scale: VOXEL_PARTICLE_SCALE
                    * if layer == 0 {
                        0.72 + self.next_f32() * 0.30
                    } else {
                        0.50 + self.next_f32() * 0.25
                    },
                color: if layer == 0 {
                    [1.0, 0.90, 0.34]
                } else {
                    [1.0, 0.54, 0.08]
                },
                end_color: [0.96, 0.22, 0.03],
                gravity_scale: -0.15,
                age: 0.0,
                max_age: 0.28 + self.next_f32() * 0.22,
            };
            self.push_cube(flame);
        }

        let r = self.next_f32();
        if r < 0.42 {
            let is_smoke = r < 0.22;
            let jx = (self.next_f32() - 0.5) * 0.08;
            let jz = (self.next_f32() - 0.5) * 0.08;
            let spark = DebrisCube {
                pos: base_pos + Vec3::new(jx, 0.10 + self.next_f32() * 0.06, jz),
                vel: Vec3::new(
                    wind_xz.x * 0.24 + (self.next_f32() - 0.5) * 0.28,
                    0.65 + self.next_f32() * 0.48,
                    wind_xz.z * 0.24 + (self.next_f32() - 0.5) * 0.28,
                ),
                yaw: self.next_f32() * std::f32::consts::TAU,
                yaw_vel: (self.next_f32() - 0.5) * 6.0,
                base_scale: VOXEL_PARTICLE_SCALE * if is_smoke { 0.52 } else { 0.32 },
                color: if is_smoke {
                    [0.24, 0.22, 0.21]
                } else {
                    [1.0, 0.62, 0.12]
                },
                end_color: if is_smoke {
                    [0.10, 0.10, 0.11]
                } else {
                    [0.65, 0.14, 0.03]
                },
                gravity_scale: if is_smoke { -0.07 } else { -0.11 },
                age: 0.0,
                max_age: if is_smoke {
                    0.70 + self.next_f32() * 0.45
                } else {
                    0.42 + self.next_f32() * 0.30
                },
            };
            self.push_cube(spark);
        }
    }

    /// Parçacıkları yerçekimi ve dünya + duran blok çarpışmasıyla günceller; GPU güncellemesi gerekiyorsa `true` döner.
    pub fn update<F>(&mut self, dt: f32, is_solid_at: F) -> bool
    where
        F: Fn(DVec3) -> bool,
    {
        if self.cubes.is_empty() {
            let was_dirty = self.dirty_gpu;
            self.dirty_gpu = false;
            return was_dirty;
        }
        let step_dt = dt.clamp(0.0, 0.05);
        let bodies = &self.falling_bodies;
        let is_solid = |p: DVec3| -> bool {
            if is_solid_at(p) {
                return true;
            }
            bodies.iter().any(|b| {
                b.resting
                    && !b.held
                    && b.crumble_stage == 0
                    && b.contains_world_point(p.x, p.y, p.z)
            })
        };
        let mut i = 0;
        while i < self.cubes.len() {
            let c = &mut self.cubes[i];
            c.age += step_dt;
            if c.age >= c.max_age {
                self.cubes.swap_remove(i);
                continue;
            }
            // Hızlı parçacıkların tek voksel (6.25 cm) engellerden tünellememesi için
            // hareketi en fazla 3 cm'lik alt adımlara böl.
            let mut rem = step_dt;
            while rem > 1e-6 {
                let speed = c.vel.abs().max_element().max(0.01);
                let sub_dt = (0.03 / speed).min(rem);
                c.vel.y += GRAVITY_MPS2 * c.gravity_scale * sub_dt;
                if c.gravity_scale > 0.0 && c.gravity_scale < 0.35 {
                    // Süzülen yaprak fiziği: düşük terminal hız + havada sağa-sola salınım
                    c.vel.y = c.vel.y.clamp(-1.45, 0.8);
                    let flutter_x = (c.age * 4.6 + c.yaw * 1.7).sin() * 1.65 * sub_dt;
                    let flutter_z = (c.age * 3.9 - c.yaw * 1.3).cos() * 1.65 * sub_dt;
                    c.vel.x = (c.vel.x + flutter_x) * (-sub_dt * 1.8).exp();
                    c.vel.z = (c.vel.z + flutter_z) * (-sub_dt * 1.8).exp();
                } else {
                    c.vel.y = c.vel.y.clamp(-28.0, 3.2);
                }
                if c.gravity_scale < 0.0 {
                    let swirl = (c.age * 16.0 + c.yaw).sin() * 0.45 * sub_dt;
                    c.vel.x += swirl;
                    c.vel.z -= swirl * 0.7;
                }

                // Yatay hareket + duvar sekmesi
                let nx = c.pos.x + c.vel.x * sub_dt;
                if is_solid(DVec3::new(nx as f64, c.pos.y as f64, c.pos.z as f64)) {
                    c.vel.x *= -0.28;
                } else {
                    c.pos.x = nx;
                }
                let nz = c.pos.z + c.vel.z * sub_dt;
                if is_solid(DVec3::new(c.pos.x as f64, c.pos.y as f64, nz as f64)) {
                    c.vel.z *= -0.28;
                } else {
                    c.pos.z = nz;
                }

                // Dikey hareket + zemin sekmesi ve sürtünme
                let ny = c.pos.y + c.vel.y * sub_dt;
                let foot_y = ny - 0.03125;
                if c.vel.y < 0.0
                    && is_solid(DVec3::new(c.pos.x as f64, foot_y as f64, c.pos.z as f64))
                {
                    if c.vel.y.abs() > 1.35 {
                        c.vel.y = -c.vel.y * 0.26;
                    } else {
                        c.vel.y = 0.0;
                    }
                    c.vel.x *= 0.58;
                    c.vel.z *= 0.58;
                    c.yaw_vel *= 0.55;
                } else {
                    c.pos.y = ny;
                }
                c.yaw += c.yaw_vel * sub_dt;
                rem -= sub_dt;
            }
            i += 1;
        }
        self.dirty_gpu = true;
        true
    }

    pub fn write_flora_instances(&self, flora_lists: &mut [Vec<FloraInstance>; FLORA_SPECIES_COUNT]) {
        flora_lists[SPECIES_PARTICLE_CUBE].clear();
        flora_lists[SPECIES_PARTICLE_CUBE].reserve(self.cubes.len());
        let drop_end = (SPECIES_DROP_BASE + DROP_SPECIES_COUNT).min(FLORA_SPECIES_COUNT);
        for sp in SPECIES_DROP_BASE..drop_end {
            flora_lists[sp].clear();
        }
        for c in &self.cubes {
            let rem = (c.max_age - c.age).max(0.0);
            let t_life = (c.age / c.max_age.max(0.001)).clamp(0.0, 1.0);
            let shrink = if c.gravity_scale < 0.0 {
                (1.0 - t_life * 0.85).clamp(0.0, 1.0)
            } else {
                (rem / 0.35).clamp(0.0, 1.0)
            };
            let scale = c.base_scale * shrink;
            if scale <= 0.01 {
                continue;
            }
            let r = c.color[0] + (c.end_color[0] - c.color[0]) * t_life;
            let g = c.color[1] + (c.end_color[1] - c.color[1]) * t_life;
            let b = c.color[2] + (c.end_color[2] - c.color[2]) * t_life;
            flora_lists[SPECIES_PARTICLE_CUBE].push(FloraInstance {
                pos_scale: [c.pos.x, c.pos.y, c.pos.z, scale],
                rot_color: [c.yaw, r, g, b],
            });
        }
        for d in &self.drops {
            let sp = drop_species_for_item(d.item, d.mat);
            let bob = (d.age * 2.7 + d.yaw * 0.15).sin() * 0.036;
            let stack_boost = (1.0 + (d.count.saturating_sub(1) as f32).ln_1p() * 0.08).min(1.32);
            let scale = 1.0 * stack_boost;
            flora_lists[sp].push(FloraInstance {
                pos_scale: [d.pos.x, d.pos.y + 0.04 + bob, d.pos.z, scale],
                rot_color: [d.yaw, d.color[0], d.color[1], d.color[2]],
            });
        }
    }
}

/// Kırılan voksel malzemesinin soğuk Kuzey/Alp paletine uygun doğal renk tonu.
fn material_debris_color(mat: u8) -> [f32; 3] {
    match mat {
        material::GRASS
        | material::SAVANNA_GRASS
        | material::TAIGA_GRASS
        | material::JUNGLE_GRASS => [0.22, 0.34, 0.16],
        material::LIGHT_GRASS => [0.28, 0.40, 0.19],
        material::MOSS_TURF => [0.20, 0.31, 0.20],
        material::DIRT | material::TUNDRA_GROUND => [0.34, 0.25, 0.18],
        material::STONE | material::WET_GRAVEL => [0.46, 0.48, 0.50],
        material::COAL_ORE => [0.16, 0.17, 0.19],
        material::IRON_ORE => [0.58, 0.48, 0.42],
        material::COPPER_ORE => [0.76, 0.42, 0.25],
        material::GOLD_ORE => [0.85, 0.68, 0.22],
        material::CRYSTAL_ORE => [0.36, 0.84, 0.92],
        material::DEEPSLATE => [0.20, 0.22, 0.26],
        material::MANTLE_CRUST => [0.14, 0.10, 0.12],
        material::DRIPSTONE => [0.50, 0.45, 0.38],
        material::GLOW_MUSHROOM => [0.27, 0.88, 0.66],
        material::MOSS_STONE => [0.36, 0.43, 0.35],
        material::BASALT => [0.24, 0.26, 0.29],
        material::SAND => [0.68, 0.64, 0.54],
        material::VOLCANIC_SAND => [0.31, 0.27, 0.24],
        material::RED_SANDSTONE => [0.58, 0.32, 0.22],
        material::SNOW => [0.90, 0.93, 0.97],
        material::PACKED_ICE | material::ICE_CORE => [0.55, 0.78, 0.92],
        material::WOOD => [0.33, 0.23, 0.15],
        material::PINE_WOOD => [0.27, 0.19, 0.13],
        material::BIRCH_WOOD => [0.58, 0.53, 0.44],
        material::LEAVES | material::CHERRY_LEAVES => [0.18, 0.31, 0.16],
        material::BIRCH_LEAVES => [0.26, 0.36, 0.18],
        material::PINE_LEAVES => [0.11, 0.25, 0.18],
        material::TREE_OAK_LEAF_A | material::TREE_OAK_LEAF_B => [0.16, 0.23, 0.20],
        material::TREE_PINE_LEAF_A | material::TREE_PINE_LEAF_B => [0.18, 0.26, 0.21],
        material::TREE_BIRCH_LEAF_A | material::TREE_BIRCH_LEAF_B => [0.17, 0.24, 0.26],
        material::TREE_WILLOW_LEAF_A | material::TREE_WILLOW_LEAF_B => [0.14, 0.20, 0.18],
        material::TREE_WILLOW_WOOD => [0.23, 0.20, 0.17],
        material::TREE_OAK_BRANCH | material::TREE_PINE_BRANCH
        | material::TREE_BIRCH_BRANCH | material::TREE_WILLOW_BRANCH => [0.27, 0.21, 0.16],
        material::AUTUMN_LEAVES => [0.52, 0.31, 0.10],
        material::RED_FLOWER => [0.55, 0.20, 0.22],
        material::YELLOW_FLOWER => [0.75, 0.58, 0.22],
        material::PURPLE_FLOWER => [0.44, 0.30, 0.65],
        material::REED_LILY => [0.35, 0.42, 0.24],
        material::MUSHROOM_CAP => [0.65, 0.32, 0.22],
        material::CACTUS => [0.28, 0.48, 0.24],
        material::CAMPFIRE_EMBER => [1.0, 0.55, 0.20],
        material::CRYSTAL => [0.62, 0.55, 0.82],
        material::PRISM => [0.55, 0.72, 0.88],
        material::WATER => [0.25, 0.45, 0.55],
        _ => [0.45, 0.46, 0.48],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mining_burst_spawns_mixed_fragments() {
        let mut sys = DebrisSystem::new(11);
        sys.spawn_mining_burst(Vec3::new(1.0, 2.0, 3.0), material::STONE, 18, Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(sys.cubes.len(), 18);
        assert!(sys.cubes.iter().any(|c| c.base_scale < VOXEL_PARTICLE_SCALE * 0.5));
        assert!(sys.cubes.iter().any(|c| c.base_scale > VOXEL_PARTICLE_SCALE * 0.8));
        assert_ne!(material_debris_color(material::RED_SANDSTONE), material_debris_color(material::STONE));
        assert_ne!(material_debris_color(material::PINE_LEAVES), material_debris_color(material::LEAVES));
    }

    #[test]
    fn test_item_drop_falls_to_ground_and_collects_near_player() {
        let mut sys = DebrisSystem::new(17);
        sys.spawn_item_drop(Vec3::new(0.0, 2.0, 0.0), material::WOOD, 2, 1);
        let ground = |p: DVec3| p.y <= 0.0;
        for _ in 0..120 {
            sys.update_item_drops(1.0 / 60.0, ground);
        }
        assert_eq!(sys.drops.len(), 1, "Esya yerde kalmali");
        let settled = sys.drops[0].pos;
        assert!(settled.y > 0.0 && settled.y < 1.0, "Esya zemine dusmeli: {settled:?}");
        let got = sys.collect_nearby_drops(settled + Vec3::new(0.0, 0.2, 0.0), 1.5);
        assert_eq!(got, vec![(2usize, 1u32, 0u16)]);
        assert!(sys.drops.is_empty());
    }

    #[test]
    fn test_item_drop_pickup_delay_and_resting_no_dirty_spam() {
        let mut sys = DebrisSystem::new(23);
        sys.spawn_item_drop_with_delay(
            Vec3::new(0.0, 0.2, 0.0),
            Some(Vec3::ZERO),
            material::STONE,
            1,
            3,
            1.5,
        );
        let ground = |p: DVec3| p.y <= 0.0;
        // 0.8 sn boyunca çalıştır: yere oturmuş ama pickup_delay=1.5 henüz dolmamış olmalı
        for _ in 0..48 {
            sys.update_item_drops(1.0 / 60.0, ground);
        }
        let pos = sys.drops[0].pos;
        assert!(
            sys.collect_nearby_drops(pos, 2.0).is_empty(),
            "pickup_delay dolmadan toplanmamali"
        );
        // Yere oturduktan sonra 360° vitrin dönüşü devam etmeli ve zeminin altına girmemeli
        let yaw_before = sys.drops[0].yaw;
        for _ in 0..60 {
            sys.update_item_drops(1.0 / 60.0, ground);
        }
        assert!(
            (sys.drops[0].yaw - yaw_before).abs() > 0.2,
            "Yerdeki esya 360 derece vitrin gibi donmeli"
        );
        assert!(
            sys.drops[0].pos.y >= 0.14,
            "Yerdeki esya zeminin altina girmemeli: y={}",
            sys.drops[0].pos.y
        );
        // 1.5 sn geçtiği için artık toplanabilmeli
        let got = sys.collect_nearby_drops(pos, 2.0);
        assert_eq!(got, vec![(1usize, 3u32, 0u16)]);
    }

    #[test]
    fn test_fast_particle_does_not_tunnel_through_single_voxel_slab() {
        let mut sys = DebrisSystem::new(5);
        sys.cubes.push(DebrisCube {
            pos: Vec3::new(0.0, 0.5, 0.0),
            vel: Vec3::new(0.0, -28.0, 0.0),
            yaw: 0.0,
            yaw_vel: 0.0,
            base_scale: 0.5,
            color: [1.0, 1.0, 1.0],
            end_color: [1.0, 1.0, 1.0],
            gravity_scale: 1.0,
            age: 0.0,
            max_age: 5.0,
        });
        // Yalnızca 0.0..0.0625 aralığında tek voksel kalınlığında platform; altı boşluk.
        let slab = |p: DVec3| {
            p.x.abs() < 1.0 && p.z.abs() < 1.0 && p.y >= 0.0 && p.y <= 0.0625
        };
        sys.update(0.05, slab);
        let c = &sys.cubes[0];
        assert!(
            c.pos.y > 0.0,
            "Hizli parcacik tek voksellik platformdan tunellememeli, y={}",
            c.pos.y
        );
        assert!(c.vel.y > 0.0, "Platforma carpinca yukari sekmeli, vy={}", c.vel.y);
        assert!(
            (c.age - 0.05).abs() < 1e-5,
            "Alt adimlar yasi cogaltmamali, age={}",
            c.age
        );
    }

    #[test]
    fn test_item_drops_merge_same_type_and_keep_different_types_separate() {
        let mut sys = DebrisSystem::new(9);
        let ground = |p: DVec3| p.y <= 0.0;
        sys.spawn_item_drop_with_delay(
            Vec3::new(0.0, 0.3, 0.0),
            Some(Vec3::ZERO),
            material::WOOD,
            2,
            3,
            0.2,
        );
        sys.spawn_item_drop_with_delay(
            Vec3::new(0.9, 0.3, 0.0),
            Some(Vec3::ZERO),
            material::WOOD,
            2,
            5,
            0.2,
        );
        sys.spawn_item_drop_with_delay(
            Vec3::new(0.3, 0.3, 0.0),
            Some(Vec3::ZERO),
            material::STONE,
            1,
            4,
            0.2,
        );
        for _ in 0..60 {
            sys.update_item_drops(1.0 / 60.0, ground);
        }
        assert_eq!(sys.drops.len(), 2, "Ayni tur esyalar birlesmeli, farkli tur ayri kalmali");
        let wood_total: u32 = sys
            .drops
            .iter()
            .filter(|d| d.item == 2)
            .map(|d| d.count)
            .sum();
        let stone_total: u32 = sys
            .drops
            .iter()
            .filter(|d| d.item == 1)
            .map(|d| d.count)
            .sum();
        assert_eq!(wood_total, 8);
        assert_eq!(stone_total, 4);
    }

    #[test]
    fn test_drop_species_for_item_routing() {
        assert_eq!(drop_species_for_item(2, material::AIR), SPECIES_DROP_LOG);
        assert_eq!(drop_species_for_item(99, material::PINE_WOOD), SPECIES_DROP_LOG);
        assert_eq!(drop_species_for_item(ITEM_WOOD_AXE, material::AIR), SPECIES_DROP_TOOL);
        assert_eq!(drop_species_for_item(ITEM_WOOD_PICKAXE, material::AIR), SPECIES_DROP_PICKAXE);
        assert_eq!(drop_species_for_item(ITEM_IRON_SWORD, material::AIR), SPECIES_DROP_SWORD);
        assert_eq!(drop_species_for_item(ITEM_STONE_SHOVEL, material::AIR), SPECIES_DROP_SHOVEL);
        assert_eq!(drop_species_for_item(0, material::AIR), SPECIES_DROP_TOOL);
        assert_eq!(drop_species_for_item(ITEM_BERRY, material::AIR), SPECIES_DROP_FOOD);
        assert_eq!(drop_species_for_item(ITEM_RAW_MEAT, material::AIR), SPECIES_DROP_MEAT);
        assert_eq!(drop_species_for_item(ITEM_COOKED_FOOD, material::AIR), SPECIES_DROP_MEAT);
        assert_eq!(drop_species_for_item(10, material::AIR), SPECIES_DROP_TORCH);
        assert_eq!(drop_species_for_item(ITEM_CAMPFIRE, material::AIR), SPECIES_DROP_TORCH);
        assert_eq!(drop_species_for_item(ITEM_COAL, material::AIR), SPECIES_DROP_STONE);
        assert_eq!(drop_species_for_item(ITEM_IRON_ORE, material::AIR), SPECIES_DROP_STONE);
        assert_eq!(drop_species_for_item(99, material::BASALT), SPECIES_DROP_STONE);
        assert_eq!(drop_species_for_item(5, material::SAND), SPECIES_DROP_BLOCK);
    }

    #[test]
    fn test_write_flora_instances_preserves_wildlife_slots() {
        let mut sys = DebrisSystem::new(42);
        sys.spawn_item_drop(Vec3::new(1.0, 2.0, 3.0), material::WOOD, 2, 1);
        let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        let dummy = FloraInstance {
            pos_scale: [10.0, 20.0, 30.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        for animal_sp in (SPECIES_DROP_BASE + DROP_SPECIES_COUNT)..FLORA_SPECIES_COUNT {
            lists[animal_sp].push(dummy);
        }
        sys.write_flora_instances(&mut lists);
        assert_eq!(lists[SPECIES_DROP_LOG].len(), 1);
        for animal_sp in (SPECIES_DROP_BASE + DROP_SPECIES_COUNT)..FLORA_SPECIES_COUNT {
            assert_eq!(
                lists[animal_sp].len(),
                1,
                "write_flora_instances yaban hayati slotunu ({animal_sp}) silmemeli"
            );
        }
    }

    #[test]
    fn test_item_drop_does_not_tunnel_through_single_voxel_slab() {
        let mut sys = DebrisSystem::new(19);
        sys.spawn_item_drop_with_delay(
            Vec3::new(0.0, 0.5, 0.0),
            Some(Vec3::new(0.0, -24.0, 0.0)),
            material::STONE,
            1,
            1,
            0.5,
        );
        let slab = |p: DVec3| p.x.abs() < 2.0 && p.z.abs() < 2.0 && p.y >= 0.0 && p.y <= 0.0625;
        sys.update_item_drops(0.05, slab);
        assert!(
            sys.drops[0].pos.y > 0.0625,
            "Hizli dusen esya tek voksellik zeminden tunellememeli, y={}",
            sys.drops[0].pos.y
        );
    }

    #[test]
    fn test_item_drop_evicts_oldest_and_despawns_after_max_age() {
        let mut sys = DebrisSystem::new(29);
        for i in 0..MAX_ITEM_DROPS {
            sys.spawn_item_drop_with_delay(
                Vec3::new(i as f32 * 5.0, 1.0, 0.0),
                Some(Vec3::ZERO),
                material::WOOD,
                2,
                1,
                0.1,
            );
            sys.drops.last_mut().unwrap().age = (MAX_ITEM_DROPS - i) as f32;
        }
        // En eski (age = MAX_ITEM_DROPS) ve ikinci en eski (age = MAX_ITEM_DROPS - 1) sirayla atilmali
        sys.spawn_item_drop_with_delay(Vec3::new(-10.0, 1.0, 0.0), Some(Vec3::ZERO), material::STONE, 1, 1, 0.1);
        sys.spawn_item_drop_with_delay(Vec3::new(-20.0, 1.0, 0.0), Some(Vec3::ZERO), material::STONE, 1, 1, 0.1);
        assert_eq!(sys.drops.len(), MAX_ITEM_DROPS);
        assert_eq!(
            sys.drops.iter().filter(|d| d.item == 1).count(),
            2,
            "Yeni eklenen esya bir onceki ekleneni degil en eski esyayi silmeli"
        );
        sys.drops[0].age = ITEM_DROP_MAX_AGE_S;
        sys.update_item_drops(1.0 / 60.0, |p| p.y <= 0.0);
        assert_eq!(sys.drops.len(), MAX_ITEM_DROPS - 1, "Yas sinirini asan esya silinmeli");
    }

    #[test]
    fn test_damaged_tool_drop_does_not_merge_and_preserves_durability() {
        let mut sys = DebrisSystem::new(42);
        let origin = Vec3::new(0.0, 0.2, 0.0);
        // Hasarli tas kazma (durability = 17) ve saglam tas kazma (varsayilan max = 96)
        sys.spawn_item_drop_with_durability(
            origin,
            Some(Vec3::ZERO),
            material::STONE,
            crate::catalog::ITEM_STONE_PICKAXE,
            1,
            0.0,
            17,
        );
        sys.spawn_item_drop_with_delay(
            origin + Vec3::new(0.1, 0.0, 0.0),
            Some(Vec3::ZERO),
            material::STONE,
            crate::catalog::ITEM_STONE_PICKAXE,
            1,
            0.0,
        );
        for d in &mut sys.drops {
            d.age = 0.5;
        }
        sys.update_item_drops(1.0 / 60.0, |p| p.y <= 0.0);
        assert_eq!(
            sys.drops.len(),
            2,
            "Dayaniklilik tasiyan aletler birlesmemeli"
        );
        let picked = sys.collect_nearby_drops(origin, 2.0);
        assert_eq!(picked.len(), 2);
        let mut durs: Vec<u16> = picked.iter().map(|&(_, _, d)| d).collect();
        durs.sort_unstable();
        assert_eq!(durs, vec![17, 96]);
    }

    #[test]
    fn test_torch_drop_positions_filters_only_torches() {
        let mut sys = DebrisSystem::new(7);
        sys.spawn_item_drop_with_delay(Vec3::new(1.0, 2.0, 3.0), Some(Vec3::ZERO), material::CAMPFIRE_EMBER, 10, 1, 0.0);
        sys.spawn_item_drop_with_delay(Vec3::new(4.0, 5.0, 6.0), Some(Vec3::ZERO), material::WOOD, 2, 1, 0.0);
        sys.spawn_item_drop_with_delay(Vec3::new(7.0, 8.0, 9.0), Some(Vec3::ZERO), material::STONE, 1, 1, 0.0);
        sys.spawn_item_drop_with_delay(Vec3::new(-2.0, 3.0, -4.0), Some(Vec3::ZERO), material::CAMPFIRE_EMBER, 10, 1, 0.0);
        let torches: Vec<Vec3> = sys.torch_drop_positions().collect();
        assert_eq!(torches.len(), 2);
        assert_eq!(torches[0], Vec3::new(1.0, 2.18, 3.0));
        assert_eq!(torches[1], Vec3::new(-2.0, 3.18, -4.0));
    }
}
