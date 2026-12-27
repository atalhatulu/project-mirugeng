//! Vulkan 1.3 Dynamic Rendering Greedy-Meshed Micro-Voxel Grafik Hattı.
//!
//! Alt modüller:
//! - [`types`]: Sabitler, `RenderDebugConfig`, `MeshSceneUniforms` ve push-constant yapıları
//! - [`init`]: `VoxelMeshPipeline::new` GPU kaynak ve pipeline kurulumu
//! - [`culling`]: 6-düzlem Frustum Culling, chunk çizim kayıtları ve istatistikler
//! - [`gpu_resources`]: `GpuBuf`, `RenderTargetImage`, `ShadowMapArray` ve dinamik chunk tamponları
//! - [`pipelines`]: SPIR-V yükleyici, CSM gölge hattı ve grafik pipeline kurucuları

mod arena;
mod cloud_noise;
mod tree_sprites;
mod cull_hiz;
mod culling;
mod env_cube;
mod gpu_resources;
mod init;
mod path_tracer;
mod pipelines;
mod post_process;
mod render_pass;
mod scene_pass;
mod shadow_pass;
mod types;
mod upload;
mod volumetric_fog;
mod voxel_gi;
mod voxel_rt;

pub use culling::{ChunkDrawRecord, DynamicChunkUpload, MeshFrameStats};
pub use types::{
    MeshSceneUniforms, RenderDebugConfig, MAX_FLORA_INSTANCES, MAX_POINT_LIGHTS,
    SHADOW_MAP_RES,
};
use types::{FloraSpatialCell, MeshPushConstants};
pub use voxel_gi::{GI_CELL_M, GI_DIM_XZ, GI_DIM_Y, GI_VOXEL_COUNT};

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use ash::vk;
use glam::DVec3;
use gpu_allocator::MemoryLocation;

use crate::context::{VulkanContext, FRAMES_IN_FLIGHT};
use crate::flora::{FloraInstance, FloraMeshRange, FLORA_SPECIES_COUNT, SPECIES_OBJ_BASE};

use arena::{
    ArenaDynamicChunk, ArenaSlice, FreeListArena, PendingDmaBlob, ARENA_VERTEX_CAP,
};
use cull_hiz::HizCullResources;
use gpu_resources::{GpuBuf, RenderTargetImage, ShadowMapArray};
use post_process::PostProcessResources;

