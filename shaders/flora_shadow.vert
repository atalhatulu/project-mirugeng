#version 460

layout(location = 0) in vec4 in_pos_wind;
layout(location = 1) in vec4 in_norm_ao;
layout(location = 2) in vec4 in_color_tint;

layout(location = 3) in vec4 inst_pos_scale;
layout(location = 4) in vec4 inst_rot_color;

layout(std140, set = 0, binding = 0) uniform SceneUBO {
    mat4 view_proj;
    mat4 inv_view_proj;
    mat4 light_vp[2];
    vec4 cam_pos_time;
    vec4 sun_dir_intensity;
    vec4 fog_color_density;
    vec4 screen_hud_params;
    vec4 shadow_params;
    vec4 planet_seed_params;
    vec4 brush_sphere;
    vec4 weather_params;
    vec4 wind_params;
} scene;

layout(push_constant) uniform FloraPush {
    vec4 anchor_fade;
    uvec4 cascade_pad; // x: shadow cascade index (0 or 1)
} pc;

float hash_inst(uint id) {
    uint h = id * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return float(h & 0xFFFFFFu) / 16777216.0;
}

void main() {
    if (inst_pos_scale.w < -10.0) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    vec3 base_rel = pc.anchor_fade.xyz + inst_pos_scale.xyz;
    float dist = length(base_rel.xz);
    float max_d = (pc.anchor_fade.w > 1.0) ? pc.anchor_fade.w : 160.0;
    if (dist >= max_d) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }

    float yaw = inst_rot_color.x;
    float cy = cos(yaw);
    float sy = sin(yaw);
    float inst_rnd = hash_inst(uint(gl_InstanceIndex) ^ 0x9E37u);
    float eff_scale = abs(inst_pos_scale.w);

    vec3 local = in_pos_wind.xyz * eff_scale;
    vec3 rot_p;
    uint rpack = floatBitsToUint(inst_rot_color.x);
    if ((rpack & 0xF0000000u) == 0x50000000u) {
        const float PI_VAL = 3.14159265;
        float t_yaw  = (float(rpack & 1023u) / 1023.0 * 2.0 - 1.0) * PI_VAL;
        float t_tilt = (float((rpack >> 10u) & 1023u) / 1023.0) * PI_VAL;
        float t_roll = (float((rpack >> 20u) & 255u) / 255.0 * 2.0 - 1.0) * PI_VAL;
        float cr = cos(t_roll);
        float sr = sin(t_roll);
        vec3 p1 = vec3(local.x * cr - local.z * sr, local.y, local.x * sr + local.z * cr);
        float ct = cos(t_tilt);
        float st = sin(t_tilt);
        vec3 p2 = vec3(p1.x, p1.y * ct - p1.z * st, p1.y * st + p1.z * ct);
        float tyc = cos(t_yaw);
        float tys = sin(t_yaw);
        rot_p = vec3(p2.x * tyc + p2.z * tys, p2.y, -p2.x * tys + p2.z * tyc);
    } else {
        rot_p = vec3(local.x * cy - local.z * sy, local.y, local.x * sy + local.z * cy);
    }

    if (in_norm_ao.w < 0.0) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }

    // Agac golgesinde ruzgar salinimi kapatilir: shadow texel'leri zamansal olarak titremesin
    if (false && pc.cascade_pad.y == 1u) {
        float foliage = step(0.5, in_color_tint.a) * step(in_color_tint.a, 1.5);
        float w_coef = foliage * smoothstep(0.6, 3.2, length(local.xz)) * smoothstep(1.0, 6.0, local.y) * 0.18;
        if (w_coef > 0.001) {
            vec3 world_base = scene.cam_pos_time.xyz + base_rel;
            float time = scene.cam_pos_time.w;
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

    uint ci = min(pc.cascade_pad.x, 1u);
    gl_Position = scene.light_vp[ci] * vec4(base_rel + rot_p, 1.0);
}
