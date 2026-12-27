"""Cộng token của các log `agy -p --output-format stream-json` (hoặc `json`).

Dùng: python sum-tokens.py <log.jsonl>...
Mỗi log lấy `usage` của sự kiện `result` CUỐI (usage cộng dồn cả phiên, nên không cộng các result giữa chừng).
"""
import json
import sys

# Console Windows mặc định cp1252 không in được tiếng Việt.
sys.stdout.reconfigure(encoding="utf-8")

KEYS = ("input_tokens", "output_tokens", "thinking_tokens", "cache_read_tokens")


def last_usage(path):
    usage = None
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                e = json.loads(line)
            except ValueError:
                continue
            if e.get("event") == "result":
                usage = e["result"].get("usage")
            elif "usage" in e and "status" in e:  # --output-format json: một object
                usage = e["usage"]
    return usage


total = dict.fromkeys(KEYS, 0)
for path in sys.argv[1:]:
    u = last_usage(path)
    if u is None:
        print(f"{path}: không có sự kiện result")
        continue
    print(path + ": " + " ".join(f"{k}={u.get(k, 0)}" for k in KEYS))
    for k in KEYS:
        total[k] += u.get(k, 0)
print("TỔNG: " + " ".join(f"{k}={v}" for k, v in total.items()))
