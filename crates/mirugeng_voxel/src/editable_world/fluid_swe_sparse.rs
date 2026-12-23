//! 16×16 hücrelik (`1×1 m @ 6.25 cm`) seyrek (sparse) tile tabanlı 2.5B sığ su (SWE) çözücüsü.
//!
//! Sabit `96×96` kutu sınırlarını kaldırır:
//! - Su yalnızca gerçekten ıslak olduğu `16×16` tile'larda bellek ve CPU harcar.
//! - Tile kenarına ulaşan su, `max_tiles` sınırı içinde komşu tile'ı lazy olarak oluşturur.
//! - Sonlu kaynak (`remaining_volume_m3`) veya `max_tiles` / `max_total_volume_m3` tavanına
//!   ulaşıldığında dökülme durur; mevcut su yamaç boyunca doğal akmaya devam eder.
//! - Kuruyup hareketsiz kalan tile'lar otomatik silinir.

use std::collections::HashMap;

use glam::{Vec2, Vec3};

use crate::chunk_streamer::ChunkKey;
use crate::greedy_mesher::{GreedyChunkMesh, VoxelVertex, GREEDY_CHUNK_SIZE, MICRO_VOXEL_M};
use crate::material;

use super::fluid_swe::{FoamCube, SweCell, SweConfig, SweStepStats, WaterfallParticle};
use super::EditableMicroWorld;

pub const SWE_TILE_DIM: usize = 16;
const SWE_TILE_AREA: usize = SWE_TILE_DIM * SWE_TILE_DIM;
const DIR_W: usize = 0;
const DIR_E: usize = 1;
const DIR_N: usize = 2;
const DIR_S: usize = 3;
const DIRS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
const WET_EPS: f32 = 1e-5;
const MAX_FRAME_DT: f32 = 0.05;
const SLEEP_CALM_TICKS: u32 = 16;

pub type TileCoord = (i32, i32);

/// Sonlu su kaynağı: `remaining_volume_m3` bitince veya `max_tiles` / `max_total_volume_m3`
/// tavanına ulaşılınca dökülmeyi bırakır; mevcut su akmaya devam eder.
#[derive(Clone, Copy, Debug)]
pub struct SparseSweSource {
    pub gx: i32,
    pub gz: i32,
    pub target_surface_y: f32,
    pub max_rate_m3_s: f32,
    pub remaining_volume_m3: f32,
    pub active: bool,
}

#[derive(Clone)]
pub struct SweTile {
    pub cells: [SweCell; SWE_TILE_AREA],
    pub terrain_synced: [bool; SWE_TILE_AREA],
    depth_delta: [f32; SWE_TILE_AREA],
    lip_active: [bool; SWE_TILE_AREA],
    pub last_mesh_top_vy: [i32; SWE_TILE_AREA],
    pub wet_count: u16,
}

impl SweTile {
    fn new(default_terrain_h: f32) -> Self {
        let mut cell = SweCell::default();
        cell.terrain_h = default_terrain_h;
        Self {
            cells: [cell; SWE_TILE_AREA],
            terrain_synced: [false; SWE_TILE_AREA],
            depth_delta: [0.0; SWE_TILE_AREA],
            lip_active: [false; SWE_TILE_AREA],
            last_mesh_top_vy: [i32::MIN; SWE_TILE_AREA],
            wet_count: 0,
        }
    }
}

#[inline]
pub fn global_to_tile(gx: i32, gz: i32) -> (TileCoord, usize, usize) {
    let d = SWE_TILE_DIM as i32;
    let tx = gx.div_euclid(d);
    let tz = gz.div_euclid(d);
    let lx = gx.rem_euclid(d) as usize;
    let lz = gz.rem_euclid(d) as usize;
    ((tx, tz), lx, lz)
}

#[inline]
fn local_idx(lx: usize, lz: usize) -> usize {
    lz * SWE_TILE_DIM + lx
}

pub struct SparseSweGrid {
    cell_size_m: f32,
    config: SweConfig,
    pub max_tiles: usize,
    pub max_total_volume_m3: f32,
    tiles: HashMap<TileCoord, Box<SweTile>>,
    sources: Vec<SparseSweSource>,
    particles: Vec<WaterfallParticle>,
    next_particle_id: u32,
    calm_ticks: u32,
    sleeping: bool,
    pub open_edges_at_cap: bool,
    debug_origin: Vec3,
    mesh_buckets_buf: HashMap<(i32, i32, i32), GreedyChunkMesh>,
    mesh_has_emitted_once: bool,
    last_waterfall_sig: u64,
}

impl SparseSweGrid {
    pub fn new(cell_size_m: f32, config: SweConfig, max_tiles: usize) -> Self {
        Self {
            cell_size_m: cell_size_m.max(MICRO_VOXEL_M * 0.5),
            config,
            max_tiles: max_tiles.max(1),
            max_total_volume_m3: 16.0,
            tiles: HashMap::new(),
            sources: Vec::new(),
            particles: Vec::new(),
            next_particle_id: 1,
            calm_ticks: 0,
            sleeping: false,
            open_edges_at_cap: false,
            debug_origin: Vec3::ZERO,
            mesh_buckets_buf: HashMap::new(),
            mesh_has_emitted_once: false,
            last_waterfall_sig: 0,
        }
    }

    #[inline]
    pub fn origin_m(&self) -> Vec3 {
        self.debug_origin
    }

    #[inline]
    pub fn set_debug_origin(&mut self, origin: Vec3) {
        self.debug_origin = origin;
    }

    #[inline]
    pub fn grid_size_m(&self) -> f32 {
        96.0 * self.cell_size_m
    }

    #[inline]
    pub fn width(&self) -> usize {
        96
    }

    /// `F9` ısı haritası için `debug_origin` merkezli `96×96` hız penceresi üretir.
    pub fn sample_debug_speed_96x96(&self) -> [[u32; 4]; 576] {
        let mut out = [[0u32; 4]; 576];
        let l = self.cell_size_m;
        let ox = (self.debug_origin.x / l).floor() as i32;
        let oz = (self.debug_origin.z / l).floor() as i32;
        for dz in 0..96usize {
            let gz = oz + dz as i32;
            for dx in 0..96usize {
                let gx = ox + dx as i32;
                let q = self
                    .get_cell(gx, gz)
                    .filter(|c| c.water_depth >= self.config.min_visible_depth_m)
                    .map(|c| ((c.vel.length() / 2.2).clamp(0.0, 1.0) * 255.0).round() as u32)
                    .unwrap_or(0);
                let idx = dz * 96 + dx;
                out[idx / 16][(idx % 16) / 4] |= q << ((idx % 4) * 8);
            }
        }
        out
    }

