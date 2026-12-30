use crate::utils::{make_slice, string_view_into_label, string_view_into_str};
use crate::{follow_chain, map_enum, map_enum_with_undefined, new_userdata};
use crate::{native, UncapturedErrorCallback};
use std::borrow::Cow;
use std::num::{NonZeroIsize, NonZeroU32, NonZeroU64};
use std::ptr::NonNull;
use std::sync::Arc;

/// Wrapper around a [`raw_window_handle::RawDisplayHandle`] that implements
/// [`raw_window_handle::HasDisplayHandle`] so it can be stored as a
/// `Box<dyn WgpuHasDisplayHandle>` in an [`wgt::InstanceDescriptor`].
///
/// # Safety
///
/// The caller must ensure the underlying display connection outlives the
/// instance created with this handle.
#[derive(Debug, Clone, Copy)]
struct NativeDisplayHandle(raw_window_handle::RawDisplayHandle);

// SAFETY: Display handle pointers are required to remain valid and thread-safe
// for the lifetime of the wgpu instance.
unsafe impl Send for NativeDisplayHandle {}
unsafe impl Sync for NativeDisplayHandle {}

impl raw_window_handle::HasDisplayHandle for NativeDisplayHandle {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: The caller of map_instance_descriptor guarantees validity.
        Ok(unsafe { raw_window_handle::DisplayHandle::borrow_raw(self.0) })
    }
}

map_enum_with_undefined!(
    map_store_op,
    WGPUStoreOp,
    wgc::command::StoreOp,
    "Unknown store operation",
    Discard,
    Store
);
map_enum_with_undefined!(
    map_filter_mode,
    WGPUFilterMode,
    wgt::FilterMode,
    "Unknown filter mode",
    Nearest,
    Linear
);
map_enum_with_undefined!(
    map_mipmap_filter_mode,
    WGPUMipmapFilterMode,
    wgt::MipmapFilterMode,
    "Unknown mipmap filter mode",
    Nearest,
    Linear
);
map_enum_with_undefined!(
    map_compare_function,
    WGPUCompareFunction,
    wgt::CompareFunction,
    Never,
    Less,
    Equal,
    LessEqual,
    Greater,
    NotEqual,
    GreaterEqual,
    Always
);
pub fn map_texture_aspect(aspect: native::WGPUTextureAspect) -> Option<wgt::TextureAspect> {
    match aspect {
        native::WGPUTextureAspect_All => Some(wgt::TextureAspect::All),
        native::WGPUTextureAspect_StencilOnly => Some(wgt::TextureAspect::StencilOnly),
        native::WGPUTextureAspect_DepthOnly => Some(wgt::TextureAspect::DepthOnly),
        // Native-only plane aspects (see wgpu.h) for multi-planar formats (NV12,
        // P010, …). These are `#define`d values, not enum variants, so compare in
        // guards rather than match patterns.
        other if other == native::WGPUTextureAspect_Plane0 as native::WGPUTextureAspect => {
            Some(wgt::TextureAspect::Plane0)
        }
        other if other == native::WGPUTextureAspect_Plane1 as native::WGPUTextureAspect => {
            Some(wgt::TextureAspect::Plane1)
        }
        other if other == native::WGPUTextureAspect_Plane2 as native::WGPUTextureAspect => {
            Some(wgt::TextureAspect::Plane2)
        }
        _ => None,
    }
}
map_enum_with_undefined!(
    map_present_mode,
    WGPUPresentMode,
    wgt::PresentMode,
    "Unknown present mode",
    Immediate,
    Mailbox,
    Fifo,
    FifoRelaxed
);
map_enum_with_undefined!(
    map_primitive_topology,
    WGPUPrimitiveTopology,
    wgt::PrimitiveTopology,
    "Unknown primitive topology",
    PointList,
    LineList,
    LineStrip,
    TriangleList,
    TriangleStrip
);
map_enum!(
    map_index_format,
    WGPUIndexFormat,
    wgt::IndexFormat,
    Uint16,
    Uint32
);
map_enum_with_undefined!(
    map_blend_factor,
    WGPUBlendFactor,
    wgt::BlendFactor,
    "Unknown blend factor",
    Zero,
    One,
    Src,
    OneMinusSrc,
    SrcAlpha,
    OneMinusSrcAlpha,
    Dst,
    OneMinusDst,
    DstAlpha,
    OneMinusDstAlpha,
    SrcAlphaSaturated,
    Constant,
    OneMinusConstant,
    Src1,
    OneMinusSrc1,
    Src1Alpha,
    OneMinusSrc1Alpha
);
map_enum_with_undefined!(
    map_blend_operation,
    WGPUBlendOperation,
    wgt::BlendOperation,
    "Unknown blend operation",
    Add,
    Subtract,
    ReverseSubtract,
    Min,
    Max
);
map_enum_with_undefined!(
    map_stencil_operation,
    WGPUStencilOperation,
    wgt::StencilOperation,
    "Unknown stencil operation",
    Keep,
    Zero,
    Replace,
    Invert,
    IncrementClamp,
    DecrementClamp,
    IncrementWrap,
    DecrementWrap
);
map_enum!(
    map_vertex_format,
    WGPUVertexFormat,
    wgt::VertexFormat,
    Uint8:Uint8,
    Uint8x2:Uint8x2,
    Uint8x4:Uint8x4,
    Sint8:Sint8,
    Sint8x2:Sint8x2,
    Sint8x4:Sint8x4,
    Unorm8:Unorm8,
    Unorm8x2:Unorm8x2,
    Unorm8x4:Unorm8x4,
    Snorm8:Snorm8,
    Snorm8x2:Snorm8x2,
    Snorm8x4:Snorm8x4,
    Uint16:Uint16,
    Uint16x2:Uint16x2,
    Uint16x4:Uint16x4,
    Sint16:Sint16,
    Sint16x2:Sint16x2,
    Sint16x4:Sint16x4,
    Unorm16:Unorm16,
    Unorm16x2:Unorm16x2,
    Unorm16x4:Unorm16x4,
    Snorm16:Snorm16,
    Snorm16x2:Snorm16x2,
    Snorm16x4:Snorm16x4,
    Float16:Float16,
    Float16x2:Float16x2,
    Float16x4:Float16x4,
    Float32:Float32,
    Float32x2:Float32x2,
    Float32x3:Float32x3,
    Float32x4:Float32x4,
    Uint32:Uint32,
    Uint32x2:Uint32x2,
    Uint32x3:Uint32x3,
    Uint32x4:Uint32x4,
    Sint32:Sint32,
    Sint32x2:Sint32x2,
    Sint32x3:Sint32x3,
    Sint32x4:Sint32x4,
    Unorm10_10_10_2:Unorm10_10_10_2,
    Unorm8x4BGRA:Unorm8x4Bgra
);

#[cfg(feature = "glsl")]
map_enum!(
    map_shader_stage,
    WGPUShaderStage,
    naga::ShaderStage,
    Vertex,
    Fragment,
    Compute
);

map_enum!(
    map_composite_alpha_mode,
    WGPUCompositeAlphaMode,
    wgt::CompositeAlphaMode,
    Auto: Auto,
    Opaque: Opaque,
    Premultiplied: PreMultiplied,
    Unpremultiplied: PostMultiplied,
    Inherit: Inherit
);

map_enum!(
    map_gles3_minor_version,
    WGPUGles3MinorVersion,
    wgt::Gles3MinorVersion,
    "Unknown gles3 minor version",
    Automatic,
    Version0,
    Version1,
    Version2
);

pub const WGPU_NATIVE_STORAGE_TEXTURE_ACCESS_ATOMIC: native::WGPUStorageTextureAccess =
    native::WGPUStorageTextureAccess_Atomic as native::WGPUStorageTextureAccess;

pub const WGPU_NATIVE_TEXTURE_FORMAT_R64_UINT: native::WGPUTextureFormat =
    native::WGPUNativeTextureFormat_R64Uint as native::WGPUTextureFormat;

pub fn map_storage_texture_access(
    value: native::WGPUStorageTextureAccess,
) -> Option<wgt::StorageTextureAccess> {
    match value {
        native::WGPUStorageTextureAccess_Undefined => None,
        native::WGPUStorageTextureAccess_WriteOnly => Some(wgt::StorageTextureAccess::WriteOnly),
        native::WGPUStorageTextureAccess_ReadOnly => Some(wgt::StorageTextureAccess::ReadOnly),
        native::WGPUStorageTextureAccess_ReadWrite => Some(wgt::StorageTextureAccess::ReadWrite),
        WGPU_NATIVE_STORAGE_TEXTURE_ACCESS_ATOMIC => Some(wgt::StorageTextureAccess::Atomic),
        x => panic!("Unknown storage texture access: {x}"),
    }
}

map_enum_with_undefined!(
    map_sampler_border_color,
    WGPUSamplerBorderColor,
    wgt::SamplerBorderColor,
    "Unknown sampler border color",
    TransparentBlack,
    OpaqueBlack,
    OpaqueWhite,
    Zero
);

// These are defined as UINT64_MAX in the header, but bindgen currently can't process that define.
// See https://github.com/rust-lang/rust-bindgen/issues/2822
pub const WGPU_WHOLE_SIZE: u64 = u64::MAX;
pub const WGPU_LIMIT_U64_UNDEFINED: u64 = u64::MAX;
// it's SIZE_MAX in headers but it's not available in some compilers
pub const WGPU_WHOLE_MAP_SIZE: usize = usize::MAX;
pub const WGPU_STRLEN: usize = usize::MAX;

#[inline]
pub fn map_extent3d(native: &native::WGPUExtent3D) -> wgt::Extent3d {
    wgt::Extent3d {
        width: native.width,
        height: native.height,
        depth_or_array_layers: native.depthOrArrayLayers,
    }
}

#[inline]
pub fn map_origin3d(native: &native::WGPUOrigin3D) -> wgt::Origin3d {
    wgt::Origin3d {
        x: native.x,
        y: native.y,
        z: native.z,
    }
}

#[inline]
pub fn map_address_mode(mode: native::WGPUAddressMode) -> Option<wgt::AddressMode> {
    match mode {
        native::WGPUAddressMode_Undefined => None,
        native::WGPUAddressMode_ClampToEdge => Some(wgt::AddressMode::ClampToEdge),
        native::WGPUAddressMode_Repeat => Some(wgt::AddressMode::Repeat),
        native::WGPUAddressMode_MirrorRepeat => Some(wgt::AddressMode::MirrorRepeat),
        native::WGPUNativeAddressMode_ClampToBorder => Some(wgt::AddressMode::ClampToBorder),
        _ => panic!("Unknown address mode"),
    }
}

#[inline]
pub fn map_instance_backend_flags(flags: native::WGPUInstanceBackend) -> wgt::Backends {
    if flags == native::WGPUInstanceBackend_All {
        return wgt::Backends::all();
    }

    let mut result = wgt::Backends::empty();
    if (flags & native::WGPUInstanceBackend_BrowserWebGPU) != 0 {
        result |= wgt::Backends::BROWSER_WEBGPU;
    }
    if (flags & native::WGPUInstanceBackend_Vulkan) != 0 {
        result |= wgt::Backends::VULKAN;
    }
    if (flags & native::WGPUInstanceBackend_GL) != 0 {
        result |= wgt::Backends::GL;
    }
    if (flags & native::WGPUInstanceBackend_Metal) != 0 {
        result |= wgt::Backends::METAL;
    }
    if (flags & native::WGPUInstanceBackend_DX12) != 0 {
        result |= wgt::Backends::DX12;
    }
    result
}

#[inline]
pub fn map_instance_flags(flags: native::WGPUInstanceFlag) -> wgt::InstanceFlags {
    let mut result = wgt::InstanceFlags::empty();

    // Actual single-bit flags
    if (flags & native::WGPUInstanceFlag_Debug) != 0 {
        result.insert(wgt::InstanceFlags::DEBUG);
    }
    if (flags & native::WGPUInstanceFlag_Validation) != 0 {
        result.insert(wgt::InstanceFlags::VALIDATION);
    }
    if (flags & native::WGPUInstanceFlag_DiscardHalLabels) != 0 {
        result.insert(wgt::InstanceFlags::DISCARD_HAL_LABELS);
    }
    if (flags & native::WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter) != 0 {
        result.insert(wgt::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER);
    }
    if (flags & native::WGPUInstanceFlag_GPUBasedValidation) != 0 {
        result.insert(wgt::InstanceFlags::GPU_BASED_VALIDATION);
    }
    if (flags & native::WGPUInstanceFlag_ValidationIndirectCall) != 0 {
        result.insert(wgt::InstanceFlags::VALIDATION_INDIRECT_CALL);
    }
    if (flags & native::WGPUInstanceFlag_AutomaticTimestampNormalization) != 0 {
        result.insert(wgt::InstanceFlags::AUTOMATIC_TIMESTAMP_NORMALIZATION);
    }
    if (flags & native::WGPUInstanceFlag_StrictWebgpuCompliance) != 0 {
        result.insert(wgt::InstanceFlags::STRICT_WEBGPU_COMPLIANCE);
    }

    // Convenience helpers
    if (flags & native::WGPUInstanceFlag_Default) != 0 {
        result.insert(wgt::InstanceFlags::default());
    }
    if (flags & native::WGPUInstanceFlag_Debugging) != 0 {
        result.insert(wgt::InstanceFlags::debugging());
    }
    if (flags & native::WGPUInstanceFlag_AdvancedDebugging) != 0 {
        result.insert(wgt::InstanceFlags::advanced_debugging());
    }
    if (flags & native::WGPUInstanceFlag_WithEnv) != 0 {
        result.insert(wgt::InstanceFlags::empty().with_env());
    }

    result
}

map_enum!(
    map_gl_fence_behavior,
    WGPUGLFenceBehaviour,
    wgt::GlFenceBehavior,
    "Unknown gl fence behavior",
    Normal,
    AutoFinish
);

#[inline]
pub unsafe fn map_instance_descriptor(
    _base: &native::WGPUInstanceDescriptor,
    extras: Option<&native::WGPUInstanceExtras>,
) -> wgt::InstanceDescriptor {
    if let Some(extras) = extras {
        let dx12_shader_compiler = match extras.dx12ShaderCompiler {
            native::WGPUDx12Compiler_Fxc => wgt::Dx12Compiler::Fxc,
            native::WGPUDx12Compiler_Dxc => match string_view_into_str(extras.dxcPath) {
                Some(dxc_path) => wgt::Dx12Compiler::DynamicDxc {
                    dxc_path: dxc_path.to_string(),
                },
                _ => wgt::Dx12Compiler::StaticDxc,
            },
            _ => wgt::Dx12Compiler::default(),
        };

        let dx12_presentation_system = match extras.dx12PresentationSystem {
            native::WGPUDx12SwapchainKind_DxgiFromHwnd => wgt::Dx12SwapchainKind::DxgiFromHwnd,
            native::WGPUDx12SwapchainKind_DxgiFromVisual => wgt::Dx12SwapchainKind::DxgiFromVisual,
            _ => wgt::Dx12SwapchainKind::default(),
        };

        let for_resource_creation = unsafe { extras.budgetForDeviceCreation.as_ref() }.copied();
        let for_device_loss = unsafe { extras.budgetForDeviceLoss.as_ref() }.copied();

        let display = map_native_display_handle(&extras.displayHandle);

        wgt::InstanceDescriptor {
            backends: map_instance_backend_flags(extras.backends as native::WGPUInstanceBackend),
            backend_options: wgt::BackendOptions {
                gl: wgt::GlBackendOptions {
                    gles_minor_version: map_gles3_minor_version(extras.gles3MinorVersion),
                    fence_behavior: map_gl_fence_behavior(extras.glFenceBehaviour),
                    debug_fns: Default::default(),
                },
                dx12: wgt::Dx12BackendOptions {
                    shader_compiler: dx12_shader_compiler,
                    presentation_system: dx12_presentation_system,
                    ..Default::default()
                },
                vulkan: Default::default(),
                noop: Default::default(),
            },
            flags: map_instance_flags(extras.flags),
            memory_budget_thresholds: wgt::MemoryBudgetThresholds {
                for_device_loss,
                for_resource_creation,
            },
            display,
        }
    } else {
        wgt::InstanceDescriptor::new_without_display_handle()
    }
}

/// Convert a C [`native::WGPUNativeDisplayHandle`] tagged union into an
/// optional boxed display handle suitable for [`wgt::InstanceDescriptor::display`].
///
/// # Safety
///
/// Pointer fields inside the active union variant must be valid and non-null
/// when the type is not `None`.
unsafe fn map_native_display_handle(
    handle: &native::WGPUNativeDisplayHandle,
) -> Option<Box<dyn wgt::WgpuHasDisplayHandle>> {
    let raw = match handle.type_ {
        native::WGPUNativeDisplayHandleType_None => return None,
        native::WGPUNativeDisplayHandleType_Xlib => {
            let xlib = unsafe { &handle.data.xlib };
            let display = NonNull::new(xlib.display)
                .expect("WGPUXlibDisplayHandle::display must not be NULL");
            raw_window_handle::RawDisplayHandle::Xlib(raw_window_handle::XlibDisplayHandle::new(
                Some(display),
                xlib.screen,
            ))
        }
        native::WGPUNativeDisplayHandleType_Xcb => {
            let xcb = unsafe { &handle.data.xcb };
            let connection = NonNull::new(xcb.connection)
                .expect("WGPUXcbDisplayHandle::connection must not be NULL");
            raw_window_handle::RawDisplayHandle::Xcb(raw_window_handle::XcbDisplayHandle::new(
                Some(connection),
                xcb.screen,
            ))
        }
        native::WGPUNativeDisplayHandleType_Wayland => {
            let wl = unsafe { &handle.data.wayland };
            let display = NonNull::new(wl.display)
                .expect("WGPUWaylandDisplayHandle::display must not be NULL");
            raw_window_handle::RawDisplayHandle::Wayland(
                raw_window_handle::WaylandDisplayHandle::new(display),
            )
        }
        other => panic!("unknown WGPUNativeDisplayHandleType: {other}"),
    };

    Some(Box::new(NativeDisplayHandle(raw)))
}

