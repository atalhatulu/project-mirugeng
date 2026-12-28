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
    vec4 ghost_box_meta;
    vec4 ghost_box_centers[32];
    vec4 ghost_box_halfs[32];
} scene;

layout(std430, set = 0, binding = 1) readonly buffer HudOverlay {
    uint hud_data[];
};

layout(set = 0, binding = 3) uniform sampler2D depth_tex;

layout(push_constant) uniform OverlayPush {
    vec4 mode_pad; // x: 0.0 = sky pass, 1.0 = hud+crosshair pass
    uvec4 cascade_pad;
} pc;

layout(location = 0) out vec4 out_color;

vec4 decode_gameplay_hud(uint code) {
    if (code == 1u) return vec4(0.06, 0.08, 0.12, 0.44);
    if (code == 2u) return vec4(0.02, 0.03, 0.05, 0.72);
    if (code == 3u) return vec4(0.97, 0.98, 1.00, 1.0);
    if (code == 4u) return vec4(1.00, 0.86, 0.36, 1.0);
    if (code == 5u) return vec4(0.46, 0.92, 0.56, 1.0);
    if (code == 6u) return vec4(0.11, 0.13, 0.17, 0.48);
    if (code == 7u) return vec4(0.22, 0.26, 0.34, 0.64);
    if (code == 8u) return vec4(1.00, 1.00, 1.00, 0.32);
    if (code == 9u) return vec4(0.92, 0.30, 0.28, 1.0);
    if (code == 10u) return vec4(0.08, 0.10, 0.14, 0.52);
    if (code == 11u) return vec4(0.32, 0.82, 0.98, 1.0);
    if (code == 12u) return vec4(0.72, 0.76, 0.84, 0.88);
    if (code == 13u) return vec4(0.05, 0.06, 0.09, 0.68);
    if (code >= 16u && code <= 35u) {
        const vec3 MAP_PAL[20] = vec3[20](
            vec3(0.04, 0.14, 0.34), // 16: Derin okyanus
            vec3(0.09, 0.30, 0.50), // 17: Sığ su
            vec3(0.14, 0.52, 0.58), // 18: Kıyı/resif
            vec3(0.76, 0.86, 0.95), // 19: Deniz buzu
            vec3(0.94, 0.96, 1.00), // 20: Kar
            vec3(0.45, 0.42, 0.34), // 21: Tundra
            vec3(0.14, 0.34, 0.16), // 22: Tayga / koyu ağaç tacı
            vec3(0.30, 0.56, 0.20), // 23: Çayır / ova
            vec3(0.18, 0.46, 0.14), // 24: Orman / canlı ağaç tacı
            vec3(0.58, 0.54, 0.26), // 25: Savan
            vec3(0.84, 0.74, 0.50), // 26: Kum / kumsal
            vec3(0.66, 0.44, 0.28), // 27: Toprak / kanyon
            vec3(0.48, 0.46, 0.44), // 28: Kaya / dağ
            vec3(0.26, 0.36, 0.48), // 29: Kontur / ızgara
            vec3(0.96, 0.24, 0.18), // 30: Kırmızı vurgu
            vec3(0.98, 0.62, 0.16), // 31: Turuncu vurgu
            vec3(0.22, 0.84, 0.96), // 32: Camgöbeği vurgu
            vec3(0.22, 0.26, 0.34), // 33: Koyu taş
            vec3(0.36, 0.44, 0.32), // 34: Yosunlu kaya
            vec3(0.68, 0.30, 0.78)  // 35: Mor vurgu
        );
        return vec4(MAP_PAL[code - 16u], 0.96);
    }
    if (code >= 40u && code <= 52u) {
        const vec3 ICON_PAL[13] = vec3[13](
            vec3(0.68, 0.48, 0.28), // 40: wood plank
            vec3(0.38, 0.24, 0.14), // 41: dark bark
            vec3(0.58, 0.60, 0.64), // 42: stone grey
            vec3(0.38, 0.40, 0.44), // 43: stone dark
            vec3(0.30, 0.72, 0.28), // 44: grass green
            vec3(0.88, 0.78, 0.52), // 45: sand gold
            vec3(0.24, 0.25, 0.30), // 46: basalt dark
            vec3(0.92, 0.96, 1.00), // 47: snow white
            vec3(1.00, 0.56, 0.14), // 48: flame orange
            vec3(1.00, 0.92, 0.38), // 49: flame yellow
            vec3(0.26, 0.94, 0.56), // 50: emerald glow
            vec3(0.32, 0.76, 1.00), // 51: cool crystal
            vec3(0.76, 0.80, 0.86)  // 52: iron/tool steel
        );
        return vec4(ICON_PAL[code - 40u], 1.0);
    }
    return vec4(0.0);
}

// Derinlik örtmesi: hologram ön yüzeyi sahne derinliğinin arkasındaysa (yerin altında/duvar arkasında)
// kırmızı uyarı rengi + yarı saydam X-ray hayalet olarak göster.
float depth_occ(float t_front, float scene_dist) {
    return smoothstep(0.02, 0.08, t_front - scene_dist);
}

float depth_vis(float t_front, float scene_dist) {
    return mix(1.0, 0.44, depth_occ(t_front, scene_dist));
}

vec3 shade_buried(vec3 col, float t_front, float scene_dist, float t_anim) {
    float occ = depth_occ(t_front, scene_dist);
    float warn_pulse = 0.78 + 0.22 * sin(t_anim * 6.5);
    vec3 warn_red = vec3(1.0, 0.16, 0.12) * warn_pulse;
    return mix(col, warn_red, occ * 0.90);
}

// `BUILD_MATERIALS` (`0..=19`) ile birebir eşleşen gerçekçi blok önizleme rengi
vec3 build_mat_color(uint mat_code) {
    if (mat_code == 0u) return vec3(0.56, 0.56, 0.55); // STONE
    if (mat_code == 1u) return vec3(0.50, 0.36, 0.24); // WOOD
    if (mat_code == 2u) return vec3(0.76, 0.42, 0.28); // RED_SANDSTONE
    if (mat_code == 3u) return vec3(0.32, 0.33, 0.36); // BASALT
    if (mat_code == 4u) return vec3(0.42, 0.32, 0.24); // DIRT
    if (mat_code == 5u) return vec3(0.28, 0.54, 0.24); // GRASS
    if (mat_code == 6u) return vec3(0.78, 0.70, 0.50); // SAND
    if (mat_code == 7u) return vec3(0.88, 0.92, 0.98); // SNOW
    if (mat_code == 8u) return vec3(0.52, 0.78, 0.96); // PACKED_ICE
    if (mat_code == 9u) return vec3(1.00, 0.52, 0.16); // CAMPFIRE_EMBER
    if (mat_code == 10u) return vec3(0.88, 0.94, 1.00); // CRYSTAL / MIRROR
    if (mat_code == 11u) return vec3(0.52, 0.90, 0.96); // PRISM
    if (mat_code == 12u) return vec3(0.22, 0.23, 0.26); // COAL_ORE
    if (mat_code == 13u) return vec3(0.68, 0.50, 0.38); // IRON_ORE
    if (mat_code == 14u) return vec3(0.84, 0.46, 0.24); // COPPER_ORE
    if (mat_code == 15u) return vec3(0.94, 0.76, 0.22); // GOLD_ORE
    if (mat_code == 16u) return vec3(0.24, 0.88, 0.98); // CRYSTAL_ORE
    if (mat_code == 17u) return vec3(0.26, 0.27, 0.32); // DEEPSLATE
    if (mat_code == 18u) return vec3(0.52, 0.47, 0.39); // DRIPSTONE
    if (mat_code == 19u) return vec3(0.27, 0.92, 0.72); // GLOW_MUSHROOM
    return vec3(0.24, 0.84, 0.96);
}

// Gerçek 3B voksel raymarcher yardımcı fonksiyonları (elde tutulan alet, blok ve alevli meşale)
uint read_hud_byte(int x, int y) {
    uint idx = uint(y * 512 + x);
    return (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
}

float hash3_vox(ivec3 p) {
    vec3 q = fract(vec3(p) * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}

mat2 rot2d(float a) {
    float s = sin(a), c = cos(a);
    return mat2(c, -s, s, c);
}

// Referans görseldeki 3B voksel balta (16x24x16 yüksek çözünürlüklü voksel modeli):
// - Dikey 3x3 ahşap sap + alt dip çentiği + 2 grup koyu kahve deri kavrama sargısı
// - Başta X-şeklinde açık krem/bej ip sargısı ve 4 köşe boğumu
// - Sol tarafta kavisli, ince parlak ağızlı büyük taş/ahşap bıçak + sağ tarafta arka çekiç çıkıntısı
vec4 sample_held_axe_voxel(ivec3 p, int tier) {
    if (any(lessThan(p, ivec3(0))) || p.x >= 16 || p.y >= 24 || p.z >= 16) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);
    bool is_wood = (tier == 0);
    bool is_iron = (tier == 2);
    bool is_copper = (tier == 3);
    bool is_gold = (tier == 4);
    bool is_crystal = (tier == 5);

    // 1) Ana balta bıçağı (sol / -X tarafı: x = 2..7, y = 14..22)
    vec3 blade_mid  = is_crystal ? vec3(0.24, 0.92, 1.00) : (is_gold ? vec3(0.98, 0.80, 0.22) : (is_copper ? vec3(0.84, 0.46, 0.24) : (is_iron ? vec3(0.54, 0.58, 0.64) : (is_wood ? vec3(0.58, 0.39, 0.21) : vec3(0.45, 0.48, 0.52)))));
    vec3 blade_dark = is_crystal ? vec3(0.10, 0.56, 0.72) : (is_gold ? vec3(0.76, 0.54, 0.10) : (is_copper ? vec3(0.58, 0.28, 0.13) : (is_iron ? vec3(0.36, 0.40, 0.46) : (is_wood ? vec3(0.44, 0.28, 0.14) : vec3(0.34, 0.37, 0.41)))));
    vec3 blade_edge = is_crystal ? vec3(0.72, 0.98, 1.00) : (is_gold ? vec3(1.00, 0.94, 0.56) : (is_copper ? vec3(0.96, 0.66, 0.42) : (is_iron ? vec3(0.76, 0.80, 0.86) : (is_wood ? vec3(0.76, 0.56, 0.32) : vec3(0.74, 0.78, 0.82)))));
    if (p.x >= 2 && p.x <= 7 && p.y >= 14 && p.y <= 22 && p.z >= 7 && p.z <= 9) {
        bool in_blade = false;
        bool is_edge = false;
        if (p.x == 7 && p.y >= 16 && p.y <= 20) {
            in_blade = true;
        } else if (p.x == 6 && p.y >= 15 && p.y <= 21) {
            in_blade = true;
            is_edge = (p.y == 15 || p.y == 21);
        } else if (p.x == 5 && p.y >= 14 && p.y <= 22) {
            in_blade = (p.z == 8) || (p.y >= 15 && p.y <= 21);
            is_edge = (p.y == 14 || p.y == 22);
        } else if (p.x == 4 && p.y >= 14 && p.y <= 22) {
            in_blade = (p.z == 8) || (p.y >= 16 && p.y <= 20);
            is_edge = (p.y <= 15 || p.y >= 21);
        } else if (p.x == 3 && p.y >= 15 && p.y <= 21 && p.z == 8) {
            in_blade = true;
            is_edge = true;
        } else if (p.x == 2 && p.y >= 16 && p.y <= 20 && p.z == 8) {
            in_blade = true;
            is_edge = true;
        }
        if (in_blade) {
            vec3 c = is_edge ? blade_edge : mix(blade_mid, blade_dark, n * 0.65);
            float mat_a = (!is_wood && is_edge) ? 3.0 : 1.0;
            return vec4(c, mat_a);
        }
    }

    // 2) Arka küt çekiç çıkıntısı (sağ / +X tarafı: x = 11..13, y = 17..19)
    if (p.x >= 11 && p.x <= 13 && p.y >= 17 && p.y <= 19 && p.z >= 7 && p.z <= 9) {
        bool in_back = (p.x == 11)
            || (p.x == 12 && (p.z == 8 || p.y == 18))
            || (p.x == 13 && p.y == 18 && p.z == 8);
        if (in_back) {
            bool is_tip = (p.x == 13 || (p.x == 12 && p.y == 19));
            vec3 c = is_tip ? blade_edge : mix(blade_mid, blade_dark, n * 0.55);
            return vec4(c, (!is_wood && is_tip) ? 3.0 : 1.0);
        }
    }

    // 3) Üst kafa bağlantısı: X-şeklinde açık krem/bej ip sargısı + 4 köşe boğumu (y = 16..21)
    vec3 rope_light = vec3(0.84, 0.72, 0.46);
    vec3 rope_mid   = vec3(0.70, 0.56, 0.34);
    vec3 rope_dark  = vec3(0.46, 0.34, 0.18);
    if (p.x >= 7 && p.x <= 11 && p.y >= 16 && p.y <= 21 && p.z >= 6 && p.z <= 10) {
        int dx = p.x - 9;
        int dy = p.y - 18;
        // Ön/arka yüzlerde (z = 6 veya z = 10) kabartmalı X-ip çaprazı + orta düğüm
        if ((p.z == 6 || p.z == 10) && abs(dx) <= 1 && p.y >= 16 && p.y <= 20) {
            bool on_x = (dx == dy) || (dx == -dy) || (dx == 0 && dy == 0);
            bool top_band = (p.y == 20 && abs(dx) <= 1);
            if (on_x || top_band) {
                vec3 rc = (dx == 0 && dy == 0) ? rope_light : mix(rope_light, rope_mid, n * 0.55);
                return vec4(rc, 1.0);
            }
        }
        // Sol/sağ yan köşe boğumları (x = 7 veya x = 11, y = 16, 17, 20)
        if ((p.x == 7 || p.x == 11) && p.z >= 7 && p.z <= 9 && (p.y == 16 || p.y == 20)) {
            return vec4(mix(rope_light, rope_mid, n * 0.5), 1.0);
        }
        // Sap üst başlık halkası (y = 20 yatay bej ip, y = 21 ahşap başlık)
        if (p.x >= 8 && p.x <= 10 && p.z >= 7 && p.z <= 9) {
            if (p.y == 20) {
                return vec4(mix(rope_light, rope_mid, n * 0.45), 1.0);
            }
            if (p.y == 18 && p.x == 9) {
                return vec4(rope_dark, 1.0);
            }
        }
    }

    // 4) Dikey ahşap sap (x = 8..10, z = 7..9, y = 1..21) + alt dip çentiği + koyu deri sargı
    bool pommel = (p.x == 7 && p.y >= 2 && p.y <= 3 && p.z >= 7 && p.z <= 9);
    if (pommel) {
        return vec4(mix(vec3(0.56, 0.36, 0.19), vec3(0.42, 0.25, 0.13), n * 0.6), 1.0);
    }
    if (p.x >= 8 && p.x <= 10 && p.z >= 7 && p.z <= 9 && p.y >= 1 && p.y <= 21) {
        // Koyu kahverengi deri kavrama sargısı (2 grup yatay şerit: y = 4..7 ve y = 9..13)
        bool leather_dark = (p.y == 4 || p.y == 6 || p.y == 9 || p.y == 11 || p.y == 13);
        bool leather_mid  = (p.y == 5 || p.y == 10 || p.y == 12);
        if (leather_dark) {
            return vec4(mix(vec3(0.24, 0.14, 0.08), vec3(0.18, 0.10, 0.06), n * 0.55), 1.0);
        }
        if (leather_mid) {
            return vec4(mix(vec3(0.36, 0.22, 0.12), vec3(0.29, 0.17, 0.09), n * 0.55), 1.0);
        }
        // Ahşap sap: ortada sıcak açık şerit, kenarlarda daha koyu damar (görseldeki 3 şeritli sap)
        bool center_strip = (p.x == 9 && (p.z == 7 || p.z == 9)) || (p.z == 8 && (p.x == 8 || p.x == 10));
        vec3 w_light = vec3(0.68, 0.45, 0.24);
        vec3 w_mid   = vec3(0.55, 0.35, 0.18);
        vec3 w_dark  = vec3(0.42, 0.26, 0.13);
        vec3 wc = center_strip ? mix(w_light, w_mid, n * 0.45) : mix(w_mid, w_dark, n * 0.55);
        return vec4(wc, 1.0);
    }
    return vec4(0.0);
}

// 1. görseldeki 3B voksel Meşale (16x24x16):
// - Konik genişleyen yivli ahşap sap + ortada çapraz deri sargı
// - Taçlı/mazgallı koyu demir ateş çanağı + içinde parlayan kor topu
// - Çok katmanlı sivri voksel alev dili + tepede yükselen mini kıvılcım küpleri
vec4 sample_held_torch_voxel(ivec3 p, float t) {
    if (any(lessThan(p, ivec3(0))) || p.x >= 16 || p.y >= 24 || p.z >= 16) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);

    // 1) Konik genişleyen ahşap gövde (y = 0..11) + deri sargı (y = 3..6)
    if (p.y >= 0 && p.y <= 11) {
        bool in_shaft = (p.y <= 7)
            ? (p.x >= 7 && p.x <= 8 && p.z >= 7 && p.z <= 8)
            : (p.x >= 6 && p.x <= 9 && p.z >= 6 && p.z <= 9);
        // Geçiş katmanı (y = 8..9) hafif genişleme + köşeler yumuşatılmış
        if (p.y == 8 || p.y == 9) {
            bool corner = (p.x == 6 || p.x == 9) && (p.z == 6 || p.z == 9);
            if (corner) in_shaft = false;
        }
        if (in_shaft) {
            // Ortada koyu kahve çapraz bez/deri kavrama sargısı (y = 3..6)
            if (p.y >= 3 && p.y <= 6) {
                bool band = ((p.y + p.x) & 1) == 0;
                vec3 wrap_c = band ? vec3(0.32, 0.20, 0.11) : vec3(0.22, 0.13, 0.07);
                return vec4(mix(wrap_c, wrap_c * 0.78, n * 0.5), 1.0);
            }
            // Yivli sıcak ahşap sap
            bool stripe = (p.x == 7 || p.x == 8) && (p.z == 6 || p.z == 9);
            vec3 w_a = stripe ? vec3(0.66, 0.44, 0.23) : vec3(0.50, 0.32, 0.16);
            return vec4(mix(w_a, w_a * 0.74, n * 0.55), 1.0);
        }
    }

    // 2) Taçlı/mazgallı koyu demir ateş çanağı (y = 11..14)
    if (p.y >= 11 && p.y <= 14 && p.x >= 5 && p.x <= 10 && p.z >= 5 && p.z <= 10) {
        bool is_corner = (p.x == 5 || p.x == 10) && (p.z == 5 || p.z == 10);
        bool is_rim = (p.x == 5 || p.x == 10 || p.z == 5 || p.z == 10);
        bool in_bowl = false;
        if (p.y == 11 && p.x >= 6 && p.x <= 9 && p.z >= 6 && p.z <= 9) {
            in_bowl = true;
        } else if (p.y == 12 && !is_corner) {
            in_bowl = true;
        } else if (p.y == 13) {
            in_bowl = is_rim || (p.x >= 6 && p.x <= 9 && p.z >= 6 && p.z <= 9);
        } else if (p.y == 14) {
            // Kale burcu gibi mazgal dişleri: 4 köşe + kenar ortaları
            bool crenel = is_corner || (is_rim && ((p.x == 7 || p.x == 8) || (p.z == 7 || p.z == 8)));
            in_bowl = crenel;
        }
        if (in_bowl) {
            vec3 iron = (p.y == 14) ? vec3(0.30, 0.30, 0.34) : vec3(0.20, 0.20, 0.24);
            return vec4(mix(iron, iron * 0.68, n * 0.6), 1.0);
        }
    }

    // 3) Çanağın içindeki parlayan kor topu (y = 14..17)
    if (p.y >= 14 && p.y <= 17) {
        vec3 qc = vec3(p) - vec3(7.5, 15.5, 7.5);
        float d_coal = length(qc);
        if (d_coal <= 1.95) {
            float glow = 0.85 + 0.15 * sin(t * 10.0 + n * 6.0);
            bool hot_crack = (n > 0.42);
            vec3 coal_c = hot_crack ? vec3(0.98, 0.46, 0.10) * 1.15 : vec3(0.46, 0.20, 0.08);
            return vec4(coal_c * glow, hot_crack ? 2.0 : 1.0);
        }
    }

    // 4) Çok katmanlı sivri voksel alev dili (y = 15..22) + yükselen kıvılcımlar (y = 20..23)
    if (p.y >= 15 && p.y <= 23) {
        float h_f = float(p.y - 15) / 7.5;
        float sway_x = sin(t * 11.0 + float(p.y) * 0.9) * 0.65 * h_f;
        float sway_z = cos(t * 9.2 + float(p.y) * 0.8) * 0.55 * h_f;
        vec2 fc = vec2(7.5 + sway_x, 7.5 + sway_z);
        float d = length(vec2(float(p.x), float(p.z)) - fc);
        float max_r = mix(2.55, 0.45, clamp(h_f, 0.0, 1.0)) * (0.88 + 0.20 * sin(t * 14.0 + float(p.y) * 1.4));
        if (p.y <= 22 && d < max_r) {
            float core_t = clamp(d / max(max_r, 0.01), 0.0, 1.0);
            vec3 c_inner = vec3(1.00, 0.92, 0.36);
            vec3 c_mid   = vec3(1.00, 0.56, 0.10);
            vec3 c_outer = vec3(0.95, 0.24, 0.04);
            vec3 fc_col = mix(mix(c_inner, c_mid, clamp(core_t * 1.4, 0.0, 1.0)), c_outer, smoothstep(0.45, 1.0, max(core_t, h_f * 0.85)));
            return vec4(fc_col * 1.28, 2.0);
        }
        // Tepede yükselen 3 adet mini voksel kıvılcım
        int sp1_y = 20 + int(mod(floor(t * 5.0), 4.0));
        int sp2_y = 19 + int(mod(floor(t * 4.2 + 2.0), 5.0));
        if ((p.y == sp1_y && p.x == 6 && p.z == 7) || (p.y == sp2_y && p.x == 9 && p.z == 8)) {
            return vec4(vec3(1.0, 0.78, 0.22) * 1.35, 2.0);
        }
    }
    return vec4(0.0);
}

// 2. görseldeki 3B voksel Kazma (16x24x16):
// - Dikey ahşap sap + koyu deri kavrama + bej X-ip bağlama + çift taraflı kavisli sivri kazma başı
vec4 sample_held_pickaxe_voxel(ivec3 p, int tier) {
    if (any(lessThan(p, ivec3(0))) || p.x >= 16 || p.y >= 24 || p.z >= 16) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);
    bool is_wood = (tier == 0);
    bool is_iron = (tier == 2);
    bool is_copper = (tier == 3);
    bool is_gold = (tier == 4);
    bool is_crystal = (tier == 5);
    vec3 head_mid  = is_crystal ? vec3(0.24, 0.92, 1.00) : (is_gold ? vec3(0.98, 0.80, 0.22) : (is_copper ? vec3(0.84, 0.46, 0.24) : (is_iron ? vec3(0.54, 0.58, 0.64) : (is_wood ? vec3(0.58, 0.39, 0.21) : vec3(0.47, 0.50, 0.55)))));
    vec3 head_dark = is_crystal ? vec3(0.10, 0.56, 0.72) : (is_gold ? vec3(0.76, 0.54, 0.10) : (is_copper ? vec3(0.58, 0.28, 0.13) : (is_iron ? vec3(0.36, 0.40, 0.46) : (is_wood ? vec3(0.42, 0.27, 0.14) : vec3(0.34, 0.37, 0.42)))));
    vec3 head_edge = is_crystal ? vec3(0.72, 0.98, 1.00) : (is_gold ? vec3(1.00, 0.94, 0.56) : (is_copper ? vec3(0.96, 0.66, 0.42) : (is_iron ? vec3(0.76, 0.80, 0.86) : (is_wood ? vec3(0.76, 0.56, 0.32) : vec3(0.78, 0.82, 0.86)))));
    vec3 rope_c    = vec3(0.84, 0.72, 0.46);

    // 1) Kavisli çift uçlu kazma başı (x = 1..14, y = 15..20)
    if (p.y >= 15 && p.y <= 20 && p.x >= 1 && p.x <= 14 && p.z >= 7 && p.z <= 8) {
        int dx = abs(p.x * 2 - 15); // merkez 7.5'ten uzaklık (1, 3, 5, 7, 9, 11, 13)
        bool in_arc = false;
        bool is_tip = false;
        if (dx <= 5 && p.y >= 18 && p.y <= 20) {
            in_arc = true;
            is_tip = (p.y == 20);
        } else if (dx == 7 && p.y >= 17 && p.y <= 19) {
            in_arc = true;
            is_tip = (p.y == 19);
        } else if (dx == 9 && p.y >= 16 && p.y <= 19) {
            in_arc = (p.z == 7) || (p.y >= 17 && p.y <= 18);
            is_tip = (p.y == 19 || p.y == 16);
        } else if (dx == 11 && p.y >= 16 && p.y <= 18) {
            in_arc = true;
            is_tip = true;
        } else if (dx == 13 && p.y >= 15 && p.y <= 17 && p.z == 7) {
            in_arc = true;
            is_tip = true;
        }
        if (in_arc) {
            vec3 c = is_tip ? head_edge : mix(head_mid, head_dark, n * 0.6);
            return vec4(c, (!is_wood && is_tip) ? 3.0 : 1.0);
        }
    }

    // 2) Bej X-şeklinde ip bağlama sargısı (x = 6..9, y = 17..20, z = 6..9)
    if (p.x >= 6 && p.x <= 9 && p.y >= 17 && p.y <= 20 && p.z >= 6 && p.z <= 9) {
        if (p.z == 6 || p.z == 9) {
            int lx = p.x - 6;
            int ly = p.y - 17;
            if (lx == ly || lx == (3 - ly) || p.y == 17) {
                return vec4(mix(rope_c, rope_c * 0.78, n * 0.5), 1.0);
            }
        }
    }

    // 3) Dikey ahşap sap (x = 7..8, z = 7..8, y = 1..21) + koyu deri kavrama (y = 3..9)
    if (p.x >= 7 && p.x <= 8 && p.z >= 7 && p.z <= 8 && p.y >= 1 && p.y <= 21) {
        if (p.y >= 3 && p.y <= 9) {
            bool dark_band = ((p.y & 1) == 1);
            vec3 lc = dark_band ? vec3(0.24, 0.14, 0.08) : vec3(0.35, 0.21, 0.11);
            return vec4(mix(lc, lc * 0.78, n * 0.5), 1.0);
        }
        vec3 wc = (p.x == 7) ? vec3(0.64, 0.42, 0.22) : vec3(0.50, 0.32, 0.16);
        return vec4(mix(wc, wc * 0.76, n * 0.5), 1.0);
    }
    return vec4(0.0);
}

