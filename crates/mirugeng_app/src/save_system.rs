//! Dünya kayıt/yükleme sistemi: kazınan yüzeyler, inşa edilen bloklar (voxel deltaları),
//! oyuncu konumu ve envanter dahil tüm kalıcı durumu tek ikili dosyada saklar.

use std::fs;
use std::path::PathBuf;

use glam::{DVec3, Vec3};
use mirugeng_voxel::{ChunkKey, EditableMicroWorld, GreedyChunkMesh, MICRO_VOXEL_M};

use crate::catalog::CATALOG_ITEMS;
use crate::chat::{ChatLineKind, GameMode};
use crate::inventory::{InventoryState, ItemStack, INV_HOTBAR_SLOTS, INV_TOTAL_SLOTS};
use crate::MirugengApp;

const SAVE_MAGIC: &[u8; 4] = b"MIRV";
const SAVE_VERSION: u32 = 2;

pub fn weather_mode_to_u8(mode: crate::weather::WeatherMode) -> u8 {
    match mode {
        crate::weather::WeatherMode::AutoBiome => 0,
        crate::weather::WeatherMode::Clear => 1,
        crate::weather::WeatherMode::Rain => 2,
        crate::weather::WeatherMode::Storm => 3,
        crate::weather::WeatherMode::Snow => 4,
    }
}

pub fn weather_mode_from_u8(v: u8) -> crate::weather::WeatherMode {
    match v {
        0 => crate::weather::WeatherMode::AutoBiome,
        1 => crate::weather::WeatherMode::Clear,
        2 => crate::weather::WeatherMode::Rain,
        3 => crate::weather::WeatherMode::Storm,
        4 => crate::weather::WeatherMode::Snow,
        _ => crate::weather::WeatherMode::Clear,
    }
}

pub struct SaveData {
    pub seed: u64,
    pub feet: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub game_mode: GameMode,
    pub inventory: InventoryState,
    pub sun_angle: f32,
    pub auto_sun: bool,
    pub time_scale: f32,
    pub world_time: f32,
    pub health: f32,
    pub energy: f32,
    pub hunger: f32,
    pub thirst: f32,
    pub day_count: u32,
    pub weather_mode: u8,
    pub deltas: Vec<mirugeng_voxel::editable_world::ChunkVoxelDelta>,
    pub respawn_pos: Option<DVec3>,
    pub placed_torches: Vec<crate::build_mode::PlacedTorch>,
    pub placed_beds: Vec<crate::build_mode::PlacedBed>,
    pub placed_doors: Vec<crate::build_mode::PlacedDoor>,
    pub placed_furnaces: Vec<crate::furnace::PlacedFurnace>,
    pub placed_chests: Vec<crate::storage::PlacedChest>,
    pub placed_workbenches: Vec<crate::storage::PlacedWorkbench>,
    pub planted_crops: Vec<crate::storage::PlantedCrop>,
    pub leather_vest_equipped: bool,
}

pub fn autosave_enabled() -> bool {
    std::env::var_os("MIRUGENG_NO_SAVE").is_none()
}

pub fn save_path() -> PathBuf {
    if let Some(raw) = std::env::var_os("MIRUGENG_SAVE_PATH") {
        if !raw.is_empty() {
            return PathBuf::from(raw);
        }
    }
    let base = if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        PathBuf::from(xdg)
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".local").join("share")
    } else {
        PathBuf::from(".")
    };
    base.join("mirugeng").join("world.save")
}

fn write_inv(w: &mut Vec<u8>, inv: &InventoryState) {
    w.extend_from_slice(&(inv.active_slot as u32).to_le_bytes());
    for slot in inv.slots.iter() {
        match slot {
            Some(st) => {
                w.push(1);
                w.extend_from_slice(&(st.item as u32).to_le_bytes());
                w.extend_from_slice(&st.count.to_le_bytes());
            }
            None => w.push(0),
        }
    }
    w.extend_from_slice(&(inv.voxel_remainder.len() as u32).to_le_bytes());
    for &rem in inv.voxel_remainder.iter() {
        w.extend_from_slice(&rem.to_le_bytes());
    }
}

fn read_inv(r: &mut &[u8]) -> Result<InventoryState, String> {
    let active = read_u32(r)? as usize;
    let mut inv = InventoryState::empty();
    for i in 0..INV_TOTAL_SLOTS {
        let present = read_u8(r)?;
        if present != 0 {
            let item = read_u32(r)? as usize;
            let count = read_u32(r)?;
            if item < CATALOG_ITEMS.len() && count > 0 {
                inv.slots[i] = Some(ItemStack::new(item, count));
            }
        }
    }
    let rem_len = read_u32(r)? as usize;
    let max_rem = (crate::inventory::INV_VOXELS_PER_ITEM as u16).saturating_sub(1);
    for i in 0..rem_len.min(inv.voxel_remainder.len()) {
        inv.voxel_remainder[i] = read_u16(r)?.min(max_rem);
    }
    for _ in rem_len.min(inv.voxel_remainder.len())..rem_len {
        let _ = read_u16(r)?;
    }
    inv.active_slot = active.min(INV_HOTBAR_SLOTS - 1);
    inv.open = false;
    inv.hover_slot = None;
    inv.craft_hover = None;
    inv.cursor_stack = None;
    Ok(inv)
}

fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

const MAX_UNDO_EDITS_PER_OBJ: usize = 65_536;

fn write_undo_edits(out: &mut Vec<u8>, edits: &[(i32, i32, i32, u8)]) {
    let n = edits.len().min(MAX_UNDO_EDITS_PER_OBJ);
    write_u32(out, n as u32);
    for &(vx, vy, vz, mat) in &edits[..n] {
        write_i32(out, vx);
        write_i32(out, vy);
        write_i32(out, vz);
        out.push(mat);
    }
}

fn read_undo_edits(r: &mut &[u8]) -> Result<Vec<(i32, i32, i32, u8)>, String> {
    let count = read_u32(r)? as usize;
    if count > MAX_UNDO_EDITS_PER_OBJ {
        return Err("kayit dosyasi gecersiz undo_edits sayisi".into());
    }
    let mut edits = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let vx = read_i32(r)?;
        let vy = read_i32(r)?;
        let vz = read_i32(r)?;
        let mat = read_u8(r)?;
        edits.push((vx, vy, vz, mat));
    }
    Ok(edits)
}

fn read_u8(r: &mut &[u8]) -> Result<u8, String> {
    if r.is_empty() {
        return Err("beklenmeyen dosya sonu".into());
    }
    let v = r[0];
    *r = &r[1..];
    Ok(v)
}
fn read_u16(r: &mut &[u8]) -> Result<u16, String> {
    let b = read_bytes(r, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}
fn read_u32(r: &mut &[u8]) -> Result<u32, String> {
    let b = read_bytes(r, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn read_i32(r: &mut &[u8]) -> Result<i32, String> {
    let b = read_bytes(r, 4)?;
    Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn read_u64(r: &mut &[u8]) -> Result<u64, String> {
    let b = read_bytes(r, 8)?;
    Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}
fn read_f32(r: &mut &[u8]) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32(r)?))
}
fn read_f64(r: &mut &[u8]) -> Result<f64, String> {
    Ok(f64::from_bits(read_u64(r)?))
}
fn read_bytes<'a>(r: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    if r.len() < n {
        return Err("beklenmeyen dosya sonu".into());
    }
    let (a, b) = r.split_at(n);
    *r = b;
    Ok(a)
}

