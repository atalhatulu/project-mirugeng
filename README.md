# Project Mirugeng

`project-mirugeng`, Rust ve Vulkan 1.3 (`ash` + `gpu-allocator` + `winit` + `cpal`) ile geliştirilen, **6.25 cm Binary Greedy-Meshed Micro-Voxel** gezegen keşif ve hayatta kalma motorudur.

## Klasör Yapısı

```text
project-mirugeng/
├── Cargo.toml                 # Workspace tanımı (3 crate)
├── crates/
│   ├── mirugeng_voxel/        # Dünya üretimi, 6.25 cm greedy meshing, 8-LOD akışı ve çarpışma
│   ├── mirugeng_render/       # Vulkan 1.3 RHI, MDI + Hi-Z culling, yarım çöz. bulut, 2B->3B sprite
│   └── mirugeng_app/          # Oynanış, envanter/üretim, ses motoru, canlılar, UI ve kayıt
├── shaders/                   # GLSL 460 kaynakları (build.rs ile SPIR-V'ye derlenir)
├── assets/
│   └── audio/                 # İsteğe bağlı 16-bit PCM .wav ses geçersiz kılmaları
├── saves/                     # Atomik .miru (SHL8) + .miru.bak + sıkıştırılmış .miru.vox delta kayıtları (yerel)
└── docs/                      # Tasarım belgeleri, referans görseller ve aşama notları
```

## Mimari Özeti

- **`crates/mirugeng_voxel`**: 3 katmanlı dikey dünya üretimi (**Katman -1**: mağaralar, `DEEPSLATE`, `DRIPSTONE`, `GLOW_MUSHROOM`, `MANTLE_CRUST`, bakır/altın/kristal damarları; **Katman 0**: biyomlar, yumuşak ekotonlar, nehirler/göller; **Katman +1**: uçan adalar, termal yükseliş akımları, şelaleler), `6.25 cm` Binary Greedy Meshing + `seal_bottom` alt-yüzey kapama (`greedy_mesher`, `terrain_gen`), 10 prosedürel ağaç türü (`procedural_trees`), asenkron **8-LOD** (`6.25 cm .. 8.0 m`) chunk akışı (`chunk_streamer`) ve kalıcı düzenleme/fizik ayrılma katmanı (`editable_world`).
- **`crates/mirugeng_render`**: Vulkan 1.3 çekirdeği (`context`), 3B kamera/CSM matrisleri (`camera_3d`), Multi-Draw Indirect + GPU Hi-Z occlusion + 64 m uzaysal hücreli flora frustum elemesi + GPU zaman ölçeri (`mesh_pipeline`), ayrı opak/su/vadi sisi + Path Tracing / GI / Volumetrik Sis SPIR-V gölgelendiricileri (`build.rs`, `voxel_mesh.frag`, `flora.frag`, `path_trace.comp`, `pt_denoise.comp`, `volumetric_fog.comp`), yarım çözünürlüklü güneşe duyarlı kümülüs bulutları (`volumetric_clouds.frag`, `post_process`) ve bitmap HUD (`hud`).
- **`crates/mirugeng_app`**: Başlangıç/menü arayüzü (`ui_menu`), 5 ekipman slotu (`Bas`, `Govde`, `Bacak`, `Bot`, `Kanat`), deri/kristal planör süzülme, hıza bağlı planör rüzgar sesi (`set_glide_wind`) ve kırılma sesi (`HitWood`), gündüz orman/çayır kuş cıvıltısı ambiyansı (`set_forest_birds`), kalkan parry (`0.35 s`) ve sersemletme, silah arketipleri (`melee_attack_profile`: hızlı kılıçlar vs zırh kıran/sersemleten ağır balta ve kazmalar), kristal zırh hasar kademeleri, kılıç/yay aşınması, taşıma ağırlığı hız cezası, `76` üretim tarifi (`RECIPES`), mağara canlıları (`CaveCrawler`, `CrystalGolem`), `SHL8` geriye uyumlu kayıt (`SHL1..=SHL8`) + kesilen ağaç ve kalıcı `/wp` waypoint (maks 24) kaydı + pusula waypoint pinleri (`draw_compass_waypoints`) + otomatik `.miru.bak` yedekleme, yıkım/fizik ve katı cisim simülasyonu (`physics/rigid_body`), inşa modu (`build_mode`, `catalog`), ağaç kesme/devrilme fiziği (`flora_physics`, `island_trees`, `space_trees`), hava durumu (`weather`), `cpal` veri yolu tabanlı prosedürel ses motoru (`audio`).

## Temel Kontroller

- **Hareket:** `WASD` yürüme, `Shift` hızlanma, `Ctrl` çömelme, `Space` zıplama, `2x Space` uçuş (`FLY`), havada `Space` planör süzülme (`GLIDE`), `Z` yakınlaştırma.
- **Etkileşim:** `Sol Tık` kazma / ağaç kesme / kırma, `Sağ Tık` blok/istasyon yerleştirme, ocakta eritme/pişirme, eşya taşıma, `E` envanter/atölye, `F` mod çarkı, `M` silgi / kırma şekli, `0` sol el takas, `1..9` / fare tekeri hızlı çubuk.
- **Dünya & Hata Ayıklama:** `Esc` ayarlar (Genel / LOD / Sis & Chunk / Ses — `DUSUK / ORTA / YUKSEK / COK YUKSEK` LOD seviyesi dahil), `Enter` komut konsolu (`/give`, `/tp`, `/gamemode`, `/wp`), `F2` telkafes, `F3` Debug HUD (GPU ms ve `YER ALTI` / `YERYUZU` / `GOKYUZU` katman etiketi dahil), `F5` bulut modu (`MED / ULTRA / KAPALI`), `F6` FPS kilidi, `F7` frustum dondurma, `F8` hava durumu, `F9` biyom keşfi, `F10` chunk sınırları.

## Özel İçerik Ekleme

- **2B -> 3B Eşya Sprite'ları:** `assets/sprites/` içine `axe.png`, `pickaxe.png`, `stick.png`, `raw_meat.png`, `cooked_meat.png`, `iron_ore.png` veya `iron_ingot.png` (16x16 / 32x32 şeffaf PNG) bırakıldığında açılışta otomatik 3B kabartmalı örgüye dönüşür.
- **Özel Sesler:** `assets/audio/<ad>.wav` (16-bit PCM) bırakıldığında ilgili prosedürel sesin yerini otomatik alır.

## Derleme ve Test

```bash
# Tüm birim testleri (düşük CPU önceliğiyle önerilir)
nice -n 19 cargo test -j 2 --workspace

# Optimize sürüm derleme ve çalıştırma
nice -n 19 cargo build -j 2 --release -p mirugeng_app
./target/release/mirugeng_app
```

> Vulkan doğrulama katmanı yalnızca debug derlemelerinde veya `MIRUGENG_VK_VALIDATION=1` ortam değişkeniyle açılır. Varsayılan sunum modu `FIFO` (VSync)'tir; `MIRUGENG_PRESENT_MODE=MAILBOX` veya `IMMEDIATE` ile değiştirilebilir.
