//! Kare-başı güncelleme, Vulkan sahne uniformları ve ekran görüntüsü alma (`MirugengApp`).

mod atmosphere_ubo;

use std::thread;
use std::time::{Duration, Instant};

use glam::Vec3;
use mirugeng_render::{MeshSceneUniforms, SHADOW_MAP_RES};

#[inline]
pub(crate) fn is_deep_enclosed_cave(depth_below_surf: f32, has_overhead_cover: bool) -> bool {
    depth_below_surf > 16.0 || (depth_below_surf > 8.0 && has_overhead_cover)
}

/// Bitki/çimen yumuşak gölgelendirme config'i (shader `scene.foliage_params` bloğu; pasif).
const FOLIAGE_WRAP_DIFFUSE: f32 = 0.65;
const FOLIAGE_THIN_SSS: f32 = 0.55;
const FOLIAGE_ALBEDO_DESAT: f32 = 0.18;
use mirugeng_voxel::sample_landscape_height_m;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use crate::world_gen::compute_csm_matrices;
use crate::MirugengApp;

/// 1 tam gün-gece döngüsü = 48 dakika (2880 saniye), T tuşuyla 1x / 2x / 5x / 10x hızlanır.
pub(crate) const DAY_CYCLE_SECONDS: f32 = 48.0 * 60.0;
pub(crate) const SUN_RAD_PER_SEC: f32 = std::f32::consts::TAU / DAY_CYCLE_SECONDS;

impl MirugengApp {
    pub(crate) fn set_path_tracing(&mut self, enabled: bool) {
        if self.path_tracing != enabled {
            self.path_tracing = enabled;
            if let Some(state) = self.render.as_mut() {
                state.pipeline.reset_path_tracing_history();
            }
            println!(
                "[Mirugeng] Path Tracing: {}",
                if enabled { "ACIK" } else { "KAPALI" }
            );
        }
        self.menu_dirty = true;
    }

    pub(crate) fn toggle_path_tracing(&mut self) {
        self.set_path_tracing(!self.path_tracing);
    }

    pub(crate) fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let raw_dt = (now - self.last_frame_time).as_secs_f32().max(0.0005);
        let mut flora_stream_ms = 0.0f32;
        let dt = raw_dt.min(0.1);
        self.last_frame_time = now;
        if self.total_frames > 0 {
            self.fps_history[self.fps_hist_idx] = (1.0 / raw_dt).clamp(1.0, 999.0);
            self.fps_hist_idx = (self.fps_hist_idx + 1) % self.fps_history.len();
        }

