#!/usr/bin/env python3
"""Records a demo session of a binary built with `cargo build --features demo`.

record.py path/to/azc tour.cast [scenario]
agg --font-family "JetBrainsMono Nerd Font Mono" --font-size 14 --fps-cap 12 --last-frame-duration 3 \\
    --theme 1d2021,ebdbb2,000000,cc241d,98971a,d79921,458588,b16286,689d6a,ffffff tour.cast tour.gif
"""
import fcntl
import json
import os
import pty
import select
import signal
import struct
import sys
import termios
import time

COLS, ROWS = 146, 36
# seconds cut from the start, so that the first frame is not an empty screen
INTRO = 1.0
UP, DOWN, RIGHT, LEFT = "\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D"
PGUP, PGDN = "\x1b[5~", "\x1b[6~"
ENTER, ESC, TAB, CTRL_S, CTRL_K = "\r", "\x1b", "\t", "\x13", "\x0b"


def typed(text, pause=0.07):
    return [(pause, c) for c in text]


# (seconds to wait, key to press, seconds the wait takes in the recording if it is shorter)
SCENARIOS = {
    "tour": [
        (3.2, DOWN), (0.8, RIGHT), (0.6, ENTER), (1.8, PGDN), (0.7, PGDN), (2.0, ESC),
        (0.6, "n"), (0.9, ENTER), (0.7, DOWN), (0.3, DOWN), (0.6, ENTER), (0.6, DOWN), (0.6, ENTER),
        (0.8, ""), *typed("web-prod-3"), (0.5, CTRL_S), (2.2, "y"), (1.8, ""), (9.0, "", 1.6),
        (0.3, LEFT), *[(0.12, DOWN)] * 8, (0.6, RIGHT), (0.5, ENTER), (2.0, ESC), (0.4, LEFT),
        (0.4, DOWN), (0.8, RIGHT), (1.0, "n"), (1.0, ""), *typed("50"), (0.5, CTRL_S), (1.4, "y"),
        (2.6, ""), (9.0, "", 0.8), (1.6, LEFT),
        (0.4, DOWN), (0.5, DOWN), (2.0, DOWN), (0.5, RIGHT), (0.5, ENTER), (2.0, ESC), (0.4, LEFT),
        *[(0.12, DOWN)] * 5, (0.7, RIGHT), (0.8, ENTER), (1.2, ENTER), (1.2, DOWN),
        *[(0.25, DOWN)] * 5, (1.2, ""),
    ],
}


def main():
    binary, out = os.path.abspath(sys.argv[1]), sys.argv[2]
    steps = SCENARIOS[sys.argv[3] if len(sys.argv) > 3 else "tour"]
    pid, fd = pty.fork()
    if pid == 0:
        env = {"TERM": "xterm-256color", "COLORTERM": "truecolor", "LANG": "C.UTF-8", "HOME": "/home/john",
               "TZ": "UTC", "PATH": os.environ["PATH"]}
        time.sleep(0.2)
        os.execve(binary, [binary, "--demo"], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    events, start, skipped, pending = [], time.monotonic(), 0.0, b""

    def pump(seconds, shown):
        nonlocal pending, skipped
        begin, before = time.monotonic(), skipped
        end = begin + seconds
        while (left := end - time.monotonic()) > 0:
            if not select.select([fd], [], [], left)[0]:
                break
            data = os.read(fd, 65536)
            if b"\x1b[c" in data:
                os.write(fd, b"\x1b[?62c")
            pending += data
            try:
                text, pending = pending.decode(), b""
            except UnicodeDecodeError as e:
                text, pending = pending[:e.start].decode(), pending[e.start:]
            now = time.monotonic()
            events.append((now - start - before - (now - begin) * (1 - shown / seconds), text))
        skipped = before + seconds - shown

    for wait, key, *shown in steps:
        pump(wait, *shown or (wait,))
        if key:
            os.write(fd, key.encode())
    pump(0.2, 0.2)
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    with open(out, "w") as f:
        f.write(json.dumps({"version": 2, "width": COLS, "height": ROWS, "title": "azc"}) + "\n")
        for t, text in events:
            f.write(json.dumps([round(max(t - INTRO, 0), 3), "o", text], ensure_ascii=False) + "\n")


main()
