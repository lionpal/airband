# Draws the app's own symbols (apps/apple/Resources/Assets.xcassets, the .symbolsets) as SF Symbols templates,
# Regular-M only, outlines as filled paths, with the stroke of SF's own (8 units at 100 pt, regular weight), so they
# take the font's size and weight beside SF's. y grows down from the baseline; a face spans about -100 to 14.
#   python3 -m venv venv && venv/bin/pip install shapely
#   venv/bin/python tools/pictures/gen.py apps/apple/Resources/Assets.xcassets [name ...]
#   tools/pictures/preview.sh out.png asset:face.cat sf:star ...     to look at them beside SF's
import math, os, sys
from shapely.geometry import Polygon, Point, box, LineString
from shapely.ops import unary_union
from shapely import affinity
from shapely.geometry.polygon import orient

S = 8.0          # regular stroke, as SF's computer symbols
H = S / 2
Q = 32

def ellipse(cx, cy, rx, ry, rot=0):
    e = affinity.scale(Point(0, 0).buffer(1, quad_segs=Q), rx, ry)
    if rot: e = affinity.rotate(e, rot, origin=(0, 0))
    return affinity.translate(e, cx, cy)

def disc(cx, cy, r):
    return Point(cx, cy).buffer(r, quad_segs=Q)

def rrect(x0, y0, x1, y1, r):
    return box(x0 + r, y0 + r, x1 - r, y1 - r).buffer(r, quad_segs=Q)

def ring(shape):
    """The outline of a shape, drawn with the stroke centred on its edge."""
    return shape.boundary.buffer(H, quad_segs=Q, join_style="round")

def smooth(shape, r):
    return shape.buffer(r, quad_segs=Q).buffer(-2 * r, quad_segs=Q).buffer(r, quad_segs=Q)

def stroke(points, w=S):
    """A line through the points, with round ends and joins."""
    return LineString(points).buffer(w / 2, quad_segs=Q, cap_style="round", join_style="round")

def curve(points, steps=16):
    """A smooth line through the points (Catmull-Rom)."""
    p = [points[0], *points, points[-1]]
    out = []
    for i in range(1, len(p) - 2):
        (x0, y0), (x1, y1), (x2, y2), (x3, y3) = p[i - 1], p[i], p[i + 1], p[i + 2]
        for k in range(steps):
            t = k / steps
            t2, t3 = t * t, t * t * t
            out.append(tuple(0.5 * ((2 * b) + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3)
                             for a, b, c, d in ((x0, x1, x2, x3), (y0, y1, y2, y3))))
    out.append(points[-1])
    return out

def arc(cx, cy, r, a0, a1, steps=48):
    """Points on a circle from a0 to a1 degrees; 0 is to the right, 90 is down."""
    return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * k / steps)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * k / steps))) for k in range(steps + 1)]

def mirror(g):
    return affinity.scale(g, -1, 1, origin=(0, 0))

def both(g):
    return g.union(mirror(g))

# --- computers

def tower():
    w, top, bottom = 64, -94, 20
    g = ring(rrect(0, top, w, bottom, 11))
    for y in (-72, -58):
        g = g.union(rrect(16, y - 3.5, w - 16, y + 3.5, 3.5))
    g = g.union(Point(w / 2, 0).buffer(6, quad_segs=Q))
    return g

# --- faces

def cat():
    head = ellipse(0, -30, 56, 44)
    earL = Polygon([(-52, -48), (-46, -98), (-10, -70)])
    earR = affinity.scale(earL, -1, 1, origin=(0, 0))
    face = smooth(unary_union([head, earL, earR]), 5)
    g = ring(face)
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 21, -36, 6.5, 8.5))
    nose = Polygon([(-7, -20), (7, -20), (0, -12)]).buffer(2.5, quad_segs=Q)
    return g.union(nose)

def alien():
    dome = Point(0, -50).buffer(48, quad_segs=Q)
    chin = Polygon([(-46, -40), (46, -40), (8, 16), (-8, 16)])
    face = smooth(unary_union([dome, chin]), 8)
    g = ring(face)
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 22, -34, 16, 9, rot=sx * 32))
    return g

def fox():
    face = Polygon([(-50, -98), (-16, -72), (16, -72), (50, -98), (58, -46), (34, -16), (0, 10), (-34, -16), (-58, -46)])
    g = ring(smooth(face, 6))
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 20, -46, 6, 7.5))
        # the white of the cheeks
        g = g.union(stroke(curve([(sx * 54, -44), (sx * 34, -34), (sx * 16, -18)])))
    return g.union(ellipse(0, -4, 7.5, 6))

def owl():
    body = rrect(-46, -86, 46, 12, 34)
    tufts = both(Polygon([(-46, -60), (-48, -104), (-14, -84)]))
    g = ring(smooth(unary_union([body, tufts]), 5))
    for sx in (-1, 1):
        g = g.union(ring(disc(sx * 19, -52, 14))).union(disc(sx * 19, -52, 5.5))
    beak = Polygon([(-7, -34), (7, -34), (0, -20)]).buffer(2, quad_segs=Q)
    return g.union(beak)

