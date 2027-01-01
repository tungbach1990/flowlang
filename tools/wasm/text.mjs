// So chữ của `web.text` (`tests/web/text.flow`) với chữ do chính trình duyệt vẽ, từng điểm ảnh (specs/wasm.md §10.3).
//
//   node tools/wasm/text.mjs <dist> [thư mục lưu ảnh từng cảnh]
//
// Bản đối chiếu là một canvas 2D không cắt gì: cùng chữ, cùng font, cùng chỗ. Nhờ vậy test bắt được dấu bị cắt, nét lạc sang chữ
// khác, và chữ bị xê dịch, mà không phụ thuộc máy có font nào.
import fs from 'node:fs';
import path from 'node:path';
import { openPage } from './cdp.mjs';

const page = await openPage(path.resolve(process.argv[2] ?? ''), { width: 1240, height: 800 });
const shots = process.argv[3];
let failed = 0;
const report = (ok, name, detail) => {
  console.log(ok ? `OK   ${name}` : `FAIL ${name}: ${detail}`);
  if (!ok) failed += 1;
};
const until = async (check, ms = 15000) => {
  const end = Date.now() + ms;
  while (!check() && Date.now() < end) await page.sleep(20);
  return check();
};
const next = async () => {
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'n', text: 'n' });
  await page.sleep(40);
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'n' });
};
const capture = async (name) => {
  const shot = await page.send('Page.captureScreenshot', { format: 'png' });
  if (shots) fs.writeFileSync(path.join(shots, `${name.replaceAll(' ', '-')}.png`), Buffer.from(shot.result.data, 'base64'));
  await page.evaluate(`(async () => {
    const image = new Image();
    image.src = 'data:image/png;base64,${shot.result.data}';
    await image.decode();
    const copy = document.createElement('canvas');
    copy.width = image.width; copy.height = image.height;
    const draw = copy.getContext('2d', { willReadFrequently: true });
    draw.drawImage(image, 0, 0);
    globalThis.shot = draw.getImageData(0, 0, copy.width, copy.height);
  })()`);
};

// Chữ cần có, tính lại ở đây chứ không tin file nguồn: 12 nguyên âm x 6 thanh, thêm Đ.
const TONES = ['', '\u0300', '\u0309', '\u0303', '\u0301', '\u0323'];
const upper = [...'AĂÂEÊIOÔƠUƯY'].flatMap((vowel) => TONES.map((tone) => (vowel + tone).normalize('NFC'))).concat('Đ');
const nfc = [...upper, ...upper.map((text) => text.toLowerCase())];
const ascii = Array.from({ length: 94 }, (_, i) => String.fromCharCode(33 + i)).filter((c) => !'";\\`'.includes(c));
const LISTS = { nfc, nfd: nfc.map((text) => text.normalize('NFD')), ascii };

/// Chạy trong trang. Mỗi chữ: số điểm ảnh lệch quá 64/255 trong ô của nó, và dấu của bản đối chiếu có thật không
/// (`mark`: số điểm ảnh khác chữ trơn) để font thiếu dấu không làm test xanh oan.
const compare = (texts, size) => {
  const { width, height, data } = globalThis.shot;
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const g = canvas.getContext('2d', { willReadFrequently: true });
  g.textBaseline = 'top';
  g.font = `${size}px system-ui, sans-serif`;
  const paint = (list) => {
    g.fillStyle = '#000';
    g.fillRect(0, 0, width, height);
    g.fillStyle = '#fff';
    list.forEach((text, i) => g.fillText(text, 20 + (i % 21) * 56, 20 + Math.floor(i / 21) * 72));
    return g.getImageData(0, 0, width, height).data;
  };
  const wanted = paint(texts);
  const bare = paint(texts.map((text) => text.normalize('NFD').replace(/[\u0300-\u036f]/g, '')));
  const off = new Array(texts.length).fill(0);
  const mark = new Array(texts.length).fill(0);
  let stray = 0;
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const at = (y * width + x) * 4;
      const cell = Math.floor((y - 4) / 72) * 21 + Math.floor((x - 8) / 56);
      const known = x >= 8 && y >= 4 && cell < texts.length;
      if (Math.abs(data[at] - wanted[at]) > 64) {
        if (known) off[cell] += 1;
        else stray += 1;
      }
      if (known && Math.abs(wanted[at] - bare[at]) > 64) mark[cell] += 1;
    }
  }
  return { off, mark, stray };
};

try {
  for (const size of [12, 16, 24, 40]) {
    for (const [kind, texts] of Object.entries(LISTS)) {
      const name = `${kind} ${size}`;
      if (name !== 'nfc 12') await next();
      if (!(await until(() => page.lines.includes(`cảnh ${name}`)))) throw new Error(`cảnh ${name} không tới: ${page.lines.slice(-2)} ${page.errors}`);
      await page.sleep(120);
      const sent = page.lines.findLast((line) => line.startsWith('chữ '))?.slice(4);
      if (sent !== texts.join(' ')) throw new Error(`cảnh ${name}: chữ trong tests/web/text.flow khác danh sách cần thử (mất dạng tổ hợp?)`);
      await capture(name);
      const { off, mark, stray } = await page.evaluate(`(${compare})(${JSON.stringify(texts)}, ${size})`);
      const wrong = texts.filter((_, i) => off[i] > 0).map((text) => text.normalize('NFC'));
      report(wrong.length === 0 && stray === 0, `${name}: ${texts.length} chữ đúng từng điểm ảnh`,
        `${wrong.length} chữ sai: ${wrong.join(' ')} (nhiều nhất ${Math.max(...off)} điểm ảnh, ngoài ô ${stray})`);
      if (kind !== 'ascii') {
        const plain = (text) => text.normalize('NFD').replace(/[\u0300-\u036f]/g, '') === text.normalize('NFD');
        const blind = texts.filter((text, i) => !plain(text) && mark[i] === 0).map((text) => text.normalize('NFC'));
        report(blind.length === 0, `${name}: bản đối chiếu có dấu`, `font của máy không vẽ dấu cho ${blind.join(' ')}`);
      }
    }
  }
  await next();
  if (!(await until(() => page.lines.includes('cảnh chữ liền')))) throw new Error('cảnh chữ liền không tới');
  await page.sleep(120);
  await capture('chu lien');
  const { ink, off } = await page.evaluate(`(() => {
    const { width, data } = globalThis.shot;
    let ink = 0, off = 0;
    for (let y = 0; y < 90; y += 1) for (let x = 0; x < width; x += 1) {
      const top = data[(y * width + x) * 4], low = data[((y + 100) * width + x) * 4];
      if (top > 64) ink += 1;
      if (Math.abs(top - low) > 2) off += 1;
    }
    return { ink, off };
  })()`);
  report(ink > 1000 && off === 0, 'chữ liền: dạng tổ hợp vẽ như dạng dựng sẵn', `${off} điểm ảnh khác, ${ink} điểm ảnh có mực`);
  report(page.errors.length === 0, 'không có lỗi console', page.errors.slice(0, 3).join(' | '));
} catch (error) {
  report(false, 'chạy hết các cảnh', error.message);
}
await page.close();
process.exit(failed > 0 ? 1 : 0);
