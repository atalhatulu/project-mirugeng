//! Gunes yukseklik kisiti, adaptif sis rengi/yogunlugu ve ekran goruntusu yardimcisi.
//! Atmosfer veya sis ayari yaparken tum `app_render/mod.rs` dosyasini okumaya gerek yoktur.

use glam::Vec3;

/// Enlem/biyom tavan açısına (`sun_max_elev`) göre doğu (+X) -> güney tepe (+Z, max_y) -> batı (-X)
/// tam büyük-çember (great-circle) yörüngesi üretir; sert kırılma veya ani yön değişimi olmaz.
pub(super) fn compute_sun_direction(sun_angle: f32, sun_max_elev: f32) -> Vec3 {
    let max_y = sun_max_elev.clamp(0.38, 0.95);
    let tilt_z = (1.0 - max_y * max_y).sqrt();
    let c = sun_angle.cos();
    let s = sun_angle.sin();
    Vec3::new(c, s * max_y, s * tilt_z).normalize()
}

/// Biyom, gun saati, hava durumu ve irtifaya gore adaptif sis rengi ve yogunlugunu hesaplar.
#[allow(clippy::too_many_arguments)]
pub(super) fn compute_adaptive_fog(
    sun_dir: Vec3,
    eye_y: f32,
    overcast: f32,
    biome_fog_tint: Vec3,
    biome_fog_mult: f32,
    forest_mist_mult: f32,
    fog_density_mult: f32,
    lod_quality: u8,
    render_chunks: usize,
) -> (Vec3, f32) {
    let day_t = ((sun_dir.y + 0.10) / 0.34).clamp(0.0, 1.0);
    let sunset_t = ((sun_dir.y + 0.16) / 0.24).clamp(0.0, 1.0)
        * (1.0 - ((sun_dir.y - 0.14) / 0.32).clamp(0.0, 1.0));
    let fog_day = Vec3::new(0.72, 0.80, 0.90) * biome_fog_tint;
    let fog_sunset = Vec3::new(0.96, 0.62, 0.38);
    let fog_night = Vec3::new(0.024, 0.022, 0.072);
    let base_fog = fog_night.lerp(fog_day.lerp(fog_sunset, sunset_t), day_t);
    let storm_fog = Vec3::new(0.008, 0.012, 0.020).lerp(Vec3::new(0.16, 0.19, 0.24), day_t);
    let fog_rgb = base_fog
        .lerp(storm_fog, overcast * 0.65)
        .clamp(Vec3::ZERO, Vec3::ONE);
    let alt_factor = (1.0 - ((eye_y - 120.0) / 700.0).clamp(0.0, 0.65)).clamp(0.35, 1.0);
    let low_alt_mist = if eye_y < 320.0 {
        0.25 + 0.75 * forest_mist_mult
    } else {
        1.0
    };
    let base_lod_fog = match lod_quality {
        0 => 0.00032,
        1 => 0.00025,
        _ => 0.00019,
    };
    let chunk_fog = if render_chunks < 256 {
        let view_m = (render_chunks as f32 * 16.0).max(32.0);
        (2.2 / view_m).clamp(0.00088, 0.045)
    } else {
        base_lod_fog
    };
    let adaptive_fog_density = if fog_density_mult <= 0.001 {
        0.0
    } else {
        let time_fog_mult =
            1.0 + sunset_t * 0.25 + overcast * 0.35 - (day_t * (1.0 - sunset_t)) * 0.10;
        chunk_fog * biome_fog_mult * alt_factor * low_alt_mist * fog_density_mult * time_fog_mult
    };
    (fog_rgb, adaptive_fog_density)
}

pub(super) fn save_rgba_as_ppm(
    path: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", width, height)?;
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for px in rgba.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    file.write_all(&rgb)?;
    Ok(())
}
