//! Prosedürel 3B Bitki Örtüsü Mesh Atlası (GPU Instancing: Çimen, Çiçek, Çalı, Çam, Meşe, Yağmur Ormanı, Kaktüs, Kaya).

mod animals;
mod creatures_vm;
mod plants;
mod props_objects;
#[cfg(test)]
mod tests;

use bytemuck::{Pod, Zeroable};

pub const SPECIES_TREE_BASE: usize = 15;
pub const TREE_KIND_COUNT: usize = 10;
pub const TREE_LOD_COUNT: usize = 3;
pub const TREE_ATLAS_SLOTS: usize = TREE_KIND_COUNT * TREE_LOD_COUNT; // 30
pub const SPECIES_PROP_BASE: usize = SPECIES_TREE_BASE + TREE_ATLAS_SLOTS; // 45
pub const PROP_CACTUS_VARIANTS: usize = 4;
pub const PROP_ROCK_VARIANTS: usize = 4;
pub const PROP_MUSHROOM_VARIANTS: usize = 4;
pub const PROP_LOG_VARIANTS: usize = 2;
pub const SPECIES_PROP_CACTUS_BASE: usize = SPECIES_PROP_BASE; // 45..49
pub const SPECIES_PROP_ROCK_BASE: usize = SPECIES_PROP_CACTUS_BASE + PROP_CACTUS_VARIANTS; // 49..53
pub const SPECIES_PROP_MUSHROOM_BASE: usize = SPECIES_PROP_ROCK_BASE + PROP_ROCK_VARIANTS; // 53..57
pub const SPECIES_PROP_LOG_BASE: usize = SPECIES_PROP_MUSHROOM_BASE + PROP_MUSHROOM_VARIANTS; // 57..59
pub const PROP_SPECIES_COUNT: usize =
    PROP_CACTUS_VARIANTS + PROP_ROCK_VARIANTS + PROP_MUSHROOM_VARIANTS + PROP_LOG_VARIANTS; // 14
