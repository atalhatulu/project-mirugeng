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

/// Appends an axis-aligned box whose corners sit strictly on the `0.0625 m` (`6.25 cm`) grid.
#[inline]
#[allow(clippy::too_many_arguments)]
fn add_grid_box(
    verts: &mut Vec<FloraVertex>,
    idxs: &mut Vec<u32>,
    base_v: u32,
    x0_q: i32,
    y0_q: i32,
    z0_q: i32,
    x1_q: i32,
    y1_q: i32,
    z1_q: i32,
    ao0: f32,
    ao1: f32,
    col: [f32; 3],
    tint_mask: f32,
) {
    const UNIT_M: f32 = 0.0625;
    let x0 = x0_q as f32 * UNIT_M;
    let x1 = x1_q as f32 * UNIT_M;
    let y0 = y0_q as f32 * UNIT_M;
    let y1 = y1_q as f32 * UNIT_M;
    let z0 = z0_q as f32 * UNIT_M;
    let z1 = z1_q as f32 * UNIT_M;
    add_voxel_box(
        verts,
        idxs,
        base_v,
        (x0 + x1) * 0.5,
        (z0 + z1) * 0.5,
        (x1 - x0) * 0.5,
        (z1 - z0) * 0.5,
        y0,
        y1,
        0.0,
        0.0,
        ao0,
        ao1,
        col,
        tint_mask,
    );
}

/// Night Wolf (~1.0 m tall at ear tips, ~1.94 m nose-to-tail, charcoal fur, snout, pointed ears, bushy tail, glowing amber eyes).
/// All vertex coordinates sit strictly on the `0.0625 m` voxel grid.
pub(super) fn build_wolf_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(512);
    let mut idxs = Vec::with_capacity(768);
    let base_v = 0u32;

    let fur_dark = [0.21, 0.22, 0.25];
    let fur_mid = [0.30, 0.31, 0.35];
    let fur_ruff = [0.39, 0.40, 0.43];
    let belly = [0.50, 0.49, 0.48];
    let paw = [0.14, 0.14, 0.17];
    let nose = [0.08, 0.08, 0.10];
    let ear_inner = [0.36, 0.24, 0.24];
    let eye_amber = [1.0, 0.76, 0.14];

    // 4 legs + dark paws (anchored at y = 0)
    for (x0, x1, z0, z1) in [
        (-4, -2, 4, 6),
        (2, 4, 4, 6),
        (-4, -2, -6, -4),
        (2, 4, -6, -4),
    ] {
        add_grid_box(&mut verts, &mut idxs, base_v, x0, 0, z0, x1, 2, z1, 0.76, 0.86, paw, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, x0, 2, z0, x1, 7, z1, 0.82, 0.94, fur_dark, 1.0);
    }

    // Core torso + raised shaggy shoulder ruff
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 6, -7, 3, 11, 5, 0.84, 0.96, fur_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 6, 1, 4, 12, 7, 0.86, 0.98, fur_ruff, 1.0);
    // Darker spine stripe
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 11, -6, 1, 12, 2, 0.90, 0.98, fur_dark, 1.0);
    // Pale underbelly
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 5, -6, 2, 6, 4, 0.76, 0.86, belly, 1.0);

    // Thick neck & head
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 9, 5, 3, 13, 8, 0.88, 0.98, fur_ruff, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 9, 6, 3, 14, 11, 0.90, 1.0, fur_mid, 1.0);
    // Cheek ruff flares
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 9, 6, -3, 12, 8, 0.88, 0.96, fur_ruff, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 3, 9, 6, 4, 12, 8, 0.88, 0.96, fur_ruff, 1.0);
    // Brow ridge
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 13, 7, 3, 14, 11, 0.92, 1.0, fur_dark, 1.0);

    // Elongated snout + jaw + nose tip
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 9, 11, 2, 12, 14, 0.90, 0.98, fur_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 11, 11, 1, 12, 15, 0.92, 0.99, fur_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 9, 14, 1, 11, 15, 0.90, 0.96, belly, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 10, 15, 1, 12, 16, 0.95, 1.0, nose, 0.0);

    // Glowing amber eyes (kept untinted so eyes stay bright ember-yellow during hits/night)
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 12, 11, -2, 13, 12, 1.0, 1.0, eye_amber, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 12, 11, 3, 13, 12, 1.0, 1.0, eye_amber, 0.0);

    // Pointed upright ears
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 14, 7, -2, 16, 9, 0.92, 1.0, fur_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 14, 7, 3, 16, 9, 0.92, 1.0, fur_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 14, 9, -2, 15, 10, 0.94, 1.0, ear_inner, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 14, 9, 3, 15, 10, 0.94, 1.0, ear_inner, 0.0);

    // Bushy stepped tail angled upward behind rump
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 9, -10, 1, 11, -7, 0.86, 0.94, fur_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 10, -13, 2, 12, -9, 0.88, 0.96, fur_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 11, -15, 1, 13, -12, 0.90, 0.98, fur_ruff, 1.0);

    (verts, idxs)
}

