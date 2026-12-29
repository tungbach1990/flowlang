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
const glyphs = new Map(); // "<char>|<size>" -> [u0,v0,u1,v1,advance,width]
const textures = [];      // id -> { tex, w, h, image, ready }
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
  atlasCtx.fillStyle = '#fff';
  atlasCtx.fillRect(0, 0, 1, 1);
  uploadAtlas();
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

function uploadAtlas() {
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

globalThis.__flowWebGlyph = (ch, size) => {
  const key = ch + '|' + size;
  const hit = glyphs.get(key);
  if (hit) return hit;
  const font = Math.round(size) + 'px system-ui, sans-serif';
  atlasCtx.font = font;
  const metrics = atlasCtx.measureText(String.fromCodePoint(ch));
  const advance = metrics.width;
  const width = Math.ceil(advance);
  const height = Math.ceil(size);
  if (width === 0 || ch === 32) {
    const blank = [0, 0, 0, 0, advance, 0];
    glyphs.set(key, blank);
    return blank;
  }
  let slot = atlasAlloc(width, height);
  if (!slot) {
    // Atlas đầy: xoá và bắt đầu lại. Hiếm; chấp nhận vẽ lại glyph đã dùng.
    atlasCtx.clearRect(0, 0, ATLAS_SIZE, ATLAS_SIZE);
    atlasX = 2;
    atlasY = 0;
    atlasRow = 0;
    glyphs.clear();
    slot = atlasAlloc(width, height);
  }
  if (!slot) {
    const blank = [0, 0, 0, 0, advance, 0];
    glyphs.set(key, blank);
    return blank;
  }
  atlasCtx.fillStyle = '#fff';
  atlasCtx.textBaseline = 'top';
  atlasCtx.fillText(String.fromCodePoint(ch), slot.x, slot.y);
  const rect = [
    slot.x / ATLAS_SIZE,
    slot.y / ATLAS_SIZE,
    (slot.x + width) / ATLAS_SIZE,
    (slot.y + height) / ATLAS_SIZE,
    advance,
    width,
  ];
  glyphs.set(key, rect);
  uploadAtlas();
  return rect;
};

globalThis.__flowWebImage = (path) => {
  const id = textures.length < 2 ? 2 : textures.length;
  const record = { tex: 0, u0: 0, v0: 0, u1: 0, v1: 0, w: 0, h: 0, ready: false, own: false };
  textures[id] = record;
  const image = new Image();
  image.onload = () => {
    record.w = image.naturalWidth;
    record.h = image.naturalHeight;
    // Ảnh vào **cùng atlas** với chữ ⇒ sprite và chữ chung một draw call.
    // Ảnh quá lớn thì tự có texture riêng (mất 1 draw call, đổi lại không phải thu nhỏ).
    const slot = atlasAlloc(record.w, record.h);
    if (slot) {
      atlasCtx.drawImage(image, slot.x, slot.y);
      record.tex = 0;
      record.u0 = slot.x / ATLAS_SIZE;
      record.v0 = slot.y / ATLAS_SIZE;
      record.u1 = (slot.x + record.w) / ATLAS_SIZE;
      record.v1 = (slot.y + record.h) / ATLAS_SIZE;
      uploadAtlas();
    } else {
      record.tex = makeTexture(record.w, record.h, image, true);
      record.u0 = 0;
      record.v0 = 0;
      record.u1 = 1;
      record.v1 = 1;
      record.own = true;
    }
    record.ready = true;
  };
  image.onerror = () => console.error('flow: không nạp được ảnh ' + path);
  image.src = path;
  return id;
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

// ---------------------------------------------------------------- file chữ (web.file_*)
const files = new Map();
let nextFile = 1;
const MAX_TEXT_FILE = 64 * 1024 * 1024;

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

async function loadText(url) {
  let response;
  try {
    // Quyền xét trên URL này, nên không được đi tiếp sang URL khác.
    response = await fetch(url, { redirect: 'error' });
  } catch (error) {
    const reason = 'không tải được (mất mạng, bị chuyển hướng, hoặc máy chủ không cho trang này đọc)';
    throw Object.assign(new Error(reason), { offline: true });
  }
  if (!response.ok) throw new Error(`máy chủ trả ${response.status}`);
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let text = '';
  let size = 0;
  if (response.body) {
    const reader = response.body.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > MAX_TEXT_FILE) {
        await reader.cancel();
        throw new Error('file lớn hơn 64 MiB');
      }
      text += decodeText(decoder, value, true);
    }
  }
  return text + decodeText(decoder, undefined, false);
}

function decodeText(decoder, chunk, stream) {
  try {
    return decoder.decode(chunk, { stream });
  } catch (error) {
    throw new Error('file không phải chữ UTF-8');
  }
}

