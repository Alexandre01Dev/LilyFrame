"""Heron, as numbers: a clinker dinghy of 4.55 m. The two drawings of the club come from here, the side (repairs) and the plan (crew).

A plank's edge is a line of the hull: u goes from the stem (0) to the transom (1), t from the keel (0) to the gunwale (1).
Lengths in metres; the bow is at x = 0, z goes up, y is the half breadth.
"""
from math import sin, cos, pi, hypot

STRAKES = [0, .165, .315, .455, .59, .72, .85, 1]           # where the planks meet, on a section
smooth = lambda v: (lambda k: k * k * (3 - 2 * k))(max(0, min(1, v)))
mix = lambda a, b, k: a + (b - a) * k

def bezier(p, k):
    while len(p) > 1: p = [tuple(mix(a, b, k) for a, b in zip(p[i], p[i + 1])) for i in range(len(p) - 1)]
    return p[0]

FOOT, HEAD = (.66, .165), (0, 1.07)
_stem = [bezier([FOOT, (.17, .19), (.05, .52), HEAD], i / 200) for i in range(201)]
_run = [0]
for a, b in zip(_stem, _stem[1:]): _run.append(_run[-1] + hypot(b[0] - a[0], b[1] - a[1]))
def stem(t):
    """A point of the stem, by the share of its length."""
    d = t * _run[-1]; i = next((i for i, r in enumerate(_run) if r >= d), 200)
    if not i: return _stem[0]
    k = (d - _run[i - 1]) / (_run[i] - _run[i - 1]); return tuple(mix(a, b, k) for a, b in zip(_stem[i - 1], _stem[i]))

def sheer(u):
    z = .715 + .355 * (max(0, .64 - u) / .64) ** 2.1 + .075 * (max(0, u - .64) / .36) ** 2
    y = .83 * (1 - (1 - u / .56) ** 2.25) if u < .56 else .83 - .235 * ((u - .56) / .44) ** 2
    return mix(0, 4.55, u), .018 + y * .98, z
def keel(u):
    z = .09 + .075 * (max(0, .42 - u) / .42) ** 2 + .085 * (max(0, u - .42) / .58) ** 2.3
    return mix(.66, 4.43, u), .02, z

def hull(u, t):
    """The point of the skin at (u, t): x, y (half breadth), z."""
    (xh, yh, zh), (xl, yl, zl) = sheer(u), keel(u); bow, aft = 1 - smooth(u / .42), smooth((u - .55) / .45); mid = 1 - bow - aft; q = pi / 2 * t
    fy = mid * (.80 * sin(q) + .20 * t) + bow * t ** 1.12 + aft * (.42 * sin(q) + .58 * t ** 1.5)
    fz = mid * (.84 * (1 - cos(q)) + .16 * t) + bow * (stem(t)[1] - FOOT[1]) / (HEAD[1] - FOOT[1]) + aft * (.55 * (1 - cos(q)) + .45 * t)
    x = mix(xl, xh, t) + (stem(t)[0] - mix(FOOT[0], HEAD[0], t)) * (1 - u) ** 3
    return x, yl + (yh - yl) * fy, zl + (zh - zl) * fz

def line(f, n=48): return [f(i / n) for i in range(n + 1)]

def fit(P):
    """One cubic curve through a line of points: its two handles, by least squares. Returns the four points."""
    r = [0]
    for a, b in zip(P, P[1:]): r.append(r[-1] + hypot(b[0] - a[0], b[1] - a[1]))
    T = [v / r[-1] for v in r]; A, D = P[0], P[-1]
    for _ in range(12):
        aa = ab = bb = 0; ax = [0, 0]; bx = [0, 0]
        for k, p in zip(T, P):
            m = 1 - k; b1, b2 = 3 * m * m * k, 3 * m * k * k; aa += b1 * b1; ab += b1 * b2; bb += b2 * b2
            for c in (0, 1): e = p[c] - m ** 3 * A[c] - k ** 3 * D[c]; ax[c] += b1 * e; bx[c] += b2 * e
        d = aa * bb - ab * ab; B = tuple((ax[c] * bb - bx[c] * ab) / d for c in (0, 1)); C = tuple((bx[c] * aa - ax[c] * ab) / d for c in (0, 1))
        for i, p in enumerate(P):  # each point looks again for its place on the curve
            k = T[i]
            for _ in range(3):
                q = bezier([A, B, C, D], k); m = 1 - k
                v = [3 * m * m * (B[c] - A[c]) + 6 * m * k * (C[c] - B[c]) + 3 * k * k * (D[c] - C[c]) for c in (0, 1)]; s = v[0] ** 2 + v[1] ** 2
                if s: k = max(0, min(1, k - ((q[0] - p[0]) * v[0] + (q[1] - p[1]) * v[1]) / s))
            T[i] = k
    return A, B, C, D
