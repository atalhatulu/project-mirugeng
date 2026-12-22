//! Fare düğmesi etkileşimleri (menü tıklamaları ve imleç kilidi).

use winit::event::{ElementState, MouseButton};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use crate::ui_menu::menu_hit_test;
use crate::MirugengApp;

impl MirugengApp {
    pub(super) fn handle_mouse_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        state: ElementState,
        button: MouseButton,
    ) {
        // Fiziksel tuş durumlarını her zaman izle (bırakma olayı arayüz açıkken gelse bile).
        match button {
            MouseButton::Left => self.mouse_left_held = state == ElementState::Pressed,
            MouseButton::Right => self.mouse_right_held = state == ElementState::Pressed,
            _ => {}
        }
        if self.chat.open || self.mode_wheel.open {
            return;
        }
        match button {
            MouseButton::Right => {
                if self.inventory.open {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                || self.pressed_keys.contains(&KeyCode::ShiftRight);
                            self.handle_inventory_screen_click(
                                ext.width,
                                ext.height,
                                true,
                                shift_held,
                            );
                        }
                    }
                    return;
                }
                if self.menu_open {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            if let Some(idx) = menu_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                                self.menu_tab,
                            ) {
                                self.activate_menu_item(idx, -1, event_loop);
                            }
                        }
                    }
                    return;
                }
                if !self.cursor_locked {
                    self.right_mouse_looking = state == ElementState::Pressed;
                } else if state == ElementState::Pressed {
                    // Sol tuş basılıyken sağ tık kazmayı/boyamayı kesmez ve ikinci eylem başlatmaz.
                    if !self.mouse_left_held {
                        self.stop_hold_mining();
                        self.build.paint_held = false;
                        self.build.last_paint_pos = None;
                        match self.tool_mode {
                            crate::build_mode::ToolMode::DestroyPhysics => {
                                // Elde yiyecek varsa sağ tıkla tüket; meşale varsa inşa moduna geçmeden direkt dik!
                                if !self.debris.has_held_body() {
                                    if self.try_consume_active_food() {
                                        return;
                                    }
                                    if self.is_water_bucket_selected() {
                                        let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                            || self.pressed_keys.contains(&KeyCode::ShiftRight);
                                        if shift_held
                                            && self.game_mode == crate::chat::GameMode::Survival
                                            && self.vitals.thirst < 99.0
                                        {
                                            self.vitals.thirst = (self.vitals.thirst + 45.0).min(100.0);
                                            self.vitals.energy = (self.vitals.energy + 10.0).min(100.0);
                                            self.toasts.push(
                                                "+45 SU ICILDI".to_string(),
                                                mirugeng_render::hud::HUD_CYAN,
                                            );
                                            self.audio.play(crate::audio::SoundId::SplashEnter);
                                            self.menu_dirty = true;
                                            return;
                                        }
                                        self.perform_water_bucket_pour();
                                        return;
                                    }
                                    if self.is_torch_selected() || self.is_campfire_selected() {
                                        self.perform_build_single_place();
                                        return;
                                    }
                                }
                                self.perform_gravity_grab_or_drop();
                            }
                            crate::build_mode::ToolMode::Build => {
                                // Kilitli hologram önizlemesi varsa sağ tık kilidi iptal eder.
                                if self.build.locked_preview.take().is_some() {
                                    self.menu_dirty = true;
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                    return;
                                }
                                // İki adımlı hacim: 1. sağ tık başlangıcı kaydeder, 2. sağ tık bitişi onaylayıp inşa eder.
                                self.stop_hold_mining();
                                self.build.paint_held = false;
                                self.build.last_paint_pos = None;
                                if self.build.drag_start.is_some() {
                                    self.perform_build_drag_click();
                                } else if self.begin_build_selection() {
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                }
                            }
                        }
                    }
                }
            }
            MouseButton::Left => {
                if self.inventory.open {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                || self.pressed_keys.contains(&KeyCode::ShiftRight);
                            self.handle_inventory_screen_click(
                                ext.width,
                                ext.height,
                                false,
                                shift_held,
                            );
                        }
                    }
                    return;
                }
                if self.menu_open {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            if let Some(idx) = menu_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                                self.menu_tab,
                            ) {
                                self.activate_menu_item(idx, 1, event_loop);
                            }
                        }
                    }
                    return;
                }
                if state == ElementState::Pressed {
                    if !self.cursor_locked {
                        if let Some(st) = self.render.as_ref() {
                            if let Some(dir) = crate::gameplay_hud::MinimapCache::hit_test_zoom_button(
                                self.cursor_pos.0 as f64,
                                self.cursor_pos.1 as f64,
                                st.ctx.swapchain.extent.width,
                            ) {
                                let changed = if dir > 0 {
                                    self.minimap.zoom_in()
                                } else {
                                    self.minimap.zoom_out()
                                };
                                if changed {
                                    self.menu_dirty = true;
                                    self.audio.play(crate::audio::SoundId::UiClick);
                                }
                                return;
                            }
                        }
                        self.set_cursor_lock(true);
                    } else {
                        if !self.mouse_right_held {
                            match self.tool_mode {
                                crate::build_mode::ToolMode::DestroyPhysics => {
                                    if self.debris.has_held_body() {
                                        self.stop_hold_mining();
                                        if self.game_mode == crate::chat::GameMode::Creative {
                                            self.perform_gravity_throw();
                                        } else {
                                            let _ = self.debris.release_held_body();
                                        }
                                    } else {
                                        if self.try_break_placed_torch_under_crosshair() {
                                            return;
                                        }
                                        let is_sword = self.inventory.active_stack().is_some_and(|s| {
                                            matches!(
                                                crate::catalog::CATALOG_ITEMS[s.item].role,
                                                crate::catalog::ItemRole::WoodSword
                                                    | crate::catalog::ItemRole::StoneSword
                                                    | crate::catalog::ItemRole::IronSword
                                            )
                                        });
                                        if is_sword {
                                            self.vm_combo ^= 1;
                                            self.swing_anim_t = 0.001;
                                            return;
                                        }
                                        self.begin_hold_mining();
                                    }
                                }
                                crate::build_mode::ToolMode::Build => {
                                    // Kilitli hologram önizlemesini onaylarken boyama fırçasını açma (tek onay atışı).
                                    let was_locked = self.build.locked_preview.is_some();
                                    self.build.drag_start = None;
                                    self.build.drag_start_normal = None;
                                    self.build.drag_extra_y = 0;
                                    self.build.paint_held = !was_locked;
                                    self.build.last_paint_pos = None;
                                    self.perform_build_single_place();
                                }
                            }
                        }
                    }
                } else if state == ElementState::Released && button == MouseButton::Left {
                    self.stop_hold_mining();
                    self.build.paint_held = false;
                    self.build.last_paint_pos = None;
                }
            }
            MouseButton::Middle => {
                if state == ElementState::Pressed
                    && self.cursor_locked
                    && !self.menu_open
                    && !self.inventory.open
                    && !self.chat.open
                    && !self.mode_wheel.open
                {
                    if self.tool_mode == crate::build_mode::ToolMode::Build {
                        // Orta tık: bekleyen seçimi/kilidi iptal et; yoksa son inşa hamlesini geri al.
                        if self.build.drag_start.is_some() || self.build.locked_preview.is_some() {
                            self.build.drag_start = None;
                            self.build.drag_start_normal = None;
                            self.build.drag_extra_y = 0;
                            self.build.locked_preview = None;
                            self.menu_dirty = true;
                            self.audio.play(crate::audio::SoundId::UiClick);
                        } else {
                            self.perform_build_undo();
                        }
                    } else if self.game_mode == crate::chat::GameMode::Creative
                        && self.debris.has_held_body()
                    {
                        self.debris.reset_held_rotation();
                    } else if let Some((hit_pos, hit_normal, _)) = self.raycast_break_target() {
                        // Orta tık (Minecraft blok kopyalama): bakılan bloğu boş hotbar slotuna al.
                        let sample = hit_pos - hit_normal.as_dvec3() * 0.03;
                        let vx = (sample.x / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
                        let vy = (sample.y / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
                        let vz = (sample.z / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
                        let mat = self.world.get_voxel(vx, vy, vz);
                        let picked = if mat == mirugeng_voxel::material::WATER {
                            Some(crate::catalog::ITEM_WATER_BUCKET)
                        } else {
                            crate::inventory::item_for_material(mat)
                        };
                        if let Some(item_id) = picked {
                            if let Some(slot) = (0..9)
                                .find(|&i| self.inventory.slots[i].is_some_and(|s| s.item == item_id))
                            {
                                self.inventory.active_slot = slot;
                            } else if let Some(empty_slot) =
                                (0..9).find(|&i| self.inventory.slots[i].is_none())
                            {
                                let count = if item_id == crate::catalog::ITEM_WATER_BUCKET {
                                    1
                                } else {
                                    crate::inventory::max_stack_for(item_id)
                                };
                                self.inventory.slots[empty_slot] =
                                    Some(crate::inventory::ItemStack::new(item_id, count));
                                self.inventory.active_slot = empty_slot;
                            } else if self.game_mode == crate::chat::GameMode::Creative {
                                let count = if item_id == crate::catalog::ITEM_WATER_BUCKET {
                                    1
                                } else {
                                    crate::inventory::max_stack_for(item_id)
                                };
                                self.inventory.slots[self.inventory.active_slot] =
                                    Some(crate::inventory::ItemStack::new(item_id, count));
                            }
                            self.apply_active_hotbar_item();
                            self.menu_dirty = true;
                            self.audio.play(crate::audio::SoundId::UiClick);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
