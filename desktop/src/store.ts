import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save, confirm } from "@tauri-apps/plugin-dialog";
import {
  analog,
  clamp,
  copy,
  example,
  leaf,
  output,
  panel,
  pins,
  type Meta,
  type Board,
  validateProject,
  type Kind,
  type Part,
  type Pin,
  type Project,
  type Point,
} from "./model";
export type Data = Record<string, any>;
export type Tab = "Workbench" | "Audio" | "Performance" | "Memory" | "Debug";
export type Log = { time: string; text: string; kind: string };
// Only explicit editor changes invalidate the shell. Fast views own their subscriptions.
function signal() {
  let serial = 0;
  const subs = new Set<() => void>();
  const subscribe = (f: () => void) => {
    subs.add(f);
    return () => {
      subs.delete(f);
    };
  };
  const snapshot = () => serial;
  return {
    use() {
      useSyncExternalStore(subscribe, snapshot);
    },
    send() {
      serial++;
      subs.forEach((f) => f());
    },
  };
}
export const cursorTick = signal(),
  counters = signal(),
  gpio = signal(),
  scope = signal(),
  viewport = signal();
export const audioSamples = { inputs: [] as Int16Array[] };
const listeners = new Set<() => void>();
let revision = 0;
export function emit() {
  revision++;
  listeners.forEach((f) => f());
}
export function useStudio() {
  useSyncExternalStore(
    (f) => {
      listeners.add(f);
      return () => listeners.delete(f);
    },
    () => revision,
  );
  return S;
}
export function stored(key: string, fallback: any) {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null") ?? fallback;
  } catch {
    return fallback;
  }
}
export const persist = (k: string, v: unknown) =>
  localStorage.setItem(k, JSON.stringify(v));