#[inline]
pub(crate) unsafe fn map_device_descriptor<'a>(
    des: &native::WGPUDeviceDescriptor,
    base_limits: wgt::Limits,
    extras: Option<&native::WGPUDeviceExtras>,
    device_extras: Option<&native::WGPUDeviceDescriptorExtras>,
) -> (
    wgt::DeviceDescriptor<wgc::Label<'a>>,
    Option<UncapturedErrorCallback>,
) {
    // WGPUDeviceDescriptorExtras takes precedence over the legacy WGPUDeviceExtras memory fields.
    let memory_hints = match (device_extras, extras) {
        (Some(e), _) => match e.memoryHints {
            native::WGPUMemoryHints_MemoryUsage => wgt::MemoryHints::MemoryUsage,
            native::WGPUMemoryHints_Manual => wgt::MemoryHints::Manual {
                suballocated_device_memory_block_size: e.suballocatedDeviceMemoryBlockSizeMin
                    ..e.suballocatedDeviceMemoryBlockSizeMax,
            },
            _ => wgt::MemoryHints::Performance,
        },
        (None, Some(e)) => match e.memoryHints {
            native::WGPUMemoryHints_MemoryUsage => wgt::MemoryHints::MemoryUsage,
            native::WGPUMemoryHints_Manual => wgt::MemoryHints::Manual {
                suballocated_device_memory_block_size: e.suballocatedDeviceMemoryBlockSizeStart
                    ..e.suballocatedDeviceMemoryBlockSizeEnd,
            },
            _ => wgt::MemoryHints::Performance,
        },
        (None, None) => wgt::MemoryHints::default(),
    };
    let experimental_features = match device_extras {
        Some(e) if e.experimentalFeaturesEnabled != 0 => unsafe {
            wgt::ExperimentalFeatures::enabled()
        },
        _ => wgt::ExperimentalFeatures::disabled(),
    };
    (
        wgt::DeviceDescriptor {
            label: string_view_into_label(des.label),
            required_features: map_features(make_slice(
                des.requiredFeatures,
                des.requiredFeatureCount,
            )),
            required_limits: match unsafe { des.requiredLimits.as_ref() } {
                Some(required_limits) => unsafe {
                    follow_chain!(
                        map_required_limits((required_limits, base_limits),
                        WGPUSType_NativeLimits => native::WGPUNativeLimits,
                        WGPUSType_CompatibilityModeLimits => native::WGPUCompatibilityModeLimits)
                    )
                },
                None => base_limits,
            },
            // The default queue was unlabelled before wgpu-types gained this field.
            default_queue: Default::default(),
            memory_hints,
            trace: Default::default(),
            experimental_features,
        },
        match des.uncapturedErrorCallbackInfo.callback {
            None => None,
            callback => Some(UncapturedErrorCallback {
                callback,
                userdata: new_userdata!(des.uncapturedErrorCallbackInfo),
            }),
        },
    )
}

#[inline]
pub unsafe fn map_pipeline_layout_descriptor<'a>(
    des: &native::WGPUPipelineLayoutDescriptor,
) -> wgc::binding_model::PipelineLayoutDescriptor<'a> {
    let bind_group_layouts = make_slice(des.bindGroupLayouts, des.bindGroupLayoutCount)
        .iter()
        // A null layout is a gap: a bind group that the pipeline does not use.
        .map(|layout| layout.as_ref().map(|layout| layout.raw.clone()))
        .collect::<Vec<_>>();

    let immediate_size = des.immediateSize;

    wgc::binding_model::PipelineLayoutDescriptor {
        label: string_view_into_label(des.label),
        bind_group_layouts: Cow::from(bind_group_layouts),
        immediate_size,
    }
}

#[inline]
pub fn write_limits_struct(wgt_limits: wgt::Limits, limits: &mut native::WGPULimits) {
    limits.maxTextureDimension1D = wgt_limits.max_texture_dimension_1d;
    limits.maxTextureDimension2D = wgt_limits.max_texture_dimension_2d;
    limits.maxTextureDimension3D = wgt_limits.max_texture_dimension_3d;
    limits.maxTextureArrayLayers = wgt_limits.max_texture_array_layers;
    limits.maxBindGroups = wgt_limits.max_bind_groups;
    // TODO: not yet in wgt
    // limits.maxBindGroupsPlusVertexBuffers = wgt_limits.max_bind_groups_plus_vertex_buffers;
    limits.maxBindingsPerBindGroup = wgt_limits.max_bindings_per_bind_group;
    limits.maxDynamicUniformBuffersPerPipelineLayout =
        wgt_limits.max_dynamic_uniform_buffers_per_pipeline_layout;
    limits.maxDynamicStorageBuffersPerPipelineLayout =
        wgt_limits.max_dynamic_storage_buffers_per_pipeline_layout;
    limits.maxSampledTexturesPerShaderStage = wgt_limits.max_sampled_textures_per_shader_stage;
    limits.maxSamplersPerShaderStage = wgt_limits.max_samplers_per_shader_stage;
    limits.maxStorageBuffersPerShaderStage = wgt_limits.max_storage_buffers_per_shader_stage;
    limits.maxStorageTexturesPerShaderStage = wgt_limits.max_storage_textures_per_shader_stage;
    limits.maxUniformBuffersPerShaderStage = wgt_limits.max_uniform_buffers_per_shader_stage;
    limits.maxUniformBufferBindingSize = wgt_limits.max_uniform_buffer_binding_size as _;
    limits.maxStorageBufferBindingSize = wgt_limits.max_storage_buffer_binding_size as _;
    limits.minUniformBufferOffsetAlignment = wgt_limits.min_uniform_buffer_offset_alignment;
    limits.minStorageBufferOffsetAlignment = wgt_limits.min_storage_buffer_offset_alignment;
    limits.maxVertexBuffers = wgt_limits.max_vertex_buffers;
    limits.maxBufferSize = wgt_limits.max_buffer_size;
    limits.maxVertexAttributes = wgt_limits.max_vertex_attributes;
    limits.maxVertexBufferArrayStride = wgt_limits.max_vertex_buffer_array_stride;
    limits.maxInterStageShaderVariables = wgt_limits.max_inter_stage_shader_variables;
    limits.maxColorAttachments = wgt_limits.max_color_attachments;
    limits.maxColorAttachmentBytesPerSample = wgt_limits.max_color_attachment_bytes_per_sample;
    limits.maxComputeWorkgroupStorageSize = wgt_limits.max_compute_workgroup_storage_size;
    limits.maxComputeInvocationsPerWorkgroup = wgt_limits.max_compute_invocations_per_workgroup;
    limits.maxComputeWorkgroupSizeX = wgt_limits.max_compute_workgroup_size_x;
    limits.maxComputeWorkgroupSizeY = wgt_limits.max_compute_workgroup_size_y;
    limits.maxComputeWorkgroupSizeZ = wgt_limits.max_compute_workgroup_size_z;
    limits.maxComputeWorkgroupsPerDimension = wgt_limits.max_compute_workgroups_per_dimension;
    limits.maxImmediateSize = wgt_limits.max_immediate_size;

    let mut chain = limits.nextInChain;
    while let Some(next) = unsafe { chain.as_ref() } {
        if next.sType == native::WGPUSType_NativeLimits {
            let native_limits = unsafe { &mut *chain.cast::<native::WGPUNativeLimits>() };
            native_limits.maxNonSamplerBindings = wgt_limits.max_non_sampler_bindings;
            native_limits.maxBindingArrayElementsPerShaderStage =
                wgt_limits.max_binding_array_elements_per_shader_stage;
            native_limits.maxBindingArraySamplerElementsPerShaderStage =
                wgt_limits.max_binding_array_sampler_elements_per_shader_stage;
            native_limits.maxMultiviewViewCount = wgt_limits.max_multiview_view_count;
            native_limits.maxBindingArrayAccelerationStructureElementsPerShaderStage =
                wgt_limits.max_binding_array_acceleration_structure_elements_per_shader_stage;
            native_limits.maxTaskWorkgroupTotalCount = wgt_limits.max_task_workgroup_total_count;
            native_limits.maxTaskWorkgroupsPerDimension =
                wgt_limits.max_task_workgroups_per_dimension;
            native_limits.maxMeshWorkgroupTotalCount = wgt_limits.max_mesh_workgroup_total_count;
            native_limits.maxMeshWorkgroupsPerDimension =
                wgt_limits.max_mesh_workgroups_per_dimension;
            native_limits.maxTaskInvocationsPerWorkgroup =
                wgt_limits.max_task_invocations_per_workgroup;
            native_limits.maxTaskInvocationsPerDimension =
                wgt_limits.max_task_invocations_per_dimension;
            native_limits.maxMeshInvocationsPerWorkgroup =
                wgt_limits.max_mesh_invocations_per_workgroup;
            native_limits.maxMeshInvocationsPerDimension =
                wgt_limits.max_mesh_invocations_per_dimension;
            native_limits.maxTaskPayloadSize = wgt_limits.max_task_payload_size;
            native_limits.maxMeshOutputVertices = wgt_limits.max_mesh_output_vertices;
            native_limits.maxMeshOutputPrimitives = wgt_limits.max_mesh_output_primitives;
            native_limits.maxMeshOutputLayers = wgt_limits.max_mesh_output_layers;
            native_limits.maxMeshMultiviewViewCount = wgt_limits.max_mesh_multiview_view_count;
            native_limits.maxBlasPrimitiveCount = wgt_limits.max_blas_primitive_count;
            native_limits.maxBlasGeometryCount = wgt_limits.max_blas_geometry_count;
            native_limits.maxTlasInstanceCount = wgt_limits.max_tlas_instance_count;
            native_limits.maxAccelerationStructuresPerShaderStage =
                wgt_limits.max_acceleration_structures_per_shader_stage;
            native_limits.maxBuffersAndAccelerationStructuresPerShaderStage =
                wgt_limits.max_buffers_and_acceleration_structures_per_shader_stage;
            native_limits.maxRayDispatchCount = wgt_limits.max_ray_dispatch_count;
            native_limits.maxRayRecursionDepth = wgt_limits.max_ray_recursion_depth;
        } else if next.sType == native::WGPUSType_CompatibilityModeLimits {
            let compatibility =
                unsafe { &mut *chain.cast::<native::WGPUCompatibilityModeLimits>() };
            compatibility.maxStorageBuffersInVertexStage =
                wgt_limits.max_storage_buffers_in_vertex_stage;
            compatibility.maxStorageTexturesInVertexStage =
                wgt_limits.max_storage_textures_in_vertex_stage;
            compatibility.maxStorageBuffersInFragmentStage =
                wgt_limits.max_storage_buffers_in_fragment_stage;
            compatibility.maxStorageTexturesInFragmentStage =
                wgt_limits.max_storage_textures_in_fragment_stage;
        }
        chain = next.next;
    }
}

#[inline]
pub fn map_required_limits(
    limits: &native::WGPULimits,
    base_limits: wgt::Limits,
    extras: Option<&native::WGPUNativeLimits>,
    compatibility: Option<&native::WGPUCompatibilityModeLimits>,
) -> wgt::Limits {
    let mut wgt_limits = base_limits;
    if limits.maxTextureDimension1D != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_texture_dimension_1d = limits.maxTextureDimension1D;
    }
    if limits.maxTextureDimension2D != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_texture_dimension_2d = limits.maxTextureDimension2D;
    }
    if limits.maxTextureDimension3D != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_texture_dimension_3d = limits.maxTextureDimension3D;
    }
    if limits.maxTextureArrayLayers != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_texture_array_layers = limits.maxTextureArrayLayers;
    }
    if limits.maxBindGroups != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_bind_groups = limits.maxBindGroups;
    }
    // TODO: not yet in wgt
    // if limits.maxBindGroupsPlusVertexBuffers != native::WGPU_LIMIT_U32_UNDEFINED {
    //     wgt_limits.max_bind_groups_plus_vertex_buffers = limits.maxBindGroupsPlusVertexBuffers;
    // }
    if limits.maxBindingsPerBindGroup != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_bindings_per_bind_group = limits.maxBindingsPerBindGroup;
    }
    if limits.maxDynamicUniformBuffersPerPipelineLayout != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_dynamic_uniform_buffers_per_pipeline_layout =
            limits.maxDynamicUniformBuffersPerPipelineLayout;
    }
    if limits.maxDynamicStorageBuffersPerPipelineLayout != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_dynamic_storage_buffers_per_pipeline_layout =
            limits.maxDynamicStorageBuffersPerPipelineLayout;
    }
    if limits.maxSampledTexturesPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_sampled_textures_per_shader_stage = limits.maxSampledTexturesPerShaderStage;
    }
    if limits.maxSamplersPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_samplers_per_shader_stage = limits.maxSamplersPerShaderStage;
    }
    if limits.maxStorageBuffersPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_storage_buffers_per_shader_stage = limits.maxStorageBuffersPerShaderStage;
    }
    if limits.maxStorageTexturesPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_storage_textures_per_shader_stage = limits.maxStorageTexturesPerShaderStage;
    }
    if limits.maxUniformBuffersPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_uniform_buffers_per_shader_stage = limits.maxUniformBuffersPerShaderStage;
    }
    if limits.maxUniformBufferBindingSize != WGPU_LIMIT_U64_UNDEFINED {
        wgt_limits.max_uniform_buffer_binding_size = limits.maxUniformBufferBindingSize;
    }
    if limits.maxStorageBufferBindingSize != WGPU_LIMIT_U64_UNDEFINED {
        wgt_limits.max_storage_buffer_binding_size = limits.maxStorageBufferBindingSize;
    }
    if limits.minUniformBufferOffsetAlignment != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.min_uniform_buffer_offset_alignment = limits.minUniformBufferOffsetAlignment;
    }
    if limits.minStorageBufferOffsetAlignment != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.min_storage_buffer_offset_alignment = limits.minStorageBufferOffsetAlignment;
    }
    if limits.maxVertexBuffers != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_vertex_buffers = limits.maxVertexBuffers;
    }
    if limits.maxBufferSize != WGPU_LIMIT_U64_UNDEFINED {
        wgt_limits.max_buffer_size = limits.maxBufferSize;
    }
    if limits.maxVertexAttributes != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_vertex_attributes = limits.maxVertexAttributes;
    }
    if limits.maxVertexBufferArrayStride != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_vertex_buffer_array_stride = limits.maxVertexBufferArrayStride;
    }
    if limits.maxInterStageShaderVariables != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_inter_stage_shader_variables = limits.maxInterStageShaderVariables;
    }
    if limits.maxColorAttachments != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_color_attachments = limits.maxColorAttachments;
    }
    if limits.maxColorAttachmentBytesPerSample != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_color_attachment_bytes_per_sample = limits.maxColorAttachmentBytesPerSample;
    }
    if limits.maxComputeWorkgroupStorageSize != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_workgroup_storage_size = limits.maxComputeWorkgroupStorageSize;
    }
    if limits.maxComputeInvocationsPerWorkgroup != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_invocations_per_workgroup = limits.maxComputeInvocationsPerWorkgroup;
    }
    if limits.maxComputeWorkgroupSizeX != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_workgroup_size_x = limits.maxComputeWorkgroupSizeX;
    }
    if limits.maxComputeWorkgroupSizeY != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_workgroup_size_y = limits.maxComputeWorkgroupSizeY;
    }
    if limits.maxComputeWorkgroupSizeZ != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_workgroup_size_z = limits.maxComputeWorkgroupSizeZ;
    }
    if limits.maxComputeWorkgroupsPerDimension != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_compute_workgroups_per_dimension = limits.maxComputeWorkgroupsPerDimension;
    }
    if limits.maxImmediateSize != native::WGPU_LIMIT_U32_UNDEFINED {
        wgt_limits.max_immediate_size = limits.maxImmediateSize;
    }
    if let Some(limits) = compatibility {
        if limits.maxStorageBuffersInVertexStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_storage_buffers_in_vertex_stage = limits.maxStorageBuffersInVertexStage;
        }
        if limits.maxStorageTexturesInVertexStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_storage_textures_in_vertex_stage =
                limits.maxStorageTexturesInVertexStage;
        }
        if limits.maxStorageBuffersInFragmentStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_storage_buffers_in_fragment_stage =
                limits.maxStorageBuffersInFragmentStage;
        }
        if limits.maxStorageTexturesInFragmentStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_storage_textures_in_fragment_stage =
                limits.maxStorageTexturesInFragmentStage;
        }
    }
    if let Some(limits) = extras {
        if limits.maxNonSamplerBindings != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_non_sampler_bindings = limits.maxNonSamplerBindings;
        }
        if limits.maxBindingArrayElementsPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_binding_array_elements_per_shader_stage =
                limits.maxBindingArrayElementsPerShaderStage;
        }
        if limits.maxBindingArraySamplerElementsPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_binding_array_sampler_elements_per_shader_stage =
                limits.maxBindingArraySamplerElementsPerShaderStage;
        }
        if limits.maxMultiviewViewCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_multiview_view_count = limits.maxMultiviewViewCount;
        }
        if limits.maxBindingArrayAccelerationStructureElementsPerShaderStage
            != native::WGPU_LIMIT_U32_UNDEFINED
        {
            wgt_limits.max_binding_array_acceleration_structure_elements_per_shader_stage =
                limits.maxBindingArrayAccelerationStructureElementsPerShaderStage;
        }
        if limits.maxTaskWorkgroupTotalCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_task_workgroup_total_count = limits.maxTaskWorkgroupTotalCount;
        }
        if limits.maxTaskWorkgroupsPerDimension != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_task_workgroups_per_dimension = limits.maxTaskWorkgroupsPerDimension;
        }
        if limits.maxMeshWorkgroupTotalCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_workgroup_total_count = limits.maxMeshWorkgroupTotalCount;
        }
        if limits.maxMeshWorkgroupsPerDimension != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_workgroups_per_dimension = limits.maxMeshWorkgroupsPerDimension;
        }
        if limits.maxTaskInvocationsPerWorkgroup != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_task_invocations_per_workgroup = limits.maxTaskInvocationsPerWorkgroup;
        }
        if limits.maxTaskInvocationsPerDimension != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_task_invocations_per_dimension = limits.maxTaskInvocationsPerDimension;
        }
        if limits.maxMeshInvocationsPerWorkgroup != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_invocations_per_workgroup = limits.maxMeshInvocationsPerWorkgroup;
        }
        if limits.maxMeshInvocationsPerDimension != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_invocations_per_dimension = limits.maxMeshInvocationsPerDimension;
        }
        if limits.maxTaskPayloadSize != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_task_payload_size = limits.maxTaskPayloadSize;
        }
        if limits.maxMeshOutputVertices != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_output_vertices = limits.maxMeshOutputVertices;
        }
        if limits.maxMeshOutputPrimitives != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_output_primitives = limits.maxMeshOutputPrimitives;
        }
        if limits.maxMeshOutputLayers != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_output_layers = limits.maxMeshOutputLayers;
        }
        if limits.maxMeshMultiviewViewCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_mesh_multiview_view_count = limits.maxMeshMultiviewViewCount;
        }
        if limits.maxBlasPrimitiveCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_blas_primitive_count = limits.maxBlasPrimitiveCount;
        }
        if limits.maxBlasGeometryCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_blas_geometry_count = limits.maxBlasGeometryCount;
        }
        if limits.maxTlasInstanceCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_tlas_instance_count = limits.maxTlasInstanceCount;
        }
        if limits.maxAccelerationStructuresPerShaderStage != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_acceleration_structures_per_shader_stage =
                limits.maxAccelerationStructuresPerShaderStage;
        }
        if limits.maxBuffersAndAccelerationStructuresPerShaderStage
            != native::WGPU_LIMIT_U32_UNDEFINED
        {
            wgt_limits.max_buffers_and_acceleration_structures_per_shader_stage =
                limits.maxBuffersAndAccelerationStructuresPerShaderStage;
        }
        if limits.maxRayDispatchCount != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_ray_dispatch_count = limits.maxRayDispatchCount;
        }
        if limits.maxRayRecursionDepth != native::WGPU_LIMIT_U32_UNDEFINED {
            wgt_limits.max_ray_recursion_depth = limits.maxRayRecursionDepth;
        }
    }
    wgt_limits
}

