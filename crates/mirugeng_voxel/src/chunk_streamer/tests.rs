use super::queue::is_parent_covered;
use super::*;

    #[test]
    fn test_covered_parents_incremental_and_eviction() {
        let mut streamer = InfiniteChunkStreamer::new(421337, std::iter::empty());
        // Başlangıçta üst ve alt boş
        let t0 = streamer.update(Vec3::new(120.0, 70.0, -80.0), Vec3::NEG_Z, None, 32);
        assert!(t0.pending_count > 0);
        let mut drained = 0usize;
        for _ in 0..120 {
            let t = streamer.update(Vec3::new(120.0, 70.0, -80.0), Vec3::NEG_Z, None, 32);
            for r in &t.added {
                if r.key.0 == 0 && r.mesh.is_empty() {
                    assert!(
                        r.padded_lod0.is_none(),
                        "Bos LOD 0 chunk padded_lod0 tahsis etmemeli"
                    );
                }
            }
            drained += t.added.len();
            if drained > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(drained > 0);
    }

    #[test]
    fn test_surface_culls_deep_underground_but_loads_in_cave() {
        let seed = 123456789u64;
        let wx = 120.0f32;
        let wz = -80.0f32;
        let ground_y = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);

        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        // Oyuncu yüzeyde yürürken derin mağara chunk'ları kuyruğa alınmamalı
        let _ = streamer.update(Vec3::new(wx, ground_y + 2.0, wz), Vec3::NEG_Z, None, 0);
        let span0 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[0];
        let cx0 = (wx / span0).floor() as i32;
        let cz0 = (wz / span0).floor() as i32;
        let deep_cy0 = ((ground_y - 24.0) / span0).floor() as i32;
        assert!(
            !streamer.pending.contains(&(0, cx0, deep_cy0, cz0)),
            "Yüzeydeyken derin yeraltı LOD 0 chunk kuyruğa alınmamalı"
        );

        // Oyuncu yeraltına indiğinde derin mağara chunk'ları açılmalı
        let _ = streamer.update(Vec3::new(wx, ground_y - 12.0, wz), Vec3::NEG_Z, None, 0);
        assert!(
            streamer.pending.contains(&(0, cx0, deep_cy0, cz0))
                || streamer.loaded.contains(&(0, cx0, deep_cy0, cz0)),
            "Yeraltına inildiğinde derin LOD 0 mağara chunk'ı kuyruğa alınmalı"
        );
    }

    #[test]
    fn test_horizon_lods_prioritized_before_far_lod0() {
        let j_near_lod0 = StreamJob {
            key: (0, 0, 0, 0),
            tier: 0,
            behind: 0,
            underground: 0,
            ridge_occluded: None,
            dist_sq: 100.0,
        };
        let j_lod1_cone = StreamJob {
            key: (1, 1, 0, 1),
            tier: 1,
            behind: 0,
            underground: 0,
            ridge_occluded: None,
            dist_sq: 900.0,
        };
        let j_lod4_cone = StreamJob {
            key: (4, 1, 0, 1),
            tier: 4,
            behind: 0,
            underground: 0,
            ridge_occluded: None,
            dist_sq: 50_000.0,
        };
        let j_far_lod0 = StreamJob {
            key: (0, 5, 0, 5),
            tier: 10,
            behind: 0,
            underground: 0,
            ridge_occluded: None,
            dist_sq: 1600.0,
        };
        let j_side = StreamJob {
            key: (2, -1, 0, 1),
            tier: 14,
            behind: 0,
            underground: 0,
            ridge_occluded: None,
            dist_sq: 400.0,
        };
        let j_underground = StreamJob {
            key: (1, 0, -2, 0),
            tier: 41,
            behind: 0,
            underground: 1,
            ridge_occluded: None,
            dist_sq: 50.0,
        };
        let mut heap = BinaryHeap::from(vec![
            j_underground,
            j_side,
            j_far_lod0,
            j_lod4_cone,
            j_lod1_cone,
            j_near_lod0,
        ]);
        assert_eq!(heap.pop().unwrap().key, (0, 0, 0, 0));
        assert_eq!(heap.pop().unwrap().key, (1, 1, 0, 1));
        assert_eq!(heap.pop().unwrap().key, (4, 1, 0, 1));
        assert_eq!(heap.pop().unwrap().key, (0, 5, 0, 5));
        assert_eq!(heap.pop().unwrap().key, (2, -1, 0, 1));
        assert_eq!(heap.pop().unwrap().key, (1, 0, -2, 0));
    }

    #[test]
    fn test_lod0_to_3_respects_island_bounds_and_max_lod() {
        let seed = 421337u64;
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        let ground_y = sample_landscape_height_m(40.0, 80.0, seed).max(LANDSCAPE_WATER_Y_M);
        let pos = Vec3::new(40.0, ground_y + 2.0, 80.0);
        let _ = streamer.update(pos, Vec3::NEG_Z, None, 0);

        assert!(
            streamer.pending.iter().all(|&(lod, _, _, _)| (lod as usize) < LOD_COUNT),
            "Yalnizca 4 kademe (LOD 0..3) kuyruga alinmali"
        );
        for lod in 0..LOD_COUNT {
            assert!(
                streamer.pending.iter().any(|&(l, _, _, _)| l as usize == lod),
                "1 km Ada uzerinde LOD {lod} kuyruga alinmis olmali"
            );
        }
    }

    #[test]
    fn test_ridge_occluded_chunk_is_demoted_below_visible_cone() {
        let seed = 421337u64;
        // Find a natural ridge where mid-point terrain is significantly higher than player + target chunk top
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[2]; // 64m
        let mut found = None;
        'outer: for pz_i in (-280..=280).step_by(35) {
            for px_i in (-280..=280).step_by(35) {
                let px = px_i as f32;
                let pz = pz_i as f32;
                let py = sample_landscape_height_m(px, pz, seed) + 2.0;
                for &dist in &[300.0f32, 600.0, 900.0] {
                    let cx = (px / span).floor() as i32;
                    let cz = ((pz + dist) / span).floor() as i32;
                    let wx = (cx as f32 + 0.5) * span;
                    let wz = (cz as f32 + 0.5) * span;
                    let wy = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
                    let cy = (wy / span).floor() as i32;
                    let chunk_top_y = ((cy as f32 + 1.0) * span + 8.0).min(wy + 32.0);
                    if is_ridge_occluded(Vec3::new(px, py, pz), wx, chunk_top_y, wz, seed) {
                        found = Some((Vec3::new(px, py, pz), cx, cy, cz));
                        break 'outer;
                    }
                }
            }
        }
        let (player_pos, cx, cy, cz) = found.expect("En az bir sirt-gizli konum bulunmali");
        let empty_covered = HashSet::new();
        let lod0_bounds = [0.0; 6];
        let occluded_job = make_stream_job(
            seed,
            (2, cx, cy, cz),
            0,
            false,
            player_pos,
            Vec3::Z,
            &[],
            lod0_bounds,
            &empty_covered,
            None,
        );
        // Same distance, but raised high above the ridge (sky-visible)
        let visible_job = make_stream_job(
            seed,
            (2, cx, cy + 12, cz),
            0,
            false,
            player_pos,
            Vec3::Z,
            &[],
            lod0_bounds,
            &empty_covered,
            None,
        );
        assert!(
            occluded_job.tier >= 40 && occluded_job.tier < 50,
            "Sirt arkasindaki chunk tier 40..49 olmali, gelen: {}",
            occluded_job.tier
        );
        assert!(
            visible_job.tier < 20,
            "Gorunur konideki chunk tier < 20 olmali, gelen: {}",
            visible_job.tier
        );
        assert!(visible_job > occluded_job, "Gorunur chunk daha yuksek oncelikli olmali");
    }

    #[test]
    fn test_stream_tick_splits_visible_and_unseen_counts() {
        let seed = 421337u64;
        let pos = Vec3::new(0.0, 120.0, 0.0);
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        let tick = streamer.update(pos, Vec3::Z, None, 0);
        assert!(tick.visible_pending_count > 0, "Görülen ön konide bekleyen chunk olmalı");
        assert!(tick.unseen_pending_count > 0, "Görülmeyen yan/arka alanda bekleyen chunk olmalı");
        assert_eq!(
            tick.visible_loaded_count + tick.unseen_loaded_count,
            tick.loaded_count
        );
        assert_eq!(
            tick.visible_pending_count + tick.unseen_pending_count,
            tick.pending_count
        );
    }

    #[test]
    fn test_high_altitude_skips_lod0_and_shifts_mid_lods_forward() {
        let seed = 421337u64;
        let wx = 0.0f32;
        let wz = 0.0f32;
        let ground_y = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
        let pos = Vec3::new(wx, ground_y + 175.0, wz);
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        streamer.set_forward_shift_ratio(0.35);
        let _tick = streamer.update(pos, Vec3::Z, None, 0);

        assert_eq!(streamer.last_min_lod, 2, "175 m AGL ucusunda LOD 0 ve LOD 1 atlanmali");
        assert!(
            streamer.pending.iter().all(|&(lod, _, _, _)| lod >= 2),
            "Yuksek irtifada pending icinde lod < 2 olmamali"
        );
        assert!(
            streamer.pending.iter().any(|&(lod, _, _, _)| lod == 2),
            "LOD 2 chunk'lari yuklenmis/kuyrukta olmali"
        );

        for lod in 2..LOD_COUNT {
            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
            let base_cz = (wz / span).floor() as i32;
            assert!(
                streamer.last_centers[lod].2 > base_cz,
                "LOD {lod} merkezi (+Z bakis yonune) ileri kaymis olmali: center_cz={}, base_cz={base_cz}",
                streamer.last_centers[lod].2
            );
        }
    }

    #[test]
    fn test_near_lod0_is_not_hidden_by_lod3_parent() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let seed = 421337u64;
        let ground_y = sample_landscape_height_m(0.0, 0.0, seed).max(LANDSCAPE_WATER_Y_M);
        let pos = Vec3::new(0.0, ground_y + 2.0, 0.0);
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        for _ in 0..8 {
            let _ = streamer.update(pos, Vec3::Z, None, 0);
            let to_load: Vec<ChunkKey> = streamer.pending.iter().copied().collect();
            if to_load.is_empty() {
                break;
            }
            for k in to_load {
                streamer.pending.remove(&k);
                streamer.loaded.insert(k);
            }
        }
        assert!(
            streamer.loaded.iter().any(|k| k.0 == 0),
            "LOD 0 chunk'lari yuklenmis olmali"
        );
        streamer.hidden_dirty = true;
        let mut hidden = streamer.cached_hidden.clone();
        for _ in 0..4 {
            let tick = streamer.update(pos, Vec3::Z, None, 0);
            if let Some(h) = tick.covered_parents {
                hidden = h;
                break;
            }
        }

        // Yeni optimizasyon: daha ince aktif LOD kutusunun tamamen icinde kalan ara LOD
        // ebeveynleri (LOD 3->2->1->0 zinciri) artik kuyruga alinmaz / yuklenmez.
        let covered_by_finer = |k: ChunkKey| -> bool {
            let (lod, cx, cy, cz) = k;
            if lod == 0 {
                return false;
            }
            for f in (streamer.last_min_lod as usize)..(lod as usize) {
                let d = lod as i32 - f as i32;
                let scale = 1i32 << d;
                let (fx0, fx1) = lod_aligned_xz_range_r(
                    f,
                    streamer.last_centers[f].0,
                    streamer.lod_radii[f],
                );
                let (fz0, fz1) = lod_aligned_xz_range_r(
                    f,
                    streamer.last_centers[f].2,
                    streamer.lod_radii[f],
                );
                let (fy0, fy1) = lod_cy_range(f, streamer.last_centers[f].1);
                if cx * scale >= fx0
                    && cx * scale + scale - 1 <= fx1
                    && cy * scale >= fy0
                    && cy * scale + scale - 1 <= fy1
                    && cz * scale >= fz0
                    && cz * scale + scale - 1 <= fz1
                {
                    return true;
                }
            }
            false
        };
        // Ince LOD henuz yuklenmeden kaba ebeveynler bos gokyuzu deligi acmamak icin kuyruga/yuke alinabilir;
        // gizleme yalnizca `true_covered_parents` ile tum cocuklar hazir olduktan sonra yapilir.
        assert!(
            streamer
                .loaded
                .iter()
                .chain(streamer.pending.iter())
                .any(|&k| covered_by_finer(k)),
            "Ince LOD hazir olmadan kaba yedek ebeveynler zemin boslugunu kapatmak icin kuyrukta bulunmali"
        );
        assert!(
            streamer
                .loaded
                .iter()
                .filter(|k| k.0 == 0)
                .all(|k| !hidden.contains(k)),
            "Yakin LOD 0 chunk'lari ust LOD 3/7 parent tarafindan gizlenmemeli"
        );
    }

    #[test]
    fn test_set_render_chunks_caps_max_active_lod() {
        let seed = 421337u64;
        let ground_y = sample_landscape_height_m(0.0, 0.0, seed).max(LANDSCAPE_WATER_Y_M);
        let pos = Vec3::new(0.0, ground_y + 2.0, 0.0);
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        streamer.set_render_chunks(8);
        let _ = streamer.update(pos, Vec3::Z, None, 0);

        assert_eq!(streamer.max_active_lod, 4, "8 chunk (128m) ayarinda tavan LOD 4 olmali");
        assert!(
            streamer.pending.iter().all(|&(lod, _, _, _)| lod <= 4),
            "8 chunk ayarinda LOD >= 5 kuyruga alinmamali"
        );
        assert!(
            streamer.pending.iter().any(|&(lod, _, _, _)| lod == 4),
            "LOD 4 yuklenmis olmali"
        );
    }

    #[test]
    fn test_ridge_occluded_mid_lods_are_skipped_from_enqueue() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let seed = 421337u64;
        let lod = 4usize;
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod]; // 32 m
        let p_span = span * 2.0; // 64 m
        let mut found = None;
        'outer: for pz_i in (-1600..=1600).step_by(80) {
            for px_i in (-1600..=1600).step_by(80) {
                let px = px_i as f32;
                let pz = pz_i as f32;
                let ground_p = sample_landscape_height_m(px, pz, seed).max(LANDSCAPE_WATER_Y_M);
                let player_pos = Vec3::new(px, ground_p + 2.0, pz);
                let cx = (px / span).floor() as i32;
                let cz = ((pz + 180.0) / span).floor() as i32;
                let px0 = cx.div_euclid(2) as f32 * p_span;
                let pz0 = cz.div_euclid(2) as f32 * p_span;
                let pdx = (px0 - px).max(0.0).max(px - (px0 + p_span));
                let pdz = (pz0 - pz).max(0.0).max(pz - (pz0 + p_span));
                if pdx * pdx + pdz * pdz <= 128.0 * 128.0 {
                    continue;
                }
                let wx = (cx as f32 + 0.5) * span;
                let wz = (cz as f32 + 0.5) * span;
                let wy = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
                let top_y = (((wy + 32.0) / span).floor() + 1.0) * span;
                if is_ridge_occluded(player_pos, wx, top_y, wz, seed) {
                    found = Some((player_pos, cx, cz, top_y));
                    break 'outer;
                }
            }
        }
        let (valley_pos, cx, cz, top_y) =
            found.expect("En az bir 128m disinda sirt-gizli LOD 3 sutunu bulunmali");

        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        let _ = streamer.update(valley_pos, Vec3::Z, None, 0);
        // Faz 3: sirt arkasindaki orta LOD sutunlari octree kapsamasini kilitmemek icin
        // kuyruktan atilmaz, yalnizca queue.rs icinde dusuk oncelige (tier 40..49) itilir.
        assert!(
            streamer
                .pending
                .iter()
                .any(|&(l, x, _, z)| l == lod as u8 && x == cx && z == cz),
            "Sirt arkasindaki LOD 4 ({cx}, {cz}) octree kilidini onlemek icin kuyrukta olmali"
        );

        let high_pos = Vec3::new(valley_pos.x, top_y + 220.0, valley_pos.z);
        let _ = streamer.update(high_pos, Vec3::Z, None, 0);
        assert!(
            streamer
                .pending
                .iter()
                .any(|&(l, x, _, z)| l == lod as u8 && x == cx && z == cz),
            "Tepeye cikildiginda ayni LOD 3 ({cx}, {cz}) kuyruga alinmali"
        );
    }

    #[test]
    fn test_deep_enclosed_cave_skips_outside_horizon_and_prioritizes_forward_caves() {
        let seed = 421337u64;
        let wx = 0.0f32;
        let wz = 0.0f32;
        let ground_y = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
        let deep_pos = Vec3::new(wx, ground_y - 26.0, wz);

        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        let _ = streamer.update_with_cover(Vec3::new(wx, ground_y + 2.0, wz), Vec3::NEG_Z, None, 0, false);
        assert!(
            streamer.pending.iter().any(|&(lod, _, _, _)| lod == 3),
            "Yuzeyde LOD 3 ufuk chunklari kuyrukta olmali"
        );

        let _ = streamer.update_with_cover(deep_pos, Vec3::NEG_Z, None, 0, true);

        // Bakış yönündeki yeraltı LOD 2 mağara chunk'ı arka/uzak yüzey chunk'larından ÖNCE yüklenmeli
        let fwd_cave = make_stream_job(
            seed,
            (2, 0, 1, -2),
            1,
            true,
            deep_pos,
            Vec3::NEG_Z,
            &[],
            [-4.0, 4.0, -4.0, 4.0, 0.0, 8.0],
            &streamer.true_covered_parents,
            None,
        );
        let behind_cave = make_stream_job(
            seed,
            (2, 0, 1, 2),
            1,
            true,
            deep_pos,
            Vec3::NEG_Z,
            &[],
            [-4.0, 4.0, -4.0, 4.0, 0.0, 8.0],
            &streamer.true_covered_parents,
            None,
        );
        let far_surface = make_stream_job(
            seed,
            (3, 0, 1, -2),
            0,
            true,
            deep_pos,
            Vec3::NEG_Z,
            &[],
            [-4.0, 4.0, -4.0, 4.0, 0.0, 8.0],
            &streamer.true_covered_parents,
            None,
        );
        assert!(
            fwd_cave > behind_cave,
            "Magarada bakis konisindeki chunk arkadakinden once gelmeli: fwd={fwd_cave:?}, behind={behind_cave:?}"
        );
        assert!(
            fwd_cave > far_surface,
            "Magarada bakis konisindeki magara chunk'i dis yuzey LOD 5'ten once gelmeli"
        );
    }

    #[test]
    fn test_fast_flight_drops_behind_lod0_to_2_jobs() {
        let seed = 421337u64;
        let wx = 0.0f32;
        let wz = 0.0f32;
        let ground_y = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
        let pos = Vec3::new(wx, ground_y + 80.0, wz);
        let fwd = Vec3::Z;
        let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
        let _tick = streamer.update(pos, fwd, None, 0);

        let fwd_xz = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let behind_lod1_or_2 = streamer.pending.iter().any(|&(lod, cx, _, cz)| {
            if lod > 2 {
                return false;
            }
            let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod as usize];
            let dx = (cx as f32 + 0.5) * span - pos.x;
            let dz = (cz as f32 + 0.5) * span - pos.z;
            let d2 = dx * dx + dz * dz;
            let dir_xz = Vec3::new(dx, 0.0, dz).normalize_or_zero();
            d2 >= span * span * 2.5 && dir_xz.dot(fwd_xz) <= -0.10
        });
        assert!(
            !behind_lod1_or_2,
            "Yuksek hizli ucus sirasinda bakis arkasindaki LOD 0..2 isleri dusurulmeli"
        );
    }

    #[test]
    fn test_l3_island_pinned_and_ram_mesh_cache_restores() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = crate::terrain_noise::active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 0,
            ..Default::default()
        });
        let seed = 421337u64;
        let l4_key: ChunkKey = (4, 0, 1, 0);
        let mut streamer = InfiniteChunkStreamer::new(seed, [l4_key]);
        let g0 = sample_landscape_height_m(0.0, 0.0, seed).max(LANDSCAPE_WATER_Y_M);
        let _ = streamer.update(Vec3::new(0.0, g0 + 2.0, 0.0), Vec3::Z, None, 0);

        // Oyuncu adanın uzak bir ucuna (1.2 km öteye) uçsa bile 2 km ada L4 chunk'ı VRAM'den silinmemeli!
        let tick_far = streamer.update(Vec3::new(1200.0, 90.0, 1200.0), Vec3::Z, None, 0);
        crate::terrain_noise::set_active_world_gen_config(prev);
        assert!(
            !tick_far.evicted.contains(&l4_key),
            "2 km ada icindeki L4 chunk'i evict edilmemeli"
        );
        assert!(
            streamer.loaded.contains(&l4_key),
            "2 km ada icindeki L4 chunk'i VRAM'de kalici kalmali"
        );
    }

    #[test]
    fn test_infinite_world_evicts_origin_far_chunks_when_traveling() {
        let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = crate::terrain_noise::active_world_gen_config();
        crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
            size_idx: 4,
            ..Default::default()
        });
        let seed = 421337u64;
        let l4_key: ChunkKey = (4, 0, 1, 0);
        let mut streamer = InfiniteChunkStreamer::new(seed, [l4_key]);
        let g0 = sample_landscape_height_m(0.0, 0.0, seed).max(LANDSCAPE_WATER_Y_M);
        let _ = streamer.update(Vec3::new(0.0, g0 + 2.0, 0.0), Vec3::Z, None, 0);

        // Sonsuz dunyada oyuncu 3000 m uzaga tasindiginda eski (0,0) L4 chunk'i evict edilmeli!
        let tick_far = streamer.update(Vec3::new(3000.0, 90.0, 3000.0), Vec3::Z, None, 0);
        crate::terrain_noise::set_active_world_gen_config(prev);
        assert!(
            tick_far.evicted.contains(&l4_key),
            "Sonsuz dunyada 3000 m uzaga gidince eski (0,0) L4 chunk'i evict edilmeli"
        );
        assert!(
            !streamer.loaded.contains(&l4_key),
            "Evict edilen L4 chunk'i loaded setinde kalmamali"
        );
    }

    #[test]
    fn test_recursive_lod_skip_covers_lod3_directly_from_lod0() {
        let mut loaded: HashSet<ChunkKey> = HashSet::new();
        let mut col_bounds: HashMap<(u8, i32, i32), (i32, i32)> = HashMap::new();

        // LOD 3 (0, 0, 0) için ara LOD 2 ve LOD 1 hiç yüklenmeden sadece LOD 0 torunlarını doldur:
        for z2 in 0..2 {
            for x2 in 0..2 {
                col_bounds.insert((2, x2, z2), (0, 0));
            }
        }
        for z1 in 0..4 {
            for x1 in 0..4 {
                col_bounds.insert((1, x1, z1), (0, 0));
            }
        }
        for z0 in 0..8 {
            for x0 in 0..8 {
                col_bounds.insert((0, x0, z0), (0, 0));
                loaded.insert((0, x0, 0, z0));
            }
        }
        assert!(
            is_parent_covered(&loaded, &col_bounds, (3, 0, 0, 0)),
            "Ara LOD 2/1 yuklenmeden tum LOD 0 torunlari hazirsa LOD 3 dogrudan kapsanmali"
        );
        // Tek bir LOD 0 eksikse kapsanmamali:
        loaded.remove(&(0, 3, 0, 4));
        assert!(
            !is_parent_covered(&loaded, &col_bounds, (3, 0, 0, 0)),
            "Eksik LOD 0 torunu varken LOD 3 gizlenmemeli"
        );
    }

