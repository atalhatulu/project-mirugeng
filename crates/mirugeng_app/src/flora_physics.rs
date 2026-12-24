//! Ağaç, doğa objesi (kaya, taş, kütük, mantar, kaktüs) ve bitkiler için ışın testi +
//! fiziksel `DetachedCluster` (Gravity Gun & yıkım/devrilme) dönüştürücü modülü.

use glam::{DVec3, Vec3};
use mirugeng_render::flora::{
    FloraInstance, PROP_LOG_VARIANTS, PROP_ROCK_VARIANTS, SPECIES_BOULDER, SPECIES_BUSH,
    SPECIES_CORAL, SPECIES_FLOWER, SPECIES_GRASS, SPECIES_KELP, SPECIES_OAK, SPECIES_PINE,
    SPECIES_PROP_BASE, SPECIES_PROP_CACTUS_BASE, SPECIES_PROP_LOG_BASE, SPECIES_PROP_MUSHROOM_BASE,
    SPECIES_PROP_ROCK_BASE, SPECIES_TREE_BASE, SPECIES_TULIP_CLUSTER, TREE_KIND_COUNT,
    TREE_LOD_COUNT,
};
use mirugeng_voxel::editable_world::{
    build_cluster_sub_meshes, normalize_cluster_voxels, DetachedCluster,
};
use mirugeng_voxel::{material, MICRO_VOXEL_M};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloraHitKind {
    Tree(usize),
    Prop(usize),
    Plant(usize),
}

pub(crate) struct FloraRaycastHit {
    pub pos: DVec3,
    pub normal: Vec3,
    pub kind: FloraHitKind,
    pub inst_idx: usize,
    pub t: f64,
}

/// Dikili ağaç ve sağlam doğa propları için hafif, uzamsal ızgaralı statik çarpışma katmanı.
/// GPU atlas örneklerini fiziksel gövdeye çevirmeden oyuncunun ağaç/kaya/kütük içinden
/// geçmesini engeller; ağaç kesilince ilgili kayıt ızgaradan çıkarılır.
#[derive(Clone, Copy, Debug)]
enum StaticColliderShape {
    VerticalCylinder { radius: f32, height: f32 },
    HorizontalLog { half_len: f32, radius: f32, axis_x: f32, axis_z: f32 },
}

#[derive(Clone, Copy, Debug)]
struct StaticFloraCollider {
    shape: StaticColliderShape,
    base_pos: [f32; 3],
    y_off: f32,
    alive: bool,
}

#[derive(Default)]
pub(crate) struct StaticFloraColliders {
    cell_size_m: f32,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    items: Vec<StaticFloraCollider>,
}

impl StaticFloraColliders {
    pub(crate) fn new() -> Self {
        Self {
            cell_size_m: 8.0,
            cells: std::collections::HashMap::new(),
            items: Vec::new(),
        }
    }

    fn push_collider(&mut self, c: StaticFloraCollider, max_radius: f32) {
        let idx = self.items.len() as u32;
        let cell = self.cell_size_m.max(1.0);
        let x0 = ((c.base_pos[0] - max_radius) / cell).floor() as i32;
        let x1 = ((c.base_pos[0] + max_radius) / cell).floor() as i32;
        let z0 = ((c.base_pos[2] - max_radius) / cell).floor() as i32;
        let z1 = ((c.base_pos[2] + max_radius) / cell).floor() as i32;
        for gz in z0..=z1 {
            for gx in x0..=x1 {
                self.cells.entry((gx, gz)).or_default().push(idx);
            }
        }
        self.items.push(c);
    }