def frog():
    head = ellipse(0, -30, 58, 38)
    eyes = disc(-32, -68, 22).union(disc(32, -68, 22))
    g = ring(smooth(unary_union([head, eyes]), 7))
    for sx in (-1, 1):
        g = g.union(disc(sx * 32, -68, 7.5))
    return g.union(stroke(arc(0, -42, 32, 30, 150)))

def panda():
    head = ellipse(0, -38, 56, 48)
    g = ring(head)
    for sx in (-1, 1):
        g = g.union(disc(sx * 42, -80, 17).difference(head))
        patch = ellipse(sx * 21, -42, 12, 16, rot=sx * -35).difference(disc(sx * 20, -45, 4.5))
        g = g.union(patch)
    return g.union(ellipse(0, -20, 8, 6))

def ghost():
    pts = arc(0, -54, 44, 180, 360)
    lobes = 3
    for k in range(0, 61):
        x = 44 - 88 * k / 60
        y = 8 - 9 * abs(math.sin(math.pi * lobes * k / 60))
        pts.append((x, y))
    g = ring(smooth(Polygon(pts), 3))
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 16, -54, 6.5, 9.5))
    return g

def robot():
    g = ring(rrect(-46, -74, 46, 8, 16))
    g = g.union(stroke([(0, -74), (0, -90)])).union(disc(0, -96, 8))
    for sx in (-1, 1):
        g = g.union(disc(sx * 18, -42, 8))
        g = g.union(rrect(sx * 50 - 6, -48, sx * 50 + 6, -24, 4) if sx > 0 else rrect(-56, -48, -44, -24, 4))
    return g.union(stroke([(-16, -16), (16, -16)]))

def skull():
    cranium = disc(0, -56, 46)
    jaw = rrect(-28, -30, 28, 8, 12)
    g = ring(smooth(unary_union([cranium, jaw]), 6))
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 18, -52, 11, 12))
        g = g.union(stroke([(sx * 10, -6), (sx * 10, 6)]))
    nose = Polygon([(0, -38), (-6, -26), (6, -26)]).buffer(1.5, quad_segs=Q)
    return g.union(nose)

def smiley():
    g = ring(disc(0, -42, 52))
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 18, -56, 6.5, 9))
    return g.union(stroke(arc(0, -44, 28, 25, 155)))

# --- creatures and space

def octopus():
    g = ring(ellipse(0, -60, 42, 38))
    for sx in (-1, 1):
        g = g.union(ellipse(sx * 15, -60, 6, 8))
        g = g.union(stroke(curve([(sx * 30, -32), (sx * 40, -14), (sx * 54, -4), (sx * 60, -14)])))
        g = g.union(stroke(curve([(sx * 11, -24), (sx * 16, -6), (sx * 10, 8), (sx * 18, 14)])))
    return g

def rocket():
    body = disc(60, -40, 80).intersection(disc(-60, -40, 80)).intersection(box(-30, -120, 30, -14))
    fins = both(Polygon([(-15, -44), (-36, -18), (-36, 0), (-14, -14)]))
    shape = smooth(unary_union([body, fins]), 3)
    g = ring(shape).union(ring(disc(0, -56, 9)))
    g = g.union(stroke([(0, -4), (0, 10)], 10))
    return affinity.rotate(g, 45, origin=(0, -46))

def ufo():
    saucer = ellipse(0, -30, 58, 17)
    dome = disc(0, -42, 26).intersection(box(-30, -80, 30, -42))
    g = ring(saucer).union(ring(dome).difference(saucer.buffer(-H)))
    for x in (-30, 0, 30):
        g = g.union(disc(x, -28 if x else -24, 5))
    return g.union(stroke([(-22, -6), (-30, 8)])).union(stroke([(22, -6), (30, 8)]))

def planet():
    c, r, tilt, gap = (0, -44), 34, -18, 5
    planet = disc(*c, r)
    band = ellipse(*c, 64, 17, rot=tilt)
    loop = ring(band)
    lower = affinity.rotate(box(-200, c[1], 200, 200), tilt, origin=c)
    front = loop.intersection(lower)
    back = loop.difference(lower).difference(planet.buffer(gap))
    body = ring(planet).difference(front.buffer(gap))
    return unary_union([body, front, back])

# --- nature and food

def mushroom():
    cap = ellipse(0, -46, 56, 48).intersection(box(-60, -100, 60, -40))
    stem = rrect(-17, -44, 17, 10, 10)
    g = ring(smooth(unary_union([cap, stem]), 4))
    for x, y, rr in ((-26, -64, 7.5), (6, -78, 7), (30, -58, 6.5)):
        g = g.union(disc(x, y, rr))
    return g

