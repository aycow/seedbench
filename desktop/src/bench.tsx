import React, { useEffect, useRef, useState } from "react";
import {
  Cable,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Focus,
  Grid2x2,
  Hand,
  Info,
  Maximize,
  Minus,
  MoreHorizontal,
  MousePointer2,
  Move,
  PanelLeft,
  PenLine,
  Pin as PinIcon,
  Plus,
  RotateCw,
  Search,
  Settings2,
  SlidersHorizontal,
  Star,
  Trash2,
  Unplug,
  Waypoints,
  X,
  ZoomIn,
  ZoomOut,
  Activity,
  Lightbulb,
  Shapes,
  CornerDownRight,
  AudioLines,
  Undo2,
  Redo2,
  Replace,
  Palette,
  CircleDot,
} from "lucide-react";
import { Art, Control, PCB, Seed3, valueText } from "./hardware";
import { menu, type Action } from "./menus";
import {
  S,
  gpio,
  viewport,
  changeBoard,
  allowed,
  arrange,
  beginSearch,
  byId,
  changed,
  duplicate,
  edit,
  emit,
  fitAll,
  history,
  newId,
  numeric,
  operate,
  persist,
  remember,
  remove,
  rotate,
  say,
  select,
  selected,
  switchTab,
  toggleMode,
} from "./store";
import {
  analog,
  boardNames,
  type Board,
  clamp,
  compatible,
  component,
  fit,
  fmt,
  groups,
  kinds,
  output,
  palette,
  pinFor,
  route,
  snap,
  terminal,
  type Kind,
  type Part,
  type Point,
  type Wire,
  type Pin,
} from "./model";
import "./bench.css";

