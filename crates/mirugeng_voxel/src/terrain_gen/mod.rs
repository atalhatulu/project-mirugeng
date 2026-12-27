//! 12.5 cm / 50 cm / 2.0 m micro-voxel arazi, mağara, ağaç ve biyom objesi chunk üretimi.

mod column_cache;
#[cfg(test)]
mod tests;

use column_cache::get_or_compute_column_map;

use crate::biome_gen::BiomeId;
use crate::greedy_mesher::{PaddedChunk, GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M, PADDED_SIZE};
use crate::material;
use crate::terrain_noise::{fbm2, hash2_seed, sample_planet_climate, vnoise2};

#[inline]
fn smooth_noise_2d(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let n00 = hash2_seed(ix, iz, seed);
    let n10 = hash2_seed(ix + 1, iz, seed);
    let n01 = hash2_seed(ix, iz + 1, seed);
    let n11 = hash2_seed(ix + 1, iz + 1, seed);
    let nx0 = n00 + (n10 - n00) * ux;
    let nx1 = n01 + (n11 - n01) * ux;
    nx0 + (nx1 - nx0) * uz
}

/// Çimen / kaya / kar sınırlarında kare ızgara olmadan organik, kıvrımlı doğal geçiş gürültüsü (`-1.0 .. +1.0`).
#[inline]
fn organic_edge_noise(wx: f32, wz: f32, seed: u64) -> f32 {
    let n0 = smooth_noise_2d(wx * 0.045, wz * 0.045, seed);
    let n1 = smooth_noise_2d(wx * 0.18 + 13.7, wz * 0.18 - 9.3, seed ^ 0x9E37_79B9);
    let n2 = smooth_noise_2d(wx * 0.72 - 5.1, wz * 0.72 + 17.9, seed ^ 0x517C_C1B7);
    (n0 * 0.58 + n1 * 0.28 + n2 * 0.14) * 2.0 - 1.0
}

/// Bir `(cx, cy, cz)` chunk'ını verilen `voxel_m` ölçeğinde üretir (yakın 12.5cm + orta 50cm + uzak 2m).
pub fn generate_landscape_chunk(
    cx: i32,
    cy: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
    detail_flora: bool,
) -> PaddedChunk {
    generate_landscape_chunk_ex(cx, cy, cz, voxel_m, seed, detail_flora, false, true)
}

