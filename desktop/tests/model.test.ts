import assert from "node:assert/strict";
import { test } from "node:test";
import {
  example,
  fit,
  sector,
  radialCenter,
  pins,
  compatible,
  panel,
  pinFor,
  copy,
  validateProject,
  route,
  terminal,
} from "../src/model";
import { spectrum, peak } from "../src/spectrum";
import { spawnSync } from "node:child_process";
const response = spawnSync(
  process.platform === "win32" ? "python" : "python3",
  ["scripts/desktop_host.py"],
  { cwd: "..", input: '{"op":"info"}\n', encoding: "utf8" },
);
const list = pins(JSON.parse(response.stdout).result);
test("DFM footprint, pads and aliases", () => {
  assert.equal(list.length, 51);
  assert.equal(new Set(list.map((p) => p.pad)).size, 51);
  assert.equal(list.filter((p) => p.analog).length, 14);
  assert.equal(pinFor(list, "A3")?.id, "D18");
  assert.equal(pinFor(list, "D0")?.pad, "D9");
  assert.ok(Math.abs(list[0].x - list[10].x - 70) < 1e-9);
  assert.equal(list[0].y + 200, list[40].y);
  assert.equal(pinFor(list, "A0")?.gpio, "PC0");
});
test("Examples feed M14 controls and enforce exclusive mappings", () => {
  for (let i = 0; i < 7; i++) {
    const p = example(i);
    validateProject(p, list);
    if (p.firmware === "example:controls")
      for (const id of ["mute", "dial"])
        assert.ok(p.parts.find((part) => part.id === id));
    const r = spawnSync(
      process.platform === "win32" ? "python" : "python3",
      [
        "-c",
        "import sys,json;from hardware.board import validate;validate(json.load(sys.stdin))",
      ],
      { cwd: "..", input: JSON.stringify(panel(p)) },
    );
    assert.equal(r.status, 0);
  }
  const p = example(),
    c = p.parts[0];
  assert.match(compatible(c, pinFor(list, "D0")!, p.parts, list, 0), /ADC/);
  assert.match(compatible(c, pinFor(list, "A1")!, p.parts, list, 0), /In use/);
  assert.equal(compatible(c, pinFor(list, "A3")!, p.parts, list, 0), "");
  const q = copy(p);
  q.parts[0].wires[0].pin = "A1";
  assert.throws(() => validateProject(q, list));
  q.version = 3 as 1;
  assert.throws(() => validateProject(q, list));
});
test("Radial collision and angular hit regions", () => {
  assert.deepEqual(radialCenter(0, 850, 1536, 864), { x: 149, y: 715 });
  assert.equal(sector(20, 10, 6), -1);
  for (let n = 4; n <= 8; n++)
    for (let i = 0; i < n; i++)
      assert.equal(
        sector(
          Math.sin((2 * Math.PI * i) / n) * 112,
          -Math.cos((2 * Math.PI * i) / n) * 112,
          n,
        ),
        i,
      );
});
test("Moving and rotating terminals retains routing geometry", () => {
  const p = example(),
    c = p.parts[0];
  c.rotation = 90;
  assert.equal(terminal(c, 0).y, c.y + 60);
  const a = terminal(c, 0),
    b = pinFor(list, "A0")!;
  assert.match(route(a, b, c.wires[0]), /C/);
  assert.match(route(a, b, { ...c.wires[0], orthogonal: true }), /H.*V/);
  const v = fit(p.parts, 1120, 478, 98);
  for (const part of p.parts) assert.ok((Math.abs(part.y) + 84) * v.z < 239);
});
test("Hann FFT and signed stereo peak", () => {
  const pcm = new Int16Array(4096);
  for (let i = 0; i < 2048; i++)
    pcm[i * 2] = Math.round(16384 * Math.sin((2 * Math.PI * 32 * i) / 2048));
  const bins = spectrum(pcm, 0);
  assert.equal(bins.indexOf(Math.max(...bins)), 32);
  assert.ok(Math.abs(bins[32] + 6.02) < 0.01);
  assert.deepEqual(peak(pcm, 0, 2048), [0.5, 0]);
});

test("Default Seed3 exposes both headers, no DFM-only terminals",()=>{
 const p=example();
 assert.equal(p.board,"seed3");
 const pads=pins(JSON.parse(response.stdout).result,p.board);
 assert.equal(pads.length,41);
 assert.equal(pads.filter(x=>x.analog).length,12);
 assert.equal(pads.filter(x=>x.id.startsWith("D")).length,31);
 for(const [id,number,port] of [["D0","1","PB12"],["A0","22","PC0"],["A11","35","PA2"],["D30","37","PB15"]]){
 const contact=pinFor(pads,id)!;
 assert.equal(contact.pad,number); assert.equal(contact.gpio,port);
 }
 assert.equal(pads[0].x,pads[39].x);
 assert.equal(pads[20].y-pads[19].y,152.4);
 validateProject(p,pads);
 p.parts[0].wires[0].pin="A13";
 assert.throws(()=>validateProject(p,pads));
 p.board="seed2-dfm"; validateProject(p,list);
});

