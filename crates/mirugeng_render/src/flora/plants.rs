use super::{
    add_voxel_box, finish_species, push_tri, FloraMeshRange, FloraVertex, VoxelPropGrid,
    SPECIES_BOULDER, SPECIES_BUSH, SPECIES_CACTUS, SPECIES_CORAL, SPECIES_DISTANT_PINE,
    SPECIES_DISTANT_TREE, SPECIES_FLOWER, SPECIES_GRASS, SPECIES_JUNGLE, SPECIES_KELP, SPECIES_OAK,
    SPECIES_PINE,
};

pub(super) fn append_plants_and_trees(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
) {
    // 0: TİP 1 — PROSEDÜREL GÜR ALP ÇAYIR OTU ÖBEKLERİ (birebir 6.25 cm voksel gridi, yelpaze yapraklı demetler)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let col_root = [0.10, 0.20, 0.09];
        let col_mid = [0.18, 0.33, 0.14];
        let col_tip = [0.27, 0.44, 0.18];
        let col_dry_beige = [0.44, 0.47, 0.24];
        let col_clover = [0.14, 0.28, 0.12];

        let mut st = 0x5EED_6AA5_0001u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };

        // 8 geniş köklü, çok yapraklı, dışa yayılan yelpaze çimen demeti (çubuk yerine dolgun doğal form!)
        let tuft_centers: [(i32, i32); 8] = [
            (0, 0),
            (-11, -7),
            (10, -9),
            (-13, 9),
            (12, 8),
            (-2, -14),
            (3, 14),
            (-16, 0),
        ];
        const DIRS8: [(i32, i32); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];

        for (ti, &(bx0, bz0)) in tuft_centers.iter().enumerate() {
            let cx0 = (bx0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);
            let cz0 = (bz0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);

            // Geniş taban rozeti (demeti zemine organik biçimde bağlar, kopuk çubuk görüntüsünü yok eder)
            g.set(cx0, 0, cz0, col_root, 1.0, 0.0);
            for &(rx, rz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(cx0 + rx, 0, cz0 + rz, col_root, 1.0, 0.02);
            }
            if ti % 2 == 0 {
                g.set(cx0 + 1, 0, cz0 + 1, col_clover, 1.0, 0.02);
                g.set(cx0 - 1, 0, cz0 - 1, col_clover, 1.0, 0.02);
            }

            // Her demetten dışa kavisle açılan 5-6 kademeli yaprak bıçağı
            let blade_count = 5 + (next_u() % 2) as usize;
            let base_dir = (next_u() % 8) as usize;
            for bi in 0..blade_count {
                let d_idx = (base_dir + (bi * 8) / blade_count) % 8;
                let (dx, dz) = DIRS8[d_idx];
                let h_vox = 4 + (next_u() % 6) as i32; // 25..56.25 cm
                let is_dry_tip = (ti + bi) % 4 == 0;
                let mut cx = cx0 + dx;
                let mut cz = cz0 + dz;

                // Yaprak kökü kalın (2 küplük etli taban)
                if h_vox >= 6 {
                    g.set(cx0, 1, cz0, col_root, 1.0, 0.08);
                }
                for iy in 0..h_vox {
                    let t = (iy as f32 + 0.5) / h_vox as f32;
                    let w = (t * t).clamp(0.0, 1.0);
                    let (col, tint_mask) = if iy == 0 {
                        (col_root, 1.0)
                    } else if iy + 1 == h_vox && is_dry_tip {
                        (col_dry_beige, 0.18)
                    } else if iy + 2 >= h_vox {
                        (col_tip, 1.0)
                    } else {
                        (col_mid, 1.0)
                    };
                    g.set(cx, iy, cz, col, tint_mask, w);
                    // Orta yükseklikte yanlara kalınlık ve doğal eğim
                    if h_vox >= 6 && iy == h_vox / 2 {
                        cx += dx;
                        cz += dz;
                        g.set(cx, iy, cz, col_mid, 1.0, w);
                    }
                    // Üstte zarif dışa kıvrılan uç
                    if h_vox >= 5 && iy + 1 == h_vox {
                        cx += dx;
                        cz += dz;
                        g.set(cx, iy, cz, col, tint_mask, w);
                    }
                }
            }

            // Demet çevresinde alçak yonca/yavru çimen yastığı (boşlukları organik bir halı gibi doldurur)
            for _ci in 0..5 {
                let ox = (next_u() % 9) as i32 - 4;
                let oz = (next_u() % 9) as i32 - 4;
                let px = (cx0 + ox).clamp(-22, 22);
                let pz = (cz0 + oz).clamp(-22, 22);
                let ch = 1 + (next_u() % 2) as i32;
                g.set(px, 0, pz, col_clover, 1.0, 0.04);
                if ch >= 2 {
                    let (ldx, ldz) = DIRS8[(next_u() % 8) as usize];
                    g.set(px + ldx, 1, pz + ldz, col_mid, 1.0, 0.22);
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_GRASS, vs, is, idxs);
    }

    // 1: PROSEDÜREL BÜYÜK KIR ÇİÇEĞİ YATAĞI (birebir 6.25 cm voksel gridi, yaprak rozetli + eğimli saplı)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let leaf_lo = [0.12, 0.24, 0.11];
        let leaf_hi = [0.21, 0.38, 0.16];
        let leaf_dry = [0.35, 0.42, 0.21];
        let petal_col = [0.98, 0.97, 0.94];
        let center_col = [0.96, 0.78, 0.18];

        let mut st = 0xF10E_5EED_0001u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };

        // 8 geniş köklü 2 yapraklı kompakt çimen öbeği (tint_mask = 0.0 -> çiçek rengine ASLA boyanmaz!)
        for gi in 0..8 {
            let gx = (next_u() % 31) as i32 - 15;
            let gz = (next_u() % 31) as i32 - 15;
            g.set(gx, 0, gz, leaf_lo, 0.0, 0.02);
            for b in 0..2 {
                let (lx, lz) = match (gi + b * 2) % 4 {
                    0 => (1, 0),
                    1 => (-1, 0),
                    2 => (0, 1),
                    _ => (0, -1),
                };
                let gh = 2 + (next_u() % 4) as i32; // 12.5..31.25 cm
                let mut cx = gx + lx;
                let mut cz = gz + lz;
                for iy in 0..gh {
                    let (col, tint_mask) = if iy == 0 {
                        (leaf_lo, 0.0)
                    } else if iy + 1 == gh && gi % 3 == 0 {
                        (leaf_dry, 0.0)
                    } else {
                        (leaf_hi, 0.0)
                    };
                    let t = (iy + 1) as f32 / gh as f32;
                    if iy == gh / 2 && gh >= 4 {
                        cx += lx;
                        cz += lz;
                    }
                    g.set(cx, iy, cz, col, tint_mask, t * 0.56);
                }
            }
        }

        // Minimum mesafeli prosedürel 7 kır çiçeği (papatya/karahindiba/gelincik)
        let mut placed: Vec<(i32, i32)> = Vec::with_capacity(7);
        for _attempt in 0..120 {
            if placed.len() >= 7 {
                break;
            }
            let ox = (next_u() % 31) as i32 - 15;
            let oz = (next_u() % 31) as i32 - 15;
            if placed.iter().any(|&(px, pz)| (px - ox) * (px - ox) + (pz - oz) * (pz - oz) < 64) {
                continue;
            }
            let fi = placed.len();
            placed.push((ox, oz));
            let h_vox = 5 + (next_u() % 4) as i32; // 5..8 * 6.25 cm = 31.25..50 cm boy
            let (ldx, ldz) = match fi % 4 {
                0 => (1, 0),
                1 => (0, 1),
                2 => (-1, 0),
                _ => (0, -1),
            };
            for iy in 0..h_vox {
                let t = iy as f32 / h_vox as f32;
                let lean = if iy >= h_vox - 2 && fi % 2 == 0 { 1 } else { 0 };
                g.set(ox + ldx * lean, iy, oz + ldz * lean, leaf_hi, 0.0, t * 0.62);
            }
            // Geniş 6.25 cm taban yaprak rozeti (çiçek düz çubuk gibi durmaz!)
            for &(rx, rz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(ox + rx, 0, oz + rz, leaf_lo, 0.0, 0.04);
                g.set(ox + rx * 2, 0, oz + rz * 2, leaf_hi, 0.0, 0.08);
            }
            g.set(ox + ldx, 1, oz + ldz, leaf_hi, 0.0, 0.14);
            g.set(ox - ldx, 2, oz - ldz, leaf_hi, 0.0, 0.22);

            let top_lean = if fi % 2 == 0 { 1 } else { 0 };
            let hx = ox + ldx * top_lean;
            let hz = oz + ldz * top_lean;

            // Temiz 6.25 cm çiçek başı (`tint_mask = 2.0` -> saf canlı renk)
            g.set(hx, h_vox, hz, center_col, 0.0, 0.76);
            for &(px, pz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(hx + px, h_vox, hz + pz, petal_col, 2.0, 0.78);
            }
            if fi % 3 == 0 {
                // Daha dolgun 8 yapraklı papatya başı
                for &(px, pz) in &[(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    g.set(hx + px, h_vox, hz + pz, petal_col, 2.0, 0.79);
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_FLOWER, vs, is, idxs);
    }

    // 2: PROSEDÜREL GÜR ALP ORMAN EĞRELTİSİ (`SPECIES_BUSH`: birebir 6.25 cm voksel gridi, ~2.2 m yayılım)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let fern_core = [0.11, 0.22, 0.12];
        let fern_mid = [0.17, 0.32, 0.16];
        let fern_tip = [0.26, 0.42, 0.20];
        let fern_dry = [0.38, 0.43, 0.23];

        let mut st = 0xFE41_5EED_0002u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };

        g.set(0, 0, 0, fern_core, 1.0, 0.0);
        g.set(0, 1, 0, fern_core, 1.0, 0.08);
        g.set(0, 2, 0, fern_mid, 1.0, 0.14);

        let frond_count = 7 + (next_u() % 2) as usize;
        for frond_i in 0..frond_count {
            let base_ang = (frond_i as f32) * std::f32::consts::TAU / (frond_count as f32);
            let jitter = ((next_u() % 100) as f32 / 100.0 - 0.5) * 0.28;
            let ang = base_ang + jitter;
            let segs = 10 + (next_u() % 3) as i32;
            let max_h_v = 5.4 + (next_u() % 22) as f32 * 0.1;
            let ca = ang.cos();
            let sa = ang.sin();
            let px = -sa;
            let pz = ca;
            let mut prev: Option<(i32, i32, i32)> = Some((0, 1, 0));
            for s in 0..segs {
                let t = (s as f32 + 0.5) / segs as f32;
                let r = 1.0 + s as f32 * 1.25;
                let arch = (4.0 * t * (1.0 - t * 0.64)).clamp(0.22, 1.0);
                let ix = (ca * r).round() as i32;
                let iy = (arch * max_h_v).round() as i32;
                let iz = (sa * r).round() as i32;
                let (col, tint_mask) = if s < 2 {
                    (fern_core, 1.0)
                } else if s + 2 < segs {
                    (fern_mid, 1.0)
                } else if s + 1 == segs && frond_i % 2 == 0 {
                    (fern_dry, 0.20)
                } else {
                    (fern_tip, 0.85)
                };
                if let Some((bx, by, bz)) = prev {
                    if (ix - bx).abs() + (iy - by).abs() + (iz - bz).abs() > 1 {
                        g.set(ix, by, iz, col, tint_mask, t * 0.75);
                    }
                }
                g.set(ix, iy, iz, col, tint_mask, t * 0.80);
                prev = Some((ix, iy, iz));
                if s >= 2 && s + 1 < segs {
                    let spread = if s >= 4 && s + 3 < segs { 1.6 } else { 1.15 };
                    for &side in &[-1.0f32, 1.0f32] {
                        let wx = (ca * r + px * side * spread).round() as i32;
                        let wz = (sa * r + pz * side * spread).round() as i32;
                        g.set(wx, iy, wz, fern_tip, 0.85, t * 0.84);
                    }
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_BUSH, vs, is, idxs);
    }

    // 3: TİP 2 — PROSEDÜREL YÜKSEK BAŞAKLI ALP ÇAYIRI (`SPECIES_PINE`: birebir 6.25 cm, yelpaze demetler + başak uçlar)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let col_root = [0.10, 0.19, 0.09];
        let col_mid = [0.18, 0.31, 0.15];
        let col_tip = [0.28, 0.43, 0.19];
        let col_wheat = [0.60, 0.55, 0.26];
        let col_cinnamon = [0.46, 0.47, 0.22];

        let mut st = 0x5EED_6AA5_0002u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };
        const DIRS8: [(i32, i32); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let tuft_centers: [(i32, i32); 6] = [
            (0, 0),
            (-12, -8),
            (11, -10),
            (-10, 11),
            (12, 9),
            (0, 14),
        ];
        for (ti, &(bx0, bz0)) in tuft_centers.iter().enumerate() {
            let cx0 = (bx0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);
            let cz0 = (bz0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);
            g.set(cx0, 0, cz0, col_root, 1.0, 0.0);
            for &(rx, rz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(cx0 + rx, 0, cz0 + rz, col_root, 1.0, 0.02);
                g.set(cx0 + rx, 1, cz0 + rz, col_mid, 1.0, 0.08);
            }
            let base_dir = (next_u() % 8) as usize;
            for bi in 0..4usize {
                let (dx, dz) = DIRS8[(base_dir + bi * 2) % 8];
                let h_vox = 9 + (next_u() % 8) as i32; // 56.25..100 cm
                let has_seed_head = h_vox >= 11 && (ti + bi) % 3 != 1;
                let mut cx = cx0 + dx;
                let mut cz = cz0 + dz;
                for iy in 0..h_vox {
                    let t = (iy as f32 + 0.5) / h_vox as f32;
                    let is_head = has_seed_head && iy >= h_vox - 3;
                    let (col, tint_mask) = if is_head {
                        (if (ti + bi) % 2 == 0 { col_wheat } else { col_cinnamon }, 0.0)
                    } else if iy == 0 {
                        (col_root, 1.0)
                    } else if iy + 3 >= h_vox {
                        (col_tip, 1.0)
                    } else {
                        (col_mid, 1.0)
                    };
                    let w = (t * t).clamp(0.0, 1.0);
                    g.set(cx, iy, cz, col, tint_mask, w);
                    if iy == h_vox / 2 || iy == h_vox - 3 {
                        cx += dx;
                        cz += dz;
                        g.set(cx, iy, cz, col, tint_mask, w);
                    }
                    if is_head && iy == h_vox - 2 {
                        g.set(cx + dx, iy, cz + dz, col, tint_mask, w);
                    }
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_PINE, vs, is, idxs);
    }

    // 4: TAM 6.25 cm VOKSEL KÜP KIYI & GÖL SAZLIĞI (`SPECIES_OAK` slotu: VoxelPropGrid)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let stalk_lo = [0.18, 0.24, 0.13];
        let stalk_hi = [0.28, 0.33, 0.19];
        let stalk_dry = [0.58, 0.50, 0.34];
        let head_c = [0.38, 0.25, 0.16];

        for &(ang, h_v) in &[(0.4f32, 10i32), (1.7, 8), (3.0, 11), (4.2, 9), (5.5, 8)] {
            let ca = ang.cos();
            let sa = ang.sin();
            for iy in 0..h_v {
                let t = iy as f32 / h_v as f32;
                let r = 0.8 + t * t * 3.0;
                let (col, tint_mask) = if iy < 3 {
                    (stalk_lo, 1.0)
                } else if iy + 2 >= h_v {
                    (stalk_dry, 0.20)
                } else {
                    (stalk_hi, 1.0)
                };
                g.set(
                    (ca * r).round() as i32,
                    iy,
                    (sa * r).round() as i32,
                    col,
                    tint_mask,
                    t * t * 0.95,
                );
            }
        }
        for &(sx, sz, h_v) in &[(0i32, 0i32, 16i32), (2, -1, 13), (-2, 1, 14)] {
            for iy in 0..h_v {
                let t = iy as f32 / h_v as f32;
                let is_head = iy >= (h_v * 2) / 3 && iy < h_v - 1;
                g.set(sx, iy, sz, if is_head { head_c } else { stalk_hi }, if is_head { 0.0 } else { 1.0 }, t * 0.92);
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_OAK, vs, is, idxs);
    }

    // 5: GERÇEK 3B KÜPÇÜKLÜ KELEBEK (`SPECIES_JUNGLE` slotu, ao < 0 -> kanat çırpma & uçuş animasyonu)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let body = [0.22, 0.18, 0.18];
        let wing = [0.98, 0.98, 0.98];
        // Kalın 3B gövde + baş küpü
        add_voxel_box(verts, idxs, base_v, 0.0, 0.0, 0.035, 0.10, 0.0, 0.065, 0.0, 0.0, -1.0, -1.0, body, 0.0);
        add_voxel_box(verts, idxs, base_v, 0.0, 0.12, 0.040, 0.040, 0.02, 0.085, 0.0, 0.0, -1.0, -1.0, body, 0.0);
        // Kalın kademeli 3B voksel kanatlar (her açıdan belirgin 3B küpler!)
        add_voxel_box(verts, idxs, base_v, 0.095, 0.03, 0.060, 0.075, 0.025, 0.080, 0.7, 0.7, -1.0, -1.0, wing, 1.0);
        add_voxel_box(verts, idxs, base_v, -0.095, 0.03, 0.060, 0.075, 0.025, 0.080, 0.7, 0.7, -1.0, -1.0, wing, 1.0);
        add_voxel_box(verts, idxs, base_v, 0.18, 0.05, 0.050, 0.065, 0.055, 0.115, 1.0, 1.0, -1.0, -1.0, wing, 1.0);
        add_voxel_box(verts, idxs, base_v, -0.18, 0.05, 0.050, 0.065, 0.055, 0.115, 1.0, 1.0, -1.0, -1.0, wing, 1.0);
        add_voxel_box(verts, idxs, base_v, 0.085, -0.08, 0.045, 0.050, 0.020, 0.068, 0.65, 0.65, -1.0, -1.0, wing, 1.0);
        add_voxel_box(verts, idxs, base_v, -0.085, -0.08, 0.045, 0.050, 0.020, 0.068, 0.65, 0.65, -1.0, -1.0, wing, 1.0);
        finish_species(ranges, SPECIES_JUNGLE, vs, is, idxs);
    }

    // 6: GERÇEK 3B KÜPÇÜKLÜ YUSUFÇUK / BÖCEK (`SPECIES_CACTUS` slotu, ao < 0 -> uçuş & kanat çırpma)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let shell = [0.22, 0.75, 0.62];
        let wing = [0.85, 0.94, 1.00];
        // Kalın 3B gövde + kuyruk + baş
        add_voxel_box(verts, idxs, base_v, 0.0, 0.0, 0.032, 0.12, 0.0, 0.058, 0.0, 0.0, -1.0, -1.0, shell, 1.0);
        add_voxel_box(verts, idxs, base_v, 0.0, 0.14, 0.042, 0.042, 0.01, 0.072, 0.0, 0.0, -1.0, -1.0, shell, 1.0);
        // Kalın 3B kanatlar
        add_voxel_box(verts, idxs, base_v, 0.11, 0.03, 0.080, 0.030, 0.035, 0.080, 1.0, 1.0, -1.0, -1.0, wing, 0.0);
        add_voxel_box(verts, idxs, base_v, -0.11, 0.03, 0.080, 0.030, 0.035, 0.080, 1.0, 1.0, -1.0, -1.0, wing, 0.0);
        finish_species(ranges, SPECIES_CACTUS, vs, is, idxs);
    }

    // 7: TİP 3 — PROSEDÜREL GÜR ZEMİN OTU HALISI (`SPECIES_BOULDER`: birebir 6.25 cm, alçak dolgun yelpaze öbekler)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let col_root = [0.09, 0.17, 0.09];
        let col_mid = [0.15, 0.26, 0.13];
        let col_tip = [0.23, 0.35, 0.17];
        let col_dry_beige = [0.35, 0.39, 0.22];

        let mut st = 0x5EED_6AA5_0003u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };
        const DIRS8: [(i32, i32); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let tuft_centers: [(i32, i32); 10] = [
            (0, 0),
            (-8, -6),
            (8, -7),
            (-10, 7),
            (9, 8),
            (0, -13),
            (-14, 1),
            (14, 0),
            (-3, 13),
            (13, -12),
        ];
        for (ti, &(bx0, bz0)) in tuft_centers.iter().enumerate() {
            let cx0 = (bx0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);
            let cz0 = (bz0 + (next_u() % 5) as i32 - 2).clamp(-20, 20);
            g.set(cx0, 0, cz0, col_root, 1.0, 0.0);
            for &(rx, rz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(cx0 + rx, 0, cz0 + rz, col_root, 1.0, 0.02);
            }
            let base_dir = (next_u() % 8) as usize;
            for bi in 0..4usize {
                let (dx, dz) = DIRS8[(base_dir + bi * 2) % 8];
                let h_vox = 2 + (next_u() % 4) as i32; // 12.5..31.25 cm alçak gür öbek
                let mut cx = cx0 + dx;
                let mut cz = cz0 + dz;
                for iy in 0..h_vox {
                    let t = (iy as f32 + 0.5) / h_vox as f32;
                    let (col, tint_mask) = if iy == 0 {
                        (col_root, 1.0)
                    } else if iy + 1 == h_vox && (ti + bi) % 5 == 0 {
                        (col_dry_beige, 0.16)
                    } else if iy + 1 == h_vox {
                        (col_tip, 1.0)
                    } else {
                        (col_mid, 1.0)
                    };
                    g.set(cx, iy, cz, col, tint_mask, (t * t).clamp(0.0, 1.0));
                    if h_vox >= 4 && iy + 1 == h_vox {
                        cx += dx;
                        cz += dz;
                        g.set(cx, iy, cz, col, tint_mask, (t * t).clamp(0.0, 1.0));
                    }
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_BOULDER, vs, is, idxs);
    }

    // 11: SU ALTI YOSUN ŞERİDİ (`SPECIES_KELP`: birebir 6.25 cm voksel gridi)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let col_lo = [0.16, 0.36, 0.22];
        let col_hi = [0.26, 0.50, 0.32];
        let col_tip = [0.34, 0.58, 0.36];
        for iy in 0..22i32 {
            let t = iy as f32 / 22.0;
            let ox = ((iy as f32 * 0.42).sin() * 1.1).round() as i32;
            let oz = ((iy as f32 * 0.31).cos() * 0.9).round() as i32;
            let col = if iy < 6 {
                col_lo
            } else if iy < 17 {
                col_hi
            } else {
                col_tip
            };
            g.set(ox, iy, oz, col, 2.0, t * t);
            if iy >= 4 && iy <= 18 && iy % 4 == 0 {
                let side = if (iy / 4) % 2 == 0 { 1 } else { -1 };
                g.set(ox + side, iy, oz, col_hi, 2.0, t * t);
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_KELP, vs, is, idxs);
    }

    // 12: SU ALTI DALLANAN MERCAN KÜMESİ (`SPECIES_CORAL`: birebir 6.25 cm voksel gridi)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let base_col = [0.76, 0.44, 0.52];
        let mid_col = [0.88, 0.50, 0.50];
        let tip_col = [0.96, 0.60, 0.46];
        for z in -1..=1i32 {
            for x in -1..=1i32 {
                if x.abs() + z.abs() <= 1 {
                    g.set(x, 0, z, base_col, 2.0, 0.0);
                }
            }
        }
        g.set(0, 1, 0, base_col, 2.0, 0.0);
        for &(dx, dz, h) in &[(1i32, 1i32, 4i32), (-2, 0, 3), (0, -2, 5), (2, -1, 3)] {
            g.set(dx.signum(), 1, dz.signum(), mid_col, 2.0, 0.0);
            for iy in 2..=h {
                g.set(dx, iy, dz, if iy == h { tip_col } else { mid_col }, 2.0, 0.0);
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_CORAL, vs, is, idxs);
    }

    // 13 & 14: UZAK CHUNK AĞAÇ BİLLBOARD KARTLARI (Çapraz çift-yüzlü 4+4 üçgen, 70..820 m arası sıfır yük!)
    let mut add_crossed_billboard = |sp: usize, tag_base: f32, half_w: f32, h: f32| {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let col = [1.0f32, 1.0, 1.0];
        let mut push_double_quad = |p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3]| {
            // Ön yüz (u: 0->1, v: tag_base -> tag_base + 1)
            push_tri(verts, idxs, base_v, p0, p1, p2, 0.0, 1.0, 1.0, tag_base, tag_base, tag_base + 1.0, col, 1.0);
            push_tri(verts, idxs, base_v, p0, p2, p3, 0.0, 1.0, 0.0, tag_base, tag_base + 1.0, tag_base + 1.0, col, 1.0);
            // Arka yüz (cull_mode=BACK iken her açıdan görünür)
            push_tri(verts, idxs, base_v, p1, p0, p3, 1.0, 0.0, 0.0, tag_base, tag_base, tag_base + 1.0, col, 1.0);
            push_tri(verts, idxs, base_v, p1, p3, p2, 1.0, 0.0, 1.0, tag_base, tag_base + 1.0, tag_base + 1.0, col, 1.0);
        };
        push_double_quad([-half_w, 0.0, 0.0], [half_w, 0.0, 0.0], [half_w, h, 0.0], [-half_w, h, 0.0]);
        push_double_quad([0.0, 0.0, -half_w], [0.0, 0.0, half_w], [0.0, h, half_w], [0.0, h, -half_w]);
        finish_species(ranges, sp, vs, is, idxs);
    };
    add_crossed_billboard(SPECIES_DISTANT_TREE, 10.0, 0.45, 1.0);
    add_crossed_billboard(SPECIES_DISTANT_PINE, 12.0, 0.42, 1.0);

}

