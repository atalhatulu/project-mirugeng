//! Oyun içi HUD bileşenleri:
//! 1. Sol-Üst: Yarım daire Güneş/Ay yayı, saat (`HH:MM`), mevsim, gün sayısı ve sıcaklık (`°C`).
//! 2. Üst-Orta: Kayar yön pusulası (`N / NE / E / SE / S / SW / W / NW` + derece).
//! 3. Sol-Alt: Hayatta kalma göstergeleri (susuzluk, açlık, taşıma ağırlığı + parçalı sağlık/enerji).
//! 4. Sağ-Üst: Köşe braketli kare canlı mini harita (arazi, kıyı, ağaç örtüsü ve oyuncu yön oku).

use glam::Vec3;
use mirugeng_render::flora::{FloraInstance, SPECIES_TREE_BASE, TREE_KIND_COUNT, TREE_LOD_COUNT};
use mirugeng_render::hud::{
    DebugHudCanvas, HUD_BG, HUD_BORDER, HUD_BTN_HOVER, HUD_CYAN, HUD_GAME_TOP_Y, HUD_GOLD,
    HUD_GREEN, HUD_HEIGHT, HUD_ICON_FLAME, HUD_ICON_YELLOW, HUD_INPUT_BG, HUD_MINIMAP_Y, HUD_MUTED,
    HUD_RED, HUD_SHADOW, HUD_SURVIVAL_Y, HUD_TOTAL_HEIGHT, HUD_TRANSPARENT, HUD_WHITE, HUD_WIDTH,
    MAP_DEEP_OCEAN, MAP_DESERT, MAP_MOUNTAIN, MAP_POLAR_SNOW, MAP_RAINFOREST, MAP_RED_CANYON,
    MAP_SAVANNA, MAP_SHALLOW_OCEAN, MAP_TAIGA, MAP_TEMPERATE, MAP_TROPICAL_REEF, MAP_TUNDRA,
};
use mirugeng_voxel::biome_gen::BiomeId;
use mirugeng_voxel::terrain_noise::sample_biome_at;
use mirugeng_voxel::{sample_landscape_height_m, LANDSCAPE_WATER_Y_M};

use crate::catalog::{draw_item_icon, max_durability_for, CATALOG_ITEMS};
use crate::inventory::{format_stack_badge, slot_mass_kg, InventoryState, ItemStack};
use crate::weather::WeatherSystem;

/// 1 mevsim = 10 oyun günü.
const DAYS_PER_SEASON: u32 = 10;

/// Oyuncu darbe sonrası kısa dokunulmazlık (i-frame) süresi (saniye).
pub const PLAYER_IFRAMES_S: f32 = 0.50;
/// Nişangâh vuruş işareti (hit-marker X) süresi (saniye).
pub const HIT_MARKER_DURATION_S: f32 = 0.22;
/// Yönlü hasar vinyeti sönümleme süresi (saniye).
const HURT_DIR_DECAY_S: f32 = 0.65;

/// Oyun içi hayatta kalma durumları ve gün sayacı.
pub struct SurvivalVitals {
    pub health: f32,
    pub energy: f32,
    pub hunger: f32,
    pub thirst: f32,
    pub day_count: u32,
    pub damage_flash: f32,
    pub i_frames_t: f32,
    pub hurt_dir_angle: f32,
    pub hurt_dir_str: f32,
    pub hit_marker_t: f32,
    prev_hour: f32,
}

impl Default for SurvivalVitals {
    fn default() -> Self {
        Self::new(0.26)
    }
}

impl SurvivalVitals {
    pub fn new(initial_sun_angle: f32) -> Self {
        Self {
            health: 100.0,
            energy: 100.0,
            hunger: 100.0,
            thirst: 100.0,
            day_count: 0,
            damage_flash: 0.0,
            i_frames_t: 0.0,
            hurt_dir_angle: 0.0,
            hurt_dir_str: 0.0,
            hit_marker_t: 0.0,
            prev_hour: sun_angle_to_hour(initial_sun_angle),
        }
    }

    pub fn reset(&mut self, sun_angle: f32) {
        self.health = 100.0;
        self.energy = 100.0;
        self.hunger = 100.0;
        self.thirst = 100.0;
        self.day_count = 0;
        self.damage_flash = 0.0;
        self.i_frames_t = 0.0;
        self.hurt_dir_angle = 0.0;
        self.hurt_dir_str = 0.0;
        self.hit_marker_t = 0.0;
        self.prev_hour = sun_angle_to_hour(sun_angle);
    }

    /// Ölüm sonrası başlangıca dönüş: gün sayacını koruyarak canlılık değerlerini yeniler.
    pub fn respawn_restore(&mut self) {
        self.health = 100.0;
        self.energy = 100.0;
        self.hunger = 100.0;
        self.thirst = 100.0;
        self.damage_flash = 0.0;
        self.i_frames_t = 0.0;
        self.hurt_dir_angle = 0.0;
        self.hurt_dir_str = 0.0;
        self.hit_marker_t = 0.0;
    }

    /// Survival hasar uygular; sağlık `0.0`'a indiyse `true` (ölüm) döner.
    pub fn apply_damage(&mut self, dmg: f32) -> bool {
        if dmg <= 0.0 {
            return false;
        }
        self.health = (self.health - dmg).max(0.0);
        self.damage_flash = (self.damage_flash + (dmg / 35.0).clamp(0.35, 1.0)).min(1.0);
        self.health <= 0.0
    }

    /// Düşman saldırısı kaynaklı hasar uygular: `i_frames_t` kontrolü, deri yelek hasar
    /// azaltması (`damage_reduction_ratio`) ve yönlü vinyet açısını işler.
    /// Oyuncu öldüyse `true` döner.
    #[allow(dead_code)]
    pub fn apply_hit_damage(
        &mut self,
        raw_dmg: f32,
        vest_equipped: bool,
        src_rel_angle: Option<f32>,
    ) -> bool {
        let red = crate::inventory::damage_reduction_ratio(vest_equipped);
        self.apply_hit_damage_with_reduction(raw_dmg, red, src_rel_angle)
    }

    pub fn apply_hit_damage_with_reduction(
        &mut self,
        raw_dmg: f32,
        damage_reduction: f32,
        src_rel_angle: Option<f32>,
    ) -> bool {
        if !raw_dmg.is_finite() || raw_dmg <= 0.0 || self.i_frames_t > 0.0 {
            return false;
        }
        let mult = (1.0 - damage_reduction.clamp(0.0, 0.78)).clamp(0.0, 1.0);
        let dmg = raw_dmg * mult;
        self.health = (self.health - dmg).max(0.0);
        self.i_frames_t = PLAYER_IFRAMES_S;
        self.damage_flash = 1.0;
        if let Some(ang) = src_rel_angle {
            if ang.is_finite() {
                self.hurt_dir_angle = ang;
                self.hurt_dir_str = 1.0;
            }
        }
        self.health <= 0.0
    }

    /// Nişangâh vuruş işaretini (X hit-marker) tetikler.
    pub fn trigger_hit_marker(&mut self) {
        self.hit_marker_t = HIT_MARKER_DURATION_S;
    }

    /// Ateş/sıcaklık etkilerini uygular (soğuk baskısı, soğuk hasarı, ateş yanında can yenilenme).
    pub fn apply_thermal_effect(&mut self, dt: f32, temp_c: i32, near_fire: bool, creative: bool) {
        if creative || dt <= 0.0 {
            return;
        }
        if near_fire && self.health > 0.0 && self.hunger > 30.0 && self.thirst > 20.0 && self.health < 100.0 {
            self.health = (self.health + 2.2 * dt).min(100.0);
        }
        if temp_c <= 0 {
            self.energy = (self.energy - 0.8 * dt).max(0.0);
        }
        if temp_c <= -5 && !near_fire {
            self.health = (self.health - 0.6 * dt).max(0.0);
        }
    }

    /// Düşük can / açlık / susuzluk veya anlık darbe için ekran kenarı kırmızı vinyet şiddeti (`0..=255`).
    pub fn low_vitals_vignette_u8(&self, time_s: f32, creative_mode: bool) -> u8 {
        if creative_mode {
            return 0;
        }
        let mut danger = 0.0f32;
        if self.health < 25.0 {
            danger = danger.max(((25.0 - self.health) / 25.0).clamp(0.0, 1.0));
        }
        if self.hunger < 15.0 {
            danger = danger.max(((15.0 - self.hunger) / 15.0).clamp(0.0, 1.0) * 0.72);
        }
        if self.thirst < 15.0 {
            danger = danger.max(((15.0 - self.thirst) / 15.0).clamp(0.0, 1.0) * 0.72);
        }
        let pulse = 0.65 + 0.35 * (time_s * 4.2).sin().abs();
        let level = (danger * pulse).max(self.damage_flash * 0.95).clamp(0.0, 1.0);
        (level * 255.0).round() as u8
    }

    pub fn update(
        &mut self,
        dt: f32,
        sun_angle: f32,
        sprinting: bool,
        moving: bool,
        in_water: bool,
        creative_mode: bool,
    ) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        let cur_hour = sun_angle_to_hour(sun_angle);
        // Gece yarısı geçişinde (23:xx -> 00:xx) gün sayacını 1 artır
        if self.prev_hour > 18.0 && cur_hour < 6.0 {
            self.day_count = self.day_count.saturating_add(1);
        }
        self.prev_hour = cur_hour;

        self.damage_flash = (self.damage_flash - dt * 2.2).max(0.0);
        self.i_frames_t = (self.i_frames_t - dt).max(0.0);
        self.hurt_dir_str = (self.hurt_dir_str - dt / HURT_DIR_DECAY_S).max(0.0);
        self.hit_marker_t = (self.hit_marker_t - dt).max(0.0);

        if creative_mode {
            self.health = 100.0;
            self.energy = 100.0;
            self.hunger = 100.0;
            self.thirst = 100.0;
            self.damage_flash = 0.0;
            self.i_frames_t = 0.0;
            self.hurt_dir_str = 0.0;
            return;
        }

        // Enerji: koşarken azalır, yürürken/dururken yenilenir
        if sprinting && moving {
            self.energy = (self.energy - dt * 11.0).max(0.0);
        } else {
            let regen = if moving { 7.5 } else { 14.0 };
            self.energy = (self.energy + dt * regen).min(100.0);
        }

        // Açlık ve susuzluk yavaş ve gerçekçi hızda azalır; suda susuzluk yenilenir
        let hunger_rate = if sprinting && moving { 0.12 } else { 0.035 };
        self.hunger = (self.hunger - dt * hunger_rate).max(0.0);
        if in_water {
            self.thirst = (self.thirst + dt * 18.0).min(100.0);
        } else {
            let thirst_rate = if sprinting && moving { 0.18 } else { 0.05 };
            self.thirst = (self.thirst - dt * thirst_rate).max(0.0);
        }

        // Tok ve susuz değilken sağlık yavaşça toparlanır; açlık/susuzluk bitince 0'a inebilir
        if self.health > 0.0 && self.hunger > 30.0 && self.thirst > 20.0 {
            self.health = (self.health + dt * 0.8).min(100.0);
        } else if self.hunger <= 0.1 || self.thirst <= 0.1 {
            self.health = (self.health - dt * 1.2).max(0.0);
        }
    }

    pub fn consume_food(&mut self, hunger: f32, thirst: f32, health: f32) {
        self.hunger = (self.hunger + hunger).min(100.0);
        self.thirst = (self.thirst + thirst).min(100.0);
        self.health = (self.health + health).min(100.0);
    }

    pub fn season_index(&self) -> usize {
        ((self.day_count / DAYS_PER_SEASON) % 4) as usize
    }

    /// 30 günlük Incursion yaklaşma ilerlemesi [0.0, 1.0] (saat bazlı kesintisiz).
    pub fn incursion_progress(&self, sun_angle: f32) -> f32 {
        let day_frac = (sun_angle_to_hour(sun_angle) / 24.0).clamp(0.0, 1.0);
        ((self.day_count as f32 + day_frac) / 30.0).clamp(0.0, 1.0)
    }

    pub fn season_label(&self) -> &'static str {
        match self.season_index() {
            0 => "YAZ",
            1 => "SONBAHAR",
            2 => "KIS",
            _ => "ILKBAHAR",
        }
    }
}

/// `sun_angle` (0 rad = 06:00 gündoğumu) değerini `0.0..24.0` saatine çevirir.
#[inline]
pub fn sun_angle_to_hour(sun_angle: f32) -> f32 {
    let frac = sun_angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    (frac * 24.0 + 6.0).rem_euclid(24.0)
}

/// Konum biyomu, irtifa, saat, mevsim ve hava durumuna göre ortam sıcaklığını (°C) hesaplar.
pub fn compute_ambient_temp_c(
    pos: Vec3,
    seed: u64,
    hour_f: f32,
    season_idx: usize,
    weather: &WeatherSystem,
) -> i32 {
    let biome = sample_biome_at(pos.x, pos.z, seed);
    let biome_base = match biome {
        BiomeId::Desert => 38.0,
        BiomeId::Badlands => 34.0,
        BiomeId::Savanna | BiomeId::Jungle => 28.0,
        BiomeId::Plains => 21.0,
        BiomeId::TemperateForest | BiomeId::Swamp => 17.0,
        BiomeId::Taiga => 7.0,
        BiomeId::Tundra => -10.0,
        BiomeId::Volcanic => 36.0,
        BiomeId::Mediterranean => 24.0,
        BiomeId::AutumnBamboo => 16.0,
        BiomeId::Cappadocia => 25.0,
    };
    let season_off = match season_idx {
        0 => 4.0,  // Yaz
        1 => -2.0, // Sonbahar
        2 => -9.0, // Kış
        _ => 1.0,  // İlkbahar
    };
    // Öğlen (14:00) en sıcak, gece 02:00 en soğuk (~±5°C)
    let diurnal = -5.0 * (((hour_f - 2.0) / 24.0) * std::f32::consts::TAU).cos();
    // İrtifa soğuması (deniz seviyesi 64 m üstü her 100 m'de -4.5°C)
    let alt_off = -((pos.y - LANDSCAPE_WATER_Y_M).max(0.0) * 0.045);
    let weather_off = -(weather.rain_intensity * 3.5 + weather.snow_intensity * 7.0);
    (biome_base + season_off + diurnal + alt_off + weather_off)
        .round()
        .clamp(-40.0, 55.0) as i32
}

/// 6.0 m yarıçap içindeki en yakın ateş/meşale kaynağından alınan ısı bonusunu (°C) hesaplar.
/// Birden fazla kaynakta üst üste binmez (`max`), tavan `+18°C`.
#[allow(dead_code)]
pub fn compute_fire_warmth_bonus_c(player_pos: Vec3, fire_positions: &[Vec3]) -> i32 {
    const FIRE_RADIUS_M: f32 = 6.0;
    let mut best = 0.0f32;
    for &fp in fire_positions {
        let dist = player_pos.distance(fp);
        if dist < FIRE_RADIUS_M {
            let bonus = (1.0 - dist / FIRE_RADIUS_M) * 18.0;
            if bonus > best {
                best = bonus;
            }
        }
    }
    best.round().clamp(0.0, 18.0) as i32
}

/// Meşale (`6 m`, `+18°C`) ve Kamp Ateşi (`8 m`, `+26°C`) için birleşik ısı bonusu.
pub fn compute_fire_warmth_bonus_ex(player_pos: Vec3, sources: &[(Vec3, bool)]) -> i32 {
    let mut best = 0.0f32;
    for &(fp, is_campfire) in sources {
        let (rad, peak) = if is_campfire { (8.0, 26.0) } else { (6.0, 18.0) };
        let dist = player_pos.distance(fp);
        if dist < rad {
            let bonus = (1.0 - dist / rad) * peak;
            if bonus > best {
                best = bonus;
            }
        }
    }
    best.round().clamp(0.0, 26.0) as i32
}

