#!/usr/bin/env node
// Peint la côte, le premier paysage de la page d'accueil (les autres : `lieux/`) : `node peindre.mjs dossier [échelle] [noms]` écrit des images brutes (RGBA
// prémultiplié, première ligne en haut), que `encode.py` range ensuite dans assets/home.
// Ce calcul est trop lourd pour l'ordinateur des gens : Windows ne finit pas de le compiler.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, openSync, readFileSync, rmSync, writeSync, closeSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';

const out = process.argv[2], glsl = readFileSync(new URL('peintre.glsl', import.meta.url), 'utf8');
const [chrome = `${homedir()}/Library/Caches/ms-playwright/chromium_headless_shell-1243/chrome-headless-shell-mac-arm64/chrome-headless-shell`] = [process.env.CHROME].filter(Boolean);
if (!out) throw new Error('usage : node peindre.mjs dossier');
mkdirSync(out, { recursive: true });

// Du plus proche au plus lointain : profondeur, tranche de monde, tranche d'écran, relief. Un plan est
// vu par une page de 2,4 fois sa hauteur au plus, avec un dixième de marge (`home.js` : PLANS, WIDE).
const COURSE = 5.2, WIDE = 2.4, NEAR = 1050, FAR = 1260;
const PLANS = [[6, 2.6, 14, 0, 0.6, 1.1], [13, 9.5, 25, 0.28, 0.68, 2], [25, 19, 48, 0.38, 0.76, 3.4], [43, 36, 84, 0.44, 0.8, 7], [86, 68, 160, 0.48, 0.84, 14]];
const DRAFT = +(process.argv[3] ?? 1), ONLY = process.argv[4];
let images = PLANS.map(([z, za, zb, ya, yb, amp], i) => {
  const frame = [-WIDE / 2 - 0.1, ya, (COURSE * 6) / z + WIDE + 0.2, yb - ya], dens = (i ? FAR : NEAR) * DRAFT;
  return { name: `plan-${i}`, pass: 'plans', size: [Math.round(frame[2] * dens), Math.round(frame[3] * dens)], frame, slice: [z, za, zb, amp] };
});
// Les mêmes plans sous le soleil du soir et sous celui de midi, un peu moins fins : ce sont des lumières.
images.push(...images.map((i) => ({ ...i, name: i.name.replace('plan', 'jour'), other: true, size: i.size.map((x) => Math.round(x * 0.7)) })));
images.push({ name: 'bruit', pass: 'bruit', size: [512, 512] }, { name: 'nuages', pass: 'nuages', size: [1536, 384] });
if (ONLY) images = images.filter((i) => ONLY.split(',').includes(i.name));

