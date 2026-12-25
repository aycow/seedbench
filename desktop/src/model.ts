export type Point = { x: number; y: number };
export type Kind =
  | "pot"
  | "expression"
  | "button"
  | "toggle"
  | "encoder"
  | "led"
  | "pwm"
  | "input"
  | "output"
  | "adc";
export type Wire = {
  pin: string;
  color: string;
  points: Point[];
  orthogonal?: boolean;
};
export type Part = Point & {
  id: string;
  label: string;
  type: Kind;
  wires: Wire[];
  value: number | boolean;
  rotation: number;
  initial: number | boolean;
  edge?: number;
  hold?: boolean;
  key?: string;
  sensitivity?: number;
  low?: boolean;
  circular?: boolean;
};
export type Board = "seed3" | "seed2-dfm";
export const boardNames = { seed3: "Daisy Seed3", "seed2-dfm": "Seed2 DFM" };
export type Project = {
  version: 1;
  board: Board;
  name: string;
  firmware: string;
  hash: string;
  audioFile: string;
  parts: Part[];
  frames: number;
  blocks: number;
  tail: number;
  view: "Functional" | "Physical";
  grid: boolean;
  help: string;
  prefs?: { library: boolean; rack: boolean; marking: boolean; mode: string };
};
export type Pin = Point & {
  pad: string;
  id: string;
  alt: string;
  gpio: string;
  analog: string;
  limit: string;
};
export type Meta = {
  pads: string[];
  ports: string[];
  analog: number[];
  channels: number[];
};
export const emptyMeta: Meta = {
  pads: [],
  ports: [],
  analog: [],
  channels: [],
};
export const palette = [
  "#50d5c5",
  "#efa957",
  "#b396fa",
  "#69aefa",
  "#fa807c",
  "#a4d477",
  "#ef8fce",
];
export const kinds: Record<Kind, string> = {
  pot: "Potentiometer",
  expression: "Expression",
  adc: "ADC source",
  button: "Push button",
  toggle: "Toggle",
  encoder: "Encoder",
  input: "Digital in",
  led: "LED",
  pwm: "PWM monitor",
  output: "Digital out",
};
export const groups: [string, Kind[]][] = [
  ["Analog", ["pot", "expression", "adc"]],
  ["Digital", ["button", "toggle", "encoder", "input"]],
  ["Indicators", ["led", "pwm", "output"]],
];
export const analog = (t: Kind) => groups[0][1].includes(t);
export const output = (t: Kind) => groups[2][1].includes(t);
export const clamp = (n: number, min: number, max: number) =>
  Math.max(min, Math.min(max, n));
export const snap = (n: number, enabled: boolean) =>
  enabled ? Math.round(n / 12) * 12 : n;
export const leaf = (path: string) => path.split(/[\\/]/).pop() || "";
export const fmt = (v?: number) =>
  v == null ? "—" : v.toLocaleString("en-US", { maximumFractionDigits: 2 });
export const bytes = (n?: number) =>
  n == null
    ? "—"
    : n >= 1048576
      ? fmt(n / 1048576) + " MiB"
      : n >= 1024
        ? fmt(n / 1024) + " KiB"
        : n + " B";
export const hex = (n: number) =>
  "0x" + n.toString(16).toUpperCase().padStart(8, "0");
