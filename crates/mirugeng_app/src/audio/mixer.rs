use std::f32::consts::TAU;
use std::sync::Arc;

use super::{slider_to_gain, AudioBus, MASTER_HEADROOM, MAX_VOICES};

pub(super) struct ActiveVoice {
    samples: Arc<[f32]>,
    pos: f64,
    rate: f64,
    gain_l: f32,
    gain_r: f32,
    bus: AudioBus,
    age: u64,
    lp_state: f32,
    lp_alpha: f32,
}

pub(super) struct AmbienceState {
    pub(super) wind_target: f32,
    pub(super) rain_target: f32,
    pub(super) underwater_target: f32,
    pub(super) altitude_target: f32,
    pub(super) cave_target: f32,
    pub(super) outdoor_target: f32,
    pub(super) glide_wind_target: f32,
    pub(super) forest_bird_target: f32,
    wind_cur: f32,
    rain_cur: f32,
    underwater_cur: f32,
    cave_cur: f32,
    outdoor_cur: f32,
    glide_wind_cur: f32,
    forest_bird_cur: f32,
    bird_env: f32,
    bird_phase: f32,
    bird_freq: f32,
    bird_pan: f32,
    glide_lp: f32,
    rng: u64,
    wind_lp1: f32,
    wind_lp2: f32,
    wind_lfo1: f32,
    wind_lfo2: f32,
    rain_lp: f32,
    rain_hp: f32,
    uw_lp: f32,
    uw_phase: f32,
    uw_phase2: f32,
    uw_bubble_env: f32,
    uw_bubble_phase: f32,
    uw_bubble_freq: f32,
    cave_phase1: f32,
    cave_phase2: f32,
    cave_drip_env: f32,
    cave_drip_phase: f32,
    cave_drip_freq: f32,
    cave_drip_pan: f32,
    drop_env: f32,
    drop_phase: f32,
    drop_freq: f32,
}

impl AmbienceState {
    fn new() -> Self {
        Self {
            wind_target: 0.15,
            rain_target: 0.0,
            underwater_target: 0.0,
            altitude_target: 68.0,
            cave_target: 0.0,
            outdoor_target: 1.0,
            glide_wind_target: 0.0,
            forest_bird_target: 0.0,
            wind_cur: 0.0,
            rain_cur: 0.0,
            underwater_cur: 0.0,
            cave_cur: 0.0,
            outdoor_cur: 1.0,
            glide_wind_cur: 0.0,
            forest_bird_cur: 0.0,
            bird_env: 0.0,
            bird_phase: 0.0,
            bird_freq: 2800.0,
            bird_pan: 0.0,
            glide_lp: 0.0,
            rng: 0x5EED_A0D1_0F01_1234,
            wind_lp1: 0.0,
            wind_lp2: 0.0,
            wind_lfo1: 0.0,
            wind_lfo2: 1.1,
            rain_lp: 0.0,
            rain_hp: 0.0,
            uw_lp: 0.0,
            uw_phase: 0.0,
            uw_phase2: 0.7,
            uw_bubble_env: 0.0,
            uw_bubble_phase: 0.0,
            uw_bubble_freq: 180.0,
            cave_phase1: 0.0,
            cave_phase2: 0.5,
            cave_drip_env: 0.0,
            cave_drip_phase: 0.0,
            cave_drip_freq: 1200.0,
            cave_drip_pan: 0.5,
            drop_env: 0.0,
            drop_phase: 0.0,
            drop_freq: 900.0,
        }
    }

