//! Dünya kayıt/yükleme sistemi: kazınan yüzeyler, inşa edilen bloklar (voxel deltaları),
//! oyuncu konumu ve envanter dahil tüm kalıcı durumu tek ikili dosyada saklar.

use std::fs;
use std::path::{Path, PathBuf};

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
    pub removed_tree_keys: Vec<(i32, i32)>,
    pub waypoints: Vec<(String, DVec3)>,
}

pub fn autosave_enabled() -> bool {
    std::env::var_os("MIRUGENG_NO_SAVE").is_none()
}

pub struct WorldSummary {
    pub id: String,
    pub name: String,
    pub seed: u32,
    pub game_mode: GameMode,
    pub day_count: u32,
    pub modified_unix_s: u64,
    pub path: PathBuf,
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

/// Varsayılan `save_path()` ile aynı ebeveyn dizinde bulunan çoklu dünya klasörü.
/// `MIRUGENG_SAVE_PATH` ayarlıysa onun kardeş `worlds/` dizinini kullanır.
pub fn worlds_dir() -> PathBuf {
    let sp = save_path();
    let parent = sp
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    parent.join("worlds")
}

/// Kullanıcı kaynaklı dünya adını dosya sistemi için güvenli bir slug'a çevirir.
/// Yalnızca ASCII harf/rakam, `-` ve `_` içerir; boş kalırsa `"world"` döner; en fazla 32 karakterdir.
pub fn sanitize_world_id(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(32));
    for ch in name.trim().chars() {
        if out.len() >= 32 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '_' {
            if !out.is_empty() && !out.ends_with(ch) {
                out.push(ch);
            }
        } else if ch.is_ascii_whitespace() && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') || out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "world".to_string()
    } else {
        out
    }
}

/// Verilen `dir` dizini içinde sanitized `id` için güvenli kayıt dosyası yolu döndürür.
#[allow(dead_code)]
pub fn world_save_path_in(dir: &std::path::Path, id: &str) -> PathBuf {
    let safe_id = sanitize_world_id(id);
    dir.join(format!("{safe_id}.save"))
}

