//! 1 km Ada için manzaralı doğuş noktası ve güvenli zemin üstü doğuş kontrolü.

use glam::Vec3;
use mirugeng_voxel::{
    sample_landscape_height_m, EditableMicroWorld, IslandBlueprint, LANDSCAPE_WATER_Y_M,
};

/// 1 km Ada üzerinde seed'e özel çayır–orman kenarında, göl ve ana dağa engelsiz bakan
/// düz ve güvenli `(feet, target)` doğuş ikilisini döndürür.
pub fn find_scenic_spawn(seed: u64) -> (Vec3, Vec3) {
    let bp = IslandBlueprint::from_seed(seed);
    let (mx, mz) = bp.to_world(bp.mtn_main.0, bp.mtn_main.1);
    let mtn_y = sample_landscape_height_m(mx, mz, seed).max(LANDSCAPE_WATER_Y_M + 40.0);
    let (lk_x, lk_z) = bp.to_world(bp.lake.0, bp.lake.1);
    let mut best_score = f32::NEG_INFINITY;
    let (def_x, def_z) = bp.to_world(90.0, 310.0);
    let mut best_pos = Vec3::new(def_x, LANDSCAPE_WATER_Y_M + 12.0, def_z);
    for gz in -18..=20 {
        for gx in -18..=18 {
            let lx = gx as f32 * 22.0;
            let lz = gz as f32 * 22.0;
            let (cx, cz) = bp.to_world(lx, lz);
            let h = sample_landscape_height_m(cx, cz, seed);
            if !(LANDSCAPE_WATER_Y_M + 3.2..=LANDSCAPE_WATER_Y_M + 26.0).contains(&h) {
                continue;
            }
            let hx1 = sample_landscape_height_m(cx + 2.5, cz, seed);
            let hx0 = sample_landscape_height_m(cx - 2.5, cz, seed);
            let hz1 = sample_landscape_height_m(cx, cz + 2.5, seed);
            let hz0 = sample_landscape_height_m(cx, cz - 2.5, seed);
            let slope = ((hx1 - hx0).abs() + (hz1 - hz0).abs()) / 5.0;
            if slope > 0.36 {
                continue;
            }
            let to_mtn = Vec3::new(mx - cx, 0.0, mz - cz);
            let mtn_dist = to_mtn.length();
            if mtn_dist < 80.0 {
                continue;
            }
            let dir_mtn = to_mtn / mtn_dist;
            // Görüş hattı kontrolü: ön planda dağ/ufuk siluetini kesen tepe varsa ağır ceza ver
            let eye_y = h + 2.2;
            let target_y = mtn_y * 0.62;
            let mut vista_penalty = 0.0f32;
            for &probe_d in &[10.0f32, 22.0, 38.0, 60.0] {
                if probe_d >= mtn_dist * 0.8 {
                    break;
                }
                let px = cx + dir_mtn.x * probe_d;
                let pz = cz + dir_mtn.z * probe_d;
                let ph = sample_landscape_height_m(px, pz, seed);
                let ray_y = eye_y + (target_y - eye_y) * (probe_d / mtn_dist);
                if ph > ray_y - 0.8 {
                    vista_penalty += (ph - (ray_y - 0.8)) * 6.0 + 12.0;
                }
            }
            // İç göl kıyısına yakınlık ve gölün bakış yönünde (ön yarım düzlemde) kalması bonusu
            let to_lake = Vec3::new(lk_x - cx, 0.0, lk_z - cz);
            let d_lake = to_lake.length();
            let lake_rim_dist = (d_lake - (bp.lake.2 + 38.0)).abs();
            let lake_bonus = (1.0 - (lake_rim_dist / 160.0)).clamp(0.0, 1.0) * 18.0;
            let lake_in_view = if d_lake > 12.0 {
                (to_lake / d_lake).dot(dir_mtn).clamp(-0.5, 1.0) * 14.0
            } else {
                -10.0
            };
            let elev_bonus = (1.0 - ((h - (LANDSCAPE_WATER_Y_M + 10.0)).abs() / 16.0)).clamp(0.0, 1.0) * 8.0;
            let score = 24.0
                - slope * 42.0
                - vista_penalty
                + elev_bonus
                + lake_bonus
                + lake_in_view;
            if score > best_score {
                best_score = score;
                best_pos = Vec3::new(cx, h + 1.6, cz);
            }
        }
    }
    (best_pos, Vec3::new(mx, mtn_y * 0.62, mz))
}

/// Oyuncunun gerçek LOD 0 voksellerinde blok içine gömülü başlamamasını garanti eder.
pub fn ensure_safe_spawn_above_world(world: &EditableMicroWorld, mut feet: Vec3) -> Vec3 {
    let mut y = feet.y + 4.0;
    let min_y = (feet.y - 6.0).max(LANDSCAPE_WATER_Y_M);
    while y >= min_y {
        if world.is_solid_at(Vec3::new(feet.x, y, feet.z)) {
            feet.y = y + 0.35;
            break;
        }
        y -= mirugeng_voxel::MICRO_VOXEL_M;
    }
    for _ in 0..48 {
        let low_solid = world.is_solid_at(feet + Vec3::Y * 0.25);
        let head_solid = world.is_solid_at(feet + Vec3::Y * 1.55);
        if !low_solid && !head_solid {
            break;
        }
        feet.y += 0.5;
    }
    feet
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_voxel::DEFAULT_WORLD_SEED;

    #[test]
    fn test_find_scenic_spawn_is_above_water_and_surface() {
        for seed in [DEFAULT_WORLD_SEED, 123_456, 987_654_321] {
            let (feet, target) = find_scenic_spawn(seed);
            let surf = sample_landscape_height_m(feet.x, feet.z, seed);
            assert!(
                feet.y >= LANDSCAPE_WATER_Y_M + 2.0,
                "spawn below water for seed {seed}: {}",
                feet.y
            );
            assert!(
                feet.y >= surf + 0.4,
                "spawn buried under surface for seed {seed}: {} < {}",
                feet.y,
                surf
            );
            let to_target = Vec3::new(target.x - feet.x, 0.0, target.z - feet.z);
            let dist = to_target.length();
            assert!(dist > 40.0, "target too close for seed {seed}: {dist}");
            // En az 8 m ön görüş hattı serbest olmalı (göz hizasını kesen ani duvar yok)
            let dir = to_target / dist;
            let eye_y = surf + 2.2;
            let p8 = feet + dir * 8.0;
            let h8 = sample_landscape_height_m(p8.x, p8.z, seed);
            assert!(
                h8 < eye_y + 1.5,
                "8m on gorus hatti kapali (seed {seed}): h8={h8:.1} eye_y={eye_y:.1}"
            );
        }
    }
}