#[test]
fn test_drain_boost_scales_with_lod0_backlog() {
    assert_eq!(drain_boost(0), 1);
    assert_eq!(drain_boost(128), 1);
    assert_eq!(drain_boost(129), 2);
    assert_eq!(drain_boost(2048), 3);
    assert_eq!(drain_boost(2049), 6);
}

#[test]
fn test_mark_edited_lod0_loaded_extends_bounds_above_terrain() {
    let mut s = InfiniteChunkStreamer::new(42, Vec::new());
    // 500 m yukarida (arazi yuzey bandinin cok ustunde) bir LOD 0 chunk'i duzenlendi.
    let edited = (3i32, 40i32, 5i32);
    s.mark_edited_lod0_loaded(&[edited]);
    assert!(s.loaded.contains(&(0u8, 3, 40, 5)));
    assert!(s.edited_lod0.contains(&edited));
    let (lo, hi) = *s.edited_col_bounds.get(&(0u8, 3, 5)).unwrap();
    assert!(lo <= 40 && hi >= 40);
    let (clo, chi) = *s.col_bounds.get(&(0u8, 3, 5)).unwrap();
    assert!(clo <= 40 && chi >= 40, "evict oncesi col_bounds da genislemeli");
    // Kaba LOD eslemesi: 16x16x16 LOD0 chunk'i bir LOD4 chunk'ina duser.
    assert!(s.edited_col_bounds.contains_key(&(4u8, 0, 0)));
}

