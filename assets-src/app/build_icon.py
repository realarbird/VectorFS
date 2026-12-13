#!/usr/bin/env python3
"""Generate VectorFS native application icons (icon.png, icon.icns, icon.ico).

Renders a 4x supersampled (4096x4096 -> downsampled with Lanczos) machined cockpit
attitude-indicator emblem rooted in VectorFS's visual language (docs/design/ui.md):
  - Anodized matte charcoal housing (#1B2024 / #14181C) with countersunk corner screws
  - Sectional-chart zenith sky blue (#1F4F8F) and warm topographic earth (#54412E)
  - Warm uncoated POH paper markings (#F2EFE6): horizon line, pitch ladder, bank arc
  - FAA signage yellow (#F2C230) delta reference aircraft & zenith roll pointer
  - Subtle curved sapphire glass highlight and recessed inner bezel shadow

Outputs:
  assets-src/app/icon.png   - 1024x1024 master RGBA PNG (macOS squircle framing)
  assets-src/app/icon.icns  - Multi-resolution Apple ICNS (16..1024, @1x and @2x)
  assets-src/app/icon.ico   - Multi-resolution Windows ICO (16..256, tight framing)
"""

from __future__ import annotations

import argparse
import io
import math
import pathlib
import struct
from PIL import Image, ImageChops, ImageDraw, ImageFilter

