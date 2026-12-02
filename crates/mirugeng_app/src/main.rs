//! Mirugeng micro-voxel uygulama giriş noktası.
//!
//! 10 cm sonsuz streaming micro-voxel dünyası (toroidal 76.8m x 16.0m x 76.8m pencere),
//! 2x1 m karakter fiziği, 1 m küre kırma, FPS fare kilidi ve Minecraft F3 tarzı Debug HUD.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use mirugeng_render::{
    DebugHudCanvas, RaymarchPushConstants, VoxelComputePipeline, VulkanContext, HUD_GOLD,
    HUD_GREEN, HUD_WHITE,
};
use mirugeng_voxel::{material, StreamingWorld, BRICK_DIM, EMPTY_BRICK, VOXEL_SIZE_METERS};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

const PLAYER_HEIGHT: f32 = 2.0;
const PLAYER_HALF_WIDTH: f32 = 0.50;
const PLAYER_EYE_HEIGHT: f32 = 1.75;
const PLAYER_STEP_HEIGHT: f32 = 0.32;
const GRAVITY: f32 = -19.0;
const JUMP_VELOCITY: f32 = 7.4;

const CARVE_RADIUS_METERS: f32 = 0.50;
const CARVE_REACH_METERS: f32 = 10.0;
const CARVE_COOLDOWN_SECS: f32 = 0.12;

struct PlayerController {
    feet_pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    pitch: f32,
    fov_y_radians: f32,
    look_sensitivity: f32,
    grounded: bool,
    fly_mode: bool,
}

impl PlayerController {
    fn new(feet_pos: Vec3, look_target: Vec3) -> Self {
        let eye = feet_pos + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        let dir = (look_target - eye).normalize_or_zero();
        let yaw = dir.z.atan2(dir.x);
        let pitch = dir.y.clamp(-0.99, 0.99).asin();
        Self {
            feet_pos,
            velocity: Vec3::ZERO,
            yaw,
            pitch,
            fov_y_radians: 68.0f32.to_radians(),
            look_sensitivity: 0.0026,
            grounded: false,
            fly_mode: false,
        }
    }