#[derive(Debug, thiserror::Error)]
pub enum ShaderParseError {
    #[cfg(feature = "spirv")]
    #[error(transparent)]
    Spirv(#[from] naga::front::spv::Error),
    #[cfg(feature = "glsl")]
    #[error(transparent)]
    Glsl(#[from] naga::front::glsl::ParseErrors),
}

impl wgt::error::WebGpuError for ShaderParseError {
    fn webgpu_error_type(&self) -> wgt::error::ErrorType {
        // Shader source that fails to parse is a validation error.
        wgt::error::ErrorType::Validation
    }
}

#[inline]
pub unsafe fn map_shader_module<'a>(
    _: &native::WGPUShaderModuleDescriptor,
    _spirv: Option<&native::WGPUShaderSourceSPIRV>,
    _wgsl: Option<&native::WGPUShaderSourceWGSL>,
    _glsl: Option<&native::WGPUShaderSourceGLSL>,
) -> Result<wgc::pipeline::ShaderModuleSource<'a>, ShaderParseError> {
    #[cfg(feature = "wgsl")]
    if let Some(wgsl) = _wgsl {
        let str_slice: &str = string_view_into_str(wgsl.code).unwrap_or("");
        return Ok(wgc::pipeline::ShaderModuleSource::Wgsl(Cow::Borrowed(
            str_slice,
        )));
    }

    #[cfg(feature = "spirv")]
    if let Some(spirv) = _spirv {
        let slice = make_slice(spirv.code, spirv.codeSize as usize);
        // Parse the given shader code and store its representation.
        let options = naga::front::spv::Options {
            adjust_coordinate_space: false, // we require NDC_Y_UP feature
            strict_capabilities: true,
            block_ctx_dump_prefix: None,
        };
        let frontend = naga::front::spv::Frontend::new(slice.iter().cloned(), &options);
        match frontend.parse() {
            Ok(module) => return Ok(wgc::pipeline::ShaderModuleSource::Naga(Cow::Owned(module))),
            Err(cause) => return Err(ShaderParseError::Spirv(cause)),
        };
    }

    #[cfg(feature = "glsl")]
    if let Some(glsl) = _glsl {
        let str_slice: &str = string_view_into_str(glsl.code).unwrap_or("");
        let mut options = naga::front::glsl::Options::from(
            map_shader_stage(glsl.stage)
                .expect("invalid shader stage for shader module glsl descriptor"),
        );

        let raw_defines = make_slice(glsl.defines, glsl.defineCount as usize);
        for define in raw_defines {
            let name_str_slice: &str = string_view_into_str(define.name).unwrap_or("");
            let value_str_slice: &str = string_view_into_str(define.value).unwrap_or("");

            options
                .defines
                .insert(String::from(name_str_slice), String::from(value_str_slice));
        }

        let mut frontend = naga::front::glsl::Frontend::default();
        match frontend.parse(&options, str_slice) {
            Ok(module) => return Ok(wgc::pipeline::ShaderModuleSource::Naga(Cow::Owned(module))),
            Err(causes) => return Err(ShaderParseError::Glsl(causes)),
        };
    }

    panic!("Shader not provided.");
}

#[inline]
pub unsafe fn map_image_copy_texture(
    native: &native::WGPUTexelCopyTextureInfo,
) -> wgt::TexelCopyTextureInfo<Arc<wgc::resource::Texture>> {
    wgt::TexelCopyTextureInfo {
        texture: native
            .texture
            .as_ref()
            .expect("invalid texture for image copy texture")
            .raw
            .clone(),
        mip_level: native.mipLevel,
        origin: map_origin3d(&native.origin),
        aspect: map_texture_aspect(native.aspect).unwrap_or(wgt::TextureAspect::All),
    }
}

#[inline]
pub unsafe fn map_image_copy_buffer(
    native: &native::WGPUTexelCopyBufferInfo,
) -> wgt::TexelCopyBufferInfo<Arc<wgc::resource::Buffer>> {
    wgt::TexelCopyBufferInfo {
        buffer: native
            .buffer
            .as_ref()
            .expect("invalid buffer for image copy buffer")
            .raw
            .clone(),
        layout: map_texture_data_layout(&native.layout),
    }
}

#[inline]
pub fn map_texture_data_layout(
    native: &native::WGPUTexelCopyBufferLayout,
) -> wgt::TexelCopyBufferLayout {
    wgt::TexelCopyBufferLayout {
        offset: native.offset,
        bytes_per_row: match native.bytesPerRow {
            0 => panic!("invalid bytesPerRow"),
            native::WGPU_COPY_STRIDE_UNDEFINED => None,
            _ => Some(native.bytesPerRow),
        },
        rows_per_image: match native.rowsPerImage {
            0 => panic!("invalid rowsPerImage"),
            native::WGPU_COPY_STRIDE_UNDEFINED => None,
            _ => Some(native.rowsPerImage),
        },
    }
}

#[inline]
pub fn optional_bool_to_native(value: Option<bool>) -> native::WGPUOptionalBool {
    match value {
        Some(true) => native::WGPUOptionalBool_True,
        Some(false) => native::WGPUOptionalBool_False,
        None => native::WGPUOptionalBool_Undefined,
    }
}

pub fn map_display_hdr_info(info: wgt::DisplayHdrInfo) -> native::WGPUDisplayHdrInfo {
    // Unknown `Option<f32>` values are encoded as NaN.
    fn f(v: Option<f32>) -> f32 {
        v.unwrap_or(f32::NAN)
    }
    fn pair(v: Option<[f32; 2]>) -> (f32, f32) {
        match v {
            Some([x, y]) => (x, y),
            None => (f32::NAN, f32::NAN),
        }
    }
    let luminance = match info.luminance {
        Some(l) => native::WGPUDisplayLuminance {
            present: true as native::WGPUBool,
            maxNits: f(l.max_nits),
            maxFullFrameNits: f(l.max_full_frame_nits),
            minNits: f(l.min_nits),
            sdrWhiteNits: f(l.sdr_white_nits),
        },
        None => native::WGPUDisplayLuminance {
            present: false as native::WGPUBool,
            maxNits: f32::NAN,
            maxFullFrameNits: f32::NAN,
            minNits: f32::NAN,
            sdrWhiteNits: f32::NAN,
        },
    };
    let headroom = match info.headroom {
        Some(h) => native::WGPUDisplayHeadroom {
            present: true as native::WGPUBool,
            current: f(h.current),
            potential: f(h.potential),
            reference: f(h.reference),
        },
        None => native::WGPUDisplayHeadroom {
            present: false as native::WGPUBool,
            current: f32::NAN,
            potential: f32::NAN,
            reference: f32::NAN,
        },
    };
    let chromaticity = match info.chromaticity {
        Some(c) => {
            let (red_x, red_y) = pair(c.red);
            let (green_x, green_y) = pair(c.green);
            let (blue_x, blue_y) = pair(c.blue);
            let (white_x, white_y) = pair(c.white);
            native::WGPUDisplayChromaticity {
                present: true as native::WGPUBool,
                redX: red_x,
                redY: red_y,
                greenX: green_x,
                greenY: green_y,
                blueX: blue_x,
                blueY: blue_y,
                whiteX: white_x,
                whiteY: white_y,
            }
        }
        None => native::WGPUDisplayChromaticity {
            present: false as native::WGPUBool,
            redX: f32::NAN,
            redY: f32::NAN,
            greenX: f32::NAN,
            greenY: f32::NAN,
            blueX: f32::NAN,
            blueY: f32::NAN,
            whiteX: f32::NAN,
            whiteY: f32::NAN,
        },
    };
    let coarse = match info.coarse {
        Some(c) => {
            let (has_gamut, gamut) = match c.gamut {
                Some(wgt::DisplayGamut::Srgb) => {
                    (true as native::WGPUBool, native::WGPUDisplayGamut_Srgb)
                }
                Some(wgt::DisplayGamut::DisplayP3) => {
                    (true as native::WGPUBool, native::WGPUDisplayGamut_DisplayP3)
                }
                Some(wgt::DisplayGamut::Rec2020) => {
                    (true as native::WGPUBool, native::WGPUDisplayGamut_Rec2020)
                }
                // A future gamut we can't represent yet — report as unknown.
                Some(_) => (false as native::WGPUBool, native::WGPUDisplayGamut_Srgb),
                None => (false as native::WGPUBool, native::WGPUDisplayGamut_Srgb),
            };
            native::WGPUDisplayCoarseRange {
                present: true as native::WGPUBool,
                highDynamicRange: optional_bool_to_native(c.high_dynamic_range),
                hasGamut: has_gamut,
                gamut,
            }
        }
        None => native::WGPUDisplayCoarseRange {
            present: false as native::WGPUBool,
            highDynamicRange: native::WGPUOptionalBool_Undefined,
            hasGamut: false as native::WGPUBool,
            gamut: native::WGPUDisplayGamut_Srgb,
        },
    };
    let (has_bits_per_color, bits_per_color) = match info.bits_per_color {
        Some(b) => (true as native::WGPUBool, b),
        None => (false as native::WGPUBool, 0),
    };
    native::WGPUDisplayHdrInfo {
        luminance,
        headroom,
        chromaticity,
        coarse,
        hasBitsPerColor: has_bits_per_color,
        bitsPerColor: bits_per_color,
    }
}

pub fn map_load_op<T>(
    command: native::WGPULoadOp,
    clear_value: T,
) -> Option<wgc::command::LoadOp<T>> {
    match command {
        native::WGPULoadOp_Load => Some(wgc::command::LoadOp::Load),
        native::WGPULoadOp_Clear => Some(wgc::command::LoadOp::Clear(clear_value)),
        // `WGPULoadOp_DontCare` is a native-only value (a `WGPUNativeLoadOp`
        // member, not part of the standard `WGPULoadOp` enum), so it's compared
        // in a guard rather than used as a match pattern, with a cast to the
        // standard enum's repr type.
        //
        // SAFETY: `DontCare` was explicitly requested by the C caller, opting in
        // to its documented undefined-contents semantics at their own risk.
        other if other == native::WGPULoadOp_DontCare as native::WGPULoadOp => {
            Some(wgc::command::LoadOp::DontCare(unsafe {
                wgt::LoadOpDontCare::enabled()
            }))
        }
        _ => None,
    }
}

#[inline]
pub fn map_color(native: &native::WGPUColor) -> wgt::Color {
    wgt::Color {
        r: native.r,
        g: native.g,
        b: native.b,
        a: native.a,
    }
}

#[inline]
pub fn map_blend_component(native: native::WGPUBlendComponent) -> wgt::BlendComponent {
    wgt::BlendComponent {
        src_factor: map_blend_factor(native.srcFactor).unwrap_or(wgt::BlendFactor::One),
        dst_factor: map_blend_factor(native.dstFactor).unwrap_or(wgt::BlendFactor::Zero),
        operation: map_blend_operation(native.operation).unwrap_or(wgt::BlendOperation::Add),
    }
}

#[inline]
pub fn map_texture_view_dimension(
    value: native::WGPUTextureViewDimension,
) -> Option<wgt::TextureViewDimension> {
    // This doesn't use map_enum_with_undefined! because the enum name after the _
    // isn't a valid ident on its own for the macro.
    match value {
        native::WGPUTextureViewDimension_1D => Some(wgt::TextureViewDimension::D1),
        native::WGPUTextureViewDimension_2D => Some(wgt::TextureViewDimension::D2),
        native::WGPUTextureViewDimension_2DArray => Some(wgt::TextureViewDimension::D2Array),
        native::WGPUTextureViewDimension_Cube => Some(wgt::TextureViewDimension::Cube),
        native::WGPUTextureViewDimension_CubeArray => Some(wgt::TextureViewDimension::CubeArray),
        native::WGPUTextureViewDimension_3D => Some(wgt::TextureViewDimension::D3),
        native::WGPUTextureDimension_Undefined => None,
        _ => panic!("Unknown texture view dimension"),
    }
}

#[inline]
pub fn map_texture_dimension(value: native::WGPUTextureDimension) -> Option<wgt::TextureDimension> {
    // This doesn't use map_enum_with_undefined! because the enum name after the _
    // isn't a valid ident on its own for the macro.
    match value {
        native::WGPUTextureDimension_1D => Some(wgt::TextureDimension::D1),
        native::WGPUTextureDimension_2D => Some(wgt::TextureDimension::D2),
        native::WGPUTextureDimension_3D => Some(wgt::TextureDimension::D3),
        native::WGPUTextureDimension_Undefined => None,
        x => panic!("Unknown texture dimension: {x}"),
    }
}

