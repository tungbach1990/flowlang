// Sinh bởi `flow build --target web` — pool worker, không thư viện. Không sửa tay.
const queue = [];   // chunk chờ chạy: { job, name, wire, indices }
const workers = []; // { handle, task } — task === null là idle; worker chết bị gỡ
const early = [];   // kết quả về trước khi wasm sẵn sàng
let forward = null;
let size = 1;
let busy = 0;
let pending = null; // item đang gom cho một job: { job, name, items }

// false ⇒ structured-clone thay vì transfer; chỉ để benchmark so sánh.
export const options = { transfer: true };

// Worker giữ quá ngưỡng này thì trả lại bộ nhớ khi rảnh (bộ nhớ wasm không co lại).
const MEMORY_LIMIT = 32 * 1024 * 1024;
// Mỗi worker nhận ceil(n / (size × CHUNKS_PER_WORKER)) item — đủ nhỏ để cân tải,
// đủ lớn để một message chở nhiều item. ponytail: item rất lệch nhau vẫn có thể
// dồn một worker; tăng hệ số nếu đo thấy lệch.
const CHUNKS_PER_WORKER = 4;
const MAX_CHUNK_BYTES = 256 * 1024;

function deliver(job, index, bytes) {
  if (forward) forward(job, index, bytes);
  else early.push([job, index, bytes]);
}

function fail(job, index, message) {
  const text = new TextEncoder().encode(message);
  const bytes = new Uint8Array(text.length + 1); // byte đầu 0 = lỗi
  bytes.set(text, 1);
  deliver(job, index, bytes);
}


function kill(worker, message) {
  worker.handle.terminate();
  workers.splice(workers.indexOf(worker), 1);
  if (worker.task) {
    // Chunk đang chạy đã transfer đi nên không gửi lại được: mọi item của nó lỗi.
    for (const index of worker.task.indices) fail(worker.task.job, index, message);
    busy -= 1;
  }
  drain();
}

function spawn(module) {
  const worker = {
    handle: new Worker(new URL('./worker.js', import.meta.url), { type: 'module' }),
    task: null,
  };
  if (module) worker.handle.postMessage({ module });
  worker.handle.onmessage = (event) => {
    const data = event.data;
    if (data.dead !== undefined) return kill(worker, 'worker chết: ' + data.dead);
    const task = worker.task;
    if (!task) return; // thông điệp không thuộc việc nào (ví dụ `stat` của bench)
    worker.task = null;
    busy -= 1;
    applyReply(task, data);
    if (data.mem > MEMORY_LIMIT && workers.some((other) => other.task === null)) {
      // Trả bộ nhớ: wasm không co lại, worker rảnh mà phình thì bỏ và tạo lại sau.
      worker.handle.terminate();
      workers.splice(workers.indexOf(worker), 1);
    }
    drain();
  };
  worker.handle.onerror = (event) =>
    kill(worker, 'không nạp được worker.js: ' + (event.message || 'lỗi'));
  workers.push(worker);
  return worker;
}

function applyReply(task, data) {
  for (let i = 0; i < data.bufs.length; i += 1) {
    deliver(task.job, task.indices[i], new Uint8Array(data.bufs[i]));
  }
  if (data.rest) {
    // Đúng item gây trap là lỗi; phần chưa chạy xếp lại hàng đợi để không mất việc.
    fail(task.job, task.indices[data.bufs.length], data.panic || 'worker chết: unreachable');
    queue.unshift({
      job: task.job,
      name: task.name,
      indices: data.rest.indices,
      bufs: data.rest.bufs,
    });
  }
}

function deliverTask(worker, task) {
  worker.task = task;
  busy += 1;
  // Sau dòng này `task.bufs` bị detach: không dùng lại.
  worker.handle.postMessage(
    { name: task.name, indices: task.indices, bufs: task.bufs },
    options.transfer ? task.bufs : [],
  );
}

function drain() {
  while (queue.length > 0) {
    // `size` là trần số việc chạy đồng thời, kể cả khi `thread.limit` vừa hạ xuống.
    if (busy >= size) return;
    const worker = workers.find((candidate) => candidate.task === null) ?? spawn(currentModule);
    deliverTask(worker, queue.shift());
  }
}

// ---------------------------------------------------------------- web: canvas, phím/chuột, frame
//
// Rust chỉ đọc bản chụp (snapshot); mọi thứ chạm DOM nằm ở đây để thân frame của Flow
// không phải gọi JS cho từng câu hỏi.

const canvas = document.getElementById('app');
const gl = canvas ? canvas.getContext('webgl2') : null;
const held = new Set();      // phím đang giữ
const pendingDown = [];      // phím vừa nhấn, chờ frame kế tiếp
const pressedThisFrame = new Set();
// `buttons`: nút đang giữ, bit như `PointerEvent.buttons` (1 trái, 2 phải, 4 giữa).
const mouse = { x: 0, y: 0, buttons: 0 };
// Việc chỉ đúng trong một frame: gom vào `pendingEdge`, đầu frame kế chuyển sang `edge`.
const noEdge = () => ({ clicked: 0, double: false, wheel: 0 });
let pendingEdge = noEdge();
let edge = noEdge();
let frameFn = null;
let lastPanic = () => '';
let lastFrame = 0;
let running = false;
let wantStart = false; // `web.loop` gọi trước installThreadPool (main chạy trong init)
let renderFlush = null;

if (canvas && !gl) console.error('flow: canvas không có WebGL2');
if (gl) {
  // Trình điều khiển khởi động lại hoặc trình duyệt thu hồi bộ nhớ: mọi texture và lưới đã mất.
  canvas.addEventListener('webglcontextlost', () => {
    running = false;
    const reason = 'mất kết nối card đồ hoạ, tải lại trang';
    console.error('flow: ' + reason);
    globalThis.__flowFail(reason);
  });
}

// Kích thước **logic** (CSS px) = hệ toạ độ mà Flow vẽ và `web.mouse_*` dùng. Canvas được cấp
// thêm pixel vật lý theo `devicePixelRatio` (kẹp ≤ 2) nên nét hơn trên màn hình retina; shader
// vẫn chia theo kích thước logic nên toạ độ trong game không đổi.
let logicalW = 640;
let logicalH = 360;

function resizeCanvas() {
  if (!canvas) return;
  const dpr = Math.min(globalThis.devicePixelRatio || 1, 2);
  logicalW = canvas.clientWidth || 640;
  logicalH = canvas.clientHeight || 360;
  canvas.width = Math.round(logicalW * dpr);
  canvas.height = Math.round(logicalH * dpr);
  if (gl) gl.viewport(0, 0, canvas.width, canvas.height);
}

const BUTTON_BITS = [1, 4, 2]; // `event.button` → bit trong `event.buttons`
let lastTap = { x: 0, y: 0, at: -Infinity };
// Phím của ô nhập mà chương trình vẫn thấy qua `web.pressed`.
const FIELD_KEYS = new Set(['Enter', 'Escape', 'Tab']);

if (canvas) {
  resizeCanvas();
  addEventListener('resize', resizeCanvas);
  addEventListener('keydown', (event) => {
    if (isField(event.target)) {
      // Đang gõ chữ: phím là của ô nhập, không phải của game. Bộ gõ đang ghép chữ thì Enter là chốt chữ, không phải gửi.
      if (event.isComposing || event.keyCode === 229 || !FIELD_KEYS.has(event.key)) return;
      pendingDown.push(event.key);
      return;
    }
    if (!held.has(event.key)) pendingDown.push(event.key);
    held.add(event.key);
    if (event.key === ' ' || event.key.startsWith('Arrow')) event.preventDefault();
  });
  addEventListener('keyup', (event) => held.delete(event.key));
  // Đổi tab / mất focus: nhả hết phím + chuột, nếu không nhân vật chạy mãi.
  addEventListener('blur', () => {
    held.clear();
    mouse.buttons = 0;
  });
  // Nút đang giữ. Bấm thêm nút khi đã giữ nút khác không có `pointerdown`, chỉ có `pointermove` với `buttons` mới.
  const trackButtons = (event) => {
    mouse.buttons = event.buttons;
    const bit = BUTTON_BITS[event.button] ?? 0;
    pendingEdge.clicked |= event.buttons & bit;
  };
  // Pointer = chuột + cảm ứng trên cùng một đường (Pointer Events).
  const trackPointer = (event) => {
    const rect = canvas.getBoundingClientRect();
    mouse.x = event.clientX - rect.left;
    mouse.y = event.clientY - rect.top;
  };
  canvas.addEventListener('pointerdown', (event) => {
    trackPointer(event);
    trackButtons(event);
    // Cảm ứng: chặn scroll/zoom để không cướp thao tác chơi.
    if (event.pointerType !== 'mouse') {
      event.preventDefault();
      // `preventDefault` bỏ luôn sự kiện chuột giả lập: tự nhả ô nhập và tự đếm chạm hai lần.
      if (isField(document.activeElement)) document.activeElement.blur();
      const near = Math.hypot(mouse.x - lastTap.x, mouse.y - lastTap.y) < 24;
      const twice = near && event.timeStamp - lastTap.at < 400;
      if (twice) pendingEdge.double = true;
      lastTap = { x: mouse.x, y: mouse.y, at: twice ? -Infinity : event.timeStamp };
    }
    if (canvas.setPointerCapture) canvas.setPointerCapture(event.pointerId);
  });
  canvas.addEventListener('pointermove', (event) => {
    trackPointer(event);
    // `button` là -1 khi chỉ di chuyển, >= 0 khi một nút vừa đổi trạng thái.
    if (event.button >= 0) trackButtons(event);
  });
  addEventListener('pointerup', (event) => {
    mouse.buttons = event.buttons;
  });
  addEventListener('pointercancel', () => {
    mouse.buttons = 0;
  });
  // `detail` đếm số lần bấm liền theo cài đặt của hệ điều hành; `pointerdown` không có số này.
  canvas.addEventListener('mousedown', (event) => {
    if (event.button === 0 && event.detail > 0 && event.detail % 2 === 0) pendingEdge.double = true;
    if (event.button === 1) event.preventDefault(); // nút giữa: không bật cuộn tự động
  });
  canvas.addEventListener(
    'wheel',
    (event) => {
      event.preventDefault();
      trackPointer(event);
      // Firefox báo theo dòng, vài thiết bị báo theo trang: quy hết về điểm ảnh.
      const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? logicalH : 1;
      pendingEdge.wheel += event.deltaY * unit;
    },
    { passive: false },
  );
  // Chuột phải không mở menu trình duyệt giữa lúc chơi.
  canvas.addEventListener('contextmenu', (event) => event.preventDefault());
}

globalThis.__flowWebSize = () => [logicalW, logicalH];

globalThis.__flowWebClear = (red, green, blue, alpha) => {
  if (!gl) return;
  gl.clearColor(red, green, blue, alpha);
  gl.clear(gl.COLOR_BUFFER_BIT);
};

globalThis.__flowWebKey = (name) => held.has(name);
globalThis.__flowWebPressed = (name) => pressedThisFrame.has(name);
globalThis.__flowWebMouse = () => [mouse.x, mouse.y, mouse.buttons];
globalThis.__flowWebEdge = () => [edge.clicked, edge.double ? 1 : 0, edge.wheel];

// --- ô nhập chữ (`web.text_field`)
//
// Là `<input>` thật đặt trên canvas, để bộ gõ, chọn chữ, dán và bàn phím ảo do trình duyệt lo. Kiểu "vẽ mỗi khung": khung nào
// không gọi thì ô biến mất. `last` là chữ chương trình nhận lần trước: gửi lại đúng nó nghĩa là không sửa gì.
const fields = new Map();
let wantFocus = '';

function isField(element) {
  return Boolean(element && element.dataset && element.dataset.flowField !== undefined);
}

globalThis.__flowWebField = (id, value, x, y, width, size, color, max, secret) => {
  let field = fields.get(id);
  if (!field) {
    const element = document.createElement('input');
    element.dataset.flowField = id;
    element.autocomplete = 'off';
    element.autocapitalize = 'off';
    element.spellcheck = false;
    element.setAttribute('aria-label', id);
    element.style.cssText =
      'position:fixed;margin:0;padding:0;border:0;outline:0;background:transparent;font-family:system-ui,sans-serif;z-index:1;touch-action:auto';
    element.value = value;
    document.body.appendChild(element);
    field = { element, last: value, style: '', seen: true };
    fields.set(id, field);
  }
  const { element } = field;
  field.seen = true;
  const origin = canvas.getBoundingClientRect();
  const style = [origin.left + x, origin.top + y, width, size, color, max, secret].join('|');
  if (style !== field.style) {
    field.style = style;
    element.type = secret ? 'password' : 'text';
    element.maxLength = max;
    Object.assign(element.style, {
      left: `${origin.left + x}px`,
      top: `${origin.top + y}px`,
      width: `${width}px`,
      height: `${Math.ceil(size * 1.4)}px`,
      lineHeight: `${Math.ceil(size * 1.4)}px`,
      fontSize: `${size}px`,
      color,
      caretColor: color,
    });
  }
  if (value !== field.last) element.value = value;
  // `web.text` vẽ từng ký tự: chữ có dấu phải ở dạng dựng sẵn.
  field.last = element.value.normalize('NFC');
  return field.last;
};

globalThis.__flowWebFocus = (id) => {
  wantFocus = id;
  if (id === '' && isField(document.activeElement)) document.activeElement.blur();
};
globalThis.__flowWebFocused = (id) => {
  const field = fields.get(id);
  return Boolean(field) && document.activeElement === field.element;
};

