# CMAKE107 · ctest-retry-until-pass

With [until-pass] a test that fails on its first attempt can still turn the
entire job green. Let a shared CTest preset report the first failure. Reproduce
intermittent failures separately with `ctest --repeat until-fail:10`.

## Example

```json CMakePresets.json
{
  "version": 3,
  "testPresets": [
    {
      "name": "base",
      "hidden": true,
      "execution": {
        "repeat": { "mode": "until-pass", "count": 3 },
        "timeout": 600
      }
    }
  ]
}
```

## Correction

```json CMakePresets.json
{
  "version": 3,
  "testPresets": [
    {
      "name": "base",
      "hidden": true,
      "execution": {
        "timeout": 600
      }
    }
  ]
}
```

Use `--fix --allow-migration CMAKE107` to remove `until-pass` policies with more
than one attempt. A shared base needs one edit. Review commented retry policies
by hand. Check inherited settings and rerun the affected tests before merging.
The check leaves `until-fail` and `after-timeout` policies alone and skips files
with external preset includes.

[until-pass]: https://cmake.org/cmake/help/latest/manual/ctest.1.html#cmdoption-ctest-repeat
