use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.38,
        sky_hor_sun: [0.74, 0.80, 0.68],
        sky_zen_sun: [0.36, 0.48, 0.54],
        sky_zen_anti: [0.26, 0.38, 0.46],

        ambient_mult: 0.78,
        sun_max_elev: 0.44,

        fog_tint: [0.84, 0.94, 0.86],
        fog_density_mult: 1.52,
        fog_far_col: [0.50, 0.58, 0.48],
        fog_far_weight: 0.55,
        fog_cap: 0.72,
        vol_fog_mult: 1.45,

        cloud_cov_mult: 1.18,

        water_override: 0.80,
        water_shallow: [0.08, 0.14, 0.08],
        water_mid: [0.04, 0.08, 0.05],
        water_deep: [0.018, 0.042, 0.030],
        water_shallow_far: 4.0,
        grade_shadow: [0.91, 0.97, 1.01],
        grade_highlight: [0.99, 1.02, 0.94],
        grade_saturation: 0.94,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
