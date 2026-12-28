# CORE104 · mlir-sdk-series

Core's automatic MLIR installer requires the SDK to match the configured major
and minor series. A machine with MLIR already available can skip the download
and hide a broken default until a clean build.

## Example

In `cmake/SetupMLIR.cmake`, the download still requests the previous major
version.

```cmake cmake/SetupMLIR.cmake
set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "Required MLIR release series")
set(MQT_CORE_MLIR_VERSION "22.1.8" CACHE STRING "LLVM/MLIR version to download")
```

## Correction

Choose a release from the required series that the pinned installer supports.

```cmake cmake/SetupMLIR.cmake
set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "Required MLIR release series")
set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "LLVM/MLIR version to download")
```

The check compares unique, literal, top-level cache defaults. It leaves local
overrides and the choice of release to the developer.