// Cuối khung: bỏ ô không còn được gọi, đưa con trỏ vào ô được yêu cầu.
function settleFields() {
  for (const [id, field] of fields) {
    if (field.seen) {
      field.seen = false;
    } else {
      field.element.remove();
      fields.delete(id);
    }
  }
  const target = fields.get(wantFocus);
  if (target) {
    wantFocus = '';
    target.element.focus({ preventScroll: true });
    const end = target.element.value.length;
    target.element.setSelectionRange(end, end);
  }
}

// Banner lỗi trên trang (index.html có `#flow-error`): lỗi không được im lặng.
globalThis.__flowFail = (text) => {
  const box = document.getElementById('flow-error');
  if (box) {
    box.style.display = 'flex';
    box.textContent = String(text);
  }
};

// --- renderer: WebGL2, một vertex buffer, một draw call cho mỗi texture
//
// Rust gom đỉnh (`web.rect/sprite/text`) rồi JS đẩy cả khung hình một lần: chi phí qua
// ranh giới JS tỉ lệ với **số batch** (texture), không phải số hình.

const ATLAS_SIZE = 2048;
const atlas = document.createElement('canvas');
atlas.width = ATLAS_SIZE;
atlas.height = ATLAS_SIZE;
const atlasCtx = atlas.getContext('2d');
let atlasX = 2; // pixel (0,0) dành cho màu trắng đặc
let atlasY = 0;
let atlasRow = 0;
let atlasDirty = false;   // có thứ mới vẽ vào `atlas` mà chưa đưa lên GPU
let atlasFull = false;    // khung này có chữ không còn chỗ: đầu khung sau dựng lại
let atlasBuilt = -Infinity; // số khung lúc dựng lại lần trước
let atlasWarned = false;
const glyphs = new Map(); // "<chữ>|<size>" -> [u0,v0,u1,v1,advance,width,left,top,height]
const textures = [];      // id -> { tex, w, h, image, ready, own }; xoá rồi thì `null`
const deadImages = [];    // ảnh bị `web.free_image`, dọn ở đầu khung sau
let program = null;
let vbo = null;
let vertsPerFrame = 0;
let drawCalls = 0;

function compile(type, source) {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    throw new Error(gl.getShaderInfoLog(shader));
  }
  return shader;
}

function initRenderer() {
  if (!gl || program) return;
  const vs = compile(
    gl.VERTEX_SHADER,
    '#version 300 es\n' +
      'in vec2 a_pos; in vec2 a_uv; in vec4 a_color;\n' +
      'uniform vec2 u_size;\n' +
      'out vec2 v_uv; out vec4 v_color;\n' +
      'void main() {\n' +
      '  vec2 clip = vec2(a_pos.x / u_size.x * 2.0 - 1.0, 1.0 - a_pos.y / u_size.y * 2.0);\n' +
      '  gl_Position = vec4(clip, 0.0, 1.0);\n' +
      '  v_uv = a_uv; v_color = a_color;\n' +
      '}\n',
  );
  const fs = compile(
    gl.FRAGMENT_SHADER,
    '#version 300 es\nprecision mediump float;\n' +
      'in vec2 v_uv; in vec4 v_color;\n' +
      'uniform sampler2D u_tex;\n' +
      'out vec4 outColor;\n' +
      'void main() { outColor = texture(u_tex, v_uv) * v_color; }\n',
  );
  program = gl.createProgram();
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(program));
  }
  gl.useProgram(program);
  vbo = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  const stride = 8 * 4;
  const pos = gl.getAttribLocation(program, 'a_pos');
  const uv = gl.getAttribLocation(program, 'a_uv');
  const color = gl.getAttribLocation(program, 'a_color');
  gl.enableVertexAttribArray(pos);
  gl.vertexAttribPointer(pos, 2, gl.FLOAT, false, stride, 0);
  gl.enableVertexAttribArray(uv);
  gl.vertexAttribPointer(uv, 2, gl.FLOAT, false, stride, 8);
  gl.enableVertexAttribArray(color);
  gl.vertexAttribPointer(color, 4, gl.FLOAT, false, stride, 16);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
  // Id 0 là atlas duy nhất (hình đặc, chữ, ảnh) ⇒ một draw call cho mỗi khung hình.
  textures[0] = { tex: makeTexture(ATLAS_SIZE, ATLAS_SIZE, null, true), ready: true };
  clearAtlas();
  uploadAtlas();
}

function clearAtlas() {
  atlasCtx.clearRect(0, 0, ATLAS_SIZE, ATLAS_SIZE);
  atlasCtx.fillStyle = '#fff';
  atlasCtx.fillRect(0, 0, 1, 1); // điểm trắng của `web.rect`
  atlasX = 2;
  atlasY = 0;
  atlasRow = 0;
  glyphs.clear();
  atlasDirty = true;
}

/// Dựng lại atlas đầy: vẽ lại ảnh còn sống, chữ thì vẽ khi được hỏi. Chỉ gọi ở đầu khung, khi chưa có đỉnh nào trỏ vào uv cũ.
function rebuildAtlas() {
  const frame = globalThis.__flowGfxStats.frame_count;
  const since = frame - atlasBuilt;
  atlasBuilt = frame;
  atlasFull = false;
  clearAtlas();
  const images = textures.filter((record) => record && record.image);
  if (since <= 1 && images.length === 0 && !atlasWarned) {
    atlasWarned = true;
    console.error('flow: chữ của một khung hình không vừa atlas 2048x2048, vài chữ sẽ không hiện');
  }
  for (const record of images) {
    // Vừa dựng lại xong đã đầy nữa: cho ảnh ra texture riêng, nhường chỗ cho chữ.
    if (since < 120) record.own = true;
    placeImage(record);
  }
}

// Cấp ô trong atlas: trả `{x, y}` hoặc null khi hết chỗ.
function atlasAlloc(w, h) {
  if (w + 2 > ATLAS_SIZE || h + 2 > ATLAS_SIZE) return null;
  if (atlasX + w + 1 > ATLAS_SIZE) {
    atlasX = 0;
    atlasY += atlasRow + 1;
    atlasRow = 0;
  }
  if (atlasY + h + 1 > ATLAS_SIZE) return null;
  const slot = { x: atlasX, y: atlasY };
  atlasX += w + 1;
  atlasRow = Math.max(atlasRow, h);
  return slot;
}

/// Đưa atlas lên GPU nếu có thứ mới: nhiều chữ mới trong một khung vẫn chỉ một lần.
function uploadAtlas() {
  if (!atlasDirty) return;
  atlasDirty = false;
  gl.bindTexture(gl.TEXTURE_2D, textures[0].tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, atlas);
}

function makeTexture(w, h, pixels, filter) {
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter ? gl.LINEAR : gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter ? gl.LINEAR : gl.NEAREST);
  if (pixels) {
    if (pixels instanceof HTMLImageElement) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    }
  }
  return tex;
}

/// `text` là một chữ cái, có thể kèm dấu rời. Ô trong atlas là ô thường (advance x cỡ chữ) nới ra cho vừa nét: dấu của chữ hoa
/// cao hơn mép trên, chữ hẹp như `Ĩ` `j` tràn hai bên. Chữ không tràn thì ô y như ô thường.
globalThis.__flowWebGlyph = (text, size) => {
  const key = text + '|' + size;
  const hit = glyphs.get(key);
  if (hit) return hit;
  const font = Math.round(size) + 'px system-ui, sans-serif';
  atlasCtx.font = font;
  atlasCtx.textBaseline = 'top';
  const metrics = atlasCtx.measureText(text);
  const advance = metrics.width;
  const line = Math.ceil(size);
  const left = Math.min(0, Math.floor(-metrics.actualBoundingBoxLeft));
  const top = Math.min(0, Math.floor(-metrics.actualBoundingBoxAscent));
  const width = Math.max(Math.ceil(advance), Math.ceil(metrics.actualBoundingBoxRight)) - left;
  const height = Math.max(line, Math.ceil(metrics.actualBoundingBoxDescent)) - top;
  if (width === 0 || text === ' ') {
    const blank = [0, 0, 0, 0, advance, 0, 0, 0, 0];
    glyphs.set(key, blank);
    return blank;
  }
  if (width + 2 > ATLAS_SIZE || height + 2 > ATLAS_SIZE) {
    console.error(`flow: chữ cỡ ${size} lớn hơn atlas ${ATLAS_SIZE}x${ATLAS_SIZE}, không vẽ được`);
    const blank = [0, 0, 0, 0, advance, 0, 0, 0, 0];
    glyphs.set(key, blank);
    return blank;
  }
  const slot = atlasAlloc(width, height);
  if (!slot) {
    // Đỉnh đã gom trong khung này còn trỏ vào atlas, nên không dọn bây giờ: chữ này hiện ở khung sau.
    atlasFull = true;
    return [0, 0, 0, 0, advance, 0, 0, 0, 0, 1];
  }
  atlasCtx.fillStyle = '#fff';
  atlasCtx.fillText(text, slot.x - left, slot.y - top);
  const rect = [
    slot.x / ATLAS_SIZE,
    slot.y / ATLAS_SIZE,
    (slot.x + width) / ATLAS_SIZE,
    (slot.y + height) / ATLAS_SIZE,
    advance,
    width,
    left,
    top / line,
    height / line,
  ];
  glyphs.set(key, rect);
  atlasDirty = true;
  return rect;
};

/// Đặt ảnh vào **cùng atlas** với chữ, để sprite và chữ chung một draw call. Ảnh quá lớn, atlas hết chỗ, hoặc `own` thì có
/// texture riêng: thêm một draw call, đổi lại không phải thu nhỏ và không chiếm chỗ của chữ.
function placeImage(record) {
  const slot = record.own ? null : atlasAlloc(record.w, record.h);
  if (slot) {
    atlasCtx.drawImage(record.image, slot.x, slot.y);
    atlasDirty = true;
    record.u0 = slot.x / ATLAS_SIZE;
    record.v0 = slot.y / ATLAS_SIZE;
    record.u1 = (slot.x + record.w) / ATLAS_SIZE;
    record.v1 = (slot.y + record.h) / ATLAS_SIZE;
    return;
  }
  record.own = true;
  record.tex = makeTexture(record.w, record.h, record.image, true);
  record.image = null; // chỉ ảnh trong atlas mới phải vẽ lại
  record.u0 = 0;
  record.v0 = 0;
  record.u1 = 1;
  record.v1 = 1;
}

globalThis.__flowWebImage = (path, own) => {
  const id = textures.length < 2 ? 2 : textures.length;
  const record = { tex: 0, u0: 0, v0: 0, u1: 0, v1: 0, w: 0, h: 0, ready: false, own, image: null };
  textures[id] = record;
  const image = new Image();
  image.onload = () => {
    if (textures[id] !== record || !gl) return; // đã bị `web.free_image`
    record.w = image.naturalWidth;
    record.h = image.naturalHeight;
    record.image = image;
    placeImage(record);
    record.ready = true;
  };
  image.onerror = () => {
    if (textures[id] === record) console.error('flow: không nạp được ảnh ' + path);
  };
  image.src = path;
  return id;
};

/// Đỉnh đã gom trong khung này còn dùng ảnh, nên GL chỉ dọn ở đầu khung sau. Chỗ trong atlas lấy lại khi atlas dựng lại.
globalThis.__flowWebFreeImage = (id) => {
  deadImages.push(id);
};

/// Đầu mỗi khung, trước mã của chương trình. `true` = atlas vừa dựng lại, Rust phải quên uv đã nhớ.
globalThis.__flowWebFrameBegin = () => {
  gfxState.shadow.before = gfxState.shadow.seen;
  gfxState.shadow.seen = false;
  gfxState.shadow.full.fresh = false;
  if (!gl) return false;
  for (const id of deadImages.splice(0)) {
    if (textures[id] && textures[id].tex) gl.deleteTexture(textures[id].tex);
    textures[id] = null;
  }
  gfxUploadTextures();
  if (!atlasFull) return false;
  rebuildAtlas();
  return true;
};

globalThis.__flowWebImageInfo = (id) => {
  const record = textures[id];
  if (!record || !record.ready) return [0, 0, 0, 0, 0, 0, 0];
  return [record.own ? id : record.tex, record.u0, record.v0, record.u1, record.v1, record.w, record.h];
};

globalThis.__flowWebImageReady = (id) => {
  const record = textures[id];
  return !!(record && record.ready);
};

// --- âm thanh + lưu (localStorage)
//
// Trình duyệt chặn audio trước lần click/phím đầu tiên: tới lúc đó `web.play` bị bỏ qua,
// không phải lỗi. Context chỉ tạo ở lần phát đầu để không chiếm tài nguyên khi không dùng.

let audio = null;
const sounds = [];

function audioContext() {
  if (!audio) {
    const Ctor = globalThis.AudioContext || globalThis.webkitAudioContext;
    if (!Ctor) return null;
    audio = new Ctor();
  }
  if (audio.state === 'suspended') audio.resume();
  return audio;
}

globalThis.__flowWebSound = (path) => {
  const id = sounds.length;
  const record = { buffer: null };
  sounds[id] = record;
  fetch(path)
    .then((response) => response.arrayBuffer())
    .then((bytes) => audioContext().decodeAudioData(bytes))
    .then((decoded) => {
      record.buffer = decoded;
    })
    .catch(() => console.error('flow: không nạp được âm thanh ' + path));
  return id;
};

globalThis.__flowWebPlay = (id, volume, repeat) => {
  const record = sounds[id];
  const context = audio;
  if (!record || !record.buffer || !context || context.state !== 'running') return;
  const source = context.createBufferSource();
  source.buffer = record.buffer;
  source.loop = repeat;
  const gain = context.createGain();
  gain.gain.value = volume;
  source.connect(gain).connect(context.destination);
  source.start();
};

