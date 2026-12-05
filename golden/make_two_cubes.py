"""Write golden/two_cubes_props/demo-out/two_cubes.stl.

The original makes this file with `stl-inspect --generate two-cubes demo-out/two_cubes.stl`.
No C++ compiler is on the build machine, so this script writes the same bytes with the
generator rules of the original: a 10 mm cube, plus a copy moved by +20 in x and z,
binary STL, normals from the vertex winding. The Rust test
`golden_two_cubes_input_matches_generator` checks that the port writes the same bytes.
All data is synthetic.
"""
import math
import pathlib
import struct

# Each cube face: 4 corners, counter-clockwise as seen from outside.
QUADS = [
    [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)],  # bottom (-z)
    [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)],  # top (+z)
    [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)],  # front (-y)
    [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)],  # back (+y)
    [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)],  # left (-x)
    [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)],  # right (+x)
]


def normal(a, b, c):
    e1 = [b[i] - a[i] for i in range(3)]
    e2 = [c[i] - a[i] for i in range(3)]
    n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
    length = math.sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2])
    return [0.0, 0.0, 0.0] if length == 0.0 else [x / length for x in n]


def cube(s):
    tris = []
    for q in QUADS:
        p = [tuple(s * float(k) for k in corner) for corner in q]
        for a, b, c in ((p[0], p[1], p[2]), (p[0], p[2], p[3])):
            tris.append((normal(a, b, c), [a, b, c]))
    return tris


def main():
    s = 10.0
    tris = cube(s)
    for n, v in cube(s):
        tris.append((n, [(p[0] + 2.0 * s, p[1], p[2] + 2.0 * s) for p in v]))
    tag = b"binary STL written by stl-inspect (synthetic)"
    out = bytearray(tag + b" " * (80 - len(tag)))
    out += struct.pack("<I", len(tris))
    for n, v in tris:
        out += struct.pack("<3f", *n)
        for p in v:
            out += struct.pack("<3f", *p)
        out += b"\0\0"
    path = pathlib.Path(__file__).parent / "two_cubes_props" / "demo-out" / "two_cubes.stl"
    path.write_bytes(bytes(out))
    print(f"wrote {path.name} ({len(tris)} triangles, {len(out)} bytes)")


if __name__ == "__main__":
    main()
