use super::{
    add_voxel_box, finish_species, push_tri, FloraMeshRange, FloraVertex, VoxelPropGrid,
    SPECIES_DROP_BLOCK, SPECIES_DROP_FOOD, SPECIES_DROP_LOG, SPECIES_DROP_STONE, SPECIES_DROP_TOOL,
    SPECIES_DROP_TORCH, SPECIES_LILYPAD, SPECIES_PARTICLE_CUBE, SPECIES_TULIP_CLUSTER,
};

/// Yer eşyaları için eksen-hizalı 3B kutu yardımcısı (6 yüz, 12 üçgen, dışa dönük sarım).
#[inline]
#[allow(clippy::too_many_arguments)]
fn push_box(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    base_v: u32,
    min_xyz: [f32; 3],
    max_xyz: [f32; 3],
    col: [f32; 3],
    tint_mask: f32,
    ao: f32,
) {
    let [x0, y0, z0] = min_xyz;
    let [x1, y1, z1] = max_xyz;
    let mut quad = |p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], ao_bot: f32, ao_top: f32| {
        push_tri(verts, idxs, base_v, p0, p1, p2, 0.0, 0.0, 0.0, ao_bot, ao_bot, ao_top, col, tint_mask);
        push_tri(verts, idxs, base_v, p0, p2, p3, 0.0, 0.0, 0.0, ao_bot, ao_top, ao_top, col, tint_mask);
    };
    let ao_b = (ao * 0.88).clamp(0.35, 1.0);
    quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], ao_b, ao); // +Z
    quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], ao_b, ao); // -Z
    quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], ao_b, ao); // +X
    quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], ao_b, ao); // -X
    quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], ao, ao);   // +Y
    quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], ao_b, ao_b); // -Y
}

