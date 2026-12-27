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

fn generate_macro_cell(cx: i32, cz: i32, seed: u64, spawn_pos: Vec3) -> CellMacroFlora {
    let mut out = CellMacroFlora::default();
    let x0 = cx as f32 * FLORA_CELL_SIZE_M;
    let z0 = cz as f32 * FLORA_CELL_SIZE_M;
    let x1 = x0 + FLORA_CELL_SIZE_M;
    let z1 = z0 + FLORA_CELL_SIZE_M;
    let cell_seed = seed
        .wrapping_add((cx as i64 as u64).wrapping_mul(0x9E37_79B9))
        .wrapping_add((cz as i64 as u64).wrapping_mul(0xBF58_476D));

    let clear_r2 = SPAWN_CLEAR_RADIUS_M * SPAWN_CLEAR_RADIUS_M;

    // 1. Hücre içi taç çakışma ızgarası
    const SPATIAL_CELL_M: f32 = 12.0;
    let mut placed_grid: HashMap<(i32, i32), Vec<(f32, f32, f32)>> = HashMap::new();

    // 2. Ana orman ağaçları (9.2 m küresel deterministik ızgara, hücre sınırına kırpılmış)
    let gx0 = (x0 / TREE_STRIDE_M).floor() as i32 - 1;
    let gx1 = (x1 / TREE_STRIDE_M).ceil() as i32 + 1;
    let gz0 = (z0 / TREE_STRIDE_M).floor() as i32 - 1;
    let gz1 = (z1 / TREE_STRIDE_M).ceil() as i32 + 1;

    for gz in gz0..=gz1 {
        for gx in gx0..=gx1 {
            let h0 = hash2_u64(gx, gz, seed ^ 0x7AEE_151A);
            let jx = (((h0) & 0xFFFF) as f32 / 65535.0 - 0.5) * (TREE_STRIDE_M * 0.84);
            let jz = ((((h0 >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * (TREE_STRIDE_M * 0.84);
            let wx = (gx as f32 + 0.5) * TREE_STRIDE_M + jx;
            let wz = (gz as f32 + 0.5) * TREE_STRIDE_M + jz;
            if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                continue;
            }
            let dx_sp = wx - spawn_pos.x;
            let dz_sp = wz - spawn_pos.z;
            if dx_sp * dx_sp + dz_sp * dz_sp < clear_r2 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h <= LANDSCAPE_WATER_Y_M + 0.5 || h > MAX_FLORA_HEIGHT_M {
                continue;
            }
            if h < LANDSCAPE_WATER_Y_M + 2.85 {
                continue;
            }

            let hx1 = sample_landscape_height_m(wx + 2.5, wz, seed);
            let hx0 = sample_landscape_height_m(wx - 2.5, wz, seed);
            let hz1 = sample_landscape_height_m(wx, wz + 2.5, seed);
            let hz0 = sample_landscape_height_m(wx, wz - 2.5, seed);
            if hx1.min(hx0).min(hz1).min(hz0) < LANDSCAPE_WATER_Y_M + 0.8 {
                continue;
            }
            let slope = ((hx1 - hx0).abs() + (hz1 - hz0).abs()) / 5.0;
            if slope > 0.78 {
                continue;
            }

            let true_biome = sample_biome_at(wx, wz, seed);
            let biome = if matches!(
                true_biome,
                BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic | BiomeId::Tundra
            ) {
                true_biome
            } else {
                sample_biome_soft_for_flora(wx, wz, h0, seed)
            };
            let is_desert_dead_snag = matches!(biome, BiomeId::Desert)
                && h > LANDSCAPE_WATER_Y_M + 4.8
                && h < LANDSCAPE_WATER_Y_M + 36.0
                && slope < 0.42;
            if matches!(biome, BiomeId::Desert)
                && h > LANDSCAPE_WATER_Y_M + 4.8
                && !is_desert_dead_snag
            {
                continue;
            }
            if matches!(biome, BiomeId::Cappadocia)
                && (slope > 0.38 || h > LANDSCAPE_WATER_Y_M + 8.0)
            {
                continue;
            }
            if matches!(biome, BiomeId::Volcanic)
                && (slope > 0.45 || h <= LANDSCAPE_WATER_Y_M + 2.5)
            {
                continue;
            }
            if matches!(biome, BiomeId::Badlands)
                && (slope > 0.42
                    || (h >= LANDSCAPE_WATER_Y_M + 8.5 && h <= LANDSCAPE_WATER_Y_M + 16.0))
            {
                continue;
            }

            let forest_n = fbm2(wx * 0.0036 + 4.3, wz * 0.0036 - 6.1, seed ^ 0xF0AE);
            let grove_n = smooth_noise2(wx * 0.014 - 2.1, wz * 0.014 + 8.4, seed ^ 0x6A0E);
            let density_v = forest_n * 0.76 + grove_n * 0.24;
            let biome_min: f32 = match biome {
                BiomeId::Plains => 0.51,
                BiomeId::TemperateForest => 0.34,
                BiomeId::Taiga => 0.34,
                BiomeId::Swamp => 0.46,
                BiomeId::Jungle => 0.28,
                BiomeId::Savanna => 0.58,
                BiomeId::Tundra => 0.40,
                BiomeId::Desert => 0.18,
                BiomeId::Badlands => 0.70,
                BiomeId::Volcanic => 0.72,
                BiomeId::Mediterranean => 0.44,
                BiomeId::AutumnBamboo => 0.26,
                BiomeId::Cappadocia => 0.62,
            };
            let min_density = if h < LANDSCAPE_WATER_Y_M + 3.0 {
                if matches!(biome, BiomeId::Desert) {
                    biome_min
                } else {
                    biome_min.max(0.56)
                }
            } else if h > 118.0 {
                (biome_min + ((h - 118.0) / 52.0) * 0.30).min(0.95)
            } else {
                biome_min
            };
            if density_v < min_density {
                continue;
            }

            let _blue_grove = smooth_noise2(wx * 0.0058 + 19.2, wz * 0.0058 - 11.4, seed ^ 0xB1AC);

            if matches!(biome, BiomeId::Desert) && is_desert_dead_snag && density_v <= 0.78 {
                continue;
            }
            let r_kind = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            if is_desert_dead_snag && r_kind >= 0.35 {
                continue;
            }
            let r_var = ((h0 >> 48) as usize) % 6;
            let h1 = hash2_u64(gx.wrapping_add(131), gz.wrapping_sub(97), seed ^ 0xC010);
            let yaw = ((h1 & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
            let r_class = (((h1 >> 16) & 0xFFFF) as f32) / 65535.0;
            let r_fine = (((h1 >> 32) & 0xFF) as f32) / 255.0;
            let tint_r = 0.90 + (((h1 >> 40) & 0xFF) as f32 / 255.0) * 0.18;
            let tint_g = 0.92 + (((h1 >> 48) & 0xFF) as f32 / 255.0) * 0.16;
            let tint_b = 0.88 + (((h1 >> 56) & 0xFF) as f32 / 255.0) * 0.18;

            let variant_idx = match biome {
                BiomeId::Plains | BiomeId::Savanna | BiomeId::Badlands => r_var % 3,
                BiomeId::Taiga => {
                    if r_kind < 0.14 {
                        7
                    } else if r_kind < 0.34 {
                        6
                    } else if r_kind < 0.46 {
                        8
                    } else {
                        3 + (r_var % 3)
                    }
                }
                BiomeId::Tundra => {
                    if r_kind < 0.14 {
                        7
                    } else if r_kind < 0.42 {
                        6
                    } else {
                        3 + (r_var % 3)
                    }
                }
                BiomeId::Swamp => 8,
                BiomeId::Jungle => {
                    if r_kind < 0.65 {
                        13
                    } else if r_kind < 0.85 {
                        8
                    } else {
                        11
                    }
                }
                BiomeId::Volcanic => {
                    if r_kind < 0.65 {
                        9
                    } else {
                        7
                    }
                }
                BiomeId::Desert => {
                    if is_desert_dead_snag {
                        7
                    } else if r_kind < 0.80 {
                        10
                    } else {
                        14
                    }
                }
                BiomeId::Mediterranean => {
                    if r_kind < 0.45 {
                        14
                    } else if r_kind < 0.80 {
                        12
                    } else {
                        0
                    }
                }
                BiomeId::AutumnBamboo => {
                    if r_kind < 0.55 {
                        11
                    } else {
                        14
                    }
                }
                BiomeId::Cappadocia => {
                    if r_kind < 0.55 {
                        8
                    } else {
                        6
                    }
                }
                _ => {
                    if r_kind < 0.10 {
                        6
                    } else {
                        r_var % 3
                    }
                }
            };
            let (tint_r, tint_g, tint_b) = if matches!(biome, BiomeId::Tundra) {
                if variant_idx == 7 || r_kind < 0.30 {
                    (0.84, 0.92, 1.22)
                } else {
                    (1.05, 1.14, 1.40 + r_fine * 0.08)
                }
            } else if matches!(biome, BiomeId::Volcanic) {
                (0.32 + r_fine * 0.12, 0.30 + r_fine * 0.10, 0.30 + r_fine * 0.10)
            } else if matches!(biome, BiomeId::Desert) && variant_idx == 7 {
                (0.74, 0.64, 0.50)
            } else if variant_idx == 7 {
                (0.76 + r_fine * 0.14, 0.74 + r_fine * 0.12, 0.72 + r_fine * 0.12)
            } else if variant_idx == 9 {
                (0.42 + r_fine * 0.12, 0.41 + r_fine * 0.12, 0.44 + r_fine * 0.12)
            } else if matches!(biome, BiomeId::Savanna | BiomeId::Badlands) {
                (tint_r * 1.06, tint_g * 0.88, tint_b * 0.46)
            } else if matches!(biome, BiomeId::Plains) {
                (tint_r * 1.06, tint_g * 1.12, tint_b * 0.86)
            } else if matches!(biome, BiomeId::Jungle) {
                (0.62, 1.04, 0.68)
            } else if matches!(biome, BiomeId::Desert) {
                if variant_idx == 14 {
                    (0.48, 0.68, 0.26)
                } else {
                    (0.58, 0.72, 0.30)
                }
            } else if matches!(biome, BiomeId::Mediterranean) {
                if variant_idx == 14 {
                    (0.34, 0.62, 0.28)
                } else if variant_idx == 12 {
                    (0.22, 0.50, 0.30)
                } else {
                    (0.52, 0.66, 0.44)
                }
            } else if matches!(biome, BiomeId::AutumnBamboo) {
                if variant_idx == 11 {
                    (0.42, 0.88, 0.30)
                } else if r_kind < 0.84 {
                    (0.96, 0.24, 0.14)
                } else {
                    (0.98, 0.72, 0.18)
                }
            } else if matches!(biome, BiomeId::Cappadocia) {
                (0.50, 0.64, 0.34)
            } else if matches!(biome, BiomeId::Taiga) {
                (0.82, 0.96, 0.94)
            } else {
                (tint_r, tint_g, tint_b)
            };

            let scale = if is_desert_dead_snag {
                0.50 + r_fine * 0.28
            } else if matches!(biome, BiomeId::Tundra) {
                0.72 + r_fine * 0.52
            } else if matches!(biome, BiomeId::Jungle) {
                pick_size_class_scale(r_class, r_fine) * 1.2
            } else {
                pick_size_class_scale(r_class, r_fine)
            };
            let base_crown_r = match variant_idx {
                8..=9 => 2.75f32,
                6..=7 => 2.25,
                3..=5 => 2.45,
                _ => 2.35,
            };
            let my_r = base_crown_r * scale;
            let sx = (wx / SPATIAL_CELL_M).floor() as i32;
            let sz = (wz / SPATIAL_CELL_M).floor() as i32;
            let mut overlaps = false;
            'check_nb: for dz in -1..=1 {
                for dx in -1..=1 {
                    if let Some(bucket) = placed_grid.get(&(sx + dx, sz + dz)) {
                        for &(ox, oz, orad) in bucket {
                            let min_d = ((my_r + orad) * 0.84).max(3.8);
                            let ddx = wx - ox;
                            let ddz = wz - oz;
                            if ddx * ddx + ddz * ddz < min_d * min_d {
                                overlaps = true;
                                break 'check_nb;
                            }
                        }
                    }
                }
            }
            if overlaps {
                continue;
            }
            placed_grid.entry((sx, sz)).or_default().push((wx, wz, my_r));

            let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
            let inst = FloraInstance {
                pos_scale: [wx, h - 0.0625, wz, scale],
                rot_color: [yaw, tint_r, tint_g, tint_b],
            };
            for lod in 0..TREE_LOD_COUNT {
                out.entries.push((kind_base + lod, inst));
            }
            out.tree_count += 1;
        }
    }

    // 3. Çayır koruluk adacığı (hücre başına 1 aday: 2–4 ağaç)
    {
        let hg = hash2_u64(cx, cz, cell_seed ^ 0x6A07_E15D);
        let r_prob = ((hg & 0xFFFF) as f32) / 65535.0;
        if r_prob <= 0.88 {
            let jx = ((((hg >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * (FLORA_CELL_SIZE_M * 0.68);
            let jz = ((((hg >> 32) & 0xFFFF) as f32 / 65535.0) - 0.5) * (FLORA_CELL_SIZE_M * 0.68);
            let gcx = x0 + FLORA_CELL_SIZE_M * 0.5 + jx;
            let gcz = z0 + FLORA_CELL_SIZE_M * 0.5 + jz;
            let dx_sp = gcx - spawn_pos.x;
            let dz_sp = gcz - spawn_pos.z;
            if dx_sp * dx_sp + dz_sp * dz_sp >= clear_r2 {
                let true_g_biome = sample_biome_at(gcx, gcz, seed);
                let g_biome = if matches!(
                    true_g_biome,
                    BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic | BiomeId::Tundra
                ) {
                    true_g_biome
                } else {
                    sample_biome_soft_for_flora(gcx, gcz, hg, seed)
                };
                let ch = sample_landscape_height_m(gcx, gcz, seed);
                let forest_d = fbm2(gcx * 0.0068 - 4.1, gcz * 0.0068 + 6.3, seed ^ 0xF0AE);
                if !matches!(
                    g_biome,
                    BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic
                ) && ch > LANDSCAPE_WATER_Y_M + 2.0
                    && ch <= 124.0
                    && forest_d < 0.56
                {
                    let hx = sample_landscape_height_m(gcx + 2.5, gcz, seed);
                    let hz = sample_landscape_height_m(gcx, gcz + 2.5, seed);
                    if ((hx - ch).abs() + (hz - ch).abs()) / 2.5 <= 0.58 {
                        let count = 3 + (((hg >> 48) as usize) % 4);
                        for ti in 0..count {
                            let ht = hash2_u64(
                                cx.wrapping_mul(31).wrapping_add(ti as i32),
                                cz.wrapping_mul(17).wrapping_sub(ti as i32),
                                seed ^ 0x6A07_7AEE,
                            );
                            let (wx, wz, scale) = if ti == 0 {
                                (gcx, gcz, 1.05 + (((ht & 0xFF) as f32) / 255.0) * 0.27)
                            } else {
                                let ang = (((ht >> 8) & 0xFFFF) as f32 / 65535.0)
                                    * std::f32::consts::TAU;
                                let dist = 4.2 + (((ht >> 24) & 0xFFFF) as f32 / 65535.0) * 4.8;
                                let s = 0.62 + (((ht >> 40) & 0xFF) as f32 / 255.0) * 0.33;
                                (gcx + ang.cos() * dist, gcz + ang.sin() * dist, s)
                            };
                            if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                                continue;
                            }
                            let tdx = wx - spawn_pos.x;
                            let tdz = wz - spawn_pos.z;
                            if tdx * tdx + tdz * tdz < clear_r2 {
                                continue;
                            }
                            let th = sample_landscape_height_m(wx, wz, seed);
                            if th <= LANDSCAPE_WATER_Y_M + 2.0 || th > 210.0 {
                                continue;
                            }
                            let variant_idx = match g_biome {
                                BiomeId::Plains | BiomeId::Savanna => ((ht >> 48) as usize) % 3,
                                BiomeId::Swamp => 8,
                                BiomeId::Jungle => {
                                    let jh = (ht >> 40) as usize % 20;
                                    if jh < 13 {
                                        13
                                    } else if jh < 17 {
                                        8
                                    } else {
                                        11
                                    }
                                }
                                BiomeId::Volcanic => {
                                    if ((ht >> 40) as usize) % 3 == 0 {
                                        7
                                    } else {
                                        9
                                    }
                                }
                                BiomeId::Mediterranean => {
                                    if ((ht >> 40) as usize) % 2 == 0 {
                                        12
                                    } else {
                                        ((ht >> 48) as usize) % 3
                                    }
                                }
                                BiomeId::AutumnBamboo => {
                                    if ((ht >> 40) as usize) % 2 == 0 {
                                        11
                                    } else {
                                        14
                                    }
                                }
                                BiomeId::Cappadocia => {
                                    if ((ht >> 40) as usize) % 2 == 0 {
                                        8
                                    } else {
                                        6
                                    }
                                }
                                BiomeId::Taiga | BiomeId::Tundra => match ((ht >> 40) as usize) % 8 {
                                    0 => 7,
                                    1 | 2 => 6,
                                    3 => 6,
                                    _ => 3 + (((ht >> 48) as usize) % 3),
                                },
                                _ => ((ht >> 48) as usize) % 3,
                            };
                            let my_r = 2.4 * scale;
                            let sx = (wx / SPATIAL_CELL_M).floor() as i32;
                            let sz = (wz / SPATIAL_CELL_M).floor() as i32;
                            let mut overlaps = false;
                            'check_grove_nb: for dz in -1..=1 {
                                for dx in -1..=1 {
                                    if let Some(bucket) = placed_grid.get(&(sx + dx, sz + dz)) {
                                        for &(ox, oz, orad) in bucket {
                                            let min_d = ((my_r + orad) * 0.84).max(3.8);
                                            let ddx = wx - ox;
                                            let ddz = wz - oz;
                                            if ddx * ddx + ddz * ddz < min_d * min_d {
                                                overlaps = true;
                                                break 'check_grove_nb;
                                            }
                                        }
                                    }
                                }
                            }
                            if overlaps {
                                continue;
                            }
                            placed_grid.entry((sx, sz)).or_default().push((wx, wz, my_r));
                            let yaw = (((ht >> 16) & 0xFFFF) as f32 / 65535.0)
                                * std::f32::consts::TAU;
                            let (gr, gg, gb) = if matches!(g_biome, BiomeId::Tundra) {
                                (1.05, 1.14, 1.40 + (((ht >> 40) & 0xFF) as f32 / 255.0) * 0.08)
                            } else if matches!(g_biome, BiomeId::Volcanic) {
                                (0.34, 0.32, 0.32)
                            } else if matches!(g_biome, BiomeId::Jungle) {
                                (0.62, 1.04, 0.68)
                            } else if matches!(g_biome, BiomeId::Swamp) {
                                (0.46, 0.54, 0.48)
                            } else if variant_idx == 7 {
                                (0.80, 0.78, 0.76)
                            } else if variant_idx == 9 {
                                (0.46, 0.45, 0.48)
                            } else if matches!(g_biome, BiomeId::Savanna) {
                                (1.02, 0.95, 0.80)
                            } else if matches!(g_biome, BiomeId::Plains) {
                                (1.02, 1.09, 0.84)
                            } else if matches!(g_biome, BiomeId::Mediterranean) {
                                if variant_idx == 12 {
                                    (0.24, 0.54, 0.32)
                                } else {
                                    (0.52, 0.68, 0.42)
                                }
                            } else if matches!(g_biome, BiomeId::AutumnBamboo) {
                                if variant_idx == 11 {
                                    (0.42, 0.88, 0.30)
                                } else {
                                    (0.96, 0.24, 0.14)
                                }
                            } else if matches!(g_biome, BiomeId::Cappadocia) {
                                (0.44, 0.78, 0.34)
                            } else if matches!(g_biome, BiomeId::Taiga) {
                                (0.82, 0.94, 0.92)
                            } else {
                                (0.94, 0.97, 0.92)
                            };
                            let inst = FloraInstance {
                                pos_scale: [wx, th - 0.0625, wz, scale],
                                rot_color: [yaw, gr, gg, gb],
                            };
                            let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
                            for lod in 0..TREE_LOD_COUNT {
                                out.entries.push((kind_base + lod, inst));
                            }
                            out.tree_count += 1;
                        }
                    }
                }
            }
        }
    }

    // 4. Kaya, devrik kütük, çalı/eğrelti ve mantarlar (10.5 m küresel ızgara)
    let px0 = (x0 / PROP_STRIDE_M).floor() as i32 - 1;
    let px1 = (x1 / PROP_STRIDE_M).ceil() as i32 + 1;
    let pz0 = (z0 / PROP_STRIDE_M).floor() as i32 - 1;
    let pz1 = (z1 / PROP_STRIDE_M).ceil() as i32 + 1;

    for gz in pz0..=pz1 {
        for gx in px0..=px1 {
            let h0 = hash2_u64(gx, gz, seed ^ 0x9A09_B10C);
            let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (PROP_STRIDE_M * 0.86);
            let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (PROP_STRIDE_M * 0.86);
            let wx = (gx as f32 + 0.5) * PROP_STRIDE_M + jx;
            let wz = (gz as f32 + 0.5) * PROP_STRIDE_M + jz;
            if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                continue;
            }
            let dx_sp = wx - spawn_pos.x;
            let dz_sp = wz - spawn_pos.z;
            if dx_sp * dx_sp + dz_sp * dz_sp < clear_r2 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h <= LANDSCAPE_WATER_Y_M + 0.5 || h > MAX_FLORA_HEIGHT_M {
                continue;
            }
            let hx = sample_landscape_height_m(wx + 1.5, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 1.5, seed);
            let slope = ((hx - h).abs() + (hz - h).abs()) / 1.5;

            let r0 = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r1 = (((h0 >> 48) & 0xFFFF) as f32) / 65535.0;
            let yaw = r0 * std::f32::consts::TAU;
            let forest_d = fbm2(wx * 0.0068 - 4.1, wz * 0.0068 + 6.3, seed ^ 0xF0AE);
            let true_p_biome = sample_biome_at(wx, wz, seed);
            let biome = if matches!(true_p_biome, BiomeId::Desert | BiomeId::Volcanic) {
                true_p_biome
            } else {
                sample_biome_soft_for_flora(wx, wz, h0, seed)
            };

            // Mağara girişi çevre işaretleri (yosunlu kaya + devrik kütük).
            // Koşul `crates/mirugeng_voxel/src/caves.rs` içindeki giriş maskesiyle birebir eşleşir.
            if h > LANDSCAPE_WATER_Y_M + 4.5 && slope < 0.65 && r1 < 0.14 {
                let cave_n = mirugeng_voxel::terrain_noise::vnoise2(
                    wx * 0.0085,
                    wz * 0.0085,
                    seed ^ 0xCA7E_0001,
                );
                if cave_n > 0.725 && cave_n < 0.765 {
                    let rock_vi = ((h0 >> 20) as usize) % PROP_ROCK_VARIANTS;
                    let rock_scale = 1.15 + r0 * 0.25;
                    out.entries.push((
                        SPECIES_PROP_ROCK_BASE + rock_vi,
                        FloraInstance {
                            pos_scale: [wx, h - 0.125, wz, rock_scale],
                            rot_color: [
                                yaw,
                                0.58 + r1 * 0.10,
                                0.74 + r0 * 0.12,
                                0.60 + r1 * 0.08,
                            ],
                        },
                    ));
                    let log_vi = ((h0 >> 24) as usize) % PROP_LOG_VARIANTS;
                    let lx = wx + yaw.cos() * 1.85;
                    let lz = wz + yaw.sin() * 1.85;
                    let lh = sample_landscape_height_m(lx, lz, seed);
                    if lh > LANDSCAPE_WATER_Y_M + 4.0 {
                        out.entries.push((
                            SPECIES_PROP_LOG_BASE + log_vi,
                            FloraInstance {
                                pos_scale: [lx, lh - 0.0625, lz, 1.0],
                                rot_color: [
                                    yaw + 0.85,
                                    0.66 + r1 * 0.10,
                                    0.72 + r0 * 0.10,
                                    0.62 + r1 * 0.08,
                                ],
                            },
                        ));
                    }
                    continue;
                }
            }

            // Kayalar
            let rock_patch = smooth_noise2(wx * 0.024 - 6.2, wz * 0.024 + 11.8, seed ^ 0x80C7);
            let rock_prob = if matches!(biome, BiomeId::Volcanic) {
                0.44
            } else if matches!(biome, BiomeId::Tundra | BiomeId::Desert) {
                0.0
            } else if h > 118.0 || h < LANDSCAPE_WATER_Y_M + 3.0 {
                0.40
            } else if h > 96.0 {
                0.26
            } else {
                0.19
            };
            if slope < 0.92 && rock_patch > 0.48 && r1 < rock_prob {
                let vi = ((h0 >> 20) as usize) % PROP_ROCK_VARIANTS;
                let (tr, tg, tb) = match biome {
                    BiomeId::Volcanic => (0.22 + r1 * 0.08, 0.22 + r1 * 0.08, 0.25 + r0 * 0.08),
                    BiomeId::Desert | BiomeId::Badlands => {
                        (0.86 + r1 * 0.12, 0.72 + r0 * 0.12, 0.54 + r1 * 0.10)
                    }
                    BiomeId::Tundra => (0.84 + r1 * 0.14, 0.92 + r1 * 0.12, 1.06 + r0 * 0.12),
                    BiomeId::Taiga => (0.68 + r1 * 0.12, 0.80 + r0 * 0.14, 0.74 + r1 * 0.12),
                    _ if h < 115.0 && forest_d > 0.48 => {
                        (0.72 + r1 * 0.12, 0.82 + r0 * 0.14, 0.78 + r1 * 0.12)
                    }
                    _ => (0.78 + r1 * 0.16, 0.80 + r1 * 0.16, 0.84 + r0 * 0.14),
                };
                out.entries.push((
                    SPECIES_PROP_ROCK_BASE + vi,
                    FloraInstance {
                        pos_scale: [wx, h - 0.125, wz, 1.0],
                        rot_color: [yaw, tr, tg, tb],
                    },
                ));
                continue;
            }

            if matches!(biome, BiomeId::Volcanic) {
                continue;
            }

            // Kar: yalnızca seyrek kırağı çalıları (gereksiz devrik kütük ve kaya yok)
            if matches!(biome, BiomeId::Tundra) {
                if slope < 0.48 && r1 > 0.64 && r1 <= 0.84 {
                    out.entries.push((
                        SPECIES_BUSH,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 1.10, 1.16, 1.44 + r1 * 0.08],
                        },
                    ));
                }
                continue;
            }

            // Çöl / Kanyon: kıyı vahasında dar yeşil çalı/eğrelti; kurak tepelerde seyrek kaktüs ve gerçek kuru kahve çöl çalıları.
            if matches!(biome, BiomeId::Desert | BiomeId::Badlands) {
                if matches!(biome, BiomeId::Desert)
                    && h >= LANDSCAPE_WATER_Y_M + 0.15
                    && h <= LANDSCAPE_WATER_Y_M + 2.8
                    && slope < 0.52
                    && r1 > 0.48
                {
                    let sp_oasis = if r0 > 0.55 {
                        SPECIES_PROP_CACTUS_BASE + 2
                    } else {
                        SPECIES_BUSH
                    };
                    out.entries.push((
                        sp_oasis,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.46 + r1 * 0.10, 0.62 + r0 * 0.10, 0.28 + r1 * 0.08],
                        },
                    ));
                    continue;
                }
                let cactus_grove =
                    smooth_noise2(wx * 0.018 + 7.4, wz * 0.018 - 13.2, seed ^ 0xCAC7);
                let cactus_thresh = if cactus_grove > 0.56 { 0.48 } else { 0.86 };
                if h > LANDSCAPE_WATER_Y_M + 2.0 && slope < 0.52 && r1 > cactus_thresh {
                    let c_vi = ((h0 >> 20) as usize) % 2;
                    out.entries.push((
                        SPECIES_PROP_CACTUS_BASE + c_vi,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.56 + r1 * 0.10, 0.64 + r0 * 0.10, 0.46 + r1 * 0.08],
                        },
                    ));
                } else if matches!(biome, BiomeId::Desert | BiomeId::Badlands)
                    && h > LANDSCAPE_WATER_Y_M + 1.6
                    && slope < 0.55
                    && r1 > 0.78
                    && r1 <= cactus_thresh
                {
                    let (br, bg, bb) = if r0 > 0.5 {
                        (0.92, 0.66, 0.34)
                    } else {
                        (0.76, 0.54, 0.28)
                    };
                    out.entries.push((
                        SPECIES_BUSH,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, br, bg, bb],
                        },
                    ));
                }
                continue;
            }

            if h < LANDSCAPE_WATER_Y_M + 1.8 || h > 210.0 {
                continue;
            }

            // Devrik kütük + mantar
            let log_thresh = if matches!(biome, BiomeId::Taiga) { 0.78 } else { 0.87 };
            if forest_d > 0.56 && slope < 0.28 && r1 > log_thresh {
                let vi = ((h0 >> 24) as usize) % PROP_LOG_VARIANTS;
                let (lr, lg, lb) = if matches!(biome, BiomeId::Taiga) {
                    (0.74 + r1 * 0.14, 0.88 + r0 * 0.14, 0.76 + r1 * 0.12)
                } else {
                    (0.86 + r1 * 0.14, 0.88 + r0 * 0.14, 0.90 + r1 * 0.12)
                };
                out.entries.push((
                    SPECIES_PROP_LOG_BASE + vi,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, lr, lg, lb],
                    },
                ));
                if r0 < 0.40 {
                    let m_vi = ((h0 >> 28) as usize) % PROP_MUSHROOM_VARIANTS;
                    let mx = wx + yaw.cos() * 0.85;
                    let mz = wz + yaw.sin() * 0.85;
                    let mh = sample_landscape_height_m(mx, mz, seed);
                    if mh > LANDSCAPE_WATER_Y_M + 0.5 {
                        out.entries.push((
                            SPECIES_PROP_MUSHROOM_BASE + m_vi,
                            FloraInstance {
                                pos_scale: [mx, mh - 0.0625, mz, 1.0],
                                rot_color: [yaw + 1.1, 0.82, 0.44, 0.28],
                            },
                        ));
                    }
                }
                continue;
            }

            // Çalı / eğrelti (orman kenarı, gölge ve çayır geçişlerinde zengin doku)
            if slope < 0.54 && forest_d > 0.24 && r1 > 0.42 {
                if r0 > 0.56 {
                    out.entries.push((
                        SPECIES_PROP_CACTUS_BASE + 2,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.86 + r1 * 0.16, 0.90 + r0 * 0.14, 0.86 + r1 * 0.14],
                        },
                    ));
                } else {
                    out.entries.push((
                        SPECIES_BUSH,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.84 + r1 * 0.22, 0.88 + r0 * 0.18, 0.82 + r1 * 0.16],
                        },
                    ));
                }
                continue;
            }

            // Orman mantarları
            let mush_lo = if matches!(biome, BiomeId::Taiga) { 0.18 } else { 0.28 };
            let mush_hi = if matches!(biome, BiomeId::Taiga) { 0.42 } else { 0.40 };
            if forest_d > 0.42 && slope < 0.38 && r1 > mush_lo && r1 < mush_hi {
                let vi = ((h0 >> 28) as usize) % PROP_MUSHROOM_VARIANTS;
                let (tr, tg, tb) = match vi {
                    0 => (0.82, 0.46, 0.30),
                    1 => (0.86, 0.78, 0.62),
                    2 => (0.68, 0.50, 0.34),
                    _ => (0.76, 0.62, 0.44),
                };
                out.entries.push((
                    SPECIES_PROP_MUSHROOM_BASE + vi,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, tr, tg, tb],
                    },
                ));
            }
        }
    }

    // 5. Doğuş hücresinde 1 odak kaya + 1 devrik kütük (anında kaynak erişimi)
    if (cx, cz) == world_to_cell(spawn_pos) {
        let focal_rock_p = spawn_pos + Vec3::new(6.8, 0.0, 3.6);
        let fr_h = sample_landscape_height_m(focal_rock_p.x, focal_rock_p.z, seed);
        if fr_h > LANDSCAPE_WATER_Y_M + 0.5 {
            out.entries.push((
                SPECIES_PROP_ROCK_BASE,
                FloraInstance {
                    pos_scale: [focal_rock_p.x, fr_h - 0.125, focal_rock_p.z, 1.0],
                    rot_color: [0.65, 0.82, 0.84, 0.86],
                },
            ));
        }
        let focal_log_p = spawn_pos + Vec3::new(-4.2, 0.0, 7.6);
        let fl_h = sample_landscape_height_m(focal_log_p.x, focal_log_p.z, seed);
        if fl_h > LANDSCAPE_WATER_Y_M + 0.5 {
            out.entries.push((
                SPECIES_PROP_LOG_BASE,
                FloraInstance {
                    pos_scale: [focal_log_p.x, fl_h - 0.0625, focal_log_p.z, 1.0],
                    rot_color: [1.15, 0.90, 0.90, 0.90],
                },
            ));
        }
    }

    // 6. Katman 1: Uçan ada makro florası (ağaçlar, çalılar ve yosunlu kayalar)
    if mirugeng_voxel::sky_islands::sky_island_column_y_bounds(x0, z0, FLORA_CELL_SIZE_M, seed)
        .is_some()
    {
        use mirugeng_voxel::sky_islands::{sample_sky_island_at, SkyIslandTheme};
        const SKY_TREE_STRIDE: f32 = 5.8;
        let sgx0 = (x0 / SKY_TREE_STRIDE).floor() as i32;
        let sgx1 = (x1 / SKY_TREE_STRIDE).ceil() as i32;
        let sgz0 = (z0 / SKY_TREE_STRIDE).floor() as i32;
        let sgz1 = (z1 / SKY_TREE_STRIDE).ceil() as i32;
        for gz in sgz0..=sgz1 {
            for gx in sgx0..=sgx1 {
                let h0 = hash2_u64(gx, gz, seed ^ 0x51A7_7AEE);
                let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_TREE_STRIDE * 0.78);
                let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_TREE_STRIDE * 0.78);
                let wx = (gx as f32 + 0.5) * SKY_TREE_STRIDE + jx;
                let wz = (gz as f32 + 0.5) * SKY_TREE_STRIDE + jz;
                if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                    continue;
                }
                let Some(sky) = sample_sky_island_at(wx, wz, seed) else {
                    continue;
                };
                if !sky.has_solid || sky.water_y.is_some() || sky.center_dist01 >= 0.88 {
                    continue;
                }
                let r_sel = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
                if r_sel > 0.74 {
                    continue;
                }
                let sx = sample_sky_island_at(wx + 2.0, wz, seed)
                    .filter(|s| s.has_solid)
                    .map(|s| s.top_y)
                    .unwrap_or(sky.top_y);
                let sz = sample_sky_island_at(wx, wz + 2.0, seed)
                    .filter(|s| s.has_solid)
                    .map(|s| s.top_y)
                    .unwrap_or(sky.top_y);
                if ((sx - sky.top_y).abs() + (sz - sky.top_y).abs()) / 2.0 > 0.72 {
                    continue;
                }
                let yaw = (((h0 >> 48) & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                let scale = 0.85 + (((h0 >> 56) & 0xFF) as f32 / 255.0) * 0.50;
                let (variant_idx, tint) = match sky.theme {
                    SkyIslandTheme::EmeraldMeadow => (((h0 >> 40) as usize) % 3, [0.90, 1.06, 0.90]),
                    SkyIslandTheme::AlpineSnow => (
                        3 + (((h0 >> 40) as usize) % 3),
                        [1.04, 1.08, 1.24],
                    ),
                    SkyIslandTheme::AncientMoss => {
                        let v = if ((h0 >> 40) & 1) == 0 {
                            ((h0 >> 41) as usize) % 3
                        } else {
                            8 + (((h0 >> 41) as usize) % 2)
                        };
                        (v, [0.80, 0.96, 0.84])
                    }
                    SkyIslandTheme::DesertMesa => (10, [0.58, 0.72, 0.30]),
                    SkyIslandTheme::VolcanicAsh => (9, [0.34, 0.32, 0.32]),
                };
                let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
                let inst = FloraInstance {
                    pos_scale: [wx, sky.top_y - 0.0625, wz, scale],
                    rot_color: [yaw, tint[0], tint[1], tint[2]],
                };
                for lod in 0..TREE_LOD_COUNT {
                    out.entries.push((kind_base + lod, inst));
                }
                out.tree_count += 1;
            }
        }

        // Kuru ada yüzeyinde çalı ve yosunlu kaya
        const SKY_PROP_STRIDE: f32 = 8.5;
        let pgx0 = (x0 / SKY_PROP_STRIDE).floor() as i32;
        let pgx1 = (x1 / SKY_PROP_STRIDE).ceil() as i32;
        let pgz0 = (z0 / SKY_PROP_STRIDE).floor() as i32;
        let pgz1 = (z1 / SKY_PROP_STRIDE).ceil() as i32;
        for gz in pgz0..=pgz1 {
            for gx in pgx0..=pgx1 {
                let h0 = hash2_u64(gx, gz, seed ^ 0x51A7_9A09);
                let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_PROP_STRIDE * 0.72);
                let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_PROP_STRIDE * 0.72);
                let wx = (gx as f32 + 0.5) * SKY_PROP_STRIDE + jx;
                let wz = (gz as f32 + 0.5) * SKY_PROP_STRIDE + jz;
                if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                    continue;
                }
                let Some(sky) = sample_sky_island_at(wx, wz, seed) else {
                    continue;
                };
                if !sky.has_solid || sky.water_y.is_some() || sky.center_dist01 >= 0.86 {
                    continue;
                }
                let r = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
                let yaw = (((h0 >> 48) & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                if r < 0.24 {
                    let tint = if sky.theme == SkyIslandTheme::AlpineSnow {
                        [1.08, 1.12, 1.28]
                    } else {
                        [0.86, 0.98, 0.86]
                    };
                    out.entries.push((
                        SPECIES_BUSH,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, tint[0], tint[1], tint[2]],
                        },
                    ));
                } else if r < 0.36 {
                    let vi = ((h0 >> 40) as usize) % PROP_ROCK_VARIANTS;
                    out.entries.push((
                        SPECIES_PROP_ROCK_BASE + vi,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.125, wz, 1.0],
                            rot_color: [yaw, 0.80, 0.84, 0.86],
                        },
                    ));
                }
            }
        }
    }

    out
}