globalThis.__flowWebSave = (key, value) => {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch (error) {
    return false;
  }
};

globalThis.__flowWebLoad = (key) => {
  try {
    return localStorage.getItem(key) ?? '';
  } catch (error) {
    return '';
  }
};
if (canvas) {
  try {
    initRenderer();
  } catch (error) {
    console.error('flow: không dựng được renderer — ' + error.message);
  }
}

// Số đo cho benchmark: [draw call, số đỉnh] của khung hình gần nhất.
globalThis.__flowWebRenderStats = () => [drawCalls, vertsPerFrame];

globalThis.__flowWebFlush = (verts, batches) => {
  if (!gl || !program || batches.length === 0) return;
  uploadAtlas();
  vertsPerFrame = verts.length / 8;
  gl.useProgram(program);
  // u_size = kích thước **logic**: toạ độ Flow giữ nguyên hệ CSS px dù canvas nét hơn.
  gl.uniform2f(gl.getUniformLocation(program, 'u_size'), logicalW, logicalH);
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.bufferData(gl.ARRAY_BUFFER, verts, gl.DYNAMIC_DRAW);
  drawCalls = 0;
  for (let index = 0; index < batches.length; index += 3) {
    const record = textures[batches[index]];
    if (!record || !record.tex) continue;
    gl.bindTexture(gl.TEXTURE_2D, record.tex);
    gl.drawArrays(gl.TRIANGLES, batches[index + 1], batches[index + 2]);
    drawCalls += 1;
  }
};
function stepFrame(now) {
  if (!running) return;
  // Chụp nhập một lần mỗi frame: `web.pressed` chỉ đúng trong frame này.
  pressedThisFrame.clear();
  for (const key of pendingDown) pressedThisFrame.add(key);
  pendingDown.length = 0;
  edge = pendingEdge;
  pendingEdge = noEdge();
  const dt = lastFrame === 0 ? 0 : (now - lastFrame) / 1000;
  lastFrame = now;
  // CPU **toàn khung** (wasm + glue flush) — khác cpu_ms của riêng gfx.flush;xem docs/perf.md.
  const frameStart = performance.now();
  let error;
  try {
    error = frameFn(dt);
  } catch (cause) {
    // Panic trong wasm chỉ ném "unreachable"; lý do thật nằm ở hook panic của Rust.
    error = lastPanic() || (cause && cause.message) || String(cause);
  }
  settleFields();
  // Đẩy khung hình đã gom xuống GPU: một draw call mỗi texture.
  if (renderFlush) renderFlush();
  globalThis.__flowGfxStats.frame_ms += performance.now() - frameStart;
  globalThis.__flowGfxStats.frame_count += 1;
  if (!running) return; // mất WebGL giữa khung
  if (error) {
    running = false;
    console.error('flow: vòng lặp dừng — ' + error);
    if (globalThis.__flowFail) globalThis.__flowFail('vòng lặp dừng — ' + error);
    return;
  }
  requestAnimationFrame(stepFrame);
}

globalThis.__flowWebStartLoop = () => {
  if (running) return;
  if (!frameFn) {
    // main() chạy bên trong init(), trước installThreadPool: chờ nối xong rồi chạy.
    wantStart = true;
    return;
  }
  running = true;
  lastFrame = 0;
  requestAnimationFrame(stepFrame);
};

// ---------------------------------------------------------------- file (web.file_*)
const files = new Map();
let nextFile = 1;
const MAX_FILE = 64 * 1024 * 1024;

/// `[khoá quyền, URL chuẩn hoá]`. Đường dẫn tương đối tính từ thư mục của trang, nên quyền không đổi khi đặt trang vào thư mục con.
globalThis.__flowWebFileResolve = (path) => {
  let target;
  try {
    target = new URL(path, location.href);
  } catch (error) {
    return [];
  }
  if (target.protocol !== 'http:' && target.protocol !== 'https:') return [];
  if (target.username || target.password) return [];
  if (/^[a-z][a-z0-9+.-]*:|^[\/\\]{2}/i.test(path) || target.origin !== location.origin) {
    const port = target.port || (target.protocol === 'https:' ? '443' : '80');
    return [target.hostname + ':' + port + target.pathname, target.href];
  }
  const home = new URL('.', location.href).pathname;
  const inside = !path.startsWith('/') && target.pathname.startsWith(home);
  return ['self/' + target.pathname.slice(inside ? home.length : 1), target.href];
};

async function loadFile(url) {
  let response;
  try {
    // Quyền xét trên URL này, nên không được đi tiếp sang URL khác.
    response = await fetch(url, { redirect: 'error' });
  } catch (error) {
    const reason = 'không tải được (mất mạng, bị chuyển hướng, hoặc máy chủ không cho trang này đọc)';
    throw Object.assign(new Error(reason), { offline: true });
  }
  if (!response.ok) throw new Error(`máy chủ trả ${response.status}`);
  const chunks = [];
  let size = 0;
  if (response.body) {
    const reader = response.body.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > MAX_FILE) {
        await reader.cancel();
        throw new Error('file lớn hơn 64 MiB');
      }
      chunks.push(value);
    }
  }
  if (chunks.length === 1) return chunks[0];
  const data = new Uint8Array(size);
  let at = 0;
  for (const chunk of chunks) {
    data.set(chunk, at);
    at += chunk.byteLength;
  }
  return data;
}

// Lúc mở chưa biết chương trình sẽ hỏi chữ hay byte, nên giữ byte thô và chỉ giải mã khi `web.file_text` hỏi.
globalThis.__flowWebFileOpen = (url) => {
  const id = nextFile;
  nextFile += 1;
  const record = { state: 'loading', data: null, reason: '' };
  files.set(id, record);
  loadFile(url).then(
    (data) => Object.assign(record, { state: 'ready', data }),
    (error) => Object.assign(record, { state: error.offline ? 'offline' : 'failed', reason: error.message }),
  );
  return id;
};

/// `[trạng thái, lý do lỗi]`.
globalThis.__flowWebFileState = (id) => {
  const record = files.get(id);
  return record ? [record.state, record.reason] : ['unknown', ''];
};

/// Lấy byte rồi quên, để file lớn không nằm lại trong bộ nhớ. Chỉ gọi khi trạng thái là `ready`.
globalThis.__flowWebFileBytes = (id) => {
  const { data } = files.get(id);
  files.delete(id);
  return data;
};

/// `[trạng thái, chữ hoặc lý do]`; đọc xong thì quên như trên.
globalThis.__flowWebFileText = (id) => {
  const record = files.get(id);
  if (record && record.state === 'ready') {
    try {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(record.data);
      files.delete(id);
      return ['ready', text];
    } catch (error) {
      Object.assign(record, { state: 'failed', data: null, reason: 'file không phải chữ UTF-8' });
    }
  }
  return globalThis.__flowWebFileState(id);
};

// ---------------------------------------------------------------- WebSocket (web.ws_*)
//
// Vòng lặp Flow hỏi message theo frame, nên ở đây chỉ gom hàng đợi. Tab ẩn thì rAF dừng mà server vẫn
// gửi: quá trần thì đóng (mã 4008) để chương trình thấy "closed" và nối lại, thay vì phình bộ nhớ.
const sockets = new Map();
let nextSocket = 1;
const MAX_SOCKET_QUEUE = 8 * 1024 * 1024;

globalThis.__flowWebWsResolve = (url) => {
  let target;
  try {
    target = new URL(url, location.href);
  } catch (error) {
    return [];
  }
  const relative = /^\/(?![\/\\])/.test(url);
  if (relative) target.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  if (target.protocol !== 'ws:' && target.protocol !== 'wss:') return [];
  if (target.hash || target.username || target.password) return [];
  const port = target.port || (target.protocol === 'wss:' ? '443' : '80');
  const scope = relative ? 'self' : target.hostname + ':' + port;
  return [scope + target.pathname, target.href];
};

globalThis.__flowWebWsOpen = (url) => {
  let handle;
  try {
    handle = new WebSocket(url);
  } catch (error) {
    return 0;
  }
  handle.binaryType = 'arraybuffer';
  const id = nextSocket;
  nextSocket += 1;
  const record = { handle, inbox: [], bytes: 0, outbox: [] };
  sockets.set(id, record);
  handle.onopen = () => {
    for (const data of record.outbox.splice(0)) handle.send(data);
  };
  handle.onmessage = (event) => {
    record.inbox.push(event.data);
    record.bytes += event.data.length ?? event.data.byteLength;
    if (record.bytes > MAX_SOCKET_QUEUE) handle.close(4008, 'client khong doc kip');
  };
  return id;
};

globalThis.__flowWebWsState = (id) => {
  const record = sockets.get(id);
  if (!record || record.handle.readyState > WebSocket.OPEN) return 'closed';
  return record.handle.readyState === WebSocket.OPEN ? 'open' : 'connecting';
};

// Đang nối thì giữ lại gửi sau; đã đóng thì báo lỗi.
function socketSend(id, data) {
  const record = sockets.get(id);
  if (!record || record.handle.readyState > WebSocket.OPEN) return false;
  if (record.handle.readyState === WebSocket.OPEN) record.handle.send(data);
  else record.outbox.push(data);
  return true;
}

globalThis.__flowWebWsSend = (id, message) => socketSend(id, message);
// `data` là view vào bộ nhớ wasm: chép ra vì có thể phải giữ tới khi nối xong.
globalThis.__flowWebWsSendBytes = (id, data) => socketSend(id, data.slice());

function socketNext(id) {
  const record = sockets.get(id);
  if (!record) return undefined;
  if (record.inbox.length === 0) {
    // Đóng rồi và đã đọc hết: không giữ gì nữa.
    if (record.handle.readyState === WebSocket.CLOSED) sockets.delete(id);
    return undefined;
  }
  const data = record.inbox.shift();
  record.bytes -= data.length ?? data.byteLength;
  return data;
}

globalThis.__flowWebWsNext = (id) => {
  const data = socketNext(id);
  return data instanceof ArrayBuffer ? new TextDecoder().decode(data) : data;
};

globalThis.__flowWebWsNextBytes = (id) => {
  const data = socketNext(id);
  if (data === undefined) return undefined;
  return typeof data === 'string' ? new TextEncoder().encode(data) : new Uint8Array(data);
};

globalThis.__flowWebWsClose = (id) => {
  const record = sockets.get(id);
  if (!record) return;
  record.handle.onmessage = null;
  record.handle.close(1000);
  sockets.delete(id);
};

let currentModule = null;

// `item` là view vào bộ nhớ wasm, chỉ hợp lệ trong lời gọi ⇒ copy một lần ra buffer riêng.
globalThis.__flowThreadDispatch = (job, index, wanted, name, item) => {
  size = Math.max(1, wanted);
  if (!pending || pending.job !== job) pending = { job, name, items: [] };
  pending.items.push({ index, buf: item.slice().buffer });
};

// Gọi một lần sau khi đã gom đủ item của `thread.submit`: chia chunk rồi gửi.
globalThis.__flowThreadFlush = () => {
  if (!pending) return;
  const { job, name, items } = pending;
  pending = null;
  const per = Math.max(1, Math.ceil(items.length / (size * CHUNKS_PER_WORKER)));
  let chunk = [];
  let bytes = 0;
  const flushChunk = () => {
    if (chunk.length === 0) return;
    queue.push({
      job,
      name,
      indices: chunk.map((item) => item.index),
      bufs: chunk.map((item) => item.buf),
    });
    chunk = [];
    bytes = 0;
  };
  for (const item of items) {
    chunk.push(item);
    bytes += item.buf.byteLength;
    if (chunk.length >= per || bytes >= MAX_CHUNK_BYTES) flushChunk();
  }
  flushChunk();
  drain();
};

export function installThreadPool(wasm, module) {
  forward = wasm.__flow_thread_on_chunk;
  frameFn = wasm.__flow_loop_frame;
  lastPanic = wasm.__flow_last_panic;
  renderFlush = wasm.__flow_render_flush;
  currentModule = module ?? null;
  if (wantStart) {
    wantStart = false;
    globalThis.__flowWebStartLoop();
  }
  for (const [job, index, bytes] of early.splice(0)) forward(job, index, bytes);
}

// Số đo cho benchmark: bộ nhớ wasm (byte) của từng worker đang rảnh.
export function workerMemory() {
  return Promise.all(
    workers
      .filter((worker) => worker.task === null)
      .map(
        (worker) =>
          new Promise((resolve) => {
            const previous = worker.handle.onmessage;
            worker.handle.onmessage = (event) => {
              worker.handle.onmessage = previous;
              resolve(event.data.stat.memory);
            };
            worker.handle.postMessage({ stat: true });
          }),
      ),
  );
}

// ---------------------------------------------------------------- gfx: renderer 3D (specs/wasm.md §12)
//
// Rust kiểm tham số rồi gọi vào đây; mọi thứ chạm WebGL nằm ở JS. `gfx.draw*` chỉ ghi lại, `gfx.flush` mới vẽ:
//  - vật đặc và đục lỗ gom theo cặp (lưới, vật liệu), xếp để ít đổi trạng thái;
//  - vật trong suốt và sprite vẽ đúng thứ tự chương trình gọi.
//
// Handle là số tăng dần, không dùng lại. Lưới 0 (hộp) và 1 (mặt phẳng) dựng sẵn; texture bắt đầu từ 1.

