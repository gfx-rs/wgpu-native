use std::future;
use std::pin::Pin;
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use wgpu::custom::*;
use wgpu_c_bindings as native;
use wgpu_c_bindings::*;

use crate::conv;
use crate::device::{CDevice, CQueue, DeviceLostHandler, ErrorHandler};

pub(crate) fn adapter_info_with_extras(
    info: &native::WGPUAdapterInfo,
    extras: &native::WGPUAdapterInfoExtras,
) -> wgpu::AdapterInfo {
    let device_type = conv::map_device_type_from_native(info.adapterType);
    let backend = conv::map_backend_from_native(info.backendType);
    wgpu::AdapterInfo {
        name: unsafe { conv::string_view_to_string(info.device) },
        vendor: info.vendorID,
        device: info.deviceID,
        device_type,
        device_pci_bus_id: unsafe { conv::string_view_to_string(extras.devicePciBusId) },
        driver: unsafe { conv::string_view_to_string(info.vendor) },
        driver_info: unsafe { conv::string_view_to_string(info.description) },
        backend,
        subgroup_min_size: info.subgroupMinSize,
        subgroup_max_size: info.subgroupMaxSize,
        transient_saves_memory: match extras.transientSavesMemory {
            native::WGPUOptionalBool_True => Some(true),
            native::WGPUOptionalBool_False => Some(false),
            _ => None,
        },
        limit_bucket: None,
    }
}

pub(crate) fn get_adapter_info(adapter: native::WGPUAdapter) -> wgpu::AdapterInfo {
    let mut extras = native::WGPUAdapterInfoExtras {
        chain: native::WGPUChainedStruct {
            next: std::ptr::null_mut(),
            sType: native::WGPUSType_AdapterInfoExtras,
        },
        transientSavesMemory: 0,
        devicePciBusId: conv::null_string_view(),
    };
    let mut raw = native::WGPUAdapterInfo {
        nextInChain: std::ptr::from_mut::<native::WGPUChainedStruct>(&mut extras.chain),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { wgpuAdapterGetInfo(adapter, std::ptr::from_mut(&mut raw)) };
    let info = adapter_info_with_extras(&raw, &extras);
    unsafe { wgpuAdapterInfoFreeMembers(raw) };
    info
}

// ── CAdapter ──────────────────────────────────────────────────────────────────

pub struct CAdapter {
    pub(crate) ptr: native::WGPUAdapter,
}

impl std::fmt::Debug for CAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CAdapter").field("ptr", &self.ptr).finish()
    }
}

unsafe impl Send for CAdapter {}
unsafe impl Sync for CAdapter {}

impl Drop for CAdapter {
    fn drop(&mut self) {
        unsafe { wgpuAdapterRelease(self.ptr) };
    }
}

