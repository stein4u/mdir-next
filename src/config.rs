use serde::Deserialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_editor")]
    pub editor: String,
    #[serde(default = "default_show_hidden")]
    pub show_hidden: bool,
}

fn default_editor() -> String {
    "edit".to_string()
}

fn default_show_hidden() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            editor: default_editor(),
            show_hidden: default_show_hidden(),
        }
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    match home {
        Some(home) => PathBuf::from(home)
            .join(".config")
            .join("mdir-next")
            .join("config.toml"),
        None => PathBuf::from("config.toml"),
    }
}

/// 파일이 없으면 기본값. 깨진 파일이면 기본값과 경고 문장.
pub fn load() -> (Config, Option<String>) {
    let path = config_path();
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
        Err(err) => {
            return (
                Config::default(),
                Some(format!("설정을 읽지 못했습니다: {err}")),
            );
        }
    };
    match toml::from_str(&text) {
        Ok(config) => (config, None),
        Err(err) => (
            Config::default(),
            Some(format!("설정 형식이 올바르지 않습니다: {err}")),
        ),
    }
}

pub fn lastdir_path() -> PathBuf {
    std::env::temp_dir().join("mdir-next-lastdir.txt")
}

/// 종료할 때 활성 패널의 경로를 남겨, PowerShell 래퍼가 그 폴더로 이동하게 한다.
pub fn write_lastdir(path: &Path) -> io::Result<()> {
    fs::write(lastdir_path(), format!("{}\n", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_toml_uses_defaults() {
        let config: Config = toml::from_str("").unwrap();
        assert!(config.show_hidden);
        assert_eq!(config.editor, "edit");
    }

    #[test]
    fn partial_toml_keeps_other_defaults() {
        let config: Config = toml::from_str("show_hidden = false\n").unwrap();
        assert!(!config.show_hidden);
        assert_eq!(config.editor, "edit");
    }

    #[test]
    fn lastdir_roundtrip() {
        let dir = std::env::temp_dir().join("mdir-next-lastdir-test");
        write_lastdir(&dir).unwrap();
        let text = fs::read_to_string(lastdir_path()).unwrap();
        assert_eq!(text.trim(), dir.display().to_string());
    }
}
