import {example,panel} from "../src/model";
import {writeFileSync} from "node:fs";
const p=example();
p.board="seed2-dfm";
writeFileSync("../out/trial-fixture.json",JSON.stringify({p,panel:panel(p)}));
