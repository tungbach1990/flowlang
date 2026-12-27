// Chơi thử `game-web` trong Chrome headless bằng CDP: bấm space, bắn NPC, chờ game over, chơi lại.
//
//   node tools/wasm/play.mjs <dist>
//
// Gate `flow-tools game-check` gọi script này. Yêu cầu: node + Chrome; `dist/` đã build
// (`flow build demos/game-web/main.flow --target web --min-size --out <dist>`).
//
// Vì sao dùng CDP thay vì chỉ đọc console: game cần **input thật** (pointer/space) mới đi qua
// đủ menu → play → over → restart; đây là bằng chứng "chơi được", không phải "boot được".
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { findChrome, MIME, staticServer, listen } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(process.argv[2] ?? 'target/game-web');
if (!fs.existsSync(path.join(root, 'index.html'))) {
  console.error(`không thấy index.html trong ${root} — build demo web trước`);
  process.exit(2);
}

const chrome = findChrome();
const server = staticServer(root);

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-play-'));
let browser;
const lines = [];
const errors = [];
const cleanup = (code) => {
  browser?.kill();
  server.close();
  setTimeout(() => {
    fs.rmSync(profile, { recursive: true, force: true });
    process.exit(code);
  }, 400);
};
const fail = (message) => {
  console.error(`FAIL: ${message}`);
  for (const line of lines.slice(-12)) console.error(`  · ${line}`);
  cleanup(1);
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const port = await listen(server);
const pageUrl = `http://127.0.0.1:${port}/index.html`;
console.log(`game-check: phục vụ ${root} tại ${pageUrl}`);

browser = spawn(
  chrome,
  [
    '--headless=new',
    '--disable-gpu',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--window-size=800,600',
    '--autoplay-policy=no-user-gesture-required',
    pageUrl,
  ],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);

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
}).catch((error) => {
  console.error(`FAIL: ${error.message}`);
  cleanup(2);
});
if (!wsUrl) await new Promise(() => {});

// Lấy WebSocket của chính page target (browser endpoint không nhận Input.*).
const portMatch = wsUrl.match(/ws:\/\/127\.0\.0\.1:(\d+)\//);
if (!portMatch) {
  console.error(`FAIL: không đọc được cổng DevTools từ ${wsUrl}`);
  cleanup(2);
}
const devtoolsPort = portMatch[1];
const targets = await fetch(`http://127.0.0.1:${devtoolsPort}/json/list`).then((res) => res.json());
const pageTarget = targets.find((target) => target.type === 'page' && target.url.includes('index.html'));
if (!pageTarget?.webSocketDebuggerUrl) {
  console.error('FAIL: không thấy page target của index.html trong /json/list');
  cleanup(2);
}

const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.addEventListener('open', resolve, { once: true });
  ws.addEventListener('error', reject, { once: true });
});

let nextId = 1;
const pending = new Map();
ws.addEventListener('message', (event) => {
  const message = JSON.parse(String(event.data));
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
    return;
  }
  if (message.method === 'Runtime.consoleAPICalled') {
    const text = (message.params.args ?? [])
      .map((arg) => (arg.value !== undefined ? String(arg.value) : (arg.description ?? '')))
      .join(' ');
    if (message.params.type === 'error') errors.push(text);
    else lines.push(text);
    if (process.env.FLOW_PLAY_VERBOSE) console.log(`  console: ${text}`);
  }
});

const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });

await send('Runtime.enable');
await send('Page.enable');
await send('Page.bringToFront');

const waitFor = async (pattern, timeoutMs, what) => {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (lines.some((line) => pattern.test(line))) return true;
    await sleep(100);
  }
  fail(`không thấy ${what} trong ${timeoutMs} ms (${pattern})`);
  return false;
};

const pressSpace = async () => {
  await send('Input.dispatchKeyEvent', {
    type: 'keyDown',
    key: ' ',
    code: 'Space',
    windowsVirtualKeyCode: 32,
    nativeVirtualKeyCode: 32,
    text: ' ',
  });
  await sleep(60);
  await send('Input.dispatchKeyEvent', {
    type: 'keyUp',
    key: ' ',
    code: 'Space',
    windowsVirtualKeyCode: 32,
    nativeVirtualKeyCode: 32,
  });
};

const click = async (x, y) => {
  await send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x,
    y,
    button: 'left',
    buttons: 1,
    clickCount: 1,
    pointerType: 'mouse',
  });
  await sleep(40);
  await send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x,
    y,
    button: 'left',
    buttons: 0,
    clickCount: 1,
    pointerType: 'mouse',
  });
};

// 1. Boot → menu.
await waitFor(/sẵn sàng/, 15000, 'dòng "sẵn sàng"');
await waitFor(/"scene":"menu"/, 5000, 'scene=menu');
console.log('OK: boot vào menu');

// 2. Space → play.
await pressSpace();
await waitFor(/"scene":"play"/, 5000, 'scene=play');
console.log('OK: space → play');

// 3. Bắn: NPC hội tụ về giữa nên bắn quanh tâm (hero ở 320,220) — mỗi phát trúng mọi NPC
//    trong bán kính 20 px, 3 phát hạ một NPC.
const shots = [
  [320, 220], [300, 210], [340, 230], [320, 200],
  [310, 240], [330, 220], [320, 230], [300, 220],
];
let scored = false;
for (let round = 0; round < 10 && !scored; round += 1) {
  for (const [x, y] of shots) {
    await click(x, y);
    await sleep(70);
    if (lines.some((line) => /"message":"hit"/.test(line))) scored = true;
  }
}
if (!scored) fail('bắn 80 phát quanh tâm mà không hạ được NPC nào ("hit")');
console.log('OK: bắn trúng NPC (có "hit", điểm tăng)');

// 4. Đứng yên → NPC hội tụ, máu về 0 → game over.
await waitFor(/"scene":"over"/, 30000, 'scene=over');
console.log('OK: hết máu → game over');

// 5. Space → chơi lại.
await pressSpace();
await waitFor(/"restart":"1"/, 5000, 'restart');
console.log('OK: space → chơi lại');

if (errors.length > 0) {
  fail(`có lỗi console: ${errors.slice(0, 3).join(' | ')}`);
}

console.log('PASS: game-check (menu → play → bắn trúng → over → restart)');
cleanup(0);