    /// Statik flora listelerinden çarpışma ızgarasını baştan kurar.
    pub(crate) fn rebuild(&mut self, lists: &[Vec<FloraInstance>]) {
        self.cells.clear();
        self.items.clear();
        // 1) Ağaç gövdeleri (her varyasyonun yalnızca LOD0 listesi tüm ağaçları içerir)
        for variants in 0..TREE_KIND_COUNT {
            let slot = SPECIES_TREE_BASE + variants * TREE_LOD_COUNT;
            let Some(list) = lists.get(slot) else {
                continue;
            };
            for inst in list {
                let (radius, height) =
                    crate::space_trees::tree_collider_dims(variants, inst.pos_scale[3]);
                self.push_collider(
                    StaticFloraCollider {
                        shape: StaticColliderShape::VerticalCylinder { radius, height },
                        base_pos: [inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]],
                        y_off: 0.0,
                        alive: true,
                    },
                    radius,
                );
            }
        }
        // 2) Eski taş harabe/sunak (slot 45) ve taş sınır anıtı (slot 46)
        for (vi, base_r, base_h) in [(0usize, 0.95f32, 2.50f32), (1usize, 0.68f32, 2.20f32)] {
            let slot = SPECIES_PROP_CACTUS_BASE + vi;
            let Some(list) = lists.get(slot) else {
                continue;
            };
            for inst in list {
                let sc = inst.pos_scale[3].clamp(0.45, 2.8);
                let radius = base_r * sc;
                let height = base_h * sc;
                self.push_collider(
                    StaticFloraCollider {
                        shape: StaticColliderShape::VerticalCylinder { radius, height },
                        base_pos: [inst.pos_scale[0], inst.pos_scale[1] - 0.125, inst.pos_scale[2]],
                        y_off: 0.0,
                        alive: true,
                    },
                    radius,
                );
            }
        }
        // 3) Kayalar (dikey silindir yaklaşımı)
        for vi in 0..PROP_ROCK_VARIANTS {
            let slot = SPECIES_PROP_ROCK_BASE + vi;
            let Some(list) = lists.get(slot) else {
                continue;
            };
            for inst in list {
                let sc = inst.pos_scale[3].clamp(0.45, 2.8);
                let radius = 0.58 * sc;
                let height = 1.12 * sc;
                self.push_collider(
                    StaticFloraCollider {
                        shape: StaticColliderShape::VerticalCylinder { radius, height },
                        base_pos: [inst.pos_scale[0], inst.pos_scale[1] - 0.125, inst.pos_scale[2]],
                        y_off: 0.0,
                        alive: true,
                    },
                    radius,
                );
            }
        }
        // 4) Devrik kütükler (vi == 0: yatay silindir, half_len = 1.625 m) ve dikili kök kütükleri (vi == 1: dikey silindir)
        for vi in 0..PROP_LOG_VARIANTS {
            let slot = SPECIES_PROP_LOG_BASE + vi;
            let Some(list) = lists.get(slot) else {
                continue;
            };
            for inst in list {
                let sc = inst.pos_scale[3].clamp(0.45, 2.8);
                if vi == 0 {
                    let yaw = inst.rot_color[0];
                    let (sy, cy) = yaw.sin_cos();
                    let half_len = 1.60 * sc;
                    let radius = 0.27 * sc + 0.04;
                    self.push_collider(
                        StaticFloraCollider {
                            shape: StaticColliderShape::HorizontalLog {
                                half_len,
                                radius,
                                axis_x: cy,
                                axis_z: sy,
                            },
                            base_pos: [inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]],
                            y_off: 0.25 * sc,
                            alive: true,
                        },
                        half_len + radius,
                    );
                } else {
                    let radius = 0.42 * sc;
                    let height = 0.72 * sc;
                    self.push_collider(
                        StaticFloraCollider {
                            shape: StaticColliderShape::VerticalCylinder { radius, height },
                            base_pos: [inst.pos_scale[0], inst.pos_scale[1] - 0.125, inst.pos_scale[2]],
                            y_off: 0.0,
                            alive: true,
                        },
                        radius,
                    );
                }
            }
        }
    }

    /// Belirtilen konumdaki statik çarpışmayı kaldırır (ağaç kesildi/koparıldı veya prop söküldü).
    pub(crate) fn remove_at(&mut self, pos_scale: [f32; 4]) {
        let cell = self.cell_size_m.max(1.0);
        let gx = (pos_scale[0] / cell).floor() as i32;
        let gz = (pos_scale[2] / cell).floor() as i32;
        let Some(list) = self.cells.get(&(gx, gz)) else {
            return;
        };
        for &idx in list {
            let Some(item) = self.items.get_mut(idx as usize) else {
                continue;
            };
            if !item.alive {
                continue;
            }
            let dx = item.base_pos[0] - pos_scale[0];
            let dz = item.base_pos[2] - pos_scale[2];
            if dx * dx + dz * dz < 0.20 * 0.20 {
                item.alive = false;
                return;
            }
        }
    }

    /// Verilen dünya noktası statik ağaç gövdesi / kaya / kütük içinde mi?
    pub(crate) fn is_solid_point(&self, p: DVec3) -> bool {
        let cell = self.cell_size_m.max(1.0) as f64;
        let gx = (p.x / cell).floor() as i32;
        let gz = (p.z / cell).floor() as i32;
        let Some(list) = self.cells.get(&(gx, gz)) else {
            return false;
        };
        let pv = p.as_vec3();
        let px = pv.x;
        let py = pv.y;
        let pz = pv.z;
        for &idx in list {
            let Some(item) = self.items.get(idx as usize) else {
                continue;
            };
            if !item.alive {
                continue;
            }
            let base_y = item.base_pos[1];
            if py < base_y - 0.15 || py > base_y + 22.0 * 1.8 {
                continue;
            }
            match item.shape {
                StaticColliderShape::VerticalCylinder { radius, height } => {
                    let dx = px - item.base_pos[0];
                    let dz = pz - item.base_pos[2];
                    if dx * dx + dz * dz <= radius * radius
                        && py >= base_y - 0.15
                        && py <= base_y + height
                    {
                        return true;
                    }
                }
                StaticColliderShape::HorizontalLog {
                    half_len,
                    radius,
                    axis_x,
                    axis_z,
                } => {
                    let dx = px - item.base_pos[0];
                    let dz = pz - item.base_pos[2];
                    let dy = py - (base_y + item.y_off);
                    let along = dx * axis_x + dz * axis_z;
                    if along.abs() <= half_len {
                        let perp = dx * axis_z - dz * axis_x;
                        if perp * perp + dy * dy <= radius * radius {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// Ham yerel mikro-voksel listesinden (`([u16; 3], u8)`) çoklu alt-chunk destekli `DetachedCluster` üretir.
pub(crate) fn build_cluster_from_voxels(
    origin_guess: Vec3,
    mut voxels: Vec<([u16; 3], u8)>,
    dominant_material: u8,
) -> Option<DetachedCluster> {
    if voxels.is_empty() {
        return None;
    }
    let (origin, size_m) = normalize_cluster_voxels(origin_guess, &mut voxels);
    let sub_chunks = build_cluster_sub_meshes(&voxels, origin.y);
    if sub_chunks.is_empty() {
        return None;
    }
    let voxel_count = voxels.len();
    let stride = (voxel_count / 56).max(1);
    let mut sample_offsets = Vec::with_capacity(64);
    for ([lx, ly, lz], mat) in voxels.iter().step_by(stride) {
        sample_offsets.push((
            [
                (*lx as f32 + 0.5) * MICRO_VOXEL_M,
                (*ly as f32 + 0.5) * MICRO_VOXEL_M,
                (*lz as f32 + 0.5) * MICRO_VOXEL_M,
            ],
            *mat,
        ));
    }
    let span_m = size_m.x.max(size_m.y).max(size_m.z);
    Some(DetachedCluster {
        origin: origin.to_array(),
        size_m: size_m.to_array(),
        span_m,
        voxel_count,
        dominant_material,
        sub_chunks,
        voxels,
        sample_offsets,
    })
}

/// Ağaç, doğa objesi (kaya/taş/kütük/mantar/kaktüs) ve bitkiler üzerinde en yakın ışın isabetini bulur.
pub(crate) fn raycast_flora(
    flora_lists: &[Vec<FloraInstance>],
    eye: DVec3,
    fwd: DVec3,
    max_dist: f64,
) -> Option<FloraRaycastHit> {
    let mut best_t = max_dist + 1.0;
    let mut best: Option<FloraRaycastHit> = None;
    let ex = eye.x as f32;
    let ez = eye.z as f32;
    let tree_box_r = (max_dist + 3.5) as f32;

    // 1. Ağaçlar (gövde + taç silindiri; ön yüzey isabeti ve dikeye yakın ışınlar dahil)
    if flora_lists.len() >= SPECIES_TREE_BASE + TREE_KIND_COUNT * TREE_LOD_COUNT {
        let f_xz2 = fwd.x * fwd.x + fwd.z * fwd.z;
        for vi in 0..TREE_KIND_COUNT {
            let list = &flora_lists[SPECIES_TREE_BASE + vi * TREE_LOD_COUNT];
            let tree_max_h = if vi == 8 { 24.0 } else { 18.0 };
            for (idx, inst) in list.iter().enumerate() {
                let txf = inst.pos_scale[0];
                let tzf = inst.pos_scale[2];
                if (txf - ex).abs() > tree_box_r || (tzf - ez).abs() > tree_box_r {
                    continue;
                }
                let tx = txf as f64;
                let ty = inst.pos_scale[1] as f64;
                let tz = tzf as f64;
                let sc = (inst.pos_scale[3] as f64).clamp(0.5, 1.8);
                let dx = tx - eye.x;
                let dz = tz - eye.z;
                if dx * dx + dz * dz > (max_dist + 3.0) * (max_dist + 3.0) {
                    continue;
                }
                let ox = eye.x - tx;
                let oz = eye.z - tz;
                let split_h = 3.2 * sc;
                let top_h = tree_max_h * sc;
                let segments = [
                    (-0.2, split_h, 0.55 * sc),
                    (split_h, top_h, 1.45 * sc),
                ];
                for (h_min, h_max, rad) in segments {
                    if f_xz2 >= 1e-8 {
                        let b = ox * fwd.x + oz * fwd.z;
                        let c = ox * ox + oz * oz - rad * rad;
                        let disc = b * b - f_xz2 * c;
                        if disc < 0.0 {
                            continue;
                        }
                        let sqrt_d = disc.sqrt();
                        let t_enter = (-b - sqrt_d) / f_xz2;
                        let t_exit = (-b + sqrt_d) / f_xz2;
                        if t_exit < 0.05 {
                            continue;
                        }
                        let t_hit = if t_enter >= 0.05 { t_enter } else { t_exit };
                        if t_hit > max_dist || t_hit >= best_t {
                            continue;
                        }
                        let hit_p = eye + fwd * t_hit;
                        let h_rel = hit_p.y - ty;
                        if h_rel < h_min || h_rel > h_max {
                            continue;
                        }
                        best_t = t_hit;
                        let n = Vec3::new((hit_p.x - tx) as f32, 0.0, (hit_p.z - tz) as f32)
                            .normalize_or_zero();
                        best = Some(FloraRaycastHit {
                            pos: hit_p,
                            normal: if n.length_squared() > 0.1 { n } else { Vec3::Y },
                            kind: FloraHitKind::Tree(vi),
                            inst_idx: idx,
                            t: t_hit,
                        });
                    } else if ox * ox + oz * oz <= rad * rad && fwd.y.abs() > 1e-6 {
                        let y_low = ty + h_min;
                        let y_high = ty + h_max;
                        let t_hit = if fwd.y > 0.0 {
                            if eye.y > y_high {
                                continue;
                            }
                            if eye.y < y_low {
                                (y_low - eye.y) / fwd.y
                            } else {
                                0.05
                            }
                        } else {
                            if eye.y < y_low {
                                continue;
                            }
                            if eye.y > y_high {
                                (y_high - eye.y) / fwd.y
                            } else {
                                0.05
                            }
                        };
                        if t_hit < 0.05 || t_hit > max_dist || t_hit >= best_t {
                            continue;
                        }
                        best_t = t_hit;
                        let hit_p = eye + fwd * t_hit;
                        best = Some(FloraRaycastHit {
                            pos: hit_p,
                            normal: Vec3::new(0.0, -fwd.y.signum() as f32, 0.0),
                            kind: FloraHitKind::Tree(vi),
                            inst_idx: idx,
                            t: t_hit,
                        });
                    }
                }
            }
        }
    }

    // 2. Doğa objeleri (harabe/anıt, çalı, çakıl, kaya/taş, mantar, kütük/kök)
    let prop_end = (SPECIES_PROP_BASE + 14).min(flora_lists.len());
    let prop_box_r = (max_dist + 3.5) as f32;
    for sp in SPECIES_PROP_BASE..prop_end {
        for (idx, inst) in flora_lists[sp].iter().enumerate() {
            if (inst.pos_scale[0] - ex).abs() > prop_box_r
                || (inst.pos_scale[2] - ez).abs() > prop_box_r
            {
                continue;
            }
            let sc = (inst.pos_scale[3] as f64).clamp(0.35, 3.0);
            let (rad, y_off) = if sp == SPECIES_PROP_CACTUS_BASE {
                (1.15 * sc, 1.25 * sc) // Taş sunak / harabe kemeri
            } else if sp == SPECIES_PROP_CACTUS_BASE + 1 {
                (0.80 * sc, 1.05 * sc) // Taş sınır anıtı
            } else if sp == SPECIES_PROP_CACTUS_BASE + 2 {
                (0.55 * sc, 0.35 * sc) // Orman böğürtlen çalısı
            } else if sp == SPECIES_PROP_CACTUS_BASE + 3 {
                (0.60 * sc, 0.14 * sc) // Küçük çakıl taşları
            } else if sp == SPECIES_PROP_LOG_BASE {
                (1.25 * sc, 0.28 * sc) // Devrik yatay kütük
            } else if sp > SPECIES_PROP_LOG_BASE {
                (0.52 * sc, 0.36 * sc) // Dikili eski kök kütüğü
            } else {
                (0.72 * sc, 0.38 * sc)
            };
            let center = DVec3::new(
                inst.pos_scale[0] as f64,
                inst.pos_scale[1] as f64 + y_off,
                inst.pos_scale[2] as f64,
            );
            let oc = center - eye;
            let t_proj = oc.dot(fwd);
            if t_proj + rad < 0.3 || t_proj - rad > max_dist || t_proj - rad >= best_t {
                continue;
            }
            let d2 = oc.length_squared() - t_proj * t_proj;
            if d2 <= rad * rad {
                let hit_t = (t_proj - (rad * rad - d2).max(0.0).sqrt()).max(0.3);
                if hit_t < best_t && hit_t <= max_dist {
                    best_t = hit_t;
                    let hp = eye + fwd * hit_t;
                    let n = (hp - center).as_vec3().normalize_or_zero();
                    best = Some(FloraRaycastHit {
                        pos: hp,
                        normal: if n.length_squared() > 0.1 { n } else { Vec3::Y },
                        kind: FloraHitKind::Prop(sp),
                        inst_idx: idx,
                        t: hit_t,
                    });
                }
            }
        }
    }

    // 3. Bitkiler, çiçekler ve çalılar (<= 9 m yakın menzil; böcek ve uzak ağaç billboard'ları hariç)
    let plant_max = max_dist.min(9.0);
    let plant_box_r = (plant_max + 1.2) as f32;
    const PICKABLE_PLANTS: [usize; 9] = [
        SPECIES_GRASS,
        SPECIES_FLOWER,
        SPECIES_BUSH,
        SPECIES_PINE,
        SPECIES_OAK,
        SPECIES_BOULDER,
        SPECIES_KELP,
        SPECIES_CORAL,
        SPECIES_TULIP_CLUSTER,
    ];
    for sp in PICKABLE_PLANTS {
        let Some(list) = flora_lists.get(sp) else {
            continue;
        };
        for (idx, inst) in list.iter().enumerate() {
            if (inst.pos_scale[0] - ex).abs() > plant_box_r
                || (inst.pos_scale[2] - ez).abs() > plant_box_r
            {
                continue;
            }
            let sc = (inst.pos_scale[3] as f64).clamp(0.4, 2.2);
            let rad = 0.34 * sc;
            let center = DVec3::new(
                inst.pos_scale[0] as f64,
                inst.pos_scale[1] as f64 + 0.25 * sc,
                inst.pos_scale[2] as f64,
            );
            let oc = center - eye;
            let t_proj = oc.dot(fwd);
            if t_proj < 0.25 || t_proj > plant_max || t_proj >= best_t {
                continue;
            }
            let d2 = oc.length_squared() - t_proj * t_proj;
            if d2 <= rad * rad {
                best_t = t_proj;
                let hp = eye + fwd * t_proj;
                best = Some(FloraRaycastHit {
                    pos: hp,
                    normal: Vec3::Y,
                    kind: FloraHitKind::Plant(sp),
                    inst_idx: idx,
                    t: t_proj,
                });
            }
        }
    }

    best
}

/// Doğa objesini (kaya/taş, devrik kütük, mantar, kaktüs) fiziksel mikro-voksel kümesine dönüştürür.
pub(crate) fn build_prop_cluster(
    sp: usize,
    world_pos: Vec3,
    scale: f32,
    yaw: f32,
) -> Option<DetachedCluster> {
    let sc = scale.clamp(0.45, 2.8);
    let mut voxels: Vec<([u16; 3], u8)> = Vec::new();
    let (dom_mat, half_m) = if sp == SPECIES_PROP_CACTUS_BASE || sp == SPECIES_PROP_CACTUS_BASE + 1 {
        // Yosunlu taş harabe / sınır anıtı sütun kümesi
        let h_v = ((2.1 * sc) / MICRO_VOXEL_M).round().clamp(10.0, 44.0) as u16;
        let r_v = ((0.46 * sc) / MICRO_VOXEL_M).round().clamp(3.0, 10.0) as i32;
        let cx = r_v + 1;
        for ly in 0..h_v {
            let taper = 1.0 - (ly as f32 / h_v.max(1) as f32) * 0.35;
            let cur_r = (r_v as f32 * taper).max(2.0);
            for dz in -r_v..=r_v {
                for dx in -r_v..=r_v {
                    if ((dx * dx + dz * dz) as f32) <= cur_r * cur_r {
                        let mat = if ly + 3 >= h_v || (dx + dz + ly as i32) & 3 == 0 {
                            material::MOSS_STONE
                        } else {
                            material::STONE
                        };
                        voxels.push(([(cx + dx) as u16, ly, (cx + dz) as u16], mat));
                    }
                }
            }
        }
        (material::MOSS_STONE, (cx as f32) * MICRO_VOXEL_M)
    } else if sp == SPECIES_PROP_CACTUS_BASE + 2 {
        // Orman böğürtlen/yaban mersini çalısı
        let r = ((0.42 * sc) / MICRO_VOXEL_M).round().clamp(3.0, 9.0) as i32;
        let cx = r + 1;
        for ly in 0..=(r * 2) {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz + (ly - r) * (ly - r) <= r * r {
                        voxels.push(([(cx + dx) as u16, ly as u16, (cx + dz) as u16], material::LEAVES));
                    }
                }
            }
        }
        (material::LEAVES, (cx as f32) * MICRO_VOXEL_M)
    } else if sp == SPECIES_PROP_CACTUS_BASE + 3 {
        // Küçük çakıl taşı öbeği
        let rad = ((0.32 * sc) / MICRO_VOXEL_M).round().clamp(3.0, 8.0) as i32;
        let cx = rad + 1;
        for dy in 0..=(rad / 2).max(2) {
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    if dx * dx + dz * dz <= rad * rad {
                        voxels.push(([(cx + dx) as u16, dy as u16, (cx + dz) as u16], material::STONE));
                    }
                }
            }
        }
        (material::STONE, (cx as f32) * MICRO_VOXEL_M)
    } else if (SPECIES_PROP_MUSHROOM_BASE..SPECIES_PROP_LOG_BASE).contains(&sp) {
        let rad = (0.38 * sc / MICRO_VOXEL_M).round().clamp(3.0, 12.0) as i32;
        let stem_h = (0.45 * sc / MICRO_VOXEL_M).round().clamp(3.0, 14.0) as u16;
        let cx = rad + 1;
        for ly in 0..stem_h {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    if dx * dx + dz * dz <= 4 {
                        voxels.push((
                            [(cx + dx) as u16, ly, (cx + dz) as u16],
                            material::BIRCH_WOOD,
                        ));
                    }
                }
            }
        }
        for dy in 0..=(rad / 2).max(2) {
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    let q = (dx * dx + dz * dz) as f32 / (rad * rad) as f32
                        + (dy * dy) as f32 / ((rad / 2).max(2) as f32).powi(2);
                    if q <= 1.0 {
                        voxels.push((
                            [(cx + dx) as u16, stem_h + dy as u16, (cx + dz) as u16],
                            material::MUSHROOM_CAP,
                        ));
                    }
                }
            }
        }
        (material::MUSHROOM_CAP, (cx as f32) * MICRO_VOXEL_M)
    } else if sp == SPECIES_PROP_LOG_BASE {
        let len_v = ((3.1 * sc) / MICRO_VOXEL_M).round().clamp(14.0, 56.0) as i32;
        let rad_v = ((0.25 * sc) / MICRO_VOXEL_M).round().clamp(2.0, 8.0) as i32;
        let (sy, cy) = yaw.sin_cos();
        let half = (len_v / 2 + rad_v + 2) as i32;
        for a in 0..len_v {
            let la = (a - len_v / 2) as f32;
            for dy in 0..=(rad_v * 2) {
                let oy = dy - rad_v;
                for db in -rad_v..=rad_v {
                    if oy * oy + db * db <= rad_v * rad_v {
                        let rx = (la * cy - db as f32 * sy).round() as i32 + half;
                        let rz = (la * sy + db as f32 * cy).round() as i32 + half;
                        let ry = dy;
                        if rx >= 0 && ry >= 0 && rz >= 0 {
                            voxels.push(([rx as u16, ry as u16, rz as u16], material::WOOD));
                        }
                    }
                }
            }
        }
        (material::WOOD, half as f32 * MICRO_VOXEL_M)
    } else if sp > SPECIES_PROP_LOG_BASE {
        // Dikili eski çam kök kütüğü (`SPECIES_PROP_LOG_BASE + 1`)
        let h_v = ((0.69 * sc) / MICRO_VOXEL_M).round().clamp(6.0, 18.0) as u16;
        let rad_v = ((0.38 * sc) / MICRO_VOXEL_M).round().clamp(3.0, 10.0) as i32;
        let cx = rad_v + 1;
        for ly in 0..h_v {
            for dz in -rad_v..=rad_v {
                for dx in -rad_v..=rad_v {
                    if dx * dx + dz * dz <= rad_v * rad_v {
                        voxels.push(([(cx + dx) as u16, ly, (cx + dz) as u16], material::WOOD));
                    }
                }
            }
        }
        (material::WOOD, cx as f32 * MICRO_VOXEL_M)
    } else {
        // Kaya / Taş bloğu (organik taş kümesi)
        let rad = ((0.52 * sc) / MICRO_VOXEL_M).round().clamp(4.0, 14.0) as i32;
        let mat = if sp % 2 == 0 {
            material::STONE
        } else {
            material::MOSS_STONE
        };
        let cx = rad + 1;
        for dy in -rad..=rad {
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    let d2 = (dx * dx) as f32 * 0.9
                        + (dy * dy) as f32 * 1.25
                        + (dz * dz) as f32 * 0.95;
                    if d2 <= (rad * rad) as f32 {
                        voxels.push((
                            [(cx + dx) as u16, (cx + dy) as u16, (cx + dz) as u16],
                            mat,
                        ));
                    }
                }
            }
        }
        (mat, cx as f32 * MICRO_VOXEL_M)
    };

    let origin_guess = world_pos - Vec3::new(half_m, 0.0, half_m);
    build_cluster_from_voxels(origin_guess, voxels, dom_mat)
}

