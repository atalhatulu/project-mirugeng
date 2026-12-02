//! Arka plan iş parçacıklı sonsuz streaming micro-voxel dünyası.
//!
//! - Aktif pencere: `WINDOW_GX x WINDOW_GY x WINDOW_GZ` brick (`96x20x96` = `76.8m x 16.0m x 76.8m`).
//! - Chunk boyutu: `8x8` brick (`6.4m x 6.4m`) tam dikey sütun.
//! - Toroidal (modüler sarımlı) üst ızgara + serbest listeli sabit kapasiteli VRAM brick havuzu.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use glam::Vec3;

use crate::{
    fbm2, hash2_f32, hash3_f32, material, smoothstep, value_noise2, BrickEdits, VoxelBrick,
    VoxelHit, BRICK_DIM, EMPTY_BRICK, VOXEL_SIZE_METERS,
};

pub const WINDOW_GX: u32 = 160;
pub const WINDOW_GY: u32 = 20;
pub const WINDOW_GZ: u32 = 160;
pub const CHUNK_BRICKS: i32 = 8; // 8x8 brick = 64x64 voksel = 6.4m x 6.4m
pub const WINDOW_CHUNKS_X: i32 = (WINDOW_GX as i32) / CHUNK_BRICKS; // 20
pub const WINDOW_CHUNKS_Z: i32 = (WINDOW_GZ as i32) / CHUNK_BRICKS; // 20

/// Önceden ayrılan GPU brick havuzu kapasitesi (360.000 brick * 512 B = ~175.8 MB VRAM).
pub const MAX_POOL_BRICKS: usize = 360_000;

/// Aktif pencereyi kameranın baktığı yatay yöne doğru ne kadar öne kaydıracağımız (metre).
/// Arkada ~36 m güvenlik tamponu kalır, önde ~92 m saf 10 cm micro-voxel alanı açılır.
const FRUSTUM_SHIFT_METERS: f32 = 28.0;

const WATER_LEVEL: i32 = 24; // 2.40 m
const TEMPLE_CX: i32 = 384; // 38.4 m
const TEMPLE_CZ: i32 = 384; // 38.4 m
const TEMPLE_PLAZA_Y: i32 = 36; // 3.60 m

/// Bir karede GPU'ya kısmi yüklenecek brick ve üst ızgara değişiklikleri.
#[derive(Default)]
pub struct StreamGpuDelta {
    /// `(brick_pool_idx)` -> `StreamingWorld::brick_slice_bytes` ile okunur.
    pub dirty_bricks: Vec<u32>,
    /// `(grid_flat_idx, new_grid_value)` -> `EMPTY_BRICK` veya yeni `brick_pool_idx`.
    pub dirty_grid_cells: Vec<(u32, u32)>,
}

impl StreamGpuDelta {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.dirty_bricks.is_empty() && self.dirty_grid_cells.is_empty()
    }
}

struct GeneratedChunk {
    cx: i32,
    cz: i32,
    /// `(world_bx, by, world_bz, brick)`
    bricks: Vec<(i32, i32, i32, VoxelBrick)>,
}

/// Toroidal aktif pencereli sonsuz micro-voxel dünyası.
pub struct StreamingWorld {
    /// Aktif pencerenin dünya brick başlangıcı (her zaman `CHUNK_BRICKS` katı).
    origin_bx: i32,
    origin_bz: i32,
    /// Toroidal üst ızgara (`WINDOW_GX * WINDOW_GY * WINDOW_GZ`).
    grid: Vec<u32>,
    /// Sabit kapasiteli brick havuzu (CPU kopyası; GPU SSBO ile birebir indeksli).
    bricks: Vec<VoxelBrick>,
    /// Boşaltılmış brick havuzu indeksleri.
    free_bricks: Vec<u32>,
    /// Yüklü chunk'lar: `(chunk_x, chunk_z)` -> o chunk'a ait `(grid_idx, brick_idx)` listesi.
    loaded_chunks: HashMap<(i32, i32), Vec<(u32, u32)>>,
    /// Arka planda üretimi süren chunk koordinatları.
    pending_chunks: HashSet<(i32, i32)>,
    /// İş parçacığı havuzu haberleşmesi.
    req_tx: Option<Sender<(i32, i32)>>,
    res_rx: Receiver<GeneratedChunk>,
    workers: Vec<JoinHandle<()>>,
}

