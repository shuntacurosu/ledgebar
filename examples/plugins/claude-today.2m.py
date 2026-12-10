#!/usr/bin/env python3
# <xbar.title>Claude Code Today</xbar.title>
# <xbar.desc>今日の Claude Code のトークン使用量を ~/.claude/projects のログから集計する</xbar.desc>

import json
from collections import Counter
from datetime import datetime, time
from pathlib import Path

ROOT = Path.home() / ".claude" / "projects"
start = datetime.combine(datetime.now().date(), time.min)
start_ts = start.timestamp()

seen = set()
kinds = Counter()
by_project = Counter()
by_model = Counter()
messages = 0

# サブエージェントのログもセッション配下に入るので再帰で拾う
for f in ROOT.rglob("*.jsonl"):
    if f.stat().st_mtime < start_ts:
        continue
    with open(f, encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if '"usage"' not in line:
                continue
            try:
                d = json.loads(line)
            except json.JSONDecodeError:
                continue
            msg = d.get("message") or {}
            u = msg.get("usage")
            ts = d.get("timestamp")
            if not u or not ts:
                continue
            if datetime.fromisoformat(ts.replace("Z", "+00:00")).astimezone().replace(tzinfo=None) < start:
                continue
            # ストリーミングで同じメッセージが複数行に出るので id で重複を除く
            key = (msg.get("id"), d.get("requestId"))
            if key in seen:
                continue
            seen.add(key)
            messages += 1
            part = {
                "Input": u.get("input_tokens", 0),
                "Output": u.get("output_tokens", 0),
                "Cache write": u.get("cache_creation_input_tokens", 0),
                "Cache read": u.get("cache_read_input_tokens", 0),
            }
            kinds.update(part)
            total = sum(part.values())
            by_project[Path(d.get("cwd") or "?").name] += total
            by_model[msg.get("model", "?")] += total


def fmt(n: int) -> str:
    for unit, div in (("B", 1e9), ("M", 1e6), ("K", 1e3)):
        if n >= div:
            return f"{n / div:.1f}{unit}"
    return str(n)


total = sum(kinds.values())
print(f"✳ {fmt(total)}")
print(f"✳ out {fmt(kinds['Output'])}")
print("---")
print(f"Today {start:%Y-%m-%d}  ·  {messages} responses")
print("---")
for k in ("Input", "Output", "Cache write", "Cache read"):
    print(f"{k}: {kinds[k]:,}")
print("---")
print("By project")
for name, n in by_project.most_common(8):
    print(f"--{name}  {fmt(n)}")
print("By model")
for name, n in by_model.most_common():
    print(f"--{name}  {fmt(n)}")
print("---")
print("Open Claude usage page | href=https://claude.ai/settings/usage")
