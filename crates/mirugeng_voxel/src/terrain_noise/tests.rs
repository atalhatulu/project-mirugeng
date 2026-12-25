use super::*;
use crate::greedy_mesher::LANDSCAPE_WATER_Y_M;

fn with_cfg<F: FnOnce()>(cfg: WorldGenConfig, f: F) {
    let _guard = TEST_CFG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = active_world_gen_config();
    set_active_world_gen_config(cfg);
    f();
    set_active_world_gen_config(prev);
}

#[test]
fn test_island_1km_bounds_crag_mountain_and_single_biome() {
    with_cfg(WorldGenConfig { size_idx: 0, biome_idx: 1, ..Default::default() }, || {
        assert!(active_world_gen_config().is_island_mode());

        let seed = 421337u64;
        let bp = IslandBlueprint::from_seed(seed);
        // 1. Adanın içi kara olmalı
        let mut land_found = false;
        for lz in (160..=400).step_by(40) {
            for lx in (-240..=240).step_by(40) {
                let (cx, cz) = bp.to_world(lx as f32, lz as f32);
                if sample_landscape_height_m(cx, cz, seed) > LANDSCAPE_WATER_Y_M + 2.0 {
                    land_found = true;
                    break;
                }
            }
        }
        assert!(land_found, "2 km ada güney/orta alanı su üstünde olmalı");

        // 2. Taşlık dağ kütlesi belirgin yükselmeli (>125 m) ve doğal su bulunmalı
        let mut max_mtn = 0.0f32;
        for iz in (-520..=520).step_by(40) {
            for ix in (-520..=520).step_by(40) {
                let h = sample_landscape_height_m(ix as f32, iz as f32, seed);
                max_mtn = max_mtn.max(h);
            }
        }
        assert!(
            max_mtn > 125.0,
            "2 km ada taşlık dağı 125 m üstüne çıkmalı: max_mtn={max_mtn}"
        );
        let mut water_found = false;
        for iz in (-880..=880).step_by(80) {
            for ix in (-880..=880).step_by(80) {
                let (h, _, wy) = sample_landscape_full_m(ix as f32, iz as f32, seed);
                if h < wy - 0.5 {
                    water_found = true;
                    break;
                }
            }
        }
        assert!(water_found, "2 km ada çevresi/vadilerinde doğal su alanı bulunmalı");

        // 3. R = 1240 m dışında her yönde tamamen açık deniz olmalı (h < 64 m)
        for &(ox, oz) in &[
            (1240.0f32, 0.0f32),
            (-1240.0, 0.0),
            (0.0, 1240.0),
            (0.0, -1240.0),
            (900.0, 900.0),
            (-900.0, -900.0),
        ] {
            let h = sample_landscape_height_m(ox, oz, seed);
            assert!(
                h < LANDSCAPE_WATER_Y_M - 4.0,
                "Ada sınırı dışında ({ox},{oz}) açık deniz olmalı: h={h}"
            );
        }

        // 4. Tek biyom iklim kilidi: ılıman orman/çayır (ne kar ne çöl/volkan)
        let (_lat, temp, moist, _) = sample_planet_climate(20.0, -140.0, max_mtn, seed);
        assert!(
            (0.45..=0.68).contains(&temp) && (0.40..=0.72).contains(&moist),
            "Ada iklimi ılıman orman/çayır bandında kalmalı: temp={temp}, moist={moist}"
        );
    });
}

#[test]
fn test_infinite_world_has_land_mountains_and_water_far_away() {
    with_cfg(WorldGenConfig::default(), || {
        assert!(!active_world_gen_config().is_island_mode());

        let seed = 421337u64;
        for &(cx, cz, label) in &[
            (0.0f32, 0.0f32, "spawn"),
            (5000.0, 0.0, "5km"),
            (15000.0, -12000.0, "15km"),
        ] {
            let mut land_found = false;
            let mut water_found = false;
            let mut max_mtn = 0.0f32;
            for dz in (-2000..=2000).step_by(100) {
                for dx in (-2000..=2000).step_by(100) {
                    let (h, _, wy) = sample_landscape_full_m(cx + dx as f32, cz + dz as f32, seed);
                    if h > wy + 2.0 {
                        land_found = true;
                    }
                    if h < wy - 0.5 {
                        water_found = true;
                    }
                    max_mtn = max_mtn.max(h);
                }
            }
            assert!(land_found, "Sonsuz dünya {label} bölgesinde kara bulunmalı");
            assert!(water_found, "Sonsuz dünya {label} bölgesinde su bulunmalı");
            assert!(
                max_mtn > 125.0,
                "Sonsuz dünya {label} bölgesinde 125 m+ dağ bulunmalı: max_mtn={max_mtn}"
            );
        }
    });
}

