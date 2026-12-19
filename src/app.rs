use std::cell::Cell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::action::Action;
use crate::config::Config;
use crate::fs::entry::{FileEntry, SortKey};
use crate::fs::ops::Job;
use crate::fs::scan;
use crate::inspect::{SystemSnapshot, VolumeSnapshot};
use crate::viewer::OpenedView;
use crate::viewer::hex;
use crate::viewer::text as view_text;
use crate::worker::IoUpdate;

pub const MENU: [&str; 4] = ["파일 관리", "시스템 정보", "디스크 정보", "디스크 유틸리티"];

/// 기능키, 경로, 집계, 상태 줄을 뺀 패널 높이에서
/// 테두리 2줄과 머릿글 1줄을 빼면 파일 줄 수가 된다.
pub fn list_capacity(panel_height: u16) -> usize {
    panel_height.saturating_sub(3).max(1) as usize
}

pub const CHROME_ROWS: u16 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Scan {
        panel: usize,
        path: PathBuf,
        generation: u64,
    },
    LoadSystem {
        generation: u64,
    },
    LoadDisks {
        generation: u64,
    },
    Operate(Job),
    Edit {
        path: PathBuf,
    },
    OpenView {
        path: PathBuf,
        generation: u64,
    },
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Files => write!(f, "Files"),
            Self::Menu { cursor } => write!(f, "Menu {{ cursor: {cursor} }}"),
            Self::System { loading, generation, .. } => {
                write!(f, "System {{ loading: {loading}, generation: {generation} }}")
            }
            Self::Disks {
                loading, generation, ..
            } => write!(f, "Disks {{ loading: {loading}, generation: {generation} }}"),
            Self::Utilities => write!(f, "Utilities"),
            Self::Viewer {
                path,
                loading,
                hex,
                generation,
                ..
            } => write!(
                f,
                "Viewer {{ path: {}, loading: {loading}, hex: {hex}, generation: {generation} }}",
                path.display()
            ),
        }
    }
}

pub enum Page {
    Files,
    Menu {
        cursor: usize,
    },
    System {
        snapshot: Option<SystemSnapshot>,
        loading: bool,
        error: Option<String>,
        generation: u64,
    },
    Disks {
        rows: Vec<VolumeSnapshot>,
        cursor: usize,
        loading: bool,
        error: Option<String>,
        generation: u64,
    },
    Utilities,
    Viewer {
        path: PathBuf,
        opened: Option<OpenedView>,
        offset: u64,
        hex: bool,
        generation: u64,
        loading: bool,
        error: Option<String>,
    },
}

pub enum Modal {
    None,
    Help,
    Drives(DriveModal),
    Confirm {
        message: String,
        job: Job,
    },
    Conflict {
        message: String,
        job: Job,
    },
    Notice {
        message: String,
    },
    Prompt {
        title: String,
        buffer: String,
        parent: PathBuf,
    },
}

pub struct DriveModal {
    pub panel: usize,
    pub drives: Vec<PathBuf>,
    pub cursor: usize,
}

pub struct Panel {
    pub cwd: PathBuf,
    pub entries: Vec<FileEntry>,
    pub filtered_indices: Vec<usize>,
    pub cursor: usize,
    pub scroll: usize,
    pub generation: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub keep_name: Option<OsString>,
    pub keep_cursor: Option<usize>,
    pub sort: SortKey,
}

impl Panel {
    fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            entries: Vec::new(),
            filtered_indices: Vec::new(),
            cursor: 0,
            scroll: 0,
            generation: 0,
            loading: false,
            error: None,
            keep_name: None,
            keep_cursor: None,
            sort: SortKey::Name,
        }
    }

    fn sort_entries(&mut self) {
        let sort = self.sort;
        self.entries.sort_by(|a, b| sort.cmp(a, b));
    }

    pub fn reindex(&mut self, show_hidden: bool) {
        self.filtered_indices.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            if show_hidden || entry.is_parent || entry.is_drive || !entry.hidden {
                self.filtered_indices.push(index);
            }
        }
        if self.filtered_indices.is_empty() {
            self.cursor = 0;
            self.scroll = 0;
            return;
        }
        if self.cursor >= self.filtered_indices.len() {
            self.cursor = self.filtered_indices.len() - 1;
        }
    }

    pub fn selected(&self) -> Option<&FileEntry> {
        let index = *self.filtered_indices.get(self.cursor)?;
        self.entries.get(index)
    }

    pub fn item_count(&self) -> usize {
        self.filtered_indices
            .iter()
            .filter(|&&index| {
                let entry = &self.entries[index];
                !entry.is_parent && !entry.is_drive
            })
            .count()
    }

    fn move_cursor(&mut self, delta: i32, rows: usize) {
        let len = self.filtered_indices.len();
        if len == 0 {
            return;
        }
        let next = self.cursor as i32 + delta;
        self.cursor = next.clamp(0, len as i32 - 1) as usize;
        self.ensure_visible(rows);
    }

    fn page(&mut self, delta: i32, rows: usize) {
        let step = delta.saturating_mul(rows.max(1) as i32);
        self.move_cursor(step, rows);
    }

    fn home(&mut self) {
        self.cursor = 0;
        self.scroll = 0;
    }

    fn end(&mut self, rows: usize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        self.cursor = self.filtered_indices.len() - 1;
        self.ensure_visible(rows);
    }

    fn ensure_visible(&mut self, rows: usize) {
        let rows = rows.max(1);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + rows {
            self.scroll = self.cursor + 1 - rows;
        }
    }

    fn restore_keep(&mut self, rows: usize) {
        let Some(name) = self.keep_name.clone() else {
            return;
        };
        if let Some(pos) = self
            .filtered_indices
            .iter()
            .position(|&index| self.entries[index].name == name)
        {
            self.cursor = pos;
            self.ensure_visible(rows);
            return;
        }
        if let Some(cursor) = self.keep_cursor
            && !self.filtered_indices.is_empty()
        {
            self.cursor = cursor.min(self.filtered_indices.len() - 1);
            self.ensure_visible(rows);
        }
    }
}

pub struct App {
    pub panels: [Panel; 2],
    pub active: usize,
    pub modal: Modal,
    pub show_hidden: bool,
    pub editor: String,
    pub status: String,
    pub typeahead: String,
    pub typeahead_at: Instant,
    pub list_rows: Cell<usize>,
    pub dirty: Cell<bool>,
    pub page: Page,
    pub volumes: Vec<VolumeSnapshot>,
    pub clock_stamp: Cell<i64>,
    probe_generation: u64,
    view_generation: u64,
    pending_scans: Vec<usize>,
    pending_volumes: bool,
}