#[rustfmt::skip]
#[inline]
pub fn map_texture_format(value: native::WGPUTextureFormat) -> Option<wgt::TextureFormat> {
    use wgt::{AstcBlock, AstcChannel};

    match value {
        native::WGPUTextureFormat_Undefined => None,
        native::WGPUTextureFormat_R8Unorm => Some(wgt::TextureFormat::R8Unorm),
        native::WGPUTextureFormat_R8Snorm => Some(wgt::TextureFormat::R8Snorm),
        native::WGPUTextureFormat_R8Uint => Some(wgt::TextureFormat::R8Uint),
        native::WGPUTextureFormat_R8Sint => Some(wgt::TextureFormat::R8Sint),
        native::WGPUTextureFormat_R16Uint => Some(wgt::TextureFormat::R16Uint),
        native::WGPUTextureFormat_R16Sint => Some(wgt::TextureFormat::R16Sint),
        native::WGPUTextureFormat_R16Float => Some(wgt::TextureFormat::R16Float),
        native::WGPUTextureFormat_RG8Unorm => Some(wgt::TextureFormat::Rg8Unorm),
        native::WGPUTextureFormat_RG8Snorm => Some(wgt::TextureFormat::Rg8Snorm),
        native::WGPUTextureFormat_RG8Uint => Some(wgt::TextureFormat::Rg8Uint),
        native::WGPUTextureFormat_RG8Sint => Some(wgt::TextureFormat::Rg8Sint),
        native::WGPUTextureFormat_R32Float => Some(wgt::TextureFormat::R32Float),
        native::WGPUTextureFormat_R32Uint => Some(wgt::TextureFormat::R32Uint),
        native::WGPUTextureFormat_R32Sint => Some(wgt::TextureFormat::R32Sint),
        native::WGPUTextureFormat_RG16Unorm => Some(wgt::TextureFormat::Rg16Unorm),
        native::WGPUTextureFormat_RG16Snorm => Some(wgt::TextureFormat::Rg16Snorm),
        native::WGPUTextureFormat_RG16Uint => Some(wgt::TextureFormat::Rg16Uint),
        native::WGPUTextureFormat_RG16Sint => Some(wgt::TextureFormat::Rg16Sint),
        native::WGPUTextureFormat_RG16Float => Some(wgt::TextureFormat::Rg16Float),
        native::WGPUTextureFormat_RGBA8Unorm => Some(wgt::TextureFormat::Rgba8Unorm),
        native::WGPUTextureFormat_RGBA8UnormSrgb => Some(wgt::TextureFormat::Rgba8UnormSrgb),
        native::WGPUTextureFormat_RGBA8Snorm => Some(wgt::TextureFormat::Rgba8Snorm),
        native::WGPUTextureFormat_RGBA8Uint => Some(wgt::TextureFormat::Rgba8Uint),
        native::WGPUTextureFormat_RGBA8Sint => Some(wgt::TextureFormat::Rgba8Sint),
        native::WGPUTextureFormat_BGRA8Unorm => Some(wgt::TextureFormat::Bgra8Unorm),
        native::WGPUTextureFormat_BGRA8UnormSrgb => Some(wgt::TextureFormat::Bgra8UnormSrgb),
        native::WGPUTextureFormat_RGB10A2Uint => Some(wgt::TextureFormat::Rgb10a2Uint),
        native::WGPUTextureFormat_RGB10A2Unorm => Some(wgt::TextureFormat::Rgb10a2Unorm),
        native::WGPUTextureFormat_RG11B10Ufloat => Some(wgt::TextureFormat::Rg11b10Ufloat),
        native::WGPUTextureFormat_RGB9E5Ufloat => Some(wgt::TextureFormat::Rgb9e5Ufloat),
        native::WGPUTextureFormat_RG32Float => Some(wgt::TextureFormat::Rg32Float),
        native::WGPUTextureFormat_RG32Uint => Some(wgt::TextureFormat::Rg32Uint),
        native::WGPUTextureFormat_RG32Sint => Some(wgt::TextureFormat::Rg32Sint),
        native::WGPUTextureFormat_RGBA16Unorm => Some(wgt::TextureFormat::Rgba16Unorm),
        native::WGPUTextureFormat_RGBA16Snorm => Some(wgt::TextureFormat::Rgba16Snorm),
        native::WGPUTextureFormat_RGBA16Uint => Some(wgt::TextureFormat::Rgba16Uint),
        native::WGPUTextureFormat_RGBA16Sint => Some(wgt::TextureFormat::Rgba16Sint),
        native::WGPUTextureFormat_RGBA16Float => Some(wgt::TextureFormat::Rgba16Float),
        native::WGPUTextureFormat_RGBA32Float => Some(wgt::TextureFormat::Rgba32Float),
        native::WGPUTextureFormat_RGBA32Uint => Some(wgt::TextureFormat::Rgba32Uint),
        native::WGPUTextureFormat_RGBA32Sint => Some(wgt::TextureFormat::Rgba32Sint),
        native::WGPUTextureFormat_Stencil8 => Some(wgt::TextureFormat::Stencil8),
        native::WGPUTextureFormat_Depth16Unorm => Some(wgt::TextureFormat::Depth16Unorm),
        native::WGPUTextureFormat_Depth24Plus => Some(wgt::TextureFormat::Depth24Plus),
        native::WGPUTextureFormat_Depth24PlusStencil8 => Some(wgt::TextureFormat::Depth24PlusStencil8),
        native::WGPUTextureFormat_Depth32Float => Some(wgt::TextureFormat::Depth32Float),
        native::WGPUTextureFormat_Depth32FloatStencil8 => Some(wgt::TextureFormat::Depth32FloatStencil8),
        native::WGPUTextureFormat_BC1RGBAUnorm => Some(wgt::TextureFormat::Bc1RgbaUnorm),
        native::WGPUTextureFormat_BC1RGBAUnormSrgb => Some(wgt::TextureFormat::Bc1RgbaUnormSrgb),
        native::WGPUTextureFormat_BC2RGBAUnorm => Some(wgt::TextureFormat::Bc2RgbaUnorm),
        native::WGPUTextureFormat_BC2RGBAUnormSrgb => Some(wgt::TextureFormat::Bc2RgbaUnormSrgb),
        native::WGPUTextureFormat_BC3RGBAUnorm => Some(wgt::TextureFormat::Bc3RgbaUnorm),
        native::WGPUTextureFormat_BC3RGBAUnormSrgb => Some(wgt::TextureFormat::Bc3RgbaUnormSrgb),
        native::WGPUTextureFormat_BC4RUnorm => Some(wgt::TextureFormat::Bc4RUnorm),
        native::WGPUTextureFormat_BC4RSnorm => Some(wgt::TextureFormat::Bc4RSnorm),
        native::WGPUTextureFormat_BC5RGUnorm => Some(wgt::TextureFormat::Bc5RgUnorm),
        native::WGPUTextureFormat_BC5RGSnorm => Some(wgt::TextureFormat::Bc5RgSnorm),
        native::WGPUTextureFormat_BC6HRGBUfloat => Some(wgt::TextureFormat::Bc6hRgbUfloat),
        native::WGPUTextureFormat_BC6HRGBFloat => Some(wgt::TextureFormat::Bc6hRgbFloat),
        native::WGPUTextureFormat_BC7RGBAUnorm => Some(wgt::TextureFormat::Bc7RgbaUnorm),
        native::WGPUTextureFormat_BC7RGBAUnormSrgb => Some(wgt::TextureFormat::Bc7RgbaUnormSrgb),
        native::WGPUTextureFormat_ETC2RGB8Unorm => Some(wgt::TextureFormat::Etc2Rgb8Unorm),
        native::WGPUTextureFormat_ETC2RGB8UnormSrgb => Some(wgt::TextureFormat::Etc2Rgb8UnormSrgb),
        native::WGPUTextureFormat_ETC2RGB8A1Unorm => Some(wgt::TextureFormat::Etc2Rgb8A1Unorm),
        native::WGPUTextureFormat_ETC2RGB8A1UnormSrgb => Some(wgt::TextureFormat::Etc2Rgb8A1UnormSrgb),
        native::WGPUTextureFormat_ETC2RGBA8Unorm => Some(wgt::TextureFormat::Etc2Rgba8Unorm),
        native::WGPUTextureFormat_ETC2RGBA8UnormSrgb => Some(wgt::TextureFormat::Etc2Rgba8UnormSrgb),
        native::WGPUTextureFormat_EACR11Unorm => Some(wgt::TextureFormat::EacR11Unorm),
        native::WGPUTextureFormat_EACR11Snorm => Some(wgt::TextureFormat::EacR11Snorm),
        native::WGPUTextureFormat_EACRG11Unorm => Some(wgt::TextureFormat::EacRg11Unorm),
        native::WGPUTextureFormat_EACRG11Snorm => Some(wgt::TextureFormat::EacRg11Snorm),
        native::WGPUTextureFormat_ASTC4x4Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B4x4, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC4x4UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B4x4, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC5x4Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x4, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC5x4UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x4, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC5x5Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x5, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC5x5UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x5, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC6x5Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x5, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC6x5UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x5, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC6x6Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x6, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC6x6UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x6, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC8x5Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x5, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC8x5UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x5, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC8x6Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x6, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC8x6UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x6, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC8x8Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x8, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC8x8UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x8, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC10x5Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC10x5UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC10x6Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC10x6UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC10x8Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC10x8UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC10x10Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC10x10UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC12x10Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC12x10UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::UnormSrgb }),
        native::WGPUTextureFormat_ASTC12x12Unorm => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::Unorm }),
        native::WGPUTextureFormat_ASTC12x12UnormSrgb => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::UnormSrgb }),

        // now in webgpu.h
        native::WGPUTextureFormat_R16Unorm => Some(wgt::TextureFormat::R16Unorm),
        native::WGPUTextureFormat_R16Snorm => Some(wgt::TextureFormat::R16Snorm),
        // wgpu.h extended
        native::WGPUNativeTextureFormat_NV12  => Some(wgt::TextureFormat::NV12),
        native::WGPUNativeTextureFormat_P010  => Some(wgt::TextureFormat::P010),
        WGPU_NATIVE_TEXTURE_FORMAT_R64_UINT   => Some(wgt::TextureFormat::R64Uint),
        native::WGPUNativeTextureFormat_Astc4x4Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B4x4, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc5x4Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x4, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc5x5Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B5x5, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc6x5Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x5, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc6x6Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B6x6, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc8x5Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x5, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc8x6Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x6, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc8x8Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B8x8, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc10x5Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc10x6Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc10x8Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc10x10Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc12x10Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::Hdr }),
        native::WGPUNativeTextureFormat_Astc12x12Sfloat => Some(wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::Hdr }),
        _ => panic!("Unknown texture format"),
    }
}

#[rustfmt::skip]
#[inline]
pub fn to_native_texture_format(rs_type: wgt::TextureFormat) -> Option<native::WGPUTextureFormat> {
    use wgt::{AstcBlock, AstcChannel};

    match rs_type {
        wgt::TextureFormat::R8Unorm => Some(native::WGPUTextureFormat_R8Unorm),
        wgt::TextureFormat::R8Snorm => Some(native::WGPUTextureFormat_R8Snorm),
        wgt::TextureFormat::R8Uint => Some(native::WGPUTextureFormat_R8Uint),
        wgt::TextureFormat::R8Sint => Some(native::WGPUTextureFormat_R8Sint),
        wgt::TextureFormat::R16Uint => Some(native::WGPUTextureFormat_R16Uint),
        wgt::TextureFormat::R16Sint => Some(native::WGPUTextureFormat_R16Sint),
        wgt::TextureFormat::R16Float => Some(native::WGPUTextureFormat_R16Float),
        wgt::TextureFormat::Rg8Unorm => Some(native::WGPUTextureFormat_RG8Unorm),
        wgt::TextureFormat::Rg8Snorm => Some(native::WGPUTextureFormat_RG8Snorm),
        wgt::TextureFormat::Rg8Uint => Some(native::WGPUTextureFormat_RG8Uint),
        wgt::TextureFormat::Rg8Sint => Some(native::WGPUTextureFormat_RG8Sint),
        wgt::TextureFormat::R32Float => Some(native::WGPUTextureFormat_R32Float),
        wgt::TextureFormat::R32Uint => Some(native::WGPUTextureFormat_R32Uint),
        wgt::TextureFormat::R32Sint => Some(native::WGPUTextureFormat_R32Sint),
        wgt::TextureFormat::Rg16Unorm => Some(native::WGPUTextureFormat_RG16Unorm),
        wgt::TextureFormat::Rg16Snorm => Some(native::WGPUTextureFormat_RG16Snorm),
        wgt::TextureFormat::Rg16Uint => Some(native::WGPUTextureFormat_RG16Uint),
        wgt::TextureFormat::Rg16Sint => Some(native::WGPUTextureFormat_RG16Sint),
        wgt::TextureFormat::Rg16Float => Some(native::WGPUTextureFormat_RG16Float),
        wgt::TextureFormat::Rgba8Unorm => Some(native::WGPUTextureFormat_RGBA8Unorm),
        wgt::TextureFormat::Rgba8UnormSrgb => Some(native::WGPUTextureFormat_RGBA8UnormSrgb),
        wgt::TextureFormat::Rgba8Snorm => Some(native::WGPUTextureFormat_RGBA8Snorm),
        wgt::TextureFormat::Rgba8Uint => Some(native::WGPUTextureFormat_RGBA8Uint),
        wgt::TextureFormat::Rgba8Sint => Some(native::WGPUTextureFormat_RGBA8Sint),
        wgt::TextureFormat::Bgra8Unorm => Some(native::WGPUTextureFormat_BGRA8Unorm),
        wgt::TextureFormat::Bgra8UnormSrgb => Some(native::WGPUTextureFormat_BGRA8UnormSrgb),
        wgt::TextureFormat::Rgb10a2Uint => Some(native::WGPUTextureFormat_RGB10A2Uint),
        wgt::TextureFormat::Rgb10a2Unorm => Some(native::WGPUTextureFormat_RGB10A2Unorm),
        wgt::TextureFormat::Rg11b10Ufloat => Some(native::WGPUTextureFormat_RG11B10Ufloat),
        wgt::TextureFormat::Rgb9e5Ufloat => Some(native::WGPUTextureFormat_RGB9E5Ufloat),
        wgt::TextureFormat::Rg32Float => Some(native::WGPUTextureFormat_RG32Float),
        wgt::TextureFormat::Rg32Uint => Some(native::WGPUTextureFormat_RG32Uint),
        wgt::TextureFormat::Rg32Sint => Some(native::WGPUTextureFormat_RG32Sint),
        wgt::TextureFormat::Rgba16Unorm => Some(native::WGPUTextureFormat_RGBA16Unorm),
        wgt::TextureFormat::Rgba16Snorm => Some(native::WGPUTextureFormat_RGBA16Snorm),
        wgt::TextureFormat::Rgba16Uint => Some(native::WGPUTextureFormat_RGBA16Uint),
        wgt::TextureFormat::Rgba16Sint => Some(native::WGPUTextureFormat_RGBA16Sint),
        wgt::TextureFormat::Rgba16Float => Some(native::WGPUTextureFormat_RGBA16Float),
        wgt::TextureFormat::Rgba32Float => Some(native::WGPUTextureFormat_RGBA32Float),
        wgt::TextureFormat::Rgba32Uint => Some(native::WGPUTextureFormat_RGBA32Uint),
        wgt::TextureFormat::Rgba32Sint => Some(native::WGPUTextureFormat_RGBA32Sint),
        wgt::TextureFormat::Stencil8 => Some(native::WGPUTextureFormat_Stencil8),
        wgt::TextureFormat::Depth16Unorm => Some(native::WGPUTextureFormat_Depth16Unorm),
        wgt::TextureFormat::Depth24Plus => Some(native::WGPUTextureFormat_Depth24Plus),
        wgt::TextureFormat::Depth24PlusStencil8 => Some(native::WGPUTextureFormat_Depth24PlusStencil8),
        wgt::TextureFormat::Depth32Float => Some(native::WGPUTextureFormat_Depth32Float),
        wgt::TextureFormat::Depth32FloatStencil8 => Some(native::WGPUTextureFormat_Depth32FloatStencil8),
        wgt::TextureFormat::Bc1RgbaUnorm => Some(native::WGPUTextureFormat_BC1RGBAUnorm),
        wgt::TextureFormat::Bc1RgbaUnormSrgb => Some(native::WGPUTextureFormat_BC1RGBAUnormSrgb),
        wgt::TextureFormat::Bc2RgbaUnorm => Some(native::WGPUTextureFormat_BC2RGBAUnorm),
        wgt::TextureFormat::Bc2RgbaUnormSrgb => Some(native::WGPUTextureFormat_BC2RGBAUnormSrgb),
        wgt::TextureFormat::Bc3RgbaUnorm => Some(native::WGPUTextureFormat_BC3RGBAUnorm),
        wgt::TextureFormat::Bc3RgbaUnormSrgb => Some(native::WGPUTextureFormat_BC3RGBAUnormSrgb),
        wgt::TextureFormat::Bc4RUnorm => Some(native::WGPUTextureFormat_BC4RUnorm),
        wgt::TextureFormat::Bc4RSnorm => Some(native::WGPUTextureFormat_BC4RSnorm),
        wgt::TextureFormat::Bc5RgUnorm => Some(native::WGPUTextureFormat_BC5RGUnorm),
        wgt::TextureFormat::Bc5RgSnorm => Some(native::WGPUTextureFormat_BC5RGSnorm),
        wgt::TextureFormat::Bc6hRgbUfloat => Some(native::WGPUTextureFormat_BC6HRGBUfloat),
        wgt::TextureFormat::Bc6hRgbFloat => Some(native::WGPUTextureFormat_BC6HRGBFloat),
        wgt::TextureFormat::Bc7RgbaUnorm => Some(native::WGPUTextureFormat_BC7RGBAUnorm),
        wgt::TextureFormat::Bc7RgbaUnormSrgb => Some(native::WGPUTextureFormat_BC7RGBAUnormSrgb),
        wgt::TextureFormat::Etc2Rgb8Unorm => Some(native::WGPUTextureFormat_ETC2RGB8Unorm),
        wgt::TextureFormat::Etc2Rgb8UnormSrgb => Some(native::WGPUTextureFormat_ETC2RGB8UnormSrgb),
        wgt::TextureFormat::Etc2Rgb8A1Unorm => Some(native::WGPUTextureFormat_ETC2RGB8A1Unorm),
        wgt::TextureFormat::Etc2Rgb8A1UnormSrgb => Some(native::WGPUTextureFormat_ETC2RGB8A1UnormSrgb),
        wgt::TextureFormat::Etc2Rgba8Unorm => Some(native::WGPUTextureFormat_ETC2RGBA8Unorm),
        wgt::TextureFormat::Etc2Rgba8UnormSrgb => Some(native::WGPUTextureFormat_ETC2RGBA8UnormSrgb),
        wgt::TextureFormat::EacR11Unorm => Some(native::WGPUTextureFormat_EACR11Unorm),
        wgt::TextureFormat::EacR11Snorm => Some(native::WGPUTextureFormat_EACR11Snorm),
        wgt::TextureFormat::EacRg11Unorm => Some(native::WGPUTextureFormat_EACRG11Unorm),
        wgt::TextureFormat::EacRg11Snorm => Some(native::WGPUTextureFormat_EACRG11Snorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B4x4, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC4x4Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B4x4, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC4x4UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x4, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC5x4Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x4, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC5x4UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x5, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC5x5Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x5, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC5x5UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x5, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC6x5Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x5, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC6x5UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x6, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC6x6Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x6, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC6x6UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x5, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC8x5Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x5, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC8x5UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x6, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC8x6Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x6, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC8x6UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x8, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC8x8Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x8, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC8x8UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC10x5Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC10x5UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC10x6Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC10x6UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC10x8Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC10x8UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC10x10Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC10x10UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC12x10Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC12x10UnormSrgb),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::Unorm } => Some(native::WGPUTextureFormat_ASTC12x12Unorm),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::UnormSrgb } => Some(native::WGPUTextureFormat_ASTC12x12UnormSrgb),

        wgt::TextureFormat::R16Unorm => Some(native::WGPUTextureFormat_R16Unorm),
        wgt::TextureFormat::R16Snorm => Some(native::WGPUTextureFormat_R16Snorm),
        // wgpu.h extended
        wgt::TextureFormat::NV12 => Some(native::WGPUNativeTextureFormat_NV12),
        wgt::TextureFormat::P010 => Some(native::WGPUNativeTextureFormat_P010),
        wgt::TextureFormat::R64Uint => Some(WGPU_NATIVE_TEXTURE_FORMAT_R64_UINT),
        wgt::TextureFormat::Astc { block: AstcBlock::B4x4,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc4x4Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x4,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc5x4Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B5x5,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc5x5Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x5,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc6x5Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B6x6,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc6x6Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x5,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc8x5Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x6,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc8x6Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B8x8,  channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc8x8Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x5, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc10x5Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x6, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc10x6Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x8, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc10x8Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B10x10, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc10x10Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x10, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc12x10Sfloat),
        wgt::TextureFormat::Astc { block: AstcBlock::B12x12, channel: AstcChannel::Hdr } => Some(native::WGPUNativeTextureFormat_Astc12x12Sfloat),
    }
}

#[inline]
pub fn map_stencil_face_state(
    value: native::WGPUStencilFaceState,
    mode: &str,
) -> wgt::StencilFaceState {
    wgt::StencilFaceState {
        compare: map_compare_function(value.compare)
            .unwrap_or_else(|_| panic!("invalid compare function for {mode} stencil face state"))
            .unwrap_or(wgt::CompareFunction::Always),
        fail_op: map_stencil_operation(value.failOp).unwrap_or(wgt::StencilOperation::Keep),
        depth_fail_op: map_stencil_operation(value.depthFailOp)
            .unwrap_or(wgt::StencilOperation::Keep),
        pass_op: map_stencil_operation(value.passOp).unwrap_or(wgt::StencilOperation::Keep),
    }
}

#[inline]
pub fn map_features(features: &[native::WGPUFeatureName]) -> wgt::Features {
    let mut temp = wgt::Features::empty();

    features.iter().for_each(|f| {
        if let Some(feature) = map_feature(*f) {
            temp.insert(feature);
        };
    });

    temp
}

