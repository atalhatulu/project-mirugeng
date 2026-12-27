//! Canlı GPU Biyom Malzeme Palet Editörü (`U` tuşu).
//!
//! Orijinal renkleri kodda hiç değiştirmeden harici `biome_palettes.cfg` dosyasına
//! biyom bazlı R/G/B override değerleri yazar ve 0 ms gecikmeyle GPU SSBO'suna yükler.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use glam::Vec3;
use mirugeng_render::hud::{
    DebugHudCanvas, HUD_CYAN, HUD_GOLD, HUD_GREEN, HUD_MUTED, HUD_RED, HUD_WHITE,
};
use mirugeng_voxel::biome_gen::BiomeId;
use mirugeng_voxel::greedy_mesher::material_color_rgb;
use mirugeng_voxel::material;

pub const FOG_MAT_SENTINEL: u8 = 255;
pub const PANEL_W: usize = 300;
pub const PANEL_H: usize = 460;

#[derive(Clone, Copy, Debug)]
pub struct PaletteSlot {
    pub mat_id: u8,
    pub key: &'static str,
    pub label: &'static str,
}

pub const PALETTE_SLOTS: [PaletteSlot; 10] = [
    PaletteSlot { mat_id: material::SAND, key: "SAND", label: "KUM" },
    PaletteSlot { mat_id: material::GRASS, key: "GRASS", label: "CIMEN" },
    PaletteSlot { mat_id: material::RED_SANDSTONE, key: "RED_SANDSTONE", label: "KIZIL KUMTASI" },
    PaletteSlot { mat_id: material::DRIPSTONE, key: "DRIPSTONE", label: "KIRECTASI" },
    PaletteSlot { mat_id: material::STONE, key: "STONE", label: "TAS" },
    PaletteSlot { mat_id: material::BASALT, key: "BASALT", label: "BAZALT" },
    PaletteSlot { mat_id: material::DIRT, key: "DIRT", label: "TOPRAK" },
    PaletteSlot { mat_id: material::SNOW, key: "SNOW", label: "KAR" },
    PaletteSlot { mat_id: material::PACKED_ICE, key: "PACKED_ICE", label: "BUZ" },
    PaletteSlot { mat_id: FOG_MAT_SENTINEL, key: "FOG", label: "SIS TONU" },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    None,
    Changed,
    Saved,
    Reset,
    Closed,
}

pub fn biome_key(biome: BiomeId) -> &'static str {
    match biome {
        BiomeId::TemperateForest => "ORMAN",
        BiomeId::Taiga => "TAYGA",
        BiomeId::Desert => "COL",
        BiomeId::Jungle => "YAGMUR_ORMANI",
        BiomeId::Badlands => "KIZIL_KANYON",
        BiomeId::Volcanic => "VOLKANIK",
        BiomeId::Tundra => "KUTUP_TUNDRA",
        BiomeId::Mediterranean => "SICAK_KIYI",
        BiomeId::Swamp => "BATAKLIK",
        BiomeId::Plains => "OVA",
        BiomeId::Savanna => "SAVAN",
        BiomeId::AutumnBamboo => "BAMBU",
        BiomeId::Cappadocia => "KAPADOKYA",
    }
}

pub fn original_rgb(mat_id: u8) -> [u8; 3] {
    if mat_id == FOG_MAT_SENTINEL {
        [128, 128, 128]
    } else {
        material_color_rgb(mat_id)
    }
}

pub fn palette_path() -> PathBuf {
    let mut p = crate::settings::settings_path();
    p.set_file_name("biome_palettes.cfg");
    p
}

#[derive(Default)]
pub struct BiomePaletteEditor {
    pub open: bool,
    pub preview_original: bool,
    pub selected_slot: usize,
    pub custom_mat_id: Option<u8>,
    pub dragging_channel: Option<u8>,
    overrides: HashMap<String, HashMap<u8, [u8; 3]>>,
}

impl BiomePaletteEditor {
    pub fn active_mat_id(&self) -> u8 {
        self.custom_mat_id
            .unwrap_or_else(|| PALETTE_SLOTS[self.selected_slot.min(PALETTE_SLOTS.len() - 1)].mat_id)
    }

    pub fn active_mat_label(&self) -> String {
        if let Some(m) = self.custom_mat_id {
            format!("ELDEKI: {} (#{m})", material::tr_label(m))
        } else {
            PALETTE_SLOTS[self.selected_slot.min(PALETTE_SLOTS.len() - 1)]
                .label
                .to_string()
        }
    }

