import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { confirm } from "@tauri-apps/plugin-dialog";
import {
  Activity,
  AudioLines,
  BookOpen,
  Boxes,
  Braces,
  ChartNoAxesColumn,
  ChevronDown,
  ChevronUp,
  ChevronsUpDown,
  CircleAlert,
  CircleCheck,
  CircleHelp,
  CirclePlus,
  CircleStop,
  Command,
  Cpu,
  Ellipsis,
  FileBox,
  FileOutput,
  FilePlus,
  FolderOpen,
  HardDrive,
  Keyboard,
  LayoutGrid,
  ListTree,
  Maximize2,
  MemoryStick,
  Minimize2,
  MousePointer2,
  PanelLeft,
  PanelRight,
  Pause,
  Play,
  Plus,
  Redo2,
  RotateCcw,
  Save,
  Search,
  Settings2,
  SlidersHorizontal,
  Square,
  Terminal,
  TriangleAlert,
  Undo2,
  Volume2,
  VolumeX,
  Workflow,
  X,
  type LucideIcon,
} from "lucide-react";
import { Bench, Library, Inspector, addKind } from "./bench";
import { Defs, Art } from "./hardware";
import {
  Dialog,
  MenuHost,
  dismiss,
  menu,
  popupOpen,
  type Action,
} from "./menus";
import { Audio, Scope, stopPlayback } from "./Audio";
const analysis = () => import("./Analysis");
const Analysis = React.lazy(async () => ({
  default: (await analysis()).Analysis,
}));
const Timeline = React.lazy(async () => ({
  default: (await analysis()).Timeline,
}));
import {
  S,
  arrange,
  beginSearch,
  byId,
  capture,
  changed,
  copyParts,
  duplicate,
  edit,
  emit,
  exportResult,
  fault,
  fitAll,
  history,
  init,
  log,
  mute,
  numeric,
  openFile,
  openProject,
  operate,
  paste,
  poll,
  counters,
  refreshScope,
  changeBoard,
  remove,
  render,
  rotate,
  rpc,
  run,
  saveProject,
  say,
  select,
  selected,
  stop,
  switchTab,
  toggleMode,
  useStudio,
  type Tab,
} from "./store";
import {
  analog,
  boardNames,
  type Board,
  bytes,
  clamp,
  component,
  examples,
  fmt,
  kinds,
  leaf,
  type Kind,
} from "./model";
import "./system.css";
import "./shell.css";

