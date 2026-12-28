//! 3-Layer Exploration Map (`M` key):
//! - Layer +1 (`Sky`): Live 3D bird's-eye camera over floating sky islands.
//! - Layer  0 (`Surface`): Live 3D bird's-eye camera (~46 deg oblique) with smooth transitions,
//!   mouse drag-pan, wheel altitude zoom, `F` waypoint pinning, and 3D-projected vector pins.
//! - Layer -1 (`Underground`): Lightweight async `4×4` cave silhouette preview.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use glam::{Mat4, Vec3, Vec4};
use mirugeng_render::hud::{
    DebugHudCanvas, HUD_CYAN, HUD_GOLD, HUD_GREEN, HUD_MUTED, HUD_SHADOW, HUD_WHITE,
    WORLD_MAP_TEX_BYTES, WORLD_MAP_TEX_H, WORLD_MAP_TEX_W,
};
use mirugeng_voxel::biome_gen::BiomeId;
use mirugeng_voxel::caves::{
    column_deepslate_y, is_cave_air, sample_cave_interior_voxel, underground_rock_material_fast,
};
use mirugeng_voxel::greedy_mesher::{
    greedy_mesh_chunk, sample_landscape_height_m, GreedyChunkMesh, PaddedChunk,
    GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M,
};
use mirugeng_voxel::terrain_noise::{active_world_gen_config, sample_biome_at};
use mirugeng_voxel::{material, ChunkKey};

#[cfg(test)]
pub const MAP_W: usize = WORLD_MAP_TEX_W;
#[cfg(test)]
pub const MAP_H: usize = WORLD_MAP_TEX_H;
#[cfg(test)]
const CAVE_STEP: usize = 4;

/// Row in `hud_canvas` carrying packed 3D-projected pins (`x=0..96`) + metadata (`x=96..98`).
pub const PIN_ROW_Y: usize = 950;
pub const CONE_ROW_Y: usize = 949;
pub const MAX_PROJECTED_PINS: usize = 16;

const SEARCH_BIOME_COUNT: usize = 9;
const SEARCH_BIOMES: [(BiomeId, &str, &str, u8); SEARCH_BIOME_COUNT] = [
    (BiomeId::Badlands, "KANYON", "CANYON", 27),
    (BiomeId::Volcanic, "VOLKAN", "VOLCANO", 30),
    (BiomeId::Tundra, "BUZUL", "SNOW", 32),
    (BiomeId::Desert, "COL", "DESERT", 26),
    (BiomeId::Jungle, "ORMAN+", "JUNGLE", 24),
    (BiomeId::TemperateForest, "ORMAN", "FOREST", 23),
    (BiomeId::Taiga, "TAYGA", "TAIGA", 22),
    (BiomeId::Swamp, "BATAKLIK", "SWAMP", 34),
    (BiomeId::Mediterranean, "AKDENIZ", "MEDITERRANEAN", 18),
];

#[derive(Clone, Copy, Debug)]
pub struct BiomeHit {
    pub biome_idx: u8,
    pub wx: f32,
    pub wz: f32,
    pub dist_km: f32,
    pub dir: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapClickAction {
    None,
    Handled,
    Teleport(Vec3),
    ApplyWorldGen(mirugeng_voxel::terrain_noise::WorldGenConfig),
}

type BiomeSearchResults = Vec<BiomeHit>;
type BiomeSearchMsg = (BiomeSearchResults, (f32, f32), u64, u64);

fn compass_dir_tr(dx: f32, dz: f32) -> &'static str {
    // -Z is North ("K"), +X is East ("D")
    let angle = dx.atan2(-dz);
    let oct = ((angle + std::f32::consts::PI / 8.0).rem_euclid(std::f32::consts::TAU)
        / (std::f32::consts::FRAC_PI_4)) as usize;
    const DIRS: [&str; 8] = ["K", "KD", "D", "GD", "G", "GB", "B", "KB"];
    DIRS[oct.min(7)]
}

fn search_nearest_biomes(origin_x: f32, origin_z: f32, seed: u64) -> BiomeSearchResults {
    let mut results: BiomeSearchResults = Vec::with_capacity(24);
    const RINGS: usize = 24;
    const ANGLES: usize = 72;
    let min_r = 140.0f32;
    let max_r = 20_000.0f32;
    let ratio = (max_r / min_r).powf(1.0 / (RINGS.saturating_sub(1)) as f32);

    let mut r = min_r;
    for _ring in 0..RINGS {
        for ai in 0..ANGLES {
            let theta = (ai as f32) * (std::f32::consts::TAU / ANGLES as f32);
            let wx = origin_x + theta.cos() * r;
            let wz = origin_z + theta.sin() * r;
            let h = sample_landscape_height_m(wx, wz, seed);
            if h <= LANDSCAPE_WATER_Y_M + 0.5 {
                continue;
            }
            let biome = sample_biome_at(wx, wz, seed);
            let Some(pos) = SEARCH_BIOMES.iter().position(|(b, _, _, _)| *b == biome) else {
                continue;
            };
            let bidx = pos as u8;
            let too_close = results.iter().any(|existing| {
                let d = (wx - existing.wx).hypot(wz - existing.wz);
                (existing.biome_idx == bidx && d < 420.0) || d < 220.0
            });
            if too_close {
                continue;
            }
            let dx = wx - origin_x;
            let dz = wz - origin_z;
            let dist_m = dx.hypot(dz);
            results.push(BiomeHit {
                biome_idx: bidx,
                wx,
                wz,
                dist_km: dist_m / 1000.0,
                dir: compass_dir_tr(dx, dz),
            });
            if results.len() >= 20 {
                break;
            }
        }
        if results.len() >= 20 {
            break;
        }
        r *= ratio;
    }
    results.sort_by(|a, b| a.dist_km.total_cmp(&b.dist_km));
    results.truncate(20);
    results
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapLayer {
    Sky,
    Surface,
    Underground,
}

impl MapLayer {
    pub fn id(self) -> u8 {
        match self {
            MapLayer::Sky => 0,
            MapLayer::Surface => 1,
            MapLayer::Underground => 2,
        }
    }

    #[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            MapLayer::Sky => MapLayer::Surface,
            MapLayer::Surface => MapLayer::Underground,
            MapLayer::Underground => MapLayer::Sky,
        }
    }

    #[allow(dead_code)]
    pub fn prev(self) -> Self {
        match self {
            MapLayer::Sky => MapLayer::Underground,
            MapLayer::Surface => MapLayer::Sky,
            MapLayer::Underground => MapLayer::Surface,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct MapPerfInfo {
    pub fps: f32,
}

#[cfg(test)]
#[inline]
fn pack_rgb(c: [f32; 3]) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

#[cfg(test)]
fn fill_block_rgba(buf: &mut [u8], x0: usize, y0: usize, size: usize, col: [u8; 4]) {
    let x1 = (x0 + size).min(MAP_W);
    let y1 = (y0 + size).min(MAP_H);
    for y in y0..y1 {
        let row = y * MAP_W;
        for x in x0..x1 {
            let i = (row + x) * 4;
            buf[i] = col[0];
            buf[i + 1] = col[1];
            buf[i + 2] = col[2];
            buf[i + 3] = col[3];
        }
    }
}

struct MapJob {
    gen: u64,
    #[allow(dead_code)]
    zoom_idx: usize,
    center_x: f32,
    center_z: f32,
    cave_y: f32,
    seed: u64,
}

struct MapResult {
    gen: u64,
    elapsed_ms: f32,
    rgba: Vec<u8>,
    cave_meshes: Vec<(ChunkKey, [f32; 3], f32, GreedyChunkMesh)>,
}

struct MapWorker {
    latest_gen: Arc<AtomicU64>,
    job_tx: mpsc::Sender<MapJob>,
    result_rx: mpsc::Receiver<MapResult>,
}

impl MapWorker {
    fn spawn() -> Self {
        let latest_gen = Arc::new(AtomicU64::new(0));
        let (job_tx, job_rx) = mpsc::channel::<MapJob>();
        let (result_tx, result_rx) = mpsc::channel::<MapResult>();
        let worker_gen = Arc::clone(&latest_gen);

        let _ = std::thread::Builder::new()
            .name("mirugeng_map_worker".into())
            .spawn(move || {
                while let Ok(mut job) = job_rx.recv() {
                    while let Ok(newer) = job_rx.try_recv() {
                        job = newer;
                    }
                    if job.gen != worker_gen.load(Ordering::Relaxed) {
                        continue;
                    }
                    let t0 = std::time::Instant::now();
                    let rgba = vec![0u8; WORLD_MAP_TEX_BYTES];
                    let cave_meshes = build_cave_shell_meshes(&job);
                    let elapsed_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    if job.gen == worker_gen.load(Ordering::Relaxed) {
                        let _ = result_tx.send(MapResult {
                            gen: job.gen,
                            elapsed_ms,
                            rgba,
                            cave_meshes,
                        });
                    }
                }
            });

        Self {
            latest_gen,
            job_tx,
            result_rx,
        }
    }
}

/// Generates true interior-only 3D cave surfaces (`8x8` tiles, `64m` each = `512x512m`)
/// over a clean `36m` vertical slice around `cave_y`.
/// By filling the full `0..34` padded chunk with real rock vs real `is_cave_air` + real
/// `sample_cave_interior_voxel` underground pools, `greedy_mesh_chunk` emits ONLY inward-facing
/// cave floor and wall surfaces (zero outer shell faces, zero tile-seam walls).
fn build_cave_shell_meshes(job: &MapJob) -> Vec<(ChunkKey, [f32; 3], f32, GreedyChunkMesh)> {
    const TILE_GRID: i32 = 8;
    const HALF_GRID: i32 = TILE_GRID / 2;
    const VOX_M: f32 = 2.0;
    const TILE_SPAN_M: f32 = GREEDY_CHUNK_SIZE as f32 * VOX_M; // 64.0 m
    const PS: usize = GREEDY_CHUNK_SIZE + 2; // 34

    let snap_x = (job.center_x / TILE_SPAN_M).round() * TILE_SPAN_M;
    let snap_z = (job.center_z / TILE_SPAN_M).round() * TILE_SPAN_M;
    let y_min = (job.cave_y - 24.0).max(-124.0);
    let y_max = (job.cave_y + 12.0).min(20.0);
    let y_base = y_min;
    let seed = job.seed;

    let mut coords = Vec::with_capacity((TILE_GRID * TILE_GRID) as usize);
    for tz in -HALF_GRID..HALF_GRID {
        for tx in -HALF_GRID..HALF_GRID {
            coords.push((tx, tz));
        }
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 6))
        .unwrap_or(2);
    let chunk_sz = coords.len().div_ceil(threads);
    let mut results = Vec::new();
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for slice in coords.chunks(chunk_sz) {
            handles.push(s.spawn(move || {
                let mut local = Vec::new();
                for &(tx, tz) in slice {
                    let ox = snap_x + tx as f32 * TILE_SPAN_M;
                    let oz = snap_z + tz as f32 * TILE_SPAN_M;
                    let mut padded = PaddedChunk::new_filled(material::STONE);
                    let mut any_cave_air = false;
                    for iz in 0..PS {
                        let wz = oz + (iz as f32 - 0.5) * VOX_M;
                        for ix in 0..PS {
                            let wx = ox + (ix as f32 - 0.5) * VOX_M;
                            let surf_h = sample_landscape_height_m(wx, wz, seed);
                            let deepslate_y = column_deepslate_y(wx, wz, seed);
                            for iy in 0..PS {
                                let wy = y_base + (iy as f32 - 0.5) * VOX_M;
                                if wy < y_min || wy > y_max {
                                    padded.set(ix, iy, iz, underground_rock_material_fast(wx, wy, wz, deepslate_y, seed));
                                    continue;
                                }
                                if is_cave_air(wx, wy, wz, surf_h, LANDSCAPE_WATER_Y_M, seed) {
                                    any_cave_air = true;
                                    let iv = sample_cave_interior_voxel(
                                        wx,
                                        wy,
                                        wz,
                                        surf_h,
                                        LANDSCAPE_WATER_Y_M,
                                        seed,
                                    );
                                    let m = if iv == material::WATER {
                                        material::WATER
                                    } else {
                                        material::AIR
                                    };
                                    padded.set(ix, iy, iz, m);
                                } else {
                                    padded.set(
                                        ix,
                                        iy,
                                        iz,
                                        underground_rock_material_fast(wx, wy, wz, deepslate_y, seed),
                                    );
                                }
                            }
                        }
                    }
                    if !any_cave_air {
                        continue;
                    }
                    let mesh = greedy_mesh_chunk(&padded, y_base, VOX_M);
                    if !mesh.is_empty() {
                        local.push(((0u8, -960_000 + tx, 0i32, tz), [ox, y_base, oz], VOX_M, mesh));
                    }
                }
                local
            }));
        }
        for h in handles {
            if let Ok(mut v) = h.join() {
                results.append(&mut v);
            }
        }
    });
    results
}