/// Kayıt yüklenirken akış motorunun başlangıçta `loaded` saydığı (bu yüzden tekrar
/// stream etmeyeceği) ama ham arazi ağı boş olduğu için `near_chunks` içinde bulunmayan
/// hava chunk'larına denk gelen düzenlemeleri dünyaya uygular ve GPU yükleme kuyruğuna ekler.
pub fn collect_loaded_edited_uploads(
    world: &mut EditableMicroWorld,
    streamer: &mirugeng_voxel::InfiniteChunkStreamer,
    edited_keys: &[(i32, i32, i32)],
    startup_uploads: &mut std::collections::VecDeque<(ChunkKey, [f32; 3], f32, GreedyChunkMesh)>,
) {
    for &key in edited_keys {
        let ckey = (0u8, key.0, key.1, key.2);
        if !streamer.is_loaded(ckey) || world.is_edited_lod0(key) {
            continue;
        }
        if let Some((origin, mesh)) = world.ensure_streamed_lod0_from_deltas(key) {
            if !mesh.is_empty() {
                startup_uploads.push_back((ckey, origin, MICRO_VOXEL_M, mesh));
            }
        }
    }
}

pub fn load_save_file() -> Result<Option<SaveData>, String> {
    if !autosave_enabled() {
        return Ok(None);
    }
    load_save_file_from(&save_path())
}

