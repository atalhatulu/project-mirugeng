use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.55,
        sky_hor_sun: [1.14, 0.78, 0.52],
        sky_zen_sun: [0.34, 0.48, 0.76],
        sky_zen_anti: [0.20, 0.36, 0.72],

        sun_tint: [1.12, 0.88, 0.64],
        sun_tint_weight: 0.45,
        ambient_mult: 0.56,
        sun_max_elev: 0.34,

        fog_tint: [1.12, 0.92, 0.78],
        fog_density_mult: 1.05,
        fog_far_col: [0.80, 0.54, 0.40],
        fog_far_weight: 0.62,
        vol_fog_mult: 1.15,

        cloud_cov_mult: 0.65,
        cloud_shadow_col: [0.24, 0.16, 0.16],
        cloud_shadow_weight: 0.65,

        water_override: 0.72,
        water_shallow: [0.24, 0.18, 0.12],
        water_mid: [0.12, 0.10, 0.08],
        water_deep: [0.05, 0.05, 0.05],
        grade_shadow: [0.93, 0.95, 1.04],
        grade_highlight: [1.07, 0.99, 0.92],
        grade_saturation: 1.04,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
