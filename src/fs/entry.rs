use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::time::SystemTime;

/// 패널에 한 줄로 올라가는 가벼운 항목.
/// 전체 경로는 패널의 현재 폴더와 이름을 붙여 만든다.
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: OsString,
    pub is_dir: bool,
    pub is_parent: bool,
    pub is_drive: bool,
    pub is_symlink: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Name,
    Ext,
    Size,
    Date,
}

impl SortKey {
    pub fn next(self) -> Self {
        match self {
            Self::Name => Self::Ext,
            Self::Ext => Self::Size,
            Self::Size => Self::Date,
            Self::Date => Self::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "이름",
            Self::Ext => "확장자",
            Self::Size => "크기",
            Self::Date => "날짜",
        }
    }

    pub fn cmp(self, a: &FileEntry, b: &FileEntry) -> Ordering {
        let grouped = group_cmp(a, b);
        if grouped != Ordering::Equal {
            return grouped;
        }
        match self {
            Self::Name => FileEntry::cmp_names_only(a, b),
            Self::Ext => a
                .extension()
                .cmp(&b.extension())
                .then_with(|| FileEntry::cmp_names_only(a, b)),
            Self::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| FileEntry::cmp_names_only(a, b)),
            Self::Date => a
                .modified
                .cmp(&b.modified)
                .then_with(|| FileEntry::cmp_names_only(a, b)),
        }
    }
}

fn group_cmp(a: &FileEntry, b: &FileEntry) -> Ordering {
    match (a.is_parent, b.is_parent) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    match (a.is_dir, b.is_dir) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    match (a.is_drive, b.is_drive) {
        (false, true) => Ordering::Less,
        (true, false) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

fn cmp_names_os(a: &OsStr, b: &OsStr) -> Ordering {
    cmp_names(a, b).then_with(|| cmp_names_raw(a, b))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Parent,
    Drive,
    Directory,
    Exec,
    Com,
    Batch,
    Archive,
    System,
    Document,
    Plain,
}

impl FileEntry {
    pub fn parent() -> Self {
        Self {
            name: OsString::from(".."),
            is_dir: true,
            is_parent: true,
            is_drive: false,
            is_symlink: false,
            hidden: false,
            size: 0,
            modified: None,
        }
    }

    pub fn drive(root: &std::path::Path) -> Self {
        Self {
            name: root.as_os_str().to_os_string(),
            is_dir: false,
            is_parent: false,
            is_drive: true,
            is_symlink: false,
            hidden: false,
            size: 0,
            modified: None,
        }
    }

    #[cfg(test)]
    pub fn synthetic(name: impl Into<OsString>, is_dir: bool, size: u64) -> Self {
        Self {
            name: name.into(),
            is_dir,
            is_parent: false,
            is_drive: false,
            is_symlink: false,
            hidden: false,
            size,
            modified: None,
        }
    }

    pub fn drive_letter(&self) -> Option<char> {
        if !self.is_drive {
            return None;
        }
        self.display_name()
            .chars()
            .next()
            .map(|ch| ch.to_ascii_uppercase())
    }

    pub fn drive_root(&self) -> Option<std::path::PathBuf> {
        self.is_drive
            .then(|| std::path::PathBuf::from(self.name.clone()))
    }

    pub fn display_name(&self) -> String {
        self.name
            .to_string_lossy()
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect()
    }

    pub fn kind(&self) -> EntryKind {
        if self.is_parent {
            return EntryKind::Parent;
        }
        if self.is_drive {
            return EntryKind::Drive;
        }
        if self.is_dir {
            return EntryKind::Directory;
        }
        match self.extension().as_str() {
            "EXE" => EntryKind::Exec,
            "COM" => EntryKind::Com,
            "BAT" | "CMD" | "BTM" => EntryKind::Batch,
            "ZIP" | "RAR" | "7Z" | "ARJ" | "LZH" | "GZ" | "TGZ" | "TAR" | "CAB" | "ISO" => {
                EntryKind::Archive
            }
            "SYS" | "DLL" | "DRV" | "386" => EntryKind::System,
            "TXT" | "MD" | "DOC" | "DOCX" | "HWP" | "PDF" | "RTF" => EntryKind::Document,
            _ => EntryKind::Plain,
        }
    }

    pub fn stem(&self) -> String {
        if self.is_parent {
            return "..".to_string();
        }
        if let Some(letter) = self.drive_letter() {
            return format!("[-{letter}-]");
        }
        let name = self.display_name();
        if self.is_dir {
            return name;
        }
        match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => stem.to_string(),
            _ => name,
        }
    }

    pub fn extension(&self) -> String {
        if self.is_dir || self.is_drive {
            return String::new();
        }
        let name = self.display_name();
        match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.to_ascii_uppercase(),
            _ => String::new(),
        }
    }

    /// F4와 Enter로 Microsoft Edit에 넘길 수 있는 문서.
    pub fn is_editable_text(&self) -> bool {
        if self.is_dir || self.is_parent || self.is_drive {
            return false;
        }
        matches!(self.extension().as_str(), "TXT" | "LOG" | "MD")
    }

    pub fn type_label(&self) -> String {
        if self.is_parent {
            return "[UpDir]".to_string();
        }
        if self.is_drive {
            return "[Drive]".to_string();
        }
        if self.is_dir {
            return "[SubDir]".to_string();
        }
        self.extension()
    }

    /// 상위 항목, 폴더, 파일 순. 같은 종류는 대소문자 없이 이름순.
    pub fn cmp(a: &Self, b: &Self) -> Ordering {
        SortKey::Name.cmp(a, b)
    }

    fn cmp_names_only(a: &Self, b: &Self) -> Ordering {
        cmp_names_os(&a.name, &b.name)
    }
}