pub struct VoxelMeshPipeline {
    color_target: RenderTargetImage,
    water_refract_target: RenderTargetImage,
    water_refract_sampler: vk::Sampler,
    planar_refl_color: RenderTargetImage,
    planar_refl_depth: RenderTargetImage,
    depth_target: RenderTargetImage,
    depth_sampler: vk::Sampler,
    shadow_map: ShadowMapArray,
    scene_ubos: [GpuBuf; FRAMES_IN_FLIGHT],
    mirror_ubos: [GpuBuf; FRAMES_IN_FLIGHT],
    hud_buffer: GpuBuf,
    hud_buffer_alt: GpuBuf,
    hud_cpu_shadow: Vec<u8>,
    hud_dirty: [bool; FRAMES_IN_FLIGHT],
    world_map_cpu_shadow: Vec<u8>,
    world_map_dirty: [bool; FRAMES_IN_FLIGHT],
    /// Tek büyük saf VRAM (`GpuOnly`) Mega Vertex Buffer (128 MB) + Free-List Arena.
    arena_vb: GpuBuf,
    /// Tek büyük saf VRAM (`GpuOnly`) Mega Index Buffer (96 MB) + Free-List Arena.
    arena_ib: GpuBuf,
    vb_arena: FreeListArena,
    ib_arena: FreeListArena,
    /// Kare-başı sıfır-beklemeli Ring Staging Buffer (32 MB × `FRAMES_IN_FLIGHT`, `TRANSFER_SRC`).
    staging_buffers: [GpuBuf; FRAMES_IN_FLIGHT],
    /// `record_and_blit` başında (fence sonrası!) `staging_buffers[slot]`'a paketlenecek DMA kuyruğu.
    pending_dma: Vec<PendingDmaBlob>,
    /// Multi-Draw Indirect Chunk Metadata SSBO (`binding = 5`) ve Indirect Draw tamponları.
    chunk_meta_ssbos: [GpuBuf; FRAMES_IN_FLIGHT],
    indirect_buffers: [GpuBuf; FRAMES_IN_FLIGHT],
    flora_vertex_buffer: GpuBuf,
    flora_index_buffer: GpuBuf,
    flora_instance_buffers: [GpuBuf; FRAMES_IN_FLIGHT],
    flora_packed_cpu: Vec<FloraInstance>,
    flora_static_len: usize,
    flora_slot_dirty: [bool; FRAMES_IN_FLIGHT],
    flora_dirty_ranges: [Vec<(usize, usize)>; FRAMES_IN_FLIGHT],
    flora_dyn_dirty: [bool; FRAMES_IN_FLIGHT],
    flora_ranges: [FloraMeshRange; FLORA_SPECIES_COUNT],
    flora_offsets: [u32; FLORA_SPECIES_COUNT],
    flora_counts: [u32; FLORA_SPECIES_COUNT],
    flora_static_cells: [Vec<FloraSpatialCell>; SPECIES_OBJ_BASE],
    flora_anchor: DVec3,
    chunks: Vec<ChunkDrawRecord>,
    static_index_by_key: HashMap<(u8, i32, i32, i32), usize>,
    dynamic_chunks: HashMap<(u8, i32, i32, i32), ArenaDynamicChunk>,
    /// Şu an sağ tıkla tutulan fiziksel bloğun GPU alt-chunk anahtarları (ince yanıp sönen dış silüet için).
    held_chunk_keys: HashSet<(u8, i32, i32, i32)>,
    /// İmleçle (raycast) bakılan fiziksel bloğun GPU alt-chunk anahtarları (ince dış silüet vurgusu için).
    hovered_chunk_keys: HashSet<(u8, i32, i32, i32)>,
    /// Şu an hareket eden/uyanık (resting olmayan) aktif fizik gövdelerinin alt-chunk anahtarları.
    active_chunk_keys: HashSet<(u8, i32, i32, i32)>,
    /// Dinamik fiziksel blokların aşınma sonrası sabit doku ofseti (`[sx, sy, sz]` voksel cinsinden).
    dynamic_tex_shifts: HashMap<(u8, i32, i32, i32), [u16; 3]>,
    /// Dinamik fiziksel blokların 3B dönüş quaternion'ı ve ağırlık merkezi pivotu (`rot_quat`, `pivot_local`).
    dynamic_rotations: HashMap<(u8, i32, i32, i32), ([f32; 4], [f32; 3])>,
    retire_epoch: u64,
    retired_vb_slices: [Vec<ArenaSlice>; FRAMES_IN_FLIGHT + 1],
    retired_ib_slices: [Vec<ArenaSlice>; FRAMES_IN_FLIGHT + 1],
    last_fade_instant: Instant,
    chunk_flash: HashMap<(u8, i32, i32, i32), f32>,
    /// Tanı katmanında (F10) farklı çerçeveyle işaretlenecek düzenlenmiş chunk anahtarları.
    edited_chunk_keys: HashSet<(u8, i32, i32, i32)>,
    lod_fade_parents: HashMap<(u8, i32, i32, i32), f32>,
    prev_covered_parents: HashSet<(u8, i32, i32, i32)>,
    last_cam_y: f32,
    last_sun_y: f32,
    last_mirror_plane: [f32; 4],
    last_render_scale: f32,
    last_cam_depth: f32,
    last_time: f32,
    last_sun_screen: [f32; 4],
    last_weather_params: [f32; 4],
    last_ambient_params: [f32; 4],
    last_grade_shadow: [f32; 4],
    last_grade_highlight: [f32; 4],
    last_tree_zoom_scale: f32,
    last_tree_zoom_l0: f32,
    lod0_upload_gen: u64,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    descriptor_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    mirror_desc_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    pipeline_layout: vk::PipelineLayout,
    shadow_pipeline: vk::Pipeline,
    flora_shadow_pipeline: vk::Pipeline,
    sky_pipeline: vk::Pipeline,
    solid_pipeline: vk::Pipeline,
    solid_earlyz_pipeline: vk::Pipeline,
    solid_envcube_pipeline: vk::Pipeline,
    mirror_solid_pipeline: vk::Pipeline,
    depth_prepass_pipeline: vk::Pipeline,
    flora_pipeline: vk::Pipeline,
    flora_cutout_pipeline: vk::Pipeline,
    flora_wireframe_pipeline: vk::Pipeline,
    mirror_flora_pipeline: vk::Pipeline,
    weather_pipeline: vk::Pipeline,
    wireframe_pipeline: vk::Pipeline,
    water_pipeline: vk::Pipeline,
    planar_refl_voxel_pipeline: vk::Pipeline,
    planar_refl_flora_pipeline: vk::Pipeline,
    cloud_pipeline: vk::Pipeline,
    gtao_pipeline: vk::Pipeline,
    hud_pipeline: vk::Pipeline,
    post_process: PostProcessResources,
    hiz_cull: HizCullResources,
    voxel_gi: voxel_gi::VoxelGiVolume,
    voxel_rt: voxel_rt::VoxelRtBrickmap,
    cloud_noise: cloud_noise::CloudNoiseTextures,
    tree_sprites: tree_sprites::TreeSpriteAtlas,
    palette_ssbos: [GpuBuf; FRAMES_IN_FLIGHT],
    swe_debug_ssbos: [GpuBuf; FRAMES_IN_FLIGHT],
    env_cube: env_cube::EnvCubeResources,
    path_tracer: path_tracer::PathTracerResources,
    volumetric_fog: volumetric_fog::VolumetricFogResources,
    timestamp_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    timestamp_written: [bool; FRAMES_IN_FLIGHT],
    last_gpu_ms: [f32; 14],
    debug_cfg: RenderDebugConfig,
    destroyed: bool,
}


