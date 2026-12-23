//! 2.5D volume-conserving Virtual-Pipe Shallow Water Equations (SWE) fluid core
//! with ballistic waterfall particles and a quantized voxel/foam visual layer.
//!
//! Designed as a shader-agnostic simulation module matching Fluid Forge-style
//! voxel water behavior:
//! - Volume-conserving basin filling, flow around obstacles, and reflecting ripples
//! - Ballistic falling droplets when water spills over steep terrain cliffs
//! - Dynamic speed/lip/impact foam that decays naturally once water settles

#[cfg(test)]
use std::collections::HashSet;

use glam::{Vec2, Vec3};

use crate::chunk_streamer::ChunkKey;
use crate::greedy_mesher::{
    GreedyChunkMesh, VoxelVertex, GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M, MICRO_VOXEL_M,
};
use crate::material;

use super::EditableMicroWorld;
#[cfg(test)]
use super::WaterFlowTick;

const DIR_W: usize = 0;
const DIR_E: usize = 1;
const DIR_N: usize = 2;
const DIR_S: usize = 3;

const DIRS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

const WET_EPS: f32 = 1e-5;
const MAX_FRAME_DT: f32 = 0.05;
const SLEEP_CALM_TICKS: u32 = 16;

/// Tuning parameters for the virtual-pipe SWE solver, waterfall particles, and foam.
#[derive(Clone, Debug)]
pub struct SweConfig {
    pub gravity: f32,
    /// Caps effective pipe depth used in acceleration to keep deep pools cheap and CFL-stable.
    pub max_pipe_depth_m: f32,
    /// Courant stability limit (keep strictly below 1 / sqrt(2) ~= 0.707).
    pub cfl_limit: f32,
    pub max_substeps: u32,
    /// Exponential flux damping rate per second (lower = longer-lived reflecting ripples).
    pub flux_drag: f32,
    /// Terrain drop across a cell boundary treated as a waterfall cliff rather than a slope.
    pub waterfall_drop_threshold_m: f32,
    /// Water surface margin required above the lower surface before treating an edge as a cliff drop.
    pub waterfall_submerge_margin_m: f32,
    /// Minimum accumulated cliff volume before spawning a falling particle.
    pub min_particle_volume_m3: f32,
    pub max_particles: usize,
    pub max_particle_age_s: f32,
    pub min_vel_depth_m: f32,
    pub max_vel_mps: f32,
    pub foam_speed_threshold_mps: f32,
    pub foam_speed_gain: f32,
    pub foam_lip_gain: f32,
    pub foam_divergence_gain: f32,
    pub foam_impact_gain: f32,
    pub foam_decay_rate: f32,
    /// Vertical quantization step for stepped voxel ripple visuals.
    pub quantize_step_m: f32,
    pub min_visible_depth_m: f32,
    /// When true, water flows freely off the grid edges instead of reflecting off an invisible wall.
    pub open_boundary: bool,
}

impl Default for SweConfig {
    fn default() -> Self {
        Self {
            gravity: 9.81,
            max_pipe_depth_m: 0.25,
            cfl_limit: 0.42,
            max_substeps: 4,
            flux_drag: 1.18,
            waterfall_drop_threshold_m: 3.0 * MICRO_VOXEL_M,
            waterfall_submerge_margin_m: 0.5 * MICRO_VOXEL_M,
            min_particle_volume_m3: 0.00005,
            max_particles: 1536,
            max_particle_age_s: 4.0,
            min_vel_depth_m: 0.02,
            max_vel_mps: 6.0,
            foam_speed_threshold_mps: 0.45,
            foam_speed_gain: 1.8,
            foam_lip_gain: 4.5,
            foam_divergence_gain: 2.2,
            foam_impact_gain: 1800.0,
            foam_decay_rate: 2.8,
            quantize_step_m: MICRO_VOXEL_M,
            min_visible_depth_m: 0.016,
            open_boundary: true,
        }
    }
}

/// Single heightfield fluid cell (ready to extend into layered cells later if needed).
#[derive(Clone, Copy, Debug, Default)]
pub struct SweCell {
    pub terrain_h: f32,
    pub water_depth: f32,
    /// Depth-rate outflow fluxes (m/s) across [W, E, N, S].
    pub flux: [f32; 4],
    pub vel: Vec2,
    pub foam: f32,
    pub active_flow: bool,
    /// Small volume waiting on a cliff edge until it meets `min_particle_volume_m3`.
    pub(super) drop_accum: f32,
    pub(super) drop_dir: u8,
    pub(super) drop_launch_speed: f32,
    pub(super) drop_height: f32,
}

/// Airborne volume packet spawned when water pours over a steep edge.
#[derive(Clone, Copy, Debug)]
pub struct WaterfallParticle {
    pub id: u32,
    pub pos: Vec3,
    pub vel: Vec3,
    pub volume: f32,
    pub age: f32,
}

/// Quantized water column ready for flat-colored box/greedy debug rendering.
#[derive(Clone, Copy, Debug)]
pub struct QuantizedWaterColumn {
    pub gx: usize,
    pub gz: usize,
    pub x_m: f32,
    pub z_m: f32,
    pub base_y_m: f32,
    pub top_y_m: f32,
    pub depth_vox: u32,
    pub foam: f32,
}

/// White/light-blue cube instance representing foam crests or falling waterfall packets.
#[derive(Clone, Copy, Debug)]
pub struct FoamCube {
    pub id: u32,
    pub pos: Vec3,
    pub size_m: f32,
    pub intensity: f32,
    pub is_airborne: bool,
}

/// Shader-independent visual snapshot emitted by `FluidSweGrid::build_visual_snapshot`.
#[derive(Clone, Debug, Default)]
pub struct SweVisualSnapshot {
    pub water_columns: Vec<QuantizedWaterColumn>,
    pub foam_cubes: Vec<FoamCube>,
}

/// Per-tick diagnostics returned by `step` / `step_with_world`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SweStepStats {
    pub substeps: u32,
    pub active_particles: usize,
    pub max_speed_mps: f32,
    pub max_foam: f32,
    pub sleeping: bool,
}

/// Constant-head water source that keeps a cell topped up to `target_surface_y`.
#[derive(Clone, Copy, Debug)]
pub struct SweSource {
    pub gx: usize,
    pub gz: usize,
    pub target_surface_y: f32,
}

/// Self-contained 2.5D virtual-pipe shallow-water simulation grid.
pub struct FluidSweGrid {
    origin_m: Vec3,
    width: usize,
    depth: usize,
    cell_size_m: f32,
    cell_area_m2: f32,
    pub config: SweConfig,
    cells: Vec<SweCell>,
    depth_delta: Vec<f32>,
    lip_active: Vec<bool>,
    particles: Vec<WaterfallParticle>,
    sources: Vec<SweSource>,
    #[cfg(test)]
    last_vis_base: Vec<i32>,
    #[cfg(test)]
    last_vis_top: Vec<i32>,
    last_mesh_top_vy: Vec<i32>,
    terrain_synced: Vec<bool>,
    is_active: bool,
    calm_ticks: u32,
    next_particle_id: u32,
    active_aabb: (usize, usize, usize, usize),
    prev_mesh_aabb: (usize, usize, usize, usize),
    mesh_bounds_buf: Vec<Option<(i32, i32)>>,
    mesh_buckets_buf: std::collections::HashMap<(i32, i32, i32), GreedyChunkMesh>,
    mesh_has_emitted_once: bool,
    last_waterfall_sig: u64,
}

impl FluidSweGrid {
    pub fn new(
        origin_m: Vec3,
        width: usize,
        depth: usize,
        cell_size_m: f32,
        config: SweConfig,
    ) -> Self {
        let len = width.saturating_mul(depth);
        let safe_size = cell_size_m.max(MICRO_VOXEL_M * 0.5);
        Self {
            origin_m,
            width,
            depth,
            cell_size_m: safe_size,
            cell_area_m2: safe_size * safe_size,
            cells: vec![SweCell::default(); len],
            depth_delta: vec![0.0; len],
            lip_active: vec![false; len],
            particles: Vec::with_capacity(config.max_particles.min(512)),
            sources: Vec::new(),
            #[cfg(test)]
            last_vis_base: vec![0; len],
            #[cfg(test)]
            last_vis_top: vec![-1; len],
            last_mesh_top_vy: vec![i32::MIN; len],
            terrain_synced: vec![false; len],
            config,
            is_active: false,
            calm_ticks: 0,
            next_particle_id: 1,
            active_aabb: (0, width.saturating_sub(1), 0, depth.saturating_sub(1)),
            prev_mesh_aabb: (0, width.saturating_sub(1), 0, depth.saturating_sub(1)),
            mesh_bounds_buf: vec![None; len],
            mesh_buckets_buf: std::collections::HashMap::new(),
            mesh_has_emitted_once: false,
            last_waterfall_sig: 0,
        }
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.width
    }

    #[inline]
    pub fn depth(&self) -> usize {
        self.depth
    }

    #[inline]
    pub fn cell_size_m(&self) -> f32 {
        self.cell_size_m
    }

    #[inline]
    pub fn origin_m(&self) -> Vec3 {
        self.origin_m
    }

    #[inline]
    pub fn grid_size_m(&self) -> f32 {
        self.width as f32 * self.cell_size_m
    }

    /// Samples cell flow speeds into an exact 96x96 `u8` heatmap (`0` = still, `255` = fast)
    /// packed 4 bytes per `u32` (9216 bytes = 576 `uvec4`) for live GPU water debug coloring.
    pub fn sample_debug_speed_96x96(&self) -> [[u32; 4]; 576] {
        let mut out = [[0u32; 4]; 576];
        if self.width == 0 || self.depth == 0 {
            return out;
        }
        let stride = self.width.min(96);
        let rows = self.depth.min(96);
        for dz in 0..rows {
            let gz = dz * self.depth / rows;
            for dx in 0..stride {
                let gx = dx * self.width / stride;
                let c = self.cells[gz * self.width + gx];
                let q = if c.water_depth >= self.config.min_visible_depth_m {
                    ((c.vel.length() / 2.2).clamp(0.0, 1.0) * 255.0).round() as u32
                } else {
                    0
                };
                let idx = dz * stride + dx;
                out[idx / 16][(idx % 16) / 4] |= q << ((idx % 4) * 8);
            }
        }
        out
    }

    /// Adds or updates a constant-head water source at `(gx, gz)` maintaining `target_surface_y`.
    pub fn add_constant_head_source(&mut self, gx: usize, gz: usize, target_surface_y: f32) {
        if gx >= self.width || gz >= self.depth {
            return;
        }
        if let Some(existing) = self.sources.iter_mut().find(|s| s.gx == gx && s.gz == gz) {
            existing.target_surface_y = target_surface_y;
        } else {
            self.sources.push(SweSource {
                gx,
                gz,
                target_surface_y,
            });
        }
        self.wake();
    }

    /// Removes all constant-head water sources.
    pub fn clear_sources(&mut self) {
        self.sources.clear();
    }

    #[inline]
    pub fn sources(&self) -> &[SweSource] {
        &self.sources
    }

    #[inline]
    pub fn active_particles(&self) -> usize {
        self.particles.len()
    }

    #[inline]
    pub fn is_sleeping(&self) -> bool {
        !self.is_active
    }

    #[inline]
    fn idx(&self, gx: usize, gz: usize) -> usize {
        gz * self.width + gx
    }

    #[inline]
    pub fn cell(&self, gx: usize, gz: usize) -> Option<&SweCell> {
        if gx < self.width && gz < self.depth {
            Some(&self.cells[self.idx(gx, gz)])
        } else {
            None
        }
    }

