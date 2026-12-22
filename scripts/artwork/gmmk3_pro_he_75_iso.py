#!/usr/bin/env python3
# Copyright (c) 2026 dacoden
# SPDX-License-Identifier: MPL-2.0
"""Draw the Bloom illustration used by the ISO 75% device card.

Original project art. The keyboard is computed from the key positions that the editor
already draws (crates/glospace-ui/src/keyboard/surface.rs). Brush strokes, branch,
blossoms and grain are computed too. No image, photograph or vendor file is read.
Needs pycairo and numpy. Writes two grayscale PNGs with transparent backgrounds: the
same drawing with dark ink for light cards and with pale ink for dark cards.

    python3 scripts/artwork/gmmk3_pro_he_75_iso.py crates/glospace-ui/assets
"""
import math
import os
import random
import struct
import sys
import zlib

import cairo
import numpy as np

NAME = "gmmk3-pro-he-75-iso"
WIDTH, HEIGHT, SUPERSAMPLE = 960, 568, 3
CASE = (-0.62, -0.62, 16.86, 6.98)  # left, back, right, front in key units
FLOOR = -1.0
CAP_HEIGHT = 0.50

# Camera: in front of the keyboard, toward its left side, looking down.
YAW, PITCH, TILT = math.radians(-23), math.radians(35), math.radians(6)
DISTANCE, CENTER = 60.0, (8.1, 3.2, 0.0)
SCALE, ORIGIN = 44.5, (478, 322)


def project(p, floor=False):
    """Key units to picture pixels. The deck is tilted, the floor is not."""
    x, y, z = p
    if not floor:
        back = CASE[3] - y
        y = CASE[3] - back * math.cos(TILT) + z * math.sin(TILT)
        z = back * math.sin(TILT) + z * math.cos(TILT)
    x, y, z = x - CENTER[0], y - CENTER[1], z - CENTER[2]
    u = x * math.cos(YAW) - y * math.sin(YAW)
    v = x * math.sin(YAW) + y * math.cos(YAW)  # positive toward the viewer
    depth = DISTANCE - v * math.cos(PITCH) - z * math.sin(PITCH)
    k = SCALE * DISTANCE / depth
    return ORIGIN[0] + u * k, ORIGIN[1] + (v * math.sin(PITCH) - z * math.cos(PITCH)) * k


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


def loop(points, z):
    return [(x, y, z) for x, y in points]


def gray(ctx, tone, alpha=1.0):
    ctx.set_source_rgba(tone, tone, tone, alpha)


def ramp(a, b, *stops):
    """Linear grayscale gradient between two picture points."""
    g = cairo.LinearGradient(*a, *b)
    for at, tone in stops:
        g.add_color_stop_rgba(at, tone, tone, tone, 1)
    return g


def depthwise(x, y0, y1, z, *stops):
    """Gradient from back to front whose bands stay parallel to the key rows."""
    (ax, ay), (bx, by), (cx, cy) = project((x, y0, z)), project((x, y1, z)), project((x + 1, y0, z))
    nx, ny = -(cy - ay), cx - ax
    k = ((bx - ax) * nx + (by - ay) * ny) / (nx * nx + ny * ny)
    return ramp((ax, ay), (ax + nx * k, ay + ny * k), *stops)


def trace(ctx, points, close=True):
    ctx.new_path()
    for p in points:
        ctx.line_to(*p)
    if close:
        ctx.close_path()


def spline(points, count):
    """Catmull-Rom curve through the points, evenly divided per span."""
    pts = [points[0], *points, points[-1]]
    out = []
    for i in range(count):
        t = i / (count - 1) * (len(points) - 1)
        k = min(int(t), len(points) - 2)
        t -= k
        a, b, c, d = pts[k:k + 4]
        out.append(tuple(0.5 * (2 * q + (r - p) * t + (2 * p - 5 * q + 4 * r - s) * t * t
                                + (3 * q - p - 3 * r + s) * t ** 3)
                         for p, q, r, s in zip(a, b, c, d)))
    return out


