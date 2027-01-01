// SHA-256 of a large file, in pieces and off the page's own thread. The
// browser's crypto.subtle wants the whole file in memory at once.
"use strict";
const K = new Uint32Array(64), START = new Uint32Array(8);
{
  // The constants are the first bits of the roots of the first primes.
  const part = (x) => Math.floor((x - Math.floor(x)) * 2 ** 32);
  for (let n = 2, i = 0; i < 64; n++) {
    let prime = true;
    for (let d = 2; d * d <= n; d++) if (n % d === 0) { prime = false; break; }
    if (!prime) continue;
    if (i < 8) START[i] = part(Math.sqrt(n));
    K[i++] = part(Math.cbrt(n));
  }
}
// Signed, so that every step stays a small whole number for the browser.
const state = new Int32Array(8), w = new Int32Array(64), k = new Int32Array(K);

function blocks(data) {
  let a = state[0], b = state[1], c = state[2], d = state[3], e = state[4], f = state[5], g = state[6], h = state[7];
  for (let at = 0; at < data.length; at += 64) {
    for (let i = 0; i < 16; i++) {
      const p = at + i * 4;
      w[i] = (data[p] << 24) | (data[p + 1] << 16) | (data[p + 2] << 8) | data[p + 3];
    }
    for (let i = 16; i < 64; i++) {
      const x = w[i - 15], y = w[i - 2];
      const s0 = ((x >>> 7) | (x << 25)) ^ ((x >>> 18) | (x << 14)) ^ (x >>> 3);
      const s1 = ((y >>> 17) | (y << 15)) ^ ((y >>> 19) | (y << 13)) ^ (y >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) | 0;
    }
    const a0 = a, b0 = b, c0 = c, d0 = d, e0 = e, f0 = f, g0 = g, h0 = h;
    for (let i = 0; i < 64; i++) {
      const s1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const t1 = (h + s1 + ((e & f) ^ (~e & g)) + k[i] + w[i]) | 0;
      const s0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const t2 = (s0 + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      h = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    a = (a + a0) | 0; b = (b + b0) | 0; c = (c + c0) | 0; d = (d + d0) | 0;
    e = (e + e0) | 0; f = (f + f0) | 0; g = (g + g0) | 0; h = (h + h0) | 0;
  }
  state.set([a, b, c, d, e, f, g, h]);
}

function end(rest, size) {
  const last = new Uint8Array(rest.length < 56 ? 64 : 128);
  last.set(rest);
  last[rest.length] = 0x80;
  const view = new DataView(last.buffer);
  view.setUint32(last.length - 8, Math.floor(size / 2 ** 29));
  view.setUint32(last.length - 4, (size * 8) >>> 0);
  blocks(last);
  return [...state].map((n) => (n >>> 0).toString(16).padStart(8, "0")).join("");
}

let turn = 0;
onmessage = async ({ data: file }) => {
  const mine = ++turn, PIECE = 8 * 1024 * 1024;
  state.set(START);
  try {
    let at = 0, rest = new Uint8Array(0);
    for (; at < file.size; at += PIECE) {
      const piece = new Uint8Array(await file.slice(at, at + PIECE).arrayBuffer());
      if (mine !== turn) return;
      // Only the last piece can be uneven.
      const whole = piece.length - (piece.length % 64);
      blocks(piece.subarray(0, whole));
      rest = piece.subarray(whole);
      postMessage({ part: Math.min(1, (at + piece.length) / file.size) });
    }
    postMessage({ sum: end(rest, file.size) });
  } catch {
    if (mine === turn) postMessage({ failed: true });
  }
};
