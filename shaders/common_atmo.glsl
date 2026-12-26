// Ortak Kuzey/Alp atmosfer ve aurora fonksiyonları (sky_hud.frag & voxel_mesh.frag paylaşır)
#ifndef MIRUGENG_COMMON_ATMO_GLSL
#define MIRUGENG_COMMON_ATMO_GLSL

float atmo_hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float atmo_noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = atmo_hash21(i);
    float b = atmo_hash21(i + vec2(1.0, 0.0));
    float c = atmo_hash21(i + vec2(0.0, 1.0));
    float d = atmo_hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Nordik Aurora Borealis: gökyüzünde çift katmanlı, dalgalanan zümrüt-turkuaz -> mor-eflatun ışık perdeleri
vec3 aurora_ribbon(vec3 rd, float time) {
    if (rd.y < 0.03) {
        return vec3(0.0);
    }
    float t = 1.0 / (rd.y + 0.16);
    vec2 q = rd.xz * t;

    float wave1 = sin(q.x * 0.52 + time * 0.08) * 0.62 + sin(q.x * 1.28 - time * 0.12) * 0.28
                + (atmo_noise2(vec2(q.x * 0.34 + time * 0.03, 1.7)) - 0.5) * 1.05;
    float d1 = q.y + 2.0 + wave1;
    float band1 = exp(-d1 * d1 * 0.72);
    float rays1 = 0.45 + 0.55 * atmo_noise2(vec2(q.x * 4.2 + time * 0.06, d1 * 0.55));
    float h1 = clamp(d1 * 0.48 + 0.5, 0.0, 1.0);
    vec3 col1 = mix(vec3(0.12, 1.00, 0.58), vec3(0.14, 0.72, 0.92), smoothstep(0.0, 0.52, h1));
    col1 = mix(col1, vec3(0.58, 0.28, 0.96), smoothstep(0.52, 1.0, h1));

    float wave2 = sin(q.x * 0.38 - time * 0.06 + 1.9) * 0.75 + cos(q.x * 0.95 + time * 0.09) * 0.24;
    float d2 = q.y + 0.45 + wave2;
    float band2 = exp(-d2 * d2 * 0.62);
    float rays2 = 0.42 + 0.58 * atmo_noise2(vec2(q.x * 3.6 - time * 0.04, d2 * 0.6 + 3.1));
    float h2 = clamp(d2 * 0.48 + 0.5, 0.0, 1.0);
    vec3 col2 = mix(vec3(0.10, 0.92, 0.68), vec3(0.32, 0.48, 0.98), smoothstep(0.1, 0.75, h2));
    col2 = mix(col2, vec3(0.66, 0.24, 0.94), smoothstep(0.65, 1.0, h2));

    float fade = smoothstep(0.03, 0.24, rd.y) * (1.0 - smoothstep(0.82, 1.0, rd.y));
    float pulse = 0.85 + 0.15 * sin(time * 0.25 + q.x * 0.42);
    return (col1 * band1 * rays1 + col2 * band2 * rays2 * 0.68) * fade * pulse * 0.38;
}

