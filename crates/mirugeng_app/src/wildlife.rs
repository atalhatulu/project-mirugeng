//! Passive ambient wildlife & hunting system (Rabbit, Deer, Fish, Sheep, Cow).
//!
//! Lightweight, timer-driven wander/grazing/flee AI with zero per-frame allocations
//! and sphere/segment raycasting for hunting drops (`ITEM_RAW_MEAT`, `ITEM_LEATHER`, `ITEM_WOOL`).

use glam::Vec3;
use mirugeng_render::flora::FloraInstance;
use mirugeng_voxel::biome_gen::BiomeId;
use mirugeng_voxel::terrain_noise::sample_biome_at;
use mirugeng_voxel::{sample_landscape_height_m, IslandBlueprint, LANDSCAPE_WATER_Y_M};

pub const SPECIES_ANIMAL_RABBIT: usize = mirugeng_render::flora::SPECIES_ANIMAL_RABBIT;
pub const SPECIES_ANIMAL_DEER: usize = mirugeng_render::flora::SPECIES_ANIMAL_DEER;
pub const SPECIES_ANIMAL_FISH: usize = mirugeng_render::flora::SPECIES_ANIMAL_FISH;
pub const SPECIES_ANIMAL_SHEEP: usize = mirugeng_render::flora::SPECIES_ANIMAL_SHEEP;
pub const SPECIES_ANIMAL_COW: usize = mirugeng_render::flora::SPECIES_ANIMAL_COW;
pub const SPECIES_ANIMAL_WOLF: usize = mirugeng_render::flora::SPECIES_ANIMAL_WOLF;
pub const SPECIES_ANIMAL_GOLEM: usize = mirugeng_render::flora::SPECIES_ANIMAL_GOLEM;
pub const SPECIES_ANIMAL_CAVE_CRAWLER: usize = mirugeng_render::flora::SPECIES_ANIMAL_CAVE_CRAWLER;
pub const SPECIES_ANIMAL_CRYSTAL_GOLEM: usize = mirugeng_render::flora::SPECIES_ANIMAL_CRYSTAL_GOLEM;

pub const LIGHT_FEAR_RADIUS_M: f32 = 7.0;
pub const LIGHT_NO_LUNGE_RADIUS_M: f32 = 5.0;
pub const HIT_FLASH_DURATION_S: f32 = 0.18;
pub const HEAVY_WINDUP_DURATION_S: f32 = 0.45;
pub const PARRY_WINDOW_S: f32 = 0.35;
pub const PARRY_STUN_DURATION_S: f32 = 1.35;

const MAX_LAND_ANIMALS: usize = 18;
const MAX_FISH: usize = 54;
const MAX_WOLVES: usize = 4;
const MAX_GOLEMS: usize = 2;
const MAX_TUNDRA_WOLVES: usize = 6;
const MAX_DESERT_GOLEMS: usize = 4;
const MAX_CAVE_CRAWLERS: usize = 3;
const MAX_CRYSTAL_GOLEMS: usize = 2;
const CAVE_DESPAWN_DIST_M: f32 = 48.0;
const HOSTILE_DAY_DESPAWN_DIST_M: f32 = 55.0;

/// Biome-authentic land animal selector.
/// Returns `None` when the biome/elevation should remain sparse/empty (e.g. open desert dunes).
pub fn pick_land_animal_for_biome(biome: BiomeId, h: f32, roll: f32) -> Option<WildlifeKind> {
    let r = roll.clamp(0.0, 0.9999);
    match biome {
        BiomeId::Tundra => {
            // Deep snow: winter rabbits and deer only; NO cows/sheep.
            if r < 0.65 {
                Some(WildlifeKind::Rabbit)
            } else {
                Some(WildlifeKind::Deer)
            }
        }
        BiomeId::Desert => {
            // Sparse oasis-only desert hares; NO sheep/cows/deer in the desert.
            if h <= LANDSCAPE_WATER_Y_M + 3.0 && r < 0.35 {
                Some(WildlifeKind::Rabbit)
            } else {
                None
            }
        }
        BiomeId::Plains => {
            // Rich pastoral herds: sheep, cows, rabbits, occasional deer.
            if r < 0.35 {
                Some(WildlifeKind::Sheep)
            } else if r < 0.65 {
                Some(WildlifeKind::Cow)
            } else if r < 0.85 {
                Some(WildlifeKind::Rabbit)
            } else {
                Some(WildlifeKind::Deer)
            }
        }
        BiomeId::Taiga => {
            // Conifer forest: deer and rabbits.
            if r < 0.55 {
                Some(WildlifeKind::Deer)
            } else {
                Some(WildlifeKind::Rabbit)
            }
        }
        _ => {
            if r < 0.34 {
                Some(WildlifeKind::Sheep)
            } else if r < 0.50 {
                Some(WildlifeKind::Cow)
            } else if r < 0.67 {
                Some(WildlifeKind::Deer)
            } else {
                Some(WildlifeKind::Rabbit)
            }
        }
    }
}

/// Biome-aware coat tint. Tundra rabbits receive a bright snowy-white winter coat.
pub fn biome_animal_tint(kind: WildlifeKind, biome: BiomeId, t: f32) -> [f32; 3] {
    match kind {
        WildlifeKind::Rabbit if biome == BiomeId::Tundra => {
            [1.24 + t * 0.12, 1.28 + t * 0.12, 1.34 + t * 0.12]
        }
        WildlifeKind::Rabbit if biome == BiomeId::Desert => {
            [1.18 + t * 0.08, 1.02 + t * 0.08, 0.76 + t * 0.06]
        }
        WildlifeKind::Deer if biome == BiomeId::Tundra => {
            [1.04 + t * 0.10, 1.03 + t * 0.10, 1.06 + t * 0.10]
        }
        WildlifeKind::Rabbit => [0.92 + t * 0.14, 0.90 + t * 0.12, 0.88 + t * 0.12],
        WildlifeKind::Deer => [0.92 + t * 0.14, 0.88 + t * 0.12, 0.84 + t * 0.12],
        WildlifeKind::Sheep => [0.94 + t * 0.08, 0.93 + t * 0.08, 0.90 + t * 0.08],
        WildlifeKind::Cow => [0.93 + t * 0.10, 0.91 + t * 0.10, 0.89 + t * 0.10],
        WildlifeKind::Wolf if biome == BiomeId::Tundra => {
            [1.08 + t * 0.12, 1.10 + t * 0.12, 1.16 + t * 0.12]
        }
        WildlifeKind::Wolf => [0.92 + t * 0.14, 0.92 + t * 0.14, 0.94 + t * 0.12],
        WildlifeKind::StoneGolem if biome == BiomeId::Desert => {
            [1.08 + t * 0.14, 0.96 + t * 0.12, 0.78 + t * 0.12]
        }
        WildlifeKind::StoneGolem => [0.90 + t * 0.16, 0.91 + t * 0.15, 0.90 + t * 0.15],
        WildlifeKind::CaveCrawler => [0.90 + t * 0.16, 0.86 + t * 0.16, 0.96 + t * 0.16],
        WildlifeKind::CrystalGolem => [0.92 + t * 0.14, 0.96 + t * 0.14, 1.04 + t * 0.12],
        WildlifeKind::Fish => [1.0, 1.0, 1.0],
    }
}

