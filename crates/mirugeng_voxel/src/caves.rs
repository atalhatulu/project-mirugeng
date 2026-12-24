//! Katman -1: Yeraltı kaya katmanları, katman taşı (bedrock) ve 3B mağara ağları.
//!
//! Derinlik bantları deniz seviyesine (`LANDSCAPE_WATER_Y_M = 0.0`) göre sabitlenir;
//! yüzey mağara ağızları ise yerel `surf_h` değerine göre göreceli açılır. Böylece
//! ileride yapılacak biyom/arazi geçişi güncellemeleri yeraltı katmanını bozmaz.

use crate::material;
use crate::terrain_noise::vnoise2;

/// Katman taşı (bedrock) tavan yüksekliği (metre, deniz seviyesi = 0.0 m).
pub const BEDROCK_TOP_Y_M: f32 = -128.0;
/// Üst taştan derin kayrağa (`DEEPSLATE`) geçiş derinliği (metre).
pub const DEEPSLATE_START_Y_M: f32 = -42.0;
/// Kazı ve inşa işlemlerinin inebileceği en alt `12.5 cm` voksel Y indeksi (`-128.0 / 0.125`).
pub const MIN_EDITABLE_VOX_Y: i32 = -1024;

#[inline]
fn hash3_seed(ix: i32, iy: i32, iz: i32, seed: u64) -> f32 {
    let mut h = (ix as i64 as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
        ^ (iy as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (iz as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    // -1.0 .. +1.0
    ((h & 0x00FF_FFFF) as f32 / 8_388_607.5) - 1.0
}

/// Hızlı, tahsissiz 3B değer gürültüsü (`-1.0 .. +1.0`).
#[inline]
pub fn vnoise3(x: f32, y: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);

    let c000 = hash3_seed(ix, iy, iz, seed);
    let c100 = hash3_seed(ix + 1, iy, iz, seed);
    let c010 = hash3_seed(ix, iy + 1, iz, seed);
    let c110 = hash3_seed(ix + 1, iy + 1, iz, seed);
    let c001 = hash3_seed(ix, iy, iz + 1, seed);
    let c101 = hash3_seed(ix + 1, iy, iz + 1, seed);
    let c011 = hash3_seed(ix, iy + 1, iz + 1, seed);
    let c111 = hash3_seed(ix + 1, iy + 1, iz + 1, seed);

    let x00 = c000 + (c100 - c000) * ux;
    let x10 = c010 + (c110 - c010) * ux;
    let x01 = c001 + (c101 - c001) * ux;
    let x11 = c011 + (c111 - c011) * ux;

    let y0 = x00 + (x10 - x00) * uy;
    let y1 = x01 + (x11 - x01) * uy;
    y0 + (y1 - y0) * uz
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Verilen dünya koordinatı katman taşı (bedrock) bölgesinde mi?
#[inline]
pub fn is_bedrock(wx: f32, wy: f32, wz: f32, seed: u64) -> bool {
    if wy <= BEDROCK_TOP_Y_M {
        return true;
    }
    if wy >= BEDROCK_TOP_Y_M + 3.0 {
        return false;
    }
    let n = vnoise2(wx * 0.18, wz * 0.18, seed ^ 0xBED0_1001);
    wy <= BEDROCK_TOP_Y_M + n * 3.0
}

/// Yeraltı ana kaya malzemesini döndürür (`BEDROCK`, `DEEPSLATE` veya `STONE`).
#[inline]
pub fn underground_rock_material(wx: f32, wy: f32, wz: f32, seed: u64) -> u8 {
    if is_bedrock(wx, wy, wz, seed) {
        return material::BEDROCK;
    }
    let n = vnoise2(wx * 0.04, wz * 0.04, seed ^ 0xD339_2002) * 2.0 - 1.0;
    let transition_y = DEEPSLATE_START_Y_M + n * 5.0;
    if wy < transition_y {
        material::DEEPSLATE
    } else {
        material::STONE
    }
}

/// 3B tünel (spaghetti) + derin salon (cheese) mağara boşluğu sorgusu.
#[inline]
pub fn is_cave_air(
    wx: f32,
    wy: f32,
    wz: f32,
    surf_h: f32,
    local_water_y: f32,
    seed: u64,
) -> bool {
    // 1. Katman taşı zonu asla oyulmaz.
    if wy <= BEDROCK_TOP_Y_M + 2.5 || wy > surf_h {
        return false;
    }
    // 2. Deniz ve nehir tabanı çatısı korunur (sular mağaraya dolmasın).
    if surf_h <= local_water_y + 2.0 && wy > surf_h - 8.0 {
        return false;
    }

    let depth = surf_h - wy;
    // 3. Yüzey mağara ağzı maskesi (yalnızca kuru arazide seyrek giriş bölgeleri).
    let in_entrance_zone = surf_h > local_water_y + 4.5
        && vnoise2(wx * 0.0085, wz * 0.0085, seed ^ 0xCA7E_0001) > 0.72;

    if !in_entrance_zone && depth < 3.5 {
        return false;
    }

    // 4. Kıvrımlı tünel (spaghetti) mağara ağı.
    let n1 = vnoise3(wx * 0.022, wy * 0.028, wz * 0.022, seed ^ 0x59A6_1101);
    let n2 = vnoise3(
        wx * 0.022 + 37.3,
        wy * 0.028 - 19.1,
        wz * 0.022 + 53.7,
        seed ^ 0x59A6_2202,
    );
    let tunnel_r2 = n1 * n1 + n2 * n2;
    let base_thresh = if in_entrance_zone || wy < -30.0 {
        0.032
    } else {
        0.024
    };
    let surface_fade = if in_entrance_zone {
        1.0
    } else {
        smoothstep(3.5, 11.5, depth)
    };
    let floor_fade = smoothstep(BEDROCK_TOP_Y_M + 2.5, BEDROCK_TOP_Y_M + 10.0, wy);
    let thresh = base_thresh * surface_fade * floor_fade;
    if tunnel_r2 < thresh {
        return true;
    }

    // 5. Geniş derin mağara salonları (cheese caverns).
    if wy < -18.0 && depth > 12.0 {
        let ch = vnoise3(wx * 0.011, wy * 0.016, wz * 0.011, seed ^ 0xC4E5_3303);
        let detail = vnoise3(wx * 0.035, wy * 0.040, wz * 0.035, seed ^ 0xC4E5_4404) * 0.14;
        let top_fade = 1.0 - smoothstep(-32.0, -18.0, wy);
        let bot_fade = smoothstep(BEDROCK_TOP_Y_M + 4.0, BEDROCK_TOP_Y_M + 18.0, wy);
        let chamber_val = (ch + detail) * top_fade * bot_fade;
        if chamber_val > 0.64 {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bedrock_floor_is_solid_and_never_carved() {
        let seed = 421_337u64;
        for i in -4..=4 {
            let wx = i as f32 * 17.5;
            let wz = i as f32 * -13.2;
            assert!(is_bedrock(wx, BEDROCK_TOP_Y_M, wz, seed));
            assert!(is_bedrock(wx, BEDROCK_TOP_Y_M - 8.0, wz, seed));
            assert_eq!(
                underground_rock_material(wx, BEDROCK_TOP_Y_M - 1.0, wz, seed),
                material::BEDROCK
            );
            assert!(!is_cave_air(wx, BEDROCK_TOP_Y_M, wz, 40.0, 0.0, seed));
            assert!(!is_cave_air(wx, BEDROCK_TOP_Y_M + 2.0, wz, 40.0, 0.0, seed));
        }
    }

    #[test]
    fn test_deepslate_and_stone_depth_bands() {
        let seed = 99_123u64;
        for i in 0..16 {
            let wx = i as f32 * 23.0;
            let wz = i as f32 * -19.0;
            assert_eq!(
                underground_rock_material(wx, -55.0, wz, seed),
                material::DEEPSLATE
            );
            assert_eq!(
                underground_rock_material(wx, -25.0, wz, seed),
                material::STONE
            );
        }
    }

    #[test]
    fn test_caves_carve_underground_and_protect_seabed_roof() {
        let seed = 421_337u64;
        let mut tunnel_hits = 0usize;
        let mut chamber_hits = 0usize;
        for iz in 0..24 {
            for ix in 0..24 {
                let wx = ix as f32 * 6.0;
                let wz = iz as f32 * 6.0;
                // Deniz/nehir tabanı çatısı korunmalı.
                for wy in [-7.0f32, -5.0, -3.0, -2.0] {
                    assert!(
                        !is_cave_air(wx, wy, wz, -2.0, 0.0, seed),
                        "Su alti taban catisi oyulmamali: ({wx}, {wy}, {wz})"
                    );
                }
                for wy in -28..-8 {
                    if is_cave_air(wx, wy as f32, wz, 30.0, 0.0, seed) {
                        tunnel_hits += 1;
                    }
                }
                for wy in -110..-45 {
                    if is_cave_air(wx, wy as f32, wz, 30.0, 0.0, seed) {
                        chamber_hits += 1;
                    }
                }
            }
        }
        assert!(tunnel_hits > 0, "Yeraltinda tunel magarasi olusmali");
        assert!(chamber_hits > 0, "Derinde magara salonu olusmali");
    }
}