    #[inline]
    fn next_white(&mut self) -> f32 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let u = ((self.rng >> 40) as f32) / ((1u32 << 24) as f32);
        u * 2.0 - 1.0
    }

    fn next_stereo(&mut self, inv_sr: f32) -> (f32, f32) {
        let smooth = (inv_sr * 3.5).min(0.05);
        self.wind_cur += (self.wind_target - self.wind_cur) * smooth;
        self.rain_cur += (self.rain_target - self.rain_cur) * smooth;
        self.underwater_cur += (self.underwater_target - self.underwater_cur) * (smooth * 2.5);
        self.cave_cur += (self.cave_target - self.cave_cur) * smooth;
        self.outdoor_cur += (self.outdoor_target - self.outdoor_cur) * smooth;
        let glide_smooth = (inv_sr * 6.0).min(0.08);
        self.glide_wind_cur += (self.glide_wind_target - self.glide_wind_cur) * glide_smooth;
        self.forest_bird_cur += (self.forest_bird_target - self.forest_bird_cur) * smooth;
        let cave_atten = 1.0 - self.cave_cur * 0.85;
        let outdoor_atten = self.outdoor_cur.clamp(0.28, 1.0);

        let w1 = self.next_white();
        let w2 = self.next_white();

        // Rüzgar: 2-kutuplu alçak geçiren filtre + birbirine tam bölünmeyen 0.11 Hz & 0.27 Hz LFO ile doğal esinti
        self.wind_lfo1 = (self.wind_lfo1 + 0.11 * inv_sr * TAU) % TAU;
        self.wind_lfo2 = (self.wind_lfo2 + 0.27 * inv_sr * TAU) % TAU;
        let swell_l = 0.5 + 0.32 * self.wind_lfo1.sin() + 0.18 * self.wind_lfo2.sin();
        let swell_r = 0.5 + 0.32 * (self.wind_lfo1 + 0.55).sin() + 0.18 * (self.wind_lfo2 - 0.42).sin();
        let swell_avg = 0.5 * (swell_l + swell_r);
        let alt_boost = ((self.altitude_target - 85.0) / 140.0).clamp(0.0, 1.0);
        let wind_cut = (120.0 + self.wind_cur * (260.0 + 180.0 * swell_avg) + alt_boost * 240.0)
            * inv_sr
            * TAU;
        let wc = wind_cut.clamp(0.005, 0.35);
        self.wind_lp1 += (w1 - self.wind_lp1) * wc;
        self.wind_lp2 += (self.wind_lp1 - self.wind_lp2) * (wc * 0.75);
        let base_wind_gain = (0.035 + self.wind_cur * 0.16 + alt_boost * 0.08)
            * (1.0 - self.underwater_cur * 0.85)
            * cave_atten
            * outdoor_atten;
        let wind_l = self.wind_lp2 * base_wind_gain * (0.72 + 0.56 * swell_l);
        let wind_r = (self.wind_lp2 * 0.82 + self.wind_lp1 * 0.18)
            * base_wind_gain
            * (0.72 + 0.56 * swell_r);

        // Yağmur: yüksek bantlı damla hışırtısı + seyrek damla tınısı
        let rain_raw = w2 - self.rain_hp;
        self.rain_hp += rain_raw * (1400.0 * inv_sr * TAU).clamp(0.02, 0.45);
        self.rain_lp += (rain_raw - self.rain_lp) * (5200.0 * inv_sr * TAU).clamp(0.05, 0.75);
        if self.rain_cur > 0.05 && self.drop_env < 0.001 {
            let roll = self.next_white() * 0.5 + 0.5;
            if roll < self.rain_cur * 14.0 * inv_sr {
                self.drop_env = 0.06 * self.rain_cur;
                self.drop_freq = 750.0 + (self.next_white() * 0.5 + 0.5) * 900.0;
                self.drop_phase = 0.0;
            }
        }
        let mut drop_s = 0.0;
        if self.drop_env > 0.0005 {
            self.drop_phase += self.drop_freq * inv_sr * TAU;
            drop_s = self.drop_phase.sin() * self.drop_env;
            self.drop_env *= 1.0 - (48.0 * inv_sr).min(0.2);
        }
        let rain_gain = self.rain_cur
            * 0.22
            * (1.0 - self.underwater_cur * 0.88)
            * cave_atten
            * outdoor_atten;
        let drop_out = drop_s * outdoor_atten;
        let rain_l = (self.rain_lp * rain_gain) + drop_out;
        let rain_r = (self.rain_lp * rain_gain * 0.92) + drop_out * 0.8;

        // Su altı: modüle olan iki yakın alt-frekans + seyrek düşük frekanslı akıntı kabarcığı
        let uw_s = if self.underwater_cur > 0.005 {
            self.uw_lp += (w1 - self.uw_lp) * (160.0 * inv_sr * TAU).clamp(0.004, 0.12);
            let f1 = 54.0 + self.wind_lfo1.sin() * 3.5;
            let f2 = 61.5 + self.wind_lfo2.cos() * 2.5;
            self.uw_phase = (self.uw_phase + f1 * inv_sr * TAU) % TAU;
            self.uw_phase2 = (self.uw_phase2 + f2 * inv_sr * TAU) % TAU;
            if self.uw_bubble_env < 0.001 {
                let roll = self.next_white() * 0.5 + 0.5;
                if roll < 1.8 * inv_sr {
                    self.uw_bubble_env = 0.045;
                    self.uw_bubble_freq = 135.0 + (self.next_white() * 0.5 + 0.5) * 140.0;
                    self.uw_bubble_phase = 0.0;
                }
            }
            let mut uw_bub = 0.0;
            if self.uw_bubble_env > 0.0004 {
                self.uw_bubble_freq += 180.0 * inv_sr;
                self.uw_bubble_phase = (self.uw_bubble_phase + self.uw_bubble_freq * inv_sr * TAU) % TAU;
                uw_bub = self.uw_bubble_phase.sin() * self.uw_bubble_env;
                self.uw_bubble_env *= 1.0 - (18.0 * inv_sr).min(0.15);
            }
            let hum = (self.uw_phase.sin() * 0.016 + self.uw_phase2.sin() * 0.014)
                + self.uw_lp * 0.22
                + uw_bub;
            hum * self.underwater_cur
        } else {
            0.0
        };

        // Mağara ambiyansı: derin yankılı uğultu + seyrek stereo damla sesi
        let (cave_l, cave_r) = if self.cave_cur > 0.005 && self.underwater_cur < 0.8 {
            let f1 = 42.0 + self.wind_lfo1.sin() * 2.0;
            let f2 = 63.0 + self.wind_lfo2.cos() * 2.5;
            self.cave_phase1 = (self.cave_phase1 + f1 * inv_sr * TAU) % TAU;
            self.cave_phase2 = (self.cave_phase2 + f2 * inv_sr * TAU) % TAU;
            let rumble = (self.cave_phase1.sin() * 0.6 + self.cave_phase2.sin() * 0.4)
                * 0.018
                * self.cave_cur;
            if self.cave_drip_env < 0.0005 {
                let roll = self.next_white() * 0.5 + 0.5;
                if roll < 0.55 * self.cave_cur * inv_sr {
                    self.cave_drip_env = 0.042 * self.cave_cur;
                    self.cave_drip_freq = 950.0 + (self.next_white() * 0.5 + 0.5) * 900.0;
                    self.cave_drip_phase = 0.0;
                    self.cave_drip_pan = (self.next_white() * 0.5 + 0.5).clamp(0.15, 0.85);
                }
            }
            let mut drip = 0.0;
            if self.cave_drip_env > 0.0004 {
                self.cave_drip_freq += 420.0 * inv_sr;
                self.cave_drip_phase = (self.cave_drip_phase + self.cave_drip_freq * inv_sr * TAU) % TAU;
                drip = self.cave_drip_phase.sin() * self.cave_drip_env;
                self.cave_drip_env *= 1.0 - (14.0 * inv_sr).min(0.15);
            }
            let pan_l = (1.0 - self.cave_drip_pan) * 0.85 + 0.15;
            let pan_r = self.cave_drip_pan * 0.85 + 0.15;
            (rumble + drip * pan_l, rumble + drip * pan_r)
        } else {
            (0.0, 0.0)
        };

        // Süzülme rüzgarı: hıza göre kesim frekansı 450..1400 Hz arasında ölçeklenen hava akışı
        let (glide_l, glide_r) = if self.glide_wind_cur > 0.005 {
            let cut_hz = 450.0 + self.glide_wind_cur * 950.0;
            let gc = (cut_hz * inv_sr * TAU).clamp(0.02, 0.45);
            self.glide_lp += (w2 - self.glide_lp) * gc;
            let g_gain = 0.24 * self.glide_wind_cur * (1.0 - self.underwater_cur * 0.9);
            (
                self.glide_lp * g_gain * (0.80 + 0.28 * swell_l),
                self.glide_lp * g_gain * (0.80 + 0.28 * swell_r),
            )
        } else {
            (0.0, 0.0)
        };

        // Orman/çayır kuş cıvıltısı: gündüz, açık havada, yağmur ve su dışında seyrek stereo cıvıltı
        let bird_atten = cave_atten
            * outdoor_atten
            * (1.0 - self.underwater_cur).max(0.0)
            * (1.0 - self.rain_cur * 0.85).max(0.0);
        if self.forest_bird_cur > 0.05 && bird_atten > 0.05 && self.bird_env < 0.0005 {
            let roll = self.next_white() * 0.5 + 0.5;
            if roll < 0.28 * self.forest_bird_cur * inv_sr {
                let u = self.next_white() * 0.5 + 0.5;
                self.bird_env = 0.032 * self.forest_bird_cur;
                self.bird_freq = 2400.0 + u * 1400.0;
                self.bird_phase = 0.0;
                self.bird_pan = self.next_white() * 0.65;
            }
        }
        let (bird_l, bird_r) = if self.bird_env > 0.0003 {
            let f = self.bird_freq * (1.0 + 0.14 * (self.bird_env * 28.0).sin());
            self.bird_phase = (self.bird_phase + f * inv_sr * TAU) % TAU;
            let chirp = self.bird_phase.sin() * self.bird_env * bird_atten;
            self.bird_env *= 1.0 - (14.0 * inv_sr).min(0.15);
            let pan_l = (0.5 - self.bird_pan * 0.5).clamp(0.0, 1.0);
            let pan_r = (0.5 + self.bird_pan * 0.5).clamp(0.0, 1.0);
            (chirp * pan_l, chirp * pan_r)
        } else {
            (0.0, 0.0)
        };

        (
            wind_l + rain_l + uw_s + cave_l + glide_l + bird_l,
            wind_r + rain_r + uw_s + cave_r + glide_r + bird_r,
        )
    }
}