impl AdapterInterface for CAdapter {
    fn request_device(
        &self,
        desc: &wgpu::DeviceDescriptor<'_>,
    ) -> Pin<Box<dyn RequestDeviceFuture>> {
        let mut required_features = conv::features_to_native(desc.required_features);

        let mut c_native_limits = conv::native_limits_from_wgpu(&desc.required_limits);
        let mut c_compatibility = conv::compatibility_limits_to_native(&desc.required_limits);
        c_native_limits.chain.next =
            std::ptr::from_mut::<native::WGPUChainedStruct>(&mut c_compatibility.chain);
        let mut c_limits = conv::limits_to_native(&desc.required_limits);
        c_limits.nextInChain =
            std::ptr::from_mut::<native::WGPUChainedStruct>(&mut c_native_limits.chain);

        let label = desc.label.map(|s| s.to_owned());
        let label_sv = label
            .as_deref()
            .map(conv::str_to_string_view)
            .unwrap_or(conv::null_string_view());

        // Uncaptured error callback: delegates to the handler registered via
        // on_uncaptured_error(), or, when none is set, treats the error as fatal —
        // matching wgpu's default `ErrorSinkRaw` behavior (`default_error_handler`
        // panics). Silently ignoring would diverge from wgpu: `expect_fail` tests
        // that rely on an uncaptured error surfacing (rather than an error scope)
        // would see no failure at all.
        unsafe extern "C" fn uncaptured_error_cb(
            _device: *const native::WGPUDevice,
            type_: native::WGPUErrorType,
            message: native::WGPUStringView,
            userdata1: *mut std::ffi::c_void,
            _userdata2: *mut std::ffi::c_void,
        ) {
            crate::catch_callback_panic(|| {
                let handler_arc = unsafe { &*(userdata1 as *const ErrorHandler) };
                let guard = handler_arc.lock().unwrap();
                let msg = unsafe { crate::conv::string_view_to_string(message) };
                let error = match type_ {
                    native::WGPUErrorType_Validation => wgpu::Error::Validation {
                        source: Box::new(std::io::Error::other(msg.clone())),
                        description: msg,
                    },
                    native::WGPUErrorType_OutOfMemory => wgpu::Error::OutOfMemory {
                        source: Box::new(std::io::Error::other(msg)),
                    },
                    _ => wgpu::Error::Internal {
                        source: Box::new(std::io::Error::other(msg.clone())),
                        description: msg,
                    },
                };
                if let Some(handler) = guard.as_ref() {
                    let handler = Arc::clone(handler);
                    drop(guard);
                    handler(error);
                } else {
                    drop(guard);
                    // No handler registered: fatal by default, mirroring wgpu's
                    // `default_error_handler`. The panic is captured by
                    // `catch_callback_panic` and re-raised on the Rust side by the
                    // `resume_callback_panic()` that follows each wgpu-native C call.
                    log::error!("Handling wgpu errors as fatal by default");
                    panic!("wgpu error: {error}\n");
                }
            });
        }

        // Registered at device creation; wgpu-native doesn't currently wire this to
        // wgpu-core's device_lost_closure, so GPU-initiated loss never fires it.
        // CDevice::destroy() fires it manually as a fallback; .take() here prevents
        // double-firing if wgpu-native is later fixed to invoke the callback.
        unsafe extern "C" fn device_lost_cb(
            _device: *const native::WGPUDevice,
            reason: native::WGPUDeviceLostReason,
            message: native::WGPUStringView,
            userdata1: *mut std::ffi::c_void,
            _userdata2: *mut std::ffi::c_void,
        ) {
            crate::catch_callback_panic(|| {
                let handler = unsafe { &*(userdata1 as *const DeviceLostHandler) };
                // .take() ensures at most one fire: if this runs, CDevice::destroy()'s fallback
                // will see None and skip its manual invocation.
                let callback = handler.lock().unwrap().take();
                if let Some(callback) = callback {
                    let reason_wgpu = match reason {
                        native::WGPUDeviceLostReason_Destroyed => wgpu::DeviceLostReason::Destroyed,
                        _ => wgpu::DeviceLostReason::Unknown,
                    };
                    let msg = unsafe { crate::conv::string_view_to_string(message) };
                    callback(reason_wgpu, msg);
                }
            });
        }

        // Box for stable heap address: handler_ptr is passed as userdata1 to the C
        // callback, which must point to the ErrorHandler (Arc<Mutex<...>>) itself.
        // Arc::as_ptr returns *const inner T (the Mutex), not *const Arc, so we
        // wrap in Box to obtain a stable pointer to the Arc.
        let error_handler: Box<ErrorHandler> = Box::new(Arc::new(Mutex::new(None)));
        let handler_ptr = error_handler.as_ref() as *const ErrorHandler;

        let device_lost_handler: Box<DeviceLostHandler> = Box::new(Mutex::new(None));
        let device_lost_ptr = device_lost_handler.as_ref() as *const DeviceLostHandler;

        let (memory_hints, mem_min, mem_max) = conv::memory_hints_to_native(&desc.memory_hints);
        let mut device_extras = native::WGPUDeviceDescriptorExtras {
            chain: native::WGPUChainedStruct {
                next: std::ptr::null_mut(),
                sType: native::WGPUSType_DeviceDescriptorExtras,
            },
            memoryHints: memory_hints,
            suballocatedDeviceMemoryBlockSizeMin: mem_min,
            suballocatedDeviceMemoryBlockSizeMax: mem_max,
            experimentalFeaturesEnabled: desc.experimental_features.is_enabled() as _,
        };
        let c_desc = native::WGPUDeviceDescriptor {
            nextInChain: std::ptr::from_mut::<native::WGPUChainedStruct>(&mut device_extras.chain),
            label: label_sv,
            requiredFeatureCount: required_features.len(),
            requiredFeatures: required_features.as_mut_ptr(),
            requiredLimits: &c_limits,
            defaultQueue: native::WGPUQueueDescriptor {
                nextInChain: std::ptr::null_mut(),
                label: conv::null_string_view(),
            },
            // SAFETY: handler_ptr and device_lost_ptr point into local Box heap allocations.
            // On success these Boxes are moved into CDevice (below), so the pointers remain
            // valid for the device's lifetime. wgpu-native won't invoke these callbacks after
            // wgpuDeviceRelease, which fires in CDevice::drop. On failure the device is null
            // so neither callback can be invoked, and the Boxes are safely dropped here.
            deviceLostCallbackInfo: native::WGPUDeviceLostCallbackInfo {
                nextInChain: std::ptr::null_mut(),
                mode: native::WGPUCallbackMode_AllowSpontaneous,
                callback: Some(device_lost_cb),
                userdata1: device_lost_ptr as *mut _,
                userdata2: std::ptr::null_mut(),
            },
            uncapturedErrorCallbackInfo: native::WGPUUncapturedErrorCallbackInfo {
                nextInChain: std::ptr::null_mut(),
                callback: Some(uncaptured_error_cb),
                userdata1: handler_ptr as *mut _,
                userdata2: std::ptr::null_mut(),
            },
        };

        struct Out {
            device: native::WGPUDevice,
            status: native::WGPURequestDeviceStatus,
            message: String,
        }
        let mut out = Out {
            device: std::ptr::null_mut(),
            status: native::WGPURequestDeviceStatus_Error,
            message: String::new(),
        };

        unsafe extern "C" fn callback(
            status: native::WGPURequestDeviceStatus,
            device: native::WGPUDevice,
            message: native::WGPUStringView,
            userdata1: *mut std::ffi::c_void,
            _userdata2: *mut std::ffi::c_void,
        ) {
            crate::catch_callback_panic(|| {
                let out = &mut *(userdata1 as *mut Out);
                out.status = status;
                out.device = device;
                out.message = unsafe { crate::conv::string_view_to_string(message) };
            });
        }

        let callback_info = native::WGPURequestDeviceCallbackInfo {
            nextInChain: std::ptr::null_mut(),
            mode: native::WGPUCallbackMode_AllowSpontaneous,
            callback: Some(callback),
            userdata1: std::ptr::addr_of_mut!(out).cast(),
            userdata2: std::ptr::null_mut(),
        };

        let info = get_adapter_info(self.ptr);

        unsafe { wgpuAdapterRequestDevice(self.ptr, std::ptr::from_ref(&c_desc), callback_info) };

        let result =
            if out.status == native::WGPURequestDeviceStatus_Success && !out.device.is_null() {
                let queue_ptr = unsafe { wgpuDeviceGetQueue(out.device) };
                let error_scope_depth = Arc::new(AtomicU32::new(0));
                let queue_count = Arc::new(AtomicU32::new(1));
                Ok((
                    DispatchDevice::custom(CDevice {
                        ptr: out.device,
                        adapter_ptr: {
                            unsafe { wgpuAdapterAddRef(self.ptr) };
                            self.ptr
                        },
                        info,
                        error_handler,
                        device_lost_handler,
                        error_scope_depth: Arc::clone(&error_scope_depth),
                        queue_count: Arc::clone(&queue_count),
                    }),
                    DispatchQueue::custom(CQueue {
                        ptr: queue_ptr,
                        device_ptr: out.device,
                        error_scope_depth,
                        queue_count,
                    }),
                ))
            } else {
                Err(wgpu::RequestDeviceError::from_message(format!(
                    "wgpu-native: request_device failed (status={}, message={})",
                    out.status, out.message
                )))
            };

        Box::pin(future::ready(result))
    }

