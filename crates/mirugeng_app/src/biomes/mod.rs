//! Veri-odaklı biyom atmosfer, ışık, bulut ve su profilleri.
//!
//! Her biyomun kendi dosyası vardır; gökyüzü, sis, güneş, bulut gölgesi ve su renkleri
//! shader'lara `if (desert)` yazmak yerine `MeshSceneUniforms` üzerinden GPU'ya gönderilir.

use mirugeng_voxel::biome_gen::BiomeId;

pub mod badlands;
pub mod desert;
pub mod forest;
pub mod jungle;
pub mod mediterranean;
pub mod swamp;
pub mod taiga;
pub mod tundra;
pub mod volcanic;

#[derive(Clone, Copy, Debug)]
pub struct BiomeAtmosphereProfile {
    pub sky_override: f32,
    pub sky_hor_sun: [f32; 3],
    pub sky_zen_sun: [f32; 3],
    pub sky_zen_anti: [f32; 3],

    pub sun_tint: [f32; 3],
    pub sun_tint_weight: f32,
    pub sun_int_mult: f32,
    pub ambient_mult: f32,
    pub sun_max_elev: f32,

    pub fog_tint: [f32; 3],
    pub fog_density_mult: f32,
    pub fog_far_col: [f32; 3],
    pub fog_far_weight: f32,
    pub fog_cap: f32,
    pub vol_fog_mult: f32,

    pub cloud_cov_mult: f32,
    pub cloud_shadow_col: [f32; 3],
    pub cloud_shadow_weight: f32,
    pub cloud_ext_mult: f32,

    pub water_override: f32,
    pub water_shallow: [f32; 3],
    pub water_mid: [f32; 3],
    pub water_deep: [f32; 3],
    pub water_spec_mult: f32,
    pub water_shallow_far: f32,

    pub grade_shadow: [f32; 3],
    pub grade_highlight: [f32; 3],
    pub grade_saturation: f32,
    pub grade_strength: f32,
}

impl BiomeAtmosphereProfile {
    pub const fn default_neutral() -> Self {
        Self {
            sky_override: 0.0,
            sky_hor_sun: [1.0, 1.0, 1.0],
            sky_zen_sun: [0.35, 0.55, 0.85],
            sky_zen_anti: [0.22, 0.44, 0.80],

            sun_tint: [1.05, 0.94, 0.78],
            sun_tint_weight: 0.0,
            sun_int_mult: 1.0,
            ambient_mult: 1.0,
            sun_max_elev: 1.0,

            fog_tint: [1.0, 1.0, 1.0],
            fog_density_mult: 1.0,
            fog_far_col: [0.55, 0.68, 0.86],
            fog_far_weight: 0.0,
            fog_cap: 0.50,
            vol_fog_mult: 1.0,

            cloud_cov_mult: 1.0,
            cloud_shadow_col: [0.24, 0.34, 0.58],
            cloud_shadow_weight: 0.0,
            cloud_ext_mult: 1.0,

            water_override: 0.0,
            water_shallow: [0.055, 0.320, 0.295],
            water_mid: [0.018, 0.105, 0.125],
            water_deep: [0.008, 0.042, 0.062],
            water_spec_mult: 1.0,
            water_shallow_far: 8.5,

            grade_shadow: [0.93, 0.97, 1.05],
            grade_highlight: [1.02, 1.01, 0.99],
            grade_saturation: 1.0,
            grade_strength: 1.0,
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lf = |a: f32, b: f32| a + (b - a) * t;
        let l3 = |a: [f32; 3], b: [f32; 3]| [lf(a[0], b[0]), lf(a[1], b[1]), lf(a[2], b[2])];
        Self {
            sky_override: lf(self.sky_override, other.sky_override),
            sky_hor_sun: l3(self.sky_hor_sun, other.sky_hor_sun),
            sky_zen_sun: l3(self.sky_zen_sun, other.sky_zen_sun),
            sky_zen_anti: l3(self.sky_zen_anti, other.sky_zen_anti),

            sun_tint: l3(self.sun_tint, other.sun_tint),
            sun_tint_weight: lf(self.sun_tint_weight, other.sun_tint_weight),
            sun_int_mult: lf(self.sun_int_mult, other.sun_int_mult),
            ambient_mult: lf(self.ambient_mult, other.ambient_mult),
            sun_max_elev: lf(self.sun_max_elev, other.sun_max_elev),

            fog_tint: l3(self.fog_tint, other.fog_tint),
            fog_density_mult: lf(self.fog_density_mult, other.fog_density_mult),
            fog_far_col: l3(self.fog_far_col, other.fog_far_col),
            fog_far_weight: lf(self.fog_far_weight, other.fog_far_weight),
            fog_cap: lf(self.fog_cap, other.fog_cap),
            vol_fog_mult: lf(self.vol_fog_mult, other.vol_fog_mult),

            cloud_cov_mult: lf(self.cloud_cov_mult, other.cloud_cov_mult),
            cloud_shadow_col: l3(self.cloud_shadow_col, other.cloud_shadow_col),
            cloud_shadow_weight: lf(self.cloud_shadow_weight, other.cloud_shadow_weight),
            cloud_ext_mult: lf(self.cloud_ext_mult, other.cloud_ext_mult),

            water_override: lf(self.water_override, other.water_override),
            water_shallow: l3(self.water_shallow, other.water_shallow),
            water_mid: l3(self.water_mid, other.water_mid),
            water_deep: l3(self.water_deep, other.water_deep),
            water_spec_mult: lf(self.water_spec_mult, other.water_spec_mult),
            water_shallow_far: lf(self.water_shallow_far, other.water_shallow_far),

            grade_shadow: l3(self.grade_shadow, other.grade_shadow),
            grade_highlight: l3(self.grade_highlight, other.grade_highlight),
            grade_saturation: lf(self.grade_saturation, other.grade_saturation),
            grade_strength: lf(self.grade_strength, other.grade_strength),
        }
    }
}

pub fn profile_for_biome(biome: BiomeId) -> BiomeAtmosphereProfile {
    match biome {
        BiomeId::Desert => desert::profile(),
        BiomeId::Badlands => badlands::profile(),
        BiomeId::Volcanic => volcanic::profile(),
        BiomeId::Tundra => tundra::profile(),
        BiomeId::Taiga => taiga::profile(),
        BiomeId::Jungle => jungle::profile(),
        BiomeId::Swamp => swamp::profile(),
        BiomeId::Mediterranean => mediterranean::profile(),
        BiomeId::TemperateForest | _ => forest::profile(),
    }
}
