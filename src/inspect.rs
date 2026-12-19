//! 시스템과 디스크의 읽기 전용 정보.
//! 이 모듈은 파일을 지우거나 디스크 도구를 실행하지 않는다.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemSnapshot {
    pub computer: String,
    pub user: String,
    pub os: String,
    pub uptime: String,
    pub cpu: String,
    pub cores: String,
    pub memory: String,
    pub memory_bar: String,
}

impl SystemSnapshot {
    pub fn rows(&self) -> Vec<(&str, &str)> {
        vec![
            ("컴퓨터", &self.computer),
            ("사용자", &self.user),
            ("윈도우", &self.os),
            ("켜진 시간", &self.uptime),
            ("프로세서", &self.cpu),
            ("코어", &self.cores),
            ("메모리", &self.memory),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeSnapshot {
    pub root: String,
    pub label: String,
    pub kind: String,
    pub filesystem: String,
    pub total: u64,
    pub free: u64,
    pub readable: bool,
}

impl VolumeSnapshot {
    pub fn summary(&self) -> String {
        if !self.readable {
            return format!("{:<4} 읽을 수 없음", self.root);
        }
        let used = memory_ratio(self.total.saturating_sub(self.free), self.total);
        format!(
            "{:<4} {:<6} {:<6} 전체 {:>8}  남음 {:>8}  {}",
            self.root,
            self.kind,
            self.filesystem,
            format_bytes(self.total),
            format_bytes(self.free),
            bar(used, 10),
        )
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const K: u64 = 1024;
    if bytes < K {
        return format!("{bytes} B");
    }
    let (value, unit) = if bytes < K * K {
        (bytes as f64 / K as f64, "KB")
    } else if bytes < K * K * K {
        (bytes as f64 / (K * K) as f64, "MB")
    } else if bytes < K * K * K * K {
        (bytes as f64 / (K * K * K) as f64, "GB")
    } else {
        (bytes as f64 / (K * K * K * K) as f64, "TB")
    };
    if value >= 10.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

pub fn memory_ratio(used: u64, total: u64) -> u8 {
    if total == 0 {
        0
    } else {
        used.saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100) as u8
    }
}

pub fn bar(ratio: u8, width: usize) -> String {
    let ratio = ratio.min(100);
    let fill = width * usize::from(ratio) / 100;
    format!("{}{}", "#".repeat(fill), "-".repeat(width - fill))
}

pub fn format_uptime(milliseconds: u64) -> String {
    let minutes = milliseconds / 1000 / 60;
    let days = minutes / (60 * 24);
    let hours = (minutes / 60) % 24;
    let mins = minutes % 60;
    if days > 0 {
        format!("{days}일 {hours}시간 {mins}분")
    } else if hours > 0 {
        format!("{hours}시간 {mins}분")
    } else {
        format!("{mins}분")
    }
}

pub fn format_os(major: u32, minor: u32, build: u32) -> String {
    let name = if major > 10 || (major == 10 && build >= 22_000) {
        "Windows 11"
    } else if major == 10 {
        "Windows 10"
    } else {
        return format!("Windows {major}.{minor} 빌드 {build}");
    };
    format!("{name} 빌드 {build}")
}

pub fn read_system() -> SystemSnapshot {
    let (total, avail) = memory_bytes();
    let used = total.saturating_sub(avail);
    let ratio = memory_ratio(used, total);
    SystemSnapshot {
        computer: computer_name(),
        user: std::env::var("USERNAME").unwrap_or_else(|_| "알 수 없음".to_string()),
        os: os_label(),
        uptime: format_uptime(uptime_ms()),
        cpu: cpu_name(),
        cores: core_label(),
        memory: format!("{} / {}", format_bytes(used), format_bytes(total)),
        memory_bar: bar(ratio, 20),
    }
}

pub fn read_volumes() -> Vec<VolumeSnapshot> {
    crate::fs::scan::list_drives()
        .into_iter()
        .map(|path| read_volume(&path))
        .collect()
}

fn read_volume(path: &Path) -> VolumeSnapshot {
    let root = path.display().to_string();
    let kind = drive_kind(path);
    match space_and_label(path) {
        Some((total, free, label, filesystem)) => VolumeSnapshot {
            root,
            label,
            kind,
            filesystem,
            total,
            free,
            readable: true,
        },
        None => VolumeSnapshot {
            root,
            label: String::new(),
            kind,
            filesystem: String::new(),
            total: 0,
            free: 0,
            readable: false,
        },
    }
}

#[cfg(windows)]
fn computer_name() -> String {
    unsafe extern "system" {
        fn GetComputerNameW(buffer: *mut u16, length: *mut u32) -> i32;
    }
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    let ok = unsafe { GetComputerNameW(buffer.as_mut_ptr(), &mut length) };
    if ok == 0 {
        "알 수 없음".to_string()
    } else {
        from_wide(&buffer)
    }
}

#[cfg(not(windows))]
fn computer_name() -> String {
    "알 수 없음".to_string()
}

#[cfg(windows)]
fn uptime_ms() -> u64 {
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
    }
    unsafe { GetTickCount64() }
}

#[cfg(not(windows))]
fn uptime_ms() -> u64 {
    0
}

#[cfg(windows)]
fn memory_bytes() -> (u64, u64) {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page: u64,
        avail_page: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended: u64,
    }
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut status = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page: 0,
        avail_page: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        (0, 0)
    } else {
        (status.total_phys, status.avail_phys)
    }
}

#[cfg(not(windows))]
fn memory_bytes() -> (u64, u64) {
    (0, 0)
}

#[cfg(windows)]
fn os_label() -> String {
    #[repr(C)]
    struct OsVersion {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersion) -> i32;
    }
    let mut info = OsVersion {
        size: std::mem::size_of::<OsVersion>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    let status = unsafe { RtlGetVersion(&mut info) };
    if status != 0 {
        "알 수 없음".to_string()
    } else {
        format_os(info.major, info.minor, info.build)
    }
}

#[cfg(not(windows))]
fn os_label() -> String {
    "알 수 없음".to_string()
}

#[cfg(windows)]
fn cpu_name() -> String {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    let sub_key = wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    let value = wide("ProcessorNameString");
    let mut buffer = [0u16; 128];
    let mut size = (buffer.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc == 0 {
        let name = from_wide(&buffer);
        if name.is_empty() {
            "알 수 없음".to_string()
        } else {
            name
        }
    } else {
        "알 수 없음".to_string()
    }
}

#[cfg(not(windows))]
fn cpu_name() -> String {
    "알 수 없음".to_string()
}

#[cfg(windows)]
fn core_label() -> String {
    #[repr(C)]
    struct SystemInfo {
        oem: u32,
        page_size: u32,
        min_app: *mut u8,
        max_app: *mut u8,
        active_mask: usize,
        processors: u32,
        processor_type: u32,
        allocation: u32,
        level: u16,
        revision: u16,
    }
    unsafe extern "system" {
        fn GetNativeSystemInfo(info: *mut SystemInfo);
    }
    let mut info = SystemInfo {
        oem: 0,
        page_size: 0,
        min_app: std::ptr::null_mut(),
        max_app: std::ptr::null_mut(),
        active_mask: 0,
        processors: 0,
        processor_type: 0,
        allocation: 0,
        level: 0,
        revision: 0,
    };
    unsafe { GetNativeSystemInfo(&mut info) };
    let logical = info.processors.max(1);
    format!("논리 {logical}")
}

#[cfg(not(windows))]
fn core_label() -> String {
    "알 수 없음".to_string()
}

#[cfg(windows)]
fn drive_kind(path: &Path) -> String {
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let root = wide(&path.display().to_string());
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    match kind {
        2 => "이동식",
        3 => "로컬",
        4 => "네트워크",
        5 => "CD",
        6 => "램",
        _ => "알 수 없음",
    }
    .to_string()
}

#[cfg(not(windows))]
fn drive_kind(_path: &Path) -> String {
    "로컬".to_string()
}

#[cfg(windows)]
fn space_and_label(path: &Path) -> Option<(u64, u64, String, String)> {
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            root: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_len: u32,
        ) -> i32;
    }
    let root = wide(&path.display().to_string());
    let mut free_to_caller = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok =
        unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free_to_caller, &mut total, &mut free) };
    if ok == 0 {
        return None;
    }
    let mut name = [0u16; 64];
    let mut fs_name = [0u16; 64];
    let info_ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    let label = if info_ok == 0 {
        String::new()
    } else {
        from_wide(&name)
    };
    let filesystem = if info_ok == 0 {
        String::new()
    } else {
        from_wide(&fs_name)
    };
    Some((total, free, label, filesystem))
}

