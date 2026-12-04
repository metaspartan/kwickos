#!/bin/bash
set -euo pipefail
REPO=${1:?owner/repo}; RUN=${2:?run id}; ATTEMPT=${3:-1}
gh api --paginate "repos/$REPO/actions/runs/$RUN/attempts/$ATTEMPT/jobs?per_page=100" \
  --jq '.jobs[] | [.name, (.conclusion // .status), (.started_at // ""), (.completed_at // "")] | @tsv' |
python3 -c '
import sys, datetime
def t(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00")) if s else None
rows = []
for line in sys.stdin:
    name, state, start, end = (line.rstrip("\n").split("\t") + ["", "", ""])[:4]
    s, e = t(start), t(end)
    if s is None:
        continue
    rows.append((s, e, name, state))
if not rows:
    sys.exit(0)
rows.sort()
first = rows[0][0]
last = max((e for s, e, n, c in rows if e), default=first)
fmt = lambda d: "%d:%02d" % divmod(int(d.total_seconds()) // 60, 60) if d is not None else "running"
print("## Job durations")
print()
print("| job | result | starts after (h:mm) | duration (h:mm) |")
print("| --- | --- | ---: | ---: |")
for s, e, name, state in sorted(rows, key=lambda r: -((r[1] or r[0]) - r[0]).total_seconds()):
    if state == "skipped" or (e is not None and (e - s).total_seconds() < 1 and state in ("success", "skipped")):
        continue
    print("| %s | %s | %s | %s |" % (name.replace("|", "/"), state, fmt(s - first), fmt(e - s if e else None)))
print()
print("Wall clock from the first job start to the last job end: %s (h:mm)" % fmt(last - first))
'
