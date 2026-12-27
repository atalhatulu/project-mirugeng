//! Fare düğmesi etkileşimleri (menü tıklamaları ve imleç kilidi).

use winit::event::{ElementState, MouseButton};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use crate::ui_menu::menu_hit_test;
use crate::MirugengApp;

pub(crate) fn pick_arrow_kind(
    inv: &mut crate::inventory::InventoryState,
    is_creative: bool,
) -> Option<crate::projectiles::ArrowKind> {
    let offhand_item = inv.offhand_stack().map(|s| s.item);
    let offhand_choice = match offhand_item {
        Some(crate::catalog::ITEM_CRYSTAL_ARROW) => Some((
            crate::catalog::ITEM_CRYSTAL_ARROW,
            crate::projectiles::ArrowKind::Crystal,
        )),
        Some(crate::catalog::ITEM_FIRE_ARROW) => Some((
            crate::catalog::ITEM_FIRE_ARROW,
            crate::projectiles::ArrowKind::Fire,
        )),
        Some(crate::catalog::ITEM_ARROW) => Some((
            crate::catalog::ITEM_ARROW,
            crate::projectiles::ArrowKind::Normal,
        )),
        _ => None,
    };
    if let Some((_, kind)) = offhand_choice {
        if !is_creative {
            if let Some(s) = inv.offhand.as_mut() {
                if s.count <= 1 {
                    inv.offhand = None;
                } else {
                    s.count -= 1;
                }
            }
        }
        return Some(kind);
    }

    let order = [
        (
            crate::catalog::ITEM_CRYSTAL_ARROW,
            crate::projectiles::ArrowKind::Crystal,
        ),
        (
            crate::catalog::ITEM_FIRE_ARROW,
            crate::projectiles::ArrowKind::Fire,
        ),
        (
            crate::catalog::ITEM_ARROW,
            crate::projectiles::ArrowKind::Normal,
        ),
    ];
    for (item, kind) in order {
        if inv.count_item(item) > 0 {
            if is_creative || inv.remove_item(item, 1) {
                return Some(kind);
            }
        }
    }

    if is_creative {
        Some(crate::projectiles::ArrowKind::Normal)
    } else {
        None
    }
}

