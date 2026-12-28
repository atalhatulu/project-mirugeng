//! Pencere olay yönlendiricisi (`handle_window_event`) ve ham fare hareketi (`handle_device_event`).

use winit::dpi::PhysicalPosition;
use winit::event::{DeviceEvent, WindowEvent};
use winit::event_loop::ActiveEventLoop;

use crate::ui_menu::menu_hit_test;
use crate::MirugengApp;

impl MirugengApp {
    pub(crate) fn handle_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                if !self.active_world_deleted && crate::save_system::autosave_enabled() {
                    self.persist_settings(false);
                self.save_game_now(false);
                }
                event_loop.exit();
            }
            WindowEvent::Focused(false) => {
                self.set_cursor_lock(false);
                self.pressed_keys.clear();
                self.right_mouse_looking = false;
                self.mouse_left_held = false;
                self.mouse_right_held = false;
                self.bow_drawing = false;
                self.bow_draw_secs = 0.0;
                self.mode_wheel.open = false;
                self.build.paint_held = false;
                self.build.last_paint_pos = None;
                self.build.drag_start = None;
                self.build.drag_start_normal = None;
                self.build.drag_extra_y = 0;
                self.chat.open = false;
                self.chat.input.clear();
                self.world_text_focus = 0;
            }
            WindowEvent::Resized(_) => {
                if let Some(state) = self.render.as_mut() {
                    state.ctx.resized = true;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (position.x as f32, position.y as f32);
                if self.palette_editor.open && self.palette_editor.dragging_channel.is_some() {
                    let win_h = self
                        .render
                        .as_ref()
                        .map(|s| s.ctx.swapchain.extent.height as f32)
                        .unwrap_or(1080.0);
                    let feet = self.player.feet_position_f32();
                    let biome = mirugeng_voxel::terrain_noise::sample_biome_at(
                        feet.x,
                        feet.z,
                        self.seed,
                    );
                    if self
                        .palette_editor
                        .handle_mouse_move(self.cursor_pos.0, win_h, biome)
                    {
                        self.menu_dirty = true;
                    }
                    return;
                }
                if self.world_map.open && self.world_map.rotating {
                    self.world_map
                        .drag_rotate(self.cursor_pos.0, self.cursor_pos.1);
                    return;
                }
                if self.world_map.open && self.world_map.dragging {
                    if let Some(state) = self.render.as_ref() {
                        let win_h = state.ctx.swapchain.extent.height as f32;
                        self.world_map
                            .drag_pan(self.cursor_pos.0, self.cursor_pos.1, win_h);
                    }
                    return;
                }
                if self.open_station.is_open() {
                    if let Some(state) = self.render.as_ref() {
                        let ext = state.ctx.swapchain.extent;
                        self.update_station_hover(ext.width, ext.height);
                    }
                    return;
                }
                if self.inventory.open {
                    if let Some(state) = self.render.as_ref() {
                        let ext = state.ctx.swapchain.extent;
                        if self.inventory.ui_tab == 0 {
                            let hit = crate::inventory::inventory_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                            );
                            if hit != self.inventory.hover_slot {
                                self.inventory.hover_slot = hit;
                                self.menu_dirty = true;
                            }
                        } else if self.inventory.ui_tab == 1 {
                            let indices =
                                crate::inventory::filtered_recipe_indices(self.inventory.craft_filter);
                            let max_scroll = indices
                                .len()
                                .saturating_sub(crate::inventory::CRAFT_VISIBLE_ROWS);
                            let scroll = self.inventory.craft_scroll.min(max_scroll);
                            let hit = crate::inventory::craft_recipe_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                                indices.len(),
                            )
                            .and_then(|vis_idx| indices.get(scroll + vis_idx).copied());
                            if hit != self.inventory.craft_hover {
                                self.inventory.craft_hover = hit;
                                self.menu_dirty = true;
                            }
                        } else if self.inventory.ui_tab == 2 {
                            let hit = crate::inventory::creative_catalog_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                            );
                            if hit != self.inventory.hover_slot {
                                self.inventory.hover_slot = hit;
                                self.menu_dirty = true;
                            }
                        }
                    }
                    return;
                }
                if self.worlds_panel_open {
                    if let Some(state) = self.render.as_ref() {
                        let ext = state.ctx.swapchain.extent;
                        self.update_worlds_panel_hover(ext.width, ext.height);
                    }
                    return;
                }
                if self.menu_open {
                    if let Some(state) = self.render.as_ref() {
                        let ext = state.ctx.swapchain.extent;
                        if self.dragging_chunk_dist {
                            if let Some(val) = crate::ui_menu::chunk_dist_from_bar_hit(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                                true,
                            ) {
                                self.set_render_chunks_live(val, false);
                            }
                            return;
                        }
                        let hit = menu_hit_test(
                            self.cursor_pos.0,
                            self.cursor_pos.1,
                            ext.width,
                            ext.height,
                            self.menu_tab,
                            self.debug_menu_enabled,
                            self.debug_subtab,
                        );
                        if hit != self.hovered_menu_idx {
                            self.hovered_menu_idx = hit;
                            self.menu_dirty = true;
                        }
                    }
                    return;
                }
                if self.cursor_locked && !self.saw_raw_motion && !self.chat.open {
                    if self.ignore_next_warp {
                        self.ignore_next_warp = false;
                        return;
                    }
                    if let Some(state) = self.render.as_ref() {
                        let size = state.window.inner_size();
                        let cx = size.width as f64 * 0.5;
                        let cy = size.height as f64 * 0.5;
                        let dx = (position.x - cx) as f32;
                        let dy = (position.y - cy) as f32;
                        if dx.abs() > 0.5 || dy.abs() > 0.5 {
                            self.player.rotate(dx, dy);
                            self.ignore_next_warp = true;
                            let _ = state
                                .window
                                .set_cursor_position(PhysicalPosition::new(cx, cy));
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_keyboard_input(event_loop, event);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.handle_mouse_input(event_loop, state, button);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => (p.y as f32) * 0.05,
                };
                if self.world_map.open {
                    if self.world_map.layer == crate::world_map::MapLayer::Surface
                        && self.world_map.biome_panel_open
                        && !self.world_map.world_settings_tab
                        && (20.0..=340.0).contains(&self.cursor_pos.0)
                        && (20.0..=520.0).contains(&self.cursor_pos.1)
                    {
                        if dy.abs() > 0.05 {
                            self.world_map
                                .scroll_biome_list(if dy < 0.0 { 1 } else { -1 });
                            self.menu_dirty = true;
                        }
                        return;
                    }
                    if dy > 0.05 {
                        if self.world_map.zoom_in() {
                            self.menu_dirty = true;
                        }
                    } else if dy < -0.05 {
                        if self.world_map.zoom_out() {
                            self.menu_dirty = true;
                        }
                    }
                    return;
                }
                if self.inventory.open && self.inventory.ui_tab == 1 {
                    if dy.abs() > 0.05 {
                        let indices =
                            crate::inventory::filtered_recipe_indices(self.inventory.craft_filter);
                        let max_scroll = indices
                            .len()
                            .saturating_sub(crate::inventory::CRAFT_VISIBLE_ROWS);
                        let cur = self.inventory.craft_scroll.min(max_scroll);
                        let next = if dy < 0.0 {
                            (cur + 1).min(max_scroll)
                        } else {
                            cur.saturating_sub(1)
                        };
                        if next != self.inventory.craft_scroll {
                            self.inventory.craft_scroll = next;
                            self.menu_dirty = true;
                        }
                    }
                    return;
                }
                if self.inventory.open
                    && self.inventory.ui_tab == 2
                    && self.game_mode == crate::chat::GameMode::Creative
                {
                    if dy.abs() > 0.05 {
                        let items = crate::inventory::creative_filtered_items(
                            &self.inventory.creative_search,
                        );
                        let total_pages = items
                            .len()
                            .max(1)
                            .div_ceil(crate::inventory::CREATIVE_PER_PAGE);
                        let next_page = if dy < 0.0 {
                            (self.inventory.creative_page + 1).min(total_pages - 1)
                        } else {
                            self.inventory.creative_page.saturating_sub(1)
                        };
                        if next_page != self.inventory.creative_page {
                            self.inventory.creative_page = next_page;
                            self.menu_dirty = true;
                        }
                    }
                    return;
                }
                if self.worlds_panel_open {
                    if dy.abs() > 0.05 {
                        let max_scroll = self
                            .world_list_cache
                            .len()
                            .saturating_sub(crate::ui_menu::MAX_VISIBLE_WORLD_ROWS);
                        let cur = self.world_manager.world_scroll.min(max_scroll);
                        let next = if dy < 0.0 {
                            (cur + 1).min(max_scroll)
                        } else {
                            cur.saturating_sub(1)
                        };
                        if next != self.world_manager.world_scroll {
                            self.world_manager.world_scroll = next;
                            self.menu_dirty = true;
                        }
                    }
                    return;
                }
                if !self.menu_open
                    && !self.worlds_panel_open
                    && !self.inventory.open
                    && !self.open_station.is_open()
                    && !self.chat.open
                    && !self.mode_wheel.open
                    && self.cursor_locked
                {
                    if self.tool_mode == crate::build_mode::ToolMode::Build {
                        if dy.abs() > 0.05 {
                            let step = if dy > 0.0 { 1 } else { -1 };
                            if self.build.drag_start.is_some() {
                                // 2-nokta sürüklerken tekerlek katman yüksekliğini (Y) artırır/azaltır (planet modu!)
                                self.build.drag_extra_y = (self.build.drag_extra_y + step).clamp(-12, 24);
                            } else {
                                let hold_x = self
                                    .pressed_keys
                                    .contains(&winit::keyboard::KeyCode::KeyX);
                                let hold_y = self
                                    .pressed_keys
                                    .contains(&winit::keyboard::KeyCode::KeyY);
                                let hold_z = self
                                    .pressed_keys
                                    .contains(&winit::keyboard::KeyCode::KeyZ);
                                if hold_x {
                                    self.build.x_wheel_used = true;
                                }
                                self.build.adjust_size(step, hold_x, hold_y, hold_z);
                                self.menu_dirty = true;
                            }
                        }
                    } else if self.area_demolish.active && self.area_demolish.start.is_some() {
                        if dy.abs() > 0.05 {
                            self.area_demolish.adjust_extra_y(if dy > 0.0 { 1 } else { -1 });
                        }
                    } else if self.debris.has_held_body() {
                        // Tutulan nesnenin mesafesini fare tekerleğiyle ayarla (Survival + Creative).
                        if dy.abs() > 0.05 {
                            self.debris.adjust_hold_dist(dy.signum() as f64 * 0.55);
                        }
                    } else {
                        // Normal modda kırma alanı: Survival'da 1 voksel (6.25 cm) .. 0.50 m, Creative'de 5.00 m.
                        let max_idx = self.max_carve_size_idx();
                        if self.carve_size_idx > max_idx {
                            self.carve_size_idx = max_idx;
                        }
                        if dy > 0.05 && self.carve_size_idx < max_idx {
                            self.carve_size_idx += 1;
                            println!(
                                "[Mirugeng] Kirma alani: {:.4} m ({} voksel)",
                                self.carve_size_m(),
                                (self.carve_size_m() / mirugeng_voxel::MICRO_VOXEL_M).round() as i32
                            );
                        } else if dy < -0.05 && self.carve_size_idx > 0 {
                            self.carve_size_idx -= 1;
                            println!(
                                "[Mirugeng] Kirma alani: {:.4} m ({} voksel)",
                                self.carve_size_m(),
                                (self.carve_size_m() / mirugeng_voxel::MICRO_VOXEL_M).round() as i32
                            );
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(event_loop),
            _ => {}
        }
    }

    pub(crate) fn handle_device_event(&mut self, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.mode_wheel.open {
                // GTA tarzı mod çarkı: fare yönü seçili mod dilimini belirler, kamera dönmez.
                self.mode_wheel.accum_x = (self.mode_wheel.accum_x + dx as f32).clamp(-80.0, 80.0);
                self.mode_wheel.accum_y = (self.mode_wheel.accum_y + dy as f32).clamp(-80.0, 80.0);
                self.update_mode_wheel_selection();
                return;
            }
            if !self.menu_open
                && !self.worlds_panel_open
                && !self.inventory.open
                && !self.open_station.is_open()
                && !self.chat.open
                && (self.cursor_locked || self.right_mouse_looking)
            {
                self.saw_raw_motion = true;
                // Q tuşuna basılı tutarken fareyle tutulan bloğu her yöne (sağa/sola, ileri/geri, çapraz) 3B döndür!
                if self.debris.has_held_body()
                    && self.pressed_keys.contains(&winit::keyboard::KeyCode::KeyQ)
                {
                    let (_, right, up) = self.player.basis();
                    let sens = 0.0085f32;
                    let q_yaw = glam::Quat::from_axis_angle(up, (dx as f32) * sens);
                    let q_pitch = glam::Quat::from_axis_angle(right, (dy as f32) * sens);
                    self.debris.rotate_held_body(q_yaw * q_pitch);
                } else {
                    self.player.rotate(dx as f32, dy as f32);
                }
            }
        }
    }
}
