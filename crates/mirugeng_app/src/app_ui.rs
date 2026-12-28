//! Menü ve Debug HUD durum güncellemeleri.

use winit::event_loop::ActiveEventLoop;

use crate::ui_menu::{
    draw_debug_hud, draw_mode_wheel, draw_pause_menu, BuildPanelView, HudViewState,
    MenuViewState,
    MENU_TAB_MAX_ID, MENU_TAB_OYUN,
};
use crate::MirugengApp;

impl MirugengApp {
    pub(crate) fn refresh_menu(&mut self) {
        self.sys_mon.poll();
        let phase = self.sun_phase_label();
        let view_mode_label = if self.random_face_colors {
            "BLOK RENK (C)"
        } else if self.debug_lod_colors {
            "LOD RENK (V)"
        } else {
            "NORMAL"
        };
        let view = MenuViewState {
            tab: self.menu_tab,
            debug_menu_enabled: self.debug_menu_enabled,
            debug_subtab: self.debug_subtab,
            lod_quality: self.lod_quality,
            render_chunks: self.render_chunks,
            lod_radii: self.streamer.lod_radii(),
            fog_density_mult: self.fog_density_mult,
            forest_mist_mult: self.forest_mist_mult,
            chunk_drain_per_frame: self.chunk_drain_per_frame,
            forward_shift_ratio: self.forward_shift_ratio,
            weather_label: self.weather.mode.label(),
            wireframe: self.wireframe,
            cloud_mode: self.cloud_mode,
            gi_quality: self.gi_quality,
            cloud_min_y: self.cloud_min_y,
            cloud_max_y: self.cloud_max_y,
            cloud_coverage: self.cloud_coverage,
            shadows_enabled: self.shadows_enabled,
            hiz_cull_enabled: self.hiz_cull_enabled,
            cirrus_enabled: self.cirrus_enabled,
            water_enabled: self.water_enabled,
            greedy_meshing_enabled: mirugeng_voxel::greedy_mesher::greedy_meshing_enabled(),
            view_mode_label,
            show_chunk_borders: self.show_chunk_borders,
            fsr_mode: self.fsr_mode,
            mirror_bounces: self.mirror_bounces,
            god_rays_enabled: self.god_rays_enabled,
            bloom_enabled: self.bloom_enabled,
            auto_exposure_enabled: self.auto_exposure_enabled,
            dof_mode: self.dof_mode,
            camera_feel_enabled: self.camera_feel_enabled,
            visual_style: self.visual_style,
            path_tracing: self.path_tracing,
            auto_sun: self.auto_sun,
            sun_phase: phase,
            fly_mode: self.player.fly_mode,
            windowed_mode: self.windowed_mode,
            window_res_label: crate::WINDOW_RESOLUTIONS
                [self.window_res_idx.min(crate::WINDOW_RESOLUTIONS.len() - 1)]
                .2,
            fps_limit: self.fps_limit,
            save_file_exists: if self.active_world_deleted {
                false
            } else {
                self.active_save_path
                    .as_deref()
                    .map(|p| p.exists())
                    .unwrap_or_else(|| crate::save_system::save_path().exists())
            },
            creative_mode: self.game_mode == crate::chat::GameMode::Creative,
            world_seed: self.seed,
            build_shape: self.build.shape,
            build_axis: self.build.axis_mode,
            build_size_idx: self.build.size_idx,
            weight_heatmap: self.show_weight_heatmap,
            carve_sphere: self.carve_sphere_mode,
            master_volume: self.audio.master_volume,
            sfx_volume: self.audio.sfx_volume,
            ambience_volume: self.audio.ambience_volume,
            hovered_idx: self.hovered_menu_idx,
            fps: self.current_fps,
            cpu_pct: self.sys_mon.cpu_pct,
            gpu_pct: self.sys_mon.gpu_pct,
            ram_mb: self.sys_mon.ram_mb,
            vram_mb: self.sys_mon.hw_vram_mb.unwrap_or(self.last_stats.vram_total_mb),
        };
        draw_pause_menu(&mut self.hud_canvas, &view);
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
        self.menu_dirty = false;
    }

