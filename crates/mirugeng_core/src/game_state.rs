//! Basit ve deterministik durum makinesi (GameStateMachine).
//!
//! Menü, oyun, duraklatma ve oyun bitti durum geçişlerini ve geçiş callback'lerini yönetir.

/// Oyunun temel durumları
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameState {
    Menu,
    Playing,
    Paused,
    GameOver,
}

type StateCallback = Box<dyn FnMut() + Send + Sync>;

/// Oyun durum makinesi
pub struct GameStateMachine {
    current: GameState,
    on_enter: Vec<(GameState, StateCallback)>,
    on_exit: Vec<(GameState, StateCallback)>,
}

impl GameStateMachine {
    /// Yeni durum makinesi oluşturur
    pub fn new(initial: GameState) -> Self {
        Self {
            current: initial,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
        }
    }

    /// Mevcut durumu döndürür
    #[inline]
    pub fn current(&self) -> GameState {
        self.current
    }

    /// Yeni duruma geçer, çıkış (on_exit) ve giriş (on_enter) callback'lerini sırayla çalıştırır
    pub fn set(&mut self, state: GameState) {
        if self.current == state {
            return;
        }

        let old_state = self.current;

        // 1. Önce eski durumdan çıkış callback'leri
        for (st, cb) in self.on_exit.iter_mut() {
            if *st == old_state {
                cb();
            }
        }

        self.current = state;

        // 2. Sonra yeni duruma giriş callback'leri
        for (st, cb) in self.on_enter.iter_mut() {
            if *st == state {
                cb();
            }
        }
    }

    /// Belirli bir duruma girildiğinde çalışacak callback kaydeder
    pub fn on_enter(&mut self, state: GameState, cb: Box<dyn FnMut() + Send + Sync>) {
        self.on_enter.push((state, cb));
    }

    /// Belirli bir durumdan çıkıldığında çalışacak callback kaydeder
    pub fn on_exit(&mut self, state: GameState, cb: Box<dyn FnMut() + Send + Sync>) {
        self.on_exit.push((state, cb));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn test_state_transitions() {
        let mut sm = GameStateMachine::new(GameState::Menu);
        assert_eq!(sm.current(), GameState::Menu);

        let log = Arc::new(Mutex::new(Vec::<String>::new()));

        let log_clone = Arc::clone(&log);
        sm.on_exit(
            GameState::Menu,
            Box::new(move || {
                log_clone.lock().unwrap().push("exit_menu".to_string());
            }),
        );

        let log_clone = Arc::clone(&log);
        sm.on_enter(
            GameState::Playing,
            Box::new(move || {
                log_clone.lock().unwrap().push("enter_playing".to_string());
            }),
        );

        let log_clone = Arc::clone(&log);
        sm.on_exit(
            GameState::Playing,
            Box::new(move || {
                log_clone.lock().unwrap().push("exit_playing".to_string());
            }),
        );

        let log_clone = Arc::clone(&log);
        sm.on_enter(
            GameState::GameOver,
            Box::new(move || {
                log_clone
                    .lock()
                    .unwrap()
                    .push("enter_game_over".to_string());
            }),
        );

        let log_clone = Arc::clone(&log);
        sm.on_exit(
            GameState::GameOver,
            Box::new(move || {
                log_clone.lock().unwrap().push("exit_game_over".to_string());
            }),
        );

        let log_clone = Arc::clone(&log);
        sm.on_enter(
            GameState::Menu,
            Box::new(move || {
                log_clone.lock().unwrap().push("enter_menu".to_string());
            }),
        );

        // Menu -> Playing -> GameOver -> Menu
        sm.set(GameState::Playing);
        assert_eq!(sm.current(), GameState::Playing);

        sm.set(GameState::GameOver);
        assert_eq!(sm.current(), GameState::GameOver);

        sm.set(GameState::Menu);
        assert_eq!(sm.current(), GameState::Menu);

        let expected = vec![
            "exit_menu".to_string(),
            "enter_playing".to_string(),
            "exit_playing".to_string(),
            "enter_game_over".to_string(),
            "exit_game_over".to_string(),
            "enter_menu".to_string(),
        ];
        assert_eq!(*log.lock().unwrap(), expected);
    }
}