impl App {
    pub fn new(left: PathBuf, right: PathBuf, config: &Config, warning: Option<String>) -> Self {
        Self {
            panels: [Panel::new(left), Panel::new(right)],
            active: 0,
            modal: Modal::None,
            show_hidden: config.show_hidden,
            editor: config.editor.clone(),
            status: warning.unwrap_or_default(),
            typeahead: String::new(),
            typeahead_at: Instant::now(),
            list_rows: Cell::new(18),
            dirty: Cell::new(true),
            page: Page::Files,
            volumes: Vec::new(),
            clock_stamp: Cell::new(0),
            probe_generation: 0,
            view_generation: 0,
            pending_scans: Vec::new(),
            pending_volumes: true,
        }
    }

    pub fn take_pending_scans(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.pending_scans)
    }

    pub fn refresh_both(&mut self) {
        for panel in &mut self.panels {
            panel.keep_name = panel.selected().map(|entry| entry.name.clone());
            panel.keep_cursor = Some(panel.cursor);
        }
        self.pending_scans = vec![0, 1];
        self.pending_volumes = true;
        self.dirty.set(true);
    }

    pub fn take_pending_volumes(&mut self) -> bool {
        let pending = self.pending_volumes;
        self.pending_volumes = false;
        pending
    }

    pub fn volume_label(&self) -> String {
        self.active_volume()
            .map(|volume| {
                if volume.label.is_empty() {
                    volume.root.trim_end_matches(['\\', '/']).to_string()
                } else {
                    volume.label.clone()
                }
            })
            .unwrap_or_default()
    }

    pub fn info_text(&self) -> String {
        let panel = &self.panels[self.active];
        let mut files = 0usize;
        let mut dirs = 0usize;
        let mut bytes = 0u64;
        for &index in &panel.filtered_indices {
            let entry = &panel.entries[index];
            if entry.is_parent || entry.is_drive {
                continue;
            }
            if entry.is_dir {
                dirs += 1;
            } else {
                files += 1;
                bytes = bytes.saturating_add(entry.size);
            }
        }
        let free = self
            .active_volume()
            .filter(|volume| volume.readable)
            .map(|volume| crate::inspect::format_bytes(volume.free))
            .unwrap_or_else(|| "--".to_string());
        format!(" File {files}  Dir {dirs}  Byte {bytes}     Byte free {free}")
    }

    pub fn clock_text(&self) -> String {
        chrono::Local::now().format("%m-%d-%y  %H:%M:%S").to_string()
    }

    pub fn tick_clock(&self) -> bool {
        let stamp = chrono::Local::now().timestamp();
        if self.clock_stamp.get() == stamp {
            false
        } else {
            self.clock_stamp.set(stamp);
            true
        }
    }

    fn active_volume(&self) -> Option<&VolumeSnapshot> {
        let cwd = self.panels[self.active].cwd.display().to_string();
        self.volumes.iter().find(|volume| {
            let root = volume.root.trim_end_matches(['\\', '/']);
            cwd.len() >= root.len() && cwd[..root.len()].eq_ignore_ascii_case(root)
        })
    }

    pub fn focus_label(&self) -> String {
        match &self.page {
            Page::Files if self.active == 0 => "왼쪽 화면".to_string(),
            Page::Files => "오른쪽 화면".to_string(),
            Page::Menu { .. } => "메뉴".to_string(),
            Page::System { .. } => "시스템 정보".to_string(),
            Page::Disks { .. } => "디스크 정보".to_string(),
            Page::Utilities => "디스크 유틸리티".to_string(),
            Page::Viewer { .. } => "보기".to_string(),
        }
    }

    pub fn set_screen(&mut self, height: u16) {
        let panel_height = height.saturating_sub(CHROME_ROWS);
        self.list_rows.set(list_capacity(panel_height).max(1));
    }

    pub fn rows(&self) -> usize {
        self.list_rows.get().max(1)
    }

    pub fn request_scan(&mut self, panel: usize) -> Effect {
        if panel > 1 {
            return Effect::None;
        }
        let generation = self.prepare(panel);
        Effect::Scan {
            panel,
            path: self.panels[panel].cwd.clone(),
            generation,
        }
    }

    pub fn handle(&mut self, action: Action) -> Effect {
        if matches!(action, Action::Ignored) {
            return Effect::None;
        }
        self.dirty.set(true);
        if !matches!(action, Action::Resize { .. }) {
            self.status.clear();
        }
        if !matches!(self.modal, Modal::None) {
            return self.handle_modal(action);
        }
        if !matches!(self.page, Page::Files) {
            return self.handle_page(action);
        }
        match action {
            Action::Quit => Effect::Quit,
            Action::Move(delta) => {
                self.clear_typeahead();
                let rows = self.rows();
                self.panels[self.active].move_cursor(delta, rows);
                Effect::None
            }
            Action::Page(delta) => {
                self.clear_typeahead();
                let rows = self.rows();
                self.panels[self.active].page(delta, rows);
                Effect::None
            }
            Action::Home => {
                self.clear_typeahead();
                self.panels[self.active].home();
                Effect::None
            }
            Action::End => {
                self.clear_typeahead();
                let rows = self.rows();
                self.panels[self.active].end(rows);
                Effect::None
            }
            Action::Open => self.open(),
            Action::Backspace => self.backspace(),
            Action::Parent => {
                self.clear_typeahead();
                self.go_parent()
            }
            Action::SwitchPanel { .. } => {
                self.clear_typeahead();
                self.active = 1 - self.active;
                Effect::None
            }
            Action::Cancel => Effect::None,
            Action::Function(1) => {
                self.modal = Modal::Help;
                Effect::None
            }
            Action::Function(2) => self.open_menu(),
            Action::Function(3) => self.ask_view(),
            Action::Function(4) => self.ask_edit(),
            Action::Function(5) => self.ask_transfer(true),
            Action::Function(6) => self.ask_transfer(false),
            Action::Function(7) => self.ask_mkdir(),
            Action::Function(8) => self.ask_delete(),
            Action::Function(9) => self.cycle_sort(),
            Action::Function(10) => Effect::Quit,
            Action::Function(n) => {
                self.status = format!("F{n} 기능은 아직 준비 중입니다.");
                Effect::None
            }
            Action::Type(ch) => self.type_char(ch),
            Action::Drives { panel } => self.open_drives(panel),
            Action::Refresh => self.refresh(),
            Action::Resize { height } => {
                self.set_screen(height);
                Effect::None
            }
            Action::Ignored => Effect::None,
        }
    }

    pub fn apply_io(&mut self, update: IoUpdate) {
        self.dirty.set(true);
        match update {
            IoUpdate::Chunk {
                panel,
                generation,
                entries,
            } => {
                if self.panels[panel].generation != generation {
                    return;
                }
                let rows = self.rows();
                let show_hidden = self.show_hidden;
                let panel = &mut self.panels[panel];
                panel.entries.extend(entries);
                panel.sort_entries();
                panel.reindex(show_hidden);
                if panel.keep_name.is_some() {
                    panel.restore_keep(rows);
                }
            }
            IoUpdate::Done {
                panel,
                generation,
                entries,
            } => {
                if self.panels[panel].generation != generation {
                    return;
                }
                let rows = self.rows();
                let show_hidden = self.show_hidden;
                let panel = &mut self.panels[panel];
                let keep = panel
                    .keep_name
                    .clone()
                    .or_else(|| panel.selected().map(|entry| entry.name.clone()));
                let keep_cursor = panel.keep_cursor.or(Some(panel.cursor));
                panel.entries = entries;
                panel.loading = false;
                panel.error = None;
                panel.keep_name = keep;
                panel.keep_cursor = keep_cursor;
                attach_root_drives(panel);
                panel.sort_entries();
                panel.reindex(show_hidden);
                panel.restore_keep(rows);
                panel.keep_name = None;
                panel.keep_cursor = None;
                self.pending_volumes = true;
            }
            IoUpdate::Failed {
                panel,
                generation,
                message,
            } => {
                if self.panels[panel].generation != generation {
                    return;
                }
                self.panels[panel].loading = false;
                self.panels[panel].error = Some(message);
                attach_root_drives(&mut self.panels[panel]);
                let show_hidden = self.show_hidden;
                self.panels[panel].sort_entries();
                self.panels[panel].reindex(show_hidden);
            }
            IoUpdate::System {
                generation,
                snapshot,
            } => self.apply_system(generation, snapshot),
            IoUpdate::Disks {
                generation,
                volumes,
            } => self.apply_disks(generation, volumes),
            IoUpdate::Operated { message, refresh } => {
                self.status = message;
                if refresh {
                    self.refresh_both();
                }
            }
            IoUpdate::ViewReady { generation, view } => self.apply_view(generation, Ok(view)),
            IoUpdate::ViewFailed {
                generation,
                message,
            } => self.apply_view(generation, Err(message)),
        }
    }

    pub fn expire_typeahead(&mut self) -> bool {
        if self.typeahead.is_empty() {
            return false;
        }
        if self.typeahead_at.elapsed() > Duration::from_millis(700) {
            self.typeahead.clear();
            self.dirty.set(true);
            true
        } else {
            false
        }
    }

    fn prepare(&mut self, panel: usize) -> u64 {
        let show_hidden = self.show_hidden;
        let panel = &mut self.panels[panel];
        let mut entries = Vec::new();
        if panel.cwd.parent().is_some() {
            entries.push(FileEntry::parent());
        }
        panel.entries = entries;
        panel.loading = true;
        panel.error = None;
        if panel.keep_name.is_none() && panel.keep_cursor.is_none() {
            panel.cursor = 0;
            panel.scroll = 0;
        }
        panel.generation = panel.generation.wrapping_add(1).max(1);
        panel.reindex(show_hidden);
        panel.generation
    }

    fn open(&mut self) -> Effect {
        self.clear_typeahead();
        let panel = self.active;
        let Some(entry) = self.panels[panel].selected().cloned() else {
            return Effect::None;
        };
        if entry.is_parent {
            return self.go_parent();
        }
        if let Some(root) = entry.drive_root() {
            self.panels[panel].cwd = root;
            self.panels[panel].keep_name = None;
            return self.request_scan(panel);
        }
        if entry.is_dir {
            let next = self.panels[panel].cwd.join(&entry.name);
            self.panels[panel].cwd = next;
            self.panels[panel].keep_name = None;
            return self.request_scan(panel);
        }
        self.open_or_reject(&entry)
    }

    fn ask_view(&mut self) -> Effect {
        self.clear_typeahead();
        let Some(entry) = self.panels[self.active].selected().cloned() else {
            self.status = "볼 파일을 고르세요".to_string();
            return Effect::None;
        };
        if entry.is_parent || entry.is_drive || entry.is_dir {
            self.status = "볼 파일을 고르세요".to_string();
            return Effect::None;
        }
        let path = self.panels[self.active].cwd.join(&entry.name);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        let generation = self.view_generation;
        self.page = Page::Viewer {
            path: path.clone(),
            opened: None,
            offset: 0,
            hex: false,
            generation,
            loading: true,
            error: None,
        };
        Effect::OpenView { path, generation }
    }

    fn apply_view(&mut self, generation: u64, result: Result<OpenedView, String>) {
        let Page::Viewer {
            opened,
            hex,
            loading,
            error,
            generation: current,
            offset,
            ..
        } = &mut self.page
        else {
            return;
        };
        if *current != generation {
            return;
        }
        *loading = false;
        match result {
            Ok(view) => {
                *hex = view.binary;
                *offset = 0;
                *opened = Some(view);
                *error = None;
            }
            Err(message) => {
                *opened = None;
                *error = Some(message);
            }
        }
    }

    fn cycle_sort(&mut self) -> Effect {
        self.clear_typeahead();
        let rows = self.rows();
        let show_hidden = self.show_hidden;
        let panel = &mut self.panels[self.active];
        panel.keep_name = panel.selected().map(|entry| entry.name.clone());
        panel.keep_cursor = Some(panel.cursor);
        panel.sort = panel.sort.next();
        let label = panel.sort.label();
        panel.sort_entries();
        panel.reindex(show_hidden);
        panel.restore_keep(rows);
        panel.keep_name = None;
        panel.keep_cursor = None;
        self.status = format!("정렬: {label}");
        Effect::None
    }

    fn ask_edit(&mut self) -> Effect {
        self.clear_typeahead();
        let Some(entry) = self.panels[self.active].selected().cloned() else {
            self.status = "편집할 파일을 고르세요".to_string();
            return Effect::None;
        };
        if entry.is_parent || entry.is_drive {
            self.status = "편집할 파일을 고르세요".to_string();
            return Effect::None;
        }
        self.open_or_reject(&entry)
    }

    fn open_or_reject(&mut self, entry: &FileEntry) -> Effect {
        if entry.is_editable_text() {
            return Effect::Edit {
                path: self.panels[self.active].cwd.join(&entry.name),
            };
        }
        self.modal = Modal::Notice {
            message: "지원하지 않습니다.".to_string(),
        };
        Effect::None
    }

    fn backspace(&mut self) -> Effect {
        let finding =
            !self.typeahead.is_empty() && self.typeahead_at.elapsed() <= Duration::from_millis(700);
        if finding {
            self.typeahead.pop();
            if !self.typeahead.is_empty() {
                self.jump_typeahead();
            }
            return Effect::None;
        }
        self.clear_typeahead();
        self.go_parent()
    }

    fn go_parent(&mut self) -> Effect {
        let panel = self.active;
        let cwd = self.panels[panel].cwd.clone();
        let Some(parent) = cwd.parent() else {
            return self.open_drives(Some(panel));
        };
        // `C:\`의 부모는 없다. `C:\Users`의 부모는 `C:\`다.
        if parent.as_os_str().is_empty() {
            return self.open_drives(Some(panel));
        }
        self.panels[panel].keep_name = cwd.file_name().map(OsString::from);
        self.panels[panel].cwd = parent.to_path_buf();
        self.request_scan(panel)
    }

    fn refresh(&mut self) -> Effect {
        let panel = self.active;
        let keep = self.panels[panel]
            .selected()
            .map(|entry| entry.name.clone());
        self.panels[panel].keep_name = keep;
        self.panels[panel].keep_cursor = Some(self.panels[panel].cursor);
        self.pending_volumes = true;
        self.request_scan(panel)
    }

    fn open_drives(&mut self, panel: Option<usize>) -> Effect {
        let panel = panel.unwrap_or(self.active).min(1);
        let drives = scan::list_drives();
        if drives.is_empty() {
            self.status = "드라이브 목록을 찾지 못했습니다.".to_string();
            self.modal = Modal::None;
            return Effect::None;
        }
        let cwd = self.panels[panel].cwd.clone();
        let cursor = drives
            .iter()
            .position(|drive| cwd.starts_with(drive))
            .unwrap_or(0);
        self.active = panel;
        self.clear_typeahead();
        self.modal = Modal::Drives(DriveModal {
            panel,
            drives,
            cursor,
        });
        Effect::None
    }

    fn type_char(&mut self, ch: char) -> Effect {
        if ch.is_control() || ch == ' ' {
            return Effect::None;
        }
        if self.typeahead_at.elapsed() > Duration::from_millis(700) {
            self.typeahead.clear();
        }
        self.typeahead.push(ch);
        self.typeahead_at = Instant::now();
        self.jump_typeahead();
        Effect::None
    }

    fn jump_typeahead(&mut self) {
        let query = self.typeahead.to_lowercase();
        let rows = self.rows();
        let panel = &mut self.panels[self.active];
        let found = panel.filtered_indices.iter().position(|&index| {
            let entry = &panel.entries[index];
            entry_matches_query(entry, &query)
        });
        if let Some(pos) = found {
            panel.cursor = pos;
            panel.ensure_visible(rows);
        }
    }

    fn clear_typeahead(&mut self) {
        self.typeahead.clear();
    }

    fn next_probe(&mut self) -> u64 {
        self.probe_generation = self.probe_generation.wrapping_add(1).max(1);
        self.probe_generation
    }

    fn open_menu(&mut self) -> Effect {
        self.page = Page::Menu { cursor: 0 };
        Effect::None
    }

    fn close_page(&mut self) -> Effect {
        self.page = Page::Files;
        Effect::None
    }

    fn handle_page(&mut self, action: Action) -> Effect {
        match action {
            Action::Quit | Action::Function(10) => Effect::Quit,
            Action::Function(1) => {
                self.modal = Modal::Help;
                Effect::None
            }
            Action::Function(2) => {
                if matches!(self.page, Page::Menu { .. }) {
                    self.close_page()
                } else {
                    self.open_menu()
                }
            }
            Action::Function(3) if matches!(self.page, Page::Viewer { .. }) => self.close_page(),
            Action::Cancel | Action::Backspace | Action::Parent => self.close_page(),
            Action::Resize { height } => {
                self.set_screen(height);
                Effect::None
            }
            Action::Refresh => self.reload_page(),
            Action::Move(delta) => self.move_page(delta),
            Action::Page(delta) => self.page_view(delta),
            Action::Home => self.home_page(),
            Action::End => self.end_page(),
            Action::Open => self.open_page(),
            Action::Type(ch) => self.type_page(ch),
            Action::SwitchPanel { .. } if matches!(self.page, Page::Viewer { .. }) => {
                self.toggle_view_hex()
            }
            _ => Effect::None,
        }
    }

    fn page_view(&mut self, delta: i32) -> Effect {
        let rows = self.rows() as i32;
        self.move_page(delta.saturating_mul(rows.max(1)))
    }

    fn type_page(&mut self, ch: char) -> Effect {
        if !matches!(self.page, Page::Viewer { .. }) {
            return Effect::None;
        }
        match ch {
            'h' | 'H' => self.toggle_view_hex(),
            'e' | 'E' => self.toggle_view_encoding(),
            _ => Effect::None,
        }
    }

    fn toggle_view_hex(&mut self) -> Effect {
        if let Page::Viewer { hex, offset, .. } = &mut self.page {
            *hex = !*hex;
            if *hex {
                *offset = hex::align(*offset as usize) as u64;
            }
        }
        Effect::None
    }

    fn toggle_view_encoding(&mut self) -> Effect {
        if let Page::Viewer {
            opened: Some(view),
            hex,
            ..
        } = &mut self.page
            && !*hex
        {
            view.encoding = view.encoding.toggle();
        }
        Effect::None
    }

    fn move_page(&mut self, delta: i32) -> Effect {
        if matches!(self.page, Page::Viewer { .. }) {
            self.scroll_view(delta);
            return Effect::None;
        }
        match &mut self.page {
            Page::Menu { cursor } => {
                let last = MENU.len() as i32 - 1;
                *cursor = (*cursor as i32 + delta).clamp(0, last) as usize;
            }
            Page::Disks { rows, cursor, .. } if !rows.is_empty() => {
                let last = rows.len() as i32 - 1;
                *cursor = (*cursor as i32 + delta).clamp(0, last) as usize;
            }
            Page::Disks { .. } => {}
            _ => {}
        }
        Effect::None
    }

    fn scroll_view(&mut self, delta: i32) {
        let rows = self.rows();
        let Page::Viewer {
            opened: Some(view),
            offset,
            hex,
            ..
        } = &mut self.page
        else {
            return;
        };
        let bytes = view.bytes.as_slice();
        let mut next = *offset as usize;
        if *hex {
            if delta < 0 {
                for _ in 0..delta.unsigned_abs() {
                    next = hex::prev_row(next);
                }
            } else {
                for _ in 0..delta as usize {
                    let stepped = hex::next_row(next, bytes.len());
                    if stepped == next {
                        break;
                    }
                    next = stepped;
                }
            }
        } else if delta < 0 {
            next = view_text::rewind_lines(bytes, next, delta.unsigned_abs() as usize);
        } else {
            next = view_text::advance_lines(bytes, next, delta as usize);
            let last = view_text::last_screen(bytes, rows);
            next = next.min(last);
        }
        *offset = next as u64;
    }

    fn home_page(&mut self) -> Effect {
        match &mut self.page {
            Page::Menu { cursor } | Page::Disks { cursor, .. } => *cursor = 0,
            Page::Viewer { offset, .. } => *offset = 0,
            _ => {}
        }
        Effect::None
    }

    fn end_page(&mut self) -> Effect {
        if matches!(self.page, Page::Viewer { .. }) {
            let rows = self.rows();
            if let Page::Viewer {
                opened: Some(view),
                offset,
                hex,
                ..
            } = &mut self.page
            {
                *offset = if *hex {
                    hex::last_screen(view.bytes.len(), rows) as u64
                } else {
                    view_text::last_screen(view.bytes.as_slice(), rows) as u64
                };
            }
            return Effect::None;
        }
        match &mut self.page {
            Page::Menu { cursor } => *cursor = MENU.len() - 1,
            Page::Disks { rows, cursor, .. } => *cursor = rows.len().saturating_sub(1),
            _ => {}
        }
        Effect::None
    }

    fn open_page(&mut self) -> Effect {
        let Page::Menu { cursor } = self.page else {
            return Effect::None;
        };
        match cursor {
            0 => self.close_page(),
            1 => {
                let generation = self.next_probe();
                self.page = Page::System {
                    snapshot: None,
                    loading: true,
                    error: None,
                    generation,
                };
                Effect::LoadSystem { generation }
            }
            2 => {
                let generation = self.next_probe();
                self.page = Page::Disks {
                    rows: Vec::new(),
                    cursor: 0,
                    loading: true,
                    error: None,
                    generation,
                };
                Effect::LoadDisks { generation }
            }
            _ => {
                self.page = Page::Utilities;
                Effect::None
            }
        }
    }

    fn reload_page(&mut self) -> Effect {
        match &self.page {
            Page::System { .. } => {
                let generation = self.next_probe();
                if let Page::System {
                    loading,
                    generation: slot,
                    error,
                    ..
                } = &mut self.page
                {
                    *loading = true;
                    *slot = generation;
                    *error = None;
                }
                Effect::LoadSystem { generation }
            }
            Page::Disks { .. } => {
                let generation = self.next_probe();
                if let Page::Disks {
                    loading,
                    generation: slot,
                    error,
                    ..
                } = &mut self.page
                {
                    *loading = true;
                    *slot = generation;
                    *error = None;
                }
                Effect::LoadDisks { generation }
            }
            _ => Effect::None,
        }
    }

    fn apply_system(&mut self, generation: u64, snapshot: SystemSnapshot) {
        if let Page::System {
            generation: current,
            snapshot: slot,
            loading,
            error,
        } = &mut self.page
            && *current == generation
        {
            *slot = Some(snapshot);
            *loading = false;
            *error = None;
        }
    }

    fn apply_disks(&mut self, generation: u64, volumes: Vec<VolumeSnapshot>) {
        self.volumes = volumes.clone();
        if let Page::Disks {
            generation: current,
            rows,
            loading,
            error,
            cursor,
        } = &mut self.page
            && *current == generation
        {
            *rows = volumes;
            if *cursor >= rows.len() {
                *cursor = rows.len().saturating_sub(1);
            }
            *loading = false;
            *error = None;
        }
    }
}

