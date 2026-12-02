//! Mirugeng micro-voxel veri yapıları (Brickmap, Brick Pool, Streaming).
//!
//! 1 voksel = 10 cm (`VOXEL_SIZE_METERS = 0.10`), 1 brick = 8x8x8 voksel = 0.80 m.

use bytemuck::{Pod, Zeroable};

pub mod streaming;
pub use streaming::{StreamGpuDelta, StreamingWorld, MAX_POOL_BRICKS};

/// Tek bir vokselin kenar uzunluğu (metre cinsinden: 0.10 m = 10 cm).
pub const VOXEL_SIZE_METERS: f32 = 0.10;
/// Tek bir brick kenar uzunluğu (8x8x8 = 512 voksel).
pub const BRICK_DIM: usize = 8;
/// Tek bir brick'in kenar uzunluğu (metre cinsinden: 0.80 m).
pub const BRICK_SIZE_METERS: f32 = BRICK_DIM as f32 * VOXEL_SIZE_METERS;
/// Tek bir brick içindeki toplam voksel sayısı.
pub const BRICK_VOLUME: usize = BRICK_DIM * BRICK_DIM * BRICK_DIM;
/// Üst ızgarada boş brick'i temsil eden işaretçi değeri.
pub const EMPTY_BRICK: u32 = u32::MAX;

/// Temel malzeme kimlikleri (`shaders/raymarch.comp` paleti ile eşleşir).
pub mod material {
    pub const AIR: u8 = 0;
    pub const GRASS: u8 = 1;
    pub const DIRT: u8 = 2;
    pub const STONE: u8 = 3;
    pub const BASALT: u8 = 4;
    pub const SAND: u8 = 5;
    pub const WOOD: u8 = 6;
    pub const LEAVES: u8 = 7;
    pub const CRYSTAL: u8 = 8;
    pub const WATER: u8 = 9;

    pub const fn name(mat: u8) -> &'static str {
        match mat {
            AIR => "AIR",
            GRASS => "GRASS",
            DIRT => "DIRT",
            STONE => "STONE",
            BASALT => "BASALT",
            SAND => "SAND",
            WOOD => "WOOD",
            LEAVES => "LEAVES",
            CRYSTAL => "CRYSTAL",
            WATER => "WATER",
            _ => "UNKNOWN",
        }
    }
}

/// GPU SSBO'ya doğrudan aktarılabilen 8x8x8 voksel bloğu (512 bayt = 128 x `u32`).
/// Her voksel şimdilik 1 bayt malzeme/palet kimliği (`0` = hava) taşır.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VoxelBrick {
    pub voxels: [u8; BRICK_VOLUME],
}

// SAFETY: `VoxelBrick` yalnızca `u8` dizisinden oluşur, dolgu baytı (padding) yoktur.
unsafe impl Zeroable for VoxelBrick {}
unsafe impl Pod for VoxelBrick {}

impl Default for VoxelBrick {
    fn default() -> Self {
        Self {
            voxels: [0; BRICK_VOLUME],
        }
    }
}

