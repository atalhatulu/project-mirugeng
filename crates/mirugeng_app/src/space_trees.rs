//! Space Colonization (Uzay Kolonizasyonu) + Pipe Model (Da Vinci kalınlık) + Lokal Rasterizasyon
//! tabanlı 12.5 cm mikro-voksel prosedürel ağaç üreteci (GORSEL_DIL.md uyumlu).
//!
//! 10 benzersiz ada ağacı varyasyonu × 3 LOD (`12.5 cm / 30 cm / 65 cm` = 30 atlas slotu):
//! - 0..2: 3 benzersiz Meşe (yüksek kıvrımlı koyu gövde, dolgun zeytin-orman kümeleri)
//! - 3..5: 3 benzersiz Çam (yüksek ladin/çam, soğuk derin çam yeşili katmanlar)
//! - 6..7: 2 benzersiz Huş (krem-beyaz benekli gövde, aydınlık bahar yeşili taç)
//! - 8..9: 2 benzersiz Söğüt (kalın eğimli gövde, göl/dere kenarı sarkan yaprak perdeleri)
//!
//! Özellikler:
//! - Her dal/yaprak kümesi yalnızca kendi lokal AABB kutusuna rasterize edilir (10 tür × 3 LOD < 250 ms).
//! - 2 geçişli kopuk küp temizliği (isolated-voxel pruning): havada asılı tekil yaprak kırıntısı 0!
//! - Uzak LOD 2'de (65 cm) yapraklar gövdeye önceliklidir: kahverengi kütük kule 0!

use glam::Vec3;
use mirugeng_render::flora::{FloraMeshRange, FloraVertex, TREE_ATLAS_SLOTS, TREE_LOD_COUNT};

pub const SPACE_TREE_VARIANTS: usize = 15;
const LOD_VOXEL_M: [f32; TREE_LOD_COUNT] = [0.125, 0.25, 0.4375]; // Tüm ağaç LOD'ları tam 6.25 cm katı (2x, 4x, 7x)

/// Ağaç varyasyonunun ölçekli taç başlangıç yüksekliği (m); alt gövde kesim hedefidir.
pub(crate) fn tree_crown_start_y(variant_idx: usize, scale: f32) -> f32 {
    let sc = scale.clamp(0.5, 1.8);
    let crown_y0 = match variant_idx {
        0 => 3.0f32,
        1 => 3.4,
        2 => 2.8,
        3 => 3.6,
        4 => 4.0,
        5 => 3.1,
        6 => 3.2,
        7 => 3.2,
        8 => 4.2,
        9 => 3.6,
        10 => 9.5,  // Çöl Vahası Palmiyesi
        11 => 2.2,  // Tekil Bambu
        12 => 1.8,  // Akdeniz Selvisi
        13 => 13.5, // Dev Yağmur Ormanı Ağacı (sarmaşıklı)
        _ => 3.2,   // Japon Kızıl Akçaağacı
    };
    (crown_y0 + 0.8) * sc
}

/// Ağaç varyasyonunun ölçekli gövde çarpışma silindiri: `(yarıçap_m, yükseklik_m)`.
pub(crate) fn tree_collider_dims(variant_idx: usize, scale: f32) -> (f32, f32) {
    let sc = scale.clamp(0.5, 1.8);
    let (tree_h, trunk_base_r) = match variant_idx {
        0 => (15.8f32, 0.36f32),
        1 => (18.0, 0.40),
        2 => (14.2, 0.32),
        3 => (16.6, 0.37),
        4 => (18.8, 0.42),
        5 => (15.0, 0.34),
        6 => (16.4, 0.35),
        7 => (10.6, 0.35),
        8 => (20.4, 0.46),
        9 => (12.8, 0.52),
        10 => (11.5, 0.26), // Palmiye
        11 => (11.8, 0.16), // Tekil Bambu
        12 => (15.2, 0.28), // Selvi
        13 => (18.5, 0.52), // Dev Yağmur Ormanı
        _ => (9.5, 0.34),   // Kızıl Akçaağaç
    };
    ((trunk_base_r * 1.30) * sc, tree_h * sc)
}

const VOX_AIR: u8 = 0;
const VOX_OAK_WOOD: u8 = 1;
const VOX_OAK_LEAF_A: u8 = 2;
const VOX_OAK_LEAF_B: u8 = 3;
const VOX_PINE_WOOD: u8 = 4;
const VOX_PINE_LEAF_A: u8 = 5;
const VOX_PINE_LEAF_B: u8 = 6;
const VOX_BIRCH_WOOD: u8 = 7;
const VOX_BIRCH_MARK: u8 = 8;
const VOX_BIRCH_LEAF_A: u8 = 9;
const VOX_BIRCH_LEAF_B: u8 = 10;
const VOX_WILLOW_WOOD: u8 = 11;
const VOX_WILLOW_LEAF_A: u8 = 12;
const VOX_WILLOW_LEAF_B: u8 = 13;
const VOX_BAMBOO_STALK: u8 = 14;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeArchetype {
    Oak,
    Pine,
    Birch,
    Willow,
    Bamboo,
}

struct BranchNode {
    pos: Vec3,
    parent: Option<usize>,
    radius: f32,
    depth: u16,
}

struct LeafCluster {
    center: Vec3,
    rad: Vec3,
    alt_tone: bool,
    hang_len: f32,
}

struct SpaceTreeSkeleton {
    archetype: TreeArchetype,
    nodes: Vec<BranchNode>,
    /// İlk bu kadar düğüm merkezi kalın gövdeye aittir; kalanlar ince dallardır.
    trunk_node_count: usize,
    clusters: Vec<LeafCluster>,
    max_r: f32,
    max_y: f32,
}

pub struct SpaceTreeAtlas {
    pub vertices: Vec<FloraVertex>,
    pub indices: Vec<u32>,
    pub ranges: [FloraMeshRange; TREE_ATLAS_SLOTS],
}

#[inline]
fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn rng_f32(state: &mut u64) -> f32 {
    ((next_u64(state) >> 40) as f32) / 16_777_216.0
}

#[inline]
fn rng_range(state: &mut u64, lo: f32, hi: f32) -> f32 {
    lo + rng_f32(state) * (hi - lo)
}

#[inline]
fn hash3_f32(x: i32, y: i32, z: i32, seed: u64) -> f32 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ seed;
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (((h ^ (h >> 31)) >> 40) as f32) / 16_777_216.0
}

#[inline]
fn mat_srgb_and_flags(m: u8) -> ([f32; 3], bool) {
    // Soğuk Kuzey / Alp Ladini renk kartelası (4 düşük doygunluklu serin iğne yaprak tonu + soğuk kabuk)
    match m {
        VOX_OAK_WOOD => ([66.0 / 255.0, 56.0 / 255.0, 48.0 / 255.0], true),
        VOX_OAK_LEAF_A => ([40.0 / 255.0, 58.0 / 255.0, 50.0 / 255.0], false), // Derin Kuzey Çamı
        VOX_OAK_LEAF_B => ([54.0 / 255.0, 74.0 / 255.0, 62.0 / 255.0], false),
        VOX_PINE_WOOD => ([74.0 / 255.0, 62.0 / 255.0, 52.0 / 255.0], true),
        VOX_PINE_LEAF_A => ([46.0 / 255.0, 66.0 / 255.0, 54.0 / 255.0], false), // Serin Alp Ladini
        VOX_PINE_LEAF_B => ([62.0 / 255.0, 82.0 / 255.0, 68.0 / 255.0], false),
        VOX_BIRCH_WOOD => ([64.0 / 255.0, 58.0 / 255.0, 54.0 / 255.0], true),
        VOX_BIRCH_MARK => ([50.0 / 255.0, 46.0 / 255.0, 44.0 / 255.0], true),
        VOX_BIRCH_LEAF_A => ([44.0 / 255.0, 62.0 / 255.0, 66.0 / 255.0], false), // Buzul-Mavi Ladin
        VOX_BIRCH_LEAF_B => ([62.0 / 255.0, 82.0 / 255.0, 86.0 / 255.0], false),
        VOX_WILLOW_WOOD => ([58.0 / 255.0, 50.0 / 255.0, 44.0 / 255.0], true),
        VOX_WILLOW_LEAF_A => ([36.0 / 255.0, 52.0 / 255.0, 46.0 / 255.0], false), // Koyu Ardıç Ladini
        VOX_WILLOW_LEAF_B => ([50.0 / 255.0, 68.0 / 255.0, 58.0 / 255.0], false),
        VOX_BAMBOO_STALK => ([68.0 / 255.0, 148.0 / 255.0, 56.0 / 255.0], true),
        _ => ([0.0; 3], true),
    }
}

