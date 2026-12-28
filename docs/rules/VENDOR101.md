# VENDOR101 · snapshot-version

A build can select SDK headers by directory name. Check that the
`embedded_version` in `vendor/demo/1.0/PROVENANCE.json` agrees with that
directory before compiling against the snapshot.

## Example

```text vendor/demo/1.0/LICENSE
Example notice
```

```json vendor/demo/1.0/PROVENANCE.json
{
  "embedded_version": "0.9",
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
    "LICENSE": "7b2cdf5b117d45f90e7c119ac143a1c8bf9f685ea26036bf28e8eac6543995d7"
  }
}
```

Verify the imported release first. If the headers belong to a different version,
regenerate the snapshot in the correct directory.