/// 5 adımlı "Altın 5 Dakika" Survival başlangıç kontrol listesi:
/// 1) Odun topla, 2) Alet yap, 3) Taş kaz, 4) Ev/Yatak veya Işık, 5) Av & Pişir.
/// Tümü tamamlandığında `None` döner ve panel otomatik gizlenir.
pub fn survival_starter_checklist_5(
    inv: &InventoryState,
    has_placed_fire: bool,
    has_placed_bed: bool,
) -> Option<[bool; 5]> {
    const ITEM_RAW_MEAT_ID: usize = 32;
    const ITEM_BED_ID: usize = 33;
    let has_wood = inv.count_item(2) > 0;
    let has_tool = inv.count_item(crate::catalog::ITEM_WOOD_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_WOOD_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_WOOD_SWORD) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_SWORD) > 0
        || inv.count_item(crate::catalog::ITEM_IRON_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_IRON_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_IRON_SWORD) > 0
        || inv.count_item(crate::catalog::ITEM_COPPER_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_COPPER_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_COPPER_SWORD) > 0
        || inv.count_item(crate::catalog::ITEM_GOLD_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_GOLD_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_GOLD_SWORD) > 0
        || inv.count_item(crate::catalog::ITEM_CRYSTAL_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_CRYSTAL_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_CRYSTAL_SWORD) > 0;
    let has_stone = inv.count_item(1) > 0;
    let has_shelter = has_placed_bed
        || has_placed_fire
        || inv.count_item(ITEM_BED_ID) > 0
        || inv.count_item(10) > 0
        || inv.count_item(crate::catalog::ITEM_CAMPFIRE) > 0;
    let has_food = inv.count_item(crate::catalog::ITEM_COOKED_FOOD) > 0
        || inv.count_item(ITEM_RAW_MEAT_ID) > 0;
    if has_wood && has_tool && has_stone && has_shelter && has_food {
        None
    } else {
        Some([has_wood, has_tool, has_stone, has_shelter, has_food])
    }
}

/// 4 adımlı Survival başlangıç kontrol listesi (geriye uyumlu).
/// 1) Odun topla, 2) Taş topla, 3) Balta veya Kazma üret, 4) Meşale veya Kamp Ateşi üret/kur.
/// Tümü tamamlandığında `None` döner ve panel otomatik gizlenir.
#[allow(dead_code)]
pub fn survival_starter_checklist(inv: &InventoryState, has_placed_fire: bool) -> Option<[bool; 4]> {
    let has_wood = inv.count_item(2) > 0;
    let has_stone = inv.count_item(1) > 0;
    let has_tool = inv.count_item(crate::catalog::ITEM_WOOD_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_WOOD_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_IRON_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_IRON_PICKAXE) > 0;
    let has_light = has_placed_fire
        || inv.count_item(10) > 0
        || inv.count_item(crate::catalog::ITEM_CAMPFIRE) > 0;
    if has_wood && has_stone && has_tool && has_light {
        None
    } else {
        Some([has_wood, has_stone, has_tool, has_light])
    }
}

/// Bağlamsal nişan altı etkileşim ipucu (yatak, kapı, kamp ateşi pişirme/ısınma, elde yerleştirilebilir/yenebilir eşya).
pub fn compute_contextual_hint_ex(
    inv: &InventoryState,
    active_item: Option<usize>,
    near_campfire: bool,
    looking_at_bed: bool,
    looking_at_door: bool,
    warmth_bonus_c: i32,
) -> Option<(&'static str, u8)> {
    const ITEM_RAW_MEAT_ID: usize = 32;
    const ITEM_BED_ID: usize = 33;
    const ITEM_DOOR_ID: usize = 34;
    if looking_at_bed {
        return Some(("E: UYU / DOGMA NOKTASI", HUD_GOLD));
    }
    if looking_at_door {
        return Some(("E: KAPI AC / KAPAT", HUD_GOLD));
    }
    if near_campfire {
        if inv.count_item(ITEM_RAW_MEAT_ID) > 0 {
            return Some(("E: ET PISIR (KAMP ATESI)", HUD_GOLD));
        }
        if inv.count_item(crate::catalog::ITEM_BERRY) > 0 {
            return Some(("E: YEMEK PISIR (KAMP ATESI)", HUD_GOLD));
        }
        return Some(("KAMP ATESI: ISINIYORSUN", HUD_GOLD));
    }
    if let Some(item) = active_item {
        if item == crate::catalog::ITEM_WATER_BUCKET {
            return Some(("SHIFT+SAG TIK: SU IC | SAG TIK: DOK", HUD_CYAN));
        }
        if item == ITEM_BED_ID {
            return Some(("SAG TIK: YATAK YERLESTIR", HUD_CYAN));
        }
        if item == ITEM_DOOR_ID {
            return Some(("SAG TIK: KAPI YERLESTIR", HUD_CYAN));
        }
        if item == crate::catalog::ITEM_CAMPFIRE {
            return Some(("SAG TIK: KAMP ATESI YERLESTIR", HUD_CYAN));
        }
        if item == 10 {
            return Some(("SAG TIK: MESALE YERLESTIR", HUD_CYAN));
        }
        if item == crate::catalog::ITEM_BERRY
            || item == crate::catalog::ITEM_COOKED_FOOD
            || item == ITEM_RAW_MEAT_ID
        {
            return Some(("SAG TIK: YE (+ACLIK / CAN)", HUD_GREEN));
        }
    }
    if warmth_bonus_c >= 6 {
        return Some(("ATES YANINDA ISINIYORSUN", HUD_GOLD));
    }
    None
}

/// Bağlamsal nişan altı etkileşim ipucu (geriye uyumlu).
#[allow(dead_code)]
pub fn compute_contextual_hint(
    inv: &InventoryState,
    active_item: Option<usize>,
    near_campfire: bool,
    warmth_bonus_c: i32,
) -> Option<(&'static str, u8)> {
    compute_contextual_hint_ex(inv, active_item, near_campfire, false, false, warmth_bonus_c)
}

/// Crosshair sağında Nordic-glass yuvarlatılmış hedef bilgi hapı çizer (`hud.frag` 3b slotu: `y = 176..200`, `x = 0..380`).
/// `accent_color` sol vurgu şeridi hedef türünü belirtir (altın=etkileşim, yeşil=hasat/yemek, kırmızı=canlı, camgöbeği=inşa).
pub fn draw_crosshair_target_pill(canvas: &mut DebugHudCanvas, text: &str, accent_color: u8) {
    if text.is_empty() {
        return;
    }
    let y0: usize = 179;
    let h: usize = 17;
    let max_chars = 58usize;
    let visible_len = text.chars().count().min(max_chars);
    let w = (visible_len * 6 + 15).min(380);
    let x0: usize = 0;

    // 1. Nordic-glass arka plan ve 1px kenarlık
    canvas.fill_rect(x0, y0, w, h, HUD_BG);
    canvas.draw_rect_border(x0, y0, w, h, 1, HUD_BORDER);

    // 2. Hafif yuvarlatılmış (chamfered) köşeler
    let y1 = y0 + h - 1;
    let x1 = x0 + w - 1;
    canvas.set_pixel(x0, y0, HUD_TRANSPARENT);
    canvas.set_pixel(x1, y0, HUD_TRANSPARENT);
    canvas.set_pixel(x0, y1, HUD_TRANSPARENT);
    canvas.set_pixel(x1, y1, HUD_TRANSPARENT);

    // 3. Sol hedef-türü renk vurgu şeridi (2px genişlik)
    canvas.fill_rect(x0 + 1, y0 + 1, 2, h - 2, accent_color);

    // 4. Okunaklı beyaz etiket metni (sol şeritten sonra nefes payı ile)
    let clipped: String = text.chars().take(visible_len).collect();
    canvas.draw_text_at(x0 + 8, y0 + 5, &clipped, HUD_WHITE, 1);
}

/// Survival 5 dakikalık başlangıç döngüsü rehberi (geriye uyumlu metin sürümü).
#[allow(dead_code)]
pub fn survival_starter_objective(
    inv: &InventoryState,
    built_anything: bool,
) -> Option<&'static str> {
    let has_wood = inv.count_item(2) > 0;
    let has_stone = inv.count_item(1) > 0;
    let has_light = inv.count_item(10) > 0;
    let has_tool = inv.count_item(crate::catalog::ITEM_WOOD_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_WOOD_PICKAXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_AXE) > 0
        || inv.count_item(crate::catalog::ITEM_STONE_PICKAXE) > 0;

    if built_anything && has_light {
        return None;
    }
    if !has_wood && !has_tool {
        Some("1/5 AGAC KES VE ODUN TOPLA")
    } else if !has_tool {
        Some("2/5 TAB: AHSAP BALTA/KAZMA YAP")
    } else if !has_stone && !has_light {
        Some("3/5 KAZMA ILE TAS TOPLA")
    } else if !has_light {
        Some("4/5 TAB: MESALE/ISIK YAP")
    } else {
        Some("5/5 I: EV INSA ET VE ISIK KOY")
    }
}

/// 1. Sol-Üst: Yarım daire Güneş/Ay yayı, saat (`HH:MM`), sıcaklık (`°C`), mevsim ve gün sayısı.
pub fn draw_clock_weather_hud(
    canvas: &mut DebugHudCanvas,
    sun_angle: f32,
    vitals: &SurvivalVitals,
    temp_c: i32,
    warmth_bonus_c: i32,
    checklist: Option<[bool; 4]>,
) {
    let y0 = HUD_GAME_TOP_Y;
    canvas.fill_rect(0, y0, 224, 64, HUD_TRANSPARENT);

    // Hafif yarı-saydam zemin şeridi (parlak gökyüzünde okunurluk)
    canvas.fill_rect(2, y0 + 4, 212, 46, HUD_BG);
    canvas.draw_rect_border(2, y0 + 4, 212, 46, 1, HUD_BORDER);

    let hour_f = sun_angle_to_hour(sun_angle);
    let hh = (hour_f.floor() as u32) % 24;
    let mm = ((hour_f.fract() * 60.0).floor() as u32) % 60;
    let is_day = (6.0..18.0).contains(&hour_f);

    // Yarım daire ufuk yayı (x=8..52, ufuk çizgisi y = y0+38)
    let arc_cx = 30i32;
    let arc_cy = (y0 + 38) as i32;
    let arc_r = 18.0f32;

    // Ufuk taban çizgisi
    canvas.fill_rect((arc_cx - 21) as usize, arc_cy as usize, 43, 1, HUD_BORDER);

    // İnce noktalı yarım daire yayı (sol ufuktan sağ ufka 180°..0°)
    for step in 0..=36 {
        let t = step as f32 / 36.0;
        let ang = std::f32::consts::PI * (1.0 - t);
        let px = (arc_cx as f32 + arc_r * ang.cos()).round() as usize;
        let py = (arc_cy as f32 - arc_r * ang.sin()).round() as usize;
        if step % 2 == 0 {
            canvas.set_pixel(px, py, HUD_MUTED);
        }
    }

    // Günün saatine göre yay üzerindeki Güneş (gündüz) veya Hilal Ay (gece) konumu
    let prog = if is_day {
        ((hour_f - 6.0) / 12.0).clamp(0.0, 1.0)
    } else {
        ((hour_f - 18.0).rem_euclid(24.0) / 12.0).clamp(0.0, 1.0)
    };
    let body_ang = std::f32::consts::PI * (1.0 - prog);
    let bx = (arc_cx as f32 + arc_r * body_ang.cos()).round() as i32;
    let by = (arc_cy as f32 - arc_r * body_ang.sin()).round() as i32;

    if is_day {
        // Parlak güneş çekirdeği + 4 yönlü kısa ışın
        draw_filled_circle(canvas, bx, by, 4, HUD_GOLD);
        draw_filled_circle(canvas, bx, by, 2, HUD_ICON_YELLOW);
        for (dx, dy) in [(-6, 0), (6, 0), (0, -6), (0, 6), (-4, -4), (4, -4), (-4, 4), (4, 4)] {
            if bx + dx >= 4 && by + dy >= (y0 + 5) as i32 && by + dy < arc_cy {
                canvas.set_pixel((bx + dx) as usize, (by + dy) as usize, HUD_GOLD);
            }
        }
    } else {
        // Hilal Ay (gümüş-mavi)
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let d2 = dx * dx + dy * dy;
                let cut_dx = dx - 2;
                let cut_dy = dy + 1;
                let cut2 = cut_dx * cut_dx + cut_dy * cut_dy;
                if d2 <= 16 && cut2 > 10 {
                    let px = bx + dx;
                    let py = by + dy;
                    if px >= 4 && py >= (y0 + 5) as i32 && py <= arc_cy {
                        let col = if d2 <= 9 { HUD_WHITE } else { HUD_CYAN };
                        canvas.set_pixel(px as usize, py as usize, col);
                    }
                }
            }
        }
    }

    // Üst satır: Saat (`HH:MM`) + Derece (`+19°C` / `-4°C`)
    let time_str = format!("{hh:02}:{mm:02}");
    canvas.draw_text_at(60, y0 + 11, &time_str, HUD_WHITE, 2);

    let sign = if temp_c >= 0 { "+" } else { "" };
    let temp_num = format!("{sign}{temp_c}");
    let tx = 132usize;
    let temp_col = if warmth_bonus_c > 0 {
        HUD_ICON_FLAME
    } else if temp_c <= 0 {
        HUD_CYAN
    } else if temp_c >= 28 {
        HUD_GOLD
    } else {
        HUD_WHITE
    };
    canvas.draw_text_at(tx, y0 + 15, &temp_num, temp_col, 1);
    let deg_x = tx + temp_num.len() * 6 + 1;
    // Küçük 3x3 derece halkası (`°`)
    draw_degree_symbol(canvas, deg_x, y0 + 15, temp_col);
    canvas.draw_text_at(deg_x + 4, y0 + 15, "C", temp_col, 1);
    if warmth_bonus_c > 0 {
        // Ateşten ısınma aktif göstergesi (küçük sıcak alev noktası)
        canvas.fill_rect(deg_x + 12, y0 + 16, 4, 5, HUD_ICON_FLAME);
        canvas.fill_rect(deg_x + 13, y0 + 17, 2, 3, HUD_GOLD);
    }

    // Alt satır: Mevsim ikonu + Mevsim adı ve Gün sayısı
    let sx = 60usize;
    let sy = y0 + 34;
    let season_col = match vitals.season_index() {
        0 => HUD_GOLD,       // Yaz
        1 => HUD_ICON_FLAME, // Sonbahar
        2 => HUD_CYAN,       // Kış
        _ => HUD_GREEN,      // İlkbahar
    };
    draw_filled_circle(canvas, (sx + 3) as i32, (sy + 3) as i32, 2, season_col);
    let season_str = format!("{} - GUN {}", vitals.season_label(), vitals.day_count);
    canvas.draw_text_at(sx + 10, sy, &season_str, HUD_GOLD, 1);

    if let Some(steps) = checklist {
        const LABELS: [&str; 4] = ["ODUN", "TAS", "ALET", "ISIK"];
        canvas.fill_rect(2, y0 + 52, 212, 11, HUD_BG);
        canvas.draw_rect_border(2, y0 + 52, 212, 11, 1, HUD_BORDER);
        let active_idx = steps.iter().position(|&done| !done);
        let pill_w = 52usize;
        for (i, (&done, &label)) in steps.iter().zip(LABELS.iter()).enumerate() {
            let px = 4 + i * pill_w;
            let py = y0 + 54;
            let is_next = active_idx == Some(i);
            let col = if done {
                HUD_GREEN
            } else if is_next {
                HUD_CYAN
            } else {
                HUD_MUTED
            };
            // Küçük 5x5 onay kutusu
            canvas.draw_rect_border(px, py + 1, 5, 5, 1, col);
            if done {
                canvas.fill_rect(px + 1, py + 2, 3, 3, HUD_GREEN);
            }
            canvas.draw_text_at(px + 7, py, label, col, 1);
        }
    }
}