/// Verilen `dir` dizini içinde Minecraft tarzı klasör tabanlı kayıt yolu döndürür:
/// `<dir>/<safe_id>/world.save`.
pub fn world_folder_path_in(dir: &std::path::Path, id: &str) -> PathBuf {
    let safe_id = sanitize_world_id(id);
    dir.join(safe_id).join("world.save")
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn parse_json_name_field(content: &str) -> Option<String> {
    let key_idx = content.find("\"name\"")?;
    let after_key = &content[key_idx + 6..];
    let colon_idx = after_key.find(':')?;
    let after_colon = after_key[colon_idx + 1..].trim_start();
    let rest = after_colon.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

fn read_world_metadata_name(save_path: &std::path::Path) -> Option<String> {
    let parent = save_path.parent()?;
    let meta_path = parent.join("level.json");
    let content = fs::read_to_string(meta_path).ok()?;
    let name = parse_json_name_field(&content)?;
    let trimmed = name.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Klasör tabanlı dünya kaydı (`<dir>/<id>/world.save`) yanına `level.json` üst verisini yazar.
/// Eğer `save_path` bir `world.save` dosyası değilse (ör. düz geçici test dosyası), sessizce atlar.
pub fn write_world_metadata_json(
    save_path: &std::path::Path,
    name: &str,
    seed: u32,
    mode: GameMode,
    day_count: u32,
) {
    if save_path.file_name().and_then(|n| n.to_str()) != Some("world.save") {
        return;
    }
    let Some(parent) = save_path.parent() else {
        return;
    };
    if parent.as_os_str().is_empty() || !parent.is_dir() {
        return;
    }
    let mode_str = match mode {
        GameMode::Creative => "Creative",
        _ => "Survival",
    };
    let updated_unix_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let json = format!(
        "{{\n  \"name\": \"{}\",\n  \"seed\": {},\n  \"mode\": \"{}\",\n  \"day_count\": {},\n  \"updated_unix_s\": {}\n}}\n",
        json_escape(name),
        seed,
        mode_str,
        day_count.max(1),
        updated_unix_s
    );
    let meta_path = parent.join("level.json");
    let tmp_path = parent.join("level.json.tmp");
    if fs::write(&tmp_path, json.as_bytes()).is_ok() {
        if fs::rename(&tmp_path, &meta_path).is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

fn is_world_save_extension(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "save" | "sav" | "bin")
}

fn format_world_display_name(stem: &str) -> String {
    let display: String = stem
        .chars()
        .map(|c| if c == '-' || c == '_' { ' ' } else { c })
        .collect();
    let trimmed = display.trim();
    if trimmed.is_empty() {
        "WORLD".to_string()
    } else {
        trimmed.to_ascii_uppercase()
    }
}

fn read_save_header_from(path: &std::path::Path) -> Result<Option<(u64, GameMode, u32)>, String> {
    use std::io::Read;
    if !path.exists() {
        return Ok(None);
    }
    let meta = fs::metadata(path).map_err(|e| format!("kayit bilgisi okunamadi: {e}"))?;
    if !meta.is_file() {
        return Ok(None);
    }
    let max_header = (1024 + INV_TOTAL_SLOTS * 16).max(4096);
    let mut f = fs::File::open(path).map_err(|e| format!("kayit acilamadi: {e}"))?;
    let mut buf = vec![0u8; (meta.len() as usize).min(max_header)];
    let mut read_total = 0usize;
    while read_total < buf.len() {
        let n = f
            .read(&mut buf[read_total..])
            .map_err(|e| format!("kayit okunamadi: {e}"))?;
        if n == 0 {
            break;
        }
        read_total += n;
    }
    buf.truncate(read_total);
    let mut r: &[u8] = &buf;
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
    let _ = read_inv(&mut r)?;
    let sun_angle = read_f32(&mut r)?;
    let _auto_sun = read_u8(&mut r)? != 0;
    let time_scale = read_f32(&mut r)?;
    let world_time = read_f32(&mut r)?;
    if !sun_angle.is_finite() || !time_scale.is_finite() || !world_time.is_finite() {
        return Err("kayit dosyasi gecersiz zaman/gunes degeri (NaN/Inf)".into());
    }
    let day_count = if version >= 2 {
        let health = read_f32(&mut r)?;
        let energy = read_f32(&mut r)?;
        let hunger = read_f32(&mut r)?;
        let thirst = read_f32(&mut r)?;
        if !health.is_finite() || !energy.is_finite() || !hunger.is_finite() || !thirst.is_finite()
        {
            return Err("kayit dosyasi gecersiz hayatta kalma degeri (NaN/Inf)".into());
        }
        let day = read_u32(&mut r)?.max(1);
        let _weather = read_u8(&mut r)?;
        day
    } else {
        1
    };
    Ok(Some((seed, game_mode, day_count)))
}

fn world_summary_from_path(
    path: &std::path::Path,
    override_id: Option<&str>,
    override_name: Option<&str>,
) -> Option<WorldSummary> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_unix_s = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (seed, game_mode, day_count) = read_save_header_from(path).ok().flatten()?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("world");
    let id = override_id
        .map(sanitize_world_id)
        .unwrap_or_else(|| sanitize_world_id(stem));
    let name = override_name
        .map(str::to_string)
        .unwrap_or_else(|| format_world_display_name(stem));
    Some(WorldSummary {
        id,
        name,
        seed: seed as u32,
        game_mode,
        day_count,
        modified_unix_s,
        path: path.to_path_buf(),
    })
}

/// Verilen dizindeki geçerli dünya kayıtlarını (hem klasör tabanlı `<id>/world.save`
/// hem de eski düz `*.save`, `*.sav`, `*.bin`) okur ve en yeniden eskiye sıralar.
/// Bozuk veya okunamayan dosyalar güvenle atlanır.
pub fn list_worlds_in(dir: &std::path::Path) -> Vec<WorldSummary> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let folder_save = path.join("world.save");
            if folder_save.is_file() {
                let dir_id = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("world");
                let meta_name = read_world_metadata_name(&folder_save);
                let display_name = meta_name
                    .as_deref()
                    .unwrap_or_else(|| dir_id);
                let owned_display;
                let final_name = if meta_name.is_some() {
                    display_name
                } else {
                    owned_display = format_world_display_name(dir_id);
                    &owned_display
                };
                if let Some(summary) =
                    world_summary_from_path(&folder_save, Some(dir_id), Some(final_name))
                {
                    out.push(summary);
                }
            }
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !is_world_save_extension(ext) {
            continue;
        }
        if let Some(summary) = world_summary_from_path(&path, None, None) {
            out.push(summary);
        }
    }
    out.sort_by(|a, b| {
        b.modified_unix_s
            .cmp(&a.modified_unix_s)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// `worlds_dir()` içindeki dünyaları ve varsa eski varsayılan `save_path()` kaydını en yeniden eskiye listeler.
pub fn list_worlds() -> Vec<WorldSummary> {
    let mut out = list_worlds_in(&worlds_dir());
    let legacy = save_path();
    if legacy.exists() {
        let legacy_canon = fs::canonicalize(&legacy).ok();
        let already_listed = out.iter().any(|w| {
            if w.path == legacy {
                return true;
            }
            match (&legacy_canon, fs::canonicalize(&w.path).ok()) {
                (Some(a), Some(b)) => a == &b,
                _ => false,
            }
        });
        if !already_listed {
            if let Some(summary) =
                world_summary_from_path(&legacy, Some("world"), Some("VARSAYILAN DUNYA"))
            {
                out.push(summary);
            }
        }
    }
    out.sort_by(|a, b| {
        b.modified_unix_s
            .cmp(&a.modified_unix_s)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Yalnızca düzenli (regular) bir kayıt dosyasını güvenli şekilde siler; dizinleri ve özel dosyaları reddeder.
/// Klasör tabanlı `<id>/world.save` kayıtlarında kardeş `level.json` dosyasını ve boş kalan `<id>` klasörünü de temizler.
pub fn delete_world_file(path: &std::path::Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("kayit dosyasi bulunamadi ({}): {e}", path.display()))?;
    if meta.is_dir() {
        return Err(format!("klasor silinemez: {}", path.display()));
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "yalnizca duzgun kayit dosyalari silinebilir: {}",
            path.display()
        ));
    }
    fs::remove_file(path).map_err(|e| format!("kayit silinemedi ({}): {e}", path.display()))?;
    if path.file_name().and_then(|n| n.to_str()) == Some("world.save") {
        if let Some(world_dir) = path.parent() {
            let level_json = world_dir.join("level.json");
            if let Ok(lm) = fs::symlink_metadata(&level_json) {
                if lm.file_type().is_file() {
                    let _ = fs::remove_file(&level_json);
                }
            }
            // Yalnızca artık boşsa klasörü kaldır (asla özyinelemeli silme yapma).
            let _ = fs::remove_dir(world_dir);
        }
    }
    Ok(())
}

/// `delete_world_file` için takma ad (klasör veya düz kayıt girdisini güvenli biçimde siler).
#[allow(dead_code)]
pub fn delete_world_entry(path: &std::path::Path) -> Result<(), String> {
    delete_world_file(path)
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
    // İsteğe bağlı geriye uyumlu sığınak/yerleştirilmiş nesne kuyruğu (`b"SHL1"`..`b"SHL8"`).
    let mut respawn_pos: Option<DVec3> = None;
    let mut placed_torches: Vec<crate::build_mode::PlacedTorch> = Vec::new();
    let mut placed_beds: Vec<crate::build_mode::PlacedBed> = Vec::new();
    let mut placed_doors: Vec<crate::build_mode::PlacedDoor> = Vec::new();
    let mut placed_furnaces: Vec<crate::furnace::PlacedFurnace> = Vec::new();
    let mut placed_chests: Vec<crate::storage::PlacedChest> = Vec::new();
    let mut placed_workbenches: Vec<crate::storage::PlacedWorkbench> = Vec::new();
    let mut planted_crops: Vec<crate::storage::PlantedCrop> = Vec::new();
    let mut leather_vest_equipped = false;
    let mut removed_tree_keys: Vec<(i32, i32)> = Vec::new();
    let mut waypoints: Vec<(String, DVec3)> = Vec::new();
    if r.len() >= 4
        && (&r[..4] == b"SHL1"
            || &r[..4] == b"SHL2"
            || &r[..4] == b"SHL3"
            || &r[..4] == b"SHL4"
            || &r[..4] == b"SHL5"
            || &r[..4] == b"SHL6"
            || &r[..4] == b"SHL7"
            || &r[..4] == b"SHL8")
    {
        let is_shl2 = matches!(
            &r[..4],
            b"SHL2" | b"SHL3" | b"SHL4" | b"SHL5" | b"SHL6" | b"SHL7" | b"SHL8"
        );
        let is_shl3 = matches!(
            &r[..4],
            b"SHL3" | b"SHL4" | b"SHL5" | b"SHL6" | b"SHL7" | b"SHL8"
        );
        let is_shl4 = matches!(&r[..4], b"SHL4" | b"SHL5" | b"SHL6" | b"SHL7" | b"SHL8");
        let is_shl5 = matches!(&r[..4], b"SHL5" | b"SHL6" | b"SHL7" | b"SHL8");
        let is_shl6 = matches!(&r[..4], b"SHL6" | b"SHL7" | b"SHL8");
        let is_shl7 = matches!(&r[..4], b"SHL7" | b"SHL8");
        let is_shl8 = &r[..4] == b"SHL8";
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
                open_undo_edits: Vec::new(),
                anim_progress: if is_open { 1.0 } else { 0.0 },
                anim_target: if is_open { 1.0 } else { 0.0 },
                animating: false,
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
        if is_shl5 {
            let has_offhand = read_u8(&mut r)? != 0;
            if has_offhand {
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
                    inventory.offhand = Some(ItemStack {
                        item,
                        count: count.min(max_s),
                        durability,
                    });
                }
            }
            let disc_len = read_u32(&mut r)? as usize;
            if disc_len > 256 {
                return Err("kayit dosyasi gecersiz kesfedilmis esya boyutu".into());
            }
            let disc_bytes = read_bytes(&mut r, disc_len)?;
            let mut mask_buf = [0u8; 16];
            let copy_n = disc_bytes.len().min(16);
            mask_buf[..copy_n].copy_from_slice(&disc_bytes[..copy_n]);
            inventory.discovered_items = u128::from_le_bytes(mask_buf);
        }
        if is_shl6 {
            for slot in inventory.armor.iter_mut() {
                let present = read_u8(&mut r)? != 0;
                if present {
                    let item = read_u32(&mut r)? as usize;
                    let count = read_u32(&mut r)?;
                    let dur = read_u16(&mut r)?;
                    if item < CATALOG_ITEMS.len()
                        && count > 0
                        && crate::catalog::armor_info_for_item(item).is_some()
                    {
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
                            count: 1,
                            durability,
                        });
                    }
                }
            }
        }
        if is_shl7 {
            let tree_n = read_u32(&mut r)? as usize;
            if tree_n > 200_000 {
                return Err("kayit dosyasi cok buyuk kesilen agac sayisi".into());
            }
            removed_tree_keys.reserve(tree_n.min(4096));
            for _ in 0..tree_n {
                let kx = read_i32(&mut r)?;
                let kz = read_i32(&mut r)?;
                removed_tree_keys.push((kx, kz));
            }
        }
        if is_shl8 {
            let wp_count = read_u32(&mut r)? as usize;
            if wp_count > 64 {
                return Err("kayit dosyasi cok buyuk waypoint sayisi".into());
            }
            waypoints.reserve(wp_count.min(24));
            for _ in 0..wp_count {
                let name_len = read_u8(&mut r)? as usize;
                if name_len > 32 {
                    return Err("kayit dosyasi cok uzun waypoint adi".into());
                }
                let name_bytes = read_bytes(&mut r, name_len)?;
                let name = String::from_utf8(name_bytes.to_vec())
                    .map_err(|_| "kayit dosyasi gecersiz waypoint adi (UTF-8)".to_string())?;
                let x = read_f64(&mut r)?;
                let y = read_f64(&mut r)?;
                let z = read_f64(&mut r)?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err("kayit dosyasi gecersiz waypoint koordinati (NaN/Inf)".into());
                }
                if waypoints.len() < 24 {
                    waypoints.push((name, DVec3::new(x, y, z)));
                }
            }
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
        removed_tree_keys,
        waypoints,
    }))
}

