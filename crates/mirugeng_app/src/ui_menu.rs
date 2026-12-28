//! `Esc` Ayarlar Menüsü ve Debug HUD çizim modülü.

use glam::Vec3;
use mirugeng_render::hud::{HUD_BG, HUD_BORDER, HUD_BTN, HUD_BTN_HOVER, HUD_SHADOW};
use mirugeng_render::{
    DebugHudCanvas, MeshFrameStats, HUD_CYAN, HUD_GOLD, HUD_GREEN, HUD_HEIGHT, HUD_MUTED, HUD_RED,
    HUD_WHITE, HUD_WIDTH,
};

pub use crate::chat::GameMode;

pub const HUD_BADGE_GREEN: u8 = 53;
#[allow(dead_code)]
pub const HUD_BADGE_MUTED: u8 = 54;
pub const HUD_TAB_AMBER: u8 = 55;

pub const MENU_TAB_OYUN: usize = 100;
#[cfg(test)]
pub const MENU_TAB_DUNYA: usize = 103;
pub const MENU_TAB_DEBUG: usize = 104;
pub const MENU_TAB_MAX_ID: usize = MENU_TAB_DEBUG;

pub const DEBUG_SUBTAB_COUNT: u8 = 4;

pub fn menu_tab_count(debug_enabled: bool) -> usize {
    if debug_enabled {
        5
    } else {
        4
    }
}

fn menu_tab_width(debug_enabled: bool) -> i32 {
    let count = menu_tab_count(debug_enabled) as i32;
    (488 - 24 - (count - 1) * 4) / count
}

pub struct MenuViewState<'a> {
    pub tab: u8,
    pub debug_menu_enabled: bool,
    pub debug_subtab: u8,
    pub lod_quality: u8,
    pub render_chunks: u16,
    pub lod_radii: [i32; mirugeng_voxel::LOD_COUNT],
    pub fog_density_mult: f32,
    pub forest_mist_mult: f32,
    pub chunk_drain_per_frame: usize,
    pub forward_shift_ratio: f32,
    pub weather_label: &'a str,
    pub wireframe: bool,
    pub cloud_mode: u32,
    pub gi_quality: u8,
    pub cloud_min_y: f32,
    pub cloud_max_y: f32,
    pub cloud_coverage: f32,
    pub shadows_enabled: bool,
    pub hiz_cull_enabled: bool,
    pub cirrus_enabled: bool,
    pub water_enabled: bool,
    pub greedy_meshing_enabled: bool,
    pub view_mode_label: &'a str,
    pub show_chunk_borders: bool,
    pub fsr_mode: u8,
    pub mirror_bounces: u32,
    pub god_rays_enabled: bool,
    pub bloom_enabled: bool,
    pub auto_exposure_enabled: bool,
    pub dof_mode: u8,
    pub camera_feel_enabled: bool,
    pub visual_style: u8,
    pub path_tracing: bool,
    pub auto_sun: bool,
    pub sun_phase: &'a str,
    pub fly_mode: bool,
    pub windowed_mode: bool,
    pub window_res_label: &'a str,
    pub fps_limit: u32,
    pub save_file_exists: bool,
    pub creative_mode: bool,
    pub world_seed: u64,
    pub build_shape: crate::build_mode::BuildShape,
    pub build_axis: crate::build_mode::BuildAxisMode,
    pub build_size_idx: [usize; 3],
    pub weight_heatmap: bool,
    pub carve_sphere: bool,
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
    pub hovered_idx: Option<usize>,
    pub fps: f32,
    pub cpu_pct: f32,
    pub gpu_pct: Option<u32>,
    pub ram_mb: f32,
    pub vram_mb: f32,
}

#[derive(Clone)]
pub struct BuildPanelView {
    #[allow(dead_code)]
    pub title: String,
    pub extents: String,
    pub cost: String,
    #[allow(dead_code)]
    pub status: String,
    pub invalid: bool,
    pub warning: bool,
    pub shape: crate::build_mode::BuildShape,
}

pub struct HudViewState<'a> {
    pub seed: u64,
    pub fps: f32,
    pub fps_history: &'a [f32; 96],
    pub fps_hist_idx: usize,
    pub frame_ms: f32,
    pub extent_w: u32,
    pub extent_h: u32,
    pub pos: Vec3,
    pub mode_label: &'a str,
    pub stats: MeshFrameStats,
    pub stream_visible_pending: usize,
    pub stream_unseen_pending: usize,
    pub frustum_frozen: bool,
    pub cpu_pct: f32,
    pub gpu_pct: Option<u32>,
    pub ram_mb: f32,
    pub hw_vram_mb: Option<f32>,
    pub sun_angle: f32,
    pub day_count: u32,
    pub time_scale: f32,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub ground_y: f32,
    pub holding_body: bool,
    pub held_voxels: Option<usize>,
    pub held_mass_kg: Option<f32>,
    pub held_mat_label: Option<&'a str>,
    pub build_hud_label: Option<&'a str>,
    pub build_hud_invalid: bool,
    pub build_panel: Option<BuildPanelView>,
    pub debug_lod_colors: bool,
    pub show_chunk_borders: bool,
    pub edited_delta_chunks: usize,
    pub loaded_edited_chunks: usize,
    pub pending_gpu_uploads: usize,
    pub creative_mode: bool,
}

pub fn menu_row_count(tab: u8, debug_subtab: u8) -> usize {
    match tab {
        0 => 7, // OYUN
        1 => 12, // GORUNTU (12 satir, varsayilan butonu dahil)
        2 => 6, // SES
        3 => 6, // DUNYA
        4 => match debug_subtab % DEBUG_SUBTAB_COUNT {
            0 => 12, // DEBUG > RENDER (row 0 = subtab switch + 11 rows incl. wireframe)
            1 => 12, // DEBUG > LOD/AKIS (row 0 + CHUNK MESAFESI + L0..L7 + HIZ + ON KAYDIRMA)
            2 => 9,  // DEBUG > ATMOSFER (row 0 + 8 rows)
            _ => 11, // DEBUG > INSA (row 0 + 10 rows)
        },
        _ => 7,
    }
}

pub fn menu_hit_test(
    px: f32,
    py: f32,
    ext_w: u32,
    ext_h: u32,
    tab: u8,
    debug_enabled: bool,
    debug_subtab: u8,
) -> Option<usize> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    if !(24..488).contains(&lx) {
        return None;
    }
    let tab_count = menu_tab_count(debug_enabled);
    // Üst sekme çubuğu (y = 58..82): 4 ana sekme (+ açıksa 5. DEBUG sekmesi)
    if (58..82).contains(&ly) {
        let tab_w = menu_tab_width(debug_enabled);
        let stride = tab_w + 4;
        let rel = lx - 24;
        let t = (rel / stride).clamp(0, tab_count as i32 - 1);
        if rel - t * stride < tab_w {
            return Some(MENU_TAB_OYUN + t as usize);
        }
        return None;
    }
    for i in 0..menu_row_count(tab, debug_subtab) {
        let y0 = 88 + i as i32 * 32;
        if ly >= y0 && ly < y0 + 28 {
            return Some(i);
        }
    }
    None
}

pub const CHUNK_DIST_MIN: u16 = 4;
pub const CHUNK_DIST_MAX: u16 = 256;
pub const CHUNK_DIST_STEP: u16 = 4;
pub const CHUNK_DIST_BAR_X: i32 = 148;
pub const CHUNK_DIST_BAR_Y: i32 = 127;
pub const CHUNK_DIST_BAR_W: i32 = 244;
pub const CHUNK_DIST_BAR_H: i32 = 14;