    fn is_surface_supported(&self, surface: &DispatchSurface) -> bool {
        let surface_ptr = surface.as_custom::<crate::surface::CSurface>().unwrap().ptr;
        unsafe { wgpuAdapterIsSurfaceSupported(self.ptr, surface_ptr) != 0 }
    }

    fn features(&self) -> wgpu::Features {
        let mut supported: native::WGPUSupportedFeatures = unsafe { std::mem::zeroed() };
        unsafe { wgpuAdapterGetFeatures(self.ptr, std::ptr::from_mut(&mut supported)) };
        let result = conv::map_supported_features(&supported);
        unsafe { wgpuSupportedFeaturesFreeMembers(supported) };
        result
    }

    fn limits(&self) -> wgpu::Limits {
        let mut native_limits: native::WGPUNativeLimits = unsafe { std::mem::zeroed() };
        native_limits.chain = native::WGPUChainedStruct {
            next: std::ptr::null_mut(),
            sType: native::WGPUSType_NativeLimits,
        };
        let mut compatibility = conv::compatibility_limits_to_native(&wgpu::Limits::default());
        native_limits.chain.next =
            std::ptr::from_mut::<native::WGPUChainedStruct>(&mut compatibility.chain);
        let mut limits: native::WGPULimits = unsafe { std::mem::zeroed() };
        limits.nextInChain =
            std::ptr::from_mut::<native::WGPUChainedStruct>(&mut native_limits.chain);
        unsafe { wgpuAdapterGetLimits(self.ptr, std::ptr::from_mut(&mut limits)) };
        conv::map_limits(&limits, Some(&native_limits), &compatibility)
    }

