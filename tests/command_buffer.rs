//! Tests that drive the C API on every adapter found, and pass where there is none.
//!
//! Run them with `cargo test`; `cargo test -- --nocapture` names each adapter tested.

use std::{ffi::c_void, ptr, sync::Mutex as StdMutex};
use wgpu_native::{native, utils::string_view_into_str, *};

/// A device on one adapter, with the validation errors it reported.
struct Gpu {
    instance: native::WGPUInstance,
    adapter: native::WGPUAdapter,
    device: native::WGPUDevice,
    queue: native::WGPUQueue,
    errors: Box<StdMutex<Vec<String>>>,
}

impl Gpu {
    /// Runs `test` on a device of each adapter that `backends` enumerates, in turn.
    fn for_each_adapter(backends: native::WGPUInstanceBackend, test: impl Fn(&Gpu)) {
        unsafe {
            let instance = wgpuCreateInstance(None);
            let options = native::WGPUInstanceEnumerateAdapterOptions {
                nextInChain: ptr::null(),
                backends,
            };
            let count = wgpuInstanceEnumerateAdapters(instance, Some(&options), ptr::null_mut());
            let mut adapters = vec![ptr::null(); count];
            wgpuInstanceEnumerateAdapters(instance, Some(&options), adapters.as_mut_ptr());
            if adapters.is_empty() {
                println!("no adapter found");
            }
            for adapter in adapters {
                println!("adapter: {}", describe_adapter(adapter));
                wgpuInstanceAddRef(instance);
                let gpu = Gpu::new(instance, adapter);
                test(&gpu);
                gpu.assert_no_errors();
            }
            wgpuInstanceRelease(instance);
        }
    }

    unsafe fn new(instance: native::WGPUInstance, adapter: native::WGPUAdapter) -> Gpu {
        unsafe extern "C" fn device_received(
            status: native::WGPURequestDeviceStatus,
            device: native::WGPUDevice,
            message: native::WGPUStringView,
            userdata: *mut c_void,
            _: *mut c_void,
        ) {
            assert_eq!(
                status,
                native::WGPURequestDeviceStatus_Success,
                "requesting a device failed: {:?}",
                string_view_into_str(message)
            );
            *(userdata as *mut native::WGPUDevice) = device;
        }
        unsafe extern "C" fn error_reported(
            _: *const native::WGPUDevice,
            _: native::WGPUErrorType,
            message: native::WGPUStringView,
            userdata: *mut c_void,
            _: *mut c_void,
        ) {
            let errors = &*(userdata as *const StdMutex<Vec<String>>);
            let message = string_view_into_str(message).unwrap_or_default();
            errors.lock().unwrap().push(message.to_owned());
        }

        let errors = Box::new(StdMutex::new(Vec::new()));
        let mut descriptor: native::WGPUDeviceDescriptor = std::mem::zeroed();
        descriptor.uncapturedErrorCallbackInfo.callback = Some(error_reported);
        descriptor.uncapturedErrorCallbackInfo.userdata1 = &*errors as *const _ as *mut c_void;
        let mut device: native::WGPUDevice = ptr::null();
        let mut callback_info: native::WGPURequestDeviceCallbackInfo = std::mem::zeroed();
        callback_info.mode = native::WGPUCallbackMode_AllowProcessEvents;
        callback_info.callback = Some(device_received);
        callback_info.userdata1 = &mut device as *mut _ as *mut c_void;
        wgpuAdapterRequestDevice(adapter, Some(&descriptor), callback_info);
        assert!(!device.is_null(), "no device was received");
        Gpu {
            instance,
            adapter,
            device,
            queue: wgpuDeviceGetQueue(device),
            errors,
        }
    }

    fn assert_no_errors(&self) {
        let errors = self.errors.lock().unwrap();
        assert!(errors.is_empty(), "validation errors: {errors:#?}");
    }

    /// Returns how many command buffers the instance still holds for the user.
    fn command_buffers_kept(&self) -> usize {
        unsafe {
            let mut report: native::WGPUGlobalReport = std::mem::zeroed();
            wgpuGenerateReport(self.instance, Some(&mut report));
            report.hub.commandBuffers.numKeptFromUser
        }
    }

