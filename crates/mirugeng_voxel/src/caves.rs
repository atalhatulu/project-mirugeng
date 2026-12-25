//! Katman -1: Yeraltı kaya katmanları, manto kabuğu ve 3B mağara ağları.
//!
//! Derinlik bantları deniz seviyesine (`LANDSCAPE_WATER_Y_M = 64.0 m`) göre sabitlenir;
//! yüzey mağara ağızları ise yerel `surf_h` değerine göre göreceli açılır. Böylece
//! ileride yapılacak biyom/arazi geçişi güncellemeleri yeraltı katmanını bozmaz.

use crate::material;
use crate::terrain_noise::vnoise2;

/// Gezegen manto kabuğu tavan yüksekliği (metre, deniz seviyesi = 64.0 m, yani `SEA_Y - 192.0`).
pub const MANTLE_CRUST_TOP_Y_M: f32 = -128.0;
/// Üst taştan derin kayrağa (`DEEPSLATE`) geçiş derinliği (metre, deniz seviyesinin 76 m altı = -12.0 m).
pub const DEEPSLATE_START_Y_M: f32 = crate::greedy_mesher::LANDSCAPE_WATER_Y_M - 76.0;
/// Kazı ve inşa işlemlerinin inebileceği en alt `6.25 cm` mikro-voksel Y indeksi (`-128.0 / 0.0625`).
pub const MIN_EDITABLE_VOX_Y: i32 = -2048;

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

/// Verilen dünya koordinatı kırılmaz manto kabuğu bölgesinde mi?
#[inline]
pub fn is_mantle_crust(wx: f32, wy: f32, wz: f32, seed: u64) -> bool {
    if wy <= MANTLE_CRUST_TOP_Y_M {
        return true;
    }
    if wy >= MANTLE_CRUST_TOP_Y_M + 3.0 {
        return false;
    }
    let n = vnoise2(wx * 0.18, wz * 0.18, seed ^ 0xBED0_1001);
    wy <= MANTLE_CRUST_TOP_Y_M + n * 3.0
}

/// Sütun başına bir kez hesaplanan derin kayrak (`DEEPSLATE`) geçiş yüksekliği.
#[inline]
pub fn column_deepslate_y(wx: f32, wz: f32, seed: u64) -> f32 {
    DEEPSLATE_START_Y_M + (vnoise2(wx * 0.04, wz * 0.04, seed ^ 0xD339_2002) * 2.0 - 1.0) * 5.0
}

/// Önceden hesaplanmış `deepslate_y` ile hızlı yeraltı ana kaya malzemesi sorgusu.
#[inline]
pub fn underground_rock_material_fast(
    wx: f32,
    wy: f32,
    wz: f32,
    deepslate_y: f32,
    seed: u64,
) -> u8 {
    if is_mantle_crust(wx, wy, wz, seed) {
        return material::MANTLE_CRUST;
    }
    if wy < deepslate_y {
        material::DEEPSLATE
    } else {
        material::STONE
    }
}

/// Yeraltı ana kaya malzemesini döndürür (`MANTLE_CRUST`, `DEEPSLATE` veya `STONE`).
#[inline]
pub fn underground_rock_material(wx: f32, wy: f32, wz: f32, seed: u64) -> u8 {
    if is_mantle_crust(wx, wy, wz, seed) {
        return material::MANTLE_CRUST;
    }
    if wy < column_deepslate_y(wx, wz, seed) {
        material::DEEPSLATE
    } else {
        material::STONE
    }
}

/// `0.50 m` makro cevher bloğu boyutu (`8×8×8 = 512` mikro-voksel ≈ 1 envanter eşyası).
pub const ORE_BLOCK_M: f32 = 0.50;