fn generate_detail_cell(cx: i32, cz: i32, seed: u64) -> CellDetailFlora {
    let mut out = CellDetailFlora::default();
    let x0 = cx as f32 * FLORA_CELL_SIZE_M;
    let z0 = cz as f32 * FLORA_CELL_SIZE_M;
    let x1 = x0 + FLORA_CELL_SIZE_M;
    let z1 = z0 + FLORA_CELL_SIZE_M;

    let gx0 = (x0 / DETAIL_STRIDE_M).floor() as i32 - 1;
    let gx1 = (x1 / DETAIL_STRIDE_M).ceil() as i32 + 1;
    let gz0 = (z0 / DETAIL_STRIDE_M).floor() as i32 - 1;
    let gz1 = (z1 / DETAIL_STRIDE_M).ceil() as i32 + 1;

    for gz in gz0..=gz1 {
        for gx in gx0..=gx1 {
            let h0 = hash2_u64(gx, gz, seed ^ 0x6AA5_5EED);
            let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (DETAIL_STRIDE_M * 0.90);
            let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (DETAIL_STRIDE_M * 0.90);
            let wx = (gx as f32 + 0.5) * DETAIL_STRIDE_M + jx;
            let wz = (gz as f32 + 0.5) * DETAIL_STRIDE_M + jz;
            if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h < LANDSCAPE_WATER_Y_M - 48.0 || h > 220.0 {
                continue;
            }
            let r0 = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r1 = (((h0 >> 48) & 0xFFFF) as f32) / 65535.0;
            let yaw = r0 * std::f32::consts::TAU;
            let true_f_biome = sample_biome_at(wx, wz, seed);
            let biome = if matches!(true_f_biome, BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic) {
                true_f_biome
            } else {
                sample_biome_soft_for_flora(wx, wz, h0, seed)
            };
            if matches!(
                biome,
                BiomeId::Badlands | BiomeId::Volcanic
            ) {
                continue;
            }

            // Göl ve deniz içi: yüzey nilüferleri + uzun sallanan yosun ormanları (`SPECIES_KELP`) + renkli mercanlar (`SPECIES_CORAL`)
            if h < LANDSCAPE_WATER_Y_M - 0.20 {
                let depth = LANDSCAPE_WATER_Y_M - h;
                if depth <= 2.6 && !matches!(biome, BiomeId::Tundra | BiomeId::Desert) {
                    let lily_patch = smooth_noise2(wx * 0.055 - 4.3, wz * 0.055 + 6.7, seed ^ 0x1117);
                    let lily_prob = if matches!(biome, BiomeId::Swamp) { 0.48 } else { 0.26 };
                    if lily_patch > 0.58 && r1 < lily_prob {
                        let (lr, lg, lb) = match (h0 >> 24) & 3 {
                            0 => (0.98, 0.72, 0.82), // Pembe lotus
                            1 => (0.98, 0.96, 0.90), // Beyaz nilüfer
                            2 => (0.86, 0.70, 0.96), // Lila lotus
                            _ => (0.98, 0.84, 0.48), // Altın sarı nilüfer
                        };
                        out.entries.push((
                            SPECIES_LILYPAD,
                            FloraInstance {
                                pos_scale: [wx, LANDSCAPE_WATER_Y_M, wz, 1.0],
                                rot_color: [yaw, lr, lg, lb],
                            },
                        ));
                    }
                }
                if depth >= 0.85 && depth <= 48.0 {
                    let kelp_patch =
                        smooth_noise2(wx * 0.042 + 7.1, wz * 0.042 - 5.3, seed ^ 0x4E1B);
                    let seagrass_patch =
                        smooth_noise2(wx * 0.068 + 13.7, wz * 0.068 - 2.9, seed ^ 0x5EA6);
                    let coral_patch =
                        smooth_noise2(wx * 0.055 - 9.2, wz * 0.055 + 4.8, seed ^ 0xC04A);
                    if depth <= 6.0 {
                        // Sığ kuşak (0.85..6.0 m): yemyeşil kıyı yosunları + kısa deniz çayırı + renkli mercan resifleri
                        if kelp_patch > 0.44 && r1 < 0.78 {
                            let max_scale = ((depth - 0.35) / 1.25).clamp(0.7, 2.3);
                            let k_scale = (0.9 + r0 * 1.4).min(max_scale);
                            out.entries.push((
                                SPECIES_KELP,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.0625, wz, k_scale],
                                    rot_color: [
                                        yaw,
                                        0.32 + r1 * 0.18,
                                        1.05 + r0 * 0.18,
                                        0.48 + r1 * 0.16,
                                    ],
                                },
                            ));
                        } else if seagrass_patch > 0.42 && r1 < 0.76 {
                            let sg_scale = 0.24 + r0 * 0.26;
                            out.entries.push((
                                SPECIES_KELP,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.0625, wz, sg_scale],
                                    rot_color: [
                                        yaw,
                                        0.28 + r1 * 0.18,
                                        1.12 + r0 * 0.18,
                                        0.42 + r1 * 0.16,
                                    ],
                                },
                            ));
                        }
                        if depth >= 0.9
                            && !matches!(biome, BiomeId::Tundra)
                            && coral_patch > 0.55
                            && r1 >= 0.42
                        {
                            let cluster_n = if coral_patch > 0.68 { 3usize } else if coral_patch > 0.61 { 2usize } else { 1usize };
                            for ci in 0..cluster_n {
                                let c_ang = yaw + (ci as f32) * 2.15 + r0 * 1.2;
                                let c_rad = if ci == 0 { 0.0 } else { 0.42 + (ci as f32) * 0.22 };
                                let cx = wx + c_ang.cos() * c_rad;
                                let cz = wz + c_ang.sin() * c_rad;
                                let ch = if ci == 0 { h } else { sample_landscape_height_m(cx, cz, seed) };
                                if ch >= LANDSCAPE_WATER_Y_M - 0.5 {
                                    continue;
                                }
                                let (cr, cg, cb) = match ((h0 >> 22) as usize + ci) % 5 {
                                    0 => (0.98, 0.46, 0.58), // Mercan pembe
                                    1 => (0.98, 0.84, 0.24), // Altın sünger sarısı
                                    2 => (0.78, 0.48, 0.98), // Menekşe
                                    3 => (0.98, 0.58, 0.24), // Sıcak turuncu
                                    _ => (0.34, 0.90, 0.88), // Turkuaz mercan
                                };
                                let c_scale = if ci == 0 { 1.0 + r0 * 0.28 } else { 0.72 + r1 * 0.30 };
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, c_scale],
                                        rot_color: [c_ang, cr, cg, cb],
                                    },
                                ));
                            }
                        }
                    } else if depth <= 18.0 {
                        // Orta derinlik (6..18 m): çok gövdeli uzun zümrüt kelp kümeleri + sünger/kaya odakları
                        if kelp_patch > 0.44 && r1 < 0.74 {
                            let stems = 2 + (((h0 >> 18) as usize) % 3); // 2..4 gövde
                            let max_sc = ((depth - 1.2) / 1.375).max(1.2);
                            for si in 0..stems {
                                let s_ang = yaw + (si as f32) * 1.9 + r0 * 0.9;
                                let s_rad = if si == 0 { 0.0 } else { 0.40 + (si as f32) * 0.22 };
                                let sx = wx + s_ang.cos() * s_rad;
                                let sz = wz + s_ang.sin() * s_rad;
                                let sh = if si == 0 { h } else { sample_landscape_height_m(sx, sz, seed) };
                                if sh >= LANDSCAPE_WATER_Y_M - 1.2 {
                                    continue;
                                }
                                let k_scale = (2.4 + ((si as f32 * 0.37 + r0).fract()) * 2.8).min(max_sc);
                                out.entries.push((
                                    SPECIES_KELP,
                                    FloraInstance {
                                        pos_scale: [sx, sh - 0.0625, sz, k_scale],
                                        rot_color: [
                                            s_ang,
                                            0.24 + r1 * 0.16,
                                            0.98 + r0 * 0.20,
                                            0.46 + r1 * 0.16,
                                        ],
                                    },
                                ));
                            }
                        }
                        if !matches!(biome, BiomeId::Tundra) && coral_patch > 0.58 && r1 >= 0.50 {
                            if r0 > 0.78 {
                                out.entries.push((
                                    SPECIES_BOULDER,
                                    FloraInstance {
                                        pos_scale: [wx, h - 0.12, wz, 0.75 + r1 * 0.55],
                                        rot_color: [yaw, 0.62, 0.72, 0.74],
                                    },
                                ));
                            }
                            let cluster_n = if coral_patch > 0.68 { 2usize } else { 1usize };
                            for ci in 0..cluster_n {
                                let c_ang = yaw + (ci as f32) * 2.4 + r1;
                                let c_rad = if ci == 0 { 0.0 } else { 0.52 };
                                let cx = wx + c_ang.cos() * c_rad;
                                let cz = wz + c_ang.sin() * c_rad;
                                let ch = if ci == 0 { h } else { sample_landscape_height_m(cx, cz, seed) };
                                if ch >= LANDSCAPE_WATER_Y_M - 1.0 {
                                    continue;
                                }
                                let (cr, cg, cb) = match ((h0 >> 22) as usize + ci) % 4 {
                                    0 => (0.86, 0.74, 0.24),
                                    1 => (0.84, 0.44, 0.52),
                                    2 => (0.34, 0.78, 0.78),
                                    _ => (0.68, 0.44, 0.86),
                                };
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, 0.9 + r0 * 0.35],
                                        rot_color: [c_ang, cr, cg, cb],
                                    },
                                ));
                            }
                        }
                    } else {
                        // Derin deniz / çukur tabanları (18..48 m): seyrek ama yüksek koyu zeytin/zümrüt kolonlar
                        if kelp_patch > 0.58 && r1 < 0.36 {
                            let stems = 2 + (((h0 >> 16) as usize) % 2); // 2..3 gövde
                            let max_sc = ((depth - 2.5) / 1.375).clamp(4.0, 15.5);
                            for si in 0..stems {
                                let s_ang = yaw + (si as f32) * 2.1 + r0 * 1.1;
                                let s_rad = if si == 0 { 0.0 } else { 0.55 + (si as f32) * 0.30 };
                                let sx = wx + s_ang.cos() * s_rad;
                                let sz = wz + s_ang.sin() * s_rad;
                                let sh = if si == 0 { h } else { sample_landscape_height_m(sx, sz, seed) };
                                if sh >= LANDSCAPE_WATER_Y_M - 3.0 {
                                    continue;
                                }
                                let k_scale = (7.5 + ((si as f32 * 0.41 + r0).fract()) * 7.0).min(max_sc);
                                out.entries.push((
                                    SPECIES_KELP,
                                    FloraInstance {
                                        pos_scale: [sx, sh - 0.0625, sz, k_scale],
                                        rot_color: [
                                            s_ang,
                                            0.42 + r1 * 0.14,
                                            0.68 + r0 * 0.14,
                                            0.46 + r1 * 0.14,
                                        ],
                                    },
                                ));
                            }
                        }
                        if coral_patch > 0.64 && r1 >= 0.68 {
                            out.entries.push((
                                SPECIES_BOULDER,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.16, wz, 1.0 + r0 * 0.65],
                                    rot_color: [yaw, 0.50, 0.62, 0.66],
                                },
                            ));
                            let cx = wx + yaw.cos() * 0.68;
                            let cz = wz + yaw.sin() * 0.68;
                            let ch = sample_landscape_height_m(cx, cz, seed);
                            if ch < LANDSCAPE_WATER_Y_M - 2.0 {
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, 1.05 + r1 * 0.40],
                                        rot_color: [yaw + 1.1, 0.64, 0.58, 0.28],
                                    },
                                ));
                            }
                        }
                    }
                }
                continue;
            }

            let hx = sample_landscape_height_m(wx + 1.2, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 1.2, seed);
            let slope = ((hx - h).abs() + (hz - h).abs()) / 1.2;

            // Kıyı sazlıkları
            if h >= LANDSCAPE_WATER_Y_M - 0.15
                && h <= LANDSCAPE_WATER_Y_M + 1.25
                && slope < 0.46
            {
                let reed_patch = smooth_noise2(wx * 0.045 + 3.1, wz * 0.045 - 8.2, seed ^ 0x5A21);
                let reed_prob = if matches!(biome, BiomeId::Swamp) {
                    0.82
                } else {
                    0.58
                };
                if reed_patch > 0.44 && r1 < reed_prob {
                    out.entries.push((
                        SPECIES_OAK,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.86 + r1 * 0.22, 0.90 + r0 * 0.18, 0.82 + r1 * 0.16],
                        },
                    ));
                }
                continue;
            }

            if matches!(biome, BiomeId::Desert) {
                if h < LANDSCAPE_WATER_Y_M + 0.10 || slope > 0.58 {
                    continue;
                }
                if h <= LANDSCAPE_WATER_Y_M + 2.0 {
                    if r1 < 0.74 {
                        let sp_shore = if r0 > 0.72 && h <= LANDSCAPE_WATER_Y_M + 1.15 {
                            SPECIES_OAK
                        } else if r0 > 0.45 {
                            SPECIES_PINE
                        } else {
                            SPECIES_GRASS
                        };
                        out.entries.push((
                            sp_shore,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.46 + r1 * 0.12, 0.64 + r0 * 0.10, 0.28 + r1 * 0.10],
                            },
                        ));
                    } else if r1 >= 0.74 && r1 < 0.96 {
                        out.entries.push((
                            SPECIES_BUSH,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.48 + r0 * 0.10, 0.64 + r1 * 0.10, 0.28 + r0 * 0.08],
                            },
                        ));
                    }
                } else {
                    let dry_patch =
                        smooth_noise2(wx * 0.032 + 4.1, wz * 0.032 - 8.7, seed ^ 0xD3AD);
                    if dry_patch > 0.58 && r1 > 0.91 {
                        let (br, bg, bb) = if r0 > 0.5 {
                            (0.92, 0.66, 0.34)
                        } else {
                            (0.76, 0.54, 0.28)
                        };
                        out.entries.push((
                            SPECIES_BUSH,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, br, bg, bb],
                            },
                        ));
                    } else if dry_patch > 0.50 && r1 < 0.11 {
                        let (gr, gg, gb) = if r0 > 0.5 {
                            (0.98, 0.70, 0.34)
                        } else {
                            (0.82, 0.58, 0.28)
                        };
                        out.entries.push((
                            SPECIES_GRASS,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, gr, gg, gb],
                            },
                        ));
                    }
                }
                continue;
            }

            if h < LANDSCAPE_WATER_Y_M + 1.25 || slope > 0.58 {
                continue;
            }

            let patch = fbm2(wx * 0.026 + 9.4, wz * 0.026 - 4.7, seed ^ 0x6A55);
            let flower_bed = smooth_noise2(wx * 0.042 - 12.3, wz * 0.042 + 7.9, seed ^ 0xF10E);
            let forest_d = fbm2(wx * 0.0068 - 4.1, wz * 0.0068 + 6.3, seed ^ 0xF0AE);

            // Doğal kümelenmiş canlı kır çiçeği yatakları (papatya, karahindiba, gelincik, lavanta, turuncu/pembe)
            let flower_thresh: f32 = match biome {
                BiomeId::Plains => 0.44,
                BiomeId::Jungle => 0.58,
                BiomeId::TemperateForest | BiomeId::Swamp => 0.66,
                BiomeId::Taiga => 0.82,
                BiomeId::Tundra => 2.0,
                BiomeId::Savanna => 0.94,
                _ => 0.72,
            };
            let in_flower_bed = flower_bed > 0.54;
            let eff_flower_thresh = if in_flower_bed {
                (flower_thresh - 0.26).max(0.28)
            } else {
                flower_thresh + 0.18
            };
            if forest_d < 0.64
                && slope < 0.44
                && h < 120.0
                && patch > 0.30
                && r1 > eff_flower_thresh
            {
                let fl_pick = (h0 >> 24) % 7;
                let (cr, cg, cb) = match fl_pick {
                    0 => (0.98, 0.96, 0.88), // Beyaz papatya
                    1 => (0.98, 0.84, 0.20), // Sarı karahindiba
                    2 => (0.92, 0.24, 0.22), // Kırmızı gelincik
                    3 => (0.48, 0.56, 0.96), // Mavi çan çiçeği
                    4 => (0.76, 0.48, 0.94), // Lavanta / mor kır çiçeği
                    5 => (0.98, 0.56, 0.24), // Sıcak turuncu kadife
                    _ => (0.96, 0.58, 0.76), // Pembe yaban çiçeği
                };
                let sp = if (h0 & (1 << 40)) == 0 {
                    SPECIES_FLOWER
                } else {
                    SPECIES_TULIP_CLUSTER
                };
                let f_scale = 1.0f32;
                out.entries.push((
                    sp,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, f_scale],
                        rot_color: [yaw, cr, cg, cb],
                    },
                ));
                continue;
            }

            // Orman altı ve gölge eğrelti öbekleri
            let fern_n = smooth_noise2(wx * 0.038 + 14.2, wz * 0.038 - 6.1, seed ^ 0xFE41);
            let fern_n_min = if matches!(biome, BiomeId::Taiga) { 0.42 } else { 0.54 };
            let fern_r_min = if matches!(biome, BiomeId::Taiga) { 0.62 } else { 0.74 };
            if forest_d > 0.34 && slope < 0.48 && fern_n > fern_n_min && r1 > fern_r_min && r1 <= 0.88 {
                let (br, bg, bb) = if matches!(biome, BiomeId::Tundra) {
                    (1.10, 1.16, 1.44 + r1 * 0.08)
                } else {
                    (0.82 + r1 * 0.22, 0.88 + r0 * 0.18, 0.80 + r1 * 0.16)
                };
                out.entries.push((
                    SPECIES_BUSH,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, br, bg, bb],
                    },
                ));
                continue;
            }

            // Küçük çakıl taşları
            let pebble_n = smooth_noise2(wx * 0.036 + 5.1, wz * 0.036 - 9.2, seed ^ 0x9EBB);
            if slope < 0.72 && pebble_n > 0.56 && r1 > 0.88 && r1 <= 0.92 {
                out.entries.push((
                    SPECIES_PROP_CACTUS_BASE + 3,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, 0.84 + r0 * 0.16, 0.86 + r0 * 0.14, 0.88 + r0 * 0.12],
                    },
                ));
                continue;
            }

            // Gür 3 boy çayır otu halısı (doğal açıklık patikaları hariç geniş yeşil örtü)
            let grass_prob = match biome {
                BiomeId::Tundra => 0.18,
                BiomeId::Savanna => 0.52,
                BiomeId::Plains => 0.92,
                BiomeId::Jungle => 0.84,
                BiomeId::TemperateForest | BiomeId::Swamp => 0.78,
                _ => 0.70,
            };
            if patch > 0.24 && r1 < grass_prob {
                let meadow_n = smooth_noise2(wx * 0.016 - 7.3, wz * 0.016 + 11.2, seed ^ 0xAEAD);
                let sp_grass = if forest_d < 0.52 && meadow_n > 0.54 {
                    SPECIES_PINE
                } else if meadow_n < 0.42 {
                    SPECIES_BOULDER
                } else {
                    SPECIES_GRASS
                };
                let (gr, gg, gb) = match biome {
                    BiomeId::Plains => (0.94 + r1 * 0.20, 1.04 + r0 * 0.14, 0.76 + r1 * 0.14),
                    BiomeId::Savanna => (1.08 + r1 * 0.12, 0.96 + r0 * 0.10, 0.54 + r1 * 0.10),
                    BiomeId::Tundra => (1.12, 1.18, 1.44 + r1 * 0.08),
                    BiomeId::Taiga => (0.78 + r1 * 0.16, 0.90 + r0 * 0.16, 0.84 + r1 * 0.14),
                    _ => (0.86 + r1 * 0.24, 0.94 + r0 * 0.18, 0.80 + r1 * 0.18),
                };
                let g_scale = 1.0f32;
                out.entries.push((
                    sp_grass,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, g_scale],
                        rot_color: [yaw, gr, gg, gb],
                    },
                ));
            }
        }
    }

    // Katman 1: Uçan ada detay florası (çimen, kır çiçeği, lale kümesi ve gölet nilüferi)
    if mirugeng_voxel::sky_islands::sky_island_column_y_bounds(x0, z0, FLORA_CELL_SIZE_M, seed)
        .is_some()
    {
        use mirugeng_voxel::sky_islands::{sample_sky_island_at, SkyIslandTheme};
        const SKY_DETAIL_STRIDE: f32 = 2.1;
        let dgx0 = (x0 / SKY_DETAIL_STRIDE).floor() as i32;
        let dgx1 = (x1 / SKY_DETAIL_STRIDE).ceil() as i32;
        let dgz0 = (z0 / SKY_DETAIL_STRIDE).floor() as i32;
        let dgz1 = (z1 / SKY_DETAIL_STRIDE).ceil() as i32;
        for gz in dgz0..=dgz1 {
            for gx in dgx0..=dgx1 {
                let h0 = hash2_u64(gx, gz, seed ^ 0x51A7_DE7A);
                let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_DETAIL_STRIDE * 0.82);
                let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_DETAIL_STRIDE * 0.82);
                let wx = (gx as f32 + 0.5) * SKY_DETAIL_STRIDE + jx;
                let wz = (gz as f32 + 0.5) * SKY_DETAIL_STRIDE + jz;
                if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                    continue;
                }
                let Some(sky) = sample_sky_island_at(wx, wz, seed) else {
                    continue;
                };
                let r = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
                let yaw = (((h0 >> 48) & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                if let Some(wy_s) = sky.water_y {
                    if sky.has_solid && r < 0.06 {
                        out.entries.push((
                            SPECIES_LILYPAD,
                            FloraInstance {
                                pos_scale: [wx, wy_s + 0.02, wz, 0.9 + r * 3.0],
                                rot_color: [yaw, 0.88, 1.0, 0.88],
                            },
                        ));
                    }
                    continue;
                }
                if !sky.has_solid
                    || sky.center_dist01 >= 0.88
                    || matches!(
                        sky.theme,
                        SkyIslandTheme::AlpineSnow
                            | SkyIslandTheme::DesertMesa
                            | SkyIslandTheme::VolcanicAsh
                    )
                {
                    continue;
                }
                if r < 0.42 {
                    out.entries.push((
                        SPECIES_GRASS,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.90, 1.04, 0.84],
                        },
                    ));
                } else if r < 0.50 {
                    out.entries.push((
                        SPECIES_FLOWER,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 1.0, 0.96, 0.88],
                        },
                    ));
                } else if r < 0.53 {
                    out.entries.push((
                        SPECIES_TULIP_CLUSTER,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 1.0, 0.88, 0.92],
                        },
                    ));
                }
            }
        }
    }

    out
}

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
                    if cdist < 3 {
                        continue;
                    }
                } else if (SPECIES_TREE_BASE..SPECIES_PROP_BASE).contains(&sp) {
                    let lod_i = (sp - SPECIES_TREE_BASE) % TREE_LOD_COUNT;
                    let max_cd = match lod_i {
                        0 => 1,
                        1 => 2,
                        _ => 9,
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