#[cfg(not(windows))]
fn space_and_label(_path: &Path) -> Option<(u64, u64, String, String)> {
    None
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn from_wide(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_and_bar_stay_in_range() {
        assert_eq!(format_bytes(512), "512 B");
        assert!(format_bytes(12 * 1024 * 1024 * 1024).contains("GB"));
        assert_eq!(memory_ratio(25, 100), 25);
        assert_eq!(memory_ratio(0, 0), 0);
        assert_eq!(bar(50, 10), "#####-----");
        assert_eq!(bar(100, 4), "####");
    }

    #[test]
    fn uptime_and_windows_name() {
        assert_eq!(format_uptime(90 * 60 * 1000), "1시간 30분");
        assert_eq!(format_os(10, 0, 26_100), "Windows 11 빌드 26100");
        assert_eq!(format_os(10, 0, 19_045), "Windows 10 빌드 19045");
    }

    #[test]
    fn unreadable_volume_does_not_invent_a_size() {
        let volume = VolumeSnapshot {
            root: "Z:".to_string(),
            label: String::new(),
            kind: "이동식".to_string(),
            filesystem: String::new(),
            total: 0,
            free: 0,
            readable: false,
        };
        assert!(volume.summary().contains("읽을 수 없음"));
        assert!(!volume.summary().contains("GB"));
    }

    #[cfg(windows)]
    #[test]
    fn live_read_stays_nonempty_and_read_only() {
        let system = read_system();
        assert!(!system.computer.is_empty());
        assert!(system.os.contains("Windows"));
        assert!(system.memory.contains('/'));
        let volumes = read_volumes();
        assert!(!volumes.is_empty());
    }
}