const GFX_MASK = 1;
const GFX_BLEND = 2;
const GFX_ADD = 3;
const GFX_MODEL = 5; // attribute của ma trận: bốn cột 5..8
const GFX_SPRITE_BYTES = 40;
// Mỗi khung chỉ đưa chừng này byte ảnh lên GPU, để vào cảnh mới không khựng. Ảnh lớn hơn thì đi một mình một khung.
const GFX_UPLOAD_PER_FRAME = 8 * 1024 * 1024;
// Bản đồ bóng phủ rộng hơn `radius` chừng này (phần của `radius`): tâm đi trong phần dư thì chưa phải vẽ lại.
const GFX_SHADOW_SPARE = 0.25;
// Nắng lệch quá 0,25 độ mới vẽ lại bóng: độ dài dây cung giữa hai hướng đơn vị.
const GFX_SHADOW_TURN = 2 * Math.sin((0.25 * Math.PI) / 360);

const gfxState = {
  ready: false,
  mesh: null, // chương trình cho vật đặc và trong suốt
  mask: null, // như trên, thêm `discard`; tách riêng vì `discard` tắt phép bỏ sớm điểm bị che
  sprite: null,
  white: null,
  unlit: null, // lightmap trung tính: bóng 1, cộng thêm 0
  stream: { buffer: null, bytes: 0 },
  sprites: { vao: null, buffer: null, bytes: 0, index: null, quads: 0 },
  meshes: new Map(),
  nextMesh: 2,
  textures: new Map(),
  nextTexture: 1,
  uploads: [], // ảnh đã giải nén, chờ lên GPU
  materials: [],
  groups: new Map(),
  nextGroup: 1,
  buckets: new Map(), // vật động đặc/đục lỗ, theo (lưới, vật liệu, lật gương, đổ bóng)
  solidGroups: [], // `gfx.instances` đặc/đục lỗ chờ vẽ
  ordered: { calls: 0, list: [], data: new Float32Array(16 * 64), count: 0 },
  trash: [], // GL đã bị xoá trong lúc còn lệnh vẽ chờ
  camera: { eye: [0, 0, 5], target: [0, 0, 0], fov: Math.PI / 3, near: 0.1, far: 100 },
  light: { direction: [0.4, -0.7, -0.5], diffuse: [0.75, 0.75, 0.75], ambient: [0.25, 0.25, 0.25], baked: 1 },
  shadow: {
    center: [0, 0, 0], radius: 1, strength: 0, size: 2048,
    cast: null, castMask: null, castSprite: null, // chương trình vẽ độ sâu từ phía mặt trời
    blank: null, // bản đồ 1x1 toàn sáng, gắn khi không có bóng: shader khai `sampler2DShadow` thì lúc nào cũng phải có texture độ sâu
    still: { texture: null, frame: null, size: 0 }, // bản đồ chỉ có nhà cửa: vẽ lại khi cần, sprite đọc bản này
    // Bản đồ đủ: chép `still` rồi vẽ thêm vật động và sprite có `cast`. `fresh` = khung này đã chép, lần `flush` sau vẽ thêm vào.
    full: { texture: null, frame: null, size: 0, fresh: false },
    map: null, // lần vẽ `still` gần nhất: hướng nắng, trục, tâm, cỡ, số nhóm; `null` = chưa vẽ
    stamp: 0, // mỗi lần vẽ một số; nhóm có mặt trong lần đó mang số này
    seen: false, // khung này đã có lần `flush` mang vật đổ bóng
    before: false, // như trên, của khung trước
    limit: 0, // cạnh texture lớn nhất máy cho phép
  },
  fog: { color: [0, 0, 0], near: 0, far: 0 },
};

/// Số cộng dồn từ lúc mở trang, trừ hai số `*_bytes` là lượng đang giữ (texture của `gfx.texture`; lưới và nhóm của chương trình).
globalThis.__flowGfxStats = {
  flushes: 0, instances: 0, draw_calls: 0, triangles: 0, texture_bytes: 0, mesh_bytes: 0, shadow_bytes: 0, shadow_passes: 0, shadow_copies: 0,
  cpu_ms: 0, frame_ms: 0, frame_count: 0,
};

const gfxNormalize = (v) => {
  const length = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / length, v[1] / length, v[2] / length];
};
const gfxCross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const gfxDot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/// Trục và ma trận nhìn-chiếu (theo cột) của camera hiện tại, với tỉ lệ khung của canvas.
function gfxView() {
  const { eye, target, fov, near, far } = gfxState.camera;
  const aspect = canvas.clientHeight ? canvas.clientWidth / canvas.clientHeight || 16 / 9 : 16 / 9;
  const back = gfxNormalize([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
  let right = gfxCross([0, 1, 0], back);
  // Nhìn thẳng đứng thì trục cao không cho biết đâu là bên phải: lấy trục x.
  right = Math.hypot(...right) > 1e-9 ? gfxNormalize(right) : [1, 0, 0];
  const up = gfxCross(back, right);
  const focal = 1 / Math.tan(fov / 2);
  const scaleZ = (far + near) / (near - far);
  const moveZ = (2 * far * near) / (near - far);
  const matrix = new Float32Array(16);
  const rows = [right.map((v) => (v * focal) / aspect), up.map((v) => v * focal), back.map((v) => v * scaleZ), back.map((v) => -v)];
  rows.forEach((row, index) => {
    for (let column = 0; column < 3; column += 1) matrix[column * 4 + index] = row[column];
    matrix[12 + index] = -gfxDot(row, eye) + (index === 2 ? moveZ : 0);
  });
  return { eye, right, up, forward: back.map((v) => -v), near, far, matrix };
}

const GFX_FOG = `
  uniform vec3 u_fogColor;
  uniform vec2 u_fog;
  vec3 fogged(vec3 color, float depth) {
    return clamp(mix(color, u_fogColor, clamp((depth - u_fog.x) * u_fog.y, 0.0, 1.0)), 0.0, 1.0);
  }`;

// Phần của điểm bị che khỏi mặt trời, 0..1. `at` tính từ tâm vùng bóng. Bốn lần đọc, mỗi lần GPU tự so và hoà 2x2 điểm: mép bóng mềm
// khoảng ba điểm ảnh của bản đồ. Gần rìa `radius` thì nhạt dần, nên vùng bóng không lộ mép khi đi.
// Đừng đổi sang `textureLod`: Direct3D 11 không biên dịch được nó trên `sampler2DShadow` trong vertex shader (sprite mất hẳn).
const GFX_SHADOW = `
  precision highp sampler2DShadow;
  uniform sampler2DShadow u_shadowMap;
  uniform mat4 u_shadowMatrix;
  uniform vec3 u_shadowCenter;
  uniform vec3 u_shadowSize; // radius, một điểm ảnh của bản đồ theo uv, theo đơn vị thế giới
  uniform float u_shadow; // độ đậm; 0 = không có bóng
  float covered(vec3 at) {
    float edge = 1.0 - smoothstep(0.9, 1.0, length(at) / u_shadowSize.x);
    vec3 spot = (u_shadowMatrix * vec4(at, 1.0)).xyz;
    spot.z = clamp(spot.z, 0.0, 1.0);
    vec2 tap = vec2(0.5, -0.5) * u_shadowSize.y;
    float light = texture(u_shadowMap, spot + vec3(tap.xx, 0.0)) + texture(u_shadowMap, spot + vec3(tap.xy, 0.0)) +
      texture(u_shadowMap, spot + vec3(tap.yx, 0.0)) + texture(u_shadowMap, spot + vec3(tap.yy, 0.0));
    return (1.0 - light * 0.25) * edge;
  }`;

const GFX_MESH_VERTEX = `#version 300 es
  layout(location = 0) in vec3 a_position;
  layout(location = 1) in vec3 a_normal;
  layout(location = 2) in vec2 a_uv;
  layout(location = 3) in vec2 a_uv2;
  layout(location = 4) in vec4 a_color;
  layout(location = ${GFX_MODEL}) in mat4 a_model;
  uniform mat4 u_matrix;
  uniform vec3 u_eye;
  uniform vec3 u_forward;
  uniform vec2 u_uv;
  uniform vec3 u_shadowCenter;
  out vec3 v_normal;
  out vec3 v_place;
  out vec2 v_uv;
  out vec2 v_uv2;
  out vec4 v_color;
  out float v_depth;
  void main() {
    vec4 world = a_model * vec4(a_position, 1.0);
    // Nghịch đảo chuyển vị (sai khác một hệ số): đúng cả khi phóng không đều hoặc lật gương.
    mat3 m = mat3(a_model);
    mat3 cofactor = mat3(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1]));
    vec3 normal = cofactor * a_normal * (dot(m[0], cofactor[0]) < 0.0 ? -1.0 : 1.0);
    v_normal = normal / max(length(normal), 1e-30);
    v_uv = a_uv + u_uv;
    v_uv2 = a_uv2;
    v_color = a_color;
    v_depth = dot(world.xyz - u_eye, u_forward);
    v_place = world.xyz - u_shadowCenter;
    gl_Position = u_matrix * world;
  }`;

const gfxMeshFragment = (mask) => `#version 300 es
  precision highp float;
  in vec3 v_normal;
  in vec3 v_place;
  in vec2 v_uv;
  in vec2 v_uv2;
  in vec4 v_color;
  in float v_depth;
  uniform sampler2D u_texture;
  uniform sampler2D u_lightmap;
  uniform vec4 u_color;
  uniform vec3 u_light;
  uniform vec3 u_diffuse;
  uniform vec3 u_ambient;
  uniform float u_cutoff;
  uniform float u_solid;
  uniform float u_baked;
  out vec4 outColor;
  ${GFX_FOG}
  ${GFX_SHADOW}
  void main() {
    vec4 color = texture(u_texture, v_uv) * v_color * u_color;
    ${mask ? 'if (color.a < u_cutoff) discard;' : ''}
    vec3 normal = v_normal / max(length(v_normal), 1e-6);
    float lambert = max(dot(gl_FrontFacing ? normal : -normal, u_light), 0.0);
    color.rgb *= min(u_ambient + u_diffuse * lambert, 1.0);
    vec4 baked = texture(u_lightmap, v_uv2);
    float shade = mix(1.0, baked.a, u_baked);
    if (u_shadow > 0.0) {
      // Nhích khỏi mặt theo pháp tuyến hình học (pháp tuyến của lưới có thể thiếu) để mặt không tự đổ bóng lên mình.
      vec3 face = cross(dFdx(v_place), dFdy(v_place));
      face /= max(length(face), 1e-30);
      float slant = dot(face, u_light);
      shade *= 1.0 - u_shadow * covered(v_place + face * (1.5 * u_shadowSize.z * sqrt(max(1.0 - slant * slant, 0.0))));
    }
    color.rgb = color.rgb * shade + baked.rgb;
    outColor = vec4(fogged(color.rgb, v_depth), max(color.a, u_solid));
  }`;

/// Vẽ độ sâu nhìn từ mặt trời. Chỉ bản đục lỗ mới phải đọc texture.
const GFX_CAST_VERTEX = `#version 300 es
  layout(location = 0) in vec3 a_position;
  layout(location = 2) in vec2 a_uv;
  layout(location = 4) in vec4 a_color;
  layout(location = ${GFX_MODEL}) in mat4 a_model;
  uniform mat4 u_matrix;
  uniform vec2 u_uv;
  out vec2 v_uv;
  out float v_alpha;
  void main() {
    v_uv = a_uv + u_uv;
    v_alpha = a_color.a;
    gl_Position = u_matrix * (a_model * vec4(a_position, 1.0));
    gl_Position.z = max(gl_Position.z, -1.0); // vật động gần mặt trời hơn mọi nhà: ép về mặt gần, đừng để bị cắt mất
  }`;

/// Sprite khi đổ bóng: tấm hình dựng đứng, quay mặt về phía mặt trời (`u_side` nằm ngang). Dùng tấm quay về camera như lúc vẽ thì
/// nắng chiếu ngang chỉ còn một vệt.
const GFX_CAST_SPRITE_VERTEX = `#version 300 es
  layout(location = 0) in vec3 a_at;
  layout(location = 1) in vec2 a_offset;
  layout(location = 2) in vec2 a_uv;
  layout(location = 3) in vec4 a_color;
  layout(location = 5) in float a_flags;
  uniform mat4 u_matrix;
  uniform vec3 u_side;
  out vec2 v_uv;
  out float v_alpha;
  void main() {
    v_uv = a_uv;
    v_alpha = a_color.a;
    gl_Position = u_matrix * vec4(a_at + u_side * a_offset.x + vec3(0.0, a_offset.y, 0.0), 1.0);
    gl_Position.z = max(gl_Position.z, -1.0);
    if (a_flags < 1.5) gl_Position = vec4(2.0, 2.0, 2.0, 1.0); // không có cast: cả hình dồn vào một điểm ngoài khung
  }`;

const gfxCastFragment = (mask) => `#version 300 es
  precision highp float;
  in vec2 v_uv;
  in float v_alpha;
  uniform sampler2D u_texture;
  uniform float u_opacity;
  uniform float u_cutoff;
  void main() {
    ${mask ? 'if (texture(u_texture, v_uv).a * v_alpha * u_opacity < u_cutoff) discard;' : ''}
  }`;

// Tấm hình song song với màn hình, nhưng độ sâu lấy của mặt đứng đi qua chân: nếu không, camera nhìn từ trên xuống làm đầu
// nhân vật bị bức tường sau lưng cắt mất.
const GFX_SPRITE_VERTEX = `#version 300 es
  layout(location = 0) in vec3 a_at;
  layout(location = 1) in vec2 a_offset;
  layout(location = 2) in vec2 a_uv;
  layout(location = 3) in vec4 a_color;
  layout(location = 4) in float a_bias;
  layout(location = 5) in float a_flags; // 1 = sharp, 2 = cast
  uniform mat4 u_matrix;
  uniform vec3 u_eye;
  uniform vec3 u_forward;
  uniform vec3 u_right;
  uniform vec3 u_up;
  uniform vec2 u_range;
  ${GFX_SHADOW}
  out vec2 v_uv;
  out vec4 v_color;
  out float v_depth;
  flat out float v_sharp;
  void main() {
    v_uv = a_uv;
    v_color = a_color;
    // Bóng đọc một lần ở chân, nhấc lên một chút cho khỏi mặt đất: cả hình tối đều.
    if (u_shadow > 0.0) v_color.rgb *= 1.0 - u_shadow * covered(a_at - u_shadowCenter + vec3(0.0, 3.0 * u_shadowSize.z, 0.0));
    v_sharp = mod(a_flags, 2.0);
    vec3 foot = a_at - u_eye;
    float footDepth = dot(foot, u_forward);
    v_depth = footDepth;
    if (footDepth < u_range.x) {
      gl_Position = vec4(2.0, 2.0, 2.0, 1.0); // chân ở sau lưng hoặc sát mắt: không vẽ
      return;
    }
    vec3 offset = u_right * a_offset.x + u_up * a_offset.y;
    vec3 corner = foot + offset;
    vec3 wall = cross(u_right, vec3(0.0, 1.0, 0.0));
    float reach = dot(corner, wall);
    float along = dot(foot, wall) / reach;
    // Camera gần như nhìn thẳng xuống: tia không cắt mặt đứng, dùng độ sâu của chân.
    if (abs(reach) > 1e-3 * length(corner) && along > 0.0) v_depth = along * dot(corner, u_forward);
    float near = u_range.x;
    float far = u_range.y;
    float depth = max(v_depth - a_bias, near);
    gl_Position = u_matrix * vec4(a_at + offset, 1.0);
    gl_Position.z = ((far + near) - 2.0 * far * near / depth) / (far - near) * gl_Position.w;
  }`;

// `sharp`: quanh tâm mỗi điểm ảnh gốc giữ nguyên màu (nửa bề rộng), nửa còn lại ở hai mép mới hoà sang điểm kế. Dồn toạ độ rồi
// để GPU lấy mẫu tuyến tính như thường. Cờ nằm trên đỉnh nên sprite nét và mềm vẫn chung một draw call.
const GFX_SPRITE_FRAGMENT = `#version 300 es
  precision highp float;
  in vec2 v_uv;
  in vec4 v_color;
  in float v_depth;
  flat in float v_sharp;
  uniform sampler2D u_texture;
  out vec4 outColor;
  ${GFX_FOG}
  void main() {
    vec2 uv = v_uv;
    if (v_sharp > 0.5) {
      vec2 size = vec2(textureSize(u_texture, 0));
      vec2 seam = floor(uv * size + 0.5); // ranh giới điểm ảnh gần nhất
      uv = (seam + clamp((uv * size - seam) * 2.0, -0.5, 0.5)) / size;
    }
    vec4 color = texture(u_texture, uv) * v_color;
    if (color.a <= 0.0) discard;
    outColor = vec4(fogged(color.rgb, v_depth), color.a);
  }`;

/// Biên dịch một chương trình; trả `{ program, at }`, `at` là vị trí uniform theo tên.
function gfxProgram(vertexSource, fragmentSource) {
  const handle = gl.createProgram();
  gl.attachShader(handle, compile(gl.VERTEX_SHADER, vertexSource));
  gl.attachShader(handle, compile(gl.FRAGMENT_SHADER, fragmentSource));
  gl.linkProgram(handle);
  if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) throw new Error('gfx: ' + gl.getProgramInfoLog(handle));
  const at = {};
  const count = gl.getProgramParameter(handle, gl.ACTIVE_UNIFORMS);
  for (let index = 0; index < count; index += 1) {
    const { name } = gl.getActiveUniform(handle, index);
    at[name] = gl.getUniformLocation(handle, name);
  }
  gl.useProgram(handle);
  gl.uniform1i(at.u_texture, 0);
  if (at.u_lightmap) gl.uniform1i(at.u_lightmap, 1);
  if (at.u_shadowMap) gl.uniform1i(at.u_shadowMap, 2);
  return { handle, at };
}

function gfxPixel(red, green, blue, alpha) {
  return makeTexture(1, 1, new Uint8Array([red, green, blue, alpha]), false);
}

/// Texture độ sâu vuông, đọc bằng phép so (`sampler2DShadow`); để nguyên đang gắn.
function gfxDepthTexture(size) {
  const texture = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, size, size);
  for (const [name, value] of [
    [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
    [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL],
  ]) gl.texParameteri(gl.TEXTURE_2D, name, value);
  return texture;
}

/// Dựng chương trình ở lần dùng `gfx` đầu tiên: trang chỉ vẽ 2D không phải trả giá này.
function gfxEnsure() {
  if (gfxState.ready || !gl) return;
  gfxState.ready = true;
  gfxState.mesh = gfxProgram(GFX_MESH_VERTEX, gfxMeshFragment(false));
  gfxState.mask = gfxProgram(GFX_MESH_VERTEX, gfxMeshFragment(true));
  gfxState.sprite = gfxProgram(GFX_SPRITE_VERTEX, GFX_SPRITE_FRAGMENT);
  gl.uniform1i(gfxState.sprite.at.u_shadowMap, 3); // sprite đọc bản đồ chỉ có nhà: đọc bản đủ thì nó tự che chân mình
  gfxState.white = gfxPixel(255, 255, 255, 255);
  gfxState.unlit = gfxPixel(0, 0, 0, 255);
  gfxState.shadow.limit = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  gfxState.shadow.blank = gfxDepthTexture(1);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 1, 1, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, new Uint32Array([0xffffffff]));
  gfxState.stream.buffer = gl.createBuffer();
  const sprites = gfxState.sprites;
  sprites.buffer = gl.createBuffer();
  sprites.index = gl.createBuffer();
  sprites.vao = gl.createVertexArray();
  gl.bindVertexArray(sprites.vao);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, sprites.index);
  gl.bindBuffer(gl.ARRAY_BUFFER, sprites.buffer);
  const parts = [[3, gl.FLOAT, false, 0], [2, gl.FLOAT, false, 12], [2, gl.FLOAT, false, 20], [4, gl.UNSIGNED_BYTE, true, 28], [1, gl.FLOAT, false, 32], [1, gl.FLOAT, false, 36]];
  parts.forEach(([size, type, normalized, offset], location) => {
    gl.enableVertexAttribArray(location);
    gl.vertexAttribPointer(location, size, type, normalized, GFX_SPRITE_BYTES, offset);
  });
  gl.bindVertexArray(null);
}

