#!/usr/bin/env python3
"""A stand-in for the ground's pictures, for flights that count or time something.

    pictures.py PORT LOG_FOLDER [DELAY_MS] [KILOBYTES]

Answers /tile/<z>/<y>/<x> with a made-up JPEG of 256 x 256: one color and number to a tile, out of 1,024,
so that two pictures of a view differ if a tile does. GET /flight/NAME starts the log NAME.txt, with a line
to a request: the time in seconds and z/y/x. No request leaves this machine.

The app needs a test build with the address changed, never committed:

    git apply docs/design/m8-runs/stand-in/pictures.patch && cargo build --release -p vfs-app
    python3 docs/design/m8-runs/stand-in/pictures.py 8018 LOG_FOLDER 15 18 &
    curl http://127.0.0.1:8018/flight/NAME    (before each flight)
    git apply -R docs/design/m8-runs/stand-in/pictures.patch

`strings vectorfs | grep -c arcgisonline` is 0 in such a build. Python needs Pillow."""
import hashlib, io, random, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from PIL import Image, ImageDraw

PORT, LOGS = int(sys.argv[1]), sys.argv[2]
DELAY = float(sys.argv[3]) / 1000 if len(sys.argv) > 3 else 0.015
SIZE = float(sys.argv[4]) * 1000 if len(sys.argv) > 4 else 18_000
KINDS = 1024


def picture(n):
    rng = random.Random(n)
    base = [rng.randrange(40, 200) for _ in range(3)]
    side = 64
    noise = Image.new("L", (side, side))
    noise.putdata([rng.randrange(256) for _ in range(side * side)])
    noise = noise.resize((256, 256), Image.BICUBIC)
    flat = Image.new("RGB", (256, 256), tuple(base))
    dark = Image.new("RGB", (256, 256), tuple(c // 2 for c in base))
    image = Image.composite(flat, dark, noise)
    draw = ImageDraw.Draw(image)
    draw.text((90, 110), f"{n}", fill=(255, 255, 255), font_size=40)
    best = None
    for quality in (40, 55, 65, 75, 82, 88, 92, 95):
        out = io.BytesIO()
        image.save(out, "JPEG", quality=quality)
        if best is None or abs(len(out.getvalue()) - SIZE) < abs(len(best) - SIZE):
            best = out.getvalue()
    return best


PICTURES = [picture(n) for n in range(KINDS)]
LOCK = threading.Lock()
LOG = [open(f"{LOGS}/start.txt", "w")]


class Answer(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True

    def do_GET(self):
        path = self.path.split("?")[0].strip("/").split("/")
        if path[0] == "flight":
            with LOCK:
                LOG[0].close()
                LOG[0] = open(f"{LOGS}/{path[1]}.txt", "w")
            body, kind = b"ok\n", "text/plain"
        elif path[0] == "tile" and len(path) == 4:
            with LOCK:
                LOG[0].write(f"{time.time():.3f} {'/'.join(path[1:])}\n")
                LOG[0].flush()
            time.sleep(DELAY)
            number = int.from_bytes(hashlib.blake2b("/".join(path[1:]).encode(), digest_size=4).digest(), "big")
            body, kind = PICTURES[number % KINDS], "image/jpeg"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


mean = sum(map(len, PICTURES)) / KINDS
print(f"ready on {PORT}: {KINDS} pictures of {mean / 1000:.1f} KB on average, {DELAY * 1000:.0f} ms each", flush=True)
ThreadingHTTPServer(("127.0.0.1", PORT), Answer).serve_forever()