    pub(crate) fn activate_menu_item(
        &mut self,
        idx: usize,
        delta: i32,
        event_loop: &ActiveEventLoop,
    ) {
        self.audio.play(crate::audio::SoundId::UiClick);
        if (MENU_TAB_OYUN..=MENU_TAB_MAX_ID).contains(&idx) {
            let next_tab = (idx - MENU_TAB_OYUN) as u8;
            if next_tab == 4 && !self.debug_menu_enabled {
                return;
            }
            self.menu_tab = next_tab;
            self.menu_dirty = true;
            return;
        }
        let step = if delta >= 0 { 1 } else { -1 };
        match self.menu_tab {
            1 => match idx {
                0 => {
                    self.windowed_mode = !self.windowed_mode;
                    self.apply_window_mode();
                }
                1 => {
                    let len = crate::WINDOW_RESOLUTIONS.len() as i32;
                    self.window_res_idx =
                        (self.window_res_idx as i32 + step).rem_euclid(len) as usize;
                    self.windowed_mode = true;
                    self.apply_window_mode();
                }
                2 => {
                    self.lod_quality = (self.lod_quality as i32 + step).rem_euclid(4) as u8;
                    self.render_chunks = 256;
                    self.streamer.set_lod_quality(self.lod_quality);
                }
                3 => {
                    self.fsr_mode = (self.fsr_mode as i32 + step).rem_euclid(4) as u8;
                }
                4 => self.shadows_enabled = !self.shadows_enabled,
                5 => {
                    self.gi_quality = (self.gi_quality as i32 + step).rem_euclid(4) as u8;
                    self.gi_dirty = true;
                }
                6 => {
                    let order = [0u32, 1, 2];
                    let pos = order.iter().position(|&m| m == self.cloud_mode).unwrap_or(2) as i32;
                    self.cloud_mode = order[(pos + step).rem_euclid(order.len() as i32) as usize];
                }
                7 => {
                    self.fps_limit = if self.fps_limit == 60 { 0 } else { 60 };
                }
                8 => {
                    self.dof_mode = (self.dof_mode as i32 + step).rem_euclid(3) as u8;
                }
                9 => {
                    self.camera_feel_enabled = !self.camera_feel_enabled;
                }
                10 => {
                    self.visual_style = (self.visual_style + 1) % 2;
                }
                11 => {
                    self.lod_quality = 2;
                    self.render_chunks = 256;
                    self.streamer.set_lod_quality(2);
                    self.fsr_mode = 0;
                    self.shadows_enabled = true;
                    self.gi_quality = 2;
                    self.gi_dirty = true;
                    self.cloud_mode = 2;
                    self.fps_limit = 0;
                    self.dof_mode = 1;
                    self.camera_feel_enabled = true;
                    self.visual_style = 0;
                }
                _ => {}
            },
            2 => match idx {
                0 => self.audio.adjust_master(delta as f32 * 0.05),
                1 => {
                    self.audio.adjust_sfx(delta as f32 * 0.05);
                    self.audio.play(crate::audio::SoundId::HitWood);
                }
                2 => self.audio.adjust_ambience(delta as f32 * 0.05),
                3 => {
                    if self.audio.master_volume <= 0.001 {
                        self.audio.adjust_master(0.80);
                    } else {
                        self.audio.adjust_master(-1.0);
                    }
                }
                4 => self.audio.reset_volumes(),
                5 => {
                    self.menu_open = false;
                    self.set_cursor_lock(true);
                }
                _ => {}
            },
            3 => match idx {
                0 => {
                    self.save_game_now(true);
                }
                1 => {
                    if self.load_game_from_disk() {
                        self.menu_open = false;
                        self.set_cursor_lock(true);
                    }
                }
                2 => {
                    self.open_worlds_panel();
                    return;
                }
                3 => {
                    self.regenerate_random_island();
                    self.menu_open = false;
                    self.set_cursor_lock(true);
                }
                4 => {
                    if self.game_mode == crate::chat::GameMode::Creative {
                        self.player.fly_mode = !self.player.fly_mode;
                    } else {
                        self.player.fly_mode = false;
                        self.toasts.push(
                            "UCUS SADECE CREATIVE MODDA",
                            mirugeng_render::hud::HUD_RED,
                        );
                    }
                }
                5 => {
                    self.menu_open = false;
                    self.set_cursor_lock(true);
                }
                _ => {}
            },
            4 => {
                if idx == 0 {
                    let count = crate::ui_menu::DEBUG_SUBTAB_COUNT as i32;
                    self.debug_subtab = (self.debug_subtab as i32 + step).rem_euclid(count) as u8;
                    self.menu_dirty = true;
                    return;
                }
                let r = idx - 1;
                match self.debug_subtab % crate::ui_menu::DEBUG_SUBTAB_COUNT {
                    0 => match r {
                        0 => self.water_enabled = !self.water_enabled,
                        1 => {
                            let next = !mirugeng_voxel::greedy_mesher::greedy_meshing_enabled();
                            mirugeng_voxel::greedy_mesher::set_greedy_meshing_enabled(next);
                        }
                        2 => self.hiz_cull_enabled = !self.hiz_cull_enabled,
                        3 => self.show_weight_heatmap = !self.show_weight_heatmap,
                        4 => {
                            if self.random_face_colors {
                                self.random_face_colors = false;
                                self.debug_lod_colors = false;
                            } else if self.debug_lod_colors {
                                self.debug_lod_colors = false;
                                self.random_face_colors = true;
                            } else {
                                self.debug_lod_colors = true;
                            }
                        }
                        5 => self.show_chunk_borders = !self.show_chunk_borders,
                        6 => self.god_rays_enabled = !self.god_rays_enabled,
                        7 => self.bloom_enabled = !self.bloom_enabled,
                        8 => self.auto_exposure_enabled = !self.auto_exposure_enabled,
                        9 => self.toggle_path_tracing(),
                        10 => self.wireframe = !self.wireframe,
                        _ => {}
                    },
                    1 => match r {
                        0 => {
                            let step_c = delta * 16;
                            let next = (self.render_chunks as i32 + step_c).clamp(
                                crate::ui_menu::CHUNK_DIST_MIN as i32,
                                crate::ui_menu::CHUNK_DIST_MAX as i32,
                            ) as u16;
                            self.set_render_chunks_live(next, false);
                        }
                        1..=8 => {
                            let lod = r - 1;
                            let cur = self.streamer.lod_radii()[lod];
                            self.streamer.set_lod_radius(lod, cur + delta);
                        }
                        9 => {
                            const STEPS: [usize; 6] = [4, 8, 16, 24, 32, 48];
                            let pos = STEPS
                                .iter()
                                .position(|&s| s == self.chunk_drain_per_frame)
                                .unwrap_or(2) as i32;
                            let next = (pos + delta).clamp(0, (STEPS.len() - 1) as i32) as usize;
                            self.chunk_drain_per_frame = STEPS[next];
                        }
                        10 => {
                            const SHIFTS: [f32; 4] = [0.0, 0.20, 0.35, 0.50];
                            let pos = SHIFTS
                                .iter()
                                .position(|&s| (s - self.forward_shift_ratio).abs() < 0.05)
                                .unwrap_or(0) as i32;
                            let next = (pos + delta).clamp(0, (SHIFTS.len() - 1) as i32) as usize;
                            self.forward_shift_ratio = SHIFTS[next];
                            self.streamer.set_forward_shift_ratio(self.forward_shift_ratio);
                        }
                        _ => {}
                    },
                    2 => match r {
                        0 => {
                            self.cloud_min_y = (self.cloud_min_y + step as f32 * 25.0)
                                .clamp(200.0, self.cloud_max_y - 60.0);
                        }
                        1 => {
                            self.cloud_max_y = (self.cloud_max_y + step as f32 * 30.0)
                                .clamp(self.cloud_min_y + 60.0, 1100.0);
                        }
                        2 => {
                            self.cloud_coverage =
                                (self.cloud_coverage + step as f32 * 0.05).clamp(0.10, 0.95);
                        }
                        3 => self.cirrus_enabled = !self.cirrus_enabled,
                        4 => {
                            let _ = self.weather.cycle_mode();
                        }
                        5 => {
                            self.fog_density_mult =
                                (self.fog_density_mult + delta as f32 * 0.25).clamp(0.0, 4.0);
                        }
                        6 => {
                            self.forest_mist_mult =
                                (self.forest_mist_mult + delta as f32 * 0.25).clamp(0.0, 3.0);
                        }
                        7 => {
                            self.mirror_bounces =
                                (self.mirror_bounces as i32 - 1 + step).rem_euclid(4) as u32 + 1;
                        }
                        _ => {}
                    },
                    _ => match r {
                        0 => {
                            if self.build.shape.next() != self.build.shape {
                                self.build.shape = self.build.shape.next();
                            }
                        }
                        1 => self.build.axis_mode = self.build.axis_mode.step(step),
                        2..=4 => {
                            let axis = r - 2;
                            let max_i = (crate::CARVE_BOX_SIZES_M.len() - 1) as i32;
                            self.build.size_idx[axis] =
                                (self.build.size_idx[axis] as i32 + step).clamp(0, max_i) as usize;
                        }
                        5 => self.build.adjust_size(step, false, false, false),
                        6 => self.perform_build_undo(),
                        7 => self.perform_build_redo(),
                        8 => {
                            self.build.drag_start = None;
                            self.build.drag_start_normal = None;
                            self.build.drag_extra_y = 0;
                            self.build.locked_preview = None;
                        }
                        9 => self.carve_sphere_mode = !self.carve_sphere_mode,
                        _ => {}
                    },
                }
            }
            _ => match idx {
                0 => {
                    self.menu_open = false;
                    self.set_cursor_lock(true);
                }
                1 => {
                    let next = if self.game_mode == crate::chat::GameMode::Creative {
                        crate::chat::GameMode::Survival
                    } else {
                        crate::chat::GameMode::Creative
                    };
                    self.set_game_mode(next);
                    self.toasts.push(
                        format!("MOD: {}", next.label()),
                        mirugeng_render::hud::HUD_CYAN,
                    );
                }
                2 => self.auto_sun = !self.auto_sun,
                3 => {
                    let sy = self.sun_direction().y;
                    self.sun_angle = if sy > 0.45 {
                        0.26
                    } else if sy > 0.05 {
                        -1.25
                    } else {
                        1.15
                    };
                }
                4 => {
                    self.debug_menu_enabled = !self.debug_menu_enabled;
                    if !self.debug_menu_enabled && self.menu_tab == 4 {
                        self.menu_tab = 0;
                    }
                    self.toasts.push(
                        if self.debug_menu_enabled {
                            "DETAYLI DEBUG MENUSU ACILDI"
                        } else {
                            "DETAYLI DEBUG MENUSU KAPATILDI"
                        },
                        mirugeng_render::hud::HUD_GOLD,
                    );
                }
                5 => {
                    self.persist_settings(true);
                    self.menu_dirty = true;
                    return;
                }
                6 => {
                    self.persist_settings(false);
                    event_loop.exit();
                }
                _ => {}
            },
        }
        self.persist_settings(false);
        self.menu_dirty = true;
    }

