"""Vector-authored cockpit placard generator and `vello` instrument-atlas material mapper for Trainer 180 Pass 2.

Generates a deterministic `1024 x 512` silkscreen placard & nomenclature atlas (`cockpit_placards.png`)
using pure vector stroke glyphs, and maps all 19 `gauge_face_*`, `display_face_*`, and `compass_window_quad`
meshes to their exact sub-rectangles in `$VFS_ASSETS_OUT/avionics-captures/cockpit-atlas-2048.png`
while keeping mesh `TEXCOORD_0` UVs normalized in `[0, 1]`.
"""

from __future__ import annotations

import math
from pathlib import Path
from typing import Dict, List, Sequence, Tuple

import bpy

from lib.vfs_scene import hex_to_rgba, make_pbr_material

# Exact 2048x2048 pixel sub-rectangles matching `crates/vfs-avionics/src/atlas.rs`
COCKPIT_ATLAS_SIZE = 2048.0

COCKPIT_ATLAS_RECTS: Dict[str, Tuple[float, float, float, float]] = {
    # Row 0: 4 x 3.125-in gauges (480 x 480)
    "gauge_face_asi": (0.0, 0.0, 480.0, 480.0),
    "gauge_face_ai": (480.0, 0.0, 960.0, 480.0),
    "gauge_face_alt": (960.0, 0.0, 1440.0, 480.0),
    "gauge_face_cdi1": (1440.0, 0.0, 1920.0, 480.0),
    # Row 1: 4 x 3.125-in gauges (480 x 480)
    "gauge_face_tc": (0.0, 480.0, 480.0, 960.0),
    "gauge_face_dg": (480.0, 480.0, 960.0, 960.0),
    "gauge_face_vsi": (960.0, 480.0, 1440.0, 960.0),
    "gauge_face_tach": (1440.0, 480.0, 1920.0, 960.0),
    # Row 2: 5 x 2.25-in gauges (384 x 384)
    "gauge_face_clock": (0.0, 960.0, 384.0, 1344.0),
    "gauge_face_fuel_qty": (384.0, 960.0, 768.0, 1344.0),
    "gauge_face_egt_ff": (768.0, 960.0, 1152.0, 1344.0),
    "gauge_face_oil_tp": (1152.0, 960.0, 1536.0, 1344.0),
    "gauge_face_vac_amp": (1536.0, 960.0, 1920.0, 1344.0),
    # Rectangular radio stack & glareshield displays
    "display_face_annunciator": (16.0, 1360.0, 960.0, 1520.0),
    "compass_window_quad": (976.0, 1360.0, 1456.0, 1520.0),
    "display_face_ap": (16.0, 1536.0, 960.0, 1680.0),
    "display_face_xpdr": (976.0, 1536.0, 1616.0, 1680.0),
    "display_face_navcom": (16.0, 1696.0, 496.0, 2032.0),
    "display_face_gps": (512.0, 1696.0, 1408.0, 2032.0),
}

# Placard sub-rectangles inside `cockpit_placards.png` (1024 x 512 top-down coordinates)
PLACARD_ATLAS_W = 1024
PLACARD_ATLAS_H = 512

PLACARD_RECTS: Dict[str, Tuple[int, int, int, int]] = {
    "tail_number": (16, 16, 200, 96),
    "yoke_emblem": (208, 16, 308, 96),
    "limitations": (320, 16, 992, 112),
    "subpanel_switches": (16, 128, 992, 200),
    "subpanel_breakers": (16, 212, 992, 280),
    "flap_detents": (16, 296, 240, 488),
    "trim_scale": (256, 296, 464, 488),
    "fuel_selector": (480, 296, 744, 488),
    "compass_card": (760, 296, 1008, 488),
}

# Vector stroke font dictionary in normalized [0..1] x [0..1] glyph box (top-down y)
StrokeSeg = Tuple[float, float, float, float]

