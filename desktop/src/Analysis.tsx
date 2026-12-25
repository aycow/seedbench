import React, { useEffect, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  ChartColumn,
  ChevronLeft,
  ChevronRight,
  FileSearch,
  Flame,
  Play,
  Search,
  TableProperties,
} from "lucide-react";
import { bytes, clamp, fmt, hex, palette, analog } from "./model";
import {
  capture,
  counters,
  emit,
  fault,
  firmwareArgs,
  rpc,
  S,
  switchTab,
  type Data,
} from "./store";
import "./analysis.css";

function Grid({
  rows,
  cols,
  initial = "",
  select,
  limit = 60,
}: {
  rows: Data[];
  cols: Record<string, string>;
  initial?: string;
  select?: (r: Data) => void;
  limit?: number;
}) {
  const [sort, set] = useState(initial),
    [asc, direction] = useState(false),
    [page, next] = useState(0);
  const keys = Object.keys(cols);
  const data = sort
    ? [...rows].sort(
        (a, b) =>
          (asc ? 1 : -1) *
          (typeof a[sort] === "string"
            ? a[sort].localeCompare(b[sort])
            : (a[sort] ?? -1) - (b[sort] ?? -1)),
      )
    : rows;
  const start = Math.min(
    page * limit,
    Math.floor(Math.max(0, data.length - 1) / limit) * limit,
  );
  return (
    <>
      <table>
        <thead>
          <tr>
            {keys.map((k) => (
              <th key={k}>
                <button
                  onClick={() => {
                    direction(k === sort ? !asc : false);
                    set(k);
                    next(0);
                  }}
                >
                  {cols[k]}
                  {sort === k && (asc ? <ArrowUp /> : <ArrowDown />)}
                </button>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {data.slice(start, start + limit).map((r, i) => (
            <tr
              key={i}
              className={select ? "clickRow" : ""}
              onClick={() => select?.(r)}
              tabIndex={select ? 0 : undefined}
              onKeyDown={(e) => {
                if (e.key === "Enter") select?.(r);
              }}
            >
              {keys.map((k) => (
                <td title={String(r[k] ?? "Unobserved")} key={k}>
                  {k === "percent" ? (
                    <div className="percentage">
                      <i style={{ width: clamp(r[k], 0, 100) + "%" }} />
                      {fmt(r[k])}%
                    </div>
                  ) : r[k] == null ? (
                    "—"
                  ) : k === "address" ? (
                    hex(r[k])
                  ) : typeof r[k] === "number" ? (
                    fmt(r[k])
                  ) : (
                    String(r[k])
                  )}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {!rows.length && <p className="pad">No matching observations</p>}
      {rows.length > limit && (
        <div className="pager row">
          <button disabled={!start} onClick={() => next(start / limit - 1)}>
            <ChevronLeft />
          </button>
          {start + 1}–{Math.min(start + limit, data.length)} of{" "}
          {fmt(data.length)}
          <button
            disabled={start + limit >= data.length}
            onClick={() => next(start / limit + 1)}
          >
            <ChevronRight />
          </button>
        </div>
      )}
    </>
  );
}
function Fields({
  obj,
  registers = false,
}: {
  obj: Data;
  registers?: boolean;
}) {
  return (
    <div className="fields">
      {Object.entries(obj).map(([k, v]) => (
        <div key={k} className="slot">
          <span>{k.replaceAll("_", " ")}</span>
          <code>
            {v == null
              ? "—"
              : typeof v === "number"
                ? registers &&
                  /(^.[0-9]_.*|cr\d?|sr|imr|frame|slot|gcr|pll3|selector|^pc|^c\d+cr)$/i.test(
                    k,
                  )
                  ? hex(v)
                  : fmt(v)
                : String(v)}
          </code>
        </div>
      ))}
    </div>
  );
}
function Stat({
  name,
  value,
  sub,
}: {
  name: string;
  value: string;
  sub?: string;
}) {
  return (
    <div className="stat">
      <small>{name}</small>
      <strong>{value}</strong>
      {sub && <small>{sub}</small>}
    </div>
  );
}
function ProfileButton() {
  return (
    <button
      className="primary"
      disabled={!!S.busy || S.online || !S.image}
      title="Separate 240 ms virtual boot with reset inputs"
      onClick={capture}
    >
      <Activity />
      {S.profile.cpu ? "Recapture" : "Capture profile"}
    </button>
  );
}
function Blank() {
  return (
    <div className="blank center stack">
      <Activity />
      <h2>Capture a firmware profile</h2>
      <p>
        {S.online
          ? "Stop the current session first."
          : "Run a separate 240 ms virtual boot with reset inputs. Inspect ARM instructions, callbacks, memory and peripheral activity."}
      </p>
      <ProfileButton />
    </div>
  );
}
function BarHistory({ rows }: { rows: Data[] }) {
  const max = Math.max(...rows.map((r) => r.instructions), 1);
  return (
    <div className="history">
      {rows.map((r, i) => (
        <div
          key={i}
          style={{ height: Math.max(1, (90 * r.instructions) / max) + "%" }}
          title={
            "Block " +
            (i + 1) +
            " · " +
            fmt(r.instructions) +
            " instructions at " +
            fmt(r.start_ns / 1e6) +
            " ms"
          }
        />
      ))}
    </div>
  );
}
type Tree = { name: string; count: number; kids: Map<string, Tree> };
function FlameGraph({ lines }: { lines: string[] }) {
  const [focus, set] = useState<string[]>([]);
  const root: Tree = { name: "Observed stacks", count: 0, kids: new Map() };
  for (const row of lines) {
    const n = Number(row.slice(row.lastIndexOf(" ") + 1));
    if (!n) continue;
    let node = root;
    node.count += n;
    for (const name of row
      .slice(0, row.lastIndexOf(" "))
      .replaceAll(" (entry)", "")
      .split(";")
      .slice(0, 48)) {
      if (!node.kids.has(name))
        node.kids.set(name, { name, kids: new Map(), count: 0 });
      node = node.kids.get(name)!;
      node.count += n;
    }
  }
  let at = root;
  for (const s of focus) at = at.kids.get(s) ?? root;
  function draw(t: Tree, path: string[], depth: number): React.ReactNode {
    return (
      <div key={t.name} className="flame" style={{ flex: t.count }}>
        <button
          title={t.name + " · " + fmt(t.count) + " stack units"}
          style={{
            background: ["#3f6d71", "#517f94", "#676399", "#956380", "#a8654b"][
              depth % 5
            ],
          }}
          onClick={() => set(path)}
        >
          <span className="cut">{t.name}</span>
        </button>
        <div>
          {Array.from(t.kids.values()).map((c) =>
            draw(c, [...path, c.name], depth + 1),
          )}
          <div
            style={{
              flex:
                t.count -
                Array.from(t.kids.values()).reduce(
                  (sum, c) => sum + c.count,
                  0,
                ),
            }}
          />
        </div>
      </div>
    );
  }
  return (
    <div className="pad stack">
      <div className="between">
        <p>
          Renode folded stacks · approximate weights from 180–240 ms. Click a
          frame to zoom.
        </p>
        <button onClick={() => set([])}>Reset</button>
      </div>
      {lines.length ? draw(at, focus, 0) : <p>No named stack samples</p>}
    </div>
  );
}
function Performance() {
  const {
    cpu,
    audio: a,
    activity,
    host_wall_seconds: wall,
    plain_wall_seconds: ref,
    folded,
  } = S.profile;
  const [view, set] = useState("Hotspots"),
    [query, filter] = useState(""),
    [cpi, setCpi] = useState("");
  if (!cpu) return <Blank />;
  const stat = a.callback_instructions ?? {},
    functions = cpu.functions.filter((r: Data) =>
      r.name.toLowerCase().includes(query.toLowerCase()),
    );
  const calls = cpu.callbacks.filter((r: Data) => r.instructions != null);
  return (
    <div className="scroll grow study">
      <div className="stats">
        <Stat
          name="Executed instructions"
          value={fmt(cpu.executed_instructions)}
          sub={"Counter delta  " + fmt(cpu.counter_delta)}
        />
        <Stat
          name="Virtual time"
          value={fmt(cpu.virtual_ns / 1e6) + " ms"}
          sub={fmt(wall) + " s host · including startup"}
        />
        <Stat
          name="Audio callbacks"
          value={fmt(a.completed)}
          sub={
            fmt(a.frames_per_block) +
            " frames · " +
            fmt(a.nominal_hz / 1000) +
            " kHz"
          }
        />
        <Stat
          name="Theoretical cycles / block"
          value={fmt(a.theoretical_cycles_per_block)}
          sub="Configured clock · not measured"
        />
        <Stat
          name="Profile overhead"
          value={ref ? fmt((wall / ref - 1) * 100) + "%" : "—"}
          sub={ref ? "Paired cold run · host time" : "Enable paired baseline"}
        />
      </div>
      <div className="studyCols">
        <div className="grow">
          <div className="section stack">
            <div className="between">
              <h3>Callback instructions</h3>
              <code className="purple">
                {fmt(stat.min)} min / {fmt(stat.mean)} avg / {fmt(stat.max)} max
              </code>
            </div>
            <BarHistory rows={calls} />
            <div className="between">
              <small>First complete callback</small>
              <small>Block {calls.length}</small>
            </div>
          </div>
          <div className="between pad">
            <div className="group">
              {["Hotspots", "Call edges", "Flame graph", "Blocks"].map((t) => (
                <button
                  key={t}
                  onClick={() => set(t)}
                  className={view === t ? "active" : ""}
                >
                  {t}
                </button>
              ))}
            </div>
            {view === "Hotspots" && (
              <input
                placeholder="Find function"
                value={query}
                onChange={(e) => filter(e.target.value)}
              />
            )}
          </div>
          {view === "Hotspots" ? (
            <Grid
              key="hot"
              initial="instructions"
              rows={functions}
              cols={{
                name: "Function",
                instructions: "Instructions",
                calls: "Calls",
                percent: "Share",
              }}
            />
          ) : view === "Call edges" ? (
            <Grid
              key="calls"
              rows={cpu.calls}
              initial="calls"
              cols={{ caller: "Caller", callee: "Callee", calls: "Calls" }}
            />
          ) : view === "Blocks" ? (
            <Grid
              key="blocks"
              rows={cpu.callbacks}
              cols={{
                start_ns: "Start · ns",
                frames: "Frames",
                instructions: "Instructions",
                end_ns: "End · ns",
              }}
            />
          ) : (
            <FlameGraph lines={folded} />
          )}
        </div>
        <aside className="reportSide">
          <div className="section stack">
            <h3>Interrupt activity</h3>
            {activity.interrupts.map((r: Data) => (
              <div key={r.vector}>
                <div className="between">
                  <code>{r.name}</code>
                  <span>{fmt(r.entries)}</span>
                </div>
                <div className="thin">
                  <i
                    style={{
                      width:
                        (r.entries /
                          Math.max(
                            ...activity.interrupts.map((x: Data) => x.entries),
                          )) *
                          100 +
                        "%",
                    }}
                  />
                </div>
                <small>{fmt(r.active_hz)} Hz active</small>
              </div>
            ))}
          </div>
          <div className="section stack">
            <h3>Clock model</h3>
            <Fields
              obj={{
                "Core MHz": S.profile.devices.clock.core_hz / 1e6,
                "Configured Hz": a.configured_hz,
                "Scheduled Hz": a.scheduled_hz,
                "Block period µs": a.block_period_ns / 1000,
                "Missed starts ≥": a.missed_starts_lower_bound,
                "Cold throughput": fmt(cpu.virtual_ns / 1e9 / wall) + "×",
              }}
            />
            <label className="slot">
              Assumed CPI
              <input
                placeholder="Optional"
                value={cpi}
                type="number"
                min="0"
                onChange={(e) => setCpi(e.target.value)}
              />
            </label>
            {+cpi > 0 && stat.mean != null && (
              <p>
                Estimated {fmt(+cpi * stat.mean)} cycles per callback at
                constant CPI.
              </p>
            )}
            <small>
              Instruction counts include boot. Renode timing is not
              cycle-accurate. Host throughput includes setup and export.
            </small>
          </div>
        </aside>
      </div>
    </div>
  );
}
function Treemap({
  rows,
  onSelect,
}: {
  rows: Data[];
  onSelect: (s: Data) => void;
}) {
  function split(list: Data[], w: number, h: number): React.ReactNode {
    if (!list.length) return null;
    if (list.length === 1) {
      const r = list[0];
      return (
        <button
          title={r.name + " · " + bytes(r.size)}
          style={{
            background: palette[(r.address >>> 2) % palette.length] + "37",
          }}
          onClick={() => onSelect(r)}
        >
          {w > 62 && h > 19 && <span className="cut">{r.name}</span>}
        </button>
      );
    }
    const total = list.reduce((n, r) => n + r.size, 0);
    let count = 0,
      i = 0;
    while (count < total / 2 && i < list.length - 1) count += list[i++].size;
    return (
      <div style={{ flex: 1, flexDirection: w > h ? "row" : "column" }}>
        {[list.slice(0, i), list.slice(i)].map((a, j) => {
          const f = (j ? total - count : count) / total;
          return (
            <div key={j} style={{ flex: f }}>
              {split(a, w > h ? w * f : w, w > h ? h : h * f)}
            </div>
          );
        })}
      </div>
    );
  }
  return (
    <div className="treemap">
      {split(
        rows
          .filter((r) => r.size > 0)
          .sort((a, b) => b.size - a.size)
          .slice(0, 50),
        720,
        155,
      )}
    </div>
  );
}
function HexPane() {
  const [pos, set] = useState(0),
    [data, load] = useState<Data>({});
  useEffect(() => {
    let valid = true;
    rpc("hex", { ...firmwareArgs(), offset: pos })
      .then((t) => {
        if (valid) load(t);
      })
      .catch(fault);
    return () => {
      valid = false;
    };
  }, [pos, S.p.hash]);
  return (
    <div className="stack pad">
      <div className="between">
        <small>ELF file offsets · read-only · {bytes(data.size)}</small>
        <div className="row">
          <button disabled={!pos} onClick={() => set(pos - 256)}>
            <ChevronLeft />
          </button>
          <input
            type="number"
            min={0}
            max={data.size - 1}
            value={pos}
            onChange={(e) =>
              set(
                clamp(
                  Math.floor(+e.target.value / 256),
                  0,
                  Math.floor((data.size - 1) / 256),
                ) * 256,
              )
            }
          />
          <button
            disabled={pos + 256 >= data.size}
            onClick={() => set(pos + 256)}
          >
            <ChevronRight />
          </button>
        </div>
      </div>
      <pre>
        {data.hex
          ?.match(/.{1,32}/g)
          ?.map(
            (s: string, i: number) =>
              hex(pos + i * 16) + "   " + s.match(/../g)?.join(" "),
          )
          .join("\n")}
      </pre>
    </div>
  );
}
function Memory() {
  const mem = S.memory,
    region = S.viewRegion,
    bank = mem.banks?.[region];
  const [view, set] = useState("Symbols"),
    [q, search] = useState(""),
    [symbol, pick] = useState<Data>();
  if (!bank)
    return <div className="pad">Open a firmware ELF for static analysis.</div>;
  const rows = mem.symbols.filter(
    (r: Data) =>
      r.bank === region &&
      (r.display || r.name).toLowerCase().includes(q.toLowerCase()),
  );
  const allocations = mem.sections.filter((s: Data) => s.bank === region);
  return (
    <div className="memLayout grow">
      <aside className="banks scroll">
        <h4>Memory regions</h4>
        {Object.entries(mem.banks as Record<string, Data>).map(([name, b]) => (
          <button
            key={name}
            className={name === region ? "active" : ""}
            onClick={() => {
              S.viewRegion = name;
              pick(undefined);
              search("");
              emit();
            }}
          >
            <span className="between">
              <b>{name}</b>
              <code>{fmt(b.utilization_pct)}%</code>
            </span>
            <span className="thin">
              <i style={{ width: clamp(b.utilization_pct, 0, 100) + "%" }} />
            </span>
            <small>
              {bytes(b.footprint)} / {bytes(b.capacity)}
            </small>
          </button>
        ))}
      </aside>
      <div className="scroll grow">
        <div className="section stack">
          <div className="between">
            <h2>{region}</h2>
            <code className="soft">
              {hex(bank.origin)} – {hex(bank.origin + bank.capacity - 1)}
            </code>
          </div>
          <div className="mapBar">
            {allocations.map((r: Data, i: number) => (
              <div
                title={r.name + " · " + bytes(r.size)}
                key={i}
                style={{
                  background: palette[i % palette.length],
                  left: ((r.address - bank.origin) / bank.capacity) * 100 + "%",
                  width: (r.size / bank.capacity) * 100 + "%",
                }}
              />
            ))}
          </div>
          <div className="between small">
            <span>
              Allocated <code>{bytes(bank.allocated)}</code>
            </span>
            <span>
              Reserved <code>{bytes(bank.reserved)}</code>
            </span>
            <span>
              Observed <code>{bytes(bank.cpu_data_bytes)}</code>
            </span>
          </div>
        </div>
        <div className="between pad">
          <div className="group">
            {["Symbols", "Sections", "ELF hex"].map((k) => (
              <button
                key={k}
                className={view === k ? "active" : ""}
                onClick={() => set(k)}
              >
                {k}
              </button>
            ))}
          </div>
          {view === "Symbols" && (
            <input
              placeholder="Search symbols"
              value={q}
              onChange={(e) => search(e.target.value)}
            />
          )}
        </div>
        {view === "Symbols" ? (
          <>
            <div className="stack section">
              <small>
                Largest symbols · relative size · aliases can overlap
              </small>
              <Treemap rows={rows} onSelect={pick} />
            </div>
            <Grid
              select={pick}
              initial="size"
              rows={rows}
              cols={{
                name: "Symbol",
                address: "Address",
                size: "Bytes",
                cpu_data_bytes: "Observed",
              }}
            />
          </>
        ) : view === "Sections" ? (
          <Grid
            rows={allocations}
            cols={{
              name: "Section",
              address: "Address",
              size: "Bytes",
              reservation: "Reserved",
            }}
          />
        ) : (
          <HexPane />
        )}
      </div>
      <aside className="reportSide scroll">
        <div className="section stack">
          <h3>Stack monitoring</h3>
          <h2 className="purple">
            {mem.stack ? "≥ " + bytes(mem.stack.observed_depth) : "Unsampled"}
          </h2>
          {mem.stack && (
            <Fields
              obj={{
                "Initial SP": hex(mem.stack.initial_sp),
                "Lowest SP": hex(mem.stack.minimum_sp),
                Samples: mem.stack.samples,
              }}
            />
          )}
          <small>
            Sampled active stack depth is a lower bound. Capture a profile for
            runtime observations.
          </small>
        </div>
        <div className="section stack">
          <h3>Heap</h3>
          <p>Live heap tracking is unsupported.</p>
        </div>
        {symbol && (
          <div className="section stack">
            <h3>Selected symbol</h3>
            <code style={{ overflowWrap: "anywhere" }}>
              {symbol.display || symbol.name}
            </code>
            <Fields
              obj={{
                Section: symbol.section,
                Address: hex(symbol.address),
                Size: bytes(symbol.size),
                "CPU data": bytes(symbol.cpu_data_bytes),
              }}
            />
          </div>
        )}
        <div className="section stack">
          <h3>Image</h3>
          <Fields
            obj={{
              Initializers: bytes(bank.initializers),
              Footprint: bytes(bank.footprint),
              Gaps: bytes(bank.layout_gaps),
            }}
          />
          <small>
            Observed bytes count CPU data accesses. They may overlap allocations
            and exclude DMA.
          </small>
        </div>
      </aside>
    </div>
  );
}
export function Timeline() {
  const rows = S.profile.activity?.timeline || S.lastEvents;
  if (!rows.length)
    return (
      <p className="pad">
        Run the machine for sampled counters or capture a profile for ordered
        IRQ events.
      </p>
    );
  return (
    <Grid
      rows={rows}
      cols={
        S.profile.activity
          ? {
              virtual_ns: "Virtual ns",
              event: "Event",
              name: "Signal",
              vector: "Vector",
              instruction: "Instruction",
            }
          : {
              virtual_ns: "Virtual ns",
              instructions: "Instructions",
              slots: "Slots",
              adc_words: "ADC words",
            }
      }
      limit={80}
    />
  );
}
function Debug() {
  counters.use();
  const [view, set] = useState("sai");
  const { devices, activity } = S.profile,
    t = S.status,
    h = t.health;
  return (
    <div className="studyCols scroll grow">
      <div className="grow">
        <div className="section stack">
          <div className="between">
            <h3>Peripheral snapshot</h3>
            <small>
              {devices ? "Read-only" : "Capture a profile for register data"}
            </small>
          </div>
          {devices ? (
            <>
              <div className="row group" style={{ alignSelf: "flex-start" }}>
                {Object.keys(devices).map((k) => (
                  <button
                    key={k}
                    onClick={() => set(k)}
                    className={k === view ? "active" : ""}
                  >
                    {k.toUpperCase()}
                  </button>
                ))}
              </div>
              <div className="regs">
                <Fields obj={devices[view]} registers />
              </div>
            </>
          ) : (
            <p>
              Read-only SAI, clock, DMA and DMAMUX registers are available after
              profiling.
            </p>
          )}
        </div>
        <div className="section between">
          <h3>{activity ? "Interrupt timeline" : "Session history"}</h3>
          <code>
            {fmt(activity?.timeline.length ?? S.lastEvents.length)} events
          </code>
        </div>
        <Timeline />
      </div>
      <aside className="reportSide">
        <div className="section stack">
          <h3>
            {S.online
              ? "Session health"
              : S.state === "Rendered"
                ? "Last render"
                : "Last session"}
          </h3>
          {h ? (
            <Fields
              registers
              obj={{
                PC: h.pc,
                Exception: h.exception,
                Halted: h.halted,
                Instructions: h.instructions,
                Slots: h.slots,
                "DMA RX": h.rx_words,
                "DMA TX": h.tx_words,
                "ADC words": h.adc_words,
                "ADC errors": h.adc_errors,
              }}
            />
          ) : (
            <p>Run firmware or render a clip for a session snapshot.</p>
          )}
          {S.error && <p className="error">{S.error}</p>}
        </div>
        <div className="section stack">
          <h3>GPIO & ADC</h3>
          {S.p.parts.map((c) => (
            <div key={c.id} className="slot">
              {c.label} · {c.wires.map((w) => w.pin || "–").join(" / ")}
              <code>
                {outputKind(c.type)
                  ? t.controls?.[c.id]?.value == null
                    ? "—"
                    : t.controls[c.id].value
                      ? "HIGH"
                      : "LOW"
                  : analog(c.type)
                    ? fmt(+c.value * 3.3) + " V"
                    : String(c.value)}
              </code>
            </div>
          ))}
          <small>
            Inputs show requested levels. Outputs reflect the last sampled GPIO
            state. No direct ADC data register reads.
          </small>
        </div>
        {activity && (
          <div className="section stack">
            <h3>Signal assertions</h3>
            <Fields
              obj={Object.fromEntries(
                Object.entries(activity.signals as Record<string, Data>).map(
                  ([k, r]) => [k, r.assertions],
                ),
              )}
            />
          </div>
        )}
      </aside>
    </div>
  );
}
const outputKind = (t: string) => ["led", "pwm", "output"].includes(t);
export function Analysis() {
  return (
    <div className="analysis grow">
      <div className="analysisBar between">
        <div className="row">
          <h2>{S.tab}</h2>
          <span className="sep" />
          <small>
            {S.profile.cpu
              ? "Cold boot · reset inputs · 240 ms virtual"
              : S.tab === "Memory"
                ? "Static ELF layout"
                : "Optional cold-boot profile"}
          </small>
        </div>
        <div className="row">
          {S.tab === "Performance" && (
            <label className="row small">
              <input
                type="checkbox"
                checked={S.overhead}
                onChange={() => {
                  S.overhead = !S.overhead;
                  emit();
                }}
              />
              Paired baseline
            </label>
          )}
          <ProfileButton />
        </div>
      </div>
      {S.tab === "Performance" ? (
        <Performance />
      ) : S.tab === "Memory" ? (
        <Memory />
      ) : (
        <Debug />
      )}
    </div>
  );
}
