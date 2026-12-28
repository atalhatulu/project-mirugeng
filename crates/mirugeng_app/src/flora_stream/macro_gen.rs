use super::*;

pub(super) fn generate_macro_cell(cx: i32, cz: i32, seed: u64, spawn_pos: Vec3) -> CellMacroFlora {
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
            let true_biome = sample_biome_at(wx, wz, seed);
            let biome = if matches!(
                true_biome,
                BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic | BiomeId::Tundra
            ) {
                true_biome
            } else {
                sample_biome_soft_for_flora(wx, wz, h0, seed)
            };
            let min_tree_h = if matches!(biome, BiomeId::Desert) {
                LANDSCAPE_WATER_Y_M + 0.65
            } else {
                LANDSCAPE_WATER_Y_M + 2.85
            };
            if h < min_tree_h {
                continue;
            }

            let hx1 = sample_landscape_height_m(wx + 2.5, wz, seed);
            let hx0 = sample_landscape_height_m(wx - 2.5, wz, seed);
            let hz1 = sample_landscape_height_m(wx, wz + 2.5, seed);
            let hz0 = sample_landscape_height_m(wx, wz - 2.5, seed);
            let min_nbr_h = if matches!(biome, BiomeId::Desert) {
                LANDSCAPE_WATER_Y_M + 0.10
            } else {
                LANDSCAPE_WATER_Y_M + 0.8
            };
            if hx1.min(hx0).min(hz1).min(hz0) < min_nbr_h {
                continue;
            }
            let slope = ((hx1 - hx0).abs() + (hz1 - hz0).abs()) / 5.0;
            if slope > 0.78 {
                continue;
            }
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
                BiomeId::Swamp => 0.38,
                BiomeId::Jungle => 0.18,
                BiomeId::Savanna => 0.58,
                BiomeId::Tundra => 0.40,
                BiomeId::Desert => 0.18,
                BiomeId::Badlands => 0.70,
                BiomeId::Volcanic => 0.72,
                BiomeId::Mediterranean => 0.50,
                BiomeId::AutumnBamboo => 0.26,
                BiomeId::Cappadocia => 0.62,
            };
            let min_density = if h < LANDSCAPE_WATER_Y_M + 3.0 {
                if matches!(biome, BiomeId::Desert | BiomeId::Swamp) {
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
                    if r_kind < 0.38 {
                        14
                    } else if r_kind < 0.64 {
                        12
                    } else {
                        r_var % 3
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
            } else if matches!(biome, BiomeId::Savanna) {
                (tint_r * 1.06, tint_g * 0.88, tint_b * 0.46)
            } else if matches!(biome, BiomeId::Badlands) {
                (0.50, 0.62, 0.36)
            } else if matches!(biome, BiomeId::Swamp) {
                (0.44, 0.54, 0.46)
            } else if matches!(biome, BiomeId::Plains) {
                (tint_r * 1.06, tint_g * 1.12, tint_b * 0.86)
            } else if matches!(biome, BiomeId::Jungle) {
                (0.62, 1.04, 0.68)
            } else if matches!(biome, BiomeId::Desert) {
                if variant_idx == 14 {
                    (0.58, 0.66, 0.40)
                } else {
                    (0.64, 0.66, 0.42)
                }
            } else if matches!(biome, BiomeId::Mediterranean) {
                if variant_idx == 14 {
                    (0.52, 0.68, 0.40)
                } else if variant_idx == 12 {
                    (0.32, 0.54, 0.34)
                } else if r_fine > 0.78 {
                    // Kıyı ve çayır açıklıklarında sıcak güneşli meyve / bahar ağacı vurgusu
                    (0.76, 0.78, 0.38)
                } else {
                    (0.58 + r_fine * 0.14, 0.78 + r_fine * 0.10, 0.38 + r_fine * 0.08)
                }
            } else if matches!(biome, BiomeId::AutumnBamboo) {
                if variant_idx == 11 {
                    (0.42, 0.88, 0.30)
                } else {
                    (0.48, 0.76, 0.36)
                }
            } else if matches!(biome, BiomeId::Cappadocia) {
                (0.50, 0.64, 0.34)
            } else if matches!(biome, BiomeId::Taiga) {
                if h > 132.0 {
                    (1.06, 1.14, 1.32)
                } else if h > 108.0 {
                    (0.94, 1.04, 1.16)
                } else {
                    (0.80, 0.94, 0.90)
                }
            } else {
                (tint_r, tint_g, tint_b)
            };

            // Biyomlara göre ölçülü renkli (altın/turuncu/kızıl) ağaç vurgusu
            let (tint_r, tint_g, tint_b) = if !matches!(variant_idx, 7 | 9 | 11 | 12) {
                let accent_r = (((h1 >> 24) & 0xFF) as f32) / 255.0;
                let accent_col_r = (((h1 >> 32) & 0xFF) as f32) / 255.0;
                match biome {
                    BiomeId::Mediterranean if accent_r < 0.04 => {
                        if accent_col_r < 0.45 {
                            (0.96, 0.74, 0.22)
                        } else if accent_col_r < 0.78 {
                            (0.94, 0.44, 0.16)
                        } else {
                            (0.88, 0.26, 0.16)
                        }
                    }
                    BiomeId::TemperateForest if accent_r < 0.06 => {
                        if accent_col_r < 0.40 {
                            (0.96, 0.74, 0.22)
                        } else if accent_col_r < 0.74 {
                            (0.94, 0.44, 0.16)
                        } else {
                            (0.88, 0.26, 0.16)
                        }
                    }
                    _ => (tint_r, tint_g, tint_b),
                }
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
            {
                const TREE_BB_SPAN: [f32; 15] = [
                    17.89, 20.01, 15.77, 18.81, 20.80, 17.36, 19.08, 11.79, 22.39, 13.91, 13.38,
                    16.83, 16.56, 20.40, 10.33,
                ];
                let bb_sp = if matches!(variant_idx, 3 | 4 | 5 | 6 | 12) {
                    SPECIES_DISTANT_PINE
                } else {
                    SPECIES_DISTANT_TREE
                };
                let bb_scale = scale * TREE_BB_SPAN[variant_idx.min(14)];
                let bb_yaw = yaw.rem_euclid(std::f32::consts::TAU) + (variant_idx as f32) * 100.0;
                let bb_col = [bb_yaw, tint_r, tint_g, tint_b];
                out.entries.push((
                    bb_sp,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, bb_scale],
                        rot_color: bb_col,
                    },
                ));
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
                                    (0.34, 0.56, 0.36)
                                } else {
                                    (0.58, 0.74, 0.44)
                                }
                            } else if matches!(g_biome, BiomeId::AutumnBamboo) {
                                if variant_idx == 11 {
                                    (0.42, 0.88, 0.30)
                                } else {
                                    (0.48, 0.76, 0.36)
                                }
                            } else if matches!(g_biome, BiomeId::Cappadocia) {
                                (0.44, 0.78, 0.34)
                            } else if matches!(g_biome, BiomeId::Taiga) {
                                (0.82, 0.94, 0.92)
                            } else {
                                (0.94, 0.97, 0.92)
                            };
                            let (gr, gg, gb) = if !matches!(variant_idx, 7 | 9 | 11 | 12) {
                                let acc_r = (((ht >> 24) & 0xFF) as f32) / 255.0;
                                let acc_col_r = (((ht >> 32) & 0xFF) as f32) / 255.0;
                                match g_biome {
                                    BiomeId::Mediterranean if acc_r < 0.04 => {
                                        if acc_col_r < 0.45 {
                                            (0.96, 0.74, 0.22)
                                        } else if acc_col_r < 0.78 {
                                            (0.94, 0.44, 0.16)
                                        } else {
                                            (0.88, 0.26, 0.16)
                                        }
                                    }
                                    BiomeId::TemperateForest if acc_r < 0.06 => {
                                        if acc_col_r < 0.40 {
                                            (0.96, 0.74, 0.22)
                                        } else if acc_col_r < 0.74 {
                                            (0.94, 0.44, 0.16)
                                        } else {
                                            (0.88, 0.26, 0.16)
                                        }
                                    }
                                    _ => (gr, gg, gb),
                                }
                            } else {
                                (gr, gg, gb)
                            };
                            let inst = FloraInstance {
                                pos_scale: [wx, th - 0.0625, wz, scale],
                                rot_color: [yaw, gr, gg, gb],
                            };
                            let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
                            for lod in 0..TREE_LOD_COUNT {
                                out.entries.push((kind_base + lod, inst));
                            }
                            {
                                const TREE_BB_SPAN: [f32; 15] = [
                                    17.89, 20.01, 15.77, 18.81, 20.80, 17.36, 19.08, 11.79, 22.39,
                                    13.91, 13.38, 16.83, 16.56, 20.40, 10.33,
                                ];
                                let bb_sp = if matches!(variant_idx, 3 | 4 | 5 | 6 | 12) {
                                    SPECIES_DISTANT_PINE
                                } else {
                                    SPECIES_DISTANT_TREE
                                };
                                let bb_scale = scale * TREE_BB_SPAN[variant_idx.min(14)];
                                let bb_yaw = yaw.rem_euclid(std::f32::consts::TAU) + (variant_idx as f32) * 100.0;
                                let bb_col = [bb_yaw, gr, gg, gb];
                                out.entries.push((
                                    bb_sp,
                                    FloraInstance {
                                        pos_scale: [wx, th - 0.0625, wz, bb_scale],
                                        rot_color: bb_col,
                                    },
                                ));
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
            } else if matches!(biome, BiomeId::Tundra) {
                0.26
            } else if matches!(biome, BiomeId::Desert) {
                if h < LANDSCAPE_WATER_Y_M + 3.5 || slope > 0.35 {
                    0.34
                } else {
                    0.22
                }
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
                    BiomeId::Volcanic => {
                        if r0 < 0.18 {
                            (2.25, 0.72, 0.22)
                        } else {
                            (0.22 + r1 * 0.08, 0.22 + r1 * 0.08, 0.25 + r0 * 0.08)
                        }
                    }
                    BiomeId::Badlands => (0.94, 0.56, 0.36),
                    BiomeId::Desert => (0.86 + r1 * 0.12, 0.72 + r0 * 0.12, 0.54 + r1 * 0.10),
                    BiomeId::Tundra => (0.76, 0.96, 1.34),
                    BiomeId::Taiga => (0.68 + r1 * 0.12, 0.80 + r0 * 0.14, 0.74 + r1 * 0.12),
                    _ if h < 115.0 && forest_d > 0.48 => {
                        (0.72 + r1 * 0.12, 0.82 + r0 * 0.14, 0.78 + r1 * 0.12)
                    }
                    _ => (0.78 + r1 * 0.16, 0.80 + r1 * 0.16, 0.84 + r0 * 0.14),
                };
                let rock_scale = match biome {
                    BiomeId::Tundra => 1.15,
                    BiomeId::Badlands => 1.25,
                    _ => 1.0,
                };
                out.entries.push((
                    SPECIES_PROP_ROCK_BASE + vi,
                    FloraInstance {
                        pos_scale: [wx, h - 0.125, wz, rock_scale],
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
                if slope < 0.48 && r1 > 0.78 && r1 <= 0.86 {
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
                            rot_color: [yaw, 0.54 + r1 * 0.10, 0.62 + r0 * 0.08, 0.40 + r1 * 0.08],
                        },
                    ));
                    continue;
                }
                let cactus_grove =
                    smooth_noise2(wx * 0.018 + 7.4, wz * 0.018 - 13.2, seed ^ 0xCAC7);
                let cactus_thresh = if cactus_grove > 0.56 { 0.48 } else { 0.86 };
                let r_scrub = (((h0 >> 44) & 0xFFFF) as f32) / 65535.0;
                if h > LANDSCAPE_WATER_Y_M + 2.0 && slope < 0.52 && r1 > cactus_thresh {
                    let c_vi = ((h0 >> 20) as usize) % 2;
                    out.entries.push((
                        SPECIES_PROP_CACTUS_BASE + c_vi,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.64 + r1 * 0.10, 0.68 + r0 * 0.08, 0.54 + r1 * 0.08],
                        },
                    ));
                } else if matches!(biome, BiomeId::Desert | BiomeId::Badlands)
                    && h > LANDSCAPE_WATER_Y_M + 1.6
                    && slope < 0.55
                    && r_scrub > 0.66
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
            let log_thresh = if matches!(biome, BiomeId::Swamp) {
                0.72
            } else if matches!(biome, BiomeId::Taiga) {
                0.78
            } else {
                0.87
            };
            if forest_d > 0.56 && slope < 0.28 && r1 > log_thresh {
                let vi = ((h0 >> 24) as usize) % PROP_LOG_VARIANTS;
                let (lr, lg, lb) = if matches!(biome, BiomeId::Swamp) {
                    (0.52, 0.60, 0.46)
                } else if matches!(biome, BiomeId::Taiga) {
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
                let mush_prob = if matches!(biome, BiomeId::Swamp) { 0.75 } else { 0.40 };
                if r0 < mush_prob {
                    let m_vi = ((h0 >> 28) as usize) % PROP_MUSHROOM_VARIANTS;
                    let mx = wx + yaw.cos() * 0.85;
                    let mz = wz + yaw.sin() * 0.85;
                    let mh = sample_landscape_height_m(mx, mz, seed);
                    if mh > LANDSCAPE_WATER_Y_M + 0.5 {
                        let m_col = if matches!(biome, BiomeId::Swamp) && r1 > 0.86 {
                            [yaw + 1.1, 0.32, 1.30, 0.92]
                        } else {
                            [yaw + 1.1, 0.82, 0.44, 0.28]
                        };
                        out.entries.push((
                            SPECIES_PROP_MUSHROOM_BASE + m_vi,
                            FloraInstance {
                                pos_scale: [mx, mh - 0.0625, mz, 1.0],
                                rot_color: m_col,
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

