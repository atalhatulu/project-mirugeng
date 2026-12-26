use std::sync::{Arc, Mutex, OnceLock};

use crate::greedy_mesher::{GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M, PADDED_SIZE};
use crate::terrain_noise::{sample_landscape_full_m, sample_landscape_height_m};

pub(super) type ColCacheKey = (u64, u64, i32, i32, u32);

pub(super) struct CachedColumnMap {
    pub(super) key: ColCacheKey,
    pub(super) heights: [f32; PADDED_SIZE * PADDED_SIZE],
    pub(super) slopes: [f32; PADDED_SIZE * PADDED_SIZE],
    pub(super) river_factors: [f32; PADDED_SIZE * PADDED_SIZE],
    pub(super) water_ys: [f32; PADDED_SIZE * PADDED_SIZE],
    pub(super) max_h: f32,
    pub(super) min_h: f32,
    pub(super) nbr_min_h: f32,
    pub(super) max_water_y: f32,
    pub(super) min_water_y: f32,
}

impl CachedColumnMap {
    pub(super) fn empty() -> Self {
        Self {
            key: (0, 0, i32::MIN, i32::MIN, 0),
            heights: [0.0; PADDED_SIZE * PADDED_SIZE],
            slopes: [0.0; PADDED_SIZE * PADDED_SIZE],
            river_factors: [0.0; PADDED_SIZE * PADDED_SIZE],
            water_ys: [LANDSCAPE_WATER_Y_M; PADDED_SIZE * PADDED_SIZE],
            max_h: LANDSCAPE_WATER_Y_M,
            min_h: f32::MAX,
            nbr_min_h: f32::MAX,
            max_water_y: LANDSCAPE_WATER_Y_M,
            min_water_y: f32::MAX,
        }
    }
}

const CACHE_SHARDS: usize = 16;
const SLOTS_PER_SHARD: usize = 32; // 512 paylaşımlı sütun (~9.5 MB RAM): cy=0..5 tüm worker'lar ortak kullanır

struct SharedColShard {
    slots: Vec<(ColCacheKey, Arc<CachedColumnMap>)>,
    next_evict: usize,
}

impl SharedColShard {
    fn new() -> Self {
        Self {
            slots: Vec::with_capacity(SLOTS_PER_SHARD),
            next_evict: 0,
        }
    }
}

#[inline]
fn col_shard_index(key: ColCacheKey) -> usize {
    let mut h = key.0 ^ key.1.rotate_left(17);
    h ^= (key.2 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (key.3 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (key.4 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 30)) as usize) & (CACHE_SHARDS - 1)
}

fn shared_col_cache() -> &'static [Mutex<SharedColShard>; CACHE_SHARDS] {
    static CACHE: OnceLock<[Mutex<SharedColShard>; CACHE_SHARDS]> = OnceLock::new();
    CACHE.get_or_init(|| std::array::from_fn(|_| Mutex::new(SharedColShard::new())))
}

/// Tüm worker thread'ler arasında paylaşımlı sütun haritasını döndürür (hesaplama kilit dışındadır).
/// Aynı `(cx, cz, lod)` sütununun tüm dikey katmanları (`cy = 0, 1, 2, ...`) `1,224` gürültü örneğini
/// yalnızca bir kez hesaplar ve sıfır kopya (`Arc::clone`) ile paylaşır.
pub(super) fn get_or_compute_column_map(
    cx: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
) -> Arc<CachedColumnMap> {
    let wgen_pack = crate::terrain_noise::active_world_gen_config().pack();
    let key: ColCacheKey = (seed, wgen_pack, cx, cz, voxel_m.to_bits());
    let shard = &shared_col_cache()[col_shard_index(key)];
    {
        let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, entry)) = guard.slots.iter().find(|(k, _)| *k == key) {
            return Arc::clone(entry);
        }
    }
    let mut map = CachedColumnMap::empty();
    compute_column_map(&mut map, cx, cz, voxel_m, seed);
    let arc = Arc::new(map);
    {
        let mut guard = shard.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, entry)) = guard.slots.iter().find(|(k, _)| *k == key) {
            return Arc::clone(entry);
        }
        if guard.slots.len() < SLOTS_PER_SHARD {
            guard.slots.push((key, Arc::clone(&arc)));
        } else {
            let idx = guard.next_evict;
            guard.next_evict = (idx + 1) % SLOTS_PER_SHARD;
            guard.slots[idx] = (key, Arc::clone(&arc));
        }
    }
    arc
}