    pub fn select_held_material(&mut self, mat_id: u8) {
        if mat_id == 0 || mat_id >= 64 {
            return;
        }
        if let Some(idx) = PALETTE_SLOTS.iter().position(|s| s.mat_id == mat_id) {
            self.selected_slot = idx;
            self.custom_mat_id = None;
        } else {
            self.custom_mat_id = Some(mat_id);
        }
    }

    pub fn load_default() -> Self {
        Self::load_from(&palette_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let mut ed = Self::default();
        let Ok(text) = fs::read_to_string(path) else {
            return ed;
        };
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((lhs, rhs)) = line.split_once('=') else {
                continue;
            };
            let Some((b_key, m_key)) = lhs.trim().split_once('.') else {
                continue;
            };
            let m_key_str = m_key.trim();
            let mat_id = if let Some(slot) = PALETTE_SLOTS.iter().find(|s| s.key == m_key_str) {
                slot.mat_id
            } else if let Some(rest) = m_key_str.strip_prefix("MAT_") {
                let Ok(id) = rest.parse::<u8>() else {
                    continue;
                };
                if id == 0 || id >= 64 {
                    continue;
                }
                id
            } else {
                continue;
            };
            let parts: Vec<u8> = rhs
                .trim()
                .split(',')
                .filter_map(|v| v.trim().parse::<u8>().ok())
                .collect();
            if parts.len() == 3 {
                ed.overrides
                    .entry(b_key.trim().to_string())
                    .or_default()
                    .insert(mat_id, [parts[0], parts[1], parts[2]]);
            }
        }
        ed
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let mut out = String::from("# Mirugeng Biyom Renk Override Tablosu (Orijinal renkler korunur)\n");
        let mut bkeys: Vec<&String> = self.overrides.keys().collect();
        bkeys.sort();
        for bk in bkeys {
            let Some(map) = self.overrides.get(bk) else {
                continue;
            };
            for slot in &PALETTE_SLOTS {
                if let Some(&[r, g, b]) = map.get(&slot.mat_id) {
                    let [or, og, ob] = original_rgb(slot.mat_id);
                    out.push_str(&format!(
                        "{bk}.{} = {r},{g},{b} # ORJ: {or},{og},{ob}\n",
                        slot.key
                    ));
                }
            }
            let mut extra_ids: Vec<u8> = map
                .keys()
                .copied()
                .filter(|id| *id > 0 && *id < 64 && !PALETTE_SLOTS.iter().any(|s| s.mat_id == *id))
                .collect();
            extra_ids.sort();
            for mat_id in extra_ids {
                if let Some(&[r, g, b]) = map.get(&mat_id) {
                    let [or, og, ob] = original_rgb(mat_id);
                    out.push_str(&format!(
                        "{bk}.MAT_{mat_id} = {r},{g},{b} # ORJ: {or},{og},{ob}\n"
                    ));
                }
            }
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, out).map_err(|e| format!("Palet kaydedilemedi: {e}"))
    }

    pub fn save_to_disk(&self) -> Result<(), String> {
        self.save_to(&palette_path())
    }

    pub fn current_rgb(&self, biome: BiomeId, mat_id: u8) -> [u8; 3] {
        if self.preview_original {
            return original_rgb(mat_id);
        }
        self.overrides
            .get(biome_key(biome))
            .and_then(|m| m.get(&mat_id).copied())
            .unwrap_or_else(|| original_rgb(mat_id))
    }

    pub fn set_channel(&mut self, biome: BiomeId, mat_id: u8, ch: u8, val: u8) {
        let cur = self
            .overrides
            .get(biome_key(biome))
            .and_then(|m| m.get(&mat_id).copied())
            .unwrap_or_else(|| original_rgb(mat_id));
        let mut next = cur;
        if (ch as usize) < 3 {
            next[ch as usize] = val;
        }
        self.preview_original = false;
        self.overrides
            .entry(biome_key(biome).to_string())
            .or_default()
            .insert(mat_id, next);
    }

    pub fn reset_biome(&mut self, biome: BiomeId) {
        self.overrides.remove(biome_key(biome));
        self.preview_original = false;
    }

