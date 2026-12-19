use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender};

use crate::fs::entry::FileEntry;
use crate::fs::ops::{self, Job};
use crate::fs::scan;
use crate::inspect::{self, SystemSnapshot, VolumeSnapshot};
use crate::viewer::{self, OpenedView};

pub enum IoRequest {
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
    OpenView {
        path: PathBuf,
        generation: u64,
    },
    Shutdown,
}

pub enum IoUpdate {
    Chunk {
        panel: usize,
        generation: u64,
        entries: Vec<FileEntry>,
    },
    Done {
        panel: usize,
        generation: u64,
        entries: Vec<FileEntry>,
    },
    Failed {
        panel: usize,
        generation: u64,
        message: String,
    },
    System {
        generation: u64,
        snapshot: SystemSnapshot,
    },
    Disks {
        generation: u64,
        volumes: Vec<VolumeSnapshot>,
    },
    Operated {
        message: String,
        refresh: bool,
    },
    ViewReady {
        generation: u64,
        view: OpenedView,
    },
    ViewFailed {
        generation: u64,
        message: String,
    },
}

pub fn spawn(
    rx: Receiver<IoRequest>,
    tx: Sender<IoUpdate>,
    latest: Arc<[AtomicU64; 2]>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("mdir-io".to_string())
        .spawn(move || {
            while let Ok(request) = rx.recv() {
                match request {
                    IoRequest::Shutdown => break,
                    IoRequest::Scan {
                        panel,
                        path,
                        generation,
                    } => run_scan(panel, path, generation, &latest[panel], &tx),
                    IoRequest::LoadSystem { generation } => {
                        let _ = tx.send(IoUpdate::System {
                            generation,
                            snapshot: inspect::read_system(),
                        });
                    }
                    IoRequest::LoadDisks { generation } => {
                        let _ = tx.send(IoUpdate::Disks {
                            generation,
                            volumes: inspect::read_volumes(),
                        });
                    }
                    IoRequest::Operate(job) => {
                        let (message, refresh) = match ops::perform(&job) {
                            Ok(message) => (message, true),
                            Err(message) => (message, false),
                        };
                        let _ = tx.send(IoUpdate::Operated { message, refresh });
                    }
                    IoRequest::OpenView { path, generation } => match viewer::open_view(&path) {
                        Ok(view) => {
                            let _ = tx.send(IoUpdate::ViewReady { generation, view });
                        }
                        Err(message) => {
                            let _ = tx.send(IoUpdate::ViewFailed {
                                generation,
                                message,
                            });
                        }
                    }
                }
            }
        })
        .expect("I/O 스레드를 시작하지 못했습니다")
}

fn run_scan(
    panel: usize,
    path: PathBuf,
    generation: u64,
    latest: &AtomicU64,
    tx: &Sender<IoUpdate>,
) {
    if latest.load(Ordering::Relaxed) != generation {
        return;
    }
    let send_chunk = |entries: Vec<FileEntry>| {
        let _ = tx.send(IoUpdate::Chunk {
            panel,
            generation,
            entries,
        });
    };
    match scan::stream_children(&path, latest, generation, send_chunk) {
        Ok(entries) => {
            if latest.load(Ordering::Relaxed) != generation {
                return;
            }
            // 취소된 스캔은 빈 목록으로 돌아오고, 화면은 새 세대가 채운다.
            if entries.is_empty() && path.parent().is_some() {
                return;
            }
            let _ = tx.send(IoUpdate::Done {
                panel,
                generation,
                entries,
            });
        }
        Err(message) => {
            if latest.load(Ordering::Relaxed) != generation {
                return;
            }
            let _ = tx.send(IoUpdate::Failed {
                panel,
                generation,
                message,
            });
        }
    }
}
