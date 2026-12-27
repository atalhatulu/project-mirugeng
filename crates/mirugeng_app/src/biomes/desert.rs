use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.74,
        sky_hor_sun: [1.32, 0.96, 0.56],
        sky_zen_sun: [0.22, 0.48, 0.86],
        sky_zen_anti: [0.14, 0.36, 0.78],

        sun_tint: [1.10, 0.92, 0.68],
        sun_tint_weight: 0.65,
        sun_int_mult: 1.04,
        ambient_mult: 0.90,
        sun_max_elev: 0.30,

        fog_tint: [1.26, 1.02, 0.72],
        fog_density_mult: 1.65,
        fog_far_col: [0.84, 0.72, 0.56],
        fog_far_weight: 0.68,
        fog_cap: 0.68,
        vol_fog_mult: 0.65,

        cloud_cov_mult: 0.88,
        cloud_shadow_col: [0.32, 0.34, 0.44],
        cloud_shadow_weight: 0.55,
        cloud_ext_mult: 1.05,

        water_override: 1.0,
        water_shallow: [0.11, 0.30, 0.29],
        water_mid: [0.045, 0.165, 0.205],
        water_deep: [0.018, 0.075, 0.125],
        water_spec_mult: 1.45,
        water_shallow_far: 5.5,

        grade_shadow: [0.95, 0.95, 1.02],
        grade_highlight: [1.06, 1.01, 0.93],
        grade_saturation: 0.98,
        grade_strength: 1.0,
    }
}
