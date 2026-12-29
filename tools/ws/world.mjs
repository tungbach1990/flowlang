// Gate `flow-tools ws-check`, phần hub: chạy demos/ws-world bản --release với client WebSocket của Node.
//
//   node tools/ws/world.mjs <exe của demos/ws-world>
//
// Linux còn gửi SIGTERM thật và kiểm file lưu; Windows thì `crates/flow-std/tests/ws_hub_stop.rs` lo (Node không gửi được Ctrl+Break).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
let failed = 0;
const want = (name, ok, seen) => {
  console.log(ok ? `OK: ${name}` : `FAIL: ${name} — thấy ${JSON.stringify(seen)}`);
  if (!ok) failed += 1;
};
const until = async (check, ms = 5000) => {
  const end = Date.now() + ms;
  while (!check() && Date.now() < end) await sleep(5);
  return check();
};
const join = (query) =>
  new Promise((resolve, reject) => {
    const socket = new WebSocket(`ws://127.0.0.1:8092/ws${query}`);
    socket.binaryType = 'arraybuffer';
    const client = { socket, texts: [], blobs: [], code: 0 };
    socket.onmessage = ({ data }) => (typeof data === 'string' ? client.texts.push(data) : client.blobs.push(Buffer.from(data).toString('latin1')));
    socket.onclose = ({ code }) => (client.code = code);
    socket.onopen = () => resolve(client);
    socket.onerror = () => reject(new Error('không nối được'));
  });

const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'flow-world-'));
const server = spawn(path.resolve(process.argv[2]), [], { cwd, stdio: ['ignore', 'ignore', 'pipe'] });
let log = '';
let exit = null;
server.stderr.on('data', (chunk) => (log += chunk));
server.on('exit', (code) => (exit = code));
try {
  await until(() => log.includes('"phase":"running"') || exit !== null, 10000);
  if (exit !== null) throw new Error(`server thoát sớm (${exit}): ${log.slice(-400)}`);
  const an = await join('?name=an');
  const be = await join('?name=be');
  want('mỗi người được chào riêng', (await until(() => an.texts.includes('chào an') && be.texts.includes('chào be'))), [an.texts, be.texts]);
  want('hub thấy cả hai người trong một trạng thái', await until(() => be.texts.some((text) => text === 'an 0,0\nbe 0,0')), be.texts);
  for (const step of ['right', 'right', 'down']) an.socket.send(step);
  want('người kia thấy vị trí mới', await until(() => be.texts.includes('an 2,1\nbe 0,0')), be.texts);
  want('message nhị phân tới mọi người', await until(() => an.blobs.includes('2') && be.blobs.includes('2')), [an.blobs, be.blobs]);
  an.socket.send('who');
  want('trả lời riêng', (await until(() => an.texts.includes('2 người'))) && !be.texts.includes('2 người'), an.texts);
  an.socket.send(new Uint8Array([7, 0, 255]));
  want('nhị phân từ client', await until(() => an.blobs.includes('\x07\x00\xff')), an.blobs);
  const said = await fetch('http://127.0.0.1:8092/say/xin', { method: 'POST' });
  want('route HTTP gửi qua ws.send_many', (await said.text()) === '2' && (await until(() => be.texts.includes('[thông báo] xin'))), be.texts);
  const pushed = await fetch('http://127.0.0.1:8092/push', { method: 'POST', body: 'abc' });
  want('route HTTP gửi qua ws.send_many_bytes', (await pushed.text()) === '2' && (await until(() => be.blobs.includes('abc'))), be.blobs);
  const stranger = await join('');
  want('bị từ chối bằng mã của chương trình', (await until(() => stranger.code !== 0)) && stranger.code === 4001, stranger.code);
  be.socket.send('x'.repeat(5000));
  want('quá max_ws_message bị đóng 1009', (await until(() => be.code !== 0)) && be.code === 1009, be.code);
  want('người còn lại thấy người kia rời đi', await until(() => an.texts.at(-1) === 'an 2,1'), an.texts.at(-1));
  if (process.platform !== 'win32') {
    server.kill('SIGTERM');
    want('SIGTERM: thoát mã 0', (await until(() => exit !== null)) && exit === 0, exit);
    want('SIGTERM: đóng 1001', (await until(() => an.code !== 0)) && an.code === 1001, an.code);
    const saved = JSON.parse(fs.readFileSync(path.join(cwd, 'save/world.json'), 'utf8'));
    want('SIGTERM: đã lưu chỗ đứng', saved.an?.x === 2 && saved.an?.y === 1, saved);
  }
} catch (error) {
  console.log(`FAIL: ${error.message}\n${log.slice(-800)}`);
  failed += 1;
} finally {
  if (exit === null) server.kill();
  await until(() => exit !== null || server.signalCode !== null, 3000);
  fs.rmSync(cwd, { recursive: true, force: true });
}
// Không `process.exit`: Node trên Windows có thể sập khi `fetch` còn giữ socket.
process.exitCode = failed ? 1 : 0;
