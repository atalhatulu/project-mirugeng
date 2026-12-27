use super::BiomeAtmosphereProfile;

pub fn profile() -> BiomeAtmosphereProfile {
    BiomeAtmosphereProfile {
        sky_override: 0.72,
        sky_hor_sun: [0.76, 0.34, 0.22],
        sky_zen_sun: [0.22, 0.14, 0.14],
        sky_zen_anti: [0.14, 0.11, 0.13],

        sun_tint: [1.14, 0.62, 0.38],
        sun_tint_weight: 0.60,
        ambient_mult: 0.55,
        sun_max_elev: 0.36,

        fog_tint: [0.88, 0.48, 0.40],
        fog_density_mult: 1.48,
        fog_far_col: [0.42, 0.22, 0.18],
        fog_far_weight: 0.75,
        fog_cap: 0.72,
        vol_fog_mult: 1.35,

        cloud_cov_mult: 1.15,
        cloud_shadow_col: [0.24, 0.16, 0.15],
        cloud_shadow_weight: 0.62,

        water_override: 0.85,
        water_shallow: [0.16, 0.10, 0.08],
        water_mid: [0.08, 0.05, 0.05],
        water_deep: [0.03, 0.02, 0.025],
        grade_shadow: [0.94, 0.94, 0.98],
        grade_highlight: [1.07, 0.97, 0.90],
        grade_saturation: 0.96,
        grade_strength: 1.0,
        ..BiomeAtmosphereProfile::default_neutral()
    }
}
