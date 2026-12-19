pub mod hex;
pub mod text;

use std::fs::File;
use std::path::{Path, PathBuf};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{EUC_KR, Encoding, UTF_8};
use memmap2::Mmap;

const SAMPLE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewEncoding {
    Utf8,
    Cp949,
}

impl ViewEncoding {
    pub fn encoding(self) -> &'static Encoding {
        match self {
            Self::Utf8 => UTF_8,
            Self::Cp949 => EUC_KR,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Cp949 => "CP949",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Utf8 => Self::Cp949,
            Self::Cp949 => Self::Utf8,
        }
    }
}

pub enum ViewBytes {
    Empty,
    Map(Mmap),
    Owned(Vec<u8>),
}

impl ViewBytes {
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Self::Empty => &[],
            Self::Map(map) => map,
            Self::Owned(bytes) => bytes,
        }
    }

    pub fn len(&self) -> usize {
        self.as_slice().len()
    }
}

pub struct OpenedView {
    pub path: PathBuf,
    pub bytes: ViewBytes,
    pub encoding: ViewEncoding,
    pub binary: bool,
}

impl OpenedView {
    #[cfg(test)]
    pub fn from_bytes(path: PathBuf, bytes: Vec<u8>) -> Self {
        let encoding = detect_encoding(&bytes);
        let binary = looks_binary(&bytes);
        let stored = if bytes.is_empty() {
            ViewBytes::Empty
        } else {
            ViewBytes::Owned(bytes)
        };
        Self {
            path,
            bytes: stored,
            encoding,
            binary,
        }
    }
}

pub fn open_view(path: &Path) -> Result<OpenedView, String> {
    let file = File::open(path).map_err(|error| format!("파일을 열 수 없습니다: {error}"))?;
    let meta = file
        .metadata()
        .map_err(|error| format!("파일 정보를 읽지 못했습니다: {error}"))?;
    if meta.is_dir() {
        return Err("폴더는 볼 수 없습니다".to_string());
    }
    let bytes = if meta.len() == 0 {
        ViewBytes::Empty
    } else {
        match unsafe { Mmap::map(&file) } {
            Ok(map) => ViewBytes::Map(map),
            Err(_) => {
                let owned = std::fs::read(path)
                    .map_err(|error| format!("파일을 읽지 못했습니다: {error}"))?;
                if owned.is_empty() {
                    ViewBytes::Empty
                } else {
                    ViewBytes::Owned(owned)
                }
            }
        }
    };
    let sample = sample_of(bytes.as_slice());
    Ok(OpenedView {
        path: path.to_path_buf(),
        encoding: detect_encoding(sample),
        binary: looks_binary(sample),
        bytes,
    })
}

fn sample_of(bytes: &[u8]) -> &[u8] {
    let end = bytes.len().min(SAMPLE);
    &bytes[..end]
}

pub fn detect_encoding(bytes: &[u8]) -> ViewEncoding {
    if bytes.is_empty() || std::str::from_utf8(bytes).is_ok() {
        return ViewEncoding::Utf8;
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    let guessed = detector.guess(None, Utf8Detection::Allow);
    if guessed == EUC_KR {
        ViewEncoding::Cp949
    } else if guessed == UTF_8 {
        ViewEncoding::Utf8
    } else {
        // 한글 Windows 문서에서 자주 쓰는 CP949를 UTF-8 다음 후보로 둔다.
        ViewEncoding::Cp949
    }
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(SAMPLE).any(|byte| *byte == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_utf8_and_cp949() {
        assert_eq!(detect_encoding("한글 UTF-8".as_bytes()), ViewEncoding::Utf8);
        let (encoded, _, _) = EUC_KR.encode("한글 문서");
        assert_eq!(detect_encoding(&encoded), ViewEncoding::Cp949);
        assert!(looks_binary(b"a\0b"));
        assert!(!looks_binary(b"plain"));
    }
}