/// Bitki/çiçek/çalıyı küçük fiziksel voksel demetine çevirir.
pub(crate) fn build_plant_cluster(sp: usize, world_pos: Vec3, scale: f32) -> Option<DetachedCluster> {
    let sc = scale.clamp(0.5, 2.0);
    let mat = match sp {
        SPECIES_FLOWER => material::YELLOW_FLOWER,
        SPECIES_TULIP_CLUSTER => material::RED_FLOWER,
        SPECIES_OAK => material::REED_LILY,
        _ => material::LEAVES,
    };
    let r = (3.0 * sc).round().clamp(2.0, 5.0) as i32;
    let mut voxels = Vec::new();
    for ly in 0..=(r * 2) {
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz + (ly - r) * (ly - r) <= r * r {
                    voxels.push(([(r + dx) as u16, ly as u16, (r + dz) as u16], mat));
                }
            }
        }
    }
    let half_m = r as f32 * MICRO_VOXEL_M;
    build_cluster_from_voxels(world_pos - Vec3::new(half_m, 0.0, half_m), voxels, mat)
}

// Kilitli sözleşme (#89) bitki/prop düşen eşya ID sabitleri.
const DROP_ITEM_BERRY: usize = 15;
const DROP_ITEM_FIBER: usize = 36;
const DROP_ITEM_SEEDS: usize = 37;
const DROP_ITEM_PETAL: usize = 38;
const DROP_ITEM_STICK: usize = 39;