    /// Kazı/inşa sonrası etkilenen dünya hücre aralığındaki mevcut tile'ları yeniden tarar
    /// ve uyuyan suyu koşulsuz uyandırır.
    pub fn sync_terrain_aabb_world(
        &mut self,
        world: &EditableMicroWorld,
        min_gx: i32,
        max_gx: i32,
        min_gz: i32,
        max_gz: i32,
        y_min_vox: i32,
        y_max_vox: i32,
    ) {
        let (t0x, _, _) = global_to_tile(min_gx, min_gz);
        let (t1x, _, _) = global_to_tile(max_gx, max_gz);
        let mut affected_tiles = Vec::new();
        for tz in t0x.1..=t1x.1 {
            for tx in t0x.0..=t1x.0 {
                if let Some(tile) = self.tiles.get_mut(&(tx, tz)) {
                    let d = SWE_TILE_DIM as i32;
                    for lz in 0..SWE_TILE_DIM {
                        let gz = tz * d + lz as i32;
                        if gz < min_gz || gz > max_gz {
                            continue;
                        }
                        for lx in 0..SWE_TILE_DIM {
                            let gx = tx * d + lx as i32;
                            if gx < min_gx || gx > max_gx {
                                continue;
                            }
                            let li = local_idx(lx, lz);
                            tile.terrain_synced[li] = false;
                            tile.cells[li].flux = [0.0; 4];
                        }
                    }
                    affected_tiles.push((tx, tz));
                }
            }
        }
        for tc in affected_tiles {
            self.sync_tile_terrain(world, tc, y_min_vox, y_max_vox);
        }
        self.wake();
    }

