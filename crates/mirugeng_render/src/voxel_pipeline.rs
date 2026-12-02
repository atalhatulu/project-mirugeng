//! Vulkan 1.3 Compute Shader Micro-Voxel Raymarching Hattı.
//!
//! İki seviyeli brickmap verisini SSBO üzerinden GPU'ya aktarır,
//! `shaders/raymarch.comp` ile ara depolama görüntüsüne (`R8G8B8A8_UNORM`) çizer
//! ve sonucu `vkCmdBlitImage` ile swapchain görüntüsüne kopyalar.

use ash::vk;
use bytemuck::{Pod, Zeroable};
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, AllocationScheme};
use gpu_allocator::MemoryLocation;

use crate::context::VulkanContext;
use crate::hud::HUD_BYTES;

/// `shaders/raymarch.comp` içindeki `PushConstants` bloğu ile birebir eşleşir (112 bayt).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RaymarchPushConstants {
    /// `xyz`: yerel pencere kamera konumu (voksel), `w`: `tan(fov_y * 0.5)`
    pub cam_pos_tan_half_fov: [f32; 4],
    /// `xyz`: birim ileri yön, `w`: en/boy oranı (aspect ratio)
    pub cam_forward_aspect: [f32; 4],
    /// `xyz`: birim sağ yön, `w`: geçen süre (saniye)
    pub cam_right_time: [f32; 4],
    /// `xyz`: birim yukarı yön, `w`: HUD açık (1.0) / kapalı (0.0)
    pub cam_up_pad: [f32; 4],
    /// `xyz`: birim güneş yönü (güneşe doğru), `w`: güneş şiddeti
    pub sun_dir_intensity: [f32; 4],
    /// `xyz`: üst ızgara boyutu (brick cinsinden), `w`: maksimum DDA adım sayısı
    pub grid_dims_max_steps: [u32; 4],
    /// `xyz`: aktif streaming penceresinin dünya brick başlangıcı, `w`: 0
    pub world_origin_bricks: [i32; 4],
}

struct GpuBuffer {
    buffer: vk::Buffer,
    allocation: Option<Allocation>,
    size: u64,
}