fn attach_root_drives(panel: &mut Panel) {
    if !scan::is_drive_root(&panel.cwd) {
        panel.entries.retain(|entry| !entry.is_drive);
        return;
    }
    panel.entries.retain(|entry| !entry.is_drive);
    for drive in scan::list_drives() {
        panel.entries.push(FileEntry::drive(&drive));
    }
    panel.sort_entries();
}

fn entry_matches_query(entry: &FileEntry, query: &str) -> bool {
    if entry.is_parent {
        return false;
    }
    if let Some(letter) = entry.drive_letter() {
        let tag = format!("[-{}-]", letter.to_ascii_lowercase());
        return tag.starts_with(query) || letter.to_ascii_lowercase().to_string().starts_with(query);
    }
    entry.display_name().to_lowercase().starts_with(query)
}

impl App {
    fn selected_work_path(&self) -> Option<PathBuf> {
        let panel = &self.panels[self.active];
        let entry = panel.selected()?;
        if entry.is_parent || entry.is_drive {
            None
        } else {
            Some(panel.cwd.join(&entry.name))
        }
    }

    fn ask_mkdir(&mut self) -> Effect {
        self.modal = Modal::Prompt {
            title: "새 폴더 이름".to_string(),
            buffer: String::new(),
            parent: self.panels[self.active].cwd.clone(),
        };
        Effect::None
    }