    /// Aktif tile'lardaki yüzey köpük küplerini üretir (kuru hücrelerde 0 köpük).
    pub fn fill_foam_cubes(&self, foam_threshold: f32, out: &mut Vec<FoamCube>) {
        out.clear();
        let l = self.cell_size_m;
        let min_d = self.config.min_visible_depth_m;
        let d = SWE_TILE_DIM as i32;
        for (&(tx, tz), tile) in &self.tiles {
            if tile.wet_count == 0 {
                continue;
            }
            for lz in 0..SWE_TILE_DIM {
                for lx in 0..SWE_TILE_DIM {
                    let li = local_idx(lx, lz);
                    let cell = tile.cells[li];
                    if cell.water_depth < min_d || cell.foam < foam_threshold {
                        continue;
                    }
                    let gx = tx * d + lx as i32;
                    let gz = tz * d + lz as i32;
                    let base_vy = (cell.terrain_h / l + 1e-4).floor() as i32;
                    let prev_top = tile.last_mesh_top_vy[li];
                    let top_y = if prev_top >= base_vy + 1 {
                        prev_top as f32 * l
                    } else {
                        ((cell.terrain_h + cell.water_depth) / l)
                            .round()
                            .max((base_vy + 1) as f32)
                            * l
                    };
                    let (cx, cz) = self.cell_center_xz(gx, gz);
                    let base_sz = l * (0.24 + 0.32 * cell.foam);
                    let h = (gx as u32)
                        .wrapping_mul(374_761_393)
                        .wrapping_add((gz as u32).wrapping_mul(668_265_263))
                        .wrapping_mul(2_246_822_519);
                    let hs = ((h >> 16) & 0xFF) as f32 / 255.0;
                    let size = base_sz * (0.82 + 0.36 * hs);
                    out.push(FoamCube {
                        id: (gx as u32).wrapping_mul(73856093) ^ (gz as u32).wrapping_mul(19349663),
                        pos: Vec3::new(cx, top_y + size * 0.15 + 0.0025, cz),
                        size_m: size,
                        intensity: cell.foam,
                        is_airborne: false,
                    });
                }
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

    /// Tüm aktif tile'lardan görünür yüzleri elenmiş `6.25 cm` tam blok su chunk mesh'leri üretir.
    /// Değişiklik yoksa `false` döner (GPU upload yapılmaz).
    pub fn build_culled_water_mesh_chunks(
        &mut self,
        out_chunks: &mut Vec<(ChunkKey, [f32; 3], GreedyChunkMesh)>,
    ) -> bool {
        let l = self.cell_size_m;
        let cs = GREEDY_CHUNK_SIZE as i32;
        let d = SWE_TILE_DIM as i32;
        let min_d = self.config.min_visible_depth_m;
        let hide_d = min_d * 0.80;
        let rgba = [60u8, 140u8, 210u8, 1u8];

        let mut mesh_changed = !self.mesh_has_emitted_once;
        let mut cell_bounds: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
        let mut terrain_tops: HashMap<(i32, i32), i32> = HashMap::new();

        for (&(tx, tz), tile) in &mut self.tiles {
            for lz in 0..SWE_TILE_DIM {
                for lx in 0..SWE_TILE_DIM {
                    let li = local_idx(lx, lz);
                    let c = tile.cells[li];
                    let gx = tx * d + lx as i32;
                    let gz = tz * d + lz as i32;
                    let solid_top = (c.terrain_h / l + 1e-4).floor() as i32;
                    terrain_tops.insert((gx, gz), solid_top);
                    let prev_top = tile.last_mesh_top_vy[li];
                    // Tek ve öngörülebilir görünürlük kuralı: açılışta min_d, kapanışta %80 histerezis.
                    let vis_thresh = if prev_top != i32::MIN { hide_d } else { min_d };
                    if c.water_depth < vis_thresh {
                        if prev_top != i32::MIN {
                            tile.last_mesh_top_vy[li] = i32::MIN;
                            mesh_changed = true;
                        }
                        continue;
                    }
                    let base_vy = solid_top;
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
                        tile.last_mesh_top_vy[li] = top_vy;
                        mesh_changed = true;
                    }
                    cell_bounds.insert((gx, gz), (base_vy, top_vy));
                }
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
        self.mesh_has_emitted_once = true;
        out_chunks.clear();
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

        let mut sorted_keys: Vec<(i32, i32)> = cell_bounds.keys().copied().collect();
        sorted_keys.sort_unstable_by_key(|&(gx, gz)| (gz, gx));
        let mut idx = 0usize;
        while idx < sorted_keys.len() {
            let (gx, gz) = sorted_keys[idx];
            let (base_vy, top_vy) = cell_bounds[&(gx, gz)];
            let cx = gx.div_euclid(cs);
            let cz = gz.div_euclid(cs);
            let lx = gx.rem_euclid(cs) as u32;
            let lz = gz.rem_euclid(cs) as u32;
            let cy = (top_vy - 1).div_euclid(cs);
            let ly = top_vy.saturating_sub(cy * cs).clamp(1, cs) as u32;

            let mut run = 1u32;
            while idx + (run as usize) < sorted_keys.len() && lx + run < cs as u32 {
                let (ngx, ngz) = sorted_keys[idx + run as usize];
                if ngz == gz && ngx == gx + run as i32 {
                    if let Some(&(_, nt)) = cell_bounds.get(&(ngx, ngz)) {
                        if nt == top_vy {
                            run += 1;
                            continue;
                        }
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
                let rx = gx + r as i32;
                let r_lx = lx + r;
                let (r_base, r_top) = cell_bounds.get(&(rx, gz)).copied().unwrap_or((base_vy, top_vy));
                for (face_dir, dx, dz) in [(0u32, 1i32, 0i32), (1, -1, 0), (4, 0, 1), (5, 0, -1)] {
                    let nx = rx + dx;
                    let nz = gz + dz;
                    let nbr_solid = terrain_tops.get(&(nx, nz)).copied().unwrap_or(r_base);
                    let nbr_water = cell_bounds.get(&(nx, nz)).map(|&(_, t)| t).unwrap_or(r_base);
                    let occ_top = nbr_water.max(nbr_solid);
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
                            0 => push_quad(sm, (r_lx + 1, y0, lz), (r_lx + 1, y1, lz), (r_lx + 1, y1, lz + 1), (r_lx + 1, y0, lz + 1), 0),
                            1 => push_quad(sm, (r_lx, y0, lz), (r_lx, y0, lz + 1), (r_lx, y1, lz + 1), (r_lx, y1, lz), 1),
                            4 => push_quad(sm, (r_lx, y0, lz + 1), (r_lx + 1, y0, lz + 1), (r_lx + 1, y1, lz + 1), (r_lx, y1, lz + 1), 4),
                            _ => push_quad(sm, (r_lx, y0, lz), (r_lx, y1, lz), (r_lx + 1, y1, lz), (r_lx + 1, y0, lz), 5),
                        }
                    }
                }
            }
            idx += run as usize;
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
            if mesh.water_indices.is_empty() {
                continue;
            }
            let key = (9u8, cx, cy, cz);
            let origin = [cx as f32 * span_m, cy as f32 * span_m, cz as f32 * span_m];
            out_chunks.push((key, origin, mesh.clone()));
        }
        self.mesh_buckets_buf
            .retain(|_, m| !m.water_indices.is_empty());
        true
    }

    #[inline]
    pub fn cell_size_m(&self) -> f32 {
        self.cell_size_m
    }

    #[inline]
    pub fn active_particles(&self) -> usize {
        self.particles.len()
    }

    #[inline]
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    #[inline]
    pub fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    #[inline]
    pub fn wake(&mut self) {
        self.sleeping = false;
        self.calm_ticks = 0;
    }

    pub fn sources(&self) -> &[SparseSweSource] {
        &self.sources
    }

    pub fn clear_sources(&mut self) {
        self.sources.clear();
    }

    #[inline]
    pub fn world_to_cell(&self, pos: Vec3) -> (i32, i32) {
        (
            (pos.x / self.cell_size_m).floor() as i32,
            (pos.z / self.cell_size_m).floor() as i32,
        )
    }

    #[inline]
    pub fn cell_center_xz(&self, gx: i32, gz: i32) -> (f32, f32) {
        (
            (gx as f32 + 0.5) * self.cell_size_m,
            (gz as f32 + 0.5) * self.cell_size_m,
        )
    }

    pub fn get_cell(&self, gx: i32, gz: i32) -> Option<&SweCell> {
        let (tc, lx, lz) = global_to_tile(gx, gz);
        self.tiles.get(&tc).map(|t| &t.cells[local_idx(lx, lz)])
    }

    pub fn set_terrain_h(&mut self, gx: i32, gz: i32, h: f32) {
        if !h.is_finite() {
            return;
        }
        let (tc, lx, lz) = global_to_tile(gx, gz);
        if let Some(tile) = self.ensure_tile(tc, h) {
            let li = local_idx(lx, lz);
            tile.cells[li].terrain_h = h;
            tile.terrain_synced[li] = true;
        }
    }

    pub fn total_volume_m3(&self) -> f32 {
        let area = self.cell_size_m * self.cell_size_m;
        let mut vol = 0.0f32;
        for tile in self.tiles.values() {
            for c in &tile.cells {
                vol += c.water_depth * area + c.drop_accum;
            }
        }
        for p in &self.particles {
            vol += p.volume;
        }
        vol
    }

    pub fn wet_cell_count(&self) -> usize {
        self.tiles
            .values()
            .flat_map(|t| t.cells.iter())
            .filter(|c| c.water_depth >= self.config.min_visible_depth_m)
            .count()
    }

    fn ensure_tile(&mut self, tc: TileCoord, default_h: f32) -> Option<&mut SweTile> {
        if !self.tiles.contains_key(&tc) {
            if self.tiles.len() >= self.max_tiles {
                return None;
            }
            self.tiles.insert(tc, Box::new(SweTile::new(default_h)));
        }
        self.tiles.get_mut(&tc).map(Box::as_mut)
    }

    /// Tek seferde sınırlı miktarda su ekler.
    pub fn deposit_volume(&mut self, gx: i32, gz: i32, volume_m3: f32) -> bool {
        if !volume_m3.is_finite() || volume_m3 <= 0.0 {
            return false;
        }
        let area = self.cell_size_m * self.cell_size_m;
        let min_d = self.config.min_visible_depth_m;
        let (tc, lx, lz) = global_to_tile(gx, gz);
        let Some(tile) = self.ensure_tile(tc, 0.0) else {
            return false;
        };
        let li = local_idx(lx, lz);
        let was_wet = tile.cells[li].water_depth >= min_d;
        tile.cells[li].water_depth += volume_m3 / area;
        if !was_wet && tile.cells[li].water_depth >= min_d {
            tile.wet_count = tile.wet_count.saturating_add(1);
        }
        self.wake();
        true
    }

    /// Sonlu kaynak ekler; `remaining_volume_m3` bittiğinde veya `max_tiles`/`max_total_volume_m3`
    /// sınırına ulaşıldığında dökülmeyi durdurur ve mevcut su doğal olarak akmaya devam eder.
    pub fn add_finite_source(
        &mut self,
        gx: i32,
        gz: i32,
        target_surface_y: f32,
        max_rate_m3_s: f32,
        total_volume_m3: f32,
    ) {
        if !target_surface_y.is_finite()
            || !max_rate_m3_s.is_finite()
            || !total_volume_m3.is_finite()
        {
            return;
        }
        self.sources.push(SparseSweSource {
            gx,
            gz,
            target_surface_y,
            max_rate_m3_s: max_rate_m3_s.max(0.0),
            remaining_volume_m3: total_volume_m3.max(0.0),
            active: total_volume_m3 > 0.0,
        });
        let min_d = self.config.min_visible_depth_m;
        let (tc, lx, lz) = global_to_tile(gx, gz);
        if let Some(tile) = self.ensure_tile(tc, (target_surface_y - 0.12).max(0.0)) {
            let li = local_idx(lx, lz);
            if tile.cells[li].water_depth >= min_d && tile.wet_count == 0 {
                tile.wet_count = 1;
            }
        }
        self.wake();
    }

    /// Verilen dünya voxel aralığında tek bir tile'ın arazi yüksekliğini `EditableMicroWorld`'den
    /// chunk-önbellekli olarak senkronlar.
    pub fn sync_tile_terrain(
        &mut self,
        world: &EditableMicroWorld,
        tc: TileCoord,
        y_min_vox: i32,
        y_max_vox: i32,
    ) {
        let Some(tile) = self.tiles.get_mut(&tc) else {
            return;
        };
        let l = self.cell_size_m;
        let cs = GREEDY_CHUNK_SIZE as i32;
        let d = SWE_TILE_DIM as i32;
        let gx0 = tc.0 * d;
        let gz0 = tc.1 * d;

        for lz in 0..SWE_TILE_DIM {
            let gz = gz0 + lz as i32;
            let vz = ((gz as f32 + 0.5) * l / MICRO_VOXEL_M).floor() as i32;
            let cz = vz.div_euclid(cs);
            let lzv = vz.rem_euclid(cs) as usize + 1;
            for lx in 0..SWE_TILE_DIM {
                let li = local_idx(lx, lz);
                if tile.terrain_synced[li] {
                    continue;
                }
                let gx = gx0 + lx as i32;
                let vx = ((gx as f32 + 0.5) * l / MICRO_VOXEL_M).floor() as i32;
                let cx = vx.div_euclid(cs);
                let lxv = vx.rem_euclid(cs) as usize + 1;

                let mut found_h: Option<f32> = None;
                let mut any_chunk_existed = false;
                let mut vy = y_max_vox;
                while vy >= y_min_vox {
                    let cy = vy.div_euclid(cs);
                    if let Some(ch) = world.chunks.get(&(cx, cy, cz)) {
                        any_chunk_existed = true;
                        let y_lo = (cy * cs).max(y_min_vox);
                        let stride = GREEDY_CHUNK_SIZE + 2;
                        let z_off = lzv * stride;
                        while vy >= y_lo {
                            let lyv = vy.rem_euclid(cs) as usize + 1;
                            let m = ch.voxels[(z_off + lyv) * stride + lxv];
                            if m != material::AIR && m != material::WATER {
                                found_h = Some((vy + 1) as f32 * MICRO_VOXEL_M);
                                break;
                            }
                            vy -= 1;
                        }
                        if found_h.is_some() {
                            break;
                        }
                    } else {
                        vy = cy * cs - 1;
                    }
                }
                if let Some(h) = found_h {
                    tile.cells[li].terrain_h = h;
                } else if any_chunk_existed {
                    tile.cells[li].terrain_h = y_min_vox.max(0) as f32 * MICRO_VOXEL_M;
                } else {
                    let wx = (gx as f32 + 0.5) * l;
                    let wz = (gz as f32 + 0.5) * l;
                    tile.cells[li].terrain_h =
                        crate::terrain_noise::sample_landscape_height_m(wx, wz, world.seed);
                }
                tile.terrain_synced[li] = true;
            }
        }
    }

    pub fn step(&mut self, dt_s: f32) -> SweStepStats {
        self.step_inner(dt_s, None)
    }

    pub fn step_with_world(&mut self, dt_s: f32, world: &EditableMicroWorld) -> SweStepStats {
        self.step_inner(dt_s, Some(world))
    }

    fn step_inner(&mut self, dt_s: f32, world: Option<&EditableMicroWorld>) -> SweStepStats {
        if self.sleeping || !dt_s.is_finite() || dt_s <= 0.0 || self.tiles.is_empty() {
            return SweStepStats {
                substeps: 0,
                active_particles: self.particles.len(),
                max_speed_mps: 0.0,
                max_foam: 0.0,
                sleeping: self.sleeping,
            };
        }
        let frame_dt = dt_s.clamp(0.0, MAX_FRAME_DT);

        let l = self.cell_size_m;
        let g = self.config.gravity;
        let max_pipe_d = self.config.max_pipe_depth_m;
        let c_max = (g * max_pipe_d).sqrt().max(0.1);
        let safe_sub_dt = (self.config.cfl_limit * l / c_max).max(1e-4);
        let substeps = ((frame_dt / safe_sub_dt).ceil() as u32)
            .clamp(1, self.config.max_substeps.max(1));
        let dt = frame_dt / substeps as f32;
        let area = l * l;
        let inv_l2 = 1.0 / area;
        let damp = (-self.config.flux_drag * dt).exp();
        let foam_decay = (-self.config.foam_decay_rate * dt).exp();

        let mut max_speed = 0.0f32;
        let mut max_foam = 0.0f32;

        for _ in 0..substeps {
            // 0) Sonlu kaynaklardan besleme (tavana ulaşıldığında veya bütçe bitince durur!)
            let at_tile_cap = self.tiles.len() >= self.max_tiles;
            let mut cur_vol = if self.sources.iter().any(|s| s.active) {
                self.total_volume_m3()
            } else {
                0.0
            };
            if at_tile_cap || cur_vol >= self.max_total_volume_m3 {
                for src in &mut self.sources {
                    src.active = false;
                }
            } else {
                for src in &mut self.sources {
                    if !src.active {
                        continue;
                    }
                    if src.remaining_volume_m3 <= 0.0 || cur_vol >= self.max_total_volume_m3 {
                        src.active = false;
                        continue;
                    }
                    let (tc, lx, lz) = global_to_tile(src.gx, src.gz);
                    if let Some(tile) = self.tiles.get_mut(&tc) {
                        let li = local_idx(lx, lz);
                        let surf = tile.cells[li].terrain_h + tile.cells[li].water_depth;
                        let deficit = (src.target_surface_y - surf).max(0.0);
                        if deficit > 1e-4 {
                            let max_add = (src.max_rate_m3_s * dt)
                                .min(src.remaining_volume_m3)
                                .min((self.max_total_volume_m3 - cur_vol).max(0.0));
                            let add_vol = max_add.min(deficit * area);
                            if add_vol > 0.0 {
                                tile.cells[li].water_depth += add_vol * inv_l2;
                                src.remaining_volume_m3 -= add_vol;
                                cur_vol += add_vol;
                            }
                        }
                    }
                }
            }

            // Lazy olarak sınır komşularını oluştur (max_tiles bütçesi izin veriyorsa).
            let mut to_spawn: Vec<(TileCoord, f32)> = Vec::new();
            let d = SWE_TILE_DIM as i32;
            for (&(tx, tz), tile) in &self.tiles {
                if self.tiles.len() + to_spawn.len() >= self.max_tiles {
                    break;
                }
                let mut need = [false; 4];
                let mut edge_ref_y = [f32::NEG_INFINITY; 4];
                for i in 0..SWE_TILE_DIM {
                    let cw = tile.cells[local_idx(0, i)];
                    if cw.water_depth >= self.config.min_visible_depth_m {
                        need[DIR_W] = true;
                        edge_ref_y[DIR_W] = edge_ref_y[DIR_W].max(cw.terrain_h + cw.water_depth);
                    }
                    let ce = tile.cells[local_idx(SWE_TILE_DIM - 1, i)];
                    if ce.water_depth >= self.config.min_visible_depth_m {
                        need[DIR_E] = true;
                        edge_ref_y[DIR_E] = edge_ref_y[DIR_E].max(ce.terrain_h + ce.water_depth);
                    }
                    let cn = tile.cells[local_idx(i, 0)];
                    if cn.water_depth >= self.config.min_visible_depth_m {
                        need[DIR_N] = true;
                        edge_ref_y[DIR_N] = edge_ref_y[DIR_N].max(cn.terrain_h + cn.water_depth);
                    }
                    let cs_c = tile.cells[local_idx(i, SWE_TILE_DIM - 1)];
                    if cs_c.water_depth >= self.config.min_visible_depth_m {
                        need[DIR_S] = true;
                        edge_ref_y[DIR_S] = edge_ref_y[DIR_S].max(cs_c.terrain_h + cs_c.water_depth);
                    }
                }
                for dir in 0..4 {
                    if !need[dir] {
                        continue;
                    }
                    let nt = (tx + DIRS[dir].0, tz + DIRS[dir].1);
                    if !self.tiles.contains_key(&nt) && !to_spawn.iter().any(|&(c, _)| c == nt) {
                        to_spawn.push((nt, edge_ref_y[dir]));
                    }
                }
            }
            for (nt, ref_y_m) in to_spawn {
                if self.tiles.len() >= self.max_tiles {
                    break;
                }
                self.tiles.insert(nt, Box::new(SweTile::new(0.0)));
                if let Some(w) = world {
                    let y_max = if ref_y_m.is_finite() {
                        ((ref_y_m + 2.5) / MICRO_VOXEL_M).ceil().max(16.0) as i32
                    } else {
                        512
                    };
                    self.sync_tile_terrain(w, nt, 1, y_max);
                }
            }

            let active_keys: Vec<TileCoord> = self.tiles.keys().copied().collect();

            // Pass 1 — Update outflow fluxes across cells and tile boundaries.
            for &tc in &active_keys {
                let mut flux_updates = [[0.0f32; 4]; SWE_TILE_AREA];
                let Some(cur_tile) = self.tiles.get(&tc) else {
                    continue;
                };
                for lz in 0..SWE_TILE_DIM {
                    for lx in 0..SWE_TILE_DIM {
                        let li = local_idx(lx, lz);
                        let di = cur_tile.cells[li].water_depth;
                        if di <= WET_EPS {
                            continue;
                        }
                        let hi = cur_tile.cells[li].terrain_h + di;
                        let pipe_k = dt * g * di.min(max_pipe_d) * inv_l2;
                        let mut f = cur_tile.cells[li].flux;
                        for dir in 0..4 {
                            let gx = tc.0 * d + lx as i32 + DIRS[dir].0;
                            let gz = tc.1 * d + lz as i32 + DIRS[dir].1;
                            let (ntc, nlx, nlz) = global_to_tile(gx, gz);
                            let nb_opt = if ntc == tc {
                                Some(&cur_tile.cells[local_idx(nlx, nlz)])
                            } else {
                                self.tiles.get(&ntc).map(|t| &t.cells[local_idx(nlx, nlz)])
                            };
                            if let Some(nc) = nb_opt {
                                if nc.water_depth <= WET_EPS && nc.terrain_h >= hi {
                                    f[dir] = 0.0;
                                } else {
                                    let dh = hi - (nc.terrain_h + nc.water_depth);
                                    f[dir] = (damp * f[dir] + pipe_k * dh).max(0.0);
                                }
                            } else if self.open_edges_at_cap {
                                f[dir] = (damp * f[dir] + pipe_k * di).max(0.0);
                            } else {
                                f[dir] = 0.0;
                            }
                        }
                        let sum_out = f[0] + f[1] + f[2] + f[3];
                        if sum_out > 0.0 {
                            let max_out_rate = di / dt;
                            if sum_out > max_out_rate {
                                let sc = max_out_rate / sum_out;
                                for v in &mut f {
                                    *v *= sc;
                                }
                            }
                        }
                        flux_updates[li] = f;
                    }
                }
                if let Some(cur_tile) = self.tiles.get_mut(&tc) {
                    for li in 0..SWE_TILE_AREA {
                        cur_tile.cells[li].flux = flux_updates[li];
                        cur_tile.depth_delta[li] = 0.0;
                    }
                }
            }

            // Pass 2 — Move volume across cell/tile edges or spawn waterfall particles at cliffs.
            let drop_thresh = self.config.waterfall_drop_threshold_m;
            let submerge_margin = self.config.waterfall_submerge_margin_m;
            let min_p_vol = self.config.min_particle_volume_m3;
            let max_particles = self.config.max_particles;
            let min_vis_d = self.config.min_visible_depth_m;
            let mut cross_deltas: Vec<(TileCoord, usize, f32)> = Vec::new();
            let mut nbr_terrain_snap: HashMap<TileCoord, [f32; SWE_TILE_AREA]> =
                HashMap::with_capacity(active_keys.len());
            for &tc in &active_keys {
                if let Some(t) = self.tiles.get(&tc) {
                    let mut arr = [0.0f32; SWE_TILE_AREA];
                    for li in 0..SWE_TILE_AREA {
                        arr[li] = t.cells[li].terrain_h + t.cells[li].water_depth;
                    }
                    nbr_terrain_snap.insert(tc, arr);
                }
            }
            let mut nbr_bed_snap: HashMap<TileCoord, [f32; SWE_TILE_AREA]> =
                HashMap::with_capacity(active_keys.len());
            for &tc in &active_keys {
                if let Some(t) = self.tiles.get(&tc) {
                    let mut arr = [0.0f32; SWE_TILE_AREA];
                    for li in 0..SWE_TILE_AREA {
                        arr[li] = t.cells[li].terrain_h;
                    }
                    nbr_bed_snap.insert(tc, arr);
                }
            }

            for &tc in &active_keys {
                let Some(cur_tile) = self.tiles.get_mut(&tc) else {
                    continue;
                };
                cur_tile.lip_active.fill(false);
                for lz in 0..SWE_TILE_DIM {
                    for lx in 0..SWE_TILE_DIM {
                        let li = local_idx(lx, lz);
                        let mut rem = cur_tile.cells[li].water_depth;
                        if rem <= WET_EPS {
                            continue;
                        }
                        let bi = cur_tile.cells[li].terrain_h;
                        let f = cur_tile.cells[li].flux;
                        let gx_cur = tc.0 * d + lx as i32;
                        let gz_cur = tc.1 * d + lz as i32;
                        let cx = (gx_cur as f32 + 0.5) * l;
                        let cz = (gz_cur as f32 + 0.5) * l;

                        for dir in 0..4 {
                            let q = f[dir];
                            if q <= 0.0 || rem <= 0.0 {
                                continue;
                            }
                            let dd = (q * dt).min(rem);
                            if dd <= 0.0 {
                                continue;
                            }
                            rem -= dd;
                            cur_tile.depth_delta[li] -= dd;

                            let gx = gx_cur + DIRS[dir].0;
                            let gz = gz_cur + DIRS[dir].1;
                            let (ntc, nlx, nlz) = global_to_tile(gx, gz);
                            let nli = local_idx(nlx, nlz);
                            let (nb, nh) = if let (Some(beds), Some(surfs)) =
                                (nbr_bed_snap.get(&ntc), nbr_terrain_snap.get(&ntc))
                            {
                                (beds[nli], surfs[nli])
                            } else {
                                if ntc == tc {
                                    cur_tile.depth_delta[nli] += dd;
                                } else {
                                    cross_deltas.push((ntc, nli, dd));
                                }
                                continue;
                            };
                            let is_cliff = (bi - nb) >= drop_thresh && bi > nh + submerge_margin;
                            if is_cliff {
                                if cur_tile.cells[li].water_depth < min_vis_d {
                                    let leftover = cur_tile.cells[li].drop_accum;
                                    cur_tile.cells[li].drop_accum = 0.0;
                                    let deposit = dd + leftover * inv_l2;
                                    if ntc == tc {
                                        cur_tile.depth_delta[nli] += deposit;
                                    } else {
                                        cross_deltas.push((ntc, nli, deposit));
                                    }
                                    continue;
                                }
                                cur_tile.lip_active[li] = true;
                                let cell = &mut cur_tile.cells[li];
                                cell.drop_accum += dd * area;
                                cell.drop_dir = dir as u8;
                                let avg_d = cell.water_depth.max(self.config.min_vel_depth_m);
                                cell.drop_launch_speed = (q * l / avg_d).clamp(0.45, 2.5);
                                cell.drop_height = bi + 0.5 * cell.water_depth.max(0.02);

                                if cell.drop_accum >= min_p_vol {
                                    let vol = cell.drop_accum;
                                    cell.drop_accum = 0.0;
                                    let dvec = DIRS[dir];
                                    let mut h = (gx_cur as u32)
                                        .wrapping_mul(374_761_393)
                                        .wrapping_add((gz_cur as u32).wrapping_mul(668_265_263))
                                        .wrapping_add((self.particles.len() as u32).wrapping_mul(2_246_822_519));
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
                                    if self.particles.len() < max_particles {
                                        let id = self.next_particle_id;
                                        self.next_particle_id = self.next_particle_id.wrapping_add(1).max(1);
                                        self.particles.push(WaterfallParticle {
                                            id,
                                            pos,
                                            vel,
                                            volume: vol,
                                            age: 0.0,
                                        });
                                    } else {
                                        // Pool saturated: merge with nearest particle or deposit directly below.
                                        let mut merged = false;
                                        for p in self.particles.iter_mut().rev().take(16) {
                                            if p.pos.distance_squared(pos) <= (l * 2.5) * (l * 2.5) {
                                                p.volume += vol;
                                                merged = true;
                                                break;
                                            }
                                        }
                                        if !merged {
                                            let dep_d = vol * inv_l2;
                                            if ntc == tc {
                                                cur_tile.depth_delta[nli] += dep_d;
                                            } else {
                                                cross_deltas.push((ntc, nli, dep_d));
                                            }
                                        }
                                    }
                                }
                            } else if ntc == tc {
                                cur_tile.depth_delta[nli] += dd;
                            } else {
                                cross_deltas.push((ntc, nli, dd));
                            }
                        }
                    }
                }
            }
            for (ntc, nli, dd) in cross_deltas {
                if let Some(nt) = self.tiles.get_mut(&ntc) {
                    nt.depth_delta[nli] += dd;
                }
            }

            // Pass 3 — Apply depth deltas, update velocity (avg in/out flux across tile edges), foam, and wet_count.
            let mut in_flux_by_tile: HashMap<TileCoord, [[f32; 4]; SWE_TILE_AREA]> =
                HashMap::with_capacity(active_keys.len());
            for &tc in &active_keys {
                let mut fin = [[0.0f32; 4]; SWE_TILE_AREA];
                let Some(cur_tile) = self.tiles.get(&tc) else {
                    continue;
                };
                for lz in 0..SWE_TILE_DIM {
                    for lx in 0..SWE_TILE_DIM {
                        let li = local_idx(lx, lz);
                        let gx = tc.0 * d + lx as i32;
                        let gz = tc.1 * d + lz as i32;
                        let read_flux = |nx: i32, nz: i32, dir: usize| -> f32 {
                            let (ntc, nlx, nlz) = global_to_tile(nx, nz);
                            let n_tile = if ntc == tc {
                                Some(cur_tile)
                            } else {
                                self.tiles.get(&ntc)
                            };
                            n_tile
                                .map(|t| t.cells[local_idx(nlx, nlz)].flux[dir])
                                .unwrap_or(0.0)
                        };
                        fin[li][DIR_W] = read_flux(gx - 1, gz, DIR_E);
                        fin[li][DIR_E] = read_flux(gx + 1, gz, DIR_W);
                        fin[li][DIR_N] = read_flux(gx, gz - 1, DIR_S);
                        fin[li][DIR_S] = read_flux(gx, gz + 1, DIR_N);
                    }
                }
                in_flux_by_tile.insert(tc, fin);
            }
            let mut dry_drop_flushes: Vec<(TileCoord, usize, f32, u8, f32, f32)> = Vec::new();
            for &tc in &active_keys {
                let Some(tile) = self.tiles.get_mut(&tc) else {
                    continue;
                };
                let fin = in_flux_by_tile.get(&tc);
                let mut wet = 0u16;
                for li in 0..SWE_TILE_AREA {
                    let prev_d = tile.cells[li].water_depth;
                    let new_d = (prev_d + tile.depth_delta[li]).max(0.0);
                    let lip = tile.lip_active[li];
                    let cell = &mut tile.cells[li];
                    if new_d <= WET_EPS {
                        if cell.drop_accum > 0.0 {
                            dry_drop_flushes.push((
                                tc,
                                li,
                                cell.drop_accum,
                                cell.drop_dir,
                                cell.drop_launch_speed,
                                cell.drop_height.max(cell.terrain_h + 0.02),
                            ));
                            cell.drop_accum = 0.0;
                        }
                        cell.water_depth = 0.0;
                        cell.flux = [0.0; 4];
                        cell.vel = Vec2::ZERO;
                        cell.foam = 0.0;
                        cell.active_flow = false;
                        continue;
                    }
                    wet += 1;
                    cell.water_depth = new_d;
                    let f = cell.flux;
                    let (q_w_in, q_e_in, q_n_in, q_s_in) = match fin {
                        Some(arr) => (arr[li][DIR_W], arr[li][DIR_E], arr[li][DIR_N], arr[li][DIR_S]),
                        None => (0.0, 0.0, 0.0, 0.0),
                    };
                    let net_flux = f[DIR_E] + f[DIR_W] + f[DIR_N] + f[DIR_S];
                    cell.active_flow = net_flux > 0.01 || lip;
                    let avg_d = (0.5 * (prev_d + new_d)).max(self.config.min_vel_depth_m);
                    let qx = 0.5 * ((q_w_in - f[DIR_W]) + (f[DIR_E] - q_e_in));
                    let qz = 0.5 * ((q_n_in - f[DIR_N]) + (f[DIR_S] - q_s_in));
                    let vx = (qx * l / avg_d).clamp(-self.config.max_vel_mps, self.config.max_vel_mps);
                    let vz = (qz * l / avg_d).clamp(-self.config.max_vel_mps, self.config.max_vel_mps);
                    cell.vel = Vec2::new(vx, vz);
                    let spd = cell.vel.length();
                    max_speed = max_speed.max(spd);
                    let mut foam = cell.foam * foam_decay;
                    if spd > self.config.foam_speed_threshold_mps {
                        foam += (spd - self.config.foam_speed_threshold_mps)
                            * self.config.foam_speed_gain
                            * dt;
                    }
                    if lip {
                        foam += self.config.foam_lip_gain * dt;
                    }
                    cell.foam = foam.clamp(0.0, 1.0);
                    max_foam = max_foam.max(cell.foam);
                }
                tile.wet_count = wet;
            }
            for (tc, li, vol, drop_dir, launch_spd, drop_h) in dry_drop_flushes {
                let lx = li % SWE_TILE_DIM;
                let lz = li / SWE_TILE_DIM;
                let gx_cur = tc.0 * d + lx as i32;
                let gz_cur = tc.1 * d + lz as i32;
                let dir = (drop_dir as usize).min(3);
                let dvec = DIRS[dir];
                if self.particles.len() < max_particles {
                    let id = self.next_particle_id;
                    self.next_particle_id = self.next_particle_id.wrapping_add(1).max(1);
                    let (cx, cz) = self.cell_center_xz(gx_cur, gz_cur);
                    self.particles.push(WaterfallParticle {
                        id,
                        pos: Vec3::new(
                            cx + dvec.0 as f32 * l * 0.55,
                            drop_h,
                            cz + dvec.1 as f32 * l * 0.55,
                        ),
                        vel: Vec3::new(dvec.0 as f32 * launch_spd, -0.15, dvec.1 as f32 * launch_spd),
                        volume: vol,
                        age: 0.0,
                    });
                } else {
                    let (ntc, nlx, nlz) = global_to_tile(gx_cur + dvec.0, gz_cur + dvec.1);
                    let nli = local_idx(nlx, nlz);
                    if let Some(nt) = self.tiles.get_mut(&ntc) {
                        nt.cells[nli].water_depth += vol * inv_l2;
                        nt.wet_count = nt.wet_count.saturating_add(1);
                    } else if let Some(ct) = self.tiles.get_mut(&tc) {
                        ct.cells[li].water_depth += vol * inv_l2;
                        ct.wet_count = ct.wet_count.saturating_add(1);
                    }
                }
            }

            // Pass 4 — Advance ballistic waterfall particles and land them on lower tiles.
            let mut p_idx = 0usize;
            while p_idx < self.particles.len() {
                let mut p = self.particles[p_idx];
                p.vel.y = (p.vel.y - g * 0.25 * dt).max(-1.8);
                p.pos += p.vel * dt;
                p.age += dt;
                self.particles[p_idx] = p;

                let (gx, gz) = (
                    (p.pos.x / l).floor() as i32,
                    (p.pos.z / l).floor() as i32,
                );
                let (tc, lx, lz) = global_to_tile(gx, gz);
                let li = local_idx(lx, lz);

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

                if !self.tiles.contains_key(&tc) && self.tiles.len() < self.max_tiles {
                    self.tiles.insert(tc, Box::new(SweTile::new(0.0)));
                    if let Some(wld) = world {
                        let y_max = ((p.pos.y + 2.5) / MICRO_VOXEL_M).ceil().max(16.0) as i32;
                        self.sync_tile_terrain(wld, tc, 1, y_max);
                    }
                }

                let surface_y = if let Some(t) = self.tiles.get(&tc) {
                    t.cells[li].terrain_h + t.cells[li].water_depth
                } else if let Some(wld) = world {
                    let wx = (gx as f32 + 0.5) * l;
                    let wz = (gz as f32 + 0.5) * l;
                    crate::terrain_noise::sample_landscape_height_m(wx, wz, wld.seed)
                } else {
                    0.0
                };

                if p.age > 0.015 && hit_voxel_solid && p.pos.y > surface_y + l * 0.5 {
                    self.particles[p_idx].vel.x = 0.0;
                    self.particles[p_idx].vel.z = 0.0;
                    p_idx += 1;
                    continue;
                }

                if p.pos.y <= surface_y
                    || (hit_voxel_solid && solid_below && p.pos.y <= surface_y + l * 0.5)
                    || p.age >= self.config.max_particle_age_s
                {
                    let center_h = self
                        .tiles
                        .get(&tc)
                        .map(|t| t.cells[li].terrain_h)
                        .unwrap_or(surface_y);
                    let max_nb_h = center_h + 0.02;
                    let mut open_nb: [(TileCoord, usize); 4] = [((0, 0), 0); 4];
                    let mut open_cnt = 0usize;
                    for &(dx, dz) in &DIRS {
                        let (ntc, nlx, nlz) = global_to_tile(gx + dx, gz + dz);
                        let nli = local_idx(nlx, nlz);
                        if let Some(nt) = self.tiles.get(&ntc) {
                            if nt.cells[nli].terrain_h <= max_nb_h {
                                open_nb[open_cnt] = (ntc, nli);
                                open_cnt += 1;
                            }
                        }
                    }
                    let splash_foam = (p.volume * self.config.foam_impact_gain).clamp(0.05, 0.55);
                    let has_center = self.tiles.contains_key(&tc);
                    if let Some(ct) = self.tiles.get_mut(&tc) {
                        let share = if open_cnt > 0 { p.volume * 0.5 } else { p.volume };
                        ct.cells[li].water_depth += share * inv_l2;
                        ct.cells[li].foam = (ct.cells[li].foam + splash_foam).min(1.0);
                        ct.wet_count = ct.wet_count.saturating_add(1);
                        max_foam = max_foam.max(ct.cells[li].foam);
                    }
                    if open_cnt > 0 {
                        let nb_total = if has_center { p.volume * 0.5 } else { p.volume };
                        let share_d = (nb_total / open_cnt as f32) * inv_l2;
                        for &(ntc, nli) in &open_nb[..open_cnt] {
                            if let Some(nt) = self.tiles.get_mut(&ntc) {
                                nt.cells[nli].water_depth += share_d;
                                nt.cells[nli].foam = (nt.cells[nli].foam + splash_foam * 0.5).min(1.0);
                                nt.wet_count = nt.wet_count.saturating_add(1);
                            }
                        }
                    }
                    self.particles.swap_remove(p_idx);
                } else {
                    p_idx += 1;
                }
            }
        }

        // Kuru kalan tile'ları (içinde aktif kaynak veya partikül olmayanları) temizle; silinen varsa mesh'i yeniden üret.
        let mut keep_tiles: Vec<TileCoord> = self
            .sources
            .iter()
            .filter(|s| s.active)
            .map(|s| global_to_tile(s.gx, s.gz).0)
            .collect();
        for p in &self.particles {
            let (gx, gz) = ((p.pos.x / l).floor() as i32, (p.pos.z / l).floor() as i32);
            let tc = global_to_tile(gx, gz).0;
            if !keep_tiles.contains(&tc) {
                keep_tiles.push(tc);
            }
        }
        let prev_tiles = self.tiles.len();
        self.tiles
            .retain(|tc, t| t.wet_count > 0 || keep_tiles.contains(tc));
        if self.tiles.len() < prev_tiles {
            self.mesh_has_emitted_once = false;
        }

        let any_active_source = self.sources.iter().any(|s| s.active);
        if !any_active_source && max_speed < 0.015 && self.particles.is_empty() {
            self.calm_ticks += 1;
            if self.calm_ticks >= SLEEP_CALM_TICKS {
                self.sleeping = true;
            }
        } else {
            self.calm_ticks = 0;
        }

        SweStepStats {
            substeps,
            active_particles: self.particles.len(),
            max_speed_mps: max_speed,
            max_foam,
            sleeping: self.sleeping,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sparse_swe_flows_across_tile_boundaries_without_square_wall() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 64);
        // Tile (0, 0) sağ kenarına yakın noktaya su koy -> Tile (1, 0) içine taşmalı!
        let start_vol = 0.025;
        assert!(grid.deposit_volume(14, 8, start_vol));
        for _ in 0..80 {
            grid.step(1.0 / 60.0);
        }
        assert!(
            grid.tile_count() > 1,
            "Su tile kenarinda durmamali, komsu tile'a yayilmali"
        );
        let right_vol = grid
            .get_cell(17, 8)
            .map(|c| c.water_depth)
            .unwrap_or(0.0);
        assert!(right_vol > 0.0, "Komsu tile (1, 0) icinde su olmali");
    }

    #[test]
    fn test_sparse_swe_finite_source_stops_pouring_at_limit_and_keeps_flowing() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 2);
        // Küçük bir bütçeli sonlu kaynak ekle
        grid.add_finite_source(8, 8, 0.20, 0.25, 0.015);
        for _ in 0..120 {
            grid.step(1.0 / 60.0);
        }
        assert!(
            grid.sources().iter().all(|s| !s.active),
            "Butce bitince veya max_tiles dolunca kaynak dokulmeyi birakmali"
        );
        assert!(
            grid.total_volume_m3() <= 0.016,
            "Dokulen toplam hacim siniri asmamali"
        );
        assert!(grid.tile_count() <= 2);
    }

    #[test]
    fn test_sparse_swe_conserves_volume_and_sleeps() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 16);
        // 4×4 küçük kapalı havuz oluştur
        for gz in 0..6 {
            for gx in 0..6 {
                let wall = gx == 0 || gz == 0 || gx == 5 || gz == 5;
                grid.set_terrain_h(gx, gz, if wall { 1.0 } else { 0.0 });
            }
        }
        let target_vol = 0.012;
        grid.deposit_volume(2, 2, target_vol);
        for _ in 0..600 {
            grid.step(1.0 / 60.0);
            if grid.is_sleeping() {
                break;
            }
        }
        let diff = (grid.total_volume_m3() - target_vol).abs();
        assert!(diff < 1e-4, "Kapali havuzda hacim korunmali (diff={diff})");
        assert!(grid.is_sleeping(), "Durgun havuz uykuya gecmeli");
    }

