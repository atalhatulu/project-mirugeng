//! Klavye kısayolları, hareket tuşları ve hata ayıklama tuşları.

use std::time::Instant;

use winit::event::{ElementState, KeyEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::{MirugengApp, DOUBLE_TAP_WINDOW_SECS};

impl MirugengApp {
    pub(super) fn handle_keyboard_input(
        &mut self,
        _event_loop: &ActiveEventLoop,
        event: KeyEvent,
    ) {
        if let PhysicalKey::Code(code) = event.physical_key {
            if self.chat.open {
                if event.state == ElementState::Pressed {
                    if code == KeyCode::Escape {
                        if !event.repeat {
                            self.close_chat();
                        }
                        return;
                    }
                    if code == KeyCode::Enter {
                        if !event.repeat {
                            self.submit_chat_input();
                        }
                        return;
                    }
                    if code == KeyCode::Tab {
                        if !event.repeat && self.chat.apply_first_suggestion() {
                            self.menu_dirty = true;
                        }
                        return;
                    }
                    if code == KeyCode::Backspace {
                        if self.chat.input.pop().is_some() {
                            self.menu_dirty = true;
                        }
                        return;
                    }
                    if code == KeyCode::Delete {
                        self.chat.input.clear();
                        self.menu_dirty = true;
                        return;
                    }
                    if code == KeyCode::ArrowUp {
                        self.chat.recall_history(-1);
                        self.menu_dirty = true;
                        return;
                    }
                    if code == KeyCode::ArrowDown {
                        self.chat.recall_history(1);
                        self.menu_dirty = true;
                        return;
                    }
                    if let Some(text) = event.text.as_ref() {
                        let mut changed = false;
                        for ch in text.chars() {
                            if !ch.is_control() && self.chat.input.chars().count() < 180 {
                                self.chat.input.push(ch);
                                changed = true;
                            }
                        }
                        if changed {
                            self.menu_dirty = true;
                        }
                    }
                }
                return;
            }
            if self.worlds_panel_open {
                if event.state == ElementState::Pressed {
                    if code == KeyCode::Escape {
                        if !event.repeat {
                            if self.world_manager.pending_delete_idx.take().is_some() {
                                self.world_manager.status_msg = "SILME IPTAL EDILDI".to_string();
                                self.menu_dirty = true;
                                self.audio.play(crate::audio::SoundId::UiClick);
                            } else {
                                self.close_worlds_panel(true);
                            }
                        }
                        return;
                    }
                    if code == KeyCode::F4 && !event.repeat {
                        self.close_worlds_panel(true);
                        return;
                    }
                    if code == KeyCode::Tab && !event.repeat {
                        self.world_text_focus = match self.world_text_focus {
                            1 => 2,
                            _ => 1,
                        };
                        self.menu_dirty = true;
                        return;
                    }
                    if code == KeyCode::Enter && !event.repeat {
                        if self.world_text_focus != 0 {
                            self.world_text_focus = 0;
                            self.world_manager.status_msg.clear();
                            self.menu_dirty = true;
                        }
                        return;
                    }
                    if self.world_text_focus != 0 {
                        if code == KeyCode::Backspace {
                            let changed = if self.world_text_focus == 1 {
                                self.world_manager.new_world_name.pop().is_some()
                            } else {
                                self.world_manager.new_world_seed.pop().is_some()
                            };
                            if changed {
                                self.menu_dirty = true;
                            }
                            return;
                        }
                        if let Some(text) = event.text.as_ref() {
                            let mut changed = false;
                            for ch in text.chars() {
                                if ch.is_control() {
                                    continue;
                                }
                                if self.world_text_focus == 1 {
                                    if (ch.is_ascii_alphanumeric()
                                        || ch == ' '
                                        || ch == '-'
                                        || ch == '_')
                                        && self.world_manager.new_world_name.len() < 32
                                    {
                                        self.world_manager
                                            .new_world_name
                                            .push(ch.to_ascii_uppercase());
                                        changed = true;
                                    }
                                } else if self.world_text_focus == 2
                                    && (ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                                    && self.world_manager.new_world_seed.len() < 16
                                {
                                    self.world_manager.new_world_seed.push(ch);
                                    changed = true;
                                }
                            }
                            if changed {
                                self.menu_dirty = true;
                            }
                        }
                        return;
                    }
                }
                return;
            }
            match event.state {
                ElementState::Pressed => {
                    if code == KeyCode::Escape {
                        if !event.repeat {
                            if self.tool_mode == crate::build_mode::ToolMode::Build
                                && (self.build.drag_start.is_some()
                                    || self.build.locked_preview.is_some()
                                    || self.build.blueprint_active)
                            {
                                if self.build.blueprint_active {
                                    self.build.blueprint_active = false;
                                    self.build.locked_preview = None;
                                } else {
                                    self.build.drag_start = None;
                                    self.build.drag_start_normal = None;
                                    self.build.drag_extra_y = 0;
                                    self.build.locked_preview = None;
                                }
                                self.menu_dirty = true;
                                self.audio.play(crate::audio::SoundId::UiClick);
                                return;
                            }
                            if self.mode_wheel.open {
                                self.close_mode_wheel(false);
                                return;
                            }
                            if self.open_station.is_open() {
                                self.close_station();
                                self.set_cursor_lock(true);
                                return;
                            }
                            if self.inventory.open {
                                if self.inventory.ui_tab == 2 && self.inventory.creative_search_focused {
                                    self.inventory.creative_search_focused = false;
                                    self.menu_dirty = true;
                                    return;
                                }
                                if !self.close_inventory() {
                                    return;
                                }
                            } else if self.menu_open {
                                self.menu_open = false;
                                if self.dragging_chunk_dist {
                                    self.dragging_chunk_dist = false;
                                    self.persist_settings(false);
                                }
                            } else {
                                self.menu_open = true;
                                self.hovered_menu_idx = None;
                                self.pressed_keys.clear();
                                self.right_mouse_looking = false;
                                self.bow_drawing = false;
                                self.bow_draw_secs = 0.0;
                                self.stop_hold_mining();
                                self.build.paint_held = false;
                                self.build.last_paint_pos = None;
                                self.set_cursor_lock(false);
                            }
                            self.menu_dirty = true;
                            if !self.menu_open {
                                self.set_cursor_lock(true);
                            }
                        }
                        return;
                    }
                    if !event.repeat {
        if code == KeyCode::KeyF
            && !self.menu_open
            && !self.inventory.open
            && !self.open_station.is_open()
        {
            self.bow_drawing = false;
            self.bow_draw_secs = 0.0;
            self.shield_blocking = false;
            self.shield_block_age_s = 0.0;
            self.open_mode_wheel();
            return;
        }
        if self.world_map.open {
            if self.world_map.biome_search_focused {
                match code {
                    KeyCode::Escape | KeyCode::Enter => {
                        self.world_map.biome_search_focused = false;
                        self.menu_dirty = true;
                    }
                    KeyCode::Backspace => {
                        self.world_map.biome_search_query.pop();
                        self.world_map.biome_scroll = 0;
                        self.menu_dirty = true;
                    }
                    _ => {
                        if let Some(text) = event.text.as_ref() {
                            for ch in text.chars() {
                                if (ch.is_ascii_alphanumeric() || ch == ' ' || ch == '+')
                                    && self.world_map.biome_search_query.len() < 16
                                {
                                    self.world_map
                                        .biome_search_query
                                        .push(ch.to_ascii_uppercase());
                                    self.world_map.biome_scroll = 0;
                                }
                            }
                            self.menu_dirty = true;
                        }
                    }
                }
                return;
            }
            match code {
                KeyCode::KeyM | KeyCode::Escape => {
                    self.world_map.close();
                    self.set_cursor_lock(true);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyL => {
                    self.world_map.layers_panel_open = !self.world_map.layers_panel_open;
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::Digit1 => {
                    self.world_map.set_layer(crate::world_map::MapLayer::Sky);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::Digit2 => {
                    self.world_map.set_layer(crate::world_map::MapLayer::Surface);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::Digit3 => {
                    self.world_map.set_layer(crate::world_map::MapLayer::Underground);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyQ => {
                    self.world_map.step_layer_row(-1);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyG => {
                    self.world_map.fog_of_war_enabled = !self.world_map.fog_of_war_enabled;
                    let msg = if self.world_map.fog_of_war_enabled {
                        "SIS: ACIK"
                    } else {
                        "SIS: KAPALI"
                    };
                    self.toasts.push(msg, mirugeng_render::hud::HUD_CYAN);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyE => {
                    self.world_map.step_layer_row(1);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyC => {
                    self.world_map.reset_pan();
                    self.menu_dirty = true;
                }
                KeyCode::Equal | KeyCode::NumpadAdd => {
                    self.world_map.zoom_in();
                    self.menu_dirty = true;
                }
                KeyCode::Minus | KeyCode::NumpadSubtract => {
                    self.world_map.zoom_out();
                    self.menu_dirty = true;
                }
                KeyCode::KeyW
                | KeyCode::KeyA
                | KeyCode::KeyS
                | KeyCode::KeyD
                | KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::ShiftLeft
                | KeyCode::ShiftRight => {
                    self.pressed_keys.insert(code);
                }
                KeyCode::KeyB => {
                    self.world_map.biome_panel_open = !self.world_map.biome_panel_open;
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyT => {
                    let wp = self
                        .world_map
                        .target_world_pos(self.player.feet_position_f32(), self.seed);
                    self.player.feet_pos = wp.as_dvec3() + glam::DVec3::Y * 1.5;
                    self.player.vel_y = 0.0;
                    self.player.glide_vel = glam::Vec3::ZERO;
                    self.player.grounded = false;
                    self.world_map.close();
                    self.set_cursor_lock(true);
                    self.toasts.push("ISINLANDI", mirugeng_render::hud::HUD_GREEN);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyV => {
                    self.debug_lod_colors = !self.debug_lod_colors;
                    self.toasts.push(
                        if self.debug_lod_colors {
                            "LOD RENKLERI ACIK (L0..L7)"
                        } else {
                            "LOD RENKLERI KAPALI"
                        },
                        mirugeng_render::hud::HUD_CYAN,
                    );
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                KeyCode::KeyR => {
                    if self.world_map.layer == crate::world_map::MapLayer::Underground {
                        self.world_map.reset_camera_view();
                        self.toasts.push("KAMERA SIFIRLANDI", mirugeng_render::hud::HUD_CYAN);
                        self.audio.play(crate::audio::SoundId::UiClick);
                    } else if self.world_map.is_3d_camera_active() {
                        let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                            || self.pressed_keys.contains(&KeyCode::ShiftRight);
                        if shift_held || !self.world_map.player_view_stream_debug {
                            self.world_map.player_view_stream_debug = true;
                            self.reload_all_chunks_for_stream_debug();
                            self.toasts.push(
                                "SIFIRDAN YUKLENIYOR (OYUNCU BAKISI)",
                                mirugeng_render::hud::HUD_GOLD,
                            );
                        } else {
                            self.world_map.player_view_stream_debug = false;
                            self.toasts.push(
                                "AKIS: HARITA KAMERASI",
                                mirugeng_render::hud::HUD_CYAN,
                            );
                        }
                        self.audio.play(crate::audio::SoundId::UiClick);
                    } else {
                        self.world_map.shift_cave_depth(10.0);
                    }
                    self.menu_dirty = true;
                }
                KeyCode::KeyF => {
                    if self.world_map.is_3d_camera_active() {
                        let wp = self
                            .world_map
                            .target_world_pos(self.player.feet_position_f32(), self.seed);
                        let name = format!("ISARET {}", self.chat.waypoints.len() + 1);
                        self.chat.waypoints.push((name, wp.as_dvec3()));
                        self.toasts.push("ISARET KONULDU", mirugeng_render::hud::HUD_CYAN);
                    } else {
                        self.world_map.shift_cave_depth(-10.0);
                    }
                    self.menu_dirty = true;
                }
                _ => {}
            }
            return;
        }
        if code == KeyCode::KeyM
            && !self.menu_open
            && !self.inventory.open
            && !self.open_station.is_open()
            && !self.mode_wheel.open
        {
            let pos = self.player.feet_position_f32();
            let ground_y = mirugeng_voxel::greedy_mesher::sample_landscape_height_m(
                pos.x, pos.z, self.seed,
            );
            self.world_map.open_auto(pos, pos.y < ground_y - 3.0);
            self.world_map
                .mark_seen_cone(pos, (self.player.yaw.cos(), self.player.yaw.sin()));
            self.set_cursor_lock(false);
            if let Some(st) = self.render.as_ref() {
                st.window.set_cursor_visible(false);
            }
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return;
        }
        if code == KeyCode::KeyN
            && !self.menu_open
            && !self.inventory.open
            && !self.open_station.is_open()
            && !self.mode_wheel.open
        {
            if self.tool_mode == crate::build_mode::ToolMode::Build {
                self.build.eraser_mode = !self.build.eraser_mode;
                let msg = if self.build.eraser_mode {
                    "INSA SILGISI: ACIK (SOL TIK: SIL)"
                } else {
                    "INSA SILGISI: KAPALI"
                };
                self.toasts.push(msg, mirugeng_render::hud::HUD_GOLD);
            } else {
                self.carve_sphere_mode = !self.carve_sphere_mode;
                let msg = if self.carve_sphere_mode {
                    "KIRMA SEKLI: DAIRESEL (KURE)"
                } else {
                    "KIRMA SEKLI: KARE (KUP)"
                };
                self.toasts.push(msg, mirugeng_render::hud::HUD_CYAN);
            }
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return;
        }
        if code == KeyCode::Digit0
            && !self.menu_open
            && !self.inventory.open
            && !self.open_station.is_open()
            && !self.mode_wheel.open
        {
            self.shield_blocking = false;
            self.shield_block_age_s = 0.0;
            if self.inventory.swap_offhand() {
                self.apply_active_hotbar_item();
                self.audio.play(crate::audio::SoundId::UiClick);
                self.menu_dirty = true;
            }
            return;
        }
                        if self.mode_wheel.open {
                            return;
                        }
                        if code == KeyCode::Tab && !self.menu_open {
                            if self.open_station.is_open() {
                                self.close_station();
                                self.set_cursor_lock(true);
                                return;
                            }
                            self.bow_drawing = false;
                            self.bow_draw_secs = 0.0;
                            self.toggle_inventory();
                            return;
                        }
                        if self.open_station.is_open() {
                            if code == KeyCode::ShiftLeft || code == KeyCode::ShiftRight {
                                self.pressed_keys.insert(code);
                            }
                            return;
                        }
                        if self.inventory.open {
                            if self.inventory.ui_tab == 2 && self.inventory.creative_search_focused {
                                if code == KeyCode::Backspace {
                                    self.inventory.pop_creative_search_char();
                                    self.menu_dirty = true;
                                    return;
                                }
                                if code == KeyCode::Enter {
                                    self.inventory.creative_search_focused = false;
                                    self.menu_dirty = true;
                                    return;
                                }
                                if let Some(text) = event.text.as_ref() {
                                    let mut changed = false;
                                    for ch in text.chars() {
                                        if !ch.is_control() && ch.is_ascii() {
                                            self.inventory.push_creative_search_char(ch);
                                            changed = true;
                                        }
                                    }
                                    if changed {
                                        self.menu_dirty = true;
                                    }
                                    return;
                                }
                            }
                            if code == KeyCode::ShiftLeft || code == KeyCode::ShiftRight {
                                self.pressed_keys.insert(code);
                                return;
                            }
                            let slot_opt = match code {
                                KeyCode::Digit1 => Some(0),
                                KeyCode::Digit2 => Some(1),
                                KeyCode::Digit3 => Some(2),
                                KeyCode::Digit4 => Some(3),
                                KeyCode::Digit5 => Some(4),
                                KeyCode::Digit6 => Some(5),
                                KeyCode::Digit7 => Some(6),
                                KeyCode::Digit8 => Some(7),
                                KeyCode::Digit9 => Some(8),
                                _ => None,
                            };
                            if let Some(s) = slot_opt {
                                self.bow_drawing = false;
                                self.bow_draw_secs = 0.0;
                                self.select_hotbar_slot(s);
                                self.audio.play(crate::audio::SoundId::UiClick);
                            }
                            return;
                        }
                        if self.menu_open {
                            if code == KeyCode::F11 {
                                self.toggle_fullscreen();
                            } else if code == KeyCode::F4 {
                                self.open_worlds_panel();
                            }
                            return;
                        }
                        let ctrl_held = self.pressed_keys.contains(&KeyCode::ControlLeft)
                            || self.pressed_keys.contains(&KeyCode::ControlRight);
                        let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                            || self.pressed_keys.contains(&KeyCode::ShiftRight);
                        match code {
                            KeyCode::Space => {
                                let now = Instant::now();
                                if self.player.grounded
                                    && !self.player.fly_mode
                                    && !self.player.glide_mode
                                {
                                    self.audio.play(crate::audio::SoundId::Jump);
                                }
                                if self.game_mode == crate::chat::GameMode::Creative {
                                    if !self.player.grounded
                                        && !self.player.fly_mode
                                        && !self.player.glide_mode
                                        && self.player.vel_y < -2.0
                                    {
                                        self.player.toggle_glide();
                                        // Ilk dokunus suzulmeyi acar; cift dokunus ayni pencerede
                                        // ucusu (FLY) acabilmeli diye zaman damgasini koruyoruz.
                                        self.last_space_press = Some(now);
                                    } else if let Some(prev) = self.last_space_press {
                                        if now.duration_since(prev).as_secs_f32()
                                            <= DOUBLE_TAP_WINDOW_SECS
                                        {
                                            self.player.glide_mode = false;
                                            self.player.fly_mode = !self.player.fly_mode;
                                            self.player.vel_y = 0.0;
                                            self.last_space_press = None;
                                        } else {
                                            self.last_space_press = Some(now);
                                        }
                                    } else {
                                        self.last_space_press = Some(now);
                                    }
                                } else if !self.player.grounded && !self.player.fly_mode {
                                    if self.player.glide_mode {
                                        self.player.toggle_glide();
                                        self.menu_dirty = true;
                                    } else if self.player.vel_y < -1.5
                                        && self.inventory.equipped_glider_tier().is_some()
                                    {
                                        self.player.toggle_glide();
                                        self.audio.play(crate::audio::SoundId::BowRelease);
                                        self.menu_dirty = true;
                                    }
                                }
                            }
                            KeyCode::Enter => {
                                self.bow_drawing = false;
                                self.bow_draw_secs = 0.0;
                                self.open_chat();
                            }
                            KeyCode::KeyG => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    self.build.ghost_mode = !self.build.ghost_mode;
                                    let msg = if self.build.ghost_mode {
                                        "HAYALET PLAN MODU: ACIK (SOL: PLAN | E: DOLDUR | SHIFT+E: HEPSI)"
                                    } else {
                                        "HAYALET PLAN MODU: KAPALI"
                                    };
                                    self.toasts.push(msg, mirugeng_render::hud::HUD_CYAN);
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                    self.menu_dirty = true;
                                } else if self.tool_mode == crate::build_mode::ToolMode::DestroyPhysics
                                    && (self.area_demolish.active
                                        || self.player.grounded
                                        || self.game_mode == crate::chat::GameMode::Survival)
                                {
                                    self.area_demolish.toggle();
                                    let msg = if self.area_demolish.active {
                                        "ALAN YIKIM MODU: ACIK (SAG: BASLA / SOL: ONAYLA)"
                                    } else {
                                        "ALAN YIKIM MODU: KAPALI"
                                    };
                                    self.toasts.push(msg, mirugeng_render::hud::HUD_CYAN);
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                    self.menu_dirty = true;
                                } else if self.game_mode == crate::chat::GameMode::Creative {
                                    self.player.toggle_glide();
                                    self.menu_dirty = true;
                                }
                            }
                            KeyCode::Backspace | KeyCode::Delete => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    self.perform_build_undo();
                                }
                            }
                            KeyCode::KeyI => {
                                // Ayrı inşa tuşu: Normal ↔ İnşa modu.
                                self.bow_drawing = false;
                                self.bow_draw_secs = 0.0;
                                self.toggle_build_mode();
                            }
                            KeyCode::KeyB => {
                                if self.palette_editor.open {
                                    self.palette_editor.open = false;
                                    self.palette_editor.handle_mouse_release();
                                    self.set_cursor_lock(true);
                                    self.menu_dirty = true;
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    self.build.shape = self.build.shape.next();
                                    self.menu_dirty = true;
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                } else {
                                    if let Some(st) = self.inventory.active_stack() {
                                        let mat = crate::inventory::material_for_item(st.item);
                                        if mat != mirugeng_voxel::material::AIR && mat < 64 {
                                            self.palette_editor.select_held_material(mat);
                                        }
                                    }
                                    self.palette_editor.open = true;
                                    self.menu_open = false;
                                    self.world_map.close();
                                    self.set_cursor_lock(false);
                                    self.menu_dirty = true;
                                }
                            }
                            KeyCode::KeyE => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.try_fill_ghost_plans(false)
                                {
                                    self.menu_dirty = true;
                                } else if self.try_interact_bed_under_crosshair() {
                                    self.menu_dirty = true;
                                } else if self.try_interact_door_under_crosshair() {
                                    self.menu_dirty = true;
                                } else if self.try_interact_furnace_under_crosshair() {
                                    self.menu_dirty = true;
                                } else if self.try_interact_chest_under_crosshair() {
                                    self.menu_dirty = true;
                                } else if self.try_interact_crop_under_crosshair(true) {
                                    self.menu_dirty = true;
                                } else {
                                    let ppos = self.player.feet_position_f32();
                                    let near_campfire = self
                                        .placed_torches
                                        .iter()
                                        .any(|t| t.is_campfire && t.flame_pos.distance(ppos) <= 3.5);
                                    if near_campfire {
                                        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                                        let raw_meat_count = self.inventory.count_item(crate::catalog::ITEM_RAW_MEAT);
                                        let berry_count = self.inventory.count_item(crate::catalog::ITEM_BERRY);
                                        if self.tool_mode == crate::build_mode::ToolMode::Build
                                            && raw_meat_count == 0
                                            && berry_count == 0
                                        {
                                            self.toggle_build_lock_preview();
                                        } else if raw_meat_count > 0 || is_creative || berry_count > 0 {
                                            if self.inventory.room_for_item(crate::catalog::ITEM_COOKED_FOOD) > 0 {
                                                let cooked_meat = if raw_meat_count > 0 {
                                                    self.inventory.remove_item(crate::catalog::ITEM_RAW_MEAT, 1)
                                                } else if is_creative {
                                                    true
                                                } else {
                                                    false
                                                };
                                                let cooked_ok = cooked_meat
                                                    || self.inventory.remove_item(crate::catalog::ITEM_BERRY, 1);
                                                if cooked_ok {
                                                    let _ = self.inventory.add_item(crate::catalog::ITEM_COOKED_FOOD, 1);
                                                    self.audio.play(crate::audio::SoundId::CraftSuccess);
                                                    self.toasts.push(
                                                        "PISMIS YEMEK +1",
                                                        mirugeng_render::hud::HUD_GOLD,
                                                    );
                                                    self.menu_dirty = true;
                                                }
                                            } else {
                                                self.toasts.push(
                                                    "ENVANTER DOLU",
                                                    mirugeng_render::hud::HUD_RED,
                                                );
                                            }
                                        } else {
                                            self.toasts.push(
                                                "PISIRMEK ICIN ET/MEYVE GEREKLI",
                                                mirugeng_render::hud::HUD_MUTED,
                                            );
                                        }
                                    } else if self.tool_mode == crate::build_mode::ToolMode::Build {
                                        self.toggle_build_lock_preview();
                                    }
                                }
                            }
                            KeyCode::KeyX => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    self.build.x_wheel_used = false;
                                }
                            }
                            KeyCode::KeyQ => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    if self.build.blueprint_active {
                                        if let Some(bp) = self.build.blueprint.as_mut() {
                                            bp.rotate_yaw();
                                            let sz = bp.rotated_size_m();
                                            if let Some((bmin, _)) = self.build.locked_preview {
                                                self.build.locked_preview = Some((bmin, bmin + sz));
                                            }
                                            self.menu_dirty = true;
                                            self.audio.play(crate::audio::SoundId::UiClick);
                                        }
                                    } else if self.build.drag_start.is_some()
                                        || (self.build.shape != crate::build_mode::BuildShape::Ramp
                                            && !self.is_discrete_station_selected())
                                    {
                                        if shift_held {
                                            self.build.drag_dir_lock = None;
                                            self.toasts.push(
                                                "CEKME YONU: SERBEST (OTO)",
                                                mirugeng_render::hud::HUD_CYAN,
                                            );
                                        } else {
                                            let next = match self.build.drag_dir_lock {
                                                None => Some(0),
                                                Some(0) => Some(1),
                                                _ => None,
                                            };
                                            self.build.drag_dir_lock = next;
                                            self.build.drag_nudge = glam::DVec3::ZERO;
                                            if let Some(d) = next {
                                                let lbl = crate::build_mode::BuildState::drag_dir_label(d);
                                                self.toasts.push(
                                                    &format!("CEKME EKSENI: {lbl}"),
                                                    mirugeng_render::hud::HUD_GOLD,
                                                );
                                            } else {
                                                self.toasts.push(
                                                    "CEKME EKSENI: SERBEST (OTO)",
                                                    mirugeng_render::hud::HUD_CYAN,
                                                );
                                            }
                                        }
                                        self.menu_dirty = true;
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                    } else {
                                        if shift_held {
                                            self.build.ramp_inverted = !self.build.ramp_inverted;
                                        } else {
                                            self.build.ramp_yaw = (self.build.ramp_yaw + 1) % 4;
                                        }
                                        self.menu_dirty = true;
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                    }
                                } else if self.tool_mode
                                    == crate::build_mode::ToolMode::DestroyPhysics
                                    && !self.debris.has_held_body()
                                {
                                    self.drop_active_hotbar_item();
                                }
                            }
                            KeyCode::KeyC => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    if ctrl_held {
                                        self.perform_build_copy_blueprint();
                                    } else {
                                        self.perform_build_eyedropper();
                                    }
                                }
                            }
                            KeyCode::KeyV => {
                                if ctrl_held
                                    && self.tool_mode == crate::build_mode::ToolMode::Build
                                {
                                    self.toggle_build_blueprint();
                                } else if !ctrl_held {
                                    self.debug_lod_colors = !self.debug_lod_colors;
                                    self.menu_dirty = true;
                                }
                            }
                            KeyCode::KeyZ => {
                                if ctrl_held
                                    && self.tool_mode == crate::build_mode::ToolMode::Build
                                {
                                    if shift_held {
                                        self.perform_build_redo();
                                    } else {
                                        self.perform_build_undo();
                                    }
                                }
                            }
                            KeyCode::KeyY => {
                                if ctrl_held
                                    && self.tool_mode == crate::build_mode::ToolMode::Build
                                {
                                    self.perform_build_redo();
                                }
                            }
                            KeyCode::F8 => {
                                self.weather.cycle_mode();
                                self.menu_dirty = true;
                            }
                            KeyCode::KeyR => self.regenerate_random_island(),
                            KeyCode::KeyP => self.toggle_path_tracing(),
                            KeyCode::KeyT => {
                                self.auto_sun = true;
                                self.time_scale = if self.time_scale < 4.5 {
                                    5.0
                                } else if self.time_scale < 19.5 {
                                    20.0
                                } else if self.time_scale < 99.5 {
                                    100.0
                                } else if self.time_scale < 499.5 {
                                    500.0
                                } else if self.time_scale < 1499.5 {
                                    1500.0
                                } else if self.time_scale < 2999.5 {
                                    3000.0
                                } else {
                                    1.0
                                };
                                self.menu_dirty = true;
                                let day_sec = 2880.0 / self.time_scale;
                                if day_sec >= 60.0 {
                                    println!("[Mirugeng] Zaman hizi: {:.0}x (1 gun = {:.1} dk)", self.time_scale, day_sec / 60.0);
                                } else {
                                    println!("[Mirugeng] Zaman hizi: {:.0}x (1 gun = {:.2} sn)", self.time_scale, day_sec);
                                }
                            }
                            KeyCode::Digit1
                            | KeyCode::Digit2
                            | KeyCode::Digit3
                            | KeyCode::Digit4
                            | KeyCode::Digit5
                            | KeyCode::Digit6
                            | KeyCode::Digit7
                            | KeyCode::Digit8
                            | KeyCode::Digit9 => {
                                let slot = match code {
                                    KeyCode::Digit1 => 0,
                                    KeyCode::Digit2 => 1,
                                    KeyCode::Digit3 => 2,
                                    KeyCode::Digit4 => 3,
                                    KeyCode::Digit5 => 4,
                                    KeyCode::Digit6 => 5,
                                    KeyCode::Digit7 => 6,
                                    KeyCode::Digit8 => 7,
                                    _ => 8,
                                };
                                if slot != 0 && self.debris.has_held_body() {
                                    let _ = self.debris.release_held_body();
                                }
                                self.bow_drawing = false;
                                self.bow_draw_secs = 0.0;
                                self.select_hotbar_slot(slot);
                                self.audio.play(crate::audio::SoundId::UiClick);
                            }
                            KeyCode::KeyK => {
                                if self.game_mode == crate::chat::GameMode::Creative
                                    && self.tool_mode == crate::build_mode::ToolMode::DestroyPhysics
                                    && self.debris.has_held_body()
                                {
                                    self.perform_weld_held_body();
                                }
                            }
                            KeyCode::F2 => self.wireframe = !self.wireframe,
                            KeyCode::KeyH => self.hide_all_hud = !self.hide_all_hud,
                            KeyCode::F3 => self.show_hud = !self.show_hud,
                            KeyCode::F4 => self.open_worlds_panel(),
                            KeyCode::F5 => {
                                self.cloud_mode = if self.cloud_mode > 0 { 0 } else { 2 };
                            }
                            KeyCode::F6 => {
                                self.fps_cap = match self.fps_cap {
                                    60 => 120,
                                    120 => 0,
                                    _ => 60,
                                };
                            }
                            KeyCode::F7 => {
                                if self.frozen_cull_vp.is_some() {
                                    self.frozen_cull_vp = None;
                                } else {
                                    self.frozen_cull_vp = Some((
                                        self.last_vp,
                                        self.player.eye_position_f64(),
                                    ));
                                }
                            }
                            KeyCode::F9 => {
                                self.water_debug_heatmap = !self.water_debug_heatmap;
                                if self.water_debug_heatmap {
                                    let msg = if self.swe_grid.is_some() {
                                        "SU: DEBUG ISI HARITASI (F9)".to_string()
                                    } else {
                                        format!(
                                            "SU DEBUG (F9): frontier={} tracked={}",
                                            self.world.active_water_frontier(),
                                            self.world.tracked_water_cell_count()
                                        )
                                    };
                                    self.toasts.push(&msg, mirugeng_render::hud::HUD_CYAN);
                                    println!("[WATER-DEBUG] {msg}");
                                } else {
                                    self.toasts.push("SU: GERCEK SU (F9)", mirugeng_render::hud::HUD_CYAN);
                                    println!("[WATER-DEBUG] SU: GERCEK SU (F9)");
                                }
                                self.menu_dirty = true;
                                self.audio.play(crate::audio::SoundId::UiClick);
                            }
                            KeyCode::F11 => self.toggle_fullscreen(),
                            KeyCode::Tab => {}
                            KeyCode::ArrowUp => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.drag_start.is_some()
                                {
                                    self.nudge_active_drag(1, 0);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(1, 0, 0, shift_held);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    let next = self.build.pivot.step_up();
                                    if next != self.build.pivot {
                                        self.build.pivot = next;
                                        self.toasts.push(
                                            format!("PIVOT: {}", next.label()),
                                            mirugeng_render::hud::HUD_CYAN,
                                        );
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                        self.menu_dirty = true;
                                    }
                                }
                            }
                            KeyCode::ArrowDown => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.drag_start.is_some()
                                {
                                    self.nudge_active_drag(-1, 0);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(-1, 0, 0, shift_held);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build {
                                    let next = self.build.pivot.step_down();
                                    if next != self.build.pivot {
                                        self.build.pivot = next;
                                        self.toasts.push(
                                            format!("PIVOT: {}", next.label()),
                                            mirugeng_render::hud::HUD_CYAN,
                                        );
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                        self.menu_dirty = true;
                                    }
                                }
                            }
                            KeyCode::ArrowRight => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.drag_start.is_some()
                                {
                                    self.nudge_active_drag(0, 1);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(0, 1, 0, shift_held);
                                }
                            }
                            KeyCode::ArrowLeft => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.drag_start.is_some()
                                {
                                    self.nudge_active_drag(0, -1);
                                } else if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(0, -1, 0, shift_held);
                                }
                            }
                            KeyCode::PageUp => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(0, 0, 1, shift_held);
                                } else {
                                    self.player.adjust_fly_speed(2.0);
                                }
                            }
                            KeyCode::Equal | KeyCode::NumpadAdd => {
                                if self.player.fly_mode {
                                    self.player.adjust_fly_speed(2.0);
                                } else if self.minimap.zoom_in() {
                                    self.menu_dirty = true;
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                }
                            }
                            KeyCode::PageDown => {
                                if self.tool_mode == crate::build_mode::ToolMode::Build
                                    && self.build.locked_preview.is_some()
                                {
                                    self.nudge_locked_preview(0, 0, -1, shift_held);
                                } else {
                                    self.player.adjust_fly_speed(-2.0);
                                }
                            }
                            KeyCode::Minus | KeyCode::NumpadSubtract => {
                                if self.player.fly_mode {
                                    self.player.adjust_fly_speed(-2.0);
                                } else if self.minimap.zoom_out() {
                                    self.menu_dirty = true;
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                }
                            }
                            _ => {}
                        }
                    }
                    self.pressed_keys.insert(code);
                }
                ElementState::Released => {
                    if code == KeyCode::KeyF && self.mode_wheel.open {
                        self.bow_drawing = false;
                        self.bow_draw_secs = 0.0;
                        self.close_mode_wheel(true);
                    }
                    if code == KeyCode::KeyX {
                        if self.tool_mode == crate::build_mode::ToolMode::Build
                            && !self.menu_open
                            && !self.inventory.open
                            && !self.open_station.is_open()
                            && !self.mode_wheel.open
                            && !self.build.x_wheel_used
                        {
                            self.build.axis_mode = self.build.axis_mode.next();
                            self.menu_dirty = true;
                            self.audio.play(crate::audio::SoundId::UiClick);
                        }
                        self.build.x_wheel_used = false;
                    }
                    self.pressed_keys.remove(&code);
                }
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.windowed_mode = !self.windowed_mode;
        self.apply_window_mode();
        self.menu_dirty = true;
    }
}