/// `DEBUG -> LOD/AKIS` satır 1 (`CHUNK MESAFESI`) sürgü çubuğu üzerindeki piksel konumunu
/// `4..=256` aralığında `4` adımlı chunk mesafesine çevirir. Bar dışındaysa `None` döner.
pub fn chunk_dist_from_bar_hit(px: f32, py: f32, ext_w: u32, ext_h: u32, ignore_y: bool) -> Option<u16> {
    let ox = (ext_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (ext_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = px as i32 - ox;
    let ly = py as i32 - oy;
    if !ignore_y {
        let y0 = 88 + 32;
        if !(ly >= y0 && ly < y0 + 28) || !(lx >= CHUNK_DIST_BAR_X - 4 && lx <= CHUNK_DIST_BAR_X + CHUNK_DIST_BAR_W + 4) {
            return None;
        }
    }
    let t = ((lx - CHUNK_DIST_BAR_X) as f32 / CHUNK_DIST_BAR_W as f32).clamp(0.0, 1.0);
    let raw = CHUNK_DIST_MIN as f32 + t * (CHUNK_DIST_MAX - CHUNK_DIST_MIN) as f32;
    let snapped = ((raw / CHUNK_DIST_STEP as f32).round() as u16)
        .saturating_mul(CHUNK_DIST_STEP)
        .clamp(CHUNK_DIST_MIN, CHUNK_DIST_MAX);
    Some(snapped)
}

fn format_chunk_dist_short(chunks: u16) -> String {
    if chunks >= CHUNK_DIST_MAX {
        format!("{chunks} (MAX)")
    } else {
        let m = chunks as f32 * 16.0;
        if m >= 1000.0 {
            format!("{chunks} ({:.1}KM)", m / 1000.0)
        } else {
            format!("{chunks} ({:.0}M)", m)
        }
    }
}

fn draw_chunk_dist_bar(canvas: &mut DebugHudCanvas, chunks: u16, hovered: bool) {
    let y0 = 88 + 32; // row 1
    let bg = if hovered {
        crate::ui_menu::HUD_BTN_HOVER
    } else {
        crate::ui_menu::HUD_BTN
    };
    let border = if hovered { HUD_GOLD } else { crate::ui_menu::HUD_BORDER };
    canvas.fill_rect(24, y0, 464, 28, bg);
    canvas.draw_rect_border(24, y0, 464, 28, 1, border);
    canvas.draw_text_at(34, y0 + 10, "CHUNK MESAFESI", HUD_WHITE, 1);

    let bx = CHUNK_DIST_BAR_X as usize;
    let by = CHUNK_DIST_BAR_Y as usize;
    let bw = CHUNK_DIST_BAR_W as usize;
    let bh = CHUNK_DIST_BAR_H as usize;
    canvas.fill_rect(bx, by, bw, bh, crate::ui_menu::HUD_SHADOW);
    canvas.draw_rect_border(bx, by, bw, bh, 1, border);

    let c = chunks.clamp(CHUNK_DIST_MIN, CHUNK_DIST_MAX);
    let t = (c - CHUNK_DIST_MIN) as f32 / (CHUNK_DIST_MAX - CHUNK_DIST_MIN) as f32;
    let fill_w = ((bw.saturating_sub(2)) as f32 * t).round() as usize;
    let fill_col = if c <= 32 {
        HUD_CYAN
    } else if c <= 128 {
        HUD_GREEN
    } else {
        HUD_GOLD
    };
    if fill_w > 0 {
        canvas.fill_rect(bx + 1, by + 1, fill_w.min(bw - 2), bh - 2, fill_col);
    }
    let knob_x = (bx + 1 + fill_w).min(bx + bw - 4);
    canvas.fill_rect(knob_x, by.saturating_sub(1), 3, bh + 2, HUD_WHITE);

    let lbl = format_chunk_dist_short(c);
    let lx = 480usize.saturating_sub(lbl.chars().count() * 6);
    canvas.draw_text_at(lx, y0 + 10, &lbl, fill_col, 1);
}

fn draw_menu_rows(
    canvas: &mut DebugHudCanvas,
    rows: &[(&str, Option<(&str, u8)>, u8)],
    hovered: Option<usize>,
) {
    for (i, (label, val, col)) in rows.iter().enumerate() {
        let y0 = 88 + i * 32;
        canvas.draw_button(24, y0, 464, 28, label, *val, hovered == Some(i), *col);
    }
}

fn format_lod_range_label(lod: usize, r: i32) -> String {
    let vox_m = mirugeng_voxel::LOD_VOXEL_M[lod.min(mirugeng_voxel::LOD_COUNT - 1)];
    let span = 32.0 * vox_m;
    let meters = (r as f32 + 0.5) * 2.0 * span;
    if meters >= 1000.0 {
        format!("R:{} (~{:.1}KM)", r, meters / 1000.0)
    } else {
        format!("R:{} (~{:.0}M)", r, meters)
    }
}

pub fn draw_pause_menu(canvas: &mut DebugHudCanvas, st: &MenuViewState<'_>) {
    let gpu_s = st
        .gpu_pct
        .map(|g| format!("{g}%"))
        .unwrap_or_else(|| "N/A".to_string());
    let sys_sub = if st.debug_menu_enabled {
        format!(
            "FPS:{:.0} | CPU:{:.0}% | GPU:{} | RAM:{:.0}MB | VRAM:{:.0}MB",
            st.fps, st.cpu_pct, gpu_s, st.ram_mb, st.vram_mb
        )
    } else {
        format!(
            "FPS:{:.0} | MOD:{} | TOHUM:{}",
            st.fps,
            if st.creative_mode { "CREATIVE" } else { "SURVIVAL" },
            st.world_seed
        )
    };
    canvas.draw_panel_frame("MIRUGENG AYARLAR", Some(&sys_sub));

    // 4 sade ana sekme: OYUN | GORUNTU | SES | DUNYA (+ aciksa DEBUG)
    let tab_defs: [(&str, u8); 5] = [
        ("OYUN", 0u8),
        ("GORUNTU", 1u8),
        ("SES", 2u8),
        ("DUNYA", 3u8),
        ("DEBUG", 4u8),
    ];
    let visible_tabs = menu_tab_count(st.debug_menu_enabled);
    let tab_w = menu_tab_width(st.debug_menu_enabled) as usize;
    for (ti, &(t_lbl, t_id)) in tab_defs[..visible_tabs].iter().enumerate() {
        let x0 = 24 + ti * (tab_w + 4);
        let active = st.tab == t_id;
        let hovered = st.hovered_idx == Some(MENU_TAB_OYUN + ti);
        let col = if active {
            if t_id == 4 { HUD_GOLD } else { HUD_CYAN }
        } else {
            HUD_WHITE
        };
        canvas.draw_button(x0, 58, tab_w, 24, t_lbl, None, active || hovered, col);
        if active {
            canvas.fill_rect(x0 + 2, 80, tab_w.saturating_sub(4), 2, if t_id == 4 { HUD_GOLD } else { HUD_TAB_AMBER });
        }
    }

    let on_off = |b: bool, on_col: u8, off_col: u8| -> (&'static str, u8) {
        if b {
            ("ACIK", on_col)
        } else {
            ("KAPALI", off_col)
        }
    };

    if st.tab == 1 {
        let screen_val = if st.windowed_mode {
            ("PENCERE", HUD_CYAN)
        } else {
            ("TAM EKRAN", HUD_GREEN)
        };
        let lod_q_val = match st.lod_quality {
            0 => ("DUSUK", HUD_CYAN),
            1 => ("ORTA", HUD_GOLD),
            2 => ("YUKSEK", HUD_GREEN),
            _ => ("COK YUKSEK", HUD_GOLD),
        };
        let fsr_val = match st.fsr_mode {
            1 => ("KALITE 77%", HUD_GREEN),
            2 => ("DENGELI 67%", HUD_GOLD),
            3 => ("PERF 59%", HUD_CYAN),
            _ => ("KAPALI", HUD_MUTED),
        };
        let csm_val = on_off(st.shadows_enabled, HUD_GREEN, HUD_RED);
        let gi_val = match st.gi_quality {
            3 => ("YUKSEK", HUD_GREEN),
            2 => ("ORTA", HUD_GOLD),
            1 => ("DUSUK", HUD_CYAN),
            _ => ("KAPALI", HUD_RED),
        };
        let cld_val = match st.cloud_mode {
            3 => ("YUKSEK", HUD_GREEN),
            2 => ("ORTA", HUD_GOLD),
            1 => ("DUSUK", HUD_CYAN),
            _ => ("KAPALI", HUD_RED),
        };
        let fps_val = if st.fps_limit == 60 {
            ("60 FPS", HUD_CYAN)
        } else {
            ("SINIRSIZ", HUD_GREEN)
        };
        let dof_val = match st.dof_mode {
            1 => ("HAFIF", HUD_CYAN),
            2 => ("ORTA", HUD_GOLD),
            _ => ("KAPALI", HUD_MUTED),
        };
        let feel_val = on_off(st.camera_feel_enabled, HUD_GREEN, HUD_RED);
        let style_val = match st.visual_style {
            1 => ("MASALSI", HUD_GOLD),
            _ => ("DOGAL", HUD_CYAN),
        };
        let rows: [(&str, Option<(&str, u8)>, u8); 12] = [
            ("EKRAN MODU (F11)", Some(screen_val), HUD_WHITE),
            ("COZUNURLUK", Some((st.window_res_label, HUD_GOLD)), HUD_WHITE),
            ("GORUS KALITESI (LOD)", Some(lod_q_val), HUD_WHITE),
            ("FSR OLCEKLEME", Some(fsr_val), HUD_WHITE),
            ("GOLGELER (CSM)", Some(csm_val), HUD_WHITE),
            ("GLOBAL AYDINLATMA (GI)", Some(gi_val), HUD_WHITE),
            ("BULUTLAR (F5)", Some(cld_val), HUD_WHITE),
            ("FPS LIMITI", Some(fps_val), HUD_WHITE),
            ("ALAN DERINLIGI (DOF)", Some(dof_val), HUD_WHITE),
            ("KAMERA HISSI", Some(feel_val), HUD_WHITE),
            ("GORSEL STIL", Some(style_val), HUD_WHITE),
            ("GORUNTU VARSAYILANI", None, HUD_GOLD),
        ];
        draw_menu_rows(canvas, &rows, st.hovered_idx);
    } else if st.tab == 2 {
        let master_pct = format!("{}%", (st.master_volume * 100.0).round() as i32);
        let sfx_pct = format!("{}%", (st.sfx_volume * 100.0).round() as i32);
        let amb_pct = format!("{}%", (st.ambience_volume * 100.0).round() as i32);
        let mute_val = if st.master_volume <= 0.001 {
            ("SESSIZ", HUD_RED)
        } else {
            ("ACIK", HUD_GREEN)
        };
        let rows: [(&str, Option<(&str, u8)>, u8); 6] = [
            (
                "ANA SES (MASTER)",
                Some((&master_pct, if st.master_volume > 0.01 { HUD_GREEN } else { HUD_RED })),
                HUD_WHITE,
            ),
            (
                "EFEKT SESI (SFX)",
                Some((&sfx_pct, if st.sfx_volume > 0.01 { HUD_CYAN } else { HUD_RED })),
                HUD_WHITE,
            ),
            (
                "ORTAM SESI",
                Some((&amb_pct, if st.ambience_volume > 0.01 { HUD_GOLD } else { HUD_RED })),
                HUD_WHITE,
            ),
            ("SES DURUMU", Some(mute_val), HUD_WHITE),
            ("SESI SIFIRLA", None, HUD_GOLD),
            ("OYUNA DEVAM ET (ESC)", None, HUD_GREEN),
        ];
        draw_menu_rows(canvas, &rows, st.hovered_idx);
    } else if st.tab == 3 {
        let file_val = if st.save_file_exists {
            ("VAR", HUD_GREEN)
        } else {
            ("YOK", HUD_MUTED)
        };
        let fly_val = on_off(st.fly_mode, HUD_GREEN, HUD_WHITE);
        let rows: [(&str, Option<(&str, u8)>, u8); 6] = [
            ("DUNYAYI KAYDET", Some(file_val), HUD_WHITE),
            ("SON KAYDI YUKLE", Some(("YUKLE", HUD_GOLD)), HUD_WHITE),
            ("DUNYA YONETICISI (F4)", Some(("AC", HUD_CYAN)), HUD_WHITE),
            ("YENI RASTGELE ADA", Some(("SIFIRLA", HUD_GOLD)), HUD_WHITE),
            ("UCUS MODU (CREATIVE)", Some(fly_val), HUD_WHITE),
            ("OYUNA DEVAM ET (ESC)", None, HUD_GREEN),
        ];
        draw_menu_rows(canvas, &rows, st.hovered_idx);
    } else if st.tab == 4 {
        let sub = st.debug_subtab % DEBUG_SUBTAB_COUNT;
        let sub_label = match sub {
            0 => "< RENDER >",
            1 => "< LOD/AKIS >",
            2 => "< ATMOSFER >",
            _ => "< INSA >",
        };
        if sub == 0 {
            let water_val = on_off(st.water_enabled, HUD_GREEN, HUD_RED);
            let greedy_val = on_off(st.greedy_meshing_enabled, HUD_GREEN, HUD_RED);
            let hiz_val = on_off(st.hiz_cull_enabled, HUD_GREEN, HUD_RED);
            let heat_val = on_off(st.weight_heatmap, HUD_GREEN, HUD_RED);
            let chk_val = on_off(st.show_chunk_borders, HUD_CYAN, HUD_WHITE);
            let huzme_val = on_off(st.god_rays_enabled, HUD_GREEN, HUD_RED);
            let bloom_val = on_off(st.bloom_enabled, HUD_GREEN, HUD_RED);
            let poz_val = on_off(st.auto_exposure_enabled, HUD_GREEN, HUD_RED);
            let pt_val = on_off(st.path_tracing, HUD_GREEN, HUD_RED);
            let wire_val = on_off(st.wireframe, HUD_GOLD, HUD_WHITE);
            let rows: [(&str, Option<(&str, u8)>, u8); 12] = [
                ("DEBUG KATEGORISI", Some((sub_label, HUD_GOLD)), HUD_CYAN),
                ("SU YUZEYI", Some(water_val), HUD_WHITE),
                ("GREEDY MESHING", Some(greedy_val), HUD_WHITE),
                ("GPU HI-Z CULLING", Some(hiz_val), HUD_WHITE),
                ("AGIRLIK/SICAKLIK HARITASI", Some(heat_val), HUD_WHITE),
                ("GORUNUM RENGI", Some((st.view_mode_label, HUD_GOLD)), HUD_WHITE),
                ("CHUNK SINIRI", Some(chk_val), HUD_WHITE),
                ("ISIK HUZMESI", Some(huzme_val), HUD_WHITE),
                ("BLOOM", Some(bloom_val), HUD_WHITE),
                ("OTO POZLAMA", Some(poz_val), HUD_WHITE),
                ("PATH TRACING (P)", Some(pt_val), HUD_WHITE),
                ("TELKAFES (WIREFRAME)", Some(wire_val), HUD_WHITE),
            ];
            draw_menu_rows(canvas, &rows, st.hovered_idx);
        } else if sub == 1 {
            let chunk_dist_lbl = format_chunk_dist_short(st.render_chunks);
            let l0 = format_lod_range_label(0, st.lod_radii[0]);
            let l1 = format_lod_range_label(1, st.lod_radii[1]);
            let l2 = format_lod_range_label(2, st.lod_radii[2]);
            let l3 = format_lod_range_label(3, st.lod_radii[3]);
            let l4 = format_lod_range_label(4, st.lod_radii[4]);
            let l5 = format_lod_range_label(5, st.lod_radii[5]);
            let l6 = format_lod_range_label(6, st.lod_radii[6]);
            let l7 = format_lod_range_label(7, st.lod_radii[7]);
            let chunk_spd = format!("{} / KARE", st.chunk_drain_per_frame);
            let shift_pct = format!("{}%", (st.forward_shift_ratio * 100.0).round() as i32);
            let rows: [(&str, Option<(&str, u8)>, u8); 12] = [
                ("DEBUG KATEGORISI", Some((sub_label, HUD_GOLD)), HUD_CYAN),
                ("CHUNK MESAFESI", Some((&chunk_dist_lbl, HUD_GOLD)), HUD_WHITE),
                ("L0 (6.25CM MIKRO)", Some((&l0, HUD_CYAN)), HUD_WHITE),
                ("L1 (12.5CM COK YAKIN)", Some((&l1, HUD_CYAN)), HUD_WHITE),
                ("L2 (25CM YAKIN)", Some((&l2, HUD_GREEN)), HUD_WHITE),
                ("L3 (50CM ORTA)", Some((&l3, HUD_GREEN)), HUD_WHITE),
                ("L4 (1.0M GENIS)", Some((&l4, HUD_GREEN)), HUD_WHITE),
                ("L5 (2.0M UZAK)", Some((&l5, HUD_GOLD)), HUD_WHITE),
                ("L6 (4.0M COK UZAK)", Some((&l6, HUD_GOLD)), HUD_WHITE),
                ("L7 (8.0M UFUK)", Some((&l7, HUD_GOLD)), HUD_WHITE),
                ("CHUNK HIZI", Some((&chunk_spd, HUD_GOLD)), HUD_WHITE),
                ("CHUNK ON KAYDIRMA", Some((&shift_pct, HUD_CYAN)), HUD_WHITE),
            ];
            draw_menu_rows(canvas, &rows, st.hovered_idx);
            draw_chunk_dist_bar(canvas, st.render_chunks, st.hovered_idx == Some(1));
        } else if sub == 2 {
            let min_y_str = format!("{} M", st.cloud_min_y.round() as i32);
            let max_y_str = format!("{} M", st.cloud_max_y.round() as i32);
            let cov_str = format!("{}%", (st.cloud_coverage * 100.0).round() as i32);
            let cir_val = on_off(st.cirrus_enabled, HUD_GREEN, HUD_RED);
            let fog_pct = format!("{}%", (st.fog_density_mult * 100.0).round() as i32);
            let mist_pct = format!("{}%", (st.forest_mist_mult * 100.0).round() as i32);
            let mirror_s = format!("{}", st.mirror_bounces);
            let rows: [(&str, Option<(&str, u8)>, u8); 9] = [
                ("DEBUG KATEGORISI", Some((sub_label, HUD_GOLD)), HUD_CYAN),
                ("BULUT TABANI (Y)", Some((&min_y_str, HUD_CYAN)), HUD_WHITE),
                ("BULUT TAVANI (Y)", Some((&max_y_str, HUD_CYAN)), HUD_WHITE),
                ("BULUT ORTUSU", Some((&cov_str, HUD_GOLD)), HUD_WHITE),
                ("SIRUS BULUT (9-10KM)", Some(cir_val), HUD_WHITE),
                ("HAVA DURUMU (F8)", Some((st.weather_label, HUD_GOLD)), HUD_WHITE),
                ("SIS YOGUNLUGU", Some((&fog_pct, HUD_CYAN)), HUD_WHITE),
                ("ORMAN PUSU", Some((&mist_pct, HUD_GREEN)), HUD_WHITE),
                ("AYNA SEKME", Some((&mirror_s, HUD_CYAN)), HUD_WHITE),
            ];
            draw_menu_rows(canvas, &rows, st.hovered_idx);
        } else {
            let max_i = crate::CARVE_BOX_SIZES_M.len().saturating_sub(1);
            let sx = format!("{:.2}M", crate::CARVE_BOX_SIZES_M[st.build_size_idx[0].min(max_i)]);
            let sy = format!("{:.2}M", crate::CARVE_BOX_SIZES_M[st.build_size_idx[1].min(max_i)]);
            let sz = format!("{:.2}M", crate::CARVE_BOX_SIZES_M[st.build_size_idx[2].min(max_i)]);
            let shp = st.build_shape.label();
            let axs = st.build_axis.label();
            let carve_s = if st.carve_sphere { "KURE" } else { "KUP" };
            let rows: [(&str, Option<(&str, u8)>, u8); 11] = [
                ("DEBUG KATEGORISI", Some((sub_label, HUD_GOLD)), HUD_CYAN),
                ("SEKIL", Some((shp, HUD_CYAN)), HUD_WHITE),
                ("EKSEN MODU", Some((axs, HUD_CYAN)), HUD_WHITE),
                ("BOYUT X", Some((&sx, HUD_GOLD)), HUD_WHITE),
                ("BOYUT Y", Some((&sy, HUD_GOLD)), HUD_WHITE),
                ("BOYUT Z", Some((&sz, HUD_GOLD)), HUD_WHITE),
                ("TUM BOYUTLARI DEGISTIR", None, HUD_GOLD),
                ("SON INSA HAMLESINI GERI AL", None, HUD_GOLD),
                ("GERI ALINANI ILERI AL", None, HUD_GREEN),
                ("BEKLEYEN SECIMI IPTAL ET", None, HUD_CYAN),
                ("KIRMA SEKLI", Some((carve_s, HUD_CYAN)), HUD_WHITE),
            ];
            draw_menu_rows(canvas, &rows, st.hovered_idx);
        }
    } else {
        let mode_val = if st.creative_mode {
            ("CREATIVE", HUD_GOLD)
        } else {
            ("SURVIVAL", HUD_GREEN)
        };
        let auto_val = on_off(st.auto_sun, HUD_GREEN, HUD_WHITE);
        let dbg_val = on_off(st.debug_menu_enabled, HUD_GOLD, HUD_MUTED);
        let items: [(&str, Option<(&str, u8)>, u8); 7] = [
            ("OYUNA DEVAM ET (ESC)", None, HUD_GREEN),
            ("OYUN MODU", Some(mode_val), HUD_WHITE),
            ("GUN/GECE DONGUSU", Some(auto_val), HUD_WHITE),
            ("GUNUN SAATI", Some((st.sun_phase, HUD_GOLD)), HUD_WHITE),
            ("DETAYLI DEBUG MENUSU", Some(dbg_val), HUD_WHITE),
            ("AYARLARI KAYDET", Some(("CFG", HUD_CYAN)), HUD_WHITE),
            ("OYUNDAN CIK", None, HUD_RED),
        ];
        draw_menu_rows(canvas, &items, st.hovered_idx);
    }

    canvas.fill_rect(24, 446, 464, 1, HUD_SHADOW);
    canvas.draw_text_at(
        24,
        458,
        "SOL/SAG TIK:DEGISTIR | ESC:KAPAT | AYARLAR OTOMATIK KAYDEDILIR",
        HUD_MUTED,
        1,
    );
}

fn draw_build_shape_icon(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    size: usize,
    shape: crate::build_mode::BuildShape,
    color: u8,
) {
    canvas.fill_rect(x, y, size, size, HUD_BG);
    canvas.draw_rect_border(x, y, size, size, 1, HUD_BORDER);
    match shape {
        crate::build_mode::BuildShape::Box => {
            canvas.fill_rect(x + 6, y + 6, size - 12, size - 12, color);
            canvas.draw_rect_border(x + 6, y + 6, size - 12, size - 12, 1, HUD_WHITE);
        }
        crate::build_mode::BuildShape::Sphere => {
            let r = (size as f32 - 5.0) * 0.5;
            let c = (size as f32) * 0.5 - 0.5;
            for py in 0..size {
                for px in 0..size {
                    let dx = px as f32 - c;
                    let dy = py as f32 - c;
                    let d = (dx * dx + dy * dy).sqrt();
                    if (d - r).abs() <= 1.7 {
                        canvas.set_pixel(x + px, y + py, color);
                    }
                }
            }
        }
        crate::build_mode::BuildShape::HollowBox => {
            canvas.draw_rect_border(x + 6, y + 6, size - 12, size - 12, 3, color);
            canvas.draw_rect_border(x + 6, y + 6, size - 12, size - 12, 1, HUD_WHITE);
        }
        crate::build_mode::BuildShape::Ramp => {
            let steps = 6usize;
            let sw = (size - 8) / steps;
            for i in 0..steps {
                let h = ((i + 1) * (size - 8)) / steps;
                let bx = x + 4 + i * sw;
                let by = y + 4 + (size - 8 - h);
                canvas.fill_rect(bx, by, sw.saturating_sub(1).max(1), h, color);
            }
        }
        crate::build_mode::BuildShape::Cylinder => {
            let rx = (size as f32 - 10.0) * 0.5;
            let cx = (size as f32) * 0.5 - 0.5;
            let top_y = 6usize;
            let bot_y = size.saturating_sub(7);
            canvas.fill_rect(x + 6, y + top_y + 2, size - 12, bot_y - top_y - 2, color);
            for px in 5..(size - 5) {
                let dx = (px as f32 - cx) / rx.max(1.0);
                if dx * dx <= 1.0 {
                    let dy = ((1.0 - dx * dx).sqrt() * 2.5).round() as isize;
                    canvas.set_pixel(x + px, (y as isize + top_y as isize - dy).max(0) as usize, HUD_WHITE);
                    canvas.set_pixel(x + px, (y as isize + top_y as isize + dy).max(0) as usize, HUD_WHITE);
                    canvas.set_pixel(x + px, (y as isize + bot_y as isize + dy).max(0) as usize, HUD_WHITE);
                }
            }
        }
        crate::build_mode::BuildShape::HollowCylinder => {
            let rx = (size as f32 - 10.0) * 0.5;
            let irx = (rx - 4.0).max(2.0);
            let cx = (size as f32) * 0.5 - 0.5;
            let top_y = 7usize;
            let bot_y = size.saturating_sub(7);
            // Side walls
            canvas.fill_rect(x + 6, y + top_y + 2, 4, bot_y - top_y - 2, color);
            canvas.fill_rect(x + size - 10, y + top_y + 2, 4, bot_y - top_y - 2, color);
            // Outer top/bottom rims
            for px in 5..(size - 5) {
                let dx = (px as f32 - cx) / rx.max(1.0);
                if dx * dx <= 1.0 {
                    let dy = ((1.0 - dx * dx).sqrt() * 3.0).round() as isize;
                    canvas.set_pixel(x + px, (y as isize + top_y as isize - dy).max(0) as usize, HUD_WHITE);
                    canvas.set_pixel(x + px, (y as isize + top_y as isize + dy).max(0) as usize, color);
                    canvas.set_pixel(x + px, (y as isize + bot_y as isize + dy).max(0) as usize, HUD_WHITE);
                }
                let idx = (px as f32 - cx) / irx;
                if idx * idx <= 1.0 {
                    let idy = ((1.0 - idx * idx).sqrt() * 1.6).round() as isize;
                    canvas.set_pixel(x + px, (y as isize + top_y as isize - idy).max(0) as usize, HUD_WHITE);
                    canvas.set_pixel(x + px, (y as isize + top_y as isize + idy).max(0) as usize, HUD_WHITE);
                }
            }
        }
        crate::build_mode::BuildShape::Cone => {
            let cx = (size as f32) * 0.5 - 0.5;
            let top_y = 5usize;
            let bot_y = size.saturating_sub(8);
            let h = (bot_y - top_y).max(1) as f32;
            let max_rx = (size as f32 - 12.0) * 0.5;
            for py in top_y..=bot_y {
                let t = (py - top_y) as f32 / h;
                let half_w = (t * max_rx).round() as isize;
                let x0 = (cx - half_w as f32).round().max(3.0) as usize;
                let x1 = (cx + half_w as f32).round().min((size - 4) as f32) as usize;
                if x1 >= x0 {
                    canvas.fill_rect(x + x0, y + py, x1 - x0 + 1, 1, color);
                    canvas.set_pixel(x + x0, y + py, HUD_WHITE);
                    canvas.set_pixel(x + x1, y + py, HUD_WHITE);
                }
            }
            for px in 5..(size - 5) {
                let dx = (px as f32 - cx) / max_rx.max(1.0);
                if dx * dx <= 1.0 {
                    let dy = ((1.0 - dx * dx).sqrt() * 2.5).round() as isize;
                    canvas.set_pixel(x + px, (y as isize + bot_y as isize + dy).max(0) as usize, HUD_WHITE);
                }
            }
        }
    }
}

pub fn world_layer_label(msl_y: f64) -> &'static str {
    if msl_y < -12.0 {
        "YER ALTI"
    } else if msl_y >= 180.0 {
        "GOKYUZU"
    } else {
        "YERYUZU"
    }
}

pub fn draw_debug_hud(canvas: &mut DebugHudCanvas, h: &HudViewState<'_>) {
    let frz_tag = if h.frustum_frozen { " [FRZ]" } else { "" };
    let fps_col = if h.fps >= 55.0 {
        HUD_GREEN
    } else if h.fps >= 35.0 {
        HUD_GOLD
    } else {
        HUD_RED
    };
    let gpu_ms_col = if h.stats.gpu_ms_total < 14.0 {
        HUD_GREEN
    } else if h.stats.gpu_ms_total < 22.0 {
        HUD_GOLD
    } else {
        HUD_RED
    };
    let cpu_col = if h.cpu_pct >= 90.0 {
        HUD_RED
    } else if h.cpu_pct >= 70.0 {
        HUD_GOLD
    } else {
        HUD_GREEN
    };
    let gpu_pct_col = match h.gpu_pct {
        Some(g) if g >= 95 => HUD_RED,
        Some(g) if g >= 75 => HUD_GOLD,
        Some(_) => HUD_GREEN,
        None => HUD_MUTED,
    };
    let pending_col = match h.stream_visible_pending {
        0 => HUD_GREEN,
        1..=60 => HUD_GOLD,
        _ => HUD_RED,
    };
    let gpu_up_col = if h.pending_gpu_uploads == 0 {
        HUD_GREEN
    } else {
        HUD_GOLD
    };

    // Sol üst — Kompakt Grup 1: Motor, FPS ve GPU süresi
    let fps_val_s = format!("{:.0} FPS", h.fps);
    let frame_ms_s = format!(" ({:.1}MS)", h.frame_ms);
    let gpu_ms_s = format!("{:.1}MS", h.stats.gpu_ms_total);

    // Sol üst — Kompakt Grup 2: Konum, bakış yönü, blok ve yükseklik
    let bx = (h.pos.x / 0.0625).floor() as i64;
    let by = (h.pos.y / 0.0625).floor() as i64;
    let bz = (h.pos.z / 0.0625).floor() as i64;
    let yaw_norm = h.yaw_deg.rem_euclid(360.0);
    let dir_lbl = if !(45.0..315.0).contains(&yaw_norm) {
        "DOGU"
    } else if yaw_norm < 135.0 {
        "GUNEY"
    } else if yaw_norm < 225.0 {
        "BATI"
    } else {
        "KUZEY"
    };
    let gnd_msl = h.ground_y - mirugeng_voxel::LANDSCAPE_WATER_Y_M;
    let above_gnd = (h.pos.y - h.ground_y).max(0.0);
    let xyz_s = format!(
        "{:.1} {:.1} {:.1}",
        h.pos.x,
        h.pos.y - mirugeng_voxel::LANDSCAPE_WATER_Y_M,
        h.pos.z
    );
    let yaw_s = format!("{:.0}", h.yaw_deg);
    let pitch_s = format!("{:.0}", h.pitch_deg);
    let blk_s = format!("{} {} {}", bx, by, bz);
    let gnd_s = format!("{:+.1}M", gnd_msl);
    let agl_s = format!("{:.1}M", above_gnd);

    // Sol üst — Kompakt Grup 3: Saat ve hareket modu
    let total_hours = ((h.sun_angle / std::f32::consts::TAU) * 24.0 + 6.0).rem_euclid(24.0);
    let hh = total_hours.floor() as u32 % 24;
    let mm = ((total_hours.fract()) * 60.0).floor() as u32 % 60;
    let period = match hh {
        5..=7 => "SAFAK",
        8..=11 => "SABAH",
        12..=15 => "OGLE",
        16..=18 => "IKINDI",
        19..=20 => "AKSAM",
        _ => "GECE",
    };
    let msl_y = (h.pos.y - mirugeng_voxel::LANDSCAPE_WATER_Y_M) as f64;
    let layer_lbl = world_layer_label(msl_y);
    let layer_col = match layer_lbl {
        "YER ALTI" => HUD_GOLD,
        "GOKYUZU" => HUD_CYAN,
        _ => HUD_GREEN,
    };
    let time_s = format!("{:02}:{:02} {} ({:.0}X)", hh, mm, period, h.time_scale);

    // Sağ üst — Kompakt Grup 1: Bellek ve donanım
    let gpu_pct_str = h
        .gpu_pct
        .map(|g| format!("{g}%"))
        .unwrap_or_else(|| "-".to_string());
    let vram_mb = h.hw_vram_mb.unwrap_or(h.stats.vram_total_mb);
    let ram_s = format!("{:.0}MB", h.ram_mb);
    let cpu_s = format!("{:.0}%", h.cpu_pct);
    let vram_s = if vram_mb >= 1024.0 {
        format!("{:.2}GB", vram_mb / 1024.0)
    } else {
        format!("{:.0}MB", vram_mb)
    };

    // Sağ üst — Kompakt Grup 2: Voxel, chunk, üçgen ve akış kuyruğu
    let fmt_voxels = |n: u64| -> String {
        if n >= 1_000_000 {
            format!("{:.2}M", n as f64 / 1_000_000.0)
        } else if n >= 1_000 {
            format!("{:.1}K", n as f64 / 1_000.0)
        } else {
            format!("{n}")
        }
    };
    let vox_str = fmt_voxels(h.stats.rendered_voxels);
    let chunk_s = format!("{}/{}", h.stats.rendered_chunks, h.stats.total_chunks);
    let pend_s = format!("{}", h.stream_visible_pending);
    let pend_bg_s = if h.stream_unseen_pending > 0 {
        format!(" (+{})", h.stream_unseen_pending)
    } else {
        String::new()
    };
    let gpu_up_s = format!("{}", h.pending_gpu_uploads);
    let tri_m = h.stats.rendered_triangles as f32 / 1_000_000.0;
    let tri_s = format!("{:.2}M", tri_m);
    let hiz_s = format!("{}", h.stats.hiz_culled_draws);
    let ter_s = format!("{:.1}", h.stats.gpu_ms_terrain);
    let fl_s = format!("{:.1}", h.stats.gpu_ms_flora);
    let cl_s = format!("{:.1}MS", h.stats.gpu_ms_clouds);

    canvas.clear();

    // Sol sütun: 1x kompakt font, anlamlı renk kodlu segmentler, 14 px satır aralığı
    canvas.draw_hud_bar_left_segments(
        8,
        &[
            ("MIRUGENG ", HUD_CYAN),
            (&fps_val_s, fps_col),
            (&frame_ms_s, HUD_MUTED),
            (" | GPU ", HUD_MUTED),
            (&gpu_ms_s, gpu_ms_col),
            (frz_tag, HUD_RED),
        ],
        Some(fps_col),
    );
    canvas.draw_hud_bar_left_segments(
        22,
        &[
            ("XYZ ", HUD_MUTED),
            (&xyz_s, HUD_CYAN),
            (" | ", HUD_MUTED),
            (dir_lbl, HUD_GOLD),
            (" | YAW ", HUD_MUTED),
            (&yaw_s, HUD_WHITE),
            (" PITCH ", HUD_MUTED),
            (&pitch_s, HUD_WHITE),
        ],
        Some(HUD_CYAN),
    );
    canvas.draw_hud_bar_left_segments(
        36,
        &[
            ("BLOK ", HUD_MUTED),
            (&blk_s, HUD_WHITE),
            (" | ZEMIN ", HUD_MUTED),
            (&gnd_s, HUD_GREEN),
            (" | YERDEN ", HUD_MUTED),
            (&agl_s, HUD_CYAN),
        ],
        Some(HUD_GREEN),
    );
    let day_s = format!("{}. GUN", h.day_count);
    canvas.draw_hud_bar_left_segments(
        50,
        &[
            (&day_s, HUD_GOLD),
            (" | SAAT ", HUD_MUTED),
            (&time_s, HUD_GOLD),
            (" | ", HUD_MUTED),
            (h.mode_label, HUD_CYAN),
            (" | ", HUD_MUTED),
            (layer_lbl, layer_col),
        ],
        Some(layer_col),
    );

    let context_hint = if h.build_hud_label.is_some() {
        "B:SEKIL (KUTU/ODA/CATI) | SAG:BASLAT/BITIR | E:KILIT | ESC:CIK"
    } else if h.holding_body {
        "SAG:BIRAK SOL:AT TEKER:MESAFE Q+FARE:DONDUR K:KAYNAT"
    } else if h.creative_mode {
        "SOL:KAZ SAG:AL B:SEKIL TEKER:BOYUT Z:ZOOM ENTER:KONSOL"
    } else {
        "SOL:KAZ/AV I:INSA E:ETKILESIM TAB:ENV/URETIM F:MOD"
    };
    canvas.draw_hud_bar_left_small(66, context_hint, HUD_MUTED);

    // İnşa modu: Crosshair altında tek satır minimal ölçü/maliyet (chat bölgesiyle çakışmayan y=792..816, x=188..428)
    canvas.fill_rect(188, 792, 240, 24, mirugeng_render::hud::HUD_TRANSPARENT);
    if let Some(bp) = &h.build_panel {
        let accent = if bp.invalid {
            HUD_RED
        } else if bp.warning {
            HUD_GOLD
        } else {
            HUD_GREEN
        };
        let line = format!("{} | {}", bp.extents, bp.cost);
        let lw = line.chars().count() * 6 + 10;
        let lx = 188 + 240usize.saturating_sub(lw) / 2;
        canvas.fill_rect(lx, 795, lw, 16, HUD_BG);
        canvas.draw_text_at(lx + 5, 799, &line, accent, 1);

        // Sağ alt kompakt şekil & tuş özeti (HUD_SURVIVAL_Y = 720..792)
        let bx = 324usize;
        let by = mirugeng_render::hud::HUD_SURVIVAL_Y + 24;
        canvas.fill_rect(bx, by, 184, 44, HUD_BG);
        canvas.draw_rect_border(bx, by, 184, 44, 1, HUD_BORDER);
        draw_build_shape_icon(canvas, bx + 6, by + 6, 26, bp.shape, accent);
        canvas.draw_text_at(bx + 6, by + 34, bp.shape.label(), HUD_WHITE, 1);
        canvas.draw_text_at(bx + 42, by + 10, "F:MOD  B:SEKIL", HUD_WHITE, 1);
        canvas.draw_text_at(bx + 42, by + 25, "SAG:CEK  ORTA:GERI", HUD_MUTED, 1);
    }

    // Tanı katmanı paneli (V: LOD renkleri / F10: chunk + düzenlenmiş chunk çerçevesi)
    if h.debug_lod_colors || h.show_chunk_borders {
        let px = 136usize;
        let py = mirugeng_render::hud::HUD_RIGHT_Y + 130;
        canvas.fill_rect(px, py, 368, 44, HUD_BG);
        canvas.draw_rect_border(px, py, 368, 44, 1, HUD_BORDER);
        let mut ly = py + 3;
        canvas.draw_text_at(px + 8, ly, "TANI KATMANI | ESC > DEBUG: GORUNUM / CHUNK SINIRI", HUD_CYAN, 1);
        ly += 10;
        if h.debug_lod_colors {
            canvas.draw_text_at(
                px + 8,
                ly,
                "L0:KIR L1:TUR L2:SAR L3:YES L4:CAM L5:MAV L6:MOR L7:PMB",
                HUD_WHITE,
                1,
            );
            ly += 10;
        }
        if h.show_chunk_borders {
            canvas.draw_text_at(
                px + 8,
                ly,
                "DUZENLENMIS CHUNK=MACENTA | ALT 2M=CAMGOBI 16M=SARI",
                HUD_WHITE,
                1,
            );
            ly += 10;
        }
        let info = format!(
            "KAYITLI EDIT CHUNK:{} | YUKLU:{} | GPU KUY:{}",
            h.edited_delta_chunks, h.loaded_edited_chunks, h.pending_gpu_uploads
        );
        canvas.draw_text_at(px + 8, ly, &info, HUD_GOLD, 1);
    }

    let pass_col = |ms: f32| -> u8 {
        if ms >= 5.0 {
            HUD_RED
        } else if ms >= 2.0 {
            HUD_GOLD
        } else {
            HUD_GREEN
        }
    };

    let n_hist = h.fps_history.len();
    let mut min_fps = f32::INFINITY;
    let mut max_fps = 0.0f32;
    let mut sum_fps = 0.0f32;
    for &s in h.fps_history {
        min_fps = min_fps.min(s);
        max_fps = max_fps.max(s);
        sum_fps += s;
    }
    let avg_fps = sum_fps / n_hist as f32;
    let min_fps_col = if min_fps >= 55.0 {
        HUD_GREEN
    } else if min_fps >= 35.0 {
        HUD_GOLD
    } else {
        HUD_RED
    };
    let avg_fps_col = if avg_fps >= 55.0 {
        HUD_GREEN
    } else if avg_fps >= 35.0 {
        HUD_GOLD
    } else {
        HUD_RED
    };
    let min_s = format!("{:.0}", min_fps);
    let avg_s = format!("{:.0}", avg_fps);
    let max_s = format!("{:.0}", max_fps);
    let res_s = format!("{}X{}", h.extent_w, h.extent_h);
    let seed_s = format!("{}", h.seed);

    let wt_s = format!("{:.1}", h.stats.gpu_ms_water);
    let sh_s = format!("{:.1}", h.stats.gpu_ms_shadow);
    let pt_s = format!("{:.1}", h.stats.gpu_ms_post);
    let gi_s = format!("{:.1}", h.stats.gpu_ms_gi);
    let pl_s = format!("{:.1}", h.stats.gpu_ms_planar);
    let fg_s = format!("{:.1}", h.stats.gpu_ms_fog);
    let hd_s = format!("{:.1}", h.stats.gpu_ms_hud);
    let extra_max = h
        .stats
        .gpu_ms_shadow
        .max(h.stats.gpu_ms_post)
        .max(h.stats.gpu_ms_gi)
        .max(h.stats.gpu_ms_planar)
        .max(h.stats.gpu_ms_fog)
        .max(h.stats.gpu_ms_hud);

    // Sağ sütun: 1x kompakt satırlar, tam GPU geçiş kırılımı, 14 px satır aralığı
    canvas.draw_hud_bar_right_segments(
        8,
        &[
            ("RAM ", HUD_MUTED),
            (&ram_s, HUD_WHITE),
            (" CPU ", HUD_MUTED),
            (&cpu_s, cpu_col),
            (" | GPU ", HUD_MUTED),
            (&gpu_pct_str, gpu_pct_col),
            (" VRAM ", HUD_MUTED),
            (&vram_s, HUD_CYAN),
        ],
        Some(cpu_col),
    );
    canvas.draw_hud_bar_right_segments(
        22,
        &[
            ("VOXEL ", HUD_MUTED),
            (&vox_str, HUD_CYAN),
            (" | CHUNK ", HUD_MUTED),
            (&chunk_s, HUD_GREEN),
            (" | YUKLENEN ", HUD_MUTED),
            (&pend_s, pending_col),
            (&pend_bg_s, HUD_MUTED),
            (" (GPU ", HUD_MUTED),
            (&gpu_up_s, gpu_up_col),
            (")", HUD_MUTED),
        ],
        Some(pending_col),
    );
    canvas.draw_hud_bar_right_segments(
        36,
        &[
            ("UCGEN ", HUD_MUTED),
            (&tri_s, HUD_WHITE),
            (" | HIZ ", HUD_MUTED),
            (&hiz_s, HUD_CYAN),
            (" | FPS MIN ", HUD_MUTED),
            (&min_s, min_fps_col),
            (" ORT ", HUD_MUTED),
            (&avg_s, avg_fps_col),
            (" MAX ", HUD_MUTED),
            (&max_s, HUD_GREEN),
        ],
        Some(avg_fps_col),
    );
    canvas.draw_hud_bar_right_segments(
        50,
        &[
            ("GPU ", HUD_MUTED),
            (&gpu_ms_s, gpu_ms_col),
            (" | ARAZI ", HUD_MUTED),
            (&ter_s, pass_col(h.stats.gpu_ms_terrain)),
            (" AGAC ", HUD_MUTED),
            (&fl_s, pass_col(h.stats.gpu_ms_flora)),
            (" SU ", HUD_MUTED),
            (&wt_s, pass_col(h.stats.gpu_ms_water)),
            (" BULUT ", HUD_MUTED),
            (&cl_s, pass_col(h.stats.gpu_ms_clouds)),
        ],
        Some(gpu_ms_col),
    );
    canvas.draw_hud_bar_right_segments(
        64,
        &[
            ("GOLGE ", HUD_MUTED),
            (&sh_s, pass_col(h.stats.gpu_ms_shadow)),
            (" | POST ", HUD_MUTED),
            (&pt_s, pass_col(h.stats.gpu_ms_post)),
            (" | GI ", HUD_MUTED),
            (&gi_s, pass_col(h.stats.gpu_ms_gi)),
            (" YANS ", HUD_MUTED),
            (&pl_s, pass_col(h.stats.gpu_ms_planar)),
            (" SIS ", HUD_MUTED),
            (&fg_s, pass_col(h.stats.gpu_ms_fog)),
            (" HUD ", HUD_MUTED),
            (&hd_s, pass_col(h.stats.gpu_ms_hud)),
        ],
        Some(pass_col(extra_max)),
    );
    canvas.draw_hud_bar_right_segments(
        78,
        &[
            (&res_s, HUD_MUTED),
            (" | SEED ", HUD_MUTED),
            (&seed_s, HUD_WHITE),
        ],
        Some(HUD_MUTED),
    );

    // Kompakt FPS alan grafiği (160x26; sağa yaslı, y_buf = 94..120)
    let chart_w = 160usize;
    let chart_h = 26usize;
    let chart_x = HUD_WIDTH - 8 - chart_w;
    let chart_y = mirugeng_render::hud::HUD_RIGHT_Y + 94;
    canvas.fill_rect(chart_x, chart_y, chart_w, chart_h, HUD_BG);
    canvas.draw_rect_border(chart_x, chart_y, chart_w, chart_h, 1, HUD_BORDER);

    let plot_x = chart_x + 3;
    let plot_y = chart_y + 3;
    let plot_w = chart_w - 6;
    let plot_h = chart_h - 6;
    let scale_max = max_fps.max(120.0);
    // 60 / 30 FPS ince kesik referans çizgileri
    for &(ref_fps, ref_col) in &[(60.0f32, HUD_MUTED), (30.0f32, HUD_RED)] {
        if ref_fps < scale_max {
            let ry = plot_y + plot_h - ((ref_fps / scale_max) * plot_h as f32).round() as usize;
            if ry >= plot_y && ry < plot_y + plot_h {
                for dx in (plot_x..plot_x + plot_w).step_by(4) {
                    canvas.fill_rect(dx, ry, 1, 1, ref_col);
                }
            }
        }
    }
    // İnce, renk-kodlu FPS eğrisi (altında yarı saydam dolgu)
    let mut prev_py: Option<usize> = None;
    for i in 0..n_hist {
        let sample = h.fps_history[(h.fps_hist_idx + i) % n_hist].clamp(0.0, scale_max);
        let bh = ((sample / scale_max) * plot_h as f32)
            .round()
            .clamp(1.0, plot_h as f32) as usize;
        let py = plot_y + plot_h - bh;
        let col = if sample >= 55.0 {
            HUD_GREEN
        } else if sample >= 35.0 {
            HUD_GOLD
        } else {
            HUD_RED
        };
        let x0 = plot_x + i * plot_w / n_hist;
        let x1 = plot_x + ((i + 1) * plot_w / n_hist).max(i * plot_w / n_hist + 1);
        let w = (x1 - x0).min(plot_x + plot_w - x0).max(1);
        if let Some(p_y) = prev_py {
            let y_lo = p_y.min(py);
            let y_hi = p_y.max(py);
            canvas.fill_rect(x0, y_lo, w, y_hi - y_lo + 1, col);
        } else {
            canvas.fill_rect(x0, py, w, 1, col);
        }
        prev_py = Some(py);
    }

    // Kompakt GPU geçiş payları çubuğu (160x6, sağa yaslı, y_buf = 122..128)
    let gy = mirugeng_render::hud::HUD_RIGHT_Y + 122;
    let gpu_x = chart_x;
    let gpu_w = chart_w;
    canvas.fill_rect(gpu_x, gy, gpu_w, 6, HUD_BG);
    canvas.draw_rect_border(gpu_x, gy, gpu_w, 6, 1, HUD_MUTED);
    let gpu_tot = h.stats.gpu_ms_total.max(0.05);
    let other_ms = h.stats.gpu_ms_water
        + h.stats.gpu_ms_clouds
        + h.stats.gpu_ms_gi
        + h.stats.gpu_ms_planar
        + h.stats.gpu_ms_fog
        + h.stats.gpu_ms_hud
        + h.stats.gpu_ms_cull
        + h.stats.gpu_ms_envcube;
    let segs: [(f32, u8); 5] = [
        (h.stats.gpu_ms_shadow, HUD_GOLD),
        (h.stats.gpu_ms_terrain, HUD_GREEN),
        (h.stats.gpu_ms_flora, HUD_CYAN),
        (h.stats.gpu_ms_post, HUD_RED),
        (other_ms, HUD_WHITE),
    ];
    let mut cur_x = gpu_x + 1;
    let inner_w = gpu_w - 2;
    for (ms, col) in segs {
        let sw = ((ms / gpu_tot) * inner_w as f32).round() as usize;
        let clamped_w = sw.min((gpu_x + gpu_w - 1).saturating_sub(cur_x));
        if clamped_w > 0 {
            canvas.fill_rect(cur_x, gy + 1, clamped_w, 4, col);
            cur_x += clamped_w;
        }
    }

    // İnşa modu paneli çizildiyse crosshair tekrarı gösterilmez; değilse tutulan/bakılan blok bilgisi
    if let Some(build_lbl) = h.build_hud_label {
        if h.build_panel.is_none() {
            canvas.draw_crosshair_bar(
                build_lbl,
                if h.build_hud_invalid { HUD_RED } else { HUD_CYAN },
            );
        }
    } else if let Some(vox_cnt) = h.held_voxels {
        let mat_tag = h.held_mat_label.unwrap_or("BLOK");
        let display_kg = h
            .held_mass_kg
            .map(|kg| kg * crate::inventory::GAME_DISPLAY_MASS_SCALE);
        let label = match display_kg {
            Some(kg) if kg >= 10.0 => format!("{vox_cnt} VOX | {:.0} KG | {mat_tag}", kg),
            Some(kg) if kg >= 0.05 => format!("{vox_cnt} VOX | {:.1} KG | {mat_tag}", kg),
            _ => format!("{vox_cnt} VOX | {mat_tag}"),
        };
        canvas.draw_crosshair_bar(&label, HUD_WHITE);
    }
}


/// `F3` HUD teknik görsel diliyle uyumlu, sade ve keskin `F` mod seçici paneli.
pub fn draw_mode_wheel(
    canvas: &mut DebugHudCanvas,
    current: crate::build_mode::ToolMode,
    selected: usize,
    in_build_menu: bool,
    eraser_mode: bool,
    ghost_mode: bool,
) {
    canvas.clear();
    // hud.frag center_overlay_open durumunda 512x480 dış gölge çizer; kopuk dış koyu
    // çerçeve oluşmaması için tüm 512x480 tuvali temiz koyu arka planla doldur.
    canvas.fill_rect(0, 0, HUD_WIDTH, HUD_HEIGHT, HUD_SHADOW);
    canvas.draw_rect_border(0, 0, HUD_WIDTH, HUD_HEIGHT, 1, HUD_BORDER);

    if in_build_menu {
        let px = 36usize;
        let py = 76usize;
        let pw = 440usize;
        let ph = 328usize;
        let cx = (px + pw / 2) as i32;
        let cy = (py + 172) as i32;

        canvas.fill_rect(px, py, pw, ph, HUD_BG);
        canvas.draw_rect_border(px, py, pw, ph, 1, HUD_BORDER);
        let arm = 8usize;
        canvas.fill_rect(px, py, arm, 1, HUD_GOLD);
        canvas.fill_rect(px, py, 1, arm, HUD_GOLD);
        canvas.fill_rect(px + pw - arm, py, arm, 1, HUD_GOLD);
        canvas.fill_rect(px + pw - 1, py, 1, arm, HUD_GOLD);
        canvas.fill_rect(px, py + ph - 1, arm, 1, HUD_GOLD);
        canvas.fill_rect(px, py + ph - arm, 1, arm, HUD_GOLD);
        canvas.fill_rect(px + pw - arm, py + ph - 1, arm, 1, HUD_GOLD);
        canvas.fill_rect(px + pw - 1, py + ph - arm, 1, arm, HUD_GOLD);

        canvas.draw_text_at(px + 12, py + 10, "INSA ALT MODLARI [F]", HUD_WHITE, 1);
        let active_lbl = if eraser_mode {
            "AKTIF: SILGI"
        } else if ghost_mode {
            "AKTIF: HAYALET"
        } else {
            "AKTIF: BLOK INSA"
        };
        let cur_w = active_lbl.chars().count() * 6 + 10;
        let cb_x = px + pw - cur_w - 10;
        canvas.fill_rect(cb_x, py + 7, cur_w, 13, HUD_SHADOW);
        canvas.draw_rect_border(cb_x, py + 7, cur_w, 13, 1, HUD_GREEN);
        canvas.draw_text_at(cb_x + 5, py + 10, active_lbl, HUD_GREEN, 1);
        canvas.fill_rect(px + 10, py + 25, pw - 20, 1, HUD_BORDER);

        for step in 0..24 {
            let ang = (step as f32) * std::f32::consts::TAU / 24.0;
            let rx = (cx as f32 + ang.cos() * 20.0).round() as usize;
            let ry = (cy as f32 + ang.sin() * 20.0).round() as usize;
            canvas.set_pixel(rx, ry, HUD_BORDER);
        }
        canvas.fill_rect((cx - 1) as usize, (cy - 1) as usize, 3, 3, HUD_CYAN);

        let sel_ang = std::f32::consts::PI + (selected.min(3) as f32) * std::f32::consts::TAU / 4.0;
        let dir_x = sel_ang.cos();
        let dir_y = sel_ang.sin();
        for t in 10..=26 {
            let ax = (cx as f32 + dir_x * t as f32).round() as usize;
            let ay = (cy as f32 + dir_y * t as f32).round() as usize;
            canvas.set_pixel(ax, ay, HUD_CYAN);
        }

        let items: [(&str, &str, u8, bool); 4] = [
            ("NORMAL MOD", "INSADAN CIK", HUD_WHITE, false),
            ("BLOK INSA", "KATMAN YERLESTIR", HUD_GREEN, !eraser_mode && !ghost_mode),
            ("HAYALET PLAN", "WIREFRAME / E:DOLDUR", HUD_CYAN, ghost_mode && !eraser_mode),
            ("SILGI MODU", "BLOK & PLAN SIL", HUD_RED, eraser_mode),
        ];
        let card_w = 140usize;
        let card_h = 54usize;
        for (i, &(title, sub, accent, is_cur)) in items.iter().enumerate() {
            let ang = std::f32::consts::PI + (i as f32) * std::f32::consts::TAU / 4.0;
            let card_cx = (cx as f32 + ang.cos() * 136.0).round() as i32;
            let card_cy = (cy as f32 + ang.sin() * 88.0).round() as i32;
            let x = (card_cx - card_w as i32 / 2).clamp(px as i32 + 10, (px + pw - card_w - 10) as i32) as usize;
            let y = (card_cy - card_h as i32 / 2).clamp(py as i32 + 34, (py + ph - card_h - 14) as i32) as usize;
            let is_sel = i == selected;
            let border_col = if is_sel {
                accent
            } else if is_cur {
                HUD_GREEN
            } else {
                HUD_BORDER
            };
            canvas.fill_rect(x, y, card_w, card_h, if is_sel { HUD_BTN_HOVER } else { HUD_BTN });
            canvas.draw_rect_border(x, y, card_w, card_h, 1, border_col);
            canvas.fill_rect(x, y, 3, card_h, if is_sel || is_cur { accent } else { HUD_BORDER });
            canvas.draw_text_at(x + 10, y + 14, title, if is_sel { HUD_WHITE } else { accent }, 1);
            canvas.draw_text_at(x + 10, y + 32, sub, HUD_MUTED, 1);
        }
        return;
    }

    let px = 56usize;
    let py = 148usize;
    let pw = 400usize;
    let ph = 184usize;
    let cx = (px + pw / 2) as i32;
    let cy = (py + 96) as i32;

    // İnce koyu yarı saydam ana çerçeve + 1px kenarlık
    canvas.fill_rect(px, py, pw, ph, HUD_BG);
    canvas.draw_rect_border(px, py, pw, ph, 1, HUD_BORDER);

    // F3 / panel diliyle uyumlu köşe L-braketleri (altın vurgu)
    let arm = 8usize;
    canvas.fill_rect(px, py, arm, 1, HUD_GOLD);
    canvas.fill_rect(px, py, 1, arm, HUD_GOLD);
    canvas.fill_rect(px + pw - arm, py, arm, 1, HUD_GOLD);
    canvas.fill_rect(px + pw - 1, py, 1, arm, HUD_GOLD);
    canvas.fill_rect(px, py + ph - 1, arm, 1, HUD_GOLD);
    canvas.fill_rect(px, py + ph - arm, 1, arm, HUD_GOLD);
    canvas.fill_rect(px + pw - arm, py + ph - 1, arm, 1, HUD_GOLD);
    canvas.fill_rect(px + pw - 1, py + ph - arm, 1, arm, HUD_GOLD);

    // Üst başlık şeridi
    canvas.draw_text_at(px + 12, py + 10, "MOD SECICI [F]", HUD_WHITE, 1);
    let cur_badge = format!("AKTIF: {}", current.label());
    let cur_w = cur_badge.chars().count() * 6 + 10;
    let cb_x = px + pw - cur_w - 10;
    canvas.fill_rect(cb_x, py + 7, cur_w, 13, HUD_SHADOW);
    canvas.draw_rect_border(cb_x, py + 7, cur_w, 13, 1, HUD_GREEN);
    canvas.draw_text_at(cb_x + 5, py + 10, &cur_badge, HUD_GREEN, 1);
    canvas.fill_rect(px + 10, py + 25, pw - 20, 1, HUD_BORDER);

    // Merkez teknik nişangah ve ince yön halkası
    for step in 0..24 {
        let ang = (step as f32) * std::f32::consts::TAU / 24.0;
        let rx = (cx as f32 + ang.cos() * 20.0).round() as usize;
        let ry = (cy as f32 + ang.sin() * 20.0).round() as usize;
        canvas.set_pixel(rx, ry, HUD_BORDER);
    }
    canvas.fill_rect((cx - 10) as usize, cy as usize, 7, 1, HUD_MUTED);
    canvas.fill_rect((cx + 4) as usize, cy as usize, 7, 1, HUD_MUTED);
    canvas.fill_rect(cx as usize, (cy - 10) as usize, 1, 7, HUD_MUTED);
    canvas.fill_rect(cx as usize, (cy + 4) as usize, 1, 7, HUD_MUTED);
    canvas.fill_rect((cx - 1) as usize, (cy - 1) as usize, 3, 3, HUD_CYAN);

    // Seçili yön göstergesi oku (sol veya sağ)
    let modes = crate::build_mode::ToolMode::ALL;
    let n = modes.len().max(1);
    if n > 0 {
        let sel_ang = std::f32::consts::PI + (selected as f32) * std::f32::consts::TAU / (n as f32);
        let dir_x = sel_ang.cos();
        let dir_y = sel_ang.sin();
        for t in 10..=26 {
            let ax = (cx as f32 + dir_x * t as f32).round() as usize;
            let ay = (cy as f32 + dir_y * t as f32).round() as usize;
            canvas.set_pixel(ax, ay, HUD_CYAN);
        }
        let tip_x = (cx as f32 + dir_x * 27.0).round() as usize;
        let tip_y = (cy as f32 + dir_y * 27.0).round() as usize;
        canvas.fill_rect(tip_x.saturating_sub(1), tip_y.saturating_sub(1), 3, 3, HUD_CYAN);
    }

    // Düz, keskin teknik mod kartları
    let card_w = 152usize;
    let card_h = 62usize;
    for (i, mode) in modes.iter().enumerate() {
        let ang = std::f32::consts::PI + (i as f32) * std::f32::consts::TAU / (n as f32);
        let card_cx = (cx as f32 + ang.cos() * 112.0).round() as i32;
        let card_cy = (cy as f32 + ang.sin() * 112.0).round() as i32;
        let x = (card_cx - card_w as i32 / 2).clamp(px as i32 + 12, (px + pw - card_w - 12) as i32) as usize;
        let y = (card_cy - card_h as i32 / 2).clamp(py as i32 + 34, (py + ph - card_h - 32) as i32) as usize;
        let is_sel = i == selected;
        let is_cur = *mode == current;
        let border_col = if is_sel {
            HUD_CYAN
        } else if is_cur {
            HUD_GREEN
        } else {
            HUD_BORDER
        };
        canvas.fill_rect(x, y, card_w, card_h, if is_sel { HUD_BTN_HOVER } else { HUD_BTN });
        canvas.draw_rect_border(x, y, card_w, card_h, 1, border_col);
        // Sol 3px durum şeridi (F3 kart stili)
        canvas.fill_rect(x + 1, y + 1, 3, card_h - 2, border_col);

        let key_tag = if i == 0 { "SOL" } else { "SAG" };
        canvas.draw_text_at(x + 10, y + 9, mode.label(), if is_sel { HUD_WHITE } else { HUD_MUTED }, 1);
        let kw = key_tag.len() * 6 + 6;
        let kx = x + card_w - kw - 6;
        canvas.fill_rect(kx, y + 7, kw, 11, HUD_SHADOW);
        canvas.draw_text_at(kx + 3, y + 9, key_tag, if is_sel { HUD_CYAN } else { HUD_MUTED }, 1);

        canvas.fill_rect(x + 10, y + 23, card_w - 18, 1, HUD_BORDER);
        canvas.draw_text_at(
            x + 10,
            y + 30,
            mode.desc(),
            if is_sel { HUD_CYAN } else { HUD_MUTED },
            1,
        );
        let state_txt = if is_sel && is_cur {
            "MEVCUT + SECILI"
        } else if is_sel {
            "BIRAK: GEC"
        } else if is_cur {
            "MEVCUT MOD"
        } else {
            "SECMEK ICIN KAYDIR"
        };
        canvas.draw_text_at(
            x + 10,
            y + 45,
            state_txt,
            if is_sel { HUD_GOLD } else if is_cur { HUD_GREEN } else { HUD_MUTED },
            1,
        );
    }

    // Alt kılavuz şeridi
    canvas.fill_rect(px + 10, py + ph - 24, pw - 20, 1, HUD_BORDER);
    let help = "FARE: SEC  |  F BIRAK: UYGULA  |  I: HIZLI  |  ESC: IPTAL";
    let help_x = px + pw.saturating_sub(help.chars().count() * 6) / 2;
    canvas.draw_text_at(help_x, py + ph - 16, help, HUD_MUTED, 1);
}

/// Çoklu dünya yönetim paneli kullanıcı arayüzü durumu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldManagerState {
    pub selected_idx: usize,
    pub world_scroll: usize,
    pub pending_delete_idx: Option<usize>,
    pub new_world_name: String,
    pub new_world_seed: String,
    pub new_world_mode: GameMode,
    pub new_world_biome_idx: u8,
    pub status_msg: String,
}