pub const SPECIES_OBJ_BASE: usize = SPECIES_PROP_BASE + PROP_SPECIES_COUNT; // 59
pub const SPECIES_CAMPFIRE: usize = SPECIES_OBJ_BASE; // 59
pub const OBJ_SPECIES_COUNT: usize = 1;
pub const SPECIES_CREATURE_BASE: usize = SPECIES_OBJ_BASE + OBJ_SPECIES_COUNT; // 60
pub const SPECIES_LILYPAD: usize = SPECIES_CREATURE_BASE; // 60
pub const SPECIES_TULIP_CLUSTER: usize = SPECIES_CREATURE_BASE + 1; // 61
pub const CREATURE_SPECIES_COUNT: usize = 2;
pub const SPECIES_VM_BASE: usize = SPECIES_CREATURE_BASE + CREATURE_SPECIES_COUNT; // 62
pub const SPECIES_PARTICLE_CUBE: usize = SPECIES_VM_BASE; // 62
pub const SPECIES_DROP_BASE: usize = SPECIES_VM_BASE + 1; // 63
pub const SPECIES_DROP_LOG: usize = SPECIES_DROP_BASE; // 63 (Odun kütüğü)
pub const SPECIES_DROP_STONE: usize = SPECIES_DROP_BASE + 1; // 64 (Kaya / Cevher parçası)
pub const SPECIES_DROP_TOOL: usize = SPECIES_DROP_BASE + 2; // 65 (Balta / Kazma / Kürek / Kılıç)
pub const SPECIES_DROP_FOOD: usize = SPECIES_DROP_BASE + 3; // 66 (Orman meyvesi / Pişmiş yemek)
pub const SPECIES_DROP_TORCH: usize = SPECIES_DROP_BASE + 4; // 67 (Meşale / Kamp ateşi)
pub const SPECIES_DROP_BLOCK: usize = SPECIES_DROP_BASE + 5; // 68 (Toprak, çimen, kum, kar, buz, külçe vb.)
pub const SPECIES_DROP_PICKAXE: usize = SPECIES_DROP_BASE + 6; // 69 (Kazma)
pub const SPECIES_DROP_SWORD: usize = SPECIES_DROP_BASE + 7; // 70 (Kılıç)
pub const SPECIES_DROP_SHOVEL: usize = SPECIES_DROP_BASE + 8; // 71 (Kürek)
pub const SPECIES_DROP_MEAT: usize = SPECIES_DROP_BASE + 9; // 72 (Çiğ / Pişmiş Et)
pub const DROP_SPECIES_COUNT: usize = 10;
pub const VM_SPECIES_COUNT: usize = 1 + DROP_SPECIES_COUNT; // 11
pub const SPECIES_ANIMAL_BASE: usize = SPECIES_VM_BASE + VM_SPECIES_COUNT; // 73
pub const SPECIES_ANIMAL_RABBIT: usize = SPECIES_ANIMAL_BASE; // 73 (Tavşan)
pub const SPECIES_ANIMAL_DEER: usize = SPECIES_ANIMAL_BASE + 1; // 74 (Geyik)
pub const SPECIES_ANIMAL_FISH: usize = SPECIES_ANIMAL_BASE + 2; // 75 (Balık)
pub const SPECIES_ANIMAL_SHEEP: usize = SPECIES_ANIMAL_BASE + 3; // 76 (Koyun)
pub const SPECIES_ANIMAL_COW: usize = SPECIES_ANIMAL_BASE + 4; // 77 (İnek)
pub const ANIMAL_SPECIES_COUNT: usize = 5;
pub const SPECIES_PROJECTILE_BASE: usize = SPECIES_ANIMAL_BASE + ANIMAL_SPECIES_COUNT; // 78
pub const SPECIES_PROJECTILE_ARROW: usize = SPECIES_PROJECTILE_BASE; // 78 (Ok)
pub const PROJECTILE_SPECIES_COUNT: usize = 1;
pub const SPECIES_HOSTILE_BASE: usize = SPECIES_PROJECTILE_BASE + PROJECTILE_SPECIES_COUNT; // 79
pub const SPECIES_ANIMAL_WOLF: usize = SPECIES_HOSTILE_BASE; // 79 (Gece Kurdu)
pub const SPECIES_ANIMAL_GOLEM: usize = SPECIES_HOSTILE_BASE + 1; // 80 (Kaya Golemi)
pub const HOSTILE_SPECIES_COUNT: usize = 2;
pub const SPECIES_CROP_BASE: usize = SPECIES_HOSTILE_BASE + HOSTILE_SPECIES_COUNT; // 81
pub const SPECIES_CROP_STAGE0: usize = SPECIES_CROP_BASE; // 81 (Ekin filizi)
pub const SPECIES_CROP_STAGE1: usize = SPECIES_CROP_BASE + 1; // 82 (Buyuyen ekin)
pub const SPECIES_CROP_STAGE2: usize = SPECIES_CROP_BASE + 2; // 83 (Olgun ekin)
pub const CROP_SPECIES_COUNT: usize = 3;
pub const SPECIES_CAVE_HOSTILE_BASE: usize = SPECIES_CROP_BASE + CROP_SPECIES_COUNT; // 84
pub const SPECIES_ANIMAL_CAVE_CRAWLER: usize = SPECIES_CAVE_HOSTILE_BASE; // 84 (Magara Surungeni)
pub const SPECIES_ANIMAL_CRYSTAL_GOLEM: usize = SPECIES_CAVE_HOSTILE_BASE + 1; // 85 (Kristal Golem)
pub const CAVE_HOSTILE_SPECIES_COUNT: usize = 2;
pub const FLORA_SPECIES_COUNT: usize = SPECIES_CAVE_HOSTILE_BASE + CAVE_HOSTILE_SPECIES_COUNT; // 86