    pub(crate) fn set_render_chunks_live(&mut self, chunks: u16, persist: bool) {
        let clamped = chunks.clamp(
            crate::ui_menu::CHUNK_DIST_MIN,
            crate::ui_menu::CHUNK_DIST_MAX,
        );
        if self.render_chunks != clamped {
            self.render_chunks = clamped;
            if clamped < crate::ui_menu::CHUNK_DIST_MAX {
                self.streamer.set_render_chunks(clamped);
            } else {
                self.streamer.set_render_chunks(clamped);
                self.lod_quality = 3;
            }
            self.menu_dirty = true;
        }
        if persist {
            self.persist_settings(false);
        }
    }

    pub(crate) fn snapshot_settings(&self) -> crate::settings::AppSettings {
        crate::settings::AppSettings {
            windowed_mode: self.windowed_mode,
            window_res_idx: self.window_res_idx,
            fps_limit: self.fps_limit,
            lod_quality: self.lod_quality,
            render_chunks: self.render_chunks,
            fsr_mode: self.fsr_mode,
            shadows_enabled: self.shadows_enabled,
            gi_quality: self.gi_quality,
            cloud_mode: self.cloud_mode,
            god_rays_enabled: self.god_rays_enabled,
            bloom_enabled: self.bloom_enabled,
            auto_exposure_enabled: self.auto_exposure_enabled,
            dof_mode: self.dof_mode,
            camera_feel_enabled: self.camera_feel_enabled,
            visual_style: self.visual_style,
            cirrus_enabled: self.cirrus_enabled,
            mirror_bounces: self.mirror_bounces,
            master_volume: self.audio.master_volume,
            sfx_volume: self.audio.sfx_volume,
            ambience_volume: self.audio.ambience_volume,
            debug_menu_enabled: self.debug_menu_enabled,
            fog_density_mult: self.fog_density_mult,
            forest_mist_mult: self.forest_mist_mult,
            chunk_drain_per_frame: self.chunk_drain_per_frame,
            forward_shift_ratio: self.forward_shift_ratio,
            cloud_min_y: self.cloud_min_y,
            cloud_max_y: self.cloud_max_y,
            cloud_coverage: self.cloud_coverage,
            water_enabled: self.water_enabled,
            hiz_cull_enabled: self.hiz_cull_enabled,
            greedy_meshing_enabled: mirugeng_voxel::greedy_mesher::greedy_meshing_enabled(),
            show_chunk_borders: self.show_chunk_borders,
        }
    }

    pub(crate) fn persist_settings(&mut self, announce: bool) {
        let cfg = self.snapshot_settings();
        match crate::settings::save_settings(&cfg) {
            Ok(()) if announce => {
                self.toasts.push("AYARLAR KAYDEDILDI (settings.cfg)", mirugeng_render::hud::HUD_GREEN);
            }
            Err(e) if announce => {
                self.toasts.push(format!("AYAR HATASI: {e}"), mirugeng_render::hud::HUD_RED);
            }
            _ => {}
        }
    }