/// 5. Üst-Orta: Kayar yön pusulası (`N / NE / E / SE / S / SW / W / NW` + `209°`).
pub fn draw_compass_hud(canvas: &mut DebugHudCanvas, yaw_rad: f32) {
    let x0 = 224usize;
    let w = 288usize;
    let y0 = HUD_GAME_TOP_Y;
    canvas.fill_rect(x0, y0, w, 64, HUD_TRANSPARENT);

    // -Z = 0° (Kuzey / N), +X = 90° (Doğu / E), +Z = 180° (Güney / S), -X = 270° (Batı / W)
    let heading_deg = (yaw_rad.to_degrees() + 90.0).rem_euclid(360.0);
    let cx = x0 + w / 2;
    let tape_y = y0 + 16;
    let px_per_deg = 1.45f32;
    let half_fov_deg = 92.0f32;

    // İnce ufuk çizgisi (merkeze doğru belirgin)
    canvas.fill_rect(x0 + 16, tape_y + 12, w - 32, 1, HUD_BORDER);

    // 15° aralıklarla yön çizgileri ve ana/ara yön etiketleri
    const CARDINALS: [(f32, &str, bool); 8] = [
        (0.0, "N", true),
        (45.0, "NE", false),
        (90.0, "E", true),
        (135.0, "SE", false),
        (180.0, "S", true),
        (225.0, "SW", false),
        (270.0, "W", true),
        (315.0, "NW", false),
    ];

    for tick_i in 0..24 {
        let deg = tick_i as f32 * 15.0;
        let mut diff = (deg - heading_deg + 540.0).rem_euclid(360.0) - 180.0;
        if diff.abs() > half_fov_deg {
            continue;
        }
        let px = (cx as f32 + diff * px_per_deg).round() as usize;
        if px < x0 + 14 || px >= x0 + w - 14 {
            continue;
        }
        let is_major = tick_i % 3 == 0; // 45° aralıklar
        let is_cardinal = tick_i % 6 == 0; // 90° aralıklar
        if is_major {
            if let Some(&(_, lbl, main_dir)) = CARDINALS
                .iter()
                .find(|&&(d, _, _)| (d - deg).abs() < 0.5)
            {
                let lw = lbl.len() * 6;
                let lx = px.saturating_sub(lw / 2);
                let col = if lbl == "N" {
                    HUD_GOLD
                } else if main_dir {
                    HUD_WHITE
                } else {
                    HUD_MUTED
                };
                if lx >= x0 + 8 && lx + lw < x0 + w - 8 {
                    canvas.draw_text_at(lx, tape_y, lbl, col, 1);
                }
            }
            let tick_h = if is_cardinal { 4 } else { 3 };
            canvas.fill_rect(px, tape_y + 10, 1, tick_h, HUD_WHITE);
        } else {
            canvas.fill_rect(px, tape_y + 3, 1, 5, HUD_MUTED);
        }
        diff = diff.abs();
        let _ = diff;
    }

    // Merkez üstte aşağı bakan küçük işaretçi (`v`)
    canvas.fill_rect(cx - 3, y0 + 6, 7, 1, HUD_GOLD);
    canvas.fill_rect(cx - 2, y0 + 7, 5, 1, HUD_GOLD);
    canvas.fill_rect(cx - 1, y0 + 8, 3, 1, HUD_GOLD);
    canvas.set_pixel(cx, y0 + 9, HUD_GOLD);

    // Merkez altta sayısal yön derecesi (`209°`)
    let deg_int = heading_deg.round() as u32 % 360;
    let deg_str = format!("{deg_int}");
    let dw = deg_str.len() * 6 + 4;
    let dx = cx.saturating_sub(dw / 2);
    canvas.draw_text_at(dx, tape_y + 18, &deg_str, HUD_WHITE, 1);
    draw_degree_symbol(canvas, dx + deg_str.len() * 6 + 1, tape_y + 18, HUD_WHITE);
}

/// Üst-orta pusula şeridi üzerinde `/wp` işaretçilerini elmas iğne olarak çizer.
pub fn draw_compass_waypoints(
    canvas: &mut DebugHudCanvas,
    yaw_rad: f32,
    player_pos: glam::DVec3,
    waypoints: &[(String, glam::DVec3)],
) {
    if waypoints.is_empty() {
        return;
    }
    let x0 = 224usize;
    let w = 288usize;
    let y0 = HUD_GAME_TOP_Y;
    let cx = x0 + w / 2;
    let tape_y = y0 + 16;
    let px_per_deg = 1.45f32;
    let half_fov_deg = 92.0f32;
    let heading_deg = (yaw_rad.to_degrees() + 90.0).rem_euclid(360.0);
    let pin_y = tape_y.saturating_sub(6);

    let mut closest: Option<(f64, usize, &str)> = None;

    for (name, wp) in waypoints {
        let dx = wp.x - player_pos.x;
        let dz = wp.z - player_pos.z;
        let dist = (dx * dx + dz * dz).sqrt();
        if dist < 1.0 {
            continue;
        }
        // -Z = 0° (N), +X = 90° (E), +Z = 180° (S), -X = 270° (W)
        let bearing_deg = (dx.atan2(-dz).to_degrees() as f32).rem_euclid(360.0);
        let diff = (bearing_deg - heading_deg + 540.0).rem_euclid(360.0) - 180.0;
        if diff.abs() > half_fov_deg {
            continue;
        }
        let px = (cx as f32 + diff * px_per_deg).round() as usize;
        if px < x0 + 14 || px >= x0 + w - 14 {
            continue;
        }

        // 3x3 elmas iğne (`HUD_CYAN`)
        for (ox, oy) in [(0isize, -1isize), (-1, 0), (0, 0), (1, 0), (0, 1)] {
            let sx = px as isize + ox;
            let sy = pin_y as isize + oy;
            if sx >= 0 && sy >= 0 && (sx as usize) < HUD_WIDTH && (sy as usize) < HUD_TOTAL_HEIGHT {
                canvas.set_pixel(sx as usize, sy as usize, HUD_CYAN);
            }
        }

        if closest.map_or(true, |(best_d, _, _)| dist < best_d) {
            closest = Some((dist, px, name.as_str()));
        }
    }

    if let Some((_, px, name)) = closest {
        let label: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(3)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if !label.is_empty() {
            let lw = label.len() * 6;
            let lx = px.saturating_sub(lw / 2);
            let ly = pin_y.saturating_sub(9);
            if lx >= x0 + 8 && lx + lw < x0 + w - 8 && ly >= y0 {
                canvas.draw_text_at(lx, ly, &label, HUD_CYAN, 1);
            }
        }
    }
}

/// 2. Sol-Alt: Susuzluk, Açlık, Taşıma Kapasitesi (dikey) + Sağlık ve Enerji (parçalı yatay).
/// Temel HUD taşıma ağırlığı referansı (kg); Deri Yelek +%40 artırır.
pub const BASE_HUD_CARRY_KG: f32 = 120.0;

#[allow(dead_code)]
pub fn hud_carry_limit_kg(vest_equipped: bool) -> f32 {
    if vest_equipped {
        BASE_HUD_CARRY_KG * crate::inventory::LEATHER_VEST_CARRY_BONUS
    } else {
        BASE_HUD_CARRY_KG
    }
}

pub fn draw_survival_vitals_hud(
    canvas: &mut DebugHudCanvas,
    vitals: &SurvivalVitals,
    inv: &InventoryState,
    vest_equipped: bool,
) {
    let y0 = HUD_SURVIVAL_Y;
    canvas.fill_rect(0, y0, 260, 72, HUD_TRANSPARENT);

    // Hafif koyu arka plan
    canvas.fill_rect(2, y0 + 4, 250, 62, HUD_BG);
    canvas.draw_rect_border(2, y0 + 4, 250, 62, 1, HUD_BORDER);

    // Envanter toplam ağırlık oranı (0..1)
    let mut total_kg = 0.0f32;
    for st in inv.slots.iter().flatten() {
        total_kg += slot_mass_kg(*st);
    }
    let armor_stats = inv.armor_stats(vest_equipped);
    let max_carry_kg = BASE_HUD_CARRY_KG * armor_stats.carry_bonus_mult;
    if armor_stats.damage_reduction > 0.01 {
        canvas.draw_text_at(
            188,
            y0 + 10,
            &format!("ZIRH %{}", (armor_stats.damage_reduction * 100.0).round() as i32),
            HUD_CYAN,
            1,
        );
    }
    let weight_frac = (total_kg / max_carry_kg).clamp(0.0, 1.0);
    let weight_col = if weight_frac > 0.85 {
        HUD_RED
    } else if weight_frac > 0.60 {
        HUD_GOLD
    } else {
        HUD_WHITE
    };

    // Sol 3 dikey gösterge çubuğu (Susuzluk / Açlık / Taşıma Kapasitesi)
    let bar_h = 38usize;
    let bar_w = 6usize;
    let bar_y = y0 + 10;

    draw_vertical_gauge(
        canvas,
        12,
        bar_y,
        bar_w,
        bar_h,
        (vitals.thirst / 100.0).clamp(0.0, 1.0),
        HUD_CYAN,
    );
    draw_droplet_icon(canvas, 12, bar_y + bar_h + 5, HUD_CYAN);

    draw_vertical_gauge(
        canvas,
        26,
        bar_y,
        bar_w,
        bar_h,
        (vitals.hunger / 100.0).clamp(0.0, 1.0),
        HUD_ICON_FLAME,
    );
    draw_food_icon(canvas, 26, bar_y + bar_h + 5, HUD_ICON_FLAME);

    draw_vertical_gauge(canvas, 40, bar_y, bar_w, bar_h, weight_frac, weight_col);
    draw_weight_icon(canvas, 40, bar_y + bar_h + 5, weight_col);

    // Sağ 2 parçalı yatay gösterge (Sağlık ve Enerji)
    let seg_count = 24usize;
    let seg_x = 76usize;

    // Sağlık satırı (kırmızı kalp + parçalı çubuk + sayı)
    let hp_y = y0 + 15;
    draw_heart_icon(canvas, 58, hp_y + 1, HUD_RED);
    draw_segmented_bar(
        canvas,
        seg_x,
        hp_y,
        seg_count,
        12,
        (vitals.health / 100.0).clamp(0.0, 1.0),
        HUD_RED,
    );
    let hp_str = format!("{}", vitals.health.round() as u32);
    canvas.draw_text_at(seg_x + seg_count * 5 + 8, hp_y + 2, &hp_str, HUD_WHITE, 1);

    // Enerji satırı (sarı şimşek + parçalı çubuk + sayı)
    let en_y = y0 + 38;
    draw_bolt_icon(canvas, 59, en_y + 1, HUD_GOLD);
    draw_segmented_bar(
        canvas,
        seg_x,
        en_y,
        seg_count,
        12,
        (vitals.energy / 100.0).clamp(0.0, 1.0),
        HUD_GOLD,
    );
    let en_str = format!("{}", vitals.energy.round() as u32);
    canvas.draw_text_at(seg_x + seg_count * 5 + 8, en_y + 2, &en_str, HUD_GOLD, 1);
}

/// 4. Sağ-Üst: Canlı voksel mini harita önbelleği (`136×136` harita + solunda `+`/`-` yakınlaştırma).
pub struct MinimapCache {
    size: usize,
    pixels: Vec<u8>,
    cached_heights: Vec<f32>,
    cached_biomes: Vec<u8>,
    last_grid_origin: Option<(i32, i32)>,
    last_rebuild_time: Option<std::time::Instant>,
    last_pos: Option<Vec3>,
    last_seed: u64,
    last_zoom_idx: usize,
    pub zoom_idx: usize,
}

impl Default for MinimapCache {
    fn default() -> Self {
        Self::new()
    }
}