pub const SPECIES_GRASS: usize = 0;
pub const SPECIES_FLOWER: usize = 1;
pub const SPECIES_BUSH: usize = 2;
pub const SPECIES_PINE: usize = 3;
pub const SPECIES_OAK: usize = 4;
pub const SPECIES_JUNGLE: usize = 5;
pub const SPECIES_CACTUS: usize = 6;
pub const SPECIES_BOULDER: usize = 7;
pub const SPECIES_KELP: usize = 11;
pub const SPECIES_CORAL: usize = 12;
pub const SPECIES_DISTANT_TREE: usize = 13;
pub const SPECIES_DISTANT_PINE: usize = 14;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct FloraVertex {
    /// `xyz`: yerel konum (m), `w`: rüzgar esneme katsayısı (`0.0` = kök/gövde/kaya, `1.0` = çimen ucu / yaprak tacı)
    pub pos_wind: [f32; 4],
    /// `xyz`: yüzey normali, `w`: taban->tepe AO (`0.45..1.0`)
    pub norm_ao: [f32; 4],
    /// `rgb`: taban renk, `a`: renk tonlama maskesi (`0.0` = kahverengi gövde sabit kalsın, `1.0` = yaprak/çiçek tonlansın)
    pub color_tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct FloraInstance {
    /// `xyz`: `flora_anchor` referansına göre yerel konum (m), `w`: ölçek
    pub pos_scale: [f32; 4],
    /// `x`: Y-ekseni dönüşü (rad), `yzw`: örnek renk tonu çarpanı (`tint_rgb`)
    pub rot_color: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FloraMeshRange {
    pub index_offset: u32,
    pub index_count: u32,
    pub vertex_offset: i32,
}

pub(super) fn push_tri(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    base_v: u32,
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    wa: f32,
    wb: f32,
    wc: f32,
    ao_a: f32,
    ao_b: f32,
    ao_c: f32,
    col: [f32; 3],
    tint_mask: f32,
) {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let mut n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-5);
    n[0] /= len;
    n[1] /= len;
    n[2] /= len;

    let i0 = (verts.len() as u32) - base_v;
    verts.push(FloraVertex {
        pos_wind: [a[0], a[1], a[2], wa],
        norm_ao: [n[0], n[1], n[2], ao_a],
        color_tint: [col[0], col[1], col[2], tint_mask],
    });
    verts.push(FloraVertex {
        pos_wind: [b[0], b[1], b[2], wb],
        norm_ao: [n[0], n[1], n[2], ao_b],
        color_tint: [col[0], col[1], col[2], tint_mask],
    });
    verts.push(FloraVertex {
        pos_wind: [c[0], c[1], c[2], wc],
        norm_ao: [n[0], n[1], n[2], ao_c],
        color_tint: [col[0], col[1], col[2], tint_mask],
    });
    idxs.extend_from_slice(&[i0, i0 + 1, i0 + 2]);
}

/// Mikro-voksel (`6.25 cm` / `12.5 cm`) dikdörtgen prizma ekler (`y0 <= 0.001` taban rüzgara sabit).
pub(super) fn add_voxel_box(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    base_v: u32,
    cx: f32,
    cz: f32,
    hx: f32,
    hz: f32,
    y0: f32,
    y1: f32,
    w0: f32,
    w1: f32,
    ao0: f32,
    ao1: f32,
    col: [f32; 3],
    tint_mask: f32,
) {
    let x0 = cx - hx;
    let x1 = cx + hx;
    let z0 = cz - hz;
    let z1 = cz + hz;
    let mut push_quad = |p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], wa: f32, wb: f32, wc: f32, wd: f32, aa: f32, ab: f32, ac: f32, ad: f32| {
        push_tri(verts, idxs, base_v, p0, p1, p2, wa, wb, wc, aa, ab, ac, col, tint_mask);
        push_tri(verts, idxs, base_v, p0, p2, p3, wa, wc, wd, aa, ac, ad, col, tint_mask);
    };
    // +Z, -Z, +X, -X, +Y, -Y (alt yüzey dahil tam 3B voksel küp!)
    push_quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], w0, w0, w1, w1, ao0, ao0, ao1, ao1);
    push_quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], w0, w0, w1, w1, ao0, ao0, ao1, ao1);
    push_quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], w0, w0, w1, w1, ao0, ao0, ao1, ao1);
    push_quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], w0, w0, w1, w1, ao0, ao0, ao1, ao1);
    push_quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], w1, w1, w1, w1, ao1, ao1, ao1, ao1);
    push_quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], w0, w0, w0, w0, ao0, ao0, ao0, ao0);
}

