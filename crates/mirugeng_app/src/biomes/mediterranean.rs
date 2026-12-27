use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.68,
        sky_hor_sun: [1.14, 1.06, 0.94],
        sky_zen_sun: [0.10, 0.36, 0.84],
        sky_zen_anti: [0.07, 0.28, 0.76],

        sun_tint: [1.10, 0.98, 0.80],
        sun_tint_weight: 0.44,
        sun_int_mult: 1.05,
        ambient_mult: 0.94,
        sun_max_elev: 0.42,

        fog_tint: [1.08, 1.04, 0.98],
        fog_density_mult: 1.32,
        fog_far_col: [0.68, 0.78, 0.92],
        fog_far_weight: 0.56,
        fog_cap: 0.62,
        vol_fog_mult: 1.00,

        cloud_cov_mult: 0.78,
        cloud_shadow_col: [0.24, 0.32, 0.48],
        cloud_shadow_weight: 0.35,
        cloud_ext_mult: 1.12,

        water_override: 0.92,
        water_shallow: [0.06, 0.38, 0.39],
        water_mid: [0.022, 0.19, 0.30],
        water_deep: [0.008, 0.075, 0.175],
        water_spec_mult: 1.55,
        water_shallow_far: 6.2,

        grade_shadow: [0.91, 0.96, 1.07],
        grade_highlight: [1.05, 1.02, 0.94],
        grade_saturation: 1.02,
        grade_strength: 1.0,
    }
}
