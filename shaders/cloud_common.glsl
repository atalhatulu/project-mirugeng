// Ortak bulut kapsama/makro deseni: görünür hacimsel bulutlar (volumetric_clouds.frag),
// zemin gölgeleri (voxel_common.glsl, flora.frag), su/ayna yansımaları aynı deseni kullanır.
#ifndef MIRUGENG_CLOUD_COMMON_GLSL
#define MIRUGENG_CLOUD_COMMON_GLSL

float cc_hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float cc_noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = cc_hash21(i);
    float b = cc_hash21(i + vec2(1.0, 0.0));
    float c = cc_hash21(i + vec2(0.0, 1.0));
    float d = cc_hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Çok ölçekli prosedürel bulut haritası: dev kıtasal kümülüs kütleleri + orta ve küçük parçalar
float cloud_macro_2d(vec2 xz) {
    vec2 w = vec2(
        cc_noise2(xz * 0.00125 + vec2(5.2, -3.7)) - 0.5,
        cc_noise2(xz * 0.00125 + vec2(-8.1, 6.4)) - 0.5
    ) * 240.0;
    vec2 p = xz + w;
    float giant = cc_noise2(p * 0.00088 + vec2(3.1, -7.4));
    float med   = cc_noise2(p * 0.00255 + vec2(17.3, -9.1));
    float small = cc_noise2(p * 0.00640 + vec2(-5.4, 23.7));
    float billow = 1.0 - abs(cc_noise2(p * 0.00420 - vec2(11.2, 4.8)) * 2.0 - 1.0);
    return giant * 0.34 + med * 0.34 + small * 0.18 + billow * 0.14;
}

float cloud_effective_coverage(float coverage, float overcast) {
    return clamp(coverage + overcast * 0.16, 0.05, 0.96);
}

float cloud_island_mask(float macro, float coverage, float overcast) {
    float eff_cov = cloud_effective_coverage(coverage, overcast);
    float threshold = 1.0 - eff_cov * 0.66;
    return smoothstep(threshold - 0.12, threshold + 0.24, macro);
}

// Verilen dünya XZ kapsama/kapsanma oranı; 0 = açık gökyüzü, 1 = tam bulut kütlesi.
float cloud_macro_cover(vec2 xz, float coverage, float overcast) {
    return cloud_island_mask(cloud_macro_2d(xz), coverage, overcast);
}

#endif
