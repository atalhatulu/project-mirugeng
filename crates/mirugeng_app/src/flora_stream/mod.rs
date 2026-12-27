//! Sonsuz dünya için 128×128 m hücre-bazlı deterministik flora & prop streaming sistemi.
//!
//! - Makro hücreler (ağaçlar 3 LOD, koruluklar, büyük kayalar, çalılar, devrik kütükler, mantarlar):
//!   oyuncu merkezli `FLORA_CELL_RADIUS` (13×13 = 169 hücre ≈ 1.66 × 1.66 km) penceresinde canlı tutulur.
//! - Detay hücreler (çimen, kır çiçeği, lale, sazlık, çakıl taşları):
//!   yalnızca `DETAIL_CELL_RADIUS` (5×5 = 25 hücre ≈ 640 × 640 m) yakın penceresinde tutulur.
//! - `SPECIES_OBJ_BASE..FLORA_SPECIES_COUNT` dinamik slotlarına (kamp ateşi, 3B yer eşyaları,
//!   parçacıklar) asla dokunulmaz.

use std::collections::{HashMap, HashSet};

use glam::Vec3;
use mirugeng_render::flora::{
    FloraInstance, FLORA_SPECIES_COUNT, PROP_LOG_VARIANTS, PROP_MUSHROOM_VARIANTS,
    PROP_ROCK_VARIANTS, SPECIES_BOULDER, SPECIES_BUSH, SPECIES_CORAL, SPECIES_DISTANT_PINE,
    SPECIES_DISTANT_TREE, SPECIES_FLOWER, SPECIES_GRASS,
    SPECIES_KELP, SPECIES_LILYPAD, SPECIES_OAK, SPECIES_OBJ_BASE, SPECIES_PINE, SPECIES_PROP_BASE,
    SPECIES_PROP_CACTUS_BASE,
    SPECIES_PROP_LOG_BASE, SPECIES_PROP_MUSHROOM_BASE, SPECIES_PROP_ROCK_BASE, SPECIES_TREE_BASE,
    SPECIES_TULIP_CLUSTER, TREE_LOD_COUNT,
};
use mirugeng_voxel::biome_gen::BiomeId;
use mirugeng_voxel::terrain_noise::sample_biome_at;
use mirugeng_voxel::{sample_landscape_height_m, LANDSCAPE_WATER_Y_M};

pub const FLORA_CELL_SIZE_M: f32 = 128.0;
/// 13×13 = 169 makro hücre ≈ 1.66 km × 1.66 km oyuncu merkezli canlı pencere.
pub const FLORA_CELL_RADIUS: i32 = 10;
/// 5×5 = 25 detay hücre (çimen, eğrelti, sazlık, çiçek).
pub const DETAIL_CELL_RADIUS: i32 = 2;
/// Kare başına üretilecek maksimum makro hücre sayısı (sıfır-takılma bütçesi).
#[cfg(test)]
pub const MAX_MACRO_CELLS_PER_FRAME: usize = 2;
/// Kare başına üretilecek maksimum detay hücre sayısı (sıfır-takılma bütçesi).
#[cfg(test)]
pub const MAX_DETAIL_CELLS_PER_FRAME: usize = 2;

const TREE_STRIDE_M: f32 = 9.2;
const PROP_STRIDE_M: f32 = 9.2;
const DETAIL_STRIDE_M: f32 = 1.85;
const MAX_FLORA_HEIGHT_M: f32 = 265.0;
const SPAWN_CLEAR_RADIUS_M: f32 = 16.0;