/// Voxelbit ilhamlı 10 benzersiz prosedürel Alp Ladini / Çam ağacı iskeleti büyütür:
/// Uzun, ince, sivri tepeli konik siluet + aşağı süpüren doğal dal çelenkleri + katmanlı iğne yaprak öbekleri.
fn grow_bespoke_biome_tree(variant_idx: usize) -> SpaceTreeSkeleton {
    let mut rng = 0xB10E_5EED_0000_0001u64
        .wrapping_add((variant_idx as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));
    let mut nodes: Vec<BranchNode> = Vec::with_capacity(120);
    let mut clusters: Vec<LeafCluster> = Vec::with_capacity(120);
    let archetype = if variant_idx == 11 {
        TreeArchetype::Bamboo
    } else if variant_idx == 12 {
        TreeArchetype::Pine
    } else if variant_idx == 13 {
        TreeArchetype::Willow
    } else {
        TreeArchetype::Oak
    };

    match variant_idx {
        // 10: Çöl Vahası Palmiyesi (kökte kalın kavisli gövde + 2 katmanlı 14 sarkık palmiye yaprağı)
        10 => {
            let steps = 20usize;
            let step_len = 0.64f32;
            let mut cur = Vec3::ZERO;
            nodes.push(BranchNode { pos: cur, parent: None, radius: 0.40, depth: 0 });
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                let lean_x = 0.42 * (t * 1.65).sin() - 0.14 * t * t;
                let lean_z = 0.22 * (t * 1.25).sin();
                let dir = Vec3::new(lean_x, 1.0, lean_z).normalize();
                cur += dir * step_len;
                let root_flare = (1.0 - t * 4.0).max(0.0);
                let r = (0.24 * (1.0 - t * 0.22) + 0.16 * root_flare * root_flare).max(0.18);
                nodes.push(BranchNode { pos: cur, parent: Some(s - 1), radius: r, depth: s as u16 });
            }
            let top = cur;
            // Solid leafy crown hub at trunk tip so fronds never detach at LOD 1/2
            clusters.push(LeafCluster {
                center: top + Vec3::new(0.0, 0.20, 0.0),
                rad: Vec3::new(0.62, 0.42, 0.62),
                alt_tone: false,
                hang_len: 0.0,
            });
            // Alt katman: 9 uzun kemerli, uçları zarifçe aşağı sarkan ana palmiye yaprağı
            for fi in 0..9usize {
                let ang = fi as f32 * (std::f32::consts::TAU / 9.0) + rng_range(&mut rng, -0.09, 0.09);
                let ca = ang.cos();
                let sa = ang.sin();
                let f_len = rng_range(&mut rng, 4.2, 4.9);
                for seg in 0..=6usize {
                    let st = 0.14 + (seg as f32 / 6.0) * 0.86;
                    let dist = st * f_len;
                    let arch_y = (st * std::f32::consts::PI * 0.72).sin() * 1.65 - st * st * 2.55;
                    let c = top + Vec3::new(ca * dist, arch_y, sa * dist);
                    let w = (0.58 * (st * std::f32::consts::PI * 0.92).sin()).max(0.20);
                    clusters.push(LeafCluster {
                        center: c,
                        rad: Vec3::new(w, 0.26, w),
                        alt_tone: seg >= 4,
                        hang_len: 0.0,
                    });
                }
            }
            // Üst katman: 5 daha dik ve kısa güneşli taç yaprağı
            for fi in 0..5usize {
                let ang = fi as f32 * (std::f32::consts::TAU / 5.0) + 0.35 + rng_range(&mut rng, -0.10, 0.10);
                let ca = ang.cos();
                let sa = ang.sin();
                let f_len = rng_range(&mut rng, 2.3, 2.8);
                for seg in 0..=4usize {
                    let st = 0.18 + (seg as f32 / 4.0) * 0.82;
                    let dist = st * f_len;
                    let arch_y = 0.35 + (st * std::f32::consts::PI * 0.60).sin() * 1.55 - st * st * 0.85;
                    let c = top + Vec3::new(ca * dist, arch_y, sa * dist);
                    let w = (0.44 * (st * std::f32::consts::PI * 0.90).sin()).max(0.18);
                    clusters.push(LeafCluster {
                        center: c,
                        rad: Vec3::new(w, 0.25, w),
                        alt_tone: true,
                        hang_len: 0.0,
                    });
                }
            }
        }
        // 11: Tekil Bambu (boğumlu tek uzun yeşil gövde + ince yan sürgünler ve tüy gibi yaprak yelpazeleri)
        11 => {
            nodes.push(BranchNode {
                pos: Vec3::ZERO,
                parent: None,
                radius: 0.15,
                depth: 0,
            });
            let segs = 18usize;
            let step_y = 0.65f32;
            let mut cur = Vec3::ZERO;
            let mut prev = 0usize;
            for s in 1..=segs {
                let t = s as f32 / segs as f32;
                let sway_x = (t * 2.1).sin() * 0.028;
                let sway_z = (t * 1.7).cos() * 0.022;
                cur += Vec3::new(sway_x, step_y, sway_z);
                let base_r = (0.13 * (1.0 - t * 0.35)).max(0.08);
                let is_node = s % 2 == 0;
                let r = if is_node { base_r * 1.32 } else { base_r };
                let idx = nodes.len();
                nodes.push(BranchNode {
                    pos: cur,
                    parent: Some(prev),
                    radius: r,
                    depth: s as u16,
                });
                prev = idx;
                if cur.y >= 3.8 && is_node {
                    let shoot_count = if cur.y >= 7.5 { 2 } else { 1 };
                    for k in 0..shoot_count {
                        let a = (s as f32 * 2.3 + k as f32 * 2.9).rem_euclid(std::f32::consts::TAU);
                        let out_len = 0.55 + (t * 0.60);
                        let tip = cur + Vec3::new(a.cos() * out_len, 0.28 + t * 0.15, a.sin() * out_len);
                        nodes.push(BranchNode {
                            pos: tip,
                            parent: Some(idx),
                            radius: 0.06,
                            depth: (s + 1) as u16,
                        });
                        clusters.push(LeafCluster {
                            center: tip,
                            rad: Vec3::new(0.75, 0.22, 0.55),
                            alt_tone: (s + k) % 2 == 0,
                            hang_len: 0.0,
                        });
                    }
                }
            }
            // Tepe tüy taç demeti
            clusters.push(LeafCluster {
                center: cur + Vec3::new(0.0, 0.35, 0.0),
                rad: Vec3::new(0.95, 0.42, 0.95),
                alt_tone: true,
                hang_len: 0.0,
            });
        }
        // 12: Akdeniz Selvisi (ince uzun alev/sütun formlu koyu yeşil ağaç)
        12 => {
            let steps = 22usize;
            let step_len = 0.66f32;
            let mut cur = Vec3::ZERO;
            nodes.push(BranchNode { pos: cur, parent: None, radius: 0.28, depth: 0 });
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                cur += Vec3::new(0.0, step_len, 0.0);
                nodes.push(BranchNode {
                    pos: cur,
                    parent: Some(s - 1),
                    radius: (0.28 * (1.0 - t * 0.62)).max(0.10),
                    depth: s as u16,
                });
                if cur.y >= 1.8 {
                    let ft = ((cur.y - 1.8) / 12.8).clamp(0.0, 1.0);
                    let r = (1.35 * (ft * 0.85 + 0.15).powf(0.35) * (1.0 - ft * 0.82)).max(0.28);
                    clusters.push(LeafCluster {
                        center: cur,
                        rad: Vec3::new(r, 0.68, r),
                        alt_tone: s % 2 == 0,
                        hang_len: 0.0,
                    });
                }
            }
            clusters.push(LeafCluster {
                center: cur + Vec3::new(0.0, 0.55, 0.0),
                rad: Vec3::new(0.20, 0.55, 0.20),
                alt_tone: true,
                hang_len: 0.0,
            });
        }
        // 13: Dev Yağmur Ormanı Ağacı (kalın gövde + düz geniş şemsiye taç + uzun sarmaşıklar)
        13 => {
            let steps = 24usize;
            let step_len = 0.72f32;
            let mut cur = Vec3::ZERO;
            nodes.push(BranchNode { pos: cur, parent: None, radius: 0.56, depth: 0 });
            let mut trunk_top_idx = 0usize;
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                cur += Vec3::new(0.04 * (t * 2.0).sin(), step_len, 0.04 * (t * 1.7).cos());
                let r = 0.52 * (1.0 - t * 0.35) + if cur.y < 2.2 { (2.2 - cur.y) * 0.12 } else { 0.0 };
                nodes.push(BranchNode { pos: cur, parent: Some(s - 1), radius: r, depth: s as u16 });
                trunk_top_idx = s;
            }
            let top = cur;
            for bi in 0..7usize {
                let ang = bi as f32 * (std::f32::consts::TAU / 7.0) + rng_range(&mut rng, -0.14, 0.14);
                let len = rng_range(&mut rng, 4.2, 5.5);
                let mid = top + Vec3::new(ang.cos() * len * 0.55, 0.55, ang.sin() * len * 0.55);
                let tip = top + Vec3::new(ang.cos() * len, 0.90, ang.sin() * len);
                let mid_i = nodes.len();
                nodes.push(BranchNode { pos: mid, parent: Some(trunk_top_idx), radius: 0.24, depth: 25 });
                nodes.push(BranchNode { pos: tip, parent: Some(mid_i), radius: 0.16, depth: 26 });
                clusters.push(LeafCluster {
                    center: mid + Vec3::new(0.0, 0.45, 0.0),
                    rad: Vec3::new(2.1, 0.55, 2.1),
                    alt_tone: bi % 2 == 0,
                    hang_len: 0.0,
                });
                clusters.push(LeafCluster {
                    center: tip + Vec3::new(0.0, 0.35, 0.0),
                    rad: Vec3::new(2.3, 0.55, 2.3),
                    alt_tone: true,
                    hang_len: rng_range(&mut rng, 3.8, 6.6),
                });
            }
            clusters.push(LeafCluster {
                center: top + Vec3::new(0.0, 1.25, 0.0),
                rad: Vec3::new(2.6, 0.65, 2.6),
                alt_tone: false,
                hang_len: 0.0,
            });
        }
        // 14: Akdeniz Şemsiye Fıstık Çamı / Çöl Akasyası (oturaklı kalın gövde + geniş şemsiye taç)
        _ => {
            let steps = 11usize;
            let step_len = 0.54f32;
            let mut cur = Vec3::ZERO;
            nodes.push(BranchNode { pos: cur, parent: None, radius: 0.40, depth: 0 });
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                cur += Vec3::new(0.10 * (t * std::f32::consts::PI).sin(), step_len, 0.06 * (t * 2.0).cos());
                nodes.push(BranchNode {
                    pos: cur,
                    parent: Some(s - 1),
                    radius: (0.40 * (1.0 - t * 0.38)).max(0.24),
                    depth: s as u16,
                });
            }
            let top = cur;
            let attach = (steps - 2).min(nodes.len() - 1);
            let base_p = nodes[attach].pos;
            for bi in 0..4usize {
                let ang = bi as f32 * (std::f32::consts::TAU / 4.0) + rng_range(&mut rng, -0.20, 0.20);
                let len = rng_range(&mut rng, 2.2, 3.0);
                let tip = base_p + Vec3::new(ang.cos() * len, rng_range(&mut rng, 0.9, 1.35), ang.sin() * len);
                nodes.push(BranchNode { pos: tip, parent: Some(attach), radius: 0.16, depth: 12 });
                clusters.push(LeafCluster {
                    center: tip + Vec3::new(0.0, 0.50, 0.0),
                    rad: Vec3::new(2.05, 0.72, 2.05),
                    alt_tone: bi % 2 == 0,
                    hang_len: 0.0,
                });
            }
            clusters.push(LeafCluster {
                center: top + Vec3::new(0.0, 0.60, 0.0),
                rad: Vec3::new(3.15, 0.78, 3.15),
                alt_tone: false,
                hang_len: 0.0,
            });
            clusters.push(LeafCluster {
                center: top + Vec3::new(0.0, 1.15, 0.0),
                rad: Vec3::new(2.35, 0.60, 2.35),
                alt_tone: true,
                hang_len: 0.0,
            });
        }
    }

    let mut max_r = 0.5f32;
    let mut max_y = 1.0f32;
    for n in &nodes {
        max_r = max_r.max(n.pos.x.hypot(n.pos.z) + n.radius);
        max_y = max_y.max(n.pos.y + n.radius);
    }
    for c in &clusters {
        max_r = max_r.max(c.center.x.hypot(c.center.z) + c.rad.x.max(c.rad.z));
        max_y = max_y.max(c.center.y + c.rad.y);
    }
    let trunk_node_count = nodes.len();
    SpaceTreeSkeleton {
        archetype,
        nodes,
        trunk_node_count,
        clusters,
        max_r,
        max_y,
    }
}

