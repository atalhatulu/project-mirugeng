//! Prosedürel DSP + veri yolu (bus) tabanlı gerçek zamanlı ses motoru (`cpal`).
//!
//! Mimari:
//! - Veri yolları: `Master <- { Sfx, Ambience, Ui }` (kareli kaydırıcı eğrisi, 0'da tam sessizlik)
//! - Ana sınırlayıcı: 0 dBFS taşmasını önleyen yumuşak `tanh` tavanı
//! - Yan zincir (ducking): güçlü darbe/ağaç devrilme seslerinde ortam sesini geçici olarak kısar
//! - Tekrar kırıcı: her çalımda küçük perde (±1 yarım ton) ve ses düzeyi (±1.5 dB) çeşitlemesi
//! - İsteğe bağlı `.wav` geçersiz kılma: `assets/audio/<ad>.wav` (16-bit PCM) varsa prosedürel sesi değiştirir

mod mixer;
mod synth;
#[cfg(test)]
mod tests;

use mixer::MixerState;
use synth::build_sound_bank;

use std::sync::Arc;
use parking_lot::Mutex;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub(super) const MAX_VOICES: usize = 24;
pub(super) const MASTER_HEADROOM: f32 = 0.78;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioBus {
    Sfx,
    Ui,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum SoundId {
    FootstepGrass = 0,
    FootstepStone = 1,
    FootstepSand = 2,
    FootstepSnow = 3,
    FootstepWood = 4,
    FootstepWater = 5,
    Jump = 6,
    Land = 7,
    HitWood = 8,
    HitStone = 9,
    HitDirt = 10,
    HitSoft = 11,
    BlockPlace = 12,
    BlockBreak = 13,
    TreeFall = 14,
    ItemPickup = 15,
    CraftSuccess = 16,
    SplashEnter = 17,
    SplashExit = 18,
    UiClick = 19,
    UiOpen = 20,
    Thunder = 21,
    FireCrackle = 22,
    BowDraw = 23,
    BowRelease = 24,
    ArrowImpact = 25,
    SheepBleat = 26,
    CowMoo = 27,
    WolfGrowl = 28,
    HitMarker = 29,
}

impl SoundId {
    pub const COUNT: usize = 30;

    pub const ALL: [SoundId; Self::COUNT] = [
        SoundId::FootstepGrass,
        SoundId::FootstepStone,
        SoundId::FootstepSand,
        SoundId::FootstepSnow,
        SoundId::FootstepWood,
        SoundId::FootstepWater,
        SoundId::Jump,
        SoundId::Land,
        SoundId::HitWood,
        SoundId::HitStone,
        SoundId::HitDirt,
        SoundId::HitSoft,
        SoundId::BlockPlace,
        SoundId::BlockBreak,
        SoundId::TreeFall,
        SoundId::ItemPickup,
        SoundId::CraftSuccess,
        SoundId::SplashEnter,
        SoundId::SplashExit,
        SoundId::UiClick,
        SoundId::UiOpen,
        SoundId::Thunder,
        SoundId::FireCrackle,
        SoundId::BowDraw,
        SoundId::BowRelease,
        SoundId::ArrowImpact,
        SoundId::SheepBleat,
        SoundId::CowMoo,
        SoundId::WolfGrowl,
        SoundId::HitMarker,
    ];

    fn bus(self) -> AudioBus {
        match self {
            SoundId::UiClick | SoundId::UiOpen => AudioBus::Ui,
            _ => AudioBus::Sfx,
        }
    }

    pub fn wav_name(self) -> &'static str {
        match self {
            SoundId::FootstepGrass => "footstep_grass",
            SoundId::FootstepStone => "footstep_stone",
            SoundId::FootstepSand => "footstep_sand",
            SoundId::FootstepSnow => "footstep_snow",
            SoundId::FootstepWood => "footstep_wood",
            SoundId::FootstepWater => "footstep_water",
            SoundId::Jump => "jump",
            SoundId::Land => "land",
            SoundId::HitWood => "hit_wood",
            SoundId::HitStone => "hit_stone",
            SoundId::HitDirt => "hit_dirt",
            SoundId::HitSoft => "hit_soft",
            SoundId::BlockPlace => "block_place",
            SoundId::BlockBreak => "block_break",
            SoundId::TreeFall => "tree_fall",
            SoundId::ItemPickup => "item_pickup",
            SoundId::CraftSuccess => "craft_success",
            SoundId::SplashEnter => "splash_enter",
            SoundId::SplashExit => "splash_exit",
            SoundId::UiClick => "ui_click",
            SoundId::UiOpen => "ui_open",
            SoundId::Thunder => "thunder",
            SoundId::FireCrackle => "fire_crackle",
            SoundId::BowDraw => "bow_draw",
            SoundId::BowRelease => "bow_release",
            SoundId::ArrowImpact => "arrow_impact",
            SoundId::SheepBleat => "sheep_bleat",
            SoundId::CowMoo => "cow_moo",
            SoundId::WolfGrowl => "wolf_growl",
            SoundId::HitMarker => "hit_marker",
        }
    }

    fn duck_strength(self) -> f32 {
        match self {
            SoundId::TreeFall => 0.45,
            SoundId::BlockBreak | SoundId::SplashEnter => 0.25,
            SoundId::Land => 0.15,
            _ => 0.0,
        }
    }
}