#[allow(dead_code)]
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
    out.extend_from_slice(b"SHL8");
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
    match data.inventory.offhand {
        Some(st) if st.count > 0 && st.item < CATALOG_ITEMS.len() => {
            out.push(1);
            write_u32(&mut out, st.item as u32);
            write_u32(&mut out, st.count);
            write_u16(&mut out, st.durability);
        }
        _ => out.push(0),
    }
    let disc_bytes = data.inventory.discovered_items.to_le_bytes();
    write_u32(&mut out, disc_bytes.len() as u32);
    out.extend_from_slice(&disc_bytes);
    for slot in &data.inventory.armor {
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
    let tree_n = data.removed_tree_keys.len().min(200_000);
    write_u32(&mut out, tree_n as u32);
    for &(kx, kz) in &data.removed_tree_keys[..tree_n] {
        write_i32(&mut out, kx);
        write_i32(&mut out, kz);
    }
    let wp_n = data.waypoints.len().min(24);
    write_u32(&mut out, wp_n as u32);
    for (name, pos) in &data.waypoints[..wp_n] {
        let mut end = name.len().min(32);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        let bytes = &name.as_bytes()[..end];
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
        write_f64(&mut out, pos.x);
        write_f64(&mut out, pos.y);
        write_f64(&mut out, pos.z);
    }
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
    if path.exists() {
        let bak = backup_path_for(path);
        if let Err(e) = fs::copy(path, &bak) {
            eprintln!(
                "UYARI: yedek kayit olusturulamadi ({} -> {}): {e}",
                path.display(),
                bak.display()
            );
        }
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("kayit tamamlanamadi ({}): {e}", path.display()));
    }
    Ok(())
}