# VectorFS palette anchors (docs/design/ui.md)
NIGHT_DEEP = (17, 20, 24)          # #111418
PAPER = (242, 239, 230)            # #F2EFE6
SIGN_YELLOW = (242, 194, 48)       # #F2C230
SIGN_YELLOW_HI = (255, 224, 118)   # crisp top specular highlight
SIGN_BLACK = (24, 28, 32)          # crisp dark bezel casing
SKY_TOP = (18, 49, 95)             # zenith sectional-chart blue
SKY_HORIZON = (46, 104, 168)       # luminous atmospheric horizon lift
GROUND_HORIZON = (106, 78, 50)     # warm topographic umber
GROUND_BOTTOM = (52, 38, 26)       # deep earth


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def lerp_rgb(c0: tuple[int, int, int], c1: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    t = max(0.0, min(1.0, t))
    return (
        int(round(lerp(c0[0], c1[0], t))),
        int(round(lerp(c0[1], c1[1], t))),
        int(round(lerp(c0[2], c1[2], t))),
    )


def squircle_polygon(
    cx: float, cy: float, half: float, exponent: float = 4.8, steps: int = 360
) -> list[tuple[float, float]]:
    """Continuous-curvature superellipse matching macOS Big Sur+ icon geometry."""
    pts: list[tuple[float, float]] = []
    inv_n = 2.0 / exponent
    for i in range(steps):
        theta = (2.0 * math.pi * i) / steps
        ct = math.cos(theta)
        st = math.sin(theta)
        x = cx + half * math.copysign(abs(ct) ** inv_n, ct)
        y = cy + half * math.copysign(abs(st) ** inv_n, st)
        pts.append((x, y))
    return pts


def vertical_gradient(size: int, c_top: tuple[int, int, int], c_bot: tuple[int, int, int]) -> Image.Image:
    strip = Image.new("RGBA", (1, size))
    px = strip.load()
    denom = max(1, size - 1)
    for y in range(size):
        r, g, b = lerp_rgb(c_top, c_bot, y / denom)
        px[0, y] = (r, g, b, 255)
    return strip.resize((size, size), Image.Resampling.NEAREST)


def offset_polygon(pts: list[tuple[float, float]], offset: float) -> list[tuple[float, float]]:
    """Expand (offset > 0) or contract (offset < 0) a closed polygon cleanly via exact mitered normals.

    Assumes vertices are ordered clockwise in screen space (Y down). Positive offset pushes
    outward without Pillow's square-cap corner notches.
    """
    n = len(pts)
    # Determine winding (signed area in screen coords: > 0 means clockwise)
    area2 = 0.0
    for i in range(n):
        x0, y0 = pts[i]
        x1, y1 = pts[(i + 1) % n]
        area2 += x0 * y1 - x1 * y0
    sign = 1.0 if area2 >= 0.0 else -1.0

    # Compute unit outward normals for each edge
    normals: list[tuple[float, float]] = []
    for i in range(n):
        x0, y0 = pts[i]
        x1, y1 = pts[(i + 1) % n]
        ex, ey = x1 - x0, y1 - y0
        length = math.hypot(ex, ey) or 1.0
        # Clockwise edge (ex, ey) has outward normal (ey, -ex) in Y-down screen coords
        nx = sign * (ey / length)
        ny = sign * (-ex / length)
        normals.append((nx, ny))

    out: list[tuple[float, float]] = []
    for i in range(n):
        n_prev = normals[(i - 1) % n]
        n_curr = normals[i]
        bx = n_prev[0] + n_curr[0]
        by = n_prev[1] + n_curr[1]
        denom = n_prev[0] * bx + n_prev[1] * by
        if abs(denom) < 1e-4:
            mx, my = n_curr[0] * offset, n_curr[1] * offset
        else:
            scale = offset / denom
            # Clamp extreme acute miters gracefully
            miter_len = math.hypot(bx * scale, by * scale)
            max_miter = abs(offset) * 2.4
            if miter_len > max_miter:
                scale *= max_miter / miter_len
            mx, my = bx * scale, by * scale
        out.append((pts[i][0] + mx, pts[i][1] + my))
    return out


def draw_screw(draw: ImageDraw.ImageDraw, cx: float, cy: float, radius: float, slot_angle_deg: float) -> None:
    """Subtle countersunk machined instrument bezel screw."""
    draw.ellipse(
        (cx - radius * 1.18, cy - radius * 1.18, cx + radius * 1.18, cy + radius * 1.18),
        fill=(11, 14, 17, 255),
    )
    draw.ellipse(
        (cx - radius, cy - radius - radius * 0.08, cx + radius, cy + radius - radius * 0.08),
        fill=(72, 80, 88, 255),
    )
    draw.ellipse(
        (cx - radius * 0.94, cy - radius * 0.94, cx + radius * 0.94, cy + radius * 0.94),
        fill=(37, 43, 49, 255),
    )
    ang = math.radians(slot_angle_deg)
    dx = math.cos(ang) * radius * 0.70
    dy = math.sin(ang) * radius * 0.70
    draw.line((cx - dx, cy - dy, cx + dx, cy + dy), fill=(14, 17, 20, 255), width=max(2, int(round(radius * 0.24))))


def render_icon(canvas_size: int = 1024, macos_margin: bool = True) -> Image.Image:
    """Render the VectorFS icon at 4x supersampling and downsample cleanly."""
    ss = 4
    s = canvas_size * ss
    cx = s * 0.5
    cy = s * 0.5

    # macOS Big Sur+ standard icon body is ~824/1024 of canvas; Windows fills ~925/1024.
    body_frac = 0.805 if macos_margin else 0.925
    half = (s * body_frac) * 0.5
    body_poly = squircle_polygon(cx, cy, half, exponent=4.8)

    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    # 1. Soft exterior dock shadow (macOS only)
    if macos_margin:
        shadow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        sd = ImageDraw.Draw(shadow_layer)
        sd.polygon(squircle_polygon(cx, cy + s * 0.015, half * 0.992, exponent=4.8), fill=(0, 0, 0, 118))
        shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=s * 0.022))
        img = Image.alpha_composite(img, shadow_layer)

    # 2. Machined matte-charcoal housing body with directional top-rim highlight
    body_mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(body_mask).polygon(body_poly, fill=255)

    housing = vertical_gradient(s, (41, 47, 54), NIGHT_DEEP)

    # Directional rim highlight: bright anodized sheen at top, fading cleanly into dark bottom
    rim_mask = Image.new("L", (s, s), 0)
    rm = ImageDraw.Draw(rim_mask)
    rm.polygon(body_poly, fill=255)
    rm.polygon(squircle_polygon(cx, cy, half - s * 0.0055, exponent=4.8), fill=0)

    rim_grad = Image.new("RGBA", (1, s))
    rgpx = rim_grad.load()
    y_top = cy - half
    y_span = max(1.0, half * 2.0)
    for y in range(s):
        t = max(0.0, min(1.0, (y - y_top) / y_span))
        # Strong crisp highlight near top edge, gentle side sheen, dark grounding at bottom
        if t < 0.35:
            alpha = int(round(lerp(135, 38, t / 0.35)))
            rgpx[0, y] = (145, 156, 168, alpha)
        else:
            alpha = int(round(lerp(38, 12, (t - 0.35) / 0.65)))
            rgpx[0, y] = (88, 96, 106, alpha)
    rim_layer = rim_grad.resize((s, s), Image.Resampling.NEAREST)
    rim_layer.putalpha(ImageChops.multiply(rim_layer.getchannel("A"), rim_mask))
    housing = Image.alpha_composite(housing, rim_layer)

    # Four subtle corner instrument screws
    hd = ImageDraw.Draw(housing)
    screw_off = half * 0.725
    screw_r = half * 0.066
    for sx, sy, ang in [
        (cx - screw_off, cy - screw_off, 38.0),
        (cx + screw_off, cy - screw_off, -28.0),
        (cx - screw_off, cy + screw_off, -42.0),
        (cx + screw_off, cy + screw_off, 24.0),
    ]:
        draw_screw(hd, sx, sy, screw_r, ang)

    housing.putalpha(body_mask)
    img = Image.alpha_composite(img, housing)

    # 3. Chamfered circular instrument bezel
    dial_r = half * 0.785
    bezel_outer = dial_r * 1.092
    bezel_mid = dial_r * 1.044

    bezel_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bz = ImageDraw.Draw(bezel_layer)
    bz.ellipse((cx - bezel_outer, cy - bezel_outer, cx + bezel_outer, cy + bezel_outer), fill=(10, 12, 15, 255))

    bezel_grad = vertical_gradient(s, (104, 114, 124), (32, 37, 43))
    ring_mask = Image.new("L", (s, s), 0)
    rm = ImageDraw.Draw(ring_mask)
    rm.ellipse((cx - bezel_mid, cy - bezel_mid, cx + bezel_mid, cy + bezel_mid), fill=255)
    rm.ellipse((cx - dial_r, cy - dial_r, cx + dial_r, cy + dial_r), fill=0)
    bezel_grad.putalpha(ring_mask)
    bezel_layer = Image.alpha_composite(bezel_layer, bezel_grad)

    bz = ImageDraw.Draw(bezel_layer)
    bz.ellipse((cx - dial_r, cy - dial_r, cx + dial_r, cy + dial_r), outline=(14, 17, 20, 255), width=max(3, int(s * 0.005)))
    img = Image.alpha_composite(img, bezel_layer)

    # 4. Attitude sphere (sky + ground + pitch ladder + horizon line)
    dial_size = int(math.ceil(dial_r * 2.2))
    if dial_size % 2 == 1:
        dial_size += 1
    dc = dial_size * 0.5
    sphere_strip = Image.new("RGBA", (1, dial_size), (0, 0, 0, 255))
    spx = sphere_strip.load()
    half_h = dial_size // 2
    for y in range(dial_size):
        if y < half_h:
            t = y / max(1, half_h - 1)
            rgb = lerp_rgb(SKY_TOP, SKY_HORIZON, t ** 1.45)
        else:
            t = (y - half_h) / max(1, dial_size - half_h - 1)
            rgb = lerp_rgb(GROUND_HORIZON, GROUND_BOTTOM, t ** 0.85)
        spx[0, y] = (rgb[0], rgb[1], rgb[2], 255)
    sphere = sphere_strip.resize((dial_size, dial_size), Image.Resampling.NEAREST)

    sd = ImageDraw.Draw(sphere)
    # Crisp horizon line in warm POH paper white
    h_thick = max(4, int(round(dial_r * 0.042)))
    sd.line((0, dc, dial_size, dc), fill=(*PAPER, 255), width=h_thick)

    # Clean pitch ladder (+10, +20, -10, -20 deg)
    pitch_step = dial_r * 0.24
    bar_thick = max(3, int(round(dial_r * 0.032)))
    for mult, half_w_frac in [
        (-2.0, 0.24),
        (-1.0, 0.145),
        (1.0, 0.145),
        (2.0, 0.24),
    ]:
        py = dc + mult * pitch_step
        hw = dial_r * half_w_frac
        sd.line((dc - hw, py, dc + hw, py), fill=(*PAPER, 236), width=bar_thick)

    dial_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    dial_layer.paste(sphere, (int(round(cx - dc)), int(round(cy - dc))))

    # 5. Fixed bank-angle index ticks & zenith roll pointer inside upper bezel
    dd = ImageDraw.Draw(dial_layer)
    tick_outer = dial_r * 0.94
    for deg in (-60, -45, -30, -20, -10, 10, 20, 30, 45, 60):
        ang = math.radians(deg - 90.0)
        is_major = abs(deg) in (30, 60)
        inner = dial_r * (0.785 if is_major else 0.83)
        w = max(3, int(round(dial_r * (0.034 if is_major else 0.022))))
        x0 = cx + math.cos(ang) * inner
        y0 = cy + math.sin(ang) * inner
        x1 = cx + math.cos(ang) * tick_outer
        y1 = cy + math.sin(ang) * tick_outer
        dd.line((x0, y0, x1, y1), fill=(*PAPER, 235), width=w)

    # Top zenith roll index triangle (signage yellow with mitered dark casing)
    tri_pts = [
        (cx - dial_r * 0.086, cy - dial_r * 0.952),
        (cx + dial_r * 0.086, cy - dial_r * 0.952),
        (cx, cy - dial_r * 0.772),
    ]
    casing_w = dial_r * 0.026
    dd.polygon(offset_polygon(tri_pts, casing_w * 0.75), fill=(*SIGN_BLACK, 235))
    dd.polygon(tri_pts, fill=(*SIGN_YELLOW, 255))

    # 6. Fixed miniature aircraft symbol — FAA Signage Yellow (#F2C230) with exact mitered dark casing
    wing_outer = dial_r * 0.67
    wing_inner = dial_r * 0.305
    wing_t = dial_r * 0.070

    # Left & right reference wing bars (exact clockwise polygons -> clean mitered outer casing)
    left_wing = [
        (cx - wing_outer, cy - wing_t * 0.5),
        (cx - wing_inner, cy - wing_t * 0.5),
        (cx - wing_inner, cy + wing_t * 1.48),
        (cx - wing_inner - wing_t * 1.02, cy + wing_t * 1.48),
        (cx - wing_inner - wing_t * 1.02, cy + wing_t * 0.5),
        (cx - wing_outer, cy + wing_t * 0.5),
    ]
    right_wing = [
        (cx + wing_inner, cy - wing_t * 0.5),
        (cx + wing_outer, cy - wing_t * 0.5),
        (cx + wing_outer, cy + wing_t * 0.5),
        (cx + wing_inner + wing_t * 1.02, cy + wing_t * 0.5),
        (cx + wing_inner + wing_t * 1.02, cy + wing_t * 1.48),
        (cx + wing_inner, cy + wing_t * 1.48),
    ]
    for poly in (left_wing, right_wing):
        dd.polygon(offset_polygon(poly, casing_w), fill=(*SIGN_BLACK, 255))
        dd.polygon(poly, fill=(*SIGN_YELLOW, 255))

    # Central delta chevron (exact clockwise polygon -> razor-sharp mitered casing, zero notched tips)
    chev_w = dial_r * 0.258
    chev_h = dial_r * 0.168
    chev_notch = dial_r * 0.082
    chev_pts = [
        (cx, cy - dial_r * 0.022),
        (cx + chev_w, cy + chev_h),
        (cx + chev_w * 0.66, cy + chev_h),
        (cx, cy + chev_notch),
        (cx - chev_w * 0.66, cy + chev_h),
        (cx - chev_w, cy + chev_h),
    ]
    dd.polygon(offset_polygon(chev_pts, casing_w), fill=(*SIGN_BLACK, 255))
    dd.polygon(chev_pts, fill=(*SIGN_YELLOW, 255))

    # Subtle top bevel facet on central delta chevron
    facet_pts = [
        (cx, cy - dial_r * 0.022),
        (cx + chev_w * 0.90, cy + chev_h * 0.91),
        (cx + chev_w * 0.78, cy + chev_h * 0.91),
        (cx, cy + dial_r * 0.015),
        (cx - chev_w * 0.78, cy + chev_h * 0.91),
        (cx - chev_w * 0.90, cy + chev_h * 0.91),
    ]
    dd.polygon(facet_pts, fill=(*SIGN_YELLOW_HI, 120))

    # 7. Recessed inner bezel shadow + silky curved anti-reflective sapphire glass highlight
    inner_shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    isd = ImageDraw.Draw(inner_shadow)
    isd.ellipse(
        (cx - dial_r * 1.02, cy - dial_r * 1.02, cx + dial_r * 1.02, cy + dial_r * 1.02),
        outline=(0, 0, 0, 175),
        width=int(round(dial_r * 0.095)),
    )
    inner_shadow = inner_shadow.filter(ImageFilter.GaussianBlur(radius=dial_r * 0.045))
    dial_layer = Image.alpha_composite(dial_layer, inner_shadow)

    # Soft elliptical upper-left dome specular (feathered smoothly with no hard cutoff seam)
    gloss = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    gd = ImageDraw.Draw(gloss)
    gd.ellipse(
        (cx - dial_r * 0.76, cy - dial_r * 0.96, cx + dial_r * 0.42, cy - dial_r * 0.16),
        fill=(255, 255, 255, 24),
    )
    gloss = gloss.filter(ImageFilter.GaussianBlur(radius=dial_r * 0.16))
    dial_layer = Image.alpha_composite(dial_layer, gloss)

    # Clip dial strictly to circular aperture
    dial_mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(dial_mask).ellipse((cx - dial_r, cy - dial_r, cx + dial_r, cy + dial_r), fill=255)
    dial_layer.putalpha(ImageChops.darker(dial_layer.getchannel("A"), dial_mask))
    img = Image.alpha_composite(img, dial_layer)

    return img.resize((canvas_size, canvas_size), Image.Resampling.LANCZOS)