#[test]
fn test_8_lod_enqueues_far_horizon_up_to_5km() {
    let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let prev = crate::terrain_noise::active_world_gen_config();
    crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
        size_idx: 4,
        ..Default::default()
    });
    let seed = 421337u64;
    let ground_y = sample_landscape_height_m(0.0, 0.0, seed).max(LANDSCAPE_WATER_Y_M);
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(Vec3::new(0.0, ground_y + 2.0, 0.0), Vec3::Z, None, 0);
    crate::terrain_noise::set_active_world_gen_config(prev);

    let span7 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[7]; // 256 m
    assert!((span7 - 256.0).abs() < 1e-3, "LOD 7 span 256 m olmali, gelen: {span7}");
    let max_dist_l7 = streamer
        .pending
        .iter()
        .filter(|&&(lod, _, _, _)| lod == 7)
        .map(|&(_, cx, _, cz)| {
            let wx = (cx as f32 + 0.5) * span7;
            let wz = (cz as f32 + 0.5) * span7;
            (wx * wx + wz * wz).sqrt()
        })
        .fold(0.0f32, f32::max);
    assert!(
        max_dist_l7 >= 3600.0 && max_dist_l7 <= 12000.0,
        "LOD 7 (256 m) chunk'lari dairesel 3.6-6+ km ufuk mesafesinde kuyruga alinmali, max_dist={max_dist_l7}"
    );
}

