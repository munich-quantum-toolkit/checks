# CMAKE102 · stale-fetch-version

Updating a dependency's Git revision in `cmake/ExternalDependencies.cmake` can
leave a separate `<NAME>_VERSION` declaration behind. This check uses the same
fetch and minimum as [CMAKE101](CMAKE101.md).

## Example

```cmake
set(QDMI_MINIMUM_VERSION 1.4.0)
set(QDMI_VERSION 1.4.0 CACHE STRING "QDMI version")
set(QDMI_REV "v1.4.1")
FetchContent_Declare(qdmi
  GIT_REPOSITORY https://github.com/Munich-Quantum-Software-Stack/QDMI.git
  GIT_TAG ${QDMI_REV})
```

## Correction

```cmake
set(QDMI_MINIMUM_VERSION 1.4.0)
set(QDMI_VERSION 1.4.1 CACHE STRING "QDMI version")
set(QDMI_REV "v1.4.1")
FetchContent_Declare(qdmi
  GIT_REPOSITORY https://github.com/Munich-Quantum-Software-Stack/QDMI.git
  GIT_TAG ${QDMI_REV})
```

Verify the release tag and confirm that the variable should follow the fetch.
`--fix --allow-migration CMAKE102` changes only the declared version. The
minimum and revision stay intact. If the fetch falls below the minimum, resolve
that conflict first.
