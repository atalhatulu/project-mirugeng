//! 2 km Prosedürel Ada için Lithium-ilhamlı Boyut Sınıflı (Fidan/Genç/Olgun/Anıt) ve
//! Tür Korulu GPU-instanced orman yerleşimi (10 Space Colonization varyasyonu × 3 LOD).
//! (Geriye uyumlu test modülü; canlı sonsuz dünya `flora_stream::FloraCellStreamer` üzerinden akar.)
#![allow(dead_code)]

use glam::Vec3;
use mirugeng_render::flora::{
    FloraInstance, FLORA_SPECIES_COUNT, PROP_LOG_VARIANTS, PROP_MUSHROOM_VARIANTS,
    PROP_ROCK_VARIANTS, SPECIES_BOULDER, SPECIES_BUSH, SPECIES_FLOWER, SPECIES_GRASS, SPECIES_OAK,
    SPECIES_PINE, SPECIES_PROP_LOG_BASE, SPECIES_PROP_MUSHROOM_BASE, SPECIES_PROP_ROCK_BASE,
    SPECIES_TREE_BASE, SPECIES_TULIP_CLUSTER, TREE_LOD_COUNT,
};
use mirugeng_voxel::{sample_landscape_height_m, IslandBlueprint, LANDSCAPE_WATER_Y_M};

#[inline]
fn hash2_u64(x: i32, z: i32, seed: u64) -> u64 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[inline]
fn hash2_f32(x: i32, z: i32, seed: u64) -> f32 {
    ((hash2_u64(x, z, seed) >> 40) as f32) / 16_777_216.0
}