/// Stone Golem (~2.125 m tall, ~1.75 m broad shoulders, mossy carved stone, massive arms, glowing ember rune core & eyes).
/// All vertex coordinates sit strictly on the `0.0625 m` voxel grid.
pub(super) fn build_stone_golem_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(640);
    let mut idxs = Vec::with_capacity(960);
    let base_v = 0u32;

    let stone_dark = [0.28, 0.29, 0.30];
    let stone_mid = [0.42, 0.43, 0.45];
    let stone_hi = [0.54, 0.55, 0.56];
    let moss_dark = [0.21, 0.35, 0.18];
    let moss_mid = [0.30, 0.48, 0.23];
    let rune_ember = [1.0, 0.44, 0.10];

    // Heavy pillar legs & broad stone feet (anchored at y = 0)
    for (fx0, fx1, lx0, lx1) in [(-6, -2, -5, -2), (2, 6, 2, 5)] {
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 0, -3, fx1, 2, 4, 0.72, 0.82, stone_dark, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, lx0, 2, -3, lx1, 9, 3, 0.78, 0.90, stone_mid, 1.0);
    }

    // Hip / pelvis slab
    add_grid_box(&mut verts, &mut idxs, base_v, -6, 9, -4, 6, 13, 4, 0.78, 0.88, stone_dark, 1.0);
    // Moss apron accent on hip
    add_grid_box(&mut verts, &mut idxs, base_v, -6, 12, 3, -1, 13, 5, 0.86, 0.94, moss_dark, 1.0);

    // Massive carved stone torso
    add_grid_box(&mut verts, &mut idxs, base_v, -9, 13, -6, 9, 26, 6, 0.84, 0.98, stone_mid, 1.0);
    // Raised armored chest plate
    add_grid_box(&mut verts, &mut idxs, base_v, -7, 15, 6, 7, 24, 7, 0.90, 1.0, stone_hi, 1.0);
    // Glowing ember rune core embedded in chest
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 18, 7, 2, 22, 8, 1.0, 1.0, rune_ember, 0.0);

    // Broad shoulder boulders
    add_grid_box(&mut verts, &mut idxs, base_v, -11, 21, -5, -6, 28, 5, 0.88, 1.0, stone_hi, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 6, 21, -5, 11, 28, 5, 0.88, 1.0, stone_hi, 1.0);
    // Draped moss patches across shoulders & upper back
    add_grid_box(&mut verts, &mut idxs, base_v, -11, 27, -4, -6, 29, 3, 0.92, 1.0, moss_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 6, 27, -3, 10, 29, 4, 0.92, 1.0, moss_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 22, -7, 4, 26, -6, 0.86, 0.96, moss_dark, 1.0);

    // Thick heavy arms & oversized boulder fists
    for (ax0, ax1, fx0, fx1) in [(-13, -9, -14, -9), (9, 13, 9, 14)] {
        add_grid_box(&mut verts, &mut idxs, base_v, ax0, 14, -3, ax1, 25, 3, 0.82, 0.94, stone_mid, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 5, -3, fx1, 14, 4, 0.78, 0.92, stone_dark, 1.0);
        // Knuckle ridge on fist front
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 6, 4, fx1, 9, 5, 0.84, 0.94, stone_hi, 1.0);
    }

    // Moss patch on left forearm
    add_grid_box(&mut verts, &mut idxs, base_v, -14, 13, -2, -10, 15, 3, 0.88, 0.96, moss_mid, 1.0);

    // Recessed heavy stone head sitting forward on shoulders
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 25, -2, 5, 33, 7, 0.88, 1.0, stone_mid, 1.0);
    // Heavy stone brow ridge
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 30, 5, 5, 33, 8, 0.92, 1.0, stone_hi, 1.0);
    // Moss crown on top of head
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 33, -1, 3, 34, 5, 0.94, 1.0, moss_mid, 1.0);
    // Glowing ember/rune eyes tucked under the brow
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 28, 7, -2, 30, 8, 1.0, 1.0, rune_ember, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 28, 7, 4, 30, 8, 1.0, 1.0, rune_ember, 0.0);

    (verts, idxs)
}