impl VoxelMeshPipeline {
    pub fn set_debug_config(&mut self, cfg: RenderDebugConfig) {
        self.debug_cfg = cfg;
    }


    /// Akışla yüklenen `LOD 0` chunk sayacı (yeni yakın chunk geldiğinde flora tazelemek için).
    pub fn lod0_upload_gen(&self) -> u64 {
        self.lod0_upload_gen
    }

    /// Açık/ormanlık biyomlar için rüzgarla süzülen ortam parçacık parametrelerini günceller.
    pub fn set_ambient_weather(&mut self, params: [f32; 4]) {
        self.last_ambient_params = params;
    }

    /// Biyoma özel color grading / split-toning parametrelerini günceller.
    pub fn set_biome_grade(&mut self, shadow_sat: [f32; 4], highlight_str: [f32; 4]) {
        self.last_grade_shadow = shadow_sat;
        self.last_grade_highlight = highlight_str;
    }

    /// 3B Voksel GI doluluk ızgarasını GPU'ya yükler ve bir sonraki karede compute ışık yayılımını tetikler.
    pub fn reset_path_tracing_history(&mut self) {
        self.path_tracer.reset_history();
    }

    pub fn upload_gi_occupancy(
        &mut self,
        origin_m: [f32; 3],
        occ_bytes: &[u8],
        total_steps: u32,
        initial_steps: u32,
    ) {
        self.voxel_gi
            .upload_occupancy(origin_m, occ_bytes, total_steps, initial_steps);
    }

    /// Güneş açısı belirgin değiştiğinde GI yayılımını yeniden çalıştırır.
    pub fn mark_gi_sun_dirty(&mut self, total_steps: u32, initial_steps: u32) {
        self.voxel_gi.mark_sun_dirty(total_steps, initial_steps);
    }

    /// 2-seviyeli `6.25 cm` Voxel Ray Tracing Brickmap'ini GPU SSBO'larına yükler.
    pub fn upload_rt_brickmap(&mut self, grid: &[u32], pool: &[u32]) {
        self.voxel_rt.upload(grid, pool);
    }

    /// Canlı biyom malzeme renk tablosunu (`64 × vec4`, `a > 0.5` ise aktif) GPU SSBO'suna yükler.
    pub fn upload_mat_palette(&mut self, frame_idx: usize, palette: &[[f32; 4]; 64]) {
        let slot = frame_idx % FRAMES_IN_FLIGHT;
        if let Some(alloc) = self.palette_ssbos[slot].allocation.as_mut() {
            if let Some(mapped) = alloc.mapped_slice_mut() {
                let bytes = bytemuck::cast_slice(palette);
                mapped[..bytes.len()].copy_from_slice(bytes);
            }
        }
    }

    /// Otomatik ekran görüntüsü doğrulaması için son LDR renk görüntüsünü CPU'ya okur.
    pub fn readback_rgba(&self, ctx: &VulkanContext) -> Result<(u32, u32, Vec<u8>), String> {
        let width = self.post_process.post_target.extent.width;
        let height = self.post_process.post_target.extent.height;
        let byte_len = (width as u64) * (height as u64) * 4;
        let mut staging = GpuBuf::create(
            ctx,
            byte_len,
            vk::BufferUsageFlags::TRANSFER_DST,
            MemoryLocation::GpuToCpu,
            "mesh_readback_staging",
        )?;
        let copy = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        let copy_res = ctx.execute_immediate(|cmd| unsafe {
            ctx.device.cmd_copy_image_to_buffer(
                cmd,
                self.post_process.post_target.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                staging.buffer,
                &[copy],
            );
        });
        if let Err(e) = copy_res {
            staging.destroy(ctx);
            return Err(e);
        }
        let pixels = match staging
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
        {
            Some(m) => m[..byte_len as usize].to_vec(),
            None => {
                staging.destroy(ctx);
                return Err("Readback tamponu eslenemedi".to_string());
            }
        };
        staging.destroy(ctx);
        Ok((width, height, pixels))
    }

