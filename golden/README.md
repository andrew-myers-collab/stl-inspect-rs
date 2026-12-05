# Golden cases

Each folder holds one command of the original `stl-inspect-cpp`, its inputs, and its expected
output. `tests/golden.rs` runs the port with the same arguments, in the case folder, and compares.

The original is C++. No C++ compiler is on the build machine, so the original could not be run
here. As the port spec allows, the expected values come from the outputs that are committed in the
original repository: its README (outputs printed by its GitHub Actions jobs) and its CTest checks.
No expected value was made up. `source.txt` in each folder names the exact source.

| Case | Kind | Command | Exit |
|---|---|---|---|
| `flipped_face_text` | planted defects | `samples/flipped_face.stl` | 1 |
| `two_cubes_props` | planted defect (build volume) | `--props --overhang 45 --build-volume 25x25x25 demo-out/two_cubes.stl` | 1 |
| `table_missing` | edge case (unreadable file) | `--table samples/cube.stl samples/cube_hole.stl samples/flipped_face.stl missing.stl` | 2 |
| `size_table_cube` | clean | `--size-table --build-volume 300x300x300 samples/cube.stl` | 0 |
| `quality_pyramid` | clean (OBJ input) | `--quality samples/pyramid.obj` | 0 |
| `weld_near_merge` | edge case (weld across grid lines) | `--weld 0.01 --weld-near samples/near_split.stl` | 0 |
| `weld_near_overflow` | edge case (coordinates too large) | `--weld 0.001 --weld-near samples/huge_coords.stl` | 2 |

Files in a case folder:

- `args.txt`: the arguments, one per line.
- `exit_code.txt`: the expected exit code.
- `expected.txt`: the full expected stdout (the original README shows the full output).
- `expected_lines.txt`: whole lines that must appear in stdout, in this order (the original
  README or CTest shows only these lines).
- `expected_stderr_lines.txt`: the same for stderr.
- `source.txt`: where the expected values come from.

Inputs are copies of the synthetic samples of the original. One input is not a copy:
`two_cubes_props/demo-out/two_cubes.stl`. The original makes it with
`stl-inspect --generate two-cubes demo-out/two_cubes.stl` and does not commit it.
`make_two_cubes.py` writes the same bytes from the generator rules of the original, and the test
`golden_two_cubes_input_matches_generator` checks that the port's generator writes the same bytes.

All data is synthetic.