    fn ask_delete(&mut self) -> Effect {
        let Some(path) = self.selected_work_path() else {
            self.status = "지울 파일이나 폴더를 고르세요".to_string();
            return Effect::None;
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.modal = Modal::Confirm {
            message: format!("{name} 을(를) 지울까요?"),
            job: Job::Delete { path },
        };
        Effect::None
    }

    fn ask_transfer(&mut self, copy: bool) -> Effect {
        let Some(from) = self.selected_work_path() else {
            self.status = "옮길 파일이나 폴더를 고르세요".to_string();
            return Effect::None;
        };
        let to_dir = self.panels[1 - self.active].cwd.clone();
        if from == to_dir.join(from.file_name().unwrap_or_default()) {
            self.status = "같은 폴더로는 복사하거나 옮길 수 없습니다.".to_string();
            return Effect::None;
        }
        let name = from
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let verb = if copy { "복사" } else { "이동" };
        let dest = to_dir.join(from.file_name().unwrap_or_default());
        let job = if copy {
            Job::Copy {
                from,
                to_dir: to_dir.clone(),
                overwrite: dest.exists(),
            }
        } else {
            Job::Move {
                from,
                to_dir: to_dir.clone(),
                overwrite: dest.exists(),
            }
        };
        if dest.exists() {
            self.modal = Modal::Conflict {
                message: format!(
                    "{name} 이(가) 대상 폴더에 이미 있습니다.\n{}\n덮어쓸까요?",
                    dest.display()
                ),
                job,
            };
        } else {
            self.modal = Modal::Confirm {
                message: format!("{name} 을(를)\n{}\n로 {verb}합니다.", to_dir.display()),
                job,
            };
        }
        Effect::None
    }

    fn type_prompt(&mut self, ch: char) -> Effect {
        if ch.is_control() {
            return Effect::None;
        }
        if let Modal::Prompt { buffer, .. } = &mut self.modal
            && buffer.chars().count() < 80
        {
            buffer.push(ch);
        }
        Effect::None
    }

    fn backspace_prompt(&mut self) -> Effect {
        if let Modal::Prompt { buffer, .. } = &mut self.modal {
            buffer.pop();
        }
        Effect::None
    }

    fn submit_modal(&mut self) -> Effect {
        let effect = match &self.modal {
            Modal::Confirm { job, .. } | Modal::Conflict { job, .. } => Effect::Operate(job.clone()),
            Modal::Prompt {
                buffer, parent, ..
            } => Effect::Operate(Job::Mkdir {
                parent: parent.clone(),
                name: buffer.clone(),
            }),
            _ => return Effect::None,
        };
        self.modal = Modal::None;
        self.status = "작업 중…".to_string();
        effect
    }

    fn handle_modal(&mut self, action: Action) -> Effect {
        match action {
            Action::Ignored => Effect::None,
            Action::Type(ch) if matches!(self.modal, Modal::Prompt { .. }) => self.type_prompt(ch),
            Action::Backspace if matches!(self.modal, Modal::Prompt { .. }) => self.backspace_prompt(),
            Action::Open
                if matches!(
                    self.modal,
                    Modal::Confirm { .. } | Modal::Prompt { .. } | Modal::Conflict { .. }
                ) =>
            {
                self.submit_modal()
            }
            Action::Type(ch)
                if matches!(self.modal, Modal::Conflict { .. })
                    && matches!(ch, 'o' | 'O' | 'y' | 'Y') =>
            {
                self.submit_modal()
            }
            Action::Type(ch)
                if matches!(self.modal, Modal::Conflict { .. }) && matches!(ch, 's' | 'S' | 'n' | 'N') =>
            {
                self.modal = Modal::None;
                self.status = "건너뛰었습니다.".to_string();
                Effect::None
            }
            Action::Open | Action::Backspace | Action::Cancel | Action::Parent
                if matches!(self.modal, Modal::Notice { .. }) =>
            {
                self.modal = Modal::None;
                Effect::None
            }
            Action::Quit | Action::Function(10) => Effect::Quit,
            Action::Cancel | Action::Parent => {
                self.modal = Modal::None;
                Effect::None
            }
            Action::Function(1) => {
                self.modal = if matches!(self.modal, Modal::Help) {
                    Modal::None
                } else {
                    Modal::Help
                };
                Effect::None
            }
            Action::Resize { height } => {
                self.set_screen(height);
                Effect::None
            }
            Action::Drives { panel } => self.open_drives(panel),
            Action::Open | Action::Backspace if matches!(self.modal, Modal::Help) => {
                self.modal = Modal::None;
                Effect::None
            }
            other if matches!(self.modal, Modal::Drives(_)) => self.handle_drives(other),
            _ => Effect::None,
        }
    }

    fn handle_drives(&mut self, action: Action) -> Effect {
        match action {
            Action::Move(delta) => {
                if let Modal::Drives(modal) = &mut self.modal {
                    let len = modal.drives.len() as i32;
                    if len > 0 {
                        modal.cursor = (modal.cursor as i32 + delta).clamp(0, len - 1) as usize;
                    }
                }
                Effect::None
            }
            Action::Page(delta) => {
                if let Modal::Drives(modal) = &mut self.modal {
                    let len = modal.drives.len() as i32;
                    if len > 0 {
                        let step = delta.saturating_mul(5);
                        modal.cursor = (modal.cursor as i32 + step).clamp(0, len - 1) as usize;
                    }
                }
                Effect::None
            }
            Action::Home => {
                if let Modal::Drives(modal) = &mut self.modal {
                    modal.cursor = 0;
                }
                Effect::None
            }
            Action::End => {
                if let Modal::Drives(modal) = &mut self.modal {
                    modal.cursor = modal.drives.len().saturating_sub(1);
                }
                Effect::None
            }
            Action::Open => {
                let (panel, path) = match &self.modal {
                    Modal::Drives(modal) => (modal.panel, modal.drives.get(modal.cursor).cloned()),
                    _ => return Effect::None,
                };
                self.modal = Modal::None;
                if let Some(path) = path {
                    self.panels[panel].cwd = path;
                    self.panels[panel].keep_name = None;
                    self.active = panel;
                    self.request_scan(panel)
                } else {
                    Effect::None
                }
            }
            Action::Backspace => {
                self.modal = Modal::None;
                Effect::None
            }
            _ => Effect::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::IoUpdate;

    fn app_with(entries: Vec<FileEntry>) -> App {
        let config = Config::default();
        let mut app = App::new(PathBuf::from("work"), PathBuf::from("other"), &config, None);
        app.panels[0].entries = entries;
        app.panels[0].reindex(true);
        app
    }

    #[test]
    fn cursor_stops_at_ends_and_pages() {
        let mut entries = vec![FileEntry::parent()];
        for index in 0..12 {
            entries.push(FileEntry::synthetic(format!("f{index:02}"), false, 1));
        }
        let mut app = app_with(entries);
        app.list_rows.set(5);
        app.handle(Action::Move(-1));
        assert_eq!(app.panels[0].cursor, 0);
        app.handle(Action::End);
        assert_eq!(app.panels[0].cursor, 12);
        app.handle(Action::Page(-1));
        assert_eq!(app.panels[0].cursor, 7);
        app.handle(Action::Home);
        assert_eq!(app.panels[0].cursor, 0);
        app.handle(Action::Page(1));
        assert_eq!(app.panels[0].cursor, 5);
    }

    #[test]
    fn enter_directory_and_back_remembers_name() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("src", true, 0),
            FileEntry::synthetic("a.txt", false, 4),
        ]);
        app.panels[0].cursor = 1;
        let effect = app.handle(Action::Open);
        match effect {
            Effect::Scan {
                panel,
                path,
                generation,
            } => {
                assert_eq!(panel, 0);
                assert_eq!(path, PathBuf::from("work").join("src"));
                assert_eq!(generation, 1);
            }
            other => panic!("expected scan, got {other:?}"),
        }
        assert!(app.panels[0].loading);
        assert_eq!(app.panels[0].cwd, PathBuf::from("work").join("src"));

        let effect = app.handle(Action::Parent);
        match effect {
            Effect::Scan { path, .. } => assert_eq!(path, PathBuf::from("work")),
            other => panic!("expected scan, got {other:?}"),
        }
        assert_eq!(
            app.panels[0].keep_name.as_deref(),
            Some(std::ffi::OsStr::new("src"))
        );
    }

