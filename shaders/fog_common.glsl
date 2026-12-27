// Ortak 4 katmanli atmosferik sis optik derinlik ve 3 bantli renk hesabi.
// voxel_mesh.frag ve flora.frag tarafindan paylasilir (sifir kod tekrari).

float fog_hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float fog_noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = fog_hash21(i);
    float b = fog_hash21(i + vec2(1.0, 0.0));
    float c = fog_hash21(i + vec2(0.0, 1.0));
    float d = fog_hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

struct FogLayers {
    float valley_opt;
    float mid_haze_opt;
    float mist_opt;
    float aerial_opt;
    float total_opt;
};

FogLayers compute_fog_layers(
    vec3 world_pos,
    vec3 cam_pos,
    float dist,
    float base_sigma,
    float time,
    float overcast,
    float twilight_mist,
    float rain,
    float snow,
    float desert_w,
    float iso_t,
    float day_t,
    bool include_oasis_mist
) {
    FogLayers fl;
    fl.valley_opt = 0.0;
    fl.mid_haze_opt = 0.0;
    fl.mist_opt = 0.0;
    fl.aerial_opt = 0.0;
    fl.total_opt = 0.0;

    float fog_start = mix(92.0, 62.0, clamp((base_sigma - 0.0003) / 0.0012, 0.0, 1.0));
    float fog_dist = max(dist - fog_start, 0.0);

    const float H_FALLOFF = 0.0042;
    float cam_h = max(cam_pos.y - 64.0, 0.0);
    float dy = world_pos.y - cam_pos.y;
    float b_dy = H_FALLOFF * dy;
    float height_integral = (abs(b_dy) > 0.001)
        ? (1.0 - exp(-b_dy)) / b_dy
        : 1.0 - 0.5 * b_dy;
    fl.valley_opt = fog_dist * (base_sigma * 0.60) * exp(-H_FALLOFF * cam_h) * clamp(height_integral, 0.0, 2.4);

    float user_fog_scale = clamp(base_sigma / 0.00055, 0.0, 4.0);
    float strato_thin = exp(-max(cam_pos.y - 1400.0, 0.0) / 7500.0);

    if (dist > 72.0) {
        const float MID_H_FALLOFF = 0.0105;
        float mid_b_dy = MID_H_FALLOFF * dy;
        float mid_integral = (abs(mid_b_dy) > 0.001)
            ? (1.0 - exp(-mid_b_dy)) / mid_b_dy
            : 1.0 - 0.5 * mid_b_dy;
        float mid_ramp = smoothstep(72.0, 185.0, dist);
        float mid_sigma = 0.00032 * clamp(user_fog_scale, 0.45, 2.8)
                        * (1.0 + twilight_mist * 0.45 + overcast * 0.35);
        fl.mid_haze_opt = (dist - 72.0) * mid_ramp * mid_sigma
                        * exp(-MID_H_FALLOFF * cam_h) * clamp(mid_integral, 0.0, 2.2) * strato_thin;
    }

    if (dist > 36.0) {
        float mist_boost = 1.25 + twilight_mist * 0.85 + rain * 0.75 + snow * 0.85;
        const float MIST_H_FALLOFF = 0.0240;
        float mist_b_dy = MIST_H_FALLOFF * dy;
        float mist_integral = (abs(mist_b_dy) > 0.001)
            ? (1.0 - exp(-mist_b_dy)) / mist_b_dy
            : 1.0 - 0.5 * mist_b_dy;
        vec2 mist_drift = vec2(time * 0.026, -time * 0.016);
        float mist_wisp = 0.62
            + 0.44 * fog_noise2(world_pos.xz * 0.0075 + mist_drift)
            + 0.28 * fog_noise2(world_pos.xz * 0.022 - mist_drift * 1.5);
        float ground_haze_sigma = 0.00020 * user_fog_scale * mist_boost * mist_wisp * exp(-cam_h * 0.0038);
        fl.mist_opt = (dist - 36.0) * smoothstep(36.0, 115.0, dist)
            * ground_haze_sigma
            * exp(-MIST_H_FALLOFF * cam_h) * clamp(mist_integral, 0.0, 1.85);
    }

    fl.aerial_opt = max(dist - 115.0, 0.0) * (base_sigma * 0.72) * strato_thin;
    fl.mid_haze_opt *= (1.0 + desert_w * 0.15);
    fl.aerial_opt *= (1.0 + desert_w * 0.55);
    if (include_oasis_mist && desert_w > 0.001) {
        float oasis_h = max(world_pos.y - 64.0, 0.0);
        float oasis_mist = desert_w * day_t * exp(-oasis_h * 0.12) * smoothstep(180.0, 420.0, dist)
            * (0.45 + 0.55 * fog_noise2(world_pos.xz * 0.018 + vec2(time * 0.02, -time * 0.015)));
        fl.mist_opt += oasis_mist * 0.06;
    }
    float iso_scale = mix(1.0, 0.25, iso_t);
    fl.valley_opt *= iso_scale;
    fl.mid_haze_opt *= iso_scale;
    fl.mist_opt *= iso_scale;
    fl.aerial_opt *= iso_scale;
    fl.total_opt = fl.valley_opt + fl.mid_haze_opt + fl.mist_opt + fl.aerial_opt;
    return fl;
}