def cactus():
    pot = Polygon([(-28, -10), (28, -10), (21, 14), (-21, 14)]).buffer(3, quad_segs=Q)
    arms = [stroke([(-14, -38), (-36, -38), (-36, -66)], 22), stroke([(14, -50), (36, -50), (36, -78)], 22)]
    stalk = rrect(-15, -100, 15, -6, 15)
    plant = smooth(unary_union([stalk, *arms]), 4)
    return ring(plant).difference(pot).union(ring(pot))

def flower():
    c = (0, -62)
    petals = unary_union([disc(c[0] + 24 * math.cos(math.radians(a)), c[1] + 24 * math.sin(math.radians(a)), 17) for a in range(-90, 270, 72)])
    g = ring(smooth(petals, 2)).union(ring(disc(*c, 10)))
    stem = stroke([(0, -20), (0, 14)])
    leaf = ring(ellipse(18, -2, 16, 7, rot=-30))
    return g.union(stem).union(leaf)

def pizza():
    tip = (0, 12)
    wedge = disc(*tip, 104).intersection(Polygon([tip, (-60, -100), (60, -100)]))
    g = ring(smooth(wedge, 3))
    g = g.union(stroke(arc(*tip, 84, 245.5, 294.5)))
    for x, y, rr in ((-14, -54, 8), (16, -46, 7.5), (-1, -22, 6.5)):
        g = g.union(disc(x, y, rr))
    return g

def donut():
    c = (0, -42)
    g = ring(disc(*c, 50)).union(ring(disc(*c, 15)))
    for a in range(0, 360, 60):
        x, y = c[0] + 32 * math.cos(math.radians(a + 15)), c[1] + 32 * math.sin(math.radians(a + 15))
        d = 6
        g = g.union(stroke([(x - d * math.cos(math.radians(a + 70)), y - d * math.sin(math.radians(a + 70))),
                            (x + d * math.cos(math.radians(a + 70)), y + d * math.sin(math.radians(a + 70)))], 7))
    return g

# --- things

def gem():
    outline = Polygon([(-26, -80), (26, -80), (54, -52), (0, 8), (-54, -52)])
    g = ring(outline.buffer(-2, join_style="mitre").buffer(2, quad_segs=Q))
    g = g.union(stroke([(-54, -52), (54, -52)]))
    for sx in (-1, 1):
        g = g.union(stroke([(sx * 26, -80), (sx * 14, -52), (0, 8)]))
    return g

def anchor():
    g = ring(disc(0, -88, 10))
    g = g.union(stroke([(0, -78), (0, 8)])).union(stroke([(-24, -60), (24, -60)]))
    g = g.union(stroke(arc(0, -36, 46, 10, 170)))
    for sx in (-1, 1):
        x, y = sx * 45.3, -28
        g = g.union(Polygon([(x - sx * 10, y + 2), (x + sx * 10, y + 2), (x, y - 14)]).buffer(2, quad_segs=Q))
    return g

DRAWINGS = {
    "computer.tower": tower,
    "face.cat": cat, "face.alien": alien, "face.fox": fox, "face.owl": owl, "face.frog": frog, "face.panda": panda,
    "face.ghost": ghost, "face.robot": robot, "face.skull": skull, "face.smiley": smiley,
    "octopus": octopus, "rocket": rocket, "ufo": ufo, "planet": planet,
    "flower": flower, "mushroom": mushroom, "cactus": cactus, "pizza": pizza, "donut": donut,
    "gem": gem, "anchor": anchor,
}

def path_d(geom, dx):
    polys = list(geom.geoms) if geom.geom_type == "MultiPolygon" else [geom]
    out = []
    for p in polys:
        p = orient(p, 1.0)
        for r in [p.exterior, *p.interiors]:
            pts = list(r.coords)[:-1]
            out.append("M" + " L".join(f"{x - dx:.2f} {y:.2f}" for x, y in pts) + " Z")
    return " ".join(out)

TEMPLATE = open(os.path.join(os.path.dirname(__file__), "template.svg")).read()

def write(name, geom, outdir):
    x0, y0, x1, y1 = geom.bounds
    side = 3.0
    width = (x1 - x0) + 2 * side
    left = 1391.0
    d = path_d(geom, x0 - side)
    svg = TEMPLATE.format(left=left, right=left + width, d=d)
    folder = os.path.join(outdir, f"{name}.symbolset")
    os.makedirs(folder, exist_ok=True)
    open(os.path.join(folder, f"{name}.svg"), "w").write(svg)
    open(os.path.join(folder, "Contents.json"), "w").write(
        '{\n  "info" : {\n    "author" : "xcode",\n    "version" : 1\n  },\n  "symbols" : [\n    {\n      "filename" : "%s.svg",\n      "idiom" : "universal"\n    }\n  ]\n}\n' % name)
    print(name, "bounds", [round(v, 1) for v in geom.bounds])

if __name__ == "__main__":
    out, names = sys.argv[1], sys.argv[2:] or list(DRAWINGS)
    for name in names:
        write(name, DRAWINGS[name](), out)
