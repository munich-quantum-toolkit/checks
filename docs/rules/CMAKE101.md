# CMAKE101 · fetch-below-minimum

A locally installed dependency can satisfy a project's minimum while a clean
build fetches an older version. This check compares `<NAME>_MINIMUM_VERSION`
with the `<NAME>_REV` used as a Git tag by `FetchContent_Declare` in
`cmake/ExternalDependencies.cmake`.

## Example

```cmake
set(QDMI_MINIMUM_VERSION 1.4.1)
set(QDMI_REV "v1.4.0")
FetchContent_Declare(qdmi
  GIT_REPOSITORY https://github.com/Munich-Quantum-Software-Stack/QDMI.git
  GIT_TAG ${QDMI_REV})
```

## Correction

```cmake
set(QDMI_MINIMUM_VERSION 1.4.1)
set(QDMI_REV "v1.4.1")
FetchContent_Declare(qdmi
  GIT_REPOSITORY https://github.com/Munich-Quantum-Software-Stack/QDMI.git
  GIT_TAG ${QDMI_REV})
```

For a full commit pin the checker uses the adjacent `# tag=v1.4.1` annotation
without contacting the remote. It skips unresolved or ambiguous versions. Review
both the pin and the minimum before choosing which one to change.
