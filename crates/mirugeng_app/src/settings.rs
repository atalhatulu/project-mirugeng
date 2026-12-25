//! Kalıcı kullanıcı ayarları (`settings.cfg`): pencere, görüntü, LOD, ses ve detaylı debug tercihlerini
//! güvenli biçimde diske yazar/okur (`MIRUGENG_NO_SAVE=1` iken yazma atlanır).

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings {
    // Görüntü
    pub windowed_mode: bool,
    pub window_res_idx: usize,
    pub fps_limit: u32,
    pub lod_quality: u8,
    pub render_chunks: u16,
    pub fsr_mode: u8,
    pub shadows_enabled: bool,
    pub gi_quality: u8,
    pub cloud_mode: u32,
    pub god_rays_enabled: bool,
    pub bloom_enabled: bool,
    pub auto_exposure_enabled: bool,
    pub dof_mode: u8,
    pub camera_feel_enabled: bool,
    pub visual_style: u8,
    pub cirrus_enabled: bool,
    pub mirror_bounces: u32,
    // Ses
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
    // Debug ve Gelişmiş
    pub debug_menu_enabled: bool,
    pub fog_density_mult: f32,
    pub forest_mist_mult: f32,
    pub chunk_drain_per_frame: usize,
    pub forward_shift_ratio: f32,
    pub cloud_min_y: f32,
    pub cloud_max_y: f32,
    pub cloud_coverage: f32,
    pub water_enabled: bool,
    pub hiz_cull_enabled: bool,
    pub greedy_meshing_enabled: bool,
    pub show_chunk_borders: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            windowed_mode: true,
            window_res_idx: 0,
            fps_limit: 0,
            lod_quality: 2,
            render_chunks: 256,
            fsr_mode: 0,
            shadows_enabled: true,
            gi_quality: 2,
            cloud_mode: 2,
            god_rays_enabled: true,
            bloom_enabled: true,
            auto_exposure_enabled: true,
            dof_mode: 1,
            camera_feel_enabled: true,
            visual_style: 0,
            cirrus_enabled: true,
            mirror_bounces: 2,
            master_volume: 0.80,
            sfx_volume: 0.85,
            ambience_volume: 0.55,
            debug_menu_enabled: false,
            fog_density_mult: 1.0,
            forest_mist_mult: 1.0,
            chunk_drain_per_frame: 12,
            forward_shift_ratio: 0.0,
            cloud_min_y: 410.0,
            cloud_max_y: 760.0,
            cloud_coverage: 0.56,
            water_enabled: true,
            hiz_cull_enabled: true,
            greedy_meshing_enabled: true,
            show_chunk_borders: false,
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Ok(p) = std::env::var("MIRUGENG_SETTINGS_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let save = crate::save_system::save_path();
    let dir = save.parent().unwrap_or_else(|| Path::new("."));
    dir.join("settings.cfg")
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "acik" => Some(true),
        "0" | "false" | "no" | "off" | "kapali" => Some(false),
        _ => None,
    }
}

fn parse_f32_clamped(v: &str, min: f32, max: f32) -> Option<f32> {
    let f = v.trim().parse::<f32>().ok()?;
    if f.is_finite() {
        Some(f.clamp(min, max))
    } else {
        None
    }
}

pub fn load_settings() -> AppSettings {
    load_settings_from(&settings_path())
}