impl GpuBuffer {
    fn create_raw(
        ctx: &VulkanContext,
        size: u64,
        usage: vk::BufferUsageFlags,
        location: MemoryLocation,
        name: &str,
    ) -> Result<Self, String> {
        let alloc_size = size.max(16);
        let buffer_info = vk::BufferCreateInfo::default()
            .size(alloc_size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let buffer = unsafe {
            ctx.device
                .create_buffer(&buffer_info, None)
                .map_err(|e| format!("Buffer olusturulamadi ({name}): {e}"))?
        };

        let requirements = unsafe { ctx.device.get_buffer_memory_requirements(buffer) };
        let allocation = ctx
            .allocator
            .lock()
            .map_err(|_| "Allocator kilitlenemedi".to_string())?
            .allocate(&AllocationCreateDesc {
                name,
                requirements,
                location,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })
            .map_err(|e| format!("Buffer bellegi ayrilamadi ({name}): {e}"))?;

        unsafe {
            ctx.device
                .bind_buffer_memory(buffer, allocation.memory(), allocation.offset())
                .map_err(|e| format!("Buffer bellegi baglanamadi ({name}): {e}"))?;
        }

        Ok(Self {
            buffer,
            allocation: Some(allocation),
            size: alloc_size,
        })
    }

    /// CPU dilimini staging tamponu üzerinden en az `min_capacity` baytlık `GpuOnly` SSBO'ya yükler.
    fn create_storage_with_capacity(
        ctx: &VulkanContext,
        bytes: &[u8],
        min_capacity: u64,
        name: &str,
    ) -> Result<Self, String> {
        let upload_bytes: &[u8] = if bytes.is_empty() { &[0u8; 16] } else { bytes };
        let copy_len = upload_bytes.len() as u64;
        let capacity = copy_len.max(min_capacity).max(16);

        let mut staging = Self::create_raw(
            ctx,
            copy_len,
            vk::BufferUsageFlags::TRANSFER_SRC,
            MemoryLocation::CpuToGpu,
            "voxel_staging",
        )?;

        if let Some(alloc) = staging.allocation.as_mut() {
            let mapped = alloc
                .mapped_slice_mut()
                .ok_or_else(|| format!("Staging tamponu eslenemedi ({name})"))?;
            mapped[..upload_bytes.len()].copy_from_slice(upload_bytes);
        }

        let gpu_buf = Self::create_raw(
            ctx,
            capacity,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            MemoryLocation::GpuOnly,
            name,
        )?;

        let copy_region = vk::BufferCopy::default().size(copy_len);
        ctx.execute_immediate(|cmd| unsafe {
            ctx.device
                .cmd_copy_buffer(cmd, staging.buffer, gpu_buf.buffer, &[copy_region]);
        })?;

        staging.destroy(ctx);
        Ok(gpu_buf)
    }

    fn destroy(&mut self, ctx: &VulkanContext) {
        if let Some(alloc) = self.allocation.take() {
            if let Ok(mut allocator) = ctx.allocator.lock() {
                let _ = allocator.free(alloc);
            }
        }
        if self.buffer != vk::Buffer::null() {
            unsafe {
                ctx.device.destroy_buffer(self.buffer, None);
            }
            self.buffer = vk::Buffer::null();
        }
    }
}

struct StorageImage {
    image: vk::Image,
    view: vk::ImageView,
    allocation: Option<Allocation>,
    extent: vk::Extent2D,
}

impl StorageImage {
    fn create(ctx: &VulkanContext, extent: vk::Extent2D) -> Result<Self, String> {
        let width = extent.width.max(1);
        let height = extent.height.max(1);
        let safe_extent = vk::Extent2D { width, height };

        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image = unsafe {
            ctx.device
                .create_image(&image_info, None)
                .map_err(|e| format!("StorageImage olusturulamadi: {e}"))?
        };

        let requirements = unsafe { ctx.device.get_image_memory_requirements(image) };
        let allocation = ctx
            .allocator
            .lock()
            .map_err(|_| "Allocator kilitlenemedi".to_string())?
            .allocate(&AllocationCreateDesc {
                name: "raymarch_storage_image",
                requirements,
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })
            .map_err(|e| format!("StorageImage bellegi ayrilamadi: {e}"))?;

        unsafe {
            ctx.device
                .bind_image_memory(image, allocation.memory(), allocation.offset())
                .map_err(|e| format!("StorageImage bellegi baglanamadi: {e}"))?;
        }

        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });

        let view = unsafe {
            ctx.device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("StorageImage view olusturulamadi: {e}"))?
        };

        Ok(Self {
            image,
            view,
            allocation: Some(allocation),
            extent: safe_extent,
        })
    }

    fn destroy(&mut self, ctx: &VulkanContext) {
        if self.view != vk::ImageView::null() {
            unsafe {
                ctx.device.destroy_image_view(self.view, None);
            }
            self.view = vk::ImageView::null();
        }
        if let Some(alloc) = self.allocation.take() {
            if let Ok(mut allocator) = ctx.allocator.lock() {
                let _ = allocator.free(alloc);
            }
        }
        if self.image != vk::Image::null() {
            unsafe {
                ctx.device.destroy_image(self.image, None);
            }
            self.image = vk::Image::null();
        }
    }
}

/// İki seviyeli brickmap için compute shader raymarching hattı.
pub struct VoxelComputePipeline {
    storage: StorageImage,
    grid_buffer: GpuBuffer,
    brick_buffer: GpuBuffer,
    hud_buffer: GpuBuffer,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    destroyed: bool,
}

impl VoxelComputePipeline {
    pub fn new(
        ctx: &VulkanContext,
        grid_data: &[u32],
        brick_bytes: &[u8],
        pool_capacity_bricks: usize,
    ) -> Result<Self, String> {
        let storage = StorageImage::create(ctx, ctx.swapchain.extent)?;
        let grid_buffer = GpuBuffer::create_storage_with_capacity(
            ctx,
            bytemuck::cast_slice(grid_data),
            0,
            "voxel_brick_grid",
        )?;
        let pool_min_bytes = (pool_capacity_bricks as u64) * 512;
        let brick_buffer = GpuBuffer::create_storage_with_capacity(
            ctx,
            brick_bytes,
            pool_min_bytes,
            "voxel_brick_pool",
        )?;
        let mut hud_buffer = GpuBuffer::create_raw(
            ctx,
            HUD_BYTES as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            MemoryLocation::CpuToGpu,
            "debug_hud_overlay",
        )?;
        if let Some(alloc) = hud_buffer.allocation.as_mut() {
            if let Some(mapped) = alloc.mapped_slice_mut() {
                mapped[..HUD_BYTES].fill(0);
            }
        }

        // 1. Descriptor Set Layout (0: storage image, 1: grid SSBO, 2: brick pool SSBO, 3: HUD SSBO)
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];