pub fn load_save_file_from(path: &std::path::Path) -> Result<Option<SaveData>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|e| format!("kayit okunamadi ({}): {e}", path.display()))?;
    let mut r: &[u8] = &bytes;
    let magic = read_bytes(&mut r, 4)?;
    if magic != SAVE_MAGIC {
        return Err("gecersiz kayit dosyasi (magic)".into());
    }
    let version = read_u32(&mut r)?;
    if version != 1 && version != SAVE_VERSION {
        return Err(format!("desteklenmeyen kayit surumu: {version}"));
    }
    let seed = read_u64(&mut r)?;
    let feet = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
    let yaw = read_f32(&mut r)?;
    let pitch = read_f32(&mut r)?;
    if !feet.is_finite() || !yaw.is_finite() || !pitch.is_finite() {
        return Err("kayit dosyasi gecersiz oyuncu koordinati (NaN/Inf)".into());
    }
    let game_mode = match read_u8(&mut r)? {
        1 => GameMode::Creative,
        _ => GameMode::Survival,
    };
    let mut inventory = read_inv(&mut r)?;
    let sun_angle = read_f32(&mut r)?;
    let auto_sun = read_u8(&mut r)? != 0;
    let time_scale = read_f32(&mut r)?;
    let world_time = read_f32(&mut r)?;
    if !sun_angle.is_finite() || !time_scale.is_finite() || !world_time.is_finite() {
        return Err("kayit dosyasi gecersiz zaman/gunes degeri (NaN/Inf)".into());
    }
    let (health, energy, hunger, thirst, day_count, weather_mode) = if version >= 2 {
        let health = read_f32(&mut r)?;
        let energy = read_f32(&mut r)?;
        let hunger = read_f32(&mut r)?;
        let thirst = read_f32(&mut r)?;
        if !health.is_finite() || !energy.is_finite() || !hunger.is_finite() || !thirst.is_finite()
        {
            return Err("kayit dosyasi gecersiz hayatta kalma degeri (NaN/Inf)".into());
        }
        let day_count = read_u32(&mut r)?.max(1);
        let weather_mode = read_u8(&mut r)?;
        (
            health.clamp(0.0, 100.0),
            energy.clamp(0.0, 100.0),
            hunger.clamp(0.0, 100.0),
            thirst.clamp(0.0, 100.0),
            day_count,
            weather_mode,
        )
    } else {
        (
            100.0,
            100.0,
            100.0,
            100.0,
            1,
            weather_mode_to_u8(crate::weather::WeatherMode::Clear),
        )
    };
    let chunk_count = read_u32(&mut r)? as usize;
    if chunk_count > 4_000_000 {
        return Err("kayit dosyasi cok buyuk chunk sayisi".into());
    }
    let mut deltas = Vec::with_capacity(chunk_count.min(65536));
    for _ in 0..chunk_count {
        let cx = read_i32(&mut r)?;
        let cy = read_i32(&mut r)?;
        let cz = read_i32(&mut r)?;
        let n = read_u32(&mut r)? as usize;
        if n > 32_768 {
            return Err("kayit dosyasi gecersiz voxel delta sayisi".into());
        }
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            let idx = read_u16(&mut r)?;
            let mat = read_u8(&mut r)?;
            if idx >= 32_768 || mat == u8::MAX {
                return Err("kayit dosyasi gecersiz voxel delta girdisi".into());
            }
            entries.push((idx, mat));
        }
        if !entries.is_empty() {
            deltas.push(((cx, cy, cz), entries));
        }
    }
    // İsteğe bağlı geriye uyumlu alet dayanıklılığı kuyruğu (`b"DUR1"`).
    if r.len() >= 4 && &r[..4] == b"DUR1" {
        let _ = read_bytes(&mut r, 4)?;
        for i in 0..INV_TOTAL_SLOTS {
            let dur = read_u16(&mut r)?;
            if let Some(st) = inventory.slots[i].as_mut() {
                let max_d = crate::catalog::max_durability_for(
                    CATALOG_ITEMS[st.item.min(CATALOG_ITEMS.len() - 1)].role,
                );
                if max_d > 0 {
                    st.durability = if dur == 0 { max_d } else { dur.min(max_d) };
                }
            }
        }
    }
    // İsteğe bağlı geriye uyumlu sığınak/yerleştirilmiş nesne kuyruğu (`b"SHL1"`, `b"SHL2"`, `b"SHL3"` veya `b"SHL4"`).
    let mut respawn_pos: Option<DVec3> = None;
    let mut placed_torches: Vec<crate::build_mode::PlacedTorch> = Vec::new();
    let mut placed_beds: Vec<crate::build_mode::PlacedBed> = Vec::new();
    let mut placed_doors: Vec<crate::build_mode::PlacedDoor> = Vec::new();
    let mut placed_furnaces: Vec<crate::furnace::PlacedFurnace> = Vec::new();
    let mut placed_chests: Vec<crate::storage::PlacedChest> = Vec::new();
    let mut placed_workbenches: Vec<crate::storage::PlacedWorkbench> = Vec::new();
    let mut planted_crops: Vec<crate::storage::PlantedCrop> = Vec::new();
    let mut leather_vest_equipped = false;
    if r.len() >= 4
        && (&r[..4] == b"SHL1"
            || &r[..4] == b"SHL2"
            || &r[..4] == b"SHL3"
            || &r[..4] == b"SHL4")
    {
        let is_shl2 = matches!(&r[..4], b"SHL2" | b"SHL3" | b"SHL4");
        let is_shl3 = matches!(&r[..4], b"SHL3" | b"SHL4");
        let is_shl4 = &r[..4] == b"SHL4";
        let _ = read_bytes(&mut r, 4)?;
        let has_respawn = read_u8(&mut r)? != 0;
        if has_respawn {
            let rx = read_f64(&mut r)?;
            let ry = read_f64(&mut r)?;
            let rz = read_f64(&mut r)?;
            if !rx.is_finite() || !ry.is_finite() || !rz.is_finite() {
                return Err("kayit dosyasi gecersiz respawn koordinati (NaN/Inf)".into());
            }
            respawn_pos = Some(DVec3::new(rx, ry, rz));
        }
        let torch_count = read_u32(&mut r)? as usize;
        if torch_count > 10_000 {
            return Err("kayit dosyasi cok buyuk mesale sayisi".into());
        }
        placed_torches.reserve(torch_count.min(1024));
        for _ in 0..torch_count {
            let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let flame_pos = Vec3::new(read_f32(&mut r)?, read_f32(&mut r)?, read_f32(&mut r)?);
            let is_campfire = read_u8(&mut r)? != 0;
            if !aabb_min.is_finite() || !aabb_max.is_finite() || !flame_pos.is_finite() {
                return Err("kayit dosyasi gecersiz mesale koordinati (NaN/Inf)".into());
            }
            let undo_edits = if is_shl2 {
                read_undo_edits(&mut r)?
            } else {
                Vec::new()
            };
            placed_torches.push(crate::build_mode::PlacedTorch {
                aabb_min,
                aabb_max,
                flame_pos,
                undo_edits,
                is_campfire,
            });
        }
        let bed_count = read_u32(&mut r)? as usize;
        if bed_count > 1_000 {
            return Err("kayit dosyasi cok buyuk yatak sayisi".into());
        }
        placed_beds.reserve(bed_count.min(256));
        for _ in 0..bed_count {
            let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let yaw = read_u8(&mut r)?;
            if !pos.is_finite() || !aabb_min.is_finite() || !aabb_max.is_finite() {
                return Err("kayit dosyasi gecersiz yatak koordinati (NaN/Inf)".into());
            }
            let undo_edits = if is_shl2 {
                read_undo_edits(&mut r)?
            } else {
                Vec::new()
            };
            placed_beds.push(crate::build_mode::PlacedBed {
                pos,
                aabb_min,
                aabb_max,
                yaw,
                undo_edits,
            });
        }
        let door_count = read_u32(&mut r)? as usize;
        if door_count > 1_000 {
            return Err("kayit dosyasi cok buyuk kapi sayisi".into());
        }
        placed_doors.reserve(door_count.min(256));
        for _ in 0..door_count {
            let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
            let yaw = read_u8(&mut r)?;
            let is_open = read_u8(&mut r)? != 0;
            if !pos.is_finite() || !aabb_min.is_finite() || !aabb_max.is_finite() {
                return Err("kayit dosyasi gecersiz kapi koordinati (NaN/Inf)".into());
            }
            let undo_edits = if is_shl2 {
                read_undo_edits(&mut r)?
            } else {
                Vec::new()
            };
            placed_doors.push(crate::build_mode::PlacedDoor {
                pos,
                aabb_min,
                aabb_max,
                yaw,
                is_open,
                undo_edits,
            });
        }
        if is_shl3 && r.len() >= 4 {
            let furnace_count = read_u32(&mut r)? as usize;
            if furnace_count > 1_000 {
                return Err("kayit dosyasi cok buyuk ocak sayisi".into());
            }
            placed_furnaces.reserve(furnace_count.min(256));
            for _ in 0..furnace_count {
                let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let yaw = read_u8(&mut r)?;
                let undo_edits = read_undo_edits(&mut r)?;
                let read_opt_stack = |cur: &mut &[u8]| -> Result<(Option<usize>, u32), String> {
                    let has = read_u8(cur)? != 0;
                    if has {
                        let id = read_u32(cur)? as usize;
                        let cnt = read_u32(cur)?;
                        if id < CATALOG_ITEMS.len() && cnt > 0 {
                            Ok((Some(id), cnt))
                        } else {
                            Ok((None, 0))
                        }
                    } else {
                        Ok((None, 0))
                    }
                };
                let (input_item, input_count) = read_opt_stack(&mut r)?;
                let (fuel_item, fuel_count) = read_opt_stack(&mut r)?;
                let (output_item, output_count) = read_opt_stack(&mut r)?;
                let burn_time_left = read_f32(&mut r)?;
                let burn_time_max = read_f32(&mut r)?;
                let cook_progress = read_f32(&mut r)?;
                let cook_duration = read_f32(&mut r)?;
                if !pos.is_finite()
                    || !aabb_min.is_finite()
                    || !aabb_max.is_finite()
                    || !burn_time_left.is_finite()
                    || !burn_time_max.is_finite()
                    || !cook_progress.is_finite()
                    || !cook_duration.is_finite()
                {
                    return Err("kayit dosyasi gecersiz ocak verisi (NaN/Inf)".into());
                }
                let burn_time_left = burn_time_left.max(0.0);
                let burn_time_max = burn_time_max.max(0.0);
                let cook_progress = cook_progress.max(0.0);
                let cook_duration = cook_duration.max(0.0);
                placed_furnaces.push(crate::furnace::PlacedFurnace {
                    pos,
                    aabb_min,
                    aabb_max,
                    yaw,
                    undo_edits,
                    input_item,
                    input_count,
                    fuel_item,
                    fuel_count,
                    output_item,
                    output_count,
                    burn_time_left,
                    burn_time_max,
                    cook_progress,
                    cook_duration,
                });
            }
        }
        if is_shl4 {
            let chest_count = read_u32(&mut r)? as usize;
            if chest_count > 1_000 {
                return Err("kayit dosyasi cok buyuk sandik sayisi".into());
            }
            placed_chests.reserve(chest_count.min(256));
            for _ in 0..chest_count {
                let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let yaw = read_u8(&mut r)?;
                if !pos.is_finite() || !aabb_min.is_finite() || !aabb_max.is_finite() {
                    return Err("kayit dosyasi gecersiz sandik koordinati (NaN/Inf)".into());
                }
                let undo_edits = read_undo_edits(&mut r)?;
                let mut slots = [None; crate::storage::CHEST_SLOTS];
                for slot in slots.iter_mut() {
                    let has = read_u8(&mut r)? != 0;
                    if has {
                        let item = read_u32(&mut r)? as usize;
                        let count = read_u32(&mut r)?;
                        let dur = read_u16(&mut r)?;
                        if item < CATALOG_ITEMS.len() && count > 0 {
                            let max_s = crate::inventory::max_stack_for(item).max(1);
                            let max_d = crate::catalog::max_durability_for(CATALOG_ITEMS[item].role);
                            let durability = if max_d > 0 {
                                if dur == 0 {
                                    max_d
                                } else {
                                    dur.min(max_d)
                                }
                            } else {
                                dur
                            };
                            *slot = Some(ItemStack {
                                item,
                                count: count.min(max_s),
                                durability,
                            });
                        }
                    }
                }
                placed_chests.push(crate::storage::PlacedChest {
                    pos,
                    aabb_min,
                    aabb_max,
                    yaw,
                    undo_edits,
                    slots,
                });
            }
            let workbench_count = read_u32(&mut r)? as usize;
            if workbench_count > 1_000 {
                return Err("kayit dosyasi cok buyuk calisma masasi sayisi".into());
            }
            placed_workbenches.reserve(workbench_count.min(256));
            for _ in 0..workbench_count {
                let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_min = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let aabb_max = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let yaw = read_u8(&mut r)?;
                if !pos.is_finite() || !aabb_min.is_finite() || !aabb_max.is_finite() {
                    return Err("kayit dosyasi gecersiz calisma masasi koordinati (NaN/Inf)".into());
                }
                let undo_edits = read_undo_edits(&mut r)?;
                placed_workbenches.push(crate::storage::PlacedWorkbench {
                    pos,
                    aabb_min,
                    aabb_max,
                    yaw,
                    undo_edits,
                });
            }
            let crop_count = read_u32(&mut r)? as usize;
            if crop_count > 4_000 {
                return Err("kayit dosyasi cok buyuk ekin sayisi".into());
            }
            planted_crops.reserve(crop_count.min(256));
            for _ in 0..crop_count {
                let pos = DVec3::new(read_f64(&mut r)?, read_f64(&mut r)?, read_f64(&mut r)?);
                let stage = read_u8(&mut r)?;
                let timer_s = read_f32(&mut r)?;
                let kind = read_u8(&mut r)?;
                if !pos.is_finite() || !timer_s.is_finite() {
                    return Err("kayit dosyasi gecersiz ekin verisi (NaN/Inf)".into());
                }
                planted_crops.push(crate::storage::PlantedCrop {
                    pos,
                    stage: stage.min(crate::storage::CROP_MATURE_STAGE),
                    timer_s: timer_s.max(0.0),
                    kind: kind.min(1),
                });
            }
            leather_vest_equipped = read_u8(&mut r)? != 0;
        }
    }
    Ok(Some(SaveData {
        seed,
        feet,
        yaw,
        pitch,
        game_mode,
        inventory,
        sun_angle,
        auto_sun,
        time_scale,
        world_time,
        health,
        energy,
        hunger,
        thirst,
        day_count,
        weather_mode,
        deltas,
        respawn_pos,
        placed_torches,
        placed_beds,
        placed_doors,
        placed_furnaces,
        placed_chests,
        placed_workbenches,
        planted_crops,
        leather_vest_equipped,
    }))
}