export const copy = <T>(x: T): T => structuredClone(x);
export function component(
  type: Kind,
  id: string,
  x: number,
  y: number,
  label = kinds[type],
  pins: string[] = [],
  color = 0,
): Part {
  const value = analog(type) ? 0.5 : type === "encoder" ? 0 : false;
  return {
    type,
    id,
    label,
    x,
    y,
    value,
    initial: value,
    rotation: 0,
    wires: Array.from({ length: type === "encoder" ? 3 : 1 }, (_, i) => ({
      pin: pins[i] || "",
      color: palette[(color + i) % palette.length],
      points: [],
    })),
  };
}
export const examples = [
  [
    "Gain & bypass",
    "controls",
    "Turn Gain and move the pedal. Bypass restores unity and lights the on-board LED. Push the encoder to zero the step, then turn it clockwise.",
  ],
  [
    "Stereo passthrough",
    "passthrough",
    "Render the plucked stereo input. Compare the two tracks after the 96-frame digital delay.",
  ],
  [
    "Potentiometer gain",
    "controls",
    "Adjust A0. The pedal starts at full scale and the firmware step starts at half gain.",
  ],
  [
    "Button bypass",
    "controls",
    "Hold B to send D0 low for unity gain. Release it to return to the scaled signal.",
  ],
  [
    "Biquad filter",
    "biquad",
    "Render the clip and compare the input and output spectra. This filter has fixed coefficients.",
  ],
  [
    "SDRAM delay",
    "delay",
    "The firmware adds 256 frames in external SDRAM. Zoom into the onset and inspect the memory profile.",
  ],
  [
    "Reverb",
    "reverb",
    "Play the stereo plucks through the firmware feedback network. The offline render includes a one-second tail.",
  ],
];
export function example(i = 0): Project {
  const [name, fw, help] = examples[i];
  const add = component;
  const pedal = add("expression", "pedal", -420, 0, "Expression", ["A1"], 3);
  pedal.initial = pedal.value = 1;
  const button = add("button", "mute", 420, 204, "Mute", ["D1"], 4);
  button.key = "M";
  const bypass = add(
    i === 3 ? "button" : "toggle",
    "bypass",
    -420,
    204,
    "Bypass",
    ["D0"],
    1,
  );
  bypass.key = "B";
  const parts =
    fw === "controls"
      ? [
          add("pot", "gain", -420, -204, "Gain", ["A0"]),
          pedal,
          bypass,
          add("led", "signal", 420, -204, "Signal", ["D5"], 5),
          add("encoder", "dial", 420, 0, "Encoder", ["D2", "D3", "D4"], 2),
          button,
        ]
      : [];
  // Approach the two rows from their outside edges.
  if (parts.length) {
    const positions = [
      [-420, 0],
      [-420, 204],
      [420, 204],
      [-420, -204],
      [420, -204],
      [420, 0],
    ];
    parts.forEach((c, i) => {
      [c.x, c.y] = positions[i];
    });
  }
  // The controls firmware also reads D1 and the encoder push line. Keep
  // those switches wired and released even in the introductory layouts.
  return {
    version: 1,
    board: "seed3",
    name,
    firmware: "example:" + fw,
    hash: "",
    audioFile: "demo",
    parts,
    frames: 512,
    blocks: 4,
    tail: fw === "delay" ? 352 : fw === "reverb" ? 48000 : 96,
    view: "Functional",
    grid: true,
    help,
  };
}
const alts = [
  "USB HS ID · UART5 RX",
  "SDMMC D3 · USART3 RX",
  "SDMMC D2 · USART3 TX",
  "SDMMC D1 · I²S CKIN",
  "SDMMC D0 · UART5 CTS",
  "SDMMC CMD · UART5 RX",
  "SDMMC CK · UART5 TX",
  "SPI1 NSS · I²S1 WS",
  "SPI1 SCK · I²S1 CK",
  "SPI1 MISO · UART7 TX",
  "SPI1 MOSI · UART5 RX",
  "I²C1 SCL · UART4 RX",
  "I²C1 SDA · UART4 TX",
  "USART1 TX · I²C1 SCL",
  "USART1 RX · I²C1 SDA",
  "SAI2 FS B",
  "USART2 RX",
  "TIM3 CH4",
  "SPI1 MOSI",
  "SPI1 MISO",
  "GPIO",
  "I²S1 MCK",
  "DAC2 · SPI1 SCK",
  "DAC1 · SPI1 NSS",
  "SAI2 MCLK B",
  "SAI2 SD B",
  "SAI2 SD A",
  "SAI2 FS B",
  "SAI2 SCK B",
  "USB HS D−",
  "USB HS D+",
  "SPI2 MISO",
  "SPI2 MOSI",
];
export function pins(m: Meta, board: Board = "seed2-dfm"): Pin[] {
  if (board === "seed3") {
    // Top side, USB-C on the right. Pin numbers increase counterclockwise.
    const list = pins(m);
    const special: Record<number, string> = {
      16: "IN L",
      17: "IN R",
      18: "OUT L",
      19: "OUT R",
      20: "AGND",
      21: "3V3 A",
      38: "3V3 D",
      39: "VIN",
      40: "DGND",
    };
    const pads = Array.from({ length: 40 }, (_, i) => {
      const n = i + 1,
        digit = n <= 15 ? n - 1 : n - 7;
      const name = special[n],
        base = name
          ? {
              gpio: name,
              id: "",
              analog: "",
              alt: name,
              limit: "Reference only",
            }
          : list.find((p) => p.id === "D" + digit)!;
      return {
        ...base,
        pad: String(n),
        x: (n <= 20 ? 10.5 - n : n - 30.5) * 25.4,
        y: n <= 20 ? -76.2 : 76.2,
      };
    });
    return [...pads, { ...list[list.length - 1], x: 148, y: -18 }];
  }
  const all: Pin[] = [];
  // Datasheet pin face. Coordinates are tenths of a millimetre.
  for (const bank of "ABCDE")
    for (let i = 0; i < 10; i++) {
      const side = bank === "C" || bank === "D",
        j = (i % 5) - 2,
        r = i < 5 ? -6.35 : 6.35;
      const pad = bank + (i + 1),
        d = m.pads.indexOf(pad),
        a = m.analog.indexOf(d);
      const x = side ? -235 - r : (bank === "B" ? 165 : 235) - j * 12.7;
      const y =
        (bank === "D" || bank === "E" ? 100 : -100) + (side ? -j * 12.7 : r);
      const analog = a < 0 ? "" : "A" + a;
      const id = d < 0 ? "" : "D" + d;
      const name =
        bank === "A"
          ? [
              "VIN",
              "VIN",
              "3V3 D",
              "3V3 D",
              "3V3 A",
              "GND",
              "GND",
              "GND",
              "GND",
              "GND",
            ][i]
          : ["IN L", "IN R", "VCOM", "OUT L−", "OUT L+", "OUT R+", "OUT R−"][i];
      all.push({
        pad,
        x,
        y,
        id,
        gpio: d < 0 ? name : "P" + m.ports[d],
        analog,
        alt:
          d < 0
            ? name
            : [a < 0 ? "" : "ADC1 CH" + m.channels[a], alts[d]]
                .filter(Boolean)
                .join(" · "),
        limit:
          d < 0
            ? "Reference only"
            : [17, 18, 21, 22, 23].includes(d)
              ? "3.3 V I/O"
              : "5 V tolerant digital I/O",
      });
    }
  all.push({
    x: -106,
    y: -72,
    id: "LED",
    pad: "LED",
    gpio: "PC7",
    analog: "",
    alt: "On-board indicator",
    limit: "Observation only",
  });
  return all;
}
export const pinFor = (list: Pin[], name: string) =>
  name ? list.find((p) => p.id === name || p.analog === name) : undefined;
