//! Event-driven, mass-conserving cellular automaton voxel water physics.
//!
//! Core rule: water MOVES (`old = AIR, new = WATER`), it never clones itself
//! from thin air. Only activates when water is poured or terrain is carved near
//! water; zero idle CPU cost when `water_frontier` is empty. Uses a capped
//! per-tick move and dirty-chunk remesh budget so flowing water never causes
//! frame spikes.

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

/// Su kovası ilk döküldüğünde oluşturulan başlangıç su hacmi yarıçapı (5x4x5 yuvarlatılmış, ~84 voksel).
pub const WATER_BUCKET_MIN_RADIUS_VOX: i32 = 2;

const CARDINAL_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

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
    /// Clears all pending water flow frontier cells.
    pub fn clear_water_flow(&mut self) {
        self.water_frontier.clear();
        self.water_frontier_set.clear();
    }

    /// Returns the number of active water frontier cells awaiting simulation.
    #[inline]
    pub fn active_water_frontier(&self) -> usize {
        self.water_frontier.len()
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

    /// When a water voxel moves out of `(vx, vy, vz)` leaving AIR, wake the
    /// water directly above it (to fall into the gap) and its 4 horizontal
    /// water neighbors.
    #[inline]
    fn wake_neighbors(&mut self, vx: i32, vy: i32, vz: i32) {
        if self.get_voxel(vx, vy + 1, vz) == material::WATER {
            self.push_water_frontier((vx, vy + 1, vz), true);
        }
        for (dx, dz) in CARDINAL_DIRS {
            let nx = vx + dx;
            let nz = vz + dz;
            if self.get_voxel(nx, vy, nz) == material::WATER {
                self.push_water_frontier((nx, vy, nz), false);
            }
        }
    }

    /// Seeds the water flow frontier around `center_m` within `radius_m`
    /// (clamped to `[0.5, 6.0]` meters and at most `28` voxels per axis).
    ///
    /// Does not wake deep open-ocean floor water (`vy < sea_vy - 4`) unless
    /// it is right next to newly carved AIR inside the immediate carve box.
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
                            self.push_water_frontier((vx, vy, vz), false);
                        }
                    }
                }
            }
        }
    }

    /// Pours a compact mass-conserving water volume (`r = 2`, 4 layers high,
    /// ~84 real water voxels) centered at `center_m` and seeds its frontier.
    pub fn place_water_bucket(&mut self, center_m: Vec3) -> WaterFlowTick {
        let cx = (center_m.x / MICRO_VOXEL_M).floor() as i32;
        let cy = (center_m.y / MICRO_VOXEL_M).floor() as i32;
        let cz = (center_m.z / MICRO_VOXEL_M).floor() as i32;
        let r = WATER_BUCKET_MIN_RADIUS_VOX;
        let r2_limit = r * r + 1;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut placed_coords: Vec<(i32, i32, i32)> = Vec::new();

        for dy in 0..=3 {
            let vy = cy + dy;
            if vy <= MIN_FLOW_VY {
                continue;
            }
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz > r2_limit {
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
                        placed_coords.push((vx, vy, vz));
                    }
                }
            }
        }

        for coord in placed_coords {
            self.push_water_frontier(coord, true);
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

    /// Moves a water voxel from `old` to `new` (strict mass conservation).
    #[inline]
    fn move_water_voxel(
        &mut self,
        old: (i32, i32, i32),
        new: (i32, i32, i32),
        dirty_keys: &mut HashSet<(i32, i32, i32)>,
        push_new_front: bool,
    ) {
        self.set_voxel_and_padding(old.0, old.1, old.2, material::AIR, false, dirty_keys);
        self.set_voxel_and_padding(new.0, new.1, new.2, material::WATER, true, dirty_keys);
        self.wake_neighbors(old.0, old.1, old.2);
        self.push_water_frontier(new, push_new_front);
    }

    /// Advances mass-conserving water flow by up to `max_moves` moves and
    /// `max_dirty_chunks` remeshed chunks around `player_pos`.
    pub fn step_water_flow(
        &mut self,
        player_pos: Vec3,
        max_moves: usize,
        max_dirty_chunks: usize,
    ) -> WaterFlowTick {
        if self.water_frontier.is_empty() {
            return WaterFlowTick::empty();
        }

        self.water_tick_counter = self.water_tick_counter.wrapping_add(1);
        let tick = self.water_tick_counter;

        let cs = GREEDY_CHUNK_SIZE as i32;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut splash_points: Vec<Vec3> = Vec::new();
        let mut moves = 0usize;

        while moves < max_moves {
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
                continue;
            }

            let old_ck = (vx.div_euclid(cs), vy.div_euclid(cs), vz.div_euclid(cs));
            let chunk_budget_ok = |nx: i32, ny: i32, nz: i32, dk: &HashSet<(i32, i32, i32)>| {
                let new_ck = (nx.div_euclid(cs), ny.div_euclid(cs), nz.div_euclid(cs));
                let extra = usize::from(!dk.contains(&old_ck))
                    + usize::from(new_ck != old_ck && !dk.contains(&new_ck));
                dk.len() + extra <= max_dirty_chunks
            };

            // Deterministic per-voxel-per-tick rotation prevents directional bias.
            let rot = ((vx.wrapping_mul(3) ^ vz.wrapping_mul(7) ^ vy) as u32)
                .wrapping_add(tick) as usize
                & 3;

            // Rule 1 — Straight Down (Gravity).
            if self.get_voxel(vx, vy - 1, vz) == material::AIR {
                if !chunk_budget_ok(vx, vy - 1, vz, &dirty_keys) {
                    self.push_water_frontier((vx, vy, vz), false);
                    break;
                }
                self.move_water_voxel((vx, vy, vz), (vx, vy - 1, vz), &mut dirty_keys, true);
                moves += 1;
                if splash_points.len() < 6 && moves % 19 == 0 {
                    splash_points.push(wp);
                }
                continue;
            }

            // Rule 2 — Diagonal Down / Slope Slide.
            let mut moved = false;
            for i in 0..4 {
                let (dx, dz) = CARDINAL_DIRS[(rot + i) & 3];
                let nx = vx + dx;
                let nz = vz + dz;
                if self.get_voxel(nx, vy, nz) == material::AIR
                    && self.get_voxel(nx, vy - 1, nz) == material::AIR
                {
                    if !chunk_budget_ok(nx, vy - 1, nz, &dirty_keys) {
                        self.push_water_frontier((vx, vy, vz), false);
                        moved = true;
                        moves = max_moves; // trigger outer exit
                        break;
                    }
                    self.move_water_voxel((vx, vy, vz), (nx, vy - 1, nz), &mut dirty_keys, true);
                    moves += 1;
                    moved = true;
                    break;
                }
            }
            if moved {
                continue;
            }

            // Rule 3 — Leveling / Pressure Spread (flatten piles into flat pools).
            let has_water_above = self.get_voxel(vx, vy + 1, vz) == material::WATER;
            let mut best_dir: Option<(i32, i32)> = None;
            let mut best_dist = 4i32;

            for i in 0..4 {
                let (dx, dz) = CARDINAL_DIRS[(rot + i) & 3];
                let nx = vx + dx;
                let nz = vz + dz;
                if self.get_voxel(nx, vy, nz) != material::AIR {
                    continue;
                }
                // Check up to 3 voxels horizontally for a drop-off.
                let mut found_drop = None;
                for step in 1..=3 {
                    let sx = vx + dx * step;
                    let sz = vz + dz * step;
                    if self.get_voxel(sx, vy, sz) != material::AIR {
                        break;
                    }
                    if self.get_voxel(sx, vy - 1, sz) == material::AIR {
                        found_drop = Some(step);
                        break;
                    }
                }
                if let Some(d) = found_drop {
                    if d < best_dist {
                        best_dist = d;
                        best_dir = Some((dx, dz));
                    }
                } else if has_water_above && best_dir.is_none() {
                    best_dir = Some((dx, dz));
                }
            }

            if let Some((dx, dz)) = best_dir {
                let nx = vx + dx;
                let nz = vz + dz;
                if !chunk_budget_ok(nx, vy, nz, &dirty_keys) {
                    self.push_water_frontier((vx, vy, vz), false);
                    break;
                }
                self.move_water_voxel((vx, vy, vz), (nx, vy, nz), &mut dirty_keys, false);
                moves += 1;
                if splash_points.len() < 6 && moves % 37 == 0 {
                    splash_points.push(Vec3::new(
                        (nx as f32 + 0.5) * MICRO_VOXEL_M,
                        (vy as f32 + 0.5) * MICRO_VOXEL_M,
                        (nz as f32 + 0.5) * MICRO_VOXEL_M,
                    ));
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

    fn count_water_voxels(world: &EditableMicroWorld, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32) -> usize {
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

    fn make_basin_world() -> EditableMicroWorld {
        let mut chunks = HashMap::new();
        let mut chunk = PaddedChunk::new_empty();
        // Solid stone floor at vy = 20.
        for z in 0..GREEDY_CHUNK_SIZE {
            for x in 0..GREEDY_CHUNK_SIZE {
                chunk.set(x + 1, 20 + 1, z + 1, material::STONE);
            }
        }
        // Closed stone basin walls around x=10..=17, z=10..=17, vy=21..=28.
        for vy in 21..=28 {
            for z in 10..=17 {
                for x in 10..=17 {
                    let is_wall = x == 10 || x == 17 || z == 10 || z == 17;
                    if is_wall {
                        chunk.set(x + 1, vy + 1, z + 1, material::STONE);
                    }
                }
            }
        }
        chunks.insert((0, 0, 0), chunk);
        EditableMicroWorld::new_from_chunks(1, chunks)
    }

    #[test]
    fn test_water_mass_is_conserved_when_falling_and_pooling() {
        let mut world = make_basin_world();
        let center = Vec3::new(13.5 * MICRO_VOXEL_M, 24.0 * MICRO_VOXEL_M, 13.5 * MICRO_VOXEL_M);
        let pour = world.place_water_bucket(center);
        assert!(pour.active_frontier > 0);

        let initial_water = count_water_voxels(&world, 0, 31, 18, 31, 0, 31);
        assert!(initial_water > 0);

        for _ in 0..40 {
            let tick = world.step_water_flow(center, 480, 4);
            if tick.active_frontier == 0 {
                break;
            }
        }

        let final_water = count_water_voxels(&world, 0, 31, 18, 31, 0, 31);
        assert_eq!(initial_water, final_water, "total water voxel count must be conserved");
        // Water must have settled onto the bottom of the basin (vy = 21).
        let bottom_water = count_water_voxels(&world, 11, 16, 21, 21, 11, 16);
        assert!(bottom_water > 0, "water should pool at the bottom of the basin");
    }

    #[test]
    fn test_water_drains_when_wall_is_dug() {
        let mut world = make_basin_world();
        let center = Vec3::new(13.5 * MICRO_VOXEL_M, 22.0 * MICRO_VOXEL_M, 13.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);
        let initial_water = count_water_voxels(&world, 0, 31, 18, 31, 0, 31);

        for _ in 0..40 {
            let tick = world.step_water_flow(center, 480, 4);
            if tick.active_frontier == 0 {
                break;
            }
        }

        // Dig a hole in the +X wall at x=17, vy=21..=22, z=13..=14.
        let mut dirty = HashSet::new();
        for vy in 21..=22 {
            for z in 13..=14 {
                world.set_voxel_and_padding(17, vy, z, material::AIR, false, &mut dirty);
            }
        }
        let hole_center = Vec3::new(17.5 * MICRO_VOXEL_M, 21.5 * MICRO_VOXEL_M, 13.5 * MICRO_VOXEL_M);
        world.seed_water_flow_near(hole_center, 1.0);

        for _ in 0..60 {
            let tick = world.step_water_flow(center, 480, 4);
            if tick.active_frontier == 0 {
                break;
            }
        }

        let final_water = count_water_voxels(&world, 0, 31, 18, 31, 0, 31);
        assert_eq!(initial_water, final_water, "total water mass must stay conserved while draining");
        let outside_water = count_water_voxels(&world, 18, 31, 21, 28, 0, 31);
        assert!(outside_water > 0, "water should drain through the carved wall opening");
    }

    #[test]
    fn test_water_does_not_flow_upward() {
        let mut world = make_basin_world();
        let center = Vec3::new(13.5 * MICRO_VOXEL_M, 21.0 * MICRO_VOXEL_M, 13.5 * MICRO_VOXEL_M);
        world.place_water_bucket(center);
        let max_start_vy = 24;

        for _ in 0..40 {
            let tick = world.step_water_flow(center, 480, 4);
            if tick.active_frontier == 0 {
                break;
            }
        }

        let above_water = count_water_voxels(&world, 0, 31, max_start_vy + 1, 31, 0, 31);
        assert_eq!(above_water, 0, "water must never flow above its starting height");
    }
}
