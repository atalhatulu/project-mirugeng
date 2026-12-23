//! Micro-voxel animal meshes for ambient wildlife (Rabbit, Deer, Fish, Sheep, Cow)
//! and lightweight arrow projectile mesh.
//!
//! Each builder returns local `(vertices, indices)` with indices starting at `0`,
//! facing `+Z` in local space with bottom anchored at `y = 0.0` (land animals)
//! or centered vertically around `y = 0.0` (fish, arrow).

use super::{add_voxel_box, FloraVertex};

/// Rabbit (~0.45m long, upright ears, fluffy tail, sitting paws).
pub(super) fn build_animal_rabbit_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(256);
    let mut idxs = Vec::with_capacity(384);
    let base_v = 0u32;

    let fur = [0.84, 0.78, 0.70];
    let fur_dark = [0.68, 0.60, 0.52];
    let belly = [0.96, 0.94, 0.90];
    let ear_inner = [0.92, 0.68, 0.66];
    let nose = [0.88, 0.54, 0.56];
    let eye = [0.10, 0.08, 0.08];

    // Body
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.11, 0.15, 0.07, 0.25, 0.0, 0.0, 0.86, 0.98, fur, 1.0);
    // Chest / belly accent
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.02, 0.085, 0.10, 0.055, 0.12, 0.0, 0.0, 0.80, 0.92, belly, 0.0);
    // Haunches (hind legs)
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.09, -0.08, 0.045, 0.075, 0.0, 0.16, 0.0, 0.0, 0.82, 0.94, fur_dark, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.09, -0.08, 0.045, 0.075, 0.0, 0.16, 0.0, 0.0, 0.82, 0.94, fur_dark, 1.0);
    // Front paws
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.06, 0.09, 0.032, 0.04, 0.0, 0.08, 0.0, 0.0, 0.78, 0.90, belly, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.06, 0.09, 0.032, 0.04, 0.0, 0.08, 0.0, 0.0, 0.78, 0.90, belly, 0.0);
    // Head
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.14, 0.088, 0.088, 0.19, 0.34, 0.0, 0.0, 0.90, 1.0, fur, 1.0);
    // Snout & nose
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.22, 0.052, 0.035, 0.20, 0.27, 0.0, 0.0, 0.90, 0.98, belly, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.255, 0.022, 0.015, 0.23, 0.255, 0.0, 0.0, 0.95, 1.0, nose, 0.0);
    // Eyes
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.085, 0.17, 0.016, 0.018, 0.265, 0.295, 0.0, 0.0, 0.95, 1.0, eye, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.085, 0.17, 0.016, 0.018, 0.265, 0.295, 0.0, 0.0, 0.95, 1.0, eye, 0.0);
    // Upright ears
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.052, 0.11, 0.028, 0.025, 0.33, 0.50, 0.0, 0.0, 0.92, 1.0, fur, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.052, 0.11, 0.028, 0.025, 0.33, 0.50, 0.0, 0.0, 0.92, 1.0, fur, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.052, 0.128, 0.016, 0.010, 0.35, 0.47, 0.0, 0.0, 0.94, 1.0, ear_inner, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.052, 0.128, 0.016, 0.010, 0.35, 0.47, 0.0, 0.0, 0.94, 1.0, ear_inner, 0.0);
    // Fluffy cotton tail
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.20, 0.052, 0.048, 0.11, 0.20, 0.0, 0.0, 0.92, 1.0, belly, 0.0);

    (verts, idxs)
}

