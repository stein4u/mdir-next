//! 디스크를 바꾸는 일이 실제 시스템 드라이브에 닿지 않게 하는 문.
//!
//! 읽기는 어느 드라이브에서나 허용한다.
//! 지우기, 만들기, 옮기기는 `임시폴더\mdir-next-sandbox` 안에서만 허용한다.
//! 조각 모음이나 디스크 검사처럼 Windows에 맡기는 도구는 테스트 빌드에서 항상 거절한다.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const HOST_BLOCKED: &str = "테스트에서는 실제 디스크 도구를 실행하지 않습니다";
const OUTSIDE_SANDBOX: &str = "변경은 시험용 폴더 안에서만 할 수 있습니다";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// 용량, 시스템 정보처럼 디스크를 바꾸지 않는 일.
    Observe,
    /// 파일 삭제, 폴더 생성, 임시 파일 비우기.
    Mutate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub path: PathBuf,
    pub reason: &'static str,
}

/// 사용자가 확인 창에서 승인한 뒤에만 만든다.
/// 테스트 빌드는 이 값이 있어도 디스크 도구를 실행하지 않는다.
#[derive(Debug)]
pub struct UserConfirm {
    _private: (),
}

impl UserConfirm {
    pub(crate) fn granted_by_dialog() -> Self {
        Self { _private: () }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostTool {
    /// 읽기 전용 검사. 그래도 시스템 디스크를 오래 붙잡을 수 있다.
    ScanReadOnly,
    /// Windows 최적화로 넘기는 일.
    OpenOptimize,
}

/// 시험이 끝나면 자기 폴더만 지운다.
pub struct SandboxRoot {
    path: PathBuf,
}

impl SandboxRoot {
    pub fn create(label: &str) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = sandbox_base().join(format!(
            "{}-{}-{}",
            std::process::id(),
            safe_label(label),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SandboxRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn sandbox_base() -> PathBuf {
    std::env::temp_dir().join("mdir-next-sandbox")
}

pub fn decide(effect: Effect, path: &Path) -> Result<PathBuf, Refusal> {
    let full = lexical_absolute(path);
    match effect {
        Effect::Observe => Ok(full),
        Effect::Mutate if is_inside_sandbox(&full) => Ok(full),
        Effect::Mutate => Err(Refusal {
            path: full,
            reason: OUTSIDE_SANDBOX,
        }),
    }
}

/// 판정이 허용일 때만 `op`를 실행한다. 거절이면 디스크는 그대로다.
pub fn with_mutation<T>(
    path: &Path,
    op: impl FnOnce(&Path) -> io::Result<T>,
) -> Result<T, Refusal> {
    let full = decide(Effect::Mutate, path)?;
    op(&full).map_err(|_| Refusal {
        path: full,
        reason: "시험용 폴더에서 작업을 끝내지 못했습니다",
    })
}

pub fn run_host_tool(confirm: UserConfirm, tool: HostTool, volume: &Path) -> Result<(), Refusal> {
    let _ = (confirm, tool);
    // 테스트 빌드는 확인 창을 통과해도 조각 모음, 디스크 검사를 실행하지 않는다.
    // 실제 프로그램에서 Windows로 넘기는 연결은 이 함수의 테스트 밖 분기에만 둔다.
    #[cfg(test)]
    {
        Err(Refusal {
            path: volume.to_path_buf(),
            reason: HOST_BLOCKED,
        })
    }
    #[cfg(not(test))]
    {
        Err(Refusal {
            path: volume.to_path_buf(),
            reason: "디스크 도구는 아직 연결되지 않았습니다",
        })
    }
}

fn is_inside_sandbox(path: &Path) -> bool {
    let base = lexical_absolute(&sandbox_base());
    path.starts_with(&base) && path != base
}

fn safe_label(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if cleaned.is_empty() {
        "box".to_string()
    } else {
        cleaned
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
            Component::RootDir => out.push(OsStr::new(std::path::MAIN_SEPARATOR_STR)),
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

    #[test]
    fn mutation_outside_the_sandbox_does_not_run() {
        let mut ran = false;
        let result = with_mutation(Path::new(r"C:\Windows"), |_| {
            ran = true;
            Ok(())
        });
        assert!(result.is_err());
        assert!(!ran);
        assert_eq!(result.unwrap_err().reason, OUTSIDE_SANDBOX);
    }

    #[test]
    fn parent_segments_cannot_escape_the_sandbox() {
        let outside = std::env::temp_dir().join("mdir-next-keep-me.txt");
        fs::write(&outside, b"keep").unwrap();
        let escape = sandbox_base()
            .join("box")
            .join("..")
            .join("..")
            .join("mdir-next-keep-me.txt");
        let result = with_mutation(&escape, |path| fs::remove_file(path));
        assert!(result.is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
        let _ = fs::remove_file(&outside);
    }

    #[test]
    fn similarly_named_folder_is_not_the_sandbox() {
        let lookalike = sandbox_base()
            .parent()
            .unwrap()
            .join("mdir-next-sandbox-evil")
            .join("note.txt");
        assert!(decide(Effect::Mutate, &lookalike).is_err());
    }

    #[test]
    fn mutation_inside_the_sandbox_touches_only_that_file() {
        let root = SandboxRoot::create("delete").unwrap();
        let file = root.path().join("note.txt");
        fs::write(&file, b"x").unwrap();
        with_mutation(&file, |path| fs::remove_file(path)).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn observing_the_system_drive_is_allowed() {
        assert!(decide(Effect::Observe, Path::new(r"C:\")).is_ok());
    }

    #[test]
    fn host_tools_stay_blocked_even_after_confirmation() {
        for tool in [HostTool::ScanReadOnly, HostTool::OpenOptimize] {
            let error = run_host_tool(UserConfirm::granted_by_dialog(), tool, Path::new(r"C:\"))
                .unwrap_err();
            assert_eq!(error.reason, HOST_BLOCKED);
        }
    }
}
