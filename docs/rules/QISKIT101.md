# QISKIT101 · quoted-qiskit-c-header

A quoted `qiskit.h` can select a local `Qiskit.h` on a case-insensitive file
system. Mixing include styles can also cause clang-format to move the Python
extension table ahead of the C API declarations it needs.

## Example

```cpp
#include "Qiskit.h"
#include <qiskit.h>
#include "qiskit/funcs_py.h"
```

## Correction

```cpp
#include "Qiskit.h"
#include <qiskit.h>
#include <qiskit/funcs_py.h>
```

Review the target's [header search path] before running
`--fix --allow-migration QISKIT101`. Only the two lowercase C API names are
changed. The migration keeps comments and directive order intact. Format the
file and verify that the umbrella header precedes the extension table.

[header search path]: https://gcc.gnu.org/onlinedocs/cpp/Search-Path.html
