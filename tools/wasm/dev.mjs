// Vòng phát triển cho game/web: build `--target web`, phục vụ dist, tự build lại + reload khi file đổi.
//
//   node tools/wasm/dev.mjs demos/game-web/main.flow [--port 8099] [--headless]
//
// Tìm CLI theo thứ tự: biến `FLOW` → `dist/flow-*/flow.exe` mới nhất → `target/debug/flow.exe`.
// Ctrl+C để dừng. Đặt `FLOW_DEV_HEADLESS=1` (hoặc `--headless`) khi không có màn hình.
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';

const args = process.argv.slice(2);
const source = args.find((arg) => arg.endsWith('.flow'));
const headless = args.includes('--headless') || process.env.FLOW_DEV_HEADLESS === '1';
const portArg = args.indexOf('--port');
const port = portArg >= 0 ? Number(args[portArg + 1]) : 8099;
if (!source || !fs.existsSync(source)) {
  console.error('dùng: node tools/wasm/dev.mjs <file.flow> [--port N] [--headless]');
  process.exit(2);
}

// Ưu tiên bản build từ source (luôn mới), rồi mới tới gói dist (bản cài đặt).
const flowBinary = () => {
  if (process.env.FLOW && fs.existsSync(process.env.FLOW)) return process.env.FLOW;
  const exe = process.platform === 'win32' ? 'flow.exe' : 'flow';
  // `.cargo/config.toml` (không commit) có thể đổi target-dir; đọc để tìm đúng chỗ.
  let configured = null;
  try {
    const config = fs.readFileSync('.cargo/config.toml', 'utf8');
    configured = config.match(/target-dir\s*=\s*"([^"]+)"/)?.[1] ?? null;
  } catch {
    configured = null;
  }
  const roots = [process.env.CARGO_TARGET_DIR, configured, 'target'].filter(Boolean);
  for (const root of roots) {
    for (const profile of ['debug', 'release']) {
      const candidate = path.join(root, profile, exe);
      if (fs.existsSync(candidate)) return candidate;
    }
  }
  const dist = fs.existsSync('dist')
    ? fs.readdirSync('dist').filter((name) => name.startsWith('flow-'))
    : [];
  for (const name of dist.sort().reverse()) {
    const candidate = path.join('dist', name, exe);
    if (fs.existsSync(candidate)) return candidate;
  }
  return null;
};
const cli = flowBinary();
if (!cli) {
  console.error('không thấy flow CLI (đặt FLOW=<đường dẫn flow.exe>)');
  process.exit(2);
}

const out = path.resolve('target/dev-dist');
// Không dùng cdp.mjs: dev.mjs có MIME riêng (thêm .svg) và Chrome là tuỳ chọn (không có thì
// chỉ in URL để mở tay, không exit như findChrome()).
const types = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.png': 'image/png',
  '.wav': 'audio/wav',
  '.svg': 'image/svg+xml',
};

const build = () =>
  new Promise((resolve) => {
    const started = Date.now();
    const child = spawn(cli, ['build', source, '--target', 'web', '--out', out], {
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let errors = '';
    child.stdout.on('data', () => {});
    child.stderr.on('data', (chunk) => (errors += String(chunk)));
    child.on('exit', (code) => {
      const ms = Date.now() - started;
      if (code === 0) {
        console.log(`build OK (${ms} ms)`);
        resolve(true);
      } else {
        console.log(`build LỖI (${ms} ms)\n${errors.trim().split('\n').slice(-12).join('\n')}`);
        resolve(false);
      }
    });
  });

const server = http.createServer((req, res) => {
  const relative = decodeURIComponent((req.url ?? '/').split('?')[0]);
  const file = path.join(out, relative === '/' ? 'index.html' : relative.replace(/^\/+/, ''));
  if (!file.startsWith(out) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
    res.writeHead(404).end('not found');
    return;
  }
  res.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});

// --- Chrome + CDP để reload trang sau mỗi lần build
let page;
const chrome = [
  process.env.CHROME,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].find((candidate) => candidate && fs.existsSync(candidate));

const openBrowser = async (url) => {
  if (!chrome) {
    console.log('không thấy Chrome — mở tay:', url);
    return;
  }
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-dev-'));
  const flags = ['--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', url];
  if (headless) flags.unshift('--headless=new', '--disable-gpu');
  const browser = spawn(chrome, flags, { stdio: ['ignore', 'ignore', 'pipe'] });
  const wsUrl = await new Promise((resolve) => {
    let buffer = '';
    browser.stderr.on('data', (chunk) => {
      buffer += String(chunk);
      const match = buffer.match(/DevTools listening on (ws:\/\/\S+)/);
      if (match) resolve(match[1]);
    });
    setTimeout(() => resolve(null), 15000);
  });
  if (!wsUrl) return;
  const devtoolsPort = wsUrl.match(/ws:\/\/127\.0\.0\.1:(\d+)\//)?.[1];
  const targets = await fetch(`http://127.0.0.1:${devtoolsPort}/json/list`).then((res) => res.json());
  const target = targets.find((item) => item.type === 'page');
  if (!target) return;
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  let nextId = 1;
  const pending = new Map();
  ws.addEventListener('message', (event) => {
    const message = JSON.parse(String(event.data));
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
    }
  });
  await new Promise((resolve) => ws.addEventListener('open', resolve, { once: true }));
  page = (method, params = {}) =>
    new Promise((resolve) => {
      const id = nextId++;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  await page('Runtime.enable');
};

server.listen(port, '127.0.0.1', async () => {
  const url = `http://127.0.0.1:${port}/index.html`;
  console.log(`dev: ${source} → ${url} (CLI: ${cli})`);
  const ok = await build();
  if (!ok) {
    console.log('dev: sửa lỗi rồi lưu file để build lại');
  }
  await openBrowser(url);

  let timer = null;
  const rebuild = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (await build()) {
        if (page) {
          await page('Page.reload', { ignoreCache: true });
          console.log('reload trang');
        } else {
          console.log('build xong — F5 để xem');
        }
      }
    }, 300);
  };
  const dirs = new Set([path.dirname(path.resolve(source))]);
  for (const dir of dirs) {
    fs.watch(dir, { persistent: true }, (_event, filename) => {
      if (!filename || !/\.(flow|toml|png|wav|json|html|js)$/.test(String(filename))) return;
      console.log(`đổi: ${filename}`);
      rebuild();
    });
  }
  console.log('dev: đang theo dõi — Ctrl+C để dừng');
});
