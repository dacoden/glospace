#!/usr/bin/env python3
# Copyright (c) 2026 dacoden
# SPDX-License-Identifier: MPL-2.0
"""Draw the ink illustration used by the ISO 75% device card.

Original project art. Every line is computed here from the key positions that the
editor already draws (crates/glospace-ui/src/keyboard/surface.rs). No photograph,
render, tracing or vendor file is read. Needs pycairo. Writes one grayscale PNG with
a transparent background: black is ink, white is paper. The app tints both.

    python3 scripts/artwork/gmmk3_pro_he_75_iso.py crates/glospace-ui/assets/gmmk3-pro-he-75-iso.png
"""
import math
import random
import sys

import cairo

WIDTH, SUPERSAMPLE, MARGIN = 880, 3, 10
CASE = (-0.62, -0.62, 16.86, 6.98)  # left, back, right, front in key units
DECK, BASE = 0.0, -0.95
CAP_HEIGHT = 0.56

# Camera: in front of the keyboard, toward its right side, looking down.
YAW, PITCH, DISTANCE = math.radians(17), math.radians(37), 27.0
CENTER = (8.1, 3.2, -0.2)


def project(p):
    x, y, z = p[0] - CENTER[0], p[1] - CENTER[1], p[2] - CENTER[2]
    u = x * math.cos(YAW) - y * math.sin(YAW)
    v = x * math.sin(YAW) + y * math.cos(YAW)  # positive toward the viewer
    depth = DISTANCE - v * math.cos(PITCH) - z * math.sin(PITCH)
    scale = DISTANCE / depth
    return u * scale, (v * math.sin(PITCH) - z * math.cos(PITCH)) * scale


def nearness(x, y):
    return x * math.sin(YAW) + y * math.cos(YAW)


def rounded(corners, radius, steps=4):
    """Round a closed polygon given in clockwise order."""
    out = []
    for i, (cx, cy) in enumerate(corners):
        ends = []
        for nx, ny in (corners[i - 1], corners[(i + 1) % len(corners)]):
            length = math.hypot(nx - cx, ny - cy)
            r = min(radius, length / 2)
            ends.append((cx + (nx - cx) * r / length, cy + (ny - cy) * r / length))
        (ax, ay), (bx, by) = ends
        for s in range(steps + 1):
            t = s / steps
            out.append(((1 - t) ** 2 * ax + 2 * t * (1 - t) * cx + t * t * bx,
                        (1 - t) ** 2 * ay + 2 * t * (1 - t) * cy + t * t * by))
    return out


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def inset(corners, d):
    """Move each axis-aligned corner inward by d."""
    n, out = len(corners), []
    for i, (x, y) in enumerate(corners):
        (px, py), (nx, ny) = corners[i - 1], corners[(i + 1) % n]
        a = (math.copysign(1, x - px) if x != px else 0, math.copysign(1, y - py) if y != py else 0)
        b = (math.copysign(1, nx - x) if nx != x else 0, math.copysign(1, ny - y) if ny != y else 0)
        # The inward normal of a clockwise edge (dx, dy) is (-dy, dx).
        out.append((x + d * (-a[1] - b[1]), y + d * (a[0] + b[0])))
    return out


def keys():
    """Outline of every switch position on the wired ISO 75% layout."""
    def row(y, x, widths):
        for w in widths:
            yield rect(x + 0.04, y + 0.04, x + w - 0.04, y + 0.96)
            x += w
    yield from row(0, 0, [1])
    for start in (1.25, 5.5, 9.75):
        yield from row(0, start, [1] * 4)
    yield from row(1.3, 0, [1] * 13 + [2])
    yield from row(2.3, 0, [1.5] + [1] * 12)
    yield [(13.54, 2.34), (14.96, 2.34), (14.96, 4.26), (13.79, 4.26), (13.79, 3.26), (13.54, 3.26)]
    yield from row(3.3, 0, [1.75] + [1] * 12)
    yield from row(4.3, 0, [1.25] + [1] * 11 + [1.75])
    yield from row(5.3, 0, [1.25] * 3 + [6.25] + [1] * 3)
    yield from row(4.3, 14.2, [1])
    yield from row(5.3, 13.2, [1] * 3)
    for y in (1.3, 2.3, 3.3, 4.3):
        yield from row(y, 15.2, [1])


