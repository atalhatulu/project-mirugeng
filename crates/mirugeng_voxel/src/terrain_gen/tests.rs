    use super::*;
    use super::column_cache::{compute_column_map, CachedColumnMap};
    use crate::sample_landscape_height_m;

    #[test]
    fn test_upsampled_column_heightmap_is_seamless_across_chunk_borders() {
        let seed = 421337u64;
        for &vox_m in &[0.125f32, 0.25] {
            let mut left = CachedColumnMap::empty();
            let mut right = CachedColumnMap::empty();
            compute_column_map(&mut left, 10, -4, vox_m, seed);
            compute_column_map(&mut right, 11, -4, vox_m, seed);
            for lz in 0..PADDED_SIZE {
                let l_inner = left.heights[32 + lz * PADDED_SIZE];
                let r_pad = right.heights[lz * PADDED_SIZE];
                assert!(
                    (l_inner - r_pad).abs() < 1e-4,
                    "vox_m={vox_m} lz={lz} sinir (32 vs 0) uyusmali: {l_inner} vs {r_pad}"
                );
                let l_pad = left.heights[33 + lz * PADDED_SIZE];
                let r_inner = right.heights[1 + lz * PADDED_SIZE];
                assert!(
                    (l_pad - r_inner).abs() < 1e-4,
                    "vox_m={vox_m} lz={lz} sinir (33 vs 1) uyusmali: {l_pad} vs {r_inner}"
                );
            }
        }
    }

    #[test]
    fn test_steep_cliff_and_water_rim_chunk_borders_are_watertight() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let seed = 421337u64;
        // Farklı koordinatlarda dik uçurum ve kıyı kenarı chunk çiftleri üretip
        // +X/+Z/+Y sınırlarında doluluk (opaque/water) tutarlılığını doğrula.
        for &vox_m in &[0.125f32, 0.25, 0.50] {
            let span = GREEDY_CHUNK_SIZE as f32 * vox_m;
            for &(wx, wz) in &[(120.0f32, 240.0f32), (-320.0, 180.0), (512.0, -410.0)] {
                let cx = (wx / span).floor() as i32;
                let cz = (wz / span).floor() as i32;
                let h = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
                let cy = (h / span).floor() as i32;
                for &caves in &[false, true] {
                    let a = generate_landscape_chunk_ex(cx, cy, cz, vox_m, seed, false, false, caves);
                    let b =
                        generate_landscape_chunk_ex(cx + 1, cy, cz, vox_m, seed, false, false, caves);
                    let c =
                        generate_landscape_chunk_ex(cx, cy, cz + 1, vox_m, seed, false, false, caves);
                    let up =
                        generate_landscape_chunk_ex(cx, cy + 1, cz, vox_m, seed, false, false, caves);

                    // İç katmanlar (ly = 1..=GREEDY_CHUNK_SIZE): ly=0 alt-halo seal_bottom nedeniyle chunk bazlı değişebilir
                    for lz in 1..=GREEDY_CHUNK_SIZE {
                        for ly in 1..=GREEDY_CHUNK_SIZE {
                            let is_occ = |m: u8| m != material::AIR;
                            assert_eq!(
                                is_occ(a.get(32, ly, lz)),
                                is_occ(b.get(0, ly, lz)),
                                "X sinir 32vs0 uyusmazligi (vox={vox_m}, caves={caves}, ly={ly}, lz={lz})"
                            );
                            assert_eq!(
                                is_occ(a.get(33, ly, lz)),
                                is_occ(b.get(1, ly, lz)),
                                "X sinir 33vs1 uyusmazligi (vox={vox_m}, caves={caves}, ly={ly}, lz={lz})"
                            );
                        }
                    }
                    for lx in 1..=GREEDY_CHUNK_SIZE {
                        for ly in 1..=GREEDY_CHUNK_SIZE {
                            let is_occ = |m: u8| m != material::AIR;
                            assert_eq!(
                                is_occ(a.get(lx, ly, 32)),
                                is_occ(c.get(lx, ly, 0)),
                                "Z sinir 32vs0 uyusmazligi (vox={vox_m}, caves={caves}, lx={lx}, ly={ly})"
                            );
                            assert_eq!(
                                is_occ(a.get(lx, ly, 33)),
                                is_occ(c.get(lx, ly, 1)),
                                "Z sinir 33vs1 uyusmazligi (vox={vox_m}, caves={caves}, lx={lx}, ly={ly})"
                            );
                        }
                    }
                    for lz in 1..=GREEDY_CHUNK_SIZE {
                        for lx in 1..=GREEDY_CHUNK_SIZE {
                            let is_occ = |m: u8| m != material::AIR;
                            assert_eq!(
                                is_occ(a.get(lx, 32, lz)),
                                is_occ(up.get(lx, 0, lz)),
                                "Y sinir 32vs0 uyusmazligi (vox={vox_m}, caves={caves}, lx={lx}, lz={lz})"
                            );
                            assert_eq!(
                                is_occ(a.get(lx, 33, lz)),
                                is_occ(up.get(lx, 1, lz)),
                                "Y sinir 33vs1 uyusmazligi (vox={vox_m}, caves={caves}, lx={lx}, lz={lz})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn test_slope_cache_matches_across_chunk_borders() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let seed = 421337u64;
        for &vox_m in &[0.125f32, 0.25, 0.50] {
            let mut left = CachedColumnMap::empty();
            let mut right = CachedColumnMap::empty();
            compute_column_map(&mut left, 7, -3, vox_m, seed);
            compute_column_map(&mut right, 8, -3, vox_m, seed);
            for lz in 0..PADDED_SIZE {
                let s_l33 = left.slopes[33 + lz * PADDED_SIZE];
                let s_r1 = right.slopes[1 + lz * PADDED_SIZE];
                assert!(
                    (s_l33 - s_r1).abs() < 1e-4,
                    "vox_m={vox_m} lz={lz} kenar egimi (33 vs 1) esit olmali: {s_l33} vs {s_r1}"
                );
            }
            let mut south = CachedColumnMap::empty();
            compute_column_map(&mut south, 7, -2, vox_m, seed);
            for lx in 0..PADDED_SIZE {
                let s_l33 = left.slopes[lx + 33 * PADDED_SIZE];
                let s_s1 = south.slopes[lx + PADDED_SIZE];
                assert!(
                    (s_l33 - s_s1).abs() < 1e-4,
                    "vox_m={vox_m} lx={lx} Z kenar egimi (33 vs 1) esit olmali: {s_l33} vs {s_s1}"
                );
            }
        }
    }

    #[test]
    fn test_underground_skip_boundary_seals_bottom_faces() {
        let _guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_cfg = crate::terrain_noise::active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig::default());
        let seed = 421337u64;
        let vox_m = 0.50f32;
        let span = GREEDY_CHUNK_SIZE as f32 * vox_m;
        let mut found = None;
        'search: for zi in (-1500..=1500).step_by(200) {
            for xi in (-1500..=1500).step_by(200) {
                let wx = xi as f32;
                let wz = zi as f32;
                let h = sample_landscape_height_m(wx, wz, seed);
                if h > 140.0 {
                    let cx = (wx / span).floor() as i32;
                    let cz = (wz / span).floor() as i32;
                    let cy_top = (h / span).floor() as i32;
                    for cy in (-2..cy_top).rev() {
                        let cur = generate_landscape_chunk_ex(
                            cx, cy, cz, vox_m, seed, false, false, false,
                        );
                        let below = generate_landscape_chunk_ex(
                            cx,
                            cy - 1,
                            cz,
                            vox_m,
                            seed,
                            false,
                            false,
                            false,
                        );
                        let cur_non_empty = cur.voxels.iter().any(|&m| m != material::AIR);
                        let below_empty = below.voxels.iter().all(|&m| m == material::AIR);
                        if cur_non_empty && below_empty {
                            found = Some((cy, cur));
                            break 'search;
                        }
                    }
                }
            }
        }
        crate::terrain_noise::set_active_world_gen_config(prev_cfg);
        let (cy_bot, chunk_bot) = found.expect("En az bir dag/yeralti sinir chunki bulunmali");
        assert_eq!(
            chunk_bot.get(16, 0, 16),
            material::AIR,
            "Atlanan alt chunk sinirindaki y_pad=0 katmani -Y yuzu uretmek icin AIR kalmali"
        );
        assert_ne!(
            chunk_bot.get(16, 1, 16),
            material::AIR,
            "Taban sinirindaki ilk ic voksel katmani dolu olmali"
        );
        let mesh = crate::greedy_mesher::greedy_mesh_chunk(&chunk_bot, cy_bot as f32 * span, vox_m);
        assert!(
            mesh.dir_index_counts[3] > 0,
            "Atlanan yeralti ustundeki chunk alt yuzeyi (-Y) tek tarafli saydam kalmamak icin kapatmali"
        );
    }

    #[test]
    fn test_lod5_and_lod6_high_mountain_altitude_cooling_consistent() {
        let _guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_cfg = crate::terrain_noise::active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig::default());
        let seed = 421337u64;

        // Sonsuz modda y > 155 m yuksek bir dag bulup LOD 5 (2 m, corner climate) ile
        // LOD 6 (4 m, direct sample_planet_climate) arasinda SNOW/Tundra tutarliligini dogrula.
        let mut peak = None;
        'find_peak: for zi in (-6000..=6000).step_by(128) {
            for xi in (-6000..=6000).step_by(128) {
                let wx = xi as f32;
                let wz = zi as f32;
                if wx.hypot(wz) < 1000.0 {
                    continue;
                }
                let h = sample_landscape_height_m(wx, wz, seed);
                if h > 155.0 {
                    let (_, t_hi, _, _) = crate::terrain_noise::sample_planet_climate(wx, wz, h, seed);
                    let (_, t_lo, _, _) =
                        crate::terrain_noise::sample_planet_climate(wx, wz, LANDSCAPE_WATER_Y_M, seed);
                    if t_hi < 0.11 && t_lo > 0.20 {
                        peak = Some((wx, wz, h));
                        break 'find_peak;
                    }
                }
            }
        }
        let (wx, wz, h) = peak.expect("Yukseklik sogutmasiyla kar alan sonsuz mod dagi bulunmali");

        let count_snow = |vox_m: f32| -> usize {
            let span = GREEDY_CHUNK_SIZE as f32 * vox_m;
            let cx = (wx / span).floor() as i32;
            let cz = (wz / span).floor() as i32;
            let cy = (h / span).floor() as i32;
            let chunk = generate_landscape_chunk_ex(cx, cy, cz, vox_m, seed, false, false, false);
            chunk.voxels.iter().filter(|&&m| m == material::SNOW).count()
        };
        let snow_lod5 = count_snow(2.0);
        let snow_lod6 = count_snow(4.0);
        crate::terrain_noise::set_active_world_gen_config(prev_cfg);

        assert!(
            snow_lod6 > 0 && snow_lod5 > 0,
            "Yuksek dagda hem LOD 6 (snow={snow_lod6}) hem LOD 5 (snow={snow_lod5}) kar uretmeli"
        );
    }

    #[test]
    fn test_corner_climate_padding_border_matches_neighbor_material() {
        let _guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_cfg = crate::terrain_noise::active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig::default());
        let seed = 421337u64;
        let vox_m = 2.0f32;
        let span = GREEDY_CHUNK_SIZE as f32 * vox_m;
        let cx = 24;
        let cz = -18;
        let cy = (LANDSCAPE_WATER_Y_M / span).floor() as i32;

        let left = generate_landscape_chunk_ex(cx, cy, cz, vox_m, seed, false, false, false);
        let right = generate_landscape_chunk_ex(cx + 1, cy, cz, vox_m, seed, false, false, false);
        crate::terrain_noise::set_active_world_gen_config(prev_cfg);

        for lz in 1..=GREEDY_CHUNK_SIZE {
            for ly in 1..=GREEDY_CHUNK_SIZE {
                assert_eq!(
                    left.get(32, ly, lz),
                    right.get(0, ly, lz),
                    "X sinir (32 vs 0) malzeme birebir eslesmeli (ekstrapolasyon yok): ly={ly}, lz={lz}"
                );
                assert_eq!(
                    left.get(33, ly, lz),
                    right.get(1, ly, lz),
                    "X sinir (33 vs 1) malzeme birebir eslesmeli: ly={ly}, lz={lz}"
                );
            }
        }
    }