// --- lưới

/// Trỏ attribute của lưới vào VAO đang gắn. `offsets`: pos, normal, uv, uv2, color; -1 = không có (dùng hằng, xem `gfxBegin`).
function gfxMeshAttributes(mesh) {
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.indexBuffer);
  gl.bindBuffer(gl.ARRAY_BUFFER, mesh.vertexBuffer);
  const parts = [[3, gl.FLOAT, false], [3, gl.BYTE, true], [2, gl.FLOAT, false], [2, gl.UNSIGNED_SHORT, true], [4, gl.UNSIGNED_BYTE, true]];
  parts.forEach(([size, type, normalized], location) => {
    if (mesh.offsets[location] < 0) return;
    gl.enableVertexAttribArray(location);
    gl.vertexAttribPointer(location, size, type, normalized, mesh.stride, mesh.offsets[location]);
  });
}

/// Trỏ ma trận của từng bản sao vào `buffer` đang gắn, bắt đầu từ bản sao `first`.
function gfxModelAttributes(first) {
  for (let column = 0; column < 4; column += 1) {
    gl.vertexAttribPointer(GFX_MODEL + column, 4, gl.FLOAT, false, 64, first * 64 + column * 16);
  }
}

function gfxEnableModel() {
  for (let column = 0; column < 4; column += 1) {
    gl.enableVertexAttribArray(GFX_MODEL + column);
    gl.vertexAttribDivisor(GFX_MODEL + column, 1);
  }
}

function gfxNewMesh(id, vertices, indices, stride, offsets, bounds) {
  const mesh = { id, stride, offsets, bounds, count: indices.length / 4, bytes: vertices.length + indices.length, groups: new Set(), dead: false };
  gfxState.meshes.set(id, mesh);
  if (!gl) return mesh;
  gfxEnsure();
  mesh.vertexBuffer = gl.createBuffer();
  mesh.indexBuffer = gl.createBuffer();
  mesh.vao = gl.createVertexArray();
  gl.bindVertexArray(mesh.vao);
  gfxMeshAttributes(mesh);
  gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
  gfxEnableModel();
  gl.bindVertexArray(null);
  return mesh;
}

/// Lưới dựng sẵn: mỗi mặt bốn góc `[dưới trái, dưới phải, trên phải, trên trái]` nhìn từ ngoài, uv 0..1.
function gfxBuiltinMesh(id) {
  const faces =
    id === 1
      ? [{ n: [0, 127, 0], v: [[-5, 0, 5], [5, 0, 5], [5, 0, -5], [-5, 0, -5]] }]
      : [
          { n: [0, 0, 127], v: [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]] },
          { n: [0, 0, -127], v: [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]] },
          { n: [127, 0, 0], v: [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]] },
          { n: [-127, 0, 0], v: [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]] },
          { n: [0, 127, 0], v: [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]] },
          { n: [0, -127, 0], v: [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]] },
        ];
  const uv = [[0, 1], [1, 1], [1, 0], [0, 0]];
  const vertices = new DataView(new ArrayBuffer(faces.length * 4 * 24));
  const indices = new Uint32Array(faces.length * 6);
  faces.forEach((face, index) => {
    face.v.forEach((corner, k) => {
      const at = (index * 4 + k) * 24;
      corner.forEach((value, axis) => vertices.setFloat32(at + axis * 4, value, true));
      face.n.forEach((value, axis) => vertices.setInt8(at + 12 + axis, value));
      uv[k].forEach((value, axis) => vertices.setFloat32(at + 16 + axis * 4, value, true));
    });
    indices.set([0, 1, 2, 0, 2, 3].map((k) => index * 4 + k), index * 6);
  });
  const half = id === 1 ? 5 : 0.5;
  const height = id === 1 ? 0 : 0.5;
  const bounds = [-half, -height, -half, half, height, half];
  return gfxNewMesh(id, new Uint8Array(vertices.buffer), new Uint8Array(indices.buffer), 24, [0, 12, 16, -1, -1], bounds);
}

const gfxFindMesh = (id) => gfxState.meshes.get(id) ?? (id === 0 || id === 1 ? gfxBuiltinMesh(id) : undefined);

globalThis.__flowGfxMesh = (vertices, indices, stride, offsets, bounds) => {
  const id = gfxState.nextMesh;
  gfxState.nextMesh += 1;
  // `offsets`, `bounds` là view vào bộ nhớ wasm: giữ lại thì phải chép.
  const mesh = gfxNewMesh(id, vertices, indices, stride, [...offsets], [...bounds]);
  globalThis.__flowGfxStats.mesh_bytes += mesh.bytes;
  return id;
};

/// Xoá thứ thuộc GL. Còn lệnh vẽ chờ `gfx.flush` thì hoãn tới sau lần đó.
function gfxDiscard(remove) {
  if (!gl) return;
  const { ordered, solidGroups, buckets, trash } = gfxState;
  let waiting = ordered.list.length > 0 || solidGroups.length > 0;
  for (const bucket of buckets.values()) waiting ||= bucket.count > 0;
  if (waiting) trash.push(remove);
  else remove();
}

globalThis.__flowGfxFreeMesh = (id) => {
  const mesh = gfxState.meshes.get(id);
  if (!mesh || id < 2) return false;
  gfxState.meshes.delete(id);
  mesh.dead = true;
  globalThis.__flowGfxStats.mesh_bytes -= mesh.bytes;
  // VAO của nhóm giữ buffer của lưới sống tiếp trên GPU, nên bỏ luôn; nhóm đó không vẽ được nữa.
  for (const group of mesh.groups) {
    globalThis.__flowGfxStats.mesh_bytes -= group.bytes;
    group.bytes = 0;
  }
  gfxDiscard(() => {
    for (const group of mesh.groups) gfxFreeRuns(group);
    gl.deleteVertexArray(mesh.vao);
    gl.deleteBuffer(mesh.vertexBuffer);
    gl.deleteBuffer(mesh.indexBuffer);
  });
  return true;
};

// --- texture

globalThis.__flowGfxTexture = (url, path, repeat, smooth, mipmap) => {
  const id = gfxState.nextTexture;
  gfxState.nextTexture += 1;
  const record = { id, state: 'loading', tex: null, bytes: 0, repeat, smooth, mipmap, dead: false, cancel: new AbortController() };
  gfxState.textures.set(id, record);
  gfxLoadTexture(record, url).catch((error) => {
    if (record.dead) return;
    record.state = 'failed';
    const name = path.length > 80 ? path.slice(0, 80) + '…' : path;
    console.error(`flow: không nạp được texture ${name}: ${error.message}`);
  });
  return id;
};

