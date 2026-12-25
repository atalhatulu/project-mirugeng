//! Küre, kutu ve yatay kesim oyma işlemleri (`carve_sphere`, `carve_box_f64`, `carve_horizontal_cut`).

use std::collections::{HashMap, HashSet};

use glam::{DVec3, Vec3};

use crate::greedy_mesher::{greedy_mesh_chunk, PaddedChunk, GREEDY_CHUNK_SIZE, MICRO_VOXEL_M};
use crate::material;

use super::{CarveResult, ChunkKey, EditableMicroWorld, GreedyChunkMesh};

impl EditableMicroWorld {
    /// Sınır voksellerinin komşu chunk halolarına yazılacak güncellemelerini `nkey` altında toplar.
    pub(super) fn queue_boundary_halo_updates(
        halo_updates: &mut HashMap<(i32, i32, i32), Vec<(u8, u8, u8)>>,
        ckey: (i32, i32, i32),
        lx: usize,
        ly: usize,
        lz: usize,
    ) {
        if lx > 0
            && lx < GREEDY_CHUNK_SIZE - 1
            && ly > 0
            && ly < GREEDY_CHUNK_SIZE - 1
            && lz > 0
            && lz < GREEDY_CHUNK_SIZE - 1
        {
            return;
        }
        let cs = GREEDY_CHUNK_SIZE as i32;
        let (cx, cy, cz) = ckey;
        let ox_range = if lx == 0 {
            -1..=0
        } else if lx == GREEDY_CHUNK_SIZE - 1 {
            0..=1
        } else {
            0..=0
        };
        let oy_range = if ly == 0 {
            -1..=0
        } else if ly == GREEDY_CHUNK_SIZE - 1 {
            0..=1
        } else {
            0..=0
        };
        let oz_range = if lz == 0 {
            -1..=0
        } else if lz == GREEDY_CHUNK_SIZE - 1 {
            0..=1
        } else {
            0..=0
        };
        for ncz in oz_range {
            for ncy in oy_range.clone() {
                for ncx in ox_range.clone() {
                    if ncx == 0 && ncy == 0 && ncz == 0 {
                        continue;
                    }
                    let nkey = (cx + ncx, cy + ncy, cz + ncz);
                    let nlx = (lx as i32 + 1 - ncx * cs) as usize;
                    let nly = (ly as i32 + 1 - ncy * cs) as usize;
                    let nlz = (lz as i32 + 1 - ncz * cs) as usize;
                    if nlx <= GREEDY_CHUNK_SIZE + 1
                        && nly <= GREEDY_CHUNK_SIZE + 1
                        && nlz <= GREEDY_CHUNK_SIZE + 1
                    {
                        halo_updates
                            .entry(nkey)
                            .or_default()
                            .push((nlx as u8, nly as u8, nlz as u8));
                    }
                }
            }
        }
    }

    /// Toplu komşu halo güncellemelerini her komşu chunk için tek `chunks` aramasıyla uygular.
    pub(super) fn flush_halo_updates(
        &mut self,
        halo_updates: HashMap<(i32, i32, i32), Vec<(u8, u8, u8)>>,
        mat: u8,
        create_missing_air: bool,
        dirty_keys: &mut HashSet<(i32, i32, i32)>,
    ) {
        for (nkey, coords) in halo_updates {
            if create_missing_air && mat == material::AIR {
                self.ensure_lod0_chunk_loaded(nkey);
                if let Some(nch) = self.chunks.get_mut(&nkey) {
                    for (nlx, nly, nlz) in coords {
                        nch.set(nlx as usize, nly as usize, nlz as usize, mat);
                    }
                    dirty_keys.insert(nkey);
                }
            } else if let Some(nch) = self.chunks.get_mut(&nkey) {
                for (nlx, nly, nlz) in coords {
                    nch.set(nlx as usize, nly as usize, nlz as usize, mat);
                }
                dirty_keys.insert(nkey);
            }
        }
    }

    /// Bir chunk'ın yerel delta kayıtlarını tek `voxel_deltas` aramasıyla işler.
    pub(super) fn flush_chunk_deltas(
        &mut self,
        ckey: (i32, i32, i32),
        local_deltas: Vec<(u16, u8)>,
    ) {
        if local_deltas.is_empty() {
            return;
        }
        let arc = self.voxel_deltas.entry(ckey).or_default();
        let grid = std::sync::Arc::make_mut(arc);
        for (idx_p, mat_p) in local_deltas {
            grid.set(idx_p, mat_p);
        }
    }

    /// Kirli LOD 0 chunk'larının alt halolarını onarıp `WorldWorkerPool`'a asenkron mesh için gönderir.
    pub(super) fn enqueue_dirty_chunks_async(&mut self, dirty_keys: &HashSet<(i32, i32, i32)>) {
        if dirty_keys.is_empty() {
            return;
        }
        let keys: Vec<(i32, i32, i32)> = dirty_keys.iter().copied().collect();
        for &(cx, cy, cz) in &keys {
            self.repair_seal_bottom_halo((cx, cy, cz));
            self.edited_chunks.insert((cx, cy, cz));
        }
        for &(cx, cy, cz) in &keys {
            if let Some(ch) = self.chunks.get(&(cx, cy, cz)).cloned() {
                self.enqueue_lod0_mesh((cx, cy, cz), ch);
            }
        }
    }

