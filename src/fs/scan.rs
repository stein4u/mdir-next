use jwalk::{Parallelism, WalkDir};
use rayon::prelude::*;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::entry::FileEntry;

const FIRST_CHUNK: usize = 100;
const NEXT_CHUNK: usize = 400;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WalkControl {
    Continue,
    Stop,
}

/// 한 폴더의 바로 아래 항목만 읽는다. 더 깊은 파일은 들어가지 않는다.
pub fn visit_children(
    path: &Path,
    mut on_entry: impl FnMut(FileEntry) -> WalkControl,
) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|err| format!("폴더를 열 수 없습니다: {err}"))?;
    if !meta.is_dir() {
        return Err("폴더가 아닙니다".to_string());
    }

    // 한 폴더를 읽을 때는 스레드를 더 붙여도 빨라지지 않는다.
    // jwalk 문서와 같이, 이 경우는 호출한 I/O 스레드에서 순서대로 읽는다.
    let walk = WalkDir::new(path)
        .min_depth(1)
        .max_depth(1)
        .skip_hidden(false)
        .follow_links(false)
        .parallelism(Parallelism::Serial);

    let mut seen = false;
    let mut first_error: Option<String> = None;
    for item in walk {
        match item {
            Ok(entry) => {
                let Some(file) = map_entry(&entry) else {
                    continue;
                };
                seen = true;
                if on_entry(file) == WalkControl::Stop {
                    return Ok(());
                }
            }
            Err(err) => {
                if first_error.is_none() {
                    first_error = Some(err.to_string());
                }
            }
        }
    }

    if !seen && let Some(err) = first_error {
        return Err(format!("폴더를 열 수 없습니다: {err}"));
    }
    Ok(())
}

#[cfg(test)]
pub fn collect_children(path: &Path) -> Result<Vec<FileEntry>, String> {
    let mut entries = Vec::new();
    if path.parent().is_some() {
        entries.push(FileEntry::parent());
    }
    visit_children(path, |entry| {
        entries.push(entry);
        WalkControl::Continue
    })?;
    entries.par_sort_by(FileEntry::cmp);
    Ok(entries)
}

/// 처음 100개, 이후 400개씩 `on_chunk`로 보내고, 마지막에 정렬된 전체 목록을 돌려준다.
/// 세대 번호가 바뀌면 남은 항목을 읽지 않는다.
pub fn stream_children(
    path: &Path,
    latest: &AtomicU64,
    generation: u64,
    mut on_chunk: impl FnMut(Vec<FileEntry>),
) -> Result<Vec<FileEntry>, String> {
    let mut all = Vec::new();
    let mut batch = Vec::new();
    let mut sent_batches = 0usize;

    let result = visit_children(path, |entry| {
        if latest.load(Ordering::Relaxed) != generation {
            return WalkControl::Stop;
        }
        batch.push(entry);
        let limit = if sent_batches == 0 {
            FIRST_CHUNK
        } else {
            NEXT_CHUNK
        };
        if batch.len() >= limit {
            all.extend(batch.iter().cloned());
            on_chunk(std::mem::take(&mut batch));
            sent_batches += 1;
        }
        WalkControl::Continue
    });

    if latest.load(Ordering::Relaxed) != generation {
        return Ok(Vec::new());
    }
    result?;

    if !batch.is_empty() {
        all.extend(batch.iter().cloned());
        on_chunk(batch);
    }

    if path.parent().is_some() {
        all.insert(0, FileEntry::parent());
    }
    all.par_sort_by(FileEntry::cmp);
    Ok(all)
}

fn map_entry(entry: &jwalk::DirEntry<((), ())>) -> Option<FileEntry> {
    let name = entry.file_name();
    if name == "." || name == ".." {
        return None;
    }
    let is_symlink = entry.path_is_symlink();
    let followed = if is_symlink {
        fs::metadata(entry.path()).ok()
    } else {
        None
    };
    let meta = followed.or_else(|| entry.metadata().ok());
    let is_dir = meta
        .as_ref()
        .map(Metadata::is_dir)
        .unwrap_or_else(|| entry.file_type().is_dir());
    let size = if is_dir {
        0
    } else {
        meta.as_ref().map(Metadata::len).unwrap_or(0)
    };
    let modified = meta.as_ref().and_then(|meta| meta.modified().ok());
    let hidden = is_hidden(name, meta.as_ref());
    Some(FileEntry {
        name: name.to_os_string(),
        is_dir,
        is_parent: false,
        is_drive: false,
        is_symlink,
        hidden,
        size,
        modified,
    })
}

#[cfg(windows)]
fn is_hidden(name: &std::ffi::OsStr, meta: Option<&Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    let attr_hidden = meta
        .map(|meta| meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
        .unwrap_or(false);
    attr_hidden || name.to_string_lossy().starts_with('.')
}

#[cfg(not(windows))]
fn is_hidden(name: &std::ffi::OsStr, _meta: Option<&Metadata>) -> bool {
    name.to_string_lossy().starts_with('.')
}

pub fn is_drive_root(path: &Path) -> bool {
    path.is_absolute() && path.parent().is_none()
}

pub fn list_drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetLogicalDrives() -> u32;
        }
        let mask = unsafe { GetLogicalDrives() };
        (0..26u32)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| {
                let letter = char::from(b'A' + bit as u8);
                PathBuf::from(format!("{letter}:\\"))
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

pub fn absolutize(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    }
}

#[cfg(test)]
fn scratch(label: &str) -> PathBuf {
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "mdir-next-{}-{}-{}",
        std::process::id(),
        label,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_level_and_sorts() {
        let root = scratch("scan");
        fs::write(root.join("b.txt"), b"b").unwrap();
        fs::write(root.join("a.txt"), b"a").unwrap();
        fs::write(root.join("한글.txt"), "안녕".as_bytes()).unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("nested.txt"), b"n").unwrap();

        let entries = collect_children(&root).unwrap();
        let names: Vec<_> = entries.iter().map(FileEntry::display_name).collect();
        assert_eq!(names.first().map(String::as_str), Some(".."));
        assert!(names.iter().any(|name| name == "sub"));
        assert!(names.iter().any(|name| name == "한글.txt"));
        assert!(!names.iter().any(|name| name == "nested.txt"));
        assert!(
            entries
                .iter()
                .find(|e| e.display_name() == "sub")
                .unwrap()
                .is_dir
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn file_is_not_a_folder() {
        let root = scratch("file");
        let file = root.join("note.txt");
        fs::write(&file, b"x").unwrap();
        let err = collect_children(&file).unwrap_err();
        assert!(err.contains("폴더가 아닙니다"));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn windows_drives_look_like_roots() {
        let drives = list_drives();
        assert!(!drives.is_empty(), "GetLogicalDrives returned no drives");
        assert!(drives.iter().all(|drive| {
            let text = drive.display().to_string();
            text.len() == 3 && text.ends_with(":\\")
        }));
    }
}