const origin = { x: 0, y: 0 };
const bounds = [
  { x: -275, y: -140 },
  { x: 275, y: 140 },
];
const loc = (e: { clientX: number; clientY: number }) => ({
  x: e.clientX,
  y: e.clientY,
});
function world(e: { clientX: number; clientY: number }) {
  const r = document.getElementById("stage")!.getBoundingClientRect(),
    v = S.zoom;
  return {
    x: (e.clientX - r.left - r.width / 2 - v.x) / v.z,
    y: (e.clientY - r.top - r.height / 2 - v.y) / v.z,
  };
}
function drag(
  move: (e: PointerEvent) => void,
  end: (e: PointerEvent) => void = () => {},
) {
  const done = (e: PointerEvent) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", done);
    window.removeEventListener("pointercancel", done);
    end(e);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", done);
  window.addEventListener("pointercancel", done);
}
export function addKind(t: Kind, at?: Point) {
  if (!allowed() || S.p.parts.length >= 64) return;
  const i = S.p.parts.length;
  let pos = at;
  if (!pos) {
    const used = S.p.parts;
    for (let n = 0; n < 100; n++) {
      const x = (n % 2 ? 1 : -1) * (420 + Math.floor(n / 6) * 168),
        y = ((Math.floor(n / 2) % 3) - 1) * 204;
      if (
        used.every((c) => Math.abs(c.x - x) > 110 || Math.abs(c.y - y) > 148)
      ) {
        pos = { x, y };
        break;
      }
    }
  }
  const c = component(
    t,
    newId(t),
    snap(pos!.x, S.p.grid),
    snap(pos!.y, S.p.grid),
    kinds[t],
    [],
    i % palette.length,
  );
  edit(() => {
    S.p.parts.push(c);
    S.edit = true;
    select([c.id]);
    if (!at) fitAll();
  });
  S.used = [t, ...S.used.filter((x) => x !== t)].slice(0, 5);
  persist("used", S.used);
  emit();
}
export function Library() {
  const [ghost, setGhost] = useState<{ t: Kind; x: number; y: number }>();
  const [closed, setClosed] = useState<string[]>([]);
  const extra: [string, Kind[]][] = [
    ["Favorites", S.favorites],
    ["Recent", S.used],
  ];
  return (
    <aside className="library stack">
      <div className="between">
        <h3>Components</h3>
        <button
          title="Collapse library"
          className="icon"
          onClick={() => {
            S.library = false;
            emit();
          }}
        >
          <PanelLeft />
        </button>
      </div>
      <div className="search">
        <Search />
        <input
          id="search"
          placeholder="Search components"
          value={S.filter}
          onChange={(e) => {
            S.cat = "";
            S.filter = e.target.value;
            emit();
          }}
        />
        {(S.filter || S.cat) && (
          <button className="icon" onClick={() => beginSearch()}>
            <X />
          </button>
        )}
      </div>
      <div className="scroll grow">
        {[...extra, ...groups].map(([name, items]) => {
          if (S.cat && name !== S.cat) return null;
          const types = items.filter((t) =>
            (kinds[t] + t).toLowerCase().includes(S.filter.toLowerCase()),
          );
          if (!types.length) return null;
          const open = !closed.includes(name);
          return (
            <section key={name}>
              <button
                className="caption"
                onClick={() =>
                  setClosed(
                    open ? [...closed, name] : closed.filter((k) => k !== name),
                  )
                }
              >
                {open ? <ChevronDown /> : <ChevronRight />}
                {name}
              </button>
              {open && (
                <div className="libgrid">
                  {types.map((t) => (
                    <div className="libitem" key={t}>
                      <button
                        className="add"
                        title={"Drag onto canvas or click to add " + kinds[t]}
                        onClick={(e) => {
                          if (!e.detail) addKind(t);
                        }}
                        onPointerDown={(e) => {
                          if (e.button !== 0) return;
                          const start = loc(e);
                          let moved = false;
                          drag(
                            (v) => {
                              if (
                                Math.hypot(
                                  start.x - v.clientX,
                                  start.y - v.clientY,
                                ) > 5
                              ) {
                                moved = true;
                                setGhost({ t, ...loc(v) });
                              }
                            },
                            (v) => {
                              setGhost(undefined);
                              if (!moved) addKind(t);
                              else if (
                                document
                                  .elementFromPoint(v.clientX, v.clientY)
                                  ?.closest("#stage")
                              )
                                addKind(t, world(v));
                            },
                          );
                        }}
                      >
                        <svg viewBox="-59 -59 118 118">
                          <Art kind={t} />
                        </svg>
                        {kinds[t]}
                      </button>
                      <button
                        className={
                          "favorite " + (S.favorites.includes(t) ? "saved" : "")
                        }
                        title="Toggle favorite"
                        onClick={() => {
                          S.favorites = S.favorites.includes(t)
                            ? S.favorites.filter((x) => x !== t)
                            : [...S.favorites, t];
                          persist("favorites", S.favorites);
                          emit();
                        }}
                      >
                        <Star />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </section>
          );
        })}
        {S.filter &&
          !Object.entries(kinds).some(([t, v]) =>
            (v + t).toLowerCase().includes(S.filter.toLowerCase()),
          ) && <p className="pad">No components found</p>}
      </div>
      {ghost && (
        <svg
          className="ghost"
          style={{ left: ghost.x - 30, top: ghost.y - 30 }}
          viewBox="-60 -60 120 120"
        >
          <Art kind={ghost.t} />
        </svg>
      )}
    </aside>
  );
}
type Link = { id: string; i: number } | { pad: string };
function connect(c: Part, i: number, pin: Pin) {
  const reason = compatible(c, pin, S.p.parts, S.pins, i);
  if (reason) {
    say(reason);
    return false;
  }
  edit(() => {
    c.wires[i].pin = analog(c.type) ? pin.analog : pin.id;
    c.wires[i].points = [];
    select([c.id], i);
  });
  return true;
}
function midpoint(c: Part, i: number) {
  const w = c.wires[i],
    s = terminal(c, i),
    b = pinFor(S.pins, w.pin) || s,
    a = w.points.at(-1) ?? s;
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}
function inspect(id: string, w = -1) {
  select([id], w);
  S.hidden = false;
  emit();
}
function zoom(k: number, at = origin) {
  const v = S.zoom,
    z = clamp(v.z * k, 0.18, 6);
  S.zoom = { x: v.x + at.x * (v.z - z), y: v.y + at.y * (v.z - z), z };
  S.fit = false;
  viewport.send();
}
export function Bench() {
  viewport.use();
  gpio.use();
  const seed3 = S.p.board === "seed3";
  const stage = useRef<SVGSVGElement>(null);
  const [space, setSpace] = useState(false);
  const [over, hover] = useState("");
  const [link, wire] = useState<Link>();
  const [cursor, point] = useState(origin);
  const [box, rect] = useState<{ a: Point; b: Point }>();
  const [guides, guide] = useState<Partial<Point>>({});
  const [tooltip, tip] = useState<{ pin: Pin; x: number; y: number }>();
  const [alt, temporary] = useState(false);
  const v = S.zoom,
    moving = S.edit !== alt && !S.online;
  const context = selected();
  const pins = S.pins,
    parts = S.p.parts;
  const draw = () => {
    const node = stage.current;
    if (!node) return;
    const a = parts.flatMap((c) => [c, ...c.wires.flatMap((w) => w.points)]);
    if (S.p.view === "Physical") a.push({ x: 0, y: -288 - parts.length * 3 });
    S.zoom = fit(
      [...bounds, ...a],
      node.clientWidth,
      Math.max(node.clientHeight - 124, 120),
      parts.length ? 98 : 130,
    );
    S.zoom.y -= 12;
    S.fit = true;
    emit();
  };
  const fitSelected = () => {
    if (!S.sel.length) return fitAll();
    const s = stage.current!;
    const items = parts.filter((c) => S.sel.includes(c.id));
    S.zoom = fit(
      items.length ? items : bounds,
      s.clientWidth,
      s.clientHeight,
      120,
    );
    S.fit = false;
    emit();
  };
  useEffect(() => {
    const resize = new ResizeObserver(() => {
      if (S.fit) draw();
    });
    resize.observe(stage.current!);
    const fitHandler = () => draw();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        wire(undefined);
        rect(undefined);
        tip(undefined);
        return;
      }
      if (S.modal || (e.target as Element)?.closest("input,select,textarea"))
        return;
      if (
        e.key === " " &&
        !(e.target as Element)?.closest("button,[role=slider],[role=button]")
      ) {
        setSpace(e.type === "keydown");
        e.preventDefault();
      }
      if (e.key === "Alt") {
        temporary(e.type === "keydown");
        e.preventDefault();
      }
      if (e.type === "keydown" && e.key.toLowerCase() === "f" && !e.ctrlKey) {
        if (e.shiftKey) fitSelected();
        else fitAll();
      }
    };
    const clear = () => {
      setSpace(false);
      temporary(false);
    };
    window.addEventListener("fit-all", fitHandler);
    window.addEventListener("keydown", key);
    window.addEventListener("keyup", key);
    window.addEventListener("blur", clear);
    return () => {
      resize.disconnect();
      window.removeEventListener("fit-all", fitHandler);
      window.removeEventListener("keydown", key);
      window.removeEventListener("keyup", key);
      window.removeEventListener("blur", clear);
    };
  }, [parts]);
  function nearest(pos: Point) {
    return pins
      .filter(
        (p) =>
          Math.hypot(pos.x - p.x, pos.y - p.y) * v.z < Math.max(14, 7 * v.z),
      )
      .sort(
        (a, b) =>
          Math.hypot(pos.x - a.x, pos.y - a.y) -
          Math.hypot(pos.x - b.x, pos.y - b.y),
      )[0];
  }
  function target(pos: Point) {
    for (const c of parts)
      for (const [i] of c.wires.entries()) {
        const p = terminal(c, i);
        if (Math.hypot(pos.x - p.x, pos.y - p.y) < 20 / v.z) return { c, i };
      }
  }
  function complete(a: Link, pos: Point) {
    if ("id" in a) {
      const p = nearest(pos),
        c = byId(a.id);
      if (p && c) return connect(c, a.i, p);
    } else {
      const t = target(pos),
        p = pins.find((p) => p.pad === a.pad);
      if (t && p) return connect(t.c, t.i, p);
    }
    return false;
  }
  function startWire(e: React.PointerEvent, a: Link) {
    if (e.button !== 0) return;
    e.stopPropagation();
    if (!allowed()) return;
    const pos = world(e);
    point(pos);
    if (link && complete(link, pos)) {
      wire(undefined);
      return;
    }
    wire(a);
    tip(undefined);
    drag(
      (ev) => point(world(ev)),
      (ev) => {
        if (Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) > 5) {
          complete(a, world(ev));
          wire(undefined);
        }
      },
    );
  }
  function object(e: React.PointerEvent, c: Part) {
    if (e.button !== 0) return;
    e.stopPropagation();
    const ids =
      e.shiftKey || e.ctrlKey
        ? S.sel.includes(c.id)
          ? S.sel.filter((x) => x !== c.id)
          : [...S.sel, c.id]
        : S.sel.includes(c.id)
          ? S.sel
          : [c.id];
    select(ids);
    if (!moving || !ids.length || !allowed()) return;
    const from = world(e),
      start = parts.map((c) => ({ x: c.x, y: c.y }));
    let moved = false;
    drag(
      (ev) => {
        const pos = world(ev);
        if (!moved) {
          remember();
          moved = true;
        }
        const dx = snap(pos.x - from.x, S.p.grid),
          dy = snap(pos.y - from.y, S.p.grid);
        const lines: Partial<Point> = {};
        parts.forEach((p, i) => {
          if (!ids.includes(p.id)) return;
          p.x = start[i].x + dx;
          p.y = start[i].y + dy;
          for (const other of parts) {
            if (ids.includes(other.id)) continue;
            if (Math.abs(p.x - other.x) < 4) {
              p.x = other.x;
              lines.x = p.x;
            }
            if (Math.abs(p.y - other.y) < 4) {
              p.y = other.y;
              lines.y = p.y;
            }
          }
        });
        guide(lines);
        S.fit = false;
        changed();
      },
      () => guide({}),
    );
  }
  function contextMenu(
    e: React.PointerEvent | React.MouseEvent,
    asList = false,
  ) {
    e.preventDefault();
    tip(undefined);
    wire(undefined);
    const elem = e.target as Element,
      meta = elem.closest<SVGElement>("[data-id]")?.dataset;
    const pin = pins.find((p) => p.pad === meta?.pad),
      c = byId(meta?.id || ""),
      i = Number(meta?.wire ?? -1);
    const pos = world(e),
      list = asList || e.shiftKey;
    let items: Action[] = [];
    if (pin) {
      select([], -1, pin.pad);
      const dest = parts.find((c) =>
        c.wires.some((w) => pinFor(pins, w.pin) === pin),
      );
      items = [
        ["Inspect", Info, () => select([], -1, pin.pad)],
        ["Signals", Activity, () => switchTab("Debug")],
        ["Zoom in", ZoomIn, () => zoom(1.7, pin)],
        ["Fit all", Focus, fitAll],
      ];
      if (pin.id)
        items.push([
          "Connect",
          Cable,
          () => {
            point(pin);
            wire({ pad: pin.pad });
          },
        ]);
      if (dest)
        items.push([
          "Disconnect",
          Unplug,
          () =>
            edit(() => {
              dest.wires.find((w) => pinFor(pins, w.pin) === pin)!.pin = "";
            }),
        ]);
    } else if (c) {
      inspect(c.id, i);
      if (i >= 0) {
        const w = c.wires[i];
        items = [
          [
            "Color",
            Palette,
            () =>
              edit(
                () =>
                  (w.color =
                    palette[(palette.indexOf(w.color) + 1) % palette.length]),
              ),
          ],
          ["Waypoint", Waypoints, () => edit(() => w.points.push(pos))],
          ["Inspect", Activity, () => inspect(c.id, i)],
          [
            "Routing",
            CornerDownRight,
            () => edit(() => (w.orthogonal = !w.orthogonal)),
          ],
          ["Reset route", RotateCw, () => edit(() => (w.points = []))],
          ["Remove", Unplug, remove],
        ];
      } else
        items = [
          ["Properties", Settings2, () => inspect(c.id)],
          [
            "Rewire",
            Cable,
            () => {
              point(terminal(c, 0));
              wire({ id: c.id, i: 0 });
            },
          ],
          ["Duplicate", Copy, duplicate],
          ["Rotate", RotateCw, rotate],
          ["Delete", Trash2, remove],
          ["Rename", PenLine, () => document.getElementById("label")?.focus()],
          ["Fit", Focus, fitSelected],
          [
            "Replace",
            Replace,
            () => {
              S.modal = "Replace";
              emit();
            },
          ],
        ];
    } else if (meta?.id === "board") {
      items = [
        ["Inspect", Info, () => select(["board"])],
        ["Signals", Activity, () => switchTab("Debug")],
        [
          "Firmware",
          Shapes,
          () => {
            S.modal = "Project";
            emit();
          },
        ],
        ["Fit all", Focus, fitAll],
      ];
    } else
      items = [
        ["Analog", SlidersHorizontal, () => beginSearch("Analog")],
        ["Digital", CircleDot, () => beginSearch("Digital")],
        ["Indicator", Lightbulb, () => beginSearch("Indicators")],
        ["Audio", AudioLines, () => switchTab("Audio")],
        ["Arrange", Move, arrange],
        ["Search", Search, () => beginSearch()],
      ];
    menu(e.clientX, e.clientY, items, list, S.marking && !list);
  }
  const anchor =
    link &&
    ("id" in link
      ? byId(link.id)
        ? terminal(byId(link.id)!, link.i)
        : undefined
      : pins.find((p) => p.pad === link.pad));
  const magnet = link && ("id" in link ? nearest(cursor) : undefined);
  const routeEnd = magnet || cursor;
  const active = over || context?.id;
  const bank = S.p.view === "Physical";
  const zoomed = v.z >= 1.65;
  const offset = stage.current?.getBoundingClientRect();
  return (
    <div className="canvas grow">
      <svg
        id="stage"
        ref={stage}
        className={space ? "pan" : link ? "connecting" : ""}
        onWheel={(e) =>
          zoom(Math.exp(-clamp(e.deltaY, -300, 300) * 0.00155), world(e))
        }
        onPointerMove={(e) => {
          if (link) point(world(e));
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          if (!S.marking) contextMenu(e);
        }}
        onPointerDownCapture={(e) => {
          if (e.button === 2 && S.marking) {
            contextMenu(e);
            return;
          }
          if (e.button === 1 || (space && e.button === 0)) {
            e.stopPropagation();
            e.preventDefault();
            const from = loc(e);
            S.fit = false;
            drag((ev) => {
              S.zoom = {
                ...v,
                x: v.x + ev.clientX - from.x,
                y: v.y + ev.clientY - from.y,
              };
              viewport.send();
            });
          }
        }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          if (link) {
            wire(undefined);
            return;
          }
          const old = e.shiftKey ? S.sel : [];
          select(old);
          const a = world(e);
          drag(
            (ev) => {
              const b = world(ev);
              rect({ a, b });
              select([
                ...new Set([
                  ...old,
                  ...parts
                    .filter(
                      (c) =>
                        (c.x - a.x) * (c.x - b.x) <= 0 &&
                        (c.y - a.y) * (c.y - b.y) <= 0,
                    )
                    .map((c) => c.id),
                ]),
              ]);
            },
            () => rect(undefined),
          );
        }}
      >
        <defs>
          <pattern
            id="dots"
            width={24 * v.z}
            height={24 * v.z}
            x={(offset?.width || 0) / 2 + v.x}
            y={(offset?.height || 0) / 2 + v.y}
            patternUnits="userSpaceOnUse"
          >
            <circle cx="2" cy="2" r={clamp(v.z, 0.65, 1.5)} fill="#414951" />
          </pattern>
        </defs>
        {S.p.grid && (
          <rect width="100%" height="100%" fill="url(#dots)" opacity=".75" />
        )}
        <svg
          width="100%"
          height="100%"
          x="50%"
          y="50%"
          overflow="visible"
          style={{ pointerEvents: "none" }}
        >
          <g
            transform={"translate(" + v.x + " " + v.y + ") scale(" + v.z + ")"}
            style={{ pointerEvents: "auto" }}
          >
            <g
              data-id="board"
              onPointerDown={(e) => {
                if (e.button === 0) {
                  e.stopPropagation();
                  select(["board"]);
                }
              }}
            >
              {seed3 ? <Seed3 detail={v.z > 0.58} /> : <PCB detail={zoomed} />}
            </g>
            {bank &&
              parts.map((c, i) => {
                const g = seed3
                  ? pins[analog(c.type) ? 19 : 39]
                  : pins[5 + (i % 5)];
                if (!g) return null;
                return (
                  <g
                    key={c.id}
                    fill="none"
                    strokeWidth="2.4"
                    strokeDasharray="5 3"
                    opacity=".62"
                    pointerEvents="none"
                  >
                    <path
                      d={route({ x: c.x, y: c.y - 36 }, g, {
                        pin: "",
                        points: [
                          { x: c.x, y: -288 - i * 3 },
                          { x: g.x, y: -288 - i * 3 },
                        ],
                        color: "",
                      })}
                      stroke="#8897aa"
                    />
                    {analog(c.type) && (
                      <path
                        d={route(
                          { x: c.x + 12, y: c.y - 36 },
                          pins[seed3 ? 20 : 4],
                          {
                            pin: "",
                            points: [
                              { x: c.x + 12, y: -268 - i * 4 },
                              { x: 240, y: -268 - i * 4 },
                            ],
                            color: "",
                          },
                        )}
                        stroke="#ee7b70"
                      />
                    )}
                  </g>
                );
              })}
            {parts.flatMap((c) =>
              c.wires.map((w, i) => {
                const pin = pinFor(pins, w.pin);
                if (!pin) return null;
                const s = terminal(c, i),
                  d = route(s, pin, w);
                const hi =
                  (active === c.id && (S.wire < 0 || S.wire === i)) ||
                  S.pin === pin.pad;
                return (
                  <g
                    key={c.id + i}
                    data-id={c.id}
                    data-wire={i}
                    fill="none"
                    opacity={active || S.pin ? (hi ? 1 : 0.32) : 1}
                    className="wire"
                    onPointerEnter={() => hover(c.id)}
                    onPointerLeave={() => hover("")}
                    onPointerDown={(e) => {
                      if (!e.button) {
                        e.stopPropagation();
                        inspect(c.id, i);
                      }
                    }}
                  >
                    <path
                      d={d}
                      stroke="#000a"
                      strokeWidth="7"
                      transform="translate(0 2)"
                    />
                    <path d={d} stroke={w.color} strokeWidth={hi ? 5 : 3.8} />
                    <path
                      d={d}
                      stroke="#ffffff4a"
                      strokeWidth="1"
                      transform="translate(0 -1)"
                    />
                    <path d={d} stroke="transparent" strokeWidth="14" />
                    {hi &&
                      S.wire === i &&
                      w.points.map((q, j) => (
                        <circle
                          key={j}
                          cx={q.x}
                          cy={q.y}
                          r="6"
                          fill="#15181b"
                          stroke={w.color}
                          strokeWidth="2"
                          onDoubleClick={() =>
                            edit(() => w.points.splice(j, 1))
                          }
                          onPointerDown={(e) => {
                            if (e.button || !allowed()) return;
                            e.stopPropagation();
                            remember();
                            drag((ev) => {
                              w.points[j] = world(ev);
                              changed();
                            });
                          }}
                        />
                      ))}
                  </g>
                );
              }),
            )}
            {pins.map((p) => {
              const used = parts.find((c) =>
                  c.wires.some((w) => pinFor(pins, w.pin) === p),
                ),
                color = used?.wires.find(
                  (w) => pinFor(pins, w.pin) === p,
                )?.color;
              const valid =
                link &&
                "id" in link &&
                byId(link.id) &&
                !compatible(byId(link.id)!, p, parts, pins, link.i);
              const mark = magnet === p || p.pad === S.pin;
              return (
                <g
                  key={p.pad}
                  data-id="pad"
                  data-pad={p.pad}
                  transform={"translate(" + p.x + " " + p.y + ")"}
                  className="padpin"
                  onPointerEnter={(e) => {
                    tip({ pin: p, ...loc(e) });
                    hover(used?.id || "");
                  }}
                  onPointerLeave={() => {
                    tip(undefined);
                    hover("");
                  }}
                  onPointerDown={(e) => {
                    if (!e.button) {
                      e.stopPropagation();
                      if ((!S.edit && !link) || !p.id) select([], -1, p.pad);
                      else startWire(e, { pad: p.pad });
                    }
                  }}
                >
                  <circle
                    r="6.3"
                    fill="#111415"
                    stroke={
                      mark
                        ? "white"
                        : valid
                          ? "#48d5cb"
                          : color || (seed3 ? "#e0ab60" : "#353838")
                    }
                    strokeWidth={seed3 ? 3 : mark || valid ? 2 : 1}
                  />
                  <rect
                    x="-3"
                    y="-3"
                    rx=".7"
                    width="6"
                    height="6"
                    fill={color || (seed3 ? "#141719" : "url(#gold)")}
                  />
                  {zoomed && p.pad !== "LED" && (
                    <text
                      y="1.85"
                      fontSize="5.1"
                      fill="#111"
                      textAnchor="middle"
                      fontWeight="750"
                    >
                      {seed3 ? p.pad : p.pad.slice(1)}
                    </text>
                  )}
                  {p.pad === "LED" &&
                    S.status.controls?.[used?.id ?? "BoardLED"]?.value && (
                      <circle r="6" fill="#78ff8d" />
                    )}
                </g>
              );
            })}
            {zoomed &&
              pins
                .filter((p) => p.pad !== "LED")
                .map((p) => {
                  const side = p.pad[0] === "C" || p.pad[0] === "D",
                    dx = side ? (Number(p.pad.slice(1)) > 5 ? -11 : 11) : 0,
                    dy = seed3
                      ? Math.sign(p.y) * 20
                      : side
                        ? 0
                        : Number(p.pad.slice(1)) > 5
                          ? 16
                          : -16;
                  return (
                    <g
                      key={"label" + p.pad}
                      transform={
                        "translate(" +
                        (p.x + dx) +
                        " " +
                        (p.y + dy) +
                        ") rotate(" +
                        (side ? 0 : -90) +
                        ")"
                      }
                      pointerEvents="none"
                      fontFamily="var(--mono)"
                      fontSize="6.5"
                      textAnchor={(dx || -dy) > 0 ? "start" : "end"}
                    >
                      <text
                        y="2"
                        fill="#e6edf0"
                        stroke="#15181b"
                        strokeWidth="2.5"
                        paintOrder="stroke"
                      >
                        {[p.pad, p.id, p.analog].filter(Boolean).join(" ")}
                      </text>
                    </g>
                  );
                })}
            {parts
              .filter(
                (c) =>
                  !offset ||
                  S.sel.includes(c.id) ||
                  (Math.abs(c.x * v.z + v.x) < offset.width / 2 + 120 * v.z &&
                    Math.abs(c.y * v.z + v.y) < offset.height / 2 + 120 * v.z),
              )
              .map((c) => (
                <g
                  key={c.id}
                  data-id={c.id}
                  className={"part " + (moving ? "movable" : "")}
                  transform={"translate(" + c.x + " " + c.y + ")"}
                  onPointerEnter={() => hover(c.id)}
                  onPointerLeave={() => hover("")}
                  onPointerDown={(e) => object(e, c)}
                >
                  <rect
                    x="-72"
                    y="-67"
                    width="144"
                    height="161"
                    rx="10"
                    fill={S.sel.includes(c.id) ? "#48d5cb09" : "transparent"}
                    stroke={S.sel.includes(c.id) ? "#48d5cb80" : "none"}
                    strokeDasharray={moving ? "4 3" : undefined}
                  />
                  <g transform={"rotate(" + c.rotation + ")"}>
                    <Control c={c} disabled={moving} />
                  </g>
                  {v.z > 0.5 && (
                    <g textAnchor="middle" className="componentLabel">
                      <text
                        y="66"
                        fill="#e8ebee"
                        fontWeight="550"
                        fontSize={clamp(14 / v.z, 11, 17)}
                      >
                        {c.label.length > 17
                          ? c.label.slice(0, 16) + "…"
                          : c.label}
                      </text>
                      <text
                        y="84"
                        fontSize={clamp(12 / v.z, 10, 14)}
                        fontFamily="var(--mono)"
                        fill={
                          c.wires.some((w) => !w.pin) ? "#f2b759" : "#acb5be"
                        }
                        onDoubleClick={() => {
                          if (analog(c.type)) numeric(c);
                        }}
                      >
                        {c.wires.some((w) => !w.pin) ? "Unwired" : valueText(c)}
                      </text>
                    </g>
                  )}
                  {c.wires.map((w, i) => {
                    const pos = terminal(c, i),
                      x = pos.x - c.x,
                      y = pos.y - c.y;
                    return (
                      <g
                        key={i}
                        className="terminal"
                        transform={"translate(" + x + " " + y + ")"}
                        onPointerDown={(e) => startWire(e, { id: c.id, i })}
                      >
                        <circle
                          r="8"
                          fill="#13171b"
                          stroke={w.color}
                          strokeWidth="1.2"
                        />
                        <circle r="4" fill={w.pin ? w.color : "#555f67"} />
                        {v.z > 0.62 && (
                          <text
                            textAnchor="middle"
                            x={x < 0 ? -23 : 23}
                            y={c.type === "encoder" ? 4 : -9}
                            fill={w.color}
                            fontSize="11.5"
                            fontFamily="var(--mono)"
                          >
                            {(c.type === "encoder" && zoomed
                              ? ["A ", "B ", "SW "][i]
                              : "") + (w.pin || "+")}
                          </text>
                        )}
                      </g>
                    );
                  })}
                </g>
              ))}
            {link && anchor && (
              <path
                d={route(anchor, routeEnd, { pin: "", color: "", points: [] })}
                stroke="#59e3d6"
                fill="none"
                strokeDasharray="6 5"
                strokeWidth="3"
                pointerEvents="none"
              />
            )}
            {guides.x != null && (
              <path
                d={"M" + guides.x + " -4000v8000"}
                stroke="#48d5cb"
                strokeDasharray="3 3"
              />
            )}
            {guides.y != null && (
              <path
                d={"M-4000 " + guides.y + "h8000"}
                stroke="#48d5cb"
                strokeDasharray="3 3"
              />
            )}
            {box && (
              <rect
                x={Math.min(box.a.x, box.b.x)}
                y={Math.min(box.a.y, box.b.y)}
                width={Math.abs(box.a.x - box.b.x)}
                height={Math.abs(box.a.y - box.b.y)}
                fill="#48d5cb1a"
                stroke="#48d5cb"
              />
            )}
          </g>
        </svg>
      </svg>
      <div className="tools row">
        <div className="group">
          <button
            className={!moving ? "active" : ""}
            onClick={() => {
              S.edit = false;
              emit();
            }}
            title="Operate controls · E"
          >
            <Hand />
            Interact
          </button>
          <button
            className={moving ? "active" : ""}
            disabled={S.online}
            onClick={() => {
              S.edit = true;
              emit();
            }}
            title="Move and wire components · E"
          >
            <MousePointer2 />
            Edit
          </button>
        </div>
        {moving && (
          <div className="group">
            <button title="Undo · Ctrl+Z" onClick={() => history(true)}>
              <Undo2 />
            </button>
            <button title="Redo · Ctrl+Y" onClick={() => history(false)}>
              <Redo2 />
            </button>
          </div>
        )}
      </div>
      <div className="canvasRight row">
        <button
          title="Toggle conceptual supply and ground routes"
          onClick={() => {
            S.p.view = bank ? "Functional" : "Physical";
            changed();
            fitAll();
          }}
        >
          <Cable />
          {S.p.view}
          <ChevronDown />
        </button>
        <button
          title="Toggle grid and snapping"
          className={S.p.grid ? "active icon" : "icon"}
          onClick={() => {
            S.p.grid = !S.p.grid;
            changed();
          }}
        >
          <Grid2x2 />
        </button>
        <button
          className="icon"
          title="Focus canvas · F11"
          onClick={() => {
            S.focus = !S.focus;
            emit();
          }}
        >
          <Maximize />
        </button>
      </div>
      <div className="zoom group">
        <button title="Zoom out" onClick={() => zoom(0.8)}>
          <Minus />
        </button>
        <button
          title="Actual size"
          className="mono"
          onClick={() => zoom(1 / v.z)}
        >
          {Math.round(v.z * 100)}%
        </button>
        <button title="Zoom in" onClick={() => zoom(1.25)}>
          <Plus />
        </button>
        <span className="sep" />
        <button title="Fit circuit · F" onClick={fitAll}>
          <Focus />
        </button>
      </div>
      <div className="canvasNote row">
        {link ? (
          <>
            <Cable />
            Choose a highlighted pin or terminal · Esc cancels
          </>
        ) : bank ? (
          "Conceptual rails · no electrical simulation"
        ) : (
          <>
            <select
              className="boardChoice"
              disabled={S.online || !!S.busy}
              aria-label="Workbench board"
              value={S.p.board}
              onChange={(e) => changeBoard(e.target.value as Board)}
            >
              {Object.entries(boardNames).map(([key, name]) => (
                <option value={key} key={key}>
                  {name}
                </option>
              ))}
            </select>

            <button
              className="icon"
              title="Circuit guide"
              onClick={() => {
                S.modal = "Circuit guide";
                emit();
              }}
            >
              <Info />
            </button>
          </>
        )}
      </div>
      {tooltip && (
        <div
          className="pinPopup"
          style={{
            left: clamp(tooltip.x + 15, 8, innerWidth - 255),
            top: clamp(tooltip.y + 16, 8, innerHeight - 120),
          }}
        >
          <b>
            Pad {tooltip.pin.pad} ·{" "}
            {[tooltip.pin.id, tooltip.pin.analog, tooltip.pin.gpio]
              .filter(Boolean)
              .join(" / ")}
          </b>
          <p>
            {tooltip.pin.alt} · {tooltip.pin.limit}
          </p>
          {link && "id" in link && byId(link.id) && (
            <span className="warn">
              {compatible(byId(link.id)!, tooltip.pin, parts, pins, link.i) ||
                "Compatible"}
            </span>
          )}
        </div>
      )}
    </div>
  );
}

export function Inspector() {
  gpio.use();
  const c = selected(),
    pin = S.pins.find((p) => p.pad === S.pin);
  if (S.hidden || (!S.sel.length && !pin && !S.pinned)) return null;
  const w = c?.wires[S.wire];
  return (
    <aside className="inspector scroll">
      <div className="between section">
        <h3>{w ? "Connection" : pin ? "Board pin" : "Inspector"}</h3>
        <div className="row">
          <button
            title="Pin inspector"
            className={S.pinned ? "active icon" : "icon"}
            onClick={() => {
              S.pinned = !S.pinned;
              emit();
            }}
          >
            <PinIcon />
          </button>
          <button
            title="Hide inspector"
            className="icon"
            onClick={() => {
              S.hidden = true;
              emit();
            }}
          >
            <X />
          </button>
        </div>
      </div>
      {pin ? (
        <div className="stack section">
          <h2>Pad {pin.pad}</h2>
          <p>
            {pin.id} {pin.analog} {pin.gpio}
          </p>
          <code>{pin.alt}</code>
          <p>{pin.limit}</p>
          {S.p.parts
            .filter((o) => o.wires.some((w) => pinFor(S.pins, w.pin) === pin))
            .map((o) => (
              <button key={o.id} onClick={() => select([o.id])}>
                <Cable />
                {o.label}
              </button>
            ))}
          <small>
            Alternate functions are reference data. Firmware owns the pin mode.
          </small>
        </div>
      ) : !c ? (
        <div className="section stack">
          <h3>{boardNames[S.p.board]}</h3>
          <p>
            {S.p.board === "seed3"
              ? "51 × 18 mm · 40 pins · 31 GPIO"
              : "55 × 28 mm · 50 pads · 33 GPIO"}
          </p>
          <p>
            USB on the right, viewing the{" "}
            {S.p.board === "seed3" ? "top" : "pin face"}. Select a header
            contact to see its mapping.
          </p>
          <button
            className="outline"
            onClick={() => {
              S.modal = "Circuit guide";
              emit();
            }}
          >
            Circuit guide
          </button>
          {S.pins.map((p) => (
            <button
              key={p.pad}
              className="between mono"
              onClick={() => select([], -1, p.pad)}
            >
              {p.pad}
              <span>
                {p.id} {p.analog}
              </span>
              {p.gpio}
            </button>
          ))}
        </div>
      ) : (
        <>
          <div className="section stack">
            <div className="row">
              <svg width="56" height="56" viewBox="-60 -60 120 120">
                <Art
                  kind={c.type}
                  v={
                    output(c.type)
                      ? +(S.status.controls?.[c.id]?.value ?? 0)
                      : +c.value
                  }
                />
              </svg>
              <div>
                <h3>{kinds[c.type]}</h3>
                <code className="teal">{valueText(c)}</code>
              </div>
            </div>
            <input
              aria-label="Component name"
              id="label"
              disabled={S.online}
              value={c.label}
              maxLength={48}
              onFocus={remember}
              onChange={(e) => {
                c.label = e.target.value;
                changed();
              }}
            />
            {analog(c.type) && (
              <>
                <input
                  aria-label="Value"
                  type="range"
                  min="0"
                  max="1"
                  step=".001"
                  value={+c.value}
                  onChange={(e) => operate(c, +e.target.value)}
                />
                <div className="between">
                  <button onClick={() => numeric(c)}>Set value</button>
                  <button onClick={() => operate(c, c.initial)}>Reset</button>
                </div>
              </>
            )}
            {output(c.type) &&
              Object.entries(S.status.controls?.[c.id] || {}).map(
                ([k, val]) => (
                  <div className="slot" key={k}>
                    {k}
                    <code>{String(val ?? "—")}</code>
                  </div>
                ),
              )}
          </div>
          <div className="section stack">
            <h4>Connections</h4>
            {c.wires.map((wire, i) => (
              <div key={i} className="stack">
                <div className="row">
                  <button
                    title="Inspect wire"
                    className="icon"
                    onClick={() => select([c.id], i)}
                    style={{ color: wire.color }}
                  >
                    <Cable />
                    {c.type === "encoder" ? ["A", "B", "SW"][i] : ""}
                  </button>
                  <select
                    aria-label={"Mapping " + i}
                    className="grow"
                    value={wire.pin}
                    disabled={S.online}
                    onChange={(e) => {
                      const p = pinFor(S.pins, e.target.value);
                      if (p) connect(c, i, p);
                      else edit(() => (wire.pin = ""));
                    }}
                  >
                    <option value="">Unwired</option>
                    {S.pins
                      .filter((p) => p.id && (!analog(c.type) || p.analog))
                      .map((p) => {
                        const reason = compatible(c, p, S.p.parts, S.pins, i);
                        return (
                          <option
                            key={p.pad}
                            disabled={!!reason}
                            value={analog(c.type) ? p.analog : p.id}
                          >
                            {analog(c.type) ? p.analog : p.id} · {p.gpio}
                            {reason ? " · " + reason : ""}
                          </option>
                        );
                      })}
                  </select>
                </div>
              </div>
            ))}
            {w && (
              <>
                <div className="row">
                  {palette.map((color) => (
                    <button
                      key={color}
                      className="swatch"
                      style={{ background: color }}
                      aria-label={color}
                      onClick={() => edit(() => (w.color = color))}
                    >
                      {color === w.color && <Check />}
                    </button>
                  ))}
                </div>
                <button
                  className="outline"
                  onClick={() => edit(() => (w.orthogonal = !w.orthogonal))}
                >
                  {w.orthogonal ? "Orthogonal" : "Curved"} route
                </button>
                <button
                  onClick={() => edit(() => w.points.push(midpoint(c, S.wire)))}
                >
                  Add waypoint
                </button>
                <button onClick={() => edit(() => (w.points = []))}>
                  Auto route
                </button>
                <small>
                  Drag waypoints to adjust. Double-click a point to remove it.
                </small>
              </>
            )}
          </div>
          <div className="section stack">
            <details>
              <summary>Advanced settings</summary>
              <div className="stack">
                <div className="slot">
                  ID <code>{c.id}</code>
                </div>
                {c.type === "encoder" && (
                  <>
                    {(["edge", "sensitivity"] as const).map((k) => (
                      <label key={k} className="slot">
                        {k === "edge" ? "Edge (ms)" : "px / detent"}
                        <input
                          disabled={S.online}
                          type="number"
                          value={c[k] ?? (k === "edge" ? 3 : 12)}
                          min="1"
                          max="100"
                          onChange={(e) =>
                            edit(
                              () =>
                                (c[k] = clamp(
                                  Math.round(+e.target.value),
                                  1,
                                  100,
                                )),
                            )
                          }
                        />
                      </label>
                    ))}
                  </>
                )}
                {analog(c.type) && (
                  <label className="slot">
                    Circular drag
                    <input
                      type="checkbox"
                      checked={!!c.circular}
                      onChange={() => edit(() => (c.circular = !c.circular))}
                    />
                  </label>
                )}
                {["button", "toggle", "input"].includes(c.type) && (
                  <label className="slot">
                    Key
                    <input
                      maxLength={1}
                      value={c.key || ""}
                      onChange={(e) =>
                        edit(() => (c.key = e.target.value.toUpperCase()))
                      }
                    />
                  </label>
                )}
                {c.type === "button" && (
                  <label className="slot">
                    Latch on click
                    <input
                      type="checkbox"
                      checked={!!c.hold}
                      onChange={() => edit(() => (c.hold = !c.hold))}
                    />
                  </label>
                )}
                {["button", "toggle", "input", "led"].includes(c.type) && (
                  <label className="slot">
                    Active low
                    <input
                      type="checkbox"
                      checked={c.low ?? ["button", "toggle"].includes(c.type)}
                      onChange={(e) => edit(() => (c.low = e.target.checked))}
                    />
                  </label>
                )}
              </div>
            </details>
            <div className="row">
              <button title="Duplicate" onClick={duplicate}>
                <Copy />
              </button>
              <button title="Rotate" onClick={rotate}>
                <RotateCw />
              </button>
              <button
                title="Replace component"
                onClick={() => {
                  S.modal = "Replace";
                  emit();
                }}
              >
                <Replace />
              </button>
              <button title="Delete" className="error" onClick={remove}>
                <Trash2 />
              </button>
            </div>
          </div>
        </>
      )}
    </aside>
  );
}