#[cfg(test)]
fn render_underground_into(out: &mut [u8], job: &MapJob) {
    let m_per_px =
        WorldMapState::ZOOM_M_PER_PX[job.zoom_idx.min(WorldMapState::ZOOM_M_PER_PX.len() - 1)];
    let half_w = (MAP_W as f32) * 0.5;
    let half_h = (MAP_H as f32) * 0.5;
    let cw = MAP_W / CAVE_STEP;
    let ch = MAP_H / CAVE_STEP;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);
    let mut open = vec![false; cw * ch];
    let rows_per_t = ch.div_ceil(threads);
    std::thread::scope(|s| {
        for (ti, chunk) in open.chunks_mut(rows_per_t * cw).enumerate() {
            let gz0 = ti * rows_per_t;
            s.spawn(move || {
                let hc = chunk.len() / cw;
                for lz in 0..hc {
                    let py = ((gz0 + lz) * CAVE_STEP) as f32 + 2.0;
                    let wz = job.center_z + (py - half_h) * m_per_px;
                    let row = lz * cw;
                    for gx in 0..cw {
                        let px = (gx * CAVE_STEP) as f32 + 2.0;
                        let wx = job.center_x + (px - half_w) * m_per_px;
                        let surf_h = sample_landscape_height_m(wx, wz, job.seed);
                        chunk[row + gx] = is_cave_air(
                            wx,
                            job.cave_y,
                            wz,
                            surf_h,
                            LANDSCAPE_WATER_Y_M,
                            job.seed,
                        );
                    }
                }
            });
        }
    });

    let is_pool = (job.cave_y <= -46.0 && job.cave_y >= -56.0)
        || (job.cave_y <= -20.0 && job.cave_y >= -24.0);
    let rock_col = pack_rgb([0.07, 0.08, 0.11]);
    let open_col = pack_rgb(if is_pool {
        [0.14, 0.62, 0.78]
    } else {
        [0.34, 0.37, 0.44]
    });
    let edge_col = pack_rgb([0.52, 0.56, 0.65]);
    for gz in 0..ch {
        for gx in 0..cw {
            let is_open = open[gz * cw + gx];
            let col = if is_open {
                let near_wall = gz == 0
                    || gx == 0
                    || !open[(gz - 1) * cw + gx]
                    || !open[gz * cw + (gx - 1)];
                if near_wall && !is_pool {
                    edge_col
                } else {
                    open_col
                }
            } else {
                rock_col
            };
            fill_block_rgba(out, gx * CAVE_STEP, gz * CAVE_STEP, CAVE_STEP, col);
        }
    }
}

pub struct WorldMapState {
    pub open: bool,
    pub layer: MapLayer,
    pub zoom_idx: usize,
    pub pan_offset: (f32, f32),
    pub cave_slice_y: f32,
    cur_cave_slice_y: f32,
    layer_anim_t: f32,
    pub cave_layer_idx: usize,
    // 3D aerial camera state
    pub target_altitude: f32,
    pub yaw_rad: f32,
    cur_yaw_rad: f32,
    pub target_pitch_rad: f32,
    cur_cam_pos: Vec3,
    cur_pitch_rad: f32,
    cam_initialized: bool,
    pub last_cam_pos: Vec3,
    pub last_vp: Mat4,
    // Mouse drag / rotate state
    pub dragging: bool,
    drag_last_cursor: (f32, f32),
    pub rotating: bool,
    rot_last_cursor: (f32, f32),
    // Exploration progress & 3-state Fog of War (explored=R, seen=G)
    explored_cells: HashSet<(i32, i32)>,
    seen_cells: HashSet<(i32, i32)>,
    pub fog_of_war_enabled: bool,
    fow_origin: (f32, f32),
    fow_dirty: bool,
    // Biome search, layers panel & smooth glide
    pub biome_panel_open: bool,
    pub layers_panel_open: bool,
    pub biome_search_query: String,
    pub biome_search_focused: bool,
    pub biome_scroll: usize,
    pub world_settings_tab: bool,
    pub player_view_stream_debug: bool,
    biome_hits: BiomeSearchResults,
    biome_search_origin: Option<(f32, f32)>,
    biome_search_seed: u64,
    biome_search_cfg_bits: u64,
    biome_search_rx: Option<mpsc::Receiver<BiomeSearchMsg>>,
    glide_target: Option<(f32, f32)>,
    // Underground async worker state
    rgba: Vec<u8>,
    last_seed: u64,
    last_zoom_idx: usize,
    last_center_snap: (i32, i32),
    last_cave_y: i32,
    pending_gen: u64,
    completed_gen: u64,
    rgba_dirty: bool,
    pub last_pass2_ms: f32,
    pub pending_cave_meshes: Option<Vec<(ChunkKey, [f32; 3], f32, GreedyChunkMesh)>>,
    pub uploaded_cave_keys: Vec<ChunkKey>,
    worker: Option<MapWorker>,
}

