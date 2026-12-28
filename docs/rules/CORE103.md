# CORE103 · incompatible-core-discovery

MQT Core exports a CMake package with
[`SameMinorVersion`](https://github.com/munich-quantum-toolkit/core/blob/af744b008da8300c2cab797469fbd2814d8621a7/src/CMakeLists.txt#L45-L48)
compatibility. Requesting Core 3.11 can reject an installed 3.12 wheel and send
`FetchContent` down the source build path.

## Example

```toml
[build-system]
requires = ["mqt-core~=3.12.0"]
```

```cmake
set(MQT_CORE_MINIMUM_VERSION 3.11.0)
set(MQT_CORE_REV v3.12.0)
FetchContent_Declare(mqt-core GIT_TAG ${MQT_CORE_REV}
                     FIND_PACKAGE_ARGS ${MQT_CORE_MINIMUM_VERSION})
```

## Correction

```cmake
set(MQT_CORE_MINIMUM_VERSION 3.12.0)
set(MQT_CORE_REV v3.12.0)
FetchContent_Declare(mqt-core GIT_TAG ${MQT_CORE_REV}
                     FIND_PACKAGE_ARGS ${MQT_CORE_MINIMUM_VERSION})
```

The check compares `build-system.requires` with the version passed to
`FIND_PACKAGE_ARGS` in `cmake/ExternalDependencies.cmake`. It also catches an
exact wheel pin below the requested patch version. It leaves broad constraints
and custom discovery arguments alone.

`--fix --allow-migration CORE103` can raise an older minor request when the
`~=X.Y.Z` requirement and the source revision name the same release. Passing
`pyproject.toml` alone can update the CMake file. Review the new minimum for
standalone builds and reconfigure with a fresh CMake cache.