pub fn write_save_file(data: &SaveData) -> Result<PathBuf, String> {
    let path = save_path();
    write_save_file_to(&path, data)?;
    Ok(path)
}

pub fn write_save_file_to(path: &std::path::Path, data: &SaveData) -> Result<(), String> {
    let mut out: Vec<u8> = Vec::with_capacity(1024 + data.deltas.len() * 64);
    out.extend_from_slice(SAVE_MAGIC);
    write_u32(&mut out, SAVE_VERSION);
    write_u64(&mut out, data.seed);
    write_f64(&mut out, data.feet.x);
    write_f64(&mut out, data.feet.y);
    write_f64(&mut out, data.feet.z);
    write_f32(&mut out, data.yaw);
    write_f32(&mut out, data.pitch);
    out.push(match data.game_mode {
        GameMode::Creative => 1,
        _ => 0,
    });
    write_inv(&mut out, &data.inventory);
    write_f32(&mut out, data.sun_angle);
    out.push(if data.auto_sun { 1 } else { 0 });
    write_f32(&mut out, data.time_scale);
    write_f32(&mut out, data.world_time);
    write_f32(&mut out, data.health);
    write_f32(&mut out, data.energy);
    write_f32(&mut out, data.hunger);
    write_f32(&mut out, data.thirst);
    write_u32(&mut out, data.day_count.max(1));
    out.push(data.weather_mode);
    write_u32(&mut out, data.deltas.len() as u32);
    for ((cx, cy, cz), entries) in &data.deltas {
        write_i32(&mut out, *cx);
        write_i32(&mut out, *cy);
        write_i32(&mut out, *cz);
        write_u32(&mut out, entries.len() as u32);
        for &(idx, mat) in entries {
            write_u16(&mut out, idx);
            out.push(mat);
        }
    }
    out.extend_from_slice(b"DUR1");
    for slot in data.inventory.slots.iter() {
        let dur = slot.map(|s| s.durability).unwrap_or(0);
        write_u16(&mut out, dur);
    }
    out.extend_from_slice(b"SHL4");
    match data.respawn_pos {
        Some(rp) => {
            out.push(1);
            write_f64(&mut out, rp.x);
            write_f64(&mut out, rp.y);
            write_f64(&mut out, rp.z);
        }
        None => out.push(0),
    }
    let torch_n = data.placed_torches.len().min(10_000);
    write_u32(&mut out, torch_n as u32);
    for t in &data.placed_torches[..torch_n] {
        write_f64(&mut out, t.aabb_min.x);
        write_f64(&mut out, t.aabb_min.y);
        write_f64(&mut out, t.aabb_min.z);
        write_f64(&mut out, t.aabb_max.x);
        write_f64(&mut out, t.aabb_max.y);
        write_f64(&mut out, t.aabb_max.z);
        write_f32(&mut out, t.flame_pos.x);
        write_f32(&mut out, t.flame_pos.y);
        write_f32(&mut out, t.flame_pos.z);
        out.push(if t.is_campfire { 1 } else { 0 });
        write_undo_edits(&mut out, &t.undo_edits);
    }
    let bed_n = data.placed_beds.len().min(1_000);
    write_u32(&mut out, bed_n as u32);
    for b in &data.placed_beds[..bed_n] {
        write_f64(&mut out, b.pos.x);
        write_f64(&mut out, b.pos.y);
        write_f64(&mut out, b.pos.z);
        write_f64(&mut out, b.aabb_min.x);
        write_f64(&mut out, b.aabb_min.y);
        write_f64(&mut out, b.aabb_min.z);
        write_f64(&mut out, b.aabb_max.x);
        write_f64(&mut out, b.aabb_max.y);
        write_f64(&mut out, b.aabb_max.z);
        out.push(b.yaw);
        write_undo_edits(&mut out, &b.undo_edits);
    }
    let door_n = data.placed_doors.len().min(1_000);
    write_u32(&mut out, door_n as u32);
    for d in &data.placed_doors[..door_n] {
        write_f64(&mut out, d.pos.x);
        write_f64(&mut out, d.pos.y);
        write_f64(&mut out, d.pos.z);
        write_f64(&mut out, d.aabb_min.x);
        write_f64(&mut out, d.aabb_min.y);
        write_f64(&mut out, d.aabb_min.z);
        write_f64(&mut out, d.aabb_max.x);
        write_f64(&mut out, d.aabb_max.y);
        write_f64(&mut out, d.aabb_max.z);
        out.push(d.yaw);
        out.push(if d.is_open { 1 } else { 0 });
        write_undo_edits(&mut out, &d.undo_edits);
    }
    let furnace_n = data.placed_furnaces.len().min(1_000);
    write_u32(&mut out, furnace_n as u32);
    for f in &data.placed_furnaces[..furnace_n] {
        write_f64(&mut out, f.pos.x);
        write_f64(&mut out, f.pos.y);
        write_f64(&mut out, f.pos.z);
        write_f64(&mut out, f.aabb_min.x);
        write_f64(&mut out, f.aabb_min.y);
        write_f64(&mut out, f.aabb_min.z);
        write_f64(&mut out, f.aabb_max.x);
        write_f64(&mut out, f.aabb_max.y);
        write_f64(&mut out, f.aabb_max.z);
        out.push(f.yaw);
        write_undo_edits(&mut out, &f.undo_edits);
        let write_opt_stack = |buf: &mut Vec<u8>, item: Option<usize>, cnt: u32| {
            if let Some(id) = item {
                if cnt > 0 {
                    buf.push(1);
                    write_u32(buf, id as u32);
                    write_u32(buf, cnt);
                    return;
                }
            }
            buf.push(0);
        };
        write_opt_stack(&mut out, f.input_item, f.input_count);
        write_opt_stack(&mut out, f.fuel_item, f.fuel_count);
        write_opt_stack(&mut out, f.output_item, f.output_count);
        write_f32(&mut out, f.burn_time_left);
        write_f32(&mut out, f.burn_time_max);
        write_f32(&mut out, f.cook_progress);
        write_f32(&mut out, f.cook_duration);
    }
    let chest_n = data.placed_chests.len().min(1_000);
    write_u32(&mut out, chest_n as u32);
    for c in &data.placed_chests[..chest_n] {
        write_f64(&mut out, c.pos.x);
        write_f64(&mut out, c.pos.y);
        write_f64(&mut out, c.pos.z);
        write_f64(&mut out, c.aabb_min.x);
        write_f64(&mut out, c.aabb_min.y);
        write_f64(&mut out, c.aabb_min.z);
        write_f64(&mut out, c.aabb_max.x);
        write_f64(&mut out, c.aabb_max.y);
        write_f64(&mut out, c.aabb_max.z);
        out.push(c.yaw);
        write_undo_edits(&mut out, &c.undo_edits);
        for slot in &c.slots {
            match slot {
                Some(st) if st.count > 0 && st.item < CATALOG_ITEMS.len() => {
                    out.push(1);
                    write_u32(&mut out, st.item as u32);
                    write_u32(&mut out, st.count);
                    write_u16(&mut out, st.durability);
                }
                _ => out.push(0),
            }
        }
    }
    let wb_n = data.placed_workbenches.len().min(1_000);
    write_u32(&mut out, wb_n as u32);
    for wb in &data.placed_workbenches[..wb_n] {
        write_f64(&mut out, wb.pos.x);
        write_f64(&mut out, wb.pos.y);
        write_f64(&mut out, wb.pos.z);
        write_f64(&mut out, wb.aabb_min.x);
        write_f64(&mut out, wb.aabb_min.y);
        write_f64(&mut out, wb.aabb_min.z);
        write_f64(&mut out, wb.aabb_max.x);
        write_f64(&mut out, wb.aabb_max.y);
        write_f64(&mut out, wb.aabb_max.z);
        out.push(wb.yaw);
        write_undo_edits(&mut out, &wb.undo_edits);
    }
    let crop_n = data.planted_crops.len().min(4_000);
    write_u32(&mut out, crop_n as u32);
    for crop in &data.planted_crops[..crop_n] {
        write_f64(&mut out, crop.pos.x);
        write_f64(&mut out, crop.pos.y);
        write_f64(&mut out, crop.pos.z);
        out.push(crop.stage);
        write_f32(&mut out, crop.timer_s);
        out.push(crop.kind);
    }
    out.push(if data.leather_vest_equipped { 1 } else { 0 });
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("kayit klasoru olusturulamadi ({}): {e}", parent.display()))?;
        }
    }
    let tmp = path.with_extension("save.tmp");
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("kayit yazilamadi ({}): {e}", tmp.display()))?;
        f.write_all(&out)
            .map_err(|e| format!("kayit yazilamadi ({}): {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("kayit diske eslenemedi ({}): {e}", tmp.display()))?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("kayit tamamlanamadi ({}): {e}", path.display()));
    }
    Ok(())
}

