# Changelog

All notable changes to this project will be documented in this file.

The format is loosely based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

#### Table of Contents

- [Unreleased](#unreleased)
- [Diffs](#diffs)

## Unreleased

### Expanded wgpu support

Expose additional wgpu 30 functionality, including ray tracing, mesh shaders,
passthrough shaders, external textures, and native capability queries. This is
not complete WebGPU API parity: asynchronous pipeline creation, wait-any, and
other entry points in `src/unimplemented.rs` remain unimplemented. The C-backend
test harness is submitted separately.

By @inner-daemons in [#594](https://github.com/gfx-rs/wgpu-native/pull/594), with review fixes (native extension enums, 64-bit flag types, experimental feature naming aligned with wgpu 30, contiguous native SType values, BLAS size-descriptor kind inference, iOS `UIView` surface source) by @matthargett.

### Added
- `WGPUDeviceExtras` now exposes `DeviceDescriptor::memory_hints` via `memoryHints` (`WGPUMemoryHints`: `Performance`/`MemoryUsage`/`Manual` with a block-size range); zero-initialized keeps the previous behavior. By @RubyBit in [#619](https://github.com/gfx-rs/wgpu-native/pull/619).
- Support OpenHarmonyOS raw-window-handle. By @richerfu in [#626](https://github.com/gfx-rs/wgpu-native/pull/626).

### Fixed
- A size of 0 for an index or vertex buffer, buffer clear, or bind group entry no longer aborts: wgpu-core validates it. A null vertex buffer unbinds the slot. By @rcoreilly in [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- Null bind group layouts in `WGPUPipelineLayoutDescriptor` are gaps, instead of aborting. By @rcoreilly in [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- `WGPUCompatibilityModeLimits` is supported for queries and requests, and limits structs are found anywhere in the output chain. By @rcoreilly in [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- `WGPUTextureBindingViewDimension`, `WGPUTextureComponentSwizzleDescriptor`, `wgpuTextureGetTextureBindingViewDimension` and the debug markers of render bundles are implemented. By @rcoreilly in [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- `WGPUFeatureName_CoreFeaturesAndLimits`, `WGPUFeatureName_TextureComponentSwizzle`, `WGPUDownlevelFlags_LinearInterpolation` and `WGPUDownlevelFlags_ArbitraryBindingViewDimensions` are reported. By @rcoreilly in [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- Track surface acquisitions by texture identity and retain the surface until its textures are released. Dropping an older presented or discarded texture no longer discards a newer frame; unconfiguration releases outstanding acquisitions, and destroyed textures do not trigger duplicate discard failures. By @matthargett.
- Populate and free adapter-info extras anywhere in the output chain, not only at its head. By @matthargett.
- Initialize every native limit to its undefined sentinel; accept external-texture binding layouts; expose valid acceleration-structure buffer usages and atomic texture constants; handle unavailable presentation timestamps and surface-discard validation errors without aborting. By @matthargett.
- `wgpuBufferMayAsync` now correctly handles the case where size is `WGPU_WHOLE_MAP_SIZE`. By @Vipitis in [#602](https://github.com/gfx-rs/wgpu-native/pull/602).

### Changed
- `wgpuDevicePoll` now takes a fourth argument, `timeout_ns`, and returns `WGPUNativePollStatus` (`QueueEmpty`/`WaitSucceeded`/`Poll`/`Timeout`) instead of `WGPUBool`. Callers must be rebuilt against the new signature; use `0` for an unbounded wait. A bounded wait that runs out of time reports `WGPUNativePollStatus_Timeout` instead of panicking; the device and queue remain valid and the caller may wait again. By @matthargett.
- `wgpuSurfaceDiscardTexture` returns `WGPUStatus` so callers can handle discard failures. By @matthargett.
- `...EncoderSetImmediates` removed from wgpu.h as it's now in webgpu.h, with `size_bytes` renamed to `size` and argument order adjusted. By @Vipitis in [#592](https://github.com/gfx-rs/wgpu-native/pull/592).
- moved 16bit norm textures into spec and out of wgpu.h `WGPUNativeTextureFormat_Rgba16Unorm` -> `WGPUTextureFormat_RGBA16Unorm`. by @Vipitis in [#tbd](tbd)
- Immediates no longer uses `WGPUPipelineLayoutExtras` chain, the `WGPUPipelineLayoutDescriptor` takes `uint32_t immediateSize` directily. By @Vipitis in [#583](https://github.com/gfx-rs/wgpu-native/pull/583).
- Updated all wgpu crates to 31.0.1, and the minimum Rust version to 1.95. The port of wgpu-native to the `Arc` API of wgpu-core 31 is by @matthargett. In [#659](https://github.com/gfx-rs/wgpu-native/pull/659).
- `WGPUNativeLimits` has new fields: callers must set every field they do not use to `WGPU_LIMIT_U32_UNDEFINED`. A zeroed field requests a limit of 0, e.g. no storage buffers for `maxBuffersAndAccelerationStructuresPerShaderStage`.
- Programs that link the static library on macOS and iOS must now also link the CoreGraphics framework.
- `wgpuGenerateReport` reports zeros, because wgpu-core no longer has registries.
- `WGPUNativeFeature_VulkanGoogleDisplayTiming` and the `WGPUNativeFeature_VulkanExternalMemory*` features are no longer reported: wgpu enables the Vulkan extensions whenever the adapter has them.
- `wgpuBufferMayAsync` now correctly handles the case where `size` is `WGPU_WHOLE_MAP_SIZE`. By @Vipitis in [#602](https://github.com/gfx-rs/wgpu-native/pull/602).

### Changed
- Internal: Moved CI and the release builds to Blacksmith runners. Forks keep the GitHub-hosted runners. By @cwfitzgerald in [#648](https://github.com/gfx-rs/wgpu-native/pull/648).

## [v29.0.1.1](https://github.com/gfx-rs/wgpu-native/releases/tag/v29.0.1.1) - 2026-06-23

### Added 
- `WGPUNativeLimits::maxBindingArraySamplerElementsPerShaderStage` and `WGPUNativeLimits::maxMultiviewViewCount` by @lisyarus in [#575](https://github.com/gfx-rs/wgpu-native/pull/575).
- `WGPUNativeFeature_StorageTextureArrayNonUniformIndexing`, `WGPUNativeFeature_Multiview`, `WGPUNativeFeature_ShaderFloat32Atomic`, `WGPUNativeFeature_TextureAtomic`, `WGPUNativeFeature_TextureFormatP010`, `WGPUNativeFeature_PipelineCache`, `WGPUNativeFeature_ShaderInt64AtomicMinMax`, `WGPUNativeFeature_ShaderInt64AtomicAllOps`, `WGPUNativeFeature_TextureInt64Atomic`, `WGPUNativeFeature_ShaderBarycentrics`, `WGPUNativeFeature_SelectiveMultiview`, `WGPUNativeFeature_MultisampleArray`, `WGPUNativeFeature_CooperativeMatrix`, `WGPUNativeFeature_ShaderPerVertex`, `WGPUNativeFeature_ShaderDrawIndex`, `WGPUNativeFeature_AccelerationStructureBindingArray`, `WGPUNativeFeature_MemoryDecorationCoherent`, `WGPUNativeFeature_MemoryDecorationVolatile` by @lisyarus in [#576](https://github.com/gfx-rs/wgpu-native/pull/576).
- `wgpuCommandEncoderClearTexture` by @lisyarus in [#580](https://github.com/gfx-rs/wgpu-native/pull/580/).
- Sampler address modes ClampToBorder and ClampToZero supported:
  - `WGPUNativeAddressMode_ClampToBorder` address mode
  - `WGPUSamplerBorderColor` enum
  - `WGPUSamplerDescriptorExtras` struct to be chained in `WGPUSamplerDescriptor`

  By @lisyarus in [#581](https://github.com/gfx-rs/wgpu-native/pull/581).
- `wgpuDeviceCreateShaderModuleTrusted` by @lisyarus in [#582](https://github.com/gfx-rs/wgpu-native/pull/582).

### Changed
- `WGPUNativeLimits::maxImmediateSize` -> `WGPULimits::maxImmediateSize` by @lisyarus in [#576](https://github.com/gfx-rs/wgpu-native/pull/576).
- Immediates no longer uses `WGPUPipelineLayoutExtras` chain, the `WGPUPipelineLayoutDescriptor` takes `uint32_t immediateSize` directily. By @Vipitis in [#583](https://github.com/gfx-rs/wgpu-native/pull/583).
- `...EncoderSetImmediates` removed from wgpu.h as it's now in webgpu.h, with `size_bytes` renamed to `size` and argument order adjusted. By @Vipitis in [#592](https://github.com/gfx-rs/wgpu-native/pull/592).
- Moved 16bit norm textures into spec and out of wgpu.h `WGPUNativeTextureFormat_Rgba16Unorm` -> `WGPUTextureFormat_RGBA16Unorm`. By @Vipitis in [#600](https://github.com/gfx-rs/wgpu-native/pull/600).

### Removed
- `WGPUNativeFeature_UniformBufferAndStorageTextureArrayNonUniformIndexing` and `WGPUNativeFeature_SpirvShaderPassthrough` removed. By @lisyarus in [#576](https://github.com/gfx-rs/wgpu-native/pull/576).

## [v29.0.0.0](https://github.com/gfx-rs/wgpu-native/releases/tag/v29.0.0.0) - 2026-04-10

### Added

- `WGPUNativeDisplayHandle` tagged union for passing a platform display connection at instance creation. Set `WGPUInstanceExtras::displayHandle` to provide an Xlib, XCB, or Wayland display handle. Required by the GLES backend on Wayland; other backends ignore it. Zero-initialization yields `WGPUNativeDisplayHandleType_None`.
  ```c
  WGPUInstanceExtras extras = {
      .chain = { .sType = WGPUSType_InstanceExtras },
      .displayHandle = {
          .type = WGPUNativeDisplayHandleType_Wayland,
          .data.wayland = { .display = wl_display },
      },
  };
  ```
- `WGPUSurfaceGetCurrentTextureStatus_Occluded` native extension value for `WGPUSurfaceGetCurrentTextureStatus`. Returned by `wgpuSurfaceGetCurrentTexture` when the window is not visible (e.g. minimized or fully behind another window). Currently only produced by the Metal backend on macOS, where acquiring a drawable while occluded would otherwise block for up to one second waiting for vsync. When you receive this status, no texture is returned and the surface remains valid -- skip rendering for the current frame and retry once the window becomes visible again. No reconfiguration is needed.


### Changed
- Updated all wgpu crates to v29
- MSRV bumped from 1.82 to 1.87.
- **Push constants renamed to immediates.** This matches the upstream wgpu rename.
  - `WGPUNativeFeature_PushConstants` -> `WGPUNativeFeature_Immediates`
  - `WGPUNativeLimits::maxPushConstantSize` -> `WGPUNativeLimits::maxImmediateSize`
  - `WGPUPipelineLayoutExtras` no longer takes an array of `WGPUPushConstantRange`. It now takes a single `uint32_t immediateDataSize` representing the total size in bytes.
    ```c
    // Before
    WGPUPushConstantRange range = { .stages = WGPUShaderStage_Compute, .start = 0, .end = 4 };
    WGPUPipelineLayoutExtras extras = {
        .chain = { .sType = WGPUSType_PipelineLayoutExtras },
        .pushConstantRangeCount = 1,
        .pushConstantRanges = &range,
    };

    // After
    WGPUPipelineLayoutExtras extras = {
        .chain = { .sType = WGPUSType_PipelineLayoutExtras },
        .immediateDataSize = sizeof(uint32_t),
    };
    ```
  - `wgpuRenderPassEncoderSetPushConstants` -> `wgpuRenderPassEncoderSetImmediates` (removed `stages` parameter)
  - `wgpuComputePassEncoderSetPushConstants` -> `wgpuComputePassEncoderSetImmediates`
  - `wgpuRenderBundleEncoderSetPushConstants` -> `wgpuRenderBundleEncoderSetImmediates` (removed `stages` parameter)
    ```c
    // Before
    wgpuComputePassEncoderSetPushConstants(encoder, 0, sizeof(uint32_t), &data);
    wgpuRenderPassEncoderSetPushConstants(encoder, WGPUShaderStage_Vertex, 0, sizeof(uint32_t), &data);

    // After
    wgpuComputePassEncoderSetImmediates(encoder, 0, sizeof(uint32_t), &data);
    wgpuRenderPassEncoderSetImmediates(encoder, 0, sizeof(uint32_t), &data);
    ```
  - WGSL shaders must use `var<immediate>` instead of `var<push_constant>`.
- `WGPUNativeFeature_ShaderPrimitiveIndex` removed. Use the standard `WGPUFeatureName_PrimitiveIndex` from `webgpu.h` instead.
- `wgpuQueueGetNativeMetalCommandQueue` now returns `NULL`. The raw `MTLCommandQueue` is no longer publicly accessible in wgpu-hal v29.



### Removed

- `WGPUPushConstantRange` struct.
- `foreign-types-shared` dependency (no longer needed after Metal backend switched to `objc2`).
- `raw-window-handle` feature on `wgpu-core` dependency (removed upstream).
- `WGPUNativeFeature_UniformBufferAndStorageTextureArrayNonUniformIndexing` and `WGPUNativeFeature_SpirvShaderPassthrough` removed @lisyarus
- `wgpuDeviceCreateShaderModuleSpirV` method, replaced with the new `wgpuDeviceCreateShaderModulePassthrough`. By @inner-daemons in [#594](https://github.com/gfx-rs/wgpu-native/pull/594).

## Diffs

- [Unreleased](https://github.com/gfx-rs/wgpu-native/compare/v27.0.4.1...HEAD)
