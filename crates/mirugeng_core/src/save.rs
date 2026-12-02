//! Save / Load (Yüksek Skor ve İlerleme) kalıcılık modülü.
//!
//! JSON formatında kaydetme ve hata toleranslı yükleme (load_or_default) sağlar.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Temel oyun kayıt verisi
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct SaveData {
    pub high_score: u32,
    pub total_deaths: u32,
}

/// Veriyi belirtilen dosya yoluna JSON olarak yazar (gerekirse üst dizinleri oluşturur)
pub fn save_to_file(path: &Path, data: &SaveData) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Dizin olusturulamadi ({:?}): {e}", parent))?;
        }
    }

    let json_bytes = serde_json::to_vec_pretty(data)
        .map_err(|e| format!("SaveData serilestirme hatasi: {e}"))?;

    fs::write(path, json_bytes)
        .map_err(|e| format!("SaveData dosyaya yazılamadı ({:?}): {e}", path))
}

/// Dosyadan kayıt verisini okur, dosya yoksa veya bozuksa SaveData::default() döner
pub fn load_or_default(path: &Path) -> SaveData {
    if !path.exists() {
        return SaveData::default();
    }

    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => SaveData::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_load_roundtrip() {
        let temp_dir = std::env::temp_dir().join("rugeng_save_test");
        let save_path = temp_dir.join("test_save.json");

        // Temizlik
        if save_path.exists() {
            let _ = fs::remove_file(&save_path);
        }

        // Dosya yokken default döner
        let initial = load_or_default(&save_path);
        assert_eq!(initial, SaveData::default());
        assert_eq!(initial.high_score, 0);
        assert_eq!(initial.total_deaths, 0);

        // Kaydet
        let saved_data = SaveData {
            high_score: 42,
            total_deaths: 7,
        };
        let save_res = save_to_file(&save_path, &saved_data);
        assert!(save_res.is_ok(), "Save islemi basarili olmali");

        // Tekrar oku
        let loaded = load_or_default(&save_path);
        assert_eq!(loaded, saved_data);
        assert_eq!(loaded.high_score, 42);
        assert_eq!(loaded.total_deaths, 7);

        // Bozuk dosya testi
        let _ = fs::write(&save_path, b"invalid json content");
        let fallback = load_or_default(&save_path);
        assert_eq!(fallback, SaveData::default());

        // Temizlik
        let _ = fs::remove_file(&save_path);
        let _ = fs::remove_dir(&temp_dir);
    }
}
