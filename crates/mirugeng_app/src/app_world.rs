//! Sonsuz chunk akışı (`pump_infinite_streaming`) ve anlık seed yenileme (`regenerate_random_island`).

use glam::{DVec3, Vec3};
use mirugeng_render::DynamicChunkUpload;
use mirugeng_voxel::{
    sample_landscape_height_m, ChunkKey, EditableMicroWorld, GreedyChunkMesh,
    InfiniteChunkStreamer, LANDSCAPE_WATER_Y_M,
};

use crate::spawn::{ensure_safe_spawn_above_world, find_scenic_spawn};
use crate::world_gen::build_landscape_parallel;
use crate::MirugengApp;

impl MirugengApp {
    /// `R` tuşuna basıldığında oyunu kapatmadan anlık yeni rastgele 1 km Ada üretir (~15-30 ms).
    pub(crate) fn regenerate_random_island(&mut self) {
        let mut z = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(self.seed.wrapping_add(1))
            ^ self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let new_seed = 100_000_000 + (z % 900_000_000);

        let t0 = std::time::Instant::now();
        let (scenic_feet, scenic_target) = find_scenic_spawn(new_seed);
        let mut built = build_landscape_parallel(new_seed, scenic_feet);
        let near_chunks = std::mem::take(&mut built.near_chunks);
        let initial_keys = std::mem::take(&mut built.initial_keys);

        let world = EditableMicroWorld::new_from_chunks(new_seed, near_chunks);
        let safe_feet = ensure_safe_spawn_above_world(&world, scenic_feet);

        let mut streamer = InfiniteChunkStreamer::new(new_seed, initial_keys);
        streamer.set_lod_quality(self.lod_quality);
        streamer.set_forward_shift_ratio(self.forward_shift_ratio);
        if self.render_chunks < 256 {
            streamer.set_render_chunks(self.render_chunks);
        }

        self.seed = new_seed;
        self.world = world;
        self.streamer = streamer;
        self.active_save_path = None;
        self.active_world_deleted = false;
        // R ile yeni ada: her zaman Creative modunda, net sabah ışığında ve sıfır (boş) envanterle başlar.
        self.game_mode = crate::chat::GameMode::Creative;
        self.player.fly_mode = false;
        self.sun_angle = 0.92;
        self.reset_world_state(new_seed);
        self.inventory = crate::inventory::InventoryState::empty();
        self.apply_active_hotbar_item();
        self.tool_mode = crate::build_mode::ToolMode::DestroyPhysics;
        self.stream_pending = 0;
        self.stream_visible_pending = 0;
        self.stream_unseen_pending = 0;

        let dir = (scenic_target - (safe_feet + Vec3::Y * 1.75)).normalize_or_zero();
        self.player.feet_pos = safe_feet.as_dvec3();
        self.player.yaw = dir.z.atan2(dir.x);
        self.player.pitch = dir.y.clamp(-0.99, 0.99).asin();
        self.player.vel_y = 0.0;
        self.player.glide_vel = Vec3::ZERO;
        self.player.grounded = false;
        self.player.glide_mode = false;
        self.frozen_cull_vp = None;

        if let Some(state) = self.render.as_mut() {
            if let Err(e) = state.pipeline.replace_world_buffers(
                &state.ctx,
                bytemuck::cast_slice(&built.vertices),
                bytemuck::cast_slice(&built.indices),
                built.chunks,
            ) {
                eprintln!("[Mirugeng] GPU yeni seed sifirlama hatasi: {e}");
            }
            if self.trees_enabled || self.plants_enabled || self.props_enabled {
                let tree_count = self.flora_streamer.reset(
                    new_seed,
                    safe_feet,
                    &mut self.flora_lists,
                );
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
                self.static_flora_colliders
                    .rebuild(self.flora_lists.as_slice());
                println!("[Mirugeng] Yeni flora akisi hazir: {} agac.", tree_count);
            }
        }
        self.menu_dirty = true;
        println!(
            "[Mirugeng] Yeni 2 km Ada hazir (SEED: {}, {:.0} ms).",
            new_seed,
            t0.elapsed().as_secs_f32() * 1000.0
        );
    }

    /// Çoklu dünya yöneticisinden yeni bir dünya oluşturur, diske kaydeder ve aktif dünya yapar.
    pub(crate) fn create_and_switch_world(
        &mut self,
        name: &str,
        seed_raw: &str,
        mode: crate::chat::GameMode,
    ) -> Result<std::path::PathBuf, String> {
        let dir = crate::save_system::worlds_dir();
        let (_id, path) = unique_world_save_path(&dir, name)?;

        let trimmed_seed = seed_raw.trim();
        let new_seed: u64 = if trimmed_seed.is_empty() {
            let h = mirugeng_voxel::parse_world_seed(name);
            100_000_000 + (h % 900_000_000)
        } else if let Ok(n) = trimmed_seed.parse::<u64>() {
            (n & 0xFFFF_FFFF).max(1)
        } else {
            let h = mirugeng_voxel::parse_world_seed(trimmed_seed);
            100_000_000 + (h % 900_000_000)
        };

        let t0 = std::time::Instant::now();
        let (scenic_feet, scenic_target) = find_scenic_spawn(new_seed);
        let mut built = build_landscape_parallel(new_seed, scenic_feet);
        let near_chunks = std::mem::take(&mut built.near_chunks);
        let initial_keys = std::mem::take(&mut built.initial_keys);

        let world = EditableMicroWorld::new_from_chunks(new_seed, near_chunks);
        let safe_feet = ensure_safe_spawn_above_world(&world, scenic_feet);

        let mut streamer = InfiniteChunkStreamer::new(new_seed, initial_keys);
        streamer.set_lod_quality(self.lod_quality);
        streamer.set_forward_shift_ratio(self.forward_shift_ratio);
        if self.render_chunks < 256 {
            streamer.set_render_chunks(self.render_chunks);
        }

        self.seed = new_seed;
        self.world = world;
        self.streamer = streamer;
        self.game_mode = mode;
        self.player.fly_mode = false;
        self.sun_angle = 0.92;
        self.auto_sun = true;
        self.time_scale = 1.0;
        self.world_time = 0.0;
        self.reset_world_state(new_seed);
        if mode == crate::chat::GameMode::Creative {
            self.inventory = crate::inventory::InventoryState::empty();
        }
        self.apply_active_hotbar_item();
        self.tool_mode = crate::build_mode::ToolMode::DestroyPhysics;
        self.stream_pending = 0;
        self.stream_visible_pending = 0;
        self.stream_unseen_pending = 0;

        let dir_v = (scenic_target - (safe_feet + Vec3::Y * 1.75)).normalize_or_zero();
        self.player.feet_pos = safe_feet.as_dvec3();
        self.player.yaw = dir_v.z.atan2(dir_v.x);
        self.player.pitch = dir_v.y.clamp(-0.99, 0.99).asin();
        self.player.reset_physics_state();
        self.frozen_cull_vp = None;

        if let Some(state) = self.render.as_mut() {
            if let Err(e) = state.pipeline.replace_world_buffers(
                &state.ctx,
                bytemuck::cast_slice(&built.vertices),
                bytemuck::cast_slice(&built.indices),
                built.chunks,
            ) {
                eprintln!("[Mirugeng] GPU yeni dunya sifirlama hatasi: {e}");
            }
            if self.trees_enabled || self.plants_enabled || self.props_enabled {
                let tree_count = self.flora_streamer.reset(
                    new_seed,
                    safe_feet,
                    &mut self.flora_lists,
                );
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
                self.static_flora_colliders
                    .rebuild(self.flora_lists.as_slice());
                println!("[Mirugeng] Yeni dunya flora hazir: {} agac.", tree_count);
            }
        }
        if !self.save_game_to_path(&path, false) {
            self.active_save_path = None;
            self.active_world_deleted = true;
            return Err("DUNYA DOSYASI KAYDEDILEMEDI".to_string());
        }
        self.active_save_path = Some(path.clone());
        self.active_world_deleted = false;
        self.menu_dirty = true;
        println!(
            "[Mirugeng] Yeni dunya olusturuldu: {} (SEED: {}, MOD: {}, {:.0} ms).",
            path.display(),
            new_seed,
            mode.label(),
            t0.elapsed().as_secs_f32() * 1000.0
        );
        Ok(path)
    }

    /// Harita (`M`) `HARITA AYARI` ekstra sekmesinden dünya oluşturma ayarlarını canlı uygular.
    pub(crate) fn apply_live_world_gen_config(
        &mut self,
        cfg: mirugeng_voxel::terrain_noise::WorldGenConfig,
    ) {
        mirugeng_voxel::terrain_noise::set_active_world_gen_config(cfg);
        self.reload_all_chunks_for_stream_debug();
        let feet = self.player.feet_position_f32();
        if self.trees_enabled || self.plants_enabled || self.props_enabled {
            let _ = self
                .flora_streamer
                .reset(self.seed, feet, &mut self.flora_lists);
            if let Some(state) = self.render.as_mut() {
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            }
            self.static_flora_colliders
                .rebuild(self.flora_lists.as_slice());
        }
        let cx = feet.x + self.world_map.pan_offset.0;
        let cz = feet.z + self.world_map.pan_offset.1;
        self.world_map.force_biome_search(cx, cz, self.seed);
        self.menu_dirty = true;
    }

    /// Harita (`M`) hata ayıklama modunda (`R`) tüm yüklü arazi chunk'larını GPU ve akış kuyruğundan
    /// boşaltıp sıfırdan (aynı seed ve ayarlarla) yeniden yüklemeye başlatır.
    pub(crate) fn reload_all_chunks_for_stream_debug(&mut self) {
        let saved_radii = self.streamer.lod_radii();
        let saved_max_lod = self.streamer.max_active_lod();
        self.covered_parents = std::sync::Arc::new(std::collections::HashSet::new());
        self.pending_coarse_lod0.clear();
        self.pending_coarse_tasks.clear();
        self.pending_lod0_remesh.clear();
        self.pending_impact_remeshes.clear();
        self.pending_cluster_extracts.clear();
        self.pending_gpu_chunk_uploads.clear();
        self.stream_pending = 0;
        self.stream_visible_pending = 0;
        self.stream_unseen_pending = 0;
        self.stream_bench_start = Some(std::time::Instant::now());
        self.stream_bench_start_frame = self.total_frames;
        self.stream_bench_peak_total = 0;
        self.stream_bench_milestones = 0;
        self.stream_bench_loaded = 0;
        self.stream_bench_has_lod5 = false;
        self.stream_bench_lod_counts = [0; mirugeng_voxel::LOD_COUNT];
        eprintln!(
            "[STREAM BENCH] BASLADI frame={} seed={} lod_quality={} render_chunks={} max_lod={}",
            self.total_frames, self.seed, self.lod_quality, self.render_chunks, saved_max_lod
        );

        let mut fresh = InfiniteChunkStreamer::new(self.seed, std::collections::HashSet::new());
        fresh.set_lod_quality(self.lod_quality);
        fresh.set_forward_shift_ratio(self.forward_shift_ratio);
        if self.render_chunks < 256 {
            fresh.set_render_chunks(self.render_chunks);
        }
        fresh.set_max_active_lod(saved_max_lod);
        for (lod, &r) in saved_radii.iter().enumerate() {
            fresh.set_lod_radius(lod, r);
        }
        self.streamer = fresh;

        if let Some(state) = self.render.as_mut() {
            if let Err(e) = state
                .pipeline
                .replace_world_buffers(&state.ctx, &[], &[], Vec::new())
            {
                eprintln!("[Mirugeng] Chunk sifirlama hatasi: {e}");
            }
            if self.trees_enabled || self.plants_enabled || self.props_enabled {
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            }
        }
        self.menu_dirty = true;
    }

    /// Yeni ada üretildiğinde (`R`) önceki dünyaya ait fizik gövdelerini, kuyrukları ve inşa geçmişini sıfırlar.
    pub(crate) fn reset_world_state(&mut self, new_seed: u64) {
        self.covered_parents = std::sync::Arc::new(std::collections::HashSet::new());
        self.debris = crate::physics::DebrisSystem::new(new_seed);
        self.pending_coarse_lod0.clear();
        self.pending_coarse_tasks.clear();
        self.pending_lod0_remesh.clear();
        self.pending_impact_remeshes.clear();
        self.pending_cluster_extracts.clear();
        self.pending_gpu_chunk_uploads.clear();
        self.static_flora_colliders = crate::flora_physics::StaticFloraColliders::new();
        self.coarse_remesh_timer = 0.0;
        self.world.clear_water_flow();
        self.water_flow_accum = 0.0;
        self.swe_grid = None;
        self.swe_sync_accum = 0.0;
        self.swe_baked_after_sleep = false;
        self.swe_mesh_buf.clear();
        if !self.swe_prev_mesh_keys.is_empty() {
            if let Some(state) = self.render.as_mut() {
                state.pipeline.evict_chunks(&state.ctx, &self.swe_prev_mesh_keys);
            }
            self.swe_prev_mesh_keys.clear();
        }
        self.gi_nearby_trees.clear();
        self.gi_trees_eye = None;
        self.gi_trees_count = 0;
        self.gi_last_origin = None;
        self.gi_dirty = true;
        self.gi_sync_cd = 0.0;
        self.gi_emissive_cd = 0.0;
        self.gi_last_sun_y = -99.0;
        self.gi_last_lod0_gen = 0;
        self.cached_emissive_lights.clear();
        self.rt_last_origin = None;
        self.last_mirror_plane = None;
        self.rt_pending_dirty = true;
        crate::gi_sync::reset_gi_slice_state();
        self.build.undo_stack.clear();
        self.build.redo_stack.clear();
        self.build.drag_extra_y = 0;
        self.build.paint_held = false;
        self.mining.held = false;
        self.mining.timer = 0.0;
        self.mining.target_center = None;
        self.tree_chop = None;
        self.log_chop = None;
        self.vitals.reset(self.sun_angle);
        self.toasts.clear();
        self.placed_torches.clear();
        self.placed_beds.clear();
        self.placed_doors.clear();
        self.placed_furnaces.clear();
        self.placed_chests.clear();
        self.placed_workbenches.clear();
        self.planted_crops.clear();
        self.leather_vest_equipped = false;
        self.open_station = crate::gameplay_hud::OpenStation::None;
        self.station_hover = None;
        self.projectiles.clear();
        self.area_demolish.cancel();
        self.area_demolish.active = false;
        self.area_demolish.pending_job = None;
        self.eat_state.cancel();
        self.bow_drawing = false;
        self.bow_draw_secs = 0.0;
        self.respawn_pos = None;
        self.wildlife.clear();
        self.sync_campfire_instances();
        self.sync_planted_crop_instances();
        self.minimap.invalidate();
        self.pending_voxel_damages.clear();
        self.standing_tree_bodies.clear();
        if self.game_mode == crate::chat::GameMode::Survival {
            self.inventory = crate::inventory::InventoryState::new_survival();
        }
        self.build.last_paint_pos = None;
        self.build.drag_start = None;
        self.build.drag_start_normal = None;
        self.build.last_placed_box = None;
        self.build.locked_preview = None;
        self.build.blueprint = None;
        self.build.blueprint_active = false;
    }

