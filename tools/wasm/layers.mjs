// Đọc điểm ảnh của `tests/web/layers.flow` trong Chrome headless: lớp 2D còn trên `gfx`, vật thể thêm sau
// vẫn hiện, chuột phải không tính là `web.clicked`.
//
//   node tools/wasm/layers.mjs <dist>
import path from 'node:path';
import { openPage } from './cdp.mjs';

const page = await openPage(path.resolve(process.argv[2] ?? ''));
const failures = [];
/// Màu trên ảnh chụp thật (không đọc từ WebGL: buffer đã bị xoá sau khi hiện).
const pixels = async (points) => {
  const shot = await page.send('Page.captureScreenshot', { format: 'png' });
  return page.evaluate(`(async () => {
    const image = new Image();
    image.src = 'data:image/png;base64,${shot.result.data}';
    await image.decode();
    const copy = document.createElement('canvas');
    copy.width = image.width; copy.height = image.height;
    const draw = copy.getContext('2d');
    draw.drawImage(image, 0, 0);
    return ${JSON.stringify(points)}.map(([x, y]) => [...draw.getImageData(x, y, 1, 1).data].slice(0, 3));
  })()`);
};
const expect = (name, color, check) => {
  if (check(color)) console.log(`OK   ${name}`);
  else failures.push(`${name}: điểm ảnh ${color}`);
};
const mouse = async (button, buttons) => {
  const at = { x: 200, y: 300, button, clickCount: 1 };
  await page.send('Input.dispatchMouseEvent', { ...at, type: 'mousePressed', buttons });
  await page.send('Input.dispatchMouseEvent', { ...at, type: 'mouseReleased', buttons: 0 });
  await page.sleep(300);
};

await page.sleep(1200);
const [width, height] = await page.evaluate('[innerWidth, innerHeight]');
const spots = [[40, 40], [Math.floor(width / 2), Math.floor(height / 2)], [width - 40, 40]];
const blue = ([r, g, b]) => b > 200 && r < 60 && g < 60;

let [corner, center, flag] = await pixels(spots);
expect('lớp 2D còn nguyên khi vẽ cùng gfx', corner, ([r, g, b]) => g > 200 && r < 60 && b < 60);
expect('vật thể thêm sau khung đầu vẫn hiện', center, ([r, g, b]) => r > 150 && g < 60 && b < 60);
await mouse('right', 2);
[, , flag] = await pixels(spots);
expect('chuột phải không tính là web.clicked', flag, (color) => !blue(color));
await mouse('left', 1);
[, , flag] = await pixels(spots);
expect('chuột trái là web.clicked', flag, blue);
if (page.errors.length > 0) failures.push(`lỗi console: ${page.errors.slice(0, 3).join(' | ')}`);
for (const line of failures) console.error(`FAIL: ${line}`);
await page.close();
process.exit(failures.length > 0 ? 1 : 0);
