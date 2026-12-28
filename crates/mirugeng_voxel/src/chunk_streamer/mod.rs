//! 6-kademeli (`12.5 cm .. 4.0 m`) 3B (X, Y, Z) sonsuz asenkron Greedy-Mesh akış motoru.

mod queue;
#[cfg(test)]
mod tests;

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use parking_lot::{Condvar, Mutex};
use std::thread::{self, JoinHandle};

use glam::Vec3;

use crate::greedy_mesher::{
    greedy_mesh_chunk, sample_landscape_height_m, GreedyChunkMesh,
    VoxelVertex, GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M,
};

pub use queue::{
    lod_aligned_xz_range, lod_aligned_xz_range_q, lod_aligned_xz_range_r, lod_cy_range,
    lod_in_aligned_circle_r, lod_preset_radii, ChunkKey, StreamTick, StreamedChunkResult,
    LOD_COUNT, LOD_VOXEL_M, MIN_WORLD_Y_M,
};
use queue::{
    has_visible_ancestor, is_chunk_in_visible_cone, is_parent_covered_fast, make_stream_job,
    parent_key, SharedStreamQueue, StreamJob,
};
#[cfg(test)]
use queue::is_ridge_occluded;

/// 2 km ada L3 iskeleti (|cx|, |cz| <= 20) VRAM'de kalıcı tutulur (~12 MB);
/// yakın L0/L1/L2 chunk'ları ise RAM'de pişmiş-mesh LRU önbelleğinde (en fazla 1.500 chunk ≈ ~60 MB) saklanır.
const ISLAND_L3_PIN_HALF: i32 = 20;
const MAX_RAM_MESH_CACHE: usize = 3200;
const MAX_EMPTY_CHUNK_CACHE: usize = 16_384;

/// 4 halkalı (`12.5 cm .. 1.0 m`, canlı kalite ayarlı) 3B (X, Y, Z) sonsuz asenkron Greedy-Mesh akış yöneticisi.
pub struct InfiniteChunkStreamer {
    seed: u64,
    loaded: HashSet<ChunkKey>,
    pending: HashSet<ChunkKey>,
    /// Boş (0 üçgen) olduğu bilinen chunk anahtarları: 5-10 m ileri-geri yürürken
    /// işçilere tekrar gönderilmeden sessizce `loaded` olarak işaretlenir.
    empty_cache: HashSet<ChunkKey>,
    /// Yakın (LOD 0..2) pişmiş mesh LRU önbelleği: geri dönüşlerde CPU arazi+meshing 0 ms!
    mesh_cache: HashMap<ChunkKey, (u32, [f32; 3], f32, Arc<GreedyChunkMesh>)>,
    last_centers: [(i32, i32, i32); LOD_COUNT],
    last_zoom_centers: Vec<[(i32, i32, i32); 6]>,
    last_fwd_xz: Vec3,
    smoothed_fwd_xz: Vec3,
    lod_quality: u8,
    lod_radii: [i32; LOD_COUNT],
    forward_shift_ratio: f32,
    last_effective_quality: u8,
    last_min_lod: u8,
    max_active_lod: u8,
    underground_map_mode: bool,
    quality_dirty: bool,
    initialized: bool,
    last_player_underground: bool,
    last_player_below_ground: bool,
    true_covered_parents: HashSet<ChunkKey>,
    cached_hidden: Arc<HashSet<ChunkKey>>,
    recompute_candidates: [HashSet<ChunkKey>; LOD_COUNT],
    recompute_scratch: Vec<ChunkKey>,
    col_bounds: HashMap<(u8, i32, i32), (i32, i32)>,
    /// Dikey penceresi kırpılmış alt LOD sütun maskesi: bit 0 = alt kırpıldı, bit 1 = üst kırpıldı.
    col_clip_mask: HashMap<(u8, i32, i32), u8>,
    /// Katman 1 (uçan adalar) sütun dikey aralıkları: zemin bandından bağımsız çift-bant akış için.
    sky_col_bounds: HashMap<(u8, i32, i32), (i32, i32)>,
    /// Oyuncunun kazdığı/inşa ettiği LOD 0 chunk anahtarları (arazi yüzey bandı dışında kalan
    /// havadaki yapıların da akışa ve LOD kapsamına dahil edilmesi için).
    edited_lod0: HashSet<(i32, i32, i32)>,
    /// Bu düzenlemelerden türetilen, her LOD için düzenleme içeren chunk sütunlarının dikey aralığı.
    edited_col_bounds: HashMap<(u8, i32, i32), (i32, i32)>,
    edited_dirty: bool,
    hidden_dirty: bool,
    /// Dilimli `enqueue_box` bütçe devam imleci `(lod, next_cz)`: `enq_budget_hit` sonrası
    /// bir sonraki karede aynı satırdan ilerleyerek `full_recompute` sonsuz döngüsünü önler.
    enq_resume: Option<(usize, i32)>,
    update_tick: u32,
    cached_vis_counts: (usize, usize, usize, usize),
    job_queue: Arc<(Mutex<SharedStreamQueue>, Condvar)>,
    res_rx: Receiver<StreamedChunkResult>,
    workers: Vec<JoinHandle<()>>,
}

fn mesh_bytes(mesh: &GreedyChunkMesh) -> usize {
    (mesh.vertices.len() + mesh.water_vertices.len()) * std::mem::size_of::<VoxelVertex>()
        + (mesh.indices.len() + mesh.water_indices.len()) * std::mem::size_of::<u32>()
}

fn unhide_uncovered_descendants(
    root: ChunkKey,
    loaded: &HashSet<ChunkKey>,
    true_covered_parents: &HashSet<ChunkKey>,
    cached_hidden: &mut HashSet<ChunkKey>,
) -> bool {
    let mut changed = false;
    let mut stack = vec![root];
    while let Some((lod, cx, cy, cz)) = stack.pop() {
        if lod == 0 {
            continue;
        }
        let child_lod = lod - 1;
        for dz in 0..2 {
            for dy in 0..2 {
                for dx in 0..2 {
                    let ch = (child_lod, cx * 2 + dx, cy * 2 + dy, cz * 2 + dz);
                    if true_covered_parents.contains(&ch) {
                        stack.push(ch);
                    } else if loaded.contains(&ch) {
                        changed |= cached_hidden.remove(&ch);
                    }
                }
            }
        }
    }
    changed
}

/// Bekleyen LOD 0 sayısı arttıkça kare başına sonuç toplama bütçesini katlar.
/// Doğuş/ışınlanma sonrası binlerce 2 m LOD 0 küpi beklerken sabit bütçe saniyelerce
/// kaba yüzey demekti; kuyruk boşalınca boost kendiliğinden 1'e iner.
#[inline]
pub(super) fn zoom_lod_range(z_dist: f32) -> std::ops::RangeInclusive<usize> {
    if z_dist < 180.0 {
        1..=2
    } else if z_dist < 650.0 {
        2..=3
    } else if z_dist < 1800.0 {
        3..=4
    } else {
        4..=5
    }
}

#[inline]
pub(super) fn drain_boost(l0_pending: usize) -> u8 {
    if l0_pending > 2048 {
        6
    } else if l0_pending > 512 {
        3
    } else if l0_pending > 128 {
        2
    } else {
        1
    }
}

impl InfiniteChunkStreamer {
    pub fn new(seed: u64, initial_loaded: impl IntoIterator<Item = ChunkKey>) -> Self {
        let loaded: HashSet<ChunkKey> = initial_loaded.into_iter().collect();
        let job_queue = Arc::new((
            Mutex::new(SharedStreamQueue {
                jobs: BinaryHeap::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let (res_tx, res_rx) = mpsc::channel::<StreamedChunkResult>();
        let worker_count = thread::available_parallelism()
            .map(|n| (n.get().saturating_sub(1)).clamp(3, 12))
            .unwrap_or(3);

        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let jq = Arc::clone(&job_queue);
            let tx = res_tx.clone();
            workers.push(thread::spawn(move || loop {
                let job = {
                    let (lock, cvar) = &*jq;
                    let mut guard = lock.lock();
                    while guard.jobs.is_empty() && !guard.shutdown {
                        cvar.wait(&mut guard);
                    }
                    if guard.shutdown {
                        break;
                    }
                    guard.jobs.pop()
                };
                let Some(job) = job else {
                    continue;
                };
                let key = job.key;
                let (lod, cx, cy, cz) = key;
                let vox_m = LOD_VOXEL_M[lod as usize];
                let span = GREEDY_CHUNK_SIZE as f32 * vox_m;
                let origin = [cx as f32 * span, cy as f32 * span, cz as f32 * span];
                let detail_flora = lod == 0;
                let allow_caves = lod <= 3 || (lod <= 5 && cy < 0);
                let res = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let padded = crate::terrain_gen::generate_landscape_chunk_for_stream(
                        cx,
                        cy,
                        cz,
                        vox_m,
                        seed,
                        detail_flora,
                        lod == 0, // LOD 0 yeraltı taşı dolu üretilir: kazma/sürtmede mavi chunk boşluğu 0!
                        allow_caves,
                    );
                    let mesh = greedy_mesh_chunk(&padded, origin[1], vox_m);
                    let padded_lod0 = if lod == 0 && !mesh.is_empty() {
                        Some(padded)
                    } else {
                        None
                    };
                    StreamedChunkResult {
                        key,
                        origin,
                        voxel_m: vox_m,
                        mesh,
                        padded_lod0,
                    }
                })) {
                    Ok(r) => r,
                    Err(_) => {
                        eprintln!("[Mirugeng] Chunk worker panic: {key:?}, pending temizleniyor.");
                        StreamedChunkResult {
                            key,
                            origin,
                            voxel_m: vox_m,
                            mesh: GreedyChunkMesh::default(),
                            padded_lod0: None,
                        }
                    }
                };
                if tx.send(res).is_err() {
                    break;
                }
            }));
        }

        let true_covered_parents = HashSet::new();
        Self {
            seed,
            loaded,
            pending: HashSet::new(),
            empty_cache: HashSet::with_capacity(2048),
            mesh_cache: HashMap::with_capacity(512),
            last_centers: [(i32::MAX, i32::MAX, i32::MAX); LOD_COUNT],
            last_zoom_centers: Vec::new(),
            last_fwd_xz: Vec3::Z,
            smoothed_fwd_xz: Vec3::Z,
            lod_quality: 1, // Varsayılan ORTA (LOD 0..3: 12.5 cm .. 1.0 m maks. küp)
            lod_radii: lod_preset_radii(1),
            forward_shift_ratio: 0.0,
            last_effective_quality: 1,
            last_min_lod: 0,
            max_active_lod: (LOD_COUNT - 1) as u8,
            underground_map_mode: false,
            quality_dirty: false,
            initialized: false,
            last_player_underground: false,
            last_player_below_ground: false,
            true_covered_parents,
            cached_hidden: Arc::new(HashSet::new()),
            recompute_candidates: std::array::from_fn(|_| HashSet::new()),
            recompute_scratch: Vec::with_capacity(256),
            col_bounds: HashMap::with_capacity(2048),
            col_clip_mask: HashMap::with_capacity(2048),
            sky_col_bounds: HashMap::with_capacity(256),
            edited_lod0: HashSet::new(),
            edited_col_bounds: HashMap::new(),
            edited_dirty: false,
            hidden_dirty: true,
            enq_resume: None,
            update_tick: 0,
            cached_vis_counts: (0, 0, 0, 0),
            job_queue,
            res_rx,
            workers,
        }
    }