impl MirugengApp {
    pub(crate) fn build_save_data(&self) -> SaveData {
        SaveData {
            seed: self.seed,
            feet: self.player.feet_pos,
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            game_mode: self.game_mode,
            inventory: self.inventory.clone(),
            sun_angle: self.sun_angle,
            auto_sun: self.auto_sun,
            time_scale: self.time_scale,
            world_time: self.world_time,
            health: self.vitals.health,
            energy: self.vitals.energy,
            hunger: self.vitals.hunger,
            thirst: self.vitals.thirst,
            day_count: self.vitals.day_count.max(1),
            weather_mode: weather_mode_to_u8(self.weather.mode),
            deltas: self.world.export_deltas(),
            respawn_pos: self.respawn_pos,
            placed_torches: self.placed_torches.clone(),
            placed_beds: self.placed_beds.clone(),
            placed_doors: self.placed_doors.clone(),
            placed_furnaces: self.placed_furnaces.clone(),
            placed_chests: self.placed_chests.clone(),
            placed_workbenches: self.placed_workbenches.clone(),
            planted_crops: self.planted_crops.clone(),
            leather_vest_equipped: self.leather_vest_equipped,
        }
    }

    pub(crate) fn save_game_now(&mut self, announce: bool) -> bool {
        let data = self.build_save_data();
        let count = data.deltas.len();
        match write_save_file(&data) {
            Ok(path) => {
                if announce {
                    let msg = format!(
                        "Kaydedildi: {} degisen chunk -> {}",
                        count,
                        path.display()
                    );
                    self.chat.push_line(&msg, ChatLineKind::Success);
                    self.chat.show_timer = self.chat.show_timer.max(4.0);
                    self.menu_dirty = true;
                    println!("[Mirugeng] {msg}");
                }
                true
            }
            Err(e) => {
                eprintln!("[Mirugeng] Kayit hatasi: {e}");
                if announce {
                    let msg = format!("Kayit hatasi: {e}");
                    self.chat.push_line(&msg, ChatLineKind::Error);
                    self.chat.show_timer = self.chat.show_timer.max(5.0);
                    self.menu_dirty = true;
                }
                false
            }
        }
    }

    /// Uygulama içinden (`F4` veya `/load`) kayıt dosyasını yeniden yükler.
    pub(crate) fn load_game_from_disk(&mut self) -> bool {
        let save = match load_save_file_from(&save_path()) {
            Ok(Some(s)) => s,
            Ok(None) => {
                self.chat.push_line("Kayit dosyasi bulunamadi.", ChatLineKind::Info);
                self.chat.show_timer = self.chat.show_timer.max(4.0);
                self.menu_dirty = true;
                return false;
            }
            Err(e) => {
                let msg = format!("Kayit yuklenemedi: {e}");
                self.chat.push_line(&msg, ChatLineKind::Error);
                self.chat.show_timer = self.chat.show_timer.max(5.0);
                self.menu_dirty = true;
                eprintln!("[Mirugeng] {msg}");
                return false;
            }
        };
        let seed = save.seed;
        let feet_v = save.feet.as_vec3();
        let t0 = std::time::Instant::now();
        let mut built = crate::world_gen::build_landscape_parallel(seed, feet_v);
        let near_chunks = std::mem::take(&mut built.near_chunks);
        let initial_keys = std::mem::take(&mut built.initial_keys);
        let mut world = EditableMicroWorld::new_from_chunks(seed, near_chunks);
        let edited_keys: Vec<(i32, i32, i32)> = save
            .deltas
            .iter()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|&(k, _)| k)
            .collect();
        let mut startup_uploads = std::collections::VecDeque::new();
        for (key, origin, mesh) in world.import_deltas(save.deltas) {
            startup_uploads.push_back((key, origin, MICRO_VOXEL_M, mesh));
        }
        let mut streamer = mirugeng_voxel::InfiniteChunkStreamer::new(seed, initial_keys);
        streamer.set_lod_quality(self.lod_quality);
        streamer.set_forward_shift_ratio(self.forward_shift_ratio);
        streamer.register_edited_lod0_chunks(&edited_keys);
        collect_loaded_edited_uploads(&mut world, &streamer, &edited_keys, &mut startup_uploads);

