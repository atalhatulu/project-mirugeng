use super::*;
use crate::terrain_noise::{active_world_gen_config, set_active_world_gen_config, WorldGenConfig, TEST_CFG_LOCK};

#[test]
fn test_classify_biome_default_island_mode() {
    let _guard = TEST_CFG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = active_world_gen_config();
    // Tek biyom Alp adası kilidi (`biome_idx = 1`): tüm koordinatlarda tutarlı TemperateForest döner
    set_active_world_gen_config(WorldGenConfig {
        size_idx: 0,
        biome_idx: 1,
        ..Default::default()
    });
    let samples = [
        (0.97, 0.50, 0.50),
        (0.20, 0.10, 0.50),
        (0.50, 0.25, 0.50),
        (0.10, 0.78, 0.12),
        (0.40, 0.50, 0.55),
    ];
    for &(lat, temp, moist) in &samples {
        assert_eq!(
            classify_biome(lat, temp, moist),
            BiomeId::TemperateForest,
            "lat={lat}, temp={temp}, moist={moist}"
        );
    }
    // Varsayılan çok-biyomlu sonsuz mod (`biome_idx = 0`): iklim değerine göre farklı biyomlar döner
    set_active_world_gen_config(WorldGenConfig::default());
    assert_eq!(classify_biome(0.97, 0.50, 0.50), BiomeId::Tundra);
    assert_eq!(classify_biome(0.10, 0.78, 0.12), BiomeId::Volcanic);
    assert_eq!(classify_biome(0.40, 0.50, 0.55), BiomeId::Mediterranean);
    assert_eq!(classify_biome(0.40, 0.50, 0.62), BiomeId::TemperateForest);
    set_active_world_gen_config(prev);
}

#[test]
fn test_biome_transition_weights_smooth_gradients() {
    let warm = biome_transition_weights(0.30, 0.72, 0.15);
    let mid_arid = biome_transition_weights(0.30, 0.61, 0.36);
    let lush = biome_transition_weights(0.30, 0.60, 0.85);
    assert!(warm.arid_t > 0.90 && warm.snow_t < 0.01);
    assert!(mid_arid.arid_t > 0.15 && mid_arid.arid_t < 0.85);
    assert!(lush.arid_t < 0.05 && lush.lush_t > 0.90);

    let taiga = biome_transition_weights(0.55, 0.36, 0.55);
    let border = biome_transition_weights(0.65, 0.25, 0.55);
    let tundra = biome_transition_weights(0.85, 0.12, 0.55);
    assert!(taiga.snow_t < 0.01);
    assert!(border.snow_t > 0.35 && border.snow_t < 0.65);
    assert!(tundra.snow_t > 0.99);
}

#[test]
fn test_classify_biome_dithered_no_tundra_desert_adjacency() {
    let _guard = TEST_CFG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = active_world_gen_config();
    set_active_world_gen_config(WorldGenConfig::default());

    let seed = 0x5EED_CAFE_u64;
    let abs_lat = 0.50;
    let temp_step = 0.04;
    for mi in 0..=10 {
        let moisture = mi as f32 * 0.1;
        for wxi in 0..8 {
            let wx = wxi as f32 * 37.3;
            for wzi in 0..8 {
                let wz = wzi as f32 * 41.7;
                let mut prev_biome = None;
                for ti in 0..=25 {
                    let temp = (ti as f32 * temp_step).min(1.0);
                    let cur = classify_biome_dithered(abs_lat, temp, moisture, wx, wz, seed);
                    if let Some(p) = prev_biome {
                        let adjacent_extreme = matches!(
                            (p, cur),
                            (BiomeId::Tundra, BiomeId::Desert)
                                | (BiomeId::Desert, BiomeId::Tundra)
                        );
                        assert!(
                            !adjacent_extreme,
                            "Tundra/Desert adjacent at temp={temp}, moisture={moisture}, wx={wx}, wz={wz}"
                        );
                    }
                    prev_biome = Some(cur);
                }
            }
        }
    }

    set_active_world_gen_config(prev);
}