VECTOR_GLYPHS: Dict[str, Sequence[StrokeSeg]] = {
    "A": [(0.0, 1.0, 0.5, 0.0), (0.5, 0.0, 1.0, 1.0), (0.2, 0.65, 0.8, 0.65)],
    "B": [
        (0.0, 0.0, 0.0, 1.0),
        (0.0, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.75, 0.5),
        (0.0, 0.5, 0.75, 0.5),
        (0.75, 0.5, 0.95, 0.75),
        (0.95, 0.75, 0.75, 1.0),
        (0.75, 1.0, 0.0, 1.0),
    ],
    "C": [(0.95, 0.15, 0.25, 0.0), (0.25, 0.0, 0.0, 0.25), (0.0, 0.25, 0.0, 0.75), (0.0, 0.75, 0.25, 1.0), (0.25, 1.0, 0.95, 0.85)],
    "D": [(0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 0.65, 0.0), (0.65, 0.0, 0.95, 0.3), (0.95, 0.3, 0.95, 0.7), (0.95, 0.7, 0.65, 1.0), (0.65, 1.0, 0.0, 1.0)],
    "E": [(0.9, 0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0), (0.0, 0.5, 0.75, 0.5), (0.0, 1.0, 0.9, 1.0)],
    "F": [(0.9, 0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0), (0.0, 0.5, 0.75, 0.5)],
    "G": [
        (0.95, 0.15, 0.25, 0.0),
        (0.25, 0.0, 0.0, 0.25),
        (0.0, 0.25, 0.0, 0.75),
        (0.0, 0.75, 0.25, 1.0),
        (0.25, 1.0, 0.95, 0.85),
        (0.95, 0.85, 0.95, 0.5),
        (0.55, 0.5, 0.95, 0.5),
    ],
    "H": [(0.0, 0.0, 0.0, 1.0), (0.95, 0.0, 0.95, 1.0), (0.0, 0.5, 0.95, 0.5)],
    "I": [(0.15, 0.0, 0.85, 0.0), (0.5, 0.0, 0.5, 1.0), (0.15, 1.0, 0.85, 1.0)],
    "J": [(0.2, 0.0, 0.9, 0.0), (0.65, 0.0, 0.65, 0.8), (0.65, 0.8, 0.35, 1.0), (0.35, 1.0, 0.05, 0.8)],
    "K": [(0.0, 0.0, 0.0, 1.0), (0.95, 0.0, 0.0, 0.55), (0.3, 0.4, 0.95, 1.0)],
    "L": [(0.0, 0.0, 0.0, 1.0), (0.0, 1.0, 0.9, 1.0)],
    "M": [(0.0, 1.0, 0.0, 0.0), (0.0, 0.0, 0.5, 0.55), (0.5, 0.55, 1.0, 0.0), (1.0, 0.0, 1.0, 1.0)],
    "N": [(0.0, 1.0, 0.0, 0.0), (0.0, 0.0, 0.95, 1.0), (0.95, 1.0, 0.95, 0.0)],
    "O": [
        (0.25, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.95, 0.75),
        (0.95, 0.75, 0.75, 1.0),
        (0.75, 1.0, 0.25, 1.0),
        (0.25, 1.0, 0.0, 0.75),
        (0.0, 0.75, 0.0, 0.25),
        (0.0, 0.25, 0.25, 0.0),
    ],
    "P": [
        (0.0, 0.0, 0.0, 1.0),
        (0.0, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.75, 0.5),
        (0.75, 0.5, 0.0, 0.5),
    ],
    "Q": [
        (0.25, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.95, 0.75),
        (0.95, 0.75, 0.75, 1.0),
        (0.75, 1.0, 0.25, 1.0),
        (0.25, 1.0, 0.0, 0.75),
        (0.0, 0.75, 0.0, 0.25),
        (0.0, 0.25, 0.25, 0.0),
        (0.55, 0.65, 1.0, 1.0),
    ],
    "R": [
        (0.0, 0.0, 0.0, 1.0),
        (0.0, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.75, 0.5),
        (0.75, 0.5, 0.0, 0.5),
        (0.55, 0.5, 0.95, 1.0),
    ],
    "S": [
        (0.9, 0.15, 0.65, 0.0),
        (0.65, 0.0, 0.2, 0.0),
        (0.2, 0.0, 0.0, 0.22),
        (0.0, 0.22, 0.2, 0.45),
        (0.2, 0.45, 0.8, 0.55),
        (0.8, 0.55, 0.95, 0.78),
        (0.95, 0.78, 0.75, 1.0),
        (0.75, 1.0, 0.2, 1.0),
        (0.2, 1.0, 0.0, 0.85),
    ],
    "T": [(0.0, 0.0, 1.0, 0.0), (0.5, 0.0, 0.5, 1.0)],
    "U": [(0.0, 0.0, 0.0, 0.75), (0.0, 0.75, 0.25, 1.0), (0.25, 1.0, 0.75, 1.0), (0.75, 1.0, 0.95, 0.75), (0.95, 0.75, 0.95, 0.0)],
    "V": [(0.0, 0.0, 0.5, 1.0), (0.5, 1.0, 1.0, 0.0)],
    "W": [(0.0, 0.0, 0.22, 1.0), (0.22, 1.0, 0.5, 0.45), (0.5, 0.45, 0.78, 1.0), (0.78, 1.0, 1.0, 0.0)],
    "X": [(0.0, 0.0, 0.95, 1.0), (0.95, 0.0, 0.0, 1.0)],
    "Y": [(0.0, 0.0, 0.5, 0.5), (1.0, 0.0, 0.5, 0.5), (0.5, 0.5, 0.5, 1.0)],
    "Z": [(0.0, 0.0, 0.95, 0.0), (0.95, 0.0, 0.0, 1.0), (0.0, 1.0, 0.95, 1.0)],
    "0": [
        (0.25, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.95, 0.75),
        (0.95, 0.75, 0.75, 1.0),
        (0.75, 1.0, 0.25, 1.0),
        (0.25, 1.0, 0.0, 0.75),
        (0.0, 0.75, 0.0, 0.25),
        (0.0, 0.25, 0.25, 0.0),
    ],
    "1": [(0.2, 0.2, 0.5, 0.0), (0.5, 0.0, 0.5, 1.0), (0.2, 1.0, 0.85, 1.0)],
    "2": [(0.05, 0.2, 0.3, 0.0), (0.3, 0.0, 0.75, 0.0), (0.75, 0.0, 0.95, 0.25), (0.95, 0.25, 0.0, 1.0), (0.0, 1.0, 0.95, 1.0)],
    "3": [(0.05, 0.15, 0.3, 0.0), (0.3, 0.0, 0.8, 0.0), (0.8, 0.0, 0.95, 0.25), (0.95, 0.25, 0.7, 0.5), (0.35, 0.5, 0.7, 0.5), (0.7, 0.5, 0.95, 0.75), (0.95, 0.75, 0.75, 1.0), (0.75, 1.0, 0.2, 1.0)],
    "4": [(0.7, 0.0, 0.0, 0.65), (0.0, 0.65, 0.95, 0.65), (0.7, 0.0, 0.7, 1.0)],
    "5": [(0.9, 0.0, 0.05, 0.0), (0.05, 0.0, 0.0, 0.45), (0.0, 0.45, 0.75, 0.45), (0.75, 0.45, 0.95, 0.7), (0.95, 0.7, 0.75, 1.0), (0.75, 1.0, 0.1, 1.0)],
    "6": [(0.85, 0.0, 0.25, 0.0), (0.25, 0.0, 0.0, 0.3), (0.0, 0.3, 0.0, 0.8), (0.0, 0.8, 0.25, 1.0), (0.25, 1.0, 0.75, 1.0), (0.75, 1.0, 0.95, 0.75), (0.95, 0.75, 0.75, 0.5), (0.75, 0.5, 0.0, 0.5)],
    "7": [(0.0, 0.0, 0.95, 0.0), (0.95, 0.0, 0.35, 1.0)],
    "8": [
        (0.25, 0.0, 0.75, 0.0),
        (0.75, 0.0, 0.95, 0.25),
        (0.95, 0.25, 0.75, 0.5),
        (0.75, 0.5, 0.25, 0.5),
        (0.25, 0.5, 0.05, 0.25),
        (0.05, 0.25, 0.25, 0.0),
        (0.75, 0.5, 0.95, 0.75),
        (0.95, 0.75, 0.75, 1.0),
        (0.75, 1.0, 0.25, 1.0),
        (0.25, 1.0, 0.05, 0.75),
        (0.05, 0.75, 0.25, 0.5),
    ],
    "9": [(0.95, 0.5, 0.25, 0.5), (0.25, 0.5, 0.0, 0.25), (0.0, 0.25, 0.25, 0.0), (0.25, 0.0, 0.75, 0.0), (0.75, 0.0, 0.95, 0.25), (0.95, 0.25, 0.95, 0.8), (0.95, 0.8, 0.7, 1.0), (0.7, 1.0, 0.2, 1.0)],
    "-": [(0.15, 0.5, 0.85, 0.5)],
    "/": [(0.15, 1.0, 0.85, 0.0)],
    ":": [(0.45, 0.25, 0.55, 0.25), (0.45, 0.75, 0.55, 0.75)],
    ".": [(0.45, 0.9, 0.55, 1.0)],
    "|": [(0.5, 0.0, 0.5, 1.0)],
    "+": [(0.5, 0.15, 0.5, 0.85), (0.15, 0.5, 0.85, 0.5)],
}