fn grow_space_colonization_tree(variant_idx: usize) -> SpaceTreeSkeleton {
    if variant_idx >= 10 {
        return grow_bespoke_biome_tree(variant_idx);
    }
    let archetype = match variant_idx {
        0..=2 => TreeArchetype::Oak,    // Derin Orman Ladini
        3..=5 => TreeArchetype::Pine,   // Sıcak Alp Çamı
        6..=7 => TreeArchetype::Birch,  // Mavi Ladin
        _ => TreeArchetype::Willow,     // Yaşlı Dev Ladin
    };
    let mut rng = 0xA1B2_C3D4_0000_0001u64
        .wrapping_add((variant_idx as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));

    let is_dead_snag = variant_idx == 7 || variant_idx == 9;
    let is_charred_snag = variant_idx == 9;

    // 10 farklı boy, genişlik, etek başlangıcı ve eğim profili (7=kuru ölü ağaç, 9=yıldırım çarpmış yaşlı gövde)
    let (tree_h, crown_y0, base_r, trunk_base_r) = match variant_idx {
        0 => (15.8f32, 3.0f32, 2.25f32, 0.36f32),
        1 => (18.0, 3.4, 2.45, 0.40),
        2 => (14.2, 2.8, 2.05, 0.32),
        3 => (16.6, 3.6, 2.40, 0.37),
        4 => (18.8, 4.0, 2.55, 0.42),
        5 => (15.0, 3.1, 2.15, 0.34),
        6 => (16.4, 3.2, 2.10, 0.35),
        7 => (10.6, 3.2, 2.10, 0.35), // Kabuğu soyulmuş kuru ölü ağaç
        8 => (20.4, 4.2, 2.65, 0.46),
        _ => (12.8, 3.6, 2.50, 0.52), // Yıldırım çarpmış kömürleşmiş/kırık dev gövde
    };

    let mut nodes: Vec<BranchNode> = Vec::with_capacity(260);
    let mut clusters: Vec<LeafCluster> = Vec::with_capacity(180);

    // 1. Hafif organik eğimli merkezi ladin gövdesi (yüzey kökü 0 -> tree_h; derin gömülü kök yok!)
    let lean_ang = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
    let lean_amp = if is_dead_snag {
        rng_range(&mut rng, 0.065, 0.125)
    } else {
        rng_range(&mut rng, 0.014, 0.038)
    };
    let trunk_step = 0.65f32;
    let trunk_steps = (tree_h / trunk_step).ceil() as usize;
    let mut cur_pos = Vec3::new(0.0, 0.0, 0.0);
    nodes.push(BranchNode {
        pos: cur_pos,
        parent: None,
        radius: trunk_base_r * 1.46,
        depth: 0,
    });

    let mut trunk_indices: Vec<usize> = Vec::with_capacity(trunk_steps + 1);
    trunk_indices.push(0);
    for s in 1..=trunk_steps {
        let tf = s as f32 / trunk_steps.max(1) as f32;
        let cx = lean_ang.cos() * lean_amp * (tf * 1.8).sin() + rng_range(&mut rng, -0.015, 0.015);
        let cz = lean_ang.sin() * lean_amp * (tf * 1.8).sin() + rng_range(&mut rng, -0.015, 0.015);
        let dir = Vec3::new(cx, 1.0, cz).normalize();
        cur_pos += dir * trunk_step;
        let parent = nodes.len() - 1;
        let mut r = trunk_base_r * (1.0 - tf * 0.68).max(0.26);
        if cur_pos.y < 2.2 {
            let flare = (1.0 - (cur_pos.y / 2.20).clamp(0.0, 1.0)).powi(2);
            r *= 1.0 + flare * 0.48;
        }
        nodes.push(BranchNode {
            pos: cur_pos,
            parent: Some(parent),
            radius: r.max(0.085),
            depth: s as u16,
        });
        trunk_indices.push(nodes.len() - 1);
    }

    let trunk_node_count = nodes.len();

    // Sağlıklı ağaçlarda gövde tabanına kısa kök payandaları (root buttresses) ekle
    if !is_dead_snag {
        let buttress_count = 3 + ((variant_idx) % 2);
        let b_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        for bi in 0..buttress_count {
            let bang = b_phase + (bi as f32 / buttress_count as f32) * std::f32::consts::TAU + rng_range(&mut rng, -0.22, 0.22);
            let b_reach = trunk_base_r * rng_range(&mut rng, 1.65, 2.25);
            let b_h = rng_range(&mut rng, 0.55, 0.85);
            let b_idx = nodes.len();
            nodes.push(BranchNode {
                pos: Vec3::new(bang.cos() * (b_reach * 0.45), b_h, bang.sin() * (b_reach * 0.45)),
                parent: Some(0),
                radius: (trunk_base_r * 0.54).max(0.11),
                depth: 1,
            });
            nodes.push(BranchNode {
                pos: Vec3::new(bang.cos() * b_reach, 0.04, bang.sin() * b_reach),
                parent: Some(b_idx),
                radius: (trunk_base_r * 0.34).max(0.08),
                depth: 2,
            });
        }
    }

    // 2. Arketipe göre benzersiz ağaç iskeleti üretimi (kopya koni görüntüsü biter!)
    let golden_angle = 2.399_963_2f32;
    if is_dead_snag {
        let limb_count = if is_charred_snag { 7usize } else { 9usize };
        let mut limb_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        for li in 0..limb_count {
            let t = (li as f32 + 0.3) / limb_count as f32;
            let y_limb = crown_y0 + t * (tree_h - crown_y0 - 0.8);
            let trunk_i = trunk_indices
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (nodes[a].pos.y - y_limb)
                        .abs()
                        .partial_cmp(&(nodes[b].pos.y - y_limb).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            let origin = Vec3::new(nodes[trunk_i].pos.x, y_limb, nodes[trunk_i].pos.z);
            let ang = limb_phase + rng_range(&mut rng, -0.35, 0.35);
            let len_b = base_r * (1.0 - t * 0.45) * rng_range(&mut rng, 0.65, 1.15);
            let rise = rng_range(&mut rng, 0.12, 0.58);
            let dir1 = Vec3::new(ang.cos(), rise, ang.sin()).normalize();
            let mid_pos = origin + dir1 * (len_b * 0.55);
            let ang2 = ang + rng_range(&mut rng, -0.55, 0.55);
            let dir2 = Vec3::new(ang2.cos(), rise + rng_range(&mut rng, 0.15, 0.55), ang2.sin()).normalize();
            let tip_pos = mid_pos + dir2 * (len_b * 0.52);

            let br_r = (trunk_base_r * 0.42 * (1.0 - t * 0.45)).max(0.068);
            let mid_idx = nodes.len();
            nodes.push(BranchNode {
                pos: mid_pos,
                parent: Some(trunk_i),
                radius: br_r,
                depth: nodes[trunk_i].depth + 1,
            });
            nodes.push(BranchNode {
                pos: tip_pos,
                parent: Some(mid_idx),
                radius: (br_r * 0.58).max(0.052),
                depth: nodes[trunk_i].depth + 2,
            });
            if li % 2 == 0 {
                let fork_ang = ang + if li % 4 == 0 { 0.72 } else { -0.72 };
                let fork_dir = Vec3::new(fork_ang.cos(), rise + 0.38, fork_ang.sin()).normalize();
                nodes.push(BranchNode {
                    pos: mid_pos + fork_dir * (len_b * 0.38),
                    parent: Some(mid_idx),
                    radius: (br_r * 0.52).max(0.050),
                    depth: nodes[trunk_i].depth + 2,
                });
            }
            limb_phase += golden_angle;
        }
    } else if archetype == TreeArchetype::Oak {
        // Meşe / Geniş yapraklı: kalın gövdeden yukarı açılan asimetrik çatallı ana dallar + katmanlı kubbeli taç!
        let limb_count = match variant_idx {
            0 => 6usize,
            1 => 7usize,
            _ => 5usize,
        };
        let mut limb_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        let spread_mult = match variant_idx {
            0 => 1.48f32,
            1 => 1.62f32,
            _ => 1.28f32,
        };
        for li in 0..limb_count {
            let t = li as f32 / limb_count.max(1) as f32;
            let y_limb = crown_y0 + 0.8 + t * (tree_h * 0.42);
            let trunk_i = trunk_indices
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (nodes[a].pos.y - y_limb)
                        .abs()
                        .partial_cmp(&(nodes[b].pos.y - y_limb).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            let origin = Vec3::new(nodes[trunk_i].pos.x, y_limb, nodes[trunk_i].pos.z);
            let ang = limb_phase + rng_range(&mut rng, -0.32, 0.32);
            let len_b = base_r * spread_mult * rng_range(&mut rng, 0.82, 1.22);
            let rise = rng_range(&mut rng, 0.36, 0.72);
            let dir1 = Vec3::new(ang.cos(), rise, ang.sin()).normalize();
            let mid_pos = origin + dir1 * (len_b * 0.52);
            let ang2 = ang + rng_range(&mut rng, -0.45, 0.45);
            let dir2 = Vec3::new(ang2.cos(), rise * 0.55 + 0.14, ang2.sin()).normalize();
            let tip_pos = mid_pos + dir2 * (len_b * 0.56);

            let br_r = (trunk_base_r * 0.40 * (1.0 - t * 0.30)).max(0.085);
            let mid_idx = nodes.len();
            nodes.push(BranchNode {
                pos: mid_pos,
                parent: Some(trunk_i),
                radius: br_r,
                depth: nodes[trunk_i].depth + 1,
            });
            nodes.push(BranchNode {
                pos: tip_pos,
                parent: Some(mid_idx),
                radius: (br_r * 0.60).max(0.055),
                depth: nodes[trunk_i].depth + 2,
            });

            // Yan çatal dal + geniş kubbeli yaprak öbekleri
            let fork_ang = ang + if li % 2 == 0 { 0.68 } else { -0.68 };
            let fork_dir = Vec3::new(fork_ang.cos(), rise * 0.65 + 0.25, fork_ang.sin()).normalize();
            let fork_tip = mid_pos + fork_dir * (len_b * 0.48);
            nodes.push(BranchNode {
                pos: fork_tip,
                parent: Some(mid_idx),
                radius: (br_r * 0.52).max(0.052),
                depth: nodes[trunk_i].depth + 2,
            });

            let r_main = rng_range(&mut rng, 1.35, 1.95);
            let r_sub = rng_range(&mut rng, 1.05, 1.55);
            let r_inner = r_main * 0.80;
            clusters.push(LeafCluster {
                center: tip_pos + Vec3::new(0.0, 0.32, 0.0),
                rad: Vec3::new(r_main, r_main * 0.68, r_main),
                alt_tone: li % 2 == 0 || t > 0.45,
                hang_len: 0.0,
            });
            clusters.push(LeafCluster {
                center: fork_tip + Vec3::new(0.0, 0.24, 0.0),
                rad: Vec3::new(r_sub, r_sub * 0.64, r_sub),
                alt_tone: li % 2 == 1,
                hang_len: 0.0,
            });
            clusters.push(LeafCluster {
                center: mid_pos + Vec3::new(0.0, 0.42, 0.0),
                rad: Vec3::new(r_inner, r_inner * 0.68, r_inner),
                alt_tone: li % 2 == 0,
                hang_len: 0.0,
            });
            limb_phase += golden_angle;
        }
        // Tepeye geniş taç kubbesi (keskin ladin sivrisi yerine yuvarlak katmanlı meşe tepesi)
        let top_pos = nodes[*trunk_indices.last().unwrap_or(&0)].pos;
        clusters.push(LeafCluster {
            center: top_pos - Vec3::new(0.0, 0.9, 0.0),
            rad: Vec3::new(2.25, 1.15, 2.25),
            alt_tone: true,
            hang_len: 0.0,
        });
        clusters.push(LeafCluster {
            center: top_pos - Vec3::new(0.45, 0.3, -0.35),
            rad: Vec3::new(1.55, 0.95, 1.55),
            alt_tone: false,
            hang_len: 0.0,
        });
    } else if archetype == TreeArchetype::Birch {
        // Huş: zarif ince gövde, yüksekte açılan dik çatallar ve örtüşen aydınlık yaprak kümeleri
        let limb_count = 7usize;
        let mut limb_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        for li in 0..limb_count {
            let t = li as f32 / limb_count as f32;
            let y_limb = crown_y0 + 1.4 + t * (tree_h * 0.45);
            let trunk_i = trunk_indices
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (nodes[a].pos.y - y_limb)
                        .abs()
                        .partial_cmp(&(nodes[b].pos.y - y_limb).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            let origin = Vec3::new(nodes[trunk_i].pos.x, y_limb, nodes[trunk_i].pos.z);
            let ang = limb_phase + rng_range(&mut rng, -0.28, 0.28);
            let len_b = base_r * rng_range(&mut rng, 0.78, 1.18);
            let rise = rng_range(&mut rng, 0.65, 1.05);
            let dir = Vec3::new(ang.cos(), rise, ang.sin()).normalize();
            let tip_pos = origin + dir * len_b;
            let mid_pos = origin + dir * (len_b * 0.52);
            nodes.push(BranchNode {
                pos: tip_pos,
                parent: Some(trunk_i),
                radius: (trunk_base_r * 0.26).max(0.055),
                depth: nodes[trunk_i].depth + 1,
            });
            let rad_xy = rng_range(&mut rng, 0.85, 1.32);
            let rad_y = rad_xy * rng_range(&mut rng, 0.85, 1.12);
            clusters.push(LeafCluster {
                center: tip_pos + Vec3::new(0.0, 0.28, 0.0),
                rad: Vec3::new(rad_xy, rad_y, rad_xy),
                alt_tone: li % 2 == 0,
                hang_len: 0.0,
            });
            clusters.push(LeafCluster {
                center: mid_pos + Vec3::new(0.0, 0.34, 0.0),
                rad: Vec3::new(rad_xy * 0.78, rad_y * 0.78, rad_xy * 0.78),
                alt_tone: li % 2 == 1,
                hang_len: 0.0,
            });
            limb_phase += golden_angle;
        }
        let top_pos = nodes[*trunk_indices.last().unwrap_or(&0)].pos;
        clusters.push(LeafCluster {
            center: top_pos - Vec3::new(0.0, 0.4, 0.0),
            rad: Vec3::new(1.18, 1.55, 1.18),
            alt_tone: true,
            hang_len: 0.0,
        });
    } else if archetype == TreeArchetype::Willow {
        // Söğüt / Yaşlı Dev: kalın gövdeden şemsiye gibi yayılan kemer dallar ve sarkan yaprak perdeleri!
        let limb_count = 7usize;
        let mut limb_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        for li in 0..limb_count {
            let t = li as f32 / limb_count as f32;
            let y_limb = (tree_h * 0.56) + t * (tree_h * 0.28);
            let trunk_i = trunk_indices
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (nodes[a].pos.y - y_limb)
                        .abs()
                        .partial_cmp(&(nodes[b].pos.y - y_limb).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            let origin = Vec3::new(nodes[trunk_i].pos.x, y_limb, nodes[trunk_i].pos.z);
            let ang = limb_phase + rng_range(&mut rng, -0.25, 0.25);
            let len_b = base_r * rng_range(&mut rng, 1.25, 1.72);
            let dir1 = Vec3::new(ang.cos(), rng_range(&mut rng, 0.35, 0.58), ang.sin()).normalize();
            let mid_pos = origin + dir1 * (len_b * 0.54);
            let dir2 = Vec3::new(ang.cos(), -0.18, ang.sin()).normalize();
            let tip_pos = mid_pos + dir2 * (len_b * 0.52);

            let br_r = (trunk_base_r * 0.34).max(0.075);
            let mid_idx = nodes.len();
            nodes.push(BranchNode {
                pos: mid_pos,
                parent: Some(trunk_i),
                radius: br_r,
                depth: nodes[trunk_i].depth + 1,
            });
            nodes.push(BranchNode {
                pos: tip_pos,
                parent: Some(mid_idx),
                radius: (br_r * 0.58).max(0.055),
                depth: nodes[trunk_i].depth + 2,
            });

            let r_pad = rng_range(&mut rng, 1.25, 1.75);
            clusters.push(LeafCluster {
                center: mid_pos + Vec3::new(0.0, 0.36, 0.0),
                rad: Vec3::new(r_pad, r_pad * 0.52, r_pad),
                alt_tone: li % 2 == 0,
                hang_len: 0.0,
            });
            // Sarkan yaprak perdesi (`hang_len > 0.2` rasterizer tarafından otomatik çizilir)
            clusters.push(LeafCluster {
                center: tip_pos + Vec3::new(0.0, 0.22, 0.0),
                rad: Vec3::new(r_pad * 0.85, r_pad * 0.48, r_pad * 0.85),
                alt_tone: li % 2 == 1,
                hang_len: rng_range(&mut rng, 1.8, 3.8),
            });
            limb_phase += golden_angle;
        }
        let top_pos = nodes[*trunk_indices.last().unwrap_or(&0)].pos;
        clusters.push(LeafCluster {
            center: top_pos - Vec3::new(0.0, 0.8, 0.0),
            rad: Vec3::new(2.15, 1.05, 2.15),
            alt_tone: true,
            hang_len: 0.0,
        });
    } else {
        // Varyasyonlu Alp Çamı / Ladin (`3..=5`): her varyantta farklı etek aralığı, sarkma ve asimetri
        let mut whorl_phase = rng_range(&mut rng, 0.0, std::f32::consts::TAU);
        let mut y_cur = crown_y0;
        let crown_span = (tree_h - 0.55 - crown_y0).max(2.0);
        let mut tier_i = 0usize;
        let (tier_step_base, droop_base, bough_pow) = match variant_idx {
            3 => (0.76f32, -0.36f32, 0.86f32),
            4 => (0.64f32, -0.46f32, 1.02f32),
            _ => (0.92f32, -0.22f32, 0.74f32),
        };
        while y_cur < tree_h - 0.55 {
            let t = ((y_cur - crown_y0) / crown_span).clamp(0.0, 1.0);
            let trunk_i = trunk_indices
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (nodes[a].pos.y - y_cur)
                        .abs()
                        .partial_cmp(&(nodes[b].pos.y - y_cur).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            let origin = Vec3::new(nodes[trunk_i].pos.x, y_cur, nodes[trunk_i].pos.z);

            let profile = (1.0 - t).powf(bough_pow);
            let tier_jitter = rng_range(&mut rng, 0.80, 1.22);
            let bough_len = (base_r * profile * tier_jitter).max(0.28);
            let n_boughs: usize = if t > 0.78 {
                3
            } else if t > 0.42 {
                4
            } else if variant_idx == 5 && tier_i % 2 == 1 {
                3
            } else {
                5
            };

            for bi in 0..n_boughs {
                let ang = whorl_phase
                    + (bi as f32 / n_boughs as f32) * std::f32::consts::TAU
                    + rng_range(&mut rng, -0.30, 0.30);
                let len_b = bough_len * rng_range(&mut rng, 0.78, 1.22);
                let droop = droop_base * (1.0 - t * 1.15);
                let dir1 = Vec3::new(ang.cos(), droop, ang.sin()).normalize();
                let mid_pos = origin + dir1 * (len_b * 0.56);
                let dir2 = Vec3::new(ang.cos(), droop * 0.35 + 0.10, ang.sin()).normalize();
                let tip_pos = mid_pos + dir2 * (len_b * 0.46);

                let br_r = (0.095 * (1.0 - t * 0.55)).max(0.048);
                let mid_idx = nodes.len();
                nodes.push(BranchNode {
                    pos: mid_pos,
                    parent: Some(trunk_i),
                    radius: br_r,
                    depth: nodes[trunk_i].depth + 1,
                });
                nodes.push(BranchNode {
                    pos: tip_pos,
                    parent: Some(mid_idx),
                    radius: (br_r * 0.65).max(0.045),
                    depth: nodes[trunk_i].depth + 2,
                });

                let rad_mid = (0.34 + 0.42 * profile) * rng_range(&mut rng, 0.86, 1.16);
                let rad_tip = (0.26 + 0.32 * profile) * rng_range(&mut rng, 0.84, 1.16);
                clusters.push(LeafCluster {
                    center: mid_pos + Vec3::new(0.0, 0.08, 0.0),
                    rad: Vec3::new(rad_mid, rad_mid * 0.50, rad_mid),
                    alt_tone: t > 0.52,
                    hang_len: 0.0,
                });
                clusters.push(LeafCluster {
                    center: tip_pos + Vec3::new(dir2.x * 0.10, 0.04, dir2.z * 0.10),
                    rad: Vec3::new(rad_tip, rad_tip * 0.44, rad_tip),
                    alt_tone: t > 0.38 || (bi % 2 == 0 && t > 0.22),
                    hang_len: 0.0,
                });
            }

            whorl_phase += golden_angle;
            tier_i += 1;
            let dy_step = (tier_step_base - t * 0.18) * rng_range(&mut rng, 0.86, 1.16);
            y_cur += dy_step;
        }

        // Sivri Alp ladini zirve iğnesi
        let top_pos = nodes[*trunk_indices.last().unwrap_or(&0)].pos;
        clusters.push(LeafCluster {
            center: top_pos - Vec3::new(0.0, 0.15, 0.0),
            rad: Vec3::new(0.32, 0.58, 0.32),
            alt_tone: true,
            hang_len: 0.0,
        });
        clusters.push(LeafCluster {
            center: top_pos + Vec3::new(0.0, 0.32, 0.0),
            rad: Vec3::new(0.16, 0.48, 0.16),
            alt_tone: true,
            hang_len: 0.0,
        });
    }

    let mut max_r = 2.0f32;
    let mut max_y = 6.0f32;
    for cl in &clusters {
        let r = cl.center.x.hypot(cl.center.z) + cl.rad.x.max(cl.rad.z);
        max_r = max_r.max(r);
        max_y = max_y.max(cl.center.y + cl.rad.y);
    }
    for nd in &nodes {
        let r = nd.pos.x.hypot(nd.pos.z) + nd.radius;
        max_r = max_r.max(r);
        max_y = max_y.max(nd.pos.y + nd.radius);
    }

    SpaceTreeSkeleton {
        archetype,
        nodes,
        trunk_node_count,
        clusters,
        max_r: max_r + 0.4,
        max_y: max_y + 0.4,
    }
}

/// 10 benzersiz Space Colonization varyasyonunu 3 LOD'da (`12.5 / 30 / 65 cm`) paralel pişirir.
pub fn bake_space_colonization_atlas() -> SpaceTreeAtlas {
    const FACE_DIRS: [([i32; 3], [f32; 3], f32); 6] = [
        ([1, 0, 0], [1.0, 0.0, 0.0], 0.86),
        ([-1, 0, 0], [-1.0, 0.0, 0.0], 0.84),
        ([0, 1, 0], [0.0, 1.0, 0.0], 1.00),
        ([0, -1, 0], [0.0, -1.0, 0.0], 0.60),
        ([0, 0, 1], [0.0, 0.0, 1.0], 0.90),
        ([0, 0, -1], [0.0, 0.0, -1.0], 0.80),
    ];

    let per_variant: Vec<(Vec<FloraVertex>, Vec<u32>, [FloraMeshRange; TREE_LOD_COUNT])> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..SPACE_TREE_VARIANTS)
                .map(|vi| {
                    scope.spawn(move || {
                        let skel = grow_space_colonization_tree(vi);
                        let mut verts = Vec::with_capacity(16_000);
                        let mut idxs = Vec::with_capacity(24_000);
                        let mut v_ranges = [FloraMeshRange::default(); TREE_LOD_COUNT];

                        let (wood_m, leaf_a, leaf_b) = match skel.archetype {
                            TreeArchetype::Oak => (VOX_OAK_WOOD, VOX_OAK_LEAF_A, VOX_OAK_LEAF_B),
                            TreeArchetype::Pine => (VOX_PINE_WOOD, VOX_PINE_LEAF_A, VOX_PINE_LEAF_B),
                            TreeArchetype::Birch => {
                                (VOX_BIRCH_WOOD, VOX_BIRCH_LEAF_A, VOX_BIRCH_LEAF_B)
                            }
                            TreeArchetype::Willow => {
                                (VOX_WILLOW_WOOD, VOX_WILLOW_LEAF_A, VOX_WILLOW_LEAF_B)
                            }
                            TreeArchetype::Bamboo => {
                                (VOX_BAMBOO_STALK, VOX_OAK_LEAF_A, VOX_OAK_LEAF_B)
                            }
                        };
                        let inv_h = 1.0 / skel.max_y.max(1.0);

                        for (li, &vox_m) in LOD_VOXEL_M.iter().enumerate() {
                            let r_cells = (skel.max_r / vox_m).ceil() as i32 + 1;
                            let y_min_c = 0i32; // gövde yüzeyden başlar; yer altına gömülü kök üretilmez
                            let y_max_c = (skel.max_y / vox_m).ceil() as i32 + 1;
                            let nx = (r_cells * 2 + 1) as usize;
                            let ny = (y_max_c - y_min_c + 1) as usize;
                            let nz = nx;
                            let mut grid = vec![VOX_AIR; nx * ny * nz];

                            let to_ix = |x: f32| ((x / vox_m).floor() as i32 + r_cells).clamp(0, nx as i32 - 1) as usize;
                            let to_iy = |y: f32| ((y / vox_m).floor() as i32 - y_min_c).clamp(0, ny as i32 - 1) as usize;
                            let to_iz = |z: f32| ((z / vox_m).floor() as i32 + r_cells).clamp(0, nz as i32 - 1) as usize;

                            // LOD 1/2'de ince gövde yaprakların altında ezilmesin: alt merkez sütunu (0..2.4 m)
                            // baştan wood_m olarak işaretlenir.
                            if li >= 1 {
                                let ix_center = to_ix(0.0);
                                let iz_center = to_iz(0.0);
                                let ty_max = to_iy(2.4);
                                for iy in 0..=ty_max {
                                    grid[ix_center + (iy * nz + iz_center) * nx] = wood_m;
                                }
                            }

                            // A) Yaprak kümelerini lokal AABB'lerine rasterize et (hızlı O(clusters * local_box)!)
                            let is_coarse = li >= 2;
                            let coarse_pad = if is_coarse { vox_m * 0.44 } else { 0.0 };
                            for (ci, cl) in skel.clusters.iter().enumerate() {
                                let mat = if cl.alt_tone { leaf_b } else { leaf_a };
                                let rx = cl.rad.x + coarse_pad;
                                let ry = cl.rad.y + coarse_pad * 0.72;
                                let rz = cl.rad.z + coarse_pad;
                                let x0 = to_ix(cl.center.x - rx - vox_m);
                                let x1 = to_ix(cl.center.x + rx + vox_m);
                                let y0 = to_iy(cl.center.y - ry - vox_m);
                                let y1 = to_iy(cl.center.y + ry + vox_m);
                                let z0 = to_iz(cl.center.z - rz - vox_m);
                                let z1 = to_iz(cl.center.z + rz + vox_m);
                                let inv_rx = 1.0 / rx.max(0.2);
                                let inv_ry = 1.0 / ry.max(0.2);
                                let inv_rz = 1.0 / rz.max(0.2);
                                for iy in y0..=y1 {
                                    let wy = (iy as i32 + y_min_c) as f32 * vox_m + vox_m * 0.5;
                                    if li >= 1 && wy < 1.35 {
                                        continue;
                                    }
                                    let dy = (wy - cl.center.y) * inv_ry;
                                    for iz in z0..=z1 {
                                        let wz = (iz as i32 - r_cells) as f32 * vox_m + vox_m * 0.5;
                                        let dz = (wz - cl.center.z) * inv_rz;
                                        for ix in x0..=x1 {
                                            let idx = ix + (iy * nz + iz) * nx;
                                            if li >= 1 && grid[idx] == wood_m {
                                                continue;
                                            }
                                            let wx = (ix as i32 - r_cells) as f32 * vox_m + vox_m * 0.5;
                                            let dx = (wx - cl.center.x) * inv_rx;
                                            // Yassı üstlü voksel raf formu + 18.75 cm basamaklı organik kırılım ->
                                            // Greedy Meshing büyük düz yüzeyleri birleştirir (3-4x daha az üçgen!)
                                            let dy_s = dy.abs();
                                            let d2 = dx * dx + dz * dz + dy_s * dy_s * dy_s;
                                            if d2 > 1.32 {
                                                continue;
                                            }
                                            let qx = (wx * 5.333).floor() * 0.1875;
                                            let qy = (wy * 5.333).floor() * 0.1875;
                                            let qz = (wz * 5.333).floor() * 0.1875;
                                            let ph = ci as f32 * 1.73;
                                            let w1 = (qx * 2.3 + qy * 1.6 + ph).sin()
                                                * (qz * 2.3 - qy * 1.5 - ph).cos();
                                            let organic = w1 * 0.28;
                                            let underside_carve = if dy < -0.25 { 0.16 } else { 0.0 };
                                            if d2 <= 0.88 + organic - underside_carve {
                                                grid[idx] = mat;
                                            }
                                        }
                                    }
                                }
                                // Söğüt sarkan yaprak perdeleri (sadece ana gövdeden dışta, birbirine bağlı şeritler)
                                if cl.hang_len > 0.2 && !is_coarse {
                                    let sx = to_ix(cl.center.x);
                                    let sz = to_iz(cl.center.z);
                                    let hy1 = to_iy(cl.center.y);
                                    let hy0 = to_iy((cl.center.y - cl.hang_len).max(1.4));
                                    for iy in hy0..=hy1 {
                                        grid[sx + (iy * nz + sz) * nx] = mat;
                                    }
                                }
                            }

                            // B) Gövde ve ince dalları lokal kapsül AABB'lerine rasterize et
                            //    (Uzak LOD 1/2'de ana gövde yere kadar kesintisiz çizilir -> 0 havada süzülen yaprak!)
                            let min_r = if li >= 1 {
                                (vox_m * 0.74).max(0.045)
                            } else {
                                (vox_m * 0.56).max(0.045)
                            };
                            for nd in &skel.nodes {
                                let Some(pi) = nd.parent else { continue };
                                let a = skel.nodes[pi].pos;
                                let b = nd.pos;
                                let is_central_trunk =
                                    a.x.abs().max(a.z.abs()) < 0.75 && b.x.abs().max(b.z.abs()) < 0.75;
                                let ra = skel.nodes[pi].radius.max(min_r);
                                let rb = nd.radius.max(min_r);
                                if is_coarse && !is_central_trunk && !skel.clusters.is_empty() {
                                    continue;
                                }
                                if li >= 1 && (is_central_trunk || nd.radius >= 0.10) {
                                    let steps = ((b - a).length() / (vox_m * 0.40)).ceil().max(1.0) as i32;
                                    for st in 0..=steps {
                                        let t = st as f32 / steps as f32;
                                        let sp = a + (b - a) * t;
                                        let sx = to_ix(sp.x);
                                        let sy = to_iy(sp.y);
                                        let sz = to_iz(sp.z);
                                        let g_idx = sx + (sy * nz + sz) * nx;
                                        if grid[g_idx] == VOX_AIR || sp.y <= 2.4 {
                                            grid[g_idx] = wood_m;
                                        }
                                    }
                                }
                                let r_pad = ra.max(rb) + vox_m;
                                let x0 = to_ix(a.x.min(b.x) - r_pad);
                                let x1 = to_ix(a.x.max(b.x) + r_pad);
                                let y0 = to_iy(a.y.min(b.y) - r_pad);
                                let y1 = to_iy(a.y.max(b.y) + r_pad);
                                let z0 = to_iz(a.z.min(b.z) - r_pad);
                                let z1 = to_iz(a.z.max(b.z) + r_pad);
                                let ab = b - a;
                                let len2 = ab.length_squared().max(1e-6);

                                for iy in y0..=y1 {
                                    let wy = (iy as i32 + y_min_c) as f32 * vox_m + vox_m * 0.5;
                                    for iz in z0..=z1 {
                                        let wz = (iz as i32 - r_cells) as f32 * vox_m + vox_m * 0.5;
                                        for ix in x0..=x1 {
                                            let idx = ix + (iy * nz + iz) * nx;
                                            if (li >= 1 && !skel.clusters.is_empty() && (wy > 2.4 || !is_central_trunk) && grid[idx] != VOX_AIR)
                                                || (is_coarse && grid[idx] != VOX_AIR)
                                            {
                                                continue;
                                            }
                                            let wx = (ix as i32 - r_cells) as f32 * vox_m + vox_m * 0.5;
                                            let p = Vec3::new(wx, wy, wz);
                                            let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
                                            let r = ra + (rb - ra) * t;
                                            if (p - (a + ab * t)).length_squared() <= r * r {
                                                let wmat = if wood_m == VOX_BIRCH_WOOD
                                                    && vox_m <= 0.15
                                                    && hash3_f32(ix as i32, iy as i32 * 3, iz as i32, 0xB1AC) > 0.87
                                                {
                                                    VOX_BIRCH_MARK
                                                } else {
                                                    wood_m
                                                };
                                                grid[idx] = wmat;
                                            }
                                        }
                                    }
                                }
                            }

                            // C) 2 geçişli kopuk yaprak küpü temizliği (isolated-voxel pruning -> 0 havada kırıntı!)
                            if !is_coarse {
                                let mut to_clear = Vec::new();
                                for _pass in 0..2 {
                                    to_clear.clear();
                                    for iy in 1..(ny - 1) {
                                        for iz in 1..(nz - 1) {
                                            for ix in 1..(nx - 1) {
                                                let idx = ix + (iy * nz + iz) * nx;
                                                let m = grid[idx];
                                                if m == VOX_AIR || mat_srgb_and_flags(m).1 {
                                                    continue;
                                                }
                                                let mut nb = 0u8;
                                                if grid[idx + 1] != VOX_AIR { nb += 1; }
                                                if grid[idx - 1] != VOX_AIR { nb += 1; }
                                                if grid[idx + nx] != VOX_AIR { nb += 1; }
                                                if grid[idx - nx] != VOX_AIR { nb += 1; }
                                                if grid[idx + nx * nz] != VOX_AIR { nb += 1; }
                                                if grid[idx - nx * nz] != VOX_AIR { nb += 1; }
                                                if nb < 2 {
                                                    to_clear.push(idx);
                                                }
                                            }
                                        }
                                    }
                                    for &idx in &to_clear {
                                        grid[idx] = VOX_AIR;
                                    }
                                }
                            }

                            // D) 2B Greedy Meshing
                            let base_v = verts.len() as u32;
                            let base_i = idxs.len() as u32;
                            let get_m = |ix: i32, iy: i32, iz: i32| -> u8 {
                                if ix < 0 || ix as usize >= nx || iy < 0 || iy as usize >= ny || iz < 0 || iz as usize >= nz {
                                    VOX_AIR
                                } else {
                                    grid[ix as usize + (iy as usize * nz + iz as usize) * nx]
                                }
                            };

                            for face_id in 0..6usize {
                                let (d_vec, norm, dir_ao) = FACE_DIRS[face_id];
                                let (d_len, u_len, v_len) = match face_id {
                                    0 | 1 => (nx, ny, nz),
                                    2 | 3 => (ny, nx, nz),
                                    _ => (nz, nx, ny),
                                };
                                let mut mask = vec![VOX_AIR; u_len * v_len];
                                for d_idx in 0..d_len {
                                    mask.fill(VOX_AIR);
                                    for v in 0..v_len {
                                        for u in 0..u_len {
                                            let (ix, iy, iz) = match face_id {
                                                0 | 1 => (d_idx as i32, u as i32, v as i32),
                                                2 | 3 => (u as i32, d_idx as i32, v as i32),
                                                _ => (u as i32, v as i32, d_idx as i32),
                                            };
                                            let m = get_m(ix, iy, iz);
                                            if m != VOX_AIR && get_m(ix + d_vec[0], iy + d_vec[1], iz + d_vec[2]) == VOX_AIR {
                                                mask[u + v * u_len] = m;
                                            }
                                        }
                                    }
                                    for v in 0..v_len {
                                        let mut u = 0usize;
                                        while u < u_len {
                                            let m = mask[u + v * u_len];
                                            if m == VOX_AIR {
                                                u += 1;
                                                continue;
                                            }
                                            let mut w = 1usize;
                                            while u + w < u_len && mask[(u + w) + v * u_len] == m {
                                                w += 1;
                                            }
                                            let mut h = 1usize;
                                            'grow_h: while v + h < v_len {
                                                for du in 0..w {
                                                    if mask[(u + du) + (v + h) * u_len] != m {
                                                        break 'grow_h;
                                                    }
                                                }
                                                h += 1;
                                            }
                                            for dv in 0..h {
                                                for du in 0..w {
                                                    mask[(u + du) + (v + dv) * u_len] = VOX_AIR;
                                                }
                                            }

                                            let (c0, c1, c2, c3, y_mid) = match face_id {
                                                0 => {
                                                    let x = ((d_idx as i32 - r_cells) + 1) as f32 * vox_m;
                                                    let y0 = (u as i32 + y_min_c) as f32 * vox_m;
                                                    let y1 = ((u + w) as i32 + y_min_c) as f32 * vox_m;
                                                    let z0 = (v as i32 - r_cells) as f32 * vox_m;
                                                    let z1 = ((v + h) as i32 - r_cells) as f32 * vox_m;
                                                    ([x, y0, z0], [x, y1, z0], [x, y1, z1], [x, y0, z1], (y0 + y1) * 0.5)
                                                }
                                                1 => {
                                                    let x = (d_idx as i32 - r_cells) as f32 * vox_m;
                                                    let y0 = (u as i32 + y_min_c) as f32 * vox_m;
                                                    let y1 = ((u + w) as i32 + y_min_c) as f32 * vox_m;
                                                    let z0 = (v as i32 - r_cells) as f32 * vox_m;
                                                    let z1 = ((v + h) as i32 - r_cells) as f32 * vox_m;
                                                    ([x, y0, z1], [x, y1, z1], [x, y1, z0], [x, y0, z0], (y0 + y1) * 0.5)
                                                }
                                                2 => {
                                                    let y = ((d_idx as i32 + y_min_c) + 1) as f32 * vox_m;
                                                    let x0 = (u as i32 - r_cells) as f32 * vox_m;
                                                    let x1 = ((u + w) as i32 - r_cells) as f32 * vox_m;
                                                    let z0 = (v as i32 - r_cells) as f32 * vox_m;
                                                    let z1 = ((v + h) as i32 - r_cells) as f32 * vox_m;
                                                    ([x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0], y)
                                                }
                                                3 => {
                                                    let y = (d_idx as i32 + y_min_c) as f32 * vox_m;
                                                    let x0 = (u as i32 - r_cells) as f32 * vox_m;
                                                    let x1 = ((u + w) as i32 - r_cells) as f32 * vox_m;
                                                    let z0 = (v as i32 - r_cells) as f32 * vox_m;
                                                    let z1 = ((v + h) as i32 - r_cells) as f32 * vox_m;
                                                    ([x0, y, z1], [x0, y, z0], [x1, y, z0], [x1, y, z1], y)
                                                }
                                                4 => {
                                                    let z = ((d_idx as i32 - r_cells) + 1) as f32 * vox_m;
                                                    let x0 = (u as i32 - r_cells) as f32 * vox_m;
                                                    let x1 = ((u + w) as i32 - r_cells) as f32 * vox_m;
                                                    let y0 = (v as i32 + y_min_c) as f32 * vox_m;
                                                    let y1 = ((v + h) as i32 + y_min_c) as f32 * vox_m;
                                                    ([x1, y0, z], [x1, y1, z], [x0, y1, z], [x0, y0, z], (y0 + y1) * 0.5)
                                                }
                                                _ => {
                                                    let z = (d_idx as i32 - r_cells) as f32 * vox_m;
                                                    let x0 = (u as i32 - r_cells) as f32 * vox_m;
                                                    let x1 = ((u + w) as i32 - r_cells) as f32 * vox_m;
                                                    let y0 = (v as i32 + y_min_c) as f32 * vox_m;
                                                    let y1 = ((v + h) as i32 + y_min_c) as f32 * vox_m;
                                                    ([x0, y0, z], [x0, y1, z], [x1, y1, z], [x1, y0, z], (y0 + y1) * 0.5)
                                                }
                                            };

                                            let (col, is_wood) = mat_srgb_and_flags(m);
                                            let h_frac = (y_mid * inv_h).clamp(0.0, 1.0);
                                            let final_col = if is_wood {
                                                col
                                            } else {
                                                let crown_sun = (h_frac * 0.85
                                                    + if face_id == 2 { 0.32 } else if face_id == 3 { -0.26 } else { 0.0 })
                                                    .clamp(0.0, 1.0);
                                                [
                                                    (col[0] * (0.76 + 0.44 * crown_sun)).clamp(0.0, 1.0),
                                                    (col[1] * (0.78 + 0.32 * crown_sun)).clamp(0.0, 1.0),
                                                    (col[2] * (0.84 + 0.10 * crown_sun)).clamp(0.0, 1.0),
                                                ]
                                            };
                                            // Gerçek 3B taç-içi konik/küresel öz-gölgeleme (köşe-başı radyal AO + üst dal kapanımı):
                                            // Her irtifa katmanının kendi koni yarıçapına göre gövdeye yakın iç dallar derin
                                            // kadife gölgeye iner, dış güneşli dal uçları belirgin 3B hacimle öne çıkar!
                                            let x_mid = 0.25 * (c0[0] + c1[0] + c2[0] + c3[0]);
                                            let z_mid = 0.25 * (c0[2] + c1[2] + c2[2] + c3[2]);
                                            let above_ix = to_ix(x_mid);
                                            let above_iz = to_iz(z_mid);
                                            let above_iy1 = to_iy(y_mid + vox_m * 1.4);
                                            let above_iy2 = to_iy(y_mid + vox_m * 3.0);
                                            let mut sky_occ = 0.0f32;
                                            if grid[above_ix + (above_iy1 * nz + above_iz) * nx] != VOX_AIR {
                                                sky_occ += 0.34;
                                            }
                                            if grid[above_ix + (above_iy2 * nz + above_iz) * nx] != VOX_AIR {
                                                sky_occ += 0.24;
                                            }
                                            let tint = if is_wood { 0.0 } else { 1.0 };
                                            let vb = (verts.len() as u32) - base_v;
                                            for c in [c0, c1, c2, c3] {
                                                let vh = (c[1] * inv_h).clamp(0.0, 1.0);
                                                let local_crown_r = (skel.max_r * (1.0 - vh * 0.72)).max(0.45);
                                                let v_rad_t = (c[0].hypot(c[2]) / local_crown_r).clamp(0.0, 1.0);
                                                let crown_occ = if is_wood {
                                                    (0.78 + 0.22 * vh) * (1.0 - sky_occ * 0.28)
                                                } else {
                                                    (0.24 + 0.54 * v_rad_t.powf(0.85) + 0.22 * vh) * (1.0 - sky_occ)
                                                };
                                                let ao = (dir_ao * crown_occ).clamp(0.18, 1.0);
                                                verts.push(FloraVertex {
                                                    pos_wind: [c[0], c[1], c[2], 0.0],
                                                    norm_ao: [norm[0], norm[1], norm[2], ao],
                                                    color_tint: [final_col[0], final_col[1], final_col[2], tint],
                                                });
                                            }
                                            idxs.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
                                            u += w;
                                        }
                                    }
                                }
                            }

                            v_ranges[li] = FloraMeshRange {
                                index_offset: base_i,
                                index_count: (idxs.len() as u32) - base_i,
                                vertex_offset: base_v as i32,
                            };
                        }
                        (verts, idxs, v_ranges)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

    let total_v: usize = per_variant.iter().map(|(v, _, _)| v.len()).sum();
    let total_i: usize = per_variant.iter().map(|(_, i, _)| i.len()).sum();
    let mut vertices = Vec::with_capacity(total_v);
    let mut indices = Vec::with_capacity(total_i);
    let mut ranges = [FloraMeshRange::default(); TREE_ATLAS_SLOTS];

    for (vi, (kv, ki_idx, kr)) in per_variant.into_iter().enumerate() {
        let v_off = vertices.len() as i32;
        let i_off = indices.len() as u32;
        vertices.extend(kv);
        indices.extend(ki_idx);
        for li in 0..TREE_LOD_COUNT {
            ranges[vi * TREE_LOD_COUNT + li] = FloraMeshRange {
                index_offset: kr[li].index_offset + i_off,
                index_count: kr[li].index_count,
                vertex_offset: kr[li].vertex_offset + v_off,
            };
        }
    }

    SpaceTreeAtlas {
        vertices,
        indices,
        ranges,
    }
}

/// Statik bir GPU-instanced ağacı gerçek zamanlı fizik/yıkım için `DetachedCluster` mikro-voksel gövdesine çevirir.
/// Gövde ve dallar `6.25 cm` tam çözünürlükte dolu, yaprak kümeleri ise `6.25 cm` kalın kabuk olarak rasterize edilir.
pub(crate) fn voxelize_tree_cluster(
    variant_idx: usize,
    world_pos: Vec3,
    scale: f32,
    yaw: f32,
) -> Option<mirugeng_voxel::editable_world::DetachedCluster> {
    let (vox_map, r_cells, y_min_c, wood_mat) =
        build_tree_voxel_map(variant_idx, scale, yaw, true)?;
    tree_vox_map_to_cluster(world_pos, vox_map, r_cells, y_min_c, wood_mat)
}

/// Devrilen ağaç için yalnızca katı gövdeyi voxeller (yapraklar/dallar düşüş başında yok olur).
#[allow(dead_code)]
pub(crate) fn voxelize_tree_trunk_cluster(
    variant_idx: usize,
    world_pos: Vec3,
    scale: f32,
    yaw: f32,
) -> Option<mirugeng_voxel::editable_world::DetachedCluster> {
    let (vox_map, r_cells, y_min_c, wood_mat) =
        build_tree_voxel_map(variant_idx, scale, yaw, false)?;
    tree_vox_map_to_cluster(world_pos, vox_map, r_cells, y_min_c, wood_mat)
}

/// Kesilen ağacın gövdesini tabandaki kök kütüğü (`stump_cells` voksel yüksekliği) ve
/// ondan ayrılan üst gövde olarak ikiye böler. Kütük ağacın doğal tabanıyla aynı voxellerden oluşur.
pub(crate) fn voxelize_tree_trunk_with_stump(
    variant_idx: usize,
    world_pos: Vec3,
    scale: f32,
    yaw: f32,
    stump_cells: u16,
) -> Option<(
    Option<mirugeng_voxel::editable_world::DetachedCluster>,
    mirugeng_voxel::editable_world::DetachedCluster,
)> {
    let (vox_map, r_cells, y_min_c, wood_mat) =
        build_tree_voxel_map(variant_idx, scale, yaw, false)?;
    let step_m = mirugeng_voxel::MICRO_VOXEL_M;
    let mut stump_map: std::collections::HashMap<(i32, i32, i32), u8> =
        std::collections::HashMap::new();
    let mut upper_voxels: Vec<([u16; 3], u8)> = Vec::with_capacity(vox_map.len());
    let mut sx = 0.0f32;
    let mut sz = 0.0f32;
    let mut sn = 0.0f32;
    for ((ix, iy, iz), mat) in vox_map {
        let lx = (ix + r_cells).max(0) as u16;
        let ly = (iy - y_min_c).max(0) as u16;
        let lz = (iz + r_cells).max(0) as u16;
        if ly < stump_cells {
            stump_map.insert((lx as i32, ly as i32, lz as i32), mat);
            sx += lx as f32;
            sz += lz as f32;
            sn += 1.0;
        } else {
            upper_voxels.push(([lx, ly, lz], mat));
        }
    }
    if upper_voxels.is_empty() {
        return None;
    }

    // Devrilen gövdenin en üstündeki kürdan gibi incelen cılız ucu buda;
    // geriye kalın, dolgun tomruk gövdesi kalsın ve alt/üst kesim yüzleri taze iç odun olsun.
    {
        let mut slice_counts: std::collections::HashMap<u16, usize> =
            std::collections::HashMap::new();
        let mut min_ly = u16::MAX;
        let mut max_ly = 0u16;
        for &([_, ly, _], _) in &upper_voxels {
            *slice_counts.entry(ly).or_insert(0) += 1;
            min_ly = min_ly.min(ly);
            max_ly = max_ly.max(ly);
        }
        // En az 48 voksel (3.0 m) koru; üstten aşağı inerek kesiti 14 vokselin altında kalan ince ucu at.
        let min_keep_ly = min_ly.saturating_add(48);
        let mut cut_top_ly = max_ly;
        while cut_top_ly > min_keep_ly {
            let cnt = slice_counts.get(&cut_top_ly).copied().unwrap_or(0);
            if cnt >= 14 {
                break;
            }
            cut_top_ly -= 1;
        }
        upper_voxels.retain(|&([_, ly, _], _)| ly <= cut_top_ly);

        // Alt kesim yüzünde (ly == min_ly) ve üst kesim yüzünde (ly == cut_top_ly) taze iç odun göbeği
        for target_ly in [min_ly, cut_top_ly] {
            let mut sum_x = 0.0f32;
            let mut sum_z = 0.0f32;
            let mut cnt = 0.0f32;
            for &([lx, ly, lz], _) in &upper_voxels {
                if ly == target_ly {
                    sum_x += lx as f32;
                    sum_z += lz as f32;
                    cnt += 1.0;
                }
            }
            if cnt >= 9.0 {
                let cx = sum_x / cnt;
                let cz = sum_z / cnt;
                let mut max_r = 1.0f32;
                for &([lx, ly, lz], _) in &upper_voxels {
                    if ly == target_ly {
                        let d = ((lx as f32 - cx).powi(2) + (lz as f32 - cz).powi(2)).sqrt();
                        max_r = max_r.max(d);
                    }
                }
                let inner_r = (max_r - 1.05).max(0.8);
                for ([lx, ly, lz], mat) in &mut upper_voxels {
                    if *ly == target_ly {
                        let d = ((*lx as f32 - cx).powi(2) + (*lz as f32 - cz).powi(2)).sqrt();
                        if d <= inner_r {
                            *mat = mirugeng_voxel::material::WOOD;
                        }
                    }
                }
            }
        }
    }

    // Kök kütüğünü görsel olarak zenginleştir:
    // 1) Kesik üst yüzeyde (ly == stump_cells - 1) dış halka kabuk, iç göbek taze kesilmiş açık odun.
    // 2) Tabanda (ly = 0..4) yere organik yayılan 5 kök kolu (buttress roots) + dipte hafif yosun.
    let mut stump_voxels: Vec<([u16; 3], u8)> = Vec::new();
    if sn > 0.0 && stump_cells >= 3 {
        let cx = sx / sn;
        let cz = sz / sn;
        let mut max_r = 1.5f32;
        for &(lx, ly, lz) in stump_map.keys() {
            if ly == 0 {
                let d = ((lx as f32 - cx).powi(2) + (lz as f32 - cz).powi(2)).sqrt();
                max_r = max_r.max(d);
            }
        }
        // Kesim üst yüzeyinde açık taze iç odun (heartwood) ve koyu kabuk halkası
        let top_y = (stump_cells - 1) as i32;
        let keys_top: Vec<(i32, i32, i32)> = stump_map
            .keys()
            .copied()
            .filter(|&(_, ly, _)| ly == top_y)
            .collect();
        for (lx, ly, lz) in keys_top {
            let d = ((lx as f32 - cx).powi(2) + (lz as f32 - cz).powi(2)).sqrt();
            if d <= (max_r * 0.72).max(1.0) {
                stump_map.insert((lx, ly, lz), mirugeng_voxel::material::WOOD);
            }
        }
        // 5 asimetrik organik kök çıkıntısı (gövdeden dışarı alçalarak toprağa tutunur)
        let root_count = 5usize;
        let base_ang = yaw + (variant_idx as f32) * 0.73;
        let max_root_h = (stump_cells as i32 - 2).clamp(2, 5);
        for ri in 0..root_count {
            let ang = base_ang
                + (ri as f32) * (std::f32::consts::TAU / root_count as f32)
                + ((ri * 17 + variant_idx * 7) % 5) as f32 * 0.07;
            let dx = ang.cos();
            let dz = ang.sin();
            let px = -dz;
            let pz = dx;
            let root_len = (max_r + 3.4 + ((ri + variant_idx) % 3) as f32 * 0.85).min(9.0);
            let steps = (root_len * 2.0).ceil() as i32;
            for st in 0..=steps {
                let t = st as f32 / steps.max(1) as f32;
                let dist = max_r * 0.55 + t * (root_len - max_r * 0.55);
                // Hafif S-kıvrımı ile doğal kök hattı
                let bend = (t * std::f32::consts::PI).sin()
                    * if ri % 2 == 0 { 0.75 } else { -0.75 };
                let rx = cx + dx * dist + px * bend;
                let rz = cz + dz * dist + pz * bend;
                let h_here = (((1.0 - t).powf(1.45) * max_root_h as f32).round() as i32).max(1);
                let half_w = if t < 0.45 { 1 } else { 0 };
                for ly in 0..h_here {
                    for ow in -half_w..=half_w {
                        let vx = (rx + px * ow as f32 * 0.65).round() as i32;
                        let vz = (rz + pz * ow as f32 * 0.65).round() as i32;
                        if vx >= 0 && vz >= 0 {
                            let is_moss = ly == 0
                                && t > 0.55
                                && ((vx.wrapping_mul(31) ^ vz.wrapping_mul(17)) & 3) == 0;
                            let m = if is_moss {
                                mirugeng_voxel::material::MOSS_TURF
                            } else {
                                wood_mat
                            };
                            stump_map.entry((vx, ly, vz)).or_insert(m);
                        }
                    }
                }
            }
        }
        stump_voxels.reserve(stump_map.len());
        for ((lx, ly, lz), mat) in stump_map {
            if lx >= 0 && ly >= 0 && lz >= 0 {
                stump_voxels.push(([lx as u16, ly as u16, lz as u16], mat));
            }
        }
    }
    let origin_guess = world_pos
        + Vec3::new(
            -(r_cells as f32) * step_m,
            (y_min_c as f32) * step_m,
            -(r_cells as f32) * step_m,
        );
    let upper = crate::flora_physics::build_cluster_from_voxels(
        origin_guess,
        upper_voxels,
        wood_mat,
    )?;
    let stump = if stump_voxels.is_empty() {
        None
    } else {
        crate::flora_physics::build_cluster_from_voxels(origin_guess, stump_voxels, wood_mat)
    };
    Some((stump, upper))
}

fn tree_vox_map_to_cluster(
    world_pos: Vec3,
    vox_map: std::collections::HashMap<(i32, i32, i32), u8>,
    r_cells: i32,
    y_min_c: i32,
    wood_mat: u8,
) -> Option<mirugeng_voxel::editable_world::DetachedCluster> {
    let step_m = mirugeng_voxel::MICRO_VOXEL_M;
    let mut voxels: Vec<([u16; 3], u8)> = Vec::with_capacity(vox_map.len());
    for ((ix, iy, iz), mat) in vox_map {
        let lx = (ix + r_cells).max(0) as u16;
        let ly = (iy - y_min_c).max(0) as u16;
        let lz = (iz + r_cells).max(0) as u16;
        voxels.push(([lx, ly, lz], mat));
    }
    let origin_guess = world_pos
        + Vec3::new(
            -(r_cells as f32) * step_m,
            (y_min_c as f32) * step_m,
            -(r_cells as f32) * step_m,
        );
    crate::flora_physics::build_cluster_from_voxels(origin_guess, voxels, wood_mat)
}

fn build_tree_voxel_map(
    variant_idx: usize,
    scale: f32,
    yaw: f32,
    include_crown: bool,
) -> Option<(std::collections::HashMap<(i32, i32, i32), u8>, i32, i32, u8)> {
    let skel = grow_space_colonization_tree(variant_idx);
    let sc = scale.clamp(0.5, 1.8);
    let step_m = mirugeng_voxel::MICRO_VOXEL_M; // 0.0625 m (statik LOD0 ile birebir aynı!)
    let r_cells = ((skel.max_r * sc) / step_m).ceil() as i32 + 2;
    let y_min_c = 0i32; // yer altına gömülü kök parçaları yok; taban doğrudan zemin hizasında
    let y_max_c = ((skel.max_y * sc) / step_m).ceil() as i32 + 2;

    let (wood_mat, branch_mat, leaf_a, leaf_b) = match skel.archetype {
        TreeArchetype::Oak => (
            mirugeng_voxel::material::WOOD,
            mirugeng_voxel::material::TREE_OAK_BRANCH,
            mirugeng_voxel::material::TREE_OAK_LEAF_A,
            mirugeng_voxel::material::TREE_OAK_LEAF_B,
        ),
        TreeArchetype::Pine => (
            mirugeng_voxel::material::PINE_WOOD,
            mirugeng_voxel::material::TREE_PINE_BRANCH,
            mirugeng_voxel::material::TREE_PINE_LEAF_A,
            mirugeng_voxel::material::TREE_PINE_LEAF_B,
        ),
        TreeArchetype::Birch => (
            mirugeng_voxel::material::BIRCH_WOOD,
            mirugeng_voxel::material::TREE_BIRCH_BRANCH,
            mirugeng_voxel::material::TREE_BIRCH_LEAF_A,
            mirugeng_voxel::material::TREE_BIRCH_LEAF_B,
        ),
        TreeArchetype::Willow => (
            mirugeng_voxel::material::TREE_WILLOW_WOOD,
            mirugeng_voxel::material::TREE_WILLOW_BRANCH,
            mirugeng_voxel::material::TREE_WILLOW_LEAF_A,
            mirugeng_voxel::material::TREE_WILLOW_LEAF_B,
        ),
        TreeArchetype::Bamboo => (
            mirugeng_voxel::material::WOOD,
            mirugeng_voxel::material::TREE_OAK_BRANCH,
            mirugeng_voxel::material::TREE_OAK_LEAF_A,
            mirugeng_voxel::material::TREE_OAK_LEAF_B,
        ),
    };
    let (sy, cy) = yaw.sin_cos();
    let rot_inv = |p: Vec3| -> Vec3 {
        Vec3::new(p.x * cy + p.z * sy, p.y, -p.x * sy + p.z * cy) / sc
    };
    let rot_fwd = |p: Vec3| -> Vec3 {
        Vec3::new(p.x * cy - p.z * sy, p.y, p.x * sy + p.z * cy) * sc
    };

    let mut vox_map: std::collections::HashMap<(i32, i32, i32), u8> =
        std::collections::HashMap::with_capacity(28_000);

    // 1. Gövde ve ana dallar (tam dolu 6.25 cm kapsül taraması)
    for (ni, nd) in skel.nodes.iter().enumerate() {
        let Some(p_idx) = nd.parent else {
            continue;
        };
        let is_trunk_node = ni < skel.trunk_node_count;
        if !include_crown && !is_trunk_node {
            continue;
        }
        let node_mat = if is_trunk_node { wood_mat } else { branch_mat };
        let a = rot_fwd(skel.nodes[p_idx].pos);
        let b = rot_fwd(nd.pos);
        let min_r = (step_m * 0.80).max(0.045);
        let ra = (skel.nodes[p_idx].radius * sc).max(min_r);
        let rb = (nd.radius * sc).max(min_r);
        let r_max = ra.max(rb) + step_m * 0.8;
        let min_p = a.min(b) - Vec3::splat(r_max);
        let max_p = a.max(b) + Vec3::splat(r_max);
        let x0 = (min_p.x / step_m).floor() as i32;
        let x1 = (max_p.x / step_m).ceil() as i32;
        let y0 = ((min_p.y / step_m).floor() as i32).max(y_min_c);
        let y1 = ((max_p.y / step_m).ceil() as i32).min(y_max_c);
        let z0 = (min_p.z / step_m).floor() as i32;
        let z1 = (max_p.z / step_m).ceil() as i32;
        let ab = b - a;
        let ab_len2 = ab.length_squared().max(1e-6);
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                for ix in x0..=x1 {
                    if ix.abs() > r_cells || iz.abs() > r_cells {
                        continue;
                    }
                    let p = Vec3::new(ix as f32 + 0.5, iy as f32 + 0.5, iz as f32 + 0.5) * step_m;
                    let t = ((p - a).dot(ab) / ab_len2).clamp(0.0, 1.0);
                    let r = ra + (rb - ra) * t;
                    let q = a + ab * t;
                    if (p - q).length_squared() <= r * r {
                        // Öncelik sırası: gövde (wood) > dal (branch) > yaprak.
                        // Dallar gövdeyle kesiştiği hücrelerde gövde malzemesini EZMEZ; aksi halde
                        // taç dökülünce gövde halka halka oyulur ve ağaç kopuk parçalara ayrılır.
                        vox_map.entry((ix, iy, iz)).or_insert(node_mat);
                    }
                }
            }
        }
    }

    // 2. Yaprak kümeleri (6.25 cm tam çözünürlük, basamaklı organik kırılım — top elipsoit yerine doğal taç!)
    if include_crown {
    for (ci, cl) in skel.clusters.iter().enumerate() {
        let c_loc = rot_fwd(cl.center);
        let r_m = cl.rad * sc * 1.18;
        let min_p = c_loc - r_m;
        let max_p = c_loc + r_m;
        let x0 = (min_p.x / step_m).floor() as i32;
        let x1 = (max_p.x / step_m).ceil() as i32;
        let y0 = ((min_p.y / step_m).floor() as i32).max(y_min_c);
        let y1 = ((max_p.y / step_m).ceil() as i32).min(y_max_c);
        let z0 = (min_p.z / step_m).floor() as i32;
        let z1 = (max_p.z / step_m).ceil() as i32;
        let inv_r = Vec3::new(
            1.0 / cl.rad.x.max(0.2),
            1.0 / cl.rad.y.max(0.2),
            1.0 / cl.rad.z.max(0.2),
        );
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                for ix in x0..=x1 {
                    if ix.abs() > r_cells || iz.abs() > r_cells {
                        continue;
                    }
                    let p_world_rel = Vec3::new(ix as f32 + 0.5, iy as f32 + 0.5, iz as f32 + 0.5) * step_m;
                    let p_unrot = rot_inv(p_world_rel);
                    let dvec = (p_unrot - cl.center) * inv_r;
                    let dy_s = dvec.y.abs();
                    let d2 = dvec.x * dvec.x + dvec.z * dvec.z + dy_s * dy_s * dy_s;
                    if d2 > 1.32 {
                        continue;
                    }
                    let qx = (p_unrot.x * 5.333).floor() * 0.1875;
                    let qy = (p_unrot.y * 5.333).floor() * 0.1875;
                    let qz = (p_unrot.z * 5.333).floor() * 0.1875;
                    let ph = ci as f32 * 1.73;
                    let w1 = (qx * 2.3 + qy * 1.6 + ph).sin()
                        * (qz * 2.3 - qy * 1.5 - ph).cos();
                    let organic = w1 * 0.28;
                    let underside_carve = if dvec.y < -0.25 { 0.16 } else { 0.0 };
                    if d2 <= 0.88 + organic - underside_carve {
                        let mat = if cl.alt_tone { leaf_b } else { leaf_a };
                        vox_map.entry((ix, iy, iz)).or_insert(mat);
                    }
                }
            }
        }
    }
    }

    Some((vox_map, r_cells, y_min_c, wood_mat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tree_stump_split_separates_bottom_layers() {
        let full = voxelize_tree_trunk_cluster(0, Vec3::ZERO, 1.0, 0.0)
            .expect("tam govde voxellenmeli");
        let (stump, upper) = voxelize_tree_trunk_with_stump(0, Vec3::ZERO, 1.0, 0.0, 8)
            .expect("govde + kutuk ayrilmali");
        let stump = stump.expect("kok kutugu olmali");
        assert!(
            stump.voxels.len() > 20 && upper.voxels.len() > 200,
            "kutuk ve ust govde dolu olmali: stump={} upper={}",
            stump.voxels.len(),
            upper.voxels.len()
        );
        assert!(
            upper.voxels.len() <= full.voxels.len(),
            "ince ucu budanan ust govde tam govdeden fazla voxel icermemeli"
        );
        assert!(
            upper.size_m[1] >= 4.0,
            "ust govde tomruk boyu korunmali: {}",
            upper.size_m[1]
        );
        assert!(
            stump.size_m[0] > 0.5 && stump.size_m[2] > 0.5,
            "kutuk taban kokleriyle yatayda yayilmali: {:?}",
            stump.size_m
        );
        assert!(
            (stump.size_m[1] - 0.5).abs() < 1e-3,
            "kutuk yuksekligi 8 voksel = 0.5 m olmali: {}",
            stump.size_m[1]
        );
        assert!(
            upper.origin[1] >= 0.5 - 1e-3,
            "ust govde kutuk seviyesinden baslamali: {}",
            upper.origin[1]
        );
    }

    #[test]
    fn test_bake_space_colonization_atlas_all_30_slots_valid() {
        let atlas = bake_space_colonization_atlas();
        assert!(!atlas.vertices.is_empty());
        assert!(!atlas.indices.is_empty());
        for slot in 0..TREE_ATLAS_SLOTS {
            let r = atlas.ranges[slot];
            assert!(r.index_count > 30, "slot {slot} bos veya cok kucuk: {}", r.index_count);
            assert!((r.index_offset as usize + r.index_count as usize) <= atlas.indices.len());
        }
    }

    #[test]
    fn test_voxelized_tree_trunk_only_cluster_has_no_crown_voxels() {
        for variant in 0..SPACE_TREE_VARIANTS {
            let cl = voxelize_tree_trunk_cluster(variant, Vec3::ZERO, 1.0, 0.0)
                .expect("govde voxellenmeli");
            assert!(!cl.voxels.is_empty());
            assert!(
                cl.voxels.iter().all(|&(_, m)| {
                    !mirugeng_voxel::material::is_leaves(m)
                        && !mirugeng_voxel::material::is_tree_sheddable(m)
                }),
                "Devrilen govde kumesinde yaprak/dal olmamali (varyant={variant})"
            );
        }
    }

    #[test]
    fn test_voxelized_tree_trunk_is_single_connected_piece_after_crown_shed() {
        use std::collections::HashSet;
        fn count_components(voxels: &[([u16; 3], u8)]) -> usize {
            let mut remaining: HashSet<(u16, u16, u16)> =
                voxels.iter().map(|&(c, _)| (c[0], c[1], c[2])).collect();
            let mut comps = 0usize;
            while let Some(&start) = remaining.iter().next() {
                comps += 1;
                remaining.remove(&start);
                let mut stack = vec![start];
                while let Some((x, y, z)) = stack.pop() {
                    let neighbors = [
                        (x.wrapping_add(1), y, z),
                        (x.wrapping_sub(1), y, z),
                        (x, y.wrapping_add(1), z),
                        (x, y.wrapping_sub(1), z),
                        (x, y, z.wrapping_add(1)),
                        (x, y, z.wrapping_sub(1)),
                    ];
                    for nb in neighbors {
                        if remaining.remove(&nb) {
                            stack.push(nb);
                        }
                    }
                }
            }
            comps
        }

        let cases: Vec<(usize, f32)> = (0..SPACE_TREE_VARIANTS)
            .map(|v| (v, 1.0f32))
            .chain([(0usize, 0.55f32), (4, 0.55), (8, 0.55), (0, 1.35), (4, 1.35), (8, 1.35)])
            .collect();
        for (variant, scale) in cases {
            let cl = voxelize_tree_cluster(variant, Vec3::ZERO, scale, 0.0)
                .expect("agac voxelize edilmeli");
            let trunk: Vec<([u16; 3], u8)> = cl
                .voxels
                .iter()
                .copied()
                .filter(|&(_, m)| {
                    !mirugeng_voxel::material::is_leaves(m)
                        && !mirugeng_voxel::material::is_tree_sheddable(m)
                })
                .collect();
            assert!(!trunk.is_empty(), "govde voxeli olmali: varyant={variant} olcek={scale}");
            let comps = count_components(&trunk);
            assert_eq!(
                comps, 1,
                "Tac dokuldugunde agac govdesi tek bagli parca kalmali (varyant={variant}, olcek={scale}, parca={comps})"
            );
            let min_y = trunk.iter().map(|&(p, _)| p[1]).min().unwrap();
            let max_y = trunk.iter().map(|&(p, _)| p[1]).max().unwrap();
            let unique_y: HashSet<u16> = trunk.iter().map(|&(p, _)| p[1]).collect();
            assert_eq!(
                unique_y.len() as u16,
                max_y - min_y + 1,
                "Govde y katmanlari kesintisiz olmali (varyant={variant}, olcek={scale})"
            );
        }
    }

    #[test]
    fn test_tree_archetypes_have_distinct_silhouettes() {
        let oak = grow_space_colonization_tree(0);
        let pine = grow_space_colonization_tree(3);
        let birch = grow_space_colonization_tree(6);
        let willow = grow_space_colonization_tree(8);
        let snag = grow_space_colonization_tree(7);

        assert!(snag.clusters.is_empty(), "kuru agacta yaprak kumesi olmamali");
        assert!(
            willow.clusters.iter().any(|c| c.hang_len > 1.0),
            "sogut agacinda sarkan yaprak perdesi olmali"
        );
        assert!(
            oak.max_r > pine.max_r,
            "mese taci ladinden daha genis olmali: oak={} pine={}",
            oak.max_r,
            pine.max_r
        );
        assert!(
            birch.clusters.len() < pine.clusters.len(),
            "hus taci ladinden daha havali/seyrek kumeli olmali: birch={} pine={}",
            birch.clusters.len(),
            pine.clusters.len()
        );
    }

}
