// Device loss tests: each case loses the device on purpose, then calls one
// entry point a loss can reach, and checks that the process survives, that
// the device-lost callback runs once with reason Unknown, and that no
// uncaptured error is reported. The `destroy` case loses it with
// wgpuDeviceDestroy instead, and expects reason Destroyed.
//
// Usage: device_lost <vulkan|dx12> <default|fallback> <case> [layer library]
//
// The loss is made by the Vulkan layer in `layer/` on Vulkan, and by
// ID3D12Device5::RemoveDevice on DX12. Exit code 77 means skipped.

#include "wgpu.h"
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define GLFW_INCLUDE_NONE
#include <GLFW/glfw3.h>
#include <GLFW/glfw3native.h>

#if defined(_WIN32)
#define COBJMACROS
#include <crtdbg.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <windows.h>
#else
#include <dlfcn.h>
#endif

#define SKIP 77

typedef struct observed {
  int lost_count;
  WGPUDeviceLostReason lost_reason;
  int uncaptured_count;
} observed;

typedef struct context {
  const char *backend;
  WGPUInstance instance;
  GLFWwindow *window;
  WGPUSurface surface;
  WGPUSurfaceConfiguration surface_config;
  WGPUSurfaceTexture held;
  WGPUAdapter adapter;
  WGPUDevice device;
  WGPUQueue queue;
  observed seen;
} context;

static bool failed;