#[inline]
pub fn features_to_native(features: wgt::Features) -> Vec<native::WGPUFeatureName> {
    let mut temp = Vec::new();

    if features.contains(wgt::Features::CORE_FEATURES_AND_LIMITS) {
        temp.push(native::WGPUFeatureName_CoreFeaturesAndLimits);
    }
    if features.contains(wgt::Features::TEXTURE_COMPONENT_SWIZZLE) {
        temp.push(native::WGPUFeatureName_TextureComponentSwizzle);
    }
    if features.contains(wgt::Features::DEPTH_CLIP_CONTROL) {
        temp.push(native::WGPUFeatureName_DepthClipControl);
    }
    if features.contains(wgt::Features::DEPTH32FLOAT_STENCIL8) {
        temp.push(native::WGPUFeatureName_Depth32FloatStencil8);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_BC) {
        temp.push(native::WGPUFeatureName_TextureCompressionBC);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_BC_SLICED_3D) {
        temp.push(native::WGPUFeatureName_TextureCompressionBCSliced3D);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_ETC2) {
        temp.push(native::WGPUFeatureName_TextureCompressionETC2);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_ASTC) {
        temp.push(native::WGPUFeatureName_TextureCompressionASTC);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_ASTC_SLICED_3D) {
        temp.push(native::WGPUFeatureName_TextureCompressionASTCSliced3D);
    }
    if features.contains(wgt::Features::TIMESTAMP_QUERY) {
        temp.push(native::WGPUFeatureName_TimestampQuery);
    }
    if features.contains(wgt::Features::INDIRECT_FIRST_INSTANCE) {
        temp.push(native::WGPUFeatureName_IndirectFirstInstance);
    }
    if features.contains(wgt::Features::SHADER_F16) {
        temp.push(native::WGPUFeatureName_ShaderF16);
    }
    if features.contains(wgt::Features::RG11B10UFLOAT_RENDERABLE) {
        temp.push(native::WGPUFeatureName_RG11B10UfloatRenderable);
    }
    if features.contains(wgt::Features::BGRA8UNORM_STORAGE) {
        temp.push(native::WGPUFeatureName_BGRA8UnormStorage);
    }
    if features.contains(wgt::Features::FLOAT32_FILTERABLE) {
        temp.push(native::WGPUFeatureName_Float32Filterable);
    }
    if features.contains(wgt::Features::FLOAT32_BLENDABLE) {
        temp.push(native::WGPUFeatureName_Float32Blendable);
    }
    if features.contains(wgt::Features::CLIP_DISTANCES) {
        temp.push(native::WGPUFeatureName_ClipDistances);
    }
    if features.contains(wgt::Features::DUAL_SOURCE_BLENDING) {
        temp.push(native::WGPUFeatureName_DualSourceBlending);
    }
    if features.contains(wgt::Features::PRIMITIVE_INDEX) {
        temp.push(native::WGPUFeatureName_PrimitiveIndex);
    }

    // wgpu-rs only features
    if features.contains(wgt::Features::IMMEDIATES) {
        temp.push(native::WGPUNativeFeature_Immediates);
    }
    if features.contains(wgt::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
        temp.push(native::WGPUNativeFeature_TextureAdapterSpecificFormatFeatures);
    }
    if features.contains(wgt::Features::MULTI_DRAW_INDIRECT_COUNT) {
        temp.push(native::WGPUNativeFeature_MultiDrawIndirectCount);
    }
    if features.contains(wgt::Features::VERTEX_WRITABLE_STORAGE) {
        temp.push(native::WGPUNativeFeature_VertexWritableStorage);
    }
    if features.contains(wgt::Features::TEXTURE_BINDING_ARRAY) {
        temp.push(native::WGPUNativeFeature_TextureBindingArray);
    }
    if features
        .contains(wgt::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING)
    {
        temp.push(native::WGPUNativeFeature_SampledTextureAndStorageBufferArrayNonUniformIndexing);
    }
    if features.contains(wgt::Features::PIPELINE_STATISTICS_QUERY) {
        temp.push(native::WGPUNativeFeature_PipelineStatisticsQuery);
    }
    if features.contains(wgt::Features::STORAGE_RESOURCE_BINDING_ARRAY) {
        temp.push(native::WGPUNativeFeature_StorageResourceBindingArray);
    }
    if features.contains(wgt::Features::PARTIALLY_BOUND_BINDING_ARRAY) {
        temp.push(native::WGPUNativeFeature_PartiallyBoundBindingArray);
    }
    if features.contains(wgt::Features::TEXTURE_FORMAT_16BIT_NORM) {
        temp.push(native::WGPUNativeFeature_TextureFormat16bitNorm);
    }
    if features.contains(wgt::Features::TEXTURE_COMPRESSION_ASTC_HDR) {
        temp.push(native::WGPUNativeFeature_TextureCompressionAstcHdr);
    }
    if features.contains(wgt::Features::MAPPABLE_PRIMARY_BUFFERS) {
        temp.push(native::WGPUNativeFeature_MappablePrimaryBuffers);
    }
    if features.contains(wgt::Features::BUFFER_BINDING_ARRAY) {
        temp.push(native::WGPUNativeFeature_BufferBindingArray);
    }
    if features.contains(wgt::Features::STORAGE_TEXTURE_ARRAY_NON_UNIFORM_INDEXING) {
        temp.push(native::WGPUNativeFeature_StorageTextureArrayNonUniformIndexing);
    }
    if features.contains(wgt::Features::ADDRESS_MODE_CLAMP_TO_ZERO) {
        temp.push(native::WGPUNativeFeature_AddressModeClampToZero);
    }
    if features.contains(wgt::Features::ADDRESS_MODE_CLAMP_TO_BORDER) {
        temp.push(native::WGPUNativeFeature_AddressModeClampToBorder);
    }
    if features.contains(wgt::Features::POLYGON_MODE_LINE) {
        temp.push(native::WGPUNativeFeature_PolygonModeLine);
    }
    if features.contains(wgt::Features::POLYGON_MODE_POINT) {
        temp.push(native::WGPUNativeFeature_PolygonModePoint);
    }
    if features.contains(wgt::Features::CONSERVATIVE_RASTERIZATION) {
        temp.push(native::WGPUNativeFeature_ConservativeRasterization);
    }
    if features.contains(wgt::Features::CLEAR_TEXTURE) {
        temp.push(native::WGPUNativeFeature_ClearTexture);
    }
    if features.contains(wgt::Features::MULTIVIEW) {
        temp.push(native::WGPUNativeFeature_Multiview);
    }
    if features.contains(wgt::Features::VERTEX_ATTRIBUTE_64BIT) {
        temp.push(native::WGPUNativeFeature_VertexAttribute64bit);
    }
    if features.contains(wgt::Features::TEXTURE_FORMAT_NV12) {
        temp.push(native::WGPUNativeFeature_TextureFormatNv12);
    }
    if features.contains(wgt::Features::EXPERIMENTAL_RAY_QUERY) {
        temp.push(native::WGPUNativeFeature_RayQuery);
    }
    if features.contains(wgt::Features::SHADER_F64) {
        temp.push(native::WGPUNativeFeature_ShaderF64);
    }
    if features.contains(wgt::Features::SHADER_I16) {
        temp.push(native::WGPUNativeFeature_ShaderI16);
    }
    if features.contains(wgt::Features::SHADER_EARLY_DEPTH_TEST) {
        temp.push(native::WGPUNativeFeature_ShaderEarlyDepthTest);
    }
    if features.contains(wgt::Features::SUBGROUP) {
        temp.push(native::WGPUNativeFeature_Subgroup);
    }
    if features.contains(wgt::Features::SUBGROUP_VERTEX) {
        temp.push(native::WGPUNativeFeature_SubgroupVertex);
    }
    if features.contains(wgt::Features::SUBGROUP_BARRIER) {
        temp.push(native::WGPUNativeFeature_SubgroupBarrier);
    }
    if features.contains(wgt::Features::TIMESTAMP_QUERY_INSIDE_PASSES) {
        temp.push(native::WGPUNativeFeature_TimestampQueryInsidePasses);
    }
    if features.contains(wgt::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        temp.push(native::WGPUNativeFeature_TimestampQueryInsideEncoders);
    }
    if features.contains(wgt::Features::SHADER_INT64) {
        temp.push(native::WGPUNativeFeature_ShaderInt64);
    }
    if features.contains(wgt::Features::SHADER_FLOAT32_ATOMIC) {
        temp.push(native::WGPUNativeFeature_ShaderFloat32Atomic);
    }
    if features.contains(wgt::Features::TEXTURE_ATOMIC) {
        temp.push(native::WGPUNativeFeature_TextureAtomic);
    }
    if features.contains(wgt::Features::TEXTURE_FORMAT_P010) {
        temp.push(native::WGPUNativeFeature_TextureFormatP010);
    }
    if features.contains(wgt::Features::EXTERNAL_TEXTURE) {
        temp.push(native::WGPUNativeFeature_ExternalTexture);
    }
    if features.contains(wgt::Features::PIPELINE_CACHE) {
        temp.push(native::WGPUNativeFeature_PipelineCache);
    }
    if features.contains(wgt::Features::SHADER_INT64_ATOMIC_MIN_MAX) {
        temp.push(native::WGPUNativeFeature_ShaderInt64AtomicMinMax);
    }
    if features.contains(wgt::Features::SHADER_INT64_ATOMIC_ALL_OPS) {
        temp.push(native::WGPUNativeFeature_ShaderInt64AtomicAllOps);
    }
    // WGPUNativeFeature_VulkanGoogleDisplayTiming and WGPUNativeFeature_VulkanExternalMemoryWin32
    // have no wgpu feature any more: wgpu enables the Vulkan extensions whenever the adapter has them.
    if features.contains(wgt::Features::TEXTURE_INT64_ATOMIC) {
        temp.push(native::WGPUNativeFeature_TextureInt64Atomic);
    }
    // WGPUNativeFeature_UniformBufferBindingArrays is not yet implemented: https://github.com/gfx-rs/wgpu/issues/7149
    if features.contains(wgt::Features::EXPERIMENTAL_MESH_SHADER) {
        temp.push(native::WGPUNativeFeature_ExperimentalMeshShader);
    }
    if features.contains(wgt::Features::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN) {
        temp.push(native::WGPUNativeFeature_ExperimentalRayHitVertexReturn);
    }
    if features.contains(wgt::Features::EXPERIMENTAL_MESH_SHADER_MULTIVIEW) {
        temp.push(native::WGPUNativeFeature_ExperimentalMeshShaderMultiview);
    }
    if features.contains(wgt::Features::EXTENDED_ACCELERATION_STRUCTURE_VERTEX_FORMATS) {
        temp.push(native::WGPUNativeFeature_ExtendedAccelerationStructureVertexFormats);
    }
    if features.contains(wgt::Features::PASSTHROUGH_SHADERS) {
        temp.push(native::WGPUNativeFeature_PassthroughShaders);
    }
    if features.contains(wgt::Features::SHADER_BARYCENTRICS) {
        temp.push(native::WGPUNativeFeature_ShaderBarycentrics);
    }
    if features.contains(wgt::Features::SELECTIVE_MULTIVIEW) {
        temp.push(native::WGPUNativeFeature_SelectiveMultiview);
    }
    if features.contains(wgt::Features::EXPERIMENTAL_MESH_SHADER_POINTS) {
        temp.push(native::WGPUNativeFeature_ExperimentalMeshShaderPoints);
    }
    if features.contains(wgt::Features::MULTISAMPLE_ARRAY) {
        temp.push(native::WGPUNativeFeature_MultisampleArray);
    }
    if features.contains(wgt::Features::EXPERIMENTAL_COOPERATIVE_MATRIX) {
        temp.push(native::WGPUNativeFeature_CooperativeMatrix);
    }
    if features.contains(wgt::Features::SHADER_PER_VERTEX) {
        temp.push(native::WGPUNativeFeature_ShaderPerVertex);
    }
    if features.contains(wgt::Features::SHADER_DRAW_INDEX) {
        temp.push(native::WGPUNativeFeature_ShaderDrawIndex);
    }
    if features.contains(wgt::Features::ACCELERATION_STRUCTURE_BINDING_ARRAY) {
        temp.push(native::WGPUNativeFeature_AccelerationStructureBindingArray);
    }
    if features.contains(wgt::Features::MEMORY_DECORATION_COHERENT) {
        temp.push(native::WGPUNativeFeature_MemoryDecorationCoherent);
    }
    if features.contains(wgt::Features::MEMORY_DECORATION_VOLATILE) {
        temp.push(native::WGPUNativeFeature_MemoryDecorationVolatile);
    }
    // WGPUNativeFeature_VulkanExternalMemoryFd and WGPUNativeFeature_VulkanExternalMemoryDmaBuf
    // have no wgpu feature any more: wgpu enables the Vulkan extensions whenever the adapter has them.
    if features.contains(wgt::Features::EXPERIMENTAL_RAY_TRACING_PIPELINES) {
        temp.push(native::WGPUNativeFeature_ExperimentalRayTracingPipelines);
    }

    temp
}