vec3 compute_fog_band_colors(
    vec3 fog_lin,
    float day_t,
    float style_t,
    float twilight_mist,
    float overcast,
    float sdot_raw,
    float mid_ratio,
    float valley_ratio,
    vec4 biome_fog_col,
    out vec3 out_alpine_far
) {
    vec3 alpine_far = mix(
        mix(vec3(0.008, 0.016, 0.040), vec3(0.40, 0.56, 0.80), day_t),
        mix(vec3(0.014, 0.020, 0.058), vec3(0.42, 0.50, 0.86), day_t),
        style_t
    );
    vec3 cool_haze_day = mix(
        mix(vec3(0.48, 0.62, 0.82), vec3(0.92, 0.84, 0.72), (0.35 + 0.45 * twilight_mist) * smoothstep(-0.20, 0.85, sdot_raw)),
        mix(vec3(0.44, 0.56, 0.92), vec3(0.98, 0.76, 0.54), smoothstep(-0.15, 0.82, sdot_raw)),
        style_t
    );
    vec3 cool_haze_col = mix(vec3(0.010, 0.018, 0.042), cool_haze_day, day_t);
    vec3 mist_sun_tint = mix(
        mix(vec3(0.66, 0.76, 0.88), vec3(0.88, 0.86, 0.90), (0.32 + 0.52 * twilight_mist) * smoothstep(-0.25, 0.85, sdot_raw)),
        mix(vec3(0.56, 0.66, 0.96), vec3(1.06, 0.80, 0.50), smoothstep(-0.10, 0.80, sdot_raw)),
        style_t
    );
    vec3 valley_mist_col = mix(vec3(0.010, 0.020, 0.046), mist_sun_tint, day_t);
    float b_fog_w = clamp(biome_fog_col.w, 0.0, 1.0) * day_t;
    if (b_fog_w > 0.001) {
        alpine_far = mix(alpine_far, biome_fog_col.rgb * vec3(0.92, 0.96, 1.12), b_fog_w);
        cool_haze_col = mix(cool_haze_col, biome_fog_col.rgb * vec3(1.04, 1.00, 0.92), b_fog_w * 0.85);
        valley_mist_col = mix(valley_mist_col, biome_fog_col.rgb * vec3(1.12, 1.05, 0.92), b_fog_w * 0.80);
    }
    out_alpine_far = alpine_far;
    vec3 far_base = mix(fog_lin, alpine_far, 0.68);
    vec3 base_fog_col = mix(far_base, cool_haze_col, mid_ratio * 0.68);
    base_fog_col = mix(base_fog_col, valley_mist_col, valley_ratio * (0.44 + 0.26 * twilight_mist));
    if (overcast > 0.01) {
        vec3 storm_fog_col = mix(vec3(0.022, 0.028, 0.042), vec3(0.28, 0.30, 0.34), day_t);
        base_fog_col = mix(base_fog_col, storm_fog_col, overcast * 0.55);
    }
    return base_fog_col;
}
