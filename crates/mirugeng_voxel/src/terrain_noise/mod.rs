//! Prosedürel gürültü, 2 km Ada iklimi ve yükseklik haritası.

mod config;
mod infinite;
mod island;
#[cfg(test)]
pub(crate) static TEST_CFG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(test)]
mod tests;

pub use config::{active_world_gen_config, set_active_world_gen_config, WorldGenConfig};
pub use island::{island_seed_basis, IslandBlueprint};
use island::sample_island_1km_m;

use crate::hash3_f32;

#[inline]
pub(crate) fn hash2_seed(ix: i32, iz: i32, seed: u64) -> f32 {
    let s = (seed as i32).wrapping_mul(1_664_525);
    hash3_f32(ix.wrapping_add(s), 137, iz.wrapping_sub(s))
}

/// 2D Simplex gradyan gürültüsü (`[0.0, 1.0]`):
/// Eski kare-ızgara Value Noise (`vnoise2`) yerine eşkenar üçgen kafesi kullanır;
/// böylece arazide satır-sütun hizalı kare yastık / yumurta kolisi artefaktı oluşmaz.
#[inline]
fn simplex_grad2(ix: i32, iz: i32, seed: u64, dx: f32, dz: f32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iz as u32).wrapping_mul(668_265_263))
        .wrapping_add((seed as u32).wrapping_mul(1_442_695_041))
        .wrapping_add(((seed >> 32) as u32).wrapping_mul(2_246_822_519));
    h ^= h >> 13;
    h = h.wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    const GRADS: [(f32, f32); 16] = [
        (1.0, 0.0),
        (0.923_879_5, 0.382_683_43),
        (0.707_106_77, 0.707_106_77),
        (0.382_683_43, 0.923_879_5),
        (0.0, 1.0),
        (-0.382_683_43, 0.923_879_5),
        (-0.707_106_77, 0.707_106_77),
        (-0.923_879_5, 0.382_683_43),
        (-1.0, 0.0),
        (-0.923_879_5, -0.382_683_43),
        (-0.707_106_77, -0.707_106_77),
        (-0.382_683_43, -0.923_879_5),
        (0.0, -1.0),
        (0.382_683_43, -0.923_879_5),
        (0.707_106_77, -0.707_106_77),
        (0.923_879_5, -0.382_683_43),
    ];
    let (gx, gz) = GRADS[(h & 15) as usize];
    gx * dx + gz * dz
}

pub fn vnoise2(x: f32, z: f32, seed: u64) -> f32 {
    const F2: f32 = 0.366_025_4;
    const G2: f32 = 0.211_324_87;

    let s = (x + z) * F2;
    let i = (x + s).floor() as i32;
    let j = (z + s).floor() as i32;
    let t = (i + j) as f32 * G2;
    let x0 = x - (i as f32 - t);
    let z0 = z - (j as f32 - t);

    let (i1, j1) = if x0 > z0 { (1, 0) } else { (0, 1) };
    let x1 = x0 - i1 as f32 + G2;
    let z1 = z0 - j1 as f32 + G2;
    let x2 = x0 - 1.0 + 2.0 * G2;
    let z2 = z0 - 1.0 + 2.0 * G2;

    let mut n = 0.0f32;
    let t0 = 0.5 - x0 * x0 - z0 * z0;
    if t0 > 0.0 {
        let t02 = t0 * t0;
        n += t02 * t02 * simplex_grad2(i, j, seed, x0, z0);
    }
    let t1 = 0.5 - x1 * x1 - z1 * z1;
    if t1 > 0.0 {
        let t12 = t1 * t1;
        n += t12 * t12 * simplex_grad2(i + i1, j + j1, seed, x1, z1);
    }
    let t2 = 0.5 - x2 * x2 - z2 * z2;
    if t2 > 0.0 {
        let t22 = t2 * t2;
        n += t22 * t22 * simplex_grad2(i + 1, j + 1, seed, x2, z2);
    }
    (n * 45.230_65 * 0.5 + 0.5).clamp(0.0, 1.0)
}

pub(super) fn fbm2(mut x: f32, mut z: f32, seed: u64, octaves: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    for i in 0..octaves {
        sum += vnoise2(x, z, seed.wrapping_add(i as u64 * 1013)) * amp;
        norm += amp;
        // Oktavlar arası 36.87° ortogonal rotasyon: eksen hizalanmasını tamamen kırar
        let nx = (0.8 * x - 0.6 * z) * 2.03;
        let nz = (0.6 * x + 0.8 * z) * 2.03;
        x = nx;
        z = nz;
        amp *= 0.5;
    }
    sum / norm
}

