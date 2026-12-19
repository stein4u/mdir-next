use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::action::Action;

static PAUSE: AtomicBool = AtomicBool::new(false);
static PARKED: AtomicBool = AtomicBool::new(false);

/// 외부 편집기가 콘솔을 쓰는 동안 입력 스레드가 키를 가로채지 않게 멈춘다.
pub fn pause_input() {
    PARKED.store(false, Ordering::SeqCst);
    PAUSE.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while !PARKED.load(Ordering::SeqCst) {
        if start.elapsed() > Duration::from_millis(500) {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn resume_input() {
    PAUSE.store(false, Ordering::SeqCst);
}

fn park_if_paused() {
    if !PAUSE.load(Ordering::SeqCst) {
        return;
    }
    PARKED.store(true, Ordering::SeqCst);
    while PAUSE.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(10));
    }
    PARKED.store(false, Ordering::SeqCst);
}

pub fn spawn(tx: Sender<Action>) -> JoinHandle<()> {
    thread::Builder::new()
        .name("mdir-event".to_string())
        .spawn(move || {
            let mut pending = VecDeque::new();
            loop {
                match read_action(&mut pending) {
                    Ok(action) => {
                        if tx.send(action).is_err() {
                            break;
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(Action::Quit);
                        break;
                    }
                }
            }
        })
        .expect("입력 스레드를 시작하지 못했습니다")
}

fn read_action(pending: &mut VecDeque<Action>) -> std::io::Result<Action> {
    loop {
        park_if_paused();
        if let Some(action) = pending.pop_front() {
            return Ok(action);
        }
        // 편집기로 넘어갈 때 멈춤 신호를 보려면 무한 대기 대신 짧게 물어본다.
        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Release => continue,
            Event::Key(key) => {
                let action = map_key(key);
                return coalesce_moves(action, pending);
            }
            Event::Resize(_, height) => return Ok(Action::Resize { height }),
            _ => continue,
        }
    }
}

/// 키를 누르고 있으면 위/아래가 여러 번 들어온다.
/// 짧은 시간 안의 이동은 한 번으로 모아 화면이 밀리지 않게 한다.
fn coalesce_moves(action: Action, pending: &mut VecDeque<Action>) -> std::io::Result<Action> {
    let Action::Move(mut delta) = action else {
        return Ok(action);
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(10) {
        if !event::poll(Duration::ZERO)? {
            break;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Release => continue,
            Event::Key(key) => match map_key(key) {
                Action::Move(step) => {
                    delta = delta.saturating_add(step).clamp(-64, 64);
                }
                other => {
                    pending.push_back(other);
                    break;
                }
            },
            Event::Resize(_, height) => {
                pending.push_back(Action::Resize { height });
                break;
            }
            _ => {}
        }
    }
    Ok(Action::Move(delta))
}

pub(crate) fn map_key(key: KeyEvent) -> Action {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    if ctrl && matches!(key.code, KeyCode::Char('c' | 'q' | 'C' | 'Q')) {
        return Action::Quit;
    }
    if ctrl && matches!(key.code, KeyCode::Char('d' | 'D')) {
        return Action::Drives { panel: None };
    }
    if ctrl && matches!(key.code, KeyCode::Char('r' | 'R')) {
        return Action::Refresh;
    }
    if alt && key.code == KeyCode::F(1) {
        return Action::Drives { panel: Some(0) };
    }
    if alt && key.code == KeyCode::F(2) {
        return Action::Drives { panel: Some(1) };
    }

    match key.code {
        KeyCode::Up => Action::Move(-1),
        KeyCode::Down => Action::Move(1),
        KeyCode::PageUp => Action::Page(-1),
        KeyCode::PageDown => Action::Page(1),
        KeyCode::Home => Action::Home,
        KeyCode::End => Action::End,
        KeyCode::Enter | KeyCode::Right => Action::Open,
        KeyCode::Backspace => Action::Backspace,
        KeyCode::Left => Action::Parent,
        KeyCode::BackTab => Action::SwitchPanel { backward: true },
        KeyCode::Tab => Action::SwitchPanel { backward: shift },
        KeyCode::Esc => Action::Cancel,
        KeyCode::Delete => Action::Function(8),
        KeyCode::F(n) => Action::Function(n),
        KeyCode::Char(ch) if !ctrl && !alt => Action::Type(ch),
        _ => Action::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> Action {
        map_key(KeyEvent::new(code, modifiers))
    }

    #[test]
    fn maps_navigation_and_quit() {
        assert_eq!(key(KeyCode::Up, KeyModifiers::NONE), Action::Move(-1));
        assert_eq!(key(KeyCode::Down, KeyModifiers::NONE), Action::Move(1));
        assert_eq!(key(KeyCode::Enter, KeyModifiers::NONE), Action::Open);
        assert_eq!(key(KeyCode::Left, KeyModifiers::NONE), Action::Parent);
        assert_eq!(
            key(KeyCode::Backspace, KeyModifiers::NONE),
            Action::Backspace
        );
        assert_eq!(
            key(KeyCode::F(10), KeyModifiers::NONE),
            Action::Function(10)
        );
        assert_eq!(key(KeyCode::Delete, KeyModifiers::NONE), Action::Function(8));
        assert_eq!(key(KeyCode::F(8), KeyModifiers::NONE), Action::Function(8));
        assert_eq!(key(KeyCode::F(1), KeyModifiers::NONE), Action::Function(1));
        assert_eq!(key(KeyCode::Char('c'), KeyModifiers::CONTROL), Action::Quit);
        assert_eq!(
            key(KeyCode::F(1), KeyModifiers::ALT),
            Action::Drives { panel: Some(0) }
        );
        assert_eq!(
            key(KeyCode::F(2), KeyModifiers::ALT),
            Action::Drives { panel: Some(1) }
        );
        assert_eq!(
            key(KeyCode::Char('한'), KeyModifiers::NONE),
            Action::Type('한')
        );
    }
}