/// Dünya hizalı kaba ızgaradan ayrılabilir kübik (Catmull-Rom) yukarı-örnekleme (`LOD 0`: step=4 -> 11x11, `LOD 1`: step=2 -> 19x19).
/// Komşu chunk sınırları (`lx=32/33` ile `lx'=0/1`) aynı dünya düğümlerini paylaştığı için sıfır dikiş ve C1 pürüzsüz eğim sağlanır.
#[inline]
fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[inline]
fn sample_kh_cubic(kh: &[f32], knots: usize, cx_i: usize, cz_i: usize, tx: f32, tz: f32) -> f32 {
    let max_k = knots - 1;
    let ix0 = cx_i.saturating_sub(1);
    let ix1 = cx_i;
    let ix2 = (cx_i + 1).min(max_k);
    let ix3 = (cx_i + 2).min(max_k);
    let iz0 = cz_i.saturating_sub(1);
    let iz1 = cz_i;
    let iz2 = (cz_i + 1).min(max_k);
    let iz3 = (cz_i + 2).min(max_k);

    let r0 = iz0 * knots;
    let r1 = iz1 * knots;
    let r2 = iz2 * knots;
    let r3 = iz3 * knots;

    let v0 = catmull_rom(kh[ix0 + r0], kh[ix1 + r0], kh[ix2 + r0], kh[ix3 + r0], tx);
    let v1 = catmull_rom(kh[ix0 + r1], kh[ix1 + r1], kh[ix2 + r1], kh[ix3 + r1], tx);
    let v2 = catmull_rom(kh[ix0 + r2], kh[ix1 + r2], kh[ix2 + r2], kh[ix3 + r2], tx);
    let v3 = catmull_rom(kh[ix0 + r3], kh[ix1 + r3], kh[ix2 + r3], kh[ix3 + r3], tx);
    catmull_rom(v0, v1, v2, v3, tz)
}