export const compatible = (
  p: Part,
  pin: Pin,
  parts: Part[],
  list: Pin[],
  index: number,
) => {
  if (!pin.id) return "Reference only · no GPIO mapping";
  if (analog(p.type) && !pin.analog) return "Requires an ADC input";
  if (pin.id === "LED" && !output(p.type))
    return "The onboard LED is read-only";
  const clash = parts.find((c) =>
    c.wires.some(
      (w, i) =>
        (p.id !== c.id || i !== index) && pinFor(list, w.pin)?.id === pin.id,
    ),
  );
  return clash ? "In use by " + clash.label : "";
};
export function panel(p: Project) {
  const controls: Record<string, unknown>[] = p.parts
    .filter((c) => c.wires.every((w) => w.pin))
    .map((c) => {
      const { id, type, wires } = c;
      if (type === "encoder")
        return {
          id,
          type,
          a: wires[0].pin,
          b: wires[1].pin,
          push: wires[2].pin,
          edge_ms: c.edge ?? 3,
        };
      return {
        id,
        type,
        pin: wires[0].pin,
        ...(output(type) ? {} : { initial: c.value }),
        ...(c.low === undefined ? {} : { active_low: c.low }),
      };
    });
  if (
    !controls.some((c) => c.pin === "LED") &&
    !p.parts.some((c) => c.id === "BoardLED")
  )
    controls.push({ id: "BoardLED", type: "led", pin: "LED" });
  return { version: 1, controls };
}
export function validateProject(p: Project, list: Pin[]) {
  if (
    !p ||
    p.version !== 1 ||
    (p.board !== "seed2-dfm" && p.board !== "seed3") ||
    typeof p.name !== "string" ||
    !Array.isArray(p.parts) ||
    p.parts.length > 64 ||
    typeof p.hash !== "string" ||
    typeof p.help !== "string" ||
    ![64, 128, 256, 512, 1024, 2048, 4096].includes(p.frames) ||
    !Number.isInteger(p.blocks) ||
    p.blocks < 1 ||
    p.blocks > 16 ||
    !Number.isInteger(p.tail) ||
    p.tail < 0 ||
    p.tail > 48000 ||
    !["Physical", "Functional"].includes(p.view)
  )
    throw Error("Invalid project settings or version");
  const ids = new Set<string>();
  for (const c of p.parts) {
    if (
      typeof c.id !== "string" ||
      typeof c.type !== "string" ||
      (c.key !== undefined &&
        (typeof c.key !== "string" || c.key.length > 1)) ||
      !Object.hasOwn(kinds, c.type) ||
      !/^[a-zA-Z][\w-]{0,47}$/.test(c.id) ||
      ids.has(c.id) ||
      typeof c.label !== "string" ||
      c.label.length > 48 ||
      !Number.isFinite(c.x + c.y + c.rotation) ||
      !Array.isArray(c.wires) ||
      c.wires.length !== (c.type === "encoder" ? 3 : 1)
    )
      throw Error("Invalid component");
    ids.add(c.id);
    if (
      (c.sensitivity !== undefined &&
        (!Number.isInteger(c.sensitivity) ||
          c.sensitivity < 1 ||
          c.sensitivity > 100)) ||
      (c.edge !== undefined &&
        (!Number.isInteger(c.edge) || c.edge < 1 || c.edge > 100))
    )
      throw Error("Invalid encoder settings");
    if (
      analog(c.type)
        ? ![c.value, c.initial].every(
            (v) => typeof v === "number" && v >= 0 && v <= 1,
          )
        : c.type === "encoder"
          ? !Number.isInteger(c.value)
          : typeof c.value !== "boolean"
    )
      throw Error("Invalid control value");
    c.wires.forEach((w, i) => {
      const pin = pinFor(list, w.pin);
      if (
        typeof w.pin !== "string" ||
        (w.pin && (!pin || compatible(c, pin, p.parts, list, i))) ||
        !/^#[a-f0-9]{6}$/i.test(w.color) ||
        !Array.isArray(w.points) ||
        w.points.length > 128 ||
        w.points.some((t) => !Number.isFinite(t.x + t.y))
      )
        throw Error("Invalid wiring on " + c.label);
    });
  }
}
export function terminal(p: Part, i: number): Point {
  const r = (p.rotation * Math.PI) / 180;
  const dx = p.x < 0 ? 60 : -60,
    dy = p.type === "encoder" ? (i - 1) * 17 : 0;
  return {
    x: p.x + dx * Math.cos(r) - dy * Math.sin(r),
    y: p.y + dy * Math.cos(r) + dx * Math.sin(r),
  };
}
export function route(a: Point, b: Point, w: Wire) {
  if (
    !w.orthogonal &&
    !w.points.length &&
    "pad" in b &&
    /^\d+$/.test(String(b.pad))
  ) {
    const side = Math.sign(b.y),
      offset = side * (Math.abs(a.y) > 110 ? 128 : 74);
    if (Math.sign(a.y) === -side && Math.abs(a.y) > 110)
      return `M${a.x} ${a.y} C${a.x * 0.78} ${a.y} ${a.x * 0.88} ${b.y} ${b.x} ${b.y}`;
    return `M${a.x} ${a.y} C${a.x * 0.75} ${a.y} ${b.x} ${b.y + offset} ${b.x} ${b.y}`;
  }
  const stops = [a, ...w.points, b];
  let d = "M" + a.x + "," + a.y;
  for (let i = 1; i < stops.length; i++) {
    const s = stops[i - 1],
      t = stops[i],
      mid = (s.x + t.x) / 2;
    d += w.orthogonal
      ? " H" + mid + " V" + t.y + " H" + t.x
      : " C" + mid + " " + s.y + " " + mid + " " + t.y + " " + t.x + " " + t.y;
  }
  return d;
}
export function sector(x: number, y: number, n: number) {
  if (Math.hypot(x, y) < 42) return -1;
  return (
    Math.round(((Math.atan2(y, x) + Math.PI * 2.5) * n) / (2 * Math.PI)) % n
  );
}
export const radialCenter = (x: number, y: number, w: number, h: number) => ({
  x: clamp(x, 149, w - 149),
  y: clamp(y, 149, h - 149),
});
export function fit(points: Point[], width: number, height: number, pad = 90) {
  const xs = points.map((p) => p.x),
    ys = points.map((p) => p.y);
  const l = Math.min(...xs),
    r = Math.max(...xs),
    t = Math.min(...ys),
    b = Math.max(...ys);
  const z = clamp(
    Math.min(width / (r - l + 2 * pad), height / (b - t + 2 * pad)),
    0.18,
    3,
  );
  return { x: (-(l + r) * z) / 2, y: (-(t + b) * z) / 2, z };
}