#[inline]
fn drop_hash_u64(world_pos: Vec3, salt: u64) -> u64 {
    let qx = (world_pos.x * 8.0).round() as i64 as u64;
    let qy = (world_pos.y * 8.0).round() as i64 as u64;
    let qz = (world_pos.z * 8.0).round() as i64 as u64;
    let mut h = qx.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ qy.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ qz.wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ salt;
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

/// Kırılan bitki/çimen/çiçekten düşecek deterministik `(item_id, adet)` listesini döndürür.
pub(crate) fn plant_drop_items(sp: usize, world_pos: Vec3) -> Vec<(usize, u32)> {
    let h = drop_hash_u64(world_pos, (sp as u64).wrapping_mul(0x517C_C1B7));
    let r0 = (h & 0xFF) as u32;
    let r1 = ((h >> 8) & 0xFF) as u32;
    let mut out = Vec::with_capacity(3);
    match sp {
        SPECIES_GRASS | SPECIES_BOULDER | SPECIES_PINE => {
            let fiber_n = 1 + (r0 % 2);
            out.push((DROP_ITEM_FIBER, fiber_n));
            if r1 < 90 {
                // ~35% tohum
                out.push((DROP_ITEM_SEEDS, 1));
            }
        }
        SPECIES_FLOWER | SPECIES_TULIP_CLUSTER => {
            let petal_n = 1 + (r0 % 2);
            out.push((DROP_ITEM_PETAL, petal_n));
            if r1 < 102 {
                // ~40% tohum
                out.push((DROP_ITEM_SEEDS, 1));
            }
        }
        SPECIES_BUSH => {
            let fiber_n = 1 + (r0 % 2);
            out.push((DROP_ITEM_FIBER, fiber_n));
            if r1 < 128 {
                // ~50% çubuk
                out.push((DROP_ITEM_STICK, 1));
            }
            if ((h >> 16) & 0xFF) < 64 {
                // ~25% orman meyvesi
                out.push((DROP_ITEM_BERRY, 1));
            }
        }
        SPECIES_OAK => {
            // Kıyı sazlığı
            let fiber_n = 1 + (r0 % 2);
            out.push((DROP_ITEM_FIBER, fiber_n));
            if r1 < 90 {
                // ~35% çubuk
                out.push((DROP_ITEM_STICK, 1));
            }
        }
        SPECIES_KELP | SPECIES_CORAL => {
            out.push((DROP_ITEM_FIBER, 1));
        }
        _ => {}
    }
    out
}

/// Kırılan doğa objesinden (böğürtlen çalısı, mantar, kütük vb.) düşecek eşyaları döndürür.
pub(crate) fn prop_drop_items(sp: usize, world_pos: Vec3) -> Vec<(usize, u32)> {
    let h = drop_hash_u64(world_pos, (sp as u64).wrapping_mul(0xA29F_1B73));
    let r0 = (h & 0xFF) as u32;
    let mut out = Vec::with_capacity(2);
    if sp == SPECIES_PROP_CACTUS_BASE + 2 {
        // Orman böğürtlen çalısı
        out.push((DROP_ITEM_BERRY, 1 + (r0 % 2)));
        out.push((DROP_ITEM_STICK, 1));
    } else if sp == SPECIES_PROP_CACTUS_BASE || sp == SPECIES_PROP_CACTUS_BASE + 1 {
        out.push((DROP_ITEM_FIBER, 1));
    } else if sp == SPECIES_PROP_CACTUS_BASE + 3 {
        out.push((1, 1)); // 1 TAS
    } else if (SPECIES_PROP_ROCK_BASE..SPECIES_PROP_MUSHROOM_BASE).contains(&sp) {
        out.push((1, 2)); // 2 TAS
    } else if (SPECIES_PROP_MUSHROOM_BASE..SPECIES_PROP_LOG_BASE).contains(&sp) {
        out.push((DROP_ITEM_BERRY, 1));
    } else if sp == SPECIES_PROP_LOG_BASE || sp == SPECIES_PROP_LOG_BASE + 1 {
        out.push((DROP_ITEM_STICK, 2));
    }
    out
}

/// Zemin desteği kontrol edilecek bitki ve kırılabilir doğa propları (su içi/yüzen türler hariç).
pub(crate) const GROUNDABLE_FLORA_SPECIES: &[usize] = &[
    SPECIES_GRASS,
    SPECIES_FLOWER,
    SPECIES_BUSH,
    SPECIES_PINE,
    SPECIES_OAK,
    SPECIES_BOULDER,
    SPECIES_TULIP_CLUSTER,
    SPECIES_PROP_CACTUS_BASE + 2, // Böğürtlen çalısı
    SPECIES_PROP_CACTUS_BASE + 3, // Çakıl öbeği
    SPECIES_PROP_MUSHROOM_BASE,
    SPECIES_PROP_MUSHROOM_BASE + 1,
    SPECIES_PROP_MUSHROOM_BASE + 2,
    SPECIES_PROP_MUSHROOM_BASE + 3,
];

#[inline]
fn is_flora_supported<F>(pos_scale: [f32; 4], is_solid: &F) -> bool
where
    F: Fn(DVec3) -> bool,
{
    let x = pos_scale[0] as f64;
    let y = pos_scale[1] as f64;
    let z = pos_scale[2] as f64;
    // Bitkiler genellikle yüzeye `h - 0.0625` gömülür; sığ 1-2 voksel kazıda bile havada kalmaması için yakın örnekleme.
    const SAMPLE_OFFSETS: [(f64, f64, f64); 2] = [
        (0.0, -0.05, 0.0),
        (0.0, -0.125, 0.0),
    ];
    for (ox, oy, oz) in SAMPLE_OFFSETS {
        if is_solid(DVec3::new(x + ox, y + oy, z + oz)) {
            return true;
        }
    }
    false
}

/// Kazı/yıkım AABB'si içinde altı boş kalan (havada asılı) bitki ve küçük propları döndürür.
/// Her kare çalıştırılmaz; yalnızca arazi/blok kırıldığında olay-güdümlü çağrılır (0 FPS kaybı).
pub(crate) fn collect_unsupported_flora_in_aabb<F>(
    lists: &[Vec<FloraInstance>],
    aabb_min: DVec3,
    aabb_max: DVec3,
    is_solid: F,
) -> Vec<(usize, [f32; 4])>
where
    F: Fn(DVec3) -> bool,
{
    if aabb_min.x > aabb_max.x || aabb_min.y > aabb_max.y || aabb_min.z > aabb_max.z {
        return Vec::new();
    }
    let margin_xz = 0.65f32;
    let cx = ((aabb_min.x + aabb_max.x) * 0.5) as f32;
    let cy = ((aabb_min.y + aabb_max.y) * 0.5 + 0.15) as f32;
    let cz = ((aabb_min.z + aabb_max.z) * 0.5) as f32;
    let hx = ((aabb_max.x - aabb_min.x) * 0.5) as f32 + margin_xz;
    let hy = ((aabb_max.y - aabb_min.y) * 0.5) as f32 + 0.60;
    let hz = ((aabb_max.z - aabb_min.z) * 0.5) as f32 + margin_xz;

    let mut unsupported = Vec::new();
    for &sp in GROUNDABLE_FLORA_SPECIES {
        let Some(list) = lists.get(sp) else {
            continue;
        };
        if list.is_empty() {
            continue;
        }
        for inst in list {
            let ps = inst.pos_scale;
            if (ps[0] - cx).abs() > hx || (ps[2] - cz).abs() > hz || (ps[1] - cy).abs() > hy {
                continue;
            }
            if !is_flora_supported(ps, &is_solid) {
                unsupported.push((sp, ps));
            }
        }
    }
    unsupported
}

/// 8 m uzamsal kova tabanlı zemin desteği indeksi: kazı sırasında tüm flora listesini taramadan
/// yalnızca kazılan AABB'nin değdiği 1-4 kovadaki bitkileri O(1) sürede kontrol eder.
#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct FloraSupportIndex {
    cell_size_m: f32,
    cells: std::collections::HashMap<(i32, i32), Vec<(usize, [f32; 4])>>,
}

