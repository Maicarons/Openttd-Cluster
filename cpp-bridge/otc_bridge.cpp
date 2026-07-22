// Thin C++ bridge stubs for OpenTTD main loop integration.
#include "otc_ffi.h"

#include <cstdlib>

bool OtcServerStart(uint16_t game_port, uint16_t admin_port, const char *name) {
    otc_init_logging("info");
    return otc_server_init(game_port, admin_port, name, 1) == 0;
}

bool OtcServerStartEx(uint16_t game_port, uint16_t admin_port, const char *name,
                      uint16_t metrics_port, bool cluster, uint16_t cluster_port,
                      const char *snapshot_dir) {
    otc_init_logging("info");
    return otc_server_init_ex(game_port, admin_port, name, 1, metrics_port,
                              cluster ? 1 : 0, cluster_port, snapshot_dir) == 0;
}

void OtcServerOnFrame() {
    (void)otc_server_on_frame();
    otc_server_poll();
}

uint32_t OtcServerActiveClients() {
    return otc_server_active_clients();
}

void OtcServerStop() {
    otc_server_shutdown();
}