    pub(crate) fn refresh_hud(&mut self, extent_w: u32, extent_h: u32) {
        if self.mode_wheel.open {
            self.hud_canvas.clear();
            draw_mode_wheel(
                &mut self.hud_canvas,
                self.tool_mode,
                self.mode_wheel.selected,
                self.mode_wheel.in_build_menu,
                self.build.eraser_mode,
                self.build.ghost_mode,
            );
            if let Some(state) = self.render.as_mut() {
                state.pipeline.update_hud(self.hud_canvas.as_bytes());
            }
            self.menu_dirty = false;
            return;
        }
        let mode_label = if self.player.glide_mode {
            format!("GLIDE {:.0}M/S", self.player.glide_vel.length())
        } else if self.player.fly_mode {
            let spd = self.player.last_fly_speed_mps;
            if spd >= 1000.0 {
                format!("FLY {:.1}KM/S", spd / 1000.0)
            } else {
                format!("FLY {:.0}M/S", spd)
            }
        } else if self.player.crouching {
            "CROUCH".to_string()
        } else {
            "WALK".to_string()
        };
        self.sys_mon.poll();
        let p_pos = self.player.feet_position_f32();
        let ground_y = mirugeng_voxel::sample_landscape_height_m(p_pos.x, p_pos.z, self.seed);
        let build_hud_str = (self.tool_mode == crate::build_mode::ToolMode::Build).then(|| {
            self.build.hud_label(
                self.build_preview_extents,
                self.build_snapped,
                self.build_over_limit,
                self.build_preview_cost_units,
                self.build_preview_stock_units,
                self.build_preview_insufficient,
            )
        });
        let build_panel = (self.tool_mode == crate::build_mode::ToolMode::Build).then(|| {
            let ext = self
                .build_preview_extents
                .unwrap_or_else(|| self.build.size_m());
            let invalid = self.build_over_limit || self.build_preview_insufficient;
            let warning = self.build_preview_overlaps_player;
            let mut status = if self.build_over_limit {
                "LIMIT ASILDI - KUCULT".to_string()
            } else if self.build_preview_insufficient {
                "STOK YETERSIZ".to_string()
            } else if self.build.blueprint_active {
                let deg = self.build.blueprint.as_ref().map(|b| b.yaw_deg()).unwrap_or(0);
                if self.build.locked_preview.is_some() {
                    format!("SABLON {deg}° KILITLI | OK/PG: KAYDIR | SOL: BAS")
                } else {
                    format!("SABLON {deg}° | Q: DONDUR | SOL: BAS | ESC: CIK")
                }
            } else if self.build.locked_preview.is_some() {
                "KILITLI | OK/PGUP/DN: KAYDIR (+SHIFT INCE)".to_string()
            } else if self.build.drag_start.is_some() {
                if self.build_snapped {
                    "BITIS BEKLENIYOR (MIKNATISLI)".to_string()
                } else {
                    "BITIS BEKLENIYOR - SAG TIK: BITIR".to_string()
                }
            } else if self.build_snapped {
                "MIKNATISLI HIZALI | E: KILITLE".to_string()
            } else {
                "HAZIR | B: SEKIL | E: KILITLE | CTRL+C/V".to_string()
            };
            if warning && !invalid {
                status = "OYUNCU ALANI KORUNACAK".to_string();
            }
            let shape_lbl = if self.build.blueprint_active {
                let vox_n = self
                    .build
                    .blueprint
                    .as_ref()
                    .map(|b| b.voxels.len())
                    .unwrap_or(0);
                format!("SABLON ({vox_n} VOX)")
            } else if self.build.shape == crate::build_mode::BuildShape::Ramp {
                if self.build.ramp_inverted {
                    format!("RAMPA {} TERS", self.build.ramp_dir_label())
                } else {
                    format!("RAMPA {}", self.build.ramp_dir_label())
                }
            } else {
                self.build.shape.label().to_string()
            };
            BuildPanelView {
                title: format!("{shape_lbl}"),
                extents: format!("{:.2} X {:.2} X {:.2} M", ext.x, ext.y, ext.z),
                cost: if self.game_mode == crate::chat::GameMode::Creative {
                    format!(
                        "{} BLOK",
                        crate::inventory::format_compact_count(self.build_preview_cost_units as u64)
                    )
                } else {
                    format!(
                        "{} / {} BLOK",
                        crate::inventory::format_compact_count(self.build_preview_cost_units as u64),
                        crate::inventory::format_compact_count(self.build_preview_stock_units as u64)
                    )
                },
                status,
                invalid,
                warning,
                shape: self.build.shape,
            }
        });
        let loaded_edited_keys = self.world.loaded_delta_lod0_keys();
        let view = HudViewState {
            seed: self.seed,
            fps: self.current_fps,
            fps_history: &self.fps_history,
            fps_hist_idx: self.fps_hist_idx,
            frame_ms: self.current_frame_ms,
            extent_w,
            extent_h,
            pos: p_pos,
            mode_label: &mode_label,
            stats: self.last_stats,
            stream_visible_pending: self.stream_visible_pending,
            stream_unseen_pending: self.stream_unseen_pending,
            frustum_frozen: self.frozen_cull_vp.is_some(),
            cpu_pct: self.sys_mon.cpu_pct,
            gpu_pct: self.sys_mon.gpu_pct,
            ram_mb: self.sys_mon.ram_mb,
            hw_vram_mb: self.sys_mon.hw_vram_mb,
            sun_angle: self.sun_angle,
            day_count: self.vitals.day_count,
            time_scale: self.time_scale,
            yaw_deg: self.player.yaw.to_degrees(),
            pitch_deg: self.player.pitch.to_degrees(),
            ground_y,
            holding_body: self.debris.has_held_body(),
            held_voxels: self
                .debris
                .held_voxel_count()
                .or_else(|| self.inspected_body_info.map(|(v, _, _)| v)),
            held_mass_kg: self
                .debris
                .held_mass_kg()
                .or_else(|| self.inspected_body_info.map(|(_, kg, _)| kg)),
            held_mat_label: self
                .debris
                .held_dominant_material()
                .or_else(|| self.inspected_body_info.map(|(_, _, m)| m))
                .map(mirugeng_voxel::material::tr_label),
            build_hud_label: build_hud_str.as_deref(),
            build_hud_invalid: self.build_over_limit || self.build_preview_insufficient,
            build_panel,
            debug_lod_colors: self.debug_lod_colors,
            show_chunk_borders: self.show_chunk_borders,
            edited_delta_chunks: self.world.delta_chunk_count(),
            loaded_edited_chunks: loaded_edited_keys.len(),
            pending_gpu_uploads: self.pending_gpu_chunk_uploads.len(),
            creative_mode: self.game_mode == crate::chat::GameMode::Creative,
        };
        draw_debug_hud(&mut self.hud_canvas, &view);
        let mode_label = format!("{} / {}", self.game_mode.label(), self.tool_mode.label());
        crate::inventory::draw_hotbar(&mut self.hud_canvas, &self.inventory, &mode_label);
        crate::gameplay_hud::draw_offhand_slot(&mut self.hud_canvas, &self.inventory, self.shield_blocking);
        self.chat.draw(&mut self.hud_canvas);

        // Oyun içi 5 yeni HUD katmanı: Sol-Üst saat/mevsim/derece, Üst-Orta pusula,
        // Sol-Alt hayatta kalma göstergeleri ve Sağ-Üst canlı kare mini harita
        let player_pos = self.player.feet_position_f32();
        let hour_f = crate::gameplay_hud::sun_angle_to_hour(self.sun_angle);
        let fire_positions: Vec<(glam::Vec3, bool)> = self
            .placed_torches
            .iter()
            .map(|t| (t.flame_pos, t.is_campfire))
            .collect();
        let warmth_bonus =
            crate::gameplay_hud::compute_fire_warmth_bonus_ex(player_pos, &fire_positions);
        let temp_c = (crate::gameplay_hud::compute_ambient_temp_c(
            player_pos,
            self.seed,
            hour_f,
            self.vitals.season_index(),
            &self.weather,
        ) + warmth_bonus)
            .clamp(-40, 55);
        let has_placed_fire = !self.placed_torches.is_empty();
        let has_placed_bed = !self.placed_beds.is_empty();
        let near_campfire = self
            .placed_torches
            .iter()
            .any(|t| t.is_campfire && t.flame_pos.distance(player_pos) <= 3.5);
        let starter_checklist = (self.game_mode == crate::chat::GameMode::Survival)
            .then(|| {
                crate::gameplay_hud::survival_starter_checklist_5(
                    &self.inventory,
                    has_placed_fire,
                    has_placed_bed,
                )
                .map(|c| [c[0], c[1], c[2], c[3] && c[4]])
            })
            .flatten();
        crate::gameplay_hud::draw_clock_weather_hud(
            &mut self.hud_canvas,
            self.sun_angle,
            &self.vitals,
            temp_c,
            warmth_bonus,
            starter_checklist,
        );
        crate::gameplay_hud::draw_compass_hud(&mut self.hud_canvas, self.player.yaw);
        crate::gameplay_hud::draw_compass_waypoints(
            &mut self.hud_canvas,
            self.player.yaw,
            self.player.feet_pos,
            &self.chat.waypoints,
        );
        let near_workbench = self.is_near_workbench();
        crate::gameplay_hud::draw_station_badges(
            &mut self.hud_canvas,
            near_workbench,
            near_campfire,
            self.leather_vest_equipped,
        );
        crate::gameplay_hud::draw_survival_vitals_hud(
            &mut self.hud_canvas,
            &self.vitals,
            &self.inventory,
            self.leather_vest_equipped,
        );
        if self.tool_mode != crate::build_mode::ToolMode::Build {
            self.toasts.draw(&mut self.hud_canvas);
        }
        if self.water_debug_heatmap {
            let dbg_line = if self.swe_grid.is_some() {
                "SU DEBUG (F9): SWE ISI HARITASI".to_string()
            } else {
                format!(
                    "SU DEBUG (F9): FRONTIER={} TRACKED={}",
                    self.world.active_water_frontier(),
                    self.world.tracked_water_cell_count()
                )
            };
            crate::gameplay_hud::draw_crosshair_target_pill(
                &mut self.hud_canvas,
                &dbg_line,
                mirugeng_render::hud::HUD_CYAN,
            );
        }
        let active_item = self.inventory.active_stack().map(|s| s.item);
        if active_item != self.last_held_item {
            self.last_held_item = active_item;
            self.equip_anim_t = 0.0;
            self.swing_anim_t = 0.0;
        }
        if self.game_mode == crate::chat::GameMode::Survival
            && self.tool_mode == crate::build_mode::ToolMode::DestroyPhysics
            && !self.debris.has_held_body()
            && self.inspected_body_info.is_none()
        {
            let looking_at_bed = self.is_looking_at_bed();
            let looking_at_door = self.is_looking_at_door();
            let eye_h = self.player.eye_position_f64();
            let (fwd_h, _, _) = self.player.basis();
            if let Some((fi, _)) = self.raycast_placed_furnace(eye_h, fwd_h.as_dvec3(), 4.5) {
                let hint = self.placed_furnaces[fi].smart_interact_hint(active_item);
                crate::gameplay_hud::draw_crosshair_target_pill(
                    &mut self.hud_canvas,
                    hint,
                    mirugeng_render::hud::HUD_GOLD,
                );
            } else if let Some((hint, col)) = crate::gameplay_hud::compute_contextual_hint_ex(
                &self.inventory,
                active_item,
                near_campfire,
                looking_at_bed,
                looking_at_door,
                warmth_bonus,
            ) {
                crate::gameplay_hud::draw_crosshair_target_pill(&mut self.hud_canvas, hint, col);
            }
        }
        crate::gameplay_hud::write_held_viewmodel_params(
            &mut self.hud_canvas,
            active_item,
            self.player.bob_amp(),
            self.swing_anim_t,
            self.equip_anim_t,
        );
        crate::gameplay_hud::write_offhand_viewmodel_byte(
            &mut self.hud_canvas,
            self.inventory.offhand_stack().map(|s| s.item),
            self.shield_blocking,
        );
        let combo_bits = (self.vm_combo & 1) | if self.mining.held { 2 } else { 0 };
        crate::gameplay_hud::write_held_viewmodel_extra(
            &mut self.hud_canvas,
            self.vm_sway_x,
            self.vm_sway_y,
            combo_bits,
            self.vm_hit_flash,
        );
        let break_prog = if let Some(c) = self.tree_chop {
            (c.progress / crate::mining::TREE_CHOP_TIME_S).clamp(0.0, 1.0)
        } else if let Some(c) = self.log_chop {
            (c.progress / crate::mining::LOG_CHOP_TIME_S).clamp(0.0, 1.0)
        } else {
            self.mining.progress_01()
        };
        crate::gameplay_hud::write_mining_progress_byte(&mut self.hud_canvas, break_prog);

        // #8 Etkileşimli Crosshair & yeni viewmodel kontrol baytları (satır 951):
        //   498 = crosshair_mode (0=nötr, 1=kırılabilir/bitki, 2=yaban hayatı, 3=etkileşim, 4=inşa/yıkım, 5=yay)
        //   499 = bow_draw_u8 (0..255)
        //   509 = eat_phase_u8 (0..255)
        //   510 = throw_phase_u8 (0..255)
        let bow_draw_01 = if self.bow_drawing {
            (self.bow_draw_secs / crate::projectiles::BOW_MAX_DRAW_SECS).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let near_furnace = self
            .placed_furnaces
            .iter()
            .any(|f| f.pos.distance(self.player.feet_pos) <= 4.5);
        let eye_f64 = self.player.eye_position_f64();
        let (fwd_f32, _, _) = self.player.basis();
        let eye = eye_f64.as_vec3();
        let fwd = fwd_f32;
        let fwd_f64 = fwd.as_dvec3();
        let aiming_wildlife = self.creatures_enabled
            && self.wildlife.raycast_hit(eye, fwd, 5.5).is_some();
        let looking_interactable = self.is_looking_at_bed() || self.is_looking_at_door();
        let aiming_breakable = self.tree_chop.is_some()
            || self.log_chop.is_some()
            || self.mining.held
            || self.inspected_body_info.is_some()
            || self.world.raycast_solid_f64(eye_f64, fwd_f64, 6.0).is_some()
            || crate::flora_physics::raycast_flora(&self.flora_lists[..], eye_f64, fwd_f64, 6.0)
                .is_some();
        let crosshair_mode: u8 = if self.bow_drawing {
            5
        } else if self.tool_mode == crate::build_mode::ToolMode::Build
            || self.area_demolish.active
        {
            4
        } else if aiming_wildlife {
            2
        } else if looking_interactable {
            3
        } else if aiming_breakable {
            1
        } else if near_campfire || near_furnace {
            3
        } else {
            0
        };
        let ctrl_y = mirugeng_render::hud::HUD_TOTAL_HEIGHT - 1;
        self.hud_canvas.set_pixel(493, ctrl_y, 0);
        self.hud_canvas.set_pixel(498, ctrl_y, crosshair_mode);
        self.hud_canvas.set_pixel(499, ctrl_y, (bow_draw_01 * 255.0).round() as u8);
        self.hud_canvas.set_pixel(509, ctrl_y, self.eat_state.phase_u8());
        self.hud_canvas.set_pixel(510, ctrl_y, (self.vm_throw_t.clamp(0.0, 1.0) * 255.0).round() as u8);
        crate::gameplay_hud::write_combat_hud_bytes(&mut self.hud_canvas, &self.vitals);
        let vig = self.vitals.low_vitals_vignette_u8(
            self.world_time,
            self.game_mode == crate::chat::GameMode::Creative,
        );
        crate::gameplay_hud::write_vignette_byte(&mut self.hud_canvas, vig);
        self.minimap.draw(
            &mut self.hud_canvas,
            player_pos,
            self.player.yaw,
            self.seed,
            self.flora_lists.as_slice(),
        );
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
    }

    pub(crate) fn refresh_world_map_panel(&mut self) {
        self.hud_canvas.clear();
        let player_pos = self.player.feet_position_f32();
        let campfires: Vec<glam::Vec3> = self
            .placed_torches
            .iter()
            .filter(|t| t.is_campfire)
            .map(|t| t.flame_pos)
            .collect();
        let waypoints_f32: Vec<(String, glam::Vec3)> = self
            .chat
            .waypoints
            .iter()
            .map(|(n, p)| (n.clone(), p.as_vec3()))
            .collect();
        let perf = crate::world_map::MapPerfInfo {
            fps: self.current_fps,
        };
        let (win_w, win_h) = self
            .render
            .as_ref()
            .map(|s| (s.ctx.swapchain.extent.width, s.ctx.swapchain.extent.height))
            .unwrap_or((1920, 1080));
        let lod_bounds = self.streamer.debug_lod_xz_bounds(player_pos);
        let max_active_lod = self.streamer.max_active_lod();
        self.world_map.draw_overlay(
            &mut self.hud_canvas,
            player_pos,
            (self.player.yaw.cos(), self.player.yaw.sin()),
            lod_bounds,
            max_active_lod,
            self.seed,
            &campfires,
            &waypoints_f32,
            perf,
            self.cursor_pos,
            win_w,
            win_h,
        );
        let map_mode = if self.world_map.is_3d_camera_active() {
            1u8
        } else {
            2u8
        };
        self.hud_canvas
            .set_pixel(493, mirugeng_render::hud::HUD_TOTAL_HEIGHT - 1, map_mode);
        self.menu_dirty = false;
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
            if self.world_map.take_rgba_dirty() {
                state
                    .pipeline
                    .update_world_map_rgba(self.world_map.rgba_bytes());
            }
        }
    }

