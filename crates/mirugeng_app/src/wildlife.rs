//! Passive ambient wildlife & hunting system (Rabbit, Deer, Fish, Sheep, Cow).
//!
//! Lightweight, timer-driven wander/grazing/flee AI with zero per-frame allocations
//! and sphere/segment raycasting for hunting drops (`ITEM_RAW_MEAT`, `ITEM_LEATHER`, `ITEM_WOOL`).

use glam::Vec3;
use mirugeng_render::flora::FloraInstance;
use mirugeng_voxel::{sample_landscape_height_m, IslandBlueprint, LANDSCAPE_WATER_Y_M};

pub const SPECIES_ANIMAL_RABBIT: usize = 73;
pub const SPECIES_ANIMAL_DEER: usize = 74;
pub const SPECIES_ANIMAL_FISH: usize = 75;
pub const SPECIES_ANIMAL_SHEEP: usize = 76;
pub const SPECIES_ANIMAL_COW: usize = 77;

const MAX_LAND_ANIMALS: usize = 18;
const MAX_FISH: usize = 8;

const LOOT_RABBIT: [(usize, u32); 1] = [(crate::catalog::ITEM_RAW_MEAT, 1)];
const LOOT_FISH: [(usize, u32); 1] = [(crate::catalog::ITEM_RAW_MEAT, 1)];
const LOOT_DEER: [(usize, u32); 2] = [
    (crate::catalog::ITEM_RAW_MEAT, 2),
    (crate::catalog::ITEM_LEATHER, 1),
];
const LOOT_SHEEP: [(usize, u32); 2] = [
    (crate::catalog::ITEM_RAW_MEAT, 2),
    (crate::catalog::ITEM_WOOL, 2),
];
const LOOT_COW: [(usize, u32); 2] = [
    (crate::catalog::ITEM_RAW_MEAT, 3),
    (crate::catalog::ITEM_LEATHER, 2),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WildlifeKind {
    Rabbit,
    Deer,
    Fish,
    Sheep,
    Cow,
}

impl WildlifeKind {
    #[inline]
    pub fn species_slot(self) -> usize {
        match self {
            WildlifeKind::Rabbit => SPECIES_ANIMAL_RABBIT,
            WildlifeKind::Deer => SPECIES_ANIMAL_DEER,
            WildlifeKind::Fish => SPECIES_ANIMAL_FISH,
            WildlifeKind::Sheep => SPECIES_ANIMAL_SHEEP,
            WildlifeKind::Cow => SPECIES_ANIMAL_COW,
        }
    }

    #[inline]
    pub fn is_docile(self) -> bool {
        matches!(self, WildlifeKind::Sheep | WildlifeKind::Cow)
    }

    #[inline]
    pub fn max_hp(self) -> u8 {
        match self {
            WildlifeKind::Rabbit => 2,
            WildlifeKind::Deer => 4,
            WildlifeKind::Fish => 2,
            WildlifeKind::Sheep => 4,
            WildlifeKind::Cow => 6,
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub fn meat_drop_count(self) -> u32 {
        match self {
            WildlifeKind::Rabbit => 1,
            WildlifeKind::Deer => 2,
            WildlifeKind::Fish => 1,
            WildlifeKind::Sheep => 2,
            WildlifeKind::Cow => 3,
        }
    }

    /// Zero-allocation loot drop table for this species.
    #[inline]
    pub fn loot_drops(self) -> &'static [(usize, u32)] {
        match self {
            WildlifeKind::Rabbit => &LOOT_RABBIT,
            WildlifeKind::Deer => &LOOT_DEER,
            WildlifeKind::Fish => &LOOT_FISH,
            WildlifeKind::Sheep => &LOOT_SHEEP,
            WildlifeKind::Cow => &LOOT_COW,
        }
    }

    #[inline]
    pub fn hit_radius(self) -> f32 {
        match self {
            WildlifeKind::Rabbit => 0.42,
            WildlifeKind::Deer => 0.85,
            WildlifeKind::Fish => 0.48,
            WildlifeKind::Sheep => 0.72,
            WildlifeKind::Cow => 0.92,
        }
    }

    #[inline]
    pub fn hit_center_y_offset(self) -> f32 {
        match self {
            WildlifeKind::Rabbit => 0.24,
            WildlifeKind::Deer => 0.78,
            WildlifeKind::Fish => 0.0,
            WildlifeKind::Sheep => 0.56,
            WildlifeKind::Cow => 0.78,
        }
    }

    #[inline]
    pub fn walk_speed(self) -> f32 {
        match self {
            WildlifeKind::Rabbit => 1.6,
            WildlifeKind::Deer => 2.1,
            WildlifeKind::Fish => 1.25,
            WildlifeKind::Sheep => 1.05,
            WildlifeKind::Cow => 0.95,
        }
    }

    #[inline]
    pub fn flee_speed(self) -> f32 {
        match self {
            WildlifeKind::Rabbit => 4.2,
            WildlifeKind::Deer => 5.4,
            WildlifeKind::Fish => 3.2,
            WildlifeKind::Sheep => 1.05,
            WildlifeKind::Cow => 0.95,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WildlifeEntity {
    pub kind: WildlifeKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: u8,
    pub fleeing: bool,
    pub grazing: bool,
    pub timer: f32,
    pub bob_phase: f32,
    pub tint: [f32; 3],
}

#[derive(Default)]
pub struct WildlifeSystem {
    pub entities: Vec<WildlifeEntity>,
    spawned: bool,
    rng_state: u64,
    spawn_cooldown: f32,
    last_seed: Option<u64>,
}

impl WildlifeSystem {
    pub fn new() -> Self {
        Self {
            entities: Vec::new(),
            spawned: false,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            spawn_cooldown: 0.0,
            last_seed: None,
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.spawned = false;
        self.spawn_cooldown = 0.0;
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / 16_777_216.0
    }

    /// Lazily spawns a starter set of land animals (rabbits, deer, sheep, cows) and lake fish.
    pub fn ensure_spawned_around(&mut self, center: Vec3, seed: u64) {
        self.last_seed = Some(seed);
        if self.spawned && (!self.entities.is_empty() || self.spawn_cooldown > 0.0) {
            return;
        }
        self.spawned = true;
        self.rng_state = seed ^ 0xA17A_1F1E_0000_0001;

        let mut land_count = self
            .entities
            .iter()
            .filter(|e| e.kind != WildlifeKind::Fish)
            .count();
        let mut fish_count = self.entities.len() - land_count;

        // 1. Land animals on flat meadow ground around center.
        let mut attempts = 0usize;
        while land_count < MAX_LAND_ANIMALS && attempts < 240 {
            attempts += 1;
            let ang = self.next_f32() * std::f32::consts::TAU;
            let dist = 10.0 + self.next_f32() * 52.0;
            let wx = center.x + ang.cos() * dist;
            let wz = center.z + ang.sin() * dist;
            let h = sample_landscape_height_m(wx, wz, seed);
            if h < LANDSCAPE_WATER_Y_M + 1.0 {
                continue;
            }
            let hx = sample_landscape_height_m(wx + 2.0, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 2.0, seed);
            if ((hx - h).abs() + (hz - h).abs()) * 0.5 > 0.45 {
                continue;
            }
            let kind = match land_count % 6 {
                0 => WildlifeKind::Sheep,
                1 => WildlifeKind::Cow,
                2 => WildlifeKind::Deer,
                3 => WildlifeKind::Sheep,
                4 => WildlifeKind::Rabbit,
                _ => WildlifeKind::Rabbit,
            };
            let t = self.next_f32();
            let tint = match kind {
                WildlifeKind::Rabbit => [0.92 + t * 0.14, 0.90 + t * 0.12, 0.88 + t * 0.12],
                WildlifeKind::Deer => [0.92 + t * 0.14, 0.88 + t * 0.12, 0.84 + t * 0.12],
                WildlifeKind::Sheep => [0.94 + t * 0.08, 0.93 + t * 0.08, 0.90 + t * 0.08],
                WildlifeKind::Cow => [0.93 + t * 0.10, 0.91 + t * 0.10, 0.89 + t * 0.10],
                WildlifeKind::Fish => [1.0, 1.0, 1.0],
            };
            let yaw = self.next_f32() * std::f32::consts::TAU;
            let timer = 1.5 + self.next_f32() * 4.0;
            let bob_phase = self.next_f32() * std::f32::consts::TAU;
            let grazing = kind.is_docile() && (land_count % 2 == 0);
            self.entities.push(WildlifeEntity {
                kind,
                pos: Vec3::new(wx, h, wz),
                yaw,
                hp: kind.max_hp(),
                fleeing: false,
                grazing,
                timer,
                bob_phase,
                tint,
            });
            land_count += 1;
        }

        // 2. Fish in the main island lake or nearby deep water.
        let bp = IslandBlueprint::from_seed(seed);
        let (lk_x, lk_z) = bp.to_world(bp.lake.0, bp.lake.1);
        let lake_r = bp.lake.2.max(18.0);
        let mut f_attempts = 0usize;
        while fish_count < MAX_FISH && f_attempts < 200 {
            f_attempts += 1;
            let (base_x, base_z, max_r) = if f_attempts < 120 {
                (lk_x, lk_z, lake_r * 0.85)
            } else {
                (center.x, center.z, 75.0)
            };
            let ang = self.next_f32() * std::f32::consts::TAU;
            let dist = self.next_f32() * max_r;
            let wx = base_x + ang.cos() * dist;
            let wz = base_z + ang.sin() * dist;
            let h = sample_landscape_height_m(wx, wz, seed);
            let depth = LANDSCAPE_WATER_Y_M - h;
            if depth <= 0.7 {
                continue;
            }
            let min_y = h + 0.25;
            let max_y = LANDSCAPE_WATER_Y_M - 0.25;
            let wy = min_y + self.next_f32() * (max_y - min_y).max(0.0);
            let t = self.next_f32();
            let yaw = self.next_f32() * std::f32::consts::TAU;
            let timer = 2.0 + self.next_f32() * 4.0;
            let bob_phase = self.next_f32() * std::f32::consts::TAU;
            self.entities.push(WildlifeEntity {
                kind: WildlifeKind::Fish,
                pos: Vec3::new(wx, wy, wz),
                yaw,
                hp: WildlifeKind::Fish.max_hp(),
                fleeing: false,
                grazing: false,
                timer,
                bob_phase,
                tint: [0.85 + t * 0.25, 0.90 + t * 0.18, 0.92 + t * 0.16],
            });
            fish_count += 1;
        }
        if self.entities.is_empty() {
            self.spawn_cooldown = 5.0;
        } else {
            self.spawn_cooldown = 0.0;
        }
    }

    /// World-space forward vector matching `shaders/flora.vert` Y-rotation of local `+Z`:
    /// `(x*cos - z*sin, y, x*sin + z*cos)` maps `(0, 0, 1)` to `(-sin(yaw), 0, cos(yaw))`.
    #[inline]
    fn forward_from_yaw(yaw: f32) -> Vec3 {
        Vec3::new(-yaw.sin(), 0.0, yaw.cos())
    }

    /// Yaw angle whose `forward_from_yaw(yaw)` points along `(dx, dz)`.
    #[inline]
    fn yaw_from_dir(dx: f32, dz: f32) -> f32 {
        (-dx).atan2(dz)
    }

    #[inline]
    fn is_valid_step(kind: WildlifeKind, next_h: f32) -> bool {
        match kind {
            WildlifeKind::Rabbit | WildlifeKind::Deer | WildlifeKind::Sheep | WildlifeKind::Cow => {
                next_h > LANDSCAPE_WATER_Y_M + 0.6
            }
            WildlifeKind::Fish => LANDSCAPE_WATER_Y_M - next_h > 0.65,
        }
    }

    pub fn update(&mut self, dt: f32, player_pos: Vec3, seed: u64) {
        self.last_seed = Some(seed);
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        self.spawn_cooldown = (self.spawn_cooldown - dt).max(0.0);
        let len = self.entities.len();
        for i in 0..len {
            let mut turn_now = false;
            let mut rand_yaw = 0.0f32;
            let mut rand_timer = 2.0f32;
            let mut rand_graze = false;
            if self.entities[i].timer - dt <= 0.0 {
                turn_now = true;
                rand_yaw = (self.next_f32() - 0.5) * 1.8;
                rand_timer = 2.0 + self.next_f32() * 4.0;
                rand_graze = self.next_f32() < 0.45;
            }

            let e = &mut self.entities[i];
            let docile = e.kind.is_docile();
            e.timer -= dt;
            e.bob_phase += dt * if e.fleeing {
                11.0
            } else if e.grazing {
                2.0
            } else {
                4.2
            };

            if docile {
                // Docile animals (Sheep, Cow) never spook or flee from the player.
                e.fleeing = false;
                if turn_now {
                    e.grazing = rand_graze;
                    if e.grazing {
                        e.timer = rand_timer + 1.5;
                    } else {
                        e.yaw += rand_yaw;
                        e.timer = rand_timer;
                    }
                }
                if e.grazing {
                    continue;
                }
            } else {
                let to_player = Vec3::new(player_pos.x - e.pos.x, 0.0, player_pos.z - e.pos.z);
                let dist_sq = to_player.length_squared();
                let spook_r = match e.kind {
                    WildlifeKind::Rabbit => 5.5,
                    WildlifeKind::Deer => 7.5,
                    WildlifeKind::Fish => 4.0,
                    WildlifeKind::Sheep | WildlifeKind::Cow => 0.0,
                };
                if dist_sq < spook_r * spook_r && dist_sq > 0.0001 {
                    e.fleeing = true;
                    e.timer = 3.5;
                } else if e.fleeing && e.timer <= 0.0 {
                    e.fleeing = false;
                }

                let step_dist = if e.fleeing {
                    e.kind.flee_speed()
                } else {
                    e.kind.walk_speed()
                } * dt;

                if e.fleeing && dist_sq > 0.0001 {
                    let away = -to_player.normalize();
                    let desired_yaw = Self::yaw_from_dir(away.x, away.z);
                    // If fleeing directly away hits water/shore, steer tangentially instead of livelocking.
                    let mut chosen_yaw = desired_yaw;
                    for offset in [0.0f32, 0.65, -0.65, 1.25, -1.25, 1.9, -1.9, std::f32::consts::PI] {
                        let cand_yaw = desired_yaw + offset;
                        let cand_fwd = Self::forward_from_yaw(cand_yaw);
                        let cx = e.pos.x + cand_fwd.x * step_dist;
                        let cz = e.pos.z + cand_fwd.z * step_dist;
                        let ch = sample_landscape_height_m(cx, cz, seed);
                        if Self::is_valid_step(e.kind, ch) {
                            chosen_yaw = cand_yaw;
                            break;
                        }
                    }
                    e.yaw = chosen_yaw;
                } else if turn_now {
                    e.yaw += rand_yaw;
                    e.timer = rand_timer;
                }
            }

            let speed = if e.fleeing {
                e.kind.flee_speed()
            } else {
                e.kind.walk_speed()
            };
            let step_dist = speed * dt;
            let fwd = Self::forward_from_yaw(e.yaw);
            let next_x = e.pos.x + fwd.x * step_dist;
            let next_z = e.pos.z + fwd.z * step_dist;
            let next_h = sample_landscape_height_m(next_x, next_z, seed);

            match e.kind {
                WildlifeKind::Rabbit | WildlifeKind::Deer | WildlifeKind::Sheep | WildlifeKind::Cow => {
                    if Self::is_valid_step(e.kind, next_h) {
                        e.pos.x = next_x;
                        e.pos.z = next_z;
                        e.pos.y = next_h;
                    } else if !e.fleeing {
                        e.yaw += std::f32::consts::PI * 0.65;
                        e.timer = 1.8;
                    }
                }
                WildlifeKind::Fish => {
                    if Self::is_valid_step(e.kind, next_h) {
                        e.pos.x = next_x;
                        e.pos.z = next_z;
                        let min_y = next_h + 0.25;
                        let max_y = LANDSCAPE_WATER_Y_M - 0.25;
                        e.pos.y = e.pos.y.clamp(min_y, max_y.max(min_y));
                    } else if !e.fleeing {
                        e.yaw += std::f32::consts::PI * 0.72;
                        e.timer = 1.5;
                    }
                }
            }
        }
    }

    /// Ray-sphere hit test against live wildlife entities. Returns `(entity_index, hit_distance)`.
    pub fn raycast_hit(&self, eye: Vec3, fwd: Vec3, max_dist: f32) -> Option<(usize, f32)> {
        let dir = fwd.normalize_or_zero();
        if dir.length_squared() < 0.5 {
            return None;
        }
        let mut best_t = max_dist + 1.0;
        let mut best_idx = None;
        for (i, e) in self.entities.iter().enumerate() {
            let center = e.pos + Vec3::Y * e.kind.hit_center_y_offset();
            let rad = e.kind.hit_radius();
            let oc = center - eye;
            let t_proj = oc.dot(dir);
            if t_proj + rad < 0.2 || t_proj - rad > max_dist || t_proj - rad >= best_t {
                continue;
            }
            let d2 = oc.length_squared() - t_proj * t_proj;
            if d2 <= rad * rad {
                let hit_t = (t_proj - (rad * rad - d2).max(0.0).sqrt()).max(0.2);
                if hit_t < best_t && hit_t <= max_dist {
                    best_t = hit_t;
                    best_idx = Some(i);
                }
            }
        }
        best_idx.map(|idx| (idx, best_t))
    }

    /// Segment-sphere hit test for moving projectiles (arrows). Returns `(entity_index, t in 0..=1)`.
    pub fn segment_hit(&self, p0: Vec3, p1: Vec3) -> Option<(usize, f32)> {
        let seg = p1 - p0;
        let seg_len = seg.length();
        if seg_len < 1e-4 {
            return None;
        }
        let dir = seg / seg_len;
        let mut best_t = seg_len + 1.0;
        let mut best_idx = None;
        for (i, e) in self.entities.iter().enumerate() {
            let center = e.pos + Vec3::Y * e.kind.hit_center_y_offset();
            let rad = e.kind.hit_radius();
            let oc = center - p0;
            let t_proj = oc.dot(dir);
            if t_proj + rad < 0.0 || t_proj - rad > seg_len {
                continue;
            }
            let d2 = oc.length_squared() - t_proj * t_proj;
            if d2 <= rad * rad {
                let hit_t = (t_proj - (rad * rad - d2).max(0.0).sqrt()).max(0.0);
                if hit_t <= seg_len && hit_t < best_t {
                    best_t = hit_t;
                    best_idx = Some(i);
                }
            }
        }
        best_idx.map(|idx| (idx, (best_t / seg_len).clamp(0.0, 1.0)))
    }

    /// Damages an entity. Returns `Some((drop_pos, loot_drops))` when killed.
    pub fn damage_entity(
        &mut self,
        idx: usize,
        damage: u8,
        attacker_pos: Vec3,
    ) -> Option<(Vec3, &'static [(usize, u32)])> {
        let e = self.entities.get_mut(idx)?;
        let dmg = damage.max(1);
        if e.hp <= dmg {
            let dead = self.entities.swap_remove(idx);
            if self.entities.is_empty() {
                self.spawn_cooldown = 25.0;
            }
            let drop_pos = dead.pos + Vec3::Y * dead.kind.hit_center_y_offset().max(0.25);
            return Some((drop_pos, dead.kind.loot_drops()));
        }
        e.hp -= dmg;
        if e.kind.is_docile() {
            // Docile animals stay calm (stop grazing briefly, do not flee).
            e.fleeing = false;
            e.grazing = false;
            e.timer = 2.0;
            return None;
        }
        e.fleeing = true;
        e.timer = 4.5;
        let away = Vec3::new(e.pos.x - attacker_pos.x, 0.0, e.pos.z - attacker_pos.z)
            .normalize_or_zero();
        if away.length_squared() > 0.1 {
            e.yaw = Self::yaw_from_dir(away.x, away.z);
            let next_x = e.pos.x + away.x * 0.45;
            let next_z = e.pos.z + away.z * 0.45;
            if let Some(seed) = self.last_seed {
                let next_h = sample_landscape_height_m(next_x, next_z, seed);
                match e.kind {
                    WildlifeKind::Rabbit | WildlifeKind::Deer | WildlifeKind::Sheep | WildlifeKind::Cow => {
                        if Self::is_valid_step(e.kind, next_h) {
                            e.pos.x = next_x;
                            e.pos.z = next_z;
                            e.pos.y = next_h;
                        }
                    }
                    WildlifeKind::Fish => {
                        if Self::is_valid_step(e.kind, next_h) {
                            e.pos.x = next_x;
                            e.pos.z = next_z;
                            let min_y = next_h + 0.25;
                            let max_y = LANDSCAPE_WATER_Y_M - 0.25;
                            e.pos.y = e.pos.y.clamp(min_y, max_y.max(min_y));
                        }
                    }
                }
            } else {
                e.pos.x = next_x;
                e.pos.z = next_z;
            }
        }
        None
    }

    /// Appends GPU instances for all live wildlife into species slots 73..=77.
    pub fn append_flora_instances(&self, flora_lists: &mut [Vec<FloraInstance>]) {
        for e in &self.entities {
            let slot = e.kind.species_slot();
            let Some(list) = flora_lists.get_mut(slot) else {
                continue;
            };
            let bob_y = match e.kind {
                WildlifeKind::Rabbit => (e.bob_phase.sin().abs()) * if e.fleeing { 0.22 } else { 0.07 },
                WildlifeKind::Deer => (e.bob_phase.sin().abs()) * if e.fleeing { 0.10 } else { 0.03 },
                WildlifeKind::Fish => e.bob_phase.sin() * 0.05,
                WildlifeKind::Sheep => {
                    if e.grazing {
                        -0.025 + e.bob_phase.sin() * 0.015
                    } else {
                        (e.bob_phase.sin().abs()) * 0.025
                    }
                }
                WildlifeKind::Cow => {
                    if e.grazing {
                        -0.03 + e.bob_phase.sin() * 0.012
                    } else {
                        (e.bob_phase.sin().abs()) * 0.02
                    }
                }
            };
            list.push(FloraInstance {
                pos_scale: [e.pos.x, e.pos.y + bob_y, e.pos.z, 1.0],
                rot_color: [e.yaw, e.tint[0], e.tint[1], e.tint[2]],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_voxel::DEFAULT_WORLD_SEED;

    #[test]
    fn test_spawn_and_water_clamping() {
        let mut sys = WildlifeSystem::new();
        let center = Vec3::new(0.0, LANDSCAPE_WATER_Y_M + 10.0, 0.0);
        sys.ensure_spawned_around(center, DEFAULT_WORLD_SEED);
        assert!(!sys.entities.is_empty());

        let mut saw_sheep = false;
        let mut saw_cow = false;
        for e in &sys.entities {
            if e.kind == WildlifeKind::Sheep {
                saw_sheep = true;
            } else if e.kind == WildlifeKind::Cow {
                saw_cow = true;
            }
            let h = sample_landscape_height_m(e.pos.x, e.pos.z, DEFAULT_WORLD_SEED);
            match e.kind {
                WildlifeKind::Rabbit | WildlifeKind::Deer | WildlifeKind::Sheep | WildlifeKind::Cow => {
                    assert!(h >= LANDSCAPE_WATER_Y_M + 0.5, "land animal in water: {e:?}");
                }
                WildlifeKind::Fish => {
                    assert!(
                        e.pos.y <= LANDSCAPE_WATER_Y_M - 0.20 && e.pos.y >= h + 0.20,
                        "fish out of water bounds: {e:?}, h={h}"
                    );
                }
            }
        }
        assert!(saw_sheep, "should spawn at least one sheep");
        assert!(saw_cow, "should spawn at least one cow");
    }

    #[test]
    fn test_raycast_and_kill_drop() {
        let mut sys = WildlifeSystem::new();
        sys.entities.push(WildlifeEntity {
            kind: WildlifeKind::Deer,
            pos: Vec3::new(0.0, 10.0, 5.0),
            yaw: 0.0,
            hp: WildlifeKind::Deer.max_hp(),
            fleeing: false,
            grazing: false,
            timer: 2.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });

        let eye = Vec3::new(0.0, 10.78, 0.0);
        let fwd = Vec3::new(0.0, 0.0, 1.0);
        let (idx, dist) = sys.raycast_hit(eye, fwd, 12.0).expect("should hit deer");
        assert_eq!(idx, 0);
        assert!(dist < 5.5);

        assert!(sys.damage_entity(0, 2, eye).is_none());
        assert_eq!(sys.entities[0].hp, 2);
        assert!(sys.entities[0].fleeing);

        let (_pos, drops) = sys.damage_entity(0, 2, eye).expect("should kill deer");
        assert!(drops.contains(&(crate::catalog::ITEM_RAW_MEAT, 2)));
        assert!(drops.contains(&(crate::catalog::ITEM_LEATHER, 1)));
        assert!(sys.entities.is_empty());
    }

    #[test]
    fn test_docile_sheep_and_cow_never_flee_and_drop_loot() {
        let mut sys = WildlifeSystem::new();
        sys.entities.push(WildlifeEntity {
            kind: WildlifeKind::Sheep,
            pos: Vec3::new(0.0, 10.0, 3.0),
            yaw: 0.0,
            hp: WildlifeKind::Sheep.max_hp(),
            fleeing: false,
            grazing: true,
            timer: 4.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });
        sys.entities.push(WildlifeEntity {
            kind: WildlifeKind::Cow,
            pos: Vec3::new(2.0, 10.0, 3.0),
            yaw: 0.0,
            hp: WildlifeKind::Cow.max_hp(),
            fleeing: false,
            grazing: false,
            timer: 4.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });

        let player_right_next = Vec3::new(0.5, 10.0, 2.5);
        sys.update(0.05, player_right_next, DEFAULT_WORLD_SEED);
        assert!(!sys.entities[0].fleeing, "sheep must not flee when player is close");
        assert!(!sys.entities[1].fleeing, "cow must not flee when player is close");

        // Damaging sheep leaves it calm (non-fleeing).
        assert!(sys.damage_entity(0, 2, player_right_next).is_none());
        assert!(!sys.entities[0].fleeing, "sheep must not flee when damaged");
        let (_p, sheep_drops) = sys.damage_entity(0, 2, player_right_next).expect("sheep dies");
        assert!(sheep_drops.contains(&(crate::catalog::ITEM_RAW_MEAT, 2)));
        assert!(sheep_drops.contains(&(crate::catalog::ITEM_WOOL, 2)));

        // Kill cow (swapped into index 0).
        assert!(sys.damage_entity(0, 2, player_right_next).is_none());
        assert!(!sys.entities[0].fleeing, "cow must not flee when damaged");
        let (_p, cow_drops) = sys.damage_entity(0, 4, player_right_next).expect("cow dies");
        assert!(cow_drops.contains(&(crate::catalog::ITEM_RAW_MEAT, 3)));
        assert!(cow_drops.contains(&(crate::catalog::ITEM_LEATHER, 2)));
        assert!(sys.entities.is_empty());
    }

    #[test]
    fn test_wildlife_yaw_matches_flora_shader_facing() {
        for dir in [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.6, 0.0, 0.8),
        ] {
            let yaw = WildlifeSystem::yaw_from_dir(dir.x, dir.z);
            let fwd = WildlifeSystem::forward_from_yaw(yaw);
            let shader_z = Vec3::new(-yaw.sin(), 0.0, yaw.cos());
            assert!((fwd - dir).length() < 1e-5, "fwd mismatch for {dir:?}: {fwd:?}");
            assert!((shader_z - dir).length() < 1e-5, "shader facing mismatch for {dir:?}: {shader_z:?}");
        }
    }

    #[test]
    fn test_fleeing_wildlife_does_not_livelock_at_shore() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let (lk_x, lk_z) = bp.to_world(bp.lake.0, bp.lake.1);
        let mut shore_pos = None;
        'search_shore: for (cx, cz, max_steps) in [(lk_x, lk_z, 400i32), (0.0f32, 0.0f32, 1600i32)] {
            for step in -max_steps..=max_steps {
                let x = cx + step as f32 * 1.0;
                let h = sample_landscape_height_m(x, cz, DEFAULT_WORLD_SEED);
                let h_east = sample_landscape_height_m(x + 1.0, cz, DEFAULT_WORLD_SEED);
                if h > LANDSCAPE_WATER_Y_M + 0.7 && h_east <= LANDSCAPE_WATER_Y_M + 0.5 {
                    shore_pos = Some(Vec3::new(x, h, cz));
                    break 'search_shore;
                }
            }
        }
        let start = shore_pos.expect("should find shoreline");
        sys.entities.push(WildlifeEntity {
            kind: WildlifeKind::Deer,
            pos: start,
            yaw: 0.0,
            hp: WildlifeKind::Deer.max_hp(),
            fleeing: true,
            grazing: false,
            timer: 1.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });
        let player_far_west = start + Vec3::new(-12.0, 0.0, 0.0);
        for _ in 0..30 {
            sys.update(0.05, player_far_west, DEFAULT_WORLD_SEED);
        }
        let e = &sys.entities[0];
        let h = sample_landscape_height_m(e.pos.x, e.pos.z, DEFAULT_WORLD_SEED);
        assert!(h > LANDSCAPE_WATER_Y_M + 0.55, "deer entered water: h={h}");
        assert!(
            !e.fleeing || (e.pos - start).length() > 0.5,
            "deer livelocked at shore: fleeing={}, moved={}",
            e.fleeing,
            (e.pos - start).length()
        );
    }

    #[test]
    fn test_knockback_clamps_to_terrain_and_water() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let (lk_x, lk_z) = bp.to_world(bp.lake.0, bp.lake.1);
        sys.ensure_spawned_around(Vec3::new(0.0, LANDSCAPE_WATER_Y_M + 10.0, 0.0), DEFAULT_WORLD_SEED);
        sys.entities.clear();

        let mut fish_pos = None;
        'search_fish: for (cx, cz, max_steps) in [(lk_x, lk_z, 400i32), (0.0f32, 0.0f32, 1600i32)] {
            for step in -max_steps..=max_steps {
                let x = cx + step as f32 * 0.5;
                let h = sample_landscape_height_m(x, cz, DEFAULT_WORLD_SEED);
                let h_next = sample_landscape_height_m(x + 0.45, cz, DEFAULT_WORLD_SEED);
                if LANDSCAPE_WATER_Y_M - h > 0.7 && LANDSCAPE_WATER_Y_M - h_next <= 0.65 {
                    fish_pos = Some(Vec3::new(x, LANDSCAPE_WATER_Y_M - 0.4, cz));
                    break 'search_fish;
                }
            }
        }
        let fpos = fish_pos.expect("should find fish shore point");
        sys.entities.push(WildlifeEntity {
            kind: WildlifeKind::Fish,
            pos: fpos,
            yaw: 0.0,
            hp: 4,
            fleeing: false,
            grazing: false,
            timer: 2.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });
        let attacker = fpos + Vec3::new(-1.0, 0.0, 0.0);
        assert!(sys.damage_entity(0, 1, attacker).is_none());
        let after = sys.entities[0].pos;
        let h_after = sample_landscape_height_m(after.x, after.z, DEFAULT_WORLD_SEED);
        assert!(
            LANDSCAPE_WATER_Y_M - h_after > 0.65,
            "fish knocked onto dry land: depth={}",
            LANDSCAPE_WATER_Y_M - h_after
        );
    }
}