pub(super) fn compute_column_map(
    dst: &mut CachedColumnMap,
    cx: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
) {
    let chunk_m = GREEDY_CHUNK_SIZE as f32 * voxel_m;
    let base_x = cx as f32 * chunk_m;
    let base_z = cz as f32 * chunk_m;
    let wgen_pack = crate::terrain_noise::active_world_gen_config().pack();
    dst.key = (seed, wgen_pack, cx, cz, voxel_m.to_bits());
    let mut max_h = LANDSCAPE_WATER_Y_M;
    let mut max_water_y = LANDSCAPE_WATER_Y_M;
    let mut min_water_y = f32::MAX;
    let mut min_h = f32::MAX;

    let step: usize = if voxel_m <= 0.08 {
        8 // 6.25 cm -> 50 cm düğüm aralığı (L1 12.5 cm ile birebir aynı dünya düğümleri, 2.5x daha hızlı!)
    } else if voxel_m <= 0.15 || voxel_m >= 7.0 {
        4
    } else if voxel_m <= 0.30 || voxel_m >= 1.8 {
        2
    } else {
        1
    };

    let mut extra_hx = [0.0f32; PADDED_SIZE];
    let mut extra_hz = [0.0f32; PADDED_SIZE];

    if step == 1 {
        for lz in 0..PADDED_SIZE {
            let wz = base_z + (lz as f32 - 0.5) * voxel_m;
            for lx in 0..PADDED_SIZE {
                let wx = base_x + (lx as f32 - 0.5) * voxel_m;
                let (h, rf, wy_local) = sample_landscape_full_m(wx, wz, seed);
                let idx = lx + lz * PADDED_SIZE;
                dst.heights[idx] = h;
                dst.river_factors[idx] = rf;
                dst.water_ys[idx] = wy_local;
                if h > max_h {
                    max_h = h;
                }
                if wy_local > max_water_y {
                    max_water_y = wy_local;
                }
                if wy_local < min_water_y {
                    min_water_y = wy_local;
                }
                if h < min_h {
                    min_h = h;
                }
            }
            let wx_edge = base_x + (PADDED_SIZE as f32 - 0.5) * voxel_m;
            extra_hx[lz] = sample_landscape_height_m(wx_edge, wz, seed);
        }
        let wz_edge = base_z + (PADDED_SIZE as f32 - 0.5) * voxel_m;
        for lx in 0..PADDED_SIZE {
            let wx = base_x + (lx as f32 - 0.5) * voxel_m;
            extra_hz[lx] = sample_landscape_height_m(wx, wz_edge, seed);
        }
    } else {
        // Düğüm indeksleri: k0 = 1 - 2*step, her adımda +step -> Catmull-Rom 4x4 komşuluğu için her iki kenarda 1'er ekstra dünya düğümü.
        // Böylece komşu chunk'lardaki lx=32/33 ile lx'=0/1 (ve ekstra eğim kenarı lx=34 vs lx'=2) birebir aynı 4x4 düğüm setini kullanır.
        let knots = GREEDY_CHUNK_SIZE / step + 5; // step=8 -> 9, step=4 -> 13, step=2 -> 21
        let mut kh = [0.0f32; 21 * 21];
        let mut krf = [0.0f32; 21 * 21];
        let mut kwy = [LANDSCAPE_WATER_Y_M; 21 * 21];
        let k0 = 1isize - 2 * step as isize;
        for kz in 0..knots {
            let lz_f = (k0 + (kz * step) as isize) as f32;
            let wz = base_z + (lz_f - 0.5) * voxel_m;
            for kx in 0..knots {
                let lx_f = (k0 + (kx * step) as isize) as f32;
                let wx = base_x + (lx_f - 0.5) * voxel_m;
                let ki = kx + kz * knots;
                if kx == 0 || kz == 0 || kx + 1 == knots || kz + 1 == knots {
                    kh[ki] = sample_landscape_height_m(wx, wz, seed);
                } else {
                    let (h, rf, wy_local) = sample_landscape_full_m(wx, wz, seed);
                    kh[ki] = h;
                    krf[ki] = rf;
                    kwy[ki] = wy_local;
                }
            }
        }

        let inv_step = 1.0 / step as f32;
        let sample_h_at = |lx: usize, lz: usize| -> f32 {
            let rel_z = (lz as isize - k0) as usize;
            let cz_i = (rel_z / step).min(knots - 2);
            let tz = (rel_z - cz_i * step) as f32 * inv_step;
            let rel_x = (lx as isize - k0) as usize;
            let cx_i = (rel_x / step).min(knots - 2);
            let tx = (rel_x - cx_i * step) as f32 * inv_step;
            sample_kh_cubic(&kh, knots, cx_i, cz_i, tx, tz)
        };

        for lz in 0..PADDED_SIZE {
            let rel_z = (lz as isize - k0) as usize;
            let cz_i = (rel_z / step).min(knots - 3);
            let tz = (rel_z - cz_i * step) as f32 * inv_step;
            let nz_near = if tz >= 0.5 { cz_i + 1 } else { cz_i };
            for lx in 0..PADDED_SIZE {
                let rel_x = (lx as isize - k0) as usize;
                let cx_i = (rel_x / step).min(knots - 3);
                let tx = (rel_x - cx_i * step) as f32 * inv_step;
                let nx_near = if tx >= 0.5 { cx_i + 1 } else { cx_i };

                let i00 = cx_i + cz_i * knots;
                let i10 = i00 + 1;
                let i01 = i00 + knots;
                let i11 = i01 + 1;

                let h = sample_kh_cubic(&kh, knots, cx_i, cz_i, tx, tz);

                let r0 = krf[i00] + (krf[i10] - krf[i00]) * tx;
                let r1 = krf[i01] + (krf[i11] - krf[i01]) * tx;
                let rf = r0 + (r1 - r0) * tz;

                let w00 = kwy[i00];
                let wy_local = if w00 == kwy[i10] && w00 == kwy[i01] && w00 == kwy[i11] {
                    w00
                } else {
                    kwy[nx_near + nz_near * knots]
                };

                let idx = lx + lz * PADDED_SIZE;
                dst.heights[idx] = h;
                dst.river_factors[idx] = rf;
                dst.water_ys[idx] = wy_local;
                if h > max_h {
                    max_h = h;
                }
                if wy_local > max_water_y {
                    max_water_y = wy_local;
                }
                if wy_local < min_water_y {
                    min_water_y = wy_local;
                }
                if h < min_h {
                    min_h = h;
                }
            }
            extra_hx[lz] = sample_h_at(PADDED_SIZE, lz);
        }
        for lx in 0..PADDED_SIZE {
            extra_hz[lx] = sample_h_at(lx, PADDED_SIZE);
        }
    }

    let inv_vox = 1.0 / voxel_m;
    for lz in 0..PADDED_SIZE {
        for lx in 0..PADDED_SIZE {
            let idx = lx + lz * PADDED_SIZE;
            let h = dst.heights[idx];
            let hx = if lx + 1 < PADDED_SIZE {
                dst.heights[idx + 1]
            } else {
                extra_hx[lz]
            };
            let hz = if lz + 1 < PADDED_SIZE {
                dst.heights[idx + PADDED_SIZE]
            } else {
                extra_hz[lx]
            };
            dst.slopes[idx] = ((hx - h).abs() + (hz - h).abs()) * inv_vox;
        }
    }

    // Komşu chunk'lardaki vadilerin yeraltından bakıldığında yan duvar boşluğu bırakmaması için dış çerçeve tabanı
    let mut nbr_min_h = min_h;
    for &(ox, oz) in &[
        (-0.5f32, 0.5f32),
        (1.5, 0.5),
        (0.5, -0.5),
        (0.5, 1.5),
        (-0.5, -0.5),
        (1.5, -0.5),
        (-0.5, 1.5),
        (1.5, 1.5),
    ] {
        let h = sample_landscape_height_m(base_x + ox * chunk_m, base_z + oz * chunk_m, seed);
        if h < nbr_min_h {
            nbr_min_h = h;
        }
    }

    dst.max_h = max_h;
    dst.min_h = min_h;
    dst.nbr_min_h = nbr_min_h;
    dst.max_water_y = max_water_y;
    dst.min_water_y = min_water_y;
}