class Pen:
    def __init__(self, ctx):
        self.ctx, self.rng = ctx, random.Random(75)

    def path(self, points, close=True):
        self.ctx.new_path()
        for p in points:
            self.ctx.line_to(*project(p))
        if close:
            self.ctx.close_path()

    def shape(self, points, fill=1.0, width=0.035):
        self.path(points)
        self.ctx.set_source_rgba(fill, fill, fill, 1)
        self.ctx.fill_preserve()
        self.ctx.set_source_rgba(0, 0, 0, 1)
        self.ctx.set_line_width(width)
        self.ctx.stroke()

    def line(self, a, b, width):
        """A tapered pen stroke: full weight at the start, lifted at the end."""
        (ax, ay), (bx, by) = project(a), project(b)
        length = math.hypot(bx - ax, by - ay) or 1
        nx, ny = -(by - ay) / length * width / 2, (bx - ax) / length * width / 2
        self.ctx.new_path()
        for x, y in ((ax + nx, ay + ny), (ax - nx, ay - ny),
                     (bx - nx * 0.25, by - ny * 0.25), (bx + nx * 0.25, by + ny * 0.25)):
            self.ctx.line_to(x, y)
        self.ctx.close_path()
        self.ctx.set_source_rgba(0, 0, 0, 1)
        self.ctx.fill()

    def hatch(self, a, b, c, d, spacing, width, reach=(0.75, 1.0), slant=0.0):
        """Hatch quad a-b (top edge) to d-c (bottom edge), falling from the top."""
        count = max(2, int(math.dist(a, b) / spacing))
        mix = lambda p, q, t: tuple(p[i] + (q[i] - p[i]) * t for i in range(3))
        for i in range(1, count):
            t = (i + self.rng.uniform(-0.18, 0.18)) / count
            low = min(1, max(0, t + slant))
            top = mix(a, b, t)
            self.line(top, mix(top, mix(d, c, low), self.rng.uniform(*reach)), width)


def walls(pen, lower, upper, z0, z1, shade, outline=0.05):
    """Inked side faces that point toward the camera, far ones first."""
    n = len(lower)
    faces = []
    for i in range(n):
        j = (i + 1) % n
        dx, dy = lower[j][0] - lower[i][0], lower[j][1] - lower[i][1]
        if nearness(dy, -dx) > 1e-9:
            faces.append((nearness(lower[i][0] + lower[j][0], lower[i][1] + lower[j][1]), i, j))
    quads = [((*upper[i], z1), (*upper[j], z1), (*lower[j], z0), (*lower[i], z0))
             for _, i, j in sorted(faces)]
    # A wide ink pass first leaves one outline around the joined faces.
    for quad in quads:
        pen.path(quad)
        pen.ctx.set_source_rgba(0, 0, 0, 1)
        pen.ctx.set_line_width(outline * 2)
        pen.ctx.stroke()
    for quad in quads:
        pen.path(quad)
        pen.ctx.set_source_rgba(1, 1, 1, 1)
        pen.ctx.fill_preserve()
        pen.ctx.set_line_width(0.012)
        pen.ctx.stroke()
    for quad in quads:
        shade(*quad)


def loop(points, z):
    return [(x, y, z) for x, y in points]


def draw_case(pen):
    x0, y0, x1, y1 = CASE
    outline = rounded(rect(x0, y0, x1, y1), 0.55, 7)
    foot = rounded(rect(x0 + 0.12, y0 + 0.12, x1 - 0.12, y1 - 0.12), 0.5, 7)
    # Spotted-black contact shadow, offset away from the light.
    shadow = [(x - 0.12, y + 0.42) for x, y in rounded(rect(x0 + .3, y0, x1 - .1, y1), 0.8, 7)]
    pen.path(loop(shadow, BASE - 0.12))
    pen.ctx.set_source_rgba(0, 0, 0, 1)
    pen.ctx.fill()

    def shade(a, b, c, d):
        side = abs(a[0] - b[0]) < 0.2
        pen.hatch(a, b, c, d, 0.15 if side else 0.27, 0.045,
                  (0.75, 1.0) if side else (0.25, 0.8))
    walls(pen, foot, outline, BASE, DECK, shade, 0.07)
    pen.shape(loop(outline, DECK), 1.0, 0.075)
    pen.shape(loop(rounded(rect(-0.12, -0.12, 16.34, 6.42), 0.2), DECK), 0.0, 0.03)
    # The light strips along both short sides.
    for x in (-0.42, 16.53):
        pen.shape(loop(rounded(rect(x, 0.15, x + 0.13, 6.15), 0.06), DECK), 1.0, 0.032)


