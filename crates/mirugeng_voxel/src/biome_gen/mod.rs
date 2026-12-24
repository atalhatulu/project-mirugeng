//! Biyom Sınıflandırması (`BiomeId`, `classify_biome`, `classify_biome_dithered`).

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiomeId {
    Plains,
    TemperateForest,
    Taiga,
    Swamp,
    Jungle,
    Savanna,
    Desert,
    Badlands,
    Tundra,
    Volcanic,
}

/// `WorldGenConfig::biome_idx` sabitlerini anlamlı modlara eşler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorldBiomeMode {
    AllBiomes,
    Forest,
    TaigaSnow,
    DesertSavanna,
    Jungle,
}

impl WorldBiomeMode {
    #[inline]
    const fn from_idx(idx: u8) -> Self {
        match idx {
            1 => Self::Forest,
            2 => Self::TaigaSnow,
            3 => Self::DesertSavanna,
            4 => Self::Jungle,
            _ => Self::AllBiomes,
        }
    }
}

/// İklim parametrelerinden (`abs_lat`, `temp`, `moisture`) tek merkezli biyom seçimi.
#[inline]
pub fn classify_biome(abs_lat: f32, temp: f32, moisture: f32) -> BiomeId {
    match WorldBiomeMode::from_idx(crate::terrain_noise::active_world_gen_config().biome_idx) {
        WorldBiomeMode::Forest => return BiomeId::TemperateForest,
        WorldBiomeMode::TaigaSnow => return BiomeId::Taiga,
        WorldBiomeMode::DesertSavanna => {
            return if moisture < 0.30 {
                BiomeId::Desert
            } else {
                BiomeId::Savanna
            }
        }
        WorldBiomeMode::Jungle => return BiomeId::Jungle,
        WorldBiomeMode::AllBiomes => {}
    }
    if abs_lat > 0.955 || temp < 0.24 {
        BiomeId::Tundra
    } else if temp < 0.44 {
        BiomeId::Taiga
    } else if moisture < 0.14 && temp > 0.76 {
        BiomeId::Volcanic
    } else if (abs_lat > 0.44 || temp < 0.72) && moisture < 0.18 && temp > 0.64 {
        BiomeId::Badlands
    } else if moisture < 0.44 && temp > 0.64 {
        BiomeId::Desert
    } else if moisture < 0.28 && temp > 0.56 {
        BiomeId::Savanna
    } else if moisture > 0.70 && temp > 0.68 {
        BiomeId::Jungle
    } else if moisture > 0.78 {
        BiomeId::Swamp
    } else if moisture < 0.52 {
        BiomeId::Plains
    } else {
        BiomeId::TemperateForest
    }
}

/// Biyom sınırlarında 20-30 m'lik beneklenmeler yerine geniş (~220 m) makro kıvrımlı geçişli biyom seçimi.
#[inline]
pub fn classify_biome_dithered(
    abs_lat: f32,
    temp: f32,
    moisture: f32,
    wx: f32,
    wz: f32,
    seed: u64,
) -> BiomeId {
    let dt_macro = (crate::terrain_noise::vnoise2(wx * 0.0042, wz * 0.0042, seed ^ 0xB10E) - 0.5) * 0.044;
    let dt_micro = (crate::terrain_noise::vnoise2(wx * 0.032, wz * 0.032, seed ^ 0xB11E) - 0.5) * 0.024;
    let dm_macro = (crate::terrain_noise::vnoise2(wx * 0.0038, wz * 0.0038, seed ^ 0xB10F) - 0.5) * 0.048;
    let dm_micro = (crate::terrain_noise::vnoise2(wx * 0.030, wz * 0.030, seed ^ 0xB11F) - 0.5) * 0.028;
    classify_biome(
        abs_lat,
        (temp + dt_macro + dt_micro).clamp(0.0, 1.0),
        (moisture + dm_macro + dm_micro).clamp(0.0, 1.0),
    )
}