/// Deer (~1.35m tall at antlers, slender legs, warm coat, pale belly, forked antlers).
pub(super) fn build_animal_deer_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(512);
    let mut idxs = Vec::with_capacity(768);
    let base_v = 0u32;

    let coat = [0.64, 0.44, 0.27];
    let coat_dark = [0.46, 0.31, 0.19];
    let belly = [0.90, 0.84, 0.74];
    let hoof = [0.16, 0.13, 0.11];
    let antler = [0.80, 0.73, 0.60];
    let eye = [0.09, 0.08, 0.08];

    // 4 slender legs + hooves
    for (lx, lz) in [(-0.14, 0.28), (0.14, 0.28), (-0.14, -0.28), (0.14, -0.28)] {
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.042, 0.042, 0.0, 0.09, 0.0, 0.0, 0.76, 0.86, hoof, 0.0);
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.038, 0.038, 0.09, 0.56, 0.0, 0.0, 0.82, 0.94, coat_dark, 1.0);
    }

    // Torso
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.0, 0.19, 0.40, 0.52, 0.92, 0.0, 0.0, 0.86, 0.98, coat, 1.0);
    // Pale underside
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.15, 0.32, 0.48, 0.55, 0.0, 0.0, 0.78, 0.88, belly, 0.0);
    // Short tail (white underside)
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.44, 0.048, 0.055, 0.76, 0.90, 0.0, 0.0, 0.90, 1.0, belly, 0.0);
    // Neck
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.36, 0.10, 0.10, 0.84, 1.24, 0.0, 0.0, 0.88, 0.98, coat, 1.0);
    // Head
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.45, 0.115, 0.145, 1.16, 1.38, 0.0, 0.0, 0.92, 1.0, coat, 1.0);
    // Snout
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.62, 0.068, 0.085, 1.18, 1.29, 0.0, 0.0, 0.92, 0.98, coat_dark, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.70, 0.032, 0.022, 1.22, 1.26, 0.0, 0.0, 0.94, 1.0, hoof, 0.0);
    // Eyes
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.112, 0.49, 0.018, 0.022, 1.27, 1.31, 0.0, 0.0, 0.95, 1.0, eye, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.112, 0.49, 0.018, 0.022, 1.27, 1.31, 0.0, 0.0, 0.95, 1.0, eye, 0.0);
    // Ears
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.13, 0.39, 0.055, 0.026, 1.35, 1.44, 0.0, 0.0, 0.92, 1.0, coat_dark, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.13, 0.39, 0.055, 0.026, 1.35, 1.44, 0.0, 0.0, 0.92, 1.0, coat_dark, 1.0);
    // Forked antlers
    for side in [-1.0f32, 1.0f32] {
        let sx = side * 0.085;
        add_voxel_box(&mut verts, &mut idxs, base_v, sx, 0.42, 0.022, 0.022, 1.37, 1.56, 0.0, 0.0, 0.94, 1.0, antler, 0.0);
        add_voxel_box(&mut verts, &mut idxs, base_v, side * 0.15, 0.42, 0.065, 0.020, 1.50, 1.54, 0.0, 0.0, 0.94, 1.0, antler, 0.0);
        add_voxel_box(&mut verts, &mut idxs, base_v, side * 0.20, 0.42, 0.020, 0.020, 1.54, 1.66, 0.0, 0.0, 0.95, 1.0, antler, 0.0);
        add_voxel_box(&mut verts, &mut idxs, base_v, side * 0.13, 0.48, 0.020, 0.055, 1.46, 1.50, 0.0, 0.0, 0.95, 1.0, antler, 0.0);
    }

    (verts, idxs)
}

/// Fish (~0.55m long, streamlined voxel body, dorsal/pectoral fins, forked tail).
pub(super) fn build_animal_fish_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(256);
    let mut idxs = Vec::with_capacity(384);
    let base_v = 0u32;

    let body = [0.30, 0.62, 0.78];
    let back = [0.18, 0.40, 0.56];
    let belly = [0.82, 0.90, 0.94];
    let fin = [0.86, 0.56, 0.30];
    let eye = [0.08, 0.08, 0.10];

    // Core streamlined body (centered at y=0)
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.02, 0.068, 0.17, -0.08, 0.08, 0.0, 0.0, 0.88, 0.98, body, 1.0);
    // Darker dorsal stripe
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.02, 0.056, 0.15, 0.06, 0.105, 0.0, 0.0, 0.90, 1.0, back, 1.0);
    // Pale belly
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.02, 0.052, 0.13, -0.105, -0.06, 0.0, 0.0, 0.80, 0.90, belly, 0.0);
    // Snout
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.21, 0.048, 0.045, -0.055, 0.055, 0.0, 0.0, 0.90, 1.0, body, 1.0);
    // Eyes
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.068, 0.13, 0.014, 0.018, 0.01, 0.045, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.068, 0.13, 0.014, 0.018, 0.01, 0.045, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    // Dorsal fin
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.014, 0.085, 0.10, 0.18, 0.0, 0.0, 0.92, 1.0, fin, 0.0);
    // Pectoral fins
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.105, 0.04, 0.048, 0.042, -0.025, 0.01, 0.0, 0.0, 0.90, 0.98, fin, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.105, 0.04, 0.048, 0.042, -0.025, 0.01, 0.0, 0.0, 0.90, 0.98, fin, 0.0);
    // Tail peduncle & forked caudal fin
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.18, 0.036, 0.055, -0.048, 0.048, 0.0, 0.0, 0.86, 0.96, body, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.26, 0.014, 0.042, 0.015, 0.105, 0.0, 0.0, 0.92, 1.0, fin, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.26, 0.014, 0.042, -0.105, -0.015, 0.0, 0.0, 0.92, 1.0, fin, 0.0);

    (verts, idxs)
}