globalThis.__flowWebFileOpen = (url) => {
  const id = nextFile;
  nextFile += 1;
  const record = { state: 'loading', text: '' };
  files.set(id, record);
  loadText(url).then(
    (text) => Object.assign(record, { state: 'ready', text }),
    (error) => Object.assign(record, { state: error.offline ? 'offline' : 'failed', text: error.message }),
  );
  return id;
};

/// `[trạng thái, chữ hoặc lý do]`; đọc xong thì quên, để file lớn không nằm lại trong bộ nhớ.
globalThis.__flowWebFileText = (id) => {
  const record = files.get(id);
  if (!record) return ['unknown', ''];
  if (record.state === 'ready') files.delete(id);
  return [record.state, record.text];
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

// ---------------------------------------------------------------- gfx: renderer 3D (P5B)
//
// Cùng kiến trúc với renderer 2D ở trên: Rust chỉ gọi vào đây, mọi thứ chạm WebGL nằm ở JS.
// Vẽ **instanced**: mỗi `gfx.draw` ghi một instance, `gfx.flush` phát **một** draw call.
// Mesh dựng sẵn: 0 = hộp đơn vị, 1 = mặt phẳng XZ.

const gfxState = {
  program: null,
  vao: null,
  instanceBuffer: null,
  meshes: {},
  materials: [],
  batches: new Map(), // mesh -> { data, count, capacity, buffer }
  camera: { eye: [0, 0, 5], target: [0, 0, 0], fov: Math.PI / 3 },
  light: [0.4, -0.7, -0.5],
};

function gfxMat4Identity() {
  return new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
}

function gfxMat4Mul(a, b) {
  const out = new Float32Array(16);
  for (let col = 0; col < 4; col += 1) {
    for (let row = 0; row < 4; row += 1) {
      let sum = 0;
      for (let k = 0; k < 4; k += 1) sum += a[k * 4 + row] * b[col * 4 + k];
      out[col * 4 + row] = sum;
    }
  }
  return out;
}

function gfxPerspective(fov, aspect, near, far) {
  const f = 1 / Math.tan(fov / 2);
  const out = new Float32Array(16);
  out[0] = f / aspect;
  out[5] = f;
  out[10] = (far + near) / (near - far);
  out[11] = -1;
  out[14] = (2 * far * near) / (near - far);
  return out;
}

function gfxLookAt(eye, target, up) {
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const norm = (v) => {
    const len = Math.hypot(v[0], v[1], v[2]) || 1;
    return [v[0] / len, v[1] / len, v[2] / len];
  };
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const z = norm(sub(eye, target));
  const x = norm(cross(up, z));
  const y = cross(z, x);
  return new Float32Array([
    x[0], y[0], z[0], 0,
    x[1], y[1], z[1], 0,
    x[2], y[2], z[2], 0,
    -x[0] * eye[0] - x[1] * eye[1] - x[2] * eye[2],
    -y[0] * eye[0] - y[1] * eye[1] - y[2] * eye[2],
    -z[0] * eye[0] - z[1] * eye[1] - z[2] * eye[2],
    1,
  ]);
}

function gfxCompile(vertexSource, fragmentSource) {
  const build = (type, source) => {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error('flow gfx: ' + gl.getShaderInfoLog(shader));
    }
    return shader;
  };
  const program = gl.createProgram();
  gl.attachShader(program, build(gl.VERTEX_SHADER, vertexSource));
  gl.attachShader(program, build(gl.FRAGMENT_SHADER, fragmentSource));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.error('flow gfx: ' + gl.getProgramInfoLog(program));
  }
  return program;
}

function gfxMeshData(kind) {
  // Hộp đơn vị (cạnh 1, tâm gốc): 36 đỉnh, mỗi đỉnh position + normal.
  const box = [];
  const faces = [
    { n: [0, 0, 1], v: [[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]] },
    { n: [0, 0, -1], v: [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]] },
    { n: [1, 0, 0], v: [[1, -1, 1], [1, -1, -1], [1, 1, -1], [1, 1, 1]] },
    { n: [-1, 0, 0], v: [[-1, -1, -1], [-1, -1, 1], [-1, 1, 1], [-1, 1, -1]] },
    { n: [0, 1, 0], v: [[-1, 1, 1], [1, 1, 1], [1, 1, -1], [-1, 1, -1]] },
    { n: [0, -1, 0], v: [[-1, -1, -1], [1, -1, -1], [1, -1, 1], [-1, -1, 1]] },
  ];
  for (const face of faces) {
    for (const index of [0, 1, 2, 0, 2, 3]) {
      const p = face.v[index].map((value) => value * 0.5);
      box.push(p[0], p[1], p[2], face.n[0], face.n[1], face.n[2]);
    }
  }
  if (kind === 1) {
    // Mặt phẳng XZ 10x10, pháp tuyến +Y.
    const plane = [];
    for (const index of [0, 1, 2, 0, 2, 3]) {
      const corners = [[-5, 0, -5], [5, 0, -5], [5, 0, 5], [-5, 0, 5]];
      const p = corners[index];
      plane.push(p[0], p[1], p[2], 0, 1, 0);
    }
    return new Float32Array(plane);
  }
  return new Float32Array(box);
}

