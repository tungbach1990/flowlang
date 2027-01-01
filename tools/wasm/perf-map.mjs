// Đo `bench/gfx-map` (650 nhóm, 47.040 tứ giác đất, 445.440 tam giác mô hình, 1.200 sprite) ở 1920 x 1080.
//
//   flow build bench/gfx-map/main.flow --target web --release --out target/gfx-map
//   node tools/wasm/perf-map.mjs target/gfx-map [giây mỗi lần đo] [ảnh chụp.png]
//
// In p50/p99 của: khoảng cách hai khung, CPU của riêng `gfx.flush`, CPU cả khung (wasm + glue). Khoảng cách khung bị màn hình
// chặn ở 16,7 ms; `CPU khung` mới cho biết còn dư bao nhiêu. `GPU gfx.flush` đo bằng
// EXT_disjoint_timer_query_webgl2 nếu máy có; ở 60 FPS card tự hạ xung nên số này chỉ tin được khi đặt `UNCAPPED=1` (bỏ trần khung hình).
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { openPage } from './cdp.mjs';

const root = path.resolve(process.argv[2] ?? '');
const seconds = Number(process.argv[3] ?? 5);

/// PNG RGBA `size` x `size`; `paint(x, y)` trả bốn byte.
function png(width, height, paint) {
  const chunk = (type, body) => {
    const out = Buffer.alloc(body.length + 12);
    out.writeUInt32BE(body.length, 0);
    out.write(type, 4, 'latin1');
    body.copy(out, 8);
    out.writeUInt32BE(zlib.crc32(out.subarray(4, body.length + 8)), body.length + 8);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 6, 0, 0, 0], 8);
  const rows = Buffer.alloc(height * (width * 4 + 1));
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) rows.set(paint(x, y), y * (width * 4 + 1) + 1 + x * 4);
  }
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}

const assets = path.join(root, 'assets');
fs.mkdirSync(assets, { recursive: true });
for (let n = 0; n < 100; n += 1) {
  const image = png(256, 256, (x, y) => {
    const grain = (Math.imul(x * 374761393 + y * 668265263 + n * 97, 1274126177) >>> 24) & 63;
    return [90 + ((n * 37) % 100) + grain, 90 + ((n * 59) % 100) + grain, 70 + ((n * 83) % 100) + grain, (x >> 5) & 1 && (y >> 5) & 1 ? 0 : 255];
  });
  fs.writeFileSync(path.join(assets, `${n}.png`), image);
}
for (let n = 0; n < 6; n += 1) {
  const image = png(128, 48, (x, y) => (Math.hypot((x % 32) - 16, y - 24) < 14 ? [40 * n, 200 - 30 * n, 120, 255] : [0, 0, 0, 0]));
  fs.writeFileSync(path.join(assets, `s${n}.png`), image);
}

// Mỗi khung: [thời điểm, CPU flush, CPU khung, draw call, tam giác] cộng dồn.
const preload = `globalThis.samples = [];
  const watch = (now) => {
    const s = globalThis.__flowGfxStats;
    if (s) samples.push([now, s.cpu_ms, s.frame_ms, s.draw_calls, s.triangles]);
    requestAnimationFrame(watch);
  };
  requestAnimationFrame(watch);
  globalThis.gpu = [];
  let flush = null;
  Object.defineProperty(globalThis, '__flowGfxFlush', {
    configurable: true,
    get: () => flush && ((...args) => {
      const gl = document.getElementById('app').getContext('webgl2');
      const timer = gl.getExtension('EXT_disjoint_timer_query_webgl2');
      if (!timer) return flush(...args);
      const query = gl.createQuery();
      gl.beginQuery(timer.TIME_ELAPSED_EXT, query);
      flush(...args);
      gl.endQuery(timer.TIME_ELAPSED_EXT);
      const read = () => {
        if (!gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) return void setTimeout(read, 5);
        if (!gl.getParameter(timer.GPU_DISJOINT_EXT)) gpu.push(gl.getQueryParameter(query, gl.QUERY_RESULT) / 1e6);
        gl.deleteQuery(query);
      };
      setTimeout(read, 5);
    }),
    set: (value) => { flush = value; },
  });`;
