// Chạy `demos/3d-scene` trong Chrome headless: tải được file lưới, vẽ được, dựng lại cảnh nhiều lần mà GPU không giữ thêm.
//
//   node tools/wasm/scene.mjs <dist> [ảnh.png]
import fs from 'node:fs';
import path from 'node:path';
import { openPage } from './cdp.mjs';

const page = await openPage(path.resolve(process.argv[2] ?? ''));
const failures = [];
const expect = (name, ok, detail) => {
  if (ok) console.log(`OK   ${name}`);
  else failures.push(`${name}: ${detail}`);
};
const stats = () => page.evaluate('({ ...__flowGfxStats })');
/// Chờ cảnh dựng xong: đủ texture và có vẽ.
const settled = async () => {
  let last = -1;
  for (let turn = 0; turn < 60; turn += 1) {
    await page.sleep(150);
    const now = await stats();
    if (now.texture_bytes > 0 && now.texture_bytes === last) return now;
    last = now.texture_bytes;
  }
  throw new Error(`texture không tải xong: ${JSON.stringify(await stats())}`);
};
try {
  const first = await settled();
  await page.sleep(300);
  const later = await stats();
  const calls = (later.draw_calls - first.draw_calls) / (later.flushes - first.flushes);
  expect('đất, nhà, cây, nước và nhân vật đều vẽ', calls >= 5, `${calls} draw call mỗi khung`);
  for (let turn = 0; turn < 4; turn += 1) {
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'r', text: 'r' });
    await page.sleep(60);
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'r' });
    await settled();
  }
  const last = await stats();
  const same = last.texture_bytes === first.texture_bytes && last.mesh_bytes === first.mesh_bytes;
  expect('dựng lại cảnh 4 lần không giữ thêm bộ nhớ GPU', same, JSON.stringify([first, last]));
  if (process.argv[3]) {
    const shot = await page.send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(process.argv[3], Buffer.from(shot.result.data, 'base64'));
  }
  expect('không lỗi console', page.errors.length === 0, page.errors.slice(0, 3).join(' | '));
} catch (error) {
  failures.push(error.stack);
}
for (const line of failures) console.error(`FAIL: ${line}`);
await page.close();
process.exitCode = failures.length > 0 ? 1 : 0;
