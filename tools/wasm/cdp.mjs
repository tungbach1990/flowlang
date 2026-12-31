// Helper dùng chung cho các script chạy dist wasm trong Chrome headless (CDP):
// tìm Chrome/Edge, bảng MIME, server tĩnh phục vụ `root`, và lắng nghe cổng ngẫu nhiên.
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';

export function findChrome() {
  const chrome = [
    process.env.CHROME,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
  ].find((candidate) => candidate && fs.existsSync(candidate));
  if (!chrome) {
    console.error('không thấy Chrome/Edge (đặt biến CHROME)');
    process.exit(2);
  }
  return chrome;
}

export const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.png': 'image/png',
  '.wav': 'audio/wav',
};

export function staticServer(root) {
  return http.createServer((req, res) => {
    const url = decodeURIComponent((req.url ?? '/').split('?')[0]);
    const relative = url === '/' ? 'index.html' : url.replace(/^\/+/, '');
    if (url.endsWith('/chuyen-huong.txt')) {
      res.writeHead(302, { location: '/index.html' }).end(); // tools/wasm/input.mjs: không được đi theo
      return;
    }
    const file = path.join(root, relative);
    if (!file.startsWith(root) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
      res.writeHead(404).end('not found');
      return;
    }
    res.writeHead(200, { 'content-type': MIME[path.extname(file)] ?? 'application/octet-stream' });
    fs.createReadStream(file).pipe(res);
  });
}

export function listen(server) {
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve(server.address().port));
  });
}

/// Mở `<root>/index.html` trong Chrome headless và nối CDP. `send` gọi lệnh CDP, `evaluate` chạy JS trong trang
/// (chờ cả Promise), `lines`/`errors` là console, `close` dọn hết. `gpu: true` để đo tốc độ trên card thật; `preload` là
/// mã chạy trước mã của trang; `flags` là cờ thêm cho Chrome.
export async function openPage(root, { width = 800, height = 600, gpu = false, preload = '', flags = [] } = {}) {
  if (!fs.existsSync(path.join(root, 'index.html'))) throw new Error(`không thấy index.html trong ${root}`);
  const server = staticServer(root);
  const port = await listen(server);
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-page-'));
  const browser = spawn(
    findChrome(),
    [
      '--headless=new', ...(gpu ? [] : ['--disable-gpu']), ...flags, '--remote-debugging-port=0', `--user-data-dir=${profile}`,
      '--no-first-run', '--no-default-browser-check', `--window-size=${width},${height}`, 'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );
  const devtools = await new Promise((resolve, reject) => {
    let buffer = '';
    const timer = setTimeout(() => reject(new Error('Chrome không mở DevTools trong 15 s')), 15000);
    browser.stderr.on('data', (chunk) => {
      buffer += String(chunk);
      const match = buffer.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    });
    browser.on('exit', (code) => reject(new Error(`Chrome thoát sớm (${code})`)));
  });
  const targets = await fetch(`http://127.0.0.1:${devtools}/json/list`).then((res) => res.json());
  const ws = new WebSocket(targets.find((target) => target.type === 'page').webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  let nextId = 1;
  const pending = new Map();
  const lines = [];
  const errors = [];
  ws.addEventListener('message', (event) => {
    const message = JSON.parse(String(event.data));
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
    } else if (message.method === 'Runtime.consoleAPICalled') {
      const text = (message.params.args ?? []).map((arg) => String(arg.value ?? arg.description ?? '')).join(' ');
      (message.params.type === 'error' ? errors : lines).push(text);
    }
  });
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = nextId++;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const reply = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (reply.result?.exceptionDetails) throw new Error(JSON.stringify(reply.result.exceptionDetails));
    return reply.result?.result?.value;
  };
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const close = async () => {
    browser.removeAllListeners('exit');
    browser.kill();
    server.close();
    await sleep(400);
    // Chrome có thể còn giữ file trong thư mục tạm.
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 3, retryDelay: 200 });
  };
  await send('Runtime.enable');
  await send('Page.enable');
  if (preload) await send('Page.addScriptToEvaluateOnNewDocument', { source: preload });
  await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
  await send('Page.bringToFront');
  return { send, evaluate, lines, errors, sleep, close, port };
}
