use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.32,
        sky_hor_sun: [0.80, 0.88, 0.96],
        sky_zen_sun: [0.24, 0.44, 0.74],
        sky_zen_anti: [0.16, 0.34, 0.66],

        ambient_mult: 0.88,
        sun_max_elev: 0.46,

        fog_tint: [0.90, 0.96, 1.04],
        fog_density_mult: 1.12,
        fog_far_col: [0.56, 0.68, 0.78],
        fog_far_weight: 0.42,
        vol_fog_mult: 1.15,

        water_override: 0.55,
        water_shallow: [0.04, 0.22, 0.30],
        water_mid: [0.015, 0.10, 0.19],
        water_deep: [0.006, 0.04, 0.09],
        grade_shadow: [0.91, 0.96, 1.06],
        grade_highlight: [1.00, 1.01, 1.03],
        grade_saturation: 0.99,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
