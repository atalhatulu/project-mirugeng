//! Connected, wavefront-by-wavefront Minecraft-style cellular automaton voxel water physics.
//!
//! Water advances strictly 1 voxel per tick from the current frontier generation,
//! keeping streams 100% connected (parents stay `WATER`), seeking downhill slopes
//! via a bounded BFS drop-off finder, and stopping at `WATER_BUCKET_MAX_LEVEL` on flat ground.

use std::collections::HashSet;

use glam::Vec3;

use crate::chunk_streamer::ChunkKey;
use crate::greedy_mesher::{GreedyChunkMesh, GREEDY_CHUNK_SIZE, LANDSCAPE_WATER_Y_M, MICRO_VOXEL_M};
use crate::material;

use super::EditableMicroWorld;

const MAX_FRONTIER_SIZE: usize = 24_000;
const MAX_SEED_SCAN_RADIUS: i32 = 28;
const MAX_FLOW_DIST_SQ: f32 = 36.0 * 36.0;
const MIN_FLOW_VY: i32 = 16;
const MAX_SLOPE_SEARCH_DEPTH: u8 = 9;

const FLAG_SEA: u16 = 0x8000;
const FLAG_FALLING: u16 = 0x4000;
const FLAG_FLOWING: u16 = 0x2000;
const LEVEL_MASK: u16 = 0x1FFF;

const COST_CARDINAL: u16 = 2;
const COST_DIAGONAL: u16 = 3;

pub const WATER_BUCKET_MIN_RADIUS_VOX: i32 = 1; // compact source on clicked block
/// Unified max horizontal flow level for ALL water (ocean, lake, and bucket).
pub const WATER_FLOW_MAX_LEVEL: u16 = 128; // 64 cardinal voxels = ~4.0 m reach
pub const WATER_BUCKET_MAX_LEVEL: u16 = WATER_FLOW_MAX_LEVEL;
pub const SEA_FLOW_MAX_LEVEL: u16 = WATER_FLOW_MAX_LEVEL;

const CARDINAL_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL_DIRS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

#[inline]
fn pack_water(level: u16, is_falling: bool, is_sea: bool) -> u16 {
    pack_water_ex(level, is_falling, is_sea, false)
}

#[inline]
fn pack_water_ex(level: u16, is_falling: bool, is_sea: bool, is_flowing: bool) -> u16 {
    (level & LEVEL_MASK)
        | if is_falling { FLAG_FALLING } else { 0 }
        | if is_sea { FLAG_SEA } else { 0 }
        | if is_flowing { FLAG_FLOWING } else { 0 }
}

#[inline]
fn unpack_water(bits: u16) -> (u16, bool, bool) {
    (
        bits & LEVEL_MASK,
        (bits & FLAG_FALLING) != 0,
        (bits & FLAG_SEA) != 0,
    )
}

#[inline]
fn unpack_water_ex(bits: u16) -> (u16, bool, bool, bool) {
    (
        bits & LEVEL_MASK,
        (bits & FLAG_FALLING) != 0,
        (bits & FLAG_SEA) != 0,
        (bits & FLAG_FLOWING) != 0,
    )
}

/// One tick of event-driven water flow simulation.
pub struct WaterFlowTick {
    pub dirty_chunks: Vec<(ChunkKey, [f32; 3], GreedyChunkMesh)>,
    pub splash_points: Vec<Vec3>,
    pub active_frontier: usize,
}

impl WaterFlowTick {
    #[inline]
    pub fn empty() -> Self {
        Self {
            dirty_chunks: Vec::new(),
            splash_points: Vec::new(),
            active_frontier: 0,
        }
    }
}

impl EditableMicroWorld {
    /// Clears all pending water flow frontier cells and tracked flow levels.
    pub fn clear_water_flow(&mut self) {
        self.water_frontier.clear();
        self.water_frontier_set.clear();
        self.water_levels.clear();
    }

    /// Returns the number of active water frontier cells awaiting simulation.
    #[inline]
    pub fn active_water_frontier(&self) -> usize {
        self.water_frontier.len()
    }

    #[inline]
    pub fn tracked_water_cell_count(&self) -> usize {
        self.water_levels.len()
    }

    /// Packs tracked `fluid.rs` water states into the shared 96×96 `u8` debug heatmap SSBO
    /// (`water_surface.glsl` `F9` palette: blue=still, cyan/yellow=flowing, orange=falling, red=frontier).
    pub fn sample_water_debug_heatmap_96x96(
        &self,
        origin_x_m: f32,
        origin_z_m: f32,
        size_m: f32,
    ) -> [[u32; 4]; 576] {
        let mut out = [[0u32; 4]; 576];
        if size_m <= 0.0 || self.water_levels.is_empty() {
            return out;
        }
        let mut max_q = [0u8; 96 * 96];
        let inv_size = 96.0 / size_m;
        for (&(vx, vy, vz), &packed) in &self.water_levels {
            let wx = (vx as f32 + 0.5) * MICRO_VOXEL_M;
            let wz = (vz as f32 + 0.5) * MICRO_VOXEL_M;
            let fx = (wx - origin_x_m) * inv_size;
            let fz = (wz - origin_z_m) * inv_size;
            if !(0.0..96.0).contains(&fx) || !(0.0..96.0).contains(&fz) {
                continue;
            }
            let gx = fx as usize;
            let gz = fz as usize;
            let (lvl, falling, _is_sea) = unpack_water(packed);
            let q = if self.water_frontier_set.contains(&(vx, vy, vz)) {
                255u8
            } else if falling {
                205u8
            } else if lvl > 0 {
                let max_l = WATER_FLOW_MAX_LEVEL.max(1) as f32;
                let t = 1.0 - (lvl as f32 / max_l).clamp(0.0, 1.0);
                (70.0 + t * 95.0).round().clamp(70.0, 165.0) as u8
            } else {
                0u8
            };
            let cell = gz * 96 + gx;
            if q > max_q[cell] {
                max_q[cell] = q;
            }
        }
        for (idx, &q) in max_q.iter().enumerate() {
            if q != 0 {
                out[idx / 16][(idx % 16) / 4] |= (q as u32) << ((idx % 4) * 8);
            }
        }
        out
    }

    #[inline]
    fn push_water_frontier(&mut self, coord: (i32, i32, i32), front: bool) {
        if self.water_frontier_set.len() >= MAX_FRONTIER_SIZE {
            return;
        }
        if self.water_frontier_set.insert(coord) {
            if front {
                self.water_frontier.push_front(coord);
            } else {
                self.water_frontier.push_back(coord);
            }
        }
    }

    #[inline]
    fn has_air_flow_neighbor(&self, vx: i32, vy: i32, vz: i32) -> bool {
        self.get_voxel(vx, vy - 1, vz) == material::AIR
            || self.get_voxel(vx + 1, vy, vz) == material::AIR
            || self.get_voxel(vx - 1, vy, vz) == material::AIR
            || self.get_voxel(vx, vy, vz + 1) == material::AIR
            || self.get_voxel(vx, vy, vz - 1) == material::AIR
    }