#[test]
fn test_lod_in_aligned_circle_parent_aligned() {
    // 2x2 cocuklar ayni ebeveyni paylastigi icin hep birlikte girer/cikar
    for lod in 3..LOD_COUNT {
        let r = 6;
        for px in -8..=8 {
            for pz in -8..=8 {
                let b00 = lod_in_aligned_circle_r(lod, px * 2, pz * 2, 0, 0, r, 0);
                let b10 = lod_in_aligned_circle_r(lod, px * 2 + 1, pz * 2, 0, 0, r, 0);
                let b01 = lod_in_aligned_circle_r(lod, px * 2, pz * 2 + 1, 0, 0, r, 0);
                let b11 = lod_in_aligned_circle_r(lod, px * 2 + 1, pz * 2 + 1, 0, 0, r, 0);
                assert_eq!(b00, b10, "lod={lod} ebeveyn ({px},{pz}) bolunmemeli");
                assert_eq!(b00, b01, "lod={lod} ebeveyn ({px},{pz}) bolunmemeli");
                assert_eq!(b00, b11, "lod={lod} ebeveyn ({px},{pz}) bolunmemeli");
            }
        }
        // Merkez dahil, en uzak kare kose (r, r) kesilmis olmali
        assert!(lod_in_aligned_circle_r(lod, 0, 0, 0, 0, r, 0));
        assert!(!lod_in_aligned_circle_r(lod, r * 2, r * 2, 0, 0, r, 0));
    }
    // Yakin LOD 0..2 kare kalmali
    assert!(lod_in_aligned_circle_r(2, 6, 6, 0, 0, 3, 0));
}