    #[inline]
    fn cell_center_xz(&self, gx: usize, gz: usize) -> (f32, f32) {
        (
            self.origin_m.x + (gx as f32 + 0.5) * self.cell_size_m,
         self.origin_m.z + (gz as f32 + 0.5) * self.cell_size_m,
        )
    }

    #[inline]
    pub fn world_to_cell(&self, pos_m: Vec3) -> Option<(usize, usize)> {
        let gx = ((pos_m.x - self.origin_m.x) / self.cell_size_m).floor() as i32;
        let gz = ((pos_m.z - self.origin_m.z) / self.cell_size_m).floor() as i32;
        if gx >= 0 && gz >= 0 && (gx as usize) < self.width && (gz as usize) < self.depth {
            Some((gx as usize, gz as usize))
        } else {
            None
        }
    }

    #[inline]
    pub fn wake(&mut self) {
        self.is_active = true;
        self.calm_ticks = 0;
    }

    /// Sets the solid terrain height for a single grid cell (in world meters).
    pub fn set_terrain_height(&mut self, gx: usize, gz: usize, height_m: f32) {
        if gx >= self.width || gz >= self.depth {
            return;
        }
        let i = self.idx(gx, gz);
        self.cells[i].terrain_h = height_m;
        self.terrain_synced[i] = true;
        self.wake();
    }