/// Ekili ekin büyüme evreleri (`81..=83`): birebir 6.25 cm (`0.0625 m`) voksel gridi.
/// `tint_mask = 1.0` kullanılan uç/yaprak parçaları `rot_color.yzw` ile lif/yaprak rengine boyanır.
pub(super) fn append_crop_species(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
) {
    use super::{SPECIES_CROP_STAGE0, SPECIES_CROP_STAGE1, SPECIES_CROP_STAGE2};
    const V: f32 = 0.0625;

    // Stage 0: İki kısa yeşil filiz sürgünü (12.5 - 18.75 cm)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let mut g = VoxelPropGrid::new();
        let stem = [0.22, 0.48, 0.18];
        let leaf = [0.34, 0.68, 0.24];
        g.set(-1, 0, 0, stem, 0.2, 0.0);
        g.set(-1, 1, 0, leaf, 0.5, 0.0);
        g.set(-2, 1, 0, leaf, 0.6, 0.0);
        g.set(1, 0, 1, stem, 0.2, 0.0);
        g.set(1, 1, 1, stem, 0.4, 0.0);
        g.set(1, 2, 1, leaf, 0.7, 0.0);
        g.set(2, 2, 1, leaf, 0.8, 0.0);
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_CROP_STAGE0, vs, is, idxs);
    }

    // Stage 1: Çok yapraklı büyüyen demet (25 - 31.25 cm)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let mut g = VoxelPropGrid::new();
        let stem = [0.20, 0.46, 0.16];
        let leaf = [0.32, 0.64, 0.22];
        let bud = [0.92, 0.92, 0.92];
        for iy in 0..4 {
            g.set(0, iy, 0, if iy < 2 { stem } else { leaf }, 0.3 + iy as f32 * 0.18, 0.0);
        }
        g.set(0, 4, 0, bud, 1.0, 1.0);
        for &(dx, dz, h) in &[(-1, 0, 3), (1, 0, 2), (0, -1, 3), (0, 1, 2), (-1, 1, 2)] {
            for iy in 0..h {
                g.set(dx, iy, dz, if iy == 0 { stem } else { leaf }, 0.25 + iy as f32 * 0.2, 0.0);
            }
        }
        g.set(-2, 2, 0, leaf, 0.75, 0.0);
        g.set(2, 1, 0, leaf, 0.65, 0.0);
        g.set(0, 2, -2, leaf, 0.75, 0.0);
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_CROP_STAGE1, vs, is, idxs);
    }

    // Stage 2: Olgun hasatlık ekin (43.75 - 50 cm, `tint_mask = 1.0` çiçek/lif başları)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let mut g = VoxelPropGrid::new();
        let root = [0.16, 0.36, 0.13];
        let stem = [0.22, 0.50, 0.18];
        let leaf = [0.34, 0.66, 0.24];
        let crown = [0.96, 0.96, 0.96];
        let core = [0.96, 0.84, 0.34];
        // Merkez ana sap + taç
        for iy in 0..6 {
            let c = if iy == 0 { root } else if iy < 4 { stem } else { leaf };
            g.set(0, iy, 0, c, 0.15 + iy as f32 * 0.14, 0.0);
        }
        for &(dx, dz) in &[(-1, 0), (1, 0), (0, -1), (0, 1)] {
            g.set(dx, 6, dz, crown, 1.0, 1.0);
            g.set(dx, 5, dz, crown, 0.9, 1.0);
        }
        g.set(0, 6, 0, core, 1.0, 0.0);
        g.set(0, 7, 0, crown, 1.0, 1.0);
        // İki yan sap + olgun başak/tomurcuk
        for &(sx, sz, h) in &[(-2, -1, 5), (2, 1, 4), (-1, 2, 4)] {
            for iy in 0..h {
                g.set(sx, iy, sz, if iy == 0 { root } else { stem }, 0.2 + iy as f32 * 0.16, 0.0);
            }
            g.set(sx, h, sz, crown, 0.95, 1.0);
        }
        // Taban yaprak yayılımı
        for &(dx, dz) in &[(-1, -1), (1, -1), (1, 1), (-1, 1), (-2, 0), (2, 0), (0, -2), (0, 2)] {
            g.set(dx, 1, dz, leaf, 0.45, 0.0);
            g.set(dx, 0, dz, root, 0.15, 0.0);
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_CROP_STAGE2, vs, is, idxs);
    }
}
