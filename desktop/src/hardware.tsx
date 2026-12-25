import React, { memo, useState } from "react";
import { analog, clamp, fmt, output, type Part, type Kind } from "./model";
import { S, numeric, operate, select } from "./store";
const seq = (n: number) => Array.from({ length: n }, (_, i) => i);
const polar = (d: number, r: number) => [
  Math.sin((d * Math.PI) / 180) * r,
  -Math.cos((d * Math.PI) / 180) * r,
];
export function Defs() {
  return (
    <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden>
      <defs>
        {Object.entries({
          metal: [
            "#6b7279",
            "#e2e5e6",
            "#878d91",
            "#50555d",
            "#afb8bf",
            "#646a70",
          ],
          rim: ["#555e65", "#16191e", "#030406"],
          steel: ["#454c55", "#f3f4ee", "#899195", "#343b44"],
          pcb: ["#282e33", "#21282c", "#191f23"],
          chip: ["#35373a", "#17191b"],
          trace: ["#988058", "#edca84", "#a58446"],
          rubber: ["#42474f", "#262a30", "#171b21"],
          gold: ["#94612e", "#ffda88", "#b2874e"],
        }).map(([name, colors]) => (
          <linearGradient
            key={name}
            id={name}
            x2={["rubber", "rim", "pcb"].includes(name) ? 0 : 1}
            y2={name === "metal" || name === "trace" ? 0 : 1}
          >
            {colors.map((c, i) => (
              <stop key={i} offset={i / (colors.length - 1)} stopColor={c} />
            ))}
          </linearGradient>
        ))}
        {Object.entries({
          dial: ["#424950", "#292f35", "#14171b"],
          red: ["#ff9877", "#e2513a", "#751b16"],
          glass: ["#ff9783", "#d94731", "#691813"],
          ledoff: ["#803f36", "#5e2722", "#361c18"],
          green: ["#d2ffb4", "#78e692", "#237b47"],
          blue: ["#5fbfff", "#347ac1", "#1e4679"],
        }).map(([name, colors]) => (
          <radialGradient key={name} id={name} cx=".35" cy=".18" r=".95">
            {colors.map((c, i) => (
              <stop key={i} offset={i / 2} stopColor={c} />
            ))}
          </radialGradient>
        ))}
      </defs>
    </svg>
  );
}
function Passive({
  x,
  y,
  a = 0,
  big = false,
}: {
  x: number;
  y: number;
  a?: number;
  big?: boolean;
}) {
  return (
    <g
      transform={
        "translate(" +
        x +
        " " +
        y +
        ") rotate(" +
        a +
        ") scale(" +
        (big ? 1.4 : 1) +
        ")"
      }
    >
      <rect x="-6" y="-3.3" width="12" height="7.6" rx="1" fill="#070809" />
      <rect x="-6" y="-3.5" width="12" height="6.5" rx="1" fill="url(#metal)" />
      <rect
        x="-3.5"
        y="-3.7"
        width="7"
        height="7"
        rx=".8"
        fill={big ? "#b49c77" : "#877961"}
      />
    </g>
  );
}
export const PCB = memo(function PCB({ detail }: { detail: boolean }) {
  return (
    <g className="pcb">
      <rect x="-275" y="-136" width="550" height="280" rx="5" fill="#050708" />
      <rect
        x="-275"
        y="-140"
        width="550"
        height="280"
        rx="5"
        fill="url(#pcb)"
        stroke="#687177"
        strokeWidth="1.4"
      />
      <path d="M-264 -135H265 M-264 135H265" stroke="#ffffff14" />
      {[-1, 1].map((s) => (
        <g key={s} transform={"scale(1 " + s + ")"} fill="none">
          {seq(14).map((i) => (
            <path
              key={i}
              d={
                "M" +
                (-219 + i * 3) +
                " 100 v-25 l" +
                (18 + i * 2) +
                " -" +
                (18 + i * 2) +
                " H-96 M" +
                (-68 + i * 6) +
                " 38 v" +
                (43 + (i % 3) * 4) +
                " l29 29 h" +
                (96 + i * 3) +
                " l20 -20 V45 M35 " +
                i * 4 +
                " h35 l24 24 h13 M167 " +
                i * 3.7 +
                "h38l18 18h34"
              }
              fill="none"
              stroke="#728487"
              strokeOpacity=".23"
              strokeWidth="1.1"
            />
          ))}
          {seq(12).map((i) => (
            <circle
              key={i}
              cx={-172 + i * 23}
              cy={i % 2 ? 94 : 121}
              r="1.8"
              stroke="#606269"
              fill="#121517"
            />
          ))}
        </g>
      ))}
      <g stroke="#bdc2b9" strokeWidth="1.1" fill="none">
        <rect x="-105" y="-78" width="139" height="140" />
        <rect x="77" y="-46" width="102" height="145" />
        {[-100, 100].map((y) => (
          <g key={y}>
            <rect x="-254" y={y - 33} width="38" height="66" rx="2" />
            <rect x="202" y={y - 19} width="66" height="38" rx="2" />
          </g>
        ))}
        <rect x="132" y="-119" width="66" height="38" rx="2" />
      </g>
      {[-100, 100].map((y) => (
        <g key={y}>
          <rect x="-249" y={y - 31} width="28" height="62" fill="#0a0d0f" />
          <rect x="204" y={y - 14} width="62" height="28" fill="#090c0e" />
        </g>
      ))}
      <rect x="134" y="-114" width="62" height="28" fill="#090c0e" />
      {seq(5).map((i) => (
        <g key={i}>
          {[0, 1].map((k) => (
            <circle
              key={k}
              cx={-261 + k * 12.7}
              cy={-1 + i * 12.7}
              r="4.5"
              fill="#0e1314"
              stroke="url(#gold)"
              strokeWidth="2.4"
            />
          ))}
        </g>
      ))}
      {[-1, 1].map((s) => (
        <g key={s}>
          {seq(9).map((i) => (
            <Passive key={i} x={-92 + i * 14} y={s === 1 ? 72 : -88} a={90} />
          ))}
          {seq(7).map((i) => (
            <Passive key={i} x={s === 1 ? 51 : -120} y={-53 + i * 15} />
          ))}
          {seq(5).map((i) => (
            <Passive key={i} x={-158 + i * 16} y={s * 115} a={90} />
          ))}
        </g>
      ))}
      {seq(5).map((i) => (
        <Passive key={i} x={-153} y={-56 + i * 24} big />
      ))}
      {seq(5).map((i) => (
        <Passive key={i} x={203} y={-32 + i * 19} big />
      ))}
      <g fill="url(#chip)" stroke="#111416" strokeWidth="3">
        <rect x="-90" y="-62" width="109" height="109" rx="3" />
        <rect x="85" y="-39" width="86" height="132" rx="3" />
        <rect x="-201" y="-22" width="27" height="45" rx="2" />
      </g>
      <g
        fill="#808487"
        fontFamily="var(--mono)"
        fontSize="8"
        textAnchor="middle"
      >
        <text
          x="-36"
          y="-20"
          fontWeight="bold"
          fontSize="15"
          fontStyle="italic"
        >
          STM32
        </text>
        <text x="-36" y="-4">
          H750IBK6
        </text>
        <text x="-36" y="14" fontSize="6">
          ARM CORTEX-M7
        </text>
        <text x="128" y="18" fontWeight="bold" fontSize="10">
          SDRAM
        </text>
        <text x="128" y="33">
          64 MB
        </text>
        <circle cx="-81" cy="-53" r="3" />
        <circle cx="94" cy="-29" r="3" />
      </g>
      <g fill="url(#metal)" stroke="#12161a">
        <rect x="246" y="-45" width="20" height="90" rx="4" />
        <rect x="258" y="-39" width="22" height="78" rx="3" />
        <rect x="276" y="-36" width="5" height="72" rx="2" fill="#13191d" />
        {[-1, 1].map((s) => (
          <rect key={s} x="234" y={s * 23 - 6} width="18" height="12" rx="3" />
        ))}
        <rect
          x="-198"
          y="45"
          width="31"
          height="25"
          rx="5"
          fill="url(#steel)"
        />
      </g>
      <g fill="#d9ddd9" fontFamily="var(--mono)" fontSize="8">
        {[
          ["C", -258, -61],
          ["D", -258, 62],
          ["B", 131, -69],
          ["A", 199, -69],
          ["E", 196, 76],
          ["U3", -104, 91],
          ["U4", 82, 112],
          ["USB", 238, 61],
          ["SWD", -268, -12],
        ].map(([n, x, y]) => (
          <text key={n} x={x} y={y}>
            {n}
          </text>
        ))}
        <text
          x="-58"
          y="115"
          fontFamily="Inter Variable"
          fontSize="16"
          fontWeight="680"
          letterSpacing="-.5"
        >
          Daisy Seed2
        </text>
        <text x="44" y="115" fontSize="10" letterSpacing="1.4">
          DFM
        </text>
        {detail && (
          <text x="-69" y="-116" fontSize="7">
            55 × 28 mm · PIN FACE
          </text>
        )}
      </g>
      {seq(8).map((i) => (
        <path
          key={i}
          transform={"translate(-75 110) rotate(" + i * 45 + ")"}
          d="M0 -3Q-5 -11 0 -11Q5 -11 0 -3"
          fill="none"
          stroke="#d3d6d1"
          strokeWidth="1.6"
        />
      ))}
      <circle cx="-77" cy="110" r="2.5" fill="#f6bf58" />
    </g>
  );
});
export const Art = memo(function Art({
  kind: t,
  v = 0.55,
  lit,
  pressed = false,
}: {
  kind: Kind;
  v?: number;
  lit?: boolean;
  pressed?: boolean;
}) {
  if (t === "pot" || t === "encoder" || t === "adc") {
    const enc = t === "encoder",
      a = enc ? 15 * v : 270 * v - 135;
    const [ex, ey] = polar(a, 46);
    return (
      <>
        {seq(enc ? 24 : 31).map((i) => {
          const d = enc ? i * 15 : i * 9 - 135;
          return (
            <path
              key={i}
              d={"M" + polar(d, 50) + " L" + polar(d, i % 5 === 0 ? 56 : 53)}
              stroke={!enc && d < a ? "#72e5d9" : "#727d88"}
              strokeWidth={i % 5 === 0 ? 1.8 : 1.25}
            />
          );
        })}
        {!enc && (
          <>
            <path
              d="M-32.53 32.53 A46 46 0 1 1 32.53 32.53"
              stroke="#3a4149"
              strokeWidth="3.5"
              fill="none"
            />
            {v > 0 && (
              <path
                d={
                  "M-32.53 32.53 A46 46 0 " +
                  +(v > 2 / 3) +
                  " 1 " +
                  ex +
                  " " +
                  ey
                }
                stroke="#49dbca"
                strokeWidth="3.5"
                strokeLinecap="round"
                fill="none"
              />
            )}
          </>
        )}
        <g transform={"rotate(" + a + ") scale(" + (pressed ? 0.95 : 1) + ")"}>
          <circle r="41" fill="url(#rim)" stroke="#080b0d" strokeWidth="2" />
          {seq(40).map((i) => (
            <path
              key={i}
              d="M0 -39v6"
              transform={"rotate(" + 9 * i + ")"}
              stroke="#080b0d"
              strokeWidth="2.9"
            />
          ))}
          <circle
            r="34"
            fill="url(#dial)"
            stroke={enc ? "url(#steel)" : "#454b50"}
            strokeWidth={enc ? 4 : 1.5}
          />
          <path
            d="M0 -32V-15"
            stroke={enc ? "#c7b3ff" : "#f5f9fc"}
            strokeLinecap="round"
            strokeWidth="4"
          />
          {enc && (
            <circle
              r="10"
              stroke="#64686d"
              strokeWidth=".8"
              fill="url(#rubber)"
            />
          )}
        </g>
      </>
    );
  }
  if (t === "expression")
    return (
      <g>
        <rect
          x="-32"
          y="-48"
          width="64"
          height="100"
          rx="7"
          stroke="#08090a"
          strokeWidth="2"
          fill="url(#rim)"
        />
        <rect
          x="-26"
          y="-44"
          width="49"
          height="86"
          rx="5"
          fill="url(#rubber)"
          stroke="#626973"
        />
        {seq(11).map((i) => (
          <rect
            key={i}
            x="-21"
            y={-37 + i * 7}
            width="38"
            height="4"
            rx="1"
            fill="#101315"
            stroke="#65696e"
            strokeWidth=".55"
          />
        ))}
        <rect
          x="24"
          y={38 - v * 78}
          width="7"
          height="6"
          rx="1"
          fill="#6babff"
        />
      </g>
    );
  if (t === "button")
    return (
      <g>
        <circle r="44" fill="#080b0d" />
        <circle r="41" fill="url(#steel)" />
        <circle r="35" fill="#171a20" />
        <circle
          r="31"
          cy={pressed || v ? 1 : -4}
          fill="url(#red)"
          stroke="#ff8f77"
          strokeWidth="1.1"
        />
        <path
          d={"M-22 " + (pressed || v ? -12 : -18) + "q22 -24 44 0"}
          fill="none"
          stroke="#ffe6d1"
          opacity=".48"
          strokeWidth="2.5"
        />
      </g>
    );
  if (output(t)) {
    const on = lit ?? Boolean(v);
    return (
      <g>
        <circle r="33" fill="url(#steel)" />
        <circle r="29" fill="#101214" />
        <circle
          r="25"
          fill={
            on ? (t === "led" ? "url(#glass)" : "url(#green)") : "url(#ledoff)"
          }
          stroke="#151818"
          strokeWidth="2"
        />
        {on && (
          <circle
            r="24"
            fill={t === "led" ? "#ff5b41" : "#69eb99"}
            opacity={0.12 + 0.4 * v}
            style={{ filter: "blur(8px)" }}
          />
        )}
        <ellipse
          cx="-6"
          cy="-12"
          rx="11"
          ry="5"
          transform="rotate(-24)"
          fill="#fff"
          opacity=".39"
        />
      </g>
    );
  }
  return (
    <g>
      <path
        d="M-22 -38H22L44 0L22 38H-22L-44 0Z"
        stroke="#050707"
        strokeWidth="2"
        fill="url(#metal)"
      />
      <circle r="31" fill="url(#steel)" stroke="#41454a" />
      <circle r="23" fill="#101318" />
      <circle r="18" fill="url(#metal)" />
      <g transform={"scale(1 " + (v ? -1 : 1) + ")"}>
        <path d="M-8 0L-12 34H12L8 0Z" fill="url(#metal)" stroke="#33383c" />
        <ellipse cy="33" rx="12" ry="10" fill="url(#steel)" stroke="#53585a" />
      </g>
    </g>
  );
});
export function valueText(c: Part) {
  const out = S.status.controls?.[c.id];
  if (output(c.type))
    return c.type === "pwm"
      ? out?.duty == null
        ? "—"
        : fmt(out.duty * 100) + "%"
      : out?.value == null
        ? "—"
        : out.value
          ? "High"
          : "Low";
  if (analog(c.type)) return fmt(+c.value * 100) + "%";
  if (c.type === "encoder") return (+c.value > 0 ? "+" : "") + c.value + " det";
  return c.type === "button"
    ? c.value
      ? "Pressed"
      : "Released"
    : c.value
      ? "On"
      : "Off";
}
export function Control({
  c,
  rack = false,
  disabled = false,
}: {
  c: Part;
  rack?: boolean;
  disabled?: boolean;
}) {
  const [down, press] = useState(false);
  const enc = c.type === "encoder",
    pot = analog(c.type),
    button = c.type === "button",
    out = output(c.type);
  const reading = S.status.controls?.[c.id];
  const v = out ? +(reading?.duty ?? reading?.value ?? 0) : +c.value;
  const step = (d: number, fine = false) => {
    if (pot || enc) operate(c, enc ? d : +c.value + d * (fine ? 0.001 : 0.01));
  };
  function start(e: React.PointerEvent<SVGGElement>) {
    if (
      disabled ||
      e.button !== 0 ||
      e.altKey ||
      e.ctrlKey ||
      (e.shiftKey && !pot) ||
      out
    )
      return;
    e.stopPropagation();
    e.preventDefault();
    if (!rack && ((!pot && !enc) || S.sel.includes(c.id))) select([c.id]);
    const base = +c.value,
      start = e.clientY;
    const node = e.currentTarget,
      box = node.getBoundingClientRect();
    const push =
      enc &&
      Math.hypot(
        e.clientX - box.x - box.width / 2,
        e.clientY - box.y - box.height / 2,
      ) <
        box.width * 0.15;
    press(true);
    if (button) operate(c, c.hold ? !c.value : true);
    else if (push) operate(c, true, true);
    else if (!pot && !enc) operate(c, !c.value);
    let last = 0,
      prev = 0;
    function move(ev: PointerEvent) {
      const dy = start - ev.clientY;
      if (pot) {
        const angle =
          (Math.atan2(
            ev.clientX - box.left - box.width / 2,
            box.top + box.height / 2 - ev.clientY,
          ) *
            180) /
          Math.PI;
        operate(
          c,
          c.circular && !ev.shiftKey
            ? (angle + 135) / 270
            : base + dy / (ev.shiftKey ? 1800 : 180),
        );
      } else if (enc && !push) {
        const q = Math.trunc(dy / (c.sensitivity || 12));
        if (q !== last && performance.now() - prev > 24) {
          operate(c, clamp(q - last, -128, 128));
          last = q;
          prev = performance.now();
        }
      }
    }
    function end() {
      press(false);
      if (button && !c.hold) operate(c, false);
      if (push) operate(c, false, true);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("blur", end);
      window.removeEventListener("pointercancel", end);
    }
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("blur", end);
    window.addEventListener("pointercancel", end);
  }
  return (
    <g
      className={
        "control " +
        (!disabled && !out ? (pot || enc ? "adjust" : "clickable") : "")
      }
      tabIndex={disabled || out ? undefined : 0}
      role={pot ? "slider" : "button"}
      aria-label={c.label}
      aria-valuenow={pot ? +c.value * 100 : undefined}
      onPointerDown={start}
      onWheel={(e) => {
        if (!disabled && (pot || enc)) {
          e.stopPropagation();
          step(-Math.sign(e.deltaY), e.shiftKey);
        }
      }}
      onDoubleClick={(e) => {
        if (!disabled) {
          e.stopPropagation();
          if (pot) numeric(c);
        }
      }}
      onKeyDown={(e) => {
        if (e.key.startsWith("Arrow")) {
          e.preventDefault();
          step(["ArrowUp", "ArrowRight"].includes(e.key) ? 1 : -1, e.shiftKey);
        }
        if (!e.repeat && ["Enter", " "].includes(e.key)) {
          e.preventDefault();
          if (pot) numeric(c);
          else if (enc || button) operate(c, true, enc);
          else operate(c, !c.value);
        }
      }}
      onKeyUp={(e) => {
        if ((enc || button) && ["Enter", " "].includes(e.key))
          operate(c, false, enc);
      }}
    >
      <title>
        {c.label +
          " · " +
          valueText(c) +
          (enc
            ? " · Drag to turn, press center to push"
            : pot
              ? " · Drag ↑↓ · Shift for fine · Double-click to type"
              : "")}
      </title>
      <circle r="55" fill="transparent" />
      <Art kind={c.type} v={v} pressed={down} />
    </g>
  );
}

