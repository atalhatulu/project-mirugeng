#version 460

layout(location = 0) in vec2 v_uv;

layout(std140, set = 0, binding = 0) uniform SceneUBO {
    mat4 view_proj;
    mat4 inv_view_proj;
    mat4 light_vp[2];
    vec4 cam_pos_time;
    vec4 sun_dir_intensity;
    vec4 fog_color_density;
    vec4 screen_hud_params; // x: width, y: height, z: hud_enabled, w: wireframe
    vec4 shadow_params;
    vec4 planet_seed_params; // x: seed offset X (m), y: seed offset Z (m)
    vec4 brush_sphere;       // xyz: kamera-göreli küre merkezi (m), w: yarıçap (m)
    vec4 weather_params;     // x: rain, y: snow, z: wetness, w: snow_cover
    vec4 wind_params;        // x: wind_x, y: wind_z, z: precip_time, w: lightning_flash
    vec4 point_light_meta;   // x: light_count, yzw: 3D preview box half_extents (hx, hy, hz)
    vec4 point_lights_pos_rad[32];
    vec4 point_lights_col_int[32];
    vec4 point_lights_occ_a[32];
    vec4 point_lights_occ_b[32];
    vec4 cloud_params;
    vec4 gi_origin_cell;
    vec4 mirror_plane;
    vec4 rt_origin_cell;
    vec4 foliage_params;
    vec4 chop_params;
    vec4 chop_hit;
    vec4 tree_zoom_flash;
    vec4 swe_debug_origin_size;
    vec4 ghost_box_meta;     // x: ghost box count, y: visual_style, z: iso_t, w: desert_t
    vec4 ghost_box_centers[32];
    vec4 ghost_box_halfs[32];
    vec4 biome_sky_hor;
    vec4 biome_sky_zen;
    vec4 biome_sky_anti;
    vec4 biome_sun_amb;
    vec4 biome_light_fog;
    vec4 biome_fog_col;
    vec4 biome_cloud_col;
    vec4 biome_water_shallow;
    vec4 biome_water_mid;
    vec4 biome_water_deep;
} scene;

layout(std430, set = 0, binding = 1) readonly buffer HudOverlay {
    uint hud_data[];
};

layout(push_constant) uniform OverlayPush {
    vec4 mode_pad; // x: 0.0 = sky pass, 1.0 = hud+crosshair pass
    uvec4 cascade_pad;
} pc;

layout(location = 0) out vec4 out_color;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float hash31(vec3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

vec3 hash33(vec3 p) {
    p = fract(p * vec3(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.xxy + p.yxx) * p.zyx);
}

float vnoise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2(1.0, 0.0)), f.x),
        mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), f.x),
        f.y
    );
}

float fbm_cloud(vec2 p) {
    float s = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; ++i) {
        s += vnoise2(p) * a;
        p *= 2.04;
        a *= 0.5;
    }
    return s;
}

// 3B küresel yıldız alanı (çok katmanlı, karacisim renk sıcaklığı ve hafif titreşimli parıltı)
vec3 star_layer(vec3 rd, float scale, float time, float boost) {
    vec3 p = rd * scale;
    vec3 cell = floor(p);
    vec3 f = fract(p) - 0.5;
    vec3 rnd = hash33(cell);
    vec3 star_pos = (rnd - 0.5) * 0.74;
    float d = length(f - star_pos);
    float bright = smoothstep(0.89, 0.996, rnd.z);
    if (bright <= 0.0) {
        return vec3(0.0);
    }
    float radius = mix(0.020, 0.068, bright);
    float core = pow(smoothstep(radius, radius * 0.08, d), 1.4) + 0.12 * exp(-d * d / (radius * radius * 4.0));
    float twinkle = 0.88 + 0.12 * sin(time * (1.6 + rnd.x * 3.8) + rnd.y * 62.8) * sin(time * 0.7 + rnd.z * 40.0);
    // O/B mavi-beyaz, A saf beyaz, G/K sıcak kehribar yıldız spektrumu
    vec3 warm_star = vec3(1.00, 0.72, 0.44);
    vec3 white_star = vec3(0.96, 0.97, 1.00);
    vec3 cool_star = vec3(0.66, 0.82, 1.00);
    vec3 star_col = (rnd.x < 0.45)
        ? mix(warm_star, white_star, rnd.x / 0.45)
        : mix(white_star, cool_star, (rnd.x - 0.45) / 0.55);
    return star_col * core * pow(bright, 1.25) * twinkle * boost;
}

#include "common_atmo.glsl"

// Ay diski üzerinde prosedürel krater kabartması (Voronoi çember + aydınlık kenar halkası)
float moon_crater_layer(vec2 p, float scale) {
    vec2 g = p * scale;
    vec2 cell = floor(g);
    vec2 f = fract(g);
    float min_d = 1.5;
    float min_id = 0.0;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            vec2 off = vec2(float(x), float(y));
            vec2 rnd = vec2(hash21(cell + off), hash21(cell + off + vec2(37.2, 91.7)));
            vec2 pos = off + 0.20 + rnd * 0.60 - f;
            float d = length(pos);
            if (d < min_d) {
                min_d = d;
                min_id = rnd.x;
            }
        }
    }
    float r = mix(0.18, 0.42, min_id);
    float bowl = smoothstep(r, r * 0.15, min_d) * -0.26;
    float rim = exp(-pow((min_d - r) / (r * 0.24), 2.0)) * 0.34;
    return (bowl + rim) * smoothstep(0.25, 0.92, min_id);
}