pub(super) fn append_creatures_and_viewmodel(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
) {
    // SU ÜSTÜ NİLÜFER + LOTUS ÇİÇEĞİ (`SPECIES_LILYPAD`: birebir 6.25 cm voksel gridi, ~62.5 cm çap)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let pad = [0.20, 0.56, 0.24];
        let pad_rim = [0.28, 0.66, 0.30];
        let petal = [1.0, 0.96, 0.98];
        let core = [0.98, 0.82, 0.22];
        // Çentikli yuvarlak nilüfer yaprağı (r = 5 * 6.25 cm = 31.25 cm yarıçap, ~62.5 cm çap)
        for z in -5..=5i32 {
            for x in -5..=5i32 {
                let d2 = x * x + z * z;
                if d2 <= 25 && !(x > 0 && z == 0) {
                    let col = if d2 >= 18 { pad_rim } else { pad };
                    g.set(x, 0, z, col, 0.0, 0.0);
                }
            }
        }
        // Ortada katmanlı 6.25 cm lotus çiçeği (`tint_mask = 2.0` -> saf canlı renk)
        for &(px, pz) in &[(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)] {
            g.set(px, 1, pz, petal, 2.0, 0.0);
        }
        for &(px, pz) in &[(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            g.set(px, 2, pz, petal, 2.0, 0.0);
        }
        g.set(0, 1, 0, core, 0.0, 0.0);
        g.set(0, 2, 0, core, 0.0, 0.0);
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_LILYPAD, vs, is, idxs);
    }

    // PROSEDÜREL BÜYÜK LALE / LAVANTA ÇİÇEK DEMETİ (`SPECIES_TULIP_CLUSTER`: birebir 6.25 cm voksel gridi)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        const V: f32 = 0.0625;
        let mut g = VoxelPropGrid::new();
        let stem = [0.18, 0.44, 0.16];
        let leaf = [0.22, 0.50, 0.19];
        let bloom = [1.0, 1.0, 1.0];
        let center = [0.98, 0.84, 0.20];

        let mut st = 0x7011_5EED_0003u64;
        let mut next_u = || -> u64 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            st >> 32
        };

        let mut placed: Vec<(i32, i32)> = Vec::with_capacity(6);
        for _attempt in 0..100 {
            if placed.len() >= 6 {
                break;
            }
            let ox = (next_u() % 29) as i32 - 14;
            let oz = (next_u() % 29) as i32 - 14;
            if placed.iter().any(|&(px, pz)| (px - ox) * (px - ox) + (pz - oz) * (pz - oz) < 49) {
                continue;
            }
            let idx = placed.len();
            placed.push((ox, oz));
            let h = 6 + (next_u() % 5) as i32; // 6..10 * 6.25 cm = 37.5..62.5 cm boy
            let (ldx, ldz) = match idx % 4 {
                0 => (1, 0),
                1 => (0, 1),
                2 => (-1, 0),
                _ => (0, -1),
            };
            for iy in 0..h {
                let t = iy as f32 / h as f32;
                let lean = if iy >= h - 2 && idx % 2 == 1 { 1 } else { 0 };
                g.set(ox + ldx * lean, iy, oz + ldz * lean, stem, 0.0, t * 0.58);
            }
            // Geniş 6.25 cm yaprak rozeti (taban örtüsü)
            for &(rx, rz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.set(ox + rx, 0, oz + rz, stem, 0.0, 0.04);
                g.set(ox + rx * 2, 1, oz + rz * 2, leaf, 0.0, 0.12);
            }
            g.set(ox + ldx, 2, oz + ldz, leaf, 0.0, 0.18);

            let top_lean = if idx % 2 == 1 { 1 } else { 0 };
            let hx = ox + ldx * top_lean;
            let hz = oz + ldz * top_lean;

            if idx % 3 == 0 {
                // Dik başaklı LAVANTA / ÇAN ÇİÇEĞİ (birebir 6.25 cm)
                for sy in 0..5i32 {
                    let y = h - 1 + sy;
                    let w_f = (0.64 + sy as f32 * 0.06).clamp(0.0, 1.0);
                    g.set(hx, y, hz, bloom, 2.0, w_f);
                    if sy < 4 {
                        let ring: &[(i32, i32)] = if sy % 2 == 0 {
                            &[(1, 0), (-1, 0)]
                        } else {
                            &[(0, 1), (0, -1)]
                        };
                        for &(px, pz) in ring {
                            g.set(hx + px, y, hz + pz, bloom, 2.0, w_f);
                        }
                    }
                }
            } else {
                // Zarif 3×3 kadeh/lale başı (`tint_mask = 2.0` -> saf canlı renk)
                g.set(hx, h, hz, bloom, 2.0, 0.65);
                for &(px, pz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    g.set(hx + px, h, hz + pz, bloom, 2.0, 0.68);
                    g.set(hx + px, h + 1, hz + pz, bloom, 2.0, 0.76);
                }
                g.set(hx, h + 1, hz, center, 0.0, 0.72);
            }
        }
        g.emit(verts, idxs, base_v, V);
        finish_species(ranges, SPECIES_TULIP_CLUSTER, vs, is, idxs);
    }

    // 3B KIRMA PARÇACIĞI / MİNİ DÜŞEN BLOK KÜPÜ (`SPECIES_PARTICLE_CUBE`: merkezli 0.14m küp, tint_mask=1.0)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        add_voxel_box(
            verts,
            idxs,
            base_v,
            0.0,
            0.0,
            0.07,
            0.07,
            -0.07,
            0.07,
            0.0,
            0.0,
            0.92,
            1.0,
            [1.0, 1.0, 1.0],
            1.0,
        );
        finish_species(ranges, SPECIES_PARTICLE_CUBE, vs, is, idxs);
    }

    // YERDEKİ ODUN KÜTÜĞÜ (`SPECIES_DROP_LOG`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let bark = [0.30, 0.18, 0.10];
        let bark_hi = [0.38, 0.23, 0.13];
        let wood_end = [0.78, 0.62, 0.39];
        // Ana yatay kabuk gövdesi
        push_box(verts, idxs, base_v, [-0.15, 0.0, -0.075], [0.15, 0.15, 0.075], bark, 0.0, 0.94);
        // Üst/yan kabuk çıkıntıları
        push_box(verts, idxs, base_v, [-0.09, 0.145, -0.04], [0.02, 0.185, 0.04], bark_hi, 0.0, 0.98);
        push_box(verts, idxs, base_v, [0.04, 0.06, 0.072], [0.12, 0.13, 0.095], bark_hi, 0.0, 0.96);
        push_box(verts, idxs, base_v, [-0.11, 0.03, -0.095], [-0.02, 0.10, -0.072], bark_hi, 0.0, 0.92);
        // İki uçta açık altın-bej iç ahşap kesiti
        push_box(verts, idxs, base_v, [-0.162, 0.018, -0.056], [-0.148, 0.132, 0.056], wood_end, 0.0, 1.0);
        push_box(verts, idxs, base_v, [0.148, 0.018, -0.056], [0.162, 0.132, 0.056], wood_end, 0.0, 1.0);
        finish_species(ranges, SPECIES_DROP_LOG, vs, is, idxs);
    }

    // YERDEKİ KAYA / CEVHER PARÇASI (`SPECIES_DROP_STONE`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        push_box(verts, idxs, base_v, [-0.14, 0.0, -0.10], [0.08, 0.14, 0.10], [0.90, 0.90, 0.92], 1.0, 0.94);
        push_box(verts, idxs, base_v, [0.02, 0.0, -0.13], [0.15, 0.11, 0.03], [0.80, 0.80, 0.84], 1.0, 0.90);
        push_box(verts, idxs, base_v, [-0.08, 0.12, -0.06], [0.07, 0.23, 0.07], [0.95, 0.95, 0.96], 1.0, 0.98);
        push_box(verts, idxs, base_v, [-0.15, 0.03, 0.02], [-0.03, 0.12, 0.13], [0.84, 0.84, 0.86], 1.0, 0.92);
        push_box(verts, idxs, base_v, [0.03, 0.08, 0.00], [0.12, 0.18, 0.09], [0.92, 0.92, 0.92], 1.0, 0.96);
        finish_species(ranges, SPECIES_DROP_STONE, vs, is, idxs);
    }

    // YERDEKİ ALET / BALTA (`SPECIES_DROP_TOOL`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let handle = [0.42, 0.26, 0.13];
        let wrap = [0.26, 0.16, 0.09];
        let blade = [0.92, 0.93, 0.95];
        // Yatay/hafif açılı ahşap sap + deri sargı
        push_box(verts, idxs, base_v, [-0.16, 0.02, -0.022], [0.14, 0.068, 0.022], handle, 0.0, 0.94);
        push_box(verts, idxs, base_v, [-0.12, 0.014, -0.028], [-0.05, 0.074, 0.028], wrap, 0.0, 0.90);
        // Çift katmanlı keskin bıçak başı (tint_mask=1.0)
        push_box(verts, idxs, base_v, [0.06, 0.005, -0.10], [0.15, 0.09, 0.075], blade, 1.0, 0.98);
        push_box(verts, idxs, base_v, [0.08, 0.02, -0.135], [0.16, 0.075, -0.085], blade, 1.0, 1.0);
        finish_species(ranges, SPECIES_DROP_TOOL, vs, is, idxs);
    }

    // YERDEKİ MEYVE / YİYECEK (`SPECIES_DROP_FOOD`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let leaf = [0.24, 0.62, 0.20];
        let stem = [0.34, 0.24, 0.12];
        // 3 adet meyve kümesi (tint_mask=1.0)
        push_box(verts, idxs, base_v, [-0.10, 0.0, -0.07], [0.02, 0.12, 0.05], [0.95, 0.95, 0.95], 1.0, 0.96);
        push_box(verts, idxs, base_v, [0.01, 0.0, -0.02], [0.12, 0.11, 0.09], [0.90, 0.90, 0.90], 1.0, 0.94);
        push_box(verts, idxs, base_v, [-0.04, 0.09, -0.03], [0.07, 0.20, 0.07], [0.98, 0.98, 0.98], 1.0, 1.0);
        // Tepe yaprağı ve sapı
        push_box(verts, idxs, base_v, [-0.01, 0.19, -0.01], [0.02, 0.26, 0.02], stem, 0.0, 0.96);
        push_box(verts, idxs, base_v, [0.01, 0.20, -0.03], [0.09, 0.23, 0.04], leaf, 0.0, 1.0);
        push_box(verts, idxs, base_v, [-0.08, 0.12, 0.04], [-0.02, 0.15, 0.10], leaf, 0.0, 0.96);
        finish_species(ranges, SPECIES_DROP_FOOD, vs, is, idxs);
    }

    // YERDEKİ MEŞALE (`SPECIES_DROP_TORCH`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let stick = [0.40, 0.24, 0.12];
        let iron = [0.22, 0.22, 0.25];
        let ember = [0.98, 0.44, 0.08];
        let flame = [1.0, 0.80, 0.20];
        // Yatay ahşap sap
        push_box(verts, idxs, base_v, [-0.16, 0.0, -0.028], [0.07, 0.06, 0.028], stick, 0.0, 0.92);
        // Koyu demir bilezik
        push_box(verts, idxs, base_v, [0.055, 0.0, -0.042], [0.10, 0.078, 0.042], iron, 0.0, 0.90);
        // Sıcak turuncu-altın kor/alev başlığı
        push_box(verts, idxs, base_v, [0.095, 0.005, -0.048], [0.165, 0.105, 0.048], ember, 0.0, 1.0);
        push_box(verts, idxs, base_v, [0.11, 0.095, -0.03], [0.15, 0.165, 0.03], flame, 0.0, 1.0);
        finish_species(ranges, SPECIES_DROP_TORCH, vs, is, idxs);
    }

    // YERDEKİ PAHLİ / ÇERÇEVELİ BLOK (`SPECIES_DROP_BLOCK`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        // Ana iç çekirdek
        push_box(verts, idxs, base_v, [-0.13, 0.0, -0.13], [0.13, 0.26, 0.13], [0.84, 0.84, 0.84], 1.0, 0.92);
        // 6 yüzde hafif çıkıntılı panel (derinlik ve kenar kontrastı)
        push_box(verts, idxs, base_v, [-0.095, 0.035, 0.125], [0.095, 0.225, 0.145], [0.96, 0.96, 0.96], 1.0, 0.98);
        push_box(verts, idxs, base_v, [-0.095, 0.035, -0.145], [0.095, 0.225, -0.125], [0.96, 0.96, 0.96], 1.0, 0.96);
        push_box(verts, idxs, base_v, [0.125, 0.035, -0.095], [0.145, 0.225, 0.095], [0.96, 0.96, 0.96], 1.0, 0.98);
        push_box(verts, idxs, base_v, [-0.145, 0.035, -0.095], [-0.125, 0.225, 0.095], [0.96, 0.96, 0.96], 1.0, 0.96);
        push_box(verts, idxs, base_v, [-0.095, 0.255, -0.095], [0.095, 0.275, 0.095], [1.0, 1.0, 1.0], 1.0, 1.0);
        push_box(verts, idxs, base_v, [-0.135, 0.24, -0.135], [0.135, 0.262, 0.135], [0.76, 0.76, 0.76], 1.0, 0.94);
        finish_species(ranges, SPECIES_DROP_BLOCK, vs, is, idxs);
    }
}