// 2. görseldeki 3B voksel Kürek (16x24x16):
// - Altta yatay ahşap T-kabza + koyu deri sargı + bej X-ip bağlama + üstte geniş sivri taş/ahşap kepçe
vec4 sample_held_shovel_voxel(ivec3 p, int tier) {
    if (any(lessThan(p, ivec3(0))) || p.x >= 16 || p.y >= 24 || p.z >= 16) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);
    bool is_wood = (tier == 0);
    bool is_iron = (tier == 2);
    bool is_copper = (tier == 3);
    bool is_gold = (tier == 4);
    bool is_crystal = (tier == 5);
    vec3 head_mid  = is_crystal ? vec3(0.24, 0.92, 1.00) : (is_gold ? vec3(0.98, 0.80, 0.22) : (is_copper ? vec3(0.84, 0.46, 0.24) : (is_iron ? vec3(0.54, 0.58, 0.64) : (is_wood ? vec3(0.58, 0.39, 0.21) : vec3(0.48, 0.51, 0.56)))));
    vec3 head_dark = is_crystal ? vec3(0.10, 0.56, 0.72) : (is_gold ? vec3(0.76, 0.54, 0.10) : (is_copper ? vec3(0.58, 0.28, 0.13) : (is_iron ? vec3(0.36, 0.40, 0.46) : (is_wood ? vec3(0.42, 0.27, 0.14) : vec3(0.34, 0.37, 0.42)))));
    vec3 head_edge = is_crystal ? vec3(0.72, 0.98, 1.00) : (is_gold ? vec3(1.00, 0.94, 0.56) : (is_copper ? vec3(0.96, 0.66, 0.42) : (is_iron ? vec3(0.76, 0.80, 0.86) : (is_wood ? vec3(0.76, 0.56, 0.32) : vec3(0.78, 0.82, 0.86)))));
    vec3 rope_c    = vec3(0.84, 0.72, 0.46);

    // 1) Geniş sivri kürek kepçesi (x = 4..11, y = 14..22, z = 7..9)
    if (p.y >= 14 && p.y <= 22 && p.x >= 4 && p.x <= 11 && p.z >= 7 && p.z <= 9) {
        int dx = abs(p.x * 2 - 15); // 1, 3, 5, 7
        int max_dx = (p.y <= 18) ? 7 : ((p.y == 19) ? 5 : ((p.y == 20) ? 5 : ((p.y == 21) ? 3 : 1)));
        if (dx <= max_dx) {
            bool is_rim = (dx == max_dx) || (p.y == 14) || (p.y >= 21);
            bool in_plate = (p.z == 7) || (is_rim && p.z == 8) || (dx <= 1 && p.y <= 16 && p.z == 8);
            if (in_plate) {
                bool is_tip = (p.y >= 20 && dx == max_dx) || (p.y == 22);
                vec3 c = is_tip ? head_edge : (is_rim ? head_dark : mix(head_mid, head_dark, n * 0.45));
                return vec4(c, (!is_wood && is_tip) ? 3.0 : 1.0);
            }
        }
    }

    // 2) Kepçe boynunda bej X-ip bağlama (x = 6..9, y = 12..14, z = 6..9)
    if (p.x >= 6 && p.x <= 9 && p.y >= 12 && p.y <= 14 && p.z >= 6 && p.z <= 9) {
        bool shell = (p.z == 6 || p.z == 9 || p.x == 6 || p.x == 9);
        if (shell && !(p.z == 6 && p.x == 6) && !(p.z == 9 && p.x == 9)) {
            return vec4(mix(rope_c, rope_c * 0.76, n * 0.5), 1.0);
        }
    }

    // 3) Alt yatay ahşap T-kabza (x = 5..10, y = 1..2, z = 7..8)
    if (p.y >= 1 && p.y <= 2 && p.x >= 5 && p.x <= 10 && p.z >= 7 && p.z <= 8) {
        vec3 wc = (p.y == 2) ? vec3(0.64, 0.42, 0.22) : vec3(0.48, 0.30, 0.15);
        return vec4(mix(wc, wc * 0.78, n * 0.5), 1.0);
    }

    // 4) Dikey ahşap sap (x = 7..8, z = 7..8, y = 2..15) + koyu deri kavrama (y = 5..9)
    if (p.x >= 7 && p.x <= 8 && p.z >= 7 && p.z <= 8 && p.y >= 2 && p.y <= 15) {
        if (p.y >= 5 && p.y <= 9) {
            bool dark_band = ((p.y & 1) == 1);
            vec3 lc = dark_band ? vec3(0.24, 0.14, 0.08) : vec3(0.35, 0.21, 0.11);
            return vec4(mix(lc, lc * 0.78, n * 0.5), 1.0);
        }
        vec3 wc = (p.x == 7) ? vec3(0.64, 0.42, 0.22) : vec3(0.50, 0.32, 0.16);
        return vec4(mix(wc, wc * 0.76, n * 0.5), 1.0);
    }
    return vec4(0.0);
}

// 2. görseldeki 3B voksel Kılıç (16x24x16):
// - Taş kabza topuzu + koyu deri sarılı kabza + taş uçlu ahşap siperlik ve X-ip + uzun oluklu namlu
vec4 sample_held_sword_voxel(ivec3 p, int tier) {
    if (any(lessThan(p, ivec3(0))) || p.x >= 16 || p.y >= 24 || p.z >= 16) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);
    bool is_wood = (tier == 0);
    bool is_iron = (tier == 2);
    bool is_copper = (tier == 3);
    bool is_gold = (tier == 4);
    bool is_crystal = (tier == 5);
    vec3 blade_mid  = is_crystal ? vec3(0.24, 0.92, 1.00) : (is_gold ? vec3(0.98, 0.80, 0.22) : (is_copper ? vec3(0.84, 0.46, 0.24) : (is_iron ? vec3(0.54, 0.58, 0.64) : (is_wood ? vec3(0.58, 0.39, 0.21) : vec3(0.50, 0.53, 0.58)))));
    vec3 blade_dark = is_crystal ? vec3(0.10, 0.56, 0.72) : (is_gold ? vec3(0.76, 0.54, 0.10) : (is_copper ? vec3(0.58, 0.28, 0.13) : (is_iron ? vec3(0.36, 0.40, 0.46) : (is_wood ? vec3(0.42, 0.26, 0.13) : vec3(0.34, 0.37, 0.42)))));
    vec3 blade_edge = is_crystal ? vec3(0.72, 0.98, 1.00) : (is_gold ? vec3(1.00, 0.94, 0.56) : (is_copper ? vec3(0.96, 0.66, 0.42) : (is_iron ? vec3(0.76, 0.80, 0.86) : (is_wood ? vec3(0.76, 0.56, 0.32) : vec3(0.80, 0.84, 0.88)))));
    vec3 rope_c     = vec3(0.84, 0.72, 0.46);

    // 1) Uzun taş/ahşap namlu (y = 9..22, x = 6..9, z = 7..8; dış kenarlar ince ve parlak keskin ağız)
    if (p.y >= 9 && p.y <= 22 && p.x >= 6 && p.x <= 9 && p.z >= 7 && p.z <= 8) {
        bool in_blade = false;
        bool is_edge = false;
        bool is_fuller = false;
        if (p.y <= 20) {
            bool outer_x = (p.x == 6 || p.x == 9);
            in_blade = !outer_x || (p.z == 8);
            is_edge = outer_x;
            is_fuller = (!outer_x && p.z == 8 && p.y >= 11 && p.y <= 18);
        } else if (p.y == 21) {
            in_blade = (p.x >= 7 && p.x <= 8 && p.z == 8);
            is_edge = true;
        } else if (p.y == 22) {
            in_blade = (p.x == 7 && p.z == 8);
            is_edge = true;
        }
        if (in_blade) {
            vec3 c = is_edge ? blade_edge : (is_fuller ? blade_dark : mix(blade_mid, blade_dark, n * 0.45));
            return vec4(c, (!is_wood && is_edge) ? 3.0 : 1.0);
        }
    }

    // 2) Geniş siperlik (crossguard: y = 7..8, x = 3..12) + ortada bej X-ip bağlama + taş uç kapaklar
    if (p.y >= 7 && p.y <= 8 && p.x >= 3 && p.x <= 12 && p.z >= 6 && p.z <= 9) {
        // Ortada kabartmalı X-ip
        if (p.x >= 6 && p.x <= 9 && (p.z == 6 || p.z == 9)) {
            bool on_x = (p.x == 6 && p.y == 7) || (p.x == 9 && p.y == 7)
                     || (p.x == 7 && p.y == 8) || (p.x == 8 && p.y == 8);
            if (on_x) {
                return vec4(mix(rope_c, rope_c * 0.78, n * 0.5), 1.0);
            }
        }
        if (p.z >= 7 && p.z <= 8) {
            bool stone_cap = (p.x <= 4 || p.x >= 11);
            if (stone_cap) {
                return vec4(mix(blade_mid, blade_dark, n * 0.55), 1.0);
            }
            vec3 gw = (p.y == 8) ? vec3(0.62, 0.40, 0.20) : vec3(0.46, 0.28, 0.14);
            return vec4(mix(gw, gw * 0.78, n * 0.5), 1.0);
        }
    }

    // 3) Koyu kahverengi deri sarılı kabza (y = 3..6, x = 7..8, z = 7..8)
    if (p.y >= 3 && p.y <= 6 && p.x >= 7 && p.x <= 8 && p.z >= 7 && p.z <= 8) {
        bool dark_band = ((p.y & 1) == 0);
        vec3 lc = dark_band ? vec3(0.24, 0.14, 0.08) : vec3(0.36, 0.22, 0.12);
        return vec4(mix(lc, lc * 0.78, n * 0.5), 1.0);
    }

    // 4) Alt taş/ahşap kabza topuzu (pommel: y = 1..2, x = 6..9, z = 7..8)
    if (p.y >= 1 && p.y <= 2 && p.x >= 6 && p.x <= 9 && p.z >= 7 && p.z <= 8) {
        bool edge = (p.x == 6 || p.x == 9);
        vec3 pc_col = edge ? blade_dark : blade_mid;
        return vec4(mix(pc_col, blade_dark, n * 0.5), 1.0);
    }
    return vec4(0.0);
}

// Yüksek çözünürlüklü (16x24x16) oyulmuş ahşap yay (recurve yay gövdesi, deri kabza, pirinç bilezikler, kiriş ve hazır ok)
vec4 sample_held_bow_voxel(ivec3 p, float t, float bow_pull) {
    if (any(lessThan(p, ivec3(0))) || any(greaterThanEqual(p, ivec3(16, 24, 16)))) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);
    // Yay gövdesi + recurve uçlar (p.z = 7..8)
    if (p.z >= 7 && p.z <= 8 && p.y >= 1 && p.y <= 22) {
        float dy = abs(float(p.y) - 11.5);
        float c_curve = pow(dy / 10.5, 1.75) * 6.2;
        float recurve = smoothstep(7.5, 10.5, dy) * 1.35;
        float bow_xf = 4.6 + c_curve - recurve;
        int bx = int(round(bow_xf));
        bool in_limb = (p.x == bx) || (dy < 8.0 && p.x == bx + 1);
        if (in_limb) {
            // Boynuz/kemik yay uçları (y = 1, 22)
            if (p.y == 1 || p.y == 22) {
                return vec4(mix(vec3(0.84, 0.78, 0.66), vec3(0.68, 0.62, 0.50), n * 0.6), 1.0);
            }
            // Pirinç bilezikler (kabza üst/alt)
            if (p.y == 8 || p.y == 15) {
                return vec4(mix(vec3(0.82, 0.64, 0.28), vec3(0.64, 0.46, 0.18), n * 0.5), 3.0);
            }
            // Dikişli koyu deri kabza (y = 9..14)
            if (p.y >= 9 && p.y <= 14) {
                bool stitch = ((p.y + p.z) & 1) == 0 && p.x == bx;
                vec3 leather = stitch ? vec3(0.46, 0.28, 0.15) : vec3(0.28, 0.16, 0.08);
                return vec4(mix(leather, leather * 0.78, n * 0.6), 1.0);
            }
            // Açık/koyu katmanlı yay ahşabı
            vec3 wood_a = vec3(0.62, 0.41, 0.21);
            vec3 wood_b = vec3(0.42, 0.26, 0.12);
            return vec4(mix(wood_a, wood_b, n * 0.55 + (p.x == bx + 1 ? 0.25 : 0.0)), 1.0);
        }
    }
    // Gerilebilir yay kirişi (z = 7, y = 2..21)
    if (p.z == 7 && p.y >= 2 && p.y <= 21) {
        float dy = abs(float(p.y) - 11.5);
        float pull_curve = max(0.0, 1.0 - dy / 10.0);
        int str_x = clamp(int(round(10.0 + bow_pull * 4.2 * pull_curve)), 10, 15);
        if (p.x == str_x) {
            return vec4(vec3(0.90, 0.87, 0.80), 1.0);
        }
    }
    // Yaya oturtulmuş 3B ok (kabza yanındaki ok yatağında: p.z = 8..9, gerildikçe +X geri çekilir)
    float _t_unused = t;
    int draw_shift = int(round(bow_pull * 3.8));
    int tip_x = 1 + draw_shift;
    int tail_x = min(10 + draw_shift, 15);
    if (p.y == 12 && p.z == 9 && p.x >= tip_x + 1 && p.x <= tail_x - 1) {
        return vec4(mix(vec3(0.62, 0.42, 0.22), vec3(0.46, 0.30, 0.14), n * 0.5), 1.0);
    }
    // Parlak çelik ok ucu (broadhead)
    if (p.z == 9 && ((p.x == tip_x && p.y == 12) || (p.x == tip_x + 1 && (p.y == 11 || p.y == 13)))) {
        return vec4(vec3(0.84, 0.88, 0.94), 3.0);
    }
    // Kuyruk tüyleri (sıcak kırmızı-krem ok tüyü)
    if (p.z >= 8 && p.z <= 10 && p.x >= tail_x - 2 && p.x <= tail_x && (p.y == 11 || p.y == 13)) {
        return vec4(mix(vec3(0.92, 0.34, 0.26), vec3(0.94, 0.86, 0.74), float(p.z - 8) * 0.5), 1.0);
    }
    return vec4(0.0);
}

// Yüksek çözünürlüklü (16x24x16) elde tutulan eşya seçici (Meşale, Balta, Kazma, Kürek, Kılıç, Yay)
// tier: 0 = Ahşap, 1 = Taş, 2 = Demir/Çelik, 3 = Bakır, 4 = Altın, 5 = Kristal
vec4 sample_held_hires_voxel(ivec3 p, uint item_id, float t, float bow_pull) {
    if (item_id == 10u) return sample_held_torch_voxel(p, t);
    if (item_id == 42u) return sample_held_bow_voxel(p, t, bow_pull);
    if (item_id == 13u || item_id == 16u || item_id == 26u || item_id == 51u || item_id == 57u || item_id == 62u) {
        int tier = (item_id == 16u) ? 0 : ((item_id == 26u) ? 2 : ((item_id == 51u) ? 3 : ((item_id == 57u) ? 4 : ((item_id == 62u) ? 5 : 1))));
        return sample_held_axe_voxel(p, tier);
    }
    if (item_id == 14u || item_id == 17u || item_id == 27u || item_id == 52u || item_id == 58u || item_id == 63u) {
        int tier = (item_id == 17u) ? 0 : ((item_id == 27u) ? 2 : ((item_id == 52u) ? 3 : ((item_id == 58u) ? 4 : ((item_id == 63u) ? 5 : 1))));
        return sample_held_pickaxe_voxel(p, tier);
    }
    if (item_id == 18u || item_id == 19u || item_id == 28u || item_id == 53u || item_id == 59u || item_id == 64u) {
        int tier = (item_id == 18u) ? 0 : ((item_id == 28u) ? 2 : ((item_id == 53u) ? 3 : ((item_id == 59u) ? 4 : ((item_id == 64u) ? 5 : 1))));
        return sample_held_shovel_voxel(p, tier);
    }
    if (item_id == 20u || item_id == 21u || item_id == 29u || item_id == 54u || item_id == 60u || item_id == 65u) {
        int tier = (item_id == 21u) ? 0 : ((item_id == 29u) ? 2 : ((item_id == 54u) ? 3 : ((item_id == 60u) ? 4 : ((item_id == 65u) ? 5 : 1))));
        return sample_held_sword_voxel(p, tier);
    }
    return vec4(0.0);
}