function gfxEnsureProgram() {
  if (gfxState.program || !gl) return;
  gfxState.program = gfxCompile(
    `#version 300 es
     layout(location = 0) in vec3 position;
     layout(location = 1) in vec3 normal;
     layout(location = 2) in mat4 model;
     layout(location = 6) in vec3 color;
     uniform mat4 view;
     uniform mat4 projection;
     out vec3 vNormal;
     out vec3 vColor;
     void main() {
       vNormal = mat3(model) * normal;
       vColor = color;
       gl_Position = projection * view * model * vec4(position, 1.0);
     }`,
    `#version 300 es
     precision mediump float;
     in vec3 vNormal;
     in vec3 vColor;
     uniform vec3 lightDir;
     out vec4 outColor;
     void main() {
       float lambert = max(dot(normalize(vNormal), normalize(-lightDir)), 0.0);
       float ambient = 0.25;
       outColor = vec4(vColor * (ambient + 0.75 * lambert), 1.0);
     }`,
  );
  gfxState.vao = gl.createVertexArray();
  gfxState.instanceBuffer = gl.createBuffer();
}

function gfxMeshBuffer(kind) {
  if (gfxState.meshes[kind]) return gfxState.meshes[kind];
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, gfxMeshData(kind), gl.STATIC_DRAW);
  gfxState.meshes[kind] = buffer;
  return buffer;
}

globalThis.__flowGfxClear = (red, green, blue, alpha) => {
  if (!gl) return;
  gfxEnsureProgram();
  gl.clearColor(red, green, blue, alpha);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
};

globalThis.__flowGfxMesh = (kind) => kind;

globalThis.__flowGfxMaterial = (red, green, blue) => {
  gfxState.materials.push([red, green, blue]);
  return gfxState.materials.length - 1;
};

globalThis.__flowGfxCamera = (eyeX, eyeY, eyeZ, targetX, targetY, targetZ, fov) => {
  gfxState.camera = { eye: [eyeX, eyeY, eyeZ], target: [targetX, targetY, targetZ], fov };
};

globalThis.__flowGfxLight = (x, y, z) => {
  gfxState.light = [x, y, z];
};

// `gfx.draw` ghi **thẳng** vào buffer của mesh (19 float/instance: mat4 + màu) — không tạo object
// trung gian và không gộp lại mỗi khung. Đo được: 100k instance 32,5 → 36 FPS chỉ nhờ dùng lại
// Float32Array; bỏ luôn object/Map giúp phần còn lại (xem docs/perf.md).
const GFX_STRIDE = 19;

function gfxBatch(mesh) {
  let batch = gfxState.batches.get(mesh);
  if (!batch) {
    batch = { data: new Float32Array(GFX_STRIDE * 256), count: 0, capacity: 0, buffer: gl.createBuffer() };
    gfxState.batches.set(mesh, batch);
  }
  return batch;
}

globalThis.__flowGfxDraw = (mesh, material, m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, m10, m11, m12, m13, m14, m15) => {
  if (!gl) return;
  const batch = gfxBatch(mesh);
  const at = batch.count * GFX_STRIDE;
  if (at + GFX_STRIDE > batch.data.length) {
    const grown = new Float32Array(batch.data.length * 2);
    grown.set(batch.data.subarray(0, at));
    batch.data = grown;
  }
  const data = batch.data;
  data[at] = m0;
  data[at + 1] = m1;
  data[at + 2] = m2;
  data[at + 3] = m3;
  data[at + 4] = m4;
  data[at + 5] = m5;
  data[at + 6] = m6;
  data[at + 7] = m7;
  data[at + 8] = m8;
  data[at + 9] = m9;
  data[at + 10] = m10;
  data[at + 11] = m11;
  data[at + 12] = m12;
  data[at + 13] = m13;
  data[at + 14] = m14;
  data[at + 15] = m15;
  const color = gfxState.materials[material] ?? [0.8, 0.8, 0.8];
  data[at + 16] = color[0];
  data[at + 17] = color[1];
  data[at + 18] = color[2];
  batch.count += 1;
};

