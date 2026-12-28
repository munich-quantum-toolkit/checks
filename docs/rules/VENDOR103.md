# VENDOR103 · snapshot-digest

A formatter or manual edit can silently change a vendored header. Compare each
recorded header and license with its SHA-256 digest locally. Git checkouts with
CRLF line endings also accept the digest of the LF copy.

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
    "LICENSE": "7b2cdf5b117d45f90e7c119ac143a1c8bf9f685ea26036bf28e8eac6543995d7",
    "include/demo.h": "002544b9ffd82a0f118cbc95c7cf0aae6fa6a1a3bdd0170364104494ea1d5e37"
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

Here the release contains `#define DEMO 1` and the manifest is stale. Restore
the original file if the local copy changed instead. Never refresh a digest
without checking the upstream content.
