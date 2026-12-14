# Fixed script run by freecadcmd in the work directory (spec 10.5). It is never
# built from user input. Reads input.step, writes output.obj in millimeters.
#
# Coordinates are rounded to whole nanometers here and written with six
# decimals, so the numbers core reads are exactly the ones used below to drop
# triangles with no area. The tessellation starts coarse and gets finer, in
# fixed steps, while it fits the triangle budget (the same number as core's
# TRIANGLE_BUDGET; a test keeps them equal). The shape is never scaled.
import Part

MAX_TRIANGLES = 100000
DEFLECTIONS_MM = [8.0, 4.0, 2.0, 1.0, 0.5]

shape = Part.read("input.step")


def text(n):
    sign = "-" if n < 0 else ""
    n = abs(n)
    return "%s%d.%06d" % (sign, n // 1000000, n % 1000000)


def build(deflection):
    vertices, facets = shape.tessellate(deflection)
    points = [[int(round(c * 1000000.0)) for c in (v.x, v.y, v.z)] for v in vertices]

    def has_area(a, b, c):
        if a == b or b == c or a == c:
            return False
        pa, pb, pc = points[a], points[b], points[c]
        u = [pb[k] - pa[k] for k in range(3)]
        v = [pc[k] - pa[k] for k in range(3)]
        cross = (
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        )
        return cross != (0, 0, 0)

    kept = [f for f in facets if has_area(f[0], f[1], f[2])]
    return points, kept


# OpenCascade keeps the finest mesh it has made on the shape, so go from coarse
# to fine and keep the finest result that still fits.
points, kept = None, None
for deflection in DEFLECTIONS_MM:
    candidate = build(deflection)
    print("deflection_mm", deflection, "triangles", len(candidate[1]))
    if points is not None and len(candidate[1]) > MAX_TRIANGLES:
        break
    points, kept = candidate

lines = ["v %s %s %s" % (text(p[0]), text(p[1]), text(p[2])) for p in points]
for a, b, c in kept:
    lines.append("f %d %d %d" % (a + 1, b + 1, c + 1))

with open("output.obj", "w") as out:
    out.write("\n".join(lines) + "\n")