    /// Nişangahın baktığı araziyi ve statik flora örneklerini (ağaç, kaya/kütük, bitki) 18 m menzilde tarar.
    /// Flora dünya katı yüzeyinden daha yakınsa onun fiziksel küme hedefi döndürülür.
    pub(crate) fn raycast_break_target(
        &self,
    ) -> Option<(DVec3, Vec3, Option<(crate::flora_physics::FloraHitKind, usize)>)> {
        let reach = if self.tool_mode == crate::build_mode::ToolMode::Build {
            18.0
        } else {
            crate::PLAYER_HIT_REACH_M
        };
        self.raycast_break_target_with_reach(reach)
    }

    pub(crate) fn raycast_break_target_with_reach(
        &self,
        max_dist: f64,
    ) -> Option<(DVec3, Vec3, Option<(crate::flora_physics::FloraHitKind, usize)>)> {
        let eye = self.player.eye_position_f64();
        let (cy, sy) = (self.player.yaw.cos() as f64, self.player.yaw.sin() as f64);
        let (cp, sp) = (self.player.pitch.cos() as f64, self.player.pitch.sin() as f64);
        let fwd = DVec3::new(cy * cp, sp, sy * cp).normalize_or_zero();

        let world_hit = self.world.raycast_solid_f64(eye, fwd, max_dist);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _)| (*p - eye).length())
            .unwrap_or(max_dist + 1.0);

        if let Some(fh) = crate::flora_physics::raycast_flora(
            &self.flora_lists[..],
            eye,
            fwd,
            max_dist,
        ) {
            // Fiziksel gövdeye dönüşmüş (kökünden kesilmiş/oyulmuş) ağacın eski statik silindiri
            // ışını gölgelemesin: vuruşlar gerçek dinamik gövde yüzeyine gitmeli.
            let converted_standing_tree = match fh.kind {
                crate::flora_physics::FloraHitKind::Tree(variant) => {
                    let slot = mirugeng_render::flora::SPECIES_TREE_BASE
                        + variant * mirugeng_render::flora::TREE_LOD_COUNT;
                    self.flora_lists
                        .get(slot)
                        .and_then(|list| list.get(fh.inst_idx))
                        .copied()
                        .is_some_and(|inst| {
                            let tp = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                            self.standing_tree_bodies.values().any(|info| {
                                info.variant == variant
                                    && (info.tree_pos - tp).length_squared() < 0.04
                            })
                        })
                }
                _ => false,
            };
            let enabled = match fh.kind {
                crate::flora_physics::FloraHitKind::Tree(_) => self.trees_enabled,
                crate::flora_physics::FloraHitKind::Prop(_) => self.props_enabled,
                crate::flora_physics::FloraHitKind::Plant(_) => self.plants_enabled,
            };
            if !converted_standing_tree && enabled && fh.t <= world_t + 0.02 {
                return Some((fh.pos, fh.normal, Some((fh.kind, fh.inst_idx))));
            }
        }
        world_hit.map(|(hp, hn)| (hp, hn, None))
    }

    /// Nişangahın baktığı yaban hayvanına saldırır; öldürülürse çiğ et düşürür.
    pub(crate) fn try_attack_wildlife(&mut self) -> bool {
        if !self.creatures_enabled {
            return false;
        }
        let eye_f64 = self.player.eye_position_f64();
        let eye = eye_f64.as_vec3();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, dist)) = self.wildlife.raycast_hit(eye, fwd, 4.5) else {
            return false;
        };
        if let Some((hit_pos, _)) = self
            .world
            .raycast_solid_f64(eye_f64, fwd.as_dvec3(), dist as f64)
        {
            if (hit_pos - eye_f64).length() + 0.05 < dist as f64 {
                return false;
            }
        }
        let target_kind = self.wildlife.entity_kind(idx);
        let active_item = self.inventory.active_stack().map(|s| s.item);
        let (damage, armor_deflected, stagger_stun_s) = melee_attack_profile(
            active_item,
            target_kind.is_some_and(crate::wildlife::WildlifeKind::is_crystal_armored),
        );
        self.vm_combo ^= 1;
        self.swing_anim_t = 0.001;
        if armor_deflected {
            self.audio.play(crate::audio::SoundId::HitStone);
            self.toasts.push(
                "KRISTAL ZIRH! DEMIR+ SILAH GEREK",
                mirugeng_render::hud::HUD_CYAN,
            );
        } else {
            self.audio.play(crate::audio::SoundId::HitMarker);
        }
        let kill_result = self.wildlife.damage_entity(idx, damage.max(0) as u8, eye);
        if stagger_stun_s > 0.0 && kill_result.is_none() {
            self.wildlife.stun_entity(idx, stagger_stun_s);
        }
        self.wear_active_tool_in_survival();
        self.trigger_melee_hit_feedback(kill_result.is_some());
        self.menu_dirty = true;
        if let Some((drop_pos, drops)) = kill_result {
            for (di, &(item, count)) in drops.iter().enumerate() {
                let drop_mat = crate::inventory::material_for_item(item);
                let angle = (di as f32) * 2.1 + (idx as f32) * 0.7;
                let pop_vel = Vec3::new(angle.cos() * 1.15, 2.35, angle.sin() * 1.15);
                self.debris.spawn_item_drop_with_delay(
                    drop_pos,
                    Some(pop_vel),
                    drop_mat,
                    item,
                    count,
                    1.0,
                );
            }
            self.menu_dirty = true;
        }
        true
    }

    /// Statik flora örneğini (ağaç, kaya/taş/kütük, bitki) dünyadan söküp fiziksel `DetachedCluster` haline getirir.
    /// Dikili ağacın statik atlas örneklerini (3 LOD) sahneden kaldırır.
    pub(crate) fn remove_static_tree_instances(&mut self, variant: usize, pos_scale: [f32; 4]) {
        let base_slot = mirugeng_render::flora::SPECIES_TREE_BASE
            + variant * mirugeng_render::flora::TREE_LOD_COUNT;
        let mut removed_slots = Vec::with_capacity(mirugeng_render::flora::TREE_LOD_COUNT);
        for lod in 0..mirugeng_render::flora::TREE_LOD_COUNT {
            let sp = base_slot + lod;
            if let Some(list) = self.flora_lists.get_mut(sp) {
                if let Some(pos) = list.iter().position(|inst| inst.pos_scale == pos_scale) {
                    list.remove(pos);
                    removed_slots.push(sp);
                }
            }
        }
        if removed_slots.is_empty() {
            return;
        }
        self.flora_streamer.mark_removed(Vec3::new(
            pos_scale[0],
            pos_scale[1],
            pos_scale[2],
        ));
        self.static_flora_colliders.remove_at(pos_scale);
        if let Some(state) = self.render.as_mut() {
            let mut all_removed = true;
            for sp in removed_slots {
                if !state
                    .pipeline
                    .remove_static_flora_instance(sp, pos_scale)
                {
                    all_removed = false;
                }
            }
            if !all_removed {
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            }
        }
    }

    pub(crate) fn extract_flora_as_cluster(
        &mut self,
        kind: crate::flora_physics::FloraHitKind,
        idx: usize,
        remove_static: bool,
        trunk_only: bool,
    ) -> Option<(
        mirugeng_voxel::editable_world::DetachedCluster,
        crate::audio::SoundId,
        Option<mirugeng_voxel::editable_world::DetachedCluster>,
    )> {
        use crate::flora_physics::{build_plant_cluster, build_prop_cluster, FloraHitKind};
        let mut stump_cluster: Option<mirugeng_voxel::editable_world::DetachedCluster> = None;
        let (cl, sfx, removed_slots, removed_pos_scale) = match kind {
            FloraHitKind::Tree(vi) => {
                let tree_base = mirugeng_render::flora::SPECIES_TREE_BASE;
                let lod_count = mirugeng_render::flora::TREE_LOD_COUNT;
                let base_slot = tree_base + vi * lod_count;
                let inst = self.flora_lists.get(base_slot).and_then(|l| l.get(idx)).copied()?;
                let pos = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                let sc = inst.pos_scale[3];
                let yaw = inst.rot_color[0];
                // Önce voxelle; başarısız olursa CPU listesi/GPU/collider'a dokunma (atomik).
                let cl = if trunk_only {
                    // Doğal tabandaki 8 voksel (0.5 m) kök kütüğü olarak ayrılır; üst gövde devrilir.
                    let (stump, upper) = crate::space_trees::voxelize_tree_trunk_with_stump(
                        vi, pos, sc, yaw, 8,
                    )?;
                    stump_cluster = stump;
                    upper
                } else {
                    crate::space_trees::voxelize_tree_cluster(vi, pos, sc, yaw)?
                };
                let mut slots = Vec::with_capacity(lod_count);
                if remove_static {
                    for lod in 0..lod_count {
                        let sp = base_slot + lod;
                        if let Some(list) = self.flora_lists.get_mut(sp) {
                            if let Some(pos_idx) = list.iter().position(|x| {
                                x.pos_scale[0] == inst.pos_scale[0]
                                    && x.pos_scale[1] == inst.pos_scale[1]
                                    && x.pos_scale[2] == inst.pos_scale[2]
                            }) {
                                list.swap_remove(pos_idx);
                                slots.push(sp);
                            }
                        }
                    }
                }
                (cl, crate::audio::SoundId::HitWood, slots, inst.pos_scale)
            }
            FloraHitKind::Prop(sp) => {
                let inst = self.flora_lists.get(sp).and_then(|l| l.get(idx)).copied()?;
                let pos = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                let sc = inst.pos_scale[3];
                let yaw = inst.rot_color[0];
                let cl = build_prop_cluster(sp, pos, sc, yaw)?;
                if remove_static {
                    if let Some(list) = self.flora_lists.get_mut(sp) {
                        if idx < list.len() {
                            list.swap_remove(idx);
                        }
                    }
                }
                let sfx = if sp >= mirugeng_render::flora::SPECIES_PROP_LOG_BASE {
                    crate::audio::SoundId::HitWood
                } else if (mirugeng_render::flora::SPECIES_PROP_ROCK_BASE
                    ..mirugeng_render::flora::SPECIES_PROP_MUSHROOM_BASE)
                    .contains(&sp)
                {
                    crate::audio::SoundId::HitStone
                } else {
                    crate::audio::SoundId::HitDirt
                };
                (cl, sfx, vec![sp], inst.pos_scale)
            }
            FloraHitKind::Plant(sp) => {
                let inst = self.flora_lists.get(sp).and_then(|l| l.get(idx)).copied()?;
                let pos = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                let cl = build_plant_cluster(sp, pos, inst.pos_scale[3])?;
                if remove_static {
                    if let Some(list) = self.flora_lists.get_mut(sp) {
                        if idx < list.len() {
                            list.swap_remove(idx);
                        }
                    }
                    for (item_id, count) in crate::flora_physics::plant_drop_items(sp, pos) {
                        let _ = self.inventory.add_item(item_id, count);
                    }
                    self.menu_dirty = true;
                }
                (cl, crate::audio::SoundId::HitDirt, vec![sp], inst.pos_scale)
            }
        };
        if remove_static {
            self.flora_streamer.mark_removed(Vec3::new(
                removed_pos_scale[0],
                removed_pos_scale[1],
                removed_pos_scale[2],
            ));
            self.static_flora_colliders.remove_at(removed_pos_scale);
        }
        if remove_static && !removed_slots.is_empty() {
            if let Some(state) = self.render.as_mut() {
            let mut all_removed = !removed_slots.is_empty();
            for sp in removed_slots {
                if !state
                    .pipeline
                    .remove_static_flora_instance(sp, removed_pos_scale)
                {
                    all_removed = false;
                }
            }
            if !all_removed {
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            }
            }
        }
        Some((cl, sfx, stump_cluster))
    }

    #[inline]
    pub(crate) fn active_hotbar_item_idx(&self) -> Option<usize> {
        self.inventory.active_stack().map(|s| s.item)
    }

    /// Kırma temas noktasından (`hit_pos`, `hit_normal`) oyulacak/vurgulanacak kutu/küre merkezini hesaplar.
    pub(crate) fn compute_mining_center(
        hit_pos: DVec3,
        hit_normal: Vec3,
        sz: f32,
        is_tree: bool,
    ) -> DVec3 {
        if is_tree {
            return hit_pos;
        }
        let inset = if sz <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
            mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
        } else {
            sz as f64 * 0.25
        };
        hit_pos - hit_normal.as_dvec3() * inset
    }

    /// Mevcut nişangâhın menzil içinde vurduğu arazi veya düşmüş blok temasını döndürür.
    fn current_mining_aim_hit(&self) -> Option<(DVec3, Vec3, bool)> {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let fwd_d = fwd.as_dvec3();
        let max_dist = crate::PLAYER_HIT_REACH_M;
        let world_hit = self.raycast_break_target_with_reach(max_dist);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _, _)| (*p - eye).length())
            .unwrap_or(max_dist + 1.0);
        if let Some((_, bp, bn, bt)) = self.debris.raycast_resting_body(eye, fwd_d, max_dist) {
            if bt < world_t {
                return Some((bp, bn, false));
            }
        }
        world_hit.map(|(wp, wn, fh)| (wp, wn, fh.is_some()))
    }

    fn lock_mining_target_from_hit(&mut self, hit_pos: DVec3, hit_normal: Vec3, is_tree: bool) {
        let sz = self.mining_carve_size_m();
        self.mining.target_center =
            Some(Self::compute_mining_center(hit_pos, hit_normal, sz, is_tree));
        self.mining.target_half_m = sz * 0.5;
        self.mining.target_sphere = self.carve_sphere_mode;
    }

    /// Sol tuş basılı tutularak kazma başlar:
    /// - Creative modda anında ilk parçayı kırar.
    /// - Survival modda tek tıkla gecikmeli kırma yapmaz; basılı tutulan süre seçili alana (`size_m`)
    ///   ve malzeme sertliğine göre dolduğunda kırar (ağaç/kütük kesimi basılı tutarak anında başlar).
    pub(crate) fn begin_hold_mining(&mut self) {
        if self.debris.has_held_body() || !self.cursor_locked {
            return;
        }
        self.mining.held = true;
        self.mining.timer = 0.0;
        self.mining.hit_fx_timer = 0.0;
        self.mining.target_center = None;
        self.log_chop = None;
        self.mining.last_mat = self.aim_material_hint();
        let size_m = self.mining_carve_size_m();
        if self.game_mode == crate::chat::GameMode::Creative {
            self.mining.interval = crate::mining::effective_hardness_interval(
                self.mining.last_mat,
                self.active_hotbar_item_idx(),
            );
            self.perform_mining_chip();
            self.mining.timer = 0.0;
        } else {
            self.mining.interval = crate::mining::break_duration_s(
                self.mining.last_mat,
                size_m,
                self.active_hotbar_item_idx(),
            );
            // Dikili ağaç veya yerdeki kütüğe bakıyorsa kesim akışını hemen başlat;
            // normal arazi/blokta hedef alanı kilitle ve hafif temas geri bildirimi ver, basılı tutunca kır!
            if !self.try_begin_tree_or_log_chop() {
                if let Some((hp, hn, is_tree)) = self.current_mining_aim_hit() {
                    if !is_tree {
                        self.lock_mining_target_from_hit(hp, hn, false);
                    }
                }
                self.emit_aim_hit_feedback();
            }
        }
    }

    pub(crate) fn stop_hold_mining(&mut self) {
        self.mining.held = false;
        self.mining.timer = 0.0;
        self.mining.hit_fx_timer = 0.0;
        self.mining.target_center = None;
        self.log_chop = None;
        // `tree_chop` bilerek korunur: sol tık bırakılınca yarım kalan ağaç yavaşça iyileşir.
    }

    /// Nişangâhın baktığı arazi/blok noktasında kendi gerçek malzemesiyle hafif vuruş geri bildirimi verir.
    fn emit_aim_hit_feedback(&mut self) {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let fwd_d = fwd.as_dvec3();
        let forward_xz = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let max_dist = crate::PLAYER_HIT_REACH_M;
        let world_hit = self.raycast_break_target_with_reach(max_dist);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _, _)| (*p - eye).length())
            .unwrap_or(max_dist + 1.0);
        if let Some((body_id, body_hit_pos, _, body_t)) =
            self.debris.raycast_resting_body(eye, fwd_d, max_dist)
        {
            if body_t < world_t {
                let mat = self.debris.body_dominant_material(body_id);
                if mat != mirugeng_voxel::material::AIR {
                    self.emit_damage_crack(body_hit_pos.as_vec3(), mat, forward_xz);
                }
                return;
            }
        }
        if let Some((hit_pos, hit_normal, None)) = world_hit {
            let probe = hit_pos - hit_normal.as_dvec3() * (mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.5);
            let mat = self.world.sample_contact_material_f64(probe.x, probe.y, probe.z);
            if mat != mirugeng_voxel::material::AIR && mat != mirugeng_voxel::material::WATER {
                self.emit_damage_crack(hit_pos.as_vec3(), mat, forward_xz);
            }
        }
    }

    /// Survival ilk sol tıkta hedef dikili ağaç veya yerdeki kütükse kesimi başlatır (`true` döner).
    fn try_begin_tree_or_log_chop(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let fwd_d = fwd.as_dvec3();
        let max_dist = crate::PLAYER_HIT_REACH_M;
        let world_hit = self.raycast_break_target_with_reach(max_dist);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _, _)| (*p - eye).length())
            .unwrap_or(max_dist + 1.0);
        if let Some((body_id, _, _, body_t)) =
            self.debris.raycast_resting_body(eye, fwd_d, max_dist)
        {
            if body_t < world_t && self.debris.break_drop_items(body_id) > 0 {
                return self.perform_mining_chip();
            }
        }
        if let Some((_, _, Some((crate::flora_physics::FloraHitKind::Tree(_), _)))) = world_hit {
            return self.perform_mining_chip();
        }
        false
    }

    fn tree_chop_still_exists(&self) -> bool {
        let Some(chop) = self.tree_chop else {
            return false;
        };
        self.flora_lists
            .get(chop.slot)
            .is_some_and(|list| {
                list.iter().any(|inst| {
                    let dx = inst.pos_scale[0] - chop.tree_pos.x;
                    let dy = inst.pos_scale[1] - chop.tree_pos.y;
                    let dz = inst.pos_scale[2] - chop.tree_pos.z;
                    dx * dx + dy * dy + dz * dz < 0.04
                })
            })
    }

    /// Sol tık bırakıldığında yarım kalan ağaç kesimini yavaşça geri sarar.
    fn heal_tree_chop(&mut self, dt: f32) {
        let Some(chop) = self.tree_chop.as_mut() else {
            return;
        };
        chop.hit_age_s = (chop.hit_age_s + dt).min(10.0);
        let heal_rate = crate::mining::TREE_CHOP_TIME_S / crate::mining::TREE_HEAL_TIME_S;
        chop.progress = (chop.progress - dt * heal_rate).max(0.0);
        let beat_s = crate::mining::TREE_CHOP_TIME_S / crate::mining::TREE_CHOP_STEPS as f32;
        let target_beat = (((chop.progress / beat_s).floor() as u8) + 1)
            .min(crate::mining::TREE_CHOP_STEPS);
        chop.beats_done = chop.beats_done.min(target_beat);
        if chop.progress <= 0.0001 {
            self.tree_chop = None;
        }
    }

    /// Sol tuş basılı kaldıkça malzeme sertliğine göre sırayla küçük voxel parçaları koparır.
    pub(crate) fn update_hold_mining(&mut self, dt: f32) {
        // Ağaç iyileşmesi el boşta olsa bile devam eder.
        if self.tree_chop.is_some() {
            if !self.tree_chop_still_exists() {
                self.tree_chop = None;
            } else if !self.mining.held {
                self.heal_tree_chop(dt);
            }
        }
        if !self.mining.held {
            return;
        }
        if !self.cursor_locked
            || self.menu_open
            || self.worlds_panel_open
            || self.inventory.open
            || self.tool_mode != crate::build_mode::ToolMode::DestroyPhysics
            || self.debris.has_held_body()
        {
            self.stop_hold_mining();
            return;
        }
        // Dikili ağaç kesimi: aktif balta varsa 3.0x hızla %10'luk vuruşlarla ilerler.
        if self.tree_chop.is_some() {
            if self.tree_chop_target_valid() {
                let wood_mul = crate::mining::tool_speed_multiplier(
                    self.active_hotbar_item_idx(),
                    mirugeng_voxel::material::WOOD,
                );
                let mut beat_ev: Option<(crate::damage::TreeChopState, u8)> = None;
                let mut fall_state: Option<crate::damage::TreeChopState> = None;
                if let Some(chop) = self.tree_chop.as_mut() {
                    chop.progress += dt * wood_mul;
                    chop.hit_age_s = (chop.hit_age_s + dt).min(10.0);
                    let beat_s = crate::mining::TREE_CHOP_TIME_S
                        / crate::mining::TREE_CHOP_STEPS as f32;
                    let target_beat = (((chop.progress / beat_s).floor() as u8) + 1)
                        .min(crate::mining::TREE_CHOP_STEPS);
                    if target_beat > chop.beats_done {
                        chop.beats_done = target_beat;
                        chop.hit_age_s = 0.0;
                        beat_ev = Some((*chop, target_beat));
                    }
                    if chop.progress >= crate::mining::TREE_CHOP_TIME_S {
                        fall_state = Some(*chop);
                    }
                }
                if let Some((state, beat)) = beat_ev {
                    self.trigger_tree_chop_beat(&state, beat);
                }
                if let Some(state) = fall_state {
                    self.tree_chop = None;
                    let _ = self.fell_tree_now(state);
                    self.mining.held = false;
                    self.mining.timer = 0.0;
                    return;
                }
                return;
            } else {
                // Başka yere nişan alındı: eski ağaç iyileşmeye başlar, normal kazma devam eder.
                self.heal_tree_chop(dt);
            }
        }
        // Yere düşen kütük parçalarında MC tarzı kırma: her parça ayrı süreyle kırılır.
        if self.log_chop.is_some() {
            if !self.log_chop_target_valid() {
                self.log_chop = None;
            } else {
                let wood_mul = crate::mining::tool_speed_multiplier(
                    self.active_hotbar_item_idx(),
                    mirugeng_voxel::material::WOOD,
                );
                let mut beat_ev: Option<(crate::damage::LogChopState, u8)> = None;
                let mut break_state: Option<crate::damage::LogChopState> = None;
                if let Some(chop) = self.log_chop.as_mut() {
                    chop.progress += dt * wood_mul;
                    let beat_s = crate::mining::LOG_CHOP_TIME_S
                        / crate::mining::LOG_CHOP_STEPS as f32;
                    let target_beat = (((chop.progress / beat_s).floor() as u8) + 1)
                        .min(crate::mining::LOG_CHOP_STEPS);
                    if target_beat > chop.beats_done {
                        chop.beats_done = target_beat;
                        beat_ev = Some((*chop, target_beat));
                    }
                    if chop.progress >= crate::mining::LOG_CHOP_TIME_S {
                        break_state = Some(*chop);
                    }
                }
                if let Some((state, beat)) = beat_ev {
                    self.trigger_log_chop_beat(&state, beat);
                }
                if let Some(state) = break_state {
                    self.log_chop = None;
                    self.break_log_piece(state);
                    self.mining.held = false;
                    self.mining.timer = 0.0;
                    return;
                }
                return;
            }
        }
        let cur_mat = self.aim_material_hint();
        let size_m = self.mining_carve_size_m();
        if self.game_mode == crate::chat::GameMode::Survival {
            let Some((hit_pos, hit_normal, is_tree)) = self.current_mining_aim_hit() else {
                // Nişangâh havaya veya menzil dışına çıktı: mevcut kırma ilerlemesini iptal et.
                self.mining.timer = 0.0;
                self.mining.hit_fx_timer = 0.0;
                self.mining.target_center = None;
                return;
            };
            if is_tree {
                self.mining.timer = 0.0;
                self.mining.target_center = None;
                let _ = self.try_begin_tree_or_log_chop();
                return;
            }
            let size_changed = (self.mining.target_half_m - size_m * 0.5).abs() > 0.005
                || self.mining.target_sphere != self.carve_sphere_mode;
            if self.mining.target_center.is_none() {
                self.lock_mining_target_from_hit(hit_pos, hit_normal, false);
                self.mining.timer = 0.0;
                self.mining.hit_fx_timer = 0.0;
            } else if size_changed || !self.mining.is_point_inside_target(hit_pos) {
                // Nişangâh kilitli kırılma sınırının (outline) dışına çıktıysa iptal edip yeni hedefi kilitle.
                self.mining.timer = 0.0;
                self.mining.hit_fx_timer = 0.0;
                self.lock_mining_target_from_hit(hit_pos, hit_normal, false);
            }
        }
        self.mining.interval = if self.game_mode == crate::chat::GameMode::Creative {
            crate::mining::effective_hardness_interval(cur_mat, self.active_hotbar_item_idx())
        } else {
            crate::mining::break_duration_s(cur_mat, size_m, self.active_hotbar_item_idx())
        };
        self.mining.timer += dt;
        self.mining.hit_fx_timer += dt;
        if self.mining.timer >= self.mining.interval {
            self.mining.timer = 0.0;
            self.mining.hit_fx_timer = 0.0;
            self.mining.target_center = None;
            self.perform_mining_chip();
        } else if self.game_mode == crate::chat::GameMode::Survival
            && self.mining.hit_fx_timer >= 0.22
        {
            self.mining.hit_fx_timer = 0.0;
            self.emit_aim_hit_feedback();
        }
    }

    fn log_chop_target_valid(&self) -> bool {
        let Some(chop) = self.log_chop else {
            return false;
        };
        let eye = self.player.eye_position_f64();
        let (cy, sy) = (self.player.yaw.cos() as f64, self.player.yaw.sin() as f64);
        let (cp, sp) = (self.player.pitch.cos() as f64, self.player.pitch.sin() as f64);
        let fwd = DVec3::new(cy * cp, sp, sy * cp).normalize_or_zero();
        let Some((body_id, _, _, _)) =
            self.debris.raycast_resting_body(eye, fwd, crate::PLAYER_HIT_REACH_M)
        else {
            return false;
        };
        body_id == chop.body_id && self.debris.break_drop_items(body_id) > 0
    }

    fn break_log_piece(&mut self, state: crate::damage::LogChopState) {
        let drop_items = self.debris.break_drop_items(state.body_id);
        if drop_items == 0 {
            return;
        }
        let evict_keys = self.debris.remove_body_by_id(state.body_id);
        if let Some(render) = self.render.as_mut() {
            if !evict_keys.is_empty() {
                render.pipeline.evict_chunks(&render.ctx, &evict_keys);
            }
        }
        self.debris.spawn_mining_burst(
            state.hit_point,
            mirugeng_voxel::material::WOOD,
            18,
            Vec3::ZERO,
        );
        let item_idx =
            crate::inventory::item_for_material(mirugeng_voxel::material::WOOD).unwrap_or(2);
        for _ in 0..drop_items {
            self.debris.spawn_item_drop(
                state.hit_point,
                mirugeng_voxel::material::WOOD,
                item_idx,
                1,
            );
        }
        if drop_items >= 2 {
            self.debris.spawn_item_drop(
                state.hit_point,
                mirugeng_voxel::material::RED_FLOWER,
                crate::catalog::ITEM_BERRY,
                1,
            );
        }
        self.audio.play(crate::audio::SoundId::BlockBreak);
        self.menu_dirty = true;
    }

    /// Kesim sırasında nişangâhın hâlâ aynı ağaca (gövdesine/tacına) baktığını doğrular.
    fn tree_chop_target_valid(&self) -> bool {
        let Some(chop) = self.tree_chop else {
            return false;
        };
        let eye = self.player.eye_position_f64();
        let (cy, sy) = (self.player.yaw.cos() as f64, self.player.yaw.sin() as f64);
        let (cp, sp) = (self.player.pitch.cos() as f64, self.player.pitch.sin() as f64);
        let fwd = DVec3::new(cy * cp, sp, sy * cp).normalize_or_zero();
        let Some((_, _, Some((crate::flora_physics::FloraHitKind::Tree(variant), idx)))) =
            self.raycast_break_target_with_reach(crate::PLAYER_HIT_REACH_M)
        else {
            return false;
        };
        if variant != chop.variant {
            return false;
        }
        let slot = mirugeng_render::flora::SPECIES_TREE_BASE
            + variant * mirugeng_render::flora::TREE_LOD_COUNT;
        let Some(inst) = self.flora_lists.get(slot).and_then(|l| l.get(idx)).copied() else {
            return false;
        };
        let dx = inst.pos_scale[0] - chop.tree_pos.x;
        let dy = inst.pos_scale[1] - chop.tree_pos.y;
        let dz = inst.pos_scale[2] - chop.tree_pos.z;
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 >= 0.04 {
            return false;
        }
        // İlk nişan gövdedeydi; aynı ağacın tacına küçük kayma affedilir (yapışkan hedef).
        let _ = (eye, fwd);
        true
    }

    /// Nişan alınan yüzeyin/kütlenin kaba malzeme türünü döndürür (ilk parça boyutu ve aralığı için).
    fn aim_material_hint(&self) -> u8 {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let fwd_d = fwd.as_dvec3();
        let world_hit = self.raycast_break_target_with_reach(crate::PLAYER_HIT_REACH_M);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _, _)| (*p - eye).length())
            .unwrap_or(99.0);
        if let Some((_, _, Some((kind, _)))) = &world_hit {
            return match kind {
                crate::flora_physics::FloraHitKind::Tree(_) => mirugeng_voxel::material::WOOD,
                crate::flora_physics::FloraHitKind::Prop(_) => mirugeng_voxel::material::STONE,
                crate::flora_physics::FloraHitKind::Plant(_) => mirugeng_voxel::material::LEAVES,
            };
        }
        if let Some((_, _, mat, _, bt)) = self.debris.inspect_body_ray(eye, fwd_d, crate::PLAYER_HIT_REACH_M) {
            if bt <= world_t + 0.05 && mat != mirugeng_voxel::material::AIR {
                return mat;
            }
        }
        if let Some((p, n, _)) = world_hit {
            let probe = p - n.as_dvec3() * (mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.5);
            let m = self.world.sample_contact_material_f64(probe.x, probe.y, probe.z);
            if m != mirugeng_voxel::material::AIR && m != mirugeng_voxel::material::WATER {
                return m;
            }
        }
        mirugeng_voxel::material::DIRT
    }

    /// Tek parça kazma tıkı: hedefteki voxel parçalarına hasar verir; parçalar kısa süre sonra
    /// kırılıp yok olur. Dik ağaç gövdesi vurulunca sabit kalır, kökten koparsa fiziksel devrilir.
    fn perform_mining_chip(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (cy, sy) = (self.player.yaw.cos() as f64, self.player.yaw.sin() as f64);
        let (cp, sp) = (self.player.pitch.cos() as f64, self.player.pitch.sin() as f64);
        let fwd = DVec3::new(cy * cp, sp, sy * cp).normalize_or_zero();
        let forward_xz = Vec3::new(fwd.x as f32, 0.0, fwd.z as f32).normalize_or_zero();
        let max_dist = crate::PLAYER_HIT_REACH_M;
        // Aynı ağaçta ilerleme korunur; farklı hedefte eski ağaç iyileşmeye bırakılır.
        let prev_tree_chop = self.tree_chop;
        let prev_log_chop = self.log_chop.take();

        let world_hit = self.raycast_break_target_with_reach(max_dist);
        let world_t = world_hit
            .as_ref()
            .map(|(p, _, _)| (*p - eye).length())
            .unwrap_or(max_dist + 1.0);
        let body_size_m = self.mining_carve_size_m();

        if let Some((body_id, body_hit_pos, body_normal, body_t)) =
            self.debris.raycast_resting_body(eye, fwd, max_dist)
        {
            if body_t < world_t {
                // Kesilip parçalara ayrılmış kütük gövdeleri MC tarzı süreli vuruşla kırılır;
                // kırılınca eşyalar yere düşer. Eski voxel oyma akışına girmez.
                let break_drop = self.debris.break_drop_items(body_id);
                if break_drop > 0 {
                    let hit_point = body_hit_pos.as_vec3();
                    let (mut state, is_new) = match prev_log_chop {
                        Some(mut s) if s.body_id == body_id => {
                            s.hit_point = hit_point;
                            (s, false)
                        }
                        _ => (
                            crate::damage::LogChopState {
                                body_id,
                                hit_point,
                                progress: 0.0,
                                beats_done: 0,
                            },
                            true,
                        ),
                    };
                    if is_new || state.beats_done == 0 {
                        state.progress = 0.0;
                        state.beats_done = 1;
                        self.log_chop = Some(state);
                        self.trigger_log_chop_beat(&state, 1);
                    } else {
                        self.log_chop = Some(state);
                    }
                    let mat = mirugeng_voxel::material::WOOD;
                    self.mining.last_mat = mat;
                    self.mining.interval = crate::mining::effective_hardness_interval(
                        mat,
                        self.active_hotbar_item_idx(),
                    );
                    self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
                    return true;
                }
                if self.debris.is_felled_tree(body_id) {
                    return false;
                }
                let inset = if body_size_m <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
                    mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
                } else {
                    body_size_m as f64 * 0.25
                };
                let center = body_hit_pos - body_normal.as_dvec3() * inset;
                let mat = {
                    let m = self.debris.body_dominant_material(body_id);
                    if m != mirugeng_voxel::material::AIR {
                        m
                    } else {
                        self.mining.last_mat
                    }
                };
                let standing = self.standing_tree_bodies.contains_key(&body_id);
                self.break_body_now(
                    body_id,
                    center.as_vec3(),
                    body_size_m,
                    self.carve_sphere_mode,
                    standing,
                    forward_xz,
                );
                self.mining.last_mat = mat;
                self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
                return true;
            }
        }

        let Some((hit_pos, hit_normal, flora_hit)) = world_hit else {
            return false;
        };

        if let Some((kind, idx)) = flora_hit {
            if let crate::flora_physics::FloraHitKind::Tree(variant) = kind {
                let slot = mirugeng_render::flora::SPECIES_TREE_BASE
                    + variant * mirugeng_render::flora::TREE_LOD_COUNT;
                let Some(inst) = self.flora_lists.get(slot).and_then(|l| l.get(idx)).copied()
                else {
                    return false;
                };
                let tree_pos = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                // Yalnızca gövdeye nişan alınınca kesim başlar; taç/yaprak hedef değildir.
                let crown_start =
                    crate::space_trees::tree_crown_start_y(variant, inst.pos_scale[3]);
                if hit_pos.y - tree_pos.y as f64 > crown_start as f64 {
                    return false;
                }
                let key = crate::damage::tree_chop_key(variant, tree_pos);
                let mat = mirugeng_voxel::material::WOOD;
                let size_m = body_size_m;
                let inset = if size_m <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
                    mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
                } else {
                    size_m as f64 * 0.25
                };
                let hit_center = (hit_pos - hit_normal.as_dvec3() * inset).as_vec3();
                // Devrilme yönü ilk vuruşta oyuncudan ağaca giden yönün tersi olarak kilitlenir.
                let feet = self.player.feet_position_f32();
                let away = Vec3::new(tree_pos.x - feet.x, 0.0, tree_pos.z - feet.z);
                let fall_dir = if away.length_squared() > 0.04 {
                    away.normalize()
                } else if forward_xz.length_squared() > 0.01 {
                    forward_xz
                } else {
                    Vec3::X
                };
                let (mut state, is_new) = match prev_tree_chop {
                    Some(mut s) if s.key == key => {
                        s.slot = slot;
                        s.tree_pos = tree_pos;
                        s.hit_point = hit_center;
                        (s, false)
                    }
                    _ => (
                        crate::damage::TreeChopState {
                            key,
                            variant,
                            slot,
                            tree_pos,
                            fall_dir,
                            hit_point: hit_center,
                            progress: 0.0,
                            beats_done: 0,
                            hit_age_s: 0.0,
                        },
                        true,
                    ),
                };
                if is_new || state.beats_done == 0 {
                    // İlk yumruk küçük bir ilerleme verir (hızlı tıklama spam'i ilerleme kazandırmaz).
                    let beat_s = crate::mining::TREE_CHOP_TIME_S
                        / crate::mining::TREE_CHOP_STEPS as f32;
                    state.progress = beat_s * 0.20;
                    state.beats_done = 1;
                    self.tree_chop = Some(state);
                    self.trigger_tree_chop_beat(&state, 1);
                } else {
                    self.tree_chop = Some(state);
                }
                self.mining.last_mat = mat;
                self.mining.interval = crate::mining::effective_hardness_interval(
                    mat,
                    self.active_hotbar_item_idx(),
                );
                self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
                return true;
            }
            if let Some((cl, sfx, _)) = self.extract_flora_as_cluster(kind, idx, true, false) {
                if matches!(
                    kind,
                    crate::flora_physics::FloraHitKind::Plant(_)
                        | crate::flora_physics::FloraHitKind::Prop(_)
                ) {
                    let origin = Vec3::from_array(cl.origin);
                    let samples: Vec<([f32; 3], u8)> = cl
                        .voxels
                        .iter()
                        .take(24)
                        .map(|(v, m)| {
                            let wp = origin
                                + Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
                                    * mirugeng_voxel::MICRO_VOXEL_M;
                            (wp.to_array(), *m)
                        })
                        .collect();
                    let dom_mat = cl
                        .voxels
                        .first()
                        .map(|&(_, m)| m)
                        .unwrap_or(mirugeng_voxel::material::LEAVES);
                    self.debris.spawn_carve_debris(&samples, hit_pos.as_vec3());
                    self.mining.last_mat = dom_mat;
                    self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
                    self.audio.play(sfx);
                    return true;
                }
                let (cl_origin, sub_chunks, sub_meta) =
                    self.register_cluster_body(cl, false, 0.0);
                let Some(body_id) = self.debris.last_body_id() else {
                    return false;
                };
                // İlk vuruşta ağaç pat diye devrilmez: dik ve sabit bir fiziksel gövdeye dönüşür.
                self.debris.freeze_body_standing(body_id);
                let is_tree = matches!(kind, crate::flora_physics::FloraHitKind::Tree(_));
                let _base_y = if is_tree {
                    let low = self
                        .debris
                        .body_lowest_world_y(body_id)
                        .unwrap_or(cl_origin[1]);
                    low
                } else {
                    cl_origin[1]
                };
                self.upload_cluster_sub_chunks(cl_origin, &sub_chunks, &sub_meta);
                let size_m = body_size_m;
                let inset = if size_m <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
                    mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
                } else {
                    size_m as f64 * 0.25
                };
                let carve_center = hit_pos - hit_normal.as_dvec3() * inset;
                let mat = {
                    let m = self.debris.body_dominant_material(body_id);
                    if m != mirugeng_voxel::material::AIR {
                        m
                    } else {
                        self.mining.last_mat
                    }
                };
                self.break_body_now(
                    body_id,
                    carve_center.as_vec3(),
                    size_m,
                    self.carve_sphere_mode,
                    is_tree,
                    forward_xz,
                );
                self.mining.last_mat = mat;
                self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
                self.audio.play(sfx);
                return true;
            }
            return false;
        }

        // Arazi: nişan alınan güncel malzemenin sertliğine göre küçük bir voxel parçası hasar alır.
        let probe = hit_pos - hit_normal.as_dvec3() * (mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.5);
        let target_mat = self
            .world
            .sample_contact_material_f64(probe.x, probe.y, probe.z);
        let size_mat = if target_mat != mirugeng_voxel::material::AIR
            && target_mat != mirugeng_voxel::material::WATER
        {
            target_mat
        } else {
            self.mining.last_mat
        };
        let size_m = self.mining_carve_size_m();
        let inset = if size_m <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
            mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
        } else {
            size_m as f64 * 0.25
        };
        let center = hit_pos - hit_normal.as_dvec3() * inset;
        self.break_terrain_now(center, size_m, self.carve_sphere_mode, forward_xz);
        self.mining.last_mat = size_mat;
        self.mining.interval = crate::mining::effective_hardness_interval(
            size_mat,
            self.active_hotbar_item_idx(),
        );
        self.mining.chip_count = self.mining.chip_count.wrapping_add(1);
        true
    }

    pub(crate) fn material_hit_sfx(&self, mat: u8) -> crate::audio::SoundId {
        if mirugeng_voxel::material::is_wood(mat) {
            crate::audio::SoundId::HitWood
        } else if matches!(
            mat,
            mirugeng_voxel::material::STONE
                | mirugeng_voxel::material::MOSS_STONE
                | mirugeng_voxel::material::BASALT
                | mirugeng_voxel::material::RED_SANDSTONE
                | mirugeng_voxel::material::PACKED_ICE
                | mirugeng_voxel::material::CRYSTAL
                | mirugeng_voxel::material::PRISM
        ) {
            crate::audio::SoundId::HitStone
        } else {
            crate::audio::SoundId::HitDirt
        }
    }

    /// Sağ tık Gravity Gun:
    /// 1) Elde blok varsa bırakır.
    /// 2) Yere düşmüş/bırakılmış bir bloğa bakıyorsa o bloğu BÜTÜN halde tekrar alır.
    /// 3) Ağaç, taş/kaya/kütük veya bitkiye bakıyorsa fiziksel voksele çevirip bütün halde alır.
    /// 4) Aksi halde seçili küre/kutu boyutunu araziden koparıp önünde taşır!
    pub(crate) fn perform_gravity_grab_or_drop(&mut self) {
        if self.debris.release_held_body() {
            return;
        }
        let eye_f64 = self.player.eye_position_f64();
        let eye_f32 = eye_f64.as_vec3();
        let (forward, _, _) = self.player.basis();
        if self.debris.grab_resting_body(eye_f32, forward, 18.0) {
            self.audio.play(crate::audio::SoundId::HitStone);
            return;
        }
        let (hit_pos, hit_normal) = match self.raycast_break_target_with_reach(18.0) {
            Some((hp, _, Some((kind, idx)))) => {
                if self.game_mode == crate::chat::GameMode::Survival
                    && matches!(kind, crate::flora_physics::FloraHitKind::Tree(_))
                {
                    self.chat.push_line(
                        "DIKILI AGAC GRAVITY ILE SOKULMEZ - SOL TIKLA KES",
                        crate::chat::ChatLineKind::Info,
                    );
                    self.chat.show_timer = self.chat.show_timer.max(2.0);
                    return;
                }
                if matches!(
                    kind,
                    crate::flora_physics::FloraHitKind::Prop(_)
                        | crate::flora_physics::FloraHitKind::Plant(_)
                ) {
                    return;
                }
                if let Some((cl, sfx, _)) = self.extract_flora_as_cluster(kind, idx, true, false) {
                    let hit_dist = (hp - eye_f64).length() as f32;
                    let desired = (cl.span_m * 0.75 + 2.4).clamp(2.4, 9.5);
                    let hold_dist = desired.min((hit_dist - cl.span_m * 0.45).max(1.5));
                    self.spawn_rigid_cluster_on_gpu(cl, true, hold_dist);
                    self.audio.play(sfx);
                    return;
                }
                let Some((hp, hn)) =
                    self.world
                        .raycast_solid_f64(eye_f64, forward.as_dvec3(), 18.0)
                else {
                    return;
                };
                (hp, hn)
            }
            Some((hp, hn, None)) => (hp, hn),
            None => return,
        };
        // Survival'da Gravity Gun nesneleri taşır; arazi parçası sökmez.
        if self.game_mode == crate::chat::GameMode::Survival {
            return;
        }
        let size_m = self.carve_size_m();
        let inset = if size_m <= mirugeng_voxel::MICRO_VOXEL_M * 1.1 {
            mirugeng_voxel::MICRO_VOXEL_M as f64 * 0.45
        } else {
            size_m as f64 * 0.35
        };
        let center = hit_pos - hit_normal.as_dvec3() * inset;
        let (res, pending_grab) =
            self.world
                .extract_cluster_async_f64(center, size_m, self.carve_sphere_mode);
        if res.carved_voxels == 0 {
            return;
        }
        self.apply_carve_result(res, center.as_vec3());
        if let Some(p) = pending_grab {
            let hit_dist = (hit_pos - eye_f64).length() as f32;
            let desired = (p.span_m * 1.15 + 2.2).clamp(2.4, 7.5);
            let hold_dist = desired.min((hit_dist - p.span_m * 0.55).max(1.5));
            let job_id = self.next_cluster_job_id;
            self.next_cluster_job_id = self.next_cluster_job_id.wrapping_add(1).max(1);
            let origin = p.origin;
            let voxels = p.voxels.clone();
            self.pending_cluster_extracts.insert(job_id, (p, hold_dist));
            self.world.enqueue_cluster_submesh(job_id, origin, voxels);
        }
    }

    /// Küme gövdesini fiziğe kaydeder ve taşma varsa eski gövdeleri GPU'dan siler; henüz GPU'ya yüklemez.
    pub(crate) fn register_cluster_body(
        &mut self,
        cl: mirugeng_voxel::editable_world::DetachedCluster,
        held: bool,
        hold_dist: f32,
    ) -> (
        [f32; 3],
        Vec<([f32; 3], f32, mirugeng_voxel::GreedyChunkMesh)>,
        Vec<((u8, i32, i32, i32), Vec3, f32)>,
    ) {
        let mut sub_meta = Vec::with_capacity(cl.sub_chunks.len());
        for &(off, sp, _) in &cl.sub_chunks {
            let k = self.debris.alloc_sub_key();
            sub_meta.push((k, Vec3::from_array(off), sp));
        }
        let overflow_evict = self.debris.register_falling_body(
            cl.origin,
            cl.size_m,
            sub_meta.clone(),
            cl.voxel_count,
            cl.dominant_material,
            cl.voxels,
            cl.sample_offsets,
            held,
            hold_dist,
        );
        if !overflow_evict.is_empty() {
            if let Some(state) = self.render.as_mut() {
                state.pipeline.evict_chunks(&state.ctx, &overflow_evict);
            }
        }
        (cl.origin, cl.sub_chunks, sub_meta)
    }

    /// Kayıtlı kümenin alt-chunk meshlerini GPU dinamik havuzuna yükler.
    pub(crate) fn upload_cluster_sub_chunks(
        &mut self,
        cl_origin: [f32; 3],
        sub_chunks: &[([f32; 3], f32, mirugeng_voxel::GreedyChunkMesh)],
        sub_meta: &[((u8, i32, i32, i32), Vec3, f32)],
    ) {
        let Some(state) = self.render.as_mut() else {
            return;
        };
        let mut uploads = Vec::with_capacity(sub_chunks.len());
        for ((off, _, mesh), &(key, _, _)) in sub_chunks.iter().zip(sub_meta) {
            if mesh.is_empty() {
                continue;
            }
            let origin = [
                cl_origin[0] + off[0],
                cl_origin[1] + off[1],
                cl_origin[2] + off[2],
            ];
            uploads.push(DynamicChunkUpload {
                key,
                origin,
                voxel_m: mirugeng_voxel::MICRO_VOXEL_M,
                aabb_min: [
                    origin[0] + mesh.local_aabb_min[0],
                    origin[1] + mesh.local_aabb_min[1],
                    origin[2] + mesh.local_aabb_min[2],
                ],
                aabb_max: [
                    origin[0] + mesh.local_aabb_max[0],
                    origin[1] + mesh.local_aabb_max[1],
                    origin[2] + mesh.local_aabb_max[2],
                ],
                vertex_bytes: bytemuck::cast_slice(&mesh.vertices),
                index_bytes: bytemuck::cast_slice(&mesh.indices),
                index_count: mesh.indices.len() as u32,
                dir_index_counts: mesh.dir_index_counts,
                water_vertex_bytes: bytemuck::cast_slice(&mesh.water_vertices),
                water_index_bytes: bytemuck::cast_slice(&mesh.water_indices),
                water_index_count: mesh.water_indices.len() as u32,
                voxel_count: (mesh.naive_quad_count / 6).max(1),
            });
        }
        if !uploads.is_empty() {
            if let Err(e) = state.pipeline.update_dynamic_chunks(&state.ctx, &uploads) {
                eprintln!("[Mirugeng] Kati kutle chunk yukleme hatasi: {e}");
            }
        }
    }

    /// Çoklu alt-chunk destekli katı voksel kütlesini GPU dinamik havuzuna yükler ve fiziğe kaydeder.
    fn spawn_rigid_cluster_on_gpu(
        &mut self,
        cl: mirugeng_voxel::editable_world::DetachedCluster,
        held: bool,
        hold_dist: f32,
    ) {
        let (cl_origin, sub_chunks, sub_meta) = self.register_cluster_body(cl, held, hold_dist);
        self.upload_cluster_sub_chunks(cl_origin, &sub_chunks, &sub_meta);
    }

    /// Çarpma veya sürtünme sonrası kendini aşındıran bloğu yeni konumuyla yeniden greedy-mesh edip GPU'ya yükler.
    pub(crate) fn remesh_settled_body(
        &mut self,
        body_id: i32,
        new_origin: Vec3,
        keep_held: bool,
        upload_gpu: bool,
    ) {
        let Some((_, vox_slice)) = self.debris.body_voxels(body_id) else {
            return;
        };
        let tex_shift = self.debris.body_tex_shift(body_id);
        let (rot_quat, com_local) = self.debris.body_rot_and_com(body_id);
        let sub_meshes =
            mirugeng_voxel::editable_world::build_cluster_sub_meshes(vox_slice, new_origin.y);
        let mut new_meta = Vec::with_capacity(sub_meshes.len());
        for &(off, sp, _) in &sub_meshes {
            let k = self.debris.alloc_sub_key();
            new_meta.push((k, Vec3::from_array(off), sp));
        }
        let old_keys = self
            .debris
            .apply_remeshed_body(body_id, new_origin, new_meta.clone(), keep_held);
        if !old_keys.is_empty() {
            if let Some(state) = self.render.as_mut() {
                state.pipeline.evict_chunks(&state.ctx, &old_keys);
            }
        }
        if upload_gpu {
            self.upload_body_sub_meshes(
                new_origin,
                mirugeng_voxel::MICRO_VOXEL_M,
                tex_shift,
                rot_quat,
                com_local,
                &sub_meshes,
                &new_meta,
            );
        }
    }

    /// Uzaktaki durgun fizik parçalarını kare başına en fazla 1 adet olmak üzere LOD1/LOD2'ye düşürür (veya yaklaşınca LOD0'a döndürür).
    pub(crate) fn update_distant_phys_lod(&mut self, eye: Vec3) {
        let Some((body_id, target_lod, origin, old_keys)) =
            self.debris.take_distant_lod_update(eye)
        else {
            return;
        };
        let Some((_, vox_slice)) = self.debris.body_voxels(body_id) else {
            return;
        };
        let tex_shift = self.debris.body_tex_shift(body_id);
        let (rot_quat, com_local) = self.debris.body_rot_and_com(body_id);
        let sub_meshes = mirugeng_voxel::editable_world::build_cluster_sub_meshes_lod(
            vox_slice,
            origin.y,
            target_lod,
        );
        let mut new_meta = Vec::with_capacity(sub_meshes.len());
        for &(off, sp, _) in &sub_meshes {
            let base_k = self.debris.alloc_sub_key();
            let k = (target_lod, base_k.1, base_k.2, base_k.3);
            new_meta.push((k, Vec3::from_array(off), sp));
        }
        if let Some(state) = self.render.as_mut() {
            if !old_keys.is_empty() {
                state.pipeline.evict_chunks(&state.ctx, &old_keys);
            }
        }
        self.debris
            .apply_remeshed_body_lod(body_id, target_lod, new_meta.clone());
        let vox_m = mirugeng_voxel::MICRO_VOXEL_M * ((1u16 << target_lod.min(2)) as f32);
        self.upload_body_sub_meshes(
            origin,
            vox_m,
            tex_shift,
            rot_quat,
            com_local,
            &sub_meshes,
            &new_meta,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_body_sub_meshes(
        &mut self,
        origin_base: Vec3,
        voxel_m: f32,
        tex_shift: [u16; 3],
        rot_quat: [f32; 4],
        com_local: Vec3,
        sub_meshes: &[([f32; 3], f32, GreedyChunkMesh)],
        new_meta: &[((u8, i32, i32, i32), Vec3, f32)],
    ) {
        if let Some(state) = self.render.as_mut() {
            let rot = glam::Quat::from_array(rot_quat);
            let mut uploads = Vec::with_capacity(sub_meshes.len());
            for ((off, _, mesh), &(key, _, _)) in sub_meshes.iter().zip(new_meta) {
                if mesh.is_empty() {
                    continue;
                }
                let origin = [
                    origin_base.x + off[0],
                    origin_base.y + off[1],
                    origin_base.z + off[2],
                ];
                let pivot = [
                    com_local.x - off[0],
                    com_local.y - off[1],
                    com_local.z - off[2],
                ];
                let origin_v = Vec3::from_array(origin);
                let pivot_v = Vec3::from_array(pivot);
                let lmin = Vec3::from_array(mesh.local_aabb_min);
                let lmax = Vec3::from_array(mesh.local_aabb_max);
                let mut wmin = Vec3::splat(f32::MAX);
                let mut wmax = Vec3::splat(f32::MIN);
                for sx in [lmin.x, lmax.x] {
                    for sy in [lmin.y, lmax.y] {
                        for sz in [lmin.z, lmax.z] {
                            let wp = origin_v + pivot_v + rot * (Vec3::new(sx, sy, sz) - pivot_v);
                            wmin = wmin.min(wp);
                            wmax = wmax.max(wp);
                        }
                    }
                }
                uploads.push(DynamicChunkUpload {
                    key,
                    origin,
                    voxel_m,
                    aabb_min: wmin.to_array(),
                    aabb_max: wmax.to_array(),
                    vertex_bytes: bytemuck::cast_slice(&mesh.vertices),
                    index_bytes: bytemuck::cast_slice(&mesh.indices),
                    index_count: mesh.indices.len() as u32,
                    dir_index_counts: mesh.dir_index_counts,
                    water_vertex_bytes: bytemuck::cast_slice(&mesh.water_vertices),
                    water_index_bytes: bytemuck::cast_slice(&mesh.water_indices),
                    water_index_count: mesh.water_indices.len() as u32,
                    voxel_count: (mesh.naive_quad_count / 6).max(1),
                });
                state.pipeline.set_dynamic_chunk_tex_shift(key, tex_shift);
                state.pipeline.set_dynamic_chunk_transform(
                    key,
                    origin,
                    wmin.to_array(),
                    wmax.to_array(),
                    rot_quat,
                    pivot,
                );
            }
            if !uploads.is_empty() {
                if let Err(e) = state.pipeline.update_dynamic_chunks(&state.ctx, &uploads) {
                    eprintln!("[Mirugeng] Asinmis kutle yeniden yukleme hatasi: {e}");
                }
            }
        }
    }

    /// Yüksek hızda çarpma sonrası 2..3 parçaya bölünen katı alt-kütleyi GPU'ya yükler ve fizikle fırlatır.
    pub(crate) fn spawn_shatter_shard(
        &mut self,
        origin: Vec3,
        size_m: Vec3,
        voxels: Vec<([u16; 3], u8)>,
        rot: glam::Quat,
        init_vel: Vec3,
        fracture_gen: u8,
        drop_items: u16,
    ) {
        if voxels.len() < 24 {
            return;
        }
        let sub_meshes =
            mirugeng_voxel::editable_world::build_cluster_sub_meshes(&voxels, origin.y);
        let mut sub_meta = Vec::with_capacity(sub_meshes.len());
        for &(off, sp, _) in &sub_meshes {
            let k = self.debris.alloc_sub_key();
            sub_meta.push((k, Vec3::from_array(off), sp));
        }
        let vox_len = voxels.len();
        let dom_mat = voxels.first().map(|v| v.1).unwrap_or(mirugeng_voxel::material::DIRT);
        let overflow_evict = self.debris.register_falling_body_with_vel(
            origin.to_array(),
            size_m.to_array(),
            sub_meta.clone(),
            vox_len,
            dom_mat,
            voxels,
            Vec::new(),
            false,
            3.0,
            init_vel,
            fracture_gen,
            rot,
        );
        let new_body_id = self.debris.last_body_id();
        if drop_items > 0 {
            if let Some(id) = new_body_id {
                self.debris.set_break_drop_items(id, drop_items);
            }
        }
        let new_com = new_body_id
            .map(|id| self.debris.body_rot_and_com(id).1)
            .unwrap_or(Vec3::ZERO);
        if let Some(state) = self.render.as_mut() {
            if !overflow_evict.is_empty() {
                state.pipeline.evict_chunks(&state.ctx, &overflow_evict);
            }
            let rot_quat = rot.to_array();
            let mut uploads = Vec::with_capacity(sub_meshes.len());
            for ((off, _, mesh), &(key, _, _)) in sub_meshes.iter().zip(&sub_meta) {
                if mesh.is_empty() {
                    continue;
                }
                let o = [origin.x + off[0], origin.y + off[1], origin.z + off[2]];
                let origin_v = Vec3::from_array(o);
                let pivot_v = new_com - Vec3::from_array(*off);
                let lmin = Vec3::from_array(mesh.local_aabb_min);
                let lmax = Vec3::from_array(mesh.local_aabb_max);
                let mut wmin = Vec3::splat(f32::MAX);
                let mut wmax = Vec3::splat(f32::MIN);
                for sx in [lmin.x, lmax.x] {
                    for sy in [lmin.y, lmax.y] {
                        for sz in [lmin.z, lmax.z] {
                            let wp = origin_v + pivot_v + rot * (Vec3::new(sx, sy, sz) - pivot_v);
                            wmin = wmin.min(wp);
                            wmax = wmax.max(wp);
                        }
                    }
                }
                uploads.push(DynamicChunkUpload {
                    key,
                    origin: o,
                    voxel_m: mirugeng_voxel::MICRO_VOXEL_M,
                    aabb_min: wmin.to_array(),
                    aabb_max: wmax.to_array(),
                    vertex_bytes: bytemuck::cast_slice(&mesh.vertices),
                    index_bytes: bytemuck::cast_slice(&mesh.indices),
                    index_count: mesh.indices.len() as u32,
                    dir_index_counts: mesh.dir_index_counts,
                    water_vertex_bytes: bytemuck::cast_slice(&mesh.water_vertices),
                    water_index_bytes: bytemuck::cast_slice(&mesh.water_indices),
                    water_index_count: mesh.water_indices.len() as u32,
                    voxel_count: (mesh.naive_quad_count / 6).max(1),
                });
                state.pipeline.set_dynamic_chunk_tex_shift(key, [0, 0, 0]);
                state.pipeline.set_dynamic_chunk_transform(
                    key,
                    o,
                    wmin.to_array(),
                    wmax.to_array(),
                    rot_quat,
                    pivot_v.to_array(),
                );
            }
            if !uploads.is_empty() {
                if let Err(e) = state.pipeline.update_dynamic_chunks(&state.ctx, &uploads) {
                    eprintln!("[Mirugeng] Parcalanan blok parcasi yukleme hatasi: {e}");
                }
            }
        }
    }

    /// Taneli moloz yığılması (`deposit_granular_pile_f64`) sonrası kirlenen dünya chunk'larını
    /// tekilleştirilmiş GPU yükleme kuyruğuna ve kaba LOD / GI senkronuna aktarır.
    pub(crate) fn upload_dirty_world_chunks(
        &mut self,
        dirty: Vec<((u8, i32, i32, i32), [f32; 3], mirugeng_voxel::GreedyChunkMesh)>,
    ) {
        if dirty.is_empty() {
            return;
        }
        let dirty_lod0: Vec<(i32, i32, i32)> = dirty
            .iter()
            .filter(|(k, _, _)| k.0 == 0)
            .map(|(k, _, _)| (k.1, k.2, k.3))
            .collect();
        if !dirty_lod0.is_empty() {
            self.streamer.invalidate_mesh_cache_for_lod0(&dirty_lod0);
            self.streamer.mark_edited_lod0_loaded(&dirty_lod0);
            for ckey in dirty_lod0 {
                self.pending_coarse_lod0.insert(ckey);
            }
            if self.coarse_remesh_timer <= 0.0 {
                self.coarse_remesh_timer = 0.45;
            }
        }
        self.gi_dirty = true;
        for (key, origin, mesh) in dirty {
            self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
        }
    }

    /// Sol tık (elde kütle varken): Gravity Gun ile tutulan kütleyi ileri fırlatır!
    pub(crate) fn perform_gravity_throw(&mut self) {
        let (forward, _, _) = self.player.basis();
        if self.debris.throw_held_body(forward) {
            self.vm_throw_t = 1.0;
            self.audio.play(crate::audio::SoundId::HitStone);
        }
    }

    /// Kazı veya düşen kütle çarpması sonucunu GPU chunk'larına, 6.25 cm enkaz parçacıklarına
    /// ve katı düşen voksel gövdelerine aktarır.
    pub(crate) fn apply_carve_result(
        &mut self,
        res: mirugeng_voxel::editable_world::CarveResult,
        center: Vec3,
    ) {
        let (aabb_min, aabb_max) =
            if res.carved_voxels > 0 && res.carved_voxels <= res.debris_samples.len() {
                let mut bmin = Vec3::splat(f32::MAX);
                let mut bmax = Vec3::splat(f32::MIN);
                for &(p, _) in &res.debris_samples {
                    let pv = Vec3::from_array(p);
                    bmin = bmin.min(pv);
                    bmax = bmax.max(pv);
                }
                let pad = mirugeng_voxel::MICRO_VOXEL_M * 2.0 + 0.15;
                (
                    (bmin - Vec3::splat(pad)).as_dvec3(),
                    (bmax + Vec3::splat(pad)).as_dvec3(),
                )
            } else {
                (
                    (center - Vec3::splat(2.5)).as_dvec3(),
                    (center + Vec3::splat(2.5)).as_dvec3(),
                )
            };
        self.apply_carve_result_with_bounds(res, center, aabb_min, aabb_max);
    }

    pub(crate) fn apply_carve_result_with_bounds(
        &mut self,
        res: mirugeng_voxel::editable_world::CarveResult,
        center: Vec3,
        aabb_min: DVec3,
        aabb_max: DVec3,
    ) {
        if res.carved_voxels > 0 || !res.dirty_chunks.is_empty() || !res.detached_clusters.is_empty()
        {
            self.gi_dirty = true;
        }
        if res.carved_voxels > 0 {
            let water_rad = ((aabb_max - aabb_min).length() as f32 * 0.5).max(2.2);
            // #15 SWE ıslak kontrolünü bir kez hesaplayıp hem su akışı hem terrain sync için yeniden kullan.
            let swe_ctx = self.swe_grid.as_ref().map(|grid| {
                let (gx, gz) = grid.world_to_cell(center);
                let rad_c = 10i32;
                let mut near_wet = false;
                'wet_check: for dz in -rad_c..=rad_c {
                    for dx in -rad_c..=rad_c {
                        if grid
                            .get_cell(gx + dx, gz + dz)
                            .is_some_and(|c| c.water_depth > 0.005)
                        {
                            near_wet = true;
                            break 'wet_check;
                        }
                    }
                }
                (gx, gz, rad_c, near_wet)
            });
            let swe_near_wet = swe_ctx.is_some_and(|(_, _, _, w)| w);
            // #5 Kuru karada kazı yaparken 200k+ voksel tarayan `seed_water_flow_near` ve
            // tüm `water_levels` tablosunu tarayan `drain_unsupported_sources_near` çağrılarını atla.
            let tracked_water = self.world.tracked_water_cell_count() > 0;
            let has_water_near = if swe_near_wet {
                true
            } else {
                let seed = self.world.seed();
                let pr = water_rad.min(3.0);
                let center_water_y = mirugeng_voxel::terrain_noise::sample_local_water_y_m(
                    center.x,
                    center.z,
                    seed,
                )
                .max(mirugeng_voxel::LANDSCAPE_WATER_Y_M);
                let mut local_water_y = center_water_y;
                for (ox, oz) in [(pr, 0.0), (-pr, 0.0), (0.0, pr), (0.0, -pr)] {
                    local_water_y = local_water_y.max(
                        mirugeng_voxel::terrain_noise::sample_local_water_y_m(
                            center.x + ox,
                            center.z + oz,
                            seed,
                        ),
                    );
                }
                let natural_water_band = aabb_min.y <= local_water_y as f64 + 1.5;
                let mut found_voxel_water = false;
                if natural_water_band {
                    found_voxel_water = probe_natural_water_surface(
                        center,
                        aabb_min.y as f32,
                        water_rad,
                        center_water_y,
                        local_water_y,
                        |p| self.world.is_water_at(p),
                    );
                }
                if !found_voxel_water && tracked_water {
                    // Kova/akış suyu varsa kırılan yüzeylere doğrudan komşu vokselleri hızlıca yokla.
                    let vox = mirugeng_voxel::MICRO_VOXEL_M;
                    'bucket_probe: for &(sp, _) in &res.debris_samples {
                        let p = Vec3::from_array(sp);
                        for off in [
                            Vec3::new(vox, 0.0, 0.0),
                            Vec3::new(-vox, 0.0, 0.0),
                            Vec3::new(0.0, vox, 0.0),
                            Vec3::new(0.0, -vox, 0.0),
                            Vec3::new(0.0, 0.0, vox),
                            Vec3::new(0.0, 0.0, -vox),
                        ] {
                            if self.world.is_water_at(p + off) {
                                found_voxel_water = true;
                                break 'bucket_probe;
                            }
                        }
                    }
                    if !found_voxel_water {
                        for d in [vox, vox * 2.0, 0.25] {
                            for off in [
                                Vec3::new(d, 0.0, 0.0),
                                Vec3::new(-d, 0.0, 0.0),
                                Vec3::new(0.0, d, 0.0),
                                Vec3::new(0.0, -d, 0.0),
                                Vec3::new(0.0, 0.0, d),
                                Vec3::new(0.0, 0.0, -d),
                            ] {
                                if self.world.is_water_at(center + off) {
                                    found_voxel_water = true;
                                    break;
                                }
                            }
                            if found_voxel_water {
                                break;
                            }
                        }
                    }
                }
                found_voxel_water
            };
            if has_water_near {
                if tracked_water {
                    self.world.drain_unsupported_sources_near(center, water_rad);
                }
                self.world.seed_water_flow_near(center, water_rad);
            }
            // #11 Desteksiz kalan bitki/çimen/nesneleri kır ve eşyalarını düşür
            let unsupported = crate::flora_physics::collect_unsupported_flora_in_aabb(
                &self.flora_lists[..],
                aabb_min,
                aabb_max,
                |p| self.world.is_solid_at_f64(p),
            );
            if !unsupported.is_empty() {
                let mut touched = false;
                for (sp, ps) in unsupported {
                    if let Some(list) = self.flora_lists.get_mut(sp) {
                        if let Some(i) = list.iter().position(|inst| {
                            (inst.pos_scale[0] - ps[0]).abs() < 0.05
                                && (inst.pos_scale[1] - ps[1]).abs() < 0.05
                                && (inst.pos_scale[2] - ps[2]).abs() < 0.05
                        }) {
                            list.swap_remove(i);
                            touched = true;
                        }
                    }
                    let wp = Vec3::new(ps[0], ps[1], ps[2]);
                    self.flora_streamer.mark_removed(wp);
                    self.static_flora_colliders.remove_at(ps);
                    if let Some(state) = self.render.as_mut() {
                        state.pipeline.remove_static_flora_instance(sp, ps);
                    }
                    let drops = if sp < mirugeng_render::flora::SPECIES_PROP_BASE
                        || sp >= mirugeng_render::flora::SPECIES_CREATURE_BASE
                    {
                        crate::flora_physics::plant_drop_items(sp, wp)
                    } else {
                        crate::flora_physics::prop_drop_items(sp, wp)
                    };
                    for (item_id, count) in drops {
                        let _ = self.inventory.add_item(item_id, count);
                    }
                }
                if touched {
                    self.menu_dirty = true;
                }
            }
            // #15 SWE sync'i sadece ıslak alan yakınında çalıştır + konsol spam'ini sustur
            if let (Some((gx, gz, rad_c, true)), Some(grid)) = (swe_ctx, self.swe_grid.as_mut()) {
                let cvy = (center.y / mirugeng_voxel::MICRO_VOXEL_M).floor() as i32;
                let y0 = (cvy - 16).max(16);
                let y1 = cvy + 16;
                grid.sync_terrain_aabb_world(
                    &self.world,
                    gx - rad_c,
                    gx + rad_c,
                    gz - rad_c,
                    gz + rad_c,
                    y0,
                    y1,
                );
                self.swe_baked_after_sleep = false;
                grid.wake();
            }
        }
        self.debris.spawn_carve_debris(&res.debris_samples, center);
        if !res.detached_voxels.is_empty() {
            self.debris.spawn_falling_cluster(&res.detached_voxels);
        }
        if !res.dirty_chunks.is_empty() {
            let mut dirty_lod0: Vec<(i32, i32, i32)> = Vec::new();
            for (key, origin, mesh) in res.dirty_chunks {
                if key.0 == 0 {
                    self.pending_coarse_lod0.insert((key.1, key.2, key.3));
                    dirty_lod0.push((key.1, key.2, key.3));
                }
                self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
            }
            if !dirty_lod0.is_empty() {
                self.streamer.invalidate_mesh_cache_for_lod0(&dirty_lod0);
                self.streamer.mark_edited_lod0_loaded(&dirty_lod0);
            }
            if !self.pending_coarse_lod0.is_empty() {
                self.coarse_remesh_timer = 0.45;
            }
        }
        for cl in res.detached_clusters {
            self.spawn_rigid_cluster_on_gpu(cl, false, 3.5);
        }
        let sfx = if matches!(
            res.dominant_material,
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

    /// Kesilen ağacın kök kütüğünü statik dünya voksellerine işler (fizik gövdesi oluşturmaz).
    pub(crate) fn stamp_stump_into_world(
        &mut self,
        cluster: mirugeng_voxel::editable_world::DetachedCluster,
    ) {
        let origin = Vec3::from_array(cluster.origin);
        let stump_center = origin + Vec3::from_array(cluster.size_m) * 0.5;
        let (dirty_chunks, _chipped) =
            self.world.stamp_cluster_f64(origin, &cluster.voxels, 0.0);
        // Kök kütüğü oyuncunun ayaklarının içine basıldıysa karakteri kütük üstüne/dışına çıkar
        if !self.player.fly_mode {
            for _ in 0..8 {
                let feet = self.player.feet_pos;
                let stuck = self.world.is_solid_at_f64(feet + DVec3::Y * 0.15)
                    || self.world.is_solid_at_f64(feet + DVec3::Y * 0.50);
                if !stuck {
                    break;
                }
                let mut dx = feet.x - stump_center.x as f64;
                let mut dz = feet.z - stump_center.z as f64;
                let len = (dx * dx + dz * dz).sqrt();
                if len > 0.05 {
                    dx /= len;
                    dz /= len;
                    self.player.feet_pos.x += dx * 0.14;
                    self.player.feet_pos.z += dz * 0.14;
                }
                self.player.feet_pos.y += 0.12;
            }
        }
        self.gi_dirty = true;
        if dirty_chunks.is_empty() {
            return;
        }
        let mut dirty_lod0: Vec<(i32, i32, i32)> = Vec::new();
        for (key, origin, mesh) in dirty_chunks {
            if key.0 == 0 {
                self.pending_coarse_lod0.insert((key.1, key.2, key.3));
                dirty_lod0.push((key.1, key.2, key.3));
            }
            self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
        }
        if !dirty_lod0.is_empty() {
            self.streamer.invalidate_mesh_cache_for_lod0(&dirty_lod0);
            self.streamer.mark_edited_lod0_loaded(&dirty_lod0);
        }
        if !self.pending_coarse_lod0.is_empty() {
            self.coarse_remesh_timer = 0.45;
        }
    }

    /// `ChunkKey` başına yalnızca en güncel mesh'i tutarak GPU yükleme kuyruğuna ekler.
    pub(crate) fn queue_gpu_upload(
        &mut self,
        key: ChunkKey,
        origin: [f32; 3],
        vox_m: f32,
        mesh: mirugeng_voxel::GreedyChunkMesh,
    ) {
        self.pending_gpu_chunk_uploads.insert(key, (origin, vox_m, mesh));
    }

    /// Arka plan `WorldWorkerPool` çıktılarından hazır olan mesh'leri toplar ve kare başına
    /// bütçeli (`MAX_GPU_UPLOADS_PER_FRAME`) şekilde GPU'ya yükler.
    pub(crate) fn poll_async_world_jobs(&mut self) {
        use mirugeng_voxel::editable_world::WorldJobResult;
        let results = self.world.poll_worker_results(32);
        let mut added_lod0 = false;
        for item in results {
            match item {
                WorldJobResult::Lod0Mesh((key, origin, mesh)) => {
                    self.pending_coarse_lod0.insert((key.1, key.2, key.3));
                    added_lod0 = true;
                    self.streamer
                        .invalidate_mesh_cache_for_lod0(&[(key.1, key.2, key.3)]);
                    self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
                }
                WorldJobResult::CoarseLod((key, origin, vox_m, mesh)) => {
                    // Boş mesh de kuyruğa girer: oyulmuş kaba chunk GPU'dan temiz biçimde atılır.
                    if self.streamer.is_loaded(key) {
                        self.queue_gpu_upload(key, origin, vox_m, mesh);
                    }
                }
                WorldJobResult::ClusterSubMesh {
                    job_id,
                    origin: _,
                    sub_chunks,
                } => {
                    if let Some((p, hold_dist)) = self.pending_cluster_extracts.remove(&job_id) {
                        if !sub_chunks.is_empty() {
                            let cl = mirugeng_voxel::editable_world::DetachedCluster {
                                origin: p.origin,
                                size_m: p.size_m,
                                span_m: p.span_m,
                                voxel_count: p.voxel_count,
                                dominant_material: p.dominant_material,
                                sub_chunks,
                                voxels: p.voxels,
                                sample_offsets: p.sample_offsets,
                            };
                            self.spawn_rigid_cluster_on_gpu(cl, true, hold_dist);
                        }
                    }
                }
            }
        }
        if added_lod0 && self.coarse_remesh_timer <= 0.0 {
            self.coarse_remesh_timer = 0.45;
        }
        if self.pending_gpu_chunk_uploads.is_empty() {
            return;
        }
        // En yakın LOD0 -> LOD1 -> ... önceliğiyle sırala; kuyruk birikirse bütçeyi esnet.
        let map_3d_active =
            self.world_map.is_3d_camera_active() && !self.world_map.player_view_stream_debug;
        let eye = if map_3d_active {
            self.world_map.last_cam_pos
        } else {
            self.player.eye_position_f64().as_vec3()
        };
        let (fwd, _, _) = self.player.basis();
        let fwd_xz = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let qlen = self.pending_gpu_chunk_uploads.len();
        let mut max_uploads_per_frame = if qlen > 200 {
            64
        } else if qlen > 64 {
            40
        } else {
            24
        };
        if map_3d_active {
            max_uploads_per_frame = max_uploads_per_frame.max(64);
        }
        let mut order: Vec<(u8, u8, i64, ChunkKey)> = Vec::with_capacity(qlen);
        for (&key, &(origin, vox_m, _)) in &self.pending_gpu_chunk_uploads {
            let half = 16.0 * vox_m;
            let dx = origin[0] + half - eye.x;
            let dy = origin[1] + half - eye.y;
            let dz = origin[2] + half - eye.z;
            let d2_f = dx * dx + dy * dy + dz * dz;
            let d2 = d2_f as i64;
            let (cone, sub_rank) = if map_3d_active {
                (0u8, u8::MAX - key.0)
            } else {
                let dir_xz = Vec3::new(dx, 0.0, dz).normalize_or_zero();
                let dot_f = dir_xz.dot(fwd_xz);
                let span = 32.0 * vox_m;
                let c = if (key.0 <= 1 && d2_f < span * span * 2.5) || dot_f > 0.45 {
                    0u8
                } else if dot_f > -0.10 {
                    1u8
                } else {
                    2u8
                };
                let rank = if c == 0 && key.0 == 0 && d2_f < 20.0 * 20.0 {
                    0u8
                } else if key.0 >= 4 {
                    1 + (7 - key.0)
                } else if key.0 >= 1 {
                    5 + (3 - key.0)
                } else {
                    8
                };
                (c, rank)
            };
            order.push((cone, sub_rank, d2, key));
        }
        if map_3d_active {
            order.sort_unstable_by_key(|&(_, inv_lod, d2, _)| (inv_lod, d2));
        } else {
            order.sort_unstable_by_key(|&(cone, sub_rank, d2, _)| (cone, sub_rank, d2));
        }
        if let Some(state) = self.render.as_mut() {
            let mut batch: Vec<(ChunkKey, [f32; 3], f32, mirugeng_voxel::GreedyChunkMesh)> =
                Vec::with_capacity(max_uploads_per_frame);
            let mut evicts = Vec::new();
            for (_, _, _, key) in order {
                if batch.len() >= max_uploads_per_frame {
                    break;
                }
                let Some((origin, vox_m, mesh)) = self.pending_gpu_chunk_uploads.remove(&key)
                else {
                    continue;
                };
                if mesh.is_empty() {
                    evicts.push(key);
                } else if (key.0 as usize) < mirugeng_voxel::LOD_COUNT
                    && key.1 > -900_000
                    && !self.streamer.is_loaded(key)
                {
                    // Bu arada akıştan atılmış arazi chunk'ı: yükleme VRAM sızıntısı olur.
                    continue;
                } else {
                    batch.push((key, origin, vox_m, mesh));
                }
            }
            if !evicts.is_empty() {
                state.pipeline.evict_chunks(&state.ctx, &evicts);
            }
            if !batch.is_empty() {
                let mut uploads = Vec::with_capacity(batch.len());
                for (key, origin, vox_m, mesh) in &batch {
                    uploads.push(DynamicChunkUpload {
                        key: *key,
                        origin: *origin,
                        voxel_m: *vox_m,
                        aabb_min: [
                            origin[0] + mesh.local_aabb_min[0],
                            origin[1] + mesh.local_aabb_min[1],
                            origin[2] + mesh.local_aabb_min[2],
                        ],
                        aabb_max: [
                            origin[0] + mesh.local_aabb_max[0],
                            origin[1] + mesh.local_aabb_max[1],
                            origin[2] + mesh.local_aabb_max[2],
                        ],
                        vertex_bytes: bytemuck::cast_slice(&mesh.vertices),
                        index_bytes: bytemuck::cast_slice(&mesh.indices),
                        index_count: mesh.indices.len() as u32,
                        dir_index_counts: mesh.dir_index_counts,
                        water_vertex_bytes: bytemuck::cast_slice(&mesh.water_vertices),
                        water_index_bytes: bytemuck::cast_slice(&mesh.water_indices),
                        water_index_count: mesh.water_indices.len() as u32,
                        voxel_count: (mesh.naive_quad_count / 6).max(1),
                    });
                }
                if let Err(e) = state.pipeline.update_dynamic_chunks(&state.ctx, &uploads) {
                    eprintln!("[Mirugeng] Asenkron chunk yukleme hatasi: {e}");
                }
            }
        }
    }

    /// Kazı/sürtme durduktan 0.45 sn sonra biriken tüm üst LOD (1..4) ebeveyn chunk'larını
    /// ana thread'i bloklamadan arka plan `WorldWorkerPool` kuyruğuna gönderir.
    pub(crate) fn flush_pending_coarse_lod_remesh(&mut self) {
        if !self.pending_coarse_lod0.is_empty() {
            let dirty_lod0: Vec<(i32, i32, i32)> = self.pending_coarse_lod0.drain().collect();
            let new_tasks = self
                .world
                .collect_coarse_parents_filtered(&dirty_lod0, |k| self.streamer.is_loaded(k));
            if !new_tasks.is_empty() {
                self.pending_coarse_tasks.extend(new_tasks);
            }
        }
        self.pending_coarse_tasks.sort_unstable();
        self.pending_coarse_tasks.dedup();
        if self.pending_coarse_tasks.is_empty() {
            return;
        }
        const MAX_COARSE_PER_FRAME: usize = 24;
        let take_n = self.pending_coarse_tasks.len().min(MAX_COARSE_PER_FRAME);
        let tasks: Vec<(u8, i32, i32, i32)> = self.pending_coarse_tasks.drain(..take_n).collect();
        self.world.enqueue_coarse_tasks(&tasks);
        if !self.pending_coarse_tasks.is_empty() {
            self.coarse_remesh_timer = 0.05;
        }
    }

    pub(crate) fn pump_infinite_streaming(&mut self, overhead_cover: bool) -> (usize, usize) {
        if self.frozen_cull_vp.is_some() {
            self.stream_pending = 0;
        self.stream_visible_pending = 0;
        self.stream_unseen_pending = 0;
            return (0, 0);
        }
        let (forward, right, up) = self.player.basis();
        let feet_p = self.player.feet_position_f32();
        let mut zoom_foci: Vec<Vec3> = Vec::new();
        if self.player.zoom_factor() > 1.35 {
            let eye_f = self.player.eye_position_f64().as_vec3();
            let tan_half_y = (self.player.fov_y_radians * 0.5).tan();
            let aspect = self
                .render
                .as_ref()
                .map(|r| {
                    r.ctx.swapchain.extent.width as f32
                        / r.ctx.swapchain.extent.height.max(1) as f32
                })
                .unwrap_or(16.0 / 9.0);
            let tan_half_x = tan_half_y * aspect;
            // Cast center ray first so it always gets priority when deduplicating, then 3x3 grid.
            let sample_ndc = [
                (0.0f32, 0.0f32),
                (-0.62, 0.0),
                (0.62, 0.0),
                (0.0, -0.52),
                (0.0, 0.52),
                (-0.62, -0.52),
                (0.62, -0.52),
                (-0.62, 0.52),
                (0.62, 0.52),
            ];
            for &(nx, ny) in &sample_ndc {
                if zoom_foci.len() >= 3 {
                    break;
                }
                let dir = (forward + right * (nx * tan_half_x) + up * (ny * tan_half_y)).normalize();
                let mut t_prev = 0.0f32;
                let mut t = 24.0f32;
                while t <= 4500.0 {
                    let p = eye_f + dir * t;
                    let gh =
                        sample_landscape_height_m(p.x, p.z, self.seed).max(LANDSCAPE_WATER_Y_M);
                    if p.y <= gh + 2.5 {
                        let mut lo = t_prev;
                        let mut hi = t;
                        let mut best = Vec3::new(p.x, gh, p.z);
                        for _ in 0..5 {
                            let mid = 0.5 * (lo + hi);
                            let pm = eye_f + dir * mid;
                            let ghm = sample_landscape_height_m(pm.x, pm.z, self.seed)
                                .max(LANDSCAPE_WATER_Y_M);
                            if pm.y <= ghm + 2.5 {
                                hi = mid;
                                best = Vec3::new(pm.x, ghm, pm.z);
                            } else {
                                lo = mid;
                            }
                        }
                        if zoom_foci
                            .iter()
                            .all(|&existing| existing.distance_squared(best) >= 96.0 * 96.0)
                        {
                            zoom_foci.push(best);
                        }
                        break;
                    }
                    t_prev = t;
                    t += (t * 0.06).clamp(20.0, 96.0);
                }
            }
        }
        let map_3d_active =
            self.world_map.is_3d_camera_active() && !self.world_map.player_view_stream_debug;
        let map_underground = map_3d_active
            && self.world_map.layer == crate::world_map::MapLayer::Underground;
        let (stream_focus, stream_fwd, drain_budget) = if map_3d_active {
            let tgt = self.world_map.target_world_pos(feet_p, self.seed);
            let fow_blocked = !map_underground
                && self.world_map.fog_of_war_enabled
                && !self.world_map.is_world_pos_explored(tgt.x, tgt.z);
            let (px, pz) = self.world_map.pan_offset;
            let near_player = !map_underground
                && (px * px + pz * pz) < 4.0
                && self.world_map.glide_target_world_pos(feet_p, self.seed).is_none();
            if fow_blocked || near_player {
                if fow_blocked {
                    zoom_foci.clear();
                }
                (feet_p, forward, self.chunk_drain_per_frame)
            } else {
                if let Some(gt) = self.world_map.glide_target_world_pos(feet_p, self.seed) {
                    if zoom_foci.iter().all(|&e| e.distance_squared(gt) >= 64.0 * 64.0) {
                        zoom_foci.push(gt);
                    }
                }
                let focus_y = if map_underground {
                    self.world_map.cave_slice_y
                } else {
                    tgt.y
                };
                (
                    Vec3::new(tgt.x, focus_y, tgt.z),
                    forward,
                    if map_underground {
                        self.chunk_drain_per_frame.max(128)
                    } else {
                        self.chunk_drain_per_frame.max(48)
                    },
                )
            }
        } else {
            (feet_p, forward, self.chunk_drain_per_frame)
        };
        self.streamer.set_underground_map_mode(map_underground);
        let tick = self.streamer.update_with_zoom_foci(
            stream_focus,
            stream_fwd,
            &zoom_foci,
            drain_budget,
            overhead_cover || map_underground,
        );
        if let Some(cp) = tick.covered_parents {
            self.covered_parents = cp;
        }
        self.stream_pending = tick.pending_count;
        self.stream_visible_pending = tick.visible_pending_count;
        self.stream_unseen_pending = tick.unseen_pending_count;
        self.stream_bench_loaded = tick.loaded_count;

        let evict_count = tick.evicted.len();
        if !tick.evicted.is_empty() {
            let mut gpu_evict = Vec::with_capacity(tick.evicted.len());
            for &(lod, cx, cy, cz) in &tick.evicted {
                if lod == 0 {
                    self.world.evict_lod0((cx, cy, cz));
                }
                gpu_evict.push((lod, cx, cy, cz));
            }
            if !gpu_evict.is_empty() {
                let ev: std::collections::HashSet<ChunkKey> = gpu_evict.iter().copied().collect();
                for k in &ev {
                    self.pending_gpu_chunk_uploads.remove(k);
                }
                self.pending_coarse_tasks.retain(|t| !ev.contains(t));
            }
            if !gpu_evict.is_empty() {
                if let Some(state) = self.render.as_mut() {
                    state.pipeline.evict_chunks(&state.ctx, &gpu_evict);
                }
            }
        }

        const MAX_SYNC_REMESH_PER_FRAME: usize = 4;
        let mut sync_remesh_count = 0usize;
        let mut upload_count = 0usize;

        // Önceki karelerde MAX_SYNC_REMESH_PER_FRAME bütçesine takılan düzenlenmiş LOD 0 chunk'larını
        // her kare bütçeli olarak tamamla (aksi halde `pending_coarse_lod0` yalnızca LOD 1..4'ü yeniler
        // ve bu LOD 0 chunk'ları GPU'ya hiç yüklenmeden kaybolur!).
        while sync_remesh_count < MAX_SYNC_REMESH_PER_FRAME {
            let Some((cx, cy, cz)) = self.pending_lod0_remesh.pop_front() else {
                break;
            };
            let ckey = (0u8, cx, cy, cz);
            if !self.streamer.is_loaded(ckey) {
                continue;
            }
            let mesh_opt = if self.world.is_edited_lod0((cx, cy, cz)) {
                self.world.remesh_lod0((cx, cy, cz))
            } else if self.world.has_voxel_deltas((cx, cy, cz)) {
                self.world.ensure_streamed_lod0_from_deltas((cx, cy, cz))
            } else {
                self.world.remesh_lod0((cx, cy, cz))
            };
            sync_remesh_count += 1;
            if let Some((origin, mesh)) = mesh_opt {
                if !mesh.is_empty() {
                    self.queue_gpu_upload(ckey, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
                    upload_count += 1;
                }
            }
        }

        if tick.added.is_empty() {
            return (upload_count, evict_count);
        }

        for res in tick.added {
            let (lod, cx, cy, cz) = res.key;
            if (lod as usize) < self.stream_bench_lod_counts.len() {
                self.stream_bench_lod_counts[lod as usize] += 1;
            }
            if lod >= 5 {
                self.stream_bench_has_lod5 = true;
            }
            if lod == 0 && self.world.is_edited_lod0((cx, cy, cz)) {
                if sync_remesh_count < MAX_SYNC_REMESH_PER_FRAME {
                    sync_remesh_count += 1;
                    if let Some((origin, mesh)) = self.world.remesh_lod0((cx, cy, cz)) {
                        if !mesh.is_empty() {
                            self.queue_gpu_upload(res.key, origin, res.voxel_m, mesh);
                            upload_count += 1;
                        }
                    }
                } else {
                    if !self.pending_lod0_remesh.contains(&(cx, cy, cz)) {
                        self.pending_lod0_remesh.push_back((cx, cy, cz));
                    }
                    self.pending_coarse_lod0.insert((cx, cy, cz));
                    if self.coarse_remesh_timer <= 0.0 {
                        self.coarse_remesh_timer = 0.05;
                    }
                }
                continue;
            }
            if lod == 0
                && res.padded_lod0.is_none()
                && self.world.has_voxel_deltas((cx, cy, cz))
            {
                if sync_remesh_count < MAX_SYNC_REMESH_PER_FRAME {
                    sync_remesh_count += 1;
                    if let Some((origin, mesh)) =
                        self.world.ensure_streamed_lod0_from_deltas((cx, cy, cz))
                    {
                        if !mesh.is_empty() {
                            self.queue_gpu_upload(res.key, origin, res.voxel_m, mesh);
                            upload_count += 1;
                        }
                    }
                } else {
                    if !self.pending_lod0_remesh.contains(&(cx, cy, cz)) {
                        self.pending_lod0_remesh.push_back((cx, cy, cz));
                    }
                    self.pending_coarse_lod0.insert((cx, cy, cz));
                    if self.coarse_remesh_timer <= 0.0 {
                        self.coarse_remesh_timer = 0.05;
                    }
                }
                continue;
            }
            if lod >= 1 && self.world.has_coarse_deltas(res.key) {
                if !self.pending_coarse_tasks.contains(&res.key) {
                    self.pending_coarse_tasks.push(res.key);
                }
                if self.coarse_remesh_timer <= 0.0 {
                    self.coarse_remesh_timer = 0.05;
                }
            }
            // Boş mesh olsa bile RAM'deki LOD 0 verisi (kazı/halo için) kaydedilmeli.
            if let Some(padded) = res.padded_lod0 {
                if self.world.insert_streamed_lod0((cx, cy, cz), padded) {
                    if sync_remesh_count < MAX_SYNC_REMESH_PER_FRAME {
                        sync_remesh_count += 1;
                        if let Some((origin, mesh)) = self.world.remesh_lod0((cx, cy, cz)) {
                            if !mesh.is_empty() {
                                self.queue_gpu_upload(res.key, origin, res.voxel_m, mesh);
                                upload_count += 1;
                            }
                        }
                    } else {
                        if !self.pending_lod0_remesh.contains(&(cx, cy, cz)) {
                            self.pending_lod0_remesh.push_back((cx, cy, cz));
                        }
                        self.pending_coarse_lod0.insert((cx, cy, cz));
                        if self.coarse_remesh_timer <= 0.0 {
                            self.coarse_remesh_timer = 0.05;
                        }
                    }
                    continue;
                }
            }
            if !res.mesh.is_empty() {
                self.queue_gpu_upload(res.key, res.origin, res.voxel_m, res.mesh);
                upload_count += 1;
            }
        }
        (upload_count, evict_count)
    }
}

/// Dünya adı için çakışmayan benzersiz bir `(id, path)` üretir.
/// 30–32 karakterlik isimlerde `-2..-99` ekinin kesilip çakışma üretmemesi için tabanı 28 karaktere kısaltır.
fn unique_world_save_path(
    dir: &std::path::Path,
    name: &str,
) -> Result<(String, std::path::PathBuf), String> {
    let base_id = crate::save_system::sanitize_world_id(name);
    let mut id = base_id.clone();
    let mut path = crate::save_system::world_folder_path_in(dir, &id);
    if !path.exists() && !path.parent().is_some_and(|p| p != dir && p.exists()) {
        return Ok((id, path));
    }
    let stem = base_id[..base_id.len().min(28)].trim_end_matches(['-', '_']);
    let stem = if stem.is_empty() { "world" } else { stem };
    for suffix in 2u32..100 {
        id = crate::save_system::sanitize_world_id(&format!("{stem}-{suffix}"));
        path = crate::save_system::world_folder_path_in(dir, &id);
        if !path.exists() && !path.parent().is_some_and(|p| p != dir && p.exists()) {
            return Ok((id, path));
        }
    }
    Err("BU ISIMDE COK FAZLA DUNYA VAR".to_string())
}

/// Doğal su bandında (`local_water_y` / `center_water_y`) gerçek su yüzeyi derinliklerini yoklar;
/// kazı AABB'si su yüzeyini `[water_y - 2.5, water_y + 2.5]` gibi kapsarken sığ nehir/göl/kıyı
/// suyunu atlamaz.
fn probe_natural_water_surface<F: Fn(Vec3) -> bool>(
    center: Vec3,
    aabb_min_y: f32,
    water_rad: f32,
    center_water_y: f32,
    local_water_y: f32,
    is_water: F,
) -> bool {
    let probe_r = water_rad.min(1.75);
    let step = 0.5f32;
    let steps = (probe_r / step).ceil() as i32;
    let y_surf = local_water_y - 0.10;
    let y_center_surf = center_water_y - 0.10;
    let mut ys = [0.0f32; 3];
    let mut y_count = 0usize;
    let y_candidates = [
        Some(y_surf),
        Some(y_center_surf),
        if aabb_min_y <= y_surf && aabb_min_y.is_finite() && y_surf.is_finite() {
            Some(center.y.clamp(aabb_min_y, y_surf))
        } else {
            None
        },
    ];
    for y in y_candidates.into_iter().flatten() {
        if ys[..y_count].iter().all(|&existing| (existing - y).abs() > 0.08) {
            ys[y_count] = y;
            y_count += 1;
        }
    }
    for dz in -steps..=steps {
        let wz = center.z + dz as f32 * step;
        for dx in -steps..=steps {
            let wx = center.x + dx as f32 * step;
            for &wy in &ys[..y_count] {
                if is_water(Vec3::new(wx, wy, wz)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Silah arketipine göre `(damage, armor_deflected, stagger_stun_s)` döndürür.
/// Kılıçlar hızlı vurur (`stun = 0.0`); balta ve kazmalar zırh kırıp sersemletir.
pub(crate) fn melee_attack_profile(
    active_item: Option<usize>,
    target_crystal_armored: bool,
) -> (i32, bool, f32) {
    use crate::catalog::*;
    match active_item {
        // Swords (fast, stagger_stun_s = 0.0)
        Some(ITEM_CRYSTAL_SWORD) => (if target_crystal_armored { 8 } else { 6 }, false, 0.0),
        Some(ITEM_GOLD_SWORD) => (5, false, 0.0),
        Some(ITEM_IRON_SWORD) => (4, false, 0.0),
        Some(ITEM_COPPER_SWORD) => (if target_crystal_armored { 2 } else { 3 }, false, 0.0),
        Some(ITEM_STONE_SWORD) => (
            if target_crystal_armored { 1 } else { 3 },
            target_crystal_armored,
            0.0,
        ),
        Some(ITEM_WOOD_SWORD) => (
            if target_crystal_armored { 1 } else { 2 },
            target_crystal_armored,
            0.0,
        ),
        // Heavy Axes & Pickaxes (armor-cracking + stagger stun)
        Some(ITEM_CRYSTAL_AXE | ITEM_CRYSTAL_PICKAXE) => {
            (if target_crystal_armored { 7 } else { 5 }, false, 0.65)
        }
        Some(ITEM_GOLD_AXE | ITEM_GOLD_PICKAXE) => {
            (if target_crystal_armored { 5 } else { 4 }, false, 0.55)
        }
        Some(ITEM_IRON_AXE | ITEM_IRON_PICKAXE) => {
            (if target_crystal_armored { 4 } else { 3 }, false, 0.45)
        }
        Some(ITEM_COPPER_AXE | ITEM_COPPER_PICKAXE) => (3, false, 0.30),
        Some(ITEM_STONE_AXE | ITEM_STONE_PICKAXE) => (
            if target_crystal_armored { 1 } else { 2 },
            target_crystal_armored,
            0.0,
        ),
        _ => (1, target_crystal_armored, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_melee_attack_profile_swords_vs_heavy_tools() {
        use crate::catalog::*;

        // Swords: fast strikes, zero stun.
        assert_eq!(melee_attack_profile(Some(ITEM_CRYSTAL_SWORD), false), (6, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_CRYSTAL_SWORD), true), (8, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_GOLD_SWORD), false), (5, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_GOLD_SWORD), true), (5, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_IRON_SWORD), false), (4, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_IRON_SWORD), true), (4, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_COPPER_SWORD), false), (3, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_COPPER_SWORD), true), (2, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_STONE_SWORD), false), (3, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_STONE_SWORD), true), (1, true, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_WOOD_SWORD), false), (2, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_WOOD_SWORD), true), (1, true, 0.0));

        // Heavy axes & pickaxes: armor-cracking + stagger stun.
        assert_eq!(melee_attack_profile(Some(ITEM_CRYSTAL_AXE), false), (5, false, 0.65));
        assert_eq!(melee_attack_profile(Some(ITEM_CRYSTAL_PICKAXE), true), (7, false, 0.65));
        assert_eq!(melee_attack_profile(Some(ITEM_GOLD_AXE), false), (4, false, 0.55));
        assert_eq!(melee_attack_profile(Some(ITEM_GOLD_PICKAXE), true), (5, false, 0.55));
        assert_eq!(melee_attack_profile(Some(ITEM_IRON_AXE), false), (3, false, 0.45));
        assert_eq!(melee_attack_profile(Some(ITEM_IRON_PICKAXE), true), (4, false, 0.45));
        assert_eq!(melee_attack_profile(Some(ITEM_COPPER_AXE), false), (3, false, 0.30));
        assert_eq!(melee_attack_profile(Some(ITEM_COPPER_PICKAXE), true), (3, false, 0.30));
        assert_eq!(melee_attack_profile(Some(ITEM_STONE_AXE), false), (2, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_STONE_PICKAXE), true), (1, true, 0.0));

        // Defaults / unarmed / wood tools.
        assert_eq!(melee_attack_profile(None, false), (1, false, 0.0));
        assert_eq!(melee_attack_profile(None, true), (1, true, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_WOOD_AXE), false), (1, false, 0.0));
        assert_eq!(melee_attack_profile(Some(ITEM_WOOD_PICKAXE), true), (1, true, 0.0));
    }

    #[test]
    fn test_probe_natural_water_surface_hits_shallow_shoreline_spanning_aabb() {
        let water_y = 62.8f32;
        let center = Vec3::new(0.0, water_y, 0.0);
        // Shallow 0.45 m shoreline water at x >= 0.8 (below y=62.35 is solid riverbed, above 62.8 is air).
        let is_water = |p: Vec3| p.x >= 0.8 && p.y >= (water_y - 0.45) && p.y <= water_y;

        // Carve AABB spans [water_y - 2.5, water_y + 2.5]: probing only aabb_min/aabb_max would miss!
        assert!(
            probe_natural_water_surface(center, water_y - 2.5, 4.33, water_y, water_y, is_water),
            "must detect shallow shoreline water inside wide vertical carve AABB"
        );

        // Sloped river sample nearby (local_water_y higher than center_water_y): still detects center river surface.
        let center_river_y = 80.0f32;
        let is_sloped_river =
            |p: Vec3| p.z >= 0.5 && p.y >= (center_river_y - 0.35) && p.y <= center_river_y;
        assert!(
            probe_natural_water_surface(
                Vec3::new(0.0, center_river_y + 0.5, 0.0),
                center_river_y - 2.5,
                4.33,
                center_river_y,
                center_river_y + 0.8,
                is_sloped_river,
            ),
            "must detect center river surface even when neighbor sample is higher"
        );

        // Completely dry area: returns false.
        assert!(!probe_natural_water_surface(
            center,
            water_y - 2.5,
            4.33,
            water_y,
            water_y,
            |_| false,
        ));

        // Above water level (aabb_min_y > local_water_y - 0.10): must not panic in clamp().
        assert!(!probe_natural_water_surface(
            Vec3::new(0.0, 66.0, 0.0),
            65.441414,
            1.0,
            64.0,
            64.0,
            |_| false,
        ));
    }

    #[test]
    fn test_unique_world_save_path_handles_max_len_collisions() {
        let dir = std::env::temp_dir().join(format!(
            "mirugeng_unique_world_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let long_name = "a".repeat(32);

        let (id1, p1) = unique_world_save_path(&dir, &long_name).unwrap();
        assert_eq!(id1.len(), 32);
        std::fs::create_dir_all(p1.parent().unwrap()).unwrap();
        std::fs::write(&p1, b"x").unwrap();

        let (id2, p2) = unique_world_save_path(&dir, &long_name).unwrap();
        assert_ne!(id1, id2);
        assert!(id2.ends_with("-2"), "got {id2}");
        assert!(id2.len() <= 32);
        assert_ne!(p1, p2);
        std::fs::create_dir_all(p2.parent().unwrap()).unwrap();
        std::fs::write(&p2, b"x").unwrap();

        let (id3, _p3) = unique_world_save_path(&dir, &long_name).unwrap();
        assert!(id3.ends_with("-3"), "got {id3}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
