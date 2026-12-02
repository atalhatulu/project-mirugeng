# Project Mirugeng

`project-mirugeng`, Rust ve Vulkan 1.3 (`ash` + `gpu-allocator` + `winit`) tabanlı, **GPU odaklı micro-voxel** (brickmap + compute shader raytracing/raymarching) oyun motoru ve oyun projesidir.

`project-rugeng` genel amaçlı 2B/3B motorundan yalnızca micro-voxel mimarisine uygun çekirdek katmanlar seçilerek temiz bir başlangıç olarak ayrılmıştır.

## Mimari ve Paket Yapısı

- `crates/mirugeng_core`: Temel bellek yapıları (`arena`, `sparse_set`), girdi (`input`), 3B dönüşüm (`transform_3d`), kayıt/durum ve çekirdek tipler (`rugeng_core` üzerinden taşındı).
- `crates/mirugeng_scheduler`: Çok iş parçacıklı iş havuzu ve DAG zamanlayıcı (`rugeng_scheduler` üzerinden taşındı). Arka planda prosedürel arazi ve brick streaming üretimi için kullanılır.
- `crates/mirugeng_render`: Yalnızca Vulkan 1.3 donanım katmanı (`context.rs` — Dynamic Rendering, Synchronization2, swapchain, `gpu-allocator`) ve 3B kamera/ışık yapıları (`camera_3d.rs`). Klasik 2B/3B mesh, glTF, iskelet animasyonu ve gölge haritası katmanları bilinçli olarak dışarıda bırakılmıştır.
- `crates/mirugeng_voxel`: Micro-voxel veri yapıları (8x8x8 `VoxelBrick`, iki seviyeli brickmap, VRAM brick havuzu ve streaming).
- `crates/mirugeng_app`: Çalıştırılabilir ana uygulama giriş noktası.
- `shaders/`: Compute shader (DDA raymarching, ışıklandırma, TAA) kaynak dizini.

## Geliştirme Yol Haritası

1. **Aşama 1 — Çekirdek Raymarcher:** `mirugeng_render` üzerine compute shader hattı kurulumu, sabit boyutlu 2 seviyeli brickmap (üst ızgara + 8x8x8 brick havuzu), DDA birincil ışın takibi (`primary`) ve serbest uçuş kamerası.
2. **Aşama 2 — Prosedürel Dünya ve Işık:** Gürültü (noise) tabanlı arazi/biyom üretimi, yönlü güneş ışığı için tek gölge ışını, temel ortam kapatması (AO) ve atmosferik sis.
3. **Aşama 3 — Streaming ve Uzak Ufuk:** `mirugeng_scheduler` ile arka planda brick üretimi, VRAM brick havuzu yönetimi ve uzak ufuk için LOD / clipmap akışı.
4. **Aşama 4 — Görsel Kalite ve Oynanış:** TAA (Temporal Anti-Aliasing), ışık önbelleği (light cache), bitki örtüsü salınımı, voksel ekleme/kırma ve karakter kontrolü.

## Geliştirme Günlüğü ve Ekran Görüntüleri

Her aşamada eklenen sistemler ve geniş açılı oyun içi ekran görüntüleri için: [docs/README.md](docs/README.md)

## Hızlı Başlangıç

```bash
cargo check --workspace
cargo run --release -p mirugeng_app
```
