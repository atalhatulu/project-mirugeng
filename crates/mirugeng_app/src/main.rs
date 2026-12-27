//! Mirugeng 0.4 — Sonsuz Akışlı Binary Greedy-Meshed Micro-Voxel Motoru.
//!
//! Modüller:
//! - [`player`]: yürüme, 3B çarpışma, klasik uçuş (`FLY`), Elytra süzülme (`GLIDE`) ve `Z` zoom
//! - [`ui_menu`]: `Esc` ayarlar menüsü ve Debug HUD çizimi
//! - [`world_gen`]: paralel başlangıç arazi üretimi ve texel-hizalı 2-kademeli CSM matrisleri

mod app_input;
mod app_render;
mod app_ui;
mod app_world;
mod audio;
mod build_mode;
mod catalog;
mod chat;
mod crafting;
mod damage;
mod furnace;
mod gameplay_hud;
mod inventory;
mod mining;
mod flora_physics;
mod fire_system;
mod palette_editor;
mod world_map;
mod flora_stream;
mod gi_sync;
mod physics;
mod player;
mod projectiles;
mod space_trees;
mod spawn;
mod storage;
mod ui_menu;
mod save_system;
mod settings;
mod weather;
mod wildlife;
mod world_gen;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, Mat4, Vec3};
use mirugeng_render::{DebugHudCanvas, MeshFrameStats, VoxelMeshPipeline, VulkanContext};
use mirugeng_voxel::{
    parse_world_seed, sample_landscape_height_m, ChunkKey, EditableMicroWorld,
    InfiniteChunkStreamer, VoxelVertex, DEFAULT_WORLD_SEED, LANDSCAPE_WATER_Y_M,
};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::KeyCode;
use winit::window::{CursorGrabMode, Window, WindowId};

use player::PlayerController;
use spawn::{ensure_safe_spawn_above_world, find_scenic_spawn};
use weather::WeatherSystem;
use world_gen::{build_landscape_parallel, BuiltLandscape};

const DOUBLE_TAP_WINDOW_SECS: f32 = 0.30;
/// Karakterin vurma/kazma menzili (m).
pub(crate) const PLAYER_HIT_REACH_M: f64 = 3.0;
// KRİTİK: `ctx`, `window` yok edilmeden önce düşmelidir (Wayland/X11).
pub(crate) struct RenderState {
    pub(crate) pipeline: VoxelMeshPipeline,
    pub(crate) ctx: VulkanContext,
    pub(crate) window: Arc<Window>,
}

impl Drop for RenderState {
    fn drop(&mut self) {
        self.pipeline.destroy(&self.ctx);
    }
}