    pub(crate) fn refresh_station_panel(&mut self) {
        self.hud_canvas.clear();
        let near_workbench = self.is_near_workbench();
        match self.open_station {
            crate::gameplay_hud::OpenStation::None => return,
            crate::gameplay_hud::OpenStation::Furnace(idx) => {
                let Some(f) = self.placed_furnaces.get(idx) else {
                    self.close_station();
                    return;
                };
                let view = crate::gameplay_hud::FurnaceView {
                    input: f.input_item.filter(|_| f.input_count > 0).map(|id| (id, f.input_count)),
                    fuel: f.fuel_item.filter(|_| f.fuel_count > 0).map(|id| (id, f.fuel_count)),
                    output: f.output_item.filter(|_| f.output_count > 0).map(|id| (id, f.output_count)),
                    burn_ratio: f.burn_ratio(),
                    cook_ratio: f.cook_ratio(),
                    is_burning: f.is_burning(),
                };
                crate::gameplay_hud::draw_furnace_panel(
                    &mut self.hud_canvas,
                    &view,
                    &self.inventory,
                    self.station_hover,
                    near_workbench,
                );
            }
            crate::gameplay_hud::OpenStation::Chest(idx) => {
                let Some(c) = self.placed_chests.get(idx) else {
                    self.close_station();
                    return;
                };
                let slots_view: [Option<crate::gameplay_hud::ChestSlotView>; crate::storage::CHEST_SLOTS] =
                    std::array::from_fn(|i| {
                        c.slots[i].map(|st| crate::gameplay_hud::ChestSlotView {
                            item: st.item,
                            count: st.count,
                            durability: st.durability,
                        })
                    });
                crate::gameplay_hud::draw_chest_panel(
                    &mut self.hud_canvas,
                    &slots_view,
                    &self.inventory,
                    self.station_hover,
                );
            }
        }
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
    }

