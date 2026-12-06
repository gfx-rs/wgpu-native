// A Vulkan layer for tests: once `device_lost_layer_lose` is called, every
// call that can report a lost device answers VK_ERROR_DEVICE_LOST instead of
// reaching the driver. Until then it passes every call down.
//
// It is enabled with VK_ADD_LAYER_PATH (the folder of its manifest) and
// VK_INSTANCE_LAYERS=VK_LAYER_WGPU_NATIVE_device_lost. The test opens this
// library by the same path to call `device_lost_layer_lose`.

#include <string.h>
#include <vulkan/vk_layer.h>
#include <vulkan/vulkan.h>

#if defined(_WIN32)
#define LAYER_EXPORT __declspec(dllexport)
#else
#define LAYER_EXPORT __attribute__((visibility("default")))
#endif

#define MAX_DISPATCHES 16

// The loader's dispatch table pointer, the first word of every dispatchable
// handle; a queue shares its device's.
typedef void *dispatch_key;
static dispatch_key key_of(const void *handle) {
  return *(dispatch_key *)handle;
}

typedef struct instance_dispatch {
  dispatch_key key;
  PFN_vkGetInstanceProcAddr get_instance_proc_addr;
  PFN_vkDestroyInstance destroy_instance;
} instance_dispatch;

typedef struct device_dispatch {
  dispatch_key key;
  VkDevice device;
  PFN_vkGetDeviceProcAddr get_device_proc_addr;
  PFN_vkDestroyDevice destroy_device;
  PFN_vkQueueSubmit queue_submit;
  PFN_vkQueueSubmit2 queue_submit2;
  PFN_vkQueuePresentKHR queue_present;
  PFN_vkQueueWaitIdle queue_wait_idle;
  PFN_vkDeviceWaitIdle device_wait_idle;
  PFN_vkAcquireNextImageKHR acquire_next_image;
  PFN_vkAcquireNextImage2KHR acquire_next_image2;
  PFN_vkWaitForFences wait_for_fences;
  PFN_vkGetFenceStatus get_fence_status;
  PFN_vkWaitSemaphores wait_semaphores;
  PFN_vkGetSemaphoreCounterValue get_semaphore_counter_value;
} device_dispatch;

static instance_dispatch instances[MAX_DISPATCHES];
static device_dispatch devices[MAX_DISPATCHES];
// Set and read on the test's own thread.
static volatile int device_count;
static volatile int lost;

// The driver first finishes the work already submitted: a lost device runs
// nothing more, while the application, told its waits are over, frees what
// that work uses.
LAYER_EXPORT void device_lost_layer_lose(void) {
  for (int i = 0; i < MAX_DISPATCHES; i++)
    if (devices[i].key)
      devices[i].device_wait_idle(devices[i].device);
  lost = 1;
}

// How many devices were created through the layer: zero means the loader did
// not enable it.
LAYER_EXPORT int device_lost_layer_device_count(void) { return device_count; }

// A null key finds a free slot.
static instance_dispatch *find_instance(dispatch_key key) {
  for (int i = 0; i < MAX_DISPATCHES; i++)
    if (instances[i].key == key)
      return &instances[i];
  return NULL;
}

static device_dispatch *find_device(dispatch_key key) {
  for (int i = 0; i < MAX_DISPATCHES; i++)
    if (devices[i].key == key)
      return &devices[i];
  return NULL;
}

#define PASS_OR_LOSE(member, ...)                                              \
  device_dispatch *d = find_device(key_of(handle));                            \
  if (lost)                                                                    \
    return VK_ERROR_DEVICE_LOST;                                               \
  return d->member(__VA_ARGS__)