globalThis.__flowGfxStats = { flushes: 0, instances: 0, cpu_ms: 0, frame_ms: 0, frame_count: 0 };
globalThis.__flowGfxFlush = () => {
  // Đo **thời gian CPU** của một khung (dựng buffer + gọi GL + submit), không phải FPS: FPS bị chặn
  // bởi `requestAnimationFrame` (60) nên không nói được còn dư bao nhiêu. `cpu_ms` là số thật để so
  // sánh sau mỗi lần tối ưu (docs/perf.md mục "CPU mỗi khung").
  const cpuStart = performance.now();
  globalThis.__flowGfxStats.flushes += 1;
  try {
    gfxFlushBody();
  } finally {
    globalThis.__flowGfxStats.cpu_ms += performance.now() - cpuStart;
  }
};

function gfxFlushBody() {
  if (!gl || gfxState.batches.size === 0) {
    return;
  }
  gfxEnsureProgram();
  const program = gfxState.program;
  gl.useProgram(program);

  const camera = gfxState.camera;
  const aspect = canvas && canvas.clientHeight ? canvas.clientWidth / canvas.clientHeight : 16 / 9;
  const view = gfxLookAt(camera.eye, camera.target, [0, 1, 0]);
  const projection = gfxPerspective(camera.fov, aspect || 16 / 9, 0.1, 100);
  gl.uniformMatrix4fv(gl.getUniformLocation(program, 'view'), false, view);
  gl.uniformMatrix4fv(gl.getUniformLocation(program, 'projection'), false, projection);
  gl.uniform3fv(gl.getUniformLocation(program, 'lightDir'), gfxState.light);

  gl.enable(gl.DEPTH_TEST);
  gl.enable(gl.CULL_FACE);
  gl.bindVertexArray(gfxState.vao);
  for (const [mesh, batch] of gfxState.batches) {
    if (batch.count === 0) continue;
    globalThis.__flowGfxStats.instances += batch.count;
    const buffer = gfxMeshBuffer(mesh);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);

    const needed = batch.count * GFX_STRIDE;
    gl.bindBuffer(gl.ARRAY_BUFFER, batch.buffer);
    const viewData = batch.data.subarray(0, needed);
    if (batch.capacity < needed) {
      // Cấp đủ cho cả `data`, đúng bằng `capacity`: cấp thiếu thì `bufferSubData` khung sau bị từ chối.
      gl.bufferData(gl.ARRAY_BUFFER, batch.data, gl.DYNAMIC_DRAW);
      batch.capacity = batch.data.length;
    } else {
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, viewData);
    }
    for (let column = 0; column < 4; column += 1) {
      const location = 2 + column;
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(location, 4, gl.FLOAT, false, GFX_STRIDE * 4, column * 16);
      gl.vertexAttribDivisor(location, 1);
    }
    gl.enableVertexAttribArray(6);
    gl.vertexAttribPointer(6, 3, gl.FLOAT, false, GFX_STRIDE * 4, 64);
    gl.vertexAttribDivisor(6, 1);

    gl.drawArraysInstanced(gl.TRIANGLES, 0, 36, batch.count);
    batch.count = 0;
  }
  // Trả lại trạng thái cho lớp 2D (`__flowWebFlush` vẽ cuối khung, dùng VAO mặc định và không xét chiều sâu).
  gl.bindVertexArray(null);
  gl.disable(gl.DEPTH_TEST);
  gl.disable(gl.CULL_FACE);
};
// Ghi **N** instance trong một lời gọi: `flat` là 16 float mỗi instance (nối tiếp). Đây là API cần
// dùng khi vẽ hàng nghìn vật mỗi khung — chi phí wasm→JS cho mỗi `gfx.draw` là nghẽn thật (đo:
// 100k instance bằng `gfx.draw` chỉ 47 FPS, xem docs/perf.md).
globalThis.__flowGfxDrawBatch = (mesh, material, flat) => {
  if (!gl) return;
  const batch = gfxBatch(mesh);
  const count = Math.floor(flat.length / 16);
  const need = (batch.count + count) * GFX_STRIDE;
  while (need > batch.data.length) {
    const grown = new Float32Array(batch.data.length * 2);
    grown.set(batch.data);
    batch.data = grown;
  }
  const color = gfxState.materials[material] ?? [0.8, 0.8, 0.8];
  const data = batch.data;
  for (let index = 0; index < count; index += 1) {
    const at = (batch.count + index) * GFX_STRIDE;
    const from = index * 16;
    for (let k = 0; k < 16; k += 1) data[at + k] = flat[from + k];
    data[at + 16] = color[0];
    data[at + 17] = color[1];
    data[at + 18] = color[2];
  }
  batch.count += count;
};