const page = (glsl) => {
  const parts = Object.fromEntries(glsl.split('//# ').slice(1).map((s) => [s.slice(0, s.indexOf('\n')), s.slice(s.indexOf('\n') + 1)]));
  const gl = new OffscreenCanvas(1, 1).getContext('webgl2'), made = {};
  const HEAD = '#version 300 es\nprecision highp float; precision highp int; precision highp sampler2D;\n';
  const program = (code) => {
    const p = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, 'void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0, 1); }'], [gl.FRAGMENT_SHADER, code]]) {
      const s = gl.createShader(kind); gl.shaderSource(s, HEAD + text); gl.compileShader(s); gl.attachShader(p, s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    }
    gl.linkProgram(p); return p;
  };
  const target = (w, h) => { const t = gl.createTexture(), f = gl.createFramebuffer(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, w, h); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); return { t, f, w, h }; };
  const draw = (p, to, set) => { gl.bindFramebuffer(gl.FRAMEBUFFER, to.f); gl.viewport(0, 0, to.w, to.h); gl.useProgram(p); set((n) => gl.getUniformLocation(p, n)); gl.drawArrays(gl.TRIANGLES, 0, 3); };
  // Une tuile, à deux points par point et quatre regards chacun, puis moyennée : seize regards.
  window.tile = ({ pass, frame, slice, other, size: [W, H] }, x, y, w, h) => {
    const k = frame ? 2 : 1, big = target(w * k, h * k), small = target(w, h);
    draw((made[pass] ??= program(parts.commun + parts[pass])), big, (at) => {
      gl.uniform2f(at('u_res'), w * k, h * k); if (!frame) return;
      gl.uniform1i(at('u_n'), 4); gl.uniform1i(at('u_jour'), +!!other); gl.uniform4fv(at('u_tranche'), slice);
      gl.uniform4f(at('u_cadre'), frame[0] + (frame[2] * x) / W, frame[1] + (frame[3] * y) / H, (frame[2] * w) / W, (frame[3] * h) / H);
    });
    draw((made.mean ??= program('uniform sampler2D u_big; uniform int u_k; out vec4 o; void main() { ivec2 q = ivec2(gl_FragCoord.xy) * u_k; o = vec4(0); for (int i = 0; i < u_k * u_k; i++) o += texelFetch(u_big, q + ivec2(i % u_k, i / u_k), 0); o /= float(u_k * u_k); }')), small, (at) => { gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, big.t); gl.uniform1i(at('u_big'), 0); gl.uniform1i(at('u_k'), k); });
    const px = new Uint8Array(w * h * 4); gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
    for (const t of [big, small]) { gl.deleteTexture(t.t); gl.deleteFramebuffer(t.f); }
    let s = ''; for (let i = 0; i < px.length; i += 0x8000) s += String.fromCharCode(...px.subarray(i, i + 0x8000)); return btoa(s);
  };
};

const work = mkdtempSync(join(tmpdir(), 'aero-peintre-'));
const browser = spawn(chrome, ['--remote-debugging-port=0', `--user-data-dir=${work}`, '--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
try {
  const url = await new Promise((ok, no) => { let s = ''; browser.stderr.on('data', (d) => { s += d; const m = /ws:\/\/\S+/.exec(s); if (m) ok(m[0]); }); browser.on('exit', () => no(new Error(s))); });
  const list = await (await fetch(`http://${new URL(url).host}/json/list`)).json(), socket = new WebSocket(list.find((x) => x.type === 'page').webSocketDebuggerUrl);
  await new Promise((r) => { socket.onopen = r; });
  const waiting = new Map(); let n = 0;
  socket.onmessage = ({ data }) => { const m = JSON.parse(data); waiting.get(m.id)?.(m); waiting.delete(m.id); };
  const js = async (expression) => { const m = await new Promise((r) => { waiting.set(++n, r); socket.send(JSON.stringify({ id: n, method: 'Runtime.evaluate', params: { expression, returnByValue: true } })); }); if (m.result.exceptionDetails) throw new Error(m.result.exceptionDetails.exception?.description); return m.result.result.value; };
  await js(`(${page})(${JSON.stringify(glsl)})`);
  for (const image of images) {
    // Les bruits se raccordent d'un bord à l'autre : ils se peignent d'un seul tenant.
    const [W, H] = image.size, step = image.frame ? 256 : Math.max(W, H), file = openSync(join(out, `${image.name}.${W}x${H}.rgba`), 'w'), from = Date.now();
    for (let y = 0; y < H; y += step) for (let x = 0; x < W; x += step) {
      const w = Math.min(step, W - x), h = Math.min(step, H - y), px = Buffer.from(await js(`tile(${JSON.stringify(image)}, ${x}, ${y}, ${w}, ${h})`), 'base64');
      for (let j = 0; j < h; j++) writeSync(file, px, j * w * 4, w * 4, ((H - 1 - y - j) * W + x) * 4); // WebGL compte les lignes depuis le bas
    }
    closeSync(file); console.log(image.name, W, H, `${((Date.now() - from) / 1000).toFixed(1)} s`);
  }
} finally { browser.kill('SIGKILL'); setTimeout(() => rmSync(work, { recursive: true, force: true }), 200); }