    /// Dünyada düzenlenmiş (kazı/inşa/geri al) LOD 0 chunk'larını akış motoruna bildirir.
    /// Böylece arazi yüzey bandının üstünde kalan hava chunk'larındaki yapılar da doğru LOD'da
    /// yüklenir, yeniden örülür ve oyuncu uzaklaşınca normal biçimde boşaltılır.
    fn record_edited_lod0(&mut self, keys: &[(i32, i32, i32)], mark_loaded: bool) -> bool {
        let mut changed = false;
        for &(cx, cy, cz) in keys {
            if mark_loaded {
                let key = (0u8, cx, cy, cz);
                self.pending.remove(&key);
                if self.loaded.insert(key) {
                    changed = true;
                    self.hidden_dirty = true;
                }
            }
            if !self.edited_lod0.insert((cx, cy, cz)) {
                continue;
            }
            changed = true;
            for lod in 0..LOD_COUNT {
                let ratio = 1i32 << lod;
                let pcx = cx.div_euclid(ratio);
                let pcy = cy.div_euclid(ratio);
                let pcz = cz.div_euclid(ratio);
                let lk = (lod as u8, pcx, pcz);
                self.empty_cache.remove(&(lod as u8, pcx, pcy, pcz));
                let e = self
                    .edited_col_bounds
                    .entry(lk)
                    .or_insert((pcy, pcy));
                e.0 = e.0.min(pcy);
                e.1 = e.1.max(pcy);
                // Anında mevcut sütun sınırlarına da yansıt: bir sonraki akış güncellemesindeki
                // boşaltma (evict) kontrolü henüz enqueue_box çalışmadan düzenlenmiş havadaki
                // chunk'ları yanlışlıkla menzil dışı saymasın.
                let c = self.col_bounds.entry(lk).or_insert((e.0, e.1));
                c.0 = c.0.min(e.0);
                c.1 = c.1.max(e.1);
            }
        }
        if changed {
            self.edited_dirty = true;
            self.enq_resume = None;
        }
        changed
    }

    /// Dünyada düzenlenmiş (kazı/inşa/geri al) LOD 0 chunk'larını akış motoruna bildirir.
    /// Böylece arazi yüzey bandının üstünde kalan hava chunk'larındaki yapılar da doğru LOD'da
    /// yüklenir, yeniden örülür ve oyuncu uzaklaşınca normal biçimde boşaltılır.
    pub fn register_edited_lod0_chunks(&mut self, keys: &[(i32, i32, i32)]) {
        let _ = self.record_edited_lod0(keys, false);
    }

    /// Anında düzenlenen (inşa/kazı/undo) LOD 0 chunk'larını hem kaydeder hem `loaded` işaretler;
    /// böylece GPU yükleme kapısı (`streamer.is_loaded`) onları atlamaz ve ilk kareden görünürler.
    /// Sonraki akış güncellemeleri menzil dışına çıkınca normal biçimde boşaltır.
    pub fn mark_edited_lod0_loaded(&mut self, keys: &[(i32, i32, i32)]) {
        let _ = self.record_edited_lod0(keys, true);
    }

    /// Kayıt yükleme / yeni dünya sonrası düzenleme kayıtlarını sıfırlar.
    pub fn clear_edited_lod0_chunks(&mut self) {
        self.edited_lod0.clear();
        self.edited_col_bounds.clear();
        self.empty_cache.clear();
        self.edited_dirty = true;
        self.enq_resume = None;
    }

    pub fn set_lod_quality(&mut self, quality: u8) {
        let q = quality.min(3);
        let preset = lod_preset_radii(q);
        let max_l = (LOD_COUNT - 1) as u8;
        if self.lod_quality != q || self.lod_radii != preset || self.max_active_lod != max_l {
            self.lod_quality = q;
            self.lod_radii = preset;
            self.max_active_lod = max_l;
            self.quality_dirty = true;
            self.enq_resume = None;
        }
    }

    pub fn set_max_active_lod(&mut self, max_lod: u8) {
        let m = max_lod.min((LOD_COUNT - 1) as u8);
        if self.max_active_lod != m {
            self.max_active_lod = m;
            self.quality_dirty = true;
            self.enq_resume = None;
        }
    }

    pub fn set_underground_map_mode(&mut self, active: bool) {
        if self.underground_map_mode != active {
            self.underground_map_mode = active;
            self.quality_dirty = true;
            self.enq_resume = None;
            self.col_bounds.clear();
            self.col_clip_mask.clear();
            self.sky_col_bounds.clear();
            self.pending.clear();
            {
                let (lock, _) = &*self.job_queue;
                lock.lock().jobs.clear();
            }
            while self.res_rx.try_recv().is_ok() {}
        }
    }

    /// Minecraft tarzı `16 m` ana chunk cinsinden görüş mesafesini (`4..=256`) sürekli olarak ayarlar.
    pub fn set_render_chunks(&mut self, chunks_16m: u16) {
        let c = chunks_16m.clamp(4, 256);
        let (q, max_lod, preset): (u8, u8, [i32; LOD_COUNT]) = match c {
            0..=4 => (0, 3, [2, 2, 1, 1, 1, 1, 1, 1]),
            5..=8 => (0, 4, [2, 2, 1, 2, 2, 1, 1, 1]),
            _ => {
                let t = ((c - 4) as f32 / 252.0).sqrt();
                let max_l = match c {
                    9..=16 => 4u8,
                    17..=40 => 5u8,
                    41..=96 => 6u8,
                    _ => (LOD_COUNT - 1) as u8,
                };
                let q = match c {
                    9..=32 => 0u8,
                    33..=96 => 1u8,
                    97..=192 => 2u8,
                    _ => 3u8,
                };
                let hi = lod_preset_radii(3);
                let mut r = [1i32; LOD_COUNT];
                for lod in 0..LOD_COUNT {
                    let lo = if lod <= 1 { 2.0f32 } else { 1.0f32 };
                    let v = (lo + (hi[lod] as f32 - lo) * t).round() as i32;
                    r[lod] = if lod <= max_l as usize {
                        v.clamp(1, hi[lod])
                    } else {
                        1
                    };
                }
                (q, max_l, r)
            }
        };
        if self.lod_quality != q || self.lod_radii != preset || self.max_active_lod != max_lod {
            self.lod_quality = q;
            self.lod_radii = preset;
            self.max_active_lod = max_lod;
            self.quality_dirty = true;
            self.enq_resume = None;
        }
    }

    pub fn lod_radii(&self) -> [i32; LOD_COUNT] {
        self.lod_radii
    }

    pub fn max_active_lod(&self) -> u8 {
        self.max_active_lod
    }

