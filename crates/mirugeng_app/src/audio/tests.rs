    use super::*;

    #[test]
    fn test_slider_to_gain_curve_and_mute() {
        assert_eq!(slider_to_gain(0.0), 0.0);
        assert_eq!(slider_to_gain(-0.5), 0.0);
        assert!((slider_to_gain(0.5) - 0.25).abs() < 1e-6);
        assert!((slider_to_gain(1.0) - 1.0).abs() < 1e-6);
        assert!((slider_to_gain(1.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_sound_id_count_and_metadata() {
        assert_eq!(SoundId::COUNT, 30);
        assert_eq!(SoundId::ALL.len(), SoundId::COUNT);
        let mut names = std::collections::HashSet::new();
        for (i, &id) in SoundId::ALL.iter().enumerate() {
            assert_eq!(id as usize, i, "SoundId discriminant mismatch at {}", i);
            let name = id.wav_name();
            assert!(!name.is_empty());
            assert!(names.insert(name), "duplicate wav_name: {}", name);
        }
        assert_eq!(SoundId::HitMarker.bus(), AudioBus::Sfx);
        assert_eq!(SoundId::BowDraw.wav_name(), "bow_draw");
        assert_eq!(SoundId::HitMarker.wav_name(), "hit_marker");
    }

    #[test]
    fn test_procedural_buffers_are_finite_and_bounded() {
        let bank = build_sound_bank(44_100);
        assert_eq!(bank.len(), 30);
        for (i, buf) in bank.iter().enumerate() {
            assert!(!buf.is_empty(), "SoundId {} buffer is empty", i);
            let mut peak = 0.0f32;
            let mut sum = 0.0f32;
            for &s in buf.iter() {
                assert!(s.is_finite(), "SoundId {} produced non-finite sample", i);
                assert!(s.abs() <= 1.05, "SoundId {} peak out of bounds: {}", i, s);
                peak = peak.max(s.abs());
                sum += s;
            }
            assert!(peak > 0.05, "SoundId {} buffer is unexpectedly silent (peak={})", i, peak);
            let dc = (sum / buf.len() as f32).abs();
            if i >= 23 {
                assert!(dc < 0.02, "New SoundId {} has high DC offset: {}", i, dc);
            }
        }
    }

    #[test]
    fn test_play_at_distance_headless_and_guards() {
        let audio = AudioSystem::disabled();
        // Out of range, zero/negative max_dist, and non-finite inputs should be skipped cleanly.
        audio.play_at_distance(SoundId::WolfGrowl, 32.0, 32.0, 0.0);
        audio.play_at_distance(SoundId::CowMoo, 45.0, 32.0, 0.5);
        audio.play_at_distance(SoundId::SheepBleat, 5.0, 0.0, 0.0);
        audio.play_at_distance(SoundId::BowRelease, 5.0, -10.0, 0.0);
        audio.play_at_distance(SoundId::ArrowImpact, f32::NAN, 24.0, 0.0);
        audio.play_at_distance(SoundId::BowDraw, 4.0, f32::INFINITY, f32::NAN);
        assert_eq!(audio.mixer.lock().voices.len(), 0);

        // In-range sounds spawn voices without panicking in headless mode.
        audio.play_at_distance(SoundId::WolfGrowl, 0.0, 32.0, f32::NAN);
        audio.play_at_distance(SoundId::HitMarker, 16.0, 32.0, -0.5);
        assert_eq!(audio.mixer.lock().voices.len(), 2);

        let mut out = vec![0.0f32; 256 * 2];
        audio.mixer.lock().render_stereo_frames(&mut out, 2);
        for &s in &out {
            assert!(s.is_finite() && s.abs() <= 1.0);
        }
    }

    #[test]
    fn test_mixer_polyphony_limiter_and_ambience_ducking() {
        let mut mixer = MixerState::new(44_100);
        let loud = Arc::from(vec![1.0f32; 4096]);
        for _ in 0..(MAX_VOICES + 10) {
            mixer.spawn_voice(Arc::clone(&loud), AudioBus::Sfx, 1.5, 0.0, 0.0, 0.0, 0.5);
        }
        assert_eq!(mixer.voices.len(), MAX_VOICES);

        let mut out = vec![0.0f32; 512 * 2];
        mixer.render_stereo_frames(&mut out, 2);
        for &s in &out {
            assert!(s.is_finite());
            assert!(s.abs() <= 1.0, "Master limiter exceeded 1.0: {}", s);
        }
        assert!(mixer.duck_env > 0.05, "Ambience ducking envelope did not engage");
    }

    #[test]
    fn test_glide_wind_produces_louder_finite_stereo() {
        let audio_off = AudioSystem::disabled();
        audio_off.set_glide_wind(0.0);
        let mut out_off = vec![0.0f32; 4096 * 2];
        audio_off.mixer.lock().render_stereo_frames(&mut out_off, 2);

        let audio_on = AudioSystem::disabled();
        audio_on.set_glide_wind(1.0);
        let mut out_on = vec![0.0f32; 4096 * 2];
        audio_on.mixer.lock().render_stereo_frames(&mut out_on, 2);

        let rms_off: f32 = (out_off.iter().map(|s| s * s).sum::<f32>() / out_off.len() as f32).sqrt();
        let rms_on: f32 = (out_on.iter().map(|s| s * s).sum::<f32>() / out_on.len() as f32).sqrt();
        assert!(out_on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(rms_on > rms_off, "Expected glide wind RMS ({rms_on}) > zero glide wind RMS ({rms_off})");
    }

    #[test]
    fn test_forest_birds_factor_clamps_and_stays_finite() {
        let audio = AudioSystem::disabled();
        audio.set_forest_birds(f32::NAN);
        assert_eq!(audio.mixer.lock().ambience.forest_bird_target, 0.0);
        audio.set_forest_birds(f32::INFINITY);
        assert_eq!(audio.mixer.lock().ambience.forest_bird_target, 0.0);
        audio.set_forest_birds(-0.5);
        assert_eq!(audio.mixer.lock().ambience.forest_bird_target, 0.0);
        audio.set_forest_birds(2.5);
        assert_eq!(audio.mixer.lock().ambience.forest_bird_target, 1.0);

        let mut out = vec![0.0f32; 8192 * 2];
        audio.mixer.lock().render_stereo_frames(&mut out, 2);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
