#!/bin/sh
py=python3
python3 -c '' >/dev/null 2>&1 || py='py -3'
exec $py -c '
import json, re, sys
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

escape = "MCRS_WORKSPACE_CHECK=1"
assignment = r"[A-Za-z_][A-Za-z0-9_]*=.*"
heredoc = r"<<-?[ \t]*([\"\x27]?)(\w+)\1([^\n]*)\n(?:.*?\n)??[ \t]*\2(?![^\n])"
quoting = r"\\.|\"((?:\\.|[^\"\\])*)\"|\x27([^\x27]*)\x27|(?<!\S)#[^\n]*"
keywords = ("if", "then", "else", "elif", "do", "while", "until", "!", "{")
wrappers = {
    "time": (),
    "nice": ("-n", "--adjustment"),
    "env": ("-u", "-C"),
    "nohup": (),
    "command": (),
    "timeout": ("-s", "-k", "--signal", "--kill-after"),
}
shells = ("sh", "bash", "zsh")

def cargo_calls(text, inherited=()):
    quotes = []

    def hide(match):
        double, single = match.group(1), match.group(2)
        if double is not None:
            quotes.append(re.sub(r"\\([\"\\$`])", r"\1", double))
        elif single is not None:
            quotes.append(single)
        else:
            return "" if match.group(0).startswith("#") else match.group(0)
        return "\0%d\0" % (len(quotes) - 1)

    def show(word):
        return re.sub("\0(\\d+)\0", lambda match: quotes[int(match.group(1))], word)

    hidden = re.sub(quoting, hide, re.sub(heredoc, r"\3", text, flags=re.S))
    for part in re.split(r"&&|\|\||[;|&\n()]", hidden):
        words = [show(word) for word in part.split()]
        assigned = list(inherited)
        while words:
            name = words[0].rsplit("/", 1)[-1]
            if re.fullmatch(assignment, words[0]):
                assigned.append(words.pop(0))
            elif words[0] in keywords:
                words.pop(0)
            elif name in wrappers:
                words.pop(0)
                while words and words[0].startswith("-"):
                    if words.pop(0) in wrappers[name]:
                        del words[:1]
                if name == "timeout":
                    del words[:1]
            elif name in shells:
                words.pop(0)
                while words and words[0].startswith(("-", "+")):
                    option = words.pop(0)
                    if re.fullmatch(r"-[A-Za-z]*c", option):
                        yield from cargo_calls(" ".join(words[:1]), assigned)
                        words = []
                    elif option in ("-o", "+o"):
                        del words[:1]
                break
            else:
                break
        if len(words) < 2 or words[0].rsplit("/", 1)[-1] != "cargo":
            continue
        rest = words[1:]
        while rest and rest[0].startswith(("+", "-")):
            if rest.pop(0) in ("--color", "--config", "-C", "-Z"):
                del rest[:1]
        if rest:
            yield rest[0], rest[1:], assigned

for command, args, assigned in cargo_calls(joined):
    if command in ("test", "t"):
        deny("Use cargo nextest run -p <crate> instead. This repository does not use the cargo test runner.")
    if command not in ("check", "c", "clippy") or escape in assigned:
        continue
    if "--" in args:
        args = args[:args.index("--")]
    if any(arg in ("--help", "-h", "--version", "-V") for arg in args):
        continue
    whole = "--workspace" in args or "--all" in args
    scoped = any(re.match(r"-[qv]*p|--(?:package|manifest-path)(?:=|$)", arg) for arg in args)
    if whole or not scoped:
        deny(
            "Do not run cargo " + command + " over the whole workspace. Use cargo " + command + " -p <crate>; CI does the full check. "
            "The -p <crate> is always required, also after cd into the directory of a crate. "
            "Once, at the end of a change that touches many crates, prefix the command with " + escape + "."
        )
'
