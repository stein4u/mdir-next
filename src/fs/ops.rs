//! 복사, 이동, 삭제, 새 폴더.
//! 드라이브 루트와 Windows 폴더는 거절한다.
//! 디스크 검사나 조각 모음은 [`super::safety`]에 있다.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Mkdir { parent: PathBuf, name: String },
    Copy {
        from: PathBuf,
        to_dir: PathBuf,
        overwrite: bool,
    },
    Move {
        from: PathBuf,
        to_dir: PathBuf,
        overwrite: bool,
    },
    Delete { path: PathBuf },
}

pub fn perform(job: &Job) -> Result<String, String> {
    match job {
        Job::Mkdir { parent, name } => {
            let name = checked_name(name)?;
            let path = parent.join(&name);
            ensure_writable(&path)?;
            fs::create_dir(&path).map_err(|error| format!("폴더를 만들지 못했습니다: {error}"))?;
            Ok(format!("{name} 폴더를 만들었습니다"))
        }
        Job::Copy {
            from,
            to_dir,
            overwrite,
        } => {
            ensure_transfer(from, to_dir)?;
            let dest = destination(from, to_dir)?;
            ensure_writable(&dest)?;
            prepare_dest(&dest, *overwrite)?;
            copy_recursive(from, &dest).map_err(|error| format!("복사하지 못했습니다: {error}"))?;
            Ok(format!(
                "{} 을(를) 복사했습니다",
                from.file_name().unwrap_or_default().to_string_lossy()
            ))
        }
        Job::Move {
            from,
            to_dir,
            overwrite,
        } => {
            ensure_transfer(from, to_dir)?;
            let dest = destination(from, to_dir)?;
            ensure_writable(&dest)?;
            ensure_writable(from)?;
            prepare_dest(&dest, *overwrite)?;
            move_path(from, &dest).map_err(|error| format!("이동하지 못했습니다: {error}"))?;
            Ok(format!(
                "{} 을(를) 옮겼습니다",
                from.file_name().unwrap_or_default().to_string_lossy()
            ))
        }
        Job::Delete { path } => {
            ensure_writable(path)?;
            delete_path(path).map_err(|error| format!("지우지 못했습니다: {error}"))?;
            Ok(format!(
                "{} 을(를) 지웠습니다",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
        }
    }
}

pub fn checked_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("이름을 입력하세요".to_string());
    }
    if trimmed.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("이름에 쓸 수 없는 문자가 있습니다".to_string());
    }
    Ok(trimmed.to_string())
}

fn destination(from: &Path, to_dir: &Path) -> Result<PathBuf, String> {
    let name = from
        .file_name()
        .ok_or_else(|| "파일 이름이 없습니다".to_string())?;
    let from_full = lexical_absolute(from);
    let to_full = lexical_absolute(to_dir);
    if to_full.starts_with(&from_full) {
        return Err("폴더를 자기 안으로 넣을 수 없습니다".to_string());
    }
    Ok(to_full.join(name))
}

fn ensure_transfer(from: &Path, to_dir: &Path) -> Result<(), String> {
    if is_protected(from) && from.file_name().is_none() {
        return Err("드라이브 전체는 복사하거나 옮길 수 없습니다".to_string());
    }
    if !to_dir.is_dir() {
        return Err("대상 폴더를 열 수 없습니다".to_string());
    }
    Ok(())
}

fn ensure_writable(path: &Path) -> Result<(), String> {
    if is_protected(path) {
        Err("시스템 폴더는 바꿀 수 없습니다".to_string())
    } else {
        Ok(())
    }
}

pub fn is_protected(path: &Path) -> bool {
    let full = lexical_absolute(path);
    let mut names = Vec::new();
    for component in full.components() {
        if let Component::Normal(name) = component {
            names.push(name.to_string_lossy().to_ascii_lowercase());
        }
    }
    names.is_empty() || names.first().is_some_and(|name| name == "windows")
}

fn prepare_dest(dest: &Path, overwrite: bool) -> Result<(), String> {
    if !dest.exists() {
        return Ok(());
    }
    if !overwrite {
        return Err("같은 이름이 있습니다".to_string());
    }
    let metadata = fs::symlink_metadata(dest).map_err(|error| format!("대상을 확인하지 못했습니다: {error}"))?;
    if metadata.is_dir() {
        fs::remove_dir_all(dest).map_err(|error| format!("기존 폴더를 바꾸지 못했습니다: {error}"))?;
    } else {
        fs::remove_file(dest).map_err(|error| format!("기존 파일을 바꾸지 못했습니다: {error}"))?;
    }
    Ok(())
}

fn copy_recursive(source: &Path, dest: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, dest).map(|_| ())
    }
}