def normals(path):
    out = []
    for i in range(len(path)):
        (ax, ay), (bx, by) = path[max(i - 1, 0)], path[min(i + 1, len(path) - 1)]
        length = math.hypot(bx - ax, by - ay) or 1
        out.append((-(by - ay) / length, (bx - ax) / length))
    return out


class Scene:
    def __init__(self, ctx, night):
        self.ctx, self.night, self.rng = ctx, night, random.Random(75)
        # Free brushwork: soft black on light cards, soft white on dark ones.
        self.ink = 0.70 if night else 0.07

    # Brushwork -----------------------------------------------------------------

    def brush(self, points, width, bristles, dry=0.55, alpha=0.9):
        """A loaded brush whose bristles run dry one after another."""
        rng, ctx, steps = self.rng, self.ctx, 150
        path = spline(points, steps)
        side = normals(path)
        ctx.set_line_cap(cairo.LINE_CAP_BUTT)
        for b in range(bristles):
            across = (b + rng.uniform(-0.4, 0.4)) / bristles * 2 - 1
            start = abs(rng.gauss(0, 0.035)) + 0.05 * across * across
            end = 1 - abs(rng.gauss(0, 0.13)) - 0.25 * rng.random() * abs(across)
            wet = rng.uniform(dry - 0.3, dry + 0.35) - 0.45 * abs(across) ** 2
            wave, phase = rng.uniform(5, 17), rng.uniform(0, 6.3)
            thick = width * 2 / bristles * rng.uniform(1.2, 3.4)
            shade = alpha * rng.uniform(0.8, 1)
            for i in range(1, steps):
                t = i / steps
                if not start < t < end:
                    continue
                skip = 0.5 + 0.3 * math.sin(wave * t * 6.3 + phase) + 0.2 * math.sin(
                    wave * 2.7 * t * 6.3 + phase * 2)
                if skip < (t - wet) * 1.5:
                    continue
                swell = max(0.0, math.sin(math.pi * min(1, t * 1.15 + 0.12))) ** 0.6
                r = width * (0.35 + 0.65 * swell) * across
                a, c = path[i - 1], path[i]
                ctx.move_to(a[0] + side[i - 1][0] * r, a[1] + side[i - 1][1] * r)
                ctx.line_to(c[0] + side[i][0] * r, c[1] + side[i][1] * r)
                ctx.set_line_width(thick * (1 - 0.55 * t))
                gray(ctx, self.ink, shade * (1 - 0.2 * t))
                ctx.stroke()
        ctx.set_line_cap(cairo.LINE_CAP_ROUND)

    def spatter(self, x, y, spread, count, size):
        for _ in range(count):
            px, py = x + self.rng.gauss(0, spread), y + self.rng.gauss(0, spread * 0.45)
            r = size * self.rng.uniform(0.35, 1) ** 2
            self.ctx.save()
            self.ctx.translate(px, py)
            self.ctx.rotate(-0.5)
            self.ctx.scale(self.rng.uniform(1, 2.2), 1)
            self.ctx.arc(0, 0, r, 0, 7)
            self.ctx.restore()
            gray(self.ctx, self.ink, 0.9)
            self.ctx.fill()

    # Blossom -------------------------------------------------------------------

    def branch(self, points, thick, thin):
        rng, ctx, steps = self.rng, self.ctx, 60
        path = spline(points, steps)
        side = normals(path)
        width = [thick + (thin - thick) * (i / steps) ** 0.8 for i in range(steps)]
        rough = [[w * rng.uniform(0.82, 1.18) for w in width] for _ in range(2)]
        left = [(p[0] + n[0] * w, p[1] + n[1] * w) for p, n, w in zip(path, side, rough[0])]
        right = [(p[0] - n[0] * w, p[1] - n[1] * w) for p, n, w in zip(path, side, rough[1])]
        trace(ctx, left + right[::-1])
        gray(ctx, 0.58 if self.night else 0.09)
        ctx.fill_preserve()
        gray(ctx, 0.88 if self.night else 0.03)
        ctx.set_line_width(1.3)
        ctx.stroke()
        # Bark: short strokes along the grain, lit from above.
        for _ in range(int(sum(width) * 1.5)):
            i = rng.randrange(1, steps - 5)
            r = rng.uniform(-0.8, 0.8)
            trace(ctx, [(path[j][0] + side[j][0] * width[j] * r,
                         path[j][1] + side[j][1] * width[j] * r)
                        for j in range(i, i + rng.randrange(2, 5))], False)
            light = rng.random() < 0.45
            gray(ctx, (0.92 if light else 0.16) if self.night else (0.55 if light else 0.0), 0.75)
            ctx.set_line_width(rng.uniform(0.6, 1.3))
            ctx.stroke()

    def petal_path(self, length, width, notch=0.1):
        ctx = self.ctx
        ctx.new_path()
        ctx.move_to(0, 0)
        ctx.curve_to(-width * 0.5, -length * 0.25, -width * 0.75, -length * 0.85,
                     -width * 0.16, -length)
        ctx.line_to(0, -length * (1 - notch))
        ctx.line_to(width * 0.16, -length)
        ctx.curve_to(width * 0.75, -length * 0.85, width * 0.5, -length * 0.25, 0, 0)
        ctx.close_path()

    def outline(self, width):
        # Line weight stays even when the flower itself is tilted.
        self.ctx.save()
        self.ctx.identity_matrix()
        gray(self.ctx, 0.05)
        self.ctx.set_line_width(width * SUPERSAMPLE)
        self.ctx.stroke()
        self.ctx.restore()

    def blossom(self, x, y, size, turn=0.0, squash=1.0, lean=0.0):
        ctx, rng = self.ctx, self.rng
        ctx.save()
        ctx.translate(x, y)
        ctx.rotate(lean)
        ctx.scale(1, squash)
        ctx.rotate(turn)
        for k in range(5):
            ctx.save()
            ctx.rotate(k * math.tau / 5 + rng.uniform(-0.05, 0.05))
            self.petal_path(size, size * rng.uniform(0.84, 0.92), 0.13)
            ctx.set_source(ramp((0, 0), (0, -size), (0, 0.52), (0.35, 0.90), (0.6, 1), (1, 0.97)))
            ctx.fill_preserve()
            self.outline(1.9)
            for a in (-0.22, 0, 0.22):  # faint veins
                ctx.move_to(0, -size * 0.3)
                ctx.line_to(math.sin(a) * size * 0.7, -math.cos(a) * size * 0.7)
                gray(ctx, 0.45, 0.5)
                ctx.set_line_width(0.6)
                ctx.stroke()
            ctx.restore()
        for k in range(13):
            a, r = k * math.tau / 13 + rng.uniform(-0.12, 0.12), size * rng.uniform(0.32, 0.5)
            ctx.move_to(0, 0)
            ctx.line_to(r * math.cos(a), r * math.sin(a))
            gray(ctx, 0.05)
            ctx.set_line_width(0.9)
            ctx.stroke()
            ctx.arc(r * math.cos(a), r * math.sin(a), size * 0.042, 0, 7)
            ctx.fill()
        ctx.arc(0, 0, size * 0.10, 0, 7)
        ctx.fill()
        ctx.restore()

    def bud(self, x, y, size, turn):
        ctx = self.ctx
        ctx.save()
        ctx.translate(x, y)
        ctx.rotate(turn)
        for lean, tall, wide in ((-0.3, 0.86, 0.6), (0.3, 0.86, 0.6), (0, 1, 0.72)):
            ctx.save()
            ctx.rotate(lean)
            self.petal_path(size * tall, size * wide, -0.06)
            ctx.set_source(ramp((0, 0), (0, -size), (0, 0.6), (0.5, 0.97), (1, 1)))
            ctx.fill_preserve()
            self.outline(1.6)
            ctx.restore()
        ctx.arc(0, size * 0.02, size * 0.17, 0, 7)
        gray(ctx, 0.50 if self.night else 0.08)
        ctx.fill_preserve()
        self.outline(0.8)
        ctx.restore()

    def loose_petal(self, x, y, size, turn):
        ctx = self.ctx
        ctx.save()
        ctx.translate(x, y)
        ctx.rotate(turn)
        ctx.move_to(-size, 0)
        ctx.curve_to(-size * 0.5, -size * 0.75, size * 0.5, -size * 0.62, size, -size * 0.12)
        ctx.curve_to(size * 0.6, size * 0.45, -size * 0.3, size * 0.5, -size, 0)
        ctx.close_path()
        ctx.set_source(ramp((-size, 0), (size, 0), (0, 0.66), (0.45, 0.97), (1, 1)))
        ctx.fill_preserve()
        self.outline(1.8)
        ctx.move_to(-size * 0.85, 0)
        ctx.curve_to(-size * 0.3, -size * 0.2, size * 0.1, -size * 0.2, size * 0.5, -size * 0.12)
        gray(ctx, 0.35)
        ctx.set_line_width(0.8)
        ctx.stroke()
        ctx.restore()

    def strokes(self):
        self.brush([(96, 300), (170, 205), (290, 146), (430, 128), (585, 118)], 31, 90, 0.5)
        self.brush([(190, 238), (290, 188), (410, 168), (540, 160)], 15, 34, 0.35, 0.75)
        self.brush([(190, 408), (110, 414), (52, 448), (14, 520)], 34, 88, 0.5)
        self.brush([(300, 500), (200, 486), (120, 508), (56, 562)], 30, 80, 0.42)
        self.brush([(215, 500), (400, 528), (600, 494), (730, 500), (850, 450), (945, 356)],
                   22, 74, 0.52)
        for x, y, spread, count, size in ((120, 190, 30, 7, 4.5), (36, 392, 14, 5, 4.0),
                                          (600, 545, 50, 7, 3.2), (905, 470, 24, 7, 4.2),
                                          (936, 262, 12, 5, 3.4), (330, 112, 40, 5, 3.0)):
            self.spatter(x, y, spread, count, size)

    def flowers(self):
        self.branch([(956, 16), (905, 46), (850, 74), (780, 86), (700, 76), (610, 84), (520, 60)],
                    13, 1.6)
        self.branch([(610, 84), (560, 106), (505, 122)], 3.4, 1.4)
        self.branch([(690, 78), (664, 50), (634, 28)], 4, 1.4)
        self.branch([(888, 54), (904, 100), (928, 150), (922, 206)], 6, 1.6)
        for x, y, size, turn in ((516, 60, 23, -1.2), (556, 58, 18, -0.2), (500, 124, 23, -1.9),
                                 (548, 116, 17, 2.7), (632, 26, 21, -0.8), (922, 208, 25, 3.3),
                                 (916, 184, 18, -2.0), (820, 36, 18, -0.6)):
            self.bud(x, y, size, turn)
        self.blossom(604, 84, 40, 0.2, 0.96)
        self.blossom(698, 48, 40, -0.3, 0.88, 0.2)
        self.blossom(784, 80, 43, 0.55, 0.94)
        self.blossom(872, 40, 35, 0.1, 0.84, -0.3)
        self.blossom(914, 134, 38, -0.2, 0.9, 0.3)

    def petals(self):
        for x, y, size, turn in ((430, 72, 17, 0.5), (300, 84, 23, -0.6), (62, 214, 24, -0.75),
                                 (700, 546, 15, -0.2), (560, 544, 23, -0.55),
                                 (820, 510, 27, -0.65)):
            self.loose_petal(x, y, size, turn)

    # Keyboard ------------------------------------------------------------------

    def face(self, points, z, paint, line=None, width=1.0):
        trace(self.ctx, [project(p) for p in loop(points, z)])
        self.ctx.set_source(paint)
        self.ctx.fill_preserve() if line is not None else self.ctx.fill()
        if line is not None:
            gray(self.ctx, line)
            self.ctx.set_line_width(width)
            self.ctx.stroke()

    def walls(self, lower, upper, z0, z1, tone, floor=False):
        """Side faces toward the camera, far ones first. tone(left) gives (top, bottom)."""
        n, faces = len(lower), []
        for i in range(n):
            j = (i + 1) % n
            dx, dy = lower[j][0] - lower[i][0], lower[j][1] - lower[i][1]
            if nearness(dy, -dx) > 1e-9:
                left = max(0.0, -dy) / (math.hypot(dx, dy) or 1)
                faces.append((nearness(lower[i][0] + lower[j][0], lower[i][1] + lower[j][1]),
                              left, i, j))
        for _, left, i, j in sorted(faces):
            a, b = project((*upper[i], z1)), project((*upper[j], z1))
            c, d = project((*lower[j], z0), floor), project((*lower[i], z0), floor)
            trace(self.ctx, (a, b, c, d))
            top, bottom = tone(left)
            mid = lambda p, q: ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
            m, e = mid(a, b), mid(c, d)
            self.ctx.set_source(ramp(m, e, (0, top), (1, bottom)))
            self.ctx.fill_preserve()
            self.ctx.set_line_width(0.5)  # closes hairline seams between faces
            self.ctx.stroke()

    def case(self):
        ctx = self.ctx
        x0, y0, x1, y1 = CASE
        outline = rounded(rect(x0, y0, x1, y1), 0.45, 7)
        foot = rounded(rect(x0 + 0.10, y0 + 0.10, x1 - 0.10, y1 - 0.10), 0.42, 7)
        rim = 0.62 if self.night else 0.0
        # Silhouette line, so the black case separates from a dark card.
        deck, floor = [project((*p, 0)) for p in outline], [project((*p, FLOOR), True) for p in foot]
        for i in range(len(deck)):
            trace(ctx, (deck[i - 1], deck[i], floor[i], floor[i - 1]))
            gray(ctx, rim)
            ctx.set_line_width(4)
            ctx.stroke()
        self.walls(foot, outline, FLOOR, 0, lambda left: (0.17 - 0.03 * left, 0.03), True)
        # Seam below the deck and the lit lower edge.
        seam = [project((*p, -0.22)) for p in outline]
        for line, tone, width in ((seam, 0.0, 1.6), (deck, 0.62, 1.8)):
            visible = [p for p, q in zip(line, outline)
                       if q[0] < x0 + 0.5 or q[1] > y1 - 0.5]
            visible.sort(key=lambda p: p[0])
            trace(ctx, visible, False)
            gray(ctx, tone, 0.8)
            ctx.set_line_width(width)
            ctx.stroke()
        self.face(outline, 0, depthwise(8, y0, y1, 0,
                                        (0, 0.17), (0.75, 0.30), (0.95, 0.46), (1, 0.62)), 0.55, 1.2)
        self.face(rounded(rect(-0.16, -0.16, 16.38, 6.46), 0.2), 0,
                  ramp((0, 0), (1, 0), (0, 0.02), (1, 0.02)), 0.0, 1.2)
        # The left light strip, set into the sloping side.
        def side(t, h):
            y = y1 + (y0 - y1) * t
            a = project((x0, y, 0))
            b = project((x0 + 0.10, y, FLOOR), True)
            return a[0] + (b[0] - a[0]) * h, a[1] + (b[1] - a[1]) * h
        a, b = side(0.13, 0.42), side(0.84, 0.42)
        for tone, width in ((0.0, 9.5), (0.45, 7.2), (1.0, 5.0)):
            trace(ctx, (a, b), False)
            gray(ctx, tone)
            ctx.set_line_width(width)
            ctx.stroke()

    def cap(self, outline):
        # Both loops need the same vertex count so the walls pair up.
        top = rounded(inset(outline, 0.105), 0.14, 4)
        lower = rounded(outline, 0.07, 4)
        back = min(y for _, y in outline)
        lift = CAP_HEIGHT + 0.06 * abs(3.2 - back) / 3
        self.walls(lower, top, 0.02, lift, lambda left: (0.24 - 0.12 * left, 0.015))
        xs, ys = [x for x, _ in outline], [y for _, y in outline]
        cx = (min(xs) + max(xs)) / 2
        # A shallow dish: shaded at the back, catching light toward the typist.
        glow = 0.04 * math.sin(cx * 0.55 + back)
        self.face(top, lift, depthwise(cx, min(ys), max(ys), lift, (0.08, 0.30 + glow), (0.45, 0.50 + glow),
                                       (0.80, 0.78 + glow), (0.92, 0.88 + glow)))
        points = [project(p) for p in loop(top, lift)]
        trace(self.ctx, points)
        gray(self.ctx, 0.92, 0.55)
        self.ctx.set_line_width(0.9)
        self.ctx.stroke()

    def badge(self):
        """The logo plate is part of the chassis: flat, level with the deck, no walls."""
        ctx = self.ctx
        x0, y0, x1, y1 = 13.94, -0.54, 15.04, 1.12
        plate = rounded(rect(x0, y0, x1, y1), 0.07, 3)
        self.face(plate, 0, depthwise(14.5, y0, y1, 0,
                                      (0, 0.80), (0.6, 0.97), (1, 0.90)), 0.0, 1.5)
        for k, (y, size) in enumerate(((-0.24, 0.24), (-0.09, 0.34), (0.06, 0.24))):
            wave = []
            for i in range(17):
                t = i / 16 * 2 - 1
                wave.append((14.52 + t * size, y - 0.10 * math.sin(t * 2.6) - 0.05 * t,
                             0.09 * (1 - t * t)))
            edge = [(x, y - w / 2) for x, y, w in wave] + [(x, y + w / 2) for x, y, w in wave[::-1]]
            trace(ctx, [project((x, y, 0)) for x, y in edge])
            gray(ctx, 0.04)
            ctx.fill()
        light = rounded(rect(14.19, 0.36, 14.81, 0.56), 0.10, 5)
        self.face(light, 0, ramp((0, 0), (1, 0), (0, 0.42), (1, 0.42)), 0.05, 1.2)

    def knob(self):
        ctx, steps = self.ctx, 72
        cx, cy = 15.74, 0.42
        ring = lambda r: [(cx + r * math.cos(math.tau * i / steps),
                           cy + r * math.sin(math.tau * i / steps)) for i in range(steps)]
        self.face(ring(0.60), 0.01, ramp((0, 0), (1, 0), (0, 0), (1, 0)), 0.32, 0.8)
        height = 0.98
        self.walls(ring(0.48), ring(0.46), 0.04, height,
                   lambda left: (0.50 - 0.34 * left, 0.08))
        for i in range(steps):  # knurled grip
            a = math.tau * i / steps
            x, y = math.cos(a), math.sin(a)
            if nearness(x, y) > 0.03:
                trace(ctx, (project((cx + 0.46 * x, cy + 0.46 * y, height - 0.08)),
                            project((cx + 0.48 * x, cy + 0.48 * y, 0.14))), False)
                gray(ctx, 0.0, 0.75)
                ctx.set_line_width(0.8)
                ctx.stroke()
        self.face(ring(0.46), height, ramp(project((cx - 0.46, cy, height)),
                                           project((cx + 0.46, cy, height)),
                                           (0, 0.88), (0.5, 0.62), (1, 0.80)), 0.95, 1.0)

    def keyboard(self):
        self.case()
        self.badge()
        # Rank by nearest corner. ISO Enter goes between the navigation key to its right
        # and the bracket key that stands in front of its upper half.
        def front(k):
            if len(k) == 6:
                return (nearness(15.24, 4.26) + nearness(12.54, 3.26)) / 2
            return nearness(min(x for x, _ in k), max(y for _, y in k))
        parts = [(front(k), lambda k=k: self.cap(k)) for k in keys()]
        parts.append((nearness(15.3, 0.9), self.knob))
        for _, paint in sorted(parts, key=lambda p: p[0]):
            paint()