#[inline]
#[rustfmt::skip]
pub fn map_feature(feature: native::WGPUFeatureName) -> Option<wgt::Features> {
    use wgt::Features;

    match feature {
        native::WGPUFeatureName_CoreFeaturesAndLimits => Some(Features::CORE_FEATURES_AND_LIMITS),
        native::WGPUFeatureName_TextureComponentSwizzle => Some(Features::TEXTURE_COMPONENT_SWIZZLE),
        native::WGPUFeatureName_DepthClipControl => Some(Features::DEPTH_CLIP_CONTROL),
        native::WGPUFeatureName_Depth32FloatStencil8 => Some(Features::DEPTH32FLOAT_STENCIL8),
        native::WGPUFeatureName_TextureCompressionBC => Some(Features::TEXTURE_COMPRESSION_BC),
        native::WGPUFeatureName_TextureCompressionBCSliced3D => Some(Features::TEXTURE_COMPRESSION_BC_SLICED_3D),
        native::WGPUFeatureName_TextureCompressionETC2 => Some(Features::TEXTURE_COMPRESSION_ETC2),
        native::WGPUFeatureName_TextureCompressionASTC => Some(Features::TEXTURE_COMPRESSION_ASTC),
        native::WGPUFeatureName_TextureCompressionASTCSliced3D => Some(Features::TEXTURE_COMPRESSION_ASTC_SLICED_3D),
        native::WGPUFeatureName_TimestampQuery => Some(Features::TIMESTAMP_QUERY),
        native::WGPUFeatureName_IndirectFirstInstance => Some(Features::INDIRECT_FIRST_INSTANCE),
        native::WGPUFeatureName_ShaderF16 => Some(Features::SHADER_F16),
        native::WGPUFeatureName_RG11B10UfloatRenderable => Some(Features::RG11B10UFLOAT_RENDERABLE),
        native::WGPUFeatureName_BGRA8UnormStorage => Some(Features::BGRA8UNORM_STORAGE),
        native::WGPUFeatureName_Float32Filterable => Some(Features::FLOAT32_FILTERABLE),
        native::WGPUFeatureName_Float32Blendable => Some(Features::FLOAT32_BLENDABLE),
        native::WGPUFeatureName_ClipDistances => Some(Features::CLIP_DISTANCES),
        native::WGPUFeatureName_DualSourceBlending => Some(Features::DUAL_SOURCE_BLENDING),
        native::WGPUFeatureName_PrimitiveIndex => Some(Features::PRIMITIVE_INDEX),

        // wgpu-rs only features
        native::WGPUNativeFeature_Immediates => Some(Features::IMMEDIATES),
        native::WGPUNativeFeature_TextureAdapterSpecificFormatFeatures => Some(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES),
        native::WGPUNativeFeature_MultiDrawIndirectCount => Some(Features::MULTI_DRAW_INDIRECT_COUNT),
        native::WGPUNativeFeature_VertexWritableStorage => Some(Features::VERTEX_WRITABLE_STORAGE),
        native::WGPUNativeFeature_TextureBindingArray => Some(Features::TEXTURE_BINDING_ARRAY),
        native::WGPUNativeFeature_SampledTextureAndStorageBufferArrayNonUniformIndexing => Some(Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING),
        native::WGPUNativeFeature_PipelineStatisticsQuery => Some(Features::PIPELINE_STATISTICS_QUERY),
        native::WGPUNativeFeature_StorageResourceBindingArray => Some(Features::STORAGE_RESOURCE_BINDING_ARRAY),
        native::WGPUNativeFeature_PartiallyBoundBindingArray => Some(Features::PARTIALLY_BOUND_BINDING_ARRAY),
        native::WGPUNativeFeature_TextureFormat16bitNorm => Some(Features::TEXTURE_FORMAT_16BIT_NORM),
        native::WGPUNativeFeature_TextureCompressionAstcHdr => Some(Features::TEXTURE_COMPRESSION_ASTC_HDR),
        native::WGPUNativeFeature_MappablePrimaryBuffers => Some(Features::MAPPABLE_PRIMARY_BUFFERS),
        native::WGPUNativeFeature_BufferBindingArray => Some(Features::BUFFER_BINDING_ARRAY),
        native::WGPUNativeFeature_StorageTextureArrayNonUniformIndexing => Some(Features::STORAGE_TEXTURE_ARRAY_NON_UNIFORM_INDEXING),
        native::WGPUNativeFeature_AddressModeClampToZero => Some(Features::ADDRESS_MODE_CLAMP_TO_ZERO),
        native::WGPUNativeFeature_AddressModeClampToBorder => Some(Features::ADDRESS_MODE_CLAMP_TO_BORDER),
        native::WGPUNativeFeature_PolygonModeLine => Some(Features::POLYGON_MODE_LINE),
        native::WGPUNativeFeature_PolygonModePoint => Some(Features::POLYGON_MODE_POINT),
        native::WGPUNativeFeature_ConservativeRasterization => Some(Features::CONSERVATIVE_RASTERIZATION),
        // TODO: requires wgpu.h api change
        native::WGPUNativeFeature_ClearTexture => Some(Features::CLEAR_TEXTURE),
        native::WGPUNativeFeature_Multiview => Some(Features::MULTIVIEW),
        native::WGPUNativeFeature_VertexAttribute64bit => Some(Features::VERTEX_ATTRIBUTE_64BIT),
        native::WGPUNativeFeature_TextureFormatNv12 => Some(Features::TEXTURE_FORMAT_NV12),
        native::WGPUNativeFeature_RayQuery => Some(Features::EXPERIMENTAL_RAY_QUERY),
        native::WGPUNativeFeature_ShaderF64 => Some(Features::SHADER_F64),
        native::WGPUNativeFeature_ShaderI16 => Some(Features::SHADER_I16),
        native::WGPUNativeFeature_ShaderEarlyDepthTest => Some(Features::SHADER_EARLY_DEPTH_TEST),
        native::WGPUNativeFeature_Subgroup => Some(Features::SUBGROUP),
        native::WGPUNativeFeature_SubgroupVertex => Some(Features::SUBGROUP_VERTEX),
        native::WGPUNativeFeature_SubgroupBarrier => Some(Features::SUBGROUP_BARRIER),
        native::WGPUNativeFeature_TimestampQueryInsideEncoders => Some(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
        native::WGPUNativeFeature_TimestampQueryInsidePasses => Some(Features::TIMESTAMP_QUERY_INSIDE_PASSES),
        native::WGPUNativeFeature_ShaderInt64 => Some(Features::SHADER_INT64),
        native::WGPUNativeFeature_ShaderFloat32Atomic => Some(Features::SHADER_FLOAT32_ATOMIC),
        native::WGPUNativeFeature_TextureAtomic => Some(Features::TEXTURE_ATOMIC),
        native::WGPUNativeFeature_TextureFormatP010 => Some(Features::TEXTURE_FORMAT_P010),
        native::WGPUNativeFeature_ExternalTexture => Some(Features::EXTERNAL_TEXTURE),
        native::WGPUNativeFeature_PipelineCache => Some(Features::PIPELINE_CACHE),
        native::WGPUNativeFeature_ShaderInt64AtomicMinMax => Some(Features::SHADER_INT64_ATOMIC_MIN_MAX),
        native::WGPUNativeFeature_ShaderInt64AtomicAllOps => Some(Features::SHADER_INT64_ATOMIC_ALL_OPS),
        // wgpu removed these features; the Vulkan extensions are enabled whenever the adapter has them.
        native::WGPUNativeFeature_VulkanGoogleDisplayTiming => None,
        native::WGPUNativeFeature_VulkanExternalMemoryWin32 => None,
        native::WGPUNativeFeature_TextureInt64Atomic => Some(Features::TEXTURE_INT64_ATOMIC),
        // WGPUNativeFeature_UniformBufferBindingArrays not yet implemented: https://github.com/gfx-rs/wgpu/issues/7149
        native::WGPUNativeFeature_ExperimentalMeshShader => Some(Features::EXPERIMENTAL_MESH_SHADER),
        native::WGPUNativeFeature_ExperimentalRayHitVertexReturn => Some(Features::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN),
        native::WGPUNativeFeature_ExperimentalMeshShaderMultiview => Some(Features::EXPERIMENTAL_MESH_SHADER_MULTIVIEW),
        native::WGPUNativeFeature_ExtendedAccelerationStructureVertexFormats => Some(Features::EXTENDED_ACCELERATION_STRUCTURE_VERTEX_FORMATS),
        native::WGPUNativeFeature_PassthroughShaders => Some(Features::PASSTHROUGH_SHADERS),
        native::WGPUNativeFeature_ShaderBarycentrics => Some(Features::SHADER_BARYCENTRICS),
        native::WGPUNativeFeature_SelectiveMultiview => Some(Features::SELECTIVE_MULTIVIEW),
        native::WGPUNativeFeature_ExperimentalMeshShaderPoints => Some(Features::EXPERIMENTAL_MESH_SHADER_POINTS),
        native::WGPUNativeFeature_MultisampleArray => Some(Features::MULTISAMPLE_ARRAY),
        native::WGPUNativeFeature_CooperativeMatrix => Some(Features::EXPERIMENTAL_COOPERATIVE_MATRIX),
        native::WGPUNativeFeature_ShaderPerVertex => Some(Features::SHADER_PER_VERTEX),
        native::WGPUNativeFeature_ShaderDrawIndex => Some(Features::SHADER_DRAW_INDEX),
        native::WGPUNativeFeature_AccelerationStructureBindingArray => Some(Features::ACCELERATION_STRUCTURE_BINDING_ARRAY),
        native::WGPUNativeFeature_MemoryDecorationCoherent => Some(Features::MEMORY_DECORATION_COHERENT),
        native::WGPUNativeFeature_MemoryDecorationVolatile => Some(Features::MEMORY_DECORATION_VOLATILE),
        // wgpu removed these features; the Vulkan extensions are enabled whenever the adapter has them.
        native::WGPUNativeFeature_VulkanExternalMemoryFd => None,
        native::WGPUNativeFeature_VulkanExternalMemoryDmaBuf => None,
        native::WGPUNativeFeature_ExperimentalRayTracingPipelines => {
            Some(Features::EXPERIMENTAL_RAY_TRACING_PIPELINES)
        }
        // fallback, probably not available in wgpu-core
        _ => None,
    }
}

#[inline]
pub fn to_native_present_mode(mode: wgt::PresentMode) -> Option<native::WGPUPresentMode> {
    match mode {
        wgt::PresentMode::Fifo => Some(native::WGPUPresentMode_Fifo),
        wgt::PresentMode::Immediate => Some(native::WGPUPresentMode_Immediate),
        wgt::PresentMode::Mailbox => Some(native::WGPUPresentMode_Mailbox),
        wgt::PresentMode::FifoRelaxed => Some(native::WGPUPresentMode_FifoRelaxed),
        wgt::PresentMode::AutoVsync | wgt::PresentMode::AutoNoVsync => None,
    }
}

#[inline]
pub fn to_native_composite_alpha_mode(
    mode: wgt::CompositeAlphaMode,
) -> native::WGPUCompositeAlphaMode {
    match mode {
        wgt::CompositeAlphaMode::Auto => native::WGPUCompositeAlphaMode_Auto,
        wgt::CompositeAlphaMode::Opaque => native::WGPUCompositeAlphaMode_Opaque,
        wgt::CompositeAlphaMode::PreMultiplied => native::WGPUCompositeAlphaMode_Premultiplied,
        wgt::CompositeAlphaMode::PostMultiplied => native::WGPUCompositeAlphaMode_Unpremultiplied,
        wgt::CompositeAlphaMode::Inherit => native::WGPUCompositeAlphaMode_Inherit,
    }
}

#[inline]
pub fn map_bind_group_entry<'a>(
    entry: &'a native::WGPUBindGroupEntry,
    extras: Option<&native::WGPUBindGroupEntryExtras>,
    et_binding: Option<&native::WGPUExternalTextureBindingEntry>,
) -> wgc::binding_model::BindGroupEntry<'a> {
    if let Some(buffer) = unsafe { entry.buffer.as_ref() } {
        return wgc::binding_model::BindGroupEntry {
            binding: entry.binding,
            resource: wgc::binding_model::BindingResource::Buffer(
                wgc::binding_model::BufferBinding {
                    buffer: buffer.raw.clone(),
                    offset: entry.offset,
                    size: match entry.size {
                        0 => panic!("buffer supplied to bind group must have size greater than 0"),
                        WGPU_WHOLE_SIZE => None,
                        _ => Some(entry.size),
                    },
                },
            ),
        };
    } else if let Some(sampler) = unsafe { entry.sampler.as_ref() } {
        return wgc::binding_model::BindGroupEntry {
            binding: entry.binding,
            resource: wgc::binding_model::BindingResource::Sampler(sampler.raw.clone()),
        };
    } else if let Some(texture_view) = unsafe { entry.textureView.as_ref() } {
        return wgc::binding_model::BindGroupEntry {
            binding: entry.binding,
            resource: wgc::binding_model::BindingResource::TextureView(texture_view.raw.clone()),
        };
    } else if let Some(extras) = extras {
        if let Some(texture_views) = unsafe { extras.textureViews.as_ref() } {
            let arr = make_slice(texture_views, extras.textureViewCount)
                .iter()
                .map(|v| {
                    unsafe { v.as_ref() }
                        .expect("invalid texture views for bind group entry extras")
                        .raw
                        .clone()
                })
                .collect();
            return wgc::binding_model::BindGroupEntry {
                binding: entry.binding,
                resource: wgc::binding_model::BindingResource::TextureViewArray(arr),
            };
        } else if let Some(samplers) = unsafe { extras.samplers.as_ref() } {
            let arr = make_slice(samplers, extras.samplerCount)
                .iter()
                .map(|v| {
                    unsafe { v.as_ref() }
                        .expect("invalid sampler for bind group entry extras")
                        .raw
                        .clone()
                })
                .collect();
            return wgc::binding_model::BindGroupEntry {
                binding: entry.binding,
                resource: wgc::binding_model::BindingResource::SamplerArray(arr),
            };
        } else if let Some(buffers) = unsafe { extras.buffers.as_ref() } {
            let arr = make_slice(buffers, extras.bufferCount)
                .iter()
                .map(|v| wgc::binding_model::BufferBinding {
                    buffer: unsafe { v.as_ref() }
                        .expect("invalid buffers for bind group entry extras")
                        .raw
                        .clone(),
                    offset: entry.offset,
                    size: match entry.size {
                        WGPU_WHOLE_SIZE => None,
                        s => Some(s),
                    },
                })
                .collect();
            return wgc::binding_model::BindGroupEntry {
                binding: entry.binding,
                resource: wgc::binding_model::BindingResource::BufferArray(arr),
            };
        } else if let Some(tlas) = unsafe { extras.tlas.as_ref() } {
            return wgc::binding_model::BindGroupEntry {
                binding: entry.binding,
                resource: wgc::binding_model::BindingResource::AccelerationStructure(
                    tlas.raw.clone(),
                ),
            };
        } else if let Some(tlases) = unsafe { extras.tlases.as_ref() } {
            let arr: Vec<_> = make_slice(tlases, extras.tlasCount)
                .iter()
                .map(|v| {
                    unsafe { v.as_ref() }
                        .expect("invalid tlas for bind group entry extras")
                        .raw
                        .clone()
                })
                .collect();
            return wgc::binding_model::BindGroupEntry {
                binding: entry.binding,
                resource: wgc::binding_model::BindingResource::AccelerationStructureArray(
                    std::borrow::Cow::Owned(arr),
                ),
            };
        }
    }

    if let Some(et) = et_binding {
        let et_ref = unsafe { et.externalTexture.as_ref() }
            .expect("invalid external texture in bind group entry");
        return wgc::binding_model::BindGroupEntry {
            binding: entry.binding,
            resource: wgc::binding_model::BindingResource::ExternalTexture(et_ref.raw.clone()),
        };
    }

    panic!("invalid bind group entry for bind group descriptor");
}

#[inline]
pub fn map_bind_group_layout_entry(
    entry: &native::WGPUBindGroupLayoutEntry,
    extras: Option<&native::WGPUBindGroupLayoutEntryExtras>,
    as_layout: Option<&native::WGPUAccelerationStructureBindingLayout>,
    external_texture_layout: Option<&native::WGPUExternalTextureBindingLayout>,
) -> wgt::BindGroupLayoutEntry {
    let is_buffer = entry.buffer.type_ != native::WGPUBufferBindingType_BindingNotUsed;
    let is_sampler = entry.sampler.type_ != native::WGPUSamplerBindingType_BindingNotUsed;
    let is_texture = entry.texture.sampleType != native::WGPUTextureSampleType_BindingNotUsed;
    let is_storage_texture =
        entry.storageTexture.access != native::WGPUStorageTextureAccess_BindingNotUsed;

    let ty = if is_texture {
        wgt::BindingType::Texture {
            sample_type: match entry.texture.sampleType {
                native::WGPUTextureSampleType_Float | native::WGPUTextureSampleType_Undefined => {
                    wgt::TextureSampleType::Float { filterable: true }
                }
                native::WGPUTextureSampleType_UnfilterableFloat => {
                    wgt::TextureSampleType::Float { filterable: false }
                }
                native::WGPUTextureSampleType_Depth => wgt::TextureSampleType::Depth,
                native::WGPUTextureSampleType_Sint => wgt::TextureSampleType::Sint,
                native::WGPUTextureSampleType_Uint => wgt::TextureSampleType::Uint,
                _ => panic!(
                    "invalid sample type for texture binding layout at binding {}",
                    entry.binding
                ),
            },
            view_dimension: match entry.texture.viewDimension {
                native::WGPUTextureViewDimension_1D => wgt::TextureViewDimension::D1,
                native::WGPUTextureViewDimension_2D => wgt::TextureViewDimension::D2,
                native::WGPUTextureViewDimension_2DArray => wgt::TextureViewDimension::D2Array,
                native::WGPUTextureViewDimension_Cube => wgt::TextureViewDimension::Cube,
                native::WGPUTextureViewDimension_CubeArray => wgt::TextureViewDimension::CubeArray,
                native::WGPUTextureViewDimension_3D => wgt::TextureViewDimension::D3,
                _ => panic!(
                    "invalid texture view dimension for texture binding layout at binding {}",
                    entry.binding
                ),
            },
            multisampled: entry.texture.multisampled != 0,
        }
    } else if is_sampler {
        match entry.sampler.type_ {
            native::WGPUSamplerBindingType_Filtering | native::WGPUSamplerBindingType_Undefined => {
                wgt::BindingType::Sampler(wgt::SamplerBindingType::Filtering)
            }
            native::WGPUSamplerBindingType_NonFiltering => {
                wgt::BindingType::Sampler(wgt::SamplerBindingType::NonFiltering)
            }
            native::WGPUSamplerBindingType_Comparison => {
                wgt::BindingType::Sampler(wgt::SamplerBindingType::Comparison)
            }
            _ => panic!(
                "invalid sampler binding type for sampler binding layout at binding {}",
                entry.binding
            ),
        }
    } else if is_storage_texture {
        wgt::BindingType::StorageTexture {
            access: map_storage_texture_access(entry.storageTexture.access)
                .unwrap_or(wgt::StorageTextureAccess::WriteOnly),
            format: map_texture_format(entry.storageTexture.format)
                .expect("invalid texture format for storage texture binding layout"),
            view_dimension: match entry.storageTexture.viewDimension {
                native::WGPUTextureViewDimension_1D => wgt::TextureViewDimension::D1,
                native::WGPUTextureViewDimension_2D => wgt::TextureViewDimension::D2,
                native::WGPUTextureViewDimension_2DArray => wgt::TextureViewDimension::D2Array,
                native::WGPUTextureViewDimension_Cube => wgt::TextureViewDimension::Cube,
                native::WGPUTextureViewDimension_CubeArray => wgt::TextureViewDimension::CubeArray,
                native::WGPUTextureViewDimension_3D => wgt::TextureViewDimension::D3,
                _ => {
                    panic!("invalid texture view dimension for storage texture binding layout at binding {}", entry.binding)
                }
            },
        }
    } else if is_buffer {
        wgt::BindingType::Buffer {
            ty: match entry.buffer.type_ {
                native::WGPUBufferBindingType_Uniform | native::WGPUBufferBindingType_Undefined => {
                    wgt::BufferBindingType::Uniform
                }
                native::WGPUBufferBindingType_Storage => {
                    wgt::BufferBindingType::Storage { read_only: false }
                }
                native::WGPUBufferBindingType_ReadOnlyStorage => {
                    wgt::BufferBindingType::Storage { read_only: true }
                }
                _ => panic!(
                    "invalid buffer binding type for buffer binding layout at binding {}",
                    entry.binding
                ),
            },
            has_dynamic_offset: entry.buffer.hasDynamicOffset != 0,
            min_binding_size: {
                assert_ne!(
                    entry.buffer.minBindingSize, WGPU_WHOLE_SIZE,
                    "invalid min binding size for buffer binding layout, use 0 instead"
                );

                NonZeroU64::new(entry.buffer.minBindingSize)
            },
        }
    } else if let Some(as_layout) = as_layout {
        wgt::BindingType::AccelerationStructure {
            vertex_return: as_layout.vertexReturn != 0,
        }
    } else if external_texture_layout.is_some() {
        wgt::BindingType::ExternalTexture
    } else {
        panic!("invalid bind group layout entry for bind group layout descriptor");
    };

    wgt::BindGroupLayoutEntry {
        ty,
        binding: entry.binding,
        visibility: map_shader_stages(entry.visibility)
            .expect("invalid visibility for bind group layout entry"),
        count: extras
            .and_then(|v| NonZeroU32::new(v.count))
            .or_else(|| NonZeroU32::new(entry.bindingArraySize)),
    }
}

pub fn map_query_set_index(index: u32) -> Option<u32> {
    match index {
        native::WGPU_QUERY_SET_INDEX_UNDEFINED => None,
        _ => Some(index),
    }
}

#[inline]
pub unsafe fn map_query_set_descriptor<'a>(
    desc: &native::WGPUQuerySetDescriptor,
    extras: Option<&native::WGPUQuerySetDescriptorExtras>,
) -> wgt::QuerySetDescriptor<wgc::Label<'a>> {
    wgt::QuerySetDescriptor {
        label: string_view_into_label(desc.label),
        count: desc.count,
        ty: match (desc.type_, extras) {
            (native::WGPUQueryType_Occlusion, _) => wgt::QueryType::Occlusion,
            (native::WGPUQueryType_Timestamp, _) => wgt::QueryType::Timestamp,
            (native::WGPUNativeQueryType_PipelineStatistics, Some(extras)) => {
                let mut types = wgt::PipelineStatisticsTypes::empty();

                make_slice(extras.pipelineStatistics, extras.pipelineStatisticCount)
                    .iter()
                    .for_each(|f| {
                        types.insert(match *f {
                            native::WGPUPipelineStatisticName_VertexShaderInvocations => {
                                wgt::PipelineStatisticsTypes::VERTEX_SHADER_INVOCATIONS
                            }
                            native::WGPUPipelineStatisticName_ClipperInvocations => {
                                wgt::PipelineStatisticsTypes::CLIPPER_INVOCATIONS
                            }
                            native::WGPUPipelineStatisticName_ClipperPrimitivesOut => {
                                wgt::PipelineStatisticsTypes::CLIPPER_PRIMITIVES_OUT
                            }
                            native::WGPUPipelineStatisticName_FragmentShaderInvocations => {
                                wgt::PipelineStatisticsTypes::FRAGMENT_SHADER_INVOCATIONS
                            }
                            native::WGPUPipelineStatisticName_ComputeShaderInvocations => {
                                wgt::PipelineStatisticsTypes::COMPUTE_SHADER_INVOCATIONS
                            }
                            _ => panic!("invalid pipeline statistics name"),
                        });
                    });

                wgt::QueryType::PipelineStatistics(types)
            }
            _ => panic!("invalid query type"),
        },
    }
}

pub fn map_buffer_usage(
    descriptor: &native::WGPUBufferDescriptor,
    extras: Option<&native::WGPUWgpuBufferUsageExtras>,
) -> Option<wgt::BufferUsages> {
    let mut remaining = descriptor.usage;
    let mut usage = wgt::BufferUsages::empty();
    for (flag, mapped) in [
        (native::WGPUBufferUsage_MapRead, wgt::BufferUsages::MAP_READ),
        (
            native::WGPUBufferUsage_MapWrite,
            wgt::BufferUsages::MAP_WRITE,
        ),
        (native::WGPUBufferUsage_CopySrc, wgt::BufferUsages::COPY_SRC),
        (native::WGPUBufferUsage_CopyDst, wgt::BufferUsages::COPY_DST),
        (native::WGPUBufferUsage_Index, wgt::BufferUsages::INDEX),
        (native::WGPUBufferUsage_Vertex, wgt::BufferUsages::VERTEX),
        (native::WGPUBufferUsage_Uniform, wgt::BufferUsages::UNIFORM),
        (native::WGPUBufferUsage_Storage, wgt::BufferUsages::STORAGE),
        (
            native::WGPUBufferUsage_Indirect,
            wgt::BufferUsages::INDIRECT,
        ),
        (
            native::WGPUBufferUsage_QueryResolve,
            wgt::BufferUsages::QUERY_RESOLVE,
        ),
    ] {
        if remaining & flag != 0 {
            usage.insert(mapped);
            remaining &= !flag;
        }
    }
    let extra_usage = extras.map_or(0, |extras| extras.usage);
    if remaining != 0
        || extra_usage
            & !(native::WGPUWgpuBufferUsage_BlasInput | native::WGPUWgpuBufferUsage_TlasInput)
            != 0
    {
        return None;
    }
    if extra_usage & native::WGPUWgpuBufferUsage_BlasInput != 0 {
        usage.insert(wgt::BufferUsages::BLAS_INPUT);
    }
    if extra_usage & native::WGPUWgpuBufferUsage_TlasInput != 0 {
        usage.insert(wgt::BufferUsages::TLAS_INPUT);
    }
    Some(usage)
}

