/* Generated C ABI for OpenTTD Cluster Rust engine.
 * Spec: plan.md Phase 3 FFI
 */
#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void otc_init_logging(const char *level);

/* Build otc-ffi with feature native-jgrpp when this is called by a JGRPP
 * executable patched with the ordered jgrpp-0.73.0 OTC patches. In that build,
 * both init functions select the native snapshot backend unconditionally.
 * mock_join still selects the handshake path only; it never selects MockSim.
 * A map request before JGRPP has published a snapshot returns ServerError.
 * ClientCommand payloads are forwarded to JGRPP's main-thread raw command
 * bridge. */
int  otc_server_init(uint16_t game_port, uint16_t admin_port, const char *server_name, uint8_t mock_join);
int  otc_server_init_ex(uint16_t game_port, uint16_t admin_port, const char *server_name,
                        uint8_t mock_join, uint16_t metrics_port, uint8_t enable_cluster,
                        uint16_t cluster_port, const char *snapshot_dir);
uint32_t otc_server_on_frame(void);
void otc_server_poll(void);
uint32_t otc_server_active_clients(void);
uint32_t otc_server_frame(void);
const char *otc_server_metrics_prometheus(void);
int otc_server_snapshot_now(void);
void otc_server_shutdown(void);
const char *otc_version(void);

#ifdef __cplusplus
}
#endif