// 12x12x12 yerel voksel uzayında eşya geometrisi ve malzemesi:
// out.rgb = albedo/emissive renk, out.a = 0 (boş), 1 (mat voksel), 2 (emissive ateş/kristal), 3 (parlak ayna/buz)
vec4 sample_held_voxel(ivec3 p, uint item_id, float t, float bow_pull) {
    if (any(lessThan(p, ivec3(0))) || any(greaterThanEqual(p, ivec3(12)))) {
        return vec4(0.0);
    }
    float n = hash3_vox(p);

    // 10: Mirugeng Ortaçağ Demir-Kafesli Meşale (ahşap direk + demir bilezik + 4x4 demir çanak + 4 köşe kafes + 3B alev)
    if (item_id == 10u) {
        // Sağlam 2x2 ahşap sap (y = 0..5) + ortada demir bilezik (y = 3)
        if (p.x >= 5 && p.x <= 6 && p.z >= 5 && p.z <= 6 && p.y >= 0 && p.y <= 5) {
            if (p.y == 3) {
                return vec4(mix(vec3(0.24, 0.25, 0.29), vec3(0.16, 0.17, 0.20), n), 1.0);
            }
            vec3 wood = mix(vec3(0.46, 0.30, 0.16), vec3(0.32, 0.20, 0.11), n * 0.8 + float((p.y + p.x) & 1) * 0.2);
            return vec4(wood, 1.0);
        }
        // Genişleyen 4x2x4 koyu demir ateş çanağı (y = 6..7)
        if (p.x >= 4 && p.x <= 7 && p.z >= 4 && p.z <= 7 && p.y >= 6 && p.y <= 7) {
            vec3 iron = mix(vec3(0.22, 0.23, 0.27), vec3(0.14, 0.15, 0.18), n * 0.85);
            return vec4(iron, 1.0);
        }
        // 4 dış köşede ince demir kafes direkleri (y = 8..9)
        if ((p.y == 8 || p.y == 9) && (p.x == 4 || p.x == 7) && (p.z == 4 || p.z == 7)) {
            return vec4(mix(vec3(0.24, 0.25, 0.30), vec3(0.15, 0.16, 0.20), n), 1.0);
        }
        // Çanağın içinden yükselen dolgun 3B hareket eden ateş dili (y = 8..11)
        if (p.y >= 8 && p.y <= 11) {
            float sway_x = sin(t * 11.5 + float(p.y) * 1.35) * 0.55;
            float sway_z = cos(t * 9.3 + float(p.y) * 1.15) * 0.45;
            vec2 fc = vec2(5.5 + sway_x, 5.5 + sway_z);
            float d = length(vec2(float(p.x), float(p.z)) - fc);
            if (p.y == 8 && p.x >= 5 && p.x <= 6 && p.z >= 5 && p.z <= 6) {
                return vec4(vec3(1.0, 0.88, 0.34) * 1.25, 2.0);
            }
            if (p.y == 9 && d < 1.35) {
                vec3 col = mix(vec3(1.0, 0.86, 0.30), vec3(1.0, 0.44, 0.06), clamp(d * 0.72, 0.0, 1.0));
                return vec4(col * 1.30, 2.0);
            }
            if (p.y == 10 && d < 1.05) {
                vec3 col = mix(vec3(1.0, 0.68, 0.14), vec3(0.96, 0.26, 0.03), clamp(d, 0.0, 1.0));
                return vec4(col * 1.22, 2.0);
            }
            float spark_phase = fract(t * 1.8);
            if (p.y == 11 && spark_phase < 0.70 && d < 0.72) {
                return vec4(vec3(1.0, 0.56, 0.10) * 1.18, 2.0);
            }
        }
        return vec4(0.0);
    }

    // 13 (Taş Balta) & 16 (Ahşap Balta): 3B sap + deri bağlama sargısı + pahlı 3B balta başı
    if (item_id == 13u || item_id == 16u) {
        bool is_wood = (item_id == 16u);
        vec3 head_c = is_wood ? vec3(0.58, 0.40, 0.22) : vec3(0.54, 0.57, 0.62);
        vec3 edge_c = is_wood ? vec3(0.74, 0.54, 0.30) : vec3(0.84, 0.87, 0.92);
        vec3 wrap_c = vec3(0.30, 0.17, 0.08);
        // Diyagonal ahşap sap (2 voksel derinlik) + boyunda deri bağlama sargısı
        if (p.z >= 5 && p.z <= 6 && p.y >= 1 && p.y <= 9 && (p.x == p.y || (p.y >= 2 && p.y <= 8 && p.x == p.y + 1))) {
            if (p.y >= 7 && p.y <= 8) {
                return vec4(mix(wrap_c, wrap_c * 0.72, n), 1.0);
            }
            if (p.y == 1) {
                return vec4(mix(vec3(0.34, 0.21, 0.11), vec3(0.24, 0.14, 0.07), n), 1.0);
            }
            vec3 wood_a = (p.x == p.y) ? vec3(0.47, 0.30, 0.16) : vec3(0.38, 0.24, 0.13);
            return vec4(mix(wood_a, wood_a * 0.72, n), 1.0);
        }
        // 3B Balta başı (sol-üstte geniş, taşta keskin parlak pah)
        if (p.z >= 4 && p.z <= 7 && p.y >= 6 && p.y <= 10 && p.x >= 4 && p.x <= 8) {
            bool thick_core = (p.x >= 6 && p.y >= 7 && p.y <= 9);
            bool blade = (p.z >= 5 && p.z <= 6 && p.x >= 4 && p.x <= 7 && p.y >= 6 && p.y <= 10);
            if (thick_core || blade) {
                bool is_edge = (p.x == 4 || p.y == 10);
                float mat_a = (!is_wood && is_edge) ? 3.0 : 1.0;
                return vec4(mix(is_edge ? edge_c : head_c, head_c * 0.78, n * 0.35), mat_a);
            }
        }
        return vec4(0.0);
    }

    // 14 (Taş Kazma) & 17 (Ahşap Kazma): 3B sap + deri sargı + kavisli çift uçlu 3B kazma başı
    if (item_id == 14u || item_id == 17u) {
        bool is_wood = (item_id == 17u);
        vec3 head_c = is_wood ? vec3(0.58, 0.40, 0.22) : vec3(0.54, 0.57, 0.62);
        vec3 edge_c = is_wood ? vec3(0.75, 0.55, 0.30) : vec3(0.85, 0.89, 0.94);
        vec3 wrap_c = vec3(0.30, 0.17, 0.08);
        if (p.z >= 5 && p.z <= 6 && p.y >= 1 && p.y <= 8 && (p.x == p.y || (p.y >= 2 && p.y <= 7 && p.x == p.y + 1))) {
            if (p.y == 7) {
                return vec4(mix(wrap_c, wrap_c * 0.72, n), 1.0);
            }
            vec3 wood_a = (p.x == p.y) ? vec3(0.47, 0.30, 0.16) : vec3(0.36, 0.22, 0.12);
            return vec4(mix(wood_a, wood_a * 0.72, n), 1.0);
        }
        // Kavisli baş (y = 7..10) + ortada deri bağlama bileziği
        bool arc = (p.z >= 5 && p.z <= 6) && (
            (p.y == 10 && p.x >= 4 && p.x <= 8) ||
            (p.y == 9 && p.x >= 3 && p.x <= 9) ||
            (p.y == 8 && (p.x == 2 || p.x == 3 || p.x == 8 || p.x == 9)) ||
            (p.y == 7 && (p.x == 2 || p.x == 9))
        );
        bool collar = (p.z >= 4 && p.z <= 7 && p.x >= 6 && p.x <= 8 && p.y >= 8 && p.y <= 9);
        if (collar && p.y == 8 && p.x == 7) {
            return vec4(mix(wrap_c, wrap_c * 0.75, n), 1.0);
        }
        if (arc || collar) {
            bool is_tip = (p.y <= 8 && (p.x <= 2 || p.x >= 9)) || p.y == 10;
            float mat_a = (!is_wood && is_tip) ? 3.0 : 1.0;
            return vec4(mix(is_tip ? edge_c : head_c, head_c * 0.78, n * 0.32), mat_a);
        }
        return vec4(0.0);
    }

    // 18 (Ahşap Kürek) & 19 (Taş Kürek): 3B sap + T-kabza + sargı + yanları kıvrık 3B kürek kepçesi
    if (item_id == 18u || item_id == 19u) {
        bool is_wood = (item_id == 18u);
        vec3 head_c = is_wood ? vec3(0.58, 0.40, 0.22) : vec3(0.54, 0.57, 0.62);
        vec3 edge_c = is_wood ? vec3(0.75, 0.55, 0.30) : vec3(0.85, 0.89, 0.94);
        vec3 wrap_c = vec3(0.30, 0.17, 0.08);
        // Diyagonal ahşap sap (y = 1..6) + boyunda bağlama sargısı
        if (p.z >= 5 && p.z <= 6 && p.y >= 1 && p.y <= 6 && (p.x == p.y || p.x == p.y + 1)) {
            if (p.y == 5) {
                return vec4(mix(wrap_c, wrap_c * 0.72, n), 1.0);
            }
            return vec4(mix(vec3(0.47, 0.30, 0.16), vec3(0.31, 0.19, 0.10), n), 1.0);
        }
        // Alt T-kabza
        if (p.z >= 4 && p.z <= 7 && p.y == 1 && p.x >= 0 && p.x <= 2) {
            return vec4(mix(vec3(0.38, 0.24, 0.13), vec3(0.28, 0.17, 0.09), n), 1.0);
        }
        // Geniş 3B kürek kepçesi (y = 6..10, x = 5..10; yan kenarlar 1 voksel öne kıvrık)
        if (p.y >= 6 && p.y <= 10 && p.x >= 5 && p.x <= 10) {
            bool back_plate = (p.z == 5 || p.z == 6) && (
                (p.y >= 6 && p.y <= 9 && p.x >= 6 && p.x <= 9) ||
                (p.y == 10 && p.x >= 7 && p.x <= 9) ||
                (p.x == 10 && p.y >= 7 && p.y <= 9)
            );
            bool rim_lip = (p.z == 7) && (
                (p.y == 6 && p.x >= 6 && p.x <= 9) ||
                (p.x == 6 && p.y >= 6 && p.y <= 9)
            );
            if (back_plate || rim_lip) {
                bool is_tip = (p.y == 10 || p.x == 10);
                float mat_a = (!is_wood && is_tip) ? 3.0 : 1.0;
                return vec4(mix(is_tip ? edge_c : head_c, head_c * 0.80, n * 0.30), mat_a);
            }
        }
        return vec4(0.0);
    }

    // 0: Yıkım / Fizik aracı (3B çelik gövde + parlayan cyan kristal ucu)
    if (item_id == 0u) {
        if (p.z >= 5 && p.z <= 6 && p.y >= 1 && p.y <= 7 && (p.x == p.y || p.x == p.y + 1)) {
            return vec4(mix(vec3(0.44, 0.48, 0.56), vec3(0.30, 0.34, 0.42), n), 1.0);
        }
        if (p.x >= 6 && p.x <= 9 && p.y >= 7 && p.y <= 10 && p.z >= 4 && p.z <= 7) {
            bool core = (p.x >= 7 && p.x <= 8 && p.y >= 8 && p.y <= 9 && p.z >= 5 && p.z <= 6);
            return core ? vec4(vec3(0.35, 0.92, 1.0) * 1.25, 2.0) : vec4(vec3(0.55, 0.62, 0.72), 3.0);
        }
        return vec4(0.0);
    }

    // 15: 3B Orman Meyvesi salkımı + yeşil yaprak
    if (item_id == 15u) {
        vec3 q = vec3(p) - vec3(5.5, 4.8, 5.5);
        if (length(q) < 2.6 || length(q - vec3(1.4, -0.5, 0.8)) < 1.8 || length(q - vec3(-1.3, -0.6, -0.7)) < 1.8) {
            return vec4(mix(vec3(0.84, 0.12, 0.18), vec3(0.62, 0.07, 0.12), n), 1.0);
        }
        if (p.y >= 7 && p.y <= 8 && p.x >= 4 && p.x <= 7 && p.z >= 4 && p.z <= 7) {
            return vec4(mix(vec3(0.20, 0.62, 0.22), vec3(0.14, 0.44, 0.16), n), 1.0);
        }
        return vec4(0.0);
    }

    // 22: 3B Kamp Ateşi (çapraz ahşap kütükler + ortada parlayan kor ve alev)
    if (item_id == 22u) {
        bool log_a = (p.y >= 1 && p.y <= 3 && abs(p.x - p.z) <= 1 && p.x >= 1 && p.x <= 10 && p.z >= 1 && p.z <= 10);
        bool log_b = (p.y >= 1 && p.y <= 3 && abs(p.x + p.z - 11) <= 1 && p.x >= 1 && p.x <= 10 && p.z >= 1 && p.z <= 10);
        if (log_a || log_b) {
            bool charred = (p.x >= 4 && p.x <= 7 && p.z >= 4 && p.z <= 7 && p.y >= 2);
            if (charred) {
                float glow = (n > 0.62) ? 1.0 : 0.0;
                return glow > 0.5
                    ? vec4(vec3(1.0, 0.42, 0.08) * 1.25, 2.0)
                    : vec4(mix(vec3(0.18, 0.14, 0.12), vec3(0.10, 0.08, 0.07), n), 1.0);
            }
            return vec4(mix(vec3(0.46, 0.29, 0.15), vec3(0.28, 0.17, 0.09), n * 0.75), 1.0);
        }
        if (p.y >= 4 && p.y <= 9) {
            float sway_x = sin(t * 10.5 + float(p.y) * 1.2) * 0.45;
            float sway_z = cos(t * 8.7 + float(p.y) * 1.0) * 0.40;
            float d = length(vec2(float(p.x) - (5.5 + sway_x), float(p.z) - (5.5 + sway_z)));
            float max_r = mix(2.2, 0.6, float(p.y - 4) / 5.0);
            if (d < max_r) {
                vec3 fcol = mix(vec3(1.0, 0.90, 0.36), vec3(1.0, 0.34, 0.04), clamp(d / max(max_r, 0.1), 0.0, 1.0));
                return vec4(fcol * 1.28, 2.0);
            }
        }
        return vec4(0.0);
    }

    // 25: 3B Pahlı Metalik Demir Külçe
    if (item_id == 25u) {
        if (p.y >= 3 && p.y <= 6) {
            int inset = (p.y == 6) ? 1 : 0;
            if (p.x >= 2 + inset && p.x <= 9 - inset && p.z >= 4 + inset && p.z <= 7 - inset) {
                float sheen = (p.y == 6) ? 0.12 : 0.0;
                vec3 col = mix(vec3(0.68, 0.72, 0.78), vec3(0.48, 0.52, 0.58), n * 0.55) + sheen;
                return vec4(col, 3.0);
            }
        }
        return vec4(0.0);
    }

    // 30: 3B Kızarmış Sıcak Kahverengi-Altın Pişmiş Yiyecek
    if (item_id == 30u) {
        vec3 q = (vec3(p) - vec3(5.5, 5.2, 5.5)) / vec3(3.4, 2.2, 2.6);
        if (dot(q, q) <= 1.0) {
            vec3 c_top = vec3(0.76, 0.48, 0.20);
            vec3 c_dark = vec3(0.46, 0.24, 0.10);
            float sear = float((p.x + p.z) % 3 == 0) * 0.25;
            return vec4(mix(c_top, c_dark, clamp(n * 0.65 + sear, 0.0, 1.0)), 1.0);
        }
        return vec4(0.0);
    }

    // 32: 3B Çiğ Et (kırmızımsı biftek + mermerimsi yağ damarı + kemik ucu)
    if (item_id == 32u) {
        if (p.x >= 8 && p.x <= 10 && p.y >= 4 && p.y <= 6 && p.z >= 5 && p.z <= 6) {
            if (p.x == 10 && p.y == 5) {
                return vec4(0.0);
            }
            return vec4(mix(vec3(0.92, 0.89, 0.80), vec3(0.78, 0.74, 0.64), n * 0.5), 1.0);
        }
        vec3 q = (vec3(p) - vec3(4.8, 5.2, 5.5)) / vec3(3.4, 2.1, 2.7);
        if (dot(q, q) <= 1.0) {
            bool marbling = ((p.x * 2 + p.y * 3 + p.z) % 5 == 0) && (n > 0.48);
            if (marbling) {
                return vec4(mix(vec3(0.92, 0.84, 0.80), vec3(0.84, 0.70, 0.66), n), 1.0);
            }
            return vec4(mix(vec3(0.76, 0.18, 0.18), vec3(0.54, 0.09, 0.11), n * 0.75), 1.0);
        }
        return vec4(0.0);
    }

    // 42: 3B Ahşap Yay (kavisli gövde + deri kabza + gerilmeye göre geri çekilen kiriş)
    if (item_id == 42u) {
        if (p.z >= 5 && p.z <= 6 && p.y >= 1 && p.y <= 10) {
            float dy = abs(float(p.y) - 5.5);
            int bow_x = 4 + int(round(pow(dy / 4.5, 1.8) * 4.0));
            if (p.x == bow_x || (dy < 2.2 && p.x == bow_x + 1)) {
                if (p.y >= 4 && p.y <= 7) {
                    return vec4(mix(vec3(0.32, 0.18, 0.09), vec3(0.22, 0.12, 0.06), n), 1.0);
                }
                return vec4(mix(vec3(0.56, 0.36, 0.18), vec3(0.40, 0.24, 0.12), n * 0.7), 1.0);
            }
            if (p.z == 5) {
                float pull_curve = max(0.0, 1.0 - dy / 4.8);
                int str_x = clamp(8 + int(round(bow_pull * 2.5 * pull_curve)), 8, 11);
                if (p.x == str_x && p.y >= 1 && p.y <= 10) {
                    return vec4(vec3(0.86, 0.84, 0.78), 1.0);
                }
                if (bow_pull > 0.08 && p.y == 5 && p.x >= 3 && p.x <= str_x) {
                    if (p.x == 3) {
                        return vec4(vec3(0.76, 0.80, 0.86), 3.0);
                    }
                    return vec4(vec3(0.54, 0.36, 0.20), 1.0);
                }
            }
        }
        return vec4(0.0);
    }

    // 90 (Ateş Oku) & 91 (Kristal Ok): 3B diyagonal sap + kuyruk tüyü + parlayan uç
    if (item_id == 90u || item_id == 91u) {
        bool is_fire = (item_id == 90u);
        // Ok sapı (diyagonal, p.z = 5..6)
        if (p.z >= 5 && p.z <= 6 && p.y >= 2 && p.y <= 7 && (p.x == p.y)) {
            vec3 shaft_a = is_fire ? vec3(0.56, 0.36, 0.18) : vec3(0.22, 0.24, 0.30);
            vec3 shaft_b = is_fire ? vec3(0.40, 0.24, 0.12) : vec3(0.14, 0.16, 0.22);
            return vec4(mix(shaft_a, shaft_b, n * 0.65), 1.0);
        }
        // Kuyruk tüyü (alt-sol)
        if (p.z >= 5 && p.z <= 6 && p.x >= 0 && p.x <= 2 && p.y >= 0 && p.y <= 2) {
            bool on_feather = (p.x == 0 && p.y == 2) || (p.x == 2 && p.y == 0) || (p.x == 1 && p.y == 1) || (p.x == 0 && p.y == 1) || (p.x == 1 && p.y == 0);
            if (on_feather) {
                vec3 fc = is_fire ? vec3(0.94, 0.72, 0.42) : vec3(0.48, 0.76, 0.88);
                return vec4(mix(fc, fc * 0.75, n * 0.5), 1.0);
            }
        }
        // Parlayan ok başı (üst-sağ)
        if (p.z >= 4 && p.z <= 7 && p.x >= 7 && p.x <= 10 && p.y >= 7 && p.y <= 10) {
            int dx = p.x - 7;
            int dy = p.y - 7;
            bool in_head = (p.z >= 5 && p.z <= 6)
                ? ((dx + dy <= 4) && (abs(dx - dy) <= 2))
                : (dx <= 1 && dy <= 1);
            if (in_head) {
                float pulse = 0.90 + 0.10 * sin(t * (is_fire ? 12.0 : 5.5) + n * 4.0);
                bool core = (dx >= 1 && dy >= 1 && dx + dy <= 3 && p.z >= 5 && p.z <= 6);
                if (is_fire) {
                    vec3 tip_c = core ? vec3(1.00, 0.90, 0.34) : vec3(1.00, 0.48, 0.08);
                    return vec4(tip_c * 1.28 * pulse, 2.0);
                } else {
                    vec3 tip_c = core ? vec3(0.70, 1.00, 1.00) : vec3(0.16, 0.88, 0.94);
                    return vec4(tip_c * 1.26 * pulse, 2.0);
                }
            }
        }
        return vec4(0.0);
    }

    // Tüm 3B Voksel Blokları (8x8x8 mikro-voksel küp: p in [2..9])
    if (all(greaterThanEqual(p, ivec3(2))) && all(lessThanEqual(p, ivec3(9)))) {
        vec3 col = vec3(0.54, 0.56, 0.58);
        float mat_flag = 1.0;
        if (item_id == 1u) { // STONE (çok katmanlı granit damarı + hafif çatlak kontrastı)
            float band = float((p.y / 2) & 1) * 0.05;
            bool crack = ((p.x * 3 + p.y * 5 + p.z * 7) % 13 == 0) && (n > 0.35);
            col = mix(vec3(0.55, 0.57, 0.60), vec3(0.39, 0.41, 0.45), n * 0.78) + band;
            if (crack) col *= 0.74;
        } else if (item_id == 2u) { // WOOD (dikey kabuk olukları + üst/alt yüzde halkalı iç kesit)
            if (p.y == 9 || p.y == 2) {
                float r = max(abs(float(p.x) - 5.5), abs(float(p.z) - 5.5));
                bool bark_rim = (r >= 3.0);
                float ring = sin(r * 2.4) * 0.5 + 0.5;
                col = bark_rim
                    ? mix(vec3(0.38, 0.25, 0.14), vec3(0.28, 0.17, 0.09), n * 0.7)
                    : mix(vec3(0.76, 0.58, 0.36), vec3(0.60, 0.42, 0.24), ring * 0.7 + n * 0.25);
            } else {
                float groove = float(((p.x + p.z) & 1) == 0) * 0.14 + float((p.y & 1)) * 0.04;
                col = mix(vec3(0.52, 0.35, 0.20), vec3(0.31, 0.19, 0.11), clamp(n * 0.55 + groove, 0.0, 1.0));
            }
        } else if (item_id == 3u) { // RED_SANDSTONE
            col = mix(vec3(0.76, 0.40, 0.24), vec3(0.58, 0.28, 0.16), n * 0.7 + float(p.y & 1) * 0.15);
        } else if (item_id == 4u) { // BASALT
            col = mix(vec3(0.28, 0.29, 0.34), vec3(0.18, 0.19, 0.23), n * 0.8);
        } else if (item_id == 5u) { // DIRT (küçük çakıllı toprak)
            bool pebble = (n > 0.82);
            col = pebble
                ? mix(vec3(0.52, 0.49, 0.45), vec3(0.42, 0.38, 0.34), n)
                : mix(vec3(0.44, 0.31, 0.20), vec3(0.29, 0.19, 0.12), n * 0.85);
        } else if (item_id == 6u) { // GRASS (üstte canlı çimen + kenarlarda 1-2 voksel sarkan saçak + çakıllı toprak)
            int fringe = 7 - ((p.x * 5 + p.z * 3) & 1);
            if (p.y >= 8 || (p.y == fringe && (p.x == 2 || p.x == 9 || p.z == 2 || p.z == 9))) {
                col = mix(vec3(0.28, 0.62, 0.22), vec3(0.18, 0.46, 0.15), n * 0.8);
            } else {
                bool pebble = (n > 0.84);
                col = pebble
                    ? mix(vec3(0.50, 0.47, 0.43), vec3(0.40, 0.36, 0.32), n)
                    : mix(vec3(0.43, 0.30, 0.20), vec3(0.29, 0.19, 0.12), n * 0.85);
            }
        } else if (item_id == 7u) { // SAND
            col = mix(vec3(0.84, 0.75, 0.52), vec3(0.72, 0.63, 0.42), n * 0.7);
        } else if (item_id == 8u) { // SNOW
            col = mix(vec3(0.92, 0.95, 0.99), vec3(0.80, 0.86, 0.94), n * 0.5);
        } else if (item_id == 9u) { // PACKED_ICE
            col = mix(vec3(0.54, 0.82, 0.98), vec3(0.38, 0.68, 0.90), n * 0.6);
            mat_flag = 3.0;
        } else if (item_id == 11u) { // MIRROR
            col = mix(vec3(0.82, 0.90, 0.98), vec3(0.62, 0.74, 0.86), n * 0.4);
            mat_flag = 3.0;
        } else if (item_id == 12u) { // PRISM
            col = mix(vec3(0.32, 0.88, 0.98), vec3(0.66, 0.44, 0.96), float(p.x + p.y) / 18.0);
            mat_flag = 3.0;
        } else if (item_id == 23u) { // COAL_ORE
            bool is_coal = ((p.x + p.y * 2 + p.z * 3) % 7 == 0) || (n > 0.78);
            col = is_coal
                ? mix(vec3(0.11, 0.12, 0.15), vec3(0.06, 0.07, 0.09), n * 0.5)
                : mix(vec3(0.52, 0.54, 0.56), vec3(0.39, 0.41, 0.44), n * 0.75);
            if (is_coal) mat_flag = 3.0;
        } else if (item_id == 24u) { // IRON_ORE
            bool is_iron = ((p.x * 2 + p.y * 3 + p.z) % 8 == 0) || (n > 0.80);
            col = is_iron
                ? mix(vec3(0.76, 0.52, 0.34), vec3(0.72, 0.74, 0.78), n * 0.6)
                : mix(vec3(0.52, 0.54, 0.56), vec3(0.39, 0.41, 0.44), n * 0.75);
            if (is_iron) mat_flag = 3.0;
        } else if (item_id == 49u) { // COPPER_ORE
            bool is_cu = ((p.x * 3 + p.y * 2 + p.z) % 7 == 0) || (n > 0.78);
            col = is_cu
                ? mix(vec3(0.84, 0.46, 0.24), vec3(0.95, 0.62, 0.36), n * 0.5)
                : mix(vec3(0.46, 0.48, 0.51), vec3(0.34, 0.36, 0.39), n * 0.75);
            if (is_cu) mat_flag = 3.0;
        } else if (item_id == 50u) { // COPPER_INGOT
            col = mix(vec3(0.84, 0.46, 0.24), vec3(0.64, 0.32, 0.16), n * 0.5);
            mat_flag = 3.0;
        } else if (item_id == 55u) { // GOLD_ORE
            bool is_au = ((p.x * 2 + p.y + p.z * 3) % 7 == 0) || (n > 0.80);
            col = is_au
                ? mix(vec3(0.98, 0.80, 0.22), vec3(1.00, 0.92, 0.50), n * 0.5)
                : mix(vec3(0.48, 0.49, 0.52), vec3(0.35, 0.37, 0.40), n * 0.75);
            if (is_au) mat_flag = 3.0;
        } else if (item_id == 56u) { // GOLD_INGOT
            col = mix(vec3(0.98, 0.80, 0.22), vec3(0.82, 0.58, 0.12), n * 0.5);
            mat_flag = 3.0;
        } else if (item_id == 61u) { // DEEP_CRYSTAL shard
            col = mix(vec3(0.24, 0.92, 1.00), vec3(0.64, 0.98, 1.00), n * 0.6);
            mat_flag = 2.0;
        } else if (item_id >= 66u && item_id <= 84u) { // Armor pieces (Leather/Copper/Iron/Gold/Crystal)
            uint tier_idx = (item_id - 66u) / 4u;
            vec3 ac = (tier_idx == 0u) ? vec3(0.56, 0.34, 0.18)
                    : ((tier_idx == 1u) ? vec3(0.84, 0.46, 0.24)
                    : ((tier_idx == 2u) ? vec3(0.72, 0.75, 0.80)
                    : ((tier_idx == 3u) ? vec3(0.98, 0.80, 0.22)
                                        : vec3(0.24, 0.92, 1.00))));
            col = mix(ac, ac * 0.72, n * 0.55);
            mat_flag = (tier_idx == 4u) ? 2.0 : ((tier_idx >= 1u) ? 3.0 : 1.0);
        } else if (item_id == 85u) { // Leather Glider
            col = mix(vec3(0.62, 0.40, 0.22), vec3(0.42, 0.25, 0.12), n * 0.6);
        } else if (item_id == 86u) { // Crystal Glider
            col = mix(vec3(0.24, 0.92, 1.00), vec3(0.68, 0.98, 1.00), n * 0.5);
            mat_flag = 2.0;
        } else if (item_id == 87u) { // DEEPSLATE
            col = mix(vec3(0.26, 0.27, 0.32), vec3(0.18, 0.19, 0.23), n * 0.75);
        } else if (item_id == 88u) { // DRIPSTONE
            col = mix(vec3(0.52, 0.47, 0.39), vec3(0.38, 0.33, 0.27), n * 0.7);
        } else if (item_id == 89u) { // GLOW_MUSHROOM
            col = mix(vec3(0.27, 0.92, 0.72), vec3(0.14, 0.68, 0.58), n * 0.5);
            mat_flag = 2.0;
        }
        return vec4(col, mat_flag);
    }
    return vec4(0.0);
}

vec4 sample_world_map_crisp(vec2 uv) {
    const uint MAP_BASE_U32 = 121856u; // HUD_BYTES / 4 = 512 * 952 / 4
    const int MW = 960;
    const int MH = 540;
    ivec2 p = ivec2(clamp(floor(uv * vec2(float(MW), float(MH))), vec2(0.0), vec2(float(MW - 1), float(MH - 1))));
    return unpackUnorm4x8(hud_data[MAP_BASE_U32 + uint(p.y * MW + p.x)]);
}

vec2 sample_fow_bilinear(vec2 uv) {
    const uint MAP_BASE_U32 = 121856u;
    const int MW = 960;
    const int MH = 540;
    vec2 fc = clamp(uv, vec2(0.0), vec2(1.0)) * vec2(float(MW - 1), float(MH - 1));
    ivec2 p0 = ivec2(floor(fc));
    ivec2 p1 = min(p0 + ivec2(1), ivec2(MW - 1, MH - 1));
    vec2 f = fract(fc);
    vec2 c00 = unpackUnorm4x8(hud_data[MAP_BASE_U32 + uint(p0.y * MW + p0.x)]).rg;
    vec2 c10 = unpackUnorm4x8(hud_data[MAP_BASE_U32 + uint(p0.y * MW + p1.x)]).rg;
    vec2 c01 = unpackUnorm4x8(hud_data[MAP_BASE_U32 + uint(p1.y * MW + p0.x)]).rg;
    vec2 c11 = unpackUnorm4x8(hud_data[MAP_BASE_U32 + uint(p1.y * MW + p1.x)]).rg;
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

float sd_round_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float map_hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
}

