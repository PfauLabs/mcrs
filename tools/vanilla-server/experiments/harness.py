"""The start of an experiment and the vanilla server that it runs on."""
import os
import re
import socket
import subprocess
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def server_jar(port):
    if os.environ.get("MINECRAFT_EULA") != "true":
        raise SystemExit("read https://aka.ms/MinecraftEULA and set MINECRAFT_EULA=true")
    with socket.socket() as probe:
        if probe.connect_ex(("127.0.0.1", port)) == 0:
            raise SystemExit(f"port {port} is in use, set VANILLA_PORT")
    fetch = [str(ROOT / "tools/vanilla-server/run.sh"), "fetch"]
    return Path(subprocess.run(fetch, check=True, stdout=subprocess.PIPE, text=True).stdout.strip())


class Server:
    def __init__(self, jar, work, memory="2G", echo=None):
        self.echo = echo
        self.lines = []
        self.ended = False
        self.news = threading.Condition()
        self.process = subprocess.Popen(
            ["java", f"-Xmx{memory}", "-jar", str(jar), "nogui"],
            cwd=work,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            with self.news:
                self.lines.append(line.rstrip("\n"))
                if self.echo:
                    self.echo(self.lines[-1])
                self.news.notify_all()
        with self.news:
            self.ended = True
            self.news.notify_all()

    def run(self, *commands):
        self.process.stdin.write("".join(f"{command}\n" for command in commands))
        self.process.stdin.flush()

    def wait(self, pattern, seconds, start=0):
        def answer():
            return next(filter(None, (re.search(pattern, x) for x in self.lines[start:])), None)

        with self.news:
            self.news.wait_for(lambda: self.ended or answer(), seconds)
            found = answer()
            if not found:
                raise SystemExit("\n".join(self.lines[-20:]) + f"\nno {pattern!r}")
            return found

    def ask(self, command, pattern, seconds=60):
        start = len(self.lines)
        self.run(command)
        return self.wait(pattern, seconds, start)

    def stop(self):
        if self.process.poll() is None:
            self.run("stop")
            try:
                self.process.wait(30)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
