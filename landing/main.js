const FKEYS = [
  ["F1", "도움"],
  ["F2", "메뉴"],
  ["F3", "보기"],
  ["F4", "편집"],
  ["F5", "복사"],
  ["F6", "이동"],
  ["F7", "폴더"],
  ["F8", "삭제"],
  ["F9", "정렬"],
  ["F10", "종료"],
];

const LEFT = [
  { name: "..", type: "[UpDir]", size: "", date: "", time: "", kind: "dir", bytes: 0, dir: true },
  { name: "build", type: "[SubDir]", size: "", date: "26-12-19", time: "21:55", kind: "dir", bytes: 0, dir: true },
  { name: "examples", type: "[SubDir]", size: "", date: "26-12-19", time: "21:55", kind: "dir", bytes: 0, dir: true },
  { name: "incremental", type: "[SubDir]", size: "", date: "26-12-19", time: "21:55", kind: "dir", bytes: 0, dir: true },
  { name: ".cargo-lock", type: "", size: "0", date: "26-12-19", time: "21:55", kind: "hid", bytes: 0, dir: false },
  { name: "mdir-next", type: "", size: "1.1K", date: "26-12-19", time: "21:57", kind: "txt", bytes: 1126, dir: false },
  { name: "readme", type: "TXT", size: "4.0K", date: "26-12-19", time: "21:40", kind: "txt", bytes: 4096, dir: false },
  { name: "notes", type: "MD", size: "2.1K", date: "26-12-19", time: "21:41", kind: "txt", bytes: 2150, dir: false },
  { name: "mdir-next", type: "EXE", size: "1.4M", date: "26-12-19", time: "21:56", kind: "exe", bytes: 1483776, dir: false, file: "mdir-next.exe" },
  { name: "mdir_next", type: "PDB", size: "4.7M", date: "26-12-19", time: "21:56", kind: "sys", bytes: 4928307, dir: false, file: "mdir_next.pdb" },
];

const RIGHT = [
  { name: "..", type: "[UpDir]", size: "", date: "", time: "", kind: "dir", bytes: 0, dir: true },
  { name: "docs", type: "[SubDir]", size: "", date: "26-12-19", time: "20:10", kind: "dir", bytes: 0, dir: true },
  { name: "play", type: "BAT", size: "96", date: "26-12-18", time: "16:40", kind: "bat", bytes: 96, dir: false, file: "play.bat" },
  { name: "setup", type: "EXE", size: "2.6M", date: "26-12-19", time: "21:58", kind: "exe", bytes: 2707554, dir: false, file: "setup.exe" },
  { name: "letter", type: "TXT", size: "860", date: "26-12-19", time: "20:02", kind: "txt", bytes: 860, dir: false, file: "letter.txt" },
  { name: "pack", type: "ZIP", size: "749K", date: "26-12-19", time: "21:58", kind: "zip", bytes: 767068, dir: false, file: "pack.zip" },
  { name: "manual", type: "COM", size: "12K", date: "26-12-18", time: "11:02", kind: "com", bytes: 12288, dir: false, file: "manual.com" },
];

const PATHS = ["C:\\MDIR\\release", "C:\\MDIR\\docs"];
const VOLUMES = ["MDIR", "MDIR"];

const bootLines = [
  "PhoenixBIOS 4.0 Release 6.0",
  "Copyright 1985-1994 Phoenix Technologies Ltd.",
  "",
  "Main Processor : Pentium 90MHz",
  "Memory Testing : 640K OK",
  "Extended Memory : 15360K OK",
  "",
  "Detecting IDE drives ...",
  "Primary Master : QUANTUM FIREBALL 1.2GB",
  "Primary Slave  : None",
  "Secondary Master : CD-ROM",
  "",
  "Keyboard ..... Detected",
  "Mouse ........ Detected",
  "Floppy disk A: 1.44M",
  "",
  "Starting MS-DOS...",
  "",
  "MS-DOS Version 6.22",
  "Copyright 1981-1994 Microsoft Corp.",
  "",
  "HIMEM.SYS is testing extended memory... done.",
  "DEVICE=C:\\DOS\\HIMEM.SYS",
  "DEVICE=C:\\DOS\\EMM386.EXE NOEMS",
  "DOS=HIGH,UMB",
  "FILES=40",
  "BUFFERS=20",
  "",
  "C:\\> PATH C:\\DOS;C:\\MDIR",
  "C:\\> SET TEMP=C:\\TEMP",
  "C:\\> mdir",
  "",
  "MDIR-NEXT  0.1.0",
  "두 창을 엽니다...",
];