    /// Bounded zero-allocation multi-source BFS (depth <= `MAX_SLOPE_SEARCH_DEPTH`) returning
    /// the shortest horizontal distance from each candidate in `candidates` to any drop-off cell
    /// (`below == AIR`). Uses a single stack-allocated visited grid instead of 8 separate BFSes.
    fn multi_source_dropoff_dists(
        &self,
        origin_x: i32,
        vy: i32,
        origin_z: i32,
        candidates: &[(i32, i32, u16)],
        out_dists: &mut [Option<u8>; 8],
    ) {
        *out_dists = [None; 8];
        const SEARCH_RAD: i32 = 10;
        const SEARCH_GRID: usize = 21;
        let mut queue = [(0i8, 0i8, 0u8, 0u8); SEARCH_GRID * SEARCH_GRID * 2];
        let mut head = 0usize;
        let mut tail = 0usize;

        // First check immediate drop-offs (`dist == 0`) and seed remaining candidates.
        let mut any_immediate = false;
        for (ci, &(nx, nz, _)) in candidates.iter().enumerate() {
            if self.get_voxel(nx, vy - 1, nz) == material::AIR {
                out_dists[ci] = Some(0);
                any_immediate = true;
            }
        }
        if any_immediate {
            return;
        }
        for (ci, &(nx, nz, _)) in candidates.iter().enumerate() {
            let ox = nx - origin_x;
            let oz = nz - origin_z;
            if ox.abs() > SEARCH_RAD || oz.abs() > SEARCH_RAD {
                continue;
            }
            if tail < queue.len() {
                queue[tail] = (ox as i8, oz as i8, 0, ci as u8);
                tail += 1;
            }
        }

        // Single multi-source wave expansion tagged with originating candidate index.
        let mut cand_visited = [[false; SEARCH_GRID * SEARCH_GRID]; 8];
        for (ci, &(nx, nz, _)) in candidates.iter().enumerate() {
            let ox = nx - origin_x;
            let oz = nz - origin_z;
            if ox.abs() <= SEARCH_RAD && oz.abs() <= SEARCH_RAD {
                let gi = (ox + SEARCH_RAD) as usize * SEARCH_GRID + (oz + SEARCH_RAD) as usize;
                cand_visited[ci][gi] = true;
            }
        }
        while head < tail {
            let (ox, oz, dist, ci) = queue[head];
            head += 1;
            let ci_u = ci as usize;
            if out_dists[ci_u].is_some() || dist >= MAX_SLOPE_SEARCH_DEPTH {
                continue;
            }
            let cx = origin_x + ox as i32;
            let cz = origin_z + oz as i32;
            for (dx, dz) in CARDINAL_DIRS {
                let nox = ox as i32 + dx;
                let noz = oz as i32 + dz;
                if nox < -SEARCH_RAD || nox > SEARCH_RAD || noz < -SEARCH_RAD || noz > SEARCH_RAD {
                    continue;
                }
                let gi = (nox + SEARCH_RAD) as usize * SEARCH_GRID + (noz + SEARCH_RAD) as usize;
                if cand_visited[ci_u][gi] {
                    continue;
                }
                cand_visited[ci_u][gi] = true;
                let nx = cx + dx;
                let nz = cz + dz;
                if self.get_voxel(nx, vy, nz) != material::AIR {
                    continue;
                }
                let nd = dist + 1;
                if self.get_voxel(nx, vy - 1, nz) == material::AIR {
                    out_dists[ci_u] = Some(nd);
                    break;
                }
                if tail < queue.len() {
                    queue[tail] = (nox as i8, noz as i8, nd, ci);
                    tail += 1;
                }
            }
        }
    }

    /// Bounded flood-fill on `y_layer` checking whether the water pocket is completely
    /// enclosed by solid walls (no adjacent `AIR`). When enclosed, appends any upper-layer
    /// `(x, y_layer + 1, z)` water cells that still have horizontal `AIR` to `out_upper_wake`.
    fn check_enclosed_layer(
        &self,
        start_x: i32,
        y_layer: i32,
        start_z: i32,
        out_upper_wake: Option<&mut Vec<(i32, i32, i32)>>,
        enclosed_cache: &mut std::collections::HashMap<(i32, i32, i32), bool>,
    ) -> bool {
        const MAX_SCAN: usize = 6400;
        const RAD: i32 = 48;
        const DIM: usize = (RAD * 2 + 1) as usize;
        let mut visited = [false; DIM * DIM];
        let mut stack = [(0i8, 0i8); MAX_SCAN];
        let mut visited_coords: Vec<(i32, i32, i32)> = Vec::with_capacity(64);
        let mut sp = 0usize;
        visited[RAD as usize * DIM + RAD as usize] = true;
        stack[sp] = (0, 0);
        sp += 1;
        let mut checked = 0usize;
        let mut wake_candidates: Vec<(i32, i32, i32)> = Vec::new();
        let collect_wake = out_upper_wake.is_some();
        let mut open_leak = false;

        while sp > 0 && checked < MAX_SCAN {
            sp -= 1;
            let (ox, oz) = stack[sp];
            checked += 1;
            let cx = start_x + ox as i32;
            let cz = start_z + oz as i32;
            visited_coords.push((cx, y_layer, cz));
            // If any cell in this layer still has AIR underneath, the layer is still draining downward.
            if self.get_voxel(cx, y_layer - 1, cz) == material::AIR {
                open_leak = true;
                break;
            }
            if collect_wake
                && self.get_voxel(cx, y_layer + 1, cz) == material::WATER
                && CARDINAL_DIRS
                    .iter()
                    .any(|&(ax, az)| self.get_voxel(cx + ax, y_layer + 1, cz + az) == material::AIR)
            {
                wake_candidates.push((cx, y_layer + 1, cz));
            }
            for (dx, dz) in CARDINAL_DIRS {
                let nx = cx + dx;
                let nz = cz + dz;
                let mat = self.get_voxel(nx, y_layer, nz);
                if mat == material::AIR {
                    open_leak = true;
                    break;
                }
                if mat == material::WATER {
                    let nox = ox as i32 + dx;
                    let noz = oz as i32 + dz;
                    if nox.abs() > RAD || noz.abs() > RAD {
                        enclosed_cache.insert((start_x, y_layer, start_z), false);
                        return false;
                    }
                    let gi = (nox + RAD) as usize * DIM + (noz + RAD) as usize;
                    if !visited[gi] {
                        if sp >= MAX_SCAN {
                            enclosed_cache.insert((start_x, y_layer, start_z), false);
                            return false;
                        }
                        visited[gi] = true;
                        stack[sp] = (nox as i8, noz as i8);
                        sp += 1;
                    }
                }
            }
            if open_leak {
                break;
            }
        }
        if open_leak {
            for coord in visited_coords {
                enclosed_cache.insert(coord, false);
            }
            return false;
        }
        let enclosed = checked < MAX_SCAN && sp == 0;
        if enclosed {
            for coord in visited_coords {
                enclosed_cache.insert(coord, true);
            }
            if let Some(dst) = out_upper_wake {
                dst.extend(wake_candidates);
            }
        } else {
            enclosed_cache.insert((start_x, y_layer, start_z), false);
        }
        enclosed
    }

