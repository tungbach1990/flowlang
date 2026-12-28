// Chơi thử `game-web` trong Chrome headless bằng CDP: bấm space, bắn NPC, chờ game over, chơi lại.
//
//   node tools/wasm/play.mjs <dist>
//
// Gate `flow-tools game-check` gọi script này. Yêu cầu: node + Chrome; `dist/` đã build
// (`flow build demos/game-web/main.flow --target web --min-size --out <dist>`).
//
// Vì sao dùng CDP thay vì chỉ đọc console: game cần **input thật** (pointer/space) mới đi qua
// đủ menu → play → over → restart; đây là bằng chứng "chơi được", không phải "boot được".
//
// Trang chạy theo khung hình do script này ra lệnh (`step`), mỗi khung đúng 1/60 giây của game. Máy bận hay
// rảnh thì ván chơi vẫn y hệt: không có phát bắn nào rơi vào giữa hai khung hình, không có quái nhảy cóc.
// `FLOW_PLAY_SLOW=<n>` ép CPU của trang chậm đi n lần để kiểm đúng điều đó.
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
/// Báo lỗi rồi dừng hẳn: `await fail(…)` không trả về, bước sau không in nhầm "OK".
const fail = (message) => {
  console.error(`FAIL: ${message}`);
  for (const line of lines.slice(-12)) console.error(`  · ${line}`);
  cleanup(1);
  return new Promise(() => {});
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
    'about:blank',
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
const pageTarget = targets.find((target) => target.type === 'page');
if (!pageTarget?.webSocketDebuggerUrl) {
  console.error('FAIL: không thấy page target trong /json/list');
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
await send('Page.addScriptToEvaluateOnNewDocument', {
  source: `(() => {
    let queue = [];
    let now = 1000;
    globalThis.requestAnimationFrame = (callback) => queue.push(callback);
    globalThis.__playStep = (count) => {
      for (let i = 0; i < count; i += 1) {
        now += 1000 / 60;
        const ready = queue;
        queue = [];
        for (const callback of ready) callback(now);
      }
    };
  })();`,
});
await send('Page.navigate', { url: pageUrl });

/// Cho game chạy `count` khung hình. Dòng console của các khung đó tới trước khi lời gọi này trả về.
const step = async (count) => {
  const reply = await send('Runtime.evaluate', { expression: `globalThis.__playStep?.(${count})` });
  const thrown = reply.result?.exceptionDetails;
  if (thrown) await fail(`khung hình ném lỗi: ${thrown.exception?.description ?? thrown.text}`);
};
const seen = (pattern) => lines.some((line) => pattern.test(line));

/// Chạy game tới khi console có `pattern`, tối đa `maxFrames` khung hình.
const playUntil = async (pattern, maxFrames, what) => {
  for (let frame = 0; frame < maxFrames && !seen(pattern); frame += 1) await step(1);
  if (!seen(pattern)) await fail(`không thấy ${what} sau ${maxFrames} khung hình (${pattern})`);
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

// 1. Boot → menu. Tải trang và biên dịch wasm chạy theo đồng hồ thật nên chờ bằng giây.
const bootUntil = Date.now() + 30000;
while (!seen(/"scene":"menu"/) && Date.now() < bootUntil) {
  await step(1);
  await sleep(50);
}
if (!seen(/sẵn sàng/) || !seen(/"scene":"menu"/)) await fail('trang không vào menu trong 30 giây');
console.log('OK: boot vào menu');

if (process.env.FLOW_PLAY_SLOW) {
  await send('Emulation.setCPUThrottlingRate', { rate: Number(process.env.FLOW_PLAY_SLOW) });
}

// 2. Space → play.
await pressSpace();
await playUntil(/"scene":"play"/, 5, 'scene=play');
console.log('OK: space → play');

// 3. Bắn: quái thứ 25 (`spawn` trong main.flow) đi từ (330,160) về hero ở (320,220), nên (328,175) nằm trong
//    tầm 20 px của nó suốt 4 giây đầu ván. Máu 3 ⇒ đúng ba phát là hạ, hai phát thì chưa.
for (let shot = 1; shot <= 3; shot += 1) {
  if (seen(/"message":"hit"/)) await fail(`quái chết sau ${shot - 1} phát, đáng lẽ cần 3`);
  await click(328, 175);
  await step(2);
}
if (!seen(/"message":"hit"/)) await fail('bắn trúng quái 3 phát mà nó không chết (thiếu "hit")');
console.log('OK: bắn trúng NPC (có "hit", điểm tăng)');

// 4. Đứng yên → NPC hội tụ, máu về 0 → game over. Quái tới nơi sau 5–8 giây của game.
await playUntil(/"scene":"over"/, 900, 'scene=over');
console.log('OK: hết máu → game over');

// 5. Space → chơi lại.
await pressSpace();
await playUntil(/"restart":"1"/, 5, 'restart');
console.log('OK: space → chơi lại');

if (errors.length > 0) {
  await fail(`có lỗi console: ${errors.slice(0, 3).join(' | ')}`);
}

console.log('PASS: game-check (menu → play → bắn trúng → over → restart)');
cleanup(0);