const state = {
  panel: 0,
  cursor: [8, 4],
};

function $(id) {
  return document.getElementById(id);
}

function itemsOf(panel) {
  return panel === 0 ? LEFT : RIGHT;
}

function displayName(item) {
  return item.file || item.name;
}

function padSize(size) {
  return size;
}

function renderList(target, items, panelIndex) {
  target.innerHTML = items
    .map((item, index) => {
      const selected = state.panel === panelIndex && state.cursor[panelIndex] === index;
      return `<div class="row ${item.kind}${selected ? " selected" : ""}" data-index="${index}">
        <span>${item.name}</span>
        <span>${item.type}</span>
        <span>${padSize(item.size)}</span>
        <span>${item.date}</span>
        <span>${item.time}</span>
      </div>`;
    })
    .join("");
}

function panelStats(items) {
  let files = 0;
  let dirs = 0;
  let bytes = 0;
  for (const item of items) {
    if (item.name === "..") continue;
    if (item.dir) dirs += 1;
    else {
      files += 1;
      bytes += item.bytes;
    }
  }
  return { files, dirs, bytes, count: items.length };
}

function renderTui() {
  renderList($("list-left"), LEFT, 0);
  renderList($("list-right"), RIGHT, 1);
  document.querySelectorAll(".panel").forEach((panel) => {
    const index = Number(panel.dataset.panel);
    const active = index === state.panel;
    panel.classList.toggle("active", active);
    const stats = panelStats(itemsOf(index));
    const mark = active ? ">" : " ";
    $(index === 0 ? "title-left" : "title-right").textContent =
      `${mark} ${PATHS[index]}  ${stats.count}`;
  });
  const pathbar = $("pathbar");
  pathbar.classList.toggle("right-active", state.panel === 1);
  $("path-text").textContent = `Path ${PATHS[state.panel]}`;
  $("volume-text").textContent = `Volume [${VOLUMES[state.panel]}]`;
  const stats = panelStats(itemsOf(state.panel));
  $("info-text").textContent =
    ` File ${stats.files}  Dir ${stats.dirs}  Byte ${stats.bytes}     Byte free 202 GB`;
  const item = itemsOf(state.panel)[state.cursor[state.panel]];
  $("statusbar").textContent = `${state.cursor[state.panel] + 1}/${stats.count}  ${displayName(item)}`;
}

function showToast(text) {
  const toast = $("toast");
  toast.textContent = text;
  toast.classList.remove("hidden");
  window.clearTimeout(showToast.timer);
  showToast.timer = window.setTimeout(() => toast.classList.add("hidden"), 2200);
}

function move(delta) {
  const items = itemsOf(state.panel);
  const next = Math.max(0, Math.min(items.length - 1, state.cursor[state.panel] + delta));
  state.cursor[state.panel] = next;
  renderTui();
}