#[test]
fn test_far_lods_behind_camera_are_enqueued_at_low_priority_and_promoted_on_turn() {
    let _cfg_guard = crate::terrain_noise::TEST_CFG_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let prev = crate::terrain_noise::active_world_gen_config();
    crate::terrain_noise::set_active_world_gen_config(crate::terrain_noise::WorldGenConfig {
        size_idx: 4,
        ..Default::default()
    });
    let seed = 421337u64;
    let pos = Vec3::new(0.0, 100.0, 0.0);
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(pos, Vec3::Z, None, 0);

    // Faz 3 (Seçenek 1): +Z'ye bakarken -Z arkasındaki LOD 4..=7 chunk'ları octree
    // 8-çocuk kapsamasını kilitlememek için kuyruğa alınır.
    for lod in 4..=7usize {
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod];
        let has_behind = streamer.pending.iter().any(|&(l, cx, _, cz)| {
            if l != lod as u8 {
                return false;
            }
            let wz = (cz as f32 + 0.5) * span;
            let wx = (cx as f32 + 0.5) * span;
            let dist = wx.hypot(wz);
            wz < -span * 2.0 && dist > span * 1.6 && (wz / dist) < -0.18
        });
        assert!(
            has_behind,
            "LOD {lod}: +Z'ye bakarken arka (-Z) chunk'lar da octree butunlugu icin kuyrukta olmali"
        );
    }

    // Öncelik sırası: +Z'ye bakarken +Z chunk'ı -Z chunk'ından kesinlikle öne geçer;
    // -Z'ye dönünce sıra tersine döner.
    let empty_cov = HashSet::new();
    let fwd_pos_z = make_stream_job(seed, (4, 0, 2, 3), 0, false, pos, Vec3::Z, &[], [0.0; 6], &empty_cov, Some(false));
    let behind_neg_z = make_stream_job(seed, (4, 0, 2, -3), 0, false, pos, Vec3::Z, &[], [0.0; 6], &empty_cov, Some(false));
    assert_eq!(fwd_pos_z.behind, 0);
    assert_eq!(behind_neg_z.behind, 1);
    assert!(fwd_pos_z > behind_neg_z);

    let fwd_neg_z = make_stream_job(seed, (4, 0, 2, -3), 0, false, pos, Vec3::NEG_Z, &[], [0.0; 6], &empty_cov, Some(false));
    let behind_pos_z = make_stream_job(seed, (4, 0, 2, 3), 0, false, pos, Vec3::NEG_Z, &[], [0.0; 6], &empty_cov, Some(false));
    assert!(fwd_neg_z > behind_pos_z);

    // Dönüşte yeni arka sütun eklenmemeli veya mevcut kuyruk silinmemeli.
    let pending_before = streamer.pending.len();
    let _ = streamer.update(pos, Vec3::NEG_Z, None, 0);
    crate::terrain_noise::set_active_world_gen_config(prev);
    assert_eq!(streamer.pending.len(), pending_before);
}

