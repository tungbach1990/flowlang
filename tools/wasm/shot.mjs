// Chụp màn hình một dist wasm trong Chrome headless bằng CDP — bằng chứng "vẽ được" cho 3D.
//
//   node tools/wasm/shot.mjs <dist> <out.png> [waitMs]
//
// Vì sao cần: `game-check` chỉ chứng minh 2D chơi được. Với `gfx` (3D) thứ cần chứng minh là
// **khung hình có nội dung và có thay đổi theo thời gian** — nên script chụp hai ảnh cách nhau
// `waitMs` rồi so byte: khác nhau = vòng lặp frame đang chạy và cảnh đang quay.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { findChrome, MIME, staticServer, listen } from './cdp.mjs';

const root = path.resolve(process.argv[2] ?? '');
const outPath = path.resolve(process.argv[3] ?? 'target/shot.png');
const waitMs = Number(process.argv[4] ?? 1200);
if (!root || !fs.existsSync(path.join(root, 'index.html'))) {
  console.error(`không thấy index.html trong ${root} — build với --target web trước`);
  process.exit(2);
}

const chrome = findChrome();
const server = staticServer(root);

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-shot-'));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const port = await listen(server);
const pageUrl = `http://127.0.0.1:${port}/index.html`;
const browser = spawn(
  chrome,
  [
    '--headless=new',
    '--disable-gpu',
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
    // Chrome có thể còn giữ file; bỏ qua, chỉ là thư mục tạm.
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
const lines = [];
ws.addEventListener('message', (event) => {
  const message = JSON.parse(String(event.data));
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
    return;
  }
  if (message.method === 'Runtime.consoleAPICalled') {
    const text = (message.params.args ?? []).map((arg) => String(arg.value ?? arg.description ?? '')).join(' ');
    lines.push(`${message.params.type}: ${text}`);
    if (message.params.type === 'error') errors.push(text);
  }
});
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });

await send('Runtime.enable');
await send('Log.enable');
await send('Page.enable');
await send('Page.bringToFront');
await sleep(waitMs);
const first = await send('Page.captureScreenshot', { format: 'png' });
await sleep(waitMs);
const second = await send('Page.captureScreenshot', { format: 'png' });

const save = (result, file) => {
  const data = result?.result?.data;
  if (!data) return null;
  const bytes = Buffer.from(data, 'base64');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, bytes);
  return bytes;
};
const a = save(first, outPath);
const b = save(second, outPath.replace(/\.png$/, '.2.png'));

// Chẩn đoán: canvas có kích thước không, WebGL2 có context không, glue gfx đã nạp chưa.
const probe = await send('Runtime.evaluate', {
  expression: `JSON.stringify({
    canvas: (() => { const c = document.querySelector('canvas'); return c ? [c.width, c.height, c.clientWidth, c.clientHeight] : null; })(),
    gl: (() => { const c = document.querySelector('canvas'); return c && c.getContext('webgl2') ? 'ok' : 'none'; })(),
    gfx: typeof window.__flowGfxFlush,
    loop: typeof window.__flow_loop_frame,
    stats: window.__flowGfxStats,
    err: (document.getElementById('flow-error') || {}).textContent || '',
    body: (document.body.innerText || '').slice(0, 200),
  })`,
  returnByValue: true,
});
console.log(`trang: ${probe?.result?.result?.value ?? '(không đọc được)'}`);

for (const error of errors.slice(0, 5)) console.error(`  console error: ${error}`);
if (!a || !b) {
  console.error('FAIL: không chụp được màn hình');
  cleanup(1);
}
let diff = 0;
for (let i = 0; i < Math.min(a.length, b.length); i += 1) if (a[i] !== b[i]) diff += 1;
const changed = diff / Math.min(a.length, b.length);
console.log(`ảnh 1: ${a.length} B, ảnh 2: ${b.length} B, khác ${(changed * 100).toFixed(1)}% byte`);
if (process.env.FLOW_SHOT_VERBOSE) for (const line of lines.slice(-15)) console.log(`  ${line}`);
if (errors.length > 0) {
  console.error(`FAIL: ${errors.length} lỗi console`);
  for (const error of errors.slice(0, 5)) console.error(`  ${error}`);
  cleanup(1);
}
if (changed < 0.01) {
  console.error('FAIL: hai khung hình gần như giống nhau — vòng lặp frame không vẽ hoặc cảnh đứng yên');
  cleanup(1);
}
console.log('PASS: khung hình có nội dung và thay đổi theo thời gian');
cleanup(0);