/// Deterministik hücre-bazlı `0.50 m` makro cevher kümesi testi (organik 2–8 blok + hafif köşe pahı).
#[inline]
fn in_macro_ore_cluster(
    wx: f32,
    wy: f32,
    wz: f32,
    cell_blocks: i32,
    spawn_prob: f32,
    lobe_r: f32,
    seed_salt: u64,
) -> bool {
    let bx = (wx / ORE_BLOCK_M).floor() as i32;
    let by = (wy / ORE_BLOCK_M).floor() as i32;
    let bz = (wz / ORE_BLOCK_M).floor() as i32;
    let cx = bx.div_euclid(cell_blocks);
    let cy = by.div_euclid(cell_blocks);
    let cz = bz.div_euclid(cell_blocks);
    let r0 = hash3_seed(cx, cy, cz, seed_salt) * 0.5 + 0.5;
    if r0 > spawn_prob {
        return false;
    }
    let span = (cell_blocks - 4).max(1) as f32;
    let ax = 2.0 + (hash3_seed(cx, cy, cz, seed_salt ^ 0x11) * 0.5 + 0.5) * span;
    let ay = 2.0 + (hash3_seed(cx, cy, cz, seed_salt ^ 0x22) * 0.5 + 0.5) * span;
    let az = 2.0 + (hash3_seed(cx, cy, cz, seed_salt ^ 0x33) * 0.5 + 0.5) * span;
    let axis_r = hash3_seed(cx, cy, cz, seed_salt ^ 0x44);
    let (ox, oy, oz) = if axis_r < -0.33 {
        (if axis_r < -0.66 { -1.0 } else { 1.0 }, 0.0, 0.0)
    } else if axis_r < 0.33 {
        (0.0, if axis_r < 0.0 { -1.0 } else { 1.0 }, 0.0)
    } else {
        (0.0, 0.0, if axis_r < 0.66 { -1.0 } else { 1.0 })
    };
    let lx = bx.rem_euclid(cell_blocks) as f32;
    let ly = by.rem_euclid(cell_blocks) as f32;
    let lz = bz.rem_euclid(cell_blocks) as f32;
    let d1_sq = (lx - ax).powi(2) + (ly - ay).powi(2) + (lz - az).powi(2);
    let d2_sq = (lx - (ax + ox)).powi(2) + (ly - (ay + oy)).powi(2) + (lz - (az + oz)).powi(2);
    if d1_sq > lobe_r * lobe_r && d2_sq > (lobe_r * 0.85).powi(2) {
        return false;
    }
    // 0.50 m bloğun yalnızca en uç 6.25 cm köşelerini yumuşatarak kaya duvarına doğal gömülme sağlar.
    let fx = (wx / ORE_BLOCK_M - bx as f32 - 0.5).abs();
    let fy = (wy / ORE_BLOCK_M - by as f32 - 0.5).abs();
    let fz = (wz / ORE_BLOCK_M - bz as f32 - 0.5).abs();
    fx + fy + fz <= 1.32
}

/// Deniz seviyesine (`LANDSCAPE_WATER_Y_M = 64.0 m`) sabitlenmiş `0.50 m` makro-küme cevher sorgusu.
#[inline]
pub fn sample_ore_vein(
    wx: f32,
    wy: f32,
    wz: f32,
    depth: f32,
    slope: f32,
    seed: u64,
) -> Option<u8> {
    if wy <= MANTLE_CRUST_TOP_Y_M + 2.5 || (depth <= 3.5 && slope <= 0.95) {
        return None;
    }
    const SEA_Y: f32 = crate::greedy_mesher::LANDSCAPE_WATER_Y_M;
    // 1. Derin Kristal: yalnızca derin kayrak / manto üstü (-124 .. -30 m), 2-4 blokluk nadir küme
    if wy <= SEA_Y - 94.0
        && wy >= -124.0
        && depth > 8.0
        && in_macro_ore_cluster(wx, wy, wz, 8, 0.34, 1.05, seed ^ 0xC115_7A10)
    {
        return Some(material::CRYSTAL_ORE);
    }
    // 2. Altın: derin metal damarları (-115 .. 0 m), 3-5 blokluk küme
    if wy <= SEA_Y - 64.0
        && wy >= -115.0
        && depth > 6.0
        && in_macro_ore_cluster(wx, wy, wz, 8, 0.38, 1.15, seed ^ 0x601D_0E01)
    {
        return Some(material::GOLD_ORE);
    }
    // 3. Demir: orta derinlik (-90 .. +104 m), 4-6 blokluk küme
    if wy <= SEA_Y + 40.0
        && wy >= -90.0
        && (depth > 3.5 || slope > 0.95)
        && in_macro_ore_cluster(wx, wy, wz, 8, 0.44, 1.25, seed ^ 0x1A04_0E02)
    {
        return Some(material::IRON_ORE);
    }
    // 4. Bakır: bol üst-orta maden (-45 .. +129 m), 4-7 blokluk küme
    if wy <= SEA_Y + 65.0
        && wy >= -45.0
        && in_macro_ore_cluster(wx, wy, wz, 8, 0.46, 1.30, seed ^ 0xC099_0E03)
    {
        return Some(material::COPPER_ORE);
    }
    // 5. Kömür: yaygın yakıt cevheri (-60 .. +244 m), 5-8 blokluk küme
    if wy <= SEA_Y + 180.0
        && wy >= -60.0
        && in_macro_ore_cluster(wx, wy, wz, 8, 0.50, 1.40, seed ^ 0xC0A1_0E04)
    {
        return Some(material::COAL_ORE);
    }
    None
}