#[inline]
pub(super) fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// İklim modeli: 2 km ada modunda ılıman yeşil çayır/orman; sonsuz modda geniş ölçekli çok-biyomlu domain-warped iklim.
/// Dönen değerler: `(abs_lat, temp, moisture, raw_lat)`.
#[inline]
pub fn sample_planet_climate(wx: f32, wz: f32, h_m: f32, seed: u64) -> (f32, f32, f32, f32) {
    if active_world_gen_config().is_island_mode() {
        let m_var = fbm2(wx * 0.0045 + 3.1, wz * 0.0045 - 2.7, seed ^ 0x151A, 2);
        let moisture = (0.46 + m_var * 0.20).clamp(0.42, 0.68);
        (0.34, 0.56, moisture, 0.34)
    } else {
        let warp_x = (fbm2(wx * 0.00035 + 11.3, wz * 0.00035 - 7.1, seed ^ 0xA11A, 2) - 0.5) * 220.0;
        let warp_z = (fbm2(wx * 0.00035 - 5.9, wz * 0.00035 + 9.4, seed ^ 0xB22B, 2) - 0.5) * 220.0;
        let cwx = wx + warp_x;
        let cwz = wz + warp_z;
        let t_var = fbm2(cwx * 0.00055 - 4.7, cwz * 0.00055 + 6.2, seed ^ 0xC110, 2);
        let m_var = fbm2(cwx * 0.00062 + 3.1, cwz * 0.00062 - 2.7, seed ^ 0x151A, 2);
        let t_c = ((t_var - 0.5) * 2.15 + 0.5).clamp(0.0, 1.0);
        let m_c = ((m_var - 0.5) * 2.15 + 0.5).clamp(0.0, 1.0);
        let mut moisture = (0.04 + m_c * 0.92).clamp(0.04, 0.96);
        let base_temp = (0.02 + t_c * 0.94).clamp(0.02, 0.96);
        let alt_cool = if h_m > 105.0 && !(base_temp > 0.72 && moisture < 0.26) {
            ((h_m - 105.0) / 150.0).clamp(0.0, 0.32)
        } else {
            0.0
        };
        let mut temp = (base_temp - alt_cool).clamp(0.02, 0.96);
        let mut abs_lat = (1.0 - temp).clamp(0.04, 0.96);

        let r = wx.hypot(wz);
        if r < 180.0 {
            let spawn_t = smoothstep_f32(180.0, 90.0, r);
            temp = temp * (1.0 - spawn_t) + 0.34 * spawn_t;
            moisture = moisture * (1.0 - spawn_t) + 0.54 * spawn_t;
            abs_lat = abs_lat * (1.0 - spawn_t) + 0.44 * spawn_t;
        }
        (abs_lat, temp, moisture, abs_lat)
    }
}

/// Verilen `(wx, wz)` konumundaki ada arazi yüksekliğini (metre) döndürür.
pub fn sample_landscape_height_m(wx: f32, wz: f32, seed: u64) -> f32 {
    sample_landscape_full_m(wx, wz, seed).0
}

/// Verilen `(wx, wz)` konumundaki yerel su yüzeyi yüksekliğini (metre) döndürür.
pub fn sample_local_water_y_m(wx: f32, wz: f32, seed: u64) -> f32 {
    sample_landscape_full_m(wx, wz, seed).2
}

/// Verilen `(wx, wz)` konumundaki biyom kimliğini döndürür.
pub fn sample_biome_at(wx: f32, wz: f32, seed: u64) -> crate::biome_gen::BiomeId {
    let h_m = sample_landscape_height_m(wx, wz, seed);
    let (abs_lat, temp, moisture, _) = sample_planet_climate(wx, wz, h_m, seed);
    crate::biome_gen::classify_biome_dithered(abs_lat, temp, moisture, wx, wz, seed)
}

#[inline]
pub(crate) fn sample_landscape_full_m(wx: f32, wz: f32, seed: u64) -> (f32, f32, f32) {
    if active_world_gen_config().is_island_mode() {
        sample_island_1km_m(wx, wz, seed)
    } else {
        infinite::sample_infinite_world_m(wx, wz, seed)
    }
}