impl VoxelBrick {
    #[inline]
    pub const fn index(x: usize, y: usize, z: usize) -> usize {
        x + y * BRICK_DIM + z * BRICK_DIM * BRICK_DIM
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        self.voxels[Self::index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, material: u8) {
        self.voxels[Self::index(x, y, z)] = material;
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.voxels.iter().all(|&v| v == 0)
    }
}

/// CPU raycast sonucu (voksel koordinatı, yüzey normali ve mesafe).
#[derive(Clone, Copy, Debug)]
pub struct VoxelHit {
    pub voxel: [i32; 3],
    pub normal: [i32; 3],
    pub distance_meters: f32,
    pub material: u8,
}

/// Küre kırma/düzenleme sonrası GPU'ya kısmi yüklenecek değişiklik listesi.
#[derive(Clone, Debug, Default)]
pub struct BrickEdits {
    /// İçeriği değişen (hâlâ dolu) brick havuzu indeksleri.
    pub dirty_bricks: Vec<u32>,
    /// Tamamen boşalıp üst ızgarada `EMPTY_BRICK` yapılan hücre indeksleri.
    pub cleared_grid_cells: Vec<u32>,
    /// Toplam kırılan voksel sayısı.
    pub removed_voxels: usize,
}

/// İki seviyeli seyrek brickmap:
/// - `grid`: `grid_dims` boyutlu üst ızgara; her hücre ya `EMPTY_BRICK` ya da `bricks` içindeki indekstir.
/// - `bricks`: Yalnızca en az bir dolu voksel içeren 8x8x8 brick'lerin sıkıştırılmış havuzu.
#[derive(Clone, Debug)]
pub struct Brickmap {
    grid_dims: [u32; 3],
    grid: Vec<u32>,
    bricks: Vec<VoxelBrick>,
}

impl Brickmap {
    /// Verilen brick cinsinden üst ızgara boyutlarıyla boş bir brickmap oluşturur.
    pub fn new(gx: u32, gy: u32, gz: u32) -> Self {
        let total = (gx as usize) * (gy as usize) * (gz as usize);
        Self {
            grid_dims: [gx, gy, gz],
            grid: vec![EMPTY_BRICK; total],
            bricks: Vec::new(),
        }
    }

    /// Üst ızgara boyutları (brick cinsinden).
    #[inline]
    pub fn grid_dims(&self) -> [u32; 3] {
        self.grid_dims
    }

    /// Dünya boyutları (voksel cinsinden).
    #[inline]
    pub fn world_dims(&self) -> [u32; 3] {
        [
            self.grid_dims[0] * BRICK_DIM as u32,
            self.grid_dims[1] * BRICK_DIM as u32,
            self.grid_dims[2] * BRICK_DIM as u32,
        ]
    }

    /// Dünya boyutları (metre cinsinden, 1 voksel = 10 cm).
    #[inline]
    pub fn world_size_meters(&self) -> [f32; 3] {
        let [wx, wy, wz] = self.world_dims();
        [
            wx as f32 * VOXEL_SIZE_METERS,
            wy as f32 * VOXEL_SIZE_METERS,
            wz as f32 * VOXEL_SIZE_METERS,
        ]
    }

    /// Tahsis edilmiş dolu brick sayısı.
    #[inline]
    pub fn allocated_bricks(&self) -> usize {
        self.bricks.len()
    }

    /// GPU SSBO yüklemesi için üst ızgara dilimi.
    #[inline]
    pub fn grid_slice(&self) -> &[u32] {
        &self.grid
    }