#[inline]
fn smooth_noise2(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2_f32(ix, iz, seed);
    let b = hash2_f32(ix + 1, iz, seed);
    let c = hash2_f32(ix, iz + 1, seed);
    let d = hash2_f32(ix + 1, iz + 1, seed);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

#[inline]
fn fbm2(x: f32, z: f32, seed: u64) -> f32 {
    let n0 = smooth_noise2(x, z, seed);
    let n1 = smooth_noise2(x * 2.03 + 11.7, z * 2.03 - 7.3, seed ^ 0x517C);
    let n2 = smooth_noise2(x * 4.11 - 5.2, z * 4.11 + 19.4, seed ^ 0xA29F);
    n0 * 0.56 + n1 * 0.29 + n2 * 0.15
}

/// Lithium-ilhamlı 4 boyut sınıfı: Fidan (%12), Genç (%24), Olgun (%46), Anıt (%18).
#[inline]
fn pick_size_class_scale(r_class: f32, r_fine: f32) -> f32 {
    if r_class < 0.12 {
        0.50 + r_fine * 0.14 // Fidan (sapling)
    } else if r_class < 0.36 {
        0.72 + r_fine * 0.16 // Genç (young)
    } else if r_class < 0.82 {
        0.95 + r_fine * 0.18 // Olgun (mature)
    } else {
        1.18 + r_fine * 0.22 // Anıt / Yaşlı (veteran)
    }
}

/// 2 km ada üzerindeki tüm statik ağaç örneklerini (`FLORA_SPECIES_COUNT` slot) tek seferde üretir.
/// Space Colonization atlasındaki 10 benzersiz varyasyonu kullanır:
/// - `0..=2`: Meşe (3 varyasyon)
/// - `3..=5`: Çam (3 varyasyon)
/// - `6..=7`: Huş (2 varyasyon)
/// - `8..=9`: Söğüt (2 varyasyon)
pub fn generate_island_trees(
    seed: u64,
    spawn_clear: Vec3,
) -> ([Vec<FloraInstance>; FLORA_SPECIES_COUNT], usize) {
    let mut lists: [Vec<FloraInstance>; FLORA_SPECIES_COUNT] =
        std::array::from_fn(|_| Vec::new());
    let bp = IslandBlueprint::from_seed(seed);
    let (mx, mz) = bp.to_world(bp.mtn_main.0, bp.mtn_main.1);
    let vista_dir = Vec3::new(mx - spawn_clear.x, 0.0, mz - spawn_clear.z).normalize_or_zero();

    const CELL_M: f32 = 9.2;
    const HALF_CELLS: i32 = 122;
    // Yarıçap-tabanlı çarpışma ızgarası: komşu ağaçların taçları ve gövdeleri asla iç içe girmez!
    const SPATIAL_CELL_M: f32 = 12.0;
    let mut placed_grid: std::collections::HashMap<(i32, i32), Vec<(f32, f32, f32)>> =
        std::collections::HashMap::with_capacity(4096);

    let mut total_trees = 0usize;
    for gz in -HALF_CELLS..=HALF_CELLS {
        for gx in -HALF_CELLS..=HALF_CELLS {
            let h0 = hash2_u64(gx, gz, seed ^ 0x7AEE_151A);
            let jx = (((h0) & 0xFFFF) as f32 / 65535.0 - 0.5) * (CELL_M * 0.84);
            let jz = ((((h0 >> 16) & 0xFFFF) as f32) / 65535.0 - 0.5) * (CELL_M * 0.84);
            let wx = (gx as f32 + 0.5) * CELL_M + jx;
            let wz = (gz as f32 + 0.5) * CELL_M + jz;

            if wx * wx + wz * wz > 1120.0 * 1120.0 {
                continue;
            }
            let dx_sp = wx - spawn_clear.x;
            let dz_sp = wz - spawn_clear.z;
            let d2_sp = dx_sp * dx_sp + dz_sp * dz_sp;
            // Doğuş çevresinde 10.5 m açık alan + dağ/göl görüş hattında 58 m'lik deterministik koridor
            if d2_sp < 10.5 * 10.5 {
                continue;
            }
            if vista_dir.length_squared() > 0.5 && d2_sp < 58.0 * 58.0 {
                let d_sp = d2_sp.sqrt().max(0.01);
                let align = (dx_sp * vista_dir.x + dz_sp * vista_dir.z) / d_sp;
                if align > 0.85 {
                    continue;
                }
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            // Kıyıdan +2.2 m yukarıdan karlı Alp yamaçlarına (158 m) kadar; çıplak kayalıkta ağaç dikilmez!
            if !(LANDSCAPE_WATER_Y_M + 2.2..=158.0).contains(&h) {
                continue;
            }

            let hx1 = sample_landscape_height_m(wx + 2.5, wz, seed);
            let hx0 = sample_landscape_height_m(wx - 2.5, wz, seed);
            let hz1 = sample_landscape_height_m(wx, wz + 2.5, seed);
            let hz0 = sample_landscape_height_m(wx, wz - 2.5, seed);
            let min_nb_h = hx1.min(hx0).min(hz1).min(hz0);
            if min_nb_h < LANDSCAPE_WATER_Y_M + 1.0 {
                continue;
            }
            let slope = ((hx1 - hx0).abs() + (hz1 - hz0).abs()) / 5.0;
            // Çimenli yamaçlarda (<= 132 m) eğim < 0.54, karlı yüksek sırtlarda (138..158 m) yalnızca düzce (< 0.42) alanlar;
            // aradaki çıplak kayalık kuşakta (132..138 m veya dik kayada) ağaç olmaz!
            let max_tree_slope = if h > 132.0 { 0.42 } else { 0.54 };
            if slope > max_tree_slope || (h > 132.0 && h < 138.0) {
                continue;
            }

            // Doğal sık orman koruları + açık çayır boşlukları (her yerde tekdüze değil!)
            let forest_n = fbm2(wx * 0.0036 + 4.3, wz * 0.0036 - 6.1, seed ^ 0xF0AE);
            let grove_n = smooth_noise2(wx * 0.014 - 2.1, wz * 0.014 + 8.4, seed ^ 0x6A0E);
            let density_v = forest_n * 0.76 + grove_n * 0.24;

            let (lx, lz) = bp.to_local(wx, wz);
            let d_lake = ((lx - bp.lake.0).powi(2) + (lz - bp.lake.1).powi(2)).sqrt();
            let near_lake = d_lake < bp.lake.2 + 52.0 && h < LANDSCAPE_WATER_Y_M + 7.5;

            let min_density = if near_lake {
                0.42
            } else if h < LANDSCAPE_WATER_Y_M + 3.0 {
                0.62
            } else if h > 118.0 {
                0.46 + ((h - 118.0) / 52.0) * 0.30
            } else {
                0.49
            };
            if density_v < min_density {
                continue;
            }

            // 10 benzersiz prosedürel Alp Ladini/Çamı varyasyonu (0..2 derin ladin, 3..5 sıcak Alp çamı, 6..7 mavi ladin, 8..9 dev ladin)
            let blue_grove = smooth_noise2(wx * 0.0058 + 19.2, wz * 0.0058 - 11.4, seed ^ 0xB1AC);
            let tall_grove = smooth_noise2(wx * 0.0052 - 14.7, wz * 0.0052 + 7.9, seed ^ 0x91AE);

            let r_kind = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r_var = ((h0 >> 48) as usize) % 6;
            let h1 = hash2_u64(gx.wrapping_add(131), gz.wrapping_sub(97), seed ^ 0xC010);
            let yaw = ((h1 & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
            let r_class = (((h1 >> 16) & 0xFFFF) as f32) / 65535.0;
            let r_fine = (((h1 >> 32) & 0xFF) as f32) / 255.0;
            let tint_r = 0.90 + (((h1 >> 40) & 0xFF) as f32 / 255.0) * 0.18;
            let tint_g = 0.92 + (((h1 >> 48) & 0xFF) as f32 / 255.0) * 0.16;
            let tint_b = 0.88 + (((h1 >> 56) & 0xFF) as f32 / 255.0) * 0.18;

            let variant_idx = if r_kind < 0.070 {
                7 // Kabuğu soyulmuş kuru ölü ağaç (%7 — gökyüzü çizgisine yaş ve ritim katar)
            } else if r_kind < 0.095 && h < 118.0 {
                9 // Nadir yıldırım çarpmış yaşlı kuru gövde (%2.5 — hikaye odak noktası)
            } else if blue_grove > 0.60 && r_kind < 0.58 {
                6 // Buzul-Mavi Ladin
            } else if (tall_grove > 0.58 || near_lake) && r_kind < 0.40 {
                8 // Uzun Yaşlı Dev Ladin
            } else if r_kind < 0.56 {
                r_var % 3 // Genç/İnce Kuzey Ladini (3 varyasyon)
            } else {
                3 + (r_var % 3) // Geniş Dallı Yaşlı Alp Çamı (3 varyasyon)
            };
            let (tint_r, tint_g, tint_b) = if variant_idx == 7 {
                // Kurumuş gri-kahve çıplak ağaç kabuğu
                (0.76 + r_fine * 0.14, 0.74 + r_fine * 0.12, 0.72 + r_fine * 0.12)
            } else if variant_idx == 9 {
                // Yıldırım çarpmış koyu kömürleşmiş/kül gövde
                (0.42 + r_fine * 0.12, 0.41 + r_fine * 0.12, 0.44 + r_fine * 0.12)
            } else {
                (tint_r, tint_g, tint_b)
            };

            let scale = pick_size_class_scale(r_class, r_fine);
            let base_crown_r = match variant_idx {
                8..=9 => 2.75f32,
                6..=7 => 2.25,
                3..=5 => 2.45,
                _ => 2.35,
            };
            let my_r = base_crown_r * scale;
            let sx = (wx / SPATIAL_CELL_M).floor() as i32;
            let sz = (wz / SPATIAL_CELL_M).floor() as i32;
            let mut overlaps = false;
            'check_nb: for dz in -1..=1 {
                for dx in -1..=1 {
                    if let Some(bucket) = placed_grid.get(&(sx + dx, sz + dz)) {
                        for &(ox, oz, orad) in bucket {
                            let min_d = ((my_r + orad) * 0.84).max(3.8);
                            let ddx = wx - ox;
                            let ddz = wz - oz;
                            if ddx * ddx + ddz * ddz < min_d * min_d {
                                overlaps = true;
                                break 'check_nb;
                            }
                        }
                    }
                }
            }
            if overlaps {
                continue;
            }
            placed_grid.entry((sx, sz)).or_default().push((wx, wz, my_r));

            let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
            // Gövde ağı yüzeyden başlar; yamaçta ufak oturma payı için sadece 6 cm gömülür.
            let base_y = h - 0.06;
            let inst = FloraInstance {
                pos_scale: [wx, base_y, wz, scale],
                rot_color: [yaw, tint_r, tint_g, tint_b],
            };
            for lod in 0..TREE_LOD_COUNT {
                lists[kind_base + lod].push(inst);
            }
            total_trees += 1;
        }
    }

    // 2. Doğal Alp Yer Örtüsü ve Doğa Detayları (6.25 cm sanat dili, tüm 2 km adaya EŞİT dağılımlı!):
    // Erken kota kesmesi yerine dengeli olasılık kullanılır ki adanın güneyi, ortası ve kuzeyi eşit zenginlikte olsun.

    // A) 3 farklı prosedürel uzun/dik 6.25 cm Alp çayırı, kır çiçeği ve kıyı sazlığı (2.8 m gür çayır ızgarası)
    const GROUND_CELL_M: f32 = 2.8;
    const GROUND_HALF: i32 = 370;
    for gz in -GROUND_HALF..=GROUND_HALF {
        for gx in -GROUND_HALF..=GROUND_HALF {
            let h0 = hash2_u64(gx, gz, seed ^ 0x6AA5_5EED);
            let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (GROUND_CELL_M * 0.90);
            let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (GROUND_CELL_M * 0.90);
            let wx = (gx as f32 + 0.5) * GROUND_CELL_M + jx;
            let wz = (gz as f32 + 0.5) * GROUND_CELL_M + jz;
            if wx * wx + wz * wz > 1060.0 * 1060.0 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h < LANDSCAPE_WATER_Y_M - 0.25 || h > 132.0 {
                continue;
            }
            let hx = sample_landscape_height_m(wx + 1.2, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 1.2, seed);
            let slope = ((hx - h).abs() + (hz - h).abs()) / 1.2;

            let r0 = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r1 = (((h0 >> 48) & 0xFFFF) as f32) / 65535.0;
            let yaw = r0 * std::f32::consts::TAU;

            // Kıyı ve doğal göl/dere kenarı sazlıkları (63.85..65.15 m)
            if h >= LANDSCAPE_WATER_Y_M - 0.15
                && h <= LANDSCAPE_WATER_Y_M + 1.15
                && slope < 0.42
            {
                let reed_patch = smooth_noise2(wx * 0.045 + 3.1, wz * 0.045 - 8.2, seed ^ 0x5A21);
                if reed_patch > 0.52 && r1 < 0.42 {
                    let tr = 0.86 + r1 * 0.22;
                    let tg = 0.90 + r0 * 0.18;
                    let tb = 0.82 + r1 * 0.16;
                    lists[SPECIES_OAK].push(FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, tr, tg, tb],
                    });
                }
                continue;
            }

            if h < LANDSCAPE_WATER_Y_M + 1.4 || slope > 0.56 {
                continue;
            }

            let patch = fbm2(wx * 0.028 + 9.4, wz * 0.028 - 4.7, seed ^ 0x6A55);
            let forest_d = fbm2(wx * 0.0068 - 4.1, wz * 0.0068 + 6.3, seed ^ 0xF0AE);

            // Doğal Alp kır çiçekleri (güneşli açıklıklarda beyaz papatya / soluk sarı / lavanta kümeleri — 3. görsel ön plan)
            if forest_d < 0.56
                && slope < 0.38
                && h < 118.0
                && patch > 0.50
                && r1 > 0.87
            {
                let fl_pick = (h0 >> 24) & 3;
                let (cr, cg, cb) = match fl_pick {
                    0 => (0.94, 0.93, 0.86), // Kır papatyası beyazı
                    1 => (0.92, 0.80, 0.34), // Soluk sarı Alp düğün çiçeği
                    2 => (0.62, 0.68, 0.92), // Lavanta-mavi çan çiçeği
                    _ => (0.88, 0.76, 0.82), // Uçuk pembe yonca
                };
                lists[SPECIES_FLOWER].push(FloraInstance {
                    pos_scale: [wx, h - 0.0625, wz, 1.0],
                    rot_color: [yaw, cr, cg, cb],
                });
                continue;
            }

            // Mikro 5: Zemine gömülü küçük çakıl / granit taş öbekleri (patika/açıklık ve yamaç geçişlerinde)
            let pebble_n = smooth_noise2(wx * 0.036 + 5.1, wz * 0.036 - 9.2, seed ^ 0x9EBB);
            if slope < 0.72 && pebble_n > 0.56 && r1 > 0.82 && r1 <= 0.87 {
                lists[mirugeng_render::flora::SPECIES_PROP_CACTUS_BASE + 3].push(FloraInstance {
                    pos_scale: [wx, h - 0.0625, wz, 1.0],
                    rot_color: [yaw, 0.84 + r0 * 0.16, 0.86 + r0 * 0.14, 0.88 + r0 * 0.12],
                });
                continue;
            }

            // 3 farklı prosedürel çayır tipi (scale = 1.0 sabit -> birebir 6.25 cm küp):
            // - Güneşli açık çayırlarda: Yüksek Başaklı Alp Çayırı (SPECIES_PINE, 56..94 cm)
            // - Geçişlerde: Uzun Dik Çayır Otu (SPECIES_GRASS, 44..75 cm)
            // - Basamaklı zemin aralarında: Kısa Koyu Yeşil Zemin Otu (SPECIES_BOULDER, 19..38 cm)
            if patch > 0.42 && r1 < 0.42 {
                let meadow_n = smooth_noise2(wx * 0.016 - 7.3, wz * 0.016 + 11.2, seed ^ 0xAEAD);
                let sp_grass = if forest_d < 0.48 && meadow_n > 0.56 {
                    SPECIES_PINE // Yüksek başaklı çayır (56..94 cm)
                } else if meadow_n < 0.44 {
                    SPECIES_BOULDER // Kısa koyu yeşil zemin otu (19..38 cm)
                } else {
                    SPECIES_GRASS // Uzun dik orman/çayır otu (44..75 cm)
                };
                let tr = 0.88 + r1 * 0.22;
                let tg = 0.92 + r0 * 0.18;
                let tb = 0.84 + r1 * 0.16;
                lists[sp_grass].push(FloraInstance {
                    pos_scale: [wx, h - 0.0625, wz, 1.0],
                    rot_color: [yaw, tr, tg, tb],
                });
            }
        }
    }

    // B) Orman çalısı / eğrelti, yosunlu kayalar, devrilmiş kütükler ve orman mantarları (10.5 m ızgara)
    const PROP_CELL_M: f32 = 10.5;
    const PROP_HALF: i32 = 102;
    for gz in -PROP_HALF..=PROP_HALF {
        for gx in -PROP_HALF..=PROP_HALF {
            let h0 = hash2_u64(gx, gz, seed ^ 0x9A09_B10C);
            let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (PROP_CELL_M * 0.86);
            let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (PROP_CELL_M * 0.86);
            let wx = (gx as f32 + 0.5) * PROP_CELL_M + jx;
            let wz = (gz as f32 + 0.5) * PROP_CELL_M + jz;
            if wx * wx + wz * wz > 1070.0 * 1070.0 {
                continue;
            }
            let dx_sp = wx - spawn_clear.x;
            let dz_sp = wz - spawn_clear.z;
            if dx_sp * dx_sp + dz_sp * dz_sp < 25.0 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h < LANDSCAPE_WATER_Y_M + 0.35 || h > 154.0 {
                continue;
            }
            let hx = sample_landscape_height_m(wx + 1.5, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 1.5, seed);
            let slope = ((hx - h).abs() + (hz - h).abs()) / 1.5;

            let r0 = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r1 = (((h0 >> 48) & 0xFFFF) as f32) / 65535.0;
            let yaw = r0 * std::f32::consts::TAU;
            let forest_d = fbm2(wx * 0.0068 - 4.1, wz * 0.0068 + 6.3, seed ^ 0xF0AE);

            // 1. Alp kayaları & yosunlu orman taşları (kıyı, orman ve dağ etekleri — insan yapımı kalıntı yok)
            let rock_patch = smooth_noise2(wx * 0.024 - 6.2, wz * 0.024 + 11.8, seed ^ 0x80C7);
            // Göl kıyısı (su+3 m altı) ve dağ eteği (>96 m) daha sık, dramatik kayalar
            let rock_prob = if h > 118.0 || h < LANDSCAPE_WATER_Y_M + 3.0 {
                0.40
            } else if h > 96.0 {
                0.26
            } else {
                0.19
            };
            if slope < 0.92 && rock_patch > 0.48 && r1 < rock_prob {
                let vi = ((h0 >> 20) as usize) % PROP_ROCK_VARIANTS;
                let mossy = h < 115.0 && forest_d > 0.48;
                let (tr, tg, tb) = if mossy {
                    (0.72 + r1 * 0.12, 0.82 + r0 * 0.14, 0.78 + r1 * 0.12)
                } else {
                    (0.78 + r1 * 0.16, 0.80 + r1 * 0.16, 0.84 + r0 * 0.14)
                };
                lists[SPECIES_PROP_ROCK_BASE + vi].push(FloraInstance {
                    pos_scale: [wx, h - 0.125, wz, 1.0],
                    rot_color: [yaw, tr, tg, tb],
                });
                continue;
            }

            if h < LANDSCAPE_WATER_Y_M + 1.8 || h > 126.0 {
                continue;
            }

            // 2. Devrilmiş yosunlu kütükler + köklü budaklı eski ağaç kütükleri (yalnızca gerçek sık orman içinde!)
            if forest_d > 0.56 && slope < 0.28 && r1 > 0.87 {
                let vi = ((h0 >> 24) as usize) % PROP_LOG_VARIANTS;
                lists[SPECIES_PROP_LOG_BASE + vi].push(FloraInstance {
                    pos_scale: [wx, h - 0.0625, wz, 1.0],
                    rot_color: [yaw, 0.86 + r1 * 0.14, 0.88 + r0 * 0.14, 0.90 + r1 * 0.12],
                });
                // Kütüklerin %40'ının hemen yanına gölgeli orman mantarı kümesi ekle
                if r0 < 0.40 {
                    let m_vi = ((h0 >> 28) as usize) % PROP_MUSHROOM_VARIANTS;
                    let mx = wx + yaw.cos() * 0.85;
                    let mz = wz + yaw.sin() * 0.85;
                    let mh = sample_landscape_height_m(mx, mz, seed);
                    lists[SPECIES_PROP_MUSHROOM_BASE + m_vi].push(FloraInstance {
                        pos_scale: [mx, mh - 0.0625, mz, 1.0],
                        rot_color: [yaw + 1.1, 0.82, 0.44, 0.28],
                    });
                }
                continue;
            }

            // 3. Meso 3: Orman eğreltisi + yaban mersini/böğürtlen çalısı (scale = 1.0 sabit -> tam 6.25 cm küp)
            if slope < 0.50 && forest_d > 0.38 && r1 > 0.58 {
                if r0 > 0.58 {
                    lists[mirugeng_render::flora::SPECIES_PROP_CACTUS_BASE + 2].push(FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, 0.86 + r1 * 0.16, 0.90 + r0 * 0.14, 0.86 + r1 * 0.14],
                    });
                } else {
                    lists[SPECIES_BUSH].push(FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, 0.84 + r1 * 0.22, 0.88 + r0 * 0.18, 0.82 + r1 * 0.16],
                    });
                }
                continue;
            }

            // 4. Gölgeli orman mantarları (scale = 1.0 sabit -> tam 6.25 cm küp)
            if forest_d > 0.53 && slope < 0.34 && r1 > 0.38 && r1 < 0.46 {
                let vi = ((h0 >> 28) as usize) % PROP_MUSHROOM_VARIANTS;
                let (tr, tg, tb) = match vi {
                    0 => (0.82, 0.46, 0.30),
                    1 => (0.86, 0.78, 0.62),
                    2 => (0.68, 0.50, 0.34),
                    _ => (0.76, 0.62, 0.44),
                };
                lists[SPECIES_PROP_MUSHROOM_BASE + vi].push(FloraInstance {
                    pos_scale: [wx, h - 0.0625, wz, 1.0],
                    rot_color: [yaw, tr, tg, tb],
                });
            }
        }
    }

    // 3. Boş Çayır Açıklıklarını Doğal Öbeklerle ve Koruluk Adacıklarıyla Doldurma
    // a) Küçük koruluk adacıkları (Meadow Groves: ~120 m hücrelerde 2–4 ağaçlık öbek)
    const GROVE_CELL_M: f32 = 120.0;
    const GROVE_HALF: i32 = 9;
    for gz in -GROVE_HALF..=GROVE_HALF {
        for gx in -GROVE_HALF..=GROVE_HALF {
            let h0 = hash2_u64(gx, gz, seed ^ 0x6A07_E15D);
            let r_prob = ((h0 & 0xFFFF) as f32) / 65535.0;
            if r_prob > 0.72 {
                continue;
            }
            let jx = ((((h0 >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * (GROVE_CELL_M * 0.72);
            let jz = ((((h0 >> 32) & 0xFFFF) as f32 / 65535.0) - 0.5) * (GROVE_CELL_M * 0.72);
            let cx = (gx as f32 + 0.5) * GROVE_CELL_M + jx;
            let cz = (gz as f32 + 0.5) * GROVE_CELL_M + jz;
            if cx * cx + cz * cz > 1060.0 * 1060.0 {
                continue;
            }
            let dx_sp = cx - spawn_clear.x;
            let dz_sp = cz - spawn_clear.z;
            let d2_sp = dx_sp * dx_sp + dz_sp * dz_sp;
            if d2_sp < 16.0 * 16.0 {
                continue;
            }
            if vista_dir.length_squared() > 0.5 && d2_sp < 58.0 * 58.0 {
                let d_sp = d2_sp.sqrt().max(0.01);
                let align = (dx_sp * vista_dir.x + dz_sp * vista_dir.z) / d_sp;
                if align > 0.85 {
                    continue;
                }
            }
            let ch = sample_landscape_height_m(cx, cz, seed);
            if !(LANDSCAPE_WATER_Y_M + 2.2..=124.0).contains(&ch) {
                continue;
            }
            let forest_d = fbm2(cx * 0.0068 - 4.1, cz * 0.0068 + 6.3, seed ^ 0xF0AE);
            if forest_d >= 0.48 {
                continue;
            }
            let hx = sample_landscape_height_m(cx + 2.5, cz, seed);
            let hz = sample_landscape_height_m(cx, cz + 2.5, seed);
            let slope = ((hx - ch).abs() + (hz - ch).abs()) / 2.5;
            if slope > 0.42 {
                continue;
            }

            let count = 2 + (((h0 >> 48) as usize) % 3); // 2..=4 ağaç
            for ti in 0..count {
                let ht = hash2_u64(
                    gx.wrapping_mul(31).wrapping_add(ti as i32),
                    gz.wrapping_mul(17).wrapping_sub(ti as i32),
                    seed ^ 0x6A07_7AEE,
                );
                let (wx, wz, scale) = if ti == 0 {
                    let s = 1.05 + (((ht & 0xFF) as f32) / 255.0) * 0.27;
                    (cx, cz, s)
                } else {
                    let ang = (((ht >> 8) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                    let dist = 4.2 + (((ht >> 24) & 0xFFFF) as f32 / 65535.0) * 4.8;
                    let s = 0.62 + (((ht >> 40) & 0xFF) as f32 / 255.0) * 0.33;
                    (cx + ang.cos() * dist, cz + ang.sin() * dist, s)
                };
                if wx * wx + wz * wz > 1070.0 * 1070.0 {
                    continue;
                }
                let tdx = wx - spawn_clear.x;
                let tdz = wz - spawn_clear.z;
                if tdx * tdx + tdz * tdz < 16.0 * 16.0 {
                    continue;
                }
                let th = sample_landscape_height_m(wx, wz, seed);
                if !(LANDSCAPE_WATER_Y_M + 2.0..=126.0).contains(&th) {
                    continue;
                }
                let thx = sample_landscape_height_m(wx + 2.0, wz, seed);
                let thz = sample_landscape_height_m(wx, wz + 2.0, seed);
                if ((thx - th).abs() + (thz - th).abs()) / 2.0 > 0.46 {
                    continue;
                }
                let variant_idx = 3 + (((ht >> 48) as usize) % 3); // Alp çamı / ladin koruluğu
                let my_r = 2.45 * scale;
                let sx = (wx / SPATIAL_CELL_M).floor() as i32;
                let sz = (wz / SPATIAL_CELL_M).floor() as i32;
                let mut overlaps = false;
                'check_grove_nb: for dz in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(bucket) = placed_grid.get(&(sx + dx, sz + dz)) {
                            for &(ox, oz, orad) in bucket {
                                let min_d = ((my_r + orad) * 0.80).max(3.6);
                                let ddx = wx - ox;
                                let ddz = wz - oz;
                                if ddx * ddx + ddz * ddz < min_d * min_d {
                                    overlaps = true;
                                    break 'check_grove_nb;
                                }
                            }
                        }
                    }
                }
                if overlaps {
                    continue;
                }
                placed_grid.entry((sx, sz)).or_default().push((wx, wz, my_r));
                let yaw = (((ht >> 16) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let r_t = (((ht >> 52) & 0xF) as f32) / 15.0;
                let g_t = (((ht >> 56) & 0xF) as f32) / 15.0;
                let b_t = (((ht >> 60) & 0xF) as f32) / 15.0;
                let kind_base = SPECIES_TREE_BASE + variant_idx * TREE_LOD_COUNT;
                let inst = FloraInstance {
                    pos_scale: [wx, th - 0.06, wz, scale],
                    rot_color: [yaw, 0.90 + r_t * 0.16, 0.92 + g_t * 0.14, 0.88 + b_t * 0.16],
                };
                for lod in 0..TREE_LOD_COUNT {
                    lists[kind_base + lod].push(inst);
                }
                total_trees += 1;
            }
        }
    }

    // b) Kaya + Çalı + Kütük odak öbekleri (Outcrop Clusters: ~46 m hücrelerde)
    const OUTCROP_CELL_M: f32 = 46.0;
    const OUTCROP_HALF: i32 = 23;
    for gz in -OUTCROP_HALF..=OUTCROP_HALF {
        for gx in -OUTCROP_HALF..=OUTCROP_HALF {
            let h0 = hash2_u64(gx, gz, seed ^ 0x007C_1057);
            let r_prob = ((h0 & 0xFFFF) as f32) / 65535.0;
            if r_prob > 0.62 {
                continue;
            }
            let jx = ((((h0 >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * (OUTCROP_CELL_M * 0.78);
            let jz = ((((h0 >> 32) & 0xFFFF) as f32 / 65535.0) - 0.5) * (OUTCROP_CELL_M * 0.78);
            let cx = (gx as f32 + 0.5) * OUTCROP_CELL_M + jx;
            let cz = (gz as f32 + 0.5) * OUTCROP_CELL_M + jz;
            if cx * cx + cz * cz > 1050.0 * 1050.0 {
                continue;
            }
            let dx_sp = cx - spawn_clear.x;
            let dz_sp = cz - spawn_clear.z;
            if dx_sp * dx_sp + dz_sp * dz_sp < 16.0 * 16.0 {
                continue;
            }
            let ch = sample_landscape_height_m(cx, cz, seed);
            if !(LANDSCAPE_WATER_Y_M + 1.8..=120.0).contains(&ch) {
                continue;
            }
            let forest_d = fbm2(cx * 0.0068 - 4.1, cz * 0.0068 + 6.3, seed ^ 0xF0AE);
            if forest_d >= 0.46 {
                continue;
            }
            let hx = sample_landscape_height_m(cx + 1.5, cz, seed);
            let hz = sample_landscape_height_m(cx, cz + 1.5, seed);
            if ((hx - ch).abs() + (hz - ch).abs()) / 1.5 > 0.44 {
                continue;
            }

            // Merkezde 1–2 büyük granit kaya (scale 1.25..1.65 — birim test üst sınırıyla uyumlu)
            let rock_count = 1 + (((h0 >> 48) as usize) % 2);
            for ri in 0..rock_count {
                let hr = hash2_u64(
                    gx.wrapping_mul(13).wrapping_add(ri as i32),
                    gz.wrapping_mul(19).wrapping_sub(ri as i32),
                    seed ^ 0x80C7_C105,
                );
                let ang = ((hr & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let dist = if ri == 0 {
                    0.0
                } else {
                    1.2 + (((hr >> 16) & 0xFFFF) as f32 / 65535.0) * 1.4
                };
                let rx = cx + ang.cos() * dist;
                let rz = cz + ang.sin() * dist;
                let rh = sample_landscape_height_m(rx, rz, seed);
                if rh < LANDSCAPE_WATER_Y_M + 1.2 {
                    continue;
                }
                let vi = ((hr >> 32) as usize) % PROP_ROCK_VARIANTS;
                let sc = 1.25 + (((hr >> 40) & 0xFF) as f32 / 255.0) * 0.40;
                let yaw = (((hr >> 48) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                lists[SPECIES_PROP_ROCK_BASE + vi].push(FloraInstance {
                    pos_scale: [rx, rh - 0.125, rz, sc],
                    rot_color: [yaw, 0.80, 0.82, 0.86],
                });
            }

            // 1.8–5.5 m çevresinde 3–5 dolgun çalı (scale 0.90..1.55)
            let bush_count = 3 + (((h0 >> 50) as usize) % 3);
            for bi in 0..bush_count {
                let hb = hash2_u64(
                    gx.wrapping_mul(29).wrapping_add(bi as i32),
                    gz.wrapping_mul(7).wrapping_add(bi as i32),
                    seed ^ 0xB054_C105,
                );
                let ang = ((hb & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let dist = 1.8 + (((hb >> 16) & 0xFFFF) as f32 / 65535.0) * 3.7;
                let bx = cx + ang.cos() * dist;
                let bz = cz + ang.sin() * dist;
                let bh = sample_landscape_height_m(bx, bz, seed);
                if bh < LANDSCAPE_WATER_Y_M + 1.2 {
                    continue;
                }
                let sc = 0.90 + (((hb >> 32) & 0xFF) as f32 / 255.0) * 0.65;
                let yaw = (((hb >> 40) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let tint = (((hb >> 56) & 0xFF) as f32) / 255.0;
                lists[SPECIES_BUSH].push(FloraInstance {
                    pos_scale: [bx, bh - 0.0625, bz, sc],
                    rot_color: [yaw, 0.84 + tint * 0.18, 0.90 + tint * 0.14, 0.80 + tint * 0.16],
                });
            }

            // %55 ihtimalle 1 devrilmiş yosunlu kütük + 1–2 mantar
            if (((h0 >> 52) & 0xFF) as f32 / 255.0) < 0.55 {
                let hl = hash2_u64(gx.wrapping_add(41), gz.wrapping_sub(23), seed ^ 0x1066_C105);
                let ang = ((hl & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let dist = 2.0 + (((hl >> 16) & 0xFFFF) as f32 / 65535.0) * 2.4;
                let lx = cx + ang.cos() * dist;
                let lz = cz + ang.sin() * dist;
                let lh = sample_landscape_height_m(lx, lz, seed);
                if lh >= LANDSCAPE_WATER_Y_M + 1.2 {
                    let l_vi = ((hl >> 32) as usize) % PROP_LOG_VARIANTS;
                    let yaw = (((hl >> 40) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                    lists[SPECIES_PROP_LOG_BASE + l_vi].push(FloraInstance {
                        pos_scale: [lx, lh - 0.0625, lz, 1.0],
                        rot_color: [yaw, 0.86, 0.90, 0.86],
                    });
                    let mush_count = 1 + (((hl >> 56) as usize) % 2);
                    for mi in 0..mush_count {
                        let m_ang = yaw + 0.9 + mi as f32 * 1.4;
                        let mx = lx + m_ang.cos() * 0.9;
                        let mz = lz + m_ang.sin() * 0.9;
                        let mh = sample_landscape_height_m(mx, mz, seed);
                        if mh >= LANDSCAPE_WATER_Y_M + 1.0 {
                            let m_vi = (((hl >> 48) as usize).wrapping_add(mi)) % PROP_MUSHROOM_VARIANTS;
                            lists[SPECIES_PROP_MUSHROOM_BASE + m_vi].push(FloraInstance {
                                pos_scale: [mx, mh - 0.0625, mz, 1.0],
                                rot_color: [m_ang, 0.84, 0.48, 0.30],
                            });
                        }
                    }
                }
            }
        }
    }

    // c) Kır çiçeği tarlaları (Wildflower Patches: ~42 m hücrelerde 6–10'lu renkli öbek)
    const PATCH_CELL_M: f32 = 42.0;
    const PATCH_HALF: i32 = 25;
    for gz in -PATCH_HALF..=PATCH_HALF {
        for gx in -PATCH_HALF..=PATCH_HALF {
            let h0 = hash2_u64(gx, gz, seed ^ 0xF100_E250);
            let r_prob = ((h0 & 0xFFFF) as f32) / 65535.0;
            if r_prob > 0.58 {
                continue;
            }
            let jx = ((((h0 >> 16) & 0xFFFF) as f32 / 65535.0) - 0.5) * (PATCH_CELL_M * 0.78);
            let jz = ((((h0 >> 32) & 0xFFFF) as f32 / 65535.0) - 0.5) * (PATCH_CELL_M * 0.78);
            let cx = (gx as f32 + 0.5) * PATCH_CELL_M + jx;
            let cz = (gz as f32 + 0.5) * PATCH_CELL_M + jz;
            if cx * cx + cz * cz > 1040.0 * 1040.0 {
                continue;
            }
            let dx_sp = cx - spawn_clear.x;
            let dz_sp = cz - spawn_clear.z;
            if dx_sp * dx_sp + dz_sp * dz_sp < 16.0 * 16.0 {
                continue;
            }
            let ch = sample_landscape_height_m(cx, cz, seed);
            if !(LANDSCAPE_WATER_Y_M + 1.6..=114.0).contains(&ch) {
                continue;
            }
            let forest_d = fbm2(cx * 0.0068 - 4.1, cz * 0.0068 + 6.3, seed ^ 0xF0AE);
            if forest_d >= 0.48 {
                continue;
            }
            let hx = sample_landscape_height_m(cx + 1.5, cz, seed);
            let hz = sample_landscape_height_m(cx, cz + 1.5, seed);
            if ((hx - ch).abs() + (hz - ch).abs()) / 1.5 > 0.36 {
                continue;
            }
            let fl_count = 6 + (((h0 >> 48) as usize) % 5); // 6..=10
            let palette = ((h0 >> 52) as usize) % 3;
            let (cr, cg, cb) = match palette {
                0 => (0.95, 0.84, 0.36), // sıcak sarı
                1 => (0.96, 0.95, 0.88), // kır beyazı
                _ => (0.68, 0.70, 0.95), // yumuşak lavanta
            };
            for fi in 0..fl_count {
                let hf = hash2_u64(
                    gx.wrapping_mul(37).wrapping_add(fi as i32),
                    gz.wrapping_mul(11).wrapping_sub(fi as i32),
                    seed ^ 0xF100_9A7C,
                );
                let ang = ((hf & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let dist = 0.6 + (((hf >> 16) & 0xFFFF) as f32 / 65535.0) * 5.9;
                let fx = cx + ang.cos() * dist;
                let fz = cz + ang.sin() * dist;
                let fh = sample_landscape_height_m(fx, fz, seed);
                if fh < LANDSCAPE_WATER_Y_M + 1.0 {
                    continue;
                }
                let yaw = (((hf >> 32) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let sp = if (hf & (1 << 48)) == 0 {
                    SPECIES_FLOWER
                } else {
                    SPECIES_TULIP_CLUSTER
                };
                lists[sp].push(FloraInstance {
                    pos_scale: [fx, fh - 0.0625, fz, 1.0],
                    rot_color: [yaw, cr, cg, cb],
                });
            }
        }
    }

    // Doğuş çevresinde ilk 10 m içinde deterministik 1 odak kaya + 1 yosunlu kütük (anında taş + odun erişimi)
    if vista_dir.length_squared() > 0.5 {
        let right_dir = Vec3::new(-vista_dir.z, 0.0, vista_dir.x);
        let focal_rock_p = spawn_clear + vista_dir * 7.2 + right_dir * 3.4;
        let fr_h = sample_landscape_height_m(focal_rock_p.x, focal_rock_p.z, seed);
        if fr_h > LANDSCAPE_WATER_Y_M + 0.5 {
            lists[SPECIES_PROP_ROCK_BASE].push(FloraInstance {
                pos_scale: [focal_rock_p.x, fr_h - 0.125, focal_rock_p.z, 1.0],
                rot_color: [0.65, 0.82, 0.84, 0.86],
            });
        }
        let focal_log_p = spawn_clear + vista_dir * 8.0 - right_dir * 3.8;
        let fl_h = sample_landscape_height_m(focal_log_p.x, focal_log_p.z, seed);
        if fl_h > LANDSCAPE_WATER_Y_M + 0.5 {
            lists[SPECIES_PROP_LOG_BASE].push(FloraInstance {
                pos_scale: [focal_log_p.x, fl_h - 0.0625, focal_log_p.z, 1.0],
                rot_color: [1.15, 0.90, 0.90, 0.90],
            });
        }
    }

    (lists, total_trees)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_voxel::DEFAULT_WORLD_SEED;

    #[test]
    fn test_generate_island_trees_counts_and_grounding() {
        let (lists, total) = generate_island_trees(DEFAULT_WORLD_SEED, Vec3::ZERO);
        assert!(
            (1500..=14500).contains(&total),
            "2 km ada agac sayisi dengeli aralikta olmali: total={total}"
        );
        for v in lists.iter() {
            for inst in v.iter().take(64) {
                let [wx, wy, wz, sc] = inst.pos_scale;
                assert!(wy >= LANDSCAPE_WATER_Y_M - 0.4, "Flora derin su altinda olmamali");
                assert!(sc >= 0.40 && sc <= 1.65, "Olcek dogal aralikta olmali: {sc}");
                let surf = sample_landscape_height_m(wx, wz, DEFAULT_WORLD_SEED);
                assert!(
                    wy <= surf + 0.05 && wy >= surf - 3.5,
                    "Flora havada yuzmemeli ve zemine oturmali: wy={wy}, surf={surf}"
                );
            }
        }
        let center_grass = [SPECIES_GRASS, SPECIES_PINE, SPECIES_BOULDER]
            .iter()
            .map(|&sp| {
                lists[sp]
                    .iter()
                    .filter(|i| i.pos_scale[0].abs() < 200.0 && i.pos_scale[2].abs() < 200.0)
                    .count()
            })
            .sum::<usize>();
        assert!(
            center_grass > 300,
            "Adanin merkez cevresinde de uzun cayir obekleri olmali: center_grass={center_grass}"
        );
        let total_all: usize = lists.iter().map(|v| v.len()).sum();
        assert!(
            total_all < 128_000,
            "Toplam flora ornek sayisi MAX_FLORA_INSTANCES siniri icinde kalmali: total_all={total_all}"
        );
    }

    #[test]
    fn test_spawn_opening_corridor_and_focal_resources() {
        for seed in [DEFAULT_WORLD_SEED, 123_456, 987_654_321] {
            let (spawn_feet, _) = crate::spawn::find_scenic_spawn(seed);
            let (lists, _) = generate_island_trees(seed, spawn_feet);
            // 10 m içinde ağaç gövdesi olmamalı
            for variant in 0..crate::space_trees::SPACE_TREE_VARIANTS {
                let slot = SPECIES_TREE_BASE + variant * TREE_LOD_COUNT;
                for inst in &lists[slot] {
                    let dx = inst.pos_scale[0] - spawn_feet.x;
                    let dz = inst.pos_scale[2] - spawn_feet.z;
                    let d = (dx * dx + dz * dz).sqrt();
                    assert!(
                        d >= 10.4,
                        "dogus noktasina cok yakin agac (seed={seed}, d={d:.2})"
                    );
                }
            }
            // 10 m içinde odak kaya + odak kütük erişilebilir olmalı
            let has_near_rock = lists[SPECIES_PROP_ROCK_BASE].iter().any(|i| {
                let dx = i.pos_scale[0] - spawn_feet.x;
                let dz = i.pos_scale[2] - spawn_feet.z;
                dx * dx + dz * dz <= 10.5 * 10.5
            });
            let has_near_log = lists[SPECIES_PROP_LOG_BASE].iter().any(|i| {
                let dx = i.pos_scale[0] - spawn_feet.x;
                let dz = i.pos_scale[2] - spawn_feet.z;
                dx * dx + dz * dz <= 10.5 * 10.5
            });
            assert!(has_near_rock, "10m icinde odak kaya olmali (seed={seed})");
            assert!(has_near_log, "10m icinde odak kutuk olmali (seed={seed})");
        }
    }
}
