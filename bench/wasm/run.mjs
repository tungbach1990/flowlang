// Chạy benchmark worker pool wasm trong Chrome headless (thời gian thật, không virtual time).
//
//   cargo run -p flow-cli -- build bench/wasm/main.flow --target web --release --out target/wasm-bench
//   node bench/wasm/run.mjs [dist=target/wasm-bench]
//
// Phục vụ `dist/` + bench.html, mở Chrome, chờ trang POST /report rồi in ra stdout.
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(process.argv[2] ?? 'target/wasm-bench');
// Trang đo: mặc định `bench.html` cạnh script; tham số 3 để dùng trang khác.
const page = path.resolve(process.argv[3] ?? path.join(here, 'bench.html'));
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const chrome = [
  process.env.CHROME,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].find((candidate) => candidate && fs.existsSync(candidate));
if (!chrome) throw new Error('không thấy Chrome/Edge (đặt biến CHROME)');

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-wasm-bench-'));
let browser;
const finish = (code) => {
  browser?.kill();
  server.close();
  setTimeout(() => {
    fs.rmSync(profile, { recursive: true, force: true });
    process.exit(code);
  }, 500);
};

const server = http.createServer((req, res) => {
  if (req.method === 'POST' && req.url === '/report') {
    let body = '';
    req.on('data', (chunk) => (body += chunk));
    req.on('end', () => {
      res.end('ok');
      console.log(body);
      finish(body.includes('[bench lỗi]') || body.includes('FAIL') ? 1 : 0);
    });
    return;
  }
  const rel = decodeURIComponent(req.url.split('?')[0]);
  const file = rel === '/bench.html' ? page : path.join(root, rel);
  if (!file.startsWith(root) && rel !== '/bench.html' || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    res.writeHead(404);
    res.end('not found');
    return;
  }
  res.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' });
  res.end(fs.readFileSync(file));
});

server.listen(0, '127.0.0.1', () => {
  const url = `http://127.0.0.1:${server.address().port}/bench.html`;
  browser = spawn(
    chrome,
    ['--headless=new', '--disable-gpu', '--no-sandbox', '--enable-precise-memory-info', `--user-data-dir=${profile}`, url],
    { stdio: 'ignore' },
  );
  setTimeout(() => {
    console.error('bench quá 5 phút — huỷ');
    finish(1);
  }, 300000);
});
