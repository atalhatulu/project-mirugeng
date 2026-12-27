//! Startup-generated tileable 3D Perlin-Worley (`64^3`) and Worley detail (`32^3`) noise textures
//! for sculptural Nubis/HZD-style volumetric cumulus clouds.

use ash::vk;
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, AllocationScheme};
use gpu_allocator::MemoryLocation;

use crate::context::VulkanContext;

use super::GpuBuf;

pub(in crate::mesh_pipeline) const SHAPE_DIM: usize = 64;
pub(in crate::mesh_pipeline) const DETAIL_DIM: usize = 32;

pub(in crate::mesh_pipeline) struct CloudNoiseTextures {
    shape_img: vk::Image,
    pub(in crate::mesh_pipeline) shape_view: vk::ImageView,
    shape_alloc: Option<Allocation>,
    detail_img: vk::Image,
    pub(in crate::mesh_pipeline) detail_view: vk::ImageView,
    detail_alloc: Option<Allocation>,
    pub(in crate::mesh_pipeline) sampler: vk::Sampler,
}

#[inline]
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add((z as u32).wrapping_mul(2_147_483_647))
        .wrapping_add(seed.wrapping_mul(1_274_126_177));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn hash3_f3(x: i32, y: i32, z: i32, seed: u32) -> [f32; 3] {
    let hx = hash3(x, y, z, seed);
    let hy = hash3(x, y, z, seed.wrapping_add(0x9E37_79B9));
    let hz = hash3(x, y, z, seed.wrapping_add(0x7F4A_7C15));
    [
        (hx & 0xFFFF) as f32 / 65535.0,
        (hy & 0xFFFF) as f32 / 65535.0,
        (hz & 0xFFFF) as f32 / 65535.0,
    ]
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn grad_dot(ix: i32, iy: i32, iz: i32, dx: f32, dy: f32, dz: f32, period: i32, seed: u32) -> f32 {
    let wx = ix.rem_euclid(period);
    let wy = iy.rem_euclid(period);
    let wz = iz.rem_euclid(period);
    const GRADS: [[f32; 3]; 12] = [
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [-1.0, -1.0, 0.0],
        [1.0, 0.0, 1.0],
        [-1.0, 0.0, 1.0],
        [1.0, 0.0, -1.0],
        [-1.0, 0.0, -1.0],
        [0.0, 1.0, 1.0],
        [0.0, -1.0, 1.0],
        [0.0, 1.0, -1.0],
        [0.0, -1.0, -1.0],
    ];
    let g = GRADS[(hash3(wx, wy, wz, seed) % 12) as usize];
    g[0] * dx + g[1] * dy + g[2] * dz
}

fn perlin3_tileable(u: f32, v: f32, w: f32, period: i32, seed: u32) -> f32 {
    let p = period as f32;
    let x = u * p;
    let y = v * p;
    let z = w * p;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let fz = z - iz as f32;
    let ux = fade(fx);
    let uy = fade(fy);
    let uz = fade(fz);

    let c000 = grad_dot(ix, iy, iz, fx, fy, fz, period, seed);
    let c100 = grad_dot(ix + 1, iy, iz, fx - 1.0, fy, fz, period, seed);
    let c010 = grad_dot(ix, iy + 1, iz, fx, fy - 1.0, fz, period, seed);
    let c110 = grad_dot(ix + 1, iy + 1, iz, fx - 1.0, fy - 1.0, fz, period, seed);
    let c001 = grad_dot(ix, iy, iz + 1, fx, fy, fz - 1.0, period, seed);
    let c101 = grad_dot(ix + 1, iy, iz + 1, fx - 1.0, fy, fz - 1.0, period, seed);
    let c011 = grad_dot(ix, iy + 1, iz + 1, fx, fy - 1.0, fz - 1.0, period, seed);
    let c111 = grad_dot(ix + 1, iy + 1, iz + 1, fx - 1.0, fy - 1.0, fz - 1.0, period, seed);

    let x00 = lerp(c000, c100, ux);
    let x10 = lerp(c010, c110, ux);
    let x01 = lerp(c001, c101, ux);
    let x11 = lerp(c011, c111, ux);
    (lerp(lerp(x00, x10, uy), lerp(x01, x11, uy), uz) * 0.5 + 0.5).clamp(0.0, 1.0)
}

fn perlin_fbm_tileable(u: f32, v: f32, w: f32, base_period: i32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut period = base_period;
    for oct in 0..4u32 {
        sum += perlin3_tileable(u, v, w, period, seed.wrapping_add(oct * 1013)) * amp;
        norm += amp;
        amp *= 0.5;
        period *= 2;
    }
    (sum / norm).clamp(0.0, 1.0)
}

fn worley3_inv_tileable(u: f32, v: f32, w: f32, period: i32, seed: u32) -> f32 {
    let p = period as f32;
    let x = u * p;
    let y = v * p;
    let z = w * p;
    let cx = x.floor() as i32;
    let cy = y.floor() as i32;
    let cz = z.floor() as i32;
    let mut min_d2 = 9.0f32;

    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let nx = cx + dx;
                let ny = cy + dy;
                let nz = cz + dz;
                let wx = nx.rem_euclid(period);
                let wy = ny.rem_euclid(period);
                let wz = nz.rem_euclid(period);
                let jitter = hash3_f3(wx, wy, wz, seed);
                let px = nx as f32 + jitter[0];
                let py = ny as f32 + jitter[1];
                let pz = nz as f32 + jitter[2];
                let ex = px - x;
                let ey = py - y;
                let ez = pz - z;
                let d2 = ex * ex + ey * ey + ez * ez;
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
        }
    }
    (1.0 - min_d2.sqrt()).clamp(0.0, 1.0)
}