    pub fn build_gpu_palette(&self, biome: BiomeId) -> [[f32; 4]; 64] {
        let mut out = [[0.0f32; 4]; 64];
        if self.preview_original {
            return out;
        }
        if let Some(map) = self.overrides.get(biome_key(biome)) {
            for (&mat_id, &[r, g, b]) in map {
                if (mat_id as usize) < 64 {
                    out[mat_id as usize] = [
                        r as f32 / 255.0,
                        g as f32 / 255.0,
                        b as f32 / 255.0,
                        1.0,
                    ];
                }
            }
        }
        out
    }

    pub fn fog_tint_override(&self, biome: BiomeId) -> Option<Vec3> {
        if self.preview_original {
            return None;
        }
        self.overrides
            .get(biome_key(biome))
            .and_then(|m| m.get(&FOG_MAT_SENTINEL).copied())
            .map(|[r, g, b]| Vec3::new(r as f32 / 128.0, g as f32 / 128.0, b as f32 / 128.0))
    }

    #[inline]
    pub fn panel_origin(win_h: f32) -> (f32, f32) {
        (16.0, ((win_h - PANEL_H as f32) * 0.5).max(16.0))
    }

    pub fn draw_panel(&self, canvas: &mut DebugHudCanvas, biome: BiomeId) {
        canvas.set_pixel(493, 951, 3); // map_mode = 3 (palette editor)
        for y in 0..PANEL_H {
            for x in 0..PANEL_W {
                let border = x == 0 || y == 0 || x == PANEL_W - 1 || y == PANEL_H - 1;
                canvas.set_pixel(x, y, if border { HUD_CYAN } else { 0 });
            }
        }
        let bkey = biome_key(biome);
        canvas.draw_text_at(14, 14, &format!("PALET: {bkey}"), HUD_GOLD, 1);
        canvas.draw_text_at(PANEL_W - 22, 14, "X", HUD_RED, 1);

        for (i, slot) in PALETTE_SLOTS.iter().enumerate() {
            let ry = 38 + i * 20;
            let active = i == self.selected_slot;
            let has_ov = self
                .overrides
                .get(bkey)
                .is_some_and(|m| m.contains_key(&slot.mat_id));
            let mark = if active { ">" } else if has_ov { "*" } else { " " };
            let col = if active {
                HUD_GOLD
            } else if has_ov {
                HUD_GREEN
            } else {
                HUD_WHITE
            };
            canvas.draw_text_at(14, ry, &format!("{mark} {}", slot.label), col, 1);
        }

        let mat_id = self.active_mat_id();
        let org = original_rgb(mat_id);
        let cur = self.current_rgb(biome, mat_id);
        canvas.draw_text_at(14, 240, &self.active_mat_label(), HUD_CYAN, 1);

        // True-color swatches read by hud.frag
        canvas.set_pixel(100, 950, org[0]);
        canvas.set_pixel(101, 950, org[1]);
        canvas.set_pixel(102, 950, org[2]);
        canvas.set_pixel(103, 950, cur[0]);
        canvas.set_pixel(104, 950, cur[1]);
        canvas.set_pixel(105, 950, cur[2]);

        let ch_names = ["R", "G", "B"];
        let ch_cols = [HUD_RED, HUD_GREEN, HUD_CYAN];
        for ci in 0..3usize {
            let sy = 256 + ci * 32;
            canvas.draw_text_at(14, sy + 2, &format!("{} {:3}", ch_names[ci], cur[ci]), ch_cols[ci], 1);
            // Wide draggable progress bar x: 64..284 (width 220, height 14)
            let fill = ((cur[ci] as usize) * 220) / 255;
            for sx in 64..284usize {
                let rel = sx - 64;
                let is_thumb = rel >= fill.saturating_sub(1) && rel <= fill.saturating_add(1);
                let c = if is_thumb {
                    HUD_WHITE
                } else if rel <= fill {
                    ch_cols[ci]
                } else {
                    HUD_MUTED
                };
                for yy in sy..(sy + 14) {
                    canvas.set_pixel(sx, yy, c);
                }
            }
        }

        canvas.draw_text_at(16, 350, "ORJ", HUD_MUTED, 1);
        canvas.draw_text_at(154, 350, if self.preview_original { "ORJ MODU" } else { "YENI" }, HUD_WHITE, 1);

        // Action buttons row (y = 408..434)
        let ab_lbl = if self.preview_original { "YENI" } else { "ORJ" };
        canvas.draw_text_at(18, 416, ab_lbl, HUD_CYAN, 1);
        canvas.draw_text_at(106, 416, "SIFIRLA", HUD_RED, 1);
        canvas.draw_text_at(214, 416, "KAYDET", HUD_GREEN, 1);
    }