float map_noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = map_hash(i);
    float b = map_hash(i + vec2(1.0, 0.0));
    float c = map_hash(i + vec2(0.0, 1.0));
    float d = map_hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float map_cloud_fbm(vec2 p) {
    float v = 0.0;
    float a = 0.52;
    for (int i = 0; i < 3; i++) {
        v += a * map_noise(p);
        p = p * 2.04 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return v;
}

vec4 draw_map_pin_sdf(vec2 p, vec2 pos, uint kind) {
    vec2 d = p - pos;
    if (kind == 1u) {
        // Player ("SEN") golden teardrop pin
        vec2 c = d + vec2(0.0, 18.0);
        float head = length(c) - 14.0;
        float tail = sd_round_box(d + vec2(0.0, 6.0), vec2(5.5, 9.0), 4.0);
        float dist = min(head, tail);
        // Dark crisp outline + warm golden fill
        if (dist < 2.2) {
            float border_t = smoothstep(0.4, 2.2, dist);
            vec3 fill = mix(vec3(0.99, 0.85, 0.28), vec3(0.96, 0.72, 0.16), clamp((c.y + 14.0) / 28.0, 0.0, 1.0));
            // Cute face dots
            float eye_l = length(c - vec2(-4.5, -1.5)) - 1.8;
            float eye_r = length(c - vec2(4.5, -1.5)) - 1.8;
            if (eye_l < 0.0 || eye_r < 0.0) {
                fill = vec3(0.24, 0.16, 0.08);
            }
            float smile = abs(length(c - vec2(0.0, 0.5)) - 4.2);
            if (c.y > 1.5 && smile < 1.1) {
                fill = vec3(0.24, 0.16, 0.08);
            }
            vec3 col = mix(fill, vec3(0.24, 0.16, 0.06), border_t);
            float a = 1.0 - smoothstep(1.2, 2.2, dist);
            return vec4(col, a);
        }
        return vec4(0.0);
    } else if (kind == 2u) {
        // Campfire flame pin
        float dist = length(d) - 10.0;
        if (dist < 2.0) {
            vec3 col = dist < 0.0 ? mix(vec3(1.0, 0.86, 0.28), vec3(0.96, 0.36, 0.12), clamp(length(d) / 10.0, 0.0, 1.0))
                                  : vec3(0.18, 0.10, 0.06);
            return vec4(col, 1.0 - smoothstep(0.8, 2.0, dist));
        }
        return vec4(0.0);
    } else {
        // Waypoint diamond pin
        vec2 ad = abs(d);
        float dist = (ad.x + ad.y) * 0.7071 - 9.0;
        if (dist < 2.0) {
            vec3 col = dist < 0.0 ? vec3(0.28, 0.84, 0.98) : vec3(0.08, 0.16, 0.24);
            return vec4(col, 1.0 - smoothstep(0.8, 2.0, dist));
        }
        return vec4(0.0);
    }
}

vec4 blend_over(vec4 dst, vec4 src) {
    float a = src.a + dst.a * (1.0 - src.a);
    vec3 rgb = (a > 0.0001) ? (src.rgb * src.a + dst.rgb * dst.a * (1.0 - src.a)) / a : vec3(0.0);
    return vec4(rgb, a);
}

float read_hud_f32(int bx, int y) {
    uint bits = read_hud_byte(bx, y)
        | (read_hud_byte(bx + 1, y) << 8u)
        | (read_hud_byte(bx + 2, y) << 16u)
        | (read_hud_byte(bx + 3, y) << 24u);
    return uintBitsToFloat(bits);
}

void main() {
    // HUD + Nisangah veya ESC Duraklatma/Ayarlar Menusu katmani (alpha harmanlamali)
    ivec2 pixel = ivec2(gl_FragCoord.xy);
    ivec2 img_size = ivec2(scene.screen_hud_params.xy);
    bool menu_open = (pc.mode_pad.y > 0.5);

    if (!menu_open && scene.screen_hud_params.z < -0.1) {
        discard;
    }

    if (menu_open) {
        uint map_mode = read_hud_byte(493, 951);
        if (map_mode == 3u) {
            ivec2 orig = ivec2(16, max((img_size.y - 460) / 2, 16));
            ivec2 lp = pixel - orig;
            if (lp.x < 0 || lp.y < 0 || lp.x >= 300 || lp.y >= 460) {
                discard;
            }
            if (lp.y >= 364 && lp.y < 388) {
                if (lp.x >= 16 && lp.x < 138) {
                    vec3 org_c = vec3(
                        float(read_hud_byte(100, 950)),
                        float(read_hud_byte(101, 950)),
                        float(read_hud_byte(102, 950))
                    ) / 255.0;
                    out_color = vec4(org_c, 1.0);
                    return;
                }
                if (lp.x >= 154 && lp.x < 284) {
                    vec3 cur_c = vec3(
                        float(read_hud_byte(103, 950)),
                        float(read_hud_byte(104, 950)),
                        float(read_hud_byte(105, 950))
                    ) / 255.0;
                    out_color = vec4(cur_c, 1.0);
                    return;
                }
            }
            uint code = read_hud_byte(lp.x, lp.y);
            if (code == 0u) {
                out_color = vec4(0.05, 0.07, 0.11, 0.88);
            } else {
                out_color = decode_gameplay_hud(code);
            }
            return;
        }
        if (map_mode > 0u) {
            vec2 p = vec2(pixel);
            vec2 sz = max(vec2(img_size), vec2(1.0));
            vec2 uv = (p + 0.5) / sz;
            vec4 out_c = vec4(0.0);

            uint active_layer = read_hud_byte(97, 950);
            if (map_mode == 2u) {
                // Underground 4x4 lightweight preview backdrop
                out_c = vec4(sample_world_map_crisp(uv).rgb, 1.0);
            } else {
                // Live 3D map backdrop: no clouds anywhere on the map (clean overview)
                out_c = vec4(0.0);

                // Terrain- & void-projected EXACT streaming funnel + real LOD 0..7 boxes (row 949)
                uint cone_active = read_hud_byte(28, 949);
                if (cone_active == 1u) {
                    vec3 p_pos = vec3(
                        read_hud_f32(0, 949),
                        read_hud_f32(4, 949),
                        read_hud_f32(8, 949)
                    );
                    vec2 fwd_xz = normalize(vec2(read_hud_f32(12, 949), read_hud_f32(16, 949)));
                    vec2 right_xz = vec2(-fwd_xz.y, fwd_xz.x);
                    float max_r = read_hud_f32(20, 949);
                    float bubble_r = read_hud_f32(24, 949);
                    uint lod_cnt = min(read_hud_byte(29, 949), 8u);

                    vec2 ndc = v_uv * 2.0 - 1.0;
                    vec4 p_far = scene.inv_view_proj * vec4(ndc, 0.5, 1.0);
                    vec3 rd = normalize(p_far.xyz / p_far.w);
                    float raw_depth = texture(depth_tex, v_uv).r;
                    bool has_hit = false;
                    vec3 w_pos = vec3(0.0);
                    if (raw_depth < 0.9999995) {
                        vec4 sp = scene.inv_view_proj * vec4(ndc, raw_depth, 1.0);
                        w_pos = scene.cam_pos_time.xyz + sp.xyz / sp.w;
                        has_hit = true;
                    } else if (rd.y < -0.002) {
                        float tp = (p_pos.y - scene.cam_pos_time.y) / rd.y;
                        if (tp > 0.0 && tp < 30000.0) {
                            w_pos = scene.cam_pos_time.xyz + rd * tp;
                            has_hit = true;
                        }
                    }

                    if (has_hit) {
                        vec2 d = w_pos.xz - p_pos.xz;
                        float dist = length(d);
                        vec2 dir = d / max(dist, 1e-4);
                        float along = dot(d, fwd_xz);
                        float perp = dot(d, right_xz);
                        float dot_f = dot(dir, fwd_xz);

                        float fwd_w = max(length(vec2(dFdx(dot_f), dFdy(dot_f))), 1e-4);
                        float p_w = max(length(vec2(dFdx(perp), dFdy(perp))), 1e-4);
                        float bub_w = max(length(vec2(dFdx(dist), dFdy(dist))), 1e-4);

                        // Subtle cone sector fills matching queue.rs (cone 0: dot > 0.45, cone 1: dot > -0.10, cone 2: behind)
                        if (dist <= max_r) {
                            if (dot_f > 0.45) {
                                out_c = blend_over(out_c, vec4(0.10, 0.92, 0.58, 0.11));
                            } else if (dot_f > -0.10) {
                                out_c = blend_over(out_c, vec4(1.00, 0.62, 0.12, 0.06));
                            } else {
                                out_c = blend_over(out_c, vec4(0.55, 0.28, 0.96, 0.04));
                            }
                        }

                        // Real cone 0 (±63.26°, dot = 0.45) & cone 1 (±95.74°, dot = -0.10) boundary rays
                        if (dist > 2.0 && dist <= max_r * 1.02) {
                            float b0_px = abs(dot_f - 0.45) / fwd_w;
                            float b1_px = abs(dot_f + 0.10) / fwd_w;
                            float la0 = (1.0 - smoothstep(0.9, 2.3, b0_px)) * 0.94;
                            float la1 = (1.0 - smoothstep(0.9, 2.2, b1_px)) * 0.86;
                            if (la0 > 0.001) out_c = blend_over(out_c, vec4(0.15, 1.00, 0.65, la0));
                            if (la1 > 0.001) out_c = blend_over(out_c, vec4(1.00, 0.46, 0.14, la1));

                            // Exact 0° center ray (gold)
                            if (along > 0.0) {
                                float c_px = abs(perp) / p_w;
                                float lac = (1.0 - smoothstep(0.8, 2.2, c_px)) * 0.95;
                                if (lac > 0.001) out_c = blend_over(out_c, vec4(1.00, 0.92, 0.24, lac));
                            }
                        }

                        // Exact 6 m 360° immediate_bubble circle
                        float d_bub = dist - bubble_r;
                        float lab = (1.0 - smoothstep(0.9, 2.2, abs(d_bub) / bub_w)) * 0.95;
                        if (lab > 0.001) out_c = blend_over(out_c, vec4(1.00, 0.24, 0.24, lab));

                        // Exact LOD 0..7 world-space aligned chunk boxes (same color coding as MIRUGENG_CHUNK_FLASH)
                        const vec3 LOD_BOX_COL[8] = vec3[8](
                            vec3(1.00, 0.14, 0.14), // LOD 0 (2m)
                            vec3(1.00, 0.52, 0.08), // LOD 1 (4m)
                            vec3(1.00, 0.92, 0.12), // LOD 2 (8m)
                            vec3(0.14, 0.95, 0.30), // LOD 3 (16m)
                            vec3(0.10, 0.88, 0.96), // LOD 4 (32m)
                            vec3(0.28, 0.56, 1.00), // LOD 5 (64m)
                            vec3(0.58, 0.30, 1.00), // LOD 6 (128m)
                            vec3(0.95, 0.45, 1.00)  // LOD 7 (256m)
                        );
                        for (uint li = 0u; li < lod_cnt; li++) {
                            int lbx = 32 + int(li * 16u);
                            float lx0 = read_hud_f32(lbx, 949);
                            float lx1 = read_hud_f32(lbx + 4, 949);
                            float lz0 = read_hud_f32(lbx + 8, 949);
                            float lz1 = read_hud_f32(lbx + 12, 949);
                            float dx_b = max(lx0 - w_pos.x, w_pos.x - lx1);
                            float dz_b = max(lz0 - w_pos.z, w_pos.z - lz1);
                            float db;
                            if (li >= 3u) {
                                vec2 c_b = 0.5 * vec2(lx0 + lx1, lz0 + lz1);
                                float r_b = 0.5 * min(lx1 - lx0, lz1 - lz0);
                                db = length(w_pos.xz - c_b) - r_b;
                            } else {
                                db = max(dx_b, dz_b);
                            }
                            float db_w = max(length(vec2(dFdx(db), dFdy(db))), 1e-4);
                            float la_box = (1.0 - smoothstep(0.75, 1.85, abs(db) / db_w)) * 0.88;
                            if (la_box > 0.001) {
                                out_c = blend_over(out_c, vec4(LOD_BOX_COL[li], la_box));
                            }
                        }
                    }
                }
            }

            // 3-State Stylized Fog of War: visited (clear) -> camera-seen (white clouds) -> unseen (pitch-black)
            uint fow_on = read_hud_byte(160, 949);
            if (map_mode == 1u && fow_on == 1u) {
                float raw_d = texture(depth_tex, uv).r;
                vec2 ndc = uv * 2.0 - 1.0;
                vec4 p_far = scene.inv_view_proj * vec4(ndc, 0.5, 1.0);
                vec3 rd = normalize(p_far.xyz / max(p_far.w, 1e-4));
                bool has_pos = false;
                vec3 w_pos = vec3(0.0);
                float hor_fade = 1.0;
                if (raw_d < 0.999999) {
                    vec4 wp4 = scene.inv_view_proj * vec4(ndc, raw_d, 1.0);
                    w_pos = wp4.xyz / max(wp4.w, 1e-4) + scene.cam_pos_time.xyz;
                    has_pos = true;
                } else if (rd.y < -0.03) {
                    float t_plane = (140.0 - scene.cam_pos_time.y) / rd.y;
                    if (t_plane > 0.0) {
                        w_pos = scene.cam_pos_time.xyz + rd * min(t_plane, 16000.0);
                        hor_fade = smoothstep(-0.03, -0.14, rd.y);
                        has_pos = true;
                    }
                }
                if (!has_pos) {
                    out_c = vec4(0.014, 0.017, 0.024, 1.0);
                } else {
                    vec2 fow_orig = vec2(read_hud_f32(164, 949), read_hud_f32(168, 949));
                    float fow_span = max(read_hud_f32(172, 949), 1.0);
                    vec2 fuv = (w_pos.xz - fow_orig) / fow_span;
                    vec2 fow_rg = vec2(0.0);
                    if (all(greaterThanEqual(fuv, vec2(0.0))) && all(lessThanEqual(fuv, vec2(1.0)))) {
                        fow_rg = sample_fow_bilinear(fuv);
                    }
                    float vis = fow_rg.r;
                    float seen = max(fow_rg.g, vis);

                    if (seen < 0.002) {
                        out_c = vec4(0.014, 0.017, 0.024, 1.0);
                    } else {
                        // World-anchored 2-layer billowy cloud FBM with slow drift
                        float t_drift = scene.cam_pos_time.w * 0.015;
                        vec2 c_uv1 = w_pos.xz * 0.0042 + vec2(t_drift, t_drift * 0.45);
                        vec2 c_uv2 = w_pos.xz * 0.0095 - vec2(t_drift * 0.7, -t_drift * 0.35);
                        float n_base = map_cloud_fbm(c_uv1);
                        float n_puff = map_cloud_fbm(c_uv2 + vec2(n_base * 0.85, -n_base * 0.65));
                        float cloud_h = clamp(n_base * 0.62 + n_puff * 0.48, 0.0, 1.0);

                        // Visited -> white cloud frontier
                        float vis_edge = vis + (cloud_h - 0.48) * 0.20 * smoothstep(0.002, 0.14, vis);
                        float cloud_front = 1.0 - smoothstep(0.16, 0.64, vis_edge);
                        // Seen white clouds -> unseen pitch-black void
                        float seen_edge = seen + (cloud_h - 0.48) * 0.20 * smoothstep(0.002, 0.14, seen);
                        float void_black = 1.0 - smoothstep(0.02, 0.24, seen_edge);

                        // Soft dark ambient shadow rim cast by the cloud bank onto visited terrain
                        float shadow_rim = smoothstep(0.02, 0.28, cloud_front)
                            * (1.0 - smoothstep(0.28, 0.68, cloud_front)) * 0.46 * hor_fade;
                        if (shadow_rim > 0.005) {
                            out_c = blend_over(out_c, vec4(0.03, 0.04, 0.07, shadow_rim));
                        }

                        // Directional pseudo-3D puff shading over seen-but-unvisited area
                        float n_lit = map_cloud_fbm(c_uv1 + vec2(0.18, 0.12));
                        float lit = clamp(0.52 + (cloud_h - n_lit) * 1.55 + cloud_h * 0.32, 0.0, 1.0);
                        vec3 cloud_col = mix(vec3(0.56, 0.63, 0.74), vec3(0.95, 0.96, 0.99), smoothstep(0.16, 0.88, lit));
                        cloud_col += vec3(0.04, 0.03, 0.02) * smoothstep(0.70, 0.98, cloud_h);
                        float cloud_a = smoothstep(0.06, 0.56, cloud_front)
                            * mix(0.78, 0.96, smoothstep(0.22, 0.78, cloud_h))
                            * hor_fade * (1.0 - void_black);
                        if (cloud_a > 0.01) {
                            out_c = blend_over(out_c, vec4(cloud_col, cloud_a));
                        }
                        // Opaque pitch-black unseen void outside the camera-seen cone
                        float void_a = max(void_black, 1.0 - hor_fade);
                        if (void_a > 0.01) {
                            out_c = blend_over(out_c, vec4(0.014, 0.017, 0.024, void_a));
                        }
                    }
                }
            }

            // 3D-projected vector pins (row 950) — ALWAYS drawn ABOVE Fog of War
            if (map_mode == 1u) {
                uint pin_count = min(read_hud_byte(96, 950), 16u);
                for (uint i = 0u; i < pin_count; i++) {
                    int bx = int(i * 6u);
                    float px = float(read_hud_byte(bx, 950) | (read_hud_byte(bx + 1, 950) << 8u));
                    float py = float(read_hud_byte(bx + 2, 950) | (read_hud_byte(bx + 3, 950) << 8u));
                    uint kind = read_hud_byte(bx + 4, 950);
                    vec4 pc_col = draw_map_pin_sdf(p, vec2(px, py), kind);
                    if (pc_col.a > 0.001) {
                        out_c = blend_over(out_c, pc_col);
                    }
                }
            }

            // Rotating 3D Compass Ring (bottom-right, rotates with cur_yaw_rad at row 949 x=176)
            vec2 comp_c = vec2(sz.x - 74.0, sz.y - 74.0);
            vec2 cp = p - comp_c;
            float cr = length(cp);
            if (cr <= 48.0) {
                float map_yaw = read_hud_f32(176, 949);
                // Dark glass dial disk
                float disk_a = 1.0 - smoothstep(42.0, 44.5, cr);
                if (disk_a > 0.01) {
                    out_c = blend_over(out_c, vec4(0.05, 0.07, 0.10, disk_a * 0.82));
                }
                // Crisp outer ring border
                float ring_a = 1.0 - smoothstep(0.8, 2.0, abs(cr - 43.0));
                out_c = blend_over(out_c, vec4(0.58, 0.68, 0.82, ring_a * 0.88));
                // Inner subtle ring
                float iring_a = 1.0 - smoothstep(0.6, 1.6, abs(cr - 30.0));
                out_c = blend_over(out_c, vec4(0.42, 0.52, 0.66, iring_a * 0.35));

                // Rotate dial coordinates by -map_yaw so North pointer rotates live
                float sy = sin(-map_yaw);
                float cy = cos(-map_yaw);
                vec2 rcp = vec2(cp.x * cy - cp.y * sy, cp.x * sy + cp.y * cy);
                float ang = atan(rcp.x, -rcp.y); // 0 = North (-Y)
                float step_ang = 0.5235988; // 30 deg -> 12 ticks
                float local_a = abs(mod(ang + step_ang * 0.5, step_ang) - step_ang * 0.5);
                float dist_tick = local_a * cr;
                bool is_card = abs(mod(ang + 0.785398, 1.570796) - 0.785398) < 0.08;
                float tick_in = is_card ? 31.0 : 35.5;
                if (cr >= tick_in && cr <= 41.5 && dist_tick < (is_card ? 1.3 : 0.8)) {
                    bool is_north = abs(ang) < 0.18;
                    vec3 tcol = is_north ? vec3(0.96, 0.36, 0.28) : (is_card ? vec3(0.92, 0.94, 0.98) : vec3(0.60, 0.68, 0.78));
                    out_c = blend_over(out_c, vec4(tcol, 0.95));
                }
                // North pointer needle (warm red/gold triangle)
                if (rcp.y < -4.0 && rcp.y > -28.0 && abs(rcp.x) < (1.0 - (-rcp.y - 4.0) / 24.0) * 5.2) {
                    out_c = blend_over(out_c, vec4(0.96, 0.36, 0.28, 0.96));
                }
                // South pointer needle (cool slate)
                if (rcp.y > 4.0 && rcp.y < 24.0 && abs(rcp.x) < (1.0 - (rcp.y - 4.0) / 20.0) * 4.4) {
                    out_c = blend_over(out_c, vec4(0.62, 0.70, 0.80, 0.82));
                }
                // Center dot
                float dot_a = 1.0 - smoothstep(2.2, 3.6, cr);
                out_c = blend_over(out_c, vec4(0.96, 0.86, 0.48, dot_a));
            }

            vec3 glass_rgb = vec3(0.07, 0.09, 0.12);
            vec3 glass_bd = vec3(0.55, 0.64, 0.76);

            // 2. Top-center mode title pill (center_x, y=35)
            float cx_mid = sz.x * 0.5;
            float d_tc = sd_round_box(p - vec2(cx_mid, 35.0), vec2(52.0, 15.0), 10.0);
            if (d_tc < 1.5) {
                float a = 1.0 - smoothstep(0.0, 1.5, d_tc);
                vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.0, 0.2, d_tc) * 0.38);
                out_c = blend_over(out_c, vec4(col, a * 0.86));
                int lx = int(p.x - (cx_mid - 28.0));
                int ly = 32 + (int(p.y) - 21);
                if (lx >= 0 && lx < 140 && ly >= 32 && ly < 60) {
                    uint code = read_hud_byte(lx, ly);
                    if (code > 0u) {
                        out_c = blend_over(out_c, decode_gameplay_hud(code));
                    }
                }
            }

            // 3. Top-right exploration & FPS pill
            float tr_cx = sz.x - 100.0;
            float d_tr = sd_round_box(p - vec2(tr_cx, 35.0), vec2(80.0, 16.0), 10.0);
            if (d_tr < 1.5) {
                float a = 1.0 - smoothstep(0.0, 1.5, d_tr);
                vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.0, 0.2, d_tr) * 0.38);
                out_c = blend_over(out_c, vec4(col, a * 0.86));
                int lx = int(p.x - (tr_cx - 66.0));
                int ly = 64 + (int(p.y) - 21);
                if (lx >= 0 && lx < 160 && ly >= 64 && ly < 92) {
                    uint code = read_hud_byte(lx, ly);
                    if (code > 0u) {
                        out_c = blend_over(out_c, decode_gameplay_hud(code));
                    }
                }
            }

            // 4. Bottom-center controls hint pill
            float d_bc = sd_round_box(p - vec2(cx_mid, sz.y - 32.0), vec2(205.0, 15.0), 10.0);
            if (d_bc < 1.5) {
                float a = 1.0 - smoothstep(0.0, 1.5, d_bc);
                vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.0, 0.2, d_bc) * 0.38);
                out_c = blend_over(out_c, vec4(col, a * 0.86));
                int lx = int(p.x - (cx_mid - 190.0));
                int ly = 96 + (int(p.y) - int(sz.y - 46.0));
                if (lx >= 0 && lx < 480 && ly >= 96 && ly < 124) {
                    uint code = read_hud_byte(lx, ly);
                    if (code > 0u) {
                        out_c = blend_over(out_c, decode_gameplay_hud(code));
                    }
                }
            }

            // 5. Left BOLGELER panel (ONLY in Surface mode — hud_canvas y=140..600, x=0..320)
            uint biome_panel_open = read_hud_byte(98, 950);
            uint is_surface_layer = read_hud_byte(99, 950);
            uint search_focused = read_hud_byte(192, 949);
            if (is_surface_layer == 1u) {
                if (biome_panel_open == 1u) {
                    float d_bp = sd_round_box(p - vec2(180.0, 270.0), vec2(160.0, 250.0), 12.0);
                    if (d_bp < 1.5) {
                        float a = 1.0 - smoothstep(0.0, 1.5, d_bp);
                        vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.2, 0.2, d_bp) * 0.42);
                        out_c = blend_over(out_c, vec4(col, a * 0.84));
                        // Search input inset box (x=30..330, y=56..84)
                        float d_sb = sd_round_box(p - vec2(180.0, 70.0), vec2(150.0, 14.0), 7.0);
                        if (d_sb < 1.2) {
                            vec3 sb_bd = (search_focused == 1u) ? vec3(0.32, 0.82, 0.98) : vec3(0.36, 0.44, 0.56);
                            vec3 sb_col = mix(vec3(0.04, 0.055, 0.08), sb_bd, smoothstep(-1.0, 0.2, d_sb) * 0.72);
                            out_c = blend_over(out_c, vec4(sb_col, (1.0 - smoothstep(0.0, 1.2, d_sb)) * 0.88));
                        }
                        int lx = int(p.x) - 20;
                        int ly = 140 + (int(p.y) - 20);
                        if (lx >= 0 && lx < 320 && ly >= 140 && ly < 600) {
                            uint code = read_hud_byte(lx, ly);
                            if (code > 0u) {
                                out_c = blend_over(out_c, decode_gameplay_hud(code));
                            }
                        }
                    }
                } else {
                    float d_bt = sd_round_box(p - vec2(88.0, 34.0), vec2(68.0, 14.0), 9.0);
                    if (d_bt < 1.5) {
                        float a = 1.0 - smoothstep(0.0, 1.5, d_bt);
                        vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.2, 0.2, d_bt) * 0.45);
                        out_c = blend_over(out_c, vec4(col, a * 0.80));
                        int lx = int(p.x) - 20;
                        int ly = 140 + (int(p.y) - 20);
                        if (lx >= 0 && lx < 136 && ly >= 140 && ly < 168) {
                            uint code = read_hud_byte(lx, ly);
                            if (code > 0u) {
                                out_c = blend_over(out_c, decode_gameplay_hud(code));
                            }
                        }
                    }
                }
            }

            // 6. Right-center KATMANLAR panel (active in all 3 layers — hud_canvas y=610..910, x=0..248)
            uint layers_open = read_hud_byte(190, 949);
            uint active_row = read_hud_byte(191, 949);
            if (layers_open == 1u) {
                vec2 lp_orig = vec2(sz.x - 268.0, sz.y * 0.5 - 150.0);
                vec2 lp_c = lp_orig + vec2(124.0, 150.0);
                float d_lp = sd_round_box(p - lp_c, vec2(124.0, 150.0), 12.0);
                if (d_lp < 1.5) {
                    float a = 1.0 - smoothstep(0.0, 1.5, d_lp);
                    vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.2, 0.2, d_lp) * 0.42);
                    out_c = blend_over(out_c, vec4(col, a * 0.86));
                    float llx = p.x - lp_orig.x;
                    float lly = p.y - lp_orig.y;
                    for (uint i = 0u; i < 6u; i++) {
                        float ry = 36.0 + float(i) * 36.0;
                        float d_row = sd_round_box(vec2(llx - 124.0, lly - (ry + 16.0)), vec2(114.0, 15.0), 7.0);
                        if (d_row < 1.2) {
                            bool is_act = (i == active_row);
                            vec3 r_bg = is_act ? vec3(0.22, 0.17, 0.08) : vec3(0.10, 0.125, 0.165);
                            vec3 r_bd = is_act ? vec3(0.95, 0.76, 0.30) : vec3(0.32, 0.38, 0.48);
                            float bd_t = smoothstep(-1.0, 0.2, d_row);
                            vec3 rc = mix(r_bg, r_bd, bd_t * (is_act ? 0.90 : 0.48));
                            out_c = blend_over(out_c, vec4(rc, (1.0 - smoothstep(0.0, 1.2, d_row)) * 0.92));
                            // Status dot on left of card
                            float dot_d = length(vec2(llx - 21.0, lly - (ry + 16.0)));
                            if (dot_d < 4.0) {
                                vec3 dcol = is_act ? vec3(0.98, 0.80, 0.28) : vec3(0.62, 0.70, 0.80);
                                out_c = blend_over(out_c, vec4(dcol, 1.0 - smoothstep(2.5, 4.0, dot_d)));
                            }
                        }
                    }
                    // Bottom-right quick-step buttons (^ and v)
                    float d_up = sd_round_box(vec2(llx - 188.0, lly - 273.0), vec2(14.0, 14.0), 6.0);
                    float d_dn = sd_round_box(vec2(llx - 222.0, lly - 273.0), vec2(14.0, 14.0), 6.0);
                    if (d_up < 1.2) {
                        vec3 bc = mix(vec3(0.11, 0.14, 0.18), glass_bd, smoothstep(-1.0, 0.2, d_up) * 0.55);
                        out_c = blend_over(out_c, vec4(bc, (1.0 - smoothstep(0.0, 1.2, d_up)) * 0.90));
                    }
                    if (d_dn < 1.2) {
                        vec3 bc = mix(vec3(0.11, 0.14, 0.18), glass_bd, smoothstep(-1.0, 0.2, d_dn) * 0.55);
                        out_c = blend_over(out_c, vec4(bc, (1.0 - smoothstep(0.0, 1.2, d_dn)) * 0.90));
                    }
                    int tx = int(llx);
                    int ty = 610 + int(lly);
                    if (tx >= 0 && tx < 248 && ty >= 610 && ty < 910) {
                        uint code = read_hud_byte(tx, ty);
                        if (code > 0u) {
                            out_c = blend_over(out_c, decode_gameplay_hud(code));
                        }
                    }
                }
            } else {
                vec2 lc_c = vec2(sz.x - 80.0, sz.y * 0.5);
                float d_lc = sd_round_box(p - lc_c, vec2(60.0, 16.0), 9.0);
                if (d_lc < 1.5) {
                    float a = 1.0 - smoothstep(0.0, 1.5, d_lc);
                    vec3 col = mix(glass_rgb, glass_bd, smoothstep(-1.2, 0.2, d_lc) * 0.45);
                    out_c = blend_over(out_c, vec4(col, a * 0.84));
                    int tx = int(p.x - (sz.x - 140.0));
                    int ty = 610 + int(p.y - (sz.y * 0.5 - 16.0));
                    if (tx >= 0 && tx < 120 && ty >= 610 && ty < 642) {
                        uint code = read_hud_byte(tx, ty);
                        if (code > 0u) {
                            out_c = blend_over(out_c, decode_gameplay_hud(code));
                        }
                    }
                }
            }

            // 7. Live Mouse Hover X Y Z Pill + Custom Vector Map Cursor
            vec2 mpos = vec2(read_hud_f32(180, 949), read_hud_f32(184, 949));
            uint cur_state = read_hud_byte(188, 949);
            uint coord_ok = read_hud_byte(189, 949);
            if (coord_ok == 1u) {
                vec2 c_orig = clamp(mpos + vec2(18.0, 16.0), vec2(8.0), sz - vec2(190.0, 34.0));
                float d_cp = sd_round_box(p - (c_orig + vec2(89.0, 12.0)), vec2(89.0, 12.0), 6.0);
                if (d_cp < 1.2) {
                    vec3 cc = mix(vec3(0.05, 0.07, 0.10), vec3(0.58, 0.68, 0.82), smoothstep(-1.0, 0.2, d_cp) * 0.55);
                    out_c = blend_over(out_c, vec4(cc, (1.0 - smoothstep(0.0, 1.2, d_cp)) * 0.88));
                    int tx = int(p.x - c_orig.x);
                    int ty = 916 + int(p.y - c_orig.y);
                    if (tx >= 0 && tx < 178 && ty >= 916 && ty < 944) {
                        uint code = read_hud_byte(tx, ty);
                        if (code > 0u) {
                            out_c = blend_over(out_c, decode_gameplay_hud(code));
                        }
                    }
                }
            }
            if (cur_state > 0u) {
                vec2 cd = p - mpos;
                if (cur_state == 2u) {
                    float ring_r = length(cd);
                    float ra = 1.0 - smoothstep(0.8, 1.8, abs(ring_r - 12.0));
                    out_c = blend_over(out_c, vec4(0.96, 0.82, 0.38, ra * 0.80));
                }
                if (cd.x >= -2.0 && cd.x <= 18.0 && cd.y >= -2.0 && cd.y <= 22.0) {
                    float s1 = cd.x - cd.y * 0.12;
                    float s2 = cd.y - cd.x * 1.15;
                    float inside_arrow = max(max(-s1, -s2), length(cd) - 18.0);
                    float notch = 13.5 - (cd.x * 0.72 + cd.y * 0.78);
                    float arrow_d = max(inside_arrow, notch * -0.5);
                    if (arrow_d < 1.8) {
                        vec3 c_fill = mix(vec3(0.98, 0.99, 1.00), vec3(0.95, 0.82, 0.42), clamp(length(cd) / 18.0, 0.0, 1.0));
                        vec3 c_col = (arrow_d > 0.2) ? vec3(0.06, 0.08, 0.12) : c_fill;
                        out_c = blend_over(out_c, vec4(c_col, 1.0 - smoothstep(1.0, 1.8, arrow_d)));
                    }
                }
            }

            out_color = out_c;
            return;
        }
        ivec2 origin = (img_size - ivec2(512, 480)) / 2;
        ivec2 lp = pixel - origin;

        if (lp.x >= 0 && lp.x < 512 && lp.y >= 0 && lp.y < 480) {
            uint idx = uint(lp.y * 512 + lp.x);
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code == 1u) {
                float gy = clamp(float(lp.y) / 480.0, 0.0, 1.0);
                vec3 bg = mix(vec3(0.115, 0.138, 0.172), vec3(0.078, 0.094, 0.122), gy);
                if (lp.y == 1) bg += vec3(0.045, 0.052, 0.065);
                out_color = vec4(bg, 0.94);
                return;
            } else if (code == 2u) {
                out_color = vec4(0.056, 0.068, 0.090, 0.96);
                return;
            } else if (code == 3u) {
                out_color = vec4(0.95, 0.96, 0.98, 1.0);
                return;
            } else if (code == 4u) {
                out_color = vec4(0.95, 0.74, 0.36, 1.0);
                return;
            } else if (code == 5u) {
                out_color = vec4(0.32, 0.82, 0.52, 1.0);
                return;
            } else if (code == 6u) {
                out_color = vec4(0.135, 0.160, 0.198, 0.95);
                return;
            } else if (code == 7u) {
                out_color = vec4(0.185, 0.220, 0.272, 0.97);
                return;
            } else if (code == 8u) {
                out_color = vec4(0.28, 0.33, 0.41, 0.78);
                return;
            } else if (code == 9u) {
                out_color = vec4(0.92, 0.42, 0.40, 1.0);
                return;
            } else if (code == 10u) {
                out_color = vec4(0.088, 0.106, 0.136, 0.95);
                return;
            } else if (code == 11u) {
                out_color = vec4(0.92, 0.68, 0.34, 1.0);
                return;
            } else if (code == 12u) {
                out_color = vec4(0.62, 0.68, 0.76, 0.95);
                return;
            } else if (code == 13u) {
                out_color = vec4(0.064, 0.078, 0.102, 0.96);
                return;
            } else if (code == 14u) {
                out_color = vec4(0.68, 0.48, 0.28, 1.0);
                return;
            } else if (code == 15u) {
                out_color = vec4(0.38, 0.24, 0.14, 1.0);
                return;
            } else if ((code >= 16u && code <= 35u)
                       || (code >= 64u && code <= 83u)
                       || (code >= 96u && code <= 115u)
                       || (code >= 128u && code <= 147u)) {
                // 2B/2.5D Dünya Haritası (M tuşu + 4 Aşamalı Oluşum) kartografik & tektonik palet
                const vec3 MAP_PAL[20] = vec3[20](
                    vec3(0.03, 0.11, 0.30), // 16: Derin okyanus
                    vec3(0.06, 0.24, 0.44), // 17: Sığ kıta sahanlığı
                    vec3(0.09, 0.46, 0.54), // 18: Tropikal turkuaz resif
                    vec3(0.76, 0.86, 0.95), // 19: Kutup deniz buzu
                    vec3(0.94, 0.96, 1.00), // 20: Kutup buzulu / kar
                    vec3(0.42, 0.39, 0.31), // 21: Arktik tundra
                    vec3(0.14, 0.29, 0.16), // 22: Kuzey tayga
                    vec3(0.20, 0.44, 0.15), // 23: Ilıman orman / ova
                    vec3(0.08, 0.34, 0.10), // 24: Ekvator yağmur ormanı
                    vec3(0.56, 0.52, 0.24), // 25: Savan / step
                    vec3(0.84, 0.72, 0.46), // 26: Altın çöl / kumsal
                    vec3(0.66, 0.40, 0.25), // 27: Kızıl çöl kanyonu
                    vec3(0.46, 0.43, 0.40), // 28: Alp kayalık dağ
                    vec3(0.32, 0.42, 0.56), // 29: Enlem / Ekvator ızgara çizgisi
                    vec3(0.98, 0.22, 0.14), // 30: Şiddetli çarpışma / deprem fay hattı (kırmızı)
                    vec3(0.98, 0.62, 0.16), // 31: Orta fay / sıcak ekvator (turuncu)
                    vec3(0.18, 0.82, 0.96), // 32: Ayrılan rift / soğuk-nemli (camgöbeği)
                    vec3(0.22, 0.26, 0.38), // 33: Okyanusal levha (koyu arduvaz)
                    vec3(0.36, 0.42, 0.34), // 34: Kıtasal levha (zeytin-gri)
                    vec3(0.68, 0.26, 0.78)  // 35: Yüksek volkanik / aşırı nem (mor)
                );
                if (code >= 128u) {
                    out_color = vec4(MAP_PAL[code - 128u] * 0.42 + vec3(0.02, 0.02, 0.04), 1.0);
                } else if (code >= 96u) {
                    out_color = vec4(MAP_PAL[code - 96u] * 0.70, 1.0);
                } else if (code >= 64u) {
                    out_color = vec4(min(MAP_PAL[code - 64u] * 1.26 + vec3(0.04, 0.03, 0.01), vec3(1.0)), 1.0);
                } else {
                    out_color = vec4(MAP_PAL[code - 16u], 1.0);
                }
                return;
            } else if (code >= 40u && code <= 52u) {
                // Envanter 12x12 voksel piksel-sanat eşya ikon paleti (MAP_PAL 16..35 ile çakışmaz)
                const vec3 ICON_PAL[13] = vec3[13](
                    vec3(0.68, 0.48, 0.28), // 40: wood plank
                    vec3(0.38, 0.24, 0.14), // 41: dark bark
                    vec3(0.58, 0.60, 0.64), // 42: stone grey
                    vec3(0.38, 0.40, 0.44), // 43: stone dark
                    vec3(0.30, 0.72, 0.28), // 44: grass green
                    vec3(0.88, 0.78, 0.52), // 45: sand gold
                    vec3(0.24, 0.25, 0.30), // 46: basalt dark
                    vec3(0.92, 0.96, 1.00), // 47: snow white
                    vec3(1.00, 0.56, 0.14), // 48: flame orange
                    vec3(1.00, 0.92, 0.38), // 49: flame yellow
                    vec3(0.26, 0.94, 0.56), // 50: emerald glow
                    vec3(0.32, 0.76, 1.00), // 51: cool crystal
                    vec3(0.76, 0.80, 0.86)  // 52: iron/tool steel
                );
                out_color = vec4(ICON_PAL[code - 40u], 1.0);
                return;
            } else if (code == 53u) {
                out_color = vec4(0.16, 0.56, 0.34, 0.96);
                return;
            } else if (code == 54u) {
                out_color = vec4(0.17, 0.20, 0.25, 0.90);
                return;
            } else if (code == 55u) {
                out_color = vec4(0.34, 0.25, 0.14, 0.95);
                return;
            }
        }
        // Panel dışı karartma + yumuşak drop shadow
        vec2 q = max(max(vec2(0.0) - vec2(lp), vec2(lp) - vec2(511.0, 479.0)), vec2(0.0));
        float sd = length(q);
        float shadow = exp(-sd * 0.11) * 0.42;
        out_color = vec4(0.03, 0.045, 0.07, clamp(0.48 + shadow, 0.0, 0.88));
        return;
    }

    // 1. Etkileşimli Crosshair: içi açık kare (hollow-square) + 1px koyu dış gölge
    //    (bayt 495 = hit-marker X, 498 = mod, 499 = yay gerilme, 503 = kırma ilerleme halkası)
    ivec2 center = img_size / 2;
    ivec2 d = abs(pixel - center);
    if (d.x <= 22 && d.y <= 22) {
        uint ch_mode = read_hud_byte(498, 951);
        float bow_t = float(read_hud_byte(499, 951)) / 255.0;
        uint prog_u8 = read_hud_byte(503, 951);
        vec2 rel = vec2(pixel - center);
        float rad = length(rel);
        uint hm_u8 = read_hud_byte(495, 951);
        if (hm_u8 > 0u) {
            float hm = float(hm_u8) / 255.0;
            float diag_d = abs(abs(rel.x) - abs(rel.y)) * 0.70710678;
            float r_in = mix(7.0, 4.5, hm);
            float r_out = mix(13.5, 10.5, hm);
            float core = (1.0 - smoothstep(0.65, 1.45, diag_d))
                * smoothstep(r_in - 0.8, r_in + 0.4, rad)
                * (1.0 - smoothstep(r_out - 0.4, r_out + 0.8, rad));
            float glow = (1.0 - smoothstep(1.2, 3.0, diag_d))
                * smoothstep(r_in - 1.5, r_in + 0.2, rad)
                * (1.0 - smoothstep(r_out - 0.2, r_out + 1.8, rad))
                * 0.42;
            float hm_alpha = clamp((core * 0.95 + glow) * hm, 0.0, 0.96);
            if (hm_alpha > 0.01) {
                vec3 hm_col = mix(vec3(1.0, 0.28, 0.22), vec3(1.0, 0.92, 0.90), clamp(core, 0.0, 1.0));
                out_color = vec4(hm_col, hm_alpha);
                return;
            }
        }
        // Hollow-square yarı boyutu: nötrde 6px (13x13 dış kare, içi tamamen açık 11x11).
        // Yay gerilirken 10->5px daralır; blok kırarken +1px hafif genişler.
        int sq_s = (ch_mode == 5u) ? int(mix(10.0, 5.0, bow_t)) : (6 + ((prog_u8 > 2u) ? 1 : 0));
        int cheb = max(d.x, d.y);
        bool sq_line = (cheb == sq_s);
        bool sq_corner = sq_line && (d.x >= sq_s - 1 && d.y >= sq_s - 1);
        bool sq_shadow = (cheb == sq_s + 1);
        if (sq_line) {
            vec3 ch_col;
            float ch_alpha = 0.92;
            if (ch_mode == 5u) {
                // Yay germe: içe daralan kare + tam gerilmede altın/yeşil renk
                ch_col = mix(vec3(1.0, 0.96, 0.85), vec3(0.42, 0.96, 0.52), smoothstep(0.75, 1.0, bow_t));
                ch_alpha = 0.96;
            } else if (ch_mode == 2u) {
                // Yaban hayatı hedefi: kırmızı/mercan kare
                ch_col = vec3(0.98, 0.30, 0.26);
                ch_alpha = 0.96;
            } else if (ch_mode == 3u) {
                // Etkileşim (yatak/kapı/ateş/ocak): altın-camgöbeği kare
                ch_col = sq_corner ? vec3(1.00, 0.86, 0.36) : vec3(0.32, 0.88, 1.00);
                ch_alpha = 0.95;
            } else if (ch_mode == 4u) {
                // İnşa / Alan Yıkım: hassas camgöbeği kare çerçeve
                ch_col = vec3(0.36, 0.90, 1.00);
                ch_alpha = sq_corner ? 0.98 : 0.86;
            } else if (ch_mode == 1u) {
                // Kırılabilir blok / bitki: altın köşeli beyaz kare
                ch_col = sq_corner ? vec3(1.00, 0.86, 0.36) : vec3(1.00, 1.00, 1.00);
                ch_alpha = 0.94;
            } else {
                // Nötr: sade keskin beyaz içi açık kare
                ch_col = vec3(1.00, 1.00, 1.00);
                ch_alpha = 0.86;
            }
            out_color = vec4(ch_col, ch_alpha);
            return;
        }
        // Yaban hayatı modunda dış köşe vuruş tırnakları
        if (ch_mode == 2u && abs(d.x - d.y) == 0 && d.x >= sq_s + 2 && d.x <= sq_s + 3) {
            out_color = vec4(0.98, 0.30, 0.26, 0.92);
            return;
        }
        // Kırma ilerleme halkası (gölge köşelerinin üstünde temiz görünmesi için sq_shadow'dan önce)
        if (prog_u8 > 2u && rad >= 11.0 && rad <= 15.5) {
            float prog = float(prog_u8) / 255.0;
            float ang = atan(rel.x, -rel.y);
            float frac = fract((ang < 0.0 ? ang + 6.2831853 : ang) / 6.2831853);
            float ring_alpha = smoothstep(11.0, 11.9, rad) * (1.0 - smoothstep(14.5, 15.5, rad));
            if (frac <= prog) {
                vec3 fill_c = mix(vec3(0.98, 0.78, 0.24), vec3(0.36, 0.94, 0.46), prog);
                out_color = vec4(fill_c, 0.92 * ring_alpha);
            } else {
                out_color = vec4(0.08, 0.10, 0.13, 0.48 * ring_alpha);
            }
            return;
        }
        // Parlak gökyüzü ve karanlık mağaralarda okunabilirlik için 1px koyu dış gölge
        if (sq_shadow) {
            out_color = vec4(0.02, 0.04, 0.07, 0.56);
            return;
        }
    }

    // 2. Ekran altında ortalı 9-slotlu Hotbar HUD (hud_data satır 380..480 -> toast + banner + 9 slot!)
    {
        ivec2 hb_orig = ivec2((img_size.x - 512) / 2, img_size.y - 104);
        ivec2 hp = pixel - hb_orig;
        if (hp.x >= 0 && hp.x < 512 && hp.y >= 0 && hp.y < 100) {
            uint idx = uint((380 + hp.y) * 512 + hp.x);
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code == 1u) {
                out_color = vec4(0.118, 0.133, 0.169, 0.45);
                return;
            } else if (code == 2u) {
                out_color = vec4(0.080, 0.090, 0.115, 0.56);
                return;
            } else if (code == 3u) {
                out_color = vec4(0.96, 0.97, 0.99, 1.0);
                return;
            } else if (code == 4u) {
                out_color = vec4(0.94, 0.96, 1.00, 1.0);
                return;
            } else if (code == 5u) {
                out_color = vec4(0.52, 0.92, 0.64, 1.0);
                return;
            } else if (code == 6u) {
                out_color = vec4(0.150, 0.170, 0.215, 0.45);
                return;
            } else if (code == 7u) {
                out_color = vec4(0.260, 0.295, 0.365, 0.62);
                return;
            } else if (code == 8u) {
                out_color = vec4(1.00, 1.00, 1.00, 0.25);
                return;
            } else if (code == 9u) {
                out_color = vec4(0.92, 0.42, 0.40, 1.0);
                return;
            } else if (code == 10u) {
                out_color = vec4(0.118, 0.133, 0.169, 0.50);
                return;
            } else if (code == 11u) {
                out_color = vec4(1.00, 1.00, 1.00, 0.78);
                return;
            } else if (code == 12u) {
                out_color = vec4(0.76, 0.80, 0.86, 0.88);
                return;
            } else if (code == 13u) {
                out_color = vec4(0.080, 0.090, 0.115, 0.62);
                return;
            } else if ((code >= 40u && code <= 52u) || (code >= 14u && code <= 26u)) {
                const vec3 ICON_PAL[13] = vec3[13](
                    vec3(0.68, 0.48, 0.28), // wood plank
                    vec3(0.38, 0.24, 0.14), // dark bark
                    vec3(0.58, 0.60, 0.64), // stone grey
                    vec3(0.38, 0.40, 0.44), // stone dark
                    vec3(0.30, 0.72, 0.28), // grass green
                    vec3(0.88, 0.78, 0.52), // sand gold
                    vec3(0.24, 0.25, 0.30), // basalt dark
                    vec3(0.92, 0.96, 1.00), // snow white
                    vec3(1.00, 0.56, 0.14), // flame orange
                    vec3(1.00, 0.92, 0.38), // flame yellow
                    vec3(0.26, 0.94, 0.56), // emerald glow
                    vec3(0.32, 0.76, 1.00), // cool crystal
                    vec3(0.76, 0.80, 0.86)  // iron/tool steel
                );
                uint ci = (code >= 40u) ? (code - 40u) : (code - 14u);
                out_color = vec4(ICON_PAL[ci], 1.0);
                return;
            }
        }
    }

    // 3. Ekranın sol altında Minecraft tarzı Sohbet & Komut Konsolu (hud_data satır 200..372)
    {
        ivec2 con_orig = ivec2(16, img_size.y - 284);
        ivec2 cp = pixel - con_orig;
        if (cp.x >= 0 && cp.x < 512 && cp.y >= 0 && cp.y < 172) {
            uint idx = uint((200 + cp.y) * 512 + cp.x);
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code == 1u) {
                out_color = vec4(0.03, 0.05, 0.09, 0.80);
                return;
            } else if (code == 2u) {
                out_color = vec4(0.01, 0.02, 0.04, 0.90);
                return;
            } else if (code == 3u) {
                out_color = vec4(0.96, 0.98, 1.00, 1.0);
                return;
            } else if (code == 4u) {
                out_color = vec4(1.00, 0.86, 0.38, 1.0);
                return;
            } else if (code == 5u) {
                out_color = vec4(0.42, 0.95, 0.58, 1.0);
                return;
            } else if (code == 8u) {
                out_color = vec4(0.96, 0.80, 0.42, 0.92);
                return;
            } else if (code == 9u) {
                out_color = vec4(0.98, 0.38, 0.36, 1.0);
                return;
            } else if (code == 11u) {
                out_color = vec4(0.32, 0.88, 0.98, 1.0);
                return;
            } else if (code == 12u) {
                out_color = vec4(0.68, 0.75, 0.86, 1.0);
                return;
            } else if (code == 13u) {
                out_color = vec4(0.02, 0.04, 0.08, 0.95);
                return;
            }
        }
    }

    // 3b. Crosshair sağ kenarında Nordic-glass hedef bilgi hapı (hud_data satır 176..200)
    {
        ivec2 tip_orig = ivec2(img_size.x / 2 + 18, img_size.y / 2 - 12);
        ivec2 tp = pixel - tip_orig;
        if (tp.x >= 0 && tp.x < 380 && tp.y >= 0 && tp.y < 24) {
            uint idx = uint((176 + tp.y) * 512 + tp.x);
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code == 1u) {
                out_color = vec4(0.06, 0.085, 0.12, 0.72);
                return;
            } else if (code == 2u) {
                out_color = vec4(0.01, 0.02, 0.04, 0.90);
                return;
            } else if (code == 3u) {
                out_color = vec4(0.95, 0.97, 1.00, 1.0);
                return;
            } else if (code == 4u) {
                out_color = vec4(1.00, 0.84, 0.34, 1.0);
                return;
            } else if (code == 5u) {
                out_color = vec4(0.38, 0.93, 0.56, 1.0);
                return;
            } else if (code == 8u) {
                out_color = vec4(0.56, 0.68, 0.80, 0.46);
                return;
            } else if (code == 9u) {
                out_color = vec4(0.98, 0.34, 0.32, 1.0);
                return;
            } else if (code == 11u) {
                out_color = vec4(0.30, 0.86, 0.98, 1.0);
                return;
            } else if (code == 12u) {
                out_color = vec4(0.68, 0.75, 0.86, 1.0);
                return;
            }
        }
    }

    // 3c. Crosshair altında tek satır kompakt İnşa ölçü + maliyet hapı (hud_data satır 792..816, x=188..428 — chat ile çakışmaz!)
    {
        ivec2 b_orig = ivec2(img_size.x / 2 - 120, img_size.y / 2 + 18);
        ivec2 bp = pixel - b_orig;
        if (bp.x >= 0 && bp.x < 240 && bp.y >= 0 && bp.y < 24) {
            uint idx = uint((792 + bp.y) * 512 + (188 + bp.x));
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code == 1u) {
                out_color = vec4(0.05, 0.075, 0.11, 0.64);
                return;
            } else if (code == 2u) {
                out_color = vec4(0.01, 0.02, 0.04, 0.85);
                return;
            } else if (code == 3u) {
                out_color = vec4(0.95, 0.97, 1.00, 1.0);
                return;
            } else if (code == 4u) {
                out_color = vec4(1.00, 0.84, 0.34, 1.0);
                return;
            } else if (code == 5u) {
                out_color = vec4(0.38, 0.93, 0.56, 1.0);
                return;
            } else if (code == 8u) {
                out_color = vec4(0.56, 0.68, 0.80, 0.42);
                return;
            } else if (code == 9u) {
                out_color = vec4(0.98, 0.34, 0.32, 1.0);
                return;
            } else if (code == 11u) {
                out_color = vec4(0.30, 0.86, 0.98, 1.0);
                return;
            } else if (code == 12u) {
                out_color = vec4(0.68, 0.75, 0.86, 1.0);
                return;
            }
        }
    }

    // 4. Sol Üst (y=0..176) & Sağ Üst (y=480..656) Temiz İki Sütunlu Debug HUD (Voxelia / F3 tarzı)
    if (scene.screen_hud_params.z > 0.5 && pixel.y < 176) {
        uint code = 0u;
        if (pixel.x < 512) {
            uint idx = uint(pixel.y * 512 + pixel.x);
            code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
        } else if (pixel.x >= img_size.x - 512) {
            int rx = pixel.x - (img_size.x - 512);
            uint idx = uint((480 + pixel.y) * 512 + rx);
            code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
        }
        if (code == 1u) {
            out_color = vec4(0.05, 0.07, 0.11, 0.56);
            return;
        } else if (code == 2u) {
            out_color = vec4(0.0, 0.0, 0.0, 0.72);
            return;
        } else if (code == 3u) {
            out_color = vec4(0.96, 0.98, 1.00, 1.0);
            return;
        } else if (code == 4u) {
            out_color = vec4(1.00, 0.88, 0.45, 1.0);
            return;
        } else if (code == 5u) {
            out_color = vec4(0.55, 1.00, 0.62, 1.0);
            return;
        } else if (code == 9u) {
            out_color = vec4(0.98, 0.42, 0.38, 1.0);
            return;
        } else if (code == 11u) {
            out_color = vec4(0.42, 0.90, 0.98, 1.0);
            return;
        } else if (code == 12u) {
            out_color = vec4(0.76, 0.80, 0.88, 0.95);
            return;
        }
    }

    // 5. Oyun İçi HUD Katmanları (Saat/Mevsim, Üst-Orta Pusula, Sol-Alt Hayatta Kalma, Sağ-Üst Harita)
    {
        // 5a. Üst-Orta Pusula (hud_data y=656..720, x=224..512 -> 288x64)
        ivec2 comp_orig = ivec2((img_size.x - 288) / 2, 10);
        ivec2 cop = pixel - comp_orig;
        if (cop.x >= 0 && cop.x < 288 && cop.y >= 0 && cop.y < 64) {
            uint idx = uint((656 + cop.y) * 512 + (224 + cop.x));
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code != 0u) {
                vec4 c = decode_gameplay_hud(code);
                if (c.a > 0.0) {
                    out_color = c;
                    return;
                }
            }
        }

        // 5b. Sol-Alt Hayatta Kalma Göstergeleri (hud_data y=720..792, x=0..260 -> 260x72)
        // Dar pencerelerde (< 1060 px) hotbar 1. slotuyla çakışmaması için yukarı kaydırılır.
        int vit_y = (img_size.x < 1060) ? (img_size.y - 160) : (img_size.y - 84);
        ivec2 vit_orig = ivec2(16, vit_y);
        ivec2 vp = pixel - vit_orig;
        if (vp.x >= 0 && vp.x < 260 && vp.y >= 0 && vp.y < 72) {
            uint idx = uint((720 + vp.y) * 512 + vp.x);
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code != 0u) {
                vec4 c = decode_gameplay_hud(code);
                if (c.a > 0.0) {
                    out_color = c;
                    return;
                }
            }
        }

        // 5b2. Sağ-Alt Eşya / Olay Bildirimleri (hud_data y=720..792, x=260..512 -> 252x72)
        ivec2 toast_orig = ivec2(img_size.x - 268, img_size.y - 252);
        ivec2 tp = pixel - toast_orig;
        if (tp.x >= 0 && tp.x < 252 && tp.y >= 0 && tp.y < 72) {
            uint idx = uint((720 + tp.y) * 512 + (260 + tp.x));
            uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
            if (code != 0u) {
                vec4 c = decode_gameplay_hud(code);
                if (c.a > 0.0) {
                    out_color = c;
                    return;
                }
            }
        }

        // 5b3. Sağ-Alt Gerçek 3B Voxel Raymarched Elde Tutulan Eşya (alet, blok veya alevli meşale)
        {
            uint held_code = read_hud_byte(500, 951);
            if (held_code > 0u) {
                ivec2 vm_size = ivec2(min(img_size.x * 3 / 4, 960), min(img_size.y * 3 / 4, 680));
                ivec2 held_orig = ivec2(img_size.x - vm_size.x, img_size.y - vm_size.y);
                ivec2 hp = pixel - held_orig;
                if (hp.x >= 0 && hp.x < vm_size.x && hp.y >= 0 && hp.y < vm_size.y) {
                    uint item_id = held_code - 1u;
                    float bow_draw = float(read_hud_byte(499, 951)) / 255.0;
                    float bob_amp = float(read_hud_byte(501, 951)) / 255.0;
                    float swing_ph = float(read_hud_byte(502, 951)) / 255.0;
                    float mine_prog = float(read_hud_byte(503, 951)) / 255.0;
                    float equip_t = float(read_hud_byte(504, 951)) / 255.0;
                    float sway_x = (float(read_hud_byte(505, 951)) / 255.0) * 2.0 - 1.0;
                    float sway_y = (float(read_hud_byte(506, 951)) / 255.0) * 2.0 - 1.0;
                    uint combo_bits = read_hud_byte(507, 951);
                    float combo_sign = ((combo_bits & 1u) != 0u) ? -1.0 : 1.0;
                    float mine_held = ((combo_bits & 2u) != 0u) ? 1.0 : 0.0;
                    float hit_flash = float(read_hud_byte(508, 951)) / 255.0;
                    float eat_ph = float(read_hud_byte(509, 951)) / 255.0;
                    float throw_ph = float(read_hud_byte(510, 951)) / 255.0;
                    float t_now = scene.cam_pos_time.w;

                    float aspect = float(vm_size.x) / float(vm_size.y);
                    vec2 ndc = (vec2(hp) / vec2(vm_size)) * 2.0 - 1.0;
                    vec2 uv_h = vec2(ndc.x * aspect, ndc.y);
                    float idle_x = cos(t_now * 1.15) * 0.012;
                    float idle_y = sin(t_now * 2.25) * 0.018;
                    float bob_x = cos(t_now * 7.8) * 0.075 * bob_amp + idle_x + sway_x * 0.14;
                    float bob_y = abs(sin(t_now * 7.8)) * 0.085 * bob_amp + idle_y + sway_y * 0.10;
                    // Yumuşak kübik dip-and-rise değiştirme eğrisi (pop-in yok, hafif yaylanma)
                    float eq = clamp(equip_t, 0.0, 1.0);
                    float inv_eq = 1.0 - eq;
                    float equip_drop = (inv_eq * inv_eq * inv_eq) * 0.86;
                    float equip_overshoot = sin(eq * 3.1415926) * (1.0 - eq) * 0.06;
                    equip_drop -= equip_overshoot;
                    // Atma/fırlatma geri tepme itkisi (0..1 -> yumuşak öne itiş ve dönüş)
                    float th = clamp(throw_ph, 0.0, 1.0);
                    float throw_arc = sin(th * 3.1415926) * (1.0 - th * 0.35);
                    // C1-sürekli yumuşak 3 aşamalı vuruş yayı (sert türev kırılması olmadan)
                    float swing_strike = 0.0;
                    float swing_windup = 0.0;
                    float swing_recoil = 0.0;
                    if (swing_ph > 0.001) {
                        float sp = clamp(swing_ph, 0.0, 1.0);
                        swing_windup = sin(smoothstep(0.0, 0.24, sp) * 3.1415926) * (1.0 - smoothstep(0.20, 0.36, sp));
                        float strike_in = smoothstep(0.14, 0.46, sp);
                        float strike_out = 1.0 - smoothstep(0.56, 1.0, sp);
                        swing_strike = sin(strike_in * 1.5707963) * (strike_out * strike_out);
                        swing_recoil = sin(smoothstep(0.46, 0.64, sp) * 3.1415926) * 0.65;
                    }
                    // Basılı kazma sırasında kademeli gerilme (mining.timer / mining.interval)
                    float tension = mine_held * mine_prog * 0.14;

                    bool is_torch = (item_id == 10u);
                    bool is_axe = (item_id == 13u || item_id == 16u || item_id == 26u || item_id == 51u || item_id == 57u || item_id == 62u);
                    bool is_pick = (item_id == 14u || item_id == 17u || item_id == 27u || item_id == 52u || item_id == 58u || item_id == 63u);
                    bool is_shovel = (item_id == 18u || item_id == 19u || item_id == 28u || item_id == 53u || item_id == 59u || item_id == 64u);
                    bool is_sword = (item_id == 20u || item_id == 21u || item_id == 29u || item_id == 54u || item_id == 60u || item_id == 65u);
                    bool is_food = (item_id == 15u || item_id == 30u || item_id == 32u);
                    bool is_bow = (item_id == 42u);
                    bool is_hires = is_torch || is_axe || is_pick || is_shovel || is_sword || is_bow;

                    // Yiyecek yeme animasyonu: ağza doğru yumuşak yükselme + ritmik çiğneme salınımı
                    float eat_lift = 0.0;
                    float eat_chew = 0.0;
                    float eat_wobble = 0.0;
                    if (is_food && eat_ph > 0.002) {
                        float ep = clamp(eat_ph, 0.0, 1.0);
                        float up_k = smoothstep(0.0, 0.22, ep);
                        float down_k = 1.0 - smoothstep(0.86, 1.0, ep);
                        eat_lift = up_k * down_k;
                        float chew_env = smoothstep(0.18, 0.28, ep) * (1.0 - smoothstep(0.82, 0.92, ep));
                        eat_chew = abs(sin(ep * 21.9911486)) * chew_env;
                        eat_wobble = sin(ep * 43.9822972) * chew_env;
                    }
                    // Yay germe animasyonu (byte 499): merkeze çekilme ve tam gerilimde hafif titreme
                    float bow_pull = is_bow ? smoothstep(0.0, 1.0, bow_draw) : 0.0;
                    float bow_tremor = is_bow && bow_draw > 0.85 ? sin(t_now * 46.0) * (bow_draw - 0.85) * 0.06 : 0.0;

                    // 3B kamera ışını (ro.x(+) objeyi sola/nişangaha, ro.y(-) yukarı, ro.z(-) ileri taşır)
                    float x_arc = is_axe
                                ? (swing_strike * 1.18 - swing_windup * 0.24 - tension * 0.4)
                                : (is_sword
                                ? ((swing_strike * 1.24 - swing_windup * 0.26) * (combo_sign > 0.0 ? 1.0 : 0.72))
                                : (is_pick ? (swing_strike * 0.60 - swing_windup * 0.16 - swing_recoil * 0.10 - tension * 0.3)
                                : (is_shovel ? (swing_strike * 0.74 - swing_windup * 0.14)
                                             : (swing_strike * 0.58 - swing_windup * 0.10))));
                    float shovel_lift = is_shovel ? (sin(clamp((swing_ph - 0.42) / 0.58, 0.0, 1.0) * 3.1415926) * 0.28) : 0.0;
                    float y_arc = sin(swing_strike * 3.1415926) * (is_pick ? 0.38 : (is_hires ? 0.26 : 0.18))
                                - swing_windup * (is_pick ? 0.22 : 0.14)
                                - swing_recoil * 0.08
                                + shovel_lift
                                - tension * 0.35
                                + throw_arc * 0.24;
                    float z_arc = is_shovel ? (swing_strike * 0.64 - swing_windup * 0.20)
                                            : (is_hires ? (swing_strike * 0.54 - swing_windup * 0.18 - swing_recoil * 0.12 - hit_flash * 0.05)
                                                        : (swing_strike * 0.34 - swing_windup * 0.10));
                    z_arc += throw_arc * 0.48;
                    float base_x = is_bow ? -0.78 : (is_hires ? -0.76 : -0.96);
                    float base_y = is_bow ? 0.42 : (is_hires ? 0.50 : 0.66);
                    float base_z = is_bow ? 3.55 : (is_hires ? 3.55 : 4.20);
                    float eat_x = eat_lift * 0.74 + eat_wobble * 0.03;
                    float eat_y = eat_lift * 0.48 - eat_chew * 0.16;
                    float eat_z = eat_lift * 1.12 + eat_chew * 0.08;
                    vec3 ro = vec3(
                        base_x - bob_x + x_arc + eat_x + bow_pull * 0.48 + bow_tremor,
                        base_y + bob_y - y_arc + equip_drop - eat_y - bow_pull * 0.14,
                        base_z - z_arc - eat_z + bow_pull * 0.32
                    );
                    vec3 rd = normalize(vec3(uv_h.x * 0.72, -uv_h.y * 0.72, -1.42));

                    // Eşya türüne göre doğal birinci şahıs tutuş açısı:
                    // Aletlerin -X bıçak/uç ekseni pozitif yaw ile ileri (-Z) ve hafif sola (-X) bakar.
                    float yaw_a = (is_torch ? 0.36
                                : (is_bow ? (0.98 - bow_pull * 0.08)
                                : (is_axe ? 1.15
                                : (is_pick ? 1.05
                                : (is_shovel ? 0.92
                                : (is_sword ? 1.18
                                : ((item_id == 0u) ? 0.85 : 0.72))))))) + sway_x * 0.09 + eat_lift * 0.28 + eat_wobble * 0.06;
                    float pitch_a = (is_torch ? -0.14
                                  : (is_bow ? (-0.06 - bow_pull * 0.06)
                                  : (is_shovel ? -0.22
                                  : (is_axe ? -0.16
                                  : (is_sword ? -0.18
                                  : (is_hires ? -0.14
                                  : ((item_id == 0u) ? -0.18 : 0.38))))))) + equip_drop * 0.45 + sway_y * 0.08 - throw_arc * 0.38 - eat_lift * 0.46 + eat_chew * 0.22;
                    float roll_a = (is_bow ? (-0.16 + bow_pull * 0.14) : (is_axe ? 0.08 : (is_sword ? 0.12 : (is_pick ? 0.06 : (is_shovel ? 0.04 : 0.0))))) + sway_x * 0.07 + eat_wobble * 0.08;
                    if (is_axe) {
                        // Balta: sağ-alttan nişangaha geniş çapraz kesme
                        yaw_a += swing_strike * 0.76 - swing_windup * 0.30 - tension * 0.45;
                        pitch_a -= swing_strike * 0.62 - swing_windup * 0.26 - swing_recoil * 0.12;
                        roll_a += swing_strike * 0.42 - swing_windup * 0.16;
                    } else if (is_sword) {
                        // Kılıç: sol tıkta dönüşümlü çapraz/yatay savurma (combo 1 <-> 2)
                        yaw_a += (swing_strike * 0.96 - swing_windup * 0.34) * combo_sign;
                        pitch_a -= swing_strike * 0.54 - swing_windup * 0.20;
                        roll_a += (swing_strike * 0.62 - swing_windup * 0.18) * combo_sign;
                    } else if (is_pick) {
                        // Kazma: geri çekilme -> sert dikey iniş -> hafif geri sekme
                        pitch_a -= swing_strike * 1.12 - swing_windup * 0.44 - swing_recoil * 0.20 - tension * 0.5;
                        yaw_a += swing_strike * 0.30 - swing_windup * 0.10;
                        roll_a += swing_strike * 0.14;
                    } else if (is_shovel) {
                        // Kürek: öne-aşağı dalış ve hafif yukarı küreme
                        pitch_a += swing_strike * 0.56 - swing_windup * 0.42 + shovel_lift * 0.45;
                        yaw_a += swing_strike * 0.42 - swing_windup * 0.14;
                        roll_a -= swing_strike * 0.24;
                    } else {
                        // Blok: öne-içe dokunma
                        pitch_a -= swing_strike * 0.42 - swing_windup * 0.12;
                        yaw_a += swing_strike * 0.28 - swing_windup * 0.08;
                    }

                    // Işını 3B lokal voksel uzayına döndür (hires araçlar: 16x24x16, diğerleri: 12x12x12)
                    if (abs(roll_a) > 0.001) {
                        ro.xy = rot2d(roll_a) * ro.xy;
                        rd.xy = rot2d(roll_a) * rd.xy;
                    }
                    ro.yz = rot2d(pitch_a) * ro.yz;
                    rd.yz = rot2d(pitch_a) * rd.yz;
                    ro.xz = rot2d(yaw_a) * ro.xz;
                    rd.xz = rot2d(yaw_a) * rd.xz;

                    ivec3 grid_dim = is_hires ? ivec3(16, 24, 16) : ivec3(12, 12, 12);
                    vec3 v_ro = is_hires ? (ro * 11.5 + vec3(8.0, 12.2, 8.0)) : (ro * 6.0 + vec3(6.0));
                    vec3 inv_rd = 1.0 / mix(rd, vec3(1e-5), lessThan(abs(rd), vec3(1e-5)));
                    vec3 t0 = (vec3(0.0) - v_ro) * inv_rd;
                    vec3 t1 = (vec3(grid_dim) - v_ro) * inv_rd;
                    vec3 tmin_v = min(t0, t1);
                    vec3 tmax_v = max(t0, t1);
                    float t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.0));
                    float t_exit = min(min(tmax_v.x, tmax_v.y), tmax_v.z);

                    if (t_exit > t_enter) {
                        vec3 pos = v_ro + rd * (t_enter + 0.001);
                        ivec3 cell = ivec3(floor(pos));
                        ivec3 step_d = ivec3(sign(rd));
                        vec3 t_delta = abs(inv_rd);
                        vec3 t_max = ((vec3(cell) + max(vec3(step_d), vec3(0.0))) - pos) * inv_rd;
                        vec3 face_n = vec3(0.0, 1.0, 0.0);
                        if (tmin_v.x >= tmin_v.y && tmin_v.x >= tmin_v.z) face_n = vec3(-sign(rd.x), 0.0, 0.0);
                        else if (tmin_v.y >= tmin_v.z) face_n = vec3(0.0, -sign(rd.y), 0.0);
                        else face_n = vec3(0.0, 0.0, -sign(rd.z));

                        int max_steps = is_hires ? 64 : 36;
                        for (int s = 0; s < max_steps; s++) {
                            if (any(lessThan(cell, ivec3(0))) || any(greaterThanEqual(cell, grid_dim))) {
                                break;
                            }
                            vec4 vox = is_hires
                                ? sample_held_hires_voxel(cell, item_id, t_now, bow_pull)
                                : sample_held_voxel(cell, item_id, t_now, bow_pull);
                            if (vox.a > 0.5) {
                                // Gerçek 3B dünya ışıklandırması (güneş yönü + gece/gündüz + meşale alevi)
                                vec3 col = vox.rgb;
                                if (vox.a < 1.5 || vox.a > 2.5) {
                                    float day_t = smoothstep(-0.18, 0.25, scene.sun_dir_intensity.y);
                                    float sunset_t = smoothstep(-0.12, 0.08, scene.sun_dir_intensity.y) * (1.0 - smoothstep(0.14, 0.44, scene.sun_dir_intensity.y));
                                    vec3 sun_w = normalize(scene.sun_dir_intensity.xyz + vec3(0.0, 0.001, 0.0));
                                    vec3 ldir = normalize(mix(vec3(0.45, 0.78, 0.42), vec3(sun_w.x * 0.5 + 0.35, max(sun_w.y, 0.28), 0.42), day_t));
                                    float ndl = max(dot(face_n, ldir), 0.0);
                                    float amb = mix(0.24, 0.44, day_t);
                                    float diff = ndl * mix(0.28, 0.78, day_t);
                                    float side_shade = (face_n.y > 0.5) ? 1.06 : ((face_n.x != 0.0) ? 0.90 : 0.78);
                                    // Hafif 3B voksel komşu AO (sap-baş birleşiminde ve girintilerde derinlik)
                                    ivec3 n_i = ivec3(round(face_n));
                                    ivec3 t1 = (abs(n_i.x) > 0) ? ivec3(0, 1, 0) : ivec3(1, 0, 0);
                                    ivec3 t2 = (abs(n_i.z) > 0) ? ivec3(0, 1, 0) : ivec3(0, 0, 1);
                                    ivec3 front = cell + n_i;
                                    float occ = 0.0;
                                    if (is_hires) {
                                        occ += (sample_held_hires_voxel(front + t1, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_hires_voxel(front - t1, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_hires_voxel(front + t2, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_hires_voxel(front - t2, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                    } else {
                                        occ += (sample_held_voxel(front + t1, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_voxel(front - t1, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_voxel(front + t2, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                        occ += (sample_held_voxel(front - t2, item_id, t_now, bow_pull).a > 0.5) ? 1.0 : 0.0;
                                    }
                                    float vox_ao = 1.0 - occ * 0.085;
                                    // Sıcak güneş + serin gökyüzü dolgu ışığı
                                    vec3 sun_col = mix(vec3(0.62, 0.70, 0.88), mix(vec3(1.06, 0.96, 0.84), vec3(1.12, 0.70, 0.42), sunset_t), day_t);
                                    vec3 sky_fill = mix(vec3(0.14, 0.20, 0.34), vec3(0.28, 0.36, 0.48), day_t);
                                    vec3 lit = col * (sky_fill + sun_col * (amb * 0.45 + diff)) * side_shade * vox_ao;
                                    // Hafif 3B kenar vurgusu (micro-bevel / Fresnel rim highlight)
                                    float rim = pow(clamp(1.0 - abs(dot(face_n, -rd)), 0.0, 1.0), 2.4);
                                    if (!is_hires) {
                                        float edge_x = (cell.x == 2 || cell.x == 9) ? 1.0 : 0.0;
                                        float edge_y = (cell.y == 2 || cell.y == 9) ? 1.0 : 0.0;
                                        float edge_z = (cell.z == 2 || cell.z == 9) ? 1.0 : 0.0;
                                        float is_bevel = step(1.5, edge_x + edge_y + edge_z);
                                        lit += col * (is_bevel * 0.10 + rim * 0.08) * mix(0.45, 1.0, day_t);
                                    } else {
                                        lit += col * (rim * 0.14) * mix(0.45, 1.0, day_t);
                                    }
                                    // Meşale ahşap sapının üstüne kendi ateşinden sıcak ışık vur
                                    if (item_id == 10u) {
                                        float to_flame = clamp(1.0 - max(15.0 - float(cell.y), 0.0) / 11.0, 0.0, 1.0);
                                        float flk = 0.88 + 0.12 * sin(t_now * 15.0);
                                        lit += col * vec3(1.0, 0.55, 0.18) * to_flame * (0.45 + 0.45 * max(face_n.y, 0.0)) * flk;
                                    }
                                    // Parlak buz/ayna/prizma specular
                                    if (vox.a > 2.5) {
                                        vec3 hdir = normalize(ldir - rd);
                                        float spec = pow(max(dot(face_n, hdir), 0.0), 20.0);
                                        lit += vec3(0.75, 0.88, 1.0) * spec * 0.55;
                                    }
                                    col = lit;
                                }
                                out_color = vec4(clamp(col, vec3(0.0), vec3(1.0)), 1.0);
                                return;
                            }
                            if (t_max.x < t_max.y) {
                                if (t_max.x < t_max.z) {
                                    cell.x += step_d.x;
                                    t_max.x += t_delta.x;
                                    face_n = vec3(-float(step_d.x), 0.0, 0.0);
                                } else {
                                    cell.z += step_d.z;
                                    t_max.z += t_delta.z;
                                    face_n = vec3(0.0, 0.0, -float(step_d.z));
                                }
                            } else {
                                if (t_max.y < t_max.z) {
                                    cell.y += step_d.y;
                                    t_max.y += t_delta.y;
                                    face_n = vec3(0.0, -float(step_d.y), 0.0);
                                } else {
                                    cell.z += step_d.z;
                                    t_max.z += t_delta.z;
                                    face_n = vec3(0.0, 0.0, -float(step_d.z));
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5b4. Sol-Alt Gerçek 3B Voxel Raymarched Sol-El (Offhand) Eşya (satır 951, bayt 494)
        {
            uint offhand_code = read_hud_byte(494, 951);
            if (offhand_code > 0u) {
                ivec2 ovm_size = ivec2(min(img_size.x * 2 / 3, 760), min(img_size.y * 2 / 3, 560));
                ivec2 off_orig = ivec2(0, img_size.y - ovm_size.y);
                ivec2 op = pixel - off_orig;
                if (op.x >= 0 && op.x < ovm_size.x && op.y >= 0 && op.y < ovm_size.y) {
                    uint item_id = offhand_code - 1u;
                    float bob_amp = float(read_hud_byte(501, 951)) / 255.0;
                    float sway_x = (float(read_hud_byte(505, 951)) / 255.0) * 2.0 - 1.0;
                    float sway_y = (float(read_hud_byte(506, 951)) / 255.0) * 2.0 - 1.0;
                    float t_now = scene.cam_pos_time.w;

                    float aspect = float(ovm_size.x) / float(ovm_size.y);
                    vec2 ndc = (vec2(op) / vec2(ovm_size)) * 2.0 - 1.0;
                    // X eksenini aynala ki sağ eldeki viewmodel doğal biçimde sol alt köşede dursun
                    vec2 uv_o = vec2(-ndc.x * aspect, ndc.y);
                    float bob_x = cos(t_now * 7.8 + 1.57) * 0.055 * bob_amp + cos(t_now * 1.15 + 0.8) * 0.010 - sway_x * 0.11;
                    float bob_y = abs(sin(t_now * 7.8 + 1.57)) * 0.065 * bob_amp + sin(t_now * 2.25 + 0.8) * 0.015 + sway_y * 0.08;

                    bool is_torch = (item_id == 10u);
                    bool is_axe = (item_id == 13u || item_id == 16u || item_id == 26u || item_id == 51u || item_id == 57u || item_id == 62u);
                    bool is_pick = (item_id == 14u || item_id == 17u || item_id == 27u || item_id == 52u || item_id == 58u || item_id == 63u);
                    bool is_shovel = (item_id == 18u || item_id == 19u || item_id == 28u || item_id == 53u || item_id == 59u || item_id == 64u);
                    bool is_sword = (item_id == 20u || item_id == 21u || item_id == 29u || item_id == 54u || item_id == 60u || item_id == 65u);
                    bool is_hires = is_torch || is_axe || is_pick || is_shovel || is_sword || (item_id == 42u);

                    vec3 ro = vec3(
                        (is_hires ? -0.96 : -1.08) - bob_x,
                        (is_hires ? 0.72 : 0.76) + bob_y,
                        (is_hires ? 4.25 : 4.65)
                    );
                    vec3 rd = normalize(vec3(uv_o.x * 0.72, -uv_o.y * 0.72, -1.42));

                    float yaw_a = (is_torch ? 0.34 : 0.95) - sway_x * 0.08;
                    float pitch_a = (is_torch ? -0.14 : 0.12) + sway_y * 0.06;
                    ro.yz = rot2d(pitch_a) * ro.yz;
                    rd.yz = rot2d(pitch_a) * rd.yz;
                    ro.xz = rot2d(yaw_a) * ro.xz;
                    rd.xz = rot2d(yaw_a) * rd.xz;

                    ivec3 grid_dim = is_hires ? ivec3(16, 24, 16) : ivec3(12, 12, 12);
                    vec3 v_ro = is_hires ? (ro * 11.5 + vec3(8.0, 12.2, 8.0)) : (ro * 6.0 + vec3(6.0));
                    vec3 inv_rd = 1.0 / mix(rd, vec3(1e-5), lessThan(abs(rd), vec3(1e-5)));
                    vec3 t0 = (vec3(0.0) - v_ro) * inv_rd;
                    vec3 t1 = (vec3(grid_dim) - v_ro) * inv_rd;
                    vec3 tmin_v = min(t0, t1);
                    vec3 tmax_v = max(t0, t1);
                    float t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.0));
                    float t_exit = min(min(tmax_v.x, tmax_v.y), tmax_v.z);

                    if (t_exit > t_enter) {
                        vec3 pos = v_ro + rd * (t_enter + 0.001);
                        ivec3 cell = ivec3(floor(pos));
                        ivec3 step_d = ivec3(sign(rd));
                        vec3 t_delta = abs(inv_rd);
                        vec3 t_max = ((vec3(cell) + max(vec3(step_d), vec3(0.0))) - pos) * inv_rd;
                        vec3 face_n = vec3(0.0, 1.0, 0.0);
                        if (tmin_v.x >= tmin_v.y && tmin_v.x >= tmin_v.z) face_n = vec3(-sign(rd.x), 0.0, 0.0);
                        else if (tmin_v.y >= tmin_v.z) face_n = vec3(0.0, -sign(rd.y), 0.0);
                        else face_n = vec3(0.0, 0.0, -sign(rd.z));

                        int max_steps = is_hires ? 64 : 36;
                        for (int s = 0; s < max_steps; s++) {
                            if (any(lessThan(cell, ivec3(0))) || any(greaterThanEqual(cell, grid_dim))) {
                                break;
                            }
                            vec4 vox = is_hires
                                ? sample_held_hires_voxel(cell, item_id, t_now, 0.0)
                                : sample_held_voxel(cell, item_id, t_now, 0.0);
                            if (vox.a > 0.5) {
                                vec3 col = vox.rgb;
                                if (vox.a < 1.5 || vox.a > 2.5) {
                                    float day_t = smoothstep(-0.18, 0.25, scene.sun_dir_intensity.y);
                                    float sunset_t = smoothstep(-0.12, 0.08, scene.sun_dir_intensity.y) * (1.0 - smoothstep(0.14, 0.44, scene.sun_dir_intensity.y));
                                    vec3 sun_w = normalize(scene.sun_dir_intensity.xyz + vec3(0.0, 0.001, 0.0));
                                    vec3 ldir = normalize(mix(vec3(0.45, 0.78, 0.42), vec3(sun_w.x * 0.5 + 0.35, max(sun_w.y, 0.28), 0.42), day_t));
                                    float ndl = max(dot(face_n, ldir), 0.0);
                                    float amb = mix(0.24, 0.44, day_t);
                                    float diff = ndl * mix(0.28, 0.78, day_t);
                                    float side_shade = (face_n.y > 0.5) ? 1.06 : ((face_n.x != 0.0) ? 0.90 : 0.78);
                                    vec3 sun_col = mix(vec3(0.62, 0.70, 0.88), mix(vec3(1.06, 0.96, 0.84), vec3(1.12, 0.70, 0.42), sunset_t), day_t);
                                    vec3 sky_fill = mix(vec3(0.14, 0.20, 0.34), vec3(0.28, 0.36, 0.48), day_t);
                                    vec3 lit = col * (sky_fill + sun_col * (amb * 0.45 + diff)) * side_shade;
                                    if (item_id == 10u) {
                                        float to_flame = clamp(1.0 - max(15.0 - float(cell.y), 0.0) / 11.0, 0.0, 1.0);
                                        float flk = 0.88 + 0.12 * sin(t_now * 15.0 + 1.1);
                                        lit += col * vec3(1.0, 0.55, 0.18) * to_flame * (0.45 + 0.45 * max(face_n.y, 0.0)) * flk;
                                    }
                                    col = lit;
                                }
                                out_color = vec4(clamp(col, vec3(0.0), vec3(1.0)), 1.0);
                                return;
                            }
                            if (t_max.x < t_max.y) {
                                if (t_max.x < t_max.z) {
                                    cell.x += step_d.x;
                                    t_max.x += t_delta.x;
                                    face_n = vec3(-float(step_d.x), 0.0, 0.0);
                                } else {
                                    cell.z += step_d.z;
                                    t_max.z += t_delta.z;
                                    face_n = vec3(0.0, 0.0, -float(step_d.z));
                                }
                            } else {
                                if (t_max.y < t_max.z) {
                                    cell.y += step_d.y;
                                    t_max.y += t_delta.y;
                                    face_n = vec3(0.0, -float(step_d.y), 0.0);
                                } else {
                                    cell.z += step_d.z;
                                    t_max.z += t_delta.z;
                                    face_n = vec3(0.0, 0.0, -float(step_d.z));
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5c. Sol-Üst Saat/Güneş-Ay/Mevsim/Derece & 5d. Sağ-Üst Kare Mini Harita (F3 kapalıyken)
        if (scene.screen_hud_params.z <= 0.5) {
            ivec2 clk_orig = ivec2(16, 14);
            ivec2 clp = pixel - clk_orig;
            if (clp.x >= 0 && clp.x < 224 && clp.y >= 0 && clp.y < 64) {
                uint idx = uint((656 + clp.y) * 512 + clp.x);
                uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
                if (code != 0u) {
                    vec4 c = decode_gameplay_hud(code);
                    if (c.a > 0.0) {
                        out_color = c;
                        return;
                    }
                }
            }

            ivec2 map_orig = ivec2(img_size.x - 194, 14);
            ivec2 mp = pixel - map_orig;
            if (mp.x >= 0 && mp.x < 180 && mp.y >= 0 && mp.y < 160) {
                uint idx = uint((792 + mp.y) * 512 + mp.x);
                uint code = (hud_data[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
                if (code != 0u) {
                    vec4 c = decode_gameplay_hud(code);
                    if (c.a > 0.0) {
                        out_color = c;
                        return;
                    }
                }
            }
        }
    }

    // Not: mode = 3.0 oyma önizlemesi artık havada yüzen küre yerine doğrudan `voxel_mesh.frag` ve `flora.frag`
    // içinde kırılacak gerçek 12.5 cm voksel kutularının yüzeyi üzerine çizilir!

    // 3B hologram önizlemeleri (6.25 cm mikro-voksel, malzeme renkli, hafif yanıp sönen, gömülü kısım kırmızı)
    // w = 1.0 + packed * 0.0001 (1.0000..=1.4095):
    //   bits 0..2 : shape_id (0=Kutu, 1=Küre, 2=Boş Kutu, 3=Rampa, 4=Silindir, 5=Boş Silindir, 6=Koni)
    //   bits 3..4 : ramp_yaw (0=+X, 1=-X, 2=+Z, 3=-Z)
    //   bit  5    : ramp_inverted
    //   bits 6..7 : p_state (0=canlı malzeme, 1=çek-doldur/kilitli/şablon, 2=geçersiz kırmızı)
    //   bits 8..11: mat_idx (0..=11 BUILD_MATERIALS indeksi)
    if (scene.brush_sphere.w > 0.01 && scene.brush_sphere.w < 2.5) {
        const float MICRO_VOX = 0.0625;
        vec2 ndc = v_uv * 2.0 - 1.0;
        vec4 p_far = scene.inv_view_proj * vec4(ndc, 0.5, 1.0);
        vec3 rd = normalize(p_far.xyz / p_far.w);
        // Standart-Z (near=0, far=1): sahne derinliğini kamera-göreli mesafeye çevir.
        float raw_depth = texture(depth_tex, v_uv).r;
        float scene_dist = 1e6;
        if (raw_depth < 0.9999995) {
            vec4 scene_p = scene.inv_view_proj * vec4(ndc, raw_depth, 1.0);
            scene_dist = length(scene_p.xyz / scene_p.w);
        }
        vec3 b_center = scene.brush_sphere.xyz;
        float bm = scene.brush_sphere.w;
        bool is_mc_outline = (bm > 2.25 && bm < 2.75);
        uint packed = uint(max(0.0, round((bm - 1.0) * 10000.0)));
        uint shape_id = is_mc_outline ? 0u : (packed & 7u);
        uint ramp_yaw = (packed >> 3u) & 3u;
        bool ramp_inv = ((packed >> 5u) & 1u) != 0u;
        uint p_state = is_mc_outline ? 0u : ((packed >> 6u) & 3u);
        uint mat_code = (packed >> 8u) & 31u;
        bool is_invalid_build = (p_state == 2u);
        bool is_highlight_state = (p_state == 1u);
        bool is_ghost_state = (p_state == 3u);

        vec3 he = max(scene.point_light_meta.yzw, vec3(0.03125));
        float t_anim = scene.cam_pos_time.w;
        // Lay of the Land tarzı yumuşak yanıp sönme: bloğun gerçek rengini gösterip arkayı da okutur.
        float pulse = is_invalid_build
            ? (0.45 + 0.55 * abs(sin(t_anim * 4.5)))
            : (is_ghost_state
                ? (0.45 + 0.55 * (0.5 + 0.5 * sin(t_anim * 3.8)))
                : (is_highlight_state
                    ? (0.58 + 0.34 * sin(t_anim * 3.4))
                    : (0.46 + 0.34 * sin(t_anim * 2.4))));
        float preview_vis = is_ghost_state ? (0.42 * pulse) : (0.78 * pulse);
        vec3 mat_col = build_mat_color(mat_code);
        vec3 fill_c = is_invalid_build
            ? vec3(0.98, 0.22, 0.16)
            : (is_ghost_state
                ? vec3(1.00, 0.54, 0.12)
                : vec3(0.18, 0.90, 0.46));
        vec3 edge_c = is_invalid_build
            ? vec3(1.00, 0.58, 0.44)
            : (is_ghost_state
                ? vec3(1.00, 0.80, 0.36)
                : vec3(0.55, 1.00, 0.72));

        // 1) KÜRE (shape_id == 1) — birebir 6.25 cm mikro-voksel küplerden oluşur (pürüzsüz yok!)
        if (shape_id == 1u) {
            float r = he.x;
            float b_dot = dot(b_center, rd);
            vec3 closest = rd * max(b_dot, 0.0) - b_center;
            float d2 = dot(closest, closest);
            if (b_dot > 0.05 && d2 <= r * r) {
                float th = sqrt(max(r * r - d2, 0.0));
                float t_enter = max(b_dot - th - MICRO_VOX * 1.5, 0.05);
                float t_exit = b_dot + th + MICRO_VOX;
                float vs = MICRO_VOX;
                float step_t = vs * 0.42;
                bool hit = false;
                vec3 cell_id = vec3(0.0);
                float t = t_enter;
                for (int i = 0; i < 160; ++i) {
                    if (t > t_exit) break;
                    vec3 q = rd * t - b_center;
                    cell_id = floor(q / vs);
                    vec3 cell_c = (cell_id + 0.5) * vs;
                    if (length(cell_c) <= r) {
                        hit = true;
                        break;
                    }
                    t += step_t;
                }
                if (hit) {
                    vec3 cube_min = b_center + cell_id * vs;
                    vec3 cube_max = cube_min + vec3(vs);
                    vec3 srd = vec3(
                        abs(rd.x) < 1e-6 ? (rd.x >= 0.0 ? 1e-6 : -1e-6) : rd.x,
                        abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y,
                        abs(rd.z) < 1e-6 ? (rd.z >= 0.0 ? 1e-6 : -1e-6) : rd.z
                    );
                    vec3 c0 = cube_min / srd;
                    vec3 c1 = cube_max / srd;
                    vec3 clo = min(c0, c1);
                    float tc = max(max(clo.x, clo.y), max(clo.z, 0.05));
                    vec3 hit_pos = rd * tc;
                    vec3 hp = hit_pos - cube_min;
                    vec3 ff = clamp(hp / vs, 0.0, 1.0);
                    vec3 df = abs(ff - 0.5);
                    float edge;
                    vec3 nrm;
                    if (df.x >= df.y && df.x >= df.z) {
                        edge = min(min(ff.y, 1.0 - ff.y), min(ff.z, 1.0 - ff.z));
                        nrm = vec3(rd.x > 0.0 ? -1.0 : 1.0, 0.0, 0.0);
                    } else if (df.y >= df.z) {
                        edge = min(min(ff.x, 1.0 - ff.x), min(ff.z, 1.0 - ff.z));
                        nrm = vec3(0.0, rd.y > 0.0 ? -1.0 : 1.0, 0.0);
                    } else {
                        edge = min(min(ff.x, 1.0 - ff.x), min(ff.y, 1.0 - ff.y));
                        nrm = vec3(0.0, 0.0, rd.z > 0.0 ? -1.0 : 1.0);
                    }
                    float border = 1.0 - smoothstep(0.055, 0.14, edge);
                    float light = 0.72 + 0.28 * clamp(dot(nrm, normalize(vec3(0.35, 0.75, 0.55))), 0.0, 1.0);
                    vec3 col_s = mix(fill_c * light, edge_c, border * 0.78);
                    col_s = shade_buried(col_s, tc, scene_dist, t_anim);
                    float alpha_s = (0.36 + border * 0.34) * preview_vis * depth_vis(tc, scene_dist);
                    out_color = vec4(col_s, clamp(alpha_s, 0.0, 0.86));
                    return;
                }
                discard;
            }
            discard;
        }

        // 2) SİLİNDİR (shape_id == 4) — birebir 6.25 cm mikro-voksel küplerden oluşur (pürüzsüz yok!)
        if (shape_id == 4u) {
            float rx = max(he.x, 0.03125);
            float rz = max(he.z, 0.03125);
            vec3 ro = -b_center;
            vec2 o2 = vec2(ro.x / rx, ro.z / rz);
            vec2 d2 = vec2(rd.x / rx, rd.z / rz);
            float qa = dot(d2, d2);
            float qb = dot(o2, d2);
            float qc = dot(o2, o2) - 1.0;
            float t_cyl_lo = -1e9;
            float t_cyl_hi = 1e9;
            if (qa > 1e-8) {
                float disc = qb * qb - qa * qc;
                if (disc < 0.0) discard;
                float sq = sqrt(disc);
                t_cyl_lo = (-qb - sq) / qa;
                t_cyl_hi = (-qb + sq) / qa;
            } else if (qc > 0.0) {
                discard;
            }
            float srd_y = abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y;
            float ty0 = (b_center.y - he.y) / srd_y;
            float ty1 = (b_center.y + he.y) / srd_y;
            float t_enter = max(max(t_cyl_lo, min(ty0, ty1)) - MICRO_VOX * 1.5, 0.05);
            float t_exit = min(t_cyl_hi, max(ty0, ty1)) + MICRO_VOX;
            if (t_exit > t_enter) {
                float vs = MICRO_VOX;
                float step_t = vs * 0.42;
                bool hit = false;
                vec3 cell_id = vec3(0.0);
                float t = t_enter;
                for (int i = 0; i < 160; ++i) {
                    if (t > t_exit) break;
                    vec3 q = rd * t - b_center;
                    cell_id = floor(q / vs);
                    vec3 cc = (cell_id + 0.5) * vs;
                    float rn = (cc.x * cc.x) / (rx * rx) + (cc.z * cc.z) / (rz * rz);
                    if (abs(cc.y) <= he.y && rn <= 1.0) {
                        hit = true;
                        break;
                    }
                    t += step_t;
                }
                if (hit) {
                    vec3 cube_min = b_center + cell_id * vs;
                    vec3 cube_max = cube_min + vec3(vs);
                    vec3 srd = vec3(
                        abs(rd.x) < 1e-6 ? (rd.x >= 0.0 ? 1e-6 : -1e-6) : rd.x,
                        abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y,
                        abs(rd.z) < 1e-6 ? (rd.z >= 0.0 ? 1e-6 : -1e-6) : rd.z
                    );
                    vec3 c0 = cube_min / srd;
                    vec3 c1 = cube_max / srd;
                    vec3 clo = min(c0, c1);
                    float tc = max(max(clo.x, clo.y), max(clo.z, 0.05));
                    vec3 hit_pos = rd * tc;
                    vec3 hp = hit_pos - cube_min;
                    vec3 ff = clamp(hp / vs, 0.0, 1.0);
                    vec3 df = abs(ff - 0.5);
                    float edge;
                    vec3 nrm;
                    if (df.x >= df.y && df.x >= df.z) {
                        edge = min(min(ff.y, 1.0 - ff.y), min(ff.z, 1.0 - ff.z));
                        nrm = vec3(rd.x > 0.0 ? -1.0 : 1.0, 0.0, 0.0);
                    } else if (df.y >= df.z) {
                        edge = min(min(ff.x, 1.0 - ff.x), min(ff.z, 1.0 - ff.z));
                        nrm = vec3(0.0, rd.y > 0.0 ? -1.0 : 1.0, 0.0);
                    } else {
                        edge = min(min(ff.x, 1.0 - ff.x), min(ff.y, 1.0 - ff.y));
                        nrm = vec3(0.0, 0.0, rd.z > 0.0 ? -1.0 : 1.0);
                    }
                    vec3 pf = hit_pos - b_center;
                    bool on_rim = abs(abs(pf.y) - he.y) < MICRO_VOX * 1.1;
                    float border = 1.0 - smoothstep(0.055, 0.14, edge);
                    float light = 0.72 + 0.28 * clamp(dot(nrm, normalize(vec3(0.35, 0.75, 0.55))), 0.0, 1.0);
                    vec3 col_c = mix(fill_c * light, edge_c, max(border * 0.78, on_rim ? 0.55 : 0.0));
                    col_c = shade_buried(col_c, tc, scene_dist, t_anim);
                    float alpha_c = (0.34 + border * 0.32 + (on_rim ? 0.14 : 0.0)) * preview_vis * depth_vis(tc, scene_dist);
                    out_color = vec4(col_c, clamp(alpha_c, 0.0, 0.86));
                    return;
                }
                discard;
            }
            discard;
        }

        // 2b) BOŞ SİLİNDİR (shape_id == 5) — dış kabuk + 0.25m iç boşluk duvarı + parlayan üst/alt halkalar
        if (shape_id == 5u) {
            float rx = max(he.x, 0.03125);
            float rz = max(he.z, 0.03125);
            float irx = max(rx - 0.25, 0.0);
            float irz = max(rz - 0.25, 0.0);
            bool has_hole = (irx > 0.03125 && irz > 0.03125);
            vec3 ro = -b_center;
            vec2 o2 = vec2(ro.x / rx, ro.z / rz);
            vec2 d2 = vec2(rd.x / rx, rd.z / rz);
            float qa = dot(d2, d2);
            float qb = dot(o2, d2);
            float qc = dot(o2, o2) - 1.0;
            float t_cyl_lo = -1e9;
            float t_cyl_hi = 1e9;
            if (qa > 1e-8) {
                float disc = qb * qb - qa * qc;
                if (disc < 0.0) discard;
                float sq = sqrt(disc);
                t_cyl_lo = (-qb - sq) / qa;
                t_cyl_hi = (-qb + sq) / qa;
            } else if (qc > 0.0) {
                discard;
            }
            float srd_y = abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y;
            float ty0 = (b_center.y - he.y) / srd_y;
            float ty1 = (b_center.y + he.y) / srd_y;
            float ty_lo = min(ty0, ty1);
            float ty_hi = max(ty0, ty1);
            float t_enter = max(t_cyl_lo, ty_lo);
            float t_exit = min(t_cyl_hi, ty_hi);
            if (t_exit > max(t_enter, 0.05)) {
                float t_front = max(t_enter, 0.0);
                vec3 pf = rd * t_front - b_center;
                vec3 pb = rd * t_exit - b_center;
                float rim_w = clamp(min(he.y, min(rx, rz)) * 0.16, 0.035, 0.09);
                float rf_norm = length(vec2(pf.x / rx, pf.z / rz));
                float rb_norm = length(vec2(pb.x / rx, pb.z / rz));
                bool on_cap_f = abs(abs(pf.y) - he.y) < 0.015;
                float irf_norm = has_hole ? length(vec2(pf.x / irx, pf.z / irz)) : 2.0;

                float rim_front = on_cap_f
                    ? (1.0 - smoothstep(rim_w * 0.35, rim_w, max(0.0, 1.0 - rf_norm) * min(rx, rz)))
                    : (1.0 - smoothstep(rim_w * 0.35, rim_w, he.y - abs(pf.y)));
                float back_dy = he.y - abs(pb.y);
                float back_dr = max(0.0, 1.0 - rb_norm) * min(rx, rz);
                float rim_back = (1.0 - smoothstep(rim_w * 0.4, rim_w * 1.1, max(back_dy, back_dr))) * 0.36;

                // İç boşluk silindiri kesişimi (varsa)
                float inner_rim = 0.0;
                float inner_grid = 0.0;
                float inner_fresnel = 0.0;
                bool in_hole_cap = has_hole && on_cap_f && (irf_norm < 0.99);
                float t_depth = t_front;
                if (has_hole) {
                    vec2 io2 = vec2(ro.x / irx, ro.z / irz);
                    vec2 id2 = vec2(rd.x / irx, rd.z / irz);
                    float iqa = dot(id2, id2);
                    float iqb = dot(io2, id2);
                    float iqc = dot(io2, io2) - 1.0;
                    float ti_lo = -1e9;
                    float ti_hi = 1e9;
                    bool ihit = true;
                    if (iqa > 1e-8) {
                        float idisc = iqb * iqb - iqa * iqc;
                        if (idisc < 0.0) {
                            ihit = false;
                        } else {
                            float isq = sqrt(idisc);
                            ti_lo = (-iqb - isq) / iqa;
                            ti_hi = (-iqb + isq) / iqa;
                        }
                    } else if (iqc > 0.0) {
                        ihit = false;
                    }
                    if (ihit) {
                        float ti_enter = max(ti_lo, ty_lo);
                        float ti_exit = min(ti_hi, ty_hi);
                        if (ti_exit > max(ti_enter, 0.05)) {
                            vec3 ip_f = rd * max(ti_enter, 0.0) - b_center;
                            vec3 ip_b = rd * ti_exit - b_center;
                            float i_rad_edge = abs(1.0 - irf_norm) * min(irx, irz);
                            float cap_in_rim = on_cap_f ? (1.0 - smoothstep(rim_w * 0.30, rim_w * 0.85, i_rad_edge)) : 0.0;
                            float if_dy = he.y - abs(ip_f.y);
                            float ib_dy = he.y - abs(ip_b.y);
                            float i_rim_f = (abs(abs(ip_f.y) - he.y) >= 0.015) ? (1.0 - smoothstep(rim_w * 0.30, rim_w * 0.90, if_dy)) : 0.0;
                            float i_rim_b = (abs(abs(ip_b.y) - he.y) >= 0.015) ? (1.0 - smoothstep(rim_w * 0.35, rim_w * 1.00, ib_dy)) : 0.0;
                            inner_rim = max(cap_in_rim, max(i_rim_f * 0.85, i_rim_b * 0.65));

                            bool hit_in_wall_b = (abs(abs(ip_b.y) - he.y) >= 0.015);
                            if (in_hole_cap) {
                                if (hit_in_wall_b) {
                                    t_depth = ti_exit;
                                    float iang = atan(ip_b.z / irz, ip_b.x / irx);
                                    float icirc = 6.2831853 * 0.5 * (irx + irz);
                                    vec2 ig = abs(fract(vec2((iang / 6.2831853 + 0.5) * icirc / 0.25, (ip_b.y + he.y) / 0.25) - 0.5) - 0.5);
                                    inner_grid = 1.0 - smoothstep(0.035, 0.085, min(ig.x, ig.y));
                                    vec3 inc = normalize(vec3(ip_b.x / (irx * irx), 0.0, ip_b.z / (irz * irz)));
                                    inner_fresnel = pow(1.0 - clamp(abs(dot(inc, -rd)), 0.0, 1.0), 1.8) * 0.75;
                                } else {
                                    // Işın delikten düz geçti: yalnız üst/alt iç halkaları parlat.
                                    if (inner_rim < 0.03 && rim_back < 0.03) discard;
                                    t_depth = t_exit;
                                }
                            } else {
                                // Dış duvarın arkasından görünen iç boşluk duvarı
                                float ti_show = (abs(abs(ip_f.y) - he.y) >= 0.015) ? max(ti_enter, 0.0) : ti_exit;
                                vec3 ip_s = rd * ti_show - b_center;
                                float iang = atan(ip_s.z / irz, ip_s.x / irx);
                                float icirc = 6.2831853 * 0.5 * (irx + irz);
                                vec2 ig = abs(fract(vec2((iang / 6.2831853 + 0.5) * icirc / 0.25, (ip_s.y + he.y) / 0.25) - 0.5) - 0.5);
                                inner_grid = (1.0 - smoothstep(0.035, 0.085, min(ig.x, ig.y))) * 0.48;
                            }
                        }
                    }
                }

                float vox_grid = 0.0;
                float fresnel = inner_fresnel;
                if (!in_hole_cap) {
                    if (on_cap_f) {
                        vec2 g2 = abs(fract((pf.xz + vec2(rx, rz)) / 0.25 - 0.5) - 0.5);
                        vox_grid = 1.0 - smoothstep(0.035, 0.085, min(g2.x, g2.y));
                        fresnel = max(fresnel, 0.16);
                    } else {
                        float ang = atan(pf.z / rz, pf.x / rx);
                        float circum = 6.2831853 * 0.5 * (rx + rz);
                        float u_arc = (ang / 6.2831853 + 0.5) * circum / 0.25;
                        float v_y = (pf.y + he.y) / 0.25;
                        vec2 g2 = abs(fract(vec2(u_arc, v_y) - 0.5) - 0.5);
                        vox_grid = 1.0 - smoothstep(0.035, 0.085, min(g2.x, g2.y));
                        vec3 nc = normalize(vec3(pf.x / (rx * rx), 0.0, pf.z / (rz * rz)));
                        fresnel = max(fresnel, pow(1.0 - clamp(abs(dot(nc, -rd)), 0.0, 1.0), 1.8));
                    }
                }

                float scan = 0.88 + 0.12 * sin((pf.y + b_center.y + scene.cam_pos_time.y) * 14.0 - t_anim * 4.5);
                float wire = max(max(rim_front, rim_back), inner_rim);
                float grid = max(vox_grid, inner_grid);
                vec3 col_hc = mix(fill_c, edge_c, clamp(max(wire, max(grid * 0.74, fresnel * 0.65)), 0.0, 1.0));
                float base_fill = in_hole_cap ? 0.04 : 0.06;
                float alpha_hc = (base_fill + grid * 0.24 + wire * 0.68 + fresnel * 0.26) * preview_vis * scan * depth_vis(t_depth, scene_dist);
                out_color = vec4(col_hc, clamp(alpha_hc, 0.0, 0.86));
                return;
            }
            discard;
        }

        // 2c) KONİ (shape_id == 6) — tabandan (b_min.y) tepeye (b_max.y) daralan eliptik/dairesel koni + taban halkası & ızgara
        if (shape_id == 6u) {
            float rx = max(he.x, 0.03125);
            float rz = max(he.z, 0.03125);
            float h = max(2.0 * he.y, 0.0625);
            vec3 ro = -b_center;
            // Normalize uzay: tepe (0, 0, 0), taban y = -1 ve x^2 + z^2 <= 1.
            vec3 o = vec3(ro.x / rx, (ro.y - he.y) / h, ro.z / rz);
            vec3 d = vec3(rd.x / rx, rd.y / h, rd.z / rz);
            float qa = d.x * d.x + d.z * d.z - d.y * d.y;
            float qb = o.x * d.x + o.z * d.z - o.y * d.y;
            float qc = o.x * o.x + o.z * o.z - o.y * o.y;

            float t_min = 1e9;
            float t_max = -1e9;
            bool on_base_min = false;
            int hits = 0;

            if (abs(qa) > 1e-8) {
                float disc = qb * qb - qa * qc;
                if (disc >= 0.0) {
                    float sq = sqrt(disc);
                    float r0 = (-qb - sq) / qa;
                    float r1 = (-qb + sq) / qa;
                    float y0 = o.y + d.y * r0;
                    if (r0 > 0.05 && y0 >= -1.0005 && y0 <= 0.0005) {
                        t_min = min(t_min, r0);
                        t_max = max(t_max, r0);
                        hits++;
                    }
                    float y1 = o.y + d.y * r1;
                    if (r1 > 0.05 && y1 >= -1.0005 && y1 <= 0.0005) {
                        t_min = min(t_min, r1);
                        t_max = max(t_max, r1);
                        hits++;
                    }
                }
            } else if (abs(qb) > 1e-8) {
                float r0 = -qc / (2.0 * qb);
                float y0 = o.y + d.y * r0;
                if (r0 > 0.05 && y0 >= -1.0005 && y0 <= 0.0005) {
                    t_min = min(t_min, r0);
                    t_max = max(t_max, r0);
                    hits++;
                }
            }

            if (abs(d.y) > 1e-6) {
                float tb = (-1.0 - o.y) / d.y;
                if (tb > 0.05) {
                    float bx = o.x + d.x * tb;
                    float bz = o.z + d.z * tb;
                    if (bx * bx + bz * bz <= 1.001) {
                        if (tb < t_min) {
                            t_min = tb;
                            on_base_min = true;
                        }
                        t_max = max(t_max, tb);
                        hits++;
                    }
                }
            }

            if (hits > 0 && t_min < 1e8) {
                float t_front = max(t_min, 0.0);
                vec3 pf = rd * t_front - b_center;
                vec3 pb = rd * t_max - b_center;
                float rim_w = clamp(min(he.y, min(rx, rz)) * 0.16, 0.035, 0.09);
                float rf_norm = length(vec2(pf.x / rx, pf.z / rz));
                float rb_norm = length(vec2(pb.x / rx, pb.z / rz));

                float rim_front = on_base_min
                    ? (1.0 - smoothstep(rim_w * 0.35, rim_w, max(0.0, 1.0 - rf_norm) * min(rx, rz)))
                    : (1.0 - smoothstep(rim_w * 0.35, rim_w, pf.y + he.y));
                float apex_glow = on_base_min ? 0.0 : (1.0 - smoothstep(0.0, rim_w * 1.4, he.y - pf.y)) * 0.72;
                float back_dy = pb.y + he.y;
                float back_dr = max(0.0, 1.0 - rb_norm) * min(rx, rz);
                float rim_back = (hits > 1)
                    ? (1.0 - smoothstep(rim_w * 0.4, rim_w * 1.1, max(back_dy, back_dr))) * 0.36
                    : 0.0;

                float cone_grid = 0.0;
                float fresnel = 0.0;
                if (on_base_min) {
                    vec2 g2 = abs(fract((pf.xz + vec2(rx, rz)) / 0.25 - 0.5) - 0.5);
                    cone_grid = 1.0 - smoothstep(0.035, 0.085, min(g2.x, g2.y));
                    fresnel = 0.15;
                } else {
                    float ang = atan(pf.z / rz, pf.x / rx);
                    float n_seg = clamp(round(6.2831853 * 0.5 * (rx + rz) / 0.25), 8.0, 32.0);
                    float u_meridian = (ang / 6.2831853 + 0.5) * n_seg;
                    float v_y = (pf.y + he.y) / 0.25;
                    vec2 g2 = abs(fract(vec2(u_meridian, v_y) - 0.5) - 0.5);
                    float g_h = 1.0 - smoothstep(0.035, 0.085, g2.y);
                    // Tepeye yaklaşırken meridyen çizgilerini yumuşat ki merkezde gürültülü yoğunlaşma olmasın.
                    float h_frac = clamp((he.y - pf.y) / h, 0.0, 1.0);
                    float g_v = (1.0 - smoothstep(0.035, 0.085, g2.x)) * smoothstep(0.06, 0.24, h_frac);
                    cone_grid = max(g_h, g_v * 0.85);
                    vec3 raw_nc = vec3(pf.x / (rx * rx), (he.y - pf.y) / (h * h), pf.z / (rz * rz));
                    vec3 nc = (length(raw_nc) > 1e-5) ? normalize(raw_nc) : vec3(0.0, 1.0, 0.0);
                    fresnel = pow(1.0 - clamp(abs(dot(nc, -rd)), 0.0, 1.0), 1.8);
                }

                float scan = 0.88 + 0.12 * sin((pf.y + b_center.y + scene.cam_pos_time.y) * 14.0 - t_anim * 4.5);
                float wire = max(max(rim_front, rim_back), apex_glow);
                vec3 col_co = mix(fill_c, edge_c, clamp(max(wire, max(cone_grid * 0.74, fresnel * 0.65)), 0.0, 1.0));
                float alpha_co = (0.06 + cone_grid * 0.24 + wire * 0.68 + fresnel * 0.26) * preview_vis * scan * depth_vis(t_front, scene_dist);
                out_color = vec4(col_co, clamp(alpha_co, 0.0, 0.86));
                return;
            }
            discard;
        }

        vec3 b_min = b_center - he;
        vec3 b_max = b_center + he;

        vec3 safe_rd = vec3(
            abs(rd.x) < 1e-6 ? (rd.x >= 0.0 ? 1e-6 : -1e-6) : rd.x,
            abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y,
            abs(rd.z) < 1e-6 ? (rd.z >= 0.0 ? 1e-6 : -1e-6) : rd.z
        );
        vec3 inv_rd = 1.0 / safe_rd;
        vec3 t0 = b_min * inv_rd;
        vec3 t1 = b_max * inv_rd;
        vec3 t_lo = min(t0, t1);
        vec3 t_hi = max(t0, t1);
        float t_enter = max(max(t_lo.x, t_lo.y), t_lo.z);
        float t_exit = min(min(t_hi.x, t_hi.y), t_hi.z);

        // 3) RAMPA (shape_id == 3) — AABB'yi eğimli düzlemle analitik olarak kes
        if (shape_id == 3u && t_exit > max(t_enter, 0.05)) {
            vec3 sz = max(b_max - b_min, vec3(0.0625));
            // Normalleştirilmiş u=(p-b_min)/sz için:
            // !ramp_inv: u.y - u_dir <= 0;  ramp_inv: (1 - u_dir) - u.y <= 0
            // Yani düzlem: dot(np, p - b_min) + dp <= 0
            vec3 np = vec3(0.0);
            float dp = 0.0;
            if (!ramp_inv) {
                np.y = 1.0 / sz.y;
                if (ramp_yaw == 0u) { np.x = -1.0 / sz.x; dp = 0.0; }
                else if (ramp_yaw == 1u) { np.x = 1.0 / sz.x; dp = -1.0; }
                else if (ramp_yaw == 2u) { np.z = -1.0 / sz.z; dp = 0.0; }
                else { np.z = 1.0 / sz.z; dp = -1.0; }
            } else {
                np.y = -1.0 / sz.y;
                if (ramp_yaw == 0u) { np.x = -1.0 / sz.x; dp = 1.0; }
                else if (ramp_yaw == 1u) { np.x = 1.0 / sz.x; dp = 0.0; }
                else if (ramp_yaw == 2u) { np.z = -1.0 / sz.z; dp = 1.0; }
                else { np.z = 1.0 / sz.z; dp = 0.0; }
            }
            float f0 = dot(np, -b_min) + dp;
            float fd = dot(np, rd);
            bool hit_slope_front = false;
            if (abs(fd) < 1e-7) {
                if (f0 > 0.0) discard;
            } else {
                float t_plane = -f0 / fd;
                if (fd > 0.0) {
                    t_exit = min(t_exit, t_plane);
                } else {
                    if (t_plane > t_enter) {
                        t_enter = t_plane;
                        hit_slope_front = true;
                    }
                }
            }
            if (t_exit > max(t_enter, 0.05)) {
                float t_front = max(t_enter, 0.0);
                vec3 pf = rd * t_front;
                vec3 lp = pf - b_min;
                vec3 d_box = min(lp, max(b_max - pf, vec3(0.0)));
                float d_slope = abs(dot(np, lp) + dp) / max(length(np), 1e-5);
                float edge_w = is_highlight_state ? 0.052 : 0.042;
                float e_box = min(max(d_box.x, d_box.y), min(max(d_box.y, d_box.z), max(d_box.x, d_box.z)));
                float e_slp = max(d_slope, min(d_box.x, min(d_box.y, d_box.z)));
                float wire_r = 1.0 - smoothstep(edge_w * 0.4, edge_w, min(e_box, e_slp));
                // Rampa eğiminde 0.25m basamaklı ızgara
                vec2 uv_r = hit_slope_front
                    ? ((ramp_yaw < 2u) ? vec2(lp.x, lp.z) : vec2(lp.z, lp.x)) / 0.25
                    : ((d_box.x <= d_box.y && d_box.x <= d_box.z) ? vec2(lp.y, lp.z)
                        : ((d_box.y <= d_box.z) ? vec2(lp.x, lp.z) : vec2(lp.x, lp.y))) / 0.25;
                vec2 fr = abs(fract(uv_r - 0.5) - 0.5);
                float grid_r = 1.0 - smoothstep(0.035, 0.085, min(fr.x, fr.y));
                float slope_boost = hit_slope_front ? 0.14 : 0.0;
                float scan = 0.88 + 0.12 * sin((pf.y + scene.cam_pos_time.y) * 14.0 - t_anim * 4.5);
                vec3 col_r = mix(fill_c, edge_c, clamp(max(wire_r, grid_r * 0.82 + slope_boost), 0.0, 1.0));
                float alpha_r = (0.07 + slope_boost * 0.45 + grid_r * 0.28 + wire_r * 0.62) * preview_vis * scan * depth_vis(t_front, scene_dist);
                out_color = vec4(col_r, clamp(alpha_r, 0.0, 0.85));
                return;
            }
            discard;
        }

        // 4) KUTU (shape_id == 0) ve BOŞ KUTU (shape_id == 2) + MC outline fallback
        if (t_exit > max(t_enter, 0.05)) {
            float min_he = min(he.x, min(he.y, he.z));
            float edge_w = is_mc_outline
                ? clamp(min_he * 0.07, 0.008, 0.018)
                : (is_highlight_state ? 0.050 : 0.040);
            vec3 p_front = abs(rd * max(t_enter, 0.0) - b_center);
            vec3 d_front = max(he - p_front, vec3(0.0));
            float f_e1 = min(max(d_front.x, d_front.y), min(max(d_front.y, d_front.z), max(d_front.x, d_front.z)));
            float wire_front = 1.0 - smoothstep(edge_w * 0.45, edge_w, f_e1);

            vec3 p_back = abs(rd * t_exit - b_center);
            vec3 d_back = max(he - p_back, vec3(0.0));
            float b_e1 = min(max(d_back.x, d_back.y), min(max(d_back.y, d_back.z), max(d_back.x, d_back.z)));
            float wire_back = (1.0 - smoothstep(edge_w * 0.45, edge_w, b_e1)) * (is_mc_outline ? 0.30 : 0.14);

            if (is_mc_outline) {
                float wire = max(wire_front, wire_back);
                if (wire > 0.04) {
                    out_color = vec4(vec3(0.96, 0.96, 0.98), clamp(wire * 0.88, 0.0, 0.88));
                    return;
                }
                discard;
            }

            // Boş Kutu (shape_id == 2): 0.25m duvar kalınlığındaki iç boşluk tel çerçevesi
            float inner_wire = 0.0;
            if (shape_id == 2u && min_he > 0.26) {
                vec3 i_he = max(he - vec3(0.25), vec3(0.03125));
                vec3 ib_min = b_center - i_he;
                vec3 ib_max = b_center + i_he;
                vec3 it0 = ib_min * inv_rd;
                vec3 it1 = ib_max * inv_rd;
                float it_enter = max(max(min(it0.x, it1.x), min(it0.y, it1.y)), min(it0.z, it1.z));
                float it_exit = min(min(max(it0.x, it1.x), max(it0.y, it1.y)), max(it0.z, it1.z));
                if (it_exit > max(it_enter, 0.05)) {
                    vec3 ip_f = abs(rd * max(it_enter, 0.0) - b_center);
                    vec3 id_f = max(i_he - ip_f, vec3(0.0));
                    float ie_f = min(max(id_f.x, id_f.y), min(max(id_f.y, id_f.z), max(id_f.x, id_f.z)));
                    vec3 ip_b = abs(rd * it_exit - b_center);
                    vec3 id_b = max(i_he - ip_b, vec3(0.0));
                    float ie_b = min(max(id_b.x, id_b.y), min(max(id_b.y, id_b.z), max(id_b.x, id_b.z)));
                    float iw_f = 1.0 - smoothstep(edge_w * 0.35, edge_w * 0.85, ie_f);
                    float iw_b = (1.0 - smoothstep(edge_w * 0.35, edge_w * 0.85, ie_b)) * 0.45;
                    inner_wire = max(iw_f, iw_b);
                }
            }

            // Yalnız dış kabuk: birebir 6.25 cm mikro-voksel ızgarası + malzeme rengi + gömülü kırmızı uyarı.
            float t_front = max(t_enter, 0.0);
            vec3 hit_front = rd * t_front;
            vec3 lp = hit_front - b_min;
            float vs = MICRO_VOX;
            float edge_px;
            float tan_a;
            float tan_b;
            if (d_front.x <= d_front.y && d_front.x <= d_front.z) {
                tan_a = d_front.y;
                tan_b = d_front.z;
                vec2 uv2 = vec2(lp.y, lp.z) / vs;
                vec2 f2 = abs(fract(uv2 - 0.5) - 0.5);
                edge_px = min(f2.x, f2.y);
            } else if (d_front.y <= d_front.z) {
                tan_a = d_front.x;
                tan_b = d_front.z;
                vec2 uv2 = vec2(lp.x, lp.z) / vs;
                vec2 f2 = abs(fract(uv2 - 0.5) - 0.5);
                edge_px = min(f2.x, f2.y);
            } else {
                tan_a = d_front.x;
                tan_b = d_front.y;
                vec2 uv2 = vec2(lp.x, lp.y) / vs;
                vec2 f2 = abs(fract(uv2 - 0.5) - 0.5);
                edge_px = min(f2.x, f2.y);
            }
            float vox_border = 1.0 - smoothstep(0.045, 0.12, edge_px);
            float corner_len = clamp(min_he * 0.30, 0.10, 0.34);
            float corner_mask = 1.0 - smoothstep(corner_len * 0.35, corner_len, max(tan_a, tan_b));
            float shell_fill = is_highlight_state ? 0.34 : 0.28;
            float grid_a = is_highlight_state ? 0.26 : 0.22;
            float wire_a = is_highlight_state ? 0.58 : 0.48;
            float edge_mix = max(max(vox_border * 0.55, wire_front * 0.85), max(corner_mask * 0.70, inner_wire * 0.85));
            vec3 col_b = mix(fill_c, edge_c, edge_mix);
            col_b = shade_buried(col_b, t_front, scene_dist, t_anim);
            float alpha = (shell_fill
                + vox_border * grid_a
                + max(wire_front * wire_a, max(wire_back, inner_wire * 0.45))
                + corner_mask * 0.18) * preview_vis * depth_vis(t_front, scene_dist);
            out_color = vec4(col_b, clamp(alpha, 0.0, 0.86));
            return;
        }
    }

    // 6. Düşük Can / Açlık / Susuzluk / Darbe Kırmızı Kenar Vinyeti (511, 951)
    //    ve Yönlü Hasar Kaynağı Kenar Yayı (496 = açı [-PI..PI], 497 = şiddet)
    {
        uint vbyte = read_hud_byte(511, 951);
        uint h_ang_byte = read_hud_byte(496, 951);
        uint h_str_byte = read_hud_byte(497, 951);
        if (vbyte > 0u || h_str_byte > 0u) {
            vec2 edge_d = (v_uv - vec2(0.5)) * 2.0;
            float radial = length(edge_d * vec2(1.0, 1.05));
            float low_alpha = 0.0;
            if (vbyte > 0u) {
                float vig_str = float(vbyte) / 255.0;
                float border = smoothstep(0.68, 1.38, radial);
                low_alpha = clamp(border * vig_str * 0.58, 0.0, 0.62);
            }
            float dir_alpha = 0.0;
            if (h_str_byte > 0u) {
                float h_str = float(h_str_byte) / 255.0;
                float h_ang = ((float(h_ang_byte) / 255.0) - 0.5) * 6.2831853;
                // Saat yönünde üstten (0, -1): 0=üst, +PI/2=sağ, -PI/2=sol, ±PI=alt
                vec2 hurt_dir = vec2(sin(h_ang), -cos(h_ang));
                float uv_len = length(edge_d);
                vec2 uv_dir = (uv_len > 1e-4) ? (edge_d / uv_len) : vec2(0.0, -1.0);
                float facing = clamp(dot(uv_dir, hurt_dir), 0.0, 1.0);
                float arc = pow(facing, 2.4);
                float dir_edge = smoothstep(0.56, 1.18, radial);
                dir_alpha = clamp(dir_edge * arc * h_str * 0.72, 0.0, 0.72);
            }
            float alpha = clamp(low_alpha + dir_alpha * (1.0 - low_alpha), 0.0, 0.80);
            if (alpha > 0.005) {
                vec3 low_col = vec3(0.82, 0.06, 0.04);
                vec3 dir_col = vec3(0.96, 0.10, 0.07);
                float dir_w = (dir_alpha * (1.0 - low_alpha * 0.5)) / max(alpha, 1e-4);
                vec3 vig_col = mix(low_col, dir_col, clamp(dir_w, 0.0, 1.0));
                out_color = vec4(vig_col, alpha);
                return;
            }
        }
    }

    // 3D şeffaf hayalet plan kutuları (yüzey dolgusu + keskin yeşilimsi wireframe kenarlar)
    if (scene.ghost_box_meta.x > 0.5) {
        vec2 ndc = v_uv * 2.0 - 1.0;
        vec4 p_far = scene.inv_view_proj * vec4(ndc, 0.5, 1.0);
        vec3 rd = normalize(p_far.xyz / p_far.w);
        vec3 inv_rd = 1.0 / vec3(
            abs(rd.x) < 1e-6 ? (rd.x >= 0.0 ? 1e-6 : -1e-6) : rd.x,
            abs(rd.y) < 1e-6 ? (rd.y >= 0.0 ? 1e-6 : -1e-6) : rd.y,
            abs(rd.z) < 1e-6 ? (rd.z >= 0.0 ? 1e-6 : -1e-6) : rd.z
        );
        float raw_depth = texture(depth_tex, v_uv).r;
        float scene_dist = 1e6;
        if (raw_depth < 0.9999995) {
            vec4 scene_p = scene.inv_view_proj * vec4(ndc, raw_depth, 1.0);
            scene_dist = length(scene_p.xyz / scene_p.w);
        }
        int g_count = min(int(scene.ghost_box_meta.x + 0.5), 32);
        float best_t = 1e9;
        int best_i = -1;
        float best_exit = 0.0;
        for (int gi = 0; gi < g_count; ++gi) {
            vec3 bc = scene.ghost_box_centers[gi].xyz;
            vec3 he = max(scene.ghost_box_halfs[gi].xyz, vec3(0.03125));
            vec3 t0 = (bc - he) * inv_rd;
            vec3 t1 = (bc + he) * inv_rd;
            float te = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
            float tx = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
            float tf = max(te, 0.0);
            if (tx > max(te, 0.05) && tf < scene_dist + 0.03 && tf < best_t) {
                best_t = tf;
                best_exit = tx;
                best_i = gi;
            }
        }
        if (best_i >= 0) {
            vec3 bc = scene.ghost_box_centers[best_i].xyz;
            vec3 he = max(scene.ghost_box_halfs[best_i].xyz, vec3(0.03125));
            float edge_w = 0.036;
            vec3 pf = abs(rd * best_t - bc);
            vec3 df = max(he - pf, vec3(0.0));
            float f_e1 = min(max(df.x, df.y), min(max(df.y, df.z), max(df.x, df.z)));
            float wf = 1.0 - smoothstep(edge_w * 0.4, edge_w, f_e1);
            vec3 pb = abs(rd * best_exit - bc);
            vec3 db = max(he - pb, vec3(0.0));
            float b_e1 = min(max(db.x, db.y), min(max(db.y, db.z), max(db.x, db.z)));
            float wb = (1.0 - smoothstep(edge_w * 0.4, edge_w, b_e1)) * 0.35;
            float wire = max(wf, wb);
            float pulse = 0.65 + 0.35 * sin(scene.cam_pos_time.w * 3.2);
            float err_t = scene.ghost_box_centers[best_i].w;
            float err = clamp(sin(clamp(err_t / 0.55, 0.0, 1.0) * 3.14159265), 0.0, 1.0);
            vec3 fill_c = mix(vec3(1.00, 0.54, 0.12), vec3(0.98, 0.16, 0.12), err);
            vec3 edge_c = mix(vec3(1.00, 0.80, 0.36), vec3(1.00, 0.36, 0.30), err);
            vec3 col = mix(fill_c, edge_c, wire);
            float alpha = clamp(mix(0.20 * pulse, 0.88 * pulse, wire) + err * 0.25, 0.0, 0.95);
            out_color = vec4(col, alpha);
            return;
        }
    }

    discard;
}
