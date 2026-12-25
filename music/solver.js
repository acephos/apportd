// Warm persistent YouTube signatureCipher & n-parameter decipherer for apportd-music.
// Uses standard Node/Bun fs + readline; caches preprocessed player JS on disk so startup
// skips the AST parser and solves sig+n challenges in ~0.4 ms.
const fs = require("fs");
const readline = require("readline");

const LIB_PATH = "/usr/lib/python3.14/site-packages/yt_dlp_ejs/yt/solver/lib.min.js";
const CORE_PATH = "/usr/lib/python3.14/site-packages/yt_dlp_ejs/yt/solver/core.min.js";

let compiled = null;
let sts = 0;

function loadPlayerFile(path) {
  const cachePath = path + ".compiled.json";
  try {
    const cached = JSON.parse(fs.readFileSync(cachePath, "utf8"));
    if (cached && cached.code && typeof cached.sts === "number") {
      const out = {};
      new Function("_result", cached.code)(out);
      compiled = out;
      sts = cached.sts;
      return { ok: !!(out.sig || out.n), sts, cached: true };
    }
  } catch (_) {}

  const jsText = fs.readFileSync(path, "utf8");
  const m = jsText.match(/signatureTimestamp:(\d+)/);
  sts = m ? parseInt(m[1], 10) : 0;
  const libCode = fs.readFileSync(LIB_PATH, "utf8");
  const coreCode = fs.readFileSync(CORE_PATH, "utf8");
  const jsc = new Function(libCode + "\nObject.assign(globalThis, lib);\n" + coreCode + "\nreturn jsc;")();
  const res = jsc({ type: "player", player: jsText, requests: [], output_preprocessed: true });
  if (!res || !res.preprocessed_player) {
    return { ok: false, err: res && res.error ? String(res.error) : "preprocess failed" };
  }
  try {
    fs.writeFileSync(cachePath, JSON.stringify({ sts, code: res.preprocessed_player }));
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

process.stdout.write(JSON.stringify({ boot: true }) + "\n");

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", (line) => {
  if (!line.trim()) return;
  try {
    const req = JSON.parse(line);
    if (req.player_file) {
      process.stdout.write(JSON.stringify({ id: req.id || 0, load: true, ...loadPlayerFile(req.player_file) }) + "\n");
    } else {
      process.stdout.write(JSON.stringify(solve(req)) + "\n");
    }
  } catch (e) {
    process.stdout.write(JSON.stringify({ id: 0, ok: false, err: String(e) }) + "\n");
  }
});