pub fn generate_landscape_chunk_ex(
    cx: i32,
    cy: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
    detail_flora: bool,
    fill_underground_stone: bool,
    caves_allowed: bool,
) -> PaddedChunk {
    generate_landscape_chunk_with_seabed_cull(
        cx,
        cy,
        cz,
        voxel_m,
        seed,
        detail_flora,
        fill_underground_stone,
        caves_allowed,
        f32::NEG_INFINITY,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn generate_landscape_chunk_for_stream(
    cx: i32,
    cy: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
    detail_flora: bool,
    fill_underground_stone: bool,
    caves_allowed: bool,
) -> PaddedChunk {
    generate_landscape_chunk_impl(
        cx,
        cy,
        cz,
        voxel_m,
        seed,
        detail_flora,
        fill_underground_stone,
        caves_allowed,
        f32::NEG_INFINITY,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn generate_landscape_chunk_with_seabed_cull(
    cx: i32,
    cy: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
    detail_flora: bool,
    fill_underground_stone: bool,
    caves_allowed: bool,
    seabed_cull_y: f32,
) -> PaddedChunk {
    generate_landscape_chunk_impl(
        cx,
        cy,
        cz,
        voxel_m,
        seed,
        detail_flora,
        fill_underground_stone,
        caves_allowed,
        seabed_cull_y,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn generate_landscape_chunk_impl(
    cx: i32,
    cy: i32,
    cz: i32,
    voxel_m: f32,
    seed: u64,
    detail_flora: bool,
    fill_underground_stone: bool,
    caves_allowed: bool,
    seabed_cull_y: f32,
    mesh_only: bool,
) -> PaddedChunk {
    let mut chunk = PaddedChunk::new_empty();
    let chunk_m = GREEDY_CHUNK_SIZE as f32 * voxel_m;
    let base_x = cx as f32 * chunk_m;
    let base_y = cy as f32 * chunk_m;
    let base_z = cz as f32 * chunk_m;

    // 1. Önce 34x34 yükseklik, nehir ve yerel su haritasını tüm worker'lar arasında paylaşımlı
    // önbellekten sıfır kopya (`Arc`) ile al; tamamen hava veya yeraltı chunk'larını erken atla!
    let col = get_or_compute_column_map(cx, cz, voxel_m, seed);
    let heights = &col.heights;
    let slopes = &col.slopes;
    let river_factors = &col.river_factors;
    let water_ys = &col.water_ys;
    let (max_h, min_h, nbr_min_h, max_water_y, min_water_y) = (
        col.max_h,
        col.min_h,
        col.nbr_min_h,
        col.max_water_y,
        col.min_water_y,
    );

    let sky_margin = voxel_m * 2.0;
    let sky_bounds = crate::sky_islands::sky_island_column_y_bounds(
        base_x - voxel_m,
        base_z - voxel_m,
        chunk_m + voxel_m * 2.0,
        seed,
    );
    let in_sky_band = sky_bounds
        .is_some_and(|(smin, smax)| base_y + chunk_m + voxel_m >= smin && base_y - voxel_m <= smax);
    // Tamamen gökyüzünde (hava) VEYA tüm komşularıyla birlikte yerin altında gömülü chunk'ları erken atla
    if base_y > max_h.max(max_water_y) + sky_margin && !in_sky_band {
        return chunk;
    }
    // Tamamen manto kabuğu altındaki chunk'ları sıfır üçgenle doldur
    if !in_sky_band && base_y + chunk_m <= crate::caves::MANTLE_CRUST_TOP_Y_M {
        return PaddedChunk::new_filled(material::MANTLE_CRUST);
    }
    let is_below_skipped = |top_y: f32| -> bool { top_y < nbr_min_h - voxel_m * 2.5 };
    let underground_skip = is_below_skipped(base_y + chunk_m);
    if underground_skip && !in_sky_band {
        if !caves_allowed {
            return if fill_underground_stone {
                PaddedChunk::new_filled(material::STONE)
            } else {
                chunk
            };
        }
        if mesh_only
            && crate::caves::chunk_has_no_caves_conservative(
                base_x, base_y, base_z, chunk_m, voxel_m, seed,
            )
        {
            return PaddedChunk::new_filled(material::STONE);
        }
    }
    if seabed_cull_y.is_finite()
        && !in_sky_band
        && max_h < seabed_cull_y
        && base_y + chunk_m < LANDSCAPE_WATER_Y_M - voxel_m
    {
        if base_y + chunk_m <= seabed_cull_y - voxel_m {
            return PaddedChunk::new_filled(material::STONE);
        }
        return chunk;
    }
    // Alttaki chunk atlandıysa (veya taban dışıysa), bu chunk'ın en alt yüzeyini (-Y) kapat ki
    // yeraltından yukarı bakınca dağların içi tek taraflı saydam görünüp gökyüzü sızdırmasın!
    let seal_bottom = !fill_underground_stone && !caves_allowed && is_below_skipped(base_y);
    let _ = (min_h, min_water_y, detail_flora);

    // 2. Saf arazi, kaya katmanları, sahil ve su
    if base_y - voxel_m <= max_h.max(max_water_y) {
        // LOD 0..5 (<= 2 m): iklim alanını dünya hizalı 3x3 köşeden (komşu padding dahil sıfır ekstrapolasyon)
        // örnekleyip bilineer ara değerle + `sample_planet_climate` ile birebir aynı yükseklik soğutmasını uygula.
        let is_island_mode = crate::terrain_noise::active_world_gen_config().is_island_mode();
        let use_corner_climate = voxel_m <= 2.05;
        let corner_clim = if use_corner_climate {
            let wx_pts = [
                base_x - (GREEDY_CHUNK_SIZE as f32 - 0.5) * voxel_m,
                base_x + 0.5 * voxel_m,
                base_x + (GREEDY_CHUNK_SIZE as f32 + 0.5) * voxel_m,
            ];
            let wz_pts = [
                base_z - (GREEDY_CHUNK_SIZE as f32 - 0.5) * voxel_m,
                base_z + 0.5 * voxel_m,
                base_z + (GREEDY_CHUNK_SIZE as f32 + 0.5) * voxel_m,
            ];
            let mut grid = [(0.0f32, 0.0f32, 0.0f32); 9];
            for gz in 0..3 {
                for gx in 0..3 {
                    let c = sample_planet_climate(wx_pts[gx], wz_pts[gz], LANDSCAPE_WATER_Y_M, seed);
                    grid[gx + gz * 3] = (c.0, c.1, c.2);
                }
            }
            grid
        } else {
            [(0.0, 0.0, 0.0); 9]
        };
        // LOD 6/7 (4 m / 8 m): 34x34 = 1,156 yerine dünya-hizalı 6x6 = 36 düğüm (8 hücre adımlı)
        // iklim örneklemesi + aynı yükseklik soğutması (32x daha az iklim gürültüsü, sıfır dikiş).
        let coarse_clim = if !use_corner_climate {
            let mut grid = [(0.0f32, 0.0f32, 0.0f32); 36];
            for gz in 0..6 {
                let wz_k = base_z + ((gz as f32) * 8.0 - 7.5) * voxel_m;
                for gx in 0..6 {
                    let wx_k = base_x + ((gx as f32) * 8.0 - 7.5) * voxel_m;
                    let c = sample_planet_climate(wx_k, wz_k, LANDSCAPE_WATER_Y_M, seed);
                    grid[gx + gz * 6] = (c.0, c.1, c.2);
                }
            }
            grid
        } else {
            [(0.0, 0.0, 0.0); 36]
        };
        let inv_chunk_cells = 1.0 / GREEDY_CHUNK_SIZE as f32;

        for lz in 0..PADDED_SIZE {
            let wz = base_z + (lz as f32 - 0.5) * voxel_m;
            let (cz_cell, tz_c) = if lz == 0 {
                (0usize, (GREEDY_CHUNK_SIZE - 1) as f32 * inv_chunk_cells)
            } else {
                (1usize, (lz - 1) as f32 * inv_chunk_cells)
            };
            let (cz_co, tz_co) = if lz == 0 {
                (0usize, 7.0f32 / 8.0)
            } else {
                let rel = lz - 1;
                (1 + (rel / 8).min(3), if rel >= 32 { 1.0 } else { (rel % 8) as f32 * 0.125 })
            };
            for lx in 0..PADDED_SIZE {
                let wx = base_x + (lx as f32 - 0.5) * voxel_m;
                let col_idx = lx + lz * PADDED_SIZE;
                let surf_h = heights[col_idx];
                let local_water_y = water_ys[col_idx];
                let col_top = surf_h.max(local_water_y);
                if base_y - voxel_m > col_top {
                    continue;
                }
                if seabed_cull_y.is_finite()
                    && local_water_y <= LANDSCAPE_WATER_Y_M + 0.5
                    && surf_h < seabed_cull_y
                {
                    let max_ly_w = (((local_water_y - base_y) / voxel_m + 0.5).floor() as isize + 1)
                        .clamp(0, PADDED_SIZE as isize - 1) as usize;
                    for ly in 0..=max_ly_w {
                        let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                        if wy <= seabed_cull_y {
                            chunk.set(lx, ly, lz, material::STONE);
                        } else if wy <= local_water_y {
                            chunk.set(lx, ly, lz, material::WATER);
                        }
                    }
                    continue;
                }

                // Yerel eğim (sınır dahil tam dünya-hizalı eğim: dik uçurumlarda çimen yerine katmanlı kaya çıkar!)
                let slope = slopes[col_idx];

                let (lat_base, tb, moist) = if use_corner_climate {
                    let (cx_cell, tx_c) = if lx == 0 {
                        (0usize, (GREEDY_CHUNK_SIZE - 1) as f32 * inv_chunk_cells)
                    } else {
                        (1usize, (lx - 1) as f32 * inv_chunk_cells)
                    };
                    let c00 = corner_clim[cx_cell + cz_cell * 3];
                    let c10 = corner_clim[(cx_cell + 1) + cz_cell * 3];
                    let c01 = corner_clim[cx_cell + (cz_cell + 1) * 3];
                    let c11 = corner_clim[(cx_cell + 1) + (cz_cell + 1) * 3];

                    let lat0 = c00.0 + (c10.0 - c00.0) * tx_c;
                    let lat1 = c01.0 + (c11.0 - c01.0) * tx_c;
                    let lat_base = (lat0 + (lat1 - lat0) * tz_c).clamp(0.0, 1.0);
                    let tb0 = c00.1 + (c10.1 - c00.1) * tx_c;
                    let tb1 = c01.1 + (c11.1 - c01.1) * tx_c;
                    let tb = tb0 + (tb1 - tb0) * tz_c;
                    let m0 = c00.2 + (c10.2 - c00.2) * tx_c;
                    let m1 = c01.2 + (c11.2 - c01.2) * tx_c;
                    let moist = (m0 + (m1 - m0) * tz_c).clamp(0.0, 1.0);
                    (lat_base, tb, moist)
                } else {
                    let (cx_co, tx_co) = if lx == 0 {
                        (0usize, 7.0f32 / 8.0)
                    } else {
                        let rel = lx - 1;
                        (1 + (rel / 8).min(3), if rel >= 32 { 1.0 } else { (rel % 8) as f32 * 0.125 })
                    };
                    let c00 = coarse_clim[cx_co + cz_co * 6];
                    let c10 = coarse_clim[(cx_co + 1) + cz_co * 6];
                    let c01 = coarse_clim[cx_co + (cz_co + 1) * 6];
                    let c11 = coarse_clim[(cx_co + 1) + (cz_co + 1) * 6];

                    let lat0 = c00.0 + (c10.0 - c00.0) * tx_co;
                    let lat1 = c01.0 + (c11.0 - c01.0) * tx_co;
                    let lat_base = (lat0 + (lat1 - lat0) * tz_co).clamp(0.0, 1.0);
                    let tb0 = c00.1 + (c10.1 - c00.1) * tx_co;
                    let tb1 = c01.1 + (c11.1 - c01.1) * tx_co;
                    let tb = tb0 + (tb1 - tb0) * tz_co;
                    let m0 = c00.2 + (c10.2 - c00.2) * tx_co;
                    let m1 = c01.2 + (c11.2 - c01.2) * tx_co;
                    let moist = (m0 + (m1 - m0) * tz_co).clamp(0.0, 1.0);
                    (lat_base, tb, moist)
                };
                let (abs_lat_c, temp_c) = if !is_island_mode && surf_h > 105.0 {
                    let alt_cool = ((surf_h - 105.0) / 150.0).clamp(0.0, 0.32);
                    let r = wx.hypot(wz);
                    let spawn_damp = if r < 180.0 {
                        let s = ((r - 180.0) / (90.0 - 180.0)).clamp(0.0, 1.0);
                        1.0 - s * s * (3.0 - 2.0 * s)
                    } else {
                        1.0
                    };
                    let t_cooled = (tb - alt_cool * spawn_damp).clamp(0.02, 0.96);
                    let l_cooled = (lat_base + (tb - t_cooled)).clamp(0.04, 0.96);
                    (l_cooled, t_cooled)
                } else {
                    (lat_base, tb)
                };
                let moist_c = moist;
                let biome_c =
                    crate::biome_gen::classify_biome_dithered(abs_lat_c, temp_c, moist_c, wx, wz, seed);
                let btw = crate::biome_gen::biome_transition_weights(abs_lat_c, temp_c, moist_c);
                let eco_n =
                    organic_edge_noise(wx * 1.15 + 17.3, wz * 1.15 - 23.1, seed ^ 0xEC07) * 0.5
                        + 0.5;
                let river_f = river_factors[lx + lz * PADDED_SIZE];
                let is_polar_ice_c = abs_lat_c > 0.955 || (abs_lat_c > 0.88 && temp_c < 0.14);
                let shore_edge_n = if is_island_mode && surf_h <= local_water_y + 4.0 && surf_h >= local_water_y - 4.5 {
                    organic_edge_noise(wx, wz, seed ^ 0x540E)
                } else {
                    0.0
                };
                let is_high_lake_shore =
                    local_water_y > LANDSCAPE_WATER_Y_M + 0.5 && surf_h <= local_water_y + 1.5;
                // Gerçekçi kıyı şeridi (cetvel gibi sabit kum/çakıl bantları yok!):
                // - Kum yalnızca alçak ve yumuşak eğimli koylarda (slope < 0.44) organik yükseklikte birikir.
                // - Orta eğimli kıyı ve dere yataklarında ıslak çakıl / yosunlu taş / toprak karışır.
                // - Dik kayalık kıyılarda (slope >= 0.65) kaya doğrudan suya iner.
                let beach_top_off = if is_island_mode {
                    1.55 + shore_edge_n * 1.05
                } else {
                    2.5
                };
                let river_top_off = if is_island_mode {
                    0.75 + shore_edge_n * 0.65
                } else {
                    1.5
                };
                let is_river_bed =
                    (river_f > 0.34 && surf_h <= local_water_y + river_top_off && slope < 0.68)
                        || is_high_lake_shore;
                let is_coastal_beach_raw = !is_river_bed
                    && local_water_y <= LANDSCAPE_WATER_Y_M + 0.5
                    && biome_c != BiomeId::Tundra
                    && !is_polar_ice_c
                    && surf_h >= local_water_y - 3.5
                    && surf_h <= local_water_y + beach_top_off
                    && (!is_island_mode || slope < 0.44 + shore_edge_n * 0.12);
                let is_coastal_beach = is_coastal_beach_raw
                    && biome_c != BiomeId::Volcanic
                    && biome_c != BiomeId::Swamp
                    && biome_c != BiomeId::Taiga;
                let is_rocky_shore = is_island_mode
                    && !is_coastal_beach
                    && !is_river_bed
                    && surf_h >= local_water_y - 3.5
                    && surf_h <= local_water_y + 1.35 + shore_edge_n * 0.75
                    && slope < 0.85;
                let surf_thick = if voxel_m >= 16.0 {
                    voxel_m * 0.7
                } else {
                    voxel_m * 1.35
                };
                let rock_moss_patch = vnoise2(wx * 0.045, wz * 0.045, seed ^ 0x4B1D) * 2.0 - 1.0;
                let lake_rim_soft = local_water_y > LANDSCAPE_WATER_Y_M + 0.5
                    && !is_river_bed
                    && surf_h > local_water_y
                    && surf_h <= local_water_y + 6.0 + rock_moss_patch * 2.0
                    && slope < 1.0;
                let col_in_cave_entrance = if caves_allowed && voxel_m <= 0.55 {
                    crate::caves::column_is_cave_entrance(wx, wz, surf_h, local_water_y, seed)
                } else {
                    false
                };
                let col_deepslate_y = crate::caves::column_deepslate_y(wx, wz, seed);
                let (
                    island_slope_thresh,
                    island_grass_max_h,
                    island_snow_h,
                    island_snow_macro_n,
                    island_snow_ledge_n,
                    island_rock_var_n,
                ) = if is_island_mode {
                    let snow_macro_n = organic_edge_noise(wx, wz, seed ^ 0x5A0A);
                    let (snow_ledge_n, rock_var_n) = if surf_h > 112.0 {
                        (
                            organic_edge_noise(wx * 2.1 + 31.4, wz * 2.1 - 19.7, seed ^ 0x5A0B),
                            organic_edge_noise(wx * 1.4 - 11.2, wz * 1.4 + 23.8, seed ^ 0x5A0C),
                        )
                    } else {
                        (0.0, 0.0)
                    };
                    (
                        0.92 + organic_edge_noise(wx, wz, seed ^ 0x510E) * 0.16,
                        195.0 + organic_edge_noise(wx, wz, seed ^ 0x510F) * 16.0,
                        215.0 + snow_macro_n * 18.0 + slope * 14.0,
                        snow_macro_n,
                        snow_ledge_n,
                        rock_var_n,
                    )
                } else {
                    (1.48, 440.0, 440.0, 0.0, 0.0, 0.0)
                };
                let max_ly = (((col_top - base_y) / voxel_m + 0.5).floor() as isize + 1)
                    .clamp(0, PADDED_SIZE as isize - 1) as usize;
                let min_ly = if seal_bottom { 1usize } else { 0usize };
                for ly in min_ly..=max_ly {
                    let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                    if wy <= surf_h {
                        if crate::caves::is_mantle_crust(wx, wy, wz, seed) {
                            chunk.set(lx, ly, lz, material::MANTLE_CRUST);
                            continue;
                        }
                        if caves_allowed
                            && voxel_m <= 0.55
                            && crate::caves::is_cave_air_with_entrance(
                                wx,
                                wy,
                                wz,
                                surf_h,
                                local_water_y,
                                col_in_cave_entrance,
                                seed,
                            )
                        {
                            if voxel_m <= 0.26 {
                                let deco = crate::caves::sample_cave_interior_voxel(
                                    wx,
                                    wy,
                                    wz,
                                    surf_h,
                                    local_water_y,
                                    seed,
                                );
                                if deco != material::AIR {
                                    chunk.set(lx, ly, lz, deco);
                                }
                            }
                            continue;
                        }
                        let depth = surf_h - wy;
                        let mat = if surf_h < local_water_y - 0.35 && depth < 2.2 {
                            let bed_n = vnoise2(wx * 0.055 + 9.2, wz * 0.055 - 14.7, seed ^ 0x4B2E)
                                * 2.0
                                - 1.0;
                            let bed_patch = (bed_n + rock_moss_patch * 0.85) * 0.5;
                            if bed_patch > 0.20 {
                                material::SAND
                            } else if bed_patch < -0.20 {
                                material::DIRT
                            } else {
                                material::WET_GRAVEL
                            }
                        } else if biome_c == BiomeId::Tundra
                            && surf_h >= local_water_y - 0.30
                            && surf_h <= local_water_y + 1.40
                            && slope < 0.85
                            && depth < 1.2
                        {
                            material::PACKED_ICE
                        } else if biome_c == BiomeId::Tundra
                            && slope < 1.25
                            && depth < surf_thick.max(2.4)
                        {
                            material::SNOW
                        } else if biome_c == BiomeId::Tundra
                            && slope >= 1.25
                            && slope < 2.15
                            && surf_h > local_water_y + 20.0
                            && depth < 2.4
                        {
                            let gl_c = (vnoise2(
                                wx * 0.016 + 2.3,
                                wz * 0.016 - 4.1,
                                seed ^ 0x61AC_1E01,
                            ) - 0.5)
                                .abs();
                            if gl_c < 0.016 {
                                material::ICE_CORE
                            } else if gl_c < 0.048 {
                                material::PACKED_ICE
                            } else {
                                material::STONE
                            }
                        } else if biome_c == BiomeId::Tundra
                            && slope >= if voxel_m >= 0.5 { 1.65 } else { 1.45 }
                            && depth < surf_thick.max(2.6)
                        {
                            material::STONE
                        } else if !matches!(
                            biome_c,
                            BiomeId::Volcanic
                                | BiomeId::Desert
                                | BiomeId::Badlands
                                | BiomeId::Savanna
                                | BiomeId::Jungle
                                | BiomeId::Swamp
                                | BiomeId::Mediterranean
                                | BiomeId::Cappadocia
                        ) && (temp_c < 0.11 || abs_lat_c > 0.955)
                            && slope < 1.85
                            && depth < 3.5
                        {
                            material::SNOW
                        } else if btw.snow_t > 0.03
                            && !matches!(
                                biome_c,
                                BiomeId::Volcanic
                                    | BiomeId::Desert
                                    | BiomeId::Badlands
                                    | BiomeId::Savanna
                                    | BiomeId::Jungle
                                    | BiomeId::Swamp
                                    | BiomeId::Mediterranean
                                    | BiomeId::Cappadocia
                            )
                            && slope < 1.55
                            && depth < surf_thick.max(2.2)
                            && (eco_n + rock_moss_patch * 0.12 < btw.snow_t * 0.92
                                || (eco_n + rock_moss_patch * 0.12 < (btw.snow_t * 1.35).min(0.95)
                                    && temp_c < 0.30))
                        {
                            if eco_n + rock_moss_patch * 0.12 < btw.snow_t * 0.92 {
                                if (slope > 0.85 && rock_moss_patch < -0.25) || slope > 1.15 {
                                    material::TUNDRA_GROUND
                                } else {
                                    material::SNOW
                                }
                            } else {
                                material::TUNDRA_GROUND
                            }
                        } else if is_river_bed && depth < 2.2 {
                            if biome_c == BiomeId::Volcanic {
                                material::VOLCANIC_SAND
                            } else if biome_c == BiomeId::Badlands {
                                material::RED_SANDSTONE
                            } else if (moist_c > 0.42 && rock_moss_patch > 0.20)
                                || biome_c == BiomeId::Swamp
                            {
                                material::MOSS_STONE
                            } else {
                                material::WET_GRAVEL
                            }
                        } else if surf_h < local_water_y - 3.5 {
                            let w_depth = local_water_y - surf_h;
                            let bed_n = vnoise2(wx * 0.055 + 9.2, wz * 0.055 - 14.7, seed ^ 0x4B2E)
                                * 2.0
                                - 1.0;
                            let bed_patch = (bed_n + rock_moss_patch * 0.85) * 0.5;
                            if biome_c == BiomeId::Volcanic {
                                if depth < 1.2 && bed_patch > 0.10 {
                                    material::VOLCANIC_SAND
                                } else {
                                    material::BASALT
                                }
                            } else if depth < 1.5 && w_depth < 11.0 {
                                // Sığ-orta su altı: açık kumluk + yosunlu resif kayası + ıslak çakıl yamaları
                                if bed_patch > 0.22 {
                                    material::SAND
                                } else if bed_patch < -0.18 {
                                    material::MOSS_STONE
                                } else {
                                    material::WET_GRAVEL
                                }
                            } else if depth < 1.3 && w_depth < 20.0 {
                                if bed_patch > 0.25 {
                                    material::WET_GRAVEL
                                } else if bed_patch < -0.25 {
                                    material::MOSS_STONE
                                } else {
                                    material::STONE
                                }
                            } else if wy < 42.0 || surf_h < 40.0 {
                                material::BASALT
                            } else {
                                material::STONE
                            }
                        } else if biome_c == BiomeId::Volcanic {
                            let lw_x = (fbm2(
                                wx * 0.008 + 3.1,
                                wz * 0.008 - 5.4,
                                seed ^ 0x1A7A_0001,
                                2,
                            ) - 0.5)
                                * 42.0;
                            let lw_z = (fbm2(
                                wx * 0.008 - 4.7,
                                wz * 0.008 + 6.2,
                                seed ^ 0x1A7A_0002,
                                2,
                            ) - 0.5)
                                * 42.0;
                            let river_contour = (fbm2(
                                (wx + lw_x) * 0.0052,
                                (wz + lw_z) * 0.0052,
                                seed ^ 0x1A7A_1001,
                                2,
                            ) - 0.5)
                                .abs();
                            let in_lava_river = river_contour < 0.024
                                && depth < 1.8
                                && surf_h > local_water_y - 0.2;
                            let in_caldera_pool = surf_h > local_water_y + 32.0
                                && slope < 0.45
                                && river_contour < 0.085
                                && depth < 1.8;
                            let in_lowland_lake = surf_h > local_water_y + 1.0
                                && surf_h < local_water_y + 6.0
                                && slope < 0.35
                                && river_contour < 0.055
                                && depth < 1.8;
                            if in_lava_river || in_caldera_pool || in_lowland_lake {
                                if voxel_m <= 0.5 && surf_h > local_water_y + 0.8 {
                                    if depth < 0.55 {
                                        material::AIR
                                    } else if depth < 1.35 {
                                        material::LAVA
                                    } else {
                                        material::DEEPSLATE
                                    }
                                } else if depth < 1.0 {
                                    material::LAVA
                                } else {
                                    material::DEEPSLATE
                                }
                            } else if river_contour < 0.055 && depth < 1.8 {
                                material::DEEPSLATE
                            } else if depth < surf_thick
                                && slope < 1.05
                                && (is_coastal_beach_raw
                                    || (slope < 0.45 && rock_moss_patch > -0.10))
                            {
                                material::VOLCANIC_SAND
                            } else {
                                material::BASALT
                            }
                        } else if biome_c == BiomeId::Desert
                            && surf_h >= local_water_y - 0.15
                            && surf_h <= local_water_y + 1.35
                            && slope < 0.48
                            && rock_moss_patch > -0.05
                            && depth < 1.2
                        {
                            material::GRASS
                        } else if (biome_c == BiomeId::Desert || is_coastal_beach)
                            && slope < 1.30
                            && depth < 2.6
                        {
                            if is_island_mode
                                && biome_c != BiomeId::Desert
                                && (shore_edge_n < -0.32 || slope > 0.34)
                            {
                                material::WET_GRAVEL
                            } else if biome_c == BiomeId::Desert && slope >= 1.05 {
                                material::RED_SANDSTONE
                            } else if biome_c == BiomeId::Badlands {
                                if rock_moss_patch > 0.22 {
                                    material::SAND
                                } else if rock_moss_patch < -0.18 {
                                    material::DIRT
                                } else {
                                    material::RED_SANDSTONE
                                }
                            } else {
                                material::SAND
                            }
                        } else if is_rocky_shore && depth < 1.8 {
                            // Orta eğimli Alp kıyısı: düz kum bandı yerine doğal çakıl, yosunlu kaya ve taş geçişi
                            if surf_h < local_water_y + 0.35 + shore_edge_n * 0.30 {
                                if shore_edge_n > 0.18 {
                                    material::SAND
                                } else {
                                    material::WET_GRAVEL
                                }
                            } else if shore_edge_n > 0.25 && slope < 0.62 {
                                material::MOSS_STONE
                            } else if slope < 0.56 && shore_edge_n < -0.15 {
                                material::DIRT
                            } else {
                                material::STONE
                            }
                        } else if biome_c == BiomeId::Swamp
                            && is_coastal_beach_raw
                            && slope < 1.15
                            && depth < 2.0
                        {
                            if rock_moss_patch > 0.05 {
                                material::MOSS_TURF
                            } else {
                                material::WET_GRAVEL
                            }
                        } else if lake_rim_soft && depth < 1.8 && surf_h < local_water_y + 2.2 {
                            if rock_moss_patch > 0.25 {
                                material::MOSS_STONE
                            } else if rock_moss_patch < -0.2 {
                                material::DIRT
                            } else {
                                material::WET_GRAVEL
                            }
                        } else if (slope > island_slope_thresh && !(lake_rim_soft && slope < 0.9))
                            || surf_h > island_grass_max_h
                            || depth > surf_thick.max(2.0)
                        {
                            if is_island_mode {
                                // Doğal Alp dağı katmanlaşması (0 kare sınır, 0 zebra şeridi):
                                // - Yüksek, az eğimli sırt/çanaklarda kar örtüsü
                                // - Dik ve sarp kaya yüzeylerinde raflara/çatlaklara tutunan organik serpme kar tozu
                                // - Çok dik/kırık uçurumlarda koyu Alp bazaltı ve açık granit kontrastı
                                let alt_t = ((surf_h - 195.0) / 110.0).clamp(0.0, 1.0);
                                let blanket_slope_max = 0.88
                                    + alt_t * 0.28
                                    + island_snow_macro_n * 0.14
                                    + island_snow_ledge_n * 0.12;
                                let dust_slope_max =
                                    1.15 + alt_t * 0.58 + island_snow_ledge_n * 0.22;
                                let is_snow_blanket =
                                    surf_h > island_snow_h && slope < blanket_slope_max && depth < 1.8;
                                let is_snow_dusted = !is_snow_blanket
                                    && surf_h > island_snow_h + 6.0
                                    && slope < dust_slope_max
                                    && depth < 1.15
                                    && {
                                        let ledge_band = (wy * 0.22
                                            + island_snow_macro_n * 3.2
                                            + island_snow_ledge_n * 2.4)
                                            .sin();
                                        let dust_score = island_snow_ledge_n * 0.65
                                            + ledge_band * 0.35
                                            + alt_t * 0.30
                                            - (slope - 0.85).max(0.0) * 0.45;
                                        dust_score > 0.28
                                    };
                                if is_snow_blanket || is_snow_dusted {
                                    material::SNOW
                                } else if wy < 46.0
                                    || slope > 1.48 - island_rock_var_n * 0.24
                                    || (surf_h > 155.0
                                        && slope > 1.05
                                        && island_rock_var_n > 0.42)
                                {
                                    material::BASALT
                                } else {
                                    material::STONE
                                }
                            } else {
                                let strata = (wy * 0.11 + (wx * 0.021 - wz * 0.017) + rock_moss_patch * 2.1).sin()
                                    * 0.65
                                    + rock_moss_patch * 0.55;
                                let is_canyon_wall = slope > 1.35
                                    && surf_h < 185.0
                                    && depth < 28.0
                                    && (biome_c == BiomeId::Badlands
                                        || biome_c == BiomeId::Savanna
                                        || biome_c == BiomeId::Desert
                                        || (river_f > 0.25 && btw.arid_t > 0.06));
                                if (biome_c == BiomeId::Badlands && surf_h < 420.0 && depth < 24.0)
                                    || is_canyon_wall
                                {
                                    let band_y =
                                        wy * 0.42 + (wx * 0.012 + wz * 0.012).sin() * 1.4;
                                    let band = band_y.sin() * 2.2 + (wy * 0.13).cos() * 1.2;
                                    if band > 2.45 {
                                        if biome_c == BiomeId::Desert {
                                            material::RED_SANDSTONE
                                        } else {
                                            material::BASALT
                                        }
                                    } else if band > 1.70 {
                                        material::SAND
                                    } else if band < -1.35 {
                                        if biome_c == BiomeId::Desert {
                                            material::DRIPSTONE
                                        } else {
                                            material::DIRT
                                        }
                                    } else if band < 0.2
                                        && is_canyon_wall
                                        && biome_c != BiomeId::Badlands
                                    {
                                        if biome_c == BiomeId::Desert {
                                            material::DRIPSTONE
                                        } else {
                                            material::STONE
                                        }
                                    } else {
                                        material::RED_SANDSTONE
                                    }
                                } else if biome_c == BiomeId::Cappadocia {
                                    if surf_h > local_water_y + 22.0 && depth < 1.0 && slope < 1.05 {
                                        material::BASALT
                                    } else if surf_h > local_water_y + 18.0 && depth < 2.2 && slope < 1.05 {
                                        material::DIRT
                                    } else if strata > 0.32 {
                                        material::SAND
                                    } else if strata < -0.35 {
                                        material::RED_SANDSTONE
                                    } else {
                                        material::DRIPSTONE
                                    }
                                } else if biome_c == BiomeId::Mediterranean {
                                    if strata > 0.42 && slope < 1.15 {
                                        material::SAND
                                    } else if rock_moss_patch > 0.38 && slope < 1.30 && depth < 1.0 {
                                        material::MOSS_STONE
                                    } else {
                                        material::DRIPSTONE
                                    }
                                } else if biome_c == BiomeId::Desert && surf_h < 340.0 {
                                    if strata > 0.35 {
                                        material::DRIPSTONE
                                    } else {
                                        material::RED_SANDSTONE
                                    }
                                } else if wy < 46.0 || (surf_h > 400.0 && strata > 0.25) {
                                    material::BASALT
                                } else if matches!(
                                    biome_c,
                                    BiomeId::TemperateForest
                                        | BiomeId::Taiga
                                        | BiomeId::Jungle
                                        | BiomeId::Swamp
                                ) && depth < 0.90
                                    && slope < 2.30
                                    && surf_h < 280.0
                                    && (rock_moss_patch > 0.08
                                        || (matches!(biome_c, BiomeId::Jungle | BiomeId::Swamp)
                                            && rock_moss_patch > -0.12))
                                {
                                    material::MOSS_STONE
                                } else {
                                    material::STONE
                                }
                            }
                        } else if !is_island_mode
                            && btw.arid_t > 0.18
                            && btw.arid_t < 0.86
                            && !matches!(biome_c, BiomeId::Volcanic | BiomeId::Badlands | BiomeId::Taiga)
                            && slope < 1.15
                            && depth < surf_thick
                        {
                            if eco_n < btw.arid_t - 0.16 {
                                material::SAND
                            } else if eco_n < btw.arid_t + 0.14 {
                                material::SAVANNA_GRASS
                            } else if eco_n < btw.arid_t + 0.24 {
                                material::DIRT
                            } else if temp_c < 0.46 {
                                material::TAIGA_GRASS
                            } else {
                                material::GRASS
                            }
                        } else if depth < surf_thick {
                            match biome_c {
                                BiomeId::Plains => {
                                    if slope > 0.88 && rock_moss_patch < -0.35 {
                                        material::DIRT
                                    } else if btw.arid_t > 0.10 && eco_n < btw.arid_t * 1.15 {
                                        material::SAVANNA_GRASS
                                    } else if temp_c < 0.50 && eco_n < (0.50 - temp_c) * 6.0 {
                                        material::TAIGA_GRASS
                                    } else {
                                        material::GRASS
                                    }
                                }
                                BiomeId::TemperateForest => {
                                    if slope > 0.62 && rock_moss_patch < -0.08 {
                                        material::DIRT
                                    } else if btw.arid_t > 0.12 && eco_n < btw.arid_t * 1.0 {
                                        material::SAVANNA_GRASS
                                    } else if temp_c < 0.50 && eco_n < (0.50 - temp_c) * 5.5 {
                                        material::TAIGA_GRASS
                                    } else {
                                        material::GRASS
                                    }
                                }
                                BiomeId::Taiga => {
                                    if slope > 0.72 && rock_moss_patch > -0.10 {
                                        material::MOSS_STONE
                                    } else if (river_f > 0.18 || slope > 0.58)
                                        && rock_moss_patch < -0.22
                                    {
                                        material::DIRT
                                    } else if rock_moss_patch > 0.36 {
                                        material::MOSS_STONE
                                    } else if temp_c > 0.38 && eco_n > (0.52 - temp_c) * 6.5 {
                                        material::GRASS
                                    } else {
                                        material::TAIGA_GRASS
                                    }
                                }
                                BiomeId::Swamp => {
                                    if surf_h < local_water_y + 1.65 && rock_moss_patch < 0.25 {
                                        material::DIRT
                                    } else if surf_h < local_water_y + 2.4 && rock_moss_patch < -0.15 {
                                        material::WET_GRAVEL
                                    } else if rock_moss_patch > 0.34 {
                                        material::MOSS_STONE
                                    } else {
                                        material::MOSS_TURF
                                    }
                                }
                                BiomeId::Jungle => {
                                    if slope > 0.88 && rock_moss_patch > 0.0 {
                                        material::MOSS_STONE
                                    } else {
                                        material::JUNGLE_GRASS
                                    }
                                }
                                BiomeId::Savanna => {
                                    if btw.arid_t < 0.42 && eco_n > btw.arid_t * 1.9 {
                                        material::GRASS
                                    } else {
                                        material::SAVANNA_GRASS
                                    }
                                }
                                BiomeId::Desert => {
                                    if surf_h <= local_water_y + 4.0
                                        && (river_f > 0.16 || surf_h <= local_water_y + 2.4)
                                    {
                                        material::GRASS
                                    } else {
                                        material::SAND
                                    }
                                }
                                BiomeId::Badlands => {
                                    if slope < 0.70 && surf_h > local_water_y + 16.0 {
                                        if rock_moss_patch > 0.28 {
                                            material::SAVANNA_GRASS
                                        } else {
                                            material::SAND
                                        }
                                    } else {
                                        material::RED_SANDSTONE
                                    }
                                }
                                BiomeId::Tundra => material::TUNDRA_GROUND,
                                BiomeId::Volcanic => material::BASALT,
                                BiomeId::Mediterranean => {
                                    if slope >= 0.48 {
                                        material::DRIPSTONE
                                    } else if surf_h <= local_water_y + 2.4 {
                                        material::SAND
                                    } else {
                                        material::GRASS
                                    }
                                }
                                BiomeId::AutumnBamboo => {
                                    if surf_h <= local_water_y + 2.0 {
                                        material::WET_GRAVEL
                                    } else {
                                        material::GRASS
                                    }
                                }
                                BiomeId::Cappadocia => {
                                    if surf_h <= local_water_y + 3.0
                                        && slope < 0.35
                                        && rock_moss_patch > 0.12
                                    {
                                        material::GRASS
                                    } else if surf_h > local_water_y + 18.0
                                        && depth < 2.2
                                        && slope < 0.95
                                    {
                                        material::DIRT
                                    } else if rock_moss_patch > 0.0 {
                                        material::SAND
                                    } else {
                                        material::DRIPSTONE
                                    }
                                }
                            }
                        } else if biome_c == BiomeId::Desert || biome_c == BiomeId::Badlands {
                            material::RED_SANDSTONE
                        } else {
                            material::DIRT
                        };
                        let mat = if (mat == material::STONE || mat == material::BASALT)
                            && !(biome_c == BiomeId::Desert && wy > 36.0)
                            && (depth > surf_thick.max(2.0) || wy < -36.0)
                        {
                            crate::caves::underground_rock_material_fast(
                                wx,
                                wy,
                                wz,
                                col_deepslate_y,
                                seed,
                            )
                        } else {
                            mat
                        };
                        let mat = if (!mesh_only || voxel_m <= 0.26)
                            && (mat == material::STONE || mat == material::DEEPSLATE)
                        {
                            crate::caves::sample_ore_vein(wx, wy, wz, depth, slope, seed)
                                .unwrap_or(mat)
                        } else {
                            mat
                        };
                        let mat = if caves_allowed
                            && depth > 6.0
                            && wy < -12.0
                            && wy > -92.0
                            && (mat == material::STONE || mat == material::DEEPSLATE)
                            && crate::caves::sample_cave_biome(wx, wy, wz, seed)
                                == crate::caves::CaveBiome::LushGlow
                            && crate::caves::vnoise3(
                                wx * 0.12,
                                wy * 0.12,
                                wz * 0.12,
                                seed ^ 0x1054_9055,
                            ) > 0.35
                        {
                            material::MOSS_STONE
                        } else {
                            mat
                        };
                        chunk.set(lx, ly, lz, mat);
                    } else if wy <= local_water_y {
                        if biome_c == BiomeId::Tundra && surf_h < local_water_y - 0.6 {
                            let floe_n =
                                vnoise2(wx * 0.038 + 5.1, wz * 0.038 - 3.7, seed ^ 0x1CE0_F10E);
                            let lead = (fbm2(
                                wx * 0.011 + 3.7,
                                wz * 0.011 - 2.9,
                                seed ^ 0x1CE0_C4AC,
                                2,
                            ) - 0.5)
                                .abs();
                            if floe_n > 0.74 && wy > local_water_y - 1.4 {
                                let ice_mat = if wy > local_water_y - 0.35 {
                                    material::SNOW
                                } else {
                                    material::PACKED_ICE
                                };
                                chunk.set(lx, ly, lz, ice_mat);
                            } else if lead > 0.062 && wy > local_water_y - 0.65 {
                                chunk.set(lx, ly, lz, material::PACKED_ICE);
                            } else {
                                chunk.set(lx, ly, lz, material::WATER);
                            }
                        } else if is_polar_ice_c && wy > local_water_y - 1.2 {
                            let ice_mat = if wy > local_water_y - 0.35 {
                                material::SNOW
                            } else {
                                material::PACKED_ICE
                            };
                            chunk.set(lx, ly, lz, ice_mat);
                        } else {
                            chunk.set(lx, ly, lz, material::WATER);
                        }
                    } else if biome_c == BiomeId::Tundra
                        && surf_h < local_water_y - 0.6
                        && wy <= local_water_y + 6.0
                    {
                        let floe_n =
                            vnoise2(wx * 0.038 + 5.1, wz * 0.038 - 3.7, seed ^ 0x1CE0_F10E);
                        if floe_n > 0.80 {
                            let ice_top = local_water_y + 0.35 + ((floe_n - 0.80) * 28.0).min(5.5);
                            if wy <= ice_top {
                                let ice_mat = if wy > ice_top - 0.45 {
                                    material::SNOW
                                } else {
                                    material::PACKED_ICE
                                };
                                chunk.set(lx, ly, lz, ice_mat);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Katman 1: Uçan Adalar (Zelda/Terraria tarzı çift yüzey + kristal çekirdek + gölet/şelale)
    if in_sky_band {
        let surf_thick = if voxel_m >= 16.0 {
            voxel_m * 0.7
        } else {
            voxel_m * 1.35
        };
        for lz in 0..PADDED_SIZE {
            let wz = base_z + (lz as f32 - 0.5) * voxel_m;
            for lx in 0..PADDED_SIZE {
                let wx = base_x + (lx as f32 - 0.5) * voxel_m;
                let Some(sky) = crate::sky_islands::sample_sky_island_at(wx, wz, seed) else {
                    continue;
                };
                if sky.has_solid
                    && base_y + chunk_m + voxel_m >= sky.bottom_y
                    && base_y - voxel_m <= sky.top_y
                {
                    let ly_min = (((sky.bottom_y - base_y) / voxel_m + 0.5).floor() as isize)
                        .clamp(0, PADDED_SIZE as isize - 1) as usize;
                    let ly_max = (((sky.top_y - base_y) / voxel_m + 0.5).ceil() as isize)
                        .clamp(0, PADDED_SIZE as isize - 1) as usize;
                    let vein = vnoise2(wx * 0.065 + 4.1, wz * 0.065 - 7.3, seed ^ 0x51A7);
                    let strata_shift =
                        (vnoise2(wx * 0.025 + 1.3, wz * 0.025 - 2.9, seed ^ 0x51A8) - 0.5) * 4.0;
                    let is_pond_bed = sky.water_y.is_some_and(|wy_s| sky.top_y < wy_s);
                    for ly in ly_min..=ly_max {
                        let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                        if wy < sky.bottom_y || wy > sky.top_y {
                            continue;
                        }
                        let depth_top = sky.top_y - wy;
                        if sky.center_dist01 > 0.38
                            && depth_top > 4.5
                            && wy > sky.bottom_y + 1.8
                            && voxel_m <= 1.05
                        {
                            let undercut = crate::caves::vnoise3(
                                wx * 0.055,
                                wy * 0.095,
                                wz * 0.055,
                                seed ^ 0x51A9_0001,
                            );
                            if undercut > 0.56 {
                                continue;
                            }
                        }
                        let strata = ((wy + strata_shift) * 0.22).sin();
                        let mat = if (sky.is_core
                            && wy < sky.top_y - 4.0
                            && wy > sky.bottom_y + 3.0)
                            || (wy < sky.bottom_y + 4.5 && sky.center_dist01 < 0.48 && vein > 0.74)
                        {
                            if wy < sky.bottom_y + 4.5 && vein > 0.84 {
                                material::CRYSTAL_ORE
                            } else {
                                material::STONE
                            }
                        } else if sky.is_core
                            && !is_pond_bed
                            && sky.center_dist01 < 0.08
                            && depth_top < 2.2
                        {
                            // Ana adanın merkez ödül sunağı: parlayan kristal ve altın damar kümesi
                            if depth_top < 0.9 || vein > 0.45 {
                                material::CRYSTAL_ORE
                            } else {
                                material::GOLD_ORE
                            }
                        } else if is_pond_bed && depth_top < 1.8 {
                            if vein > 0.52 {
                                material::SAND
                            } else {
                                material::WET_GRAVEL
                            }
                        } else if depth_top < surf_thick {
                            match sky.theme {
                                crate::sky_islands::SkyIslandTheme::EmeraldMeadow => {
                                    material::GRASS
                                }
                                crate::sky_islands::SkyIslandTheme::AlpineSnow => material::SNOW,
                                crate::sky_islands::SkyIslandTheme::AncientMoss => {
                                    material::MOSS_TURF
                                }
                                crate::sky_islands::SkyIslandTheme::DesertMesa => material::SAND,
                                crate::sky_islands::SkyIslandTheme::VolcanicAsh => {
                                    material::VOLCANIC_SAND
                                }
                            }
                        } else if depth_top < 2.8 {
                            match sky.theme {
                                crate::sky_islands::SkyIslandTheme::AlpineSnow => {
                                    material::TUNDRA_GROUND
                                }
                                crate::sky_islands::SkyIslandTheme::DesertMesa => {
                                    material::RED_SANDSTONE
                                }
                                crate::sky_islands::SkyIslandTheme::VolcanicAsh => {
                                    material::BASALT
                                }
                                _ => material::DIRT,
                            }
                        } else if depth_top < 5.0
                            && sky.center_dist01 > 0.55
                            && !matches!(
                                sky.theme,
                                crate::sky_islands::SkyIslandTheme::AlpineSnow
                                    | crate::sky_islands::SkyIslandTheme::DesertMesa
                                    | crate::sky_islands::SkyIslandTheme::VolcanicAsh
                            )
                            && vein > 0.72
                        {
                            material::WOOD
                        } else if depth_top < 9.5
                            && sky.center_dist01 > 0.55
                            && !matches!(
                                sky.theme,
                                crate::sky_islands::SkyIslandTheme::AlpineSnow
                                    | crate::sky_islands::SkyIslandTheme::DesertMesa
                                    | crate::sky_islands::SkyIslandTheme::VolcanicAsh
                            )
                            && vein > 0.42
                        {
                            material::MOSS_STONE
                        } else if sky.theme == crate::sky_islands::SkyIslandTheme::DesertMesa {
                            if strata > 0.25 {
                                material::DRIPSTONE
                            } else {
                                material::RED_SANDSTONE
                            }
                        } else if sky.theme == crate::sky_islands::SkyIslandTheme::VolcanicAsh {
                            if strata < -0.20 {
                                material::DEEPSLATE
                            } else {
                                material::BASALT
                            }
                        } else if strata > 0.45 {
                            material::STONE
                        } else if strata < -0.35 {
                            material::DEEPSLATE
                        } else if vein < 0.28 {
                            material::BASALT
                        } else {
                            material::STONE
                        };
                        chunk.set(lx, ly, lz, mat);
                    }
                }
                if let Some(wy_surf) = sky.water_y {
                    let w_bot = sky.top_y;
                    if base_y + chunk_m + voxel_m >= w_bot && base_y - voxel_m <= wy_surf {
                        let ly_min = (((w_bot - base_y) / voxel_m + 0.5).floor() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        let ly_max = (((wy_surf - base_y) / voxel_m + 0.5).ceil() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        for ly in ly_min..=ly_max {
                            let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                            if wy > w_bot && wy <= wy_surf && chunk.get(lx, ly, lz) == material::AIR
                            {
                                chunk.set(lx, ly, lz, material::WATER);
                            }
                        }
                    }
                }
                if let Some((fbot, ftop)) = sky.waterfall_y_range {
                    if base_y + chunk_m + voxel_m >= fbot && base_y - voxel_m <= ftop {
                        let ly_min = (((fbot - base_y) / voxel_m + 0.5).floor() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        let ly_max = (((ftop - base_y) / voxel_m + 0.5).ceil() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        for ly in ly_min..=ly_max {
                            let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                            if wy >= fbot && wy <= ftop && chunk.get(lx, ly, lz) == material::AIR {
                                chunk.set(lx, ly, lz, material::WATER);
                            }
                        }
                    }
                }
                if let Some((vbot, vtop)) = sky.vine_y_range {
                    if base_y + chunk_m + voxel_m >= vbot && base_y - voxel_m <= vtop {
                        let ly_min = (((vbot - base_y) / voxel_m + 0.5).floor() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        let ly_max = (((vtop - base_y) / voxel_m + 0.5).ceil() as isize)
                            .clamp(0, PADDED_SIZE as isize - 1) as usize;
                        let vmid = 0.5 * (vbot + vtop);
                        for ly in ly_min..=ly_max {
                            let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                            if wy >= vbot && wy <= vtop && chunk.get(lx, ly, lz) == material::AIR {
                                let v_mat = if wy < vmid {
                                    material::TREE_WILLOW_LEAF_A
                                } else {
                                    material::LEAVES
                                };
                                chunk.set(lx, ly, lz, v_mat);
                            }
                        }
                    }
                }
            }
        }
    }

    chunk
}

