# CORE104 · mlir-sdk-series

Core's automatic MLIR installer requires the SDK to match the configured major
and minor series. A machine with MLIR already available can skip the download
and hide a broken default until a clean build.

## Example

The installer still requests the previous major version.

```cmake cmake/SetupMLIR.cmake
set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "Required MLIR release series")
include("${CMAKE_CURRENT_LIST_DIR}/InstallMLIR.cmake")
```

```cmake cmake/InstallMLIR.cmake
set(MQT_CORE_MLIR_VERSION "22.1.8" CACHE STRING "LLVM/MLIR version to download")
```

## Correction

Choose a release from the required series that the pinned installer supports.

```cmake cmake/InstallMLIR.cmake
set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "LLVM/MLIR version to download")
```

The check follows the top-level include and compares unique, literal cache
defaults. It also recognizes both defaults in a single setup file. It leaves
local overrides and the choice of release to the developer.
