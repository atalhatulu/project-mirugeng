use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.22,
        sky_hor_sun: [0.92, 0.96, 1.00],
        sky_zen_sun: [0.28, 0.52, 0.84],
        sky_zen_anti: [0.18, 0.40, 0.78],

        sun_max_elev: 0.62,

        fog_tint: [0.98, 1.00, 0.96],
        fog_density_mult: 1.08,
        fog_far_col: [0.52, 0.66, 0.80],
        fog_far_weight: 0.30,

        water_override: 0.45,
        water_shallow: [0.04, 0.28, 0.28],
        water_mid: [0.015, 0.14, 0.20],
        water_deep: [0.006, 0.06, 0.12],
        grade_shadow: [0.92, 0.97, 1.04],
        grade_highlight: [1.03, 1.01, 0.96],
        grade_saturation: 1.03,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
