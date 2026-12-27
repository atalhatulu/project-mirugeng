use super::*;

pub(super) fn generate_detail_cell(cx: i32, cz: i32, seed: u64) -> CellDetailFlora {
    let mut out = CellDetailFlora::default();
    let x0 = cx as f32 * FLORA_CELL_SIZE_M;
    let z0 = cz as f32 * FLORA_CELL_SIZE_M;
    let x1 = x0 + FLORA_CELL_SIZE_M;
    let z1 = z0 + FLORA_CELL_SIZE_M;

    let gx0 = (x0 / DETAIL_STRIDE_M).floor() as i32 - 1;
    let gx1 = (x1 / DETAIL_STRIDE_M).ceil() as i32 + 1;
    let gz0 = (z0 / DETAIL_STRIDE_M).floor() as i32 - 1;
    let gz1 = (z1 / DETAIL_STRIDE_M).ceil() as i32 + 1;

    for gz in gz0..=gz1 {
        for gx in gx0..=gx1 {
            let h0 = hash2_u64(gx, gz, seed ^ 0x6AA5_5EED);
            let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (DETAIL_STRIDE_M * 0.90);
            let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (DETAIL_STRIDE_M * 0.90);
            let wx = (gx as f32 + 0.5) * DETAIL_STRIDE_M + jx;
            let wz = (gz as f32 + 0.5) * DETAIL_STRIDE_M + jz;
            if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                continue;
            }

            let h = sample_landscape_height_m(wx, wz, seed);
            if h < LANDSCAPE_WATER_Y_M - 48.0 || h > 220.0 {
                continue;
            }
            let r0 = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
            let r1 = (((h0 >> 48) & 0xFFFF) as f32) / 65535.0;
            let yaw = r0 * std::f32::consts::TAU;
            let true_f_biome = sample_biome_at(wx, wz, seed);
            let biome = if matches!(true_f_biome, BiomeId::Desert | BiomeId::Badlands | BiomeId::Volcanic) {
                true_f_biome
            } else {
                sample_biome_soft_for_flora(wx, wz, h0, seed)
            };
            if matches!(
                biome,
                BiomeId::Badlands | BiomeId::Volcanic
            ) {
                continue;
            }

            // Göl ve deniz içi: yüzey nilüferleri + uzun sallanan yosun ormanları (`SPECIES_KELP`) + renkli mercanlar (`SPECIES_CORAL`)
            if h < LANDSCAPE_WATER_Y_M - 0.20 {
                let depth = LANDSCAPE_WATER_Y_M - h;
                if depth <= 2.6 && !matches!(biome, BiomeId::Tundra | BiomeId::Desert) {
                    let lily_patch = smooth_noise2(wx * 0.055 - 4.3, wz * 0.055 + 6.7, seed ^ 0x1117);
                    let lily_prob = if matches!(biome, BiomeId::Swamp) { 0.48 } else { 0.26 };
                    if lily_patch > 0.58 && r1 < lily_prob {
                        let (lr, lg, lb) = match (h0 >> 24) & 3 {
                            0 => (0.98, 0.72, 0.82), // Pembe lotus
                            1 => (0.98, 0.96, 0.90), // Beyaz nilüfer
                            2 => (0.86, 0.70, 0.96), // Lila lotus
                            _ => (0.98, 0.84, 0.48), // Altın sarı nilüfer
                        };
                        out.entries.push((
                            SPECIES_LILYPAD,
                            FloraInstance {
                                pos_scale: [wx, LANDSCAPE_WATER_Y_M, wz, 1.0],
                                rot_color: [yaw, lr, lg, lb],
                            },
                        ));
                    }
                }
                if depth >= 0.85 && depth <= 48.0 {
                    let kelp_patch =
                        smooth_noise2(wx * 0.042 + 7.1, wz * 0.042 - 5.3, seed ^ 0x4E1B);
                    let seagrass_patch =
                        smooth_noise2(wx * 0.068 + 13.7, wz * 0.068 - 2.9, seed ^ 0x5EA6);
                    let coral_patch =
                        smooth_noise2(wx * 0.055 - 9.2, wz * 0.055 + 4.8, seed ^ 0xC04A);
                    if depth <= 6.0 {
                        // Sığ kuşak (0.85..6.0 m): yemyeşil kıyı yosunları + kısa deniz çayırı + renkli mercan resifleri
                        if kelp_patch > 0.44 && r1 < 0.78 {
                            let max_scale = ((depth - 0.35) / 1.25).clamp(0.7, 2.3);
                            let k_scale = (0.9 + r0 * 1.4).min(max_scale);
                            out.entries.push((
                                SPECIES_KELP,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.0625, wz, k_scale],
                                    rot_color: [
                                        yaw,
                                        0.32 + r1 * 0.18,
                                        1.05 + r0 * 0.18,
                                        0.48 + r1 * 0.16,
                                    ],
                                },
                            ));
                        } else if seagrass_patch > 0.42 && r1 < 0.76 {
                            let sg_scale = 0.24 + r0 * 0.26;
                            out.entries.push((
                                SPECIES_KELP,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.0625, wz, sg_scale],
                                    rot_color: [
                                        yaw,
                                        0.28 + r1 * 0.18,
                                        1.12 + r0 * 0.18,
                                        0.42 + r1 * 0.16,
                                    ],
                                },
                            ));
                        }
                        if depth >= 0.9
                            && !matches!(biome, BiomeId::Tundra)
                            && coral_patch > 0.55
                            && r1 >= 0.42
                        {
                            let cluster_n = if coral_patch > 0.68 { 3usize } else if coral_patch > 0.61 { 2usize } else { 1usize };
                            for ci in 0..cluster_n {
                                let c_ang = yaw + (ci as f32) * 2.15 + r0 * 1.2;
                                let c_rad = if ci == 0 { 0.0 } else { 0.42 + (ci as f32) * 0.22 };
                                let cx = wx + c_ang.cos() * c_rad;
                                let cz = wz + c_ang.sin() * c_rad;
                                let ch = if ci == 0 { h } else { sample_landscape_height_m(cx, cz, seed) };
                                if ch >= LANDSCAPE_WATER_Y_M - 0.5 {
                                    continue;
                                }
                                let (cr, cg, cb) = match ((h0 >> 22) as usize + ci) % 5 {
                                    0 => (0.98, 0.46, 0.58), // Mercan pembe
                                    1 => (0.98, 0.84, 0.24), // Altın sünger sarısı
                                    2 => (0.78, 0.48, 0.98), // Menekşe
                                    3 => (0.98, 0.58, 0.24), // Sıcak turuncu
                                    _ => (0.34, 0.90, 0.88), // Turkuaz mercan
                                };
                                let c_scale = if ci == 0 { 1.0 + r0 * 0.28 } else { 0.72 + r1 * 0.30 };
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, c_scale],
                                        rot_color: [c_ang, cr, cg, cb],
                                    },
                                ));
                            }
                        }
                    } else if depth <= 18.0 {
                        // Orta derinlik (6..18 m): çok gövdeli uzun zümrüt kelp kümeleri + sünger/kaya odakları
                        if kelp_patch > 0.44 && r1 < 0.74 {
                            let stems = 2 + (((h0 >> 18) as usize) % 3); // 2..4 gövde
                            let max_sc = ((depth - 1.2) / 1.375).max(1.2);
                            for si in 0..stems {
                                let s_ang = yaw + (si as f32) * 1.9 + r0 * 0.9;
                                let s_rad = if si == 0 { 0.0 } else { 0.40 + (si as f32) * 0.22 };
                                let sx = wx + s_ang.cos() * s_rad;
                                let sz = wz + s_ang.sin() * s_rad;
                                let sh = if si == 0 { h } else { sample_landscape_height_m(sx, sz, seed) };
                                if sh >= LANDSCAPE_WATER_Y_M - 1.2 {
                                    continue;
                                }
                                let k_scale = (2.4 + ((si as f32 * 0.37 + r0).fract()) * 2.8).min(max_sc);
                                out.entries.push((
                                    SPECIES_KELP,
                                    FloraInstance {
                                        pos_scale: [sx, sh - 0.0625, sz, k_scale],
                                        rot_color: [
                                            s_ang,
                                            0.24 + r1 * 0.16,
                                            0.98 + r0 * 0.20,
                                            0.46 + r1 * 0.16,
                                        ],
                                    },
                                ));
                            }
                        }
                        if !matches!(biome, BiomeId::Tundra) && coral_patch > 0.58 && r1 >= 0.50 {
                            if r0 > 0.78 {
                                out.entries.push((
                                    SPECIES_BOULDER,
                                    FloraInstance {
                                        pos_scale: [wx, h - 0.12, wz, 0.75 + r1 * 0.55],
                                        rot_color: [yaw, 0.62, 0.72, 0.74],
                                    },
                                ));
                            }
                            let cluster_n = if coral_patch > 0.68 { 2usize } else { 1usize };
                            for ci in 0..cluster_n {
                                let c_ang = yaw + (ci as f32) * 2.4 + r1;
                                let c_rad = if ci == 0 { 0.0 } else { 0.52 };
                                let cx = wx + c_ang.cos() * c_rad;
                                let cz = wz + c_ang.sin() * c_rad;
                                let ch = if ci == 0 { h } else { sample_landscape_height_m(cx, cz, seed) };
                                if ch >= LANDSCAPE_WATER_Y_M - 1.0 {
                                    continue;
                                }
                                let (cr, cg, cb) = match ((h0 >> 22) as usize + ci) % 4 {
                                    0 => (0.86, 0.74, 0.24),
                                    1 => (0.84, 0.44, 0.52),
                                    2 => (0.34, 0.78, 0.78),
                                    _ => (0.68, 0.44, 0.86),
                                };
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, 0.9 + r0 * 0.35],
                                        rot_color: [c_ang, cr, cg, cb],
                                    },
                                ));
                            }
                        }
                    } else {
                        // Derin deniz / çukur tabanları (18..48 m): seyrek ama yüksek koyu zeytin/zümrüt kolonlar
                        if kelp_patch > 0.58 && r1 < 0.36 {
                            let stems = 2 + (((h0 >> 16) as usize) % 2); // 2..3 gövde
                            let max_sc = ((depth - 2.5) / 1.375).clamp(4.0, 15.5);
                            for si in 0..stems {
                                let s_ang = yaw + (si as f32) * 2.1 + r0 * 1.1;
                                let s_rad = if si == 0 { 0.0 } else { 0.55 + (si as f32) * 0.30 };
                                let sx = wx + s_ang.cos() * s_rad;
                                let sz = wz + s_ang.sin() * s_rad;
                                let sh = if si == 0 { h } else { sample_landscape_height_m(sx, sz, seed) };
                                if sh >= LANDSCAPE_WATER_Y_M - 3.0 {
                                    continue;
                                }
                                let k_scale = (7.5 + ((si as f32 * 0.41 + r0).fract()) * 7.0).min(max_sc);
                                out.entries.push((
                                    SPECIES_KELP,
                                    FloraInstance {
                                        pos_scale: [sx, sh - 0.0625, sz, k_scale],
                                        rot_color: [
                                            s_ang,
                                            0.42 + r1 * 0.14,
                                            0.68 + r0 * 0.14,
                                            0.46 + r1 * 0.14,
                                        ],
                                    },
                                ));
                            }
                        }
                        if coral_patch > 0.64 && r1 >= 0.68 {
                            out.entries.push((
                                SPECIES_BOULDER,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.16, wz, 1.0 + r0 * 0.65],
                                    rot_color: [yaw, 0.50, 0.62, 0.66],
                                },
                            ));
                            let cx = wx + yaw.cos() * 0.68;
                            let cz = wz + yaw.sin() * 0.68;
                            let ch = sample_landscape_height_m(cx, cz, seed);
                            if ch < LANDSCAPE_WATER_Y_M - 2.0 {
                                out.entries.push((
                                    SPECIES_CORAL,
                                    FloraInstance {
                                        pos_scale: [cx, ch - 0.0625, cz, 1.05 + r1 * 0.40],
                                        rot_color: [yaw + 1.1, 0.64, 0.58, 0.28],
                                    },
                                ));
                            }
                        }
                    }
                }
                continue;
            }

            let hx = sample_landscape_height_m(wx + 1.2, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 1.2, seed);
            let slope = ((hx - h).abs() + (hz - h).abs()) / 1.2;

            // Kıyı sazlıkları (Çöl kendi vaha kıyı kuşağını aşağıda işler)
            if !matches!(biome, BiomeId::Desert)
                && h >= LANDSCAPE_WATER_Y_M - 0.15
                && h <= LANDSCAPE_WATER_Y_M + 1.25
                && slope < 0.46
            {
                let reed_patch = smooth_noise2(wx * 0.045 + 3.1, wz * 0.045 - 8.2, seed ^ 0x5A21);
                let reed_prob = if matches!(biome, BiomeId::Swamp) {
                    0.82
                } else {
                    0.58
                };
                if reed_patch > 0.44 && r1 < reed_prob {
                    out.entries.push((
                        SPECIES_OAK,
                        FloraInstance {
                            pos_scale: [wx, h - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.86 + r1 * 0.22, 0.90 + r0 * 0.18, 0.82 + r1 * 0.16],
                        },
                    ));
                }
                continue;
            }

            if matches!(biome, BiomeId::Desert) {
                if h < LANDSCAPE_WATER_Y_M + 0.10 || slope > 0.58 {
                    continue;
                }
                if h <= LANDSCAPE_WATER_Y_M + 2.0 {
                    if r1 < 0.74 {
                        let sp_shore = if r0 > 0.72 && h <= LANDSCAPE_WATER_Y_M + 1.15 {
                            SPECIES_OAK
                        } else if r0 > 0.45 {
                            SPECIES_PINE
                        } else {
                            SPECIES_GRASS
                        };
                        out.entries.push((
                            sp_shore,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.46 + r1 * 0.12, 0.64 + r0 * 0.10, 0.28 + r1 * 0.10],
                            },
                        ));
                    } else if r1 >= 0.74 && r1 < 0.96 {
                        out.entries.push((
                            SPECIES_BUSH,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.48 + r0 * 0.10, 0.64 + r1 * 0.10, 0.28 + r0 * 0.08],
                            },
                        ));
                    }
                } else {
                    let dry_patch =
                        smooth_noise2(wx * 0.032 + 4.1, wz * 0.032 - 8.7, seed ^ 0xD3AD);
                    if dry_patch > 0.42 && r1 > 0.78 {
                        let (br, bg, bb) = if r0 > 0.5 {
                            (0.92, 0.66, 0.34)
                        } else {
                            (0.76, 0.54, 0.28)
                        };
                        out.entries.push((
                            SPECIES_BUSH,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, br, bg, bb],
                            },
                        ));
                    } else if dry_patch > 0.34 && r1 < 0.28 {
                        let (gr, gg, gb) = if r0 > 0.5 {
                            (0.98, 0.70, 0.34)
                        } else {
                            (0.82, 0.58, 0.28)
                        };
                        out.entries.push((
                            SPECIES_GRASS,
                            FloraInstance {
                                pos_scale: [wx, h - 0.0625, wz, 1.0],
                                rot_color: [yaw, gr, gg, gb],
                            },
                        ));
                    } else if slope < 0.68 && r1 >= 0.28 && r1 < 0.40 {
                        let peb_n = smooth_noise2(wx * 0.036 + 5.1, wz * 0.036 - 9.2, seed ^ 0x9EBB);
                        if peb_n > 0.48 {
                            out.entries.push((
                                SPECIES_PROP_CACTUS_BASE + 3,
                                FloraInstance {
                                    pos_scale: [wx, h - 0.0625, wz, 0.85 + r0 * 0.35],
                                    rot_color: [yaw, 0.88 + r0 * 0.10, 0.74 + r0 * 0.10, 0.54 + r0 * 0.08],
                                },
                            ));
                        }
                    }
                }
                continue;
            }

            if h < LANDSCAPE_WATER_Y_M + 1.25 || slope > 0.58 {
                continue;
            }

            let patch = fbm2(wx * 0.026 + 9.4, wz * 0.026 - 4.7, seed ^ 0x6A55);
            let flower_bed = smooth_noise2(wx * 0.042 - 12.3, wz * 0.042 + 7.9, seed ^ 0xF10E);
            let forest_d = fbm2(wx * 0.0068 - 4.1, wz * 0.0068 + 6.3, seed ^ 0xF0AE);

            // Doğal kümelenmiş canlı kır çiçeği yatakları (yalnızca çayır, Akdeniz ve ılıman orman)
            let flower_thresh: f32 = match biome {
                BiomeId::Plains => 0.44,
                BiomeId::Mediterranean => 0.50,
                BiomeId::TemperateForest => 0.68,
                _ => 2.0,
            };
            let in_flower_bed = flower_bed > 0.54;
            let eff_flower_thresh = if in_flower_bed {
                (flower_thresh - 0.26).max(0.28)
            } else {
                flower_thresh + 0.18
            };
            if forest_d < 0.64
                && slope < 0.44
                && h < 120.0
                && patch > 0.30
                && r1 > eff_flower_thresh
            {
                let fl_pick = (h0 >> 24) % 7;
                let (cr, cg, cb) = match fl_pick {
                    0 => (0.98, 0.96, 0.88), // Beyaz papatya
                    1 => (0.98, 0.84, 0.20), // Sarı karahindiba
                    2 => (0.92, 0.24, 0.22), // Kırmızı gelincik
                    3 => (0.48, 0.56, 0.96), // Mavi çan çiçeği
                    4 => (0.76, 0.48, 0.94), // Lavanta / mor kır çiçeği
                    5 => (0.98, 0.56, 0.24), // Sıcak turuncu kadife
                    _ => (0.96, 0.58, 0.76), // Pembe yaban çiçeği
                };
                let sp = if (h0 & (1 << 40)) == 0 {
                    SPECIES_FLOWER
                } else {
                    SPECIES_TULIP_CLUSTER
                };
                let f_scale = 1.0f32;
                out.entries.push((
                    sp,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, f_scale],
                        rot_color: [yaw, cr, cg, cb],
                    },
                ));
                continue;
            }

            // Orman altı ve gölge eğrelti öbekleri (Tundra'da eğrelti otu yok)
            let fern_n = smooth_noise2(wx * 0.038 + 14.2, wz * 0.038 - 6.1, seed ^ 0xFE41);
            let fern_n_min = match biome {
                BiomeId::Jungle => 0.34,
                BiomeId::Taiga => 0.42,
                _ => 0.54,
            };
            let fern_r_min = match biome {
                BiomeId::Jungle => 0.48,
                BiomeId::Taiga => 0.62,
                _ => 0.74,
            };
            if !matches!(biome, BiomeId::Tundra)
                && forest_d > 0.34
                && slope < 0.48
                && fern_n > fern_n_min
                && r1 > fern_r_min
                && r1 <= 0.88
            {
                let (br, bg, bb) = match biome {
                    BiomeId::Jungle => (0.58, 0.96, 0.56),
                    BiomeId::Swamp => (0.46, 0.62, 0.42),
                    BiomeId::Taiga => (0.62, 0.78, 0.64),
                    _ => (0.82 + r1 * 0.22, 0.88 + r0 * 0.18, 0.80 + r1 * 0.16),
                };
                let f_scale = if matches!(biome, BiomeId::Jungle) { 1.35 } else { 1.0 };
                out.entries.push((
                    SPECIES_BUSH,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, f_scale],
                        rot_color: [yaw, br, bg, bb],
                    },
                ));
                continue;
            }

            // Küçük çakıl taşları
            let pebble_n = smooth_noise2(wx * 0.036 + 5.1, wz * 0.036 - 9.2, seed ^ 0x9EBB);
            if slope < 0.72 && pebble_n > 0.56 && r1 > 0.88 && r1 <= 0.92 {
                out.entries.push((
                    SPECIES_PROP_CACTUS_BASE + 3,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, 1.0],
                        rot_color: [yaw, 0.84 + r0 * 0.16, 0.86 + r0 * 0.14, 0.88 + r0 * 0.12],
                    },
                ));
                continue;
            }

            // Gür 3 boy çayır otu halısı (doğal açıklık patikaları hariç geniş yeşil örtü)
            let grass_prob = match biome {
                BiomeId::Tundra => 0.18,
                BiomeId::Savanna => 0.52,
                BiomeId::Plains => 0.92,
                BiomeId::Jungle => 0.84,
                BiomeId::TemperateForest | BiomeId::Swamp => 0.78,
                _ => 0.70,
            };
            if patch > 0.24 && r1 < grass_prob {
                let meadow_n = smooth_noise2(wx * 0.016 - 7.3, wz * 0.016 + 11.2, seed ^ 0xAEAD);
                let sp_grass = if forest_d < 0.52 && meadow_n > 0.54 {
                    SPECIES_PINE
                } else if meadow_n < 0.42 {
                    SPECIES_BOULDER
                } else {
                    SPECIES_GRASS
                };
                let (gr, gg, gb) = match biome {
                    BiomeId::Plains => (0.94 + r1 * 0.20, 1.04 + r0 * 0.14, 0.76 + r1 * 0.14),
                    BiomeId::Savanna => (1.08 + r1 * 0.12, 0.96 + r0 * 0.10, 0.54 + r1 * 0.10),
                    BiomeId::Tundra => (1.12, 1.18, 1.44 + r1 * 0.08),
                    BiomeId::Taiga => (0.78 + r1 * 0.16, 0.90 + r0 * 0.16, 0.84 + r1 * 0.14),
                    _ => (0.86 + r1 * 0.24, 0.94 + r0 * 0.18, 0.80 + r1 * 0.18),
                };
                let g_scale = 1.0f32;
                out.entries.push((
                    sp_grass,
                    FloraInstance {
                        pos_scale: [wx, h - 0.0625, wz, g_scale],
                        rot_color: [yaw, gr, gg, gb],
                    },
                ));
            }
        }
    }

    // Katman 1: Uçan ada detay florası (çimen, kır çiçeği, lale kümesi ve gölet nilüferi)
    if mirugeng_voxel::sky_islands::sky_island_column_y_bounds(x0, z0, FLORA_CELL_SIZE_M, seed)
        .is_some()
    {
        use mirugeng_voxel::sky_islands::{sample_sky_island_at, SkyIslandTheme};
        const SKY_DETAIL_STRIDE: f32 = 2.1;
        let dgx0 = (x0 / SKY_DETAIL_STRIDE).floor() as i32;
        let dgx1 = (x1 / SKY_DETAIL_STRIDE).ceil() as i32;
        let dgz0 = (z0 / SKY_DETAIL_STRIDE).floor() as i32;
        let dgz1 = (z1 / SKY_DETAIL_STRIDE).ceil() as i32;
        for gz in dgz0..=dgz1 {
            for gx in dgx0..=dgx1 {
                let h0 = hash2_u64(gx, gz, seed ^ 0x51A7_DE7A);
                let jx = ((h0 & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_DETAIL_STRIDE * 0.82);
                let jz = (((h0 >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * (SKY_DETAIL_STRIDE * 0.82);
                let wx = (gx as f32 + 0.5) * SKY_DETAIL_STRIDE + jx;
                let wz = (gz as f32 + 0.5) * SKY_DETAIL_STRIDE + jz;
                if wx < x0 || wx >= x1 || wz < z0 || wz >= z1 {
                    continue;
                }
                let Some(sky) = sample_sky_island_at(wx, wz, seed) else {
                    continue;
                };
                let r = (((h0 >> 32) & 0xFFFF) as f32) / 65535.0;
                let yaw = (((h0 >> 48) & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                if let Some(wy_s) = sky.water_y {
                    if sky.has_solid && r < 0.06 {
                        out.entries.push((
                            SPECIES_LILYPAD,
                            FloraInstance {
                                pos_scale: [wx, wy_s + 0.02, wz, 0.9 + r * 3.0],
                                rot_color: [yaw, 0.88, 1.0, 0.88],
                            },
                        ));
                    }
                    continue;
                }
                if !sky.has_solid
                    || sky.center_dist01 >= 0.88
                    || matches!(
                        sky.theme,
                        SkyIslandTheme::AlpineSnow | SkyIslandTheme::VolcanicAsh
                    )
                {
                    continue;
                }
                if matches!(sky.theme, SkyIslandTheme::DesertMesa) {
                    if r < 0.26 {
                        out.entries.push((
                            SPECIES_GRASS,
                            FloraInstance {
                                pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.94, 0.72, 0.38],
                            },
                        ));
                    } else if r < 0.35 {
                        out.entries.push((
                            SPECIES_BUSH,
                            FloraInstance {
                                pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                                rot_color: [yaw, 0.84, 0.64, 0.36],
                            },
                        ));
                    } else if r < 0.40 {
                        out.entries.push((
                            SPECIES_PROP_CACTUS_BASE + 3,
                            FloraInstance {
                                pos_scale: [wx, sky.top_y - 0.0625, wz, 0.85],
                                rot_color: [yaw, 0.88, 0.74, 0.56],
                            },
                        ));
                    }
                    continue;
                }
                if r < 0.42 {
                    out.entries.push((
                        SPECIES_GRASS,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 0.90, 1.04, 0.84],
                        },
                    ));
                } else if r < 0.50 {
                    out.entries.push((
                        SPECIES_FLOWER,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 1.0, 0.96, 0.88],
                        },
                    ));
                } else if r < 0.53 {
                    out.entries.push((
                        SPECIES_TULIP_CLUSTER,
                        FloraInstance {
                            pos_scale: [wx, sky.top_y - 0.0625, wz, 1.0],
                            rot_color: [yaw, 1.0, 0.88, 0.92],
                        },
                    ));
                }
            }
        }
    }

    out
}

