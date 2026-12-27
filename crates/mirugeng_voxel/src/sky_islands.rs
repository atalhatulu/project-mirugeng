//! Katman 1: Deterministik hücre-bazlı uçan adalar (Zelda/Terraria tarzı çift-yüzey profili).
//!
//! - Her `512 × 512 m` makro hücrede 0 veya 1 ana ada + 2–3 uydu adacık bulunur.
//! - İki dikey bant kullanılır (bulut göbeğini boş bırakmak için):
//!   - Alçak (bulut altı): `LANDSCAPE_WATER_Y_M + 195..285 m` (`259..349 m`)
//!   - Yüksek (bulut üstü): `LANDSCAPE_WATER_Y_M + 455..530 m` (`519..594 m`)
//! - `(0, 0)` hücresinde spawn yakınında garantili bir gösteri adası yer alır.

use crate::greedy_mesher::LANDSCAPE_WATER_Y_M;
use crate::terrain_noise::{active_world_gen_config, hash2_seed, vnoise2};

pub const SKY_CELL_M: f32 = 840.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyIslandTheme {
    EmeraldMeadow,
    AlpineSnow,
    AncientMoss,
    DesertMesa,
    VolcanicAsh,
}

#[inline]
fn theme_for_ground_biome(wx: f32, wz: f32, seed: u64) -> SkyIslandTheme {
    use crate::biome_gen::{classify_biome, BiomeId};
    let (temp, hum, abs_lat, _) =
        crate::terrain_noise::sample_planet_climate(wx, wz, LANDSCAPE_WATER_Y_M + 10.0, seed);
    match classify_biome(abs_lat, temp, hum) {
        BiomeId::Tundra | BiomeId::Taiga => SkyIslandTheme::AlpineSnow,
        BiomeId::Desert | BiomeId::Badlands => SkyIslandTheme::DesertMesa,
        BiomeId::Volcanic => SkyIslandTheme::VolcanicAsh,
        BiomeId::Jungle | BiomeId::Swamp => SkyIslandTheme::AncientMoss,
        _ => SkyIslandTheme::EmeraldMeadow,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyUndersideShape {
    CragSpire,
    LayeredSlab,
    TwinFang,
    ArchVault,
}

#[derive(Clone, Copy, Debug)]
pub struct SkyIslandSample {
    pub has_solid: bool,
    pub bottom_y: f32,
    pub top_y: f32,
    pub center_dist01: f32,
    pub is_core: bool,
    pub theme: SkyIslandTheme,
    pub water_y: Option<f32>,
    pub waterfall_y_range: Option<(f32, f32)>,
    pub vine_y_range: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug)]
struct SkyBody {
    cx: f32,
    cz: f32,
    base_y: f32,
    radius: f32,
    depth: f32,
    top_dome: f32,
    is_main: bool,
    theme: SkyIslandTheme,
    seed_salt: u64,
    wf_dir: (f32, f32),
    keel_off: (f32, f32),
    underside: SkyUndersideShape,
    has_waterfall: bool,
}

#[inline]
fn cell_hash(cx: i32, cz: i32, salt: u64) -> f32 {
    hash2_seed(cx, cz, salt)
}

#[inline]
fn fbm2_simple(x: f32, z: f32, seed: u64) -> f32 {
    let n0 = vnoise2(x, z, seed);
    let n1 = vnoise2(x * 2.07 + 13.3, z * 2.07 - 9.1, seed ^ 0x517C);
    let n2 = vnoise2(x * 4.13 - 7.4, z * 4.13 + 17.8, seed ^ 0xA29F);
    n0 * 0.58 + n1 * 0.28 + n2 * 0.14
}

fn push_cell_bodies(cell_x: i32, cell_z: i32, seed: u64, out: &mut Vec<SkyBody>) {
    let is_island = active_world_gen_config().is_island_mode();
    if is_island && (cell_x != 0 || cell_z != 0) {
        return;
    }

    let x0 = cell_x as f32 * SKY_CELL_M;
    let z0 = cell_z as f32 * SKY_CELL_M;
    let base_salt = seed ^ 0x51A7_151A;

    let (main_cx, main_cz, base_y, radius, depth, top_dome, theme, sat_count) =
        if cell_x == 0 && cell_z == 0 {
            // Spawn yakınında garantili alçak gösteri adası (alttaki biyomla uyumlu tema)
            let thm = if is_island {
                SkyIslandTheme::EmeraldMeadow
            } else {
                theme_for_ground_biome(150.0, 120.0, seed)
            };
            (
                150.0f32,
                120.0f32,
                LANDSCAPE_WATER_Y_M + 205.0,
                58.0f32,
                48.0f32,
                11.5f32,
                thm,
                3usize,
            )
        } else {
            let spawn_r = cell_hash(cell_x, cell_z, base_salt ^ 0x01);
            if spawn_r > 0.36 {
                return;
            }
            let r_jx = cell_hash(cell_x, cell_z, base_salt ^ 0x02);
            let r_jz = cell_hash(cell_x, cell_z, base_salt ^ 0x03);
            let r_band = cell_hash(cell_x, cell_z, base_salt ^ 0x04);
            let r_rad = cell_hash(cell_x, cell_z, base_salt ^ 0x05);
            let r_dep = cell_hash(cell_x, cell_z, base_salt ^ 0x06);
            let r_sat = cell_hash(cell_x, cell_z, base_salt ^ 0x08);

            let cx = x0 + 180.0 + r_jx * (SKY_CELL_M - 360.0);
            let cz = z0 + 180.0 + r_jz * (SKY_CELL_M - 360.0);
            let is_high = r_band > 0.72;
            let by = if is_high {
                LANDSCAPE_WATER_Y_M + 455.0 + ((r_band - 0.72) / 0.28) * 75.0
            } else {
                LANDSCAPE_WATER_Y_M + 195.0 + (r_band / 0.72) * 90.0
            };
            let rad = 36.0 + r_rad * 48.0;
            let dep = 28.0 + r_dep * 38.0;
            let dome = 6.5 + r_rad * 8.0;
            let thm = theme_for_ground_biome(cx, cz, seed);
            let sats = if r_sat > 0.66 {
                4
            } else if r_sat > 0.33 {
                3
            } else {
                2
            };
            (cx, cz, by, rad, dep, dome, thm, sats)
        };

    let main_salt = base_salt
        ^ ((cell_x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ ((cell_z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));

    let wf_ang = cell_hash(cell_x, cell_z, main_salt ^ 0x333) * std::f32::consts::TAU;
    let wf_dir = (wf_ang.cos(), wf_ang.sin());
    let keel_off = (
        (cell_hash(cell_x, cell_z, main_salt ^ 0x444) - 0.5) * radius * 0.52,
        (cell_hash(cell_x, cell_z, main_salt ^ 0x445) - 0.5) * radius * 0.52,
    );
    let underside = match (cell_hash(cell_x, cell_z, main_salt ^ 0x446) * 4.0) as u32 {
        0 => SkyUndersideShape::CragSpire,
        1 => SkyUndersideShape::LayeredSlab,
        2 => SkyUndersideShape::TwinFang,
        _ => SkyUndersideShape::ArchVault,
    };
    let has_waterfall = !matches!(
        theme,
        SkyIslandTheme::AlpineSnow | SkyIslandTheme::DesertMesa | SkyIslandTheme::VolcanicAsh
    )
        && cell_hash(cell_x, cell_z, main_salt ^ 0x447) < 0.22;

    out.push(SkyBody {
        cx: main_cx,
        cz: main_cz,
        base_y,
        radius,
        depth,
        top_dome,
        is_main: true,
        theme,
        seed_salt: main_salt,
        wf_dir,
        keel_off,
        underside,
        has_waterfall,
    });

    for si in 0..sat_count {
        let s_salt = main_salt.wrapping_add((si as u64 + 1).wrapping_mul(0x94D0_49BB_1331_11EB));
        let ang = (si as f32 / sat_count as f32) * std::f32::consts::TAU
            + (cell_hash(cell_x.wrapping_add(si as i32 * 13), cell_z, s_salt ^ 0x11) - 0.5) * 0.9;
        let dist_mult = 1.18
            + cell_hash(cell_x, cell_z.wrapping_add(si as i32 * 19), s_salt ^ 0x12) * 0.67;
        let sat_r =
            10.0 + cell_hash(cell_x.wrapping_sub(si as i32 * 7), cell_z, s_salt ^ 0x13) * 12.0;
        let sat_d =
            10.0 + cell_hash(cell_x, cell_z.wrapping_sub(si as i32 * 11), s_salt ^ 0x14) * 12.0;
        let y_off = (cell_hash(
            cell_x.wrapping_add(si as i32 * 23),
            cell_z.wrapping_add(si as i32 * 29),
            s_salt ^ 0x15,
        ) - 0.5)
            * 48.0;
        let sat_keel = (
            (cell_hash(cell_x, cell_z.wrapping_add(si as i32 * 31), s_salt ^ 0x16) - 0.5)
                * sat_r
                * 0.52,
            (cell_hash(cell_x.wrapping_add(si as i32 * 37), cell_z, s_salt ^ 0x17) - 0.5)
                * sat_r
                * 0.52,
        );
        let sat_underside = match (cell_hash(cell_x, cell_z, s_salt ^ 0x18) * 4.0) as u32 {
            0 => SkyUndersideShape::CragSpire,
            1 => SkyUndersideShape::LayeredSlab,
            2 => SkyUndersideShape::TwinFang,
            _ => SkyUndersideShape::ArchVault,
        };
        let dist = radius * dist_mult + sat_r * 0.5;
        out.push(SkyBody {
            cx: main_cx + ang.cos() * dist,
            cz: main_cz + ang.sin() * dist,
            base_y: base_y + y_off,
            radius: sat_r,
            depth: sat_d,
            top_dome: 3.0 + (sat_r - 10.0) * 0.25,
            is_main: false,
            theme,
            seed_salt: s_salt,
            wf_dir,
            keel_off: sat_keel,
            underside: sat_underside,
            has_waterfall: false,
        });
    }
}

#[inline]
fn eval_body(body: &SkyBody, wx: f32, wz: f32) -> Option<SkyIslandSample> {
    let dx = wx - body.cx;
    let dz = wz - body.cz;

    // Sığ gölet + gömülü tahliye kanalı + nadir/ince kenar şelalesi
    let has_water_feature = body.has_waterfall;
    let mut waterfall_y_range: Option<(f32, f32)> = None;
    let pond_y = body.base_y + body.top_dome * 0.74;
    let pond_cx = body.cx + body.wf_dir.0 * (body.radius * 0.18);
    let pond_cz = body.cz + body.wf_dir.1 * (body.radius * 0.18);
    let pond_r = (body.radius * 0.26).clamp(8.0, 16.0);
    if has_water_feature {
        let wf_x = body.cx + body.wf_dir.0 * (body.radius + 1.35);
        let wf_z = body.cz + body.wf_dir.1 * (body.radius + 1.35);
        let wf_d2 = (wx - wf_x) * (wx - wf_x) + (wz - wf_z) * (wz - wf_z);
        if wf_d2 <= 1.15 * 1.15 {
            let fall_bot = (pond_y - (body.depth * 0.72 + 10.0).clamp(26.0, 46.0))
                .max(LANDSCAPE_WATER_Y_M + 24.0);
            let wf_dist = wf_d2.sqrt();
            let r_norm = (wf_dist / 1.15).clamp(0.0, 1.0);
            let mist_n = fbm2_simple(wx * 0.25 + 5.1, wz * 0.25 - 3.7, body.seed_salt ^ 0x555);
            let col_bot = fall_bot
                + (pond_y - fall_bot) * (r_norm.powf(1.55) * 0.72)
                + mist_n * 7.5 * r_norm;
            let rim_top = pond_y - 0.15;
            waterfall_y_range = Some((col_bot.min(rim_top - 1.5), rim_top));
        }
    }

    let warp_margin = body.radius * 0.28 + 8.0;
    let max_r = body.radius + warp_margin;
    if dx * dx + dz * dz > max_r * max_r {
        return waterfall_y_range.map(|wf| SkyIslandSample {
            has_solid: false,
            bottom_y: wf.0,
            top_y: wf.1,
            center_dist01: 1.0,
            is_core: false,
            theme: body.theme,
            water_y: None,
            waterfall_y_range: Some(wf),
            vine_y_range: None,
        });
    }

    // Şelale yönünde kenar bükümünü sönümle: kaya kenarı tam `body.radius`'ta dursun,
    // şelale sütunu kayanın içine girip sola/sağa kalınlaşmasın!
    let d_len = (dx * dx + dz * dz).sqrt().max(1e-4);
    let dir_dot = (dx * body.wf_dir.0 + dz * body.wf_dir.1) / d_len;
    let warp_damp = if has_water_feature {
        let t = ((dir_dot - 0.72) / 0.22).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    } else {
        1.0
    };
    let warp_x = (fbm2_simple(wx * 0.022 + 3.1, wz * 0.022 - 5.7, body.seed_salt ^ 0x201) - 0.5)
        * (body.radius * 0.34)
        * warp_damp;
    let warp_z = (fbm2_simple(wx * 0.022 - 8.4, wz * 0.022 + 4.2, body.seed_salt ^ 0x202) - 0.5)
        * (body.radius * 0.34)
        * warp_damp;
    let eff_d = ((dx + warp_x).powi(2) + (dz + warp_z).powi(2)).sqrt();
    let r01 = eff_d / body.radius.max(1.0);
    if r01 >= 1.0 {
        return waterfall_y_range.map(|wf| SkyIslandSample {
            has_solid: false,
            bottom_y: wf.0,
            top_y: wf.1,
            center_dist01: r01,
            is_core: false,
            theme: body.theme,
            water_y: None,
            waterfall_y_range: Some(wf),
            vine_y_range: None,
        });
    }

    let edge_t = (1.0 - r01).clamp(0.0, 1.0);
    let hill_n = fbm2_simple(wx * 0.035 - 2.3, wz * 0.035 + 6.9, body.seed_salt ^ 0x203) - 0.5;
    let stal_n = fbm2_simple(wx * 0.055 + 9.2, wz * 0.055 - 4.8, body.seed_salt ^ 0x204);
    let ridge_n = 1.0 - (fbm2_simple(wx * 0.045 - 6.1, wz * 0.045 + 3.4, body.seed_salt ^ 0x205) * 2.0 - 1.0).abs();

    // Şelale yönünün tersinde hafif sırt kabarması (gölet çevresinde yumuşatılmış)
    let dp_pond = ((wx - pond_cx).powi(2) + (wz - pond_cz).powi(2)).sqrt();
    let pond_flat = if has_water_feature {
        let t = ((dp_pond - pond_r * 0.9) / (pond_r * 1.3)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    } else {
        1.0
    };
    let back_dot = (-(dx * body.wf_dir.0 + dz * body.wf_dir.1) / body.radius.max(1.0)).clamp(0.0, 1.0);
    let mut top_y = body.base_y
        + (1.0 - r01 * r01) * body.top_dome
        + (back_dot * 3.8 * edge_t + hill_n * 6.0 * edge_t.sqrt()) * pond_flat;

    // 4 farklı prosedürel alt kaya arketipi (kalın yatay teraslar ve heykelsi silüetler)
    let shelf_n = fbm2_simple(wx * 0.024 + 4.7, wz * 0.024 - 8.1, body.seed_salt ^ 0x206);
    let kdx = dx - body.keel_off.0;
    let kdz = dz - body.keel_off.1;
    let keel_r01 = ((kdx * kdx + kdz * kdz).sqrt() / body.radius.max(1.0)).clamp(0.0, 1.0);
    let keel_t = (1.0 - keel_r01).clamp(0.0, 1.0);
    let bottom_y = match body.underside {
        SkyUndersideShape::CragSpire => {
            let raw_depth = edge_t.powf(0.68) * (0.56 * body.depth)
                + keel_t.powf(0.95) * (0.52 * body.depth)
                + (shelf_n * 5.0 + ridge_n * 4.5) * edge_t;
            let step_h = 4.5f32;
            let terraced = (raw_depth / step_h).floor() * step_h;
            body.base_y - (raw_depth * 0.42 + terraced * 0.58)
        }
        SkyUndersideShape::LayeredSlab => {
            let hull_depth = edge_t.powf(0.45) * (0.52 * body.depth)
                + keel_t.powf(1.15) * (0.36 * body.depth)
                + shelf_n * 3.5 * edge_t;
            let step_h = (body.depth / 4.2).clamp(3.2, 7.5);
            let terraced = (hull_depth / step_h).floor() * step_h;
            body.base_y - (hull_depth * 0.22 + terraced * 0.78)
        }
        SkyUndersideShape::TwinFang => {
            let k2dx = dx + body.keel_off.0 * 0.9;
            let k2dz = dz + body.keel_off.1 * 0.9;
            let k2_r01 = ((k2dx * k2dx + k2dz * k2dz).sqrt() / body.radius.max(1.0)).clamp(0.0, 1.0);
            let k2_t = (1.0 - k2_r01).clamp(0.0, 1.0);
            let fang = (keel_t.powf(1.35) * 0.78 + k2_t.powf(1.45) * 0.68) * body.depth;
            let raw_depth = edge_t * 0.25 * body.depth + fang + (stal_n * 2.5 + ridge_n * 3.5) * edge_t;
            let step_h = 5.0f32;
            let terraced = (raw_depth / step_h).floor() * step_h;
            body.base_y - (raw_depth * 0.65 + terraced * 0.35)
        }
        SkyUndersideShape::ArchVault => {
            let ring_t = (1.0 - ((r01 - 0.62).abs() / 0.42).clamp(0.0, 1.0)).powf(0.75);
            let angle = dz.atan2(dx);
            let rib_t = (angle * 6.0 + body.seed_salt as f32 * 0.13).sin().abs().powf(2.0);
            let raw_depth = ring_t * (0.62 * body.depth)
                + keel_t.powf(1.2) * (0.35 * body.depth)
                + rib_t * (0.16 * body.depth) * edge_t
                + edge_t * 0.18 * body.depth
                + (shelf_n * 3.5 + ridge_n * 3.0) * edge_t;
            let step_h = 4.0f32;
            let terraced = (raw_depth / step_h).floor() * step_h;
            body.base_y - (raw_depth * 0.55 + terraced * 0.45)
        }
    };

    let spike_raw =
        (fbm2_simple(wx * 0.11 + 14.3, wz * 0.11 - 9.7, body.seed_salt ^ 0x208) - 0.56).max(0.0);
    let stal_spike = spike_raw.powf(1.65) * (body.depth * 1.15) * (0.35 + 0.65 * edge_t);
    let bottom_y = bottom_y - stal_spike;

    let orig_top_y = top_y;
    let mut water_y: Option<f32> = None;
    if has_water_feature {
        let dp = dp_pond;
        if dp < pond_r {
            let dp_norm = (dp / pond_r).clamp(0.0, 1.0);
            let bowl = 1.0 - dp_norm * dp_norm;
            let target_bed = pond_y - 1.6 * bowl * bowl;
            top_y = top_y.min(target_bed);
            water_y = Some(pond_y);
        } else {
            if dp < pond_r * 2.2 && orig_top_y > pond_y {
                let s = ((dp - pond_r) / (pond_r * 1.2)).clamp(0.0, 1.0);
                let st = s * s * (3.0 - 2.0 * s);
                top_y = pond_y * (1.0 - st) + top_y * st;
            }
            let px = wx - pond_cx;
            let pz = wz - pond_cz;
            let along = px * body.wf_dir.0 + pz * body.wf_dir.1;
            let perp = (px * -body.wf_dir.1 + pz * body.wf_dir.0).abs();
            let ch_len = body.radius * 0.85;
            if along >= 0.0 && along <= ch_len && perp < 4.0 {
                let chan_water_y = pond_y.min(orig_top_y - 0.15);
                if perp < 1.4 {
                    top_y = top_y.min(chan_water_y - 0.85);
                    water_y = Some(chan_water_y);
                } else {
                    let s = ((perp - 1.4) / 2.6).clamp(0.0, 1.0);
                    let st = s * s * (3.0 - 2.0 * s);
                    let bank_y = (chan_water_y + 0.05) * (1.0 - st) + top_y * st;
                    top_y = top_y.min(bank_y);
                }
            }
        }
    }

    if bottom_y >= top_y - 0.5 {
        return waterfall_y_range.map(|wf| SkyIslandSample {
            has_solid: false,
            bottom_y: wf.0,
            top_y: wf.1,
            center_dist01: r01,
            is_core: false,
            theme: body.theme,
            water_y: None,
            waterfall_y_range: Some(wf),
            vine_y_range: None,
        });
    }

    let mut vine_y_range: Option<(f32, f32)> = None;
    if !matches!(
        body.theme,
        SkyIslandTheme::AlpineSnow | SkyIslandTheme::VolcanicAsh
    ) && (0.52..0.995).contains(&r01) {
        const VINE_CELL: f32 = 5.5;
        let vgx = (wx / VINE_CELL).floor() as i32;
        let vgz = (wz / VINE_CELL).floor() as i32;
        let vh = cell_hash(vgx, vgz, body.seed_salt ^ 0x71E1);
        let vine_thresh = if matches!(body.theme, SkyIslandTheme::DesertMesa) {
            0.38
        } else {
            0.56
        };
        if vh < vine_thresh {
            let vjx = cell_hash(vgx, vgz, body.seed_salt ^ 0x71E2);
            let vjz = cell_hash(vgx, vgz, body.seed_salt ^ 0x71E3);
            let vcx = (vgx as f32 + 0.18 + vjx * 0.64) * VINE_CELL;
            let vcz = (vgz as f32 + 0.18 + vjz * 0.64) * VINE_CELL;
            let v_rad = 0.72 + cell_hash(vgx, vgz, body.seed_salt ^ 0x71E4) * 0.48;
            let vd2 = (wx - vcx) * (wx - vcx) + (wz - vcz) * (wz - vcz);
            if vd2 <= v_rad * v_rad {
                let len_scale = (body.radius / 38.0).clamp(0.45, 1.35);
                let v_len =
                    (7.0 + cell_hash(vgx, vgz, body.seed_salt ^ 0x71E5) * 16.0) * len_scale;
                let v_top = bottom_y + 0.75;
                let v_bot = (bottom_y - v_len).max(LANDSCAPE_WATER_Y_M + 20.0);
                if v_top > v_bot + 1.0 {
                    vine_y_range = Some((v_bot, v_top));
                }
            }
        }
    }

    let is_core = body.is_main && r01 < 0.22;
    Some(SkyIslandSample {
        has_solid: true,
        bottom_y,
        top_y,
        center_dist01: r01,
        is_core,
        theme: body.theme,
        water_y,
        waterfall_y_range,
        vine_y_range,
    })
}

/// Dünya `(wx, wy, wz)` noktasındaki termal hava akımı kaldırma ivmesini (m/s²) döndürür.
/// Her ana uçan adanın kenarında yerden ada üstüne kadar yükselen bir rüzgar sütunu bulunur.
pub fn sample_thermal_updraft(wx: f32, wy: f32, wz: f32, seed: u64) -> f32 {
    let cell_x = (wx / SKY_CELL_M).floor() as i32;
    let cell_z = (wz / SKY_CELL_M).floor() as i32;
    let mut bodies = Vec::with_capacity(12);
    let mut best_lift = 0.0f32;
    for dz in -1..=1 {
        for dx in -1..=1 {
            bodies.clear();
            push_cell_bodies(cell_x + dx, cell_z + dz, seed, &mut bodies);
            for b in &bodies {
                if !b.is_main {
                    continue;
                }
                let tx = b.cx - b.wf_dir.0 * (b.radius * 0.95);
                let tz = b.cz - b.wf_dir.1 * (b.radius * 0.95);
                let r_col = 20.0f32;
                let dist_sq = (wx - tx) * (wx - tx) + (wz - tz) * (wz - tz);
                if dist_sq >= r_col * r_col {
                    continue;
                }
                let y_min = LANDSCAPE_WATER_Y_M - 2.0;
                let y_max = b.base_y + b.top_dome + 28.0;
                if wy < y_min || wy > y_max {
                    continue;
                }
                let radial = 1.0 - dist_sq / (r_col * r_col);
                let top_fade = ((y_max - wy) / 24.0).clamp(0.0, 1.0);
                best_lift = best_lift.max(24.0 * radial * top_fade);
            }
        }
    }
    best_lift
}

/// Dünya `(wx, wz)` sütununda uçan ada varsa üst/alt yüzey profilini döner.
pub fn sample_sky_island_at(wx: f32, wz: f32, seed: u64) -> Option<SkyIslandSample> {
    let cell_x = (wx / SKY_CELL_M).floor() as i32;
    let cell_z = (wz / SKY_CELL_M).floor() as i32;
    let mut bodies = Vec::with_capacity(12);
    for dz in -1..=1 {
        for dx in -1..=1 {
            push_cell_bodies(cell_x + dx, cell_z + dz, seed, &mut bodies);
        }
    }
    let mut best: Option<SkyIslandSample> = None;
    for b in &bodies {
        if let Some(s) = eval_body(b, wx, wz) {
            best = match best {
                None => Some(s),
                Some(prev) => {
                    let has_solid = prev.has_solid || s.has_solid;
                    let (bottom_y, top_y, center_dist01, theme) = if prev.has_solid && !s.has_solid {
                        (prev.bottom_y, prev.top_y, prev.center_dist01, prev.theme)
                    } else if s.has_solid && !prev.has_solid {
                        (s.bottom_y, s.top_y, s.center_dist01, s.theme)
                    } else {
                        (
                            prev.bottom_y.min(s.bottom_y),
                            prev.top_y.max(s.top_y),
                            prev.center_dist01.min(s.center_dist01),
                            if s.top_y >= prev.top_y {
                                s.theme
                            } else {
                                prev.theme
                            },
                        )
                    };
                    let water_y = match (prev.water_y, s.water_y) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    };
                    let waterfall_y_range = match (prev.waterfall_y_range, s.waterfall_y_range) {
                        (Some((a0, a1)), Some((b0, b1))) => Some((a0.min(b0), a1.max(b1))),
                        (a, b) => a.or(b),
                    };
                    let vine_y_range = match (prev.vine_y_range, s.vine_y_range) {
                        (Some((a0, a1)), Some((b0, b1))) => Some((a0.min(b0), a1.max(b1))),
                        (a, b) => a.or(b),
                    };
                    Some(SkyIslandSample {
                        has_solid,
                        bottom_y,
                        top_y,
                        center_dist01,
                        is_core: prev.is_core || s.is_core,
                        theme,
                        water_y,
                        waterfall_y_range,
                        vine_y_range,
                    })
                }
            };
        }
    }
    best
}

/// `[wx0, wx0 + span] × [wz0, wz0 + span]` sütunu herhangi bir uçan adayla kesişiyorsa
/// güvenli `(min_bottom_y, max_top_y)` dikey aralığını döner; yoksa `None`.
pub fn sky_island_column_y_bounds(wx0: f32, wz0: f32, span: f32, seed: u64) -> Option<(f32, f32)> {
    let wx1 = wx0 + span;
    let wz1 = wz0 + span;
    let cx0 = ((wx0 - 240.0) / SKY_CELL_M).floor() as i32;
    let cx1 = ((wx1 + 240.0) / SKY_CELL_M).floor() as i32;
    let cz0 = ((wz0 - 240.0) / SKY_CELL_M).floor() as i32;
    let cz1 = ((wz1 + 240.0) / SKY_CELL_M).floor() as i32;

    let mut bodies = Vec::with_capacity(8);
    let mut out_min = f32::MAX;
    let mut out_max = f32::MIN;
    let mut hit = false;

    for cz in cz0..=cz1 {
        for cx in cx0..=cx1 {
            bodies.clear();
            push_cell_bodies(cx, cz, seed, &mut bodies);
            for b in &bodies {
                let pad = b.radius * 1.28 + 8.0;
                if wx1 >= b.cx - pad
                    && wx0 <= b.cx + pad
                    && wz1 >= b.cz - pad
                    && wz0 <= b.cz + pad
                {
                    let b_min = b.base_y - b.depth * 1.65 - 26.0;
                    let b_max = b.base_y + b.top_dome + 8.0;
                    if b_min < out_min {
                        out_min = b_min;
                    }
                    if b_max > out_max {
                        out_max = b_max;
                    }
                    hit = true;
                }
                if b.has_waterfall {
                    let wf_x = b.cx + b.wf_dir.0 * (b.radius + 1.35);
                    let wf_z = b.cz + b.wf_dir.1 * (b.radius + 1.35);
                    if wx1 >= wf_x - 2.5
                        && wx0 <= wf_x + 2.5
                        && wz1 >= wf_z - 2.5
                        && wz0 <= wf_z + 2.5
                    {
                        let pond_y = b.base_y + b.top_dome * 0.74;
                        let fall_bot = (pond_y - (b.depth * 0.72 + 10.0).clamp(26.0, 46.0))
                            .max(LANDSCAPE_WATER_Y_M + 24.0)
                            - 2.0;
                        let pond_top = pond_y + 1.0;
                        if fall_bot < out_min {
                            out_min = fall_bot;
                        }
                        if pond_top > out_max {
                            out_max = pond_top;
                        }
                        hit = true;
                    }
                }
            }
        }
    }

    if hit {
        Some((out_min, out_max))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::greedy_mesher::greedy_mesh_chunk;
    use crate::terrain_gen::generate_landscape_chunk_ex;

    #[test]
    fn test_spawn_nearby_sky_island_exists_and_has_conical_profile() {
        let seed = 42_1337u64;
        let center = sample_sky_island_at(150.0, 120.0, seed)
            .expect("Spawn yakınındaki gösteri adası var olmalı");
        assert!(center.bottom_y < center.top_y);
        assert!(center.is_core, "Merkezde gökyüzü ankraj çekirdeği olmalı");
        assert!(center.top_y - center.bottom_y > 30.0);

        // Gerçek chunk + greedy mesh üretimi
        let vox_m = 0.5f32;
        let span = 32.0 * vox_m;
        let cx = (150.0 / span).floor() as i32;
        let cy = (center.top_y / span).floor() as i32;
        let cz = (120.0 / span).floor() as i32;
        let chunk = generate_landscape_chunk_ex(cx, cy, cz, vox_m, seed, false, false, false);
        let mesh = greedy_mesh_chunk(&chunk, cy as f32 * span, vox_m);
        assert!(
            !mesh.indices.is_empty(),
            "Uçan ada chunk'ı boş olmayan mesh üretmeli"
        );
    }

    #[test]
    fn test_sky_islands_have_both_below_and_above_cloud_bands() {
        let prev = active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 4, // sonsuz dünya
            ..Default::default()
        });
        let seed = 42_1337u64;
        let mut saw_low = false;
        let mut saw_high = false;
        let mut bodies = Vec::new();
        for cz in -6..=6 {
            for cx in -6..=6 {
                bodies.clear();
                push_cell_bodies(cx, cz, seed, &mut bodies);
                for b in &bodies {
                    if b.base_y < 360.0 {
                        saw_low = true;
                    }
                    if b.base_y > 500.0 {
                        saw_high = true;
                    }
                }
            }
        }
        crate::terrain_noise::set_active_world_gen_config(prev);
        assert!(saw_low, "Bulut altı ada bandı üretilmeli");
        assert!(saw_high, "Bulut üstü ada bandı üretilmeli");
    }

    #[test]
    fn test_spawn_sky_island_has_pond_and_waterfall_water_mesh() {
        let prev = active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 4,
            ..Default::default()
        });
        let seed = 42_1337u64;
        let mut bodies = Vec::new();
        let mut main_opt = None;
        'search: for cz in -8..=8 {
            for cx in -8..=8 {
                bodies.clear();
                push_cell_bodies(cx, cz, seed, &mut bodies);
                if let Some(m) = bodies.iter().find(|b| b.is_main && b.has_waterfall).copied() {
                    main_opt = Some(m);
                    break 'search;
                }
            }
        }
        let main = main_opt.expect("Sonsuz dünyada en az bir şelaleli ada bulunmalı");

        let pond_x = main.cx + main.wf_dir.0 * (main.radius * 0.18);
        let pond_z = main.cz + main.wf_dir.1 * (main.radius * 0.18);
        let pond = sample_sky_island_at(pond_x, pond_z, seed).expect("Gölet noktası bulunmalı");
        assert!(pond.water_y.is_some(), "Şelaleli adada gölet suyu olmalı");

        let wf_x = main.cx + main.wf_dir.0 * (main.radius + 1.35);
        let wf_z = main.cz + main.wf_dir.1 * (main.radius + 1.35);
        let wf = sample_sky_island_at(wf_x, wf_z, seed).expect("Şelale noktası bulunmalı");
        let (fbot, ftop) = wf
            .waterfall_y_range
            .expect("Ada kenarında şelale sütunu olmalı");
        assert!(fbot < ftop);
        assert!(
            ftop - fbot <= 50.0,
            "Şelale uzunluğu 50 m'yi aşmamalı: {}",
            ftop - fbot
        );

        let wf_edge = sample_sky_island_at(wf_x + 1.0, wf_z, seed).expect("Şelale kenar noktası");
        let (ebot, etop) = wf_edge
            .waterfall_y_range
            .expect("Şelale kenarında da su aralığı olmalı");
        assert!(
            ebot > fbot,
            "Şelale dış kenarı merkeze göre daha yukarıda incelerek sönümlenmeli (edge={ebot}, center={fbot}, etop={etop})"
        );

        let vox_m = 0.5f32;
        let span = 32.0 * vox_m;
        let cx = (wf_x / span).floor() as i32;
        let cy = (((fbot + ftop) * 0.5) / span).floor() as i32;
        let cz = (wf_z / span).floor() as i32;
        let chunk = generate_landscape_chunk_ex(cx, cy, cz, vox_m, seed, false, false, false);
        crate::terrain_noise::set_active_world_gen_config(prev);
        let mesh = greedy_mesh_chunk(&chunk, cy as f32 * span, vox_m);
        assert!(
            !mesh.water_indices.is_empty(),
            "Şelale chunk'ı boş olmayan su mesh'i üretmeli"
        );
    }

    #[test]
    fn test_editable_world_get_voxel_and_collision_on_sky_island() {
        let seed = 42_1337u64;
        let world = crate::editable_world::EditableMicroWorld::new(seed);
        let sky = sample_sky_island_at(150.0, 120.0, seed).expect("Gösteri adası bulunmalı");
        assert!(world.is_solid_at(glam::Vec3::new(150.0, sky.top_y - 0.5, 120.0)));
        assert!(!world.is_solid_at(glam::Vec3::new(150.0, sky.top_y + 1.5, 120.0)));
    }

    #[test]
    fn test_sky_islands_generate_multiple_underside_shapes() {
        let prev = active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 4,
            ..Default::default()
        });
        let seed = 42_1337u64;
        let mut saw = [false; 4];
        let mut bodies = Vec::new();
        for cz in -8..=8 {
            for cx in -8..=8 {
                bodies.clear();
                push_cell_bodies(cx, cz, seed, &mut bodies);
                for b in &bodies {
                    let idx = match b.underside {
                        SkyUndersideShape::CragSpire => 0,
                        SkyUndersideShape::LayeredSlab => 1,
                        SkyUndersideShape::TwinFang => 2,
                        SkyUndersideShape::ArchVault => 3,
                    };
                    saw[idx] = true;
                }
            }
        }
        crate::terrain_noise::set_active_world_gen_config(prev);
        assert!(saw.iter().filter(|&&v| v).count() >= 3);
    }

    #[test]
    fn test_spawn_sky_island_has_thermal_updraft_column() {
        let seed = 42_1337u64;
        let mut bodies = Vec::new();
        push_cell_bodies(0, 0, seed, &mut bodies);
        let main = bodies.iter().find(|b| b.is_main).expect("Ana ada olmalı");
        let tx = main.cx - main.wf_dir.0 * (main.radius * 0.95);
        let tz = main.cz - main.wf_dir.1 * (main.radius * 0.95);
        let lift_mid = sample_thermal_updraft(tx, 100.0, tz, seed);
        assert!(lift_mid > 15.0, "Termal sütun kaldırma ivmesi vermeli: {lift_mid}");
        assert_eq!(sample_thermal_updraft(tx + 120.0, 100.0, tz + 120.0, seed), 0.0);
    }

    #[test]
    fn test_layered_slab_underside_is_not_flat_pancake() {
        let prev = active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 4,
            ..Default::default()
        });
        let seed = 42_1337u64;
        let mut bodies = Vec::new();
        let mut slab_opt = None;
        'search: for cz in -8..=8 {
            for cx in -8..=8 {
                bodies.clear();
                push_cell_bodies(cx, cz, seed, &mut bodies);
                if let Some(b) = bodies
                    .iter()
                    .find(|b| b.underside == SkyUndersideShape::LayeredSlab)
                    .copied()
                {
                    slab_opt = Some(b);
                    break 'search;
                }
            }
        }
        let slab = slab_opt.expect("Sonsuz dünyada en az bir LayeredSlab ada bulunmalı");
        let center = sample_sky_island_at(slab.cx, slab.cz, seed).expect("Merkez noktası");
        let mid_ring = [
            (slab.cx + slab.radius * 0.55, slab.cz),
            (slab.cx - slab.radius * 0.55, slab.cz),
            (slab.cx, slab.cz + slab.radius * 0.55),
            (slab.cx, slab.cz - slab.radius * 0.55),
        ];
        let mut max_diff = 0.0f32;
        for (px, pz) in mid_ring {
            if let Some(s) = sample_sky_island_at(px, pz, seed) {
                max_diff = max_diff.max((s.bottom_y - center.bottom_y).abs());
            }
        }
        crate::terrain_noise::set_active_world_gen_config(prev);
        assert!(
            max_diff > 6.0,
            "LayeredSlab alt yüzeyi düz pankek olmamalı; merkez ile orta halka arasındaki fark: {max_diff}"
        );
    }
}