pub(crate) struct MirugengApp {
    pub(crate) seed: u64,
    pub(crate) world: EditableMicroWorld,
    pub(crate) streamer: InfiniteChunkStreamer,
    pub(crate) covered_parents: std::sync::Arc<HashSet<ChunkKey>>,
    /// Kazı/sürtme sırasında anlık FPS drop yememek için ertelenen üst LOD (1..4) remesh kuyruğu.
    pub(crate) pending_coarse_lod0: HashSet<(i32, i32, i32)>,
    pub(crate) pending_coarse_tasks: Vec<(u8, i32, i32, i32)>,
    pub(crate) pending_cluster_extracts:
        std::collections::HashMap<u64, (mirugeng_voxel::editable_world::PendingClusterExtract, f32)>,
    pub(crate) next_cluster_job_id: u64,
    pub(crate) pending_gpu_chunk_uploads: std::collections::HashMap<
        ChunkKey,
        ([f32; 3], f32, mirugeng_voxel::GreedyChunkMesh),
    >,
    pub(crate) pending_lod0_remesh: std::collections::VecDeque<(i32, i32, i32)>,
    pub(crate) pending_impact_remeshes: std::collections::VecDeque<(i32, Vec3, Vec<ChunkKey>)>,
    pub(crate) coarse_remesh_timer: f32,
    pub(crate) water_flow_accum: f32,
    pub(crate) swe_grid: Option<mirugeng_voxel::SparseSweGrid>,
    pub(crate) swe_sync_accum: f32,
    pub(crate) swe_baked_after_sleep: bool,
    pub(crate) swe_last_step_ms: f32,
    pub(crate) water_debug_heatmap: bool,
    pub(crate) swe_mesh_buf: Vec<(mirugeng_voxel::ChunkKey, [f32; 3], mirugeng_voxel::GreedyChunkMesh)>,
    pub(crate) swe_prev_mesh_keys: Vec<mirugeng_voxel::ChunkKey>,
    pub(crate) swe_last_mesh_ms: f32,
    pub(crate) swe_last_water_tris: u32,
    pub(crate) swe_last_foam_cubes: u32,
    pub(crate) swe_last_substeps: u32,
    pub(crate) swe_perf_log_accum: f32,
    pub(crate) gi_emissive_cd: f32,
    pub(crate) rt_pending_dirty: bool,
    pub(crate) gi_nearby_trees: Vec<mirugeng_voxel::editable_world::RtFloraProxy>,
    pub(crate) gi_trees_eye: Option<Vec3>,
    pub(crate) gi_trees_count: usize,
    pub(crate) stream_pending: usize,
    pub(crate) stream_visible_pending: usize,
    pub(crate) stream_unseen_pending: usize,
    pub(crate) stream_bench_start: Option<Instant>,
    pub(crate) stream_bench_start_frame: u64,
    pub(crate) stream_bench_peak_total: usize,
    pub(crate) stream_bench_milestones: u8,
    pub(crate) stream_bench_loaded: usize,
    pub(crate) stream_bench_has_lod5: bool,
    pub(crate) stream_bench_lod_counts: [usize; mirugeng_voxel::LOD_COUNT],
    pub(crate) initial_landscape: Option<BuiltLandscape>,
    pub(crate) last_stats: MeshFrameStats,
    pub(crate) render: Option<RenderState>,
    pub(crate) hud_canvas: DebugHudCanvas,
    pub(crate) sys_mon: crate::app_ui::SystemMonitor,
    pub(crate) show_hud: bool,
    pub(crate) hide_all_hud: bool,
    pub(crate) wireframe: bool,
    pub(crate) debug_lod_colors: bool,
    pub(crate) random_face_colors: bool,
    pub(crate) show_chunk_borders: bool,
    pub(crate) show_weight_heatmap: bool,
    /// Bitki/çimen yumuşak (thin-foliage) shader modu (devre dışı; oynanış odaklı keskin görünüm).
    pub(crate) foliage_soft: bool,
    pub(crate) view_mode: u8,
    pub(crate) shadows_enabled: bool,
    pub(crate) cloud_mode: u32,
    pub(crate) cloud_min_y: f32,
    pub(crate) cloud_max_y: f32,
    pub(crate) cloud_coverage: f32,
    pub(crate) hiz_cull_enabled: bool,
    pub(crate) cirrus_enabled: bool,
    pub(crate) trees_enabled: bool,
    pub(crate) plants_enabled: bool,
    pub(crate) props_enabled: bool,
    pub(crate) creatures_enabled: bool,
    pub(crate) water_enabled: bool,
    pub(crate) lod_quality: u8,
    pub(crate) render_chunks: u16,
    pub(crate) menu_tab: u8,
    pub(crate) debug_menu_enabled: bool,
    pub(crate) debug_subtab: u8,
    pub(crate) fog_density_mult: f32,
    pub(crate) forest_mist_mult: f32,
    pub(crate) chunk_drain_per_frame: usize,
    pub(crate) forward_shift_ratio: f32,
    pub(crate) fps_cap: u32,
    pub(crate) frozen_cull_vp: Option<(Mat4, DVec3)>,
    pub(crate) last_vp: Mat4,
    pub(crate) menu_open: bool,
    pub(crate) menu_dirty: bool,
    pub(crate) cursor_pos: (f32, f32),
    pub(crate) hovered_menu_idx: Option<usize>,
    pub(crate) dragging_chunk_dist: bool,
    pub(crate) weather: WeatherSystem,
    pub(crate) audio: audio::AudioSystem,
    pub(crate) prev_in_water: bool,
    pub(crate) water_foam_cd: f32,
    pub(crate) prev_grounded: bool,
    pub(crate) prev_bob_step: i32,
    pub(crate) player: PlayerController,
    pub(crate) pressed_keys: HashSet<KeyCode>,
    pub(crate) last_space_press: Option<Instant>,
    pub(crate) right_mouse_looking: bool,
    pub(crate) cursor_locked: bool,
    pub(crate) saw_raw_motion: bool,
    pub(crate) ignore_next_warp: bool,
    pub(crate) sun_angle: f32,
    pub(crate) auto_sun: bool,
    pub(crate) time_scale: f32,
    pub(crate) world_time: f32,
    pub(crate) start_time: Instant,
    pub(crate) last_frame_time: Instant,
    pub(crate) fps_timer: Instant,
    pub(crate) fps_frames: u32,
    pub(crate) current_fps: f32,
    pub(crate) fps_history: [f32; 96],
    pub(crate) fps_hist_idx: usize,
    pub(crate) current_frame_ms: f32,
    pub(crate) hud_timer: Instant,
    pub(crate) total_frames: u64,
    pub(crate) max_frames: Option<u64>,
    pub(crate) screenshot_path: Option<String>,
    pub(crate) flora_lists: Box<[Vec<mirugeng_render::flora::FloraInstance>; mirugeng_render::flora::FLORA_SPECIES_COUNT]>,
    pub(crate) flora_streamer: flora_stream::FloraCellStreamer,
    pub(crate) tree_zoom_flash: f32,
    pub(crate) flora_stream_flash: f32,
    pub(crate) last_tree_zoom_factor: f32,
    pub(crate) last_tree_zoom_fwd: Vec3,
    pub(crate) static_flora_colliders: flora_physics::StaticFloraColliders,
    pub(crate) debris: physics::DebrisSystem,
    pub(crate) last_held_item: Option<usize>,
    pub(crate) equip_anim_t: f32,
    pub(crate) swing_anim_t: f32,
    pub(crate) vm_sway_x: f32,
    pub(crate) vm_sway_y: f32,
    pub(crate) vm_prev_yaw: f32,
    pub(crate) vm_prev_pitch: f32,
    pub(crate) vm_combo: u8,
    pub(crate) vm_hitstop: f32,
    pub(crate) vm_hit_flash: f32,
    pub(crate) vm_throw_t: f32,
    pub(crate) eat_state: furnace::EatingState,
    pub(crate) bow_drawing: bool,
    pub(crate) bow_draw_secs: f32,
    pub(crate) shield_blocking: bool,
    pub(crate) shield_block_age_s: f32,
    pub(crate) glider_wear_accum: f32,
    pub(crate) thermal_fx_cd: f32,
    pub(crate) carve_size_idx: usize,
    pub(crate) carve_sphere_mode: bool,
    pub(crate) mining: mining::MiningState,
    pub(crate) area_demolish: mining::AreaDemolishState,
    pub(crate) windowed_mode: bool,
    pub(crate) window_res_idx: usize,
    pub(crate) fps_limit: u32,
    pub(crate) inspected_body_info: Option<(usize, f32, u8)>,
    pub(crate) tool_mode: build_mode::ToolMode,
    pub(crate) mode_wheel: build_mode::ModeWheelState,
    pub(crate) mouse_left_held: bool,
    pub(crate) mouse_right_held: bool,
    pub(crate) build: build_mode::BuildState,
    pub(crate) build_preview_extents: Option<Vec3>,
    pub(crate) build_snapped: bool,
    pub(crate) build_over_limit: bool,
    pub(crate) build_preview_cost_units: u32,
    pub(crate) build_preview_stock_units: u32,
    pub(crate) build_preview_insufficient: bool,
    pub(crate) build_preview_overlaps_player: bool,
    pub(crate) inventory: inventory::InventoryState,
    pub(crate) game_mode: chat::GameMode,
    pub(crate) chat: chat::ChatState,
    pub(crate) vitals: gameplay_hud::SurvivalVitals,
    pub(crate) toasts: gameplay_hud::ToastQueue,
    pub(crate) minimap: gameplay_hud::MinimapCache,
    pub(crate) pending_voxel_damages: Vec<damage::PendingVoxelDamage>,
    pub(crate) tree_chop: Option<damage::TreeChopState>,
    pub(crate) log_chop: Option<damage::LogChopState>,
    pub(crate) standing_tree_bodies: std::collections::HashMap<i32, damage::StandingTreeInfo>,
    pub(crate) gi_occ_buf: Vec<u8>,
    pub(crate) gi_last_origin: Option<Vec3>,
    pub(crate) gi_dirty: bool,
    pub(crate) gi_sync_cd: f32,
    pub(crate) gi_last_sun_y: f32,
    pub(crate) gi_last_lod0_gen: u64,
    /// `0 = KAPALI, 1 = DUSUK, 2 = ORTA, 3 = YUKSEK`
    pub(crate) gi_quality: u8,
    /// Emissive ışık kürelerinden çıkarılan yönlü nokta ışık önbelleği: `(world_pos, radius_m, intensity, occ_6dir)`
    pub(crate) cached_emissive_lights: Vec<(Vec3, f32, f32, [f32; 6])>,
    pub(crate) placed_torches: Vec<build_mode::PlacedTorch>,
    pub(crate) placed_beds: Vec<build_mode::PlacedBed>,
    pub(crate) placed_doors: Vec<build_mode::PlacedDoor>,
    pub(crate) placed_furnaces: Vec<furnace::PlacedFurnace>,
    pub(crate) placed_chests: Vec<storage::PlacedChest>,
    pub(crate) placed_workbenches: Vec<storage::PlacedWorkbench>,
    pub(crate) planted_crops: Vec<storage::PlantedCrop>,
    pub(crate) leather_vest_equipped: bool,
    pub(crate) open_station: gameplay_hud::OpenStation,
    pub(crate) station_hover: Option<gameplay_hud::StationSlotHit>,
    pub(crate) respawn_pos: Option<DVec3>,
    pub(crate) wildlife: wildlife::WildlifeSystem,
    pub(crate) projectiles: projectiles::ProjectileSystem,
    pub(crate) fire_system: fire_system::FireSystem,
    pub(crate) world_map: world_map::WorldMapState,
    pub(crate) palette_editor: palette_editor::BiomePaletteEditor,
    pub(crate) active_save_path: Option<std::path::PathBuf>,
    pub(crate) active_world_deleted: bool,
    pub(crate) worlds_panel_open: bool,
    pub(crate) world_manager: ui_menu::WorldManagerState,
    pub(crate) world_list_cache: Vec<save_system::WorldSummary>,
    pub(crate) world_hover: Option<ui_menu::WorldUiHit>,
    pub(crate) world_text_focus: u8,
    pub(crate) fire_crackle_cd: f32,
    pub(crate) ambient_animal_cd: f32,
    pub(crate) wolf_growl_cd: f32,
    pub(crate) torch_fx_accum: f32,
    /// En son bakılan / yakındaki aktif planar ayna yüzeyi: `(plane_world_pos, plane_normal)`
    pub(crate) last_mirror_plane: Option<(glam::DVec3, Vec3)>,
    pub(crate) rt_grid_buf: Vec<u32>,
    pub(crate) rt_pool_buf: Vec<u32>,
    pub(crate) rt_last_origin: Option<Vec3>,
    pub(crate) fsr_mode: u8,
    pub(crate) bloom_enabled: bool,
    pub(crate) god_rays_enabled: bool,
    pub(crate) auto_exposure_enabled: bool,
    pub(crate) dof_mode: u8,
    pub(crate) camera_feel_enabled: bool,
    pub(crate) visual_style: u8,
    pub(crate) dof_focus_dist: f32,
    pub(crate) mirror_bounces: u32,
    pub(crate) path_tracing: bool,
}

