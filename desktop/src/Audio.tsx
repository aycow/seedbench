import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  AudioLines,
  ChevronRight,
  Download,
  FileAudio,
  FolderOpen,
  Minus,
  PanelRight,
  Pause,
  Play,
  Plus,
  Repeat,
  Settings2,
  SlidersHorizontal,
  Square,
  Volume2,
  VolumeX,
} from "lucide-react";
import {
  S,
  audioSamples,
  scope,
  counters,
  cursorTick,
  emit,
  exportResult,
  fault,
  openFile,
  render,
  changed,
  say,
} from "./store";
import { Control, valueText } from "./hardware";
import { clamp, fmt, leaf, output } from "./model";
import { spectrum, peak } from "./spectrum";
import "./audio.css";

type Ctx = CanvasRenderingContext2D;
const rate = 48000;
const ui = S.audioUI;
const colors = ["#48d5cb", "#b69aff"];
let context: AudioContext | undefined,
  source: AudioBufferSourceNode | undefined,
  gain: GainNode | undefined;
let started = 0,
  offset = 0,
  frame = 0;
let playing = false;
let playbackGeneration = 0;
const track = () => (ui.track && S.processed.length ? S.processed : S.audio);
const duration = () => Math.max(S.audio.length, S.processed.length) / 2 / rate;
const pad = (n: number) => String(n).padStart(2, "0");
const stamp = (v: number) =>
  pad(Math.floor(v / 60)) +
  ":" +
  pad(Math.floor(v % 60)) +
  "." +
  String(Math.floor(v * 1000) % 1000).padStart(3, "0");