# Raster steps ------------------------------------------------------------------


def layer(paint):
    """Premultiplied (tone, coverage) planes of one drawing pass."""
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, WIDTH * SUPERSAMPLE, HEIGHT * SUPERSAMPLE)
    ctx = cairo.Context(surface)
    ctx.scale(SUPERSAMPLE, SUPERSAMPLE)
    ctx.set_line_join(cairo.LINE_JOIN_ROUND)
    ctx.set_line_cap(cairo.LINE_CAP_ROUND)
    paint(ctx)
    surface.flush()
    data = np.ndarray((HEIGHT * SUPERSAMPLE, WIDTH * SUPERSAMPLE), np.uint32, surface.get_data())
    planes = np.stack([(data >> 8) & 255, data >> 24], -1).astype(np.float32) / 255
    shape = (HEIGHT, SUPERSAMPLE, WIDTH, SUPERSAMPLE, 2)
    return planes.reshape(shape).mean(axis=(1, 3))


def over(top, bottom):
    return top + bottom * (1 - top[..., 1:])


def blur(plane, radius):
    """Three box passes, close to a Gaussian."""
    for axis in (0, 1) * 3:
        pad = [(0, 0), (0, 0)]
        pad[axis] = (radius + 1, radius)
        total = np.cumsum(np.pad(plane, pad), axis=axis, dtype=np.float64)
        hi = np.take(total, range(2 * radius + 1, total.shape[axis]), axis=axis)
        lo = np.take(total, range(total.shape[axis] - 2 * radius - 1), axis=axis)
        plane = (hi - lo) / (2 * radius + 1)
    return plane