/// Yerdeki kazma (`SPECIES_DROP_PICKAXE = 69`).
pub(super) fn build_drop_pickaxe_mesh(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
    species_idx: usize,
) {
    let vs = verts.len();
    let is = idxs.len();
    let base_v = vs as u32;
    let handle = [0.42, 0.26, 0.13];
    let wrap = [0.26, 0.16, 0.09];
    let head = [0.92, 0.93, 0.95];
    push_box(verts, idxs, base_v, [-0.16, 0.02, -0.020], [0.14, 0.064, 0.020], handle, 0.0, 0.94);
    push_box(verts, idxs, base_v, [-0.12, 0.014, -0.026], [-0.05, 0.070, 0.026], wrap, 0.0, 0.90);
    // Kavisli çift uçlu kazma başı
    push_box(verts, idxs, base_v, [0.09, 0.015, -0.055], [0.15, 0.078, 0.055], head, 1.0, 0.98);
    push_box(verts, idxs, base_v, [0.06, 0.018, -0.145], [0.12, 0.072, -0.050], head, 1.0, 1.0);
    push_box(verts, idxs, base_v, [0.06, 0.018, 0.050], [0.12, 0.072, 0.145], head, 1.0, 1.0);
    finish_species(ranges, species_idx, vs, is, idxs);
}