    #[inline]
    fn eye_position(&self) -> Vec3 {
        self.feet_pos + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0)
    }

    fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let cos_p = self.pitch.cos();
        let forward = Vec3::new(
            cos_p * self.yaw.cos(),
            self.pitch.sin(),
            cos_p * self.yaw.sin(),
        )
        .normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward).normalize();
        (forward, right, up)
    }

    fn rotate(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * self.look_sensitivity;
        self.pitch = (self.pitch - dy * self.look_sensitivity).clamp(-1.52, 1.52);
    }

    fn collides(world: &StreamingWorld, feet: Vec3) -> bool {
        let eps = 0.02;
        let min_x = ((feet.x - PLAYER_HALF_WIDTH + eps) / VOXEL_SIZE_METERS).floor() as i32;
        let max_x = ((feet.x + PLAYER_HALF_WIDTH - eps) / VOXEL_SIZE_METERS).floor() as i32;
        let min_y = ((feet.y + eps) / VOXEL_SIZE_METERS).floor() as i32;
        let max_y = ((feet.y + PLAYER_HEIGHT - eps) / VOXEL_SIZE_METERS).floor() as i32;
        let min_z = ((feet.z - PLAYER_HALF_WIDTH + eps) / VOXEL_SIZE_METERS).floor() as i32;
        let max_z = ((feet.z + PLAYER_HALF_WIDTH - eps) / VOXEL_SIZE_METERS).floor() as i32;

        for z in min_z..=max_z {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if world.is_solid_voxel(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn try_move_axis(&mut self, world: &StreamingWorld, delta: Vec3) {
        if delta.length_squared() < 1e-10 {
            return;
        }
        let candidate = self.feet_pos + delta;
        if !Self::collides(world, candidate) {
            self.feet_pos = candidate;
            return;
        }

        if self.grounded && delta.y == 0.0 {
            for step_voxels in 1..=3 {
                let lift = (step_voxels as f32) * VOXEL_SIZE_METERS;
                if lift > PLAYER_STEP_HEIGHT {
                    break;
                }
                let stepped = candidate + Vec3::new(0.0, lift, 0.0);
                if !Self::collides(world, stepped) {
                    self.feet_pos = stepped;
                    return;
                }
            }
        }
    }

    fn update(&mut self, dt: f32, keys: &HashSet<KeyCode>, world: &StreamingWorld) {
        let (forward, right, _) = self.basis();

        if self.fly_mode {
            let mut move_dir = Vec3::ZERO;
            if keys.contains(&KeyCode::KeyW) {
                move_dir += forward;
            }
            if keys.contains(&KeyCode::KeyS) {
                move_dir -= forward;
            }
            if keys.contains(&KeyCode::KeyD) {
                move_dir += right;
            }
            if keys.contains(&KeyCode::KeyA) {
                move_dir -= right;
            }
            if keys.contains(&KeyCode::Space) || keys.contains(&KeyCode::KeyE) {
                move_dir += Vec3::Y;
            }
            if keys.contains(&KeyCode::ShiftLeft) || keys.contains(&KeyCode::KeyQ) {
                move_dir -= Vec3::Y;
            }
            if move_dir.length_squared() > 0.0 {
                let speed = if keys.contains(&KeyCode::ControlLeft) {
                    24.0
                } else {
                    10.0
                };
                self.feet_pos += move_dir.normalize() * (speed * dt);
            }
            self.velocity = Vec3::ZERO;
            self.grounded = false;
            return;
        }

        let flat_forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
        let flat_right = Vec3::new(right.x, 0.0, right.z).normalize_or_zero();
        let mut wish = Vec3::ZERO;
        if keys.contains(&KeyCode::KeyW) {
            wish += flat_forward;
        }
        if keys.contains(&KeyCode::KeyS) {
            wish -= flat_forward;
        }
        if keys.contains(&KeyCode::KeyD) {
            wish += flat_right;
        }
        if keys.contains(&KeyCode::KeyA) {
            wish -= flat_right;
        }

        let walk_speed = if keys.contains(&KeyCode::ShiftLeft) || keys.contains(&KeyCode::ControlLeft)
        {
            7.6
        } else {
            4.5
        };

        let horiz_vel = if wish.length_squared() > 0.0 {
            wish.normalize() * walk_speed
        } else {
            Vec3::ZERO
        };

        if self.grounded && keys.contains(&KeyCode::Space) {
            self.velocity.y = JUMP_VELOCITY;
            self.grounded = false;
        }

        self.velocity.y = (self.velocity.y + GRAVITY * dt).max(-28.0);

        let substeps = ((dt * 60.0).ceil() as u32).clamp(1, 4);
        let sub_dt = dt / substeps as f32;

        for _ in 0..substeps {
            self.try_move_axis(world, Vec3::new(horiz_vel.x * sub_dt, 0.0, 0.0));
            self.try_move_axis(world, Vec3::new(0.0, 0.0, horiz_vel.z * sub_dt));

            let dy = self.velocity.y * sub_dt;
            let next_y = self.feet_pos + Vec3::new(0.0, dy, 0.0);
            if !Self::collides(world, next_y) {
                self.feet_pos = next_y;
                self.grounded = false;
            } else {
                if self.velocity.y < 0.0 {
                    self.grounded = true;
                }
                self.velocity.y = 0.0;
            }

            if self.feet_pos.y < 0.2 {
                self.feet_pos.y = 0.2;
                self.velocity.y = 0.0;
                self.grounded = true;
            }
        }
    }
}

fn find_spawn_feet(world: &StreamingWorld, x_m: f32, z_m: f32) -> Vec3 {
    let vx = (x_m / VOXEL_SIZE_METERS).round() as i32;
    let vz = (z_m / VOXEL_SIZE_METERS).round() as i32;
    let wy = (world.grid_dims()[1] * BRICK_DIM as u32) as i32;
    for y in (1..wy).rev() {
        if world.is_solid_voxel(vx, y, vz) {
            return Vec3::new(x_m, (y + 1) as f32 * VOXEL_SIZE_METERS + 0.05, z_m);
        }
    }
    Vec3::new(x_m, 4.0, z_m)
}

// KRİTİK: Alan sırası drop sırasını belirler.
// `ctx` (Vulkan surface & swapchain), `window` yok edilmeden önce düşmelidir (Wayland/X11).
struct RenderState {
    pipeline: VoxelComputePipeline,
    ctx: VulkanContext,
    window: Arc<Window>,
}

impl Drop for RenderState {
    fn drop(&mut self) {
        self.pipeline.destroy(&self.ctx);
    }
}

struct MirugengApp {
    world: StreamingWorld,
    render: Option<RenderState>,
    hud_canvas: DebugHudCanvas,
    show_hud: bool,
    player: PlayerController,
    pressed_keys: HashSet<KeyCode>,
    right_mouse_looking: bool,
    cursor_locked: bool,
    saw_raw_motion: bool,
    ignore_next_warp: bool,
    left_mouse_held: bool,
    carve_cooldown: f32,
    total_carved_voxels: usize,
    sun_angle: f32,
    auto_sun: bool,
    start_time: Instant,
    last_frame_time: Instant,
    fps_timer: Instant,
    fps_frames: u32,
    current_fps: f32,
    current_frame_ms: f32,
    hud_timer: Instant,
    total_frames: u64,
    max_frames: Option<u64>,
    screenshot_path: Option<String>,
}

impl MirugengApp {
    fn new() -> Self {
        let max_frames = std::env::var("MIRUGENG_MAX_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let screenshot_path = std::env::var("MIRUGENG_SCREENSHOT").ok();
        let wide_cam = std::env::var("MIRUGENG_WIDE_CAM").is_ok();

        let (init_x, init_z) = if wide_cam { (42.0, 42.0) } else { (30.0, 30.0) };
        let gen_start = Instant::now();
        let world = StreamingWorld::new(init_x, init_z);
        let gen_ms = gen_start.elapsed().as_secs_f32() * 1000.0;
        println!(
            "[Mirugeng] Sonsuz streaming dunya hazir ({:.0} ms): {} chunk, {} aktif brick / {} havuz ({:.1} MB VRAM).",
            gen_ms,
            world.loaded_chunk_count(),
            world.active_bricks(),
            world.pool_capacity(),
            (world.pool_capacity() * 512) as f32 / (1024.0 * 1024.0)
        );
        println!(
            "[Mirugeng] Kontroller: Sol Tik = Fare Kilidi / 1m Kure Kir | WASD/Space/Shift | F = Ucus | F3 = HUD | [/] veya T = Gunes | ESC = Kilidi Birak"
        );

        let (spawn_feet, look_target, fov_deg, fly_start) = if wide_cam {
            (
                Vec3::new(22.0, 14.5, 22.0),
                Vec3::new(48.0, 5.2, 48.0),
                82.0f32,
                true,
            )
        } else {
            (
                find_spawn_feet(&world, 30.0, 30.0),
                Vec3::new(38.4, 5.8, 38.4),
                68.0f32,
                false,
            )
        };

        let mut player = PlayerController::new(spawn_feet, look_target);
        player.fov_y_radians = fov_deg.to_radians();
        player.fly_mode = fly_start;

        let now = Instant::now();
        Self {
            world,
            render: None,
            hud_canvas: DebugHudCanvas::new(),
            show_hud: true,
            player,
            pressed_keys: HashSet::new(),
            right_mouse_looking: false,
            cursor_locked: false,
            saw_raw_motion: false,
            ignore_next_warp: false,
            left_mouse_held: false,
            carve_cooldown: 0.0,
            total_carved_voxels: 0,
            sun_angle: 0.58,
            auto_sun: false,
            start_time: now,
            last_frame_time: now,
            fps_timer: now,
            fps_frames: 0,
            current_fps: 0.0,
            current_frame_ms: 0.0,
            hud_timer: now,
            total_frames: 0,
            max_frames,
            screenshot_path,
        }
    }

    fn set_cursor_lock(&mut self, lock: bool) {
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
            self.left_mouse_held = false;
        }
    }

    fn sun_direction(&self) -> Vec3 {
        let elev = (self.sun_angle.sin() * 0.55 + 0.35).clamp(0.08, 0.92);
        let horiz = (1.0 - elev * elev).max(0.0).sqrt();
        Vec3::new(
            self.sun_angle.cos() * horiz,
            elev,
            self.sun_angle.sin() * horiz,
        )
        .normalize()
    }

    fn try_carve_at_crosshair(&mut self) {
        let (forward, _, _) = self.player.basis();
        let eye = self.player.eye_position();
        let Some(hit) = self.world.raycast(eye, forward, CARVE_REACH_METERS) else {
            return;
        };

        let edits = self.world.carve_sphere(hit.voxel, CARVE_RADIUS_METERS);
        if edits.removed_voxels == 0 {
            return;
        }
        self.total_carved_voxels += edits.removed_voxels;

        let Some(state) = self.render.as_ref() else {
            return;
        };

        let dirty_slices: Vec<(u32, &[u8])> = edits
            .dirty_bricks
            .iter()
            .filter_map(|&idx| self.world.brick_slice_bytes(idx).map(|b| (idx, b)))
            .collect();
        let cleared_cells: Vec<(u32, u32)> = edits
            .cleared_grid_cells
            .iter()
            .map(|&gidx| (gidx, EMPTY_BRICK))
            .collect();

        if let Err(e) =
            state
                .pipeline
                .apply_stream_updates(&state.ctx, &dirty_slices, &cleared_cells)
        {
            eprintln!("[Mirugeng] GPU brick guncelleme hatasi: {e}");
        }
    }

    fn pump_streaming(&mut self) {
        let (forward, _, _) = self.player.basis();
        let delta = self.world.update_streaming(
            self.player.feet_pos.x,
            self.player.feet_pos.z,
            (forward.x, forward.z),
            4,
        );
        if delta.is_empty() {
            return;
        }
        let Some(state) = self.render.as_ref() else {
            return;
        };
        let dirty_slices: Vec<(u32, &[u8])> = delta
            .dirty_bricks
            .iter()
            .filter_map(|&idx| self.world.brick_slice_bytes(idx).map(|b| (idx, b)))
            .collect();
        if let Err(e) =
            state
                .pipeline
                .apply_stream_updates(&state.ctx, &dirty_slices, &delta.dirty_grid_cells)
        {
            eprintln!("[Mirugeng] GPU streaming yukleme hatasi: {e}");
        }
    }

    fn refresh_hud(&mut self, extent_w: u32, extent_h: u32) {
        let p = self.player.feet_pos;
        let vx = (p.x / VOXEL_SIZE_METERS).floor() as i32;
        let vy = (p.y / VOXEL_SIZE_METERS).floor() as i32;
        let vz = (p.z / VOXEL_SIZE_METERS).floor() as i32;
        let (forward, _, _) = self.player.basis();
        let eye = self.player.eye_position();
        let hit = self.world.raycast(eye, forward, CARVE_REACH_METERS);

        let active_bricks = self.world.active_bricks();
        let pool_cap = self.world.pool_capacity();
        let active_mb = (active_bricks * 512) as f32 / (1024.0 * 1024.0);
        let mode = if self.player.fly_mode {
            "FLY"
        } else {
            "PLAYER 2X1M"
        };
        let lock_str = if self.cursor_locked {
            "LOCKED"
        } else {
            "CLICK TO LOCK"
        };

        let l0 = "MIRUGENG 0.1  INFINITE STREAMING DDA";
        let l1 = format!(
            "FPS: {:.0} ({:.1} MS)  RES: {}X{}",
            self.current_fps, self.current_frame_ms, extent_w, extent_h
        );
        let l2 = format!(
            "XYZ: {:.1} {:.1} {:.1}M ({} {} {})",
            p.x, p.y, p.z, vx, vy, vz
        );
        let l3 = format!("MODE: {}  MOUSE: {}", mode, lock_str);
        let l4 = format!(
            "CHUNKS: {}  Q:{}  WIN: 128M + 550M FAR",
            self.world.loaded_chunk_count(),
            self.world.pending_chunk_count()
        );
        let l5 = format!(
            "POOL: {}/{} ({:.1} MB ACTIVE)",
            active_bricks, pool_cap, active_mb
        );
        let l6 = format!(
            "DRAWS: 1 COMPUTE + 1 BLIT  CARVED: {}",
            self.total_carved_voxels
        );
        let l7 = match hit {
            Some(h) => format!(
                "TARGET: {} [{} {} {}] ({:.1}M)",
                material::name(h.material),
                h.voxel[0],
                h.voxel[1],
                h.voxel[2],
                h.distance_meters
            ),
            None => "TARGET: NONE".to_string(),
        };
        let l8 = "LMB:CARVE 1M  F:FLY  F3:HUD  ESC:UNLOCK";

        self.hud_canvas.clear();
        self.hud_canvas.draw_line(0, l0, HUD_GOLD);
        self.hud_canvas.draw_line(1, &l1, HUD_GREEN);
        self.hud_canvas.draw_line(2, &l2, HUD_WHITE);
        self.hud_canvas.draw_line(3, &l3, HUD_WHITE);
        self.hud_canvas.draw_line(4, &l4, HUD_WHITE);
        self.hud_canvas.draw_line(5, &l5, HUD_WHITE);
        self.hud_canvas.draw_line(6, &l6, HUD_WHITE);
        self.hud_canvas.draw_line(7, &l7, HUD_GOLD);
        self.hud_canvas.draw_line(8, &l8, HUD_WHITE);

        if let Some(state) = self.render.as_mut() {
            state.pipeline.update_hud(self.hud_canvas.as_bytes());
        }
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f32().min(0.1);
        self.last_frame_time = now;

        self.player.update(dt, &self.pressed_keys, &self.world);
        self.pump_streaming();

        if self.carve_cooldown > 0.0 {
            self.carve_cooldown = (self.carve_cooldown - dt).max(0.0);
        }
        if self.left_mouse_held && self.cursor_locked && self.carve_cooldown <= 0.0 {
            self.try_carve_at_crosshair();
            self.carve_cooldown = CARVE_COOLDOWN_SECS;
        }

        if self.auto_sun {
            self.sun_angle += dt * 0.25;
        }
        if self.pressed_keys.contains(&KeyCode::BracketLeft) {
            self.sun_angle -= dt * 0.9;
        }
        if self.pressed_keys.contains(&KeyCode::BracketRight) {
            self.sun_angle += dt * 0.9;
        }
        let sun_dir = self.sun_direction();

        if self.show_hud && (self.total_frames == 0 || self.hud_timer.elapsed().as_secs_f32() >= 0.10) {
            if let Some(state) = self.render.as_ref() {
                let ext = state.ctx.swapchain.extent;
                self.refresh_hud(ext.width, ext.height);
                self.hud_timer = Instant::now();
            }
        }

        let Some(state) = self.render.as_mut() else {
            return;
        };

        let size = state.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        let frame = match state.ctx.begin_frame(size.width, size.height) {
            Ok(Some(f)) => f,
            Ok(None) => {
                let _ = state.pipeline.ensure_extent(&state.ctx);
                return;
            }
            Err(e) => {
                eprintln!("[Mirugeng] begin_frame hatasi: {e}");
                event_loop.exit();
                return;
            }
        };

        if let Err(e) = state.pipeline.ensure_extent(&state.ctx) {
            eprintln!("[Mirugeng] ensure_extent hatasi: {e}");
            event_loop.exit();
            return;
        }

        let (image_index, cmd) = frame;
        let extent = state.ctx.swapchain.extent;
        let aspect = extent.width as f32 / extent.height.max(1) as f32;
        let (forward, right, up) = self.player.basis();
        let [gx, gy, gz] = self.world.grid_dims();
        let [ox, oy, oz] = self.world.world_origin_bricks();

        // Aktif toroidal pencereye göre yerel kamera koordinatı (sıfır float hassasiyet kaybı)
        let origin_vox = Vec3::new(
            (ox * BRICK_DIM as i32) as f32,
            (oy * BRICK_DIM as i32) as f32,
            (oz * BRICK_DIM as i32) as f32,
        );
        let cam_pos_local_vox = self.player.eye_position() / VOXEL_SIZE_METERS - origin_vox;

        let push = RaymarchPushConstants {
            cam_pos_tan_half_fov: [
                cam_pos_local_vox.x,
                cam_pos_local_vox.y,
                cam_pos_local_vox.z,
                (self.player.fov_y_radians * 0.5).tan(),
            ],
            cam_forward_aspect: [forward.x, forward.y, forward.z, aspect],
            cam_right_time: [
                right.x,
                right.y,
                right.z,
                (now - self.start_time).as_secs_f32(),
            ],
            cam_up_pad: [up.x, up.y, up.z, if self.show_hud { 1.0 } else { 0.0 }],
            sun_dir_intensity: [sun_dir.x, sun_dir.y, sun_dir.z, 1.85],
            grid_dims_max_steps: [gx, gy, gz, (gx + gy + gz) * 2 + 16],
            world_origin_bricks: [ox, oy, oz, 0],
        };

        state
            .pipeline
            .record_and_blit(&state.ctx, cmd, image_index, &push);

        if let Err(e) = state
            .ctx
            .end_frame(image_index, cmd, size.width, size.height)
        {
            eprintln!("[Mirugeng] end_frame hatasi: {e}");
            event_loop.exit();
            return;
        }

        self.total_frames += 1;
        self.fps_frames += 1;
        if self.current_fps == 0.0 && dt > 1e-4 {
            self.current_fps = 1.0 / dt;
            self.current_frame_ms = dt * 1000.0;
        }
        let fps_elapsed = self.fps_timer.elapsed().as_secs_f32();
        if fps_elapsed >= 0.4 {
            self.current_fps = self.fps_frames as f32 / fps_elapsed;
            self.current_frame_ms = (fps_elapsed / self.fps_frames as f32) * 1000.0;
            self.fps_frames = 0;
            self.fps_timer = Instant::now();
        }

        if let Some(ref out_path) = self.screenshot_path {
            // FPS ve HUD değerlerinin oturması için 45. karede çek
            if self.total_frames == 45 {
                if let Some(state) = self.render.as_ref() {
                    match state.pipeline.readback_storage_rgba(&state.ctx) {
                        Ok((w, h, rgba)) => {
                            if let Err(e) = save_rgba_as_ppm(out_path, w, h, &rgba) {
                                eprintln!("[Mirugeng] Ekran goruntusu kaydedilemedi: {e}");
                            } else {
                                println!("[Mirugeng] Ekran goruntusu kaydedildi: {out_path} ({w}x{h})");
                            }
                        }
                        Err(e) => eprintln!("[Mirugeng] Readback hatasi: {e}"),
                    }
                }
                if self.max_frames.is_none() {
                    event_loop.exit();
                    return;
                }
            }
        }

        if let Some(limit) = self.max_frames {
            if self.total_frames >= limit {
                println!(
                    "[Mirugeng] {} kare basariyla cizildi, test modu sonlandiriliyor.",
                    self.total_frames
                );
                event_loop.exit();
            }
        }
    }
}

fn save_rgba_as_ppm(path: &str, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", width, height)?;
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for px in rgba.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    file.write_all(&rgb)?;
    Ok(())
}

impl ApplicationHandler for MirugengApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.render.is_some() {
            return;
        }

        let attrs = Window::default_attributes()
            .with_title("Mirugeng — Infinite Micro-Voxel Engine")
            .with_inner_size(LogicalSize::new(1280, 720));

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Pencere olusturulamadi"),
        );

        let size = window.inner_size();
        let ctx = VulkanContext::new(window.as_ref(), size.width, size.height)
            .expect("VulkanContext baslatilamadi");

        let pipeline = VoxelComputePipeline::new(
            &ctx,
            self.world.grid_slice(),
            self.world.brick_bytes(),
            self.world.pool_capacity(),
        )
        .expect("VoxelComputePipeline olusturulamadi");

        self.render = Some(RenderState {
            pipeline,
            ctx,
            window,
        });
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Focused(false) => {
                self.set_cursor_lock(false);
                self.pressed_keys.clear();
                self.right_mouse_looking = false;
            }
            WindowEvent::Resized(_) => {
                if let Some(state) = self.render.as_mut() {
                    state.ctx.resized = true;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.cursor_locked && !self.saw_raw_motion {
                    if self.ignore_next_warp {
                        self.ignore_next_warp = false;
                        return;
                    }
                    if let Some(state) = self.render.as_ref() {
                        let size = state.window.inner_size();
                        let cx = size.width as f64 * 0.5;
                        let cy = size.height as f64 * 0.5;
                        let dx = (position.x - cx) as f32;
                        let dy = (position.y - cy) as f32;
                        if dx.abs() > 0.5 || dy.abs() > 0.5 {
                            self.player.rotate(dx, dy);
                            self.ignore_next_warp = true;
                            let _ = state
                                .window
                                .set_cursor_position(PhysicalPosition::new(cx, cy));
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if code == KeyCode::Escape {
                                if self.cursor_locked {
                                    self.set_cursor_lock(false);
                                } else {
                                    event_loop.exit();
                                }
                                return;
                            }
                            if !event.repeat {
                                match code {
                                    KeyCode::KeyT => self.auto_sun = !self.auto_sun,
                                    KeyCode::KeyF => {
                                        self.player.fly_mode = !self.player.fly_mode;
                                        self.player.velocity = Vec3::ZERO;
                                    }
                                    KeyCode::F3 => self.show_hud = !self.show_hud,
                                    KeyCode::Tab => self.set_cursor_lock(!self.cursor_locked),
                                    _ => {}
                                }
                            }
                            self.pressed_keys.insert(code);
                        }
                        ElementState::Released => {
                            self.pressed_keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match button {
                MouseButton::Right => {
                    self.right_mouse_looking = state == ElementState::Pressed;
                }
                MouseButton::Left => {
                    if state == ElementState::Pressed {
                        if !self.cursor_locked {
                            self.set_cursor_lock(true);
                        } else {
                            self.left_mouse_held = true;
                            if self.carve_cooldown <= 0.0 {
                                self.try_carve_at_crosshair();
                                self.carve_cooldown = CARVE_COOLDOWN_SECS;
                            }
                        }
                    } else {
                        self.left_mouse_held = false;
                    }
                }
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.cursor_locked || self.right_mouse_looking {
                self.saw_raw_motion = true;
                self.player.rotate(dx as f32, dy as f32);
            }
        }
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
