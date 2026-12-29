# CORE106 · devcontainer-mlir-sdk

Core pins both a setup-mlir archive and an LLVM/MLIR version. An older archive's
manifest can lack the new SDK. Keeping both pins together gives contributors the
same toolchain in the dev container as a clean CMake build.

## Example

CMake selects the 23.1.8 SDK.

```cmake cmake/SetupMLIR.cmake
set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "Release series")
include("${CMAKE_CURRENT_LIST_DIR}/InstallMLIR.cmake")
```

```cmake cmake/InstallMLIR.cmake
set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "SDK version")
FetchContent_Declare(
  setup_mlir
  URL https://github.com/munich-quantum-software/setup-mlir/archive/5b120b8f6731c52c56f4aec985ff1aee99f4ee3c.tar.gz
  URL_HASH SHA256=e5a0f736ee7715be4ad325a51005d6c1ce09bf963de3b7d6c7a802025c9418cd)
```

The dev container has the new archive but still selects 23.1.7.

```dockerfile
RUN mkdir -p /tmp/setup-mlir && \
    curl -LsSf https://github.com/munich-quantum-software/setup-mlir/archive/5b120b8f6731c52c56f4aec985ff1aee99f4ee3c.tar.gz | tar -xz -C /tmp/setup-mlir --strip-components=1
RUN bash /tmp/setup-mlir/installation/setup-mlir.sh -v 23.1.7 -p /opt/llvm
```

## Correction

```dockerfile
RUN mkdir -p /tmp/setup-mlir && \
    curl -LsSf https://github.com/munich-quantum-software/setup-mlir/archive/5b120b8f6731c52c56f4aec985ff1aee99f4ee3c.tar.gz | tar -xz -C /tmp/setup-mlir --strip-components=1
RUN bash /tmp/setup-mlir/installation/setup-mlir.sh -v 23.1.8 -p /opt/llvm
```

This check recognizes the literal archive extraction and installer commands in
`.devcontainer/Dockerfile`. Review the CMake pins and the installer manifest,
then use `--fix --allow-migration CORE106` to update all stale pins in that
file. The check never downloads or executes the installer.