/// Gerçek 6.25 cm (`0.0625 m`) tam-sayı 3B voksel küp ızgarası:
/// - Her blok birebir `vox_m × vox_m × vox_m` tam küptür (kesirli/ezik prizma yok, ağaçlarla %100 aynı görsel dil).
/// - Komşu dolu bloklar arasındaki iç yüzler tamamen ayıklanır (sıfır iç üçgen).
/// - Her açık yüz için 3B komşuluk AO'su hesaplanır.
pub(super) struct VoxelPropGrid {
    cells: std::collections::HashMap<(i32, i32, i32), ([f32; 3], f32, f32)>,
}

impl VoxelPropGrid {
    pub(super) fn new() -> Self {
        Self {
            cells: std::collections::HashMap::with_capacity(256),
        }
    }

    #[inline]
    pub(super) fn set(&mut self, x: i32, y: i32, z: i32, col: [f32; 3], tint_mask: f32, wind: f32) {
        self.cells.insert((x, y, z), (col, tint_mask, wind));
    }

    #[inline]
    pub(super) fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        self.cells.contains_key(&(x, y, z))
    }

    pub(super) fn emit(
        &self,
        verts: &mut Vec<FloraVertex>,
        idxs: &mut Vec<u32>,
        base_v: u32,
        vox_m: f32,
    ) {
        if self.cells.is_empty() {
            return;
        }
        let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
        let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
        let (mut min_z, mut max_z) = (i32::MAX, i32::MIN);
        for &(x, y, z) in self.cells.keys() {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            min_z = min_z.min(z);
            max_z = max_z.max(z);
        }
        let y_span = (max_y - min_y + 1).max(1) as f32;
        let has_wind = self.cells.values().any(|&(_, _, w)| w > 0.001);

        // 6 yüz yönü için gerçek 2B Greedy Meshing:
        // Aynı dilimde, aynı renk/tint grubundaki bitişik açık yüzler tek quad'a (2 üçgen) birleştirilir!
        // Çimen sapları gibi dikey kolonlar 12 quad -> 1 quad'a iner; shader v_local_vox 6.25 cm küp tonunu aynen korur.
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct FaceKey {
            r: u8,
            g: u8,
            b: u8,
            tint_q: u8,
            ao_q: u8,
        }

        const DIRS: [([i32; 3], [f32; 3], usize, usize, usize, bool); 6] = [
            // (normal_i, normal_f, slice_axis, u_axis, v_axis, positive_side)
            ([1, 0, 0], [1.0, 0.0, 0.0], 0, 2, 1, true),   // +X (u=Z, v=Y)
            ([-1, 0, 0], [-1.0, 0.0, 0.0], 0, 2, 1, false), // -X
            ([0, 1, 0], [0.0, 1.0, 0.0], 1, 0, 2, true),   // +Y (u=X, v=Z)
            ([0, -1, 0], [0.0, -1.0, 0.0], 1, 0, 2, false), // -Y
            ([0, 0, 1], [0.0, 0.0, 1.0], 2, 0, 1, true),   // +Z (u=X, v=Y)
            ([0, 0, -1], [0.0, 0.0, -1.0], 2, 0, 1, false), // -Z
        ];

        let mins = [min_x, min_y, min_z];
        let maxs = [max_x, max_y, max_z];

        for &(dir, norm, ax_s, ax_u, ax_v, pos_side) in &DIRS {
            let u_min = mins[ax_u];
            let v_min = mins[ax_v];
            let nu = (maxs[ax_u] - u_min + 1) as usize;
            let nv = (maxs[ax_v] - v_min + 1) as usize;
            let mut mask: Vec<Option<(FaceKey, [f32; 3], f32, f32)>> = vec![None; nu * nv];

            for s in mins[ax_s]..=maxs[ax_s] {
                mask.fill(None);
                let mut any = false;
                for v_i in 0..nv {
                    let vc = v_min + v_i as i32;
                    for u_i in 0..nu {
                        let uc = u_min + u_i as i32;
                        let mut p = [0i32; 3];
                        p[ax_s] = s;
                        p[ax_u] = uc;
                        p[ax_v] = vc;
                        let Some(&(col, tint_mask, _wind)) = self.cells.get(&(p[0], p[1], p[2])) else {
                            continue;
                        };
                        let nx = p[0] + dir[0];
                        let ny = p[1] + dir[1];
                        let nz = p[2] + dir[2];
                        if self.contains(nx, ny, nz) {
                            continue;
                        }
                        // Yere gömülü bitki/prop alt yüzlerini (-Y, y <= 0) atla -> sıfır görünmez üçgen
                        if dir[1] < 0 && p[1] <= 0 {
                            continue;
                        }
                        let mut occ = 0u32;
                        if dir[1] == 0 {
                            if self.contains(nx, ny + 1, nz) {
                                occ += 2;
                            }
                            if dir[0] != 0 {
                                if self.contains(nx, ny, nz + 1) { occ += 1; }
                                if self.contains(nx, ny, nz - 1) { occ += 1; }
                            } else {
                                if self.contains(nx + 1, ny, nz) { occ += 1; }
                                if self.contains(nx - 1, ny, nz) { occ += 1; }
                            }
                        } else if dir[1] > 0 {
                            if self.contains(p[0] + 1, p[1] + 1, p[2]) { occ += 1; }
                            if self.contains(p[0] - 1, p[1] + 1, p[2]) { occ += 1; }
                            if self.contains(p[0], p[1] + 1, p[2] + 1) { occ += 1; }
                            if self.contains(p[0], p[1] + 1, p[2] - 1) { occ += 1; }
                        } else {
                            occ = 3;
                        }
                        let h_t = ((p[1] - min_y) as f32 / y_span).clamp(0.0, 1.0);
                        let face_ao = (0.54 + h_t * 0.42 - occ as f32 * 0.085).clamp(0.32, 1.0);
                        // Rüzgarlı uzun dik otlarda dikey birleşmeyi maksimize etmek için AO/renk kuantizasyonu
                        let key = if has_wind && dir[1] == 0 {
                            FaceKey {
                                r: (col[0] * 12.0).round().clamp(0.0, 255.0) as u8,
                                g: (col[1] * 12.0).round().clamp(0.0, 255.0) as u8,
                                b: (col[2] * 12.0).round().clamp(0.0, 255.0) as u8,
                                tint_q: (tint_mask * 4.0).round().clamp(0.0, 255.0) as u8,
                                ao_q: 0, // Köşe yüksekliğinden pürüzsüz AO enterpolasyonu yapılacak
                            }
                        } else {
                            FaceKey {
                                r: (col[0] * 32.0).round().clamp(0.0, 255.0) as u8,
                                g: (col[1] * 32.0).round().clamp(0.0, 255.0) as u8,
                                b: (col[2] * 32.0).round().clamp(0.0, 255.0) as u8,
                                tint_q: (tint_mask * 4.0).round().clamp(0.0, 255.0) as u8,
                                ao_q: (face_ao * 8.0).round().clamp(0.0, 255.0) as u8,
                            }
                        };
                        mask[u_i + v_i * nu] = Some((key, col, tint_mask, face_ao));
                        any = true;
                    }
                }
                if !any {
                    continue;
                }

                // 2B Greedy dikdörtgen birleştirme
                let mut v0 = 0usize;
                while v0 < nv {
                    let mut u0 = 0usize;
                    while u0 < nu {
                        let Some((key, col, tint_mask, face_ao)) = mask[u0 + v0 * nu] else {
                            u0 += 1;
                            continue;
                        };
                        let mut w = 1usize;
                        while u0 + w < nu
                            && mask[(u0 + w) + v0 * nu].is_some_and(|(k2, _, _, _)| k2 == key)
                        {
                            w += 1;
                        }
                        let mut h = 1usize;
                        'grow_h: while v0 + h < nv {
                            for du in 0..w {
                                if !mask[(u0 + du) + (v0 + h) * nu]
                                    .is_some_and(|(k2, _, _, _)| k2 == key)
                                {
                                    break 'grow_h;
                                }
                            }
                            h += 1;
                        }
                        for dv in 0..h {
                            for du in 0..w {
                                mask[(u0 + du) + (v0 + dv) * nu] = None;
                            }
                        }

                        let s_f = (s + if pos_side { 1 } else { 0 }) as f32;
                        let uf0 = (u_min + u0 as i32) as f32;
                        let uf1 = (u_min + (u0 + w) as i32) as f32;
                        let vf0 = (v_min + v0 as i32) as f32;
                        let vf1 = (v_min + (v0 + h) as i32) as f32;

                        // Sağ-elli dışa dönük (CCW) quad köşe sırası
                        let uv_quad: [(f32, f32); 4] = match (ax_s, pos_side) {
                            (0, true) => [(uf1, vf0), (uf0, vf0), (uf0, vf1), (uf1, vf1)],
                            (0, false) => [(uf0, vf0), (uf1, vf0), (uf1, vf1), (uf0, vf1)],
                            (1, true) => [(uf0, vf1), (uf1, vf1), (uf1, vf0), (uf0, vf0)],
                            (1, false) => [(uf0, vf0), (uf1, vf0), (uf1, vf1), (uf0, vf1)],
                            (2, true) => [(uf0, vf0), (uf1, vf0), (uf1, vf1), (uf0, vf1)],
                            _ => [(uf1, vf0), (uf0, vf0), (uf0, vf1), (uf1, vf1)],
                        };

                        let base_idx = (verts.len() as u32) - base_v;
                        for (cu, cv) in uv_quad {
                            let mut pf = [0.0f32; 3];
                            pf[ax_s] = s_f;
                            pf[ax_u] = cu;
                            pf[ax_v] = cv;
                            let ht = ((pf[1] - min_y as f32) / y_span).clamp(0.0, 1.0);
                            let w_vert = if has_wind { (ht * ht).clamp(0.0, 1.0) } else { 0.0 };
                            let ao_vert = if has_wind && dir[1] == 0 {
                                (0.48 + ht * 0.50).clamp(0.32, 1.0)
                            } else {
                                face_ao
                            };
                            verts.push(FloraVertex {
                                pos_wind: [pf[0] * vox_m, pf[1] * vox_m, pf[2] * vox_m, w_vert],
                                norm_ao: [norm[0], norm[1], norm[2], ao_vert],
                                color_tint: [col[0], col[1], col[2], tint_mask],
                            });
                        }
                        idxs.extend_from_slice(&[
                            base_idx,
                            base_idx + 1,
                            base_idx + 2,
                            base_idx,
                            base_idx + 2,
                            base_idx + 3,
                        ]);

                        u0 += w;
                    }
                    v0 += 1;
                }
            }
        }
    }
}