impl MinimapCache {
    pub const MAP_SIZE: usize = 136;
    pub const PANEL_W: usize = 180;
    pub const PANEL_H: usize = 160;
    /// 2×2 px keskin mikro-voksel blokları -> 68×68 yüksek çözünürlüklü voksel harita ızgarası.
    const CELL_PX: usize = 2;
    /// 5 kademeli yakınlaştırma: blok başına metre (`0.25 m` çok yakın .. `4.0 m` geniş ada görünümü).
    const ZOOM_METERS_PER_CELL: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
    const ZOOM_LABELS: [&'static str; 5] = ["4X", "2X", "1X", ".5", ".2"];

    pub fn new() -> Self {
        Self {
            size: Self::MAP_SIZE,
            pixels: vec![MAP_DEEP_OCEAN; Self::MAP_SIZE * Self::MAP_SIZE],
            cached_heights: Vec::new(),
            cached_biomes: Vec::new(),
            last_grid_origin: None,
            last_rebuild_time: None,
            last_pos: None,
            last_seed: 0,
            last_zoom_idx: usize::MAX,
            zoom_idx: 2, // Varsayılan 1X (2.0 m/blok)
        }
    }

    pub fn invalidate(&mut self) {
        self.last_pos = None;
        self.last_grid_origin = None;
        self.last_rebuild_time = None;
    }

    /// Haritayı 1 kademe yakınlaştırır (`+`).
    pub fn zoom_in(&mut self) -> bool {
        if self.zoom_idx > 0 {
            self.zoom_idx -= 1;
            self.last_pos = None;
            self.last_grid_origin = None;
            self.last_rebuild_time = None;
            true
        } else {
            false
        }
    }

    /// Haritayı 1 kademe uzaklaştırır (`-`).
    pub fn zoom_out(&mut self) -> bool {
        if self.zoom_idx + 1 < Self::ZOOM_METERS_PER_CELL.len() {
            self.zoom_idx += 1;
            self.last_pos = None;
            self.last_grid_origin = None;
            self.last_rebuild_time = None;
            true
        } else {
            false
        }
    }

    /// Ekran piksel koordinatı (`cx, cy`) mini haritanın solundaki `+` veya `-` butonunun üstünde mi?
    /// `+` -> `Some(1)`, `-` -> `Some(-1)`, dışarıdaysa `None`.
    pub fn hit_test_zoom_button(cx: f64, cy: f64, win_w: u32) -> Option<i32> {
        let map_orig_x = (win_w as f64) - 194.0;
        let map_orig_y = 14.0;
        let lx = cx - map_orig_x;
        let ly = cy - map_orig_y;
        if !(4.0..=24.0).contains(&lx) {
            return None;
        }
        // + butonu: map_y = 16 -> y = 20..40
        if (20.0..=40.0).contains(&ly) {
            return Some(1);
        }
        // - butonu: y = 44..64
        if (44.0..=64.0).contains(&ly) {
            return Some(-1);
        }
        None
    }

    /// Oyuncu hareket ettiğinde, seed veya yakınlaştırma değiştiğinde voksel haritasını günceller;
    /// ardından `HUD_MINIMAP_Y` bölgesine sol `+`/`-` butonları, çerçeve ve yön okuyla çizer.
    pub fn draw(
        &mut self,
        canvas: &mut DebugHudCanvas,
        player_pos: Vec3,
        yaw_rad: f32,
        seed: u64,
        flora_lists: &[Vec<FloraInstance>],
    ) {
        let cell_m = Self::ZOOM_METERS_PER_CELL[self.zoom_idx.min(Self::ZOOM_METERS_PER_CELL.len() - 1)];
        let cur_origin = (
            (player_pos.x / cell_m).floor() as i32,
            (player_pos.z / cell_m).floor() as i32,
        );
        let move_thresh = (cell_m * 2.0).clamp(1.5, 6.0);
        let force_rebuild = self.last_seed != seed
            || self.last_zoom_idx != self.zoom_idx
            || self.last_grid_origin.is_none();
        let moved_enough = match self.last_pos {
            None => true,
            Some(p) => {
                let dx = p.x - player_pos.x;
                let dz = p.z - player_pos.z;
                dx * dx + dz * dz >= move_thresh * move_thresh
            }
        };
        let throttle_ok = self
            .last_rebuild_time
            .is_none_or(|t| t.elapsed().as_secs_f32() >= 0.25);
        let need_rebuild = force_rebuild || (moved_enough && throttle_ok);

        if need_rebuild {
            let snapped_center = Vec3::new(
                (cur_origin.0 as f32 + 0.5) * cell_m,
                player_pos.y,
                (cur_origin.1 as f32 + 0.5) * cell_m,
            );
            self.rebuild_terrain(snapped_center, cur_origin, seed, flora_lists);
            self.last_pos = Some(player_pos);
            self.last_seed = seed;
            self.last_zoom_idx = self.zoom_idx;
        }

        let y0 = HUD_MINIMAP_Y;
        let map_x = 34usize;
        let map_y = y0 + 16;
        let s = self.size;
        canvas.fill_rect(0, y0, Self::PANEL_W, Self::PANEL_H, HUD_TRANSPARENT);

        // Sol kenarda `+` (yakınlaştır) ve `-` (uzaklaştır) voksel butonları + ölçek etiketi
        let btn_x = 4usize;
        let plus_y = map_y + 4;
        let minus_y = map_y + 28;
        let can_in = self.zoom_idx > 0;
        let can_out = self.zoom_idx + 1 < Self::ZOOM_METERS_PER_CELL.len();

        // `+` butonu
        canvas.fill_rect(btn_x, plus_y, 20, 20, HUD_BG);
        canvas.draw_rect_border(btn_x, plus_y, 20, 20, 1, if can_in { HUD_BORDER } else { HUD_INPUT_BG });
        let plus_col = if can_in { HUD_WHITE } else { HUD_MUTED };
        canvas.fill_rect(btn_x + 5, plus_y + 9, 10, 2, plus_col);
        canvas.fill_rect(btn_x + 9, plus_y + 5, 2, 10, plus_col);

        // `-` butonu
        canvas.fill_rect(btn_x, minus_y, 20, 20, HUD_BG);
        canvas.draw_rect_border(btn_x, minus_y, 20, 20, 1, if can_out { HUD_BORDER } else { HUD_INPUT_BG });
        let minus_col = if can_out { HUD_WHITE } else { HUD_MUTED };
        canvas.fill_rect(btn_x + 5, minus_y + 9, 10, 2, minus_col);

        // Yakınlaştırma etiketi (ör. 4X, 2X, 1X, .5, .2)
        let z_lbl = Self::ZOOM_LABELS[self.zoom_idx.min(Self::ZOOM_LABELS.len() - 1)];
        canvas.fill_rect(btn_x, map_y + 54, 20, 14, HUD_BG);
        canvas.draw_rect_border(btn_x, map_y + 54, 20, 14, 1, HUD_INPUT_BG);
        canvas.draw_text_at(btn_x + 4, map_y + 57, z_lbl, HUD_GOLD, 1);

        // Üst kenarda ortalı "N" etiketi + ince dikey işaret
        let n_x = map_x + s / 2 - 3;
        canvas.draw_text_at(n_x, y0 + 2, "N", HUD_WHITE, 1);
        canvas.fill_rect(map_x + s / 2, y0 + 11, 1, 4, HUD_WHITE);

        // Önbellekli voksel harita piksellerini kopyala
        for py in 0..s {
            let row = py * s;
            for px in 0..s {
                canvas.set_pixel(map_x + px, map_y + py, self.pixels[row + px]);
            }
        }

        // İnce çerçeve + 4 beyaz köşe braketi
        canvas.draw_rect_border(map_x, map_y, s, s, 1, HUD_BORDER);
        canvas.draw_corner_brackets(map_x - 2, map_y - 2, s + 4, s + 4, 14, 2, HUD_WHITE);

        // Merkezde oyuncunun baktığı yöne dönen beyaz ok
        draw_player_arrow(
            canvas,
            (map_x + s / 2) as f32,
            (map_y + s / 2) as f32,
            yaw_rad,
        );

        // Alt ortada aktif biyom etiketi
        let cur_biome = mirugeng_voxel::terrain_noise::sample_biome_at(player_pos.x, player_pos.z, seed);
        let b_lbl = biome_short_label(cur_biome);
        let bw = b_lbl.len() * 6 + 8;
        let bx = map_x + (s.saturating_sub(bw)) / 2;
        let by = map_y + s - 13;
        canvas.fill_rect(bx, by, bw, 11, HUD_BG);
        canvas.draw_rect_border(bx, by, bw, 11, 1, HUD_BORDER);
        canvas.draw_text_at(bx + 4, by + 2, b_lbl, HUD_CYAN, 1);
    }

    fn rebuild_terrain(
        &mut self,
        center: Vec3,
        cur_origin: (i32, i32),
        seed: u64,
        flora_lists: &[Vec<FloraInstance>],
    ) {
        let s = self.size;
        let cp = Self::CELL_PX;
        let grid = s / cp; // 68x68 voksel karosu
        let half_g = (grid as f32) * 0.5;
        let cell_m = Self::ZOOM_METERS_PER_CELL[self.zoom_idx.min(Self::ZOOM_METERS_PER_CELL.len() - 1)];
        let step_h_m = (cell_m * 0.9).clamp(1.0, 4.5);

        let total = grid * grid;
        let mut heights = vec![0.0f32; total];
        let mut cell_col = vec![MAP_DEEP_OCEAN; total];

        let can_shift = self.last_seed == seed
            && self.last_zoom_idx == self.zoom_idx
            && self.cached_heights.len() == total
            && self.cached_biomes.len() == total
            && self.last_grid_origin.is_some();

        let (dx_cells, dz_cells) = if let (true, Some((prev_ox, prev_oz))) = (can_shift, self.last_grid_origin) {
            (cur_origin.0 - prev_ox, cur_origin.1 - prev_oz)
        } else {
            (i32::MAX, i32::MAX)
        };
        let use_shift = dx_cells.abs() < grid as i32 && dz_cells.abs() < grid as i32;

        let sample_cell_biome = |wx: f32, wz: f32, h: f32| -> u8 {
            if h < LANDSCAPE_WATER_Y_M - 6.0 {
                MAP_DEEP_OCEAN
            } else if h < LANDSCAPE_WATER_Y_M - 1.5 {
                MAP_SHALLOW_OCEAN
            } else if h < LANDSCAPE_WATER_Y_M + 0.3 {
                MAP_TROPICAL_REEF
            } else if h < LANDSCAPE_WATER_Y_M + 2.0 {
                MAP_DESERT // kıyı kumsalı
            } else if h > 158.0 {
                MAP_POLAR_SNOW
            } else if h > 124.0 {
                MAP_MOUNTAIN
            } else {
                match sample_biome_at(wx, wz, seed) {
                    BiomeId::Desert => MAP_DESERT,
                    BiomeId::Badlands => MAP_RED_CANYON,
                    BiomeId::Savanna => MAP_SAVANNA,
                    BiomeId::Tundra => MAP_TUNDRA,
                    BiomeId::Taiga | BiomeId::Swamp => MAP_TAIGA,
                    BiomeId::Jungle => MAP_RAINFOREST,
                    BiomeId::Volcanic => MAP_MOUNTAIN,
                    BiomeId::Mediterranean => MAP_TEMPERATE,
                    BiomeId::AutumnBamboo => MAP_RAINFOREST,
                    BiomeId::Cappadocia => MAP_RED_CANYON,
                    BiomeId::Plains | BiomeId::TemperateForest => {
                        let band = ((h - LANDSCAPE_WATER_Y_M) / 14.0).floor() as i32;
                        if band <= 1 {
                            MAP_TEMPERATE
                        } else if band == 2 {
                            MAP_RAINFOREST
                        } else {
                            MAP_TAIGA
                        }
                    }
                }
            }
        };

        for gy in 0..grid {
            let wz = center.z + (gy as f32 + 0.5 - half_g) * cell_m;
            for gx in 0..grid {
                let dst = gy * grid + gx;
                if use_shift {
                    let src_x = gx as i32 + dx_cells;
                    let src_y = gy as i32 + dz_cells;
                    if src_x >= 0 && src_x < grid as i32 && src_y >= 0 && src_y < grid as i32 {
                        let src = src_y as usize * grid + src_x as usize;
                        heights[dst] = self.cached_heights[src];
                        cell_col[dst] = self.cached_biomes[src];
                        continue;
                    }
                }
                let wx = center.x + (gx as f32 + 0.5 - half_g) * cell_m;
                let h = sample_landscape_height_m(wx, wz, seed);
                heights[dst] = h;
                cell_col[dst] = sample_cell_biome(wx, wz, h);
            }
        }

        self.cached_heights = heights;
        self.cached_biomes = cell_col;
        self.last_grid_origin = Some(cur_origin);
        self.last_rebuild_time = Some(std::time::Instant::now());

        let heights = &self.cached_heights;
        let cell_col = &self.cached_biomes;

        // Her 2×2 mikro-voksel karosunu gerçek kuzeybatı güneş eğimi (hillshade) + basamak konturuyla çiz
        for gy in 0..grid {
            for gx in 0..grid {
                let idx = gy * grid + gx;
                let h = heights[idx];
                let base_c = cell_col[idx];
                let is_water = h < LANDSCAPE_WATER_Y_M + 0.3;

                let h_up = if gy > 0 { heights[(gy - 1) * grid + gx] } else { h };
                let h_left = if gx > 0 { heights[gy * grid + gx - 1] } else { h };
                let h_dn = if gy + 1 < grid { heights[(gy + 1) * grid + gx] } else { h };
                let h_rt = if gx + 1 < grid { heights[gy * grid + gx + 1] } else { h };

                // Gerçek voksel eğim/gölgeleme (kuzeybatı ışık)
                let slope_x = (h_rt - h_left) / (cell_m * 2.0);
                let slope_z = (h_dn - h_up) / (cell_m * 2.0);
                let lit = -(slope_x * 0.7 + slope_z * 0.7);
                let contour = ((h - LANDSCAPE_WATER_Y_M) / step_h_m).floor() as i32;
                let c_up = if gy > 0 { ((h_up - LANDSCAPE_WATER_Y_M) / step_h_m).floor() as i32 } else { contour };
                let c_left = if gx > 0 { ((h_left - LANDSCAPE_WATER_Y_M) / step_h_m).floor() as i32 } else { contour };
                let c_dn = if gy + 1 < grid { ((h_dn - LANDSCAPE_WATER_Y_M) / step_h_m).floor() as i32 } else { contour };
                let c_rt = if gx + 1 < grid { ((h_rt - LANDSCAPE_WATER_Y_M) / step_h_m).floor() as i32 } else { contour };

                let hi_c = match base_c {
                    MAP_TEMPERATE => MAP_SAVANNA,
                    MAP_RAINFOREST => MAP_TEMPERATE,
                    MAP_TAIGA => MAP_RAINFOREST,
                    MAP_MOUNTAIN => HUD_MUTED,
                    MAP_DESERT => HUD_GOLD,
                    _ => base_c,
                };
                let sh_c = match base_c {
                    MAP_TEMPERATE => MAP_RAINFOREST,
                    MAP_RAINFOREST => MAP_TAIGA,
                    MAP_TAIGA => HUD_SHADOW,
                    MAP_MOUNTAIN => HUD_SHADOW,
                    MAP_POLAR_SNOW => MAP_MOUNTAIN,
                    MAP_DESERT => MAP_SAVANNA,
                    _ => base_c,
                };

                let mut shade_c = base_c;
                if !is_water {
                    if lit > 0.16 {
                        shade_c = hi_c;
                    } else if lit < -0.16 {
                        shade_c = sh_c;
                    }
                }
                let step_edge_hi = !is_water && (contour > c_up || contour > c_left);
                let step_edge_sh = !is_water && (contour > c_dn || contour > c_rt);
                let shore_foam = is_water
                    && ((h_up >= LANDSCAPE_WATER_Y_M + 0.3)
                        || (h_left >= LANDSCAPE_WATER_Y_M + 0.3)
                        || (h_dn >= LANDSCAPE_WATER_Y_M + 0.3)
                        || (h_rt >= LANDSCAPE_WATER_Y_M + 0.3));

                let px0 = gx * cp;
                let py0 = gy * cp;
                for ly in 0..cp {
                    for lx in 0..cp {
                        let c = if shore_foam {
                            MAP_TROPICAL_REEF
                        } else if step_edge_hi && (lx == 0 || ly == 0) {
                            hi_c
                        } else if step_edge_sh && (lx == cp - 1 || ly == cp - 1) {
                            sh_c
                        } else {
                            shade_c
                        };
                        self.pixels[(py0 + ly) * s + (px0 + lx)] = c;
                    }
                }
            }
        }

        // Yakındaki ağaçları yuvarlak nokta yerine kare voksel ağaç blokları + alt-sağ gölgesiyle bas
        let half_m = half_g * cell_m + cell_m * 2.0;
        let tree_px = if cell_m <= 0.6 {
            6i32
        } else if cell_m <= 1.2 {
            4i32
        } else if cell_m <= 2.5 {
            3i32
        } else {
            2i32
        };
        let px_per_m = (cp as f32) / cell_m;
        let half_px = (s as f32) * 0.5;
        for vi in 0..TREE_KIND_COUNT {
            let slot = SPECIES_TREE_BASE + vi * TREE_LOD_COUNT;
            let Some(list) = flora_lists.get(slot) else {
                continue;
            };
            for inst in list {
                let dx = inst.pos_scale[0] - center.x;
                let dz = inst.pos_scale[2] - center.z;
                if dx.abs() > half_m || dz.abs() > half_m {
                    continue;
                }
                let mx = (half_px + dx * px_per_m).floor() as i32 - tree_px / 2;
                let mz = (half_px + dz * px_per_m).floor() as i32 - tree_px / 2;
                // 1 px alt-sağ voksel gölgesi
                for oy in 1..=tree_px {
                    for ox in 1..=tree_px {
                        if ox < tree_px && oy < tree_px {
                            continue;
                        }
                        let tx = mx + ox;
                        let tz = mz + oy;
                        if tx >= 0 && tz >= 0 && (tx as usize) < s && (tz as usize) < s {
                            self.pixels[tz as usize * s + tx as usize] = HUD_SHADOW;
                        }
                    }
                }
                // Kare voksel ağaç tacı (üst-sol aydınlık yaprak, alt-sağ koyu gölge)
                for oy in 0..tree_px {
                    for ox in 0..tree_px {
                        let tx = mx + ox;
                        let tz = mz + oy;
                        if tx >= 0 && tz >= 0 && (tx as usize) < s && (tz as usize) < s {
                            let c = if ox == 0 || oy == 0 {
                                MAP_RAINFOREST
                            } else {
                                MAP_TAIGA
                            };
                            self.pixels[tz as usize * s + tx as usize] = c;
                        }
                    }
                }
            }
        }
    }
}

pub fn biome_short_label(b: mirugeng_voxel::biome_gen::BiomeId) -> &'static str {
    use mirugeng_voxel::biome_gen::BiomeId;
    match b {
        BiomeId::Taiga => "TAIGA",
        BiomeId::Tundra => "SNOW",
        BiomeId::Desert => "DESERT",
        BiomeId::Plains => "PLAINS",
        BiomeId::TemperateForest => "FOREST",
        BiomeId::Swamp => "SWAMP",
        BiomeId::Jungle => "JUNGLE",
        BiomeId::Savanna => "SAVANNA",
        BiomeId::Badlands => "CANYON",
        BiomeId::Volcanic => "VOLCANO",
        BiomeId::Mediterranean => "MEDITERRANEAN",
        BiomeId::AutumnBamboo => "BAMBOO",
        BiomeId::Cappadocia => "CAPPADOCIA",
    }
}