pub(crate) const CARVE_BOX_SIZES_M: [f32; 10] = [0.0625, 0.125, 0.25, 0.50, 1.00, 1.50, 2.00, 3.00, 4.00, 5.00];
pub(crate) const WINDOW_RESOLUTIONS: [(u32, u32, &str); 3] = [
    (1920, 1080, "1080P (1920X1080)"),
    (1280, 720, "720P (1280X720)"),
    (854, 480, "480P (854X480)"),
];

impl MirugengApp {
    fn new() -> Self {
        let max_frames = std::env::var("MIRUGENG_MAX_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let screenshot_path = std::env::var("MIRUGENG_SCREENSHOT").ok();
        let save_data = if save_system::autosave_enabled() {
            match save_system::load_save_file() {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[Mirugeng] Kayit okunamadi, yeni dunya aciliyor: {e}");
                    None
                }
            }
        } else {
            None
        };
        let wireframe = std::env::var("MIRUGENG_WIREFRAME").is_ok();
        let random_face_colors = std::env::var("MIRUGENG_RANDOM_COLORS").is_ok();
        let far_fly = std::env::var("MIRUGENG_FAR_FLY").is_ok();
        let cam_override: Option<(f32, f32, f32, Option<(f32, f32)>)> =
            std::env::var("MIRUGENG_CAM").ok().and_then(|raw| {
                let parts: Vec<f32> = raw
                    .split(',')
                    .filter_map(|p| p.trim().parse::<f32>().ok())
                    .collect();
                match parts.as_slice() {
                    [x, y, z] => Some((*x, *y, *z, None)),
                    [x, y, z, yaw, pitch] => Some((*x, *y, *z, Some((*yaw, *pitch)))),
                    _ => None,
                }
            });
        let cfg = settings::load_settings();
        let window_res_idx = match std::env::var("MIRUGENG_RES")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "1080p" | "1080" => 0,
            "480p" | "480" => 2,
            _ => cfg.window_res_idx.min(WINDOW_RESOLUTIONS.len() - 1),
        };
        let windowed_mode = if std::env::var("MIRUGENG_FULLSCREEN").is_ok() {
            false
        } else {
            cfg.windowed_mode
        };
        mirugeng_voxel::greedy_mesher::set_greedy_meshing_enabled(cfg.greedy_meshing_enabled);
        if let Ok(raw) = std::env::var("MIRUGENG_BIOME") {
            let trimmed = raw.trim().to_ascii_lowercase();
            let b_idx = match trimmed.as_str() {
                "1" | "orman" | "forest" => Some(1),
                "2" | "tayga" | "taiga" | "kar" => Some(2),
                "3" | "col" | "desert" => Some(3),
                "4" | "jungle" | "yagmur" => Some(4),
                "5" | "kanyon" | "badlands" | "mesa" => Some(5),
                "6" | "volkan" | "volkanik" | "volcanic" => Some(6),
                "7" | "kutup" | "tundra" | "snow" => Some(7),
                "8" | "akdeniz" | "mediterranean" => Some(8),
                "9" | "bambu" | "bamboo" | "sonbahar" => Some(9),
                "10" | "kapadokya" | "cappadocia" => Some(10),
                "11" | "savan" | "savanna" => Some(11),
                "12" | "bataklik" | "swamp" => Some(12),
                "13" | "ova" | "plains" => Some(13),
                "0" | "all" | "tumu" => Some(0),
                _ => None,
            };
            if let Some(idx) = b_idx {
                let mut wcfg = mirugeng_voxel::terrain_noise::active_world_gen_config();
                wcfg.biome_idx = idx;
                mirugeng_voxel::terrain_noise::set_active_world_gen_config(wcfg);
            }
        }
        let seed = if let Some(s) = &save_data {
            s.seed
        } else {
            match std::env::var("MIRUGENG_SEED") {
                Ok(raw) if !raw.trim().is_empty() && !raw.trim().eq_ignore_ascii_case("random") => {
                    parse_world_seed(&raw)
                }
                _ => {
                    let mut z = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or(DEFAULT_WORLD_SEED);
                    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                    z = z ^ (z >> 31);
                    100_000_000 + (z % 900_000_000)
                }
            }
        };