    /// Returns a finished command buffer that clears `view`.
    unsafe fn record_clear(&self, view: native::WGPUTextureView) -> native::WGPUCommandBuffer {
        let encoder = wgpuDeviceCreateCommandEncoder(self.device, None);
        let mut attachment: native::WGPURenderPassColorAttachment = std::mem::zeroed();
        attachment.view = view;
        attachment.depthSlice = native::WGPU_DEPTH_SLICE_UNDEFINED;
        attachment.loadOp = native::WGPULoadOp_Clear;
        attachment.storeOp = native::WGPUStoreOp_Store;
        let mut descriptor: native::WGPURenderPassDescriptor = std::mem::zeroed();
        descriptor.colorAttachmentCount = 1;
        descriptor.colorAttachments = &attachment;
        let pass = wgpuCommandEncoderBeginRenderPass(encoder, Some(&descriptor));
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
        let command_buffer = wgpuCommandEncoderFinish(encoder, None);
        wgpuCommandEncoderRelease(encoder);
        command_buffer
    }

    /// Returns a 4×4 texture the GPU can draw to, and a view of it.
    unsafe fn create_target(&self) -> (native::WGPUTexture, native::WGPUTextureView) {
        let mut descriptor: native::WGPUTextureDescriptor = std::mem::zeroed();
        descriptor.usage = native::WGPUTextureUsage_RenderAttachment;
        descriptor.dimension = native::WGPUTextureDimension_2D;
        descriptor.size = native::WGPUExtent3D {
            width: 4,
            height: 4,
            depthOrArrayLayers: 1,
        };
        descriptor.format = native::WGPUTextureFormat_RGBA8Unorm;
        descriptor.mipLevelCount = 1;
        descriptor.sampleCount = 1;
        let texture = wgpuDeviceCreateTexture(self.device, Some(&descriptor));
        (texture, wgpuTextureCreateView(texture, None))
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            wgpuQueueRelease(self.queue);
            wgpuDeviceRelease(self.device);
            wgpuAdapterRelease(self.adapter);
            wgpuInstanceRelease(self.instance);
        }
    }
}

unsafe fn describe_adapter(adapter: native::WGPUAdapter) -> String {
    let mut info: native::WGPUAdapterInfo = std::mem::zeroed();
    wgpuAdapterGetInfo(adapter, Some(&mut info));
    let backend = match info.backendType {
        native::WGPUBackendType_D3D12 => "D3D12",
        native::WGPUBackendType_Metal => "Metal",
        native::WGPUBackendType_Vulkan => "Vulkan",
        _ => "other backend",
    };
    let adapter_type = match info.adapterType {
        native::WGPUAdapterType_DiscreteGPU => "discrete GPU",
        native::WGPUAdapterType_IntegratedGPU => "integrated GPU",
        native::WGPUAdapterType_CPU => "CPU",
        _ => "unknown type",
    };
    let description = format!(
        "{} ({backend}, {adapter_type})",
        string_view_into_str(info.device).unwrap_or_default(),
    );
    wgpuAdapterInfoFreeMembers(info);
    description
}

#[test]
fn command_buffer_released_without_submit_is_freed() {
    Gpu::for_each_adapter(native::WGPUInstanceBackend_Primary, |gpu| unsafe {
        let (texture, view) = gpu.create_target();
        let command_buffer = gpu.record_clear(view);
        assert_eq!(gpu.command_buffers_kept(), 1);
        wgpuCommandBufferRelease(command_buffer);
        assert_eq!(gpu.command_buffers_kept(), 0);
        wgpuTextureViewRelease(view);
        wgpuTextureRelease(texture);
    });
}

#[test]
fn command_buffer_released_after_submit_is_freed() {
    Gpu::for_each_adapter(native::WGPUInstanceBackend_Primary, |gpu| unsafe {
        let (texture, view) = gpu.create_target();
        let command_buffer = gpu.record_clear(view);
        wgpuQueueSubmit(gpu.queue, 1, &command_buffer);
        wgpuCommandBufferRelease(command_buffer);
        assert_eq!(gpu.command_buffers_kept(), 0);
        wgpuDevicePoll(gpu.device, true, None);
        wgpuTextureViewRelease(view);
        wgpuTextureRelease(texture);
    });
}