fn draw_vertical_gauge(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac: f32,
    fill_col: u8,
) {
    canvas.fill_rect(x, y, w, h, HUD_INPUT_BG);
    let fill_h = ((h as f32) * frac.clamp(0.0, 1.0)).round() as usize;
    if fill_h > 0 {
        canvas.fill_rect(x, y + (h - fill_h), w, fill_h, fill_col);
    }
}

fn draw_segmented_bar(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    segments: usize,
    h: usize,
    frac: f32,
    fill_col: u8,
) {
    let filled = ((segments as f32) * frac.clamp(0.0, 1.0)).round() as usize;
    for i in 0..segments {
        let sx = x + i * 5;
        let col = if i < filled { fill_col } else { HUD_INPUT_BG };
        canvas.fill_rect(sx, y, 3, h, col);
    }
}

fn draw_filled_circle(canvas: &mut DebugHudCanvas, cx: i32, cy: i32, r: i32, col: u8) {
    let r2 = r * r;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r2 {
                let px = cx + dx;
                let py = cy + dy;
                if px >= 0 && py >= 0 {
                    canvas.set_pixel(px as usize, py as usize, col);
                }
            }
        }
    }
}

fn draw_degree_symbol(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    canvas.set_pixel(x + 1, y, col);
    canvas.set_pixel(x, y + 1, col);
    canvas.set_pixel(x + 2, y + 1, col);
    canvas.set_pixel(x + 1, y + 2, col);
}

fn draw_droplet_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    const ROWS: [u8; 6] = [0b00100, 0b01110, 0b01110, 0b11111, 0b11111, 0b01110];
    draw_mini_bitmap(canvas, x, y, &ROWS, 5, col);
}

fn draw_food_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    const ROWS: [u8; 6] = [0b01110, 0b11111, 0b11110, 0b01100, 0b00110, 0b00011];
    draw_mini_bitmap(canvas, x, y, &ROWS, 5, col);
}

fn draw_weight_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    const ROWS: [u8; 6] = [0b01110, 0b01010, 0b11111, 0b11111, 0b11111, 0b11111];
    draw_mini_bitmap(canvas, x, y, &ROWS, 5, col);
}

fn draw_heart_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    const ROWS: [u16; 8] = [
        0b011001100,
        0b111111110,
        0b111111110,
        0b111111110,
        0b011111100,
        0b001111000,
        0b000110000,
        0b000000000,
    ];
    for (ry, &bits) in ROWS.iter().enumerate() {
        for rx in 0..9usize {
            if (bits & (1 << (8 - rx))) != 0 {
                canvas.set_pixel(x + rx, y + ry, col);
            }
        }
    }
}

fn draw_bolt_icon(canvas: &mut DebugHudCanvas, x: usize, y: usize, col: u8) {
    const ROWS: [u8; 9] = [
        0b001110,
        0b011100,
        0b111000,
        0b111111,
        0b001110,
        0b011100,
        0b111000,
        0b110000,
        0b100000,
    ];
    draw_mini_bitmap(canvas, x, y, &ROWS, 6, col);
}

fn draw_mini_bitmap(
    canvas: &mut DebugHudCanvas,
    x: usize,
    y: usize,
    rows: &[u8],
    width: usize,
    col: u8,
) {
    for (ry, &bits) in rows.iter().enumerate() {
        for rx in 0..width {
            if (bits & (1 << (width - 1 - rx))) != 0 {
                canvas.set_pixel(x + rx, y + ry, col);
            }
        }
    }
}

/// Harita merkezine oyuncunun `yaw_rad` yönüne göre dönmüş beyaz yön oku çizer.
fn draw_player_arrow(canvas: &mut DebugHudCanvas, cx: f32, cy: f32, yaw_rad: f32) {
    let fx = yaw_rad.cos();
    let fz = yaw_rad.sin();
    let rx = -fz;
    let rz = fx;

    // 1 px koyu gölge + parlak beyaz ok üçgeni
    for pass in 0..2 {
        let (off, col) = if pass == 0 {
            (1.0f32, HUD_SHADOW)
        } else {
            (0.0f32, HUD_WHITE)
        };
        for dy in -6i32..=6 {
            for dx in -6i32..=6 {
                let dxf = dx as f32;
                let dyf = dy as f32;
                let along = dxf * fx + dyf * fz;
                let side = (dxf * rx + dyf * rz).abs();
                // Ok ucu along=+5, kanatlar along=-4 (çentikli)
                let in_arrow = along <= 5.2
                    && along >= -4.0
                    && side <= (5.2 - along) * 0.48
                    && !(along < -1.8 && side < (-along - 1.8) * 0.9);
                if in_arrow {
                    let px = (cx + dxf + off).round() as usize;
                    let py = (cy + dyf + off).round() as usize;
                    canvas.set_pixel(px, py, col);
                }
            }
        }
    }
}

/// Sağ-alt ekranda kısa süre görünüp kaybolan eşya/olay bildirimi (`+2.0K ODUN`, `+1 MEYVE`).
#[derive(Debug, Clone)]
pub struct PickupToast {
    pub text: String,
    pub timer: f32,
    pub color: u8,
}

#[derive(Debug, Default)]
pub struct ToastQueue {
    items: Vec<PickupToast>,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn push(&mut self, text: impl Into<String>, color: u8) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        // Aynı mesaj üst üste gelirse süresini yenile
        if let Some(last) = self.items.last_mut() {
            if last.text == text {
                last.timer = 2.6;
                last.color = color;
                return;
            }
        }
        self.items.push(PickupToast {
            text,
            timer: 2.6,
            color,
        });
        while self.items.len() > 4 {
            self.items.remove(0);
        }
    }

    pub fn update(&mut self, dt: f32) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let before = self.items.len();
        for t in &mut self.items {
            t.timer -= dt;
        }
        self.items.retain(|t| t.timer > 0.0);
        self.items.len() != before
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.items.clear();
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `hud_data` içinde `x=260..512, y=HUD_SURVIVAL_Y..HUD_SURVIVAL_Y+72` (`252x72`) alanına çizer.
    pub fn draw(&self, canvas: &mut DebugHudCanvas) {
        let x0 = 260usize;
        let y0 = HUD_SURVIVAL_Y;
        let area_w = 252usize;
        let area_h = 72usize;
        canvas.fill_rect(x0, y0, area_w, area_h, HUD_TRANSPARENT);
        if self.items.is_empty() {
            return;
        }
        let row_h = 16usize;
        let count = self.items.len().min(4);
        let start_y = y0 + area_h.saturating_sub(count * row_h + 2);
        for (i, toast) in self.items.iter().rev().take(4).rev().enumerate() {
            let ry = start_y + i * row_h;
            let text_w = toast.text.len().min(36) * 6;
            let box_w = (text_w + 14).clamp(52, area_w - 4);
            let bx = x0 + area_w - box_w - 2;
            let border_col = if toast.timer < 0.45 {
                HUD_MUTED
            } else {
                HUD_BORDER
            };
            let text_col = if toast.timer < 0.45 {
                HUD_MUTED
            } else {
                toast.color
            };
            canvas.fill_rect(bx, ry, box_w, 14, HUD_BG);
            canvas.draw_rect_border(bx, ry, box_w, 14, 1, border_col);
            canvas.fill_rect(bx + 2, ry + 2, 2, 10, text_col);
            canvas.draw_text_at(bx + 7, ry + 4, &toast.text, text_col, 1);
        }
    }
}

/// Düşük can / açlık / susuzluk veya darbe kırmızı kenar vinyet şiddetini (`0..=255`)
/// `hud_data` köşesindeki `(511, HUD_TOTAL_HEIGHT - 1)` kontrol baytına yazar.
pub fn write_vignette_byte(canvas: &mut DebugHudCanvas, intensity: u8) {
    canvas.set_pixel(511, HUD_TOTAL_HEIGHT - 1, intensity);
}

/// Savaş geri bildirim kontrol baytlarını (`495..=497, 951`) yazar:
/// - `495`: nişangâh vuruş işareti (`hit_marker_t / 0.22`)
/// - `496`: hasar yön açısı (`-PI..=PI` -> `0..=255`, `0` = ön/üst)
/// - `497`: yönlü kırmızı kenar vinyeti şiddeti (`hurt_dir_str`)
pub fn write_combat_hud_bytes(canvas: &mut DebugHudCanvas, vitals: &SurvivalVitals) {
    let y = HUD_TOTAL_HEIGHT - 1;
    let hit_ratio = if vitals.hit_marker_t.is_finite() {
        (vitals.hit_marker_t / HIT_MARKER_DURATION_S).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ang_ratio = if vitals.hurt_dir_angle.is_finite() {
        ((vitals.hurt_dir_angle / std::f32::consts::PI) * 0.5 + 0.5).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let str_ratio = if vitals.hurt_dir_str.is_finite() {
        vitals.hurt_dir_str.clamp(0.0, 1.0)
    } else {
        0.0
    };
    canvas.set_pixel(495, y, (hit_ratio * 255.0).round() as u8);
    canvas.set_pixel(496, y, (ang_ratio * 255.0).round() as u8);
    canvas.set_pixel(497, y, (str_ratio * 255.0).round() as u8);
}

/// Hotbar 1. slotunun hemen soluna kompakt sol-el (Offhand / `F`) yuvasını çizer.
pub fn draw_offhand_slot(canvas: &mut DebugHudCanvas, inv: &InventoryState, shield_blocking: bool) {
    let x = 1usize;
    let y = 422usize;
    let w = 22usize;
    let h = 42usize;
    let offhand = inv.offhand_stack();
    let key_col = if shield_blocking { HUD_GOLD } else { HUD_CYAN };
    canvas.draw_text_at(x + 2, y - 11, "0", key_col, 1);
    canvas.fill_rect(x, y, w, h, if offhand.is_some() { HUD_BTN_HOVER } else { HUD_BG });
    canvas.draw_rect_border(x, y, w, h, 1, if shield_blocking { HUD_GOLD } else { HUD_BORDER });
    if let Some(st) = offhand {
        let entry = &CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)];
        draw_item_icon(canvas, x + 2, y + 10, 18, entry);
        let max_dur = crate::catalog::max_durability_for(entry.role);
        if max_dur > 0 {
            let dfrac = (st.durability as f32 / max_dur as f32).clamp(0.0, 1.0);
            let bar_w = w.saturating_sub(4);
            let fill_w = (dfrac * bar_w as f32).round() as usize;
            let bar_col = if dfrac > 0.60 {
                HUD_GREEN
            } else if dfrac >= 0.25 {
                HUD_GOLD
            } else {
                HUD_RED
            };
            canvas.fill_rect(x + 2, y + h - 4, bar_w, 2, HUD_INPUT_BG);
            if fill_w > 0 {
                canvas.fill_rect(x + 2, y + h - 4, fill_w, 2, bar_col);
            }
        } else {
            let extra_v = inv.voxel_remainder.get(st.item).copied().unwrap_or(0) as u64;
            let cs = format_stack_badge(st, extra_v);
            if !cs.is_empty() {
                let cx = x + w.saturating_sub(cs.chars().count() * 6 + 1);
                canvas.draw_text_at(cx.max(x + 1), y + h - 10, &cs, HUD_WHITE, 1);
            }
        }
    }
}

/// Sol-el (offhand) viewmodel eşya kodunu `hud_data` `(494, 951)` baytına yazar (`0` = boş, bit 7 = kalkan blokta).
pub fn write_offhand_viewmodel_byte(
    canvas: &mut DebugHudCanvas,
    offhand_item: Option<usize>,
    shield_blocking: bool,
) {
    let y = HUD_TOTAL_HEIGHT - 1;
    let base_code = offhand_item.map(|i| ((i + 1).min(126)) as u8).unwrap_or(0);
    let item_code = if base_code > 0 && shield_blocking {
        base_code | 0x80
    } else {
        base_code
    };
    canvas.set_pixel(494, y, item_code);
}

/// Sağ-alt ekrandaki gerçek 3B voksel raymarched elde tutulan eşya parametrelerini
/// `hud_data` son satırındaki kontrol baytlarına (`500..=503, 951`) yazar.
/// GPU (`hud.frag`) bu baytları okuyup tam 60+ FPS gerçek 3B mikro-voksel + ateş animasyonu
/// ve nişangâh çevresi kırma ilerleme halkasını çizer.
pub fn write_held_viewmodel_params(
    canvas: &mut DebugHudCanvas,
    active_item: Option<usize>,
    bob_amp: f32,
    swing_phase: f32,
    equip_t: f32,
) {
    let y = HUD_TOTAL_HEIGHT - 1;
    // None (boş slot) -> 0u8 (hiçbir şey çizilmez); eşyalar -> (item_id + 1)
    let item_code = active_item.map(|i| ((i + 1).min(254)) as u8).unwrap_or(0);
    let bob_u8 = ((bob_amp / 0.056).clamp(0.0, 1.0) * 255.0).round() as u8;
    let swing_u8 = (swing_phase.clamp(0.0, 1.0) * 255.0).round() as u8;
    let equip_u8 = (equip_t.clamp(0.0, 1.0) * 255.0).round() as u8;
    canvas.set_pixel(500, y, item_code);
    canvas.set_pixel(501, y, bob_u8);
    canvas.set_pixel(502, y, swing_u8);
    canvas.set_pixel(504, y, equip_u8);
}