        let (scenic_feet, scenic_target) = find_scenic_spawn(seed);
        let (spawn_x, spawn_z) = if far_fly {
            (600.0f32, -450.0f32)
        } else {
            (scenic_feet.x, scenic_feet.z)
        };
        let spawn_y =
            sample_landscape_height_m(spawn_x, spawn_z, seed).max(LANDSCAPE_WATER_Y_M + 1.5);
        let mut feet = if far_fly {
            Vec3::new(spawn_x, spawn_y + 28.0, spawn_z)
        } else {
            scenic_feet
        };
        if let Some(s) = &save_data {
            feet = s.feet.as_vec3();
        }
        if let Some((cx, cy, cz, _)) = cam_override {
            feet = Vec3::new(cx, cy, cz);
        }

        let t0 = Instant::now();
        let mut built = build_landscape_parallel(seed, feet);
        let near_chunks = std::mem::take(&mut built.near_chunks);
        let initial_keys = std::mem::take(&mut built.initial_keys);
        let mut world = EditableMicroWorld::new_from_chunks(seed, near_chunks);
        if !far_fly && save_data.is_none() && cam_override.is_none() {
            feet = ensure_safe_spawn_above_world(&world, feet);
        }
        let mut startup_uploads: std::collections::VecDeque<(
            ChunkKey,
            [f32; 3],
            f32,
            mirugeng_voxel::GreedyChunkMesh,
        )> = std::collections::VecDeque::new();
        let mut loaded_edited_keys: Vec<(i32, i32, i32)> = Vec::new();
        if let Some(s) = &save_data {
            loaded_edited_keys = s
                .deltas
                .iter()
                .filter(|(_, entries)| !entries.is_empty())
                .map(|&(k, _)| k)
                .collect();
            for (key, origin, mesh) in world.import_deltas(s.deltas.clone()) {
                startup_uploads.push_back((key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh));
            }
        }
        // Oyun daima temiz (boş) envanter ve Creative modda başlar.
        let mut streamer = InfiniteChunkStreamer::new(seed, initial_keys);
        streamer.set_render_chunks(256);
        streamer.register_edited_lod0_chunks(&loaded_edited_keys);
        save_system::collect_loaded_edited_uploads(
            &mut world,
            &streamer,
            &loaded_edited_keys,
            &mut startup_uploads,
        );
        let gen_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let vram_bytes = built.vertices.len() * std::mem::size_of::<VoxelVertex>()
            + built.indices.len() * std::mem::size_of::<u32>();
        let vram_mb = vram_bytes as f32 / (1024.0 * 1024.0);
        let greedy_ratio =
            built.total_naive_quads as f32 / built.total_greedy_quads.max(1) as f32;