    pub(crate) fn refresh_inventory(&mut self) {
        let (ext_w, ext_h) = self
            .render
            .as_ref()
            .map(|s| (s.ctx.swapchain.extent.width, s.ctx.swapchain.extent.height))
            .unwrap_or((1280, 720));
        self.hud_canvas.clear();
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        let near_campfire = is_creative || self.is_near_campfire();
        crate::inventory::draw_inventory_menu_ex(
            &mut self.hud_canvas,
            &self.inventory,
            ext_w,
            ext_h,
            self.cursor_pos.0,
            self.cursor_pos.1,
            near_campfire,
            is_creative,
        );
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
    }

    pub(crate) fn refresh_world_list(&mut self) {
        self.world_list_cache = crate::save_system::list_worlds();
        if self.world_list_cache.is_empty() {
            self.world_manager.selected_idx = 0;
            self.world_manager.pending_delete_idx = None;
        } else if self.world_manager.selected_idx >= self.world_list_cache.len() {
            self.world_manager.selected_idx = self.world_list_cache.len() - 1;
        }
        if self
            .world_manager
            .pending_delete_idx
            .is_some_and(|i| i >= self.world_list_cache.len())
        {
            self.world_manager.pending_delete_idx = None;
        }
    }

    pub(crate) fn is_world_path_active(&self, path: &std::path::Path) -> bool {
        if self.active_world_deleted {
            return false;
        }
        let active = self
            .active_save_path
            .clone()
            .unwrap_or_else(crate::save_system::save_path);
        if path == active {
            return true;
        }
        match (std::fs::canonicalize(path).ok(), std::fs::canonicalize(&active).ok()) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    pub(crate) fn open_worlds_panel(&mut self) {
        self.menu_open = false;
        self.inventory.open = false;
        self.close_station();
        self.mode_wheel.open = false;
        self.worlds_panel_open = true;
        self.world_hover = None;
        self.world_text_focus = 0;
        self.world_manager.pending_delete_idx = None;
        self.world_manager.status_msg.clear();
        self.pressed_keys.clear();
        self.right_mouse_looking = false;
        self.bow_drawing = false;
        self.bow_draw_secs = 0.0;
        self.stop_hold_mining();
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        self.refresh_world_list();
        self.set_cursor_lock(false);
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiOpen);
    }