    fn downlevel_capabilities(&self) -> wgpu::DownlevelCapabilities {
        let c = unsafe { wgpuAdapterGetDownlevelCapabilities(self.ptr) };
        let mut flags = wgpu::DownlevelFlags::empty();
        macro_rules! flag {
            ($native:ident => $wgpu:ident) => {
                if c.flags & native::$native != 0 {
                    flags |= wgpu::DownlevelFlags::$wgpu;
                }
            };
        }
        flag!(WGPUDownlevelFlags_ComputeShaders => COMPUTE_SHADERS);
        flag!(WGPUDownlevelFlags_FragmentWritableStorage => FRAGMENT_WRITABLE_STORAGE);
        flag!(WGPUDownlevelFlags_IndirectExecution => INDIRECT_EXECUTION);
        flag!(WGPUDownlevelFlags_BaseVertex => BASE_VERTEX);
        flag!(WGPUDownlevelFlags_ReadOnlyDepthStencil => READ_ONLY_DEPTH_STENCIL);
        flag!(WGPUDownlevelFlags_NonPowerOfTwoMipmappedTextures => NON_POWER_OF_TWO_MIPMAPPED_TEXTURES);
        flag!(WGPUDownlevelFlags_CubeArrayTextures => CUBE_ARRAY_TEXTURES);
        flag!(WGPUDownlevelFlags_ComparisonSamplers => COMPARISON_SAMPLERS);
        flag!(WGPUDownlevelFlags_IndependentBlend => INDEPENDENT_BLEND);
        flag!(WGPUDownlevelFlags_VertexStorage => VERTEX_STORAGE);
        flag!(WGPUDownlevelFlags_AnisotropicFiltering => ANISOTROPIC_FILTERING);
        flag!(WGPUDownlevelFlags_FragmentStorage => FRAGMENT_STORAGE);
        flag!(WGPUDownlevelFlags_MultisampledShading => MULTISAMPLED_SHADING);
        flag!(WGPUDownlevelFlags_DepthTextureAndBufferCopies => DEPTH_TEXTURE_AND_BUFFER_COPIES);
        flag!(WGPUDownlevelFlags_WebGpuTextureFormatSupport => WEBGPU_TEXTURE_FORMAT_SUPPORT);
        flag!(WGPUDownlevelFlags_BufferBindingsNot16ByteAligned => BUFFER_BINDINGS_NOT_16_BYTE_ALIGNED);
        flag!(WGPUDownlevelFlags_UnrestrictedIndexBuffer => UNRESTRICTED_INDEX_BUFFER);
        flag!(WGPUDownlevelFlags_FullDrawIndexUint32 => FULL_DRAW_INDEX_UINT32);
        flag!(WGPUDownlevelFlags_DepthBiasClamp => DEPTH_BIAS_CLAMP);
        flag!(WGPUDownlevelFlags_ViewFormats => VIEW_FORMATS);
        flag!(WGPUDownlevelFlags_UnrestrictedExternalTextureCopies => UNRESTRICTED_EXTERNAL_TEXTURE_COPIES);
        flag!(WGPUDownlevelFlags_SurfaceViewFormats => SURFACE_VIEW_FORMATS);
        flag!(WGPUDownlevelFlags_NonblockingQueryResolve => NONBLOCKING_QUERY_RESOLVE);
        flag!(WGPUDownlevelFlags_Msl21 => MSL2_1);
        flag!(WGPUDownlevelFlags_TextureCompression => TEXTURE_COMPRESSION);
        flag!(WGPUDownlevelFlags_LinearInterpolation => LINEAR_INTERPOLATION);
        flag!(WGPUDownlevelFlags_ArbitraryBindingViewDimensions => ARBITRARY_BINDING_VIEW_DIMENSIONS);
        let shader_model = match c.shaderModel {
            native::WGPUShaderModel_Sm2 => wgpu::ShaderModel::Sm2,
            native::WGPUShaderModel_Sm4 => wgpu::ShaderModel::Sm4,
            _ => wgpu::ShaderModel::Sm5,
        };
        wgpu::DownlevelCapabilities {
            flags,
            limits: wgpu::DownlevelLimits {},
            shader_model,
        }
    }