impl StreamingWorld {
    /// Başlangıç konumunun (`center_x_m, center_z_m`) etrafındaki `12x12` chunk'ı paralel üretip
    /// hazır bir `StreamingWorld` döndürür.
    pub fn new(center_x_m: f32, center_z_m: f32) -> Self {
        let (origin_bx, origin_bz) = Self::origin_for_pos(center_x_m, center_z_m);
        let origin_cx = origin_bx.div_euclid(CHUNK_BRICKS);
        let origin_cz = origin_bz.div_euclid(CHUNK_BRICKS);

        // Başlangıçtaki tüm 12x12 chunk'ı CPU çekirdeklerinde paralel üret
        let mut initial_coords = Vec::with_capacity((WINDOW_CHUNKS_X * WINDOW_CHUNKS_Z) as usize);
        for cz in origin_cz..(origin_cz + WINDOW_CHUNKS_Z) {
            for cx in origin_cx..(origin_cx + WINDOW_CHUNKS_X) {
                initial_coords.push((cx, cz));
            }
        }

        let thread_count = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(initial_coords.len().max(1));
        let per_thread = initial_coords.len().div_ceil(thread_count);

        let generated: Vec<GeneratedChunk> = thread::scope(|s| {
            let mut handles = Vec::with_capacity(thread_count);
            for slice in initial_coords.chunks(per_thread) {
                handles.push(s.spawn(move || {
                    slice
                        .iter()
                        .map(|&(cx, cz)| generate_chunk(cx, cz))
                        .collect::<Vec<_>>()
                }));
            }
            handles
                .into_iter()
                .flat_map(|h| h.join().expect("Baslangic chunk uretimi panikledi"))
                .collect()
        });

        let mut grid = vec![EMPTY_BRICK; (WINDOW_GX * WINDOW_GY * WINDOW_GZ) as usize];
        let mut bricks = Vec::with_capacity(280_000);
        let mut loaded_chunks = HashMap::with_capacity(initial_coords.len());

        for chunk in generated {
            let mut entries = Vec::with_capacity(chunk.bricks.len());
            for (wbx, by, wbz, brick) in chunk.bricks {
                if bricks.len() >= MAX_POOL_BRICKS {
                    break;
                }
                let gidx = Self::wrap_grid_index(wbx, by, wbz);
                let bidx = bricks.len() as u32;
                bricks.push(brick);
                grid[gidx] = bidx;
                entries.push((gidx as u32, bidx));
            }
            loaded_chunks.insert((chunk.cx, chunk.cz), entries);
        }

        // Arka plan streaming worker havuzu (2-4 iş parçacığı)
        let (req_tx, req_rx) = mpsc::channel::<(i32, i32)>();
        let (res_tx, res_rx) = mpsc::channel::<GeneratedChunk>();
        let shared_rx = Arc::new(Mutex::new(req_rx));
        let worker_count = (thread_count / 2).clamp(2, 4);
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let rx = Arc::clone(&shared_rx);
            let tx = res_tx.clone();
            workers.push(thread::spawn(move || loop {
                let job = {
                    let guard = match rx.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    guard.recv()
                };
                match job {
                    Ok((cx, cz)) => {
                        let chunk = generate_chunk(cx, cz);
                        if tx.send(chunk).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }));
        }

        Self {
            origin_bx,
            origin_bz,
            grid,
            bricks,
            free_bricks: Vec::new(),
            loaded_chunks,
            pending_chunks: HashSet::new(),
            req_tx: Some(req_tx),
            res_rx,
            workers,
        }
    }

    #[inline]
    fn origin_for_pos(x_m: f32, z_m: f32) -> (i32, i32) {
        let bx = (x_m / (BRICK_DIM as f32 * VOXEL_SIZE_METERS)).floor() as i32;
        let bz = (z_m / (BRICK_DIM as f32 * VOXEL_SIZE_METERS)).floor() as i32;
        let cx = bx.div_euclid(CHUNK_BRICKS);
        let cz = bz.div_euclid(CHUNK_BRICKS);
        let ox = (cx - WINDOW_CHUNKS_X / 2) * CHUNK_BRICKS;
        let oz = (cz - WINDOW_CHUNKS_Z / 2) * CHUNK_BRICKS;
        (ox, oz)
    }

    #[inline]
    fn wrap_grid_index(wbx: i32, by: i32, wbz: i32) -> usize {
        let gx = WINDOW_GX as usize;
        let gy = WINDOW_GY as usize;
        let wx = wbx.rem_euclid(WINDOW_GX as i32) as usize;
        let wy = by as usize;
        let wz = wbz.rem_euclid(WINDOW_GZ as i32) as usize;
        wx + wy * gx + wz * gx * gy
    }

    #[inline]
    pub fn grid_dims(&self) -> [u32; 3] {
        [WINDOW_GX, WINDOW_GY, WINDOW_GZ]
    }

    #[inline]
    pub fn world_origin_bricks(&self) -> [i32; 3] {
        [self.origin_bx, 0, self.origin_bz]
    }

    #[inline]
    pub fn grid_slice(&self) -> &[u32] {
        &self.grid
    }

    #[inline]
    pub fn brick_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.bricks)
    }

    #[inline]
    pub fn brick_slice_bytes(&self, brick_idx: u32) -> Option<&[u8]> {
        self.bricks.get(brick_idx as usize).map(bytemuck::bytes_of)
    }

    #[inline]
    pub fn active_bricks(&self) -> usize {
        self.bricks.len().saturating_sub(self.free_bricks.len())
    }

    #[inline]
    pub fn loaded_chunk_count(&self) -> usize {
        self.loaded_chunks.len()
    }

    #[inline]
    pub fn pending_chunk_count(&self) -> usize {
        self.pending_chunks.len()
    }

    #[inline]
    pub fn pool_capacity(&self) -> usize {
        MAX_POOL_BRICKS
    }

    fn alloc_brick(&mut self, brick: VoxelBrick) -> Option<u32> {
        if let Some(idx) = self.free_bricks.pop() {
            self.bricks[idx as usize] = brick;
            Some(idx)
        } else if self.bricks.len() < MAX_POOL_BRICKS {
            let idx = self.bricks.len() as u32;
            self.bricks.push(brick);
            Some(idx)
        } else {
            None
        }
    }

    /// Oyuncunun konumu ve yatay bakış yönüne göre aktif pencereyi frustum yönüne kaydırır,
    /// arkada kalan eski chunk'ları boşaltır, yeni chunk'ları kamera önü öncelikli arka plana ister
    /// ve tamamlanan chunk'ları bütçeli olarak havuza alır.
    pub fn update_streaming(
        &mut self,
        player_x_m: f32,
        player_z_m: f32,
        look_dir_xz: (f32, f32),
        max_chunks_per_frame: usize,
    ) -> StreamGpuDelta {
        let mut delta = StreamGpuDelta::default();
        let dir_len = (look_dir_xz.0 * look_dir_xz.0 + look_dir_xz.1 * look_dir_xz.1).sqrt();
        let (fx, fz) = if dir_len > 1e-4 {
            (look_dir_xz.0 / dir_len, look_dir_xz.1 / dir_len)
        } else {
            (0.0, 0.0)
        };
        // Pencere merkezini kameranın baktığı yöne öne kaydır (arkadaki gereksiz alanı kısalt)
        let shifted_x = player_x_m + fx * FRUSTUM_SHIFT_METERS;
        let shifted_z = player_z_m + fz * FRUSTUM_SHIFT_METERS;
        let (new_ox, new_oz) = Self::origin_for_pos(shifted_x, shifted_z);
        let new_cx0 = new_ox.div_euclid(CHUNK_BRICKS);
        let new_cz0 = new_oz.div_euclid(CHUNK_BRICKS);

        if new_ox != self.origin_bx || new_oz != self.origin_bz {
            self.origin_bx = new_ox;
            self.origin_bz = new_oz;

            // 1. Aktif pencerenin dışında kalan chunk'ları hemen boşalt ve brick'lerini iade et
            let out_of_range: Vec<(i32, i32)> = self
                .loaded_chunks
                .keys()
                .copied()
                .filter(|&(cx, cz)| {
                    cx < new_cx0
                        || cx >= new_cx0 + WINDOW_CHUNKS_X
                        || cz < new_cz0
                        || cz >= new_cz0 + WINDOW_CHUNKS_Z
                })
                .collect();

            for key in out_of_range {
                if let Some(entries) = self.loaded_chunks.remove(&key) {
                    for (gidx, bidx) in entries {
                        if self.grid[gidx as usize] == bidx {
                            self.grid[gidx as usize] = EMPTY_BRICK;
                            delta.dirty_grid_cells.push((gidx, EMPTY_BRICK));
                        }
                        self.free_bricks.push(bidx);
                    }
                }
            }
        }

        // 2. Eksik chunk'ları topla ve kamera önündekileri (frustum + yakınlık) önce iste
        if let Some(ref tx) = self.req_tx {
            let chunk_size_m = (CHUNK_BRICKS as f32) * (BRICK_DIM as f32) * VOXEL_SIZE_METERS;
            let mut missing: Vec<((i32, i32), f32)> = Vec::new();
            for cz in new_cz0..(new_cz0 + WINDOW_CHUNKS_Z) {
                for cx in new_cx0..(new_cx0 + WINDOW_CHUNKS_X) {
                    let key = (cx, cz);
                    if !self.loaded_chunks.contains_key(&key) && !self.pending_chunks.contains(&key) {
                        let ccx = (cx as f32 + 0.5) * chunk_size_m - player_x_m;
                        let ccz = (cz as f32 + 0.5) * chunk_size_m - player_z_m;
                        let dist = (ccx * ccx + ccz * ccz).sqrt().max(0.1);
                        let facing = (ccx * fx + ccz * fz) / dist; // +1 önde, -1 arkada
                        // Kamera önündeki ve yakın chunk'lar en düşük skorla ilk sıraya geçer
                        let score = dist - facing * 45.0;
                        missing.push((key, score));
                    }
                }
            }
            missing.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (key, _) in missing {
                if tx.send(key).is_ok() {
                    self.pending_chunks.insert(key);
                }
            }
        }

        // 3. Arka plandan dönen chunk'ları kare başına bütçeli olarak havuza yerleştir
        let mut integrated = 0usize;
        while integrated < max_chunks_per_frame {
            let Ok(chunk) = self.res_rx.try_recv() else {
                break;
            };
            let key = (chunk.cx, chunk.cz);
            self.pending_chunks.remove(&key);

            // Kullanıcı çok hızlı uçtuysa ve bu chunk artık pencere dışındaysa atla
            if chunk.cx < new_cx0
                || chunk.cx >= new_cx0 + WINDOW_CHUNKS_X
                || chunk.cz < new_cz0
                || chunk.cz >= new_cz0 + WINDOW_CHUNKS_Z
            {
                continue;
            }
            if self.loaded_chunks.contains_key(&key) {
                continue;
            }

            let mut entries = Vec::with_capacity(chunk.bricks.len());
            for (wbx, by, wbz, brick) in chunk.bricks {
                let Some(bidx) = self.alloc_brick(brick) else {
                    break;
                };
                let gidx = Self::wrap_grid_index(wbx, by, wbz);
                self.grid[gidx] = bidx;
                delta.dirty_bricks.push(bidx);
                delta.dirty_grid_cells.push((gidx as u32, bidx));
                entries.push((gidx as u32, bidx));
            }
            self.loaded_chunks.insert(key, entries);
            integrated += 1;
        }

        delta
    }

    /// Dünya voksel koordinatındaki malzemeyi okur (aktif pencere dışı = `AIR`).
    pub fn get_voxel(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= (WINDOW_GY * BRICK_DIM as u32) as i32 {
            return material::AIR;
        }
        let wbx = x.div_euclid(BRICK_DIM as i32);
        let by = y / BRICK_DIM as i32;
        let wbz = z.div_euclid(BRICK_DIM as i32);

        if wbx < self.origin_bx
            || wbx >= self.origin_bx + WINDOW_GX as i32
            || wbz < self.origin_bz
            || wbz >= self.origin_bz + WINDOW_GZ as i32
        {
            return material::AIR;
        }

        let gidx = Self::wrap_grid_index(wbx, by, wbz);
        let bidx = self.grid[gidx];
        if bidx == EMPTY_BRICK {
            return material::AIR;
        }
        let lx = x.rem_euclid(BRICK_DIM as i32) as usize;
        let ly = (y % BRICK_DIM as i32) as usize;
        let lz = z.rem_euclid(BRICK_DIM as i32) as usize;
        self.bricks[bidx as usize].get(lx, ly, lz)
    }

    #[inline]
    pub fn is_solid_voxel(&self, x: i32, y: i32, z: i32) -> bool {
        let m = self.get_voxel(x, y, z);
        m != material::AIR && m != material::WATER
    }

    /// Metre cinsinden verilen ışınla ilk katı (su hariç) voksele çarpışmayı bulur (CPU DDA).
    pub fn raycast(&self, origin_m: Vec3, dir: Vec3, max_dist_m: f32) -> Option<VoxelHit> {
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 1e-6 {
            return None;
        }

        let ro = origin_m / VOXEL_SIZE_METERS;
        let max_dist_vox = max_dist_m / VOXEL_SIZE_METERS;

        let safe_rd = Vec3::new(
            if dir.x.abs() < 1e-7 { dir.x.signum() * 1e-7 } else { dir.x },
            if dir.y.abs() < 1e-7 { dir.y.signum() * 1e-7 } else { dir.y },
            if dir.z.abs() < 1e-7 { dir.z.signum() * 1e-7 } else { dir.z },
        );
        let inv_rd = Vec3::ONE / safe_rd;

        let step = [
            if safe_rd.x >= 0.0 { 1 } else { -1 },
            if safe_rd.y >= 0.0 { 1 } else { -1 },
            if safe_rd.z >= 0.0 { 1 } else { -1 },
        ];
        let mut vox = [
            ro.x.floor() as i32,
            ro.y.floor() as i32,
            ro.z.floor() as i32,
        ];
        let mut t_max = [
            ((vox[0] + if step[0] > 0 { 1 } else { 0 }) as f32 - ro.x) * inv_rd.x,
            ((vox[1] + if step[1] > 0 { 1 } else { 0 }) as f32 - ro.y) * inv_rd.y,
            ((vox[2] + if step[2] > 0 { 1 } else { 0 }) as f32 - ro.z) * inv_rd.z,
        ];
        let t_delta = [inv_rd.x.abs(), inv_rd.y.abs(), inv_rd.z.abs()];

        let mut t_cur = 0.0f32;
        let mut normal = [0, 1, 0];
        let max_steps = (max_dist_vox * 2.0) as i32 + 16;

        for _ in 0..max_steps {
            if t_cur > max_dist_vox {
                break;
            }
            let mat = self.get_voxel(vox[0], vox[1], vox[2]);
            if mat != material::AIR && mat != material::WATER {
                return Some(VoxelHit {
                    voxel: vox,
                    normal,
                    distance_meters: t_cur * VOXEL_SIZE_METERS,
                    material: mat,
                });
            }

            if t_max[0] < t_max[1] {
                if t_max[0] < t_max[2] {
                    t_cur = t_max[0];
                    t_max[0] += t_delta[0];
                    vox[0] += step[0];
                    normal = [-step[0], 0, 0];
                } else {
                    t_cur = t_max[2];
                    t_max[2] += t_delta[2];
                    vox[2] += step[2];
                    normal = [0, 0, -step[2]];
                }
            } else if t_max[1] < t_max[2] {
                t_cur = t_max[1];
                t_max[1] += t_delta[1];
                vox[1] += step[1];
                normal = [0, -step[1], 0];
            } else {
                t_cur = t_max[2];
                t_max[2] += t_delta[2];
                vox[2] += step[2];
                normal = [0, 0, -step[2]];
            }
        }

        None
    }

    /// Dünya voksel merkezinde `radius_meters` yarıçaplı küreyi kırar.
    pub fn carve_sphere(&mut self, center_vox: [i32; 3], radius_meters: f32) -> BrickEdits {
        let mut edits = BrickEdits::default();
        let r_vox = (radius_meters / VOXEL_SIZE_METERS).max(0.5);
        let r_ceil = r_vox.ceil() as i32;
        let r2 = r_vox * r_vox;

        let max_y_world = (WINDOW_GY * BRICK_DIM as u32) as i32 - 1;
        let min_y = (center_vox[1] - r_ceil).max(1);
        let max_y = (center_vox[1] + r_ceil).min(max_y_world);

        let mut touched: Vec<(u32, u32)> = Vec::new();

        for z in (center_vox[2] - r_ceil)..=(center_vox[2] + r_ceil) {
            let dz = (z - center_vox[2]) as f32;
            for y in min_y..=max_y {
                let dy = (y - center_vox[1]) as f32;
                let dyz2 = dy * dy + dz * dz;
                if dyz2 > r2 {
                    continue;
                }
                for x in (center_vox[0] - r_ceil)..=(center_vox[0] + r_ceil) {
                    let dx = (x - center_vox[0]) as f32;
                    if dx * dx + dyz2 > r2 {
                        continue;
                    }

                    let wbx = x.div_euclid(BRICK_DIM as i32);
                    let by = y / BRICK_DIM as i32;
                    let wbz = z.div_euclid(BRICK_DIM as i32);
                    if wbx < self.origin_bx
                        || wbx >= self.origin_bx + WINDOW_GX as i32
                        || wbz < self.origin_bz
                        || wbz >= self.origin_bz + WINDOW_GZ as i32
                    {
                        continue;
                    }

                    let gidx = Self::wrap_grid_index(wbx, by, wbz);
                    let bidx = self.grid[gidx];
                    if bidx == EMPTY_BRICK {
                        continue;
                    }
                    let lx = x.rem_euclid(BRICK_DIM as i32) as usize;
                    let ly = (y % BRICK_DIM as i32) as usize;
                    let lz = z.rem_euclid(BRICK_DIM as i32) as usize;
                    let cur = self.bricks[bidx as usize].get(lx, ly, lz);
                    if cur != material::AIR && cur != material::WATER {
                        self.bricks[bidx as usize].set(lx, ly, lz, material::AIR);
                        edits.removed_voxels += 1;
                        let pair = (gidx as u32, bidx);
                        if !touched.contains(&pair) {
                            touched.push(pair);
                        }
                    }
                }
            }
        }

        for (gidx, bidx) in touched {
            if self.bricks[bidx as usize].is_empty() {
                self.grid[gidx as usize] = EMPTY_BRICK;
                edits.cleared_grid_cells.push(gidx);
                // Havuzdan da geri kazan (loaded_chunks temizliğinde çift serbest bırakmamak için grid kontrolü var)
            } else {
                edits.dirty_bricks.push(bidx);
            }
        }

        edits
    }
}