impl Default for WorldMapState {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldMapState {
    pub const ZOOM_M_PER_PX: [f32; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
    const DEFAULT_PITCH_RAD: f32 = -0.80; // ~ -46 deg oblique aerial view

    pub const CAVE_LAYERS: [(&'static str, f32); 4] = [
        ("UST", -10.0),
        ("ORTA", -46.0),
        ("DERIN", -82.0),
        ("DIP", -114.0),
    ];

    pub fn new() -> Self {
        Self {
            open: false,
            layer: MapLayer::Surface,
            zoom_idx: 1,
            pan_offset: (0.0, 0.0),
            cave_slice_y: Self::CAVE_LAYERS[1].1,
            cur_cave_slice_y: Self::CAVE_LAYERS[1].1,
            layer_anim_t: 0.0,
            cave_layer_idx: 1,
            target_altitude: 165.0,
            yaw_rad: 0.0,
            cur_yaw_rad: 0.0,
            target_pitch_rad: Self::DEFAULT_PITCH_RAD,
            cur_cam_pos: Vec3::ZERO,
            cur_pitch_rad: Self::DEFAULT_PITCH_RAD,
            cam_initialized: false,
            last_cam_pos: Vec3::ZERO,
            last_vp: Mat4::IDENTITY,
            dragging: false,
            drag_last_cursor: (0.0, 0.0),
            rotating: false,
            rot_last_cursor: (0.0, 0.0),
            explored_cells: HashSet::new(),
            seen_cells: HashSet::new(),
            fog_of_war_enabled: true,
            fow_origin: (0.0, 0.0),
            fow_dirty: true,
            biome_panel_open: true,
            layers_panel_open: true,
            biome_search_query: String::new(),
            biome_search_focused: false,
            biome_scroll: 0,
            world_settings_tab: false,
            player_view_stream_debug: false,
            biome_hits: Vec::new(),
            biome_search_origin: None,
            biome_search_seed: u64::MAX,
            biome_search_cfg_bits: u64::MAX,
            biome_search_rx: None,
            glide_target: None,
            rgba: vec![0u8; WORLD_MAP_TEX_BYTES],
            last_seed: u64::MAX,
            last_zoom_idx: usize::MAX,
            last_center_snap: (i32::MAX, i32::MAX),
            last_cave_y: i32::MAX,
            pending_gen: 0,
            completed_gen: 0,
            rgba_dirty: false,
            last_pass2_ms: 0.0,
            pending_cave_meshes: None,
            uploaded_cave_keys: Vec::new(),
            worker: None,
        }
    }

    #[inline]
    pub fn is_3d_camera_active(&self) -> bool {
        self.open
    }

    #[inline]
    pub fn rgba_bytes(&self) -> &[u8] {
        &self.rgba
    }

    #[inline]
    pub fn take_rgba_dirty(&mut self) -> bool {
        let d = self.rgba_dirty;
        self.rgba_dirty = false;
        d
    }

    pub fn mark_explored(&mut self, pos: Vec3) {
        let cx = (pos.x / 64.0).floor() as i32;
        let cz = (pos.z / 64.0).floor() as i32;
        let mut added = false;
        for dz in -2..=2 {
            for dx in -2..=2 {
                if self.explored_cells.insert((cx + dx, cz + dz)) {
                    added = true;
                }
                if self.seen_cells.insert((cx + dx, cz + dz)) {
                    added = true;
                }
            }
        }
        if added {
            self.fow_dirty = true;
        }
    }

    pub fn mark_seen_cone(&mut self, pos: Vec3, fwd_xz: (f32, f32)) {
        let flen = (fwd_xz.0 * fwd_xz.0 + fwd_xz.1 * fwd_xz.1).sqrt();
        if flen < 1e-4 {
            return;
        }
        let fx = fwd_xz.0 / flen;
        let fz = fwd_xz.1 / flen;
        let cx = (pos.x / 64.0).floor() as i32;
        let cz = (pos.z / 64.0).floor() as i32;
        let mut added = false;
        for dz in -10..=10 {
            for dx in -10..=10 {
                let d2 = dx * dx + dz * dz;
                if d2 > 100 {
                    continue;
                }
                let in_near = d2 <= 9;
                let in_cone = if d2 > 0 {
                    let dl = (d2 as f32).sqrt();
                    ((dx as f32 * fx + dz as f32 * fz) / dl) >= 0.55
                } else {
                    true
                };
                if in_near || in_cone {
                    if self.seen_cells.insert((cx + dx, cz + dz)) {
                        added = true;
                    }
                }
            }
        }
        if added {
            self.fow_dirty = true;
        }
    }

    pub fn rebuild_fow_mask(&mut self, center_x: f32, center_z: f32) {
        const FOW_SPAN_M: f32 = 4096.0;
        let half = FOW_SPAN_M * 0.5;
        let ox = center_x - half;
        let oz = center_z - half;
        self.fow_origin = (ox, oz);

        // Clear R (visited) and G (seen) channels.
        for px in self.rgba.chunks_exact_mut(4) {
            px[0] = 0;
            px[1] = 0;
            px[3] = 255;
        }
        let cell_px_x = (64.0 / FOW_SPAN_M) * WORLD_MAP_TEX_W as f32;
        let cell_px_z = (64.0 / FOW_SPAN_M) * WORLD_MAP_TEX_H as f32;
        let stamp_cells = |rgba: &mut [u8],
                           cells: &HashSet<(i32, i32)>,
                           channel: usize,
                           rad_mult: f32| {
            let rad_x = (cell_px_x * rad_mult).ceil() as i32;
            let rad_z = (cell_px_z * rad_mult).ceil() as i32;
            for &(cx, cz) in cells {
                let wx = (cx as f32 + 0.5) * 64.0;
                let wz = (cz as f32 + 0.5) * 64.0;
                let fx = (wx - ox) / FOW_SPAN_M;
                let fz = (wz - oz) / FOW_SPAN_M;
                if !(-0.05..=1.05).contains(&fx) || !(-0.05..=1.05).contains(&fz) {
                    continue;
                }
                let pcx = (fx * WORLD_MAP_TEX_W as f32) as i32;
                let pcz = (fz * WORLD_MAP_TEX_H as f32) as i32;
                for dz in -rad_z..=rad_z {
                    let py = pcz + dz;
                    if py < 0 || py >= WORLD_MAP_TEX_H as i32 {
                        continue;
                    }
                    let ny = dz as f32 / rad_z.max(1) as f32;
                    for dx in -rad_x..=rad_x {
                        let px = pcx + dx;
                        if px < 0 || px >= WORLD_MAP_TEX_W as i32 {
                            continue;
                        }
                        let nx = dx as f32 / rad_x.max(1) as f32;
                        let d2 = nx * nx + ny * ny;
                        if d2 <= 1.0 {
                            let t = (1.0 - d2).clamp(0.0, 1.0);
                            let v = (t * t * 255.0) as u8;
                            let idx = (py as usize * WORLD_MAP_TEX_W + px as usize) * 4 + channel;
                            if v > rgba[idx] {
                                rgba[idx] = v;
                            }
                        }
                    }
                }
            }
        };
        stamp_cells(&mut self.rgba, &self.explored_cells, 0, 1.85);
        stamp_cells(&mut self.rgba, &self.seen_cells, 1, 2.25);
        self.rgba_dirty = true;
        self.fow_dirty = false;
    }

    pub fn explored_percent(&self) -> u32 {
        let count = self.explored_cells.len() as f32;
        // Smooth asymptotic exploration percentage capped at 100%
        ((count / 240.0) * 100.0).clamp(1.0, 100.0).round() as u32
    }

    pub fn target_world_pos(&self, player_pos: Vec3, seed: u64) -> Vec3 {
        let tx = player_pos.x + self.pan_offset.0;
        let tz = player_pos.z + self.pan_offset.1;
        let gy = sample_landscape_height_m(tx, tz, seed).max(LANDSCAPE_WATER_Y_M);
        Vec3::new(tx, gy + 1.0, tz)
    }

    pub fn glide_target_world_pos(&self, player_pos: Vec3, seed: u64) -> Option<Vec3> {
        let (gx, gz) = self.glide_target?;
        let wx = player_pos.x + gx;
        let wz = player_pos.z + gz;
        let gy = sample_landscape_height_m(wx, wz, seed).max(LANDSCAPE_WATER_Y_M);
        Some(Vec3::new(wx, gy + 1.0, wz))
    }

    pub fn camera_pose(&mut self, player_pos: Vec3, seed: u64, dt: f32) -> (Vec3, f32) {
        if let Some((gx, gz)) = self.glide_target {
            let dx = gx - self.pan_offset.0;
            let dz = gz - self.pan_offset.1;
            if dx * dx + dz * dz <= 4.0 {
                self.pan_offset = (gx, gz);
                self.glide_target = None;
            } else {
                let g_alpha = (1.0 - (-dt * 3.8).exp()).clamp(0.02, 0.35);
                self.pan_offset.0 += dx * g_alpha;
                self.pan_offset.1 += dz * g_alpha;
            }
            self.last_center_snap = (i32::MAX, i32::MAX);
        }
        let tx = player_pos.x + self.pan_offset.0;
        let tz = player_pos.z + self.pan_offset.1;
        let gy = sample_landscape_height_m(tx, tz, seed).max(LANDSCAPE_WATER_Y_M);
        let alt = match self.layer {
            MapLayer::Sky => self.target_altitude.clamp(160.0, 3600.0),
            MapLayer::Underground => self.target_altitude.clamp(70.0, 1400.0),
            MapLayer::Surface => self.target_altitude.clamp(75.0, 3200.0),
        };
        let target_pitch = self.target_pitch_rad.clamp(-1.45, -0.35);
        let back_dist = alt / (-target_pitch).tan();
        let base_y = match self.layer {
            MapLayer::Sky => 330.0,
            MapLayer::Underground => self.cave_slice_y,
            MapLayer::Surface => gy,
        };
        let target_pos = Vec3::new(
            tx + self.yaw_rad.sin() * back_dist,
            base_y + alt,
            tz + self.yaw_rad.cos() * back_dist,
        );

        if !self.cam_initialized {
            self.cur_cam_pos = target_pos;
            self.cur_pitch_rad = target_pitch;
            self.cur_yaw_rad = self.yaw_rad;
            self.cur_cave_slice_y = self.cave_slice_y;
            self.cam_initialized = true;
        } else {
            self.layer_anim_t = (self.layer_anim_t - dt).max(0.0);
            let rate = if self.layer_anim_t > 0.0 { 4.8 } else { 10.0 };
            let alpha = (1.0 - (-dt * rate).exp()).clamp(0.03, 1.0);
            self.cur_cam_pos = self.cur_cam_pos.lerp(target_pos, alpha);
            self.cur_pitch_rad += (target_pitch - self.cur_pitch_rad) * alpha;
            self.cur_yaw_rad += (self.yaw_rad - self.cur_yaw_rad) * alpha;
            self.cur_cave_slice_y += (self.cave_slice_y - self.cur_cave_slice_y) * alpha;
        }
        (self.cur_cam_pos, self.cur_pitch_rad)
    }

    #[inline]
    pub fn cur_cave_clip_y(&self) -> f32 {
        self.cur_cave_slice_y + 16.0
    }

    #[inline]
    pub fn cur_yaw_rad(&self) -> f32 {
        self.cur_yaw_rad
    }

    #[inline]
    pub fn cur_pitch_rad(&self) -> f32 {
        self.cur_pitch_rad
    }

    pub fn is_world_pos_seen(&self, wx: f32, wz: f32) -> bool {
        let cx = (wx / 64.0).floor() as i32;
        let cz = (wz / 64.0).floor() as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if self.seen_cells.contains(&(cx + dx, cz + dz)) {
                    return true;
                }
            }
        }
        false
    }