/// Underground Cave Crawler (~0.625 m tall, ~1.0 m long, ~1.125 m leg span).
/// Chitinous obsidian-violet arachnid with 6 splayed legs, forward mandibles, and glowing violet-magenta eyes.
/// All vertex coordinates sit strictly on the `0.0625 m` voxel grid.
pub(super) fn build_cave_crawler_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(640);
    let mut idxs = Vec::with_capacity(960);
    let base_v = 0u32;

    let chitin_dark = [0.14, 0.12, 0.19];
    let chitin_mid = [0.22, 0.18, 0.28];
    let chitin_ridge = [0.30, 0.24, 0.37];
    let mandible = [0.42, 0.34, 0.44];
    let eye_glow = [1.0, 0.32, 0.88];

    // Segmented low-slung abdomen (rear)
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 3, -8, 4, 8, -2, 0.78, 0.94, chitin_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 8, -7, 3, 10, -3, 0.86, 0.98, chitin_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 9, -6, 1, 10, -4, 0.92, 1.0, chitin_ridge, 1.0);

    // Thorax / mid carapace
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 3, -2, 3, 8, 4, 0.82, 0.96, chitin_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 7, -1, 2, 9, 3, 0.88, 1.0, chitin_ridge, 1.0);

    // Low head & forward mandibles
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 2, 4, 3, 7, 7, 0.84, 0.96, chitin_dark, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 2, 7, -1, 4, 9, 0.90, 1.0, mandible, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 1, 2, 7, 3, 4, 9, 0.90, 1.0, mandible, 1.0);

    // 4 glowing violet-magenta eyes (untinted so they pierce cave darkness)
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 5, 7, -2, 6, 8, 1.0, 1.0, eye_glow, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 5, 7, 0, 6, 8, 1.0, 1.0, eye_glow, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 0, 5, 7, 1, 6, 8, 1.0, 1.0, eye_glow, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 5, 7, 3, 6, 8, 1.0, 1.0, eye_glow, 0.0);

    // 6 splayed segmented legs anchored at y = 0
    for z_q in [-5i32, 0, 4] {
        // Left side (-X)
        add_grid_box(&mut verts, &mut idxs, base_v, -6, 5, z_q - 1, -3, 7, z_q + 1, 0.80, 0.92, chitin_mid, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, -9, 3, z_q - 1, -6, 6, z_q + 1, 0.76, 0.88, chitin_ridge, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, -9, 0, z_q - 1, -7, 4, z_q + 1, 0.70, 0.82, chitin_dark, 1.0);
        // Right side (+X)
        add_grid_box(&mut verts, &mut idxs, base_v, 3, 5, z_q - 1, 6, 7, z_q + 1, 0.80, 0.92, chitin_mid, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, 6, 3, z_q - 1, 9, 6, z_q + 1, 0.76, 0.88, chitin_ridge, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, 7, 0, z_q - 1, 9, 4, z_q + 1, 0.70, 0.82, chitin_dark, 1.0);
    }

    (verts, idxs)
}

