// Gửi chuột, bánh xe, phím và bộ gõ thật (CDP) vào `tests/web-input` rồi so từng dòng chương trình in ra.
//
//   node tools/wasm/input.mjs <dist>
import path from 'node:path';
import { openPage } from './cdp.mjs';

const page = await openPage(path.resolve(process.argv[2] ?? ''));
let failed = 0;
let seen = 0; // dòng đã xét
const until = async (check, ms = 4000) => {
  const end = Date.now() + ms;
  while (!check() && Date.now() < end) await page.sleep(10);
  return check();
};
/// Làm `act` rồi chờ đúng các dòng này, không thừa không thiếu.
const step = async (name, act, wanted) => {
  seen = page.lines.length;
  await act();
  await until(() => page.lines.length >= seen + wanted.length);
  await page.sleep(80); // dòng thừa tới muộn cũng phải thấy
  const got = page.lines.slice(seen);
  const ok = JSON.stringify(got) === JSON.stringify(wanted);
  console.log(ok ? `OK   ${name}` : `FAIL ${name}: chờ ${JSON.stringify(wanted)}, thấy ${JSON.stringify(got)}`);
  if (!ok) failed += 1;
};
const BITS = { left: 1, right: 2, middle: 4 };
const mouse = (type, button, buttons, clickCount = 1, at = { x: 200, y: 300 }) =>
  page.send('Input.dispatchMouseEvent', { ...at, type, button, buttons, clickCount });
const click = async (button, count = 1) => {
  await mouse('mousePressed', button, BITS[button], count);
  await page.sleep(60);
  await mouse('mouseReleased', button, 0, count);
  await page.sleep(60);
};
const key = async (name, extra = {}) => {
  const text = name.length === 1 ? { text: name } : {};
  const params = { key: name, windowsVirtualKeyCode: name.length === 1 ? name.toUpperCase().charCodeAt(0) : 1, ...text, ...extra };
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', ...params });
  await page.sleep(60);
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...params, text: undefined });
};
const field = (expression) => page.evaluate(`(() => { const f = document.querySelector('[data-flow-field=chat]'); return ${expression}; })()`);

