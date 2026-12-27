#!/bin/bash
# Giao một việc SỬA FILE cho opencode (DeepSeek V4.1 Flash) trong một worktree riêng.
# Dùng: run.sh <worktree> <file-prompt.md> <file-log.json>
# Model mặc định: opencode-go/deepseek-v4.1-flash (gói Go). Hết quota/số dư → tự chạy lại bằng model free
# opencode/deepseek-v4.1-flash-free (và ngược lại nếu free hết mà mặc định là free). Đổi bằng OPENCODE_MODEL /
# OPENCODE_FALLBACK. Chạy qua Git Bash, không qua WSL (`bash` trần trên PowerShell là WSL).
#
# Vì sao có vòng canh: khi hết quota, `--format json` KHÔNG phát sự kiện lỗi mà opencode âm thầm thử lại tới hết
# timeout (đo 2026-12-21: "Free usage limit reached" chỉ hiện ở stderr/log, treo 40 s+ không dừng). Nên ta bật
# `--print-logs --log-level ERROR` vào <log>.err, canh thấy dấu hiệu hết quota là dừng ngay; không có tiến triển
# trong OPENCODE_IDLE giây (mặc định 300) cũng dừng.
set -u
WT=$1; PROMPT=$2; LOG=$3
MODEL="${OPENCODE_MODEL:-opencode-go/deepseek-v4.1-flash}"
FALLBACK="${OPENCODE_FALLBACK:-opencode/deepseek-v4.1-flash-free}"
IDLE="${OPENCODE_IDLE:-300}"
QUOTA_RE='usage limit|balance is empty|statusCode.?:?.?(402|429)|insufficient|quota|rate limit|billed from your balance'
# Bớt ~10k token đầu vào mỗi lượt: không nạp 79 skill của Claude/plugin ngoài vào system prompt, không đọc
# ~/.claude/CLAUDE.md (đo 2026-12-21: 18 356 → 7 965 token vào cho prompt "Reply OK"; thời gian không đổi rõ rệt).
export OPENCODE_DISABLE_EXTERNAL_SKILLS=1 OPENCODE_DISABLE_CLAUDE_CODE=1
# `$APPDATA` có thể ở dạng Windows (`C:\Users\...`): ghép thẳng vào PATH làm shim npm mất ổ đĩa (đo 2026-12-22).
export PATH="/usr/bin:/mingw64/bin:$(cygpath -u "$APPDATA")/npm:$HOME/.cargo/bin:/c/Program Files/nodejs:$PATH"
cd "$WT" || exit 2

run() {  # $1 = model, $2 = log ; in "quota" nếu dừng vì hết quota, "idle" nếu đứng im, "done" nếu tự kết thúc
  : > "$2"; : > "$2.err"
  # `< /dev/null`: stdin còn mở (chạy từ công cụ/pipe) thì opencode đứng chờ input.
  # Model nhỏ (đặt tên phiên) mặc định là `opencode/gpt-5.4-nano`, tính theo số dư API: số dư trống thì nó báo 402
  # ở stderr dù model chính chạy tốt (đo 2026-12-21, làm S5 bị dừng oan). Trỏ model nhỏ về chính model đang chạy.
  OPENCODE_CONFIG_CONTENT="{\"small_model\":\"$1\"}" \
  timeout 1200 opencode run "$(cat "$PROMPT")" -m "$1" --format json --pure --auto \
      --print-logs --log-level ERROR < /dev/null > "$2" 2> "$2.err" &
  local pid=$! last=-1 stale=0 size
  while kill -0 "$pid" 2>/dev/null; do
    sleep 1
    # Chỉ xét stderr, bỏ dòng của model nhỏ (`small=true`): lỗi đặt tên phiên không phải hết quota của model chính.
    if grep -Ei "$QUOTA_RE" "$2.err" | grep -vq 'small=true'; then
      taskkill //PID "$pid" //F //T >/dev/null 2>&1; kill "$pid" 2>/dev/null; echo quota; return
    fi
    size=$(( $(stat -c %s "$2") + $(stat -c %s "$2.err") ))
    if [ "$size" = "$last" ]; then stale=$((stale+1)); else stale=0; last=$size; fi
    if [ "$stale" -ge "$IDLE" ]; then
      taskkill //PID "$pid" //F //T >/dev/null 2>&1; kill "$pid" 2>/dev/null; echo idle; return
    fi
  done
  wait "$pid" 2>/dev/null
  # Log rỗng = opencode không chạy được (sai PATH, crash lúc khởi động), không phải "xong".
  if [ ! -s "$2" ]; then echo fail; return; fi
  echo done
}

state=$(run "$MODEL" "$LOG"); echo "opencode[$MODEL] → $state"
if [ "$state" != done ] && [ "$MODEL" != "$FALLBACK" ]; then
  case "$state" in quota) why="hết quota/số dư" ;; idle) why="đứng im ${IDLE}s" ;; *) why="không chạy được (log rỗng)" ;; esac
  echo "$why với $MODEL → chuyển sang $FALLBACK"
  mv "$LOG" "$LOG.$state.json"; mv "$LOG.err" "$LOG.$state.err"
  state=$(run "$FALLBACK" "$LOG"); echo "opencode[$FALLBACK] → $state"
fi
[ "$state" = done ]
