import { spawn, execSync } from 'node:child_process';
// Đo RAM/thread/CPU của demos/ws-chat-server khi có nhiều kết nối rảnh, và độ trễ phát cho cả phòng (docs/perf.md).
//
//   node tools/ws/idle.mjs <exe của ws-chat-server> <số kết nối, tối đa 2000>      (Windows: đọc tiến trình qua PowerShell)
const [exe, n] = [process.argv[2], Number(process.argv[3])];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const srv = spawn(exe, [], { stdio: 'ignore' });
const stat = () => execSync(`powershell -NoProfile -Command "$p=Get-Process -Id ${srv.pid}; '{0:N1} MB, {1} thread, {2:N2} s CPU' -f ($p.WorkingSet64/1MB), $p.Threads.Count, $p.TotalProcessorTime.TotalSeconds"`).toString().trim();
try {
  await sleep(1500); console.log('0 kết nối:', stat());
  const cs = [];
  for (let i = 0; i < n; i += 100) cs.push(...(await Promise.all(Array.from({ length: Math.min(100, n - i) }, (_, k) => new Promise((res, rej) => { const w = new WebSocket('ws://127.0.0.1:8091/room?name=u' + (i + k)); w.last = null; w.onopen = () => res(w); w.onerror = () => rej(new Error('không mở được ở ' + (i + k))); w.onmessage = (e) => { w.last = e.data; w.at = performance.now(); }; })))));
  await sleep(3000); console.log(n + ' kết nối:', stat());
  await sleep(10000); console.log('sau 10 s rảnh:', stat());
  const t = []; for (let r = 0; r < 20; r++) { const s = performance.now(); cs[0].send('m' + r); while (!cs.every((c) => c.last === 'u0: m' + r)) await sleep(1); t.push(Math.max(...cs.map((c) => c.at)) - s); }
  t.sort((a, b) => a - b); console.log(`phát tới ${n}: p50 ${t[10].toFixed(1)} ms, max ${t[19].toFixed(1)} ms`); console.log('sau phát:', stat());
} finally { srv.kill(); process.exit(0); }
