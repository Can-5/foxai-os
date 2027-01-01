// What the site promises without a browser: node tests/site.mjs
// The sums of the download check, its list of releases, and the page without scripts.
import crypto from "node:crypto";
import fs from "node:fs";
const read = (f) => fs.readFileSync(new URL("../site/" + f, import.meta.url), "utf8");
let failed = 0, out;
const is = (what, want, got) => { const ok = want === got; failed += !ok; console.log(`  ${ok ? "PASS" : "FAIL"}: ${what}${ok ? "" : ` (beklenen '${want}', gelen '${got}')`}`); };

globalThis.postMessage = (m) => { out = m; };
(0, eval)(read("sha256.js").replace('"use strict";', "") + ";globalThis.look = onmessage");
const wrong = [];
// Around the ends of a block and of a piece.
for (const n of [0, 1, 55, 56, 63, 64, 65, 119, 120, 8388607, 8388608, 8388609]) {
  const data = crypto.randomBytes(n);
  await look({ data: new Blob([data]) });
  if (out.sum !== crypto.createHash("sha256").update(data).digest("hex")) wrong.push(n);
}
is("toplamlar doğru", "", wrong.join());

const page = read("index.html"), script = read("iz.js");
const newest = script.match(/NEWEST = "([^"]+)"/)[1];
is("indirme düğmeleri denetlenen sürümü söylüyor", 2, page.split(`FoxAI OS ${newest}`).length - 1);
is("her sürümün toplamı 64 hane", 0, [...script.matchAll(/^ {4}"?([0-9a-f]{20,})"?: "/gm)].filter((m) => m[1].length !== 64).length);
const hidden = page.match(/<noscript><style>(.*?)<\/style>/)[1];
is("betiksiz sayfada ölü düğme yok", true, [".check .actions", "#modem", ".paper", ".demo-side"].every((s) => hidden.includes(s)));
const files = [...page.matchAll(/(?:src|srcset|href)="([a-z][^":]*)"/g)].map((m) => m[1]).filter((f) => !fs.existsSync(new URL("../site/" + f, import.meta.url)));
is("sayfanın dosyaları yerinde", "", files.join());
console.log(failed ? "== site: KALDI" : "== site: GEÇTİ");
process.exit(failed ? 1 : 0);