pub fn format_size(entry: &FileEntry) -> String {
    if entry.is_dir || entry.is_drive {
        return format!("{:>8}", "");
    }
    let text = human_size(entry.size);
    if text.len() > 8 {
        text.chars().take(8).collect()
    } else {
        format!("{text:>8}")
    }
}

fn human_size(size: u64) -> String {
    const K: u64 = 1024;
    if size < K {
        return size.to_string();
    }
    let (value, unit) = if size < K * K {
        (size as f64 / K as f64, "K")
    } else if size < K * K * K {
        (size as f64 / (K * K) as f64, "M")
    } else if size < K * K * K * K {
        (size as f64 / (K * K * K) as f64, "G")
    } else {
        (size as f64 / (K * K * K * K) as f64, "T")
    };
    if value >= 10.0 {
        format!("{value:.0}{unit}")
    } else {
        format!("{value:.1}{unit}")
    }
}

pub fn format_date(modified: Option<SystemTime>) -> String {
    let Some(modified) = modified else {
        return " ".repeat(8);
    };
    let local = chrono::DateTime::<chrono::Local>::from(modified);
    local.format("%y-%m-%d").to_string()
}

pub fn format_clock(modified: Option<SystemTime>) -> String {
    let Some(modified) = modified else {
        return " ".repeat(5);
    };
    let local = chrono::DateTime::<chrono::Local>::from(modified);
    local.format("%H:%M").to_string()
}

#[cfg(windows)]
fn cmp_names(a: &OsStr, b: &OsStr) -> Ordering {
    use std::os::windows::ffi::OsStrExt;
    a.encode_wide()
        .map(fold_unit)
        .cmp(b.encode_wide().map(fold_unit))
}

#[cfg(not(windows))]
fn cmp_names(a: &OsStr, b: &OsStr) -> Ordering {
    use std::os::unix::ffi::OsStrExt;
    a.as_bytes()
        .iter()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(b.as_bytes().iter().map(|byte| byte.to_ascii_lowercase()))
}

#[cfg(windows)]
fn fold_unit(unit: u16) -> u16 {
    if (b'A' as u16) <= unit && unit <= (b'Z' as u16) {
        unit + 32
    } else {
        unit
    }
}

#[cfg(windows)]
fn cmp_names_raw(a: &OsStr, b: &OsStr) -> Ordering {
    use std::os::windows::ffi::OsStrExt;
    a.encode_wide().cmp(b.encode_wide())
}