    #[test]
    fn typeahead_jumps_to_korean_name() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("readme.txt", false, 1),
            FileEntry::synthetic("메모.txt", false, 2),
            FileEntry::synthetic("문서", true, 0),
        ]);
        app.handle(Action::Type('메'));
        assert_eq!(app.panels[0].selected().unwrap().display_name(), "메모.txt");
        app.handle(Action::Type('모'));
        assert_eq!(app.panels[0].selected().unwrap().display_name(), "메모.txt");
    }

    #[test]
    fn hidden_entries_drop_out_of_the_index() {
        let mut hidden = FileEntry::synthetic(".git", true, 0);
        hidden.hidden = true;
        let mut app = app_with(vec![
            FileEntry::parent(),
            hidden,
            FileEntry::synthetic("a.txt", false, 1),
        ]);
        app.show_hidden = false;
        app.panels[0].reindex(false);
        assert_eq!(app.panels[0].filtered_indices.len(), 2);
        assert!(app.panels[0].selected().unwrap().is_parent);
    }

    #[test]
    fn done_update_keeps_the_name_under_the_cursor() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("m", true, 0),
        ]);
        app.panels[0].cursor = 1;
        app.panels[0].generation = 3;
        app.apply_io(IoUpdate::Done {
            panel: 0,
            generation: 3,
            entries: vec![
                FileEntry::parent(),
                FileEntry::synthetic("a", false, 1),
                FileEntry::synthetic("m", true, 0),
            ],
        });
        assert!(!app.panels[0].loading);
        assert_eq!(app.panels[0].selected().unwrap().display_name(), "m");
    }

    #[test]
    fn stale_scan_does_not_replace_the_panel() {
        let mut app = app_with(vec![FileEntry::synthetic("keep", false, 1)]);
        app.panels[0].generation = 2;
        app.apply_io(IoUpdate::Done {
            panel: 0,
            generation: 1,
            entries: vec![FileEntry::synthetic("old", false, 1)],
        });
        assert_eq!(app.panels[0].selected().unwrap().display_name(), "keep");
    }

    #[test]
    fn menu_opens_system_info_and_escape_returns() {
        let mut app = app_with(vec![FileEntry::parent()]);
        assert!(matches!(app.handle(Action::Function(2)), Effect::None));
        assert!(matches!(app.page, Page::Menu { cursor: 0 }));
        app.handle(Action::Move(1));
        let effect = app.handle(Action::Open);
        assert!(matches!(effect, Effect::LoadSystem { generation: 1 }));
        assert!(matches!(
            app.page,
            Page::System {
                loading: true,
                generation: 1,
                ..
            }
        ));
        app.apply_io(IoUpdate::System {
            generation: 1,
            snapshot: crate::inspect::SystemSnapshot {
                computer: "TEST-PC".to_string(),
                user: "me".to_string(),
                os: "Windows 11 빌드 1".to_string(),
                uptime: "1분".to_string(),
                cpu: "Test CPU".to_string(),
                cores: "논리 4".to_string(),
                memory: "1 GB / 2 GB".to_string(),
                memory_bar: "##########----------".to_string(),
            },
        });
        match &app.page {
            Page::System {
                loading, snapshot, ..
            } => {
                assert!(!*loading);
                assert_eq!(snapshot.as_ref().unwrap().computer, "TEST-PC");
            }
            other => panic!("expected system page, got {other:?}"),
        }
        app.handle(Action::Cancel);
        assert!(matches!(app.page, Page::Files));
    }

    #[test]
    fn stale_system_probe_is_ignored() {
        let mut app = app_with(vec![FileEntry::parent()]);
        app.page = Page::System {
            snapshot: None,
            loading: true,
            error: None,
            generation: 2,
        };
        app.apply_io(IoUpdate::System {
            generation: 1,
            snapshot: crate::inspect::SystemSnapshot {
                computer: "OLD".to_string(),
                user: String::new(),
                os: String::new(),
                uptime: String::new(),
                cpu: String::new(),
                cores: String::new(),
                memory: String::new(),
                memory_bar: String::new(),
            },
        });
        match &app.page {
            Page::System { snapshot, .. } => assert!(snapshot.is_none()),
            other => panic!("expected system page, got {other:?}"),
        }
    }

    #[test]
    fn mkdir_prompt_submits_the_typed_name() {
        let mut app = app_with(vec![FileEntry::parent()]);
        app.handle(Action::Function(7));
        for ch in ['b', 'o', 'x'] {
            app.handle(Action::Type(ch));
        }
        match app.handle(Action::Open) {
            Effect::Operate(Job::Mkdir { name, parent }) => {
                assert_eq!(name, "box");
                assert_eq!(parent, PathBuf::from("work"));
            }
            other => panic!("expected mkdir, got {other:?}"),
        }
    }

    #[test]
    fn delete_needs_a_real_entry() {
        let mut app = app_with(vec![FileEntry::parent()]);
        assert!(matches!(app.handle(Action::Function(8)), Effect::None));
        assert!(matches!(app.modal, Modal::None));
        assert!(app.status.contains("고르"));
    }

    #[test]
    fn help_and_quit_keys() {
        let mut app = app_with(vec![FileEntry::parent()]);
        assert!(matches!(app.handle(Action::Function(1)), Effect::None));
        assert!(matches!(app.modal, Modal::Help));
        assert!(matches!(app.handle(Action::Function(10)), Effect::Quit));
    }

    #[test]
    fn enter_opens_text_documents_in_the_editor() {
        for name in ["a.txt", "trace.LOG", "readme.md"] {
            let mut app = app_with(vec![
                FileEntry::parent(),
                FileEntry::synthetic(name, false, 1),
            ]);
            app.panels[0].cursor = 1;
            match app.handle(Action::Open) {
                Effect::Edit { path } => {
                    assert_eq!(path, PathBuf::from("work").join(name));
                }
                other => panic!("expected edit for {name}, got {other:?}"),
            }
            assert_eq!(app.panels[0].cwd, PathBuf::from("work"));
            assert!(matches!(app.modal, Modal::None));
        }
    }

    #[test]
    fn f4_opens_text_documents_in_the_editor() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("메모.txt", false, 2),
        ]);
        app.panels[0].cursor = 1;
        match app.handle(Action::Function(4)) {
            Effect::Edit { path } => {
                assert_eq!(path, PathBuf::from("work").join("메모.txt"));
            }
            other => panic!("expected edit, got {other:?}"),
        }
    }

    #[test]
    fn other_files_show_unsupported_popup() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("setup.exe", false, 8),
        ]);
        app.panels[0].cursor = 1;
        assert_eq!(app.handle(Action::Open), Effect::None);
        assert!(
            matches!(&app.modal, Modal::Notice { message } if message == "지원하지 않습니다.")
        );
        app.handle(Action::Cancel);
        assert!(matches!(app.modal, Modal::None));

        app.modal = Modal::None;
        assert_eq!(app.handle(Action::Function(4)), Effect::None);
        assert!(
            matches!(&app.modal, Modal::Notice { message } if message == "지원하지 않습니다.")
        );
    }

    #[test]
    fn refresh_both_keeps_the_selected_name() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("note.txt", false, 1),
        ]);
        app.panels[0].cursor = 1;
        app.refresh_both();
        assert_eq!(
            app.panels[0].keep_name.as_deref(),
            Some(std::ffi::OsStr::new("note.txt"))
        );
        assert_eq!(app.take_pending_scans(), vec![0, 1]);
    }

    #[test]
    fn f4_on_a_folder_is_unsupported() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("문서", true, 0),
        ]);
        app.panels[0].cursor = 1;
        assert_eq!(app.handle(Action::Function(4)), Effect::None);
        assert!(
            matches!(&app.modal, Modal::Notice { message } if message == "지원하지 않습니다.")
        );
        assert_eq!(app.panels[0].cwd, PathBuf::from("work"));
    }

    #[cfg(windows)]
    #[test]
    fn back_at_drive_root_opens_drives() {
        let config = Config::default();
        let mut app = App::new(PathBuf::from(r"C:\"), PathBuf::from(r"C:\"), &config, None);
        let effect = app.handle(Action::Parent);
        assert_eq!(effect, Effect::None);
        assert!(matches!(app.modal, Modal::Drives(_)));
    }

    #[cfg(windows)]
    #[test]
    fn drive_root_lists_and_opens_drives() {
        let config = Config::default();
        let mut app = App::new(PathBuf::from(r"C:\"), PathBuf::from(r"D:\"), &config, None);
        app.panels[0].generation = 1;
        app.apply_io(IoUpdate::Done {
            panel: 0,
            generation: 1,
            entries: vec![FileEntry::synthetic("Windows", true, 0)],
        });
        assert!(
            app.panels[0]
                .entries
                .iter()
                .any(|entry| entry.is_drive && entry.stem() == "[-D-]")
        );
        let drive_pos = app.panels[0]
            .filtered_indices
            .iter()
            .position(|&index| app.panels[0].entries[index].stem() == "[-D-]")
            .unwrap();
        app.panels[0].cursor = drive_pos;
        match app.handle(Action::Open) {
            Effect::Scan { path, .. } => assert_eq!(path, PathBuf::from(r"D:\")),
            other => panic!("expected drive scan, got {other:?}"),
        }
        assert_eq!(app.panels[0].cwd, PathBuf::from(r"D:\"));
        assert!(matches!(app.handle(Action::Function(5)), Effect::None));
        assert!(app.status.contains("고르"));
    }

    #[test]
    fn operated_refresh_keeps_the_selected_name() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("note.txt", false, 1),
        ]);
        app.panels[0].cursor = 1;
        app.apply_io(IoUpdate::Operated {
            message: "복사했습니다".to_string(),
            refresh: true,
        });
        assert_eq!(
            app.panels[0].keep_name.as_deref(),
            Some(std::ffi::OsStr::new("note.txt"))
        );
        assert_eq!(app.take_pending_scans(), vec![0, 1]);
    }

    #[test]
    fn missing_keep_name_stays_near_the_old_row() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("a.txt", false, 1),
            FileEntry::synthetic("b.txt", false, 1),
            FileEntry::synthetic("c.txt", false, 1),
        ]);
        app.panels[0].cursor = 2;
        app.panels[0].keep_name = Some(std::ffi::OsString::from("b.txt"));
        app.panels[0].keep_cursor = Some(2);
        app.panels[0].generation = 4;
        let _ = app.request_scan(0);
        app.apply_io(IoUpdate::Done {
            panel: 0,
            generation: app.panels[0].generation,
            entries: vec![
                FileEntry::parent(),
                FileEntry::synthetic("a.txt", false, 1),
                FileEntry::synthetic("c.txt", false, 1),
            ],
        });
        assert_eq!(app.panels[0].selected().unwrap().display_name(), "c.txt");
    }

    #[test]
    fn f9_cycles_sort_and_keeps_the_name() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("b.txt", false, 30),
            FileEntry::synthetic("a.log", false, 10),
        ]);
        app.panels[0].cursor = 1;
        let keep = app.panels[0].selected().unwrap().display_name();
        app.handle(Action::Function(9));
        assert_eq!(app.panels[0].sort, crate::fs::entry::SortKey::Ext);
        assert_eq!(app.panels[0].selected().unwrap().display_name(), keep);
        assert!(app.status.contains("확장자"), "{}", app.status);
        app.handle(Action::Function(9));
        assert_eq!(app.panels[0].sort, crate::fs::entry::SortKey::Size);
        assert_eq!(
            app.panels[0].entries[1].display_name(),
            "a.log",
            "size sort should put the smaller file first"
        );
    }

    #[test]
    fn f3_opens_the_viewer_for_a_file() {
        let mut app = app_with(vec![
            FileEntry::parent(),
            FileEntry::synthetic("note.txt", false, 4),
        ]);
        app.panels[0].cursor = 1;
        match app.handle(Action::Function(3)) {
            Effect::OpenView { path, generation } => {
                assert_eq!(path, PathBuf::from("work").join("note.txt"));
                assert_eq!(generation, 1);
            }
            other => panic!("expected viewer open, got {other:?}"),
        }
        assert!(matches!(app.page, Page::Viewer { loading: true, .. }));
        app.apply_io(IoUpdate::ViewReady {
            generation: 1,
            view: crate::viewer::OpenedView::from_bytes(
                PathBuf::from("work").join("note.txt"),
                b"hello\nworld\n".to_vec(),
            ),
        });
        match &app.page {
            Page::Viewer {
                loading,
                opened: Some(view),
                hex,
                ..
            } => {
                assert!(!*loading);
                assert!(!*hex);
                assert_eq!(view.bytes.as_slice(), b"hello\nworld\n");
            }
            _ => panic!("expected loaded viewer"),
        }
        app.handle(Action::Type('h'));
        assert!(matches!(app.page, Page::Viewer { hex: true, .. }));
        app.handle(Action::Cancel);
        assert!(matches!(app.page, Page::Files));
    }

    #[test]
    fn copy_asks_before_overwriting_an_existing_name() {
        let root = std::env::temp_dir().join(format!(
            "mdir-next-clash-{}",
            std::process::id()
        ));
        let left = root.join("left");
        let right = root.join("right");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&left).unwrap();
        std::fs::create_dir_all(&right).unwrap();
        std::fs::write(left.join("note.txt"), b"new").unwrap();
        std::fs::write(right.join("note.txt"), b"old").unwrap();
        let config = Config::default();
        let mut app = App::new(left, right, &config, None);
        app.panels[0].entries = vec![
            FileEntry::parent(),
            FileEntry::synthetic("note.txt", false, 3),
        ];
        app.panels[0].reindex(true);
        app.panels[0].cursor = 1;
        app.handle(Action::Function(5));
        assert!(matches!(app.modal, Modal::Conflict { .. }));
        app.handle(Action::Type('s'));
        assert!(matches!(app.modal, Modal::None));
        assert!(app.status.contains("건너뛰"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