        println!(
            "[Mirugeng 0.4] Sonsuz Akisli Greedy Micro-Voxel Motoru hazir ({:.0} ms, SEED: {}): {} chunk, {}K greedy quad ({:.1}x sikistirma), {:.1} MB VRAM.",
            gen_ms,
            seed,
            built.chunks.len(),
            built.total_greedy_quads / 1000,
            greedy_ratio,
            vram_mb,
        );
        println!(
            "[Mirugeng 0.4] Kontroller: Esc = Ayarlar Menusu | G = Suzul | 2x Space = Ucus | Z = Zoom | T = Gun/Gece | P = Path Tracing | Sag Tik = Blok Al | Q+Fare = Tutulan Blogu Dondur"
        );

        let target = if far_fly {
            Vec3::new(spawn_x + 90.0, spawn_y + 20.0, spawn_z - 120.0)
        } else {
            scenic_target
        };
        let mut player = PlayerController::new(feet, target);
        if let Some((_, _, _, Some((yaw_deg, pitch_deg)))) = cam_override {
            player.yaw = yaw_deg.to_radians();
            player.pitch = pitch_deg.to_radians().clamp(-1.48, 1.48);
        }
        let init_vm_yaw = player.yaw;
        let init_vm_pitch = player.pitch;
        let save_in_air = save_data.as_ref().is_some_and(|s| {
            let ground_y = sample_landscape_height_m(s.feet.x as f32, s.feet.z as f32, seed)
                .max(LANDSCAPE_WATER_Y_M);
            (s.feet.y as f32) > ground_y + 2.5
        });
        player.fly_mode = wireframe || far_fly || cam_override.is_some() || save_in_air;

