// Sinh bởi `flow build --target web`. Không sửa tay.
globalThis.__flowWorker = true; // để wasm không chạy lại main() trong worker
import init, { __flow_worker_run, __flow_last_panic } from './pkg/__BIN__.js';

let ready = null;

self.onmessage = async (event) => {
  const data = event.data;
  if (data.module !== undefined) {
    // Module đã biên dịch ở main thread: worker không tải và biên dịch lại.
    ready = init({ module_or_path: data.module });
    return;
  }
  if (!ready) ready = init();
  const exports = await ready;
  if (data.stat) {
    self.postMessage({ stat: { memory: exports.memory.buffer.byteLength } });
    return;
  }

  // Mỗi item một lần gọi wasm để **giữ được kết quả của các item trước khi trap**.
  const bufs = [];
  let failed = -1;
  for (let i = 0; i < data.bufs.length; i += 1) {
    try {
      bufs.push(__flow_worker_run(data.name, new Uint8Array(data.bufs[i])));
    } catch (error) {
      failed = i;
      break;
    }
  }

  let panic = '';
  if (failed >= 0) {
    // Panic hook của wasm giữ thông điệp Flow; trap thô chỉ có "unreachable".
    try {
      panic = __flow_last_panic();
    } catch (error) {
      panic = '';
    }
  }

  // Phần chưa chạy gửi trả nguyên buffer để main xếp lại hàng đợi, không mất item.
  const rest =
    failed < 0 ? null : { indices: data.indices.slice(failed + 1), bufs: data.bufs.slice(failed + 1) };
  const transfer = bufs.map((buf) => buf.buffer);
  if (rest) {
    for (const buf of rest.bufs) transfer.push(buf);
  }
  self.postMessage(
    { bufs, rest, mem: exports.memory.buffer.byteLength, panic },
    transfer,
  );
};