/// Deep Crystal Golem (~2.375 m tall, ~1.875 m wide shoulders).
/// Dark deepslate/basalt colossus bristling with glowing cyan-teal crystal clusters.
/// All vertex coordinates sit strictly on the `0.0625 m` voxel grid.
pub(super) fn build_crystal_golem_mesh() -> (Vec<FloraVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(896);
    let mut idxs = Vec::with_capacity(1344);
    let base_v = 0u32;

    let slate_dark = [0.16, 0.18, 0.22];
    let slate_mid = [0.26, 0.29, 0.34];
    let slate_hi = [0.35, 0.39, 0.45];
    let crys_main = [0.18, 0.92, 1.0];
    let crys_bright = [0.42, 0.98, 1.0];

    // Heavy pillar legs & deepslate feet (anchored at y = 0)
    for (fx0, fx1, lx0, lx1) in [(-7, -2, -6, -2), (2, 7, 2, 6)] {
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 0, -4, fx1, 2, 4, 0.70, 0.82, slate_dark, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, lx0, 2, -3, lx1, 10, 3, 0.76, 0.90, slate_mid, 1.0);
    }
    // Small shin crystal accents
    add_grid_box(&mut verts, &mut idxs, base_v, -6, 4, 3, -4, 7, 4, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 4, 5, 3, 6, 8, 4, 1.0, 1.0, crys_main, 0.0);

    // Pelvis slab
    add_grid_box(&mut verts, &mut idxs, base_v, -7, 10, -4, 7, 14, 4, 0.76, 0.88, slate_dark, 1.0);

    // Towering carved deepslate torso
    add_grid_box(&mut verts, &mut idxs, base_v, -10, 14, -6, 10, 28, 6, 0.82, 0.98, slate_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -8, 16, 6, 8, 26, 7, 0.88, 1.0, slate_hi, 1.0);
    // Glowing cyan crystal heart core
    add_grid_box(&mut verts, &mut idxs, base_v, -3, 18, 7, 3, 24, 8, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -1, 19, 8, 1, 23, 9, 1.0, 1.0, crys_bright, 0.0);

    // Broad armored shoulders
    add_grid_box(&mut verts, &mut idxs, base_v, -12, 22, -6, -7, 30, 6, 0.86, 1.0, slate_hi, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 7, 22, -6, 12, 30, 6, 0.86, 1.0, slate_hi, 1.0);
    // Protruding shoulder crystal clusters
    add_grid_box(&mut verts, &mut idxs, base_v, -12, 30, -2, -9, 36, 2, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -15, 28, -1, -12, 33, 2, 1.0, 1.0, crys_bright, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 9, 30, -2, 12, 37, 2, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 12, 28, -1, 15, 33, 2, 1.0, 1.0, crys_bright, 0.0);

    // Back dorsal crystal spines
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 21, -10, -2, 29, -6, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 1, 23, -11, 4, 33, -6, 1.0, 1.0, crys_bright, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 17, -9, 1, 23, -6, 1.0, 1.0, crys_main, 0.0);

    // Massive arms & crystal-studded fists
    for (ax0, ax1, fx0, fx1) in [(-14, -10, -15, -10), (10, 14, 10, 15)] {
        add_grid_box(&mut verts, &mut idxs, base_v, ax0, 14, -3, ax1, 26, 3, 0.80, 0.94, slate_mid, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 4, -4, fx1, 14, 4, 0.76, 0.90, slate_dark, 1.0);
        add_grid_box(&mut verts, &mut idxs, base_v, fx0, 6, 4, fx1, 10, 5, 1.0, 1.0, crys_main, 0.0);
    }

    // Deepslate head & crystal crown
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 27, -2, 5, 35, 7, 0.86, 1.0, slate_mid, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -5, 32, 5, 5, 35, 8, 0.92, 1.0, slate_hi, 1.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -2, 35, -1, 2, 38, 3, 1.0, 1.0, crys_bright, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 34, 0, -2, 37, 2, 1.0, 1.0, crys_main, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 2, 34, 0, 4, 37, 2, 1.0, 1.0, crys_main, 0.0);
    // Glowing cyan eyes
    add_grid_box(&mut verts, &mut idxs, base_v, -4, 30, 7, -1, 32, 8, 1.0, 1.0, crys_bright, 0.0);
    add_grid_box(&mut verts, &mut idxs, base_v, 1, 30, 7, 4, 32, 8, 1.0, 1.0, crys_bright, 0.0);

    (verts, idxs)
}
