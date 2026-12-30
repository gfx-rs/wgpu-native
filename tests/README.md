# C API parity validation

The runtime additions belong to the first change; the C-backend harness and
regressions here belong to a separate dependent change. Keep production code
identical between the two branches. Test-only `cfg(test)` modules may differ.

CPU checks (Python 3.11+ and C/C++ compilers are required):

```sh
cargo test --locked -p wgpu-native --tests
cargo test --locked -p wgpu-native --no-default-features --tests
cargo test --locked -p wgpu-c-bindings --tests
cargo test --locked -p wgpu-c-backend --tests
python tests/check_headers.py
python -m unittest discover -s tests -p 'test_*.py'
```

Run the upstream wgpu suite through the first change's runtime checkout:

```sh
python run-wgpu-tests.py --native-source /absolute/path/to/feature-checkout
```

The runner verifies the prepared bindings resolve to that runtime. Use
`--no-setup` to reuse a prepared harness, `--no-run` to prepare only, or
`--work-dir` for an independent wgpu checkout. Setup refuses to overwrite a
modified checkout. `--offline` requires the pinned wgpu commit or release tag
to already exist locally, plus cached Cargo dependencies. The integration glue
is `wgpu-glue.patch`. The suite needs `cargo-nextest`.

On macOS, a Vulkan SDK in `/usr/local/lib` is found under `cargo run`, and the
validation layer of an old one (1.3.283) crashes in the preflight, also with
direct Rust wgpu. Set `VK_LOADER_DRIVERS_DISABLE='*'` to test only Metal.

Ray tracing pipelines and passes are not in the C API: the backend does not
report `EXPERIMENTAL_RAY_TRACING_PIPELINES`, so their tests are skipped.

The `hello_workgroups` preflight must succeed and log that it is using the
C backend before the suite runs. A missing GPU adapter is a blocked run, not
a passing or skipped suite. Tests that can not work through the C API are
explicitly excluded in `run-wgpu-tests.py`, with the reasons: they use the Rust
types of wgpu-core, instance reports, or things that `wgpu.h` does not have
yet. This is not full upstream test-suite coverage. `wgpu-info` compares the
features, limits and capabilities of the C API with those of wgpu-core, except
for the features in `NOT_IN_C_API` in `wgpu-glue.patch`.

Header defaults can also be checked directly against the first checkout:

```sh
python tests/check_headers.py --native-source /absolute/path/to/feature-checkout
```

## Metal prerequisites and known driver behavior

Shader passthrough tests need both `dxc` on PATH and the Xcode Metal Toolchain
component (`xcodebuild -downloadComponent MetalToolchain`). They generate
multiple shader representations even when testing only Metal.

Setup applies `wgpu-metal-subgroups.patch` to the pinned upstream test. macOS
27 on Apple M4 Max passes all 37 subgroup checks through both C dispatch and
direct Rust wgpu. The old mandatory Metal expected-failure rule rejected this
success. The patch permits success without broadening the three specific
accepted older-driver panic patterns or skipping any GPU assertions. Existing
prepared checkouts need the patch applied explicitly before `--no-setup`.

The same host intermittently returns zero from the written-timestamp query
test through both backends (4 failures in 10 isolated runs each). Its assertions
are unchanged; preserve failed runs as evidence, not as a C-only regression or
a passing test. `WGPU_NO_CUSTOM_BACKEND=1` runs the identical prepared test
binary through direct Rust wgpu for comparison. Do not set it for C-backend
acceptance; the runner's preflight intentionally rejects that bypass.

The generated Rust bindings preserve `C-unwind` only for the 14 runtime exports
with that ABI. Callback types remain `extern "C"`; Rust callbacks must catch
panics before returning and resume them only after the C call has completed.
The default native callbacks remain fatal. This is not permission to unwind
through an arbitrary C caller, nor a general panic-recovery contract for the
native runtime. Compile-time tests check the consumer declarations and the
32-bit `WGPUBool` polling signatures on both sides of the boundary.

Flag ABI regressions check all three native capability bitmasks against the
64-bit `WGPUFlags` contract in C, C++, and both generated Rust bindings. They
also check capability struct layouts and the WGSL query return type. Backend
conversion tests retain known texture capability flags while discarding bits
that the pinned Rust flag type does not support.

Native buffer and texture usage flags have separate `WGPUFlags` types and
descriptor chains; they never occupy unregistered bits in the standard usage
fields. CPU regressions cover all standard buffer flags, mixed/native-only
usages, unknown bits in either namespace, extension-chain traversal, texture
capability conversion, and default versus explicit texture-view usages.

For direct C API validation on a macOS Metal adapter supporting ray queries and
texture atomics (tested on M4 Max):

```sh
python3 tests/run_native_usage_tests.py --native-source /path/to/feature-checkout --target-dir /path/to/cargo-target --output /path/to/usage-results
```

This checks missing-feature validation, native-only/mixed BLAS/TLAS buffer
creation, standard-only usage getters, separated texture capability flags, and
atomic bind-group validation with inherited, explicit native, and restricted
standard-only views. Missing adapter/features fail this targeted runner instead
of silently skipping its coverage. It does not measure GPU execution or
performance. The output retains the log and runtime/library/test-source hashes.

## Metal surface lifetime regressions

On a macOS host with a Metal adapter and a window-server session:

```sh
python3 tests/run_metal_surface_tests.py --native-source /path/to/feature-checkout --target-dir /path/to/cargo-target --output /path/to/surface-results
```

The runner builds the selected runtime's static library and compiles an
Objective-C++ consumer of the public C API. Twelve isolated cases cover old
frame handles across present/discard/reconfigure, concurrent old-frame release,
surface-before-texture release, unconfiguration with retained/acquired frames,
destroyed textures, automatic discard, and explicit discard status. Every case
checks that surface/texture/view registry entries are released, but wgpu-core 31
has no registries, so `wgpuGenerateReport` is always zero and these last checks
can not fail: only the behavior before them is tested. A missing Metal
adapter fails; it is not counted as passing coverage. The JSON ledger records
source revision/diff and library hash. `--library` is for explicitly prebuilt
diagnostic inputs and is marked as such in the ledger.

Ten cases failed against the prior runtime on M4 Max/macOS 27; the ordinary
drop and discard-status controls passed. All twelve pass with per-acquisition
identity tracking and retained surface ownership. This is lifetime validation,
not screenshot, performance, or complete surface-unconfiguration coverage:
the pinned wgpu-core API does not expose a standalone backend unconfigure call.
