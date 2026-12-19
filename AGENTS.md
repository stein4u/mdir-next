# CLAUDE.md — Engineering Rules for mdir-next

이 문서는 AI 코딩 에이전트 및 개발자가 `mdir-next`를 구현·리팩토링할 때 반드시 준수해야 할 아키텍처 규칙과 금지 사항을 정의한다.

## 1. 프로젝트 핵심 맥락
- **목표:** Windows 11 64비트용 초고속 MDIR III 스타일 2패널 TUI 파일 관리자 (`Rust` 2024 edition).
- **아키텍처:** Lock-free 3-Plane 분리 (**Render Plane** / **Event Plane** / **I/O & Compute Plane**).
- **할당자:** `src/main.rs` 최상단에서 `mimalloc::MiMalloc`을 `#[global_allocator]`로 등록한다.

## 2. 디렉토리 구조
```text
src/
├── main.rs          # global allocator, 터미널 초기화/복원, 3-Plane 스레드 기동
├── app.rs           # AppState, PanelState, 인덱스 배열(filtered_indices)
├── action.rs        # Event Plane -> Render/IO Plane으로 흐르는 Action 열거형
├── event.rs         # crossterm 입력 루프 및 Event Coalescing
├── worker.rs        # rayon + crossbeam-channel 기반 백그라운드 I/O 워커
├── config.rs        # serde + toml 설정 로더
├── ui/
│   ├── mod.rs
│   ├── layout.rs    # 상단 바, 2패널, 커맨드라인, F-키 바
│   ├── panel.rs     # 파일 목록 렌더링 (unicode-width 필수)
│   ├── popup.rs     # 확인/충돌/진행률/도움말 모달
│   └── theme.rs     # MDIR Classic Blue 기본 테마
├── fs/
│   ├── entry.rs     # 경량 파일 메타데이터 구조체
│   ├── scan.rs      # jwalk 기반 병렬 스캔 + Progressive 청크 전송
│   ├── ops.rs       # 복사/이동/삭제/이름변경 (진행률/취소 채널)
│   └── watch.rs     # notify-debouncer-mini 실시간 감시
└── viewer/
    ├── mod.rs
    ├── text.rs      # memmap2 + chardetng + encoding_rs
    └── hex.rs       # memmap2 기반 Hex 슬라이싱 뷰어