def compose(night):
    background = layer(lambda ctx: Scene(ctx, night).strokes())
    flowers = layer(lambda ctx: Scene(ctx, night).flowers())
    board = layer(lambda ctx: Scene(ctx, night).keyboard())
    petals = layer(lambda ctx: Scene(ctx, night).petals())

    def contact(ctx):
        x0, y0, x1, y1 = CASE
        trace(ctx, [project((x, y, FLOOR), True) for x, y in
                    rounded(rect(x0 - 0.1, y0, x1 + 0.1, y1 + 0.5), 0.8, 7)])
        gray(ctx, 0)
        ctx.fill()
    shadow = np.zeros_like(board)
    shadow[..., 1] = blur(layer(contact)[..., 1], 7) * (0.75 if night else 0.6)

    # Ink tooth: fine noise with a little clumping, on the shaded keyboard only.
    noise = np.random.default_rng(75).normal(0, 1, (HEIGHT, WIDTH))
    clump = blur(noise, 1)
    grain = 1 + 0.035 * noise + 0.018 * clump / clump.std()
    board[..., 0] = np.clip(board[..., 0] * grain, 0, board[..., 1])

    art = background
    for part in (shadow, flowers, board, petals):
        art = over(part, art)
    # Let marks dissolve before the picture edge instead of being cut by it.
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH] + 0.5
    edge = np.minimum(np.minimum(x, WIDTH - x), np.minimum(y, HEIGHT - y))
    return art * np.clip((edge - 1) / 14, 0, 1)[..., None]


def write_png(path, art):
    """8-bit gray and alpha, pixels only."""
    alpha = np.clip(art[..., 1], 0, 1)
    tone = np.divide(art[..., 0], alpha, out=np.zeros_like(alpha), where=alpha > 1 / 512)
    pixels = (np.clip(np.stack([tone, alpha], -1), 0, 1) * 255 + 0.5).astype(np.uint8)
    pixels[pixels[..., 1] == 0] = 0
    rows, previous = [], np.zeros(WIDTH * 2, np.int16)
    for row in pixels.reshape(HEIGHT, -1).astype(np.int16):
        rows.append(b"\x02" + ((row - previous) & 255).astype(np.uint8).tobytes())
        previous = row
    chunk = lambda kind, data: (struct.pack(">I", len(data)) + kind + data
                                + struct.pack(">I", zlib.crc32(kind + data)))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n"
                + chunk(b"IHDR", struct.pack(">IIBBBBB", WIDTH, HEIGHT, 8, 4, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))
    print(f"{path}: {WIDTH}x{HEIGHT}, {os.path.getsize(path) // 1024} KiB")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    for theme, night in (("light", False), ("dark", True)):
        write_png(os.path.join(sys.argv[1], f"{NAME}-{theme}.png"), compose(night))