    pub(crate) fn close_worlds_panel(&mut self, relock_cursor: bool) {
        if !self.worlds_panel_open {
            return;
        }
        self.worlds_panel_open = false;
        self.world_hover = None;
        self.world_text_focus = 0;
        self.world_manager.pending_delete_idx = None;
        self.menu_dirty = true;
        if relock_cursor {
            self.set_cursor_lock(true);
        }
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    pub(crate) fn refresh_worlds_panel(&mut self) {
        self.hud_canvas.clear();
        let active_path = self
            .active_save_path
            .clone()
            .unwrap_or_else(crate::save_system::save_path);
        let active_canon = std::fs::canonicalize(&active_path).ok();
        let rows: Vec<crate::ui_menu::WorldRowView<'_>> = self
            .world_list_cache
            .iter()
            .map(|w| {
                let is_active = !self.active_world_deleted
                    && (w.path == active_path
                        || match (std::fs::canonicalize(&w.path).ok(), &active_canon) {
                            (Some(a), Some(b)) => a == *b,
                            _ => false,
                        });
                crate::ui_menu::WorldRowView {
                    name: &w.name,
                    seed: w.seed,
                    is_creative: w.game_mode == crate::chat::GameMode::Creative,
                    day_count: w.day_count,
                    is_active,
                }
            })
            .collect();
        crate::ui_menu::draw_worlds_panel(
            &mut self.hud_canvas,
            &self.world_manager,
            &rows,
            self.world_hover,
        );
        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
        self.menu_dirty = false;
    }

    pub(crate) fn update_worlds_panel_hover(&mut self, ext_w: u32, ext_h: u32) {
        let hit = crate::ui_menu::hit_test_worlds_panel_scrolled(
            self.cursor_pos.0,
            self.cursor_pos.1,
            ext_w as f32,
            ext_h as f32,
            self.world_list_cache.len(),
            self.world_manager.pending_delete_idx.is_some(),
            self.world_manager.world_scroll,
        );
        if hit != self.world_hover {
            self.world_hover = hit;
            self.menu_dirty = true;
        }
    }

    fn next_random_world_seed(&self) -> u64 {
        let mut z = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(self.seed.wrapping_add(1))
            ^ self.total_frames.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        100_000_000 + (z % 900_000_000)
    }

    pub(crate) fn handle_worlds_panel_click(&mut self, ext_w: u32, ext_h: u32) {
        use crate::ui_menu::WorldUiHit;
        let hit = crate::ui_menu::hit_test_worlds_panel_scrolled(
            self.cursor_pos.0,
            self.cursor_pos.1,
            ext_w as f32,
            ext_h as f32,
            self.world_list_cache.len(),
            self.world_manager.pending_delete_idx.is_some(),
            self.world_manager.world_scroll,
        );
        let Some(hit) = hit else {
            if self.world_text_focus != 0 {
                self.world_text_focus = 0;
                self.menu_dirty = true;
            }
            return;
        };
        self.audio.play(crate::audio::SoundId::UiClick);
        match hit {
            WorldUiHit::Row(i) => {
                if i < self.world_list_cache.len() {
                    self.world_manager.selected_idx = i;
                    self.world_manager.pending_delete_idx = None;
                    self.world_text_focus = 0;
                    self.world_manager.status_msg.clear();
                }
            }
            WorldUiHit::CloseBtn => {
                self.close_worlds_panel(true);
                return;
            }
            WorldUiHit::NameBox => {
                self.world_text_focus = 1;
                self.world_manager.status_msg = "AD YAZILIYOR (ESC: CIK)".to_string();
            }
            WorldUiHit::SeedBox => {
                self.world_text_focus = 2;
                self.world_manager.status_msg = "TOHUM YAZILIYOR (ESC: CIK)".to_string();
            }
            WorldUiHit::SeedCycleBtn => {
                self.world_text_focus = 0;
                self.world_manager.new_world_seed = self.next_random_world_seed().to_string();
                self.world_manager.status_msg.clear();
            }
            WorldUiHit::ModeToggleBtn => {
                self.world_text_focus = 0;
                self.world_manager.new_world_mode = match self.world_manager.new_world_mode {
                    crate::chat::GameMode::Survival => crate::chat::GameMode::Creative,
                    crate::chat::GameMode::Creative => crate::chat::GameMode::Survival,
                };
            }
            WorldUiHit::BiomeCycleBtn => {
                self.world_text_focus = 0;
                let n = mirugeng_voxel::terrain_noise::WorldGenConfig::BIOME_COUNT;
                self.world_manager.new_world_biome_idx =
                    (self.world_manager.new_world_biome_idx + 1) % n;
            }
            WorldUiHit::LoadBtn => {
                self.world_text_focus = 0;
                if let Some(w) = self
                    .world_list_cache
                    .get(self.world_manager.selected_idx)
                {
                    let target_path = w.path.clone();
                    let target_name = w.name.clone();
                    if self.load_game_from_path(&target_path) {
                        self.active_save_path = Some(target_path);
                        self.active_world_deleted = false;
                        self.toasts.push(
                            format!("DUNYA: {target_name}"),
                            mirugeng_render::hud::HUD_GREEN,
                        );
                        self.worlds_panel_open = false;
                        self.world_hover = None;
                        self.world_manager.pending_delete_idx = None;
                        self.set_cursor_lock(true);
                    } else {
                        self.world_manager.status_msg = "DUNYA YUKLENEMEDI".to_string();
                    }
                }
            }
            WorldUiHit::DeleteBtn => {
                self.world_text_focus = 0;
                if !self.world_list_cache.is_empty() {
                    let sel = self
                        .world_manager
                        .selected_idx
                        .min(self.world_list_cache.len() - 1);
                    self.world_manager.pending_delete_idx = Some(sel);
                    self.world_manager.status_msg =
                        "SILMEK ICIN TEKRAR ONAYLAYIN".to_string();
                }
            }
            WorldUiHit::CancelDeleteBtn => {
                self.world_manager.pending_delete_idx = None;
                self.world_manager.status_msg = "SILME IPTAL EDILDI".to_string();
            }
            WorldUiHit::ConfirmDeleteBtn => {
                if let Some(del_idx) = self.world_manager.pending_delete_idx.take() {
                    if let Some(w) = self.world_list_cache.get(del_idx) {
                        let del_path = w.path.clone();
                        let was_active = self.is_world_path_active(&del_path);
                        match crate::save_system::delete_world_file(&del_path) {
                            Ok(()) => {
                                if was_active {
                                    self.active_save_path = None;
                                    self.active_world_deleted = true;
                                }
                                self.world_manager.status_msg = "DUNYA SILINDI".to_string();
                            }
                            Err(e) => {
                                eprintln!("[Mirugeng] Dunya silme hatasi: {e}");
                                self.world_manager.status_msg = "SILME HATASI".to_string();
                            }
                        }
                        self.refresh_world_list();
                    }
                }
            }
            WorldUiHit::CreateBtn => {
                self.world_text_focus = 0;
                let name = self.world_manager.new_world_name.clone();
                let seed_raw = self.world_manager.new_world_seed.clone();
                let mode = self.world_manager.new_world_mode;
                let mut wcfg = mirugeng_voxel::terrain_noise::active_world_gen_config();
                wcfg.biome_idx = self.world_manager.new_world_biome_idx;
                mirugeng_voxel::terrain_noise::set_active_world_gen_config(wcfg);
                match self.create_and_switch_world(&name, &seed_raw, mode) {
                    Ok(_) => {
                        self.refresh_world_list();
                        self.worlds_panel_open = false;
                        self.world_hover = None;
                        self.world_manager.pending_delete_idx = None;
                        self.world_manager.status_msg.clear();
                        self.toasts.push(
                            format!("YENI DUNYA: {}", mode.label()),
                            mirugeng_render::hud::HUD_GREEN,
                        );
                        self.set_cursor_lock(true);
                    }
                    Err(msg) => {
                        self.world_manager.status_msg = msg;
                    }
                }
            }
        }
        self.menu_dirty = true;
    }
}

/// Linux `/proc` + `/sys/class/drm` üzerinden düşük maliyetli (0.5 sn aralıklı) CPU%, GPU%, RAM ve VRAM ölçer.
pub(crate) struct SystemMonitor {
    pub cpu_pct: f32,
    pub gpu_pct: Option<u32>,
    pub ram_mb: f32,
    pub hw_vram_mb: Option<f32>,
    prev_cpu_total: u64,
    prev_cpu_idle: u64,
    gpu_busy_path: Option<std::path::PathBuf>,
    vram_used_path: Option<std::path::PathBuf>,
    last_poll: std::time::Instant,
    initialized: bool,
}

impl SystemMonitor {
    pub(crate) fn new() -> Self {
        let mut gpu_busy_path = None;
        let mut vram_used_path = None;
        for card in 0..8 {
            let base = format!("/sys/class/drm/card{card}/device");
            let busy = std::path::PathBuf::from(format!("{base}/gpu_busy_percent"));
            if gpu_busy_path.is_none() && busy.exists() {
                gpu_busy_path = Some(busy);
            }
            let vram = std::path::PathBuf::from(format!("{base}/mem_info_vram_used"));
            if vram_used_path.is_none() && vram.exists() {
                vram_used_path = Some(vram);
            }
        }
        let (prev_cpu_total, prev_cpu_idle) = read_cpu_jiffies().unwrap_or((0, 0));
        Self {
            cpu_pct: 0.0,
            gpu_pct: None,
            ram_mb: read_process_ram_mb(),
            hw_vram_mb: None,
            prev_cpu_total,
            prev_cpu_idle,
            gpu_busy_path,
            vram_used_path,
            last_poll: std::time::Instant::now(),
            initialized: false,
        }
    }

