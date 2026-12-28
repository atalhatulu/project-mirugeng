//! Startup CPU software rasterizer that bakes every 3D voxel tree variant (`TREE_KIND_COUNT = 15`)
//! into a `96×96` RGBA8 `TYPE_2D_ARRAY` texture so distant billboards match the exact 3D silhouettes,
//! bark trunks, foliage clusters, and gaps between voxel cubes.

use ash::vk;
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, AllocationScheme};
use gpu_allocator::MemoryLocation;

use crate::context::VulkanContext;
use crate::flora::{FloraMeshRange, FloraVertex, TREE_ATLAS_SLOTS, TREE_KIND_COUNT, TREE_LOD_COUNT};

use super::GpuBuf;

pub(in crate::mesh_pipeline) const SPRITE_DIM: usize = 128;
pub(in crate::mesh_pipeline) const YAW_COUNT: usize = 6;
pub(in crate::mesh_pipeline) const PITCH_COUNT: usize = 3;
pub(in crate::mesh_pipeline) const SPRITE_LAYERS: usize =
    TREE_KIND_COUNT * PITCH_COUNT * YAW_COUNT;

pub(in crate::mesh_pipeline) struct TreeSpriteAtlas {
    image: vk::Image,
    pub(in crate::mesh_pipeline) view: vk::ImageView,
    alloc: Option<Allocation>,
    norm_image: vk::Image,
    pub(in crate::mesh_pipeline) norm_view: vk::ImageView,
    norm_alloc: Option<Allocation>,
    pub(in crate::mesh_pipeline) sampler: vk::Sampler,
}

