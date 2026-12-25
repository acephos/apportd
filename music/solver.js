// Warm persistent YouTube signatureCipher & n-parameter decipherer for apportd-music & apportd-yt.
// Caches the preprocessed solver JS on disk so subsequent startups skip loading the AST parser
// (~40 ms boot, ~30 MB RSS instead of ~1.6 s / 240 MB) and solves challenges in ~0.4 ms.
const LIB_PATH = "/usr/lib/python3.14/site-packages/yt_dlp_ejs/yt/solver/lib.min.js";
const CORE_PATH = "/usr/lib/python3.14/site-packages/yt_dlp_ejs/yt/solver/core.min.js";

let compiled = null;
let sts = 0;

function loadPlayerFile(path) {
  const cachePath = path + ".compiled.json";
  try {
    const cached = JSON.parse(Deno.readTextFileSync(cachePath));
    if (cached && cached.code && typeof cached.sts === "number") {
      const out = {};
      new Function("_result", cached.code)(out);
      compiled = out;
      sts = cached.sts;
      return { ok: !!(out.sig || out.n), sts, cached: true };
    }
  } catch (_) {}

  // Cold path (once per YouTube player version): run yt_dlp_ejs AST preprocessor and cache result
  const jsText = Deno.readTextFileSync(path);
  const m = jsText.match(/signatureTimestamp:(\d+)/);
  sts = m ? parseInt(m[1], 10) : 0;
  const libCode = Deno.readTextFileSync(LIB_PATH);
  const coreCode = Deno.readTextFileSync(CORE_PATH);
  const jsc = new Function(libCode + "\nObject.assign(globalThis, lib);\n" + coreCode + "\nreturn jsc;")();
  const res = jsc({ type: "player", player: jsText, requests: [], output_preprocessed: true });
  if (!res || !res.preprocessed_player) {
    return { ok: false, err: res && res.error ? String(res.error) : "preprocess failed" };
  }
  try {
    Deno.writeTextFileSync(cachePath, JSON.stringify({ sts, code: res.preprocessed_player }));
  } catch (_) {}
  const out = {};
  new Function("_result", res.preprocessed_player)(out);
  compiled = out;
  return { ok: !!(out.sig || out.n), sts, cached: false };
}

function solve(req) {
  if (!compiled) return { id: req.id || 0, ok: false, err: "no player loaded" };
  const sigs = {};
  const ns = {};
  try {
    if (Array.isArray(req.sigs) && compiled.sig) {
      for (const s of req.sigs) {
        if (typeof s === "string" && s.length > 0) sigs[s] = String(compiled.sig(s));
      }
    }
    if (Array.isArray(req.ns) && compiled.n) {
      for (const n of req.ns) {
        if (typeof n === "string" && n.length > 0) ns[n] = String(compiled.n(n));
      }
    }
    return { id: req.id || 0, ok: true, sigs, ns };
  } catch (e) {
    return { id: req.id || 0, ok: false, err: String(e) };
  }
}

const dec = new TextDecoder();
const buf = new Uint8Array(65536);
let pending = "";
console.log(JSON.stringify({ boot: true }));

while (true) {
  const n = await Deno.stdin.read(buf);
  if (n === null) break;
  pending += dec.decode(buf.subarray(0, n), { stream: true });
  let idx;
  while ((idx = pending.indexOf("\n")) >= 0) {
    const line = pending.slice(0, idx);
    pending = pending.slice(idx + 1);
    if (!line.trim()) continue;
    try {
      const req = JSON.parse(line);
      if (req.player_file) {
        console.log(JSON.stringify({ id: req.id || 0, load: true, ...loadPlayerFile(req.player_file) }));
      } else {
        console.log(JSON.stringify(solve(req)));
      }
    } catch (e) {
      console.log(JSON.stringify({ id: 0, ok: false, err: String(e) }));
    }
  }
}
