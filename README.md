# stl-inspect-rs

[![ci](https://github.com/andrew-myers-collab/stl-inspect-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/andrew-myers-collab/stl-inspect-rs/actions/workflows/ci.yml)

A Rust port of `stl-inspect-cpp`, a command-line checker for 3D print mesh files.

## Problem

A 3D printer slicer can fail, or print a bad part, when the STL mesh has holes, duplicate or
zero-area triangles, edges shared by more than two faces, or faces wound the wrong way.
`stl-inspect` reads binary and ASCII STL files and Wavefront OBJ files. It reports the basic geometry
(triangle count, bounding box, surface area, signed volume) and the common mesh defects. It returns
a nonzero exit code when it finds a defect, so it can be a gate in a build or CI pipeline. It can
also report shells and mass properties, check printability, and show the size for each possible
unit. This port has the same rules, output and exit codes as the C++ original, so a reader can
compare the two implementations. It uses only the Rust standard library.

## Quick start

```sh
cargo test                       # unit, golden and CLI tests
cargo run --quiet -- demo        # write 3 synthetic meshes to demo-out/, read them back, check them
```

Other commands (the same names and options as the original):

```sh
cargo run --quiet -- samples/cube.stl samples/flipped_face.stl     # text report
cargo run --quiet -- --json samples/mixed_defects.stl              # JSON report
cargo run --quiet -- --weld 0.001 part.stl                         # merge vertices closer than 0.001
cargo run --quiet -- --generate cube-hole hole.stl --ascii --size 20
cargo run --quiet -- --props samples/pyramid.obj                   # shells, center of mass, principal dims
cargo run --quiet -- --overhang 45 --build-volume 220x220x250 part.stl
cargo run --quiet -- --self-intersect samples/overlap_cubes.obj    # count crossing triangle pairs
cargo run --quiet -- --props --props-clean samples/mixed_defects.stl
cargo run --quiet -- --weld 0.01 --weld-near samples/near_split.stl
cargo run --quiet -- --size-table --build-volume 300x300x300 samples/cube.stl
cargo run --quiet -- --quality samples/pyramid.obj                 # edge lengths, min angle, slivers
cargo run --quiet -- --table samples/cube.stl samples/cube_hole.stl
```

Exit codes: `0` no defects, `1` defects found, `2` usage error or unreadable file.

## Sample output

The text below is the golden file `golden/flipped_face_text/expected.txt`: the output of the
original for `stl-inspect samples/flipped_face.stl`, from its README. The test
`golden_flipped_face_text` checks that the port prints the same text and exits with 1.

```text
File: samples/flipped_face.stl (ascii)
  Triangles:             12
  Unique vertices:       8
  Edges:                 18
  Bounding box min:      0 0 0
  Bounding box max:      10 10 10
  Size:                  10 x 10 x 10
  Surface area:          600
  Signed volume:         333.333333
  Degenerate triangles:  0
  Duplicate triangles:   0
  Open edges:            0
  Non-manifold edges:    0
  Watertight:            yes
  Orientation conflicts: 4
  Inverted faces:        2
  Normal mismatches:     0
  Result:                FAIL (orientation conflicts, inverted faces)
```

`--json` writes `{"files": [ {...}, ... ]}` with one object per file. Each object has the same
fields plus `"pass"` and a `"defects"` list. An unreadable file gives `{"file": ..., "error": ...}`.
Optional blocks (`--props`, `--overhang`, `--build-volume`, `--self-intersect`, `--size-table`,
`--quality`) add text lines before `Result:` and JSON keys before `"pass"`.

The demo prints the three reports (cube, cube-hole, flipped-face) and ends with:

```text
Demo OK: cube passed, cube-hole and flipped-face failed as expected.
```

## Checks

| Check | How it works |
|---|---|
| Format detection | Binary if the file size is exactly `84 + 50 * count`; else ASCII if it starts with `solid`. Binary files whose header starts with `solid` are still read as binary. |
| Vertex weld | Vertices snap to a grid of size `--weld` (default `1e-6`). With `--weld-near`, cells in the same 27-cell block whose points are at most `--weld` apart also merge. |
| Surface area, signed volume | Sum of triangle areas; sum of signed tetrahedron volumes against the origin. Volume is only meaningful for a watertight mesh. |
| Degenerate triangles | Two corners weld to the same vertex, or the area is below `1e-12` times the longest edge squared. They are left out of the edge checks. |
| Duplicate triangles | Same three welded vertices in any order. Only the first copy goes into the edge checks. |
| Open / non-manifold edges | Edge used by 1 face / by 3 or more faces. Watertight means neither exists. |
| Orientation conflicts | An edge where both faces walk the edge in the same direction. |
| Inverted faces | Faces are grouped into patches and flagged against their neighbors. The smaller group in each patch counts as inverted. A watertight, consistent mesh with negative volume is inside out (all faces inverted). |
| Normal mismatches | The stored facet normal points against the normal from the vertex winding. Zero normals are ignored. |
| Exceeds build volume (`--build-volume`) | The bounding box does not fit `X x Y x Z` as placed. Exit 1. |
| Self-intersections (`--self-intersect [N]`) | Pairs of triangles with no shared vertex where an edge of one crosses the inside of the other (Moller-Trumbore, strict, tolerance `1e-9`). Skipped above the triangle cap `N` (default 5000). |
| Overhang (`--overhang DEG`) | Area of faces whose unit normal z is below `-sin(DEG)`, except faces on the bed. Report only. |
| Unit size table (`--size-table`) | Size in mm if the file unit is mm, cm, m, in or ft. Report only. |
| Triangle quality (`--quality [--sliver-deg D]`) | Edge lengths and angles of the triangles that are not degenerate; slivers have a minimum angle below `D`. Report only. |

## Design notes

- `src/` has one module per concern: `mesh` (STL read and write, generators), `obj` (OBJ reader),
  `analyze` (weld and topology checks), `props`, `printability`, `quality`, `report` (text, JSON,
  table), `numfmt` and `cli`. `main.rs` only prints what `cli::run` returns.
- Read errors are `Result<Mesh, String>`; optional report blocks are `Option<&T>`; a skipped
  self-intersection check is `None`. The C++ original uses out-parameters and null pointers.
- Rust has no `%g`. `numfmt::num` rebuilds C `%.9g` (9 significant digits, trailing zeros removed,
  2-digit exponent) from `{:e}` and `{:.N}`, so the numbers in the reports match the original.
- Topology uses `BTreeMap` keyed on welded vertex ids, in the same key order as the `std::map` of the
  original. The breadth-first walk for inverted faces therefore visits faces in the same order.
- Binary values are decoded with `from_le_bytes`, so the code does not depend on host byte order.
- Tests: unit tests in each module, `tests/golden.rs` (golden cases), and `tests/cli.rs` (exit codes
  and output lines of the binary, ported from the CTest checks of the original).

## Differences from the original

- Not ported: `--repair` and its `--fill-holes [MAX]` option. Reason: repair writes new geometry; the
  port keeps the read-only checker core.
- Not ported: `--convert` with `--scale` and `--units`. Reason: file conversion is not part of the checks.
  The unit factors are ported, because `--size-table` uses them.
- Not ported: `--svg` (wireframe output). Reason: the port rules leave out SVG output.
- These three options give `error: unknown option '...'` and exit 2 in the port. The original
  accepts them.
- Added: the command `demo [DIR]`, the same as `--demo [DIR]`. The usage text lists only the ported
  commands.
- Number parsing uses Rust `str::parse::<f64>`. The original uses `std::stod` and `>>`, which also
  accept leading spaces and a number followed by other text in one token. The port rejects those.
- The table pads columns by bytes, as the original does.

## Limits

- The code was not compiled on the build machine (it has no Rust compiler). It is compiled and
  tested only in GitHub Actions (`.github/workflows/ci.yml`, Linux and Windows).
- No automatic unit detection. `--size-table` shows the size for each unit; the user picks one.
- The self-intersection check is O(n^2) and is skipped above its triangle cap. It does not count
  coplanar overlap.
- Overhang ignores support from other parts of the mesh: a downward face directly above another
  surface still counts.
- OBJ: no materials, groups or curves. Polygons are split into a fan, so they must be convex.
- `--weld-near` compares the first point of each grid cell, so a point that is close to a later
  point in the same cell but not to the first one can stay apart. Without `--weld-near`, the grid can
  split two close points on either side of a grid line.
- Triangle quality counts duplicate triangles once per copy; it leaves out only degenerate ones.
- The inverted-face count is a majority vote per patch. On a mesh where half the faces are flipped,
  the choice of which half is "inverted" is arbitrary.
- The whole file is read into memory.

All data is synthetic.

## License

MIT. See `LICENSE`.
