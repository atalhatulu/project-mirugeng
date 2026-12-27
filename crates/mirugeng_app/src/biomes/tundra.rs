use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.35,
        sky_hor_sun: [0.84, 0.94, 1.06],
        sky_zen_sun: [0.28, 0.48, 0.82],
        sky_zen_anti: [0.18, 0.36, 0.74],

        sun_tint: [0.94, 0.98, 1.08],
        sun_tint_weight: 0.35,
        sun_max_elev: 0.28,

        fog_tint: [0.82, 0.94, 1.15],
        fog_density_mult: 1.14,
        fog_far_col: [0.68, 0.80, 0.94],
        fog_far_weight: 0.45,
        fog_cap: 0.60,
        vol_fog_mult: 1.15,

        cloud_cov_mult: 0.92,

        water_override: 0.65,
        water_shallow: [0.06, 0.24, 0.34],
        water_mid: [0.02, 0.11, 0.22],
        water_deep: [0.008, 0.045, 0.11],
        grade_shadow: [0.90, 0.96, 1.08],
        grade_highlight: [0.98, 1.01, 1.05],
        grade_saturation: 0.98,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