async function gfxLoadTexture(record, url) {
  if (!gl) throw new Error('không có WebGL2');
  // Quyền xét trên URL này, nên không được đi tiếp sang URL khác.
  const response = await fetch(url, { redirect: 'error', signal: record.cancel.signal });
  if (!response.ok) throw new Error(`máy chủ trả ${response.status}`);
  // Giải nén ngoài luồng chính. Giữ nguyên số trong file: không nhân alpha, không đổi không gian màu.
  const bitmap = await createImageBitmap(await response.blob(), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
  if (record.dead) {
    bitmap.close();
    return;
  }
  const limit = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  if (bitmap.width > limit || bitmap.height > limit) {
    const size = `${bitmap.width}x${bitmap.height}`;
    bitmap.close();
    throw new Error(`ảnh ${size} vượt cỡ lớn nhất của máy này (${limit})`);
  }
  gfxState.uploads.push({ record, bitmap });
}

function gfxUploadTextures() {
  const { uploads } = gfxState;
  let spent = 0;
  while (uploads.length > 0) {
    const { record, bitmap } = uploads[0];
    const { width, height } = bitmap;
    const bytes = width * height * 4;
    if (!record.dead && spent > 0 && spent + bytes > GFX_UPLOAD_PER_FRAME) return;
    uploads.shift();
    if (!record.dead) {
      spent += bytes;
      const levels = record.mipmap ? Math.floor(Math.log2(Math.max(width, height))) + 1 : 1;
      record.tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, record.tex);
      gl.texStorage2D(gl.TEXTURE_2D, levels, gl.RGBA8, width, height);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
      if (levels > 1) gl.generateMipmap(gl.TEXTURE_2D);
      const wrap = record.repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE;
      const near = record.smooth ? gl.LINEAR : gl.NEAREST;
      const small = record.smooth ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST_MIPMAP_NEAREST;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, near);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, levels > 1 ? small : near);
      for (let level = 0; level < levels; level += 1) {
        record.bytes += Math.max(1, width >> level) * Math.max(1, height >> level) * 4;
      }
      globalThis.__flowGfxStats.texture_bytes += record.bytes;
      record.state = 'ready';
    }
    bitmap.close();
  }
}

globalThis.__flowGfxTextureState = (id) => gfxState.textures.get(id)?.state ?? 'failed';

globalThis.__flowGfxFreeTexture = (id) => {
  const record = gfxState.textures.get(id);
  if (!record) return false;
  gfxState.textures.delete(id);
  record.dead = true;
  record.cancel.abort();
  globalThis.__flowGfxStats.texture_bytes -= record.bytes;
  if (record.tex) gfxDiscard(() => gl.deleteTexture(record.tex));
  return true;
};

// --- vật liệu, camera, đèn

globalThis.__flowGfxMaterial = (red, green, blue, opacity, textureId, lightmapId, alpha, cutoff, doubleSided, lit) => {
  const texture = gfxState.textures.get(textureId) ?? null;
  const lightmap = gfxState.textures.get(lightmapId) ?? null;
  if (textureId !== 0 && !texture) return -1;
  if (lightmapId !== 0 && !lightmap) return -2;
  const id = gfxState.materials.length;
  gfxState.materials.push({ id, color: [red, green, blue, opacity], texture, lightmap, alpha, cutoff, doubleSided, lit, u: 0, v: 0 });
  return id;
};

globalThis.__flowGfxMaterialUv = (id, u, v) => {
  const material = gfxState.materials[id];
  if (!material) return false;
  // Chỉ phần lẻ có nghĩa khi lặp, và số nhỏ thì f32 của shader không mất độ chính xác khi trôi lâu.
  const loops = !material.texture || material.texture.repeat;
  material.u = loops ? u % 1 : u;
  material.v = loops ? v % 1 : v;
  return true;
};

globalThis.__flowGfxClear = (red, green, blue, alpha) => {
  if (!gl) return;
  gl.clearColor(red, green, blue, alpha);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
};

globalThis.__flowGfxCamera = (eyeX, eyeY, eyeZ, targetX, targetY, targetZ, fov, near, far) => {
  gfxState.camera = { eye: [eyeX, eyeY, eyeZ], target: [targetX, targetY, targetZ], fov, near, far };
};

globalThis.__flowGfxLight = (values) => {
  const [x, y, z, ...rest] = values;
  gfxState.light = { direction: [x, y, z], diffuse: rest.slice(0, 3), ambient: rest.slice(3, 6), baked: rest[6] };
};

globalThis.__flowGfxShadow = (x, y, z, radius, strength, size) => {
  Object.assign(gfxState.shadow, { center: [x, y, z], radius, strength, size });
};

globalThis.__flowGfxFog = (red, green, blue, near, far) => {
  gfxState.fog = { color: [red, green, blue], near, far };
};

// --- ghi lệnh vẽ

/// Ma trận lật gương (định thức âm) đổi chiều tam giác trên màn hình.
const gfxMirrored = (m, at) =>
  m[at] * (m[at + 5] * m[at + 10] - m[at + 6] * m[at + 9]) -
    m[at + 1] * (m[at + 4] * m[at + 10] - m[at + 6] * m[at + 8]) +
    m[at + 2] * (m[at + 4] * m[at + 9] - m[at + 5] * m[at + 8]) <
  0;

/// Chỗ cho `extra` ma trận nữa ở cuối `store`, trả vị trí (float) bắt đầu ghi.
function gfxReserve(store, extra) {
  const at = store.count * 16;
  const needed = at + extra * 16;
  if (needed > store.data.length) {
    const grown = new Float32Array(Math.max(store.data.length * 2, needed));
    grown.set(store.data.subarray(0, at));
    store.data = grown;
  }
  store.count += extra;
  return at;
}

let gfxLastBucket = null; // vòng lặp vẽ nhiều vật cùng loại hỏi đi hỏi lại một ngăn

function gfxBucket(mesh, material, mirrored, cast) {
  const last = gfxLastBucket;
  if (last && last.mesh === mesh && last.material === material && last.mirrored === mirrored && last.cast === cast) return last;
  const key = (mesh.id * 2 ** 26 + material.id) * 4 + (cast ? 2 : 0) + (mirrored ? 1 : 0);
  let bucket = gfxState.buckets.get(key);
  if (!bucket) {
    bucket = { mesh, material, mirrored, cast, data: new Float32Array(16 * 16), count: 0, first: 0, used: 0 };
    gfxState.buckets.set(key, bucket);
  }
  bucket.used = globalThis.__flowGfxStats.flushes;
  gfxLastBucket = bucket;
  return bucket;
}

/// Ghi `count` ma trận liền nhau của `source`, cùng chiều lật.
function gfxRecord(mesh, material, mirrored, cast, source, from, count) {
  if (material.alpha < GFX_BLEND) {
    const bucket = gfxBucket(mesh, material, mirrored, cast);
    const at = gfxReserve(bucket, count);
    bucket.data.set(count * 16 === source.length ? source : source.subarray(from * 16, (from + count) * 16), at);
    return;
  }
  const { ordered } = gfxState;
  const first = ordered.count;
  const at = gfxReserve(ordered, count);
  ordered.data.set(source.subarray(from * 16, (from + count) * 16), at);
  ordered.list.push({ call: ordered.calls, group: null, mesh, material, mirrored, first, count });
}

/// Các đoạn liền nhau cùng chiều lật: `[{ first, count, mirrored }]`.
function gfxRuns(matrices) {
  const runs = [];
  const count = matrices.length / 16;
  for (let first = 0; first < count; ) {
    const mirrored = gfxMirrored(matrices, first * 16);
    let end = first + 1;
    while (end < count && gfxMirrored(matrices, end * 16) === mirrored) end += 1;
    runs.push({ first, count: end - first, mirrored });
    first = end;
  }
  return runs;
}

/// Kết thúc một lời gọi vẽ: 1 = vật đặc, 2 = vật vẽ theo thứ tự (Rust đếm số này để chen sprite đúng chỗ).
function gfxRecorded(material) {
  if (material.alpha < GFX_BLEND) return 1;
  gfxState.ordered.calls += 1;
  return 2;
}

const gfxOne = new Float32Array(16);
let gfxFlat = new Float32Array(0);

globalThis.__flowGfxDraw = (meshId, materialId, cast, m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, m10, m11, m12, m13, m14, m15) => {
  const mesh = gfxFindMesh(meshId);
  if (!mesh) return -1;
  const material = gfxState.materials[materialId];
  if (!material) return -2;
  const m = gfxOne;
  m[0] = m0;
  m[1] = m1;
  m[2] = m2;
  m[3] = m3;
  m[4] = m4;
  m[5] = m5;
  m[6] = m6;
  m[7] = m7;
  m[8] = m8;
  m[9] = m9;
  m[10] = m10;
  m[11] = m11;
  m[12] = m12;
  m[13] = m13;
  m[14] = m14;
  m[15] = m15;
  gfxRecord(mesh, material, gfxMirrored(m, 0), cast, m, 0, 1);
  return gfxRecorded(material);
};

// Ghi **N** bản sao trong một lời gọi: `flat` là 16 float mỗi bản sao (nối tiếp). Đây là API cần dùng khi vẽ hàng nghìn vật
// mỗi khung — chi phí wasm→JS cho mỗi `gfx.draw` là nghẽn thật (docs/perf.md).
globalThis.__flowGfxDrawBatch = (meshId, materialId, flat, cast) => {
  const mesh = gfxFindMesh(meshId);
  if (!mesh) return -1;
  const material = gfxState.materials[materialId];
  if (!material) return -2;
  // Đổi sang f32 một lượt trước: đọc từng số của view f64 vào bộ nhớ wasm chậm hơn nhiều.
  if (gfxFlat.length < flat.length) gfxFlat = new Float32Array(flat.length);
  gfxFlat.set(flat);
  const matrices = gfxFlat.subarray(0, flat.length);
  for (const run of gfxRuns(matrices)) gfxRecord(mesh, material, run.mirrored, cast, matrices, run.first, run.count);
  return gfxRecorded(material);
};

/// Hộp bao của cả nhóm: hộp của lưới đi qua từng ma trận.
function gfxGroupBounds(bounds, matrices) {
  const center = [0, 1, 2].map((axis) => (bounds[axis] + bounds[axis + 3]) / 2);
  const half = [0, 1, 2].map((axis) => (bounds[axis + 3] - bounds[axis]) / 2);
  const out = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
  for (let at = 0; at < matrices.length; at += 16) {
    for (let axis = 0; axis < 3; axis += 1) {
      const m0 = matrices[at + axis];
      const m1 = matrices[at + 4 + axis];
      const m2 = matrices[at + 8 + axis];
      const middle = m0 * center[0] + m1 * center[1] + m2 * center[2] + matrices[at + 12 + axis];
      const reach = Math.abs(m0) * half[0] + Math.abs(m1) * half[1] + Math.abs(m2) * half[2];
      out[axis] = Math.min(out[axis], middle - reach);
      out[axis + 3] = Math.max(out[axis + 3], middle + reach);
    }
  }
  return out;
}

globalThis.__flowGfxInstances = (meshId, materialId, flat, cast) => {
  const mesh = gfxFindMesh(meshId);
  if (!mesh) return -1;
  const material = gfxState.materials[materialId];
  if (!material) return -2;
  let matrices = new Float32Array(flat);
  let runs = gfxRuns(matrices);
  if (runs.length > 2 && material.alpha < GFX_BLEND) {
    // Vật đặc vẽ thứ tự nào cũng được: dồn bản lật gương về cuối để còn hai lời gọi. Vật trong suốt phải giữ thứ tự.
    const sorted = new Float32Array(matrices.length);
    let at = 0;
    for (const mirrored of [false, true]) {
      for (const run of runs) {
        if (run.mirrored !== mirrored) continue;
        sorted.set(matrices.subarray(run.first * 16, (run.first + run.count) * 16), at);
        at += run.count * 16;
      }
    }
    matrices = sorted;
    runs = gfxRuns(matrices);
  }
  const id = gfxState.nextGroup;
  gfxState.nextGroup += 1;
  const group = { mesh, material, cast, runs, bounds: gfxGroupBounds(mesh.bounds, matrices), buffer: null, bytes: matrices.byteLength };
  gfxState.groups.set(id, group);
  mesh.groups.add(group);
  globalThis.__flowGfxStats.mesh_bytes += group.bytes;
  if (gl && runs.length > 0) {
    group.buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, group.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, matrices, gl.STATIC_DRAW);
    for (const run of runs) {
      run.vao = gl.createVertexArray();
      gl.bindVertexArray(run.vao);
      gfxMeshAttributes(mesh);
      gfxEnableModel();
      gl.bindBuffer(gl.ARRAY_BUFFER, group.buffer);
      gfxModelAttributes(run.first);
    }
    gl.bindVertexArray(null);
  }
  return id;
};

globalThis.__flowGfxDrawInstances = (id) => {
  const group = gfxState.groups.get(id);
  if (!group) return -3;
  if (group.mesh.dead) return -1;
  if (group.material.alpha < GFX_BLEND) gfxState.solidGroups.push(group);
  else gfxState.ordered.list.push({ call: gfxState.ordered.calls, group });
  return gfxRecorded(group.material);
};

function gfxFreeRuns(group) {
  for (const run of group.runs) gl.deleteVertexArray(run.vao);
  if (group.buffer) gl.deleteBuffer(group.buffer);
  group.runs = [];
  group.buffer = null;
}

globalThis.__flowGfxFreeInstances = (id) => {
  const group = gfxState.groups.get(id);
  if (!group) return false;
  gfxState.groups.delete(id);
  group.mesh.groups.delete(group);
  globalThis.__flowGfxStats.mesh_bytes -= group.bytes;
  gfxDiscard(() => gfxFreeRuns(group));
  return true;
};

// --- vẽ

globalThis.__flowGfxFlush = (spriteVerts, spriteBatches) => {
  // Thời gian CPU của một khung (chuẩn bị buffer + gọi GL), không phải FPS: FPS bị `requestAnimationFrame` chặn ở 60 nên không
  // nói được còn dư bao nhiêu (docs/perf.md mục "CPU mỗi khung").
  const cpuStart = performance.now();
  globalThis.__flowGfxStats.flushes += 1;
  try {
    if (gl) gfxFlushBody(spriteVerts, spriteBatches);
  } finally {
    const { ordered, solidGroups, buckets, trash } = gfxState;
    for (const [key, bucket] of buckets) {
      bucket.count = 0;
      // Cặp (lưới, vật liệu) lâu không vẽ thì trả bộ nhớ.
      if (bucket.mesh.dead || globalThis.__flowGfxStats.flushes - bucket.used > 600) buckets.delete(key);
    }
    gfxLastBucket = null;
    ordered.calls = 0;
    ordered.count = 0;
    ordered.list.length = 0;
    solidGroups.length = 0;
    for (const remove of trash.splice(0)) remove();
    globalThis.__flowGfxStats.cpu_ms += performance.now() - cpuStart;
  }
};

