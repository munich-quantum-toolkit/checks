# CMAKE104 · documented-cmake-minimum

A source build stops immediately when CMake is older than the minimum declared
in the root `CMakeLists.txt`. For a version range, the first number sets the
minimum. The second selects a policy version.

## Example

```cmake CMakeLists.txt
cmake_minimum_required(VERSION 3.28...4.5)
```

```markdown README.md
Building from source requires CMake 3.24 or newer.
```

## Correction

```markdown README.md
Building from source requires CMake 3.28 or newer.
```

Review `--diff --allow-migration CMAKE104` before applying the migration. The
warning covers explicit lower bounds in project setup prose in the root README
and installation and dependency guides. A guide may describe a published release
with different requirements. Higher recommendations, quoted examples and code
blocks stay unchanged.