static VKAPI_ATTR VkResult VKAPI_CALL
layer_QueueSubmit(VkQueue handle, uint32_t count, const VkSubmitInfo *submits,
                  VkFence fence) {
  PASS_OR_LOSE(queue_submit, handle, count, submits, fence);
}
static VKAPI_ATTR VkResult VKAPI_CALL
layer_QueueSubmit2(VkQueue handle, uint32_t count, const VkSubmitInfo2 *submits,
                   VkFence fence) {
  PASS_OR_LOSE(queue_submit2, handle, count, submits, fence);
}
static VKAPI_ATTR VkResult VKAPI_CALL
layer_QueuePresentKHR(VkQueue handle, const VkPresentInfoKHR *info) {
  PASS_OR_LOSE(queue_present, handle, info);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_QueueWaitIdle(VkQueue handle) {
  PASS_OR_LOSE(queue_wait_idle, handle);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_DeviceWaitIdle(VkDevice handle) {
  PASS_OR_LOSE(device_wait_idle, handle);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_AcquireNextImageKHR(
    VkDevice handle, VkSwapchainKHR swapchain, uint64_t timeout,
    VkSemaphore semaphore, VkFence fence, uint32_t *index) {
  PASS_OR_LOSE(acquire_next_image, handle, swapchain, timeout, semaphore, fence,
               index);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_AcquireNextImage2KHR(
    VkDevice handle, const VkAcquireNextImageInfoKHR *info, uint32_t *index) {
  PASS_OR_LOSE(acquire_next_image2, handle, info, index);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_WaitForFences(VkDevice handle,
                                                          uint32_t count,
                                                          const VkFence *fences,
                                                          VkBool32 wait_all,
                                                          uint64_t timeout) {
  PASS_OR_LOSE(wait_for_fences, handle, count, fences, wait_all, timeout);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_GetFenceStatus(VkDevice handle,
                                                           VkFence fence) {
  PASS_OR_LOSE(get_fence_status, handle, fence);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_WaitSemaphores(
    VkDevice handle, const VkSemaphoreWaitInfo *info, uint64_t timeout) {
  PASS_OR_LOSE(wait_semaphores, handle, info, timeout);
}
static VKAPI_ATTR VkResult VKAPI_CALL layer_GetSemaphoreCounterValue(
    VkDevice handle, VkSemaphore semaphore, uint64_t *value) {
  PASS_OR_LOSE(get_semaphore_counter_value, handle, semaphore, value);
}

static VKAPI_ATTR VkResult VKAPI_CALL layer_CreateInstance(
    const VkInstanceCreateInfo *info, const VkAllocationCallbacks *allocator,
    VkInstance *instance) {
  VkLayerInstanceCreateInfo *link = (VkLayerInstanceCreateInfo *)info->pNext;
  while (link &&
         !(link->sType == VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO &&
           link->function == VK_LAYER_LINK_INFO))
    link = (VkLayerInstanceCreateInfo *)link->pNext;
  if (!link)
    return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr next_gipa =
      link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  link->u.pLayerInfo = link->u.pLayerInfo->pNext;

  PFN_vkCreateInstance next_create =
      (PFN_vkCreateInstance)next_gipa(VK_NULL_HANDLE, "vkCreateInstance");
  VkResult result = next_create(info, allocator, instance);
  if (result != VK_SUCCESS)
    return result;
  instance_dispatch *slot = find_instance(NULL);
  if (!slot)
    return VK_ERROR_TOO_MANY_OBJECTS;
  slot->get_instance_proc_addr = next_gipa;
  slot->destroy_instance =
      (PFN_vkDestroyInstance)next_gipa(*instance, "vkDestroyInstance");
  slot->key = key_of(*instance);
  return VK_SUCCESS;
}

static VKAPI_ATTR void VKAPI_CALL layer_DestroyInstance(
    VkInstance handle, const VkAllocationCallbacks *allocator) {
  instance_dispatch *i = find_instance(key_of(handle));
  PFN_vkDestroyInstance destroy = i->destroy_instance;
  memset(i, 0, sizeof(*i));
  destroy(handle, allocator);
}

static VKAPI_ATTR VkResult VKAPI_CALL
layer_CreateDevice(VkPhysicalDevice physical, const VkDeviceCreateInfo *info,
                   const VkAllocationCallbacks *allocator, VkDevice *device) {
  VkLayerDeviceCreateInfo *link = (VkLayerDeviceCreateInfo *)info->pNext;
  while (link && !(link->sType == VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO &&
                   link->function == VK_LAYER_LINK_INFO))
    link = (VkLayerDeviceCreateInfo *)link->pNext;
  if (!link)
    return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr next_gipa =
      link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  PFN_vkGetDeviceProcAddr next_gdpa =
      link->u.pLayerInfo->pfnNextGetDeviceProcAddr;
  link->u.pLayerInfo = link->u.pLayerInfo->pNext;

  PFN_vkCreateDevice next_create =
      (PFN_vkCreateDevice)next_gipa(VK_NULL_HANDLE, "vkCreateDevice");
  VkResult result = next_create(physical, info, allocator, device);
  if (result != VK_SUCCESS)
    return result;
  device_dispatch *d = find_device(NULL);
  if (!d)
    return VK_ERROR_TOO_MANY_OBJECTS;
#define NEXT(member, name) d->member = (void *)next_gdpa(*device, name)
  NEXT(get_device_proc_addr, "vkGetDeviceProcAddr");
  NEXT(destroy_device, "vkDestroyDevice");
  NEXT(queue_submit, "vkQueueSubmit");
  NEXT(queue_submit2, "vkQueueSubmit2");
  if (!d->queue_submit2)
    NEXT(queue_submit2, "vkQueueSubmit2KHR");
  NEXT(queue_present, "vkQueuePresentKHR");
  NEXT(queue_wait_idle, "vkQueueWaitIdle");
  NEXT(device_wait_idle, "vkDeviceWaitIdle");
  NEXT(acquire_next_image, "vkAcquireNextImageKHR");
  NEXT(acquire_next_image2, "vkAcquireNextImage2KHR");
  NEXT(wait_for_fences, "vkWaitForFences");
  NEXT(get_fence_status, "vkGetFenceStatus");
  NEXT(wait_semaphores, "vkWaitSemaphores");
  if (!d->wait_semaphores)
    NEXT(wait_semaphores, "vkWaitSemaphoresKHR");
  NEXT(get_semaphore_counter_value, "vkGetSemaphoreCounterValue");
  if (!d->get_semaphore_counter_value)
    NEXT(get_semaphore_counter_value, "vkGetSemaphoreCounterValueKHR");
#undef NEXT
  d->device = *device;
  d->key = key_of(*device);
  device_count++;
  return VK_SUCCESS;
}

static VKAPI_ATTR void VKAPI_CALL
layer_DestroyDevice(VkDevice handle, const VkAllocationCallbacks *allocator) {
  device_dispatch *d = find_device(key_of(handle));
  PFN_vkDestroyDevice destroy = d->destroy_device;
  memset(d, 0, sizeof(*d));
  destroy(handle, allocator);
}

// The device calls the layer answers, by every name they go by.
static PFN_vkVoidFunction intercept_device_call(const char *name) {
  static const struct {
    const char *name;
    PFN_vkVoidFunction function;
  } calls[] = {
      {"vkDestroyDevice", (PFN_vkVoidFunction)layer_DestroyDevice},
      {"vkQueueSubmit", (PFN_vkVoidFunction)layer_QueueSubmit},
      {"vkQueueSubmit2", (PFN_vkVoidFunction)layer_QueueSubmit2},
      {"vkQueueSubmit2KHR", (PFN_vkVoidFunction)layer_QueueSubmit2},
      {"vkQueuePresentKHR", (PFN_vkVoidFunction)layer_QueuePresentKHR},
      {"vkQueueWaitIdle", (PFN_vkVoidFunction)layer_QueueWaitIdle},
      {"vkDeviceWaitIdle", (PFN_vkVoidFunction)layer_DeviceWaitIdle},
      {"vkAcquireNextImageKHR", (PFN_vkVoidFunction)layer_AcquireNextImageKHR},
      {"vkAcquireNextImage2KHR",
       (PFN_vkVoidFunction)layer_AcquireNextImage2KHR},
      {"vkWaitForFences", (PFN_vkVoidFunction)layer_WaitForFences},
      {"vkGetFenceStatus", (PFN_vkVoidFunction)layer_GetFenceStatus},
      {"vkWaitSemaphores", (PFN_vkVoidFunction)layer_WaitSemaphores},
      {"vkWaitSemaphoresKHR", (PFN_vkVoidFunction)layer_WaitSemaphores},
      {"vkGetSemaphoreCounterValue",
       (PFN_vkVoidFunction)layer_GetSemaphoreCounterValue},
      {"vkGetSemaphoreCounterValueKHR",
       (PFN_vkVoidFunction)layer_GetSemaphoreCounterValue},
  };
  for (size_t i = 0; i < sizeof(calls) / sizeof(calls[0]); i++)
    if (strcmp(name, calls[i].name) == 0)
      return calls[i].function;
  return NULL;
}

LAYER_EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL
device_lost_layer_GetDeviceProcAddr(VkDevice device, const char *name) {
  if (strcmp(name, "vkGetDeviceProcAddr") == 0)
    return (PFN_vkVoidFunction)device_lost_layer_GetDeviceProcAddr;
  PFN_vkVoidFunction intercepted = intercept_device_call(name);
  if (intercepted)
    return intercepted;
  return find_device(key_of(device))->get_device_proc_addr(device, name);
}

LAYER_EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL
device_lost_layer_GetInstanceProcAddr(VkInstance instance, const char *name) {
  if (strcmp(name, "vkGetInstanceProcAddr") == 0)
    return (PFN_vkVoidFunction)device_lost_layer_GetInstanceProcAddr;
  if (strcmp(name, "vkGetDeviceProcAddr") == 0)
    return (PFN_vkVoidFunction)device_lost_layer_GetDeviceProcAddr;
  if (strcmp(name, "vkCreateInstance") == 0)
    return (PFN_vkVoidFunction)layer_CreateInstance;
  if (strcmp(name, "vkDestroyInstance") == 0)
    return (PFN_vkVoidFunction)layer_DestroyInstance;
  if (strcmp(name, "vkCreateDevice") == 0)
    return (PFN_vkVoidFunction)layer_CreateDevice;
  PFN_vkVoidFunction intercepted = intercept_device_call(name);
  if (intercepted)
    return intercepted;
  if (instance == VK_NULL_HANDLE)
    return NULL;
  return find_instance(key_of(instance))
      ->get_instance_proc_addr(instance, name);
}

LAYER_EXPORT VKAPI_ATTR VkResult VKAPI_CALL
device_lost_layer_NegotiateLoaderLayerInterfaceVersion(
    VkNegotiateLayerInterface *interface) {
  if (interface->loaderLayerInterfaceVersion > 2)
    interface->loaderLayerInterfaceVersion = 2;
  interface->pfnGetInstanceProcAddr = device_lost_layer_GetInstanceProcAddr;
  interface->pfnGetDeviceProcAddr = device_lost_layer_GetDeviceProcAddr;
  interface->pfnGetPhysicalDeviceProcAddr = NULL;
  return VK_SUCCESS;
}
