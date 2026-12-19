# Chat commands

The inputs of the experiment of `docs/spec/command-msg.md` for `msg`, `tell`, `w` and `me`. The
script of `../say-broadcast` runs them:

    MINECRAFT_EULA=true INPUTS=$PWD PORT_BASE=25761 ../say-broadcast/run.sh OUT

The console sends the commands of `commands.txt`. It makes `Recorder` an operator after the
first lines of `recorder.txt`, so the first lines run without the selector permission. The
script writes the chat packets of each client to `OUT/recorder.jsonl` and `OUT/watcher.jsonl`.