const page = await openPage(root, { width: 1920, height: 1080, gpu: true, preload, flags: process.env.UNCAPPED ? ['--disable-gpu-vsync', '--disable-frame-rate-limit'] : [] });
await page.send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
const waitLine = async (text, ms = 30000) => {
  const end = Date.now() + ms;
  while (!page.lines.includes(text)) {
    if (Date.now() > end) throw new Error(`không thấy "${text}": ${JSON.stringify(page.errors)}`);
    await page.sleep(20);
  }
};
const key = async (name) => {
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: name, text: name });
  await page.sleep(50);
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: name });
};
const at = (sorted, part) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))].toFixed(2);
const print = (name, samples) => {
  const steps = samples.slice(1).map((now, index) => now.map((value, k) => value - samples[index][k]));
  const column = (k) => steps.map((step) => step[k]).sort((a, b) => a - b);
  const text = (k) => `p50 ${at(column(k), 0.5)} p99 ${at(column(k), 0.99)} max ${at(column(k), 1)}`;
  const fps = ((samples.length - 1) * 1000) / (samples[samples.length - 1][0] - samples[0][0]);
  const last = steps[steps.length - 1];
  console.log(`${name}: ${steps.length} khung · ${fps.toFixed(1)} FPS · ${last[3]} draw call · ${last[4]} tam giác`);
  console.log(`  khoảng cách khung (ms)  ${text(0)}`);
  console.log(`  CPU gfx.flush (ms)      ${text(1)}`);
  console.log(`  CPU khung (ms)          ${text(2)}`);
};
const measure = async (name) => {
  await page.sleep(700);
  await page.evaluate('samples.length = 0; gpu.length = 0');
  await page.sleep(seconds * 1000);
  print(name, await page.evaluate('samples'));
  const times = (await page.evaluate('gpu')).sort((a, b) => a - b);
  console.log(`  GPU gfx.flush (ms)      ${times.length > 0 ? `p50 ${at(times, 0.5)} p99 ${at(times, 0.99)} max ${at(times, 1)}` : 'máy không cho đo'}`);
};

/// Sprite đổ bóng (phím `c`). Chênh lệch nhỏ hơn độ nhiễu của một lượt, nên đo xen kẽ năm vòng rồi lấy trung vị của p50.
const compareCasting = async () => {
  const rounds = new Map([0, 100, 500, 1200].map((count) => [count, []]));
  for (let round = 0; round < 5; round += 1) {
    for (const count of [100, 500, 1200, 0]) {
      page.lines.length = 0;
      await key('c');
      await waitLine(`đổ bóng ${count}`);
      await page.sleep(200);
      await page.evaluate('samples.length = 0; gpu.length = 0');
      await page.sleep(1000);
      const samples = await page.evaluate('samples');
      const gpu = (await page.evaluate('gpu')).sort((a, b) => a - b);
      const middle = (k) => Number(at(samples.slice(1).map((now, index) => now[k] - samples[index][k]).sort((a, b) => a - b), 0.5));
      const last = samples[samples.length - 1];
      rounds.get(count).push([(last[0] - samples[0][0]) / (samples.length - 1), middle(1), middle(2), gpu.length > 0 ? Number(at(gpu, 0.5)) : NaN]);
    }
  }
  console.log('số sprite đổ bóng, bóng nắng đứng yên (ms): một khung · CPU gfx.flush · CPU khung · GPU gfx.flush');
  for (const [count, seen] of rounds) {
    const text = [0, 1, 2, 3].map((k) => seen.map((one) => one[k]).sort((a, b) => a - b)[2].toFixed(2));
    console.log(`  ${String(count).padStart(4)}: ${text.join(' · ')}`);
  }
};

try {
  await page.sleep(3000);
  console.log(await page.evaluate(`(() => {
    const canvas = document.querySelector('canvas');
    const gl = canvas.getContext('webgl2');
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    return gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) + ' · canvas ' + canvas.width + 'x' + canvas.height;
  })()`));
  await measure('một texture');
  await page.evaluate('samples.length = 0');
  await key('t');
  await waitLine('nạp xong');
  // Khung báo "nạp xong" tự dựng lại 650 nhóm trong mã của chương trình, nên không tính vào phần nạp.
  const loading = await page.evaluate('samples');
  print('đang nạp 100 texture 256x256', loading.slice(0, -2));
  await measure('100 texture');
  if (process.argv[4]) {
    const shot = await page.send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(process.argv[4], Buffer.from(shot.result.data, 'base64'));
  }
  await key('s');
  await measure('100 texture, bóng nắng đứng yên');
  await compareCasting();
  await key('s');
  await measure('100 texture, vẽ lại bóng mỗi khung');
  if (process.argv[5]) {
    const shot = await page.send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(process.argv[5], Buffer.from(shot.result.data, 'base64'));
  }
  await key('s');
  await key('o');
  await measure('100 texture, sprite dùng 6 ảnh riêng');
  if (page.errors.length > 0) throw new Error(`lỗi console: ${page.errors.slice(0, 3).join(' | ')}`);
} catch (error) {
  console.error(`FAIL: ${error.stack}`);
  process.exitCode = 1;
}
await page.close();
