# VENDOR102 · snapshot-files

A header copied into a vendored SDK can affect the build even if the adoption
script never recorded it. Compare the `LICENSE` and headers under `include/`
with the file list in `PROVENANCE.json`.

## Example

```text vendor/demo/1.0/LICENSE
Example notice
```

```cpp vendor/demo/1.0/include/demo.h
#define DEMO 1
```

```json vendor/demo/1.0/PROVENANCE.json
{
  "embedded_version": "1.0",
  "files": {
    "LICENSE": "7b2cdf5b117d45f90e7c119ac143a1c8bf9f685ea26036bf28e8eac6543995d7"
  }
}
```

## Correction

```json vendor/demo/1.0/PROVENANCE.json
{
  "embedded_version": "1.0",
  "files": {
    "LICENSE": "7b2cdf5b117d45f90e7c119ac143a1c8bf9f685ea26036bf28e8eac6543995d7",
    "include/demo.h": "e5e9194a05324a882f5362444c48fcf3ee2631e4f78361910ff58ebd795d0560"
  }
}
```

Regenerate the snapshot from the original release. Check for both missing and
extra files. Separate metadata such as an API inventory can live alongside the
snapshot.