const tabs: [Tab, LucideIcon][] = [
  ["Workbench", Boxes],
  ["Audio", AudioLines],
  ["Performance", ChartNoAxesColumn],
  ["Memory", MemoryStick],
  ["Debug", Braces],
];
const drawers: [string, LucideIcon][] = [
  ["Console", Terminal],
  ["Diagnostics", TriangleAlert],
  ["Oscilloscope", Activity],
  ["Event timeline", ListTree],
];
const dialog = (name: string) => {
  S.modal = name;
  emit();
};
function drawer(d: string) {
  S.drawer = S.drawer === d ? "" : d;
  S.max = false;
  emit();
}
function uiActions(): Action[] {
  return [
    ["Open firmware", FileBox, () => openFile("elf"), "Ctrl+O"],
    ["Open project", FolderOpen, () => openFile("daisy"), "Ctrl+Shift+O"],
    ["Create project", FilePlus, () => openProject(-2), "Ctrl+N"],
    ["Explore examples", LayoutGrid, () => dialog("Examples")],
    ["Save", Save, () => saveProject(), "Ctrl+S"],
    ["Save as", Save, () => saveProject(true), "Ctrl+Shift+S"],
    ["Export with assets", FileOutput, () => saveProject(true, true)],
    ["Run or pause", Play, () => run(), "F5"],
    ["Stop", Square, stop, "Shift+F5"],
    ["Capture profile", Activity, capture],
    ["Audio devices", SlidersHorizontal, () => dialog("Devices")],
    ["Import WAV", FolderOpen, () => openFile("wav")],
    [
      "Search components",
      Search,
      () => {
        switchTab("Workbench");
        beginSearch();
      },
      "/",
    ],
    ["Arrange circuit", LayoutGrid, arrange],
    ["Keyboard shortcuts", Keyboard, () => dialog("Keyboard shortcuts"), "?"],
    ["Circuit guide", BookOpen, () => dialog("Circuit guide")],
    ...tabs.map(([t, I]) => [t, I, () => switchTab(t)] as Action),
    ...Object.entries(kinds).map(
      ([t, label]) =>
        [
          "Add " + label,
          Plus,
          () => {
            switchTab("Workbench");
            addKind(t as Kind);
          },
        ] as Action,
    ),
  ];
}
function ProjectMenu() {
  return (
    <>
      <input
        aria-label="Project name"
        placeholder="Project name"
        value={S.p.name}
        maxLength={64}
        onChange={(e) => {
          S.p.name = e.target.value;
          changed();
        }}
      />
      <label className="slot">
        Board
        <select
          value={S.p.board}
          aria-label="Board"
          disabled={S.online}
          onChange={(e) => changeBoard(e.target.value as Board)}
        >
          {Object.entries(boardNames).map(([id, name]) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <div className="projectGrid">
        {uiActions()
          .slice(0, 7)
          .map(([label, I, fn]) => (
            <button
              key={label}
              className="outline"
              onClick={() => {
                dialog("");
                fn();
              }}
            >
              <I />
              {label}
            </button>
          ))}
      </div>
      {S.recovery && (
        <button
          className="outline warn"
          onClick={() => openProject(0, "", true)}
        >
          <RotateCcw />
          Recover unsaved project
        </button>
      )}
      <h4>Recent projects</h4>
      {!S.recent.length && <p>Saved projects appear here.</p>}
      {S.recent.map((path) => (
        <button
          key={path}
          title={path}
          className="listbtn"
          onClick={() => openProject(-1, path)}
        >
          <FolderOpen />
          <span className="cut">{leaf(path)}</span>
        </button>
      ))}
      <small>
        Assets are referenced by filename. Export with assets copies local
        firmware and WAV files next to the project.
      </small>
    </>
  );
}
function Modal() {
  const [term, search] = useState("");
  const c = byId(S.number);
  const [value, set] = useState(String(+(c?.value || 0) * 100));
  const actions = uiActions().filter(([name]) =>
    name.toLowerCase().includes(term.toLowerCase()),
  );
  function apply() {
    const n = Number(value);
    if (c && value.trim() && n >= 0 && n <= 100) {
      operate(c, n / 100);
      dialog("");
    }
  }
  return (
    <Dialog title={S.modal}>
      {S.modal === "Value" && c && (
        <>
          <label className="slot">
            {c.label} (%)
            <input
              type="number"
              min="0"
              max="100"
              step=".01"
              value={value}
              onFocus={(e) => e.target.select()}
              onChange={(e) => set(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") apply();
              }}
            />
          </label>
          <button className="primary" onClick={apply}>
            Apply
          </button>
        </>
      )}
      {S.modal === "Project" && <ProjectMenu />}
      {S.modal === "Commands" && (
        <>
          <input
            placeholder="Find a command…"
            value={term}
            onChange={(e) => search(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && actions.length) {
                dialog("");
                actions[0][2]();
              }
            }}
          />
          <div className="scroll stack" style={{ gap: 2 }}>
            {actions.map(([label, I, fn, key]) => (
              <button
                className="listbtn"
                key={label}
                onClick={() => {
                  dialog("");
                  fn();
                }}
              >
                <I />
                {label}
                {key && <kbd>{key}</kbd>}
              </button>
            ))}
          </div>
        </>
      )}
      {S.modal === "Examples" &&
        examples.map(([name, fw, help], i) => (
          <button className="example" key={name} onClick={() => openProject(i)}>
            <Cpu />
            <div>
              <h3>{name}</h3>
              <p>{help}</p>
            </div>
          </button>
        ))}
      {S.modal === "Replace" && (
        <div className="projectGrid">
          {(Object.keys(kinds) as Kind[]).map((t) => (
            <button
              className="outline"
              key={t}
              onClick={() => {
                edit(() => {
                  const old = selected()!;
                  Object.assign(old, component(t, old.id, old.x, old.y));
                  delete old.low;
                  delete old.key;
                });
                dialog("");
              }}
            >
              <svg width="30" height="30" viewBox="-60 -60 120 120">
                <Art kind={t} />
              </svg>
              {kinds[t]}
            </button>
          ))}
        </div>
      )}
      {S.modal === "Circuit guide" && (
        <>
          <h3>{S.p.name}</h3>
          <p>{S.p.help}</p>
          <p>
            Run boots your ELF with a stereo file as input. No devices open in
            Buffered mode. For a repeatable WAV capture, choose Render in Audio.
          </p>
          <p>
            Right-click for quick actions or Shift + right-click for a list. In
            Edit mode, drag a terminal to a highlighted pad or set its
            connection in the inspector.
          </p>
          <label className="slot">
            Press and drag marking menu
            <input
              type="checkbox"
              checked={S.marking}
              onChange={() => {
                S.marking = !S.marking;
                emit();
              }}
            />
          </label>
          <label className="slot">
            Record next session’s controls
            <input
              type="checkbox"
              disabled={S.online}
              checked={S.record}
              onChange={() => {
                S.record = !S.record;
                emit();
              }}
            />
          </label>
          {S.take && (
            <button className="outline" onClick={() => exportResult(true)}>
              Export last recording
            </button>
          )}
          <button onClick={() => dialog("Examples")}>Explore examples</button>
        </>
      )}
      {S.modal === "Keyboard shortcuts" &&
        [
          ["Commands", "Ctrl + K"],
          ["Run / pause · Stop", "F5 · Shift + F5"],
          ["Focus canvas · Fit all · Fit selection", "F11 · F · Shift + F"],
          ["Edit / Interact · Temporary swap", "E · Alt"],
          ["Pan · Zoom", "Space + drag · Wheel"],
          ["Add to selection", "Shift + click"],
          ["Duplicate · Rotate · Delete", "Ctrl + D · R · Del"],
          ["Copy · Paste · Undo · Redo", "Ctrl + C / V / Z / Y"],
          ["Fine adjustment · Numeric entry", "Shift + drag · Double-click"],
          ["Component library search", "/"],
          ["Menu · List", "Right-click · Shift + right-click"],
        ].map(([a, b]) => (
          <div className="slot" key={a}>
            {a}
            <kbd>{b}</kbd>
          </div>
        ))}
      {S.modal === "Devices" && (
        <>
          <p>
            48 kHz · Stereo PCM16. Buffered mode uses the file clock. Live mode
            is experimental and requires explicit device access.
          </p>
          <label className="slot">
            Block frames
            <select
              disabled={S.online}
              value={S.p.frames}
              onChange={(e) => {
                S.p.frames = +e.target.value;
                changed();
              }}
            >
              {[64, 128, 256, 512, 1024, 2048, 4096].map((n) => (
                <option key={n}>{n}</option>
              ))}
            </select>
          </label>
          <label className="slot">
            Prebuffer blocks
            <select
              disabled={S.online}
              value={S.p.blocks}
              onChange={(e) => {
                S.p.blocks = +e.target.value;
                changed();
              }}
            >
              {[1, 2, 3, 4, 6, 8, 12, 16].map((n) => (
                <option key={n}>{n}</option>
              ))}
            </select>
          </label>
          <button
            className="outline"
            disabled={S.online}
            onClick={async () => {
              try {
                S.devices = await rpc("devices");
                S.input = S.output = -1;
                emit();
              } catch (e) {
                dialog("");
                fault(e);
              }
            }}
          >
            List physical devices
          </button>
          {(["input", "output"] as const).map((k) => (
            <label className="stack" key={k}>
              Live {k}
              <select
                disabled={S.online}
                value={S[k]}
                onChange={(e) => {
                  S[k] = +e.target.value;
                  emit();
                }}
              >
                <option value={-1}>Select a device…</option>
                {S.devices
                  .filter((d) => d[k + "s"] >= 2)
                  .map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.api} · {d.name}
                    </option>
                  ))}
              </select>
            </label>
          ))}
          <small>
            Use compatible line inputs and outputs. Check routing and levels
            before unmuting. Backend buffer times exclude physical round-trip
            latency.
          </small>
          <button
            className="primary"
            disabled={S.online || S.input < 0 || S.output < 0}
            onClick={() => {
              S.mode = "Live";
              void run(false, true);
            }}
          >
            Connect live devices · muted
          </button>
        </>
      )}
    </Dialog>
  );
}
function Toolbar() {
  const pause = S.online && !S.status.paused && S.state !== "Fault",
    live = S.state === "Live";
  return (
    <>
      <header>
        <button
          className="brand"
          title="Project and examples"
          onClick={() => dialog("Project")}
        >
          <svg width="30" height="30" viewBox="0 0 64 64" aria-hidden="true"><path fill="#55DCC5" d="M8 33C9 17 22 8 39 8H56V25H46L37 34L29 18L14 33Z M56 31C55 47 42 56 25 56H8V39H18L27 30L35 46L50 31Z"/></svg>
          SeedBench
        </button>
        <span className="sep" />
        <button
          className="projectName"
          title="Open, save or create project"
          onClick={() => dialog("Project")}
        >
          <FolderOpen />
          <strong className="cut">
            {S.p.name}
            {S.dirty ? " *" : ""}
          </strong>
          <ChevronDown />
        </button>
        <span className="dim">/</span>
        <button
          className="mono file"
          title="Open firmware"
          onClick={() => openFile("elf")}
        >
          <FileBox />
          {S.image || "Open ELF"}
        </button>
        <div className="transport row">
          <button
            disabled={!!S.busy}
            className="primary"
            onClick={() => run()}
            title="F5"
          >
            {live ? (
              <Square />
            ) : pause ? (
              <Pause />
            ) : (
              <Play fill="currentColor" />
            )}
            {live
              ? "Stop live"
              : pause
                ? "Pause"
                : S.mode === "Offline"
                  ? "Render"
                  : S.status.paused
                    ? "Resume"
                    : "Run"}
          </button>
          <button
            title="Stop · Shift+F5"
            disabled={!S.online || !!S.busy}
            onClick={stop}
          >
            <Square fill="currentColor" />
          </button>
          <button
            title="Reset and reboot firmware"
            disabled={!S.image || !!S.busy || S.mode !== "Buffered"}
            onClick={() => run(true)}
          >
            <RotateCcw />
          </button>
        </div>
        <div className="grow" />
        <button
          className="audioMode"
          disabled={S.online}
          title="Audio mode"
          onClick={(e) =>
            menu(
              e.clientX,
              48,
              [
                ...["Offline", "Buffered", "Live"].map(
                  (m) =>
                    [
                      m === "Live" ? "Experimental live" : m,
                      AudioLines,
                      () => {
                        S.mode = m;
                        emit();
                        if (m === "Live") dialog("Devices");
                      },
                    ] as Action,
                ),
                ["Audio settings", Settings2, () => dialog("Devices")],
              ],
              true,
            )
          }
        >
          <AudioLines />
          {S.mode}
          <ChevronDown />
        </button>
        <button
          title={
            live
              ? "Toggle physical monitoring"
              : "Audio is muted by default · open Audio"
          }
          className="icon"
          onClick={() => (live ? mute() : switchTab("Audio"))}
        >
          {(live && !S.status.muted) || (!S.audioUI.muted && !live) ? (
            <Volume2 />
          ) : (
            <VolumeX />
          )}
        </button>
        <span className="sep" />
        <button
          title="Commands · Ctrl+K"
          className="icon"
          onClick={() => dialog("Commands")}
        >
          <Search />
        </button>
        <button
          className="icon"
          title="Help and shortcuts"
          onClick={(e) =>
            menu(
              e.clientX,
              45,
              [
                ["Circuit guide", BookOpen, () => dialog("Circuit guide")],
                [
                  "Keyboard shortcuts",
                  Keyboard,
                  () => dialog("Keyboard shortcuts"),
                ],
                ["Examples", LayoutGrid, () => dialog("Examples")],
              ],
              true,
            )
          }
        >
          <CircleHelp />
        </button>
      </header>
      <nav>
        {tabs.map(([t, I]) => (
          <button
            key={t}
            className={S.tab === t ? "here" : ""}
            onClick={() => switchTab(t)}
          >
            <I />
            {t}
          </button>
        ))}
        <div className="grow" />
        {S.tab === "Workbench" && (
          <>
            <button
              title="Circuit guide and recording"
              onClick={() => dialog("Circuit guide")}
            >
              <BookOpen />
              Guide
            </button>
            <span className="sep" />
            <button
              className={"icon " + (S.library ? "active" : "")}
              title="Component library"
              onClick={() => {
                S.library = !S.library;
                emit();
              }}
            >
              <PanelLeft />
            </button>
            <button
              className={
                "icon " +
                ((S.pinned || S.sel.length || S.pin) && !S.hidden
                  ? "active"
                  : "")
              }
              title="Inspector"
              onClick={() => {
                if (!S.sel.length && !S.pin) S.pinned = true;
                S.hidden =
                  !S.hidden &&
                  (!!S.sel.length ||
                    !!S.pin ||
                    (S.pinned &&
                      document.querySelector(".inspector") !== null));
                emit();
              }}
            >
              <PanelRight />
            </button>
          </>
        )}
      </nav>
    </>
  );
}
function Drawer() {
  counters.use();
  const t = S.status,
    mem = t.health?.memory?.managed_bytes;
  const errors = S.logs.filter((x) => x.kind === "error").length,
    warning = S.logs.filter((x) => x.kind === "warning").length;
  const drop = t.input_overruns || 0,
    gap = t.output_underruns || 0;
  return (
    <>
      {S.drawer && (
        <div
          className="drawer"
          style={{
            height: S.max
              ? "calc(100vh - 171px)"
              : Math.min(S.height, innerHeight - 300),
          }}
        >
          <div
            className="resizer"
            onPointerDown={(e) => {
              const el = e.target as HTMLElement;
              el.setPointerCapture(e.pointerId);
              el.onpointermove = (ev) => {
                S.max = false;
                S.height = clamp(
                  innerHeight - ev.clientY - 56,
                  120,
                  innerHeight - 300,
                );
                emit();
              };
              el.onlostpointercapture = () => (el.onpointermove = null);
            }}
          />
          <div className="between">
            <h3>{S.drawer}</h3>
            <div>
              <button
                title="Maximize or restore"
                onClick={() => {
                  S.max = !S.max;
                  emit();
                }}
              >
                {S.max ? <Minimize2 /> : <Maximize2 />}
              </button>
              <button title="Close drawer" onClick={() => drawer(S.drawer)}>
                <X />
              </button>
            </div>
          </div>
          <div className="scroll grow">
            {S.drawer === "Oscilloscope" ? (
              <Scope />
            ) : S.drawer === "Event timeline" ? (
              <React.Suspense fallback={null}>
                <Timeline />
              </React.Suspense>
            ) : (
              S.logs
                .filter((l) => S.drawer === "Console" || l.kind !== "info")
                .reverse()
                .map((l, i) => (
                  <div
                    key={i}
                    className={
                      "log mono " + (l.kind === "warning" ? "warn" : l.kind)
                    }
                  >
                    <span className="dim">{l.time}</span> {l.text}
                  </div>
                ))
            )}
            {S.drawer === "Diagnostics" && !errors && !warning && (
              <p>No diagnostic events.</p>
            )}
          </div>
        </div>
      )}
      <footer className="between">
        <div className="row">
          {drawers.map(([name, I]) => (
            <button
              key={name}
              className={S.drawer === name ? "active" : ""}
              onClick={() => drawer(name)}
            >
              <I />
              {name}
            </button>
          ))}
        </div>
        <button title="Toggle console" onClick={() => drawer("Console")}>
          {S.drawer ? <ChevronDown /> : <ChevronUp />}
        </button>
      </footer>
      <div className="status row">
        <span
          className={
            "row " + (S.busy ? "warn" : S.state === "Fault" ? "error" : "good")
          }
        >
          <span className="light" />
          {S.busy || S.state}
        </span>
        <span className="sep" />
        {S.online && (
          <>
            <span>
              {t.speed == null ? "—" : t.speed.toFixed(2) + "×"} audio speed
            </span>
            <span className={drop + gap ? "warn" : ""}>
              {drop} drops · {gap} gaps
            </span>
            <span>Out {t.output_frames} fr</span>
          </>
        )}
        {!S.online && (
          <span>
            {S.mode === "Live"
              ? "Devices closed"
              : S.mode === "Buffered"
                ? "File input · devices closed"
                : "Offline WAV"}
          </span>
        )}
        <div className="grow" />
        {mem ? (
          <span>Renode managed {bytes(mem)}</span>
        ) : (
          S.memory.banks && (
            <span>Flash {bytes(S.memory.banks.FLASH?.footprint)}</span>
          )
        )}
        <span className="sep" />
        <button title="Show diagnostics" onClick={() => drawer("Diagnostics")}>
          <TriangleAlert />
          {warning}
          <CircleAlert />
          {errors}
        </button>
      </div>
    </>
  );
}
function shortcuts(e: KeyboardEvent) {
  if (e.key === "Escape" && e.type === "keydown") {
    S.modal = "";
    S.focus = false;
    S.drawer = "";
    select();
    return;
  }
  if (
    S.modal ||
    popupOpen() ||
    (e.target instanceof Element &&
      e.target.closest("input,textarea,select,[contenteditable]"))
  )
    return;
  const k = e.key.toLowerCase(),
    ctrl = e.ctrlKey || e.metaKey;
  const binding =
    !ctrl &&
    !S.edit &&
    S.p.parts.find(
      (c) =>
        ["input", "toggle", "button"].includes(c.type) &&
        c.key?.toLowerCase() === k,
    );
  if (binding) {
    if (!e.repeat && (binding.type === "button" || e.type === "keydown"))
      operate(
        binding,
        binding.type === "button" ? e.type === "keydown" : !binding.value,
      );
    return;
  }
  if (e.type !== "keydown") return;
  const shortcuts: Record<string, () => unknown> = ctrl
    ? {
        o: () => openFile(e.shiftKey ? "daisy" : "elf"),
        s: () => saveProject(e.shiftKey),
        k: () => dialog("Commands"),
        n: () => openProject(-2),
        z: () => history(!e.shiftKey),
        y: () => history(false),
        d: duplicate,
        c: copyParts,
        v: paste,
        a: () => select(S.p.parts.map((c) => c.id)),
      }
    : {
        f5: () => (e.shiftKey ? stop() : run()),
        "?": () => dialog("Keyboard shortcuts"),
        ...(S.tab === "Workbench"
          ? {
              e: toggleMode,
              r: rotate,
              delete: remove,
              "/": () => beginSearch(),
              f11: () => {
                S.focus = !S.focus;
                emit();
              },
            }
          : {}),
      };
  if (shortcuts[k] && (k !== "tab" || e.target === document.body)) {
    e.preventDefault();
    if (!e.repeat) shortcuts[k]();
  }
}
const staticDefs = <Defs />;
function App() {
  useStudio();
  useEffect(() => {
    if (!S.online) return;
    let closed = false,
      timer = 0;
    const next = async () => {
      await poll();
      if (!closed)
        timer = window.setTimeout(
          next,
          S.suspended || S.status.paused ? 1000 : 300,
        );
    };
    timer = window.setTimeout(next, 250);
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  }, [S.online]);
  useEffect(() => {
    if (
      !S.online ||
      S.status.paused ||
      (S.tab !== "Audio" && S.drawer !== "Oscilloscope")
    )
      return;
    const timer = setInterval(refreshScope, 60);
    return () => clearInterval(timer);
  }, [S.tab, S.drawer, S.online, S.status.paused, S.suspended]);
  useEffect(() => {
    void init();

    window.addEventListener("keydown", shortcuts);
    window.addEventListener("keyup", shortcuts);
    const app = getCurrentWindow();
    const off = app.onDragDropEvent((e) => {
      if (e.payload.type === "drop") {
        const path = e.payload.paths[0];
        const ext = path?.split(".").pop()?.toLowerCase();
        if (ext && ["wav", "elf", "daisy"].includes(ext))
          void openFile(ext, path);
        else say("Drop a .wav, .elf or .daisy file");
      }
    });
    const close = app.onCloseRequested(async (e) => {
      e.preventDefault();
      if (S.busy) {
        say("Finish the current operation before closing.");
        return;
      }
      if (
        S.dirty &&
        !(await confirm("Close and keep the unsaved recovery copy?"))
      )
        return;
      if (S.dirty)
        localStorage.setItem(
          "recovery",
          JSON.stringify({ p: S.p, fw: S.fw, file: S.file, path: S.path }),
        );
      stopPlayback();
      if (S.online) await stop();
      await app.destroy();
    });
    return () => {
      window.removeEventListener("keydown", shortcuts);
      window.removeEventListener("keyup", shortcuts);
      void off.then((f) => f());
      void close.then((f) => f());
    };
  }, []);
  return (
    <div
      className="app"
      onContextMenu={(e) => {
        if (!(e.target as Element).closest("input,textarea"))
          e.preventDefault();
      }}
    >
      {staticDefs}
      {!S.focus && <Toolbar />}
      <main className="grow">
        {S.tab === "Workbench" ? (
          <>
            {S.library && !S.focus && <Library />}
            <Bench />
            {!S.focus && <Inspector />}
          </>
        ) : S.tab === "Audio" ? (
          <Audio />
        ) : (
          <React.Suspense fallback={<p className="pad">Opening analysis…</p>}>
            <Analysis />
          </React.Suspense>
        )}
      </main>
      {!S.focus && <Drawer />}
      {S.msg && <div className="toast">{S.msg}</div>}
      {S.modal && <Modal key={S.modal} />}
      <MenuHost />
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