/// Yerdeki kılıç (`SPECIES_DROP_SWORD = 70`).
pub(super) fn build_drop_sword_mesh(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
    species_idx: usize,
) {
    let vs = verts.len();
    let is = idxs.len();
    let base_v = vs as u32;
    let grip = [0.28, 0.17, 0.09];
    let guard = [0.46, 0.34, 0.18];
    let blade = [0.94, 0.95, 0.98];
    // Kabza + balçak
    push_box(verts, idxs, base_v, [-0.17, 0.022, -0.020], [-0.07, 0.062, 0.020], grip, 0.0, 0.92);
    push_box(verts, idxs, base_v, [-0.08, 0.016, -0.080], [-0.04, 0.068, 0.080], guard, 0.0, 0.94);
    // İnce keskin namlu + uç
    push_box(verts, idxs, base_v, [-0.04, 0.024, -0.028], [0.16, 0.060, 0.028], blade, 1.0, 0.98);
    push_box(verts, idxs, base_v, [0.16, 0.028, -0.018], [0.22, 0.056, 0.018], blade, 1.0, 1.0);
    finish_species(ranges, species_idx, vs, is, idxs);
}

/// Yerdeki kürek (`SPECIES_DROP_SHOVEL = 71`).
pub(super) fn build_drop_shovel_mesh(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
    species_idx: usize,
) {
    let vs = verts.len();
    let is = idxs.len();
    let base_v = vs as u32;
    let handle = [0.42, 0.26, 0.13];
    let head = [0.90, 0.91, 0.94];
    push_box(verts, idxs, base_v, [-0.16, 0.022, -0.020], [0.06, 0.062, 0.020], handle, 0.0, 0.94);
    // Geniş düz kürek kepçesi + sivri uç
    push_box(verts, idxs, base_v, [0.06, 0.018, -0.072], [0.16, 0.058, 0.072], head, 1.0, 0.98);
    push_box(verts, idxs, base_v, [0.16, 0.020, -0.050], [0.20, 0.054, 0.050], head, 1.0, 1.0);
    finish_species(ranges, species_idx, vs, is, idxs);
}

