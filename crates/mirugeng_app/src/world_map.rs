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
    DebugHudCanvas, HUD_CYAN, HUD_GREEN, HUD_SHADOW, HUD_WHITE, WORLD_MAP_TEX_BYTES,
    WORLD_MAP_TEX_H, WORLD_MAP_TEX_W,
};
use mirugeng_voxel::caves::is_cave_air;
use mirugeng_voxel::greedy_mesher::{sample_landscape_height_m, LANDSCAPE_WATER_Y_M};

pub const MAP_W: usize = WORLD_MAP_TEX_W;
pub const MAP_H: usize = WORLD_MAP_TEX_H;
const CAVE_STEP: usize = 4;

/// Row in `hud_canvas` carrying packed 3D-projected pins (`x=0..96`) + metadata (`x=96..98`).
pub const PIN_ROW_Y: usize = 950;
pub const MAX_PROJECTED_PINS: usize = 16;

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

    pub fn next(self) -> Self {
        match self {
            MapLayer::Sky => MapLayer::Surface,
            MapLayer::Surface => MapLayer::Underground,
            MapLayer::Underground => MapLayer::Sky,
        }
    }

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

#[inline]
fn pack_rgb(c: [f32; 3]) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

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
                    let mut rgba = vec![0u8; WORLD_MAP_TEX_BYTES];
                    render_underground_into(&mut rgba, &job);
                    let elapsed_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    if job.gen == worker_gen.load(Ordering::Relaxed) {
                        let _ = result_tx.send(MapResult {
                            gen: job.gen,
                            elapsed_ms,
                            rgba,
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
    // 3D aerial camera state
    pub target_altitude: f32,
    cur_cam_pos: Vec3,
    cur_pitch_rad: f32,
    cam_initialized: bool,
    pub last_cam_pos: Vec3,
    pub last_vp: Mat4,
    // Mouse drag state
    pub dragging: bool,
    drag_last_cursor: (f32, f32),
    // Exploration progress
    explored_cells: HashSet<(i32, i32)>,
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

    pub fn new() -> Self {
        Self {
            open: false,
            layer: MapLayer::Surface,
            zoom_idx: 1,
            pan_offset: (0.0, 0.0),
            cave_slice_y: -34.0,
            target_altitude: 165.0,
            cur_cam_pos: Vec3::ZERO,
            cur_pitch_rad: Self::DEFAULT_PITCH_RAD,
            cam_initialized: false,
            last_cam_pos: Vec3::ZERO,
            last_vp: Mat4::IDENTITY,
            dragging: false,
            drag_last_cursor: (0.0, 0.0),
            explored_cells: HashSet::new(),
            rgba: vec![0u8; WORLD_MAP_TEX_BYTES],
            last_seed: u64::MAX,
            last_zoom_idx: usize::MAX,
            last_center_snap: (i32::MAX, i32::MAX),
            last_cave_y: i32::MAX,
            pending_gen: 0,
            completed_gen: 0,
            rgba_dirty: false,
            last_pass2_ms: 0.0,
            worker: None,
        }
    }

    #[inline]
    pub fn is_3d_camera_active(&self) -> bool {
        self.open && self.layer != MapLayer::Underground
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
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.explored_cells.insert((cx + dx, cz + dz));
            }
        }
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

    pub fn camera_pose(&mut self, player_pos: Vec3, seed: u64, dt: f32) -> (Vec3, f32) {
        let tx = player_pos.x + self.pan_offset.0;
        let tz = player_pos.z + self.pan_offset.1;
        let gy = sample_landscape_height_m(tx, tz, seed).max(LANDSCAPE_WATER_Y_M);
        let alt = match self.layer {
            MapLayer::Sky => self.target_altitude.clamp(240.0, 620.0),
            _ => self.target_altitude.clamp(75.0, 460.0),
        };
        let target_pitch = Self::DEFAULT_PITCH_RAD;
        let back_dist = alt / (-target_pitch).tan();
        let target_pos = Vec3::new(tx, gy + alt, tz + back_dist);

        if !self.cam_initialized {
            self.cur_cam_pos = target_pos;
            self.cur_pitch_rad = target_pitch;
            self.cam_initialized = true;
        } else {
            let alpha = (1.0 - (-dt * 10.0).exp()).clamp(0.05, 1.0);
            self.cur_cam_pos = self.cur_cam_pos.lerp(target_pos, alpha);
            self.cur_pitch_rad += (target_pitch - self.cur_pitch_rad) * alpha;
        }
        (self.cur_cam_pos, self.cur_pitch_rad)
    }

    pub fn map_view_proj(aspect: f32, pitch_rad: f32) -> (Mat4, Mat4) {
        let fwd = Vec3::new(0.0, pitch_rad.sin(), -pitch_rad.cos()).normalize();
        let view = Mat4::look_to_rh(Vec3::ZERO, fwd, Vec3::Y);
        let mut proj = Mat4::perspective_rh(55.0f32.to_radians(), aspect.max(0.1), 1.5, 12_000.0);
        proj.y_axis.y *= -1.0; // Vulkan NDC Y-down
        let vp = proj * view;
        (vp, vp.inverse())
    }

    pub fn zoom_3d(&mut self, zoom_in: bool) {
        let factor = if zoom_in { 0.84 } else { 1.19 };
        let (lo, hi) = if self.layer == MapLayer::Sky {
            (240.0, 620.0)
        } else {
            (75.0, 460.0)
        };
        self.target_altitude = (self.target_altitude * factor).clamp(lo, hi);
    }

    pub fn begin_drag(&mut self, cx: f32, cy: f32) {
        self.dragging = true;
        self.drag_last_cursor = (cx, cy);
    }

    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    pub fn drag_pan(&mut self, cx: f32, cy: f32, win_h: f32) {
        if !self.dragging {
            return;
        }
        let dx = cx - self.drag_last_cursor.0;
        let dy = cy - self.drag_last_cursor.1;
        self.drag_last_cursor = (cx, cy);
        let scale = (self.target_altitude / win_h.max(1.0)) * 1.45;
        self.pan_offset.0 -= dx * scale;
        self.pan_offset.1 -= dy * scale;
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
        self.last_center_snap = (center_x.round() as i32, center_z.round() as i32);
        self.last_cave_y = self.cave_slice_y.round() as i32;
    }

    pub fn open_auto(&mut self, player_pos: Vec3, underground: bool) {
        self.open = true;
        self.pan_offset = (0.0, 0.0);
        self.dragging = false;
        self.mark_explored(player_pos);
        if player_pos.y > 175.0 {
            self.layer = MapLayer::Sky;
            self.target_altitude = 320.0;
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

    pub fn close(&mut self) {
        self.open = false;
        self.dragging = false;
    }

    pub fn set_layer(&mut self, layer: MapLayer) {
        if self.layer != layer {
            self.layer = layer;
            self.dragging = false;
            if layer == MapLayer::Sky {
                self.target_altitude = self.target_altitude.max(300.0);
            } else if layer == MapLayer::Surface {
                self.target_altitude = self.target_altitude.clamp(75.0, 320.0);
            }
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

    pub fn pan(&mut self, dx_cells: f32, dz_cells: f32) {
        let step = if self.is_3d_camera_active() {
            (self.target_altitude * 0.35).max(32.0)
        } else {
            let m_per_px = Self::ZOOM_M_PER_PX[self.zoom_idx.min(Self::ZOOM_M_PER_PX.len() - 1)];
            m_per_px * 72.0
        };
        self.pan_offset.0 += dx_cells * step;
        self.pan_offset.1 += dz_cells * step;
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn reset_pan(&mut self) {
        self.pan_offset = (0.0, 0.0);
        self.last_center_snap = (i32::MAX, i32::MAX);
    }

    pub fn shift_cave_depth(&mut self, delta_m: f32) {
        let next = (self.cave_slice_y + delta_m).clamp(-118.0, -8.0);
        if (next - self.cave_slice_y).abs() > 0.1 {
            self.cave_slice_y = next;
            self.last_center_snap = (i32::MAX, i32::MAX);
        }
    }

    /// Hit-test the floating top-left glass tab pill in native screen pixels.
    /// Top-left pill rect in `shaders/hud.frag`: x=20..332, y=18..52 (3 tabs × 104px).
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
        seed: u64,
        campfires: &[Vec3],
        waypoints: &[(String, Vec3)],
        perf: MapPerfInfo,
        win_w: u32,
        win_h: u32,
    ) {
        let center_x = player_pos.x + self.pan_offset.0;
        let center_z = player_pos.z + self.pan_offset.1;
        let snap = (center_x.round() as i32, center_z.round() as i32);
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

        // Slot 2 (y=32..60): Top-center title pill
        canvas.draw_text_at(10, 42, "HARITA [M] KAPAT", HUD_WHITE, 1);

        // Slot 3 (y=64..92): Top-right exploration + live FPS pill
        let exp_pct = self.explored_percent();
        let status_txt = format!("KESIF:%{} | {:.0} FPS", exp_pct, perf.fps);
        let status_col = if perf.fps >= 55.0 {
            HUD_GREEN
        } else {
            HUD_CYAN
        };
        canvas.draw_text_at(10, 74, &status_txt, status_col, 1);

        // Slot 4 (y=96..124): Bottom-center controls hint pill
        let hint = if self.layer == MapLayer::Underground {
            format!(
                "YERALTI Y:{}M [R/F]  |  P:{:.0}MS  |  [M] KAPAT",
                cave_y_i, self.last_pass2_ms
            )
        } else {
            "[Fare] Yakinlastir/Kaydir  |  [F] Isaret Koy  |  [M] Kapat".to_string()
        };
        canvas.draw_text_at(10, 106, &hint, HUD_WHITE, 1);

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
            for &cf in campfires {
                push_pin(cf + Vec3::Y * 2.0, 2); // Campfire
            }
            for (_name, wp) in waypoints {
                push_pin(*wp + Vec3::Y * 3.0, 3); // Custom waypoint
            }
        }
        canvas.set_pixel(96, PIN_ROW_Y, pin_count as u8);
        canvas.set_pixel(97, PIN_ROW_Y, self.layer.id());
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
        assert!(!m.is_3d_camera_active());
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
            421337,
            &[],
            &[],
            MapPerfInfo { fps: 60.0 },
            1920,
            1080,
        );
        assert!(m.explored_percent() >= 1);
    }
}