pub fn backup_path_for(path: &Path) -> PathBuf {
    path.with_extension("miru.bak")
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
            removed_tree_keys: self.flora_streamer.export_removed_keys(),
            waypoints: self.chat.waypoints.clone(),
        }
    }

    pub(crate) fn save_game_now(&mut self, announce: bool) -> bool {
        if self.active_world_deleted {
            if announce {
                let msg = "AKTIF DUNYA SILINDI - YENI DUNYA OLUSTURUN";
                self.chat.push_line(msg, ChatLineKind::Error);
                self.chat.show_timer = self.chat.show_timer.max(5.0);
                self.toasts.push(msg, mirugeng_render::hud::HUD_RED);
                self.menu_dirty = true;
            }
            return false;
        }
        let path = self.active_save_path.clone().unwrap_or_else(save_path);
        self.save_game_to_path(&path, announce)
    }

    pub fn save_game_to_path(&mut self, path: &std::path::Path, announce: bool) -> bool {
        let data = self.build_save_data();
        let count = data.deltas.len();
        match write_save_file_to(path, &data) {
            Ok(()) => {
                let display_name = read_world_metadata_name(path).unwrap_or_else(|| {
                    path.parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(format_world_display_name)
                        .unwrap_or_else(|| "WORLD".to_string())
                });
                write_world_metadata_json(
                    path,
                    &display_name,
                    data.seed as u32,
                    data.game_mode,
                    data.day_count,
                );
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
        let path = self.active_save_path.clone().unwrap_or_else(save_path);
        self.load_game_from_path(&path)
    }

    pub fn load_game_from_path(&mut self, path: &std::path::Path) -> bool {
        let save = match load_save_file_from(path) {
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
        if self.render_chunks < 256 {
            streamer.set_render_chunks(self.render_chunks);
        }
        streamer.register_edited_lod0_chunks(&edited_keys);
        collect_loaded_edited_uploads(&mut world, &streamer, &edited_keys, &mut startup_uploads);

        self.seed = seed;
        self.world = world;
        self.streamer = streamer;
        self.active_world_deleted = false;
        self.reset_world_state(seed);
        self.pending_gpu_chunk_uploads = startup_uploads
            .into_iter()
            .map(|(k, o, v, m)| (k, (o, v, m)))
            .collect();
        self.stream_pending = 0;
        self.stream_visible_pending = 0;
        self.stream_unseen_pending = 0;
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
        self.chat.waypoints = save.waypoints.clone();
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
                self.flora_streamer
                    .import_removed_keys(&save.removed_tree_keys);
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
                self.static_flora_colliders
                    .rebuild(self.flora_lists.as_slice());
            } else {
                self.flora_streamer
                    .import_removed_keys(&save.removed_tree_keys);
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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
                open_undo_edits: Vec::new(),
                anim_progress: 0.0,
                anim_target: 0.0,
                animating: false,
            }],
            placed_furnaces: Vec::new(),
            placed_chests: Vec::new(),
            placed_workbenches: Vec::new(),
            planted_crops: Vec::new(),
            leather_vest_equipped: false,
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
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

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mirugeng_worlds_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("temp dir olusturulmali");
        dir
    }

    fn sample_save_data(seed: u64, game_mode: GameMode, day_count: u32) -> SaveData {
        SaveData {
            seed,
            feet: DVec3::new(0.0, 72.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            game_mode,
            inventory: InventoryState::empty(),
            sun_angle: 0.3,
            auto_sun: true,
            time_scale: 1.0,
            world_time: 10.0,
            health: 100.0,
            energy: 100.0,
            hunger: 100.0,
            thirst: 100.0,
            day_count,
            weather_mode: weather_mode_to_u8(crate::weather::WeatherMode::Clear),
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
            removed_tree_keys: Vec::new(),
            waypoints: Vec::new(),
        }
    }

    #[test]
    fn test_sanitize_world_id_blocks_traversal_and_edge_cases() {
        assert_eq!(sanitize_world_id("../../../etc/passwd"), "etcpasswd");
        assert_eq!(sanitize_world_id("foo/bar\\baz"), "foobarbaz");
        assert_eq!(sanitize_world_id("   "), "world");
        assert_eq!(sanitize_world_id(""), "world");
        assert_eq!(sanitize_world_id(".."), "world");
        assert_eq!(sanitize_world_id("世界"), "world");
        assert_eq!(sanitize_world_id("  My  New World! "), "my-new-world");
        assert_eq!(sanitize_world_id("Orman_123-Test"), "orman_123-test");
        let long = sanitize_world_id(&"a".repeat(64));
        assert_eq!(long.len(), 32);
        assert!(long.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        for raw in ["../a", "a\\b", "çğıöşü", "  a  b  ", "__---__"] {
            let s = sanitize_world_id(raw);
            assert!(!s.is_empty());
            assert!(s.len() <= 32);
            assert!(s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            assert!(!s.contains(".."));
            assert!(!s.contains('/'));
            assert!(!s.contains('\\'));
            assert!(!s.contains(' '));
        }
    }

    #[test]
    fn test_list_worlds_in_sorts_by_mtime_skips_corrupt_and_deletes_safely() {
        let dir = unique_temp_dir("list_and_delete");
        let p_alpha = world_save_path_in(&dir, "alpha");
        let p_beta = world_save_path_in(&dir, "beta-camp");
        let p_bad = dir.join("corrupt.save");
        let p_tmp = dir.join("wip.save.tmp");
        let sub_dir = dir.join("nested.save");
        fs::create_dir_all(&sub_dir).unwrap();

        write_save_file_to(&p_alpha, &sample_save_data(111, GameMode::Survival, 2)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        write_save_file_to(&p_beta, &sample_save_data(222, GameMode::Creative, 7)).unwrap();
        fs::write(&p_bad, b"NOT_MIRV_GARBAGE").unwrap();
        fs::write(&p_tmp, b"MIRV_TEMP").unwrap();

        let listed = list_worlds_in(&dir);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "beta-camp");
        assert_eq!(listed[0].seed, 222);
        assert_eq!(listed[0].game_mode, GameMode::Creative);
        assert_eq!(listed[0].day_count, 7);
        assert_eq!(listed[1].id, "alpha");
        assert_eq!(listed[1].seed, 111);
        assert_eq!(listed[1].game_mode, GameMode::Survival);
        assert_eq!(listed[1].day_count, 2);
        assert!(listed[0].modified_unix_s >= listed[1].modified_unix_s);

        // delete_world_file must refuse directories
        assert!(delete_world_file(&sub_dir).is_err());
        assert!(sub_dir.exists());

        // delete one valid world, keep the other intact
        delete_world_file(&p_beta).expect("duzgun kayit silinmeli");
        let after = list_worlds_in(&dir);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, "alpha");
        assert!(p_alpha.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_world_save_path_in_preserves_shl4_payload_and_stays_inside_dir() {
        let dir = unique_temp_dir("shl4_path");
        let path = world_save_path_in(&dir, "../escape/My Base!");
        assert_eq!(path.parent(), Some(dir.as_path()));

        let mut data = sample_save_data(999_888, GameMode::Survival, 5);
        data.placed_chests.push(crate::storage::PlacedChest::new(
            DVec3::new(3.0, 72.0, 4.0),
            DVec3::new(2.5, 72.0, 3.5),
            DVec3::new(3.5, 73.0, 4.5),
            2,
            vec![(1, 2, 3, 4)],
        ));
        data.leather_vest_equipped = true;

        write_save_file_to(&path, &data).expect("SHL4 kayit yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL4 kayit okunmali")
            .expect("SHL4 kayit bulunmali");
        assert_eq!(loaded.seed, 999_888);
        assert_eq!(loaded.day_count, 5);
        assert_eq!(loaded.placed_chests.len(), 1);
        assert!(loaded.leather_vest_equipped);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_shl5_roundtrip_offhand_and_discovered_items() {
        let mut data = sample_save_data(777_123, GameMode::Survival, 9);
        data.inventory.offhand = Some(ItemStack {
            item: crate::catalog::ITEM_STONE_AXE,
            count: 1,
            durability: 42,
        });
        data.inventory.discover_item(0);
        data.inventory.discover_item(1);
        data.inventory.discover_item(10);
        data.inventory.discover_item(63);

        let path = unique_temp_save_path("save_shl5_roundtrip");
        write_save_file_to(&path, &data).expect("SHL5 save yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL5 save okunmali")
            .expect("SHL5 save bulunmali");
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.inventory.offhand, data.inventory.offhand);
        assert_eq!(
            loaded.inventory.discovered_items,
            data.inventory.discovered_items
        );
        assert!(loaded.inventory.is_item_discovered(10));
        assert!(loaded.inventory.is_item_discovered(63));
        assert!(!loaded.inventory.is_item_discovered(5));
    }

    #[test]
    fn test_save_shl4_backward_compat_defaults_shl5_fields() {
        let mut out = Vec::new();
        out.extend_from_slice(SAVE_MAGIC);
        write_u32(&mut out, SAVE_VERSION);
        write_u64(&mut out, 4444);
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
        write_u32(&mut out, 3);
        out.push(weather_mode_to_u8(crate::weather::WeatherMode::Clear));
        write_u32(&mut out, 0); // 0 deltas
        out.extend_from_slice(b"DUR1");
        for _ in 0..INV_TOTAL_SLOTS {
            write_u16(&mut out, 0);
        }
        out.extend_from_slice(b"SHL4");
        out.push(0); // no respawn_pos
        write_u32(&mut out, 0); // torches
        write_u32(&mut out, 0); // beds
        write_u32(&mut out, 0); // doors
        write_u32(&mut out, 0); // furnaces
        write_u32(&mut out, 0); // chests
        write_u32(&mut out, 0); // workbenches
        write_u32(&mut out, 0); // crops
        out.push(1); // leather_vest_equipped

        let path = unique_temp_save_path("save_shl4_compat");
        fs::write(&path, &out).expect("SHL4 yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL4 okunmali")
            .expect("SHL4 bulunmali");
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.seed, 4444);
        assert!(loaded.leather_vest_equipped);
        assert!(loaded.inventory.offhand.is_none());
        assert_eq!(loaded.inventory.discovered_items, 0);
    }

    #[test]
    fn test_world_folder_layout_metadata_list_and_delete() {
        let dir = unique_temp_dir("folder_layout");
        let folder_save = world_folder_path_in(&dir, "My \"Quoted\"\\Camp");
        assert_eq!(folder_save.file_name().and_then(|n| n.to_str()), Some("world.save"));
        assert!(folder_save.starts_with(&dir));

        let legacy_save = world_save_path_in(&dir, "legacy-old");
        write_save_file_to(&legacy_save, &sample_save_data(101, GameMode::Survival, 2)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        write_save_file_to(&folder_save, &sample_save_data(202, GameMode::Creative, 6)).unwrap();
        write_world_metadata_json(
            &folder_save,
            "My \"Quoted\"\\Camp",
            202,
            GameMode::Creative,
            6,
        );
        assert!(folder_save.parent().unwrap().join("level.json").is_file());
        // Legacy flat save should not receive a level.json
        write_world_metadata_json(&legacy_save, "Should Skip", 101, GameMode::Survival, 2);
        assert!(!dir.join("level.json").exists());

        let listed = list_worlds_in(&dir);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "My \"Quoted\"\\Camp");
        assert_eq!(listed[0].seed, 202);
        assert_eq!(listed[0].game_mode, GameMode::Creative);
        assert_eq!(listed[0].day_count, 6);
        assert_eq!(listed[1].id, "legacy-old");

        // Safe delete removes world.save, level.json, and empty folder
        let world_dir = folder_save.parent().unwrap().to_path_buf();
        delete_world_file(&folder_save).expect("klasor kaydi silinmeli");
        assert!(!folder_save.exists());
        assert!(!world_dir.join("level.json").exists());
        assert!(!world_dir.exists());

        let after = list_worlds_in(&dir);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, "legacy-old");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_shl6_roundtrip_armor_and_u128_discovered() {
        let dir = unique_temp_dir("shl6_armor");
        let path = dir.join("world.save");
        let mut data = sample_save_data(777_123, GameMode::Survival, 4);
        data.inventory.armor[0] = Some(ItemStack {
            item: crate::catalog::ITEM_IRON_HELMET,
            count: 1,
            durability: 140,
        });
        data.inventory.armor[1] = Some(ItemStack {
            item: crate::catalog::ITEM_CRYSTAL_CHESTPLATE,
            count: 1,
            durability: 380,
        });
        data.inventory.armor[4] = Some(ItemStack {
            item: crate::catalog::ITEM_CRYSTAL_GLIDER,
            count: 1,
            durability: 310,
        });
        data.inventory.discover_item(crate::catalog::ITEM_CRYSTAL_BOOTS);

        write_save_file_to(&path, &data).expect("SHL6 kayit yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL6 kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(loaded.inventory.armor[0], data.inventory.armor[0]);
        assert_eq!(loaded.inventory.armor[1], data.inventory.armor[1]);
        assert_eq!(loaded.inventory.armor[4], data.inventory.armor[4]);
        assert!(loaded.inventory.armor[2].is_none());
        assert!(loaded.inventory.is_item_discovered(crate::catalog::ITEM_CRYSTAL_BOOTS));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shl7_removed_tree_keys_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "mirugeng_shl7_trees_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("world.save");
        let mut data = sample_save_data(42, GameMode::Survival, 3);
        data.removed_tree_keys = vec![(-12, 34), (0, 0), (55, -8)];

        write_save_file_to(&path, &data).expect("SHL7 kayit yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL7 kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(loaded.removed_tree_keys, data.removed_tree_keys);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shl8_waypoints_round_trip() {
        let dir = unique_temp_dir("shl8_waypoints");
        let path = dir.join("world.save");
        let mut data = sample_save_data(42, GameMode::Survival, 3);
        data.waypoints = (0..30)
            .map(|i| (format!("wp_{i}"), DVec3::new(i as f64, 64.0 + i as f64 * 0.5, -(i as f64))))
            .collect();

        write_save_file_to(&path, &data).expect("SHL8 kayit yazilmali");
        let loaded = load_save_file_from(&path)
            .expect("SHL8 kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(loaded.waypoints.len(), 24, "waypoints must be capped at 24");
        assert_eq!(loaded.waypoints, data.waypoints[..24]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shl6_and_shl7_raw_payloads_load_into_shl8_reader() {
        let dir = unique_temp_dir("shl6_shl7_compat");
        let shl8_path = dir.join("shl8.save");
        let mut data = sample_save_data(42, GameMode::Survival, 3);
        data.removed_tree_keys = vec![(-12, 34), (55, -8)];
        data.waypoints = vec![("base".to_string(), DVec3::new(10.0, 64.0, -5.0))];

        write_save_file_to(&shl8_path, &data).expect("SHL8 kayit yazilmali");
        let raw = fs::read(&shl8_path).expect("SHL8 baytlari okunmali");
        let shl_off = raw
            .windows(4)
            .position(|w| w == b"SHL8")
            .expect("SHL8 etiketi bulunmali");

        let wp_section_len = 4 + data
            .waypoints
            .iter()
            .map(|(name, _)| 1 + name.len() + 24)
            .sum::<usize>();
        let tree_section_len = 4 + data.removed_tree_keys.len() * 8;

        let mut shl7_bytes = raw.clone();
        shl7_bytes[shl_off..shl_off + 4].copy_from_slice(b"SHL7");
        shl7_bytes.truncate(raw.len() - wp_section_len);
        let shl7_path = dir.join("shl7.save");
        fs::write(&shl7_path, &shl7_bytes).expect("SHL7 baytlari yazilmali");
        let loaded_shl7 = load_save_file_from(&shl7_path)
            .expect("SHL7 kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(loaded_shl7.removed_tree_keys, data.removed_tree_keys);
        assert!(loaded_shl7.waypoints.is_empty());

        let mut shl6_bytes = raw;
        shl6_bytes[shl_off..shl_off + 4].copy_from_slice(b"SHL6");
        shl6_bytes.truncate(shl6_bytes.len() - wp_section_len - tree_section_len);
        let shl6_path = dir.join("shl6.save");
        fs::write(&shl6_path, &shl6_bytes).expect("SHL6 baytlari yazilmali");
        let loaded_shl6 = load_save_file_from(&shl6_path)
            .expect("SHL6 kayit okunmali")
            .expect("Some(SaveData)");
        assert!(loaded_shl6.removed_tree_keys.is_empty());
        assert!(loaded_shl6.waypoints.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shl8_rejects_malformed_waypoints() {
        let dir = unique_temp_dir("shl8_malformed_wp");
        let base_path = dir.join("base.save");
        let mut data = sample_save_data(42, GameMode::Survival, 3);
        data.waypoints = vec![("base".to_string(), DVec3::new(10.0, 64.0, -5.0))];

        write_save_file_to(&base_path, &data).expect("SHL8 kayit yazilmali");
        let raw = fs::read(&base_path).expect("SHL8 baytlari okunmali");
        let wp_section_len = 4 + 1 + "base".len() + 24;
        let wp_start = raw.len() - wp_section_len;

        let mut bad_count = raw.clone();
        bad_count[wp_start..wp_start + 4].copy_from_slice(&65u32.to_le_bytes());
        let bad_count_path = dir.join("bad_count.save");
        fs::write(&bad_count_path, &bad_count).unwrap();
        assert!(load_save_file_from(&bad_count_path).is_err());

        let mut bad_name_len = raw.clone();
        bad_name_len[wp_start + 4] = 33;
        let bad_name_len_path = dir.join("bad_name_len.save");
        fs::write(&bad_name_len_path, &bad_name_len).unwrap();
        assert!(load_save_file_from(&bad_name_len_path).is_err());

        let mut bad_coord = raw;
        let x_off = wp_start + 4 + 1 + "base".len();
        bad_coord[x_off..x_off + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        let bad_coord_path = dir.join("bad_coord.save");
        fs::write(&bad_coord_path, &bad_coord).unwrap();
        assert!(load_save_file_from(&bad_coord_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_save_creates_rolling_backup() {
        let dir = unique_temp_dir("rolling_backup");
        let path = dir.join("world.save");
        let bak_path = backup_path_for(&path);
        assert_eq!(bak_path, dir.join("world.miru.bak"));

        let mut data = sample_save_data(99, GameMode::Survival, 1);
        data.day_count = 3;
        write_save_file_to(&path, &data).expect("ilk kayit yazilmali");
        assert!(path.exists());
        assert!(!bak_path.exists(), "ilk kayitta yedek olmamali");

        data.day_count = 7;
        write_save_file_to(&path, &data).expect("ikinci kayit yazilmali");
        assert!(bak_path.exists(), "ikinci kayitta .miru.bak olusmali");

        let current = load_save_file_from(&path)
            .expect("guncel kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(current.day_count, 7);

        let backup = load_save_file_from(&bak_path)
            .expect("yedek kayit okunmali")
            .expect("Some(SaveData)");
        assert_eq!(backup.day_count, 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