/// 8 biyom bitki/ağaç/kaya türünü tek statik GPU Vertex+Index atlasında üretir.
#[inline]
pub(super) fn finish_species(
    ranges: &mut [FloraMeshRange],
    sp: usize,
    v_start: usize,
    i_start: usize,
    idxs: &[u32],
) {
    ranges[sp] = FloraMeshRange {
        index_offset: i_start as u32,
        index_count: (idxs.len() - i_start) as u32,
        vertex_offset: v_start as i32,
    };
}

/// 8 biyom bitki/ağaç/kaya türünü tek statik GPU Vertex+Index atlasında üretir (diskten yalnızca 1 kez okunur).
pub fn build_flora_mesh_atlas() -> (Vec<FloraVertex>, Vec<u32>, [FloraMeshRange; FLORA_SPECIES_COUNT]) {
    use std::sync::OnceLock;
    static CACHED_ATLAS: OnceLock<(Vec<FloraVertex>, Vec<u32>, [FloraMeshRange; FLORA_SPECIES_COUNT])> =
        OnceLock::new();
    let cached = CACHED_ATLAS.get_or_init(|| {
        let mut verts = Vec::with_capacity(4096);
        let mut idxs = Vec::with_capacity(8192);
        let mut ranges = [FloraMeshRange::default(); FLORA_SPECIES_COUNT];

        plants::append_plants_and_trees(&mut verts, &mut idxs, &mut ranges);
        props_objects::append_props_and_objects(&mut verts, &mut idxs, &mut ranges);
        creatures_vm::append_creatures_and_viewmodel(&mut verts, &mut idxs, &mut ranges);

        creatures_vm::build_drop_pickaxe_mesh(&mut verts, &mut idxs, &mut ranges, SPECIES_DROP_PICKAXE);
        creatures_vm::build_drop_sword_mesh(&mut verts, &mut idxs, &mut ranges, SPECIES_DROP_SWORD);
        creatures_vm::build_drop_shovel_mesh(&mut verts, &mut idxs, &mut ranges, SPECIES_DROP_SHOVEL);
        creatures_vm::build_drop_meat_mesh(&mut verts, &mut idxs, &mut ranges, SPECIES_DROP_MEAT);

        let mut append_animal = |sp: usize, (av, ai): (Vec<FloraVertex>, Vec<u32>)| {
            let v_start = verts.len();
            let i_start = idxs.len();
            verts.extend_from_slice(&av);
            idxs.extend_from_slice(&ai);
            finish_species(&mut ranges, sp, v_start, i_start, &idxs);
        };
        append_animal(SPECIES_ANIMAL_RABBIT, animals::build_animal_rabbit_mesh());
        append_animal(SPECIES_ANIMAL_DEER, animals::build_animal_deer_mesh());
        append_animal(SPECIES_ANIMAL_FISH, animals::build_animal_fish_mesh());
        append_animal(SPECIES_ANIMAL_SHEEP, animals::build_animal_sheep_mesh());
        append_animal(SPECIES_ANIMAL_COW, animals::build_animal_cow_mesh());
        append_animal(SPECIES_PROJECTILE_ARROW, animals::build_projectile_arrow_mesh());
        append_animal(SPECIES_ANIMAL_WOLF, animals::build_wolf_mesh());
        append_animal(SPECIES_ANIMAL_GOLEM, animals::build_stone_golem_mesh());
        drop(append_animal);
        plants::append_crop_species(&mut verts, &mut idxs, &mut ranges);
        for (sp, (av, ai)) in [
            (SPECIES_ANIMAL_CAVE_CRAWLER, animals::build_cave_crawler_mesh()),
            (SPECIES_ANIMAL_CRYSTAL_GOLEM, animals::build_crystal_golem_mesh()),
        ] {
            let v_start = verts.len();
            let i_start = idxs.len();
            verts.extend_from_slice(&av);
            idxs.extend_from_slice(&ai);
            finish_species(&mut ranges, sp, v_start, i_start, &idxs);
        }

        (verts, idxs, ranges)
    });
    cached.clone()
}

