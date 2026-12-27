// Đo FPS thật của một dist wasm có dùng `gfx` (PLAN §P5, "đo FPS").
//
//   node tools/wasm/perf3d.mjs <dist> [seconds]
//
// Cách đo: đọc bộ đếm `__flowGfxStats.flushes` (glue tăng mỗi lần `gfx.flush`) hai lần cách nhau
// `seconds`, FPS = Δflushes / Δgiây. Đây là số khung hình **thật** mà demo vẽ, không phải ước lượng.
//
// Giới hạn phải ghi kèm: Chrome headless trên CI thường chỉ có **SwiftShader** (software), nên số
// này là "FPS của renderer phần mềm", không phải FPS trên GPU rời. Script in cả `gl.RENDERER` để
// biết đang đo trên backend nào.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { findChrome, MIME, staticServer, listen } from './cdp.mjs';

const root = path.resolve(process.argv[2] ?? '');
const seconds = Number(process.argv[3] ?? 5);
if (!root || !fs.existsSync(path.join(root, 'index.html'))) {
  console.error(`không thấy index.html trong ${root}`);
  process.exit(2);
}

const chrome = findChrome();
const server = staticServer(root);

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-perf3d-'));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const port = await listen(server);
const pageUrl = `http://127.0.0.1:${port}/index.html`;
const browser = spawn(
  chrome,
  [
    '--headless=new',
    // Không `--disable-gpu`: để Chrome chọn backend tốt nhất có trên máy (thường là SwiftShader).
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--window-size=800,600',
    pageUrl,
  ],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);

const cleanup = (code) => {
  browser.kill();
  server.close();
  try {
    fs.rmSync(profile, { recursive: true, force: true });
  } catch {
    // thư mục tạm bị Chrome giữ — bỏ qua
  }
  process.exit(code);
};

const wsUrl = await new Promise((resolve, reject) => {
  let buffer = '';
  const timer = setTimeout(() => reject(new Error('Chrome không mở DevTools trong 15 s')), 15000);
  browser.stderr.on('data', (chunk) => {
    buffer += String(chunk);
    const match = buffer.match(/DevTools listening on (ws:\/\/\S+)/);
    if (match) {
      clearTimeout(timer);
      resolve(match[1]);
    }
  });
  browser.on('exit', (code) => reject(new Error(`Chrome thoát sớm (${code})`)));
});
const devtoolsPort = wsUrl.match(/ws:\/\/127\.0\.0\.1:(\d+)\//)[1];
const targets = await fetch(`http://127.0.0.1:${devtoolsPort}/json/list`).then((res) => res.json());
const pageTarget = targets.find((target) => target.type === 'page' && target.url.includes('index.html'));
const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.addEventListener('open', resolve, { once: true });
  ws.addEventListener('error', reject, { once: true });
});

let nextId = 1;
const pending = new Map();
const errors = [];
ws.addEventListener('message', (event) => {
  const message = JSON.parse(String(event.data));
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
    return;
  }
  if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') {
    errors.push((message.params.args ?? []).map((arg) => String(arg.value ?? arg.description ?? '')).join(' '));
  }
});
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });
const evaluate = async (expression) => {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true });
  return result?.result?.result?.value;
};

await send('Runtime.enable');
await send('Page.enable');
// Khởi động nguội: chờ shader/VAO dựng xong trước khi đo.
await sleep(2000);

const renderer = await evaluate(
  `(() => { const c = document.querySelector('canvas'); const gl = c && c.getContext('webgl2'); if (!gl) return 'no-gl'; const ext = gl.getExtension('WEBGL_debug_renderer_info'); return ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER); })()`,
);
const size = await evaluate(`(() => { const c = document.querySelector('canvas'); return c ? c.width + 'x' + c.height : 'none'; })()`);
const before = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.flushes : -1`);
const cpuBefore = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.cpu_ms : -1`);
const frameBefore = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.frame_ms : -1`);
const frameCountBefore = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.frame_count : -1`);
const started = Date.now();
await sleep(seconds * 1000);
const after = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.flushes : -1`);
const cpuAfter = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.cpu_ms : -1`);
const frameAfter = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.frame_ms : -1`);
const frameCountAfter = await evaluate(`window.__flowGfxStats ? window.__flowGfxStats.frame_count : -1`);
const elapsed = (Date.now() - started) / 1000;

for (const error of errors.slice(0, 5)) console.error(`  console error: ${error}`);
if (before < 0 || after < 0) {
  console.error('FAIL: không đọc được __flowGfxStats.flushes — demo có dùng `gfx.flush` không?');
  cleanup(1);
}
const frames = after - before;
const fps = frames / elapsed;
console.log(`renderer: ${renderer}`);
const cpuPerFrame = frames > 0 && cpuAfter >= 0 && cpuBefore >= 0 ? (cpuAfter - cpuBefore) / frames : -1;
const framePerFrame = frameCountAfter > frameCountBefore ? (frameAfter - frameBefore) / (frameCountAfter - frameCountBefore) : -1;
console.log(`canvas: ${size} · ${seconds}s · ${frames} khung · ${fps.toFixed(1)} FPS · CPU flush ${cpuPerFrame.toFixed(2)} ms · CPU khung ${framePerFrame.toFixed(2)} ms`);
cleanup(errors.length > 0 ? 1 : 0);