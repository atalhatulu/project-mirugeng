//! Basit menü sistemi (MenuScreen).
//!
//! Menü öğelerini (MenuItem), gezinmeyi ve seçili aksiyonu yönetir.
//! Çizim motor veya oyun tarafında yapılır.

/// Menü öğesi
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub action: String,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            action: action.into(),
        }
    }
}

/// Menü ekranı veri ve navigasyon modeli
#[derive(Clone, Debug)]
pub struct MenuScreen {
    pub title: String,
    pub items: Vec<MenuItem>,
    pub selected: usize,
}

impl MenuScreen {
    /// Yeni bir menü ekranı oluşturur
    pub fn new(title: impl Into<String>, items: Vec<MenuItem>) -> Self {
        Self {
            title: title.into(),
            items,
            selected: 0,
        }
    }

    /// Bir sonraki menü öğesini seçer (döngüsel)
    pub fn next(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + 1) % self.items.len();
        }
    }

    /// Bir önceki menü öğesini seçer (döngüsel)
    pub fn prev(&mut self) {
        if !self.items.is_empty() {
            if self.selected == 0 {
                self.selected = self.items.len() - 1;
            } else {
                self.selected -= 1;
            }
        }
    }

    /// Seçili öğenin aksiyon kimliğini döndürür
    pub fn selected_action(&self) -> Option<&str> {
        self.items.get(self.selected).map(|it| it.action.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_menu_navigation() {
        let items = vec![
            MenuItem::new("Start Game", "start"),
            MenuItem::new("Settings", "settings"),
            MenuItem::new("Quit", "quit"),
        ];

        let mut menu = MenuScreen::new("Main Menu", items);
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.selected_action(), Some("start"));

        menu.next();
        assert_eq!(menu.selected, 1);
        assert_eq!(menu.selected_action(), Some("settings"));

        menu.next();
        assert_eq!(menu.selected, 2);
        assert_eq!(menu.selected_action(), Some("quit"));

        // Wrap around to start
        menu.next();
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.selected_action(), Some("start"));

        // Wrap around backwards
        menu.prev();
        assert_eq!(menu.selected, 2);
        assert_eq!(menu.selected_action(), Some("quit"));

        menu.prev();
        assert_eq!(menu.selected, 1);
        assert_eq!(menu.selected_action(), Some("settings"));
    }

    #[test]
    fn test_empty_menu() {
        let mut menu = MenuScreen::new("Empty", Vec::new());
        assert_eq!(menu.selected_action(), None);
        menu.next();
        assert_eq!(menu.selected, 0);
        menu.prev();
        assert_eq!(menu.selected, 0);
    }
}