fn move_path(source: &Path, dest: &Path) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(source, dest) {
        Ok(()) => Ok(()),
        Err(error) if is_cross_device(&error) => {
            copy_recursive(source, dest)?;
            delete_path(source)
        }
        Err(_) => {
            // 같은 드라이브에서도 잠금 때문에 rename이 실패하면 복사 후 삭제로 옮긴다.
            copy_recursive(source, dest)?;
            delete_path(source)
        }
    }
}

fn is_cross_device(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::CrossesDevices || error.raw_os_error() == Some(17)
}

fn delete_path(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn lexical_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(std::path::MAIN_SEPARATOR_STR),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(piece) => out.push(piece),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::safety::SandboxRoot;

    #[test]
    fn system_locations_are_protected() {
        assert!(is_protected(Path::new(r"C:\")));
        assert!(is_protected(Path::new(r"C:\Windows\System32")));
        assert!(!is_protected(Path::new(r"C:\Users\someone\notes")));
        assert!(is_protected(Path::new(r"D:\")));
        assert!(!is_protected(Path::new(r"D:\note.txt")));
        assert!(!is_protected(Path::new(r"E:\folder")));
    }

    #[test]
    fn destination_can_land_on_another_drive_root() {
        let dest = destination(Path::new(r"C:\Users\me\note.txt"), Path::new(r"D:\")).unwrap();
        assert_eq!(dest, PathBuf::from(r"D:\note.txt"));
        let nested = destination(Path::new(r"C:\box"), Path::new(r"E:\inbox")).unwrap();
        assert_eq!(nested, PathBuf::from(r"E:\inbox\box"));
    }

    #[test]
    fn rejects_empty_and_unsafe_names() {
        assert!(checked_name("  ").is_err());
        assert!(checked_name("..").is_err());
        assert!(checked_name("a/b").is_err());
        assert_eq!(checked_name(" 새폴더 ").unwrap(), "새폴더");
    }

    #[test]
    fn sandbox_mkdir_copy_move_delete() {
        let root = SandboxRoot::create("ops").unwrap();
        let left = root.path().join("left");
        let right = root.path().join("right");
        fs::create_dir(&left).unwrap();
        fs::create_dir(&right).unwrap();
        fs::write(left.join("note.txt"), b"hello").unwrap();

        perform(&Job::Mkdir {
            parent: left.clone(),
            name: "box".to_string(),
        })
        .unwrap();
        assert!(left.join("box").is_dir());

        perform(&Job::Copy {
            from: left.join("note.txt"),
            to_dir: right.clone(),
            overwrite: false,
        })
        .unwrap();
        assert_eq!(fs::read(right.join("note.txt")).unwrap(), b"hello");

        perform(&Job::Move {
            from: left.join("box"),
            to_dir: right.clone(),
            overwrite: false,
        })
        .unwrap();
        assert!(right.join("box").is_dir());
        assert!(!left.join("box").exists());

        perform(&Job::Delete {
            path: right.join("note.txt"),
        })
        .unwrap();
        assert!(!right.join("note.txt").exists());
        assert!(left.join("note.txt").is_file());
    }

    #[test]
    fn delete_refuses_windows_without_touching_it() {
        let error = perform(&Job::Delete {
            path: PathBuf::from(r"C:\Windows"),
        })
        .unwrap_err();
        assert!(error.contains("시스템"));
        assert!(Path::new(r"C:\Windows").exists());
    }

    #[test]
    fn copy_into_itself_is_refused() {
        let root = SandboxRoot::create("cycle").unwrap();
        let folder = root.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let error = perform(&Job::Copy {
            from: folder.clone(),
            to_dir: folder,
            overwrite: false,
        })
        .unwrap_err();
        assert!(error.contains("자기 안"));
    }

    #[test]
    fn copy_refuses_existing_name_without_overwrite() {
        let root = SandboxRoot::create("clash").unwrap();
        let left = root.path().join("left");
        let right = root.path().join("right");
        fs::create_dir(&left).unwrap();
        fs::create_dir(&right).unwrap();
        fs::write(left.join("note.txt"), b"new").unwrap();
        fs::write(right.join("note.txt"), b"old").unwrap();
        let error = perform(&Job::Copy {
            from: left.join("note.txt"),
            to_dir: right.clone(),
            overwrite: false,
        })
        .unwrap_err();
        assert!(error.contains("같은 이름"), "{error}");
        assert_eq!(fs::read(right.join("note.txt")).unwrap(), b"old");
        perform(&Job::Copy {
            from: left.join("note.txt"),
            to_dir: right.clone(),
            overwrite: true,
        })
        .unwrap();
        assert_eq!(fs::read(right.join("note.txt")).unwrap(), b"new");
    }
}
