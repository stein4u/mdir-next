# PRD: mdir-next (Modern High-Performance MDIR III)

## 1. 프로젝트 개요
- **제품명:** `mdir-next`
- **목표:** 1990년대 DOS 파일 관리자 **MDIR III**의 직관적인 2패널 키보드 퍼스트 조작감과 클래식 블루 테마를 유지하면서, Windows 11 64비트 환경에 최적화된 **초고속 네이티브 TUI 파일 관리자**를 Clean-room 방식으로 재구현한다.
- **타깃 환경:** Windows 11 (x86_64), Windows Terminal / PowerShell 7+, UTF-8 환경 (추후 Linux/macOS 확장 가능하도록 추상화 유지).

## 2. 핵심 설계 원칙
1. **Zero-Blocking UI:** 파일 I/O, 디렉토리 스캔, 정렬, 검색은 어떤 경우에도 렌더 스레드를 블로킹하지 않는다.
2. **Keyboard-First & Low Latency:** 마우스 없이 모든 핵심 작업을 수행하며, 연속 키 입력 시 지연 없이 반응한다.
3. **Classic Identity, Modern Spec:** MDIR 특유의 딥 블루 2패널 레이아웃과 하단 F-키 바를 기본 제공하되, 64비트 대용량 파일, Unicode/한글 폭 계산, CP949(EUC-KR) ↔ UTF-8 뷰어 전환을 기본 지원한다.
4. **Clean-Room 구현:** 원작 바이너리/소스코드 역공학 없이 기능과 UX 아이덴티티만 독립 구현한다.

## 3. 성능 KPI (Performance Targets)
| 지표 | 목표치 | 검증 조건 |
|---|---|---|
| **Cold Start** | `30ms` 이내 | 릴리즈 빌드 실행 후 첫 프레임 출력까지 |
| **대규모 폴더 진입 (10k 파일)** | 첫 100개 표시 `20ms` 이내 / 전체 정렬 `100ms` 이내 | Progressive Loading 적용 |
| **실시간 퍼지 필터링** | 키 입력당 `5ms` 이내 | `nucleo-matcher` + `rayon` |
| **F3 대용량 뷰어 (1GB 로그)** | 오픈 `10ms` 이내 / RAM `50MB` 이하 | `memmap2` 제로카피 슬라이싱 |
| **프레임 타임** | `16ms` 이하 (60fps+) | Render Plane 기준 |

## 4. 기술 스택
- **언어:** Rust (2024 Edition)
- **TUI:** `ratatui` + `crossterm` (`BufWriter` 배치 flush) + `unicode-width`
- **할당자:** `mimalloc` (Windows 멀티스레드/대량 PathBuf 할당 최적화)
- **병렬/채널:** `rayon` (CPU/I/O 워커 풀) + `crossbeam-channel`
- **탐색/감시:** `jwalk` (병렬 스캔), `ignore`, `notify-debouncer-mini`
- **뷰어/검색/인코딩:** `memmap2`, `memchr`, `nucleo-matcher`, `encoding_rs`, `chardetng`
- **설정/에러:** `serde` + `toml`, `anyhow`

## 5. 아키텍처 (Lock-Free 3-Plane)
1. **Render Plane (메인 스레드)**
   - 불변 스냅샷(`AppState`)만 읽어 `ratatui` diff 렌더링 수행.
   - 정렬/필터링은 인덱스 배열(`Vec<usize>`)만 참조해 복사 비용 최소화.
2. **Event Plane (입력 전용 스레드)**
   - `crossterm::event`를 논블로킹/타임아웃 폴링 후 `Action` 열거형으로 변환해 채널 전송.
   - 빠른 키 연타 시 중간 이동 이벤트를 병합(Event Coalescing).
3. **I/O & Compute Plane (백그라운드 워커 풀)**
   - 디렉토리 스캔, 파일 복사/이동/삭제, 퍼지 매칭, `memmap2` 뷰어 슬라이싱 처리.
   - 스캔 결과를 청크 단위(최초 100개 즉시, 이후 배치)로 채널에 전송.

## 6. 기능 요구사항 & 마일스톤

### Phase 1: MVP — 2패널 코어 & 탐색
- 좌/우 2패널 레이아웃, MDIR Classic Blue 기본 테마, 하단 F-키 바 및 상태 바.
- 한글/영문 혼용 시 `unicode-width` 기반 컬럼 정렬.
- 탐색: `↑`/`↓`, `PgUp`/`PgDn`, `Home`/`End`, `Enter`(진입), `Backspace`(상위), `Tab`(패널 전환).
- Windows 드라이브 전환 (`C:\`, `D:\` 등).
- 종료 시 마지막 작업 경로를 임시 파일로 기록하여 PowerShell `cd` 래퍼 연동 지원.

### Phase 2: 핵심 파일 연산
- 다중 선택 (`Space`/`Insert`), 전체 선택/반전.
- 비동기 파일 작업 + 진행률/취소 팝업: `F5`(복사), `F6`(이동), `F7`(새 폴더), `F8`(삭제), `F2`/`Shift+F6`(이름 변경).
- 충돌 처리 팝업 (덮어쓰기 / 모두 덮어쓰기 / 건너뛰기 / 취소).
- 정렬 전환 (이름 / 확장자 / 크기 / 수정일).

### Phase 3: 초고속 내장 뷰어 & 쉘 연동
- `F3` 뷰어: `memmap2` 기반 대용량 파일 즉시 열기, `chardetng`/`encoding_rs`로 UTF-8 ↔ CP949(EUC-KR) 자동 감지 및 수동 토글, 텍스트 ↔ Hex 뷰 전환.
- `F4` 외부 에디터 연동 (`config.toml`에서 지정, 기본 `code` 또는 `notepad`).
- 내장 커맨드라인 및 `Ctrl+O`로 PowerShell/CMD 명령 실행.

### Phase 4: MDIR 시그니처 확장 & 감시
- `notify` 기반 현재 패널 실시간 파일 변경 반영.
- `nucleo-matcher` 기반 실시간 퍼지 필터링/검색.
- `.zip` 압축 파일 가상 디렉토리 탐색 및 추출.
- 즐겨찾기 / 디렉토리 트리 점프.

### Phase 5: 패키징 & 검증
- 릴리즈 최적화 빌드 (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`).
- Windows 11 실사용 검증: 한글 IME, 긴 경로(260자+), 접근 거부 폴더, `Alt` 키 충돌 점검.
- `Scoop` manifest 또는 GitHub Releases 패키징.

## 7. 비기능 요구사항 & 예외 처리
- Windows 시스템/권한 오류(`Access Denied` 등) 발생 시 패닉 없이 패널 상태 바에 에러 메시지 표시.
- 260자 이상 긴 경로 및 깨진 심볼릭 링크 안전 처리.
- 설정 파일 경로: `~/.config/mdir-next/config.toml` (Windows: `%USERPROFILE%\.config\mdir-next\config.toml`).