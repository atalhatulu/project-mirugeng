# Aşama 1–3: Çekirdek Compute Raymarcher, 10 cm Micro-Voxel, Işıklandırma ve Sonsuz Streaming

![Aşama 1-3 Geniş Açı Oyun İçi Görüntü](../images/stage_03_streaming.png)

## Eklenen Sistemler

### Aşama 1 — Vulkan 1.3 Compute DDA Hattı
- `mirugeng_render` üzerinde ara depolama görüntüsü (`R8G8B8A8_UNORM`, `STORAGE | TRANSFER_SRC`) + `vkCmdBlitImage` ile swapchain aktarımı kuruldu.
- `crates/mirugeng_render/build.rs` ile `shaders/raymarch.comp` (GLSL 460) otomatik olarak `glslc --target-env=vulkan1.3 -O` üzerinden SPIR-V'ye derleniyor.
- İki seviyeli seyrek `Brickmap` (üst ızgara + 8x8x8 `VoxelBrick` havuzu) üzerinde Amanatides & Woo DDA ışın takibi kuruldu; boş brick'ler tek adımda atlanıyor.

### Aşama 2 — Işıklandırma ve 10 cm Micro-Voxel Ölçeği
- **Ölçek:** `1 voksel = 10 cm (0.10 m)`, `1 brick = 0.80 m`.
- **Güneş gölge ışını (`trace_shadow`):** Yalnızca güneşe dönük yüzeylerde (`N·L > 0`) tek ikincil gölge ışını atılır, arka yüzlerde atlanarak performans korunur.
- **Bilineer voksel köşe ortam kapatması (AO):** Ekstra ışın atmadan çarpılan yüzeyin 8 komşusundan (brick sınırları dahil) köşe karartması hesaplanır.
- **Malzeme ve atmosfer:** Voksel başına hafif deterministik ton kırılımı, suda animasyonlu dalga normali + Fresnel yansıma + güneş parıltısı, merkez kristalden yayılan sıcak nokta ışığı, güneş yönüne duyarlı atmosferik sis saçılması ve ACES filmik ton eşleme.
- **Dinamik güneş kontrolü:** `[` / `]` ile manuel güneş açısı, `T` ile otomatik güneş döngüsü.

### Aşama 3 — Sonsuz Streaming, 2x1 m Karakter, 1 m Küre Kırma ve F3 Debug HUD
- **Toroidal Sonsuz Streaming (`StreamingWorld`):** `96x20x96` brick (`76.8m x 16.0m x 76.8m`, `12x12` chunk) aktif pencere açılışta ~90 ms'de paralel üretilir. Oyuncu hareket ettikçe arkada kalan `8x8` brick'lik chunk'lar serbest listeye iade edilir, yeni chunk'lar arka plan iş parçacıklarında üretilip `163.840` brick (`80 MB` VRAM) havuzuna kare başına bütçeli kısmi kopyalarla aktarılır.
- **2x1 m Karakter Fiziği:** `2.0 m` boy, `1.0 m` genişlik (`1.75 m` göz hizası) AABB çarpışması, yerçekimi, zıplama, `0.30 m` (3 voksel) otomatik basamak çıkma (`step-up`) ve `F` ile serbest uçuş modu geçişi.
- **1 m Küre Kırma:** CPU DDA `raycast` + `carve_sphere` (`1.0 m` çap / `0.50 m` yarıçap) ile yalnızca değişen 512 baytlık brick'ler ve boşalan üst ızgara hücreleri GPU SSBO'ya kısmi güncellenir.
- **FPS Fare Kilidi ve F3 Debug HUD:** Sol tıkla fare kilidi, kilitliyken sol tıkla seri kırma; sol üst köşede 5x7 bitmap font ile `FPS`, `XYZ`, `CHUNKS`, `QUEUE`, `POOL`, `DRAWS` ve `TARGET` bilgisi (`F3` ile aç/kapa).

## Doğrulama
- `cargo test -p mirugeng_voxel -p mirugeng_render`: 8/8 birim testi geçti.
- AMD Radeon RX 5500 XT (RADV NAVI14, Vulkan 1.4) üzerinde canlı derleme, geniş açı readback ve temiz kapanış doğrulandı.