        let now = Instant::now();
        let mut app = Self {
            seed,
            world,
            streamer,
            covered_parents: std::sync::Arc::new(HashSet::new()),
            pending_coarse_lod0: HashSet::new(),
            pending_coarse_tasks: Vec::new(),
            pending_cluster_extracts: std::collections::HashMap::new(),
            next_cluster_job_id: 1,
            pending_gpu_chunk_uploads: startup_uploads
                .into_iter()
                .map(|(k, o, v, m)| (k, (o, v, m)))
                .collect(),
            pending_lod0_remesh: std::collections::VecDeque::new(),
            pending_impact_remeshes: std::collections::VecDeque::new(),
            coarse_remesh_timer: 0.0,
            water_flow_accum: 0.0,
            swe_grid: None,
            swe_sync_accum: 0.0,
            swe_baked_after_sleep: false,
            swe_last_step_ms: 0.0,
            water_debug_heatmap: false,
            swe_mesh_buf: Vec::new(),
            swe_prev_mesh_keys: Vec::new(),
            swe_last_mesh_ms: 0.0,
            swe_last_water_tris: 0,
            swe_last_foam_cubes: 0,
            swe_last_substeps: 0,
            swe_perf_log_accum: 0.0,
            gi_emissive_cd: 0.0,
            rt_pending_dirty: false,
            gi_nearby_trees: Vec::new(),
            gi_trees_eye: None,
            gi_trees_count: usize::MAX,
            stream_pending: 0,
            stream_visible_pending: 0,
            stream_unseen_pending: 0,
            stream_bench_start: None,
            stream_bench_start_frame: 0,
            stream_bench_peak_total: 0,
            stream_bench_milestones: 0,
            stream_bench_loaded: 0,
            stream_bench_has_lod5: false,
            stream_bench_lod_counts: [0; mirugeng_voxel::LOD_COUNT],
            initial_landscape: Some(built),
            last_stats: MeshFrameStats::default(),
            render: None,
            hud_canvas: DebugHudCanvas::new(),
            sys_mon: crate::app_ui::SystemMonitor::new(),
            show_hud: true,
            hide_all_hud: false,
            wireframe,
            debug_lod_colors: std::env::var("MIRUGENG_LOD_COLORS").ok().as_deref() == Some("1"),
            random_face_colors,
            show_chunk_borders: false,
            show_weight_heatmap: false,
            foliage_soft: false,
            view_mode: 0,
            shadows_enabled: true,
            cloud_mode: 2, // Her şey tek MAX profilde (F5 ile Açık/Kapalı)
            cloud_min_y: 410.0,
            cloud_max_y: 760.0,
            cloud_coverage: 0.46,
            hiz_cull_enabled: true,
            cirrus_enabled: false,
            trees_enabled: true,      // 2 km Ada GPU-instanced 3-LOD orman agaclari
            plants_enabled: true,
            props_enabled: true,
            creatures_enabled: true,
            water_enabled: true,
            lod_quality: 2, // Varsayilan YUKSEK (2 km Ada, 12.5 cm .. 1.0 m)
            render_chunks: 256,
            menu_tab: 0,
            debug_menu_enabled: cfg.debug_menu_enabled,
            debug_subtab: 0,
            fog_density_mult: 1.0,
            forest_mist_mult: 1.0,
            chunk_drain_per_frame: 12,
            forward_shift_ratio: 0.0, // Simetrik kamera merkezi: saga sola donuste 0 chunk evict / 0 FPS dususu!
            fps_cap: 0, // Varsayilan sinirsiz MAX FPS (F6 ile 60 / 120 / MAX degistirilebilir)
            frozen_cull_vp: None,
            last_vp: Mat4::IDENTITY,
            menu_open: false,
            menu_dirty: true,
            cursor_pos: (0.0, 0.0),
            hovered_menu_idx: None,
            dragging_chunk_dist: false,
            weather: WeatherSystem::default(),
            audio: audio::AudioSystem::new(),
            prev_in_water: false,
            water_foam_cd: 0.0,
            prev_grounded: true,
            prev_bob_step: 0,
            player,
            pressed_keys: HashSet::new(),
            last_space_press: None,
            right_mouse_looking: false,
            cursor_locked: false,
            saw_raw_motion: false,
            ignore_next_warp: false,
            sun_angle: std::env::var("MIRUGENG_HOUR")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .map(|hr| (((hr - 6.0).rem_euclid(24.0)) / 24.0) * std::f32::consts::TAU)
                .unwrap_or(0.92), // Varsayılan: ~09:30 net sabah ışığı
            auto_sun: true,
            time_scale: 1.0,
            world_time: 0.0,
            start_time: now,
            last_frame_time: now,
            fps_timer: now,
            fps_frames: 0,
            current_fps: 0.0,
            fps_history: [60.0; 96],
            fps_hist_idx: 0,
            current_frame_ms: 0.0,
            hud_timer: now,
            total_frames: 0,
            max_frames,
            screenshot_path,
            flora_lists: Box::new(std::array::from_fn(|_| Vec::new())),
            flora_streamer: flora_stream::FloraCellStreamer::new(),
            tree_zoom_flash: 0.0,
            flora_stream_flash: 0.0,
            last_tree_zoom_factor: 1.0,
            last_tree_zoom_fwd: Vec3::NEG_Z,
            static_flora_colliders: flora_physics::StaticFloraColliders::new(),
            debris: physics::DebrisSystem::new(seed),
            last_held_item: None,
            equip_anim_t: 1.0,
            swing_anim_t: 0.0,
            vm_sway_x: 0.0,
            vm_sway_y: 0.0,
            vm_prev_yaw: init_vm_yaw,
            vm_prev_pitch: init_vm_pitch,
            vm_combo: 0,
            vm_hitstop: 0.0,
            vm_hit_flash: 0.0,
            vm_throw_t: 0.0,
            eat_state: furnace::EatingState::new(),
            bow_drawing: false,
            bow_draw_secs: 0.0,
            shield_blocking: false,
            shield_block_age_s: 0.0,
            glider_wear_accum: 0.0,
            thermal_fx_cd: 0.0,
            carve_size_idx: crate::mining::SURVIVAL_MAX_CARVE_IDX, // Varsayılan: 0.50 m (Survival max; Creative'de 5.00 m'ye kadar)
            carve_sphere_mode: true, // Varsayılan: Voksel Küre (B ile Küp/Küre geçişi)
            mining: mining::MiningState::default(),
            area_demolish: mining::AreaDemolishState::default(),
            windowed_mode,
            window_res_idx,
            fps_limit: 0,
            inspected_body_info: None,
            tool_mode: build_mode::ToolMode::DestroyPhysics,
            mode_wheel: build_mode::ModeWheelState::default(),
            mouse_left_held: false,
            mouse_right_held: false,
            build: build_mode::BuildState::default(),
            build_preview_extents: None,
            build_snapped: false,
            build_over_limit: false,
            build_preview_cost_units: 0,
            build_preview_stock_units: 0,
            build_preview_insufficient: false,
            build_preview_overlaps_player: false,
            inventory: inventory::InventoryState::empty(),
            game_mode: chat::GameMode::Creative,
            chat: chat::ChatState::default(),
            vitals: gameplay_hud::SurvivalVitals::default(),
            toasts: gameplay_hud::ToastQueue::new(),
            minimap: gameplay_hud::MinimapCache::new(),
            pending_voxel_damages: Vec::new(),
            tree_chop: None,
            log_chop: None,
            standing_tree_bodies: std::collections::HashMap::new(),
            gi_occ_buf: vec![0u8; mirugeng_render::GI_VOXEL_COUNT],
            gi_last_origin: None,
            gi_dirty: true,
            gi_sync_cd: 0.0,
            gi_last_sun_y: -99.0,
            gi_last_lod0_gen: 0,
            gi_quality: 2, // Varsayılan: ORTA (4.5m kayma, 10 adım)
            cached_emissive_lights: Vec::new(),
            placed_torches: Vec::new(),
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
            open_station: gameplay_hud::OpenStation::None,
            station_hover: None,
            respawn_pos: None,
            wildlife: wildlife::WildlifeSystem::new(),
            projectiles: projectiles::ProjectileSystem::new(),
            fire_system: fire_system::FireSystem::new(),
            world_map: world_map::WorldMapState::new(),
            palette_editor: palette_editor::BiomePaletteEditor::load_default(),
            active_save_path: None,
            active_world_deleted: false,
            worlds_panel_open: false,
            world_manager: ui_menu::WorldManagerState::default(),
            world_list_cache: Vec::new(),
            world_hover: None,
            world_text_focus: 0,
            fire_crackle_cd: 0.8,
            ambient_animal_cd: 5.0,
            wolf_growl_cd: 2.0,
            torch_fx_accum: 0.0,
            last_mirror_plane: None,
            rt_grid_buf: vec![0u32; mirugeng_voxel::editable_world::RT_GRID_COUNT],
            rt_pool_buf: Vec::with_capacity(65536),
            rt_last_origin: None,
            fsr_mode: 0,
            bloom_enabled: true,
            god_rays_enabled: true,
            auto_exposure_enabled: true,
            dof_mode: 1,
            camera_feel_enabled: true,
            visual_style: 0,
            dof_focus_dist: 42.0,
            mirror_bounces: 4,
            path_tracing: false,
        };
        if let Some(s) = save_data {
            if cam_override.is_none() {
                app.player.feet_pos = s.feet;
                app.player.yaw = s.yaw;
                app.player.pitch = s.pitch;
            }
            app.player.vel_y = 0.0;
            app.player.grounded = false;
            app.inventory = s.inventory;
            app.game_mode = s.game_mode;
            if std::env::var_os("MIRUGENG_HOUR").is_none() {
                app.sun_angle = s.sun_angle;
            }
            app.auto_sun = s.auto_sun;
            app.time_scale = s.time_scale;
            app.world_time = s.world_time;
            app.vitals.reset(s.sun_angle);
            app.vitals.health = s.health;
            app.vitals.energy = s.energy;
            app.vitals.hunger = s.hunger;
            app.vitals.thirst = s.thirst;
            app.vitals.day_count = s.day_count.max(1);
            app.weather.mode = save_system::weather_mode_from_u8(s.weather_mode);
            app.respawn_pos = s.respawn_pos;
            app.placed_torches = s.placed_torches;
            app.placed_beds = s.placed_beds;
            app.placed_doors = s.placed_doors;
            app.placed_furnaces = s.placed_furnaces;
            app.placed_chests = s.placed_chests;
            app.placed_workbenches = s.placed_workbenches;
            app.planted_crops = s.planted_crops;
            app.leather_vest_equipped = s.leather_vest_equipped;
            app.open_station = gameplay_hud::OpenStation::None;
            app.station_hover = None;
            app.inventory.open = false;
            app.inventory.ui_tab = 0;
            app.inventory.hover_slot = None;
            app.inventory.craft_hover = None;
            app.inventory.cursor_stack = None;
            if app.game_mode == chat::GameMode::Survival {
                app.tool_mode = build_mode::ToolMode::DestroyPhysics;
            }
            app.apply_active_hotbar_item();
            app.sync_campfire_instances();
            println!("[Mirugeng] Kayit yuklendi: SEED {} ({} degisiklik).", s.seed, app.world.export_deltas().len());
        } else {
            println!("[Mirugeng] Yeni dunya olusturuldu (henuz kaydedilmedi; Esc > KAYIT).");
        }
        let cfg_apply = settings::load_settings();
        app.audio
            .set_volumes(cfg_apply.master_volume, cfg_apply.sfx_volume, cfg_apply.ambience_volume);
        app.lod_quality = cfg_apply.lod_quality;
        app.render_chunks = cfg_apply.render_chunks;
        app.streamer.set_lod_quality(cfg_apply.lod_quality);
        if cfg_apply.render_chunks < 256 {
            app.streamer.set_render_chunks(cfg_apply.render_chunks);
        }
        app.fsr_mode = cfg_apply.fsr_mode;
        app.shadows_enabled = cfg_apply.shadows_enabled;
        app.gi_quality = cfg_apply.gi_quality;
        app.cloud_mode = cfg_apply.cloud_mode;
        app.god_rays_enabled = cfg_apply.god_rays_enabled;
        app.bloom_enabled = cfg_apply.bloom_enabled;
        app.auto_exposure_enabled = cfg_apply.auto_exposure_enabled;
        app.dof_mode = cfg_apply.dof_mode;
        app.camera_feel_enabled = cfg_apply.camera_feel_enabled;
        app.visual_style = cfg_apply.visual_style.min(1);
        app.cirrus_enabled = cfg_apply.cirrus_enabled;
        app.mirror_bounces = cfg_apply.mirror_bounces;
        app.fog_density_mult = cfg_apply.fog_density_mult;
        app.forest_mist_mult = cfg_apply.forest_mist_mult;
        app.chunk_drain_per_frame = cfg_apply.chunk_drain_per_frame;
        app.forward_shift_ratio = cfg_apply.forward_shift_ratio;
        app.streamer.set_forward_shift_ratio(cfg_apply.forward_shift_ratio);
        app.cloud_min_y = cfg_apply.cloud_min_y;
        app.cloud_max_y = cfg_apply.cloud_max_y;
        app.cloud_coverage = cfg_apply.cloud_coverage;
        app.water_enabled = cfg_apply.water_enabled;
        app.hiz_cull_enabled = cfg_apply.hiz_cull_enabled;
        app.show_chunk_borders = cfg_apply.show_chunk_borders;
        app.fps_limit = cfg_apply.fps_limit;
        if let Ok(raw) = std::env::var("MIRUGENG_HOLD_ITEM") {
            if let Ok(id) = raw.trim().parse::<usize>() {
                if id < catalog::CATALOG_ITEMS.len() {
                    app.inventory.slots[0] = Some(inventory::ItemStack::new(id, 1));
                    app.inventory.active_slot = 0;
                    app.menu_dirty = true;
                }
            }
        }
        if let Ok(raw) = std::env::var("MIRUGENG_BOW_DRAW") {
            if let Ok(v) = raw.trim().parse::<f32>() {
                app.bow_drawing = v > 0.0;
                app.bow_draw_secs = (v.clamp(0.0, 1.0)) * projectiles::BOW_MAX_DRAW_SECS;
            }
        }
        app
    }

    pub(crate) fn apply_window_mode(&mut self) {
        if let Some(st) = self.render.as_mut() {
            if self.windowed_mode {
                st.window.set_fullscreen(None);
                let (w, h, _) = WINDOW_RESOLUTIONS[self.window_res_idx.min(WINDOW_RESOLUTIONS.len() - 1)];
                let _ = st.window.request_inner_size(LogicalSize::new(w, h));
            } else {
                st.window
                    .set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            st.ctx.resized = true;
        }
    }

    pub(crate) fn max_carve_size_idx(&self) -> usize {
        if self.game_mode == crate::chat::GameMode::Creative {
            CARVE_BOX_SIZES_M.len() - 1
        } else {
            let base = match self.inventory.active_stack().map(|s| s.item) {
                Some(crate::catalog::ITEM_IRON_SHOVEL) => 5,  // 1.50 m (32k-voxel takılmayı önler)
                Some(crate::catalog::ITEM_STONE_SHOVEL) => 4, // 1.00 m
                Some(crate::catalog::ITEM_WOOD_SHOVEL) => 4,  // 1.00 m
                _ => crate::mining::SURVIVAL_MAX_CARVE_IDX,   // 0.50 m
            };
            base.min(CARVE_BOX_SIZES_M.len() - 1)
        }
    }

    pub(crate) fn carve_size_m(&self) -> f32 {
        CARVE_BOX_SIZES_M[self.carve_size_idx.min(self.max_carve_size_idx())]
    }

    /// Normal modda sol tık kırma alanı: fare tekerleğiyle 1 voksel (6.25 cm) .. 5.00 m arası ayarlanır.
    pub(crate) fn mining_carve_size_m(&self) -> f32 {
        self.carve_size_m()
    }

    pub(crate) fn set_cursor_lock(&mut self, lock: bool) {
        if !lock {
            self.mining.held = false;
            self.mining.timer = 0.0;
            self.mining.target_center = None;
        }
        let Some(state) = self.render.as_ref() else {
            return;
        };
        if lock == self.cursor_locked {
            return;
        }
        if lock {
            let locked_ok = state
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| state.window.set_cursor_grab(CursorGrabMode::Confined))
                .is_ok();
            state.window.set_cursor_visible(false);
            let size = state.window.inner_size();
            let center = PhysicalPosition::new(size.width as f64 * 0.5, size.height as f64 * 0.5);
            self.ignore_next_warp = true;
            let _ = state.window.set_cursor_position(center);
            self.cursor_locked = true;
            if !locked_ok {
                self.saw_raw_motion = false;
            }
        } else {
            let _ = state.window.set_cursor_grab(CursorGrabMode::None);
            state.window.set_cursor_visible(true);
            self.cursor_locked = false;
        }
    }

    pub(crate) fn sun_direction(&self) -> Vec3 {
        let elev = self.sun_angle.sin();
        let horiz = self.sun_angle.cos();
        // 22° eksen eğimi: güneş ve ay asla (0, ±1, 0) tekilliğinden geçmez, ani dönme olmaz.
        Vec3::new(horiz * 0.86, elev * 0.84, -horiz * 0.51 + 0.34).normalize()
    }

    pub(crate) fn sun_phase_label(&self) -> &'static str {
        let sy = self.sun_direction().y;
        if sy > 0.45 {
            "OGLE"
        } else if sy > 0.05 {
            "GUN BATIMI"
        } else if sy > -0.15 {
            "ALACAKARANLIK"
        } else {
            "GECE"
        }
    }
}