        self.seed = seed;
        self.world = world;
        self.streamer = streamer;
        self.reset_world_state(seed);
        self.pending_gpu_chunk_uploads = startup_uploads;
        self.stream_pending = 0;
        self.player.reset_physics_state();
        self.player.feet_pos = save.feet;
        self.player.yaw = save.yaw;
        self.player.pitch = save.pitch.clamp(-1.48, 1.48);
        self.build.drag_start = None;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        self.build.locked_preview = None;
        self.build.blueprint_active = false;
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        self.frozen_cull_vp = None;
        self.minimap.invalidate();
        self.inventory = save.inventory;
        self.game_mode = save.game_mode;
        self.sun_angle = save.sun_angle;
        self.auto_sun = save.auto_sun;
        self.time_scale = save.time_scale.clamp(0.0, 200.0);
        self.world_time = save.world_time;
        self.vitals.reset(save.sun_angle);
        self.vitals.health = save.health;
        self.vitals.energy = save.energy;
        self.vitals.hunger = save.hunger;
        self.vitals.thirst = save.thirst;
        self.vitals.day_count = save.day_count.max(1);
        self.weather.mode = weather_mode_from_u8(save.weather_mode);
        self.respawn_pos = save.respawn_pos;
        self.placed_torches = save.placed_torches;
        self.placed_beds = save.placed_beds;
        self.placed_doors = save.placed_doors;
        self.placed_furnaces = save.placed_furnaces;
        self.placed_chests = save.placed_chests;
        self.placed_workbenches = save.placed_workbenches;
        self.planted_crops = save.planted_crops;
        self.leather_vest_equipped = save.leather_vest_equipped;
        self.close_station();
        self.sync_campfire_instances();
        self.sync_planted_crop_instances();
        if self.game_mode == GameMode::Survival {
            self.tool_mode = crate::build_mode::ToolMode::DestroyPhysics;
        }
        self.apply_active_hotbar_item();

        if let Some(state) = self.render.as_mut() {
            if let Err(e) = state.pipeline.replace_world_buffers(
                &state.ctx,
                bytemuck::cast_slice(&built.vertices),
                bytemuck::cast_slice(&built.indices),
                built.chunks,
            ) {
                eprintln!("[Mirugeng] GPU kayit yukleme hatasi: {e}");
            }
            if self.trees_enabled {
                self.flora_streamer
                    .reset(seed, feet_v, &mut self.flora_lists);
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
                self.static_flora_colliders
                    .rebuild(self.flora_lists.as_slice());
            }
        }
        self.menu_dirty = true;
        let msg = format!(
            "Kayit yuklendi (SEED: {}, {} degisiklik, {:.0} ms).",
            seed,
            edited_keys.len(),
            t0.elapsed().as_secs_f32() * 1000.0
        );
        self.chat.push_line(&msg, ChatLineKind::Success);
        self.chat.show_timer = self.chat.show_timer.max(4.0);
        println!("[Mirugeng] {msg}");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{ItemStack, INV_TOTAL_SLOTS};

    fn unique_temp_save_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "mirugeng_{}_{}_{}.save",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn test_save_roundtrip_preserves_deltas_inventory_and_player() {
        let mut inv = InventoryState::empty();
        inv.active_slot = 3;
        inv.slots[0] = Some(ItemStack::new(1, 777));
        inv.slots[7] = Some(ItemStack::new(2, 42));
        inv.slots[2] = Some(ItemStack {
            item: crate::catalog::ITEM_STONE_PICKAXE,
            count: 1,
            durability: 37,
        });
        inv.voxel_remainder[1] = 321;
        let data = SaveData {
            seed: 123_456_789,
            feet: DVec3::new(12.5, 84.25, -33.75),
            yaw: 1.25,
            pitch: -0.4,
            game_mode: GameMode::Creative,
            inventory: inv,
            sun_angle: 0.7,
            auto_sun: false,
            time_scale: 2.0,
            world_time: 99.5,
            health: 73.5,
            energy: 42.25,
            hunger: 61.0,
            thirst: 18.75,
            day_count: 14,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Storm),
            deltas: vec![
                ((1, 2, 3), vec![(0u16, 1u8), (17, 0x20), (32767, 1)]),
                ((-4, 5, -6), vec![(10u16, 9u8)]),
            ],
            respawn_pos: Some(DVec3::new(10.0, 80.0, -20.0)),
            placed_torches: Vec::new(),
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
        };
        let path = unique_temp_save_path("save_roundtrip");
        write_save_file_to(&path, &data).expect("save yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("save okunmali")
            .expect("save bulunmali");
        let _ = fs::remove_file(&path);
        assert_eq!(loaded.seed, data.seed);
        assert_eq!(loaded.feet, data.feet);
        assert_eq!(loaded.yaw, data.yaw);
        assert_eq!(loaded.pitch, data.pitch);
        assert_eq!(loaded.game_mode, GameMode::Creative);
        assert_eq!(loaded.inventory.active_slot, 3);
        assert_eq!(loaded.inventory.slots[0].map(|s| (s.item, s.count)), Some((1, 777)));
        assert_eq!(loaded.inventory.slots[7].map(|s| (s.item, s.count)), Some((2, 42)));
        assert_eq!(
            loaded.inventory.slots[2].map(|s| (s.item, s.count, s.durability)),
            Some((crate::catalog::ITEM_STONE_PICKAXE, 1, 37))
        );
        assert_eq!(loaded.inventory.voxel_remainder[1], 321);
        assert_eq!(loaded.deltas, data.deltas);
        assert_eq!(loaded.sun_angle, data.sun_angle);
        assert!(!loaded.auto_sun);
        assert_eq!(loaded.time_scale, data.time_scale);
        assert_eq!(loaded.world_time, data.world_time);
        assert_eq!(loaded.health, data.health);
        assert_eq!(loaded.energy, data.energy);
        assert_eq!(loaded.hunger, data.hunger);
        assert_eq!(loaded.thirst, data.thirst);
        assert_eq!(loaded.day_count, 14);
        assert_eq!(
            weather_mode_from_u8(loaded.weather_mode),
            crate::weather::WeatherMode::Storm
        );
        let _ = INV_TOTAL_SLOTS;
    }