#[test]
fn test_zoom_focus_far_mountain_enqueues_adaptive_mid_lods() {
    let seed = 421337u64;
    let pos = Vec3::new(0.0, 120.0, 0.0);
    let zoom_pt = Vec3::new(0.0, 150.0, 2400.0);
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(pos, Vec3::Z, Some(zoom_pt), 0);

    for lod in 4..=5u8 {
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod as usize];
        let has_zoom_chunk = streamer.pending.iter().any(|&(l, _, _, cz)| {
            if l != lod {
                return false;
            }
            let wz = (cz as f32 + 0.5) * span;
            (wz - zoom_pt.z).abs() < span * 4.0
        });
        assert!(
            has_zoom_chunk,
            "2400 m zoom odağında LOD {lod} chunk'ları kuyruğa alınmalı"
        );
    }

    let has_zoom_lod0 = streamer.pending.iter().any(|&(l, _, _, cz)| {
        if l != 0 {
            return false;
        }
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[0];
        let wz = (cz as f32 + 0.5) * span;
        (wz - zoom_pt.z).abs() < 200.0
    });
    assert!(
        !has_zoom_lod0,
        "2400 m uzaktaki zoom odağında gereksiz LOD 0 chunk'ı üretilmemeli"
    );
}

#[test]
fn test_mark_edited_lod0_loaded_clears_pending_to_prevent_stale_overwrite() {
    let mut s = InfiniteChunkStreamer::new(42, Vec::new());
    let key = (0u8, 2, 5, 3);
    s.pending.insert(key);
    s.mark_edited_lod0_loaded(&[(2, 5, 3)]);
    assert!(s.loaded.contains(&key));
    assert!(
        !s.pending.contains(&key),
        "Duzenlenen chunk pending'den cikarilmali ki arka plan ham mesh'i ustune yazmasin"
    );
}

#[test]
fn test_mesh_cache_preserves_lod0_to_4_on_cave_transition() {
    let seed = 123456789u64;
    let wx = 120.0f32;
    let wz = -80.0f32;
    let ground_y = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);

    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    // Seed mesh_cache with LOD 0..=4 entries and a loaded LOD 2 surface chunk
    let _ = streamer.update(Vec3::new(wx, ground_y + 2.0, wz), Vec3::NEG_Z, None, 0);
    let sp2 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[2];
    let lod2_key = (
        2u8,
        (wx / sp2).floor() as i32,
        ((ground_y - 2.0) / sp2).floor() as i32,
        (wz / sp2).floor() as i32,
    );
    streamer.loaded.insert(lod2_key);
    for lod in 0..=4u8 {
        streamer.mesh_cache.insert(
            (lod, 9999, 10, 9999),
            (0, [0.0; 3], 1.0, std::sync::Arc::new(GreedyChunkMesh::default())),
        );
    }

    // Position-independent generation: transitioning underground must NOT evict LOD 2 or mesh_cache entries.
    let out = streamer.update(Vec3::new(wx, ground_y - 12.0, wz), Vec3::NEG_Z, None, 0);
    assert!(
        !out.evicted.contains(&lod2_key),
        "LOD 2 chunk must be preserved on cave transition (position-independent generation)"
    );
    for lod in 0..=4u8 {
        assert!(
            streamer.mesh_cache.contains_key(&(lod, 9999, 10, 9999)),
            "LOD {lod} mesh_cache entry must be preserved on cave transition"
        );
    }
}

#[test]
fn test_shoreline_walk_above_water_does_not_trigger_underwater_evict() {
    let seed = 876318219u64;
    let w = LANDSCAPE_WATER_Y_M;
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let (wx, wz) = (95.1f32, 380.6f32);
    let g = sample_landscape_height_m(wx, wz, seed).max(w);
    let start_y = (w + 4.1).max(g + 0.5);
    let _ = streamer.update(Vec3::new(wx, start_y, wz), Vec3::NEG_Z, None, 0);
    let sp4 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[4];
    let sp7 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[7];
    let land_lod7 = (7u8, (wx / sp7).floor() as i32, 0, (wz / sp7).floor() as i32);
    let land_lod4 = (4u8, (wx / sp4).floor() as i32, ((g) / sp4).floor() as i32, (wz / sp4).floor() as i32);
    streamer.loaded.insert(land_lod7);
    streamer.loaded.insert(land_lod4);

    for (y, fwd) in [
        (start_y - 0.3, Vec3::X),
        (start_y - 0.7, Vec3::Z),
        (start_y - 0.5, Vec3::NEG_X),
        (start_y, Vec3::NEG_Z),
    ] {
        let out = streamer.update(Vec3::new(wx, y, wz), fwd, None, 0);
        assert!(
            !out.evicted.contains(&land_lod7) && !out.evicted.contains(&land_lod4),
            "y={y} (g={g}) iken kara chunk'lari ({land_lod7:?}, {land_lod4:?}) evict edilmemeli, ug={}",
            streamer.last_player_underground
        );
    }
}