// Seed3 top face in 0.1 mm. All pin contacts are interactive overlays in Bench.
export const Seed3 = memo(function Seed3({ detail }: { detail: boolean }) {
  const traces = seq(12)
    .map((i) => "M" + (48 - i * 7) + " -45l-17 -18h-92l-12 12v28")
    .join(" ");
  return (
    <g className="pcb">
      <rect x="-255" y="-87" width="510" height="182" rx="6" fill="#090b0d" />
      <rect
        x="-255"
        y="-90"
        width="510"
        height="180"
        rx="6"
        fill="url(#pcb)"
        stroke="#555b5c"
        strokeWidth="1.6"
      />
      <path d="M-250 -62H250M-250 62H250" stroke="#686657" strokeWidth=".7" />
      <g stroke="#756956" fill="none" opacity=".52">
        <path d={traces} />
        {seq(13).map((i) => (
          <path
            key={i}
            d={`M-60 ${-39 + i * 6}h-58l-12 12h-28M60 ${-39 + i * 6}h27l12 12h32`}
          />
        ))}
      </g>
      <g fill="#bcb3a0">
        {seq(20).map((i) => (
          <g key={i} transform={`translate(${(i - 9.5) * 25.4} 0)`}>
            <circle r="1.25" cy="-58" />
            <circle r="1.25" cy="58" />
          </g>
        ))}
      </g>
      {[-204, -76, 36].map((x, j) => {
        const w = [56, 78, 102][j],
          h = [56, 120, 102][j];
        return (
          <g key={x} transform={`translate(${x} ${j === 0 ? -21 : 0})`}>
            {j !== 1 &&
              [0, 90, 180, 270].map((a) => (
                <path
                  key={a}
                  transform={`rotate(${a})`}
                  d={`M${-w / 2 + 4} ${-h / 2 - 2}h${w - 8}`}
                  stroke="#c5b99f"
                  strokeDasharray="1.9 2.1"
                  strokeWidth="6"
                />
              ))}
            <rect
              x={-w / 2 - 1}
              y={-h / 2}
              width={w + 2}
              height={h + 3}
              rx="3"
              fill="#090b0c"
            />
            <rect
              x={-w / 2}
              y={-h / 2}
              width={w}
              height={h}
              fill="url(#chip)"
              rx="2"
              stroke="#484747"
            />
            <circle cx={-w / 2 + 6} cy={-h / 2 + 6} r="2" fill="#4b4f52" />
            <text
              textAnchor="middle"
              fontFamily="var(--mono)"
              fill="#9b9ea1"
              fontSize={j === 0 ? 7 : 11}
              y="-1"
            >
              {["TAC5242", "SDRAM", "STM32"][j]}
            </text>
            <text
              textAnchor="middle"
              fontFamily="var(--mono)"
              fill="#757a7d"
              fontSize="6.5"
              y="12"
            >
              {["", "64 MB", "H750IBK6"][j]}
            </text>
          </g>
        );
      })}
      <g fill="#d9dbd8" fontWeight="600" fontSize="7">
        {[-1, 1].map((s) => (
          <g key={s} transform={`translate(116 ${s * 30})`}>
            <rect
              x="-15"
              y="-21"
              width="32"
              height="42"
              rx="4"
              fill="url(#metal)"
              stroke="#111"
            />
            <rect
              x="-10"
              y="-16"
              width="20"
              height="32"
              rx="8"
              fill="#d6dad9"
              stroke="#989ea0"
            />
            <text transform="rotate(-90)" y="-19" textAnchor="middle">
              {s === 1 ? "RESET" : "BOOT"}
            </text>
          </g>
        ))}
        <text
          transform="translate(-24,0) rotate(-90)"
          fontSize="13"
          textAnchor="middle"
        >
          Daisy Seed3
        </text>
        <text x="153" y="-14">
          USER
        </text>
        <text x="153" y="24">
          PWR
        </text>
        <text x="-247" y="-50">
          20
        </text>
        <text x="-247" y="59">
          21
        </text>
        <text x="238" y="-50">
          1
        </text>
        <text x="236" y="59">
          40
        </text>
      </g>
      <rect x="144" y="15" width="8" height="10" fill="#bba477" />
      <rect
        x="174"
        y="-52"
        width="26"
        height="104"
        rx="2"
        fill="#0a0c0d"
        stroke="#8a877c"
      />
      {[181, 193].map((x) =>
        seq(7).map((i) => (
          <circle
            key={x + i + "pad" + i}
            cx={x}
            cy={i * 14 - 42}
            r="4.8"
            fill="#171717"
            stroke="url(#gold)"
            strokeWidth="2.2"
          />
        )),
      )}
      <path
        d="M204 -42h53q11 0 11 11v62q0 11-11 11h-53z"
        fill="url(#steel)"
        stroke="#101214"
        strokeWidth="2"
      />
      <rect
        x="256"
        y="-41"
        width="13"
        height="82"
        rx="6"
        fill="url(#metal)"
        stroke="#777"
      />
      <path
        d="M263 -32v64"
        stroke="#27292a"
        strokeWidth="5"
        strokeLinecap="round"
      />
      <text
        transform="translate(236,0) rotate(-90)"
        fill="#42464b"
        fontSize="9"
        textAnchor="middle"
      >
        USB-C
      </text>
      {detail &&
        [-1, 1].map((s) =>
          seq(6).map((i) => (
            <Passive
              key={s * 10 + i}
              x={-222 + i * 18}
              y={s === 1 ? 47 : 26}
              a={90}
            />
          )),
        )}
      {seq(5).map((i) => (
        <Passive key={i} x={-146} y={-46 + i * 14} />
      ))}
    </g>
  );
});