// Rust (`greedy_mesher.rs`) ile %100 BİREBİR AYNI kıta, okyanus ve dağ fonksiyonu (tek bütün dünya!)
float shared_hash2(vec2 ip) {
    vec3 p3 = fract(vec3(ip.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float shared_noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = shared_hash2(i);
    float b = shared_hash2(i + vec2(1.0, 0.0));
    float c = shared_hash2(i + vec2(0.0, 1.0));
    float d = shared_hash2(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float shared_fbm2(vec2 p, int octaves) {
    float sum = 0.0;
    float amp = 0.5;
    float norm = 0.0;
    for (int i = 0; i < octaves; ++i) {
        sum += shared_noise2(p) * amp;
        norm += amp;
        p = p * 2.03 + vec2(13.7, -9.4);
        amp *= 0.5;
    }
    return sum / norm;
}

float shared_soft_ridged2(vec2 p, int octaves) {
    float sum = 0.0;
    float amp = 0.5;
    float norm = 0.0;
    for (int i = 0; i < octaves; ++i) {
        float v = shared_noise2(p) * 2.0 - 1.0;
        float n = clamp(1.0 - sqrt(v * v + 0.05), 0.0, 1.0);
        sum += n * amp;
        norm += amp;
        p = p * 2.04 + vec2(-7.3, 11.9);
        amp *= 0.48;
    }
    return sum / norm;
}


void planet_surface_height(
    vec3 u_dir, vec3 seed_off, float relief,
    out float target_r, out float cont, out float is_land, out float land_h
) {
    vec3 np = u_dir * 2.1 + seed_off;
    float n1 = vnoise2(np.xy + np.z * 0.7);
    float n2 = vnoise2(np.yz * 2.05 - np.x * 0.8 + vec2(3.1, -1.7));
    float n3 = vnoise2(np.zx * 4.2 + np.y * 0.9 + vec2(-2.4, 5.2));
    cont = n1 * 0.54 + n2 * 0.30 + n3 * 0.16;
    is_land = step(0.48, cont);
    land_h = smoothstep(0.47, 0.80, cont);
    target_r = 0.985 + land_h * relief;
}

float planet_cloud_density(vec3 u_dir, vec3 seed_off, float time) {
    vec3 np = u_dir * 2.1 + seed_off;
    float cn = vnoise2(np.xy * 1.65 + vec2(time * 0.0004, -np.z * 0.9)) * 0.62
             + vnoise2(np.zx * 3.1 - vec2(0.0, time * 0.0003)) * 0.38;
    return smoothstep(0.56, 0.78, cn);
}

void cube_sphere_voxel(
    vec3 u_dir, float face_res,
    out vec3 n_cell, out vec2 v_local, out vec3 tan_u, out vec3 tan_v, out float face_id
) {
    vec3 ad = abs(u_dir);
    vec2 uv;
    float s;
    const float INV_PI4 = 1.2732395; // 4.0 / PI
    const float PI4 = 0.7853982;     // PI / 4.0
    if (ad.x >= ad.y && ad.x >= ad.z) {
        s = (u_dir.x >= 0.0) ? 1.0 : -1.0;
        uv = vec2(atan(u_dir.z * s, ad.x), atan(u_dir.y, ad.x)) * INV_PI4;
        face_id = (s > 0.0) ? 0.0 : 1.0;
        tan_u = vec3(0.0, 0.0, s);
        tan_v = vec3(0.0, 1.0, 0.0);
    } else if (ad.y >= ad.x && ad.y >= ad.z) {
        s = (u_dir.y >= 0.0) ? 1.0 : -1.0;
        uv = vec2(atan(u_dir.x, ad.y), atan(u_dir.z * s, ad.y)) * INV_PI4;
        face_id = (s > 0.0) ? 2.0 : 3.0;
        tan_u = vec3(1.0, 0.0, 0.0);
        tan_v = vec3(0.0, 0.0, s);
    } else {
        s = (u_dir.z >= 0.0) ? 1.0 : -1.0;
        uv = vec2(atan(-u_dir.x * s, ad.z), atan(u_dir.y, ad.z)) * INV_PI4;
        face_id = (s > 0.0) ? 4.0 : 5.0;
        tan_u = vec3(-s, 0.0, 0.0);
        tan_v = vec3(0.0, 1.0, 0.0);
    }
    vec2 g = uv * face_res;
    vec2 cell = floor(g);
    v_local = fract(g);
    vec2 cuv = ((cell + 0.5) / face_res) * PI4;
    vec2 t = tan(cuv);
    if (ad.x >= ad.y && ad.x >= ad.z) {
        n_cell = normalize(vec3(s, t.y, t.x * s));
    } else if (ad.y >= ad.x && ad.y >= ad.z) {
        n_cell = normalize(vec3(t.x, s, t.y * s));
    } else {
        n_cell = normalize(vec3(-t.x * s, t.y, s));
    }
}

void main() {
        vec2 ndc = v_uv * 2.0 - 1.0;
        // Kamera-merkezli (RTE) inv_view_proj (ayna kamerasında p_near sanal kamera ofsetini çıkarır)
        vec4 p_near = scene.inv_view_proj * vec4(ndc, 0.0, 1.0);
        vec4 p_mid = scene.inv_view_proj * vec4(ndc, 0.5, 1.0);
        vec3 rd = normalize(p_mid.xyz / p_mid.w - p_near.xyz / p_near.w);
        vec3 sun_dir = normalize(scene.sun_dir_intensity.xyz);
        vec3 moon_dir = -sun_dir;
        float time = scene.cam_pos_time.w;

        float cam_y = scene.cam_pos_time.y;
        float day_t = smoothstep(-0.08, 0.22, sun_dir.y);
        float sunset_t = smoothstep(-0.14, 0.08, sun_dir.y) * (1.0 - smoothstep(0.14, 0.42, sun_dir.y));
        float golden_t = smoothstep(0.02, 0.14, sun_dir.y) * (1.0 - smoothstep(0.24, 0.44, sun_dir.y));
        float twilight_t = smoothstep(-0.22, -0.02, sun_dir.y) * (1.0 - smoothstep(0.02, 0.24, sun_dir.y));
        float night_t = smoothstep(0.12, -0.14, sun_dir.y);
        float atmo_vis = 1.0;

        vec3 fog_lin = clamp(scene.fog_color_density.xyz, 0.0, 1.0);
        float precip_overcast = clamp(max(scene.weather_params.x, scene.weather_params.y * 0.85), 0.0, 1.0);
        float warm_scale = (pc.mode_pad.z > 0.5) ? 0.15 : 1.0;
        vec3 col = compute_rayleigh_mie_sky_ex(
            rd,
            sun_dir,
            fog_lin,
            day_t,
            sunset_t,
            twilight_t,
            atmo_vis,
            precip_overcast,
            scene.wind_params.w,
            warm_scale
        );
        // Biyom atmosfer tonlaması: Volkanik bölgelerde dumanlı kızıl-koyu gökyüzü
        float volc_ash = smoothstep(0.58, 0.42, max(fog_lin.g, fog_lin.b));
        float volc_t = clamp((fog_lin.r / max(fog_lin.b, 0.05) - 1.28) * 1.4, 0.0, 1.0) * volc_ash;
        if (volc_t > 0.01) {
            col = mix(
                col,
                col * vec3(0.72, 0.42, 0.36) + vec3(0.06, 0.018, 0.012) * day_t,
                volc_t * 0.65
            );
        }
        // Veri-odaklı biyom gökyüzü gradyanı (crates/mirugeng_app/src/biomes/*.rs)
        float desert_w = clamp(scene.biome_sky_hor.w, 0.0, 1.0) * day_t * (1.0 - precip_overcast * 0.7);
        if (desert_w > 0.001) {
            float up_t = clamp(rd.y, 0.0, 1.0);
            float sdot_raw = dot(rd, sun_dir);
            float sun_side = smoothstep(-0.35, 0.85, sdot_raw);
            float anti_sun = smoothstep(0.30, -0.75, sdot_raw);
            vec3 hor_sun = scene.biome_sky_hor.rgb;
            vec3 hor_anti = hor_sun * vec3(0.84, 0.90, 1.08);
            vec3 desert_hor = mix(hor_anti, hor_sun, sun_side);
            vec3 zen_sun = scene.biome_sky_zen.rgb;
            vec3 zen_anti = scene.biome_sky_anti.rgb;
            vec3 desert_mid = mix(mix(hor_anti, zen_anti, 0.56), mix(hor_sun, zen_sun, 0.48), sun_side);
            vec3 desert_zen = mix(zen_anti, zen_sun, sun_side) * mix(1.0, 0.92, anti_sun);
            vec3 desert_sky = mix(
                mix(desert_hor, desert_mid, smoothstep(0.0, 0.13, up_t)),
                desert_zen,
                smoothstep(0.10, 0.42, up_t)
            );
            float sdot_d = max(sdot_raw, 0.0);
            float mie_d = pow(sdot_d, 6.0) * 0.24 + pow(sdot_d, 24.0) * 0.52;
            desert_sky += hor_sun * mie_d * smoothstep(-0.04, 0.18, rd.y);
            col = mix(col, desert_sky, desert_w);
        }
        // Altın saat (16:00–18:00): ufukta yumuşak amber-altın parıltı + üst gökte serin kuzey arduvaz mavisi dengesi.
        if (golden_t > 0.001) {
            float gh_clear = golden_t * (1.0 - precip_overcast * 0.72);
            float gh_hor = exp(-max(rd.y, 0.0) * 7.5) * smoothstep(-0.08, 0.02, rd.y);
            float gh_sun_fwd = pow(max(dot(rd, sun_dir), 0.0), 2.4);
            col += vec3(0.20, 0.11, 0.032) * gh_hor * (0.28 + 0.72 * gh_sun_fwd) * gh_clear;
            float zenith_t = smoothstep(0.18, 0.72, rd.y);
            col = mix(col, col * vec3(0.92, 0.96, 1.06), zenith_t * 0.32 * gh_clear);
        }

        // Yüksek irtifa rüzgârlı ince sirüs (cirrus) bulut çizgileri (bulut modu + cirrus ayarına bağlı)
        if (pc.mode_pad.y > 0.5 && rd.y > 0.025 && day_t > 0.04) {
            vec2 cir_uv = rd.xz / (rd.y + 0.16);
            vec2 wind_dir = vec2(0.86, 0.51);
            vec2 wind_perp = vec2(-wind_dir.y, wind_dir.x);
            vec2 st = vec2(dot(cir_uv, wind_dir) * 0.55, dot(cir_uv, wind_perp) * 2.35) + vec2(time * 0.0025, 0.0);
            float warp = fbm_cloud(st * 0.65 + vec2(4.2, -2.7));
            float streaks = fbm_cloud(st * vec2(1.15, 2.20) + vec2(warp * 1.35, -warp * 0.85));
            float fine_wisp = fbm_cloud(st * vec2(2.8, 5.2) + vec2(-warp * 0.9, warp * 1.1));
            float cir_mask = smoothstep(0.50, 0.82, streaks * 0.72 + fine_wisp * 0.28)
                           * smoothstep(0.025, 0.18, rd.y)
                           * (1.0 - smoothstep(0.68, 0.98, rd.y))
                           * (1.0 - precip_overcast * 0.75) * day_t;
            vec3 cir_col = mix(vec3(0.95, 0.97, 1.02), vec3(1.18, 0.86, 0.58), max(sunset_t, golden_t * 0.55));
            float cir_sun = 0.78 + 0.35 * pow(max(dot(rd, sun_dir), 0.0), 3.0);
            col = mix(col, max(col, cir_col * cir_sun * 0.88), cir_mask * 0.28);
        }

        // Çok katmanlı yıldız alanı + eğik Samanyolu kuşağı (gece gökyüzü)
        float star_vis = night_t * smoothstep(-0.02, 0.22, rd.y) * (1.0 - precip_overcast * 0.85);
        if (star_vis > 0.01) {
            vec3 gal_z = normalize(vec3(0.42, 0.36, 0.83));
            vec3 gal_x = normalize(cross(vec3(0.0, 1.0, 0.0), gal_z));
            vec3 gal_y = cross(gal_z, gal_x);
            float gal_lat = dot(rd, gal_z);
            float gal_lon = atan(dot(rd, gal_y), dot(rd, gal_x));

            float mw_band = exp(-gal_lat * gal_lat * 22.0);
            float mw_core = exp(-pow(gal_lon - 0.55, 2.0) * 0.9) * exp(-gal_lat * gal_lat * 10.0);
            vec2 gal_uv = vec2(gal_lon * 1.6, gal_lat * 4.2);
            float mw_cloud = fbm_cloud(gal_uv + vec2(3.1, -1.7));
            float mw_dust = smoothstep(0.36, 0.70, fbm_cloud(gal_uv * 2.3 + vec2(-2.4, 4.8)));
            float dust_rift = 1.0 - exp(-gal_lat * gal_lat * 180.0) * mw_dust * 0.78;
            vec3 mw_col = mix(vec3(0.032, 0.050, 0.115), vec3(0.11, 0.088, 0.072), mw_core * 0.72);
            vec3 milky_way = mw_col * (mw_band + mw_core * 0.55) * smoothstep(0.24, 0.78, mw_cloud) * dust_rift * 0.72;

            float mw_star_boost = 1.0 + mw_band * 1.35;
            vec3 stars = star_layer(rd, 115.0, time, 2.4) * mw_star_boost
                + star_layer(rd, 210.0, time, 1.35) * mw_star_boost
                + star_layer(rd, 340.0, time, 0.72) * (1.0 + mw_band * 1.8);
            col += (stars + milky_way) * star_vis;
        }

        // Aurora Borealis: yalnızca gece (gündüz/gün batımında sıfır), yağışta sönük
        float aurora_vis = smoothstep(0.02, -0.20, sun_dir.y) * (1.0 - precip_overcast * 0.9);
        if (aurora_vis > 0.005) {
            col += aurora_ribbon(rd, time) * aurora_vis;
        }

        // Net, okunaklı Güneş diski + sıkı altın korona (30° beyaz patlama yapmadan belirgin güneş!)
        float sun_vis = smoothstep(-0.08, 0.04, sun_dir.y) * smoothstep(-0.02, 0.02, rd.y);
        if (sun_vis > 0.001) {
            float sdot = max(dot(rd, sun_dir), 0.0);
            float halo_att = mix(1.0, 0.18, precip_overcast);
            float disk_att = mix(1.0, 0.06, smoothstep(0.12, 0.88, precip_overcast));
            vec3 sun_halo = mix(vec3(1.0, 0.78, 0.44), vec3(1.0, 0.42, 0.14), sunset_t);
            sun_halo = mix(sun_halo, vec3(1.0, 0.72, 0.34), golden_t * 0.36);
            float desert_glare = 1.0 + desert_w * 0.50;
            col += sun_halo * pow(sdot, 12.0) * (0.16 + 0.035 * golden_t) * desert_glare * sun_vis * halo_att;
            vec3 sun_corona_col = mix(vec3(1.0, 0.86, 0.58), vec3(1.0, 0.78, 0.44), golden_t * 0.40);
            col += sun_corona_col * pow(sdot, 96.0) * 0.36 * desert_glare * sun_vis * disk_att;
            float sun_disk = smoothstep(0.9986, 0.99915, sdot);
            float sun_core = smoothstep(0.9992, 0.99965, sdot);
            float limb_d = pow(clamp((sdot - 0.9986) / (1.0 - 0.9986), 0.0, 1.0), 0.45);
            vec3 limb_col = mix(vec3(4.2, 2.7, 1.2), vec3(5.8, 1.8, 0.45), sunset_t);
            vec3 core_col = mix(vec3(8.0, 7.1, 5.2), vec3(7.4, 3.6, 1.2), sunset_t);
            col += mix(limb_col, core_col, max(sun_core, limb_d * 0.65)) * sun_disk * sun_vis * disk_att;
        }

        // Kraterli, kabartmalı & hâleli Ay diski (lineer HDR: disk ~2.2 -> yumuşak ay halesi)
        float moon_vis = smoothstep(-0.06, 0.06, moon_dir.y) * smoothstep(-0.02, 0.02, rd.y);
        if (moon_vis > 0.001) {
            float mdot = max(dot(rd, moon_dir), 0.0);
            float moon_att = mix(1.0, 0.12, smoothstep(0.15, 0.88, precip_overcast));
            col += vec3(0.16, 0.28, 0.52) * pow(mdot, 10.0) * 0.24 * moon_vis * moon_att;
            col += vec3(0.55, 0.68, 0.90) * pow(mdot, 96.0) * 0.42 * moon_vis * moon_att;
            if (mdot > 0.99920) {
                vec3 m_ref = normalize(vec3(0.51, 0.0, 0.86));
                vec3 m_right = normalize(cross(m_ref, moon_dir));
                vec3 m_up = cross(moon_dir, m_right);
                vec2 mp = vec2(dot(rd, m_right), dot(rd, m_up)) / 0.0365;
                float r2 = dot(mp, mp);
                float edge_aa = smoothstep(1.02, 0.92, sqrt(r2));
                if (edge_aa > 0.001) {
                    float nz = sqrt(max(1.0 - r2, 0.0));
                    vec3 m_norm = normalize(vec3(mp.x * 0.85, mp.y * 0.85, nz));
                    float maria = fbm_cloud(mp * 2.1 + vec2(4.2, -2.9));
                    float highland = fbm_cloud(mp * 6.5 - vec2(1.8, 5.1));
                    float craters = moon_crater_layer(mp, 5.5) + moon_crater_layer(mp + vec2(3.7, -1.9), 11.5) * 0.55;
                    vec3 m_light = normalize(vec3(0.68, 0.30, 0.66));
                    float term_ndotl = clamp(dot(m_norm, m_light), 0.0, 1.0);
                    float earthshine = 0.08;
                    float relief_shade = clamp((earthshine + term_ndotl * 1.15) * (1.0 + craters * 0.85), 0.06, 1.35);
                    float limb = 0.64 + 0.36 * nz;
                    vec3 moon_albedo = mix(vec3(0.24, 0.28, 0.36), vec3(0.84, 0.88, 0.94), smoothstep(0.32, 0.68, maria));
                    moon_albedo *= mix(0.84, 1.14, highland) * relief_shade * limb;
                    vec3 moon_hdr = moon_albedo * 2.55;
                    col = mix(col, moon_hdr, edge_aa * moon_vis * moon_att);
                }
            }
        }

        // Sabit, seed'e bağlı prosedürel 3B mikro-voksel Dünya gezegeni + arkasında sabit boyutlu boyutsal yarık
        vec3 p_dir = normalize(vec3(-0.38, 0.36, -0.85));
        float raw_inc = scene.biome_water_deep.w;
        float p_seed = floor(raw_inc);
        float inc_t = clamp(fract(raw_inc), 0.0, 1.0);
        const float R_RIFT = 0.036; // Yarık daima Gün 0 boyutunda sabit kalır
        // İvmelenen yaklaşma: Gün 0 ~1.8°, Gün 15 ~13.4°, Gün 30 ~41.3° yarıçap (~82.5° çap, çarpışma mesafesi)
        float R_ANG = mix(0.032, 0.72, pow(inc_t, 1.85));
        float max_ang = min(max(R_ANG * 1.18, R_RIFT * 2.85), 1.48);
        float cone_cos = cos(max_ang);
        if (dot(rd, p_dir) > cone_cos && rd.y > -0.25 && cam_y < 42000.0) {
            float s0 = hash31(vec3(p_seed * 0.013, 1.7, 3.1));
            float s1 = hash31(vec3(p_seed * 0.029, 7.3, 2.9));
            float s2 = hash31(vec3(p_seed * 0.041, 4.1, 9.7));

            float p_att = mix(1.0, 0.35, precip_overcast) * smoothstep(-0.06, 0.015, rd.y);
            float tilt_z = mix(-0.18, 0.18, s0);
            float tilt_x = mix(0.14, 0.28, s1);
            float p_spin = time * 0.00008 + s2 * 6.28318; // neredeyse tamamen sabit (10x yavaşlatıldı)

            vec3 p_right = normalize(cross(vec3(0.0, 1.0, 0.0), p_dir));
            vec3 p_up = cross(p_dir, p_right);

            float DIST_P = 1.0 / sin(R_ANG);
            vec3 rd_cam = vec3(dot(rd, p_right), dot(rd, p_up), dot(rd, p_dir));
            vec3 ro_cam = vec3(0.0, 0.0, -DIST_P);
            vec2 rift_p = rd_cam.xy / max(rd_cam.z, 0.05) * (1.0 / R_RIFT); // sabit boyutlu yarık düzlemi

            // 1) Önce 3B Mikro-Voksel Dünya Küresi (Amanatides-Woo 3B DDA, VOX_SCALE = 34.0)
            //    Vurulursa arkadaki yarık hiç çizilmez (gezegen içinden sızıntı = 0).
            bool hit_planet = false;
            float cz = cos(tilt_z), sz = sin(tilt_z);
            float cx = cos(tilt_x), sx = sin(tilt_x);
            float cs = cos(p_spin), ss = sin(p_spin);
            mat3 rot_z = mat3(cz, sz, 0.0, -sz, cz, 0.0, 0.0, 0.0, 1.0);
            mat3 rot_x = mat3(1.0, 0.0, 0.0, 0.0, cx, sx, 0.0, -sx, cx);
            mat3 rot_y = mat3(cs, 0.0, -ss, 0.0, 1.0, 0.0, ss, 0.0, cs);
            mat3 to_local = rot_y * rot_x * rot_z;

            vec3 ro_p = to_local * ro_cam;
            vec3 rd_p = normalize(to_local * rd_cam);
            vec3 l_cam = vec3(dot(sun_dir, p_right), dot(sun_dir, p_up), dot(sun_dir, p_dir));
            vec3 l_p = normalize(to_local * l_cam);

            float FACE_RES = floor(mix(36.0, 140.0, pow(inc_t, 1.2)) * 0.5) * 2.0;
            float relief = mix(0.016, 0.036, inc_t);
            float inner_r = 0.985;
            float bound_r = inner_r + relief + 0.004;
            float cloud_r = inner_r + relief + 0.018;
            vec3 seed_off = vec3(s0 * 9.3, s1 * 7.1, s2 * 11.4);

            float b_sph = dot(ro_p, rd_p);
            float c_sph = dot(ro_p, ro_p) - (bound_r * bound_r);
            float disc_sph = b_sph * b_sph - c_sph;
            float t_hit = -1.0;
            if (disc_sph > 0.0) {
                float sq_b = sqrt(disc_sph);
                float t_enter = max(0.0, -b_sph - sq_b);
                float t_exit = -b_sph + sq_b;
                float c_in = dot(ro_p, ro_p) - (inner_r * inner_r);
                float disc_in = b_sph * b_sph - c_in;
                float t_end = (disc_in > 0.0) ? max(t_enter, -b_sph - sqrt(disc_in)) : t_exit;

                // Aşama 1: %100 kiriş kapsamalı düzgün tarama (12 adım — teğet yırtığı = 0)
                float dt_sweep = max((t_end - t_enter) / 12.0, 1e-4);
                float t_prev = t_enter;
                for (int si = 1; si <= 12; ++si) {
                    float tc = t_enter + dt_sweep * float(si);
                    vec3 mp = ro_p + rd_p * tc;
                    float mr = length(mp);
                    float tr, mc, ml, mh;
                    planet_surface_height(mp / max(mr, 1e-4), seed_off, relief, tr, mc, ml, mh);
                    if (mr <= tr) {
                        t_hit = tc;
                        break;
                    }
                    t_prev = tc;
                }
                if (t_hit < 0.0 && disc_in > 0.0) {
                    t_hit = t_end;
                }

                // Aşama 2: 4 adım ikili daraltma (bisection) + Küp-Küre kare voksel blokları
                if (t_hit >= 0.0) {
                    float t_lo = t_prev;
                    float t_hi = t_hit;
                    for (int bi = 0; bi < 4; ++bi) {
                        float tm = 0.5 * (t_lo + t_hi);
                        vec3 mp = ro_p + rd_p * tm;
                        float mr = length(mp);
                        float tr, mc, ml, mh;
                        planet_surface_height(mp / max(mr, 1e-4), seed_off, relief, tr, mc, ml, mh);
                        if (mr <= tr) {
                            t_hi = tm;
                        } else {
                            t_lo = tm;
                        }
                    }

                    hit_planet = true;
                    t_hit = t_hi;
                    vec3 hit_p = ro_p + rd_p * t_hi;
                    vec3 hit_dir = normalize(hit_p);
                    vec3 n_cell, tan_u, tan_v;
                    vec2 v_local;
                    float face_id;
                    cube_sphere_voxel(hit_dir, FACE_RES, n_cell, v_local, tan_u, tan_v, face_id);

                    float target_r, cont, is_land, land_h;
                    planet_surface_height(n_cell, seed_off, relief, target_r, cont, is_land, land_h);

                    // Komşu kare bloklardan 3B basamak eğim normali ve AO
                    float step_uv = 0.7853982 / FACE_RES;
                    float h_u, h_v, dc, dl, dh_u, dh_v;
                    planet_surface_height(normalize(n_cell + tan_u * step_uv), seed_off, relief, h_u, dc, dl, dh_u);
                    planet_surface_height(normalize(n_cell + tan_v * step_uv), seed_off, relief, h_v, dc, dl, dh_v);
                    float d_hu = (h_u - target_r) * FACE_RES * 0.45;
                    float d_hv = (h_v - target_r) * FACE_RES * 0.45;
                    vec3 n_shade = normalize(n_cell - tan_u * d_hu - tan_v * d_hv);
                    float step_ao = clamp(1.0 - max(max(h_u - target_r, h_v - target_r), 0.0) * 14.0, 0.72, 1.0);

                    float ndl_p = max(dot(n_shade, l_p), 0.0);
                    float ndl_sph = max(dot(n_cell, l_p), 0.0);
                    float lat_abs = abs(n_cell.y);
                    float cell_hash = hash31(n_cell * FACE_RES + vec3(face_id * 7.3));
                    float v_jit = 0.94 + 0.12 * cell_hash;
                    vec3 np = n_cell * 2.1 + seed_off;

                    // Kare blok mikro-pah (bevel): üst/sol kenar hafif aydınlık, alt/sağ hafif koyu
                    float edge_d = min(min(v_local.x, 1.0 - v_local.x), min(v_local.y, 1.0 - v_local.y));
                    float bevel_str = mix(0.02, 0.10, inc_t) * mix(0.32, 1.0, is_land);
                    float bevel_lit = (v_local.x < 0.12 || v_local.y > 0.88) ? 1.0 : ((v_local.x > 0.88 || v_local.y < 0.12) ? -1.0 : 0.0);
                    float bevel_mul = 1.0 + bevel_lit * (1.0 - smoothstep(0.0, 0.14, edge_d)) * bevel_str;

                    vec3 albedo_p;
                    if (is_land < 0.5) {
                        float coast = smoothstep(0.32, 0.48, cont);
                        albedo_p = mix(vec3(0.022, 0.075, 0.20), vec3(0.048, 0.185, 0.29), coast);
                    } else {
                        float arid_n = vnoise2(np.xz * 1.4 + vec2(7.2, -4.1));
                        vec3 forest_c = vec3(0.055, 0.17, 0.075);
                        vec3 meadow_c = vec3(0.12, 0.19, 0.09);
                        vec3 desert_c = vec3(0.32, 0.25, 0.15);
                        vec3 rock_c = vec3(0.26, 0.25, 0.24);
                        vec3 peak_c = vec3(0.52, 0.54, 0.56);
                        albedo_p = mix(forest_c, meadow_c, smoothstep(0.15, 0.65, land_h));
                        albedo_p = mix(albedo_p, desert_c, smoothstep(0.54, 0.76, arid_n) * (1.0 - smoothstep(0.52, 0.80, lat_abs)));
                        albedo_p = mix(albedo_p, rock_c, smoothstep(0.62, 0.82, land_h));
                        albedo_p = mix(albedo_p, peak_c, smoothstep(0.78, 0.95, land_h));
                    }
                    albedo_p *= v_jit * bevel_mul * step_ao;

                    // Yükseltilmiş bulut kabuğundan yüzeye düşen bulut gölgesi
                    float cld_shd = planet_cloud_density(normalize(hit_p + l_p * 0.028), seed_off, time);
                    float shd_mul = mix(1.0, 0.62, cld_shd * smoothstep(0.0, 0.25, ndl_sph));

                    // Doğal gezegen ışıklandırması
                    vec3 sun_col_p = vec3(0.95, 0.86, 0.78);
                    vec3 lit_p = albedo_p * (vec3(0.015, 0.022, 0.038) * (1.0 - ndl_p) + sun_col_p * (0.05 + 0.92 * pow(ndl_p, 1.1)) * shd_mul);
                    if (is_land < 0.5) {
                        vec3 h_p = normalize(l_p - rd_p);
                        lit_p += vec3(0.65, 0.72, 0.92) * pow(max(dot(n_shade, h_p), 0.0), 40.0) * 0.26 * ndl_p * shd_mul;
                    }

                    // Yükseltilmiş bulut katmanı (yüzeyin üstünde ayrı küre kabuğu)
                    float c_cld = dot(ro_p, ro_p) - (cloud_r * cloud_r);
                    float disc_cld = b_sph * b_sph - c_cld;
                    if (disc_cld > 0.0) {
                        float t_cld = max(0.0, -b_sph - sqrt(disc_cld));
                        if (t_cld < t_hit) {
                            vec3 cld_p = normalize(ro_p + rd_p * t_cld);
                            vec3 c_cell, ct_u, ct_v;
                            vec2 cv_loc;
                            float cf_id;
                            cube_sphere_voxel(cld_p, FACE_RES * 0.75, c_cell, cv_loc, ct_u, ct_v, cf_id);
                            float cld_d = planet_cloud_density(c_cell, seed_off, time);
                            if (cld_d > 0.02) {
                                float c_ndl = max(dot(cld_p, l_p), 0.0);
                                vec3 c_col = mix(vec3(0.08, 0.11, 0.18), vec3(0.92, 0.94, 0.98), smoothstep(0.0, 0.55, c_ndl));
                                lit_p = mix(lit_p, c_col, cld_d * 0.82);
                            }
                        }
                    }

                    // İnce iç atmosfer parıltısı (yalnızca güneş gören kenarda)
                    float rim_in = pow(1.0 - max(dot(n_cell, -rd_p), 0.0), 4.2) * smoothstep(0.0, 0.45, ndl_sph);
                    lit_p += vec3(0.28, 0.56, 0.95) * rim_in * 0.26;

                    float day_blend = mix(1.0, 0.96, day_t) * p_att;
                    col = mix(col, lit_p, day_blend);
                }
            }

            // Dış atmosfer halesi (gezegenin hemen dışında, yalnızca güneş gören tarafta)
            if (!hit_planet) {
                float r_closest_sq = max(0.0, dot(ro_p, ro_p) - b_sph * b_sph);
                float r_closest = sqrt(r_closest_sq);
                float d_limb = r_closest - inner_r;
                if (d_limb > -0.01 && d_limb < 0.12) {
                    vec3 limb_p = ro_p + rd_p * max(0.0, -b_sph);
                    vec3 limb_dir = normalize(limb_p);
                    float sun_limb = smoothstep(-0.25, 0.45, dot(limb_dir, l_p));
                    float atmo_halo = exp(-max(d_limb, 0.0) * 26.0) * sun_limb * mix(0.65, 0.42, day_t) * p_att;
                    col += vec3(0.24, 0.52, 0.96) * atmo_halo;
                }
            }

            // 2) Arkada boyutsal Incursion yarığı (sabit Gün 0 boyutu, sadece gezegen dışındaki piksellerde)
            if (!hit_planet) {
                float ra = 0.45;
                float cra = cos(ra), sra = sin(ra);
                vec2 r_uv = vec2(rift_p.x * cra + rift_p.y * sra, -rift_p.x * sra + rift_p.y * cra);
                if (abs(r_uv.x) < 2.55 && abs(r_uv.y) < 1.35) {
                    const float Q_STEP = 0.052;
                    vec2 q_uv = (floor(r_uv / Q_STEP) + 0.5) * Q_STEP;
                    float q_rnd = hash31(vec3(floor(r_uv / Q_STEP), p_seed * 0.031));
                    float q_n1 = vnoise2(vec2(q_uv.x * 2.8, 1.7 + s0 * 5.0));
                    float q_n2 = vnoise2(vec2(q_uv.x * 6.5 - 3.1, q_uv.y * 4.2 + s1 * 7.0));
                    float end_t = clamp(1.0 - pow(abs(q_uv.x) / 2.25, 1.65), 0.0, 1.0);
                    float jag = (q_n1 - 0.5) * 0.24 + (q_n2 - 0.5) * 0.14;
                    float half_w = 0.44 * pow(end_t, 1.25) + jag * end_t * 0.55;
                    float d_edge = abs(q_uv.y) - half_w;

                    if (end_t > 0.02 && d_edge < 0.0) {
                        float deep_t = smoothstep(-0.02, -0.22, d_edge);
                        float neb = fbm_cloud(rd.xy * 18.0 + vec2(rd.z * 12.0, s0 * 5.0));
                        float star_d = step(0.968, q_rnd);
                        vec3 deep_stars = star_layer(rd, 130.0, time, 1.8) + star_layer(rd, 240.0, time, 1.1);
                        vec3 void_col = vec3(0.0008, 0.0005, 0.0025)
                            + vec3(0.022, 0.006, 0.052) * neb * deep_t
                            + deep_stars
                            + vec3(0.85, 0.72, 1.0) * star_d * 0.85;
                        float inner_glow = exp(d_edge * 26.0);
                        void_col += mix(vec3(1.85, 0.28, 1.45), vec3(2.9, 1.18, 0.24), inner_glow) * inner_glow * 0.88;
                        float void_mask = smoothstep(0.0, -0.022, d_edge) * smoothstep(0.01, 0.12, end_t);
                        col = mix(col, void_col, void_mask * 0.995 * p_att);
                    }

                    if (end_t > 0.01 && d_edge >= -0.015 && d_edge < 0.52) {
                        float edge_out = smoothstep(-0.02, 0.02, d_edge);
                        float hot_band = exp(-pow((d_edge - 0.01) / 0.050, 2.0));
                        float mag_band = exp(-pow((d_edge - 0.12) / 0.13, 2.0));
                        vec3 edge_glow = vec3(2.9, 1.18, 0.24) * hot_band + vec3(1.95, 0.26, 1.55) * mag_band * 0.85;
                        col += edge_glow * end_t * edge_out * mix(0.78, 0.55, day_t) * p_att;

                        float shard_mask = smoothstep(0.04, 0.12, d_edge) * (1.0 - smoothstep(0.28, 0.50, d_edge))
                            * step(0.56, q_n2 * 0.65 + q_rnd * 0.35);
                        if (shard_mask > 0.01) {
                            vec3 shard_col = mix(vec3(0.24, 0.14, 0.34), vec3(0.56, 0.28, 0.64), hot_band);
                            col = mix(col, shard_col, shard_mask * 0.86 * end_t * p_att);
                        }
                    }

                    float bolt_env = end_t * exp(-max(d_edge, 0.0) * 5.2) * smoothstep(-0.03, 0.03, d_edge);
                    if (bolt_env > 0.05) {
                        float bolt_n = vnoise2(vec2(r_uv.x * 5.5 + time * 0.35, r_uv.y * 9.0 - time * 0.2));
                        float bolt_line = smoothstep(0.045, 0.0, abs(bolt_n - 0.5)) * step(0.18, bolt_n);
                        col += vec3(1.65, 0.78, 2.6) * bolt_line * bolt_env * 0.72 * p_att;
                    }
                }
            }
        }

        // Yüksek İrtifa Sirüs Bulutları (bulut modu kapalıyken çizilmez)
        if (pc.mode_pad.y > 0.5 && cam_y < 28000.0) {
            float hi_vis = 1.0 - smoothstep(14000.0, 28000.0, cam_y);
            float sun_fwd = clamp(dot(rd, sun_dir) * 0.5 + 0.5, 0.0, 1.0);
            vec3 cirrus_mid = mix(vec3(0.94, 0.97, 1.02), vec3(1.0, 0.99, 0.97), sun_fwd);
            vec3 cirrus_gold = mix(vec3(0.76, 0.44, 0.48), vec3(1.0, 0.64, 0.34), pow(sun_fwd, 1.4));
            vec3 cirrus_day = mix(cirrus_mid, cirrus_gold, sunset_t);
            cirrus_day = mix(cirrus_day, mix(vec3(0.92, 0.78, 0.66), vec3(1.02, 0.80, 0.50), pow(sun_fwd, 1.2)), golden_t * 0.28);
            vec3 cirrus_night = vec3(0.06, 0.09, 0.17);
            vec3 cloud_col = mix(cirrus_night, cirrus_day, day_t);

            // Katman 1: 9,200 m geniş sirrostratus / örs örtüsü
            float dy1 = 9200.0 - cam_y;
            if ((dy1 * rd.y) > 0.0 && abs(rd.y) > 0.03) {
                float t_c1 = dy1 / rd.y;
                if (t_c1 > 80.0 && t_c1 < 95000.0) {
                    vec2 c_uv1 = (scene.cam_pos_time.xz + rd.xz * t_c1) * 0.000075 + vec2(time * 0.011, time * 0.0045);
                    float cl1 = fbm_cloud(c_uv1);
                    float dist_fade1 = exp(-t_c1 * 0.000022);
                    float mask1 = smoothstep(0.48, 0.78, cl1) * smoothstep(0.03, 0.18, abs(rd.y)) * dist_fade1;
                    col = mix(col, cloud_col, mask1 * mix(0.10, 0.18, day_t) * hi_vis);
                }
            }
            // Katman 2: 10,600 m yüksek jet-stream sirüs şeritleri
            float dy2 = 10600.0 - cam_y;
            if ((dy2 * rd.y) > 0.0 && abs(rd.y) > 0.03) {
                float t_c2 = dy2 / rd.y;
                if (t_c2 > 80.0 && t_c2 < 110000.0) {
                    vec2 c_uv2 = (scene.cam_pos_time.xz + rd.xz * t_c2) * vec2(0.000045, 0.00018) + vec2(time * 0.018, -time * 0.006);
                    float wisp = fbm_cloud(c_uv2 * vec2(1.0, 2.4) + vec2(fbm_cloud(c_uv2) * 1.4, 0.0));
                    float cl2 = fbm_cloud(c_uv2) * 0.55 + wisp * 0.45;
                    float dist_fade2 = exp(-t_c2 * 0.000018);
                    float mask2 = smoothstep(0.48, 0.76, cl2) * smoothstep(0.04, 0.24, abs(rd.y)) * dist_fade2;
                    vec3 cirrus_col = mix(cloud_col * 1.08, vec3(1.25, 1.10, 0.88), pow(max(dot(rd, sun_dir), 0.0), 4.0) * 0.45);
                    col = mix(col, cirrus_col, mask2 * mix(0.14, 0.30, day_t) * hi_vis);
                }
            }
        }

        // Su altı gökyüzü: yukarıda Snell Penceresi (kırılmış gökyüzü konisi), çevrede koyu-teal tam iç yansıma (TIR)
        bool cam_in_water = (scene.planet_seed_params.w < -0.5);
        if (cam_in_water) {
            float uw_sub = (cam_y <= 64.5) ? smoothstep(64.20, 63.35, cam_y) : 1.0;
            if (uw_sub > 0.001) {
                float water_depth = (cam_y <= 64.5) ? max(64.0 - cam_y, 0.35) : 3.0;
                float depth_frac = clamp(water_depth / 38.0, 0.0, 1.0);

                // Su yüzeyi dalga normali (Snell penceresi kenarında organik dalga kırılımı)
                float proj_t = min(water_depth / max(abs(rd.y), 0.12), 48.0);
                vec2 surf_p = scene.cam_pos_time.xz + rd.xz * proj_t;
                float w_scale = smoothstep(0.05, 0.45, max(rd.y, 0.0));
                float rip1 = sin(surf_p.x * 0.85 + time * 1.9 + cos(surf_p.y * 0.72 - time * 1.4));
                float rip2 = cos(surf_p.y * 1.15 - time * 1.6 + sin(surf_p.x * 0.95 + time * 1.7));
                float rip_n = (vnoise2(surf_p * 0.42 + vec2(time * 0.55, -time * 0.38)) - 0.5) * 2.0;
                vec2 wave_grad = vec2(rip1 * 0.055 + rip_n * 0.045, rip2 * 0.055 - rip_n * 0.040) * w_scale;
                vec3 n_surf = normalize(vec3(wave_grad.x, 1.0, wave_grad.y));

                // Derin okyanus tam iç yansıma (TIR) ve uçurum renk gradyanı
                vec3 tir_day_hi = vec3(0.016, 0.135, 0.190);
                vec3 tir_day_mid = vec3(0.007, 0.068, 0.115);
                vec3 tir_day_lo = vec3(0.002, 0.020, 0.044);
                vec3 tir_night = vec3(0.0015, 0.006, 0.014);
                vec3 tir_base = mix(tir_day_lo, tir_day_mid, smoothstep(-0.55, 0.15, rd.y));
                tir_base = mix(tir_base, tir_day_hi, smoothstep(0.15, 0.65, rd.y));
                // Üst yüzeyde hafif dalga parıltısı (tam iç yansıma tavan dokusu)
                float tir_shimmer = (0.86 + 0.28 * clamp((rip1 * rip2) * 0.5 + 0.5, 0.0, 1.0)) * smoothstep(0.0, 0.35, rd.y);
                tir_base *= mix(1.0, tir_shimmer, 0.55);
                tir_base = mix(tir_night, tir_base, day_t) * exp(-water_depth * vec3(0.028, 0.012, 0.008));

                // Su altı ileri güneş saçılımı
                float uw_sdot = max(dot(rd, sun_dir), 0.0);
                vec3 uw_scatter = mix(vec3(0.04, 0.22, 0.28), vec3(0.12, 0.42, 0.48), exp(-water_depth * 0.06))
                    * pow(uw_sdot, 5.0) * day_t * (1.0 - precip_overcast * 0.7) * 0.55;
                vec3 uw_col = tir_base + uw_scatter;

                // Snell Penceresi: kritik açı (~48.6°, cos_c ≈ 0.661) içinden kırılan parlak gökyüzü konisi
                if (rd.y > 0.0) {
                    const float COS_CRIT = 0.6614;
                    float cos_i = dot(rd, n_surf);
                    vec3 refr_rd = refract(rd, -n_surf, 1.333);
                    if (dot(refr_rd, refr_rd) > 0.001) {
                        vec3 sky_rd = normalize(refr_rd);
                        vec3 refr_sky = compute_rayleigh_mie_sky(
                            sky_rd,
                            sun_dir,
                            fog_lin,
                            day_t,
                            sunset_t,
                            twilight_t,
                            1.0,
                            precip_overcast,
                            scene.wind_params.w
                        );
                        // Kırılmış güneş parıltısı (su yüzeyinden süzülen parlak güneş halkası)
                        if (sun_dir.y > -0.06) {
                            float rsdot = max(dot(sky_rd, sun_dir), 0.0);
                            float halo_att = mix(1.0, 0.20, precip_overcast);
                            vec3 s_col = mix(vec3(1.0, 0.88, 0.68), vec3(1.0, 0.48, 0.20), sunset_t);
                            refr_sky += s_col * pow(rsdot, 8.0) * 0.65 * halo_att;
                            refr_sky += vec3(1.0, 0.96, 0.85) * pow(rsdot, 72.0) * 1.85 * halo_att;
                        }
                        // Beer-Lambert su sütunu soğurması + yüzey geçirgenliği
                        vec3 col_absorb = exp(-water_depth * vec3(0.036, 0.011, 0.006));
                        refr_sky = refr_sky * col_absorb * mix(1.22, 0.88, depth_frac);
                        // Kırılan gökyüzüne hafif turkuaz yüzey parlaklığı
                        refr_sky += vec3(0.025, 0.11, 0.14) * day_t * exp(-water_depth * 0.05);

                        float win_t = clamp((cos_i - COS_CRIT) / (1.0 - COS_CRIT), 0.0, 1.0);
                        float fresnel_tir = 0.02 + 0.98 * pow(1.0 - win_t, 3.0);
                        uw_col = mix(refr_sky, uw_col, clamp(fresnel_tir, 0.0, 1.0));
                    }

                    // Snell Penceresi kenarında ışıldayan dalga kırılım halkası
                    float rim_band = exp(-pow((cos_i - COS_CRIT) / 0.055, 2.0));
                    float rim_sparkle = 0.55 + 0.45 * clamp(rip1 * 0.5 + rip2 * 0.5 + 0.5, 0.0, 1.0);
                    vec3 rim_col = mix(vec3(0.04, 0.16, 0.22), vec3(0.28, 0.78, 0.86), day_t);
                    uw_col += rim_col * rim_band * rim_sparkle * exp(-water_depth * 0.045) * 0.42;
                }

                col = mix(col, uw_col, uw_sub);
            }
        }

        // Analitik Sonsuz Okyanus Düzlemi (y = 64.0 m): L3 chunk karesinin bittiği yerde deniz asla kare kutu gibi kesilmez!
        if (cam_y > 64.02 && rd.y < -0.0004 && scene.planet_seed_params.w > -0.5) {
            float t_sea = (64.0 - cam_y) / rd.y;
            vec2 hit_xz = scene.cam_pos_time.xz + rd.xz * t_sea;
            float sea_dist_fade = 1.0 / (1.0 + t_sea * 0.0014);
            vec2 w_dir = vec2(0.84, 0.54);
            vec2 w_drift = w_dir * (time * 0.85);
            vec2 wp = hit_xz * 0.14 - w_drift;
            float n1 = vnoise2(wp * 0.42 + vec2(time * 0.12, -time * 0.08));
            float n2 = vnoise2(wp * 1.15 - vec2(time * 0.18, time * 0.14));
            float nx = (n1 - 0.5) * 0.055 + (n2 - 0.5) * 0.030;
            float nz = (n2 - 0.5) * 0.055 - (n1 - 0.5) * 0.030;
            vec3 wn_sea = normalize(vec3(nx * sea_dist_fade, 1.0, nz * sea_dist_fade));

            vec3 view_dir = -rd;
            float ndotv = max(dot(wn_sea, view_dir), 0.001);
            float fresnel = 0.02 + 0.98 * pow(1.0 - ndotv, 5.0);
            vec3 refl_rd = reflect(rd, wn_sea);
            refl_rd.y = max(refl_rd.y, 0.01);
            vec3 refl_sky = compute_rayleigh_mie_sky(
                normalize(refl_rd),
                sun_dir,
                fog_lin,
                day_t,
                sunset_t,
                twilight_t,
                atmo_vis,
                precip_overcast,
                scene.wind_params.w
            ) * mix(0.65, 0.96, day_t);

            // voxel_mesh.frag deep_col/mid_col ile birebir uyumlu derin okyanus rengi -> 0 dikiş!
            vec3 mid_sea = mix(vec3(0.005, 0.036, 0.046), vec3(0.014, 0.42, 0.44), day_t);
            vec3 deep_sea = mix(vec3(0.002, 0.014, 0.032), vec3(0.005, 0.095, 0.195), day_t);
            float shoal_mac = vnoise2(hit_xz * 0.008) * 0.65 + vnoise2(hit_xz * 0.025) * 0.35;
            vec3 sea_body = mix(deep_sea, mid_sea, clamp(0.21 + shoal_mac * 0.14, 0.0, 1.0));

            vec3 sea_col = mix(sea_body, refl_sky, clamp(fresnel * 0.84, 0.0, 0.88));
            if (sun_dir.y > -0.04) {
                vec3 hv_raw = sun_dir + view_dir;
                float hv_len = length(hv_raw);
                vec3 half_v = (hv_len > 1e-5) ? (hv_raw / hv_len) : wn_sea;
                float ndoth = max(dot(wn_sea, half_v), 0.0);
                vec3 sun_c = mix(vec3(1.0, 0.92, 0.78), vec3(1.0, 0.56, 0.28), sunset_t);
                sun_c = mix(sun_c, vec3(1.03, 0.86, 0.56), golden_t * 0.34);
                float spec = pow(ndoth, 180.0) * 1.15 + pow(ndoth, 28.0) * 0.16;
                sea_col += sun_c * spec * day_t * (1.0 - precip_overcast * 0.85);
            }

            // Ufka doğru atmosferik sisle parlak ufuk gökyüzüne pürüzsüz erime (ground_fog kararması yok!)
            float base_sigma = max(scene.fog_color_density.w, 0.00018);
            float alt_t = smoothstep(140.0, 480.0, cam_y);
            float fog_t = 1.0 - exp(-max(t_sea - 95.0, 0.0) * base_sigma * mix(0.82, 1.12, alt_t));
            float hor_band = mix(-0.048, -0.135, alt_t);
            float hor_blend = smoothstep(hor_band, -0.0005, rd.y);
            vec3 sea_final = mix(sea_col, col, clamp(max(fog_t, hor_blend), 0.0, 1.0));
            col = sea_final;
        }

        float cave_sky_t = smoothstep(10.0, 24.0, scene.planet_seed_params.w);
        if (cave_sky_t > 0.001) {
            col = mix(col, fog_lin, cave_sky_t);
        }

        // Lineer HDR çıkış: tonemap ve gamma 2.2 yalnızca post_process.frag içinde uygulanır!
        out_color = vec4(max(col, vec3(0.0)), 1.0);
        return;
}