#[allow(dead_code)]
impl FloraSupportIndex {
    pub(crate) fn new() -> Self {
        Self {
            cell_size_m: 8.0,
            cells: std::collections::HashMap::new(),
        }
    }

    pub(crate) fn rebuild(&mut self, lists: &[Vec<FloraInstance>]) {
        self.cells.clear();
        let cell = self.cell_size_m.max(1.0);
        for &sp in GROUNDABLE_FLORA_SPECIES {
            let Some(list) = lists.get(sp) else {
                continue;
            };
            for inst in list {
                let ps = inst.pos_scale;
                let gx = (ps[0] / cell).floor() as i32;
                let gz = (ps[2] / cell).floor() as i32;
                self.cells.entry((gx, gz)).or_default().push((sp, ps));
            }
        }
    }

    pub(crate) fn remove_at(&mut self, pos_scale: [f32; 4]) {
        let cell = self.cell_size_m.max(1.0);
        let gx = (pos_scale[0] / cell).floor() as i32;
        let gz = (pos_scale[2] / cell).floor() as i32;
        let Some(bucket) = self.cells.get_mut(&(gx, gz)) else {
            return;
        };
        if let Some(pos) = bucket.iter().position(|&(_, ps)| {
            let dx = ps[0] - pos_scale[0];
            let dz = ps[2] - pos_scale[2];
            dx * dx + dz * dz < 0.04 * 0.04
        }) {
            bucket.swap_remove(pos);
        }
    }