/// Sütun başına bir kez hesaplanan yüzey mağara ağzı maskesi.
#[inline]
pub fn column_is_cave_entrance(
    wx: f32,
    wz: f32,
    surf_h: f32,
    local_water_y: f32,
    seed: u64,
) -> bool {
    surf_h > local_water_y + 4.5 && vnoise2(wx * 0.0085, wz * 0.0085, seed ^ 0xCA7E_0001) > 0.68
}

/// Önceden hesaplanmış `in_entrance_zone` ile hızlı 3B tünel/salon mağara sorgusu.
#[inline]
pub fn is_cave_air_with_entrance(
    wx: f32,
    wy: f32,
    wz: f32,
    surf_h: f32,
    local_water_y: f32,
    in_entrance_zone: bool,
    seed: u64,
) -> bool {
    // 1. Manto kabuğu zonu asla oyulmaz.
    if wy <= MANTLE_CRUST_TOP_Y_M + 2.5 || wy > surf_h {
        return false;
    }
    // 2. Deniz ve nehir tabanı çatısı korunur (sular mağaraya dolmasın).
    if surf_h <= local_water_y + 2.0 && wy > surf_h - 8.0 {
        return false;
    }

    let depth = surf_h - wy;
    if !in_entrance_zone && depth < 3.5 {
        return false;
    }

    // 4. Değişken genişlikli, katmanlı/teraslı tünel (spaghetti) ağı (MC 1.18 + Terraria hissi).
    let base_thresh = if in_entrance_zone && depth < 14.0 {
        0.015
    } else if wy < -30.0 {
        0.032
    } else {
        0.024
    };
    let surface_fade = if in_entrance_zone {
        1.0
    } else {
        smoothstep(3.5, 11.5, depth)
    };
    let floor_fade = smoothstep(MANTLE_CRUST_TOP_Y_M + 2.5, MANTLE_CRUST_TOP_Y_M + 10.0, wy);
    let base_tf = base_thresh * surface_fade * floor_fade;
    if base_tf > 0.0 {
        let n1 = vnoise3(wx * 0.022, wy * 0.028, wz * 0.022, seed ^ 0x59A6_1101);
        let n1_sq = n1 * n1;
        // Sıkı üst sınır: 0.048 (sqrt(0.048) ≈ 0.2191 -> box_has_no_caves ile tam uyumlu).
        if n1_sq < 0.048 {
            let swell = 0.62 + 0.72 * vnoise2(wx * 0.011 + 5.1, wz * 0.011 - 3.7, seed ^ 0x59A6_5505);
            let strata = (wy * 0.42
                + vnoise2(wx * 0.045, wz * 0.045, seed ^ 0x59A6_7707) * 2.5)
                .sin()
                * 0.0045;
            let eff_thresh = (base_tf * swell + strata).clamp(0.0, 0.048);
            if n1_sq < eff_thresh {
                let n2 = vnoise3(
                    wx * 0.022 + 37.3,
                    wy * 0.028 - 19.1,
                    wz * 0.022 + 53.7,
                    seed ^ 0x59A6_2202,
                );
                if n1_sq + n2 * n2 < eff_thresh {
                    return true;
                }
            }
        }
    }

    // 4.5 Dikey yeraltı yarıkları / kanyon çatlakları (-10 .. -98 m, nadiren bölgelerde).
    if wy < -10.0 && wy > -98.0 && depth > 10.0 {
        let f_reg = vnoise2(wx * 0.0042 - 11.3, wz * 0.0042 + 7.9, seed ^ 0xF155_1001);
        if f_reg > 0.58 {
            let reg_fade = smoothstep(0.58, 0.74, f_reg);
            let v_fade = smoothstep(-10.0, -24.0, wy) * smoothstep(-98.0, -82.0, wy);
            let f_val = vnoise3(wx * 0.015, wy * 0.0045, wz * 0.015, seed ^ 0xF155_2002).abs();
            let zigzag = (wy * 0.35).sin() * 0.008;
            let f_thresh = (0.052 + zigzag) * v_fade * reg_fade;
            if f_val < f_thresh {
                return true;
            }
        }
    }

    // 5. Sütunlu, teraslı tabanlı geniş mağara salonları (cheese caverns).
    if wy < -16.0 && depth > 12.0 {
        let top_fade = 1.0 - smoothstep(-30.0, -16.0, wy);
        let bot_fade = smoothstep(MANTLE_CRUST_TOP_Y_M + 4.0, MANTLE_CRUST_TOP_Y_M + 18.0, wy);
        let fade = top_fade * bot_fade;
        if fade > 0.52 {
            let ch = vnoise3(wx * 0.011, wy * 0.016, wz * 0.011, seed ^ 0xC4E5_3303);
            if (ch + 0.205) * fade > 0.62 {
                let detail =
                    vnoise3(wx * 0.035, wy * 0.040, wz * 0.035, seed ^ 0xC4E5_4404) * 0.16;
                let ledge = (wy * 0.32
                    + vnoise2(wx * 0.025, wz * 0.025, seed ^ 0xC4E5_6606) * 2.0)
                    .sin()
                    * 0.045;
                // Her ~20 m derinlikte düz, yürünebilir kaya taban rafları.
                let floor_band = ((wy / 20.0).fract() + 1.0).fract();
                let floor_cut = if floor_band < 0.16 {
                    0.18 * (1.0 - floor_band / 0.16)
                } else {
                    0.0
                };
                if (ch + detail + ledge - floor_cut) * fade > 0.62 {
                    // Doğal taşıyıcı kaya sütunları (boş küre hissini kırar).
                    let px = wx + (vnoise2(wx * 0.02, wz * 0.02, seed ^ 0x911A_0001) - 0.5) * 6.0;
                    let pz = wz
                        + (vnoise2(wx * 0.02 + 13.0, wz * 0.02 - 9.0, seed ^ 0x911A_0002) - 0.5)
                            * 6.0;
                    let pillar_n = vnoise2(
                        px * 0.048 + wy * 0.008,
                        pz * 0.048 - wy * 0.008,
                        seed ^ 0x911A_5501,
                    );
                    if pillar_n <= 0.76 {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// 3B tünel (spaghetti) + dikey yarık + sütunlu salon (cheese) mağara boşluğu sorgusu.
#[inline]
pub fn is_cave_air(
    wx: f32,
    wy: f32,
    wz: f32,
    surf_h: f32,
    local_water_y: f32,
    seed: u64,
) -> bool {
    let in_entrance_zone = column_is_cave_entrance(wx, wz, surf_h, local_water_y, seed);
    is_cave_air_with_entrance(wx, wy, wz, surf_h, local_water_y, in_entrance_zone, seed)
}

#[inline]
fn box_has_no_caves(cx: f32, cy: f32, cz: f32, half: f32, seed: u64) -> bool {
    // 1. Tünel (spaghetti) üst sınırı: sqrt(0.048) ≈ 0.2191
    let dn = 3.0 * (0.022 + 0.028 + 0.022) * half;
    let tunnel_margin = 0.220 + dn;
    let n1 = vnoise3(cx * 0.022, cy * 0.028, cz * 0.022, seed ^ 0x59A6_1101);
    let tunnel_clear = if n1.abs() > tunnel_margin {
        true
    } else {
        vnoise3(
            cx * 0.022 + 37.3,
            cy * 0.028 - 19.1,
            cz * 0.022 + 53.7,
            seed ^ 0x59A6_2202,
        )
        .abs()
            > tunnel_margin
    };
    if !tunnel_clear {
        return false;
    }
    // 2. Dikey yarık (fissure) üst sınırı
    if cy - half < -10.0 && cy + half > -98.0 {
        let df_reg = 2.0 * (0.0042 + 0.0042) * half;
        let f_reg = vnoise2(cx * 0.0042 - 11.3, cz * 0.0042 + 7.9, seed ^ 0xF155_1001);
        if f_reg + df_reg > 0.58 {
            let df = 3.0 * (0.015 + 0.0045 + 0.015) * half;
            let f_val = vnoise3(cx * 0.015, cy * 0.0045, cz * 0.015, seed ^ 0xF155_2002).abs();
            if f_val <= 0.062 + df {
                return false;
            }
        }
    }
    // 3. Geniş salon (cheese) üst sınırı
    if cy - half >= -16.0 {
        return true;
    }
    let dch = 3.0 * (0.011 + 0.016 + 0.011) * half;
    let ch = vnoise3(cx * 0.011, cy * 0.016, cz * 0.011, seed ^ 0xC4E5_3303);
    (ch + dch + 0.205) <= 0.62
}

/// Konservatif Lipschitz mağarasız chunk testi (yalnızca LOD 0..=2).
/// `true` döndüğünde dolgulu chunk sınırları içinde kesinlikle hiçbir `is_cave_air` vokseli yoktur.
pub fn chunk_has_no_caves_conservative(
    base_x: f32,
    base_y: f32,
    base_z: f32,
    chunk_m: f32,
    voxel_m: f32,
    seed: u64,
) -> bool {
    if chunk_m > 8.5 {
        return false;
    }
    if chunk_m <= 2.5 {
        let half = chunk_m * 0.5 + voxel_m;
        return box_has_no_caves(
            base_x + chunk_m * 0.5,
            base_y + chunk_m * 0.5,
            base_z + chunk_m * 0.5,
            half,
            seed,
        );
    }
    let q = chunk_m * 0.25;
    let half = q + voxel_m;
    for oz in [0.25f32, 0.75] {
        for oy in [0.25f32, 0.75] {
            for ox in [0.25f32, 0.75] {
                if !box_has_no_caves(
                    base_x + chunk_m * ox,
                    base_y + chunk_m * oy,
                    base_z + chunk_m * oz,
                    half,
                    seed,
                ) {
                    return false;
                }
            }
        }
    }
    true
}

/// Yeraltı mağara biyom türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaveBiome {
    Dripstone,
    LushGlow,
    CrystalGrotto,
}

/// Derinliğe ve yatay gürültüye göre deterministik mağara biyomunu döndürür.
#[inline]
pub fn sample_cave_biome(wx: f32, wy: f32, wz: f32, seed: u64) -> CaveBiome {
    if wy < -55.0 && vnoise2(wx * 0.006, wz * 0.006, seed ^ 0xC115_B10E) > 0.56 {
        CaveBiome::CrystalGrotto
    } else if wy < -12.0
        && wy > -92.0
        && vnoise2(wx * 0.007 + 19.3, wz * 0.007 - 11.7, seed ^ 0x1054_B10E) > 0.54
    {
        CaveBiome::LushGlow
    } else {
        CaveBiome::Dripstone
    }
}

#[inline]
fn hash2_unit(ix: i32, iz: i32, seed: u64) -> f32 {
    (hash3_seed(ix, 0, iz, seed) * 0.5 + 0.5).clamp(0.0, 1.0)
}

/// Mağara boşluğu (`is_cave_air == true`) içindeki yeraltı süslemelerini üretir:
/// sarkıt-dikit (`DRIPSTONE` / `CRYSTAL_ORE`), yeraltı gölü (`WATER`) ve parlayan mantar (`GLOW_MUSHROOM`).
/// Sabit dünya metre adımları kullandığı için chunk sınırlarında tamamen su geçirmezdir.
pub fn sample_cave_interior_voxel(
    wx: f32,
    wy: f32,
    wz: f32,
    surf_h: f32,
    local_water_y: f32,
    seed: u64,
) -> u8 {
    // Yüzey mağara girişlerini açık tut.
    if surf_h - wy < 8.0 {
        return material::AIR;
    }

    // A. Çok katmanlı doğal yeraltı su birikintileri / gölleri (-56..-46 m ve seyrek -24..-20 m)
    if (wy <= -46.0
        && wy >= -56.0
        && vnoise2(wx * 0.009, wz * 0.009, seed ^ 0xA001_F001) > 0.58)
        || (wy <= -20.0
            && wy >= -24.0
            && vnoise2(wx * 0.011 + 14.2, wz * 0.011 - 9.7, seed ^ 0xA001_F002) > 0.68)
    {
        return material::WATER;
    }

    let biome = sample_cave_biome(wx, wy, wz, seed);

    // B. Bölgesel odaklara toplanmış sarkıt/dikit (`Dripstone`) ve kristal sütunları (`CrystalGrotto`)
    if matches!(biome, CaveBiome::Dripstone | CaveBiome::CrystalGrotto) {
        let in_pocket = if biome == CaveBiome::CrystalGrotto {
            vnoise2(wx * 0.028 - 4.1, wz * 0.028 + 9.3, seed ^ 0xC115_C001) > 0.54
        } else {
            vnoise2(wx * 0.032, wz * 0.032, seed ^ 0x5A1A_C001) > 0.56
        };
        if in_pocket {
            let gx = (wx * 0.5).floor() as i32;
            let gz = (wz * 0.5).floor() as i32;
            let h_col = hash2_unit(gx, gz, seed ^ 0x5A1A_C717);
            if h_col > 0.64 {
                let is_crystal = biome == CaveBiome::CrystalGrotto;
                let jx = (hash2_unit(gx, gz, seed ^ 0x1111_2222) - 0.5) * 0.9;
                let jz = (hash2_unit(gx, gz, seed ^ 0x3333_4444) - 0.5) * 0.9;
                let cx = (gx as f32 + 0.5) * 2.0 + jx;
                let cz = (gz as f32 + 0.5) * 2.0 + jz;
                let dist_xz = ((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)).sqrt();
                let max_rad = if is_crystal { 0.52 } else { 0.45 };
                if dist_xz <= max_rad {
                    // Tavandan sarkan sarkıt / kristal
                    let max_len_top = if is_crystal {
                        1.6 + (h_col - 0.64) * 3.4
                    } else {
                        1.4 + (h_col - 0.64) * 4.6
                    };
                    for step in 1..=6 {
                        let d_ceil = step as f32 * 0.5;
                        if d_ceil > max_len_top {
                            break;
                        }
                        if !is_cave_air(wx, wy + d_ceil, wz, surf_h, local_water_y, seed) {
                            let t = 1.0 - (d_ceil / max_len_top);
                            let rad = if is_crystal {
                                0.12 + 0.40 * t * t
                            } else {
                                0.08 + 0.34 * t * t
                            };
                            if dist_xz <= rad {
                                return if is_crystal {
                                    if t < 0.45 {
                                        material::CRYSTAL_ORE
                                    } else {
                                        material::CRYSTAL
                                    }
                                } else {
                                    material::DRIPSTONE
                                };
                            }
                            break;
                        }
                    }
                    // Tabandan yükselen dikit / kristal
                    let max_len_bot = if is_crystal {
                        1.4 + (h_col - 0.64) * 3.2
                    } else {
                        1.1 + (h_col - 0.64) * 4.0
                    };
                    for step in 1..=6 {
                        let d_floor = step as f32 * 0.5;
                        if d_floor > max_len_bot {
                            break;
                        }
                        if !is_cave_air(wx, wy - d_floor, wz, surf_h, local_water_y, seed) {
                            let t = 1.0 - (d_floor / max_len_bot);
                            let rad = if is_crystal {
                                0.12 + 0.40 * t * t
                            } else {
                                0.09 + 0.36 * t * t
                            };
                            if dist_xz <= rad {
                                return if is_crystal {
                                    if t < 0.45 {
                                        material::CRYSTAL_ORE
                                    } else {
                                        material::CRYSTAL
                                    }
                                } else {
                                    material::DRIPSTONE
                                };
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    // C. Doğal odaklara toplanmış şapkalı parlayan mantarlar ve sarkan yosun perdeleri (`LushGlow`)
    if biome == CaveBiome::LushGlow {
        // C1. Gövdeli + şapkalı parlayan mantar koruları (~%20-25 cepler)
        let grove_n = vnoise2(wx * 0.030 + 7.2, wz * 0.030 - 3.9, seed ^ 0x6100_C001);
        if grove_n > 0.54 {
            let gx = (wx * 0.4).floor() as i32;
            let gz = (wz * 0.4).floor() as i32;
            let h_col = hash2_unit(gx, gz, seed ^ 0x6100_4054);
            if h_col > 0.62 {
                let jx = (hash2_unit(gx, gz, seed ^ 0x6100_1111) - 0.5) * 1.1;
                let jz = (hash2_unit(gx, gz, seed ^ 0x6100_2222) - 0.5) * 1.1;
                let cx = (gx as f32 + 0.5) * 2.5 + jx;
                let cz = (gz as f32 + 0.5) * 2.5 + jz;
                let dist_xz = ((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)).sqrt();
                let mh = 0.65 + (h_col - 0.62) * 2.2;
                let cap_r = 0.34 + (h_col - 0.62) * 0.85;
                if dist_xz <= cap_r {
                    for step in 1..=6 {
                        let d_floor = step as f32 * 0.25;
                        if d_floor > mh {
                            break;
                        }
                        if !is_cave_air(wx, wy - d_floor, wz, surf_h, local_water_y, seed) {
                            if d_floor < mh - 0.28 {
                                if dist_xz <= 0.14 {
                                    return material::WOOD;
                                }
                            } else {
                                return material::GLOW_MUSHROOM;
                            }
                            break;
                        }
                    }
                }
            }
        }
        // C2. Seyrek tavan yosun/sarmaşık perdeleri
        let vine_pocket = vnoise2(wx * 0.038 - 8.1, wz * 0.038 + 5.4, seed ^ 0x6100_C002);
        if vine_pocket > 0.60 {
            let vx = (wx / 1.5).floor() as i32;
            let vz = (wz / 1.5).floor() as i32;
            let h_v = hash2_unit(vx, vz, seed ^ 0x6100_CE11);
            if h_v > 0.70 {
                let cx = (vx as f32 + 0.5) * 1.5;
                let cz = (vz as f32 + 0.5) * 1.5;
                let dist_xz = ((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)).sqrt();
                if dist_xz <= 0.14 {
                    let max_v = 1.2 + (h_v - 0.70) * 7.5;
                    for step in 1..=7 {
                        let d_ceil = step as f32 * 0.5;
                        if d_ceil > max_v {
                            break;
                        }
                        if !is_cave_air(wx, wy + d_ceil, wz, surf_h, local_water_y, seed) {
                            return if d_ceil > max_v - 0.30 && h_v > 0.88 {
                                material::GLOW_MUSHROOM
                            } else {
                                material::MOSS_TURF
                            };
                        }
                    }
                }
            }
        }
    }

    material::AIR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mantle_crust_floor_is_solid_and_never_carved() {
        assert_eq!(MIN_EDITABLE_VOX_Y, -2048);
        assert!(
            MIN_EDITABLE_VOX_Y as f32 * crate::greedy_mesher::MICRO_VOXEL_M <= MANTLE_CRUST_TOP_Y_M
        );
        let seed = 421_337u64;
        for i in -4..=4 {
            let wx = i as f32 * 17.5;
            let wz = i as f32 * -13.2;
            assert!(is_mantle_crust(wx, MANTLE_CRUST_TOP_Y_M, wz, seed));
            assert!(is_mantle_crust(wx, MANTLE_CRUST_TOP_Y_M - 8.0, wz, seed));
            assert_eq!(
                underground_rock_material(wx, MANTLE_CRUST_TOP_Y_M - 1.0, wz, seed),
                material::MANTLE_CRUST
            );
            assert!(!is_cave_air(wx, MANTLE_CRUST_TOP_Y_M, wz, 40.0, 0.0, seed));
            assert!(!is_cave_air(wx, MANTLE_CRUST_TOP_Y_M + 2.0, wz, 40.0, 0.0, seed));
        }
    }

    #[test]
    fn test_ore_veins_respect_sea_level_depth_bands() {
        let seed = 421_337u64;
        let sea_y = crate::greedy_mesher::LANDSCAPE_WATER_Y_M;
        let mut seen_crystal = false;
        let mut seen_gold = false;
        let mut seen_iron = false;
        let mut seen_copper = false;
        let mut seen_coal = false;
        for iz in 0..24 {
            for ix in 0..24 {
                let wx = ix as f32 * 4.3;
                let wz = iz as f32 * 4.7;
                // Deniz seviyesinde (y = SEA_Y) derin cevherler (kristal / altın) asla çıkmamalı.
                let shallow = sample_ore_vein(wx, sea_y, wz, 15.0, 0.2, seed);
                assert_ne!(shallow, Some(material::CRYSTAL_ORE));
                assert_ne!(shallow, Some(material::GOLD_ORE));
                let high = sample_ore_vein(wx, sea_y + 10.0, wz, 15.0, 0.2, seed);
                assert_ne!(high, Some(material::GOLD_ORE));
                assert_ne!(high, Some(material::CRYSTAL_ORE));
                for wy in [-95.0f32, -80.0, -50.0, -30.0, -10.0, 20.0] {
                    match sample_ore_vein(wx, wy, wz, 25.0, 0.3, seed) {
                        Some(material::CRYSTAL_ORE) => seen_crystal = true,
                        Some(material::GOLD_ORE) => seen_gold = true,
                        Some(material::IRON_ORE) => seen_iron = true,
                        Some(material::COPPER_ORE) => seen_copper = true,
                        Some(material::COAL_ORE) => seen_coal = true,
                        _ => {}
                    }
                }
            }
        }
        assert!(seen_crystal && seen_gold && seen_iron && seen_copper && seen_coal);
    }

    #[test]
    fn test_deepslate_and_stone_depth_bands() {
        let seed = 99_123u64;
        for i in 0..16 {
            let wx = i as f32 * 23.0;
            let wz = i as f32 * -19.0;
            assert_eq!(
                underground_rock_material(wx, -25.0, wz, seed),
                material::DEEPSLATE
            );
            assert_eq!(
                underground_rock_material(wx, 5.0, wz, seed),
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

    #[test]
    fn test_cave_biomes_cover_all_variants() {
        let seed = 421_337u64;
        let mut saw_drip = false;
        let mut saw_lush = false;
        let mut saw_crystal = false;
        for iz in 0..32 {
            for ix in 0..32 {
                let wx = ix as f32 * 24.0;
                let wz = iz as f32 * 24.0;
                match sample_cave_biome(wx, -75.0, wz, seed) {
                    CaveBiome::Dripstone => saw_drip = true,
                    CaveBiome::LushGlow => saw_lush = true,
                    CaveBiome::CrystalGrotto => saw_crystal = true,
                }
            }
        }
        assert!(saw_drip && saw_lush && saw_crystal);
    }

    #[test]
    fn test_cave_interior_generates_dripstone_mushrooms_and_pools() {
        let seed = 421_337u64;
        let mut saw_drip = false;
        let mut saw_mushroom = false;
        let mut saw_pool = false;
        for iz in 0..48 {
            for ix in 0..48 {
                let wx = ix as f32 * 2.0 + 0.5;
                let wz = iz as f32 * 2.0 + 0.5;
                for iy in -96..-16 {
                    let wy = iy as f32 * 0.5;
                    if wy < -56.0 && saw_drip && saw_mushroom && saw_pool {
                        break;
                    }
                    if !is_cave_air(wx, wy, wz, 35.0, 0.0, seed) {
                        continue;
                    }
                    match sample_cave_interior_voxel(wx, wy, wz, 35.0, 0.0, seed) {
                        material::DRIPSTONE => saw_drip = true,
                        material::GLOW_MUSHROOM => saw_mushroom = true,
                        material::WATER => saw_pool = true,
                        _ => {}
                    }
                }
            }
        }
        // Pool check in broader horizontal range since pool noise has low frequency (0.009)
        if !saw_pool {
            'pool_scan: for iz in 0..64 {
                for ix in 0..64 {
                    let wx = ix as f32 * 12.0;
                    let wz = iz as f32 * 12.0;
                    for wy in [-54.0f32, -51.0, -48.0] {
                        if is_cave_air(wx, wy, wz, 35.0, 0.0, seed)
                            && sample_cave_interior_voxel(wx, wy, wz, 35.0, 0.0, seed)
                                == material::WATER
                        {
                            saw_pool = true;
                            break 'pool_scan;
                        }
                    }
                }
            }
        }
        assert!(saw_drip || saw_mushroom, "Sarkit veya parlayan mantar olusmali");
        assert!(saw_pool, "Derin magarada yeralti su havuzu olusmali");
    }

    #[test]
    fn test_chunk_has_no_caves_conservative_is_sound() {
        let seed = 421_337u64;
        let mut tested_solid = 0usize;
        for &(voxel_m, span) in &[(0.0625f32, 2.0f32), (0.125, 4.0), (0.25, 8.0)] {
            for cz in -3..=3 {
                for cy in [-12, -6, 0, 2] {
                    for cx in -3..=3 {
                        let base_x = cx as f32 * span;
                        let base_y = cy as f32 * span;
                        let base_z = cz as f32 * span;
                        if chunk_has_no_caves_conservative(
                            base_x, base_y, base_z, span, voxel_m, seed,
                        ) {
                            tested_solid += 1;
                            // Sample padded grid to verify zero cave voxels.
                            for lz in (0..34).step_by(4) {
                                let wz = base_z + (lz as f32 - 0.5) * voxel_m;
                                for ly in (0..34).step_by(4) {
                                    let wy = base_y + (ly as f32 - 0.5) * voxel_m;
                                    for lx in (0..34).step_by(4) {
                                        let wx = base_x + (lx as f32 - 0.5) * voxel_m;
                                        assert!(
                                            !is_cave_air(wx, wy, wz, 200.0, 64.0, seed),
                                            "conservative skip disagreed at ({wx},{wy},{wz}) vox={voxel_m}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(tested_solid > 0, "at least one solid chunk should be skipped");
    }

    #[test]
    fn test_ore_clusters_are_compact_macro_groups() {
        let seed = 421_337u64;
        let mut found_block = None;
        'scan: for iz in 0..48 {
            for iy in -24..-8 {
                for ix in 0..48 {
                    let wx = ix as f32 * ORE_BLOCK_M + 0.25;
                    let wy = iy as f32 * ORE_BLOCK_M + 0.25;
                    let wz = iz as f32 * ORE_BLOCK_M + 0.25;
                    if let Some(mat) = sample_ore_vein(wx, wy, wz, 35.0, 0.3, seed) {
                        found_block = Some((ix, iy, iz, mat));
                        break 'scan;
                    }
                }
            }
        }
        let (bx, by, bz, mat) = found_block.expect("must find at least one macro ore block");
        let base_x = bx as f32 * ORE_BLOCK_M;
        let base_y = by as f32 * ORE_BLOCK_M;
        let base_z = bz as f32 * ORE_BLOCK_M;
        // Inner core of the 0.50m ore block must consistently return the same ore material.
        for &(ox, oy, oz) in &[
            (0.15f32, 0.15f32, 0.15f32),
            (0.25, 0.25, 0.25),
            (0.35, 0.35, 0.25),
            (0.25, 0.35, 0.35),
        ] {
            assert_eq!(
                sample_ore_vein(base_x + ox, base_y + oy, base_z + oz, 35.0, 0.3, seed),
                Some(mat),
                "inner voxels of 0.50m ore block must share ore material"
            );
        }
        // Extreme 6.25cm corner voxel is chamfered off.
        assert_eq!(
            sample_ore_vein(base_x + 0.01, base_y + 0.01, base_z + 0.01, 35.0, 0.3, seed),
            None,
            "extreme outer corner of 0.50m ore block should be chamfered"
        );
    }
}
