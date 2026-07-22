# OTC_SERVER integration for OpenTTD CMake trees.
# Usage (from OpenTTD build tree or this repo):
#   set(OTC_ROOT <path-to-Openttd-Cluster>)
#   list(APPEND CMAKE_MODULE_PATH "${OTC_ROOT}/cpp-bridge/cmake")
#   include(OtcServer)
#   target_link_libraries(openttd PRIVATE otc_server_rust)
#   target_sources(openttd PRIVATE ${OTC_ROOT}/cpp-bridge/otc_bridge.cpp)
#
option(OTC_SERVER "Link OpenTTD Cluster Rust server engine" OFF)
if(OTC_SERVER)
  find_program(CARGO cargo REQUIRED)
  if(NOT OTC_ROOT)
    set(OTC_ROOT "${CMAKE_CURRENT_LIST_DIR}/../.." CACHE PATH "otc repo root")
  endif()
  set(OTC_TARGET_DIR "${CMAKE_BINARY_DIR}/otc-target" CACHE PATH "cargo target dir for otc-ffi")

  add_custom_target(otc_rust ALL
    COMMAND ${CARGO} build -p otc-ffi --release --features native-jgrpp --target-dir ${OTC_TARGET_DIR}
    WORKING_DIRECTORY ${OTC_ROOT}
    BYPRODUCTS
      $<$<BOOL:${WIN32}>:${OTC_TARGET_DIR}/release/otc_ffi.lib>
      $<$<NOT:$<BOOL:${WIN32}>>:${OTC_TARGET_DIR}/release/libotc_ffi.a>
    COMMENT "Building otc-ffi staticlib"
  )

  add_library(otc_server_rust STATIC IMPORTED GLOBAL)
  if(WIN32)
    set_target_properties(otc_server_rust PROPERTIES
      IMPORTED_LOCATION "${OTC_TARGET_DIR}/release/otc_ffi.lib")
  else()
    set_target_properties(otc_server_rust PROPERTIES
      IMPORTED_LOCATION "${OTC_TARGET_DIR}/release/libotc_ffi.a")
  endif()
  add_dependencies(otc_server_rust otc_rust)
  target_include_directories(otc_server_rust INTERFACE "${OTC_ROOT}/cpp-bridge")

  if(WIN32)
    target_link_libraries(otc_server_rust INTERFACE ws2_32 userenv ntdll bcrypt advapi32)
  else()
    target_link_libraries(otc_server_rust INTERFACE pthread dl m)
  endif()

  message(STATUS "OTC_SERVER enabled: link otc_server_rust (+ otc_bridge.cpp) into openttd")
  message(STATUS "  OTC_ROOT=${OTC_ROOT}")
endif()