impl Drop for StreamingWorld {
    fn drop(&mut self) {
        // Kanalı kapat ki worker thread'ler temiz çıksın
        self.req_tx.take();
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}

#[inline]
fn terrain_height_vox(x: i32, z: i32) -> i32 {
    let mx = x as f32 * VOXEL_SIZE_METERS;
    let mz = z as f32 * VOXEL_SIZE_METERS;

    let continent = fbm2(mx * 0.028, mz * 0.028, 4) * 8.2 + 1.4;
    let detail = fbm2(mx * 0.11 + 5.2, mz * 0.11 - 2.8, 3) * 1.8;
    let ridge =
        (1.0 - (value_noise2(mx * 0.062 + 7.1, mz * 0.062 - 3.4) * 2.0 - 1.0).abs()).powi(2) * 3.4;
    let h_meters = continent + detail + ridge;

    // Başlangıç tapınağı platosu (38.4m, 38.4m civarı)
    let dx = (x - TEMPLE_CX) as f32 * VOXEL_SIZE_METERS;
    let dz = (z - TEMPLE_CZ) as f32 * VOXEL_SIZE_METERS;
    let dist_m = (dx * dx + dz * dz).sqrt();
    let flatten = smoothstep(9.0, 4.2, dist_m);
    let final_m =
        h_meters * (1.0 - flatten) + (TEMPLE_PLAZA_Y as f32 * VOXEL_SIZE_METERS) * flatten;

    (final_m / VOXEL_SIZE_METERS).round().clamp(4.0, 146.0) as i32
}

/// Tek bir `8x8` brick'lik (`64x64` voksel = `6.4m x 6.4m`) tam dikey chunk üretir.
fn generate_chunk(cx: i32, cz: i32) -> GeneratedChunk {
    let base_bx = cx * CHUNK_BRICKS;
    let base_bz = cz * CHUNK_BRICKS;
    let chunk_vox = (CHUNK_BRICKS as usize) * BRICK_DIM; // 64
    let pad = 1usize; // eğim hesabı için 1 voksel kenar payı
    let stride = chunk_vox + 2 * pad; // 66
    let base_vx = base_bx * BRICK_DIM as i32;
    let base_vz = base_bz * BRICK_DIM as i32;

    let mut heights = vec![0i32; stride * stride];
    for dz in 0..stride {
        let z = base_vz + dz as i32 - pad as i32;
        for dx in 0..stride {
            let x = base_vx + dx as i32 - pad as i32;
            heights[dx + dz * stride] = terrain_height_vox(x, z);
        }
    }

    // Lokal brick haritası: (lbx, by, lbz) -> VoxelBrick
    let mut local_map: HashMap<(i32, i32, i32), VoxelBrick> = HashMap::new();

    // 1. Arazi + gölet
    for lbz in 0..CHUNK_BRICKS {
        for lbx in 0..CHUNK_BRICKS {
            let mut max_col_y = WATER_LEVEL;
            for lz in 0..BRICK_DIM {
                let gz_i = (lbz as usize) * BRICK_DIM + lz + pad;
                for lx in 0..BRICK_DIM {
                    let gx_i = (lbx as usize) * BRICK_DIM + lx + pad;
                    let h = heights[gx_i + gz_i * stride];
                    if h > max_col_y {
                        max_col_y = h;
                    }
                }
            }
            let max_by = ((max_col_y as usize) / BRICK_DIM).min(WINDOW_GY as usize - 1);

            for by in 0..=max_by {
                let mut brick = VoxelBrick::default();
                let mut any_solid = false;
                let y_base = (by * BRICK_DIM) as i32;

                for lz in 0..BRICK_DIM {
                    let gz_i = (lbz as usize) * BRICK_DIM + lz + pad;
                    for lx in 0..BRICK_DIM {
                        let gx_i = (lbx as usize) * BRICK_DIM + lx + pad;
                        let h = heights[gx_i + gz_i * stride];
                        let top = h.max(WATER_LEVEL);
                        if y_base > top {
                            continue;
                        }
                        let hx0 = heights[(gx_i - 1) + gz_i * stride];
                        let hx1 = heights[(gx_i + 1) + gz_i * stride];
                        let hz0 = heights[gx_i + (gz_i - 1) * stride];
                        let hz1 = heights[gx_i + (gz_i + 1) * stride];
                        let slope = ((hx1 - hx0).abs().max((hz1 - hz0).abs())) as f32;

                        let ly_max = (top - y_base).min(BRICK_DIM as i32 - 1);
                        for ly in 0..=ly_max {
                            let y = y_base + ly;
                            let mat = if y > h {
                                material::WATER
                            } else if y == h {
                                if h <= WATER_LEVEL + 2 {
                                    material::SAND
                                } else if slope >= 2.0 || h >= 76 {
                                    material::STONE
                                } else {
                                    material::GRASS
                                }
                            } else if y >= h - 4 {
                                if h <= WATER_LEVEL + 2 {
                                    material::SAND
                                } else if slope >= 2.0 {
                                    material::STONE
                                } else {
                                    material::DIRT
                                }
                            } else if y < 8 {
                                material::BASALT
                            } else {
                                material::STONE
                            };
                            brick.set(lx, ly as usize, lz, mat);
                            any_solid = true;
                        }
                    }
                }

                if any_solid {
                    local_map.insert((lbx, by as i32, lbz), brick);
                }
            }
        }
    }

    let mut set_local = |vx: i32, vy: i32, vz: i32, mat: u8| {
        if vy < 0 || vy >= (WINDOW_GY * BRICK_DIM as u32) as i32 {
            return;
        }
        let lvx = vx - base_vx;
        let lvz = vz - base_vz;
        if lvx < 0 || lvx >= chunk_vox as i32 || lvz < 0 || lvz >= chunk_vox as i32 {
            return;
        }
        let lbx = lvx / BRICK_DIM as i32;
        let by = vy / BRICK_DIM as i32;
        let lbz = lvz / BRICK_DIM as i32;
        let brick = local_map.entry((lbx, by, lbz)).or_default();
        brick.set(
            (lvx % BRICK_DIM as i32) as usize,
            (vy % BRICK_DIM as i32) as usize,
            (lvz % BRICK_DIM as i32) as usize,
            mat,
        );
    };

    // 2. Başlangıç tapınağı (yalnızca tapınak alanıyla kesişen chunk'larda çizilir)
    let temple_min_x = TEMPLE_CX - 36;
    let temple_max_x = TEMPLE_CX + 36;
    let temple_min_z = TEMPLE_CZ - 36;
    let temple_max_z = TEMPLE_CZ + 36;
    if base_vx + chunk_vox as i32 > temple_min_x
        && base_vx <= temple_max_x
        && base_vz + chunk_vox as i32 > temple_min_z
        && base_vz <= temple_max_z
    {
        for step in 0..3i32 {
            let half = 34 - step * 4;
            let sy = TEMPLE_PLAZA_Y + 1 + step * 2;
            for dz in -half..=half {
                for dx in -half..=half {
                    let is_edge = dx.abs() >= half - 1 || dz.abs() >= half - 1;
                    let mat = if is_edge { material::BASALT } else { material::STONE };
                    set_local(TEMPLE_CX + dx, sy, TEMPLE_CZ + dz, mat);
                    set_local(TEMPLE_CX + dx, sy + 1, TEMPLE_CZ + dz, mat);
                }
            }
        }

        let floor_y = TEMPLE_PLAZA_Y + 7;
        let pillar_off = 20i32;
        let pillar_h = 46i32;
        for &(px, pz) in &[
            (-pillar_off, -pillar_off),
            (pillar_off, -pillar_off),
            (-pillar_off, pillar_off),
            (pillar_off, pillar_off),
        ] {
            for dy in 0..pillar_h {
                let r2 = if !(4..pillar_h - 4).contains(&dy) { 18 } else { 11 };
                for oz in -4..=4i32 {
                    for ox in -4..=4i32 {
                        if ox * ox + oz * oz <= r2 {
                            let mat = if dy < 3 || dy >= pillar_h - 3 {
                                material::BASALT
                            } else {
                                material::STONE
                            };
                            set_local(TEMPLE_CX + px + ox, floor_y + dy, TEMPLE_CZ + pz + oz, mat);
                        }
                    }
                }
            }
        }

        let arch_radius = (pillar_off - 3) as f32;
        let arch_center_y = (floor_y + pillar_h - 14) as f32;
        for d in -pillar_off..=pillar_off {
            for dy in (pillar_h - 14)..=(pillar_h + 4) {
                let fy = (floor_y + dy) as f32 - arch_center_y;
                let fd = d as f32;
                let dist = (fd * fd + fy * fy).sqrt();
                if (dist >= arch_radius - 2.5 && fy >= 0.0) || dy >= pillar_h {
                    let mat = if dy >= pillar_h + 2 {
                        material::BASALT
                    } else {
                        material::STONE
                    };
                    for t in -2..=2i32 {
                        set_local(TEMPLE_CX + d, floor_y + dy, TEMPLE_CZ - pillar_off + t, mat);
                        set_local(TEMPLE_CX + d, floor_y + dy, TEMPLE_CZ + pillar_off + t, mat);
                        set_local(TEMPLE_CX - pillar_off + t, floor_y + dy, TEMPLE_CZ + d, mat);
                        set_local(TEMPLE_CX + pillar_off + t, floor_y + dy, TEMPLE_CZ + d, mat);
                    }
                }
            }
        }

        let crystal_y = floor_y + 24;
        for dy in -9..=9i32 {
            let r = 7 - (dy.abs() * 7) / 9;
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() + dz.abs() <= r {
                        set_local(TEMPLE_CX + dx, crystal_y + dy, TEMPLE_CZ + dz, material::CRYSTAL);
                    }
                }
            }
        }
    }

    // 3. Her chunk içinde deterministik prosedürel ağaç (sınır taşmaması için ortada)
    let tree_chance = hash2_f32(cx * 37 + 13, cz * 53 + 29);
    if tree_chance > 0.52 {
        let local_tx = 18 + (hash2_f32(cx * 19 + 5, cz * 23 + 7) * 28.0) as i32;
        let local_tz = 18 + (hash2_f32(cx * 31 + 11, cz * 17 + 3) * 28.0) as i32;
        let tx = base_vx + local_tx;
        let tz = base_vz + local_tz;

        if (tx - TEMPLE_CX).abs() > 48 || (tz - TEMPLE_CZ).abs() > 48 {
            let gy = heights[(local_tx as usize + pad) + (local_tz as usize + pad) * stride];
            if gy > WATER_LEVEL + 3 && gy < 72 {
                let seed = cx * 7 + cz * 13;
                let trunk_h = 28 + ((seed * 11).abs() % 18);
                let lean_x = (seed as f32 * 1.7).sin() * 0.08;
                let lean_z = (seed as f32 * 2.3).cos() * 0.08;

                for dy in 0..=trunk_h {
                    let ox_c = (dy as f32 * lean_x).round() as i32;
                    let oz_c = (dy as f32 * lean_z).round() as i32;
                    let r2 = if dy < 4 { 6 } else if dy < trunk_h - 6 { 3 } else { 2 };
                    for oz in -3..=3i32 {
                        for ox in -3..=3i32 {
                            if ox * ox + oz * oz <= r2 {
                                set_local(tx + ox_c + ox, gy + dy, tz + oz_c + oz, material::WOOD);
                            }
                        }
                    }
                }

                let top_x = tx + (trunk_h as f32 * lean_x).round() as i32;
                let top_z = tz + (trunk_h as f32 * lean_z).round() as i32;
                let top_y = gy + trunk_h;
                let clusters = [
                    (0, 4, 0, 12),
                    (-6, 0, -4, 9),
                    (6, 1, -3, 9),
                    (-4, -1, 6, 9),
                    (5, 2, 5, 8),
                ];
                for &(clx, cly, clz, rad) in &clusters {
                    for dy in -rad..=rad {
                        for dz in -rad..=rad {
                            for dx in -rad..=rad {
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if d2 > rad * rad {
                                    continue;
                                }
                                let vx = top_x + clx + dx;
                                let vy = top_y + cly + dy;
                                let vz = top_z + clz + dz;
                                let n = hash3_f32(vx, vy, vz);
                                let edge = (d2 as f32) / ((rad * rad) as f32);
                                if edge < 0.65 || n > 0.35 {
                                    set_local(vx, vy, vz, material::LEAVES);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let bricks = local_map
        .into_iter()
        .map(|((lbx, by, lbz), b)| (base_bx + lbx, by, base_bz + lbz, b))
        .collect();

    GeneratedChunk { cx, cz, bricks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_streaming_world_init_and_scroll() {
        let mut world = StreamingWorld::new(30.0, 30.0);
        assert_eq!(world.loaded_chunk_count(), (WINDOW_CHUNKS_X * WINDOW_CHUNKS_Z) as usize);
        assert!(world.active_bricks() > 10_000);
        assert_eq!(world.get_voxel(TEMPLE_CX, TEMPLE_PLAZA_Y + 7 + 24, TEMPLE_CZ), material::CRYSTAL);

        // 20 metre uzağa yürü -> yeni chunk'lar istenip arka plandan akmalı
        let origin_before = world.world_origin_bricks();
        let _ = world.update_streaming(50.0, 50.0, (1.0, 0.0), 8);
        assert_ne!(world.world_origin_bricks(), origin_before);

        // Arka plan worker'ların birkaç chunk üretmesini bekle
        let mut got_updates = false;
        for _ in 0..40 {
            let delta = world.update_streaming(50.0, 50.0, (1.0, 0.0), 16);
            if !delta.is_empty() {
                got_updates = true;
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(got_updates, "Streaming worker yeni chunk uretmeli");
    }
}