/// Yerdeki et parçası (`SPECIES_DROP_MEAT = 72`).
pub(super) fn build_drop_meat_mesh(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    ranges: &mut [FloraMeshRange],
    species_idx: usize,
) {
    let vs = verts.len();
    let is = idxs.len();
    let base_v = vs as u32;
    let meat_outer = [0.92, 0.88, 0.88];
    let fat = [0.96, 0.91, 0.86];
    let bone = [0.94, 0.92, 0.86];
    // Ana et gövdesi (tint_mask=1.0 -> çiğ/pişmiş renklenir) + yağ şeridi + kemik ucu
    push_box(verts, idxs, base_v, [-0.11, 0.0, -0.08], [0.11, 0.085, 0.08], meat_outer, 1.0, 0.96);
    push_box(verts, idxs, base_v, [-0.08, 0.080, -0.06], [0.08, 0.115, 0.06], fat, 0.0, 1.0);
    push_box(verts, idxs, base_v, [0.10, 0.025, -0.022], [0.18, 0.062, 0.022], bone, 0.0, 1.0);
    push_box(verts, idxs, base_v, [0.165, 0.018, -0.036], [0.195, 0.068, 0.036], bone, 0.0, 0.98);
    finish_species(ranges, species_idx, vs, is, idxs);
}