    /// Hata ayıklama hunisi için her LOD katmanının dünya-uzayı `(min_x, max_x, min_z, max_z)` sınırlarını döndürür.
    pub fn debug_lod_xz_bounds(&self, player_pos: Vec3) -> [(f32, f32, f32, f32); LOD_COUNT] {
        let shift_dir = self.smoothed_fwd_xz;
        let mut out = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); LOD_COUNT];
        for lod in 0..LOD_COUNT {
            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
            let (rx0_0, rx1_0) = lod_aligned_xz_range_r(lod, 0, self.lod_radii[lod]);
            let half_span_m = ((rx1_0 - rx0_0 + 1) as f32 * 0.5) * span;
            let forward_shift_m = half_span_m * self.forward_shift_ratio;
            let cx_pos = player_pos.x + shift_dir.x * forward_shift_m;
            let cz_pos = player_pos.z + shift_dir.z * forward_shift_m;
            let ccx = (cx_pos / span).floor() as i32;
            let ccz = (cz_pos / span).floor() as i32;
            let (rx0, rx1) = lod_aligned_xz_range_r(lod, ccx, self.lod_radii[lod]);
            let (rz0, rz1) = lod_aligned_xz_range_r(lod, ccz, self.lod_radii[lod]);
            out[lod] = (
                rx0 as f32 * span,
                (rx1 + 1) as f32 * span,
                rz0 as f32 * span,
                (rz1 + 1) as f32 * span,
            );
        }
        out
    }

    pub fn set_lod_radius(&mut self, lod: usize, radius: i32) {
        if lod >= LOD_COUNT {
            return;
        }
        let max_r = match lod {
            l if l >= 4 => 20,
            3 => 12,
            _ => 8,
        };
        let clamped = radius.clamp(1, max_r);
        if self.lod_radii[lod] != clamped {
            self.lod_radii[lod] = clamped;
            self.quality_dirty = true;
        }
    }

    pub fn set_forward_shift_ratio(&mut self, ratio: f32) {
        let r = ratio.clamp(0.0, 0.55);
        if (self.forward_shift_ratio - r).abs() > 1e-3 {
            self.forward_shift_ratio = r;
            self.quality_dirty = true;
        }
    }

    /// Kazılan/düzenlenen LOD 0 chunk'larını ve etkiledikleri kaba üst LOD (`1..LOD_COUNT`)
    /// ebeveynlerini RAM LRU önbelleğinden düşürür; böylece geri dönüşte eski oyulmamış mesh dönmez.
    pub fn invalidate_mesh_cache_for_lod0(&mut self, dirty_lod0: &[(i32, i32, i32)]) {
        if dirty_lod0.is_empty() {
            return;
        }
        for &(x, y, z) in dirty_lod0 {
            self.mesh_cache.remove(&(0u8, x, y, z));
            self.empty_cache.remove(&(0u8, x, y, z));
            for lod in 1..(LOD_COUNT as u8) {
                let ratio = (LOD_VOXEL_M[lod as usize] / LOD_VOXEL_M[0]).round().max(1.0) as i32;
                let px = x.div_euclid(ratio);
                let py = y.div_euclid(ratio);
                let pz = z.div_euclid(ratio);
                self.mesh_cache.remove(&(lod, px, py, pz));
                self.empty_cache.remove(&(lod, px, py, pz));
                let rx = x.rem_euclid(ratio);
                let ry = y.rem_euclid(ratio);
                let rz = z.rem_euclid(ratio);
                if rx == 0 {
                    self.mesh_cache.remove(&(lod, px - 1, py, pz));
                } else if rx == ratio - 1 {
                    self.mesh_cache.remove(&(lod, px + 1, py, pz));
                }
                if ry == 0 {
                    self.mesh_cache.remove(&(lod, px, py - 1, pz));
                } else if ry == ratio - 1 {
                    self.mesh_cache.remove(&(lod, px, py + 1, pz));
                }
                if rz == 0 {
                    self.mesh_cache.remove(&(lod, px, py, pz - 1));
                } else if rz == ratio - 1 {
                    self.mesh_cache.remove(&(lod, px, py, pz + 1));
                }
            }
        }
    }

    /// Güncel (kazılmış/düzenlenmiş) bir yakın chunk mesh'ini RAM LRU önbelleğine senkronize eder.
    pub fn update_mesh_cache(
        &mut self,
        key: ChunkKey,
        origin: [f32; 3],
        voxel_m: f32,
        mesh: GreedyChunkMesh,
    ) {
        // LOD 0 asla önbelleğe alınmaz (geri yüklemede `padded_lod0` olmazdı); yalnız LOD 1..=3.
        if key.0 == 0 || (key.0 as usize) + 1 >= LOD_COUNT {
            return;
        }
        if mesh.is_empty() {
            self.mesh_cache.remove(&key);
        } else {
            self.mesh_cache
                .insert(key, (self.update_tick, origin, voxel_m, Arc::new(mesh)));
        }
    }

    /// RAM LRU mesh önbelleğini tamamen temizler (ör. dünya kaydı / delta içe aktarımında).
    pub fn is_loaded(&self, key: ChunkKey) -> bool {
        self.loaded.contains(&key)
    }

    pub fn clear_mesh_cache(&mut self) {
        self.mesh_cache.clear();
    }

    pub fn update(
        &mut self,
        player_pos: Vec3,
        cam_forward: Vec3,
        zoom_focus: Option<Vec3>,
        max_drain_per_frame: usize,
    ) -> StreamTick {
        self.update_with_cover(player_pos, cam_forward, zoom_focus, max_drain_per_frame, false)
    }

    pub fn update_with_cover(
        &mut self,
        player_pos: Vec3,
        cam_forward: Vec3,
        zoom_focus: Option<Vec3>,
        max_drain_per_frame: usize,
        overhead_cover: bool,
    ) -> StreamTick {
        self.update_with_zoom_foci(
            player_pos,
            cam_forward,
            zoom_focus.as_slice(),
            max_drain_per_frame,
            overhead_cover,
        )
    }

    pub fn update_with_zoom_foci(
        &mut self,
        player_pos: Vec3,
        cam_forward: Vec3,
        zoom_foci: &[Vec3],
        max_drain_per_frame: usize,
        overhead_cover: bool,
    ) -> StreamTick {
        self.update_tick = self.update_tick.wrapping_add(1);
        let quality = if player_pos.y > 1500.0 {
            self.lod_quality.max(2)
        } else {
            self.lod_quality
        };
        let radii_cur = if quality != self.lod_quality {
            lod_preset_radii(quality)
        } else {
            self.lod_radii
        };
        let fwd_xz = Vec3::new(cam_forward.x, 0.0, cam_forward.z).normalize_or_zero();
        if fwd_xz.length_squared() > 0.01 {
            if !self.initialized {
                self.smoothed_fwd_xz = fwd_xz;
            } else {
                self.smoothed_fwd_xz = self.smoothed_fwd_xz.lerp(fwd_xz, 0.08).normalize_or_zero();
            }
        }
        let shift_dir = if self.smoothed_fwd_xz.length_squared() > 0.01 {
            self.smoothed_fwd_xz
        } else {
            fwd_xz
        };
        // Yüksekte uçarken ince LOD'ların boş gökyüzünde kalmasını önle: zemin yüksekliğine çıpala!
        // Oyuncu bir uçan adanın üstündeyse/yakınındaysa adayı zemin kabul et (LOD 0 aktif olsun).
        let terrain_y = sample_landscape_height_m(player_pos.x, player_pos.z, self.seed);
        let mut ground_y = terrain_y.max(LANDSCAPE_WATER_Y_M);
        if let Some((s_min, s_max)) = crate::sky_islands::sky_island_column_y_bounds(
            player_pos.x - 24.0,
            player_pos.z - 24.0,
            48.0,
            self.seed,
        ) {
            if player_pos.y >= s_min - 12.0 && player_pos.y <= s_max + 28.0 {
                if let Some(sky) =
                    crate::sky_islands::sample_sky_island_at(player_pos.x, player_pos.z, self.seed)
                {
                    if sky.has_solid {
                        ground_y = ground_y.max(sky.top_y);
                    } else {
                        ground_y = ground_y.max(s_max - 8.0);
                    }
                } else {
                    ground_y = ground_y.max(s_max - 8.0);
                }
            }
        }
        let agl = (player_pos.y - ground_y).max(0.0);
        let min_active_lod: u8 = match self.last_min_lod {
            0 => {
                if agl > 135.0 {
                    2
                } else if agl > 55.0 {
                    1
                } else {
                    0
                }
            }
            1 => {
                if agl > 135.0 {
                    2
                } else if agl < 42.0 {
                    0
                } else {
                    1
                }
            }
            _ => {
                if agl < 42.0 {
                    0
                } else if agl < 110.0 {
                    1
                } else {
                    2
                }
            }
        };
        let min_active_lod = if self.underground_map_mode {
            4
        } else {
            min_active_lod.min(self.max_active_lod)
        };
        let min_lod_changed = min_active_lod != self.last_min_lod;
        let anchor_y = player_pos.y.min(ground_y + 18.0).max(MIN_WORLD_Y_M);
        let mut centers = [(0i32, 0i32, 0i32); LOD_COUNT];
        for lod in 0..LOD_COUNT {
            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
            let min_cy = (MIN_WORLD_Y_M / span).floor() as i32;
            // Bakış yönüne hafif öne kaydırma (ayarlardan değiştirilebilir)
            let forward_shift_m = if !self.underground_map_mode && lod < LOD_COUNT {
                let (rx0, rx1) = lod_aligned_xz_range_r(lod, 0, radii_cur[lod]);
                let half_span_m = ((rx1 - rx0 + 1) as f32 * 0.5) * span;
                half_span_m * self.forward_shift_ratio
            } else {
                0.0
            };
            let cx_pos = player_pos.x + shift_dir.x * forward_shift_m;
            let cz_pos = player_pos.z + shift_dir.z * forward_shift_m;
            centers[lod] = (
                (cx_pos / span).floor() as i32,
                ((anchor_y / span).floor() as i32).max(min_cy),
                (cz_pos / span).floor() as i32,
            );
        }

        let zoom_entries: Vec<([(i32, i32, i32); 6], std::ops::RangeInclusive<usize>)> = zoom_foci
            .iter()
            .take(5)
            .copied()
            .map(|zp| {
                let zg = sample_landscape_height_m(zp.x, zp.z, self.seed).max(LANDSCAPE_WATER_Y_M);
                let z_anc_y = zp.y.min(zg + 12.0).max(zg - 4.0).max(MIN_WORLD_Y_M);
                let zc = std::array::from_fn(|lod| {
                    let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
                    let min_cy = (MIN_WORLD_Y_M / span).floor() as i32;
                    (
                        (zp.x / span).floor() as i32,
                        ((z_anc_y / span).floor() as i32).max(min_cy),
                        (zp.z / span).floor() as i32,
                    )
                });
                let zrange = zoom_lod_range(zp.distance(player_pos));
                (zc, zrange)
            })
            .collect();
        let zoom_centers_vec: Vec<[(i32, i32, i32); 6]> =
            zoom_entries.iter().map(|(c, _)| *c).collect();

        let player_underground = overhead_cover || player_pos.y < terrain_y - 3.0;
        let player_below_ground = (terrain_y - player_pos.y) > 8.0;
        let underground_changed = player_underground != self.last_player_underground
            || player_below_ground != self.last_player_below_ground;
        let surf_cy_lod0 = ((ground_y / (GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[0])).ceil() as i32) + 2;
        let in_box = |col_bounds_map: &HashMap<(u8, i32, i32), (i32, i32)>,
                      sky_bounds_map: &HashMap<(u8, i32, i32), (i32, i32)>,
                      key: ChunkKey,
                      center: (i32, i32, i32),
                      q_use: u8|
         -> bool {
            let (lod, cx, cy, cz) = key;
            let (ccx, ccy, ccz) = center;
            let r_use = {
                let base_r = if q_use == quality {
                    radii_cur[lod as usize]
                } else {
                    lod_preset_radii(q_use)[lod as usize]
                };
                if self.underground_map_mode {
                    match lod {
                        4 => 12,
                        5 => 18,
                        _ => 1,
                    }
                } else if player_underground && lod <= 3 {
                    base_r.min(2)
                } else {
                    base_r
                }
            };
            let (x_min, x_max) = lod_aligned_xz_range_r(lod as usize, ccx, r_use);
            let (z_min, z_max) = lod_aligned_xz_range_r(lod as usize, ccz, r_use);
            if lod >= 3 {
                if !lod_in_aligned_circle_r(lod as usize, cx, cz, ccx, ccz, r_use, 1) {
                    return false;
                }
            } else {
                let pad = match lod {
                    0 => 4,
                    _ => 2,
                };
                if cx < x_min - pad || cx > x_max + pad || cz < z_min - pad || cz > z_max + pad {
                    return false;
                }
            }
            // Dik dağ yamacı / derin vadi chunk'ları sütunun gerçek yüzey bandı (`col_bounds`)
            // veya uçan ada bandı (`sky_col_bounds`) içindeyse erken boşaltılmaz!
            if let Some(&(cmin, cmax)) = col_bounds_map.get(&(lod, cx, cz)) {
                if cy >= cmin - 1 && cy <= cmax + 1 {
                    return true;
                }
            }
            if let Some(&(smin, smax)) = sky_bounds_map.get(&(lod, cx, cz)) {
                if cy >= smin - 1 && cy <= smax + 1 {
                    return true;
                }
            }
            let (cy_min, mut cy_max) = lod_cy_range(lod as usize, ccy);
            if lod == 0 && (cx - ccx).abs() <= 2 && (cz - ccz).abs() <= 2 {
                cy_max = cy_max.max(surf_cy_lod0);
            }
            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod as usize];
            let min_cy = (MIN_WORLD_Y_M / span).floor() as i32;
            cy >= (cy_min - 1).max(min_cy) && cy <= cy_max + 1
        };

        let eff_max_active_lod = if self.underground_map_mode {
            5
        } else {
            self.max_active_lod
        };
        let in_keep_range =
            |col_bounds_map: &HashMap<(u8, i32, i32), (i32, i32)>,
             sky_bounds_map: &HashMap<(u8, i32, i32), (i32, i32)>,
             key: ChunkKey|
             -> bool {
                let (lod, cx, cy, cz) = key;
                if lod <= 3 {
                    let in_sky = sky_bounds_map
                        .get(&(lod, cx, cz))
                        .is_some_and(|&(smin, smax)| cy >= smin - 1 && cy <= smax + 1);
                    if !in_sky {
                        if let Some(&(cmin, cmax)) = col_bounds_map.get(&(lod, cx, cz)) {
                            if cy < cmin - 2 || cy > cmax + 2 {
                                return false;
                            }
                        }
                    }
                }
                if lod >= min_active_lod
                    && lod <= eff_max_active_lod
                    && in_box(
                        col_bounds_map,
                        sky_bounds_map,
                        key,
                        centers[lod as usize],
                        quality,
                    )
                {
                    return true;
                }
                if lod < 6 {
                    if zoom_entries.iter().any(|(zc, zrange)| {
                        zrange.contains(&(lod as usize))
                            && in_box(
                                col_bounds_map,
                                sky_bounds_map,
                                key,
                                zc[lod as usize],
                                quality.min(0),
                            )
                    }) {
                        return true;
                    }
                }
                false
            };

        let mut evicted = Vec::new();
        let mut cached_hidden_changed = false;
        let quality_changed =
            !self.initialized || self.quality_dirty || quality != self.last_effective_quality;
        let zoom_changed = zoom_centers_vec != self.last_zoom_centers;
        let edited_dirty = self.edited_dirty;
        let coarse_center_changed = (2..LOD_COUNT).any(|l| centers[l] != self.last_centers[l]);
        let centers_changed = quality_changed
            || min_lod_changed
            || underground_changed
            || centers != self.last_centers
            || zoom_changed
            || edited_dirty;
        let turned = fwd_xz.dot(self.last_fwd_xz) < 0.90;
        let mut added = Vec::with_capacity(max_drain_per_frame);
        const MAX_DRAIN_BYTES_PER_FRAME: usize = 2 * 1024 * 1024;
        // Akış hızı adaptif boost: LOD 0 küpleri 2 m boyutunda; doğuş/ışınlanma çevresinde
        // binlerce LOD 0 beklerken sabit 12/kare bütçe ~10 s kaba yüzey demekti. Kuyruk
        // doluyken bütçe geçici olarak katlanır (kuyruk boşalınca kendiliğinden iner).
        let l0_pending = self.pending.iter().filter(|k| k.0 == 0).count();
        let total_pending = self.pending.len();
        let eff_backlog = l0_pending.max(total_pending / 2);
        let boost = if self.initialized {
            drain_boost(eff_backlog).min(6)
        } else {
            drain_boost(eff_backlog)
        };
        let eff_drain = max_drain_per_frame.saturating_mul(boost as usize);
        let eff_drain_bytes = if self.initialized {
            MAX_DRAIN_BYTES_PER_FRAME
                .saturating_mul(boost as usize)
                .min(6 * 1024 * 1024)
        } else {
            MAX_DRAIN_BYTES_PER_FRAME
                .saturating_mul(boost as usize)
                .min(32 * 1024 * 1024)
        };
        let mut drained_non_empty = 0usize;
        let mut drained_bytes = 0usize;
        let t_stream_total = std::time::Instant::now();
        let mut evict_ms = 0.0f32;
        let mut enqueue_ms = 0.0f32;
        let mut cache_ms = 0.0f32;
        let mut reprioritize_ms = 0.0f32;
        let hidden_ms: f32;

        let mut enq_budget_hit = false;
        let mut next_enq_resume: Option<(usize, i32)> = None;
        let prev_enq_resume = self.enq_resume;
        // Merkez, LOD kalitesi, Z zoom odağı veya bakış yönü (~30°) değiştiyse arkada kalanları boşalt ve önündekileri kuyruğa al!
        // Önemli: sütun yükseklik örneklemesi (sample_landscape_height_m) mutex KILIDINI ALMADAN önce yapılır!
        if centers_changed || (turned && (self.update_tick & 1) == 0 && !self.pending.is_empty()) {
            self.last_fwd_xz = fwd_xz;
            let mut candidate_jobs: Vec<(ChunkKey, u8)> = Vec::new();

            if centers_changed {
                // 1. Menzil dışına çıkan chunk'ları (histerezis +1 ile) boşalt;
                //    2 km ada içindeki L3 iskeletini (`|cx|, |cz| <= 20`) VRAM'de kalıcı tut (~12 MB)!
                let t_ev = std::time::Instant::now();
                if centers_changed {
                    let is_island = crate::terrain_noise::active_world_gen_config().is_island_mode();
                    let to_evict: Vec<ChunkKey> = self
                        .loaded
                        .iter()
                        .copied()
                        .filter(|&k| {
                            let pin_l3 = is_island
                                && k.0 == 4
                                && k.1.abs() <= ISLAND_L3_PIN_HALF
                                && k.3.abs() <= ISLAND_L3_PIN_HALF;
                            !pin_l3
                                && !in_keep_range(&self.col_bounds, &self.sky_col_bounds, k)
                        })
                        .collect();
                    for key in to_evict {
                        self.loaded.remove(&key);
                        self.true_covered_parents.remove(&key);
                        let hidden_mut = Arc::make_mut(&mut self.cached_hidden);
                        if hidden_mut.remove(&key) {
                            cached_hidden_changed = true;
                        }
                        let mut cur = key;
                        while let Some(p) = parent_key(cur) {
                            self.true_covered_parents.remove(&p);
                            if hidden_mut.remove(&p) {
                                cached_hidden_changed = true;
                            }
                            cur = p;
                        }
                        self.hidden_dirty = true;
                        evicted.push(key);
                    }

                    let col_bounds_ro = &self.col_bounds;
                    let sky_bounds_ro = &self.sky_col_bounds;
                    self.pending.retain(|&k| in_keep_range(col_bounds_ro, sky_bounds_ro, k));
                }
                evict_ms = t_ev.elapsed().as_secs_f32() * 1000.0;

                // 2. Yeni işleri ve LOD 0..9 sütun yükseklik sınırlarını mutex dışında hesapla.
                // Önce tüm sütun sınırları (col_bounds) doldurulur ki make_stream_job içinde all_lod0_children_loaded doğru çalışsın!
                let seed = self.seed;
                let col_bounds = &mut self.col_bounds;
                let col_clip_mask = &mut self.col_clip_mask;
                let sky_col_bounds = &mut self.sky_col_bounds;
                if min_lod_changed || quality_changed {
                    col_bounds.retain(|&(l, _, _), _| l >= min_active_lod && l <= eff_max_active_lod);
                    col_clip_mask.retain(|&(l, _, _), _| l >= min_active_lod && l <= eff_max_active_lod);
                    sky_col_bounds.retain(|&(l, _, _), _| l >= min_active_lod && l <= eff_max_active_lod);
                }
                let loaded = &mut self.loaded;
                let pending = &mut self.pending;
                let empty_cache = &mut self.empty_cache;
                let mut empty_restored = false;
                let edited_col_bounds = &self.edited_col_bounds;
                let last_centers_ro = self.last_centers;
                let enq_budget_ms = if cfg!(test) {
                    f32::MAX
                } else if self.underground_map_mode || quality_changed || min_lod_changed {
                    16.0f32
                } else if self.initialized {
                    2.0f32
                } else {
                    f32::MAX
                };
                let mut enq_lod_done = [true; LOD_COUNT];
                let mut enqueue_box = |lod: usize,
                                       center: (i32, i32, i32),
                                       q_use: u8,
                                       clear_lod: bool,
                                       resume_cz: Option<i32>,
                                       enq_budget_hit: &mut bool,
                                       enq_lod_done: &mut [bool; LOD_COUNT],
                                       next_enq_resume: &mut Option<(usize, i32)>| {
                    if *enq_budget_hit && lod >= 3 {
                        enq_lod_done[lod] = false;
                        return;
                    }
                    let (ccx, ccy, ccz) = center;
                    let r_use = {
                        let base_r = if q_use == quality {
                            radii_cur[lod]
                        } else {
                            lod_preset_radii(q_use)[lod]
                        };
                        if player_underground && lod <= 3 {
                            base_r.min(2)
                        } else {
                            base_r
                        }
                    };
                    let (x_min, x_max) = lod_aligned_xz_range_r(lod, ccx, r_use);
                    let (z_min, z_max) = lod_aligned_xz_range_r(lod, ccz, r_use);
                    let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
                    let cz_start = resume_cz.map_or(z_min, |rcz| rcz.max(z_min));
                    if clear_lod && resume_cz.is_none() {
                        // Artımlı: `in_box` histerezis padding'i ile eşleşen aktif sütunlar korunur.
                        let in_keep_xz = |bx: i32, bz: i32| {
                            if lod >= 3 {
                                lod_in_aligned_circle_r(lod, bx, bz, ccx, ccz, r_use, 1)
                            } else {
                                let pad = if lod == 0 { 4 } else { 2 };
                                bx >= x_min - pad
                                    && bx <= x_max + pad
                                    && bz >= z_min - pad
                                    && bz <= z_max + pad
                            }
                        };
                        col_bounds.retain(|&(l, bx, bz), _| l != lod as u8 || in_keep_xz(bx, bz));
                        col_clip_mask.retain(|&(l, bx, bz), _| l != lod as u8 || in_keep_xz(bx, bz));
                        sky_col_bounds.retain(|&(l, bx, bz), _| l != lod as u8 || in_keep_xz(bx, bz));
                    }
                    let full_recompute = quality_changed
                        || min_lod_changed
                        || underground_changed
                        || edited_dirty
                        || (lod <= 3 && ccy != last_centers_ro[lod].1);

                    'cz_loop: for cz in cz_start..=z_max {
                        let wz0 = cz as f32 * span;
                        for cx in x_min..=x_max {
                            if lod >= 3 && !lod_in_aligned_circle_r(lod, cx, cz, ccx, ccz, r_use, 0) {
                                continue;
                            }
                            let wx0 = cx as f32 * span;
                            if clear_lod && !full_recompute {
                                // Sütun sınırı zaten var ve tüm chunk'ları (zemin + varsa ada) yüklü/bekliyorsa yeniden örnekleme yok.
                                if let Some(&(bmin, bmax)) = col_bounds.get(&(lod as u8, cx, cz)) {
                                    let ground_ok = (bmin..=bmax).all(|cy| {
                                        let k = (lod as u8, cx, cy, cz);
                                        loaded.contains(&k) || pending.contains(&k)
                                    });
                                    let sky_ok = if let Some(&(smin, smax)) =
                                        sky_col_bounds.get(&(lod as u8, cx, cz))
                                    {
                                        (smin..=smax).all(|cy| {
                                            let k = (lod as u8, cx, cy, cz);
                                            loaded.contains(&k) || pending.contains(&k)
                                        })
                                    } else {
                                        crate::sky_islands::sky_island_column_y_bounds(
                                            wx0, wz0, span, seed,
                                        )
                                        .is_none()
                                    };
                                    if ground_ok && sky_ok {
                                        continue;
                                    }
                                }
                            }
                            let (mut col_cy_min, mut col_cy_max, col_surf_min_h, _col_surf_max_h, clip_mask) = {
                                let (col_min_h, col_max_h) = if lod < 2 || lod >= 4 {
                                    let mut mn = f32::MAX;
                                    let mut mx = LANDSCAPE_WATER_Y_M;
                                    for &(ox, oz) in &[
                                        (0.0f32, 0.0f32),
                                        (1.0, 0.0),
                                        (0.0, 1.0),
                                        (1.0, 1.0),
                                        (0.5, 0.5),
                                    ] {
                                        let h = sample_landscape_height_m(
                                            wx0 + ox * span,
                                            wz0 + oz * span,
                                            seed,
                                        );
                                        if h < mn {
                                            mn = h;
                                        }
                                        if h > mx {
                                            mx = h;
                                        }
                                    }
                                    (mn, mx)
                                } else {
                                    // LOD 2..3: orta kademe vadi çöküntülerini kaçırmamak için 3×3 örnekleme
                                    let mut mn = f32::MAX;
                                    let mut mx = LANDSCAPE_WATER_Y_M;
                                    for &oz in &[0.0f32, 0.5, 1.0] {
                                        for &ox in &[0.0f32, 0.5, 1.0] {
                                            let h = sample_landscape_height_m(
                                                wx0 + ox * span,
                                                wz0 + oz * span,
                                                seed,
                                            );
                                            if h < mn {
                                                mn = h;
                                            }
                                            if h > mx {
                                                mx = h;
                                            }
                                        }
                                    }
                                    (mn, mx)
                                };

                                let vox_m = LOD_VOXEL_M[lod];
                                let min_world_cy = (MIN_WORLD_Y_M / span).floor() as i32;
                                let max_world_cy = (4096.0 / span).ceil() as i32;
                                let player_cy = (player_pos.y / span).floor() as i32;
                                let has_cave_mouth = lod <= 3
                                    && [
                                        (0.5f32, 0.5f32),
                                        (0.15, 0.15),
                                        (0.85, 0.15),
                                        (0.15, 0.85),
                                        (0.85, 0.85),
                                    ]
                                    .iter()
                                    .any(|&(ox, oz)| {
                                        crate::caves::column_is_cave_entrance(
                                            wx0 + span * ox,
                                            wz0 + span * oz,
                                            col_max_h,
                                            LANDSCAPE_WATER_Y_M,
                                            seed,
                                        )
                                    });
                                let cave_mouth_depth = if has_cave_mouth { 28.0 } else { 0.0 };
                                let underground_map_mode = self.underground_map_mode;
                                // Yumuşak 3B dikey pencere: oyuncu kazarken veya mağaradayken
                                // `player_cy` ile birlikte kesintisiz kayar; ikili yeraltı/yüzey eşiği yok.
                                if underground_map_mode && (lod == 4 || lod == 5) {
                                    let top = (player_cy + 1).clamp(min_world_cy, max_world_cy);
                                    let bot = (player_cy - 1).clamp(min_world_cy, top);
                                    (bot, top, col_min_h, col_max_h, 3u8)
                                } else if lod == 0 {
                                    let surf_top = (((col_max_h + 1.0) / span).floor() as i32)
                                        .clamp(min_world_cy, max_world_cy);
                                    let top = if player_below_ground {
                                        surf_top.min(player_cy + 6).clamp(min_world_cy, max_world_cy)
                                    } else {
                                        surf_top
                                    };
                                    let surf_bot = (((col_min_h - 4.0 - cave_mouth_depth) / span).floor() as i32)
                                        .clamp(min_world_cy, top);
                                    let bot = surf_bot.min(player_cy - 6).clamp(min_world_cy, top);
                                    let mut mask = 0u8;
                                    if (player_below_ground || has_cave_mouth) && bot > min_world_cy {
                                        mask |= 1;
                                    }
                                    if player_below_ground && top < surf_top {
                                        mask |= 2;
                                    }
                                    (bot, top, col_min_h, col_max_h, mask)
                                } else if lod == 1 {
                                    let surf_top = (((col_max_h + 1.5) / span).floor() as i32)
                                        .clamp(min_world_cy, max_world_cy);
                                    let top = if player_below_ground {
                                        surf_top.min(player_cy + 8).clamp(min_world_cy, max_world_cy)
                                    } else {
                                        surf_top
                                    };
                                    let surf_bot = (((col_min_h - 4.5 - cave_mouth_depth) / span).floor() as i32)
                                        .clamp(min_world_cy, top);
                                    let bot = surf_bot.min(player_cy - 6).clamp(min_world_cy, top);
                                    let mut mask = 0u8;
                                    if (player_below_ground || has_cave_mouth) && bot > min_world_cy {
                                        mask |= 1;
                                    }
                                    if player_below_ground && top < surf_top {
                                        mask |= 2;
                                    }
                                    (bot, top, col_min_h, col_max_h, mask)
                                } else if lod == 2 {
                                    let surf_top = (((col_max_h + 2.5) / span).floor() as i32)
                                        .clamp(min_world_cy, max_world_cy);
                                    let top = if player_below_ground {
                                        surf_top.min(player_cy + 6).clamp(min_world_cy, max_world_cy)
                                    } else {
                                        surf_top
                                    };
                                    let surf_bot = (((col_min_h - 6.0 - cave_mouth_depth) / span).floor() as i32)
                                        .clamp(min_world_cy, top);
                                    let bot = surf_bot.min(player_cy - 3).clamp(min_world_cy, top);
                                    let mut mask = 0u8;
                                    if (player_below_ground || has_cave_mouth) && bot > min_world_cy {
                                        mask |= 1;
                                    }
                                    if player_below_ground && top < surf_top {
                                        mask |= 2;
                                    }
                                    (bot, top, col_min_h, col_max_h, mask)
                                } else if lod == 3 {
                                    let surf_top = (((col_max_h + 4.0) / span).floor() as i32)
                                        .clamp(min_world_cy, max_world_cy);
                                    let top = if player_below_ground {
                                        surf_top.min(player_cy + 5).clamp(min_world_cy, max_world_cy)
                                    } else {
                                        surf_top
                                    };
                                    let surf_bot = (((col_min_h - 8.0 - cave_mouth_depth) / span).floor() as i32)
                                        .clamp(min_world_cy, top);
                                    let bot = surf_bot.min(player_cy - 2).clamp(min_world_cy, top);
                                    let mut mask = 0u8;
                                    if (player_below_ground || has_cave_mouth) && bot > min_world_cy {
                                        mask |= 1;
                                    }
                                    if player_below_ground && top < surf_top {
                                        mask |= 2;
                                    }
                                    (bot, top, col_min_h, col_max_h, mask)
                                } else {
                                    let top = (((col_max_h + (vox_m * 8.0).max(8.0)) / span).floor()
                                        as i32)
                                        .clamp(min_world_cy, max_world_cy);
                                    let m = (vox_m * 12.0).max(12.0);
                                    let bot = (((col_min_h - m) / span).floor() as i32)
                                        .clamp(min_world_cy, top);
                                    (bot, top, col_min_h, col_max_h, 0u8)
                                }
                            };
                            // Arazi yüzey bandının üstünde/altında kalan inşa edilmiş/oyulmuş
                            // chunk'ları da bu sütunun aktif dikey aralığına dahil et.
                            if let Some(&(e_min, e_max)) = edited_col_bounds.get(&(lod as u8, cx, cz)) {
                                col_cy_min = col_cy_min.min(e_min);
                                col_cy_max = col_cy_max.max(e_max);
                            }
                            let vox_m_sky = LOD_VOXEL_M[lod];
                            let sky_y_bounds = if self.underground_map_mode {
                                None
                            } else {
                                crate::sky_islands::sky_island_column_y_bounds(
                                    wx0 - vox_m_sky,
                                    wz0 - vox_m_sky,
                                    span + vox_m_sky * 2.0,
                                    seed,
                                )
                            };
                            col_bounds.insert((lod as u8, cx, cz), (col_cy_min, col_cy_max));
                            if clip_mask != 0 {
                                col_clip_mask.insert((lod as u8, cx, cz), clip_mask);
                            } else {
                                col_clip_mask.remove(&(lod as u8, cx, cz));
                            }

                            for cy in col_cy_min..=col_cy_max {
                                let key = (lod as u8, cx, cy, cz);
                                if !loaded.contains(&key) && !pending.contains(&key) {
                                    if empty_cache.contains(&key) {
                                        loaded.insert(key);
                                        empty_restored = true;
                                        continue;
                                    }
                                    let underground = if lod <= 3
                                        && ((cy + 1) as f32 * span) < col_surf_min_h - 4.0
                                    {
                                        1u8
                                    } else {
                                        0u8
                                    };
                                    if underground == 1
                                        && lod <= 2
                                        && crate::caves::chunk_has_no_caves_conservative(
                                            wx0,
                                            cy as f32 * span,
                                            wz0,
                                            span,
                                            LOD_VOXEL_M[lod],
                                            seed,
                                        )
                                    {
                                        if empty_cache.len() < MAX_EMPTY_CHUNK_CACHE {
                                            empty_cache.insert(key);
                                        }
                                        loaded.insert(key);
                                        empty_restored = true;
                                        continue;
                                    }
                                    pending.insert(key);
                                    candidate_jobs.push((key, underground));
                                }
                            }

                            if let Some((s_min, s_max)) = sky_y_bounds {
                                let sky_lod_allowed = match lod {
                                    0 => player_pos.y >= s_min - 48.0,
                                    1 => player_pos.y >= s_min - 96.0,
                                    2 => player_pos.y >= s_min - 180.0,
                                    _ => true,
                                };
                                if !sky_lod_allowed {
                                    continue;
                                }
                                let s_cy_min = ((s_min - vox_m_sky) / span).floor() as i32;
                                let s_cy_max = ((s_max + vox_m_sky) / span).floor() as i32;
                                sky_col_bounds.insert((lod as u8, cx, cz), (s_cy_min, s_cy_max));
                                for cy in s_cy_min..=s_cy_max {
                                    if cy >= col_cy_min && cy <= col_cy_max {
                                        continue;
                                    }
                                    let key = (lod as u8, cx, cy, cz);
                                    if !loaded.contains(&key) && !pending.contains(&key) {
                                        if empty_cache.contains(&key) {
                                            loaded.insert(key);
                                            empty_restored = true;
                                            continue;
                                        }
                                        pending.insert(key);
                                        candidate_jobs.push((key, 0u8));
                                    }
                                }
                            }
                        }
                        // Her kare en az 1 `cz` satırı tamamlandıktan sonra bütçe kontrolü yap:
                        // böylece `full_recompute` açıkken dahi sonsuz döngü (livelock) oluşmaz.
                        if clear_lod
                            && lod >= 3
                            && cz < z_max
                            && t_ev.elapsed().as_secs_f32() * 1000.0 - evict_ms > enq_budget_ms
                        {
                            *enq_budget_hit = true;
                            enq_lod_done[lod] = false;
                            *next_enq_resume = Some((lod, cz + 1));
                            break 'cz_loop;
                        }
                    }
                };

                let resume_lod = prev_enq_resume.map(|(rl, _)| rl);
                for lod in 0..LOD_COUNT {
                    if lod < min_active_lod as usize || lod > eff_max_active_lod as usize {
                        continue;
                    }
                    if let Some(rl) = resume_lod {
                        if lod < rl {
                            enq_lod_done[lod] = false;
                            continue;
                        }
                    }
                    if enq_budget_hit && lod >= 3 {
                        enq_lod_done[lod] = false;
                        continue;
                    }
                    let this_resume_cz = match prev_enq_resume {
                        Some((rl, rcz)) if rl == lod => Some(rcz),
                        _ => None,
                    };
                    if quality_changed
                        || min_lod_changed
                        || underground_changed
                        || centers[lod] != self.last_centers[lod]
                        || edited_dirty
                        || this_resume_cz.is_some()
                    {
                        enqueue_box(
                            lod,
                            centers[lod],
                            quality,
                            true,
                            this_resume_cz,
                            &mut enq_budget_hit,
                            &mut enq_lod_done,
                            &mut next_enq_resume,
                        );
                        if enq_budget_hit {
                            // Bütçe tam satır sonunda bittiyse bir sonraki LOD'a devam imleci koy.
                            if next_enq_resume.is_none() && lod + 1 < LOD_COUNT {
                                next_enq_resume = Some((lod + 1, i32::MIN));
                            }
                        }
                    }
                }
                for (zc, zrange) in &zoom_entries {
                    for lod in zrange.clone() {
                        if quality_changed
                            || !self.last_zoom_centers.iter().any(|p| p[lod] == zc[lod])
                        {
                            enqueue_box(
                                lod,
                                zc[lod],
                                quality.min(0),
                                false,
                                None,
                                &mut enq_budget_hit,
                                &mut enq_lod_done,
                                &mut next_enq_resume,
                            );
                        }
                    }
                }

                if empty_restored {
                    self.hidden_dirty = true;
                }
                self.initialized = true;
                if !enq_budget_hit {
                    self.enq_resume = None;
                    self.quality_dirty = false;
                    self.last_player_underground = player_underground;
                    self.last_player_below_ground = player_below_ground;
                    self.last_effective_quality = quality;
                    self.last_min_lod = min_active_lod;
                    self.last_zoom_centers = zoom_centers_vec;
                    self.edited_dirty = false;
                } else {
                    self.enq_resume = next_enq_resume;
                }
                for lod in 0..LOD_COUNT {
                    if enq_lod_done[lod] {
                        self.last_centers[lod] = centers[lod];
                    }
                }
            }

            let r0_use = self.lod_radii[0];
            let (x0_min, x0_max) = lod_aligned_xz_range_r(0, centers[0].0, r0_use);
            let (z0_min, z0_max) = lod_aligned_xz_range_r(0, centers[0].2, r0_use);
            let (cy0_min, cy0_max) = lod_cy_range(0, centers[0].1);
            let lod0_span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[0];
            let (lod0_cy_min, lod0_cy_max) = if !player_underground {
                let mut mn = i32::MAX;
                let mut mx = i32::MIN;
                for cz in z0_min..=z0_max {
                    for cx in x0_min..=x0_max {
                        if let Some(&(cmin, cmax)) = self.col_bounds.get(&(0, cx, cz)) {
                            mn = mn.min(cmin);
                            mx = mx.max(cmax);
                        }
                    }
                }
                if mn <= mx {
                    (mn, mx)
                } else {
                    (cy0_min, cy0_max)
                }
            } else {
                (cy0_min, cy0_max)
            };
            let lod0_bounds = if min_active_lod > 0 {
                // LOD 0 aktif değil (uçuş): `inside_lod0_fully` / `is_shield` kapalı kalsın.
                [
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                ]
            } else {
                [
                    x0_min as f32 * lod0_span,
                    (x0_max + 1) as f32 * lod0_span,
                    z0_min as f32 * lod0_span,
                    (z0_max + 1) as f32 * lod0_span,
                    lod0_cy_min as f32 * lod0_span,
                    (lod0_cy_max + 1) as f32 * lod0_span,
                ]
            };

            // Önbellekte (RAM LRU) zaten pişmiş halde duran yakın chunk'ları 0 ms'de anında geri yükle;
            // bunu işçi kuyruğuna eklemeden önce yap ki işçiler gereksiz yere aynı chunk'ı tekrar üretip
            // önbelleği ham (oyulmamış) araziyle ezmesin!
            let t_ca = std::time::Instant::now();
            if centers_changed && !self.mesh_cache.is_empty() {
                let cur_tick = self.update_tick;
                let mut cache_hits: Vec<ChunkKey> = self
                    .pending
                    .iter()
                    .copied()
                    .filter(|k| (1..=5).contains(&k.0) && self.mesh_cache.contains_key(k))
                    .collect();
                // Deterministik, oyuncuya yakın önce: bütçe dolunca kalanlar işçilere gider.
                cache_hits.sort_unstable_by_key(|k| {
                    let (c, _, _) = centers[k.0 as usize];
                    ((k.1 - c).abs() + (k.3 - centers[k.0 as usize].2).abs(), k.0)
                });
                for k in cache_hits {
                    if drained_non_empty >= eff_drain
                        || (drained_non_empty > 0 && drained_bytes >= eff_drain_bytes)
                    {
                        break;
                    }
                    if let Some((last_t, origin, voxel_m, mesh)) = self.mesh_cache.get_mut(&k) {
                        *last_t = cur_tick;
                        drained_non_empty += 1;
                        drained_bytes += mesh_bytes(mesh);
                        self.pending.remove(&k);
                        self.loaded.insert(k);
                        self.hidden_dirty = true;
                        added.push(StreamedChunkResult {
                            key: k,
                            origin: *origin,
                            voxel_m: *voxel_m,
                            mesh: (**mesh).clone(),
                            padded_lod0: None,
                        });
                    }
                }
            }

            cache_ms = t_ca.elapsed().as_secs_f32() * 1000.0;
            let t_rep = std::time::Instant::now();
            let new_jobs: Vec<StreamJob> = candidate_jobs
                .into_iter()
                .filter(|(key, _)| self.pending.contains(key))
                .map(|(key, underground)| {
                    make_stream_job(
                        self.seed,
                        key,
                        underground,
                        player_underground,
                        player_pos,
                        fwd_xz,
                        zoom_foci,
                        lod0_bounds,
                        &self.true_covered_parents,
                        Some(false),
                    )
                })
                .collect();

            // Dilimli enqueue devam ederken (`enq_budget_hit`) veya yalnızca ince LOD merkezleri (0/1)
            // küçük bir adım kaydığında tüm kuyruğu boşaltıp yeniden sıralama: sadece yeni aday işleri ekle.
            let need_full_reprioritize = !enq_budget_hit
                && (quality_changed
                    || min_lod_changed
                    || underground_changed
                    || zoom_changed
                    || turned
                    || coarse_center_changed
                    || (self.update_tick & 15) == 0);
            if !need_full_reprioritize {
                if !new_jobs.is_empty() {
                    let (lock, cvar) = &*self.job_queue;
                    let mut guard = lock.lock();
                    for j in new_jobs {
                        guard.jobs.push(j);
                    }
                    cvar.notify_all();
                }
            } else {
                // Bekleyen işlerin önceliklerini kilit DIŞINDA yeniden hesapla (worker thread'ler kilitlenmez).
                // Ridge sonucu yalnızca `ridge_moved` olduğunda sıfırlanır; zoom/dönüşte önbellekten korunur.
                let prev_jobs: Vec<StreamJob> = {
                    let (lock, _) = &*self.job_queue;
                    let mut guard = lock.lock();
                    guard.jobs.drain().collect()
                };
                let mut kept_vec: Vec<StreamJob> = prev_jobs
                    .into_iter()
                    .filter(|j| self.pending.contains(&j.key))
                    .map(|j| {
                        let cached_ridge = j.ridge_occluded;
                        make_stream_job(
                            self.seed,
                            j.key,
                            j.underground,
                            player_underground,
                            player_pos,
                            fwd_xz,
                            zoom_foci,
                            lod0_bounds,
                            &self.true_covered_parents,
                            cached_ridge,
                        )
                    })
                    .collect();
                kept_vec.extend(new_jobs);
                // Kamera yönü önceliği (forward horizon bias): yüksek hızda uçarken baktığın
                // ufuktaki orta/uzak LOD chunk'ları arkadakilerden önce doldur.
                if fwd_xz.length_squared() > 0.01 {
                    for j in &mut kept_vec {
                        if j.key.0 >= 2 && j.behind == 0 {
                            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[j.key.0 as usize];
                            let wx = (j.key.1 as f32 + 0.5) * span;
                            let wz = (j.key.3 as f32 + 0.5) * span;
                            let to_chunk = Vec3::new(wx - player_pos.x, 0.0, wz - player_pos.z)
                                .normalize_or_zero();
                            if to_chunk.dot(fwd_xz) > 0.30 {
                                j.dist_sq *= 0.45;
                            }
                        }
                    }
                }
                let fast_flight = agl > 55.0 && !player_underground && zoom_foci.is_empty();
                if fast_flight {
                    kept_vec.retain(|j| {
                        if j.behind != 0 && j.key.0 <= 2 {
                            self.pending.remove(&j.key);
                            false
                        } else {
                            true
                        }
                    });
                }
                let (lock, cvar) = &*self.job_queue;
                let mut guard = lock.lock();
                guard.jobs = BinaryHeap::from(kept_vec);
                cvar.notify_all();
            }
            reprioritize_ms = t_rep.elapsed().as_secs_f32() * 1000.0;
            enqueue_ms = t_ca.duration_since(t_stream_total).as_secs_f32() * 1000.0 - evict_ms;
        }

        // 3. Arka planda hazır olan chunk'ları topla (boş/menzil dışı eski sonuçlar bütçeyi yemez; 2 MiB/kare tavanı!)
        let mut total_popped = 0usize;
        while drained_non_empty < eff_drain
            && (drained_non_empty == 0 || drained_bytes < eff_drain_bytes)
            && total_popped < eff_drain * 8
        {
            match self.res_rx.try_recv() {
                Ok(res) => {
                    total_popped += 1;
                    let was_pending = self.pending.remove(&res.key);
                    if was_pending
                        && in_keep_range(&self.col_bounds, &self.sky_col_bounds, res.key)
                        && self.loaded.insert(res.key)
                    {
                        self.hidden_dirty = true;
                        {
                            let k = res.key;
                            if k.0 >= 1
                                && is_parent_covered_fast(
                                    &self.loaded,
                                    &self.true_covered_parents,
                                    &self.col_bounds,
                                    &self.sky_col_bounds,
                                    &self.col_clip_mask,
                                    k,
                                )
                            {
                                self.true_covered_parents.insert(k);
                                if Arc::make_mut(&mut self.cached_hidden).insert(k) {
                                    cached_hidden_changed = true;
                                }
                            } else {
                                let max_anc = if player_underground && k.0 <= 3 {
                                    3
                                } else {
                                    (LOD_COUNT - 1) as u8
                                };
                                if has_visible_ancestor(
                                    &self.loaded,
                                    &self.cached_hidden,
                                    &self.empty_cache,
                                    max_anc,
                                    k,
                                ) && Arc::make_mut(&mut self.cached_hidden).insert(k)
                                {
                                    cached_hidden_changed = true;
                                }
                            }
                            // Aşağıdan yukarıya O(1) (en fazla 8 çocuk/seviye) ata zinciri kontrolü:
                            let max_anc = if player_underground && k.0 <= 3 {
                                3
                            } else {
                                (LOD_COUNT - 1) as u8
                            };
                            let mut anc_opt = parent_key(k);
                            while let Some(p) = anc_opt {
                                if is_parent_covered_fast(
                                    &self.loaded,
                                    &self.true_covered_parents,
                                    &self.col_bounds,
                                    &self.sky_col_bounds,
                                    &self.col_clip_mask,
                                    p,
                                ) {
                                    let inserted = self.true_covered_parents.insert(p);
                                    if inserted {
                                        if self.loaded.contains(&p) {
                                            if Arc::make_mut(&mut self.cached_hidden).insert(p) {
                                                cached_hidden_changed = true;
                                            }
                                        }
                                        if !has_visible_ancestor(
                                            &self.loaded,
                                            &self.true_covered_parents,
                                            &self.empty_cache,
                                            max_anc,
                                            p,
                                        ) && unhide_uncovered_descendants(
                                            p,
                                            &self.loaded,
                                            &self.true_covered_parents,
                                            Arc::make_mut(&mut self.cached_hidden),
                                        ) {
                                            cached_hidden_changed = true;
                                        }
                                        self.hidden_dirty = true;
                                    }
                                    anc_opt = parent_key(p);
                                } else {
                                    break;
                                }
                            }
                        }
                        if res.mesh.is_empty() {
                            if !(res.key.0 == 0
                                && self.edited_lod0.contains(&(res.key.1, res.key.2, res.key.3)))
                            {
                                if self.empty_cache.len() >= MAX_EMPTY_CHUNK_CACHE {
                                    self.empty_cache.retain(|k| self.loaded.contains(k));
                                }
                                self.empty_cache.insert(res.key);
                            }
                        } else {
                            drained_non_empty += 1;
                            drained_bytes += mesh_bytes(&res.mesh);
                            // Yakın ve orta (LOD 1..=5) boş olmayan pişmiş mesh'i RAM LRU önbelleğine kaydet
                            if (1..=5).contains(&res.key.0) {
                                self.mesh_cache.insert(
                                    res.key,
                                    (
                                        self.update_tick,
                                        res.origin,
                                        res.voxel_m,
                                        Arc::new(res.mesh.clone()),
                                    ),
                                );
                                if self.mesh_cache.len() > MAX_RAM_MESH_CACHE {
                                    let mut ages: Vec<(ChunkKey, u32)> = self
                                        .mesh_cache
                                        .iter()
                                        .map(|(&ck, &(t, _, _, _))| (ck, t))
                                        .collect();
                                    ages.sort_unstable_by_key(|&(_, t)| t);
                                    let drop_n = (self.mesh_cache.len() - MAX_RAM_MESH_CACHE)
                                        .min(16)
                                        .max(1);
                                    for (old_k, _) in ages.into_iter().take(drop_n) {
                                        self.mesh_cache.remove(&old_k);
                                    }
                                }
                            }
                        }
                        added.push(res);
                    }
                }
                Err(_) => break,
            }
        }

        let t_hid = std::time::Instant::now();
        let need_full_recompute = self.hidden_dirty
            && (edited_dirty
                || self.pending.is_empty()
                || (self.update_tick & 63) == 0
                || cfg!(test));

        let out_covered_parents = if need_full_recompute {
            // Aşağıdan yukarıya (LOD 1 -> LOD 7) tek geçişli O(N) kapsama hesabı (0 özyineleme!):
            // Ara LOD'lar yüklü olmasa bile (ör. sadece LOD 0 yüklüyse) aday ebeveynleri yukarı taşır.
            let mut covered_all: HashSet<ChunkKey> =
                HashSet::with_capacity(self.true_covered_parents.len().max(64));
            let candidates = &mut self.recompute_candidates;
            for set in candidates.iter_mut() {
                set.clear();
            }
            let scratch = &mut self.recompute_scratch;
            scratch.clear();
            for &key in &self.loaded {
                if let Some(p) = parent_key(key) {
                    candidates[p.0 as usize].insert(p);
                }
                if key.0 >= 1 {
                    candidates[key.0 as usize].insert(key);
                }
            }
            // Yukarıdan aşağıya aday tohumlama: dik dağ zirvesi/yamacında bir LOD 3 hücresinin
            // içinde tamamen havada kalan LOD 2/LOD 1 alt-bloklarının yüklü çocuğu olmasa bile
            // candidates'a girip "boşluktan kapsanmış" sayılmasını sağlar (LOD 3 kilitlenmesini çözer!).
            for lod in (2..LOD_COUNT).rev() {
                scratch.clear();
                scratch.extend(candidates[lod].iter().copied());
                let child_lod = (lod - 1) as u8;
                for &(_, cx, cy, cz) in scratch.iter() {
                    for dz in 0..2 {
                        let chz = cz * 2 + dz;
                        for dx in 0..2 {
                            let chx = cx * 2 + dx;
                            if let Some(&(c_min, c_max)) =
                                self.col_bounds.get(&(child_lod, chx, chz))
                            {
                                for dy in 0..2 {
                                    let chy = cy * 2 + dy;
                                    if chy >= c_min && chy <= c_max {
                                        candidates[child_lod as usize]
                                            .insert((child_lod, chx, chy, chz));
                                    }
                                }
                            }
                            if let Some(&(s_min, s_max)) =
                                self.sky_col_bounds.get(&(child_lod, chx, chz))
                            {
                                for dy in 0..2 {
                                    let chy = cy * 2 + dy;
                                    if chy >= s_min && chy <= s_max {
                                        candidates[child_lod as usize]
                                            .insert((child_lod, chx, chy, chz));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for lod in 1..LOD_COUNT {
                scratch.clear();
                scratch.extend(candidates[lod].iter().copied());
                for &p in scratch.iter() {
                    if is_parent_covered_fast(
                        &self.loaded,
                        &covered_all,
                        &self.col_bounds,
                        &self.sky_col_bounds,
                        &self.col_clip_mask,
                        p,
                    ) {
                        covered_all.insert(p);
                        if let Some(gp) = parent_key(p) {
                            candidates[gp.0 as usize].insert(gp);
                        }
                    }
                }
            }
            let mut hidden_chunks: HashSet<ChunkKey> =
                HashSet::with_capacity(self.cached_hidden.len().max(64));
            for &k in &covered_all {
                if self.loaded.contains(&k) {
                    hidden_chunks.insert(k);
                }
            }
            self.true_covered_parents = covered_all;

            // Eksik kalan yarım çocuk gruplarını herhangi bir atası (LOD+1..7) hâlâ görünürken gizle (0 Z-fighting!)
            for &k in &self.loaded {
                if hidden_chunks.contains(&k) {
                    continue;
                }
                let max_anc = if player_underground && k.0 <= 3 {
                    3
                } else {
                    (LOD_COUNT - 1) as u8
                };
                if has_visible_ancestor(
                    &self.loaded,
                    &self.true_covered_parents,
                    &self.empty_cache,
                    max_anc,
                    k,
                ) {
                    hidden_chunks.insert(k);
                }
            }
            self.cached_hidden = Arc::new(hidden_chunks);
            self.hidden_dirty = false;
            Some(Arc::clone(&self.cached_hidden))
        } else if cached_hidden_changed {
            Some(Arc::clone(&self.cached_hidden))
        } else {
            None
        };
        hidden_ms = t_hid.elapsed().as_secs_f32() * 1000.0;

        let total_ms = t_stream_total.elapsed().as_secs_f32() * 1000.0;
        if total_ms > 12.0 && std::env::var_os("MIRUGENG_STATS_LOG").is_some() {
            eprintln!(
                "[STREAM-SLOW] total={total_ms:.2}ms evict={evict_ms:.2} enq={enqueue_ms:.2} cache={cache_ms:.2} reprio={reprioritize_ms:.2} hidden={hidden_ms:.2} evicted={} added={} pend={}",
                evicted.len(),
                added.len(),
                self.pending.len(),
            );
        }

        if (self.update_tick & 7) == 0 || self.update_tick <= 1 {
            let mut visible_loaded_count = 0usize;
            let mut unseen_loaded_count = 0usize;
            for &k in &self.loaded {
                if is_chunk_in_visible_cone(k, player_pos, fwd_xz) {
                    visible_loaded_count += 1;
                } else {
                    unseen_loaded_count += 1;
                }
            }
            let mut visible_pending_count = 0usize;
            let mut unseen_pending_count = 0usize;
            for &k in &self.pending {
                if is_chunk_in_visible_cone(k, player_pos, fwd_xz) {
                    visible_pending_count += 1;
                } else {
                    unseen_pending_count += 1;
                }
            }
            self.cached_vis_counts = (
                visible_loaded_count,
                unseen_loaded_count,
                visible_pending_count,
                unseen_pending_count,
            );
        }
        let (
            visible_loaded_count,
            unseen_loaded_count,
            visible_pending_count,
            unseen_pending_count,
        ) = self.cached_vis_counts;

        if std::env::var_os("MIRU_STREAM_STATS").is_some() && (self.update_tick % 30) == 0 {
            let qlen = {
                let (lock, _) = &*self.job_queue;
                lock.lock().jobs.len()
            };
            eprintln!(
                "[stream] t={} pend={} l0pend={} loaded={} queued={} drained={} ({} KiB) boost={}x",
                self.update_tick,
                self.pending.len(),
                l0_pending,
                self.loaded.len(),
                qlen,
                drained_non_empty,
                drained_bytes / 1024,
                boost
            );
        }
        StreamTick {
            added,
            evicted,
            covered_parents: out_covered_parents,
            loaded_count: self.loaded.len(),
            pending_count: self.pending.len(),
            visible_loaded_count,
            visible_pending_count,
            unseen_loaded_count,
            unseen_pending_count,
        }
    }
}

impl Drop for InfiniteChunkStreamer {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.job_queue;
            let mut guard = lock.lock();
            guard.shutdown = true;
            guard.jobs.clear();
            cvar.notify_all();
        }
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod cache_sync_tests {
    use super::*;

    #[test]
    fn test_invalidate_mesh_cache_for_lod0_clears_self_and_coarse_ancestors() {
        let mut streamer = InfiniteChunkStreamer::new(421_337, std::iter::empty());
        let mut padded = crate::greedy_mesher::PaddedChunk::new_empty();
        padded.set(2, 2, 2, crate::material::STONE);
        let dummy_mesh = greedy_mesh_chunk(&padded, 0.0, LOD_VOXEL_M[0]);
        // LOD 0 (4, 2, 4), LOD 1 (2, 1, 2) ve LOD 2 (1, 0, 1) önbelleğe ekle; alakasız (2, 9, 0, 9) korunmalı.
        streamer.update_mesh_cache((0, 4, 2, 4), [0.0; 3], LOD_VOXEL_M[0], dummy_mesh.clone());
        streamer.update_mesh_cache((1, 2, 1, 2), [0.0; 3], LOD_VOXEL_M[1], dummy_mesh.clone());
        streamer.update_mesh_cache((2, 1, 0, 1), [0.0; 3], LOD_VOXEL_M[2], dummy_mesh.clone());
        streamer.update_mesh_cache((2, 9, 0, 9), [0.0; 3], LOD_VOXEL_M[2], dummy_mesh);

        streamer.invalidate_mesh_cache_for_lod0(&[(4, 2, 4)]);

        assert!(!streamer.mesh_cache.contains_key(&(0, 4, 2, 4)));
        assert!(!streamer.mesh_cache.contains_key(&(1, 2, 1, 2)));
        assert!(!streamer.mesh_cache.contains_key(&(2, 1, 0, 1)));
        assert!(
            streamer.mesh_cache.contains_key(&(2, 9, 0, 9)),
            "Alakasiz chunk onbellekte korunmali"
        );
    }
}

