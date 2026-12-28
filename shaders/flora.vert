#version 460

// Per-vertex (binding = 0)
layout(location = 0) in vec4 in_pos_wind;   // xyz: yerel konum, w: rüzgar katsayısı (0..1)
layout(location = 1) in vec4 in_norm_ao;    // xyz: normal, w: AO
layout(location = 2) in vec4 in_color_tint; // rgb: taban renk, a: tint maskesi (0=gövde, 1=yaprak/çiçek)

// Per-instance (binding = 1)
layout(location = 3) in vec4 inst_pos_scale; // xyz: anchor'a göre konum (m), w: ölçek
layout(location = 4) in vec4 inst_rot_color; // x: yaw (rad), yzw: renk tonu çarpanı

layout(std140, set = 0, binding = 0) uniform SceneUBO {
    mat4 view_proj;
    mat4 inv_view_proj;
    mat4 light_vp[2];
    vec4 cam_pos_time;      // xyz: cam_pos, w: time
    vec4 sun_dir_intensity; // xyz: sun_dir, w: intensity
    vec4 fog_color_density; // xyz: horizon fog rgb, w: fog density
    vec4 screen_hud_params; // x: w, y: h, z: hud, w: wireframe
    vec4 shadow_params;     // x: c0_dist, y: c1_dist, z: shadow_on, w: 1/res
    vec4 planet_seed_params;
    vec4 brush_sphere;
    vec4 weather_params;    // x: rain, y: snow, z: wetness, w: snow_cover
    vec4 wind_params;       // x: wind_x, y: wind_z, z: precip_time, w: lightning_flash
    vec4 point_light_meta;
    vec4 point_lights_pos_rad[32];
    vec4 point_lights_col_int[32];
    vec4 point_lights_occ_a[32];
    vec4 point_lights_occ_b[32];
    vec4 cloud_params;
    vec4 gi_origin_cell;
    vec4 mirror_plane;
    vec4 rt_origin_cell;
    vec4 foliage_params;
    vec4 chop_params;       // xyz: kesilen agacin kok dunya konumu, w: kesim ilerlemesi 0..1
    vec4 chop_hit;          // xyz: son vurus dunya konumu, w: son vurustan gecen sure (sn)
    vec4 tree_zoom_flash;   // x: tree_zoom_scale, y: tree_zoom_flash, z: flora_stream_flash, w: reserved
    vec4 swe_debug_origin_size;
    vec4 ghost_box_meta;    // x: ghost box count, y: visual_style (0=DOGAL, 1=MASALSI), zw: reserved
} scene;

layout(push_constant) uniform FloraPush {
    vec4 anchor_fade; // xyz: (flora_anchor - cam_pos), w: max_fade_dist (m)
    uvec4 cascade_pad;
} pc;

layout(location = 0) out vec3 v_rel_pos;
layout(location = 1) out vec3 v_world_pos;
layout(location = 2) out vec3 v_normal;
layout(location = 3) out vec3 v_color;
layout(location = 4) out float v_ao;
layout(location = 5) out float v_translucency;
layout(location = 6) out vec3 v_uv_kind;
layout(location = 7) out vec4 v_local_vox;
layout(location = 8) out vec3 v_local_norm;
layout(location = 9) flat out vec3 v_local_axis_x;
layout(location = 10) flat out vec3 v_local_axis_z;
layout(location = 11) out float v_tree_flash;

float hash_inst(uint id) {
    uint h = id * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return float(h & 0xFFFFFFu) / 16777216.0;
}

vec3 rotate_vm_euler(vec3 v, float pitch, float yaw, float roll) {
    float cr = cos(roll);
    float sr = sin(roll);
    vec3 r = vec3(v.x * cr - v.y * sr, v.x * sr + v.y * cr, v.z);
    float cp = cos(pitch);
    float sp = sin(pitch);
    vec3 p = vec3(r.x, r.y * cp - r.z * sp, r.y * sp + r.z * cp);
    float cy = cos(yaw);
    float sy = sin(yaw);
    return vec3(p.x * cy - p.z * sy, p.y, p.x * sy + p.z * cy);
}