    #[test]
    fn test_sparse_swe_waterfall_spawns_particles_and_conserves_volume() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 16);
        // Yüksek plato (gx <= 6, h = 1.5) -> uçurum -> alçak havuz (gx >= 7, h = 0.0)
        for gz in 0..8 {
            for gx in 0..14 {
                let wall = gz == 0 || gz == 7 || gx == 0 || gx == 13;
                let h = if wall {
                    2.5
                } else if gx <= 6 {
                    1.5
                } else {
                    0.0
                };
                grid.set_terrain_h(gx, gz, h);
            }
        }
        let target_vol = 0.015;
        grid.deposit_volume(5, 4, target_vol);
        let mut saw_particle = false;
        for _ in 0..180 {
            let stats = grid.step(1.0 / 60.0);
            if stats.active_particles > 0 {
                saw_particle = true;
            }
        }
        assert!(saw_particle, "Ucurumdan dokulen su WaterfallParticle uretmeli");
        let lower_vol: f32 = (7..=12)
            .flat_map(|gx| (1..=6).map(move |gz| (gx, gz)))
            .filter_map(|(gx, gz)| grid.get_cell(gx, gz))
            .map(|c| c.water_depth * l * l)
            .sum();
        assert!(lower_vol > 0.0, "Partikuller alt seviyeye inip hacim birakmali");
        let diff = (grid.total_volume_m3() - target_vol).abs();
        assert!(
            diff < 2e-4,
            "Selale akisi sonrasi toplam hacim korunmali (diff={diff})"
        );
    }

    #[test]
    fn test_sparse_swe_mesh_particles_descend_gradually_not_instant_column() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 16);
        // Yüksek küp/plato (gx <= 6, h = 1.0 m = 16 voks) -> alt zemin (gx >= 7, h = 0.0 m)
        for gz in 0..8 {
            for gx in 0..12 {
                let h = if gx <= 6 { 1.0 } else { 0.0 };
                grid.set_terrain_h(gx, gz, h);
            }
        }
        grid.deposit_volume(6, 4, 0.012);
        let mut chunks = Vec::new();
        let mut first_particle_min_y: Option<f32> = None;
        let mut later_min_y = f32::MAX;
        for tick in 0..40 {
            let stats = grid.step(1.0 / 60.0);
            if grid.build_culled_water_mesh_chunks(&mut chunks) {
                let min_y = chunks
                    .iter()
                    .filter(|(_, _, m)| !m.water_indices.is_empty())
                    .map(|(_, o, m)| o[1] + m.local_aabb_min[1])
                    .fold(f32::MAX, f32::min);
                if stats.active_particles > 0 && first_particle_min_y.is_none() {
                    first_particle_min_y = Some(min_y);
                    assert!(
                        min_y > 0.5,
                        "İlk partikül karesinde su anında zemine inmemeli (min_y={min_y}, tick={tick})"
                    );
                } else if min_y < later_min_y {
                    later_min_y = min_y;
                }
            }
        }
        let first_y = first_particle_min_y.expect("Uçurumda en az bir WaterfallParticle doğmalı");
        assert!(
            later_min_y < first_y - 0.15,
            "Partiküller zamanla aşağı inmeli (first_y={first_y}, later_min_y={later_min_y})"
        );
    }

    #[test]
    fn test_sparse_swe_mesh_emits_6_faced_cube_for_airborne_particle() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 8);
        grid.particles.push(WaterfallParticle {
            id: 1,
            pos: Vec3::new(1.0 + 0.5 * l, 5.0 + 0.5 * l, 2.0 + 0.5 * l),
            vel: Vec3::new(0.5, -1.2, 0.0),
            volume: 0.001,
            age: 0.05,
        });
        let mut chunks = Vec::new();
        assert!(
            grid.build_culled_water_mesh_chunks(&mut chunks),
            "Aktif partikül varken build_culled_water_mesh_chunks true dönmeli"
        );
        let total_verts: usize = chunks.iter().map(|(_, _, m)| m.water_vertices.len()).sum();
        let total_indices: usize = chunks.iter().map(|(_, _, m)| m.water_indices.len()).sum();
        assert_eq!(total_verts, 24, "6 yüzlü su küpü 24 vertex üretmeli");
        assert_eq!(total_indices, 36, "6 yüzlü su küpü 36 index üretmeli");
    }

    #[test]
    fn test_sparse_swe_nan_dt_and_zero_max_substeps_are_safe() {
        let l = MICRO_VOXEL_M;
        let mut cfg = SweConfig::default();
        cfg.max_substeps = 0;
        let mut grid = SparseSweGrid::new(l, cfg, 8);
        grid.deposit_volume(4, 4, 0.005);
        grid.particles.push(WaterfallParticle {
            id: 1,
            pos: Vec3::new(0.5, 2.0, 0.5),
            vel: Vec3::new(0.2, -0.5, 0.0),
            volume: 0.001,
            age: 0.0,
        });

        let nan_stats = grid.step(f32::NAN);
        assert_eq!(nan_stats.substeps, 0);
        assert!(grid.particles[0].pos.is_finite());
        assert!(grid.particles[0].age.is_finite());

        let inf_stats = grid.step(f32::INFINITY);
        assert_eq!(inf_stats.substeps, 0);

        let ok_stats = grid.step(1.0 / 60.0);
        assert_eq!(ok_stats.substeps, 1);
        assert!(grid.total_volume_m3().is_finite());
    }

    #[test]
    fn test_sparse_swe_mesh_buckets_evict_empty_chunks() {
        let l = MICRO_VOXEL_M;
        let mut grid = SparseSweGrid::new(l, SweConfig::default(), 8);
        grid.deposit_volume(4, 4, 0.004);
        let mut chunks = Vec::new();
        assert!(grid.build_culled_water_mesh_chunks(&mut chunks));
        assert!(!grid.mesh_buckets_buf.is_empty());

        // Clear all water and rebuild mesh: stale buckets must be evicted.
        for tile in grid.tiles.values_mut() {
            for c in &mut tile.cells {
                c.water_depth = 0.0;
            }
            tile.wet_count = 0;
        }
        assert!(grid.build_culled_water_mesh_chunks(&mut chunks));
        assert!(chunks.is_empty());
        assert!(grid.mesh_buckets_buf.is_empty());
    }
}