pub fn load_settings_from(path: &Path) -> AppSettings {
    let mut s = AppSettings::default();
    let Ok(text) = fs::read_to_string(path) else {
        return s;
    };
    let max_res_idx = crate::WINDOW_RESOLUTIONS.len().saturating_sub(1);
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "windowed_mode" => {
                if let Some(b) = parse_bool(val) {
                    s.windowed_mode = b;
                }
            }
            "window_res_idx" => {
                if let Ok(n) = val.parse::<usize>() {
                    s.window_res_idx = n.min(max_res_idx);
                }
            }
            "fps_limit" => {
                if let Ok(n) = val.parse::<u32>() {
                    s.fps_limit = if n > 0 { 60 } else { 0 };
                }
            }
            "lod_quality" => {
                if let Ok(n) = val.parse::<u8>() {
                    s.lod_quality = n.min(3);
                }
            }
            "render_chunks" => {
                if let Ok(n) = val.parse::<u16>() {
                    s.render_chunks = n.clamp(4, 256);
                }
            }
            "fsr_mode" => {
                if let Ok(n) = val.parse::<u8>() {
                    s.fsr_mode = n.min(3);
                }
            }
            "shadows_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.shadows_enabled = b;
                }
            }
            "gi_quality" => {
                if let Ok(n) = val.parse::<u8>() {
                    s.gi_quality = n.min(3);
                }
            }
            "cloud_mode" => {
                if let Ok(n) = val.parse::<u32>() {
                    s.cloud_mode = n.min(3);
                }
            }
            "god_rays_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.god_rays_enabled = b;
                }
            }
            "bloom_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.bloom_enabled = b;
                }
            }
            "auto_exposure_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.auto_exposure_enabled = b;
                }
            }
            "dof_mode" => {
                if let Ok(n) = val.parse::<u8>() {
                    s.dof_mode = n.min(2);
                }
            }
            "camera_feel_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.camera_feel_enabled = b;
                }
            }
            "visual_style" => {
                if let Ok(n) = val.parse::<u8>() {
                    s.visual_style = n.min(1);
                }
            }
            "cirrus_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.cirrus_enabled = b;
                }
            }
            "mirror_bounces" => {
                if let Ok(n) = val.parse::<u32>() {
                    s.mirror_bounces = n.clamp(1, 4);
                }
            }
            "master_volume" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 1.0) {
                    s.master_volume = f;
                }
            }
            "sfx_volume" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 1.0) {
                    s.sfx_volume = f;
                }
            }
            "ambience_volume" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 1.0) {
                    s.ambience_volume = f;
                }
            }
            "debug_menu_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.debug_menu_enabled = b;
                }
            }
            "fog_density_mult" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 4.0) {
                    s.fog_density_mult = f;
                }
            }
            "forest_mist_mult" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 3.0) {
                    s.forest_mist_mult = f;
                }
            }
            "chunk_drain_per_frame" => {
                if let Ok(n) = val.parse::<usize>() {
                    s.chunk_drain_per_frame = n.clamp(4, 48);
                }
            }
            "forward_shift_ratio" => {
                if let Some(f) = parse_f32_clamped(val, 0.0, 0.5) {
                    s.forward_shift_ratio = f;
                }
            }
            "cloud_min_y" => {
                if let Some(f) = parse_f32_clamped(val, 200.0, 1040.0) {
                    s.cloud_min_y = f;
                }
            }
            "cloud_max_y" => {
                if let Some(f) = parse_f32_clamped(val, 260.0, 1100.0) {
                    s.cloud_max_y = f;
                }
            }
            "cloud_coverage" => {
                if let Some(f) = parse_f32_clamped(val, 0.10, 0.95) {
                    s.cloud_coverage = f;
                }
            }
            "water_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.water_enabled = b;
                }
            }
            "hiz_cull_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.hiz_cull_enabled = b;
                }
            }
            "greedy_meshing_enabled" => {
                if let Some(b) = parse_bool(val) {
                    s.greedy_meshing_enabled = b;
                }
            }
            "show_chunk_borders" => {
                if let Some(b) = parse_bool(val) {
                    s.show_chunk_borders = b;
                }
            }
            _ => {}
        }
    }
    if s.cloud_max_y < s.cloud_min_y + 60.0 {
        s.cloud_max_y = (s.cloud_min_y + 60.0).min(1100.0);
    }
    s
}

pub fn save_settings(s: &AppSettings) -> Result<(), String> {
    if !crate::save_system::autosave_enabled() {
        return Ok(());
    }
    save_settings_to(&settings_path(), s)
}