impl ApplicationHandler for MirugengApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.render.is_some() {
            return;
        }
        let (init_w, init_h, _) =
            WINDOW_RESOLUTIONS[self.window_res_idx.min(WINDOW_RESOLUTIONS.len() - 1)];
        let mut attrs = Window::default_attributes()
            .with_title("Mirugeng 0.4 — Greedy-Meshed Micro-Voxel Engine (Vulkan 1.3)")
            .with_inner_size(LogicalSize::new(init_w, init_h));
        if !self.windowed_mode {
            attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Pencere olusturulamadi"),
        );
        let size = window.inner_size();
        let ctx = VulkanContext::new(window.as_ref(), size.width, size.height)
            .expect("VulkanContext baslatilamadi");

        let built = self
            .initial_landscape
            .take()
            .expect("Landscape zaten yuklendi");
        let mut pipeline = VoxelMeshPipeline::new(
            &ctx,
            bytemuck::cast_slice(&built.vertices),
            bytemuck::cast_slice(&built.indices),
            built.chunks,
        )
        .expect("VoxelMeshPipeline olusturulamadi");
        // Space Colonization + Pipe Model: 10 benzersiz ada ağacı varyasyonu × 3 LOD (12.5/30/65 cm)
        if self.trees_enabled {
            let t_tree = Instant::now();
            let atlas = space_trees::bake_space_colonization_atlas();
            pipeline
                .set_extra_flora_tree_meshes(&ctx, &atlas.vertices, &atlas.indices, &atlas.ranges)
                .expect("Space Colonization agac LOD atlasi yuklenemedi");
            let tree_count = self.flora_streamer.reset(
                self.seed,
                self.player.feet_position_f32(),
                &mut self.flora_lists,
            );
            pipeline.update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            self.static_flora_colliders
                .rebuild(self.flora_lists.as_slice());
            let atlas_tris_k = atlas.indices.len() / 3000;
            let atlas_mb = (atlas.vertices.len() * std::mem::size_of::<mirugeng_render::flora::FloraVertex>()
                + atlas.indices.len() * 4) as f32
                / (1024.0 * 1024.0);
            if std::env::var_os("MIRUGENG_STATS_LOG").is_some() {
                for vi in 0..mirugeng_render::flora::TREE_KIND_COUNT {
                    let t: Vec<u32> = (0..mirugeng_render::flora::TREE_LOD_COUNT)
                        .map(|li| atlas.ranges[vi * mirugeng_render::flora::TREE_LOD_COUNT + li].index_count / 3)
                        .collect();
                    println!("[TREE LOD] variant {} tris L0={} L1={} L2={}", vi, t[0], t[1], t[2]);
                }
            }
            println!(
                "[Mirugeng] 2 km Ada ormani hazir: {} agac (10x3 LOD, {}K ucgen, {:.1} MB VRAM, {:.0} ms).",
                tree_count,
                atlas_tris_k,
                atlas_mb,
                t_tree.elapsed().as_secs_f32() * 1000.0
            );
        }

        self.render = Some(RenderState {
            pipeline,
            ctx,
            window,
        });
        self.sync_campfire_instances();
        self.sync_planted_crop_instances();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        self.handle_window_event(event_loop, event);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        self.handle_device_event(event);
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = self.render.as_ref() {
            state.window.request_redraw();
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("EventLoop olusturulamadi");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = MirugengApp::new();
    event_loop
        .run_app(&mut app)
        .expect("Uygulama dongusu hatayla sonlandi");
}