    pub(crate) fn poll(&mut self) {
        if self.initialized && self.last_poll.elapsed().as_secs_f32() < 0.45 {
            return;
        }
        self.last_poll = std::time::Instant::now();
        self.initialized = true;
        self.ram_mb = read_process_ram_mb();
        if let Some((total, idle)) = read_cpu_jiffies() {
            let dt = total.saturating_sub(self.prev_cpu_total);
            let di = idle.saturating_sub(self.prev_cpu_idle);
            if dt > 0 {
                let busy = dt.saturating_sub(di) as f32;
                self.cpu_pct = ((busy / dt as f32) * 100.0).clamp(0.0, 100.0);
            }
            self.prev_cpu_total = total;
            self.prev_cpu_idle = idle;
        }
        if let Some(ref p) = self.gpu_busy_path {
            if let Ok(s) = std::fs::read_to_string(p) {
                if let Ok(v) = s.trim().parse::<u32>() {
                    self.gpu_pct = Some(v.min(100));
                }
            }
        }
        if let Some(ref p) = self.vram_used_path {
            if let Ok(s) = std::fs::read_to_string(p) {
                if let Ok(bytes) = s.trim().parse::<u64>() {
                    self.hw_vram_mb = Some(bytes as f32 / (1024.0 * 1024.0));
                }
            }
        }
    }
}

fn read_cpu_jiffies() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let first = text.lines().next()?;
    let mut parts = first.split_whitespace();
    if parts.next()? != "cpu" {
        return None;
    }
    let vals: Vec<u64> = parts.filter_map(|s| s.parse::<u64>().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(*vals.get(4).unwrap_or(&0));
    let total: u64 = vals.iter().copied().sum();
    Some((total, idle))
}

/// Linux `/proc/self/statm` üzerinden aktif işlemin gerçek fiziksel bellek (RSS, MB) kullanımını okur.
fn read_process_ram_mb() -> f32 {
    if let Ok(text) = std::fs::read_to_string("/proc/self/statm") {
        if let Some(rss_pages) = text.split_whitespace().nth(1).and_then(|s| s.parse::<u64>().ok())
        {
            return (rss_pages as f32 * 4096.0) / (1024.0 * 1024.0);
        }
    }
    0.0
}