pub fn save_settings_to(path: &Path, s: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("ayar klasoru olusturulamadi: {e}"))?;
        }
    }
    let body = format!(
        "# Mirugeng kalici ayarlar\n\
         windowed_mode={}\n\
         window_res_idx={}\n\
         fps_limit={}\n\
         lod_quality={}\n\
         render_chunks={}\n\
         fsr_mode={}\n\
         shadows_enabled={}\n\
         gi_quality={}\n\
         cloud_mode={}\n\
         god_rays_enabled={}\n\
         bloom_enabled={}\n\
         auto_exposure_enabled={}\n\
         dof_mode={}\n\
         camera_feel_enabled={}\n\
         visual_style={}\n\
         cirrus_enabled={}\n\
         mirror_bounces={}\n\
         master_volume={:.3}\n\
         sfx_volume={:.3}\n\
         ambience_volume={:.3}\n\
         debug_menu_enabled={}\n\
         fog_density_mult={:.3}\n\
         forest_mist_mult={:.3}\n\
         chunk_drain_per_frame={}\n\
         forward_shift_ratio={:.3}\n\
         cloud_min_y={:.1}\n\
         cloud_max_y={:.1}\n\
         cloud_coverage={:.3}\n\
         water_enabled={}\n\
         hiz_cull_enabled={}\n\
         greedy_meshing_enabled={}\n\
         show_chunk_borders={}\n",
        s.windowed_mode,
        s.window_res_idx,
        s.fps_limit,
        s.lod_quality,
        s.render_chunks.clamp(4, 256),
        s.fsr_mode,
        s.shadows_enabled,
        s.gi_quality,
        s.cloud_mode,
        s.god_rays_enabled,
        s.bloom_enabled,
        s.auto_exposure_enabled,
        s.dof_mode,
        s.camera_feel_enabled,
        s.visual_style.min(1),
        s.cirrus_enabled,
        s.mirror_bounces,
        s.master_volume.clamp(0.0, 1.0),
        s.sfx_volume.clamp(0.0, 1.0),
        s.ambience_volume.clamp(0.0, 1.0),
        s.debug_menu_enabled,
        s.fog_density_mult.clamp(0.0, 4.0),
        s.forest_mist_mult.clamp(0.0, 3.0),
        s.chunk_drain_per_frame.clamp(4, 48),
        s.forward_shift_ratio.clamp(0.0, 0.5),
        s.cloud_min_y.clamp(200.0, 1040.0),
        s.cloud_max_y.clamp(260.0, 1100.0),
        s.cloud_coverage.clamp(0.10, 0.95),
        s.water_enabled,
        s.hiz_cull_enabled,
        s.greedy_meshing_enabled,
        s.show_chunk_borders,
    );
    let tmp_path = path.with_extension("cfg.tmp");
    fs::write(&tmp_path, body).map_err(|e| format!("gecici ayar dosyasi yazilamadi: {e}"))?;
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("ayar dosyasi tasinamadi: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_tmp(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("mirugeng_{tag}_{}_{nanos}.cfg", std::process::id()))
    }

    #[test]
    fn test_settings_roundtrip_all_fields() {
        let path = unique_tmp("settings_roundtrip");
        let expected = AppSettings {
            windowed_mode: false,
            window_res_idx: 1,
            fps_limit: 60,
            lod_quality: 3,
            render_chunks: 64,
            fsr_mode: 2,
            shadows_enabled: false,
            gi_quality: 1,
            cloud_mode: 3,
            god_rays_enabled: false,
            bloom_enabled: false,
            auto_exposure_enabled: false,
            dof_mode: 2,
            camera_feel_enabled: false,
            visual_style: 1,
            cirrus_enabled: false,
            mirror_bounces: 4,
            master_volume: 0.42,
            sfx_volume: 0.65,
            ambience_volume: 0.25,
            debug_menu_enabled: true,
            fog_density_mult: 1.75,
            forest_mist_mult: 0.50,
            chunk_drain_per_frame: 24,
            forward_shift_ratio: 0.20,
            cloud_min_y: 360.0,
            cloud_max_y: 620.0,
            cloud_coverage: 0.72,
            water_enabled: false,
            hiz_cull_enabled: false,
            greedy_meshing_enabled: false,
            show_chunk_borders: true,
        };
        save_settings_to(&path, &expected).expect("settings yazilmali");
        let loaded = load_settings_from(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(loaded, expected);
    }

    #[test]
    fn test_settings_missing_returns_default_and_corrupt_clamps() {
        let missing = unique_tmp("settings_missing");
        assert_eq!(load_settings_from(&missing), AppSettings::default());

        let corrupt = unique_tmp("settings_corrupt");
        fs::write(
            &corrupt,
            "# bozuk dosya\n\
             master_volume=NaN\n\
             sfx_volume=9.5\n\
             ambience_volume=-2.0\n\
             lod_quality=99\n\
             fsr_mode=42\n\
             mirror_bounces=0\n\
             cloud_min_y=900\n\
             cloud_max_y=300\n\
             debug_menu_enabled=true\n\
             bilinmeyen_anahtar=abc\n",
        )
        .expect("bozuk settings yazilmali");
        let s = load_settings_from(&corrupt);
        let _ = fs::remove_file(&corrupt);
        assert!((s.master_volume - 0.80).abs() < 1e-3);
        assert!((s.sfx_volume - 1.0).abs() < 1e-3);
        assert!((s.ambience_volume - 0.0).abs() < 1e-3);
        assert_eq!(s.lod_quality, 3);
        assert_eq!(s.fsr_mode, 3);
        assert_eq!(s.mirror_bounces, 1);
        assert!(s.cloud_max_y >= s.cloud_min_y + 60.0);
        assert!(s.debug_menu_enabled);
    }
}