def encode_png(im: Image.Image) -> bytes:
    buf = io.BytesIO()
    im.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_icns(master_1024: Image.Image, path: pathlib.Path) -> None:
    """Write a standards-compliant Apple ICNS container with PNG-backed 1x/2x sizes."""
    specs = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),    # 16@2x
        (b"ic12", 64),    # 32@2x
        (b"ic13", 256),   # 128@2x
        (b"ic14", 512),   # 256@2x
    ]
    png_cache: dict[int, bytes] = {}
    chunks: list[bytes] = []
    for tag, px in specs:
        if px not in png_cache:
            resized = (
                master_1024 if px == master_1024.width else master_1024.resize((px, px), Image.Resampling.LANCZOS)
            )
            png_cache[px] = encode_png(resized)
        data = png_cache[px]
        chunks.append(struct.pack(">4sI", tag, len(data) + 8) + data)
    body = b"".join(chunks)
    path.write_bytes(struct.pack(">4sI", b"icns", len(body) + 8) + body)


def write_ico(master_win: Image.Image, path: pathlib.Path) -> None:
    """Write multi-resolution Windows ICO (16..256 px)."""
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master_win.save(path, format="ICO", sizes=sizes)


def build_preview_sheet(
    old_icon: pathlib.Path | None,
    new_mac: Image.Image,
    new_win: Image.Image,
    out_path: pathlib.Path,
) -> None:
    """Build a visual review sheet comparing old vs new across macOS light/dark and Windows sizes."""
    w, h = 1440, 960
    sheet = Image.new("RGBA", (w, h), (235, 238, 242, 255))
    d = ImageDraw.Draw(sheet)

    # Top: Light macOS desktop/dock; Bottom: Dark desktop/dock + Windows taskbar strip
    d.rectangle((0, 0, w, 400), fill=(235, 238, 242, 255))
    d.rectangle((0, 400, w, 740), fill=(24, 28, 34, 255))
    d.rectangle((0, 740, w, h), fill=(18, 22, 27, 255))
    d.line((0, 400, w, 400), fill=(110, 118, 128, 255), width=2)
    d.line((0, 740, w, 740), fill=(68, 76, 86, 255), width=2)

    # Left comparison column: Old Tauri vs New macOS icon (260x260 each)
    if old_icon and old_icon.exists():
        old_im = Image.open(old_icon).convert("RGBA").resize((260, 260), Image.Resampling.LANCZOS)
        sheet.alpha_composite(old_im, (52, 70))
        sheet.alpha_composite(old_im, (52, 440))
    mac_big = new_mac.resize((260, 260), Image.Resampling.LANCZOS)
    sheet.alpha_composite(mac_big, (356, 70))
    sheet.alpha_composite(mac_big, (356, 440))

    # Right columns: macOS Dock scale ladder (256, 128, 64, 32, 16)
    x = 690
    for sz in (256, 128, 64, 32, 16):
        im_m = new_mac.resize((sz, sz), Image.Resampling.LANCZOS)
        sheet.alpha_composite(im_m, (x, 200 - sz // 2))
        sheet.alpha_composite(im_m, (x, 570 - sz // 2))
        x += sz + 34

    # Bottom strip: Windows ICO tight-framed ladder (128, 64, 48, 32, 24, 16)
    wx = 690
    for sz in (128, 64, 48, 32, 24, 16):
        im_w = new_win.resize((sz, sz), Image.Resampling.LANCZOS)
        sheet.alpha_composite(im_w, (wx, 850 - sz // 2))
        wx += sz + 40

    # Windows large 160x160 sample on left of bottom strip
    sheet.alpha_composite(new_win.resize((160, 160), Image.Resampling.LANCZOS), (406, 770))

    sheet.convert("RGB").save(out_path, format="PNG")


def main() -> None:
    parser = argparse.ArgumentParser(description="Build VectorFS native app icons.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent,
        help="Output directory for icon.png, icon.icns, icon.ico",
    )
    parser.add_argument("--preview", type=pathlib.Path, default=None, help="Optional preview contact sheet PNG")
    parser.add_argument("--old-icon", type=pathlib.Path, default=None, help="Optional legacy icon PNG for side-by-side")
    args = parser.parse_args()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    mac_1024 = render_icon(1024, macos_margin=True)
    win_512 = render_icon(512, macos_margin=False)

    png_path = args.out_dir / "icon.png"
    icns_path = args.out_dir / "icon.icns"
    ico_path = args.out_dir / "icon.ico"

    mac_1024.save(png_path, format="PNG", optimize=True)
    write_icns(mac_1024, icns_path)
    write_ico(win_512, ico_path)

    print(f"wrote {png_path} ({png_path.stat().st_size} bytes)")
    print(f"wrote {icns_path} ({icns_path.stat().st_size} bytes)")
    print(f"wrote {ico_path} ({ico_path.stat().st_size} bytes)")

    if args.preview is not None:
        build_preview_sheet(args.old_icon, mac_1024, win_512, args.preview)
        print(f"wrote preview {args.preview}")


if __name__ == "__main__":
    main()