impl TreeSpriteAtlas {
    fn create_array_image(
        ctx: &VulkanContext,
        name: &'static str,
    ) -> Result<(vk::Image, vk::ImageView, Allocation), String> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D {
                width: SPRITE_DIM as u32,
                height: SPRITE_DIM as u32,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(SPRITE_LAYERS as u32)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image = unsafe {
            ctx.device
                .create_image(&info, None)
                .map_err(|e| format!("{name} image hatasi: {e}"))?
        };
        let req = unsafe { ctx.device.get_image_memory_requirements(image) };
        let alloc = ctx
            .allocator
            .lock()
            .unwrap()
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })
            .map_err(|e| format!("{name} alloc hatasi: {e}"))?;
        unsafe {
            ctx.device
                .bind_image_memory(image, alloc.memory(), alloc.offset())
                .map_err(|e| format!("{name} bind hatasi: {e}"))?;
        }

        let sub = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(0)
            .level_count(1)
            .base_array_layer(0)
            .layer_count(SPRITE_LAYERS as u32);
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
            .format(vk::Format::R8G8B8A8_UNORM)
            .subresource_range(sub);
        let view = unsafe {
            ctx.device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("{name} view hatasi: {e}"))?
        };
        Ok((image, view, alloc))
    }

    /// Creates empty `128×128×270` RGBA8 `TYPE_2D_ARRAY` albedo & normal+AO textures
    /// so `set = 0, binding = 17` and `18` are valid before `set_extra_flora_tree_meshes` runs.
    pub(in crate::mesh_pipeline) fn create(ctx: &VulkanContext) -> Result<Self, String> {
        let (image, view, alloc) = Self::create_array_image(ctx, "tree_sprite_array")?;
        let (norm_image, norm_view, norm_alloc) =
            Self::create_array_image(ctx, "tree_normal_array")?;

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe {
            ctx.device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("TreeSprite sampler hatasi: {e}"))?
        };

        let atlas = Self {
            image,
            view,
            alloc: Some(alloc),
            norm_image,
            norm_view,
            norm_alloc: Some(norm_alloc),
            sampler,
        };
        let empty = vec![0u8; SPRITE_DIM * SPRITE_DIM * 4 * SPRITE_LAYERS];
        atlas.upload_bytes(ctx, atlas.image, &empty)?;
        let mut neutral_norm = vec![0u8; SPRITE_DIM * SPRITE_DIM * 4 * SPRITE_LAYERS];
        for px in neutral_norm.chunks_exact_mut(4) {
            px[0] = 128;
            px[1] = 255;
            px[2] = 128;
            px[3] = 255;
        }
        atlas.upload_bytes(ctx, atlas.norm_image, &neutral_norm)?;
        Ok(atlas)
    }

    pub(in crate::mesh_pipeline) fn bake_from_tree_meshes(
        &self,
        ctx: &VulkanContext,
        tree_verts: &[FloraVertex],
        tree_idxs: &[u32],
        tree_ranges: &[FloraMeshRange; TREE_ATLAS_SLOTS],
    ) -> Result<(), String> {
        let (bytes, norm_bytes) = rasterize_tree_sprite_array(tree_verts, tree_idxs, tree_ranges);
        if let Ok(path) = std::env::var("MIRUGENG_DUMP_TREE_SPRITES") {
            let cols = YAW_COUNT;
            let rows = TREE_KIND_COUNT * PITCH_COUNT;
            let w = cols * SPRITE_DIM;
            let h = rows * SPRITE_DIM;
            let mut rgb = vec![0u8; w * h * 3];
            for layer in 0..SPRITE_LAYERS {
                let lx = (layer % cols) * SPRITE_DIM;
                let ly = (layer / cols) * SPRITE_DIM;
                let src_base = layer * SPRITE_DIM * SPRITE_DIM * 4;
                for y in 0..SPRITE_DIM {
                    for x in 0..SPRITE_DIM {
                        let si = src_base + (y * SPRITE_DIM + x) * 4;
                        let di = ((ly + y) * w + (lx + x)) * 3;
                        let a = bytes[si + 3] as f32 / 255.0;
                        rgb[di] = (bytes[si] as f32 * a + 28.0 * (1.0 - a)) as u8;
                        rgb[di + 1] = (bytes[si + 1] as f32 * a + 34.0 * (1.0 - a)) as u8;
                        rgb[di + 2] = (bytes[si + 2] as f32 * a + 44.0 * (1.0 - a)) as u8;
                    }
                }
            }
            let header = format!("P6\n{} {}\n255\n", w, h);
            let mut data = Vec::with_capacity(header.len() + rgb.len());
            data.extend_from_slice(header.as_bytes());
            data.extend_from_slice(&rgb);
            let _ = std::fs::write(path, data);
        }
        if let Ok(path) = std::env::var("MIRUGENG_DUMP_TREE_COMPARE") {
            let cmp = render_lod0_vs_billboard_compare(tree_verts, tree_idxs, tree_ranges, &bytes);
            let _ = std::fs::write(path, cmp);
        }
        self.upload_bytes(ctx, self.image, &bytes)?;
        self.upload_bytes(ctx, self.norm_image, &norm_bytes)
    }

    fn upload_bytes(
        &self,
        ctx: &VulkanContext,
        target_image: vk::Image,
        bytes: &[u8],
    ) -> Result<(), String> {
        let mut staging = GpuBuf::create(
            ctx,
            bytes.len() as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
            MemoryLocation::CpuToGpu,
            "tree_sprite_staging",
        )?;
        if let Some(a) = staging.allocation.as_mut() {
            if let Some(m) = a.mapped_slice_mut() {
                m[..bytes.len()].copy_from_slice(bytes);
            }
        }

        let sub = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(0)
            .level_count(1)
            .base_array_layer(0)
            .layer_count(SPRITE_LAYERS as u32);

        let upload_res = ctx.execute_immediate(|cmd| unsafe {
            let to_dst = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::empty())
                .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .image(target_image)
                .subresource_range(sub);
            ctx.device.cmd_pipeline_barrier2(
                cmd,
                &vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_dst)),
            );

            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: SPRITE_LAYERS as u32,
                })
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width: SPRITE_DIM as u32,
                    height: SPRITE_DIM as u32,
                    depth: 1,
                });
            ctx.device.cmd_copy_buffer_to_image(
                cmd,
                staging.buffer,
                target_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&region),
            );

            let to_read = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
                .dst_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image(target_image)
                .subresource_range(sub);
            ctx.device.cmd_pipeline_barrier2(
                cmd,
                &vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_read)),
            );
        });
        staging.destroy(ctx);
        upload_res
    }

    pub(in crate::mesh_pipeline) fn destroy(&mut self, ctx: &VulkanContext) {
        unsafe {
            ctx.device.destroy_sampler(self.sampler, None);
            ctx.device.destroy_image_view(self.view, None);
            ctx.device.destroy_image(self.image, None);
            ctx.device.destroy_image_view(self.norm_view, None);
            ctx.device.destroy_image(self.norm_image, None);
        }
        if let Some(a) = self.alloc.take() {
            let _ = ctx.allocator.lock().unwrap().free(a);
        }
        if let Some(a) = self.norm_alloc.take() {
            let _ = ctx.allocator.lock().unwrap().free(a);
        }
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Parallel CPU software rasterizer that bakes each tree variant's actual 3D `LOD 0` mesh
/// across `YAW_COUNT = 6` azimuth angles (60° steps) and `PITCH_COUNT = 3` elevation angles
/// (`0° / 35° / 70°`) into matching `128×128` RGBA8 albedo and tree-local normal+AO arrays.
pub(in crate::mesh_pipeline) fn rasterize_tree_sprite_array(
    verts: &[FloraVertex],
    idxs: &[u32],
    ranges: &[FloraMeshRange; TREE_ATLAS_SLOTS],
) -> (Vec<u8>, Vec<u8>) {
    let n = SPRITE_DIM;
    let ss = 2usize;
    let hi = n * ss;
    let slice_bytes = n * n * 4;
    let per_var_layers = PITCH_COUNT * YAW_COUNT;
    let per_var_bytes = slice_bytes * per_var_layers;

    const PITCH_DEGS: [f32; PITCH_COUNT] = [0.0, 35.0, 70.0];
    const V_BIASES: [f32; PITCH_COUNT] = [0.0, 0.06, 0.34];

    let chunks: Vec<(Vec<u8>, Vec<u8>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..TREE_KIND_COUNT)
            .map(|vi| {
                scope.spawn(move || {
                    let mut v_albedo = vec![0u8; per_var_bytes];
                    let mut v_norm = vec![0u8; per_var_bytes];
                    let mut zbuf = vec![f32::NEG_INFINITY; hi * hi];
                    let mut hi_albedo = vec![0u8; hi * hi * 4];
                    let mut hi_norm = vec![0u8; hi * hi * 4];

                    let base_slot = vi * TREE_LOD_COUNT;
                    let rng = if ranges[base_slot].index_count > 0 {
                        ranges[base_slot]
                    } else if ranges[base_slot + 1].index_count > 0 {
                        ranges[base_slot + 1]
                    } else {
                        ranges[base_slot + 2]
                    };
                    if rng.index_count == 0 {
                        return (v_albedo, v_norm);
                    }
                    let i0 = rng.index_offset as usize;
                    let i1 = (i0 + rng.index_count as usize).min(idxs.len());
                    let v_off = rng.vertex_offset;

                    let mut min_x = f32::MAX;
                    let mut max_x = f32::MIN;
                    let mut min_y = f32::MAX;
                    let mut max_y = f32::MIN;
                    for &raw_i in &idxs[i0..i1] {
                        let vidx = (v_off + raw_i as i32) as usize;
                        if vidx >= verts.len() {
                            continue;
                        }
                        let p = verts[vidx].pos_wind;
                        min_x = min_x.min(p[0]);
                        max_x = max_x.max(p[0]);
                        min_y = min_y.min(p[1]);
                        max_y = max_y.max(p[1]);
                    }
                    if !min_x.is_finite() || max_y <= min_y + 0.01 {
                        return (v_albedo, v_norm);
                    }
                    let h = max_y.max(1.0);
                    let w = (max_x.abs().max(min_x.abs()) * 2.0).max(0.5);
                    let span = h.max(w) * 1.06;
                    let tri_count = (i1 - i0) / 3;

                    for pi in 0..PITCH_COUNT {
                        let (sin_p, cos_p) = PITCH_DEGS[pi].to_radians().sin_cos();
                        let v_bias = span * V_BIASES[pi];
                        for yi in 0..YAW_COUNT {
                            let bake_yaw = (yi as f32) * (std::f32::consts::TAU / YAW_COUNT as f32);
                            let (sin_y, cos_y) = bake_yaw.sin_cos();

                            zbuf.fill(f32::NEG_INFINITY);
                            hi_albedo.fill(0);
                            hi_norm.fill(0);

                            for t in 0..tri_count {
                                let ia = (v_off + idxs[i0 + t * 3] as i32) as usize;
                                let ib = (v_off + idxs[i0 + t * 3 + 1] as i32) as usize;
                                let ic = (v_off + idxs[i0 + t * 3 + 2] as i32) as usize;
                                if ia >= verts.len() || ib >= verts.len() || ic >= verts.len() {
                                    continue;
                                }
                                let va = &verts[ia];
                                let vb = &verts[ib];
                                let vc = &verts[ic];

                                let to_px = |p: [f32; 4]| -> (f32, f32, f32) {
                                    let rx = p[0] * cos_y - p[2] * sin_y;
                                    let rz0 = p[0] * sin_y + p[2] * cos_y;
                                    let py_proj = p[1] * cos_p - rz0 * sin_p;
                                    let pz_depth = rz0 * cos_p + p[1] * sin_p;
                                    let u = 0.5 + rx / span;
                                    let v = (py_proj + v_bias) / span;
                                    (u * (hi as f32 - 1.0), (1.0 - v) * (hi as f32 - 1.0), pz_depth)
                                };
                                let (ax, ay, az) = to_px(va.pos_wind);
                                let (bx, by, bz) = to_px(vb.pos_wind);
                                let (cx, cy, cz) = to_px(vc.pos_wind);

                                let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
                                if area.abs() < 1e-4 {
                                    continue;
                                }
                                let inv_area = 1.0 / area;

                                let min_px = ax.min(bx).min(cx).floor().max(0.0) as i32;
                                let max_px = ax.max(bx).max(cx).ceil().min(hi as f32 - 1.0) as i32;
                                let min_py = ay.min(by).min(cy).floor().max(0.0) as i32;
                                let max_py = ay.max(by).max(cy).ceil().min(hi as f32 - 1.0) as i32;

                                let mut nx = (va.norm_ao[0] + vb.norm_ao[0] + vc.norm_ao[0]) * (1.0 / 3.0);
                                let mut ny = (va.norm_ao[1] + vb.norm_ao[1] + vc.norm_ao[1]) * (1.0 / 3.0);
                                let mut nz = (va.norm_ao[2] + vb.norm_ao[2] + vc.norm_ao[2]) * (1.0 / 3.0);
                                let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
                                nx /= nlen;
                                ny /= nlen;
                                nz /= nlen;

                                let ao = ((va.norm_ao[3] + vb.norm_ao[3] + vc.norm_ao[3]) * (1.0 / 3.0))
                                    .clamp(0.45, 1.0);
                                let trans = (va.color_tint[3] + vb.color_tint[3] + vc.color_tint[3])
                                    * (1.0 / 3.0);
                                let is_bark = trans < 0.15;
                                let ao_shade = 0.80 + 0.20 * ao;
                                let r = ((va.color_tint[0] + vb.color_tint[0] + vc.color_tint[0]) * (1.0 / 3.0))
                                    * ao_shade;
                                let g = ((va.color_tint[1] + vb.color_tint[1] + vc.color_tint[1]) * (1.0 / 3.0))
                                    * ao_shade;
                                let b = ((va.color_tint[2] + vb.color_tint[2] + vc.color_tint[2]) * (1.0 / 3.0))
                                    * ao_shade;
                                let nr_u8 = to_u8(nx * 0.5 + 0.5);
                                let ng_u8 = to_u8(ny * 0.5 + 0.5);
                                let nb_u8 = to_u8(nz * 0.5 + 0.5);
                                let packed_a = if is_bark {
                                    ao * 0.44
                                } else {
                                    0.56 + ao * 0.44
                                };
                                let na_u8 = to_u8(packed_a);

                                for py in min_py..=max_py {
                                    let fy = py as f32 + 0.5;
                                    for px in min_px..=max_px {
                                        let fx = px as f32 + 0.5;
                                        let w0 = ((bx - fx) * (cy - fy) - (by - fy) * (cx - fx)) * inv_area;
                                        let w1 = ((cx - fx) * (ay - fy) - (cy - fy) * (ax - fx)) * inv_area;
                                        let w2 = 1.0 - w0 - w1;
                                        if w0 < -0.005 || w1 < -0.005 || w2 < -0.005 {
                                            continue;
                                        }
                                        let z = w0 * az + w1 * bz + w2 * cz;
                                        let idx = py as usize * hi + px as usize;
                                        if z > zbuf[idx] {
                                            zbuf[idx] = z;
                                            let bi = idx * 4;
                                            hi_albedo[bi] = to_u8(r);
                                            hi_albedo[bi + 1] = to_u8(g);
                                            hi_albedo[bi + 2] = to_u8(b);
                                            hi_albedo[bi + 3] = 255;
                                            hi_norm[bi] = nr_u8;
                                            hi_norm[bi + 1] = ng_u8;
                                            hi_norm[bi + 2] = nb_u8;
                                            hi_norm[bi + 3] = na_u8;
                                        }
                                    }
                                }
                            }

                            let layer_off = (pi * YAW_COUNT + yi) * slice_bytes;
                            for y in 0..n {
                                for x in 0..n {
                                    let mut sr = 0.0f32;
                                    let mut sg = 0.0f32;
                                    let mut sb = 0.0f32;
                                    let mut snx = 0.0f32;
                                    let mut sny = 0.0f32;
                                    let mut snz = 0.0f32;
                                    let mut sao = 0.0f32;
                                    let mut cov = 0u32;
                                    for dy in 0..ss {
                                        for dx in 0..ss {
                                            let si = ((y * ss + dy) * hi + (x * ss + dx)) * 4;
                                            if hi_albedo[si + 3] > 0 {
                                                sr += hi_albedo[si] as f32;
                                                sg += hi_albedo[si + 1] as f32;
                                                sb += hi_albedo[si + 2] as f32;
                                                snx += hi_norm[si] as f32;
                                                sny += hi_norm[si + 1] as f32;
                                                snz += hi_norm[si + 2] as f32;
                                                sao += hi_norm[si + 3] as f32;
                                                cov += 1;
                                            }
                                        }
                                    }
                                    let bi = layer_off + (y * n + x) * 4;
                                    if cov > 0 {
                                        let inv_c = 1.0 / cov as f32;
                                        v_albedo[bi] = (sr * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_albedo[bi + 1] = (sg * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_albedo[bi + 2] = (sb * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_albedo[bi + 3] = ((cov as f32 / (ss * ss) as f32) * 255.0) as u8;
                                        v_norm[bi] = (snx * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_norm[bi + 1] = (sny * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_norm[bi + 2] = (snz * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                        v_norm[bi + 3] = (sao * inv_c + 0.5).clamp(0.0, 255.0) as u8;
                                    }
                                }
                            }

                            // 1px RGB dilation into transparent neighbors for both albedo and normal+AO
                            let snap_a = v_albedo[layer_off..layer_off + slice_bytes].to_vec();
                            let snap_n = v_norm[layer_off..layer_off + slice_bytes].to_vec();
                            for y in 0..n {
                                for x in 0..n {
                                    let li = (y * n + x) * 4;
                                    if snap_a[li + 3] > 0 {
                                        continue;
                                    }
                                    let mut sr = 0u32;
                                    let mut sg = 0u32;
                                    let mut sb = 0u32;
                                    let mut nr = 0u32;
                                    let mut ng = 0u32;
                                    let mut nb = 0u32;
                                    let mut na = 0u32;
                                    let mut cnt = 0u32;
                                    for dy in -1i32..=1 {
                                        let ny_i = y as i32 + dy;
                                        if ny_i < 0 || ny_i >= n as i32 {
                                            continue;
                                        }
                                        for dx in -1i32..=1 {
                                            let nx_i = x as i32 + dx;
                                            if nx_i < 0 || nx_i >= n as i32 {
                                                continue;
                                            }
                                            let ni = (ny_i as usize * n + nx_i as usize) * 4;
                                            if snap_a[ni + 3] > 0 {
                                                sr += snap_a[ni] as u32;
                                                sg += snap_a[ni + 1] as u32;
                                                sb += snap_a[ni + 2] as u32;
                                                nr += snap_n[ni] as u32;
                                                ng += snap_n[ni + 1] as u32;
                                                nb += snap_n[ni + 2] as u32;
                                                na += snap_n[ni + 3] as u32;
                                                cnt += 1;
                                            }
                                        }
                                    }
                                    if cnt > 0 {
                                        let bi = layer_off + li;
                                        v_albedo[bi] = (sr / cnt) as u8;
                                        v_albedo[bi + 1] = (sg / cnt) as u8;
                                        v_albedo[bi + 2] = (sb / cnt) as u8;
                                        v_norm[bi] = (nr / cnt) as u8;
                                        v_norm[bi + 1] = (ng / cnt) as u8;
                                        v_norm[bi + 2] = (nb / cnt) as u8;
                                        v_norm[bi + 3] = (na / cnt) as u8;
                                    }
                                }
                            }
                        }
                    }
                    (v_albedo, v_norm)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut out_albedo = vec![0u8; slice_bytes * SPRITE_LAYERS];
    let mut out_norm = vec![0u8; slice_bytes * SPRITE_LAYERS];
    for (vi, (va, vn)) in chunks.into_iter().enumerate() {
        let base = vi * per_var_bytes;
        out_albedo[base..base + per_var_bytes].copy_from_slice(&va);
        out_norm[base..base + per_var_bytes].copy_from_slice(&vn);
    }
    (out_albedo, out_norm)
}

/// Renders a side-by-side comparison PPM for all 15 tree species:
/// Left cell = real 3D `LOD 0` mesh (`160×160`, true aspect ratio, directional sun + AO, 2× supersampled)
/// Right cell = current baked `96×96` billboard sprite drawn at the billboard quad's actual aspect ratio.
fn render_lod0_vs_billboard_compare(
    verts: &[FloraVertex],
    idxs: &[u32],
    ranges: &[FloraMeshRange; TREE_ATLAS_SLOTS],
    bb_bytes: &[u8],
) -> Vec<u8> {
    let cell = 160usize;
    let ss = 2usize; // 2x supersampling for clean LOD 0 reference
    let hi = cell * ss;
    let gap = 8usize;
    let pair_gap = 18usize;
    let cols = 3usize;
    let rows = (TREE_KIND_COUNT + cols - 1) / cols;
    let pair_w = cell * 2 + gap;
    let canvas_w = cols * pair_w + (cols + 1) * pair_gap;
    let canvas_h = rows * (cell + 26) + pair_gap;
    let mut rgb = vec![0u8; canvas_w * canvas_h * 3];
    // Background slate
    for px in rgb.chunks_exact_mut(3) {
        px[0] = 24;
        px[1] = 29;
        px[2] = 38;
    }

    let sun = [0.55f32, 0.72, 0.42];
    let sun_len = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
    let sun = [sun[0] / sun_len, sun[1] / sun_len, sun[2] / sun_len];
    let mut zbuf = vec![f32::NEG_INFINITY; hi * hi];
    let mut hi_rgba = vec![0u8; hi * hi * 4];

    for vi in 0..TREE_KIND_COUNT {
        let col = vi % cols;
        let row = vi / cols;
        let ox0 = pair_gap + col * (pair_w + pair_gap);
        let oy0 = pair_gap + row * (cell + 26);

        // Panel backgrounds
        for (px_off, bg) in [(0usize, [34u8, 42, 54]), (cell + gap, [42u8, 36, 48])] {
            for y in 0..cell {
                for x in 0..cell {
                    let di = ((oy0 + y) * canvas_w + (ox0 + px_off + x)) * 3;
                    rgb[di] = bg[0];
                    rgb[di + 1] = bg[1];
                    rgb[di + 2] = bg[2];
                }
            }
        }

        // LEFT: Real 3D LOD 0 mesh (fallback LOD 1) with true aspect ratio and slight 3D yaw
        let base_slot = vi * TREE_LOD_COUNT;
        let rng = if ranges[base_slot].index_count > 0 {
            ranges[base_slot]
        } else {
            ranges[base_slot + 1]
        };
        if rng.index_count > 0 {
            let i0 = rng.index_offset as usize;
            let i1 = (i0 + rng.index_count as usize).min(idxs.len());
            let v_off = rng.vertex_offset;
            let mut min_x = f32::MAX;
            let mut max_x = f32::MIN;
            let mut min_y = f32::MAX;
            let mut max_y = f32::MIN;
            for &raw_i in &idxs[i0..i1] {
                let vidx = (v_off + raw_i as i32) as usize;
                if vidx >= verts.len() {
                    continue;
                }
                let p = verts[vidx].pos_wind;
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_y = min_y.min(p[1]);
                max_y = max_y.max(p[1]);
            }
            if min_x.is_finite() && max_y > min_y + 0.01 {
                let h = (max_y - min_y).max(1.0);
                let w = (max_x.abs().max(min_x.abs()) * 2.0).max(0.5);
                let span = h.max(w) * 1.08;
                let cos_y = 0.92f32; // slight 23° angle to show 3D volume
                let sin_y = 0.39f32;

                zbuf.fill(f32::NEG_INFINITY);
                hi_rgba.fill(0);
                let tri_count = (i1 - i0) / 3;
                for t in 0..tri_count {
                    let ia = (v_off + idxs[i0 + t * 3] as i32) as usize;
                    let ib = (v_off + idxs[i0 + t * 3 + 1] as i32) as usize;
                    let ic = (v_off + idxs[i0 + t * 3 + 2] as i32) as usize;
                    if ia >= verts.len() || ib >= verts.len() || ic >= verts.len() {
                        continue;
                    }
                    let va = &verts[ia];
                    let vb = &verts[ib];
                    let vc = &verts[ic];
                    let proj = |p: [f32; 4]| -> (f32, f32, f32) {
                        let rx = p[0] * cos_y + p[2] * sin_y;
                        let rz = -p[0] * sin_y + p[2] * cos_y;
                        let u = 0.5 + rx / span;
                        let v = (p[1] - min_y) / span + 0.03;
                        (u * (hi as f32 - 1.0), (1.0 - v) * (hi as f32 - 1.0), rz)
                    };
                    let (ax, ay, az) = proj(va.pos_wind);
                    let (bx, by, bz) = proj(vb.pos_wind);
                    let (cx, cy, cz) = proj(vc.pos_wind);
                    let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
                    if area.abs() < 1e-4 {
                        continue;
                    }
                    let inv_area = 1.0 / area;
                    let nx = (va.norm_ao[0] + vb.norm_ao[0] + vc.norm_ao[0]) * (1.0 / 3.0);
                    let ny = (va.norm_ao[1] + vb.norm_ao[1] + vc.norm_ao[1]) * (1.0 / 3.0);
                    let nz = (va.norm_ao[2] + vb.norm_ao[2] + vc.norm_ao[2]) * (1.0 / 3.0);
                    let rnx = nx * cos_y + nz * sin_y;
                    let rnz = -nx * sin_y + nz * cos_y;
                    let ndotl = (rnx * sun[0] + ny * sun[1] + rnz * sun[2]).max(0.0);
                    let ao = ((va.norm_ao[3] + vb.norm_ao[3] + vc.norm_ao[3]) * (1.0 / 3.0)).clamp(0.45, 1.0);
                    let shade = (0.42 + 0.72 * ndotl) * (0.72 + 0.28 * ao);
                    let r = ((va.color_tint[0] + vb.color_tint[0] + vc.color_tint[0]) * (1.0 / 3.0)) * shade;
                    let g = ((va.color_tint[1] + vb.color_tint[1] + vc.color_tint[1]) * (1.0 / 3.0)) * shade;
                    let b = ((va.color_tint[2] + vb.color_tint[2] + vc.color_tint[2]) * (1.0 / 3.0)) * shade;

                    let min_px = ax.min(bx).min(cx).floor().max(0.0) as i32;
                    let max_px = ax.max(bx).max(cx).ceil().min(hi as f32 - 1.0) as i32;
                    let min_py = ay.min(by).min(cy).floor().max(0.0) as i32;
                    let max_py = ay.max(by).max(cy).ceil().min(hi as f32 - 1.0) as i32;
                    for py in min_py..=max_py {
                        let fy = py as f32 + 0.5;
                        for px in min_px..=max_px {
                            let fx = px as f32 + 0.5;
                            let w0 = ((bx - fx) * (cy - fy) - (by - fy) * (cx - fx)) * inv_area;
                            let w1 = ((cx - fx) * (ay - fy) - (cy - fy) * (ax - fx)) * inv_area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < -0.005 || w1 < -0.005 || w2 < -0.005 {
                                continue;
                            }
                            let z = w0 * az + w1 * bz + w2 * cz;
                            let idx = py as usize * hi + px as usize;
                            if z > zbuf[idx] {
                                zbuf[idx] = z;
                                let bi = idx * 4;
                                hi_rgba[bi] = to_u8(r);
                                hi_rgba[bi + 1] = to_u8(g);
                                hi_rgba[bi + 2] = to_u8(b);
                                hi_rgba[bi + 3] = 255;
                            }
                        }
                    }
                }
                // Downsample 2x2 onto left cell
                for y in 0..cell {
                    for x in 0..cell {
                        let mut sr = 0.0f32;
                        let mut sg = 0.0f32;
                        let mut sb = 0.0f32;
                        let mut sa = 0.0f32;
                        for dy in 0..ss {
                            for dx in 0..ss {
                                let si = ((y * ss + dy) * hi + (x * ss + dx)) * 4;
                                let a = hi_rgba[si + 3] as f32 / 255.0;
                                sr += hi_rgba[si] as f32 * a;
                                sg += hi_rgba[si + 1] as f32 * a;
                                sb += hi_rgba[si + 2] as f32 * a;
                                sa += a;
                            }
                        }
                        if sa > 0.01 {
                            let cnt = (ss * ss) as f32;
                            let a = (sa / cnt).clamp(0.0, 1.0);
                            let inv_sa = 1.0 / sa;
                            let di = ((oy0 + y) * canvas_w + (ox0 + x)) * 3;
                            rgb[di] = ((sr * inv_sa) * a + rgb[di] as f32 * (1.0 - a)) as u8;
                            rgb[di + 1] = ((sg * inv_sa) * a + rgb[di + 1] as f32 * (1.0 - a)) as u8;
                            rgb[di + 2] = ((sb * inv_sa) * a + rgb[di + 2] as f32 * (1.0 - a)) as u8;
                        }
                    }
                }
            }
        }

        // RIGHT: Current baked billboard sprite rendered at its actual square quad aspect ratio (1.0:1.0)
        let bb_h = cell;
        let bb_w = cell;
        let bb_x0 = ox0 + cell + gap;
        let bb_y0 = oy0;
        let src_base = vi * SPRITE_DIM * SPRITE_DIM * 4;
        for y in 0..bb_h {
            let sy = ((y as f32 / bb_h as f32) * SPRITE_DIM as f32).min(SPRITE_DIM as f32 - 1.0) as usize;
            for x in 0..bb_w {
                let sx = ((x as f32 / bb_w as f32) * SPRITE_DIM as f32).min(SPRITE_DIM as f32 - 1.0) as usize;
                let si = src_base + (sy * SPRITE_DIM + sx) * 4;
                let a_raw = bb_bytes[si + 3];
                if a_raw < 120 {
                    continue;
                }
                let di = ((bb_y0 + y) * canvas_w + (bb_x0 + x)) * 3;
                rgb[di] = bb_bytes[si];
                rgb[di + 1] = bb_bytes[si + 1];
                rgb[di + 2] = bb_bytes[si + 2];
            }
        }
    }

    let header = format!("P6\n{} {}\n255\n", canvas_w, canvas_h);
    let mut data = Vec::with_capacity(header.len() + rgb.len());
    data.extend_from_slice(header.as_bytes());
    data.extend_from_slice(&rgb);
    data
}