export function stopPlayback(reset = true) {
  playbackGeneration++;
  playing = false;
  cancelAnimationFrame(frame);
  if (source) {
    source.onended = null;
    source.stop();
    source.disconnect();
    source = undefined;
    gain?.disconnect();
    gain = undefined;
  }
  if (reset) ui.cursor = ui.start;
  emit();
}
window.addEventListener("stop-playback", () => stopPlayback());
async function play() {
  if (playing) {
    stopPlayback(false);
    return;
  }
  if (!track().length || S.busy) return;
  try {
    const generation = ++playbackGeneration;
    const data = track(),
      d = data.length / 2 / rate,
      total = duration();
    if (ui.cursor < ui.start || ui.cursor >= ui.end || ui.cursor * total >= d)
      ui.cursor = ui.start;
    const end = Math.min(d, ui.end * total);
    if (end <= ui.start * total) {
      say("Selection is outside this track");
      return;
    }
    offset = ui.cursor * total;
    started = performance.now() / 1000;
    if (!ui.muted) {
      context ??= new AudioContext();
      await context.resume();
      if (generation !== playbackGeneration || ui.muted || S.online) return;
      const buffer = context.createBuffer(2, data.length / 2, rate);
      for (let c = 0; c < 2; c++) {
        const channel = buffer.getChannelData(c);
        for (let i = 0; i < channel.length; i++)
          channel[i] = data[i * 2 + c] / 32768;
      }
      source = context.createBufferSource();
      source.buffer = buffer;
      gain = context.createGain();
      gain.gain.value = 0.099;
      source.connect(gain);
      gain.connect(context.destination);
      source.loop = ui.loop;
      source.loopStart = ui.start * total;
      source.loopEnd = end;
      source.start(0, offset, ui.loop ? undefined : end - offset);
      started = context.currentTime;
    }
    playing = true;
    function tick() {
      if (!playing) return;
      const t =
        (source && context ? context.currentTime : performance.now() / 1000) -
        started +
        offset;
      if (t >= end && !ui.loop) {
        stopPlayback();
        return;
      }
      ui.cursor =
        (ui.loop
          ? ui.start * total +
            ((t - ui.start * total) % (end - ui.start * total))
          : t) / total;
      if (!S.suspended) cursorTick.send();
      frame = requestAnimationFrame(tick);
    }
    tick();
  } catch (e) {
    stopPlayback();
    fault(e);
  }
}
function paint(
  node: HTMLCanvasElement,
  draw: (ctx: Ctx, w: number, h: number) => void,
) {
  const w = node.clientWidth,
    h = node.clientHeight,
    d = Math.min(devicePixelRatio, Math.sqrt(1600000 / (w * h)));
  if (!w || !h) return;
  if (node.width !== Math.round(w * d) || node.height !== Math.round(h * d)) {
    node.width = Math.round(w * d);
    node.height = Math.round(h * d);
  }
  const ctx = node.getContext("2d")!;
  ctx.setTransform(d, 0, 0, d, 0, 0);
  ctx.clearRect(0, 0, w, h);
  draw(ctx, w, h);
}
function Plot({
  draw,
  deps,
}: {
  draw: (ctx: Ctx, w: number, h: number) => void;
  deps: any[];
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  const current = useRef(draw);
  useLayoutEffect(() => {
    current.current = draw;
    paint(ref.current!, draw);
  }, deps);
  useLayoutEffect(() => {
    const node = ref.current!;
    let w = node.clientWidth,
      h = node.clientHeight;
    const resize = new ResizeObserver(() => {
      if (w === node.clientWidth && h === node.clientHeight) return;
      w = node.clientWidth;
      h = node.clientHeight;
      paint(node, current.current);
    });
    resize.observe(node);
    return () => {
      resize.disconnect();
      node.width = node.height = 0;
    };
  }, []);
  return <canvas ref={ref} />;
}
function line(
  g: Ctx,
  x: number,
  y: number,
  x1: number,
  y1: number,
  color = "#30373d",
) {
  g.strokeStyle = color;
  g.beginPath();
  g.moveTo(x, y);
  g.lineTo(x1, y1);
  g.stroke();
}
function grid(g: Ctx, w: number, h: number, n: number) {
  for (let i = 1; i < n; i++)
    line(g, (w * i) / n, 0, (w * i) / n, h, "#282f35");
  for (let i = 1; i < 4; i++)
    line(g, 0, (h * i) / 4, w, (h * i) / 4, "#293037");
}
const empty = new Int16Array();
function windowData(k: number) {
  const data = k ? S.processed : S.audio;
  if (S.online) return audioSamples.inputs[k] ?? empty;
  const i = Math.min(
    Math.max(0, data.length - 4096),
    Math.floor(ui.cursor * duration() * rate) * 2,
  );
  return data.subarray(i, i + 4096);
}
export function Scope() {
  scope.use();
  cursorTick.use();
  const k = S.online ? 1 : ui.track,
    data = windowData(k);
  return (
    <div className="scope">
      <Plot
        deps={[
          audioSamples.inputs,
          S.online,
          ui.cursor,
          k,
          S.audio,
          S.processed,
        ]}
        draw={(g, w, h) => {
          grid(g, w, h, 12);
          if (!data.length) return;
          for (let c = 0; c < 2; c++) {
            g.strokeStyle = colors[c];
            g.lineWidth = 1.5;
            g.beginPath();
            const n = Math.min(data.length / 2, 720);
            for (let i = 0; i < n; i++)
              g.lineTo(
                (i * w) / n,
                h * (0.5 - (0.46 * data[2 * i + c]) / 32768),
              );
            g.stroke();
          }
        }}
      />
      <span className="legend">
        <span className="teal">L</span> <span className="purple">R</span> ·{" "}
        {fmt(Math.min(data.length / 2, 720) / 48)} ms
      </span>
    </div>
  );
}
function Spectrum() {
  scope.use();
  const k = S.online ? 1 : ui.track,
    data = windowData(k);
  return (
    <div className="scope">
      <Plot
        deps={[
          audioSamples.inputs,
          S.online,
          ui.cursor,
          k,
          S.audio,
          S.processed,
        ]}
        draw={(g, w, h) => {
          const bins = spectrum(data, 0),
            pos = (f: number) => (Math.log(f / 20) / Math.log(1200)) * (w - 12);
          g.font = '10px "JetBrains Mono"';
          g.fillStyle = "#98a2ad";
          for (let i = 1; i < 5; i++) {
            line(g, 0, ((h - 20) * i) / 5, w, ((h - 20) * i) / 5);
            g.fillText("-" + i * 20, 2, ((h - 20) * i) / 5 - 3);
          }
          for (const f of [50, 100, 250, 500, 1000, 2000, 5000, 10000, 20000]) {
            const x = pos(f);
            line(g, x, 0, x, h - 19, "#292f36");
            if (w >= 410 || ![100, 500, 2000, 10000].includes(f))
              g.fillText(f < 1000 ? String(f) : f / 1000 + "k", x - 10, h - 4);
          }
          g.beginPath();
          g.moveTo(0, h - 20);
          for (let i = 1; i < bins.length; i++)
            g.lineTo(
              pos((i * rate) / 2048),
              (h - 20) * clamp(-bins[i] / 100, 0, 1),
            );
          g.lineWidth = 1.4;
          g.strokeStyle = colors[k];
          g.stroke();
          g.lineTo(w, h - 20);
          g.closePath();
          g.fillStyle = colors[k] + "26";
          g.fill();
        }}
      />
    </div>
  );
}
function Lane({ i }: { i: number }) {
  scope.use();
  const data = i ? S.processed : S.audio;
  const hold = useRef([0, 0]),
    previous = useRef(data);
  if (previous.current !== data) {
    previous.current = data;
    hold.current = [0, 0];
  }
  const meters = peak(windowData(i), 0, 2048);
  hold.current = hold.current.map((n, j) => Math.max(n, meters[j]));
  return (
    <div className="lane">
      <button
        className={"track " + (ui.track === i ? "chosen" : "")}
        disabled={!data.length}
        onClick={() => {
          stopPlayback(false);
          ui.track = i;
          emit();
        }}
        title="Select preview track"
      >
        <span className="row" style={{ color: colors[i] }}>
          <AudioLines />
          {i ? "Processed" : "Input"}
        </span>
        <span className="small cut">
          {i ? S.image : S.file === "demo" ? "Stereo plucks" : leaf(S.file)}
        </span>
        {meters.map((v, j) => (
          <div className="meter" key={j}>
            {"LR"[j]}
            <div>
              <i
                style={{
                  width:
                    clamp(
                      100 + (20 * Math.log10(v || 1e-6) * 100) / 54,
                      0,
                      100,
                    ) + "%",
                  background: colors[i],
                }}
              />
              <b
                style={{
                  left:
                    clamp(
                      100 +
                        (20 * Math.log10(hold.current[j] || 1e-6) * 100) / 54,
                      0,
                      99,
                    ) + "%",
                }}
              />
            </div>
          </div>
        ))}
        <span className="dim mono">
          {Math.max(...hold.current) > 0
            ? (20 * Math.log10(Math.max(...hold.current))).toFixed(1)
            : "−∞"}{" "}
          dBFS
        </span>
      </button>
      <div className="wave">
        <Plot
          deps={[data, ui.pan, ui.zoom, duration()]}
          draw={(g, w, h) => {
            grid(g, w, h, 10);
            const frames = duration() * rate;
            for (const c of [0, 1]) {
              const center = h * (c ? 0.75 : 0.25);
              line(g, 0, center, w, center, "#394148");
              if (!data.length) continue;
              g.fillStyle = colors[i];
              const step = frames / (w * ui.zoom);
              for (let x = 0; x < w; x++) {
                const j = Math.floor(ui.pan * frames + x * step);
                let lo = 0,
                  hi = 0;
                for (
                  let f = j;
                  f < Math.min(data.length / 2, j + Math.ceil(step));
                  f++
                ) {
                  const v = data[f * 2 + c];
                  lo = Math.min(lo, v);
                  hi = Math.max(hi, v);
                }
                g.fillRect(
                  x,
                  center - (hi * h) / 137000,
                  1.02,
                  Math.max(0.7, ((hi - lo) * h) / 137000),
                );
              }
            }
          }}
        />
        {!data.length && (
          <span className="emptyWave">
            {S.online
              ? "Stop and render to compare tracks"
              : "Render to compare the firmware output"}
          </span>
        )}
      </div>
    </div>
  );
}
function scale(factor: number, anchor = 0.5) {
  const pos = ui.pan + anchor / ui.zoom;
  ui.zoom = clamp(ui.zoom * factor, 1, 128);
  ui.pan = clamp(pos - anchor / ui.zoom, 0, 1 - 1 / ui.zoom);
  emit();
}
function Timeline() {
  const d = duration(),
    pos = (n: number) => (n - ui.pan) * ui.zoom * 100 + "%";
  return (
    <div className="audioTimeline">
      <div className="ruler">
        {Array.from({ length: 10 }, (_, i) => (
          <span key={i}>
            {((ui.pan + i / (10 * ui.zoom)) * d).toFixed(ui.zoom > 8 ? 3 : 2)}s
          </span>
        ))}
      </div>
      <Lane i={0} />
      <Lane i={1} />
      <div
        className="seek"
        onWheel={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          if (e.shiftKey) {
            ui.pan = clamp(
              ui.pan + e.deltaY / 800 / ui.zoom,
              0,
              1 - 1 / ui.zoom,
            );
            emit();
          } else
            scale(e.deltaY > 0 ? 0.8 : 1.25, (e.clientX - r.left) / r.width);
        }}
        onDoubleClick={() => {
          ui.start = 0;
          ui.end = 1;
          ui.cursor = 0;
          emit();
        }}
        onPointerDown={(e) => {
          stopPlayback(false);
          const node = e.currentTarget,
            box = node.getBoundingClientRect(),
            left = ui.pan;
          const norm = (x: number) =>
            clamp(left + (x - box.left) / box.width / ui.zoom, 0, 1);
          const a = norm(e.clientX),
            pan = e.button === 1 || e.shiftKey;
          if (!pan) {
            ui.cursor = a;
            ui.start = 0;
            ui.end = 1;
            emit();
          }
          node.setPointerCapture(e.pointerId);
          node.onpointermove = (ev) => {
            if (pan)
              ui.pan = clamp(
                left - (ev.clientX - e.clientX) / box.width / ui.zoom,
                0,
                1 - 1 / ui.zoom,
              );
            else if (Math.abs(ev.clientX - e.clientX) > 4) {
              const b = norm(ev.clientX);
              ui.start = ui.cursor = Math.min(a, b);
              ui.end = Math.max(a, b);
            }
            emit();
          };
          node.onlostpointercapture = () => (node.onpointermove = null);
        }}
      >
        {(ui.start > 0 || ui.end < 1) && (
          <div
            className="range"
            style={{
              left: pos(ui.start),
              width: (ui.end - ui.start) * ui.zoom * 100 + "%",
            }}
          />
        )}
        <div className="playhead" style={{ left: pos(ui.cursor) }} />
      </div>
    </div>
  );
}
export function Audio() {
  counters.use();
  cursorTick.use();
  const t = S.status;
  useEffect(
    () => () => {
      stopPlayback(false);
      ui.muted = true;
    },
    [],
  );
  return (
    <div className="audio grow">
      <div className="audioBar between">
        <div className="row">
          <button
            className="outline"
            disabled={S.online}
            onClick={() => openFile("wav")}
          >
            <FolderOpen />
            Import WAV
          </button>
          <button
            className="primary"
            disabled={S.online || !!S.busy || !S.audio.length || !S.image}
            onClick={() => {
              stopPlayback();
              render();
            }}
          >
            Render
          </button>
          <button
            title="Export processed WAV"
            disabled={!S.processed.length}
            onClick={() => exportResult()}
          >
            <Download />
            Export
          </button>
        </div>
        <div className="row">
          <button
            disabled={S.online || !!S.busy || !track().length}
            className="icon"
            title="Play or pause selected track"
            onClick={play}
          >
            {playing ? <Pause /> : <Play fill="currentColor" />}
          </button>
          <button
            className="icon"
            title="Stop preview"
            onClick={() => stopPlayback()}
          >
            <Square />
          </button>
          <button
            className={"icon " + (ui.loop ? "active" : "")}
            title="Loop selection"
            onClick={() => {
              stopPlayback(false);
              ui.loop = !ui.loop;
              emit();
            }}
          >
            <Repeat />
          </button>
          <code>{stamp(ui.cursor * duration())}</code>
          <button
            title="Allow protected WAV preview on default output when Play is pressed"
            disabled={S.online}
            onClick={() => {
              stopPlayback(false);
              ui.muted = !ui.muted;
              emit();
            }}
          >
            {ui.muted ? <VolumeX /> : <Volume2 />}
            {ui.muted ? "Muted" : "Preview"}
          </button>
        </div>
        <div className="row">
          <button title="Zoom out" className="icon" onClick={() => scale(0.8)}>
            <Minus />
          </button>
          <button className="icon" title="Zoom in" onClick={() => scale(1.25)}>
            <Plus />
          </button>
          <button
            title="Audio devices"
            onClick={() => {
              S.modal = "Devices";
              emit();
            }}
          >
            <Settings2 />
          </button>
          <button
            title="Parameter rack"
            className={ui.rack ? "active" : ""}
            onClick={() => {
              ui.rack = !ui.rack;
              emit();
            }}
          >
            <SlidersHorizontal />
          </button>
        </div>
      </div>
      <div className="audioBody grow">
        <div className="grow stack scroll">
          <Timeline />
          <div className="metrics row">
            <span>48 kHz · PCM16</span>
            <span>
              Selection {fmt((ui.end - ui.start) * duration() * 1000)} ms
            </span>
            <label>
              Tail{" "}
              <input
                type="number"
                min="0"
                max="48000"
                value={S.p.tail}
                onChange={(e) => {
                  S.p.tail = clamp(Math.round(+e.target.value), 0, 48000);
                  changed();
                }}
              />{" "}
              fr
            </label>
            <div className="grow" />
            {S.online ? (
              <span>
                In {t.input_frames} · Out {t.output_frames} / {S.p.frames * 16}{" "}
                fr{" "}
                {t.latency &&
                  " · Driver " +
                    t.latency.map((x: number) => fmt(x * 1000)).join(" / ") +
                    " ms"}
              </span>
            ) : S.render.speed ? (
              <span>
                {fmt(S.render.speed)}× render · {fmt(S.render.elapsed)} s host
              </span>
            ) : (
              <span>Drop a stereo WAV · ≤10 s</span>
            )}
          </div>
          <div className="plots">
            <section>
              <div className="between">
                <h3>Spectrum</h3>
                <small>
                  {S.online ? "Stream" : ui.track ? "Processed" : "Input"} · L ·
                  dBFS
                </small>
              </div>
              <Spectrum />
            </section>
            <section>
              <div className="between">
                <h3>Oscilloscope</h3>
                <small>
                  {S.online ? "Stream" : ui.track ? "Processed" : "Input"} ·
                  stereo
                </small>
              </div>
              <Scope />
            </section>
          </div>
        </div>
        {ui.rack && (
          <aside className="rack scroll">
            <div className="between">
              <h3>Parameters</h3>
              <button
                title="Hide rack"
                onClick={() => {
                  ui.rack = false;
                  emit();
                }}
              >
                <ChevronRight />
              </button>
            </div>
            {S.p.parts
              .filter((c) => !output(c.type) && c.wires.every((w) => w.pin))
              .map((c) => (
                <div className="param" key={c.id}>
                  <svg viewBox="-60 -60 120 120">
                    <Control c={c} rack />
                  </svg>
                  <div className="stack">
                    <h3 className="cut">{c.label}</h3>
                    <code className="teal">{valueText(c)}</code>
                    <small>{c.wires.map((w) => w.pin).join(" / ")}</small>
                  </div>
                </div>
              ))}
            <p>
              {S.p.parts.length
                ? S.online
                  ? "Controls apply to the running machine."
                  : "Render again after changing controls. Preview plays the last capture."
                : "No wired controls. Add inputs on the Workbench to populate this rack."}
            </p>
          </aside>
        )}
      </div>
    </div>
  );
}