#[test]
fn test_diving_underwater_evicts_zero_loaded_chunks() {
    let seed = 876318219u64;
    let w = LANDSCAPE_WATER_Y_M;
    let (wx, wz) = (0..2000)
        .map(|i| (i as f32 * 24.0, 200.0 + (i % 40) as f32 * 24.0))
        .find(|&(x, z)| sample_landscape_height_m(x, z, seed) < w - 4.0)
        .expect("su alani bulunamadi");
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(Vec3::new(wx, w + 4.1, wz), Vec3::NEG_Z, None, 0);
    let sp2 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[2];
    let sp4 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[4];
    let sp7 = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[7];
    let cx2 = (wx / sp2).floor() as i32;
    let cz2 = (wz / sp2).floor() as i32;
    let land_cy0_l7 = (7u8, (wx / sp7).floor() as i32, 0, (wz / sp7).floor() as i32);
    let land_cy0_l4 = (4u8, (wx / sp4).floor() as i32, ((w) / sp4).floor() as i32, (wz / sp4).floor() as i32);
    let sub_l2_cy7 = (2u8, cx2, 7, cz2);
    let land_l2_cy8 = (2u8, cx2, 8, cz2);
    streamer.loaded.insert(land_cy0_l7);
    streamer.loaded.insert(land_cy0_l4);
    streamer.loaded.insert(sub_l2_cy7);
    streamer.loaded.insert(land_l2_cy8);

    // Konumdan bagimsiz uretim: dalis sirasinda hicbir LOD 2..=7 chunk'i silinmemeli.
    let out = streamer.update(Vec3::new(wx, w - 2.0, wz), Vec3::NEG_Z, None, 0);
    assert!(
        !out.evicted.contains(&land_cy0_l7)
            && !out.evicted.contains(&land_cy0_l4)
            && !out.evicted.contains(&land_l2_cy8)
            && !out.evicted.contains(&sub_l2_cy7),
        "Dalis sirasinda yuklu LOD 2..=7 chunk'lari evict edilmemeli: evicted={:?}",
        out.evicted
    );
}

#[test]
fn test_diving_on_seabed_does_not_trigger_underground_queue_spike() {
    let seed = 121070115u64;
    let w = LANDSCAPE_WATER_Y_M;
    let (wx, wz) = (-2000..=2000)
        .step_by(24)
        .map(|x| (x as f32, 300.0f32))
        .find(|&(x, z)| sample_landscape_height_m(x, z, seed) < w - 3.5)
        .expect("en az 3.5m derinliginde su alani bulunamadi");
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(Vec3::new(wx, w - 3.2, wz), Vec3::NEG_Z, None, 0);
    assert!(
        !streamer.last_player_underground,
        "Deniz tabaninin uzerinde (-3.2 m) yuzerken player_underground false olmali"
    );
}

#[test]
fn test_back_and_forth_walk_5m_does_not_evict_near_lod0_to_2() {
    let seed = 121070115u64;
    let w = LANDSCAPE_WATER_Y_M;
    let (wx, wz) = (0.0f32, 0.0f32);
    let g = sample_landscape_height_m(wx, wz, seed).max(w);
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let _ = streamer.update(Vec3::new(wx, g + 2.0, wz), Vec3::Z, None, 0);

    // İlk pozisyon çevresindeki LOD 0..=2 chunk'larını yüklü kabul et.
    let near_keys: Vec<ChunkKey> = streamer
        .pending
        .iter()
        .copied()
        .filter(|&(lod, _, _, _)| lod <= 2)
        .collect();
    for k in &near_keys {
        streamer.pending.remove(k);
        streamer.loaded.insert(*k);
    }

    // 8 m ileri ve 8 m geri yürümek histerezis sayesinde yakın LOD 0..=2 chunk'larını boşaltmamalı.
    let fwd_tick = streamer.update(Vec3::new(wx, g + 2.0, wz + 8.0), Vec3::Z, None, 0);
    let back_tick = streamer.update(Vec3::new(wx, g + 2.0, wz), Vec3::Z, None, 0);
    assert!(
        fwd_tick.evicted.iter().all(|k| k.0 > 2 || !near_keys.contains(k)),
        "8 m ileri giderken baslangic LOD 0..=2 chunk'lari evict edilmemeli"
    );
    assert!(
        back_tick.evicted.iter().all(|k| k.0 > 2 || !near_keys.contains(k)),
        "8 m geri donerken baslangic LOD 0..=2 chunk'lari evict edilmemeli"
    );
}

#[test]
fn test_empty_cache_silently_restores_without_pending_and_invalidates_on_edit() {
    let seed = 42u64;
    let mut streamer = InfiniteChunkStreamer::new(seed, std::iter::empty());
    let pos = Vec3::new(0.0, 90.0, 0.0);
    let _ = streamer.update(pos, Vec3::Z, None, 0);
    let key = *streamer.pending.iter().find(|k| k.0 == 0).expect("LOD 0 pending olmali");
    streamer.pending.remove(&key);
    streamer.empty_cache.insert(key);

    // Tekrar aynı bölgeye girildiğinde boş chunk `pending` kuyruğuna değil doğrudan `loaded`'a girmeli.
    streamer.quality_dirty = true;
    let _ = streamer.update(pos, Vec3::Z, None, 0);
    assert!(
        streamer.loaded.contains(&key),
        "empty_cache icindeki chunk sessizce loaded'a alinmali"
    );
    assert!(
        !streamer.pending.contains(&key),
        "empty_cache icindeki chunk pending kuyruguna tekrar dusmemeli"
    );

    // Düzenleme/kazı sonrası invalidate edilince empty_cache'ten temizlenmeli.
    streamer.invalidate_mesh_cache_for_lod0(&[(key.1, key.2, key.3)]);
    assert!(
        !streamer.empty_cache.contains(&key),
        "invalidate_mesh_cache_for_lod0 empty_cache kaydini silmeli"
    );
}

