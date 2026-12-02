# Aşama 4: Frustum-Kaydırmalı 128 m Streaming Penceresi ve 550 m Uzak Ufuk

![Aşama 4 Geniş Açı Uzak Ufuk Görüntüsü](../images/stage_04_far_horizon.png)

## Eklenenler

- **Frustum-Kaydırmalı + Büyütülmüş 10 cm Pencere ([streaming.rs](../../crates/mirugeng_voxel/src/streaming.rs)):**
  - Aktif 10 cm micro-voxel penceresi `96x20x96` brick'ten **`160x20x160` brick'e** (`128.0 m x 16.0 m x 128.0 m`, `20x20 = 400` chunk) çıkarıldı; paralel başlangıç üretimi ~270 ms, havuz kapasitesi `360.000` brick (`175.8 MB` VRAM).
  - Aktif pencere kameranın baktığı yatay yöne doğru `+28 m` öne kaydırılır; böylece kamera arkasında yalnızca ani dönüşler için güvenlik tamponu bırakılırken öne doğru ~92 m saf 10 cm micro-voxel görüş mesafesi elde edilir.
  - Arka plan chunk kuyruğu kamera önündeki ve yakın chunk'lara öncelik verir (`score = dist - facing * 45.0`).
- **550 m Uzak Ufuk Arazi Raymarcher'ı ([raymarch.comp](../../shaders/raymarch.comp)):**
  - 10 cm brickmap penceresinin dışına çıkan ışınlar için GPU üzerinde aynı FBM arazi yüksekliği fonksiyonuyla `550 m` mesafeye kadar kesintisiz uzak arazi (`trace_far_terrain`) + 4 adımlı ikili arama + atmosferik sis harmanı eklendi (sıfır ek VRAM).
- **HUD Güncellemesi ([main.rs](../../crates/mirugeng_app/src/main.rs)):**
  - `CHUNKS: 400  Q:0  WIN: 128M + 550M FAR` ve aktif havuz doluluğu canlı gösteriliyor.

## Doğrulama ve Performans Notu
- `cargo test -p mirugeng_voxel -p mirugeng_render`: 8/8 test geçti.
- RX 5500 XT üzerinde 1280x720 geniş açı çekiminde `400/400` chunk, `135.4 MB` aktif VRAM, ~`50 FPS (20 ms)`. (Bir sonraki optimizasyon adımında 8x8x8 brick doluluk bitmask'i + daha hafif uzak FBM ile 150+ FPS hedefleniyor.)