/// 0..1 ayar kaydırıcısını algısal olarak dengeli doğrusal kazanca çevirir (0'da tam sessizlik).
#[inline]
pub fn slider_to_gain(slider: f32) -> f32 {
    if !slider.is_finite() {
        return 0.0;
    }
    let s = slider.clamp(0.0, 1.0);
    if s <= 0.001 {
        0.0
    } else {
        s * s
    }
}

pub struct AudioSystem {
    // `_stream` MUST be declared first so Rust drops/stops the audio thread
    // before `buffers` and `mixer` are dropped (prevents RT-thread deallocation).
    _stream: Option<cpal::Stream>,
    mixer: Arc<Mutex<MixerState>>,
    buffers: [Arc<[f32]>; SoundId::COUNT],
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
}

impl AudioSystem {
    /// Varsayılan ses aygıtını açar; aygıt yoksa veya başsız ortamda sessiz moda geçer.
    pub fn new() -> Self {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return Self::disabled();
        };
        let Ok(config) = device.default_output_config() else {
            return Self::disabled();
        };
        let sample_rate = config.sample_rate().0;
        let channels = config.channels() as usize;
        let mixer = Arc::new(Mutex::new(MixerState::new(sample_rate)));
        let buffers = build_sound_bank(sample_rate);
        let mixer_cb = Arc::clone(&mixer);