#define EXPECT(condition)                                                      \
  do {                                                                         \
    if (!(condition)) {                                                        \
      fprintf(stderr, "%s:%d: expected %s\n", __FILE__, __LINE__, #condition); \
      failed = true;                                                           \
    }                                                                          \
  } while (0)

static void print_string_view(const char *prefix, WGPUStringView message) {
  printf("%s%.*s\n", prefix, (int)message.length, message.data);
}

static void handle_device_lost(WGPUDevice const *device,
                               WGPUDeviceLostReason reason,
                               WGPUStringView message, void *userdata1,
                               void *userdata2) {
  (void)device;
  (void)userdata2;
  observed *seen = userdata1;
  seen->lost_count++;
  seen->lost_reason = reason;
  printf("device lost, reason %d: ", (int)reason);
  print_string_view("", message);
}

static void handle_uncaptured_error(WGPUDevice const *device,
                                    WGPUErrorType type, WGPUStringView message,
                                    void *userdata1, void *userdata2) {
  (void)device;
  (void)userdata2;
  observed *seen = userdata1;
  seen->uncaptured_count++;
  printf("uncaptured error, type %d: ", (int)type);
  print_string_view("", message);
}

static void handle_request_adapter(WGPURequestAdapterStatus status,
                                   WGPUAdapter adapter, WGPUStringView message,
                                   void *userdata1, void *userdata2) {
  (void)userdata2;
  if (status != WGPURequestAdapterStatus_Success)
    print_string_view("no adapter: ", message);
  *(WGPUAdapter *)userdata1 = adapter;
}

static void handle_request_device(WGPURequestDeviceStatus status,
                                  WGPUDevice device, WGPUStringView message,
                                  void *userdata1, void *userdata2) {
  (void)userdata2;
  if (status != WGPURequestDeviceStatus_Success)
    print_string_view("no device: ", message);
  *(WGPUDevice *)userdata1 = device;
}

static WGPUSurface create_surface(WGPUInstance instance, GLFWwindow *window) {
#if defined(_WIN32)
  WGPUSurfaceSourceWindowsHWND source = {
      .chain.sType = WGPUSType_SurfaceSourceWindowsHWND,
      .hinstance = GetModuleHandle(NULL),
      .hwnd = glfwGetWin32Window(window),
  };
#elif defined(__APPLE__)
  (void)instance;
  (void)window;
  return NULL;
#else
  WGPUSurfaceSourceXlibWindow source = {
      .chain.sType = WGPUSType_SurfaceSourceXlibWindow,
      .display = glfwGetX11Display(),
      .window = glfwGetX11Window(window),
  };
#endif
#if !defined(__APPLE__)
  return wgpuInstanceCreateSurface(
      instance, &(const WGPUSurfaceDescriptor){
                    .nextInChain = (WGPUChainedStruct *)&source});
#endif
}

// Answers 0 once ctx is ready, or SKIP when this machine cannot run it.
static int set_up(context *ctx, const char *backend, bool fallback,
                  bool with_surface) {
  ctx->backend = backend;
  WGPUInstanceExtras extras = {
      .chain.sType = (WGPUSType)WGPUSType_InstanceExtras,
      .backends = strcmp(backend, "dx12") == 0 ? WGPUInstanceBackend_DX12
                                               : WGPUInstanceBackend_Vulkan,
  };
  ctx->instance = wgpuCreateInstance(&(const WGPUInstanceDescriptor){
      .nextInChain = (WGPUChainedStruct *)&extras});

  if (with_surface) {
    if (!glfwInit())
      return SKIP;
    glfwWindowHint(GLFW_CLIENT_API, GLFW_NO_API);
    ctx->window = glfwCreateWindow(64, 64, "device_lost", NULL, NULL);
    if (!ctx->window)
      return SKIP;
    ctx->surface = create_surface(ctx->instance, ctx->window);
    if (!ctx->surface)
      return SKIP;
  }

  wgpuInstanceRequestAdapter(
      ctx->instance,
      &(const WGPURequestAdapterOptions){.compatibleSurface = ctx->surface,
                                         .forceFallbackAdapter = fallback},
      (const WGPURequestAdapterCallbackInfo){.callback = handle_request_adapter,
                                             .userdata1 = &ctx->adapter});
  if (!ctx->adapter)
    return SKIP;
  WGPUAdapterInfo info = {0};
  wgpuAdapterGetInfo(ctx->adapter, &info);
  printf("adapter: %.*s, backend %d, type %d\n", (int)info.device.length,
         info.device.data, (int)info.backendType, (int)info.adapterType);
  wgpuAdapterInfoFreeMembers(info);

  wgpuAdapterRequestDevice(
      ctx->adapter,
      &(const WGPUDeviceDescriptor){
          .deviceLostCallbackInfo = {.mode = WGPUCallbackMode_AllowSpontaneous,
                                     .callback = handle_device_lost,
                                     .userdata1 = &ctx->seen},
          .uncapturedErrorCallbackInfo = {.callback = handle_uncaptured_error,
                                          .userdata1 = &ctx->seen},
      },
      (const WGPURequestDeviceCallbackInfo){.callback = handle_request_device,
                                            .userdata1 = &ctx->device});
  if (!ctx->device)
    return SKIP;
  ctx->queue = wgpuDeviceGetQueue(ctx->device);

  if (ctx->surface) {
    WGPUSurfaceCapabilities caps = {0};
    wgpuSurfaceGetCapabilities(ctx->surface, ctx->adapter, &caps);
    ctx->surface_config = (WGPUSurfaceConfiguration){
        .device = ctx->device,
        .usage = WGPUTextureUsage_RenderAttachment,
        .format = caps.formats[0],
        .alphaMode = caps.alphaModes[0],
        .presentMode = WGPUPresentMode_Fifo,
        .width = 64,
        .height = 64,
    };
    wgpuSurfaceCapabilitiesFreeMembers(caps);
    wgpuSurfaceConfigure(ctx->surface, &ctx->surface_config);
  }
  return 0;
}

static void tear_down(context *ctx) {
  if (ctx->held.texture)
    wgpuTextureRelease(ctx->held.texture);
  if (ctx->queue)
    wgpuQueueRelease(ctx->queue);
  if (ctx->device)
    wgpuDeviceRelease(ctx->device);
  if (ctx->adapter)
    wgpuAdapterRelease(ctx->adapter);
  if (ctx->surface)
    wgpuSurfaceRelease(ctx->surface);
  if (ctx->window)
    glfwDestroyWindow(ctx->window);
  wgpuInstanceRelease(ctx->instance);
}

#if defined(_WIN32)
// D3D12 hands every caller the same device for an adapter, so the device
// made here is the one wgpu-native uses.
static int remove_d3d12_device(context *ctx) {
  WGPUAdapterInfo info = {0};
  wgpuAdapterGetInfo(ctx->adapter, &info);
  IDXGIFactory4 *factory = NULL;
  if (FAILED(CreateDXGIFactory2(0, &IID_IDXGIFactory4, (void **)&factory)))
    return SKIP;
  int result = SKIP;
  IDXGIAdapter1 *adapter = NULL;
  for (UINT i = 0; IDXGIFactory4_EnumAdapters1(factory, i, &adapter) == S_OK;
       i++) {
    DXGI_ADAPTER_DESC1 desc;
    IDXGIAdapter1_GetDesc1(adapter, &desc);
    ID3D12Device5 *device = NULL;
    if (desc.VendorId == info.vendorID && desc.DeviceId == info.deviceID &&
        SUCCEEDED(D3D12CreateDevice((IUnknown *)adapter, D3D_FEATURE_LEVEL_11_0,
                                    &IID_ID3D12Device5, (void **)&device))) {
      ID3D12Device5_RemoveDevice(device);
      result = ID3D12Device5_GetDeviceRemovedReason(device) == S_OK ? 1 : 0;
      ID3D12Device5_Release(device);
    }
    IDXGIAdapter1_Release(adapter);
    if (result != SKIP)
      break;
  }
  IDXGIFactory4_Release(factory);
  wgpuAdapterInfoFreeMembers(info);
  return result;
}
#endif

static int lose_vulkan_device(const char *layer_path) {
  typedef void (*lose_function)(void);
  typedef int (*count_function)(void);
#if defined(_WIN32)
  HMODULE layer = layer_path ? GetModuleHandleA(layer_path) : NULL;
#define LAYER_SYMBOL(name) (void *)GetProcAddress(layer, name)
#else
  void *layer = layer_path ? dlopen(layer_path, RTLD_NOW | RTLD_NOLOAD) : NULL;
#define LAYER_SYMBOL(name) dlsym(layer, name)
#endif
  if (!layer) {
    printf("the device loss layer is not loaded\n");
    return SKIP;
  }
  count_function device_count =
      (count_function)LAYER_SYMBOL("device_lost_layer_device_count");
  lose_function lose = (lose_function)LAYER_SYMBOL("device_lost_layer_lose");
#undef LAYER_SYMBOL
  if (!device_count || !lose || device_count() == 0) {
    printf("the device loss layer is not enabled\n");
    return SKIP;
  }
  lose();
  return 0;
}

static int lose_device(context *ctx, const char *layer_path) {
  printf("losing the device\n");
  if (strcmp(ctx->backend, "dx12") == 0) {
#if defined(_WIN32)
    return remove_d3d12_device(ctx);
#else
    return SKIP;
#endif
  }
  return lose_vulkan_device(layer_path);
}

static WGPUCommandBuffer record_empty_commands(context *ctx) {
  WGPUCommandEncoder encoder =
      wgpuDeviceCreateCommandEncoder(ctx->device, NULL);
  WGPUCommandBuffer commands = wgpuCommandEncoderFinish(encoder, NULL);
  wgpuCommandEncoderRelease(encoder);
  return commands;
}

static void submit(context *ctx) {
  WGPUCommandBuffer commands = record_empty_commands(ctx);
  wgpuQueueSubmit(ctx->queue, 1, &commands);
  wgpuCommandBufferRelease(commands);
}

static void submit_for_index(context *ctx) {
  WGPUCommandBuffer commands = record_empty_commands(ctx);
  wgpuQueueSubmitForIndex(ctx->queue, 1, &commands);
  wgpuCommandBufferRelease(commands);
}

static void poll(context *ctx) { wgpuDevicePoll(ctx->device, true, NULL); }

static void process_events(context *ctx) {
  wgpuInstanceProcessEvents(ctx->instance);
}

static void acquire(context *ctx) {
  WGPUSurfaceTexture texture = {0};
  wgpuSurfaceGetCurrentTexture(ctx->surface, &texture);
  printf("acquire status %d\n", (int)texture.status);
  bool succeeded =
      texture.status == WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal ||
      texture.status == WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal;
  if (!succeeded)
    EXPECT(texture.texture == NULL);
  if (texture.texture)
    wgpuTextureRelease(texture.texture);
  // The layer fails every acquire once the device is lost.
  if (ctx->seen.lost_count > 0 && strcmp(ctx->backend, "vulkan") == 0)
    EXPECT(texture.status == WGPUSurfaceGetCurrentTextureStatus_Error);
}

static void configure(context *ctx) {
  wgpuSurfaceConfigure(ctx->surface, &ctx->surface_config);
}

static void get_mapped_range(context *ctx) {
  WGPUBuffer buffer = wgpuDeviceCreateBuffer(
      ctx->device,
      &(const WGPUBufferDescriptor){.usage = WGPUBufferUsage_MapWrite |
                                             WGPUBufferUsage_CopySrc,
                                    .size = 256,
                                    .mappedAtCreation = true});
  void *range = wgpuBufferGetMappedRange(buffer, 0, 256);
  const void *const_range = wgpuBufferGetConstMappedRange(buffer, 0, 256);
  printf("mapped range %s\n", range && const_range ? "returned" : "null");
  wgpuBufferUnmap(buffer);
  wgpuBufferRelease(buffer);
}

static void create_buffer(context *ctx) {
  WGPUBuffer buffer = wgpuDeviceCreateBuffer(
      ctx->device, &(const WGPUBufferDescriptor){
                       .usage = WGPUBufferUsage_CopyDst, .size = 256});
  wgpuBufferRelease(buffer);
}

// Makes wgpu-core meet the loss, on every backend: D3D12 signals every fence
// on removal, so there a submit or a wait may pass, while creating a resource
// fails.
static void meet_loss(context *ctx) {
  submit(ctx);
  create_buffer(ctx);
}

// These hold a surface texture acquired before the loss.
static void release_unpresented_texture(context *ctx) {
  meet_loss(ctx);
  wgpuTextureRelease(ctx->held.texture);
  ctx->held.texture = NULL;
}

static void present(context *ctx) {
  meet_loss(ctx);
  wgpuSurfacePresent(ctx->surface);
  wgpuTextureRelease(ctx->held.texture);
  ctx->held.texture = NULL;
}

// The release in tear_down waits on the lost device. On DX12 it cannot be
// the first call to meet the loss, for the fences are signalled.
static void release_device(context *ctx) {
  if (strcmp(ctx->backend, "dx12") == 0)
    meet_loss(ctx);
}

typedef struct test_case {
  const char *name;
  void (*call)(context *ctx);
  // Calls it once as the first call to meet the loss, and once after.
  bool call_around_meeting_loss;
  bool with_surface;
  // Acquires a surface texture before the loss, in ctx->held.
  bool with_texture;
  // Loses the device with wgpuDeviceDestroy rather than a driver's loss.
  bool destroy;
} test_case;

static const test_case cases[] = {
    {"submit", submit, .call_around_meeting_loss = true},
    {"submit_for_index", submit_for_index, .call_around_meeting_loss = true},
    {"poll", poll, .call_around_meeting_loss = true},
    {"process_events", process_events, .call_around_meeting_loss = true},
    {"acquire", acquire, .call_around_meeting_loss = true,
     .with_surface = true},
    {"configure", configure, .call_around_meeting_loss = true,
     .with_surface = true},
    {"get_mapped_range", get_mapped_range, .call_around_meeting_loss = true},
    {"create_buffer", create_buffer, .call_around_meeting_loss = true},
    {"release_unpresented_texture", release_unpresented_texture,
     .with_surface = true, .with_texture = true},
    {"present", present, .with_surface = true, .with_texture = true},
    {"release_device", release_device, .with_surface = true},
    {"destroy", poll, .destroy = true},
};

static int run(const test_case *test, const char *backend, bool fallback,
               const char *layer_path) {
  context ctx = {0};
  int result = set_up(&ctx, backend, fallback, test->with_surface);
  if (result != 0) {
    tear_down(&ctx);
    return result;
  }

  if (test->with_texture)
    wgpuSurfaceGetCurrentTexture(ctx.surface, &ctx.held);
  submit(&ctx);

  if (test->destroy)
    wgpuDeviceDestroy(ctx.device);
  else
    result = lose_device(&ctx, layer_path);
  if (result != 0) {
    tear_down(&ctx);
    return result;
  }

  test->call(&ctx);
  if (test->call_around_meeting_loss) {
    meet_loss(&ctx);
    test->call(&ctx);
  }
  tear_down(&ctx);

  EXPECT(ctx.seen.lost_count == 1);
  EXPECT(ctx.seen.lost_reason == (test->destroy
                                      ? WGPUDeviceLostReason_Destroyed
                                      : WGPUDeviceLostReason_Unknown));
  EXPECT(ctx.seen.uncaptured_count == 0);
  return failed ? 1 : 0;
}

int main(int argc, char *argv[]) {
#if defined(_WIN32)
  // An abort ends the process with no dialog to wait on, so a run reports it
  // as a failure.
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
  _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
  _CrtSetReportMode(_CRT_ERROR, _CRTDBG_MODE_FILE);
  _CrtSetReportFile(_CRT_ERROR, _CRTDBG_FILE_STDERR);
  _CrtSetReportMode(_CRT_ASSERT, _CRTDBG_MODE_FILE);
  _CrtSetReportFile(_CRT_ASSERT, _CRTDBG_FILE_STDERR);
#endif
  setvbuf(stdout, NULL, _IONBF, 0);
  if (argc < 4) {
    fprintf(stderr,
            "usage: %s <vulkan|dx12> <default|fallback> <case> "
            "[layer library]\n",
            argv[0]);
    return 2;
  }
  for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
    if (strcmp(cases[i].name, argv[3]) == 0) {
      int result = run(&cases[i], argv[1], strcmp(argv[2], "fallback") == 0,
                       argc > 4 ? argv[4] : NULL);
      printf("%s\n", result == 0 ? "PASS" : result == SKIP ? "SKIP" : "FAIL");
      return result;
    }
  }
  fprintf(stderr, "unknown case %s\n", argv[3]);
  return 2;
}
