cmake_minimum_required(VERSION 3.17)
project(otc_link_smoke LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)

set(OTC_ROOT "${CMAKE_CURRENT_LIST_DIR}/../.." CACHE PATH "OTC repo root")
find_program(CARGO cargo REQUIRED)
set(OTC_TARGET_DIR "${CMAKE_BINARY_DIR}/otc-target")

add_custom_target(otc_rust ALL
  COMMAND ${CARGO} build -p otc-ffi --release --target-dir ${OTC_TARGET_DIR}
  WORKING_DIRECTORY ${OTC_ROOT}
  COMMENT "Building otc-ffi"
)

add_executable(otc_link_smoke main.cpp)
add_dependencies(otc_link_smoke otc_rust)
target_include_directories(otc_link_smoke PRIVATE "${OTC_ROOT}/cpp-bridge")

if(WIN32)
  set(OTC_LIB "${OTC_TARGET_DIR}/release/otc_ffi.lib")
  # MSVC staticlib from rustc needs additional system libs for Rust std
  target_link_libraries(otc_link_smoke PRIVATE
    "${OTC_LIB}"
    ws2_32 userenv ntdll bcrypt advapi32
  )
else()
  set(OTC_LIB "${OTC_TARGET_DIR}/release/libotc_ffi.a")
  target_link_libraries(otc_link_smoke PRIVATE "${OTC_LIB}" pthread dl m)
endif()

# Ensure lib exists before link: use imported target pattern
set_source_files_properties(main.cpp PROPERTIES OBJECT_DEPENDS "${OTC_LIB}")