    /// GPU SSBO yüklemesi için brick havuzunun ham bayt görünümü.
    #[inline]
    pub fn brick_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.bricks)
    }

    /// Belirtilen brick indeksinin ham 512 baytlık dilimini döndürür.
    #[inline]
    pub fn brick_slice_bytes(&self, brick_idx: u32) -> Option<&[u8]> {
        self.bricks
            .get(brick_idx as usize)
            .map(bytemuck::bytes_of)
    }

    /// Verilen metre koordinatındaki voksel katı mı (hava ve su dışındaki bloklar)?
    #[inline]
    pub fn is_solid_voxel(&self, x: i32, y: i32, z: i32) -> bool {
        let m = self.get_voxel(x, y, z);
        m != material::AIR && m != material::WATER
    }

    /// Metre cinsinden verilen ışınla ilk katı (su hariç) voksele çarpışmayı bulur (CPU DDA).
    pub fn raycast(&self, origin_m: glam::Vec3, dir: glam::Vec3, max_dist_m: f32) -> Option<VoxelHit> {
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 1e-6 {
            return None;
        }

        let ro = origin_m / VOXEL_SIZE_METERS;
        let max_dist_vox = max_dist_m / VOXEL_SIZE_METERS;
        let [wx, wy, wz] = self.world_dims();
        let world_max = glam::Vec3::new(wx as f32, wy as f32, wz as f32);

        let safe_rd = glam::Vec3::new(
            if dir.x.abs() < 1e-7 { dir.x.signum() * 1e-7 } else { dir.x },
            if dir.y.abs() < 1e-7 { dir.y.signum() * 1e-7 } else { dir.y },
            if dir.z.abs() < 1e-7 { dir.z.signum() * 1e-7 } else { dir.z },
        );
        let inv_rd = glam::Vec3::ONE / safe_rd;

        // Dünya AABB kesişimi
        let t0 = (glam::Vec3::ZERO - ro) * inv_rd;
        let t1 = (world_max - ro) * inv_rd;
        let tmin = t0.min(t1);
        let tmax = t0.max(t1);
        let t_near = tmin.x.max(tmin.y).max(tmin.z);
        let t_far = tmax.x.min(tmax.y).min(tmax.z);
        if t_far < t_near.max(0.0) || t_near > max_dist_vox {
            return None;
        }

        let t_start = t_near.max(0.0);
        let start = (ro + safe_rd * (t_start + 1e-4)).clamp(
            glam::Vec3::splat(1e-4),
            world_max - glam::Vec3::splat(1e-4),
        );

        let step = [
            if safe_rd.x >= 0.0 { 1 } else { -1 },
            if safe_rd.y >= 0.0 { 1 } else { -1 },
            if safe_rd.z >= 0.0 { 1 } else { -1 },
        ];
        let mut vox = [
            start.x.floor() as i32,
            start.y.floor() as i32,
            start.z.floor() as i32,
        ];

        let mut t_max = [
            ((vox[0] + if step[0] > 0 { 1 } else { 0 }) as f32 - start.x) * inv_rd.x,
            ((vox[1] + if step[1] > 0 { 1 } else { 0 }) as f32 - start.y) * inv_rd.y,
            ((vox[2] + if step[2] > 0 { 1 } else { 0 }) as f32 - start.z) * inv_rd.z,
        ];
        let t_delta = [inv_rd.x.abs(), inv_rd.y.abs(), inv_rd.z.abs()];

        let mut t_cur = 0.0f32;
        let mut normal = [0, 1, 0];
        let max_steps = (max_dist_vox * 2.0) as i32 + 16;

        for _ in 0..max_steps {
            if t_start + t_cur > max_dist_vox {
                break;
            }
            if vox[0] < 0
                || vox[1] < 0
                || vox[2] < 0
                || vox[0] >= wx as i32
                || vox[1] >= wy as i32
                || vox[2] >= wz as i32
            {
                break;
            }

            let mat = self.get_voxel(vox[0], vox[1], vox[2]);
            if mat != material::AIR && mat != material::WATER {
                return Some(VoxelHit {
                    voxel: vox,
                    normal,
                    distance_meters: (t_start + t_cur) * VOXEL_SIZE_METERS,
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

    /// Verilen merkez (voksel koordinatı) etrafındaki `radius_meters` yarıçaplı küredeki
    /// katı vokselleri (su hariç) kırar ve yalnızca değişen brick/hücre indekslerini döndürür.
    pub fn carve_sphere(&mut self, center_vox: [i32; 3], radius_meters: f32) -> BrickEdits {
        let mut edits = BrickEdits::default();
        let r_vox = (radius_meters / VOXEL_SIZE_METERS).max(0.5);
        let r_ceil = r_vox.ceil() as i32;
        let r2 = r_vox * r_vox;

        let [wx, wy, wz] = self.world_dims();
        let min_x = (center_vox[0] - r_ceil).max(0);
        let max_x = (center_vox[0] + r_ceil).min(wx as i32 - 1);
        // En alt tabanı (y = 0) koru ki dünyadan aşağı düşülmesin
        let min_y = (center_vox[1] - r_ceil).max(1);
        let max_y = (center_vox[1] + r_ceil).min(wy as i32 - 1);
        let min_z = (center_vox[2] - r_ceil).max(0);
        let max_z = (center_vox[2] + r_ceil).min(wz as i32 - 1);

        let mut touched_cells: Vec<(u32, u32)> = Vec::new(); // (grid_idx, brick_idx)

        for z in min_z..=max_z {
            let dz = (z - center_vox[2]) as f32;
            for y in min_y..=max_y {
                let dy = (y - center_vox[1]) as f32;
                let dyz2 = dy * dy + dz * dz;
                if dyz2 > r2 {
                    continue;
                }
                for x in min_x..=max_x {
                    let dx = (x - center_vox[0]) as f32;
                    if dx * dx + dyz2 > r2 {
                        continue;
                    }

                    let (ux, uy, uz) = (x as u32, y as u32, z as u32);
                    let (bx, by, bz) = (
                        ux / BRICK_DIM as u32,
                        uy / BRICK_DIM as u32,
                        uz / BRICK_DIM as u32,
                    );
                    let Some(gidx) = self.grid_index(bx, by, bz) else {
                        continue;
                    };
                    let brick_idx = self.grid[gidx];
                    if brick_idx == EMPTY_BRICK {
                        continue;
                    }
                    let (lx, ly, lz) = (
                        (ux % BRICK_DIM as u32) as usize,
                        (uy % BRICK_DIM as u32) as usize,
                        (uz % BRICK_DIM as u32) as usize,
                    );
                    let cur = self.bricks[brick_idx as usize].get(lx, ly, lz);
                    if cur != material::AIR && cur != material::WATER {
                        self.bricks[brick_idx as usize].set(lx, ly, lz, material::AIR);
                        edits.removed_voxels += 1;
                        let pair = (gidx as u32, brick_idx);
                        if !touched_cells.contains(&pair) {
                            touched_cells.push(pair);
                        }
                    }
                }
            }
        }

        for (gidx, brick_idx) in touched_cells {
            if self.bricks[brick_idx as usize].is_empty() {
                self.grid[gidx as usize] = EMPTY_BRICK;
                edits.cleared_grid_cells.push(gidx);
            } else {
                edits.dirty_bricks.push(brick_idx);
            }
        }

        edits
    }

    #[inline]
    fn grid_index(&self, bx: u32, by: u32, bz: u32) -> Option<usize> {
        if bx >= self.grid_dims[0] || by >= self.grid_dims[1] || bz >= self.grid_dims[2] {
            return None;
        }
        let gx = self.grid_dims[0] as usize;
        let gy = self.grid_dims[1] as usize;
        Some(bx as usize + by as usize * gx + bz as usize * gx * gy)
    }

    /// Dünya voksel koordinatındaki malzemeyi okur (sınır dışı = `0`).
    pub fn get_voxel(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0 || y < 0 || z < 0 {
            return 0;
        }
        let (ux, uy, uz) = (x as u32, y as u32, z as u32);
        let (bx, by, bz) = (
            ux / BRICK_DIM as u32,
            uy / BRICK_DIM as u32,
            uz / BRICK_DIM as u32,
        );
        let Some(gidx) = self.grid_index(bx, by, bz) else {
            return 0;
        };
        let brick_idx = self.grid[gidx];
        if brick_idx == EMPTY_BRICK {
            return 0;
        }
        self.bricks[brick_idx as usize].get(
            (ux % BRICK_DIM as u32) as usize,
            (uy % BRICK_DIM as u32) as usize,
            (uz % BRICK_DIM as u32) as usize,
        )
    }

    /// Dünya voksel koordinatına malzeme yazar; gerekirse yeni brick tahsis eder.
    pub fn set_voxel(&mut self, x: i32, y: i32, z: i32, mat: u8) {
        if x < 0 || y < 0 || z < 0 {
            return;
        }
        let (ux, uy, uz) = (x as u32, y as u32, z as u32);
        let (bx, by, bz) = (
            ux / BRICK_DIM as u32,
            uy / BRICK_DIM as u32,
            uz / BRICK_DIM as u32,
        );
        let Some(gidx) = self.grid_index(bx, by, bz) else {
            return;
        };
        let mut brick_idx = self.grid[gidx];
        if brick_idx == EMPTY_BRICK {
            if mat == material::AIR {
                return;
            }
            brick_idx = self.bricks.len() as u32;
            self.bricks.push(VoxelBrick::default());
            self.grid[gidx] = brick_idx;
        }
        self.bricks[brick_idx as usize].set(
            (ux % BRICK_DIM as u32) as usize,
            (uy % BRICK_DIM as u32) as usize,
            (uz % BRICK_DIM as u32) as usize,
            mat,
        );
    }

    /// 10 cm micro-voxel ölçeğinde 768x160x768 voksel (`76.8m x 16.0m x 76.8m`) paralel prosedürel sahne.
    /// 96x20x96 brick ızgarası üzerinde FBM arazi, yüksek kayalık tepeler, göletler, kemerli taş anıt ve orman üretir.
    pub fn demo_scene() -> Self {
        let (gx, gy, gz) = (96u32, 20u32, 96u32);
        let wx = gx * BRICK_DIM as u32;
        let wz = gz * BRICK_DIM as u32;
        let water_level = 24i32; // 2.40 m
        let cx = (wx / 2) as i32; // 384 (38.4 m)
        let cz = (wz / 2) as i32; // 384 (38.4 m)
        let plaza_y = 36i32; // 3.60 m

        // 1. Yükseklik haritasını önceden hesapla
        let mut heights = vec![0i32; (wx * wz) as usize];
        for z in 0..wz as i32 {
            for x in 0..wx as i32 {
                let mx = x as f32 * VOXEL_SIZE_METERS;
                let mz = z as f32 * VOXEL_SIZE_METERS;

                // Geniş vadiler + uzak kayalık tepeler (16 m yüksekliğe kadar)
                let continent = fbm2(mx * 0.032, mz * 0.032, 4) * 7.8 + 1.4;
                let detail = fbm2(mx * 0.11 + 5.2, mz * 0.11 - 2.8, 3) * 1.8;
                let ridge = (1.0
                    - (value_noise2(mx * 0.065 + 7.1, mz * 0.065 - 3.4) * 2.0 - 1.0).abs())
                .powi(2)
                    * 3.2;
                let h_meters = continent + detail + ridge;

                // Merkezdeki tapınak platosunu yumuşakça düzleştir
                let dx = (x - cx) as f32 * VOXEL_SIZE_METERS;
                let dz = (z - cz) as f32 * VOXEL_SIZE_METERS;
                let dist_m = (dx * dx + dz * dz).sqrt();
                let flatten = smoothstep(9.0, 4.2, dist_m);
                let final_m =
                    h_meters * (1.0 - flatten) + (plaza_y as f32 * VOXEL_SIZE_METERS) * flatten;

                let h_vox = (final_m / VOXEL_SIZE_METERS).round().clamp(4.0, 146.0) as i32;
                heights[(x as u32 + z as u32 * wx) as usize] = h_vox;
            }
        }

        // 2. Arazi + gölet brick'lerini CPU çekirdeklerine paralel dağıtarak üret
        let thread_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(gz as usize);
        let bz_per_thread = (gz as usize).div_ceil(thread_count);
        let heights_ref = &heights;

        let chunks: Vec<Vec<(usize, VoxelBrick)>> = std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(thread_count);
            for t in 0..thread_count {
                let bz_start = t * bz_per_thread;
                let bz_end = ((t + 1) * bz_per_thread).min(gz as usize);
                if bz_start >= bz_end {
                    continue;
                }
                handles.push(s.spawn(move || {
                    let mut local_bricks: Vec<(usize, VoxelBrick)> = Vec::new();
                    for bz in bz_start..bz_end {
                        for bx in 0..gx as usize {
                            // Bu 8x8 kolon için maksimum yüksekliği bul (boş gökyüzü brick'lerini atla)
                            let mut max_col_y = water_level;
                            for lz in 0..BRICK_DIM {
                                let z = bz * BRICK_DIM + lz;
                                for lx in 0..BRICK_DIM {
                                    let x = bx * BRICK_DIM + lx;
                                    let h = heights_ref[x + z * wx as usize];
                                    if h > max_col_y {
                                        max_col_y = h;
                                    }
                                }
                            }
                            let max_by = ((max_col_y as usize) / BRICK_DIM).min(gy as usize - 1);

                            for by in 0..=max_by {
                                let mut brick = VoxelBrick::default();
                                let mut any_solid = false;
                                let y_base = (by * BRICK_DIM) as i32;

                                for lz in 0..BRICK_DIM {
                                    let z = (bz * BRICK_DIM + lz) as i32;
                                    for lx in 0..BRICK_DIM {
                                        let x = (bx * BRICK_DIM + lx) as i32;
                                        let h = heights_ref[(x as u32 + z as u32 * wx) as usize];
                                        let top = h.max(water_level);
                                        if y_base > top {
                                            continue;
                                        }

                                        let hx0 = heights_ref
                                            [((x - 1).max(0) as u32 + z as u32 * wx) as usize];
                                        let hx1 = heights_ref[((x + 1).min(wx as i32 - 1) as u32
                                            + z as u32 * wx)
                                            as usize];
                                        let hz0 = heights_ref
                                            [(x as u32 + (z - 1).max(0) as u32 * wx) as usize];
                                        let hz1 = heights_ref[(x as u32
                                            + (z + 1).min(wz as i32 - 1) as u32 * wx)
                                            as usize];
                                        let slope = ((hx1 - hx0).abs().max((hz1 - hz0).abs())) as f32;

                                        let ly_max = (top - y_base).min(BRICK_DIM as i32 - 1);
                                        for ly in 0..=ly_max {
                                            let y = y_base + ly;
                                            let mat = if y > h {
                                                material::WATER
                                            } else if y == h {
                                                if h <= water_level + 2 {
                                                    material::SAND
                                                } else if slope >= 2.0 || h >= 76 {
                                                    material::STONE
                                                } else {
                                                    material::GRASS
                                                }
                                            } else if y >= h - 4 {
                                                if h <= water_level + 2 {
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
                                    let gidx = bx + by * gx as usize + bz * gx as usize * gy as usize;
                                    local_bricks.push((gidx, brick));
                                }
                            }
                        }
                    }
                    local_bricks
                }));
            }
            handles
                .into_iter()
                .map(|h| h.join().expect("Arazi uretim is parcacigi panikledi"))
                .collect()
        });

        let total_bricks: usize = chunks.iter().map(|c| c.len()).sum();
        let mut grid = vec![EMPTY_BRICK; (gx * gy * gz) as usize];
        let mut bricks = Vec::with_capacity(total_bricks + 512);
        for chunk in chunks {
            for (gidx, brick) in chunk {
                let bidx = bricks.len() as u32;
                bricks.push(brick);
                grid[gidx] = bidx;
            }
        }

        let mut map = Self {
            grid_dims: [gx, gy, gz],
            grid,
            bricks,
        };

        // 3. Merkezde insan ölçeğinde (10 cm voksel) kemerli taş anıt ve basamaklı platform
        for step in 0..3i32 {
            let half = 34 - step * 4;
            let sy = plaza_y + 1 + step * 2;
            for dz in -half..=half {
                for dx in -half..=half {
                    let is_edge = dx.abs() >= half - 1 || dz.abs() >= half - 1;
                    let mat = if is_edge { material::BASALT } else { material::STONE };
                    map.set_voxel(cx + dx, sy, cz + dz, mat);
                    map.set_voxel(cx + dx, sy + 1, cz + dz, mat);
                }
            }
        }

        let floor_y = plaza_y + 7; // 4.30 m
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
                            map.set_voxel(cx + px + ox, floor_y + dy, cz + pz + oz, mat);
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
                let in_arch = dist >= arch_radius - 2.5 && fy >= 0.0;
                let in_top = dy >= pillar_h;
                if in_arch || in_top {
                    let mat = if dy >= pillar_h + 2 {
                        material::BASALT
                    } else {
                        material::STONE
                    };
                    for t in -2..=2i32 {
                        map.set_voxel(cx + d, floor_y + dy, cz - pillar_off + t, mat);
                        map.set_voxel(cx + d, floor_y + dy, cz + pillar_off + t, mat);
                        map.set_voxel(cx - pillar_off + t, floor_y + dy, cz + d, mat);
                        map.set_voxel(cx + pillar_off + t, floor_y + dy, cz + d, mat);
                    }
                }
            }
        }

        // Merkezde parlayan kristal (yüzen oktahedron)
        let crystal_y = floor_y + 24; // 67 (6.70 m)
        for dy in -9..=9i32 {
            let r = 7 - (dy.abs() * 7) / 9;
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() + dz.abs() <= r {
                        map.set_voxel(cx + dx, crystal_y + dy, cz + dz, material::CRYSTAL);
                    }
                }
            }
        }

        // 4. Geniş haritaya dağılmış prosedürel orman (~36 organik micro-voxel ağacı)
        for cell_z in 0..6i32 {
            for cell_x in 0..6i32 {
                let jitter_x = (hash2_f32(cell_x * 19 + 3, cell_z * 23 + 7) * 76.0) as i32;
                let jitter_z = (hash2_f32(cell_x * 31 + 11, cell_z * 17 + 5) * 76.0) as i32;
                let tx = 48 + cell_x * 116 + jitter_x;
                let tz = 48 + cell_z * 116 + jitter_z;
                if tx >= wx as i32 - 20 || tz >= wz as i32 - 20 {
                    continue;
                }
                // Merkez tapınak alanını boş bırak
                if (tx - cx).abs() < 56 && (tz - cz).abs() < 56 {
                    continue;
                }
                let gy = heights[(tx as u32 + tz as u32 * wx) as usize];
                if gy <= water_level + 3 || map.get_voxel(tx, gy, tz) != material::GRASS {
                    continue;
                }

                let seed = cell_x * 7 + cell_z * 13;
                let trunk_h = 28 + ((seed * 11).abs() % 18);
                let lean_x = (seed as f32 * 1.7).sin() * 0.10;
                let lean_z = (seed as f32 * 2.3).cos() * 0.10;

                for dy in 0..=trunk_h {
                    let ox_c = (dy as f32 * lean_x).round() as i32;
                    let oz_c = (dy as f32 * lean_z).round() as i32;
                    let r2 = if dy < 4 {
                        6
                    } else if dy < trunk_h - 6 {
                        3
                    } else {
                        2
                    };
                    for oz in -3..=3i32 {
                        for ox in -3..=3i32 {
                            if ox * ox + oz * oz <= r2 {
                                map.set_voxel(tx + ox_c + ox, gy + dy, tz + oz_c + oz, material::WOOD);
                            }
                        }
                    }
                }

                let top_x = tx + (trunk_h as f32 * lean_x).round() as i32;
                let top_z = tz + (trunk_h as f32 * lean_z).round() as i32;
                let top_y = gy + trunk_h;

                let clusters = [
                    (0, 4, 0, 12),
                    (-7, 0, -4, 9),
                    (7, 1, -3, 9),
                    (-4, -1, 7, 9),
                    (6, 2, 6, 8),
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
                                if (edge < 0.65 || n > 0.35)
                                    && map.get_voxel(vx, vy, vz) == material::AIR
                                {
                                    map.set_voxel(vx, vy, vz, material::LEAVES);
                                }
                            }
                        }
                    }
                }
            }
        }

        map
    }
}

