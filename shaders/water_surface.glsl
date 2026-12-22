// Su yüzeyi ve şelale gölgelendirme bloğu (voxel_mesh.frag WATER_PASS=1 tarafından eklenir)
        bool is_waterfall = abs(n.y) < 0.45;
        // Geçici net mat mavi su (fizik testi için şeffaflık/yansıma/köpük kapalı; sonra materyal/shader ayarlanacak)
        vec3 matte_water_day = is_waterfall ? vec3(0.055, 0.24, 0.56) : vec3(0.075, 0.32, 0.68);
        vec3 matte_water_night = vec3(0.012, 0.045, 0.11);
        vec3 base_w = mix(matte_water_night, matte_water_day, day_t);
        float ndl_w = max(dot(n, light_dir), 0.0);
        float ao_w = mix(0.62, 1.0, clamp(v_ao, 0.0, 1.0));
        float hemi_w = n.y * 0.5 + 0.5;
        vec3 hemi_amb = mix(vec3(0.06, 0.08, 0.14), mix(vec3(0.24, 0.28, 0.34), vec3(0.50, 0.58, 0.72), hemi_w), day_t);
        lit = base_w * (hemi_amb * ao_w + light_col * (ndl_w * shadow * 0.85));
        out_alpha = 1.0;
        sub_t = 0.0;