#[inline]
fn remap(val: f32, lo0: f32, hi0: f32, lo1: f32, hi1: f32) -> f32 {
    let t = ((val - lo0) / (hi0 - lo0).max(1e-4)).clamp(0.0, 1.0);
    lo1 + t * (hi1 - lo1)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

pub(in crate::mesh_pipeline) fn generate_shape_bytes() -> Vec<u8> {
    let n = SHAPE_DIM;
    let slice_bytes = n * n * 4;
    let mut data = vec![0u8; n * slice_bytes];
    std::thread::scope(|s| {
        for (z, slice) in data.chunks_exact_mut(slice_bytes).enumerate() {
            s.spawn(move || {
                let w = (z as f32 + 0.5) / n as f32;
                for y in 0..n {
                    let v = (y as f32 + 0.5) / n as f32;
                    for x in 0..n {
                        let u = (x as f32 + 0.5) / n as f32;
                        let pfbm = perlin_fbm_tileable(u, v, w, 4, 0x1357_9BDF);
                        let w4 = worley3_inv_tileable(u, v, w, 4, 0x2468_ACE0);
                        let w8 = worley3_inv_tileable(u, v, w, 8, 0x51A9_C3D7);
                        let w16 = worley3_inv_tileable(u, v, w, 16, 0x7E4B_219F);
                        let pw = remap(pfbm, 0.0, 1.0, w4, 1.0);
                        let idx = (y * n + x) * 4;
                        slice[idx] = to_u8(pw);
                        slice[idx + 1] = to_u8(w4);
                        slice[idx + 2] = to_u8(w8);
                        slice[idx + 3] = to_u8(w16);
                    }
                }
            });
        }
    });
    data
}

pub(in crate::mesh_pipeline) fn generate_detail_bytes() -> Vec<u8> {
    let n = DETAIL_DIM;
    let slice_bytes = n * n * 4;
    let mut data = vec![0u8; n * slice_bytes];
    std::thread::scope(|s| {
        for (z, slice) in data.chunks_exact_mut(slice_bytes).enumerate() {
            s.spawn(move || {
                let w = (z as f32 + 0.5) / n as f32;
                for y in 0..n {
                    let v = (y as f32 + 0.5) / n as f32;
                    for x in 0..n {
                        let u = (x as f32 + 0.5) / n as f32;
                        let w4 = worley3_inv_tileable(u, v, w, 4, 0xA1B2_C3D4);
                        let w8 = worley3_inv_tileable(u, v, w, 8, 0xE5F6_0718);
                        let w16 = worley3_inv_tileable(u, v, w, 16, 0x293A_4B5C);
                        let idx = (y * n + x) * 4;
                        slice[idx] = to_u8(w4);
                        slice[idx + 1] = to_u8(w8);
                        slice[idx + 2] = to_u8(w16);
                        slice[idx + 3] = 255;
                    }
                }
            });
        }
    });
    data
}

fn create_3d_texture(
    ctx: &VulkanContext,
    dim: u32,
    bytes: &[u8],
    name: &str,
) -> Result<(vk::Image, vk::ImageView, Allocation), String> {
    let image_info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_3D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .extent(vk::Extent3D {
            width: dim,
            height: dim,
            depth: dim,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe {
        ctx.device
            .create_image(&image_info, None)
            .map_err(|e| format!("{name} image hatasi: {e}"))?
    };
    let reqs = unsafe { ctx.device.get_image_memory_requirements(image) };
    let alloc = ctx
        .allocator
        .lock()
        .map_err(|e| format!("{name} allocator lock hatasi: {e}"))?
        .allocate(&AllocationCreateDesc {
            name,
            requirements: reqs,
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

    let mut stg = GpuBuf::create(
        ctx,
        bytes.len() as u64,
        vk::BufferUsageFlags::TRANSFER_SRC,
        MemoryLocation::CpuToGpu,
        "cloud_noise_stg",
    )?;
    if let Some(a) = stg.allocation.as_mut() {
        if let Some(m) = a.mapped_slice_mut() {
            m[..bytes.len()].copy_from_slice(bytes);
        }
    }

    let subres = vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .base_mip_level(0)
        .level_count(1)
        .base_array_layer(0)
        .layer_count(1);
    let copy = vk::BufferImageCopy::default()
        .buffer_offset(0)
        .image_subresource(vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: 0,
            base_array_layer: 0,
            layer_count: 1,
        })
        .image_extent(vk::Extent3D {
            width: dim,
            height: dim,
            depth: dim,
        });

    let upload_res = ctx.execute_immediate(|cmd| unsafe {
        let to_dst = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
            .src_access_mask(vk::AccessFlags2::empty())
            .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
            .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .image(image)
            .subresource_range(subres);
        ctx.device.cmd_pipeline_barrier2(
            cmd,
            &vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_dst)),
        );
        ctx.device.cmd_copy_buffer_to_image(
            cmd,
            stg.buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[copy],
        );
        let to_read = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_READ)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image(image)
            .subresource_range(subres);
        ctx.device.cmd_pipeline_barrier2(
            cmd,
            &vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_read)),
        );
    });
    stg.destroy(ctx);
    upload_res?;

    let view = unsafe {
        ctx.device
            .create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_3D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .subresource_range(subres),
                None,
            )
            .map_err(|e| format!("{name} view hatasi: {e}"))?
    };

    Ok((image, view, alloc))
}