#[inline]
pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(crate) fn hash2_f32(x: i32, z: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((z as u32).wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xFFFF) as f32 / 65535.0
}

#[inline]
pub(crate) fn hash3_f32(x: i32, y: i32, z: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add((z as u32).wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xFFFF) as f32 / 65535.0
}

pub(crate) fn value_noise2(x: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);

    let a = hash2_f32(ix, iz);
    let b = hash2_f32(ix + 1, iz);
    let c = hash2_f32(ix, iz + 1);
    let d = hash2_f32(ix + 1, iz + 1);

    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

pub(crate) fn fbm2(mut x: f32, mut z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    for _ in 0..octaves {
        sum += value_noise2(x, z) * amp;
        norm += amp;
        x = x * 2.03 + 11.7;
        z = z * 2.01 - 7.3;
        amp *= 0.5;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_brickmap_sparse_allocation_and_lookup() {
        let mut map = Brickmap::new(4, 4, 4);
        assert_eq!(map.allocated_bricks(), 0);
        assert_eq!(map.get_voxel(10, 12, 14), material::AIR);

        map.set_voxel(10, 12, 14, material::AIR);
        assert_eq!(map.allocated_bricks(), 0);

        map.set_voxel(10, 12, 14, material::STONE);
        assert_eq!(map.allocated_bricks(), 1);
        assert_eq!(map.get_voxel(10, 12, 14), material::STONE);
        assert_eq!(map.get_voxel(11, 12, 14), material::AIR);

        assert_eq!(map.get_voxel(-1, 0, 0), material::AIR);
        assert_eq!(map.get_voxel(999, 0, 0), material::AIR);
    }

    #[test]
    fn test_demo_scene_micro_voxel_scale() {
        let map = Brickmap::demo_scene();
        assert_eq!(map.world_dims(), [768, 160, 768]);
        let [mx, my, mz] = map.world_size_meters();
        assert!((mx - 76.8).abs() < 1e-3);
        assert!((my - 16.0).abs() < 1e-3);
        assert!((mz - 76.8).abs() < 1e-3);

        let total_cells = (96 * 20 * 96) as usize;
        assert!(map.allocated_bricks() > 0);
        assert!(map.allocated_bricks() < total_cells);
        assert_eq!(map.get_voxel(384, 67, 384), material::CRYSTAL);
        assert_eq!(
            map.brick_bytes().len(),
            map.allocated_bricks() * BRICK_VOLUME
        );
    }

    #[test]
    fn test_raycast_and_carve_sphere() {
        let mut map = Brickmap::new(4, 4, 4);
        for z in 10..20 {
            for y in 10..20 {
                for x in 10..20 {
                    map.set_voxel(x, y, z, material::STONE);
                }
            }
        }

        // 0.2 m geriden bloğa bak
        let hit = map
            .raycast(glam::Vec3::new(0.2, 1.5, 1.5), glam::Vec3::X, 5.0)
            .expect("Kati bloga carpmali");
        assert_eq!(hit.voxel, [10, 15, 15]);
        assert_eq!(hit.normal, [-1, 0, 0]);

        // 1 m çaplı (0.5 m yarıçaplı = 5 voksel) küre kır
        let edits = map.carve_sphere(hit.voxel, 0.5);
        assert!(edits.removed_voxels > 100);
        assert!(!edits.dirty_bricks.is_empty() || !edits.cleared_grid_cells.is_empty());
        assert_eq!(map.get_voxel(10, 15, 15), material::AIR);
    }
}