#[cfg(not(windows))]
fn cmp_names_raw(a: &OsStr, b: &OsStr) -> Ordering {
    use std::os::unix::ffi::OsStrExt;
    a.as_bytes().cmp(b.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_puts_parent_then_dirs_then_files() {
        let mut entries = [
            FileEntry::synthetic("b.txt", false, 2),
            FileEntry::synthetic("a.txt", false, 1),
            FileEntry::parent(),
            FileEntry::synthetic("zeta", true, 0),
            FileEntry::synthetic("Alpha", true, 0),
        ];
        entries.sort_by(FileEntry::cmp);
        let names: Vec<_> = entries.iter().map(FileEntry::display_name).collect();
        assert_eq!(names, vec!["..", "Alpha", "zeta", "a.txt", "b.txt"]);

        let mut with_drive = [
            FileEntry::drive(std::path::Path::new(r"D:\")),
            FileEntry::synthetic("a.txt", false, 1),
            FileEntry::synthetic("Docs", true, 0),
            FileEntry::parent(),
        ];
        with_drive.sort_by(FileEntry::cmp);
        assert!(with_drive[0].is_parent);
        assert!(with_drive[1].is_dir);
        assert!(!with_drive[2].is_dir && !with_drive[2].is_drive);
        assert!(with_drive[3].is_drive);
    }

    #[test]
    fn sort_keys_reorder_files_after_folders() {
        let mut entries = [
            FileEntry::synthetic("b.txt", false, 30),
            FileEntry::synthetic("a.log", false, 10),
            FileEntry::synthetic("c.md", false, 20),
            FileEntry::synthetic("Docs", true, 0),
            FileEntry::parent(),
        ];
        entries.sort_by(|a, b| SortKey::Ext.cmp(a, b));
        let names: Vec<_> = entries.iter().map(FileEntry::display_name).collect();
        assert_eq!(names, vec!["..", "Docs", "a.log", "c.md", "b.txt"]);
        entries.sort_by(|a, b| SortKey::Size.cmp(a, b));
        let names: Vec<_> = entries.iter().map(FileEntry::display_name).collect();
        assert_eq!(names, vec!["..", "Docs", "a.log", "c.md", "b.txt"]);
        assert_eq!(SortKey::Name.next(), SortKey::Ext);
        assert_eq!(SortKey::Date.next(), SortKey::Name);
        assert_eq!(SortKey::Size.label(), "크기");
    }

    #[test]
    fn size_column_is_eight_wide() {
        let dir = FileEntry::synthetic("d", true, 0);
        let small = FileEntry::synthetic("f", false, 12);
        let mega = FileEntry::synthetic("f", false, 12 * 1024 * 1024);
        assert_eq!(format_size(&dir).chars().count(), 8);
        assert_eq!(format_size(&small).chars().count(), 8);
        assert_eq!(format_size(&mega).chars().count(), 8);
        assert!(format_size(&dir).trim().is_empty());
        assert!(format_size(&mega).contains('M'));
    }

    #[test]
    fn splits_name_and_marks_directories() {
        let file = FileEntry::synthetic("메모.txt", false, 12);
        let dir = FileEntry::synthetic("문서", true, 0);
        assert_eq!(file.stem(), "메모");
        assert_eq!(file.extension(), "TXT");
        assert_eq!(file.type_label(), "TXT");
        assert_eq!(dir.type_label(), "[SubDir]");
        assert_eq!(FileEntry::parent().type_label(), "[UpDir]");
        let drive = FileEntry::drive(std::path::Path::new(r"C:\"));
        assert_eq!(drive.stem(), "[-C-]");
        assert_eq!(drive.type_label(), "[Drive]");
        assert_eq!(drive.kind(), EntryKind::Drive);
        assert_eq!(file.kind(), EntryKind::Document);
        assert!(file.is_editable_text());
        assert!(FileEntry::synthetic("app.LOG", false, 1).is_editable_text());
        assert!(FileEntry::synthetic("readme.md", false, 1).is_editable_text());
        assert!(!FileEntry::synthetic("setup.exe", false, 1).is_editable_text());
        assert!(!dir.is_editable_text());
        assert_eq!(
            FileEntry::synthetic("setup.exe", false, 1).kind(),
            EntryKind::Exec
        );
        assert_eq!(
            FileEntry::synthetic("auto.bat", false, 1).kind(),
            EntryKind::Batch
        );
        assert_eq!(
            FileEntry::synthetic("pack.zip", false, 1).kind(),
            EntryKind::Archive
        );
    }

    #[test]
    fn date_and_time_columns_keep_width() {
        assert_eq!(format_date(None).chars().count(), 8);
        assert_eq!(format_clock(None).chars().count(), 5);
        let stamp = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        assert_eq!(format_date(Some(stamp)).chars().count(), 8);
        assert_eq!(format_clock(Some(stamp)).chars().count(), 5);
        assert!(format_date(Some(stamp)).contains('-'));
    }
}
