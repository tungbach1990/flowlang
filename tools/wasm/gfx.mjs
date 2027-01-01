// Đọc điểm ảnh từng cảnh của `tests/web/gfx.flow` trong Chrome headless (specs/wasm.md §12).
//
//   node tools/wasm/gfx.mjs <dist> [thư mục lưu ảnh từng cảnh]
//
// Mặc định vẽ bằng CPU (SwiftShader, trên Windows mới là WARP). `GPU=1` dùng card thật; trên Windows cả hai đều qua Direct3D 11.
import fs from 'node:fs';
import path from 'node:path';
import { openPage } from './cdp.mjs';

const page = await openPage(path.resolve(process.argv[2] ?? ''), { width: 1200, height: 700, gpu: Boolean(process.env.GPU) });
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
const stats = () => page.evaluate('({ ...__flowGfxStats })');
const key = async (name) => {
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: name, text: name });
  await page.sleep(40);
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: name });
};

let width = 0;
let height = 0;
let data = null; // điểm ảnh của cảnh đang xét
const capture = async (name) => {
  const shot = await page.send('Page.captureScreenshot', { format: 'png' });
  if (shots) fs.writeFileSync(path.join(shots, `${name.replaceAll(' ', '-')}.png`), Buffer.from(shot.result.data, 'base64'));
  const text = await page.evaluate(`(async () => {
    const image = new Image();
    image.src = 'data:image/png;base64,${shot.result.data}';
    await image.decode();
    const copy = document.createElement('canvas');
    copy.width = image.width; copy.height = image.height;
    const draw = copy.getContext('2d', { colorSpace: 'srgb' });
    draw.drawImage(image, 0, 0);
    const { data } = draw.getImageData(0, 0, copy.width, copy.height);
    let out = '';
    for (let i = 0; i < data.length; i += 8190) out += btoa(String.fromCharCode(...data.subarray(i, i + 8190)));
    return out;
  })()`);
  data = Buffer.from(text, 'base64');
};
const pixel = (x, y) => [...data.subarray((Math.round(y) * width + Math.round(x)) * 4, (Math.round(y) * width + Math.round(x)) * 4 + 3)];
/// Điểm trên màn hình của `(x, y)` ở mặt phẳng z = 0 với camera mặc định.
const at = (x, y) => pixel(width / 2 + (x * height) / 10, height / 2 - (y * height) / 10);
const near = (color, wanted, slack = 2) => color.every((value, index) => Math.abs(value - wanted[index]) <= slack);
const expect = (name, color, wanted, slack) => report(near(color, wanted, slack), name, `thấy ${color}, chờ ${wanted}`);

let scenes = 0;
const scene = async (name) => {
  if (scenes > 0) await key('n');
  scenes += 1;
  const ready = await until(() => page.lines.includes(`cảnh ${name}`));
  if (!ready) throw new Error(`cảnh ${name} không tới; ${JSON.stringify(page.lines.slice(-3))} ${JSON.stringify(page.errors)}`);
  await page.sleep(120);
  await capture(name);
};

const RED = [255, 0, 0];
const GREEN = [0, 255, 0];
const BLUE = [0, 0, 255];
const WHITE = [255, 255, 255];
const BLACK = [0, 0, 0];

