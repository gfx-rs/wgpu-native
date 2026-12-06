cmake_minimum_required(VERSION 3.20)
project(device_lost LANGUAGES C)

set(CMAKE_C_STANDARD 11)

cmake_path(GET CMAKE_CURRENT_SOURCE_DIR PARENT_PATH TESTS_DIR)
cmake_path(GET TESTS_DIR PARENT_PATH PROJECT_ROOT_DIR)

if(CMAKE_BUILD_TYPE STREQUAL "Release" OR CMAKE_BUILD_TYPE STREQUAL "RelWithDebInfo")
    set(WGPU_NATIVE_LIB_TYPE release)
else()
    set(WGPU_NATIVE_LIB_TYPE debug)
endif()
if(DEFINED ENV{CARGO_BUILD_TARGET})
    set(WGPU_NATIVE_LIB_DIR ${PROJECT_ROOT_DIR}/target/$ENV{CARGO_BUILD_TARGET}/${WGPU_NATIVE_LIB_TYPE})
else()
    set(WGPU_NATIVE_LIB_DIR ${PROJECT_ROOT_DIR}/target/${WGPU_NATIVE_LIB_TYPE})
endif()
find_library(
    WGPU_LIBRARY NAMES libwgpu_native.a wgpu_native.lib wgpu_native
    HINTS ${WGPU_NATIVE_LIB_DIR}
    NO_DEFAULT_PATH
    REQUIRED
)

set(GLFW_BUILD_DOCS OFF)
set(GLFW_BUILD_EXAMPLES OFF)
set(GLFW_BUILD_TESTS OFF)
add_subdirectory(${PROJECT_ROOT_DIR}/examples/vendor/glfw glfw)

add_executable(device_lost main.c)
target_include_directories(device_lost PRIVATE
    ${PROJECT_ROOT_DIR}/ffi
    ${PROJECT_ROOT_DIR}/ffi/webgpu-headers
)
if(WIN32)
    target_compile_definitions(device_lost PRIVATE GLFW_EXPOSE_NATIVE_WIN32)
    set(OS_LIBRARIES d3d12 dxgi dxguid d3dcompiler ws2_32 userenv bcrypt ntdll opengl32 Propsys RuntimeObject)
elseif(APPLE)
    set(OS_LIBRARIES "-framework CoreFoundation -framework QuartzCore -framework Metal")
else()
    target_compile_definitions(device_lost PRIVATE GLFW_EXPOSE_NATIVE_X11)
    set(OS_LIBRARIES m dl pthread)
endif()
target_link_libraries(device_lost glfw ${WGPU_LIBRARY} ${OS_LIBRARIES})

enable_testing()
set(CASES
    submit submit_for_index poll process_events acquire configure
    get_mapped_range create_buffer release_unpresented_texture present release_device
    destroy
)

# Each case runs in a process of its own, on each adapter: "default" is the
# one wgpu-native picks, "fallback" the software one (WARP, lavapipe). A case
# is skipped where there is no such adapter, no display, or no layer.
function(add_device_lost_tests backend)
    foreach(adapter default fallback)
        foreach(case ${CASES})
            add_test(NAME ${backend}_${adapter}_${case}
                COMMAND device_lost ${backend} ${adapter} ${case} ${ARGN})
            set_tests_properties(${backend}_${adapter}_${case} PROPERTIES
                SKIP_RETURN_CODE 77
                TIMEOUT 60
                ENVIRONMENT "${DEVICE_LOST_ENVIRONMENT}")
        endforeach()
    endforeach()
endfunction()

# The Vulkan loss comes from a layer of ours, which needs only the Vulkan
# headers to build.
find_path(VULKAN_HEADERS_DIR vulkan/vk_layer.h HINTS $ENV{VULKAN_SDK}/Include $ENV{VULKAN_SDK}/include)
if(VULKAN_HEADERS_DIR AND NOT APPLE)
    add_library(device_lost_layer MODULE layer/device_lost_layer.c)
    target_include_directories(device_lost_layer PRIVATE ${VULKAN_HEADERS_DIR})
    file(GENERATE
        OUTPUT $<TARGET_FILE_DIR:device_lost_layer>/device_lost_layer.json
        CONTENT [[{
    "file_format_version": "1.1.2",
    "layer": {
        "name": "VK_LAYER_WGPU_NATIVE_device_lost",
        "type": "GLOBAL",
        "library_path": "./$<TARGET_FILE_NAME:device_lost_layer>",
        "api_version": "1.3.0",
        "implementation_version": "1",
        "description": "Answers VK_ERROR_DEVICE_LOST once device_lost_layer_lose is called",
        "functions": {
            "vkNegotiateLoaderLayerInterfaceVersion": "device_lost_layer_NegotiateLoaderLayerInterfaceVersion"
        }
    }
}
]])
    set(DEVICE_LOST_ENVIRONMENT
        "VK_ADD_LAYER_PATH=$<TARGET_FILE_DIR:device_lost_layer>"
        "VK_INSTANCE_LAYERS=VK_LAYER_WGPU_NATIVE_device_lost"
    )
    add_device_lost_tests(vulkan $<TARGET_FILE:device_lost_layer>)
    set(DEVICE_LOST_ENVIRONMENT "")
    # wgpu-core keeps a surface texture acquired when the device was lost:
    # presenting or discarding it fails on the lost device before releasing
    # it, and then releasing the surface panics in wgpu-hal's Vulkan
    # swapchain ("Trying to destroy a SwapchainAcquireSemaphore that is still
    # in use by a SurfaceTexture").
    foreach(adapter default fallback)
        set_tests_properties(
            vulkan_${adapter}_release_unpresented_texture vulkan_${adapter}_present
            PROPERTIES DISABLED TRUE)
    endforeach()
else()
    message(STATUS "No Vulkan headers: the Vulkan device loss tests are left out")
endif()

if(WIN32)
    add_device_lost_tests(dx12)
endif()