impl Default for WorldManagerState {
    fn default() -> Self {
        Self {
            selected_idx: 0,
            world_scroll: 0,
            pending_delete_idx: None,
            new_world_name: "YENI DUNYA".to_string(),
            new_world_seed: "216701546".to_string(),
            new_world_mode: GameMode::Survival,
            new_world_biome_idx: 0,
            status_msg: String::new(),
        }
    }
}

/// Dünya listesi satırının salt okunur görünüm verisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldRowView<'a> {
    pub name: &'a str,
    pub seed: u32,
    pub is_creative: bool,
    pub day_count: u32,
    pub is_active: bool,
}

/// Çoklu dünya panelindeki tıklanabilir öğe kimlikleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldUiHit {
    Row(usize),
    LoadBtn,
    CreateBtn,
    DeleteBtn,
    ConfirmDeleteBtn,
    CancelDeleteBtn,
    ModeToggleBtn,
    BiomeCycleBtn,
    SeedCycleBtn,
    NameBox,
    SeedBox,
    CloseBtn,
}

pub const MAX_VISIBLE_WORLD_ROWS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UiRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl UiRect {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    #[cfg(test)]
    fn overlaps(&self, other: &UiRect) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

struct WorldsPanelLayout {
    close_btn: UiRect,
    rows: [UiRect; MAX_VISIBLE_WORLD_ROWS],
    visible_rows: usize,
    load_or_confirm_btn: UiRect,
    delete_or_cancel_btn: UiRect,
    name_box: UiRect,
    seed_box: UiRect,
    seed_cycle_btn: UiRect,
    mode_toggle_btn: UiRect,
    biome_cycle_btn: UiRect,
    create_btn: UiRect,
    confirming_delete: bool,
}

impl WorldsPanelLayout {
    fn build(world_count: usize, confirming_delete: bool) -> Self {
        let mut rows = [UiRect::new(0, 0, 0, 0); MAX_VISIBLE_WORLD_ROWS];
        for (i, slot) in rows.iter_mut().enumerate() {
            *slot = UiRect::new(24, 68 + i as i32 * 34, 464, 30);
        }
        Self {
            close_btn: UiRect::new(454, 12, 34, 22),
            rows,
            visible_rows: world_count.min(MAX_VISIBLE_WORLD_ROWS),
            load_or_confirm_btn: UiRect::new(24, 244, 226, 28),
            delete_or_cancel_btn: UiRect::new(262, 244, 226, 28),
            name_box: UiRect::new(24, 304, 464, 28),
            seed_box: UiRect::new(24, 340, 318, 28),
            seed_cycle_btn: UiRect::new(350, 340, 138, 28),
            mode_toggle_btn: UiRect::new(24, 376, 150, 30),
            biome_cycle_btn: UiRect::new(180, 376, 156, 30),
            create_btn: UiRect::new(342, 376, 146, 30),
            confirming_delete,
        }
    }

    fn hit_test(&self, lx: i32, ly: i32, scroll: usize) -> Option<WorldUiHit> {
        if self.close_btn.contains(lx, ly) {
            return Some(WorldUiHit::CloseBtn);
        }
        for i in 0..self.visible_rows {
            if self.rows[i].contains(lx, ly) {
                return Some(WorldUiHit::Row(scroll + i));
            }
        }
        if self.load_or_confirm_btn.contains(lx, ly) {
            return Some(if self.confirming_delete {
                WorldUiHit::ConfirmDeleteBtn
            } else {
                WorldUiHit::LoadBtn
            });
        }
        if self.delete_or_cancel_btn.contains(lx, ly) {
            return Some(if self.confirming_delete {
                WorldUiHit::CancelDeleteBtn
            } else {
                WorldUiHit::DeleteBtn
            });
        }
        if self.name_box.contains(lx, ly) {
            return Some(WorldUiHit::NameBox);
        }
        if self.seed_box.contains(lx, ly) {
            return Some(WorldUiHit::SeedBox);
        }
        if self.seed_cycle_btn.contains(lx, ly) {
            return Some(WorldUiHit::SeedCycleBtn);
        }
        if self.mode_toggle_btn.contains(lx, ly) {
            return Some(WorldUiHit::ModeToggleBtn);
        }
        if self.biome_cycle_btn.contains(lx, ly) {
            return Some(WorldUiHit::BiomeCycleBtn);
        }
        if self.create_btn.contains(lx, ly) {
            return Some(WorldUiHit::CreateBtn);
        }
        None
    }
}

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(2);
    let mut out: String = s.chars().take(keep).collect();
    out.push_str("..");
    out
}