try {
  const files = [
    'ngoài quyền E3002', 'lách quyền E3002', 'máy khác E3002', 'sai kiểu E4005',
    'ok dòng một|dòng hai: Việt|', 'ok lần hai E4001', 'ok lấy byte sau chữ E4001',
    'tuyệt đối dòng một|dòng hai: Việt|', 'tuyệt đối lần hai E4001', 'tuyệt đối lấy byte sau chữ E4001',
    'byte 616263fffe0a', 'byte lần hai E4001', 'byte thiếu E4001 web.file_bytes: máy chủ trả 404',
    'thiếu E4001 web.file_text: máy chủ trả 404', 'hỏng E4001 web.file_text: file không phải chữ UTF-8',
    'chuyển hướng E4003 web.file_text: không tải được (mất mạng, bị chuyển hướng, hoặc máy chủ không cho trang này đọc)',
  ];
  await until(() => page.lines.length >= files.length, 8000);
  await page.sleep(200);
  // Tải song song nên thứ tự không cố định.
  const same = JSON.stringify([...page.lines].sort()) === JSON.stringify([...files].sort());
  console.log(same ? 'OK   file: chữ, byte, quyền, 404, UTF-8, chuyển hướng' : `FAIL file: ${JSON.stringify(page.lines)}`);
  if (!same) failed += 1;

  await step('chuột trái', () => click('left'), ['clicked left', 'held left ', 'held ']);
  await step('chuột phải', () => click('right'), ['clicked right', 'held right ', 'held ']);
  await step('chuột giữa', () => click('middle'), ['clicked middle', 'held middle ', 'held ']);
  await step('giữ phải rồi bấm thêm trái', async () => {
    await mouse('mousePressed', 'right', 2);
    await page.sleep(60);
    await mouse('mousePressed', 'left', 3);
    await page.sleep(60);
    await mouse('mouseReleased', 'left', 2);
    await page.sleep(60);
    await mouse('mouseReleased', 'right', 0);
  }, ['clicked right', 'held right ', 'clicked left', 'held left right ', 'held right ', 'held ']);
  await step('bấm hai lần', async () => {
    await click('left', 1);
    await click('left', 2);
  }, ['clicked left', 'held left ', 'held ', 'clicked left', 'held left ', 'double', 'held ']);
  await step('bánh xe', () => page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 200, y: 300, deltaX: 0, deltaY: 120 }), ['wheel 120']);
  const touch = async () => {
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 100, y: 200 }] });
    await page.sleep(60);
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.sleep(60);
  };
  await step('chạm hai lần', async () => {
    await touch();
    await touch();
  }, ['clicked left', 'held left ', 'held ', 'clicked left', 'held left ', 'double', 'held ']);
  await step('phím khi không gõ chữ', () => key('w'), ['walk true', 'pressed w false', 'walk false']);

  await step('hiện ô nhập', () => key('F2'), ['shown true']);
  await step('đưa con trỏ vào ô', () => key('F3'), []);
  await step('gõ chữ: phím không lọt vào game', () => key('w'), ['text w']);
  await step('bộ gõ đang ghép', () => page.send('Input.imeSetComposition', { text: 'viê', selectionStart: 3, selectionEnd: 3 }), ['text wviê']);
  await step('Enter khi đang ghép là chốt chữ', () => key('Enter', { windowsVirtualKeyCode: 229 }), []);
  await step('bộ gõ chốt chữ', () => page.send('Input.insertText', { text: 'việt' }), ['text wviệt']);
  await step('chữ dấu rời được gộp', () => page.send('Input.insertText', { text: 'a\u0302\u0301' }), ['text wviệtấ']);
  await step('Enter', () => key('Enter'), ['pressed Enter true']);
  await step('chương trình tự xoá chữ', async () => {
    await field('f.blur()');
    await key('F5');
  }, []);
  if ((await field('f.value')) !== '') {
    console.log(`FAIL ô nhập còn ${await field('f.value')}`);
    failed += 1;
  }
  await step('giới hạn độ dài', async () => {
    await key('F3');
    await page.send('Input.insertText', { text: 'x'.repeat(50) });
  }, [`text ${'x'.repeat(30)}`]);
  await step('bấm ra canvas thì rời ô', async () => {
    await click('left');
    await key('w');
  }, ['clicked left', 'held left ', 'held ', 'walk true', 'pressed w false', 'walk false']);
  await step('chạm ra canvas thì rời ô', async () => {
    await key('F3');
    await touch();
    await key('w');
  }, ['clicked left', 'held left ', 'held ', 'walk true', 'pressed w false', 'walk false']);
  await step('ẩn ô nhập', () => key('F2'), ['shown false']);
  if (await field('f !== null')) {
    console.log('FAIL ô nhập không gọi nữa mà vẫn còn trên trang');
    failed += 1;
  }
  if (page.errors.length > 0) {
    // Trình duyệt tự ghi 404 và chuyển hướng ở nơi khác, không qua console API; có dòng ở đây là lỗi thật.
    console.log(`FAIL lỗi console: ${page.errors.slice(0, 3).join(' | ')}`);
    failed += 1;
  }
  await key('F6');
  await page.sleep(300);
  const banner = await page.evaluate(`document.getElementById('flow-error').textContent`);
  const told = banner.includes('web.clicked: button phải là left/right/middle');
  console.log(told ? 'OK   tên nút sai dừng chương trình kèm lý do' : `FAIL tên nút sai: ${JSON.stringify(banner)}`);
  if (!told) failed += 1;
} catch (error) {
  console.log(`FAIL ${error.stack}`);
  failed += 1;
}
await page.close();
process.exitCode = failed > 0 ? 1 : 0;