impl CloudNoiseTextures {
    pub(in crate::mesh_pipeline) fn create(ctx: &VulkanContext) -> Result<Self, String> {
        let shape_bytes = generate_shape_bytes();
        let detail_bytes = generate_detail_bytes();
        let (shape_img, shape_view, shape_alloc) =
            create_3d_texture(ctx, SHAPE_DIM as u32, &shape_bytes, "cloud_shape_3d")?;
        let (detail_img, detail_view, detail_alloc) =
            create_3d_texture(ctx, DETAIL_DIM as u32, &detail_bytes, "cloud_detail_3d")?;
        let sampler = unsafe {
            ctx.device
                .create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::LINEAR)
                        .min_filter(vk::Filter::LINEAR)
                        .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                        .address_mode_u(vk::SamplerAddressMode::REPEAT)
                        .address_mode_v(vk::SamplerAddressMode::REPEAT)
                        .address_mode_w(vk::SamplerAddressMode::REPEAT)
                        .anisotropy_enable(false),
                    None,
                )
                .map_err(|e| format!("cloud_noise sampler hatasi: {e}"))?
        };
        Ok(Self {
            shape_img,
            shape_view,
            shape_alloc: Some(shape_alloc),
            detail_img,
            detail_view,
            detail_alloc: Some(detail_alloc),
            sampler,
        })
    }

    pub(in crate::mesh_pipeline) fn destroy(&mut self, ctx: &VulkanContext) {
        unsafe {
            ctx.device.destroy_sampler(self.sampler, None);
            ctx.device.destroy_image_view(self.shape_view, None);
            ctx.device.destroy_image(self.shape_img, None);
            ctx.device.destroy_image_view(self.detail_view, None);
            ctx.device.destroy_image(self.detail_img, None);
        }
        if let Ok(mut allocator) = ctx.allocator.lock() {
            if let Some(alloc) = self.shape_alloc.take() {
                let _ = allocator.free(alloc);
            }
            if let Some(alloc) = self.detail_alloc.take() {
                let _ = allocator.free(alloc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_noise_has_variance_and_tiles_smoothly() {
        let shape = generate_shape_bytes();
        assert_eq!(shape.len(), SHAPE_DIM * SHAPE_DIM * SHAPE_DIM * 4);
        let mut r_min = 255u8;
        let mut r_max = 0u8;
        for px in shape.chunks_exact(4) {
            r_min = r_min.min(px[0]);
            r_max = r_max.max(px[0]);
        }
        assert!(r_max - r_min > 80, "shape variance too low: {r_min}..{r_max}");

        // Check periodic wrapping on Z boundary (w=0 vs w=1).
        let w0 = worley3_inv_tileable(0.37, 0.61, 0.0, 4, 0x2468_ACE0);
        let w1 = worley3_inv_tileable(0.37, 0.61, 1.0, 4, 0x2468_ACE0);
        assert!((w0 - w1).abs() < 1e-5, "worley Z wrap mismatch: {w0} vs {w1}");

        let p0 = perlin_fbm_tileable(0.25, 0.75, 0.0, 4, 0x1357_9BDF);
        let p1 = perlin_fbm_tileable(0.25, 0.75, 1.0, 4, 0x1357_9BDF);
        assert!((p0 - p1).abs() < 1e-5, "perlin Z wrap mismatch: {p0} vs {p1}");

        let detail = generate_detail_bytes();
        assert_eq!(detail.len(), DETAIL_DIM * DETAIL_DIM * DETAIL_DIM * 4);
        let mut g_min = 255u8;
        let mut g_max = 0u8;
        for px in detail.chunks_exact(4) {
            g_min = g_min.min(px[1]);
            g_max = g_max.max(px[1]);
        }
        assert!(g_max - g_min > 80, "detail variance too low: {g_min}..{g_max}");
    }
}