    pub fn is_world_pos_explored(&self, wx: f32, wz: f32) -> bool {
        let cx = (wx / 64.0).floor() as i32;
        let cz = (wz / 64.0).floor() as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if self.explored_cells.contains(&(cx + dx, cz + dz)) {
                    return true;
                }
            }
        }
        false
    }

    #[allow(dead_code)]
    pub fn step_cave_layer(&mut self, delta: i32) {
        let next = (self.cave_layer_idx as i32 + delta).clamp(0, Self::CAVE_LAYERS.len() as i32 - 1) as usize;
        self.cave_layer_idx = next;
        self.cave_slice_y = Self::CAVE_LAYERS[next].1;
        self.layer_anim_t = 0.75;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn adjust_altitude(&mut self, delta_m: f32) {
        let (lo, hi) = match self.layer {
            MapLayer::Sky => (160.0, 3600.0),
            MapLayer::Underground => (70.0, 1400.0),
            MapLayer::Surface => (75.0, 3200.0),
        };
        self.target_altitude = (self.target_altitude + delta_m).clamp(lo, hi);
    }

    pub fn map_view_proj_yaw(aspect: f32, yaw_rad: f32, pitch_rad: f32) -> (Mat4, Mat4) {
        let fwd = Vec3::new(
            -yaw_rad.sin() * pitch_rad.cos(),
            pitch_rad.sin(),
            -yaw_rad.cos() * pitch_rad.cos(),
        )
        .normalize();
        let view = Mat4::look_to_rh(Vec3::ZERO, fwd, Vec3::Y);
        let mut proj = Mat4::perspective_rh(55.0f32.to_radians(), aspect.max(0.1), 1.5, 18_000.0);
        proj.y_axis.y *= -1.0; // Vulkan NDC Y-down
        let vp = proj * view;
        (vp, vp.inverse())
    }

    #[cfg(test)]
    pub fn map_view_proj(aspect: f32, pitch_rad: f32) -> (Mat4, Mat4) {
        Self::map_view_proj_yaw(aspect, 0.0, pitch_rad)
    }

    pub fn zoom_3d(&mut self, zoom_in: bool) {
        let factor = if zoom_in { 0.84 } else { 1.19 };
        let (lo, hi) = if self.layer == MapLayer::Sky {
            (160.0, 3600.0)
        } else {
            (75.0, 3200.0)
        };
        self.target_altitude = (self.target_altitude * factor).clamp(lo, hi);
    }

    pub fn begin_drag(&mut self, cx: f32, cy: f32) {
        self.glide_target = None;
        self.dragging = true;
        self.drag_last_cursor = (cx, cy);
    }

    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    pub fn begin_rotate(&mut self, cx: f32, cy: f32) {
        self.rotating = true;
        self.rot_last_cursor = (cx, cy);
    }

    pub fn end_rotate(&mut self) {
        self.rotating = false;
    }

    pub fn drag_rotate(&mut self, cx: f32, cy: f32) {
        if !self.rotating {
            return;
        }
        let dx = (cx - self.rot_last_cursor.0).clamp(-60.0, 60.0);
        let dy = (cy - self.rot_last_cursor.1).clamp(-60.0, 60.0);
        self.rot_last_cursor = (cx, cy);
        self.yaw_rad -= dx * 0.0042;
        self.target_pitch_rad = (self.target_pitch_rad - dy * 0.0036).clamp(-1.45, -0.35);
    }

    pub fn drag_pan(&mut self, cx: f32, cy: f32, win_h: f32) {
        if !self.dragging {
            return;
        }
        let dx = cx - self.drag_last_cursor.0;
        let dy = cy - self.drag_last_cursor.1;
        self.drag_last_cursor = (cx, cy);
        let scale = (self.target_altitude / win_h.max(1.0)) * 1.45;
        let cyaw = self.cur_yaw_rad.cos();
        let syaw = self.cur_yaw_rad.sin();
        self.pan_offset.0 -= (dx * cyaw + dy * syaw) * scale;
        self.pan_offset.1 -= (-dx * syaw + dy * cyaw) * scale;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    fn ensure_worker(&mut self) -> &MapWorker {
        if self.worker.is_none() {
            self.worker = Some(MapWorker::spawn());
        }
        self.worker.as_ref().unwrap()
    }

    pub fn poll_worker(&mut self) -> bool {
        let Some(worker) = self.worker.as_ref() else {
            return false;
        };
        let mut latest: Option<MapResult> = None;
        while let Ok(res) = worker.result_rx.try_recv() {
            latest = Some(res);
        }
        if let Some(res) = latest {
            self.rgba = res.rgba;
            self.last_pass2_ms = res.elapsed_ms;
            if res.gen >= self.completed_gen {
                self.completed_gen = res.gen;
            }
            self.pending_cave_meshes = Some(res.cave_meshes);
            self.rgba_dirty = true;
            true
        } else {
            false
        }
    }

    fn request_underground_rebuild(&mut self, center_x: f32, center_z: f32, seed: u64) {
        let next_gen = self.pending_gen.wrapping_add(1).max(1);
        self.pending_gen = next_gen;
        let job = MapJob {
            gen: next_gen,
            zoom_idx: self.zoom_idx,
            center_x,
            center_z,
            cave_y: self.cave_slice_y,
            seed,
        };
        let worker = self.ensure_worker();
        worker.latest_gen.store(next_gen, Ordering::Relaxed);
        let _ = worker.job_tx.send(job);

        self.last_seed = seed;
        self.last_zoom_idx = self.zoom_idx;
        self.last_center_snap = ((center_x / 64.0).round() as i32, (center_z / 64.0).round() as i32);
        self.last_cave_y = self.cave_slice_y.round() as i32;
    }

    pub fn open_auto(&mut self, player_pos: Vec3, underground: bool) {
        self.open = true;
        self.pan_offset = (0.0, 0.0);
        self.dragging = false;
        self.rotating = false;
        self.mark_explored(player_pos);
        if player_pos.y > 175.0 {
            self.layer = MapLayer::Sky;
            self.target_altitude = 260.0;
        } else if underground {
            self.layer = MapLayer::Underground;
            self.cave_slice_y = player_pos.y.clamp(-118.0, -8.0);
        } else {
            self.layer = MapLayer::Surface;
            self.target_altitude = 165.0;
        }
        self.cam_initialized = false;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn active_layer_row(&self) -> u8 {
        match self.layer {
            MapLayer::Sky => 0,
            MapLayer::Surface => 1,
            MapLayer::Underground => 2 + self.cave_layer_idx.min(Self::CAVE_LAYERS.len() - 1) as u8,
        }
    }

    pub fn select_layer_row(&mut self, row: u8) {
        match row {
            0 => self.set_layer(MapLayer::Sky),
            1 => self.set_layer(MapLayer::Surface),
            r => {
                let idx = (r.saturating_sub(2) as usize).min(Self::CAVE_LAYERS.len() - 1);
                self.set_layer(MapLayer::Underground);
                self.cave_layer_idx = idx;
                self.cave_slice_y = Self::CAVE_LAYERS[idx].1;
                self.layer_anim_t = 0.75;
                self.last_center_snap = (i32::MAX, i32::MAX);
            }
        }
    }

    pub fn step_layer_row(&mut self, delta: i32) {
        let next = (self.active_layer_row() as i32 + delta).clamp(0, 5) as u8;
        self.select_layer_row(next);
    }

    pub fn filtered_biome_hits(&self) -> Vec<BiomeHit> {
        let q = self.biome_search_query.trim().to_ascii_uppercase();
        self.biome_hits
            .iter()
            .copied()
            .filter(|h| {
                if self.fog_of_war_enabled && !self.is_world_pos_seen(h.wx, h.wz) {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                let (_, tr, en, _) =
                    SEARCH_BIOMES[(h.biome_idx as usize).min(SEARCH_BIOME_COUNT - 1)];
                tr.contains(&q) || en.contains(&q) || h.dir.contains(&q)
            })
            .collect()
    }

    pub fn scroll_biome_list(&mut self, delta_lines: i32) {
        let max_scroll = self.filtered_biome_hits().len().saturating_sub(12);
        let next = (self.biome_scroll as i32 + delta_lines).clamp(0, max_scroll as i32) as usize;
        self.biome_scroll = next;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.dragging = false;
        self.rotating = false;
        self.biome_search_focused = false;
        self.player_view_stream_debug = false;
    }

    pub fn set_layer(&mut self, layer: MapLayer) {
        if self.layer != layer {
            self.layer = layer;
            self.dragging = false;
            self.biome_search_focused = false;
            if layer == MapLayer::Sky {
                self.target_altitude = self.target_altitude.clamp(220.0, 3600.0);
            } else if layer == MapLayer::Surface {
                self.target_altitude = self.target_altitude.clamp(75.0, 3200.0);
            }
            self.layer_anim_t = 0.75;
            self.last_center_snap = (i32::MAX, i32::MAX);
        }
    }

    pub fn zoom_in(&mut self) -> bool {
        if self.is_3d_camera_active() {
            self.zoom_3d(true);
            return true;
        }
        if self.zoom_idx > 0 {
            self.zoom_idx -= 1;
            self.last_center_snap = (i32::MAX, i32::MAX);
            true
        } else {
            false
        }
    }

    pub fn zoom_out(&mut self) -> bool {
        if self.is_3d_camera_active() {
            self.zoom_3d(false);
            return true;
        }
        if self.zoom_idx + 1 < Self::ZOOM_M_PER_PX.len() {
            self.zoom_idx += 1;
            self.last_center_snap = (i32::MAX, i32::MAX);
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub fn pan(&mut self, dx_cells: f32, dz_cells: f32) {
        let step = if self.is_3d_camera_active() {
            (self.target_altitude * 0.35).max(32.0)
        } else {
            let m_per_px = Self::ZOOM_M_PER_PX[self.zoom_idx.min(Self::ZOOM_M_PER_PX.len() - 1)];
            m_per_px * 72.0
        };
        let cyaw = self.cur_yaw_rad.cos();
        let syaw = self.cur_yaw_rad.sin();
        let wx = dx_cells * cyaw + dz_cells * syaw;
        let wz = -dx_cells * syaw + dz_cells * cyaw;
        self.pan_offset.0 += wx * step;
        self.pan_offset.1 += wz * step;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn pan_continuous(&mut self, dir_x: f32, dir_z: f32, dt: f32, boost: bool) {
        let len = (dir_x * dir_x + dir_z * dir_z).sqrt();
        if len < 0.001 {
            return;
        }
        let nx = dir_x / len;
        let nz = dir_z / len;
        let cyaw = self.cur_yaw_rad.cos();
        let syaw = self.cur_yaw_rad.sin();
        let wx = nx * cyaw + nz * syaw;
        let wz = -nx * syaw + nz * cyaw;
        let mult = if boost { 2.0 } else { 1.0 };
        let speed = if self.is_3d_camera_active() {
            (self.target_altitude * 1.15).max(85.0) * mult
        } else {
            let m_per_px = Self::ZOOM_M_PER_PX[self.zoom_idx.min(Self::ZOOM_M_PER_PX.len() - 1)];
            m_per_px * 260.0 * mult
        };
        self.glide_target = None;
        self.pan_offset.0 += wx * speed * dt;
        self.pan_offset.1 += wz * speed * dt;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn reset_camera_view(&mut self) {
        self.reset_pan();
        self.yaw_rad = 0.0;
        self.target_pitch_rad = Self::DEFAULT_PITCH_RAD;
    }

    pub fn reset_pan(&mut self) {
        self.glide_target = None;
        self.pan_offset = (0.0, 0.0);
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn fly_to_world_pos(&mut self, wx: f32, wz: f32, player_pos: Vec3) {
        self.glide_target = Some((wx - player_pos.x, wz - player_pos.z));
        if self.layer == MapLayer::Underground {
            self.layer = MapLayer::Surface;
            self.target_altitude = self.target_altitude.clamp(75.0, 320.0);
        }
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    fn poll_biome_search(&mut self) {
        let Some(rx) = self.biome_search_rx.as_ref() else {
            return;
        };
        let mut latest: Option<BiomeSearchMsg> = None;
        while let Ok(msg) = rx.try_recv() {
            latest = Some(msg);
        }
        if let Some((hits, origin, seed, cfg_bits)) = latest {
            self.biome_hits = hits;
            self.biome_search_origin = Some(origin);
            self.biome_search_seed = seed;
            self.biome_search_cfg_bits = cfg_bits;
            self.biome_search_rx = None;
        }
    }

    pub fn force_biome_search(&mut self, origin_x: f32, origin_z: f32, seed: u64) {
        let cfg_bits = active_world_gen_config().pack();
        let (tx, rx) = mpsc::channel::<BiomeSearchMsg>();
        self.biome_search_origin = Some((origin_x, origin_z));
        self.biome_search_seed = seed;
        self.biome_search_cfg_bits = cfg_bits;
        self.biome_search_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("mirugeng_biome_search".into())
            .spawn(move || {
                let hits = search_nearest_biomes(origin_x, origin_z, seed);
                let _ = tx.send((hits, (origin_x, origin_z), seed, cfg_bits));
            });
    }

    fn ensure_biome_search(&mut self, origin_x: f32, origin_z: f32, seed: u64) {
        self.poll_biome_search();
        if self.biome_search_rx.is_some() {
            return;
        }
        let cfg_bits = active_world_gen_config().pack();
        let needs_refresh = match self.biome_search_origin {
            None => true,
            Some((ox, oz)) => {
                self.biome_search_seed != seed
                    || self.biome_search_cfg_bits != cfg_bits
                    || (origin_x - ox).hypot(origin_z - oz) > 600.0
            }
        };
        if needs_refresh {
            self.force_biome_search(origin_x, origin_z, seed);
        }
    }

    pub fn screen_to_world_ground(
        &self,
        px: f32,
        py: f32,
        win_w: f32,
        win_h: f32,
        seed: u64,
    ) -> Option<Vec3> {
        let w = win_w.max(1.0);
        let h = win_h.max(1.0);
        let ndc_x = (px / w) * 2.0 - 1.0;
        let ndc_y = (py / h) * 2.0 - 1.0;
        let inv_vp = self.last_vp.inverse();
        let p_near = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let p_far = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        if p_near.w.abs() < 1e-5 || p_far.w.abs() < 1e-5 {
            return None;
        }
        let dir = (p_far.truncate() / p_far.w - p_near.truncate() / p_near.w).normalize_or_zero();
        if dir.length_squared() < 0.5 {
            return None;
        }
        let cam = self.last_cam_pos;
        let mut t_prev = 0.0f32;
        let mut t = 12.0f32;
        while t <= 14_000.0 {
            let p = cam + dir * t;
            let gh = sample_landscape_height_m(p.x, p.z, seed).max(LANDSCAPE_WATER_Y_M);
            if p.y <= gh {
                let mut lo = t_prev;
                let mut hi = t;
                let mut best = Vec3::new(p.x, gh, p.z);
                for _ in 0..6 {
                    let mid = 0.5 * (lo + hi);
                    let pm = cam + dir * mid;
                    let ghm = sample_landscape_height_m(pm.x, pm.z, seed).max(LANDSCAPE_WATER_Y_M);
                    if pm.y <= ghm {
                        hi = mid;
                        best = Vec3::new(pm.x, ghm, pm.z);
                    } else {
                        lo = mid;
                    }
                }
                return Some(best + Vec3::Y * 2.0);
            }
            t_prev = t;
            t += (t * 0.05).clamp(16.0, 120.0);
        }
        None
    }

    pub fn screen_to_world_hover(
        &self,
        px: f32,
        py: f32,
        win_w: f32,
        win_h: f32,
        seed: u64,
    ) -> Option<Vec3> {
        if self.layer == MapLayer::Surface {
            return self
                .screen_to_world_ground(px, py, win_w, win_h, seed)
                .map(|p| p - Vec3::Y * 2.0);
        }
        let w = win_w.max(1.0);
        let h = win_h.max(1.0);
        let ndc_x = (px / w) * 2.0 - 1.0;
        let ndc_y = (py / h) * 2.0 - 1.0;
        let inv_vp = self.last_vp.inverse();
        let p_near = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let p_far = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        if p_near.w.abs() < 1e-5 || p_far.w.abs() < 1e-5 {
            return None;
        }
        let dir = (p_far.truncate() / p_far.w - p_near.truncate() / p_near.w).normalize_or_zero();
        if dir.y >= -0.01 {
            return None;
        }
        let plane_y = match self.layer {
            MapLayer::Sky => 330.0,
            MapLayer::Underground => self.cur_cave_slice_y,
            MapLayer::Surface => LANDSCAPE_WATER_Y_M,
        };
        let cam = self.last_cam_pos;
        let t = (plane_y - cam.y) / dir.y;
        if t > 0.0 && t <= 16_000.0 {
            Some(cam + dir * t)
        } else {
            None
        }
    }

    pub fn handle_map_click(
        &mut self,
        px: f32,
        py: f32,
        right_click: bool,
        player_pos: Vec3,
        seed: u64,
        win_w: f32,
        win_h: f32,
    ) -> MapClickAction {
        // Right-center KATMANLAR panel (active in ALL 3 layers)
        if self.layers_panel_open {
            let x0 = win_w - 268.0;
            let y0 = win_h * 0.5 - 150.0;
            if px >= x0 && px <= x0 + 248.0 && py >= y0 && py <= y0 + 300.0 {
                self.biome_search_focused = false;
                if !right_click {
                    let lx = px - x0;
                    let ly = py - y0;
                    if lx >= 210.0 && ly <= 34.0 {
                        self.layers_panel_open = false;
                        return MapClickAction::Handled;
                    }
                    for i in 0..6u8 {
                        let ry = 36.0 + (i as f32) * 36.0;
                        if ly >= ry && ly <= ry + 32.0 {
                            self.select_layer_row(i);
                            return MapClickAction::Handled;
                        }
                    }
                    if (258.0..=290.0).contains(&ly) {
                        if (174.0..=202.0).contains(&lx) {
                            self.step_layer_row(-1);
                            return MapClickAction::Handled;
                        }
                        if (208.0..=236.0).contains(&lx) {
                            self.step_layer_row(1);
                            return MapClickAction::Handled;
                        }
                    }
                }
                return MapClickAction::Handled;
            }
        } else if !right_click
            && px >= win_w - 140.0
            && px <= win_w - 20.0
            && py >= win_h * 0.5 - 16.0
            && py <= win_h * 0.5 + 16.0
        {
            self.layers_panel_open = true;
            return MapClickAction::Handled;
        }

        // Left BOLGELER panel (ONLY in Surface mode)
        if self.layer == MapLayer::Surface {
            if self.biome_panel_open {
                if (20.0..=340.0).contains(&px) && (20.0..=520.0).contains(&py) {
                    let lx = px - 20.0;
                    let ly = py - 20.0;
                    if !right_click && ly <= 32.0 {
                        self.biome_search_focused = false;
                        if (290.0..=314.0).contains(&lx) {
                            self.biome_panel_open = false;
                            return MapClickAction::Handled;
                        }
                        if (172.0..=222.0).contains(&lx) {
                            self.world_settings_tab = !self.world_settings_tab;
                            return MapClickAction::Handled;
                        }
                        if (228.0..=274.0).contains(&lx) {
                            if self.world_settings_tab {
                                return MapClickAction::ApplyWorldGen(
                                    mirugeng_voxel::terrain_noise::WorldGenConfig::default(),
                                );
                            } else {
                                let cx = player_pos.x + self.pan_offset.0;
                                let cz = player_pos.z + self.pan_offset.1;
                                self.biome_scroll = 0;
                                self.force_biome_search(cx, cz, seed);
                                return MapClickAction::Handled;
                            }
                        }
                    }
                    if self.world_settings_tab && !right_click {
                        self.biome_search_focused = false;
                        let mut cfg = active_world_gen_config();
                        if (36.0..=58.0).contains(&ly) {
                            cfg.sea_idx = (cfg.sea_idx + 1)
                                % mirugeng_voxel::terrain_noise::WorldGenConfig::SEA_COUNT;
                            return MapClickAction::ApplyWorldGen(cfg);
                        }
                        if (60.0..=82.0).contains(&ly) {
                            cfg.mountain_idx = (cfg.mountain_idx + 1)
                                % mirugeng_voxel::terrain_noise::WorldGenConfig::MOUNTAIN_COUNT;
                            return MapClickAction::ApplyWorldGen(cfg);
                        }
                        for i in 0..mirugeng_voxel::terrain_noise::WorldGenConfig::BIOME_COUNT {
                            let row_y = 90.0 + (i as f32) * 24.0;
                            if ly >= row_y && ly <= row_y + 22.0 {
                                cfg.biome_idx = i;
                                return MapClickAction::ApplyWorldGen(cfg);
                            }
                        }
                        return MapClickAction::Handled;
                    }
                    if !right_click && (36.0..=64.0).contains(&ly) {
                        self.biome_search_focused = true;
                        return MapClickAction::Handled;
                    }
                    self.biome_search_focused = false;
                    if ly >= 72.0 && ly < 72.0 + 12.0 * 30.0 {
                        let vis_idx = ((ly - 72.0) / 30.0) as usize;
                        let filtered = self.filtered_biome_hits();
                        if let Some(&hit) = filtered.get(self.biome_scroll + vis_idx) {
                            if right_click {
                                let gy = sample_landscape_height_m(hit.wx, hit.wz, seed)
                                    .max(LANDSCAPE_WATER_Y_M);
                                return MapClickAction::Teleport(Vec3::new(
                                    hit.wx,
                                    gy + 2.5,
                                    hit.wz,
                                ));
                            } else {
                                self.fly_to_world_pos(hit.wx, hit.wz, player_pos);
                                return MapClickAction::Handled;
                            }
                        }
                    }
                    return MapClickAction::Handled;
                }
            } else if !right_click && (20.0..=156.0).contains(&px) && (20.0..=48.0).contains(&py) {
                self.biome_panel_open = true;
                return MapClickAction::Handled;
            }
        }
        self.biome_search_focused = false;
        MapClickAction::None
    }

    pub fn shift_cave_depth(&mut self, delta_m: f32) {
        let next = (self.cave_slice_y + delta_m).clamp(-118.0, -8.0);
        if (next - self.cave_slice_y).abs() > 0.1 {
            self.cave_slice_y = next;
            self.last_center_snap = (i32::MAX, i32::MAX);
        }
    }

    #[cfg(test)]
    pub fn handle_screen_click(&mut self, px: f32, py: f32) -> bool {
        if !(18.0..=52.0).contains(&py) || !(20.0..=332.0).contains(&px) {
            return false;
        }
        let rel = px - 20.0;
        if rel < 104.0 {
            self.set_layer(MapLayer::Sky);
        } else if rel < 208.0 {
            self.set_layer(MapLayer::Surface);
        } else {
            self.set_layer(MapLayer::Underground);
        }
        true
    }

    fn project_pin(
        world_pos: Vec3,
        cam_pos: Vec3,
        vp: Mat4,
        win_w: f32,
        win_h: f32,
    ) -> Option<(u16, u16)> {
        let rel = world_pos - cam_pos;
        let clip = vp * Vec4::new(rel.x, rel.y, rel.z, 1.0);
        if clip.w <= 0.1 {
            return None;
        }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        if !(-1.1..=1.1).contains(&ndc_x) || !(-1.1..=1.1).contains(&ndc_y) {
            return None;
        }
        let sx = ((ndc_x * 0.5 + 0.5) * win_w).clamp(0.0, 65535.0) as u16;
        let sy = ((ndc_y * 0.5 + 0.5) * win_h).clamp(0.0, 65535.0) as u16;
        Some((sx, sy))
    }

    /// Populate crisp 1:1 text slots & projected pin bytes in `hud_canvas` for `shaders/hud.frag`.
    pub fn draw_overlay(
        &mut self,
        canvas: &mut DebugHudCanvas,
        player_pos: Vec3,
        player_fwd_xz: (f32, f32),
        lod_bounds: [(f32, f32, f32, f32); 8],
        max_active_lod: u8,
        seed: u64,
        campfires: &[Vec3],
        waypoints: &[(String, Vec3)],
        perf: MapPerfInfo,
        cursor_pos: (f32, f32),
        win_w: u32,
        win_h: u32,
    ) {
        let center_x = player_pos.x + self.pan_offset.0;
        let center_z = player_pos.z + self.pan_offset.1;
        let snap = ((center_x / 64.0).round() as i32, (center_z / 64.0).round() as i32);
        let cave_y_i = self.cave_slice_y.round() as i32;

        if self.layer == MapLayer::Underground
            && (self.last_seed != seed
                || self.last_zoom_idx != self.zoom_idx
                || self.last_center_snap != snap
                || self.last_cave_y != cave_y_i)
        {
            self.request_underground_rebuild(center_x, center_z, seed);
        }

        // Slot 1 (y=0..28): Top-left 3 tab labels inside the 312px glass pill (3 x 104px)
        let tab_labels: [(usize, MapLayer, &str); 3] = [
            (0, MapLayer::Sky, "GOKYUZU"),
            (104, MapLayer::Surface, "YERYUZU"),
            (208, MapLayer::Underground, "YERALTI"),
        ];
        for (tx, layer, label) in tab_labels {
            let fg = if self.layer == layer {
                HUD_SHADOW
            } else {
                HUD_WHITE
            };
            let text_w = label.chars().count() * 6;
            canvas.draw_text_at(tx + (104usize.saturating_sub(text_w)) / 2 + 6, 10, label, fg, 1);
        }

        // Slot 2 (y=32..60): Top-center mode-specific title pill
        let title = match self.layer {
            MapLayer::Sky => "GOKYUZU",
            MapLayer::Surface => "YERYUZU",
            MapLayer::Underground => "YERALTI",
        };
        canvas.draw_text_at(10, 42, title, HUD_WHITE, 1);

        // Slot 3 (y=64..92): Top-right exploration + live FPS pill
        let exp_pct = self.explored_percent();
        let status_txt = format!("KESIF:%{} | {:.0} FPS", exp_pct, perf.fps);
        let status_col = if perf.fps >= 55.0 {
            HUD_GREEN
        } else {
            HUD_CYAN
        };
        canvas.draw_text_at(10, 74, &status_txt, status_col, 1);

        // Slot 4 (y=96..124): Bottom-center controls hint pill (mode-specific)
        let hint = if self.layer == MapLayer::Underground {
            let (l_name, l_y) =
                Self::CAVE_LAYERS[self.cave_layer_idx.min(Self::CAVE_LAYERS.len() - 1)];
            format!(
                "KATMAN {}/4: {} ({:.0}M) | [Q/E] Katman | [Sag Tik] Dondur",
                self.cave_layer_idx + 1,
                l_name,
                l_y
            )
        } else if self.layer == MapLayer::Sky {
            "[WASD] Gez | [Sag Tik] Dondur | [Q/E] Katman | [G] Sis".to_string()
        } else if self.player_view_stream_debug {
            "[R] Harita | [WASD] Gez | [Q/E] Katman | [G] Sis".to_string()
        } else {
            "[WASD] Gez | [Sag Tik] Dondur | [Q/E] Katman | [G] Sis".to_string()
        };
        canvas.draw_text_at(10, 106, &hint, HUD_WHITE, 1);

        // Left BOLGELER panel (ONLY in Surface mode — strict separation)
        if self.layer == MapLayer::Surface {
            self.ensure_biome_search(center_x, center_z, seed);
            if self.biome_panel_open {
                let py0 = 140usize;
                if self.world_settings_tab {
                    canvas.draw_text_at(10, py0 + 11, "HARITA AYARI", HUD_GOLD, 1);
                    canvas.draw_text_at(172, py0 + 11, "[ARAMA]", HUD_CYAN, 1);
                    canvas.draw_text_at(228, py0 + 11, "[SIFIR]", HUD_GOLD, 1);
                    canvas.draw_text_at(294, py0 + 11, "[X]", HUD_WHITE, 1);
                    let cfg = active_world_gen_config();
                    let sea_lbl = match cfg.sea_idx {
                        0 => "AZ DENIZ",
                        1 => "DENGELI",
                        2 => "TAKIMADA",
                        _ => "OKYANUS",
                    };
                    let mtn_lbl = match cfg.mountain_idx {
                        0 => "DUZ",
                        1 => "NORMAL",
                        _ => "DIK DAGLAR",
                    };
                    canvas.draw_text_at(10, py0 + 38, &format!("DENIZ: {sea_lbl}"), HUD_CYAN, 1);
                    canvas.draw_text_at(10, py0 + 62, &format!("DAG: {mtn_lbl}"), HUD_CYAN, 1);
                    const BIOME_LABELS: [&str; 10] = [
                        "ALL BIOMES (DEFAULT)",
                        "FOREST",
                        "TAIGA",
                        "DESERT",
                        "JUNGLE",
                        "CANYON",
                        "VOLCANO",
                        "SNOW",
                        "MEDITERRANEAN",
                        "SWAMP",
                    ];
                    for (i, label) in BIOME_LABELS.iter().enumerate() {
                        let ry = py0 + 92 + i * 24;
                        let active = cfg.biome_idx as usize == i;
                        let txt = if active {
                            format!("> {label}")
                        } else {
                            format!("  {label}")
                        };
                        canvas.draw_text_at(
                            10,
                            ry,
                            &txt,
                            if active { HUD_GOLD } else { HUD_WHITE },
                            1,
                        );
                    }
                    canvas.draw_text_at(10, py0 + 444, "TIKLA: ANLIK DUNYAYI YENILE", HUD_MUTED, 1);
                } else {
                    canvas.draw_text_at(12, py0 + 11, "BOLGELER", HUD_WHITE, 1);
                    canvas.draw_text_at(174, py0 + 11, "[AYAR]", HUD_CYAN, 1);
                    canvas.draw_text_at(232, py0 + 11, "[ARA]", HUD_CYAN, 1);
                    canvas.draw_text_at(294, py0 + 11, "[X]", HUD_WHITE, 1);

                    // Search box text (y = py0 + 44 -> 184)
                    if self.biome_search_query.is_empty() && !self.biome_search_focused {
                        canvas.draw_text_at(18, py0 + 44, "BIYOM ARA...", HUD_MUTED, 1);
                    } else {
                        let cur = if self.biome_search_focused { "_" } else { "" };
                        let s = format!("> {}{}", self.biome_search_query, cur);
                        canvas.draw_text_at(18, py0 + 44, &s, HUD_WHITE, 1);
                    }

                    // Filtered nearest 20 biome list (12 visible rows)
                    let filtered = self.filtered_biome_hits();
                    let total = filtered.len();
                    let max_scroll = total.saturating_sub(12);
                    if self.biome_scroll > max_scroll {
                        self.biome_scroll = max_scroll;
                    }
                    let start = self.biome_scroll;
                    let end = (start + 12).min(total);
                    if total == 0 {
                        let msg = if self.biome_search_rx.is_some() {
                            "ARANIYOR..."
                        } else {
                            "SONUC YOK"
                        };
                        canvas.draw_text_at(18, py0 + 92, msg, HUD_MUTED, 1);
                    } else {
                        for (vis_i, hit) in filtered[start..end].iter().enumerate() {
                            let ry = py0 + 74 + vis_i * 30;
                            let (_, tr_name, _, dot_col) =
                                SEARCH_BIOMES[(hit.biome_idx as usize).min(SEARCH_BIOME_COUNT - 1)];
                            canvas.fill_rect(14, ry + 8, 6, 6, dot_col);
                            canvas.draw_text_at(28, ry + 7, tr_name, HUD_WHITE, 1);
                            let dist_txt = format!("{:.1}KM {}", hit.dist_km, hit.dir);
                            let dw = dist_txt.len() * 6;
                            canvas.draw_text_at(306usize.saturating_sub(dw), ry + 7, &dist_txt, HUD_CYAN, 1);
                        }
                    }
                    let foot = if total > 0 {
                        format!("{}-{} / {}  SOL:GIT SAG:ISINLAN", start + 1, end, total)
                    } else {
                        "SOL:GIT SAG:ISINLAN".to_string()
                    };
                    canvas.draw_text_at(12, py0 + 448, &foot, HUD_MUTED, 1);
                }
            } else {
                canvas.draw_text_at(12, 150, "BOLGELER [B]", HUD_CYAN, 1);
            }
        }

        // Right-center KATMANLAR panel (hud_canvas y=610..910, x=0..248)
        let ly0 = 610usize;
        let active_row = self.active_layer_row();
        if self.layers_panel_open {
            canvas.draw_text_at(14, ly0 + 12, "KATMANLAR", HUD_WHITE, 1);
            canvas.draw_text_at(218, ly0 + 12, "[X]", HUD_MUTED, 1);
            const LAYER_LABELS: [&str; 6] = [
                "L2 GOKYUZU (+330M)",
                "L1 YERYUZU (0M)",
                "B1 UST (-10M)",
                "B2 ORTA (-46M)",
                "B3 DERIN (-82M)",
                "B4 DIP (-114M)",
            ];
            for (i, label) in LAYER_LABELS.iter().enumerate() {
                let ry = ly0 + 36 + i * 36;
                let is_active = i as u8 == active_row;
                canvas.draw_text_at(
                    30,
                    ry + 12,
                    label,
                    if is_active { HUD_GOLD } else { HUD_WHITE },
                    1,
                );
                if is_active {
                    canvas.draw_text_at(198, ry + 12, "AKTIF", HUD_GOLD, 1);
                }
            }
            canvas.draw_text_at(14, ly0 + 269, "[Q/E] KATMAN", HUD_MUTED, 1);
            canvas.draw_text_at(185, ly0 + 269, "^", HUD_WHITE, 1);
            canvas.draw_text_at(219, ly0 + 269, "v", HUD_WHITE, 1);
        } else {
            canvas.draw_text_at(14, ly0 + 12, "KATMAN [L]", HUD_CYAN, 1);
        }

        // Live mouse hover X Y Z coordinate label (hidden while rotating/dragging or inside unexplored FoW)
        let hover = if self.rotating || self.dragging {
            None
        } else {
            self.screen_to_world_hover(
                cursor_pos.0,
                cursor_pos.1,
                win_w.max(1) as f32,
                win_h.max(1) as f32,
                seed,
            )
            .filter(|hp| {
                !self.fog_of_war_enabled
                    || self.layer == MapLayer::Underground
                    || self.is_world_pos_seen(hp.x, hp.z)
            })
        };
        if let Some(hp) = hover {
            let txt = format!("X:{:.0} Y:{:.0} Z:{:.0}", hp.x, hp.y, hp.z);
            canvas.draw_text_at(8, 924, &txt, HUD_WHITE, 1);
        }

        // Pack 3D-projected pins into row 950
        let mut pin_count: usize = 0;
        if self.is_3d_camera_active() {
            let w_f = win_w.max(1) as f32;
            let h_f = win_h.max(1) as f32;
            let mut push_pin = |pos: Vec3, kind: u8| {
                if pin_count >= MAX_PROJECTED_PINS {
                    return;
                }
                if let Some((sx, sy)) =
                    Self::project_pin(pos, self.last_cam_pos, self.last_vp, w_f, h_f)
                {
                    let base_x = pin_count * 6;
                    canvas.set_pixel(base_x, PIN_ROW_Y, (sx & 0xFF) as u8);
                    canvas.set_pixel(base_x + 1, PIN_ROW_Y, (sx >> 8) as u8);
                    canvas.set_pixel(base_x + 2, PIN_ROW_Y, (sy & 0xFF) as u8);
                    canvas.set_pixel(base_x + 3, PIN_ROW_Y, (sy >> 8) as u8);
                    canvas.set_pixel(base_x + 4, PIN_ROW_Y, kind);
                    canvas.set_pixel(base_x + 5, PIN_ROW_Y, 0);
                    pin_count += 1;
                }
            };

            push_pin(player_pos + Vec3::Y * 3.0, 1); // Player ("SEN" golden teardrop)
            if self.layer == MapLayer::Surface {
                for &cf in campfires {
                    push_pin(cf + Vec3::Y * 2.0, 2); // Campfire (Surface only)
                }
            }
            for (_name, wp) in waypoints {
                let in_layer = match self.layer {
                    MapLayer::Sky => wp.y > 160.0,
                    MapLayer::Underground => wp.y < 0.0,
                    MapLayer::Surface => wp.y >= 0.0 && wp.y <= 160.0,
                };
                if in_layer {
                    push_pin(*wp + Vec3::Y * 3.0, 3); // Layer-filtered waypoint
                }
            }
        }
        canvas.set_pixel(96, PIN_ROW_Y, pin_count as u8);
        canvas.set_pixel(97, PIN_ROW_Y, self.layer.id());
        canvas.set_pixel(
            98,
            PIN_ROW_Y,
            (self.layer == MapLayer::Surface && self.biome_panel_open) as u8,
        );
        canvas.set_pixel(99, PIN_ROW_Y, (self.layer == MapLayer::Surface) as u8);

        // Pack exact IEEE-754 streaming funnel & real LOD 0..7 world XZ bounds into row 949
        let write_f32 = |c: &mut DebugHudCanvas, bx: usize, val: f32| {
            let b = val.to_le_bytes();
            c.set_pixel(bx, CONE_ROW_Y, b[0]);
            c.set_pixel(bx + 1, CONE_ROW_Y, b[1]);
            c.set_pixel(bx + 2, CONE_ROW_Y, b[2]);
            c.set_pixel(bx + 3, CONE_ROW_Y, b[3]);
        };
        if self.is_3d_camera_active() && self.player_view_stream_debug {
            let flen = (player_fwd_xz.0 * player_fwd_xz.0 + player_fwd_xz.1 * player_fwd_xz.1)
                .sqrt()
                .max(1e-4);
            let fx = player_fwd_xz.0 / flen;
            let fz = player_fwd_xz.1 / flen;
            let outer_idx = (max_active_lod as usize).min(7);
            let (ox0, ox1, oz0, oz1) = lod_bounds[outer_idx];
            let max_r = (player_pos.x - ox0)
                .abs()
                .max((ox1 - player_pos.x).abs())
                .max((player_pos.z - oz0).abs())
                .max((oz1 - player_pos.z).abs())
                .max(64.0);
            write_f32(canvas, 0, player_pos.x);
            write_f32(canvas, 4, player_pos.y);
            write_f32(canvas, 8, player_pos.z);
            write_f32(canvas, 12, fx);
            write_f32(canvas, 16, fz);
            write_f32(canvas, 20, max_r);
            write_f32(canvas, 24, 6.0);
            canvas.set_pixel(28, CONE_ROW_Y, 1);
            canvas.set_pixel(29, CONE_ROW_Y, (outer_idx + 1) as u8);
            for (li, &(lx0, lx1, lz0, lz1)) in lod_bounds.iter().enumerate() {
                let bx = 32 + li * 16;
                write_f32(canvas, bx, lx0);
                write_f32(canvas, bx + 4, lx1);
                write_f32(canvas, bx + 8, lz0);
                write_f32(canvas, bx + 12, lz1);
            }
        } else {
            canvas.set_pixel(28, CONE_ROW_Y, 0);
        }
        let fow_recenter = (player_pos.x - (self.fow_origin.0 + 2048.0)).abs() > 512.0
            || (player_pos.z - (self.fow_origin.1 + 2048.0)).abs() > 512.0;
        if self.layer != MapLayer::Underground
            && self.fog_of_war_enabled
            && (self.fow_dirty || fow_recenter)
        {
            self.rebuild_fow_mask(player_pos.x, player_pos.z);
        }
        // Pack Fog of War & Compass yaw metadata into row 949 bytes 160..180
        canvas.set_pixel(
            160,
            CONE_ROW_Y,
            (self.fog_of_war_enabled && self.layer != MapLayer::Underground) as u8,
        );
        write_f32(canvas, 164, self.fow_origin.0);
        write_f32(canvas, 168, self.fow_origin.1);
        write_f32(canvas, 172, 4096.0);
        write_f32(canvas, 176, self.cur_yaw_rad);
        write_f32(canvas, 180, cursor_pos.0);
        write_f32(canvas, 184, cursor_pos.1);
        canvas.set_pixel(
            188,
            CONE_ROW_Y,
            if self.dragging || self.rotating { 2 } else { 1 },
        );
        canvas.set_pixel(189, CONE_ROW_Y, hover.is_some() as u8);
        canvas.set_pixel(190, CONE_ROW_Y, self.layers_panel_open as u8);
        canvas.set_pixel(191, CONE_ROW_Y, active_row);
        canvas.set_pixel(192, CONE_ROW_Y, self.biome_search_focused as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_world_map_layers_zoom_and_pan() {
        let mut m = WorldMapState::new();
        assert!(!m.open);
        m.open_auto(Vec3::new(0.0, 220.0, 0.0), false);
        assert_eq!(m.layer, MapLayer::Sky);
        assert!(m.is_3d_camera_active());
        m.open_auto(Vec3::new(0.0, -30.0, 0.0), true);
        assert_eq!(m.layer, MapLayer::Underground);
        assert!(m.is_3d_camera_active());
        assert_eq!(m.cave_slice_y, -30.0);
        m.open_auto(Vec3::new(0.0, 72.0, 0.0), false);
        assert_eq!(m.layer, MapLayer::Surface);
        assert!(m.is_3d_camera_active());

        let alt0 = m.target_altitude;
        assert!(m.zoom_in());
        assert!(m.target_altitude < alt0);
        assert!(m.zoom_out());

        m.pan(1.0, -1.0);
        assert!(m.pan_offset.0 > 0.0 && m.pan_offset.1 < 0.0);
        m.reset_pan();
        assert_eq!(m.pan_offset, (0.0, 0.0));
    }

    #[test]
    fn test_world_map_underground_render() {
        let mut buf = vec![0u8; WORLD_MAP_TEX_BYTES];
        let job = MapJob {
            gen: 1,
            zoom_idx: 1,
            center_x: 0.0,
            center_z: 0.0,
            cave_y: -34.0,
            seed: 421337,
        };
        render_underground_into(&mut buf, &job);
        assert_eq!(buf.len(), WORLD_MAP_TEX_BYTES);
    }

    #[test]
    fn test_world_map_camera_and_overlay() {
        let mut m = WorldMapState::new();
        m.open_auto(Vec3::new(0.0, 72.0, 0.0), false);
        let (cam, pitch) = m.camera_pose(Vec3::new(0.0, 72.0, 0.0), 421337, 0.016);
        assert!(cam.y > 140.0);
        assert!(pitch < -0.5);
        let (vp, _) = WorldMapState::map_view_proj(16.0 / 9.0, pitch);
        m.last_cam_pos = cam;
        m.last_vp = vp;
        let mut canvas = DebugHudCanvas::new();
        m.draw_overlay(
            &mut canvas,
            Vec3::new(0.0, 72.0, 0.0),
            (1.0, 0.0),
            [(0.0, 0.0, 0.0, 0.0); 8],
            7,
            421337,
            &[],
            &[],
            MapPerfInfo { fps: 60.0 },
            (960.0, 540.0),
            1920,
            1080,
        );
        assert!(m.explored_percent() >= 1);
    }

    #[test]
    fn test_biome_search_and_smooth_glide() {
        let hits = search_nearest_biomes(0.0, 0.0, 373006237);
        assert!(!hits.is_empty());
        assert!(hits.len() <= 20);
        for h in &hits {
            assert!(h.dist_km.is_finite());
        }
        let mut m = WorldMapState::new();
        m.open_auto(Vec3::new(0.0, 72.0, 0.0), false);
        m.fly_to_world_pos(500.0, -300.0, Vec3::ZERO);
        let _ = m.camera_pose(Vec3::ZERO, 373006237, 0.05);
        assert!(m.pan_offset.0 > 0.0 && m.pan_offset.1 < 0.0);
        m.begin_drag(10.0, 10.0);
        assert!(m.glide_target.is_none());
    }

    #[test]
    fn test_screen_to_world_ground_raycast() {
        let mut m = WorldMapState::new();
        m.open_auto(Vec3::new(0.0, 72.0, 0.0), false);
        let (cam, pitch) = m.camera_pose(Vec3::new(0.0, 72.0, 0.0), 373006237, 0.016);
        let (vp, _) = WorldMapState::map_view_proj(16.0 / 9.0, pitch);
        m.last_cam_pos = cam;
        m.last_vp = vp;
        let hit = m.screen_to_world_ground(960.0, 540.0, 1920.0, 1080.0, 373006237);
        assert!(hit.is_some());
    }
}