def draw_cap(pen, outline):
    # Both loops need the same vertex count so the walls pair up.
    lower = rounded(outline, 0.08, 3)
    top = rounded(inset(outline, 0.11), 0.13, 3)
    back = min(y for _, y in outline)
    lift = CAP_HEIGHT + 0.05 * (3 - min(5, back)) / 3

    def shade(a, b, c, d):
        if math.dist(a, b) < 0.25:
            return
        side = abs(a[0] - b[0]) < 0.05
        pen.hatch(a, b, c, d, 0.10 if side else 0.24, 0.036,
                  (0.85, 1.0) if side else (0.3, 0.65))
    walls(pen, lower, top, 0.02, lift, shade, 0.032)
    pen.shape(loop(top, lift), 1.0, 0.045)


def draw_badge(pen):
    outline = rect(14.04, 0.04, 14.96, 0.96)
    draw_cap(pen, outline)
    lift = CAP_HEIGHT + 0.05
    for r, fill in ((0.25, 0.0), (0.12, 1.0)):
        pen.shape(loop([(14.5 - r, 0.5), (14.5, 0.5 - r), (14.5 + r, 0.5), (14.5, 0.5 + r)], lift),
                  fill, 0.02)


def draw_knob(pen):
    cx, cy, steps = 15.70, 0.5, 48
    ring = lambda r: [(cx + r * math.cos(2 * math.pi * i / steps),
                       cy + r * math.sin(2 * math.pi * i / steps)) for i in range(steps)]
    lower, upper = ring(0.5), ring(0.46)

    def knurl(a, b, c, d):
        pen.line(a, d, 0.034)
    walls(pen, lower, upper, 0.02, 0.95, knurl)
    pen.shape(loop(upper, 0.95), 1.0, 0.05)
    pen.shape(loop(ring(0.35), 0.96), 1.0, 0.022)
    for i in range(5):  # a small brushed-metal glint
        r = 0.09 + i * 0.05
        pen.path(loop([(cx + r * math.cos(a), cy + r * math.sin(a))
                       for a in (math.radians(200 + s * 8) for s in range(8))], 0.96), False)
        pen.ctx.set_line_width(0.018)
        pen.ctx.stroke()


def draw(ctx):
    ctx.set_line_join(cairo.LINE_JOIN_ROUND)
    ctx.set_line_cap(cairo.LINE_CAP_ROUND)
    pen = Pen(ctx)
    draw_case(pen)
    # ISO Enter reaches behind the key to its left, so rank it by its upper half.
    front = lambda k: nearness(14.96, 3.26) if len(k) == 6 else max(nearness(*c) for c in k)
    parts = [(front(k), lambda k=k: draw_cap(pen, k)) for k in keys()]
    parts.append((nearness(14.04, 0.96), lambda: draw_badge(pen)))
    parts.append((nearness(15.70, 1.0), lambda: draw_knob(pen)))
    # Paint from the far side toward the camera.
    for _, paint in sorted(parts, key=lambda p: p[0]):
        paint()


def main(path):
    recording = cairo.RecordingSurface(cairo.CONTENT_COLOR_ALPHA, None)
    draw(cairo.Context(recording))
    x, y, w, h = recording.ink_extents()
    big = WIDTH * SUPERSAMPLE
    scale = (big - 2 * MARGIN * SUPERSAMPLE) / w
    height = math.ceil((h * scale + 2 * MARGIN * SUPERSAMPLE) / SUPERSAMPLE)
    large = cairo.ImageSurface(cairo.FORMAT_ARGB32, big, height * SUPERSAMPLE)
    ctx = cairo.Context(large)
    ctx.translate(MARGIN * SUPERSAMPLE - x * scale, MARGIN * SUPERSAMPLE - y * scale)
    ctx.scale(scale, scale)
    draw(ctx)
    small = cairo.ImageSurface(cairo.FORMAT_ARGB32, WIDTH, height)
    ctx = cairo.Context(small)
    ctx.scale(1 / SUPERSAMPLE, 1 / SUPERSAMPLE)
    ctx.set_source_surface(large)
    ctx.get_source().set_filter(cairo.FILTER_BEST)
    ctx.paint()
    small.write_to_png(path)
    keep_pixels_only(path)
    print(f"{path}: {WIDTH}x{height}")


def keep_pixels_only(path):
    """Drop optional PNG chunks such as the background color cairo adds."""
    with open(path, "rb") as f:
        data = f.read()
    kept, at = data[:8], 8
    while at < len(data):
        end = at + 12 + int.from_bytes(data[at:at + 4], "big")
        if data[at + 4:at + 8] in (b"IHDR", b"IDAT", b"IEND"):
            kept += data[at:end]
        at = end
    with open(path, "wb") as f:
        f.write(kept)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
