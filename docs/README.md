# Mirugeng Geliştirme Günlüğü ve Aşama Belgeleri

Bu dizin, `project-mirugeng` micro-voxel oyun motorunun her geliştirme aşamasında eklenen sistemleri, mimari kararları ve oyun içi geniş açılı ekran görüntülerini kayıt altına alır.

## Aşamalar

| Aşama | Başlık | Durum | Belge |
| :--- | :--- | :--- | :--- |
| Aşama 1–3 | Çekirdek Compute DDA, 10 cm Işıklandırma, 2x1 m Karakter, 1 m Küre Kırma ve Sonsuz Streaming | Tamamlandı | [stage-01-to-03.md](stages/stage-01-to-03.md) |
| Aşama 4 | Frustum-Kaydırmalı 128 m Streaming Penceresi ve 550 m Uzak Ufuk | Tamamlandı | [stage-04-frustum-and-horizon.md](stages/stage-04-frustum-and-horizon.md) |
| Aşama 5 | Performans (Brick Bitmask), TAA ve Blok Yerleştirme | Planlandı | — |

## Geniş Açılı Ekran Görüntüsü Alma

Her aşama sonunda motorun gerçek Vulkan compute çıktısından geniş açılı (`FOV 82°`) ekran görüntüsü almak için:

```bash
MIRUGENG_WIDE_CAM=1 MIRUGENG_SCREENSHOT=docs/images/stage_XX.ppm cargo run --release -p mirugeng_app
```