    pub(crate) fn collect_unsupported_in_aabb<F>(
        &self,
        aabb_min: DVec3,
        aabb_max: DVec3,
        is_solid: F,
    ) -> Vec<(usize, [f32; 4])>
    where
        F: Fn(DVec3) -> bool,
    {
        if aabb_min.x > aabb_max.x || aabb_min.y > aabb_max.y || aabb_min.z > aabb_max.z {
            return Vec::new();
        }
        let cell = self.cell_size_m.max(1.0) as f64;
        let margin_xz = 0.65f64;
        let min_x = aabb_min.x - margin_xz;
        let max_x = aabb_max.x + margin_xz;
        let min_z = aabb_min.z - margin_xz;
        let max_z = aabb_max.z + margin_xz;

        let cx = ((aabb_min.x + aabb_max.x) * 0.5) as f32;
        let cy = ((aabb_min.y + aabb_max.y) * 0.5 + 0.15) as f32;
        let cz = ((aabb_min.z + aabb_max.z) * 0.5) as f32;
        let hx = ((aabb_max.x - aabb_min.x) * 0.5) as f32 + margin_xz as f32;
        let hy = ((aabb_max.y - aabb_min.y) * 0.5) as f32 + 0.60;
        let hz = ((aabb_max.z - aabb_min.z) * 0.5) as f32 + margin_xz as f32;

        let gx0 = (min_x / cell).floor() as i32;
        let gx1 = (max_x / cell).floor() as i32;
        let gz0 = (min_z / cell).floor() as i32;
        let gz1 = (max_z / cell).floor() as i32;

        let mut unsupported = Vec::new();
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let Some(bucket) = self.cells.get(&(gx, gz)) else {
                    continue;
                };
                for &(sp, ps) in bucket {
                    if (ps[0] - cx).abs() > hx
                        || (ps[2] - cz).abs() > hz
                        || (ps[1] - cy).abs() > hy
                    {
                        continue;
                    }
                    if !is_flora_supported(ps, &is_solid) {
                        unsupported.push((sp, ps));
                    }
                }
            }
        }
        unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_render::flora::FLORA_SPECIES_COUNT;

    #[test]
    fn test_raycast_flora_hits_nearby_tree_trunk() {
        let mut lists: Vec<Vec<FloraInstance>> = vec![Vec::new(); FLORA_SPECIES_COUNT];
        lists[SPECIES_TREE_BASE].push(FloraInstance {
            pos_scale: [0.0, 0.0, -4.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        let eye = DVec3::new(0.0, 1.5, 0.0);
        let fwd = DVec3::new(0.0, 0.0, -1.0);
        let hit = raycast_flora(&lists, eye, fwd, 18.0).expect("agac govdesi isinla vurulmali");
        assert!(matches!(hit.kind, FloraHitKind::Tree(0)));
        // Trunk center is at z=-4.0, surface hit should be strictly in front of the axis (4.0 - rad)
        assert!(hit.t > 2.5 && hit.t < 4.0, "t={}", hit.t);
    }

    #[test]
    fn test_static_flora_colliders_block_tree_rock_and_log_then_remove() {
        let mut lists: Vec<Vec<FloraInstance>> = vec![Vec::new(); FLORA_SPECIES_COUNT];
        let tree_inst = FloraInstance {
            pos_scale: [3.0, 10.0, -2.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        for lod in 0..TREE_LOD_COUNT {
            lists[SPECIES_TREE_BASE + lod].push(tree_inst);
        }
        lists[SPECIES_PROP_ROCK_BASE].push(FloraInstance {
            pos_scale: [-4.0, 10.0, 5.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        lists[SPECIES_PROP_LOG_BASE].push(FloraInstance {
            pos_scale: [8.0, 10.0, 8.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        let mut colliders = StaticFloraColliders::new();
        colliders.rebuild(&lists);
        // Ağaç gövdesi içi dolu, dışı boş
        assert!(colliders.is_solid_point(DVec3::new(3.0, 11.0, -2.0)));
        assert!(!colliders.is_solid_point(DVec3::new(5.0, 11.0, -2.0)));
        // Kaya ve kütük
        assert!(colliders.is_solid_point(DVec3::new(-4.0, 10.5, 5.0)));
        assert!(colliders.is_solid_point(DVec3::new(8.6, 10.25, 8.0)));
        // Ağaç kesilince çarpışması kalkmalı
        colliders.remove_at(tree_inst.pos_scale);
        assert!(!colliders.is_solid_point(DVec3::new(3.0, 11.0, -2.0)));
        assert!(colliders.is_solid_point(DVec3::new(-4.0, 10.5, 5.0)));
    }

    #[test]
    fn test_plant_and_prop_drop_items_use_locked_ids() {
        let grass = plant_drop_items(SPECIES_GRASS, Vec3::new(1.0, 10.0, 2.0));
        assert!(
            grass.iter().any(|&(id, n)| id == DROP_ITEM_FIBER && n >= 1),
            "cimenden bitki lifi dusmeli: {grass:?}"
        );
        let flower = plant_drop_items(SPECIES_FLOWER, Vec3::new(3.0, 10.0, 4.0));
        assert!(
            flower.iter().any(|&(id, n)| id == DROP_ITEM_PETAL && n >= 1),
            "cicekten yaprak dusmeli: {flower:?}"
        );
        let bush = plant_drop_items(SPECIES_BUSH, Vec3::new(5.0, 10.0, 6.0));
        assert!(
            bush.iter().any(|&(id, n)| id == DROP_ITEM_FIBER && n >= 1),
            "calidan lif dusmeli: {bush:?}"
        );
        let berry_prop = prop_drop_items(SPECIES_PROP_CACTUS_BASE + 2, Vec3::new(7.0, 10.0, 8.0));
        assert!(
            berry_prop.iter().any(|&(id, n)| id == DROP_ITEM_BERRY && n >= 1)
                && berry_prop.iter().any(|&(id, n)| id == DROP_ITEM_STICK && n >= 1),
            "bogurtlen calisindan meyve + cubuk dusmeli: {berry_prop:?}"
        );
    }

    #[test]
    fn test_collect_unsupported_flora_in_aabb_and_index() {
        use mirugeng_render::flora::SPECIES_LILYPAD;
        let mut lists: Vec<Vec<FloraInstance>> = vec![Vec::new(); FLORA_SPECIES_COUNT];
        // 1) Kazılan alanda desteksiz çimen
        let floating_grass = FloraInstance {
            pos_scale: [1.0, 10.0, 1.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        // 2) Kazılan alanda altı sağlam çiçek
        let supported_flower = FloraInstance {
            pos_scale: [2.0, 10.0, 1.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        // 3) Kazılan alan dışında desteksiz çimen (dokunulmamalı)
        let outside_grass = FloraInstance {
            pos_scale: [30.0, 10.0, 30.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        // 4) Nilüfer su üstünde yüzer (atlanmalı)
        let lily = FloraInstance {
            pos_scale: [1.2, 10.0, 1.2, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        lists[SPECIES_GRASS].push(floating_grass);
        lists[SPECIES_GRASS].push(outside_grass);
        lists[SPECIES_FLOWER].push(supported_flower);
        lists[SPECIES_LILYPAD].push(lily);

        let is_solid = |p: DVec3| p.x > 1.8 && p.x < 2.5 && p.y < 10.0;
        let aabb_min = DVec3::new(0.0, 9.0, 0.0);
        let aabb_max = DVec3::new(3.0, 11.0, 3.0);

        let hits = collect_unsupported_flora_in_aabb(&lists, aabb_min, aabb_max, is_solid);
        assert_eq!(hits.len(), 1, "yalnizca desteksiz cimen donmeli: {hits:?}");
        assert_eq!(hits[0].0, SPECIES_GRASS);
        assert!((hits[0].1[0] - 1.0).abs() < 1e-4);

        let mut index = FloraSupportIndex::new();
        index.rebuild(&lists);
        let idx_hits = index.collect_unsupported_in_aabb(aabb_min, aabb_max, is_solid);
        assert_eq!(idx_hits.len(), 1);
        index.remove_at(floating_grass.pos_scale);
        let after = index.collect_unsupported_in_aabb(aabb_min, aabb_max, is_solid);
        assert!(after.is_empty());
    }

    #[test]
    fn test_collect_unsupported_flora_skips_non_ground_species_and_outside_aabb() {
        use mirugeng_render::flora::{
            SPECIES_ANIMAL_DEER, SPECIES_CORAL, SPECIES_DISTANT_TREE, SPECIES_DROP_STONE,
            SPECIES_KELP, SPECIES_LILYPAD, SPECIES_PARTICLE_CUBE, SPECIES_PROJECTILE_ARROW,
        };
        use std::cell::Cell;

        let mut lists: Vec<Vec<FloraInstance>> = vec![Vec::new(); FLORA_SPECIES_COUNT];
        let inside = FloraInstance {
            pos_scale: [1.0, 10.0, 1.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        };
        // Non-ground species placed right inside the carved AABB: must all be skipped.
        for sp in [
            SPECIES_TREE_BASE,
            SPECIES_DISTANT_TREE,
            SPECIES_PROP_ROCK_BASE,
            SPECIES_PROP_LOG_BASE,
            SPECIES_LILYPAD,
            SPECIES_KELP,
            SPECIES_CORAL,
            SPECIES_ANIMAL_DEER,
            SPECIES_PROJECTILE_ARROW,
            SPECIES_PARTICLE_CUBE,
            SPECIES_DROP_STONE,
        ] {
            lists[sp].push(inside);
        }
        // Ground species far outside the AABB: must be rejected before calling `is_solid`.
        lists[SPECIES_GRASS].push(FloraInstance {
            pos_scale: [50.0, 10.0, 50.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        // Supported ground plant inside AABB: must not be returned.
        lists[SPECIES_FLOWER].push(FloraInstance {
            pos_scale: [2.0, 10.0, 1.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        // Unsupported ground plant & small prop inside AABB: must be returned.
        lists[SPECIES_GRASS].push(inside);
        lists[SPECIES_PROP_MUSHROOM_BASE].push(FloraInstance {
            pos_scale: [1.3, 10.0, 1.4, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });

        let aabb_min = DVec3::new(0.0, 9.0, 0.0);
        let aabb_max = DVec3::new(3.0, 11.0, 3.0);
        let probes = Cell::new(0usize);
        let hits = collect_unsupported_flora_in_aabb(&lists, aabb_min, aabb_max, |p| {
            probes.set(probes.get() + 1);
            p.x > 1.8 && p.x < 2.5 && p.y < 10.0
        });

        assert_eq!(hits.len(), 2, "only grass and mushroom should lose support: {hits:?}");
        assert!(hits.iter().any(|&(sp, _)| sp == SPECIES_GRASS));
        assert!(hits.iter().any(|&(sp, _)| sp == SPECIES_PROP_MUSHROOM_BASE));
        // Only the 3 in-bounds ground instances (flower: 1 hit, grass: 2 misses, mushroom: 2 misses) = 5 probes.
        assert_eq!(
            probes.get(),
            5,
            "non-ground and out-of-bounds instances must never call is_solid"
        );

        // Inverted AABB must short-circuit with zero probes.
        probes.set(0);
        let empty = collect_unsupported_flora_in_aabb(&lists, aabb_max, aabb_min, |_| {
            probes.set(probes.get() + 1);
            false
        });
        assert!(empty.is_empty());
        assert_eq!(probes.get(), 0);
    }

}