/// Sheep (~1.0m tall, fluffy cream wool fleece, dark face/ears/legs, stubby tail).
pub(super) fn build_animal_sheep_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(512);
    let mut idxs = Vec::with_capacity(768);
    let base_v = 0u32;

    let wool = [0.93, 0.91, 0.85];
    let wool_hi = [0.98, 0.96, 0.92];
    let wool_shade = [0.82, 0.79, 0.72];
    let skin = [0.24, 0.21, 0.19];
    let hoof = [0.12, 0.10, 0.09];
    let nose = [0.76, 0.56, 0.54];
    let eye = [0.06, 0.06, 0.07];

    // 4 short sturdy legs with dark hooves
    for (lx, lz) in [(-0.16, 0.24), (0.16, 0.24), (-0.16, -0.24), (0.16, -0.24)] {
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.056, 0.056, 0.0, 0.08, 0.0, 0.0, 0.74, 0.84, hoof, 0.0);
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.052, 0.052, 0.08, 0.36, 0.0, 0.0, 0.80, 0.92, skin, 0.0);
        // Fluffy wool cuff around upper leg
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.074, 0.074, 0.29, 0.39, 0.0, 0.0, 0.84, 0.94, wool_shade, 1.0);
    }

    // Core fluffy fleece body + rounded puff layers
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.27, 0.38, 0.34, 0.82, 0.0, 0.0, 0.86, 0.98, wool, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.22, 0.33, 0.80, 0.90, 0.0, 0.0, 0.94, 1.0, wool_hi, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.02, 0.22, 0.32, 0.28, 0.36, 0.0, 0.0, 0.76, 0.86, wool_shade, 1.0);
    // Side wool puffs for recognizable silhouette
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.28, -0.02, 0.045, 0.29, 0.42, 0.74, 0.0, 0.0, 0.84, 0.96, wool_hi, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.28, -0.02, 0.045, 0.29, 0.42, 0.74, 0.0, 0.0, 0.84, 0.96, wool_hi, 1.0);
    // Fluffy stubby tail
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.43, 0.085, 0.075, 0.56, 0.73, 0.0, 0.0, 0.88, 0.98, wool_hi, 1.0);

    // Woolly neck ruff
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.33, 0.16, 0.11, 0.56, 0.86, 0.0, 0.0, 0.88, 0.98, wool, 1.0);
    // Dark head + wool cap
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.47, 0.135, 0.145, 0.58, 0.84, 0.0, 0.0, 0.88, 0.98, skin, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.44, 0.15, 0.11, 0.81, 0.92, 0.0, 0.0, 0.94, 1.0, wool_hi, 1.0);
    // Snout & nose
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.62, 0.088, 0.06, 0.59, 0.71, 0.0, 0.0, 0.90, 0.98, skin, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.68, 0.042, 0.02, 0.62, 0.66, 0.0, 0.0, 0.94, 1.0, nose, 0.0);
    // Eyes
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.132, 0.52, 0.018, 0.024, 0.70, 0.74, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.132, 0.52, 0.018, 0.024, 0.70, 0.74, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    // Drooping side ears
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.18, 0.42, 0.06, 0.032, 0.70, 0.78, 0.0, 0.0, 0.88, 0.96, skin, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.18, 0.42, 0.06, 0.032, 0.70, 0.78, 0.0, 0.0, 0.88, 0.96, skin, 0.0);

    (verts, idxs)
}

