"""Cộng token từ các log JSON của `opencode run --format json` (sự kiện step_finish).
Dùng: python tools/opencode/sum-tokens.py <log1.json> [<log2.json> ...]"""
import json, sys

sys.stdout.reconfigure(encoding="utf-8")

total = dict(input=0, output=0, reasoning=0, cache_read=0, cache_write=0, steps=0)
for path in sys.argv[1:]:
    part = dict.fromkeys(total, 0)
    for line in open(path, encoding="utf-8", errors="ignore"):
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("type") != "step_finish":
            continue
        t = event["part"]["tokens"]
        part["steps"] += 1
        part["input"] += t.get("input", 0)
        part["output"] += t.get("output", 0)
        part["reasoning"] += t.get("reasoning", 0)
        part["cache_read"] += t.get("cache", {}).get("read", 0)
        part["cache_write"] += t.get("cache", {}).get("write", 0)
    print(path, part)
    for k in total:
        total[k] += part[k]
print("TỔNG", total)