    /// Flat batch-fill for an enclosed pit layer `y_layer`: if the `AIR + WATER` interior
    /// reachable from `(seed_x, seed_z)` on `y_layer` is completely surrounded by solid walls
    /// and every cell has solid/water support below (`y_layer - 1 != AIR`), fills the entire
    /// layer at once instead of crawling 1 voxel per tick.
    /// Returns `true` if the layer was batch-filled (or partially filled up to chunk budget).
    fn fill_enclosed_layer_batch(
        &mut self,
        seed_x: i32,
        y_layer: i32,
        seed_z: i32,
        is_sea: bool,
        dirty_keys: &mut HashSet<(i32, i32, i32)>,
        max_dirty_chunks: usize,
    ) -> bool {
        const MAX_SCAN: usize = 6400;
        const RAD: i32 = 48;
        const DIM: usize = (RAD * 2 + 1) as usize;
        let cs = GREEDY_CHUNK_SIZE as i32;
        let mut visited = [false; DIM * DIM];
        let mut stack = [(0i8, 0i8); MAX_SCAN];
        let mut sp = 0usize;
        visited[RAD as usize * DIM + RAD as usize] = true;
        stack[sp] = (0, 0);
        sp += 1;
        let mut checked = 0usize;
        let mut to_fill: Vec<(i32, i32, u16)> = Vec::new();
        let mut upper_seeds: Vec<(i32, i32, i32)> = Vec::new();

        while sp > 0 && checked < MAX_SCAN {
            sp -= 1;
            let (ox, oz) = stack[sp];
            checked += 1;
            let cx = seed_x + ox as i32;
            let cz = seed_z + oz as i32;
            if self.get_voxel(cx, y_layer - 1, cz) == material::AIR {
                return false;
            }
            if self.get_voxel(cx, y_layer, cz) == material::AIR {
                let dist = (ox.unsigned_abs() as u16 + oz.unsigned_abs() as u16)
                    .saturating_mul(COST_CARDINAL)
                    .max(COST_CARDINAL)
                    .min(WATER_FLOW_MAX_LEVEL);
                to_fill.push((cx, cz, dist));
            }
            if self.get_voxel(cx, y_layer + 1, cz) == material::WATER {
                upper_seeds.push((cx, y_layer + 1, cz));
            }
            for (dx, dz) in CARDINAL_DIRS {
                let nx = cx + dx;
                let nz = cz + dz;
                let mat = self.get_voxel(nx, y_layer, nz);
                if mat == material::AIR || mat == material::WATER {
                    let nox = ox as i32 + dx;
                    let noz = oz as i32 + dz;
                    if nox.abs() > RAD || noz.abs() > RAD {
                        return false;
                    }
                    let gi = (nox + RAD) as usize * DIM + (noz + RAD) as usize;
                    if !visited[gi] {
                        if sp >= MAX_SCAN {
                            return false;
                        }
                        visited[gi] = true;
                        stack[sp] = (nox as i8, noz as i8);
                        sp += 1;
                    }
                }
            }
        }
        if checked >= MAX_SCAN || sp > 0 || to_fill.is_empty() {
            return false;
        }
        // Sort by distance from seed so any chunk-budget split stays connected.
        to_fill.sort_unstable_by_key(|&(_, _, d)| d);
        let mut all_placed = true;
        for (fx, fz, lvl) in to_fill {
            let ck = (fx.div_euclid(cs), y_layer.div_euclid(cs), fz.div_euclid(cs));
            let extra = usize::from(!dirty_keys.contains(&ck));
            if dirty_keys.len() + extra > max_dirty_chunks {
                all_placed = false;
                break;
            }
            if self.set_voxel_and_padding(fx, y_layer, fz, material::WATER, true, dirty_keys) {
                self.water_levels
                    .insert((fx, y_layer, fz), pack_water_ex(lvl, false, is_sea, true));
            }
        }
        if all_placed {
            for uc in upper_seeds {
                self.push_water_frontier(uc, false);
            }
        } else {
            self.push_water_frontier((seed_x, y_layer, seed_z), false);
        }
        true
    }

    /// Unpins any bucket water sources near `center_m` that lost their solid support
    /// (e.g. when the player carves the dirt block under a placed source), allowing them
    /// and their downstream waterfalls to drain away cleanly.
    pub fn drain_unsupported_sources_near(&mut self, center_m: Vec3, radius_m: f32) {
        let sea_vy = (LANDSCAPE_WATER_Y_M / MICRO_VOXEL_M).ceil() as i32;
        let r_vox = ((radius_m.clamp(0.25, 4.0) / MICRO_VOXEL_M).ceil() as i32).max(2);
        let cx = (center_m.x / MICRO_VOXEL_M).floor() as i32;
        let cy = (center_m.y / MICRO_VOXEL_M).floor() as i32;
        let cz = (center_m.z / MICRO_VOXEL_M).floor() as i32;
        let mut to_unpin: Vec<(i32, i32, i32)> = Vec::new();
        for (&(vx, vy, vz), &packed) in &self.water_levels {
            if vy <= sea_vy {
                continue;
            }
            if (vx - cx).abs() > r_vox || (vy - cy).abs() > r_vox || (vz - cz).abs() > r_vox {
                continue;
            }
            let (_lvl, _fall, _sea, is_flowing) = unpack_water_ex(packed);
            if is_flowing {
                continue;
            }
            let below = self.get_voxel(vx, vy - 1, vz);
            let solid_below = below != material::AIR && below != material::WATER;
            let solid_side = CARDINAL_DIRS.iter().any(|&(dx, dz)| {
                let m = self.get_voxel(vx + dx, vy, vz + dz);
                m != material::AIR && m != material::WATER
            });
            if !solid_below && !solid_side {
                to_unpin.push((vx, vy, vz));
            }
        }
        for (vx, vy, vz) in to_unpin {
            self.water_levels
                .insert((vx, vy, vz), pack_water_ex(0, false, false, true));
            self.push_water_frontier((vx, vy, vz), false);
        }
    }

    /// Wakes adjacent water cells after a solid block overwrites a water voxel so cut-off
    /// downstream water drains cleanly.
    pub(super) fn notify_water_overwritten(&mut self, vx: i32, vy: i32, vz: i32) {
        self.water_levels.remove(&(vx, vy, vz));
        for (dx, dy, dz) in [
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
            (0, -1, 0),
            (0, 1, 0),
        ] {
            let nc = (vx + dx, vy + dy, vz + dz);
            if self.get_voxel(nc.0, nc.1, nc.2) == material::WATER {
                self.push_water_frontier(nc, false);
            }
        }
    }

    /// Seeds the water flow frontier around `center_m` within `radius_m`
    /// (clamped to `[0.5, 6.0]` meters and at most `28` voxels per axis).
    ///
    /// Natural sea/lake water voxels not yet tracked in `water_levels` are
    /// treated as level `0` (source blocks) for coastal pit filling.
    pub fn seed_water_flow_near(&mut self, center_m: Vec3, radius_m: f32) {
        let clamped_r = radius_m.clamp(0.5, 6.0);
        let r_vox = ((clamped_r / MICRO_VOXEL_M).ceil() as i32).clamp(1, MAX_SEED_SCAN_RADIUS);

        let cx = (center_m.x / MICRO_VOXEL_M).floor() as i32;
        let cy = (center_m.y / MICRO_VOXEL_M).floor() as i32;
        let cz = (center_m.z / MICRO_VOXEL_M).floor() as i32;

        let vx0 = cx - r_vox;
        let vx1 = cx + r_vox;
        let vy0 = (cy - r_vox).max(MIN_FLOW_VY);
        let vy1 = cy + r_vox;
        let vz0 = cz - r_vox;
        let vz1 = cz + r_vox;

        let sea_vy = (LANDSCAPE_WATER_Y_M / MICRO_VOXEL_M).ceil() as i32;

        for vy in vy0..=vy1 {
            for vz in vz0..=vz1 {
                for vx in vx0..=vx1 {
                    if self.water_frontier_set.len() >= MAX_FRONTIER_SIZE {
                        return;
                    }
                    if self.get_voxel(vx, vy, vz) == material::WATER
                        && self.has_air_flow_neighbor(vx, vy, vz)
                    {
                        let is_sea = vy <= sea_vy;
                        self.water_levels
                            .entry((vx, vy, vz))
                            .or_insert_with(|| pack_water(0, false, is_sea));
                        self.push_water_frontier((vx, vy, vz), false);
                    }
                }
            }
        }

        // Check the 1-voxel outer shell for pond/bucket water or coastal water
        // (avoid waking deep open-ocean floor layers).
        let svx0 = vx0 - 1;
        let svx1 = vx1 + 1;
        let svy0 = (vy0 - 1).max(MIN_FLOW_VY).max(sea_vy - 4);
        let svy1 = vy1 + 1;
        let svz0 = vz0 - 1;
        let svz1 = vz1 + 1;

        if svy0 <= svy1 {
            for vy in svy0..=svy1 {
                for vz in svz0..=svz1 {
                    for vx in svx0..=svx1 {
                        let on_shell = vx == svx0
                            || vx == svx1
                            || vy == svy0
                            || vy == svy1
                            || vz == svz0
                            || vz == svz1;
                        if !on_shell {
                            continue;
                        }
                        if self.water_frontier_set.len() >= MAX_FRONTIER_SIZE {
                            return;
                        }
                        if self.get_voxel(vx, vy, vz) == material::WATER
                            && self.has_air_flow_neighbor(vx, vy, vz)
                        {
                            let is_sea = vy <= sea_vy;
                            self.water_levels
                                .entry((vx, vy, vz))
                                .or_insert_with(|| pack_water(0, false, is_sea));
                            self.push_water_frontier((vx, vy, vz), false);
                        }
                    }
                }
            }
        }
    }