/// A hidden top-level window, for a surface.
#[cfg(windows)]
struct Window {
    handle: *mut c_void,
    module: *mut c_void,
}

#[cfg(windows)]
impl Window {
    fn new() -> Window {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        }
        #[link(name = "user32")]
        extern "system" {
            fn CreateWindowExW(
                extended_style: u32,
                class_name: *const u16,
                window_name: *const u16,
                style: u32,
                x: i32,
                y: i32,
                width: i32,
                height: i32,
                parent: *mut c_void,
                menu: *mut c_void,
                instance: *mut c_void,
                parameter: *mut c_void,
            ) -> *mut c_void;
        }
        const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
        // STATIC is a class every process has, so nothing is registered.
        let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
        unsafe {
            let module = GetModuleHandleW(ptr::null());
            let handle = CreateWindowExW(
                0,
                class_name.as_ptr(),
                ptr::null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                64,
                64,
                ptr::null_mut(),
                ptr::null_mut(),
                module,
                ptr::null_mut(),
            );
            assert!(!handle.is_null(), "CreateWindowExW failed");
            Window { handle, module }
        }
    }
}

#[cfg(windows)]
impl Drop for Window {
    fn drop(&mut self) {
        #[link(name = "user32")]
        extern "system" {
            fn DestroyWindow(window: *mut c_void) -> i32;
        }
        unsafe { DestroyWindow(self.handle) };
    }
}

/// On DX12 the surface's back buffer stays referenced by a leaked command buffer,
/// so resizing it fails, and the configure after it panics.
#[cfg(windows)]
#[test]
fn surface_configures_after_command_buffer_released_without_submit() {
    unsafe fn configure(gpu: &Gpu, surface: native::WGPUSurface, size: u32) {
        let mut configuration: native::WGPUSurfaceConfiguration = std::mem::zeroed();
        configuration.device = gpu.device;
        configuration.format = native::WGPUTextureFormat_BGRA8Unorm;
        configuration.usage = native::WGPUTextureUsage_RenderAttachment;
        configuration.width = size;
        configuration.height = size;
        configuration.presentMode = native::WGPUPresentMode_Fifo;
        wgpuSurfaceConfigure(surface, Some(&configuration));
    }
    /// Returns the texture to draw this frame to, and a view of it.
    unsafe fn acquire(
        surface: native::WGPUSurface,
    ) -> (native::WGPUTexture, native::WGPUTextureView) {
        let mut surface_texture: native::WGPUSurfaceTexture = std::mem::zeroed();
        wgpuSurfaceGetCurrentTexture(surface, Some(&mut surface_texture));
        assert_eq!(
            surface_texture.status,
            native::WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal
        );
        let texture = surface_texture.texture;
        (texture, wgpuTextureCreateView(texture, None))
    }

    Gpu::for_each_adapter(native::WGPUInstanceBackend_DX12, |gpu| unsafe {
        let window = Window::new();
        let mut source = native::WGPUSurfaceSourceWindowsHWND {
            chain: native::WGPUChainedStruct {
                next: ptr::null_mut(),
                sType: native::WGPUSType_SurfaceSourceWindowsHWND,
            },
            hinstance: window.module,
            hwnd: window.handle,
        };
        let mut descriptor: native::WGPUSurfaceDescriptor = std::mem::zeroed();
        descriptor.nextInChain = &mut source.chain;
        let surface = wgpuInstanceCreateSurface(gpu.instance, Some(&descriptor));
        configure(gpu, surface, 64);

        let (texture, view) = acquire(surface);
        let command_buffer = gpu.record_clear(view);
        wgpuCommandBufferRelease(command_buffer);
        wgpuTextureViewRelease(view);
        wgpuSurfacePresent(surface);
        wgpuTextureRelease(texture);

        configure(gpu, surface, 128);
        let (texture, view) = acquire(surface);
        let command_buffer = gpu.record_clear(view);
        wgpuQueueSubmit(gpu.queue, 1, &command_buffer);
        wgpuCommandBufferRelease(command_buffer);
        wgpuTextureViewRelease(view);
        wgpuSurfacePresent(surface);
        wgpuTextureRelease(texture);

        wgpuDevicePoll(gpu.device, true, None);
        wgpuSurfaceUnconfigure(surface);
        wgpuSurfaceRelease(surface);
    });
}
