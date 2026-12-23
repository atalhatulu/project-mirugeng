//! Gecikmeli voxel hasarı: vurulan noktadaki voxel parçaları önce çatlar/toz saçar,
//! kısa süre sonra kırılıp yok olur. Dik duran ağaç gövdesi kökünden koparsa
//! (ana parça havada kalırsa) kırıldığı yerden kopup fiziksel olarak devrilir.

use glam::{DVec3, Vec3};
use crate::MirugengApp;

#[derive(Debug, Clone, Copy)]
pub enum DamageTarget {
    Terrain {
        center: DVec3,
        size_m: f32,
        sphere: bool,
    },
    Body {
        body_id: i32,
        center: Vec3,
        size_m: f32,
        sphere: bool,
        standing_tree: bool,
        hit_dir: Vec3,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct PendingVoxelDamage {
    pub target: DamageTarget,
    pub timer: f32,
    #[allow(dead_code)]
    pub dir: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct TreeChopState {
    pub key: (usize, u32, u32, u32),
    pub variant: usize,
    pub slot: usize,
    pub tree_pos: Vec3,
    pub fall_dir: Vec3,
    pub hit_point: Vec3,
    pub progress: f32,
    pub beats_done: u8,
    /// Son kesim vuruşundan bu yana geçen süre (sn; shader darbe sarsıntısı için).
    pub hit_age_s: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct LogChopState {
    pub body_id: i32,
    pub hit_point: Vec3,
    pub progress: f32,
    pub beats_done: u8,
}

pub(crate) fn tree_chop_key(variant: usize, tree_pos: Vec3) -> (usize, u32, u32, u32) {
    (
        variant,
        tree_pos.x.to_bits(),
        tree_pos.y.to_bits(),
        tree_pos.z.to_bits(),
    )
}

impl MirugengApp {
    /// Ağaç kesim vuruşu geri bildirimi: 8 adımda artan kıymık patlaması, üst taçtan dökülen
    /// canlı yaprak parçacıkları ve tırmanan HitWood sesi.
    pub(crate) fn trigger_tree_chop_beat(&mut self, state: &TreeChopState, beat: u8) {
        let counts = [4usize, 4, 5, 5, 6, 6, 7, 8];
        let idx = (beat.saturating_sub(1) as usize).min(counts.len() - 1);
        let count = counts[idx];
        let chip_dir = (-state.fall_dir + Vec3::new(0.0, 0.30, 0.0)).normalize_or_zero();
        let chip_pos = state.hit_point - state.fall_dir * 0.16;
        // Sade, az sayıda odun kıymığı (beyaz/aşırı küp yığını yok)
        self.debris.spawn_mining_burst(
            chip_pos,
            mirugeng_voxel::material::WOOD,
            count,
            chip_dir,
        );
        // Üst taçtan yalnızca birkaç (3-5 adet) süzülen yaprak
        let (leaf_a, leaf_b) = match state.variant {
            0..=2 => (
                mirugeng_voxel::material::TREE_OAK_LEAF_A,
                mirugeng_voxel::material::TREE_OAK_LEAF_B,
            ),
            3..=5 => (
                mirugeng_voxel::material::TREE_PINE_LEAF_A,
                mirugeng_voxel::material::TREE_PINE_LEAF_B,
            ),
            6..=7 => (
                mirugeng_voxel::material::TREE_BIRCH_LEAF_A,
                mirugeng_voxel::material::TREE_BIRCH_LEAF_B,
            ),
            _ => (
                mirugeng_voxel::material::TREE_WILLOW_LEAF_A,
                mirugeng_voxel::material::TREE_WILLOW_LEAF_B,
            ),
        };
        let leaf_count = 3 + (idx / 3);
        let mut leaves = Vec::with_capacity(leaf_count);
        for i in 0..leaf_count {
            let ang = (beat as f32 * 2.1 + i as f32 * 2.399_963_2) % std::f32::consts::TAU;
            let rad = 0.75 + ((i * 5 + idx * 3) % 7) as f32 * 0.34;
            let h_off = 2.6 + ((i * 3 + idx) % 6) as f32 * 0.75;
            let pos = Vec3::new(
                state.tree_pos.x + ang.cos() * rad,
                state.hit_point.y + h_off,
                state.tree_pos.z + ang.sin() * rad,
            );
            let vel = Vec3::new(
                ang.cos() * 0.55 + state.fall_dir.x * 0.35,
                -0.25,
                ang.sin() * 0.55 + state.fall_dir.z * 0.35,
            );
            let mat = if (i + idx) % 3 == 0 { leaf_b } else { leaf_a };
            leaves.push((pos.to_array(), mat, vel));
        }
        self.debris.spawn_falling_leaves(&leaves);
        let gain = (0.76 + 0.05 * beat as f32).min(1.18);
        self.player.trigger_hit_recoil(0.28);
        // Yumuşak darbe darbesi: mid-swing sert atlama (`swing_anim_t = 0.46`) kaldırıldı (#2/#15).
        self.vm_hitstop = 0.014;
        self.vm_hit_flash = 1.0;
        self.audio
            .play_scaled(crate::audio::SoundId::HitWood, gain, 0.0);
    }

    /// Minecraft tarzı süre dolunca dikili ağacı bütün halde fiziksel gövdeye çevirip devirir.
    /// Başarılıysa `true` döner.
    pub(crate) fn fell_tree_now(&mut self, state: TreeChopState) -> bool {
        let Some((idx, inst)) = self.flora_lists.get(state.slot).and_then(|list| {
            list.iter().enumerate().find_map(|(i, inst)| {
                let dx = inst.pos_scale[0] - state.tree_pos.x;
                let dy = inst.pos_scale[1] - state.tree_pos.y;
                let dz = inst.pos_scale[2] - state.tree_pos.z;
                (dx * dx + dy * dy + dz * dz < 0.04).then_some((i, *inst))
            })
        }) else {
            return false;
        };
        let (_, tree_height_m) =
            crate::space_trees::tree_collider_dims(state.variant, inst.pos_scale[3]);
        let drop_items: usize = if tree_height_m < 12.0 {
            4
        } else if tree_height_m < 18.0 {
            6
        } else {
            8
        };
        let Some((cl, _sfx, stump_cl)) = self.extract_flora_as_cluster(
            crate::flora_physics::FloraHitKind::Tree(state.variant),
            idx,
            true,
            true,
        ) else {
            return false;
        };
        // Düşüş başlar başlamaz yapraklar/dallar yok olur: taç bölgesinden kısa ömürlü
        // yaprak/dal kıymığı patlaması saç, dinamik gövde yalnızca katı gövde olarak düşsün.
        {
            let leaf_mat = match state.variant {
                0..=2 => mirugeng_voxel::material::TREE_OAK_LEAF_A,
                3..=5 => mirugeng_voxel::material::TREE_PINE_LEAF_A,
                6..=7 => mirugeng_voxel::material::TREE_BIRCH_LEAF_A,
                _ => mirugeng_voxel::material::TREE_WILLOW_LEAF_A,
            };
            let branch_mat = match state.variant {
                0..=2 => mirugeng_voxel::material::TREE_OAK_BRANCH,
                3..=5 => mirugeng_voxel::material::TREE_PINE_BRANCH,
                6..=7 => mirugeng_voxel::material::TREE_BIRCH_BRANCH,
                _ => mirugeng_voxel::material::TREE_WILLOW_BRANCH,
            };
            let base = state.tree_pos;
            let h = tree_height_m.max(1.0);
            let crown_r = (h * 0.22).clamp(0.8, 4.5);
            let mut puff = Vec::with_capacity(110);
            for i in 0..110usize {
                let t = (i as f32 + 0.5) / 110.0;
                let y = base.y + h * (0.28 + 0.68 * t);
                let ang = i as f32 * 2.399_963_2;
                let rad = crown_r * (1.0 - t * 0.78) * (0.45 + 0.55 * ((i * 7) % 5) as f32 / 4.0);
                let pos = Vec3::new(
                    base.x + ang.cos() * rad,
                    y,
                    base.z + ang.sin() * rad,
                );
                let mat = if i % 11 == 0 { branch_mat } else { leaf_mat };
                puff.push((pos.to_array(), mat, Vec3::new(0.0, -0.15, 0.0)));
            }
            self.debris.spawn_tree_shed_debris(&puff);
        }
        // Kök kütüğü ağacın doğal tabanına pasif statik dünya vokseli olarak işlenir;
        // fiziksel bir gövde değildir (uyanmaz, titremez, temas döngüsüne girmez).
        if let Some(stump_cl) = stump_cl {
            self.stamp_stump_into_world(stump_cl);
        }
        let (cl_origin, sub_chunks, sub_meta) = self.register_cluster_body(cl, false, 0.0);
        let Some(body_id) = self.debris.last_body_id() else {
            return false;
        };
        self.debris.mark_felled_tree(body_id);
        self.debris.set_break_drop_items(body_id, drop_items as u16);
        self.upload_cluster_sub_chunks(cl_origin, &sub_chunks, &sub_meta);
        let fall_dir = if state.fall_dir.length_squared() > 0.01 {
            state.fall_dir
        } else {
            Vec3::X
        };
        self.debris.apply_tree_tip_impulse(body_id, fall_dir);
        let base_center = state.tree_pos + Vec3::new(0.0, 0.5, 0.0);
        self.debris
            .spawn_mining_burst(base_center, mirugeng_voxel::material::WOOD, 18, fall_dir);
        self.audio.play(crate::audio::SoundId::TreeFall);
        self.wear_active_tool_in_survival();
        true
    }

    pub(crate) fn trigger_log_chop_beat(&mut self, state: &LogChopState, beat: u8) {
        let counts = [5usize, 9, 13];
        let n = counts[(beat.saturating_sub(1) as usize).min(counts.len() - 1)];
        self.debris.spawn_mining_burst(
            state.hit_point,
            mirugeng_voxel::material::WOOD,
            n,
            Vec3::ZERO,
        );
        let gain = 0.80 + 0.10 * beat as f32;
        self.player.trigger_hit_recoil(0.20);
        // Yumuşak darbe darbesi: mid-swing sert atlama kaldırıldı.
        self.vm_hitstop = 0.012;
        self.vm_hit_flash = 0.85;
        self.audio
            .play_scaled(crate::audio::SoundId::HitWood, gain, 0.0);
    }

    /// Yakın dövüş / ok vuruşu sonrası oyuncu geri bildirimi: hit-marker, kısa hitstop,
    /// viewmodel flaşı ve kamera geri tepmesi.
    #[allow(dead_code)]
    pub(crate) fn trigger_melee_hit_feedback(&mut self, killed: bool) {
        self.vitals.trigger_hit_marker();
        self.vm_hitstop = if killed { 0.042 } else { 0.028 };
        self.vm_hit_flash = 1.0;
        self.player.trigger_hit_recoil(if killed { 0.30 } else { 0.18 });
    }
}

/// Oyuncunun yatay bakış yönüne göre hasar kaynağının göreli açısını (`-PI..=PI`) hesaplar.
/// `0` = tam ön (ekran üstü), `+PI/2` = sağ, `-PI/2` = sol, `±PI` = arka (ekran altı).
#[allow(dead_code)]
pub fn compute_hurt_rel_angle(
    fwd: Vec3,
    right: Vec3,
    src_pos: Vec3,
    player_pos: Vec3,
) -> Option<f32> {
    let f = glam::Vec2::new(fwd.x, fwd.z).normalize_or_zero();
    let r = glam::Vec2::new(right.x, right.z).normalize_or_zero();
    let d = glam::Vec2::new(src_pos.x - player_pos.x, src_pos.z - player_pos.z);
    if !f.is_finite() || !r.is_finite() || !d.is_finite() || d.length_squared() < 1e-6 {
        return None;
    }
    if f.length_squared() < 1e-6 || r.length_squared() < 1e-6 {
        return None;
    }
    let dn = d.normalize();
    Some(dn.dot(r).atan2(dn.dot(f)))
}

#[derive(Debug, Clone, Copy)]
pub struct StandingTreeInfo {
    pub base_y: f32,
    pub variant: usize,
    pub tree_pos: Vec3,
    pub pos_scale: [f32; 4],
    /// Dikili ağaca yapılan başarılı gövde oymaları; birkaç kesimden sonra ağaç devrilir.
    pub trunk_hits: u8,
}

const TREE_DETACH_EPS_M: f32 = 0.28;
/// Dikili ağacın devrilmesi için gereken başarılı gövde kesimi sayısı.
const TREE_CHOPS_TO_FELL: u8 = 4;

impl MirugengApp {
    pub(crate) fn emit_damage_crack(&mut self, center: Vec3, mat: u8, dir: Vec3) {
        let active_item = self.active_hotbar_item_idx();
        let eval = crate::mining::evaluate_harvest(active_item, mat);
        let good_match = eval.speed_mult > 1.5;
        let wrong_hard = eval.wrong_tool_penalty || eval.blocked_by_tool;
        let base_count = if self.mining_carve_size_m() <= mirugeng_voxel::MICRO_VOXEL_M * 2.1 {
            1usize
        } else {
            2usize
        };
        let count = if good_match {
            base_count + 2
        } else if wrong_hard {
            1
        } else {
            base_count
        };
        if mat != mirugeng_voxel::material::AIR && mat != mirugeng_voxel::material::WATER {
            self.debris.spawn_mining_burst(center, mat, count, dir);
        }
        let sfx = self.material_hit_sfx(mat);
        let gain = if good_match {
            1.12
        } else if wrong_hard {
            0.76
        } else {
            0.96
        };
        self.player
            .trigger_hit_recoil(if good_match { 0.22 } else if wrong_hard { 0.08 } else { 0.14 });
        self.vm_hit_flash = if good_match { 0.85 } else if wrong_hard { 0.25 } else { 0.50 };
        if good_match {
            self.vm_hitstop = 0.014;
        }
        self.audio.play_scaled(sfx, gain, 0.0);
    }

    /// Arazi hedefini gecikmesiz olarak anında kırar; parçacıklar yalnızca `res.debris_samples`
    /// üzerinden gerçek kırılan voksel sayısı ve maddesiyle üretilir.
    pub(crate) fn break_terrain_now(
        &mut self,
        center: DVec3,
        size_m: f32,
        sphere: bool,
        dir: Vec3,
    ) -> bool {
        self.resolve_pending_voxel_damage(PendingVoxelDamage {
            target: DamageTarget::Terrain {
                center,
                size_m,
                sphere,
            },
            timer: 0.0,
            dir,
        });
        true
    }

    /// Fiziksel gövdeyi gecikmesiz olarak anında oyar; parçacıklar `carve_resting_body`
    /// içindeki gerçek silinen voksellerden (`removed_samples`) üretilir.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn break_body_now(
        &mut self,
        body_id: i32,
        center: Vec3,
        size_m: f32,
        sphere: bool,
        standing_tree: bool,
        dir: Vec3,
    ) -> bool {
        self.resolve_pending_voxel_damage(PendingVoxelDamage {
            target: DamageTarget::Body {
                body_id,
                center,
                size_m,
                sphere,
                standing_tree,
                hit_dir: dir,
            },
            timer: 0.0,
            dir,
        });
        true
    }

    pub(crate) fn update_pending_voxel_damages(&mut self, dt: f32) {
        let mut i = 0usize;
        while i < self.pending_voxel_damages.len() {
            self.pending_voxel_damages[i].timer -= dt;
            if self.pending_voxel_damages[i].timer > 0.0 {
                i += 1;
                continue;
            }
            let p = self.pending_voxel_damages.swap_remove(i);
            self.resolve_pending_voxel_damage(p);
        }
    }

    fn wear_active_tool_in_survival(&mut self) {
        if self.game_mode != crate::chat::GameMode::Survival {
            return;
        }
        let warn_info = self.inventory.active_stack().and_then(|st| {
            let max_d = crate::catalog::max_durability_for(
                crate::catalog::CATALOG_ITEMS[st.item.min(crate::catalog::CATALOG_ITEMS.len() - 1)].role,
            );
            (max_d > 0 && st.durability > 1).then_some((st.item, st.durability, max_d))
        });
        if let Some(broken_item) = self.inventory.damage_active_tool(1) {
            let name = crate::catalog::CATALOG_ITEMS[broken_item.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
            let msg = format!("ALET KIRILDI: {name}");
            self.chat.push_line(&msg, crate::chat::ChatLineKind::Info);
            self.chat.show_timer = self.chat.show_timer.max(3.0);
            self.toasts.push(msg, mirugeng_render::hud::HUD_RED);
            self.audio.play(crate::audio::SoundId::BlockBreak);
            self.apply_active_hotbar_item();
            self.menu_dirty = true;
        } else if let Some((item_idx, prev_dur, max_d)) = warn_info {
            let low_thresh = (max_d / 5).max(1);
            if prev_dur > low_thresh && prev_dur.saturating_sub(1) == low_thresh {
                let name = crate::catalog::CATALOG_ITEMS[item_idx.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
                self.toasts.push(
                    format!("AZALAN DAYANIKLILIK: {name}"),
                    mirugeng_render::hud::HUD_GOLD,
                );
                self.menu_dirty = true;
            }
        }
    }

    fn resolve_pending_voxel_damage(&mut self, p: PendingVoxelDamage) {
        match p.target {
            DamageTarget::Terrain {
                center,
                size_m,
                sphere,
            } => {
                let active_item = self.active_hotbar_item_idx();
                // #16: Kürek yalnızca yumuşak malzemeleri (toprak/çimen/kum/kar/çakıl) kazar, sert taşı bırakır.
                let shovel_active = crate::mining::is_shovel_item(active_item);
                let can_carve_stone = !shovel_active;
                let res = if sphere {
                    self.world
                        .carve_sphere_async_f64(center, size_m * 0.5, can_carve_stone)
                } else {
                    self.world
                        .carve_box_async_f64(center, size_m, can_carve_stone)
                };
                if res.carved_voxels == 0 {
                    if shovel_active && res.hit_hard_rock {
                        self.audio
                            .play_scaled(crate::audio::SoundId::HitStone, 0.72, 0.0);
                        self.toasts.push(
                            "KUREK SERT TASI KAZAMAZ",
                            mirugeng_render::hud::HUD_GOLD,
                        );
                    }
                    return;
                }
                let mat = res.dominant_material;
                let voxels = res.carved_voxels;
                let pos = center.as_vec3();
                let eval = crate::mining::evaluate_harvest(active_item, mat);
                let missing_required_tool =
                    self.game_mode == crate::chat::GameMode::Survival && !eval.can_harvest;
                if missing_required_tool {
                    self.toasts.push(
                        "BU MALZEME ICIN TAS/DEMIR KAZMA GEREKLI",
                        mirugeng_render::hud::HUD_GOLD,
                    );
                } else {
                    self.grant_break_drops(mat, voxels);
                }
                self.wear_active_tool_in_survival();
                self.mining.last_mat = mat;
                self.mining.interval =
                    crate::mining::break_duration_s(mat, size_m, active_item);
                // Not: `apply_carve_result` içindeki `spawn_carve_debris(&res.debris_samples, pos)`
                // gerçekten kırılan her vokselin kendi konumu ve kendi maddesiyle sınırlandırılmış parçacık üretir.
                self.apply_carve_result(res, pos);
            }
            DamageTarget::Body {
                body_id,
                center,
                size_m,
                sphere,
                standing_tree,
                hit_dir,
            } => {
                // Daha önce çözülen gecikmeli bir vuruş ağacı zaten devirdiyse eski hedefi atla.
                if standing_tree && !self.standing_tree_bodies.contains_key(&body_id) {
                    return;
                }
                let active_item = self.active_hotbar_item_idx();
                if crate::mining::is_shovel_item(active_item) {
                    let body_mat = self.debris.body_dominant_material(body_id);
                    if mirugeng_voxel::editable_world::EditableMicroWorld::is_hard_rock_material(
                        body_mat,
                    ) {
                        self.audio
                            .play_scaled(crate::audio::SoundId::HitStone, 0.72, 0.0);
                        self.toasts.push(
                            "KUREK SERT TASI KAZAMAZ",
                            mirugeng_render::hud::HUD_GOLD,
                        );
                        return;
                    }
                }
                let tree_info = if standing_tree {
                    self.standing_tree_bodies.get(&body_id).copied()
                } else {
                    None
                };
                let Some(res) =
                    self.debris
                        .carve_resting_body(body_id, center, size_m, sphere)
                else {
                    return;
                };
                let result_body_id = res.body_id;
                debug_assert_eq!(result_body_id, body_id);
                let body_id = result_body_id;
                let mat = res.dominant_material;
                let new_origin = res.new_origin;
                let destroyed = res.destroyed;
                let split_shards = res.split_shards;
                let evict_keys = res.evict_keys;
                let voxels = res.removed_voxels;
                let active_item = self.active_hotbar_item_idx();
                let eval = crate::mining::evaluate_harvest(active_item, mat);
                let missing_required_tool =
                    self.game_mode == crate::chat::GameMode::Survival && !eval.can_harvest;
                if missing_required_tool {
                    self.toasts.push(
                        "BU MALZEME ICIN TAS/DEMIR KAZMA GEREKLI",
                        mirugeng_render::hud::HUD_GOLD,
                    );
                } else {
                    self.grant_break_drops(mat, voxels);
                }
                self.wear_active_tool_in_survival();
                self.mining.last_mat = mat;
                self.mining.interval =
                    crate::mining::break_duration_s(mat, size_m, active_item);
                // Not: `carve_resting_body` gerçek silinen vokseller için `spawn_carve_debris` üretir.
                let sfx = self.material_hit_sfx(mat);
                self.audio.play(sfx);

                if let Some(state) = self.render.as_mut() {
                    if !evict_keys.is_empty() {
                        state.pipeline.evict_chunks(&state.ctx, &evict_keys);
                    }
                    self.debris.write_flora_instances(&mut self.flora_lists);
                    crate::build_mode::append_planted_crop_instances_to(
                        &self.planted_crops,
                        &mut self.flora_lists,
                    );
                    state
                        .pipeline
                        .update_dynamic_flora_instances(&self.flora_lists);
                }

                if !destroyed {
                    // Gecikmeli hasar hedefi ağaç zaten kopmuşsa eski "dikili" akışını tekrar
                    // tetikleme; kalan gövdeyi normal serbest fiziksel gövde gibi güncelle.
                    let still_standing = standing_tree && tree_info.is_some();
                    if still_standing {
                        // Başarılı her gövde oyması ağacı biraz daha zayıflatır; birkaç kesim
                        // sonra kök bağlantısı kopmuş gibi bütün ağaç devrilir.
                        if let Some(info) = self.standing_tree_bodies.get_mut(&body_id) {
                            info.trunk_hits = info.trunk_hits.saturating_add(1);
                        }
                        let Some(info) = self.standing_tree_bodies.get(&body_id).copied() else {
                            self.remesh_settled_body(body_id, new_origin, false, true);
                            return;
                        };
                        let base = info.base_y;
                        let lowest = self
                            .debris
                            .body_lowest_world_y(body_id)
                            .unwrap_or(base);
                        let fell = lowest > base + TREE_DETACH_EPS_M || info.trunk_hits >= TREE_CHOPS_TO_FELL;
                        if fell {
                            // Kök bağlantısı koptu: ağaç BÜTÜN halde (gövde+dallar+yapraklar)
                            // tabanından kopup ağır ağır devrilir; oyulmuş dinamik gövde zaten sahnede.
                            self.remove_static_tree_instances(info.variant, info.pos_scale);
                            self.standing_tree_bodies.remove(&body_id);
                            let origin = self
                                .debris
                                .body_voxels(body_id)
                                .map(|(o, _)| o)
                                .unwrap_or(new_origin);
                            self.remesh_settled_body(body_id, origin, false, true);
                            self.debris.apply_tree_tip_impulse(body_id, hit_dir);
                        } else {
                            // Hâlâ kökünde duruyor ama oyulan voxeller görünmeli: dinamik
                            // gövdeyi GPU'ya hemen yükle, statik atlas zaten ilk vuruşta kalktı.
                            self.remesh_settled_body(body_id, new_origin, false, true);
                            self.debris.freeze_body_standing(body_id);
                        }
                    } else {
                        self.remesh_settled_body(body_id, new_origin, false, true);
                    }
                } else {
                    if let Some(info) = tree_info {
                        self.remove_static_tree_instances(info.variant, info.pos_scale);
                    }
                    self.standing_tree_bodies.remove(&body_id);
                }

                for (s_orig, s_size, s_vox, s_rot, fgen) in split_shards {
                    self.spawn_shatter_shard(
                        s_orig,
                        s_size,
                        s_vox,
                        s_rot,
                        Vec3::new(hit_dir.x * 0.45, -0.35, hit_dir.z * 0.45),
                        fgen,
                        0,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_hurt_rel_angle_cardinals() {
        let fwd = Vec3::X;
        let right = Vec3::Z;
        let me = Vec3::ZERO;

        let front = compute_hurt_rel_angle(fwd, right, Vec3::new(5.0, 0.0, 0.0), me).unwrap();
        assert!(front.abs() < 1e-5);

        let right_a = compute_hurt_rel_angle(fwd, right, Vec3::new(0.0, 0.0, 5.0), me).unwrap();
        assert!((right_a - std::f32::consts::FRAC_PI_2).abs() < 1e-5);

        let left_a = compute_hurt_rel_angle(fwd, right, Vec3::new(0.0, 0.0, -5.0), me).unwrap();
        assert!((left_a + std::f32::consts::FRAC_PI_2).abs() < 1e-5);

        let back = compute_hurt_rel_angle(fwd, right, Vec3::new(-5.0, 0.0, 0.0), me).unwrap();
        assert!((back.abs() - std::f32::consts::PI).abs() < 1e-5);

        assert_eq!(compute_hurt_rel_angle(fwd, right, me, me), None);
    }
}

