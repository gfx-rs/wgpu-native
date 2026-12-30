#![allow(clippy::missing_safety_doc)]

use conv::{
    from_u64_bits, map_acceleration_structure_flags, map_acceleration_structure_geometry_flags,
    map_acceleration_structure_update_mode, map_adapter_type, map_backend_type,
    map_bind_group_entry, map_bind_group_layout_entry, map_buffer_usage,
    map_cooperative_scalar_type, map_device_descriptor, map_index_format,
    map_instance_backend_flags, map_instance_descriptor, map_pipeline_layout_descriptor,
    map_query_set_descriptor, map_query_set_index, map_sampler_border_color_extras,
    map_shader_module, map_shader_runtime_checks, map_state_to_u32, map_surface,
    map_surface_configuration, map_texture_binding_view_dimension, map_texture_descriptor_usage,
    map_texture_view_swizzle, map_texture_view_usage, map_vertex_format, CreateSurfaceParams,
};
use parking_lot::Mutex;
use smallvec::SmallVec;
use std::{
    borrow::Cow,
    error,
    ffi::c_void,
    mem::{self},
    num::NonZeroU32,
    sync::{atomic, Arc},
    thread,
};
use utils::{
    get_base_device_limits_from_adapter_limits, make_slice, str_into_string_view,
    string_view_into_label, string_view_into_str, texture_format_has_depth,
};
use wgc::{
    command::{ComputePass, RenderPass},
    resource::{self, ParentDevice as _},
    Label,
};

use crate::conv::map_primitive_state;

pub mod conv;
pub mod logging;
pub mod unimplemented;
pub mod utils;