fn has_any_arrow(inv: &crate::inventory::InventoryState) -> bool {
    let offhand_arrow = inv.offhand_stack().is_some_and(|s| {
        matches!(
            s.item,
            crate::catalog::ITEM_ARROW
                | crate::catalog::ITEM_FIRE_ARROW
                | crate::catalog::ITEM_CRYSTAL_ARROW
        )
    });
    offhand_arrow
        || inv.count_item(crate::catalog::ITEM_CRYSTAL_ARROW) > 0
        || inv.count_item(crate::catalog::ITEM_FIRE_ARROW) > 0
        || inv.count_item(crate::catalog::ITEM_ARROW) > 0
}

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
            MouseButton::Right => {
                self.mouse_right_held = state == ElementState::Pressed;
                if state == ElementState::Released {
                    self.right_mouse_looking = false;
                    if self.bow_drawing {
                        let charge = (self.bow_draw_secs / crate::projectiles::BOW_MAX_DRAW_SECS)
                            .clamp(0.0, 1.0);
                        self.bow_drawing = false;
                        self.bow_draw_secs = 0.0;
                        let ui_blocking = self.inventory.open
                            || self.menu_open
                            || self.worlds_panel_open
                            || self.world_map.open
                            || self.chat.open
                            || self.open_station.is_open()
                            || self.mode_wheel.open;
                        if !ui_blocking && charge > 0.1 {
                            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                            let chosen_arrow = pick_arrow_kind(&mut self.inventory, is_creative);
                            if let Some(kind) = chosen_arrow {
                                let (fwd, _, _) = self.player.basis();
                                let origin = self.player.eye_position() + fwd * 0.45;
                                self.projectiles.spawn_arrow_kind(origin, fwd, charge, kind);
                                self.wear_active_tool_in_survival();
                                self.vm_throw_t = 0.65;
                                self.audio.play(crate::audio::SoundId::BowRelease);
                                self.menu_dirty = true;
                            } else {
                                self.toasts.push("OK GEREKLI!", mirugeng_render::hud::HUD_RED);
                            }
                        } else {
                            self.menu_dirty = true;
                        }
                    }
                }
            }
            _ => {}
        }
        if self.chat.open || self.mode_wheel.open {
            return;
        }
        if self.palette_editor.open && button == MouseButton::Left {
            if state == ElementState::Released {
                self.palette_editor.handle_mouse_release();
                return;
            }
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
            match self.palette_editor.handle_mouse_press(
                self.cursor_pos.0,
                self.cursor_pos.1,
                win_h,
                biome,
            ) {
                crate::palette_editor::PaletteAction::Saved => {
                    self.toasts.push("PALET KAYDEDILDI", mirugeng_render::hud::HUD_GREEN);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                crate::palette_editor::PaletteAction::Reset => {
                    self.toasts.push("BIYOM SIFIRLANDI", mirugeng_render::hud::HUD_GOLD);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    self.menu_dirty = true;
                }
                crate::palette_editor::PaletteAction::Closed => {
                    self.set_cursor_lock(true);
                    self.menu_dirty = true;
                }
                crate::palette_editor::PaletteAction::Changed => {
                    self.menu_dirty = true;
                }
                crate::palette_editor::PaletteAction::None => {}
            }
            return;
        }
        if self.worlds_panel_open {
            if state == ElementState::Pressed && button == MouseButton::Left {
                if let Some(st) = self.render.as_ref() {
                    let ext = st.ctx.swapchain.extent;
                    self.handle_worlds_panel_click(ext.width, ext.height);
                }
            }
            return;
        }
        if self.world_map.open {
            if matches!(button, MouseButton::Left | MouseButton::Right) {
                if state == ElementState::Pressed {
                    let px = self.cursor_pos.0;
                    let py = self.cursor_pos.1;
                    let (win_w, win_h) = self
                        .render
                        .as_ref()
                        .map(|s| {
                            (
                                s.ctx.swapchain.extent.width as f32,
                                s.ctx.swapchain.extent.height as f32,
                            )
                        })
                        .unwrap_or((1920.0, 1080.0));
                    let right_click = button == MouseButton::Right;
                    match self.world_map.handle_map_click(
                        px,
                        py,
                        right_click,
                        self.player.feet_position_f32(),
                        self.seed,
                        win_w,
                        win_h,
                    ) {
                        crate::world_map::MapClickAction::Handled => {
                            self.audio.play(crate::audio::SoundId::UiClick);
                            self.menu_dirty = true;
                        }
                        crate::world_map::MapClickAction::Teleport(pos) => {
                            self.player.feet_pos = pos.as_dvec3();
                            self.player.vel_y = 0.0;
                            self.player.glide_vel = glam::Vec3::ZERO;
                            self.player.grounded = false;
                            self.world_map.close();
                            self.set_cursor_lock(true);
                            self.toasts.push("ISINLANDI", mirugeng_render::hud::HUD_GREEN);
                            self.audio.play(crate::audio::SoundId::UiClick);
                            self.menu_dirty = true;
                        }
                        crate::world_map::MapClickAction::ApplyWorldGen(cfg) => {
                            self.apply_live_world_gen_config(cfg);
                            self.toasts
                                .push("HARITA AYARI UYGULANDI", mirugeng_render::hud::HUD_GOLD);
                            self.audio.play(crate::audio::SoundId::UiClick);
                            self.menu_dirty = true;
                        }
                        crate::world_map::MapClickAction::None => {
                            if right_click {
                                self.world_map.begin_rotate(px, py);
                            } else {
                                self.world_map.begin_drag(px, py);
                            }
                        }
                    }
                } else if button == MouseButton::Left {
                    self.world_map.end_drag();
                } else if button == MouseButton::Right {
                    self.world_map.end_rotate();
                }
            }
            return;
        }
        match button {
            MouseButton::Right => {
                if self.open_station.is_open() {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                || self.pressed_keys.contains(&KeyCode::ShiftRight);
                            self.handle_station_click(ext.width, ext.height, shift_held);
                        }
                    }
                    return;
                }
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
                                self.debug_menu_enabled,
                                self.debug_subtab,
                            ) {
                                self.activate_menu_item(idx, -1, event_loop);
                            }
                        }
                    }
                    return;
                }
                if state == ElementState::Released && self.shield_blocking {
                    self.shield_blocking = false;
                    self.shield_block_age_s = 0.0;
                    self.menu_dirty = true;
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
                                // Alan yıkım modu aktifse sağ tık başlangıç noktası seçer / iptal eder.
                                if self.area_demolish.active {
                                    if self.area_demolish.start.is_some() {
                                        self.area_demolish.cancel();
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                    } else {
                                        let (start_pos, start_normal) =
                                            if let Some((p, n, _)) = self.raycast_break_target() {
                                                (p, n)
                                            } else {
                                                let (fwd, _, _) = self.player.basis();
                                                let eye = self.player.eye_position();
                                                ((eye + fwd * 4.0).as_dvec3(), glam::Vec3::Y)
                                            };
                                        self.area_demolish.set_start(start_pos, start_normal);
                                        self.toasts.push("BASLANGIC SECILDI (SOL: YIK)", mirugeng_render::hud::HUD_CYAN);
                                        self.audio.play(crate::audio::SoundId::UiClick);
                                    }
                                    return;
                                }
                                // Yay tutuluysa sağ tık germe başlatır.
                                if !self.debris.has_held_body()
                                    && self.inventory.active_stack().is_some_and(|s| {
                                        s.item == crate::catalog::ITEM_BOW
                                    })
                                {
                                    let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                                    if is_creative || has_any_arrow(&self.inventory) {
                                        if !self.bow_drawing {
                                            self.audio.play(crate::audio::SoundId::BowDraw);
                                        }
                                        self.bow_drawing = true;
                                        self.bow_draw_secs = 0.0;
                                    } else {
                                        self.toasts.push("OK GEREKLI!", mirugeng_render::hud::HUD_RED);
                                    }
                                    return;
                                }
                                // Elde yiyecek varsa sağ tıkla tüket; meşale varsa inşa moduna geçmeden direkt dik!
                                if !self.debris.has_held_body() {
                                    if self.try_consume_active_food() {
                                        return;
                                    }
                                    if self.try_use_bandage() {
                                        return;
                                    }
                                    if self.try_toggle_leather_vest() {
                                        return;
                                    }
                                    if self.try_plant_seed_at_crosshair() {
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
                                    if self.is_discrete_station_selected() {
                                        if self.build.paint_cooldown <= 0.0 {
                                            self.perform_build_single_place();
                                        }
                                        return;
                                    }
                                    if let Some(off) = self.inventory.offhand_stack() {
                                        if off.item == crate::catalog::ITEM_SHIELD {
                                            if !self.shield_blocking {
                                                self.shield_block_age_s = 0.0;
                                            }
                                            self.shield_blocking = true;
                                            self.menu_dirty = true;
                                            self.audio.play(crate::audio::SoundId::UiClick);
                                            return;
                                        }
                                        if off.item == crate::catalog::ITEM_BANDAGE
                                            && self.game_mode == crate::chat::GameMode::Survival
                                            && self.vitals.health < 100.0
                                        {
                                            self.vitals.health = (self.vitals.health
                                                + crate::inventory::BANDAGE_HEAL_HP)
                                                .min(100.0);
                                            if off.count <= 1 {
                                                self.inventory.offhand = None;
                                            } else if let Some(s) = self.inventory.offhand.as_mut() {
                                                s.count -= 1;
                                            }
                                            self.toasts.push("+25 CAN (SOL EL)", mirugeng_render::hud::HUD_GREEN);
                                            self.audio.play(crate::audio::SoundId::UiClick);
                                            self.menu_dirty = true;
                                            return;
                                        }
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
                if self.open_station.is_open() {
                    if state == ElementState::Pressed {
                        if let Some(st) = self.render.as_ref() {
                            let ext = st.ctx.swapchain.extent;
                            let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                || self.pressed_keys.contains(&KeyCode::ShiftRight);
                            self.handle_station_click(ext.width, ext.height, shift_held);
                        }
                    }
                    return;
                }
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
                            if self.menu_tab == 4 && self.debug_menu_enabled && self.debug_subtab % 4 == 1 {
                                if let Some(val) = crate::ui_menu::chunk_dist_from_bar_hit(
                                    self.cursor_pos.0,
                                    self.cursor_pos.1,
                                    ext.width,
                                    ext.height,
                                    false,
                                ) {
                                    self.dragging_chunk_dist = true;
                                    self.set_render_chunks_live(val, false);
                                    return;
                                }
                            }
                            if let Some(idx) = menu_hit_test(
                                self.cursor_pos.0,
                                self.cursor_pos.1,
                                ext.width,
                                ext.height,
                                self.menu_tab,
                                self.debug_menu_enabled,
                                self.debug_subtab,
                            ) {
                                self.activate_menu_item(idx, 1, event_loop);
                                if !self.menu_open {
                                    self.mouse_left_held = false;
                                }
                            }
                        }
                    } else if self.dragging_chunk_dist {
                        self.dragging_chunk_dist = false;
                        self.persist_settings(false);
                    }
                    return;
                }
                if state == ElementState::Pressed {
                    if state == ElementState::Released && self.shield_blocking {
                    self.shield_blocking = false;
                    self.shield_block_age_s = 0.0;
                    self.menu_dirty = true;
                }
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
                                    if self.area_demolish.active && self.area_demolish.start.is_some() {
                                        let active_item = self.inventory.active_stack().map(|s| s.item);
                                        let soft_only = crate::mining::is_shovel_item(active_item);
                                        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                                        if self.area_demolish.confirm(soft_only, is_creative).is_some() {
                                            self.toasts.push("ALAN YIKIM BASLADI", mirugeng_render::hud::HUD_GOLD);
                                            self.audio.play(crate::audio::SoundId::HitStone);
                                        }
                                        return;
                                    }
                                    if self.debris.has_held_body() {
                                        self.stop_hold_mining();
                                        if self.game_mode == crate::chat::GameMode::Creative {
                                            self.perform_gravity_throw();
                                        } else {
                                            let _ = self.debris.release_held_body();
                                        }
                                    } else {
                                        if self.try_break_placed_torch_under_crosshair()
                                            || self.try_break_placed_bed_under_crosshair()
                                            || self.try_break_placed_door_under_crosshair()
                                            || self.try_break_placed_furnace_under_crosshair()
                                            || self.try_break_placed_chest_under_crosshair()
                                            || self.try_break_placed_workbench_under_crosshair()
                                            || self.try_interact_crop_under_crosshair(false)
                                        {
                                            return;
                                        }
                                        if self.try_attack_wildlife() {
                                            return;
                                        }
                                        let is_sword = self.inventory.active_stack().is_some_and(|s| {
                                            matches!(
                                                crate::catalog::CATALOG_ITEMS[s.item].role,
                                                crate::catalog::ItemRole::WoodSword
                                                    | crate::catalog::ItemRole::StoneSword
                                                    | crate::catalog::ItemRole::CopperSword
                                                    | crate::catalog::ItemRole::IronSword
                                                    | crate::catalog::ItemRole::GoldSword
                                                    | crate::catalog::ItemRole::CrystalSword
                                            )
                                        });
                                        if is_sword {
                                            if self.swing_anim_t <= 0.0 {
                                                self.vm_combo ^= 1;
                                                self.swing_anim_t = 0.001;
                                            }
                                        }
                                        self.begin_hold_mining();
                                    }
                                }
                                crate::build_mode::ToolMode::Build => {
                                    let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                                        || self.pressed_keys.contains(&KeyCode::ShiftRight);
                                    if self.build.eraser_mode || shift_held {
                                        if self.build.paint_cooldown <= 0.0 {
                                            self.perform_build_erase();
                                        }
                                        return;
                                    }
                                    let buildable = self.build.ghost_mode
                                        || self.is_discrete_station_selected()
                                        || self.is_water_bucket_selected()
                                        || self
                                            .inventory
                                            .active_stack()
                                            .is_some_and(|s| crate::inventory::is_voxel_block_item(s.item));
                                    if !buildable {
                                        if self.try_attack_wildlife() {
                                            return;
                                        }
                                        let is_sword = self.inventory.active_stack().is_some_and(|s| {
                                            matches!(
                                                crate::catalog::CATALOG_ITEMS[s.item].role,
                                                crate::catalog::ItemRole::WoodSword
                                                    | crate::catalog::ItemRole::StoneSword
                                                    | crate::catalog::ItemRole::CopperSword
                                                    | crate::catalog::ItemRole::IronSword
                                                    | crate::catalog::ItemRole::GoldSword
                                                    | crate::catalog::ItemRole::CrystalSword
                                            )
                                        });
                                        if is_sword && self.swing_anim_t <= 0.0 {
                                            self.swing_anim_t = 0.001;
                                        }
                                        return;
                                    }
                                    // Kilitli hologram önizlemesini onaylarken boyama fırçasını açma (tek onay atışı).
                                    let was_locked = self.build.locked_preview.is_some();
                                    self.build.drag_start = None;
                                    self.build.drag_start_normal = None;
                                    self.build.drag_extra_y = 0;
                                    if self.build.paint_cooldown <= 0.0 {
                                        self.build.paint_held = !was_locked;
                                        self.build.last_paint_pos = None;
                                        self.perform_build_single_place();
                                    }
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
                    && !self.worlds_panel_open
                    && !self.inventory.open
                    && !self.open_station.is_open()
                    && !self.chat.open
                    && !self.mode_wheel.open
                {
                    if self.tool_mode == crate::build_mode::ToolMode::Build {
                        // Orta tık: bakılan hayalet planı sil; yoksa bekleyen seçimi/kilidi iptal et; yoksa geri al.
                        if self.try_remove_ghost_plan_under_crosshair() {
                            return;
                        }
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
                            } else if self.game_mode == crate::chat::GameMode::Creative {
                                let count = if item_id == crate::catalog::ITEM_WATER_BUCKET {
                                    1
                                } else {
                                    crate::inventory::max_stack_for(item_id)
                                };
                                let target_slot = (0..9)
                                    .find(|&i| self.inventory.slots[i].is_none())
                                    .unwrap_or(self.inventory.active_slot);
                                self.inventory.slots[target_slot] =
                                    Some(crate::inventory::ItemStack::new(item_id, count));
                                self.inventory.active_slot = target_slot;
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

#[cfg(test)]
mod tests {
    use super::pick_arrow_kind;
    use crate::catalog::{ITEM_ARROW, ITEM_CRYSTAL_ARROW, ITEM_FIRE_ARROW};
    use crate::inventory::{InventoryState, ItemStack};
    use crate::projectiles::ArrowKind;

    #[test]
    fn test_pick_arrow_kind_creative_survival_and_offhand() {
        // Empty inventory: Creative -> Normal, Survival -> None
        let mut inv = InventoryState::default();
        assert_eq!(pick_arrow_kind(&mut inv, true), Some(ArrowKind::Normal));
        assert_eq!(pick_arrow_kind(&mut inv, false), None);

        // Offhand priority in Creative (non-consuming) and Survival (consuming)
        inv.offhand = Some(ItemStack::new(ITEM_FIRE_ARROW, 1));
        inv.slots[0] = Some(ItemStack::new(ITEM_CRYSTAL_ARROW, 2));
        assert_eq!(pick_arrow_kind(&mut inv, true), Some(ArrowKind::Fire));
        assert_eq!(inv.offhand.map(|s| s.count), Some(1));
        assert_eq!(pick_arrow_kind(&mut inv, false), Some(ArrowKind::Fire));
        assert_eq!(inv.offhand, None);

        // Inventory fallback order: Crystal -> Fire -> Normal
        inv.slots[1] = Some(ItemStack::new(ITEM_ARROW, 1));
        inv.slots[2] = Some(ItemStack::new(ITEM_FIRE_ARROW, 1));
        // Creative does not consume
        assert_eq!(pick_arrow_kind(&mut inv, true), Some(ArrowKind::Crystal));
        assert_eq!(inv.count_item(ITEM_CRYSTAL_ARROW), 2);
        // Survival consumes in priority order
        assert_eq!(pick_arrow_kind(&mut inv, false), Some(ArrowKind::Crystal));
        assert_eq!(inv.count_item(ITEM_CRYSTAL_ARROW), 1);
        assert_eq!(pick_arrow_kind(&mut inv, false), Some(ArrowKind::Crystal));
        assert_eq!(inv.count_item(ITEM_CRYSTAL_ARROW), 0);
        assert_eq!(pick_arrow_kind(&mut inv, false), Some(ArrowKind::Fire));
        assert_eq!(inv.count_item(ITEM_FIRE_ARROW), 0);
        assert_eq!(pick_arrow_kind(&mut inv, false), Some(ArrowKind::Normal));
        assert_eq!(inv.count_item(ITEM_ARROW), 0);
        assert_eq!(pick_arrow_kind(&mut inv, false), None);
    }

    #[test]
    fn test_has_any_arrow_checks_offhand_and_inventory() {
        let mut inv = InventoryState::default();
        assert!(!super::has_any_arrow(&inv));
        inv.offhand = Some(ItemStack::new(ITEM_FIRE_ARROW, 1));
        assert!(super::has_any_arrow(&inv));
        inv.offhand = None;
        inv.slots[3] = Some(ItemStack::new(ITEM_ARROW, 1));
        assert!(super::has_any_arrow(&inv));
    }
}
