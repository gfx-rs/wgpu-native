# Device loss tests

Each test loses the device on purpose, then calls one entry point a loss can
reach. It passes when the process survives, the device-lost callback runs
once with reason `Unknown`, and no uncaptured error is reported.

Run them all, from the repository's root:

```
cmake -P tests/device_lost/run.cmake
```

or `make test-device-lost`. This builds wgpu-native (debug), configures and
builds the tests in `target/device_lost`, and runs them with `ctest`.
Arguments go before `-P`: `-DCONFIGURE_ARGS=...` for the configure step and
`-DCTEST_ARGS=...` for ctest, each a `;`-separated list, such as
`cmake -DCTEST_ARGS=-R;dx12 -P tests/device_lost/run.cmake`.

## How the device is lost

- **Vulkan:** `layer/device_lost_layer.c`, a Vulkan layer of our own, enabled
  through `VK_ADD_LAYER_PATH` and `VK_INSTANCE_LAYERS`. Once the test calls the
  function it exports, `device_lost_layer_lose`, it answers
  `VK_ERROR_DEVICE_LOST` from every call that can return it. It needs the
  Vulkan headers to build, found through `VULKAN_SDK` or the system's include
  path, or given with `-DVULKAN_HEADERS_DIR=...`.
- **DX12:** `ID3D12Device5::RemoveDevice`, on the device wgpu-native made:
  D3D12 hands every caller the same device for an adapter. Windows only.
- **Metal:** none. There is no way to cause a loss there.

## Tests

Each case runs on each backend's `default` adapter, the one wgpu-native picks,
and its `fallback` one, the software adapter (WARP, lavapipe):
`<backend>_<adapter>_<case>`. A test is skipped where there is no such
adapter, no window can be opened, or the layer is not enabled.

| Case | What meets the loss |
|---|---|
| `submit`, `submit_for_index` | `wgpuQueueSubmit`, `wgpuQueueSubmitForIndex` |
| `poll`, `process_events` | `wgpuDevicePoll`, `wgpuInstanceProcessEvents` |
| `acquire` | `wgpuSurfaceGetCurrentTexture`, which answers `Error` with a null texture |
| `configure` | `wgpuSurfaceConfigure` |
| `get_mapped_range` | `wgpuBufferGetMappedRange` and `wgpuBufferGetConstMappedRange` on a buffer created on the lost device |
| `create_buffer` | `wgpuDeviceCreateBuffer`: the loss reaches the device-lost callback, not the uncaptured-error one |
| `release_unpresented_texture` | `wgpuTextureRelease` of a surface texture never presented |
| `present` | `wgpuSurfacePresent` of a texture acquired before the loss |
| `release_device` | the releases that wait on the lost device, the last `wgpuDeviceRelease` included |
| `destroy` | `wgpuDeviceDestroy`: the callback runs once, with reason `Destroyed` |

The first eight call their entry point twice: first as the first call to meet
the loss, then once wgpu-core has met it, through a submit and a buffer
creation. On DX12, `RemoveDevice` signals every fence, so a submit or a wait may
not notice the loss there, while creating a resource does.

On Vulkan, `release_unpresented_texture` and `present` are disabled: wgpu-core
keeps a surface texture acquired when the device was lost, and releasing the
surface then panics in wgpu-hal's Vulkan swapchain.