        let err_fn = |err| {
            eprintln!("[Mirugeng Audio] akis hatasi: {err}");
        };
        let stream_res = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| {
                    if let Some(mut m) = mixer_cb.try_lock() {
                        m.render_stereo_frames(data, channels);
                    } else {
                        data.fill(0.0);
                    }
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => {
                const RT_TMP_CAP: usize = 16_384;
                let mut tmp = vec![0.0f32; RT_TMP_CAP];
                let ch = channels.max(1);
                let chunk_len = (RT_TMP_CAP / ch).max(1) * ch;
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [i16], _| {
                        if let Some(mut m) = mixer_cb.try_lock() {
                            for chunk in data.chunks_mut(chunk_len) {
                                let buf = &mut tmp[..chunk.len()];
                                m.render_stereo_frames(buf, channels);
                                for (dst, &src) in chunk.iter_mut().zip(buf.iter()) {
                                    let s = if src.is_finite() {
                                        src.clamp(-1.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    *dst = (s * i16::MAX as f32) as i16;
                                }
                            }
                        } else {
                            data.fill(0);
                        }
                    },
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                const RT_TMP_CAP: usize = 16_384;
                let mut tmp = vec![0.0f32; RT_TMP_CAP];
                let ch = channels.max(1);
                let chunk_len = (RT_TMP_CAP / ch).max(1) * ch;
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [u16], _| {
                        if let Some(mut m) = mixer_cb.try_lock() {
                            for chunk in data.chunks_mut(chunk_len) {
                                let buf = &mut tmp[..chunk.len()];
                                m.render_stereo_frames(buf, channels);
                                for (dst, &src) in chunk.iter_mut().zip(buf.iter()) {
                                    let s = if src.is_finite() {
                                        src.clamp(-1.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    *dst = ((s * 0.5 + 0.5) * u16::MAX as f32) as u16;
                                }
                            }
                        } else {
                            data.fill(u16::MAX / 2);
                        }
                    },
                    err_fn,
                    None,
                )
            }
            _ => return Self::disabled(),
        };

        let Ok(stream) = stream_res else {
            return Self::disabled();
        };
        if stream.play().is_err() {
            return Self::disabled();
        }

        Self {
            mixer,
            buffers,
            _stream: Some(stream),
            master_volume: 0.80,
            sfx_volume: 0.85,
            ambience_volume: 0.65,
        }
    }

    /// Testler ve ses aygıtı olmayan ortamlar için sessiz örnek.
    pub fn disabled() -> Self {
        let sr = 44_100;
        Self {
            mixer: Arc::new(Mutex::new(MixerState::new(sr))),
            buffers: build_sound_bank(sr),
            _stream: None,
            master_volume: 0.80,
            sfx_volume: 0.85,
            ambience_volume: 0.65,
        }
    }

    fn jitter_for(id: SoundId) -> (f32, f32) {
        match id {
            SoundId::UiClick | SoundId::UiOpen => (0.02, 0.04),
            SoundId::HitMarker => (0.03, 0.06),
            SoundId::HitWood
            | SoundId::HitStone
            | SoundId::HitDirt
            | SoundId::HitSoft
            | SoundId::BlockBreak
            | SoundId::ArrowImpact => (0.10, 0.14),
            SoundId::SheepBleat | SoundId::CowMoo | SoundId::WolfGrowl => (0.08, 0.12),
            _ => (0.06, 0.14),
        }
    }

    pub fn play(&self, id: SoundId) {
        self.play_scaled(id, 1.0, 0.0);
    }

    pub fn play_scaled(&self, id: SoundId, gain_scale: f32, pan: f32) {
        let buf = Arc::clone(&self.buffers[id as usize]);
        let (pitch_j, gain_j) = Self::jitter_for(id);
        let safe_gain = if gain_scale.is_finite() {
            gain_scale.clamp(0.05, 1.6)
        } else {
            1.0
        };
        let safe_pan = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let mut m = self.mixer.lock();
        m.spawn_voice(
            buf,
            id.bus(),
            safe_gain,
            safe_pan,
            pitch_j,
            gain_j,
            id.duck_strength(),
        );
    }

    /// Mesafeye göre karesel (inverse-square benzeri) sönümlemeyle tekil ses çalar.
    /// `dist_m >= max_dist_m`, `max_dist_m <= 0.0` veya sonlu olmayan girdilerde sessizce atlanır.
    pub fn play_at_distance(&self, id: SoundId, dist_m: f32, max_dist_m: f32, pan: f32) {
        if !dist_m.is_finite() || !max_dist_m.is_finite() || max_dist_m <= 0.0 {
            return;
        }
        let d = dist_m.max(0.0);
        if d >= max_dist_m {
            return;
        }
        let t = (1.0 - d / max_dist_m).clamp(0.0, 1.0);
        let gain = t * t;
        if gain <= 0.001 {
            return;
        }
        let safe_pan = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let buf = Arc::clone(&self.buffers[id as usize]);
        let (pitch_j, gain_j) = Self::jitter_for(id);
        let mut m = self.mixer.lock();
        m.spawn_voice(
            buf,
            id.bus(),
            gain,
            safe_pan,
            pitch_j,
            gain_j,
            id.duck_strength() * gain,
        );
    }

    pub fn set_ambience(
        &self,
        wind_speed: f32,
        rain_intensity: f32,
        altitude_m: f32,
        underwater: bool,
    ) {
        let mut m = self.mixer.lock();
        m.ambience.wind_target = if wind_speed.is_finite() {
            (wind_speed / 12.0).clamp(0.08, 1.0)
        } else {
            0.08
        };
        m.ambience.rain_target = if rain_intensity.is_finite() {
            rain_intensity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        m.ambience.altitude_target = if altitude_m.is_finite() {
            altitude_m.clamp(-1000.0, 20_000.0)
        } else {
            68.0
        };
        m.ambience.underwater_target = if underwater { 1.0 } else { 0.0 };
    }

    pub fn set_cave_depth(&self, depth_m: f32) {
        let mut m = self.mixer.lock();
        m.ambience.cave_target = if depth_m.is_finite() {
            ((depth_m - 4.0) / 14.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_outdoor_factor(&self, factor: f32) {
        let mut m = self.mixer.lock();
        m.ambience.outdoor_target = if factor.is_finite() {
            factor.clamp(0.28, 1.0)
        } else {
            1.0
        };
    }

    pub fn set_glide_wind(&self, factor: f32) {
        let mut m = self.mixer.lock();
        m.ambience.glide_wind_target = if factor.is_finite() {
            factor.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_forest_birds(&self, factor: f32) {
        let mut m = self.mixer.lock();
        m.ambience.forest_bird_target = if factor.is_finite() {
            factor.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn adjust_master(&mut self, delta: f32) {
        self.master_volume = ((self.master_volume + delta) * 20.0).round() / 20.0;
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.mixer.lock().master_slider = self.master_volume;
    }

    pub fn set_volumes(&mut self, master: f32, sfx: f32, ambience: f32) {
        self.master_volume = if master.is_finite() { master.clamp(0.0, 1.0) } else { 0.80 };
        self.sfx_volume = if sfx.is_finite() { sfx.clamp(0.0, 1.0) } else { 0.85 };
        self.ambience_volume = if ambience.is_finite() { ambience.clamp(0.0, 1.0) } else { 0.65 };
        let mut m = self.mixer.lock();
        m.master_slider = self.master_volume;
        m.sfx_slider = self.sfx_volume;
        m.ui_slider = (self.sfx_volume * 0.9).clamp(0.0, 1.0);
        m.ambience_slider = self.ambience_volume;
    }

    pub fn adjust_sfx(&mut self, delta: f32) {
        self.sfx_volume = ((self.sfx_volume + delta) * 20.0).round() / 20.0;
        self.sfx_volume = self.sfx_volume.clamp(0.0, 1.0);
        let mut m = self.mixer.lock();
        m.sfx_slider = self.sfx_volume;
        m.ui_slider = (self.sfx_volume * 0.9).clamp(0.0, 1.0);
    }

    pub fn adjust_ambience(&mut self, delta: f32) {
        self.ambience_volume = ((self.ambience_volume + delta) * 20.0).round() / 20.0;
        self.ambience_volume = self.ambience_volume.clamp(0.0, 1.0);
        self.mixer.lock().ambience_slider = self.ambience_volume;
    }

    pub fn reset_volumes(&mut self) {
        self.master_volume = 0.80;
        self.sfx_volume = 0.85;
        self.ambience_volume = 0.65;
        let mut m = self.mixer.lock();
        m.master_slider = self.master_volume;
        m.sfx_slider = self.sfx_volume;
        m.ambience_slider = self.ambience_volume;
        m.ui_slider = 0.75;
    }
}

