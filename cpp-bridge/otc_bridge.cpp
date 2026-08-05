// Thin C++ bridge stubs for OpenTTD main loop integration.
#include "otc_bridge.h"
#include "otc_ffi.h"

#include <cstdlib>
#include <cstring>
#include <cstdio>
#include <string>

// ---------------------------------------------------------------------------
// Default event callback stubs — can be overridden by JGRPP patch code.
// These are called from otc_server_poll() on the JGRPP main thread.
// ---------------------------------------------------------------------------

static void OtcDefaultOnClientJoin(uint32_t client_id, const char *name, uint8_t company) {
    std::printf("[otc] client joined: id=%u name=%s company=%u\n", client_id,
                name ? name : "", company);
}

static void OtcDefaultOnClientLeave(uint32_t client_id) {
    std::printf("[otc] client left: id=%u\n", client_id);
}

static std::string OtcGetEnv(const char *name) {
#ifdef _WIN32
    char *buf = nullptr;
    size_t len = 0;
    if (_dupenv_s(&buf, &len, name) != 0 || buf == nullptr) {
        return std::string();
    }
    std::string result(buf);
    std::free(buf);
    return result;
#else
    const char *v = std::getenv(name);
    return v != nullptr ? std::string(v) : std::string();
#endif
}

static uint16_t OtcReadPort(const char *name, uint16_t fallback) {
    const std::string value = OtcGetEnv(name);
    if (value.empty()) {
        return fallback;
    }

    char *end = nullptr;
    unsigned long parsed = std::strtoul(value.c_str(), &end, 10);
    if (end == value.c_str() || *end != '\0' || parsed == 0 || parsed > 65535) {
        return fallback;
    }
    return static_cast<uint16_t>(parsed);
}

static bool OtcReadBool(const char *name, bool fallback) {
    const std::string value = OtcGetEnv(name);
    if (value.empty()) {
        return fallback;
    }
    if (value == "1" || value == "true" || value == "yes" || value == "on") {
        return true;
    }
    if (value == "0" || value == "false" || value == "no" || value == "off") {
        return false;
    }
    return fallback;
}

bool OtcServerStart(uint16_t game_port, uint16_t admin_port, const char *name) {
    otc_init_logging("info");
    return otc_server_init(game_port, admin_port, name, 0) == 0;
}

// Default startup used by patch 0004 (OnStartGame / GameLoop). Reads OTC_*
// environment variables and delegates to the extended init so the advanced
// server features are lit up:
//   - OTC game server listens on OTC_GAME_PORT, default 3989 (3979 is owned by
//     the native JGRPP server so stock JGRPP clients can join there).
//   - Admin API listens on OTC_ADMIN_PORT, default 3977 (native admin is skipped).
//   - Metrics HTTP is enabled by default on 9100 (set OTC_METRICS_PORT=0 to disable).
//   - Cluster is opt-in via OTC_CLUSTER=1 (OTC_CLUSTER_PORT defaults to 7900).
//   - Snapshot store is opt-in via OTC_SNAPSHOT_DIR=<path>.
bool OtcServerStartDefault(const char *name) {
    uint16_t game_port = OtcReadPort("OTC_GAME_PORT", 3989);
    uint16_t admin_port = OtcReadPort("OTC_ADMIN_PORT", 3977);
    uint16_t metrics_port = OtcReadPort("OTC_METRICS_PORT", 9100);
    bool cluster = OtcReadBool("OTC_CLUSTER", false);
    uint16_t cluster_port = OtcReadPort("OTC_CLUSTER_PORT", 7900);
    std::string snapshot_dir = OtcGetEnv("OTC_SNAPSHOT_DIR");
    std::string cluster_seed = OtcGetEnv("OTC_CLUSTER_SEED");

    if (!cluster_seed.empty()) {
        otc_server_set_cluster_seed(cluster_seed.c_str());
    }

    return OtcServerStartEx(game_port, admin_port, name, metrics_port, cluster,
                            cluster_port,
                            snapshot_dir.empty() ? nullptr : snapshot_dir.c_str());
}

bool OtcServerStartEx(uint16_t game_port, uint16_t admin_port, const char *name,
                      uint16_t metrics_port, bool cluster, uint16_t cluster_port,
                      const char *snapshot_dir) {
    otc_init_logging("info");
    // Register event callbacks before starting the engine.
    otc_server_set_callbacks(OtcDefaultOnClientJoin, OtcDefaultOnClientLeave);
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

uint32_t OtcServerBroadcast(const char *message) {
    return otc_server_broadcast(message);
}

int OtcServerKick(uint32_t client_id) {
    return otc_server_kick(client_id);
}

int OtcServerBan(uint32_t client_id) {
    return otc_server_ban(client_id);
}
