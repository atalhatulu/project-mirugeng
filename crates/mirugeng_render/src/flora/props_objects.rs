use super::{
    add_voxel_box, finish_species, push_tri, FloraMeshRange, FloraVertex, VoxelPropGrid,
    PROP_CACTUS_VARIANTS, PROP_LOG_VARIANTS, PROP_MUSHROOM_VARIANTS, PROP_ROCK_VARIANTS,
    SPECIES_CAMPFIRE, SPECIES_PROP_CACTUS_BASE, SPECIES_PROP_LOG_BASE, SPECIES_PROP_MUSHROOM_BASE,
    SPECIES_PROP_ROCK_BASE,
};

pub(super) fn append_props_and_objects(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
) {
    // 45..59: PROSEDÜREL HARİCİ DOĞA OBJELERİ (4 kaktüs, 4 kaya/taş, 4 mantar, 2 kütük/kök)
    // Her biri deterministik tohumdan farklı boyut, dal/kol ve blok silüetiyle üretilir;
    // arazi chunk geometrisini asla bölmez!
    let prop_rng = |s: u64| -> Box<dyn FnMut() -> f32> {
        let mut st = s ^ 0xA5A5_1234_5678_9ABC;
        Box::new(move || {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((st >> 40) as f32) / ((1u32 << 24) as f32)
        })
    };

    // 45..49: 0..1 = 2 Nadir 6.25 cm Yosunlu Kuzey Odak Noktası (Eski Taş Sunak/Harabe + Taş Sınır Anıtı), 2..3 = Çöl Kaktüsü
    for vi in 0..PROP_CACTUS_VARIANTS {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        if vi == 0 {
            // ODak Noktası 1: Yosunlu Eski Taş Sunak / Harabe Kemeri (gerçek 6.25 cm VoxelPropGrid, scale=1.0)
            const V: f32 = 0.0625;
            let mut g = VoxelPropGrid::new();
            let stone_dark = [0.22, 0.25, 0.27];
            let stone_mid = [0.32, 0.36, 0.38];
            let stone_hi = [0.42, 0.46, 0.48];
            let moss_dark = [0.11, 0.24, 0.17];
            let moss_mid = [0.16, 0.32, 0.22];
            // 2 basamaklı yosunlu taş kaide (36x24 küp = 2.25 m x 1.50 m)
            for iy in -2..4i32 {
                let shrink = if iy >= 2 { 4 } else { 0 };
                for iz in (-12 + shrink)..=(12 - shrink) {
                    for ix in (-18 + shrink)..=(18 - shrink) {
                        let h = (((ix * 73) ^ (iz * 199) ^ (iy * 31)) & 255) as f32 / 255.0;
                        // Kırık/aşınmış köşeler
                        if iy >= 2 && ix.abs() > 11 && iz.abs() > 6 && h > 0.65 {
                            continue;
                        }
                        let col = if iy == 3 && h > 0.52 {
                            if h > 0.76 { moss_mid } else { moss_dark }
                        } else if h > 0.65 {
                            stone_hi
                        } else if h < 0.28 {
                            stone_dark
                        } else {
                            stone_mid
                        };
                        g.set(ix, iy, iz, col, 0.35, 0.0);
                    }
                }
            }
            // İki aşınmış taş sütun (x = -10 ve x = +10, yükseklik 38 küp = 2.38 m)
            for &px in &[-10i32, 10i32] {
                let top_h = if px < 0 { 38 } else { 36 };
                for iy in 4..top_h {
                    let cap = if iy <= 7 || iy >= top_h - 3 { 1 } else { 0 };
                    for dz in (-2 - cap)..=(2 + cap) {
                        for dx in (-2 - cap)..=(2 + cap) {
                            let ix = px + dx;
                            let h = (((ix * 53) ^ (dz * 131) ^ (iy * 29)) & 255) as f32 / 255.0;
                            if dx.abs() == 2 + cap && dz.abs() == 2 + cap && h > 0.55 {
                                continue;
                            }
                            let mossy = (iy >= top_h - 6 && h > 0.45) || (iy <= 10 && h > 0.72);
                            let col = if mossy {
                                if h > 0.78 { moss_mid } else { moss_dark }
                            } else if h > 0.68 {
                                stone_hi
                            } else if h < 0.30 {
                                stone_dark
                            } else {
                                stone_mid
                            };
                            g.set(ix, iy, dz, col, 0.35, 0.0);
                        }
                    }
                }
            }
            // Kırık üst taş kiriş (lintel: sol sütundan sağa doğru uzanır, sağ ucu hafif kırık + yosunlu)
            for iy in 36..42i32 {
                for iz in -3..=3i32 {
                    for ix in -14..=12i32 {
                        let h = (((ix * 41) ^ (iz * 97) ^ (iy * 61)) & 255) as f32 / 255.0;
                        if ix > 7 && iy >= 39 && h > 0.35 {
                            continue;
                        }
                        let col = if iy == 41 && h > 0.32 {
                            if h > 0.68 { moss_mid } else { moss_dark }
                        } else if h > 0.62 {
                            stone_hi
                        } else if h < 0.28 {
                            stone_dark
                        } else {
                            stone_mid
                        };
                        g.set(ix, iy, iz, col, 0.35, 0.0);
                    }
                }
            }
            // Orta küçük sunak taşı
            for iy in 4..13i32 {
                for iz in -3..=3i32 {
                    for ix in -4..=4i32 {
                        let h = (((ix * 19) ^ (iz * 83) ^ (iy * 47)) & 255) as f32 / 255.0;
                        let col = if iy == 12 && h > 0.45 { moss_mid } else if h > 0.60 { stone_hi } else { stone_mid };
                        g.set(ix, iy, iz, col, 0.35, 0.0);
                    }
                }
            }
            g.emit(verts, idxs, base_v, V);
            finish_species(ranges, SPECIES_PROP_CACTUS_BASE + vi, vs, is, idxs);
            continue;
        }
        if vi == 1 {
            // Odak Noktası 2: Yosunlu Kuzey Taş Sınır Anıtı (Waymarker Stone Cairn — 6.25 cm VoxelPropGrid, 2.2 m)
            const V: f32 = 0.0625;
            let mut g = VoxelPropGrid::new();
            let stone_dark = [0.21, 0.24, 0.27];
            let stone_mid = [0.31, 0.35, 0.38];
            let stone_hi = [0.43, 0.47, 0.50];
            let moss_col = [0.14, 0.29, 0.20];
            // 5 katmanlı üst üste dizilmiş asimetrik granit taş blokları
            let tiers: &[(i32, i32, i32, i32, i32, i32)] = &[
                (-2, 7, 0, 0, 12, 10),
                (7, 15, 1, -1, 9, 8),
                (15, 22, -1, 1, 7, 6),
                (22, 29, 1, 0, 5, 5),
                (29, 35, 0, 0, 3, 3),
            ];
            for &(y0, y1, ox, oz, rx, rz) in tiers {
                for iy in y0..y1 {
                    for iz in (oz - rz)..=(oz + rz) {
                        for ix in (ox - rx)..=(ox + rx) {
                            let dx = (ix - ox) as f32 / (rx as f32 + 0.5);
                            let dz = (iz - oz) as f32 / (rz as f32 + 0.5);
                            let h = (((ix * 67) ^ (iz * 149) ^ (iy * 37)) & 255) as f32 / 255.0;
                            if dx * dx + dz * dz > 1.05 - h * 0.22 {
                                continue;
                            }
                            let col = if iy == y1 - 1 && h > 0.42 {
                                moss_col
                            } else if h > 0.68 {
                                stone_hi
                            } else if h < 0.28 {
                                stone_dark
                            } else {
                                stone_mid
                            };
                            g.set(ix, iy, iz, col, 0.35, 0.0);
                        }
                    }
                }
            }
            g.emit(verts, idxs, base_v, V);
            finish_species(ranges, SPECIES_PROP_CACTUS_BASE + vi, vs, is, idxs);
            continue;
        }
        if vi == 2 {
            // Meso 3: 6.25 cm Yaban Mersini / Böğürtlen Orman Çalısı (VoxelPropGrid, scale=1.0)
            const V: f32 = 0.0625;
            let mut g = VoxelPropGrid::new();
            let twig = [0.20, 0.16, 0.13];
            let leaf_dark = [0.10, 0.21, 0.12];
            let leaf_mid = [0.16, 0.29, 0.16];
            let leaf_hi = [0.22, 0.36, 0.20];
            let berry_blue = [0.16, 0.22, 0.46];
            let berry_red = [0.62, 0.16, 0.20];
            for iy in -1..=3i32 {
                for iz in -1..=1i32 {
                    for ix in -1..=1i32 {
                        if ix.abs() + iz.abs() <= 1 {
                            g.set(ix, iy, iz, twig, 0.0, 0.0);
                        }
                    }
                }
            }
            let puffs: &[(i32, i32, i32, i32, i32)] = &[
                (0, 5, 0, 6, 4),
                (-5, 4, 2, 5, 3),
                (5, 4, -2, 5, 3),
                (2, 3, 5, 4, 3),
                (-3, 3, -4, 4, 3),
            ];
            for &(cx, cy, cz, rx, ry) in puffs {
                for dy in -ry..=ry {
                    for dz in -rx..=rx {
                        for dx in -rx..=rx {
                            let d2 = (dx * dx + dz * dz) as f32 / (rx * rx) as f32
                                + (dy * dy) as f32 / (ry * ry) as f32;
                            let ix = cx + dx;
                            let iy = cy + dy;
                            let iz = cz + dz;
                            if iy < 0 {
                                continue;
                            }
                            let h = (((ix * 71) ^ (iy * 37) ^ (iz * 113)) & 255) as f32 / 255.0;
                            if d2 > 0.95 - h * 0.28 {
                                continue;
                            }
                            let is_berry = dy >= ry - 1 && h > 0.88;
                            let col = if is_berry {
                                if (ix + iz) & 1 == 0 { berry_blue } else { berry_red }
                            } else if dy >= 1 && h > 0.55 {
                                leaf_hi
                            } else if dy < 0 || h < 0.28 {
                                leaf_dark
                            } else {
                                leaf_mid
                            };
                            g.set(ix, iy, iz, col, if is_berry { 0.0 } else { 0.65 }, (iy as f32 / 10.0).clamp(0.0, 0.55));
                        }
                    }
                }
            }
            g.emit(verts, idxs, base_v, V);
            finish_species(ranges, SPECIES_PROP_CACTUS_BASE + vi, vs, is, idxs);
            continue;
        }
        if vi == 3 {
            // Mikro 5: Zemine Gömülü Küçük Çakıl / Granit Taş Öbeği (6.25 cm VoxelPropGrid, 1.5 m x 1.5 m)
            const V: f32 = 0.0625;
            let mut g = VoxelPropGrid::new();
            let st_dark = [0.24, 0.27, 0.29];
            let st_mid = [0.35, 0.38, 0.40];
            let st_hi = [0.46, 0.49, 0.51];
            let moss = [0.14, 0.27, 0.16];
            let pebbles: &[(i32, i32, i32, i32, i32)] = &[
                (-9, -6, 2, 2, 2),
                (-3, -8, 1, 2, 1),
                (6, -7, 2, 1, 2),
                (10, -1, 1, 1, 1),
                (2, 1, 3, 2, 2),
                (-6, 3, 2, 1, 2),
                (-10, 8, 1, 2, 1),
                (5, 7, 2, 2, 2),
                (-1, 9, 1, 1, 1),
            ];
            for &(px, pz, rx, rz, h_top) in pebbles {
                for iy in -1..h_top {
                    for dz in -rz..=rz {
                        for dx in -rx..=rx {
                            if dx.abs() == rx && dz.abs() == rz && iy >= 1 {
                                continue;
                            }
                            let ix = px + dx;
                            let iz = pz + dz;
                            let h = (((ix * 43) ^ (iz * 107) ^ (iy * 29)) & 255) as f32 / 255.0;
                            let col = if iy == h_top - 1 && h > 0.78 {
                                moss
                            } else if h > 0.64 {
                                st_hi
                            } else if h < 0.30 {
                                st_dark
                            } else {
                                st_mid
                            };
                            g.set(ix, iy, iz, col, 0.45, 0.0);
                        }
                    }
                }
            }
            g.emit(verts, idxs, base_v, V);
            finish_species(ranges, SPECIES_PROP_CACTUS_BASE + vi, vs, is, idxs);
            continue;
        }
        let mut rnd = prop_rng(0xCA00 + vi as u64 * 97);
        let stem_h = 1.65 + (vi as f32) * 0.42 + rnd() * 0.35;
        let stem_r = 0.17 + (vi % 2) as f32 * 0.03;
        let col_main = [0.24, 0.54, 0.21];
        let col_rib = [0.30, 0.62, 0.24];
        let col_dark = [0.18, 0.43, 0.16];
        // Ana gövde + üst kubbe
        add_voxel_box(
            verts, idxs, base_v, 0.0, 0.0, stem_r, stem_r, 0.0, stem_h, 0.0, 0.0,
            0.55, 0.96, col_main, 1.0,
        );
        add_voxel_box(
            verts,
            idxs,
            base_v,
            0.0,
            0.0,
            stem_r * 0.72,
            stem_r * 0.72,
            stem_h,
            stem_h + 0.16,
            0.0,
            0.0,
            0.90,
            1.0,
            col_rib,
            1.0,
        );
        // Kaburga çıkıntıları
        for &(rx, rz) in &[(stem_r * 0.92, 0.0), (-stem_r * 0.92, 0.0), (0.0, stem_r * 0.92), (0.0, -stem_r * 0.92)] {
            add_voxel_box(
                verts,
                idxs,
                base_v,
                rx,
                rz,
                0.045,
                0.045,
                0.08,
                stem_h - 0.10,
                0.0,
                0.0,
                0.62,
                0.92,
                col_dark,
                1.0,
            );
        }
        // Asimetrik 1..3 kol (her varyantta farklı sayı, yükseklik ve yön)
        let arm_count = match vi {
            0 => 2,
            1 => 1,
            2 => 3,
            _ => 2,
        };
        for ai in 0..arm_count {
            let ang = (ai as f32) * 2.15 + (vi as f32) * 0.85 + (rnd() - 0.5) * 0.4;
            let dx = ang.cos();
            let dz = ang.sin();
            let ay = stem_h * (0.34 + 0.18 * ai as f32 + rnd() * 0.12);
            let reach = 0.36 + rnd() * 0.18;
            let arm_r = stem_r * 0.72;
            let arm_rise = 0.48 + rnd() * 0.46;
            // Yatay dirsek
            add_voxel_box(
                verts,
                idxs,
                base_v,
                dx * reach * 0.55,
                dz * reach * 0.55,
                (dx.abs() * reach * 0.5).max(arm_r),
                (dz.abs() * reach * 0.5).max(arm_r),
                ay - arm_r * 0.8,
                ay + arm_r * 0.8,
                0.0,
                0.0,
                0.70,
                0.90,
                col_main,
                1.0,
            );
            // Dikey kol uzantısı
            add_voxel_box(
                verts,
                idxs,
                base_v,
                dx * reach,
                dz * reach,
                arm_r,
                arm_r,
                ay - arm_r * 0.6,
                ay + arm_rise,
                0.0,
                0.0,
                0.76,
                0.98,
                col_rib,
                1.0,
            );
        }
        // Bazı varyantların tepesinde çöl kaktüs çiçeği
        if vi % 2 == 1 {
            let bloom = if vi == 1 {
                [0.95, 0.42, 0.56]
            } else {
                [0.98, 0.82, 0.24]
            };
            add_voxel_box(
                verts,
                idxs,
                base_v,
                0.0,
                0.0,
                0.075,
                0.075,
                stem_h + 0.14,
                stem_h + 0.28,
                0.0,
                0.0,
                0.95,
                1.0,
                bloom,
                0.0,
            );
        }
        finish_species(ranges, SPECIES_PROP_CACTUS_BASE + vi, vs, is, idxs);
    }

    // 49..53: TAM 6.25 cm VOKSEL KÜP YOSUNLU ALP KAYALARI (VoxelPropGrid — açılı granit/arduvaz, katmanlı teras, üst yosun!)
    for vi in 0..PROP_ROCK_VARIANTS {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let mut rnd = prop_rng(0x80C4 + vi as u64 * 131);
        const V: f32 = 0.0625;
        let (rx_v, ry_v, rz_v, flat_top): (f32, f32, f32, bool) = match vi {
            0 => (9.6, 12.2, 8.6, false),
            1 => (8.8, 14.0, 8.0, false),
            2 => (10.8, 9.8, 9.2, true),
            _ => (8.2, 15.6, 7.6, false),
        };
        let gx_min = -(rx_v.ceil() as i32) - 2;
        let gx_max = (rx_v.ceil() as i32) + 2;
        let gz_min = -(rz_v.ceil() as i32) - 2;
        let gz_max = (rz_v.ceil() as i32) + 2;
        let gy_max = (ry_v.ceil() as i32) + 1;

        let p0 = rnd() * std::f32::consts::TAU;
        let p1 = rnd() * std::f32::consts::TAU;
        let p2 = rnd() * std::f32::consts::TAU;
        let mut g = VoxelPropGrid::new();
        for y in -2..=gy_max {
            for z in gz_min..=gz_max {
                for x in gx_min..=gx_max {
                    let xf = x as f32 / rx_v;
                    let yf = (y.max(0) as f32) / ry_v;
                    let zf = z as f32 / rz_v;
                    // Asimetrik açılı granit silueti (yukarı doğru daralan çok yüzlü kaya)
                    let taper = 1.0 + yf * 0.28;
                    let mut d = (xf * xf * taper + yf * yf * 1.08 + zf * zf * taper).sqrt();
                    let facet1 = ((x as f32 * 0.34 - z as f32 * 0.28 + p0).sin()).abs() * 0.16;
                    let strata = ((y as f32 * 0.62 + p2).sin()) * 0.085;
                    let shelf = if y % 4 == 0 { -0.055 } else { 0.0 };
                    let n1 = (x as f32 * 0.26 + p0).sin() * (z as f32 * 0.29 + p1).cos() * 0.14;
                    d += facet1 + strata + shelf + n1 - 0.08;
                    if flat_top && y as f32 > ry_v * 0.72 {
                        d += 0.38;
                    }
                    // İkinci omuz/çıkıntı kütlesi (asimetrik basamaklı görünüm)
                    let side_d = if vi <= 2 {
                        let sx = (x as f32 - rx_v * 0.56) / (rx_v * 0.58);
                        let sy = (y.max(0) as f32) / (ry_v * 0.58);
                        let sz = (z as f32 + rz_v * 0.30) / (rz_v * 0.56);
                        (sx * sx + sy * sy + sz * sz).sqrt() + strata * 0.9
                    } else {
                        9.0
                    };
                    if d <= 0.95 || side_d <= 0.90 {
                        let h_t = ((y + 2) as f32 / (gy_max + 3) as f32).clamp(0.0, 1.0);
                        let band = ((y as f32 * 0.52 + x as f32 * 0.11 + p2).sin()) * 0.06;
                        let jitter = ((((x * 37) ^ (y * 17) ^ (z * 53)) & 15) as f32 / 15.0 - 0.5) * 0.09;
                        let crevice = if y > 0 && (y % 4 == 0) { -0.09 } else { 0.0 };
                        let shade = (0.40 + h_t * 0.25 + band + jitter + crevice).clamp(0.28, 0.76);
                        // Sıcak granit / serin arduvaz katmanları + nadir kuvars benekleri
                        let is_quartz = (((x * 73) ^ (y * 29) ^ (z * 41)) & 31) == 0 && y > 1;
                        let col = if is_quartz {
                            [0.74, 0.75, 0.73]
                        } else if (y + (x >> 2)) & 2 == 0 {
                            [shade * 0.98, shade * 0.99, shade * 1.03]
                        } else {
                            [shade * 0.92, shade * 0.95, shade * 1.02]
                        };
                        g.set(x, y, z, col, 0.0, 0.0);
                    }
                }
            }
        }
        // Yalnızca yukarı bakan üst teras/kenarlarda kümelenmiş doğal zümrüt yosun
        if vi < 3 {
            let mut moss_coords = Vec::new();
            for y in 2..=gy_max {
                for z in gz_min..=gz_max {
                    for x in gx_min..=gx_max {
                        if g.contains(x, y, z) && !g.contains(x, y + 1, z) {
                            let h_frac = y as f32 / ry_v;
                            let patch = (x as f32 * 0.31 + p1).sin() + (z as f32 * 0.33 + p0).cos();
                            if (h_frac >= 0.42 && patch > 0.05) || (h_frac >= 0.76 && patch > -0.55) {
                                moss_coords.push((x, y, z));
                            }
                        }
                    }
                }
            }
            for (x, y, z) in moss_coords {
                let jitter = ((((x * 37) ^ (y * 17) ^ (z * 53)) & 15) as f32 / 15.0 - 0.5) * 0.14;
                let m_sh = (0.92 + jitter).clamp(0.76, 1.12);
                g.set(x, y, z, [0.24 * m_sh, 0.42 * m_sh, 0.18 * m_sh], 0.0, 0.0);
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_PROP_ROCK_BASE + vi, vs, is, idxs);
    }

    // 53..57: TAM 6.25 cm VOKSEL KÜP İSKANDİNAV ORMAN MANTARI KÜMELERİ (VoxelPropGrid)
    for vi in 0..PROP_MUSHROOM_VARIANTS {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let stem = [0.86, 0.80, 0.68];
        let stem_shade = [0.76, 0.69, 0.56];
        let gill = [0.88, 0.83, 0.72];
        let cap_red = [0.66, 0.24, 0.15];
        let cap_amber = [0.76, 0.42, 0.18];
        let spot = [0.92, 0.87, 0.76];
        let moss_tuft = [0.24, 0.41, 0.19];

        // (mx, mz, stem_h, cap_r, is_amber)
        let specs: &[(i32, i32, i32, i32, bool)] = match vi {
            0 => &[(0, 0, 5, 3, false), (-3, 2, 3, 2, false), (3, 1, 2, 1, true)],
            1 => &[(0, 0, 6, 2, true), (2, -2, 4, 2, false), (-2, -2, 2, 1, true)],
            2 => &[(0, 0, 4, 3, false), (-3, -1, 3, 2, true)],
            _ => &[(0, 0, 5, 2, false), (2, 1, 3, 2, true), (-2, 2, 2, 1, false)],
        };
        // Tabanda minik yosun tutamı
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                if dx * dx + dz * dz <= 10 && (((dx * 11) ^ (dz * 17)) & 3) != 0 {
                    g.set(dx, 0, dz, moss_tuft, 0.0, 0.0);
                }
            }
        }
        for &(mx, mz, mh, cap_r, is_amber) in specs {
            for iy in 0..mh {
                let sc = if iy == 0 { stem_shade } else { stem };
                g.set(mx, iy, mz, sc, 0.0, 0.0);
            }
            let cap_col = if is_amber { cap_amber } else { cap_red };
            for dz in -cap_r..=cap_r {
                for dx in -cap_r..=cap_r {
                    let r2 = dx * dx + dz * dz;
                    if r2 <= cap_r * cap_r + 1 {
                        // Alt lameller (gills) + ana şapka kenarı
                        let is_rim = r2 >= (cap_r - 1).max(1) * (cap_r - 1).max(1);
                        let is_spot = (dx.abs() == 1 && dz == 0) || (dx == 0 && dz.abs() == 2) || (dx == 2 && dz == -1);
                        g.set(mx + dx, mh, mz + dz, if is_rim { gill } else { cap_col }, 0.0, 0.0);
                        if r2 <= cap_r * cap_r {
                            g.set(
                                mx + dx,
                                mh + 1,
                                mz + dz,
                                if is_spot && cap_r >= 2 { spot } else { cap_col },
                                0.0,
                                0.0,
                            );
                        }
                        if cap_r >= 2 && r2 <= 2 {
                            g.set(mx + dx, mh + 2, mz + dz, cap_col, 0.0, 0.0);
                        }
                    }
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_PROP_MUSHROOM_BASE + vi, vs, is, idxs);
    }

    // 57..59: TAM 6.25 cm VOKSEL KÜP YOSUNLU DEVRİK ÇAM KÜTÜĞÜ & ESKİ KÖK (VoxelPropGrid)
    for vi in 0..PROP_LOG_VARIANTS {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let bark_hi = [0.36, 0.23, 0.14];
        let bark_lo = [0.25, 0.16, 0.09];
        let bark_rim = [0.26, 0.16, 0.09];
        let ring_mid = [0.64, 0.46, 0.25];
        let ring_core = [0.80, 0.62, 0.36];
        let split_wood = [0.74, 0.56, 0.32];
        let moss_lo = [0.20, 0.36, 0.17];
        let moss_hi = [0.28, 0.46, 0.22];

        if vi == 0 {
            let half_len = 26i32;
            let rad = 4.2f32;
            for ix in -half_len..=half_len {
                let is_cut_end = ix == -half_len;
                for iy in -1..=9i32 {
                    for iz in -5..=5i32 {
                        let dy = iy as f32 - 3.2;
                        let dz = iz as f32;
                        let r = (dy * dy + dz * dz).sqrt();
                        // Kırık/parçalı uzak uç (ix == +half_len tarafı)
                        if ix > half_len - 6 {
                            let jag = ((iy * 7 + iz * 11).abs() % 5) as i32;
                            if ix > half_len - jag {
                                continue;
                            }
                        }
                        let bark_groove = ((iz as f32 * 1.15 + iy as f32 * 0.9 + (ix as f32 * 0.22).sin()).sin()) * 0.22;
                        if r > rad + bark_groove {
                            continue;
                        }
                        let is_split_tip = ix >= half_len - 5 && r < rad - 0.8;
                        let is_top_moss = !is_cut_end
                            && ix < half_len - 4
                            && iy >= 6
                            && dz.abs() <= 2.6
                            && ((ix as f32 * 0.34).sin() + (iz as f32 * 0.62).cos()) > -0.15;
                        let (col, tint_mask) = if is_cut_end {
                            // Eş merkezli sıcak odun halkaları (hemen tanınan kesik kütük ucu)
                            let c = if r < rad * 0.42 {
                                ring_core
                            } else if r < rad * 0.78 {
                                ring_mid
                            } else {
                                bark_rim
                            };
                            (c, 0.0)
                        } else if is_split_tip {
                            (split_wood, 0.0)
                        } else if is_top_moss {
                            (if (ix + iz) & 1 == 0 { moss_lo } else { moss_hi }, 0.0)
                        } else if ((ix * 3 + iy * 11 + iz * 7) & 3) == 0 {
                            (bark_hi, 0.0)
                        } else {
                            (bark_lo, 0.0)
                        };
                        g.set(ix, iy, iz, col, tint_mask, 0.0);
                    }
                }
            }
            // Kırık küçük yan dal çıkıntısı
            for s in 0..5i32 {
                g.set(
                    4 + s / 2,
                    5 + s,
                    2 + s / 2,
                    if s == 4 { ring_mid } else { bark_lo },
                    0.0,
                    0.0,
                );
            }
            // Alt yan kabukta 2-3 sıcak krem/turuncu raf mantarı
            let shelf_col = [0.86, 0.66, 0.38];
            let shelf_rim = [0.74, 0.48, 0.24];
            for &(sx, sy, sz, c) in &[
                (-10, 2, 4, shelf_col),
                (-9, 2, 4, shelf_col),
                (-10, 2, 5, shelf_rim),
                (-9, 2, 5, shelf_rim),
                (-12, 3, 4, shelf_col),
                (-11, 3, 4, shelf_col),
                (-11, 3, 5, shelf_rim),
                (8, 2, -4, shelf_col),
                (9, 2, -4, shelf_rim),
            ] {
                g.set(sx, sy, sz, c, 0.0, 0.0);
            }
        } else {
            // Meso 1: Detaylı Budaklı, Geniş Köklü Eski Çam Kütüğü + Eş Merkezli Kesik Yüzey + Kök Mantarları!
            let stump_h = 11i32;
            for iy in -2..=stump_h {
                let rad = 5.8 - (iy.max(0) as f32) * 0.16;
                for iz in -10..=10i32 {
                    for ix in -10..=10i32 {
                        let r = ((ix * ix + iz * iz) as f32).sqrt();
                        let ang = (iz as f32).atan2(ix as f32);
                        let root_flange = if iy <= 4 {
                            let rf = (ang * 5.0 + 0.4).cos().max(0.0).powf(1.4);
                            rf * (5 - iy.max(0)) as f32 * 1.15
                        } else {
                            0.0
                        };
                        let bark_ridge = ((ang * 14.0).sin() * 0.35).max(-0.2);
                        let eff_r = rad + root_flange + bark_ridge;
                        if r > eff_r {
                            continue;
                        }
                        let rim_h = stump_h - if (ang * 3.0).sin() > 0.3 { 0 } else if r < rad - 1.4 { 2 } else { 1 };
                        if iy > rim_h {
                            continue;
                        }
                        let is_top = iy == rim_h && r < rad - 0.5;
                        let is_moss = (iy >= rim_h - 1 && ix > 0 && ((ix + iz) & 1 == 0))
                            || (iy <= 3 && r > rad - 0.3 && (((ix * 7) ^ (iz * 13)) & 3) == 0);
                        let col = if is_moss {
                            if (ix ^ iz) & 1 == 0 { moss_lo } else { moss_hi }
                        } else if is_top {
                            if r < rad * 0.42 {
                                ring_core
                            } else if r < rad * 0.78 {
                                ring_mid
                            } else {
                                bark_rim
                            }
                        } else if ((ix * 13 + iy * 7 + iz * 19) & 3) == 0 {
                            bark_hi
                        } else {
                            bark_lo
                        };
                        g.set(ix, iy, iz, col, 0.0, 0.0);
                    }
                }
            }
            // Kütük kökünün hemen dibinde 3 minik kızıl-kahve orman mantarı
            let m_stem = [0.86, 0.80, 0.68];
            let m_cap = [0.68, 0.25, 0.15];
            for &(mx, mz, mh) in &[(-8i32, 4i32, 3i32), (-6, 7, 2), (7, -6, 2)] {
                for iy in 0..mh {
                    g.set(mx, iy, mz, m_stem, 0.0, 0.0);
                }
                for dz in -1..=1i32 {
                    for dx in -1..=1i32 {
                        if dx.abs() + dz.abs() <= 1 {
                            g.set(mx + dx, mh, mz + dz, m_cap, 0.0, 0.0);
                        }
                    }
                }
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_PROP_LOG_BASE + vi, vs, is, idxs);
    }

    append_campfire_mesh(verts, idxs, ranges);
}

/// Açılı 6 odun kütüğü (açık kesit uçları + koyu kabuk) ve merkezde 3B katmanlı voksel alev heykeli.
fn append_campfire_mesh(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
) {
    let vs = verts.len();
    let is = idxs.len();
    let base_v = vs as u32;

    let push_oriented_box =
        |verts: &mut Vec<FloraVertex>,
         idxs: &mut Vec<u32>,
         center: [f32; 3],
         dir: [f32; 3],
         half_len: f32,
         half_w: f32,
         half_h: f32,
         bark_col: [f32; 3],
         bark_dark: [f32; 3],
         end_inner: [f32; 3],
         end_ring: [f32; 3]| {
            let dl = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-5);
            let fwd = [dir[0] / dl, dir[1] / dl, dir[2] / dl];
            let up_ref = [0.0f32, 1.0, 0.0];
            let rx = up_ref[1] * fwd[2] - up_ref[2] * fwd[1];
            let ry = up_ref[2] * fwd[0] - up_ref[0] * fwd[2];
            let rz = up_ref[0] * fwd[1] - up_ref[1] * fwd[0];
            let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
            let right = [rx / rl, ry / rl, rz / rl];
            let up = [
                fwd[1] * right[2] - fwd[2] * right[1],
                fwd[2] * right[0] - fwd[0] * right[2],
                fwd[0] * right[1] - fwd[1] * right[0],
            ];
            let pt = |u: f32, v: f32, w: f32| -> [f32; 3] {
                [
                    center[0] + right[0] * (u * half_w) + up[0] * (v * half_h) + fwd[0] * (w * half_len),
                    center[1] + right[1] * (u * half_w) + up[1] * (v * half_h) + fwd[1] * (w * half_len),
                    center[2] + right[2] * (u * half_w) + up[2] * (v * half_h) + fwd[2] * (w * half_len),
                ]
            };
            let mut add_quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], col: [f32; 3], ao: f32| {
                push_tri(verts, idxs, base_v, a, b, c, 0.0, 0.0, 0.0, ao, ao, ao, col, 0.0);
                push_tri(verts, idxs, base_v, a, c, d, 0.0, 0.0, 0.0, ao, ao, ao, col, 0.0);
            };
            let p000 = pt(-1.0, -1.0, -1.0);
            let p100 = pt(1.0, -1.0, -1.0);
            let p110 = pt(1.0, 1.0, -1.0);
            let p010 = pt(-1.0, 1.0, -1.0);
            let p001 = pt(-1.0, -1.0, 1.0);
            let p101 = pt(1.0, -1.0, 1.0);
            let p111 = pt(1.0, 1.0, 1.0);
            let p011 = pt(-1.0, 1.0, 1.0);
            // Yan kabuk yüzleri
            add_quad(p010, p110, p111, p011, bark_col, 0.96);
            add_quad(p000, p001, p101, p100, bark_dark, 0.62);
            add_quad(p100, p101, p111, p110, bark_dark, 0.80);
            add_quad(p000, p010, p011, p001, bark_col, 0.84);
            // İki kesit ucu (dış kabuk çerçeve + açık sarı iç odun kapağı)
            for sign in [-1.0f32, 1.0f32] {
                let w = sign;
                let o0 = pt(-1.0, -1.0, w);
                let o1 = pt(1.0, -1.0, w);
                let o2 = pt(1.0, 1.0, w);
                let o3 = pt(-1.0, 1.0, w);
                let i0 = pt(-0.62, -0.62, w * 1.01);
                let i1 = pt(0.62, -0.62, w * 1.01);
                let i2 = pt(0.62, 0.62, w * 1.01);
                let i3 = pt(-0.62, 0.62, w * 1.01);
                if sign > 0.0 {
                    add_quad(o0, o1, o2, o3, end_ring, 0.90);
                    add_quad(i0, i1, i2, i3, end_inner, 1.0);
                } else {
                    add_quad(o0, o3, o2, o1, end_ring, 0.90);
                    add_quad(i0, i3, i2, i1, end_inner, 1.0);
                }
            }
        };

    // 6 adet çapraz/açılı odun kütüğü (yıldız/çadır düzeni, ~0.52 m uzunluk, ~0.095 m kesit)
    let bark_a = [0.36, 0.23, 0.14];
    let bark_b = [0.22, 0.13, 0.08];
    let end_in = [0.80, 0.62, 0.36];
    let end_rg = [0.56, 0.38, 0.20];
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::TAU / 6.0 + 0.18;
        let tilt = if i % 2 == 0 { 0.36 } else { 0.20 };
        let cy = if i % 2 == 0 { 0.12 } else { 0.075 };
        let rad = 0.06;
        let dir = [ang.cos(), tilt, ang.sin()];
        let center = [ang.cos() * rad, cy, ang.sin() * rad];
        push_oriented_box(
            verts, idxs, center, dir, 0.26, 0.047, 0.047, bark_a, bark_b, end_in, end_rg,
        );
    }

    // Dış çevrede 8 adet koyu yontma ocak taşı halkası (r ≈ 0.33 m, y = 0..0.11 m)
    let stone_hi = [0.34, 0.36, 0.39];
    let stone_lo = [0.24, 0.26, 0.29];
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::TAU / 8.0 + 0.12;
        let r_s = 0.33 + if i % 2 == 0 { 0.015 } else { -0.015 };
        let h_s = if i % 3 == 0 { 0.055 } else { 0.046 };
        let w_s = if i % 2 == 0 { 0.072 } else { 0.064 };
        let center = [ang.cos() * r_s, h_s, ang.sin() * r_s];
        // Teğetsel yönelim
        let dir = [-ang.sin(), 0.0, ang.cos()];
        push_oriented_box(
            verts,
            idxs,
            center,
            dir,
            w_s,
            0.058,
            h_s,
            if i % 2 == 0 { stone_hi } else { stone_lo },
            stone_lo,
            stone_hi,
            stone_lo,
        );
    }

    // Merkezde sıcak kor yatağı + 3B katmanlı voksel alev heykeli (tint_mask = 3.0 -> emissive)
    let fv = 0.042f32;
    let mut g = VoxelPropGrid::new();
    let charcoal = [0.10, 0.08, 0.07];
    let ember_hot = [1.00, 0.36, 0.04];
    for z in -5..=5i32 {
        for x in -5..=5i32 {
            let d2 = x * x + z * z;
            if d2 <= 22 {
                let is_ember = d2 <= 12 && ((x * 5 + z * 7).abs() % 3 != 0);
                if is_ember {
                    g.set(x, 0, z, ember_hot, 3.0, 0.0);
                    if d2 <= 6 {
                        g.set(x, 1, z, ember_hot, 3.0, 0.05);
                    }
                } else {
                    g.set(x, 0, z, charcoal, 0.0, 0.0);
                }
            }
        }
    }
    let outer = [1.00, 0.34, 0.04];
    let mid = [1.00, 0.72, 0.08];
    let core = [1.00, 0.96, 0.62];
    for y in 0..13i32 {
        let h_f = y as f32 / 12.0;
        let max_r = (3.6 * (1.0 - h_f * 0.78)).max(0.6);
        for z in -4..=4i32 {
            for x in -4..=4i32 {
                let d = ((x * x + z * z) as f32).sqrt();
                let tongue = ((x * 3 + y * 5 + z * 7).abs() % 3) as f32 * 0.35;
                if d <= max_r - tongue * h_f * 0.65 {
                    let col = if d < max_r * 0.38 && y <= 7 {
                        core
                    } else if d < max_r * 0.72 && y <= 10 {
                        mid
                    } else {
                        outer
                    };
                    g.set(x, y + 2, z, col, 3.0, ((y as f32 * fv) / 0.55).clamp(0.0, 1.0));
                }
            }
        }
    }
    g.emit(verts, idxs, base_v, fv);
    finish_species(ranges, SPECIES_CAMPFIRE, vs, is, idxs);
}
