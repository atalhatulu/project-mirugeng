// Su yüzeyi ve şelale gölgelendirme bloğu (voxel_mesh.frag WATER_PASS=1 tarafından eklenir)
        const float SEA_LEVEL_Y = 64.0;
        bool is_swe_heat_pixel = false;
        if (scene.swe_debug_origin_size.w > 0.5) {
            bool is_side_face = abs(n.y) < 0.45;
            vec2 sample_xz = v_world_pos.xz - (is_side_face ? n.xz * 0.03 : vec2(0.0));
            vec2 g_uv = (sample_xz - scene.swe_debug_origin_size.xy) / max(scene.swe_debug_origin_size.z, 0.1);
            if (g_uv.x >= 0.0 && g_uv.x < 1.0 && g_uv.y >= 0.0 && g_uv.y < 1.0) {
                is_swe_heat_pixel = true;
#if WATER_PASS == 1
                float grid_dim = scene.swe_debug_origin_size.w;
                int gmax = clamp(int(round(grid_dim)) - 1, 0, 95);
                int gstride = gmax + 1;
                vec2 clamped_uv = clamp(g_uv, vec2(0.0), vec2(0.99999));
                int gx = clamp(int(floor(clamped_uv.x * float(gstride))), 0, gmax);
                int gz = clamp(int(floor(clamped_uv.y * float(gstride))), 0, gmax);
                uint idx = uint(gz * gstride + gx);
                uint word = swe_debug_speed[idx >> 4u][(idx >> 2u) & 3u];
                uint q = (word >> ((idx & 3u) * 8u)) & 0xFFu;
                float heat = floor(clamp(float(q) / 255.0, 0.0, 0.9999) * 5.0) / 4.0;
#else
                float heat = 0.0;
#endif
                vec3 c_still  = vec3(0.06, 0.24, 0.62);
                vec3 c_slow   = vec3(0.08, 0.64, 0.80);
                vec3 c_mid    = vec3(0.96, 0.85, 0.14);
                vec3 c_fast   = vec3(1.00, 0.42, 0.06);
                vec3 c_hot    = vec3(0.96, 0.12, 0.08);
                vec3 matte_water_day = mix(c_still, c_slow, smoothstep(0.02, 0.25, heat));
                matte_water_day = mix(matte_water_day, c_mid, smoothstep(0.25, 0.50, heat));
                matte_water_day = mix(matte_water_day, c_fast, smoothstep(0.50, 0.75, heat));
                matte_water_day = mix(matte_water_day, c_hot, smoothstep(0.75, 1.00, heat));
                vec3 matte_water_night = matte_water_day * 0.20;
                vec3 base_w = mix(matte_water_night, matte_water_day, day_t);
                float ndl_w = max(dot(n, light_dir), 0.0);
                float ao_w = mix(0.62, 1.0, clamp(v_ao, 0.0, 1.0));
                float hemi_w = n.y * 0.5 + 0.5;
                vec3 hemi_amb = mix(vec3(0.06, 0.08, 0.14), mix(vec3(0.24, 0.28, 0.34), vec3(0.50, 0.58, 0.72), hemi_w), day_t);
                lit = base_w * (hemi_amb * ao_w + light_col * (ndl_w * shadow * 0.85));
                out_alpha = 1.0;
                sub_t = 0.0;
            }
        }
        if (!is_swe_heat_pixel) {
            // Su üstündeyken alt (-Y) arka yüzlerin depth_write=false nedeniyle üst (+Y) yüzeyi ezmesini engelle.
            if (n.y < -0.5 && !cam_in_water) {
                discard;
            }
            // Su altındayken deniz seviyesi altındaki dikey chunk/LOD su ek yüzlerini (şeffaf perde artefaktını) gizle.
            if (cam_in_water && abs(n.y) < 0.45 && v_world_pos.y <= SEA_LEVEL_Y + max(v_voxel_m * 1.25, 0.25)) {
                discard;
            }
            bool is_waterfall = abs(n.y) < 0.45;
            vec2 wp = v_world_pos.xz;
            vec2 wind_v = scene.wind_params.xy;
            float wind_spd = length(wind_v);
            vec2 wind_dir = (wind_spd > 0.05) ? (wind_v / wind_spd) : vec2(0.92, 0.39);

            if (is_waterfall) {
                // Dikey şelale yüzeyi: hızlı aşağı akan çok katmanlı beyaz köpük şeritleri + üst dudak / alt sıçrama sisi
                float wf_u = (abs(n.x) > 0.5) ? v_world_pos.z : v_world_pos.x;
                float wf_y = v_world_pos.y;
                float wf_sway = sin(wf_y * 0.42 + time * 2.6) * 0.28;

                float st1 = noise2(vec2(wf_u * 1.35 + wf_sway * 0.5, wf_y * 0.26 + time * 4.4));
                float st2 = noise2(vec2(wf_u * 3.20 - wf_sway, wf_y * 0.54 + time * 8.2));
                float st3 = noise2(vec2(wf_u * 7.40 + wf_sway * 0.6, wf_y * 1.18 + time * 12.6));
                float wf_streaks = st1 * 0.44 + st2 * 0.36 + st3 * 0.20;
                float cascade_foam = smoothstep(0.34, 0.78, wf_streaks);

                // Alt havuza çarpma (plunge) ve kenar/üst dudak türbülansı
                // Y <= SEA_LEVEL_Y + 0.12 m düz deniz kenarı ve SWE kutusundaki küçük 6.25 cm basamak yan yüzlerini
                // roaring beyaz şelale şeritleriyle yakıp titretme.
                vec2 wf_swe_uv = (v_world_pos.xz - scene.swe_debug_origin_size.xy) / max(scene.swe_debug_origin_size.z, 0.1);
                bool in_swe_box = scene.swe_debug_origin_size.z > 0.5
                    && wf_swe_uv.x >= 0.0 && wf_swe_uv.x < 1.0
                    && wf_swe_uv.y >= 0.0 && wf_swe_uv.y < 1.0;
                float wf_drop_mask = smoothstep(SEA_LEVEL_Y + 0.12, SEA_LEVEL_Y + 0.45, wf_y);
                float ao_plunge = clamp((0.96 - v_ao) * 2.8, 0.0, 1.0) * wf_drop_mask;
                float sea_plunge = (1.0 - smoothstep(SEA_LEVEL_Y + 0.40, SEA_LEVEL_Y + 3.80, wf_y)) * wf_drop_mask;
                float plunge_turb = noise2(vec2(wf_u * 2.4, wf_y * 1.6 + time * 4.2)) * 0.65
                                  + noise2(vec2(wf_u * 5.2 - time * 0.8, wf_y * 2.8 + time * 6.0)) * 0.35;
                float plunge_mist = clamp(max(ao_plunge * 0.92, sea_plunge * 0.88) * (0.65 + 0.65 * plunge_turb), 0.0, 1.0);
                float lip_froth = smoothstep(0.56, 0.88, st2 * 0.55 + st3 * 0.45) * 0.55 * wf_drop_mask;
                float wf_foam = clamp((cascade_foam * 0.36 + plunge_mist * 0.50 + lip_froth * 0.25) * smoothstep(SEA_LEVEL_Y + 0.08, SEA_LEVEL_Y + 0.40, wf_y), 0.0, 0.72);
                if (in_swe_box) {
                    wf_foam *= 0.30;
                }

                // Akan su yüzeyi için dinamik normal dalgalanması (güneş pırıltısı + Fresnel)
                vec3 wf_tan = (abs(n.x) > 0.5) ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
                float rip_u = (st2 - 0.5) * 0.24 + (st3 - 0.5) * 0.14;
                float rip_v = (st1 - 0.5) * 0.18;
                vec3 wn_wf = normalize(n + wf_tan * rip_u + vec3(0.0, rip_v, 0.0));

                float ndotv_wf = max(dot(wn_wf, view_dir), 0.0);
                float fresnel_wf = 0.04 + 0.96 * pow(1.0 - ndotv_wf, 4.5);
                vec3 refl_wf = sky_gradient(reflect(-view_dir, wn_wf), light_dir) * mix(0.45, 0.88, day_t);

                vec3 wf_core = mix(vec3(0.008, 0.040, 0.060), vec3(0.032, 0.310, 0.445), day_t);
                vec3 wf_foam_col = mix(vec3(0.16, 0.22, 0.34), vec3(0.92, 0.97, 0.99), day_t);
                float wf_light = 0.46 + 0.54 * shadow * (0.45 + 0.55 * max(dot(wn_wf, light_dir), 0.0));

                // Arkadan güneş alan şelale sis/köpük parıltısı (SSS)
                float wf_sss = pow(max(dot(-view_dir, light_dir), 0.0), 3.0) * shadow * active_int;
                vec3 wf_glow = mix(vec3(0.03, 0.11, 0.16), vec3(0.40, 0.82, 0.90), day_t) * wf_sss * (0.20 + 0.35 * plunge_mist);

                vec3 h_wf_raw = light_dir + view_dir;
                float h_wf_len = length(h_wf_raw);
                vec3 half_wf = (h_wf_len > 1e-5) ? (h_wf_raw / h_wf_len) : wn_wf;
                float wf_spec = pow(max(dot(wn_wf, half_wf), 0.0), 140.0) * active_int * shadow * 0.95;

                vec3 wf_lit = mix(wf_core, refl_wf, fresnel_wf * 0.38) * wf_light;
                wf_lit = mix(wf_lit, wf_foam_col * (0.58 + 0.42 * shadow), wf_foam * 0.58);
                wf_lit += light_col * wf_spec * (1.0 - wf_foam * 0.55) + wf_glow;

                lit = wf_lit;
                out_alpha = clamp(0.54 + wf_foam * 0.28, 0.54, 0.86);
            } else {
                // Yatay su yüzeyi: okyanus / göl + yükseltilmiş akan nehirler (> SEA_LEVEL_Y + 0.5 m)
                float river_t = smoothstep(SEA_LEVEL_Y + 0.5, SEA_LEVEL_Y + 1.5, v_world_pos.y);
                float planar_plane_w = 1.0 - smoothstep(0.65, 1.85, abs(v_world_pos.y - SEA_LEVEL_Y));
                float high_swe_t = 1.0 - planar_plane_w;
                float weather_overcast = clamp(max(scene.weather_params.x, scene.weather_params.y * 0.85), 0.0, 1.0);

                // 10-Oktavlı Yönlü Üstel-Sırtlı Okyanus Dalga Spektrumu (radyal bükülme/çiçek artefaktı yok, Nyquist band-limited)
                float wave_amp = clamp(0.65 + wind_spd * 0.08, 0.65, 1.35);
                float px_foot = clamp(length(fwidth(wp)), 0.005, 20.0);
                float aa_fx = 1.0 - smoothstep(0.10, 0.55, px_foot);
                float dist_norm_damp = 1.0 - smoothstep(90.0, 460.0, dist) * 0.34;
                vec2 w_drift = wind_dir * (time * (0.34 + wind_spd * 0.12));
                float wind_ang = atan(wind_dir.y, wind_dir.x);
                const float ANG_OFF[10] = float[10](0.08, -0.34, 0.56, -0.78, 0.24, -0.52, 0.94, -1.12, 0.41, -0.19);
                vec2 w6_grad = vec2(0.0);
                float wave_h_sum = 0.0;
                vec2 p_wave = wp;
                float freq = 0.28;
                float amp = 0.22;
                float spd = 1.05;
                for (int wi = 0; wi < 10; ++wi) {
                    float nyq = 1.0 - smoothstep(0.65, 2.10, px_foot * freq);
                    if (nyq > 0.001) {
                        float ang = wind_ang + ANG_OFF[wi];
                        vec2 dir = vec2(cos(ang), sin(ang));
                        float phase = dot(p_wave, dir) * freq + time * spd + float(wi) * 1.73205;
                        float s = sin(phase);
                        float c = cos(phase);
                        float w = exp(s - 1.0);
                        float dw = w * c;
                        wave_h_sum += (w - 0.368) * amp * nyq;
                        w6_grad += dir * (dw * amp * wave_amp * freq * nyq);
                        p_wave += dir * (-dw * amp * 0.36 * nyq);
                    }
                    freq *= 1.24;
                    amp *= 0.80;
                    spd *= 1.07;
                }
                w6_grad *= 0.85;
                float w1 = wave_h_sum * 0.4;
                float w2 = wave_h_sum * 0.2;

                // Yükseltilmiş akan nehirler için hafif organik akıntı dokusu
                vec2 river_grad = vec2(0.0);
                if (river_t > 0.001 && dist < 155.0) {
                    float flow_ang = noise2(wp * 0.012) * 6.2831853;
                    vec2 flow_dir = normalize(mix(wind_dir, vec2(cos(flow_ang), sin(flow_ang)), 0.75));
                    vec2 flow_perp = vec2(-flow_dir.y, flow_dir.x);
                    vec2 f_uv = vec2(dot(wp, flow_dir), dot(wp, flow_perp));
                    float r_rip2 = (noise2(vec2(f_uv.x * 1.4 - time * 2.2, f_uv.y * 3.2)) - 0.5) * 0.024;
                    river_grad = flow_perp * r_rip2 * river_t;
                }

                float rain_i = scene.weather_params.x;
                vec2 ripple_grad = vec2(0.0);
                float ripple_foam = 0.0;
                if (rain_i > 0.02 && dist < 85.0) {
                    float fade_r = 1.0 - smoothstep(35.0, 85.0, dist);
                    for (int ri = 0; ri < 2; ri++) {
                        float sc = (ri == 0) ? 1.85 : 3.2;
                        vec2 rp = wp * sc + vec2(float(ri) * 13.7, float(ri) * 7.3);
                        vec2 cell = floor(rp);
                        vec2 f = fract(rp) - 0.5;
                        float rnd = hash21(cell);
                        float t_drop = fract(time * (1.6 + rnd * 0.9) + rnd * 6.28);
                        vec2 center = (vec2(hash21(cell + 19.3), hash21(cell + 47.1)) - 0.5) * 0.55;
                        vec2 d = f - center;
                        float r_len = length(d);
                        float ring = sin((r_len - t_drop * 0.45) * 42.0) * exp(-r_len * 7.0) * (1.0 - t_drop);
                        vec2 dir2 = r_len > 0.001 ? (d / r_len) : vec2(0.0);
                        ripple_grad += dir2 * ring * 0.095 * rain_i * fade_r;
                        ripple_foam += max(ring, 0.0) * rain_i * fade_r * 0.18;
                    }
                }

                vec2 w_grad = w6_grad * dist_norm_damp + (river_grad + ripple_grad) * aa_fx;
                vec3 wn = normalize(vec3(w_grad.x, 1.0, w_grad.y));
                vec3 wn_spec = wn;
                n = wn;

                // Schlick Fresnel (su F0 = 0.02): dik bakışta berrak kum/kostik, orta-eğik açıda güçlü yansıma
                float ndotv = max(dot(wn, view_dir), 0.0);
                float fresnel = 0.02 + 0.98 * pow(1.0 - ndotv, 4.8);
                float refl_curve = clamp(fresnel * 1.05 + 0.035, 0.04, 0.86);
                vec3 refl_dir = reflect(-view_dir, wn);
                // Sarı fog_day / Mie parlamasından arındırılmış berrak safir-mavi gökyüzü yansıması + güneş tarafında sıcak altın geçiş
                float r_up = clamp(refl_dir.y, 0.0, 1.0);
                vec3 sky_h_day = mix(vec3(0.36, 0.50, 0.62), vec3(0.40, 0.54, 0.66), style_t);
                float desert_w = clamp(scene.ghost_box_meta.w, 0.0, 1.0);
                sky_h_day = mix(sky_h_day, vec3(0.42, 0.54, 0.62), desert_w * 0.42);
                vec3 sky_z_day = mix(vec3(0.10, 0.22, 0.34), vec3(0.12, 0.25, 0.38), style_t);
                sky_z_day = mix(sky_z_day, vec3(0.08, 0.22, 0.36), desert_w * 0.55);
                vec3 sky_refl_day = mix(sky_h_day, sky_z_day, pow(r_up, 0.55));
                float sun_r_glow = pow(max(dot(refl_dir, light_dir), 0.0), 6.0) * (1.0 - r_up * 0.7);
                sky_refl_day += mix(vec3(1.0, 0.82, 0.54), vec3(1.0, 0.58, 0.30), sunset_t) * sun_r_glow * 0.42 * active_int;
                vec3 sky_refl_night = mix(vec3(0.02, 0.04, 0.09), vec3(0.008, 0.015, 0.040), pow(r_up, 0.6));
                vec3 refl_col = mix(sky_refl_night, sky_refl_day, day_t) * mix(0.65, 0.96, day_t);

                // Gökyüzündeki bulut katmanı (volumetric_clouds.frag) ile uyumlu, sakin ve kaynamayan su yansıması
                vec3 wn_cloud = normalize(vec3(wn.x * 0.34, 1.0, wn.z * 0.34));
                vec3 refl_dir_cloud = reflect(-view_dir, wn_cloud);
                if (refl_dir_cloud.y > 0.02 && scene.cloud_params.x > 0.5 && dist < 520.0) {
                    float r_mid_y = max(0.5 * (scene.cloud_params.y + scene.cloud_params.z), v_world_pos.y + 80.0);
                    float t_rc = clamp(max(r_mid_y - v_world_pos.y, 120.0) / max(refl_dir_cloud.y, 0.14), 120.0, 2600.0);
                    const vec2 r_wind = vec2(22.0, 10.0);
                    vec2 r_xz = v_world_pos.xz + refl_dir_cloud.xz * t_rc + r_wind * time;
                    vec2 rw = vec2(
                        noise2(r_xz * 0.00095 + vec2(5.2, -3.7)) - 0.5,
                        noise2(r_xz * 0.00095 + vec2(-8.1, 6.4)) - 0.5
                    ) * 110.0;
                    vec2 rp_c = r_xz + rw;
                    float r_macro = noise2(rp_c * 0.00078 + vec2(3.1, -7.4)) * 0.56
                                  + noise2(rp_c * 0.00185 + vec2(17.3, -9.1)) * 0.28
                                  + noise2(rp_c * 0.00460 + vec2(-5.4, 23.7)) * 0.16;
                    float r_overcast = clamp(max(scene.weather_params.x, scene.weather_params.y * 0.85), 0.0, 1.0);
                    float r_cov = clamp(scene.cloud_params.w + r_overcast * 0.16, 0.05, 0.96);
                    float r_th = (1.0 - r_cov * 0.82) - r_overcast * 0.12;
                    float r_cl = smoothstep(r_th - 0.08, r_th + 0.28, r_macro) * smoothstep(0.02, 0.18, refl_dir_cloud.y);
                    vec3 r_cl_col = mix(vec3(0.03, 0.04, 0.09), mix(vec3(0.95, 0.88, 0.78), vec3(1.0, 0.62, 0.36), sunset_t), day_t);
                    r_cl_col = mix(r_cl_col, vec3(0.32, 0.36, 0.44) * mix(0.12, 1.0, day_t), r_overcast * 0.60)
                             + vec3(0.55, 0.72, 1.0) * scene.wind_params.w * 0.55;
                    refl_col = mix(refl_col, r_cl_col, r_cl * mix(0.50, 0.72, r_overcast));
                }

                // Gece: gümüş-mavi ay yolu + yansıyan aurora tonu (gündüz suyu etkilenmez)
                float water_night = smoothstep(0.02, -0.20, sun_dir.y) * (1.0 - clamp(max(scene.weather_params.x, scene.weather_params.y * 0.85), 0.0, 1.0) * 0.9);
                if (water_night > 0.005) {
                    vec3 moon_ref = -sun_dir;
                    float m_rd = max(dot(refl_dir, moon_ref), 0.0);
                    float moon_up = smoothstep(-0.02, 0.10, moon_ref.y);
                    float moon_path = (pow(m_rd, 900.0) * 3.0 + pow(m_rd, 120.0) * 0.55 + pow(m_rd, 14.0) * 0.05) * moon_up;
                    refl_col += vec3(0.62, 0.78, 1.0) * moon_path * water_night * shadow * 0.6;
                    if (refl_dir.y > 0.04) {
                        refl_col += aurora_ribbon(refl_dir, time) * water_night * 0.85;
                    }
                }

                // Gerçek sahne derinliği (depth_tex) ve kıyı sönüm maskesi (refl_perturb / glint / foam için ortak)
                float ray_depth = 24.0;
                float vert_depth = 18.0;
                vec3 underwater_bg = vec3(0.0);
    #if WATER_PASS == 1
                vec2 screen_uv = clamp(gl_FragCoord.xy / max(vec2(textureSize(depth_tex, 0)), vec2(1.0)), vec2(0.001), vec2(0.999));
                float raw_scene_z = texture(depth_tex, screen_uv).r;
                if (raw_scene_z < 0.9999995) {
                    vec4 clip_s = vec4(screen_uv * 2.0 - 1.0, raw_scene_z, 1.0);
                    vec4 world_s = scene.inv_view_proj * clip_s;
                    vec3 scene_rel = world_s.xyz / max(abs(world_s.w), 1e-5) * sign(world_s.w);
                    float far_d_t = smoothstep(540.0, 960.0, dist);
                    ray_depth = mix(clamp(length(scene_rel) - dist, 0.0, 48.0), 24.0, far_d_t);
                    vert_depth = mix(clamp(v_rel_pos.y - scene_rel.y, 0.0, 36.0), 18.0, far_d_t);
                }
                float shore_stab = smoothstep(0.04, 0.55, vert_depth);
                // 1) Düzlemsel Y = SEA_LEVEL_Y su yansıması (zoom ve aşağı bakışta bile ekran dışındaki tüm ağaç/dağları yansıtır!)
                // 240 m üstünde planar pass kapatıldığı için donmuş/hayalet izi önlemek adına 195..232 m arasında yumuşakça sıfırlanır.
                float planar_alt_fade = 1.0 - smoothstep(195.0, 232.0, cam_pos.y);
                if (cam_pos.y > SEA_LEVEL_Y + 0.02 && planar_plane_w > 0.01 && planar_alt_fade > 0.001) {
                    float refl_perturb = (0.030 * shore_stab) / (1.0 + dist * 0.008);
                    vec2 p_uv = clamp(screen_uv + wn.xz * refl_perturb, vec2(0.002), vec2(0.998));
                    vec4 pr = texture(planar_refl_tex, p_uv);
                    float pr_w = smoothstep(0.04, 0.16, pr.a) * clamp(pr.a, 0.0, 1.0);
                    vec3 pr_rgb = max(pr.rgb / max(pr.a, 0.08), vec3(0.0));
                    pr_rgb = pr_rgb / (1.0 + pr_rgb * 0.10);
                    refl_col = mix(refl_col, pr_rgb, pr_w * planar_plane_w * planar_alt_fade * 0.96);
                }
                // 2) Yüksek dağ gölleri (Y != 64 m) için hafif ekran-uzayı su yansıması (SSR) yedeği (5 adım + 2 ikili arama)
                if (planar_plane_w < 0.5 && cam_pos.y > v_world_pos.y - 0.1 && dist < 160.0 && refl_curve > 0.08) {
                    vec3 wn_ssr = normalize(vec3(wn.x * 0.30, max(wn.y, 0.90), wn.z * 0.30));
                    vec3 r_ssr = reflect(-view_dir, wn_ssr);
                    if (r_ssr.y > -0.06) {
                        float ssr_jit = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
                        vec3 p_start = v_rel_pos + vec3(0.0, 0.08, 0.0);
                        float t_prev = 0.0;
                        float t_cur = 0.85 * (0.4 + 0.6 * ssr_jit);
                        bool ssr_hit = false;
                        vec2 hit_uv = vec2(0.0);
                        for (int si = 0; si < 5; ++si) {
                            vec3 p_s = p_start + r_ssr * t_cur;
                            vec4 clip_r = scene.view_proj * vec4(p_s, 1.0);
                            if (clip_r.w <= 0.05) {
                                break;
                            }
                            vec2 suv = (clip_r.xy / clip_r.w) * 0.5 + 0.5;
                            float rz = clip_r.z / clip_r.w;
                            if (suv.x <= 0.002 || suv.x >= 0.998 || suv.y <= 0.002 || suv.y >= 0.998 || rz <= 0.0 || rz >= 1.0) {
                                break;
                            }
                            float sz = texture(depth_tex, suv).r;
                            if (sz < 0.9999995 && rz > sz) {
                                vec4 ws_r = scene.inv_view_proj * vec4(suv * 2.0 - 1.0, sz, 1.0);
                                vec3 h_rel = ws_r.xyz / max(abs(ws_r.w), 1e-5) * sign(ws_r.w);
                                float step_span = max(t_cur - t_prev, 0.5);
                                float ray_d = length(p_s);
                                float hit_d = length(h_rel);
                                float thick = ray_d - hit_d;
                                if (thick >= -0.35 && thick < max(3.5, step_span * 2.4) && h_rel.y > v_rel_pos.y - 0.25) {
                                    // 2 adımlı ikili arama (binary refinement)
                                    float lo = t_prev;
                                    float hi = t_cur;
                                    hit_uv = suv;
                                    for (int bi = 0; bi < 2; ++bi) {
                                        float mid = 0.5 * (lo + hi);
                                        vec4 cm = scene.view_proj * vec4(p_start + r_ssr * mid, 1.0);
                                        vec2 muv = (cm.xy / max(cm.w, 1e-4)) * 0.5 + 0.5;
                                        float mz = cm.z / max(cm.w, 1e-4);
                                        float msz = texture(depth_tex, clamp(muv, vec2(0.002), vec2(0.998))).r;
                                        if (msz < 0.9999995 && mz > msz) {
                                            hi = mid;
                                            hit_uv = clamp(muv, vec2(0.002), vec2(0.998));
                                        } else {
                                            lo = mid;
                                        }
                                    }
                                    ssr_hit = true;
                                    break;
                                }
                            }
                            t_prev = t_cur;
                            t_cur += 1.45 * pow(1.65, float(si));
                        }
                        if (ssr_hit) {
                            vec3 ssr_col = max(texture(scene_color_tex, hit_uv).rgb, vec3(0.0));
                            float edge_x = smoothstep(0.0, 0.08, min(hit_uv.x, 1.0 - hit_uv.x));
                            float edge_y = smoothstep(0.0, 0.14, min(hit_uv.y, 1.0 - hit_uv.y));
                            float dist_f = 1.0 - smoothstep(100.0, 160.0, dist);
                            float ssr_w = edge_x * edge_y * dist_f * 0.85;
                            refl_col = mix(refl_col, ssr_col, ssr_w);
                        }
                    }
                }
    #endif

                // Keskin gümüş-altın sıvı güneş hilalleri (gerçekçi analitik dalga sırtları!)
                float r_dist = smoothstep(20.0, 160.0, dist);
                float r_tight = mix(0.015, 0.036, r_dist);
                float r_micro = mix(0.055, 0.125, r_dist);
                vec3 wn_glint = normalize(vec3(wn_spec.x * mix(1.0, 1.45, desert_w), wn_spec.y, wn_spec.z * mix(1.0, 1.45, desert_w)));
                float sun_glint_tight = ggx_spec(wn_glint, view_dir, light_dir, r_tight, 0.02) * active_int * shadow * mix(1.55, 4.2, desert_w);
                float sun_glint_micro = ggx_spec(wn_glint, view_dir, light_dir, r_micro, 0.02) * active_int * shadow * mix(0.18, 0.72, desert_w);
                vec3 sun_glint_col = mix(light_col, vec3(1.0, 0.96, 0.86), 0.72);
                vec3 sun_glint_rgb = max(sun_glint_col * (sun_glint_tight + sun_glint_micro), vec3(0.0));
                sun_glint_rgb = sun_glint_rgb / (1.0 + sun_glint_rgb * 0.12);
                float iso_w = clamp(scene.ghost_box_meta.z, 0.0, 1.0);
                sun_glint_rgb *= (1.0 - iso_w);

    #if WATER_PASS == 1
                // Kırılmış UV ile su altı sahne rengini oku (analitik dalgalarla yumuşakça kıvrılan su altı basamakları!)
                float refr_strength = 0.026 * dist_norm_damp * smoothstep(0.35, 2.6, min(ray_depth, vert_depth * 1.4)) / (1.0 + dist * 0.035);
                vec2 refr_uv = clamp(screen_uv + wn.xz * refr_strength, vec2(0.002), vec2(0.998));
                float raw_refr_z = texture(depth_tex, refr_uv).r;
                float refr_valid = smoothstep(0.0, 2.5e-5, raw_refr_z - gl_FragCoord.z);
                vec2 valid_uv = mix(screen_uv, refr_uv, refr_valid * smoothstep(0.001, 0.006, refr_strength));
                underwater_bg = texture(scene_color_tex, valid_uv).rgb;
    #else
                float shore_stab = smoothstep(0.04, 0.55, vert_depth);
    #endif

                // Kıyıya yakınlık: gerçek derinlik + organik kıyı gürültüsü (tüm LOD'larda tutarlı!)
                float coast_n = noise2(wp * 0.52) * 0.62 + noise2(wp * 1.85) * 0.38;
                float shallow_far = mix(8.5, 3.6, desert_w);
                float shallow_band = 1.0 - smoothstep(0.25, shallow_far, vert_depth + (coast_n - 0.5) * 0.85);
                float shoal_macro = noise2(wp * 0.008) * 0.65 + noise2(wp * 0.025) * 0.35;

                // Fiziksel Beer-Lambert soğurma: sığda cam gibi kum -> canlı turkuaz -> derinde zengin safir-lacivert
                float eff_ray_depth = mix(vert_depth, ray_depth, 0.15);
                vec3 beer_k_sea = mix(vec3(0.48, 0.17, 0.14), vec3(0.62, 0.20, 0.16), desert_w);
                vec3 beer_k = mix(beer_k_sea, vec3(2.40, 0.72, 0.45), high_swe_t);
                vec3 beer_t = exp(-eff_ray_depth * beer_k);
                float deep_opacity = smoothstep(3.8, 8.5, vert_depth) * 0.78 * (1.0 - high_swe_t);
                beer_t *= (1.0 - deep_opacity);
                float mid_weight = exp(-vert_depth * mix(0.18, 0.34, desert_w));
                float shallow_weight = clamp(max(shallow_band, river_t * 0.45), 0.0, 1.0);

                vec3 sea_shallow_col = mix(vec3(0.012, 0.048, 0.072), vec3(0.055, 0.320, 0.295), day_t);
                sea_shallow_col = mix(sea_shallow_col, mix(vec3(0.014, 0.058, 0.068), vec3(0.045, 0.28, 0.30), day_t), desert_w);
                vec3 swe_shallow_col = mix(vec3(0.010, 0.040, 0.062), vec3(0.055, 0.340, 0.420), day_t);
                vec3 shallow_col = mix(sea_shallow_col, swe_shallow_col, high_swe_t);
                vec3 mid_col = mix(vec3(0.006, 0.028, 0.065), vec3(0.018, 0.105, 0.125), day_t);
                mid_col = mix(mid_col, mix(vec3(0.008, 0.036, 0.056), vec3(0.014, 0.135, 0.205), day_t), desert_w);
                vec3 deep_col = mix(vec3(0.003, 0.014, 0.038), vec3(0.008, 0.042, 0.062), day_t);
                deep_col = mix(deep_col, mix(vec3(0.004, 0.020, 0.038), vec3(0.006, 0.055, 0.115), day_t), desert_w);
                vec3 water_col = mix(deep_col, mid_col, clamp(mid_weight + shoal_macro * 0.14, 0.0, 1.0));
                water_col = mix(water_col, shallow_col, clamp(shallow_band * 0.90, 0.0, 1.0));
                float wave_shade = clamp(0.88 + wave_h_sum * 0.28 * dist_norm_damp, 0.78, 1.12);
                vec3 water_body = water_col * (0.48 + 0.52 * shadow) * wave_shade;
                // Yüksekteki 6.25 cm sığ suda gökyüzü tint'ini gün batımı ve kapalı havayla uyumlu tut.
                vec3 swe_sky_tint = mix(vec3(0.16, 0.52, 0.84), vec3(0.72, 0.50, 0.38), sunset_t * 0.65);
                swe_sky_tint = mix(swe_sky_tint, vec3(0.32, 0.40, 0.48), weather_overcast * 0.60);
                refl_col = mix(refl_col, mix(refl_col, swe_sky_tint * mix(0.12, 0.95, day_t), 0.38), high_swe_t);

                // Dalga tepelerinden arkadan süzülen serin buzul-yeşim subsurface scattering (SSS)
                float wave_crest_h = clamp((w1 + w2) * 14.0 * dist_norm_damp + 0.5, 0.0, 1.0);
                float sss_back = pow(max(dot(-view_dir, light_dir), 0.0), 3.2);
                float sss_graz = pow(1.0 - ndotv, 2.2);
                float sss_amt = (sss_back * 0.72 + sss_graz * 0.28) * wave_crest_h * shadow * active_int;
                vec3 water_sss = mix(
                    vec3(0.012, 0.09, 0.12),
                    mix(vec3(0.045, 0.28, 0.34), vec3(0.055, 0.34, 0.30), style_t),
                    day_t
                ) * sss_amt * (0.38 + 0.28 * shallow_weight);
                water_body += water_sss;

                // Kırılmış su altı görüntüsü ile su gövdesinin sade, berrak Beer-Lambert birleşimi (HDR soft-clamp ile flicker önlenir)
                float uw_max = max(underwater_bg.r, max(underwater_bg.g, underwater_bg.b));
                if (uw_max > 1.4) {
                    underwater_bg *= (1.4 + (uw_max - 1.4) / (1.0 + (uw_max - 1.4))) / uw_max;
                }
                refl_col = max(refl_col, vec3(0.0));
                refl_col = refl_col / (1.0 + refl_col * 0.10);
                vec3 refr_lit = underwater_bg * beer_t + water_body * (1.0 - beer_t);
                float shallow_tint = smoothstep(0.35, 2.20, vert_depth) * 0.07 * (1.0 - high_swe_t * 0.5);
                refr_lit = mix(refr_lit, water_body, shallow_tint);

                float wind_gust = smoothstep(6.5, 11.5, wind_spd);
                float crest = smoothstep(
                    0.76,
                    0.94,
                    noise2(wp * 0.85 - w_drift * 0.75) * 0.6 + noise2(wp * 2.4 - w_drift * 1.1) * 0.4
                );
                float crest_h_mask = smoothstep(0.08, 0.26, wave_h_sum);
                float whitecap = crest * crest_h_mask * (0.28 + 0.72 * wind_gust) * (1.0 - smoothstep(100.0, 260.0, dist)) * 0.26;
                // Kıyı beyaz köpüğü kaldırıldı (kullanıcı isteği: temiz su-kum sınırı)
                float foam_mask = clamp(ripple_foam * 0.35 + whitecap, 0.0, 1.0);
                // Yüksekteki sığ (0.0625 m) suda sütlü kıyı köpüğü yıkamasını bastır; deniz kıyısı değişmez.
                foam_mask *= mix(1.0, smoothstep(0.18, 0.45, vert_depth), high_swe_t);
                vec3 foam_col = mix(vec3(0.20, 0.27, 0.36), vec3(0.94, 0.97, 1.00), day_t) * (0.64 + 0.36 * shadow);

                // Kıyının tam ucunda yumuşak Fresnel sönümü -> taş/kum ile su arasında pürüzsüz geçiş
                float edge_fade = mix(
                    smoothstep(0.0, 0.22, vert_depth),
                    max(0.32, smoothstep(0.0, 0.25, vert_depth)),
                    high_swe_t
                );
                float shallow_refl = mix(0.35, 1.0, smoothstep(0.4, 3.5, vert_depth));
                vec3 surf_lit = mix(refr_lit, refl_col, clamp(refl_curve * edge_fade * shallow_refl, 0.0, 0.86));
                surf_lit += sun_glint_rgb * edge_fade * shore_stab;
                surf_lit = mix(surf_lit, foam_col, foam_mask * 0.85);
                float oasis_water_mist = desert_w * day_t * smoothstep(140.0, 420.0, dist)
                    * (0.65 + 0.35 * shallow_band)
                    * (0.4 + 0.6 * noise2(wp * 0.016 + w_drift * 0.08)) * 0.05;
                surf_lit = mix(surf_lit, vec3(0.94, 0.86, 0.72), oasis_water_mist);

                float surf_alpha = 1.0;

                float water_surf_y = v_world_pos.y;
                float sub_t_water = cam_in_water
                    ? ((cam_pos.y <= 64.5)
                        ? smoothstep(64.25, 63.35, cam_pos.y)
                        : smoothstep(water_surf_y + 0.25, water_surf_y - 0.15, cam_pos.y))
                    : 0.0;
                sub_t = sub_t_water;
                if (sub_t_water > 0.001) {
                    // Su altından yukarı bakış: dalgalı parlak Snell Penceresi + canlı güneş kırılması + doğal TIR halkası
                    float up_cos = max(dot(-wn, view_dir), 0.0);
                    float snell_win = smoothstep(0.24, 0.70, up_cos);
                    float uw_wave_glint = pow(clamp(1.0 - abs((w1 * 26.0 + w2 * 34.0)), 0.0, 1.0), 2.4);
                    vec3 tir_col = mix(
                        vec3(0.004, 0.022, 0.038),
                        mix(vec3(0.014, 0.165, 0.205), vec3(0.028, 0.265, 0.440), style_t),
                        day_t
                    );
                    tir_col += mix(vec3(0.004, 0.02, 0.03), vec3(0.04, 0.24, 0.28), day_t) * uw_wave_glint * 0.45;
                    vec3 sky_up = sky_gradient(-view_dir + wn * 0.22, light_dir) * mix(0.60, 1.08, day_t) * vec3(0.76, 1.02, 1.05);
                    sky_up += mix(vec3(0.02, 0.06, 0.08), vec3(0.22, 0.52, 0.56), day_t) * uw_wave_glint * snell_win * 0.55;
                    float uw_sun_cos = max(dot(-view_dir + wn * 0.14, light_dir), 0.0);
                    float uw_sun_disc = (pow(uw_sun_cos, 24.0) * 1.15 + pow(uw_sun_cos, 8.0) * 0.28) * active_int * snell_win;
                    sky_up += light_col * uw_sun_disc;
                    vec3 snell_lit = mix(tir_col, sky_up, snell_win);
                    float snell_alpha = mix(0.68, 0.28, snell_win);
                    // Snell penceresi ve tavan kenarında voxel_mesh.frag sub_t sisiyle çifte karartmayı engelle.
                    sub_t = sub_t_water * (1.0 - snell_win * 0.85) * 0.30;
                    lit = mix(surf_lit, snell_lit, sub_t_water);
                    out_alpha = mix(surf_alpha, snell_alpha, sub_t_water);
                } else {
                    lit = surf_lit;
                    out_alpha = surf_alpha;
                }
            }
        }
