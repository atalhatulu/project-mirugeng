//! Sonsuz prosedürel arazi üreteci (kıtalar, iç denizler, Alp dağ silsileleri, göller ve nehirler).
//!
//! 2 km ada modundaki organik 2D Simplex + alan bükümü (domain warp) + `ridged_fbm2`
//! görsel kalitesini dünya-uzayı ölçeğinde sınır olmadan sürdürür.

use crate::greedy_mesher::LANDSCAPE_WATER_Y_M;

use super::{active_world_gen_config, fbm2, smoothstep_f32, vnoise2};

/// Yumuşak kenarlı jeolojik teras fonksiyonu (yalnızca yüksek dağ kaya raflarında kullanılır).
#[inline]
fn smooth_terrace(val: f32, steps: f32, sharpness: f32) -> f32 {
    let s = val * steps;
    let fl = s.floor();
    let fr = s - fl;
    let smooth_fr = smoothstep_f32(0.5 - sharpness, 0.5 + sharpness, fr);
    (fl + smooth_fr) / steps
}

/// Ridged multifractal 2B gürültü (`0.0..1.0`) — keskin dağ sırtları ve erozyon vadileri.
#[inline]
fn ridged_fbm2(x: f32, z: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.54f32;
    let mut freq = 1.0f32;
    let mut norm = 0.0f32;
    let mut weight = 1.0f32;
    for o in 0..octaves {
        let n = vnoise2(x * freq, z * freq, seed.wrapping_add(o as u64 * 173));
        let mut ridge = 1.0 - (n * 2.0 - 1.0).abs();
        ridge = ridge * ridge * weight;
        weight = (ridge * 1.85).clamp(0.15, 1.0);
        sum += ridge * amp;
        norm += amp;
        freq *= 2.05;
        amp *= 0.48;
    }
    if norm > 0.0 {
        (sum / norm).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Sonsuz prosedürel arazi yükseklik, nehir ve su seviyesi sorgusu.
/// Dönen değer: `(height_m, river_factor, local_water_y)`.
#[inline]
pub(super) fn sample_infinite_world_m(wx: f32, wz: f32, seed: u64) -> (f32, f32, f32) {
    let cfg = active_world_gen_config();
    let r = (wx * wx + wz * wz).sqrt();

    // 1. Kıta / Deniz alanı (continentalness):
    // 2-katmanlı alan bükümlü fbm2 (dalga boyu ~1600-2400 m) ile geniş kıtalar, iç denizler, koylar ve takımadalar.
    let cw1_x = (fbm2(wx * 0.00042 + 4.3, wz * 0.00042 - 6.1, seed ^ 0xC071, 2) - 0.5) * 620.0;
    let cw1_z = (fbm2(wx * 0.00042 - 7.8, wz * 0.00042 + 2.9, seed ^ 0xC072, 2) - 0.5) * 620.0;
    let cw2_x = (fbm2(wx * 0.00125 - 2.4, wz * 0.00125 + 5.7, seed ^ 0xC073, 2) - 0.5) * 190.0;
    let cw2_z = (fbm2(wx * 0.00125 + 6.9, wz * 0.00125 - 3.2, seed ^ 0xC074, 2) - 0.5) * 190.0;
    let cx = wx + cw1_x + cw2_x;
    let cz = wz + cw1_z + cw2_z;

    let cont_macro = fbm2(cx * 0.00050 + 1.9, cz * 0.00050 - 3.7, seed ^ 0xC075, 4);
    let cont_bay = fbm2(cx * 0.00135 - 5.2, cz * 0.00135 + 4.4, seed ^ 0xC076, 3);
    // (0, 0) çevresinde hafif kara önyargısı: başlangıç noktası her seed'de güvenli kıta bölgesine düşer.
    let spawn_bias = 0.18 * smoothstep_f32(750.0, 200.0, r);
    // [-0.5, 0.5] civarındaki kıta alanını işaretli kara mesafesine çevir (~%55 kara / %45 deniz).
    let raw_land = (cont_macro - 0.45) * 2.15 + (cont_bay - 0.5) * 0.52 + spawn_bias;
    let signed_land = raw_land.clamp(-0.65, 1.0);

    let cliff_n = fbm2(wx * 0.0032 + 11.2, wz * 0.0032 - 8.7, seed ^ 0xC11F, 2);
    let cliff_strength = smoothstep_f32(0.48, 0.74, cliff_n).clamp(0.0, 1.0);
    let edge_lo = -0.06 - (1.0 - cliff_strength) * 0.11;
    let edge_hi = 0.09 + (1.0 - cliff_strength) * 0.14;
    let land_mask = smoothstep_f32(edge_lo, edge_hi, signed_land);
    let inner_mask = smoothstep_f32(0.08, 0.42, signed_land);

    // 2. Doğal deniz tabanı + alan-bükümlü ova, belirgin tepe ve anizotropik kayalık sırtlar
    let tw1_x = (fbm2(wx * 0.0022 + 3.4, wz * 0.0022 - 2.1, seed ^ 0x15A1, 2) - 0.5) * 95.0;
    let tw1_z = (fbm2(wx * 0.0022 - 4.7, wz * 0.0022 + 6.3, seed ^ 0x15A2, 2) - 0.5) * 95.0;
    let tw2_x = (fbm2(wx * 0.0064 - 1.9, wz * 0.0064 + 5.1, seed ^ 0x15A3, 2) - 0.5) * 32.0;
    let tw2_z = (fbm2(wx * 0.0064 + 6.2, wz * 0.0064 - 3.8, seed ^ 0x15A4, 2) - 0.5) * 32.0;
    let tw_x = wx + tw1_x + tw2_x;
    let tw_z = wz + tw1_z + tw2_z;
    let kr_x = tw_x * 0.86 - tw_z * 0.51;
    let kr_z = tw_x * 0.51 + tw_z * 0.86;

    let macro_plain = fbm2(tw_x * 0.0020 + 1.7, tw_z * 0.0020 - 3.3, seed ^ 0x1510, 3);
    let hill_n = fbm2(tw_x * 0.0046 - 5.4, tw_z * 0.0046 + 2.8, seed ^ 0x1511, 3);
    let knoll_r = ridged_fbm2(kr_x * 0.0048 + 7.1, kr_z * 0.0062 - 4.3, seed ^ 0x1519, 3);
    let micro = vnoise2(wx * 0.042, wz * 0.042, seed ^ 0x1512);

    let shoal_ring = smoothstep_f32(-0.34, 0.0, signed_land);
    let reef_n = fbm2(tw_x * 0.0055 + 9.1, tw_z * 0.0055 - 4.2, seed ^ 0x5EA1, 3);
    let trench_r = ridged_fbm2(kr_x * 0.0028 - 3.7, kr_z * 0.0036 + 6.1, seed ^ 0x5EA2, 3);
    let open_water = 1.0 - smoothstep_f32(-0.22, -0.02, signed_land);
    let trench_carve = smoothstep_f32(0.55, 0.92, trench_r) * open_water * (14.0 + (1.0 - macro_plain) * 18.0);
    let seamount = smoothstep_f32(0.68, 0.92, reef_n) * 14.0;
    let sea_floor = ((LANDSCAPE_WATER_Y_M - 30.0)
        + shoal_ring * (21.0 + reef_n * 7.0)
        + (macro_plain - 0.5) * 16.0
        + seamount
        - trench_carve)
        .clamp(4.0, LANDSCAPE_WATER_Y_M - 1.8);

    // Sakin ova + belirgin tepe S-eğrisi (çayırda yapay teras veya parmak izi yok).
    let hill_rise = smoothstep_f32(0.42, 0.78, hill_n);
    let hill_peak = hill_rise * hill_rise * (3.0 - 2.0 * hill_rise);
    let knoll = smoothstep_f32(0.64, 0.90, knoll_r) * (0.35 + 0.65 * hill_rise);
    let mut land_h = (LANDSCAPE_WATER_Y_M + 2.2)
        + macro_plain * 6.5
        + hill_peak * 22.0
        + knoll * 9.5
        + (micro - 0.5) * 0.45 * hill_rise
        + inner_mask * 6.0;

    let coast_rim =
        smoothstep_f32(0.02, 0.14, signed_land) * smoothstep_f32(0.45, 0.12, signed_land);
    if cliff_strength > 0.05 && coast_rim > 0.02 {
        let crag_cl = fbm2(wx * 0.014, wz * 0.014, seed ^ 0xC0A5, 3);
        land_h += cliff_strength * coast_rim * (7.5 + crag_cl * 9.0);
    }

    // 3. Sonsuz Alp Dağ Silsileleri (her ~1.2-2 km'de uzanan dünya-uzayı dağ zincirleri)
    let m_warp_x = (fbm2(wx * 0.0012, wz * 0.0012, seed ^ 0xD461, 2) - 0.5) * 320.0;
    let m_warp_z = (fbm2(wx * 0.0012 + 9.3, wz * 0.0012 - 4.7, seed ^ 0xD462, 2) - 0.5) * 320.0;
    let m_warp2_x = (fbm2(wx * 0.0038 - 3.2, wz * 0.0038 + 7.5, seed ^ 0xD463, 2) - 0.5) * 96.0;
    let m_warp2_z = (fbm2(wx * 0.0038 + 6.4, wz * 0.0038 - 2.9, seed ^ 0xD464, 2) - 0.5) * 96.0;
    let mx = wx + m_warp_x + m_warp2_x;
    let mz = wz + m_warp_z + m_warp2_z;

    let belt_n = fbm2(mx * 0.00058 + 3.1, mz * 0.00058 - 8.4, seed ^ 0xA1D8, 3);
    let chain_r = ridged_fbm2(mx * 0.00072 - 5.3, mz * 0.00072 + 2.7, seed ^ 0xA1D7, 3);
    let belt_mask = smoothstep_f32(0.42, 0.72, belt_n);
    let chain_mask = smoothstep_f32(0.36, 0.86, chain_r);
    let mtn_env = (belt_mask * (0.35 + 0.85 * chain_mask)).min(1.20)
        * smoothstep_f32(0.06, 0.36, signed_land);

    if mtn_env > 0.002 {
        let crag_wx = (fbm2(wx * 0.0095 + 4.3, wz * 0.0095 - 7.1, seed ^ 0xA1DC, 2) - 0.5) * 44.0;
        let crag_wz = (fbm2(wx * 0.0095 - 8.2, wz * 0.0095 + 3.6, seed ^ 0xA1DD, 2) - 0.5) * 44.0;
        let rw_x = wx + m_warp_x * 0.30 + crag_wx;
        let rw_z = wz + m_warp_z * 0.30 + crag_wz;
        let rot_x = rw_x * 0.80 - rw_z * 0.60;
        let rot_z = rw_x * 0.60 + rw_z * 0.80;

        let broad_mass = fbm2(rw_x * 0.0018 - 1.4, rw_z * 0.0018 + 3.2, seed ^ 0xA1D5, 4);
        let ridge_macro = ridged_fbm2(rw_x * 0.0019 + 2.3, rw_z * 0.0019 - 4.1, seed ^ 0xA1D9, 5);
        let spine_sharp = ridge_macro.powf(1.30);
        let ridge_spur = ridged_fbm2(rot_x * 0.0068 - 6.1, rot_z * 0.0068 + 1.9, seed ^ 0xA1DA, 4);
        let buttress = ridge_spur.powf(1.55);
        let ridge_crag = ridged_fbm2(
            (wx + crag_wx * 0.5) * 0.0155 + 3.7,
            (wz + crag_wz * 0.5) * 0.0155 - 5.2,
            seed ^ 0xA1DE,
            3,
        );
        let gully_n = ridged_fbm2(rot_x * 0.0115 + 11.2, rot_z * 0.0115 - 8.4, seed ^ 0xA1DF, 3);
        let gully_cut = smoothstep_f32(0.46, 0.08, gully_n).powf(1.5);
        let rock_chisel = (fbm2(wx * 0.028 + 1.7, wz * 0.028 - 3.3, seed ^ 0xA1DB, 2) - 0.5) * 3.2;

        let peak_curve = mtn_env.powf(1.28);
        let high_env = smoothstep_f32(0.20, 0.92, mtn_env);
        let spire_env = smoothstep_f32(0.48, 1.12, mtn_env);
        let flank_mask = smoothstep_f32(0.14, 0.45, mtn_env)
            * (1.0 - smoothstep_f32(0.85, 1.18, mtn_env) * 0.55);

        let spine = 0.30 + 0.32 * broad_mass + 0.38 * spine_sharp;
        let main_mass = peak_curve * spine * 248.0;
        let spurs = buttress * 42.0 * mtn_env.powf(0.95);
        let crag_spires = ridge_crag.powf(1.6) * (6.0 * high_env + 9.0 * spire_env);
        let gully_carve = gully_cut * 18.0 * flank_mask;
        let raw_lift = (main_mass + spurs + crag_spires - gully_carve).max(0.0);

        let ledge_warp = (fbm2(wx * 0.014 - 2.1, wz * 0.014 + 6.4, seed ^ 0xA1E0, 2) - 0.5) * 9.0;
        let ledge_base = (raw_lift + ledge_warp).max(0.0);
        let terraced_lift = smooth_terrace(ledge_base / 180.0, 11.0, 0.22) * 180.0;
        let ledge_mask = smoothstep_f32(0.24, 0.72, mtn_env) * (0.28 + 0.34 * ridge_crag);
        let sculpted_lift = raw_lift + (terraced_lift - ledge_base) * ledge_mask * 0.18;

        let chisel_mask = smoothstep_f32(0.18, 0.75, mtn_env);
        let mtn_lift = (sculpted_lift + rock_chisel * chisel_mask).max(0.0) * cfg.mountain_scale();
        land_h += mtn_lift;
    }

    let mut h = sea_floor * (1.0 - land_mask) + land_h * land_mask;

    // 4. Buzul Gölleri ve Kıvrımlı Nehir Vadileri
    let mut river_factor = 0.0f32;
    if land_mask > 0.08 && mtn_env < 0.34 {
        let lowland = smoothstep_f32(0.34, 0.06, mtn_env) * smoothstep_f32(0.08, 0.30, land_mask);
        let detail = fbm2(wx * 0.0155 - 5.4, wz * 0.0155 + 2.8, seed ^ 0x1511, 2);

        // A) 2-katmanlı alan bükümlü anizotropik buzul gölü havzaları
        let bx_w1 = (fbm2(wx * 0.0028 + 2.1, wz * 0.0028 - 6.3, seed ^ 0xB451, 2) - 0.5) * 220.0;
        let bz_w1 = (fbm2(wx * 0.0028 - 5.9, wz * 0.0028 + 3.7, seed ^ 0xB452, 2) - 0.5) * 220.0;
        let bx_w2 = (fbm2(wx * 0.0082 - 7.4, wz * 0.0082 + 1.9, seed ^ 0xB454, 2) - 0.5) * 76.0;
        let bz_w2 = (fbm2(wx * 0.0082 + 4.8, wz * 0.0082 - 8.5, seed ^ 0xB455, 2) - 0.5) * 76.0;
        let bx_w = wx + bx_w1 + bx_w2;
        let bz_w = wz + bz_w1 + bz_w2;
        let bl_x = bx_w * 0.82 - bz_w * 0.57;
        let bl_z = bx_w * 0.57 + bz_w * 0.82;
        let basin_n = fbm2(bl_x * 0.0019 + 11.4, bl_z * 0.0028 - 8.2, seed ^ 0xB453, 3);
        if basin_n < 0.36 && inner_mask > 0.14 {
            let basin_t = smoothstep_f32(0.36, 0.19, basin_n)
                * lowland
                * smoothstep_f32(0.14, 0.38, inner_mask);
            let pond_depth_n = fbm2(bl_x * 0.0068 - 3.1, bl_z * 0.0068 + 5.7, seed ^ 0xB456, 3);
            let center_t = smoothstep_f32(0.36, 0.19, basin_n);
            let pond_bed = (LANDSCAPE_WATER_Y_M - 4.5)
                - center_t * (13.5 + pond_depth_n * 14.0)
                + (detail - 0.5) * 2.5;
            h = h * (1.0 - basin_t) + pond_bed * basin_t;
            river_factor = river_factor.max(basin_t * 0.85);
        }

        // B) Sıfır-geçişli kıvrımlı vadi ve nehir yatakları
        let rx_w = wx + (fbm2(wx * 0.0030 - 3.3, wz * 0.0030 + 7.1, seed ^ 0x57A1, 2) - 0.5) * 140.0;
        let rz_w = wz + (fbm2(wx * 0.0030 + 8.4, wz * 0.0030 - 2.9, seed ^ 0x57A2, 2) - 0.5) * 140.0;
        let river_field = (fbm2(rx_w * 0.00145, rz_w * 0.00145, seed ^ 0x57A3, 3) - 0.5).abs();
        if river_field < 0.095 {
            let valley_t = smoothstep_f32(0.095, 0.022, river_field) * lowland;
            let bank_target = LANDSCAPE_WATER_Y_M
                + 1.6
                + smoothstep_f32(0.022, 0.095, river_field) * 6.5
                + detail * 1.2;
            if h > bank_target {
                h = h * (1.0 - valley_t * 0.82) + bank_target * (valley_t * 0.82);
            }
        }
        if river_field < 0.032 {
            let carve = smoothstep_f32(0.032, 0.005, river_field) * lowland;
            let river_depth_n = fbm2(rx_w * 0.0072 + 4.3, rz_w * 0.0072 - 6.1, seed ^ 0x57A4, 3);
            let bed = (LANDSCAPE_WATER_Y_M - 3.2) - river_depth_n * 11.5 + (detail - 0.5) * 1.4;
            h = h * (1.0 - carve) + bed * carve;
            river_factor = river_factor.max(carve);
        }
    }

    let sea_off = cfg.terrain_sea_offset_m();
    // 4b. Biyoma özgü arazi şekillendirmesi (tek iklim sorgusu):
    // - Kanyon (Badlands): düz tepeli mesa platoları
    // - Volkanik (Volcanic): bazalt teraslar ve kaldera krater çanakları
    // - Akdeniz (Mediterranean): yumuşak kireçtaşı terasları
    // - Kapadokya (Cappadocia): konik peri bacası sütunları
    let shaped_biome = if cfg.biome_idx == 5 {
        Some(crate::biome_gen::BiomeId::Badlands)
    } else if cfg.biome_idx == 6 {
        Some(crate::biome_gen::BiomeId::Volcanic)
    } else if cfg.biome_idx == 8 {
        Some(crate::biome_gen::BiomeId::Mediterranean)
    } else if land_mask > 0.30 && h > LANDSCAPE_WATER_Y_M + 5.0 {
        let (temp_b, hum_b, abs_lat_b, _) =
            crate::sample_planet_climate(wx, wz, LANDSCAPE_WATER_Y_M, seed);
        Some(crate::biome_gen::classify_biome(abs_lat_b, temp_b, hum_b))
    } else {
        None
    };
    let river_keep = 1.0 - smoothstep_f32(0.15, 0.55, river_factor);
    match shaped_biome {
        Some(crate::biome_gen::BiomeId::Badlands)
            if h > LANDSCAPE_WATER_Y_M + 7.0 && river_keep > 0.001 =>
        {
            let rel = (h - (LANDSCAPE_WATER_Y_M + 7.0)).max(0.0);
            let terraced = LANDSCAPE_WATER_Y_M + 7.0 + smooth_terrace(rel / 22.0, 1.0, 0.14) * 22.0;
            h = h * (1.0 - river_keep * 0.92) + terraced * (river_keep * 0.92);
        }
        Some(crate::biome_gen::BiomeId::Volcanic) if h > LANDSCAPE_WATER_Y_M + 14.0 => {
            let rel = (h - (LANDSCAPE_WATER_Y_M + 14.0)).max(0.0);
            let basalt_step =
                LANDSCAPE_WATER_Y_M + 14.0 + smooth_terrace(rel / 18.0, 1.0, 0.22) * 18.0;
            h = h * 0.55 + basalt_step * 0.45;
            if h > LANDSCAPE_WATER_Y_M + 48.0 {
                let cr = ridged_fbm2(wx * 0.0034 + 9.1, wz * 0.0034 - 5.7, seed ^ 0xF01C_A011, 2);
                if cr > 0.62 {
                    let bowl_t = smoothstep_f32(0.62, 0.92, cr);
                    let dip = 14.0 + 12.0 * bowl_t;
                    h = (h - dip * bowl_t).max(LANDSCAPE_WATER_Y_M + 34.0);
                }
            }
        }
        Some(crate::biome_gen::BiomeId::Mediterranean)
            if h > LANDSCAPE_WATER_Y_M + 8.0 && river_keep > 0.001 =>
        {
            let rel = (h - (LANDSCAPE_WATER_Y_M + 8.0)).max(0.0);
            let med_step = LANDSCAPE_WATER_Y_M + 8.0 + smooth_terrace(rel / 14.0, 1.0, 0.26) * 14.0;
            let w = river_keep * 0.35;
            h = h * (1.0 - w) + med_step * w;
        }
        Some(crate::biome_gen::BiomeId::Cappadocia)
            if river_keep > 0.20
                && h > LANDSCAPE_WATER_Y_M + 3.0
                && h < LANDSCAPE_WATER_Y_M + 80.0 =>
        {
            let rel = (h - (LANDSCAPE_WATER_Y_M + 3.0)).max(0.0);
            let wall_step =
                LANDSCAPE_WATER_Y_M + 3.0 + smooth_terrace(rel / 14.0, 1.0, 0.18) * 14.0;
            h = h * (1.0 - river_keep * 0.55) + wall_step * (river_keep * 0.55);

            const CELL: f32 = 27.0;
            let gx = (wx / CELL).floor() as i32;
            let gz = (wz / CELL).floor() as i32;
            let mut ch = (gx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
                ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
            ch = (ch ^ (ch >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let h01 = ((ch >> 40) as f32) / ((1u64 << 24) as f32);
            if h01 > 0.54 {
                let h_ox = (((ch >> 16) & 0xFFF) as f32) / 4095.0;
                let h_oz = (((ch >> 28) & 0xFFF) as f32) / 4095.0;
                let cx_w = (gx as f32 + 0.20 + h_ox * 0.60) * CELL;
                let cz_w = (gz as f32 + 0.20 + h_oz * 0.60) * CELL;
                let rad = 4.2 + ((ch & 0xFF) as f32 / 255.0) * 2.4;
                let d = (wx - cx_w).hypot(wz - cz_w);
                if d < rad {
                    let t = (1.0 - d / rad).max(0.0);
                    let spire_h = 14.0 + (((ch >> 8) & 0xFF) as f32 / 255.0) * 10.0;
                    h += spire_h * t.powf(1.18) * river_keep;
                }
            }
        }
        _ => {}
    }
    // 5. Kanyon Yarığı (yumuşak smoothstep zarflı dar, kademeli kayalık boğazlar — sert duvar artefaktı yok)
    let canyon_env = smoothstep_f32(0.46, 0.60, land_mask)
        * smoothstep_f32(0.16, 0.32, inner_mask)
        * smoothstep_f32(0.52, 0.36, mtn_env)
        * smoothstep_f32(LANDSCAPE_WATER_Y_M + 10.0, LANDSCAPE_WATER_Y_M + 26.0, h);
    if canyon_env > 0.001 {
        let cw_x = (fbm2(wx * 0.0018 + 6.7, wz * 0.0018 - 4.3, seed ^ 0xCA90_0001, 2) - 0.5) * 180.0;
        let cw_z = (fbm2(wx * 0.0018 - 5.1, wz * 0.0018 + 8.9, seed ^ 0xCA90_0002, 2) - 0.5) * 180.0;
        let canyon_r = ridged_fbm2(
            (wx + cw_x) * 0.0014 + 19.1,
            (wz + cw_z) * 0.0014 - 13.7,
            seed ^ 0xCA90_1001,
            3,
        );
        if canyon_r > 0.84 {
            let gorge_t = smoothstep_f32(0.84, 0.94, canyon_r) * canyon_env;
            let cut_depth = 22.0 + 16.0 * smoothstep_f32(0.84, 0.98, canyon_r);
            let canyon_floor = (h - cut_depth).max(LANDSCAPE_WATER_Y_M - 2.5);
            let terraced = smooth_terrace(canyon_floor / 40.0, 5.0, 0.28) * 40.0;
            h = h * (1.0 - gorge_t) + terraced * gorge_t;
            if h <= LANDSCAPE_WATER_Y_M + 1.0 {
                river_factor = river_factor.max(gorge_t * 0.65);
            }
        }
    }
    // 6. Bataklık sığ su birikintileri ve yosunlu tümsekler (sıcak-nemli düz alçak ovalar)
    if land_mask > 0.22
        && mtn_env < 0.14
        && h > LANDSCAPE_WATER_Y_M - 1.0
        && h < LANDSCAPE_WATER_Y_M + 9.5
    {
        let (temp_m, hum_m, _, _) =
            crate::sample_planet_climate(wx, wz, LANDSCAPE_WATER_Y_M, seed);
        if hum_m > 0.62 && temp_m > 0.44 && temp_m < 0.72 {
            let marsh_t = smoothstep_f32(0.62, 0.74, hum_m)
                * smoothstep_f32(0.14, 0.04, mtn_env)
                * smoothstep_f32(9.5, 4.5, h - LANDSCAPE_WATER_Y_M);
            let pool_n = fbm2(wx * 0.028 + 3.1, wz * 0.028 - 6.4, seed ^ 0x5A49_1001, 2);
            let marsh_h = LANDSCAPE_WATER_Y_M - 1.15 + pool_n * 2.85;
            h = h * (1.0 - marsh_t * 0.85) + marsh_h * (marsh_t * 0.85);
            if h <= LANDSCAPE_WATER_Y_M + 0.3 {
                river_factor = river_factor.max(marsh_t * 0.5);
            }
        }
    }
    h += sea_off;

    let knee_y = LANDSCAPE_WATER_Y_M + 245.0;
    let headroom = 70.0;
    if h > knee_y {
        let excess = h - knee_y;
        h = knee_y + headroom * (excess / (excess + headroom));
    }

    (h.clamp(4.0, LANDSCAPE_WATER_Y_M + 320.0), river_factor, LANDSCAPE_WATER_Y_M)
}