class PixelCanvas:
    """Lightweight top-down RGBA pixel buffer that converts to Blender bottom-up float pixels."""

    def __init__(self, width: int, height: int, bg_rgb: Tuple[int, int, int] = (23, 25, 28)) -> None:
        self.width = width
        self.height = height
        self.buf = bytearray(width * height * 4)
        r, g, b = bg_rgb
        row = bytes((r, g, b, 255)) * width
        for y in range(height):
            start = y * width * 4
            self.buf[start : start + width * 4] = row

    def fill_rect(self, x0: int, y0: int, x1: int, y1: int, rgb: Tuple[int, int, int]) -> None:
        xa = max(0, min(self.width, x0))
        xb = max(0, min(self.width, x1))
        ya = max(0, min(self.height, y0))
        yb = max(0, min(self.height, y1))
        if xb <= xa or yb <= ya:
            return
        row = bytes((rgb[0], rgb[1], rgb[2], 255)) * (xb - xa)
        stride = self.width * 4
        for y in range(ya, yb):
            idx = y * stride + xa * 4
            self.buf[idx : idx + (xb - xa) * 4] = row

    def stroke_rect(self, x0: int, y0: int, x1: int, y1: int, rgb: Tuple[int, int, int], t: int = 2) -> None:
        self.fill_rect(x0, y0, x1, y0 + t, rgb)
        self.fill_rect(x0, y1 - t, x1, y1, rgb)
        self.fill_rect(x0, y0, x0 + t, y1, rgb)
        self.fill_rect(x1 - t, y0, x1, y1, rgb)

    def draw_segment(self, ax: float, ay: float, bx: float, by: float, rgb: Tuple[int, int, int], radius: float = 1.25) -> None:
        dx = bx - ax
        dy = by - ay
        steps = max(2, int(math.hypot(dx, dy) * 2.0))
        r_int = max(1, int(math.ceil(radius)))
        r2 = radius * radius
        w = self.width
        h = self.height
        b = self.buf
        cr, cg, cb = rgb
        for s in range(steps + 1):
            t = s / steps
            px = ax + dx * t
            py = ay + dy * t
            ix = int(round(px))
            iy = int(round(py))
            for oy in range(-r_int, r_int + 1):
                yy = iy + oy
                if yy < 0 or yy >= h:
                    continue
                for ox in range(-r_int, r_int + 1):
                    xx = ix + ox
                    if xx < 0 or xx >= w:
                        continue
                    if (xx - px) ** 2 + (yy - py) ** 2 <= r2:
                        idx = (yy * w + xx) * 4
                        b[idx] = cr
                        b[idx + 1] = cg
                        b[idx + 2] = cb
                        b[idx + 3] = 255

    def draw_text(
        self,
        text: str,
        cx: float,
        cy: float,
        char_h: float,
        rgb: Tuple[int, int, int],
        stroke_r: float = 1.15,
        align: str = "center",
    ) -> None:
        char_w = char_h * 0.64
        adv = char_h * 0.88
        total_w = max(0.0, len(text) * adv - (adv - char_w))
        if align == "center":
            start_x = cx - total_w * 0.5
        elif align == "right":
            start_x = cx - total_w
        else:
            start_x = cx
        top_y = cy - char_h * 0.5
        for i, ch in enumerate(text.upper()):
            segs = VECTOR_GLYPHS.get(ch)
            if not segs:
                continue
            gx = start_x + i * adv
            for x0, y0, x1, y1 in segs:
                self.draw_segment(
                    gx + x0 * char_w,
                    top_y + y0 * char_h,
                    gx + x1 * char_w,
                    top_y + y1 * char_h,
                    rgb,
                    stroke_r,
                )

    def save_to_blender_image(self, name: str, png_path: Path) -> bpy.types.Image:
        img = bpy.data.images.get(name)
        if img is not None:
            bpy.data.images.remove(img)
        img = bpy.data.images.new(name=name, width=self.width, height=self.height, alpha=True)
        # Convert top-down RGBA bytes to bottom-up normalized floats
        floats: List[float] = [0.0] * (self.width * self.height * 4)
        stride = self.width * 4
        inv = 1.0 / 255.0
        for y_top in range(self.height):
            y_bot = self.height - 1 - y_top
            src = y_top * stride
            dst = y_bot * stride
            for k in range(stride):
                floats[dst + k] = self.buf[src + k] * inv
        img.pixels.foreach_set(floats)
        png_path.parent.mkdir(parents=True, exist_ok=True)
        img.filepath_raw = str(png_path)
        img.file_format = "PNG"
        img.save()
        img.pack()
        return img