/// Texture của vật liệu: `null` = còn đang tải (chưa vẽ), `fallback` = không có, hỏng hoặc đã xoá.
function gfxResolve(record, fallback) {
  if (!record || record.dead || record.state === 'failed') return fallback;
  return record.tex;
}

/// Sáu mặt của khung nhìn, dạng `[a, b, c, d]` với bên trong là `ax + by + cz + d >= 0`.
function gfxFrustum(m) {
  const planes = [];
  for (let row = 0; row < 3; row += 1) {
    for (const sign of [1, -1]) {
      planes.push([0, 4, 8, 12].map((column) => m[column + 3] + sign * m[column + row]));
    }
  }
  return planes;
}

const gfxVisible = (planes, b) =>
  planes.every((p) => p[0] * (p[0] > 0 ? b[3] : b[0]) + p[1] * (p[1] > 0 ? b[4] : b[1]) + p[2] * (p[2] > 0 ? b[5] : b[2]) + p[3] >= 0);

// --- bóng của mặt trời

/// Trục của khung nhìn từ mặt trời: `right`, `up` nằm ngang bản đồ bóng, `forward` là hướng tia nắng.
function gfxSunAxes(direction) {
  const forward = gfxNormalize(direction);
  const right = gfxNormalize(gfxCross(forward, Math.abs(forward[1]) > 0.99 ? [0, 0, 1] : [0, 1, 0]));
  return { right, up: gfxCross(right, forward), forward };
}

/// Hộp bao chiếu lên một trục: `[giữa, nửa bề dài]`.
function gfxSpan(b, axis) {
  let middle = 0;
  let reach = 0;
  for (let k = 0; k < 3; k += 1) {
    middle += (axis[k] * (b[k] + b[k + 3])) / 2;
    reach += (Math.abs(axis[k]) * (b[k + 3] - b[k])) / 2;
  }
  return [middle, reach];
}

/// Bóng cho lần `flush` này, `null` = không có. Hai bản đồ cùng cỡ, cùng ma trận: `still` chỉ có nhà cửa, chỉ vẽ lại khi có gì đổi
/// (nắng lệch, tâm đi xa, cỡ khác, tập nhóm khác, kể cả nhóm vừa tải xong texture); `full` thêm vật động và sprite có `cast`, dựng mỗi
/// khung. Không có gì động đổ bóng thì không đụng tới `full`.
function gfxShadowMap(view, moving, spriteVerts, spriteBatches) {
  const { shadow, light, solidGroups } = gfxState;
  const bright = Math.hypot(...light.direction);
  if (!(shadow.strength > 0 && bright > 0 && bright < Infinity)) return null;
  const loaded = (material) => gfxResolve(material.texture, gfxState.white) && gfxResolve(material.lightmap, gfxState.unlit);
  const casters = solidGroups.filter(({ cast, runs, material }) => cast && runs.length > 0 && loaded(material));
  // Khung chia nhiều lần `flush`, lần này không có nhà cửa: dùng bóng của lần có nhà cửa, đừng vẽ đè bản đồ rỗng.
  if (!(shadow.map && casters.length === 0 && (shadow.seen || shadow.before))) {
    shadow.seen ||= casters.length > 0;
    const size = Math.min(shadow.size, shadow.limit);
    const sun = gfxNormalize(light.direction);
    if (!gfxStillGood(casters, size, sun)) shadow.map = gfxCastShadows(casters, size, sun);
  }
  const movers = moving.filter(({ cast, material }) => cast && loaded(material));
  const sprites = [];
  for (let at = 0; at < spriteBatches.length; at += 5) {
    const [image, first, count, , cast] = spriteBatches.subarray(at, at + 5);
    if (cast && textures[image]?.tex) sprites.push({ texture: textures[image].tex, first, count });
  }
  const { map, full } = shadow;
  // Không có nhà nào trong vùng thì bản đồ `still` trống, đổi chiều sâu của nó không phải vẽ lại gì.
  if (map.empty && !full.fresh) gfxFitDepth(map, movers, sprites, spriteVerts);
  if (movers.length > 0 || sprites.length > 0) gfxCastMoving(map, movers, sprites, gfxSpriteSide(map.axes.forward, view.right));
  return map;
}

/// Bản đồ nhà cửa đang có còn dùng được không.
function gfxStillGood(casters, size, sun) {
  const { shadow } = gfxState;
  const { map } = shadow;
  if (!map || map.size !== size || map.radius !== shadow.radius || map.count !== casters.length) return false;
  if (!casters.every((group) => group.stamp === shadow.stamp)) return false;
  if (Math.hypot(...sun.map((value, k) => value - map.axes.forward[k])) > GFX_SHADOW_TURN) return false;
  const { right, up, forward } = map.axes;
  const spare = shadow.radius * GFX_SHADOW_SPARE;
  if (Math.abs(gfxDot(shadow.center, right) - map.x) > spare || Math.abs(gfxDot(shadow.center, up) - map.y) > spare) return false;
  return map.empty || gfxDot(shadow.center, forward) + shadow.radius <= map.far;
}

/// Bản đồ trống: chiều sâu theo vùng bóng và những vật động sắp vẽ.
function gfxFitDepth(map, movers, sprites, spriteVerts) {
  const { center, radius } = gfxState.shadow;
  const { forward } = map.axes;
  const middle = gfxDot(center, forward);
  let near = middle - radius;
  let far = middle + radius;
  const cover = (depth, reach) => {
    near = Math.min(near, depth - reach);
    far = Math.max(far, depth + reach);
  };
  for (const { mesh, data, count } of movers) cover(...gfxSpan(gfxGroupBounds(mesh.bounds, data.subarray(0, count * 16)), forward));
  const floats = new Float32Array(spriteVerts.buffer, spriteVerts.byteOffset, spriteVerts.length);
  for (const { first, count } of sprites) {
    for (let at = first * 40; at < (first + count) * 40; at += 10) {
      if (floats[at + 9] > 1.5) cover(gfxDot(floats.subarray(at, at + 3), forward), Math.hypot(floats[at + 3], floats[at + 4]));
    }
  }
  const margin = (far - near) * 0.01 + 1e-3;
  map.near = near - margin;
  map.far = far + margin;
}

/// Trục ngang của tấm sprite khi đổ bóng: vuông góc với hướng nắng trên mặt đất, cùng phía với bên phải của camera để hình không bị lật.
function gfxSpriteSide(sun, right) {
  if (Math.hypot(sun[0], sun[2]) < 0.02) return right; // nắng gần thẳng đứng: không có hướng nào trên mặt đất
  const side = gfxNormalize([sun[2], 0, -sun[0]]);
  return gfxDot(side, right) >= 0 ? side : side.map((value) => -value);
}

/// Gắn bản đồ `store` làm đích vẽ, dựng lại nếu khác cỡ.
function gfxShadowTarget(store, size) {
  store.frame ??= gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, store.frame);
  if (store.size === size) return;
  gl.activeTexture(gl.TEXTURE2);
  if (store.texture) gl.deleteTexture(store.texture);
  store.texture = gfxDepthTexture(size);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, store.texture, 0);
  gl.drawBuffers([gl.NONE]);
  gl.readBuffer(gl.NONE);
  globalThis.__flowGfxStats.shadow_bytes += (size * size - store.size * store.size) * 4;
  store.size = size;
}

/// Chạy `draw(pass)` với đích vẽ là bản đồ bóng, rồi trả lại khung hình của trang.
function gfxCasting(size, draw) {
  const { shadow } = gfxState;
  if (!shadow.cast) {
    shadow.cast = gfxProgram(GFX_CAST_VERTEX, gfxCastFragment(false));
    shadow.castMask = gfxProgram(GFX_CAST_VERTEX, gfxCastFragment(true));
    shadow.castSprite = gfxProgram(GFX_CAST_SPRITE_VERTEX, gfxCastFragment(true));
  }
  const viewport = gl.getParameter(gl.VIEWPORT);
  gl.viewport(0, 0, size, size);
  gl.enable(gl.POLYGON_OFFSET_FILL);
  gl.polygonOffset(1, 4);
  draw({ program: null, bound: [null, null], cull: null, mirrored: null });
  gl.disable(gl.POLYGON_OFFSET_FILL);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.viewport(...viewport);
}

function gfxCastUse(pass, program, matrix) {
  if (pass.program === program) return;
  pass.program = program;
  gl.useProgram(program.handle);
  gl.uniformMatrix4fv(program.at.u_matrix, false, matrix);
}

function gfxCastPaint(pass, material, matrix) {
  const mask = material.alpha === GFX_MASK;
  const program = mask ? gfxState.shadow.castMask : gfxState.shadow.cast;
  gfxCastUse(pass, program, matrix);
  if (mask) {
    gfxBindTexture(pass, 0, gfxResolve(material.texture, gfxState.white));
    gl.uniform2f(program.at.u_uv, material.u, material.v);
    gl.uniform1f(program.at.u_opacity, material.color[3]);
    gl.uniform1f(program.at.u_cutoff, material.cutoff);
  }
  gfxCull(pass, !material.doubleSided);
}

const gfxMaskLast = (a, b) => a.material.alpha - b.material.alpha;

/// Ma trận từ thế giới tới bản đồ bóng, lúc vẽ độ sâu.
function gfxCastMatrix({ axes, half, x, y, near, far }) {
  const matrix = new Float32Array(16);
  const rows = [[axes.right, 1 / half, -x / half], [axes.up, 1 / half, -y / half], [axes.forward, 2 / (far - near), -(far + near) / (far - near)]];
  rows.forEach(([axis, scale, move], row) => {
    for (let column = 0; column < 3; column += 1) matrix[column * 4 + row] = axis[column] * scale;
    matrix[12 + row] = move;
  });
  matrix[15] = 1;
  return matrix;
}

function gfxCastShadows(casters, size, sun) {
  const { shadow } = gfxState;
  shadow.full.fresh = false;
  shadow.stamp += 1;
  for (const group of casters) group.stamp = shadow.stamp;

  const axes = gfxSunAxes(sun);
  const half = shadow.radius * (1 + GFX_SHADOW_SPARE);
  const texel = (2 * half) / size;
  // Tâm nằm đúng lưới điểm ảnh của bản đồ: đi tới đâu thì mép bóng vẫn rơi vào cùng chỗ, không rung.
  const x = Math.round(gfxDot(shadow.center, axes.right) / texel) * texel;
  const y = Math.round(gfxDot(shadow.center, axes.up) / texel) * texel;
  // Lọc theo khung nhìn của mặt trời, không theo camera. Nhà ở phía mặt trời dù xa mấy vẫn đổ bóng vào vùng này, nên chiều sâu ôm hết.
  // Phía xa ôm thêm cả vùng bóng: nhân vật đứng khuất hẳn sau mọi nhà vẫn phải nằm trong bản đồ.
  let near = Infinity;
  let far = gfxDot(shadow.center, axes.forward) + half;
  const inside = casters.filter(({ bounds }) => {
    const [across, wide] = gfxSpan(bounds, axes.right);
    const [along, tall] = gfxSpan(bounds, axes.up);
    if (Math.abs(across - x) > half + wide || Math.abs(along - y) > half + tall) return false;
    const [depth, reach] = gfxSpan(bounds, axes.forward);
    near = Math.min(near, depth - reach);
    far = Math.max(far, depth + reach);
    return true;
  });
  const empty = inside.length === 0;
  if (empty) near = far - 2 * half;
  const margin = (far - near) * 0.01 + 1e-3;
  near -= margin;
  far += margin;

  const map = { size, radius: shadow.radius, count: casters.length, empty, axes, x, y, near, far, half, texel };
  const matrix = gfxCastMatrix(map);
  gfxShadowTarget(shadow.still, size);
  gfxCasting(size, (pass) => {
    gl.clear(gl.DEPTH_BUFFER_BIT);
    for (const { mesh, material, runs } of inside.sort(gfxMaskLast)) {
      gfxCastPaint(pass, material, matrix);
      for (const run of runs) gfxDrawRun(pass, mesh, run.vao, run.mirrored, run.count);
    }
  });
  globalThis.__flowGfxStats.shadow_passes += 1;
  return map;
}

/// Vẽ thêm vật động và sprite vào bản đồ đủ; lần đầu trong khung thì chép bản đồ nhà cửa sang trước.
function gfxCastMoving(map, movers, sprites, side) {
  const { still, full } = gfxState.shadow;
  const { size } = map;
  gfxShadowTarget(full, size);
  if (!full.fresh) {
    full.fresh = true;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, still.frame);
    // Cùng cỡ, cùng định dạng, chép cả tấm: Direct3D 11 chỉ nhận kiểu chép độ sâu này.
    gl.blitFramebuffer(0, 0, size, size, 0, 0, size, size, gl.DEPTH_BUFFER_BIT, gl.NEAREST);
    globalThis.__flowGfxStats.shadow_copies += 1;
  }
  const matrix = gfxCastMatrix(map);
  gfxCasting(size, (pass) => {
    for (const { mesh, material, mirrored, first, count } of [...movers].sort(gfxMaskLast)) {
      gfxCastPaint(pass, material, matrix);
      gfxDrawMoving(pass, mesh, mirrored, first, count);
    }
    if (sprites.length === 0) return;
    const { castSprite } = gfxState.shadow;
    gfxCastUse(pass, castSprite, matrix);
    gl.uniform3fv(castSprite.at.u_side, side);
    gl.uniform1f(castSprite.at.u_opacity, 1);
    gl.uniform1f(castSprite.at.u_cutoff, 0.5);
    gfxCull(pass, false);
    for (const { texture, first, count } of sprites) {
      gfxBindTexture(pass, 0, texture);
      gfxDrawQuads(first, count);
    }
  });
}