    /// Places a single thin layer (`dy = 0`) source cluster (plus-shape, 5 voxels)
    /// centered at `center_m`, marks each voxel as source level `0`, and pushes
    /// them to `water_frontier`.
    pub fn place_water_bucket(&mut self, center_m: Vec3) -> WaterFlowTick {
        let cx = (center_m.x / MICRO_VOXEL_M).floor() as i32;
        let cy = (center_m.y / MICRO_VOXEL_M).floor() as i32;
        let cz = (center_m.z / MICRO_VOXEL_M).floor() as i32;
        let r = WATER_BUCKET_MIN_RADIUS_VOX;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut placed_coords: Vec<(i32, i32, i32)> = Vec::new();

        if cy > MIN_FLOW_VY {
            let vy = cy;
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz > 1 {
                        continue;
                    }
                    let vx = cx + dx;
                    let vz = cz + dz;
                    if self.get_voxel(vx, vy, vz) == material::AIR
                        && self.set_voxel_and_padding(
                            vx,
                            vy,
                            vz,
                            material::WATER,
                            true,
                            &mut dirty_keys,
                        )
                    {
                        self.water_levels
                            .insert((vx, vy, vz), pack_water(0, false, false));
                        placed_coords.push((vx, vy, vz));
                    }
                }
            }
        }

        for coord in placed_coords {
            self.push_water_frontier(coord, false);
            let (vx, vy, vz) = coord;
            // Wake adjacent sleeping water cells so multiple buckets merge and continue filling.
            for (dx, dy, dz) in [
                (-1, 0, 0),
                (1, 0, 0),
                (0, 0, -1),
                (0, 0, 1),
                (0, -1, 0),
                (0, 1, 0),
            ] {
                let nc = (vx + dx, vy + dy, vz + dz);
                if self.get_voxel(nc.0, nc.1, nc.2) == material::WATER {
                    self.push_water_frontier(nc, false);
                }
            }
        }

        let dirty_chunks = if dirty_keys.is_empty() {
            Vec::new()
        } else {
            self.mesh_dirty_chunks_parallel(&dirty_keys)
        };

        WaterFlowTick {
            dirty_chunks,
            splash_points: vec![center_m],
            active_frontier: self.water_frontier.len(),
        }
    }

    /// Advances connected wavefront water flow by **strictly 1 voxel per tick**
    /// (snapshotting `water_frontier.len()` at tick start so newly placed water
    /// voxels are always pushed to the back for the next tick).
    pub fn step_water_flow(
        &mut self,
        player_pos: Vec3,
        max_steps: usize,
        max_dirty_chunks: usize,
    ) -> WaterFlowTick {
        if self.water_frontier.is_empty() || max_steps == 0 {
            return WaterFlowTick::empty();
        }

        self.water_tick_counter = self.water_tick_counter.wrapping_add(1);

        let wave_len = self.water_frontier.len().min(max_steps);
        let cs = GREEDY_CHUNK_SIZE as i32;
        let sea_vy = (LANDSCAPE_WATER_Y_M / MICRO_VOXEL_M).ceil() as i32;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut splash_points: Vec<Vec3> = Vec::new();
        let mut enclosed_cache: std::collections::HashMap<(i32, i32, i32), bool> =
            std::collections::HashMap::new();
        let mut wake_buf: Vec<(i32, i32, i32)> = Vec::new();
        let mut placed = 0usize;

        for _ in 0..wave_len {
            let Some((vx, vy, vz)) = self.water_frontier.pop_front() else {
                break;
            };
            self.water_frontier_set.remove(&(vx, vy, vz));

            let wp = Vec3::new(
                (vx as f32 + 0.5) * MICRO_VOXEL_M,
                (vy as f32 + 0.5) * MICRO_VOXEL_M,
                (vz as f32 + 0.5) * MICRO_VOXEL_M,
            );
            if wp.distance_squared(player_pos) > MAX_FLOW_DIST_SQ || vy <= MIN_FLOW_VY {
                continue;
            }
            if self.get_voxel(vx, vy, vz) != material::WATER {
                self.water_levels.remove(&(vx, vy, vz));
                continue;
            }

            let (level, is_falling, is_sea, is_flowing) = self
                .water_levels
                .get(&(vx, vy, vz))
                .copied()
                .map(unpack_water_ex)
                .unwrap_or((0, false, vy <= sea_vy, false));

            let max_level = WATER_FLOW_MAX_LEVEL;

            let chunk_budget_ok = |nx: i32, ny: i32, nz: i32, dk: &HashSet<(i32, i32, i32)>| {
                let new_ck = (nx.div_euclid(cs), ny.div_euclid(cs), nz.div_euclid(cs));
                let extra = usize::from(!dk.contains(&new_ck));
                dk.len() + extra <= max_dirty_chunks
            };

            // Rule 0 — Draining: non-source flowing water without an upstream feeder recedes to AIR.
            if is_flowing {
                let mut fed = self.get_voxel(vx, vy + 1, vz) == material::WATER;
                if !fed && level > 0 {
                    for (dx, dz, step_cost) in CARDINAL_DIRS
                        .into_iter()
                        .map(|(dx, dz)| (dx, dz, COST_CARDINAL))
                        .chain(
                            DIAGONAL_DIRS
                                .into_iter()
                                .map(|(dx, dz)| (dx, dz, COST_DIAGONAL)),
                        )
                    {
                        let nx = vx + dx;
                        let nz = vz + dz;
                        if self.get_voxel(nx, vy, nz) == material::WATER {
                            let (nlvl, _nfall, _nsea, nflow) = self
                                .water_levels
                                .get(&(nx, vy, nz))
                                .copied()
                                .map(unpack_water_ex)
                                .unwrap_or((0, false, vy <= sea_vy, false));
                            if (!nflow && nlvl <= level) || nlvl.saturating_add(step_cost) <= level
                            {
                                fed = true;
                                break;
                            }
                        }
                    }
                }
                if !fed {
                    if !chunk_budget_ok(vx, vy, vz, &dirty_keys) {
                        self.push_water_frontier((vx, vy, vz), true);
                        break;
                    }
                    if self.set_voxel_and_padding(vx, vy, vz, material::AIR, true, &mut dirty_keys) {
                        self.water_levels.remove(&(vx, vy, vz));
                        enclosed_cache.retain(|&(_, cy, _), _| cy != vy);
                        for (dx, dy, dz) in [
                            (-1, 0, 0),
                            (1, 0, 0),
                            (0, 0, -1),
                            (0, 0, 1),
                            (-1, 0, -1),
                            (1, 0, -1),
                            (-1, 0, 1),
                            (1, 0, 1),
                            (0, -1, 0),
                            (0, 1, 0),
                        ] {
                            let nc = (vx + dx, vy + dy, vz + dz);
                            if self.get_voxel(nc.0, nc.1, nc.2) == material::WATER {
                                self.push_water_frontier(nc, false);
                            }
                        }
                    }
                    continue;
                }
            }

            // Rule 1 — Gravity (Connected Waterfall Down).
            // Single 1-voxel drops preserve `level` (no 45° triangle fan on small slopes).
            // Real 3+ voxel vertical drops partially reset level so waterfalls continue flowing.
            let below = self.get_voxel(vx, vy - 1, vz);
            if below == material::AIR {
                if !chunk_budget_ok(vx, vy - 1, vz, &dirty_keys) {
                    self.push_water_frontier((vx, vy, vz), true);
                    break;
                }
                if self.set_voxel_and_padding(
                    vx,
                    vy - 1,
                    vz,
                    material::WATER,
                    true,
                    &mut dirty_keys,
                ) {
                    let is_real_drop = self.get_voxel(vx, vy + 1, vz) == material::WATER;
                    let fall_level = if is_real_drop {
                        // Any 2+ voxel vertical drop resets level so the pool/pit below fills completely.
                        0
                    } else {
                        COST_CARDINAL
                    };
                    self.water_levels
                        .insert((vx, vy - 1, vz), pack_water_ex(fall_level, true, is_sea, true));
                    self.push_water_frontier((vx, vy - 1, vz), false);
                    enclosed_cache.retain(|&(_, cy, _), _| cy != vy - 1);
                    placed += 1;
                    if splash_points.len() < 6 && placed % 19 == 0 {
                        splash_points.push(wp);
                    }
                }
                continue;
            }

            // Clear falling flag once the voxel has landed on solid ground or water.
            if is_falling {
                self.water_levels
                    .insert((vx, vy, vz), pack_water_ex(level, false, is_sea, is_flowing));
                if self.get_voxel(vx, vy + 1, vz) == material::WATER {
                    self.push_water_frontier((vx, vy + 1, vz), false);
                }
            }

            // Rule 2 — Horizontal Flow (unified for ocean and bucket water).
            // Water sitting on top of water only spreads when the lower layer is completely
            // enclosed by solid walls and has no AIR underneath (prevents 45° water pyramids on
            // open ground while allowing true flat bottom-up filling in carved bowls/pits).
            let on_water = below == material::WATER;
            let mut spill_into_hole_only = false;
            if on_water {
                let below_y = vy - 1;
                let below_supported = self.get_voxel(vx, below_y - 1, vz) != material::AIR;
                let lower_enclosed = if !below_supported {
                    false
                } else if let Some(&cached) = enclosed_cache.get(&(vx, below_y, vz)) {
                    cached
                } else {
                    let below_imm_sealed = CARDINAL_DIRS
                        .iter()
                        .all(|&(dx, dz)| self.get_voxel(vx + dx, below_y, vz + dz) != material::AIR);
                    if !below_imm_sealed {
                        enclosed_cache.insert((vx, below_y, vz), false);
                        false
                    } else {
                        self.check_enclosed_layer(vx, below_y, vz, None, &mut enclosed_cache)
                    }
                };
                if !lower_enclosed {
                    // If this is a pool surface (>= 2 cardinal WATER neighbors, not a thin waterfall)
                    // bordering a newly carved drop-off hole (`AIR` beside and below), allow spilling
                    // into that hole instead of freezing as a hollow water wall.
                    let pool_nbrs = CARDINAL_DIRS
                        .iter()
                        .filter(|&&(dx, dz)| self.get_voxel(vx + dx, vy, vz + dz) == material::WATER)
                        .count();
                    let has_adjacent_hole = pool_nbrs >= 2
                        && CARDINAL_DIRS.iter().any(|&(dx, dz)| {
                            self.get_voxel(vx + dx, vy, vz + dz) == material::AIR
                                && self.get_voxel(vx + dx, vy - 1, vz + dz) == material::AIR
                        });
                    if has_adjacent_hole {
                        spill_into_hole_only = true;
                    } else {
                        continue;
                    }
                }
            }
            let mut air_neighbors: Vec<(i32, i32, u16)> = Vec::with_capacity(8);
            for (dx, dz) in CARDINAL_DIRS {
                let nx = vx + dx;
                let nz = vz + dz;
                let mat = self.get_voxel(nx, vy, nz);
                if mat == material::AIR {
                    if spill_into_hole_only {
                        if self.get_voxel(nx, vy - 1, nz) == material::AIR {
                            air_neighbors.push((nx, nz, COST_CARDINAL));
                        }
                    } else if !on_water || self.get_voxel(nx, vy - 1, nz) != material::AIR {
                        // Water sitting on water never overhangs into mid-air; it strictly rises bottom-up.
                        air_neighbors.push((nx, nz, COST_CARDINAL));
                    }
                } else if mat == material::WATER {
                    // When two flows meet, keep the lower level (closer to source) and wake neighbor.
                    let cand_level = level.saturating_add(COST_CARDINAL).min(max_level);
                    let cur_entry = self.water_levels.get(&(nx, vy, nz)).copied();
                    let (nbr_lvl, nbr_fall, nbr_sea, nbr_flow) = cur_entry
                        .map(unpack_water_ex)
                        .unwrap_or((0, false, vy <= sea_vy, false));
                    if cand_level < nbr_lvl {
                        self.water_levels
                            .insert((nx, vy, nz), pack_water_ex(cand_level, nbr_fall, nbr_sea || is_sea, nbr_flow));
                        self.push_water_frontier((nx, vy, nz), false);
                    }
                }
            }
            for (dx, dz) in DIAGONAL_DIRS {
                if spill_into_hole_only {
                    break;
                }
                // Prevent corner cutting across solid blocks.
                let side_a = self.get_voxel(vx + dx, vy, vz);
                let side_b = self.get_voxel(vx, vy, vz + dz);
                if (side_a != material::AIR && side_a != material::WATER)
                    || (side_b != material::AIR && side_b != material::WATER)
                {
                    continue;
                }
                let nx = vx + dx;
                let nz = vz + dz;
                let mat = self.get_voxel(nx, vy, nz);
                if mat == material::AIR {
                    if !on_water || self.get_voxel(nx, vy - 1, nz) != material::AIR {
                        air_neighbors.push((nx, nz, COST_DIAGONAL));
                    }
                } else if mat == material::WATER {
                    let cand_level = level.saturating_add(COST_DIAGONAL).min(max_level);
                    let cur_entry = self.water_levels.get(&(nx, vy, nz)).copied();
                    let (nbr_lvl, nbr_fall, nbr_sea, nbr_flow) = cur_entry
                        .map(unpack_water_ex)
                        .unwrap_or((0, false, vy <= sea_vy, false));
                    if cand_level < nbr_lvl {
                        self.water_levels
                            .insert((nx, vy, nz), pack_water_ex(cand_level, nbr_fall, nbr_sea || is_sea, nbr_flow));
                        self.push_water_frontier((nx, vy, nz), false);
                    }
                }
            }
            if air_neighbors.is_empty() {
                // When a cell has no horizontal AIR left, check once per tick whether layer `vy`
                // just became completely enclosed; if so, wake all upper-layer waterfall/pool cells.
                let already_checked = enclosed_cache.contains_key(&(vx, vy, vz));
                if !already_checked {
                    wake_buf.clear();
                    let enc = self.check_enclosed_layer(
                        vx,
                        vy,
                        vz,
                        Some(&mut wake_buf),
                        &mut enclosed_cache,
                    );
                    if enc {
                        // Batch-fill the enclosed upper layer flat in one step when fully walled;
                        // fall back to normal wavefront if the upper layer reaches an open rim.
                        let mut batch_done = false;
                        if let Some(&(ux, uy, uz)) = wake_buf.first() {
                            if self.fill_enclosed_layer_batch(
                                ux,
                                uy,
                                uz,
                                is_sea,
                                &mut dirty_keys,
                                max_dirty_chunks,
                            ) {
                                enclosed_cache.retain(|&(_, cy, _), _| cy != uy);
                                batch_done = true;
                            }
                        }
                        if !batch_done {
                            for uc in wake_buf.drain(..) {
                                self.push_water_frontier(uc, false);
                            }
                        } else {
                            wake_buf.clear();
                        }
                    }
                }
                continue;
            }

            let mut out_dists = [None; 8];
            self.multi_source_dropoff_dists(vx, vy, vz, &air_neighbors, &mut out_dists);
            let mut best_key: Option<(u8, u16)> = None;
            for (ci, &(_, _, step_cost)) in air_neighbors.iter().enumerate() {
                if let Some(d) = out_dists[ci] {
                    let key = (d, step_cost);
                    best_key = Some(best_key.map_or(key, |b| b.min(key)));
                }
            }

            // Zemin eğimliyse (`best_key.is_some()`): (d, step_cost) önceliğiyle yalnızca en kısa
            // iniş yönüne doğru ak ve `max_level` sınırını kontrollü uygula.
            let is_sloped = best_key.is_some();
            let chosen: Vec<(i32, i32, u16)> = if let Some(min_key) = best_key {
                air_neighbors
                    .into_iter()
                    .enumerate()
                    .filter_map(|(ci, entry)| {
                        (out_dists[ci] == Some(min_key.0) && entry.2 == min_key.1)
                            .then_some(entry)
                    })
                    .collect()
            } else {
                if level >= max_level {
                    continue;
                }
                air_neighbors
                    .into_iter()
                    .filter(|&(_, _, step_cost)| level + step_cost <= max_level)
                    .collect()
            };
            if chosen.is_empty() {
                continue;
            }

            let mut budget_hit = false;
            for (nx, nz, step_cost) in chosen {
                if !chunk_budget_ok(nx, vy, nz, &dirty_keys) {
                    self.push_water_frontier((vx, vy, vz), true);
                    budget_hit = true;
                    break;
                }
                if self.set_voxel_and_padding(
                    nx,
                    vy,
                    nz,
                    material::WATER,
                    true,
                    &mut dirty_keys,
                ) {
                    let next_level = if is_sloped {
                        (level + step_cost).min(max_level)
                    } else {
                        level + step_cost
                    };
                    self.water_levels.insert(
                        (nx, vy, nz),
                        pack_water_ex(next_level, false, is_sea, true),
                    );
                    enclosed_cache.retain(|&(_, cy, _), _| cy != vy);
                    self.push_water_frontier((nx, vy, nz), false);
                    if self.get_voxel(nx, vy + 1, nz) == material::WATER
                        && CARDINAL_DIRS
                            .iter()
                            .any(|&(ax, az)| self.get_voxel(nx + ax, vy + 1, nz + az) == material::AIR)
                    {
                        self.push_water_frontier((nx, vy + 1, nz), false);
                    }
                    // Wake 4 horizontal upper neighbors (only if exposed to AIR) so enclosed layers fill cleanly.
                    for (ux, uz) in CARDINAL_DIRS {
                        let ux_x = nx + ux;
                        let uz_z = nz + uz;
                        if self.get_voxel(ux_x, vy + 1, uz_z) == material::WATER
                            && CARDINAL_DIRS.iter().any(|&(ax, az)| {
                                self.get_voxel(ux_x + ax, vy + 1, uz_z + az) == material::AIR
                            })
                        {
                            self.push_water_frontier((ux_x, vy + 1, uz_z), false);
                        }
                    }
                    placed += 1;
                    if splash_points.len() < 6 && placed % 37 == 0 {
                        splash_points.push(Vec3::new(
                            (nx as f32 + 0.5) * MICRO_VOXEL_M,
                            (vy as f32 + 0.5) * MICRO_VOXEL_M,
                            (nz as f32 + 0.5) * MICRO_VOXEL_M,
                        ));
                    }
                }
            }
            if budget_hit {
                break;
            }
        }

        let dirty_chunks = if dirty_keys.is_empty() {
            Vec::new()
        } else {
            self.mesh_dirty_chunks_parallel(&dirty_keys)
        };

        WaterFlowTick {
            dirty_chunks,
            splash_points,
            active_frontier: self.water_frontier.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::greedy_mesher::PaddedChunk;
    use std::collections::HashMap;

    fn count_water_voxels(
        world: &EditableMicroWorld,
        x0: i32,
        x1: i32,
        y0: i32,
        y1: i32,
        z0: i32,
        z1: i32,
    ) -> usize {
        let mut count = 0usize;
        for vy in y0..=y1 {
            for vz in z0..=z1 {
                for vx in x0..=x1 {
                    if world.get_voxel(vx, vy, vz) == material::WATER {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    fn make_flat_world(floor_vy: i32) -> EditableMicroWorld {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                chunk.set(x + 1, floor_vy as usize + 1, z + 1, material::STONE);
            }
        }
        chunks.insert((0, 0, 0), chunk);
        EditableMicroWorld::new_from_chunks(1, chunks)
    }

    #[test]
    fn test_water_flows_connected_wavefront_one_step_per_tick() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Low floor at vy = 18; no ledge right under (15, 24, 15).
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                chunk.set(x + 1, 18 + 1, z + 1, material::STONE);
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        let center = Vec3::new(15.5 * MICRO_VOXEL_M, 24.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);
        assert_eq!(world.get_voxel(15, 24, 15), material::WATER);
        assert_eq!(world.get_voxel(15, 23, 15), material::AIR);

        // Step strictly 1 tick.
        world.step_water_flow(center, 180, 4);

        // Parent source must STILL be WATER (connected!).
        assert_eq!(world.get_voxel(15, 24, 15), material::WATER);
        // Water must have dropped ONLY 1 voxel (no teleporting!).
        assert_eq!(world.get_voxel(15, 23, 15), material::WATER);
        assert_eq!(world.get_voxel(15, 22, 15), material::AIR);
    }

    #[test]
    fn test_water_seeks_downhill_slope_like_minecraft() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Ledge at vy = 22 covering x = 0..=17, drop-off at x = 18.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..=17 {
                chunk.set(x + 1, 22 + 1, z + 1, material::STONE);
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        // Place a single source voxel at (16, 23, 15), 2 voxels from the cliff drop at x=18.
        let mut dirty = HashSet::new();
        world.set_voxel_and_padding(16, 23, 15, material::WATER, true, &mut dirty);
        world.water_levels.insert((16, 23, 15), 0);
        world.push_water_frontier((16, 23, 15), false);

        let center = Vec3::new(16.5 * MICRO_VOXEL_M, 23.5 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.step_water_flow(center, 180, 4);

        // Must flow toward the cliff drop (+X), NOT toward the opposite flat side (-X) or diagonals.
        assert_eq!(world.get_voxel(17, 23, 15), material::WATER);
        assert_eq!(world.get_voxel(15, 23, 15), material::AIR);
        assert_eq!(world.get_voxel(16, 23, 14), material::AIR);
        assert_eq!(world.get_voxel(16, 23, 16), material::AIR);
        assert_eq!(world.get_voxel(17, 23, 14), material::AIR);
        assert_eq!(world.get_voxel(17, 23, 16), material::AIR);
    }

    #[test]
    fn test_water_gentle_stair_slope() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Gentle descending staircase along +X: x<=14 at y=22, x=15..=17 at y=21, x>=18 at y=20.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..=25 {
                let top_y = if x <= 14 {
                    22
                } else if x <= 17 {
                    21
                } else {
                    20
                };
                for y in 18..=top_y {
                    chunk.set(x + 1, y + 1, z + 1, material::STONE);
                }
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);
        let mut dirty = HashSet::new();
        world.set_voxel_and_padding(13, 23, 15, material::WATER, true, &mut dirty);
        world.water_levels.insert((13, 23, 15), 0);
        world.push_water_frontier((13, 23, 15), false);
        let center = Vec3::new(13.5 * MICRO_VOXEL_M, 23.5 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        for _ in 0..16 {
            world.step_water_flow(center, 180, 4);
        }
        assert_eq!(world.get_voxel(15, 22, 15), material::WATER);
        assert_eq!(world.get_voxel(18, 21, 15), material::WATER);
        assert_eq!(world.get_voxel(11, 23, 15), material::AIR);
    }

    #[test]
    fn test_water_stops_at_max_level_on_flat_ground() {
        let mut world = make_flat_world(20);
        let center = Vec3::new(15.5 * MICRO_VOXEL_M, 21.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);

        for _ in 0..80 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        assert_eq!(world.active_water_frontier(), 0);
        // Every water voxel must be within approximate Euclidean reach of center.
        let max_reach = (WATER_BUCKET_MAX_LEVEL / COST_CARDINAL) as i32 + WATER_BUCKET_MIN_RADIUS_VOX;
        let max_reach_sq = max_reach * max_reach;
        let total = count_water_voxels(&world, 0, 31, 21, 21, 0, 31);
        assert!(total > 5, "water should have spread outward from the source");
        for vz in 0..32 {
            for vx in 0..32 {
                if world.get_voxel(vx, 21, vz) == material::WATER {
                    let dx = vx - 15;
                    let dz = vz - 15;
                    let dist_sq = dx * dx + dz * dz;
                    assert!(
                        dist_sq <= max_reach_sq,
                        "water at ({vx}, {vz}) exceeded max Euclidean reach {max_reach} (dist_sq={dist_sq})"
                    );
                }
            }
        }
    }

    #[test]
    fn test_water_fills_enclosed_pit_layers() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Pit floor at vy = 18, walls from vy = 19..=21 surrounding interior x=14..=17, z=14..=17.
        for z in 13..=18 {
            for x in 13..=18 {
                chunk.set(x + 1, 18 + 1, z + 1, material::STONE);
                let is_wall = x == 13 || x == 18 || z == 13 || z == 18;
                if is_wall {
                    for vy in 19..=21 {
                        chunk.set(x + 1, vy + 1, z + 1, material::STONE);
                    }
                }
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        let center = Vec3::new(15.5 * MICRO_VOXEL_M, 21.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);

        for _ in 0..80 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Bottom layer of the enclosed pit must be filled.
        let bottom_filled = count_water_voxels(&world, 14, 17, 19, 19, 14, 17);
        assert_eq!(bottom_filled, 16, "enclosed pit bottom layer should fill completely");
        // Second layer of the enclosed pit should also have spread water over the enclosed pool.
        let layer2_filled = count_water_voxels(&world, 14, 17, 20, 20, 14, 17);
        assert!(layer2_filled > 5, "water should spread across enclosed pit layer 2 (got {layer2_filled})");
        // Water must not leak outside the stone walls.
        let leaked = count_water_voxels(&world, 10, 12, 19, 21, 10, 21)
            + count_water_voxels(&world, 19, 21, 19, 21, 10, 21);
        assert_eq!(leaked, 0, "water must not leak outside pit walls");
    }

    #[test]
    fn test_water_continues_flowing_down_long_stepped_cliff() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Upper ledge at vy = 24 for x = 0..=14 with solid cliff wall at x = 14 (vy = 19..=24);
        // lower floor at vy = 19 (4-voxel vertical drop) for x = 15..=31.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..=14 {
                chunk.set(x + 1, 24 + 1, z + 1, material::STONE);
            }
            for vy in 19..=24 {
                chunk.set(14 + 1, vy + 1, z + 1, material::STONE);
            }
            for x in 15..GREEDY_CHUNK_SIZE {
                chunk.set(x + 1, 19 + 1, z + 1, material::STONE);
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        // Place a water cell near the ledge with high level (20, close to WATER_BUCKET_MAX_LEVEL = 24)
        // so that without the real-drop reset it would barely move on the lower floor.
        let mut dirty = HashSet::new();
        world.set_voxel_and_padding(14, 25, 15, material::WATER, true, &mut dirty);
        world.water_levels.insert((14, 25, 15), pack_water(20, false, false));
        world.push_water_frontier((14, 25, 15), false);

        let center = Vec3::new(15.5 * MICRO_VOXEL_M, 22.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        for _ in 0..80 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Water should have fallen down to the lower floor (vy = 20) and regained reach past x = 15.
        let lower_water = count_water_voxels(&world, 15, 25, 20, 20, 12, 18);
        assert!(
            lower_water > 4,
            "water should regain reach after a 4-voxel drop and flow on lower floor (got {lower_water})"
        );
    }

    #[test]
    fn test_sea_level_coastal_carve_uses_sea_flow_max_level() {
        let sea_vy = (LANDSCAPE_WATER_Y_M / MICRO_VOXEL_M).ceil() as i32;
        let cy = sea_vy.div_euclid(GREEDY_CHUNK_SIZE as i32);
        let ly = sea_vy.rem_euclid(GREEDY_CHUNK_SIZE as i32) as usize;

        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Solid stone floor under the channel at vy = sea_vy - 1.
        let floor_cy = (sea_vy - 1).div_euclid(GREEDY_CHUNK_SIZE as i32);
        let floor_ly = (sea_vy - 1).rem_euclid(GREEDY_CHUNK_SIZE as i32) as usize;
        let mut floor_chunk = PaddedChunk::new_empty();
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                if floor_cy == cy {
                    chunk.set(x + 1, floor_ly + 1, z + 1, material::STONE);
                } else {
                    floor_chunk.set(x + 1, floor_ly + 1, z + 1, material::STONE);
                }
            }
        }
        // Natural sea water at x = 0..=2 along z = 14..=16.
        for z in 14..=16 {
            for x in 0..=2 {
                chunk.set(x + 1, ly + 1, z + 1, material::WATER);
            }
        }
        // Stone walls flanking a 20-voxel long carved channel (x = 3..=24, z = 15).
        for x in 3..=24 {
            chunk.set(x + 1, ly + 1, 14 + 1, material::STONE);
            chunk.set(x + 1, ly + 1, 16 + 1, material::STONE);
        }
        chunks.insert((0, cy, 0), chunk);
        if floor_cy != cy {
            chunks.insert((0, floor_cy, 0), floor_chunk);
        }
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        let seed_pos = Vec3::new(
            2.5 * MICRO_VOXEL_M,
            (sea_vy as f32 + 0.5) * MICRO_VOXEL_M,
            15.5 * MICRO_VOXEL_M,
        );
        world.seed_water_flow_near(seed_pos, 1.0);

        for _ in 0..100 {
            let tick = world.step_water_flow(seed_pos, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Bucket max reach is 12 voxels (WATER_BUCKET_MAX_LEVEL / 2).
        // Natural sea water using SEA_FLOW_MAX_LEVEL must flow well past x = 2 + 12 = 14.
        assert_eq!(
            world.get_voxel(18, sea_vy, 15),
            material::WATER,
            "sea water should flow past bucket max reach (12 voxels) using SEA_FLOW_MAX_LEVEL"
        );
    }

    #[test]
    fn test_water_waterfall_onto_open_ground_does_not_build_pyramid() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Flat open ground at vy = 18 with an open drop-off edge at x = 28..31 (so the layer is NOT an enclosed box);
        // tall solid pillar at x=10, z=15 up to vy=24.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..28 {
                chunk.set(x + 1, 18 + 1, z + 1, material::STONE);
            }
        }
        for vy in 19..=24 {
            chunk.set(10 + 1, vy + 1, 15 + 1, material::STONE);
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        // Place a single source at (11, 24, 15) beside the pillar so it falls 5 voxels onto open ground.
        let mut dirty = HashSet::new();
        world.set_voxel_and_padding(11, 24, 15, material::WATER, true, &mut dirty);
        world.water_levels.insert((11, 24, 15), pack_water(0, false, false));
        world.push_water_frontier((11, 24, 15), false);

        let center = Vec3::new(11.5 * MICRO_VOXEL_M, 20.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        for _ in 0..200 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Ground layer (vy = 19) must have spread out.
        let ground_water = count_water_voxels(&world, 5, 25, 19, 19, 5, 25);
        assert!(ground_water > 10, "water should spread on open ground (got {ground_water})");
        // Mid-air layer vy = 21 must ONLY contain the 1-voxel vertical waterfall column, NOT a 45° pyramid!
        let mid_air_water = count_water_voxels(&world, 5, 25, 21, 21, 5, 25);
        assert_eq!(
            mid_air_water, 1,
            "waterfall onto open ground must not build a 45° pyramid (vy=21 count={mid_air_water})"
        );
    }

    #[test]
    fn test_water_drains_when_source_is_removed() {
        let mut world = make_flat_world(20);
        let center = Vec3::new(15.5 * MICRO_VOXEL_M, 21.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);
        for _ in 0..8 {
            world.step_water_flow(center, 400, 8);
        }
        let before = count_water_voxels(&world, 5, 25, 21, 21, 5, 25);
        assert!(before > 10, "water should have spread before source removal (got {before})");

        // Cover all placed source voxels (radius 1 around (15, 21, 15)) with stone.
        let mut dirty = HashSet::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx * dx + dz * dz <= 1 {
                    world.set_voxel_and_padding(15 + dx, 21, 15 + dz, material::STONE, true, &mut dirty);
                    world.notify_water_overwritten(15 + dx, 21, 15 + dz);
                }
            }
        }
        for _ in 0..200 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }
        let after = count_water_voxels(&world, 5, 25, 21, 21, 5, 25);
        assert_eq!(
            after, 0,
            "flowing water should drain completely after its source is covered (left={after})"
        );
    }

    #[test]
    fn test_water_fills_stepped_spherical_bowl_multiple_layers() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Solid ground up to vy = 26, then carve a spherical bowl centered at (16, 26, 16) with radius 7.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                for y in 16..=26 {
                    let dx = x as f32 - 16.0;
                    let dy = y as f32 - 26.0;
                    let dz = z as f32 - 16.0;
                    if dx * dx + dy * dy + dz * dz > 7.0 * 7.0 {
                        chunk.set(x + 1, y + 1, z + 1, material::STONE);
                    }
                }
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);

        // Pour a bucket on the rim of the carved bowl at (9, 27, 16).
        let rim = Vec3::new(9.5 * MICRO_VOXEL_M, 27.0 * MICRO_VOXEL_M, 16.5 * MICRO_VOXEL_M);
        world.place_water_bucket(rim);

        for _ in 0..160 {
            let tick = world.step_water_flow(rim, 600, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Bottom (vy=20), mid (vy=22), and upper (vy=24) bowl layers must all be filled!
        let l20 = count_water_voxels(&world, 10, 22, 20, 20, 10, 22);
        let l22 = count_water_voxels(&world, 10, 22, 22, 22, 10, 22);
        let l24 = count_water_voxels(&world, 10, 22, 24, 24, 10, 22);
        assert!(l20 >= 10, "bowl bottom layer vy=20 should fill (got {l20})");
        assert!(l22 >= 40, "bowl mid layer vy=22 should fill (got {l22})");
        assert!(l24 >= 80, "bowl upper layer vy=24 should fill (got {l24})");
    }

    #[test]
    fn test_water_pool_spills_into_newly_carved_adjacent_hole() {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Solid ground up to vy = 24. Carve a 5x5 pool (x=10..=14, z=13..=17, y=20..=24)
        // filled with water, and an adjacent empty deep hole (x=15..=17, z=14..=16, y=18..=24).
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                for y in 17..=24 {
                    let in_pool = (10..=14).contains(&x) && (13..=17).contains(&z) && y >= 20;
                    let in_hole = (15..=17).contains(&x) && (14..=16).contains(&z) && y >= 18;
                    if !in_pool && !in_hole {
                        chunk.set(x + 1, y + 1, z + 1, material::STONE);
                    }
                }
            }
        }
        chunks.insert((0, 0, 0), chunk);
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);
        let mut dirty = HashSet::new();
        for y in 20..=24 {
            for z in 13..=17 {
                for x in 10..=14 {
                    world.set_voxel_and_padding(x, y, z, material::WATER, true, &mut dirty);
                    world
                        .water_levels
                        .insert((x, y, z), pack_water_ex(0, false, false, false));
                }
            }
        }
        let hole_center = Vec3::new(15.5 * MICRO_VOXEL_M, 23.0 * MICRO_VOXEL_M, 15.5 * MICRO_VOXEL_M);
        world.seed_water_flow_near(hole_center, 1.0);
        for _ in 0..80 {
            let tick = world.step_water_flow(hole_center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }
        let hole_water = count_water_voxels(&world, 15, 17, 18, 22, 14, 16);
        assert!(
            hole_water >= 20,
            "pool surface must spill into newly carved adjacent hole instead of freezing (got {hole_water})"
        );
    }

    #[test]
    fn test_enclosed_cache_does_not_collide_between_pockets_on_same_y() {
        let mut chunks = HashMap::new();
        // Build 3x3 horizontal chunks around (0, 0, 0) with open air above vy=18 so the
        // chunk boundary at x=31 / z=31 doesn't hit procedural underground STONE at vy=19 (~1.2 m).
        for cz in -1..=1 {
            for cx in -1..=1 {
                let mut ch = PaddedChunk::new_empty();
                for z in 0..GREEDY_CHUNK_SIZE {
                    for x in 0..GREEDY_CHUNK_SIZE {
                        ch.set(x + 1, 18 + 1, z + 1, material::STONE);
                    }
                }
                if cx == 0 && cz == 0 {
                    // Pocket A: enclosed 2x2 pit at x=4..=5, z=4..=5, walls at vy=19..=20.
                    for z in 3..=6 {
                        for x in 3..=6 {
                            let is_wall = x == 3 || x == 6 || z == 3 || z == 6;
                            if is_wall {
                                for vy in 19..=20 {
                                    ch.set(x + 1, vy + 1, z + 1, material::STONE);
                                }
                            }
                        }
                    }
                    // Pocket B: open waterfall pillar at x=22, z=15 up to vy=21 (open ground at vy=19).
                    for vy in 19..=21 {
                        ch.set(22 + 1, vy + 1, 15 + 1, material::STONE);
                    }
                }
                chunks.insert((cx, 0, cz), ch);
            }
        }
        let mut world = EditableMicroWorld::new_from_chunks(1, chunks);
        let mut dirty = HashSet::new();

        // Fill Pocket A's bottom (vy=19) completely and place a source above it at (4, 20, 4).
        for z in 4..=5 {
            for x in 4..=5 {
                world.set_voxel_and_padding(x, 19, z, material::WATER, true, &mut dirty);
                world.water_levels.insert((x, 19, z), pack_water_ex(0, false, false, false));
            }
        }
        world.set_voxel_and_padding(4, 20, 4, material::WATER, true, &mut dirty);
        world.water_levels.insert((4, 20, 4), pack_water_ex(0, false, false, false));

        // Open waterfall at (23, 21, 15) sharing the same vy=19/20 layers in the same tick.
        world.set_voxel_and_padding(23, 21, 15, material::WATER, true, &mut dirty);
        world.water_levels.insert((23, 21, 15), pack_water_ex(0, false, false, false));
        world.push_water_frontier((23, 21, 15), false);
        world.push_water_frontier((4, 19, 4), false);

        let center = Vec3::new(14.0 * MICRO_VOXEL_M, 20.0 * MICRO_VOXEL_M, 10.0 * MICRO_VOXEL_M);
        for _ in 0..80 {
            let tick = world.step_water_flow(center, 400, 8);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Pocket A's upper layer (vy=20) must fill completely despite Pocket B being open on vy=19.
        let pit_upper = count_water_voxels(&world, 4, 5, 20, 20, 4, 5);
        assert_eq!(pit_upper, 4, "enclosed pit upper layer must fill (got {pit_upper})");
        // Pocket B's mid-air layer (vy=20) must stay a 1-voxel waterfall column (no 45-deg pyramid).
        let open_mid = count_water_voxels(&world, 20, 26, 20, 20, 12, 18);
        assert_eq!(open_mid, 1, "open waterfall must not build pyramid (got {open_mid})");
    }
}