pub fn map_texture_usage(
    flags: native::WGPUTextureUsage,
    extras: Option<&native::WGPUWgpuTextureUsageExtras>,
) -> Option<wgt::TextureUsages> {
    let mut usage = map_texture_usage_flags(flags);
    let extra_usage = extras.map_or(0, |extras| extras.usage);
    if to_native_texture_usage_flags(usage) != flags
        || extra_usage & !native::WGPUWgpuTextureUsage_StorageAtomic != 0
    {
        return None;
    }
    if extra_usage & native::WGPUWgpuTextureUsage_StorageAtomic != 0 {
        usage.insert(wgt::TextureUsages::STORAGE_ATOMIC);
    }
    Some(usage)
}

pub fn map_texture_descriptor_usage(
    descriptor: &native::WGPUTextureDescriptor,
    extras: Option<&native::WGPUWgpuTextureUsageExtras>,
) -> Option<wgt::TextureUsages> {
    map_texture_usage(descriptor.usage, extras)
}

pub fn map_texture_binding_view_dimension(
    _descriptor: &native::WGPUTextureDescriptor,
    extras: Option<&native::WGPUTextureBindingViewDimension>,
) -> Option<wgt::TextureViewDimension> {
    extras.and_then(|extras| map_texture_view_dimension(extras.textureBindingViewDimension))
}

pub fn map_texture_view_swizzle(
    _descriptor: &native::WGPUTextureViewDescriptor,
    extras: Option<&native::WGPUTextureComponentSwizzleDescriptor>,
) -> wgt::TextureComponentSwizzle {
    let map = |value, default| match value {
        native::WGPUComponentSwizzle_Undefined => default,
        native::WGPUComponentSwizzle_Zero => wgt::ComponentSwizzle::Zero,
        native::WGPUComponentSwizzle_One => wgt::ComponentSwizzle::One,
        native::WGPUComponentSwizzle_R => wgt::ComponentSwizzle::R,
        native::WGPUComponentSwizzle_G => wgt::ComponentSwizzle::G,
        native::WGPUComponentSwizzle_B => wgt::ComponentSwizzle::B,
        native::WGPUComponentSwizzle_A => wgt::ComponentSwizzle::A,
        _ => panic!("invalid component swizzle: {value}"),
    };
    let default = wgt::TextureComponentSwizzle::default();
    match extras {
        Some(extras) => wgt::TextureComponentSwizzle {
            r: map(extras.swizzle.r, default.r),
            g: map(extras.swizzle.g, default.g),
            b: map(extras.swizzle.b, default.b),
            a: map(extras.swizzle.a, default.a),
        },
        None => default,
    }
}

pub fn map_texture_view_usage(
    descriptor: &native::WGPUTextureViewDescriptor,
    extras: Option<&native::WGPUWgpuTextureUsageExtras>,
) -> Option<wgt::TextureUsages> {
    let usage = map_texture_usage(descriptor.usage, extras).expect("invalid texture view usage");
    // An unspecified view usage inherits both standard and native texture usages.
    (!usage.is_empty()).then_some(usage)
}

#[inline]
pub fn to_native_wgpu_texture_usage(flags: wgt::TextureUsages) -> native::WGPUWgpuTextureUsage {
    if flags.contains(wgt::TextureUsages::STORAGE_ATOMIC) {
        native::WGPUWgpuTextureUsage_StorageAtomic
    } else {
        native::WGPUWgpuTextureUsage_None
    }
}

#[inline]
pub fn map_texture_usage_flags(flags: native::WGPUTextureUsage) -> wgt::TextureUsages {
    let mut temp = wgt::TextureUsages::empty();
    if (flags & native::WGPUTextureUsage_CopySrc) != 0 {
        temp.insert(wgt::TextureUsages::COPY_SRC);
    }
    if (flags & native::WGPUTextureUsage_CopyDst) != 0 {
        temp.insert(wgt::TextureUsages::COPY_DST);
    }
    if (flags & native::WGPUTextureUsage_TextureBinding) != 0 {
        temp.insert(wgt::TextureUsages::TEXTURE_BINDING);
    }
    if (flags & native::WGPUTextureUsage_StorageBinding) != 0 {
        temp.insert(wgt::TextureUsages::STORAGE_BINDING);
    }
    if (flags & native::WGPUTextureUsage_RenderAttachment) != 0 {
        temp.insert(wgt::TextureUsages::RENDER_ATTACHMENT);
    }
    if (flags & native::WGPUTextureUsage_TransientAttachment) != 0 {
        temp.insert(wgt::TextureUsages::TRANSIENT_ATTACHMENT);
    }
    temp
}

#[inline]
pub fn to_native_texture_usage_flags(flags: wgt::TextureUsages) -> native::WGPUTextureUsage {
    let mut flag = 0;
    if flags.contains(wgt::TextureUsages::COPY_SRC) {
        flag |= native::WGPUTextureUsage_CopySrc;
    }
    if flags.contains(wgt::TextureUsages::COPY_DST) {
        flag |= native::WGPUTextureUsage_CopyDst;
    }
    if flags.contains(wgt::TextureUsages::TEXTURE_BINDING) {
        flag |= native::WGPUTextureUsage_TextureBinding;
    }
    if flags.contains(wgt::TextureUsages::STORAGE_BINDING) {
        flag |= native::WGPUTextureUsage_StorageBinding;
    }
    if flags.contains(wgt::TextureUsages::RENDER_ATTACHMENT) {
        flag |= native::WGPUTextureUsage_RenderAttachment;
    }
    if flags.contains(wgt::TextureUsages::TRANSIENT_ATTACHMENT) {
        flag |= native::WGPUTextureUsage_TransientAttachment;
    }
    flag
}

pub enum CreateSurfaceParams {
    Raw(
        (
            raw_window_handle::RawDisplayHandle,
            raw_window_handle::RawWindowHandle,
        ),
    ),
    #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
    Metal(*mut std::ffi::c_void),
    #[cfg(all(target_os = "windows", feature = "dx12"))]
    SwapChainPanel(*mut std::ffi::c_void),
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn map_surface(
    _: &native::WGPUSurfaceDescriptor,
    win: Option<&native::WGPUSurfaceSourceWindowsHWND>,
    xcb: Option<&native::WGPUSurfaceSourceXCBWindow>,
    xlib: Option<&native::WGPUSurfaceSourceXlibWindow>,
    wl: Option<&native::WGPUSurfaceSourceWaylandSurface>,
    _metal: Option<&native::WGPUSurfaceSourceMetalLayer>,
    android: Option<&native::WGPUSurfaceSourceAndroidNativeWindow>,
    _swap_chain_panel: Option<&native::WGPUSurfaceSourceSwapChainPanel>,
    _uiview: Option<&native::WGPUSurfaceSourceUIView>,
    _drm: Option<&native::WGPUSurfaceSourceDrm>,
    ohos: Option<&native::WGPUSurfaceSourceOhosNativeWindow>,
) -> CreateSurfaceParams {
    if let Some(win) = win {
        let display_handle = raw_window_handle::WindowsDisplayHandle::new();
        let mut window_handle =
            raw_window_handle::Win32WindowHandle::new(NonZeroIsize::new_unchecked(win.hwnd as _));
        window_handle.hinstance = NonZeroIsize::new(win.hinstance as _);

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Windows(display_handle),
            raw_window_handle::RawWindowHandle::Win32(window_handle),
        ));
    }

    if let Some(xcb) = xcb {
        let connection = NonNull::<std::ffi::c_void>::new_unchecked(xcb.connection);
        let display_handle = raw_window_handle::XcbDisplayHandle::new(Some(connection), 0);
        let window_handle =
            raw_window_handle::XcbWindowHandle::new(NonZeroU32::new_unchecked(xcb.window));

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Xcb(display_handle),
            raw_window_handle::RawWindowHandle::Xcb(window_handle),
        ));
    }

    if let Some(xlib) = xlib {
        let display = NonNull::<std::ffi::c_void>::new_unchecked(xlib.display);
        let display_handle = raw_window_handle::XlibDisplayHandle::new(Some(display), 0);
        let window_handle = raw_window_handle::XlibWindowHandle::new(xlib.window as _);

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Xlib(display_handle),
            raw_window_handle::RawWindowHandle::Xlib(window_handle),
        ));
    }

    if let Some(wl) = wl {
        let display = NonNull::<std::ffi::c_void>::new_unchecked(wl.display);
        let surface = NonNull::<std::ffi::c_void>::new_unchecked(wl.surface);
        let display_handle = raw_window_handle::WaylandDisplayHandle::new(display);
        let window_handle = raw_window_handle::WaylandWindowHandle::new(surface);

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Wayland(display_handle),
            raw_window_handle::RawWindowHandle::Wayland(window_handle),
        ));
    }

    #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
    if let Some(metal) = _metal {
        return CreateSurfaceParams::Metal(metal.layer);
    }

    if let Some(android) = android {
        let display_handle = raw_window_handle::AndroidDisplayHandle::new();
        let window_handle =
            raw_window_handle::AndroidNdkWindowHandle::new(NonNull::new_unchecked(android.window));

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Android(display_handle),
            raw_window_handle::RawWindowHandle::AndroidNdk(window_handle),
        ));
    }

    if let Some(ohos) = ohos {
        let display_handle = raw_window_handle::OhosDisplayHandle::new();
        let window_handle =
            raw_window_handle::OhosNdkWindowHandle::new(NonNull::new_unchecked(ohos.window));

        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Ohos(display_handle),
            raw_window_handle::RawWindowHandle::OhosNdk(window_handle),
        ));
    }

    #[cfg(all(target_os = "windows", feature = "dx12"))]
    if let Some(swap_chain_panel) = _swap_chain_panel {
        return CreateSurfaceParams::SwapChainPanel(swap_chain_panel.panelNative);
    }

    #[cfg(all(
        any(target_os = "ios", target_os = "tvos", target_os = "visionos"),
        feature = "metal"
    ))]
    if let Some(uiview) = _uiview {
        let ui_view = NonNull::new(uiview.uiView).expect("UIView surface source must not be null");
        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::UiKit(raw_window_handle::UiKitDisplayHandle::new()),
            raw_window_handle::RawWindowHandle::UiKit(raw_window_handle::UiKitWindowHandle::new(
                ui_view,
            )),
        ));
    }

    #[cfg(feature = "drm")]
    if let Some(drm) = _drm {
        return CreateSurfaceParams::Raw((
            raw_window_handle::RawDisplayHandle::Drm(raw_window_handle::DrmDisplayHandle::new(
                drm.fd,
            )),
            raw_window_handle::RawWindowHandle::Drm(raw_window_handle::DrmWindowHandle::new(
                drm.plane,
            )),
        ));
    }

    panic!("Error: Unsupported Surface");
}

pub fn map_surface_color_space(cs: native::WGPUSurfaceColorSpace) -> wgt::SurfaceColorSpace {
    match cs {
        native::WGPUSurfaceColorSpace_Srgb => wgt::SurfaceColorSpace::Srgb,
        native::WGPUSurfaceColorSpace_ExtendedSrgbLinear => {
            wgt::SurfaceColorSpace::ExtendedSrgbLinear
        }
        native::WGPUSurfaceColorSpace_DisplayP3 => wgt::SurfaceColorSpace::DisplayP3,
        native::WGPUSurfaceColorSpace_Bt2100Pq => wgt::SurfaceColorSpace::Bt2100Pq,
        native::WGPUSurfaceColorSpace_Bt2100Hlg => wgt::SurfaceColorSpace::Bt2100Hlg,
        native::WGPUSurfaceColorSpace_ExtendedSrgb => wgt::SurfaceColorSpace::ExtendedSrgb,
        native::WGPUSurfaceColorSpace_ExtendedDisplayP3 => {
            wgt::SurfaceColorSpace::ExtendedDisplayP3
        }
        // WGPUSurfaceColorSpace_Auto and any unknown value.
        _ => wgt::SurfaceColorSpace::Auto,
    }
}

pub fn surface_color_spaces_to_native(
    cs: wgt::SurfaceColorSpaces,
) -> native::WGPUSurfaceColorSpaces {
    let mut out = native::WGPUSurfaceColorSpaces_None;
    if cs.contains(wgt::SurfaceColorSpaces::SRGB) {
        out |= native::WGPUSurfaceColorSpaces_Srgb;
    }
    if cs.contains(wgt::SurfaceColorSpaces::EXTENDED_SRGB_LINEAR) {
        out |= native::WGPUSurfaceColorSpaces_ExtendedSrgbLinear;
    }
    if cs.contains(wgt::SurfaceColorSpaces::DISPLAY_P3) {
        out |= native::WGPUSurfaceColorSpaces_DisplayP3;
    }
    if cs.contains(wgt::SurfaceColorSpaces::BT2100_PQ) {
        out |= native::WGPUSurfaceColorSpaces_Bt2100Pq;
    }
    if cs.contains(wgt::SurfaceColorSpaces::BT2100_HLG) {
        out |= native::WGPUSurfaceColorSpaces_Bt2100Hlg;
    }
    if cs.contains(wgt::SurfaceColorSpaces::EXTENDED_SRGB) {
        out |= native::WGPUSurfaceColorSpaces_ExtendedSrgb;
    }
    if cs.contains(wgt::SurfaceColorSpaces::EXTENDED_DISPLAY_P3) {
        out |= native::WGPUSurfaceColorSpaces_ExtendedDisplayP3;
    }
    out
}

#[inline]
pub fn map_surface_configuration(
    config: &native::WGPUSurfaceConfiguration,
    extras: Option<&native::WGPUSurfaceConfigurationExtras>,
) -> wgt::SurfaceConfiguration<Vec<wgt::TextureFormat>> {
    wgt::SurfaceConfiguration {
        usage: map_texture_usage_flags(config.usage as native::WGPUTextureUsage),
        format: map_texture_format(config.format)
            .expect("invalid format for surface configuration"),
        width: config.width,
        height: config.height,
        present_mode: map_present_mode(config.presentMode).unwrap_or(wgt::PresentMode::Fifo),
        color_space: extras
            .map(|e| map_surface_color_space(e.colorSpace))
            .unwrap_or(wgt::SurfaceColorSpace::Auto),
        alpha_mode: map_composite_alpha_mode(config.alphaMode)
            .expect("invalid alpha mode for surface configuration"),
        view_formats: make_slice(config.viewFormats, config.viewFormatCount)
            .iter()
            .map(|f| map_texture_format(*f).expect("invalid view format for surface configuration"))
            .collect(),
        desired_maximum_frame_latency: match extras {
            Some(extras) => extras.desiredMaximumFrameLatency,
            // Default is 2, https://github.com/gfx-rs/wgpu/blob/7b4cbc26192d6d56a31f8e67769e656a6627b222/wgpu/src/api/surface.rs#L87
            None => 2,
        },
    }
}

pub fn map_backend_type(backend: wgt::Backend) -> native::WGPUBackendType {
    match backend {
        wgt::Backend::Noop => native::WGPUBackendType_Null,
        wgt::Backend::Vulkan => native::WGPUBackendType_Vulkan,
        wgt::Backend::Metal => native::WGPUBackendType_Metal,
        wgt::Backend::Dx12 => native::WGPUBackendType_D3D12,
        wgt::Backend::Gl => native::WGPUBackendType_OpenGL,
        wgt::Backend::BrowserWebGpu => native::WGPUBackendType_WebGPU,
    }
}

pub fn map_adapter_type(device_type: wgt::DeviceType) -> native::WGPUAdapterType {
    match device_type {
        wgt::DeviceType::Other => native::WGPUAdapterType_Unknown,
        wgt::DeviceType::IntegratedGpu => native::WGPUAdapterType_IntegratedGPU,
        wgt::DeviceType::DiscreteGpu => native::WGPUAdapterType_DiscreteGPU,
        wgt::DeviceType::VirtualGpu => native::WGPUAdapterType_Unknown,
        wgt::DeviceType::Cpu => native::WGPUAdapterType_CPU,
    }
}

fn map_polygon_mode(mode: native::WGPUPolygonMode) -> wgt::PolygonMode {
    match mode {
        native::WGPUPolygonMode_Fill => wgt::PolygonMode::Fill,
        native::WGPUPolygonMode_Line => wgt::PolygonMode::Line,
        native::WGPUPolygonMode_Point => wgt::PolygonMode::Point,
        _ => panic!("unknown polygon mode {mode}"),
    }
}

pub fn map_primitive_state(
    primitive: native::WGPUPrimitiveState,
    extras: Option<&native::WGPUPrimitiveStateExtras>,
) -> wgt::PrimitiveState {
    let polygon_mode = extras
        .map(|extras| map_polygon_mode(extras.polygonMode))
        .unwrap_or_default();
    let conservative = extras
        .map(|extras| extras.conservative != 0)
        .unwrap_or_default();

    wgt::PrimitiveState {
        topology: map_primitive_topology(primitive.topology)
            .unwrap_or(wgt::PrimitiveTopology::TriangleList),
        strip_index_format: map_index_format(primitive.stripIndexFormat).ok(),
        front_face: match primitive.frontFace {
            native::WGPUFrontFace_CCW | native::WGPUFrontFace_Undefined => wgt::FrontFace::Ccw,
            native::WGPUFrontFace_CW => wgt::FrontFace::Cw,
            _ => panic!("invalid front face for primitive state"),
        },
        cull_mode: match primitive.cullMode {
            native::WGPUCullMode_None | native::WGPUCullMode_Undefined => None,
            native::WGPUCullMode_Front => Some(wgt::Face::Front),
            native::WGPUCullMode_Back => Some(wgt::Face::Back),
            _ => panic!("invalid cull mode for primitive state"),
        },
        unclipped_depth: primitive.unclippedDepth != 0,
        polygon_mode,
        conservative,
    }
}

