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
    Mediterranean,
    AutumnBamboo,
    Cappadocia,
}

/// `WorldGenConfig::biome_idx` sabitlerini anlamlı modlara eşler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorldBiomeMode {
    AllBiomes,
    Forest,
    TaigaSnow,
    Desert,
    Jungle,
    Badlands,
    Volcanic,
    Tundra,
    Mediterranean,
    Swamp,
}

impl WorldBiomeMode {
    #[inline]
    const fn from_idx(idx: u8) -> Self {
        match idx {
            1 => Self::Forest,
            2 => Self::TaigaSnow,
            3 => Self::Desert,
            4 => Self::Jungle,
            5 => Self::Badlands,
            6 => Self::Volcanic,
            7 => Self::Tundra,
            8 => Self::Mediterranean,
            9 => Self::Swamp,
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
        WorldBiomeMode::Desert => return BiomeId::Desert,
        WorldBiomeMode::Jungle => return BiomeId::Jungle,
        WorldBiomeMode::Badlands => return BiomeId::Badlands,
        WorldBiomeMode::Volcanic => return BiomeId::Volcanic,
        WorldBiomeMode::Tundra => return BiomeId::Tundra,
        WorldBiomeMode::Mediterranean => return BiomeId::Mediterranean,
        WorldBiomeMode::Swamp => return BiomeId::Swamp,
        WorldBiomeMode::AllBiomes => {}
    }
    if abs_lat > 0.955 || temp < 0.22 {
        BiomeId::Tundra
    } else if temp < 0.38 {
        BiomeId::Taiga
    } else if moisture < 0.30 && temp > 0.67 {
        BiomeId::Volcanic
    } else if moisture < 0.28 && temp > 0.56 {
        BiomeId::Badlands
    } else if moisture < 0.46 && temp > 0.66 {
        BiomeId::Desert
    } else if moisture >= 0.42 && moisture < 0.58 && temp > 0.54 {
        BiomeId::Mediterranean
    } else if moisture > 0.64 && temp > 0.62 {
        BiomeId::Jungle
    } else if moisture > 0.70 {
        BiomeId::Swamp
    } else {
        BiomeId::TemperateForest
    }
}

#[inline]
fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Biyomlar arası yumuşak geçiş ağırlıkları (0.0..1.0).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BiomeTransitionWeights {
    pub snow_t: f32,
    pub arid_t: f32,
    pub lush_t: f32,
}

/// Sürekli iklim değerlerinden yumuşak ekoton geçiş ağırlıkları üretir.
#[inline]
pub fn biome_transition_weights(abs_lat: f32, temp: f32, moisture: f32) -> BiomeTransitionWeights {
    let cold_temp = 1.0 - smoothstep_f32(0.16, 0.34, temp);
    let cold_lat = smoothstep_f32(0.88, 0.96, abs_lat);
    let snow_t = cold_temp.max(cold_lat);
    let arid_t = smoothstep_f32(0.52, 0.70, temp) * (1.0 - smoothstep_f32(0.24, 0.48, moisture));
    let lush_t = smoothstep_f32(0.54, 0.78, moisture) * smoothstep_f32(0.32, 0.56, temp);
    BiomeTransitionWeights {
        snow_t,
        arid_t,
        lush_t,
    }
}

/// Biyom sınırlarında keskin çizgi yerine 3 ölçekli organik ekoton dalgası ile biyom seçimi.
#[inline]
pub fn classify_biome_dithered(
    abs_lat: f32,
    temp: f32,
    moisture: f32,
    wx: f32,
    wz: f32,
    seed: u64,
) -> BiomeId {
    let dt_macro = (crate::terrain_noise::vnoise2(wx * 0.0028, wz * 0.0028, seed ^ 0xB10E) - 0.5) * 0.096;
    let dt_mid = (crate::terrain_noise::vnoise2(wx * 0.014, wz * 0.014, seed ^ 0xB114) - 0.5) * 0.056;
    let dt_fine = (crate::terrain_noise::vnoise2(wx * 0.065, wz * 0.065, seed ^ 0xB11E) - 0.5) * 0.028;
    let dm_macro = (crate::terrain_noise::vnoise2(wx * 0.0028 + 13.7, wz * 0.0028 - 9.2, seed ^ 0xB10F) - 0.5) * 0.096;
    let dm_mid = (crate::terrain_noise::vnoise2(wx * 0.014 - 7.1, wz * 0.014 + 11.4, seed ^ 0xB115) - 0.5) * 0.056;
    let dm_fine = (crate::terrain_noise::vnoise2(wx * 0.065 + 4.3, wz * 0.065 - 6.8, seed ^ 0xB11F) - 0.5) * 0.028;
    let dt = (dt_macro + dt_mid + dt_fine).clamp(-0.075, 0.075);
    let dm = (dm_macro + dm_mid + dm_fine).clamp(-0.075, 0.075);
    classify_biome(
        abs_lat,
        (temp + dt).clamp(0.0, 1.0),
        (moisture + dm).clamp(0.0, 1.0),
    )
}