        if !self.chat.open && self.chat.show_timer > 0.0 {
            let before = self.chat.show_timer;
            self.chat.show_timer = (before - dt).max(0.0);
            if before > 0.0 && self.chat.show_timer <= 0.0 {
                self.menu_dirty = true;
            }
        }
        let ui_blocking = self.menu_open
            || self.worlds_panel_open
            || self.inventory.open
            || self.world_map.open
            || self.chat.open
            || self.open_station.is_open();
        let can_sprint = self.game_mode == crate::chat::GameMode::Creative
            || self.vitals.energy > 1.0;
        if !ui_blocking {
            let world_ref = &self.world;
            let debris_ref = &self.debris;
            let flora_colliders_ref = &self.static_flora_colliders;
            let seed = self.seed;
            let sprint_blocked = !can_sprint
                && (self.pressed_keys.contains(&KeyCode::ShiftLeft)
                    || self.pressed_keys.contains(&KeyCode::ShiftRight));
            let filtered_keys;
            let move_keys = if sprint_blocked {
                filtered_keys = self
                    .pressed_keys
                    .iter()
                    .copied()
                    .filter(|&k| k != KeyCode::ShiftLeft && k != KeyCode::ShiftRight)
                    .collect();
                &filtered_keys
            } else {
                &self.pressed_keys
            };
            let player_feet_y = self.player.feet_pos.y as f32;
            let armor_stats_move = self.inventory.armor_stats(self.leather_vest_equipped);
            let carry_mult = if self.game_mode == crate::chat::GameMode::Creative {
                1.0
            } else {
                self.inventory.carry_speed_penalty(self.leather_vest_equipped)
            };
            self.player.move_speed_mult = armor_stats_move.speed_bonus_mult * carry_mult;
            let glider_tier = self.inventory.equipped_glider_tier();
            self.player.glide_allow_free_boost =
                self.game_mode == crate::chat::GameMode::Creative;
            self.player.glide_efficiency = match glider_tier {
                Some(crate::catalog::ArmorTier::Crystal) => 1.15,
                Some(crate::catalog::ArmorTier::Leather) => 0.85,
                _ => 1.0,
            };
            if self.game_mode == crate::chat::GameMode::Survival
                && self.player.glide_mode
                && glider_tier.is_none()
            {
                self.player.glide_mode = false;
            }
            let updraft = mirugeng_voxel::sample_thermal_updraft(
                self.player.feet_pos.x as f32,
                player_feet_y,
                self.player.feet_pos.z as f32,
                seed,
            );
            self.player.thermal_updraft_mps2 = updraft;
            self.player.update_sprint_exhaustion(self.vitals.energy);
            self.player.update_with_terrain_queries_f64(
                dt,
                move_keys,
                |p| {
                    world_ref.is_solid_at_f64(p)
                        || debris_ref.is_point_in_resting_body(p.x, p.y, p.z)
                        || flora_colliders_ref.is_solid_point(p)
                },
                |p| world_ref.is_water_at(p),
                |x, z| {
                    let h = sample_landscape_height_m(x, z, seed);
                    if let Some(sky) = mirugeng_voxel::sky_islands::sample_sky_island_at(x, z, seed)
                    {
                        if sky.has_solid && player_feet_y >= sky.bottom_y - 12.0 {
                            return h.max(sky.top_y);
                        }
                    }
                    h
                },
            );
            if self.game_mode == crate::chat::GameMode::Survival && self.player.glide_mode {
                if self.player.glide_boost_draining {
                    self.vitals.energy = (self.vitals.energy - dt * 18.0).max(0.0);
                }
                self.glider_wear_accum += dt;
                if self.glider_wear_accum >= 4.0 {
                    self.glider_wear_accum = 0.0;
                    if let Some(broken) = self.inventory.wear_equipped_glider(1) {
                        let nm = crate::catalog::CATALOG_ITEMS[broken.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
                        self.player.glide_mode = false;
                        self.audio.play_scaled(crate::audio::SoundId::HitWood, 0.7, 0.0);
                        self.toasts.push(
                            format!("{nm} KIRILDI!"),
                            mirugeng_render::hud::HUD_RED,
                        );
                        self.menu_dirty = true;
                    }
                }
            }
            self.thermal_fx_cd = (self.thermal_fx_cd - dt).max(0.0);
            if updraft > 2.0 && self.thermal_fx_cd <= 0.0 {
                self.thermal_fx_cd = 0.14;
                self.debris.spawn_water_foam_cubes(
                    self.player.feet_pos.as_vec3() + Vec3::Y * 0.4,
                    3.2,
                    4,
                );
            }
            let eye_now = self.player.eye_position();
            let (fwd_now, right_now, up_now) = self.player.basis();
            // Elde tutulan bloğu klavyeyle pürüzsüz 3B döndürme (Ok tuşları: ileri/geri/sağ/sol/çapraz)
            // Döndürme artık Q + fare ile yapılıyor; Q'nun eski ayrı roll ekseni kaldırıldı.
            if self.debris.has_held_body() {
                let mut yaw_in = 0.0f32;
                let mut pitch_in = 0.0f32;
                if self.pressed_keys.contains(&KeyCode::ArrowRight) {
                    yaw_in += 1.0;
                }
                if self.pressed_keys.contains(&KeyCode::ArrowLeft) {
                    yaw_in -= 1.0;
                }
                if self.pressed_keys.contains(&KeyCode::ArrowUp) {
                    pitch_in -= 1.0;
                }
                if self.pressed_keys.contains(&KeyCode::ArrowDown) {
                    pitch_in += 1.0;
                }
                if yaw_in != 0.0 || pitch_in != 0.0 {
                    let rate = 2.2 * dt;
                    let dq = glam::Quat::from_axis_angle(up_now, yaw_in * rate)
                        * glam::Quat::from_axis_angle(right_now, pitch_in * rate);
                    self.debris.rotate_held_body(dq);
                }
            }
            if self.build.paint_cooldown > 0.0 {
                self.build.paint_cooldown = (self.build.paint_cooldown - dt).max(0.0);
            }
            if self.build.paint_held
                && self.tool_mode == crate::build_mode::ToolMode::Build
                && self.cursor_locked
                && !self.mode_wheel.open
                && !self.is_discrete_station_selected()
                && self.build.drag_start.is_none()
                && self.build.paint_cooldown <= 0.0
            {
                if let Some((hp, hn)) = self.raycast_break_target().map(|(p, n, _)| (p, n)) {
                    let (bmin, bmax, _) = self.resolve_single_build_box(hp, hn);
                    let center = (bmin + bmax) * 0.5;
                    let min_step = (self.build.size_m().min_element() as f64) * 1.05;
                    let moved_enough = self
                        .build
                        .last_paint_pos
                        .map_or(true, |prev| (center - prev).length() >= min_step);
                    if moved_enough {
                        self.perform_build_single_place();
                    }
                }
            }
            if self.tool_mode == crate::build_mode::ToolMode::DestroyPhysics {
                if !self.mode_wheel.open {
                    self.update_hold_mining(dt);
                } else {
                    self.stop_hold_mining();
                }
            } else {
                self.stop_hold_mining();
                // Kesim eli boştayken de ağaç yavaşça iyileşmeye devam etsin.
                self.update_hold_mining(dt);
            }
            self.update_pending_voxel_damages(dt);
            let mut swe_visual_dirty = false;
            let mut swe_evict_keys: Vec<mirugeng_voxel::ChunkKey> = Vec::new();
            let mut swe_has_upload = false;
            if let Some(grid) = self.swe_grid.as_mut() {
                let was_sleeping = grid.is_sleeping();
                if !was_sleeping {
                    let t_swe = Instant::now();
                    let stats = grid.step_with_world(dt, &self.world);
                    self.swe_last_step_ms = t_swe.elapsed().as_secs_f32() * 1000.0;
                    self.swe_last_substeps = stats.substeps;
                    swe_visual_dirty = true;
                    self.swe_baked_after_sleep = false;
                } else if !self.swe_baked_after_sleep {
                    self.swe_baked_after_sleep = true;
                    self.swe_last_substeps = 0;
                    self.swe_last_step_ms = 0.0;
                    self.swe_last_foam_cubes = 0;
                    swe_visual_dirty = true;
                }
                if swe_visual_dirty {
                    let t_mesh = Instant::now();
                    let changed = grid.build_culled_water_mesh_chunks(&mut self.swe_mesh_buf);
                    if changed {
                        self.swe_last_mesh_ms = t_mesh.elapsed().as_secs_f32() * 1000.0;
                        let mut tris = 0u32;
                        for (_, _, m) in &self.swe_mesh_buf {
                            tris += (m.water_indices.len() / 3) as u32;
                        }
                        self.swe_last_water_tris = tris;
                        for old_k in &self.swe_prev_mesh_keys {
                            if !self.swe_mesh_buf.iter().any(|(k, _, _)| k == old_k) {
                                swe_evict_keys.push(*old_k);
                            }
                        }
                        self.swe_prev_mesh_keys.clear();
                        for (k, _, _) in &self.swe_mesh_buf {
                            self.swe_prev_mesh_keys.push(*k);
                        }
                        swe_has_upload = !self.swe_mesh_buf.is_empty();
                    }
                }
            }
            if swe_has_upload {
                let mut batch = std::mem::take(&mut self.swe_mesh_buf);
                for (key, origin, mesh) in batch.drain(..) {
                    self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
                }
                self.swe_mesh_buf = batch;
            }
            self.water_flow_accum += dt;
            if self.water_flow_accum >= 0.05 && self.world.active_water_frontier() > 0 {
                self.water_flow_accum = 0.0;
                let flow = self
                    .world
                    .step_water_flow(self.player.feet_position_f32(), 768, 8);
                if !flow.dirty_chunks.is_empty() {
                    self.gi_dirty = true;
                    let mut dirty_lod0 = Vec::new();
                    for (key, origin, mesh) in flow.dirty_chunks {
                        if key.0 == 0 {
                            self.pending_coarse_lod0.insert((key.1, key.2, key.3));
                            dirty_lod0.push((key.1, key.2, key.3));
                        }
                        self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
                    }
                    if !dirty_lod0.is_empty() {
                        self.streamer.invalidate_mesh_cache_for_lod0(&dirty_lod0);
                        self.streamer.mark_edited_lod0_loaded(&dirty_lod0);
                        self.coarse_remesh_timer = 0.45;
                    }
                }
                for sp in flow.splash_points {
                    self.debris
                        .spawn_water_foam_cubes(sp + Vec3::Y * 0.04, 0.85, 4);
                }
            }
            let flora_solid_ref = &self.static_flora_colliders;
            let (moved_bodies, cluster_impacts, scrape_events) = self.debris.update_falling_bodies(
                dt,
                eye_now,
                fwd_now,
                |p| self.world.is_solid_at_f64(p) || flora_solid_ref.is_solid_point(p),
                |p| self.world.sample_contact_material_f64(p.x, p.y, p.z),
            );
            // Hareket eden/devrilen ağaç veya kütük parçası karakterin içine girdiyse dışarı it
            if !self.player.fly_mode {
                if let Some(pushed) =
                    self.debris
                        .push_player_out_of_bodies(self.player.feet_pos, 0.32, 1.78)
                {
                    let head_clear = !self.world.is_solid_at_f64(pushed + glam::DVec3::Y * 1.55);
                    let waist_clear = !self.world.is_solid_at_f64(pushed + glam::DVec3::Y * 0.75);
                    if head_clear && waist_clear {
                        self.player.feet_pos = pushed;
                    } else {
                        // Yatayda duvar/yamaç varsa karakteri sıkışmamak için kütüğün üstüne çıkar
                        self.player.feet_pos.y += 0.35;
                    }
                }
            }
            let mut wildlife_dirty = false;
            if self.creatures_enabled {
                let player_pos_wl = self.player.feet_position_f32();
                let depth_below_surf_wl =
                    sample_landscape_height_m(player_pos_wl.x, player_pos_wl.z, seed)
                        - player_pos_wl.y;
                let deep_enclosed_cave = is_deep_enclosed_cave(
                    depth_below_surf_wl,
                    self.world.has_overhead_cover(self.player.eye_position(), 48.0),
                );
                let now_s = self.start_time.elapsed().as_secs_f64();
                self.wildlife.set_surface_hibernated(
                    deep_enclosed_cave,
                    now_s,
                    |x, z| sample_landscape_height_m(x, z, seed),
                );
                if !deep_enclosed_cave {
                    self.wildlife.ensure_spawned_around(player_pos_wl, seed);
                }
                let hour_wl = crate::gameplay_hud::sun_angle_to_hour(self.sun_angle);
                let is_night = hour_wl >= 20.0 || hour_wl < 5.5;
                let bp = {
                    use std::cell::Cell;
                    thread_local! {
                        static CACHED_BP: Cell<Option<(u64, mirugeng_voxel::IslandBlueprint)>> =
                            const { Cell::new(None) };
                    }
                    CACHED_BP.with(|c| {
                        if let Some((s, cached)) = c.get() {
                            if s == seed {
                                return cached;
                            }
                        }
                        let fresh = mirugeng_voxel::IslandBlueprint::from_seed(seed);
                        c.set(Some((seed, fresh)));
                        fresh
                    })
                };
                let mut hostile_attacks = Vec::new();
                {
                    use std::cell::RefCell;
                    thread_local! {
                        static LIGHT_SOURCES_BUF: RefCell<Vec<Vec3>> =
                            const { RefCell::new(Vec::new()) };
                    }
                    LIGHT_SOURCES_BUF.with(|cell| {
                        let mut light_sources = cell.borrow_mut();
                        light_sources.clear();
                        for t in &self.placed_torches {
                            light_sources.push(t.flame_pos);
                        }
                        for f in &self.placed_furnaces {
                            if f.is_burning() {
                                light_sources.push(f.flame_pos());
                            }
                        }
                        let is_light_orb = |s: crate::inventory::ItemStack| {
                            crate::catalog::CATALOG_ITEMS
                                .get(s.item)
                                .is_some_and(|e| e.kind == crate::catalog::CatalogKind::LightOrb)
                        };
                        let holding_torch_wl = self.inventory.active_stack().is_some_and(is_light_orb)
                            || self.inventory.offhand_stack().is_some_and(is_light_orb);
                        if holding_torch_wl {
                            light_sources.push(player_pos_wl + Vec3::Y * 1.1);
                        }
                        for torch_pos in self.debris.torch_drop_positions() {
                            light_sources.push(torch_pos);
                        }
                        for arrow_pos in self.projectiles.fire_arrow_light_positions() {
                            light_sources.push(arrow_pos);
                        }
                        self.wildlife.ignore_player =
                            self.game_mode == crate::chat::GameMode::Creative;
                        hostile_attacks = self.wildlife.update_with_threats(
                            dt,
                            player_pos_wl,
                            is_night,
                            &light_sources,
                            &bp,
                            |x, z| sample_landscape_height_m(x, z, seed),
                        );
                    });
                }
                if self.shield_blocking {
                    self.shield_block_age_s = (self.shield_block_age_s + dt).min(10.0);
                } else {
                    self.shield_block_age_s = 0.0;
                }
                if self.game_mode == crate::chat::GameMode::Survival {
                    for ev in hostile_attacks {
                        let can_take_hit = self.vitals.i_frames_t <= 0.0
                            && ev.damage.is_finite()
                            && ev.damage > 0.0;
                        let src_rel_angle = crate::damage::compute_hurt_rel_angle(
                            fwd_now,
                            right_now,
                            ev.pos,
                            player_pos_wl,
                        );
                        if self.shield_blocking
                            && self
                                .inventory
                                .offhand_stack()
                                .is_some_and(|s| s.item == crate::catalog::ITEM_SHIELD)
                        {
                            if self.shield_block_age_s <= crate::wildlife::PARRY_WINDOW_S {
                                self.wildlife.stun_entity(
                                    ev.entity_idx,
                                    crate::wildlife::PARRY_STUN_DURATION_S,
                                );
                                self.audio.play(crate::audio::SoundId::HitMarker);
                                self.player.add_impact_trauma(0.18);
                                self.toasts.push(
                                    "MUKEMMEL BLOK! (PARRY)",
                                    mirugeng_render::hud::HUD_GOLD,
                                );
                                self.menu_dirty = true;
                                continue;
                            }
                            let blocked_dmg = ev.damage * 0.25;
                            let blocked_kb = ev.knockback_speed * 0.30;
                            if self.inventory.wear_offhand_shield() {
                                self.shield_blocking = false;
                                self.shield_block_age_s = 0.0;
                                self.toasts.push(
                                    "KALKAN KIRILDI!",
                                    mirugeng_render::hud::HUD_RED,
                                );
                            } else {
                                self.toasts.push(
                                    "KALKAN BLOKLADI!",
                                    mirugeng_render::hud::HUD_CYAN,
                                );
                            }
                            self.audio.play(crate::audio::SoundId::HitWood);
                            let armor_dr = self
                                .inventory
                                .armor_stats(self.leather_vest_equipped)
                                .damage_reduction;
                            let died = self.vitals.apply_hit_damage_with_reduction(
                                blocked_dmg,
                                armor_dr,
                                src_rel_angle,
                            );
                            if !died && can_take_hit {
                                self.player.apply_knockback(ev.knockback_dir, blocked_kb);
                            }
                            self.menu_dirty = true;
                            continue;
                        }
                        let armor_dr = self
                            .inventory
                            .armor_stats(self.leather_vest_equipped)
                            .damage_reduction;
                        let died = self.vitals.apply_hit_damage_with_reduction(
                            ev.damage,
                            armor_dr,
                            src_rel_angle,
                        );
                        if can_take_hit {
                            for broken in self.inventory.wear_equipped_armor(1) {
                                let nm = crate::catalog::CATALOG_ITEMS[broken.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
                                self.toasts.push(
                                    format!("{nm} KIRILDI!"),
                                    mirugeng_render::hud::HUD_RED,
                                );
                            }
                            if !died {
                                self.player
                                    .apply_knockback(ev.knockback_dir, ev.knockback_speed);
                                self.audio
                                    .play_scaled(crate::audio::SoundId::HitSoft, 1.0, 0.0);
                            }
                            self.menu_dirty = true;
                        }
                    }
                }
                for sp in [
                    mirugeng_render::flora::SPECIES_ANIMAL_RABBIT,
                    mirugeng_render::flora::SPECIES_ANIMAL_DEER,
                    mirugeng_render::flora::SPECIES_ANIMAL_FISH,
                    mirugeng_render::flora::SPECIES_ANIMAL_SHEEP,
                    mirugeng_render::flora::SPECIES_ANIMAL_COW,
                    mirugeng_render::flora::SPECIES_ANIMAL_WOLF,
                    mirugeng_render::flora::SPECIES_ANIMAL_GOLEM,
                    mirugeng_render::flora::SPECIES_ANIMAL_CAVE_CRAWLER,
                    mirugeng_render::flora::SPECIES_ANIMAL_CRYSTAL_GOLEM,
                ] {
                    if let Some(list) = self.flora_lists.get_mut(sp) {
                        list.clear();
                    }
                }
                self.wildlife.append_flora_instances(&mut self.flora_lists[..]);
                wildlife_dirty = true;
            } else {
                for sp in [
                    mirugeng_render::flora::SPECIES_ANIMAL_RABBIT,
                    mirugeng_render::flora::SPECIES_ANIMAL_DEER,
                    mirugeng_render::flora::SPECIES_ANIMAL_FISH,
                    mirugeng_render::flora::SPECIES_ANIMAL_SHEEP,
                    mirugeng_render::flora::SPECIES_ANIMAL_COW,
                    mirugeng_render::flora::SPECIES_ANIMAL_WOLF,
                    mirugeng_render::flora::SPECIES_ANIMAL_GOLEM,
                    mirugeng_render::flora::SPECIES_ANIMAL_CAVE_CRAWLER,
                    mirugeng_render::flora::SPECIES_ANIMAL_CRYSTAL_GOLEM,
                ] {
                    if let Some(list) = self.flora_lists.get_mut(sp) {
                        if !list.is_empty() {
                            list.clear();
                            wildlife_dirty = true;
                        }
                    }
                }
            }
            if let Some(list) = self.flora_lists.get_mut(mirugeng_render::flora::SPECIES_PROJECTILE_ARROW) {
                if !list.is_empty() {
                    list.clear();
                    wildlife_dirty = true;
                }
            }
            self.projectiles.append_flora_instances(&mut self.flora_lists[..]);
            if self
                .flora_lists
                .get(mirugeng_render::flora::SPECIES_PROJECTILE_ARROW)
                .is_some_and(|l| !l.is_empty())
            {
                wildlife_dirty = true;
            }
            let mut debris_dirty = self.debris.update(dt, |p| {
                self.world.is_solid_at_f64(p) || flora_solid_ref.is_solid_point(p)
            });
            // Dünyadaki dikili meşalelerden (tam alev ucundan) canlı 3B ateş + kıvılcım + duman fiziği
            self.torch_fx_accum += dt;
            if self.torch_fx_accum >= 0.14 {
                self.torch_fx_accum = 0.0;
                let wind_v = Vec3::new(self.weather.wind.x, 0.0, self.weather.wind.y);
                let mut nearby_torches: Vec<(f32, usize)> = self
                    .placed_torches
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, t)| {
                        let d2 = (t.flame_pos - eye_now).length_squared();
                        (d2 <= 32.0 * 32.0).then_some((d2, idx))
                    })
                    .collect();
                nearby_torches.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_d2, idx) in nearby_torches.into_iter().take(24) {
                    let t = &self.placed_torches[idx];
                    if t.is_campfire {
                        self.debris.spawn_campfire_flame(t.flame_pos, wind_v);
                    } else {
                        self.debris.spawn_torch_flame(t.flame_pos, wind_v);
                    }
                    debris_dirty = true;
                }
            }
            // Mesafe-sönümlü ateş çıtırtısı (kamp ateşi + yanan taş ocak, ~1.8s aralıkla)
            self.fire_crackle_cd = (self.fire_crackle_cd - dt).max(0.0);
            if self.fire_crackle_cd <= 0.0 {
                let mut best_fire: Option<(f32, Vec3)> = None;
                for t in &self.placed_torches {
                    if t.is_campfire {
                        let d = (t.flame_pos - eye_now).length();
                        if d < 14.0 && best_fire.map_or(true, |(bd, _)| d < bd) {
                            best_fire = Some((d, t.flame_pos));
                        }
                    }
                }
                for f in &self.placed_furnaces {
                    if f.is_burning() {
                        let fp = f.flame_pos();
                        let d = (fp - eye_now).length();
                        if d < 14.0 && best_fire.map_or(true, |(bd, _)| d < bd) {
                            best_fire = Some((d, fp));
                        }
                    }
                }
                if let Some((d, fp)) = best_fire {
                    let pan = (fp - eye_now).normalize_or_zero().dot(right_now).clamp(-1.0, 1.0);
                    self.audio
                        .play_at_distance(crate::audio::SoundId::FireCrackle, d, 14.0, pan);
                    self.fire_crackle_cd = 1.8;
                } else {
                    self.fire_crackle_cd = 0.6;
                }
            }
            // Kontrollü voxel ateş fiziği: kamp ateşi ve ateş okları ağaç/bitki tutuşturur,
            // yağmurda söner, kül/kömür bırakır.
            let mut burnt_colliders: Vec<[f32; 4]> = Vec::new();
            {
                let wind_v = Vec3::new(self.weather.wind.x, 0.0, self.weather.wind.y);
                let campfire_pos_list: Vec<Vec3> = self
                    .placed_torches
                    .iter()
                    .filter(|t| t.is_campfire)
                    .map(|t| t.flame_pos)
                    .collect();
                for ap in self.projectiles.fire_arrow_light_positions() {
                    self.fire_system.ignite_near(
                        ap,
                        crate::fire_system::FIRE_ARROW_IGNITE_RADIUS_M,
                        ap,
                        &self.flora_lists[..],
                        2,
                    );
                }
                let fire_out = self.fire_system.update(
                    dt,
                    self.weather.rain_intensity,
                    &campfire_pos_list,
                    &self.flora_lists[..],
                );
                for fx_pos in fire_out.fx_positions {
                    if (fx_pos - eye_now).length_squared() <= 48.0 * 48.0 {
                        self.debris.spawn_campfire_flame(fx_pos, wind_v);
                        debris_dirty = true;
                    }
                }
                if !fire_out.burnt_out.is_empty() {
                    for ev in fire_out.burnt_out {
                        let wp = Vec3::new(ev.pos_scale[0], ev.pos_scale[1], ev.pos_scale[2]);
                        if let Some(list) = self.flora_lists.get_mut(ev.species) {
                            if let Some(idx) = list.iter().position(|inst| {
                                (inst.pos_scale[0] - ev.pos_scale[0]).abs() < 0.05
                                    && (inst.pos_scale[1] - ev.pos_scale[1]).abs() < 0.05
                                    && (inst.pos_scale[2] - ev.pos_scale[2]).abs() < 0.05
                            }) {
                                list.swap_remove(idx);
                            }
                        }
                        self.flora_streamer.mark_removed(wp);
                        burnt_colliders.push(ev.pos_scale);
                        if let Some(st) = self.render.as_mut() {
                            st.pipeline.remove_static_flora_instance(ev.species, ev.pos_scale);
                        }
                        self.debris.spawn_carve_debris(
                            &[((wp + Vec3::Y * 0.6).into(), mirugeng_voxel::material::COAL_ORE)],
                            wp,
                        );
                        if ev.is_tree {
                            self.debris.spawn_item_drop_with_delay(
                                wp + Vec3::Y * 0.5,
                                Some(Vec3::new(0.0, 1.8, 0.0)),
                                mirugeng_voxel::material::COAL_ORE,
                                crate::catalog::ITEM_COAL,
                                1,
                                0.6,
                            );
                        }
                        debris_dirty = true;
                    }
                    self.menu_dirty = true;
                }
            }
            // Mesafe-sönümlü koyun/inek ortam sesleri (4..9s) ve kurt hırıltısı (2.5..5s)
            if self.creatures_enabled {
                let mut audio_rng = self
                    .total_frames
                    .wrapping_add(1)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ self.world_time.to_bits() as u64;
                audio_rng = (audio_rng ^ (audio_rng >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                audio_rng ^= audio_rng >> 27;
                let rand01 = |x: u64| ((x & 0xFFFF) as f32) / 65535.0;

                self.ambient_animal_cd = (self.ambient_animal_cd - dt).max(0.0);
                if !self.wildlife.surface_hibernated && self.ambient_animal_cd <= 0.0 {
                    let mut candidates: Vec<(f32, Vec3, crate::wildlife::WildlifeKind)> = Vec::new();
                    for ent in &self.wildlife.entities {
                        if matches!(
                            ent.kind,
                            crate::wildlife::WildlifeKind::Sheep | crate::wildlife::WildlifeKind::Cow
                        ) {
                            let d = (ent.pos - eye_now).length();
                            if d < 18.0 {
                                candidates.push((d, ent.pos, ent.kind));
                            }
                        }
                    }
                    if !candidates.is_empty() {
                        let pick = (audio_rng as usize) % candidates.len();
                        let (d, pos, kind) = candidates[pick];
                        let pan = (pos - eye_now).normalize_or_zero().dot(right_now).clamp(-1.0, 1.0);
                        let sid = match kind {
                            crate::wildlife::WildlifeKind::Sheep => crate::audio::SoundId::SheepBleat,
                            _ => crate::audio::SoundId::CowMoo,
                        };
                        self.audio.play_at_distance(sid, d, 18.0, pan);
                        self.ambient_animal_cd = 4.0 + rand01(audio_rng >> 16) * 5.0;
                    } else {
                        self.ambient_animal_cd = 2.0;
                    }
                }

                self.wolf_growl_cd = (self.wolf_growl_cd - dt).max(0.0);
                if !self.wildlife.surface_hibernated && self.wolf_growl_cd <= 0.0 {
                    let mut nearest_wolf: Option<(f32, Vec3)> = None;
                    for ent in &self.wildlife.entities {
                        if ent.kind == crate::wildlife::WildlifeKind::Wolf {
                            let d = (ent.pos - eye_now).length();
                            if d < 24.0 && nearest_wolf.map_or(true, |(bd, _)| d < bd) {
                                nearest_wolf = Some((d, ent.pos));
                            }
                        }
                    }
                    if let Some((d, pos)) = nearest_wolf {
                        let pan = (pos - eye_now).normalize_or_zero().dot(right_now).clamp(-1.0, 1.0);
                        self.audio
                            .play_at_distance(crate::audio::SoundId::WolfGrowl, d, 24.0, pan);
                        self.wolf_growl_cd = 2.5 + rand01(audio_rng >> 32) * 2.5;
                    } else {
                        self.wolf_growl_cd = 1.0;
                    }
                }
            }
            if self.debris.update_item_drops(dt, |p| {
                self.world.is_solid_at_f64(p) || flora_solid_ref.is_solid_point(p)
            }) {
                debris_dirty = true;
            }
            for ps in burnt_colliders {
                self.static_flora_colliders.remove_at(ps);
            }
            let picked_drops = self.debris.collect_nearby_drops(
                self.player.feet_position_f32() + Vec3::new(0.0, 0.8, 0.0),
                1.8,
            );
            if !picked_drops.is_empty() {
                debris_dirty = true;
                let mut any_picked = false;
                for (item, count, durability) in picked_drops {
                    let st = crate::inventory::ItemStack {
                        item,
                        count,
                        durability,
                    };
                    let leftover_stack = self.inventory.add_stack(st);
                    let leftover = leftover_stack.map(|s| s.count).unwrap_or(0);
                    let got = count.saturating_sub(leftover);
                    if got > 0 {
                        any_picked = true;
                        let tag = crate::catalog::CATALOG_ITEMS
                            .get(item)
                            .map(|e| e.short)
                            .unwrap_or("ESYA");
                        let qty_s = crate::inventory::format_compact_count(got as u64);
                        self.toasts.push(
                            format!("+{qty_s} {tag}"),
                            mirugeng_render::hud::HUD_GREEN,
                        );
                        self.chat.push_line(
                            &format!("+{qty_s} {tag}"),
                            crate::chat::ChatLineKind::Success,
                        );
                        self.chat.show_timer = self.chat.show_timer.max(2.0);
                    }
                    if let Some(left_st) = leftover_stack {
                        let drop_mat = crate::inventory::material_for_item(left_st.item);
                        self.debris.spawn_item_drop_with_durability(
                            self.player.feet_position_f32(),
                            None,
                            drop_mat,
                            left_st.item,
                            left_st.count,
                            1.5,
                            left_st.durability,
                        );
                    }
                }
                if any_picked {
                    self.apply_active_hotbar_item();
                    self.menu_dirty = true;
                    self.audio.play(crate::audio::SoundId::ItemPickup);
                }
            }
            {
                use std::cell::Cell;
                thread_local! {
                    static FLORA_GPU_PENDING: Cell<bool> = const { Cell::new(false) };
                }
                let t_fl = Instant::now();
                let player_feet_fl = self.player.feet_position_f32();
                let map_3d_fl = self.world_map.is_3d_camera_active();
                let feet_fl = if map_3d_fl {
                    self.world_map.target_world_pos(player_feet_fl, self.seed)
                } else {
                    player_feet_fl
                };
                let deep_cave_fl = !map_3d_fl
                    && is_deep_enclosed_cave(
                        sample_landscape_height_m(feet_fl.x, feet_fl.z, self.seed) - feet_fl.y,
                        self.world.has_overhead_cover(self.player.eye_position(), 48.0),
                    );
                let updated = !deep_cave_fl
                    && (self.trees_enabled || self.plants_enabled || self.props_enabled)
                    && self
                        .flora_streamer
                        .update_async(feet_fl, &mut self.flora_lists);
                if updated {
                    self.flora_stream_flash = 1.0;
                    self.static_flora_colliders
                        .rebuild(self.flora_lists.as_slice());
                    FLORA_GPU_PENDING.with(|f| f.set(true));
                    flora_stream_ms = t_fl.elapsed().as_secs_f32() * 1000.0;
                } else if FLORA_GPU_PENDING.with(|f| f.replace(false)) {
                    if let Some(state) = self.render.as_mut() {
                        state
                            .pipeline
                            .update_static_flora_instances(glam::DVec3::ZERO, &self.flora_lists);
                    }
                    flora_stream_ms = t_fl.elapsed().as_secs_f32() * 1000.0;
                }
            }
            if !swe_evict_keys.is_empty() {
                for k in &swe_evict_keys {
                    self.pending_gpu_chunk_uploads.remove(k);
                }
            }
            let doors_animating = self.tick_door_animations(dt);
            if let Some(state) = self.render.as_mut() {
                for m in moved_bodies {
                    state.pipeline.set_dynamic_chunk_transform(
                        m.key,
                        m.origin,
                        m.aabb_min,
                        m.aabb_max,
                        m.rot_quat,
                        m.pivot_local,
                    );
                }
                if !cluster_impacts.is_empty() || !scrape_events.is_empty() || !swe_evict_keys.is_empty() {
                    let evict_keys: Vec<_> = cluster_impacts
                        .iter()
                        .filter(|im| {
                            // Yeniden meshlenecek gövdelerin eski GPU anahtarları remesh bütçesine
                            // girdikleri karede (atomik) boşaltılır; aksi halde görünmez kalırlar.
                            !(im.granular_pile.is_none()
                                && im.shatter_shards.is_empty()
                                && !im.shatter_all
                                && im.remesh_body)
                        })
                        .flat_map(|im| im.evict_keys.iter().copied())
                        .chain(scrape_events.iter().flat_map(|sc| sc.evict_keys.iter().copied()))
                        .chain(swe_evict_keys.iter().copied())
                        .collect();
                    if !evict_keys.is_empty() {
                        state.pipeline.evict_chunks(&state.ctx, &evict_keys);
                    }
                }
                let has_drag_arrow = self.tool_mode == crate::build_mode::ToolMode::Build
                    && self.build.drag_dir_lock.is_some();
                if debris_dirty
                    || wildlife_dirty
                    || swe_visual_dirty
                    || doors_animating
                    || has_drag_arrow
                    || !cluster_impacts.is_empty()
                    || !scrape_events.is_empty()
                {
                    self.debris.write_flora_instances(&mut self.flora_lists);
                    Self::append_door_anim_instances_slice(&self.placed_doors, &mut self.flora_lists);
                    if let Some(dir_idx) = self.build.drag_dir_lock {
                        if self.tool_mode == crate::build_mode::ToolMode::Build {
                            let anchor = self
                                .build
                                .drag_start
                                .or_else(|| self.build.last_placed_box.map(|(a, b)| (a + b) * 0.5))
                                .unwrap_or_else(|| self.player.eye_position_f64() + glam::DVec3::Y * 0.2);
                            Self::append_drag_arrow_instances_slice(
                                anchor,
                                dir_idx,
                                self.world_time,
                                &mut self.flora_lists,
                            );
                        }
                    }
                    // Aktif SWE suyunun gövdesi artık dinamik culled su mesh'iyle `water_pipeline` üzerinden çizilir;
                    // SPECIES_PARTICLE_CUBE içinde yalnızca köpük küpleri ve havadaki şelale damlaları kalır.
                    if let Some(grid) = self.swe_grid.as_ref() {
                        if !grid.is_sleeping() {
                            use std::cell::RefCell;
                            thread_local! {
                                static SWE_FOAM_BUF: RefCell<Vec<mirugeng_voxel::FoamCube>> =
                                    const { RefCell::new(Vec::new()) };
                            }
                            let cell_sc = grid.cell_size_m() / 0.14;
                            let mut pushed = 0u32;
                            const MAX_FOAM_CUBES: usize = 1500;
                            let dst = &mut self.flora_lists
                                [mirugeng_render::flora::SPECIES_PARTICLE_CUBE];
                            SWE_FOAM_BUF.with(|cell| {
                                let mut foam_buf = cell.borrow_mut();
                                grid.fill_foam_cubes(0.58, &mut foam_buf);
                                for fc in foam_buf.iter().take(MAX_FOAM_CUBES) {
                                    let sc = (fc.size_m / 0.14).clamp(0.14, 0.72 * cell_sc);
                                    let col_rgb = if fc.is_airborne {
                                        let h = fc.id
                                            .wrapping_mul(747796405)
                                            .wrapping_add(2891336453);
                                        if (h % 10) < 6 {
                                            [0.065, 0.46, 0.49]
                                        } else {
                                            [0.82, 0.93, 0.96]
                                        }
                                    } else {
                                        [0.64, 0.85, 0.89]
                                    };
                                    dst.push(mirugeng_render::flora::FloraInstance {
                                        pos_scale: [fc.pos.x, fc.pos.y, fc.pos.z, sc],
                                        rot_color: [0.0, col_rgb[0], col_rgb[1], col_rgb[2]],
                                    });
                                    pushed += 1;
                                }
                            });
                            self.swe_last_foam_cubes = pushed;
                        }
                    }
                    state
                        .pipeline
                        .update_dynamic_flora_instances(&self.flora_lists);
                }
            }
            for sc in scrape_events {
                let mut terrain_eroded = false;
                if sc.ground_erode_vox > 0 {
                    let eroded = if let Some(ref occ) = sc.ground_occ {
                        self.world.erode_rotated_scrape_f64(
                            sc.origin,
                            sc.size_m,
                            sc.com_local,
                            sc.rot_quat,
                            sc.ground_erode_vox,
                            sc.can_erode_stone,
                            |lx, ly, lz| occ.contains(lx, ly, lz),
                        )
                    } else {
                        self.world.erode_footprint_scrape_f64(
                            sc.ground_erode_origin,
                            sc.ground_erode_size,
                            sc.ground_erode_vox,
                            sc.can_erode_stone,
                        )
                    };
                    if eroded.carved_voxels > 0 {
                        terrain_eroded = true;
                        self.apply_carve_result(
                            eroded,
                            sc.ground_erode_origin
                                + Vec3::new(sc.ground_erode_size.x * 0.5, 0.0, sc.ground_erode_size.z * 0.5),
                        );
                    }
                }
                if let Some(dir_xz) = sc.side_dir_xz {
                    if sc.side_erode_vox > 0 {
                        let eroded = self.world.erode_side_face_f64(
                            sc.origin,
                            sc.size_m,
                            dir_xz,
                            sc.side_erode_vox,
                            sc.side_can_erode_stone,
                        );
                        if eroded.carved_voxels > 0 {
                            terrain_eroded = true;
                            let hit_c = sc.origin
                                + sc.size_m * 0.5
                                + dir_xz * (sc.size_m.x.max(sc.size_m.z) * 0.5);
                            self.apply_carve_result(eroded, hit_c);
                        }
                    }
                }
                if sc.remesh_body {
                    self.remesh_settled_body(sc.body_id, sc.origin, true, true);
                }
                if !terrain_eroded && sc.remesh_body {
                    let sfx = if matches!(
                        sc.dominant_material,
                        mirugeng_voxel::material::STONE
                            | mirugeng_voxel::material::MOSS_STONE
                            | mirugeng_voxel::material::BASALT
                    ) {
                        crate::audio::SoundId::HitStone
                    } else {
                        crate::audio::SoundId::HitDirt
                    };
                    self.audio.play(sfx);
                }
            }
            // Kare başına en fazla 2 zemin/duvar krater işlemi ve 1 gövde remesh çalıştır:
            // büyük çökmede yığılan bloklar aynı karede CPU'yu kilitlemesin.
            let mut impact_erode_budget = 2usize;
            let mut impact_remesh_budget = 1usize;
            for im in cluster_impacts {
                let mut did_erode = false;
                if im.erode_depth_vox > 0 && impact_erode_budget > 0 {
                    impact_erode_budget -= 1;
                    let eroded = if let Some(ref occ) = im.footprint_occ {
                        self.world.erode_rotated_footprint_f64(
                            im.land_origin,
                            im.size_m,
                            im.com_local,
                            im.rot_quat,
                            im.erode_depth_vox,
                            im.can_erode_stone,
                            |lx, ly, lz| occ.contains(lx, ly, lz),
                        )
                    } else {
                        self.world.erode_rotated_footprint_f64(
                            im.land_origin,
                            im.size_m,
                            im.com_local,
                            im.rot_quat,
                            im.erode_depth_vox,
                            im.can_erode_stone,
                            |_, _, _| true,
                        )
                    };
                    if eroded.carved_voxels > 0 {
                        did_erode = true;
                        self.apply_carve_result(eroded, im.impact_center.as_vec3());
                    }
                }
                if let Some(dir_xz) = im.side_impact_dir {
                    if im.side_erode_vox > 0 && impact_erode_budget > 0 {
                        impact_erode_budget -= 1;
                        let eroded = self.world.erode_side_face_f64(
                            im.land_origin,
                            im.size_m,
                            dir_xz,
                            im.side_erode_vox,
                            im.can_erode_stone,
                        );
                        if eroded.carved_voxels > 0 {
                            let hit_c = im.land_origin
                                + im.size_m * 0.5
                                + dir_xz * (im.size_m.x.max(im.size_m.z) * 0.5);
                            self.apply_carve_result(eroded, hit_c);
                        }
                    }
                }
                if let Some((pile_c, pile_vel_xz, pile_vox)) = im.granular_pile {
                    let dirty = self
                        .world
                        .deposit_granular_pile_f64(pile_c, pile_vel_xz, &pile_vox);
                    self.upload_dirty_world_chunks(dirty);
                } else if !im.shatter_shards.is_empty() {
                    for (s_orig, s_size, s_vox, s_rot, s_vel, fgen, drop_items) in im.shatter_shards {
                        self.spawn_shatter_shard(
                            s_orig,
                            s_size,
                            s_vox,
                            s_rot,
                            s_vel,
                            fgen,
                            drop_items,
                        );
                    }
                } else if !im.shatter_all && im.remesh_body {
                    let mut settled = im.land_origin;
                    // Aşınan taban izin içine tam otursun (yalnızca gerçekten aşındıysa)
                    if did_erode {
                        settled.y -=
                            (im.erode_depth_vox.max(0) as f32) * mirugeng_voxel::MICRO_VOXEL_M * 0.5;
                    }
                    if impact_remesh_budget > 0 {
                        impact_remesh_budget -= 1;
                        if !im.evict_keys.is_empty() {
                            if let Some(state) = self.render.as_mut() {
                                state.pipeline.evict_chunks(&state.ctx, &im.evict_keys);
                            }
                        }
                        self.remesh_settled_body(im.body_id, settled, false, true);
                    } else {
                        if let Some(existing) = self
                            .pending_impact_remeshes
                            .iter_mut()
                            .find(|(bid, _, _)| *bid == im.body_id)
                        {
                            existing.1 = settled;
                            for k in im.evict_keys {
                                if !existing.2.contains(&k) {
                                    existing.2.push(k);
                                }
                            }
                        } else {
                            self.pending_impact_remeshes.push_back((
                                im.body_id,
                                settled,
                                im.evict_keys,
                            ));
                        }
                    }
                }
                if im.erode_depth_vox == 0 {
                    let sfx = if matches!(
                        im.dominant_material,
                        mirugeng_voxel::material::STONE
                            | mirugeng_voxel::material::MOSS_STONE
                            | mirugeng_voxel::material::BASALT
                    ) {
                        crate::audio::SoundId::HitStone
                    } else {
                        crate::audio::SoundId::HitDirt
                    };
                    self.audio.play(sfx);
                }
            }
            while impact_remesh_budget > 0 {
                let Some((body_id, settled, evict_keys)) = self.pending_impact_remeshes.pop_front()
                else {
                    break;
                };
                impact_remesh_budget -= 1;
                if !evict_keys.is_empty() {
                    if let Some(state) = self.render.as_mut() {
                        state.pipeline.evict_chunks(&state.ctx, &evict_keys);
                    }
                }
                self.remesh_settled_body(body_id, settled, false, true);
            }
            self.update_distant_phys_lod(self.player.eye_position_f64().as_vec3());
            if self.total_frames % 4 == 0 && self.debris.active_moving_body_count() < 8 {
                if let Some(collapse_res) = self.world.step_pending_collapse() {
                    let center = collapse_res
                        .detached_clusters
                        .first()
                        .map(|c| Vec3::from_array(c.origin))
                        .unwrap_or_else(|| self.player.eye_position());
                    self.apply_carve_result(collapse_res, center);
                }
            }
        }
        let t_coarse = Instant::now();
        if self.coarse_remesh_timer > 0.0 {
            self.coarse_remesh_timer -= dt;
            if self.coarse_remesh_timer <= 0.0 {
                self.coarse_remesh_timer = 0.0;
                self.flush_pending_coarse_lod_remesh();
            }
        }
        let coarse_remesh_ms = t_coarse.elapsed().as_secs_f32() * 1000.0;
        let t_async = Instant::now();
        self.poll_async_world_jobs();
        let async_poll_ms = t_async.elapsed().as_secs_f32() * 1000.0;
        if !ui_blocking {
            let eye = self.player.eye_position();
            self.weather.update(dt, eye.x, eye.y, eye.z, self.seed);
        }
        let moving_for_fx = !ui_blocking
            && (self.pressed_keys.contains(&KeyCode::KeyW)
                || self.pressed_keys.contains(&KeyCode::KeyA)
                || self.pressed_keys.contains(&KeyCode::KeyS)
                || self.pressed_keys.contains(&KeyCode::KeyD));
        let sprinting_for_fx = moving_for_fx
            && can_sprint
            && (self.pressed_keys.contains(&KeyCode::ShiftLeft)
                || self.pressed_keys.contains(&KeyCode::ShiftRight));
        {
            let eye = self.player.eye_position();
            let underwater = self.world.is_water_at(eye);
            self.audio.set_ambience(
                self.weather.wind.length(),
                self.weather.rain_intensity,
                eye.y,
                underwater,
            );
            let audio_ground_y =
                mirugeng_voxel::sample_landscape_height_m(eye.x, eye.z, self.seed);
            let audio_cave_depth = (audio_ground_y - eye.y).max(0.0);
            self.audio.set_cave_depth(audio_cave_depth);
            if self.weather.take_thunder_trigger() && !underwater {
                self.audio.play(crate::audio::SoundId::Thunder);
            }
            let cur_in_water = self.player.is_in_water();
            let p = self.player.feet_pos.as_vec3();
            if cur_in_water && !self.prev_in_water {
                self.audio.play(crate::audio::SoundId::SplashEnter);
                self.debris.spawn_water_foam_cubes(
                    Vec3::new(p.x, mirugeng_voxel::LANDSCAPE_WATER_Y_M + 0.08, p.z),
                    2.4,
                    16,
                );
            } else if !cur_in_water && self.prev_in_water {
                self.audio.play(crate::audio::SoundId::SplashExit);
            }
            if self.water_foam_cd > 0.0 {
                self.water_foam_cd -= dt;
            }
            if cur_in_water && moving_for_fx && self.water_foam_cd <= 0.0 {
                self.water_foam_cd = 0.11;
                self.debris.spawn_water_foam_cubes(
                    Vec3::new(p.x, mirugeng_voxel::LANDSCAPE_WATER_Y_M + 0.05, p.z),
                    1.1,
                    3,
                );
            }
            self.prev_in_water = cur_in_water;

            let cur_grounded = self.player.grounded;
            if cur_grounded
                && !self.prev_grounded
                && !self.player.fly_mode
                && !self.player.glide_mode
                && !cur_in_water
            {
                self.audio.play(crate::audio::SoundId::Land);
            }
            self.prev_grounded = cur_grounded;

            if cur_grounded && moving_for_fx && !self.player.fly_mode && !self.player.glide_mode {
                let step_idx = (self.player.bob_phase() / std::f32::consts::PI).floor() as i32;
                if step_idx != self.prev_bob_step {
                    self.prev_bob_step = step_idx;
                    let step_snd = if cur_in_water {
                        crate::audio::SoundId::FootstepWater
                    } else {
                        let vox_d = mirugeng_voxel::MICRO_VOXEL_M as f64;
                        let fx = (self.player.feet_pos.x / vox_d).floor() as i32;
                        let fy = ((self.player.feet_pos.y - 0.18) / vox_d).floor() as i32;
                        let fz = (self.player.feet_pos.z / vox_d).floor() as i32;
                        match self.world.get_voxel(fx, fy, fz) {
                            mirugeng_voxel::material::STONE
                            | mirugeng_voxel::material::MOSS_STONE
                            | mirugeng_voxel::material::BASALT
                            | mirugeng_voxel::material::WET_GRAVEL
                            | mirugeng_voxel::material::CRYSTAL
                            | mirugeng_voxel::material::PRISM => {
                                crate::audio::SoundId::FootstepStone
                            }
                            mirugeng_voxel::material::SAND
                            | mirugeng_voxel::material::VOLCANIC_SAND => {
                                crate::audio::SoundId::FootstepSand
                            }
                            mirugeng_voxel::material::SNOW => {
                                crate::audio::SoundId::FootstepSnow
                            }
                            mirugeng_voxel::material::WOOD
                            | mirugeng_voxel::material::BIRCH_WOOD => {
                                crate::audio::SoundId::FootstepWood
                            }
                            _ => crate::audio::SoundId::FootstepGrass,
                        }
                    };
                    let gain = if sprinting_for_fx { 1.05 } else { 0.80 };
                    self.audio.play_scaled(step_snd, gain, 0.0);
                }
            }
        }
        let frame_overhead_cover = if self.world_map.is_3d_camera_active() {
            false
        } else {
            self.world
                .has_overhead_cover(self.player.eye_position(), 48.0)
        };
        let t_stream = Instant::now();
        let (stream_uploads, stream_evicts) = self.pump_infinite_streaming(frame_overhead_cover);
        let stream_ms = t_stream.elapsed().as_secs_f32() * 1000.0;
        if let Some(t0) = self.stream_bench_start {
            let loaded = self.stream_bench_loaded;
            let pend = self.stream_pending;
            let gpu_q = self.pending_gpu_chunk_uploads.len();
            let total = loaded + pend + gpu_q;
            if total > self.stream_bench_peak_total {
                self.stream_bench_peak_total = total;
            }
            let peak = self.stream_bench_peak_total.max(1);
            let elapsed_s = t0.elapsed().as_secs_f32();
            let frames_el = self.total_frames.saturating_sub(self.stream_bench_start_frame);
            if self.stream_bench_has_lod5 && (self.stream_bench_milestones & 1) == 0 {
                self.stream_bench_milestones |= 1;
                eprintln!(
                    "[STREAM BENCH] ILK_LOD5+  t={elapsed_s:.2}s frame={frames_el} loaded={loaded} pend={pend} gpu_q={gpu_q} lods={:?}",
                    self.stream_bench_lod_counts
                );
            }
            if loaded >= 500 && (self.stream_bench_milestones & 2) == 0 {
                self.stream_bench_milestones |= 2;
                eprintln!(
                    "[STREAM BENCH] 500_CHUNK  t={elapsed_s:.2}s frame={frames_el} loaded={loaded} pend={pend} gpu_q={gpu_q} lods={:?}",
                    self.stream_bench_lod_counts
                );
            }
            if peak > 200 && loaded * 4 >= peak && (self.stream_bench_milestones & 4) == 0 {
                self.stream_bench_milestones |= 4;
                eprintln!(
                    "[STREAM BENCH] %25        t={elapsed_s:.2}s frame={frames_el} loaded={loaded}/{peak} pend={pend} gpu_q={gpu_q}"
                );
            }
            if peak > 200 && loaded * 2 >= peak && (self.stream_bench_milestones & 8) == 0 {
                self.stream_bench_milestones |= 8;
                eprintln!(
                    "[STREAM BENCH] %50        t={elapsed_s:.2}s frame={frames_el} loaded={loaded}/{peak} pend={pend} gpu_q={gpu_q}"
                );
            }
            if peak > 200 && loaded * 4 >= peak * 3 && (self.stream_bench_milestones & 16) == 0 {
                self.stream_bench_milestones |= 16;
                eprintln!(
                    "[STREAM BENCH] %75        t={elapsed_s:.2}s frame={frames_el} loaded={loaded}/{peak} pend={pend} gpu_q={gpu_q}"
                );
            }
            if frames_el == 95 && (self.stream_bench_milestones & 64) == 0 {
                self.stream_bench_milestones |= 64;
                eprintln!(
                    "[STREAM BENCH] KARE_95    t={elapsed_s:.2}s loaded={loaded}/{peak} ({:.1}%) pend={pend} gpu_q={gpu_q} lods={:?}",
                    loaded as f32 * 100.0 / peak as f32,
                    self.stream_bench_lod_counts
                );
            }
            if frames_el > 10 && pend == 0 && gpu_q == 0 {
                eprintln!(
                    "[STREAM BENCH] TAMAMLANDI t={elapsed_s:.2}s frame={frames_el} loaded={loaded} peak={peak} lods={:?}",
                    self.stream_bench_lod_counts
                );
                self.stream_bench_start = None;
            }
        }

        // Güneş açısı: modül sabitindeki 48 dakikalık gün-gece döngüsü (SUN_RAD_PER_SEC)
        if !ui_blocking {
            if self.auto_sun {
                self.sun_angle = (self.sun_angle + dt * SUN_RAD_PER_SEC * self.time_scale)
                    .rem_euclid(std::f32::consts::TAU);
            }
            self.world_time += dt * self.time_scale.min(100.0);
        }
        if self.equip_anim_t < 1.0 {
            self.equip_anim_t = (self.equip_anim_t + dt * 4.8).min(1.0);
        }
        // Kamera dönüş gecikmesi (look lag sway) — yumuşak üstel sönüm
        let mut dyaw = self.player.yaw - self.vm_prev_yaw;
        if dyaw > std::f32::consts::PI {
            dyaw -= std::f32::consts::TAU;
        } else if dyaw < -std::f32::consts::PI {
            dyaw += std::f32::consts::TAU;
        }
        let dpitch = self.player.pitch - self.vm_prev_pitch;
        self.vm_prev_yaw = self.player.yaw;
        self.vm_prev_pitch = self.player.pitch;
        let target_sx = (-dyaw * 2.2).clamp(-1.0, 1.0);
        let target_sy = (dpitch * 2.2).clamp(-1.0, 1.0);
        let sway_k = 1.0 - (-14.0 * dt).exp();
        self.vm_sway_x += (target_sx - self.vm_sway_x) * sway_k;
        self.vm_sway_y += (target_sy - self.vm_sway_y) * sway_k;
        self.vm_hit_flash = (self.vm_hit_flash - dt * 11.0).max(0.0);
        self.vm_throw_t = (self.vm_throw_t - dt * 4.5).max(0.0);
        if self.vm_hitstop > 0.0 {
            self.vm_hitstop = (self.vm_hitstop - dt).max(0.0);
        }
        static PREV_EAT_PITCH_DIP: std::sync::atomic::AtomicU32 =
            std::sync::atomic::AtomicU32::new(0);
        static FURNACE_FX_ACCUM: std::sync::atomic::AtomicU32 =
            std::sync::atomic::AtomicU32::new(0);

        if !ui_blocking {
            if self.bow_drawing {
                self.bow_draw_secs = (self.bow_draw_secs + dt).min(crate::projectiles::BOW_MAX_DRAW_SECS);
            }
            // Yemek yeme animasyonu tik'i
            if self.eat_state.is_eating() {
                let cur_slot = self.inventory.active_slot;
                let cur_item = self.inventory.active_stack().map(|s| s.item);
                let er = self.eat_state.tick(dt, cur_slot, cur_item);
                let prev_dip = f32::from_bits(
                    PREV_EAT_PITCH_DIP.load(std::sync::atomic::Ordering::Relaxed),
                );
                let next_dip = if er.finished { 0.0 } else { er.camera_pitch_dip };
                let delta_dip = next_dip - prev_dip;
                if delta_dip.abs() > 1e-6 {
                    self.player.pitch = (self.player.pitch + delta_dip).clamp(-1.55, 1.55);
                }
                PREV_EAT_PITCH_DIP.store(
                    next_dip.to_bits(),
                    std::sync::atomic::Ordering::Relaxed,
                );
                if er.bite_triggered {
                    self.audio.play(crate::audio::SoundId::HitDirt);
                }
                if er.finished {
                    if let Some(item_id) = er.item_consumed {
                        if self.inventory.remove_item(item_id, 1) {
                            match item_id {
                                crate::catalog::ITEM_COOKED_FOOD => {
                                    self.vitals.consume_food(70.0, 25.0, 35.0);
                                    self.toasts.push("+70 ACLIK +25 SU +35 CAN", mirugeng_render::hud::HUD_GOLD);
                                }
                                crate::catalog::ITEM_RAW_MEAT => {
                                    self.vitals.consume_food(12.0, 0.0, 2.0);
                                    self.toasts.push("+12 ACLIK +2 CAN", mirugeng_render::hud::HUD_RED);
                                }
                                _ => {
                                    self.vitals.consume_food(35.0, 15.0, 10.0);
                                    self.toasts.push("+35 ACLIK +15 SU +10 CAN", mirugeng_render::hud::HUD_GREEN);
                                }
                            }
                            self.menu_dirty = true;
                            self.apply_active_hotbar_item();
                        }
                    }
                }
            } else {
                let prev_dip = f32::from_bits(
                    PREV_EAT_PITCH_DIP.swap(0, std::sync::atomic::Ordering::Relaxed),
                );
                if prev_dip.abs() > 1e-6 {
                    self.player.pitch = (self.player.pitch - prev_dip).clamp(-1.55, 1.55);
                }
            }
            if !self.planted_crops.is_empty() {
                let prev_sum: u32 = self.planted_crops.iter().map(|c| c.stage as u32).sum();
                crate::storage::PlantedCrop::tick_all(&mut self.planted_crops, dt);
                let next_sum: u32 = self.planted_crops.iter().map(|c| c.stage as u32).sum();
                if next_sum != prev_sum {
                    self.sync_planted_crop_instances();
                }
            }
            // Yay okları balistik güncelleme ve yerden geri toplama
            let mut arrow_kills: Vec<(Vec3, Vec<(usize, u32)>)> = Vec::new();
            let mut arrow_impacts: Vec<Vec3> = Vec::new();
            let arrow_hits = {
                let world_ref = &self.world;
                let debris_ref = &self.debris;
                let flora_colliders_ref = &self.static_flora_colliders;
                self.projectiles.update_with_impacts(
                    dt,
                    &mut self.wildlife,
                    |p| {
                        let pd = p.as_dvec3();
                        world_ref.is_solid_at_f64(pd)
                            || flora_colliders_ref.is_solid_point(pd)
                            || debris_ref.is_point_in_resting_body(pd.x, pd.y, pd.z)
                    },
                    |pos, drops| arrow_kills.push((pos, drops.to_vec())),
                    |imp_pos| arrow_impacts.push(imp_pos),
                )
            };
            if !arrow_impacts.is_empty() {
                let eye_imp = self.player.eye_position();
                let (_, right_imp, _) = self.player.basis();
                for imp_pos in arrow_impacts {
                    let d = (imp_pos - eye_imp).length();
                    let pan = (imp_pos - eye_imp)
                        .normalize_or_zero()
                        .dot(right_imp)
                        .clamp(-1.0, 1.0);
                    self.audio
                        .play_at_distance(crate::audio::SoundId::ArrowImpact, d, 28.0, pan);
                }
            }
            if arrow_hits > 0 {
                self.vitals.trigger_hit_marker();
                self.audio.play(crate::audio::SoundId::HitMarker);
                self.menu_dirty = true;
            }
            for (ki, (pos, drops)) in arrow_kills.into_iter().enumerate() {
                for (di, (item, count)) in drops.into_iter().enumerate() {
                    let drop_mat = crate::inventory::material_for_item(item);
                    let angle = (di as f32) * 2.1 + (ki as f32) * 0.7;
                    let pop_vel = Vec3::new(angle.cos() * 1.15, 2.35, angle.sin() * 1.15);
                    self.debris.spawn_item_drop_with_delay(
                        pos + Vec3::Y * 0.35,
                        Some(pop_vel),
                        drop_mat,
                        item,
                        count,
                        1.0,
                    );
                }
                self.debris.spawn_carve_debris(&[((pos + Vec3::Y * 0.4).into(), mirugeng_voxel::material::WOOD)], pos);
                self.audio.play(crate::audio::SoundId::ItemPickup);
                self.menu_dirty = true;
            }
            let (picked_norm, picked_fire, picked_crys) = self
                .projectiles
                .try_collect_near_by_kind(self.player.feet_position_f32(), 1.6);
            for (item_id, count, label) in [
                (crate::catalog::ITEM_ARROW, picked_norm, "OK"),
                (crate::catalog::ITEM_FIRE_ARROW, picked_fire, "ATES OKU"),
                (crate::catalog::ITEM_CRYSTAL_ARROW, picked_crys, "KRISTAL OK"),
            ] {
                if count == 0 {
                    continue;
                }
                let left = self.inventory.add_item(item_id, count);
                let added = count.saturating_sub(left);
                if added > 0 {
                    self.toasts
                        .push(format!("+{added} {label}"), mirugeng_render::hud::HUD_CYAN);
                    self.audio.play(crate::audio::SoundId::ItemPickup);
                    self.menu_dirty = true;
                }
                if left > 0 {
                    self.debris.spawn_item_drop(
                        self.player.feet_position_f32() + Vec3::Y * 0.4,
                        mirugeng_voxel::material::WOOD,
                        item_id,
                        left,
                    );
                }
            }
        }
        // #4 Bütçeli 2-nokta alan yıkım işi adımı
        if let Some(mut job) = self.area_demolish.pending_job.take() {
            let (res, finished) = self.world.carve_aabb_filtered_step(
                job.min_v,
                job.max_v,
                &mut job.cursor_vz,
                crate::mining::AREA_DEMOLISH_VOXELS_PER_STEP,
                job.soft_only,
                true,
            );
            job.carved_total = job.carved_total.saturating_add(res.carved_voxels);
            if res.carved_voxels > 0 {
                let vox = mirugeng_voxel::MICRO_VOXEL_M;
                let center = Vec3::new(
                    (job.min_v[0] + job.max_v[0]) as f32 * 0.5,
                    (job.min_v[1] + job.max_v[1]) as f32 * 0.5,
                    (job.min_v[2] + job.max_v[2]) as f32 * 0.5,
                ) * vox;
                let bmin = glam::DVec3::new(
                    job.min_v[0] as f64 * vox as f64 - 0.5,
                    job.min_v[1] as f64 * vox as f64 - 0.5,
                    job.min_v[2] as f64 * vox as f64 - 0.5,
                );
                let bmax = glam::DVec3::new(
                    (job.max_v[0] + 1) as f64 * vox as f64 + 0.5,
                    (job.max_v[1] + 1) as f64 * vox as f64 + 0.5,
                    (job.max_v[2] + 1) as f64 * vox as f64 + 0.5,
                );
                self.apply_carve_result_with_bounds(res, center, bmin, bmax);
            }
            if !finished {
                self.area_demolish.pending_job = Some(job);
            } else if job.carved_total > 0 {
                self.toasts.push("ALAN YIKIM TAMAMLANDI", mirugeng_render::hud::HUD_CYAN);
            }
        }

        let active_role_opt = self
            .inventory
            .active_stack()
            .map(|s| crate::catalog::CATALOG_ITEMS[s.item].role);
        let is_sword_active = matches!(
            active_role_opt,
            Some(
                crate::catalog::ItemRole::WoodSword
                    | crate::catalog::ItemRole::StoneSword
                    | crate::catalog::ItemRole::CopperSword
                    | crate::catalog::ItemRole::IronSword
                    | crate::catalog::ItemRole::GoldSword
                    | crate::catalog::ItemRole::CrystalSword
            )
        );
        let swing_dur = match active_role_opt {
            Some(
                crate::catalog::ItemRole::WoodSword
                | crate::catalog::ItemRole::StoneSword
                | crate::catalog::ItemRole::CopperSword
                | crate::catalog::ItemRole::IronSword
                | crate::catalog::ItemRole::GoldSword
                | crate::catalog::ItemRole::CrystalSword,
            ) => 0.22f32,
            Some(
                crate::catalog::ItemRole::WoodPickaxe
                | crate::catalog::ItemRole::StonePickaxe
                | crate::catalog::ItemRole::CopperPickaxe
                | crate::catalog::ItemRole::IronPickaxe
                | crate::catalog::ItemRole::GoldPickaxe
                | crate::catalog::ItemRole::CrystalPickaxe,
            ) => 0.28,
            Some(
                crate::catalog::ItemRole::WoodAxe
                | crate::catalog::ItemRole::StoneAxe
                | crate::catalog::ItemRole::CopperAxe
                | crate::catalog::ItemRole::IronAxe
                | crate::catalog::ItemRole::GoldAxe
                | crate::catalog::ItemRole::CrystalAxe,
            ) => 0.32,
            Some(
                crate::catalog::ItemRole::WoodShovel
                | crate::catalog::ItemRole::StoneShovel
                | crate::catalog::ItemRole::CopperShovel
                | crate::catalog::ItemRole::IronShovel
                | crate::catalog::ItemRole::GoldShovel
                | crate::catalog::ItemRole::CrystalShovel,
            ) => 0.34,
            _ => 0.30,
        };
        let want_swing =
            !ui_blocking && !is_sword_active && (self.mining.held || self.mouse_left_held);
        for p in &mut self.build.ghost_plans {
            if p.error_flash_t > 0.0 {
                p.error_flash_t = (p.error_flash_t - dt).max(0.0);
            }
        }
        if self.swing_anim_t > 0.0 {
            if self.vm_hitstop <= 0.0 {
                self.swing_anim_t += dt / swing_dur;
                if self.swing_anim_t >= 1.0 {
                    if want_swing {
                        self.swing_anim_t = (self.swing_anim_t - 1.0).clamp(0.001, 0.999);
                    } else {
                        self.swing_anim_t = 0.0;
                    }
                }
            }
        } else if want_swing {
            self.swing_anim_t = 0.001;
        }
        if !ui_blocking && self.pressed_keys.contains(&KeyCode::BracketLeft) {
            self.sun_angle -= dt * 0.9;
            self.world_time -= dt * 55.0;
        }
        if !ui_blocking && self.pressed_keys.contains(&KeyCode::BracketRight) {
            self.sun_angle += dt * 0.9;
            self.world_time += dt * 55.0;
        }
        let had_combat_fx = self.vitals.hit_marker_t > 0.0
            || self.vitals.hurt_dir_str > 0.0
            || self.vitals.damage_flash > 0.0;
        if !ui_blocking {
            let sprinting_now = can_sprint
                && (self.pressed_keys.contains(&KeyCode::ShiftLeft)
                    || self.pressed_keys.contains(&KeyCode::ShiftRight));
            let moving_now = self.pressed_keys.contains(&KeyCode::KeyW)
                || self.pressed_keys.contains(&KeyCode::KeyA)
                || self.pressed_keys.contains(&KeyCode::KeyS)
                || self.pressed_keys.contains(&KeyCode::KeyD);
            self.vitals.update(
                dt,
                self.sun_angle,
                sprinting_now,
                moving_now,
                self.prev_in_water,
                self.game_mode == crate::chat::GameMode::Creative,
            );
            let player_pos_f32 = self.player.feet_position_f32();
            let fire_positions: Vec<(glam::Vec3, bool)> = self
                .placed_torches
                .iter()
                .map(|t| (t.flame_pos, t.is_campfire))
                .collect();
            let warmth_bonus =
                crate::gameplay_hud::compute_fire_warmth_bonus_ex(player_pos_f32, &fire_positions);
            let hour_f = crate::gameplay_hud::sun_angle_to_hour(self.sun_angle);
            let ambient_c = crate::gameplay_hud::compute_ambient_temp_c(
                player_pos_f32,
                self.seed,
                hour_f,
                self.vitals.season_index(),
                &self.weather,
            );
            let armor_stats_frame = self.inventory.armor_stats(self.leather_vest_equipped);
            let enclosure = {
                thread_local! {
                    static SHELTER_CACHE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((-1.0, 0.0)) };
                }
                let t = self.weather.precip_time;
                let (last_t, cached) = SHELTER_CACHE.with(|c| c.get());
                if last_t < 0.0 || (t - last_t).abs() >= 0.25 {
                    let e = self
                        .world
                        .sky_enclosure_factor(player_pos_f32 + glam::Vec3::Y * 1.4, 9.0);
                    SHELTER_CACHE.with(|c| c.set((t, e)));
                    e
                } else {
                    cached
                }
            };
            let outdoor_factor = 1.0 - ((enclosure - 0.35) / 0.65).clamp(0.0, 1.0) * 0.72;
            self.audio.set_outdoor_factor(outdoor_factor);
            let glide_wind = if self.player.glide_mode
                && !self.player.grounded
                && !self.prev_in_water
            {
                let spd = self.player.glide_vel.length();
                let t = ((spd - 6.0) / (38.0 - 6.0)).clamp(0.0, 1.0);
                let base_glide_wind = 0.25 + t * 0.75;
                let thermal_boost = (self.player.thermal_updraft_mps2 / 14.0).clamp(0.0, 0.35);
                (base_glide_wind + thermal_boost).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.audio.set_glide_wind(glide_wind);
            let sun_elev = self.sun_angle.sin();
            let player_y = player_pos_f32.y;
            let bird_biome = matches!(
                self.weather.active_biome,
                mirugeng_voxel::biome_gen::BiomeId::TemperateForest
                    | mirugeng_voxel::biome_gen::BiomeId::Plains
                    | mirugeng_voxel::biome_gen::BiomeId::Jungle
                    | mirugeng_voxel::biome_gen::BiomeId::Swamp
            );
            let forest_birds = if bird_biome
                && sun_elev > 0.08
                && player_y > mirugeng_voxel::LANDSCAPE_WATER_Y_M - 4.0
                && player_y < mirugeng_voxel::LANDSCAPE_WATER_Y_M + 165.0
            {
                ((sun_elev - 0.08) / 0.35).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.audio.set_forest_birds(forest_birds);
            let shelter_thermal_c = if enclosure > 0.60 {
                let frac = ((enclosure - 0.60) / 0.40).clamp(0.0, 1.0);
                if ambient_c < 14 {
                    (frac * 8.0).round() as i32
                } else if ambient_c > 28 {
                    -((frac * 6.0).round() as i32)
                } else {
                    0
                }
            } else {
                0
            };
            let eff_temp_c = (ambient_c
                + warmth_bonus
                + armor_stats_frame.cold_insulation_c
                + shelter_thermal_c)
                .clamp(-40, 55);
            self.vitals.apply_thermal_effect(
                dt,
                eff_temp_c,
                warmth_bonus > 0 || (enclosure > 0.68 && ambient_c < 16),
                self.game_mode == crate::chat::GameMode::Creative,
            );
            // Survival yüksekten düşüş hasarı ve gerçek ölüm / başlangıca dönüş
            let fall_impact = self.player.take_fall_impact_mps();
            if self.game_mode == crate::chat::GameMode::Survival
                && !self.player.fly_mode
                && !self.player.glide_mode
                && !self.player.is_in_water()
                && fall_impact > 10.5
            {
                let raw_dmg = ((fall_impact - 10.5) * 6.5).clamp(4.0, 95.0);
                let reduction = armor_stats_frame.damage_reduction;
                let dmg = raw_dmg * (1.0 - reduction);
                for broken in self.inventory.wear_equipped_armor(1) {
                    let nm = crate::catalog::CATALOG_ITEMS[broken.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
                    self.toasts.push(
                        format!("{nm} KIRILDI!"),
                        mirugeng_render::hud::HUD_RED,
                    );
                }
                let _ = self.vitals.apply_damage(dmg);
                self.audio.play_scaled(crate::audio::SoundId::Land, 1.15, 0.0);
                self.toasts.push(
                    format!("-{} DUSUS HASARI", dmg.round() as i32),
                    mirugeng_render::hud::HUD_RED,
                );
                self.menu_dirty = true;
            }
            if self.game_mode == crate::chat::GameMode::Survival && self.vitals.health <= 0.0 {
                let safe_feet = if let Some(rp) = self.respawn_pos {
                    crate::spawn::ensure_safe_spawn_above_world(&self.world, rp.as_vec3())
                } else {
                    let (scenic_feet, _) = crate::spawn::find_scenic_spawn(self.seed);
                    crate::spawn::ensure_safe_spawn_above_world(&self.world, scenic_feet)
                };
                let _ = self.debris.release_held_body();
                self.close_station();
                self.stop_hold_mining();
                self.tree_chop = None;
                self.log_chop = None;
                self.build.drag_start = None;
                self.build.drag_start_normal = None;
                self.build.paint_held = false;
                self.last_mirror_plane = None;
                self.player.feet_pos = safe_feet.as_dvec3();
                self.player.reset_physics_state();
                self.vitals.respawn_restore();
                self.audio.play(crate::audio::SoundId::Land);
                self.toasts.push(
                    "OLDUN - BASLANGICA DONDUN",
                    mirugeng_render::hud::HUD_RED,
                );
                self.chat.push_line(
                    "HAYATTA KALMA: OLDUN, BASLANGIC NOKTASINA DONDUN.",
                    crate::chat::ChatLineKind::Error,
                );
                self.chat.show_timer = self.chat.show_timer.max(5.0);
                self.menu_dirty = true;
            }
        }
        if !self.menu_open {
            // Aktif taş ocakların yakıt/pişirme ve kor parçacık güncellemesi (istasyon paneli açıkken de akar)
            let mut f_accum = f32::from_bits(
                FURNACE_FX_ACCUM.load(std::sync::atomic::Ordering::Relaxed),
            ) + dt;
            let emit_furnace_fx = if f_accum >= 0.16 {
                f_accum = 0.0;
                true
            } else {
                false
            };
            FURNACE_FX_ACCUM.store(
                f_accum.to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
            let wind_f = Vec3::new(self.weather.wind.x, 0.0, self.weather.wind.y);
            for f in self.placed_furnaces.iter_mut() {
                let fr = f.tick(dt);
                if emit_furnace_fx && fr.emit_ember {
                    self.debris.spawn_torch_flame(f.flame_pos(), wind_f);
                }
            }
            if self.leather_vest_equipped
                && self.game_mode == crate::chat::GameMode::Survival
                && !crate::inventory::inventory_has_item(
                    &self.inventory,
                    crate::catalog::ITEM_LEATHER_VEST,
                )
            {
                self.leather_vest_equipped = false;
                self.menu_dirty = true;
            }
        }
        if self.toasts.update(dt) {
            self.menu_dirty = true;
        }
        if self.vm_hit_flash > 0.0
            || self.vm_throw_t > 0.0
            || self.equip_anim_t < 1.0
            || self.eat_state.is_eating()
            || self.bow_drawing
            || had_combat_fx
            || self.vitals.hit_marker_t > 0.0
            || self.vitals.hurt_dir_str > 0.0
            || self.vitals.damage_flash > 0.0
        {
            self.menu_dirty = true;
        }

        if self.open_station.is_open() && !self.station_still_valid() {
            self.close_station();
            self.set_cursor_lock(true);
        }
        let overlay_open = self.menu_open
            || self.worlds_panel_open
            || self.inventory.open
            || self.world_map.open
            || self.palette_editor.open
            || self.chat.open
            || self.open_station.is_open()
            || self.chat.show_timer > 0.0;

        let t_hud = Instant::now();
        if self.palette_editor.open {
            let feet = self.player.feet_position_f32();
            let biome = mirugeng_voxel::terrain_noise::sample_biome_at(
                feet.x,
                feet.z,
                self.seed,
            );
            self.hud_canvas.clear();
            self.palette_editor.draw_panel(&mut self.hud_canvas, biome);
            if let Some(state) = self.render.as_mut() {
                state.pipeline.update_hud(self.hud_canvas.as_bytes());
            }
            self.menu_dirty = false;
            self.hud_timer = Instant::now();
        } else if self.world_map.open {
            if self.world_map.is_3d_camera_active() {
                let _ = self.world_map.poll_worker();
                self.refresh_world_map_panel();
                self.hud_timer = Instant::now();
            } else {
                let map_ready = self.world_map.poll_worker();
                if self.menu_dirty || map_ready || self.hud_timer.elapsed().as_secs_f32() >= 0.25 {
                    self.refresh_world_map_panel();
                    self.hud_timer = Instant::now();
                }
            }
        } else if self.worlds_panel_open {
            if self.menu_dirty || self.hud_timer.elapsed().as_secs_f32() >= 0.25 {
                self.refresh_worlds_panel();
                self.hud_timer = Instant::now();
            }
        } else if self.menu_open {
            if self.menu_dirty || self.hud_timer.elapsed().as_secs_f32() >= 0.20 {
                self.refresh_menu();
                self.hud_timer = Instant::now();
            }
        } else if self.open_station.is_open() {
            if self.menu_dirty || self.hud_timer.elapsed().as_secs_f32() >= 0.10 {
                self.refresh_station_panel();
                self.menu_dirty = false;
                self.hud_timer = Instant::now();
            }
        } else if self.inventory.open {
            if self.menu_dirty {
                self.refresh_inventory();
                self.menu_dirty = false;
            }
        } else if self.total_frames == 0
            || self.menu_dirty
            || self.mode_wheel.open
            || (self.screenshot_path.is_some() && self.total_frames == 30)
            || self.hud_timer.elapsed().as_secs_f32() >= 0.05
        {
            if let Some(state) = self.render.as_ref() {
                if self.current_fps < 1.0 && self.fps_frames > 0 {
                    let secs = self.fps_timer.elapsed().as_secs_f32().max(0.001);
                    self.current_fps = self.fps_frames as f32 / secs;
                    self.current_frame_ms = (secs / self.fps_frames as f32) * 1000.0;
                }
                let ext = state.ctx.swapchain.extent;
                self.refresh_hud(ext.width, ext.height);
                self.menu_dirty = false;
                self.hud_timer = Instant::now();
            }
        }
        let hud_ms = t_hud.elapsed().as_secs_f32() * 1000.0;

        // Explore tracking + optional MIRUGENG_START_MAP env hook for testing
        if !self.world_map.open && self.total_frames % 15 == 0 {
            let fp = self.player.feet_position_f32();
            self.world_map.mark_explored(fp);
            self.world_map
                .mark_seen_cone(fp, (self.player.yaw.cos(), self.player.yaw.sin()));
        }
        let start_map_env = std::env::var("MIRUGENG_START_MAP").ok();
        let should_open_start_map = matches!(start_map_env.as_deref(), Some("1") | Some("r") | Some("u"))
            || (start_map_env.as_deref() != Some("0") && self.screenshot_path.is_none());
        if self.total_frames == 25 && !self.world_map.open && should_open_start_map {
            let fp = self.player.feet_position_f32();
            self.world_map.open_auto(fp, false);
            self.world_map
                .mark_seen_cone(fp, (self.player.yaw.cos(), self.player.yaw.sin()));
            if start_map_env.as_deref() == Some("r") {
                self.world_map.target_altitude = 900.0;
                self.world_map.player_view_stream_debug = true;
                self.reload_all_chunks_for_stream_debug();
            } else if start_map_env.as_deref() == Some("u") {
                self.world_map.set_layer(crate::world_map::MapLayer::Underground);
                self.world_map.target_altitude = 240.0;
            }
            self.set_cursor_lock(false);
            self.menu_dirty = true;
        }
        if self.world_map.open {
            let mut dx = 0.0f32;
            let mut dz = 0.0f32;
            if self.pressed_keys.contains(&winit::keyboard::KeyCode::KeyA)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ArrowLeft)
            {
                dx -= 1.0;
            }
            if self.pressed_keys.contains(&winit::keyboard::KeyCode::KeyD)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ArrowRight)
            {
                dx += 1.0;
            }
            if self.pressed_keys.contains(&winit::keyboard::KeyCode::KeyW)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ArrowUp)
            {
                dz -= 1.0;
            }
            if self.pressed_keys.contains(&winit::keyboard::KeyCode::KeyS)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ArrowDown)
            {
                dz += 1.0;
            }
            if self.pressed_keys.contains(&winit::keyboard::KeyCode::Space) {
                self.world_map
                    .adjust_altitude(dt * self.world_map.target_altitude * 0.9);
            }
            if self
                .pressed_keys
                .contains(&winit::keyboard::KeyCode::ShiftLeft)
            {
                self.world_map
                    .adjust_altitude(-dt * self.world_map.target_altitude * 0.9);
            }
            let boost = self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftLeft)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftRight);
            self.world_map.pan_continuous(dx, dz, dt, boost);
        }
        let sun_dir = atmosphere_ubo::compute_sun_direction(self.sun_angle, self.weather.atmo.sun_max_elev);
        let (eye_f64, eye) = if self.world_map.is_3d_camera_active() {
            let (map_eye, _) =
                self.world_map
                    .camera_pose(self.player.feet_position_f32(), self.seed, dt);
            (map_eye.as_dvec3(), map_eye)
        } else {
            let e = self.player.eye_position_f64();
            (e, e.as_vec3())
        };
        let light_vps = compute_csm_matrices(eye_f64, sun_dir);
        let elapsed = self.world_time;
        let _ = self.start_time;
        let wireframe = self.wireframe;
        let show_hud = self.show_hud;
        let shadows_enabled = self.shadows_enabled;
        let cloud_mode = self.cloud_mode;
        let mut brush_sphere = [0.0f32; 4];
        let mut brush_half_ext = [0.0f32; 3];
        let mut hovered_keys: Vec<(u8, i32, i32, i32)> = Vec::new();
        self.inspected_body_info = None;
        self.build_preview_extents = None;
        self.build_snapped = false;
        self.build_over_limit = false;
        self.build_preview_cost_units = 0;
        self.build_preview_stock_units = 0;
        self.build_preview_insufficient = false;
        self.build_preview_overlaps_player = false;
        let interact_reach = if self.tool_mode == crate::build_mode::ToolMode::Build {
            18.0
        } else {
            crate::PLAYER_HIT_REACH_M
        };
        let frame_world_hit = if self.cursor_locked {
            self.raycast_break_target_with_reach(interact_reach)
        } else {
            None
        };
        let aim_focus_m = frame_world_hit
            .map(|(hp, _, _)| (hp - eye_f64).length() as f32)
            .unwrap_or(120.0)
            .clamp(0.6, 120.0);
        if self.cursor_locked
            && !self.menu_open
            && !self.worlds_panel_open
            && !self.inventory.open
            && !self.open_station.is_open()
            && !self.mode_wheel.open
            && self.tool_mode == crate::build_mode::ToolMode::Build
        {
            let shift_held = self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftLeft)
                || self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftRight);
            if self.build.eraser_mode || shift_held {
                let (fwd_e, _, _) = self.player.basis();
                let box_opt = if self.build.drag_start.is_some() {
                    let hit = frame_world_hit.map(|(p, n, _)| (p, n));
                    self.resolve_build_box(eye_f64, fwd_e, hit)
                        .map(|(emin, emax, _)| (emin, emax))
                } else {
                    frame_world_hit.map(|(hp, hn, _)| self.resolve_erase_box(hp, hn))
                };
                if let Some((emin, emax)) = box_opt {
                    let center = (emin + emax) * 0.5;
                    let half = ((emax - emin) * 0.5).as_vec3();
                    let rel = (center - eye_f64).as_vec3();
                    let packed_u: u32 = 2u32 << 6;
                    brush_sphere = [rel.x, rel.y, rel.z, 1.0 + (packed_u as f32) * 0.0001];
                    brush_half_ext = [half.x.max(0.0625), half.y.max(0.0625), half.z.max(0.0625)];
                    self.build_preview_extents = Some(half * 2.0);
                    let est_voxels = self
                        .build
                        .estimate_preview_voxels(emin, emax, false, self.build.drag_start.is_some());
                    self.build_preview_cost_units =
                        crate::inventory::item_amount_for_voxels(est_voxels);
                }
            } else {
            let (fwd_b, _, _) = self.player.basis();
            let hit = if self.build.ghost_mode {
                self.raycast_build_target_with_ghosts(18.0)
            } else {
                frame_world_hit.map(|(p, n, _)| (p, n))
            };
            if let Some((bmin, bmax, snapped)) = self.resolve_build_box(eye_f64, fwd_b, hit) {
                let center = (bmin + bmax) * 0.5;
                let half = ((bmax - bmin) * 0.5).as_vec3();
                let rel = (center - eye_f64).as_vec3();
                let dragging = self.build.drag_start.is_some();
                let bp_active = self.build.blueprint_active && self.build.blueprint.is_some();
                let use_sphere = !bp_active && self.build.shape == crate::build_mode::BuildShape::Sphere;
                let est_voxels = if bp_active {
                    self.build
                        .blueprint
                        .as_ref()
                        .map(|bp| bp.voxels.len())
                        .unwrap_or(0)
                        .min(mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS + 1)
                } else {
                    self.build
                        .estimate_preview_voxels(bmin, bmax, use_sphere, dragging)
                        .min(mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS + 1)
                };
                let over_limit =
                    est_voxels > mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS;
                let cost_units = crate::inventory::item_amount_for_voxels(est_voxels);
                let active_item_idx = self.build.active_item_idx();
                let total_stock_voxels = active_item_idx
                    .map(|idx| self.inventory.total_voxels_for_item(idx))
                    .unwrap_or(0);
                let stock_units =
                    crate::inventory::item_amount_for_voxels(total_stock_voxels as usize);
                let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                let insufficient = if is_creative || self.build.ghost_mode {
                    false
                } else {
                    est_voxels as u64 > total_stock_voxels
                };
                let invalid = over_limit || insufficient;
                let locked = self.build.locked_preview.is_some();
                // hud.frag 3B hologram paketleme: w = 1.0 + packed_u * 0.0001 (1.0000..=1.4095)
                // bits 0..2 : shape_id (0=Kutu, 1=Küre, 2=Boş Kutu, 3=Rampa, 4=Silindir, 5=Boş Silindir, 6=Koni)
                // bits 3..4 : ramp_yaw (0=+X, 1=-X, 2=+Z, 3=-Z)
                // bit  5    : ramp_inverted (0=normal, 1=ters)
                // bits 6..7 : durum (0=canlı malzeme, 1=çek-doldur/kilitli/şablon, 2=geçersiz kırmızı)
                // bits 8..11: mat_idx (0..=11 BUILD_MATERIALS indeksi)
                let state_code: u32 = if invalid {
                    2
                } else if self.build.ghost_mode {
                    3
                } else if dragging || locked || bp_active {
                    1
                } else {
                    0
                };
                let shape_id: u32 = if bp_active {
                    0
                } else {
                    self.build.shape.shader_id() & 7
                };
                // bits 8..12: mat_idx (0..=31)
let mat_code: u32 = (self.build.mat_idx as u32) & 31;
                let packed_u: u32 = shape_id
                    | (((self.build.ramp_yaw as u32) & 3) << 3)
                    | ((self.build.ramp_inverted as u32) << 5)
                    | ((state_code & 3) << 6)
                    | (mat_code << 8);
                brush_sphere = [rel.x, rel.y, rel.z, 1.0 + (packed_u as f32) * 0.0001];
                brush_half_ext = [half.x, half.y, half.z];
                self.build_preview_extents = Some(half * 2.0);
                self.build_snapped = snapped;
                self.build_over_limit = over_limit;
                self.build_preview_cost_units = cost_units;
                self.build_preview_stock_units = stock_units;
                self.build_preview_insufficient = insufficient;
                let feet_p = self.player.feet_position_f32().as_dvec3();
                let p_min = glam::DVec3::new(feet_p.x - 0.42, feet_p.y + 0.02, feet_p.z - 0.42);
                let p_max = glam::DVec3::new(feet_p.x + 0.42, feet_p.y + 1.85, feet_p.z + 0.42);
                self.build_preview_overlaps_player = bmax.x > p_min.x
                    && bmin.x < p_max.x
                    && bmax.y > p_min.y
                    && bmin.y < p_max.y
                    && bmax.z > p_min.z
                    && bmin.z < p_max.z;
            }
            }
        } else if self.cursor_locked
            && !self.menu_open
            && !self.worlds_panel_open
            && !self.inventory.open
            && !self.open_station.is_open()
        {
            let (cy, sy) = (self.player.yaw.cos() as f64, self.player.yaw.sin() as f64);
            let (cp, sp) = (self.player.pitch.cos() as f64, self.player.pitch.sin() as f64);
            let fwd_f64 = glam::DVec3::new(cy * cp, sp, sy * cp).normalize_or_zero();
            let world_hit = frame_world_hit;
            let world_t = world_hit
                .as_ref()
                .map(|(p, _, _)| (*p - eye_f64).length())
                .unwrap_or(19.0);
            if let Some((ivox, ikg, imat, ikeys, it)) =
                self.debris.inspect_body_ray(eye_f64, fwd_f64, interact_reach)
            {
                if it <= world_t + 0.05 {
                    hovered_keys = ikeys;
                    self.inspected_body_info = Some((ivox, ikg, imat));
                }
            }
            // Normal modda sol tık kırma alanı:
            // - Tek bütün nesneye (dikili meşale) bakarken: voksel kırma debug ızgarası ÇİZİLMEZ,
            //   yalnızca temiz dış kutu çerçevesi (`w = 2.5`) gösterilir.
            // - Araziye boşta bakarken: hangi voksellerin kırılacağını gösteren şeffaf turuncu önizleme (`w = 3.0 / 4.0`).
            // - Basılı tutarak kırarken (`mining.held && target_center.is_some()`): kilitli hedefte yalnız
            //   dış hat (outline) + %0..%100 ilerleyen çatlak dokusu (`w = base + prog * 0.46`).
            if self.area_demolish.active && self.area_demolish.start.is_some() {
                let end_pos = frame_world_hit
                    .map(|(p, _, _)| p)
                    .unwrap_or_else(|| eye_f64 + fwd_f64 * 4.0);
                let is_creative = self.game_mode == crate::chat::GameMode::Creative;
                self.area_demolish.update_end(end_pos, is_creative);
                if let Some((bmin, bmax)) = self.area_demolish.preview_bounds() {
                    let center = (bmin + bmax) * 0.5;
                    let half = ((bmax - bmin) * 0.5).as_vec3();
                    let rel = (center - eye_f64).as_vec3();
                    // Kırmızı/turuncu alan yıkım hologram çerçevesi (state_code = 2)
                    let packed_u: u32 = 2u32 << 6;
                    brush_sphere = [rel.x, rel.y, rel.z, 1.0 + (packed_u as f32) * 0.0001];
                    brush_half_ext = [half.x.max(0.0625), half.y.max(0.0625), half.z.max(0.0625)];
                    self.build_preview_extents = Some(half * 2.0);
                    let est_voxels = self
                        .build
                        .estimate_preview_voxels(bmin, bmax, false, self.build.drag_start.is_some());
                    self.build_preview_cost_units =
                        crate::inventory::item_amount_for_voxels(est_voxels);
                }
            }
            if hovered_keys.is_empty() && !self.debris.has_held_body() && !self.area_demolish.active {
                if self.is_discrete_station_selected() {
                    if let Some((hp, hn, _)) = frame_world_hit {
                        let (bmin, bmax, _) = self.resolve_single_build_box(hp, hn);
                        let center = (bmin + bmax) * 0.5;
                        let half = ((bmax - bmin) * 0.5).as_vec3();
                        let rel = (center - eye_f64).as_vec3();
                        // bits 8..12: mat_idx (0..=31)
let mat_code: u32 = (self.build.mat_idx as u32) & 31;
                        let packed_u: u32 = mat_code << 8;
                        brush_sphere = [rel.x, rel.y, rel.z, 1.0 + (packed_u as f32) * 0.0001];
                        brush_half_ext = [half.x.max(0.0625), half.y.max(0.0625), half.z.max(0.0625)];
                        self.build_preview_extents = Some(half * 2.0);
                    }
                }
                if brush_sphere[3] <= 0.01 {
                if let Some((t_idx, tt)) =
                    self.raycast_placed_torch(eye_f64, fwd_f64, interact_reach)
                {
                    if tt <= world_t + 0.12 {
                        let t = &self.placed_torches[t_idx];
                        let center = (t.aabb_min + t.aabb_max) * 0.5;
                        let half = ((t.aabb_max - t.aabb_min) * 0.5).as_vec3();
                        let rel = (center - eye_f64).as_vec3();
                        // w = 2.6: voxel_mesh.frag bu AABB içindeki gerçek meşale voksellerine out_alpha = 30.0 yazar ->
                        // post_process.frag tam 3B meşale silüetini fiziksel obje tutarkenki gibi beyaz tek outline çizer!
                        brush_sphere = [rel.x, rel.y, rel.z, 2.6];
                        brush_half_ext = [half.x, half.y, half.z];
                    }
                }
                if brush_sphere[3] <= 0.01 {
                    let locked_active = if self.mining.held
                        && self.tree_chop.is_none()
                        && self.log_chop.is_none()
                    {
                        self.mining.target_center
                    } else {
                        None
                    };
                    if let Some(locked_center) = locked_active {
                        let rel = (locked_center - self.player.eye_position_f64()).as_vec3();
                        let base = if self.mining.target_sphere { 4.0 } else { 3.0 };
                        let prog = self.mining.progress_01().clamp(0.02, 1.0);
                        brush_sphere = [rel.x, rel.y, rel.z, base + prog * 0.46];
                        let h = self.mining.target_half_m;
                        brush_half_ext = [h, h, h];
                    } else {
                        let body_hit =
                            self.debris.raycast_resting_body(eye_f64, fwd_f64, interact_reach);
                        let chosen = match (body_hit, world_hit) {
                            (Some((_, bp, bn, bt)), _) if bt < world_t => Some((bp, bn, false)),
                            (_, Some((wp, wn, th))) => Some((wp, wn, th.is_some())),
                            _ => None,
                        };
                        if let Some((hit_pos, hit_normal, is_tree)) = chosen {
                            if is_tree {
                                // Dikili ağaç (tek bütün nesne): post_process.frag'de beyaz 3B dış silüet outline (out_alpha = 30.0)
                                let rel = (hit_pos - eye_f64).as_vec3();
                                brush_sphere = [rel.x, rel.y, rel.z, 2.6];
                                brush_half_ext = [0.36, 0.55, 0.36];
                            } else {
                                let sz = self.mining_carve_size_m();
                                let center = Self::compute_mining_center(hit_pos, hit_normal, sz, false);
                                let rel = (center - self.player.eye_position_f64()).as_vec3();
                                brush_sphere = [
                                    rel.x,
                                    rel.y,
                                    rel.z,
                                    if self.carve_sphere_mode { 4.0 } else { 3.0 },
                                ];
                                let h = sz * 0.5;
                                brush_half_ext = [h, h, h];
                            }
                        }
                    }
                }
                }
            }
        }

        let held_keys = self.debris.held_chunk_keys();
        let active_keys = self.debris.active_chunk_keys();
        // Aktif planar ayna düzlemi tespiti: baktığımız yüzey AYNA (CRYSTAL) ise gerçek ayna kamerasını ona kilitle!
        let (fwd_m, _, _) = self.player.basis();
        if let Some((hp, hn, _)) = frame_world_hit {
            let probe = hp - hn.as_dvec3() * (mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.5);
            let vx = (probe.x / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
            let vy = (probe.y / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
            let vz = (probe.z / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
            if self.world.get_voxel(vx, vy, vz) == mirugeng_voxel::material::CRYSTAL {
                self.last_mirror_plane = Some((hp, hn.normalize_or_zero()));
            }
        }
        let mut mirror_plane = [0.0f32; 4];
        if let Some((mp, mn)) = self.last_mirror_plane {
            let rel_p = (mp - eye_f64).as_vec3();
            let front_dist = (-rel_p).dot(mn);
            if front_dist > 0.05 && rel_p.length_squared() < 36.0 * 36.0 && fwd_m.dot(mn) < 0.35 {
                let d_rel = rel_p.dot(mn);
                mirror_plane = [mn.x, mn.y, mn.z, d_rel];
            } else if rel_p.length_squared() >= 40.0 * 40.0 {
                self.last_mirror_plane = None;
            }
        }

        let Some(state) = self.render.as_mut() else {
            return;
        };
        state.pipeline.set_held_dynamic_chunks(&held_keys);
        state.pipeline.set_hovered_dynamic_chunks(&hovered_keys);
        state.pipeline.set_active_dynamic_chunks(&active_keys);
        let edited_keys: Vec<(u8, i32, i32, i32)> = if self.show_chunk_borders {
            self.world.loaded_delta_lod0_keys()
        } else {
            Vec::new()
        };
        state.pipeline.set_edited_chunk_keys(&edited_keys);
        let size = state.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        let t_beg = Instant::now();
        let frame = match state.ctx.begin_frame(size.width, size.height) {
            Ok(Some(f)) => f,
            Ok(None) => {
                let _ = state.pipeline.ensure_extent(&state.ctx);
        {
            let feet = self.player.feet_position_f32();
            let player_biome = mirugeng_voxel::terrain_noise::sample_biome_at(
                feet.x,
                feet.z,
                self.seed,
            );
            let gpu_pal = self.palette_editor.build_gpu_palette(player_biome);
            state.pipeline.upload_mat_palette(state.ctx.current_frame, &gpu_pal);
        }
                return;
            }
            Err(e) => {
                eprintln!("[Mirugeng] begin_frame hatasi: {e}");
                event_loop.exit();
                return;
            }
        };
        let begin_frame_ms = t_beg.elapsed().as_secs_f32() * 1000.0;

        if let Err(e) = state.pipeline.ensure_extent(&state.ctx) {
            eprintln!("[Mirugeng] ensure_extent hatasi: {e}");
            event_loop.exit();
            return;
        }

        let (image_index, cmd) = frame;
        let t_fr = Instant::now();
        state.pipeline.flush_retired(&state.ctx);
        let flush_retired_ms = t_fr.elapsed().as_secs_f32() * 1000.0;
        let ext = state.ctx.swapchain.extent;
        let aspect = ext.width as f32 / ext.height.max(1) as f32;
        let ground_y = mirugeng_voxel::sample_landscape_height_m(eye.x, eye.z, self.seed);
        let (vp, inv_vp) = if self.world_map.is_3d_camera_active() {
            let (map_eye, map_pitch) =
                self.world_map
                    .camera_pose(self.player.feet_position_f32(), self.seed, 0.0);
            let mvp = crate::world_map::WorldMapState::map_view_proj_yaw(
                aspect,
                self.world_map.cur_yaw_rad(),
                map_pitch,
            );
            self.world_map.last_cam_pos = map_eye;
            self.world_map.last_vp = mvp.0;
            mvp
        } else {
            self.player.view_proj(aspect, ground_y)
        };
        self.last_vp = vp;
        let (cull_vp, cull_cam) = self.frozen_cull_vp.unwrap_or((vp, eye_f64));

        let overcast = self.weather.overcast();
        let _day_t = ((sun_dir.y + 0.10) / 0.34).clamp(0.0, 1.0);
        let _sunset_t = ((sun_dir.y + 0.16) / 0.24).clamp(0.0, 1.0)
            * (1.0 - ((sun_dir.y - 0.14) / 0.32).clamp(0.0, 1.0));
        let (mut fog_rgb, adaptive_fog_density) = atmosphere_ubo::compute_adaptive_fog(
            sun_dir,
            eye.y,
            overcast,
            self.weather.fog_tint,
            self.weather.fog_density_mult,
            self.forest_mist_mult,
            self.fog_density_mult,
            self.lod_quality,
            self.render_chunks as usize,
        );

        let cam_surf_y = sample_landscape_height_m(eye.x, eye.z, self.seed);
        let cam_in_water_exact = self.world.is_water_at(eye);
        let in_or_near_water = cam_in_water_exact
            || (eye.y >= 63.5
                && eye.y < 64.35
                && self.world.is_water_at(Vec3::new(eye.x, 63.5, eye.z)));
        let overhead_cover = !in_or_near_water && frame_overhead_cover;
        // Yapay kamera-tabanlı karartma kaldırıldı: kapalı oda / pencere ışığı artık gerçek 3B Voksel GI
        // (GPU Radiance Volume) ile her pikselin kendi konumunda hesaplanıyor.
        let cam_depth = if self.world_map.open {
            0.0
        } else if in_or_near_water {
            let mut surf_y = mirugeng_voxel::LANDSCAPE_WATER_Y_M;
            if cam_in_water_exact && eye.y > surf_y + 0.5 {
                let mut probe_y = eye.y;
                for _ in 0..48 {
                    if !self.world.is_water_at(Vec3::new(eye.x, probe_y + 0.25, eye.z)) {
                        break;
                    }
                    probe_y += 0.25;
                }
                surf_y = probe_y + mirugeng_voxel::MICRO_VOXEL_M;
            }
            -(surf_y - eye.y).max(0.0) - 1.0
        } else {
            (cam_surf_y - eye.y).max(0.0)
        };

        self.gi_sync_cd = (self.gi_sync_cd - dt).max(0.0);
        self.gi_emissive_cd = (self.gi_emissive_cd - dt).max(0.0);
        let need_rt = self.path_tracing || self.last_mirror_plane.is_some();
        let t_gi = Instant::now();
        let gi_out = crate::gi_sync::sync_voxel_gi_and_lights(
            &self.world,
            self.flora_lists.as_slice(),
            &mut state.pipeline,
            self.gi_quality,
            &mut self.gi_occ_buf,
            &mut self.gi_last_origin,
            &mut self.gi_dirty,
            &mut self.gi_sync_cd,
            &mut self.gi_emissive_cd,
            &mut self.gi_last_sun_y,
            &mut self.gi_last_lod0_gen,
            &mut self.cached_emissive_lights,
            &mut self.gi_nearby_trees,
            &mut self.gi_trees_eye,
            &mut self.gi_trees_count,
            &mut self.rt_grid_buf,
            &mut self.rt_pool_buf,
            &mut self.rt_last_origin,
            &mut self.rt_pending_dirty,
            need_rt,
            eye,
            sun_dir.y,
        );
        let gi_sync_ms = t_gi.elapsed().as_secs_f32() * 1000.0;
        let gi_origin_cell = gi_out.gi_origin_cell;
        let rt_origin_cell = gi_out.rt_origin_cell;
        if cam_depth > 4.0 {
            let cave_fog_t = ((cam_depth - 4.0) / 16.0).clamp(0.0, 1.0);
            let cave_fog_col = if eye.y < -95.0 {
                Vec3::new(0.042, 0.022, 0.024)
            } else {
                match mirugeng_voxel::sample_cave_biome(eye.x, eye.y, eye.z, self.seed) {
                    mirugeng_voxel::CaveBiome::LushGlow => Vec3::new(0.018, 0.042, 0.040),
                    mirugeng_voxel::CaveBiome::CrystalGrotto => Vec3::new(0.018, 0.036, 0.062),
                    mirugeng_voxel::CaveBiome::Dripstone => Vec3::new(0.026, 0.032, 0.044),
                }
            };
            fog_rgb = fog_rgb.lerp(cave_fog_col, cave_fog_t);
        }

        let mut point_lights_pos_rad = gi_out.pos_rad;
        let mut point_lights_col_int = gi_out.col_int;
        let mut point_lights_occ_a = gi_out.occ_a;
        let mut point_lights_occ_b = gi_out.occ_b;
        let mut active_pl = gi_out.active_pl as u32;
        // Dikili meşalelerin (placed_torches) doğrudan anlık sıcak titreşen nokta ışığı (en yakından uzağa)
        let mut nearby_torch_lights: Vec<(f32, usize, Vec3)> = self
            .placed_torches
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                let rel = t.flame_pos - eye;
                let d2 = rel.length_squared();
                (d2 <= 36.0 * 36.0).then_some((d2, ti, rel))
            })
            .collect();
        nearby_torch_lights.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, ti, rel) in nearby_torch_lights {
            if (active_pl as usize) >= point_lights_pos_rad.len() {
                break;
            }
            let t = &self.placed_torches[ti];
            let flk = 1.0
                + 0.08 * (elapsed * 12.1 + ti as f32 * 1.7).sin()
                + 0.05 * (elapsed * 19.3 + ti as f32 * 2.9).cos();
            let slot = active_pl as usize;
            let (rad, intensity) = if t.is_campfire {
                (17.5, 4.20 * flk)
            } else {
                (14.0, 3.10 * flk)
            };
            point_lights_pos_rad[slot] = [rel.x, rel.y, rel.z, rad];
            point_lights_col_int[slot] = if t.is_campfire {
                [1.0, 0.56, 0.16, intensity]
            } else {
                [1.0, 0.58, 0.18, intensity]
            };
            // occ_a / occ_b hold max unoccluded distance per direction; 0.0 kills all light beyond 0.35m!
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            active_pl += 1;
        }
        // Yanan taş ocakların (placed_furnaces) sıcak nokta ışığı
        for (fi, f) in self.placed_furnaces.iter().enumerate() {
            if !f.is_burning() {
                continue;
            }
            if (active_pl as usize) >= point_lights_pos_rad.len() {
                break;
            }
            let rel = f.flame_pos() - eye;
            if rel.length_squared() > 32.0 * 32.0 {
                continue;
            }
            let flk = 1.0 + 0.07 * (elapsed * 11.3 + fi as f32 * 1.9).sin();
            let rad = 12.0;
            let slot = active_pl as usize;
            point_lights_pos_rad[slot] = [rel.x, rel.y, rel.z, rad];
            point_lights_col_int[slot] = [1.0, 0.50, 0.14, 2.40 * flk];
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            active_pl += 1;
        }
        // Yere düşmüş meşale eşyalarının (debris ItemDrop) canlı sıcak nokta ışığı
        let mut nearby_drop_torches: Vec<(f32, usize, Vec3)> = self
            .debris
            .torch_drop_positions()
            .enumerate()
            .filter_map(|(di, pos)| {
                let rel = pos - eye;
                let d2 = rel.length_squared();
                (d2 <= 36.0 * 36.0).then_some((d2, di, rel))
            })
            .collect();
        nearby_drop_torches.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, di, rel) in nearby_drop_torches {
            if (active_pl as usize) >= point_lights_pos_rad.len() {
                break;
            }
            let flk = 1.0
                + 0.09 * (elapsed * 13.7 + di as f32 * 2.1).sin()
                + 0.05 * (elapsed * 21.1 + di as f32 * 3.3).cos();
            let slot = active_pl as usize;
            let rad = 11.5;
            point_lights_pos_rad[slot] = [rel.x, rel.y + 0.12, rel.z, rad];
            point_lights_col_int[slot] = [1.0, 0.58, 0.18, 2.60 * flk];
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            active_pl += 1;
        }
        // Yanan ağaç/bitki odaklarının sıcak titreşimli nokta ışığı
        for (fi, pos) in self.fire_system.light_positions(4).into_iter().enumerate() {
            if (active_pl as usize) >= point_lights_pos_rad.len() {
                break;
            }
            let rel = pos - eye;
            if rel.length_squared() > 54.0 * 54.0 {
                continue;
            }
            let flicker = 1.0
                + 0.11 * (elapsed * 12.7 + fi as f32 * 1.9).sin()
                + 0.06 * (elapsed * 19.3 + fi as f32 * 2.7).cos();
            let slot = active_pl as usize;
            let rad = 14.0;
            point_lights_pos_rad[slot] = [rel.x, rel.y, rel.z, rad];
            point_lights_col_int[slot] = [1.0, 0.48, 0.12, 3.10 * flicker];
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            active_pl += 1;
        }
        // Ateş oklarının (ArrowKind::Fire) sıcak titreşimli nokta ışığı
        for (ai, pos) in self.projectiles.fire_arrow_light_positions().into_iter().enumerate() {
            if (active_pl as usize) >= point_lights_pos_rad.len() {
                break;
            }
            let rel = pos - eye;
            if rel.length_squared() > 48.0 * 48.0 {
                continue;
            }
            let flicker = 1.0
                + 0.09 * (elapsed * 14.3 + ai as f32 * 2.3).sin()
                + 0.05 * (elapsed * 23.1 + ai as f32 * 3.7).cos();
            let slot = active_pl as usize;
            let rad = 11.0;
            point_lights_pos_rad[slot] = [rel.x, rel.y, rel.z, rad];
            point_lights_col_int[slot] = [1.0, 0.56, 0.16, 2.45 * flicker];
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            active_pl += 1;
        }
        // Elde (ana el veya sol/yan el) Meşale / Işık Küresi (CatalogKind::LightOrb) tutulduğunda canlı sıcak nokta ışığı yay
        let is_light_orb = |s: crate::inventory::ItemStack| {
            crate::catalog::CATALOG_ITEMS
                .get(s.item)
                .is_some_and(|e| e.kind == crate::catalog::CatalogKind::LightOrb)
        };
        let main_torch = self.inventory.active_stack().is_some_and(is_light_orb);
        let off_torch = self.inventory.offhand_stack().is_some_and(is_light_orb);
        if (main_torch || off_torch) && !point_lights_pos_rad.is_empty() {
            let (fwd_t, right_t, up_t) = self.player.basis();
            let side = if main_torch { 0.28 } else { -0.28 };
            let rel_pos = right_t * side + fwd_t * 0.48 - up_t * 0.16;
            let flicker = 1.0
                + 0.07 * (elapsed * 11.3).sin()
                + 0.04 * (elapsed * 19.7).cos();
            let slot = (active_pl as usize).min(point_lights_pos_rad.len() - 1);
            let rad = 15.0;
            point_lights_pos_rad[slot] = [rel_pos.x, rel_pos.y, rel_pos.z, rad];
            point_lights_col_int[slot] = [1.0, 0.64, 0.26, 3.30 * flicker];
            point_lights_occ_a[slot] = [rad; 4];
            point_lights_occ_b[slot] = [rad, rad, 0.0, 0.0];
            if (active_pl as usize) < point_lights_pos_rad.len() {
                active_pl += 1;
            }
        }
        let point_light_meta = [
            active_pl as f32,
            brush_half_ext[0],
            brush_half_ext[1],
            brush_half_ext[2],
        ];
        let (chop_params, chop_hit) = match self.tree_chop {
            Some(c) => (
                [
                    c.tree_pos.x,
                    c.tree_pos.y,
                    c.tree_pos.z,
                    (c.progress / crate::mining::TREE_CHOP_TIME_S).clamp(0.0, 1.0),
                ],
                [c.hit_point.x, c.hit_point.y, c.hit_point.z, c.hit_age_s],
            ),
            None => ([0.0; 4], [0.0; 4]),
        };
        let ubo = MeshSceneUniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: inv_vp.to_cols_array_2d(),
            light_vp: [
                light_vps[0].to_cols_array_2d(),
                light_vps[1].to_cols_array_2d(),
            ],
            cam_pos_time: [eye.x, eye.y, eye.z, elapsed],
            sun_dir_intensity: if self.world_map.open
                && self.world_map.layer == crate::world_map::MapLayer::Underground
            {
                [0.22, 0.94, 0.25, 0.90]
            } else {
                [sun_dir.x, sun_dir.y, sun_dir.z, 2.35 * (1.0 - overcast * 0.28)]
            },
            fog_color_density: {
                let feet = self.player.feet_position_f32();
                let b = mirugeng_voxel::terrain_noise::sample_biome_at(feet.x, feet.z, self.seed);
                let mut f = fog_rgb;
                if let Some(ft) = self.palette_editor.fog_tint_override(b) {
                    f = (f * ft).clamp(glam::Vec3::ZERO, glam::Vec3::splat(2.0));
                }
                [f.x, f.y, f.z, adaptive_fog_density]
            },
            screen_hud_params: [
                ext.width as f32,
                ext.height as f32,
                if overlay_open { 1.0 } else if self.hide_all_hud { -0.25 } else if show_hud { 1.0 } else { 0.0 },
                if wireframe { 1.0 } else { 0.0 },
            ],
            shadow_params: [
                39.0,
                310.0,
                if self.shadows_enabled
                    && !wireframe
                    && eye.y <= 14_500.0
                    && cam_depth < 26.0
                    && !(overhead_cover && cam_depth >= 10.0)
                    && !std::env::var("MIRUGENG_PROF")
                        .unwrap_or_default()
                        .split(',')
                        .any(|x| x == "noshadow")
                {
                    self.mirror_bounces.clamp(1, 4) as f32
                } else {
                    -(self.mirror_bounces.clamp(1, 4) as f32)
                },
                1.0 / SHADOW_MAP_RES as f32,
            ],
            planet_seed_params: [
                mirugeng_voxel::active_world_gen_config().planet_radius_m(),
                mirugeng_voxel::active_world_gen_config().planet_equator_z_m(),
                if self.view_mode > 0 {
                    10.0 + self.view_mode as f32
                } else if self.show_weight_heatmap {
                    4.0
                } else if self.show_chunk_borders {
                    3.0
                } else if self.random_face_colors {
                    2.0
                } else if self.debug_lod_colors {
                    1.0
                } else {
                    0.0
                },
                cam_depth,
            ],
            brush_sphere,
            weather_params: self.weather.weather_params(),
            wind_params: self.weather.wind_params(),
            point_light_meta,
            point_lights_pos_rad,
            point_lights_col_int,
            point_lights_occ_a,
            point_lights_occ_b,
            cloud_params: [
                self.cloud_mode as f32,
                self.cloud_min_y,
                self.cloud_max_y,
                self.cloud_coverage * self.weather.atmo.cloud_cov_mult,
            ],
            gi_origin_cell,
            mirror_plane: if self.world_map.open
                && self.world_map.layer == crate::world_map::MapLayer::Underground
            {
                [0.0, -1.0, 0.0, self.world_map.cur_cave_clip_y()]
            } else {
                mirror_plane
            },
            rt_origin_cell,
            foliage_params: [
                0.0,
                FOLIAGE_WRAP_DIFFUSE,
                FOLIAGE_THIN_SSS,
                FOLIAGE_ALBEDO_DESAT,
            ],
            chop_params,
            chop_hit,
            tree_zoom_flash: {
                self.tree_zoom_flash = (self.tree_zoom_flash - dt * 0.85).max(0.0);
                self.flora_stream_flash = (self.flora_stream_flash - dt * 0.85).max(0.0);
                let zoom_f = self.player.zoom_factor();
                let (fwd_now, _, _) = self.player.basis();
                let tree_l0_scale = if zoom_f > 1.15 {
                    (1.0 + (zoom_f - 1.0) * 0.65).clamp(1.0, 2.8)
                } else {
                    1.0
                };
                let tree_l1_scale = if zoom_f > 1.15 {
                    (zoom_f * 1.45).clamp(1.0, 5.2)
                } else {
                    1.0
                };
                let zooming_in = zoom_f > 1.20 && (zoom_f - self.last_tree_zoom_factor) > 0.015;
                let zoom_entered = zoom_f > 1.25 && self.last_tree_zoom_factor <= 1.25;
                let zoomed_pan = zoom_f > 1.25 && fwd_now.dot(self.last_tree_zoom_fwd) < 0.994;
                if zooming_in || zoom_entered || zoomed_pan {
                    self.tree_zoom_flash = 1.0;
                    self.last_tree_zoom_fwd = fwd_now;
                } else if zoom_f <= 1.20 {
                    self.last_tree_zoom_fwd = fwd_now;
                }
                self.last_tree_zoom_factor = zoom_f;
                [
                    if self.world_map.open { -1.0 } else { tree_l1_scale },
                    self.tree_zoom_flash,
                    self.flora_stream_flash,
                    tree_l0_scale,
                ]
            },
            swe_debug_origin_size: match self.swe_grid.as_ref() {
                Some(g) => [
                    g.origin_m().x,
                    g.origin_m().z,
                    g.grid_size_m(),
                    if self.water_debug_heatmap {
                        g.width().min(96) as f32
                    } else {
                        0.0
                    },
                ],
                None if self.water_debug_heatmap => {
                    const FLUID_DBG_SPAN_M: f32 = 12.0;
                    [
                        eye.x - FLUID_DBG_SPAN_M * 0.5,
                        eye.z - FLUID_DBG_SPAN_M * 0.5,
                        FLUID_DBG_SPAN_M,
                        96.0,
                    ]
                }
                None => [0.0; 4],
            },
            ghost_box_meta: {
                static VISUAL_ISOLATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                let visual_isolate = *VISUAL_ISOLATE.get_or_init(|| {
                    std::env::var("MIRUGENG_VISUAL_ISOLATE").ok().as_deref() == Some("1")
                });
                [
                    self.build.ghost_plans.len().min(32) as f32,
                    if self.visual_style == 1 { 1.0 } else { 0.0 },
                    if visual_isolate { 1.0 } else { 0.0 },
                    self.weather.desert_t,
                ]
            },
            ghost_box_centers: {
                let mut arr = [[0.0f32; 4]; 32];
                for (i, p) in self.build.ghost_plans.iter().take(32).enumerate() {
                    let c = ((p.bmin + p.bmax) * 0.5 - eye_f64).as_vec3();
                    arr[i] = [c.x, c.y, c.z, p.error_flash_t];
                }
                arr
            },
            ghost_box_halfs: {
                let mut arr = [[0.0f32; 4]; 32];
                for (i, p) in self.build.ghost_plans.iter().take(32).enumerate() {
                    let h = ((p.bmax - p.bmin) * 0.5).as_vec3();
                    arr[i] = [h.x.max(0.03125), h.y.max(0.03125), h.z.max(0.03125), 0.0];
                }
                arr
            },
            biome_sky_hor: [
                self.weather.atmo.sky_hor_sun[0],
                self.weather.atmo.sky_hor_sun[1],
                self.weather.atmo.sky_hor_sun[2],
                self.weather.atmo.sky_override,
            ],
            biome_sky_zen: [
                self.weather.atmo.sky_zen_sun[0],
                self.weather.atmo.sky_zen_sun[1],
                self.weather.atmo.sky_zen_sun[2],
                self.weather.atmo.cloud_ext_mult,
            ],
            biome_sky_anti: [
                self.weather.atmo.sky_zen_anti[0],
                self.weather.atmo.sky_zen_anti[1],
                self.weather.atmo.sky_zen_anti[2],
                self.weather.atmo.cloud_shadow_weight,
            ],
            biome_sun_amb: [
                self.weather.atmo.sun_tint[0],
                self.weather.atmo.sun_tint[1],
                self.weather.atmo.sun_tint[2],
                self.weather.atmo.sun_tint_weight,
            ],
            biome_light_fog: [
                self.weather.atmo.sun_int_mult,
                self.weather.atmo.ambient_mult,
                self.weather.atmo.fog_cap,
                self.weather.atmo.vol_fog_mult,
            ],
            biome_fog_col: [
                self.weather.atmo.fog_far_col[0],
                self.weather.atmo.fog_far_col[1],
                self.weather.atmo.fog_far_col[2],
                self.weather.atmo.fog_far_weight,
            ],
            biome_cloud_col: [
                self.weather.atmo.cloud_shadow_col[0],
                self.weather.atmo.cloud_shadow_col[1],
                self.weather.atmo.cloud_shadow_col[2],
                self.weather.atmo.water_spec_mult,
            ],
            biome_water_shallow: [
                self.weather.atmo.water_shallow[0],
                self.weather.atmo.water_shallow[1],
                self.weather.atmo.water_shallow[2],
                self.weather.atmo.water_override,
            ],
            biome_water_mid: [
                self.weather.atmo.water_mid[0],
                self.weather.atmo.water_mid[1],
                self.weather.atmo.water_mid[2],
                self.weather.atmo.water_shallow_far,
            ],
            biome_water_deep: [
                self.weather.atmo.water_deep[0],
                self.weather.atmo.water_deep[1],
                self.weather.atmo.water_deep[2],
                {
                    let seed_k = (self.seed % 4096) as f32;
                    let inc_t = self.vitals.incursion_progress(self.sun_angle).clamp(0.0, 0.9995);
                    seed_k + inc_t
                },
            ],
        };
        let t_upd_scene = Instant::now();
        state.pipeline.update_scene(&state.ctx, &ubo);
        let update_scene_ms = t_upd_scene.elapsed().as_secs_f32() * 1000.0;
        if self.water_debug_heatmap {
            if let Some(g) = self.swe_grid.as_ref() {
                let flat = g.sample_debug_speed_96x96();
                state.pipeline.update_swe_debug_heatmap(&state.ctx, &flat);
            } else {
                const FLUID_DBG_SPAN_M: f32 = 12.0;
                let flat = self.world.sample_water_debug_heatmap_96x96(
                    eye.x - FLUID_DBG_SPAN_M * 0.5,
                    eye.z - FLUID_DBG_SPAN_M * 0.5,
                    FLUID_DBG_SPAN_M,
                );
                state.pipeline.update_swe_debug_heatmap(&state.ctx, &flat);
            }
        }
        state
            .pipeline
            .set_ambient_weather({
                // Soğuk Kuzey ormanı (Taiga/Tundra) kırağı zerreleri + yüksek sırt (y > 126 m) kar tozu.
                // Yağmur/kar yağarken ortam zerreleri sönümlenir; hava açıkken seyrek kalır.
                use mirugeng_voxel::biome_gen::BiomeId;
                let cold = matches!(
                    self.weather.active_biome,
                    BiomeId::Taiga | BiomeId::Tundra
                );
                let alpine = ((eye.y - 120.0) / 8.0).clamp(0.0, 1.0);
                let precip = self.weather.rain_intensity.max(self.weather.snow_intensity);
                let ug_fade = if cam_depth > 1.5 {
                    (1.0 - (cam_depth - 1.5) / 2.0).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let dens = (if cold { 0.42f32 } else { 0.34f32 }).max(0.38 * alpine)
                    * (1.0 - precip).clamp(0.0, 1.0)
                    * ug_fade;
                let twig_ratio = 0.30 * (1.0 - alpine);
                if dens > 0.001 {
                    [dens, twig_ratio, 0.0, 1.0]
                } else {
                    let mut ap = self.weather.ambient_params();
                    ap[0] *= ug_fade;
                    ap
                }
            });
            let atmo_g = &self.weather.atmo;
            state.pipeline.set_biome_grade(
                [
                    atmo_g.grade_shadow[0],
                    atmo_g.grade_shadow[1],
                    atmo_g.grade_shadow[2],
                    atmo_g.grade_saturation,
                ],
                [
                    atmo_g.grade_highlight[0],
                    atmo_g.grade_highlight[1],
                    atmo_g.grade_highlight[2],
                    atmo_g.grade_strength,
                ],
            );

        let prof = std::env::var("MIRUGENG_PROF").unwrap_or_default();
        let prof_has = |k: &str| prof.split(',').any(|x| x == k);
        let eff_shadows = shadows_enabled
            && !(self.world_map.open
                && self.world_map.layer == crate::world_map::MapLayer::Underground)
            && cam_depth < 26.0
            && !(overhead_cover && cam_depth >= 10.0)
            && !prof_has("noshadow");
        let map_surface_layer = self.world_map.open
            && self.world_map.layer == crate::world_map::MapLayer::Surface;
        let map_sky_layer = self.world_map.open
            && self.world_map.layer == crate::world_map::MapLayer::Sky;
        let map_underground_layer = self.world_map.open
            && self.world_map.layer == crate::world_map::MapLayer::Underground;
        if !map_underground_layer && !self.world_map.uploaded_cave_keys.is_empty() {
            let old_keys = std::mem::take(&mut self.world_map.uploaded_cave_keys);
            state.pipeline.evict_chunks(&state.ctx, &old_keys);
        }
        let eff_clouds = if self.world_map.open { 0 } else { cloud_mode };
        self.player.camera_feel_enabled = self.camera_feel_enabled;
        self.player.suppressing_shake = self.pressed_keys.contains(&KeyCode::KeyZ)
            || self.tool_mode == crate::build_mode::ToolMode::Build;
        let target_focus = aim_focus_m;
        let focus_alpha = 1.0 - (-dt * 6.0).exp();
        let max_focus_step = 45.0 * dt;
        let focus_delta = ((target_focus - self.dof_focus_dist) * focus_alpha).clamp(-max_focus_step, max_focus_step);
        self.dof_focus_dist = (self.dof_focus_dist + focus_delta).clamp(0.6, 120.0);
        static VISUAL_ISOLATE_PP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let visual_isolate_pp = *VISUAL_ISOLATE_PP.get_or_init(|| {
            std::env::var("MIRUGENG_VISUAL_ISOLATE").ok().as_deref() == Some("1")
        });
        let dof_strength = if visual_isolate_pp {
            0.0
        } else if map_sky_layer || map_surface_layer {
            0.85
        } else {
            match self.dof_mode {
                1 => 0.12,
                2 => 0.56,
                _ => 0.0,
            }
        };
        let eff_dof_focus_dist = if map_sky_layer {
            ((eye.y - 220.0).max(40.0) / 0.717).clamp(55.0, 5000.0)
        } else {
            self.dof_focus_dist
        };
        {
            use std::sync::atomic::{AtomicU8, Ordering};
            static LAST_DOF_MODE: AtomicU8 = AtomicU8::new(u8::MAX);
            static DOF_DEBUG_LOG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *DOF_DEBUG_LOG.get_or_init(|| std::env::var_os("MIRUGENG_DOF_DEBUG").is_some())
                && LAST_DOF_MODE.swap(self.dof_mode, Ordering::Relaxed) != self.dof_mode
            {
                eprintln!(
                    "[DOF] mode={} strength={:.2} focus={:.2}m",
                    self.dof_mode, dof_strength, self.dof_focus_dist
                );
            }
        }
        let feet_cfg = self.player.feet_position_f32();
        let deep_enclosed_cave = is_deep_enclosed_cave(
            sample_landscape_height_m(feet_cfg.x, feet_cfg.z, self.seed) - feet_cfg.y,
            overhead_cover,
        );
        state.pipeline.set_debug_config(mirugeng_render::RenderDebugConfig {
            cloud_min_y: self.cloud_min_y,
            cloud_max_y: self.cloud_max_y,
            cloud_coverage: self.cloud_coverage * self.weather.atmo.cloud_cov_mult,
            hiz_cull_enabled: self.hiz_cull_enabled,
            cirrus_enabled: self.cirrus_enabled && !self.world_map.open,
            trees_enabled: self.trees_enabled && !prof_has("notrees") && !deep_enclosed_cave,
            plants_enabled: self.plants_enabled && !prof_has("noplants") && !deep_enclosed_cave,
            props_enabled: self.props_enabled && !prof_has("noprops") && !deep_enclosed_cave,
            creatures_enabled: self.creatures_enabled && !prof_has("nocreatures") && !self.world_map.open,
            water_enabled: self.water_enabled && !prof_has("nowater"),
            suppress_weather_particles: overhead_cover || cam_depth > 2.2 || cam_depth < -0.5 || self.world_map.open,
            deep_enclosed_cave: deep_enclosed_cave || map_underground_layer,
            fsr_mode: if prof_has("fsr1") { 1 } else if prof_has("fsr2") { 2 } else if prof_has("fsr3") { 3 } else { self.fsr_mode },
            bloom_enabled: !visual_isolate_pp && self.bloom_enabled && !prof_has("nobloom"),
            god_rays_enabled: self.god_rays_enabled && !prof_has("nogod"),
            auto_exposure_enabled: self.auto_exposure_enabled && !map_underground_layer,
            mirror_bounces: self.mirror_bounces,
            path_tracing: self.path_tracing,
            soft_voxels: self.foliage_soft,
            dof_strength,
            dof_focus_dist: eff_dof_focus_dist,
            visual_style: self.visual_style,
            hide_sky_islands: map_surface_layer,
            sky_map_ground_blur: map_sky_layer,
            sky_map_pitch_rad: self.world_map.cur_pitch_rad(),
            cave_map_only: map_underground_layer,
            cave_clip_y: if map_underground_layer {
                self.world_map.cur_cave_clip_y()
            } else {
                1e6
            },
            map_tilt_shift: map_surface_layer || map_sky_layer,
        });
        let center_overlay_open = self.menu_open
            || self.worlds_panel_open
            || self.inventory.open
            || self.world_map.open
            || self.palette_editor.open
            || self.open_station.is_open()
            || self.mode_wheel.open;
        let _ = state.pipeline.ensure_extent(&state.ctx);
        {
            let feet = self.player.feet_position_f32();
            let player_biome = mirugeng_voxel::terrain_noise::sample_biome_at(
                feet.x,
                feet.z,
                self.seed,
            );
            let gpu_pal = self.palette_editor.build_gpu_palette(player_biome);
            state.pipeline.upload_mat_palette(state.ctx.current_frame, &gpu_pal);
        }
        let effective_covered = if !self.pending_gpu_chunk_uploads.is_empty()
            || !self.pending_lod0_remesh.is_empty()
        {
            let mut set = (*self.covered_parents).clone();
            for &key in self.pending_gpu_chunk_uploads.keys() {
                let (mut lod, mut cx, mut cy, mut cz) = key;
                if cx <= -900_000 {
                    continue;
                }
                while lod + 1 < mirugeng_voxel::LOD_COUNT as u8 {
                    lod += 1;
                    cx = cx.div_euclid(2);
                    cy = cy.div_euclid(2);
                    cz = cz.div_euclid(2);
                    let anc = (lod, cx, cy, cz);
                    if state.pipeline.has_ready_chunk(anc) {
                        set.remove(&anc);
                        break;
                    }
                }
            }
            for &(mut cx, mut cy, mut cz) in &self.pending_lod0_remesh {
                let mut lod = 0u8;
                while lod + 1 < mirugeng_voxel::LOD_COUNT as u8 {
                    lod += 1;
                    cx = cx.div_euclid(2);
                    cy = cy.div_euclid(2);
                    cz = cz.div_euclid(2);
                    let anc = (lod, cx, cy, cz);
                    if state.pipeline.has_ready_chunk(anc) {
                        set.remove(&anc);
                        break;
                    }
                }
            }
            Some(set)
        } else {
            None
        };
        let covered_ref = effective_covered
            .as_ref()
            .unwrap_or(&self.covered_parents);
        let t_rec = Instant::now();
        self.last_stats = state.pipeline.record_and_blit(
            &state.ctx,
            cmd,
            image_index,
            eye_f64,
            cull_cam,
            cull_vp,
            light_vps,
            covered_ref,
            wireframe,
            eff_shadows,
            eff_clouds,
            center_overlay_open,
            self.frozen_cull_vp.is_some(),
        );
        let record_ms = t_rec.elapsed().as_secs_f32() * 1000.0;

        let t_end = Instant::now();
        if let Err(e) = state
            .ctx
            .end_frame(image_index, cmd, size.width, size.height)
        {
            eprintln!("[Mirugeng] end_frame hatasi: {e}");
            event_loop.exit();
            return;
        }
        let end_frame_ms = t_end.elapsed().as_secs_f32() * 1000.0;

        self.total_frames += 1;
        self.fps_frames += 1;
        let fps_elapsed = self.fps_timer.elapsed().as_secs_f32();
        if fps_elapsed >= 0.35 {
            self.current_fps = self.fps_frames as f32 / fps_elapsed;
            self.current_frame_ms = (fps_elapsed / self.fps_frames as f32) * 1000.0;
            self.fps_frames = 0;
            self.fps_timer = Instant::now();
        }

        self.swe_perf_log_accum += dt;
        if self.swe_perf_log_accum >= 1.0 && self.swe_grid.is_some() {
            self.swe_perf_log_accum = 0.0;
            let s = &self.last_stats;
            eprintln!(
                "[SWE-PERF] fps={:.0} frame_ms={:.2} swe_step_ms={:.3} swe_mesh_ms={:.3} water_tris={} foam_cubes={} substeps={} gpu_ms_water={:.2} gpu_ms_flora={:.2} gpu_ms_world={:.2}",
                self.current_fps,
                self.current_frame_ms,
                self.swe_last_step_ms,
                self.swe_last_mesh_ms,
                self.swe_last_water_tris,
                self.swe_last_foam_cubes,
                self.swe_last_substeps,
                s.gpu_ms_water,
                s.gpu_ms_flora,
                s.gpu_ms_terrain,
            );
        }

        let frame_cpu_ms = now.elapsed().as_secs_f32() * 1000.0;
        {
            use std::cell::RefCell;
            use std::io::Write;
            thread_local! {
                static PERF_LOG: RefCell<Option<(std::fs::File, Instant, f32)>> =
                    const { RefCell::new(None) };
            }
            PERF_LOG.with(|cell| {
                let mut guard = cell.borrow_mut();
                if guard.is_none() {
                    let path = std::env::var("MIRUGENG_PERF_LOG")
                        .unwrap_or_else(|_| "/tmp/mirugeng_perf.log".to_string());
                    if let Ok(mut f) = std::fs::File::create(&path) {
                        let _ = writeln!(f, "# Mirugeng Perf Log (res={}x{})", size.width, size.height);
                        *guard = Some((f, Instant::now(), 0.0));
                    }
                }
                if let Some((f, last_t, max_ms)) = guard.as_mut() {
                    if frame_cpu_ms > *max_ms {
                        *max_ms = frame_cpu_ms;
                    }
                    let s = &self.last_stats;
                    if frame_cpu_ms > 22.0 {
                        let _ = writeln!(
                            f,
                            "[SPIKE] frame={frame_cpu_ms:.1}ms beg={begin_frame_ms:.1} hud={hud_ms:.1} stream={stream_ms:.1} async={async_poll_ms:.1} coarse={coarse_remesh_ms:.1} flora_s={flora_stream_ms:.1} gi={gi_sync_ms:.1} upd={update_scene_ms:.1} rec={record_ms:.1} end={end_frame_ms:.1} chunks={} tris={}K",
                            s.rendered_chunks,
                            s.rendered_triangles / 1000,
                        );
                    }
                    if last_t.elapsed().as_secs_f32() >= 1.0 {
                        let _ = writeln!(
                            f,
                            "[PERF-1S] res={}x{} fps={:.1} frame={:.2}ms max_cpu={:.2}ms cpu={:.2} beg={:.2} hud={:.2} stream={:.2} flora_s={:.2} gi={:.2} upd={:.2} rec={:.2} end={:.2} gpu_ter={:.2} gpu_fl={:.2} gpu_wat={:.2} chunks={} tris={}K",
                            size.width,
                            size.height,
                            self.current_fps,
                            self.current_frame_ms,
                            *max_ms,
                            frame_cpu_ms,
                            begin_frame_ms,
                            hud_ms,
                            stream_ms,
                            flora_stream_ms,
                            gi_sync_ms,
                            update_scene_ms,
                            record_ms,
                            end_frame_ms,
                            s.gpu_ms_terrain,
                            s.gpu_ms_flora,
                            s.gpu_ms_water,
                            s.rendered_chunks,
                            s.rendered_triangles / 1000,
                        );
                        let _ = f.flush();
                        *last_t = Instant::now();
                        *max_ms = 0.0;
                    }
                }
            });
        }
        if frame_cpu_ms > 16.0 && std::env::var_os("MIRUGENG_STATS_LOG").is_some() {
            println!(
                "[SPIKE] frame_ms={:.2} begin_frame_ms={:.2} flush_ret_ms={:.2} stream_ms={:.2} async_poll_ms={:.2} coarse_remesh_ms={:.2} flora_stream_ms={:.2} gi_sync_ms={:.2} upd_scene_ms={:.2} record_ms={:.2} end_frame_ms={:.2} upload_count={} evict_count={}",
                frame_cpu_ms,
                begin_frame_ms,
                flush_retired_ms,
                stream_ms,
                async_poll_ms,
                coarse_remesh_ms,
                flora_stream_ms,
                gi_sync_ms,
                update_scene_ms,
                record_ms,
                end_frame_ms,
                stream_uploads,
                stream_evicts,
            );
        }

        if self.total_frames % 60 == 0 && std::env::var_os("MIRUGENG_STATS_LOG").is_some() {
            let s = &self.last_stats;
            println!(
                "[STATS] frame={} fps={:.1} frame_ms={:.2} gpu_total={:.2} shadow={:.2} cull={:.2} gi={:.2} planar={:.2} envcube={:.2} solid={:.2} flora={:.2} sky={:.2} water={:.2} fog={:.2} post={:.2} hud={:.2} draws={} hiz_cull={} tris={}",
                self.total_frames,
                self.current_fps,
                self.current_frame_ms,
                s.gpu_ms_total,
                s.gpu_ms_shadow,
                s.gpu_ms_cull,
                s.gpu_ms_gi,
                s.gpu_ms_planar,
                s.gpu_ms_envcube,
                s.gpu_ms_terrain,
                s.gpu_ms_flora,
                s.gpu_ms_clouds,
                s.gpu_ms_water,
                s.gpu_ms_fog,
                s.gpu_ms_post,
                s.gpu_ms_hud,
                s.gpu_visible_draws,
                s.hiz_culled_draws,
                s.rendered_triangles,
            );
        }

        if let Some(ref out_path) = self.screenshot_path {
            let shot_frame = std::env::var("MIRUGENG_SCREENSHOT_FRAME")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(50);
            if self.total_frames == shot_frame {
                if let Some(state) = self.render.as_ref() {
                    match state.pipeline.readback_rgba(&state.ctx) {
                        Ok((w, h, rgba)) => {
                            if let Err(e) = atmosphere_ubo::save_rgba_as_ppm(out_path, w, h, &rgba) {
                                eprintln!("[Mirugeng] Ekran goruntusu hatasi: {e}");
                            } else {
                                println!(
                                    "[Mirugeng] Ekran goruntusu kaydedildi: {out_path} ({w}x{h}, {:.0} FPS)",
                                    self.current_fps
                                );
                            }
                        }
                        Err(e) => eprintln!("[Mirugeng] Readback hatasi: {e}"),
                    }
                }
                if self.max_frames.is_none() {
                    event_loop.exit();
                    return;
                }
            }
        }

        if self.fps_limit > 0 {
            let target = std::time::Duration::from_secs_f64(1.0 / self.fps_limit as f64);
            while now.elapsed() < target {
                let rem = target.saturating_sub(now.elapsed());
                if rem.as_micros() > 1500 {
                    std::thread::sleep(rem - std::time::Duration::from_micros(1200));
                } else {
                    std::hint::spin_loop();
                }
            }
        }

        if let Some(limit) = self.max_frames {
            if self.total_frames >= limit {
                event_loop.exit();
                return;
            }
        }

        if self.fps_cap > 0 && self.max_frames.is_none() {
            let target = Duration::from_secs_f64(1.0 / self.fps_cap as f64);
            let spent = now.elapsed();
            if spent < target {
                thread::sleep(target - spent);
            }
        }
    }
}



#[cfg(test)]
mod tests {
    use super::{is_deep_enclosed_cave, SUN_RAD_PER_SEC};

    #[test]
    fn test_sun_rad_per_sec_is_48_minute_day() {
        let day_secs = std::f32::consts::TAU / SUN_RAD_PER_SEC;
        assert!(
            (day_secs - 2880.0).abs() < 1e-2,
            "expected 2880.0s (48m) game day, got {day_secs}"
        );
    }

    #[test]
    fn test_is_deep_enclosed_cave_thresholds() {
        assert!(is_deep_enclosed_cave(45.0, false));
        assert!(is_deep_enclosed_cave(10.0, true));
        assert!(!is_deep_enclosed_cave(10.0, false));
        assert!(!is_deep_enclosed_cave(0.0, true));
    }
}