pub fn map_shader_runtime_checks(
    value: native::WGPUShaderRuntimeChecks,
) -> wgt::ShaderRuntimeChecks {
    wgt::ShaderRuntimeChecks {
        bounds_checks: (value & native::WGPUShaderRuntimeChecks_BoundsChecks) != 0,
        int_div_checks: (value & native::WGPUShaderRuntimeChecks_IntDivChecks) != 0,
        force_loop_bounding: (value & native::WGPUShaderRuntimeChecks_ForceLoopBounding) != 0,
        ray_query_initialization_tracking: (value
            & native::WGPUShaderRuntimeChecks_RayQueryInitializationTracking)
            != 0,
        task_shader_dispatch_tracking: (value
            & native::WGPUShaderRuntimeChecks_TaskShaderDispatchTracking)
            != 0,
        mesh_shader_primitive_indices_clamp: (value
            & native::WGPUShaderRuntimeChecks_MeshShaderPrimitiveIndicesClamp)
            != 0,
    }
}

pub fn map_sampler_border_color_extras(
    _descriptor: native::WGPUSamplerDescriptor,
    extras: Option<&native::WGPUSamplerDescriptorExtras>,
) -> Option<wgt::SamplerBorderColor> {
    match extras {
        Some(extras) => map_sampler_border_color(extras.samplerBorderColor),
        None => None,
    }
}

/// Maps a `WGPUShaderStage` bitmask to `wgt::ShaderStages`.
///
/// The C ABI keeps the flat layout `wgt::ShaderStages` had while it was a single `u32`:
/// vertex, fragment and compute in bits 0..=2, then task, mesh, ray generation, any hit,
/// closest hit and miss in bits 3..=8. wgpu-types now splits these into two words.
pub fn map_shader_stages(value: u64) -> Option<wgt::ShaderStages> {
    const WEBGPU_BITS: u32 = 3;

    if value > u32::MAX.into() {
        return None;
    }
    let value = value as u32;

    Some(wgt::ShaderStages {
        features_webgpu: wgt::ShaderStagesWebGPU::from_bits(value & ((1 << WEBGPU_BITS) - 1))?,
        features_wgpu: wgt::ShaderStagesWGPU::from_bits(value >> WEBGPU_BITS)?,
    })
}

pub fn from_u64_bits<T: bitflags::Flags<Bits = u32>>(value: u64) -> Option<T> {
    if value > u32::MAX.into() {
        return None;
    }

    T::from_bits(value as u32)
}

#[inline]
pub fn map_acceleration_structure_flags(
    flags: native::WGPUAccelerationStructureFlags,
) -> wgt::AccelerationStructureFlags {
    let mut out = wgt::AccelerationStructureFlags::empty();
    if (flags & native::WGPUAccelerationStructureFlags_AllowUpdate) != 0 {
        out |= wgt::AccelerationStructureFlags::ALLOW_UPDATE;
    }
    if (flags & native::WGPUAccelerationStructureFlags_AllowCompaction) != 0 {
        out |= wgt::AccelerationStructureFlags::ALLOW_COMPACTION;
    }
    if (flags & native::WGPUAccelerationStructureFlags_PreferFastTrace) != 0 {
        out |= wgt::AccelerationStructureFlags::PREFER_FAST_TRACE;
    }
    if (flags & native::WGPUAccelerationStructureFlags_PreferFastBuild) != 0 {
        out |= wgt::AccelerationStructureFlags::PREFER_FAST_BUILD;
    }
    if (flags & native::WGPUAccelerationStructureFlags_LowMemory) != 0 {
        out |= wgt::AccelerationStructureFlags::LOW_MEMORY;
    }
    if (flags & native::WGPUAccelerationStructureFlags_UseTransform) != 0 {
        out |= wgt::AccelerationStructureFlags::USE_TRANSFORM;
    }
    if (flags & native::WGPUAccelerationStructureFlags_AllowRayHitVertexReturn) != 0 {
        out |= wgt::AccelerationStructureFlags::ALLOW_RAY_HIT_VERTEX_RETURN;
    }
    out
}

#[inline]
pub fn map_acceleration_structure_update_mode(
    mode: native::WGPUAccelerationStructureUpdateMode,
) -> wgt::AccelerationStructureUpdateMode {
    match mode {
        native::WGPUAccelerationStructureUpdateMode_PreferUpdate => {
            wgt::AccelerationStructureUpdateMode::PreferUpdate
        }
        _ => wgt::AccelerationStructureUpdateMode::Build,
    }
}

#[inline]
pub fn map_acceleration_structure_geometry_flags(
    flags: native::WGPUAccelerationStructureGeometryFlags,
) -> wgt::AccelerationStructureGeometryFlags {
    let mut out = wgt::AccelerationStructureGeometryFlags::empty();
    if (flags & native::WGPUAccelerationStructureGeometryFlags_Opaque) != 0 {
        out |= wgt::AccelerationStructureGeometryFlags::OPAQUE;
    }
    if (flags & native::WGPUAccelerationStructureGeometryFlags_NoDuplicateAnyHitInvocation) != 0 {
        out |= wgt::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION;
    }
    out
}

pub fn map_downlevel_capabilities(
    caps: &wgt::DownlevelCapabilities,
) -> native::WGPUDownlevelCapabilities {
    let mut flags = native::WGPUDownlevelFlags_None;
    macro_rules! flag {
        ($wgt:ident => $native:ident) => {
            if caps.flags.contains(wgt::DownlevelFlags::$wgt) {
                flags |= native::$native;
            }
        };
    }
    flag!(COMPUTE_SHADERS => WGPUDownlevelFlags_ComputeShaders);
    flag!(FRAGMENT_WRITABLE_STORAGE => WGPUDownlevelFlags_FragmentWritableStorage);
    flag!(INDIRECT_EXECUTION => WGPUDownlevelFlags_IndirectExecution);
    flag!(BASE_VERTEX => WGPUDownlevelFlags_BaseVertex);
    flag!(READ_ONLY_DEPTH_STENCIL => WGPUDownlevelFlags_ReadOnlyDepthStencil);
    flag!(NON_POWER_OF_TWO_MIPMAPPED_TEXTURES => WGPUDownlevelFlags_NonPowerOfTwoMipmappedTextures);
    flag!(CUBE_ARRAY_TEXTURES => WGPUDownlevelFlags_CubeArrayTextures);
    flag!(COMPARISON_SAMPLERS => WGPUDownlevelFlags_ComparisonSamplers);
    flag!(INDEPENDENT_BLEND => WGPUDownlevelFlags_IndependentBlend);
    flag!(VERTEX_STORAGE => WGPUDownlevelFlags_VertexStorage);
    flag!(ANISOTROPIC_FILTERING => WGPUDownlevelFlags_AnisotropicFiltering);
    flag!(FRAGMENT_STORAGE => WGPUDownlevelFlags_FragmentStorage);
    flag!(MULTISAMPLED_SHADING => WGPUDownlevelFlags_MultisampledShading);
    flag!(DEPTH_TEXTURE_AND_BUFFER_COPIES => WGPUDownlevelFlags_DepthTextureAndBufferCopies);
    flag!(WEBGPU_TEXTURE_FORMAT_SUPPORT => WGPUDownlevelFlags_WebGpuTextureFormatSupport);
    flag!(BUFFER_BINDINGS_NOT_16_BYTE_ALIGNED => WGPUDownlevelFlags_BufferBindingsNot16ByteAligned);
    flag!(UNRESTRICTED_INDEX_BUFFER => WGPUDownlevelFlags_UnrestrictedIndexBuffer);
    flag!(FULL_DRAW_INDEX_UINT32 => WGPUDownlevelFlags_FullDrawIndexUint32);
    flag!(DEPTH_BIAS_CLAMP => WGPUDownlevelFlags_DepthBiasClamp);
    flag!(VIEW_FORMATS => WGPUDownlevelFlags_ViewFormats);
    flag!(UNRESTRICTED_EXTERNAL_TEXTURE_COPIES => WGPUDownlevelFlags_UnrestrictedExternalTextureCopies);
    flag!(SURFACE_VIEW_FORMATS => WGPUDownlevelFlags_SurfaceViewFormats);
    flag!(NONBLOCKING_QUERY_RESOLVE => WGPUDownlevelFlags_NonblockingQueryResolve);
    // wgpu removed `DownlevelFlags::SHADER_F16_IN_F32`: `quantizeToF16`, `pack2x16float` and
    // `unpack2x16float` are no longer gated on it, so every adapter now has this capability.
    flags |= native::WGPUDownlevelFlags_ShaderF16InF32;
    flag!(MSL2_1 => WGPUDownlevelFlags_Msl21);
    flag!(TEXTURE_COMPRESSION => WGPUDownlevelFlags_TextureCompression);
    flag!(LINEAR_INTERPOLATION => WGPUDownlevelFlags_LinearInterpolation);
    flag!(ARBITRARY_BINDING_VIEW_DIMENSIONS => WGPUDownlevelFlags_ArbitraryBindingViewDimensions);

    let shader_model = match caps.shader_model {
        wgt::ShaderModel::Sm2 => native::WGPUShaderModel_Sm2,
        wgt::ShaderModel::Sm4 => native::WGPUShaderModel_Sm4,
        wgt::ShaderModel::Sm5 => native::WGPUShaderModel_Sm5,
    };

    native::WGPUDownlevelCapabilities {
        flags,
        shaderModel: shader_model,
    }
}

pub fn map_cooperative_scalar_type(
    t: wgt::CooperativeScalarType,
) -> native::WGPUNativeCooperativeScalarType {
    match t {
        wgt::CooperativeScalarType::F32 => native::WGPUNativeCooperativeScalarType_F32,
        wgt::CooperativeScalarType::F16 => native::WGPUNativeCooperativeScalarType_F16,
        wgt::CooperativeScalarType::I32 => native::WGPUNativeCooperativeScalarType_I32,
        wgt::CooperativeScalarType::U32 => native::WGPUNativeCooperativeScalarType_U32,
    }
}

#[allow(clippy::unnecessary_cast)]
pub fn map_state_to_u32(s: native::WGPUBufferMapState) -> u32 {
    s as u32
}

pub fn map_presentation_timestamp(
    ts: wgt::PresentationTimestamp,
) -> native::WGPUPresentationTimestamp {
    native::WGPUPresentationTimestamp {
        nanoseconds: u64::try_from(ts.0).unwrap_or(u64::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgt::Features;

    fn zeroed_device_descriptor() -> native::WGPUDeviceDescriptor {
        unsafe { std::mem::zeroed() }
    }

    fn descriptor_extras(
        hints: native::WGPUMemoryHints,
        min: u64,
        max: u64,
    ) -> native::WGPUDeviceDescriptorExtras {
        let mut extras: native::WGPUDeviceDescriptorExtras = unsafe { std::mem::zeroed() };
        extras.memoryHints = hints;
        extras.suballocatedDeviceMemoryBlockSizeMin = min;
        extras.suballocatedDeviceMemoryBlockSizeMax = max;
        extras
    }

    fn legacy_device_extras(
        hints: native::WGPUMemoryHints,
        start: u64,
        end: u64,
    ) -> native::WGPUDeviceExtras {
        let mut extras: native::WGPUDeviceExtras = unsafe { std::mem::zeroed() };
        extras.memoryHints = hints;
        extras.suballocatedDeviceMemoryBlockSizeStart = start;
        extras.suballocatedDeviceMemoryBlockSizeEnd = end;
        extras
    }

    fn mapped_memory_hints(
        legacy: Option<&native::WGPUDeviceExtras>,
        extras: Option<&native::WGPUDeviceDescriptorExtras>,
    ) -> wgt::MemoryHints {
        let descriptor = zeroed_device_descriptor();
        let (desc, _) =
            unsafe { map_device_descriptor(&descriptor, wgt::Limits::default(), legacy, extras) };
        desc.memory_hints
    }

    #[test]
    fn device_descriptor_memory_hints_prefer_descriptor_extras_over_legacy_extras() {
        let legacy = legacy_device_extras(native::WGPUMemoryHints_MemoryUsage, 0, 0);
        let extras = descriptor_extras(native::WGPUMemoryHints_Manual, 4096, 65536);
        match mapped_memory_hints(Some(&legacy), Some(&extras)) {
            wgt::MemoryHints::Manual {
                suballocated_device_memory_block_size,
            } => assert_eq!(suballocated_device_memory_block_size, 4096..65536),
            other => panic!("expected Manual from WGPUDeviceDescriptorExtras, got {other:?}"),
        }
    }

    #[test]
    fn device_descriptor_memory_hints_fall_back_to_legacy_device_extras() {
        let legacy = legacy_device_extras(native::WGPUMemoryHints_Manual, 1024, 8192);
        match mapped_memory_hints(Some(&legacy), None) {
            wgt::MemoryHints::Manual {
                suballocated_device_memory_block_size,
            } => assert_eq!(suballocated_device_memory_block_size, 1024..8192),
            other => panic!("expected Manual from legacy WGPUDeviceExtras, got {other:?}"),
        }
    }

    #[test]
    fn device_descriptor_memory_hints_default_to_performance_without_extras() {
        assert!(matches!(
            mapped_memory_hints(None, None),
            wgt::MemoryHints::Performance
        ));
    }

    #[test]
    fn device_descriptor_zero_initialized_memory_hints_mean_performance() {
        // WGPUMemoryHints_Undefined (0) must behave like Performance so that
        // zero-initialized extras keep the previous behavior.
        let legacy = legacy_device_extras(native::WGPUMemoryHints_Undefined, 0, 0);
        assert!(matches!(
            mapped_memory_hints(Some(&legacy), None),
            wgt::MemoryHints::Performance
        ));
    }

    #[test]
    fn load_op_maps_standard_and_native_extension_values() {
        assert!(matches!(
            map_load_op(native::WGPULoadOp_Load, 0u32),
            Some(wgc::command::LoadOp::Load)
        ));
        assert!(matches!(
            map_load_op(native::WGPULoadOp_Clear, 7u32),
            Some(wgc::command::LoadOp::Clear(7))
        ));
        assert!(matches!(
            map_load_op(native::WGPULoadOp_DontCare as native::WGPULoadOp, 0u32),
            Some(wgc::command::LoadOp::DontCare(_))
        ));
    }

    #[test]
    fn load_op_rejects_values_outside_standard_and_native_sets() {
        assert!(map_load_op(0x7EAD_BEEF as native::WGPULoadOp, 0u32).is_none());
    }

    #[test]
    fn multi_draw_indirect_count_feature_round_trips_through_the_c_abi() {
        assert_eq!(
            map_feature(native::WGPUNativeFeature_MultiDrawIndirectCount),
            Some(Features::MULTI_DRAW_INDIRECT_COUNT)
        );
        assert!(features_to_native(Features::MULTI_DRAW_INDIRECT_COUNT)
            .contains(&native::WGPUNativeFeature_MultiDrawIndirectCount));
    }

    #[test]
    fn retired_multi_draw_indirect_feature_value_is_rejected() {
        // 0x00030003 was WGPUNativeFeature_MultiDrawIndirect before wgpu made
        // fixed-count multi-draw unconditional (gfx-rs/wgpu#8162). The hole
        // must not silently map to another feature.
        assert_eq!(map_feature(0x00030003 as native::WGPUFeatureName), None);
    }

    #[test]
    fn experimental_features_map_to_wgpu_experimental_features() {
        assert_eq!(
            map_feature(native::WGPUNativeFeature_ExperimentalMeshShader),
            Some(Features::EXPERIMENTAL_MESH_SHADER)
        );
        assert_eq!(
            map_feature(native::WGPUNativeFeature_ExperimentalMeshShaderMultiview),
            Some(Features::EXPERIMENTAL_MESH_SHADER_MULTIVIEW)
        );
        assert_eq!(
            map_feature(native::WGPUNativeFeature_ExperimentalRayHitVertexReturn),
            Some(Features::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN)
        );
    }

    #[test]
    fn feature_name_table_round_trips_every_mapped_feature() {
        let names = features_to_native(Features::all());
        assert!(
            !names.is_empty(),
            "features_to_native must enumerate the mapped feature names"
        );

        let mut seen = std::collections::HashSet::new();
        for name in names {
            let feature = map_feature(name)
                .unwrap_or_else(|| panic!("feature name {name:#010x} has no reverse mapping"));
            assert!(
                Features::all().contains(feature),
                "feature name {name:#010x} maps outside Features::all()"
            );
            assert!(
                seen.insert(name),
                "feature name {name:#010x} is produced by two different features"
            );
        }

        // The table is reviewed on every wgpu upgrade: this count changes when
        // wgpu adds features and the mapping table grows to match.
        assert_eq!(seen.len(), features_to_native(Features::all()).len());
    }

    #[test]
    fn map_features_accumulates_recognized_names_and_ignores_unknown_values() {
        let names = [
            native::WGPUFeatureName_TimestampQuery,
            native::WGPUFeatureName_DepthClipControl,
            native::WGPUNativeFeature_MultiDrawIndirectCount,
            0x7EAD_BEE0 as native::WGPUFeatureName,
        ];
        let mapped = map_features(&names);
        assert!(mapped.contains(Features::TIMESTAMP_QUERY));
        assert!(mapped.contains(Features::DEPTH_CLIP_CONTROL));
        assert!(mapped.contains(Features::MULTI_DRAW_INDIRECT_COUNT));
        assert_eq!(map_features(&[]), Features::empty());
    }

    #[test]
    fn surface_color_space_maps_every_c_abi_value_and_defaults_unknown_to_auto() {
        let pairs = [
            (
                native::WGPUSurfaceColorSpace_Srgb,
                wgt::SurfaceColorSpace::Srgb,
            ),
            (
                native::WGPUSurfaceColorSpace_ExtendedSrgbLinear,
                wgt::SurfaceColorSpace::ExtendedSrgbLinear,
            ),
            (
                native::WGPUSurfaceColorSpace_DisplayP3,
                wgt::SurfaceColorSpace::DisplayP3,
            ),
            (
                native::WGPUSurfaceColorSpace_Bt2100Pq,
                wgt::SurfaceColorSpace::Bt2100Pq,
            ),
            (
                native::WGPUSurfaceColorSpace_Bt2100Hlg,
                wgt::SurfaceColorSpace::Bt2100Hlg,
            ),
            (
                native::WGPUSurfaceColorSpace_ExtendedSrgb,
                wgt::SurfaceColorSpace::ExtendedSrgb,
            ),
            (
                native::WGPUSurfaceColorSpace_ExtendedDisplayP3,
                wgt::SurfaceColorSpace::ExtendedDisplayP3,
            ),
        ];
        for (c_value, expected) in pairs {
            assert_eq!(map_surface_color_space(c_value), expected);
        }
        assert_eq!(
            map_surface_color_space(native::WGPUSurfaceColorSpace_Auto),
            wgt::SurfaceColorSpace::Auto
        );
        assert_eq!(
            map_surface_color_space(0x7EAD_BEE0 as native::WGPUSurfaceColorSpace),
            wgt::SurfaceColorSpace::Auto
        );
    }
}