#[inline]
fn sample_biome_soft_for_flora(wx: f32, wz: f32, h_salt: u64, seed: u64) -> BiomeId {
    let jx = (((h_salt & 0xFFFF) as f32 / 65535.0) - 0.5) * 64.0;
    let jz = ((((h_salt >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * 64.0;
    sample_biome_at(wx + jx, wz + jz, seed)
}

#[inline]
fn hash2_u64(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[inline]
fn hash2_f32(x: i32, z: i32, seed: u64) -> f32 {
    ((hash2_u64(x, z, seed) >> 40) as f32) / 16_777_216.0
}

#[inline]
fn smooth_noise2(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2_f32(ix, iz, seed);
    let b = hash2_f32(ix + 1, iz, seed);
    let c = hash2_f32(ix, iz + 1, seed);
    let d = hash2_f32(ix + 1, iz + 1, seed);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

#[inline]
fn fbm2(x: f32, z: f32, seed: u64) -> f32 {
    let n0 = smooth_noise2(x, z, seed);
    let n1 = smooth_noise2(x * 2.03 + 11.7, z * 2.03 - 7.3, seed ^ 0x517C);
    let n2 = smooth_noise2(x * 4.11 - 5.2, z * 4.11 + 19.4, seed ^ 0xA29F);
    n0 * 0.56 + n1 * 0.29 + n2 * 0.15
}

#[inline]
fn pick_size_class_scale(r_class: f32, r_fine: f32) -> f32 {
    if r_class < 0.12 {
        0.50 + r_fine * 0.14
    } else if r_class < 0.36 {
        0.72 + r_fine * 0.16
    } else if r_class < 0.82 {
        0.95 + r_fine * 0.18
    } else {
        1.18 + r_fine * 0.22
    }
}

#[inline]
pub fn world_to_cell(world_pos: Vec3) -> (i32, i32) {
    (
        (world_pos.x / FLORA_CELL_SIZE_M).floor() as i32,
        (world_pos.z / FLORA_CELL_SIZE_M).floor() as i32,
    )
}

#[inline]
pub fn flora_remove_key(world_pos: Vec3) -> (i32, i32) {
    (
        (world_pos.x * 4.0).round() as i32,
        (world_pos.z * 4.0).round() as i32,
    )
}

#[inline]
fn chebyshev_dist(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

#[derive(Default)]
struct CellMacroFlora {
    entries: Vec<(usize, FloraInstance)>,
    tree_count: usize,
}

#[derive(Default)]
struct CellDetailFlora {
    entries: Vec<(usize, FloraInstance)>,
}

mod detail_gen;
mod macro_gen;
use detail_gen::generate_detail_cell;
use macro_gen::generate_macro_cell;

struct FloraGenJob {
    gen_id: u64,
    seed: u64,
    spawn_pos: Vec3,
    macro_coords: Vec<(i32, i32)>,
    detail_coords: Vec<(i32, i32)>,
}

struct FloraGenResult {
    gen_id: u64,
    macro_cells: Vec<((i32, i32), CellMacroFlora)>,
    detail_cells: Vec<((i32, i32), CellDetailFlora)>,
}

pub struct FloraCellStreamer {
    seed: u64,
    spawn_pos: Vec3,
    center_cell: Option<(i32, i32)>,
    detail_center: Option<(i32, i32)>,
    macro_cells: HashMap<(i32, i32), CellMacroFlora>,
    detail_cells: HashMap<(i32, i32), CellDetailFlora>,
    pending_macro: Vec<(i32, i32)>,
    pending_detail: Vec<(i32, i32)>,
    removed_keys: HashSet<(i32, i32)>,
    gen_id: u64,
    worker_tx: Option<std::sync::mpsc::Sender<FloraGenJob>>,
    worker_rx: Option<std::sync::mpsc::Receiver<FloraGenResult>>,
    in_flight: usize,
    pending_evict_rebuild: bool,
}

impl Default for FloraCellStreamer {
    fn default() -> Self {
        Self::new()
    }
}

impl FloraCellStreamer {
    pub fn new() -> Self {
        Self {
            seed: 0,
            spawn_pos: Vec3::ZERO,
            center_cell: None,
            detail_center: None,
            macro_cells: HashMap::new(),
            detail_cells: HashMap::new(),
            pending_macro: Vec::new(),
            pending_detail: Vec::new(),
            removed_keys: HashSet::new(),
            gen_id: 0,
            worker_tx: None,
            worker_rx: None,
            in_flight: 0,
            pending_evict_rebuild: false,
        }
    }

    fn ensure_worker(&mut self) {
        if self.worker_tx.is_some() {
            return;
        }
        let (job_tx, job_rx) = std::sync::mpsc::channel::<FloraGenJob>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<FloraGenResult>();
        let _ = std::thread::Builder::new()
            .name("mirugeng-flora".to_string())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let mut macro_cells = Vec::with_capacity(job.macro_coords.len());
                    for (cx, cz) in job.macro_coords {
                        macro_cells.push((
                            (cx, cz),
                            generate_macro_cell(cx, cz, job.seed, job.spawn_pos),
                        ));
                    }
                    let mut detail_cells = Vec::with_capacity(job.detail_coords.len());
                    for (cx, cz) in job.detail_coords {
                        detail_cells.push(((cx, cz), generate_detail_cell(cx, cz, job.seed)));
                    }
                    if res_tx
                        .send(FloraGenResult {
                            gen_id: job.gen_id,
                            macro_cells,
                            detail_cells,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        self.worker_tx = Some(job_tx);
        self.worker_rx = Some(res_rx);
    }

    /// Kuyrukta henüz üretilmemiş makro veya detay hücresi varsa `true` döner.
    #[cfg(test)]
    pub fn has_pending(&self) -> bool {
        !self.pending_macro.is_empty() || !self.pending_detail.is_empty()
    }

    /// Tüm önbelleği sıfırlar ve başlangıç penceresini 4 thread ile paralel üretir.
    /// `SPECIES_OBJ_BASE..FLORA_SPECIES_COUNT` dinamik slotlarına asla dokunmaz.
    pub fn reset(
        &mut self,
        seed: u64,
        spawn_pos: Vec3,
        flora_lists: &mut [Vec<FloraInstance>; FLORA_SPECIES_COUNT],
    ) -> usize {
        self.seed = seed;
        self.spawn_pos = spawn_pos;
        self.macro_cells.clear();
        self.detail_cells.clear();
        self.pending_macro.clear();
        self.pending_detail.clear();
        self.removed_keys.clear();
        self.gen_id = self.gen_id.wrapping_add(1);
        self.in_flight = 0;
        self.pending_evict_rebuild = false;
        if let Some(rx) = &self.worker_rx {
            while rx.try_recv().is_ok() {}
        }

        let center = world_to_cell(spawn_pos);
        self.center_cell = Some(center);
        self.detail_center = Some(center);

        let mut macro_coords = Vec::with_capacity(
            ((FLORA_CELL_RADIUS * 2 + 1) * (FLORA_CELL_RADIUS * 2 + 1)) as usize,
        );
        for dz in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
            for dx in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
                macro_coords.push((center.0 + dx, center.1 + dz));
            }
        }
        let mut detail_coords = Vec::with_capacity(
            ((DETAIL_CELL_RADIUS * 2 + 1) * (DETAIL_CELL_RADIUS * 2 + 1)) as usize,
        );
        for dz in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
            for dx in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
                detail_coords.push((center.0 + dx, center.1 + dz));
            }
        }

        const WORKERS: usize = 4;
        let macro_chunk = macro_coords.len().div_ceil(WORKERS);
        let detail_chunk = detail_coords.len().div_ceil(WORKERS);

        let macro_results: Vec<Vec<((i32, i32), CellMacroFlora)>> = std::thread::scope(|s| {
            let handles: Vec<_> = macro_coords
                .chunks(macro_chunk)
                .map(|slice| {
                    s.spawn(move || {
                        slice
                            .iter()
                            .map(|&(cx, cz)| {
                                ((cx, cz), generate_macro_cell(cx, cz, seed, spawn_pos))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let detail_results: Vec<Vec<((i32, i32), CellDetailFlora)>> = std::thread::scope(|s| {
            let handles: Vec<_> = detail_coords
                .chunks(detail_chunk)
                .map(|slice| {
                    s.spawn(move || {
                        slice
                            .iter()
                            .map(|&(cx, cz)| ((cx, cz), generate_detail_cell(cx, cz, seed)))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let mut total_trees = 0usize;
        for batch in macro_results {
            for (coord, cell) in batch {
                total_trees += cell.tree_count;
                self.macro_cells.insert(coord, cell);
            }
        }
        for batch in detail_results {
            for (coord, cell) in batch {
                self.detail_cells.insert(coord, cell);
            }
        }

        self.rebuild_static_lists(flora_lists);
        total_trees
    }

    /// Oyuncu yeni bir 128×128 m hücreye geçtiyse pencereyi kaydırır ve eksik hücreleri
    /// mesafeye göre sıralayarak kuyruğa alır. Her çağrıda en fazla
    /// `MAX_MACRO_CELLS_PER_FRAME` + `MAX_DETAIL_CELLS_PER_FRAME` hücre üretir.
    /// Kuyruk boş ve oyuncu aynı hücrede ise 0 maliyetle hemen `false` döner.
    #[cfg(test)]
    pub fn update(
        &mut self,
        player_pos: Vec3,
        flora_lists: &mut [Vec<FloraInstance>; FLORA_SPECIES_COUNT],
    ) -> bool {
        let cur = world_to_cell(player_pos);
        let mut changed = false;

        if self.center_cell != Some(cur) || self.detail_center != Some(cur) {
            self.center_cell = Some(cur);
            self.detail_center = Some(cur);

            let prev_macro = self.macro_cells.len();
            self.macro_cells
                .retain(|&coord, _| chebyshev_dist(coord, cur) <= FLORA_CELL_RADIUS);
            let prev_detail = self.detail_cells.len();
            self.detail_cells
                .retain(|&coord, _| chebyshev_dist(coord, cur) <= DETAIL_CELL_RADIUS);
            if self.macro_cells.len() != prev_macro || self.detail_cells.len() != prev_detail {
                changed = true;
            }

            self.pending_macro.clear();
            for dz in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
                for dx in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
                    let coord = (cur.0 + dx, cur.1 + dz);
                    if !self.macro_cells.contains_key(&coord) {
                        self.pending_macro.push(coord);
                    }
                }
            }
            // En yakınlar en sonda olsun ki `pop()` en yakın hücreyi çeksin.
            self.pending_macro.sort_by_key(|&c| {
                let d0 = c.0 - cur.0;
                let d1 = c.1 - cur.1;
                std::cmp::Reverse(d0 * d0 + d1 * d1)
            });

            self.pending_detail.clear();
            for dz in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
                for dx in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
                    let coord = (cur.0 + dx, cur.1 + dz);
                    if !self.detail_cells.contains_key(&coord) {
                        self.pending_detail.push(coord);
                    }
                }
            }
            self.pending_detail.sort_by_key(|&c| {
                let d0 = c.0 - cur.0;
                let d1 = c.1 - cur.1;
                std::cmp::Reverse(d0 * d0 + d1 * d1)
            });
        }

        for _ in 0..MAX_MACRO_CELLS_PER_FRAME {
            let Some(coord) = self.pending_macro.pop() else {
                break;
            };
            if !self.macro_cells.contains_key(&coord) {
                let cell = generate_macro_cell(coord.0, coord.1, self.seed, self.spawn_pos);
                self.macro_cells.insert(coord, cell);
                changed = true;
            }
        }
        for _ in 0..MAX_DETAIL_CELLS_PER_FRAME {
            let Some(coord) = self.pending_detail.pop() else {
                break;
            };
            if !self.detail_cells.contains_key(&coord) {
                let cell = generate_detail_cell(coord.0, coord.1, self.seed);
                self.detail_cells.insert(coord, cell);
                changed = true;
            }
        }

        if changed {
            self.rebuild_static_lists(flora_lists);
            true
        } else {
            false
        }
    }

    /// Arka plan thread'i ile bloklamayan flora hücre streaming güncellemesi.
    /// Ana thread üzerinde asla hücre üretmez; tüm yeni hücreler tamamlandığında
    /// `rebuild_static_lists` yalnızca 1 kez çağrılır.
    pub fn update_async(
        &mut self,
        player_pos: Vec3,
        flora_lists: &mut [Vec<FloraInstance>; FLORA_SPECIES_COUNT],
    ) -> bool {
        self.ensure_worker();
        let mut completed_any = false;
        if let Some(rx) = &self.worker_rx {
            while let Ok(res) = rx.try_recv() {
                if res.gen_id != self.gen_id {
                    continue;
                }
                self.in_flight = self.in_flight.saturating_sub(1);
                for (coord, cell) in res.macro_cells {
                    self.macro_cells.entry(coord).or_insert(cell);
                    completed_any = true;
                }
                for (coord, cell) in res.detail_cells {
                    self.detail_cells.entry(coord).or_insert(cell);
                    completed_any = true;
                }
            }
        }

        let cur = world_to_cell(player_pos);
        if self.center_cell != Some(cur) || self.detail_center != Some(cur) {
            self.center_cell = Some(cur);
            self.detail_center = Some(cur);

            let prev_macro = self.macro_cells.len();
            self.macro_cells
                .retain(|&coord, _| chebyshev_dist(coord, cur) <= FLORA_CELL_RADIUS);
            let prev_detail = self.detail_cells.len();
            self.detail_cells
                .retain(|&coord, _| chebyshev_dist(coord, cur) <= DETAIL_CELL_RADIUS);
            if self.macro_cells.len() != prev_macro || self.detail_cells.len() != prev_detail {
                self.pending_evict_rebuild = true;
            }

            let mut missing_macro = Vec::new();
            for dz in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
                for dx in -FLORA_CELL_RADIUS..=FLORA_CELL_RADIUS {
                    let coord = (cur.0 + dx, cur.1 + dz);
                    if !self.macro_cells.contains_key(&coord) {
                        missing_macro.push(coord);
                    }
                }
            }
            missing_macro.sort_by_key(|&c| {
                let d0 = c.0 - cur.0;
                let d1 = c.1 - cur.1;
                d0 * d0 + d1 * d1
            });

            let mut missing_detail = Vec::new();
            for dz in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
                for dx in -DETAIL_CELL_RADIUS..=DETAIL_CELL_RADIUS {
                    let coord = (cur.0 + dx, cur.1 + dz);
                    if !self.detail_cells.contains_key(&coord) {
                        missing_detail.push(coord);
                    }
                }
            }
            missing_detail.sort_by_key(|&c| {
                let d0 = c.0 - cur.0;
                let d1 = c.1 - cur.1;
                d0 * d0 + d1 * d1
            });

            if !missing_macro.is_empty() || !missing_detail.is_empty() {
                if let Some(tx) = &self.worker_tx {
                    let job = FloraGenJob {
                        gen_id: self.gen_id,
                        seed: self.seed,
                        spawn_pos: self.spawn_pos,
                        macro_coords: missing_macro,
                        detail_coords: missing_detail,
                    };
                    if tx.send(job).is_ok() {
                        self.in_flight += 1;
                    }
                }
            }
        }

        if completed_any || (self.pending_evict_rebuild && self.in_flight == 0) {
            self.pending_evict_rebuild = false;
            self.rebuild_static_lists(flora_lists);
            true
        } else {
            false
        }
    }

    /// Kesilen ağaç veya kırılan prop konumunu kalıcı olarak işaretler.
    pub fn mark_removed(&mut self, world_pos: Vec3) {
        self.removed_keys.insert(flora_remove_key(world_pos));
    }

    /// Kaldırılmış flora anahtarlarını deterministik sıralı liste olarak dışa aktarır.
    pub fn export_removed_keys(&self) -> Vec<(i32, i32)> {
        let mut keys: Vec<(i32, i32)> = self.removed_keys.iter().copied().collect();
        keys.sort_unstable();
        keys
    }

    /// Kaydedilmiş kaldırılmış flora anahtarlarını geri yükler.
    pub fn import_removed_keys(&mut self, keys: &[(i32, i32)]) {
        self.removed_keys.extend(keys.iter().copied());
    }

    fn rebuild_static_lists(
        &self,
        flora_lists: &mut [Vec<FloraInstance>; FLORA_SPECIES_COUNT],
    ) {
        for slot in &mut flora_lists[..SPECIES_OBJ_BASE] {
            slot.clear();
        }
        flora_lists[SPECIES_LILYPAD].clear();
        flora_lists[SPECIES_TULIP_CLUSTER].clear();
        let no_removed = self.removed_keys.is_empty();
        let center_c = self.center_cell;
        for (&coord, cell) in &self.macro_cells {
            let cdist = center_c.map_or(0, |c| chebyshev_dist(coord, c));
            for &(sp, inst) in &cell.entries {
                if sp >= SPECIES_OBJ_BASE && sp != SPECIES_LILYPAD && sp != SPECIES_TULIP_CLUSTER {
                    continue;
                }
                // Mesafe bazlı bellek/instance filtrelemesi (uzak hücrelerde 3x LOD kopyası ve prop tutulmaz)
                if sp == SPECIES_DISTANT_TREE || sp == SPECIES_DISTANT_PINE {
                    // Tüm yüklü hücrelerde billboard hazır olsun (hücre köşesinde 160..181 m kaybolma olmasın)
                } else if (SPECIES_TREE_BASE..SPECIES_PROP_BASE).contains(&sp) {
                    let lod_i = (sp - SPECIES_TREE_BASE) % TREE_LOD_COUNT;
                    let max_cd = match lod_i {
                        0 => 1,
                        1 => 2,
                        _ => 3,
                    };
                    if cdist > max_cd {
                        continue;
                    }
                } else if (SPECIES_PROP_BASE..SPECIES_OBJ_BASE).contains(&sp) && cdist > 3 {
                    continue;
                }
                if no_removed {
                    flora_lists[sp].push(inst);
                } else {
                    let key = flora_remove_key(Vec3::new(
                        inst.pos_scale[0],
                        inst.pos_scale[1],
                        inst.pos_scale[2],
                    ));
                    if !self.removed_keys.contains(&key) {
                        flora_lists[sp].push(inst);
                    }
                }
            }
        }
        for cell in self.detail_cells.values() {
            for &(sp, inst) in &cell.entries {
                if sp >= SPECIES_OBJ_BASE && sp != SPECIES_LILYPAD && sp != SPECIES_TULIP_CLUSTER {
                    continue;
                }
                if no_removed {
                    flora_lists[sp].push(inst);
                } else {
                    let key = flora_remove_key(Vec3::new(
                        inst.pos_scale[0],
                        inst.pos_scale[1],
                        inst.pos_scale[2],
                    ));
                    if !self.removed_keys.contains(&key) {
                        flora_lists[sp].push(inst);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_voxel::DEFAULT_WORLD_SEED;

    #[test]
    fn test_flora_cell_streamer_generates_at_spawn_and_far_coordinates() {
        let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        let mut streamer = FloraCellStreamer::new();
        let spawn = Vec3::ZERO;
        let trees_origin = streamer.reset(DEFAULT_WORLD_SEED, spawn, &mut lists);
        assert!(trees_origin > 0, "baslangic konumunda agac uretilmeli");
        assert!(!streamer.update(Vec3::new(10.0, 0.0, 10.0), &mut lists));

        let far = Vec3::new(5000.0, 80.0, 5000.0);
        assert!(streamer.update(far, &mut lists));
        while streamer.has_pending() {
            streamer.update(far, &mut lists);
        }
        let far_cell = world_to_cell(far);
        assert!(
            streamer
                .macro_cells
                .keys()
                .all(|&c| chebyshev_dist(c, far_cell) <= FLORA_CELL_RADIUS),
            "eski hucreler pencereden temizlenmeli"
        );
        let static_total: usize = lists[..SPECIES_OBJ_BASE].iter().map(|v| v.len()).sum();
        assert!(static_total > 0, "5000,5000 konumunda flora uretilmeli");
    }

    #[test]
    fn test_flora_cell_streamer_incremental_budget_limits_work_per_frame() {
        let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        let mut streamer = FloraCellStreamer::new();
        streamer.reset(DEFAULT_WORLD_SEED, Vec3::ZERO, &mut lists);

        let far = Vec3::new(5000.0, 80.0, 5000.0);
        assert!(streamer.update(far, &mut lists));
        assert!(streamer.has_pending(), "tek karede tum pencere bitmemeli");
        assert!(
            streamer.macro_cells.len() <= MAX_MACRO_CELLS_PER_FRAME,
            "tek karede en fazla MAX_MACRO_CELLS_PER_FRAME makro hucre uretilmeli"
        );
        assert!(
            streamer.detail_cells.len() <= MAX_DETAIL_CELLS_PER_FRAME,
            "tek karede en fazla MAX_DETAIL_CELLS_PER_FRAME detay hucre uretilmeli"
        );
    }

    #[test]
    fn test_flora_cell_streamer_respects_removed_trees() {
        let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        let mut streamer = FloraCellStreamer::new();
        streamer.reset(DEFAULT_WORLD_SEED, Vec3::ZERO, &mut lists);

        let mut target_pos = None;
        for vi in 0..crate::space_trees::SPACE_TREE_VARIANTS {
            let slot = SPECIES_TREE_BASE + vi * TREE_LOD_COUNT;
            if let Some(inst) = lists[slot].first() {
                target_pos = Some((slot, inst.pos_scale));
                break;
            }
        }
        let (slot, ps) = target_pos.expect("en az bir agac olmali");
        let wp = Vec3::new(ps[0], ps[1], ps[2]);
        streamer.mark_removed(wp);

        // Pencereyi uzaklaştırıp geri getir (hücre sıfırdan yeniden üretilsin)
        let far = Vec3::new(5000.0, 80.0, 5000.0);
        streamer.update(far, &mut lists);
        streamer.update(Vec3::ZERO, &mut lists);
        while streamer.has_pending() {
            streamer.update(Vec3::ZERO, &mut lists);
        }

        let target_key = flora_remove_key(wp);
        let still_exists = lists[slot].iter().any(|i| {
            flora_remove_key(Vec3::new(i.pos_scale[0], i.pos_scale[1], i.pos_scale[2]))
                == target_key
        });
        assert!(!still_exists, "mark_removed yapilan agac geri dogmamali");
    }

    #[test]
    fn test_flora_cell_streamer_async_generates_without_blocking() {
        let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        let mut streamer = FloraCellStreamer::new();
        streamer.reset(DEFAULT_WORLD_SEED, Vec3::ZERO, &mut lists);

        let far = Vec3::new(5000.0, 80.0, 5000.0);
        assert!(!streamer.update_async(far, &mut lists));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut done = false;
        while std::time::Instant::now() < deadline {
            if streamer.update_async(far, &mut lists) {
                done = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(done, "arka plan flora uretimi zamaninda tamamlanmali");
        let static_total: usize = lists[..SPECIES_OBJ_BASE].iter().map(|v| v.len()).sum();
        assert!(static_total > 0, "async uretim sonrasi flora dolu olmali");
    }

    #[test]
    fn test_underwater_kelp_spawns_across_shallow_mid_and_deep_buckets() {
        let seed = DEFAULT_WORLD_SEED;
        let mut kelp_shallow = 0usize;
        let mut kelp_mid = 0usize;
        let mut kelp_deep = 0usize;
        let mut coral_shallow = 0usize;
        let mut coral_mid = 0usize;
        let mut coral_deep = 0usize;

        // Scan ocean/trench cells in the infinite world
        for cz in -24..=24i32 {
            for cx in -24..=24i32 {
                let wx = (cx as f32 + 0.5) * FLORA_CELL_SIZE_M;
                let wz = (cz as f32 + 0.5) * FLORA_CELL_SIZE_M;
                if sample_landscape_height_m(wx, wz, seed) >= LANDSCAPE_WATER_Y_M - 0.5 {
                    continue;
                }
                let cell = generate_detail_cell(cx, cz, seed);
                for (sp, inst) in cell.entries {
                    let depth = LANDSCAPE_WATER_Y_M - (inst.pos_scale[1] + 0.0625);
                    if sp == SPECIES_KELP {
                        if depth < 6.0 {
                            kelp_shallow += 1;
                        } else if depth < 18.0 {
                            kelp_mid += 1;
                        } else {
                            kelp_deep += 1;
                        }
                    } else if sp == SPECIES_CORAL {
                        if depth < 6.0 {
                            coral_shallow += 1;
                        } else if depth < 18.0 {
                            coral_mid += 1;
                        } else {
                            coral_deep += 1;
                        }
                    }
                }
            }
        }
        eprintln!(
            "underwater_buckets: kelp=[shallow:{kelp_shallow}, mid:{kelp_mid}, deep:{kelp_deep}] coral=[shallow:{coral_shallow}, mid:{coral_mid}, deep:{coral_deep}]"
        );
        assert!(kelp_shallow > 0, "shallow (0.85..6m) kelp must spawn");
        assert!(kelp_mid > 0, "mid (6..18m) kelp must spawn");
        assert!(kelp_deep > 0, "deep (18..48m) kelp must spawn");
    }

    #[test]
    fn test_sky_island_flora_spawns_trees_and_details_above_240m() {
        let seed = 42_1337u64;
        let spawn = Vec3::new(0.0, 70.0, 0.0);
        let cell = world_to_cell(Vec3::new(150.0, 270.0, 120.0));
        let macro_f = generate_macro_cell(cell.0, cell.1, seed, spawn);
        let detail_f = generate_detail_cell(cell.0, cell.1, seed);
        let sky_trees = macro_f
            .entries
            .iter()
            .filter(|(sp, inst)| *sp >= SPECIES_TREE_BASE && *sp < SPECIES_TREE_BASE + mirugeng_render::flora::TREE_KIND_COUNT * TREE_LOD_COUNT && inst.pos_scale[1] > 240.0)
            .count();
        let sky_details = detail_f
            .entries
            .iter()
            .filter(|(_, inst)| inst.pos_scale[1] > 240.0)
            .count();
        assert!(sky_trees > 0, "Uçan ada üzerinde ağaç üretilmeli");
        assert!(sky_details > 0, "Uçan ada üzerinde detay flora üretilmeli");
    }

    #[test]
    fn test_macro_cell_deterministic_and_no_nans() {
        let seed = DEFAULT_WORLD_SEED;
        let spawn = Vec3::new(0.0, 70.0, 0.0);
        let a = generate_macro_cell(2, -3, seed, spawn);
        let b = generate_macro_cell(2, -3, seed, spawn);
        assert_eq!(a.entries.len(), b.entries.len(), "makro hücre üretimi deterministik olmalı");
        assert_eq!(a.tree_count, b.tree_count);
        for ((sp_a, inst_a), (sp_b, inst_b)) in a.entries.iter().zip(b.entries.iter()) {
            assert_eq!(sp_a, sp_b);
            assert_eq!(inst_a.pos_scale, inst_b.pos_scale);
            assert_eq!(inst_a.rot_color, inst_b.rot_color);
            assert!(inst_a.pos_scale.iter().all(|v| v.is_finite()));
            assert!(inst_a.rot_color.iter().all(|v| v.is_finite()));
        }
    }
}
