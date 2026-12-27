#!/bin/bash
# Giao một việc SỬA FILE cho Antigravity CLI (`agy`, headless) trong một worktree riêng.
# Dùng: run.sh <worktree> <file-prompt.md> <log-prefix>
#   → <log-prefix>.jsonl (stream-json), <log-prefix>.err (stderr)
# Prompt gửi đi = preamble.md (cạnh script này) + nội dung <file-prompt.md>. AGY_NO_PREAMBLE=1 để bỏ preamble.
# Model mặc định: gemini-4-neon-medium (người dùng chốt 2026-12-25). Đổi bằng AGY_MODEL.
# Hết hạn mức Gemini → chạy lại bằng opencode (../opencode/run.sh, DeepSeek) với cùng prompt; AGY_NO_FALLBACK=1 để tắt.
# Chạy qua Git Bash, không qua WSL (`bash` trần trên PowerShell là WSL) và không qua PowerShell 5.1
# (không có `<`, làm mất dấu `"` trong JSON nội tuyến).
#
# Ràng buộc đặt bằng --settings (chỉ cho phiên này, không ghi vào ~/.gemini/antigravity-cli/settings.json):
#   - trustedWorkspaces = worktree;
#   - permissions.deny = mọi lệnh shell (đo 2026-12-22: `cargo --version` bị từ chối "matches a user-configured
#     deny rule") và mọi tool MCP `mcp(*)` (`regex:` chỉ hợp lệ cho `command`; MCP server cài trong ~/.gemini cần quyền "mcp"; headless không hỏi được nên phiên
#     kết thúc với response rỗng mà status vẫn SUCCESS — gặp 2026-12-22). agy vẫn đọc/sửa/tìm file bằng tool riêng.
set -u
# bash.exe gọi từ PowerShell (không `-l`) không có /usr/bin trong PATH: cat/sed/date/cygpath đều "command not found"
# (đo 2026-12-22).
export PATH="/usr/bin:/mingw64/bin:$PATH"
WT=$1; PROMPT=$2; LOG=$3
HERE=$(cd "$(dirname "$0")" && pwd)
AGY="${AGY_BIN:-$LOCALAPPDATA/agy/bin/agy.exe}"
MODEL="${AGY_MODEL:-gemini-4-neon-medium}"
TIMEOUT="${AGY_TIMEOUT:-20m}"
QUOTA_RE='quota|limit reached|rate limit|resource.?exhausted|429|usage limit|exceeded'
cd "$WT" || exit 2

body=$(cat "$PROMPT")
if [ "${AGY_NO_PREAMBLE:-0}" != 1 ] && [ -f "$HERE/preamble.md" ]; then
  body="$(cat "$HERE/preamble.md")

$body"
fi
wt_win=$(cygpath -w "$WT" | sed 's/\\/\\\\/g')
settings="{\"trustedWorkspaces\":[\"$wt_win\"],\"permissions\":{\"deny\":[\"command(regex:.*)\",\"mcp(*)\"]}}"

start=$(date +%s)
# `< /dev/null`: không để agy chờ stdin khi chạy từ công cụ/pipe.
"$AGY" -p "$body" --model "$MODEL" --mode accept-edits --sandbox \
  --output-format stream-json --print-timeout "$TIMEOUT" --settings "$settings" \
  < /dev/null > "$LOG.jsonl" 2> "$LOG.err"
rc=$?
secs=$(( $(date +%s) - start ))

# Tóm tắt từ sự kiện `result` cuối (status, usage); không có thì coi là lỗi.
summary=$(PYTHONIOENCODING=utf-8 python - "$LOG.jsonl" <<'EOF'
import json, sys
res = None
for line in open(sys.argv[1], encoding="utf-8-sig", errors="replace"):
    line = line.strip()
    if not line:
        continue
    try:
        e = json.loads(line)
    except ValueError:
        continue
    if e.get("event") == "result":
        res = e["result"]
if res is None:
    print("NORESULT")
else:
    u = res.get("usage", {})
    err = (res.get("error") or "").replace("\n", " ")[:300]
    status = res.get("status")
    denied = res.get("denied_actions") or []
    if status == "SUCCESS" and not (res.get("response") or "").strip():
        status = "EMPTY"  # agy dừng vì quyền bị từ chối, không phải xong việc
    print(f"{status} denied={[d.get('action') for d in denied]} in={u.get('input_tokens',0)} out={u.get('output_tokens',0)} "
          f"think={u.get('thinking_tokens',0)} cache={u.get('cache_read_tokens',0)} err={err}")
EOF
)
echo "agy[$MODEL] rc=$rc ${secs}s → $summary"

case "$summary" in
  SUCCESS*) exit 0 ;;
esac

if [ "${AGY_NO_FALLBACK:-0}" != 1 ] && { echo "$summary"; cat "$LOG.err"; } | grep -Eiq "$QUOTA_RE"; then
  echo "agy hết hạn mức → chạy lại bằng opencode ($HERE/../opencode/run.sh)"
  oc_prompt="$LOG.opencode-prompt.md"
  { [ -f "$HERE/../opencode/preamble.md" ] && cat "$HERE/../opencode/preamble.md" && echo; cat "$PROMPT"; } > "$oc_prompt"
  exec bash "$HERE/../opencode/run.sh" "$WT" "$oc_prompt" "$LOG.opencode.json"
fi
tail -5 "$LOG.err"
exit 1