/// Nighttime hostile population caps `(max_wolves, max_golems)` for a biome.
#[inline]
pub fn hostile_caps_for_biome(biome: BiomeId) -> (usize, usize) {
    match biome {
        BiomeId::Tundra => (MAX_TUNDRA_WOLVES, MAX_GOLEMS),
        BiomeId::Desert => (MAX_WOLVES, MAX_DESERT_GOLEMS),
        BiomeId::Taiga => (MAX_WOLVES + 1, MAX_GOLEMS),
        _ => (MAX_WOLVES, MAX_GOLEMS),
    }
}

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
const LOOT_WOLF: [(usize, u32); 2] = [
    (crate::catalog::ITEM_RAW_MEAT, 2),
    (crate::catalog::ITEM_LEATHER, 2),
];
const LOOT_GOLEM: [(usize, u32); 2] = [
    (1, 4), // catalog item 1 = TAS BLOK (material::STONE)
    (crate::catalog::ITEM_IRON_ORE, 2),
];
const LOOT_CAVE_CRAWLER: [(usize, u32); 2] = [
    (crate::catalog::ITEM_FIBER, 2),
    (crate::catalog::ITEM_COPPER_ORE, 1),
];
const LOOT_CRYSTAL_GOLEM: [(usize, u32); 2] = [
    (crate::catalog::ITEM_CRYSTAL_SHARD, 2),
    (crate::catalog::ITEM_GOLD_ORE, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WildlifeKind {
    Rabbit,
    Deer,
    Fish,
    Sheep,
    Cow,
    Wolf,
    StoneGolem,
    CaveCrawler,
    CrystalGolem,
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
            WildlifeKind::Wolf => SPECIES_ANIMAL_WOLF,
            WildlifeKind::StoneGolem => SPECIES_ANIMAL_GOLEM,
            WildlifeKind::CaveCrawler => SPECIES_ANIMAL_CAVE_CRAWLER,
            WildlifeKind::CrystalGolem => SPECIES_ANIMAL_CRYSTAL_GOLEM,
        }
    }

    #[inline]
    pub fn is_docile(self) -> bool {
        matches!(self, WildlifeKind::Sheep | WildlifeKind::Cow)
    }

    #[inline]
    pub fn is_hostile(self) -> bool {
        matches!(
            self,
            WildlifeKind::Wolf
                | WildlifeKind::StoneGolem
                | WildlifeKind::CaveCrawler
                | WildlifeKind::CrystalGolem
        )
    }

    #[inline]
    pub fn is_underground(self) -> bool {
        matches!(self, WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem)
    }

    #[inline]
    pub fn is_heavy_attacker(self) -> bool {
        matches!(self, WildlifeKind::StoneGolem | WildlifeKind::CrystalGolem)
    }

    #[inline]
    pub fn is_crystal_armored(self) -> bool {
        matches!(self, WildlifeKind::CrystalGolem)
    }

    #[inline]
    pub fn fears_light(self) -> bool {
        matches!(self, WildlifeKind::Wolf | WildlifeKind::CaveCrawler)
    }

    #[inline]
    pub fn max_hp(self) -> u8 {
        match self {
            WildlifeKind::Rabbit => 2,
            WildlifeKind::Deer => 4,
            WildlifeKind::Fish => 2,
            WildlifeKind::Sheep => 4,
            WildlifeKind::Cow => 6,
            WildlifeKind::Wolf => 6,
            WildlifeKind::StoneGolem => 14,
            WildlifeKind::CaveCrawler => 8,
            WildlifeKind::CrystalGolem => 26,
        }
    }

    #[inline]
    pub fn attack_damage(self) -> f32 {
        match self {
            WildlifeKind::Wolf => 14.0,
            WildlifeKind::StoneGolem => 24.0,
            WildlifeKind::CaveCrawler => 12.0,
            WildlifeKind::CrystalGolem => 30.0,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn attack_cooldown_s(self) -> f32 {
        match self {
            WildlifeKind::Wolf => 1.3,
            WildlifeKind::StoneGolem => 2.1,
            WildlifeKind::CaveCrawler => 1.05,
            WildlifeKind::CrystalGolem => 2.25,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn attack_range_m(self) -> f32 {
        match self {
            WildlifeKind::Wolf => 2.1,
            WildlifeKind::StoneGolem => 2.8,
            WildlifeKind::CaveCrawler => 1.9,
            WildlifeKind::CrystalGolem => 3.1,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn aggro_range_m(self) -> f32 {
        match self {
            WildlifeKind::Wolf => 22.0,
            WildlifeKind::StoneGolem => 16.0,
            WildlifeKind::CaveCrawler => 20.0,
            WildlifeKind::CrystalGolem => 18.0,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn attack_knockback_speed(self) -> f32 {
        match self {
            WildlifeKind::Wolf => 5.5,
            WildlifeKind::StoneGolem => 10.5,
            WildlifeKind::CaveCrawler => 4.2,
            WildlifeKind::CrystalGolem => 12.5,
            _ => 0.0,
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
            WildlifeKind::Wolf => 2,
            WildlifeKind::StoneGolem | WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem => 0,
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
            WildlifeKind::Wolf => &LOOT_WOLF,
            WildlifeKind::StoneGolem => &LOOT_GOLEM,
            WildlifeKind::CaveCrawler => &LOOT_CAVE_CRAWLER,
            WildlifeKind::CrystalGolem => &LOOT_CRYSTAL_GOLEM,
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
            WildlifeKind::Wolf => 0.68,
            WildlifeKind::StoneGolem => 1.15,
            WildlifeKind::CaveCrawler => 0.58,
            WildlifeKind::CrystalGolem => 1.25,
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub fn hit_radius_m(self) -> f32 {
        self.hit_radius()
    }

    #[inline]
    pub fn hit_center_y_offset(self) -> f32 {
        match self {
            WildlifeKind::Rabbit => 0.24,
            WildlifeKind::Deer => 0.78,
            WildlifeKind::Fish => 0.0,
            WildlifeKind::Sheep => 0.56,
            WildlifeKind::Cow => 0.78,
            WildlifeKind::Wolf => 0.52,
            WildlifeKind::StoneGolem => 1.12,
            WildlifeKind::CaveCrawler => 0.34,
            WildlifeKind::CrystalGolem => 1.24,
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
            WildlifeKind::Wolf => 2.3,
            WildlifeKind::StoneGolem => 1.35,
            WildlifeKind::CaveCrawler => 2.6,
            WildlifeKind::CrystalGolem => 1.25,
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
            WildlifeKind::Wolf => 4.6,
            WildlifeKind::StoneGolem => 2.5,
            WildlifeKind::CaveCrawler => 5.8,
            WildlifeKind::CrystalGolem => 2.4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostileAttackEvent {
    pub entity_idx: usize,
    pub pos: Vec3,
    pub damage: f32,
    pub knockback_dir: Vec3,
    pub knockback_speed: f32,
    pub kind: WildlifeKind,
    pub heavy: bool,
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
    pub hit_flash_t: f32,
    pub attack_cd_t: f32,
    pub kb_vel: Vec3,
    pub hitstop_t: f32,
    pub hop_y: f32,
    pub hop_vy: f32,
    pub windup_t: f32,
    pub stun_t: f32,
}

#[derive(Default)]
pub struct WildlifeSystem {
    pub entities: Vec<WildlifeEntity>,
    spawned: bool,
    rng_state: u64,
    spawn_cooldown: f32,
    hostile_spawn_cooldown: f32,
    cave_spawn_cooldown: f32,
    last_seed: Option<u64>,
    pub surface_hibernated: bool,
    surface_hibernate_time_s: f64,
    pub ignore_player: bool,
}

impl WildlifeSystem {
    pub fn new() -> Self {
        Self {
            entities: Vec::new(),
            spawned: false,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            spawn_cooldown: 0.0,
            hostile_spawn_cooldown: 0.0,
            cave_spawn_cooldown: 0.0,
            last_seed: None,
            surface_hibernated: false,
            surface_hibernate_time_s: 0.0,
            ignore_player: false,
        }
    }

    pub fn set_surface_hibernated(
        &mut self,
        hibernated: bool,
        now_s: f64,
        ground_h: impl Fn(f32, f32) -> f32,
    ) {
        if hibernated == self.surface_hibernated {
            return;
        }
        if hibernated {
            self.surface_hibernated = true;
            self.surface_hibernate_time_s = now_s;
        } else {
            let elapsed = (now_s - self.surface_hibernate_time_s).clamp(0.0, 300.0) as f32;
            for (idx, e) in self.entities.iter_mut().enumerate() {
                if e.kind.is_underground() {
                    continue;
                }
                e.attack_cd_t = (e.attack_cd_t - elapsed).max(0.0);
                e.stun_t = (e.stun_t - elapsed).max(0.0);
                e.timer = (e.timer - elapsed).max(0.0);
                if e.fleeing && e.timer <= 0.0 {
                    e.fleeing = false;
                }
                let max_offset = (elapsed * 0.35).min(18.0);
                if max_offset > 0.0 && e.kind != WildlifeKind::Fish {
                    let angle = (idx as f32 * 2.399_963 + e.bob_phase) % std::f32::consts::TAU;
                    let dist = max_offset * (0.25 + 0.75 * ((idx as f32 * 0.618_034).fract()));
                    let nx = e.pos.x + angle.cos() * dist;
                    let nz = e.pos.z + angle.sin() * dist;
                    let ny = ground_h(nx, nz);
                    if ny.is_finite() && ny > LANDSCAPE_WATER_Y_M + 0.3 {
                        e.pos.x = nx;
                        e.pos.y = ny;
                        e.pos.z = nz;
                    }
                }
            }
            self.surface_hibernated = false;
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.spawned = false;
        self.spawn_cooldown = 0.0;
        self.hostile_spawn_cooldown = 0.0;
        self.cave_spawn_cooldown = 0.0;
    }

    #[inline]
    pub fn entity_kind(&self, idx: usize) -> Option<WildlifeKind> {
        self.entities.get(idx).map(|e| e.kind)
    }

    /// Stuns a hostile entity (e.g. from a perfect shield parry), cancelling any active windup.
    pub fn stun_entity(&mut self, idx: usize, duration_s: f32) {
        if !duration_s.is_finite() || duration_s <= 0.0 {
            return;
        }
        let Some(e) = self.entities.get_mut(idx) else {
            return;
        };
        e.stun_t = e.stun_t.max(duration_s);
        e.windup_t = 0.0;
        e.attack_cd_t = e.attack_cd_t.max(0.6);
        e.hitstop_t = e.hitstop_t.max(0.09);
        let back = -Self::forward_from_yaw(e.yaw);
        e.kb_vel = back * 3.8;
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
        if center.y > LANDSCAPE_WATER_Y_M + 140.0 {
            return;
        }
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
            if h < LANDSCAPE_WATER_Y_M + 1.0 || h > LANDSCAPE_WATER_Y_M + 135.0 {
                continue;
            }
            let hx = sample_landscape_height_m(wx + 2.0, wz, seed);
            let hz = sample_landscape_height_m(wx, wz + 2.0, seed);
            if ((hx - h).abs() + (hz - h).abs()) * 0.5 > 0.45 {
                continue;
            }
            let biome = sample_biome_at(wx, wz, seed);
            let roll = self.next_f32();
            let Some(kind) = pick_land_animal_for_biome(biome, h, roll) else {
                continue;
            };
            let t = self.next_f32();
            let tint = biome_animal_tint(kind, biome, t);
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
                hit_flash_t: 0.0,
                attack_cd_t: 0.0,
                kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
            });
            land_count += 1;
        }

        // 2. Fish schools (2-4 fish of the same species/color) in water around the player.
        let mut f_attempts = 0usize;
        let mut school_idx = 0usize;
        while fish_count < MAX_FISH && f_attempts < 240 {
            f_attempts += 1;
            let ang = self.next_f32() * std::f32::consts::TAU;
            let dist = 6.0 + self.next_f32() * 52.0;
            let bx = center.x + ang.cos() * dist;
            let bz = center.z + ang.sin() * dist;
            let bh = sample_landscape_height_m(bx, bz, seed);
            let bdepth = LANDSCAPE_WATER_Y_M - bh;
            if bdepth <= 0.7 {
                continue;
            }
            let fish_tint = match school_idx % 4 {
                0 => [1.38, 0.48, 0.14], // Palyaço / Turuncu balık
                1 => [0.16, 0.68, 1.38], // Kral mavisi tang
                2 => [1.36, 1.02, 0.18], // Altın koi / Sarı balık
                _ => [1.28, 0.42, 0.68], // Mercan pembesi balık
            };
            school_idx += 1;
            let school_size = (2 + (self.next_f32() * 3.0) as usize).min(4).min(MAX_FISH - fish_count);
            let base_yaw = self.next_f32() * std::f32::consts::TAU;
            for si in 0..school_size {
                let s_ang = self.next_f32() * std::f32::consts::TAU;
                let s_rad = if si == 0 { 0.0 } else { 0.8 + self.next_f32() * 1.4 };
                let wx = bx + s_ang.cos() * s_rad;
                let wz = bz + s_ang.sin() * s_rad;
                let h = sample_landscape_height_m(wx, wz, seed);
                let depth = LANDSCAPE_WATER_Y_M - h;
                if depth <= 0.7 {
                    continue;
                }
                let min_y = h + 0.25;
                let max_y = LANDSCAPE_WATER_Y_M - 0.25;
                let wy = min_y + self.next_f32() * (max_y - min_y).max(0.0);
                let yaw = base_yaw + (self.next_f32() - 0.5) * 0.45;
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
                    tint: fish_tint,
                    hit_flash_t: 0.0,
                    attack_cd_t: 0.0,
                    kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
                });
                fish_count += 1;
            }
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
        if !next_h.is_finite() {
            return false;
        }
        match kind {
            WildlifeKind::Rabbit
            | WildlifeKind::Deer
            | WildlifeKind::Sheep
            | WildlifeKind::Cow
            | WildlifeKind::Wolf
            | WildlifeKind::StoneGolem => {
                next_h > LANDSCAPE_WATER_Y_M + 0.6 && next_h <= LANDSCAPE_WATER_Y_M + 135.0
            }
            WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem => true,
            WildlifeKind::Fish => LANDSCAPE_WATER_Y_M - next_h > 0.65,
        }
    }

    /// Searches vertically around `ref_y` inside cave volume for a solid floor with headroom.
    fn probe_cave_floor(
        wx: f32,
        ref_y: f32,
        wz: f32,
        surf_h: f32,
        headroom_m: f32,
        seed: u64,
    ) -> Option<f32> {
        let mut best: Option<f32> = None;
        let mut best_dy = f32::MAX;
        let mut step = -4i32;
        while step <= 4 {
            let wy = ref_y + step as f32 * 0.5;
            step += 1;
            let floor_solid =
                !mirugeng_voxel::is_cave_air(wx, wy - 0.5, wz, surf_h, LANDSCAPE_WATER_Y_M, seed);
            let body_clear =
                mirugeng_voxel::is_cave_air(wx, wy + 0.25, wz, surf_h, LANDSCAPE_WATER_Y_M, seed);
            let head_clear = mirugeng_voxel::is_cave_air(
                wx,
                wy + headroom_m,
                wz,
                surf_h,
                LANDSCAPE_WATER_Y_M,
                seed,
            );
            if floor_solid && body_clear && head_clear {
                let dy = (wy - ref_y).abs();
                if dy < best_dy {
                    best_dy = dy;
                    best = Some(wy);
                }
            }
        }
        best
    }

    fn choose_clear_yaw_cave(
        pos: Vec3,
        desired_yaw: f32,
        step_dist: f32,
        headroom_m: f32,
        seed: u64,
        terrain_height: &impl Fn(f32, f32) -> f32,
    ) -> f32 {
        let mut chosen_yaw = desired_yaw;
        for offset in [
            0.0f32,
            0.65,
            -0.65,
            1.25,
            -1.25,
            1.9,
            -1.9,
            std::f32::consts::PI,
        ] {
            let cand_yaw = desired_yaw + offset;
            let cand_fwd = Self::forward_from_yaw(cand_yaw);
            let cx = pos.x + cand_fwd.x * step_dist;
            let cz = pos.z + cand_fwd.z * step_dist;
            let surf_h = terrain_height(cx, cz);
            if Self::probe_cave_floor(cx, pos.y, cz, surf_h, headroom_m, seed).is_some() {
                chosen_yaw = cand_yaw;
                break;
            }
        }
        chosen_yaw
    }

    #[inline]
    fn nearest_light(pos: Vec3, light_sources: &[Vec3]) -> Option<(Vec3, f32)> {
        let mut best: Option<(Vec3, f32)> = None;
        for &ls in light_sources {
            if !ls.is_finite() {
                continue;
            }
            let d2 = (pos - ls).length_squared();
            if best.is_none_or(|(_, bd2)| d2 < bd2) {
                best = Some((ls, d2));
            }
        }
        best.map(|(p, d2)| (p, d2.sqrt()))
    }

    fn choose_clear_yaw(
        pos: Vec3,
        desired_yaw: f32,
        step_dist: f32,
        kind: WildlifeKind,
        terrain_height: &impl Fn(f32, f32) -> f32,
    ) -> f32 {
        let mut chosen_yaw = desired_yaw;
        for offset in [
            0.0f32,
            0.65,
            -0.65,
            1.25,
            -1.25,
            1.9,
            -1.9,
            std::f32::consts::PI,
        ] {
            let cand_yaw = desired_yaw + offset;
            let cand_fwd = Self::forward_from_yaw(cand_yaw);
            let cx = pos.x + cand_fwd.x * step_dist;
            let cz = pos.z + cand_fwd.z * step_dist;
            let ch = terrain_height(cx, cz);
            if Self::is_valid_step(kind, ch) {
                chosen_yaw = cand_yaw;
                break;
            }
        }
        chosen_yaw
    }

    fn spawn_night_hostiles(
        &mut self,
        player_pos: Vec3,
        light_sources: &[Vec3],
        blueprint: &IslandBlueprint,
        terrain_height: &impl Fn(f32, f32) -> f32,
    ) {
        if player_pos.y > LANDSCAPE_WATER_Y_M + 140.0 {
            return;
        }
        let mut wolves = 0usize;
        let mut golems = 0usize;
        for e in &self.entities {
            match e.kind {
                WildlifeKind::Wolf => wolves += 1,
                WildlifeKind::StoneGolem => golems += 1,
                _ => {}
            }
        }
        let seed = self.last_seed.unwrap_or(mirugeng_voxel::DEFAULT_WORLD_SEED);
        let player_biome = sample_biome_at(player_pos.x, player_pos.z, seed);
        let (max_wolves, max_golems) = hostile_caps_for_biome(player_biome);
        if wolves >= max_wolves && golems >= max_golems {
            return;
        }
        let (lk_x, lk_z) = blueprint.to_world(blueprint.lake.0, blueprint.lake.1);
        let lake_r2 = (blueprint.lake.2.max(8.0)) * (blueprint.lake.2.max(8.0));

        let mut try_spawn = |kind: WildlifeKind, min_r: f32, max_r: f32, min_light_r: f32| {
            let mut attempts = 0usize;
            while attempts < 24 {
                attempts += 1;
                let ang = self.next_f32() * std::f32::consts::TAU;
                let dist = min_r + self.next_f32() * (max_r - min_r);
                let wx = player_pos.x + ang.cos() * dist;
                let wz = player_pos.z + ang.sin() * dist;
                if (wx - lk_x) * (wx - lk_x) + (wz - lk_z) * (wz - lk_z) < lake_r2 {
                    continue;
                }
                let h = terrain_height(wx, wz);
                if !Self::is_valid_step(kind, h)
                    || h < LANDSCAPE_WATER_Y_M + 1.0
                    || h > LANDSCAPE_WATER_Y_M + 135.0
                {
                    continue;
                }
                let hx = terrain_height(wx + 2.0, wz);
                let hz = terrain_height(wx, wz + 2.0);
                if !hx.is_finite()
                    || !hz.is_finite()
                    || ((hx - h).abs() + (hz - h).abs()) * 0.5 > 0.9
                {
                    continue;
                }
                let cand_pos = Vec3::new(wx, h, wz);
                if let Some((_, ld)) = Self::nearest_light(cand_pos, light_sources) {
                    if ld < min_light_r {
                        continue;
                    }
                }
                let t = self.next_f32();
                let spawn_biome = sample_biome_at(wx, wz, seed);
                let tint = biome_animal_tint(kind, spawn_biome, t);
                let yaw = self.next_f32() * std::f32::consts::TAU;
                let timer = 1.5 + self.next_f32() * 3.0;
                let bob_phase = self.next_f32() * std::f32::consts::TAU;
                self.entities.push(WildlifeEntity {
                    kind,
                    pos: cand_pos,
                    yaw,
                    hp: kind.max_hp(),
                    fleeing: false,
                    grazing: false,
                    timer,
                    bob_phase,
                    tint,
                    hit_flash_t: 0.0,
                    attack_cd_t: 0.4,
                    kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
                });
                return true;
            }
            false
        };

        while wolves < max_wolves {
            if !try_spawn(WildlifeKind::Wolf, 20.0, 48.0, LIGHT_FEAR_RADIUS_M) {
                break;
            }
            wolves += 1;
        }
        while golems < max_golems {
            if !try_spawn(WildlifeKind::StoneGolem, 24.0, 56.0, LIGHT_FEAR_RADIUS_M + 3.0) {
                break;
            }
            golems += 1;
        }
    }

    /// Spawns underground cave enemies (CaveCrawler, CrystalGolem) regardless of time of day.
    /// Never spawns on the surface or on sky islands.
    fn spawn_cave_hostiles(
        &mut self,
        player_pos: Vec3,
        light_sources: &[Vec3],
        terrain_height: &impl Fn(f32, f32) -> f32,
    ) {
        let player_surf = terrain_height(player_pos.x, player_pos.z);
        if player_pos.y > player_surf - 8.0 || player_pos.y >= LANDSCAPE_WATER_Y_M + 140.0 {
            return;
        }
        let seed = self.last_seed.unwrap_or(mirugeng_voxel::DEFAULT_WORLD_SEED);
        let mut crawlers = 0usize;
        let mut crystal_golems = 0usize;
        for e in &self.entities {
            match e.kind {
                WildlifeKind::CaveCrawler => crawlers += 1,
                WildlifeKind::CrystalGolem => crystal_golems += 1,
                _ => {}
            }
        }
        if crawlers >= MAX_CAVE_CRAWLERS && crystal_golems >= MAX_CRYSTAL_GOLEMS {
            return;
        }

        let mut try_spawn_cave =
            |kind: WildlifeKind, min_r: f32, max_r: f32, max_y: f32, min_y: f32, v_spread: f32, headroom: f32, min_light_r: f32| {
                let mut attempts = 0usize;
                while attempts < 24 {
                    attempts += 1;
                    let ang = self.next_f32() * std::f32::consts::TAU;
                    let dist = min_r + self.next_f32() * (max_r - min_r);
                    let wx = player_pos.x + ang.cos() * dist;
                    let wz = player_pos.z + ang.sin() * dist;
                    let ref_y = player_pos.y + (self.next_f32() * 2.0 - 1.0) * v_spread;
                    if ref_y > max_y || ref_y < min_y {
                        continue;
                    }
                    let surf_h = terrain_height(wx, wz);
                    let Some(wy) = Self::probe_cave_floor(wx, ref_y, wz, surf_h, headroom, seed) else {
                        continue;
                    };
                    if wy > max_y || wy < min_y {
                        continue;
                    }
                    let cand_pos = Vec3::new(wx, wy, wz);
                    if let Some((_, ld)) = Self::nearest_light(cand_pos, light_sources) {
                        if ld < min_light_r {
                            continue;
                        }
                    }
                    let t = self.next_f32();
                    let spawn_biome = sample_biome_at(wx, wz, seed);
                    let tint = biome_animal_tint(kind, spawn_biome, t);
                    let yaw = self.next_f32() * std::f32::consts::TAU;
                    let timer = 1.5 + self.next_f32() * 3.0;
                    let bob_phase = self.next_f32() * std::f32::consts::TAU;
                    self.entities.push(WildlifeEntity {
                        kind,
                        pos: cand_pos,
                        yaw,
                        hp: kind.max_hp(),
                        fleeing: false,
                        grazing: false,
                        timer,
                        bob_phase,
                        tint,
                        hit_flash_t: 0.0,
                        attack_cd_t: 0.45,
                        kb_vel: Vec3::ZERO,
                        hitstop_t: 0.0,
                        hop_y: 0.0,
                        hop_vy: 0.0,
                        windup_t: 0.0,
                        stun_t: 0.0,
                    });
                    return true;
                }
                false
            };

        let crawler_max_y = (player_surf - 8.0).min(LANDSCAPE_WATER_Y_M - 4.0);
        if player_pos.y <= crawler_max_y && player_pos.y >= -90.0 {
            while crawlers < MAX_CAVE_CRAWLERS {
                if !try_spawn_cave(
                    WildlifeKind::CaveCrawler,
                    12.0,
                    34.0,
                    crawler_max_y,
                    -90.0,
                    5.0,
                    1.6,
                    LIGHT_FEAR_RADIUS_M,
                ) {
                    break;
                }
                crawlers += 1;
            }
        }
        if player_pos.y <= mirugeng_voxel::DEEPSLATE_START_Y_M + 4.0 {
            while crystal_golems < MAX_CRYSTAL_GOLEMS {
                if !try_spawn_cave(
                    WildlifeKind::CrystalGolem,
                    14.0,
                    36.0,
                    mirugeng_voxel::DEEPSLATE_START_Y_M,
                    -124.0,
                    6.0,
                    2.4,
                    LIGHT_FEAR_RADIUS_M + 2.0,
                ) {
                    break;
                }
                crystal_golems += 1;
            }
        }
    }

    #[allow(dead_code)]
    pub fn update(&mut self, dt: f32, player_pos: Vec3, seed: u64) {
        self.last_seed = Some(seed);
        let _ = self.update_internal(
            dt,
            player_pos,
            false,
            false,
            false,
            &[],
            None,
            |x, z| sample_landscape_height_m(x, z, seed),
        );
    }

    /// Night-aware update supporting hostile Wolf & StoneGolem spawning, light repulsion,
    /// chase/attack events, knockback velocity decay, and hit-flash timers.
    pub fn update_with_threats(
        &mut self,
        dt: f32,
        player_pos: Vec3,
        is_night: bool,
        light_sources: &[Vec3],
        blueprint: &IslandBlueprint,
        terrain_height: impl Fn(f32, f32) -> f32,
    ) -> Vec<HostileAttackEvent> {
        self.update_internal(
            dt,
            player_pos,
            is_night,
            is_night,
            !is_night,
            light_sources,
            Some(blueprint),
            terrain_height,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn update_internal(
        &mut self,
        dt: f32,
        player_pos: Vec3,
        is_night: bool,
        allow_hostile_spawn: bool,
        despawn_hostiles_far: bool,
        light_sources: &[Vec3],
        blueprint: Option<&IslandBlueprint>,
        terrain_height: impl Fn(f32, f32) -> f32,
    ) -> Vec<HostileAttackEvent> {
        let mut attacks = Vec::new();
        if !dt.is_finite() || !player_pos.is_finite() {
            return attacks;
        }
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return attacks;
        }
        self.spawn_cooldown = (self.spawn_cooldown - dt).max(0.0);
        self.hostile_spawn_cooldown = (self.hostile_spawn_cooldown - dt).max(0.0);
        self.cave_spawn_cooldown = (self.cave_spawn_cooldown - dt).max(0.0);

        if !self.surface_hibernated && allow_hostile_spawn && is_night && self.hostile_spawn_cooldown <= 0.0 {
            if let Some(bp) = blueprint {
                self.spawn_night_hostiles(player_pos, light_sources, bp, &terrain_height);
                self.hostile_spawn_cooldown = 2.5;
            }
        }
        if blueprint.is_some() && self.cave_spawn_cooldown <= 0.0 {
            self.spawn_cave_hostiles(player_pos, light_sources, &terrain_height);
            self.cave_spawn_cooldown = 2.8;
        }

        let player_surf_h = terrain_height(player_pos.x, player_pos.z);
        let player_back_on_surface = player_pos.y > player_surf_h - 4.0;
        let cave_seed_opt = self.last_seed;
        let player_near_light = Self::nearest_light(player_pos, light_sources)
            .is_some_and(|(_, d)| d < LIGHT_NO_LUNGE_RADIUS_M);

        let mut i = 0usize;
        while i < self.entities.len() {
            if self.surface_hibernated && !self.entities[i].kind.is_underground() {
                i += 1;
                continue;
            }
            // Tick timers & damped knockback impulse before steering.
            {
                let e = &mut self.entities[i];
                e.hit_flash_t = (e.hit_flash_t - dt).max(0.0);
                e.attack_cd_t = (e.attack_cd_t - dt).max(0.0);
                e.stun_t = (e.stun_t - dt).max(0.0);
                if e.stun_t > 0.0 {
                    e.windup_t = 0.0;
                }
                if e.hitstop_t > 0.0 {
                    e.hitstop_t = (e.hitstop_t - dt).max(0.0);
                    i += 1;
                    continue;
                }
                if e.hop_y > 0.0 || e.hop_vy > 0.0 {
                    e.hop_y += e.hop_vy * dt;
                    e.hop_vy -= 18.0 * dt;
                    if e.hop_y <= 0.0 {
                        e.hop_y = 0.0;
                        e.hop_vy = 0.0;
                    }
                }
                if e.kb_vel.is_finite() && e.kb_vel.length_squared() > 0.0025 {
                    let kb_x = e.pos.x + e.kb_vel.x * dt;
                    let kb_z = e.pos.z + e.kb_vel.z * dt;
                    let kb_h = terrain_height(kb_x, kb_z);
                    if e.kind.is_underground() {
                        if let Some(seed) = cave_seed_opt {
                            let headroom = if e.kind == WildlifeKind::CrystalGolem { 2.4 } else { 1.6 };
                            if let Some(cy) = Self::probe_cave_floor(kb_x, e.pos.y, kb_z, kb_h, headroom, seed) {
                                e.pos.x = kb_x;
                                e.pos.z = kb_z;
                                e.pos.y = cy;
                            } else {
                                e.kb_vel = Vec3::ZERO;
                            }
                        } else {
                            e.pos.x = kb_x;
                            e.pos.z = kb_z;
                        }
                    } else if Self::is_valid_step(e.kind, kb_h) {
                        e.pos.x = kb_x;
                        e.pos.z = kb_z;
                        if e.kind != WildlifeKind::Fish {
                            e.pos.y = kb_h;
                        } else {
                            let min_y = kb_h + 0.25;
                            let max_y = LANDSCAPE_WATER_Y_M - 0.25;
                            e.pos.y = e.pos.y.clamp(min_y, max_y.max(min_y));
                        }
                    } else {
                        e.kb_vel = Vec3::ZERO;
                    }
                    e.kb_vel *= (-5.5 * dt).exp();
                    if e.kb_vel.length_squared() <= 0.0025 {
                        e.kb_vel = Vec3::ZERO;
                    }
                } else {
                    e.kb_vel = Vec3::ZERO;
                }
            }

            if self.entities[i].kind.is_underground() {
                let d_player = (self.entities[i].pos - player_pos).length();
                if d_player > CAVE_DESPAWN_DIST_M || (player_back_on_surface && d_player > 26.0) {
                    self.entities.swap_remove(i);
                    continue;
                }
            } else if despawn_hostiles_far && self.entities[i].kind.is_hostile() {
                let d_player = (self.entities[i].pos - player_pos).length();
                if d_player > HOSTILE_DAY_DESPAWN_DIST_M {
                    self.entities.swap_remove(i);
                    continue;
                }
            }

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
            let hostile = e.kind.is_hostile();
            e.timer -= dt;
            e.bob_phase += dt * if e.stun_t > 0.0 {
                1.5
            } else if e.fleeing {
                11.0
            } else if e.grazing {
                2.0
            } else if e.kind.is_heavy_attacker() {
                2.8
            } else {
                4.2
            };

            let mut move_speed = e.kind.walk_speed();

            if hostile {
                e.grazing = false;
                if e.stun_t > 0.0 {
                    // Stunned (e.g. from perfect shield parry): cannot steer or attack.
                    e.windup_t = 0.0;
                    i += 1;
                    continue;
                }
                let to_player_xz = Vec3::new(player_pos.x - e.pos.x, 0.0, player_pos.z - e.pos.z);
                let dist_xz = to_player_xz.length();
                let dy_player = (player_pos.y - e.pos.y).abs();
                let underground = e.kind.is_underground();
                let fears_light = e.kind.fears_light();
                let heavy_attacker = e.kind.is_heavy_attacker();
                let cave_headroom = if e.kind == WildlifeKind::CrystalGolem { 2.4 } else { 1.6 };
                let nearest_flame = if fears_light {
                    Self::nearest_light(e.pos, light_sources)
                } else {
                    None
                };
                let pick_yaw = |pos: Vec3, desired_yaw: f32, step_d: f32, kind: WildlifeKind| {
                    if underground {
                        if let Some(seed) = cave_seed_opt {
                            return Self::choose_clear_yaw_cave(
                                pos,
                                desired_yaw,
                                step_d,
                                cave_headroom,
                                seed,
                                &terrain_height,
                            );
                        }
                        return desired_yaw;
                    }
                    Self::choose_clear_yaw(pos, desired_yaw, step_d, kind, &terrain_height)
                };

                if heavy_attacker && e.windup_t > 0.0 {
                    // Active telegraph windup: face player, stay rooted until strike releases.
                    e.windup_t = (e.windup_t - dt).max(0.0);
                    if dist_xz > 0.01 {
                        e.yaw = Self::yaw_from_dir(to_player_xz.x, to_player_xz.z);
                    }
                    move_speed = 0.0;
                    if e.windup_t <= 0.0 {
                        if dist_xz <= e.kind.attack_range_m() + 0.65 && dy_player < 3.0 {
                            let kb_dir = if dist_xz > 0.001 {
                                to_player_xz / dist_xz
                            } else {
                                Self::forward_from_yaw(e.yaw)
                            };
                            attacks.push(HostileAttackEvent {
                                entity_idx: i,
                                pos: e.pos + Vec3::Y * e.kind.hit_center_y_offset(),
                                damage: e.kind.attack_damage(),
                                knockback_dir: kb_dir,
                                knockback_speed: e.kind.attack_knockback_speed(),
                                kind: e.kind,
                                heavy: true,
                            });
                            e.attack_cd_t = e.kind.attack_cooldown_s();
                        } else {
                            e.attack_cd_t = e.kind.attack_cooldown_s() * 0.55;
                        }
                    }
                } else if let Some((flame_pos, _)) =
                    nearest_flame.filter(|&(_, d)| d < LIGHT_FEAR_RADIUS_M)
                {
                    // Light-fearing hostiles (Wolf, CaveCrawler) recoil from torches/campfires.
                    e.fleeing = true;
                    let away = Vec3::new(e.pos.x - flame_pos.x, 0.0, e.pos.z - flame_pos.z)
                        .normalize_or_zero();
                    let away_dir = if away.length_squared() > 0.01 {
                        away
                    } else if dist_xz > 0.01 {
                        -to_player_xz / dist_xz
                    } else {
                        Self::forward_from_yaw(e.yaw)
                    };
                    move_speed = e.kind.flee_speed();
                    let desired_yaw = Self::yaw_from_dir(away_dir.x, away_dir.z);
                    e.yaw = pick_yaw(e.pos, desired_yaw, move_speed * dt, e.kind);
                } else if !is_night && !underground {
                    // During daytime, surface hostiles retreat gently away from the player until despawn.
                    e.fleeing = true;
                    move_speed = e.kind.walk_speed();
                    if dist_xz > 0.01 {
                        let away = -to_player_xz / dist_xz;
                        let desired_yaw = Self::yaw_from_dir(away.x, away.z);
                        e.yaw = pick_yaw(e.pos, desired_yaw, move_speed * dt, e.kind);
                    } else if turn_now {
                        e.yaw += rand_yaw;
                        e.timer = rand_timer;
                    }
                } else if self.ignore_player {
                    e.windup_t = 0.0;
                    e.fleeing = false;
                    move_speed = e.kind.walk_speed();
                    if turn_now {
                        e.yaw += rand_yaw;
                        e.timer = rand_timer;
                    }
                } else if dist_xz <= e.kind.aggro_range_m() {
                    let blocked_by_fire = fears_light && player_near_light;
                    if blocked_by_fire && dist_xz < LIGHT_FEAR_RADIUS_M {
                        e.fleeing = true;
                        move_speed = e.kind.flee_speed();
                        if dist_xz > 0.01 {
                            let away = -to_player_xz / dist_xz;
                            let desired_yaw = Self::yaw_from_dir(away.x, away.z);
                            e.yaw = pick_yaw(e.pos, desired_yaw, move_speed * dt, e.kind);
                        }
                    } else {
                        e.fleeing = true;
                        if dist_xz > 0.01 {
                            let dir = to_player_xz / dist_xz;
                            let desired_yaw = Self::yaw_from_dir(dir.x, dir.z);
                            e.yaw = pick_yaw(e.pos, desired_yaw, e.kind.flee_speed() * dt, e.kind);
                        }
                        let stop_dist = e.kind.attack_range_m() * 0.72;
                        move_speed = if dist_xz > stop_dist {
                            e.kind.flee_speed()
                        } else {
                            0.0
                        };
                        if !blocked_by_fire
                            && dist_xz <= e.kind.attack_range_m()
                            && dy_player < 2.8
                            && e.attack_cd_t <= 0.0
                        {
                            if heavy_attacker {
                                // Begin telegraph windup so the player can parry or dodge!
                                e.windup_t = HEAVY_WINDUP_DURATION_S;
                                e.hop_vy = 1.4;
                                move_speed = 0.0;
                            } else {
                                let kb_dir = if dist_xz > 0.001 {
                                    to_player_xz / dist_xz
                                } else {
                                    Self::forward_from_yaw(e.yaw)
                                };
                                attacks.push(HostileAttackEvent {
                                    entity_idx: i,
                                    pos: e.pos + Vec3::Y * e.kind.hit_center_y_offset(),
                                    damage: e.kind.attack_damage(),
                                    knockback_dir: kb_dir,
                                    knockback_speed: e.kind.attack_knockback_speed(),
                                    kind: e.kind,
                                    heavy: false,
                                });
                                e.attack_cd_t = e.kind.attack_cooldown_s();
                            }
                        }
                    }
                } else {
                    e.fleeing = false;
                    move_speed = e.kind.walk_speed();
                    if turn_now {
                        e.yaw += rand_yaw;
                        e.timer = rand_timer;
                    }
                }
            } else if docile {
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
                    i += 1;
                    continue;
                }
            } else {
                let to_player = Vec3::new(player_pos.x - e.pos.x, 0.0, player_pos.z - e.pos.z);
                let dist_sq = to_player.length_squared();
                let spook_r = match e.kind {
                    WildlifeKind::Rabbit => 5.5,
                    WildlifeKind::Deer => 7.5,
                    WildlifeKind::Fish => 4.0,
                    WildlifeKind::Sheep
                    | WildlifeKind::Cow
                    | WildlifeKind::Wolf
                    | WildlifeKind::StoneGolem
                    | WildlifeKind::CaveCrawler
                    | WildlifeKind::CrystalGolem => 0.0,
                };
                if !self.ignore_player && dist_sq < spook_r * spook_r && dist_sq > 0.0001 {
                    e.fleeing = true;
                    e.timer = 3.5;
                } else if e.fleeing && (self.ignore_player || e.timer <= 0.0) {
                    e.fleeing = false;
                }

                move_speed = if e.fleeing {
                    e.kind.flee_speed()
                } else {
                    e.kind.walk_speed()
                };
                let step_dist = move_speed * dt;

                if e.fleeing && dist_sq > 0.0001 {
                    let away = -to_player.normalize();
                    let desired_yaw = Self::yaw_from_dir(away.x, away.z);
                    // If fleeing directly away hits water/shore, steer tangentially instead of livelocking.
                    e.yaw = Self::choose_clear_yaw(e.pos, desired_yaw, step_dist, e.kind, &terrain_height);
                } else if turn_now {
                    e.yaw += rand_yaw;
                    e.timer = rand_timer;
                }
            }

            let step_dist = move_speed * dt;
            if step_dist > 0.0 {
                let fwd = Self::forward_from_yaw(e.yaw);
                let next_x = e.pos.x + fwd.x * step_dist;
                let next_z = e.pos.z + fwd.z * step_dist;
                let next_h = terrain_height(next_x, next_z);

                match e.kind {
                    WildlifeKind::Rabbit
                    | WildlifeKind::Deer
                    | WildlifeKind::Sheep
                    | WildlifeKind::Cow
                    | WildlifeKind::Wolf
                    | WildlifeKind::StoneGolem => {
                        if Self::is_valid_step(e.kind, next_h) {
                            e.pos.x = next_x;
                            e.pos.z = next_z;
                            e.pos.y = next_h;
                        } else if !e.fleeing {
                            e.yaw += std::f32::consts::PI * 0.65;
                            e.timer = 1.8;
                        }
                    }
                    WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem => {
                        if let Some(seed) = cave_seed_opt {
                            let headroom = if e.kind == WildlifeKind::CrystalGolem { 2.4 } else { 1.6 };
                            if let Some(cy) = Self::probe_cave_floor(next_x, e.pos.y, next_z, next_h, headroom, seed) {
                                e.pos.x = next_x;
                                e.pos.z = next_z;
                                e.pos.y = cy;
                            } else if !e.fleeing {
                                e.yaw += std::f32::consts::PI * 0.65;
                                e.timer = 1.6;
                            }
                        } else {
                            // Flat/unit-test mode without seed: keep current cave Y, never snap to surface.
                            e.pos.x = next_x;
                            e.pos.z = next_z;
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
            i += 1;
        }
        attacks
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
        e.hit_flash_t = HIT_FLASH_DURATION_S;
        e.hitstop_t = 0.075;
        let away = Vec3::new(e.pos.x - attacker_pos.x, 0.0, e.pos.z - attacker_pos.z)
            .normalize_or_zero();
        let kb_speed = match e.kind {
            WildlifeKind::CrystalGolem => 4.2,
            WildlifeKind::StoneGolem => 6.5,
            WildlifeKind::Wolf => 11.0,
            WildlifeKind::CaveCrawler => 9.8,
            WildlifeKind::Sheep | WildlifeKind::Cow => 8.5,
            _ => 10.5,
        };
        if away.length_squared() > 0.01 {
            e.kb_vel = away * kb_speed;
        }
        if e.kind != WildlifeKind::Fish {
            e.hop_vy = if e.kind.is_heavy_attacker() {
                1.8
            } else {
                3.8
            };
        }
        if e.kind.is_docile() {
            // Docile animals stay calm (stop grazing briefly, do not flee).
            e.fleeing = false;
            e.grazing = false;
            e.timer = 2.0;
            return None;
        }
        e.fleeing = true;
        e.timer = 4.5;
        if away.length_squared() > 0.1 {
            e.yaw = Self::yaw_from_dir(away.x, away.z);
            let next_x = e.pos.x + away.x * 0.45;
            let next_z = e.pos.z + away.z * 0.45;
            if let Some(seed) = self.last_seed {
                let next_h = sample_landscape_height_m(next_x, next_z, seed);
                match e.kind {
                    WildlifeKind::Rabbit
                    | WildlifeKind::Deer
                    | WildlifeKind::Sheep
                    | WildlifeKind::Cow
                    | WildlifeKind::Wolf
                    | WildlifeKind::StoneGolem => {
                        if Self::is_valid_step(e.kind, next_h) {
                            e.pos.x = next_x;
                            e.pos.z = next_z;
                            e.pos.y = next_h;
                        }
                    }
                    WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem => {
                        let headroom = if e.kind == WildlifeKind::CrystalGolem { 2.4 } else { 1.6 };
                        if let Some(cy) = Self::probe_cave_floor(next_x, e.pos.y, next_z, next_h, headroom, seed) {
                            e.pos.x = next_x;
                            e.pos.z = next_z;
                            e.pos.y = cy;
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

    /// Appends GPU instances for all live wildlife into species slots 73..=77, 79..=80, and 84..=85.
    pub fn append_flora_instances(&self, flora_lists: &mut [Vec<FloraInstance>]) {
        for e in &self.entities {
            if self.surface_hibernated && !e.kind.is_underground() {
                continue;
            }
            let slot = e.kind.species_slot();
            let Some(list) = flora_lists.get_mut(slot) else {
                continue;
            };
            let bob_y = if e.stun_t > 0.0 {
                0.0
            } else {
                match e.kind {
                    WildlifeKind::Rabbit => (e.bob_phase.sin().abs()) * if e.fleeing { 0.22 } else { 0.07 },
                    WildlifeKind::Deer => (e.bob_phase.sin().abs()) * if e.fleeing { 0.10 } else { 0.03 },
                    WildlifeKind::Fish => e.bob_phase.sin() * 0.18,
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
                    WildlifeKind::Wolf => (e.bob_phase.sin().abs()) * if e.fleeing { 0.09 } else { 0.03 },
                    WildlifeKind::CaveCrawler => (e.bob_phase.sin().abs()) * if e.fleeing { 0.05 } else { 0.02 },
                    WildlifeKind::StoneGolem | WildlifeKind::CrystalGolem => (e.bob_phase.sin().abs()) * 0.045,
                }
            };
            let mut tint_r = e.tint[0];
            let mut tint_g = e.tint[1];
            let mut tint_b = e.tint[2];
            let mut scale = 1.0f32;
            if e.stun_t > 0.0 {
                // Cool pale cyan-blue stun tint when parried.
                let s = (e.stun_t / PARRY_STUN_DURATION_S).clamp(0.0, 1.0);
                let w = 0.45 + 0.35 * s;
                tint_r = tint_r + (0.55 - tint_r) * w;
                tint_g = tint_g + (0.85 - tint_g) * w;
                tint_b = tint_b + (1.35 - tint_b) * w;
            } else if e.windup_t > 0.0 {
                // Bright telegraph pulse before heavy slam attacks.
                let p = 1.0 - (e.windup_t / HEAVY_WINDUP_DURATION_S).clamp(0.0, 1.0);
                let pulse = 0.55 + 0.45 * (p * std::f32::consts::PI * 3.0).sin().abs();
                let (wr, wg, wb) = if e.kind == WildlifeKind::CrystalGolem {
                    (0.45, 1.55, 1.85)
                } else {
                    (1.65, 0.85, 0.25)
                };
                tint_r = tint_r + (wr - tint_r) * pulse;
                tint_g = tint_g + (wg - tint_g) * pulse;
                tint_b = tint_b + (wb - tint_b) * pulse;
                scale = 1.0 + 0.08 * pulse;
            }
            let flash = (e.hit_flash_t / HIT_FLASH_DURATION_S).clamp(0.0, 1.0);
            tint_r = tint_r + (1.80 - tint_r) * flash;
            tint_g = tint_g + (0.22 - tint_g) * flash;
            tint_b = tint_b + (0.22 - tint_b) * flash;
            let jitter = if e.hitstop_t > 0.0 {
                (e.hitstop_t * 260.0).sin() * 0.03
            } else if e.stun_t > 0.0 {
                (e.bob_phase * 9.0).sin() * 0.025
            } else {
                0.0
            };
            list.push(FloraInstance {
                pos_scale: [e.pos.x + jitter, e.pos.y + bob_y + e.hop_y, e.pos.z, scale],
                rot_color: [e.yaw, tint_r, tint_g, tint_b],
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
        let center_biome = sample_biome_at(center.x, center.z, DEFAULT_WORLD_SEED);
        let mut saw_any_land = false;
        for e in &sys.entities {
            if e.kind == WildlifeKind::Sheep {
                saw_sheep = true;
            } else if e.kind == WildlifeKind::Cow {
                saw_cow = true;
            }
            if e.kind != WildlifeKind::Fish {
                saw_any_land = true;
            }
            let h = sample_landscape_height_m(e.pos.x, e.pos.z, DEFAULT_WORLD_SEED);
            match e.kind {
                WildlifeKind::Rabbit
                | WildlifeKind::Deer
                | WildlifeKind::Sheep
                | WildlifeKind::Cow
                | WildlifeKind::Wolf
                | WildlifeKind::StoneGolem => {
                    assert!(h >= LANDSCAPE_WATER_Y_M + 0.5, "land animal in water: {e:?}");
                }
                WildlifeKind::CaveCrawler | WildlifeKind::CrystalGolem => {
                    assert!(
                        e.pos.y <= LANDSCAPE_WATER_Y_M - 4.0,
                        "cave enemy above underground: {e:?}"
                    );
                }
                WildlifeKind::Fish => {
                    assert!(
                        e.pos.y <= LANDSCAPE_WATER_Y_M - 0.20 && e.pos.y >= h + 0.20,
                        "fish out of water bounds: {e:?}, h={h}"
                    );
                }
            }
        }
        assert!(saw_any_land, "should spawn at least one land animal");
        if matches!(center_biome, BiomeId::Plains) {
            assert!(saw_sheep, "should spawn at least one sheep in Plains");
            assert!(saw_cow, "should spawn at least one cow in Plains");
        }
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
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

    fn make_hostile(kind: WildlifeKind, pos: Vec3) -> WildlifeEntity {
        WildlifeEntity {
            kind,
            pos,
            yaw: 0.0,
            hp: kind.max_hp(),
            fleeing: false,
            grazing: false,
            timer: 3.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO, hitstop_t: 0.0, hop_y: 0.0, hop_vy: 0.0, windup_t: 0.0, stun_t: 0.0,
        }
    }

    #[test]
    fn test_hostiles_spawn_at_night_not_day() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let player = Vec3::new(0.0, LANDSCAPE_WATER_Y_M + 8.0, 0.0);
        let flat_h = |_x: f32, _z: f32| LANDSCAPE_WATER_Y_M + 8.0;

        // Daytime must never spawn wolves or golems.
        let _ = sys.update_with_threats(0.05, player, false, &[], &bp, flat_h);
        assert!(
            sys.entities.iter().all(|e| !e.kind.is_hostile()),
            "hostiles must not spawn during daytime"
        );

        // Nighttime spawns up to biome-authentic cap.
        let (expected_wolves, expected_golems) =
            hostile_caps_for_biome(sample_biome_at(player.x, player.z, DEFAULT_WORLD_SEED));
        let _ = sys.update_with_threats(0.05, player, true, &[], &bp, flat_h);
        let wolves = sys.entities.iter().filter(|e| e.kind == WildlifeKind::Wolf).count();
        let golems = sys
            .entities
            .iter()
            .filter(|e| e.kind == WildlifeKind::StoneGolem)
            .count();
        assert_eq!(wolves, expected_wolves, "expected {expected_wolves} wolves at night");
        assert_eq!(golems, expected_golems, "expected {expected_golems} golems at night");
    }

    #[test]
    fn test_wolf_flees_from_light_source_and_refuses_to_lunge() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 8.0;
        let flat_h = |_x: f32, _z: f32| ground_y;

        let fire = Vec3::new(0.0, ground_y, 0.0);
        let player = Vec3::new(0.5, ground_y, 0.5);
        sys.entities.push(make_hostile(WildlifeKind::Wolf, Vec3::new(3.5, ground_y, 0.0)));
        let start_d = (sys.entities[0].pos - fire).length();

        let mut attacks = Vec::new();
        for _ in 0..20 {
            attacks.extend(sys.update_with_threats(0.05, player, true, &[fire], &bp, flat_h));
        }
        let end_d = (sys.entities[0].pos - fire).length();
        assert!(
            end_d > start_d + 2.0,
            "wolf must flee from campfire light: start={start_d}, end={end_d}"
        );
        assert!(
            attacks.is_empty(),
            "wolf must refuse to lunge inside {LIGHT_NO_LUNGE_RADIUS_M}m of fire"
        );
    }

    #[test]
    fn test_hostiles_chase_attack_and_respect_cooldown() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 8.0;
        let flat_h = |_x: f32, _z: f32| ground_y;

        let player = Vec3::new(0.0, ground_y, 0.0);
        sys.entities.push(make_hostile(WildlifeKind::Wolf, Vec3::new(0.0, ground_y, 4.0)));
        sys.entities.push(make_hostile(WildlifeKind::StoneGolem, Vec3::new(4.5, ground_y, 0.0)));

        let mut wolf_hits = 0usize;
        let mut golem_hits = 0usize;
        for _ in 0..40 {
            for ev in sys.update_with_threats(0.05, player, true, &[], &bp, flat_h) {
                assert!(ev.knockback_dir.is_finite());
                assert!((ev.knockback_dir.length() - 1.0).abs() < 1e-3);
                match ev.kind {
                    WildlifeKind::Wolf => {
                        assert_eq!(ev.damage, 14.0);
                        wolf_hits += 1;
                    }
                    WildlifeKind::StoneGolem => {
                        assert_eq!(ev.damage, 24.0);
                        assert!(ev.knockback_speed > 8.0);
                        golem_hits += 1;
                    }
                    _ => panic!("unexpected attacker kind: {:?}", ev.kind),
                }
            }
        }
        // In 2.0s total sim time after closing distance: wolf cd 1.3s -> 1..=2 hits; golem cd 2.1s -> 1 hit.
        assert!((1..=2).contains(&wolf_hits), "unexpected wolf_hits={wolf_hits}");
        assert_eq!(golem_hits, 1, "unexpected golem_hits={golem_hits}");
    }

    #[test]
    fn test_hit_flash_and_knockback_decay_and_tint() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 8.0;
        let flat_h = |_x: f32, _z: f32| ground_y;

        sys.entities.push(make_hostile(WildlifeKind::Wolf, Vec3::new(0.0, ground_y, 5.0)));
        let attacker = Vec3::new(0.0, ground_y, 0.0);
        assert!(sys.damage_entity(0, 1, attacker).is_none());
        assert!((sys.entities[0].hit_flash_t - HIT_FLASH_DURATION_S).abs() < 1e-4);
        assert!(sys.entities[0].kb_vel.z > 4.0, "expected knockback away from attacker");

        let mut lists: [Vec<FloraInstance>; mirugeng_render::flora::FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        sys.append_flora_instances(&mut lists);
        let inst = lists[SPECIES_ANIMAL_WOLF][0];
        assert!(inst.rot_color[1] > 1.5, "hit flash should boost red tint channel");
        assert!(inst.rot_color[2] < 0.35, "hit flash should suppress green tint channel");

        for _ in 0..16 {
            let _ = sys.update_with_threats(0.05, Vec3::new(0.0, ground_y, 100.0), true, &[], &bp, flat_h);
        }
        assert_eq!(sys.entities[0].hit_flash_t, 0.0, "hit flash should decay to 0");
        assert!(
            sys.entities[0].kb_vel.length() < 0.25,
            "knockback velocity should damp over time: {:?}",
            sys.entities[0].kb_vel
        );
    }

    #[test]
    fn test_hostile_loot_tables_and_nan_guards() {
        let wolf_drops = WildlifeKind::Wolf.loot_drops();
        assert!(wolf_drops.contains(&(crate::catalog::ITEM_RAW_MEAT, 2)));
        assert!(wolf_drops.contains(&(crate::catalog::ITEM_LEATHER, 2)));
        assert_eq!(WildlifeKind::Wolf.max_hp(), 6);
        assert_eq!(WildlifeKind::Wolf.species_slot(), SPECIES_ANIMAL_WOLF);
        assert!(WildlifeKind::Wolf.is_hostile());

        let golem_drops = WildlifeKind::StoneGolem.loot_drops();
        assert!(golem_drops.contains(&(1, 4)));
        assert!(golem_drops.contains(&(crate::catalog::ITEM_IRON_ORE, 2)));
        assert_eq!(WildlifeKind::StoneGolem.max_hp(), 14);
        assert_eq!(WildlifeKind::StoneGolem.species_slot(), SPECIES_ANIMAL_GOLEM);
        assert!(WildlifeKind::StoneGolem.is_hostile());

        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let flat_h = |_x: f32, _z: f32| LANDSCAPE_WATER_Y_M + 8.0;
        assert!(sys.update_with_threats(f32::NAN, Vec3::ZERO, true, &[], &bp, flat_h).is_empty());
        assert!(sys.update_with_threats(0.05, Vec3::splat(f32::NAN), true, &[], &bp, flat_h).is_empty());
    }

    #[test]
    fn test_biome_wildlife_selection_and_tints() {
        let high_ground = LANDSCAPE_WATER_Y_M + 12.0;
        let oasis_ground = LANDSCAPE_WATER_Y_M + 2.5;

        // Tundra: rabbits & deer only, never sheep/cows; bright winter rabbit tint.
        for i in 0..20 {
            let r = i as f32 / 20.0;
            let k = pick_land_animal_for_biome(BiomeId::Tundra, high_ground, r).unwrap();
            assert!(matches!(k, WildlifeKind::Rabbit | WildlifeKind::Deer));
        }
        let snow_rabbit = biome_animal_tint(WildlifeKind::Rabbit, BiomeId::Tundra, 0.5);
        assert!(snow_rabbit[0] > 1.2 && snow_rabbit[2] > 1.3);

        // Desert: empty on open dunes, sparse desert hares (rabbits) near oasis water only.
        for i in 0..10 {
            let r = i as f32 / 10.0;
            assert!(pick_land_animal_for_biome(BiomeId::Desert, high_ground, r).is_none());
            if let Some(oasis) = pick_land_animal_for_biome(BiomeId::Desert, oasis_ground, r) {
                assert_eq!(oasis, WildlifeKind::Rabbit);
            }
        }

        // Plains: includes sheep, cow, rabbit, and deer.
        let plains_set: Vec<_> = [0.1, 0.5, 0.75, 0.95]
            .into_iter()
            .map(|r| pick_land_animal_for_biome(BiomeId::Plains, high_ground, r).unwrap())
            .collect();
        assert!(plains_set.contains(&WildlifeKind::Sheep));
        assert!(plains_set.contains(&WildlifeKind::Cow));
        assert!(plains_set.contains(&WildlifeKind::Rabbit));
        assert!(plains_set.contains(&WildlifeKind::Deer));

        // Taiga: deer and rabbits only.
        for i in 0..20 {
            let r = i as f32 / 20.0;
            let k = pick_land_animal_for_biome(BiomeId::Taiga, high_ground, r).unwrap();
            assert!(matches!(k, WildlifeKind::Deer | WildlifeKind::Rabbit));
        }

        // Hostile caps: Tundra gets extra wolves, Desert gets extra stone golems.
        let (tw, tg) = hostile_caps_for_biome(BiomeId::Tundra);
        let (dw, dg) = hostile_caps_for_biome(BiomeId::Desert);
        assert!(tw > MAX_WOLVES && tg == MAX_GOLEMS);
        assert!(dg > MAX_GOLEMS && dw == MAX_WOLVES);
    }

    #[test]
    fn test_cave_hostile_stats_slots_and_loot() {
        assert_eq!(WildlifeKind::CaveCrawler.species_slot(), SPECIES_ANIMAL_CAVE_CRAWLER);
        assert_eq!(SPECIES_ANIMAL_CAVE_CRAWLER, mirugeng_render::flora::SPECIES_ANIMAL_CAVE_CRAWLER);
        assert_ne!(SPECIES_ANIMAL_DEER, mirugeng_render::flora::SPECIES_CAMPFIRE);
        assert_eq!(SPECIES_ANIMAL_DEER, mirugeng_render::flora::SPECIES_ANIMAL_DEER);
        assert_eq!(WildlifeKind::CaveCrawler.max_hp(), 8);
        assert_eq!(WildlifeKind::CaveCrawler.attack_damage(), 12.0);
        assert!(WildlifeKind::CaveCrawler.is_hostile());
        assert!(WildlifeKind::CaveCrawler.is_underground());
        assert!(WildlifeKind::CaveCrawler.fears_light());
        assert!(!WildlifeKind::CaveCrawler.is_heavy_attacker());
        assert!(!WildlifeKind::CaveCrawler.is_crystal_armored());
        let crawler_drops = WildlifeKind::CaveCrawler.loot_drops();
        assert!(crawler_drops.contains(&(crate::catalog::ITEM_FIBER, 2)));
        assert!(crawler_drops.contains(&(crate::catalog::ITEM_COPPER_ORE, 1)));

        assert_eq!(WildlifeKind::CrystalGolem.species_slot(), SPECIES_ANIMAL_CRYSTAL_GOLEM);
        assert_eq!(SPECIES_ANIMAL_CRYSTAL_GOLEM, mirugeng_render::flora::SPECIES_ANIMAL_CRYSTAL_GOLEM);
        assert_eq!(WildlifeKind::CrystalGolem.max_hp(), 26);
        assert_eq!(WildlifeKind::CrystalGolem.attack_damage(), 30.0);
        assert!(WildlifeKind::CrystalGolem.is_hostile());
        assert!(WildlifeKind::CrystalGolem.is_underground());
        assert!(WildlifeKind::CrystalGolem.is_heavy_attacker());
        assert!(WildlifeKind::CrystalGolem.is_crystal_armored());
        assert!(!WildlifeKind::CrystalGolem.fears_light());
        let cg_drops = WildlifeKind::CrystalGolem.loot_drops();
        assert!(cg_drops.contains(&(crate::catalog::ITEM_CRYSTAL_SHARD, 2)));
        assert!(cg_drops.contains(&(crate::catalog::ITEM_GOLD_ORE, 1)));
    }

    #[test]
    fn test_heavy_golem_windup_telegraph_and_parry_stun() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 8.0;
        let flat_h = |_x: f32, _z: f32| ground_y;
        let player = Vec3::new(0.0, ground_y, 0.0);

        sys.entities.push(make_hostile(
            WildlifeKind::CrystalGolem,
            Vec3::new(2.2, ground_y, 0.0),
        ));

        // First step enters telegraph windup WITHOUT dealing immediate damage.
        let evs = sys.update_with_threats(0.05, player, true, &[], &bp, flat_h);
        assert!(evs.is_empty(), "heavy attacker must telegraph before striking");
        assert!(sys.entities[0].windup_t > 0.0, "windup_t must be active");

        // Perfect parry stuns the golem and cancels windup.
        sys.stun_entity(0, PARRY_STUN_DURATION_S);
        assert_eq!(sys.entities[0].windup_t, 0.0, "stun must cancel windup");
        assert!(sys.entities[0].stun_t >= PARRY_STUN_DURATION_S - 1e-4);

        // No attacks while stunned.
        for _ in 0..20 {
            let evs = sys.update_with_threats(0.05, player, true, &[], &bp, flat_h);
            assert!(evs.is_empty(), "stunned golem must not attack");
        }

        // After stun finishes (~1.35s total + windup 0.45s), golem resumes attacking.
        let mut hits = 0usize;
        for _ in 0..35 {
            hits += sys.update_with_threats(0.05, player, true, &[], &bp, flat_h).len();
        }
        assert!(hits >= 1, "golem should resume attacking after stun expires");
    }

    #[test]
    fn test_cave_enemies_stay_underground_and_active_in_daytime() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let surf_y = LANDSCAPE_WATER_Y_M + 12.0;
        let flat_h = |_x: f32, _z: f32| surf_y;
        let cave_y = -45.0;
        let player = Vec3::new(0.0, cave_y, 0.0);

        sys.entities.push(make_hostile(
            WildlifeKind::CaveCrawler,
            Vec3::new(8.0, cave_y, 0.0),
        ));

        let start_x = sys.entities[0].pos.x;
        let mut hits = 0usize;
        for _ in 0..40 {
            hits += sys.update_with_threats(0.05, player, false, &[], &bp, flat_h).len();
        }
        let e = &sys.entities[0];
        assert!(
            (e.pos.y - cave_y).abs() < 1e-3,
            "cave crawler must stay underground, not teleport to surface: y={}",
            e.pos.y
        );
        assert!(e.pos.x < start_x - 2.0, "cave crawler must chase player during daytime");
        assert!(hits >= 1, "cave crawler must attack player underground during daytime");
    }

    #[test]
    fn test_stun_resets_windup_and_freezes_entity() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 8.0;
        let flat_h = |_x: f32, _z: f32| ground_y;
        let player = Vec3::new(0.0, ground_y, 0.0);

        let mut crawler = make_hostile(
            WildlifeKind::CaveCrawler,
            Vec3::new(2.0, ground_y, 0.0),
        );
        crawler.windup_t = 0.35;
        sys.entities.push(crawler);

        sys.stun_entity(0, PARRY_STUN_DURATION_S);
        assert!(
            sys.entities[0].stun_t >= PARRY_STUN_DURATION_S - 1e-4,
            "stun_t must be at least PARRY_STUN_DURATION_S, got {}",
            sys.entities[0].stun_t
        );
        assert_eq!(sys.entities[0].windup_t, 0.0, "stun_entity must clear windup_t");

        // While stunned, entity must not deal damage even when right next to the player.
        let evs = sys.update_with_threats(0.05, player, true, &[], &bp, flat_h);
        assert!(evs.is_empty(), "stunned entity must stay frozen and not attack");
    }

    #[test]
    fn test_sky_island_altitude_stays_enemy_free() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let player_surf_h = LANDSCAPE_WATER_Y_M + 10.0;
        let flat_h = |_x: f32, _z: f32| player_surf_h;
        let player_pos = Vec3::new(0.0, LANDSCAPE_WATER_Y_M + 210.0, 0.0);

        sys.ensure_spawned_around(player_pos, DEFAULT_WORLD_SEED);
        assert!(
            sys.entities.is_empty(),
            "sky island altitude must not spawn starter wildlife"
        );

        for _ in 0..40 {
            let evs = sys.update_with_threats(0.5, player_pos, true, &[], &bp, flat_h);
            assert!(evs.is_empty(), "no attacks should occur on sky islands");
        }

        let hostile_or_underground = sys
            .entities
            .iter()
            .filter(|e| e.kind.is_hostile() || e.kind.is_underground())
            .count();
        assert_eq!(
            hostile_or_underground, 0,
            "sky island altitude must produce zero underground/hostile spawns"
        );
    }

    #[test]
    fn test_surface_wildlife_hibernates_and_fast_forwards_on_wake() {
        let mut sys = WildlifeSystem::new();
        let bp = IslandBlueprint::from_seed(DEFAULT_WORLD_SEED);
        let ground_y = LANDSCAPE_WATER_Y_M + 10.0;
        let flat_h = |_x: f32, _z: f32| ground_y;

        let mut deer = make_hostile(WildlifeKind::Deer, Vec3::new(12.0, ground_y, 0.0));
        deer.attack_cd_t = 5.0;
        deer.stun_t = 2.0;
        deer.fleeing = true;
        deer.timer = 4.0;
        sys.entities.push(deer);

        let crawler = make_hostile(
            WildlifeKind::CaveCrawler,
            Vec3::new(3.0, ground_y - 12.0, 0.0),
        );
        sys.entities.push(crawler);

        let deer_pos_before = sys.entities[0].pos;
        let crawler_pos_before = sys.entities[1].pos;

        // Hibernate at t=10s
        sys.set_surface_hibernated(true, 10.0, flat_h);
        assert!(sys.surface_hibernated);

        // Surface entity must be hidden from flora instances while hibernated.
        let mut lists: [Vec<FloraInstance>; mirugeng_render::flora::FLORA_SPECIES_COUNT] =
            std::array::from_fn(|_| Vec::new());
        sys.append_flora_instances(&mut lists);
        assert!(
            lists[SPECIES_ANIMAL_DEER].is_empty(),
            "hibernated surface deer must not emit flora instances"
        );
        assert_eq!(
            lists[SPECIES_ANIMAL_CAVE_CRAWLER].len(),
            1,
            "underground cave crawler must remain visible while surface is hibernated"
        );

        // Surface entity must stay frozen while underground crawler keeps updating.
        let player = Vec3::new(0.0, ground_y - 12.0, 0.0);
        let _ = sys.update_with_threats(0.1, player, false, &[], &bp, flat_h);
        assert_eq!(
            sys.entities[0].pos, deer_pos_before,
            "hibernated surface deer must remain frozen"
        );
        assert_eq!(
            sys.entities[0].attack_cd_t, 5.0,
            "hibernated surface deer timers must not tick while asleep"
        );
        assert_ne!(
            sys.entities[1].pos, crawler_pos_before,
            "underground cave crawler must remain active during surface hibernation"
        );

        // Wake at t=30s (elapsed=20s)
        sys.set_surface_hibernated(false, 30.0, flat_h);
        assert!(!sys.surface_hibernated);
        assert_eq!(sys.entities[0].attack_cd_t, 0.0);
        assert_eq!(sys.entities[0].stun_t, 0.0);
        assert!(!sys.entities[0].fleeing);
        assert!(
            (sys.entities[0].pos - deer_pos_before).length() > 0.01,
            "waking surface deer should apply deterministic wander offset"
        );

        for l in &mut lists {
            l.clear();
        }
        sys.append_flora_instances(&mut lists);
        assert_eq!(
            lists[SPECIES_ANIMAL_DEER].len(),
            1,
            "woken surface deer must emit flora instances again"
        );
    }
}