// Fiziksel Rayleigh + Mie atmosfer saçılımı (lineer HDR çıkış; sky.frag & water_mesh.frag paylaşır)
vec3 compute_rayleigh_mie_sky_ex(
    vec3 rd,
    vec3 sun_dir,
    vec3 fog_lin,
    float day_t,
    float sunset_t,
    float twilight_t,
    float atmo_vis,
    float precip_overcast,
    float lightning,
    float warm_scale
) {
    const vec3 TAU_R = vec3(0.048, 0.125, 0.345);
    const float TAU_M = 0.014;
    const float G_MIE = 0.76;

    float up_t = clamp(rd.y, 0.0, 1.0);
    float cos_v = max(rd.y, 0.0);
    float air_view = 1.0 / (cos_v + 0.068);
    float air_sun = 1.0 / (max(sun_dir.y, 0.0) + 0.068);

    vec3 ext_total = TAU_R + vec3(TAU_M);
    float sun_below_att = exp(-max(-sun_dir.y, 0.0) * 14.0);
    vec3 T_sun = exp(-ext_total * air_sun) * sun_below_att;
    vec3 T_view = exp(-ext_total * air_view * 0.85);

    float mu = dot(rd, sun_dir);
    float phase_R = 0.059683 * (1.0 + mu * mu);
    float g2 = G_MIE * G_MIE;
    float phase_M = (1.0 - g2) / (4.0 * 3.14159265 * pow(max(1.0 + g2 - 2.0 * G_MIE * mu, 0.001), 1.5));
    phase_M = min(phase_M, 0.95);

    vec3 scatter_coeff = (TAU_R * phase_R + vec3(TAU_M * phase_M)) / ext_total;
    vec3 single_scatter = 7.5 * T_sun * (1.0 - T_view) * scatter_coeff;

    vec3 multi_day_hor = vec3(0.11, 0.34, 0.80);
    vec3 multi_day = mix(multi_day_hor, vec3(0.012, 0.11, 0.62), pow(up_t, 0.42));
    vec3 multi_twilight = mix(vec3(0.30, 0.09, 0.18), vec3(0.045, 0.028, 0.125), pow(up_t, 0.48));
    vec3 multi_night = mix(vec3(0.022, 0.018, 0.062), vec3(0.009, 0.014, 0.046), pow(up_t, 0.55));

    vec3 sky_multi = mix(multi_night, multi_day, day_t);
    sky_multi = mix(sky_multi, multi_twilight, twilight_t * 0.72);

    float anti_sun = smoothstep(0.25, -0.55, mu);
    float venus_band = exp(-pow((up_t - 0.08) / 0.09, 2.0)) * anti_sun * twilight_t;
    float earth_shadow = (1.0 - smoothstep(0.0, 0.055, up_t)) * anti_sun * twilight_t;
    vec3 atmo = (single_scatter + sky_multi);
    if (sunset_t > 0.001) {
        float sun_side = smoothstep(-0.35, 0.85, mu);
        float ss_band = exp(-up_t * 3.8);
        vec3 ss_col = mix(vec3(0.56, 0.18, 0.40), vec3(0.88, 0.20, 0.24), sun_side);
        atmo += ss_col * ss_band * sunset_t * 0.48;
    }
    float day_warm = day_t * (1.0 - sunset_t) * (1.0 - precip_overcast * 0.75);
    float sun_dir_warm = pow(max(mu, 0.0), 8.0);
    atmo += vec3(0.28, 0.20, 0.08) * warm_scale * exp(-up_t * 4.5) * sun_dir_warm * day_warm;
    atmo += vec3(0.48, 0.16, 0.36) * venus_band * 0.65;
    atmo = mix(atmo, vec3(0.026, 0.018, 0.072), earth_shadow * 0.55);

    float hor_blend = pow(1.0 - up_t, 8.0) * mix(0.08, 0.12, day_t);
    atmo = mix(atmo, fog_lin * mix(1.0, 0.85, sunset_t), hor_blend) * atmo_vis;

    if (rd.y < 0.0) {
        vec3 ground_fog = mix(vec3(0.012, 0.010, 0.036), fog_lin * 0.42, day_t * atmo_vis);
        atmo = mix(atmo, ground_fog, smoothstep(0.0, 0.35, -rd.y));
    }
    if (precip_overcast > 0.01) {
        vec3 storm_sky = mix(vec3(0.006, 0.009, 0.015), vec3(0.11, 0.13, 0.17), day_t);
        atmo = mix(atmo, storm_sky * atmo_vis, precip_overcast * 0.72);
    }
    if (lightning > 0.001) {
        atmo += vec3(0.55, 0.72, 1.0) * lightning * 0.95 * atmo_vis;
    }
    return max(atmo, vec3(0.0));
}

vec3 compute_rayleigh_mie_sky(
    vec3 rd,
    vec3 sun_dir,
    vec3 fog_lin,
    float day_t,
    float sunset_t,
    float twilight_t,
    float atmo_vis,
    float precip_overcast,
    float lightning
) {
    return compute_rayleigh_mie_sky_ex(
        rd, sun_dir, fog_lin, day_t, sunset_t, twilight_t, atmo_vis, precip_overcast, lightning, 1.0
    );
}

#endif