void main() {
    // 1. Şahıs Viewmodel (el + tutulan araç/blok): inst_pos_scale.w < -10.0 -> mesafe/seyreltme yok, duvarlara girmez!
    if (inst_pos_scale.w < -10.0) {
        float eff_scale = (-inst_pos_scale.w) - 10.0;
        vec3 local = in_pos_wind.xyz * eff_scale;
        vec3 n_loc = in_norm_ao.xyz;

        // 3 eksenli kamera-uzayı Euler dönüşü: `0x20000000 | p(10b) | y(10b) | r(8b)` veya düz pitch
        uint packed = floatBitsToUint(inst_rot_color.x);
        float pitch;
        float yaw = 0.0;
        float roll = 0.0;
        if ((packed & 0xF0000000u) == 0x20000000u) {
            const float PI_VAL = 3.14159265;
            pitch = (float(packed & 1023u) / 1023.0 * 2.0 - 1.0) * PI_VAL;
            yaw   = (float((packed >> 10u) & 1023u) / 1023.0 * 2.0 - 1.0) * PI_VAL;
            roll  = (float((packed >> 20u) & 255u) / 255.0 * 2.0 - 1.0) * PI_VAL;
        } else {
            pitch = inst_rot_color.x;
        }
        vec3 swung = rotate_vm_euler(local, pitch, -yaw, -roll);
        vec3 swung_n = normalize(rotate_vm_euler(n_loc, pitch, -yaw, -roll));

        vec4 p_c = scene.inv_view_proj * vec4(0.0, 0.0, 0.5, 1.0);
        vec3 cam_fwd = normalize(p_c.xyz / p_c.w);
        vec3 up_ref = (abs(cam_fwd.y) < 0.985) ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
        vec3 cam_right = normalize(cross(cam_fwd, up_ref));
        vec3 cam_up = normalize(cross(cam_right, cam_fwd));

        // Sağ-elli ortonormal baz: [-cam_right, +cam_up, +cam_fwd] (det = +1 -> üçgen sarımı ve ön yüzler korunur!)
        vec3 rel_pos = cam_right * (inst_pos_scale.x - swung.x)
                     + cam_up    * (inst_pos_scale.y + swung.y)
                     + cam_fwd   * (inst_pos_scale.z + swung.z);
        vec3 world_pos = scene.cam_pos_time.xyz + rel_pos;
        vec3 rot_n = normalize(-cam_right * swung_n.x + cam_up * swung_n.y + cam_fwd * swung_n.z);

        v_rel_pos = rel_pos;
        v_world_pos = world_pos;
        v_normal = rot_n;
        v_color = in_color_tint.rgb * mix(vec3(1.0), inst_rot_color.yzw, clamp(in_color_tint.a, 0.0, 1.0));
        v_ao = clamp(in_norm_ao.w, 0.55, 1.0);
        v_translucency = 0.0;
        bool is_emissive_vm = (in_color_tint.a > 2.5);
        v_uv_kind = vec3(0.5, 1.0, is_emissive_vm ? 5.0 : -6.0);
        v_local_vox = vec4(0.0);
        v_local_norm = vec3(0.0, 1.0, 0.0);
        v_local_axis_x = vec3(1.0, 0.0, 0.0);
        v_local_axis_z = vec3(0.0, 0.0, 1.0);
        v_tree_flash = 0.0;

        gl_Position = scene.view_proj * vec4(rel_pos, 1.0);
        gl_Position.z *= 0.12;
        return;
    }

    // 0-50m tam yoğunluk, 50-160m instance_id tabanlı deterministik seyreltme, 160m+ arazi shader'ına devir
    // Kuşlar (tag -2.0) için 280m'ye kadar uzatılmış görünürlük!
    float tag = in_norm_ao.w;
    bool is_billboard = (tag >= 9.5);
    bool is_creature = (!is_billboard && tag < 0.0);
    bool is_bird = (tag < -1.5 && tag >= -2.5);
    bool is_fish = (tag < -2.5 && tag >= -3.5);
    bool is_firefly = (tag < -3.5 && tag >= -4.5);
    bool is_hopper = (tag < -4.5 && tag >= -5.5);
    bool is_quadruped = (tag < -5.5 && tag >= -6.5);
    bool is_swimmer = (!is_billboard && tag < -6.5);
    bool is_butterfly = (tag < -0.5 && tag >= -1.5);

    v_tree_flash = 0.0;
    bool is_atomic_tree = (pc.cascade_pad.y == 1u);
    bool is_placed_obj = (pc.cascade_pad.y == 2u);
    bool is_solid_prop = (pc.cascade_pad.y == 3u);
    vec3 base_rel = pc.anchor_fade.xyz + inst_pos_scale.xyz;
    float dist = length(base_rel);
    float max_d = (pc.anchor_fade.w > 1.0) ? pc.anchor_fade.w : (is_bird ? 280.0 : 160.0);
    if (dist >= max_d) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    if (is_placed_obj) {
        // Oyuncunun yerleştirdiği atomik nesneler asla seyreltilmez
    } else if (is_atomic_tree || is_billboard) {
        // 3-kademeli GPU ağaç LOD seçimi + zoom-uyumlu 105 m billboard geçişi (harita modunda tüm ağaçlar BB)
        vec4 p_zc = scene.inv_view_proj * vec4(0.0, 0.0, 0.5, 1.0);
        vec3 z_cam_fwd = normalize(p_zc.xyz / p_zc.w);
        bool map_bb_only = (scene.tree_zoom_flash.x < 0.0);
        float z_scale_l1 = max(scene.tree_zoom_flash.x, 1.0);
        float z_scale_l0 = max(scene.tree_zoom_flash.w, 1.0);
        float view_dot = (dist > 0.001) ? dot(base_rel / dist, z_cam_fwd) : 1.0;
        // Apply zoom LOD boost only inside the forward view cone so off-screen trees don't waste vertices
        float cone_t = smoothstep(0.76, 0.88, view_dot);
        float eff_zoom_l0 = mix(1.0, z_scale_l0, cone_t);
        float eff_zoom_l1 = mix(1.0, z_scale_l1, cone_t);
        float l0_lim = min(16.0 * eff_zoom_l0, 96.0);
        float l1_lim = min(48.0 * eff_zoom_l1, 180.0);
        float bb_lim = map_bb_only ? 0.0 : min(105.0 * eff_zoom_l1, 280.0);
        if (is_atomic_tree) {
            uint t_lod = pc.cascade_pad.z;
            if (dist >= bb_lim) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
            if (t_lod == 1u && dist >= l0_lim) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
            if (t_lod == 2u && (dist < l0_lim || dist >= l1_lim)) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
            if (t_lod == 3u && dist < l1_lim) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
        } else {
            if (dist < bb_lim) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
            float far_fade = 1.0 - smoothstep(max_d * 0.85, max_d, dist);
            if (hash_inst(uint(gl_InstanceIndex)) > far_fade) {
                gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
                return;
            }
        }
    } else {
        float fade_start = is_solid_prop ? (max_d * 0.72) : (is_bird ? 160.0 : max_d * 0.58);
        float density_falloff = 1.0 - smoothstep(fade_start, max_d, dist);
        if (dist > fade_start && hash_inst(uint(gl_InstanceIndex)) > density_falloff) {
            gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
            return;
        }
    }

    float inst_rnd = hash_inst(uint(gl_InstanceIndex) ^ 0x9E37u);
    float eff_scale = abs(inst_pos_scale.w);
    // Smooth scale-down over the last 12m before ground-cover cutoff so shorter draw distances have zero pop-in.
    if (!is_placed_obj && !is_atomic_tree && !is_billboard && !is_solid_prop && !is_creature) {
        float scale_fade_start = max(0.0, max_d - 12.0);
        eff_scale *= (1.0 - smoothstep(scale_fade_start, max_d, dist));
    }
    float is_moving = (inst_pos_scale.w >= 0.0) ? 1.0 : 0.0;
    vec3 local = in_pos_wind.xyz * eff_scale;

    vec3 world_base = scene.cam_pos_time.xyz + base_rel;
    float time = scene.cam_pos_time.w;

    float glide_ang = time * (0.32 + 0.16 * inst_rnd) + inst_rnd * 6.28318;
    float swim_ang = time * (0.65 + 0.35 * inst_rnd) + inst_rnd * 6.28318;
    float bb_var = 0.0;
    float bb_pitch_f = 0.0;
    float bb_yaw_sec = 0.0;
    float bb_tcy = 1.0;
    float bb_tsy = 0.0;
    float raw_yaw = inst_rot_color.x;
    if (is_billboard) {
        bb_var = floor(raw_yaw / 100.0 + 0.001);
        float tree_yaw = raw_yaw - bb_var * 100.0;
        bb_tcy = cos(tree_yaw);
        bb_tsy = sin(tree_yaw);
        vec2 to_cam = -base_rel.xz;
        float tc_len = length(to_cam);
        float loc_cx = to_cam.x * bb_tcy + to_cam.y * bb_tsy;
        float loc_cz = -to_cam.x * bb_tsy + to_cam.y * bb_tcy;
        float cam_az = atan(loc_cx, loc_cz);
        bb_yaw_sec = mod(floor(cam_az / 1.04719755 + 0.5), 6.0);
        raw_yaw = (tc_len > 0.001) ? atan(-to_cam.x, to_cam.y) : 0.0;
        float bb_elev_ang = atan(-base_rel.y, max(tc_len, 1.0));
        bb_pitch_f = clamp(bb_elev_ang / 0.6108652, 0.0, 2.0);
        float tilt_a = clamp(bb_elev_ang * 0.55, 0.0, 0.62);
        if (tilt_a > 0.005) {
            float ct = cos(tilt_a);
            float st = sin(tilt_a);
            local.z = -local.y * st;
            local.y = local.y * ct;
        }
    }
    float yaw = is_bird ? glide_ang : (is_fish ? swim_ang : raw_yaw);
    float cy = cos(yaw);
    float sy = sin(yaw);

    // Balık yüzme dalgası ve kuş/kelebek omuz menteşeli kanat dönüşü (yerel uzayda, dönüşten önce -> kanat kopmaz!)
    vec3 n_loc = in_norm_ao.xyz;
    if (is_fish) {
        float swim_wave = sin(time * (8.0 + 3.0 * inst_rnd) + inst_rnd * 21.0 - local.z * 3.2);
        local.x += swim_wave * abs(in_pos_wind.w) * 0.24 * eff_scale;
    } else if (is_bird && in_pos_wind.w > 0.5) {
        float sgn = (in_pos_wind.x >= 0.0) ? 1.0 : -1.0;
        float pivot_x = sgn * 0.09 * eff_scale;
        float pivot_y = 0.095 * eff_scale;
        float flap_ang = sin(time * (6.8 + 1.8 * inst_rnd) + inst_rnd * 19.0) * 0.58;
        float ca = cos(flap_ang);
        float sa = sin(flap_ang);
        float dx = (local.x - pivot_x) * sgn;
        float dy = local.y - pivot_y;
        local.x = pivot_x + (dx * ca - dy * sa) * sgn;
        local.y = pivot_y + (dx * sa + dy * ca);
        float nx_s = n_loc.x * sgn;
        n_loc.x = (nx_s * ca - n_loc.y * sa) * sgn;
        n_loc.y = nx_s * sa + n_loc.y * ca;
    } else if (is_butterfly && in_pos_wind.w > 0.5) {
        float sgn = (in_pos_wind.x >= 0.0) ? 1.0 : -1.0;
        float pivot_x = sgn * 0.018 * eff_scale;
        float pivot_y = 0.055 * eff_scale;
        float flap_ang = sin(time * 22.0 + inst_rnd * 25.0) * 0.72;
        float ca = cos(flap_ang);
        float sa = sin(flap_ang);
        float dx = (local.x - pivot_x) * sgn;
        float dy = local.y - pivot_y;
        local.x = pivot_x + (dx * ca - dy * sa) * sgn;
        local.y = pivot_y + (dx * sa + dy * ca);
        float nx_s = n_loc.x * sgn;
        n_loc.x = (nx_s * ca - n_loc.y * sa) * sgn;
        n_loc.y = nx_s * sa + n_loc.y * ca;
    } else if (is_hopper) {
        // Tavşan: kulak kıpırtısı (her zaman hafif) + hareketliyken kademeli pati salınımı
        float ph = time * (7.5 + 2.0 * inst_rnd) + inst_rnd * 17.0;
        float w = in_pos_wind.w;
        if (in_pos_wind.y >= 0.34 && w > 0.01) {
            local.z += sin(ph * 0.7) * 0.022 * w * (0.35 + 0.65 * is_moving) * eff_scale;
        } else if (abs(w) > 0.01) {
            local.z += sin(ph) * 0.032 * w * is_moving * eff_scale;
        } else {
            local.y += sin(ph * 0.5) * 0.005 * (0.3 + 0.7 * is_moving) * eff_scale;
        }
    } else if (is_quadruped) {
        // Tilki / Geyik: kalçadan ayağa kademeli bacak salınımı (dururken 0) + kuyruk sallama
        float ph = time * (6.2 + 1.8 * inst_rnd) + inst_rnd * 23.0;
        float w = in_pos_wind.w;
        if (in_pos_wind.z < -0.22 && w > 0.01 && w < 0.65) {
            local.x += sin(time * (4.2 + 1.4 * inst_rnd) + inst_rnd * 19.0) * 0.055 * w * (0.45 + 0.55 * is_moving) * eff_scale;
        } else if (abs(w) > 0.01) {
            local.z += sin(ph) * w * 0.095 * is_moving * eff_scale;
        } else {
            local.y += abs(sin(ph)) * 0.010 * is_moving * eff_scale;
        }
    } else if (is_swimmer) {
        // Ördek: su yüzeyinde yumuşak salınım + kanat/kuyruk kıpırtısı
        float ph = time * (2.6 + 0.8 * inst_rnd) + inst_rnd * 19.0;
        local.y += sin(ph) * 0.022 * eff_scale;
        local.x += sin(ph * 0.5) * 0.010 * eff_scale;
        if (in_pos_wind.w > 0.2) {
            local.y += sin(ph * 2.1) * 0.014 * in_pos_wind.w * (0.3 + 0.7 * is_moving) * eff_scale;
            local.x += sin(ph * 1.4) * 0.010 * in_pos_wind.w * eff_scale;
        }
    }

    vec3 rot_p;
    vec3 rot_n;
    vec3 local_axis_x;
    vec3 local_axis_z;
    uint rpack = floatBitsToUint(inst_rot_color.x);
    if (!is_bird && !is_fish && (rpack & 0xF0000000u) == 0x50000000u) {
        // Devrilen ağaç / yatay gövde dönüşü: `0x50000000 | yaw(10b) | tilt(10b) | roll(8b)`
        // (0x5xxxxxxx = 8.6e9..3.7e19 -> normal 0..2*PI yaw açılarıyla ASLA çakışmaz!)
        const float PI_VAL = 3.14159265;
        float t_yaw  = (float(rpack & 1023u) / 1023.0 * 2.0 - 1.0) * PI_VAL;
        float t_tilt = (float((rpack >> 10u) & 1023u) / 1023.0) * PI_VAL;
        float t_roll = (float((rpack >> 20u) & 255u) / 255.0 * 2.0 - 1.0) * PI_VAL;
        float cr = cos(t_roll);
        float sr = sin(t_roll);
        vec3 p1 = vec3(local.x * cr - local.z * sr, local.y, local.x * sr + local.z * cr);
        vec3 n1 = vec3(n_loc.x * cr - n_loc.z * sr, n_loc.y, n_loc.x * sr + n_loc.z * cr);
        float ct = cos(t_tilt);
        float st = sin(t_tilt);
        vec3 p2 = vec3(p1.x, p1.y * ct - p1.z * st, p1.y * st + p1.z * ct);
        vec3 n2 = vec3(n1.x, n1.y * ct - n1.z * st, n1.y * st + n1.z * ct);
        float tyc = cos(t_yaw);
        float tys = sin(t_yaw);
        rot_p = vec3(p2.x * tyc + p2.z * tys, p2.y, -p2.x * tys + p2.z * tyc);
        rot_n = normalize(vec3(n2.x * tyc + n2.z * tys, n2.y, -n2.x * tys + n2.z * tyc));
        // Aynı Euler dönüşünü yerel X/Z eksenlerine uygula (yuvarlak voksel normalleri için)
        vec3 e1x = vec3(cr, 0.0, sr);
        vec3 e1z = vec3(-sr, 0.0, cr);
        vec3 e2x = vec3(e1x.x, e1x.y * ct - e1x.z * st, e1x.y * st + e1x.z * ct);
        vec3 e2z = vec3(e1z.x, e1z.y * ct - e1z.z * st, e1z.y * st + e1z.z * ct);
        local_axis_x = vec3(e2x.x * tyc + e2x.z * tys, e2x.y, -e2x.x * tys + e2x.z * tyc);
        local_axis_z = vec3(e2z.x * tyc + e2z.z * tys, e2z.y, -e2z.x * tys + e2z.z * tyc);
    } else {
        rot_p = vec3(local.x * cy - local.z * sy, local.y, local.x * sy + local.z * cy);
        rot_n = normalize(vec3(n_loc.x * cy - n_loc.z * sy, n_loc.y, n_loc.x * sy + n_loc.z * cy));
        local_axis_x = vec3(cy, 0.0, sy);
        local_axis_z = vec3(-sy, 0.0, cy);
    }

    // Koherent makro rüzgar: dünya uzayında ilerleyen esinti dalgaları.
    // Yalnızca 6.25 cm çayır/çalı uçları ve ladin dal uçları sallanır; gövde ve katı nesneler sabit kalır.
    if (is_placed_obj && in_color_tint.a > 2.5) {
        // 3B voksel kamp ateşi alev dansı: taban sabit, yükseklik arttıkça canlı esneme ve kıvrılma.
        float h_f = clamp(in_pos_wind.w, 0.0, 1.0);
        float p_ph = dot(world_base.xz, vec2(3.7, 5.1)) + local.x * 7.5 + local.z * 6.3;
        float sway_x = sin(time * 9.0 + p_ph) * 0.032 + sin(time * 15.3 + local.y * 14.0) * 0.014;
        float sway_z = cos(time * 8.1 + p_ph * 0.9) * 0.028 + cos(time * 13.7 + local.y * 12.0) * 0.012;
        float stretch = 1.0 + (sin(time * 11.2 + p_ph * 1.1) * 0.14 + sin(time * 17.5) * 0.06) * h_f;
        rot_p.x += sway_x * h_f * h_f;
        rot_p.z += sway_z * h_f * h_f;
        rot_p.y *= stretch;
    } else if (!is_solid_prop && !is_placed_obj && !is_billboard && tag >= 0.0) {
        float w_coef = 0.0;
        if (is_atomic_tree) {
            // Gövde (tint maskesi 0) rijit; yalnızca yaprak/iğne uçları, gövde eksenine uzaklık ve yükseklikle ağırlıklı
            float foliage = step(0.5, in_color_tint.a) * step(in_color_tint.a, 1.5);
            w_coef = foliage * smoothstep(0.6, 3.2, length(local.xz)) * smoothstep(1.0, 6.0, local.y) * 0.18;
        } else {
            w_coef = in_pos_wind.w;
        }
        if (w_coef > 0.001) {
            vec2 wv = scene.wind_params.xy;
            float wl = length(wv);
            vec2 wdir = (wl > 0.05) ? (wv / wl) : normalize(vec2(1.0, 0.35));
            vec2 wp = world_base.xz;
            vec2 h_rnd = fract(sin(vec2(dot(wp, vec2(127.1, 311.7)), dot(wp, vec2(269.5, 183.3)))) * 43758.5453);
            float p_ang = (h_rnd.x - 0.5) * 1.32;
            float pca = cos(p_ang);
            float psa = sin(p_ang);
            vec2 pdir = vec2(wdir.x * pca - wdir.y * psa, wdir.x * psa + wdir.y * pca);
            vec2 pperp = vec2(-pdir.y, pdir.x);
            float along = dot(wp, wdir);
            float p_freq = 0.82 + h_rnd.y * 0.42;
            float p_phase = h_rnd.x * 6.28318;
            bool is_uw_plant = (world_base.y < 63.8) && !is_atomic_tree;
            if (is_uw_plant) {
                float uw_depth = max(64.0 - world_base.y, 0.0);
                float curr_damp = exp(-uw_depth * 0.020);
                float curr_ph = along * 0.08 - time * (0.58 * p_freq) + p_phase + local.y * 0.55;
                float sw_main = sin(curr_ph) * 0.14 + sin(curr_ph * 1.7 + 1.1) * 0.05;
                float sw_perp = cos(curr_ph * 0.85 + p_phase) * 0.08;
                float amp = w_coef * curr_damp * min(1.0 + inst_pos_scale.w * 0.08, 1.85);
                rot_p.xz += pdir * (sw_main * amp) + pperp * (sw_perp * amp);
            } else {
                float ph = along * 0.14 - time * (1.35 * p_freq) + p_phase;
                float gust = pow(0.5 + 0.5 * sin(ph), 1.8) * (0.55 + 0.45 * sin(along * 0.035 - time * 0.55 + p_phase * 0.5));
                float flutter = sin(time * (2.6 * p_freq) + p_phase * 1.7) * 0.18;
                float strength = 0.55 + min(wl, 6.0) * 0.12;
                float amp = w_coef * strength * (0.015 + 0.105 * clamp(gust, 0.0, 1.0) + 0.025 * flutter);
                rot_p.xz += pdir * amp;
                rot_p.y -= abs(amp) * 0.22;
                rot_p.xz += pperp * amp * 0.22 * flutter;
            }
        }
    }

    // Kesilen ağacın bütünlüğünü bozmayan rijit kök-pivotlu sallanma:
    // Yalnızca doğrusal/rijit dönüş uygulanır (T-kavşak yarılması veya parça ayrılması 0!).
    if (is_atomic_tree && scene.chop_params.w > 0.0005) {
        vec2 d_root = world_base.xz - scene.chop_params.xz;
        if (dot(d_root, d_root) < 0.75 && abs(world_base.y - scene.chop_params.y) < 2.2) {
            float prog = clamp(scene.chop_params.w, 0.0, 1.0);
            float hit_age = max(scene.chop_hit.w, 0.0);
            vec2 hit_vec = scene.chop_params.xz - scene.chop_hit.xz;
            float hlen = length(hit_vec);
            vec2 push_dir = (hlen > 0.02) ? (hit_vec / hlen) : vec2(1.0, 0.0);
            vec2 side_dir = vec2(-push_dir.y, push_dir.x);

            // Tok, kısa ve abartısız darbe salınımı (tepede ~25-35 cm, göz hizasında ~3-4 cm)
            float env = exp(-hit_age * 6.0);
            float ang_push = sin(hit_age * 20.0) * env * (0.018 + 0.008 * prog);
            float ang_side = sin(hit_age * 16.0 + 1.1) * env * (0.008 + 0.004 * prog);
            // Kesim sonuna doğru devrilme yönüne hafif ön eğilme (0..~2.5°)
            float lean_p = smoothstep(0.45, 1.0, prog);
            float lean_ang = lean_p * lean_p * 0.042;

            float pitch_f = lean_ang + ang_push;
            float pitch_s = ang_side;
            // Kök noktası (0,0,0) etrafında saf rijit 3B eğim dönüşü (gövde + dallar + yapraklar tek parça)
            float along = dot(rot_p.xz, push_dir);
            float across = dot(rot_p.xz, side_dir);
            float cf = cos(pitch_f);
            float sf = sin(pitch_f);
            float along_r = along * cf + rot_p.y * sf;
            float y_r = -along * sf + rot_p.y * cf;

            float cs = cos(pitch_s);
            float ss = sin(pitch_s);
            float across_r = across * cs + y_r * ss;
            float y_final = -across * ss + y_r * cs;

            rot_p.xz = push_dir * along_r + side_dir * across_r;
            rot_p.y = y_final;
        }
    }

    float firefly_pulse = 0.95;
    if (is_bird) {
        // Kuş: gökyüzünde dairesel süzülme (kanat çırpma yukarıda omuz menteşesinden uygulandı)
        float glide_rad = 4.5 + 3.5 * inst_rnd;
        base_rel.x += cos(glide_ang) * glide_rad;
        base_rel.z += sin(glide_ang) * glide_rad;
        base_rel.y += sin(time * 1.15 + inst_rnd * 13.0) * 1.4;
    } else if (is_fish) {
        // Balık: su altında dairesel yüzme yörüngesi
        float swim_rad = 1.2 + 0.9 * inst_rnd;
        base_rel.x += cos(swim_ang) * swim_rad;
        base_rel.z += sin(swim_ang) * swim_rad;
        base_rel.y += sin(time * 1.55 + inst_rnd * 17.0) * 0.16;
    } else if (is_firefly) {
        // Ateşböceği: yumuşak süzülme + nabızlı parıltı fazı
        base_rel.x += sin(time * 0.92 + inst_rnd * 31.0) * 0.85;
        base_rel.z += cos(time * 0.84 + inst_rnd * 27.0) * 0.85;
        base_rel.y += sin(time * 1.70 + inst_rnd * 19.0) * 0.42;
        firefly_pulse = pow(0.5 + 0.5 * sin(time * (2.6 + 2.2 * inst_rnd) + inst_rnd * 43.0), 1.6);
    } else if (is_butterfly) {
        // Kelebek (tag -1.0): CPU hitbox ile uyumlu ince süzülme
        base_rel.x += sin(time * 1.35 + inst_rnd * 19.0) * 0.09;
        base_rel.z += cos(time * 1.15 + inst_rnd * 23.0) * 0.09;
        base_rel.y += sin(time * 2.40 + inst_rnd * 11.0) * 0.06;
    }

    vec3 rel_pos = base_rel + rot_p;
    vec3 world_pos = scene.cam_pos_time.xyz + rel_pos;

    vec3 curved_rel_pos = rel_pos;
    vec3 curved_rot_n = rot_n;

    v_rel_pos = rel_pos;
    v_world_pos = world_pos;
    v_normal = curved_rot_n;
    bool is_item_drop = (!is_placed_obj && !is_atomic_tree && !is_solid_prop && !is_creature && !is_billboard && inst_pos_scale.w < 0.0);
    vec3 inst_hue = (is_placed_obj || is_item_drop) ? inst_rot_color.yzw : (inst_rot_color.yzw * (0.90 + 0.20 * inst_rnd));
    vec3 base_tint_rgb = in_color_tint.rgb;
    if (!is_placed_obj && in_color_tint.a > 2.5 && inst_rot_color.w < 0.75) {
        // Kahverengi mantar varyantı: kırmızı şapka yerine sıcak krem taban üzerinden tonlanır
        base_tint_rgb = vec3(0.92, 0.86, 0.78);
    }
    v_color = base_tint_rgb * mix(vec3(1.0), inst_hue, clamp(in_color_tint.a, 0.0, 1.0));
    // Parched dry desert scrub: desaturate green mesh vertex color into true brown/straw
    if (!is_atomic_tree && !is_placed_obj && !is_item_drop && in_color_tint.a > 0.25
        && inst_rot_color.y > inst_rot_color.z * 1.18
        && inst_rot_color.z > inst_rot_color.w * 1.35) {
        float dry_lum = max(dot(base_tint_rgb, vec3(0.30, 0.59, 0.11)), 0.15);
        v_color = vec3(dry_lum) * inst_hue * vec3(1.25, 0.92, 0.52);
    }
    float style_t_v = clamp(scene.ghost_box_meta.y, 0.0, 1.0);
    if (style_t_v > 0.001 && is_atomic_tree && !is_placed_obj && !is_item_drop && in_color_tint.a > 0.25 && inst_rot_color.w <= 1.12) {
        // Ağaç kökü dünya koordinatından deterministik, LOD-kararlı, biyom ve tür bazlı MASALSI paleti
        vec3 root_w = scene.cam_pos_time.xyz + base_rel;
        float tr = inst_rot_color.y;
        float tg = inst_rot_color.z;
        float tb = inst_rot_color.w;
        bool is_dead_tree = (tr > 0.65 && tr < 0.91 && tb < 0.85 && abs(tr - tb) < 0.09 && abs(tr - tg) < 0.06);
        bool is_charred = (tr < 0.48 && tg < 0.48 && tb < 0.48);
        bool is_swamp_dark = (tg < 0.56 && tr < 0.56 && tb < 0.58);
        bool is_sky_island = (root_w.y >= 235.0);
        if (!is_dead_tree && !is_charred && (is_sky_island || root_w.y < 126.0)) {
            float t_h1 = fract(sin(dot(floor(root_w.xz * 0.5), vec2(127.1, 311.7))) * 43758.5453);
            float t_h2 = fract(sin(dot(floor(root_w.xz * 0.5), vec2(269.5, 183.3))) * 43758.5453);
            float lum_v = dot(v_color, vec3(0.299, 0.587, 0.114));
            vec3 emerald_v = max(mix(vec3(lum_v), v_color, 1.32), vec3(0.0)) * vec3(0.92, 1.10, 0.94);
            vec3 chosen = emerald_v;
            if (is_sky_island) {
                // Katman +1 Uçan Adalar: fantastik zümrüt, altın, mistik lavanta ve mercan-gül
                if (t_h1 > 0.82) {
                    chosen = vec3(0.90, 0.44, 0.62) * (0.66 + lum_v * 0.92); // Mercan-gül kiraz
                } else if (t_h1 > 0.60) {
                    chosen = mix(vec3(0.56, 0.42, 0.88), vec3(0.72, 0.46, 0.92), t_h2) * (0.64 + lum_v * 0.92); // Mistik lavanta
                } else if (t_h1 > 0.35) {
                    chosen = vec3(0.96, 0.78, 0.18) * (0.62 + lum_v * 0.92); // Gökyüzü altını
                }
            } else if (is_swamp_dark) {
                // Koyu bataklık ağaçları: derin yosunlu turkuaz-zümrüt
                chosen = mix(vec3(0.14, 0.48, 0.42), vec3(0.22, 0.58, 0.40), t_h2) * (0.65 + lum_v * 0.85);
            } else {
                bool is_jungle = (tg > tr * 1.35 && tg > tb * 1.25);
                bool is_taiga = (tg > tr * 1.05 && tb > tr * 1.01);
                bool is_med_or_olive = (tg > tr * 1.12 && tg > tb * 1.18 && tr >= 0.20 && tr <= 0.64);
                bool is_crimson_maple = (tr > 0.85 && tg < 0.42 && tb < 0.28);
                bool is_savanna = (tr > tb * 1.16 && tr >= tg * 0.99);
                bool is_plains = (tg > tb * 1.18 && tg > tr * 1.02);
                if (is_crimson_maple) {
                    // Japon kızıl akçaağacı: MASALSI modda da canlı al/kızıl-turuncu kalsın
                    chosen = mix(vec3(0.90, 0.16, 0.08), vec3(0.98, 0.30, 0.10), t_h2) * (0.64 + lum_v * 0.92);
                } else if (is_med_or_olive) {
                    // Akdeniz / Çöl palmiye / Kapadokya zeytin tonu: sonbahar rengine dönmesin
                    chosen = v_color;
                } else if (is_jungle) {
                    // Yağmur ormanı: yalnızca canlı tropikal zümrüt / derin yeşil tonları
                    chosen = mix(vec3(0.10, 0.52, 0.22), vec3(0.26, 0.72, 0.24), t_h2) * (0.62 + lum_v * 0.92);
                } else if (is_taiga) {
                    // Tayga: yalnızca koyu soğuk çam / ladin yeşili (sonbahar rengi yok)
                    chosen = mix(vec3(0.12, 0.42, 0.30), vec3(0.18, 0.52, 0.38), t_h2) * (0.62 + lum_v * 0.96);
                } else if (is_savanna) {
                    // Savan: sıcak altın, yanık turuncu ve zeytin
                    if (t_h1 > 0.66) {
                        chosen = vec3(0.92, 0.46, 0.10) * (0.60 + lum_v * 0.92);
                    } else if (t_h1 > 0.24) {
                        chosen = vec3(0.96, 0.78, 0.16) * (0.62 + lum_v * 0.90);
                    } else {
                        chosen = vec3(0.56, 0.64, 0.20) * (0.62 + lum_v * 0.88);
                    }
                } else if (is_plains) {
                    // Çayır: canlı zümrüt + çok ölçülü (%8) sonbahar vurgusu
                    if (t_h1 > 0.97) {
                        chosen = vec3(0.90, 0.20, 0.10) * (0.62 + lum_v * 0.95);
                    } else if (t_h1 > 0.94) {
                        chosen = mix(vec3(0.94, 0.44, 0.08), vec3(0.98, 0.60, 0.12), t_h2) * (0.60 + lum_v * 0.95);
                    } else if (t_h1 > 0.92) {
                        chosen = vec3(0.96, 0.78, 0.16) * (0.60 + lum_v * 0.92);
                    }
                } else {
                    // Ilıman orman: ağırlıklı zümrüt, çok ölçülü (%8) sonbahar vurgusu
                    if (t_h1 > 0.97) {
                        chosen = vec3(0.88, 0.20, 0.09) * (0.62 + lum_v * 0.95);
                    } else if (t_h1 > 0.94) {
                        chosen = mix(vec3(0.92, 0.42, 0.08), vec3(0.96, 0.58, 0.12), t_h2) * (0.60 + lum_v * 0.95);
                    } else if (t_h1 > 0.92) {
                        chosen = vec3(0.95, 0.76, 0.16) * (0.60 + lum_v * 0.92);
                    }
                }
            }
            v_color = mix(v_color, chosen, style_t_v * clamp(in_color_tint.a, 0.0, 1.0) * 0.88);
        }
    }
    if (!is_placed_obj && !is_item_drop && inst_rot_color.w > 1.15 && in_color_tint.a > 0.1) {
        float frost = clamp((inst_rot_color.w - 1.15) * 2.2, 0.0, 0.88);
        vec3 snow_tint = vec3(0.84, 0.90, 0.96) * (0.92 + 0.14 * inst_rnd);
        v_color = mix(clamp(v_color, 0.0, 1.0), snow_tint, frost * clamp(in_color_tint.a, 0.0, 1.0));
    }
    if (is_atomic_tree && abs(scene.planet_seed_params.z - 1.0) < 0.25) {
        // V (LOD Hata Ayıklama) modunda her ağaç kendi LOD renginde + voksel ızgarasıyla görünür
        vec3 lod_dbg = (pc.cascade_pad.z == 1u) ? vec3(0.16, 0.90, 0.42)
            : ((pc.cascade_pad.z == 2u) ? vec3(0.12, 0.86, 0.96) : vec3(0.98, 0.88, 0.16));
        v_color = mix(lod_dbg, v_color, 0.16);
    }
    // Yerel (dönmemiş/ölçeklenmemiş) voksel koordinatı: her 6.25/12.5/25/62.5 cm küpün rengi ve V-ızgarası küp kenarına tam oturur!
    float tree_vox_m = (pc.cascade_pad.z == 1u) ? 0.125
        : ((pc.cascade_pad.z == 2u) ? 0.25
        : ((pc.cascade_pad.z >= 3u) ? 0.625 : 0.0625));
    v_local_vox = is_item_drop
        ? vec4((in_pos_wind.xyz + 0.07) / 0.14 * 4.0, 0.0)
        : vec4(in_pos_wind.xyz / tree_vox_m, float(pc.cascade_pad.z));
    v_local_norm = in_norm_ao.xyz;
    float bb_frost = is_billboard ? clamp((inst_rot_color.w - 1.15) * 2.2, 0.0, 0.88) : 0.0;
    v_local_axis_x = is_billboard ? vec3(bb_var, bb_frost, bb_pitch_f) : local_axis_x;
    v_local_axis_z = is_billboard ? vec3(bb_tcy, bb_tsy, bb_yaw_sec) : local_axis_z;
    v_ao = is_billboard ? 0.88 : (is_firefly ? firefly_pulse : ((is_creature || is_item_drop) ? 0.96 : in_norm_ao.w));
    v_translucency = (is_placed_obj || is_solid_prop || is_item_drop) ? 0.0 : (is_billboard ? 0.25 : min(in_color_tint.a, 1.0));
    if (is_placed_obj) {
        bool is_emissive_obj = (inst_pos_scale.w < 0.0) || (in_color_tint.a > 2.5);
        v_uv_kind = vec3(in_pos_wind.x + 0.5, in_pos_wind.y, is_emissive_obj ? 5.0 : 4.0);
    } else if (is_item_drop) {
        v_uv_kind = vec3((in_pos_wind.x + 0.07) / 0.14, (in_pos_wind.y + 0.07) / 0.14, 8.0);
    } else if (is_atomic_tree) {
        v_uv_kind = vec3(0.5, 1.0, 6.0);
    } else if (is_solid_prop) {
        v_uv_kind = vec3(0.5, 1.0, 7.0);
    } else if (is_billboard) {
        float bb_v = (tag >= 11.5) ? clamp(tag - 12.0, 0.0, 1.0) : clamp(tag - 10.0, 0.0, 1.0);
        float bb_kind = (tag >= 11.5) ? 11.0 : 10.0;
        v_uv_kind = vec3(in_pos_wind.w, bb_v, bb_kind);
    } else {
        float kind = is_firefly ? -4.0 : (is_fish ? -3.0 : (is_bird ? -2.0 : (is_creature ? -1.5 : ((in_color_tint.a > 1.5) ? 2.0 : ((in_color_tint.a > 0.75) ? 1.0 : 0.0)))));
        v_uv_kind = vec3(clamp((in_pos_wind.x + 0.25) * 2.0, 0.0, 0.999), clamp(in_pos_wind.y * 2.0, 0.0, 0.999), kind);
    }

    gl_Position = scene.view_proj * vec4(curved_rel_pos, 1.0);
}
