# Prefer DLL link on MinGW hosts; static .lib is for MSVC.
# Example:
#   cargo build -p otc-ffi --release
#   g++ -std=c++17 -I../.. cpp-bridge/link-smoke/main.cpp -o otc_link_smoke \
#       target/release/otc_ffi.dll.lib -lws2_32 -luserenv -lntdll -lbcrypt -ladvapi32