fn draw_small_button(
    canvas: &mut DebugHudCanvas,
    rect: UiRect,
    label: &str,
    hovered: bool,
    border_col: u8,
    text_col: u8,
) {
    let x = rect.x as usize;
    let y = rect.y as usize;
    let w = rect.w as usize;
    let h = rect.h as usize;
    canvas.fill_rect(x, y, w, h, if hovered { HUD_BTN_HOVER } else { HUD_BTN });
    canvas.draw_rect_border(x, y, w, h, 1, if hovered { HUD_CYAN } else { border_col });
    let text_w = label.chars().count() * 6;
    let tx = x + w.saturating_sub(text_w) / 2;
    let ty = y + h.saturating_sub(7) / 2;
    canvas.draw_text_at(tx, ty, label, text_col, 1);
}

fn draw_input_field(
    canvas: &mut DebugHudCanvas,
    rect: UiRect,
    prefix: &str,
    value: &str,
    hovered: bool,
    value_col: u8,
) {
    let x = rect.x as usize;
    let y = rect.y as usize;
    let w = rect.w as usize;
    let h = rect.h as usize;
    canvas.fill_rect(x, y, w, h, if hovered { HUD_BTN_HOVER } else { HUD_SHADOW });
    canvas.draw_rect_border(x, y, w, h, 1, if hovered { HUD_CYAN } else { HUD_BORDER });
    let ty = y + h.saturating_sub(7) / 2;
    canvas.draw_text_at(x + 10, ty, prefix, HUD_MUTED, 1);
    let px = x + 10 + prefix.chars().count() * 6 + 6;
    let max_chars = ((x + w).saturating_sub(px + 8)) / 6;
    let shown = truncate_ascii(value, max_chars.max(1));
    canvas.draw_text_at(px, ty, &shown, value_col, 1);
}