/// Uniform của bóng cho một chương trình. Ma trận tính từ tâm **hiện tại** (số nhỏ, f32 đủ chính xác) tới toạ độ 0..1 của bản đồ.
function gfxShadowUniforms(pass, at) {
  const { shadow } = gfxState;
  const { map } = pass;
  gl.uniform1f(at.u_shadow, map ? shadow.strength : 0);
  if (!map) return;
  const { axes, x, y, near, far, half } = map;
  const matrix = new Float32Array(16);
  const rows = [[axes.right, 2 * half, x - half], [axes.up, 2 * half, y - half], [axes.forward, far - near, near]];
  rows.forEach(([axis, length, start], row) => {
    for (let column = 0; column < 3; column += 1) matrix[column * 4 + row] = axis[column] / length;
    matrix[12 + row] = (gfxDot(shadow.center, axis) - start) / length;
  });
  matrix[15] = 1;
  gl.uniformMatrix4fv(at.u_shadowMatrix, false, matrix);
  gl.uniform3fv(at.u_shadowCenter, shadow.center);
  gl.uniform3f(at.u_shadowSize, shadow.radius, 1 / map.size, map.texel);
}

/// Uniform chung của một lần `flush`, đặt khi chương trình được dùng lần đầu trong lần đó.
function gfxUse(pass, program) {
  if (pass.program === program) return;
  pass.program = program;
  pass.material = null;
  gl.useProgram(program.handle);
  if (pass.prepared.has(program)) return;
  pass.prepared.add(program);
  const { view } = pass;
  const { at } = program;
  const { fog, light } = gfxState;
  gl.uniformMatrix4fv(at.u_matrix, false, view.matrix);
  gl.uniform3fv(at.u_eye, view.eye);
  gl.uniform3fv(at.u_forward, view.forward);
  gl.uniform3fv(at.u_fogColor, fog.color);
  gl.uniform2f(at.u_fog, fog.near, fog.far > 0 ? 1 / (fog.far - fog.near) : 0);
  gfxShadowUniforms(pass, at);
  if (program === gfxState.sprite) {
    gl.uniform3fv(at.u_right, view.right);
    gl.uniform3fv(at.u_up, view.up);
    gl.uniform2f(at.u_range, view.near, view.far);
  } else {
    gl.uniform3fv(at.u_light, gfxNormalize(light.direction).map((value) => -value));
    gl.uniform1f(at.u_baked, light.baked);
  }
}

function gfxBindTexture(pass, slot, texture) {
  if (pass.bound[slot] === texture) return;
  pass.bound[slot] = texture;
  gl.activeTexture(gl.TEXTURE0 + slot);
  gl.bindTexture(gl.TEXTURE_2D, texture);
}

function gfxCull(pass, on) {
  if (pass.cull === on) return;
  pass.cull = on;
  if (on) gl.enable(gl.CULL_FACE);
  else gl.disable(gl.CULL_FACE);
}

/// Cộng dồn (`add`) hay trộn thường; alpha của canvas luôn giữ nguyên là 1 để cảnh không lộ nền trang.
function gfxBlend(pass, add) {
  if (pass.add === add) return;
  pass.add = add;
  if (add) gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE, gl.ZERO, gl.ONE);
  else gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
}

/// Đặt mọi trạng thái của vật liệu; `false` = texture của nó chưa tải xong.
function gfxPaint(pass, material) {
  if (pass.material === material) return true;
  const texture = gfxResolve(material.texture, gfxState.white);
  const lightmap = gfxResolve(material.lightmap, gfxState.unlit);
  if (!texture || !lightmap) return false;
  const program = material.alpha === GFX_MASK ? gfxState.mask : gfxState.mesh;
  gfxUse(pass, program);
  const { at } = program;
  gfxBindTexture(pass, 0, texture);
  gfxBindTexture(pass, 1, lightmap);
  gfxCull(pass, !material.doubleSided);
  const add = material.alpha === GFX_ADD;
  if (material.alpha >= GFX_BLEND) gfxBlend(pass, add);
  // Vật cộng sáng tan vào sương thì tắt dần, không cộng thêm màu sương.
  gl.uniform3fv(at.u_fogColor, add ? [0, 0, 0] : gfxState.fog.color);
  gl.uniform1f(at.u_shadow, pass.map && !add ? gfxState.shadow.strength : 0); // lửa, hào quang tự sáng: không nhận bóng
  gl.uniform4fv(at.u_color, material.color);
  gl.uniform3fv(at.u_diffuse, material.lit ? gfxState.light.diffuse : [0, 0, 0]);
  gl.uniform3fv(at.u_ambient, material.lit ? gfxState.light.ambient : [1, 1, 1]);
  gl.uniform2f(at.u_uv, material.u, material.v);
  gl.uniform1f(at.u_solid, material.alpha < GFX_BLEND ? 1 : 0);
  if (at.u_cutoff) gl.uniform1f(at.u_cutoff, material.cutoff);
  pass.material = material;
  return true;
}

function gfxDrawRun(pass, mesh, vao, mirrored, count) {
  if (pass.mirrored !== mirrored) {
    pass.mirrored = mirrored;
    gl.frontFace(mirrored ? gl.CW : gl.CCW);
  }
  gl.bindVertexArray(vao);
  gl.drawElementsInstanced(gl.TRIANGLES, mesh.count, gl.UNSIGNED_INT, 0, count);
  const stats = globalThis.__flowGfxStats;
  stats.draw_calls += 1;
  stats.instances += count;
  stats.triangles += (mesh.count / 3) * count;
}

/// Vẽ `count` ma trận trong buffer chung, bắt đầu từ `first`.
function gfxDrawMoving(pass, mesh, mirrored, first, count) {
  gl.bindVertexArray(mesh.vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, gfxState.stream.buffer);
  gfxModelAttributes(first);
  gfxDrawRun(pass, mesh, mesh.vao, mirrored, count);
}

function gfxDrawGroup(pass, group) {
  if (!gfxVisible(pass.planes, group.bounds) || !gfxPaint(pass, group.material)) return;
  for (const run of group.runs) gfxDrawRun(pass, group.mesh, run.vao, run.mirrored, run.count);
}

/// Buffer đủ `bytes`; chỉ cấp lại khi thiếu.
function gfxGrow(target, store, bytes) {
  gl.bindBuffer(target, store.buffer);
  if (store.bytes >= bytes) return;
  store.bytes = Math.max(bytes, store.bytes * 2);
  gl.bufferData(target, store.bytes, gl.DYNAMIC_DRAW);
}

/// Đưa ma trận của mọi vật động lên một buffer; trả danh sách ngăn có vật.
function gfxUploadMoving() {
  const { buckets, ordered, stream } = gfxState;
  const used = [];
  let total = ordered.count;
  for (const bucket of buckets.values()) {
    if (bucket.count === 0) continue;
    bucket.first = total;
    total += bucket.count;
    used.push(bucket);
  }
  if (total === 0) return used;
  gfxGrow(gl.ARRAY_BUFFER, stream, total * 64);
  if (ordered.count > 0) gl.bufferSubData(gl.ARRAY_BUFFER, 0, ordered.data, 0, ordered.count * 16);
  for (const bucket of used) gl.bufferSubData(gl.ARRAY_BUFFER, bucket.first * 64, bucket.data, 0, bucket.count * 16);
  return used;
}

function gfxUploadSprites(verts) {
  const { sprites } = gfxState;
  if (verts.length === 0) return;
  const quads = verts.length / 40;
  gfxGrow(gl.ARRAY_BUFFER, sprites, verts.byteLength);
  gl.bufferSubData(gl.ARRAY_BUFFER, 0, verts);
  if (sprites.quads >= quads) return;
  sprites.quads = Math.max(quads, sprites.quads * 2, 256);
  const index = new Uint32Array(sprites.quads * 6);
  for (let quad = 0; quad < sprites.quads; quad += 1) {
    for (let k = 0; k < 6; k += 1) index[quad * 6 + k] = quad * 4 + [0, 1, 2, 0, 2, 3][k];
  }
  gl.bindVertexArray(sprites.vao);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, index, gl.STATIC_DRAW);
  gl.bindVertexArray(null);
}

/// Vẽ `count` hình trong buffer sprite, bắt đầu từ `first`.
function gfxDrawQuads(first, count) {
  gl.bindVertexArray(gfxState.sprites.vao);
  gl.drawElements(gl.TRIANGLES, count * 6, gl.UNSIGNED_INT, first * 24);
  globalThis.__flowGfxStats.draw_calls += 1;
  globalThis.__flowGfxStats.triangles += count * 2;
}

function gfxDrawSprites(pass, imageId, first, count) {
  const record = textures[imageId];
  if (!record || !record.tex) return;
  gfxUse(pass, gfxState.sprite);
  gfxBindTexture(pass, 0, record.tex);
  gfxCull(pass, false); // hình lật ngược hoặc `scale` âm vẫn hiện
  gfxBlend(pass, false);
  gfxDrawQuads(first, count);
}

/// Thứ tự vẽ vật đặc: đục lỗ sau, rồi gom theo thứ tốn công đổi nhất.
function gfxCompare(a, b) {
  const x = a.material;
  const y = b.material;
  return (
    x.alpha - y.alpha || x.doubleSided - y.doubleSided || (x.texture?.id ?? 0) - (y.texture?.id ?? 0) ||
    (x.lightmap?.id ?? 0) - (y.lightmap?.id ?? 0) || x.id - y.id || a.mesh.id - b.mesh.id
  );
}

function gfxFlushBody(spriteVerts, spriteBatches) {
  const { ordered, solidGroups } = gfxState;
  gfxEnsure();
  uploadAtlas(); // sprite có thể dùng ảnh vừa vào atlas
  const moving = gfxUploadMoving();
  if (moving.length === 0 && solidGroups.length === 0 && ordered.list.length === 0 && spriteBatches.length === 0) return;
  gfxUploadSprites(spriteVerts);

  const view = gfxView();
  const pass = {
    view, planes: gfxFrustum(view.matrix), prepared: new Set(), program: null, material: null,
    bound: [null, null], cull: null, add: null, mirrored: null, map: null,
  };
  // Phần lưới không có thì lấy hằng: pháp tuyến hướng lên, uv 0, màu trắng.
  gl.vertexAttrib3f(1, 0, 1, 0);
  gl.vertexAttrib2f(2, 0, 0);
  gl.vertexAttrib2f(3, 0, 0);
  gl.vertexAttrib4f(4, 1, 1, 1, 1);
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.BLEND);
  const { shadow } = gfxState;
  pass.map = gfxShadowMap(view, moving, spriteVerts, spriteBatches);
  const maps = pass.map ? [shadow.full.fresh ? shadow.full.texture : shadow.still.texture, shadow.still.texture] : [shadow.blank, shadow.blank];
  maps.forEach((texture, index) => {
    gl.activeTexture(gl.TEXTURE2 + index); // 2: lưới, 3: sprite
    gl.bindTexture(gl.TEXTURE_2D, texture);
  });

  for (const item of [...moving, ...solidGroups].sort(gfxCompare)) {
    if (item.runs) gfxDrawGroup(pass, item);
    else if (gfxPaint(pass, item.material)) gfxDrawMoving(pass, item.mesh, item.mirrored, item.first, item.count);
  }

  gl.enable(gl.BLEND);
  gl.depthMask(false);
  let sprite = 0;
  // Sprite ghi khi đã có `limit` lời gọi vật trong suốt trở xuống thì nằm trước lời gọi thứ `limit`.
  const spritesUpTo = (limit) => {
    const from = sprite;
    for (; sprite < spriteBatches.length && spriteBatches[sprite + 3] <= limit; sprite += 5) {
      gfxDrawSprites(pass, spriteBatches[sprite], spriteBatches[sprite + 1], spriteBatches[sprite + 2]);
    }
    return sprite > from;
  };
  for (let index = 0; index < ordered.list.length; index += 1) {
    const item = ordered.list[index];
    spritesUpTo(item.call);
    if (item.group) {
      gfxDrawGroup(pass, item.group);
      continue;
    }
    let { count } = item;
    // Các lời gọi liền nhau cùng lưới, cùng vật liệu, không có sprite chen giữa: một draw call.
    for (; index + 1 < ordered.list.length; index += 1) {
      const next = ordered.list[index + 1];
      const joins = next.mesh === item.mesh && next.material === item.material && next.mirrored === item.mirrored;
      if (!joins || (sprite < spriteBatches.length && spriteBatches[sprite + 3] <= next.call)) break;
      count += next.count;
    }
    if (gfxPaint(pass, item.material)) gfxDrawMoving(pass, item.mesh, item.mirrored, item.first, count);
  }
  spritesUpTo(Infinity);

  // Trả lại trạng thái cho lớp 2D (`__flowWebFlush` vẽ cuối khung, dùng VAO mặc định và không xét chiều sâu).
  gl.bindVertexArray(null);
  gl.disable(gl.DEPTH_TEST);
  gl.disable(gl.CULL_FACE);
  gl.frontFace(gl.CCW);
  gl.depthMask(true);
  gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
  gl.activeTexture(gl.TEXTURE0);
}
