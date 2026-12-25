//! `2` Tuşu İnşa Modu: Tek Blok / Fırça Koyma, X/Y/Z Bağımsız Boyut, 2-Nokta Çek & Doldur,
//! Malzeme Paleti (`Q`), Geri Al (`U`) ve Fiziksel Blok Kaynatma (`F`).

use glam::{DVec3, Vec3};
use mirugeng_voxel::material;

use crate::{MirugengApp, CARVE_BOX_SIZES_M};

pub const BUILD_UNDO_CAP: usize = 24;

pub const BUILD_MATERIALS: [u8; 20] = [
    material::STONE,
    material::WOOD,
    material::RED_SANDSTONE,
    material::BASALT,
    material::DIRT,
    material::GRASS,
    material::SAND,
    material::SNOW,
    material::PACKED_ICE,
    material::CAMPFIRE_EMBER,
    material::CRYSTAL,
    material::PRISM,
    material::COAL_ORE,
    material::IRON_ORE,
    material::COPPER_ORE,
    material::GOLD_ORE,
    material::CRYSTAL_ORE,
    material::DEEPSLATE,
    material::DRIPSTONE,
    material::GLOW_MUSHROOM,
];

/// Ekili ekinlerin büyüme evrelerini kendi 6.25 cm mikro-voksel tür slotlarına (`81..=83`) yazar.
pub(crate) fn append_planted_crop_instances_to(
    crops: &[crate::storage::PlantedCrop],
    flora_lists: &mut [Vec<mirugeng_render::flora::FloraInstance>;
             mirugeng_render::flora::FLORA_SPECIES_COUNT],
) {
    use mirugeng_render::flora::{
        SPECIES_CROP_STAGE0, SPECIES_CROP_STAGE1, SPECIES_CROP_STAGE2,
    };
    flora_lists[SPECIES_CROP_STAGE0].clear();
    flora_lists[SPECIES_CROP_STAGE1].clear();
    flora_lists[SPECIES_CROP_STAGE2].clear();
    for crop in crops {
        let p = crop.pos.as_vec3();
        let tint = if crop.kind == crate::storage::CROP_KIND_PETAL {
            [0.96, 0.36, 0.62]
        } else {
            [0.92, 0.80, 0.32]
        };
        let sp = match crop.stage {
            0 => SPECIES_CROP_STAGE0,
            1 => SPECIES_CROP_STAGE1,
            _ => SPECIES_CROP_STAGE2,
        };
        // Konuma bağlı deterministik yaw (aynı karede sabit, yan yana ekinlerde doğal çeşitlilik)
        let hx = (crop.pos.x.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let hz = (crop.pos.z.to_bits() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let yaw = (((hx ^ hz) >> 40) as f32 / 16_777_216.0) * std::f32::consts::TAU;
        flora_lists[sp].push(mirugeng_render::flora::FloraInstance {
            pos_scale: [p.x, p.y, p.z, 1.0],
            rot_color: [yaw, tint[0], tint[1], tint[2]],
        });
    }
}

/// Dünyaya dikilen tek bütün Minecraft tarzı Meşale (parça parça kırılamaz; tek vuruşta bütün olarak envantere döner).
#[derive(Debug, Clone)]
pub struct PlacedTorch {
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub flame_pos: Vec3,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
    pub is_campfire: bool,
}

/// Dünyaya yerleştirilen tek bütün Yatak (uyuma / gün atlama / doğma noktası belirleme).
#[derive(Debug, Clone)]
pub struct PlacedBed {
    pub pos: DVec3,
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub yaw: u8,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
}

/// Dünyaya yerleştirilen açılıp kapanabilen Kapı (E tuşu ile aç/kapat).
#[derive(Debug, Clone)]
pub struct PlacedDoor {
    pub pos: DVec3,
    pub aabb_min: DVec3,
    pub aabb_max: DVec3,
    pub yaw: u8,
    pub is_open: bool,
    pub undo_edits: Vec<(i32, i32, i32, u8)>,
    pub open_undo_edits: Vec<(i32, i32, i32, u8)>,
    pub anim_progress: f32,
    pub anim_target: f32,
    pub animating: bool,
}

impl PlacedDoor {
    /// Kapı menteşe noktasına göre 90° açılmış haldeki AABB sınırlarını döner.
    /// `append_door_anim_instances_slice` ile birebir aynı menteşe ve dönüş işaretini kullanır.
    pub fn open_aabb(&self) -> (DVec3, DVec3) {
        let ext = self.aabb_max - self.aabb_min;
        if ext.x >= ext.z {
            let t = ext.z;
            let w = ext.x;
            let px = self.aabb_min.x;
            let pz = self.aabb_min.z + t * 0.5;
            (
                DVec3::new(px - t * 0.5, self.aabb_min.y, pz),
                DVec3::new(px + t * 0.5, self.aabb_max.y, pz + w),
            )
        } else {
            let t = ext.x;
            let w = ext.z;
            let px = self.aabb_min.x + t * 0.5;
            let pz = self.aabb_min.z;
            (
                DVec3::new(px, self.aabb_min.y, pz - t * 0.5),
                DVec3::new(px + w, self.aabb_max.y, pz + t * 0.5),
            )
        }
    }

    pub fn active_aabb(&self) -> (DVec3, DVec3) {
        if self.is_open {
            self.open_aabb()
        } else {
            (self.aabb_min, self.aabb_max)
        }
    }
}

/// Hayalet (wireframe) inşa planı.
#[derive(Debug, Clone)]
pub struct GhostBuildPlan {
    pub bmin: DVec3,
    pub bmax: DVec3,
    pub shape: BuildShape,
    pub mat: u8,
    pub ramp_yaw: u8,
    pub ramp_inverted: bool,
    pub error_flash_t: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolMode {
    /// Normal mod: kazma, ağaç kesme ve Gravity Gun (sağ tık).
    DestroyPhysics,
    /// İnşa modu: seçili eşya ile blok / hacim yerleştirme.
    Build,
}

impl ToolMode {
    pub const ALL: [ToolMode; 2] = [ToolMode::DestroyPhysics, ToolMode::Build];

    pub const fn index(self) -> usize {
        match self {
            ToolMode::DestroyPhysics => 0,
            ToolMode::Build => 1,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            ToolMode::DestroyPhysics => "NORMAL",
            ToolMode::Build => "INSA",
        }
    }

    pub const fn desc(self) -> &'static str {
        match self {
            ToolMode::DestroyPhysics => "KAZI + AGAC + FIZIK",
            ToolMode::Build => "BLOK + HACIM INSA",
        }
    }
}

/// GTA tarzı basılı tutulan döner mod çarkı durumu (`F`).
#[derive(Debug, Clone, Copy)]
pub struct ModeWheelState {
    pub open: bool,
    pub in_build_menu: bool,
    pub selected: usize,
    pub accum_x: f32,
    pub accum_y: f32,
}

impl Default for ModeWheelState {
    fn default() -> Self {
        Self {
            open: false,
            in_build_menu: false,
            selected: 0,
            accum_x: 0.0,
            accum_y: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildAxisMode {
    /// Zemine veya boşlukta yatay düzleme otomatik kenetlenir.
    Auto,
    /// Yatay düzlem (`XZ`) — havada köprü, tavan, zemin çekmek için.
    HorizontalXZ,
    /// Dikey duvar düzlemi (`Y`) — havaya doğru düz duvar/sütun çekmek için.
    VerticalWall,
    /// Sadece `X` ekseni boyunca tek sıra kiriş/çit.
    AxisX,
    /// Sadece `Z` ekseni boyunca tek sıra kiriş/çit.
    AxisZ,
}

impl BuildAxisMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::HorizontalXZ,
            Self::HorizontalXZ => Self::VerticalWall,
            Self::VerticalWall => Self::AxisX,
            Self::AxisX => Self::AxisZ,
            Self::AxisZ => Self::Auto,
        }
    }

    pub const fn step(self, delta: i32) -> Self {
        if delta >= 0 {
            self.next()
        } else {
            self.next().next().next().next()
        }
    }

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "OTO",
            Self::HorizontalXZ => "XZ",
            Self::VerticalWall => "DUVAR",
            Self::AxisX => "X",
            Self::AxisZ => "Z",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildShape {
    Box,
    Sphere,
    #[allow(dead_code)]
    HollowBox,
    Ramp,
    Cylinder,
    #[allow(dead_code)]
    HollowCylinder,
    #[allow(dead_code)]
    Cone,
}

impl BuildShape {
    #[allow(dead_code)]
    pub const fn next(self) -> Self {
        match self {
            Self::Box => Self::HollowBox,
            Self::HollowBox => Self::Ramp,
            Self::Ramp => Self::Sphere,
            Self::Sphere => Self::Cylinder,
            Self::Cylinder | Self::HollowCylinder | Self::Cone => Self::Box,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Box => "KUP",
            Self::Sphere => "KURE",
            Self::HollowBox => "ODA",
            Self::Ramp => "RAMPA",
            Self::Cylinder => "SILINDIR",
            Self::HollowCylinder => "BOS SILINDIR",
            Self::Cone => "KONI",
        }
    }

    pub const fn shader_id(self) -> u32 {
        match self {
            Self::Box => 0,
            Self::Sphere => 1,
            Self::HollowBox => 2,
            Self::Ramp => 3,
            Self::Cylinder => 4,
            Self::HollowCylinder => 5,
            Self::Cone => 6,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildBlueprint {
    pub size_vox: [u16; 3],
    pub voxels: Vec<([u16; 3], u8)>,
    pub yaw_steps: u8,
}

impl BuildBlueprint {
    pub fn rotated_size_vox(&self) -> [u16; 3] {
        if self.yaw_steps % 2 == 1 {
            [self.size_vox[2], self.size_vox[1], self.size_vox[0]]
        } else {
            self.size_vox
        }
    }

    pub fn rotated_size_m(&self) -> DVec3 {
        let s = self.rotated_size_vox();
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        DVec3::new(s[0] as f64 * vox, s[1] as f64 * vox, s[2] as f64 * vox)
    }

    pub fn rotate_yaw(&mut self) {
        self.yaw_steps = (self.yaw_steps + 1) % 4;
    }

    pub fn yaw_deg(&self) -> u16 {
        ((self.yaw_steps % 4) as u16) * 90
    }
}

#[derive(Debug, Clone)]
pub enum DiscreteUndoEntity {
    Bed { pos: DVec3 },
    Door { pos: DVec3 },
    Torch { flame_pos: Vec3 },
    Furnace { pos: DVec3 },
    Chest { pos: DVec3 },
    Workbench { pos: DVec3 },
}

#[derive(Debug, Clone)]
pub struct BuildUndoEntry {
    pub edits: Vec<(i32, i32, i32, u8)>,
    pub item_idx: Option<usize>,
    pub voxels: u64,
    pub mat: u8,
    pub discrete_entity: Option<DiscreteUndoEntity>,
    pub multi_item_costs: Vec<(usize, u64)>,
}

/// Dikey yerleştirme referans noktası (`ArrowUp` / `ArrowDown` ile değişir).
/// Yalnızca `Y > 6.25 cm` bloklarda yan yüzeye bakarken aktif olur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildPivot {
    Bottom,
    Center,
    Top,
}

impl BuildPivot {
    pub const fn label(self) -> &'static str {
        match self {
            BuildPivot::Bottom => "ALT",
            BuildPivot::Center => "ORTA",
            BuildPivot::Top => "UST",
        }
    }

    pub const fn step_up(self) -> Self {
        match self {
            BuildPivot::Bottom => BuildPivot::Center,
            BuildPivot::Center | BuildPivot::Top => BuildPivot::Top,
        }
    }

    pub const fn step_down(self) -> Self {
        match self {
            BuildPivot::Top => BuildPivot::Center,
            BuildPivot::Center | BuildPivot::Bottom => BuildPivot::Bottom,
        }
    }
}

pub struct BuildState {
    /// X, Y, Z eksenleri için bağımsız boyut indeksleri (`CARVE_BOX_SIZES_M`).
    pub size_idx: [usize; 3],
    /// `ArrowUp` / `ArrowDown`: Dikey hizalama pivotu (`ALT / ORTA / UST`).
    pub pivot: BuildPivot,
    /// `B` tuşu: İnşa şekli (`Box`, `Sphere`, `HollowBox`, `Ramp`).
    pub shape: BuildShape,
    /// `Q` / `Shift+Q` tuşu: Rampa yönü (`0=+X, 1=-X, 2=+Z, 3=-Z`) ve ters çatı rampası.
    pub ramp_yaw: u8,
    pub ramp_inverted: bool,
    /// `X` tuşu basılıyken fare tekerleği kullanıldı mı (bırakınca eksen kilidi değişmesin).
    pub x_wheel_used: bool,
    /// `X` tuşu: Planet dalındaki 5 eksen kilidi (`OTO / XZ / DUVAR / X / Z`).
    pub axis_mode: BuildAxisMode,
    /// Aktif malzeme indeksi (`BUILD_MATERIALS`), seçili envanter eşyasından türetilir.
    pub mat_idx: usize,
    /// İnşa için kullanılan aktif envanter eşyası (`CATALOG_ITEMS` indeksi); stok limiti budur.
    pub active_item: Option<usize>,
    /// Sağ-tık 2-nokta Çek & Doldur başlangıç köşesi + tekerlekle ek yükseklik katmanı.
    pub drag_start: Option<DVec3>,
    pub drag_start_normal: Option<Vec3>,
    pub drag_extra_y: i32,
    pub drag_nudge: DVec3,
    /// `Q` ile yatay 4 yön kilidi (`0=+X`, `1=+Z`, `2=-X`, `3=-Z`).
    pub drag_dir_lock: Option<u8>,
    /// Sol-tık basılı tutulduğunda akışkan fırça modu + yanlışlıkla çift koymayı önleyen gecikme.
    pub paint_held: bool,
    pub paint_cooldown: f32,
    pub last_paint_pos: Option<DVec3>,
    /// Son konulan bloğun AABB sınırları (ekstra dünya voksel sorgusu olmadan O(1) mıknatıs hizalama).
    pub last_placed_box: Option<(DVec3, DVec3)>,
    /// `E` tuşu ile dünyada sabitlenen 3B hologram önizlemesi (etrafında dolaş -> Sol Tık Onayla / Sağ Tık İptal).
    pub locked_preview: Option<(DVec3, DVec3)>,
    /// Bellek içi kopyalanan şablon (`Ctrl+C` / `Ctrl+V`).
    pub blueprint: Option<BuildBlueprint>,
    pub blueprint_active: bool,
    pub eraser_mode: bool,
    pub ghost_mode: bool,
    pub ghost_plans: Vec<GhostBuildPlan>,
    /// `Ctrl+Z` (Geri Al) için son 24 inşa hamlesinin eski voksel ve harcama kayıtları.
    pub undo_stack: Vec<BuildUndoEntry>,
    /// Geri alınan hamleler; yeni bir inşa veya geri al başka bir hamle yapılınca temizlenir.
    pub redo_stack: Vec<BuildUndoEntry>,
}

impl Default for BuildState {
    fn default() -> Self {
        Self {
            size_idx: [4, 4, 4], // Varsayılan: 1.00 × 1.00 × 1.00 m
            pivot: BuildPivot::Bottom,
            shape: BuildShape::Box,
            ramp_yaw: 0,
            ramp_inverted: false,
            x_wheel_used: false,
            axis_mode: BuildAxisMode::Auto,
            mat_idx: 0, // TAS
            active_item: None,
            drag_start: None,
            drag_start_normal: None,
            drag_extra_y: 0,
            drag_nudge: DVec3::ZERO,
            drag_dir_lock: None,
            paint_held: false,
            paint_cooldown: 0.0,
            last_paint_pos: None,
            last_placed_box: None,
            locked_preview: None,
            blueprint: None,
            blueprint_active: false,
            eraser_mode: false,
            ghost_mode: false,
            ghost_plans: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl BuildState {
    pub fn ramp_dir_label(&self) -> &'static str {
        match self.ramp_yaw % 4 {
            0 => "+X",
            1 => "-X",
            2 => "+Z",
            _ => "-Z",
        }
    }

    pub fn material(&self) -> u8 {
        BUILD_MATERIALS[self.mat_idx % BUILD_MATERIALS.len()]
    }

    pub fn size_m(&self) -> Vec3 {
        let max_i = CARVE_BOX_SIZES_M.len() - 1;
        Vec3::new(
            CARVE_BOX_SIZES_M[self.size_idx[0].min(max_i)],
            CARVE_BOX_SIZES_M[self.size_idx[1].min(max_i)],
            CARVE_BOX_SIZES_M[self.size_idx[2].min(max_i)],
        )
    }

    /// Fare tekerleğiyle boyutu değiştirir: `X`/`Y`/`Z` basılıysa sadece o eksenleri, değilse tüm eksenleri değiştirir.
    pub fn adjust_size(&mut self, delta: i32, hold_x: bool, hold_y: bool, hold_z: bool) {
        let max_i = (CARVE_BOX_SIZES_M.len() - 1) as i32;
        let all = !hold_x && !hold_y && !hold_z;
        if all || hold_x {
            self.size_idx[0] = (self.size_idx[0] as i32 + delta).clamp(0, max_i) as usize;
        }
        if all || hold_y {
            self.size_idx[1] = (self.size_idx[1] as i32 + delta).clamp(0, max_i) as usize;
        }
        if all || hold_z {
            self.size_idx[2] = (self.size_idx[2] as i32 + delta).clamp(0, max_i) as usize;
        }
    }

    #[allow(dead_code)]
    pub fn cycle_material(&mut self, delta: i32) {
        let len = BUILD_MATERIALS.len() as i32;
        self.mat_idx = (self.mat_idx as i32 + delta).rem_euclid(len) as usize;
    }

    pub fn set_material(&mut self, mat: u8) {
        if let Some(pos) = BUILD_MATERIALS.iter().position(|&m| m == mat) {
            self.mat_idx = pos;
        }
    }

    /// Baktığımız yüzey noktasına tam yapışık ve HER ZAMAN zemin üstünde kalan yerleştirme kutusunu hesaplar.
    pub fn single_box_at(&self, hit_pos: DVec3, hit_normal: Vec3) -> (DVec3, DVec3) {
        let sz = self.size_m().as_dvec3();
        let half = sz * 0.5;
        let n = hit_normal.as_dvec3();
        // Normalin yönüne göre kutuyu temas eden yüzeyin dışına hizala; yan basamağa çarpılsa bile
        // bloğun alt tabanı `hit_pos.y` altına (yerin içine) asla gömülmez!
        let offset = DVec3::new(n.x * half.x, n.y * half.y, n.z * half.z);
        let mut center = hit_pos + offset;
        let is_side_face = n.y.abs() < 0.5;
        if sz.y > mirugeng_voxel::MICRO_VOXEL_M as f64 * 1.1 && is_side_face {
            match self.pivot {
                BuildPivot::Bottom => center.y = hit_pos.y + half.y,
                BuildPivot::Center => center.y = hit_pos.y,
                BuildPivot::Top => center.y = hit_pos.y - half.y,
            }
        } else if n.y >= 0.5 {
            center.y = center.y.max(hit_pos.y + half.y);
        } else if n.y <= -0.5 {
            center.y = center.y.min(hit_pos.y - half.y);
        }
        (center - half, center + half)
    }

    pub fn drag_dir_vec(dir_idx: u8) -> DVec3 {
        if dir_idx % 2 == 0 {
            DVec3::X
        } else {
            DVec3::Z
        }
    }

    pub fn drag_dir_label(dir_idx: u8) -> &'static str {
        if dir_idx % 2 == 0 {
            "X (<->)"
        } else {
            "Z (<->)"
        }
    }

    /// Planet dalındaki pürüzsüz düzlem izdüşümü: `OTO / XZ / DUVAR / X / Z` eksen kilidine göre
    /// boşluğa bakarken bile 2. köşeyi düzleme oturtur (+ `drag_extra_y` katman yüksekliği).
    pub fn project_drag_end(
        &self,
        start: DVec3,
        start_normal: Option<Vec3>,
        eye: DVec3,
        fwd: Vec3,
        fallback_hit: Option<DVec3>,
    ) -> DVec3 {
        let fd = fwd.normalize_or_zero().as_dvec3();
        let step_y = self.size_m().y as f64;
        let max_reach = 28.0f64;

        let intersect_horiz = || -> DVec3 {
            let plane_y = start.y;
            if fd.y.abs() > 1e-3 {
                let t = (plane_y - eye.y) / fd.y;
                if t > 0.4 && t < max_reach {
                    let p = eye + fd * t;
                    return DVec3::new(p.x, start.y, p.z);
                }
            }
            let p = eye + fd * 7.0;
            DVec3::new(p.x, start.y, p.z)
        };

        let intersect_vert = || -> DVec3 {
            if fd.x.abs() >= fd.z.abs() {
                if fd.x.abs() > 1e-3 {
                    let t = (start.x - eye.x) / fd.x;
                    if t > 0.4 && t < max_reach {
                        let p = eye + fd * t;
                        return DVec3::new(start.x, p.y, p.z);
                    }
                }
            } else if fd.z.abs() > 1e-3 {
                let t = (start.z - eye.z) / fd.z;
                if t > 0.4 && t < max_reach {
                    let p = eye + fd * t;
                    return DVec3::new(p.x, p.y, start.z);
                }
            }
            let p = eye + fd * 7.0;
            DVec3::new(start.x, p.y, start.z)
        };

        let sz = self.size_m().as_dvec3();
        if let Some(dir_idx) = self.drag_dir_lock {
            let dir = Self::drag_dir_vec(dir_idx);
            let axis = if dir_idx % 2 == 0 { 0usize } else { 2usize };
            let other = if axis == 0 { 2usize } else { 0usize };
            let w0 = start - eye;
            let b = dir.dot(fd);
            let d = dir.dot(w0);
            let e = fd.dot(w0);
            let denom = 1.0 - b * b;
            let s = if denom > 1e-4 { (b * e - d) / denom } else { 0.0 };
            let step = sz[axis].max(0.0625);
            let s_snapped = (s.clamp(-16.0, 16.0) / step).round() * step;
            let mut end = start + dir * s_snapped + self.drag_nudge;
            end[other] = start[other];
            end.y = start.y + (self.drag_extra_y as f64) * step_y;
            return end;
        }
        let snap_axis = |p: &mut DVec3, axis: usize| {
            let step = sz[axis].max(0.0625);
            p[axis] = start[axis] + ((p[axis] - start[axis]) / step).round() * step;
        };
        let mut end = match self.axis_mode {
            BuildAxisMode::Auto => {
                // İlk sağ tıktaki yüzey normaline göre düzlem kilidi: hedef, başlangıç yüzeyinin
                // X/Y/Z düzleminde aranır; sığ açıda (fd[an] ≈ 0) kaçışı önlemek için yumuşak mesafe kullanılır.
                let mut locked = None;
                if let Some(n) = start_normal {
                    let an = if n.y.abs() >= n.x.abs() && n.y.abs() >= n.z.abs() {
                        1usize
                    } else if n.x.abs() >= n.z.abs() {
                        0usize
                    } else {
                        2usize
                    };
                    let mut p = if fd[an].abs() > 0.08 {
                        let t = (start[an] - eye[an]) / fd[an];
                        if t > 0.35 && t < max_reach {
                            eye + fd * t
                        } else {
                            let d = (start - eye).length().clamp(3.0, 14.0);
                            eye + fd * d
                        }
                    } else {
                        let d = (start - eye).length().clamp(3.0, 14.0);
                        eye + fd * d
                    };
                    p[an] = start[an];
                    p += self.drag_nudge;
                    p[an] = start[an];
                    for ax in 0..3 {
                        if ax != an {
                            p[ax] = start[ax] + (p[ax] - start[ax]).clamp(-16.0, 16.0);
                            snap_axis(&mut p, ax);
                        }
                    }
                    locked = Some(p);
                }
                locked.unwrap_or_else(|| fallback_hit.unwrap_or_else(intersect_horiz))
            }
            BuildAxisMode::HorizontalXZ => {
                let mut p = intersect_horiz();
                snap_axis(&mut p, 0);
                snap_axis(&mut p, 2);
                p
            }
            BuildAxisMode::VerticalWall => {
                let mut p = intersect_vert();
                snap_axis(&mut p, 1);
                if fd.x.abs() >= fd.z.abs() {
                    snap_axis(&mut p, 2);
                } else {
                    snap_axis(&mut p, 0);
                }
                p
            }
            BuildAxisMode::AxisX => {
                let mut h = intersect_horiz();
                snap_axis(&mut h, 0);
                DVec3::new(h.x, start.y, start.z)
            }
            BuildAxisMode::AxisZ => {
                let mut h = intersect_horiz();
                snap_axis(&mut h, 2);
                DVec3::new(start.x, start.y, h.z)
            }
        };
        end.y += self.drag_extra_y as f64 * step_y;
        end
    }

    pub fn active_item_idx(&self) -> Option<usize> {
        self.active_item
            .or_else(|| crate::inventory::item_for_material(self.material()))
    }

    /// Önizlemedeki şekil için yaklaşık yerleştirilecek voksel sayısı (stok limiti hesabı).
    pub fn estimate_preview_voxels(
        &self,
        bmin: DVec3,
        bmax: DVec3,
        use_sphere_preview: bool,
        _dragging: bool,
    ) -> usize {
        let vox = mirugeng_voxel::MICRO_VOXEL_M;
        if use_sphere_preview || self.shape == BuildShape::Sphere {
            let ext = (bmax - bmin).abs();
            let r = (ext.x.max(ext.y).max(ext.z) * 0.5).max(vox as f64);
            let rv = r / vox as f64;
            return ((4.0 / 3.0) * std::f64::consts::PI * rv * rv * rv).ceil() as usize;
        }
        match self.shape {
            BuildShape::Box | BuildShape::Sphere => {
                mirugeng_voxel::EditableMicroWorld::estimate_box_voxels(bmin, bmax)
            }
            BuildShape::HollowBox => {
                mirugeng_voxel::EditableMicroWorld::estimate_hollow_box_voxels(bmin, bmax)
            }
            BuildShape::Ramp => {
                mirugeng_voxel::EditableMicroWorld::estimate_ramp_voxels(bmin, bmax)
            }
            BuildShape::Cylinder => {
                let box_v = mirugeng_voxel::EditableMicroWorld::estimate_box_voxels(bmin, bmax);
                ((box_v as f64) * std::f64::consts::FRAC_PI_4).round().max(1.0) as usize
            }
            BuildShape::HollowCylinder => {
                let ext = (bmax - bmin).abs();
                let rx = ext.x * 0.5;
                let rz = ext.z * 0.5;
                let box_v = mirugeng_voxel::EditableMicroWorld::estimate_box_voxels(bmin, bmax);
                let outer = (box_v as f64) * std::f64::consts::FRAC_PI_4;
                let wall = 0.25_f64.min(rx.min(rz) * 0.5);
                let irx = (rx - wall).max(0.0);
                let irz = (rz - wall).max(0.0);
                let inner_ratio = if irx > vox as f64 * 0.5 && irz > vox as f64 * 0.5 && rx > 0.0 && rz > 0.0 {
                    (irx / rx) * (irz / rz)
                } else {
                    0.0
                };
                (outer * (1.0 - inner_ratio)).round().max(1.0) as usize
            }
            BuildShape::Cone => {
                let box_v = mirugeng_voxel::EditableMicroWorld::estimate_box_voxels(bmin, bmax);
                ((box_v as f64) * std::f64::consts::FRAC_PI_4 / 3.0)
                    .round()
                    .max(1.0) as usize
            }
        }
    }

    pub fn push_undo(
        &mut self,
        edits: Vec<(i32, i32, i32, u8)>,
        item_idx: Option<usize>,
        voxels: u64,
        mat: u8,
    ) {
        if edits.is_empty() {
            return;
        }
        if self.undo_stack.len() >= BUILD_UNDO_CAP {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.undo_stack.push(BuildUndoEntry {
            edits,
            item_idx,
            voxels,
            mat,
            discrete_entity: None,
            multi_item_costs: Vec::new(),
        });
    }

    pub fn push_discrete_undo(
        &mut self,
        edits: Vec<(i32, i32, i32, u8)>,
        item_idx: Option<usize>,
        entity: DiscreteUndoEntity,
        mat: u8,
    ) {
        if edits.is_empty() {
            return;
        }
        if self.undo_stack.len() >= BUILD_UNDO_CAP {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.undo_stack.push(BuildUndoEntry {
            edits,
            item_idx,
            voxels: 0,
            mat,
            discrete_entity: Some(entity),
            multi_item_costs: Vec::new(),
        });
    }

    pub fn push_multi_undo(
        &mut self,
        edits: Vec<(i32, i32, i32, u8)>,
        multi_item_costs: Vec<(usize, u64)>,
        voxels: u64,
        mat: u8,
    ) {
        if edits.is_empty() {
            return;
        }
        if self.undo_stack.len() >= BUILD_UNDO_CAP {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.undo_stack.push(BuildUndoEntry {
            edits,
            item_idx: None,
            voxels,
            mat,
            discrete_entity: None,
            multi_item_costs,
        });
    }

    pub fn hud_label(
        &self,
        active_extents: Option<Vec3>,
        snapped: bool,
        over_limit: bool,
        cost_units: u32,
        stock_units: u32,
        insufficient: bool,
    ) -> String {
        let mat_lbl = material::tr_label(self.material());
        let tag = if over_limit {
            " [LIMIT!]"
        } else if insufficient {
            " [YETMEZ!]"
        } else if snapped {
            " [MIK]"
        } else {
            ""
        };
        let shp = self.shape.label();
        let stock = format!("STOK {stock_units}/{cost_units}");
        if let Some(ext) = active_extents {
            if self.drag_start.is_some() {
                return format!(
                    "CEK {shp} {mat_lbl} {:.1}X{:.1}X{:.1}M {stock}{tag}",
                    ext.x, ext.y, ext.z
                );
            }
        }
        let sz = self.size_m();
        if self.shape == BuildShape::Sphere {
            format!("{shp} {mat_lbl} {:.2}M {stock}{tag}", sz.x)
        } else if (sz.x - sz.y).abs() < 0.005 && (sz.y - sz.z).abs() < 0.005 {
            format!("{shp} {mat_lbl} {:.2}M {stock}{tag}", sz.x)
        } else {
            format!(
                "{shp} {mat_lbl} {:.1}X{:.1}X{:.1}M {stock}{tag}",
                sz.x, sz.y, sz.z
            )
        }
    }
}


impl MirugengApp {
    /// `I` tuşu: Normal ↔ İnşa modu arasında doğrudan geçiş.
    pub(crate) fn toggle_build_mode(&mut self) {
        let next = match self.tool_mode {
            ToolMode::DestroyPhysics => ToolMode::Build,
            ToolMode::Build => ToolMode::DestroyPhysics,
        };
        self.set_tool_mode(next);
    }

    /// Aktif modu değiştirir; el aletlerini/yarım kalan fırça ve drag seçimini temizler.
    pub(crate) fn set_tool_mode(&mut self, mode: ToolMode) {
        if self.tool_mode == mode {
            return;
        }
        self.tool_mode = mode;
        self.stop_hold_mining();
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        self.build.locked_preview = None;
        if mode != ToolMode::Build {
            self.build.blueprint_active = false;
        }
        if mode != ToolMode::DestroyPhysics {
            self.area_demolish.cancel();
            self.area_demolish.active = false;
        }
        self.build.paint_cooldown = 0.0;
        if mode == ToolMode::Build {
            // Seçili eşyayı inşa malzemesine çevir; aktif slot boş/uygunsuzsa
            // hotbar'daki ilk yerleştirilebilir eşyayı otomatik seç.
            self.apply_active_hotbar_item();
            if self.build.active_item.is_none() {
                let first_placeable = (0..crate::inventory::INV_HOTBAR_SLOTS).find(|&s| {
                    self.inventory.slots[s].is_some_and(|st| {
                        !matches!(
                            crate::catalog::CATALOG_ITEMS
                                [st.item.min(crate::catalog::CATALOG_ITEMS.len() - 1)]
                            .kind,
                            crate::catalog::CatalogKind::DestroyPhysics
                        )
                    })
                });
                if let Some(slot) = first_placeable {
                    self.select_hotbar_slot(slot);
                }
            }
        }
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
        println!("[Mirugeng] Mod: {} (I / F-carki)", mode.label());
    }

    /// `F` basılı tutulunca GTA tarzı mod çarkını açar.
    pub(crate) fn open_mode_wheel(&mut self) {
        if self.mode_wheel.open {
            return;
        }
        self.mode_wheel.open = true;
        self.mode_wheel.in_build_menu = self.tool_mode == ToolMode::Build;
        self.mode_wheel.selected = if self.mode_wheel.in_build_menu {
            if self.build.eraser_mode {
                3
            } else if self.build.ghost_mode {
                2
            } else {
                1
            }
        } else {
            self.tool_mode.index()
        };
        self.mode_wheel.accum_x = 0.0;
        self.mode_wheel.accum_y = 0.0;
        self.stop_hold_mining();
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        self.audio.play(crate::audio::SoundId::UiOpen);
        self.menu_dirty = true;
    }

    /// Çark açıkken fare hareketiyle en yakın mod dilimini seçer.
    pub(crate) fn update_mode_wheel_selection(&mut self) {
        let n = if self.mode_wheel.in_build_menu {
            4usize
        } else {
            ToolMode::ALL.len()
        };
        if n == 0 {
            return;
        }
        let mag2 = self.mode_wheel.accum_x * self.mode_wheel.accum_x
            + self.mode_wheel.accum_y * self.mode_wheel.accum_y;
        if mag2 < 64.0 {
            return;
        }
        let dir_len = mag2.sqrt();
        let dx = self.mode_wheel.accum_x / dir_len;
        let dy = self.mode_wheel.accum_y / dir_len;
        let mut best = self.mode_wheel.selected;
        let mut best_dot = f32::NEG_INFINITY;
        for i in 0..n {
            let ang = std::f32::consts::PI
                + (i as f32) * std::f32::consts::TAU / (n as f32);
            // Ekran koordinatı: +x sağ, +y aşağı.
            let dot = dx * ang.cos() + dy * ang.sin();
            if dot > best_dot {
                best_dot = dot;
                best = i;
            }
        }
        if best != self.mode_wheel.selected {
            self.mode_wheel.selected = best;
            self.menu_dirty = true;
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }

    /// `F` bırakılınca seçili modu uygular (`apply=false` ise iptal eder).
    pub(crate) fn close_mode_wheel(&mut self, apply: bool) {
        if !self.mode_wheel.open {
            return;
        }
        let in_build = self.mode_wheel.in_build_menu;
        let max_idx = if in_build { 3 } else { ToolMode::ALL.len() - 1 };
        let selected = self.mode_wheel.selected.min(max_idx);
        self.mode_wheel.open = false;
        self.menu_dirty = true;
        if apply {
            if in_build {
                match selected {
                    0 => {
                        self.build.eraser_mode = false;
                        self.build.ghost_mode = false;
                        self.set_tool_mode(ToolMode::DestroyPhysics);
                    }
                    1 => {
                        self.build.eraser_mode = false;
                        self.build.ghost_mode = false;
                        self.toasts.push("INSA: BLOK MODU", mirugeng_render::hud::HUD_GREEN);
                        self.audio.play(crate::audio::SoundId::UiClick);
                    }
                    2 => {
                        self.build.eraser_mode = false;
                        self.build.ghost_mode = true;
                        self.toasts.push(
                            "INSA: HAYALET PLAN (E: DOLDUR)",
                            mirugeng_render::hud::HUD_CYAN,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                    }
                    _ => {
                        self.build.ghost_mode = false;
                        self.build.eraser_mode = true;
                        self.toasts.push(
                            "INSA: SILGI MODU (SOL TIK: SIL)",
                            mirugeng_render::hud::HUD_RED,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                    }
                }
            } else {
                let mode = ToolMode::ALL[selected];
                if mode == ToolMode::Build {
                    self.build.eraser_mode = false;
                    self.build.ghost_mode = false;
                }
                self.set_tool_mode(mode);
            }
        } else {
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }

    /// Mevcut duvar/zemin kenarlarını ve iç L-köşelerini tarayarak yeni bloğu köşe/kenarlara
    /// mıknatıs gibi sıfıra sıfır (flush) hizalar ve `0.0625 m` voksel ızgarasına oturtur.
    pub(crate) fn snap_single_box(&self, hit_pos: DVec3, hit_normal: Vec3) -> (DVec3, DVec3, bool) {
        let (mut bmin, mut bmax) = self.build.single_box_at(hit_pos, hit_normal);
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let n = hit_normal.as_dvec3();

        // Çarpılan yüzeyin normal eksenini ve iki teğet eksenini belirle
        let (ax_n, t1, t2) = if n.y.abs() >= n.x.abs() && n.y.abs() >= n.z.abs() {
            (1usize, 0usize, 2usize)
        } else if n.x.abs() >= n.z.abs() {
            (0usize, 1usize, 2usize)
        } else {
            (2usize, 0usize, 1usize)
        };

        // Normal ekseninde temas yüzeyini tam voksel sınırına hizala (0 boşluk / 0 gömülme)
        {
            let len = bmax[ax_n] - bmin[ax_n];
            if n[ax_n] >= 0.0 {
                let face = (bmin[ax_n] / vox).round() * vox;
                bmin[ax_n] = face;
                bmax[ax_n] = face + len;
            } else {
                let face = (bmax[ax_n] / vox).round() * vox;
                bmax[ax_n] = face;
                bmin[ax_n] = face - len;
            }
        }

        // Çarpılan duvarın içi (dış kenar araması) ve yeni bloğun boş tarafı (iç köşe araması)
        let inner_base = hit_pos - n * (vox * 0.65);
        let outer_base = hit_pos + n * (vox * 0.65);
        let inner_base_solid = self.world.is_solid_at_f64(inner_base);
        let outer_base_solid = self.world.is_solid_at_f64(outer_base);
        let mut any_snapped = false;

        for axis in [t1, t2] {
            let len = bmax[axis] - bmin[axis];
            let snap_r = (len * 0.55).clamp(0.25, 0.85);
            let max_scan = len * 0.5 + snap_r + vox * 2.0;
            let steps = ((max_scan / vox).ceil() as i32).clamp(4, 56);

            let mut best_shift: Option<f64> = None;
            let mut consider = |delta: f64| {
                if delta.abs() <= snap_r {
                    if best_shift.map_or(true, |cur| delta.abs() < cur.abs()) {
                        best_shift = Some(delta);
                    }
                }
            };

            // 1) Dış kenar taraması: çarpılan yüzey boyunca (+) ve (-) yönde dolu -> boş geçişi
            for sign in [1.0f64, -1.0f64] {
                let mut prev_solid = inner_base_solid;
                let mut s = 1;
                while s <= steps {
                    let stride = if s <= 6 { 1 } else { 2 };
                    let next_s = (s + stride - 1).min(steps);
                    let mut p = inner_base;
                    p[axis] += sign * (next_s as f64) * vox;
                    let cur_solid = self.world.is_solid_at_f64(p);
                    if prev_solid && !cur_solid {
                        let mut exact_p = p;
                        if next_s > s {
                            let mut mid_p = inner_base;
                            mid_p[axis] += sign * (s as f64) * vox;
                            if !self.world.is_solid_at_f64(mid_p) {
                                exact_p = mid_p;
                            }
                        }
                        let edge = if sign > 0.0 {
                            (exact_p[axis] / vox).floor() * vox
                        } else {
                            ((exact_p[axis] / vox).floor() + 1.0) * vox
                        };
                        if sign > 0.0 {
                            consider(edge - bmax[axis]);
                        } else {
                            consider(edge - bmin[axis]);
                        }
                        break;
                    }
                    prev_solid = cur_solid;
                    s = next_s + 1;
                }
            }

            // 2) İç L-köşe taraması: yeni bloğun tarafında (+) ve (-) yönde boş -> dolu duvar yüzeyi
            for sign in [1.0f64, -1.0f64] {
                let mut prev_solid = outer_base_solid;
                let mut s = 1;
                while s <= steps {
                    let stride = if s <= 6 { 1 } else { 2 };
                    let next_s = (s + stride - 1).min(steps);
                    let mut p = outer_base;
                    p[axis] += sign * (next_s as f64) * vox;
                    let cur_solid = self.world.is_solid_at_f64(p);
                    if !prev_solid && cur_solid {
                        let mut exact_p = p;
                        if next_s > s {
                            let mut mid_p = outer_base;
                            mid_p[axis] += sign * (s as f64) * vox;
                            if self.world.is_solid_at_f64(mid_p) {
                                exact_p = mid_p;
                            }
                        }
                        let edge = if sign > 0.0 {
                            (exact_p[axis] / vox).floor() * vox
                        } else {
                            ((exact_p[axis] / vox).floor() + 1.0) * vox
                        };
                        if sign > 0.0 {
                            consider(edge - bmax[axis]);
                        } else {
                            consider(edge - bmin[axis]);
                        }
                        break;
                    }
                    prev_solid = cur_solid;
                    s = next_s + 1;
                }
            }

            if let Some((prev_min, prev_max)) = self.build.last_placed_box {
                let prev_center = (prev_min + prev_max) * 0.5;
                let cur_center = (bmin + bmax) * 0.5;
                if (prev_center - cur_center).length_squared() <= 144.0 {
                    consider(prev_min[axis] - bmin[axis]);
                    consider(prev_max[axis] - bmax[axis]);
                    consider(prev_min[axis] - bmax[axis]);
                    consider(prev_max[axis] - bmin[axis]);
                }
            }
            let cur_center = (bmin + bmax) * 0.5;
            for plan in &self.build.ghost_plans {
                let p_center = (plan.bmin + plan.bmax) * 0.5;
                if (p_center - cur_center).length_squared() <= 144.0 {
                    consider(plan.bmin[axis] - bmin[axis]);
                    consider(plan.bmax[axis] - bmax[axis]);
                    consider(plan.bmin[axis] - bmax[axis]);
                    consider(plan.bmax[axis] - bmin[axis]);
                }
            }

            if let Some(shift) = best_shift {
                bmin[axis] += shift;
                bmax[axis] += shift;
                any_snapped = true;
            } else {
                let aligned_min = (bmin[axis] / vox).round() * vox;
                bmin[axis] = aligned_min;
                bmax[axis] = aligned_min + len;
            }
        }

        if n.y >= 0.5 {
            if let Some((prev_min, prev_max)) = self.build.last_placed_box {
                let c_cur = (bmin + bmax) * 0.5;
                let c_prev = (prev_min + prev_max) * 0.5;
                let horiz2 = (c_cur.x - c_prev.x).powi(2) + (c_cur.z - c_prev.z).powi(2);
                if horiz2 <= 2.25 {
                    let dy_bot = prev_min.y - bmin.y;
                    if dy_bot.abs() <= 0.35 {
                        bmin.y += dy_bot;
                        bmax.y += dy_bot;
                        any_snapped = true;
                    }
                }
            }
        }

        (bmin, bmax, any_snapped)
    }

    /// İnşa kutusunun tabanını, ayak izi altındaki (oyulmamış) en yüksek arazi yüzeyinin altına
    /// girmeyecek şekilde yukarı kaydırır. Kazılmış çukur/mağaralarda eski prosedürel yüksekliğe sıkıştırmaz.
    fn clamp_build_box_above_ground(&self, bmin: DVec3, bmax: DVec3) -> (DVec3, DVec3) {
        let x0 = bmin.x.min(bmax.x);
        let x1 = bmin.x.max(bmax.x);
        let z0 = bmin.z.min(bmax.z);
        let z1 = bmin.z.max(bmax.z);
        let nx = (((x1 - x0) / 1.0).ceil() as i32).clamp(1, 6);
        let nz = (((z1 - z0) / 1.0).ceil() as i32).clamp(1, 6);
        let mut max_ground = f64::NEG_INFINITY;
        for iz in 0..=nz {
            let z = z0 + (z1 - z0) * (iz as f64 / nz as f64);
            for ix in 0..=nx {
                let x = x0 + (x1 - x0) * (ix as f64 / nx as f64);
                let h = mirugeng_voxel::sample_landscape_height_m(x as f32, z as f32, self.seed) as f64;
                if h.is_finite()
                    && h > max_ground
                    && self.world.is_solid_at_f64(DVec3::new(x, h - 0.05, z))
                {
                    max_ground = h;
                }
            }
        }
        if !max_ground.is_finite() || bmin.y >= max_ground - 1e-4 {
            return (bmin, bmax);
        }
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let lift = (((max_ground - bmin.y) / vox).ceil() * vox).max(0.0);
        if lift <= 1e-5 {
            return (bmin, bmax);
        }
        (
            DVec3::new(bmin.x, bmin.y + lift, bmin.z),
            DVec3::new(bmax.x, bmax.y + lift, bmax.z),
        )
    }

    /// `placed_torches` içindeki kamp ateşlerini `SPECIES_CAMPFIRE` GPU instance listesine senkronlar.
    pub(crate) fn sync_campfire_instances(&mut self) {
        let slot = mirugeng_render::flora::SPECIES_CAMPFIRE;
        let list = &mut self.flora_lists[slot];
        list.clear();
        for (i, t) in self.placed_torches.iter().enumerate() {
            if !t.is_campfire {
                continue;
            }
            let cx = ((t.aabb_min.x + t.aabb_max.x) * 0.5) as f32;
            let cy = t.aabb_min.y as f32;
            let cz = ((t.aabb_min.z + t.aabb_max.z) * 0.5) as f32;
            list.push(mirugeng_render::flora::FloraInstance {
                pos_scale: [cx, cy, cz, 1.0],
                rot_color: [(i as f32 * 0.7).rem_euclid(std::f32::consts::TAU), 1.0, 1.0, 1.0],
            });
        }
        if let Some(state) = self.render.as_mut() {
            state
                .pipeline
                .update_dynamic_flora_instances(&self.flora_lists);
        }
    }

    /// Seçili inşa öğesi Minecraft tarzı Meşale (`item_idx == 10`, `CatalogKind::LightOrb`) mi?
    pub(crate) fn is_torch_selected(&self) -> bool {
        self.build.active_item == Some(10)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == 10)
    }

    /// Seçili inşa öğesi 3B Kamp Ateşi (`ITEM_CAMPFIRE`) mi?
    pub(crate) fn is_campfire_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_CAMPFIRE)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_CAMPFIRE)
    }

    /// Seçili inşa öğesi Yatak (`ITEM_BED`) mı?
    pub(crate) fn is_bed_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_BED)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_BED)
    }

    /// Seçili inşa öğesi Kapı (`ITEM_DOOR`) mı?
    pub(crate) fn is_door_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_DOOR)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_DOOR)
    }

    /// Seçili öğe Taş Ocak (`ITEM_FURNACE`) mı?
    pub(crate) fn is_furnace_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_FURNACE)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_FURNACE)
    }

    /// Seçili öğe Sandık (`ITEM_CHEST`) mı?
    pub(crate) fn is_chest_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_CHEST)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_CHEST)
    }

    /// Seçili öğe Çalışma Masası (`ITEM_WORKBENCH`) mı?
    pub(crate) fn is_workbench_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_WORKBENCH)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_WORKBENCH)
    }

    /// Seçili öğe voksel dışı tekil istasyon/eşya mı (sürükleme ve fırça boyaması engellenir).
    pub(crate) fn is_discrete_station_selected(&self) -> bool {
        self.is_bed_selected()
            || self.is_door_selected()
            || self.is_campfire_selected()
            || self.is_torch_selected()
            || self.is_furnace_selected()
            || self.is_chest_selected()
            || self.is_workbench_selected()
    }

    /// Seçili öğe Su Kovası (`ITEM_WATER_BUCKET`) mı?
    pub(crate) fn is_water_bucket_selected(&self) -> bool {
        self.build.active_item == Some(crate::catalog::ITEM_WATER_BUCKET)
            || self
                .inventory
                .active_stack()
                .is_some_and(|s| s.item == crate::catalog::ITEM_WATER_BUCKET)
    }

    /// Sağ tık ile hedefe denizle birebir aynı 3B voksel su (`fluid.rs`) döker; Shift+Sağ Tık aktif akışı temizler.
    pub(crate) fn perform_water_bucket_pour(&mut self) {
        let shift_held = self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftLeft)
            || self.pressed_keys.contains(&winit::keyboard::KeyCode::ShiftRight);
        if shift_held {
            self.world.clear_water_flow();
            if let Some(grid) = self.swe_grid.as_mut() {
                grid.clear_sources();
            }
            self.toasts.push("SU AKISI TEMIZLENDI", mirugeng_render::hud::HUD_CYAN);
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let Some((hit_pos, hit_normal, _)) = self.raycast_break_target() else {
            return;
        };
        let pour_pos = (hit_pos + hit_normal.as_dvec3() * 0.04).as_vec3();
        let flow = self.world.place_water_bucket(pour_pos);
        if !flow.dirty_chunks.is_empty() {
            self.gi_dirty = true;
            let mut dirty_lod0 = Vec::new();
            for (key, origin, mesh) in flow.dirty_chunks {
                if key.0 == 0 {
                    self.pending_coarse_lod0.insert((key.1, key.2, key.3));
                    dirty_lod0.push((key.1, key.2, key.3));
                }
                self.queue_gpu_upload(key, origin, mirugeng_voxel::MICRO_VOXEL_M, mesh);
            }
            if !dirty_lod0.is_empty() {
                self.streamer.invalidate_mesh_cache_for_lod0(&dirty_lod0);
                self.streamer.mark_edited_lod0_loaded(&dirty_lod0);
                self.coarse_remesh_timer = 0.45;
            }
        }
        self.debris.spawn_water_foam_cubes(pour_pos, 1.4, 8);
        self.audio.play(crate::audio::SoundId::SplashEnter);
        self.swing_anim_t = 0.001;
    }

    /// Tek blok yerleştirme kutusunu (mıknatıs + zemin üstü) hesaplar.
    pub(crate) fn resolve_single_build_box(
        &self,
        hit_pos: DVec3,
        hit_normal: Vec3,
    ) -> (DVec3, DVec3, bool) {
        if self.is_bed_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let (bw, bd) = if self.build.ramp_yaw % 2 == 0 {
                (2.0, 1.0)
            } else {
                (1.0, 2.0)
            };
            let bh = 0.5625; // ~9 * 0.0625 m
            let n = hit_normal.as_dvec3();
            let base = hit_pos + n * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - bw * 0.5;
            let gz = (base.z / vox).floor() * vox - bd * 0.5;
            let gy = (base.y / vox).floor() * vox;
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + bw, gy + bh, gz + bd),
                false,
            );
        }
        if self.is_door_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let (dw, dd) = if self.build.ramp_yaw % 2 == 0 {
                (1.0, vox * 2.0) // 0.125 m ince kapı paneli
            } else {
                (vox * 2.0, 1.0)
            };
            let dh = 2.0;
            let n = hit_normal.as_dvec3();
            let base = hit_pos + n * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - dw * 0.5;
            let gz = (base.z / vox).floor() * vox - dd * 0.5;
            let gy = (base.y / vox).floor() * vox;
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + dw, gy + dh, gz + dd),
                false,
            );
        }
        if self.is_campfire_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let cw = vox * 10.0; // 0.625 m
            let ch = vox * 4.0; // 0.25 m
            let n = hit_normal.as_dvec3();
            let base = hit_pos + n * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - cw * 0.5;
            let gz = (base.z / vox).floor() * vox - cw * 0.5;
            let gy = (base.y / vox).floor() * vox;
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + cw, gy + ch, gz + cw),
                false,
            );
        }
        if self.is_torch_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64; // 0.0625 m
            let tw = vox * 4.0; // 0.25 m çanak/kaide genişliği (4x4 mikro-voksel)
            let th = vox * 13.0; // 0.8125 m boy (ortaçağ demir kafesli meşale)
            let n = hit_normal.as_dvec3();
            let base = hit_pos + n * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - vox;
            let gz = (base.z / vox).floor() * vox - vox;
            let gy = if hit_normal.y >= 0.5 {
                (base.y / vox).floor() * vox
            } else {
                ((base.y - vox * 3.0) / vox).floor() * vox
            };
            let bmin = DVec3::new(gx, gy, gz);
            let bmax = DVec3::new(gx + tw, gy + th, gz + tw);
            return (bmin, bmax, true);
        }
        if self.is_furnace_selected() {
            let base = hit_pos + hit_normal.as_dvec3() * 0.0625;
            let gx = base.x.floor();
            let gy = base.y.floor();
            let gz = base.z.floor();
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + 1.0, gy + 1.0, gz + 1.0),
                false,
            );
        }
        if self.is_chest_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let (cw, cd) = if self.build.ramp_yaw % 2 == 0 {
                (1.0, 0.625) // 16 x 10 mikro-voksel
            } else {
                (0.625, 1.0)
            };
            let ch = 0.75; // 12 mikro-voksel
            let base = hit_pos + hit_normal.as_dvec3() * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - cw * 0.5;
            let gz = (base.z / vox).floor() * vox - cd * 0.5;
            let gy = (base.y / vox).floor() * vox;
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + cw, gy + ch, gz + cd),
                false,
            );
        }
        if self.is_workbench_selected() {
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let (ww, wd) = if self.build.ramp_yaw % 2 == 0 {
                (1.0, 0.75) // 16 x 12 mikro-voksel
            } else {
                (0.75, 1.0)
            };
            let wh = 0.875; // 14 mikro-voksel
            let base = hit_pos + hit_normal.as_dvec3() * (vox * 0.5);
            let gx = (base.x / vox).floor() * vox - ww * 0.5;
            let gz = (base.z / vox).floor() * vox - wd * 0.5;
            let gy = (base.y / vox).floor() * vox;
            return (
                DVec3::new(gx, gy, gz),
                DVec3::new(gx + ww, gy + wh, gz + wd),
                false,
            );
        }
        let (bmin, bmax, snapped) = self.snap_single_box(hit_pos, hit_normal);
        // Mevcut bloğa yapışarak (snapped) zemin/duvar uzatılırken zemindeki tümseğe
        // göre yukarı kaldırma — böylece zemin aynı Y düzleminde düz yayılır.
        // (`place_box_filtered_f64` zaten dolu arazi voksellerini atlayıp sadece havayı doldurur.)
        let near_prev = self.build.last_placed_box.is_some_and(|(pmn, pmx)| {
            let c1 = (bmin + bmax) * 0.5;
            let c2 = (pmn + pmx) * 0.5;
            (c1.x - c2.x).powi(2) + (c1.z - c2.z).powi(2) <= 2.25
        });
        let (bmin, bmax) = if snapped || near_prev {
            (bmin, bmax)
        } else {
            self.clamp_build_box_above_ground(bmin, bmax)
        };
        (bmin, bmax, snapped)
    }

    /// Önizleme, tek blok koyma ve 2-nokta çekme için mıknatıs destekli birleşik 3B kutu hesabı.
    pub(crate) fn resolve_build_box(
        &self,
        eye: DVec3,
        fwd: Vec3,
        hit: Option<(DVec3, Vec3)>,
    ) -> Option<(DVec3, DVec3, bool)> {
        if let Some((bmin, bmax)) = self.build.locked_preview {
            return Some((bmin, bmax, true));
        }
        if self.build.blueprint_active {
            if let Some(ref bp) = self.build.blueprint {
                let (hp, hn) = hit?;
                let sz = bp.rotated_size_m();
                let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
                let half = sz * 0.5;
                let n = hn.as_dvec3();
                let offset = DVec3::new(n.x * half.x, n.y * half.y, n.z * half.z);
                let mut center = hp + offset;
                if n.y >= -0.25 {
                    center.y = center.y.max(hp.y + half.y);
                }
                let bmin = DVec3::new(
                    ((center.x - half.x) / vox).round() * vox,
                    ((center.y - half.y) / vox).round() * vox,
                    ((center.z - half.z) / vox).round() * vox,
                );
                let bmax = bmin + sz;
                let (bmin, bmax) = self.clamp_build_box_above_ground(bmin, bmax);
                return Some((bmin, bmax, false));
            }
        }
        if let Some(start_center) = self.build.drag_start {
            let half = self.build.size_m().as_dvec3() * 0.5;
            let mut snapped = false;
        let fallback = hit.map(|(hp, hn)| {
            let (bmin, bmax, sn) = if self.build.eraser_mode {
                let (emin, emax) = self.resolve_erase_box(hp, hn);
                (emin, emax, false)
            } else {
                self.snap_single_box(hp, hn)
            };
            snapped = sn;
            (bmin + bmax) * 0.5
        });
            let end_center = self.build.project_drag_end(
                start_center,
                self.build.drag_start_normal,
                eye,
                fwd,
                fallback,
            );
            let s_min = start_center - half;
            let s_max = start_center + half;
            let e_min = end_center - half;
            let e_max = end_center + half;
            let mut bmin = s_min.min(e_min);
            let mut bmax = s_max.max(e_max);
            // 2-nokta çekmede yerin altına aşırı inmeyi sınırla (gerçek arazi yüksekliğinden en fazla 0.25 m gömülme).
            // Havadan aşağı (duvar tepesinden yere) doğru çekmek serbesttir.
            const MAX_UNDERGROUND_EMBED_M: f64 = 0.25;
            let cx = (bmin.x + bmax.x) * 0.5;
            let cz = (bmin.z + bmax.z) * 0.5;
            let g0 = mirugeng_voxel::sample_landscape_height_m(
                cx as f32,
                cz as f32,
                self.seed,
            ) as f64;
            let gs = mirugeng_voxel::sample_landscape_height_m(
                start_center.x as f32,
                start_center.z as f32,
                self.seed,
            ) as f64;
            let ground_y = if g0.is_finite() && gs.is_finite() {
                g0.min(gs)
            } else if g0.is_finite() {
                g0
            } else {
                gs
            };
            if ground_y.is_finite() {
                let floor_y = ground_y - MAX_UNDERGROUND_EMBED_M;
                if bmin.y < floor_y {
                    let lift = floor_y - bmin.y;
                    bmin.y += lift;
                    bmax.y = bmax.y.max(bmin.y + half.y * 2.0);
                }
            }
            Some((bmin, bmax, snapped))
        } else {
            let (hp, hn) = hit?;
            Some(self.resolve_single_build_box(hp, hn))
        }
    }

    /// Sağ tık #1: inşa için başlangıç çapasını seçer. Fare serbestçe gezdirilerek bitiş
    /// hedefi canlı önizlenir; sağ tık #2 hacmi inşa eder, Esc/orta tık iptal eder.
    pub(crate) fn begin_build_selection(&mut self) -> bool {
        if !self.build.eraser_mode && self.is_discrete_station_selected() {
            self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            self.build.drag_extra_y = 0;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        let Some((hit_pos, hit_normal)) = (if self.build.ghost_mode {
            self.raycast_build_target_with_ghosts(18.0)
        } else {
            self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
        }) else {
            self.build.drag_start = None;
            self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            return false;
        };
        let (bmin, bmax, _) = if self.build.eraser_mode {
            let (emin, emax) = self.resolve_erase_box(hit_pos, hit_normal);
            (emin, emax, false)
        } else {
            self.snap_single_box(hit_pos, hit_normal)
        };
        self.build.drag_start = Some((bmin + bmax) * 0.5);
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = Some(hit_normal);
        self.build.drag_extra_y = 0;
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        true
    }

    /// Stok ön kontrolü: istenen yaklaşık voxel miktarı envanterdeki eşyadan karşılanabiliyor mu?
    fn ensure_build_stock(&mut self, est_voxels: usize, mat: u8) -> bool {
        if self.game_mode == crate::chat::GameMode::Creative {
            return true;
        }
        if self.is_bed_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_BED) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_door_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_DOOR) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_campfire_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_CAMPFIRE) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_torch_selected() {
            if self.inventory.count_item(10) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_furnace_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_FURNACE) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_chest_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_CHEST) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        if self.is_workbench_selected() {
            if self.inventory.count_item(crate::catalog::ITEM_WORKBENCH) >= 1 {
                return true;
            }
            self.build.paint_held = false;
            self.audio.play(crate::audio::SoundId::UiClick);
            return false;
        }
        let item_idx = self.build.active_item_idx();
        let available = item_idx
            .map(|idx| self.inventory.total_voxels_for_item(idx))
            .unwrap_or(0);
        if item_idx.is_some() && est_voxels as u64 <= available {
            return true;
        }
        println!(
            "[Mirugeng] Yetersiz stok: {} gerekli {} voxel / mevcut {} voxel",
            material::tr_label(mat),
            est_voxels,
            available
        );
        self.build.paint_held = false;
        self.audio.play(crate::audio::SoundId::UiClick);
        false
    }

    fn player_build_exclude_aabb(&self) -> Option<(DVec3, DVec3)> {
        let feet = self.player.feet_position_f32().as_dvec3();
        Some((
            DVec3::new(feet.x - 0.42, feet.y + 0.02, feet.z - 0.42),
            DVec3::new(feet.x + 0.42, feet.y + 1.85, feet.z + 0.42),
        ))
    }

    /// İnşa modu `C` (Damlalık): Bakılan arazi vokselinin malzemesini seçer
    /// (Creative'de her zaman, Survival'da envanterde varsa).
    pub(crate) fn perform_build_eyedropper(&mut self) {
        let Some((hit_pos, hit_normal, _)) = self.raycast_break_target() else {
            return;
        };
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let probe = hit_pos - hit_normal.as_dvec3() * (vox * 0.5);
        let vx = (probe.x / vox).floor() as i32;
        let vy = (probe.y / vox).floor() as i32;
        let vz = (probe.z / vox).floor() as i32;
        let sampled = self.world.get_voxel(vx, vy, vz);
        let Some(item_idx) = crate::inventory::item_for_material(sampled) else {
            return;
        };
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if !is_creative && self.inventory.total_voxels_for_item(item_idx) == 0 {
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let mat = match crate::catalog::CATALOG_ITEMS
            [item_idx.min(crate::catalog::CATALOG_ITEMS.len() - 1)]
        .kind
        {
            crate::catalog::CatalogKind::Block(m) => m,
            crate::catalog::CatalogKind::LightOrb => material::CAMPFIRE_EMBER,
            crate::catalog::CatalogKind::MirrorBlock => material::CRYSTAL,
            crate::catalog::CatalogKind::DestroyPhysics => return,
        };
        self.build.active_item = Some(item_idx);
        self.build.set_material(mat);
        if let Some(hotbar_slot) = (0..crate::inventory::INV_HOTBAR_SLOTS)
            .find(|&s| self.inventory.slots[s].is_some_and(|st| st.item == item_idx))
        {
            self.inventory.active_slot = hotbar_slot;
        }
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    /// İnşa edilen bloğun kapladığı AABB içindeki ot/çiçek/mantar gibi yer örtüsünü temizler.
    pub(crate) fn clear_flora_in_aabb(&mut self, bmin: DVec3, bmax: DVec3) {
        use mirugeng_render::flora::{
            SPECIES_BOULDER, SPECIES_BUSH, SPECIES_FLOWER, SPECIES_GRASS, SPECIES_LILYPAD,
            SPECIES_OAK, SPECIES_PINE, SPECIES_PROP_LOG_BASE, SPECIES_PROP_MUSHROOM_BASE,
            SPECIES_TULIP_CLUSTER,
        };
        let min_x = (bmin.x - 0.12) as f32;
        let min_y = (bmin.y - 0.18) as f32;
        let min_z = (bmin.z - 0.12) as f32;
        let max_x = (bmax.x + 0.12) as f32;
        let max_y = (bmax.y + 0.25) as f32;
        let max_z = (bmax.z + 0.12) as f32;
        let mut removed_any = false;
        let mut species_to_check = vec![
            SPECIES_GRASS,
            SPECIES_FLOWER,
            SPECIES_TULIP_CLUSTER,
            SPECIES_BUSH,
            SPECIES_OAK,
            SPECIES_PINE,
            SPECIES_BOULDER,
            SPECIES_LILYPAD,
        ];
        for sp in SPECIES_PROP_MUSHROOM_BASE..SPECIES_PROP_LOG_BASE {
            species_to_check.push(sp);
        }
        let mut removed_positions = Vec::new();
        for sp in species_to_check {
            if sp >= self.flora_lists.len() {
                continue;
            }
            self.flora_lists[sp].retain(|inst| {
                let x = inst.pos_scale[0];
                let y = inst.pos_scale[1];
                let z = inst.pos_scale[2];
                let inside = x >= min_x
                    && x <= max_x
                    && y >= min_y
                    && y <= max_y
                    && z >= min_z
                    && z <= max_z;
                if inside {
                    removed_positions.push(Vec3::new(x, y, z));
                    removed_any = true;
                    false
                } else {
                    true
                }
            });
        }
        if removed_any {
            for wp in removed_positions {
                self.flora_streamer.mark_removed(wp);
            }
            if let Some(state) = self.render.as_mut() {
                state
                    .pipeline
                    .update_static_flora_instances(DVec3::ZERO, &self.flora_lists);
            }
        }
    }

    /// Silgi önizlemesi ve silme işlemi için hedeflenen yüzeyin içindeki hizalı blok kutusunu hesaplar.
    pub(crate) fn resolve_erase_box(&self, hit_pos: DVec3, hit_normal: Vec3) -> (DVec3, DVec3) {
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let sz_v = self.build.size_m();
        let (sx, sy, sz) = (sz_v.x as f64, sz_v.y as f64, sz_v.z as f64);
        let n = hit_normal.as_dvec3();
        let probe = hit_pos - n * (vox * 0.5);
        let (ax_n, t1, t2) = if n.y.abs() >= n.x.abs() && n.y.abs() >= n.z.abs() {
            (1usize, 0usize, 2usize)
        } else if n.x.abs() >= n.z.abs() {
            (0usize, 1usize, 2usize)
        } else {
            (2usize, 0usize, 1usize)
        };
        let mut emin = DVec3::new(
            ((probe.x - sx * 0.5) / vox).round() * vox,
            ((probe.y - sy * 0.5) / vox).round() * vox,
            ((probe.z - sz * 0.5) / vox).round() * vox,
        );
        let mut emax = DVec3::new(emin.x + sx, emin.y + sy, emin.z + sz);
        // Normal ekseninde vurulan yüzeyin KESİNLİKLE İÇİNE hizala.
        let len_n = [sx, sy, sz][ax_n];
        let face = (hit_pos[ax_n] / vox).round() * vox;
        if n[ax_n] >= 0.0 {
            emax[ax_n] = face;
            emin[ax_n] = face - len_n;
        } else {
            emin[ax_n] = face;
            emax[ax_n] = face + len_n;
        }
        // Teğet eksenlerde gerçek voksel dış kenarlarına (dolu -> boş) ve son bloğa mıknatısla hizala.
        let inner_base = hit_pos - n * (vox * 0.65);
        let inner_base_solid = self.world.is_solid_at_f64(inner_base);
        for axis in [t1, t2] {
            let len = [sx, sy, sz][axis];
            let snap_r = (len * 0.55).clamp(0.25, 0.85);
            let max_scan = len * 0.5 + snap_r + vox * 2.0;
            let steps = ((max_scan / vox).ceil() as i32).clamp(4, 56);
            let mut best_shift: Option<f64> = None;
            let mut consider = |delta: f64| {
                if delta.abs() <= snap_r
                    && best_shift.map_or(true, |cur| delta.abs() < cur.abs())
                {
                    best_shift = Some(delta);
                }
            };
            for sign in [1.0f64, -1.0f64] {
                let mut prev_solid = inner_base_solid;
                let mut s = 1;
                while s <= steps {
                    let stride = if s <= 6 { 1 } else { 2 };
                    let next_s = (s + stride - 1).min(steps);
                    let mut p = inner_base;
                    p[axis] += sign * (next_s as f64) * vox;
                    let cur_solid = self.world.is_solid_at_f64(p);
                    if prev_solid && !cur_solid {
                        let edge = if sign > 0.0 {
                            (p[axis] / vox).floor() * vox
                        } else {
                            ((p[axis] / vox).floor() + 1.0) * vox
                        };
                        if sign > 0.0 {
                            consider(edge - emax[axis]);
                        } else {
                            consider(edge - emin[axis]);
                        }
                        break;
                    }
                    prev_solid = cur_solid;
                    s = next_s + 1;
                }
            }
            if let Some((lmin, lmax)) = self.build.last_placed_box {
                let l_center = (lmin + lmax) * 0.5;
                let e_center = (emin + emax) * 0.5;
                if (l_center - e_center).length_squared() <= 144.0 {
                    consider(lmin[axis] - emin[axis]);
                    consider(lmax[axis] - emax[axis]);
                    consider(lmin[axis] - emax[axis]);
                    consider(lmax[axis] - emin[axis]);
                }
            }
            if let Some(shift) = best_shift {
                emin[axis] += shift;
                emax[axis] += shift;
            }
        }
        (emin, emax)
    }

    pub(crate) fn raycast_aabb_with_normal(
        eye: DVec3,
        rd: DVec3,
        bmin: DVec3,
        bmax: DVec3,
        max_dist: f64,
    ) -> Option<(f64, Vec3)> {
        let mut tmin = 0.0_f64;
        let mut tmax = max_dist;
        let mut normal = Vec3::Y;
        for axis in 0..3 {
            let o = [eye.x, eye.y, eye.z][axis];
            let d = [rd.x, rd.y, rd.z][axis];
            let mn = [bmin.x, bmin.y, bmin.z][axis];
            let mx = [bmax.x, bmax.y, bmax.z][axis];
            if d.abs() < 1e-9 {
                if o < mn || o > mx {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let mut t0 = (mn - o) * inv;
                let mut t1 = (mx - o) * inv;
                let mut n_sign = -1.0_f32;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                    n_sign = 1.0;
                }
                if t0 > tmin {
                    tmin = t0;
                    normal = match axis {
                        0 => Vec3::new(n_sign, 0.0, 0.0),
                        1 => Vec3::new(0.0, n_sign, 0.0),
                        _ => Vec3::new(0.0, 0.0, n_sign),
                    };
                }
                tmax = tmax.min(t1);
                if tmin > tmax {
                    return None;
                }
            }
        }
        if tmin >= 0.0 && tmin <= max_dist {
            Some((tmin, normal))
        } else {
            None
        }
    }

    /// Gerçek dünya ve hayalet plan kutuları üzerinde en yakın inşa hedefini ve yüzey normalini döner.
    pub(crate) fn raycast_build_target_with_ghosts(&self, reach: f64) -> Option<(DVec3, Vec3)> {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let rd = fwd.as_dvec3();
        let mut best: Option<(f64, DVec3, Vec3)> = self
            .raycast_break_target_with_reach(reach)
            .map(|(p, n, _)| ((p - eye).length(), p, n));
        for plan in &self.build.ghost_plans {
            if let Some((t, n)) = Self::raycast_aabb_with_normal(eye, rd, plan.bmin, plan.bmax, reach) {
                if best.map_or(true, |(bt, _, _)| t < bt) {
                    best = Some((t, eye + rd * t, n));
                }
            }
        }
        best.map(|(_, p, n)| (p, n))
    }

    pub(crate) fn raycast_ghost_plan(&self, eye: DVec3, rd: DVec3, max_dist: f64) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for (idx, plan) in self.build.ghost_plans.iter().enumerate() {
            if let Some(t) = Self::raycast_aabb(eye, rd, plan.bmin, plan.bmax, max_dist) {
                if best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    pub(crate) fn try_remove_ghost_plan_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_ghost_plan(eye, fwd.as_dvec3(), 18.0) else {
            return false;
        };
        self.build.ghost_plans.remove(idx);
        self.build.paint_cooldown = 0.20;
        self.audio.play(crate::audio::SoundId::UiClick);
        self.toasts.push("HAYALET PLAN SILINDI", mirugeng_render::hud::HUD_CYAN);
        self.menu_dirty = true;
        true
    }

    /// Hayalet planları oyuncunun elindeki bloklarla greedy şekilde doldurur.
    pub(crate) fn try_fill_ghost_plans(&mut self, fill_all: bool) -> bool {
        if self.build.ghost_plans.is_empty() {
            return false;
        }
        let target_indices: Vec<usize> = if fill_all {
            (0..self.build.ghost_plans.len()).rev().collect()
        } else {
            let eye = self.player.eye_position_f64();
            let (fwd, _, _) = self.player.basis();
            let Some(idx) = self.raycast_ghost_plan(eye, fwd.as_dvec3(), 18.0).map(|(i, _)| i) else {
                return false;
            };
            vec![idx]
        };

        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        let exclude = self.player_build_exclude_aabb();
        let active_hand_block = self
            .inventory
            .active_stack()
            .filter(|s| crate::inventory::is_voxel_block_item(s.item))
            .map(|s| s.item);
        let mut filled = 0usize;
        for idx in target_indices {
            let Some(plan) = self.build.ghost_plans.get(idx).cloned() else {
                continue;
            };
            let est_voxels = self
                .build
                .estimate_preview_voxels(
                    plan.bmin,
                    plan.bmax,
                    plan.shape == BuildShape::Sphere,
                    false,
                )
                .min(mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS + 1);
            let item_idx = active_hand_block
                .or_else(|| crate::inventory::item_for_material(plan.mat))
                .or_else(|| self.build.active_item_idx());
            let mat = item_idx
                .map(crate::inventory::material_for_item)
                .unwrap_or(plan.mat);
            if let Some((ex_min, ex_max)) = exclude {
                let overlaps_player = ex_min.x < plan.bmax.x
                    && ex_max.x > plan.bmin.x
                    && ex_min.y < plan.bmax.y
                    && ex_max.y > plan.bmin.y
                    && ex_min.z < plan.bmax.z
                    && ex_max.z > plan.bmin.z;
                if overlaps_player {
                    if let Some(gp) = self.build.ghost_plans.get_mut(idx) {
                        gp.error_flash_t = 0.55;
                    }
                    if !fill_all {
                        self.toasts.push("ICINDEN CIK", mirugeng_render::hud::HUD_RED);
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return true;
                    }
                    continue;
                }
            }
            if !is_creative {
                let stock = item_idx
                    .map(|i| self.inventory.total_voxels_for_item(i))
                    .unwrap_or(0);
                if (est_voxels as u64) > stock {
                    if let Some(gp) = self.build.ghost_plans.get_mut(idx) {
                        gp.error_flash_t = 0.55;
                    }
                    if !fill_all {
                        let have = crate::inventory::item_amount_for_voxels(stock as usize);
                        let need = crate::inventory::item_amount_for_voxels(est_voxels);
                        self.toasts.push(
                            &format!("YETERSIZ BLOK ({have}/{need})"),
                            mirugeng_render::hud::HUD_RED,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return true;
                    }
                    continue;
                }
            }
            let (res, undo) = match plan.shape {
                BuildShape::Sphere => {
                    let ext = (plan.bmax - plan.bmin).abs();
                    let radius = (ext.x.max(ext.y).max(ext.z) * 0.5)
                        .max(mirugeng_voxel::MICRO_VOXEL_M as f64) as f32;
                    let c = (plan.bmin + plan.bmax) * 0.5;
                    self.world.place_sphere_f64_ex(c, radius, mat, exclude)
                }
                BuildShape::HollowBox => {
                    self.world
                        .place_hollow_box_extents_f64_ex(plan.bmin, plan.bmax, mat, exclude)
                }
                BuildShape::Ramp => self.world.place_ramp_oriented_f64_ex(
                    plan.bmin,
                    plan.bmax,
                    mat,
                    plan.ramp_yaw,
                    plan.ramp_inverted,
                    exclude,
                ),
                BuildShape::Cylinder => self
                    .world
                    .place_cylinder_f64_ex(plan.bmin, plan.bmax, mat, exclude),
                BuildShape::HollowCylinder => self
                    .world
                    .place_hollow_cylinder_f64_ex(plan.bmin, plan.bmax, mat, exclude),
                BuildShape::Cone => self.world.place_cone_f64_ex(plan.bmin, plan.bmax, mat, exclude),
                BuildShape::Box => self
                    .world
                    .place_box_extents_f64_ex(plan.bmin, plan.bmax, mat, exclude),
            };
            if res.carved_voxels > 0 {
                let voxels = res.carved_voxels as u64;
                let undo_item = if is_creative {
                    None
                } else if let Some(i) = item_idx {
                    if !self.inventory.consume_voxels_from_item(i, voxels) {
                        let _ = self.world.apply_undo_edits(&undo);
                        if let Some(gp) = self.build.ghost_plans.get_mut(idx) {
                            gp.error_flash_t = 0.55;
                        }
                        if !fill_all {
                            self.toasts.push("YETERSIZ BLOK", mirugeng_render::hud::HUD_RED);
                            self.audio.play(crate::audio::SoundId::UiClick);
                            return true;
                        }
                        continue;
                    }
                    Some(i)
                } else {
                    None
                };
                self.build.ghost_plans.remove(idx);
                self.clear_flora_in_aabb(plan.bmin, plan.bmax);
                self.build.push_undo(undo, undo_item, voxels, mat);
                let center = (plan.bmin + plan.bmax) * 0.5;
                self.apply_carve_result(res, center.as_vec3());
                self.spawn_box_particles(plan.bmin, plan.bmax, mat, 16);
                self.swing_anim_t = 0.001;
                filled += 1;
            }
        }
        if filled > 0 {
            self.play_build_place_sfx(self.build.material());
            self.toasts.push(
                &format!("{filled} HAYALET PLAN DOLDURULDU"),
                mirugeng_render::hud::HUD_GREEN,
            );
            self.menu_dirty = true;
            return true;
        }
        false
    }

    /// Kutu hacmi boyunca 1..=4 örnek noktadan kırılma/yerleştirme parçacıkları üretir.
    fn spawn_box_particles(&mut self, bmin: DVec3, bmax: DVec3, mat: u8, total_count: usize) {
        let ext = (bmax - bmin).abs();
        let max_axis = ext.x.max(ext.y).max(ext.z);
        let samples = (max_axis / 1.5).ceil().clamp(1.0, 4.0) as usize;
        let per_pt = (total_count / samples).max(4);
        let (fwd, _, _) = self.player.basis();
        let fwd_xz = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let center = (bmin + bmax) * 0.5;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            DVec3::X
        } else if ext.y >= ext.z {
            DVec3::Y
        } else {
            DVec3::Z
        };
        let half_len = max_axis * 0.35;
        for i in 0..samples {
            let t = if samples == 1 {
                0.0
            } else {
                (i as f64 / (samples - 1) as f64) * 2.0 - 1.0
            };
            let pt = center + axis * (t * half_len);
            self.debris.spawn_mining_burst(pt.as_vec3(), mat, per_pt, fwd_xz);
        }
    }

    /// Kapı panelini (ince ahşap gövde + üstte 2 cam pencere + iki yüzde kapı kolu) yerleştirir.
    fn stamp_door_voxels(
        &mut self,
        bmin: DVec3,
        bmax: DVec3,
        exclude: Option<(DVec3, DVec3)>,
    ) -> (mirugeng_voxel::editable_world::CarveResult, Vec<(i32, i32, i32, u8)>) {
        let (mut res, mut undo) = self
            .world
            .place_box_extents_f64_ex(bmin, bmax, material::WOOD, exclude);
        if res.carved_voxels == 0 {
            return (res, undo);
        }
        let ext = bmax - bmin;
        let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let wy0 = bmin.y + 1.1875;
        let wy1 = (bmin.y + 1.75).min(bmax.y - 0.125);
        let hy0 = bmin.y + 0.9375;
        let hy1 = bmin.y + 1.0625;
        if ext.x >= ext.z {
            for (u0, u1) in [(0.1875, 0.4375), (0.5625, 0.8125)] {
                let pmin = DVec3::new(bmin.x + u0, wy0, bmin.z);
                let pmax = DVec3::new(bmin.x + u1, wy1, bmax.z);
                let (r2, u2) = self
                    .world
                    .place_box_extents_f64_ex(pmin, pmax, material::CRYSTAL, exclude);
                res.dirty_chunks.extend(r2.dirty_chunks);
                undo.extend(u2);
            }
            let hmin = DVec3::new(bmax.x - 0.25, hy0, bmin.z - vox);
            let hmax = DVec3::new(bmax.x - 0.125, hy1, bmax.z + vox);
            let (rh, uh) = self
                .world
                .place_box_extents_f64_ex(hmin, hmax, material::BASALT, exclude);
            res.dirty_chunks.extend(rh.dirty_chunks);
            undo.extend(uh);
        } else {
            for (u0, u1) in [(0.1875, 0.4375), (0.5625, 0.8125)] {
                let pmin = DVec3::new(bmin.x, wy0, bmin.z + u0);
                let pmax = DVec3::new(bmax.x, wy1, bmin.z + u1);
                let (r2, u2) = self
                    .world
                    .place_box_extents_f64_ex(pmin, pmax, material::CRYSTAL, exclude);
                res.dirty_chunks.extend(r2.dirty_chunks);
                undo.extend(u2);
            }
            let hmin = DVec3::new(bmin.x - vox, hy0, bmax.z - 0.25);
            let hmax = DVec3::new(bmax.x + vox, hy1, bmax.z - 0.125);
            let (rh, uh) = self
                .world
                .place_box_extents_f64_ex(hmin, hmax, material::BASALT, exclude);
            res.dirty_chunks.extend(rh.dirty_chunks);
            undo.extend(uh);
        }
        (res, undo)
    }

    /// Açılıp kapanan kapıların animasyonunu ilerletir ve bitişte vokselleri dünyaya yazar.
    pub(crate) fn tick_door_animations(&mut self, dt: f32) -> bool {
        let mut any_animating = false;
        for idx in 0..self.placed_doors.len() {
            if !self.placed_doors[idx].animating {
                continue;
            }
            any_animating = true;
            let target = self.placed_doors[idx].anim_target;
            let cur = self.placed_doors[idx].anim_progress;
            let step = dt * 4.5;
            let next = if target > cur {
                (cur + step).min(target)
            } else {
                (cur - step).max(target)
            };
            self.placed_doors[idx].anim_progress = next;
            if (next - target).abs() <= 0.001 {
                self.placed_doors[idx].animating = false;
                let (is_open, bmin, bmax, pos) = {
                    let d = &self.placed_doors[idx];
                    let (amin, amax) = d.active_aabb();
                    (d.is_open, amin, amax, d.pos)
                };
                let (res, undo) = self.stamp_door_voxels(bmin, bmax, None);
                if is_open {
                    self.placed_doors[idx].open_undo_edits = undo;
                } else {
                    self.placed_doors[idx].undo_edits = undo;
                }
                if res.carved_voxels > 0 {
                    self.apply_carve_result(res, pos.as_vec3());
                }
            }
        }
        any_animating
    }

    /// Animasyondaki kapıları menteşe etrafında dönen ince pencereli ve kollu ahşap panel olarak çizer.
    pub(crate) fn append_door_anim_instances_slice(
        placed_doors: &[PlacedDoor],
        flora_lists: &mut [Vec<mirugeng_render::flora::FloraInstance>; mirugeng_render::flora::FLORA_SPECIES_COUNT],
    ) {
        let dst = &mut flora_lists[mirugeng_render::flora::SPECIES_PARTICLE_CUBE];
        for d in placed_doors {
            if !d.animating {
                continue;
            }
            let angle = d.anim_progress * std::f32::consts::FRAC_PI_2;
            let (sin_a, cos_a) = angle.sin_cos();
            let ext = d.aabb_max - d.aabb_min;
            let x_wide = ext.x >= ext.z;
            let (w, t, px, pz) = if x_wide {
                (ext.x as f32, ext.z as f32, d.aabb_min.x as f32, (d.aabb_min.z + ext.z * 0.5) as f32)
            } else {
                (ext.z as f32, ext.x as f32, (d.aabb_min.x + ext.x * 0.5) as f32, d.aabb_min.z as f32)
            };
            let h = ext.y as f32;
            let py = d.aabb_min.y as f32;
            let nw = (w / 0.25).ceil().max(1.0) as usize;
            let ny = (h / 0.25).ceil().max(1.0) as usize;
            for iy in 0..ny {
                let ly = (iy as f32 + 0.5) * (h / ny as f32);
                let in_win_y = ly >= 1.1875 && ly <= 1.75;
                for iw in 0..nw {
                    let lu = (iw as f32 + 0.5) * (w / nw as f32);
                    let in_win_u = (0.1875..=0.4375).contains(&lu) || (0.5625..=0.8125).contains(&lu);
                    let col = if in_win_y && in_win_u {
                        [0.65, 0.85, 0.98]
                    } else if (ly - 1.0).abs() < 0.13 && lu > w - 0.30 {
                        [0.18, 0.20, 0.24]
                    } else {
                        [0.58, 0.36, 0.20]
                    };
                    let (rx, rz) = if x_wide {
                        (lu * cos_a, lu * sin_a)
                    } else {
                        (lu * sin_a, lu * cos_a)
                    };
                    let sc = if in_win_y && in_win_u { 0.85 } else { (t / 0.14).max(1.0) };
                    dst.push(mirugeng_render::flora::FloraInstance {
                        pos_scale: [px + rx, py + ly, pz + rz, sc],
                        rot_color: [angle, col[0], col[1], col[2]],
                    });
                }
            }
        }
    }

    /// `Q` çekme ekseni kilidi aktifken önizleme üstünde birleşik, çift uçlu sarı 3B ok (`<====>`) çizer.
    pub(crate) fn append_drag_arrow_instances_slice(
        anchor: DVec3,
        dir_idx: u8,
        world_time: f32,
        flora_lists: &mut [Vec<mirugeng_render::flora::FloraInstance>; mirugeng_render::flora::FLORA_SPECIES_COUNT],
    ) {
        let dir = BuildState::drag_dir_vec(dir_idx);
        let side = DVec3::new(-dir.z, 0.0, dir.x);
        let base = anchor + DVec3::Y * 0.42;
        let pulse = 0.78 + 0.22 * (world_time * 4.5).sin();
        let col = [1.0 * pulse, 0.84 * pulse, 0.16 * pulse];
        let dst = &mut flora_lists[mirugeng_render::flora::SPECIES_PARTICLE_CUBE];
        // Birleşik gövde (-0.54 m .. +0.54 m, 0.045 m adım -> boşluksuz düz çubuk)
        for i in -12..=12 {
            let p = base + dir * (i as f64 * 0.045);
            dst.push(mirugeng_render::flora::FloraInstance {
                pos_scale: [p.x as f32, p.y as f32, p.z as f32, 0.42],
                rot_color: [0.0, col[0], col[1], col[2]],
            });
        }
        // Çift uçlu ok başları (<====>)
        for end_sgn in [-1.0_f64, 1.0_f64] {
            let tip = base + dir * (0.58 * end_sgn);
            for k in 1..=3 {
                let f = k as f64 * 0.045;
                for w_sgn in [-1.0_f64, 1.0_f64] {
                    let wp = tip - dir * (f * end_sgn) + side * (f * 0.9 * w_sgn);
                    dst.push(mirugeng_render::flora::FloraInstance {
                        pos_scale: [wp.x as f32, wp.y as f32, wp.z as f32, 0.40],
                        rot_color: [0.0, col[0], col[1], col[2]],
                    });
                }
            }
        }
    }

    /// İnşa silgisi (`F > SILGI` veya `Shift + Sol Tık`): yalnızca oyuncunun inşa ettiği gerçek blokları kırar ve iade eder.
    pub(crate) fn perform_build_erase(&mut self) {
        let Some((hit_pos, hit_normal, _)) = self.raycast_break_target_with_reach(18.0) else {
            return;
        };
        let (emin, emax) = self.resolve_erase_box(hit_pos, hit_normal);
        let center = (emin + emax) * 0.5;
        let (res, undo) = self
            .world
            .place_box_extents_f64_ex(emin, emax, material::AIR, None);
        if res.carved_voxels > 0 {
            let mut mat = material::STONE;
            let mut removed_count = 0usize;
            for &(_, _, _, old_mat) in &undo {
                if old_mat != material::AIR {
                    mat = old_mat;
                    removed_count += 1;
                }
            }
            if self.game_mode == crate::chat::GameMode::Survival && removed_count > 0 {
                self.grant_break_drops(mat, removed_count);
            }
            self.build.push_undo(undo, None, removed_count as u64, mat);
            self.apply_carve_result(res, center.as_vec3());
            self.spawn_box_particles(emin, emax, mat, 18);
            self.swing_anim_t = 0.001;
            self.audio.play(crate::audio::SoundId::BlockBreak);
            self.build.paint_cooldown = 0.20;
            self.menu_dirty = true;
        }
    }

    /// `E` tuşu (İnşa modu): Aktif 3B hologram önizlemesini dünyada kilitler (veya kilidi açar).
    /// Kilitliyken etrafında yürüyüp inceleyebilir, Sol Tık ile onaylayıp inşa edebilir, Sağ Tık/Esc ile iptal edebilirsin.
    pub(crate) fn toggle_build_lock_preview(&mut self) {
        if self.build.locked_preview.is_some() {
            self.build.locked_preview = None;
            self.menu_dirty = true;
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let hit = if self.build.ghost_mode {
            self.raycast_build_target_with_ghosts(18.0)
        } else {
            self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
        };
        if let Some((bmin, bmax, _)) = self.resolve_build_box(eye, fwd, hit) {
            self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            self.build.drag_extra_y = 0;
            self.build.locked_preview = Some((bmin, bmax));
            self.menu_dirty = true;
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }

    /// Sürükleme sırasında ok tuşlarıyla bitiş köşesini kamera yönüne göre ±1 blok kaydırır.
    pub(crate) fn nudge_active_drag(&mut self, fwd_sign: i32, right_sign: i32) {
        if self.build.drag_start.is_none() {
            return;
        }
        let (fwd, right, _) = self.player.basis();
        let dominant_cardinal = |v: Vec3| -> DVec3 {
            if v.x.abs() >= v.z.abs() {
                DVec3::new(v.x.signum() as f64, 0.0, 0.0)
            } else {
                DVec3::new(0.0, 0.0, v.z.signum() as f64)
            }
        };
        let sz = self.build.size_m().as_dvec3();
        if fwd_sign != 0 {
            let dir = dominant_cardinal(fwd);
            self.build.drag_nudge += DVec3::new(dir.x * sz.x * fwd_sign as f64, 0.0, dir.z * sz.z * fwd_sign as f64);
        }
        if right_sign != 0 {
            let dir = dominant_cardinal(right);
            self.build.drag_nudge += DVec3::new(dir.x * sz.x * right_sign as f64, 0.0, dir.z * sz.z * right_sign as f64);
        }
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    /// Kilitli önizlemeyi kamera bakışına göre en yakın XZ ana ekseninde veya dikeyde kaydırır.
    /// `fine` (`Shift`) = `0.0625 m`, normal = `0.25 m`.
    pub(crate) fn nudge_locked_preview(
        &mut self,
        fwd_sign: i32,
        right_sign: i32,
        y_sign: i32,
        fine: bool,
    ) {
        let Some((bmin, bmax)) = self.build.locked_preview else {
            return;
        };
        let step = if fine { 0.0625_f64 } else { 0.25_f64 };
        let (fwd, right, _) = self.player.basis();
        let dominant_cardinal = |v: Vec3| -> DVec3 {
            if v.x.abs() >= v.z.abs() {
                DVec3::new(v.x.signum() as f64, 0.0, 0.0)
            } else {
                DVec3::new(0.0, 0.0, v.z.signum() as f64)
            }
        };
        let mut delta = DVec3::ZERO;
        if fwd_sign != 0 {
            delta += dominant_cardinal(fwd) * (fwd_sign as f64 * step);
        }
        if right_sign != 0 {
            delta += dominant_cardinal(right) * (right_sign as f64 * step);
        }
        if y_sign != 0 {
            delta.y += y_sign as f64 * step;
        }
        if delta.length_squared() > 0.0 {
            self.build.locked_preview = Some((bmin + delta, bmax + delta));
            self.menu_dirty = true;
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }

    /// `Ctrl+C` (İnşa modu): Aktif önizleme/çekme/kilitli bölgeyi bellek içi şablona kopyalar.
    pub(crate) fn perform_build_copy_blueprint(&mut self) {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let hit = if self.build.ghost_mode {
            self.raycast_build_target_with_ghosts(18.0)
        } else {
            self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
        };
        let Some((bmin, bmax, _)) = self.resolve_build_box(eye, fwd, hit) else {
            return;
        };
        let (size_vox, voxels) = self.world.copy_region_blueprint_f64(
            bmin,
            bmax,
            mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS,
        );
        if voxels.is_empty() {
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        self.build.blueprint = Some(BuildBlueprint {
            size_vox,
            voxels,
            yaw_steps: 0,
        });
        self.build.blueprint_active = true;
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        self.build.locked_preview = None;
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    /// `Ctrl+V` (İnşa modu): Kayıtlı şablon varsa yapıştırma modunu açıp kapatır.
    pub(crate) fn toggle_build_blueprint(&mut self) {
        if self.build.blueprint.is_none() {
            return;
        }
        self.build.blueprint_active = !self.build.blueprint_active;
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        if self.build.blueprint_active {
            self.build.locked_preview = None;
        }
        self.menu_dirty = true;
        self.audio.play(crate::audio::SoundId::UiClick);
    }

    /// Sol tık tekli yerleştirme (ve basılı tutarak boyama fırçası adımı; kilitli hologram varsa onu onaylayıp inşa eder).
    pub(crate) fn perform_build_single_place(&mut self) {
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        if self.build.blueprint_active {
            let Some(bp) = self.build.blueprint.clone() else {
                self.build.blueprint_active = false;
                return;
            };
            let (bmin, bmax) = if let Some(locked) = self.build.locked_preview.take() {
                self.build.paint_held = false;
                locked
            } else {
                let eye = self.player.eye_position_f64();
                let (fwd, _, _) = self.player.basis();
                let hit = if self.build.ghost_mode {
            self.raycast_build_target_with_ghosts(18.0)
        } else {
            self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
        };
                let Some((mn, mx, _)) = self.resolve_build_box(eye, fwd, hit) else {
                    return;
                };
                (mn, mx)
            };
            let est_voxels = bp.voxels.len();
            if est_voxels > mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS {
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let mat = bp
                .voxels
                .first()
                .map(|&(_, m)| m)
                .unwrap_or_else(|| self.build.material());
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative {
                let mut req_per_item = [0u64; crate::catalog::CATALOG_ITEMS.len()];
                for &(_, m) in &bp.voxels {
                    let Some(idx) = crate::inventory::item_for_material(m) else {
                        self.build.paint_held = false;
                        self.toasts.push(
                            "SABLONDA YERLESTIRILEMEZ MALZEME",
                            mirugeng_render::hud::HUD_RED,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return;
                    };
                    if !crate::inventory::is_voxel_block_item(idx) {
                        self.build.paint_held = false;
                        self.toasts.push(
                            "SABLONDA OZEL ESYA KOPYALANAMAZ",
                            mirugeng_render::hud::HUD_RED,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return;
                    }
                    req_per_item[idx] += 1;
                }
                for (idx, &need) in req_per_item.iter().enumerate() {
                    if need > 0 && self.inventory.total_voxels_for_item(idx) < need {
                        self.build.paint_held = false;
                        self.toasts.push(
                            "SABLON ICIN YETERSIZ MALZEME",
                            mirugeng_render::hud::HUD_GOLD,
                        );
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return;
                    }
                }
            }
            let exclude = self.player_build_exclude_aabb();
            let (res, undo) = self.world.stamp_blueprint_f64_ex(
                bmin,
                bp.size_vox,
                &bp.voxels,
                bp.yaw_steps,
                exclude,
            );
            if res.carved_voxels > 0 {
                let voxels = res.carved_voxels as u64;
                let multi_costs: Vec<(usize, u64)> = if is_creative {
                    Vec::new()
                } else {
                    let mut used_per_item = [0u64; crate::catalog::CATALOG_ITEMS.len()];
                    let mut valid = true;
                    for &(vx, vy, vz, _) in &undo {
                        let stamped_mat = self.world.get_voxel(vx, vy, vz);
                        if let Some(idx) = crate::inventory::item_for_material(stamped_mat) {
                            if crate::inventory::is_voxel_block_item(idx) {
                                used_per_item[idx] += 1;
                            } else {
                                valid = false;
                                break;
                            }
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    let costs: Vec<(usize, u64)> = used_per_item
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, &n)| (n > 0).then_some((idx, n)))
                        .collect();
                    let can_pay = valid
                        && costs
                            .iter()
                            .all(|&(idx, need)| self.inventory.total_voxels_for_item(idx) >= need);
                    if !can_pay {
                        let _ = self.world.apply_undo_edits(&undo);
                        self.build.paint_held = false;
                        self.audio.play(crate::audio::SoundId::UiClick);
                        return;
                    }
                    for &(idx, need) in &costs {
                        let _ = self.inventory.consume_voxels_from_item(idx, need);
                    }
                    costs
                };
                let center = (bmin + bmax) * 0.5;
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.last_paint_pos = Some(center);
                self.build.paint_cooldown = 0.30;
                if multi_costs.len() > 1 {
                    self.build.push_multi_undo(undo, multi_costs, voxels, mat);
                } else {
                    let undo_item_idx = multi_costs.first().map(|&(idx, _)| idx);
                    self.build.push_undo(undo, undo_item_idx, voxels, mat);
                }
                self.apply_carve_result(res, center.as_vec3());
                self.play_build_place_sfx(mat);
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Yatak (`ITEM_BED`) yerleştirme: 2m × 1m × 0.56m ahşap çerçeve + kızıl battaniye + kar/beyaz yastık
        if self.is_bed_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_BED) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let exclude = self.player_build_exclude_aabb();
            let yaw = self.build.ramp_yaw % 4;
            let mut all_undo = Vec::new();
            let mut placed_any = 0usize;
            let center_fx = ((bmin + bmax) * 0.5).as_vec3();
            let mut pending = Vec::new();

            let mut place_part = |world: &mut mirugeng_voxel::EditableMicroWorld,
                                  pmin: DVec3,
                                  pmax: DVec3,
                                  mat: u8| {
                let (res, undo) = world.place_box_extents_f64_ex(pmin, pmax, mat, exclude);
                placed_any += res.carved_voxels;
                all_undo.extend(undo);
                res
            };

            // 1) Ahşap alt çerçeve (tabandan 0.25m yüksekliğe kadar)
            let frame_top = bmin.y + vox * 4.0;
            pending.push(place_part(
                &mut self.world,
                bmin,
                DVec3::new(bmax.x, frame_top, bmax.z),
                material::WOOD,
            ));

            // 2) Kızıl battaniye (üst 3 katman, yastık tarafı hariç — tam mikro-voksel sınırı 9 * vox = 0.5625m)
            let blanket_top = bmax.y;
            let pad = vox;
            let pillow_len = vox * 9.0;
            let (bl_min, bl_max, pl_min, pl_max) = match yaw {
                0 => (
                    DVec3::new(bmin.x + pad, frame_top, bmin.z + pad),
                    DVec3::new(bmax.x - pillow_len, blanket_top, bmax.z - pad),
                    DVec3::new(bmax.x - pillow_len, frame_top, bmin.z + pad),
                    DVec3::new(bmax.x - pad, blanket_top + vox, bmax.z - pad),
                ),
                2 => (
                    DVec3::new(bmin.x + pillow_len, frame_top, bmin.z + pad),
                    DVec3::new(bmax.x - pad, blanket_top, bmax.z - pad),
                    DVec3::new(bmin.x + pad, frame_top, bmin.z + pad),
                    DVec3::new(bmin.x + pillow_len, blanket_top + vox, bmax.z - pad),
                ),
                1 => (
                    DVec3::new(bmin.x + pad, frame_top, bmin.z + pad),
                    DVec3::new(bmax.x - pad, blanket_top, bmax.z - pillow_len),
                    DVec3::new(bmin.x + pad, frame_top, bmax.z - pillow_len),
                    DVec3::new(bmax.x - pad, blanket_top + vox, bmax.z - pad),
                ),
                _ => (
                    DVec3::new(bmin.x + pad, frame_top, bmin.z + pillow_len),
                    DVec3::new(bmax.x - pad, blanket_top, bmax.z - pad),
                    DVec3::new(bmin.x + pad, frame_top, bmin.z + pad),
                    DVec3::new(bmax.x - pad, blanket_top + vox, bmin.z + pillow_len),
                ),
            };
            pending.push(place_part(&mut self.world, bl_min, bl_max, material::RED_SANDSTONE));
            pending.push(place_part(&mut self.world, pl_min, pl_max, material::SNOW));

            for res in pending {
                if res.carved_voxels > 0 {
                    self.apply_carve_result(res, center_fx);
                }
            }
            if placed_any > 0 {
                if !is_creative {
                    let _ = self.inventory.remove_item(crate::catalog::ITEM_BED, 1);
                }
                let bed_pos = (bmin + bmax) * 0.5;
                self.placed_beds.push(PlacedBed {
                    pos: bed_pos,
                    aabb_min: bmin,
                    aabb_max: DVec3::new(bmax.x, bmax.y + vox, bmax.z),
                    yaw,
                    undo_edits: all_undo.clone(),
                });
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.paint_cooldown = 0.25;
                self.build.push_discrete_undo(
                    all_undo,
                    if is_creative { None } else { Some(crate::catalog::ITEM_BED) },
                    DiscreteUndoEntity::Bed { pos: bed_pos },
                    material::WOOD,
                );
                self.play_build_place_sfx(material::WOOD);
                self.toasts.push("YATAK YERLESTIRILDI (E: UYU / DOGMA)", mirugeng_render::hud::HUD_GREEN);
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Kapı (`ITEM_DOOR`) yerleştirme: 1m × 2m × 0.1875m ahşap kapı paneli
        if self.is_door_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_DOOR) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let exclude = self.player_build_exclude_aabb();
            let yaw = self.build.ramp_yaw % 4;
            let (res, undo) = self.stamp_door_voxels(bmin, bmax, exclude);
            if res.carved_voxels > 0 {
                if !is_creative {
                    let _ = self.inventory.remove_item(crate::catalog::ITEM_DOOR, 1);
                }
                let center = (bmin + bmax) * 0.5;
                self.placed_doors.push(PlacedDoor {
                    pos: center,
                    aabb_min: bmin,
                    aabb_max: bmax,
                    yaw,
                    is_open: false,
                    undo_edits: undo.clone(),
                    open_undo_edits: Vec::new(),
                    anim_progress: 0.0,
                    anim_target: 0.0,
                    animating: false,
                });
                self.clear_flora_in_aabb(bmin, bmax);
                self.apply_carve_result(res, center.as_vec3());
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.paint_cooldown = 0.25;
                self.build.push_discrete_undo(
                    undo,
                    if is_creative { None } else { Some(crate::catalog::ITEM_DOOR) },
                    DiscreteUndoEntity::Door { pos: center },
                    material::WOOD,
                );
                self.play_build_place_sfx(material::WOOD);
                self.toasts.push("KAPI YERLESTIRILDI (E: AC/KAPAT)", mirugeng_render::hud::HUD_GREEN);
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Taş Ocak (`ITEM_FURNACE`) yerleştirme: 1m × 1m × 1m içi oyuk ateş hazneli taş ocak
        if self.is_furnace_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_FURNACE) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let base = hit_pos + hit_normal.as_dvec3() * 0.0625;
            let gx = base.x.floor();
            let gy = base.y.floor();
            let gz = base.z.floor();
            let bmin = DVec3::new(gx, gy, gz);
            let bmax = DVec3::new(gx + 1.0, gy + 1.0, gz + 1.0);
            let exclude = self.player_build_exclude_aabb();
            let yaw = self.build.ramp_yaw % 4;
            let (res_body, undo) =
                self.world
                    .place_box_extents_f64_ex(bmin, bmax, material::STONE, exclude);
            if res_body.carved_voxels > 0 {
                let mut fmin = DVec3::new(gx + 0.25, gy + 0.1875, gz + 0.25);
                let mut fmax = DVec3::new(gx + 0.75, gy + 0.75, gz + 0.75);
                match yaw {
                    0 => fmax.z = gz + 1.0,
                    1 => fmax.x = gx + 1.0,
                    2 => fmin.z = gz,
                    _ => fmin.x = gx,
                }
                let (res_cavity, _undo_cav) =
                    self.world
                        .place_box_extents_f64_ex(fmin, fmax, material::AIR, None);
                let mut emin = DVec3::new(gx + 0.25, gy + 0.125, gz + 0.25);
                let mut emax = DVec3::new(gx + 0.75, gy + 0.1875, gz + 0.75);
                match yaw {
                    0 => emax.z = gz + 0.875,
                    1 => emax.x = gx + 0.875,
                    2 => emin.z = gz + 0.125,
                    _ => emin.x = gx + 0.125,
                }
                let (res_ember, _undo_emb) =
                    self.world
                        .place_box_extents_f64_ex(emin, emax, material::CAMPFIRE_EMBER, None);
                if !is_creative {
                    let _ = self.inventory.remove_item(crate::catalog::ITEM_FURNACE, 1);
                }
                let center = (bmin + bmax) * 0.5;
                self.placed_furnaces.push(crate::furnace::PlacedFurnace::new(
                    center,
                    bmin,
                    bmax,
                    yaw,
                    undo.clone(),
                ));
                self.apply_carve_result(res_body, center.as_vec3());
                if res_cavity.carved_voxels > 0 {
                    self.apply_carve_result(res_cavity, center.as_vec3());
                }
                if res_ember.carved_voxels > 0 {
                    self.apply_carve_result(res_ember, center.as_vec3());
                }
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.paint_cooldown = 0.25;
                self.build.push_discrete_undo(
                    undo,
                    if is_creative { None } else { Some(crate::catalog::ITEM_FURNACE) },
                    DiscreteUndoEntity::Furnace { pos: center },
                    material::STONE,
                );
                self.play_build_place_sfx(material::STONE);
                self.toasts.push(
                    "TAS OCAK YERLESTIRILDI (E: KULLAN)",
                    mirugeng_render::hud::HUD_GOLD,
                );
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Sandık (`ITEM_CHEST`) yerleştirme: 1.0m x 0.75m x 0.625m demir şeritli ahşap sandık
        if self.is_chest_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_CHEST) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let exclude = self.player_build_exclude_aabb();
            let yaw = self.build.ramp_yaw % 4;
            let mut all_undo = Vec::new();
            let mut placed_any = 0usize;
            let center = (bmin + bmax) * 0.5;
            let mut pending = Vec::new();
            let mut place_part = |world: &mut mirugeng_voxel::EditableMicroWorld,
                                  pmin: DVec3,
                                  pmax: DVec3,
                                  mat: u8| {
                let (res, undo) = world.place_box_extents_f64_ex(pmin, pmax, mat, exclude);
                placed_any += res.carved_voxels;
                all_undo.extend(undo);
                res
            };
            // Ahşap gövde
            pending.push(place_part(&mut self.world, bmin, bmax, material::WOOD));
            // Kapak ayrım demir şeridi
            pending.push(place_part(
                &mut self.world,
                DVec3::new(bmin.x, bmin.y + vox * 7.0, bmin.z),
                DVec3::new(bmax.x, bmin.y + vox * 8.0, bmax.z),
                material::BASALT,
            ));
            // Ön kilit tokası
            let (lmin, lmax) = match yaw {
                0 => (
                    DVec3::new(center.x - vox, bmin.y + vox * 5.0, bmax.z - vox),
                    DVec3::new(center.x + vox, bmin.y + vox * 8.0, bmax.z),
                ),
                2 => (
                    DVec3::new(center.x - vox, bmin.y + vox * 5.0, bmin.z),
                    DVec3::new(center.x + vox, bmin.y + vox * 8.0, bmin.z + vox),
                ),
                1 => (
                    DVec3::new(bmax.x - vox, bmin.y + vox * 5.0, center.z - vox),
                    DVec3::new(bmax.x, bmin.y + vox * 8.0, center.z + vox),
                ),
                _ => (
                    DVec3::new(bmin.x, bmin.y + vox * 5.0, center.z - vox),
                    DVec3::new(bmin.x + vox, bmin.y + vox * 8.0, center.z + vox),
                ),
            };
            pending.push(place_part(&mut self.world, lmin, lmax, material::SAND));
            for res in pending {
                if res.carved_voxels > 0 {
                    self.apply_carve_result(res, center.as_vec3());
                }
            }
            if placed_any > 0 {
                if !is_creative {
                    let _ = self.inventory.remove_item(crate::catalog::ITEM_CHEST, 1);
                }
                self.placed_chests.push(crate::storage::PlacedChest::new(
                    center,
                    bmin,
                    bmax,
                    yaw,
                    all_undo.clone(),
                ));
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.paint_cooldown = 0.25;
                self.build.push_discrete_undo(
                    all_undo,
                    if is_creative { None } else { Some(crate::catalog::ITEM_CHEST) },
                    DiscreteUndoEntity::Chest { pos: center },
                    material::WOOD,
                );
                self.play_build_place_sfx(material::WOOD);
                self.toasts.push(
                    "SANDIK YERLESTIRILDI (E: AC)",
                    mirugeng_render::hud::HUD_GOLD,
                );
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Çalışma Masası (`ITEM_WORKBENCH`) yerleştirme: 1.0m x 0.875m x 0.75m ayaklı ahşap tezgah
        if self.is_workbench_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_WORKBENCH) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let exclude = self.player_build_exclude_aabb();
            let yaw = self.build.ramp_yaw % 4;
            let mut all_undo = Vec::new();
            let mut placed_any = 0usize;
            let center = (bmin + bmax) * 0.5;
            let mut pending = Vec::new();
            let mut place_part = |world: &mut mirugeng_voxel::EditableMicroWorld,
                                  pmin: DVec3,
                                  pmax: DVec3,
                                  mat: u8| {
                let (res, undo) = world.place_box_extents_f64_ex(pmin, pmax, mat, exclude);
                placed_any += res.carved_voxels;
                all_undo.extend(undo);
                res
            };
            // 4 köşe ayak
            let leg_w = vox * 2.0;
            let leg_h = bmax.y - vox * 3.0;
            for (lx, lz) in [
                (bmin.x, bmin.z),
                (bmax.x - leg_w, bmin.z),
                (bmin.x, bmax.z - leg_w),
                (bmax.x - leg_w, bmax.z - leg_w),
            ] {
                pending.push(place_part(
                    &mut self.world,
                    DVec3::new(lx, bmin.y, lz),
                    DVec3::new(lx + leg_w, leg_h, lz + leg_w),
                    material::BASALT,
                ));
            }
            // Kalın ahşap masa tablası
            pending.push(place_part(
                &mut self.world,
                DVec3::new(bmin.x, leg_h, bmin.z),
                bmax,
                material::WOOD,
            ));
            // Üst çalışma matı şeridi
            pending.push(place_part(
                &mut self.world,
                DVec3::new(bmin.x + vox * 2.0, bmax.y - vox, bmin.z + vox * 2.0),
                DVec3::new(bmax.x - vox * 2.0, bmax.y, bmax.z - vox * 2.0),
                material::RED_SANDSTONE,
            ));
            for res in pending {
                if res.carved_voxels > 0 {
                    self.apply_carve_result(res, center.as_vec3());
                }
            }
            if placed_any > 0 {
                if !is_creative {
                    let _ = self.inventory.remove_item(crate::catalog::ITEM_WORKBENCH, 1);
                }
                self.placed_workbenches
                    .push(crate::storage::PlacedWorkbench::new(
                        center,
                        bmin,
                        bmax,
                        yaw,
                        all_undo.clone(),
                    ));
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.paint_cooldown = 0.25;
                self.build.push_discrete_undo(
                    all_undo,
                    if is_creative { None } else { Some(crate::catalog::ITEM_WORKBENCH) },
                    DiscreteUndoEntity::Workbench { pos: center },
                    material::WOOD,
                );
                self.play_build_place_sfx(material::WOOD);
                self.toasts.push(
                    "CALISMA MASASI KURULDU (TAB: ATOLYE)",
                    mirugeng_render::hud::HUD_CYAN,
                );
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        // Gerçek 3B açılı odun + 3B voksel alevli Kamp Ateşi (`SPECIES_CAMPFIRE`) yerleştirme
        if self.is_campfire_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(crate::catalog::ITEM_CAMPFIRE) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let cx = (bmin.x + bmax.x) * 0.5;
            let cz = (bmin.z + bmax.z) * 0.5;
            let base_y = bmin.y;
            let cf_flame = Vec3::new(cx as f32, (base_y + 0.18) as f32, cz as f32);
            if !is_creative {
                let _ = self.inventory.remove_item(crate::catalog::ITEM_CAMPFIRE, 1);
            }
            self.placed_torches.push(PlacedTorch {
                aabb_min: bmin,
                aabb_max: bmax,
                flame_pos: cf_flame,
                undo_edits: Vec::new(),
                is_campfire: true,
            });
            self.sync_campfire_instances();
            self.debris.spawn_campfire_flame(cf_flame, Vec3::ZERO);
            self.gi_dirty = true;
            self.menu_dirty = true;
            self.clear_flora_in_aabb(bmin, bmax);
            self.build.last_placed_box = Some((bmin, bmax));
            self.build.last_paint_pos = Some((bmin + bmax) * 0.5);
            self.build.paint_cooldown = 0.22;
            self.play_build_place_sfx(material::WOOD);
            if !is_creative && self.inventory.active_stack().is_none() {
                self.apply_active_hotbar_item();
            }
            return;
        }
        // Mirugeng Ahşap Meşale yerleştirme (0.125 x 0.625 x 0.125 m, 2x10x2 mikro-voksel)
        if self.is_torch_selected() {
            let Some((hit_pos, hit_normal)) = self.raycast_break_target().map(|(p, n, _)| (p, n))
            else {
                return;
            };
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            if !is_creative && self.inventory.count_item(10) < 1 {
                self.build.paint_held = false;
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            let (bmin, bmax, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            let vox = mirugeng_voxel::MICRO_VOXEL_M as f64;
            let exclude = self.player_build_exclude_aabb();
            let wall_mounted = hit_normal.y.abs() < 0.5;
            let tilt = if wall_mounted {
                let nx = if hit_normal.x.abs() >= hit_normal.z.abs() {
                    hit_normal.x.signum() as f64 * vox
                } else {
                    0.0
                };
                let nz = if hit_normal.z.abs() > hit_normal.x.abs() {
                    hit_normal.z.signum() as f64 * vox
                } else {
                    0.0
                };
                DVec3::new(nx, 0.0, nz)
            } else {
                DVec3::ZERO
            };

            let mut all_undo = Vec::new();
            let mut placed_any = 0usize;
            let center_fx = ((bmin + bmax) * 0.5).as_vec3();

            // Helper closure-style macro via inline calls
            let mut place_part = |world: &mut mirugeng_voxel::EditableMicroWorld,
                                  pmin: DVec3,
                                  pmax: DVec3,
                                  mat: u8| {
                let (res, undo) = world.place_box_extents_f64_ex(pmin, pmax, mat, exclude);
                placed_any += res.carved_voxels;
                all_undo.extend(undo);
                res
            };

            let mut pending_results = Vec::new();

            // 1) İnce 2x2 ahşap gövde (alt yarı y=0..5, üst yarı y=5..7)
            let shaft_x0 = bmin.x + vox;
            let shaft_x1 = bmax.x - vox;
            let shaft_z0 = bmin.z + vox;
            let shaft_z1 = bmax.z - vox;

            pending_results.push(place_part(
                &mut self.world,
                DVec3::new(shaft_x0, bmin.y, shaft_z0),
                DVec3::new(shaft_x1, bmin.y + vox * 5.0, shaft_z1),
                material::WOOD,
            ));
            pending_results.push(place_part(
                &mut self.world,
                DVec3::new(shaft_x0 + tilt.x, bmin.y + vox * 5.0, shaft_z0 + tilt.z),
                DVec3::new(shaft_x1 + tilt.x, bmin.y + vox * 7.0, shaft_z1 + tilt.z),
                material::WOOD,
            ));

            // 2) Demir bilezik (y=7..8)
            pending_results.push(place_part(
                &mut self.world,
                DVec3::new(shaft_x0 + tilt.x, bmin.y + vox * 7.0, shaft_z0 + tilt.z),
                DVec3::new(shaft_x1 + tilt.x, bmin.y + vox * 8.0, shaft_z1 + tilt.z),
                material::BASALT,
            ));

            // 3) Parlayan 2x2 kor/alev başlığı (y=8..10)
            let ember_min = DVec3::new(shaft_x0 + tilt.x, bmin.y + vox * 8.0, shaft_z0 + tilt.z);
            let ember_max = DVec3::new(shaft_x1 + tilt.x, bmin.y + vox * 10.0, shaft_z1 + tilt.z);
            pending_results.push(place_part(
                &mut self.world,
                ember_min,
                ember_max,
                material::CAMPFIRE_EMBER,
            ));

            let mut combined: Option<mirugeng_voxel::editable_world::CarveResult> = None;
            for res in pending_results {
                if res.carved_voxels == 0 && res.dirty_chunks.is_empty() {
                    continue;
                }
                if let Some(acc) = combined.as_mut() {
                    acc.carved_voxels = acc.carved_voxels.saturating_add(res.carved_voxels);
                    if acc.dominant_material == 0 {
                        acc.dominant_material = res.dominant_material;
                    }
                    acc.debris_samples.extend(res.debris_samples);
                    acc.detached_voxels.extend(res.detached_voxels);
                    for (key, origin, mesh) in res.dirty_chunks {
                        if let Some(pos) = acc.dirty_chunks.iter().position(|(k, _, _)| *k == key) {
                            acc.dirty_chunks[pos] = (key, origin, mesh);
                        } else {
                            acc.dirty_chunks.push((key, origin, mesh));
                        }
                    }
                } else {
                    combined = Some(res);
                }
            }
            if let Some(combined) = combined {
                self.apply_carve_result(combined, center_fx);
            }

            if placed_any > 0 {
                if !is_creative {
                    let _ = self.inventory.remove_item(10, 1);
                }
                let flame_tip = Vec3::new(
                    ((bmin.x + bmax.x) * 0.5 + tilt.x) as f32,
                    (bmin.y + vox * 10.25) as f32,
                    ((bmin.z + bmax.z) * 0.5 + tilt.z) as f32,
                );
                let base_min = DVec3::new(shaft_x0, bmin.y, shaft_z0);
                let base_max = DVec3::new(shaft_x1, bmin.y + vox * 10.0, shaft_z1);
                let torch_min = base_min.min(base_min + tilt);
                let torch_max = base_max.max(base_max + tilt);
                self.placed_torches.push(PlacedTorch {
                    aabb_min: torch_min,
                    aabb_max: torch_max,
                    flame_pos: flame_tip,
                    undo_edits: all_undo.clone(),
                    is_campfire: false,
                });
                self.debris.spawn_torch_flame(flame_tip, Vec3::ZERO);
                self.gi_dirty = true;
                self.menu_dirty = true;
                self.build.last_placed_box = Some((bmin, bmax));
                self.build.last_paint_pos = Some((bmin + bmax) * 0.5);
                self.build.paint_cooldown = 0.22;
                self.build.push_discrete_undo(
                    all_undo,
                    if is_creative { None } else { Some(10) },
                    DiscreteUndoEntity::Torch { flame_pos: flame_tip },
                    material::CAMPFIRE_EMBER,
                );
                self.play_build_place_sfx(material::WOOD);
                if !is_creative && self.inventory.active_stack().is_none() {
                    self.apply_active_hotbar_item();
                }
            }
            return;
        }
        let (bmin, bmax) = if let Some(locked) = self.build.locked_preview.take() {
            self.build.paint_held = false;
            locked
        } else {
            let Some((hit_pos, hit_normal)) = (if self.build.ghost_mode {
                self.raycast_build_target_with_ghosts(18.0)
            } else {
                self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
            }) else {
                return;
            };
            let (mn, mx, _) = self.resolve_single_build_box(hit_pos, hit_normal);
            (mn, mx)
        };
        let use_sphere = self.build.shape == BuildShape::Sphere;
        let est_voxels = self
            .build
            .estimate_preview_voxels(bmin, bmax, use_sphere, false)
            .min(mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS + 1);
        if est_voxels > mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS {
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let center = (bmin + bmax) * 0.5;
        let mat = self.build.material();
        if self.build.ghost_mode {
            if self.build.ghost_plans.len() >= 64 {
                self.build.ghost_plans.remove(0);
            }
            self.build.ghost_plans.push(GhostBuildPlan {
                bmin,
                bmax,
                shape: self.build.shape,
                mat,
                ramp_yaw: self.build.ramp_yaw,
                ramp_inverted: self.build.ramp_inverted,
                error_flash_t: 0.0,
            });
            self.build.last_placed_box = Some((bmin, bmax));
            self.build.paint_cooldown = 0.22;
            self.audio.play(crate::audio::SoundId::UiClick);
            self.toasts.push("HAYALET PLAN EKLENDI (E: DOLDUR)", mirugeng_render::hud::HUD_CYAN);
            self.menu_dirty = true;
            return;
        }
        if !self.ensure_build_stock(est_voxels, mat) {
            return;
        }
        let exclude = self.player_build_exclude_aabb();
        let (res, undo) = match self.build.shape {
            BuildShape::Sphere => {
                let ext = (bmax - bmin).abs();
                let radius = (ext.x.max(ext.y).max(ext.z) * 0.5)
                    .max(mirugeng_voxel::MICRO_VOXEL_M as f64) as f32;
                self.world.place_sphere_f64_ex(center, radius, mat, exclude)
            }
            BuildShape::HollowBox => {
                self.world
                    .place_hollow_box_extents_f64_ex(bmin, bmax, mat, exclude)
            }
            BuildShape::Ramp => self.world.place_ramp_oriented_f64_ex(
                bmin,
                bmax,
                mat,
                self.build.ramp_yaw,
                self.build.ramp_inverted,
                exclude,
            ),
            BuildShape::Cylinder => self
                .world
                .place_cylinder_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::HollowCylinder => self
                .world
                .place_hollow_cylinder_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::Cone => self.world.place_cone_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::Box => self.world.place_box_extents_f64_ex(bmin, bmax, mat, exclude),
        };
        if res.carved_voxels > 0 {
            let voxels = res.carved_voxels as u64;
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            let undo_item_idx = if is_creative {
                None
            } else {
                let item_idx = self.build.active_item_idx();
                let stock_before = item_idx
                    .map(|idx| self.inventory.total_voxels_for_item(idx))
                    .unwrap_or(0);
                let paid = item_idx
                    .is_some_and(|idx| self.inventory.consume_voxels_from_item(idx, voxels));
                if !paid {
                    let _ = self.world.apply_undo_edits(&undo);
                    println!(
                        "[Mirugeng] Yetersiz stok: {} gerekli {} voxel / mevcut {} voxel",
                        material::tr_label(mat),
                        voxels,
                        stock_before
                    );
                    self.build.paint_held = false;
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                item_idx
            };
            self.menu_dirty = true;
            self.clear_flora_in_aabb(bmin, bmax);
            self.build.last_placed_box = Some((bmin, bmax));
            self.build.last_paint_pos = Some(center);
            self.build.paint_cooldown = 0.22;
            self.build.push_undo(undo, undo_item_idx, voxels, mat);
            self.apply_carve_result(res, center.as_vec3());
            self.play_build_place_sfx(mat);
            if !is_creative && self.inventory.active_stack().is_none() {
                self.apply_active_hotbar_item();
            }
        }
    }

    /// Nişangah ışınının çarptığı en yakın dikili meşalenin `(index, distance)` bilgisini döner.
    pub(crate) fn raycast_placed_torch(
        &self,
        eye: DVec3,
        rd: DVec3,
        max_dist: f64,
    ) -> Option<(usize, f64)> {
        if self.placed_torches.is_empty() {
            return None;
        }
        let pad = DVec3::splat(0.04);
        let mut best: Option<(usize, f64)> = None;
        for (idx, t) in self.placed_torches.iter().enumerate() {
            let bmin = t.aabb_min - pad;
            let bmax = t.aabb_max + pad;
            let mut tmin = 0.0_f64;
            let mut tmax = max_dist;
            let mut hit = true;
            for axis in 0..3 {
                let d = rd[axis];
                if d.abs() < 1e-8 {
                    if eye[axis] < bmin[axis] || eye[axis] > bmax[axis] {
                        hit = false;
                        break;
                    }
                } else {
                    let inv = 1.0 / d;
                    let mut t0 = (bmin[axis] - eye[axis]) * inv;
                    let mut t1 = (bmax[axis] - eye[axis]) * inv;
                    if t0 > t1 {
                        std::mem::swap(&mut t0, &mut t1);
                    }
                    tmin = tmin.max(t0);
                    tmax = tmax.min(t1);
                    if tmax < tmin {
                        hit = false;
                        break;
                    }
                }
            }
            if hit && best.map_or(true, |(_, bt)| tmin < bt) {
                best = Some((idx, tmin));
            }
        }
        best
    }

    /// Nişangah altındaki dikili meşaleyi parça parça oymadan tek bütün olarak kırar ve envantere verir.
    pub(crate) fn try_break_placed_torch_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_torch(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        let torch = self.placed_torches.swap_remove(idx);
        self.sync_campfire_instances();
        let res = self.world.apply_undo_edits(&torch.undo_edits);
        if res.carved_voxels > 0 {
            self.apply_carve_result(res, torch.flame_pos);
        }
        self.gi_dirty = true;
        self.gi_sync_cd = 0.0;
        self.gi_emissive_cd = 0.0;
        // Tek bütün meşale/kamp ateşi kırıldığında yere tek 1 adet item drop olarak düşer (toplayınca envantere gelir)
        let drop_pos = ((torch.aabb_min + torch.aabb_max) * 0.5).as_vec3();
        let drop_item = if torch.is_campfire {
            crate::catalog::ITEM_CAMPFIRE
        } else {
            10
        };
        self.debris
            .spawn_item_drop(drop_pos, material::CAMPFIRE_EMBER, drop_item, 1);
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    fn raycast_aabb(eye: DVec3, rd: DVec3, bmin: DVec3, bmax: DVec3, max_dist: f64) -> Option<f64> {
        let mut tmin = 0.0_f64;
        let mut tmax = max_dist;
        for axis in 0..3 {
            let d = rd[axis];
            if d.abs() < 1e-8 {
                if eye[axis] < bmin[axis] || eye[axis] > bmax[axis] {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let mut t0 = (bmin[axis] - eye[axis]) * inv;
                let mut t1 = (bmax[axis] - eye[axis]) * inv;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                tmin = tmin.max(t0);
                tmax = tmax.min(t1);
                if tmax < tmin {
                    return None;
                }
            }
        }
        Some(tmin)
    }

    pub(crate) fn raycast_placed_bed(&self, eye: DVec3, rd: DVec3, max_dist: f64) -> Option<(usize, f64)> {
        let pad = DVec3::splat(0.06);
        let mut best: Option<(usize, f64)> = None;
        for (idx, b) in self.placed_beds.iter().enumerate() {
            if let Some(t) = Self::raycast_aabb(eye, rd, b.aabb_min - pad, b.aabb_max + pad, max_dist) {
                if best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    pub(crate) fn raycast_placed_door(&self, eye: DVec3, rd: DVec3, max_dist: f64) -> Option<(usize, f64)> {
        let pad = DVec3::splat(0.08);
        let mut best: Option<(usize, f64)> = None;
        for (idx, d) in self.placed_doors.iter().enumerate() {
            let (amin, amax) = d.active_aabb();
            if let Some(t) = Self::raycast_aabb(eye, rd, amin - pad, amax + pad, max_dist) {
                if best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    pub fn is_looking_at_bed(&self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        self.raycast_placed_bed(eye, fwd.as_dvec3(), 4.5).is_some()
    }

    pub fn is_looking_at_door(&self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        self.raycast_placed_door(eye, fwd.as_dvec3(), 4.5).is_some()
    }

    /// Nişangah altındaki yatağı tek vuruşta kırıp envantere düşürür.
    pub fn try_break_placed_bed_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_bed(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        let bed = self.placed_beds.swap_remove(idx);
        if let Some(rp) = self.respawn_pos {
            let expected = bed.pos + DVec3::new(0.0, 0.7, 0.0);
            if rp.distance_squared(expected) < 1.0 {
                self.respawn_pos = None;
            }
        }
        let res = self.world.apply_undo_edits(&bed.undo_edits);
        if res.carved_voxels > 0 {
            self.apply_carve_result(res, bed.pos.as_vec3());
        }
        self.debris
            .spawn_item_drop(bed.pos.as_vec3(), material::WOOD, crate::catalog::ITEM_BED, 1);
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    /// Nişangah altındaki kapıyı tek vuruşta kırıp envantere düşürür.
    pub fn try_break_placed_door_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_door(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        let door = self.placed_doors.swap_remove(idx);
        if !door.is_open {
            let res = self.world.apply_undo_edits(&door.undo_edits);
            if res.carved_voxels > 0 {
                self.apply_carve_result(res, door.pos.as_vec3());
            }
        }
        self.debris
            .spawn_item_drop(door.pos.as_vec3(), material::WOOD, crate::catalog::ITEM_DOOR, 1);
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    pub(crate) fn raycast_placed_furnace(
        &self,
        origin: DVec3,
        dir: DVec3,
        max_dist: f64,
    ) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for (idx, f) in self.placed_furnaces.iter().enumerate() {
            if let Some(t) = Self::raycast_aabb(origin, dir, f.aabb_min, f.aabb_max, max_dist) {
                if best.is_none_or(|(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    /// Nişangah altındaki taş ocağı tek vuruşta kırar ve ocak + içindeki tüm eşyaları düşürür.
    pub fn try_break_placed_furnace_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_furnace(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        if let crate::gameplay_hud::OpenStation::Furnace(open_idx) = self.open_station {
            if open_idx == idx {
                self.close_station();
            } else if open_idx == self.placed_furnaces.len().saturating_sub(1) {
                self.open_station = crate::gameplay_hud::OpenStation::Furnace(idx);
            }
        }
        let mut furnace = self.placed_furnaces.swap_remove(idx);
        let res = self.world.apply_undo_edits(&furnace.undo_edits);
        if res.carved_voxels > 0 {
            self.apply_carve_result(res, furnace.pos.as_vec3());
        }
        let drops = furnace.drop_all_items();
        let drop_pos = furnace.pos.as_vec3();
        for (item_id, count) in drops {
            let mat = crate::inventory::material_for_item(item_id);
            self.debris.spawn_item_drop(drop_pos, mat, item_id, count);
        }
        self.audio.play(crate::audio::SoundId::HitStone);
        self.menu_dirty = true;
        true
    }

    pub(crate) fn raycast_placed_chest(
        &self,
        origin: DVec3,
        dir: DVec3,
        max_dist: f64,
    ) -> Option<(usize, f64)> {
        let pad = DVec3::splat(0.05);
        let mut best: Option<(usize, f64)> = None;
        for (idx, c) in self.placed_chests.iter().enumerate() {
            if let Some(t) = Self::raycast_aabb(origin, dir, c.aabb_min - pad, c.aabb_max + pad, max_dist) {
                if best.is_none_or(|(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    pub(crate) fn raycast_placed_workbench(
        &self,
        origin: DVec3,
        dir: DVec3,
        max_dist: f64,
    ) -> Option<(usize, f64)> {
        let pad = DVec3::splat(0.05);
        let mut best: Option<(usize, f64)> = None;
        for (idx, w) in self.placed_workbenches.iter().enumerate() {
            if let Some(t) = Self::raycast_aabb(origin, dir, w.aabb_min - pad, w.aabb_max + pad, max_dist) {
                if best.is_none_or(|(_, bt)| t < bt) {
                    best = Some((idx, t));
                }
            }
        }
        best
    }

    /// Nişangah altındaki sandığı kırar; sandığı ve içindeki TÜM eşyaları kayıpsız envantere/yere verir.
    pub fn try_break_placed_chest_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_chest(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        if let crate::gameplay_hud::OpenStation::Chest(open_idx) = self.open_station {
            if open_idx == idx {
                self.close_station();
            } else if open_idx == self.placed_chests.len().saturating_sub(1) {
                self.open_station = crate::gameplay_hud::OpenStation::Chest(idx);
            }
        }
        let mut chest = self.placed_chests.swap_remove(idx);
        let res = self.world.apply_undo_edits(&chest.undo_edits);
        if res.carved_voxels > 0 {
            self.apply_carve_result(res, chest.pos.as_vec3());
        }
        let drop_pos = chest.pos.as_vec3();
        let mut items = chest.drop_all_items();
        items.push(crate::inventory::ItemStack::new(crate::catalog::ITEM_CHEST, 1));
        for st in items {
            if let Some(left) = self.inventory.add_stack(st) {
                let mat = crate::inventory::material_for_item(left.item);
                self.debris.spawn_item_drop_with_durability(
                    drop_pos,
                    None,
                    mat,
                    left.item,
                    left.count,
                    0.45,
                    left.durability,
                );
            }
        }
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    /// Nişangah altındaki çalışma masasını kırar ve yere düşürür.
    pub fn try_break_placed_workbench_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_workbench(eye, fwd.as_dvec3(), 6.5) else {
            return false;
        };
        let wb = self.placed_workbenches.swap_remove(idx);
        let res = self.world.apply_undo_edits(&wb.undo_edits);
        if res.carved_voxels > 0 {
            self.apply_carve_result(res, wb.pos.as_vec3());
        }
        self.debris.spawn_item_drop(
            wb.pos.as_vec3(),
            material::WOOD,
            crate::catalog::ITEM_WORKBENCH,
            1,
        );
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    /// `E` tuşu: Nişangah altındaki taş ocak panelini açar (3-slot modal UI).
    pub fn try_interact_furnace_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_furnace(eye, fwd.as_dvec3(), 4.5) else {
            return false;
        };
        self.open_station_panel(crate::gameplay_hud::OpenStation::Furnace(idx));
        true
    }

    /// `E` tuşu: Nişangah altındaki sandık panelini açar (27-slot modal UI).
    pub fn try_interact_chest_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_chest(eye, fwd.as_dvec3(), 4.5) else {
            return false;
        };
        self.open_station_panel(crate::gameplay_hud::OpenStation::Chest(idx));
        true
    }

    /// `E` veya sol tık: yakındaki ekini hasat eder (olgun: lif/taçyaprağı + 2 tohum; ham: 1 tohum).
    pub fn try_interact_crop_under_crosshair(&mut self, require_mature: bool) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let target_pt = eye + fwd.as_dvec3() * 2.2;
        let hit_idx = self
            .raycast_break_target_with_reach(4.0)
            .and_then(|(p, _, _)| crate::storage::find_nearest_crop(&self.planted_crops, p, 0.9))
            .or_else(|| crate::storage::find_nearest_crop(&self.planted_crops, target_pt, 1.8))
            .or_else(|| {
                crate::storage::find_nearest_crop(&self.planted_crops, self.player.feet_pos, 2.2)
            });
        let Some(idx) = hit_idx else {
            return false;
        };
        if require_mature && !self.planted_crops[idx].is_mature() {
            return false;
        }
        let crop = self.planted_crops.swap_remove(idx);
        let drops = crop.harvest_drops();
        let drop_pos = crop.pos.as_vec3() + Vec3::Y * 0.25;
        let mut msg_parts = Vec::new();
        for (item_id, count) in drops {
            let left = self.inventory.add_item(item_id, count);
            let got = count.saturating_sub(left);
            if got > 0 {
                let nm = crate::catalog::CATALOG_ITEMS
                    .get(item_id)
                    .map(|e| e.short)
                    .unwrap_or("ESYA");
                msg_parts.push(format!("+{got} {nm}"));
            }
            if left > 0 {
                let mat = crate::inventory::material_for_item(item_id);
                self.debris.spawn_item_drop(drop_pos, mat, item_id, left);
            }
        }
        if !msg_parts.is_empty() {
            self.toasts.push(
                format!("HASAT: {}", msg_parts.join(" ")),
                mirugeng_render::hud::HUD_GREEN,
            );
        }
        self.sync_planted_crop_instances();
        self.audio.play(crate::audio::SoundId::ItemPickup);
        self.menu_dirty = true;
        true
    }

    /// Sağ tık (`ITEM_SEEDS`): toprak/çimen yüzeyine büyüyebilir ekin eker.
    pub fn try_plant_seed_at_crosshair(&mut self) -> bool {
        let Some(st) = self.inventory.active_stack() else {
            return false;
        };
        if st.item != crate::catalog::ITEM_SEEDS {
            return false;
        }
        let Some((hit_pos, hit_normal, _)) = self.raycast_break_target() else {
            return true;
        };
        if hit_normal.y < 0.5 {
            self.toasts
                .push("EKIN ICIN DUZ TOPRAK GEREK", mirugeng_render::hud::HUD_RED);
            return true;
        }
        let sample = hit_pos - hit_normal.as_dvec3() * 0.03;
        let vx = (sample.x / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
        let vy = (sample.y / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
        let vz = (sample.z / mirugeng_voxel::MICRO_VOXEL_M as f64).floor() as i32;
        let mat = self.world.get_voxel(vx, vy, vz);
        if !matches!(mat, material::DIRT | material::GRASS) {
            self.toasts
                .push("SADECE TOPRAK/CIMENE EKILIR", mirugeng_render::hud::HUD_RED);
            return true;
        }
        if crate::storage::find_nearest_crop(&self.planted_crops, hit_pos, 0.45).is_some() {
            self.toasts
                .push("BURADA ZATEN EKIN VAR", mirugeng_render::hud::HUD_GOLD);
            return true;
        }
        if self.planted_crops.len() >= 4000 {
            self.toasts
                .push("EKIN SINIRI DOLDU", mirugeng_render::hud::HUD_RED);
            return true;
        }
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if !is_creative && !self.inventory.remove_item(crate::catalog::ITEM_SEEDS, 1) {
            return true;
        }
        let h = ((vx.wrapping_mul(73856093)) ^ (vz.wrapping_mul(19349663))) as u32;
        let kind = if (h & 1) == 0 {
            crate::storage::CROP_KIND_FIBER
        } else {
            crate::storage::CROP_KIND_PETAL
        };
        self.planted_crops
            .push(crate::storage::PlantedCrop::new(hit_pos, kind));
        self.sync_planted_crop_instances();
        let kind_lbl = if kind == crate::storage::CROP_KIND_PETAL {
            "CICEK"
        } else {
            "LIF"
        };
        self.toasts.push(
            format!("TOHUM EKILDI ({kind_lbl})"),
            mirugeng_render::hud::HUD_GREEN,
        );
        self.audio.play(crate::audio::SoundId::HitDirt);
        if !is_creative && self.inventory.active_stack().is_none() {
            self.apply_active_hotbar_item();
        }
        self.menu_dirty = true;
        true
    }

    /// Sağ tık (`ITEM_BANDAGE`): +25 HP yeniler ve 1 bandaj tüketir.
    pub fn try_use_bandage(&mut self) -> bool {
        let Some(st) = self.inventory.active_stack() else {
            return false;
        };
        if !crate::inventory::is_bandage_item(st.item) {
            return false;
        }
        if self.vitals.health >= 99.9 {
            self.toasts
                .push("CAN ZATEN DOLU", mirugeng_render::hud::HUD_GOLD);
            self.audio.play(crate::audio::SoundId::UiClick);
            return true;
        }
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if !is_creative && !self.inventory.remove_item(crate::catalog::ITEM_BANDAGE, 1) {
            return true;
        }
        self.vitals.health =
            (self.vitals.health + crate::inventory::BANDAGE_HEAL_HP).min(100.0);
        self.toasts.push(
            format!("+{} CAN (BANDAJ)", crate::inventory::BANDAGE_HEAL_HP.round() as i32),
            mirugeng_render::hud::HUD_GREEN,
        );
        self.audio.play(crate::audio::SoundId::ItemPickup);
        if !is_creative && self.inventory.active_stack().is_none() {
            self.apply_active_hotbar_item();
        }
        self.menu_dirty = true;
        true
    }

    /// Sağ tık: aktif zırh/giyilebilir eşyayı doğrudan ilgili zırh slotuna giyer (eski `ITEM_LEATHER_VEST` dahil).
    pub fn try_toggle_leather_vest(&mut self) -> bool {
        let slot_idx = self.inventory.active_slot.min(crate::inventory::INV_HOTBAR_SLOTS - 1);
        let Some(st) = self.inventory.active_stack() else {
            return false;
        };
        if crate::catalog::armor_info_for_item(st.item).is_none() {
            return false;
        }
        let item_name = crate::catalog::CATALOG_ITEMS[st.item.min(crate::catalog::CATALOG_ITEMS.len() - 1)].name;
        if let Some((_, _)) = self.inventory.equip_armor_from_slot(slot_idx) {
            let stats = self.inventory.armor_stats(self.leather_vest_equipped);
            self.toasts.push(
                format!(
                    "{item_name}: GIYILDI (ZIRH %{} / +{}C)",
                    (stats.damage_reduction * 100.0).round() as i32,
                    stats.cold_insulation_c
                ),
                mirugeng_render::hud::HUD_GREEN,
            );
            self.audio.play(crate::audio::SoundId::UiClick);
            self.menu_dirty = true;
            return true;
        }
        false
    }

    pub(crate) fn sync_planted_crop_instances(&mut self) {
        self.debris.write_flora_instances(&mut self.flora_lists);
        append_planted_crop_instances_to(&self.planted_crops, &mut self.flora_lists);
        if let Some(state) = self.render.as_mut() {
            state
                .pipeline
                .update_dynamic_flora_instances(&self.flora_lists);
        }
    }

    pub(crate) fn open_station_panel(&mut self, station: crate::gameplay_hud::OpenStation) {
        self.open_station = station;
        self.station_hover = None;
        self.pressed_keys.clear();
        self.right_mouse_looking = false;
        self.bow_drawing = false;
        self.bow_draw_secs = 0.0;
        self.stop_hold_mining();
        self.build.paint_held = false;
        self.build.last_paint_pos = None;
        self.set_cursor_lock(false);
        self.audio.play(crate::audio::SoundId::UiClick);
        self.menu_dirty = true;
    }

    pub(crate) fn close_station(&mut self) {
        if self.open_station.is_open() {
            self.open_station = crate::gameplay_hud::OpenStation::None;
            self.station_hover = None;
            self.menu_dirty = true;
        }
    }

    pub(crate) fn station_still_valid(&self) -> bool {
        let feet = self.player.feet_pos;
        match self.open_station {
            crate::gameplay_hud::OpenStation::None => false,
            crate::gameplay_hud::OpenStation::Furnace(idx) => self
                .placed_furnaces
                .get(idx)
                .is_some_and(|f| f.pos.distance(feet) <= 6.0),
            crate::gameplay_hud::OpenStation::Chest(idx) => self
                .placed_chests
                .get(idx)
                .is_some_and(|c| c.pos.distance(feet) <= 6.0),
        }
    }

    pub(crate) fn update_station_hover(&mut self, ext_w: u32, ext_h: u32) {
        let hit = match self.open_station {
            crate::gameplay_hud::OpenStation::None => None,
            crate::gameplay_hud::OpenStation::Furnace(_) => {
                crate::gameplay_hud::hit_test_furnace_panel(
                    self.cursor_pos.0,
                    self.cursor_pos.1,
                    ext_w as f32,
                    ext_h as f32,
                )
            }
            crate::gameplay_hud::OpenStation::Chest(_) => {
                crate::gameplay_hud::hit_test_chest_panel(
                    self.cursor_pos.0,
                    self.cursor_pos.1,
                    ext_w as f32,
                    ext_h as f32,
                )
            }
        };
        if hit != self.station_hover {
            self.station_hover = hit;
            self.menu_dirty = true;
        }
    }

    pub(crate) fn handle_station_click(&mut self, ext_w: u32, ext_h: u32, _shift_held: bool) {
        use crate::gameplay_hud::{OpenStation, StationSlotHit};
        match self.open_station {
            OpenStation::None => {}
            OpenStation::Furnace(idx) => {
                if idx >= self.placed_furnaces.len() {
                    self.close_station();
                    self.set_cursor_lock(true);
                    return;
                }
                let Some(hit) = crate::gameplay_hud::hit_test_furnace_panel(
                    self.cursor_pos.0,
                    self.cursor_pos.1,
                    ext_w as f32,
                    ext_h as f32,
                ) else {
                    return;
                };
                match hit {
                    StationSlotHit::CloseButton => {
                        self.close_station();
                        self.set_cursor_lock(true);
                        self.audio.play(crate::audio::SoundId::UiClick);
                    }
                    StationSlotHit::FurnaceOutput => {
                        let f = &mut self.placed_furnaces[idx];
                        if let Some((out_id, out_cnt)) = f.take_output() {
                            let left = self.inventory.add_item(out_id, out_cnt);
                            if left > 0 {
                                // Geri koy ki sıfır eşya kaybı olsun.
                                f.output_item = Some(out_id);
                                f.output_count = left;
                                self.toasts
                                    .push("ENVANTER DOLU", mirugeng_render::hud::HUD_RED);
                            } else {
                                self.audio.play(crate::audio::SoundId::ItemPickup);
                            }
                            self.menu_dirty = true;
                        }
                    }
                    StationSlotHit::FurnaceInput => {
                        let f = &mut self.placed_furnaces[idx];
                        if let Some(in_id) = f.input_item {
                            if f.input_count > 0 {
                                let cnt = f.input_count;
                                let left = self.inventory.add_item(in_id, cnt);
                                f.input_count = left;
                                if left == 0 {
                                    f.input_item = None;
                                    f.cook_progress = 0.0;
                                }
                                self.audio.play(crate::audio::SoundId::UiClick);
                                self.menu_dirty = true;
                            }
                        }
                    }
                    StationSlotHit::FurnaceFuel => {
                        let f = &mut self.placed_furnaces[idx];
                        if let Some(fuel_id) = f.fuel_item {
                            if f.fuel_count > 0 {
                                let cnt = f.fuel_count;
                                let left = self.inventory.add_item(fuel_id, cnt);
                                f.fuel_count = left;
                                if left == 0 {
                                    f.fuel_item = None;
                                }
                                self.audio.play(crate::audio::SoundId::UiClick);
                                self.menu_dirty = true;
                            }
                        }
                    }
                    StationSlotHit::InvSlot(i) => {
                        let Some(st) = self.inventory.slots.get(i).copied().flatten() else {
                            return;
                        };
                        let f = &mut self.placed_furnaces[idx];
                        let mut loaded = if f.can_load_input(st.item)
                            && st.item != crate::furnace::ITEM_WOOD_BLOCK
                        {
                            f.load_input(st.item, st.count)
                        } else if f.can_load_fuel(st.item) {
                            f.load_fuel(st.item, st.count)
                        } else {
                            0
                        };
                        if loaded == 0 && f.can_load_input(st.item) {
                            loaded = f.load_input(st.item, st.count);
                        }
                        if loaded == 0 && f.can_load_fuel(st.item) {
                            loaded = f.load_fuel(st.item, st.count);
                        }
                        if loaded > 0 {
                            let rem = st.count.saturating_sub(loaded);
                            self.inventory.slots[i] = (rem > 0).then_some(
                                crate::inventory::ItemStack {
                                    item: st.item,
                                    count: rem,
                                    durability: st.durability,
                                },
                            );
                            if i == self.inventory.active_slot && rem == 0 {
                                self.apply_active_hotbar_item();
                            }
                            self.audio.play(crate::audio::SoundId::UiClick);
                            self.menu_dirty = true;
                        }
                    }
                    StationSlotHit::ChestSlot(_) => {}
                }
            }
            OpenStation::Chest(idx) => {
                if idx >= self.placed_chests.len() {
                    self.close_station();
                    self.set_cursor_lock(true);
                    return;
                }
                let Some(hit) = crate::gameplay_hud::hit_test_chest_panel(
                    self.cursor_pos.0,
                    self.cursor_pos.1,
                    ext_w as f32,
                    ext_h as f32,
                ) else {
                    return;
                };
                match hit {
                    StationSlotHit::CloseButton => {
                        self.close_station();
                        self.set_cursor_lock(true);
                        self.audio.play(crate::audio::SoundId::UiClick);
                    }
                    StationSlotHit::ChestSlot(c) => {
                        if self.placed_chests[idx]
                            .shift_transfer_from_chest(c, &mut self.inventory)
                        {
                            self.audio.play(crate::audio::SoundId::ItemPickup);
                            self.menu_dirty = true;
                        }
                    }
                    StationSlotHit::InvSlot(i) => {
                        if self.placed_chests[idx]
                            .shift_transfer_to_chest(&mut self.inventory, i)
                        {
                            if i == self.inventory.active_slot
                                && self.inventory.slots[i].is_none()
                            {
                                self.apply_active_hotbar_item();
                            }
                            self.audio.play(crate::audio::SoundId::UiClick);
                            self.menu_dirty = true;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// `E` tuşu: Nişangah altındaki yatakla etkileşir (doğma noktası ayarlar, geceyse sabaha atlar, can/enerji yeniler).
    pub fn try_interact_bed_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_bed(eye, fwd.as_dvec3(), 4.5) else {
            return false;
        };
        let bed_pos = self.placed_beds[idx].pos;
        self.respawn_pos = Some(bed_pos + DVec3::new(0.0, 0.7, 0.0));
        self.vitals.health = 100.0;
        self.vitals.energy = 100.0;
        let is_night = self.sun_angle < 0.0 || self.sun_angle > std::f32::consts::PI;
        if is_night {
            self.sun_angle = 0.26; // sabah
            self.vitals.day_count = self.vitals.day_count.saturating_add(1);
            self.toasts.push(
                "GUNAYDIN! DOGMA NOKTASI KAYDEDILDI",
                mirugeng_render::hud::HUD_GOLD,
            );
        } else {
            self.toasts.push(
                "DOGMA NOKTASI KAYDEDILDI",
                mirugeng_render::hud::HUD_GREEN,
            );
        }
        self.audio.play(crate::audio::SoundId::UiClick);
        self.menu_dirty = true;
        true
    }

    /// `E` tuşu: Nişangah altındaki kapıyı açar/kapatır (vokselleri kaldırır veya geri koyar).
    pub fn try_interact_door_under_crosshair(&mut self) -> bool {
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((idx, _)) = self.raycast_placed_door(eye, fwd.as_dvec3(), 4.5) else {
            return false;
        };
        let (bmin, bmax, was_open, pos) = {
            let d = &self.placed_doors[idx];
            (d.aabb_min, d.aabb_max, d.is_open, d.pos)
        };
        if !was_open {
            // Aç: kapalı kapı paneli voksellerini kaldır ve 90° açılma animasyonunu başlat
            let edits = self.placed_doors[idx].undo_edits.clone();
            let res = self.world.apply_undo_edits(&edits);
            if res.carved_voxels > 0 {
                self.apply_carve_result(res, pos.as_vec3());
            }
            self.placed_doors[idx].is_open = true;
            self.placed_doors[idx].anim_target = 1.0;
            self.placed_doors[idx].animating = true;
            self.toasts.push("KAPI ACILDI", mirugeng_render::hud::HUD_CYAN);
        } else {
            // Kapat: oyuncu kapı eşiğindeyse kapatmayı engelle (boşluk/desync önlenir)
            if let Some((ex_min, ex_max)) = self.player_build_exclude_aabb() {
                let overlaps_player = bmin.x < ex_max.x
                    && bmax.x > ex_min.x
                    && bmin.y < ex_max.y
                    && bmax.y > ex_min.y
                    && bmin.z < ex_max.z
                    && bmax.z > ex_min.z;
                if overlaps_player {
                    self.toasts.push("KAPIDAN CEKIL", mirugeng_render::hud::HUD_GOLD);
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return true;
                }
            }
            // Kapat: açık kapı voksellerini kaldır ve kapanma animasyonunu başlat
            let open_edits = self.placed_doors[idx].open_undo_edits.clone();
            if !open_edits.is_empty() {
                let res = self.world.apply_undo_edits(&open_edits);
                if res.carved_voxels > 0 {
                    self.apply_carve_result(res, pos.as_vec3());
                }
                self.placed_doors[idx].open_undo_edits.clear();
            }
            self.placed_doors[idx].is_open = false;
            self.placed_doors[idx].anim_target = 0.0;
            self.placed_doors[idx].animating = true;
            self.toasts.push("KAPI KAPANDI", mirugeng_render::hud::HUD_CYAN);
        }
        self.audio.play(crate::audio::SoundId::HitWood);
        self.menu_dirty = true;
        true
    }

    fn play_build_place_sfx(&mut self, mat: u8) {
        self.audio.play(crate::audio::SoundId::BlockPlace);
        let sfx = if matches!(
            mat,
            material::STONE | material::BASALT | material::RED_SANDSTONE | material::PACKED_ICE
        ) {
            crate::audio::SoundId::HitStone
        } else if matches!(mat, material::WOOD) {
            crate::audio::SoundId::HitWood
        } else {
            crate::audio::SoundId::HitDirt
        };
        self.audio.play(sfx);
    }

    /// Sağ tık #2: başlangıç çapasından mevcut nişan hedefine kadar olan hacmi inşa eder.
    pub(crate) fn perform_build_drag_click(&mut self) {
        if self.build.drag_start.is_none() {
            return;
        }
        if !self.build.eraser_mode && self.is_discrete_station_selected() {
            self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            self.build.drag_extra_y = 0;
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let hit = if self.build.ghost_mode {
            self.raycast_build_target_with_ghosts(18.0)
        } else {
            self.raycast_break_target_with_reach(18.0).map(|(p, n, _)| (p, n))
        };
        let eye = self.player.eye_position_f64();
        let (fwd, _, _) = self.player.basis();
        let Some((bmin, bmax, _)) = self.resolve_build_box(eye, fwd, hit) else {
            self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            self.build.drag_extra_y = 0;
            return;
        };
        let use_sphere = self.build.shape == BuildShape::Sphere;
        let est_voxels = self
            .build
            .estimate_preview_voxels(bmin, bmax, use_sphere, true)
            .min(mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS + 1);
        if est_voxels > mirugeng_voxel::EditableMicroWorld::MAX_BUILD_VOXELS {
            self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
            self.build.drag_start_normal = None;
            self.build.drag_extra_y = 0;
            self.audio.play(crate::audio::SoundId::UiClick);
            return;
        }
        let center = (bmin + bmax) * 0.5;
        let mat = self.build.material();
        self.build.drag_start = None;
        self.build.drag_nudge = DVec3::ZERO;
        self.build.drag_start_normal = None;
        self.build.drag_extra_y = 0;
        if self.build.eraser_mode {
            let (res, undo) = self
                .world
                .place_box_extents_f64_ex(bmin, bmax, material::AIR, None);
            if res.carved_voxels > 0 {
                let mut rmat = material::STONE;
                let mut removed = 0usize;
                for &(_, _, _, old_mat) in &undo {
                    if old_mat != material::AIR {
                        rmat = old_mat;
                        removed += 1;
                    }
                }
                if self.game_mode == crate::chat::GameMode::Survival && removed > 0 {
                    self.grant_break_drops(rmat, removed);
                }
                self.build.push_undo(undo, None, removed as u64, rmat);
                self.apply_carve_result(res, center.as_vec3());
                self.spawn_box_particles(bmin, bmax, rmat, 24);
                self.swing_anim_t = 0.001;
                self.audio.play(crate::audio::SoundId::BlockBreak);
                self.build.paint_cooldown = 0.20;
                self.menu_dirty = true;
            }
            return;
        }
        if self.build.ghost_mode {
            if self.build.ghost_plans.len() >= 64 {
                self.build.ghost_plans.remove(0);
            }
            self.build.ghost_plans.push(GhostBuildPlan {
                bmin,
                bmax,
                shape: self.build.shape,
                mat,
                ramp_yaw: self.build.ramp_yaw,
                ramp_inverted: self.build.ramp_inverted,
                error_flash_t: 0.0,
            });
            self.build.last_placed_box = Some((bmin, bmax));
            self.build.paint_cooldown = 0.22;
            self.audio.play(crate::audio::SoundId::UiClick);
            self.toasts.push("HAYALET PLAN EKLENDI (E: DOLDUR)", mirugeng_render::hud::HUD_CYAN);
            self.menu_dirty = true;
            return;
        }
        if !self.ensure_build_stock(est_voxels, mat) {
            return;
        }
        // Oyuncunun kendi kapsülüne denk gelen voxeller atlanır (duvarın içine sıkışma 0).
        let exclude = self.player_build_exclude_aabb();
        let (res, undo) = match self.build.shape {
            BuildShape::Sphere => {
                let ext = (bmax - bmin).abs();
                let radius = (ext.x.max(ext.y).max(ext.z) * 0.5)
                    .max(mirugeng_voxel::MICRO_VOXEL_M as f64) as f32;
                self.world.place_sphere_f64_ex(center, radius, mat, exclude)
            }
            BuildShape::HollowBox => {
                self.world
                    .place_hollow_box_extents_f64_ex(bmin, bmax, mat, exclude)
            }
            BuildShape::Ramp => self.world.place_ramp_oriented_f64_ex(
                bmin,
                bmax,
                mat,
                self.build.ramp_yaw,
                self.build.ramp_inverted,
                exclude,
            ),
            BuildShape::Cylinder => self
                .world
                .place_cylinder_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::HollowCylinder => self
                .world
                .place_hollow_cylinder_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::Cone => self.world.place_cone_f64_ex(bmin, bmax, mat, exclude),
            BuildShape::Box => self.world.place_box_extents_f64_ex(bmin, bmax, mat, exclude),
        };
        if res.carved_voxels > 0 {
            let voxels = res.carved_voxels as u64;
            let is_creative = self.game_mode == crate::chat::GameMode::Creative;
            let undo_item_idx = if is_creative {
                None
            } else {
                let item_idx = self.build.active_item_idx();
                let stock_before = item_idx
                    .map(|idx| self.inventory.total_voxels_for_item(idx))
                    .unwrap_or(0);
                let paid = item_idx
                    .is_some_and(|idx| self.inventory.consume_voxels_from_item(idx, voxels));
                if !paid {
                    let _ = self.world.apply_undo_edits(&undo);
                    println!(
                        "[Mirugeng] Yetersiz stok: {} gerekli {} voxel / mevcut {} voxel",
                        material::tr_label(mat),
                        voxels,
                        stock_before
                    );
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                item_idx
            };
            self.menu_dirty = true;
            self.clear_flora_in_aabb(bmin, bmax);
            self.build.last_placed_box = Some((bmin, bmax));
            self.build.push_undo(undo, undo_item_idx, voxels, mat);
            self.apply_carve_result(res, center.as_vec3());
            self.play_build_place_sfx(mat);
            if !is_creative && self.inventory.active_stack().is_none() {
                self.apply_active_hotbar_item();
            }
        }
    }

    /// İnşa modu `U` (Geri Al): Son yerleştirilen blok/duvar hamlesini tek tıkla geri alır.
    pub(crate) fn perform_build_undo(&mut self) {
        let Some(entry) = self.build.undo_stack.pop() else {
            return;
        };
        if let Some(ref entity) = entry.discrete_entity {
            match *entity {
                DiscreteUndoEntity::Bed { pos } => {
                    let Some(idx) = self
                        .placed_beds
                        .iter()
                        .position(|b| b.pos.distance_squared(pos) < 0.01)
                    else {
                        return;
                    };
                    let bed = self.placed_beds.swap_remove(idx);
                    if let Some(rp) = self.respawn_pos {
                        let expected = bed.pos + DVec3::new(0.0, 0.7, 0.0);
                        if rp.distance_squared(expected) < 1.0 {
                            self.respawn_pos = None;
                        }
                    }
                    let res = self.world.apply_undo_edits(&bed.undo_edits);
                    if res.carved_voxels > 0 {
                        self.apply_carve_result(res, bed.pos.as_vec3());
                    }
                    if let Some(item_idx) = entry.item_idx {
                        let left = self.inventory.add_item(item_idx, 1);
                        if left > 0 {
                            let mat = crate::inventory::material_for_item(item_idx);
                            self.debris
                                .spawn_item_drop(bed.pos.as_vec3(), mat, item_idx, left);
                        }
                        self.menu_dirty = true;
                        self.apply_active_hotbar_item();
                    }
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                DiscreteUndoEntity::Door { pos } => {
                    let Some(idx) = self
                        .placed_doors
                        .iter()
                        .position(|d| d.pos.distance_squared(pos) < 0.01)
                    else {
                        return;
                    };
                    let door = self.placed_doors.swap_remove(idx);
                    if !door.is_open {
                        let res = self.world.apply_undo_edits(&door.undo_edits);
                        if res.carved_voxels > 0 {
                            self.apply_carve_result(res, door.pos.as_vec3());
                        }
                    }
                    if let Some(item_idx) = entry.item_idx {
                        let left = self.inventory.add_item(item_idx, 1);
                        if left > 0 {
                            let mat = crate::inventory::material_for_item(item_idx);
                            self.debris
                                .spawn_item_drop(door.pos.as_vec3(), mat, item_idx, left);
                        }
                        self.menu_dirty = true;
                        self.apply_active_hotbar_item();
                    }
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                DiscreteUndoEntity::Torch { flame_pos } => {
                    let Some(idx) = self
                        .placed_torches
                        .iter()
                        .position(|t| !t.is_campfire && t.flame_pos.distance_squared(flame_pos) < 0.01)
                    else {
                        return;
                    };
                    let torch = self.placed_torches.swap_remove(idx);
                    self.sync_campfire_instances();
                    let res = self.world.apply_undo_edits(&torch.undo_edits);
                    if res.carved_voxels > 0 {
                        self.apply_carve_result(res, torch.flame_pos);
                    }
                    self.gi_dirty = true;
                    self.gi_sync_cd = 0.0;
                    self.gi_emissive_cd = 0.0;
                    if let Some(item_idx) = entry.item_idx {
                        let left = self.inventory.add_item(item_idx, 1);
                        if left > 0 {
                            let mat = crate::inventory::material_for_item(item_idx);
                            self.debris
                                .spawn_item_drop(torch.flame_pos, mat, item_idx, left);
                        }
                        self.menu_dirty = true;
                        self.apply_active_hotbar_item();
                    }
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                DiscreteUndoEntity::Furnace { pos } => {
                    let Some(idx) = self
                        .placed_furnaces
                        .iter()
                        .position(|f| f.pos.distance_squared(pos) < 0.01)
                    else {
                        return;
                    };
                    if let crate::gameplay_hud::OpenStation::Furnace(open_idx) = self.open_station {
                        if open_idx == idx {
                            self.close_station();
                        } else if open_idx == self.placed_furnaces.len().saturating_sub(1) {
                            self.open_station = crate::gameplay_hud::OpenStation::Furnace(idx);
                        }
                    }
                    let mut furnace = self.placed_furnaces.swap_remove(idx);
                    let res = self.world.apply_undo_edits(&furnace.undo_edits);
                    if res.carved_voxels > 0 {
                        self.apply_carve_result(res, furnace.pos.as_vec3());
                    }
                    for (item_id, count) in furnace.drop_all_items() {
                        if item_id == crate::catalog::ITEM_FURNACE && entry.item_idx.is_none() {
                            continue;
                        }
                        let left = self.inventory.add_item(item_id, count);
                        if left > 0 {
                            let mat = crate::inventory::material_for_item(item_id);
                            self.debris
                                .spawn_item_drop(furnace.pos.as_vec3(), mat, item_id, left);
                        }
                    }
                    self.menu_dirty = true;
                    self.apply_active_hotbar_item();
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                DiscreteUndoEntity::Chest { pos } => {
                    let Some(idx) = self
                        .placed_chests
                        .iter()
                        .position(|c| c.pos.distance_squared(pos) < 0.01)
                    else {
                        return;
                    };
                    if let crate::gameplay_hud::OpenStation::Chest(open_idx) = self.open_station {
                        if open_idx == idx {
                            self.close_station();
                        } else if open_idx == self.placed_chests.len().saturating_sub(1) {
                            self.open_station = crate::gameplay_hud::OpenStation::Chest(idx);
                        }
                    }
                    let mut chest = self.placed_chests.swap_remove(idx);
                    let res = self.world.apply_undo_edits(&chest.undo_edits);
                    if res.carved_voxels > 0 {
                        self.apply_carve_result(res, chest.pos.as_vec3());
                    }
                    let mut items = chest.drop_all_items();
                    if let Some(item_idx) = entry.item_idx {
                        items.push(crate::inventory::ItemStack::new(item_idx, 1));
                    }
                    for st in items {
                        if let Some(left) = self.inventory.add_stack(st) {
                            let mat = crate::inventory::material_for_item(left.item);
                            self.debris.spawn_item_drop_with_durability(
                                chest.pos.as_vec3(),
                                None,
                                mat,
                                left.item,
                                left.count,
                                0.45,
                                left.durability,
                            );
                        }
                    }
                    self.menu_dirty = true;
                    self.apply_active_hotbar_item();
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
                DiscreteUndoEntity::Workbench { pos } => {
                    let Some(idx) = self
                        .placed_workbenches
                        .iter()
                        .position(|w| w.pos.distance_squared(pos) < 0.01)
                    else {
                        return;
                    };
                    let wb = self.placed_workbenches.swap_remove(idx);
                    let res = self.world.apply_undo_edits(&wb.undo_edits);
                    if res.carved_voxels > 0 {
                        self.apply_carve_result(res, wb.pos.as_vec3());
                    }
                    if let Some(item_idx) = entry.item_idx {
                        let left = self.inventory.add_item(item_idx, 1);
                        if left > 0 {
                            let mat = crate::inventory::material_for_item(item_idx);
                            self.debris
                                .spawn_item_drop(wb.pos.as_vec3(), mat, item_idx, left);
                        }
                    }
                    self.menu_dirty = true;
                    self.apply_active_hotbar_item();
                    self.audio.play(crate::audio::SoundId::UiClick);
                    return;
                }
            }
        }
        let res = self.world.apply_undo_edits(&entry.edits);
        if res.carved_voxels > 0 {
            if !entry.multi_item_costs.is_empty() {
                let carved = res.carved_voxels as u64;
                let total = entry.voxels.max(1);
                for &(item_idx, vox) in &entry.multi_item_costs {
                    let refund = if carved >= total {
                        vox
                    } else {
                        (vox.saturating_mul(carved)) / total
                    };
                    if refund > 0 {
                        let _ = self.inventory.grant_voxels_to_item(item_idx, refund);
                    }
                }
                self.menu_dirty = true;
                self.apply_active_hotbar_item();
                let eye = self.player.eye_position();
                self.apply_carve_result(res, eye);
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            // Geri alınan voxeller için harcanan malzeme aynen iade edilir (tam simetrik).
            if let Some(item_idx) = entry.item_idx {
                let refund_voxels = (res.carved_voxels as u64).min(entry.voxels);
                let leftover = self.inventory.grant_voxels_to_item(item_idx, refund_voxels);
                if leftover > 0 {
                    println!("[Mirugeng] Envanter dolu: {leftover} malzeme sigmadi.");
                }
                self.menu_dirty = true;
                self.apply_active_hotbar_item();
            }
            if self.build.redo_stack.len() >= BUILD_UNDO_CAP {
                self.build.redo_stack.remove(0);
            }
            self.build.redo_stack.push(entry);
            let eye = self.player.eye_position();
            self.apply_carve_result(res, eye);
            self.audio.play(crate::audio::SoundId::UiClick);
        }
    }

    /// Geri alınan son inşa hamlesini yeniden uygular (Esc > İNŞA > İleri Al).
    pub(crate) fn perform_build_redo(&mut self) {
        let Some(entry) = self.build.redo_stack.pop() else {
            return;
        };
        let mat = entry.mat;
        let is_creative = self.game_mode == crate::chat::GameMode::Creative;
        if !is_creative {
            let available = entry
                .item_idx
                .map(|idx| self.inventory.total_voxels_for_item(idx))
                .unwrap_or(0);
            if entry.item_idx.is_none() || entry.voxels > available {
                self.build.redo_stack.push(entry);
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
        }
        let feet = self.player.feet_position_f32().as_dvec3();
        let ex_min = DVec3::new(feet.x - 0.42, feet.y + 0.02, feet.z - 0.42);
        let ex_max = DVec3::new(feet.x + 0.42, feet.y + 1.85, feet.z + 0.42);
        let vox_m = mirugeng_voxel::MICRO_VOXEL_M as f64;
        let filtered_edits: Vec<(i32, i32, i32, u8)> = entry
            .edits
            .iter()
            .copied()
            .filter(|&(vx, vy, vz, _)| {
                let cx = (vx as f64 + 0.5) * vox_m;
                let cy = (vy as f64 + 0.5) * vox_m;
                let cz = (vz as f64 + 0.5) * vox_m;
                !(cx >= ex_min.x
                    && cx <= ex_max.x
                    && cy >= ex_min.y
                    && cy <= ex_max.y
                    && cz >= ex_min.z
                    && cz <= ex_max.z)
            })
            .collect();
        let (res, undo) = self.world.apply_redo_build_edits(&filtered_edits, mat);
        if res.carved_voxels == 0 {
            self.build.redo_stack.push(entry);
            return;
        }
        let voxels = res.carved_voxels as u64;
        let undo_item_idx = if is_creative {
            None
        } else {
            let paid = entry
                .item_idx
                .is_some_and(|idx| self.inventory.consume_voxels_from_item(idx, voxels));
            if !paid {
                let _ = self.world.apply_undo_edits(&undo);
                self.build.redo_stack.push(entry);
                self.audio.play(crate::audio::SoundId::UiClick);
                return;
            }
            entry.item_idx
        };
        self.menu_dirty = true;
        if self.build.undo_stack.len() >= BUILD_UNDO_CAP {
            self.build.undo_stack.remove(0);
        }
        self.build.undo_stack.push(BuildUndoEntry {
            edits: undo,
            item_idx: undo_item_idx,
            voxels,
            mat,
            discrete_entity: None,
            multi_item_costs: Vec::new(),
        });
        let center = self.player.eye_position();
        self.apply_carve_result(res, center);
        self.play_build_place_sfx(mat);
        self.audio.play(crate::audio::SoundId::UiClick);
        if !is_creative && self.inventory.active_stack().is_none() {
            self.apply_active_hotbar_item();
        }
    }

    /// Fizik modunda elde tutulup döndürülen bloğu `K` tuşuyla dünyaya kalıcı yapı olarak kaynatır (Geri Al destekli)!
    pub(crate) fn perform_weld_held_body(&mut self) {
        let Some((origin, com_local, rot, voxels)) = self.debris.held_body_for_stamp() else {
            return;
        };
        let exclude = self.player_build_exclude_aabb();
        let (res, undo) = self.world.stamp_rotated_cluster_f64_ex(
            origin,
            com_local,
            rot,
            &voxels,
            exclude,
        );
        if res.carved_voxels == 0 {
            return;
        }
        let mat = voxels
            .first()
            .map(|&(_, m)| m)
            .unwrap_or(material::STONE);
        self.build
            .push_undo(undo, None, res.carved_voxels as u64, mat);
        if let Some((_, _, _, _, evict_keys)) = self.debris.take_held_body_for_stamp() {
            if let Some(state) = self.render.as_mut() {
                if !evict_keys.is_empty() {
                    state.pipeline.evict_chunks(&state.ctx, &evict_keys);
                }
            }
        }
        self.apply_carve_result(res, origin + com_local);
        self.audio.play(crate::audio::SoundId::HitStone);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_plane_lock_snaps_to_block_size_and_keeps_plane() {
        let mut b = BuildState::default();
        b.size_idx = [4, 4, 4]; // 1.00 m blok
        let start = DVec3::new(0.5, 1.0, 0.5);
        let eye = DVec3::new(0.0, 3.0, 0.0);
        let target = DVec3::new(3.3, 1.0, 4.4);
        let fwd = (target - eye).normalize().as_vec3();
        let end = b.project_drag_end(start, Some(Vec3::Y), eye, fwd, None);
        assert!((end.y - start.y).abs() < 1e-9, "Y düzlemi kilitli kalmalı");
        let dx = end.x - start.x;
        let dz = end.z - start.z;
        assert!((dx - dx.round()).abs() < 1e-6, "X ölçüsü blok boyuna yuvarlanmalı");
        assert!((dz - dz.round()).abs() < 1e-6, "Z ölçüsü blok boyuna yuvarlanmalı");
        // Tekerlek Y katmanı: 2 kat eklenince yükseklik 3 blok olur.
        b.drag_extra_y = 2;
        let end2 = b.project_drag_end(start, Some(Vec3::Y), eye, fwd, None);
        assert!((end2.y - (start.y + 2.0)).abs() < 1e-9);
    }

    #[test]
    fn test_build_shape_cycle_and_shader_ids() {
        let mut s = BuildShape::Box;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push((s, s.shader_id(), s.label()));
            s = s.next();
        }
        assert_eq!(s, BuildShape::Box);
        assert_eq!(seen.len(), 5);
        assert_eq!(seen[0].0, BuildShape::Box);
        assert_eq!(seen[1].0, BuildShape::HollowBox);
        assert_eq!(seen[2].0, BuildShape::Ramp);
        assert_eq!(seen[3].0, BuildShape::Sphere);
        assert_eq!(seen[4].0, BuildShape::Cylinder);
        assert_eq!(BuildShape::HollowCylinder.shader_id(), 5);
        assert_eq!(BuildShape::Cone.shader_id(), 6);
    }

    #[test]
    fn test_blueprint_rotated_size_math() {
        let mut bp = BuildBlueprint {
            size_vox: [8, 4, 16],
            voxels: Vec::new(),
            yaw_steps: 0,
        };
        assert_eq!(bp.rotated_size_vox(), [8, 4, 16]);
        assert!((bp.rotated_size_m() - DVec3::new(0.5, 0.25, 1.0)).length() < 1e-9);
        bp.rotate_yaw();
        assert_eq!(bp.yaw_deg(), 90);
        assert_eq!(bp.rotated_size_vox(), [16, 4, 8]);
        assert!((bp.rotated_size_m() - DVec3::new(1.0, 0.25, 0.5)).length() < 1e-9);
        bp.rotate_yaw();
        assert_eq!(bp.yaw_deg(), 180);
        assert_eq!(bp.rotated_size_vox(), [8, 4, 16]);
        bp.rotate_yaw();
        assert_eq!(bp.yaw_deg(), 270);
        assert_eq!(bp.rotated_size_vox(), [16, 4, 8]);
        bp.rotate_yaw();
        assert_eq!(bp.yaw_deg(), 0);
    }
}