#[test]
fn test_infinite_world_has_diverse_biomes_far_from_spawn() {
    use crate::biome_gen::BiomeId;

    with_cfg(WorldGenConfig::default(), || {
        assert_eq!(active_world_gen_config().biome_idx, 0);
        let seed = 421337u64;

        let spawn_biome = sample_biome_at(0.0, 0.0, seed);
        assert!(
            matches!(spawn_biome, BiomeId::Taiga | BiomeId::Plains | BiomeId::TemperateForest),
            "Başlangıç (0,0) soğuk orman/ılıman çayır/orman olmalı: {spawn_biome:?}"
        );

        let mut seen: Vec<BiomeId> = Vec::new();
        for gz in (-6000..=6000).step_by(400) {
            for gx in (-6000..=6000).step_by(400) {
                let b = sample_biome_at(gx as f32, gz as f32, seed);
                if !seen.contains(&b) {
                    seen.push(b);
                }
            }
        }
        assert!(
            seen.len() >= 4,
            "12 km çapta en az 4 farklı biyom bulunmalı, bulunan ({}): {seen:?}",
            seen.len()
        );
    });
}

#[test]
fn test_island_seafloor_continuous_across_r1220_for_all_sea_presets() {
    let seed = 421337u64;
    for sea_idx in 0..WorldGenConfig::SEA_COUNT {
        with_cfg(
            WorldGenConfig {
                size_idx: 0,
                sea_idx,
                biome_idx: 1,
                mountain_idx: 1,
            },
            || {
                for &(dx, dz) in &[(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.70710677, 0.70710677)] {
                    let h_in = sample_landscape_height_m(dx * 1219.9, dz * 1219.9, seed);
                    let h_out = sample_landscape_height_m(dx * 1220.1, dz * 1220.1, seed);
                    assert!(
                        (h_in - h_out).abs() < 1e-3,
                        "sea_idx={sea_idx} r=1220 gecisinde deniz tabani surekli olmali: h_in={h_in}, h_out={h_out}"
                    );
                }
            },
        );
    }
}

#[test]
fn test_sample_biome_at_matches_elevation_climate() {
    with_cfg(WorldGenConfig::default(), || {
        let seed = 421337u64;
        for &(wx, wz) in &[(0.0f32, 0.0f32), (1800.0, -2400.0), (-4200.0, 3100.0)] {
            let h_m = sample_landscape_height_m(wx, wz, seed);
            let (abs_lat, temp, moisture, _) = sample_planet_climate(wx, wz, h_m, seed);
            let expected =
                crate::biome_gen::classify_biome_dithered(abs_lat, temp, moisture, wx, wz, seed);
            assert_eq!(
                sample_biome_at(wx, wz, seed),
                expected,
                "sample_biome_at yukseklik sogutmasini hesaba katmali ({wx},{wz}, h={h_m})"
            );
        }
    });
}

#[test]
fn test_swamp_and_canyon_features_exist_in_infinite_world() {
    with_cfg(WorldGenConfig::default(), || {
        let seed = 421337u64;
        let mut swamp_pos = None;
        let mut canyon_pos = None;
        for iz in -80..=80 {
            for ix in -80..=80 {
                let wx = ix as f32 * 50.0;
                let wz = iz as f32 * 50.0;
                let h = sample_landscape_height_m(wx, wz, seed);
                if swamp_pos.is_none() && h >= LANDSCAPE_WATER_Y_M - 1.5 && h <= LANDSCAPE_WATER_Y_M + 4.0 {
                    if sample_biome_at(wx, wz, seed) == crate::biome_gen::BiomeId::Swamp {
                        swamp_pos = Some((wx, wz, h));
                    }
                }
                if canyon_pos.is_none() && h > LANDSCAPE_WATER_Y_M + 2.0 && h < LANDSCAPE_WATER_Y_M + 80.0 {
                    let hx = sample_landscape_height_m(wx + 8.0, wz, seed);
                    let hz = sample_landscape_height_m(wx, wz + 8.0, seed);
                    let max_d = (hx - h).abs().max((hz - h).abs());
                    if max_d > 14.0 {
                        canyon_pos = Some((wx, wz, h, max_d));
                    }
                }
                if swamp_pos.is_some() && canyon_pos.is_some() {
                    break;
                }
            }
            if swamp_pos.is_some() && canyon_pos.is_some() {
                break;
            }
        }
        println!("FOUND_SWAMP={swamp_pos:?}");
        println!("FOUND_CANYON={canyon_pos:?}");
        assert!(swamp_pos.is_some(), "Swamp coordinate should exist in +/-4km");
        assert!(canyon_pos.is_some(), "Canyon/steep cliff coordinate should exist in +/-4km");
    });
}