pub mod native {
    #![allow(non_upper_case_globals)]
    #![allow(non_camel_case_types)]
    #![allow(non_snake_case)]
    #![allow(dead_code)]
    #![allow(rustdoc::broken_intra_doc_links)]
    #![allow(rustdoc::invalid_html_tags)]
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

/// The wgpu-core instance. Resources are held as `Arc`s of wgpu-core's own
/// types; wgpu-core no longer has an id-based `Global`.
pub type Context = wgc::instance::Instance;

pub struct WGPUAdapterImpl {
    raw: Arc<wgc::instance::Adapter>,
}

pub struct WGPUBindGroupImpl {
    raw: Arc<wgc::binding_model::BindGroup>,
}

pub struct WGPUBindGroupLayoutImpl {
    raw: Arc<wgc::binding_model::BindGroupLayout>,
}

struct BufferData {
    usage: native::WGPUBufferUsage,
    size: u64,
}
pub struct WGPUBufferImpl {
    raw: Arc<wgc::resource::Buffer>,
    data: BufferData,
    map_state: Arc<atomic::AtomicU32>,
}

pub struct WGPUCommandBufferImpl {
    raw: Arc<wgc::command::CommandBuffer>,
}

pub struct WGPUCommandEncoderImpl {
    raw: Arc<wgc::command::CommandEncoder>,
}

pub struct WGPUComputePassEncoderImpl {
    encoder: *mut ComputePass,
}
impl Drop for WGPUComputePassEncoderImpl {
    fn drop(&mut self) {
        if !thread::panicking() {
            drop(unsafe { Box::from_raw(self.encoder) });
        }
    }
}
// ComputePassEncoder is thread-unsafe
unsafe impl Send for WGPUComputePassEncoderImpl {}
unsafe impl Sync for WGPUComputePassEncoderImpl {}

pub struct WGPUComputePipelineImpl {
    raw: Arc<wgc::pipeline::ComputePipeline>,
}

pub struct WGPUDeviceImpl {
    raw: Arc<wgc::device::Device>,
    queue: Arc<wgc::device::queue::Queue>,
}
impl Drop for WGPUDeviceImpl {
    fn drop(&mut self) {
        if !thread::panicking() {
            // pre v27 this would wait for 60 seconds instead of waiting indefinitely
            match self.raw.poll(wgt::PollType::wait_indefinitely()) {
                Ok(_) => (),
                Err(err) => handle_error_fatal(err, "WGPUDeviceImpl::drop"),
            }
        }
    }
}

pub struct WGPUInstanceImpl {
    context: Arc<Context>,
}

pub struct WGPUPipelineLayoutImpl {
    raw: Arc<wgc::binding_model::PipelineLayout>,
}

struct QuerySetData {
    query_type: native::WGPUQueryType,
    query_count: u32,
}
pub struct WGPUQuerySetImpl {
    raw: Arc<wgc::resource::QuerySet>,
    data: QuerySetData,
}

pub struct WGPUQueueImpl {
    raw: Arc<wgc::device::queue::Queue>,
}

pub struct WGPURenderBundleImpl {
    raw: Arc<wgc::command::RenderBundle>,
}

pub struct WGPURenderBundleEncoderImpl {
    encoder: *mut Option<*mut wgc::command::RenderBundleEncoder>,
}
impl Drop for WGPURenderBundleEncoderImpl {
    fn drop(&mut self) {
        if !thread::panicking() {
            let encoder = unsafe { Box::from_raw(self.encoder) };
            if let Some(encoder) = *encoder {
                drop(unsafe { Box::from_raw(encoder) });
            }
        }
    }
}
// RenderBundleEncoder is thread-unsafe
unsafe impl Send for WGPURenderBundleEncoderImpl {}
unsafe impl Sync for WGPURenderBundleEncoderImpl {}

pub struct WGPURenderPassEncoderImpl {
    encoder: *mut RenderPass,
}
impl Drop for WGPURenderPassEncoderImpl {
    fn drop(&mut self) {
        if !thread::panicking() {
            drop(unsafe { Box::from_raw(self.encoder) });
        }
    }
}
// RenderPassEncodee is thread-unsafe
unsafe impl Send for WGPURenderPassEncoderImpl {}
unsafe impl Sync for WGPURenderPassEncoderImpl {}

pub struct WGPURenderPipelineImpl {
    raw: Arc<wgc::pipeline::RenderPipeline>,
}

pub struct WGPUPipelineCacheImpl {
    raw: Arc<wgc::pipeline::PipelineCache>,
}

pub struct WGPUBlasImpl {
    raw: Arc<wgc::resource::Blas>,
    handle: Option<u64>,
}

pub struct WGPUExternalTextureImpl {
    raw: Arc<wgc::resource::ExternalTexture>,
}

pub struct WGPUTlasImpl {
    raw: Arc<wgc::resource::Tlas>,
}

pub struct WGPUSamplerImpl {
    raw: Arc<wgc::resource::Sampler>,
}

pub struct CompilationMessage {
    pub message: String,
    pub message_type: native::WGPUCompilationMessageType,
    pub line_num: u64,
    pub line_pos: u64,
    pub offset: u64,
    pub length: u64,
}

pub struct WGPUShaderModuleImpl {
    raw: Option<Arc<wgc::pipeline::ShaderModule>>,
    compilation_messages: Vec<CompilationMessage>,
}

struct SurfaceData {
    texture_data: TextureData,
    acquired_texture: Option<Arc<wgc::resource::Texture>>,
}

pub struct WGPUSurfaceImpl {
    raw: Arc<wgc::instance::Surface>,
    data: Mutex<Option<SurfaceData>>,
}

#[derive(Copy, Clone)]
struct TextureData {
    usage: native::WGPUTextureUsage,
    dimension: native::WGPUTextureDimension,
    size: native::WGPUExtent3D,
    format: native::WGPUTextureFormat,
    mip_level_count: u32,
    sample_count: u32,
}

pub struct WGPUTextureImpl {
    raw: Arc<wgc::resource::Texture>,
    data: TextureData,
    // Keep the surface alive until its last texture is released.
    surface: Option<Arc<WGPUSurfaceImpl>>,
}
impl Drop for WGPUTextureImpl {
    fn drop(&mut self) {
        if thread::panicking() {
            return;
        }
        if let Some(surface) = &self.surface {
            let mut data = surface.data.lock();
            if let Some(data) = data.as_mut() {
                // A retained texture from an earlier presentation must never
                // discard a newer acquisition. Serialize release with acquire,
                // present, configure, and explicit discard on this surface.
                let is_current = data
                    .acquired_texture
                    .as_ref()
                    .is_some_and(|acquired| Arc::ptr_eq(acquired, &self.raw));
                if is_current {
                    data.acquired_texture = None;
                    match surface.raw.discard() {
                        Ok(()) | Err(wgc::present::SurfaceError::TextureDestroyed) => (),
                        Err(cause) => handle_error_fatal(cause, "wgpuTextureRelease"),
                    }
                }
            }
        }
    }
}

pub struct WGPUTextureViewImpl {
    raw: Arc<wgc::resource::TextureView>,
}

const NULL_FUTURE: native::WGPUFuture = native::WGPUFuture { id: 0 };
const EMPTY_STRING: native::WGPUStringView = native::WGPUStringView {
    length: 0,
    data: std::ptr::null(),
};

struct DeviceCallback<T> {
    callback: T,
    userdata: utils::Userdata,
}
unsafe impl<T> Send for DeviceCallback<T> {}
unsafe impl<T> Sync for DeviceCallback<T> {}

type UncapturedErrorCallback = DeviceCallback<native::WGPUUncapturedErrorCallback>;
type DeviceLostCallback = DeviceCallback<native::WGPUDeviceLostCallback>;

unsafe extern "C" fn default_uncaptured_error_handler(
    _device: *const native::WGPUDevice,
    _typ: native::WGPUErrorType,
    message: native::WGPUStringView,
    _userdata1: *mut ::std::os::raw::c_void,
    _userdata2: *mut ::std::os::raw::c_void,
) {
    let message = string_view_into_str(message).unwrap_or("");
    log::warn!("Handling wgpu uncaptured errors as fatal by default");
    panic!("wgpu uncaptured error:\n{message}\n");
}
const DEFAULT_UNCAPTURED_ERROR_HANDLER: UncapturedErrorCallback = UncapturedErrorCallback {
    callback: Some(default_uncaptured_error_handler),
    userdata: utils::Userdata::NULL,
};

unsafe extern "C" fn default_device_lost_handler(
    _device: *const native::WGPUDevice,
    reason: native::WGPUDeviceLostReason,
    message: native::WGPUStringView,
    _userdata1: *mut ::std::os::raw::c_void,
    _userdata2: *mut ::std::os::raw::c_void,
) {
    // wgpu-core also reports an intentional `wgpuDeviceDestroy` through the
    // device-lost closure; only an unexpected loss is fatal by default.
    if reason == native::WGPUDeviceLostReason_Destroyed {
        return;
    }
    let message = string_view_into_str(message).unwrap_or("");
    log::warn!("Handling wgpu device lost errors as fatal by default");
    panic!("wgpu device lost error:\n{message}\n");
}
const DEFAULT_DEVICE_LOST_HANDLER: DeviceLostCallback = DeviceLostCallback {
    callback: Some(default_device_lost_handler),
    userdata: utils::Userdata::NULL,
};

/// Bridge wgpu-core's device error sink and device-lost closure to the C callbacks.
///
/// wgpu-core owns error scopes and the uncaptured-error handler since the
/// id-based `Global` was removed, so wgpu-native no longer keeps a sink of its own.
fn install_device_callbacks(
    device: &Arc<WGPUDeviceImpl>,
    uncaptured_handler: UncapturedErrorCallback,
    device_lost_handler: DeviceLostCallback,
) {
    let weak = Arc::downgrade(device);
    device
        .raw
        .on_uncaptured_error(Arc::new(move |err: wgt::error::Error| {
            let Some(callback) = uncaptured_handler.callback else {
                return;
            };
            let typ = map_error_type(&err);
            let msg = err.to_string();
            let device = weak.as_ptr();
            unsafe {
                callback(
                    &device,
                    typ,
                    str_into_string_view(&msg),
                    uncaptured_handler.userdata.get_1(),
                    uncaptured_handler.userdata.get_2(),
                )
            };
        }));

    let weak = Arc::downgrade(device);
    device
        .raw
        .set_device_lost_closure(Box::new(move |reason, message: String| {
            let Some(callback) = device_lost_handler.callback else {
                return;
            };
            let reason = match reason {
                wgt::DeviceLostReason::Unknown => native::WGPUDeviceLostReason_Unknown,
                wgt::DeviceLostReason::Destroyed => native::WGPUDeviceLostReason_Destroyed,
            };
            let device = weak.as_ptr();
            unsafe {
                callback(
                    &device,
                    reason,
                    str_into_string_view(&message),
                    device_lost_handler.userdata.get_1(),
                    device_lost_handler.userdata.get_2(),
                )
            };
        }));
}

fn map_error_type(err: &wgt::error::Error) -> native::WGPUErrorType {
    match err {
        wgt::error::Error::OutOfMemory { .. } => native::WGPUErrorType_OutOfMemory,
        wgt::error::Error::Validation { .. } => native::WGPUErrorType_Validation,
        wgt::error::Error::Internal { .. } => native::WGPUErrorType_Internal,
    }
}

fn format_error(err: &(impl error::Error + 'static)) -> String {
    let mut output = String::new();
    let mut level = 1;

    fn print_tree(output: &mut String, level: &mut usize, e: &(dyn error::Error + 'static)) {
        let mut print = |e: &(dyn error::Error + 'static)| {
            use std::fmt::Write;
            writeln!(output, "{}{}", " ".repeat(*level * 2), e).unwrap();

            if let Some(e) = e.source() {
                *level += 1;
                print_tree(output, level, e);
                *level -= 1;
            }
        };
        if let Some(multi) = e.downcast_ref::<wgc::error::MultiError>() {
            for e in multi.errors() {
                print(e);
            }
        } else {
            print(e);
        }
    }

    print_tree(&mut output, &mut level, err);

    format!("Validation Error\n\nCaused by:\n{}", output)
}

fn handle_error_fatal(
    cause: impl error::Error + Send + Sync + 'static,
    operation: &'static str,
) -> ! {
    panic!("Error in {operation}: {f}", f = format_error(&cause));
}

/// Report an error that wgpu-core returned to us (rather than raising itself)
/// into the owning device's error scopes / uncaptured-error handler.
fn handle_error(
    device: &wgc::device::Device,
    source: impl wgt::error::WebGpuError + Send + Sync + 'static,
    label: Label<'_>,
    fn_ident: &'static str,
) {
    device.handle_error(source, label.as_deref(), fn_ident);
}

// webgpu.h functions

#[no_mangle]
pub unsafe extern "C" fn wgpuCreateInstance(
    descriptor: Option<&native::WGPUInstanceDescriptor>,
) -> native::WGPUInstance {
    let instance_desc = match descriptor {
        Some(descriptor) => {
            // Timed WaitAny is expressed ONLY via instance limits now
            if !descriptor.requiredLimits.is_null()
                && (*descriptor.requiredLimits).timedWaitAnyMaxCount > 0
            {
                panic!("Unsupported timed WaitAny features specified");
            }

            follow_chain!(map_instance_descriptor(
                (descriptor),
                WGPUSType_InstanceExtras => native::WGPUInstanceExtras
            ))
        }
        None => wgt::InstanceDescriptor::new_without_display_handle(),
    };

    Arc::into_raw(Arc::new(WGPUInstanceImpl {
        context: Context::new("wgpu", instance_desc, None),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuGetInstanceLimits(
    limits: Option<&mut native::WGPUInstanceLimits>,
) -> native::WGPUStatus {
    let limits = limits.expect("invalid return pointer \"limits\"");

    // Timed WaitAny is expressed only via limits; unsupported => max count = 0
    limits.timedWaitAnyMaxCount = 0;

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuGetInstanceFeatures(
    _features: Option<&mut native::WGPUSupportedInstanceFeatures>,
) {
    unimplemented!("wgpuGetInstanceFeatures is not implemented");
}

#[no_mangle]
pub unsafe extern "C" fn wgpuHasInstanceFeature(
    _feature_name: native::WGPUInstanceFeatureName,
) -> native::WGPUBool {
    unimplemented!("wgpuHasInstanceFeature is not implemented");
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSupportedInstanceFeaturesFreeMembers(
    _supported_features: native::WGPUSupportedInstanceFeatures,
) {
    unimplemented!("wgpuSupportedInstanceFeaturesFreeMembers is not implemented");
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferReadMappedRange(
    _buffer: native::WGPUBuffer,
    _offset: usize,
    _data: *mut c_void,
    _size: usize,
) -> native::WGPUStatus {
    unimplemented!("wgpuBufferReadMappedRange is not implemented");
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferWriteMappedRange(
    _buffer: native::WGPUBuffer,
    _offset: usize,
    _data: *const c_void,
    _size: usize,
) -> native::WGPUStatus {
    unimplemented!("wgpuBufferWriteMappedRange is not implemented");
}

// Adapter methods

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetFeatures(
    adapter: native::WGPUAdapter,
    features: Option<&mut native::WGPUSupportedFeatures>,
) -> native::WGPUStatus {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let adapter_features = adapter.raw.features();
    let features = features.expect("invalid return pointer \"features\"");

    return_features(features, adapter_features);

    native::WGPUStatus_Success
}

fn return_features(native: &mut native::WGPUSupportedFeatures, features: wgt::Features) {
    let temp = conv::features_to_native(features);
    let mut temp = temp.into_boxed_slice();

    native.featureCount = temp.len();
    native.features = temp.as_mut_ptr();

    mem::forget(temp);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetLimits(
    adapter: native::WGPUAdapter,
    limits: Option<&mut native::WGPULimits>,
) -> native::WGPUBool {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let limits = limits.expect("invalid return pointer \"limits\"");

    let wgt_limits = adapter.raw.limits();
    conv::write_limits_struct(wgt_limits, limits);

    true as native::WGPUBool // indicates that we can fill WGPUChainedStructOut
}

unsafe fn adapter_info_extras_mut(
    info: &mut native::WGPUAdapterInfo,
) -> Option<&mut native::WGPUAdapterInfoExtras> {
    let mut chain = info.nextInChain;
    while !chain.is_null() {
        if (*chain).sType == native::WGPUSType_AdapterInfoExtras {
            return Some(&mut *chain.cast::<native::WGPUAdapterInfoExtras>());
        }
        chain = (*chain).next;
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetInfo(
    adapter: native::WGPUAdapter,
    info: Option<&mut native::WGPUAdapterInfo>,
) -> native::WGPUStatus {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let info = info.expect("invalid return pointer \"info\"");

    let result = adapter.raw.get_info();

    info.vendor = utils::str_into_owned_string_view(&result.driver);
    info.architecture = EMPTY_STRING; // no source in wgpu-types
    info.device = utils::str_into_owned_string_view(&result.name);
    info.description = utils::str_into_owned_string_view(&result.driver_info);
    info.backendType = map_backend_type(result.backend);
    info.adapterType = map_adapter_type(result.device_type);
    info.vendorID = result.vendor;
    info.deviceID = result.device;
    info.subgroupMaxSize = result.subgroup_max_size;
    info.subgroupMinSize = result.subgroup_min_size;

    if let Some(extras) = adapter_info_extras_mut(info) {
        extras.transientSavesMemory = conv::optional_bool_to_native(result.transient_saves_memory);
        extras.devicePciBusId = utils::str_into_owned_string_view(&result.device_pci_bus_id);
    }

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterHasFeature(
    adapter: native::WGPUAdapter,
    feature: native::WGPUFeatureName,
) -> native::WGPUBool {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let adapter_features = adapter.raw.features();

    let feature = match conv::map_feature(feature) {
        Some(feature) => feature,
        None => return false as native::WGPUBool,
    };

    adapter_features.contains(feature) as native::WGPUBool
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterInfoFreeMembers(mut adapter_info: native::WGPUAdapterInfo) {
    utils::drop_string_view(adapter_info.vendor);
    utils::drop_string_view(adapter_info.architecture);
    utils::drop_string_view(adapter_info.device);
    utils::drop_string_view(adapter_info.description);

    if let Some(extras) = adapter_info_extras_mut(&mut adapter_info) {
        utils::drop_string_view(extras.devicePciBusId);
        extras.devicePciBusId = EMPTY_STRING;
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterRequestDevice(
    adapter: native::WGPUAdapter,
    descriptor: Option<&native::WGPUDeviceDescriptor>,
    callback_info: native::WGPURequestDeviceCallbackInfo,
) -> native::WGPUFuture {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let callback = callback_info.callback.expect("invalid callback");

    let adapter_limits = adapter.raw.limits();
    let base_limits = get_base_device_limits_from_adapter_limits(&adapter_limits);

    let (desc, device_lost_handler, error_callback) = match descriptor {
        Some(descriptor) => {
            let (desc, error_callback) = follow_chain!(
                map_device_descriptor((descriptor, base_limits),
                WGPUSType_DeviceExtras => native::WGPUDeviceExtras,
                WGPUSType_DeviceDescriptorExtras => native::WGPUDeviceDescriptorExtras)
            );
            let device_lost_handler = DeviceLostCallback {
                callback: descriptor.deviceLostCallbackInfo.callback,
                userdata: new_userdata!(descriptor.deviceLostCallbackInfo),
            };
            (desc, device_lost_handler, error_callback)
        }
        None => (
            wgt::DeviceDescriptor {
                required_limits: base_limits,
                ..Default::default()
            },
            DEFAULT_DEVICE_LOST_HANDLER,
            None,
        ),
    };

    let result = adapter.raw.request_device(&desc);
    match result {
        Ok((raw, queue)) => {
            let device_impl = Arc::new(WGPUDeviceImpl { raw, queue });
            install_device_callbacks(
                &device_impl,
                error_callback.unwrap_or(DEFAULT_UNCAPTURED_ERROR_HANDLER),
                device_lost_handler,
            );
            let device = Arc::into_raw(device_impl);

            callback(
                native::WGPURequestDeviceStatus_Success,
                device,
                EMPTY_STRING,
                callback_info.userdata1,
                callback_info.userdata2,
            );
        }
        Err(err) => {
            let message = format_error(&err);
            callback(
                native::WGPURequestDeviceStatus_Error,
                std::ptr::null_mut(),
                str_into_string_view(&message),
                callback_info.userdata1,
                callback_info.userdata2,
            );
        }
    };

    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetTextureFormatCapabilities(
    adapter: native::WGPUAdapter,
    format: native::WGPUTextureFormat,
    capabilities: Option<&mut native::WGPUNativeTextureFormatCapabilities>,
) -> native::WGPUStatus {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let capabilities = capabilities.expect("invalid capabilities pointer");

    let wgt_format = match conv::map_texture_format(format) {
        Some(f) => f,
        None => return native::WGPUStatus_Error,
    };
    let feats = adapter.raw.get_texture_format_features(wgt_format);

    capabilities.allowedUsages = conv::to_native_texture_usage_flags(feats.allowed_usages);
    capabilities.allowedWgpuUsages = conv::to_native_wgpu_texture_usage(feats.allowed_usages);
    capabilities.flags = feats.flags.bits() as native::WGPUNativeTextureFormatFeatureFlags;

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterAddRef(adapter: native::WGPUAdapter) {
    assert!(!adapter.is_null(), "invalid adapter");
    Arc::increment_strong_count(adapter);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterRelease(adapter: native::WGPUAdapter) {
    assert!(!adapter.is_null(), "invalid adapter");
    Arc::decrement_strong_count(adapter);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterIsSurfaceSupported(
    adapter: native::WGPUAdapter,
    surface: native::WGPUSurface,
) -> native::WGPUBool {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let surface = surface.as_ref().expect("invalid surface");
    adapter.raw.is_surface_supported(&surface.raw) as native::WGPUBool
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetPresentationTimestamp(
    adapter: native::WGPUAdapter,
) -> native::WGPUPresentationTimestamp {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let ts = adapter.raw.get_presentation_timestamp();
    conv::map_presentation_timestamp(ts)
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetDownlevelCapabilities(
    adapter: native::WGPUAdapter,
) -> native::WGPUDownlevelCapabilities {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let caps = adapter.raw.downlevel_capabilities();
    conv::map_downlevel_capabilities(&caps)
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAdapterGetCooperativeMatrixProperties(
    adapter: native::WGPUAdapter,
    properties_out: *mut native::WGPUCooperativeMatrixProperties,
    properties_capacity: usize,
) -> usize {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let props = adapter.raw.cooperative_matrix_properties();
    let count = props.len();
    if !properties_out.is_null() && properties_capacity > 0 {
        let fill = properties_capacity.min(count);
        let out_slice = unsafe { std::slice::from_raw_parts_mut(properties_out, fill) };
        for (dst, src) in out_slice.iter_mut().zip(props.iter()) {
            *dst = native::WGPUCooperativeMatrixProperties {
                mSize: src.m_size,
                nSize: src.n_size,
                kSize: src.k_size,
                abType: map_cooperative_scalar_type(src.ab_type),
                crType: map_cooperative_scalar_type(src.cr_type),
                saturatingAccumulation: src.saturating_accumulation as native::WGPUBool,
            };
        }
    }
    count
}

// BindGroup methods

#[no_mangle]
pub unsafe extern "C" fn wgpuBindGroupAddRef(bind_group: native::WGPUBindGroup) {
    assert!(!bind_group.is_null(), "invalid bind group");
    Arc::increment_strong_count(bind_group);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuBindGroupRelease(bind_group: native::WGPUBindGroup) {
    assert!(!bind_group.is_null(), "invalid bind group");
    Arc::decrement_strong_count(bind_group);
}

// BindGroupLayout methods

#[no_mangle]
pub unsafe extern "C" fn wgpuBindGroupLayoutAddRef(bind_group_layout: native::WGPUBindGroupLayout) {
    assert!(!bind_group_layout.is_null(), "invalid bind group layout");
    Arc::increment_strong_count(bind_group_layout);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuBindGroupLayoutRelease(
    bind_group_layout: native::WGPUBindGroupLayout,
) {
    assert!(!bind_group_layout.is_null(), "invalid bind group layout");
    Arc::decrement_strong_count(bind_group_layout);
}

// Buffer methods

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferDestroy(buffer: native::WGPUBuffer) {
    let buffer = buffer.as_ref().expect("invalid buffer");
    // Per spec, no error to report. Even calling destroy multiple times is valid.
    buffer.raw.destroy();
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuBufferGetConstMappedRange(
    buffer: native::WGPUBuffer,
    offset: usize,
    size: usize,
) -> *const u8 {
    let buffer = buffer.as_ref().expect("invalid buffer");

    let buf = match buffer.raw.get_mapped_range(
        offset as wgt::BufferAddress,
        match size {
            conv::WGPU_WHOLE_MAP_SIZE => None,
            _ => Some(size as u64),
        },
    ) {
        // The `BufferMapping` guard only holds a read lock on the buffer's map
        // state, which would block `unmap`/`destroy` while alive. The pointer
        // stays valid until the buffer is unmapped, so release the guard here.
        Ok(mapping) => mapping.ptr(),
        Err(err) => handle_error_fatal(err, "wgpuBufferGetConstMappedRange"),
    };

    buf.as_ptr()
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuBufferGetMappedRange(
    buffer: native::WGPUBuffer,
    offset: usize,
    size: usize,
) -> *mut u8 {
    let buffer = buffer.as_ref().expect("invalid buffer");

    let buf = match buffer.raw.get_mapped_range(
        offset as wgt::BufferAddress,
        match size {
            conv::WGPU_WHOLE_MAP_SIZE => None,
            _ => Some(size as u64),
        },
    ) {
        // The `BufferMapping` guard only holds a read lock on the buffer's map
        // state, which would block `unmap`/`destroy` while alive. The pointer
        // stays valid until the buffer is unmapped, so release the guard here.
        Ok(mapping) => mapping.ptr(),
        Err(err) => handle_error_fatal(err, "wgpuBufferGetMappedRange"),
    };

    buf.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferGetSize(buffer: native::WGPUBuffer) -> u64 {
    let buffer = buffer.as_ref().expect("invalid buffer");
    buffer.data.size
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferGetUsage(buffer: native::WGPUBuffer) -> native::WGPUBufferUsage {
    let buffer = buffer.as_ref().expect("invalid buffer");
    buffer.data.usage
}

// WGPUBufferMapState is u32 on Linux/macOS but i32 on Windows (MSVC bindgen generates signed
// enums). These helpers centralise the cross-platform casts so call sites stay clean.
#[allow(clippy::unnecessary_cast)]
#[no_mangle]
pub unsafe extern "C" fn wgpuBufferMapAsync(
    buffer: native::WGPUBuffer,
    mode: native::WGPUMapMode,
    offset: usize,
    size: usize,
    callback_info: native::WGPUBufferMapCallbackInfo,
) -> native::WGPUFuture {
    let buffer = buffer.as_ref().expect("invalid buffer");
    let map_state = Arc::clone(&buffer.map_state);
    let callback = callback_info.callback.expect("invalid callback");
    let userdata = new_userdata!(callback_info);

    map_state.store(
        map_state_to_u32(native::WGPUBufferMapState_Pending),
        atomic::Ordering::SeqCst,
    );
    let map_state_cb = Arc::clone(&map_state);

    let host = match mode as native::WGPUMapMode {
        native::WGPUMapMode_Write => wgt::MapMode::Write,
        native::WGPUMapMode_Read => wgt::MapMode::Read,
        _ => panic!("invalid map mode"),
    };
    let callback: resource::BufferMapCallback =
        Box::new(move |result: resource::BufferAccessResult| {
            let (status, message) = match result {
                Ok(_) => {
                    map_state_cb.store(
                        map_state_to_u32(native::WGPUBufferMapState_Mapped),
                        atomic::Ordering::SeqCst,
                    );
                    (native::WGPUMapAsyncStatus_Success, String::default())
                }
                Err(cause) => {
                    map_state_cb.store(
                        map_state_to_u32(native::WGPUBufferMapState_Unmapped),
                        atomic::Ordering::SeqCst,
                    );
                    let code = match cause {
                        resource::BufferAccessError::MapAborted => {
                            native::WGPUMapAsyncStatus_Aborted
                        }
                        _ => native::WGPUMapAsyncStatus_Error,
                    };

                    (code, format_error(&cause))
                }
            };

            callback(
                status,
                str_into_string_view(&message),
                userdata.get_1(),
                userdata.get_2(),
            );
        });

    // On failure wgpu-core reports the error to the device and invokes the
    // callback with it, which resets `map_state` to unmapped.
    buffer.raw.map_async(
        host,
        offset as wgt::BufferAddress,
        match size {
            conv::WGPU_WHOLE_MAP_SIZE => None,
            _ => Some(size as wgt::BufferAddress),
        },
        Some(callback),
    );

    // TODO: Properly handle futures.
    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferUnmap(buffer: native::WGPUBuffer) {
    let buffer = buffer.as_ref().expect("invalid buffer");

    buffer.raw.unmap();
    buffer.map_state.store(
        map_state_to_u32(native::WGPUBufferMapState_Unmapped),
        atomic::Ordering::SeqCst,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferAddRef(buffer: native::WGPUBuffer) {
    assert!(!buffer.is_null(), "invalid buffer");
    Arc::increment_strong_count(buffer);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuBufferRelease(buffer: native::WGPUBuffer) {
    assert!(!buffer.is_null(), "invalid buffer");
    Arc::decrement_strong_count(buffer);
}

// CommandBuffer methods

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandBufferAddRef(command_buffer: native::WGPUCommandBuffer) {
    assert!(!command_buffer.is_null(), "invalid command buffer");
    Arc::increment_strong_count(command_buffer);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuCommandBufferRelease(command_buffer: native::WGPUCommandBuffer) {
    assert!(!command_buffer.is_null(), "invalid command buffer");
    Arc::decrement_strong_count(command_buffer);
}

// CommandEncoder methods

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderBeginComputePass(
    command_encoder: native::WGPUCommandEncoder,
    descriptor: Option<&native::WGPUComputePassDescriptor>,
) -> native::WGPUComputePassEncoder {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    let timestamp_writes = descriptor.and_then(|descriptor| {
        descriptor.timestampWrites.as_ref().map(|timestamp_write| {
            wgc::command::PassTimestampWrites {
                query_set: timestamp_write
                    .querySet
                    .as_ref()
                    .expect("invalid query set in timestamp writes")
                    .raw
                    .clone(),
                beginning_of_pass_write_index: map_query_set_index(
                    timestamp_write.beginningOfPassWriteIndex,
                ),
                end_of_pass_write_index: map_query_set_index(timestamp_write.endOfPassWriteIndex),
            }
        })
    });

    let desc = match descriptor {
        Some(descriptor) => wgc::command::ComputePassDescriptor {
            label: string_view_into_label(descriptor.label),
            timestamp_writes,
        },
        None => wgc::command::ComputePassDescriptor {
            label: Label::default(),
            timestamp_writes,
        },
    };

    let pass = command_encoder.raw.begin_compute_pass(&desc);
    Arc::into_raw(Arc::new(WGPUComputePassEncoderImpl {
        encoder: Box::into_raw(Box::new(pass)),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderBeginRenderPass(
    command_encoder: native::WGPUCommandEncoder,
    descriptor: Option<&native::WGPURenderPassDescriptor>,
) -> native::WGPURenderPassEncoder {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let descriptor = descriptor.expect("invalid descriptor");

    let depth_stencil_attachment = descriptor.depthStencilAttachment.as_ref().map(|desc| {
        wgc::command::RenderPassDepthStencilAttachment {
            view: desc
                .view
                .as_ref()
                .expect("invalid texture view for depth stencil attachment")
                .raw
                .clone(),
            depth: wgc::command::PassChannel {
                load_op: conv::map_load_op(desc.depthLoadOp, Some(desc.depthClearValue)),
                store_op: conv::map_store_op(desc.depthStoreOp),
                read_only: desc.depthReadOnly != 0,
            },
            stencil: wgc::command::PassChannel {
                load_op: conv::map_load_op(desc.stencilLoadOp, Some(desc.stencilClearValue)),
                store_op: conv::map_store_op(desc.stencilStoreOp),
                read_only: desc.stencilReadOnly != 0,
            },
        }
    });

    let timestamp_writes = descriptor.timestampWrites.as_ref().map(|timestamp_write| {
        wgc::command::PassTimestampWrites {
            query_set: timestamp_write
                .querySet
                .as_ref()
                .expect("invalid query set in timestamp writes")
                .raw
                .clone(),
            beginning_of_pass_write_index: map_query_set_index(
                timestamp_write.beginningOfPassWriteIndex,
            ),
            end_of_pass_write_index: map_query_set_index(timestamp_write.endOfPassWriteIndex),
        }
    });

    let desc = wgc::command::ResolvedRenderPassDescriptor {
        label: string_view_into_label(descriptor.label),
        color_attachments: Cow::Owned(
            make_slice(descriptor.colorAttachments, descriptor.colorAttachmentCount)
                .iter()
                .map(|color_attachment| {
                    if color_attachment.depthSlice != native::WGPU_DEPTH_SLICE_UNDEFINED {
                        log::warn!("Depth slice on color attachments is not implemented");
                    }

                    color_attachment.view.as_ref().map(|view| {
                        wgc::command::RenderPassColorAttachment {
                            view: view.raw.clone(),
                            resolve_target: color_attachment
                                .resolveTarget
                                .as_ref()
                                .map(|v| v.raw.clone()),
                            load_op: conv::map_load_op(
                                color_attachment.loadOp,
                                conv::map_color(&color_attachment.clearValue),
                            )
                            .expect("invalid load op for render pass color attachment"),
                            store_op: conv::map_store_op(color_attachment.storeOp)
                                .expect("invalid store op for render pass color attachment"),
                            depth_slice: (color_attachment.depthSlice
                                != native::WGPU_DEPTH_SLICE_UNDEFINED)
                                .then_some(color_attachment.depthSlice),
                        }
                    })
                })
                .collect(),
        ),
        depth_stencil_attachment,
        timestamp_writes,
        occlusion_query_set: descriptor.occlusionQuerySet.as_ref().map(|v| v.raw.clone()),
        multiview_mask: {
            let mut mask = None;
            let mut chain = descriptor.nextInChain;
            while let Some(next) = unsafe { chain.as_ref() } {
                if next.sType == native::WGPUSType_RenderPassDescriptorExtras {
                    let extras = unsafe {
                        &*(next as *const _ as *const native::WGPURenderPassDescriptorExtras)
                    };
                    mask = NonZeroU32::new(extras.multiviewMask);
                }
                chain = next.next;
            }
            mask
        },
    };

    let pass = command_encoder.raw.begin_render_pass(desc);
    Arc::into_raw(Arc::new(WGPURenderPassEncoderImpl {
        encoder: Box::into_raw(Box::new(pass)),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderClearBuffer(
    command_encoder: native::WGPUCommandEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    size: u64,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let buffer = buffer.as_ref().expect("invalid buffer");

    command_encoder.raw.clear_buffer(
        buffer.raw.clone(),
        offset,
        match size {
            conv::WGPU_WHOLE_SIZE => None,
            _ => Some(size),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderClearTexture(
    command_encoder: native::WGPUCommandEncoder,
    texture: native::WGPUTexture,
    range: Option<&native::WGPUImageSubresourceRange>,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let texture = texture.as_ref().expect("invalid texture");

    let subresource_range = match range {
        Some(range) => wgt::ImageSubresourceRange {
            aspect: conv::map_texture_aspect(range.aspect).unwrap_or(wgt::TextureAspect::All),
            base_mip_level: range.baseMipLevel,
            mip_level_count: match range.mipLevelCount {
                0 => panic!("invalid mipLevelCount"),
                native::WGPU_MIP_LEVEL_COUNT_UNDEFINED => None,
                _ => Some(range.mipLevelCount),
            },
            base_array_layer: range.baseArrayLayer,
            array_layer_count: match range.arrayLayerCount {
                0 => panic!("invalid arrayLayerCount"),
                native::WGPU_ARRAY_LAYER_COUNT_UNDEFINED => None,
                _ => Some(range.arrayLayerCount),
            },
        },
        None => wgt::ImageSubresourceRange::default(),
    };

    command_encoder
        .raw
        .clear_texture(texture.raw.clone(), &subresource_range);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderCopyBufferToBuffer(
    command_encoder: native::WGPUCommandEncoder,
    source: native::WGPUBuffer,
    source_offset: u64,
    destination: native::WGPUBuffer,
    destination_offset: u64,
    size: u64,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let source = source.as_ref().expect("invalid source");
    let destination = destination.as_ref().expect("invalid destination");

    command_encoder.raw.copy_buffer_to_buffer(
        source.raw.clone(),
        source_offset,
        destination.raw.clone(),
        destination_offset,
        Some(size),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderCopyBufferToTexture(
    command_encoder: native::WGPUCommandEncoder,
    source: Option<&native::WGPUTexelCopyBufferInfo>,
    destination: Option<&native::WGPUTexelCopyTextureInfo>,
    copy_size: Option<&native::WGPUExtent3D>,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder.raw.copy_buffer_to_texture(
        &conv::map_image_copy_buffer(source.expect("invalid source")),
        &conv::map_image_copy_texture(destination.expect("invalid destination")),
        &conv::map_extent3d(copy_size.expect("invalid copy size")),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderCopyTextureToBuffer(
    command_encoder: native::WGPUCommandEncoder,
    source: Option<&native::WGPUTexelCopyTextureInfo>,
    destination: Option<&native::WGPUTexelCopyBufferInfo>,
    copy_size: Option<&native::WGPUExtent3D>,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder.raw.copy_texture_to_buffer(
        &conv::map_image_copy_texture(source.expect("invalid source")),
        &conv::map_image_copy_buffer(destination.expect("invalid destination")),
        &conv::map_extent3d(copy_size.expect("invalid copy size")),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderCopyTextureToTexture(
    command_encoder: native::WGPUCommandEncoder,
    source: Option<&native::WGPUTexelCopyTextureInfo>,
    destination: Option<&native::WGPUTexelCopyTextureInfo>,
    copy_size: Option<&native::WGPUExtent3D>,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder.raw.copy_texture_to_texture(
        &conv::map_image_copy_texture(source.expect("invalid source")),
        &conv::map_image_copy_texture(destination.expect("invalid destination")),
        &conv::map_extent3d(copy_size.expect("invalid copy size")),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderFinish(
    command_encoder: native::WGPUCommandEncoder,
    descriptor: Option<&native::WGPUCommandBufferDescriptor>,
) -> native::WGPUCommandBuffer {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    let desc = match descriptor {
        Some(descriptor) => wgt::CommandBufferDescriptor {
            label: string_view_into_label(descriptor.label),
        },
        None => wgt::CommandBufferDescriptor::default(),
    };

    let raw = command_encoder.raw.finish(&desc);

    Arc::into_raw(Arc::new(WGPUCommandBufferImpl { raw }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderInsertDebugMarker(
    command_encoder: native::WGPUCommandEncoder,
    marker_label: native::WGPUStringView,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder
        .raw
        .insert_debug_marker(string_view_into_str(marker_label).unwrap_or(""));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderPopDebugGroup(
    command_encoder: native::WGPUCommandEncoder,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder.raw.pop_debug_group();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderPushDebugGroup(
    command_encoder: native::WGPUCommandEncoder,
    group_label: native::WGPUStringView,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");

    command_encoder
        .raw
        .push_debug_group(string_view_into_str(group_label).unwrap_or(""));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderResolveQuerySet(
    command_encoder: native::WGPUCommandEncoder,
    query_set: native::WGPUQuerySet,
    first_query: u32,
    query_count: u32,
    destination: native::WGPUBuffer,
    destination_offset: u64,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let query_set = query_set.as_ref().expect("invalid query set");
    let destination = destination.as_ref().expect("invalid destination");

    command_encoder.raw.resolve_query_set(
        query_set.raw.clone(),
        first_query,
        query_count,
        destination.raw.clone(),
        destination_offset,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderWriteTimestamp(
    command_encoder: native::WGPUCommandEncoder,
    query_set: native::WGPUQuerySet,
    query_index: u32,
) {
    let command_encoder = command_encoder.as_ref().expect("invalid command encoder");
    let query_set = query_set.as_ref().expect("invalid query set");

    command_encoder
        .raw
        .write_timestamp(query_set.raw.clone(), query_index);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderAddRef(command_encoder: native::WGPUCommandEncoder) {
    assert!(!command_encoder.is_null(), "invalid command encoder");
    Arc::increment_strong_count(command_encoder);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderRelease(command_encoder: native::WGPUCommandEncoder) {
    assert!(!command_encoder.is_null(), "invalid command encoder");
    Arc::decrement_strong_count(command_encoder);
}

// ComputePassEncoder methods

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderDispatchWorkgroups(
    pass: native::WGPUComputePassEncoder,
    workgroup_count_x: u32,
    workgroup_count_y: u32,
    workgroup_count_z: u32,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.dispatch_workgroups(workgroup_count_x, workgroup_count_y, workgroup_count_z);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderDispatchWorkgroupsIndirect(
    pass: native::WGPUComputePassEncoder,
    indirect_buffer: native::WGPUBuffer,
    indirect_offset: u64,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let indirect_buffer = indirect_buffer
        .as_ref()
        .expect("invalid indirect buffer")
        .raw
        .clone();

    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.dispatch_workgroups_indirect(indirect_buffer, indirect_offset);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderEnd(pass: native::WGPUComputePassEncoder) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.end();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderInsertDebugMarker(
    pass: native::WGPUComputePassEncoder,
    marker_label: native::WGPUStringView,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.insert_debug_marker(string_view_into_str(marker_label).unwrap_or(""), 0);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderPopDebugGroup(pass: native::WGPUComputePassEncoder) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.pop_debug_group();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderPushDebugGroup(
    pass: native::WGPUComputePassEncoder,
    group_label: native::WGPUStringView,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.push_debug_group(string_view_into_str(group_label).unwrap_or(""), 0);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderSetBindGroup(
    pass: native::WGPUComputePassEncoder,
    group_index: u32,
    bind_group: native::WGPUBindGroup,
    dynamic_offset_count: usize,
    dynamic_offsets: *const u32,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let bind_group = bind_group.as_ref().map(|bg| bg.raw.clone());
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_bind_group(
        group_index,
        bind_group,
        make_slice(dynamic_offsets, dynamic_offset_count),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderSetPipeline(
    pass: native::WGPUComputePassEncoder,
    compute_pipeline: native::WGPUComputePipeline,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let compute_pipeline = compute_pipeline
        .as_ref()
        .expect("invalid compute pipeline")
        .raw
        .clone();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_pipeline(compute_pipeline);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderAddRef(
    compute_pass_encoder: native::WGPUComputePassEncoder,
) {
    assert!(
        !compute_pass_encoder.is_null(),
        "invalid command pass encoder"
    );
    Arc::increment_strong_count(compute_pass_encoder);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderRelease(
    compute_pass_encoder: native::WGPUComputePassEncoder,
) {
    assert!(
        !compute_pass_encoder.is_null(),
        "invalid command pass encoder"
    );
    Arc::decrement_strong_count(compute_pass_encoder);
}

// ComputePipeline methods

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePipelineGetBindGroupLayout(
    pipeline: native::WGPUComputePipeline,
    group_index: u32,
) -> native::WGPUBindGroupLayout {
    let pipeline = pipeline.as_ref().expect("invalid pipeline");

    let bind_group_layout = pipeline.raw.get_bind_group_layout(group_index);

    Arc::into_raw(Arc::new(WGPUBindGroupLayoutImpl {
        raw: bind_group_layout,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePipelineAddRef(compute_pipeline: native::WGPUComputePipeline) {
    assert!(!compute_pipeline.is_null(), "invalid command pipeline");
    Arc::increment_strong_count(compute_pipeline);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuComputePipelineRelease(compute_pipeline: native::WGPUComputePipeline) {
    assert!(!compute_pipeline.is_null(), "invalid command pipeline");
    Arc::decrement_strong_count(compute_pipeline);
}

// Device methods

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateBindGroup(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBindGroupDescriptor>,
) -> native::WGPUBindGroup {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");
    let bind_group_layout = descriptor
        .layout
        .as_ref()
        .expect("invalid bind group layout for bind group descriptor")
        .raw
        .clone();

    let entries = make_slice(descriptor.entries, descriptor.entryCount)
        .iter()
        .map(|entry| {
            follow_chain!(map_bind_group_entry((entry),
                WGPUSType_BindGroupEntryExtras => native::WGPUBindGroupEntryExtras,
                WGPUSType_ExternalTextureBindingEntry => native::WGPUExternalTextureBindingEntry)
            )
        })
        .collect::<Vec<_>>();

    let desc = wgc::binding_model::BindGroupDescriptor {
        label: string_view_into_label(descriptor.label),
        layout: bind_group_layout,
        entries: Cow::Borrowed(&entries),
    };
    let bind_group = device.raw.create_bind_group(&desc);

    Arc::into_raw(Arc::new(WGPUBindGroupImpl { raw: bind_group }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateBindGroupLayout(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBindGroupLayoutDescriptor>,
) -> native::WGPUBindGroupLayout {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let entries = make_slice(descriptor.entries, descriptor.entryCount)
        .iter()
        .map(|entry| {
            follow_chain!(map_bind_group_layout_entry((entry),
                WGPUSType_BindGroupLayoutEntryExtras => native::WGPUBindGroupLayoutEntryExtras,
                WGPUSType_AccelerationStructureBindingLayout => native::WGPUAccelerationStructureBindingLayout,
                WGPUSType_ExternalTextureBindingLayout => native::WGPUExternalTextureBindingLayout)
            )
        })
        .collect::<Vec<_>>();

    let desc = wgc::binding_model::BindGroupLayoutDescriptor {
        label: string_view_into_label(descriptor.label),
        entries: Cow::Borrowed(&entries),
    };
    let bind_group_layout = device.raw.create_bind_group_layout(&desc);

    Arc::into_raw(Arc::new(WGPUBindGroupLayoutImpl {
        raw: bind_group_layout,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateBuffer(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBufferDescriptor>,
) -> native::WGPUBuffer {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let desc = wgt::BufferDescriptor {
        label: string_view_into_label(descriptor.label),
        size: descriptor.size,
        usage: follow_chain!(map_buffer_usage((descriptor),
            WGPUSType_WgpuBufferUsageExtras => native::WGPUWgpuBufferUsageExtras))
        .expect("invalid buffer usage"),
        mapped_at_creation: descriptor.mappedAtCreation != 0,
    };

    let buffer = device.raw.create_buffer(&desc);

    Arc::into_raw(Arc::new(WGPUBufferImpl {
        raw: buffer,
        data: BufferData {
            usage: descriptor.usage,
            size: descriptor.size,
        },
        map_state: Arc::new(atomic::AtomicU32::new(
            if descriptor.mappedAtCreation != 0 {
                map_state_to_u32(native::WGPUBufferMapState_Mapped)
            } else {
                map_state_to_u32(native::WGPUBufferMapState_Unmapped)
            },
        )),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateCommandEncoder(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUCommandEncoderDescriptor>,
) -> native::WGPUCommandEncoder {
    let device = device.as_ref().expect("invalid device");
    let desc = match descriptor {
        Some(descriptor) => wgt::CommandEncoderDescriptor {
            label: string_view_into_label(descriptor.label),
        },
        None => wgt::CommandEncoderDescriptor::default(),
    };
    let command_encoder = device.raw.create_command_encoder(&desc);

    Arc::into_raw(Arc::new(WGPUCommandEncoderImpl {
        raw: command_encoder,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateComputePipeline(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUComputePipelineDescriptor>,
) -> native::WGPUComputePipeline {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    unsafe fn get_compute_extras(
        _desc: &native::WGPUComputePipelineDescriptor,
        extras: Option<&native::WGPUComputePipelineDescriptorExtras>,
    ) -> (Option<Arc<wgc::pipeline::PipelineCache>>, bool) {
        (
            extras
                .and_then(|e| unsafe { e.cache.as_ref() })
                .map(|c| c.raw.clone()),
            extras.is_some_and(|e| e.zeroInitializeWorkgroupMemory != 0),
        )
    }
    let (compute_cache, zero_init_workgroup) = follow_chain!(get_compute_extras(
        (descriptor),
        WGPUSType_ComputePipelineDescriptorExtras => native::WGPUComputePipelineDescriptorExtras
    ));

    let desc = wgc::pipeline::ComputePipelineDescriptor {
        label: string_view_into_label(descriptor.label),
        layout: descriptor.layout.as_ref().map(|v| v.raw.clone()),
        stage: wgc::pipeline::ProgrammableStageDescriptor {
            module: descriptor
                .compute
                .module
                .as_ref()
                .expect("invalid fragment shader module for render pipeline descriptor")
                .raw
                .clone()
                .expect("invalid fragment shader module for render pipeline descriptor"),
            entry_point: string_view_into_label(descriptor.compute.entryPoint),
            constants: make_slice(
                descriptor.compute.constants,
                descriptor.compute.constantCount,
            )
            .iter()
            .map(|entry| {
                (
                    string_view_into_str(entry.key).unwrap_or("").to_string(),
                    entry.value,
                )
            })
            .collect(),
            zero_initialize_workgroup_memory: zero_init_workgroup,
        },
        cache: compute_cache,
    };

    // wgpu-core logs shader translation (internal) errors and reports the
    // failure to the device itself.
    let compute_pipeline = device.raw.create_compute_pipeline(desc);

    Arc::into_raw(Arc::new(WGPUComputePipelineImpl {
        raw: compute_pipeline,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreatePipelineLayout(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUPipelineLayoutDescriptor>,
) -> native::WGPUPipelineLayout {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let desc = map_pipeline_layout_descriptor(descriptor);
    let pipeline_layout = device.raw.create_pipeline_layout(&desc);

    Arc::into_raw(Arc::new(WGPUPipelineLayoutImpl {
        raw: pipeline_layout,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreatePipelineCache(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUPipelineCacheDescriptor>,
) -> native::WGPUPipelineCache {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let data = if descriptor.data.is_null() || descriptor.dataSize == 0 {
        None
    } else {
        Some(std::borrow::Cow::Borrowed(std::slice::from_raw_parts(
            descriptor.data,
            descriptor.dataSize,
        )))
    };

    let desc = wgc::pipeline::PipelineCacheDescriptor {
        label: string_view_into_label(descriptor.label),
        data,
        fallback: descriptor.fallback != 0,
    };

    let (pipeline_cache, error) = unsafe { device.raw.create_pipeline_cache(&desc) };
    if let Some(cause) = error {
        handle_error(
            &device.raw,
            cause,
            desc.label,
            "wgpuDeviceCreatePipelineCache",
        );
    }

    Arc::into_raw(Arc::new(WGPUPipelineCacheImpl {
        raw: pipeline_cache,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateQuerySet(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUQuerySetDescriptor>,
) -> native::WGPUQuerySet {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid query set descriptor");

    let desc = follow_chain!(
        map_query_set_descriptor(
            (descriptor),
            WGPUSType_QuerySetDescriptorExtras => native::WGPUQuerySetDescriptorExtras)
    );

    let query_set = device.raw.create_query_set(&desc);

    Arc::into_raw(Arc::new(WGPUQuerySetImpl {
        raw: query_set,
        data: QuerySetData {
            query_type: descriptor.type_,
            query_count: descriptor.count,
        },
    }))
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuDeviceCreateRenderBundleEncoder(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPURenderBundleEncoderDescriptor>,
) -> native::WGPURenderBundleEncoder {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let multiview = {
        let mut mv = None;
        let mut chain = descriptor.nextInChain;
        while let Some(next) = unsafe { chain.as_ref() } {
            if next.sType == native::WGPUSType_RenderBundleEncoderDescriptorExtras {
                let extras = unsafe {
                    &*(next as *const _ as *const native::WGPURenderBundleEncoderDescriptorExtras)
                };
                mv = NonZeroU32::new(extras.multiviewMask);
            }
            chain = next.next;
        }
        mv
    };
    let desc = wgc::command::RenderBundleEncoderDescriptor {
        label: string_view_into_label(descriptor.label),
        color_formats: make_slice(descriptor.colorFormats, descriptor.colorFormatCount)
            .iter()
            .map(|format| conv::map_texture_format(*format))
            .collect(),
        depth_stencil: conv::map_texture_format(descriptor.depthStencilFormat).map(|format| {
            wgt::RenderBundleDepthStencil {
                format,
                depth_read_only: descriptor.depthReadOnly != 0,
                stencil_read_only: descriptor.stencilReadOnly != 0,
            }
        }),
        sample_count: descriptor.sampleCount,
        multiview,
    };

    let encoder = device.raw.create_render_bundle_encoder(&desc);
    Arc::into_raw(Arc::new(WGPURenderBundleEncoderImpl {
        encoder: Box::into_raw(Box::new(Some(Box::into_raw(encoder)))),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateRenderPipeline(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPURenderPipelineDescriptor>,
) -> native::WGPURenderPipeline {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    unsafe fn get_render_extras(
        _desc: &native::WGPURenderPipelineDescriptor,
        extras: Option<&native::WGPURenderPipelineDescriptorExtras>,
    ) -> (
        Option<Arc<wgc::pipeline::PipelineCache>>,
        Option<NonZeroU32>,
        bool,
    ) {
        (
            extras
                .and_then(|e| unsafe { e.cache.as_ref() })
                .map(|c| c.raw.clone()),
            extras.and_then(|e| NonZeroU32::new(e.multiviewMask)),
            extras.is_some_and(|e| e.zeroInitializeWorkgroupMemory != 0),
        )
    }
    let (render_cache, multiview_mask, zero_init_workgroup) = follow_chain!(get_render_extras(
        (descriptor),
        WGPUSType_RenderPipelineDescriptorExtras => native::WGPURenderPipelineDescriptorExtras
    ));

    let desc = wgc::pipeline::RenderPipelineDescriptor {
        label: string_view_into_label(descriptor.label),
        layout: descriptor.layout.as_ref().map(|v| v.raw.clone()),
        vertex: wgc::pipeline::VertexState {
            stage: wgc::pipeline::ProgrammableStageDescriptor {
                module: descriptor
                    .vertex
                    .module
                    .as_ref()
                    .expect("invalid vertex shader module for vertex state")
                    .raw
                    .clone()
                    .expect("invalid vertex shader module for vertex state"),
                entry_point: string_view_into_label(descriptor.vertex.entryPoint),
                constants: make_slice(descriptor.vertex.constants, descriptor.vertex.constantCount)
                    .iter()
                    .map(|entry| {
                        (
                            string_view_into_str(entry.key).unwrap_or("").to_string(),
                            entry.value,
                        )
                    })
                    .collect(),
                zero_initialize_workgroup_memory: zero_init_workgroup,
            },
            buffers: Cow::Owned(
                make_slice(descriptor.vertex.buffers, descriptor.vertex.bufferCount)
                    .iter()
                    .map(|buffer| match buffer.stepMode {
                        native::WGPUVertexStepMode_Undefined if buffer.attributeCount == 0 => None,
                        _ => Some(wgc::pipeline::VertexBufferLayout {
                            array_stride: buffer.arrayStride,
                            step_mode: match buffer.stepMode {
                                native::WGPUVertexStepMode_Undefined => wgt::VertexStepMode::Vertex,
                                native::WGPUVertexStepMode_Vertex => wgt::VertexStepMode::Vertex,
                                native::WGPUVertexStepMode_Instance => {
                                    wgt::VertexStepMode::Instance
                                }
                                _ => panic!("invalid vertex step mode for vertex buffer layout"),
                            },
                            attributes: Cow::Owned(
                                make_slice(buffer.attributes, buffer.attributeCount)
                                    .iter()
                                    .map(|attribute| wgt::VertexAttribute {
                                        format: conv::map_vertex_format(attribute.format)
                                            .expect("invalid vertex format for vertex attribute"),
                                        offset: attribute.offset,
                                        shader_location: attribute.shaderLocation,
                                    })
                                    .collect(),
                            ),
                        }),
                    })
                    .collect(),
            ),
        },
        primitive: {
            follow_chain!(map_primitive_state((descriptor.primitive), WGPUSType_PrimitiveStateExtras => native::WGPUPrimitiveStateExtras))
        },
        depth_stencil: descriptor.depthStencil.as_ref().map(|desc| {
            let format = conv::map_texture_format(desc.format)
                .expect("invalid texture format for depth stencil state");

            // Validation per spec.
            if texture_format_has_depth(format) {
                if desc.depthWriteEnabled == native::WGPUOptionalBool_Undefined {
                    panic!("Depth write not specified for depth format")
                }
            } else if desc.depthWriteEnabled == native::WGPUOptionalBool_True {
                panic!("Depth write enabled for non-depth format")
            }

            wgt::DepthStencilState {
                format,
                depth_write_enabled: Some(desc.depthWriteEnabled == native::WGPUOptionalBool_True),
                // TODO: Is validation correct if we return always for undefined depth compare?
                depth_compare: Some(
                    conv::map_compare_function(desc.depthCompare)
                        .expect("invalid depth compare function for depth stencil state")
                        .unwrap_or(wgt::CompareFunction::Always),
                ),
                stencil: wgt::StencilState {
                    front: conv::map_stencil_face_state(desc.stencilFront, "front"),
                    back: conv::map_stencil_face_state(desc.stencilBack, "back"),
                    read_mask: desc.stencilReadMask,
                    write_mask: desc.stencilWriteMask,
                },
                bias: wgt::DepthBiasState {
                    constant: desc.depthBias,
                    slope_scale: desc.depthBiasSlopeScale,
                    clamp: desc.depthBiasClamp,
                },
            }
        }),
        multisample: wgt::MultisampleState {
            count: descriptor.multisample.count,
            mask: descriptor.multisample.mask as u64,
            alpha_to_coverage_enabled: descriptor.multisample.alphaToCoverageEnabled != 0,
        },
        fragment: descriptor
            .fragment
            .as_ref()
            .map(|fragment| wgc::pipeline::FragmentState {
                stage: wgc::pipeline::ProgrammableStageDescriptor {
                    module: fragment
                        .module
                        .as_ref()
                        .expect("invalid fragment shader module for render pipeline descriptor")
                        .raw
                        .clone()
                        .expect("invalid fragment shader module for render pipeline descriptor"),
                    entry_point: string_view_into_label(fragment.entryPoint),
                    constants: make_slice(fragment.constants, fragment.constantCount)
                        .iter()
                        .map(|entry| {
                            (
                                string_view_into_str(entry.key).unwrap_or("").to_string(),
                                entry.value,
                            )
                        })
                        .collect(),
                    zero_initialize_workgroup_memory: zero_init_workgroup,
                },
                targets: Cow::Owned(
                    make_slice(fragment.targets, fragment.targetCount)
                        .iter()
                        .map(|color_target| {
                            conv::map_texture_format(color_target.format).map(|format| {
                                wgt::ColorTargetState {
                                    format,
                                    blend: color_target.blend.as_ref().map(|blend| {
                                        wgt::BlendState {
                                            color: conv::map_blend_component(blend.color),
                                            alpha: conv::map_blend_component(blend.alpha),
                                        }
                                    }),
                                    write_mask: from_u64_bits(color_target.writeMask).unwrap(),
                                }
                            })
                        })
                        .collect(),
                ),
            }),
        multiview_mask,
        cache: render_cache,
    };

    // wgpu-core logs shader translation (internal) errors and reports the
    // failure to the device itself.
    let render_pipeline = device.raw.create_render_pipeline(desc.into());

    Arc::into_raw(Arc::new(WGPURenderPipelineImpl {
        raw: render_pipeline,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateMeshPipeline(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUMeshPipelineDescriptor>,
) -> native::WGPURenderPipeline {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    unsafe fn get_mesh_extras(
        _desc: &native::WGPUMeshPipelineDescriptor,
        extras: Option<&native::WGPUMeshPipelineDescriptorExtras>,
    ) -> (
        Option<Arc<wgc::pipeline::PipelineCache>>,
        Option<NonZeroU32>,
        bool,
    ) {
        (
            extras
                .and_then(|e| unsafe { e.cache.as_ref() })
                .map(|c| c.raw.clone()),
            extras.and_then(|e| NonZeroU32::new(e.multiviewMask)),
            extras.is_some_and(|e| e.zeroInitializeWorkgroupMemory != 0),
        )
    }
    let (mesh_cache, mesh_multiview, zero_init_workgroup) = follow_chain!(get_mesh_extras(
        (descriptor),
        WGPUSType_MeshPipelineDescriptorExtras => native::WGPUMeshPipelineDescriptorExtras
    ));

    fn map_stage(
        state_module: native::WGPUShaderModule,
        state_entry_point: native::WGPUStringView,
        state_constants: *const native::WGPUConstantEntry,
        state_constant_count: usize,
        zero_initialize_workgroup_memory: bool,
    ) -> wgc::pipeline::ProgrammableStageDescriptor<'static> {
        wgc::pipeline::ProgrammableStageDescriptor {
            module: unsafe { state_module.as_ref() }
                .expect("invalid shader module")
                .raw
                .clone()
                .expect("invalid shader module id"),
            entry_point: unsafe { string_view_into_label(state_entry_point) },
            constants: make_slice(state_constants, state_constant_count)
                .iter()
                .map(|entry| {
                    (
                        unsafe { string_view_into_str(entry.key) }
                            .unwrap_or("")
                            .to_string(),
                        entry.value,
                    )
                })
                .collect(),
            zero_initialize_workgroup_memory,
        }
    }

    let task = descriptor.task.as_ref().map(|t| wgc::pipeline::TaskState {
        stage: map_stage(
            t.module,
            t.entryPoint,
            t.constants,
            t.constantCount,
            zero_init_workgroup,
        ),
    });

    let mesh = wgc::pipeline::MeshState {
        stage: map_stage(
            descriptor.mesh.module,
            descriptor.mesh.entryPoint,
            descriptor.mesh.constants,
            descriptor.mesh.constantCount,
            zero_init_workgroup,
        ),
    };

    let desc = wgc::pipeline::MeshPipelineDescriptor {
        label: string_view_into_label(descriptor.label),
        layout: descriptor.layout.as_ref().map(|v| v.raw.clone()),
        task,
        mesh,
        primitive: {
            follow_chain!(map_primitive_state(
                (descriptor.primitive),
                WGPUSType_PrimitiveStateExtras => native::WGPUPrimitiveStateExtras
            ))
        },
        depth_stencil: descriptor.depthStencil.as_ref().map(|desc| {
            let format = conv::map_texture_format(desc.format)
                .expect("invalid texture format for depth stencil state");
            if texture_format_has_depth(format) {
                if desc.depthWriteEnabled == native::WGPUOptionalBool_Undefined {
                    panic!("Depth write not specified for depth format")
                }
            } else if desc.depthWriteEnabled == native::WGPUOptionalBool_True {
                panic!("Depth write enabled for non-depth format")
            }
            wgt::DepthStencilState {
                format,
                depth_write_enabled: Some(desc.depthWriteEnabled == native::WGPUOptionalBool_True),
                depth_compare: Some(
                    conv::map_compare_function(desc.depthCompare)
                        .expect("invalid depth compare function for depth stencil state")
                        .unwrap_or(wgt::CompareFunction::Always),
                ),
                stencil: wgt::StencilState {
                    front: conv::map_stencil_face_state(desc.stencilFront, "front"),
                    back: conv::map_stencil_face_state(desc.stencilBack, "back"),
                    read_mask: desc.stencilReadMask,
                    write_mask: desc.stencilWriteMask,
                },
                bias: wgt::DepthBiasState {
                    constant: desc.depthBias,
                    slope_scale: desc.depthBiasSlopeScale,
                    clamp: desc.depthBiasClamp,
                },
            }
        }),
        multisample: wgt::MultisampleState {
            count: descriptor.multisample.count,
            mask: descriptor.multisample.mask as u64,
            alpha_to_coverage_enabled: descriptor.multisample.alphaToCoverageEnabled != 0,
        },
        fragment: descriptor
            .fragment
            .as_ref()
            .map(|fragment| wgc::pipeline::FragmentState {
                stage: wgc::pipeline::ProgrammableStageDescriptor {
                    module: fragment
                        .module
                        .as_ref()
                        .expect("invalid fragment shader module")
                        .raw
                        .clone()
                        .expect("invalid fragment shader module id"),
                    entry_point: string_view_into_label(fragment.entryPoint),
                    constants: make_slice(fragment.constants, fragment.constantCount)
                        .iter()
                        .map(|entry| {
                            (
                                string_view_into_str(entry.key).unwrap_or("").to_string(),
                                entry.value,
                            )
                        })
                        .collect(),
                    zero_initialize_workgroup_memory: zero_init_workgroup,
                },
                targets: Cow::Owned(
                    make_slice(fragment.targets, fragment.targetCount)
                        .iter()
                        .map(|color_target| {
                            conv::map_texture_format(color_target.format).map(|format| {
                                wgt::ColorTargetState {
                                    format,
                                    blend: color_target.blend.as_ref().map(|blend| {
                                        wgt::BlendState {
                                            color: conv::map_blend_component(blend.color),
                                            alpha: conv::map_blend_component(blend.alpha),
                                        }
                                    }),
                                    write_mask: from_u64_bits(color_target.writeMask).unwrap(),
                                }
                            })
                        })
                        .collect(),
                ),
            }),
        multiview: mesh_multiview,
        cache: mesh_cache,
    };

    // Mesh pipelines go through the same wgpu-core entry point as render
    // pipelines; it logs shader translation (internal) errors and reports the
    // failure to the device itself.
    let render_pipeline = device.raw.create_render_pipeline(desc.into());

    Arc::into_raw(Arc::new(WGPURenderPipelineImpl {
        raw: render_pipeline,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateSampler(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUSamplerDescriptor>,
) -> native::WGPUSampler {
    let device = device.as_ref().expect("invalid device");

    let desc = match descriptor {
        Some(descriptor) => wgc::resource::SamplerDescriptor {
            label: string_view_into_label(descriptor.label),
            address_modes: [
                conv::map_address_mode(descriptor.addressModeU)
                    .unwrap_or(wgt::AddressMode::ClampToEdge),
                conv::map_address_mode(descriptor.addressModeV)
                    .unwrap_or(wgt::AddressMode::ClampToEdge),
                conv::map_address_mode(descriptor.addressModeW)
                    .unwrap_or(wgt::AddressMode::ClampToEdge),
            ],
            mag_filter: conv::map_filter_mode(descriptor.magFilter)
                .unwrap_or(wgt::FilterMode::Nearest),
            min_filter: conv::map_filter_mode(descriptor.minFilter)
                .unwrap_or(wgt::FilterMode::Nearest),
            mipmap_filter: conv::map_mipmap_filter_mode(descriptor.mipmapFilter)
                .unwrap_or(wgt::MipmapFilterMode::Nearest),
            lod_min_clamp: descriptor.lodMinClamp,
            lod_max_clamp: descriptor.lodMaxClamp,
            compare: conv::map_compare_function(descriptor.compare)
                .expect("Invalid compare function"),
            anisotropy_clamp: descriptor.maxAnisotropy,
            border_color: follow_chain!(map_sampler_border_color_extras((*descriptor), WGPUSType_SamplerDescriptorExtras => native::WGPUSamplerDescriptorExtras)),
        },
        // wgpu-core doesn't have Default implementation for SamplerDescriptor,
        // use defaults from spec.
        // ref: https://gpuweb.github.io/gpuweb/#GPUSamplerDescriptor
        None => wgc::resource::SamplerDescriptor {
            label: None,
            address_modes: [
                wgt::AddressMode::ClampToEdge,
                wgt::AddressMode::ClampToEdge,
                wgt::AddressMode::ClampToEdge,
            ],
            mag_filter: wgt::FilterMode::Nearest,
            min_filter: wgt::FilterMode::Nearest,
            mipmap_filter: wgt::MipmapFilterMode::Nearest,
            lod_min_clamp: 0f32,
            lod_max_clamp: 32f32,
            compare: None,
            anisotropy_clamp: 1,
            border_color: None,
        },
    };

    let sampler = device.raw.create_sampler(&desc);

    Arc::into_raw(Arc::new(WGPUSamplerImpl { raw: sampler }))
}

unsafe fn create_shader_module_impl(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUShaderModuleDescriptor>,
    runtime_checks: wgt::ShaderRuntimeChecks,
    fn_ident: &'static str,
) -> native::WGPUShaderModule {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let desc_label = string_view_into_label(descriptor.label);

    let source = match follow_chain!(
        map_shader_module((descriptor),
        WGPUSType_ShaderSourceSPIRV => native::WGPUShaderSourceSPIRV,
        WGPUSType_ShaderSourceWGSL => native::WGPUShaderSourceWGSL,
        WGPUSType_ShaderSourceGLSL => native::WGPUShaderSourceGLSL)
    ) {
        Ok(source) => source,
        Err(cause) => {
            handle_error(&device.raw, cause, desc_label, fn_ident);

            return Arc::into_raw(Arc::new(WGPUShaderModuleImpl {
                raw: None,
                compilation_messages: vec![],
            }));
        }
    };

    let desc = wgc::pipeline::ShaderModuleDescriptor {
        label: desc_label,
        runtime_checks,
    };

    // wgpu-core reports a creation error to the device itself and no longer
    // returns it, so the compilation messages can only come from the module's
    // own compilation info.
    let shader_module = device.raw.create_shader_module(&desc, source);
    let compilation_messages = shader_module
        .compilation_info()
        .messages
        .iter()
        .map(|message| {
            let (line_num, line_pos, offset, length): (u64, u64, u64, u64) = message
                .location
                .map(|l| {
                    (
                        l.line_number as u64,
                        l.line_position as u64,
                        l.offset as u64,
                        l.length as u64,
                    )
                })
                .unwrap_or((0, 0, 0, 0));
            CompilationMessage {
                message: message.message.clone(),
                message_type: match message.message_type {
                    wgt::CompilationMessageType::Error => native::WGPUCompilationMessageType_Error,
                    wgt::CompilationMessageType::Warning => {
                        native::WGPUCompilationMessageType_Warning
                    }
                    wgt::CompilationMessageType::Info => native::WGPUCompilationMessageType_Info,
                },
                line_num,
                line_pos,
                offset,
                length,
            }
        })
        .collect();

    Arc::into_raw(Arc::new(WGPUShaderModuleImpl {
        raw: Some(shader_module),
        compilation_messages,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateShaderModule(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUShaderModuleDescriptor>,
) -> native::WGPUShaderModule {
    create_shader_module_impl(
        device,
        descriptor,
        wgt::ShaderRuntimeChecks::default(),
        "wgpuDeviceCreateShaderModule",
    )
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateShaderModuleTrusted(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUShaderModuleDescriptor>,
    runtime_checks: native::WGPUShaderRuntimeChecks,
) -> native::WGPUShaderModule {
    create_shader_module_impl(
        device,
        descriptor,
        map_shader_runtime_checks(runtime_checks),
        "wgpuDeviceCreateShaderModuleTrusted",
    )
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateTexture(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUTextureDescriptor>,
) -> native::WGPUTexture {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let desc = wgt::TextureDescriptor {
        label: string_view_into_label(descriptor.label),
        size: conv::map_extent3d(&descriptor.size),
        mip_level_count: descriptor.mipLevelCount,
        sample_count: descriptor.sampleCount,
        dimension: conv::map_texture_dimension(descriptor.dimension)
            .unwrap_or(wgt::TextureDimension::D2),
        format: conv::map_texture_format(descriptor.format)
            .expect("invalid texture format for texture descriptor"),
        usage: follow_chain!(map_texture_descriptor_usage((descriptor),
            WGPUSType_WgpuTextureUsageExtras => native::WGPUWgpuTextureUsageExtras))
        .expect("invalid texture usage for texture descriptor"),
        view_formats: make_slice(descriptor.viewFormats, descriptor.viewFormatCount)
            .iter()
            .map(|v| {
                conv::map_texture_format(*v).expect("invalid view format for texture descriptor")
            })
            .collect(),
        // If undefined, inferred by wgpu-core from the dimension and layer count.
        texture_binding_view_dimension: follow_chain!(
            map_texture_binding_view_dimension((descriptor),
            WGPUSType_TextureBindingViewDimension => native::WGPUTextureBindingViewDimension)
        ),
    };

    let texture = device.raw.create_texture(&desc);

    Arc::into_raw(Arc::new(WGPUTextureImpl {
        raw: texture,
        surface: None,
        data: TextureData {
            usage: descriptor.usage,
            dimension: descriptor.dimension,
            size: descriptor.size,
            format: descriptor.format,
            mip_level_count: descriptor.mipLevelCount,
            sample_count: descriptor.sampleCount,
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceDestroy(device: native::WGPUDevice) {
    let device = device.as_ref().expect("invalid device");

    device.raw.destroy();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetFeatures(
    device: native::WGPUDevice,
    features: Option<&mut native::WGPUSupportedFeatures>,
) -> native::WGPUStatus {
    let device = device.as_ref().expect("invalid device");
    let device_features = *device.raw.features();
    let features = features.expect("invalid return pointer \"features\"");

    return_features(features, device_features);

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceStartGraphicsDebuggerCapture(
    device: native::WGPUDevice,
) -> bool {
    let device = device.as_ref().expect("invalid device");

    // FIXME: wgpu-hal's start_graphics_debugger_capture returns a bool, but wgpu's doesn't
    device.raw.start_graphics_debugger_capture();
    true
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceStopGraphicsDebuggerCapture(device: native::WGPUDevice) {
    let device = device.as_ref().expect("invalid device");

    device.raw.stop_graphics_debugger_capture()
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSupportedFeaturesFreeMembers(
    supported_features: native::WGPUSupportedFeatures,
) {
    if !supported_features.features.is_null() && supported_features.featureCount > 0 {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            supported_features.features as *mut native::WGPUFeatureName,
            supported_features.featureCount,
        )))
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetLimits(
    device: native::WGPUDevice,
    limits: Option<&mut native::WGPULimits>,
) -> native::WGPUBool {
    let device = device.as_ref().expect("invalid device");
    let limits = limits.expect("invalid return pointer \"limits\"");

    let wgt_limits = device.raw.limits().clone();
    conv::write_limits_struct(wgt_limits, limits);

    true as native::WGPUBool // indicates that we can fill WGPUChainedStructOut
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetQueue(device: native::WGPUDevice) -> native::WGPUQueue {
    let device = device.as_ref().expect("invalid device");

    Arc::into_raw(Arc::new(WGPUQueueImpl {
        raw: device.queue.clone(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetNativeMetalDevice(device: native::WGPUDevice) -> *mut c_void {
    #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
    {
        let device = device.as_ref().expect("invalid device");
        let hal_device = device.raw.clone().as_hal::<hal::api::Metal>();
        if let Some(hal_device) = hal_device {
            return &**hal_device.raw_device() as *const _ as *mut c_void;
        }
        std::ptr::null_mut()
    }
    #[cfg(not(all(any(target_os = "ios", target_os = "macos"), feature = "metal")))]
    {
        let _ = device;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceHasFeature(
    device: native::WGPUDevice,
    feature: native::WGPUFeatureName,
) -> native::WGPUBool {
    let device = device.as_ref().expect("invalid device");
    let device_features = *device.raw.features();

    let feature = match conv::map_feature(feature) {
        Some(feature) => feature,
        None => return false as native::WGPUBool,
    };

    device_features.contains(feature) as native::WGPUBool
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDevicePopErrorScope(
    device: native::WGPUDevice,
    callback_info: native::WGPUPopErrorScopeCallbackInfo,
) -> native::WGPUFuture {
    let device = device.as_ref().expect("invalid device");
    let callback = callback_info.callback.expect("invalid callback");

    match device.raw.pop_error_scope() {
        Ok(Some(error)) => {
            let typ = map_error_type(&error);

            let msg = error.to_string();
            unsafe {
                callback(
                    native::WGPUPopErrorScopeStatus_Success,
                    typ,
                    str_into_string_view(&msg),
                    callback_info.userdata1,
                    callback_info.userdata2,
                );
            };
        }
        Ok(None) => {
            unsafe {
                callback(
                    native::WGPUPopErrorScopeStatus_Success,
                    native::WGPUErrorType_NoError,
                    EMPTY_STRING,
                    callback_info.userdata1,
                    callback_info.userdata2,
                );
            };
        }
        // The error scope stack (of the calling thread) is empty.
        Err(cause) => {
            let msg = cause.to_string();
            unsafe {
                callback(
                    native::WGPUPopErrorScopeStatus_Error,
                    native::WGPUErrorType_NoError,
                    str_into_string_view(&msg),
                    callback_info.userdata1,
                    callback_info.userdata2,
                );
            };
        }
    };

    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDevicePushErrorScope(
    device: native::WGPUDevice,
    filter: native::WGPUErrorFilter,
) {
    let device = device.as_ref().expect("invalid device");
    device.raw.push_error_scope(match filter {
        native::WGPUErrorFilter_Validation => wgt::error::ErrorFilter::Validation,
        native::WGPUErrorFilter_OutOfMemory => wgt::error::ErrorFilter::OutOfMemory,
        native::WGPUErrorFilter_Internal => wgt::error::ErrorFilter::Internal,
        _ => panic!("invalid error filter"),
    });
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceAddRef(device: native::WGPUDevice) {
    assert!(!device.is_null(), "invalid device");
    Arc::increment_strong_count(device);
}
#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuDeviceRelease(device: native::WGPUDevice) {
    assert!(!device.is_null(), "invalid device");
    Arc::decrement_strong_count(device);
}

// Instance methods

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuInstanceCreateSurface(
    instance: native::WGPUInstance,
    descriptor: Option<&native::WGPUSurfaceDescriptor>,
) -> native::WGPUSurface {
    let context = &instance.as_ref().expect("invalid instance").context;
    let descriptor = descriptor.expect("invalid descriptor");

    let create_surface_params = follow_chain!(
        map_surface((descriptor),
            WGPUSType_SurfaceSourceWindowsHWND => native::WGPUSurfaceSourceWindowsHWND,
            WGPUSType_SurfaceSourceXCBWindow => native::WGPUSurfaceSourceXCBWindow,
            WGPUSType_SurfaceSourceXlibWindow => native::WGPUSurfaceSourceXlibWindow,
            WGPUSType_SurfaceSourceWaylandSurface => native::WGPUSurfaceSourceWaylandSurface,
            WGPUSType_SurfaceSourceMetalLayer => native::WGPUSurfaceSourceMetalLayer,
            WGPUSType_SurfaceSourceAndroidNativeWindow => native::WGPUSurfaceSourceAndroidNativeWindow,
            WGPUSType_SurfaceSourceSwapChainPanel => native::WGPUSurfaceSourceSwapChainPanel,
            WGPUSType_SurfaceSourceUIView => native::WGPUSurfaceSourceUIView,
            WGPUSType_SurfaceSourceDrm => native::WGPUSurfaceSourceDrm,
            WGPUSType_SurfaceSourceOhosNativeWindow => native::WGPUSurfaceSourceOhosNativeWindow)
    );

    let surface = match create_surface_params {
        CreateSurfaceParams::Raw((rdh, rwh)) => match context.create_surface(Some(rdh), rwh) {
            Ok(surface) => surface,
            Err(cause) => handle_error_fatal(cause, "wgpuInstanceCreateSurface"),
        },
        #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
        CreateSurfaceParams::Metal(layer) => match context.create_surface_metal(layer) {
            Ok(surface) => surface,
            Err(cause) => handle_error_fatal(cause, "wgpuInstanceCreateSurface"),
        },
        #[cfg(all(target_os = "windows", feature = "dx12"))]
        CreateSurfaceParams::SwapChainPanel(panel) => {
            match context.create_surface_from_swap_chain_panel(panel) {
                Ok(surface) => surface,
                Err(cause) => handle_error_fatal(cause, "wgpuInstanceCreateSurface"),
            }
        }
    };

    Arc::into_raw(Arc::new(WGPUSurfaceImpl {
        raw: surface,
        data: Mutex::default(),
    }))
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuInstanceProcessEvents(instance: native::WGPUInstance) {
    let instance = instance.as_ref().expect("invalid instance");
    let context = &instance.context;

    match context.poll_all_devices(false) {
        Ok(_queue_empty) => (),
        Err(cause) => {
            handle_error_fatal(cause, "wgpuInstanceProcessEvents");
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuInstanceRequestAdapter(
    instance: native::WGPUInstance,
    options: Option<&native::WGPURequestAdapterOptions>,
    callback_info: native::WGPURequestAdapterCallbackInfo,
) -> native::WGPUFuture {
    let instance = instance.as_ref().expect("invalid instance");
    let context = &instance.context;
    let callback = callback_info.callback.expect("invalid callback");

    let (desc, inputs) = match options {
        Some(options) => (
            wgt::RequestAdapterOptions {
                power_preference: match options.powerPreference {
                    native::WGPUPowerPreference_LowPower => wgt::PowerPreference::LowPower,
                    native::WGPUPowerPreference_HighPerformance => {
                        wgt::PowerPreference::HighPerformance
                    }
                    _ => wgt::PowerPreference::default(),
                },
                force_fallback_adapter: options.forceFallbackAdapter != 0,
                compatible_surface: options
                    .compatibleSurface
                    .as_ref()
                    .map(|surface| &*surface.raw),
                apply_limit_buckets: false,
            },
            match options.backendType {
                native::WGPUBackendType_Undefined => wgt::Backends::all(),
                native::WGPUBackendType_Null => wgt::Backends::empty(),
                native::WGPUBackendType_WebGPU => wgt::Backends::BROWSER_WEBGPU,
                native::WGPUBackendType_D3D12 => wgt::Backends::DX12,
                native::WGPUBackendType_Metal => wgt::Backends::METAL,
                native::WGPUBackendType_Vulkan => wgt::Backends::VULKAN,
                native::WGPUBackendType_OpenGL => wgt::Backends::GL,
                native::WGPUBackendType_OpenGLES => wgt::Backends::GL,
                native::WGPUBackendType_D3D11 => {
                    callback(
                        native::WGPURequestAdapterStatus_Error,
                        std::ptr::null_mut(),
                        str_into_string_view("unsupported backend type: d3d11"),
                        callback_info.userdata1,
                        callback_info.userdata2,
                    );
                    return NULL_FUTURE;
                }
                backend_type => panic!("invalid backend type: 0x{backend_type:08X}"),
            },
        ),
        None => (wgt::RequestAdapterOptions::default(), wgt::Backends::all()),
    };

    match context.request_adapter(&desc, inputs) {
        Ok(adapter) => {
            callback(
                native::WGPURequestAdapterStatus_Success,
                Arc::into_raw(Arc::new(WGPUAdapterImpl { raw: adapter })),
                EMPTY_STRING,
                callback_info.userdata1,
                callback_info.userdata2,
            );
        }
        Err(err) => {
            let message = format_error(&err);
            callback(
                match err {
                    wgt::RequestAdapterError::NotFound {
                        active_backends: _,
                        requested_backends: _,
                        supported_backends: _,
                        no_fallback_backends: _,
                        no_adapter_backends: _,
                        incompatible_surface_backends: _,
                    } => native::WGPURequestAdapterStatus_Unavailable,
                    _ => native::WGPURequestAdapterStatus_Error,
                },
                std::ptr::null_mut(),
                str_into_string_view(&message),
                callback_info.userdata1,
                callback_info.userdata2,
            );
        }
    };

    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C" fn wgpuInstanceEnumerateAdapters(
    instance: native::WGPUInstance,
    options: Option<&native::WGPUInstanceEnumerateAdapterOptions>,
    adapters: *mut native::WGPUAdapter,
) -> usize {
    let instance = instance.as_ref().expect("invalid instance");
    let context = &instance.context;

    let inputs = match options {
        Some(options) => {
            map_instance_backend_flags(options.backends as native::WGPUInstanceBackend)
        }
        None => wgt::Backends::all(),
    };

    let result = context.enumerate_adapters(inputs, false);
    let count = result.len();

    if !adapters.is_null() {
        let temp = std::slice::from_raw_parts_mut(adapters, count);

        result.into_iter().enumerate().for_each(|(i, adapter)| {
            // It's users responsibility to drop the adapters they
            // don't need.

            temp[i] = Arc::into_raw(Arc::new(WGPUAdapterImpl { raw: adapter }));
        });
    }
    // When only counting length, the adapters are dropped along with `result`.

    count
}

#[no_mangle]
pub unsafe extern "C" fn wgpuInstanceAddRef(instance: native::WGPUInstance) {
    assert!(!instance.is_null(), "invalid instance");
    Arc::increment_strong_count(instance);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuInstanceRelease(instance: native::WGPUInstance) {
    assert!(!instance.is_null(), "invalid instance");
    Arc::decrement_strong_count(instance);
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuInstancePollAllDevices(
    instance: native::WGPUInstance,
    wait: native::WGPUBool,
) -> native::WGPUBool {
    let context = &instance.as_ref().expect("invalid instance").context;
    match context.poll_all_devices(wait != 0) {
        Ok(all_empty) => all_empty as native::WGPUBool,
        Err(cause) => handle_error_fatal(cause, "wgpuInstancePollAllDevices"),
    }
}

// PipelineCache methods

#[no_mangle]
pub unsafe extern "C" fn wgpuPipelineCacheAddRef(cache: native::WGPUPipelineCache) {
    assert!(!cache.is_null(), "invalid pipeline cache");
    Arc::increment_strong_count(cache);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuPipelineCacheRelease(cache: native::WGPUPipelineCache) {
    assert!(!cache.is_null(), "invalid pipeline cache");
    Arc::decrement_strong_count(cache);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuPipelineCacheGetData(
    cache: native::WGPUPipelineCache,
    data: *mut u8,
) -> usize {
    let cache = cache.as_ref().expect("invalid pipeline cache");
    match cache.raw.get_data() {
        Some(bytes) => {
            let size = bytes.len();
            if !data.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, size);
            }
            size
        }
        None => 0,
    }
}

// PipelineLayout methods

#[no_mangle]
pub unsafe extern "C" fn wgpuPipelineLayoutAddRef(pipeline_layout: native::WGPUPipelineLayout) {
    assert!(!pipeline_layout.is_null(), "invalid pipeline layout");
    Arc::increment_strong_count(pipeline_layout);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuPipelineLayoutRelease(pipeline_layout: native::WGPUPipelineLayout) {
    assert!(!pipeline_layout.is_null(), "invalid pipeline layout");
    Arc::decrement_strong_count(pipeline_layout);
}

// QuerySet methods

#[no_mangle]
pub unsafe extern "C" fn wgpuQuerySetDestroy(query_set: native::WGPUQuerySet) {
    let query_set = query_set.as_ref().expect("query set");

    // `destroy` frees the GPU resource but keeps the handle valid (the refcount
    // is released separately by wgpuQuerySetRelease).
    query_set.raw.destroy();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQuerySetGetCount(query_set: native::WGPUQuerySet) -> u32 {
    let query_set = query_set.as_ref().expect("invalid query set");
    query_set.data.query_count
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQuerySetGetType(
    query_set: native::WGPUQuerySet,
) -> native::WGPUQueryType {
    let query_set = query_set.as_ref().expect("invalid query set");
    query_set.data.query_type
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQuerySetAddRef(query_set: native::WGPUQuerySet) {
    assert!(!query_set.is_null(), "invalid query set");
    Arc::increment_strong_count(query_set);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuQuerySetRelease(query_set: native::WGPUQuerySet) {
    assert!(!query_set.is_null(), "invalid query set");
    Arc::decrement_strong_count(query_set);
}

// Queue methods

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueOnSubmittedWorkDone(
    queue: native::WGPUQueue,
    callback_info: native::WGPUQueueWorkDoneCallbackInfo,
) -> native::WGPUFuture {
    let queue = queue.as_ref().expect("invalid queue");
    let callback = callback_info.callback.expect("invalid callback");
    let userdata = new_userdata!(callback_info);

    let closure: wgc::device::queue::SubmittedWorkDoneClosure = Box::new(move || {
        let empty_message = native::WGPUStringView {
            data: std::ptr::null(),
            length: 0,
        };
        callback(
            native::WGPUQueueWorkDoneStatus_Success,
            empty_message,
            userdata.get_1(),
            userdata.get_2(),
        );
    });

    // wgpu-core guarantees that the closure is called; the submission index
    // it would be associated with is not needed here.
    let _submission_index = queue.raw.on_submitted_work_done(closure);

    // TODO: Properly handle futures.
    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuQueueSubmit(
    queue: native::WGPUQueue,
    command_count: usize,
    commands: *const native::WGPUCommandBuffer,
) {
    let queue = queue.as_ref().expect("invalid queue");

    let command_buffers = make_slice(commands, command_count)
        .iter()
        .map(|command_buffer| {
            let command_buffer = command_buffer.as_ref().expect("invalid command buffer");
            command_buffer.raw.clone()
        })
        .collect::<SmallVec<[_; 4]>>();

    // Errors are reported by wgpu-core through the device. The caller keeps
    // its own references, which wgpuCommandBufferRelease drops.
    let _submission_index = queue.raw.submit(&command_buffers);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueGetTimestampPeriod(queue: native::WGPUQueue) -> f32 {
    let queue = queue.as_ref().expect("invalid queue");

    queue.raw.get_timestamp_period()
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueGetNativeMetalCommandQueue(
    queue: native::WGPUQueue,
) -> *mut c_void {
    #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
    {
        let queue = queue.as_ref().expect("invalid queue");
        // wgpu-hal v29 no longer exposes a public accessor for the raw
        // MTLCommandQueue. Return null until upstream adds one back.
        log::warn!(
            "wgpuQueueGetNativeMetalCommandQueue: not available in current wgpu-hal version"
        );
        let _ = queue;
        std::ptr::null_mut()
    }
    #[cfg(not(all(any(target_os = "ios", target_os = "macos"), feature = "metal")))]
    {
        let _ = queue;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueWriteBuffer(
    queue: native::WGPUQueue,
    buffer: native::WGPUBuffer,
    buffer_offset: u64,
    data: *const c_void,
    data_size: usize,
) {
    let queue = queue.as_ref().expect("invalid queue");
    let buffer = buffer.as_ref().expect("invalid buffer");

    queue.raw.write_buffer(
        buffer.raw.clone(),
        buffer_offset,
        make_slice(data.cast(), data_size),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueWriteTexture(
    queue: native::WGPUQueue,
    destination: Option<&native::WGPUTexelCopyTextureInfo>,
    data: *const c_void,
    data_size: usize,
    data_layout: Option<&native::WGPUTexelCopyBufferLayout>,
    write_size: Option<&native::WGPUExtent3D>,
) {
    let queue = queue.as_ref().expect("invalid queue");

    queue.raw.write_texture(
        conv::map_image_copy_texture(destination.expect("invalid destination")),
        make_slice(data.cast(), data_size),
        &conv::map_texture_data_layout(data_layout.expect("invalid data layout")),
        &conv::map_extent3d(write_size.expect("invalid write size")),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueAddRef(queue: native::WGPUQueue) {
    assert!(!queue.is_null(), "invalid queue");
    Arc::increment_strong_count(queue);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuQueueRelease(queue: native::WGPUQueue) {
    assert!(!queue.is_null(), "invalid queue");
    Arc::decrement_strong_count(queue);
}

// RenderBundle methods

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleAddRef(render_bundle: native::WGPURenderBundle) {
    assert!(!render_bundle.is_null(), "invalid render bundle");
    Arc::increment_strong_count(render_bundle);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleRelease(render_bundle: native::WGPURenderBundle) {
    assert!(!render_bundle.is_null(), "invalid render bundle");
    Arc::decrement_strong_count(render_bundle);
}

// RenderBundleEncoder methods

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderDraw(
    bundle: native::WGPURenderBundleEncoder,
    vertex_count: u32,
    instance_count: u32,
    first_vertex: u32,
    first_instance: u32,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.draw(vertex_count, instance_count, first_vertex, first_instance);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderDrawIndexed(
    bundle: native::WGPURenderBundleEncoder,
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.draw_indexed(
        index_count,
        instance_count,
        first_index,
        base_vertex,
        first_instance,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderDrawIndexedIndirect(
    bundle: native::WGPURenderBundleEncoder,
    indirect_buffer: native::WGPUBuffer,
    indirect_offset: u64,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let indirect_buffer = indirect_buffer
        .as_ref()
        .expect("invalid indirect buffer")
        .raw
        .clone();
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.draw_indexed_indirect(indirect_buffer, indirect_offset);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderDrawIndirect(
    bundle: native::WGPURenderBundleEncoder,
    indirect_buffer: native::WGPUBuffer,
    indirect_offset: u64,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let indirect_buffer = indirect_buffer
        .as_ref()
        .expect("invalid indirect buffer")
        .raw
        .clone();
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.draw_indirect(indirect_buffer, indirect_offset);
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuRenderBundleEncoderFinish(
    bundle: native::WGPURenderBundleEncoder,
    descriptor: Option<&native::WGPURenderBundleDescriptor>,
) -> native::WGPURenderBundle {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.take().expect("invalid render bundle");
    let mut encoder = Box::from_raw(encoder);

    let desc = match descriptor {
        Some(descriptor) => wgt::RenderBundleDescriptor {
            label: string_view_into_label(descriptor.label),
        },
        None => wgt::RenderBundleDescriptor::default(),
    };

    // `finish` takes the encoder by `&mut` instead of consuming it; the `Box`
    // is still dropped at end of scope, freeing the reclaimed raw pointer.
    let render_bundle = encoder.finish(&desc);

    Arc::into_raw(Arc::new(WGPURenderBundleImpl { raw: render_bundle }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderInsertDebugMarker(
    bundle: native::WGPURenderBundleEncoder,
    marker_label: native::WGPUStringView,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.insert_debug_marker(string_view_into_str(marker_label).unwrap_or(""));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderPopDebugGroup(
    bundle: native::WGPURenderBundleEncoder,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.pop_debug_group();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderPushDebugGroup(
    bundle: native::WGPURenderBundleEncoder,
    group_label: native::WGPUStringView,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.push_debug_group(string_view_into_str(group_label).unwrap_or(""));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderSetBindGroup(
    bundle: native::WGPURenderBundleEncoder,
    group_index: u32,
    group: native::WGPUBindGroup,
    dynamic_offset_count: usize,
    dynamic_offsets: *const u32,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let bind_group = group.as_ref().map(|bg| bg.raw.clone());
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.set_bind_group(
        group_index,
        bind_group,
        make_slice(dynamic_offsets, dynamic_offset_count),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderSetIndexBuffer(
    bundle: native::WGPURenderBundleEncoder,
    buffer: native::WGPUBuffer,
    format: native::WGPUIndexFormat,
    offset: u64,
    size: u64,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let buffer = buffer.as_ref().expect("invalid buffer").raw.clone();
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.set_index_buffer(
        buffer,
        conv::map_index_format(format).expect("invalid index format"),
        offset,
        match size {
            conv::WGPU_WHOLE_SIZE => None,
            _ => Some(size),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderSetPipeline(
    bundle: native::WGPURenderBundleEncoder,
    pipeline: native::WGPURenderPipeline,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let pipeline = pipeline
        .as_ref()
        .expect("invalid render pipeline")
        .raw
        .clone();
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.set_pipeline(pipeline);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderSetVertexBuffer(
    bundle: native::WGPURenderBundleEncoder,
    slot: u32,
    buffer: native::WGPUBuffer,
    offset: u64,
    size: u64,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    // A null buffer unbinds the slot.
    let buffer = buffer.as_ref().map(|buffer| buffer.raw.clone());
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.set_vertex_buffer(
        slot,
        buffer,
        offset,
        match size {
            conv::WGPU_WHOLE_SIZE => None,
            _ => Some(size),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderAddRef(
    render_bundle_encoder: native::WGPURenderBundleEncoder,
) {
    assert!(
        !render_bundle_encoder.is_null(),
        "invalid render bundle encoder"
    );
    Arc::increment_strong_count(render_bundle_encoder);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderRelease(
    render_bundle_encoder: native::WGPURenderBundleEncoder,
) {
    assert!(
        !render_bundle_encoder.is_null(),
        "invalid render bundle encoder"
    );
    Arc::decrement_strong_count(render_bundle_encoder);
}

// RenderPassEncoder methods

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderBeginOcclusionQuery(
    pass: native::WGPURenderPassEncoder,
    query_index: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.begin_occlusion_query(query_index);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDraw(
    pass: native::WGPURenderPassEncoder,
    vertex_count: u32,
    instance_count: u32,
    first_vertex: u32,
    first_instance: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.draw(vertex_count, instance_count, first_vertex, first_instance);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDrawIndexed(
    pass: native::WGPURenderPassEncoder,
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.draw_indexed(
        index_count,
        instance_count,
        first_index,
        base_vertex,
        first_instance,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDrawIndexedIndirect(
    pass: native::WGPURenderPassEncoder,
    indirect_buffer: native::WGPUBuffer,
    indirect_offset: u64,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let indirect_buffer = indirect_buffer
        .as_ref()
        .expect("invalid indirect buffer")
        .raw
        .clone();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.draw_indexed_indirect(indirect_buffer, indirect_offset);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDrawIndirect(
    pass: native::WGPURenderPassEncoder,
    indirect_buffer: native::WGPUBuffer,
    indirect_offset: u64,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let indirect_buffer = indirect_buffer
        .as_ref()
        .expect("invalid indirect buffer")
        .raw
        .clone();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.draw_indirect(indirect_buffer, indirect_offset);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderEnd(pass: native::WGPURenderPassEncoder) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.end();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderEndOcclusionQuery(
    pass: native::WGPURenderPassEncoder,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.end_occlusion_query();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderExecuteBundles(
    pass: native::WGPURenderPassEncoder,
    bundle_count: usize,
    bundles: *const native::WGPURenderBundle,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let bundles = make_slice(bundles, bundle_count)
        .iter()
        .map(|v| v.as_ref().expect("invalid render bundle").raw.clone())
        .collect::<SmallVec<[_; 4]>>();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.execute_bundles(&bundles);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderInsertDebugMarker(
    pass: native::WGPURenderPassEncoder,
    marker_label: native::WGPUStringView,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.insert_debug_marker(string_view_into_str(marker_label).unwrap_or(""), 0);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderPopDebugGroup(pass: native::WGPURenderPassEncoder) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.pop_debug_group();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderPushDebugGroup(
    pass: native::WGPURenderPassEncoder,
    group_label: native::WGPUStringView,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.push_debug_group(string_view_into_str(group_label).unwrap_or(""), 0);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetBindGroup(
    pass: native::WGPURenderPassEncoder,
    group_index: u32,
    bind_group: native::WGPUBindGroup,
    dynamic_offset_count: usize,
    dynamic_offsets: *const u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let bind_group = bind_group.as_ref().map(|bg| bg.raw.clone());
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_bind_group(
        group_index,
        bind_group,
        make_slice(dynamic_offsets, dynamic_offset_count),
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetBlendConstant(
    pass: native::WGPURenderPassEncoder,
    color: Option<&native::WGPUColor>,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_blend_constant(conv::map_color(color.expect("invalid color")));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetIndexBuffer(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    index_format: native::WGPUIndexFormat,
    offset: u64,
    size: u64,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = buffer.as_ref().expect("invalid buffer").raw.clone();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_index_buffer(
        buffer,
        conv::map_index_format(index_format).expect("invalid index format"),
        offset,
        match size {
            conv::WGPU_WHOLE_SIZE => None,
            _ => Some(size),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetPipeline(
    pass: native::WGPURenderPassEncoder,
    render_pipeline: native::WGPURenderPipeline,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let render_pipeline = render_pipeline
        .as_ref()
        .expect("invalid render pipeline")
        .raw
        .clone();
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_pipeline(render_pipeline);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetScissorRect(
    pass: native::WGPURenderPassEncoder,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_scissor_rect(x, y, width, height);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetStencilReference(
    pass: native::WGPURenderPassEncoder,
    reference: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_stencil_reference(reference);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetVertexBuffer(
    pass: native::WGPURenderPassEncoder,
    slot: u32,
    buffer: native::WGPUBuffer,
    offset: u64,
    size: u64,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    // A null buffer unbinds the slot.
    let buffer = buffer.as_ref().map(|buffer| buffer.raw.clone());
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_vertex_buffer(
        slot,
        buffer,
        offset,
        match size {
            conv::WGPU_WHOLE_SIZE => None,
            _ => Some(size),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetViewport(
    pass: native::WGPURenderPassEncoder,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    min_depth: f32,
    max_depth: f32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_viewport(x, y, width, height, min_depth, max_depth);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderAddRef(
    render_pass_encoder: native::WGPURenderPassEncoder,
) {
    assert!(
        !render_pass_encoder.is_null(),
        "invalid render pass encoder"
    );
    Arc::increment_strong_count(render_pass_encoder);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderRelease(
    render_pass_encoder: native::WGPURenderPassEncoder,
) {
    assert!(
        !render_pass_encoder.is_null(),
        "invalid render pass encoder"
    );
    Arc::decrement_strong_count(render_pass_encoder);
}

// RenderPipeline methods

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPipelineGetBindGroupLayout(
    render_pipeline: native::WGPURenderPipeline,
    group_index: u32,
) -> native::WGPUBindGroupLayout {
    let render_pipeline = render_pipeline.as_ref().expect("invalid render pipeline");
    let bind_group_layout = render_pipeline.raw.get_bind_group_layout(group_index);

    Arc::into_raw(Arc::new(WGPUBindGroupLayoutImpl {
        raw: bind_group_layout,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPipelineAddRef(render_pipeline: native::WGPURenderPipeline) {
    assert!(!render_pipeline.is_null(), "invalid render pipeline");
    Arc::increment_strong_count(render_pipeline);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPipelineRelease(render_pipeline: native::WGPURenderPipeline) {
    assert!(!render_pipeline.is_null(), "invalid render pipeline");
    Arc::decrement_strong_count(render_pipeline);
}

// Sampler methods

#[no_mangle]
pub unsafe extern "C" fn wgpuSamplerAddRef(sampler: native::WGPUSampler) {
    assert!(!sampler.is_null(), "invalid sampler");
    Arc::increment_strong_count(sampler);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuSamplerRelease(sampler: native::WGPUSampler) {
    assert!(!sampler.is_null(), "invalid sampler");
    Arc::decrement_strong_count(sampler);
}

// ShaderModule methods

#[no_mangle]
pub unsafe extern "C" fn wgpuShaderModuleGetCompilationInfo(
    shader_module: native::WGPUShaderModule,
    callback_info: native::WGPUCompilationInfoCallbackInfo,
) -> native::WGPUFuture {
    let shader_module = shader_module.as_ref().expect("invalid shader module");

    let c_messages: Vec<native::WGPUCompilationMessage> = shader_module
        .compilation_messages
        .iter()
        .map(|m| native::WGPUCompilationMessage {
            nextInChain: std::ptr::null_mut(),
            message: utils::str_into_owned_string_view(&m.message),
            type_: m.message_type,
            lineNum: m.line_num,
            linePos: m.line_pos,
            offset: m.offset,
            length: m.length,
        })
        .collect();

    let compilation_info = native::WGPUCompilationInfo {
        nextInChain: std::ptr::null_mut(),
        messageCount: c_messages.len(),
        messages: if c_messages.is_empty() {
            std::ptr::null()
        } else {
            c_messages.as_ptr()
        },
    };

    // TODO: Properly handle futures/callback modes. Callback is always invoked
    // synchronously for now; same limitation as wgpuBufferMapAsync.
    if let Some(callback) = callback_info.callback {
        callback(
            native::WGPUCompilationInfoRequestStatus_Success,
            &compilation_info,
            callback_info.userdata1,
            callback_info.userdata2,
        );
    }

    for msg in &c_messages {
        utils::drop_string_view(msg.message);
    }

    NULL_FUTURE
}

#[no_mangle]
pub unsafe extern "C" fn wgpuShaderModuleAddRef(shader_module: native::WGPUShaderModule) {
    assert!(!shader_module.is_null(), "invalid shader module");
    Arc::increment_strong_count(shader_module);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuShaderModuleRelease(shader_module: native::WGPUShaderModule) {
    assert!(!shader_module.is_null(), "invalid shader module");
    Arc::decrement_strong_count(shader_module);
}

// Surface methods

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuSurfaceConfigure(
    surface: native::WGPUSurface,
    config: Option<&native::WGPUSurfaceConfiguration>,
) {
    let surface = surface.as_ref().expect("invalid surface");
    let config = config.expect("invalid config");
    let device = config
        .device
        .as_ref()
        .expect("invalid device for surface configuration");

    let surface_config = follow_chain!(map_surface_configuration(
        (config),
        WGPUSType_SurfaceConfigurationExtras => native::WGPUSurfaceConfigurationExtras
    ));

    let mut surface_data_guard = surface.data.lock();
    match surface.raw.configure(&device.raw, &surface_config) {
        Err(cause) => handle_error_fatal(cause, "wgpuSurfaceConfigure"),
        Ok(()) => {
            *surface_data_guard = Some(SurfaceData {
                acquired_texture: None,
                texture_data: TextureData {
                    usage: config.usage,
                    dimension: native::WGPUTextureDimension_2D,
                    format: config.format,
                    mip_level_count: 1,
                    size: native::WGPUExtent3D {
                        width: config.width,
                        height: config.height,
                        depthOrArrayLayers: 1,
                    },
                    sample_count: 1,
                },
            });
        }
    };
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceGetCapabilities(
    surface: native::WGPUSurface,
    adapter: native::WGPUAdapter,
    capabilities: Option<&mut native::WGPUSurfaceCapabilities>,
) -> native::WGPUStatus {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let surface = surface.as_ref().expect("invalid surface");
    let capabilities = capabilities.expect("invalid return pointer \"capabilities\"");

    let caps = match surface.raw.get_capabilities(&adapter.raw) {
        Ok(caps) => caps,
        Err(
            wgc::instance::GetSurfaceSupportError::FailedToRetrieveSurfaceCapabilitiesForAdapter,
        ) => wgt::SurfaceCapabilities::default(),
        Err(cause) => {
            log::warn!("Surface Capabilities error: {}", cause);
            return native::WGPUStatus_Error;
        }
    };

    capabilities.usages =
        conv::to_native_texture_usage_flags(caps.usages) as native::WGPUTextureUsage;

    let formats = caps
        .formats
        .iter()
        // some texture formats are not in webgpu.h and
        // conv::to_native_texture_format returns None for them.
        // so, filter them out.
        .filter_map(|f| conv::to_native_texture_format(*f))
        .collect::<Vec<_>>();

    if !formats.is_empty() {
        let mut array = formats.into_boxed_slice();
        capabilities.formats = array.as_mut_ptr();
        capabilities.formatCount = array.len();
        mem::forget(array);
    } else {
        capabilities.formats = std::ptr::null_mut();
        capabilities.formatCount = 0;
    }

    let present_modes = caps
        .present_modes
        .iter()
        .filter_map(|f| conv::to_native_present_mode(*f))
        .collect::<Vec<_>>();

    if !present_modes.is_empty() {
        let mut array = present_modes.into_boxed_slice();
        capabilities.presentModes = array.as_mut_ptr();
        capabilities.presentModeCount = array.len();
        mem::forget(array);
    } else {
        capabilities.presentModes = std::ptr::null_mut();
        capabilities.presentModeCount = 0;
    }

    let alpha_modes = caps
        .alpha_modes
        .iter()
        .map(|f| conv::to_native_composite_alpha_mode(*f))
        .collect::<Vec<_>>();

    if !alpha_modes.is_empty() {
        let mut array = alpha_modes.into_boxed_slice();
        capabilities.alphaModes = array.as_mut_ptr();
        capabilities.alphaModeCount = array.len();
        mem::forget(array);
    } else {
        capabilities.alphaModes = std::ptr::null_mut();
        capabilities.alphaModeCount = 0;
    }

    // If the caller chained a WGPUSurfaceCapabilitiesExtras, also report the
    // per-format color-space capabilities into it.
    let mut chain = capabilities.nextInChain;
    while let Some(next) = chain.as_ref() {
        if next.sType == native::WGPUSType_SurfaceCapabilitiesExtras {
            let extras = &mut *(chain as *mut native::WGPUSurfaceCapabilitiesExtras);
            let fmt_caps = caps
                .format_capabilities
                .iter()
                .filter_map(|fc| {
                    conv::to_native_texture_format(fc.format).map(|format| {
                        native::WGPUSurfaceFormatCapabilities {
                            format,
                            colorSpaces: conv::surface_color_spaces_to_native(fc.color_spaces),
                        }
                    })
                })
                .collect::<Vec<_>>();
            if fmt_caps.is_empty() {
                extras.formatCapabilities = std::ptr::null_mut();
                extras.formatCapabilityCount = 0;
            } else {
                let mut array = fmt_caps.into_boxed_slice();
                extras.formatCapabilities = array.as_mut_ptr();
                extras.formatCapabilityCount = array.len();
                mem::forget(array);
            }
        }
        chain = next.next;
    }

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuSurfaceGetCurrentTexture(
    surface: native::WGPUSurface,
    surface_texture: Option<&mut native::WGPUSurfaceTexture>,
) {
    let surface_handle = surface;
    let surface = surface.as_ref().expect("invalid surface");
    let surface_texture = surface_texture.expect("invalid return pointer \"surface_texture\"");

    let mut surface_data_guard = surface.data.lock();
    let surface_data = match surface_data_guard.as_mut() {
        Some(surface_data) => surface_data,
        None => handle_error_fatal(
            wgc::present::SurfaceError::NotConfigured,
            "wgpuSurfaceGetCurrentTexture",
        ),
    };

    match surface.raw.get_current_texture() {
        Ok(wgc::present::SurfaceOutput { status, texture }) => {
            surface_texture.status = match status {
                wgt::SurfaceStatus::Good => {
                    native::WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal
                }
                wgt::SurfaceStatus::Suboptimal => {
                    native::WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal
                }
                wgt::SurfaceStatus::Timeout => native::WGPUSurfaceGetCurrentTextureStatus_Timeout,
                wgt::SurfaceStatus::Outdated => native::WGPUSurfaceGetCurrentTextureStatus_Outdated,
                wgt::SurfaceStatus::Lost => native::WGPUSurfaceGetCurrentTextureStatus_Lost,
                wgt::SurfaceStatus::Occluded => native::WGPUSurfaceGetCurrentTextureStatus_Occluded,
                wgt::SurfaceStatus::Validation => {
                    log::error!("Surface validation error");
                    native::WGPUSurfaceGetCurrentTextureStatus_Error
                }
            };
            surface_texture.texture = match texture {
                Some(texture) => {
                    surface_data.acquired_texture = Some(texture.clone());
                    // The caller owns a live Arc-backed surface handle. Retain
                    // a separate reference for the returned texture handle.
                    Arc::increment_strong_count(surface_handle);
                    Arc::into_raw(Arc::new(WGPUTextureImpl {
                        raw: texture,
                        data: surface_data.texture_data,
                        surface: Some(Arc::from_raw(surface_handle)),
                    }))
                }
                None => std::ptr::null_mut(),
            };
        }
        Err(cause) => handle_error_fatal(cause, "wgpuSurfaceGetCurrentTexture"),
    };
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfacePresent(surface: native::WGPUSurface) -> native::WGPUStatus {
    let surface = surface.as_ref().expect("invalid surface");

    let mut data = surface.data.lock();
    if let Some(data) = data.as_mut() {
        // Core consumes the acquired image even when presentation subsequently
        // fails, e.g. because the caller explicitly destroyed the texture.
        data.acquired_texture = None;
    }
    let _status = match surface.raw.present() {
        Ok(status) => status,
        Err(cause) => {
            log::warn!("Presentation error: {}", cause);
            return native::WGPUStatus_Error;
        }
    };

    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceDiscardTexture(
    surface: native::WGPUSurface,
) -> native::WGPUStatus {
    let surface = surface.as_ref().expect("invalid surface");
    let mut data = surface.data.lock();
    if let Some(data) = data.as_mut() {
        data.acquired_texture = None;
    }
    match surface.raw.discard() {
        Ok(_) => (),
        Err(cause) => {
            log::warn!("Surface discard error: {}", cause);
            return native::WGPUStatus_Error;
        }
    }
    native::WGPUStatus_Success
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceUnconfigure(surface: native::WGPUSurface) {
    let surface = surface.as_ref().expect("invalid surface");
    let mut surface_data_guard = surface.data.lock();
    if let Some(data) = surface_data_guard.take() {
        if data.acquired_texture.is_some() {
            match surface.raw.discard() {
                Ok(()) | Err(wgc::present::SurfaceError::TextureDestroyed) => (),
                Err(cause) => handle_error_fatal(cause, "wgpuSurfaceUnconfigure"),
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceAddRef(surface: native::WGPUSurface) {
    assert!(!surface.is_null(), "invalid surface");
    Arc::increment_strong_count(surface);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceRelease(surface: native::WGPUSurface) {
    assert!(!surface.is_null(), "invalid surface");
    Arc::decrement_strong_count(surface);
}

/// Query the HDR / luminance characteristics of the display `surface` is on,
/// as seen by `adapter`. Native-only extension. Fields that a platform cannot
/// report are flagged via the sub-structs' `present`/`has*` members (and NaN
/// for individual float values).
#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceGetDisplayHdrInfo(
    surface: native::WGPUSurface,
    adapter: native::WGPUAdapter,
) -> native::WGPUDisplayHdrInfo {
    let adapter = adapter.as_ref().expect("invalid adapter");
    let surface = surface.as_ref().expect("invalid surface");
    conv::map_display_hdr_info(surface.raw.display_hdr_info(&adapter.raw))
}

// SurfaceCapabilities methods

#[no_mangle]
pub unsafe extern "C" fn wgpuSurfaceCapabilitiesFreeMembers(
    capabilities: native::WGPUSurfaceCapabilities,
) {
    if !capabilities.formats.is_null() && capabilities.formatCount > 0 {
        drop(Vec::from_raw_parts(
            capabilities.formats as *mut native::WGPUTextureFormat,
            capabilities.formatCount,
            capabilities.formatCount,
        ));
    }
    if !capabilities.presentModes.is_null() && capabilities.presentModeCount > 0 {
        drop(Vec::from_raw_parts(
            capabilities.presentModes as *mut native::WGPUPresentMode,
            capabilities.presentModeCount,
            capabilities.presentModeCount,
        ));
    }
    if !capabilities.alphaModes.is_null() && capabilities.alphaModeCount > 0 {
        drop(Vec::from_raw_parts(
            capabilities.alphaModes as *mut native::WGPUCompositeAlphaMode,
            capabilities.alphaModeCount,
            capabilities.alphaModeCount,
        ));
    }
    // Free the per-format color-space array from any chained
    // WGPUSurfaceCapabilitiesExtras (allocated in wgpuSurfaceGetCapabilities).
    let mut chain = capabilities.nextInChain;
    while let Some(next) = chain.as_ref() {
        if next.sType == native::WGPUSType_SurfaceCapabilitiesExtras {
            let extras = &mut *(chain as *mut native::WGPUSurfaceCapabilitiesExtras);
            if !extras.formatCapabilities.is_null() && extras.formatCapabilityCount > 0 {
                drop(Vec::from_raw_parts(
                    extras.formatCapabilities,
                    extras.formatCapabilityCount,
                    extras.formatCapabilityCount,
                ));
                extras.formatCapabilities = std::ptr::null_mut();
                extras.formatCapabilityCount = 0;
            }
        }
        chain = next.next;
    }
}

// Texture methods

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureCreateView(
    texture: native::WGPUTexture,
    descriptor: Option<&native::WGPUTextureViewDescriptor>,
) -> native::WGPUTextureView {
    let texture = texture.as_ref().expect("invalid texture");

    let desc = match descriptor {
        Some(descriptor) => wgc::resource::TextureViewDescriptor {
            usage: follow_chain!(map_texture_view_usage((descriptor),
                WGPUSType_WgpuTextureUsageExtras => native::WGPUWgpuTextureUsageExtras)),
            label: string_view_into_label(descriptor.label),
            format: conv::map_texture_format(descriptor.format),
            dimension: conv::map_texture_view_dimension(descriptor.dimension),
            range: wgt::ImageSubresourceRange {
                aspect: conv::map_texture_aspect(descriptor.aspect)
                    .unwrap_or(wgt::TextureAspect::All),
                base_mip_level: descriptor.baseMipLevel,
                mip_level_count: match descriptor.mipLevelCount {
                    0 => panic!("invalid mipLevelCount"),
                    native::WGPU_MIP_LEVEL_COUNT_UNDEFINED => None,
                    _ => Some(descriptor.mipLevelCount),
                },
                base_array_layer: descriptor.baseArrayLayer,
                array_layer_count: match descriptor.arrayLayerCount {
                    0 => panic!("invalid arrayLayerCount"),
                    native::WGPU_ARRAY_LAYER_COUNT_UNDEFINED => None,
                    _ => Some(descriptor.arrayLayerCount),
                },
            },
            swizzle: follow_chain!(map_texture_view_swizzle((descriptor),
                WGPUSType_TextureComponentSwizzleDescriptor => native::WGPUTextureComponentSwizzleDescriptor)),
        },
        None => wgc::resource::TextureViewDescriptor::default(),
    };

    let texture_view = texture.raw.create_view(&desc);

    Arc::into_raw(Arc::new(WGPUTextureViewImpl { raw: texture_view }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureDestroy(texture: native::WGPUTexture) {
    let texture = texture.as_ref().expect("invalid texture");

    // Per spec, no error to report. Even calling destroy multiple times is valid.
    texture.raw.destroy();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetDepthOrArrayLayers(texture: native::WGPUTexture) -> u32 {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.size.depthOrArrayLayers
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetDimension(
    texture: native::WGPUTexture,
) -> native::WGPUTextureDimension {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.dimension
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetFormat(
    texture: native::WGPUTexture,
) -> native::WGPUTextureFormat {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.format
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetHeight(texture: native::WGPUTexture) -> u32 {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.size.height
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetMipLevelCount(texture: native::WGPUTexture) -> u32 {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.mip_level_count
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetSampleCount(texture: native::WGPUTexture) -> u32 {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.sample_count
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetTextureBindingViewDimension(
    texture: native::WGPUTexture,
) -> native::WGPUTextureViewDimension {
    let texture = texture.as_ref().expect("invalid texture");
    match texture.raw.texture_binding_view_dimension() {
        None => native::WGPUTextureViewDimension_Undefined,
        Some(wgt::TextureViewDimension::D1) => native::WGPUTextureViewDimension_1D,
        Some(wgt::TextureViewDimension::D2) => native::WGPUTextureViewDimension_2D,
        Some(wgt::TextureViewDimension::D2Array) => native::WGPUTextureViewDimension_2DArray,
        Some(wgt::TextureViewDimension::Cube) => native::WGPUTextureViewDimension_Cube,
        Some(wgt::TextureViewDimension::CubeArray) => native::WGPUTextureViewDimension_CubeArray,
        Some(wgt::TextureViewDimension::D3) => native::WGPUTextureViewDimension_3D,
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetUsage(
    texture: native::WGPUTexture,
) -> native::WGPUTextureUsage {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.usage
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetWidth(texture: native::WGPUTexture) -> u32 {
    let texture = texture.as_ref().expect("invalid texture");
    texture.data.size.width
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureGetNativeMetalTexture(
    texture: native::WGPUTexture,
) -> *mut c_void {
    #[cfg(all(any(target_os = "ios", target_os = "macos"), feature = "metal"))]
    {
        let texture = texture.as_ref().expect("invalid texture");
        let hal_texture = texture.raw.clone().as_hal::<hal::api::Metal>();
        if let Some(hal_texture) = hal_texture {
            return hal_texture.raw_handle() as *const _ as *mut c_void;
        }
        std::ptr::null_mut()
    }
    #[cfg(not(all(any(target_os = "ios", target_os = "macos"), feature = "metal")))]
    {
        let _ = texture;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureAddRef(texture: native::WGPUTexture) {
    assert!(!texture.is_null(), "invalid texture");
    Arc::increment_strong_count(texture);
}
#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuTextureRelease(texture: native::WGPUTexture) {
    assert!(!texture.is_null(), "invalid texture");
    Arc::decrement_strong_count(texture);
}

// TextureView methods

#[no_mangle]
pub unsafe extern "C" fn wgpuTextureViewAddRef(texture_view: native::WGPUTextureView) {
    assert!(!texture_view.is_null(), "invalid texture");
    Arc::increment_strong_count(texture_view);
}
#[no_mangle]
pub unsafe extern "C" fn wgpuTextureViewRelease(texture_view: native::WGPUTextureView) {
    assert!(!texture_view.is_null(), "invalid texture");
    Arc::decrement_strong_count(texture_view);
}

// wgpu.h functions

#[no_mangle]
pub unsafe extern "C" fn wgpuGenerateReport(
    instance: native::WGPUInstance,
    native_report: Option<&mut native::WGPUGlobalReport>,
) {
    let _ = instance.as_ref().expect("invalid instance");
    let native_report = native_report.expect("invalid return pointer \"native_report\"");
    // wgpu-core removed `generate_report` together with the resource registries
    // it counted (gfx-rs/wgpu 94b3c5ea3), so there is nothing left to report.
    // The symbol stays for ABI compatibility and fills the struct with zeros.
    log::warn!("wgpuGenerateReport: wgpu-core no longer tracks resource counts; reporting zeros");
    *native_report = std::mem::zeroed();
}

#[no_mangle]
pub extern "C" fn wgpuGetWgslLanguageFeatures() -> native::WGPUWgslLanguageFeatures {
    #[cfg(feature = "wgsl")]
    {
        use naga::front::wgsl::ImplementedLanguageExtension;
        ImplementedLanguageExtension::all().iter().copied().fold(
            native::WGPUWgslLanguageFeatures_None,
            |acc, ext| {
                acc | match ext {
                    ImplementedLanguageExtension::ReadOnlyAndReadWriteStorageTextures => {
                        native::WGPUWgslLanguageFeatures_ReadOnlyAndReadWriteStorageTextures
                    }
                    ImplementedLanguageExtension::Packed4x8IntegerDotProduct => {
                        native::WGPUWgslLanguageFeatures_Packed4x8IntegerDotProduct
                    }
                    ImplementedLanguageExtension::PointerCompositeAccess => {
                        native::WGPUWgslLanguageFeatures_PointerCompositeAccess
                    }
                    ImplementedLanguageExtension::ImmediateAddressSpace => {
                        native::WGPUWgslLanguageFeatures_ImmediateAddressSpace
                    }
                    ImplementedLanguageExtension::TextureAndSamplerLet => {
                        native::WGPUWgslLanguageFeatures_TextureAndSamplerLet
                    }
                }
            },
        )
    }
    #[cfg(not(feature = "wgsl"))]
    {
        native::WGPUWgslLanguageFeatures_None
    }
}

#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuQueueSubmitForIndex(
    queue: native::WGPUQueue,
    command_count: usize,
    commands: *const native::WGPUCommandBuffer,
) -> native::WGPUSubmissionIndex {
    let queue = queue.as_ref().expect("invalid queue");

    let command_buffers = make_slice(commands, command_count)
        .iter()
        .map(|command_buffer| {
            command_buffer
                .as_ref()
                .expect("invalid command buffer")
                .raw
                .clone()
        })
        .collect::<SmallVec<[_; 4]>>();

    // wgpu-core reports a failed submission itself.
    queue.raw.submit(&command_buffers).unwrap_or(0)
}

/// `timeout_ns`: max nanoseconds to wait when `wait` is true; `0` means no timeout.
#[no_mangle]
pub unsafe extern "C-unwind" fn wgpuDevicePoll(
    device: native::WGPUDevice,
    wait: native::WGPUBool,
    submission_index: Option<&native::WGPUSubmissionIndex>,
    timeout_ns: u64,
) -> native::WGPUNativePollStatus {
    let device = device.as_ref().expect("invalid device");

    let maintain = match wait != 0 {
        true => wgt::PollType::Wait {
            submission_index: submission_index.copied(),
            timeout: (timeout_ns != 0).then(|| std::time::Duration::from_nanos(timeout_ns)),
        },
        false => wgt::PollType::Poll,
    };

    match device.raw.poll(maintain) {
        Ok(wgt::PollStatus::QueueEmpty) => native::WGPUNativePollStatus_QueueEmpty,
        Ok(wgt::PollStatus::WaitSucceeded) => native::WGPUNativePollStatus_WaitSucceeded,
        Ok(wgt::PollStatus::Poll) => native::WGPUNativePollStatus_Poll,
        // Running out of time on a bounded wait is an expectable runtime
        // condition (the device and queue remain valid), not a fatal error.
        Err(wgc::device::WaitIdleError::Timeout) => native::WGPUNativePollStatus_Timeout,
        Err(cause) => {
            handle_error_fatal(cause, "wgpuDevicePoll");
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateShaderModulePassthrough(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUShaderModuleDescriptorPassthrough>,
) -> native::WGPUShaderModule {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");

    let desc_label = string_view_into_label(descriptor.label);

    let entry_points: Vec<wgt::PassthroughShaderEntryPoint<'_>> =
        make_slice(descriptor.entryPoints, descriptor.entryPointCount)
            .iter()
            .map(|ep| wgt::PassthroughShaderEntryPoint {
                name: Cow::Borrowed(string_view_into_str(ep.name).unwrap_or("")),
                workgroup_size: (ep.workgroupSizeX, ep.workgroupSizeY, ep.workgroupSizeZ),
            })
            .collect();

    let spirv = if descriptor.spirvSize > 0 {
        Some(Cow::Borrowed(make_slice(
            descriptor.spirv,
            descriptor.spirvSize as usize,
        )))
    } else {
        None
    };

    let dxil = if descriptor.dxilSize > 0 {
        Some(Cow::Borrowed(make_slice(
            descriptor.dxil,
            descriptor.dxilSize,
        )))
    } else {
        None
    };

    let metallib = if descriptor.metallibSize > 0 {
        Some(Cow::Borrowed(make_slice(
            descriptor.metallib,
            descriptor.metallibSize,
        )))
    } else {
        None
    };

    let desc = wgc::pipeline::ShaderModuleDescriptorPassthrough {
        label: desc_label,
        entry_points: Cow::Owned(entry_points),
        spirv,
        dxil,
        hlsl: string_view_into_str(descriptor.hlsl).map(Cow::Borrowed),
        metallib,
        msl: string_view_into_str(descriptor.msl).map(Cow::Borrowed),
        glsl: string_view_into_str(descriptor.glsl).map(Cow::Borrowed),
        wgsl: None,
    };

    // wgpu-core reports a creation error itself and keeps it as the module's compilation info.
    let shader_module = device.raw.create_shader_module_passthrough(&desc);
    let compilation_messages = shader_module
        .compilation_info()
        .messages
        .iter()
        .map(|message| {
            let (line_num, line_pos, offset, length) =
                message.location.map_or((0, 0, 0, 0), |location| {
                    (
                        location.line_number as u64,
                        location.line_position as u64,
                        location.offset as u64,
                        location.length as u64,
                    )
                });
            CompilationMessage {
                message: message.message.clone(),
                message_type: match message.message_type {
                    wgt::CompilationMessageType::Error => native::WGPUCompilationMessageType_Error,
                    wgt::CompilationMessageType::Warning => {
                        native::WGPUCompilationMessageType_Warning
                    }
                    wgt::CompilationMessageType::Info => native::WGPUCompilationMessageType_Info,
                },
                line_num,
                line_pos,
                offset,
                length,
            }
        })
        .collect();

    Arc::into_raw(Arc::new(WGPUShaderModuleImpl {
        raw: Some(shader_module),
        compilation_messages,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderSetImmediates(
    pass: native::WGPURenderPassEncoder,
    offset: u32,
    data: *const u8,
    size: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_immediates(offset, make_slice(data, size as usize));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderSetImmediates(
    pass: native::WGPUComputePassEncoder,
    offset: u32,
    data: *const u8,
    size: u32,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.set_immediates(offset, make_slice(data, size as usize));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderBundleEncoderSetImmediates(
    bundle: native::WGPURenderBundleEncoder,
    offset: u32,
    data: *const u8,
    size: u32,
) {
    let bundle = bundle.as_ref().expect("invalid render bundle");
    let encoder = bundle.encoder.as_mut().expect("invalid render bundle");
    let encoder = encoder.expect("invalid render bundle");
    let encoder = encoder.as_mut().unwrap();

    encoder.set_immediates(offset, make_slice(data, size as usize));
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawIndirect(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.multi_draw_indirect(buffer.clone(), offset, count);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawIndexedIndirect(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.multi_draw_indexed_indirect(buffer.clone(), offset, count);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawIndirectCount(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count_buffer: native::WGPUBuffer,
    count_buffer_offset: u64,
    max_count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let count_buffer = &count_buffer.as_ref().expect("invalid count buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.multi_draw_indirect_count(
        buffer.clone(),
        offset,
        count_buffer.clone(),
        count_buffer_offset,
        max_count,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawIndexedIndirectCount(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count_buffer: native::WGPUBuffer,
    count_buffer_offset: u64,
    max_count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let count_buffer = &count_buffer.as_ref().expect("invalid count buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.multi_draw_indexed_indirect_count(
        buffer.clone(),
        offset,
        count_buffer.clone(),
        count_buffer_offset,
        max_count,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDrawMeshTasks(
    pass: native::WGPURenderPassEncoder,
    group_count_x: u32,
    group_count_y: u32,
    group_count_z: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid render pass encoder");

    encoder.draw_mesh_tasks(group_count_x, group_count_y, group_count_z);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderDrawMeshTasksIndirect(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid render pass encoder");

    encoder.draw_mesh_tasks_indirect(buffer.clone(), offset);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawMeshTasksIndirect(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid render pass encoder");

    encoder.multi_draw_mesh_tasks_indirect(buffer.clone(), offset, count);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderMultiDrawMeshTasksIndirectCount(
    pass: native::WGPURenderPassEncoder,
    buffer: native::WGPUBuffer,
    offset: u64,
    count_buffer: native::WGPUBuffer,
    count_buffer_offset: u64,
    max_count: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let buffer = &buffer.as_ref().expect("invalid buffer").raw;
    let count_buffer = &count_buffer.as_ref().expect("invalid count buffer").raw;
    let encoder = pass.encoder.as_mut().expect("invalid render pass encoder");

    encoder.multi_draw_mesh_tasks_indirect_count(
        buffer.clone(),
        offset,
        count_buffer.clone(),
        count_buffer_offset,
        max_count,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderBeginPipelineStatisticsQuery(
    pass: native::WGPUComputePassEncoder,
    query_set: native::WGPUQuerySet,
    query_index: u32,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let query_set = &query_set.as_ref().expect("invalid query set").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.begin_pipeline_statistics_query(query_set.clone(), query_index);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderEndPipelineStatisticsQuery(
    pass: native::WGPUComputePassEncoder,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.end_pipeline_statistics_query();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderBeginPipelineStatisticsQuery(
    pass: native::WGPURenderPassEncoder,
    query_set: native::WGPUQuerySet,
    query_index: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let query_set = &query_set.as_ref().expect("invalid query set").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.begin_pipeline_statistics_query(query_set.clone(), query_index);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderEndPipelineStatisticsQuery(
    pass: native::WGPURenderPassEncoder,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.end_pipeline_statistics_query();
}

#[no_mangle]
pub unsafe extern "C" fn wgpuComputePassEncoderWriteTimestamp(
    pass: native::WGPUComputePassEncoder,
    query_set: native::WGPUQuerySet,
    query_index: u32,
) {
    let pass = pass.as_ref().expect("invalid compute pass");
    let query_set = &query_set.as_ref().expect("invalid query set").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.write_timestamp(query_set.clone(), query_index);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuRenderPassEncoderWriteTimestamp(
    pass: native::WGPURenderPassEncoder,
    query_set: native::WGPUQuerySet,
    query_index: u32,
) {
    let pass = pass.as_ref().expect("invalid render pass");
    let query_set = &query_set.as_ref().expect("invalid query set").raw;
    let encoder = pass.encoder.as_mut().expect("invalid compute pass encoder");

    encoder.write_timestamp(query_set.clone(), query_index);
}

// Blas methods

#[no_mangle]
pub unsafe extern "C" fn wgpuBlasAddRef(blas: native::WGPUBlas) {
    assert!(!blas.is_null(), "invalid blas");
    Arc::increment_strong_count(blas);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBlasRelease(blas: native::WGPUBlas) {
    assert!(!blas.is_null(), "invalid blas");
    Arc::decrement_strong_count(blas);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBlasGetHandle(blas: native::WGPUBlas) -> u64 {
    blas.as_ref().expect("invalid blas").handle.unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBlasPrepareCompactAsync(
    blas: native::WGPUBlas,
    callback_info: native::WGPUBlasCompactCallbackInfo,
) {
    let blas = blas.as_ref().expect("invalid blas");

    let closure: Option<wgc::resource::BlasCompactCallback> =
        callback_info.callback.map(|callback| {
            let userdata = new_userdata!(callback_info);
            let closure: wgc::resource::BlasCompactCallback = Box::new(move |result| {
                let success = result.is_ok() as native::WGPUBool;
                callback(success, userdata.get_1(), userdata.get_2());
            });
            closure
        });

    if let Err(cause) = blas.raw.prepare_compact_async(closure) {
        handle_error(
            blas.raw.device(),
            cause,
            None,
            "wgpuBlasPrepareCompactAsync",
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBlasReadyForCompaction(blas: native::WGPUBlas) -> native::WGPUBool {
    let blas = blas.as_ref().expect("invalid blas");
    blas.raw.ready_for_compaction().unwrap_or(false) as native::WGPUBool
}

// Tlas methods

#[no_mangle]
pub unsafe extern "C" fn wgpuTlasAddRef(tlas: native::WGPUTlas) {
    assert!(!tlas.is_null(), "invalid tlas");
    Arc::increment_strong_count(tlas);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuTlasRelease(tlas: native::WGPUTlas) {
    assert!(!tlas.is_null(), "invalid tlas");
    Arc::decrement_strong_count(tlas);
}

// Device methods (Blas/Tlas/InternalCounters)

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateBlas(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBlasDescriptor>,
    sizes: native::WGPUBlasSizeDescriptors,
) -> native::WGPUBlas {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid blas descriptor");

    let desc = wgc::resource::BlasDescriptor {
        label: string_view_into_label(descriptor.label),
        flags: map_acceleration_structure_flags(descriptor.flags),
        update_mode: map_acceleration_structure_update_mode(descriptor.updateMode),
    };

    // The geometry kind is inferred from which descriptor array is non-NULL,
    // mirroring the WGPUBindGroupEntry convention for mutually exclusive members.
    let has_triangles = !sizes.triangleDescriptors.is_null();
    let has_aabbs = !sizes.aabbDescriptors.is_null();
    let wgt_sizes = if has_triangles && !has_aabbs {
        let tri_descs = make_slice(sizes.triangleDescriptors, sizes.triangleDescriptorCount)
            .iter()
            .map(|sd| {
                // Preserve None vs Some(0) distinction for index_count:
                // C API uses 0 to mean "not provided" when format is undefined,
                // and format!=Undefined with count==0 means "format without count" (mismatch).
                let (index_format, index_count) =
                    if sd.indexFormat == native::WGPUIndexFormat_Undefined {
                        if sd.indexCount > 0 {
                            // count provided but no format — pass through for wgpu-core validation
                            (None, Some(sd.indexCount))
                        } else {
                            (None, None)
                        }
                    } else if sd.indexCount == 0 {
                        // format provided but no count — pass through for wgpu-core validation
                        (map_index_format(sd.indexFormat).ok(), None)
                    } else {
                        (map_index_format(sd.indexFormat).ok(), Some(sd.indexCount))
                    };
                wgt::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: map_vertex_format(sd.vertexFormat)
                        .expect("invalid vertex format for blas size"),
                    vertex_count: sd.vertexCount,
                    index_format,
                    index_count,
                    flags: map_acceleration_structure_geometry_flags(sd.flags),
                }
            })
            .collect();
        wgt::BlasGeometrySizeDescriptors::Triangles {
            descriptors: tri_descs,
        }
    } else if has_aabbs && !has_triangles {
        let aabb_descs = make_slice(sizes.aabbDescriptors, sizes.aabbDescriptorCount)
            .iter()
            .map(|sd| wgt::BlasAABBGeometrySizeDescriptor {
                primitive_count: sd.primitiveCount,
                flags: map_acceleration_structure_geometry_flags(sd.flags),
            })
            .collect();
        wgt::BlasGeometrySizeDescriptors::AABBs {
            descriptors: aabb_descs,
        }
    } else if has_triangles {
        panic!("WGPUBlasSizeDescriptors must not set both triangleDescriptors and aabbDescriptors");
    } else {
        panic!("WGPUBlasSizeDescriptors must set one of triangleDescriptors or aabbDescriptors");
    };

    let (blas, error) = device.raw.create_blas(&desc, wgt_sizes);
    if let Some(cause) = error {
        handle_error(&device.raw, cause, desc.label, "wgpuDeviceCreateBlas");
    }

    Arc::into_raw(Arc::new(WGPUBlasImpl {
        handle: blas.handle(),
        raw: blas,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateTlas(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUTlasDescriptor>,
) -> native::WGPUTlas {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid tlas descriptor");

    let desc = wgc::resource::TlasDescriptor {
        label: string_view_into_label(descriptor.label),
        max_instances: descriptor.maxInstances,
        flags: map_acceleration_structure_flags(descriptor.flags),
        update_mode: map_acceleration_structure_update_mode(descriptor.updateMode),
    };

    let (tlas, error) = device.raw.create_tlas(&desc);
    if let Some(cause) = error {
        handle_error(&device.raw, cause, desc.label, "wgpuDeviceCreateTlas");
    }

    Arc::into_raw(Arc::new(WGPUTlasImpl { raw: tlas }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceCreateExternalTexture(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUExternalTextureDescriptor>,
    planes: *const native::WGPUTextureView,
    plane_count: usize,
) -> native::WGPUExternalTexture {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid external texture descriptor");

    let format = match descriptor.format {
        native::WGPUExternalTextureFormat_Rgba => wgt::ExternalTextureFormat::Rgba,
        native::WGPUExternalTextureFormat_Nv12 => wgt::ExternalTextureFormat::Nv12,
        native::WGPUExternalTextureFormat_Yu12 => wgt::ExternalTextureFormat::Yu12,
        f => panic!("unknown WGPUExternalTextureFormat: {f}"),
    };

    let desc = wgc::resource::ExternalTextureDescriptor {
        label: string_view_into_label(descriptor.label),
        width: descriptor.width,
        height: descriptor.height,
        format,
        yuv_conversion_matrix: descriptor.yuvConversionMatrix,
        gamut_conversion_matrix: descriptor.gamutConversionMatrix,
        src_transfer_function: wgt::ExternalTextureTransferFunction {
            a: descriptor.srcTransferFunction.a,
            b: descriptor.srcTransferFunction.b,
            g: descriptor.srcTransferFunction.g,
            k: descriptor.srcTransferFunction.k,
        },
        dst_transfer_function: wgt::ExternalTextureTransferFunction {
            a: descriptor.dstTransferFunction.a,
            b: descriptor.dstTransferFunction.b,
            g: descriptor.dstTransferFunction.g,
            k: descriptor.dstTransferFunction.k,
        },
        sample_transform: descriptor.sampleTransform,
        load_transform: descriptor.loadTransform,
    };

    let planes: Vec<Arc<wgc::resource::TextureView>> = make_slice(planes, plane_count)
        .iter()
        .map(|tv| tv.as_ref().expect("invalid texture view plane").raw.clone())
        .collect();

    let external_texture = device.raw.create_external_texture(&desc, &planes);

    Arc::into_raw(Arc::new(WGPUExternalTextureImpl {
        raw: external_texture,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wgpuExternalTextureAddRef(et: native::WGPUExternalTexture) {
    assert!(!et.is_null(), "invalid external texture");
    Arc::increment_strong_count(et);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuExternalTextureRelease(et: native::WGPUExternalTexture) {
    assert!(!et.is_null(), "invalid external texture");
    Arc::decrement_strong_count(et);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetInternalCounters(
    device: native::WGPUDevice,
) -> native::WGPUInternalCounters {
    let device = device.as_ref().expect("invalid device");

    let counters = device.raw.get_internal_counters();
    let hal = &counters.hal;
    native::WGPUInternalCounters {
        hal: native::WGPUHalCounters {
            buffers: hal.buffers.read() as i64,
            textures: hal.textures.read() as i64,
            textureViews: hal.texture_views.read() as i64,
            bindGroups: hal.bind_groups.read() as i64,
            bindGroupLayouts: hal.bind_group_layouts.read() as i64,
            renderPipelines: hal.render_pipelines.read() as i64,
            computePipelines: hal.compute_pipelines.read() as i64,
            rayTracingPipelines: hal.ray_tracing_pipelines.read() as i64,
            pipelineLayouts: hal.pipeline_layouts.read() as i64,
            samplers: hal.samplers.read() as i64,
            commandEncoders: hal.command_encoders.read() as i64,
            shaderModules: hal.shader_modules.read() as i64,
            querySets: hal.query_sets.read() as i64,
            fences: hal.fences.read() as i64,
            bufferMemory: hal.buffer_memory.read() as i64,
            textureMemory: hal.texture_memory.read() as i64,
            accelerationStructureMemory: hal.acceleration_structure_memory.read() as i64,
            memoryAllocations: hal.memory_allocations.read() as i64,
        },
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetAllocatorReport(
    device: native::WGPUDevice,
) -> native::WGPUAllocatorReport {
    let device = device.as_ref().expect("invalid device");

    match device.raw.generate_allocator_report() {
        None => native::WGPUAllocatorReport {
            available: 0,
            allocations: std::ptr::null_mut(),
            allocationCount: 0,
            blocks: std::ptr::null_mut(),
            blockCount: 0,
            totalAllocatedBytes: 0,
            totalReservedBytes: 0,
        },
        Some(report) => {
            let allocations: Vec<native::WGPUAllocationReport> = report
                .allocations
                .iter()
                .map(|a| native::WGPUAllocationReport {
                    name: utils::str_into_owned_string_view(&a.name),
                    offset: a.offset,
                    size: a.size,
                })
                .collect();
            let blocks: Vec<native::WGPUMemoryBlockReport> = report
                .blocks
                .iter()
                .map(|b| native::WGPUMemoryBlockReport {
                    size: b.size,
                    allocationStart: b.allocations.start,
                    allocationEnd: b.allocations.end,
                })
                .collect();

            let alloc_count = allocations.len();
            let block_count = blocks.len();
            let alloc_ptr = Box::into_raw(allocations.into_boxed_slice()).cast();
            let block_ptr = Box::into_raw(blocks.into_boxed_slice()).cast();

            native::WGPUAllocatorReport {
                available: 1,
                allocations: alloc_ptr,
                allocationCount: alloc_count,
                blocks: block_ptr,
                blockCount: block_count,
                totalAllocatedBytes: report.total_allocated_bytes,
                totalReservedBytes: report.total_reserved_bytes,
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuAllocatorReportFreeMembers(report: native::WGPUAllocatorReport) {
    if !report.allocations.is_null() && report.allocationCount > 0 {
        let slice = std::slice::from_raw_parts(report.allocations, report.allocationCount);
        for alloc in slice {
            utils::drop_string_view(alloc.name);
        }
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            report.allocations,
            report.allocationCount,
        )));
    }
    if !report.blocks.is_null() && report.blockCount > 0 {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            report.blocks,
            report.blockCount,
        )));
    }
}

// Queue methods (compact blas)

#[no_mangle]
pub unsafe extern "C" fn wgpuQueueCompactBlas(
    queue: native::WGPUQueue,
    blas: native::WGPUBlas,
) -> native::WGPUBlas {
    let queue = queue.as_ref().expect("invalid queue");
    let blas = blas.as_ref().expect("invalid blas");

    let (new_blas, error) = queue.raw.compact_blas(&blas.raw);
    if let Some(cause) = error {
        handle_error(blas.raw.device(), cause, None, "wgpuQueueCompactBlas");
    }

    Arc::into_raw(Arc::new(WGPUBlasImpl {
        handle: new_blas.handle(),
        raw: new_blas,
    }))
}

// CommandEncoder acceleration structure methods

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderMarkAccelerationStructuresBuilt(
    encoder: native::WGPUCommandEncoder,
    blas_count: usize,
    blases: *const native::WGPUBlas,
    tlas_count: usize,
    tlases: *const native::WGPUTlas,
) {
    let encoder = encoder.as_ref().expect("invalid command encoder");

    let blases: Vec<Arc<wgc::resource::Blas>> = make_slice(blases, blas_count)
        .iter()
        .map(|b| b.as_ref().expect("invalid blas in mark built").raw.clone())
        .collect();
    let tlases: Vec<Arc<wgc::resource::Tlas>> = make_slice(tlases, tlas_count)
        .iter()
        .map(|t| t.as_ref().expect("invalid tlas in mark built").raw.clone())
        .collect();

    encoder
        .raw
        .mark_acceleration_structures_built(&blases, &tlases);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuCommandEncoderBuildAccelerationStructures(
    encoder: native::WGPUCommandEncoder,
    blas_entry_count: usize,
    blas_entries: *const native::WGPUBlasBuildEntry,
    tlas_pkg_count: usize,
    tlas_pkgs: *const native::WGPUTlasPackage,
) {
    let encoder = encoder.as_ref().expect("invalid command encoder");

    let blas_raw = make_slice(blas_entries, blas_entry_count);
    let tlas_raw = make_slice(tlas_pkgs, tlas_pkg_count);

    // Pre-allocate triangle size descriptors (empty for non-triangle entries).
    let tri_size_storage: Vec<Vec<wgt::BlasTriangleGeometrySizeDescriptor>> = blas_raw
        .iter()
        .map(|entry| {
            if entry.geometryKind != native::WGPUBlasGeometryKind_Triangles {
                return Vec::new();
            }
            make_slice(entry.triangleGeometries, entry.triangleGeometryCount)
                .iter()
                .map(|tg| {
                    let sd = tg.size.as_ref().expect("invalid tri size descriptor");
                    let (index_format, index_count) =
                        if sd.indexFormat == native::WGPUIndexFormat_Undefined {
                            if sd.indexCount > 0 {
                                (None, Some(sd.indexCount))
                            } else {
                                (None, None)
                            }
                        } else if sd.indexCount == 0 {
                            (map_index_format(sd.indexFormat).ok(), None)
                        } else {
                            (map_index_format(sd.indexFormat).ok(), Some(sd.indexCount))
                        };
                    wgt::BlasTriangleGeometrySizeDescriptor {
                        vertex_format: map_vertex_format(sd.vertexFormat)
                            .expect("invalid vertex format in build entry"),
                        vertex_count: sd.vertexCount,
                        index_format,
                        index_count,
                        flags: map_acceleration_structure_geometry_flags(sd.flags),
                    }
                })
                .collect()
        })
        .collect();

    // Pre-allocate AABB size descriptors (empty for non-AABB entries).
    let aabb_size_storage: Vec<Vec<wgt::BlasAABBGeometrySizeDescriptor>> = blas_raw
        .iter()
        .map(|entry| {
            if entry.geometryKind != native::WGPUBlasGeometryKind_AABBs {
                return Vec::new();
            }
            make_slice(entry.aabbGeometries, entry.aabbGeometryCount)
                .iter()
                .map(|ag| {
                    let sd = ag.size.as_ref().expect("invalid aabb size descriptor");
                    wgt::BlasAABBGeometrySizeDescriptor {
                        primitive_count: sd.primitiveCount,
                        flags: map_acceleration_structure_geometry_flags(sd.flags),
                    }
                })
                .collect()
        })
        .collect();

    let blas_iter = blas_raw
        .iter()
        .zip(tri_size_storage.iter())
        .zip(aabb_size_storage.iter())
        .map(|((entry, tri_sizes), aabb_sizes)| {
            let blas = entry
                .blas
                .as_ref()
                .expect("invalid blas in build entry")
                .raw
                .clone();
            let geometries = if entry.geometryKind == native::WGPUBlasGeometryKind_Triangles {
                let tg_raw = make_slice(entry.triangleGeometries, entry.triangleGeometryCount);
                let tgs: Vec<wgc::ray_tracing::BlasTriangleGeometry<'_>> = tg_raw
                    .iter()
                    .zip(tri_sizes.iter())
                    .map(|(tg, size)| wgc::ray_tracing::BlasTriangleGeometry {
                        size,
                        vertex_buffer: tg
                            .vertexBuffer
                            .as_ref()
                            .expect("invalid vertex buffer")
                            .raw
                            .clone(),
                        index_buffer: tg.indexBuffer.as_ref().map(|b| b.raw.clone()),
                        transform_buffer: tg.transformBuffer.as_ref().map(|b| b.raw.clone()),
                        first_vertex: tg.firstVertex,
                        vertex_stride: tg.vertexStride,
                        first_index: if tg.indexBuffer.is_null() {
                            None
                        } else {
                            Some(tg.firstIndex)
                        },
                        transform_buffer_offset: if tg.transformBuffer.is_null() {
                            None
                        } else {
                            Some(tg.transformBufferOffset)
                        },
                    })
                    .collect();
                wgc::ray_tracing::BlasGeometries::TriangleGeometries(Box::new(tgs.into_iter()))
            } else if entry.geometryKind == native::WGPUBlasGeometryKind_AABBs {
                let ag_raw = make_slice(entry.aabbGeometries, entry.aabbGeometryCount);
                let ags: Vec<wgc::ray_tracing::BlasAabbGeometry<'_>> = ag_raw
                    .iter()
                    .zip(aabb_sizes.iter())
                    .map(|(ag, size)| wgc::ray_tracing::BlasAabbGeometry {
                        size,
                        stride: ag.stride,
                        aabb_buffer: ag
                            .aabbBuffer
                            .as_ref()
                            .expect("invalid aabb buffer")
                            .raw
                            .clone(),
                        primitive_offset: ag.primitiveOffset,
                    })
                    .collect();
                wgc::ray_tracing::BlasGeometries::AabbGeometries(Box::new(ags.into_iter()))
            } else {
                panic!("unknown WGPUBlasGeometryKind: {}", entry.geometryKind)
            };
            wgc::ray_tracing::BlasBuildEntry { blas, geometries }
        });

    let tlases: Vec<wgc::ray_tracing::ArcTlasPackage> = tlas_raw
        .iter()
        .map(|pkg| {
            let tlas = pkg
                .tlas
                .as_ref()
                .expect("invalid tlas in package")
                .raw
                .clone();
            let instances = make_slice(pkg.instances, pkg.instanceCount)
                .iter()
                .map(|inst| {
                    inst.blas
                        .as_ref()
                        .map(|blas| wgc::ray_tracing::ArcTlasInstance {
                            blas: blas.raw.clone(),
                            transform: inst.transform,
                            custom_data: inst.customData,
                            mask: inst.mask,
                            // WGPUTlasInstance has no intersection index; 0 is wgpu's default.
                            intersection_index: 0,
                            flags: wgt::AccelerationStructureInstanceFlags::empty(),
                        })
                })
                .collect();
            wgc::ray_tracing::ArcTlasPackage {
                tlas,
                instances,
                lowest_unmodified: pkg.lowestUnmodified,
            }
        })
        .collect();

    encoder.raw.build_acceleration_structures(blas_iter, tlases);
}

#[no_mangle]
pub unsafe extern "C" fn wgpuBufferGetMapState(
    buffer: native::WGPUBuffer,
) -> native::WGPUBufferMapState {
    let buffer = buffer.as_ref().expect("invalid buffer");
    buffer.map_state.load(atomic::Ordering::SeqCst) as native::WGPUBufferMapState
}

#[no_mangle]
pub unsafe extern "C" fn wgpuDeviceGetAdapterInfo(
    device: native::WGPUDevice,
    adapter_info: Option<&mut native::WGPUAdapterInfo>,
) -> native::WGPUStatus {
    let device = device.as_ref().expect("invalid device");
    let info = adapter_info.expect("invalid return pointer \"adapterInfo\"");

    let result = device.raw.adapter_info();

    info.vendor = utils::str_into_owned_string_view(&result.driver);
    info.architecture = EMPTY_STRING;
    info.device = utils::str_into_owned_string_view(&result.name);
    info.description = utils::str_into_owned_string_view(&result.driver_info);
    info.backendType = map_backend_type(result.backend);
    info.adapterType = map_adapter_type(result.device_type);
    info.vendorID = result.vendor;
    info.deviceID = result.device;
    info.subgroupMaxSize = result.subgroup_max_size;
    info.subgroupMinSize = result.subgroup_min_size;

    if let Some(extras) = adapter_info_extras_mut(info) {
        extras.transientSavesMemory = conv::optional_bool_to_native(result.transient_saves_memory);
        extras.devicePciBusId = utils::str_into_owned_string_view(&result.device_pci_bus_id);
    }

    native::WGPUStatus_Success
}

fn wgsl_feature_name_to_native_bit(
    feature: native::WGPUWGSLLanguageFeatureName,
) -> native::WGPUWgslLanguageFeatures {
    match feature {
        native::WGPUWGSLLanguageFeatureName_ReadonlyAndReadwriteStorageTextures => {
            native::WGPUWgslLanguageFeatures_ReadOnlyAndReadWriteStorageTextures
        }
        native::WGPUWGSLLanguageFeatureName_Packed4x8IntegerDotProduct => {
            native::WGPUWgslLanguageFeatures_Packed4x8IntegerDotProduct
        }
        native::WGPUWGSLLanguageFeatureName_PointerCompositeAccess => {
            native::WGPUWgslLanguageFeatures_PointerCompositeAccess
        }
        _ => native::WGPUWgslLanguageFeatures_None,
    }
}

#[no_mangle]
pub unsafe extern "C" fn wgpuInstanceGetWGSLLanguageFeatures(
    _instance: native::WGPUInstance,
    features: *mut native::WGPUSupportedWGSLLanguageFeatures,
) {
    let features = features.as_mut().expect("invalid features pointer");
    let bitmask = wgpuGetWgslLanguageFeatures();

    let candidates: &[native::WGPUWGSLLanguageFeatureName] = &[
        native::WGPUWGSLLanguageFeatureName_ReadonlyAndReadwriteStorageTextures,
        native::WGPUWGSLLanguageFeatureName_Packed4x8IntegerDotProduct,
        native::WGPUWGSLLanguageFeatureName_PointerCompositeAccess,
    ];

    let supported: Vec<native::WGPUWGSLLanguageFeatureName> = candidates
        .iter()
        .copied()
        .filter(|&f| (bitmask & wgsl_feature_name_to_native_bit(f)) != 0)
        .collect();

    let boxed = supported.into_boxed_slice();
    features.featureCount = boxed.len();
    features.features = Box::into_raw(boxed) as *const _;
}

#[no_mangle]
pub extern "C" fn wgpuInstanceHasWGSLLanguageFeature(
    _instance: native::WGPUInstance,
    feature: native::WGPUWGSLLanguageFeatureName,
) -> native::WGPUBool {
    let bitmask = wgpuGetWgslLanguageFeatures();
    let bit = wgsl_feature_name_to_native_bit(feature);
    (bit != native::WGPUWgslLanguageFeatures_None && (bitmask & bit) != 0) as native::WGPUBool
}

#[no_mangle]
pub unsafe extern "C" fn wgpuSupportedWGSLLanguageFeaturesFreeMembers(
    features: native::WGPUSupportedWGSLLanguageFeatures,
) {
    if !features.features.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            features.features as *mut native::WGPUWGSLLanguageFeatureName,
            features.featureCount,
        )));
    }
}

// wgpu-core does not expose a set-label API for these resource types, so these are permanent no-ops.
#[no_mangle]
pub extern "C" fn wgpuBindGroupSetLabel(
    _bind_group: native::WGPUBindGroup,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuBindGroupLayoutSetLabel(
    _bind_group_layout: native::WGPUBindGroupLayout,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuBufferSetLabel(_buffer: native::WGPUBuffer, _label: native::WGPUStringView) {}

#[no_mangle]
pub extern "C" fn wgpuCommandBufferSetLabel(
    _command_buffer: native::WGPUCommandBuffer,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuCommandEncoderSetLabel(
    _command_encoder: native::WGPUCommandEncoder,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuComputePassEncoderSetLabel(
    _compute_pass_encoder: native::WGPUComputePassEncoder,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuComputePipelineSetLabel(
    _compute_pipeline: native::WGPUComputePipeline,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuDeviceSetLabel(_device: native::WGPUDevice, _label: native::WGPUStringView) {}

#[no_mangle]
pub extern "C" fn wgpuPipelineLayoutSetLabel(
    _pipeline_layout: native::WGPUPipelineLayout,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuQuerySetSetLabel(
    _query_set: native::WGPUQuerySet,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuQueueSetLabel(_queue: native::WGPUQueue, _label: native::WGPUStringView) {}

#[no_mangle]
pub extern "C" fn wgpuRenderBundleSetLabel(
    _render_bundle: native::WGPURenderBundle,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuRenderBundleEncoderSetLabel(
    _render_bundle_encoder: native::WGPURenderBundleEncoder,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuRenderPassEncoderSetLabel(
    _render_pass_encoder: native::WGPURenderPassEncoder,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuRenderPipelineSetLabel(
    _render_pipeline: native::WGPURenderPipeline,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuSamplerSetLabel(
    _sampler: native::WGPUSampler,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuShaderModuleSetLabel(
    _shader_module: native::WGPUShaderModule,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuSurfaceSetLabel(
    _surface: native::WGPUSurface,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuTextureSetLabel(
    _texture: native::WGPUTexture,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub extern "C" fn wgpuTextureViewSetLabel(
    _texture_view: native::WGPUTextureView,
    _label: native::WGPUStringView,
) {
}

#[no_mangle]
pub unsafe extern "C" fn wgpuExternalTextureSetLabel(
    _et: native::WGPUExternalTexture,
    _label: native::WGPUStringView,
) {
}
