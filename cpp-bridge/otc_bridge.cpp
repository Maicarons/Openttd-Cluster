// Thin C++ bridge stubs for OpenTTD main loop integration.
#include "otc_ffi.h"

#include <cstdlib>

static const char *OtcReadEnv(const char *name, char **owned_value) {
#ifdef _WIN32
    *owned_value = nullptr;
    size_t len = 0;
    if (_dupenv_s(owned_value, &len, name) != 0 || *owned_value == nullptr) {
        return nullptr;
    }
    return *owned_value;
#else
    (void)owned_value;
    return std::getenv(name);
#endif
}

static uint16_t OtcReadPort(const char *name, uint16_t fallback) {
    char *owned_value = nullptr;
    const char *value = OtcReadEnv(name, &owned_value);
    if (value == nullptr || *value == '\0') {
        std::free(owned_value);
        return fallback;
    }

    char *end = nullptr;
    unsigned long parsed = std::strtoul(value, &end, 10);
    if (end == value || *end != '\0' || parsed == 0 || parsed > 65535) {
        std::free(owned_value);
        return fallback;
    }
    std::free(owned_value);
    return static_cast<uint16_t>(parsed);
}

bool OtcServerStart(uint16_t game_port, uint16_t admin_port, const char *name) {
    otc_init_logging("info");
    return otc_server_init(game_port, admin_port, name, 0) == 0;
}

bool OtcServerStartDefault(const char *name) {
    return OtcServerStart(OtcReadPort("OTC_GAME_PORT", 3979),
                          OtcReadPort("OTC_ADMIN_PORT", 3977), name);
}

bool OtcServerStartEx(uint16_t game_port, uint16_t admin_port, const char *name,
                      uint16_t metrics_port, bool cluster, uint16_t cluster_port,
                      const char *snapshot_dir) {
    otc_init_logging("info");
    return otc_server_init_ex(game_port, admin_port, name, 0, metrics_port,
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
