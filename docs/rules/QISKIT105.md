# QISKIT105 · qiskit-function-table-order

Qiskit's function headers depend on declarations provided by `qiskit.h`. Loading
the Python table first can leave `PyObject` undefined. For the native table,
`qiskit/funcs.h`, the compiler can reject `QkCircuit`.

## Example

```cpp
#include <qiskit/funcs_py.h>
#include <qiskit.h>
```

## Correction

```cpp
#include <qiskit.h>
#include <qiskit/funcs_py.h>
```

The check requires a single pair of angle-bracket includes in the same
preprocessor branch. A comment between the directives can prevent clang-format
from sorting them. Review separated includes manually. For adjacent lines,
`--fix --allow-migration QISKIT105` can move both directives with their trailing
line comments. Compile the target with its usual extension flags after editing.