export const S = {
  p: example(),
  path: "",
  fw: "",
  file: "demo",
  image: "",
  dirty: false,
  busy: "",
  online: false,
  state: "Ready",
  pins: [] as Pin[],
  tab: "Workbench" as Tab,
  mode: "Buffered",
  library: true,
  focus: false,
  edit: false,
  drawer: "",
  height: 205,
  max: false,
  pinned: false,
  hidden: false,
  sel: [] as string[],
  wire: -1,
  pin: "",
  zoom: { z: 1, x: 0, y: 0 },
  fit: true,
  filter: "",
  cat: "",
  modal: "",
  number: "",
  help: true,
  logs: [] as Log[],
  error: "",
  msg: "",
  status: {} as Data,
  render: {} as Data,
  profile: {} as Data,
  memory: {} as Data,
  lastEvents: [] as Data[],
  audio: new Int16Array(),
  processed: new Int16Array(),
  suspended: false,
  record: false,
  take: false,
  favorites: stored("favorites", []) as Kind[],
  recent: stored("recent", []) as string[],
  used: stored("used", []) as Kind[],
  devices: [] as Data[],
  input: -1,
  output: -1,
  audioUI: {
    start: 0,
    end: 1,
    loop: false,
    track: 0,
    cursor: 0,
    zoom: 1,
    pan: 0,
    rack: true,
    muted: true,
  },
  recovery: stored("recovery", null),
  overhead: false,
  showHelp: false,
  marking: false,
  viewRegion: "FLASH",
};
export const selected = () => S.p.parts.find((c) => c.id === S.sel[0]);
export const byId = (id: string) => S.p.parts.find((c) => c.id === id);
export const firmwareArgs = () => ({
  firmware: S.fw,
  hash: S.p.hash,
  board: S.p.board,
});
let pinMeta: Meta;
export function boardPins(board: Board) {
  return pins(pinMeta, board);
}
export function changeBoard(board: Board) {
  if (!allowed() || board === S.p.board) return;
  const next = boardPins(board);
  const missing = S.p.parts
    .flatMap((c) => c.wires.map((w) => w.pin))
    .filter(
      (pin) => pin && !next.some((p) => p.id === pin || p.analog === pin),
    );
  if (missing.length) {
    say("Disconnect unavailable pins first · " + missing.join(", "));
    return;
  }
  remember();
  S.p.board = board;
  resetBoard();
  changed();
}
function resetBoard() {
  S.pins = boardPins(S.p.board);
  S.processed = new Int16Array();
  S.profile = {};
  S.memory = staticMemory;
  S.status = {};
  S.render = {};
  S.lastEvents = [];
  S.take = false;
  window.dispatchEvent(new Event("stop-playback"));
  select();
  fitAll();
}
let staticMemory: Data = {};
export function log(text: string, kind = "info") {
  S.logs = [
    ...S.logs.slice(-299),
    { time: new Date().toTimeString().slice(0, 8), text, kind },
  ];
  emit();
}
let toast = 0;
export function say(text: string) {
  S.msg = text;
  clearTimeout(toast);
  toast = window.setTimeout(() => {
    S.msg = "";
    emit();
  }, 3800);
  emit();
}
export function fault(err: unknown) {
  S.error = err instanceof Error ? err.message : String(err);
  log(S.error, "error");
  S.drawer = "Diagnostics";
  emit();
}
export async function rpc(op: string, args: Data = {}) {
  const reply = await invoke<Data>("request", { payload: { op, ...args } });
  if ("error" in reply) throw Error(reply.error);
  return reply.result;
}
async function job(name: string, fn: () => Promise<void>) {
  if (S.busy) return;
  S.busy = name;
  S.error = "";
  log(name);
  try {
    await fn();
  } catch (e) {
    fault(e);
  } finally {
    S.busy = "";
    emit();
  }
}
export function pick(ext: string) {
  return open({
    multiple: false,
    directory: false,
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
}
export function switchTab(tab: Tab) {
  S.tab = tab;
  S.focus = false;
  S.modal = "";
  emit();
}
export function select(ids: string[] = [], wire = -1, pin = "") {
  S.sel = ids;
  S.wire = wire;
  S.pin = pin;
  S.hidden = false;
  emit();
}
function preferences() {
  S.p.prefs = {
    library: S.library,
    rack: S.audioUI.rack,
    marking: S.marking,
    mode: S.mode === "Offline" ? "Offline" : "Buffered",
  };
}
const undo: Project[] = [],
  redo: Project[] = [];
let clipboard: Part[] = [];
export function remember() {
  undo.push(copy(S.p));
  if (undo.length > 80) undo.shift();
  redo.length = 0;
}
let auto = 0;
export function changed() {
  preferences();
  S.dirty = true;
  clearTimeout(auto);
  auto = window.setTimeout(() => {
    persist("recovery", { p: S.p, fw: S.fw, file: S.file, path: S.path });
  }, 350);
  emit();
}
export function allowed() {
  if (S.online || S.busy) {
    say("Stop firmware before editing the circuit");
    return false;
  }
  return true;
}
export function edit(fn: () => void) {
  if (!allowed()) return;
  remember();
  fn();
  changed();
}
export function history(back: boolean) {
  const from = back ? undo : redo,
    to = back ? redo : undo;
  if (!from.length || !allowed()) return;
  to.push(copy(S.p));
  const previous = S.p.board;
  S.p = from.pop()!;
  if (previous !== S.p.board) resetBoard();
  select();
  changed();
}
export function remove() {
  if (!S.sel.length) return;
  edit(() => {
    if (S.wire >= 0 && selected()) {
      const w = selected()!.wires[S.wire];
      w.pin = "";
      w.points = [];
    } else S.p.parts = S.p.parts.filter((c) => !S.sel.includes(c.id));
    select();
  });
}
export function copyParts() {
  clipboard = copy(S.p.parts.filter((c) => S.sel.includes(c.id)));
}
export function newId(t: string) {
  let n = 1;
  while (byId(t + n)) n++;
  return t + n;
}
export function paste() {
  if (!clipboard.length || S.p.parts.length + clipboard.length > 64) return;
  edit(() => {
    const ids = clipboard.map((o) => {
      const c = copy(o);
      delete c.key;
      c.id = newId(c.type);
      c.x += 48;
      c.y += 48;
      c.wires.forEach((w) => {
        w.pin = "";
        w.points = [];
      });
      S.p.parts.push(c);
      return c.id;
    });
    select(ids);
    S.edit = true;
  });
}
export function duplicate() {
  copyParts();
  paste();
}
export function rotate() {
  edit(() =>
    S.p.parts.forEach((c) => {
      if (S.sel.includes(c.id)) c.rotation = (c.rotation + 90) % 360;
    }),
  );
}
export function toggleMode() {
  if (allowed()) {
    S.edit = !S.edit;
    emit();
  }
}
export function fitAll() {
  S.fit = true;
  emit();
  window.dispatchEvent(new Event("fit-all"));
}
export function beginSearch(cat = "") {
  S.cat = cat;
  S.filter = "";
  S.library = true;
  S.focus = false;
  emit();
  setTimeout(() => document.getElementById("search")?.focus(), 50);
}
export function arrange() {
  edit(() => {
    const n = S.p.parts.length;
    S.p.parts.forEach((p, i) => {
      const side = i >= Math.ceil(n / 2);
      p.x = side ? 420 : -420;
      p.y = ((i % Math.ceil(n / 2)) - (Math.ceil(n / 2) - 1) / 2) * 192;
      p.wires.forEach((w) => (w.points = []));
    });
    fitAll();
  });
}
export function numeric(c: Part) {
  S.number = c.id;
  S.modal = "Value";
  emit();
}
const pending: { id: string; value: number | boolean }[] = [];
let sending = false;
async function flush() {
  if (sending || !pending.length || !S.online) return;
  sending = true;
  try {
    await rpc("control", { events: pending.splice(0, 64) });
  } catch (e) {
    fault(e);
  } finally {
    sending = false;
    if (pending.length) setTimeout(flush, 18);
  }
}
export function operate(c: Part, value: number | boolean, push = false) {
  if (output(c.type) || S.busy) return;
  if (analog(c.type)) value = clamp(+value, 0, 1);
  if (!push) c.value = c.type === "encoder" ? +c.value + +value : value;
  if (S.online && c.wires.every((w) => w.pin)) {
    const id = c.id + (push ? ".push" : "");
    if (analog(c.type) && pending.at(-1)?.id === id) pending.pop();
    if (pending.length >= 128) {
      say("Control queue full");
      return;
    }
    pending.push({ id, value });
    void flush();
  }
  if (!push) changed();
  else emit();
}
async function samples(lane: string) {
  return new Int16Array(await invoke<ArrayBuffer>("samples", { lane }));
}
let scopeBusy = false;
export async function refreshScope() {
  if (
    scopeBusy ||
    S.suspended ||
    S.busy ||
    !S.online ||
    S.status.paused ||
    S.state === "Fault"
  )
    return;
  scopeBusy = true;
  try {
    const data = await samples("scope");
    if (S.online && !S.busy && !S.suspended && data.length) {
      audioSamples.inputs = [
        data.subarray(0, data.length / 2),
        data.subarray(data.length / 2),
      ];
      scope.send();
    }
  } catch (e) {
    if (S.online) fault(e);
  } finally {
    scopeBusy = false;
  }
}
function status(t: Data, incremental = false) {
  const previous = S.status,
    state = S.state;
  S.status = t;
  S.state = t.fault
    ? "Fault"
    : t.paused
      ? "Paused"
      : t.state === "streaming"
        ? "Live"
        : t.state === "ready"
          ? "Running"
          : "Stopped";

  if (t.health && S.lastEvents.at(-1)?.virtual_ns !== t.health.virtual_ns)
    S.lastEvents = [...S.lastEvents.slice(-179), t.health];
  if (t.command_error && S.logs.at(-1)?.text !== t.command_error)
    log(t.command_error, "warning");
  if (t.fault && S.error !== t.fault) fault(t.fault);
  if (!incremental || state !== S.state || previous.muted !== t.muted) emit();
  else if (!S.suspended) {
    counters.send();
    if (JSON.stringify(t.controls) !== JSON.stringify(previous.controls))
      gpio.send();
  }
}
let polling = false;
export async function poll() {
  if (!S.online || S.busy || polling) return;
  polling = true;
  try {
    const t = await rpc("status", { compact: true });
    if (S.online && !S.busy) {
      const restore = S.suspended && !t.minimized;
      S.suspended = !!t.minimized;
      status(t, !restore);
    }
  } catch (e) {
    S.online = false;
    S.state = "Fault";
    fault(e);
  } finally {
    polling = false;
  }
}
export function stop() {
  return job("Stopping firmware", async () => {
    pending.length = 0;
    try {
      const t = await rpc("stop");
      status(t);
      if (S.record) S.take = true;
      log("Machine stopped");
    } finally {
      S.online = false;
      audioSamples.inputs = [];
      S.suspended = false;
      S.status.paused = false;
    }
  });
}
export async function run(reset = false, devices = false) {
  window.dispatchEvent(new Event("stop-playback"));
  S.audioUI.muted = true;
  if (S.online && !reset) {
    if (S.state === "Fault") {
      await stop();
      return run(true);
    }
    if (S.state === "Live") return stop();
    return job(S.status.paused ? "Resuming" : "Pausing", async () =>
      status(await rpc("pause")),
    );
  }
  if (!S.image) {
    S.modal = "Project";
    emit();
    return;
  }
  if (devices) {
    if (S.input < 0 || S.output < 0) {
      say("Choose both audio devices");
      return;
    }
    if (
      !(await confirm(
        "Open the selected physical input and output now? Monitoring starts muted.",
        { title: "Experimental live audio" },
      ))
    )
      return;
  }
  if (reset && S.online) await stop();
  if (S.mode === "Live" && !devices) {
    S.modal = "Devices";
    emit();
    return;
  }
  if (S.mode === "Offline" && !devices) return render();
  if (!devices && !S.audio.length)
    return fault("Import a WAV before running buffered audio.");
  return job("Booting ARM firmware", async () => {
    S.edit = false;
    S.modal = "";
    S.lastEvents = [];
    audioSamples.inputs = [];
    const start = await rpc("start", {
      ...firmwareArgs(),
      frames: S.p.frames,
      blocks: S.p.blocks,
      panel: panel(S.p),
      devices: devices ? [S.input, S.output] : null,
      record: S.record,
      binary: true,
    });
    S.online = true;
    S.render = {};
    status(start);
    log(
      "ARM running · " +
        S.image +
        " · " +
        start.initialization_s.toFixed(3) +
        " s initialization",
    );
  });
}
export async function mute() {
  if (S.state === "Live")
    await job("Setting monitor level", async () =>
      status(await rpc("mute", { muted: !S.status.muted })),
    );
}
export function render() {
  if (!allowed() || !S.image) return;
  window.dispatchEvent(new Event("stop-playback"));
  if (!S.audio.length) return fault("Import a WAV before rendering.");
  return job("Rendering through Renode", async () => {
    const r = await rpc("render", {
      binary: true,
      ...firmwareArgs(),
      panel: panel(S.p),
      tail: S.p.tail,
    });
    S.processed = await samples("output");
    S.audioUI.track = 1;
    S.audioUI.cursor = 0;
    S.render = r;
    S.status = { health: r.health, controls: r.controls };
    S.state = "Rendered";
    log(
      "Rendered " +
        S.processed.length / 2 +
        " stereo frames in " +
        r.elapsed.toFixed(3) +
        " s",
    );
    say("Render complete · compare both tracks");
  });
}
export function capture() {
  if (!allowed() || !S.image) return;
  return job("Profiling a fresh boot", async () => {
    const r = await rpc("profile", { ...firmwareArgs(), overhead: S.overhead });
    S.profile = r;
    S.memory = r.memory;
    log(
      "Profile captured · " +
        r.cpu.executed_instructions.toLocaleString() +
        " instructions",
    );
    for (const issue of r.audio.issues) log(issue, "warning");
  });
}
function recent(path: string) {
  S.recent = [path, ...S.recent.filter((x) => x !== path)].slice(0, 7);
  persist("recent", S.recent);
}
async function loadImage(ref: string, expected = "") {
  window.dispatchEvent(new Event("stop-playback"));
  S.audioUI.muted = true;
  S.image = "";
  S.memory = {};
  S.profile = {};
  S.status = {};
  S.render = {};
  S.processed = new Int16Array();
  S.lastEvents = [];
  const img = await rpc("image", { firmware: ref });
  if (expected && img.hash !== expected)
    throw Error(
      "ELF fingerprint mismatch. Use Open firmware to explicitly replace it.",
    );
  S.image = img.name;
  S.fw = ref;
  S.lastEvents = [];
  S.p.firmware = ref.startsWith("example:") ? ref : leaf(ref);
  S.p.hash = img.hash;
  staticMemory = S.memory = img.memory;
  S.state = "Ready";
  log("Loaded " + img.name + " · SHA-256 " + img.hash.slice(0, 12));
}
async function loadAudio(path: string) {
  window.dispatchEvent(new Event("stop-playback"));
  await rpc("audio", { path, binary: true });
  S.audio = await samples("input");
  S.file = path;
  S.p.audioFile = leaf(path);
  S.processed = new Int16Array();
  S.render = {};
  Object.assign(S.audioUI, {
    cursor: 0,
    start: 0,
    end: 1,
    track: 0,
    pan: 0,
    zoom: 1,
    muted: true,
  });
}
export async function openFile(ext: string, path?: string) {
  if (!allowed()) return;
  path = path || (await pick(ext)) || "";
  if (!path) return;
  S.modal = "";
  if (ext === "daisy") return openProject(-1, path);
  await job("Loading " + leaf(path), async () => {
    if (ext === "wav") {
      await loadAudio(path);
      switchTab("Audio");
    } else await loadImage(path);
    changed();
  });
}
export async function openProject(i = 0, path = "", recovery = false) {
  if (!allowed()) return;
  if (
    S.dirty &&
    !recovery &&
    !(await confirm("Replace the current unsaved project?"))
  )
    return;
  await job("Opening project", async () => {
    const r = recovery ? S.recovery : null;
    const disk = path ? await rpc("open", { path }) : null;
    const p: Project = r?.p ?? disk?.project ?? example(Math.max(0, i));
    if (i === -2) {
      p.name = "Untitled";
      p.parts = [];
      p.help = "Drag components from the library and open a firmware ELF.";
      p.firmware = "";
      p.hash = "";
    }
    const next = boardPins(p.board);
    validateProject(p, next);
    S.pins = next;
    staticMemory = {};
    window.dispatchEvent(new Event("stop-playback"));
    Object.assign(S, {
      p,
      path: r?.path || path,
      mode: "Buffered",
      dirty: recovery,
      edit: i === -2,
      modal: "",
      drawer: "",
      take: false,
      state: "Ready",
      image: "",
      status: {},
      memory: {},
      render: {},
      profile: {},
      lastEvents: [],
      audio: new Int16Array(),
      processed: new Int16Array(),
      fw: r?.fw ?? disk?.firmware ?? p.firmware,
      file: r?.file ?? disk?.audioFile ?? p.audioFile,
      help: true,
    });
    if (p.prefs) {
      S.library = p.prefs.library !== false;
      S.audioUI.rack = p.prefs.rack !== false;
      S.marking = p.prefs.marking === true;
      S.mode = p.prefs.mode === "Offline" ? "Offline" : "Buffered";
    }
    undo.length = redo.length = 0;
    clearTimeout(auto);
    select();
    switchTab("Workbench");
    fitAll();
    if (path) recent(path);
    if (!recovery && (path || i !== 0 || S.dirty)) {
      S.recovery = null;
      localStorage.removeItem("recovery");
    }
    let failure = "";
    try {
      if (S.fw) await loadImage(S.fw, p.hash);
    } catch (e) {
      failure = String(e) + " · Locate the ELF using Open firmware.";
    }
    try {
      await loadAudio(S.file);
    } catch (e) {
      failure += " " + String(e) + " · Locate the WAV using Import.";
    }
    if (failure) throw Error(failure);
  });
}
export async function saveProject(as = false, assets = false) {
  const path =
    (!as && S.path) ||
    (await save({
      defaultPath: S.p.name + ".daisy",
      filters: [{ name: "SeedBench project", extensions: ["daisy"] }],
    }));
  if (!path) return;
  await job("Saving project", async () => {
    preferences();
    const files: Data = {};
    if (assets && S.image && !S.fw.startsWith("example:"))
      files.firmware = S.fw;
    if (assets && S.file !== "demo") files.audioFile = S.file;
    await rpc("save", { project: S.p, path, assets: files });
    S.path = path;
    S.dirty = false;
    recent(path);
    S.recovery = null;
    clearTimeout(auto);
    localStorage.removeItem("recovery");
    say("Saved " + leaf(path));
    if (
      !assets &&
      [S.fw, S.file].some((x) => x.includes("/") || x.includes("\\"))
    )
      say(
        "Project saved · keep referenced assets beside it, or export with files",
      );
  });
}
export async function exportResult(events = false) {
  const ext = events ? "json" : "wav";
  const path = await save({
    defaultPath: events ? "controls.events.json" : "processed.wav",
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
  if (path)
    await job("Exporting " + ext, async () => {
      await rpc(events ? "events" : "export", { path });
      say("Saved " + leaf(path));
    });
}
export async function init() {
  try {
    pinMeta = await rpc("info");
    S.pins = boardPins(S.p.board);
    await openProject();
    if (S.recovery) {
      S.modal = "Project";
      emit();
    }
  } catch (e) {
    fault(e);
  }
}
