use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.35,
        sky_hor_sun: [0.84, 0.94, 0.88],
        sky_zen_sun: [0.26, 0.52, 0.74],
        sky_zen_anti: [0.18, 0.42, 0.68],

        ambient_mult: 0.88,
        sun_max_elev: 0.58,

        fog_tint: [0.84, 0.98, 0.90],
        fog_density_mult: 1.28,
        fog_far_col: [0.46, 0.62, 0.58],
        fog_far_weight: 0.45,
        fog_cap: 0.62,
        vol_fog_mult: 1.35,

        cloud_cov_mult: 1.15,

        water_override: 0.55,
        water_shallow: [0.04, 0.32, 0.26],
        water_mid: [0.016, 0.16, 0.16],
        water_deep: [0.006, 0.07, 0.09],
        grade_shadow: [0.91, 0.99, 1.02],
        grade_highlight: [1.02, 1.03, 0.95],
        grade_saturation: 1.06,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