/// Çoklu dünya yönetim panelini ortak yerleşim tablosu (`WorldsPanelLayout`) ile çizer.
pub fn draw_worlds_panel(
    canvas: &mut DebugHudCanvas,
    state: &WorldManagerState,
    worlds: &[WorldRowView<'_>],
    hover: Option<WorldUiHit>,
) {
    let confirming_delete = state.pending_delete_idx.is_some();
    let max_scroll = worlds.len().saturating_sub(MAX_VISIBLE_WORLD_ROWS);
    let scroll = state.world_scroll.min(max_scroll);
    let layout = WorldsPanelLayout::build(worlds.len(), confirming_delete);
    let sub = format!("{} KAYITLI DUNYA", worlds.len());
    canvas.draw_panel_frame("DUNYA YONETICISI", Some(&sub));

    draw_small_button(
        canvas,
        layout.close_btn,
        "X",
        hover == Some(WorldUiHit::CloseBtn),
        HUD_BORDER,
        HUD_WHITE,
    );

    canvas.draw_text_at(24, 54, "KAYITLI DUNYALAR", HUD_GOLD, 1);
    if worlds.len() > MAX_VISIBLE_WORLD_ROWS {
        let range_end = (scroll + layout.visible_rows).min(worlds.len());
        let indicator = format!("{}-{} / {}", scroll + 1, range_end, worlds.len());
        let mx = 488usize.saturating_sub(indicator.chars().count() * 6);
        canvas.draw_text_at(mx, 54, &indicator, HUD_MUTED, 1);
    }

    if worlds.is_empty() {
        canvas.fill_rect(24, 68, 464, 64, HUD_SHADOW);
        canvas.draw_rect_border(24, 68, 464, 64, 1, HUD_BORDER);
        let msg = "KAYITLI DUNYA YOK - ASAGIDAN OLUSTUR";
        let tx = 24 + 464usize.saturating_sub(msg.chars().count() * 6) / 2;
        canvas.draw_text_at(tx, 96, msg, HUD_MUTED, 1);
    } else {
        for (vis_idx, w) in worlds
            .iter()
            .skip(scroll)
            .take(layout.visible_rows)
            .enumerate()
        {
            let actual_idx = scroll + vis_idx;
            let r = layout.rows[vis_idx];
            let x = r.x as usize;
            let y = r.y as usize;
            let rw = r.w as usize;
            let rh = r.h as usize;
            let is_sel = actual_idx == state.selected_idx;
            let is_hov = hover == Some(WorldUiHit::Row(actual_idx));
            let is_del = state.pending_delete_idx == Some(actual_idx);
            let bg = if is_hov || is_sel { HUD_BTN_HOVER } else { HUD_BTN };
            let border = if is_del {
                HUD_RED
            } else if is_sel {
                HUD_CYAN
            } else if w.is_active {
                HUD_GREEN
            } else {
                HUD_BORDER
            };
            canvas.fill_rect(x, y, rw, rh, bg);
            canvas.draw_rect_border(x, y, rw, rh, 1, border);
            canvas.fill_rect(x + 1, y + 1, 3, rh - 2, border);

            let title = truncate_ascii(w.name, 42);
            canvas.draw_text_at(
                x + 10,
                y + 5,
                &title,
                if is_del { HUD_RED } else { HUD_WHITE },
                1,
            );
            if w.is_active {
                let badge = "[AKTIF]";
                let bx = (x + rw).saturating_sub(badge.len() * 6 + 8);
                canvas.draw_text_at(bx, y + 5, badge, HUD_GREEN, 1);
            } else if is_del {
                let badge = "[SILINECEK]";
                let bx = (x + rw).saturating_sub(badge.len() * 6 + 8);
                canvas.draw_text_at(bx, y + 5, badge, HUD_RED, 1);
            }

            let mode_s = if w.is_creative { "CREATIVE" } else { "SURVIVAL" };
            let meta = format!("SEED:{} | GUN {} | {}", w.seed, w.day_count, mode_s);
            canvas.draw_text_at(x + 10, y + 17, &meta, HUD_MUTED, 1);
        }
    }

    if confirming_delete {
        draw_small_button(
            canvas,
            layout.load_or_confirm_btn,
            "SILMEYI ONAYLA",
            hover == Some(WorldUiHit::ConfirmDeleteBtn),
            HUD_RED,
            HUD_RED,
        );
        draw_small_button(
            canvas,
            layout.delete_or_cancel_btn,
            "IPTAL",
            hover == Some(WorldUiHit::CancelDeleteBtn),
            HUD_GOLD,
            HUD_GOLD,
        );
    } else {
        let can_act = !worlds.is_empty();
        draw_small_button(
            canvas,
            layout.load_or_confirm_btn,
            "DUNYAYI YUKLE",
            can_act && hover == Some(WorldUiHit::LoadBtn),
            if can_act { HUD_GREEN } else { HUD_BORDER },
            if can_act { HUD_GREEN } else { HUD_MUTED },
        );
        draw_small_button(
            canvas,
            layout.delete_or_cancel_btn,
            "DUNYAYI SIL",
            can_act && hover == Some(WorldUiHit::DeleteBtn),
            if can_act { HUD_RED } else { HUD_BORDER },
            if can_act { HUD_RED } else { HUD_MUTED },
        );
    }

    canvas.fill_rect(24, 282, 464, 1, HUD_SHADOW);
    canvas.draw_text_at(24, 290, "YENI DUNYA OLUSTUR", HUD_GOLD, 1);

    draw_input_field(
        canvas,
        layout.name_box,
        "AD:",
        &state.new_world_name,
        hover == Some(WorldUiHit::NameBox),
        HUD_WHITE,
    );
    draw_input_field(
        canvas,
        layout.seed_box,
        "TOHUM:",
        &state.new_world_seed,
        hover == Some(WorldUiHit::SeedBox),
        HUD_CYAN,
    );
    draw_small_button(
        canvas,
        layout.seed_cycle_btn,
        "RASTGELE",
        hover == Some(WorldUiHit::SeedCycleBtn),
        HUD_BORDER,
        HUD_CYAN,
    );

    let mode_lbl = match state.new_world_mode {
        GameMode::Creative => "MOD: CREATIVE",
        GameMode::Survival => "MOD: SURVIVAL",
    };
    let mode_col = match state.new_world_mode {
        GameMode::Creative => HUD_GOLD,
        GameMode::Survival => HUD_GREEN,
    };
    draw_small_button(
        canvas,
        layout.mode_toggle_btn,
        mode_lbl,
        hover == Some(WorldUiHit::ModeToggleBtn),
        mode_col,
        mode_col,
    );
    let biome_lbl = match state.new_world_biome_idx {
        1 => "BIOME: FOREST",
        2 => "BIOME: TAIGA",
        3 => "BIOME: DESERT",
        4 => "BIOME: JUNGLE",
        5 => "BIOME: CANYON",
        6 => "BIOME: VOLCANO",
        7 => "BIOME: SNOW",
        8 => "BIOME: MEDITERRANEAN",
        9 => "BIOME: SWAMP",
        _ => "BIOME: ALL",
    };
    draw_small_button(
        canvas,
        layout.biome_cycle_btn,
        biome_lbl,
        hover == Some(WorldUiHit::BiomeCycleBtn),
        HUD_CYAN,
        HUD_WHITE,
    );
    draw_small_button(
        canvas,
        layout.create_btn,
        "OLUSTUR VE BASLAT",
        hover == Some(WorldUiHit::CreateBtn),
        HUD_GREEN,
        HUD_WHITE,
    );

    if !state.status_msg.is_empty() {
        let shown = truncate_ascii(&state.status_msg, 76);
        canvas.draw_text_at(24, 422, &shown, HUD_GOLD, 1);
    }

    canvas.fill_rect(24, 446, 464, 1, HUD_SHADOW);
    canvas.draw_text_at(
        24,
        458,
        "TIK:SEC | YUKLE/OLUSTUR | 2X ONAY:SIL | ESC:KAPAT",
        HUD_MUTED,
        1,
    );
}

/// Çoklu dünya yönetim paneli için kaydırma destekli tıklama testi yapar.
pub fn hit_test_worlds_panel_scrolled(
    mx: f32,
    my: f32,
    canvas_w: f32,
    canvas_h: f32,
    world_count: usize,
    confirming_delete: bool,
    scroll: usize,
) -> Option<WorldUiHit> {
    let ox = (canvas_w as i32 - HUD_WIDTH as i32) / 2;
    let oy = (canvas_h as i32 - HUD_HEIGHT as i32) / 2;
    let lx = mx as i32 - ox;
    let ly = my as i32 - oy;
    if !(0..HUD_WIDTH as i32).contains(&lx) || !(0..HUD_HEIGHT as i32).contains(&ly) {
        return None;
    }
    let clamped_scroll = scroll.min(world_count.saturating_sub(MAX_VISIBLE_WORLD_ROWS));
    WorldsPanelLayout::build(world_count, confirming_delete).hit_test(lx, ly, clamped_scroll)
}

/// Çoklu dünya yönetim paneli için ortak yerleşim tablosu üzerinden tıklama testi yapar.
#[allow(dead_code)]
pub fn hit_test_worlds_panel(
    mx: f32,
    my: f32,
    canvas_w: f32,
    canvas_h: f32,
    world_count: usize,
    confirming_delete: bool,
) -> Option<WorldUiHit> {
    hit_test_worlds_panel_scrolled(mx, my, canvas_w, canvas_h, world_count, confirming_delete, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_worlds_panel_layout_bounds_and_no_overlaps() {
        let layout = WorldsPanelLayout::build(MAX_VISIBLE_WORLD_ROWS, false);
        let mut rects = vec![
            layout.close_btn,
            layout.load_or_confirm_btn,
            layout.delete_or_cancel_btn,
            layout.name_box,
            layout.seed_box,
            layout.seed_cycle_btn,
            layout.mode_toggle_btn,
            layout.create_btn,
        ];
        rects.extend_from_slice(&layout.rows);

        for (i, a) in rects.iter().enumerate() {
            assert!(a.x >= 0 && a.y >= 0 && a.w > 0 && a.h > 0);
            assert!(a.x + a.w <= HUD_WIDTH as i32);
            assert!(a.y + a.h <= HUD_HEIGHT as i32);
            for b in &rects[i + 1..] {
                assert!(!a.overlaps(b), "rect {a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn test_hit_test_worlds_panel_covers_all_controls() {
        let cw = 1280.0f32;
        let ch = 720.0f32;
        let ox = (cw as i32 - HUD_WIDTH as i32) / 2;
        let oy = (ch as i32 - HUD_HEIGHT as i32) / 2;
        let center = |r: UiRect| ((ox + r.x + r.w / 2) as f32, (oy + r.y + r.h / 2) as f32);

        let l = WorldsPanelLayout::build(3, false);
        for i in 0..3 {
            let (x, y) = center(l.rows[i]);
            assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::Row(i)));
        }
        // Row beyond world_count must NOT hit
        let (x3, y3) = center(l.rows[3]);
        assert_eq!(hit_test_worlds_panel(x3, y3, cw, ch, 3, false), None);

        let (x, y) = center(l.load_or_confirm_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::LoadBtn));
        assert_eq!(
            hit_test_worlds_panel(x, y, cw, ch, 3, true),
            Some(WorldUiHit::ConfirmDeleteBtn)
        );

        let (x, y) = center(l.delete_or_cancel_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::DeleteBtn));
        assert_eq!(
            hit_test_worlds_panel(x, y, cw, ch, 3, true),
            Some(WorldUiHit::CancelDeleteBtn)
        );

        let (x, y) = center(l.mode_toggle_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::ModeToggleBtn));
        let (x, y) = center(l.seed_cycle_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::SeedCycleBtn));
        let (x, y) = center(l.name_box);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::NameBox));
        let (x, y) = center(l.seed_box);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::SeedBox));
        let (x, y) = center(l.create_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::CreateBtn));
        let (x, y) = center(l.close_btn);
        assert_eq!(hit_test_worlds_panel(x, y, cw, ch, 3, false), Some(WorldUiHit::CloseBtn));
        assert_eq!(hit_test_worlds_panel(0.0, 0.0, cw, ch, 3, false), None);

        // Smoke-test drawing empty & populated panels
        let mut canvas = DebugHudCanvas::new();
        let st = WorldManagerState::default();
        draw_worlds_panel(&mut canvas, &st, &[], None);
        let rows = [WorldRowView {
            name: "KAMP ALANI",
            seed: 216701546,
            is_creative: false,
            day_count: 3,
            is_active: true,
        }];
        let mut st_del = WorldManagerState {
            pending_delete_idx: Some(0),
            status_msg: "SILMEYI ONAYLAYIN".to_string(),
            ..Default::default()
        };
        st_del.selected_idx = 0;
        draw_worlds_panel(&mut canvas, &st_del, &rows, Some(WorldUiHit::ConfirmDeleteBtn));
    }

    #[test]
    fn test_menu_hit_test_only_hits_real_rows_of_active_tab() {
        // 1280x720: HUD sol-ust kosesi (384, 120)
        let hx = 384.0f32;
        let hy = 120.0f32;
        let row10_y = hy + 88.0 + 10.0 * 32.0 + 10.0;
        let row6_y = hy + 88.0 + 6.0 * 32.0 + 10.0;
        // OYUN (tab 0) 7 satir (0..6); DEBUG > RENDER (tab 4, subtab 0) 11 satir (0..10)
        assert_eq!(menu_hit_test(hx + 100.0, row6_y, 1280, 720, 0, false, 0), Some(6));
        assert_eq!(menu_hit_test(hx + 100.0, row10_y, 1280, 720, 0, false, 0), None);
        assert_eq!(menu_hit_test(hx + 100.0, row10_y, 1280, 720, 4, true, 0), Some(10));
        // SES sekmesi (tab 2) 6 satir: bos 10. satir tiklanmamali
        assert_eq!(menu_hit_test(hx + 100.0, row10_y, 1280, 720, 2, false, 0), None);
        // Ust sekme cubugu
        let tab_y = hy + 70.0;
        let tab_center = |idx: usize, dbg: bool| {
            hx + 24.0
                + idx as f32 * (menu_tab_width(dbg) as f32 + 4.0)
                + menu_tab_width(dbg) as f32 * 0.5
        };
        assert_eq!(
            menu_hit_test(tab_center(0, false), tab_y, 1280, 720, 0, false, 0),
            Some(MENU_TAB_OYUN)
        );
        assert_eq!(
            menu_hit_test(tab_center(3, false), tab_y, 1280, 720, 0, false, 0),
            Some(MENU_TAB_DUNYA)
        );
        assert_eq!(
            menu_hit_test(tab_center(4, true), tab_y, 1280, 720, 0, true, 0),
            Some(MENU_TAB_DEBUG)
        );
        assert_eq!(menu_tab_count(false), 4);
        assert_eq!(menu_tab_count(true), 5);
    }

    #[test]
    fn test_hit_test_worlds_panel_scrolled_maps_rows_and_clamps() {
        let cw = 1280.0f32;
        let ch = 720.0f32;
        let ox = (cw as i32 - HUD_WIDTH as i32) / 2;
        let oy = (ch as i32 - HUD_HEIGHT as i32) / 2;
        let center = |r: UiRect| ((ox + r.x + r.w / 2) as f32, (oy + r.y + r.h / 2) as f32);

        let l = WorldsPanelLayout::build(8, false);
        for vis_idx in 0..MAX_VISIBLE_WORLD_ROWS {
            let (x, y) = center(l.rows[vis_idx]);
            assert_eq!(
                hit_test_worlds_panel_scrolled(x, y, cw, ch, 8, false, 2),
                Some(WorldUiHit::Row(2 + vis_idx))
            );
        }
        // Overscroll clamps to 8 - 5 = 3
        for vis_idx in 0..MAX_VISIBLE_WORLD_ROWS {
            let (x, y) = center(l.rows[vis_idx]);
            assert_eq!(
                hit_test_worlds_panel_scrolled(x, y, cw, ch, 8, false, 99),
                Some(WorldUiHit::Row(3 + vis_idx))
            );
        }
        // Fewer than 5 worlds always clamps scroll to 0
        let (x0, y0) = center(l.rows[0]);
        assert_eq!(
            hit_test_worlds_panel_scrolled(x0, y0, cw, ch, 3, false, 5),
            Some(WorldUiHit::Row(0))
        );
        let (x3, y3) = center(l.rows[3]);
        assert_eq!(hit_test_worlds_panel_scrolled(x3, y3, cw, ch, 3, false, 5), None);

        // Smoke-test rendering scrolled panel
        let mut canvas = DebugHudCanvas::new();
        let rows: Vec<WorldRowView<'_>> = (0..8)
            .map(|i| WorldRowView {
                name: "DUNYA",
                seed: 100 + i as u32,
                is_creative: i % 2 == 0,
                day_count: i as u32 + 1,
                is_active: i == 3,
            })
            .collect();
        let st = WorldManagerState {
            selected_idx: 3,
            world_scroll: 2,
            ..Default::default()
        };
        draw_worlds_panel(&mut canvas, &st, &rows, Some(WorldUiHit::Row(4)));
    }

    #[test]
    fn test_world_layer_label() {
        assert_eq!(world_layer_label(-48.0), "YER ALTI");
        assert_eq!(world_layer_label(12.0), "YERYUZU");
        assert_eq!(world_layer_label(220.0), "GOKYUZU");
    }

    #[test]
    fn test_chunk_dist_bar_maps_min_max_and_clamps() {
        let ox = (1280 - HUD_WIDTH as i32) / 2;
        let oy = (720 - HUD_HEIGHT as i32) / 2;
        let y_mid = (oy + 88 + 32 + 14) as f32;
        let x_min = (ox + CHUNK_DIST_BAR_X) as f32;
        let x_mid = (ox + CHUNK_DIST_BAR_X + CHUNK_DIST_BAR_W / 2) as f32;
        let x_max = (ox + CHUNK_DIST_BAR_X + CHUNK_DIST_BAR_W) as f32;

        assert_eq!(chunk_dist_from_bar_hit(x_min, y_mid, 1280, 720, false), Some(CHUNK_DIST_MIN));
        assert_eq!(chunk_dist_from_bar_hit(x_max, y_mid, 1280, 720, false), Some(CHUNK_DIST_MAX));
        let mid = chunk_dist_from_bar_hit(x_mid, y_mid, 1280, 720, false).unwrap();
        assert!((mid as i32 - 130).abs() <= 4 && mid % CHUNK_DIST_STEP == 0);
        // Sürükleme sırasında (ignore_y = true) sınır dışına taşsa da min/max'a kırpılır.
        assert_eq!(chunk_dist_from_bar_hit(x_min - 200.0, 0.0, 1280, 720, true), Some(CHUNK_DIST_MIN));
        assert_eq!(chunk_dist_from_bar_hit(x_max + 200.0, 0.0, 1280, 720, true), Some(CHUNK_DIST_MAX));
        // Normal tıklamada bar dışı None döner.
        assert_eq!(chunk_dist_from_bar_hit(x_min - 40.0, y_mid, 1280, 720, false), None);
    }

    #[test]
    fn test_hud_segments_write_distinct_semantic_colors() {
        let mut canvas = DebugHudCanvas::new();
        canvas.draw_hud_bar_left_segments(
            8,
            &[
                ("FPS ", HUD_MUTED),
                ("60", HUD_GREEN),
                (" ", HUD_MUTED),
                ("GPU", HUD_CYAN),
                ("!", HUD_RED),
            ],
            Some(HUD_GOLD),
        );
        canvas.draw_hud_bar_right_segments(
            22,
            &[
                ("CHUNK ", HUD_MUTED),
                ("120/240", HUD_GREEN),
                (" YUK ", HUD_MUTED),
                ("900", HUD_RED),
            ],
            Some(HUD_RED),
        );
        let bytes = canvas.as_bytes();
        assert!(bytes.contains(&HUD_GREEN));
        assert!(bytes.contains(&HUD_GOLD));
        assert!(bytes.contains(&HUD_CYAN));
        assert!(bytes.contains(&HUD_RED));
    }
}