        let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let descriptor_set_layout = unsafe {
            ctx.device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|e| format!("DescriptorSetLayout olusturulamadi: {e}"))?
        };

        // 2. Descriptor Pool & Set
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(3),
        ];

        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&pool_sizes);
        let descriptor_pool = unsafe {
            ctx.device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("DescriptorPool olusturulamadi: {e}"))?
        };

        let set_layouts = [descriptor_set_layout];
        let alloc_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(descriptor_pool)
            .set_layouts(&set_layouts);
        let descriptor_set = unsafe {
            ctx.device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("DescriptorSet ayrilamadi: {e}"))?[0]
        };

        // 3. Pipeline Layout (Push Constants)
        let push_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<RaymarchPushConstants>() as u32);

        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(std::slice::from_ref(&push_range));
        let pipeline_layout = unsafe {
            ctx.device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|e| format!("PipelineLayout olusturulamadi: {e}"))?
        };

        // 4. Compute Shader Modülü ve Pipeline
        let spv_bytes = include_bytes!(concat!(env!("OUT_DIR"), "/raymarch.comp.spv"));
        let spv_words = bytes_to_u32_vec(spv_bytes)?;
        let shader_info = vk::ShaderModuleCreateInfo::default().code(&spv_words);
        let shader_module = unsafe {
            ctx.device
                .create_shader_module(&shader_info, None)
                .map_err(|e| format!("Compute shader modulu yuklenemedi: {e}"))?
        };

        let stage_info = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module)
            .name(c"main");

        let pipeline_info = vk::ComputePipelineCreateInfo::default()
            .stage(stage_info)
            .layout(pipeline_layout);

        let pipeline = unsafe {
            let res = ctx.device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[pipeline_info],
                None,
            );
            ctx.device.destroy_shader_module(shader_module, None);
            res.map_err(|(_, e)| format!("Compute pipeline olusturulamadi: {e}"))?[0]
        };

        let pipe = Self {
            storage,
            grid_buffer,
            brick_buffer,
            hud_buffer,
            descriptor_set_layout,
            descriptor_pool,
            descriptor_set,
            pipeline_layout,
            pipeline,
            destroyed: false,
        };
        pipe.write_descriptors(ctx);
        Ok(pipe)
    }

    /// CPU tarafında çizilmiş Debug HUD katmanını doğrudan eşlenmiş SSBO'ya kopyalar.
    pub fn update_hud(&mut self, bytes: &[u8]) {
        if let Some(alloc) = self.hud_buffer.allocation.as_mut() {
            if let Some(mapped) = alloc.mapped_slice_mut() {
                let len = bytes.len().min(HUD_BYTES);
                mapped[..len].copy_from_slice(&bytes[..len]);
            }
        }
    }

    fn write_descriptors(&self, ctx: &VulkanContext) {
        let image_info = vk::DescriptorImageInfo::default()
            .image_view(self.storage.view)
            .image_layout(vk::ImageLayout::GENERAL);

        let grid_info = vk::DescriptorBufferInfo::default()
            .buffer(self.grid_buffer.buffer)
            .offset(0)
            .range(self.grid_buffer.size);

        let brick_info = vk::DescriptorBufferInfo::default()
            .buffer(self.brick_buffer.buffer)
            .offset(0)
            .range(self.brick_buffer.size);

        let hud_info = vk::DescriptorBufferInfo::default()
            .buffer(self.hud_buffer.buffer)
            .offset(0)
            .range(self.hud_buffer.size);

        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(std::slice::from_ref(&image_info)),
            vk::WriteDescriptorSet::default()
                .dst_set(self.descriptor_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&grid_info)),
            vk::WriteDescriptorSet::default()
                .dst_set(self.descriptor_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&brick_info)),
            vk::WriteDescriptorSet::default()
                .dst_set(self.descriptor_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&hud_info)),
        ];

        unsafe {
            ctx.device.update_descriptor_sets(&writes, &[]);
        }
    }

    /// Swapchain boyutu değiştiyse ara depolama görüntüsünü günceller.
    /// Komut tamponu kaydı dışında (`begin_frame` öncesi veya sonrasında GPU boşken) çağrılmalıdır.
    pub fn ensure_extent(&mut self, ctx: &VulkanContext) -> Result<(), String> {
        let target = ctx.swapchain.extent;
        if target.width == 0 || target.height == 0 || self.storage.extent == target {
            return Ok(());
        }

        unsafe {
            ctx.device
                .device_wait_idle()
                .map_err(|e| format!("Resize bekleme hatasi: {e}"))?;
        }

        self.storage.destroy(ctx);
        self.storage = StorageImage::create(ctx, target)?;
        self.write_descriptors(ctx);
        Ok(())
    }

    /// Yalnızca değişen brick'leri ve güncellenen üst ızgara hücrelerini GPU SSBO'larına kısmi olarak yükler.
    /// Hem 1 m küre kırma hem de arka plan chunk streaming için tek birleşik hızlı yoldur.
    pub fn apply_stream_updates(
        &self,
        ctx: &VulkanContext,
        dirty_bricks: &[(u32, &[u8])],
        dirty_grid_cells: &[(u32, u32)],
    ) -> Result<(), String> {
        if dirty_bricks.is_empty() && dirty_grid_cells.is_empty() {
            return Ok(());
        }

        const BRICK_BYTES: usize = 512;
        let total_brick_bytes = dirty_bricks.len() * BRICK_BYTES;

        let mut staging = if total_brick_bytes > 0 {
            let mut buf = GpuBuffer::create_raw(
                ctx,
                total_brick_bytes as u64,
                vk::BufferUsageFlags::TRANSFER_SRC,
                MemoryLocation::CpuToGpu,
                "voxel_stream_staging",
            )?;
            if let Some(alloc) = buf.allocation.as_mut() {
                let mapped = alloc
                    .mapped_slice_mut()
                    .ok_or_else(|| "Stream staging tamponu eslenemedi".to_string())?;
                for (i, (_, bytes)) in dirty_bricks.iter().enumerate() {
                    let off = i * BRICK_BYTES;
                    mapped[off..off + BRICK_BYTES].copy_from_slice(&bytes[..BRICK_BYTES]);
                }
            }
            Some(buf)
        } else {
            None
        };

        let copy_regions: Vec<vk::BufferCopy> = dirty_bricks
            .iter()
            .enumerate()
            .map(|(i, &(brick_idx, _))| vk::BufferCopy {
                src_offset: (i * BRICK_BYTES) as u64,
                dst_offset: (brick_idx as u64) * (BRICK_BYTES as u64),
                size: BRICK_BYTES as u64,
            })
            .collect();

        ctx.execute_immediate(|cmd| unsafe {
            if let Some(ref stg) = staging {
                if !copy_regions.is_empty() {
                    ctx.device.cmd_copy_buffer(
                        cmd,
                        stg.buffer,
                        self.brick_buffer.buffer,
                        &copy_regions,
                    );
                }
            }
            for &(gidx, val) in dirty_grid_cells {
                let word = val.to_ne_bytes();
                ctx.device.cmd_update_buffer(
                    cmd,
                    self.grid_buffer.buffer,
                    (gidx as u64) * 4,
                    &word,
                );
            }
        })?;

        if let Some(mut stg) = staging.take() {
            stg.destroy(ctx);
        }
        Ok(())
    }

    /// Compute raymarching geçişini kaydeder ve çıktıyı swapchain görüntüsüne blit eder.
    pub fn record_and_blit(
        &self,
        ctx: &VulkanContext,
        cmd: vk::CommandBuffer,
        image_index: u32,
        push: &RaymarchPushConstants,
    ) {
        let swapchain_image = ctx.swapchain.images[image_index as usize];
        let subresource = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };

        // 1. StorageImage: UNDEFINED -> GENERAL (Compute yazımı)
        let to_general = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
            .src_access_mask(vk::AccessFlags2::empty())
            .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_STORAGE_WRITE)
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(self.storage.image)
            .subresource_range(subresource);

        let dep_compute =
            vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_general));

        unsafe {
            ctx.device.cmd_pipeline_barrier2(cmd, &dep_compute);

            ctx.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            ctx.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );
            ctx.device.cmd_push_constants(
                cmd,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(push),
            );

            let group_x = self.storage.extent.width.div_ceil(8);
            let group_y = self.storage.extent.height.div_ceil(8);
            ctx.device.cmd_dispatch(cmd, group_x, group_y, 1);
        }

        // 2. StorageImage -> TRANSFER_SRC, Swapchain -> TRANSFER_DST
        let blit_barriers = [
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                .src_access_mask(vk::AccessFlags2::SHADER_STORAGE_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .dst_access_mask(vk::AccessFlags2::TRANSFER_READ)
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .image(self.storage.image)
                .subresource_range(subresource),
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::empty())
                .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .image(swapchain_image)
                .subresource_range(subresource),
        ];

        let dep_blit = vk::DependencyInfo::default().image_memory_barriers(&blit_barriers);

        let src_w = self.storage.extent.width as i32;
        let src_h = self.storage.extent.height as i32;
        let dst_w = ctx.swapchain.extent.width as i32;
        let dst_h = ctx.swapchain.extent.height as i32;

        let blit_region = vk::ImageBlit::default()
            .src_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: src_w,
                    y: src_h,
                    z: 1,
                },
            ])
            .dst_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .dst_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: dst_w,
                    y: dst_h,
                    z: 1,
                },
            ]);

        // 3. Swapchain -> PRESENT_SRC_KHR
        let to_present = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::BOTTOM_OF_PIPE)
            .dst_access_mask(vk::AccessFlags2::empty())
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
            .image(swapchain_image)
            .subresource_range(subresource);

        let dep_present =
            vk::DependencyInfo::default().image_memory_barriers(std::slice::from_ref(&to_present));

        unsafe {
            ctx.device.cmd_pipeline_barrier2(cmd, &dep_blit);
            ctx.device.cmd_blit_image(
                cmd,
                self.storage.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                swapchain_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[blit_region],
                vk::Filter::NEAREST,
            );
            ctx.device.cmd_pipeline_barrier2(cmd, &dep_present);
        }
    }

    /// Son çizilen `StorageImage` içeriğini (`R8G8B8A8_UNORM`) GPU'dan CPU'ya geri okur.
    /// Dokümantasyon ekran görüntüleri ve görsel doğrulama için kullanılır.
    pub fn readback_storage_rgba(&self, ctx: &VulkanContext) -> Result<(u32, u32, Vec<u8>), String> {
        unsafe {
            ctx.device
                .device_wait_idle()
                .map_err(|e| format!("Readback bekleme hatasi: {e}"))?;
        }

        let width = self.storage.extent.width;
        let height = self.storage.extent.height;
        let byte_len = (width as u64) * (height as u64) * 4;

        let mut staging = GpuBuffer::create_raw(
            ctx,
            byte_len,
            vk::BufferUsageFlags::TRANSFER_DST,
            MemoryLocation::GpuToCpu,
            "screenshot_readback",
        )?;

        let copy_region = vk::BufferImageCopy::default()
            .buffer_offset(0)
            .buffer_row_length(0)
            .buffer_image_height(0)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });

        // `record_and_blit` sonrası `storage.image` zaten `TRANSFER_SRC_OPTIMAL` düzenindedir.
        ctx.execute_immediate(|cmd| unsafe {
            ctx.device.cmd_copy_image_to_buffer(
                cmd,
                self.storage.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                staging.buffer,
                &[copy_region],
            );
        })?;

        let pixels = staging
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
            .ok_or_else(|| "Readback tamponu eslenemedi".to_string())?
            [..byte_len as usize]
            .to_vec();

        staging.destroy(ctx);
        Ok((width, height, pixels))
    }

    /// Tüm GPU kaynaklarını `VulkanContext` düşmeden önce temizler.
    pub fn destroy(&mut self, ctx: &VulkanContext) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;

        unsafe {
            let _ = ctx.device.device_wait_idle();
            ctx.device.destroy_pipeline(self.pipeline, None);
            ctx.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            ctx.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            ctx.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
        self.storage.destroy(ctx);
        self.grid_buffer.destroy(ctx);
        self.brick_buffer.destroy(ctx);
        self.hud_buffer.destroy(ctx);
    }
}

fn bytes_to_u32_vec(bytes: &[u8]) -> Result<Vec<u32>, String> {
    if bytes.len() % 4 != 0 {
        return Err("SPIR-V bayt uzunlugu 4'un kati degil".to_string());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}