    /// Updates terrain column heights directly from `EditableMicroWorld` within a grid AABB
    /// (call only for dirty/edited regions rather than the entire map each frame).
    pub fn sync_terrain_from_world(
        &mut self,
        world: &EditableMicroWorld,
        min_gx: usize,
        max_gx: usize,
        min_gz: usize,
        max_gz: usize,
        y_min_vox: i32,
        y_max_vox: i32,
    ) {
        if self.width == 0 || self.depth == 0 || y_min_vox > y_max_vox {
            return;
        }
        let cs = GREEDY_CHUNK_SIZE as i32;
        let gx0 = min_gx.min(self.width - 1);
        let gx1 = max_gx.min(self.width - 1);
        let gz0 = min_gz.min(self.depth - 1);
        let gz1 = max_gz.min(self.depth - 1);

        let mut cached_ck = (i32::MIN, i32::MIN, i32::MIN);
        let mut cached_chunk_exists = false;

        let mut sample_vox = |vx: i32, vy: i32, vz: i32| -> (bool, u8) {
            let ck = (vx.div_euclid(cs), vy.div_euclid(cs), vz.div_euclid(cs));
            if ck != cached_ck {
                cached_ck = ck;
                cached_chunk_exists = world.chunks.contains_key(&ck);
            }
            if !cached_chunk_exists {
                return (false, material::AIR);
            }
            (true, world.get_voxel(vx, vy, vz))
        };

        for gz in gz0..=gz1 {
            let z_m0 = self.origin_m.z + gz as f32 * self.cell_size_m;
            let z_m1 = z_m0 + self.cell_size_m;
            let vz0 = (z_m0 / MICRO_VOXEL_M).floor() as i32;
            let vz1 = ((z_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

            for gx in gx0..=gx1 {
                let x_m0 = self.origin_m.x + gx as f32 * self.cell_size_m;
                let x_m1 = x_m0 + self.cell_size_m;
                let vx0 = (x_m0 / MICRO_VOXEL_M).floor() as i32;
                let vx1 = ((x_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

                let i = self.idx(gx, gz);
                let old_h = self.cells[i].terrain_h;
                let was_synced = self.terrain_synced[i];

                // Overhang / pit fix: `old_h` is the top face `(vy + 1) * MICRO_VOXEL_M`,
                // so the last solid voxel is `(old_h / MICRO_VOXEL_M).floor() as i32 - 1`.
                let mut scan_y_max = y_max_vox;
                if was_synced && old_h > y_min_vox as f32 * MICRO_VOXEL_M {
                    let old_top_vy = (old_h / MICRO_VOXEL_M).floor() as i32 - 1;
                    if old_top_vy >= y_min_vox && old_top_vy <= y_max_vox {
                        let mut any_solid_at_old = false;
                        for vz in vz0..=vz1 {
                            for vx in vx0..=vx1 {
                                let (exists, mat) = sample_vox(vx, old_top_vy, vz);
                                if exists && mat != material::AIR && mat != material::WATER {
                                    any_solid_at_old = true;
                                    break;
                                }
                            }
                            if any_solid_at_old {
                                break;
                            }
                        }
                        if !any_solid_at_old {
                            scan_y_max = old_top_vy;
                        }
                    }
                }

                // Take the highest solid voxel in the cell footprint so thin 1-voxel walls seal water.
                let mut highest_solid_vy: Option<i32> = None;
                for vz in vz0..=vz1 {
                    for vx in vx0..=vx1 {
                        let mut vy = scan_y_max;
                        while vy >= y_min_vox {
                            if let Some(best) = highest_solid_vy {
                                if vy <= best {
                                    break;
                                }
                            }
                            let (exists, mat) = sample_vox(vx, vy, vz);
                            if !exists {
                                let cy = vy.div_euclid(cs);
                                vy = cy * cs - 1;
                                continue;
                            }
                            if mat != material::AIR && mat != material::WATER {
                                highest_solid_vy = Some(vy);
                                break;
                            }
                            vy -= 1;
                        }
                    }
                }

                let h_m = highest_solid_vy
                    .map(|vy| (vy + 1) as f32 * MICRO_VOXEL_M)
                    .unwrap_or(y_min_vox as f32 * MICRO_VOXEL_M);
                self.terrain_synced[i] = true;
                if (old_h - h_m).abs() > 1e-5 {
                    self.cells[i].terrain_h = h_m;
                    self.cells[i].flux = [0.0; 4];
                    self.cells[i].drop_accum = 0.0;
                    self.cells[i].active_flow = false;
                    self.wake();
                }
            }
        }
    }

    /// Fills every cell below `water_level_m` up to that elevation (useful for lakes or sea level).
    pub fn fill_up_to_elevation(&mut self, water_level_m: f32) {
        let mut changed = false;
        for cell in &mut self.cells {
            if cell.terrain_h < water_level_m {
                let d = water_level_m - cell.terrain_h;
                if (cell.water_depth - d).abs() > 1e-5 {
                    cell.water_depth = d;
                    changed = true;
                }
            }
        }
        if changed {
            self.wake();
        }
    }

    /// Convenience helper using the world's `LANDSCAPE_WATER_Y_M` sea elevation.
    pub fn fill_sea_level(&mut self) {
        self.fill_up_to_elevation(LANDSCAPE_WATER_Y_M);
    }

    /// Injects exact volume (m^3) into a grid cell. Returns the volume actually inserted.
    pub fn add_water_volume_at(&mut self, gx: usize, gz: usize, volume_m3: f32) -> f32 {
        if gx >= self.width || gz >= self.depth || volume_m3 <= 0.0 {
            return 0.0;
        }
        let i = self.idx(gx, gz);
        self.cells[i].water_depth += volume_m3 / self.cell_area_m2;
        self.wake();
        volume_m3
    }

    /// Adds a smooth bell-shaped water mound (ideal for buckets, splashes, or wave impulses).
    /// Returns the total volume (m^3) injected.
    pub fn add_water_depth_circle(
        &mut self,
        center_m: Vec3,
        radius_m: f32,
        peak_depth_m: f32,
    ) -> f32 {
        if radius_m <= 0.0 || peak_depth_m <= 0.0 || self.width == 0 || self.depth == 0 {
            return 0.0;
        }
        let r_sq = radius_m * radius_m;
        let min_gx = (((center_m.x - radius_m - self.origin_m.x) / self.cell_size_m).floor() as i32)
        .clamp(0, self.width as i32 - 1) as usize;
        let max_gx = (((center_m.x + radius_m - self.origin_m.x) / self.cell_size_m).ceil() as i32)
        .clamp(0, self.width as i32 - 1) as usize;
        let min_gz = (((center_m.z - radius_m - self.origin_m.z) / self.cell_size_m).floor() as i32)
        .clamp(0, self.depth as i32 - 1) as usize;
        let max_gz = (((center_m.z + radius_m - self.origin_m.z) / self.cell_size_m).ceil() as i32)
        .clamp(0, self.depth as i32 - 1) as usize;

        let mut added_vol = 0.0f32;
        for gz in min_gz..=max_gz {
            for gx in min_gx..=max_gx {
                let (cx, cz) = self.cell_center_xz(gx, gz);
                let dx = cx - center_m.x;
                let dz = cz - center_m.z;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq <= r_sq {
                    let t = 1.0 - dist_sq / r_sq;
                    let dd = peak_depth_m * t * t;
                    let i = self.idx(gx, gz);
                    self.cells[i].water_depth += dd;
                    added_vol += dd * self.cell_area_m2;
                }
            }
        }
        if added_vol > 0.0 {
            self.wake();
        }
        added_vol
    }

    /// Triggers a splash impulse (surface dip/ring foam) on wet cells without changing total volume.
    pub fn apply_foam_splash(&mut self, center_m: Vec3, radius_m: f32, foam_amount: f32) {
        if radius_m <= 0.0 || foam_amount <= 0.0 || self.width == 0 || self.depth == 0 {
            return;
        }
        let r_sq = radius_m * radius_m;
        for gz in 0..self.depth {
            for gx in 0..self.width {
                let (cx, cz) = self.cell_center_xz(gx, gz);
                let dx = cx - center_m.x;
                let dz = cz - center_m.z;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq <= r_sq {
                    let i = self.idx(gx, gz);
                    if self.cells[i].water_depth > WET_EPS {
                        let w = 1.0 - (dist_sq / r_sq).sqrt();
                        self.cells[i].foam = (self.cells[i].foam + foam_amount * w).min(1.0);
                    }
                }
            }
        }
        self.wake();
    }

    /// Returns exact total water volume (m^3) across the grid, cliff accumulators, and airborne particles.
    pub fn total_water_volume(&self) -> f64 {
        let mut sum = 0.0f64;
        let area = self.cell_area_m2 as f64;
        for cell in &self.cells {
            sum += cell.water_depth as f64 * area + cell.drop_accum as f64;
        }
        for p in &self.particles {
            sum += p.volume as f64;
        }
        sum
    }

    /// Advances the simulation without external 3D voxel collision lookups.
    pub fn step(&mut self, dt_s: f32) -> SweStepStats {
        self.step_internal(dt_s, None)
    }

    /// Advances the simulation with 3D solid voxel collision checks for falling waterfall particles.
    pub fn step_with_world(&mut self, dt_s: f32, world: &EditableMicroWorld) -> SweStepStats {
        self.step_internal(dt_s, Some(world))
    }

    fn step_internal(&mut self, dt_s: f32, world: Option<&EditableMicroWorld>) -> SweStepStats {
        if !self.is_active || !dt_s.is_finite() || dt_s <= 0.0 || self.width == 0 || self.depth == 0
        {
            return SweStepStats {
                substeps: 0,
                active_particles: self.particles.len(),
                max_speed_mps: 0.0,
                max_foam: 0.0,
                sleeping: !self.is_active,
            };
        }

        let clamped_dt = dt_s.min(MAX_FRAME_DT);
        let max_wave_speed = (self.config.gravity * self.config.max_pipe_depth_m).sqrt();
        let safe_sub_dt = (self.config.cfl_limit * self.cell_size_m) / max_wave_speed.max(0.25);
        let substeps = ((clamped_dt / safe_sub_dt).ceil() as u32)
        .clamp(1, self.config.max_substeps.max(1));
        let sub_dt = clamped_dt / substeps as f32;

        let mut last_stats = SweStepStats::default();
        for _ in 0..substeps {
            last_stats = self.step_substep(sub_dt, world);
        }
        last_stats.substeps = substeps;

        let has_source_deficit = self.sources.iter().any(|s| {
            let c = self.cells[s.gz * self.width + s.gx];
            (s.target_surface_y - (c.terrain_h + c.water_depth)) > 1e-4
        });

        if !has_source_deficit
            && last_stats.active_particles == 0
            && last_stats.max_speed_mps < 0.015
            && last_stats.max_foam < 0.003
            && self.max_wet_surface_diff() < 0.001
        {
            self.calm_ticks += 1;
            if self.calm_ticks >= SLEEP_CALM_TICKS {
                self.is_active = false;
                last_stats.sleeping = true;
            }
        } else {
            self.calm_ticks = 0;
        }

            last_stats
    }

    fn max_wet_surface_diff(&self) -> f32 {
        let mut max_diff = 0.0f32;
        let w = self.width;
        let d = self.depth;
        if w == 0 || d == 0 {
            return 0.0;
        }
        let (ax0, ax1, az0, az1) = self.active_aabb;
        let gx0 = ax0.saturating_sub(1);
        let gx1 = (ax1 + 1).min(w - 1);
        let gz0 = az0.saturating_sub(1);
        let gz1 = (az1 + 1).min(d - 1);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let i = gz * w + gx;
                let ci = self.cells[i];
                if ci.water_depth <= WET_EPS {
                    continue;
                }
                let hi = ci.terrain_h + ci.water_depth;
                if gx + 1 < w {
                    let cj = self.cells[i + 1];
                    if cj.water_depth > WET_EPS || cj.terrain_h < hi {
                        let diff = (hi - (cj.terrain_h + cj.water_depth)).abs();
                        max_diff = max_diff.max(diff);
                    }
                }
                if gz + 1 < d {
                    let cj = self.cells[i + w];
                    if cj.water_depth > WET_EPS || cj.terrain_h < hi {
                        let diff = (hi - (cj.terrain_h + cj.water_depth)).abs();
                        max_diff = max_diff.max(diff);
                    }
                }
            }
        }
        max_diff
    }

    fn emit_particle_or_deposit(
        particles: &mut Vec<WaterfallParticle>,
        next_particle_id: &mut u32,
        max_particles: usize,
        cell_size_m: f32,
        pos: Vec3,
        vel: Vec3,
        volume: f32,
    ) -> bool {
        if volume <= 0.0 {
            return true;
        }
        if particles.len() < max_particles {
            let id = *next_particle_id;
            *next_particle_id = next_particle_id.wrapping_add(1).max(1);
            particles.push(WaterfallParticle {
                id,
                pos,
                vel,
                volume,
                age: 0.0,
            });
            return true;
        }
        // Pool full: merge into a nearby recently spawned packet to preserve exact volume.
        let merge_rad_sq = (cell_size_m * 1.5) * (cell_size_m * 1.5);
        let scan_start = particles.len().saturating_sub(64);
        for p in particles[scan_start..].iter_mut().rev() {
            if p.age < 0.1 && p.pos.distance_squared(pos) <= merge_rad_sq {
                let total_v = p.volume + volume;
                let w = volume / total_v;
                p.pos = p.pos * (1.0 - w) + pos * w;
                p.vel = p.vel * (1.0 - w) + vel * w;
                p.volume = total_v;
                return true;
            }
        }
        false
    }

    fn step_substep(&mut self, dt: f32, world: Option<&EditableMicroWorld>) -> SweStepStats {
        let w = self.width;
        let d = self.depth;
        let l = self.cell_size_m;
        let inv_l2 = 1.0 / self.cell_area_m2;
        let area = self.cell_area_m2;
        let damp = (-self.config.flux_drag * dt).exp();
        let g = self.config.gravity;
        let max_pipe_d = self.config.max_pipe_depth_m;
        let drop_thresh = self.config.waterfall_drop_threshold_m;
        let submerge_margin = self.config.waterfall_submerge_margin_m;
        let min_p_vol = self.config.min_particle_volume_m3;
        let max_particles = self.config.max_particles;
        let foam_decay = (-self.config.foam_decay_rate * dt).exp();

        // Constant-head sources: top up any cell whose surface is below target_surface_y.
        // Note: on `open_boundary = true` flat terrain water drains off the grid edge, so
        // keeping sources active runs continuously until Shift+Right-Click clears them;
        // inside a basin/pit, deficit drops to 0 once full and the grid sleeps.
        for s in &self.sources {
            let c = &mut self.cells[s.gz * w + s.gx];
            let deficit = s.target_surface_y - (c.terrain_h + c.water_depth);
            if deficit > 1e-4 {
                c.water_depth += deficit;
            }
        }

        // Track active AABB (wet/foam/drop cells + source coordinates).
        let mut min_gx = w;
        let mut max_gx = 0usize;
        let mut min_gz = d;
        let mut max_gz = 0usize;
        let mut has_active = false;
        for gz in 0..d {
            let row = gz * w;
            for gx in 0..w {
                let c = self.cells[row + gx];
                if c.water_depth > WET_EPS || c.drop_accum > 0.0 || c.foam > 0.003 {
                    has_active = true;
                    if gx < min_gx { min_gx = gx; }
                    if gx > max_gx { max_gx = gx; }
                    if gz < min_gz { min_gz = gz; }
                    if gz > max_gz { max_gz = gz; }
                }
            }
        }
        for s in &self.sources {
            has_active = true;
            if s.gx < min_gx { min_gx = s.gx; }
            if s.gx > max_gx { max_gx = s.gx; }
            if s.gz < min_gz { min_gz = s.gz; }
            if s.gz > max_gz { max_gz = s.gz; }
        }

        let mut particles = std::mem::take(&mut self.particles);
        let mut max_speed = 0.0f32;
        let mut max_foam = 0.0f32;

        if has_active {
            let min_gx = min_gx.saturating_sub(1);
            let max_gx = (max_gx + 1).min(w - 1);
            let min_gz = min_gz.saturating_sub(1);
            let max_gz = (max_gz + 1).min(d - 1);
            self.active_aabb = (min_gx, max_gx, min_gz, max_gz);

            // Batch lazy terrain sync by contiguous unsynced horizontal runs per row.
            if let Some(wld) = world {
                let ref_y = self
                    .sources
                    .first()
                    .map(|s| s.target_surface_y)
                    .unwrap_or(self.origin_m.y);
                let y0_default = ((ref_y - 2.5) / MICRO_VOXEL_M).floor() as i32;
                let y1_default = ((ref_y + 2.5) / MICRO_VOXEL_M).ceil() as i32;
                for gz in min_gz..=max_gz {
                    let mut gx = min_gx;
                    while gx <= max_gx {
                        if self.terrain_synced[gz * w + gx] {
                            gx += 1;
                            continue;
                        }
                        let run_x0 = gx;
                        while gx + 1 <= max_gx && !self.terrain_synced[gz * w + gx + 1] {
                            gx += 1;
                        }
                        let run_x1 = gx;
                        let mut nh_min = f32::INFINITY;
                        let mut nh_max = f32::NEG_INFINITY;
                        for rx in run_x0..=run_x1 {
                            for &(dx, dz) in &DIRS {
                                let nx = rx as i32 + dx;
                                let nz = gz as i32 + dz;
                                if nx >= 0 && nz >= 0 && (nx as usize) < w && (nz as usize) < d {
                                    let ni = (nz as usize) * w + nx as usize;
                                    if self.terrain_synced[ni] {
                                        let h = self.cells[ni].terrain_h;
                                        nh_min = nh_min.min(h);
                                        nh_max = nh_max.max(h);
                                    }
                                }
                            }
                        }
                        let (y0, y1) = if nh_min <= nh_max {
                            (
                                ((nh_min - 2.5) / MICRO_VOXEL_M).floor() as i32,
                                ((nh_max + 2.5) / MICRO_VOXEL_M).ceil() as i32,
                            )
                        } else {
                            (y0_default, y1_default)
                        };
                        self.sync_terrain_from_world(wld, run_x0, run_x1, gz, gz, y0, y1);
                        gx += 1;
                    }
                }
            }

            // Pass 1 — Update directional outflow fluxes with CFL scaling (no negative depth).
            for gz in min_gz..=max_gz {
                for gx in min_gx..=max_gx {
                    let i = gz * w + gx;
                    let di = self.cells[i].water_depth;
                    if di <= WET_EPS {
                        self.cells[i].flux = [0.0; 4];
                        continue;
                    }

                    let hi = self.cells[i].terrain_h + di;
                    let d_eff = di.min(max_pipe_d);
                    let pipe_k = dt * g * d_eff * inv_l2;
                    let mut f = self.cells[i].flux;

                    for dir in 0..4 {
                        let nx = gx as i32 + DIRS[dir].0;
                        let nz = gz as i32 + DIRS[dir].1;
                        if nx < 0 || nz < 0 || nx >= w as i32 || nz >= d as i32 {
                            if self.config.open_boundary {
                                f[dir] = (damp * f[dir] + pipe_k * di).max(0.0);
                            } else {
                                f[dir] = 0.0;
                            }
                            continue;
                        }
                        let ni = (nz as usize) * w + nx as usize;
                        let nb = self.cells[ni].terrain_h;
                        let nd = self.cells[ni].water_depth;
                        if nd <= WET_EPS && nb >= hi {
                            // Solid dry wall higher than water surface: reflect cleanly.
                            f[dir] = 0.0;
                            continue;
                        }
                        let dh = hi - (nb + nd);
                        f[dir] = (damp * f[dir] + pipe_k * dh).max(0.0);
                    }

                    let sum_out = f[0] + f[1] + f[2] + f[3];
                    if sum_out > 0.0 {
                        let max_out_rate = di / dt;
                        if sum_out > max_out_rate {
                            let scale = max_out_rate / sum_out;
                            f[0] *= scale;
                            f[1] *= scale;
                            f[2] *= scale;
                            f[3] *= scale;
                        }
                    }
                    self.cells[i].flux = f;
                }
            }

            // Pass 2 — Move volume across cell edges or into waterfall particles.
            for gz in min_gz..=max_gz {
                let row = gz * w;
                self.depth_delta[row + min_gx..=row + max_gx].fill(0.0);
                self.lip_active[row + min_gx..=row + max_gx].fill(false);
            }

            for gz in min_gz..=max_gz {
                for gx in min_gx..=max_gx {
                    let i = gz * w + gx;
                    let mut remaining_d = self.cells[i].water_depth;
                    if remaining_d <= WET_EPS {
                        continue;
                    }
                    let bi = self.cells[i].terrain_h;
                    let f = self.cells[i].flux;
                    let (cx, cz) = self.cell_center_xz(gx, gz);

                    for dir in 0..4 {
                        let q = f[dir];
                        if q <= 0.0 || remaining_d <= 0.0 {
                            continue;
                        }
                        let nx = gx as i32 + DIRS[dir].0;
                        let nz = gz as i32 + DIRS[dir].1;
                        if nx < 0 || nz < 0 || nx >= w as i32 || nz >= d as i32 {
                            if self.config.open_boundary {
                                let dd = (q * dt).min(remaining_d);
                                if dd > 0.0 {
                                    remaining_d -= dd;
                                    self.depth_delta[i] -= dd;
                                }
                            }
                            continue;
                        }
                        let dd = (q * dt).min(remaining_d);
                        if dd <= 0.0 {
                            continue;
                        }
                        remaining_d -= dd;
                        self.depth_delta[i] -= dd;

                        let ni = (nz as usize) * w + nx as usize;
                        let nb = self.cells[ni].terrain_h;
                        let nh = nb + self.cells[ni].water_depth;
                        let is_cliff = (bi - nb) >= drop_thresh && bi > nh + submerge_margin;

                        if is_cliff {
                            if self.cells[i].water_depth < self.config.min_visible_depth_m {
                                let rem = self.cells[i].drop_accum;
                                self.cells[i].drop_accum = 0.0;
                                self.depth_delta[ni] += dd + rem * inv_l2;
                                continue;
                            }
                            self.lip_active[i] = true;
                            let cell = &mut self.cells[i];
                            cell.drop_accum += dd * area;
                            cell.drop_dir = dir as u8;
                            let avg_d = cell.water_depth.max(self.config.min_vel_depth_m);
                            cell.drop_launch_speed = (q * l / avg_d).clamp(0.45, 2.5);
                            cell.drop_height = bi + 0.5 * cell.water_depth.max(0.02);

                            if cell.drop_accum >= min_p_vol {
                                let vol = cell.drop_accum;
                                cell.drop_accum = 0.0;
                                let dvec = DIRS[dir];
                                let mut h = (gx as u32)
                                    .wrapping_mul(374_761_393)
                                    .wrapping_add((gz as u32).wrapping_mul(668_265_263))
                                    .wrapping_add((particles.len() as u32).wrapping_mul(2_246_822_519));
                                h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
                                h ^= h >> 16;
                                let lat_jitter = (((h & 0xFF) as f32 / 255.0) * 2.0 - 1.0) * 0.22 * l;
                                let speed_mult = 0.82 + (((h >> 8) & 0xFF) as f32 / 255.0) * 0.36;
                                let perp_x = -dvec.1 as f32;
                                let perp_z = dvec.0 as f32;
                                let pos = Vec3::new(
                                    cx + dvec.0 as f32 * l * 0.55 + perp_x * lat_jitter,
                                    cell.drop_height,
                                    cz + dvec.1 as f32 * l * 0.55 + perp_z * lat_jitter,
                                );
                                let launch = cell.drop_launch_speed * speed_mult;
                                let vel = Vec3::new(
                                    dvec.0 as f32 * launch,
                                    -0.35,
                                    dvec.1 as f32 * launch,
                                );
                                if !Self::emit_particle_or_deposit(
                                    &mut particles,
                                    &mut self.next_particle_id,
                                    max_particles,
                                    l,
                                    pos,
                                    vel,
                                    vol,
                                ) {
                                    // Pool saturated: deposit directly to lower cell to preserve volume.
                                    self.depth_delta[ni] += vol * inv_l2;
                                }
                            }
                        } else {
                            self.depth_delta[ni] += dd;
                        }
                    }
                }
            }

            // Pass 3 — Apply depth deltas, update velocity, generate and decay foam.
            let mut overflow: Vec<(usize, f32)> = Vec::new();

            for gz in min_gz..=max_gz {
                for gx in min_gx..=max_gx {
                    let i = gz * w + gx;
                    let prev_d = self.cells[i].water_depth;
                    let new_d = (prev_d + self.depth_delta[i]).max(0.0);

                    let q_w_in = if gx > 0 { self.cells[i - 1].flux[DIR_E] } else { 0.0 };
                    let q_e_in = if gx + 1 < w { self.cells[i + 1].flux[DIR_W] } else { 0.0 };
                    let q_n_in = if gz > 0 { self.cells[i - w].flux[DIR_S] } else { 0.0 };
                    let q_s_in = if gz + 1 < d { self.cells[i + w].flux[DIR_N] } else { 0.0 };

                    let f = self.cells[i].flux;
                    let lip = self.lip_active[i];
                    let cell = &mut self.cells[i];
                    cell.water_depth = new_d;
                    cell.active_flow = (f[0] + f[1] + f[2] + f[3]) > 0.01 || lip;

                    // Flush residual cliff droplet once the upper cell drains completely.
                    if new_d <= WET_EPS && cell.drop_accum > 0.0 {
                        let vol = cell.drop_accum;
                        cell.drop_accum = 0.0;
                        let dir = (cell.drop_dir as usize).min(3);
                        let dvec = DIRS[dir];
                        let (cx, cz) = (
                            self.origin_m.x + (gx as f32 + 0.5) * l,
                            self.origin_m.z + (gz as f32 + 0.5) * l,
                        );
                        let pos = Vec3::new(
                            cx + dvec.0 as f32 * l * 0.55,
                            cell.drop_height.max(cell.terrain_h + 0.02),
                            cz + dvec.1 as f32 * l * 0.55,
                        );
                        let vel = Vec3::new(
                            dvec.0 as f32 * cell.drop_launch_speed,
                            -0.15,
                            dvec.1 as f32 * cell.drop_launch_speed,
                        );
                        if !Self::emit_particle_or_deposit(
                            &mut particles,
                            &mut self.next_particle_id,
                            max_particles,
                            l,
                            pos,
                            vel,
                            vol,
                        ) {
                            let nx = (gx as i32 + dvec.0).clamp(0, w as i32 - 1) as usize;
                            let nz = (gz as i32 + dvec.1).clamp(0, d as i32 - 1) as usize;
                            let ni = nz * w + nx;
                            if ni == i {
                                cell.water_depth += vol * inv_l2;
                            } else {
                                overflow.push((ni, vol));
                            }
                        }
                    }

                    if new_d <= WET_EPS {
                        cell.flux = [0.0; 4];
                        cell.drop_accum = 0.0;
                        cell.active_flow = false;
                        cell.vel = Vec2::ZERO;
                        cell.foam = 0.0;
                        continue;
                    }

                    let avg_d = (0.5 * (prev_d + new_d)).max(self.config.min_vel_depth_m);
                    let qx = 0.5 * ((q_w_in - f[DIR_W]) + (f[DIR_E] - q_e_in));
                    let qz = 0.5 * ((q_n_in - f[DIR_N]) + (f[DIR_S] - q_s_in));
                    let vx = ((qx * l) / avg_d).clamp(-self.config.max_vel_mps, self.config.max_vel_mps);
                    let vz = ((qz * l) / avg_d).clamp(-self.config.max_vel_mps, self.config.max_vel_mps);
                    cell.vel = Vec2::new(vx, vz);

                    let speed = cell.vel.length();
                    max_speed = max_speed.max(speed);

                    let mut foam = cell.foam * foam_decay;
                    if speed > self.config.foam_speed_threshold_mps {
                        foam += (speed - self.config.foam_speed_threshold_mps)
                            * self.config.foam_speed_gain
                            * dt;
                    }
                    if lip {
                        foam += self.config.foam_lip_gain * dt;
                    }
                    let surf_rate = (new_d - prev_d).abs() / dt;
                    if surf_rate > 0.35 {
                        foam += (surf_rate - 0.35) * self.config.foam_divergence_gain * dt;
                    }
                    cell.foam = foam.clamp(0.0, 1.0);
                    max_foam = max_foam.max(cell.foam);
                }
            }

            // Guarantee any residual cliff trickle that couldn't enter the saturated particle pool lands cleanly.
            for (ni, vol) in overflow {
                self.cells[ni].water_depth += vol * inv_l2;
                self.cells[ni].foam = (self.cells[ni].foam + 0.25).min(1.0);
            }
        }

        // Pass 4 — Ballistic waterfall particle step and landing transfer back into SWE.
        let min_x = self.origin_m.x + 1e-4;
        let max_x = self.origin_m.x + w as f32 * l - 1e-4;
        let min_z = self.origin_m.z + 1e-4;
        let max_z = self.origin_m.z + d as f32 * l - 1e-4;

        let mut p_idx = 0usize;
        while p_idx < particles.len() {
            particles[p_idx].vel.y = (particles[p_idx].vel.y - g * 0.25 * dt).max(-1.8);
            let p_vel = particles[p_idx].vel;
            particles[p_idx].pos += p_vel * dt;
            particles[p_idx].age += dt;

            if particles[p_idx].pos.x < min_x {
                particles[p_idx].pos.x = min_x;
                particles[p_idx].vel.x = particles[p_idx].vel.x.abs() * 0.2;
            } else if particles[p_idx].pos.x > max_x {
                particles[p_idx].pos.x = max_x;
                particles[p_idx].vel.x = -particles[p_idx].vel.x.abs() * 0.2;
            }
            if particles[p_idx].pos.z < min_z {
                particles[p_idx].pos.z = min_z;
                particles[p_idx].vel.z = particles[p_idx].vel.z.abs() * 0.2;
            } else if particles[p_idx].pos.z > max_z {
                particles[p_idx].pos.z = max_z;
                particles[p_idx].vel.z = -particles[p_idx].vel.z.abs() * 0.2;
            }

            let p = particles[p_idx];
            let gx = ((p.pos.x - self.origin_m.x) / l).floor() as i32;
            let gz = ((p.pos.z - self.origin_m.z) / l).floor() as i32;
            let gx_u = gx.clamp(0, w as i32 - 1) as usize;
            let gz_u = gz.clamp(0, d as i32 - 1) as usize;
            let ci = gz_u * w + gx_u;
            if !self.terrain_synced[ci] {
                if let Some(wld) = world {
                    let y0 = ((p.pos.y - 4.0) / MICRO_VOXEL_M).floor().max(1.0) as i32;
                    let y1 = ((p.pos.y + 2.5) / MICRO_VOXEL_M).ceil().max(y0 as f32) as i32;
                    self.sync_terrain_from_world(wld, gx_u, gx_u, gz_u, gz_u, y0, y1);
                }
            }

            let (hit_voxel_solid, solid_below) = if p.age > 0.015 {
                world
                    .map(|wld| {
                        let vx = (p.pos.x / MICRO_VOXEL_M).floor() as i32;
                        let vy = (p.pos.y / MICRO_VOXEL_M).floor() as i32;
                        let vz = (p.pos.z / MICRO_VOXEL_M).floor() as i32;
                        let mat = wld.get_voxel(vx, vy, vz);
                        let below = wld.get_voxel(vx, vy - 1, vz);
                        (
                            mat != material::AIR && mat != material::WATER,
                            below != material::AIR && below != material::WATER,
                        )
                    })
                    .unwrap_or((false, false))
            } else {
                (false, false)
            };

            let surface_y = self.cells[ci].terrain_h + self.cells[ci].water_depth;
            if p.age > 0.015 && hit_voxel_solid && p.pos.y > surface_y + l * 0.5 {
                // Slide down staircase/pit walls instead of depositing volume mid-wall.
                particles[p_idx].vel.x = 0.0;
                particles[p_idx].vel.z = 0.0;
                p_idx += 1;
                continue;
            }
            if p.pos.y <= surface_y
                || (hit_voxel_solid && solid_below && p.pos.y <= surface_y + l * 0.5)
                || p.age >= self.config.max_particle_age_s
            {
                let center_share = p.volume * 0.5;
                let max_neighbor_h = self.cells[ci].terrain_h + 0.02;
                let mut open_neighbors = [0usize; 4];
                let mut open_count = 0usize;
                for &(dx, dz) in &DIRS {
                    let nx = gx_u as i32 + dx;
                    let nz = gz_u as i32 + dz;
                    if nx >= 0 && nz >= 0 && nx < w as i32 && nz < d as i32 {
                        let ni = (nz as usize) * w + nx as usize;
                        if self.cells[ni].terrain_h <= max_neighbor_h {
                            open_neighbors[open_count] = ni;
                            open_count += 1;
                        }
                    }
                }
                self.cells[ci].water_depth += center_share * inv_l2;
                if open_count > 0 {
                    let share = (p.volume * 0.5) / open_count as f32;
                    let share_d = share * inv_l2;
                    for &ni in &open_neighbors[..open_count] {
                        self.cells[ni].water_depth += share_d;
                    }
                } else {
                    self.cells[ci].water_depth += (p.volume * 0.5) * inv_l2;
                }
                let splash_foam = (p.volume * self.config.foam_impact_gain).clamp(0.05, 0.55);
                self.cells[ci].foam = (self.cells[ci].foam + splash_foam).min(1.0);
                max_foam = max_foam.max(self.cells[ci].foam);
                particles.swap_remove(p_idx);
            } else {
                p_idx += 1;
            }
        }

        let active_particles = particles.len();
        self.particles = particles;

        SweStepStats {
            substeps: 1,
            active_particles,
            max_speed_mps: max_speed,
            max_foam,
            sleeping: false,
        }
    }

    /// Produces quantized water columns and foam/waterfall cube instances for flat-color rendering.
    pub fn build_visual_snapshot(&self, foam_threshold: f32) -> SweVisualSnapshot {
        let mut snap = SweVisualSnapshot::default();
        let step_m = self.config.quantize_step_m.max(0.01);
        let min_d = self.config.min_visible_depth_m;
        let l = self.cell_size_m;

        for gz in 0..self.depth {
            for gx in 0..self.width {
                let i = self.idx(gx, gz);
                let cell = self.cells[i];
                if cell.water_depth < min_d {
                    if cell.active_flow
                        && (cell.water_depth >= min_d * 0.25
                            || (cell.flux[0] + cell.flux[1] + cell.flux[2] + cell.flux[3]) > 0.08)
                    {
                        let base_y = cell.terrain_h;
                        let top_y = ((base_y / step_m).floor() + 1.0) * step_m;
                        let (cx, cz) = self.cell_center_xz(gx, gz);
                        snap.water_columns.push(QuantizedWaterColumn {
                            gx,
                            gz,
                            x_m: cx,
                            z_m: cz,
                            base_y_m: base_y,
                            top_y_m: top_y,
                            depth_vox: 1,
                            foam: cell.foam,
                        });
                    }
                    continue;
                }
                let raw_top = cell.terrain_h + cell.water_depth;
                let base_y = cell.terrain_h;
                let quant_top = (raw_top / step_m).round() * step_m;
                let min_top = ((base_y / step_m).floor() + 1.0) * step_m;
                let top_y = quant_top.max(min_top);
                let depth_vox = ((top_y - base_y) / step_m).round().max(1.0) as u32;
                let (cx, cz) = self.cell_center_xz(gx, gz);

                snap.water_columns.push(QuantizedWaterColumn {
                    gx,
                    gz,
                    x_m: cx,
                    z_m: cz,
                    base_y_m: base_y,
                    top_y_m: top_y,
                    depth_vox,
                    foam: cell.foam,
                });

                if cell.foam >= foam_threshold {
                    let base_sz = l * (0.24 + 0.32 * cell.foam);
                    let mut h = (gx as u32)
                        .wrapping_mul(374_761_393)
                        .wrapping_add((gz as u32).wrapping_mul(668_265_263));
                    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
                    h ^= h >> 16;
                    let hx = ((h & 0xFF) as f32 / 255.0) * 2.0 - 1.0;
                    let hz = (((h >> 8) & 0xFF) as f32 / 255.0) * 2.0 - 1.0;
                    let hs = ((h >> 16) & 0xFF) as f32 / 255.0;
                    let size = base_sz * (0.82 + 0.36 * hs);
                    snap.foam_cubes.push(FoamCube {
                        id: (gz * self.width + gx) as u32,
                        pos: Vec3::new(
                            cx + hx * 0.25 * l,
                            top_y + size * 0.15,
                            cz + hz * 0.25 * l,
                        ),
                        size_m: size,
                        intensity: cell.foam,
                        is_airborne: false,
                    });
                }
            }
        }

        for p in &self.particles {
            let size = p.volume.cbrt().mul_add(1.4, 0.0).clamp(0.45 * l, 0.90 * l);
            snap.foam_cubes.push(FoamCube {
                id: p.id,
                pos: p.pos,
                size_m: size,
                intensity: 0.9,
                is_airborne: true,
            });
        }

        snap
    }

    /// Fills `out` with foam and airborne waterfall cubes inside the active AABB
    /// without allocating a water column vector.
    pub fn fill_foam_cubes(&self, foam_threshold: f32, out: &mut Vec<FoamCube>) {
        out.clear();
        if self.width == 0 || self.depth == 0 {
            return;
        }
        let step_m = self.config.quantize_step_m.max(0.01);
        let min_d = self.config.min_visible_depth_m;
        let l = self.cell_size_m;
        let (ax0, ax1, az0, az1) = self.active_aabb;

        for gz in az0..=az1.min(self.depth.saturating_sub(1)) {
            for gx in ax0..=ax1.min(self.width.saturating_sub(1)) {
                let i = self.idx(gx, gz);
                let cell = self.cells[i];
                if cell.water_depth < min_d || cell.foam < foam_threshold {
                    continue;
                }
                let base_vy = (cell.terrain_h / l + 1e-4).floor() as i32;
                let prev_top = self.last_mesh_top_vy[i];
                let top_y = if prev_top >= base_vy + 1 {
                    prev_top as f32 * l
                } else {
                    let raw_top = cell.terrain_h + cell.water_depth;
                    let quant_top = (raw_top / step_m).round() * step_m;
                    let min_top = (base_vy + 1) as f32 * step_m;
                    quant_top.max(min_top)
                };
                let (cx, cz) = self.cell_center_xz(gx, gz);
                let base_sz = l * (0.24 + 0.32 * cell.foam);
                let h = (gx as u32)
                    .wrapping_mul(374761393)
                    .wrapping_add((gz as u32).wrapping_mul(668265263))
                    .wrapping_mul(2246822519);
                let mut hx = (((h & 0xFF) as f32 / 255.0) * 2.0 - 1.0) * 0.12 * l;
                let mut hz = ((((h >> 8) & 0xFF) as f32 / 255.0) * 2.0 - 1.0) * 0.12 * l;
                let is_wet = |nx: isize, nz: isize| -> bool {
                    nx >= 0
                        && nz >= 0
                        && (nx as usize) < self.width
                        && (nz as usize) < self.depth
                        && self.cells[nz as usize * self.width + nx as usize].water_depth >= min_d
                };
                if (hx < 0.0 && !is_wet(gx as isize - 1, gz as isize))
                    || (hx > 0.0 && !is_wet(gx as isize + 1, gz as isize))
                {
                    hx = 0.0;
                }
                if (hz < 0.0 && !is_wet(gx as isize, gz as isize - 1))
                    || (hz > 0.0 && !is_wet(gx as isize, gz as isize + 1))
                {
                    hz = 0.0;
                }
                let hs = ((h >> 16) & 0xFF) as f32 / 255.0;
                let size = base_sz * (0.82 + 0.36 * hs);
                out.push(FoamCube {
                    id: i as u32,
                    pos: Vec3::new(
                        cx + hx,
                        top_y + size * 0.15 + 0.0025,
                        cz + hz,
                    ),
                    size_m: size,
                    intensity: cell.foam,
                    is_airborne: false,
                });
            }
        }
        for p in &self.particles {
            let size = p.volume.cbrt().mul_add(1.4, 0.0).clamp(0.45 * l, 0.90 * l);
            out.push(FoamCube {
                id: p.id,
                pos: p.pos,
                size_m: size,
                intensity: 0.9,
                is_airborne: true,
            });
        }
    }

    /// Builds a culled, horizontal run-length merged dynamic water mesh routed straight through
    /// `water_pipeline` (`water_surface.glsl`) using sentinel chunk key `lod = 9`.
    /// Returns `true` only when at least one column changed height or presence since the last call.
    pub fn build_culled_water_mesh_chunks(
        &mut self,
        out_chunks: &mut Vec<(ChunkKey, [f32; 3], GreedyChunkMesh)>,
    ) -> bool {
        let w = self.width;
        let d = self.depth;
        if w == 0 || d == 0 {
            out_chunks.clear();
            return false;
        }
        let l = self.cell_size_m;
        let cs = GREEDY_CHUNK_SIZE as i32;
        let min_d = self.config.min_visible_depth_m;
        let hide_d = min_d * 0.80;
        let rgba = [60u8, 140u8, 210u8, 1u8];

        if self.mesh_bounds_buf.len() != w * d {
            self.mesh_bounds_buf.resize(w * d, None);
        }
        let (ax0, ax1, az0, az1) = self.active_aabb;
        let (px0, px1, pz0, pz1) = self.prev_mesh_aabb;
        let scan_x0 = ax0.min(px0).saturating_sub(1);
        let scan_x1 = (ax1.max(px1) + 1).min(w - 1);
        let scan_z0 = az0.min(pz0).saturating_sub(1);
        let scan_z1 = (az1.max(pz1) + 1).min(d - 1);
        let mut mesh_changed = !self.mesh_has_emitted_once;
        for gz in scan_z0..=scan_z1 {
            for gx in scan_x0..=scan_x1 {
                let i = gz * w + gx;
                let c = self.cells[i];
                let prev_top = self.last_mesh_top_vy[i];
                // Tek ve öngörülebilir görünürlük kuralı: açılışta min_d, kapanışta %80 histerezis.
                let vis_thresh = if prev_top != i32::MIN { hide_d } else { min_d };
                if c.water_depth < vis_thresh {
                    if prev_top != i32::MIN {
                        self.last_mesh_top_vy[i] = i32::MIN;
                        mesh_changed = true;
                    }
                    self.mesh_bounds_buf[i] = None;
                    continue;
                }
                let base_vy = (c.terrain_h / l + 1e-4).floor() as i32;
                let raw_top_m = c.terrain_h + c.water_depth;
                let min_top_vy = base_vy + 1;
                let top_vy = if prev_top >= min_top_vy
                    && (raw_top_m - prev_top as f32 * l).abs() <= 0.55 * l
                {
                    prev_top
                } else {
                    (raw_top_m / l).round().max(min_top_vy as f32) as i32
                };
                if top_vy != prev_top {
                    self.last_mesh_top_vy[i] = top_vy;
                    mesh_changed = true;
                }
                self.mesh_bounds_buf[i] = Some((base_vy, top_vy));
            }
        }
        // Aktif partikül sayısı değiştiğinde (son damla yere indiğinde dahil) mesh'i yeniden üret.
        let p_sig = self.particles.len() as u64;
        if p_sig != self.last_waterfall_sig || !self.particles.is_empty() {
            self.last_waterfall_sig = p_sig;
            mesh_changed = true;
        }
        if !mesh_changed {
            return false;
        }
        self.prev_mesh_aabb = self.active_aabb;
        self.mesh_has_emitted_once = true;
        out_chunks.clear();

        let cell_bounds = &self.mesh_bounds_buf;
        for m in self.mesh_buckets_buf.values_mut() {
            m.water_vertices.clear();
            m.water_indices.clear();
            m.local_aabb_min = [0.0; 3];
            m.local_aabb_max = [0.0; 3];
        }
        let buckets = &mut self.mesh_buckets_buf;

        let push_quad = |mesh: &mut GreedyChunkMesh,
                         p0: (u32, u32, u32),
                         p1: (u32, u32, u32),
                         p2: (u32, u32, u32),
                         p3: (u32, u32, u32),
                         face_dir: u32| {
            let base = mesh.water_vertices.len() as u32;
            let first = base == 0;
            for (pi, p) in [p0, p1, p2, p3].into_iter().enumerate() {
                mesh.water_vertices.push(VoxelVertex::pack(
                    p.0,
                    p.1,
                    p.2,
                    face_dir,
                    3,
                    material::WATER as u32,
                    rgba,
                ));
                let vx = p.0 as f32 * l;
                let vy = p.1 as f32 * l;
                let vz = p.2 as f32 * l;
                if first && pi == 0 {
                    mesh.local_aabb_min = [vx, vy, vz];
                    mesh.local_aabb_max = [vx, vy, vz];
                } else {
                    mesh.local_aabb_min[0] = mesh.local_aabb_min[0].min(vx);
                    mesh.local_aabb_min[1] = mesh.local_aabb_min[1].min(vy);
                    mesh.local_aabb_min[2] = mesh.local_aabb_min[2].min(vz);
                    mesh.local_aabb_max[0] = mesh.local_aabb_max[0].max(vx);
                    mesh.local_aabb_max[1] = mesh.local_aabb_max[1].max(vy);
                    mesh.local_aabb_max[2] = mesh.local_aabb_max[2].max(vz);
                }
            }
            mesh.water_indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };

        for gz in 0..d {
            let wz_m = self.origin_m.z + gz as f32 * l;
            let vz = (wz_m / l).floor() as i32;
            let cz = vz.div_euclid(cs);
            let lz = vz.rem_euclid(cs) as u32;

            let mut gx = 0usize;
            while gx < w {
                let Some((base_vy, top_vy)) = cell_bounds[gz * w + gx] else {
                    gx += 1;
                    continue;
                };
                let wx_m = self.origin_m.x + gx as f32 * l;
                let vx = (wx_m / l).floor() as i32;
                let cx = vx.div_euclid(cs);
                let lx = vx.rem_euclid(cs) as u32;
                let cy = (top_vy - 1).div_euclid(cs);
                let ly = top_vy.saturating_sub(cy * cs).clamp(1, cs) as u32;

                let mut run = 1u32;
                while gx + (run as usize) < w && lx + run < cs as u32 {
                    if let Some((_, nt)) = cell_bounds[gz * w + gx + run as usize] {
                        if nt == top_vy {
                            run += 1;
                            continue;
                        }
                    }
                    break;
                }

                let top_mesh = buckets.entry((cx, cy, cz)).or_default();
                push_quad(
                    top_mesh,
                    (lx, ly, lz),
                    (lx, ly, lz + 1),
                    (lx + run, ly, lz + 1),
                    (lx + run, ly, lz),
                    2,
                );

                for r in 0..run {
                    let rx = gx + r as usize;
                    let r_lx = lx + r;
                    let (r_base, r_top) = cell_bounds[gz * w + rx].unwrap_or((base_vy, top_vy));
                    let dirs = [
                        (0u32, 1i32, 0i32),
                        (1u32, -1i32, 0i32),
                        (4u32, 0i32, 1i32),
                        (5u32, 0i32, -1i32),
                    ];
                    for (face_dir, dx, dz) in dirs {
                        let nx = rx as i32 + dx;
                        let nz = gz as i32 + dz;
                        let occ_top = if nx >= 0 && nz >= 0 && nx < w as i32 && nz < d as i32 {
                            let ni = nz as usize * w + nx as usize;
                            let nbr_solid_top = (self.cells[ni].terrain_h / l + 1e-4).floor() as i32;
                            let nbr_water_top = cell_bounds[ni].map(|(_, t)| t).unwrap_or(r_base);
                            nbr_water_top.max(nbr_solid_top)
                        } else {
                            r_base
                        };
                        if r_top <= occ_top {
                            continue;
                        }
                        let wall_y0 = occ_top.max(r_base);
                        let wall_y1 = r_top;
                        if wall_y1 <= wall_y0 {
                            continue;
                        }
                        let cy0 = wall_y0.div_euclid(cs);
                        let cy1 = (wall_y1 - 1).div_euclid(cs);
                        for sy in cy0..=cy1 {
                            let y0 = (wall_y0.max(sy * cs) - sy * cs).clamp(0, cs) as u32;
                            let y1 = (wall_y1.min((sy + 1) * cs) - sy * cs).clamp(0, cs) as u32;
                            if y1 <= y0 {
                                continue;
                            }
                            let sm = buckets.entry((cx, sy, cz)).or_default();
                            match face_dir {
                                0 => push_quad(
                                    sm,
                                    (r_lx + 1, y0, lz),
                                    (r_lx + 1, y1, lz),
                                    (r_lx + 1, y1, lz + 1),
                                    (r_lx + 1, y0, lz + 1),
                                    0,
                                ),
                                1 => push_quad(
                                    sm,
                                    (r_lx, y0, lz),
                                    (r_lx, y0, lz + 1),
                                    (r_lx, y1, lz + 1),
                                    (r_lx, y1, lz),
                                    1,
                                ),
                                4 => push_quad(
                                    sm,
                                    (r_lx, y0, lz + 1),
                                    (r_lx + 1, y0, lz + 1),
                                    (r_lx + 1, y1, lz + 1),
                                    (r_lx, y1, lz + 1),
                                    4,
                                ),
                                _ => push_quad(
                                    sm,
                                    (r_lx, y0, lz),
                                    (r_lx, y1, lz),
                                    (r_lx + 1, y1, lz),
                                    (r_lx + 1, y0, lz),
                                    5,
                                ),
                            }
                        }
                    }
                }

                gx += run as usize;
            }
        }

        // Aktif `WaterfallParticle` damlalarını doğrudan `water_pipeline` mesh'ine
        // 6 yüzlü 6.25 cm su küpleri olarak ekle (gerçek yerçekimli parabolik düşüş animasyonu).
        if !self.particles.is_empty() {
            let mut seen_p: std::collections::HashSet<(i32, i32, i32)> =
                std::collections::HashSet::with_capacity(self.particles.len());
            for p in &self.particles {
                let vx = (p.pos.x / l).floor() as i32;
                let vy = (p.pos.y / l).floor() as i32;
                let vz = (p.pos.z / l).floor() as i32;
                if !seen_p.insert((vx, vy, vz)) {
                    continue;
                }
                let cx = vx.div_euclid(cs);
                let cy = vy.div_euclid(cs);
                let cz = vz.div_euclid(cs);
                let lx = vx.rem_euclid(cs) as u32;
                let ly = vy.rem_euclid(cs) as u32;
                let lz = vz.rem_euclid(cs) as u32;
                let pm = buckets.entry((cx, cy, cz)).or_default();
                push_quad(pm, (lx + 1, ly, lz), (lx + 1, ly + 1, lz), (lx + 1, ly + 1, lz + 1), (lx + 1, ly, lz + 1), 0);
                push_quad(pm, (lx, ly, lz), (lx, ly, lz + 1), (lx, ly + 1, lz + 1), (lx, ly + 1, lz), 1);
                push_quad(pm, (lx, ly + 1, lz), (lx, ly + 1, lz + 1), (lx + 1, ly + 1, lz + 1), (lx + 1, ly + 1, lz), 2);
                push_quad(pm, (lx, ly, lz), (lx + 1, ly, lz), (lx + 1, ly, lz + 1), (lx, ly, lz + 1), 3);
                push_quad(pm, (lx, ly, lz + 1), (lx + 1, ly, lz + 1), (lx + 1, ly + 1, lz + 1), (lx, ly + 1, lz + 1), 4);
                push_quad(pm, (lx, ly, lz), (lx, ly + 1, lz), (lx + 1, ly + 1, lz), (lx + 1, ly, lz), 5);
            }
        }

        let span_m = cs as f32 * l;
        for (&(cx, cy, cz), mesh) in buckets.iter() {
            if !mesh.water_indices.is_empty() {
                out_chunks.push((
                    (9u8, cx, cy, cz),
                    [cx as f32 * span_m, cy as f32 * span_m, cz as f32 * span_m],
                    mesh.clone(),
                ));
            }
        }
        self.mesh_buckets_buf
            .retain(|_, m| !m.water_indices.is_empty());
        true
    }

    /// Optional bridge writing quantized water columns back into `EditableMicroWorld` chunks
    /// (only overwrites `AIR` / `WATER`, never touching solid blocks).
    #[cfg(test)]
    pub fn sync_water_voxels_to_world(
        &mut self,
        world: &mut EditableMicroWorld,
        max_dirty_chunks: usize,
    ) -> WaterFlowTick {
        let cs = GREEDY_CHUNK_SIZE as i32;
        let step_m = self.config.quantize_step_m.max(MICRO_VOXEL_M);
        let min_d = self.config.min_visible_depth_m;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();

        'outer: for gz in 0..self.depth {
            let z_m0 = self.origin_m.z + gz as f32 * self.cell_size_m;
            let z_m1 = z_m0 + self.cell_size_m;
            let vz0 = (z_m0 / MICRO_VOXEL_M).floor() as i32;
            let vz1 = ((z_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

            for gx in 0..self.width {
                let i = self.idx(gx, gz);
                let cell = self.cells[i];

                let prev_base = self.last_vis_base[i];
                let prev_top = self.last_vis_top[i];
                let prev_valid = prev_top >= prev_base;
                let visible = if prev_valid {
                    cell.water_depth >= min_d * 0.5
                } else {
                    cell.water_depth >= min_d
                };

                let (new_base, new_top) = if visible {
                    let b = (cell.terrain_h / MICRO_VOXEL_M).floor() as i32;
                    let raw_top = cell.terrain_h + cell.water_depth;
                    if prev_valid && b == prev_base {
                        let prev_top_y = (prev_top + 1) as f32 * MICRO_VOXEL_M;
                        if raw_top > prev_top_y + 0.65 * step_m
                            || raw_top < prev_top_y - 0.65 * step_m
                        {
                            let quant_top = (raw_top / step_m).round() * step_m;
                            let t = (quant_top / MICRO_VOXEL_M).round() as i32 - 1;
                            (b, t.max(b))
                        } else {
                            (prev_base, prev_top)
                        }
                    } else {
                        let quant_top = (raw_top / step_m).round() * step_m;
                        let t = (quant_top / MICRO_VOXEL_M).round() as i32 - 1;
                        (b, t.max(b))
                    }
                } else {
                    (0, -1)
                };

                if new_base == prev_base && new_top == prev_top {
                    continue;
                }

                let x_m0 = self.origin_m.x + gx as f32 * self.cell_size_m;
                let x_m1 = x_m0 + self.cell_size_m;
                let vx0 = (x_m0 / MICRO_VOXEL_M).floor() as i32;
                let vx1 = ((x_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

                let prev_valid = prev_top >= prev_base;
                let new_valid = new_top >= new_base;
                let y_start = match (prev_valid, new_valid) {
                    (true, true) => prev_base.min(new_base),
                    (true, false) => prev_base,
                    (false, true) => new_base,
                    (false, false) => continue,
                };
                let y_end = match (prev_valid, new_valid) {
                    (true, true) => prev_top.max(new_top),
                    (true, false) => prev_top,
                    (false, true) => new_top,
                    (false, false) => continue,
                };

                let mut budget_hit = false;
                for vy in y_start..=y_end {
                    let had = prev_valid && vy >= prev_base && vy <= prev_top;
                    let want = new_valid && vy >= new_base && vy <= new_top;
                    if had == want {
                        continue;
                    }
                    let target_mat = if want { material::WATER } else { material::AIR };
                    let expected_mat = if want { material::AIR } else { material::WATER };

                    for vz in vz0..=vz1 {
                        for vx in vx0..=vx1 {
                            let ck = (vx.div_euclid(cs), vy.div_euclid(cs), vz.div_euclid(cs));
                            let extra = usize::from(!dirty_keys.contains(&ck));
                            if dirty_keys.len() + extra > max_dirty_chunks {
                                budget_hit = true;
                                break;
                            }
                            if world.get_voxel(vx, vy, vz) == expected_mat {
                                world.set_voxel_and_padding(
                                    vx,
                                    vy,
                                    vz,
                                    target_mat,
                                    true,
                                    &mut dirty_keys,
                                );
                            }
                        }
                        if budget_hit {
                            break;
                        }
                    }
                    if budget_hit {
                        break;
                    }
                }

                if budget_hit {
                    break 'outer;
                }
                self.last_vis_base[i] = new_base;
                self.last_vis_top[i] = new_top;
            }
        }

        let dirty_chunks = if dirty_keys.is_empty() {
            Vec::new()
        } else {
            world.mesh_dirty_chunks_parallel(&dirty_keys)
        };

        WaterFlowTick {
            dirty_chunks,
            splash_points: self.particles.iter().take(6).map(|p| p.pos).collect(),
            active_frontier: self.particles.len(),
        }
    }

    /// Removes all water voxels previously baked by `sync_water_voxels_to_world`
    /// and remeshes the affected chunks.
    #[cfg(test)]
    pub fn unbake_water_voxels_from_world(
        &mut self,
        world: &mut EditableMicroWorld,
    ) -> WaterFlowTick {
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();

        for gz in 0..self.depth {
            let z_m0 = self.origin_m.z + gz as f32 * self.cell_size_m;
            let z_m1 = z_m0 + self.cell_size_m;
            let vz0 = (z_m0 / MICRO_VOXEL_M).floor() as i32;
            let vz1 = ((z_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

            for gx in 0..self.width {
                let i = self.idx(gx, gz);
                let base = self.last_vis_base[i];
                let top = self.last_vis_top[i];
                if top < base {
                    continue;
                }

                let x_m0 = self.origin_m.x + gx as f32 * self.cell_size_m;
                let x_m1 = x_m0 + self.cell_size_m;
                let vx0 = (x_m0 / MICRO_VOXEL_M).floor() as i32;
                let vx1 = ((x_m1 - 1e-4) / MICRO_VOXEL_M).floor() as i32;

                for vy in base..=top {
                    for vz in vz0..=vz1 {
                        for vx in vx0..=vx1 {
                            if world.get_voxel(vx, vy, vz) == material::WATER {
                                world.set_voxel_and_padding(
                                    vx,
                                    vy,
                                    vz,
                                    material::AIR,
                                    false,
                                    &mut dirty_keys,
                                );
                            }
                        }
                    }
                }

                self.last_vis_base[i] = 0;
                self.last_vis_top[i] = -1;
            }
        }

        let dirty_chunks = if dirty_keys.is_empty() {
            Vec::new()
        } else {
            world.mesh_dirty_chunks_parallel(&dirty_keys)
        };

        WaterFlowTick {
            dirty_chunks,
            splash_points: Vec::new(),
            active_frontier: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_swe_conserves_volume_in_closed_basin() {
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 16, 16, 0.125, SweConfig::default());
        for gz in 0..16 {
            for gx in 0..16 {
                let is_wall = gx == 0 || gx == 15 || gz == 0 || gz == 15;
                grid.set_terrain_height(gx, gz, if is_wall { 2.0 } else { 0.2 });
            }
        }

        let mut expected_vol = 0.0f64;
        for _ in 0..40 {
            expected_vol += grid.add_water_volume_at(8, 8, 0.002) as f64;
            grid.step(1.0 / 60.0);
        }
        for _ in 0..200 {
            grid.step(1.0 / 60.0);
        }

        let actual_vol = grid.total_water_volume();
        assert!(
            (actual_vol - expected_vol).abs() < 1e-4,
                "volume drifted: expected={expected_vol}, actual={actual_vol}"
        );
    }

    #[test]
    fn test_swe_radial_wave_spreads_reflects_and_settles() {
        let size = 25usize;
        let l = 0.125f32;
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, size, size, l, cfg);
        grid.fill_up_to_elevation(0.40);

        let center = Vec3::new((size as f32 * 0.5) * l, 0.40, (size as f32 * 0.5) * l);
        grid.add_water_depth_circle(center, 0.30, 0.25);

        let rest_depth = (grid.total_water_volume()
        / ((size * size) as f64 * (l * l) as f64)) as f32;

        let mut max_outer_depth = 0.0f32;
        let mut max_wall_depth = 0.0f32;
        let mut early_max_dev = 0.0f32;

        for tick in 0..500 {
            grid.step(1.0 / 60.0);
            let outer = grid.cell(20, 12).unwrap().water_depth;
            let opposite = grid.cell(4, 12).unwrap().water_depth;
            let wall = grid.cell(24, 12).unwrap().water_depth;
            if tick < 80 {
                max_outer_depth = max_outer_depth.max(outer);
                max_wall_depth = max_wall_depth.max(wall);
                assert!(
                    (outer - opposite).abs() < 1e-4,
                        "radial wave broke symmetry at tick {tick}: {outer} vs {opposite}"
                );
            }
            if tick == 45 {
                for gz in 0..size {
                    for gx in 0..size {
                        let d = grid.cell(gx, gz).unwrap().water_depth;
                        early_max_dev = early_max_dev.max((d - rest_depth).abs());
                    }
                }
            }
        }

        assert!(
            max_outer_depth > rest_depth + 0.003,
            "wave did not propagate outward: max_outer={max_outer_depth}, rest={rest_depth}"
        );
        assert!(
            max_wall_depth > rest_depth + 0.003,
            "wave did not reach/reflect at wall: max_wall={max_wall_depth}, rest={rest_depth}"
        );

        let mut final_max_dev = 0.0f32;
        for gz in 0..size {
            for gx in 0..size {
                let d = grid.cell(gx, gz).unwrap().water_depth;
                final_max_dev = final_max_dev.max((d - rest_depth).abs());
            }
        }
        assert!(
            final_max_dev < early_max_dev * 0.25,
            "pool did not settle: final_dev={final_max_dev}, early_dev={early_max_dev}"
        );
    }

    #[test]
    fn test_swe_waterfall_transfers_volume_and_generates_foam() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 22, 10, 0.125, cfg);
        for gz in 0..10 {
            for gx in 0..22 {
                let h = if gx <= 6 { 2.0 } else { 0.5 };
                grid.set_terrain_height(gx, gz, h);
            }
        }

        let mut expected_vol = 0.0f64;
        let mut saw_airborne = false;
        let mut peak_foam = 0.0f32;

        for tick in 0..60 {
            expected_vol += grid.add_water_volume_at(5, 5, 0.003) as f64;
            let stats = grid.step(1.0 / 60.0);
            peak_foam = peak_foam.max(stats.max_foam);
            if tick > 10 && stats.active_particles > 0 {
                saw_airborne = true;
            }
            let mid_vol = grid.total_water_volume();
            assert!(
                (mid_vol - expected_vol).abs() < 1e-4,
                    "mid-fall volume drift at tick {tick}: expected={expected_vol}, actual={mid_vol}"
            );
        }

        assert!(saw_airborne, "waterfall should spawn airborne falling particles");
        assert!(peak_foam > 0.25, "waterfall/impact should generate foam (got {peak_foam})");

        let mut settled_foam = 0.0f32;
        for _ in 0..480 {
            let stats = grid.step(1.0 / 60.0);
            settled_foam = stats.max_foam;
        }

        let final_vol = grid.total_water_volume();
        assert!(
            (final_vol - expected_vol).abs() < 1e-4,
                "final volume drift: expected={expected_vol}, actual={final_vol}"
        );

        let mut lower_basin_vol = 0.0f64;
        let area = (grid.cell_size_m() * grid.cell_size_m()) as f64;
        for gz in 0..10 {
            for gx in 7..22 {
                lower_basin_vol += grid.cell(gx, gz).unwrap().water_depth as f64 * area;
            }
        }
        assert!(
            lower_basin_vol > expected_vol * 0.65,
            "most waterfall volume should land in lower basin ({lower_basin_vol} / {expected_vol})"
        );
        assert!(
            settled_foam < peak_foam * 0.6,
            "foam should decay once waterfall settles (settled={settled_foam}, peak={peak_foam})"
        );
    }

    #[test]
    fn test_swe_gentle_slope_flows_continuously_without_freezing() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 28, 5, 0.125, cfg);
        for gz in 0..5 {
            for gx in 0..28 {
                grid.set_terrain_height(gx, gz, (27 - gx) as f32 * MICRO_VOXEL_M);
            }
        }

        for _ in 0..180 {
            grid.add_water_volume_at(1, 2, 0.002);
            grid.step(1.0 / 60.0);
        }
        for _ in 0..120 {
            grid.step(1.0 / 60.0);
        }

        let far_depth = grid.cell(22, 2).unwrap().water_depth;
        assert!(
            far_depth > 0.002,
            "water should flow down a 20+ cell gentle slope without freezing (far_depth={far_depth})"
        );
    }

    #[test]
    fn test_swe_quantized_visual_snapshot_outputs_columns_and_foam() {
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 18, 8, 0.125, SweConfig::default());
        for gz in 0..8 {
            for gx in 0..18 {
                grid.set_terrain_height(gx, gz, if gx <= 5 { 1.5 } else { 0.4 });
            }
        }

        for _ in 0..40 {
            grid.add_water_volume_at(4, 4, 0.003);
            grid.step(1.0 / 60.0);
        }

        let snap = grid.build_visual_snapshot(0.15);
        assert!(!snap.water_columns.is_empty(), "snapshot must contain water columns");
        assert!(!snap.foam_cubes.is_empty(), "snapshot must contain foam/waterfall cubes");

        let step = grid.config.quantize_step_m;
        for col in &snap.water_columns {
            let ratio = col.top_y_m / step;
            assert!(
                (ratio - ratio.round()).abs() < 1e-4,
                    "column top_y_m {} is not quantized to step {}",
                    col.top_y_m,
                    step
            );
        }
    }

    #[test]
    fn test_swe_pass3_overflow_conserves_volume() {
        let mut cfg = SweConfig::default();
        cfg.max_particles = 0;
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 16, 8, 0.125, cfg);
        for gz in 0..8 {
            for gx in 0..16 {
                let h = if gx <= 5 { 2.0 } else { 0.5 };
                grid.set_terrain_height(gx, gz, h);
            }
        }

        let mut expected_vol = 0.0f64;
        for _ in 0..40 {
            expected_vol += grid.add_water_volume_at(4, 4, 0.002) as f64;
            grid.step(1.0 / 60.0);
        }
        for _ in 0..180 {
            grid.step(1.0 / 60.0);
        }

        let actual_vol = grid.total_water_volume();
        assert!(
            (actual_vol - expected_vol).abs() < 1e-4,
            "overflow path drifted volume: expected={expected_vol}, actual={actual_vol}"
        );
        assert_eq!(grid.active_particles(), 0);
    }

    #[test]
    fn test_swe_sync_hysteresis_avoids_churn_within_threshold() {
        let mut world = EditableMicroWorld::new(42);
        let chunk = crate::greedy_mesher::PaddedChunk::new_empty();
        world.chunks.insert((0, 0, 0), chunk);

        let mut grid = FluidSweGrid::new(Vec3::ZERO, 4, 4, MICRO_VOXEL_M, SweConfig::default());
        let step_m = grid.config.quantize_step_m;
        for gz in 0..4 {
            for gx in 0..4 {
                grid.set_terrain_height(gx, gz, 0.0);
            }
        }
        grid.cells[0].water_depth = 3.0 * step_m;

        let first = grid.sync_water_voxels_to_world(&mut world, 16);
        assert!(!first.dirty_chunks.is_empty(), "initial sync should dirty chunk");

        grid.cells[0].water_depth = 3.5 * step_m;
        let up = grid.sync_water_voxels_to_world(&mut world, 16);
        assert!(up.dirty_chunks.is_empty(), "+0.5*step_m should not churn chunks");

        grid.cells[0].water_depth = 2.5 * step_m;
        let down = grid.sync_water_voxels_to_world(&mut world, 16);
        assert!(down.dirty_chunks.is_empty(), "-0.5*step_m should not churn chunks");
    }

    #[test]
    fn test_swe_constant_head_source_fills_pit_and_sleeps() {
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 12, 12, 0.125, SweConfig::default());
        let floor_h = 0.2f32;
        for gz in 0..12 {
            for gx in 0..12 {
                let is_wall = gx == 0 || gx == 11 || gz == 0 || gz == 11;
                grid.set_terrain_height(gx, gz, if is_wall { 2.0 } else { floor_h });
            }
        }
        let target_y = floor_h + 0.22;
        grid.add_constant_head_source(6, 6, target_y);

        let t0 = std::time::Instant::now();
        for _ in 0..1200 {
            let stats = grid.step(1.0 / 60.0);
            if stats.sleeping {
                break;
            }
        }
        let _elapsed = t0.elapsed();

        let src_surface = grid.cell(6, 6).unwrap().terrain_h + grid.cell(6, 6).unwrap().water_depth;
        let corner_surface =
            grid.cell(2, 2).unwrap().terrain_h + grid.cell(2, 2).unwrap().water_depth;
        assert!(
            src_surface >= target_y - 0.01,
            "source surface {src_surface} did not reach target {target_y}"
        );
        assert!(
            corner_surface >= target_y - 0.015,
            "pit corner surface {corner_surface} did not reach target {target_y}"
        );
        assert!(grid.is_sleeping(), "filled closed pit should enter sleeping state");
    }