/// Cow (~1.42m tall, sturdy spotted brown/white hide, broad snout, short horns, udder, tail).
pub(super) fn build_animal_cow_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(640);
    let mut idxs = Vec::with_capacity(960);
    let base_v = 0u32;

    let hide_white = [0.92, 0.90, 0.86];
    let hide_brown = [0.38, 0.24, 0.14];
    let hide_dark = [0.24, 0.15, 0.09];
    let muzzle = [0.84, 0.66, 0.62];
    let udder = [0.90, 0.68, 0.68];
    let horn = [0.86, 0.81, 0.68];
    let hoof = [0.14, 0.12, 0.10];
    let eye = [0.06, 0.06, 0.07];

    // 4 sturdy legs + hooves
    for (lx, lz) in [(-0.22, 0.36), (0.22, 0.36), (-0.22, -0.36), (0.22, -0.36)] {
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.075, 0.075, 0.0, 0.10, 0.0, 0.0, 0.74, 0.84, hoof, 0.0);
        let leg_col = if lx < 0.0 && lz > 0.0 { hide_white } else { hide_brown };
        add_voxel_box(&mut verts, &mut idxs, base_v, lx, lz, 0.070, 0.070, 0.10, 0.54, 0.0, 0.0, 0.80, 0.92, leg_col, 1.0);
    }

    // Broad barrel torso
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.0, 0.33, 0.52, 0.50, 1.12, 0.0, 0.0, 0.86, 0.98, hide_white, 1.0);
    // Brown hide patches (asymmetric recognizable spots)
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.332, 0.14, 0.018, 0.21, 0.68, 1.08, 0.0, 0.0, 0.90, 0.98, hide_brown, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.332, -0.18, 0.018, 0.22, 0.62, 1.04, 0.0, 0.0, 0.90, 0.98, hide_brown, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.04, 0.18, 0.24, 0.18, 1.11, 1.138, 0.0, 0.0, 0.95, 1.0, hide_brown, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.10, -0.26, 0.18, 0.16, 1.11, 1.136, 0.0, 0.0, 0.94, 1.0, hide_dark, 0.0);
    // Udder
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.24, 0.13, 0.12, 0.39, 0.51, 0.0, 0.0, 0.80, 0.90, udder, 0.0);
    // Tail + dark tuft
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.56, 0.036, 0.036, 0.60, 1.02, 0.0, 0.0, 0.86, 0.96, hide_white, 1.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.57, 0.048, 0.046, 0.46, 0.61, 0.0, 0.0, 0.82, 0.92, hide_dark, 0.0);

    // Thick neck
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.49, 0.20, 0.13, 0.72, 1.16, 0.0, 0.0, 0.88, 0.98, hide_brown, 1.0);
    // Head
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.66, 0.20, 0.19, 0.84, 1.24, 0.0, 0.0, 0.90, 1.0, hide_brown, 1.0);
    // White forehead blaze
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.845, 0.08, 0.022, 0.98, 1.20, 0.0, 0.0, 0.94, 1.0, hide_white, 0.0);
    // Broad pale muzzle + nostrils
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.85, 0.155, 0.085, 0.83, 0.99, 0.0, 0.0, 0.92, 0.99, muzzle, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.075, 0.935, 0.026, 0.014, 0.89, 0.93, 0.0, 0.0, 0.94, 1.0, hoof, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.075, 0.935, 0.026, 0.014, 0.89, 0.93, 0.0, 0.0, 0.94, 1.0, hoof, 0.0);
    // Eyes
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.198, 0.72, 0.020, 0.028, 1.04, 1.09, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.198, 0.72, 0.020, 0.028, 1.04, 1.09, 0.0, 0.0, 0.96, 1.0, eye, 0.0);
    // Ears
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.25, 0.60, 0.072, 0.036, 1.06, 1.16, 0.0, 0.0, 0.88, 0.96, hide_dark, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.25, 0.60, 0.072, 0.036, 1.06, 1.16, 0.0, 0.0, 0.88, 0.96, hide_dark, 0.0);
    // Short upward horns
    add_voxel_box(&mut verts, &mut idxs, base_v, -0.18, 0.64, 0.032, 0.032, 1.23, 1.38, 0.0, 0.0, 0.95, 1.0, horn, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.18, 0.64, 0.032, 0.032, 1.23, 1.38, 0.0, 0.0, 0.95, 1.0, horn, 0.0);

    (verts, idxs)
}

/// Arrow projectile (~0.72m long, wooden shaft, stone tip, crossed fletching feathers, facing `+Z`).
pub(super) fn build_projectile_arrow_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(128);
    let mut idxs = Vec::with_capacity(192);
    let base_v = 0u32;

    let shaft = [0.56, 0.39, 0.21];
    let tip = [0.68, 0.70, 0.74];
    let feather = [0.94, 0.92, 0.88];

    // Wooden shaft
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.0, 0.016, 0.30, -0.016, 0.016, 0.0, 0.0, 0.90, 0.98, shaft, 0.0);
    // Stone arrowhead (+Z front)
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.31, 0.032, 0.045, -0.018, 0.018, 0.0, 0.0, 0.94, 1.0, tip, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, 0.37, 0.016, 0.030, -0.012, 0.012, 0.0, 0.0, 0.96, 1.0, tip, 0.0);
    // Crossed fletching feathers (-Z tail)
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.26, 0.056, 0.070, -0.008, 0.008, 0.0, 0.0, 0.94, 1.0, feather, 0.0);
    add_voxel_box(&mut verts, &mut idxs, base_v, 0.0, -0.26, 0.008, 0.070, -0.056, 0.056, 0.0, 0.0, 0.94, 1.0, feather, 0.0);

    (verts, idxs)
}