pub(super) struct MixerState {
    sample_rate: u32,
    pub(super) master_slider: f32,
    pub(super) sfx_slider: f32,
    pub(super) ambience_slider: f32,
    pub(super) ui_slider: f32,
    pub(super) voices: Vec<ActiveVoice>,
    voice_counter: u64,
    rng: u64,
    pub(super) ambience: AmbienceState,
    duck_target: f32,
    pub(super) duck_env: f32,
}

impl MixerState {
    pub(super) fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000),
            master_slider: 0.80,
            sfx_slider: 0.85,
            ambience_slider: 0.65,
            ui_slider: 0.75,
            voices: Vec::with_capacity(MAX_VOICES),
            voice_counter: 0,
            rng: 0xC0FF_EE12_3456_789A,
            ambience: AmbienceState::new(),
            duck_target: 0.0,
            duck_env: 0.0,
        }
    }

    #[inline]
    fn next_rand01(&mut self) -> f32 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub(super) fn spawn_voice(
        &mut self,
        samples: Arc<[f32]>,
        bus: AudioBus,
        base_gain: f32,
        pan: f32,
        pitch_jitter: f32,
        gain_jitter: f32,
        duck_strength: f32,
    ) {
        if samples.is_empty() {
            return;
        }
        let r_p = self.next_rand01() * 2.0 - 1.0;
        let r_g = self.next_rand01() * 2.0 - 1.0;
        let pj = if pitch_jitter.is_finite() { pitch_jitter } else { 0.0 };
        let gj = if gain_jitter.is_finite() { gain_jitter } else { 0.0 };
        let bg = if base_gain.is_finite() { base_gain } else { 0.0 };
        let rate = (1.0 + r_p * pj).clamp(0.5, 2.0) as f64;
        let gain = (bg * (1.0 + r_g * gj)).clamp(0.0, 2.0);
        let p = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
        let gain_l = gain * ((1.0 - p) * 0.5).sqrt();
        let gain_r = gain * ((1.0 + p) * 0.5).sqrt();

        let lp_alpha = if matches!(bus, AudioBus::Ui) {
            1.0
        } else {
            0.45 + self.next_rand01() * 0.55
        };

        self.voice_counter = self.voice_counter.wrapping_add(1);
        let voice = ActiveVoice {
            samples,
            pos: 0.0,
            rate,
            gain_l,
            gain_r,
            bus,
            age: self.voice_counter,
            lp_state: 0.0,
            lp_alpha,
        };
        if self.voices.len() < MAX_VOICES {
            self.voices.push(voice);
        } else if let Some((oldest_i, _)) = self
            .voices
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| v.age)
        {
            self.voices[oldest_i] = voice;
        }
        if duck_strength.is_finite() && duck_strength > self.duck_target {
            self.duck_target = duck_strength.clamp(0.0, 0.75);
        }
    }

    pub(super) fn render_stereo_frames(&mut self, out: &mut [f32], channels: usize) {
        let ch = channels.max(1);
        let frames = out.len() / ch;
        let inv_sr = 1.0 / (self.sample_rate as f32);
        let master = slider_to_gain(self.master_slider);
        let sfx_g = slider_to_gain(self.sfx_slider);
        let amb_g = slider_to_gain(self.ambience_slider);
        let ui_g = slider_to_gain(self.ui_slider);

        let attack_coeff = (inv_sr / 0.015).min(0.25);
        let release_coeff = (inv_sr / 0.400).min(0.05);

        for f in 0..frames {
            if self.duck_target > self.duck_env {
                self.duck_env += (self.duck_target - self.duck_env) * attack_coeff;
            } else {
                self.duck_env += (self.duck_target - self.duck_env) * release_coeff;
            }
            self.duck_target *= 1.0 - (inv_sr * 12.0).min(0.05);

            let (amb_l, amb_r) = self.ambience.next_stereo(inv_sr);
            let duck_mult = (1.0 - self.duck_env).clamp(0.25, 1.0);
            let mut sum_l = amb_l * amb_g * duck_mult;
            let mut sum_r = amb_r * amb_g * duck_mult;

            let mut vi = 0;
            while vi < self.voices.len() {
                let v = &mut self.voices[vi];
                let idx = v.pos as usize;
                if idx >= v.samples.len() {
                    self.voices.swap_remove(vi);
                    continue;
                }
                let frac = (v.pos - idx as f64) as f32;
                let s0 = v.samples[idx];
                let s1 = v.samples.get(idx + 1).copied().unwrap_or(0.0);
                let sample = s0 + (s1 - s0) * frac;
                v.lp_state += (sample - v.lp_state) * v.lp_alpha;
                let filtered = v.lp_state;
                let bus_g = match v.bus {
                    AudioBus::Sfx => sfx_g,
                    AudioBus::Ui => ui_g,
                };
                sum_l += filtered * v.gain_l * bus_g;
                sum_r += filtered * v.gain_r * bus_g;
                v.pos += v.rate;
                vi += 1;
            }

            let raw_l = (sum_l * master * MASTER_HEADROOM).tanh();
            let raw_r = (sum_r * master * MASTER_HEADROOM).tanh();
            let out_l = if raw_l.is_finite() { raw_l } else { 0.0 };
            let out_r = if raw_r.is_finite() { raw_r } else { 0.0 };
            let base = f * ch;
            if ch == 1 {
                out[base] = 0.5 * (out_l + out_r);
            } else {
                out[base] = out_l;
                out[base + 1] = out_r;
                for c in 2..ch {
                    out[base + c] = 0.0;
                }
            }
        }
    }
}

