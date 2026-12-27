// Gate `flow-tools ws-check`: server WebSocket viết bằng Flow + client Flow trên wasm, trong Chrome headless.
//
//   node tools/wasm/ws.mjs <dist của tests/ws/client.flow> <exe của tests/ws/server.flow> <exe của tests/ws/bot.flow>
//
// Cổng cố định (18780 trang, 18791 server) vì Origin và capability của hai chương trình khai sẵn.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import { spawn, spawnSync } from 'node:child_process';
import { findChrome, staticServer } from './cdp.mjs';

const root = path.resolve(process.argv[2]);
const API = 'http://127.0.0.1:18791';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
let failed = 0;
const want = (name, actual, expected) => {
  const ok = actual === expected;
  console.log(ok ? `OK: ${name}` : `FAIL: ${name} — cần ${expected}, thấy ${actual}`);
  if (!ok) failed += 1;
};

// Mã HTTP trả cho một lời bắt tay (101 = nhận).
const handshake = (origin, target = '/echo') =>
  new Promise((resolve) => {
    const headers = {
      Upgrade: 'websocket',
      Connection: 'Upgrade',
      'Sec-WebSocket-Version': '13',
      'Sec-WebSocket-Key': 'dGhlIHNhbXBsZSBub25jZQ==',
    };
    if (origin) headers.Origin = origin;
    const request = http.request(API + target, { headers });
    request.on('response', (response) => {
      response.resume();
      resolve(response.statusCode);
    });
    request.on('upgrade', (_response, socket) => {
      socket.destroy();
      resolve(101);
    });
    request.on('error', (error) => resolve(error.code));
    request.end();
  });

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-ws-'));
const server = spawn(path.resolve(process.argv[3]), [], { stdio: ['ignore', 'ignore', 'pipe'] });
let serverLog = '';
let serverExit = null;
server.stderr.on('data', (chunk) => (serverLog += chunk));
server.on('exit', (code) => (serverExit = code));
const pages = staticServer(root);
let browser;

try {
  for (let i = 0; i < 100 && !serverLog.includes('"phase":"running"') && serverExit === null; i += 1) await sleep(100);
  if (serverExit !== null) throw new Error(`server thoát sớm (${serverExit}): ${serverLog.slice(-400)}`);

  // HTTP nhị phân và trạng thái dùng chung của cùng service.
  const blob = Buffer.from([0, 255, 254, 10, 0]);
  want('route nhận bytes', await (await fetch(`${API}/size`, { method: 'POST', body: blob })).text(), '5');
  const mirror = await fetch(`${API}/mirror`, { method: 'POST', body: blob });
  want('route trả bytes', Buffer.from(await mirror.arrayBuffer()).toString('hex'), blob.toString('hex'));
  want('content-type của bytes', mirror.headers.get('content-type'), 'application/octet-stream');
  const page = await fetch(`${API}/page`);
  want('route trả HttpResponse', `${page.status} ${page.headers.get('content-type')}`, '404 text/html; charset=utf-8');
  await Promise.all(Array.from({ length: 100 }, () => fetch(`${API}/hits`).then((res) => res.text())));
  want('shared.update 100 request song song', await (await fetch(`${API}/hits`)).text(), '101');

  want('Origin lạ', await handshake('http://evil.example'), 403);
  want('Origin trong ws_origins', await handshake('http://127.0.0.1:18780'), 101);
  want('client không có Origin', await handshake(), 101);
  want('body quá max_body', (await fetch(`${API}/size`, { method: 'POST', body: Buffer.alloc(2048) })).status, 413);

  const bot = spawnSync(path.resolve(process.argv[4]), [], { encoding: 'utf8', timeout: 20000 });
  const said = new Map(
    [...bot.stdout.matchAll(/^KQ (.+?)=(.*?)\r?$/gm)].map((match) => [match[1], match[2]]),
  );
  const botWants = { echo: 'xin chào 🎉', 'server đóng': 'true', 'nhị phân': '5', '500 tin': 'đủ', 'route lạ': 'E6020' };
  for (const [name, value] of Object.entries(botWants)) want(`ws.connect: ${name}`, said.get(name), value);
  want('ws.connect: chương trình tự thoát', bot.status, 0);
  if (bot.status !== 0) console.log(bot.stderr.slice(-600));

  await new Promise((resolve, reject) => {
    pages.once('error', reject);
    pages.listen(18780, '127.0.0.1', resolve);
  });
  browser = spawn(findChrome(), [
    '--headless=new', '--disable-gpu', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
    '--no-first-run', '--no-default-browser-check', 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  const port = await new Promise((resolve, reject) => {
    let text = '';
    setTimeout(() => reject(new Error('Chrome không mở DevTools trong 15 s')), 15000).unref();
    browser.stderr.on('data', (chunk) => {
      text += chunk;
      const match = text.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
      if (match) resolve(match[1]);
    });
  });
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const cdp = new WebSocket(targets.find((target) => target.type === 'page').webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    cdp.onopen = resolve;
    cdp.onerror = reject;
  });
  const results = new Map();
  const lines = [];
  cdp.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.method === 'Runtime.exceptionThrown') lines.push(JSON.stringify(message.params.exceptionDetails));
    if (message.method !== 'Runtime.consoleAPICalled') return;
    const line = message.params.args.map((arg) => arg.value ?? arg.description ?? '').join(' ');
    lines.push(line);
    try {
      const entry = JSON.parse(line);
      if (entry.message === 'KQ') results.set(entry['tên'], entry['giá trị']);
    } catch {
      // dòng console không phải log JSON
    }
  };
  cdp.send(JSON.stringify({ id: 1, method: 'Runtime.enable' }));
  cdp.send(JSON.stringify({ id: 2, method: 'Page.enable' }));
  cdp.send(JSON.stringify({ id: 3, method: 'Page.navigate', params: { url: 'http://127.0.0.1:18780/index.html' } }));

  const expected = {
    'ngoài quyền': 'E3002',
    'sai kiểu URL': 'E4005',
    'vừa mở': 'connecting',
    echo: 'xin chào 🎉',
    'gửi sau khi đóng': 'E4001',
    'nhị phân': 'true',
    'sau ws_close': 'closed',
    '500 tin': 'true',
  };
  for (let i = 0; i < 150 && results.size < Object.keys(expected).length; i += 1) await sleep(100);
  for (const [name, value] of Object.entries(expected)) want(`wasm: ${name}`, results.get(name), value);
  if (failed) console.log(lines.slice(-15).join('\n'));
} catch (error) {
  console.log(`FAIL: ${error.stack ?? error}`);
  failed += 1;
} finally {
  browser?.kill();
  server.kill();
  pages.close();
  await sleep(400);
  fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  process.exit(failed ? 1 : 0);
}