/// Viewmodel ek kontrol baytlarını (`505..=508, 951`) yazar:
/// kamera dönüş gecikmesi (`sway_x/y`), kılıç kombo / kazma gerilme biti ve vuruş darbe flaşı.
pub fn write_held_viewmodel_extra(
    canvas: &mut DebugHudCanvas,
    sway_x: f32,
    sway_y: f32,
    combo_bits: u8,
    hit_flash: f32,
) {
    let y = HUD_TOTAL_HEIGHT - 1;
    let sx = ((sway_x.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
    let sy = ((sway_y.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
    let hf = (hit_flash.clamp(0.0, 1.0) * 255.0).round() as u8;
    canvas.set_pixel(505, y, sx);
    canvas.set_pixel(506, y, sy);
    canvas.set_pixel(507, y, combo_bits);
    canvas.set_pixel(508, y, hf);
}

/// Aktif ağaç kesimi / kütük doğrama / blok kazımı ilerlemesini (`0.0..=1.0`)
/// `hud_data` son satırındaki `(503, HUD_TOTAL_HEIGHT - 1)` baytına yazar.
pub fn write_mining_progress_byte(canvas: &mut DebugHudCanvas, progress_01: f32) {
    let y = HUD_TOTAL_HEIGHT - 1;
    let p_u8 = (progress_01.clamp(0.0, 1.0) * 255.0).round() as u8;
    canvas.set_pixel(503, y, p_u8);
}

// ============================================================================
// Faz 1 İstasyon Panelleri (Taş Ocak 3-slot, Sandık 27-slot) ve Durum Rozetleri
// ============================================================================

/// Açık dünya istasyonu paneli durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenStation {
    #[default]
    None,
    Furnace(usize),
    Chest(usize),
}

impl OpenStation {
    #[inline]
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Açık istasyon panelindeki tıklanabilir yuva veya düğme hedefi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationSlotHit {
    FurnaceInput,
    FurnaceFuel,
    FurnaceOutput,
    ChestSlot(usize),
    InvSlot(usize),
    CloseButton,
}

/// `storage.rs` bağımlılığı olmadan sandık yuvası görünümü.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChestSlotView {
    pub item: usize,
    pub count: u32,
    pub durability: u16,
}

/// `furnace.rs` / `storage.rs` bağımlılığı olmadan Taş Ocak görünümü.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FurnaceView {
    pub input: Option<(usize, u32)>,
    pub fuel: Option<(usize, u32)>,
    pub output: Option<(usize, u32)>,
    pub burn_ratio: f32,
    pub cook_ratio: f32,
    pub is_burning: bool,
}

/// `512x480` panel yerel uzayında dikdörtgen (çizim ve hit-test tek kaynak).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudRect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl HudRect {
    #[inline]
    pub const fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x as i32
            && px < (self.x + self.w) as i32
            && py >= self.y as i32
            && py < (self.y + self.h) as i32
    }

    #[allow(dead_code)]
    #[inline]
    pub fn center(&self) -> (f32, f32) {
        (
            self.x as f32 + self.w as f32 * 0.5,
            self.y as f32 + self.h as f32 * 0.5,
        )
    }

    #[cfg(test)]
    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

/// Ekran veya tuval koordinatını ortalanmış `512x480` panel yerel koordinatına çevirir.
#[inline]
fn to_station_local(mx: f32, my: f32, canvas_w: f32, canvas_h: f32) -> Option<(i32, i32)> {
    if !mx.is_finite() || !my.is_finite() || !canvas_w.is_finite() || !canvas_h.is_finite() {
        return None;
    }
    let ox = (canvas_w - HUD_WIDTH as f32) * 0.5;
    let oy = (canvas_h - HUD_HEIGHT as f32) * 0.5;
    Some(((mx - ox).floor() as i32, (my - oy).floor() as i32))
}

/// 3-slot Taş Ocak + 36-slot envanter yerleşim geometrisi (çizim ve hit-test ortak).
#[derive(Debug, Clone, Copy)]
pub struct FurnaceLayout {
    pub station_card: HudRect,
    pub close_btn: HudRect,
    pub input_slot: HudRect,
    pub flame_bar: HudRect,
    pub fuel_slot: HudRect,
    pub cook_bar: HudRect,
    pub output_slot: HudRect,
    /// `0..9` hotbar, `9..36` çanta (envanter indeksleriyle birebir aynı).
    pub inv_slots: [HudRect; 36],
    pub divider_y: usize,
    pub backpack_label_y: usize,
    pub hotbar_label_y: usize,
}

impl FurnaceLayout {
    pub fn compute() -> Self {
        let station_card = HudRect::new(28, 54, 456, 174);
        let close_btn = HudRect::new(HUD_WIDTH - 34, 10, 24, 22);
        let input_slot = HudRect::new(118, 74, 52, 52);
        let flame_bar = HudRect::new(128, 132, 32, 22);
        let fuel_slot = HudRect::new(118, 160, 52, 52);
        let cook_bar = HudRect::new(196, 128, 104, 24);
        let output_slot = HudRect::new(326, 108, 64, 64);

        let slot_sz = 42usize;
        let gap = 4usize;
        let stride = slot_sz + gap;
        let grid_w = 9 * slot_sz + 8 * gap;
        let grid_x = (HUD_WIDTH - grid_w) / 2;
        let backpack_label_y = 235usize;
        let backpack_y = 245usize;
        let divider_y = 386usize;
        let hotbar_label_y = 391usize;
        let hotbar_y = 402usize;

        let mut inv_slots = [HudRect::new(0, 0, slot_sz, slot_sz); 36];
        for col in 0..9usize {
            inv_slots[col] = HudRect::new(grid_x + col * stride, hotbar_y, slot_sz, slot_sz);
        }
        for row in 0..3usize {
            for col in 0..9usize {
                let idx = 9 + row * 9 + col;
                inv_slots[idx] =
                    HudRect::new(grid_x + col * stride, backpack_y + row * stride, slot_sz, slot_sz);
            }
        }

        Self {
            station_card,
            close_btn,
            input_slot,
            flame_bar,
            fuel_slot,
            cook_bar,
            output_slot,
            inv_slots,
            divider_y,
            backpack_label_y,
            hotbar_label_y,
        }
    }

    pub fn hit_test(&self, lx: i32, ly: i32) -> Option<StationSlotHit> {
        if self.close_btn.contains(lx, ly) {
            return Some(StationSlotHit::CloseButton);
        }
        if self.input_slot.contains(lx, ly) {
            return Some(StationSlotHit::FurnaceInput);
        }
        if self.fuel_slot.contains(lx, ly) {
            return Some(StationSlotHit::FurnaceFuel);
        }
        if self.output_slot.contains(lx, ly) {
            return Some(StationSlotHit::FurnaceOutput);
        }
        for (idx, rect) in self.inv_slots.iter().enumerate() {
            if rect.contains(lx, ly) {
                return Some(StationSlotHit::InvSlot(idx));
            }
        }
        None
    }
}

/// 27-slot Sandık + 36-slot envanter yerleşim geometrisi (çizim ve hit-test ortak).
#[derive(Debug, Clone, Copy)]
pub struct ChestLayout {
    pub close_btn: HudRect,
    pub chest_slots: [HudRect; 27],
    /// `0..9` hotbar, `9..36` çanta (envanter indeksleriyle birebir aynı).
    pub inv_slots: [HudRect; 36],
    pub chest_label_y: usize,
    pub chest_divider_y: usize,
    pub backpack_label_y: usize,
    pub hotbar_divider_y: usize,
    pub hotbar_label_y: usize,
}

impl ChestLayout {
    pub fn compute() -> Self {
        let close_btn = HudRect::new(HUD_WIDTH - 34, 10, 24, 22);
        let slot_sz = 44usize;
        let gap = 4usize;
        let stride = slot_sz + gap;
        let grid_w = 9 * slot_sz + 8 * gap;
        let grid_x = (HUD_WIDTH - grid_w) / 2;

        let chest_label_y = 52usize;
        let chest_y = 63usize;
        let chest_divider_y = 212usize;
        let backpack_label_y = 218usize;
        let backpack_y = 229usize;
        let hotbar_divider_y = 378usize;
        let hotbar_label_y = 384usize;
        let hotbar_y = 395usize;

        let mut chest_slots = [HudRect::new(0, 0, slot_sz, slot_sz); 27];
        for row in 0..3usize {
            for col in 0..9usize {
                let idx = row * 9 + col;
                chest_slots[idx] =
                    HudRect::new(grid_x + col * stride, chest_y + row * stride, slot_sz, slot_sz);
            }
        }

        let mut inv_slots = [HudRect::new(0, 0, slot_sz, slot_sz); 36];
        for col in 0..9usize {
            inv_slots[col] = HudRect::new(grid_x + col * stride, hotbar_y, slot_sz, slot_sz);
        }
        for row in 0..3usize {
            for col in 0..9usize {
                let idx = 9 + row * 9 + col;
                inv_slots[idx] =
                    HudRect::new(grid_x + col * stride, backpack_y + row * stride, slot_sz, slot_sz);
            }
        }

        Self {
            close_btn,
            chest_slots,
            inv_slots,
            chest_label_y,
            chest_divider_y,
            backpack_label_y,
            hotbar_divider_y,
            hotbar_label_y,
        }
    }

    pub fn hit_test(&self, lx: i32, ly: i32) -> Option<StationSlotHit> {
        if self.close_btn.contains(lx, ly) {
            return Some(StationSlotHit::CloseButton);
        }
        for (idx, rect) in self.chest_slots.iter().enumerate() {
            if rect.contains(lx, ly) {
                return Some(StationSlotHit::ChestSlot(idx));
            }
        }
        for (idx, rect) in self.inv_slots.iter().enumerate() {
            if rect.contains(lx, ly) {
                return Some(StationSlotHit::InvSlot(idx));
            }
        }
        None
    }
}

fn draw_station_close_btn(canvas: &mut DebugHudCanvas, rect: HudRect, hovered: bool) {
    canvas.fill_rect(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        if hovered { HUD_BTN_HOVER } else { HUD_INPUT_BG },
    );
    canvas.draw_rect_border(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1,
        if hovered { HUD_RED } else { HUD_BORDER },
    );
    let tx = rect.x + rect.w.saturating_sub(6) / 2;
    let ty = rect.y + rect.h.saturating_sub(7) / 2;
    canvas.draw_text_at(tx, ty, "X", if hovered { HUD_RED } else { HUD_WHITE }, 1);
}

fn draw_station_slot_box(
    canvas: &mut DebugHudCanvas,
    rect: HudRect,
    item_data: Option<(usize, u32, u16)>,
    highlighted: bool,
    hovered: bool,
    number: Option<usize>,
) {
    canvas.fill_rect(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        if hovered { HUD_BTN_HOVER } else { HUD_INPUT_BG },
    );
    let border_col = if hovered || highlighted {
        HUD_GOLD
    } else {
        HUD_BORDER
    };
    canvas.draw_rect_border(rect.x, rect.y, rect.w, rect.h, 1, border_col);
    if highlighted {
        canvas.fill_rect(rect.x + 1, rect.y + rect.h - 2, rect.w - 2, 2, HUD_GOLD);
    }
    if let Some(n) = number {
        canvas.draw_text_at(rect.x + 3, rect.y + 3, &format!("{n}"), HUD_MUTED, 1);
    }
    let Some((item_idx, count, durability)) = item_data else {
        return;
    };
    if count == 0 {
        return;
    }
    let Some(entry) = CATALOG_ITEMS.get(item_idx) else {
        return;
    };
    let icon_sz = if rect.w >= 60 {
        28
    } else if rect.w >= 50 {
        24
    } else {
        22
    };
    let ix = rect.x + rect.w.saturating_sub(icon_sz) / 2;
    let iy = rect.y + rect.h.saturating_sub(icon_sz + 8) / 2 + 1;
    draw_item_icon(canvas, ix, iy, icon_sz, entry);

    let st = ItemStack {
        item: item_idx,
        count,
        durability,
    };
    let badge = format_stack_badge(st, 0);
    if !badge.is_empty() {
        let bw = badge.chars().count() * 6;
        let bx = rect.x + rect.w.saturating_sub(bw + 3).max(2);
        canvas.draw_text_at(bx, rect.y + rect.h - 10, &badge, HUD_WHITE, 1);
    }

    let max_dur = max_durability_for(entry.role);
    if max_dur > 0 && durability > 0 && durability < max_dur {
        let dfrac = (durability as f32 / max_dur as f32).clamp(0.0, 1.0);
        let dw_total = rect.w.saturating_sub(8);
        let dx = rect.x + 4;
        let dy = rect.y + rect.h - 4;
        canvas.fill_rect(dx, dy, dw_total, 2, HUD_BG);
        let dw = ((dw_total as f32) * dfrac).round().clamp(1.0, dw_total as f32) as usize;
        let dcol = if dfrac <= 0.25 {
            HUD_RED
        } else if dfrac <= 0.55 {
            HUD_GOLD
        } else {
            HUD_GREEN
        };
        canvas.fill_rect(dx, dy, dw, 2, dcol);
    }
}

fn draw_station_inventory_grid(
    canvas: &mut DebugHudCanvas,
    inv_rects: &[HudRect; 36],
    inv: &InventoryState,
    hover: Option<StationSlotHit>,
) {
    for row in 0..3usize {
        for col in 0..9usize {
            let idx = 9 + row * 9 + col;
            let data = inv.slots[idx].map(|s| (s.item, s.count, s.durability));
            draw_station_slot_box(
                canvas,
                inv_rects[idx],
                data,
                false,
                hover == Some(StationSlotHit::InvSlot(idx)),
                None,
            );
        }
    }
    for col in 0..9usize {
        let data = inv.slots[col].map(|s| (s.item, s.count, s.durability));
        draw_station_slot_box(
            canvas,
            inv_rects[col],
            data,
            col == inv.active_slot,
            hover == Some(StationSlotHit::InvSlot(col)),
            Some(col + 1),
        );
    }
}

/// 3-slot Taş Ocak modal panelini çizer (`512x480` Nordic Dark Glass).
pub fn draw_furnace_panel(
    canvas: &mut DebugHudCanvas,
    view: &FurnaceView,
    inv: &InventoryState,
    hover: Option<StationSlotHit>,
    near_workbench: bool,
) {
    let layout = FurnaceLayout::compute();
    let sub = if near_workbench {
        "TEZGAH AKTIF | SHIFT+TIK: HIZLI AKTAR | ESC: KAPAT"
    } else {
        "SHIFT+TIK: HIZLI AKTAR | ESC: KAPAT"
    };
    canvas.draw_panel_frame("TAS OCAK", Some(sub));
    draw_station_close_btn(
        canvas,
        layout.close_btn,
        hover == Some(StationSlotHit::CloseButton),
    );

    // Üst istasyon kartı
    let card = layout.station_card;
    canvas.fill_rect(card.x, card.y, card.w, card.h, HUD_INPUT_BG);
    canvas.draw_rect_border(card.x, card.y, card.w, card.h, 1, HUD_BORDER);

    // Sol sütun: GIRDI + alev yanma göstergesi + YAKIT
    canvas.draw_text_at(layout.input_slot.x + 11, layout.input_slot.y - 10, "GIRDI", HUD_MUTED, 1);
    draw_station_slot_box(
        canvas,
        layout.input_slot,
        view.input.map(|(item, count)| (item, count, 0)),
        false,
        hover == Some(StationSlotHit::FurnaceInput),
        None,
    );

    // Alev yanma çubuğu (dikey dolum, yanarken sıcak turuncu-sarı)
    let fb = layout.flame_bar;
    let burn_r = if view.burn_ratio.is_finite() {
        view.burn_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    canvas.fill_rect(fb.x, fb.y, fb.w, fb.h, HUD_BG);
    canvas.draw_rect_border(
        fb.x,
        fb.y,
        fb.w,
        fb.h,
        1,
        if view.is_burning { HUD_ICON_FLAME } else { HUD_BORDER },
    );
    let inner_h = fb.h.saturating_sub(4);
    let fill_h = if view.is_burning && burn_r > 0.0 {
        ((inner_h as f32) * burn_r).round().clamp(1.0, inner_h as f32) as usize
    } else {
        0
    };
    if fill_h > 0 {
        let fy = fb.y + 2 + (inner_h - fill_h);
        canvas.fill_rect(fb.x + 2, fy, fb.w - 4, fill_h, HUD_ICON_FLAME);
        if fill_h >= 4 {
            canvas.fill_rect(fb.x + 6, fy + 2, fb.w - 12, fill_h - 3, HUD_GOLD);
        }
        if fill_h >= 7 {
            canvas.fill_rect(fb.x + 11, fy + 4, fb.w - 22, fill_h - 6, HUD_ICON_YELLOW);
        }
    }

    draw_station_slot_box(
        canvas,
        layout.fuel_slot,
        view.fuel.map(|(item, count)| (item, count, 0)),
        view.is_burning,
        hover == Some(StationSlotHit::FurnaceFuel),
        None,
    );
    canvas.draw_text_at(layout.fuel_slot.x + 11, layout.fuel_slot.y + layout.fuel_slot.h + 3, "YAKIT", HUD_MUTED, 1);

    // Orta: soldan sağa altın ilerleme çubuğu / ok (`cook_ratio`)
    let cb = layout.cook_bar;
    let cook_r = if view.cook_ratio.is_finite() {
        view.cook_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pct_str = format!("{}%", (cook_r * 100.0).round() as u32);
    let pw = pct_str.len() * 6;
    canvas.draw_text_at(
        cb.x + cb.w.saturating_sub(pw) / 2,
        cb.y - 12,
        &pct_str,
        if cook_r > 0.0 { HUD_GOLD } else { HUD_MUTED },
        1,
    );
    canvas.fill_rect(cb.x, cb.y, cb.w, cb.h, HUD_BG);
    canvas.draw_rect_border(
        cb.x,
        cb.y,
        cb.w,
        cb.h,
        1,
        if cook_r > 0.0 { HUD_GOLD } else { HUD_BORDER },
    );
    let bar_inner_w = cb.w.saturating_sub(4);
    let bar_fill_w = ((bar_inner_w as f32) * cook_r).round().min(bar_inner_w as f32) as usize;
    if bar_fill_w > 0 {
        canvas.fill_rect(cb.x + 2, cb.y + 2, bar_fill_w, cb.h - 4, HUD_GOLD);
        if cb.h > 8 {
            canvas.fill_rect(cb.x + 2, cb.y + 4, bar_fill_w, 3, HUD_ICON_YELLOW);
        }
    }
    // Çubuk ortasında sağa bakan küçük ok (`>`)
    canvas.draw_text_at(
        cb.x + cb.w / 2 - 3,
        cb.y + cb.h.saturating_sub(7) / 2,
        ">",
        if cook_r > 0.45 { HUD_BG } else { HUD_WHITE },
        1,
    );

    // Sağ sütun: büyük vurgulu CIKTI yuvası
    let out_slot = layout.output_slot;
    canvas.draw_text_at(out_slot.x + 17, out_slot.y - 12, "CIKTI", HUD_GOLD, 1);
    let has_out = view.output.is_some_and(|(_, c)| c > 0);
    draw_station_slot_box(
        canvas,
        out_slot,
        view.output.map(|(item, count)| (item, count, 0)),
        has_out,
        hover == Some(StationSlotHit::FurnaceOutput),
        None,
    );
    let st_lbl = if has_out {
        ("HAZIR", HUD_GREEN)
    } else if view.is_burning {
        ("YANIYOR", HUD_ICON_FLAME)
    } else {
        ("SONUK", HUD_MUTED)
    };
    let sw = st_lbl.0.len() * 6;
    canvas.draw_text_at(
        out_slot.x + out_slot.w.saturating_sub(sw) / 2,
        out_slot.y + out_slot.h + 10,
        st_lbl.0,
        st_lbl.1,
        1,
    );

    // Alt yarı: 36-slot oyuncu envanteri
    let grid_x = layout.inv_slots[0].x;
    let grid_w = (layout.inv_slots[8].x + layout.inv_slots[8].w) - grid_x;
    canvas.draw_text_at(grid_x, layout.backpack_label_y, "CANTA (27 SLOT)", HUD_MUTED, 1);
    canvas.fill_rect(grid_x, layout.divider_y, grid_w, 1, HUD_BORDER);
    canvas.draw_text_at(grid_x, layout.hotbar_label_y, "HOTBAR (1-9)", HUD_MUTED, 1);
    draw_station_inventory_grid(canvas, &layout.inv_slots, inv, hover);

    canvas.fill_rect(grid_x, 452, grid_w, 1, HUD_BORDER);
    canvas.draw_text_at(
        grid_x,
        460,
        "SOL: SEC/TASI | SHIFT+TIK: HIZLI AKTAR | ESC: KAPAT",
        HUD_MUTED,
        1,
    );
}

/// 3-slot Taş Ocak paneli tıklama testi (`FurnaceLayout::compute` ile birebir senkron).
pub fn hit_test_furnace_panel(
    mx: f32,
    my: f32,
    canvas_w: f32,
    canvas_h: f32,
) -> Option<StationSlotHit> {
    let (lx, ly) = to_station_local(mx, my, canvas_w, canvas_h)?;
    FurnaceLayout::compute().hit_test(lx, ly)
}

/// 27-slot Sandık modal panelini çizer (`512x480` Nordic Dark Glass).
pub fn draw_chest_panel(
    canvas: &mut DebugHudCanvas,
    slots: &[Option<ChestSlotView>; 27],
    inv: &InventoryState,
    hover: Option<StationSlotHit>,
) {
    let layout = ChestLayout::compute();
    canvas.draw_panel_frame(
        "SANDIK (27 SLOT)",
        Some("SHIFT+TIK: HIZLI AKTAR | ESC: KAPAT"),
    );
    draw_station_close_btn(
        canvas,
        layout.close_btn,
        hover == Some(StationSlotHit::CloseButton),
    );

    let grid_x = layout.chest_slots[0].x;
    let grid_w = (layout.chest_slots[8].x + layout.chest_slots[8].w) - grid_x;

    canvas.draw_text_at(grid_x, layout.chest_label_y, "SANDIK (27 SLOT)", HUD_GOLD, 1);
    for (idx, rect) in layout.chest_slots.iter().enumerate() {
        let data = slots[idx].map(|s| (s.item, s.count, s.durability));
        draw_station_slot_box(
            canvas,
            *rect,
            data,
            false,
            hover == Some(StationSlotHit::ChestSlot(idx)),
            None,
        );
    }

    canvas.fill_rect(grid_x, layout.chest_divider_y, grid_w, 1, HUD_BORDER);
    canvas.draw_text_at(grid_x, layout.backpack_label_y, "CANTA (27 SLOT)", HUD_MUTED, 1);
    canvas.fill_rect(grid_x, layout.hotbar_divider_y, grid_w, 1, HUD_BORDER);
    canvas.draw_text_at(grid_x, layout.hotbar_label_y, "HOTBAR (1-9)", HUD_MUTED, 1);
    draw_station_inventory_grid(canvas, &layout.inv_slots, inv, hover);

    canvas.fill_rect(grid_x, 449, grid_w, 1, HUD_BORDER);
    canvas.draw_text_at(
        grid_x,
        458,
        "TIK / SHIFT+TIK: HIZLI AKTAR | ESC: KAPAT",
        HUD_MUTED,
        1,
    );
}

/// 27-slot Sandık paneli tıklama testi (`ChestLayout::compute` ile birebir senkron).
pub fn hit_test_chest_panel(
    mx: f32,
    my: f32,
    canvas_w: f32,
    canvas_h: f32,
) -> Option<StationSlotHit> {
    let (lx, ly) = to_station_local(mx, my, canvas_w, canvas_h)?;
    ChestLayout::compute().hit_test(lx, ly)
}

/// Pusula altındaki boş şeritte aktif istasyon/ekipman rozetlerini (`TEZGAH`, `ATES`, `YELEK`) çizer.
/// `draw_compass_hud` çağrısından sonra çağrılmalıdır.
pub fn draw_station_badges(
    canvas: &mut DebugHudCanvas,
    near_workbench: bool,
    near_campfire: bool,
    vest_equipped: bool,
) {
    let mut badges: [(&str, u8, u8); 3] = [("", 0, 0); 3];
    let mut count = 0usize;
    if near_workbench {
        badges[count] = ("TEZGAH", HUD_CYAN, HUD_CYAN);
        count += 1;
    }
    if near_campfire {
        badges[count] = ("ATES", HUD_ICON_FLAME, HUD_GOLD);
        count += 1;
    }
    if vest_equipped {
        badges[count] = ("YELEK", HUD_GREEN, HUD_GREEN);
        count += 1;
    }
    if count == 0 {
        return;
    }
    let gap = 6usize;
    let total_w: usize = badges[..count]
        .iter()
        .map(|(lbl, _, _)| lbl.len() * 6 + 14)
        .sum::<usize>()
        + gap * count.saturating_sub(1);
    let area_x0 = 224usize;
    let area_w = 288usize;
    let mut bx = area_x0 + area_w.saturating_sub(total_w) / 2;
    let by = HUD_GAME_TOP_Y + 47;
    let bh = 14usize;
    for &(label, border_col, text_col) in &badges[..count] {
        let bw = label.len() * 6 + 14;
        canvas.fill_rect(bx, by, bw, bh, HUD_BG);
        canvas.draw_rect_border(bx, by, bw, bh, 1, border_col);
        canvas.fill_rect(bx + 3, by + 4, 3, 6, border_col);
        canvas.draw_text_at(bx + 9, by + 4, label, text_col, 1);
        bx += bw + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sun_angle_clock_and_day_rollover() {
        assert!((sun_angle_to_hour(0.0) - 6.0).abs() < 0.01);
        assert!((sun_angle_to_hour(std::f32::consts::FRAC_PI_2) - 12.0).abs() < 0.01);
        assert!((sun_angle_to_hour(std::f32::consts::PI) - 18.0).abs() < 0.01);

        let mut v = SurvivalVitals::new(std::f32::consts::PI * 1.45); // ~23:24
        assert_eq!(v.day_count, 0);
        v.update(0.05, std::f32::consts::PI * 1.55, false, false, false, false); // ~00:36
        assert_eq!(v.day_count, 1);
        assert_eq!(v.season_label(), "YAZ");
        // Incursion progress checks
        v.day_count = 0;
        assert!(v.incursion_progress(std::f32::consts::PI * 1.5) < 0.01); // Gün 0 @ 00:00
        v.day_count = 15;
        assert!((v.incursion_progress(std::f32::consts::PI * 1.5) - 0.5).abs() < 0.01); // Gün 15 @ 00:00
        v.day_count = 30;
        assert!((v.incursion_progress(std::f32::consts::PI * 1.5) - 1.0).abs() < 0.01); // Gün 30+ = 1.0
    }

    #[test]
    fn test_gameplay_hud_draws_without_panic() {
        let mut canvas = DebugHudCanvas::new();
        let vitals = SurvivalVitals::default();
        let inv = InventoryState::empty();
        let mut minimap = MinimapCache::new();
        let empty_flora: Vec<Vec<FloraInstance>> = Vec::new();

        draw_clock_weather_hud(&mut canvas, 0.26, &vitals, 19, 0, Some([true, false, false, false]));
        draw_compass_hud(&mut canvas, 1.2);
        draw_survival_vitals_hud(&mut canvas, &vitals, &inv, false);
        minimap.draw(&mut canvas, Vec3::new(0.0, 80.0, 0.0), 1.2, 42, &empty_flora);
    }

    #[test]
    fn test_minimap_sliding_shift_matches_full_rebuild() {
        let mut canvas = DebugHudCanvas::new();
        let empty_flora: Vec<Vec<FloraInstance>> = Vec::new();
        let mut shifted = MinimapCache::new();
        shifted.draw(&mut canvas, Vec3::new(0.5, 80.0, 0.5), 0.0, 42, &empty_flora);
        // Bypass throttle so shifted rebuild runs immediately.
        shifted.last_rebuild_time = None;
        shifted.draw(&mut canvas, Vec3::new(4.5, 80.0, 2.5), 0.0, 42, &empty_flora);

        let mut fresh = MinimapCache::new();
        fresh.draw(&mut canvas, Vec3::new(4.5, 80.0, 2.5), 0.0, 42, &empty_flora);
        assert_eq!(
            shifted.pixels, fresh.pixels,
            "kayan pencere guncellemesi tam yeniden uretimle ayni olmalidir"
        );
    }

    #[test]
    fn test_hud_carry_limit_reflects_leather_vest() {
        assert!((hud_carry_limit_kg(false) - 120.0).abs() < 1e-3);
        assert!((hud_carry_limit_kg(true) - 168.0).abs() < 1e-3);
    }

    #[test]
    fn test_consumable_food_restores_and_clamps_vitals() {
        let mut vitals = SurvivalVitals::default();
        vitals.hunger = 40.0;
        vitals.thirst = 70.0;
        vitals.health = 85.0;

        vitals.consume_food(35.0, 15.0, 10.0);
        assert!((vitals.hunger - 75.0).abs() < 1e-4);
        assert!((vitals.thirst - 85.0).abs() < 1e-4);
        assert!((vitals.health - 95.0).abs() < 1e-4);

        // Tekrar tüketim 100.0 üstüne taşmamalı
        vitals.consume_food(35.0, 15.0, 10.0);
        assert!((vitals.hunger - 100.0).abs() < 1e-4);
        assert!((vitals.thirst - 100.0).abs() < 1e-4);
        assert!((vitals.health - 100.0).abs() < 1e-4);
    }

    #[test]
    fn test_fall_damage_death_respawn_and_vignette() {
        let mut vitals = SurvivalVitals::default();
        vitals.day_count = 4;
        assert!(!vitals.apply_damage(80.0));
        assert!((vitals.health - 20.0).abs() < 1e-4);
        assert!(vitals.low_vitals_vignette_u8(1.0, false) > 0);
        assert_eq!(vitals.low_vitals_vignette_u8(1.0, true), 0);

        assert!(vitals.apply_damage(30.0));
        assert_eq!(vitals.health, 0.0);

        vitals.respawn_restore();
        assert_eq!(vitals.health, 100.0);
        assert_eq!(vitals.day_count, 4);
    }

    #[test]
    fn test_toast_queue_and_held_item_draw_without_panic() {
        let mut canvas = DebugHudCanvas::new();
        let mut toasts = ToastQueue::new();
        toasts.push("+2.0K ODUN", HUD_GREEN);
        toasts.push("+1 MEYVE", HUD_GOLD);
        toasts.draw(&mut canvas);
        assert_eq!(toasts.len(), 2);
        assert!(toasts.update(3.0));
        assert_eq!(toasts.len(), 0);

        write_vignette_byte(&mut canvas, 180);
    }

    #[test]
    fn test_fire_warmth_bonus_radius_and_cap() {
        let origin = Vec3::ZERO;
        assert_eq!(compute_fire_warmth_bonus_c(origin, &[]), 0);
        assert_eq!(compute_fire_warmth_bonus_c(origin, &[Vec3::new(6.1, 0.0, 0.0)]), 0);
        assert_eq!(compute_fire_warmth_bonus_c(origin, &[Vec3::ZERO]), 18);
        assert_eq!(compute_fire_warmth_bonus_c(origin, &[Vec3::new(3.0, 0.0, 0.0)]), 9);
        assert_eq!(
            compute_fire_warmth_bonus_c(origin, &[Vec3::ZERO, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0)]),
            18
        );
    }

    #[test]
    fn test_thermal_effect_cold_damage_and_fire_regen() {
        let mut v = SurvivalVitals::default();
        v.health = 80.0;
        v.energy = 80.0;
        v.hunger = 60.0;
        v.thirst = 60.0;
        // Soğukta ateşsiz: enerji ve can düşer
        v.apply_thermal_effect(10.0, -6, false, false);
        assert!(v.health < 80.0);
        assert!(v.energy < 80.0);
        // Ateş yanında: yeterli açlık/susuzlukta can yenilenir
        let hp_before = v.health;
        v.apply_thermal_effect(2.0, 10, true, false);
        assert!(v.health > hp_before);
        // Creative modda no-op
        let hp_c = v.health;
        let en_c = v.energy;
        v.apply_thermal_effect(10.0, -20, false, true);
        assert_eq!(v.health, hp_c);
        assert_eq!(v.energy, en_c);
    }

    #[test]
    fn test_contextual_hint_priority_and_campfire_prompt() {
        let mut inv = InventoryState::empty();
        // Normal gezmede nişan yanında görev metni çıkmaz
        assert_eq!(compute_contextual_hint(&inv, None, false, 0), None);
        // Elde Kamp Ateşi varsa sağ tık yerleştirme ipucu gelir
        assert_eq!(
            compute_contextual_hint(&inv, Some(crate::catalog::ITEM_CAMPFIRE), false, 0)
                .map(|(s, _)| s),
            Some("SAG TIK: KAMP ATESI YERLESTIR")
        );
        // Kamp ateşi yakınında çiğ yiyecek yoksa ısınma, varsa pişirme ipucu önceliklidir
        assert_eq!(
            compute_contextual_hint(&inv, None, true, 20).map(|(s, _)| s),
            Some("KAMP ATESI: ISINIYORSUN")
        );
        inv.add_item(crate::catalog::ITEM_BERRY, 1);
        assert_eq!(
            compute_contextual_hint(&inv, None, true, 20).map(|(s, _)| s),
            Some("E: YEMEK PISIR (KAMP ATESI)")
        );
    }

    #[test]
    fn test_starter_checklist_accepts_campfire_and_iron_tools() {
        let mut inv = InventoryState::empty();
        inv.add_item(2, 4); // Odun
        inv.add_item(1, 4); // Taş
        inv.add_item(crate::catalog::ITEM_IRON_AXE, 1);
        assert_eq!(survival_starter_checklist(&inv, false), Some([true, true, true, false]));
        // Yere konulmuş kamp ateşi veya envanterde kamp ateşi 4. adımı tamamlar
        assert_eq!(survival_starter_checklist(&inv, true), None);
        inv.add_item(crate::catalog::ITEM_CAMPFIRE, 1);
        assert_eq!(survival_starter_checklist(&inv, false), None);
    }

    #[test]
    fn test_write_held_viewmodel_params_swing_phase() {
        let mut canvas = DebugHudCanvas::new();
        let y = HUD_TOTAL_HEIGHT - 1;
        let idx = y * mirugeng_render::hud::HUD_WIDTH + 502;
        write_held_viewmodel_params(&mut canvas, Some(0), 0.0, 0.0, 1.0);
        assert_eq!(canvas.as_bytes()[idx], 0);
        write_held_viewmodel_params(&mut canvas, Some(0), 0.0, 0.5, 1.0);
        assert_eq!(canvas.as_bytes()[idx], 128);
        write_held_viewmodel_params(&mut canvas, Some(0), 0.0, 1.2, 1.0);
        assert_eq!(canvas.as_bytes()[idx], 255);
        write_held_viewmodel_params(&mut canvas, Some(0), 0.0, -0.3, 1.0);
        assert_eq!(canvas.as_bytes()[idx], 0);
    }

    #[test]
    fn test_write_offhand_viewmodel_byte() {
        let mut canvas = DebugHudCanvas::new();
        let y = HUD_TOTAL_HEIGHT - 1;
        let idx = y * mirugeng_render::hud::HUD_WIDTH + 494;
        write_offhand_viewmodel_byte(&mut canvas, None, false);
        assert_eq!(canvas.as_bytes()[idx], 0);
        write_offhand_viewmodel_byte(&mut canvas, Some(10), false);
        assert_eq!(canvas.as_bytes()[idx], 11);
        write_offhand_viewmodel_byte(&mut canvas, Some(crate::catalog::ITEM_SHIELD), true);
        assert_eq!(canvas.as_bytes()[idx], 49 | 0x80);
    }

    #[test]
    fn test_furnace_layout_bounds_and_non_overlapping() {
        let layout = FurnaceLayout::compute();
        let mut rects = vec![
            layout.close_btn,
            layout.input_slot,
            layout.flame_bar,
            layout.fuel_slot,
            layout.cook_bar,
            layout.output_slot,
        ];
        rects.extend_from_slice(&layout.inv_slots);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.w > 0 && a.h > 0);
            assert!(a.x + a.w <= HUD_WIDTH, "rect {i} x out of bounds: {a:?}");
            assert!(a.y + a.h <= HUD_HEIGHT, "rect {i} y out of bounds: {a:?}");
            for (j, b) in rects.iter().enumerate().skip(i + 1) {
                assert!(!a.intersects(b), "rects {i} ({a:?}) and {j} ({b:?}) overlap");
            }
        }
    }

    #[test]
    fn test_chest_layout_bounds_and_non_overlapping() {
        let layout = ChestLayout::compute();
        let mut rects = vec![layout.close_btn];
        rects.extend_from_slice(&layout.chest_slots);
        rects.extend_from_slice(&layout.inv_slots);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.w > 0 && a.h > 0);
            assert!(a.x + a.w <= HUD_WIDTH, "rect {i} x out of bounds: {a:?}");
            assert!(a.y + a.h <= HUD_HEIGHT, "rect {i} y out of bounds: {a:?}");
            for (j, b) in rects.iter().enumerate().skip(i + 1) {
                assert!(!a.intersects(b), "rects {i} ({a:?}) and {j} ({b:?}) overlap");
            }
        }
    }

    #[test]
    fn test_hit_test_furnace_panel_all_slots_and_screen_offset() {
        let layout = FurnaceLayout::compute();
        let w = HUD_WIDTH as f32;
        let h = HUD_HEIGHT as f32;
        let cases = [
            (layout.close_btn, StationSlotHit::CloseButton),
            (layout.input_slot, StationSlotHit::FurnaceInput),
            (layout.fuel_slot, StationSlotHit::FurnaceFuel),
            (layout.output_slot, StationSlotHit::FurnaceOutput),
        ];
        for (rect, expected) in cases {
            let (cx, cy) = rect.center();
            assert_eq!(hit_test_furnace_panel(cx, cy, w, h), Some(expected));
            assert_eq!(
                hit_test_furnace_panel(cx + 384.0, cy + 120.0, 1280.0, 720.0),
                Some(expected)
            );
        }
        for (idx, rect) in layout.inv_slots.iter().enumerate() {
            let (cx, cy) = rect.center();
            assert_eq!(
                hit_test_furnace_panel(cx, cy, w, h),
                Some(StationSlotHit::InvSlot(idx))
            );
        }
        assert_eq!(hit_test_furnace_panel(0.0, 0.0, w, h), None);
        assert_eq!(hit_test_furnace_panel(f32::NAN, 100.0, w, h), None);
    }

    #[test]
    fn test_hit_test_chest_panel_every_slot() {
        let layout = ChestLayout::compute();
        let w = 1280.0f32;
        let h = 720.0f32;
        let ox = (w - HUD_WIDTH as f32) * 0.5;
        let oy = (h - HUD_HEIGHT as f32) * 0.5;
        let (cbx, cby) = layout.close_btn.center();
        assert_eq!(
            hit_test_chest_panel(cbx + ox, cby + oy, w, h),
            Some(StationSlotHit::CloseButton)
        );
        for (idx, rect) in layout.chest_slots.iter().enumerate() {
            let (cx, cy) = rect.center();
            assert_eq!(
                hit_test_chest_panel(cx + ox, cy + oy, w, h),
                Some(StationSlotHit::ChestSlot(idx))
            );
        }
        for (idx, rect) in layout.inv_slots.iter().enumerate() {
            let (cx, cy) = rect.center();
            assert_eq!(
                hit_test_chest_panel(cx + ox, cy + oy, w, h),
                Some(StationSlotHit::InvSlot(idx))
            );
        }
        assert_eq!(hit_test_chest_panel(5.0, 5.0, w, h), None);
    }

    #[test]
    fn test_open_station_and_panel_draws_without_panic() {
        assert!(!OpenStation::default().is_open());
        assert!(OpenStation::Furnace(0).is_open());
        assert!(OpenStation::Chest(2).is_open());

        let mut canvas = DebugHudCanvas::new();
        let mut inv = InventoryState::empty();
        inv.add_item(1, 10);
        inv.add_item(crate::catalog::ITEM_STONE_AXE, 1);
        if let Some(st) = inv.slots[1].as_mut() {
            st.durability = 20;
        }

        let fview = FurnaceView {
            input: Some((crate::catalog::ITEM_RAW_MEAT, 4)),
            fuel: Some((2, 8)),
            output: Some((crate::catalog::ITEM_COOKED_FOOD, 2)),
            burn_ratio: 0.65,
            cook_ratio: 0.42,
            is_burning: true,
        };
        draw_furnace_panel(
            &mut canvas,
            &fview,
            &inv,
            Some(StationSlotHit::FurnaceOutput),
            true,
        );

        let mut chest: [Option<ChestSlotView>; 27] = [None; 27];
        chest[0] = Some(ChestSlotView {
            item: 2,
            count: 64,
            durability: 0,
        });
        chest[26] = Some(ChestSlotView {
            item: crate::catalog::ITEM_IRON_PICKAXE,
            count: 1,
            durability: 50,
        });
        draw_chest_panel(
            &mut canvas,
            &chest,
            &inv,
            Some(StationSlotHit::ChestSlot(0)),
        );

        draw_compass_hud(&mut canvas, 0.5);
        draw_station_badges(&mut canvas, true, true, true);
        // Hiçbir rozet aktif değilken de panik olmadan dönmeli.
        draw_station_badges(&mut canvas, false, false, false);
    }

    #[test]
    fn test_apply_hit_damage_iframes_and_vest_reduction() {
        let mut v = SurvivalVitals::default();
        assert!(!v.apply_hit_damage(20.0, false, Some(0.0)));
        assert!((v.health - 80.0).abs() < 1e-4);
        assert!((v.i_frames_t - PLAYER_IFRAMES_S).abs() < 1e-4);
        assert!((v.damage_flash - 1.0).abs() < 1e-4);
        assert!((v.hurt_dir_str - 1.0).abs() < 1e-4);

        // 0.30s sonra hâlâ i-frame aktif -> ikinci vuruş yoksayılmalı
        for _ in 0..3 {
            v.update(0.1, 0.26, false, false, false, false);
        }
        assert!(v.i_frames_t > 0.15);
        let hp_before = v.health;
        assert!(!v.apply_hit_damage(20.0, false, Some(1.0)));
        assert!((v.health - hp_before).abs() < 1e-4);

        // Toplam 0.60s (> 0.50s) sonra yeni vuruş isabet etmeli ve deri yelek %30 azaltmalı
        for _ in 0..3 {
            v.update(0.1, 0.26, false, false, false, false);
        }
        assert_eq!(v.i_frames_t, 0.0);
        let hp_before_vest = v.health;
        assert!(!v.apply_hit_damage(20.0, true, Some(-std::f32::consts::FRAC_PI_2)));
        assert!((hp_before_vest - v.health - 14.0).abs() < 1e-4);
        assert!((v.hurt_dir_angle + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn test_combat_feedback_decay_and_non_finite_guards() {
        let mut v = SurvivalVitals::default();
        assert!(!v.apply_hit_damage(f32::NAN, false, Some(0.5)));
        assert!(!v.apply_hit_damage(f32::INFINITY, false, Some(0.5)));
        assert!(!v.apply_hit_damage(-10.0, false, Some(0.5)));
        assert_eq!(v.health, 100.0);
        assert_eq!(v.i_frames_t, 0.0);

        // NaN açı hasarı engellememeli ama yön şiddetini bozmamalı
        assert!(!v.apply_hit_damage(10.0, false, Some(f32::NAN)));
        assert!((v.health - 90.0).abs() < 1e-4);
        assert_eq!(v.hurt_dir_str, 0.0);

        v.reset(0.26);
        assert!(!v.apply_hit_damage(10.0, false, Some(0.75)));
        v.trigger_hit_marker();
        assert!((v.hit_marker_t - HIT_MARKER_DURATION_S).abs() < 1e-5);

        // Non-finite dt sayaçları bozmamalı
        v.update(f32::NAN, 0.26, false, false, false, false);
        v.update(f32::INFINITY, 0.26, false, false, false, false);
        assert!(v.i_frames_t.is_finite() && (v.i_frames_t - PLAYER_IFRAMES_S).abs() < 1e-5);
        assert!(v.hurt_dir_str.is_finite() && (v.hurt_dir_str - 1.0).abs() < 1e-5);
        assert!(v.hit_marker_t.is_finite() && (v.hit_marker_t - HIT_MARKER_DURATION_S).abs() < 1e-5);

        // 0.30s sonra hit_marker_t tamamen sönmüş, hurt_dir_str hâlâ ~0.54 civarında olmalı
        for _ in 0..3 {
            v.update(0.1, 0.26, false, false, false, false);
        }
        assert_eq!(v.hit_marker_t, 0.0);
        assert!(v.hurt_dir_str > 0.45 && v.hurt_dir_str < 0.65);

        // 0.40s daha (toplam 0.70s > 0.65s) sonra hurt_dir_str sıfırlanmalı
        for _ in 0..4 {
            v.update(0.1, 0.26, false, false, false, false);
        }
        assert_eq!(v.hurt_dir_str, 0.0);

        // respawn_restore savaş sayaçlarını sıfırlamalı
        v.trigger_hit_marker();
        v.i_frames_t = 0.4;
        v.hurt_dir_angle = 1.2;
        v.hurt_dir_str = 0.9;
        v.respawn_restore();
        assert_eq!(v.i_frames_t, 0.0);
        assert_eq!(v.hurt_dir_angle, 0.0);
        assert_eq!(v.hurt_dir_str, 0.0);
        assert_eq!(v.hit_marker_t, 0.0);
    }

    #[test]
    fn test_write_combat_hud_bytes_cardinal_angles() {
        let mut canvas = DebugHudCanvas::new();
        let y = HUD_TOTAL_HEIGHT - 1;
        let row = y * HUD_WIDTH;
        let mut v = SurvivalVitals::default();

        v.trigger_hit_marker();
        v.hurt_dir_str = 1.0;

        let cases = [
            (0.0f32, 128u8),
            (std::f32::consts::FRAC_PI_2, 191u8),
            (-std::f32::consts::FRAC_PI_2, 64u8),
            (std::f32::consts::PI, 255u8),
            (-std::f32::consts::PI, 0u8),
        ];
        for (ang, expected_ang_byte) in cases {
            v.hurt_dir_angle = ang;
            write_combat_hud_bytes(&mut canvas, &v);
            assert_eq!(canvas.as_bytes()[row + 495], 255);
            let got_ang = canvas.as_bytes()[row + 496];
            assert!(
                got_ang.abs_diff(expected_ang_byte) <= 1,
                "angle {ang} -> expected ~{expected_ang_byte}, got {got_ang}"
            );
            assert_eq!(canvas.as_bytes()[row + 497], 255);
        }

        // Yarı şiddet ve sıfırlama kontrolü
        v.hit_marker_t = HIT_MARKER_DURATION_S * 0.5;
        v.hurt_dir_str = 0.0;
        write_combat_hud_bytes(&mut canvas, &v);
        assert!(canvas.as_bytes()[row + 495].abs_diff(128) <= 1);
        assert_eq!(canvas.as_bytes()[row + 497], 0);
    }

    #[test]
    fn test_lethal_hit_not_resurrected_by_regen() {
        let mut v = SurvivalVitals::new(0.0);
        v.hunger = 100.0;
        v.thirst = 100.0;
        let died = v.apply_hit_damage(150.0, false, Some(0.0));
        assert!(died);
        assert_eq!(v.health, 0.0);

        v.update(0.05, 0.0, false, false, false, false);
        v.apply_thermal_effect(0.05, 22, true, false);
        assert_eq!(
            v.health, 0.0,
            "lethal hit must not be resurrected by passive or campfire regen"
        );
    }

    #[test]
    fn test_compass_waypoints_draws_pin_in_fov() {
        let yaw_north = -std::f32::consts::FRAC_PI_2; // heading_deg = 0° (-Z)
        let origin = glam::DVec3::ZERO;
        let pin_y = HUD_GAME_TOP_Y + 16 - 6;
        let cx = 224 + 288 / 2;

        // 1) İleride (-Z, 20m) -> HUD_CYAN elmas çizilmeli
        let mut c_ahead = DebugHudCanvas::new();
        let wp_ahead = vec![("ev".to_string(), glam::DVec3::new(0.0, 0.0, -20.0))];
        draw_compass_waypoints(&mut c_ahead, yaw_north, origin, &wp_ahead);
        let ahead_idx = pin_y * HUD_WIDTH + cx;
        assert_eq!(
            c_ahead.as_bytes()[ahead_idx],
            HUD_CYAN,
            "waypoint directly ahead should draw HUD_CYAN pin at center"
        );

        // 2) Arkada (+Z, 20m) -> çizilmemeli
        let mut c_behind = DebugHudCanvas::new();
        let wp_behind = vec![("arka".to_string(), glam::DVec3::new(0.0, 0.0, 20.0))];
        draw_compass_waypoints(&mut c_behind, yaw_north, origin, &wp_behind);
        assert!(
            c_behind.as_bytes().iter().all(|&px| px != HUD_CYAN),
            "waypoint behind player must not draw HUD_CYAN pixels"
        );

        // 3) 1m'den yakın -> çizilmemeli
        let mut c_near = DebugHudCanvas::new();
        let wp_near = vec![("yakin".to_string(), glam::DVec3::new(0.0, 0.0, -0.5))];
        draw_compass_waypoints(&mut c_near, yaw_north, origin, &wp_near);
        assert!(
            c_near.as_bytes().iter().all(|&px| px != HUD_CYAN),
            "waypoint closer than 1m must not draw HUD_CYAN pixels"
        );
    }
}