    pub fn handle_mouse_press(&mut self, px: f32, py: f32, win_h: f32, biome: BiomeId) -> PaletteAction {
        let (ox, oy) = Self::panel_origin(win_h);
        let lx = px - ox;
        let ly = py - oy;
        if lx < 0.0 || ly < 0.0 || lx >= PANEL_W as f32 || ly >= PANEL_H as f32 {
            return PaletteAction::None;
        }
        if ly < 32.0 && lx > (PANEL_W - 34) as f32 {
            self.open = false;
            self.dragging_channel = None;
            return PaletteAction::Closed;
        }
        if (34.0..238.0).contains(&ly) {
            let idx = ((ly - 34.0) / 20.0) as usize;
            if idx < PALETTE_SLOTS.len() {
                self.selected_slot = idx;
                self.custom_mat_id = None;
                return PaletteAction::Changed;
            }
        }
        let mat_id = self.active_mat_id();
        for ci in 0..3u8 {
            let sy = (256 + (ci as usize) * 32) as f32;
            if ly >= sy - 4.0 && ly <= sy + 18.0 && (64.0..=284.0).contains(&lx) {
                let v = (((lx - 64.0) / 220.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                self.set_channel(biome, mat_id, ci, v);
                self.dragging_channel = Some(ci);
                return PaletteAction::Changed;
            }
        }
        if (404.0..=442.0).contains(&ly) {
            if lx < 96.0 {
                self.preview_original = !self.preview_original;
                return PaletteAction::Changed;
            } else if lx < 198.0 {
                self.reset_biome(biome);
                return PaletteAction::Reset;
            } else {
                let _ = self.save_to_disk();
                return PaletteAction::Saved;
            }
        }
        PaletteAction::None
    }

    pub fn handle_mouse_move(&mut self, px: f32, win_h: f32, biome: BiomeId) -> bool {
        let Some(ci) = self.dragging_channel else {
            return false;
        };
        let (ox, _) = Self::panel_origin(win_h);
        let lx = px - ox;
        let v = (((lx - 64.0) / 220.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        let mat_id = self.active_mat_id();
        self.set_channel(biome, mat_id, ci, v);
        true
    }

    pub fn handle_mouse_release(&mut self) {
        self.dragging_channel = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_save_load_preview_and_reset() {
        let tmp = std::env::temp_dir().join("mirugeng_test_palette.cfg");
        let mut ed = BiomePaletteEditor::default();
        ed.set_channel(BiomeId::Desert, material::SAND, 0, 222);
        ed.set_channel(BiomeId::Desert, material::SAND, 1, 185);
        ed.set_channel(BiomeId::Desert, material::SAND, 2, 120);
        ed.select_held_material(material::VOLCANIC_SAND);
        assert_eq!(ed.active_mat_id(), material::VOLCANIC_SAND);
        ed.set_channel(BiomeId::Desert, material::VOLCANIC_SAND, 0, 90);
        ed.save_to(&tmp).expect("save palette");

        let mut loaded = BiomePaletteEditor::load_from(&tmp);
        let _ = fs::remove_file(&tmp);

        let gpu = loaded.build_gpu_palette(BiomeId::Desert);
        assert!(gpu[material::SAND as usize][3] > 0.5);
        assert!((gpu[material::SAND as usize][0] - 222.0 / 255.0).abs() < 0.01);
        assert!(gpu[material::VOLCANIC_SAND as usize][3] > 0.5);
        assert!((gpu[material::VOLCANIC_SAND as usize][0] - 90.0 / 255.0).abs() < 0.01);

        // Other biome remains unaffected.
        let other = loaded.build_gpu_palette(BiomeId::Tundra);
        assert_eq!(other[material::SAND as usize][3], 0.0);

        // Original preview disables all overrides.
        loaded.preview_original = true;
        let orig = loaded.build_gpu_palette(BiomeId::Desert);
        assert_eq!(orig[material::SAND as usize][3], 0.0);

        // Reset clears only Desert.
        loaded.reset_biome(BiomeId::Desert);
        assert_eq!(loaded.build_gpu_palette(BiomeId::Desert)[material::SAND as usize][3], 0.0);
    }
}