    #[test]
    fn test_save_v1_backward_compat_defaults_v2_fields() {
        let mut out = Vec::new();
        out.extend_from_slice(SAVE_MAGIC);
        write_u32(&mut out, 1);
        write_u64(&mut out, 4242);
        write_f64(&mut out, 1.0);
        write_f64(&mut out, 20.0);
        write_f64(&mut out, -3.0);
        write_f32(&mut out, 0.5);
        write_f32(&mut out, -0.2);
        out.push(0); // Survival
        write_inv(&mut out, &InventoryState::empty());
        write_f32(&mut out, 0.26);
        out.push(1);
        write_f32(&mut out, 1.0);
        write_f32(&mut out, 12.0);
        write_u32(&mut out, 0); // 0 chunk deltas

        let path = unique_temp_save_path("save_v1_compat");
        fs::write(&path, &out).expect("v1 yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("v1 okunmali")
            .expect("v1 bulunmali");
        let _ = fs::remove_file(&path);
        assert_eq!(loaded.seed, 4242);
        assert_eq!(loaded.health, 100.0);
        assert_eq!(loaded.energy, 100.0);
        assert_eq!(loaded.hunger, 100.0);
        assert_eq!(loaded.thirst, 100.0);
        assert_eq!(loaded.day_count, 1);
        assert_eq!(
            weather_mode_from_u8(loaded.weather_mode),
            crate::weather::WeatherMode::Clear
        );
    }

    #[test]
    fn test_save_rejects_invalid_deltas_and_nan_values() {
        let base = SaveData {
            seed: 77,
            feet: DVec3::new(0.0, 10.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            game_mode: GameMode::Survival,
            inventory: InventoryState::empty(),
            sun_angle: 0.26,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 1.0,
            health: 90.0,
            energy: 80.0,
            hunger: 70.0,
            thirst: 60.0,
            day_count: 2,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Rain),
            deltas: Vec::new(),
            respawn_pos: None,
            placed_torches: Vec::new(),
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
        };

        // 1. Out-of-bounds voxel delta index (>= 32_768)
        let mut bad_idx = SaveData {
            deltas: vec![((0, 0, 0), vec![(32_768u16, 1u8)])],
            ..base
        };
        let path_idx = unique_temp_save_path("save_bad_delta_idx");
        write_save_file_to(&path_idx, &bad_idx).unwrap();
        assert!(load_save_file_from(&path_idx).is_err());
        let _ = fs::remove_file(&path_idx);

        // 2. Invalid material u8::MAX in delta
        bad_idx.deltas = vec![((0, 0, 0), vec![(5u16, u8::MAX)])];
        let path_mat = unique_temp_save_path("save_bad_delta_mat");
        write_save_file_to(&path_mat, &bad_idx).unwrap();
        assert!(load_save_file_from(&path_mat).is_err());
        let _ = fs::remove_file(&path_mat);

        // 3. NaN in vitals
        bad_idx.deltas.clear();
        bad_idx.health = f32::NAN;
        let path_nan = unique_temp_save_path("save_bad_vitals_nan");
        write_save_file_to(&path_nan, &bad_idx).unwrap();
        assert!(load_save_file_from(&path_nan).is_err());
        let _ = fs::remove_file(&path_nan);

        // 4. NaN in player coordinates
        bad_idx.health = 50.0;
        bad_idx.feet.y = f64::INFINITY;
        let path_inf = unique_temp_save_path("save_bad_feet_inf");
        write_save_file_to(&path_inf, &bad_idx).unwrap();
        assert!(load_save_file_from(&path_inf).is_err());
        let _ = fs::remove_file(&path_inf);
    }

    #[test]
    fn test_save_shl2_roundtrip_preserves_undo_edits_and_placed_objects() {
        let data = SaveData {
            seed: 987_654,
            feet: DVec3::new(4.0, 72.0, -8.0),
            yaw: 0.5,
            pitch: -0.1,
            game_mode: GameMode::Survival,
            inventory: InventoryState::empty(),
            sun_angle: 0.4,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 50.0,
            health: 95.0,
            energy: 85.0,
            hunger: 75.0,
            thirst: 65.0,
            day_count: 3,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Clear),
            deltas: Vec::new(),
            respawn_pos: Some(DVec3::new(6.0, 72.7, -8.0)),
            placed_torches: vec![crate::build_mode::PlacedTorch {
                aabb_min: DVec3::new(1.0, 70.0, 2.0),
                aabb_max: DVec3::new(1.5, 70.6, 2.5),
                flame_pos: Vec3::new(1.25, 70.65, 2.25),
                undo_edits: vec![(16, 1120, 32, 0), (16, 1121, 32, 1)],
                is_campfire: true,
            }],
            placed_beds: vec![crate::build_mode::PlacedBed {
                pos: DVec3::new(6.0, 72.0, -8.0),
                aabb_min: DVec3::new(5.5, 72.0, -9.0),
                aabb_max: DVec3::new(6.5, 72.6, -7.0),
                yaw: 2,
                undo_edits: vec![(96, 1152, -128, 0), (97, 1152, -128, 2)],
            }],
            placed_doors: vec![crate::build_mode::PlacedDoor {
                pos: DVec3::new(3.0, 72.0, -5.0),
                aabb_min: DVec3::new(2.5, 72.0, -5.1),
                aabb_max: DVec3::new(3.5, 74.0, -4.9),
                yaw: 1,
                is_open: false,
                undo_edits: vec![(48, 1152, -80, 0), (49, 1153, -80, 0)],
            }],
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
        };
        let path = unique_temp_save_path("save_shl2_roundtrip");
        write_save_file_to(&path, &data).expect("SHL2 save yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL2 save okunmali")
            .expect("SHL2 save bulunmali");
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.respawn_pos, data.respawn_pos);
        assert_eq!(loaded.placed_torches.len(), 1);
        assert!(loaded.placed_torches[0].is_campfire);
        assert_eq!(loaded.placed_torches[0].undo_edits, data.placed_torches[0].undo_edits);
        assert_eq!(loaded.placed_beds.len(), 1);
        assert_eq!(loaded.placed_beds[0].yaw, 2);
        assert_eq!(loaded.placed_beds[0].undo_edits, data.placed_beds[0].undo_edits);
        assert_eq!(loaded.placed_doors.len(), 1);
        assert!(!loaded.placed_doors[0].is_open);
        assert_eq!(loaded.placed_doors[0].undo_edits, data.placed_doors[0].undo_edits);
    }

    #[test]
    fn test_save_rejects_truncated_dur1_and_nan_shl2() {
        let mut data = SaveData {
            seed: 55,
            feet: DVec3::new(0.0, 10.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            game_mode: GameMode::Survival,
            inventory: InventoryState::empty(),
            sun_angle: 0.26,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 1.0,
            health: 100.0,
            energy: 100.0,
            hunger: 100.0,
            thirst: 100.0,
            day_count: 1,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Clear),
            deltas: Vec::new(),
            respawn_pos: None,
            placed_torches: vec![crate::build_mode::PlacedTorch {
                aabb_min: DVec3::new(f64::NAN, 70.0, 0.0),
                aabb_max: DVec3::new(1.0, 71.0, 1.0),
                flame_pos: Vec3::ZERO,
                undo_edits: Vec::new(),
                is_campfire: false,
            }],
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
        };
        let path_nan = unique_temp_save_path("save_shl2_nan");
        write_save_file_to(&path_nan, &data).unwrap();
        assert!(load_save_file_from(&path_nan).is_err());
        let _ = fs::remove_file(&path_nan);

        // Truncated DUR1 must error instead of silently skipping DUR1+SHL2
        data.placed_torches.clear();
        let path_trunc = unique_temp_save_path("save_dur1_trunc");
        write_save_file_to(&path_trunc, &data).unwrap();
        let mut raw = fs::read(&path_trunc).unwrap();
        let dur_pos = raw.windows(4).position(|w| w == b"DUR1").unwrap();
        raw.truncate(dur_pos + 6); // 4-byte tag + only 2 bytes of durability
        fs::write(&path_trunc, &raw).unwrap();
        assert!(load_save_file_from(&path_trunc).is_err());
        let _ = fs::remove_file(&path_trunc);
    }

    #[test]
    fn test_save_shl4_roundtrip_chests_workbenches_crops_and_vest() {
        let mut chest = crate::storage::PlacedChest::new(
            DVec3::new(2.0, 71.0, 4.0),
            DVec3::new(1.5, 71.0, 3.5),
            DVec3::new(2.5, 72.0, 4.5),
            3,
            vec![(32, 1136, 64, 0), (33, 1136, 64, 2)],
        );
        chest.slots[0] = Some(ItemStack {
            item: crate::catalog::ITEM_STONE_PICKAXE,
            count: 1,
            durability: 29,
        });
        chest.slots[12] = Some(ItemStack {
            item: crate::catalog::ITEM_FIBER,
            count: 42,
            durability: 0,
        });

        let wb = crate::storage::PlacedWorkbench::new(
            DVec3::new(5.0, 71.0, -2.0),
            DVec3::new(4.5, 71.0, -2.5),
            DVec3::new(5.5, 72.0, -1.5),
            1,
            vec![(80, 1136, -32, 0)],
        );

        let crops = vec![
            crate::storage::PlantedCrop {
                pos: DVec3::new(7.0, 71.0, 1.0),
                stage: 1,
                timer_s: 12.5,
                kind: crate::storage::CROP_KIND_FIBER,
            },
            crate::storage::PlantedCrop {
                pos: DVec3::new(8.0, 71.0, 1.0),
                stage: crate::storage::CROP_MATURE_STAGE,
                timer_s: 0.0,
                kind: crate::storage::CROP_KIND_PETAL,
            },
        ];

        let data = SaveData {
            seed: 444_555,
            feet: DVec3::new(2.0, 71.0, 2.0),
            yaw: 0.2,
            pitch: -0.1,
            game_mode: GameMode::Survival,
            inventory: InventoryState::empty(),
            sun_angle: 0.5,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 123.0,
            health: 88.0,
            energy: 77.0,
            hunger: 66.0,
            thirst: 55.0,
            day_count: 4,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Clear),
            deltas: Vec::new(),
            respawn_pos: None,
            placed_torches: Vec::new(),
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: vec![chest.clone()],
            placed_workbenches: vec![wb.clone()],
            planted_crops: crops.clone(),
            leather_vest_equipped: true,
        };

        let path = unique_temp_save_path("save_shl4_roundtrip");
        write_save_file_to(&path, &data).expect("SHL4 save yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL4 save okunmali")
            .expect("SHL4 save bulunmali");
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.placed_chests.len(), 1);
        let lc = &loaded.placed_chests[0];
        assert_eq!(lc.pos, chest.pos);
        assert_eq!(lc.aabb_min, chest.aabb_min);
        assert_eq!(lc.aabb_max, chest.aabb_max);
        assert_eq!(lc.yaw, 3);
        assert_eq!(lc.undo_edits, chest.undo_edits);
        assert_eq!(
            lc.slots[0],
            Some(ItemStack {
                item: crate::catalog::ITEM_STONE_PICKAXE,
                count: 1,
                durability: 29,
            })
        );
        assert_eq!(
            lc.slots[12],
            Some(ItemStack {
                item: crate::catalog::ITEM_FIBER,
                count: 42,
                durability: 0,
            })
        );
        assert!(lc.slots[1].is_none());

        assert_eq!(loaded.placed_workbenches.len(), 1);
        assert_eq!(loaded.placed_workbenches[0].pos, wb.pos);
        assert_eq!(loaded.placed_workbenches[0].yaw, wb.yaw);
        assert_eq!(loaded.placed_workbenches[0].undo_edits, wb.undo_edits);

        assert_eq!(loaded.planted_crops, crops);
        assert!(loaded.leather_vest_equipped);
    }

    #[test]
    fn test_save_shl3_backward_compat_defaults_shl4_fields() {
        let mut out = Vec::new();
        out.extend_from_slice(SAVE_MAGIC);
        write_u32(&mut out, SAVE_VERSION);
        write_u64(&mut out, 3333);
        write_f64(&mut out, 2.0);
        write_f64(&mut out, 70.0);
        write_f64(&mut out, -4.0);
        write_f32(&mut out, 0.3);
        write_f32(&mut out, -0.1);
        out.push(0); // Survival
        write_inv(&mut out, &InventoryState::empty());
        write_f32(&mut out, 0.4);
        out.push(1);
        write_f32(&mut out, 1.0);
        write_f32(&mut out, 25.0);
        write_f32(&mut out, 90.0);
        write_f32(&mut out, 85.0);
        write_f32(&mut out, 80.0);
        write_f32(&mut out, 75.0);
        write_u32(&mut out, 2);
        out.push(weather_mode_to_u8(crate::weather::WeatherMode::Clear));
        write_u32(&mut out, 0); // 0 deltas
        out.extend_from_slice(b"DUR1");
        for _ in 0..INV_TOTAL_SLOTS {
            write_u16(&mut out, 0);
        }
        out.extend_from_slice(b"SHL3");
        out.push(0); // no respawn_pos
        write_u32(&mut out, 0); // 0 torches
        write_u32(&mut out, 0); // 0 beds
        write_u32(&mut out, 0); // 0 doors
        write_u32(&mut out, 0); // 0 furnaces

        let path = unique_temp_save_path("save_shl3_compat");
        fs::write(&path, &out).expect("SHL3 yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL3 okunmali")
            .expect("SHL3 bulunmali");
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.seed, 3333);
        assert!(loaded.placed_chests.is_empty());
        assert!(loaded.placed_workbenches.is_empty());
        assert!(loaded.planted_crops.is_empty());
        assert!(!loaded.leather_vest_equipped);
    }

    #[test]
    fn test_save_shl4_rejects_nan_crop_timer_and_truncation() {
        let mut data = SaveData {
            seed: 88,
            feet: DVec3::new(0.0, 10.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            game_mode: GameMode::Survival,
            inventory: InventoryState::empty(),
            sun_angle: 0.26,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 1.0,
            health: 100.0,
            energy: 100.0,
            hunger: 100.0,
            thirst: 100.0,
            day_count: 1,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Clear),
            deltas: Vec::new(),
            respawn_pos: None,
            placed_torches: Vec::new(),
            placed_beds: Vec::new(),
            placed_doors: Vec::new(),
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: vec![crate::storage::PlantedCrop {
                pos: DVec3::new(1.0, 10.0, 1.0),
                stage: 0,
                timer_s: f32::NAN,
                kind: 0,
            }],
            leather_vest_equipped: false,
        };
        let path_nan = unique_temp_save_path("save_shl4_crop_nan");
        write_save_file_to(&path_nan, &data).unwrap();
        assert!(load_save_file_from(&path_nan).is_err());
        let _ = fs::remove_file(&path_nan);

        data.planted_crops.clear();
        let path_trunc = unique_temp_save_path("save_shl4_trunc");
        write_save_file_to(&path_trunc, &data).unwrap();
        let mut raw = fs::read(&path_trunc).unwrap();
        raw.pop(); // drop leather_vest_equipped byte
        fs::write(&path_trunc, &raw).unwrap();
        assert!(load_save_file_from(&path_trunc).is_err());
        let _ = fs::remove_file(&path_trunc);
    }
}