def generate_cockpit_placards_image(out_dir: Path) -> bpy.types.Image:
    """Author the deterministic 1024x512 vector placard & silkscreen sheet and pack it into Blender."""
    canvas = PixelCanvas(PLACARD_ATLAS_W, PLACARD_ATLAS_H, bg_rgb=(28, 31, 36))
    ink_white = (240, 242, 245)
    ink_muted = (165, 173, 184)
    ink_amber = (234, 179, 8)
    ink_red = (210, 56, 48)
    plate_dark = (18, 20, 24)
    border_rule = (86, 94, 108)

    # 1. Tail-number placard (16, 16, 200, 96)
    x0, y0, x1, y1 = PLACARD_RECTS["tail_number"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("N180VF", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 28.0, ink_white, stroke_r=1.7)

    # 1b. Yoke hub winged crest emblem (208, 16, 308, 96)
    x0, y0, x1, y1 = PLACARD_RECTS["yoke_emblem"]
    canvas.fill_rect(x0, y0, x1, y1, (14, 16, 20))
    canvas.stroke_rect(x0 + 3, y0 + 3, x1 - 3, y1 - 3, ink_amber, t=2)
    cx_e = (x0 + x1) * 0.5
    # Stylized swept wings flanking center shield
    for side in (-1.0, 1.0):
        canvas.draw_segment(cx_e + side * 10.0, y0 + 26.0, cx_e + side * 40.0, y0 + 18.0, ink_amber, 1.6)
        canvas.draw_segment(cx_e + side * 12.0, y0 + 33.0, cx_e + side * 34.0, y0 + 27.0, ink_muted, 1.3)
        canvas.draw_segment(cx_e + side * 14.0, y0 + 40.0, cx_e + side * 26.0, y0 + 36.0, ink_muted, 1.2)
    canvas.draw_text("VFS", cx_e, y0 + 28.0, 14.0, ink_white, stroke_r=1.3)
    canvas.draw_text("TRAINER 180", cx_e, y0 + 58.0, 10.0, ink_amber, stroke_r=1.0)

    # 2. Operating limitations placard (320, 16, 992, 112)
    x0, y0, x1, y1 = PLACARD_RECTS["limitations"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("THIS AIRPLANE MUST BE OPERATED AS A", (x0 + x1) * 0.5, y0 + 22.0, 13.0, ink_white, stroke_r=1.1)
    canvas.draw_text("NORMAL CATEGORY AIRPLANE - NO ACROBATICS", (x0 + x1) * 0.5, y0 + 48.0, 14.0, ink_amber, stroke_r=1.2)
    canvas.draw_text("VA 105 KIAS   VFE 85 KIAS   VNE 163 KIAS", (x0 + x1) * 0.5, y0 + 76.0, 13.0, ink_muted, stroke_r=1.1)

    # 3. Subpanel switches silkscreen legend (16, 128, 992, 200)
    x0, y0, x1, y1 = PLACARD_RECTS["subpanel_switches"]
    canvas.fill_rect(x0, y0, x1, y1, (44, 48, 55))
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("MASTER", x0 + 95.0, y0 + 18.0, 11.0, ink_red, stroke_r=1.0)
    canvas.draw_text("ALT  BAT   PUMP   BCN   LAND   TAXI   NAV   STRB  PITOT   AVIONICS", x0 + 435.0, y0 + 46.0, 12.0, ink_white, stroke_r=1.1)
    canvas.draw_text("PANEL GLARE RADIO PED", x1 - 125.0, y0 + 46.0, 10.5, ink_muted, stroke_r=1.0)

    # 4. Circuit breaker bus silkscreen strip (16, 212, 992, 280)
    x0, y0, x1, y1 = PLACARD_RECTS["subpanel_breakers"]
    canvas.fill_rect(x0, y0, x1, y1, (44, 48, 55))
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("CIRCUIT BREAKERS - PUSH TO RESET", (x0 + x1) * 0.5, y0 + 18.0, 11.0, ink_muted, stroke_r=1.0)
    canvas.draw_text("ALT  ANN  F.P  BCN  LND  NAV  INST PIT  FLAP  T.C  AVN  COM1 XPDR  AP", (x0 + x1) * 0.5, y0 + 46.0, 11.5, ink_white, stroke_r=1.05)

    # 5. Flap detent slot placard (16, 296, 240, 488)
    x0, y0, x1, y1 = PLACARD_RECTS["flap_detents"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("WING FLAPS", (x0 + x1) * 0.5, y0 + 22.0, 14.0, ink_white, stroke_r=1.2)
    canvas.draw_text("UP   0", (x0 + x1) * 0.5, y0 + 58.0, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("TO  10", (x0 + x1) * 0.5, y0 + 96.0, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("20", (x0 + x1) * 0.5, y0 + 134.0, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("FULL 30", (x0 + x1) * 0.5, y0 + 170.0, 15.0, ink_amber, stroke_r=1.2)

    # 6. Elevator trim scale placard (256, 296, 464, 488)
    x0, y0, x1, y1 = PLACARD_RECTS["trim_scale"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("NOSE DN", (x0 + x1) * 0.5, y0 + 28.0, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("TAKEOFF", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 16.0, ink_amber, stroke_r=1.3)
    canvas.draw_text("NOSE UP", (x0 + x1) * 0.5, y1 - 28.0, 15.0, ink_white, stroke_r=1.2)

    # 7. Fuel tank selector bezel plate (480, 296, 744, 488)
    x0, y0, x1, y1 = PLACARD_RECTS["fuel_selector"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("BOTH 53 GAL", (x0 + x1) * 0.5, y0 + 26.0, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("L 26", x0 + 54.0, (y0 + y1) * 0.5, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("R 26", x1 - 54.0, (y0 + y1) * 0.5, 15.0, ink_white, stroke_r=1.2)
    canvas.draw_text("FUEL OFF", (x0 + x1) * 0.5, y1 - 26.0, 15.0, ink_red, stroke_r=1.2)

    # 8. Magnetic compass deviation card (760, 296, 1008, 488)
    x0, y0, x1, y1 = PLACARD_RECTS["compass_card"]
    canvas.fill_rect(x0, y0, x1, y1, plate_dark)
    canvas.stroke_rect(x0, y0, x1, y1, border_rule, t=2)
    canvas.draw_text("COMPASS DEVIATION", (x0 + x1) * 0.5, y0 + 24.0, 13.0, ink_amber, stroke_r=1.1)
    canvas.draw_text("FOR   N  E  S  W", (x0 + x1) * 0.5, y0 + 68.0, 14.0, ink_white, stroke_r=1.1)
    canvas.draw_text("STEER 0 91 180 269", (x0 + x1) * 0.5, y0 + 112.0, 13.5, ink_white, stroke_r=1.1)
    canvas.draw_text("RADIO ON", (x0 + x1) * 0.5, y0 + 156.0, 12.0, ink_muted, stroke_r=1.0)

    png_path = out_dir / "cockpit_placards.png"
    return canvas.save_to_blender_image("cockpit_placards.png", png_path)


def make_mapped_subrect_material(
    mat_name: str,
    image: bpy.types.Image,
    atlas_w: float,
    atlas_h: float,
    rect_top_down: Tuple[float, float, float, float],
    roughness: float = 0.24,
    metallic: float = 0.0,
    emission_strength: float = 0.25,
) -> bpy.types.Material:
    """Create a Principled BSDF material sampling a sub-rectangle of `image` via `ShaderNodeMapping`.

    Keeps the mesh's `TEXCOORD_0` UVs normalized in `[0, 1]` while displaying the exact sub-rect
    in Blender EEVEE renders and exporting `KHR_texture_transform` in glTF 2.0.
    """
    mat = bpy.data.materials.new(name=mat_name)
    mat.use_nodes = True
    tree = mat.node_tree
    nodes = tree.nodes
    links = tree.links

    bsdf = nodes.get("Principled BSDF")
    if bsdf is None:
        bsdf = nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.inputs["Roughness"].default_value = float(roughness)
    bsdf.inputs["Metallic"].default_value = float(metallic)

    uv_node = nodes.new("ShaderNodeTexCoord")
    mapping = nodes.new("ShaderNodeMapping")
    tex_node = nodes.new("ShaderNodeTexImage")
    tex_node.image = image
    tex_node.extension = "CLIP"

    x0, y0, x1, y1 = rect_top_down
    scale_u = (x1 - x0) / atlas_w
    scale_v = (y1 - y0) / atlas_h
    loc_u = x0 / atlas_w
    loc_v = (atlas_h - y1) / atlas_h

    mapping.inputs["Location"].default_value = (float(loc_u), float(loc_v), 0.0)
    mapping.inputs["Scale"].default_value = (float(scale_u), float(scale_v), 1.0)

    links.new(uv_node.outputs["UV"], mapping.inputs["Vector"])
    links.new(mapping.outputs["Vector"], tex_node.inputs["Vector"])
    links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])

    if emission_strength > 0.0:
        if "Emission Color" in bsdf.inputs:
            links.new(tex_node.outputs["Color"], bsdf.inputs["Emission Color"])
        elif "Emission" in bsdf.inputs:
            links.new(tex_node.outputs["Color"], bsdf.inputs["Emission"])
        if "Emission Strength" in bsdf.inputs:
            bsdf.inputs["Emission Strength"].default_value = float(emission_strength)

    return mat


def generate_panel_atlas_placeholder_image(out_dir: Path) -> bpy.types.Image:
    """Create a tiny 16x16 unbaked placeholder image (`cockpit_panel_atlas`) for GLB export.

    All 19 `gauge_face_*`, `display_face_*`, and `compass_window_quad` materials reference their
    exact sub-rectangle of the 2048x2048 live `vello` panel atlas (`COCKPIT_ATLAS_RECTS`) via
    `KHR_texture_transform` without baking a static 2048x2048 gauge texture into `trainer180_cockpit.glb`.
    """
    canvas = PixelCanvas(16, 16, bg_rgb=(17, 20, 24))
    png_path = out_dir / "cockpit_panel_atlas_placeholder.png"
    return canvas.save_to_blender_image("cockpit_panel_atlas", png_path)


def apply_live_atlas_preview_for_renders(assets_root: Optional[str], out_dir: Path) -> None:
    """Swap in `$VFS_ASSETS_OUT/avionics-captures/cockpit-atlas-2048.png` after GLB export for offline EEVEE renders."""
    candidates: List[Path] = []
    if assets_root:
        candidates.append(Path(assets_root) / "avionics-captures" / "cockpit-atlas-2048.png")
    candidates.append(out_dir.parent / "avionics-captures" / "cockpit-atlas-2048.png")
    for cand in candidates:
        if cand.is_file():
            img = bpy.data.images.load(str(cand), check_existing=True)
            img.pack()
            for mesh_name in COCKPIT_ATLAS_RECTS:
                mat = bpy.data.materials.get(f"mat_{mesh_name}")
                if mat and mat.use_nodes and mat.node_tree:
                    for node in mat.node_tree.nodes:
                        if node.type == "TEX_IMAGE":
                            node.image = img
            return


def build_instrument_and_placard_materials(
    assets_root: Optional[str],
    out_dir: Path,
) -> Dict[str, bpy.types.Material]:
    """Build per-instrument/display materials mapped to `COCKPIT_ATLAS_RECTS` and per-placard materials."""
    _ = assets_root
    out: Dict[str, bpy.types.Material] = {}
    atlas_placeholder = generate_panel_atlas_placeholder_image(out_dir)

    for mesh_name, rect in COCKPIT_ATLAS_RECTS.items():
        is_display = mesh_name.startswith("display_face_")
        out[mesh_name] = make_mapped_subrect_material(
            mat_name=f"mat_{mesh_name}",
            image=atlas_placeholder,
            atlas_w=COCKPIT_ATLAS_SIZE,
            atlas_h=COCKPIT_ATLAS_SIZE,
            rect_top_down=rect,
            roughness=0.16 if is_display else 0.22,
            metallic=0.0,
            emission_strength=0.0,
        )

    placard_img = generate_cockpit_placards_image(out_dir)
    for plac_key, prect in PLACARD_RECTS.items():
        out[f"placard_{plac_key}"] = make_mapped_subrect_material(
            mat_name=f"mat_placard_{plac_key}",
            image=placard_img,
            atlas_w=float(PLACARD_ATLAS_W),
            atlas_h=float(PLACARD_ATLAS_H),
            rect_top_down=(float(prect[0]), float(prect[1]), float(prect[2]), float(prect[3])),
            roughness=0.48,
            metallic=0.08,
            emission_strength=0.08,
        )

    # Coated instrument lens glass
    out["instrument_glass"] = make_pbr_material(
        "instrument_glass",
        "#1B2630",
        roughness=0.06,
        metallic=0.0,
        alpha=0.11,
        coat_weight=0.90,
    )
    out["dome_flood_warm"] = make_pbr_material(
        "dome_flood_warm",
        "#FFF3D6",
        roughness=0.18,
        metallic=0.0,
        emission_hex="#FFDF9E",
        emission_strength=2.2,
    )
    out["dome_flood_red"] = make_pbr_material(
        "dome_flood_red",
        "#D93829",
        roughness=0.20,
        metallic=0.0,
        emission_hex="#FF3B28",
        emission_strength=1.8,
    )
    let_unused = hex_to_rgba("#000000")
    _ = let_unused
    return out