    pub fn destroy(&mut self, ctx: &VulkanContext) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        unsafe {
            let _ = ctx.device.device_wait_idle();
            ctx.device.destroy_pipeline(self.shadow_pipeline, None);
            ctx.device.destroy_pipeline(self.flora_shadow_pipeline, None);
            ctx.device.destroy_pipeline(self.sky_pipeline, None);
            ctx.device.destroy_pipeline(self.solid_pipeline, None);
            ctx.device.destroy_pipeline(self.solid_earlyz_pipeline, None);
            ctx.device.destroy_pipeline(self.solid_envcube_pipeline, None);
            ctx.device.destroy_pipeline(self.mirror_solid_pipeline, None);
            ctx.device.destroy_pipeline(self.depth_prepass_pipeline, None);
            ctx.device.destroy_pipeline(self.flora_pipeline, None);
            ctx.device.destroy_pipeline(self.flora_cutout_pipeline, None);
            ctx.device
                .destroy_pipeline(self.flora_wireframe_pipeline, None);
            ctx.device
                .destroy_pipeline(self.mirror_flora_pipeline, None);
            ctx.device.destroy_pipeline(self.weather_pipeline, None);
            ctx.device.destroy_pipeline(self.wireframe_pipeline, None);
            ctx.device.destroy_pipeline(self.water_pipeline, None);
            ctx.device
                .destroy_pipeline(self.planar_refl_voxel_pipeline, None);
            ctx.device
                .destroy_pipeline(self.planar_refl_flora_pipeline, None);
            ctx.device.destroy_pipeline(self.cloud_pipeline, None);
            ctx.device.destroy_pipeline(self.gtao_pipeline, None);
            ctx.device.destroy_pipeline(self.hud_pipeline, None);
            ctx.device.destroy_sampler(self.depth_sampler, None);
            ctx.device.destroy_sampler(self.water_refract_sampler, None);
            ctx.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            ctx.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            if self.timestamp_pool != vk::QueryPool::null() {
                ctx.device.destroy_query_pool(self.timestamp_pool, None);
            }
            ctx.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
        self.color_target.destroy(ctx);
        self.water_refract_target.destroy(ctx);
        self.planar_refl_color.destroy(ctx);
        self.planar_refl_depth.destroy(ctx);
        self.depth_target.destroy(ctx);
        self.post_process.destroy(ctx);
        self.hiz_cull.destroy(ctx);
        self.voxel_gi.destroy(ctx);
        self.voxel_rt.destroy(ctx);
        self.cloud_noise.destroy(ctx);
        self.tree_sprites.destroy(ctx);
        for buf in &mut self.swe_debug_ssbos {
            buf.destroy(ctx);
        }
        for buf in &mut self.palette_ssbos {
            buf.destroy(ctx);
        }
        self.env_cube.destroy(ctx);
        self.path_tracer.destroy(ctx);
        self.volumetric_fog.destroy(ctx);
        self.shadow_map.destroy(ctx);
        for ubo in &mut self.scene_ubos {
            ubo.destroy(ctx);
        }
        for ubo in &mut self.mirror_ubos {
            ubo.destroy(ctx);
        }
        self.hud_buffer.destroy(ctx);
        self.hud_buffer_alt.destroy(ctx);
        self.arena_vb.destroy(ctx);
        self.arena_ib.destroy(ctx);
        for b in &mut self.staging_buffers {
            b.destroy(ctx);
        }
        for b in &mut self.chunk_meta_ssbos {
            b.destroy(ctx);
        }
        for b in &mut self.indirect_buffers {
            b.destroy(ctx);
        }
        self.flora_vertex_buffer.destroy(ctx);
        self.flora_index_buffer.destroy(ctx);
        for b in &mut self.flora_instance_buffers {
            b.destroy(ctx);
        }
        self.dynamic_chunks.clear();
        self.held_chunk_keys.clear();
        self.hovered_chunk_keys.clear();
        self.active_chunk_keys.clear();
        self.dynamic_tex_shifts.clear();
        self.dynamic_rotations.clear();
        for q in &mut self.retired_vb_slices {
            q.clear();
        }
        for q in &mut self.retired_ib_slices {
            q.clear();
        }
    }
}