    /// Kirli chunk'ların alt halolarını onarır ve greedy-mesh üretimini paralel olarak çalıştırır.
    pub(super) fn mesh_dirty_chunks_parallel(
        &mut self,
        dirty_keys: &HashSet<(i32, i32, i32)>,
    ) -> Vec<(ChunkKey, [f32; 3], GreedyChunkMesh)> {
        if dirty_keys.is_empty() {
            return Vec::new();
        }
        let chunk_m = GREEDY_CHUNK_SIZE as f32 * MICRO_VOXEL_M;
        let keys: Vec<(i32, i32, i32)> = dirty_keys.iter().copied().collect();
        for &(cx, cy, cz) in &keys {
            self.repair_seal_bottom_halo((cx, cy, cz));
            self.edited_chunks.insert((cx, cy, cz));
        }
        let jobs: Vec<((i32, i32, i32), [f32; 3], &PaddedChunk)> = keys
            .iter()
            .filter_map(|&(cx, cy, cz)| {
                self.chunks.get(&(cx, cy, cz)).map(|ch| {
                    let origin = [
                        cx as f32 * chunk_m,
                        cy as f32 * chunk_m,
                        cz as f32 * chunk_m,
                    ];
                    ((cx, cy, cz), origin, ch)
                })
            })
            .collect();
        if jobs.len() >= 2 {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 4))
                .unwrap_or(2)
                .min(jobs.len());
            let batch = jobs.len().div_ceil(workers);
            let mut out = Vec::with_capacity(jobs.len());
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for slice in jobs.chunks(batch) {
                    handles.push(s.spawn(move || {
                        let mut local = Vec::with_capacity(slice.len());
                        for &((cx, cy, cz), origin, ch) in slice {
                            let mesh = greedy_mesh_chunk(ch, origin[1], MICRO_VOXEL_M);
                            local.push(((0u8, cx, cy, cz), origin, mesh));
                        }
                        local
                    }));
                }
                for h in handles {
                    if let Ok(local) = h.join() {
                        out.extend(local);
                    }
                }
            });
            out
        } else {
            jobs.into_iter()
                .map(|((cx, cy, cz), origin, ch)| {
                    let mesh = greedy_mesh_chunk(ch, origin[1], MICRO_VOXEL_M);
                    ((0u8, cx, cy, cz), origin, mesh)
                })
                .collect()
        }
    }
    /// Verilen dünya noktasında `radius_m` yarıçaplı gerçek bir küre oyuk açar ve etkilenen LOD 0 chunk'larını
    /// dikişsiz şekilde (komşu dolgu kabukları dahil) yeniden greedy-mesh eder.
    pub fn carve_sphere(&mut self, center: Vec3, radius_m: f32, can_carve_stone: bool) -> CarveResult {
        self.carve_sphere_f64(center.as_dvec3(), radius_m, can_carve_stone)
    }

    /// Yüksek gezegen koordinatlarında (`X = ±2.5M m`) `12.5 cm` hassasiyet kaybı olmadan (`f64`) küre oyuk açar.
    pub fn carve_sphere_f64(
        &mut self,
        center: DVec3,
        radius_m: f32,
        can_carve_stone: bool,
    ) -> CarveResult {
        self.carve_sphere_impl(center, radius_m, can_carve_stone, false)
    }

    /// Ana thread'i bloklamayan asenkron küre kazma: sadece voksel+halo+delta günceller,
    /// kopma kontrolünü `pending_detach_boxes` kuyruğuna ve mesh üretimini worker'a atar.
    pub fn carve_sphere_async_f64(
        &mut self,
        center: DVec3,
        radius_m: f32,
        can_carve_stone: bool,
    ) -> CarveResult {
        self.carve_sphere_impl(center, radius_m, can_carve_stone, true)
    }

    #[inline]
    pub fn is_unbreakable_material(m: u8) -> bool {
        m == material::MANTLE_CRUST
    }

    #[inline]
    pub fn is_hard_rock_material(m: u8) -> bool {
        matches!(
            m,
            material::STONE
                | material::MOSS_STONE
                | material::BASALT
                | material::DEEPSLATE
                | material::MANTLE_CRUST
                | material::RED_SANDSTONE
                | material::PACKED_ICE
                | material::ICE_CORE
                | material::CRYSTAL
                | material::PRISM
                | material::COAL_ORE
                | material::IRON_ORE
                | material::COPPER_ORE
                | material::GOLD_ORE
                | material::CRYSTAL_ORE
                | material::DRIPSTONE
        )
    }

    /// Ana thread'i bloklamadan bütçeli AABB kazma (2-nokta Alan Yıkma modu için).
    /// `cursor_vz` kaldığı Z kesitinden devam eder, `max_voxels` bütçesine ulaşınca durur.
    /// `(carve_result, finished)` döndürür.
    pub fn carve_aabb_filtered_step(
        &mut self,
        min_v: [i32; 3],
        max_v: [i32; 3],
        cursor_vz: &mut i32,
        max_voxels: usize,
        soft_only: bool,
        async_mode: bool,
    ) -> (CarveResult, bool) {
        let max_vox = max_voxels.max(1);
        let max_scanned = max_vox.saturating_mul(4).max(64);
        let mut scanned_voxels = 0usize;
        let vox_d = MICRO_VOXEL_M as f64;
        let cs = GREEDY_CHUNK_SIZE as i32;
        let min_vx = min_v[0].min(max_v[0]);
        let max_vx = min_v[0].max(max_v[0]);
        // Katman taşı (bedrock) tabanı korunur (`-128.0 m`).
        let min_vy = min_v[1].min(max_v[1]).max(crate::caves::MIN_EDITABLE_VOX_Y);
        let max_vy = min_v[1].max(max_v[1]);
        let min_vz = min_v[2].min(max_v[2]);
        let max_vz = min_v[2].max(max_v[2]);

        let mut start_vz = (*cursor_vz).max(min_vz);
        if min_vy > max_vy || start_vz > max_vz {
            return (
                CarveResult {
                    carved_voxels: 0,
                    dominant_material: material::AIR,
                    hit_hard_rock: false,
                    dirty_chunks: Vec::new(),
                    debris_samples: Vec::new(),
                    detached_voxels: Vec::new(),
                    detached_clusters: Vec::new(),
                },
                true,
            );
        }

        const MAX_AREA_DEBRIS_SAMPLES: usize = 24;
        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut halo_updates: HashMap<(i32, i32, i32), Vec<(u8, u8, u8)>> = HashMap::new();
        let mut mat_counts = [0usize; 64];
        let mut carved_voxels = 0usize;
        let mut carved_min = [i32::MAX; 3];
        let mut carved_max = [i32::MIN; 3];
        let mut hit_hard_rock = false;
        let mut debris_samples: Vec<([f32; 3], u8)> = Vec::with_capacity(MAX_AREA_DEBRIS_SAMPLES);
        let mut finished = true;

        'z_loop: for vz in start_vz..=max_vz {
            let cz = vz.div_euclid(cs);
            let lz = (vz - cz * cs) as usize;
            let wz = (vz as f64 + 0.5) * vox_d;
            let cx0 = min_vx.div_euclid(cs);
            let cx1 = max_vx.div_euclid(cs);
            let cy0 = min_vy.div_euclid(cs);
            let cy1 = max_vy.div_euclid(cs);

            for cy in cy0..=cy1 {
                let base_y = cy * cs;
                let ly0 = (min_vy - base_y).clamp(0, cs - 1) as usize;
                let ly1 = (max_vy - base_y).clamp(0, cs - 1) as usize;
                for cx in cx0..=cx1 {
                    let base_x = cx * cs;
                    let lx0 = (min_vx - base_x).clamp(0, cs - 1) as usize;
                    let lx1 = (max_vx - base_x).clamp(0, cs - 1) as usize;
                    if lx0 > lx1 || ly0 > ly1 {
                        continue;
                    }
                    let ckey = (cx, cy, cz);
                    let mut local_deltas: Vec<(u16, u8)> = Vec::new();
                    self.ensure_lod0_chunk_loaded(ckey);
                    if let Some(ch) = self.chunks.get_mut(&ckey) {
                        for ly in ly0..=ly1 {
                            let vy = base_y + ly as i32;
                            let wy = (vy as f64 + 0.5) * vox_d;
                            for lx in lx0..=lx1 {
                                scanned_voxels += 1;
                                let vx = base_x + lx as i32;
                                let m = ch.get(lx + 1, ly + 1, lz + 1);
                                if m == material::AIR
                                    || m == material::WATER
                                    || Self::is_unbreakable_material(m)
                                {
                                    continue;
                                }
                                if soft_only && Self::is_hard_rock_material(m) {
                                    hit_hard_rock = true;
                                    continue;
                                }
                                ch.set(lx + 1, ly + 1, lz + 1, material::AIR);
                                local_deltas.push((Self::pack_local_idx(lx, ly, lz), material::AIR));
                                let wx = (vx as f64 + 0.5) * vox_d;
                                if debris_samples.len() < MAX_AREA_DEBRIS_SAMPLES {
                                    debris_samples.push(([wx as f32, wy as f32, wz as f32], m));
                                } else {
                                    let h = ((vx as u64).wrapping_mul(73856093)
                                        ^ (vy as u64).wrapping_mul(19349663)
                                        ^ (vz as u64).wrapping_mul(83492791))
                                        % (carved_voxels as u64 + 1);
                                    if (h as usize) < MAX_AREA_DEBRIS_SAMPLES {
                                        debris_samples[h as usize] =
                                            ([wx as f32, wy as f32, wz as f32], m);
                                    }
                                }
                                carved_voxels += 1;
                                carved_min[0] = carved_min[0].min(vx);
                                carved_min[1] = carved_min[1].min(vy);
                                carved_min[2] = carved_min[2].min(vz);
                                carved_max[0] = carved_max[0].max(vx);
                                carved_max[1] = carved_max[1].max(vy);
                                carved_max[2] = carved_max[2].max(vz);
                                if (m as usize) < mat_counts.len() {
                                    mat_counts[m as usize] += 1;
                                }
                                Self::queue_boundary_halo_updates(&mut halo_updates, ckey, lx, ly, lz);
                            }
                        }
                    }
                    if !local_deltas.is_empty() {
                        dirty_keys.insert(ckey);
                        self.flush_chunk_deltas(ckey, local_deltas);
                    }
                }
            }
            start_vz = vz + 1;
            if (carved_voxels >= max_vox || scanned_voxels >= max_scanned) && start_vz <= max_vz {
                finished = false;
                break 'z_loop;
            }
        }
        *cursor_vz = start_vz;

        self.flush_halo_updates(halo_updates, material::AIR, true, &mut dirty_keys);

        let mut dominant_material = material::DIRT;
        let mut best_cnt = 0usize;
        for (m, &cnt) in mat_counts.iter().enumerate() {
            if m != material::AIR as usize && cnt > best_cnt {
                best_cnt = cnt;
                dominant_material = m as u8;
            }
        }

        let (detached_voxels, detached_clusters, dirty_chunks) = if async_mode {
            if carved_voxels > 0 {
                self.pending_detach_boxes.push_back((carved_min, carved_max));
            }
            self.enqueue_dirty_chunks_async(&dirty_keys);
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            let (dv, dc) = if carved_voxels > 0 {
                self.detach_floating_clusters(carved_min, carved_max, &mut dirty_keys)
            } else {
                (Vec::new(), Vec::new())
            };
            let dchunks = self.mesh_dirty_chunks_parallel(&dirty_keys);
            (dv, dc, dchunks)
        };

        (
            CarveResult {
                carved_voxels,
                dominant_material,
                hit_hard_rock,
                dirty_chunks,
                debris_samples,
                detached_voxels,
                detached_clusters,
            },
            finished,
        )
    }

    fn carve_sphere_impl(
        &mut self,
        center: DVec3,
        radius_m: f32,
        can_carve_stone: bool,
        async_mode: bool,
    ) -> CarveResult {
        let r = radius_m.clamp(0.03125, 2.60) as f64;
        let vox_d = MICRO_VOXEL_M as f64;
        let inv_vox_d = 1.0 / vox_d;
        let single_vox = r <= vox_d * 0.55;
        let r_vox = if single_vox { 0 } else { (r * inv_vox_d).ceil() as i32 };
        let cvx = (center.x * inv_vox_d).floor() as i32;
        let cvy = (center.y * inv_vox_d).floor() as i32;
        let cvz = (center.z * inv_vox_d).floor() as i32;
        let r2 = r * r;
        let cs = GREEDY_CHUNK_SIZE as i32;

        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut halo_updates: HashMap<(i32, i32, i32), Vec<(u8, u8, u8)>> = HashMap::new();
        let mut mat_counts = [0usize; 64];
        let mut carved_voxels = 0usize;
        let mut carved_min = [i32::MAX; 3];
        let mut carved_max = [i32::MIN; 3];
        let mut hit_hard_rock = false;
        const MAX_DEBRIS_SAMPLES: usize = 28;
        let mut debris_samples: Vec<([f32; 3], u8)> = Vec::with_capacity(MAX_DEBRIS_SAMPLES);

        let is_hard_rock = Self::is_hard_rock_material;

        let min_vx = cvx - r_vox;
        let max_vx = cvx + r_vox;
        // Katman taşı (bedrock) tabanı (`-128.0 m`): boşluğa düşmeyi önlemek için kazılamaz
        let min_vy = (cvy - r_vox).max(crate::caves::MIN_EDITABLE_VOX_Y);
        let max_vy = cvy + r_vox;
        let min_vz = cvz - r_vox;
        let max_vz = cvz + r_vox;

        if min_vy <= max_vy {
            let cx0 = min_vx.div_euclid(cs);
            let cx1 = max_vx.div_euclid(cs);
            let cy0 = min_vy.div_euclid(cs);
            let cy1 = max_vy.div_euclid(cs);
            let cz0 = min_vz.div_euclid(cs);
            let cz1 = max_vz.div_euclid(cs);

            for cz in cz0..=cz1 {
                for cy in cy0..=cy1 {
                    for cx in cx0..=cx1 {
                        let base_x = cx * cs;
                        let base_y = cy * cs;
                        let base_z = cz * cs;
                        let lx0 = (min_vx - base_x).clamp(0, cs - 1) as usize;
                        let lx1 = (max_vx - base_x).clamp(0, cs - 1) as usize;
                        let ly0 = (min_vy - base_y).clamp(0, cs - 1) as usize;
                        let ly1 = (max_vy - base_y).clamp(0, cs - 1) as usize;
                        let lz0 = (min_vz - base_z).clamp(0, cs - 1) as usize;
                        let lz1 = (max_vz - base_z).clamp(0, cs - 1) as usize;
                        if lx0 > lx1 || ly0 > ly1 || lz0 > lz1 {
                            continue;
                        }
                        if !single_vox {
                            let near_vx = ((center.x * inv_vox_d - 0.5).round() as i32)
                                .clamp(base_x + lx0 as i32, base_x + lx1 as i32);
                            let near_vy = ((center.y * inv_vox_d - 0.5).round() as i32)
                                .clamp(base_y + ly0 as i32, base_y + ly1 as i32);
                            let near_vz = ((center.z * inv_vox_d - 0.5).round() as i32)
                                .clamp(base_z + lz0 as i32, base_z + lz1 as i32);
                            let ndx = (near_vx as f64 + 0.5) * vox_d - center.x;
                            let ndy = (near_vy as f64 + 0.5) * vox_d - center.y;
                            let ndz = (near_vz as f64 + 0.5) * vox_d - center.z;
                            if ndx * ndx + ndy * ndy + ndz * ndz > r2 {
                                continue;
                            }
                        }

                        let ckey = (cx, cy, cz);
                        let mut local_deltas: Vec<(u16, u8)> = Vec::new();
                        self.ensure_lod0_chunk_loaded(ckey);
                        if let Some(ch) = self.chunks.get_mut(&ckey) {
                            for lz in lz0..=lz1 {
                                let vz = base_z + lz as i32;
                                let wz = (vz as f64 + 0.5) * vox_d;
                                let dz2 = (wz - center.z).powi(2);
                                if !single_vox && dz2 > r2 {
                                    continue;
                                }
                                for ly in ly0..=ly1 {
                                    let vy = base_y + ly as i32;
                                    let wy = (vy as f64 + 0.5) * vox_d;
                                    let dyz2 = dz2 + (wy - center.y).powi(2);
                                    if !single_vox && dyz2 > r2 {
                                        continue;
                                    }
                                    for lx in lx0..=lx1 {
                                        let vx = base_x + lx as i32;
                                        let wx = (vx as f64 + 0.5) * vox_d;
                                        let dist2 = dyz2 + (wx - center.x).powi(2);
                                        if !single_vox && dist2 > r2 {
                                            continue;
                                        }
                                        let m = ch.get(lx + 1, ly + 1, lz + 1);
                                        if m == material::AIR
                                            || m == material::WATER
                                            || Self::is_unbreakable_material(m)
                                        {
                                            continue;
                                        }
                                        if is_hard_rock(m) && !can_carve_stone {
                                            hit_hard_rock = true;
                                            continue;
                                        }
                                        ch.set(lx + 1, ly + 1, lz + 1, material::AIR);
                                        local_deltas.push((
                                            Self::pack_local_idx(lx, ly, lz),
                                            material::AIR,
                                        ));
                                        // Orantılı rezervuar örnekleme: kırılan hacmin gerçek malzeme dağılımını birebir yansıtır
                                        if debris_samples.len() < MAX_DEBRIS_SAMPLES {
                                            debris_samples
                                                .push(([wx as f32, wy as f32, wz as f32], m));
                                        } else {
                                            let h = ((vx as u64).wrapping_mul(73856093)
                                                ^ (vy as u64).wrapping_mul(19349663)
                                                ^ (vz as u64).wrapping_mul(83492791))
                                                % (carved_voxels as u64 + 1);
                                            if (h as usize) < MAX_DEBRIS_SAMPLES {
                                                debris_samples[h as usize] =
                                                    ([wx as f32, wy as f32, wz as f32], m);
                                            }
                                        }
                                        carved_voxels += 1;
                                        carved_min[0] = carved_min[0].min(vx);
                                        carved_min[1] = carved_min[1].min(vy);
                                        carved_min[2] = carved_min[2].min(vz);
                                        carved_max[0] = carved_max[0].max(vx);
                                        carved_max[1] = carved_max[1].max(vy);
                                        carved_max[2] = carved_max[2].max(vz);
                                        if (m as usize) < mat_counts.len() {
                                            mat_counts[m as usize] += 1;
                                        }
                                        Self::queue_boundary_halo_updates(
                                            &mut halo_updates,
                                            ckey,
                                            lx,
                                            ly,
                                            lz,
                                        );
                                    }
                                }
                            }
                        }
                        if !local_deltas.is_empty() {
                            dirty_keys.insert(ckey);
                            self.flush_chunk_deltas(ckey, local_deltas);
                        }
                    }
                }
            }
        }

        // Komşu chunk'ların 1-voksellik dolgu kabuğunu güncelle (dikişsiz sınırlar!)
        self.flush_halo_updates(halo_updates, material::AIR, true, &mut dirty_keys);

        let mut dominant_material = material::GRASS;
        let mut best_cnt = 0usize;
        for (m, &cnt) in mat_counts.iter().enumerate() {
            if m != material::AIR as usize && cnt > best_cnt {
                best_cnt = cnt;
                dominant_material = m as u8;
            }
        }

        let (detached_voxels, detached_clusters, dirty_chunks) = if async_mode {
            if carved_voxels > 0 {
                self.pending_detach_boxes.push_back((carved_min, carved_max));
            }
            self.enqueue_dirty_chunks_async(&dirty_keys);
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            let (dv, dc) = if carved_voxels > 0 {
                self.detach_floating_clusters(carved_min, carved_max, &mut dirty_keys)
            } else {
                (Vec::new(), Vec::new())
            };
            let dchunks = self.mesh_dirty_chunks_parallel(&dirty_keys);
            (dv, dc, dchunks)
        };

        CarveResult {
            carved_voxels,
            dominant_material,
            hit_hard_rock,
            dirty_chunks,
            debris_samples,
            detached_voxels,
            detached_clusters,
        }
    }


    /// Belirtilen merkezde `size_m × size_m × size_m` eksen-hizalı küp oyuk açar (varsayılan 1.0 m, 0.125..4.0 m).
    pub fn carve_box_f64(
        &mut self,
        center: DVec3,
        size_m: f32,
        can_carve_stone: bool,
    ) -> CarveResult {
        self.carve_box_impl(center, size_m, can_carve_stone, false)
    }

    /// Ana thread'i bloklamayan asenkron küp kazma.
    pub fn carve_box_async_f64(
        &mut self,
        center: DVec3,
        size_m: f32,
        can_carve_stone: bool,
    ) -> CarveResult {
        self.carve_box_impl(center, size_m, can_carve_stone, true)
    }

    fn carve_box_impl(
        &mut self,
        center: DVec3,
        size_m: f32,
        can_carve_stone: bool,
        async_mode: bool,
    ) -> CarveResult {
        let half = (size_m.clamp(0.0625, 5.0) * 0.5) as f64;
        let vox_d = MICRO_VOXEL_M as f64;
        let inv_vox_d = 1.0 / vox_d;
        let single_vox = size_m <= MICRO_VOXEL_M * 1.1;
        let (min_vx, max_vx, min_vy, max_vy, min_vz, max_vz) = if single_vox {
            let cx = (center.x * inv_vox_d).floor() as i32;
            let cy = (center.y * inv_vox_d).floor() as i32;
            let cz = (center.z * inv_vox_d).floor() as i32;
            (cx, cx, cy, cy, cz, cz)
        } else {
            (
                ((center.x - half) * inv_vox_d).floor() as i32,
                ((center.x + half) * inv_vox_d).floor() as i32,
                ((center.y - half) * inv_vox_d).floor() as i32,
                ((center.y + half) * inv_vox_d).floor() as i32,
                ((center.z - half) * inv_vox_d).floor() as i32,
                ((center.z + half) * inv_vox_d).floor() as i32,
            )
        };
        let cs = GREEDY_CHUNK_SIZE as i32;

        let mut dirty_keys: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut halo_updates: HashMap<(i32, i32, i32), Vec<(u8, u8, u8)>> = HashMap::new();
        let mut mat_counts = [0usize; 64];
        let mut carved_voxels = 0usize;
        let mut carved_min = [i32::MAX; 3];
        let mut carved_max = [i32::MIN; 3];
        let mut hit_hard_rock = false;
        const MAX_DEBRIS_SAMPLES: usize = 28;
        let mut debris_samples: Vec<([f32; 3], u8)> = Vec::with_capacity(MAX_DEBRIS_SAMPLES);

        let is_hard_rock = Self::is_hard_rock_material;

        let min_vy_c = min_vy.max(crate::caves::MIN_EDITABLE_VOX_Y);
        if min_vy_c <= max_vy {
            let cx0 = min_vx.div_euclid(cs);
            let cx1 = max_vx.div_euclid(cs);
            let cy0 = min_vy_c.div_euclid(cs);
            let cy1 = max_vy.div_euclid(cs);
            let cz0 = min_vz.div_euclid(cs);
            let cz1 = max_vz.div_euclid(cs);

            for cz in cz0..=cz1 {
                for cy in cy0..=cy1 {
                    for cx in cx0..=cx1 {
                        let base_x = cx * cs;
                        let base_y = cy * cs;
                        let base_z = cz * cs;
                        let lx0 = (min_vx - base_x).clamp(0, cs - 1) as usize;
                        let lx1 = (max_vx - base_x).clamp(0, cs - 1) as usize;
                        let ly0 = (min_vy_c - base_y).clamp(0, cs - 1) as usize;
                        let ly1 = (max_vy - base_y).clamp(0, cs - 1) as usize;
                        let lz0 = (min_vz - base_z).clamp(0, cs - 1) as usize;
                        let lz1 = (max_vz - base_z).clamp(0, cs - 1) as usize;
                        if lx0 > lx1 || ly0 > ly1 || lz0 > lz1 {
                            continue;
                        }

                        let ckey = (cx, cy, cz);
                        let mut local_deltas: Vec<(u16, u8)> = Vec::new();
                        self.ensure_lod0_chunk_loaded(ckey);
                        if let Some(ch) = self.chunks.get_mut(&ckey) {
                            for lz in lz0..=lz1 {
                                let vz = base_z + lz as i32;
                                let wz = (vz as f64 + 0.5) * vox_d;
                                if !single_vox && (wz - center.z).abs() > half {
                                    continue;
                                }
                                for ly in ly0..=ly1 {
                                    let vy = base_y + ly as i32;
                                    let wy = (vy as f64 + 0.5) * vox_d;
                                    if !single_vox && (wy - center.y).abs() > half {
                                        continue;
                                    }
                                    for lx in lx0..=lx1 {
                                        let vx = base_x + lx as i32;
                                        let wx = (vx as f64 + 0.5) * vox_d;
                                        if !single_vox && (wx - center.x).abs() > half {
                                            continue;
                                        }
                                        let m = ch.get(lx + 1, ly + 1, lz + 1);
                                        if m == material::AIR
                                            || m == material::WATER
                                            || Self::is_unbreakable_material(m)
                                        {
                                            continue;
                                        }
                                        if is_hard_rock(m) && !can_carve_stone {
                                            hit_hard_rock = true;
                                            continue;
                                        }
                                        ch.set(lx + 1, ly + 1, lz + 1, material::AIR);
                                        local_deltas.push((
                                            Self::pack_local_idx(lx, ly, lz),
                                            material::AIR,
                                        ));
                                        // Orantılı rezervuar örnekleme: kırılan hacmin gerçek malzeme dağılımını birebir yansıtır
                                        if debris_samples.len() < MAX_DEBRIS_SAMPLES {
                                            debris_samples
                                                .push(([wx as f32, wy as f32, wz as f32], m));
                                        } else {
                                            let h = ((vx as u64).wrapping_mul(73856093)
                                                ^ (vy as u64).wrapping_mul(19349663)
                                                ^ (vz as u64).wrapping_mul(83492791))
                                                % (carved_voxels as u64 + 1);
                                            if (h as usize) < MAX_DEBRIS_SAMPLES {
                                                debris_samples[h as usize] =
                                                    ([wx as f32, wy as f32, wz as f32], m);
                                            }
                                        }
                                        carved_voxels += 1;
                                        carved_min[0] = carved_min[0].min(vx);
                                        carved_min[1] = carved_min[1].min(vy);
                                        carved_min[2] = carved_min[2].min(vz);
                                        carved_max[0] = carved_max[0].max(vx);
                                        carved_max[1] = carved_max[1].max(vy);
                                        carved_max[2] = carved_max[2].max(vz);
                                        if (m as usize) < mat_counts.len() {
                                            mat_counts[m as usize] += 1;
                                        }
                                        Self::queue_boundary_halo_updates(
                                            &mut halo_updates,
                                            ckey,
                                            lx,
                                            ly,
                                            lz,
                                        );
                                    }
                                }
                            }
                        }
                        if !local_deltas.is_empty() {
                            dirty_keys.insert(ckey);
                            self.flush_chunk_deltas(ckey, local_deltas);
                        }
                    }
                }
            }
        }

        self.flush_halo_updates(halo_updates, material::AIR, true, &mut dirty_keys);

        let mut dominant_material = material::GRASS;
        let mut best_cnt = 0usize;
        for (m, &cnt) in mat_counts.iter().enumerate() {
            if m != material::AIR as usize && cnt > best_cnt {
                best_cnt = cnt;
                dominant_material = m as u8;
            }
        }

        let (detached_voxels, detached_clusters, dirty_chunks) = if async_mode {
            if carved_voxels > 0 {
                self.pending_detach_boxes.push_back((carved_min, carved_max));
            }
            self.enqueue_dirty_chunks_async(&dirty_keys);
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            let (dv, dc) = if carved_voxels > 0 {
                self.detach_floating_clusters(carved_min, carved_max, &mut dirty_keys)
            } else {
                (Vec::new(), Vec::new())
            };
            let dchunks = self.mesh_dirty_chunks_parallel(&dirty_keys);
            (dv, dc, dchunks)
        };

        CarveResult {
            carved_voxels,
            dominant_material,
            hit_hard_rock,
            dirty_chunks,
            debris_samples,
            detached_voxels,
            detached_clusters,
        }
    }

    /// Ağaç gövdesini yatay testere/balta kesiği gibi (ince dikey `2*half_y` şerit, yatay `half_xz` derinlik)
    /// yalnızca odun/yaprak voksellerinden oyar.
    pub fn carve_horizontal_cut(
        &mut self,
        center: Vec3,
        half_xz: f32,
        half_y: f32,
    ) -> CarveResult {
        let inv_vox = 1.0 / MICRO_VOXEL_M;
        let min_vx = ((center.x - half_xz) * inv_vox).floor() as i32;
        let max_vx = ((center.x + half_xz) * inv_vox).ceil() as i32;
        let min_vy = ((center.y - half_y) * inv_vox).floor() as i32;
        let max_vy = ((center.y + half_y) * inv_vox).ceil() as i32;
        let min_vz = ((center.z - half_xz) * inv_vox).floor() as i32;
        let max_vz = ((center.z + half_xz) * inv_vox).ceil() as i32;
        let r2 = half_xz * half_xz;

        let mut dirty_keys: std::collections::HashSet<(i32, i32, i32)> =
            std::collections::HashSet::new();
        let mut mat_counts = [0usize; 64];
        let mut carved_voxels = 0usize;

        for vz in min_vz..=max_vz {
            let dz = (vz as f32 + 0.5) * MICRO_VOXEL_M - center.z;
            for vx in min_vx..=max_vx {
                let dx = (vx as f32 + 0.5) * MICRO_VOXEL_M - center.x;
                if dx * dx + dz * dz > r2 {
                    continue;
                }
                for vy in min_vy..=max_vy {
                    let dy = ((vy as f32 + 0.5) * MICRO_VOXEL_M - center.y).abs();
                    if dy > half_y {
                        continue;
                    }
                    let m = self.get_voxel(vx, vy, vz);
                    let is_tree_mat = matches!(
                        m,
                        material::WOOD
                            | material::BIRCH_WOOD
                            | material::LEAVES
                            | material::BIRCH_LEAVES
                            | material::AUTUMN_LEAVES
                            | material::CHERRY_LEAVES
                    );
                    if !is_tree_mat {
                        continue;
                    }
                    if self.set_voxel_and_padding(vx, vy, vz, material::AIR, false, &mut dirty_keys)
                    {
                        if (m as usize) < mat_counts.len() {
                            mat_counts[m as usize] += 1;
                        }
                        carved_voxels += 1;
                    }
                }
            }
        }

        let mut dominant_material = material::WOOD;
        let mut best_cnt = 0usize;
        for (m, &cnt) in mat_counts.iter().enumerate() {
            if m != material::AIR as usize && cnt > best_cnt {
                best_cnt = cnt;
                dominant_material = m as u8;
            }
        }

        let dirty_chunks = if self.worker_pool.is_some() {
            self.enqueue_dirty_chunks_async(&dirty_keys);
            Vec::new()
        } else {
            self.mesh_dirty_chunks_parallel(&dirty_keys)
        };

        CarveResult {
            carved_voxels,
            dominant_material,
            hit_hard_rock: false,
            dirty_chunks,
            debris_samples: Vec::new(),
            detached_voxels: Vec::new(),
            detached_clusters: Vec::new(),
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hard_rock_alignment_with_shovel_materials() {
        assert!(EditableMicroWorld::is_hard_rock_material(material::STONE));
        assert!(EditableMicroWorld::is_hard_rock_material(material::BASALT));
        assert!(EditableMicroWorld::is_hard_rock_material(material::IRON_ORE));
        assert!(EditableMicroWorld::is_hard_rock_material(material::COAL_ORE));
        assert!(EditableMicroWorld::is_hard_rock_material(material::RED_SANDSTONE));
        // Kürek yumuşak zemin malzemeleri sert kaya sayılmamalı (#16).
        assert!(!EditableMicroWorld::is_hard_rock_material(material::DIRT));
        assert!(!EditableMicroWorld::is_hard_rock_material(material::GRASS));
        assert!(!EditableMicroWorld::is_hard_rock_material(material::SAND));
        assert!(!EditableMicroWorld::is_hard_rock_material(material::WET_GRAVEL));
        assert!(!EditableMicroWorld::is_hard_rock_material(material::VOLCANIC_SAND));
        assert!(!EditableMicroWorld::is_hard_rock_material(material::SNOW));
    }

    #[test]
    fn test_carve_aabb_filtered_step_soft_only_and_budget() {
        let mut world = EditableMicroWorld::new_from_chunks(12345, HashMap::new());
        // 4x2x4 mixed slab: Y=2 is STONE, Y=3 is DIRT
        for vz in 0..4 {
            for vx in 0..4 {
                let mut dk = HashSet::new();
                world.set_voxel_and_padding(vx, 2, vz, material::STONE, true, &mut dk);
                world.set_voxel_and_padding(vx, 3, vz, material::DIRT, true, &mut dk);
            }
        }
        let mut cursor_vz = 0;
        let (r1, done1) = world.carve_aabb_filtered_step(
            [0, 2, 0],
            [3, 3, 3],
            &mut cursor_vz,
            4,
            true,
            false,
        );
        assert!(!done1);
        assert!(r1.hit_hard_rock);
        assert_eq!(r1.carved_voxels, 4);
        assert_eq!(world.get_voxel(0, 2, 0), material::STONE);
        assert_eq!(world.get_voxel(0, 3, 0), material::AIR);

        let mut total = r1.carved_voxels;
        let mut steps = 0;
        while steps < 10 {
            let (r, done) = world.carve_aabb_filtered_step(
                [0, 2, 0],
                [3, 3, 3],
                &mut cursor_vz,
                4,
                true,
                false,
            );
            total += r.carved_voxels;
            steps += 1;
            if done {
                break;
            }
        }
        assert_eq!(total, 16);
        for vz in 0..4 {
            for vx in 0..4 {
                assert_eq!(world.get_voxel(vx, 2, vz), material::STONE);
                assert_eq!(world.get_voxel(vx, 3, vz), material::AIR);
            }
        }
    }
}
