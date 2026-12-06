# Builds wgpu-native and the device loss tests, then runs them:
#
#   cmake -P tests/device_lost/run.cmake
#
# CONFIGURE_ARGS is passed to the tests' configure step, and CTEST_ARGS to
# ctest, each a list: -DCONFIGURE_ARGS=-DVULKAN_HEADERS_DIR=/path -DCTEST_ARGS=-R;vulkan

cmake_path(GET CMAKE_SCRIPT_MODE_FILE PARENT_PATH test_dir)
cmake_path(GET test_dir PARENT_PATH tests_dir)
cmake_path(GET tests_dir PARENT_PATH root_dir)
set(build_dir ${root_dir}/target/device_lost)

execute_process(COMMAND cargo build WORKING_DIRECTORY ${root_dir} COMMAND_ERROR_IS_FATAL ANY)
execute_process(
    COMMAND ${CMAKE_COMMAND} -S ${test_dir} -B ${build_dir} -DCMAKE_BUILD_TYPE=Debug ${CONFIGURE_ARGS}
    COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND ${CMAKE_COMMAND} --build ${build_dir} --config Debug COMMAND_ERROR_IS_FATAL ANY)
execute_process(
    COMMAND ${CMAKE_CTEST_COMMAND} --test-dir ${build_dir} -C Debug --output-on-failure ${CTEST_ARGS}
    COMMAND_ERROR_IS_FATAL ANY)