try {
  [width, height] = await page.evaluate('[innerWidth, innerHeight]');
  console.log(await page.evaluate(`(() => {
    const gl = document.createElement('canvas').getContext('webgl2');
    return 'card: ' + gl.getParameter(gl.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL);
  })()`));

  await scene('mặt phẳng');
  expect('K1 mặt phẳng hiện khi nhìn từ trên', at(0, 0), [255, 128, 0]);
  expect('K1 góc màn hình là nền', pixel(4, 4), BLACK);
  // Cạnh 10, cách 14: nửa cạnh trên màn hình = 5/14 / tan(0,45) x nửa chiều cao.
  const half = ((5 / 14 / Math.tan(0.45)) * height) / 2;
  expect('K1 mép trong', pixel(width / 2 + half - 4, height / 2 - half + 4), [255, 128, 0]);
  expect('K1 mép ngoài', pixel(width / 2 + half + 4, height / 2 - half - 4), BLACK);

  await scene('texture');
  expect('K2 góc trên trái của ảnh là (0,0)', at(-6.5, 4), RED);
  expect('K2 trên phải', at(-3.5, 4), GREEN);
  expect('K2 dưới trái', at(-6.5, 1), BLUE);
  expect('K2 dưới phải', at(-3.5, 1), WHITE);
  const cells = (x0) => Array.from({ length: 8 }, (_, k) => at(x0 - 2 + 0.25 + k * 0.5, 2.5));
  report(cells(0).every((c, k) => near(c, k % 2 ? BLUE : RED)), 'K3 uv 0..4 lặp 4 lần', JSON.stringify(cells(0)));
  report(cells(5).every((c, k) => near(c, k ? BLUE : RED)), 'K3 không lặp thì kéo dài mép', JSON.stringify(cells(5)));
  expect('K4 texture 200, bóng 128, cộng 20', at(-5, -2.5), [120, 120, 120]);
  expect('alpha của PNG không bị nhân sẵn', at(-2, -2.5), [100, 50, 25]);
  expect('K12 texture 404 vẽ bằng màu', at(1, -2.5), BLUE);
  expect('lưới chỉ có pos: pháp tuyến hướng lên', at(4, -2.5), [64, 64, 64]);
  expect('màu của đỉnh', at(7, -2.5), [128, 128, 0]);
  report(page.lines[0] === 'texture hỏng sớm loading', 'gfx.texture trả về ngay', page.lines[0]);
  const lost = page.errors.filter((text) => text.includes('khong-co.png') && text.includes('404'));
  report(lost.length === 1 && page.errors.length === 1, 'K12 báo lỗi đúng một lần', JSON.stringify(page.errors));

  await scene('đục lỗ');
  expect('K5 thấy vật sau qua lỗ', at(-1.5, 0), RED);
  expect('K5 phần đặc che được vật vẽ sau', at(1.5, 0), GREEN);

  await scene('chung lưới');
  const GREY = [200, 200, 200];
  report([-4, 0, 4].every((x) => near(at(x, 0), GREY)), 'K6 vật liệu một', JSON.stringify([-4, 0, 4].map((x) => at(x, 0))));
  const halves = [-2, 2].map((x) => [at(x - 0.4, 0), at(x + 0.4, 0)]);
  report(halves.every(([l, r]) => near(l, RED) && near(r, GREEN)), 'K6 vật liệu hai', JSON.stringify(halves));
  expect('K6 bản sao thứ hai của nhóm', at(-2.4, 3), RED);

  await scene('lật gương');
  // Tấm nghiêng 45 độ phóng `sx` theo x: pháp tuyến đúng là (1/sx, 0, 1), không phải (sx, 0, 1).
  const lit = (sx) => Array(3).fill(255 * (0.25 + (0.75 / sx) / Math.hypot(1 / sx, 1)));
  const LIT = lit(0.9);
  const DARK = [64, 64, 64];
  expect('K7 không lật: sáng', at(-4, 3), LIT);
  expect('K7 lật gương: vẫn hiện, sáng đúng phía', at(-2, 3), DARK);
  expect('K7 lật gương, hai mặt', at(0, 3), DARK);
  expect('phóng không đều: pháp tuyến đúng', at(3, 3), lit(1.8));
  expect('quay lưng, một mặt: không thấy', at(-4, 0), BLACK);
  expect('quay lưng, hai mặt: pháp tuyến đảo chiều', at(-1, 0), lit(1));
  expect('lật theo z trong draw_batch', at(2, 0), DARK);
  expect('draw_batch: bản không lật', at(4, 0), LIT);
  const group = [-3, -1, 1].map((x) => at(x, -3));
  report(near(group[0], DARK) && near(group[1], LIT) && near(group[2], DARK), 'K7 nhóm trộn bản lật và không lật', JSON.stringify(group));

  await scene('sprite');
  expect('K8 sprite trước hộp', at(-2.1, 0.8), GREEN);
  expect('K8 sprite sau hộp bị che', at(1.85, 0.8), RED);
  expect('bias, color và alpha của sprite', at(0, 0.8), [127, 64, 0]);

  await scene('sát tường');
  // Chiếu điểm lên màn hình với camera nghiêng 50 độ: `up` là trục lên của màn hình.
  const eye = [0, 7.66044, 6.42788];
  const up = [0, 0.642788, -0.766044];
  const project = (p) => {
    const d = p.map((value, axis) => value - eye[axis]);
    const depth = -(d[1] * 0.766044 + d[2] * 0.642788);
    const scale = height / 2 / Math.tan(0.45) / depth;
    return pixel(width / 2 + d[0] * scale, height / 2 - (d[1] * up[1] + d[2] * up[2]) * scale);
  };
  const body = (x, z, tall) => project([x, up[1] * tall, z + up[2] * tall]);
  expect('K8 chân sprite sát tường', body(-1.5, 0, 0.2), GREEN);
  expect('K8 giữa thân không bị tường cắt', body(-1.5, 0, 1.2), GREEN);
  expect('K8 đầu không bị tường cắt', body(-1.5, 0, 2.3), GREEN);
  expect('K8 sprite sau tường bị che', body(1.5, -0.8, 0.8), RED);

  await scene('thứ tự');
  expect('K9 blend rồi sprite', at(-5, 0), GREEN);
  expect('K9 sprite rồi blend', at(-2, 0), [0, 127, 128]);
  expect('K9 sprite nằm giữa hai lần blend', at(2, 0), [128, 255, 128]);
  expect('alpha "add" cộng màu', at(5, 0), [51, 255, 51]);

  await scene('hai lần flush');
  expect('K10 vật lần sau bị vật lần trước che', at(0, 0), RED);
  expect('K10 chỗ không bị che vẫn hiện', at(1.8, 0), BLUE);
  expect('K10 sprite không ghi độ sâu', at(-2.6, 0), BLUE);

  const perFlush = async () => {
    const before = await stats();
    await page.sleep(400);
    const after = await stats();
    return (after.draw_calls - before.draw_calls) / (after.flushes - before.flushes);
  };
  await scene('sau lưng');
  let calls = await perFlush();
  report(calls === 1, 'K13 nhóm sau lưng camera không tốn draw call', `${calls} mỗi flush`);
  await scene('trước mặt');
  calls = await perFlush();
  report(calls === 2, 'K13 nhóm trước mặt được vẽ', `${calls} mỗi flush`);

  await scene('sương');
  expect('R10 sương mù trên lưới', at(-3, 0), [255, 128, 128]);
  expect('R10 sương mù trên sprite', at(0, 0), [128, 255, 128]);
  expect('R10 tắt sương', at(3, 0), RED);
  report(near(at(5.6, 0), GREEN) && near(at(6.4, 0), RED), 'R12 dịch uv', JSON.stringify([at(5.6, 0), at(6.4, 0)]));

  await page.evaluate(`(() => {
    const upload = WebGL2RenderingContext.prototype.texImage2D;
    globalThis.uploads = 0;
    WebGL2RenderingContext.prototype.texImage2D = function (...args) { globalThis.uploads += 1; return upload.apply(this, args); };
  })()`);
  await scene('atlas');
  const uploads = await page.evaluate('uploads');
  report(uploads > 10 && uploads <= 60, 'R15 atlas lên GPU nhiều nhất một lần mỗi khung', `${uploads} lần trong khoảng 60 khung`);
  report([[104, 104], [160, 160], [224, 224]].every(([x, y]) => near(pixel(x, y), RED)), 'K14 ảnh còn nguyên khi chữ làm đầy atlas', '');
  expect('K14 web.rect vẫn đặc màu', pixel(325, 125), GREEN);
  expect('K14 gfx.sprite vẫn đúng ảnh', at(0, -3), GREEN);
  let ink = 0;
  for (let x = 400; x < 450; x += 1) for (let y = 100; y < 140; y += 1) if (pixel(x, y)[0] > 200) ink += 1;
  report(ink > 60 && ink < 900, 'K14 chữ cũ còn nguyên', `${ink} điểm sáng`);

  const kept = (await stats()).texture_bytes;
  await scene('tạo xoá');
  report((await stats()).texture_bytes === kept, 'K11 tạo rồi xoá 200 texture 1024x1024', `${(await stats()).texture_bytes - kept} byte còn lại`);

  // Ranh giới đỏ/xanh ở x = 0, một điểm ảnh gốc rộng 2 đơn vị. Tỉ lệ xanh theo khoảng cách `d` (điểm ảnh gốc) tới ranh giới.
  await scene('sprite nét');
  const blend = (d, slope) => {
    const green = Math.min(Math.max(0.5 + d * slope, 0), 1);
    return [255 * (1 - green), 255 * green, 0];
  };
  const row = (y, slope, side = 1) => {
    const steps = [-0.4, -0.3, -0.15, 0, 0.15, 0.3, 0.4];
    const seen = steps.map((d) => at(d * 2, y));
    // Một điểm màn hình lệch tối đa 1/140 điểm ảnh gốc, nhân `slope` 2 là dưới 4 mức màu.
    return [steps.every((d, k) => near(seen[k], blend(d * side, slope), 5)), JSON.stringify(seen)];
  };
  report(row(2, 1)[0], 'sprite mặc định hoà đều giữa hai điểm ảnh', row(2, 1)[1]);
  report(row(-1, 2)[0], 'sprite sharp giữ nguyên màu quanh tâm, chỉ hoà ở mép', row(-1, 2)[1]);
  report(row(-4, 2, -1)[0], 'sprite sharp lật ngang vẫn đối xứng', row(-4, 2, -1)[1]);
  calls = await perFlush();
  report(calls === 1, 'sprite sharp và mặc định chung một draw call', `${calls} mỗi flush`);

  // Tường trắng ở z = 0; vật cao hơn tường `z` đổ bóng lệch sang phải `z`.
  const half128 = [128, 128, 128];
  await scene('bóng nắng');
  expect('bóng của hộp nằm đúng chỗ', at(0, 0), half128);
  const edges = [-0.9, 0.9, -1.1, 1.1].map((x) => at(x, 0));
  const placed = near(edges[0], half128) && near(edges[1], half128) && near(edges[2], WHITE) && near(edges[3], WHITE);
  report(placed, 'mép bóng đúng chỗ', JSON.stringify(edges));
  expect('bóng nhân cùng bóng của lightmap, rgb của lightmap giữ nguyên', at(-1, -3.5), [70, 70, 70]);
  expect('lightmap ngoài bóng', at(1, -3.5), [120, 120, 120]);
  expect('lá: nửa trong suốt để nắng qua', at(2.5, 3), WHITE);
  expect('lá: nửa đặc đổ bóng', at(3.5, 3), half128);
  expect('lá lật gương: nửa đặc đổ bóng', at(-3.5, 3), half128);
  expect('lá lật gương: nửa trong suốt để nắng qua', at(-2.5, 3), WHITE);
  expect('vật ngoài màn hình vẫn đổ bóng', at(5, -0.2), half128);
  expect('gfx.draw nhận bóng', at(4.5 / 0.95, 0.25 / 0.95), [0, 0, 128]);
  expect('gfx.draw không đổ bóng', at(-4, 0), WHITE);
  report((await stats()).shadow_copies === 0, 'không vật động nào có cast: không dựng bản đồ thứ hai', `${(await stats()).shadow_copies} lần chép`);
  const passes = async () => (await stats()).shadow_passes;
  let before = await passes();
  await page.sleep(300);
  report(before > 0 && (await passes()) === before, 'cảnh đứng yên thì không vẽ lại bóng', `${before} rồi ${await passes()}`);

  await scene('bỏ bóng vẽ sẵn');
  expect('baked 0: chỉ còn bóng nắng', at(-1, -3.5), [120, 120, 120]);
  expect('baked 0: ngoài bóng còn ánh đèn vẽ sẵn', at(1, -3.5), [220, 220, 220]);

  before = await passes();
  await scene('tắt bóng');
  report(near(at(0, 0), WHITE) && (await passes()) === before, 'strength 0: không bóng, không vẽ bản đồ', `${at(0, 0)}`);

  await scene('bóng trên sprite');
  // Chân ở z = 1 nên hình to hơn 10/9; thân cao 1,6.
  const DIM = [0, 128, 0];
  const body2 = (x) => [0.1, 0.8, 1.4].map((y) => at((x * 10) / 9, (y * 10) / 9));
  report(body2(-1).every((c) => near(c, DIM)), 'chân trong bóng: cả sprite tối đều', JSON.stringify(body2(-1)));
  report(body2(1.5).every((c) => near(c, GREEN)), 'chân ngoài nắng: cả sprite sáng', JSON.stringify(body2(1.5)));

  await scene('giữ bóng');
  const step = async (name, wanted) => {
    const from = await passes();
    await key('m');
    await page.sleep(150);
    const drawn = (await passes()) - from;
    report(drawn === wanted, name, `vẽ lại ${drawn} lần, chờ ${wanted}`);
  };
  before = await passes();
  await page.sleep(300);
  report((await passes()) === before, 'khung chia ba lần flush không vẽ lại bóng', `${(await passes()) - before} lần`);
  expect('sprite ở lần flush sau vẫn nhận bóng', at(-10 / 9, 1.5), DIM);
  await step('nắng lệch 0,2 độ: giữ bóng', 0);
  await step('nắng lệch 0,3 độ: vẽ lại một lần', 1);
  await capture('trước khi đi');
  const stood = Buffer.from(data);
  await step('tâm đi gần: giữ bóng', 0);
  await step('tâm đi xa: vẽ lại một lần', 1);
  await capture('sau khi đi');
  let worst = 0;
  for (let i = 0; i < data.length; i += 1) worst = Math.max(worst, Math.abs(data[i] - stood[i]));
  report(worst <= 2, 'vẽ lại quanh tâm mới: mép bóng không nhúc nhích', `lệch tới ${worst} mức màu`);
  expect('nhóm chưa có thì chưa đổ bóng', at(0, 3), WHITE);
  await step('thêm một nhóm: vẽ lại một lần', 1);
  await capture('thêm nhóm');
  expect('nhóm mới đổ bóng', at(0, 3), half128);

  await scene('nắng thấp');
  let dirty = 0;
  for (let x = 0; x < width; x += 3) for (let y = 0; y < height; y += 3) if (pixel(x, y)[0] < 253) dirty += 1;
  report(dirty === 0, 'mặt phẳng không tự đổ bóng lên mình', `${dirty} điểm tối`);

  // Điểm trên sân ứng với độ cao `h`, lệch ngang `s` của tấm hình đứng ở `foot` (nắng của `yard`).
  const SLANT = Math.SQRT1_2;
  const fall = (foot, h, s = 0) => project([foot[0] + (s + h) * SLANT, 0, foot[2] + (s - h) * SLANT]);
  await scene('bóng vật động');
  const lone = [0, 0, 1];
  report([0.8, 1.1, 1.45].every((h) => near(fall(lone, h), half128)), 'nhân vật giữa sân có bóng', JSON.stringify([0.8, 1.1, 1.45].map((h) => fall(lone, h))));
  expect('bóng dài đúng bằng chiều cao', fall(lone, 1.75), WHITE);
  const wide = [fall(lone, 1, 0.32), fall(lone, 1, -0.32), fall(lone, 1, 0.48), fall(lone, 1.3, -0.48)];
  report(near(wide[0], half128) && near(wide[1], half128) && near(wide[2], WHITE) && near(wide[3], WHITE), 'bóng rộng bằng hình, quay theo mặt trời', JSON.stringify(wide));
  const stood2 = [0.1, 0.8, 1.5].map((tall) => body(0, 1, tall));
  report(stood2.every((c) => near(c, GREEN)), 'nhân vật đổ bóng không tự tối đi', JSON.stringify(stood2));
  const guard = [-3.5, 0, -1.3];
  expect('bóng trước tường: phần trên sân', fall(guard, 0.85), half128);
  expect('bóng gãy lên tường', project([-2.8, 0.3, -2]), half128);
  expect('bóng trên tường hết đúng chiều cao', project([-2.8, 0.9, -2]), WHITE);
  expect('sân sau chỗ bóng gãy không có bóng', fall(guard, 0.85, 0.6), WHITE);
  expect('ba lớp hình chồng nhau: bóng không đậm thêm', fall([3, 0, 1], 1), half128);
  expect('sprite không có cast: không bóng', fall([0, 0, 4], 0.8), WHITE);
  expect('sprite alpha 0,4: không bóng', fall([3, 0, 4], 0.8), WHITE);
  expect('điểm đặc của hình đổ bóng', fall([-5.5, 0, 2], 0.7, 0.6), half128);
  expect('điểm trong suốt của hình để nắng qua', fall([-5.5, 0, 4], 0.7, 0.6), WHITE);
  expect('gfx.draw có cast đổ bóng', project([-5.35, 0, -0.2]), half128);
  expect('gfx.draw không có cast: không bóng', project([-6.85, 0, -3.7]), WHITE);
  expect('gfx.draw_batch đục lỗ: phần đặc đổ bóng', project([6.86, 0, -3.06]), half128);
  expect('gfx.draw_batch đục lỗ: lỗ để nắng qua', project([4.9, 0, -2.7]), WHITE);
  expect('instances cast: false không đổ bóng', project([-1.85, 0, 3]), WHITE);
  expect('vật động gần mặt trời hơn mọi nhà vẫn đổ bóng', project([2.3, 0, -4]), half128);
  expect('sprite không nhận bóng của vật động', body(1.7, -4, 0.4), GREEN);
  before = await stats();
  await page.sleep(400);
  const walked = await stats();
  const flushed = walked.flushes - before.flushes;
  report(flushed > 5 && walked.shadow_passes === before.shadow_passes, 'nhân vật đi, nhà đứng yên: không vẽ lại bản đồ nhà', `${walked.shadow_passes - before.shadow_passes} lần trong ${flushed} khung`);
  report(walked.shadow_copies - before.shadow_copies === flushed, 'mỗi khung chép bản đồ đúng một lần', `${walked.shadow_copies - before.shadow_copies} lần trong ${flushed} khung`);

  for (const [name, foot] of [['không có nhà', [0, 0, 1]], ['xa nhà', [3, 0, -4]]]) {
    await scene(name);
    expect(`${name}: nhân vật vẫn đổ bóng`, fall(foot, 1.3), half128);
    expect(`${name}: ngoài bóng vẫn sáng`, fall(foot, 1.75), WHITE);
    expect(`${name}: lần flush sau nhận bóng của lần trước`, fall(foot, 1), [0, 0, 128]);
  }

  await scene('nắng đứng bóng');
  const around = [[0.6, 1], [-0.6, 1], [0, 1.3], [0.7, 0.2]].map(([x, z]) => project([x, 0, z]));
  report(around.every((c) => near(c, WHITE)) && near(body(0, 1, 0.8), GREEN), 'nắng thẳng đứng: không có vệt tối lạ', JSON.stringify(around));

  await scene('dọn');
  expect('R9 vật liệu có texture đã xoá vẽ bằng màu', at(0, 0), BLUE);
  const left = await stats();
  report(left.texture_bytes === 0 && left.mesh_bytes === 0, 'K11 xoá hết thì texture_bytes và mesh_bytes về 0', JSON.stringify(left));
  const E4005 = [
    'vẽ lưới đã xoá', 'vẽ nhóm có lưới đã xoá', 'vẽ nhóm đã xoá', 'xoá nhóm lần hai', 'xoá lưới lần hai', 'xoá lưới dựng sẵn',
    'xoá texture lần hai', 'xoá ảnh lần hai', 'sprite ảnh đã xoá', 'vật liệu mới với texture đã xoá', 'vật liệu lạ', 'dịch uv vật liệu lạ',
  ].map((name) => `mã ${name} E4005`);
  const codes = [...E4005, 'mã texture máy khác E3002', 'mã texture sai kiểu E4005', 'mã trạng thái đã xoá failed', 'mã vật liệu trùng true'];
  const seen = page.lines.filter((line) => line.startsWith('mã '));
  report(JSON.stringify(seen) === JSON.stringify(codes), 'K15 mã lỗi khi dùng thứ đã xoá', JSON.stringify(seen));
  report(page.errors.length === 1, 'không có lỗi console nào khác', JSON.stringify(page.errors.slice(1, 4)));
  const glError = await page.evaluate(`document.getElementById('app').getContext('webgl2').getError()`);
  report(glError === 0, 'WebGL không báo lỗi', glError);

  await page.evaluate(`document.getElementById('app').getContext('webgl2').getExtension('WEBGL_lose_context').loseContext()`);
  await page.sleep(300);
  const banner = await page.evaluate(`document.getElementById('flow-error').textContent`);
  report(banner.includes('mất kết nối card đồ hoạ'), 'R14 mất WebGL thì trang nói rõ', JSON.stringify(banner));
} catch (error) {
  report(false, 'chạy hết các cảnh', error.stack);
}
await page.close();
process.exitCode = failed > 0 ? 1 : 0;