function handleKey(key) {
  const item = itemsOf(state.panel)[state.cursor[state.panel]];
  if (key === "ArrowUp") move(-1);
  else if (key === "ArrowDown") move(1);
  else if (key === "Home") {
    state.cursor[state.panel] = 0;
    renderTui();
  } else if (key === "End") {
    state.cursor[state.panel] = itemsOf(state.panel).length - 1;
    renderTui();
  } else if (key === "Tab") {
    state.panel = state.panel === 0 ? 1 : 0;
    renderTui();
  } else if (key === "Enter") {
    if (item.dir) showToast(`${item.name} 폴더로 들어갑니다.`);
    else if (["TXT", "LOG", "MD"].includes(item.type)) showToast(`${displayName(item)} 을(를) edit 로 엽니다.`);
    else showToast("지원하지 않습니다.");
  } else if (key === "F1") showToast("F1 도움말\n방향키로 고르고 Enter 로 엽니다.");
  else if (key === "F2") showToast("F2 메뉴\n시스템 정보, 디스크 정보");
  else if (key === "F3") showToast(`${displayName(item)} 보기\nH 헥사    E 인코딩`);
  else if (key === "F4") {
    if (["TXT", "LOG", "MD"].includes(item.type)) showToast(`F4  ${displayName(item)} 편집`);
    else showToast("지원하지 않습니다.");
  } else if (key === "F5") showToast(`${displayName(item)} 을(를)\n반대쪽 폴더로 복사합니다.`);
  else if (key === "F6") showToast(`${displayName(item)} 을(를)\n반대쪽 폴더로 이동합니다.`);
  else if (key === "F7") showToast("새 폴더 이름을 넣습니다.");
  else if (key === "F8") showToast(`${displayName(item)} 을(를) 삭제할까요?`);
  else if (key === "F9") showToast("정렬: 이름 → 확장자 → 크기 → 날짜");
  else if (key === "F10") showToast("F10 종료");
}

function fillFkeys() {
  $("fkeys").innerHTML = FKEYS.map(
    ([num, label], index) =>
      `<button type="button" data-fn="${index + 1}"><b>${num}</b>${label}</button>`
  ).join("");
}

function tickClock() {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  const stamp = `${pad(now.getMonth() + 1)}-${pad(now.getDate())}-${String(now.getFullYear()).slice(2)}  ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
  $("clock").textContent = stamp;
}

function startBoot() {
  const boot = $("boot");
  const text = $("boot-text");
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reduce) {
    boot.classList.add("hidden");
    return;
  }
  let line = 0;
  let done = false;
  const finish = () => {
    if (done) return;
    done = true;
    boot.classList.add("hidden");
    $("tui").focus();
  };
  const step = () => {
    if (done) return;
    if (line >= bootLines.length) {
      window.setTimeout(finish, 700);
      return;
    }
    text.textContent += `${bootLines[line]}\n`;
    boot.scrollTop = boot.scrollHeight;
    line += 1;
    window.setTimeout(step, line < 8 ? 80 : 120);
  };
  step();
  const skip = () => finish();
  window.addEventListener("keydown", skip, { once: true });
  boot.addEventListener("click", skip, { once: true });
}

function bind() {
  fillFkeys();
  renderTui();
  tickClock();
  window.setInterval(tickClock, 1000);

  $("fkeys").addEventListener("click", (event) => {
    const button = event.target.closest("button");
    if (!button) return;
    handleKey(`F${button.dataset.fn}`);
    $("tui").focus();
  });

  document.querySelectorAll(".panel").forEach((panel) => {
    panel.addEventListener("click", (event) => {
      const row = event.target.closest(".row");
      state.panel = Number(panel.dataset.panel);
      if (row) state.cursor[state.panel] = Number(row.dataset.index);
      renderTui();
      $("tui").focus();
    });
  });

  $("tui").addEventListener("keydown", (event) => {
    const keys = ["ArrowUp", "ArrowDown", "Home", "End", "Tab", "Enter", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"];
    if (!keys.includes(event.key)) return;
    event.preventDefault();
    handleKey(event.key);
  });

  document.querySelectorAll("[data-copy]").forEach((button) => {
    button.addEventListener("click", async () => {
      const value = button.getAttribute("data-copy");
      try {
        await navigator.clipboard.writeText(value);
        button.textContent = "복사됨";
        window.setTimeout(() => {
          button.textContent = "복사";
        }, 1200);
      } catch {
        button.textContent = "실패";
      }
    });
  });
}

bind();
startBoot();