    fn get_info(&self) -> wgpu::AdapterInfo {
        get_adapter_info(self.ptr)
    }

    fn get_texture_format_features(
        &self,
        format: wgpu::TextureFormat,
    ) -> wgpu::TextureFormatFeatures {
        let native_fmt = conv::texture_format_to_native(format);
        if native_fmt == native::WGPUTextureFormat_Undefined {
            return format.guaranteed_format_features(self.features());
        }
        let mut caps = native::WGPUNativeTextureFormatCapabilities {
            allowedUsages: 0,
            allowedWgpuUsages: 0,
            flags: 0,
        };
        let status = unsafe {
            wgpuAdapterGetTextureFormatCapabilities(
                self.ptr,
                native_fmt,
                std::ptr::from_mut(&mut caps),
            )
        };
        if status != native::WGPUStatus_Success {
            return format.guaranteed_format_features(self.features());
        }
        conv::map_texture_format_capabilities(&caps)
    }

    fn get_presentation_timestamp(&self) -> wgpu::PresentationTimestamp {
        let ts = unsafe { wgpuAdapterGetPresentationTimestamp(self.ptr) };
        wgpu::PresentationTimestamp(ts.nanoseconds as u128)
    }

    fn cooperative_matrix_properties(&self) -> Vec<wgpu::wgt::CooperativeMatrixProperties> {
        let count =
            unsafe { wgpuAdapterGetCooperativeMatrixProperties(self.ptr, std::ptr::null_mut(), 0) };
        if count == 0 {
            return Vec::new();
        }
        let mut c_props = vec![
            native::WGPUCooperativeMatrixProperties {
                mSize: 0,
                nSize: 0,
                kSize: 0,
                abType: native::WGPUNativeCooperativeScalarType_F32,
                crType: native::WGPUNativeCooperativeScalarType_F32,
                saturatingAccumulation: 0,
            };
            count
        ];
        unsafe {
            wgpuAdapterGetCooperativeMatrixProperties(self.ptr, c_props.as_mut_ptr(), c_props.len())
        };
        c_props
            .into_iter()
            .map(|p| wgpu::wgt::CooperativeMatrixProperties {
                m_size: p.mSize,
                n_size: p.nSize,
                k_size: p.kSize,
                ab_type: conv::cooperative_scalar_type_from_native(p.abType),
                cr_type: conv::cooperative_scalar_type_from_native(p.crType),
                saturating_accumulation: p.saturatingAccumulation != 0,
            })
            .collect()
    }

    // Not in the C API.
    fn ray_tracing_invocation_reorder_mode(&self) -> wgpu::wgt::RayTracingInvocationReorderMode {
        wgpu::wgt::RayTracingInvocationReorderMode::None
    }
}
