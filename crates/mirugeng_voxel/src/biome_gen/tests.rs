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
    assert_eq!(classify_biome(0.40, 0.50, 0.55), BiomeId::TemperateForest);
    set_active_world_gen_config(prev);
}