    #[test]
    fn test_swe_sleeping_pool_wakes_and_fills_carved_pit() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 16, 16, 0.125, cfg);
        for gz in 0..16 {
            for gx in 0..16 {
                let is_wall = gx == 0 || gx == 15 || gz == 0 || gz == 15;
                grid.set_terrain_height(gx, gz, if is_wall { 2.0 } else { 0.5 });
            }
        }
        grid.fill_up_to_elevation(0.8);
        for _ in 0..400 {
            if grid.step(1.0 / 60.0).sleeping {
                break;
            }
        }
        assert!(grid.is_sleeping(), "closed pool should settle and sleep");

        // Carve a pit inside the pool and wake the solver.
        for gz in 6..=9 {
            for gx in 6..=9 {
                grid.set_terrain_height(gx, gz, 0.1);
            }
        }
        grid.wake();
        for _ in 0..120 {
            grid.step(1.0 / 60.0);
        }

        let pit_depth = grid.cell(7, 7).unwrap().water_depth;
        assert!(
            pit_depth > 0.0,
            "carved pit should fill with water after wake (got {pit_depth})"
        );
    }

    #[test]
    fn test_swe_open_boundary_drains_without_wall_reflection() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = true;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 16, 16, 0.125, cfg);
        for gz in 0..16 {
            for gx in 0..16 {
                grid.set_terrain_height(gx, gz, 0.2);
            }
        }
        grid.fill_up_to_elevation(0.45);
        let initial_vol = grid.total_water_volume();
        for _ in 0..120 {
            grid.step(1.0 / 60.0);
        }
        let final_vol = grid.total_water_volume();
        assert!(
            final_vol < initial_vol * 0.9,
            "open boundary should drain water off edges: initial={initial_vol}, final={final_vol}"
        );
    }

    #[test]
    fn test_swe_micro_voxel_cell_size_6_25cm() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 96, 96, MICRO_VOXEL_M, cfg);
        for gz in 0..96 {
            for gx in 0..96 {
                let is_wall = gx == 0 || gx == 95 || gz == 0 || gz == 95;
                grid.set_terrain_height(gx, gz, if is_wall { 2.0 } else { 0.2 });
            }
        }

        let mut expected_vol = 0.0f64;
        let t0 = std::time::Instant::now();
        for _ in 0..60 {
            expected_vol += grid.add_water_volume_at(48, 48, 0.002) as f64;
            let stats = grid.step(1.0 / 60.0);
            assert!(stats.substeps >= 1 && stats.substeps <= grid.config.max_substeps);
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "SWE 96x96 @ 6.25cm: 60 ticks took {:.2} ms ({:.3} ms/tick)",
            elapsed_ms,
            elapsed_ms / 60.0
        );

        let actual_vol = grid.total_water_volume();
        assert!(
            (actual_vol - expected_vol).abs() < 1e-4,
            "6.25cm grid drifted volume: expected={expected_vol}, actual={actual_vol}"
        );
    }

    #[test]
    fn test_swe_pass4_splat_conserves_volume() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let l = 0.125f32;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 12, 12, l, cfg);
        for gz in 0..12 {
            for gx in 0..12 {
                grid.set_terrain_height(gx, gz, 0.2);
            }
        }
        let drop_vol = 0.0004f32;
        let (cx, cz) = grid.cell_center_xz(6, 6);
        grid.particles.push(WaterfallParticle {
            id: 1,
            pos: Vec3::new(cx, 0.25, cz),
            vel: Vec3::new(0.0, -3.0, 0.0),
            volume: drop_vol,
            age: 0.2,
        });
        grid.wake();
        let initial_vol = grid.total_water_volume();

        // With slower readable waterfall terminal velocity, two ticks land the particle into the pool.
        grid.step(1.0 / 60.0);
        grid.step(1.0 / 60.0);

        let after_vol = grid.total_water_volume();
        assert!(
            (after_vol - initial_vol).abs() < 1e-4,
            "splat landing drifted volume: initial={initial_vol}, after={after_vol}"
        );
        let neighbor_total = grid.cell(5, 6).unwrap().water_depth
            + grid.cell(7, 6).unwrap().water_depth
            + grid.cell(6, 5).unwrap().water_depth
            + grid.cell(6, 7).unwrap().water_depth;
        assert!(
            neighbor_total > 0.0,
            "splat landing should distribute water to cardinal neighbors"
        );
    }

    #[test]
    fn test_swe_particle_size_and_lip_bridge() {
        let l = MICRO_VOXEL_M;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 8, 8, l, SweConfig::default());
        grid.set_terrain_height(2, 2, 0.5);
        let idx = grid.idx(2, 2);
        grid.cells[idx].water_depth = 0.0;
        grid.cells[idx].flux[DIR_E] = 0.1;
        grid.cells[idx].active_flow = true;

        grid.particles.push(WaterfallParticle {
            id: 1,
            pos: Vec3::new(0.2, 1.0, 0.2),
            vel: Vec3::new(0.0, -1.0, 0.0),
            volume: 0.01,
            age: 0.1,
        });

        let snap = grid.build_visual_snapshot(0.15);
        let max_allowed = 0.90 * l + 1e-5;
        let airborne: Vec<_> = snap.foam_cubes.iter().filter(|c| c.is_airborne).collect();
        assert!(!airborne.is_empty(), "expected airborne particle cube in snapshot");
        for cube in airborne {
            assert!(
                cube.size_m <= max_allowed,
                "airborne cube size {} exceeded max {}",
                cube.size_m,
                max_allowed
            );
        }

        let bridge = snap.water_columns.iter().find(|c| c.gx == 2 && c.gz == 2);
        assert!(
            bridge.is_some(),
            "dry cell with active_flow = true must emit a lip bridge column"
        );
    }

    #[test]
    fn test_swe_invisible_film_does_not_spawn_waterfall_particles() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 10, 6, MICRO_VOXEL_M, cfg);
        for gz in 0..6 {
            for gx in 0..10 {
                let h = if gx <= 4 { 1.0 } else { 0.2 };
                grid.set_terrain_height(gx, gz, h);
            }
        }
        let edge_idx = grid.idx(4, 3);
        let micro_depth = grid.config.min_visible_depth_m * 0.5;
        assert!(micro_depth > WET_EPS);
        grid.cells[edge_idx].water_depth = micro_depth;
        grid.cells[edge_idx].drop_accum = grid.config.min_particle_volume_m3 * 0.5;
        grid.wake();

        for _ in 0..30 {
            grid.step(1.0 / 60.0);
        }

        assert_eq!(
            grid.active_particles(),
            0,
            "invisible micro-film on cliff edge must not spawn waterfall particles"
        );
        assert_eq!(
            grid.cells[edge_idx].drop_accum, 0.0,
            "invisible micro-film must zero out drop_accum"
        );
    }

    #[test]
    fn test_swe_waterfall_lands_on_pit_floor_not_side_wall() {
        let mut cfg = SweConfig::default();
        cfg.open_boundary = false;
        let l = MICRO_VOXEL_M;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 16, 8, l, cfg);
        // Ledge (gx <= 4 at 1.5m), steep wall (gx == 5 at 1.0m), deep pit floor (gx >= 6 at 0.2m).
        for gz in 0..8 {
            for gx in 0..16 {
                let h = if gx <= 4 {
                    1.5
                } else if gx == 5 {
                    1.0
                } else {
                    0.2
                };
                grid.set_terrain_height(gx, gz, h);
            }
        }

        for _ in 0..40 {
            grid.add_water_volume_at(3, 4, 0.002);
            grid.step(1.0 / 60.0);
        }
        for _ in 0..300 {
            grid.step(1.0 / 60.0);
        }

        let pit_floor_depth: f32 = (6..16)
            .map(|gx| {
                (0..8)
                    .map(|gz| grid.cell(gx, gz).unwrap().water_depth)
                    .sum::<f32>()
            })
            .sum();
        assert!(
            pit_floor_depth > 0.0,
            "waterfall should land on the pit floor (got {pit_floor_depth})"
        );
        let wall_depth = grid.cell(5, 4).unwrap().water_depth;
        assert!(
            wall_depth < pit_floor_depth * 0.1,
            "water should not stay stuck on mid-wall (wall={wall_depth}, floor={pit_floor_depth})"
        );
    }

    #[test]
    fn test_swe_full_voxel_height_and_hysteresis() {
        let cfg = SweConfig::default();
        assert!((cfg.quantize_step_m - MICRO_VOXEL_M).abs() < 1e-6);
        let l = MICRO_VOXEL_M;
        let mut grid = FluidSweGrid::new(Vec3::ZERO, 6, 6, l, cfg);
        let floor_vy = 16i32;
        let floor_m = floor_vy as f32 * l;
        grid.set_terrain_height(2, 2, floor_m);

        // Shallow water (>= min_visible_depth_m = 0.016) must render as at least 1 full 6.25 cm block.
        let i = grid.idx(2, 2);
        grid.cells[i].water_depth = 0.02;
        let mut chunks = Vec::new();
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 1);
        assert!(!chunks.is_empty());
        // Visibility hysteresis: once drawn, 0.014 (> 0.80 * 0.016 = 0.0128) stays visible; 0.011 hides.
        grid.cells[i].water_depth = 0.014;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 1);
        grid.cells[i].water_depth = 0.011;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], i32::MIN);
        grid.cells[i].water_depth = 0.02;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 1);
        // Verify non-zero local AABB so GPU frustum/Hi-Z culling never drops the dynamic water chunk.
        let m0 = &chunks[0].2;
        assert!(m0.local_aabb_max[0] > m0.local_aabb_min[0]);
        assert!(m0.local_aabb_max[1] > m0.local_aabb_min[1]);
        assert!(m0.local_aabb_max[2] > m0.local_aabb_min[2]);

        // Set depth to 2.0 full blocks above floor.
        grid.cells[i].water_depth = 2.0 * l;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 2);

        // Fluctuate by ±0.50 * l (inside ±0.60 * l hysteresis band) -> must hold at floor_vy + 2.
        grid.cells[i].water_depth = 2.50 * l;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 2);

        grid.cells[i].water_depth = 1.50 * l;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 2);

        // Exceed ±0.60 * l -> must step to floor_vy + 3.
        grid.cells[i].water_depth = 2.65 * l;
        grid.build_culled_water_mesh_chunks(&mut chunks);
        assert_eq!(grid.last_mesh_top_vy[i], floor_vy + 3);
    }
}