#[test]
fn test_visible_cone_chunks_strictly_outrank_side_and_behind_across_all_lods() {
    let seed = 42u64;
    let pos = Vec3::new(0.0, 90.0, 0.0);
    let fwd = Vec3::Z;
    let empty_cov = HashSet::new();
    let far_bounds = [1000.0; 6];
    for lod in 0..LOD_COUNT as u8 {
        let span = GREEDY_CHUNK_SIZE as f32 * LOD_VOXEL_M[lod as usize];
        let d_cells = 4i32;
        let vis = make_stream_job(seed, (lod, 0, (90.0 / span).floor() as i32, d_cells), 0, false, pos, fwd, &[], far_bounds, &empty_cov, Some(false));
        let side = make_stream_job(seed, (lod, d_cells, (90.0 / span).floor() as i32, 0), 0, false, pos, fwd, &[], far_bounds, &empty_cov, Some(false));
        let behind = make_stream_job(seed, (lod, 0, (90.0 / span).floor() as i32, -d_cells), 0, false, pos, fwd, &[], far_bounds, &empty_cov, Some(false));
        assert!(
            vis > side,
            "LOD {lod}: gorunen on koni (tier {}) yan (tier {}) oncesinde olmali",
            vis.tier, side.tier
        );
        assert!(
            side > behind,
            "LOD {lod}: yan (tier {}) arka (tier {}) oncesinde olmali",
            side.tier, behind.tier
        );
    }
}

#[test]
fn test_shield_siblings_behind_player_outrank_front_lod7() {
    let seed = 42u64;
    let pos = Vec3::new(8.0, 90.0, 8.0);
    let fwd = Vec3::Z;
    let empty_cov = HashSet::new();
    let lod0_bounds = [-6.0, 22.0, -6.0, 22.0, 74.0, 106.0];
    // (6, 0, 0, -1): p_span = 256 m, pz0 = -256 m, pz0 + p_span = 0.0 > -6.0 -> overlaps lod0_bounds (is_shield)
    let behind_shield_lod6 = make_stream_job(
        seed,
        (6, 0, 0, -1),
        0,
        false,
        pos,
        fwd,
        &[],
        lod0_bounds,
        &empty_cov,
        Some(false),
    );
    let front_lod7 = make_stream_job(
        seed,
        (7, 0, 0, 2),
        0,
        false,
        pos,
        fwd,
        &[],
        lod0_bounds,
        &empty_cov,
        Some(false),
    );
    assert!(
        behind_shield_lod6 > front_lod7,
        "arkadaki kalkan LOD 6 (tier {}) ondeki LOD 7 (tier {}) oncesinde olmali",
        behind_shield_lod6.tier,
        front_lod7.tier
    );

    // Oyuncunun kendi 16x16 m LOD 3 hucresindeki (cx in 0..8, cz in 0..8) arkadaki LOD 0 chunk'i (> 6 m)
    let behind_player_l3_lod0 = make_stream_job(
        seed,
        (0, 4, 45, 0),
        0,
        false,
        pos,
        fwd,
        &[],
        lod0_bounds,
        &empty_cov,
        Some(false),
    );
    assert!(
        behind_player_l3_lod0 > front_lod7,
        "oyuncu LOD 3 hucresindeki arkadaki LOD 0 (tier {}) ondeki LOD 7 (tier {}) oncesinde olmali",
        behind_player_l3_lod0.tier,
        front_lod7.tier
    );
}

#[test]
fn test_underground_map_mode_roundtrip_restores_surface_and_sky() {
    let mut streamer = InfiniteChunkStreamer::new(421337, std::iter::empty());
    let fwd = Vec3::new(0.0, 0.0, -1.0);

    // 1. Yüzey modu: LOD 0..7 kuyruğa girmeli.
    let _ = streamer.update_with_zoom_foci(Vec3::new(0.0, 72.0, 0.0), fwd, &[], 8, false);
    assert!(
        streamer.pending.iter().any(|k| k.0 == 0),
        "Yuzey modunda LOD 0 kuyruga girmeli"
    );
    assert!(
        streamer.pending.iter().any(|k| k.0 >= 4),
        "Yuzey modunda LOD 4+ kuyruga girmeli"
    );

    // 2. Yeraltı harita modu: yalnızca LOD 4..5 aktif olmalı.
    streamer.set_underground_map_mode(true);
    let _ = streamer.update_with_zoom_foci(Vec3::new(0.0, -46.0, 0.0), fwd, &[], 8, true);
    assert!(
        streamer.pending.iter().all(|k| k.0 == 4 || k.0 == 5),
        "Yeralti harita modunda yalnizca LOD 4..5 beklemeli"
    );
    assert!(!streamer.pending.is_empty(), "Yeralti harita modunda is uretilmeli");

    // 3. Yeryüzü/gökyüzü dönüşü: eski yeraltı işleri temizlenmeli, LOD 0 ve LOD 4+ tekrar gelmeli.
    streamer.set_underground_map_mode(false);
    let _ = streamer.update_with_zoom_foci(Vec3::new(0.0, 72.0, 0.0), fwd, &[], 8, false);
    assert!(
        streamer.enq_resume.is_none(),
        "Mod degisiminde enq_resume sifirlanmali"
    );
    assert!(
        streamer.pending.iter().any(|k| k.0 == 0),
        "Yeraltindan donuste LOD 0 tekrar kuyruga girmeli"
    );
    assert!(
        streamer.pending.iter().any(|k| k.0 >= 4),
        "Yeraltindan donuste LOD 4+ tekrar kuyruga girmeli"
    );
}
