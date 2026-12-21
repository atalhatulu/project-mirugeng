use super::{
    add_voxel_box, finish_species, push_tri, FloraMeshRange, FloraVertex, SPECIES_DROP_BLOCK,
    SPECIES_DROP_FOOD, SPECIES_DROP_LOG, SPECIES_DROP_STONE, SPECIES_DROP_TOOL, SPECIES_DROP_TORCH,
    SPECIES_LILYPAD, SPECIES_PARTICLE_CUBE, SPECIES_TULIP_CLUSTER,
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
    // SU ÜSTÜ NİLÜFER + LOTUS ÇİÇEĞİ (`SPECIES_LILYPAD`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let pad = [0.20, 0.56, 0.24];
        let pad_rim = [0.28, 0.66, 0.30];
        let petal = [1.0, 0.96, 0.98];
        let core = [0.98, 0.82, 0.22];
        // Geniş nilüfer yaprağı (su yüzeyi hizasında)
        add_voxel_box(verts, idxs, base_v, 0.0, 0.0, 0.26, 0.26, 0.0, 0.032, 0.0, 0.0, 0.85, 0.96, pad, 2.0);
        add_voxel_box(verts, idxs, base_v, -0.04, 0.04, 0.18, 0.18, 0.025, 0.045, 0.0, 0.0, 0.88, 0.98, pad_rim, 2.0);
        // Ortada renkli lotus çiçeği (inst_rot_color.yzw ile pembe/beyaz/lila tonlanır)
        add_voxel_box(verts, idxs, base_v, 0.0, 0.0, 0.095, 0.095, 0.045, 0.115, 0.0, 0.0, 0.92, 1.0, petal, 1.0);
        add_voxel_box(verts, idxs, base_v, 0.0, 0.0, 0.045, 0.045, 0.115, 0.155, 0.0, 0.0, 0.95, 1.0, core, 0.0);
        finish_species(ranges, SPECIES_LILYPAD, vs, is, idxs);
    }

    // RENKLİ YÜKSEK ÇİÇEK DEMETİ — LALE / LAVANTA / AYÇİÇEĞİ (`SPECIES_TULIP_CLUSTER`)
    {
        let vs = verts.len();
        let is = idxs.len();
        let base_v = vs as u32;
        let stem = [0.22, 0.54, 0.20];
        let bloom = [1.0, 1.0, 1.0];
        let center = [0.98, 0.86, 0.24];
        let offsets = [(0.0f32, 0.0f32, 0.36f32), (0.11, 0.08, 0.29), (-0.10, -0.07, 0.32)];
        for (ox, oz, h) in offsets {
            add_voxel_box(verts, idxs, base_v, ox, oz, 0.022, 0.022, 0.0, h, 0.0, 0.45, 0.65, 0.92, stem, 2.0);
            add_voxel_box(verts, idxs, base_v, ox, oz, 0.068, 0.068, h - 0.02, h + 0.11, 0.45, 0.55, 0.92, 1.0, bloom, 1.0);
            add_voxel_box(verts, idxs, base_v, ox, oz, 0.032, 0.032, h + 0.10, h + 0.135, 0.55, 0.58, 0.96, 1.0, center, 0.0);
        }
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
