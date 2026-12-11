"""Drives the preview server like the VS Code extension does: starts
`morpho preview --serve --app gallery`, checks the token, lists the
previews, opens one and decodes its first frame with an independent QOI
decoder (https://qoiformat.org/qoi-specification.pdf)."""

import base64
import json
import os
import signal
import socket
import subprocess
import sys
import time


def qoi_decode(data):
    assert data[:4] == b"qoif", data[:4]
    width = int.from_bytes(data[4:8], "big")
    height = int.from_bytes(data[8:12], "big")
    seen = [(0, 0, 0, 0)] * 64
    r, g, b, a = 0, 0, 0, 255
    pixels = []
    i = 14
    while len(pixels) < width * height:
        op = data[i]
        i += 1
        if op == 0xFE:
            r, g, b = data[i], data[i + 1], data[i + 2]
            i += 3
        elif op == 0xFF:
            r, g, b, a = data[i], data[i + 1], data[i + 2], data[i + 3]
            i += 4
        elif op >> 6 == 0:
            r, g, b, a = seen[op]
        elif op >> 6 == 1:
            r = (r + ((op >> 4) & 3) - 2) & 255
            g = (g + ((op >> 2) & 3) - 2) & 255
            b = (b + (op & 3) - 2) & 255
        elif op >> 6 == 2:
            dg = (op & 63) - 32
            second = data[i]
            i += 1
            r = (r + dg - 8 + (second >> 4)) & 255
            g = (g + dg) & 255
            b = (b + dg - 8 + (second & 15)) & 255
        else:
            pixels.extend([(r, g, b, a)] * (op & 63))
        seen[(r * 3 + g * 5 + b * 7 + a * 11) % 64] = (r, g, b, a)
        pixels.append((r, g, b, a))
    assert len(pixels) == width * height, (len(pixels), width, height)
    assert data[i:] == bytes([0, 0, 0, 0, 0, 0, 0, 1]), data[i:]
    return width, height, pixels


def main():
    server = subprocess.Popen(
        ["cargo", "run", "-p", "morpho-cli", "--bin", "morpho", "--",
         "preview", "--serve", "--app", "gallery"],
        stdout=subprocess.PIPE, text=True, start_new_session=True)
    try:
        port = token = None
        for line in server.stdout:
            print("server:", line.rstrip())
            if line.startswith("MORPHO_PREVIEW_PORT "):
                _, port, token = line.split()
                break
        assert port, "the server printed no port"

        def connect():
            s = socket.create_connection(("127.0.0.1", int(port)), timeout=60)
            return s, s.makefile("r")

        def send(s, message):
            s.sendall((json.dumps(message) + "\n").encode())

        # A wrong token is refused.
        s, f = connect()
        send(s, {"cmd": "hello", "token": "wrong"})
        assert json.loads(f.readline())["type"] == "error"
        s.close()

        s, f = connect()
        send(s, {"cmd": "hello", "token": token})
        assert json.loads(f.readline())["type"] == "hello"
        send(s, {"cmd": "list"})
        listing = json.loads(f.readline())
        previews = listing["previews"]
        components = sorted({p["component"] for p in previews})
        print("components:", components, "previews:", len(previews))
        for expected in ["buttons", "chip", "nav_row", "progress_bar"]:
            assert expected in components, expected
        assert len(previews) >= 8
        assert listing["devices"][0]["id"] == "pixel-8"

        dark = next(p for p in previews if p["component"] == "buttons" and p["name"] == "Dark")
        assert dark["dark"] is True and dark["file"].endswith("buttons.rs") and dark["line"] > 0
        send(s, {"cmd": "open", "session": 1, "preview": dark["id"], "scale": 1})
        started = time.time()
        while True:
            message = json.loads(f.readline())
            if message["type"] == "frame" and message["session"] == 1:
                break
            assert message["type"] != "panic", message
            assert time.time() - started < 60, "no frame"
        width, height, pixels = qoi_decode(base64.b64decode(message["data"]))
        assert (width, height) == (412, 915), (width, height)
        assert message["dark"] is True
        assert len({p for p in pixels}) > 2, "the frame is blank"

        # Taps reach it; then it closes.
        send(s, {"cmd": "pointer", "session": 1, "kind": "down", "x": 100, "y": 40})
        send(s, {"cmd": "pointer", "session": 1, "kind": "up", "x": 100, "y": 40})
        send(s, {"cmd": "set", "session": 1, "dark": False})
        send(s, {"cmd": "close", "session": 1})
        s.close()
        print("preview server: OK")
    finally:
        # cargo, morpho and the app: the whole group.
        os.killpg(server.pid, signal.SIGTERM)


if __name__ == "__main__":
    sys.exit(main())
