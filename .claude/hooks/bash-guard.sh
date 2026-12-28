#!/bin/sh
py=python3
python3 -c '' >/dev/null 2>&1 || py='py -3'
exec $py -c '
import json, re, shlex, sys
event = json.load(sys.stdin)
tool_input = event.get("tool_input", {})
cmd = tool_input.get("command", "")
background = tool_input.get("run_in_background") is True
wait = "Run the command with run_in_background: true and wait for its notification, or wait for a line with Monitor."

def deny(reason):
    sys.stderr.write(reason + "\n")
    sys.exit(2)

if not background and event.get("tool_name") != "Monitor":
    if re.search(r"\b(until|while)\b", cmd) and re.search(r"\bsleep\b", cmd):
        deny("Do not poll with a loop and sleep. " + wait)
    for seconds in re.findall(r"\bsleep\s+(\d+(?:\.\d+)?)", cmd):
        if float(seconds) >= 10:
            deny("Do not wait with sleep " + seconds + ". " + wait)

if re.search(r"CHECKS_DEBT_GROWTH=|--(add-)?label[= ]+[\"\x27]?debt-growth", cmd):
    deny("The debt-growth exception belongs to the owner. Remove the new debt instead.")

baseline = r"(?:\.lint-expectations|\.korsai-baseline\.json)(?![\w.-])"
quoted, single, bare = r"[^\"\n]", r"[^\x27\n]", r"[^\s;|&<>\"\x27]"

def outside(char):
    return r"(?!/(?:private/)?tmp/(?!" + char + r"*\.\.))" + char + "*" + baseline

target = (
    r"(?:\"" + outside(quoted) + r"(?=\")"
    r"|\x27" + outside(single) + r"(?=\x27)"
    r"|" + outside(bare) + r")"
)
gap = r"(?:\"[^\"\n]*\"|\x27[^\x27\n]*\x27|[^;|&\n\"\x27])*?"
writes = (
    r"(?:>>?[|&]?|\btee\b(?:[ \t]+(?:\"[^\"\n]*\"|\x27[^\x27\n]*\x27|[^\s;|&<>\"\x27])+)*?[ \t])[ \t]*" + target,
    r"\b(?:(?:sed|perl)\b" + gap + r"\s(?:-[A-Za-z]*i|--in-place)|truncate\b|rm\b|mv\b|git\b" + gap + r"\b(?:checkout|restore)\b)" + gap + r"[ \t=]" + target,
    r"\bcp\b" + gap + r"[ \t]" + target + r"[\"\x27]?(?:[ \t]+-[^\s;|&<>]*)*[ \t]*(?:(?<=[ \t])#[^\n]*|\d*>[^;|\n]*)?(?=$|[;|&\n)])",
)
python_write = r"write_text|write_bytes|\bopen\((?:[^()\n]|\([^()\n]*\))*[\"\x27](?:[wa][bt+]*|r[bt]?\+[bt]?)[\"\x27]"
joined = cmd.replace("\\\n", "")
if re.search(baseline, joined):
    python = re.search(r"\bpython|\bpy -3", joined) and re.search(python_write, joined)
    if python or any(re.search(write, joined) for write in writes):
        deny("The lint baselines belong to the owner. Remove the new debt; the xtask command lint-baseline records a lower debt.")

for part in re.split(r"&&|\|\||[;|&\n()]", cmd):
    try:
        words = shlex.split(part)
    except ValueError:
        words = part.split()
    while words and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*=.*", words[0]):
        words.pop(0)
    while words and words[0] in ("time", "nice", "env", "sh", "bash", "-c"):
        words.pop(0)
    if words and words[0] in ("sh", "bash"):
        continue
    if len(words) >= 2 and words[0] == "cargo":
        rest = [w for w in words[1:] if not w.startswith("+")]
        if rest and rest[0] in ("test", "t"):
            deny("Use cargo nextest run -p <crate> instead. This repository does not use the cargo test runner.")
'
