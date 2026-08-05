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

/* Event callback registration — call before starting the server.
 * on_client_join(client_id, name, company) is called when a client completes
 * the OTC handshake and becomes Active.
 * on_client_leave(client_id) is called when a client disconnects. */
typedef void (*otc_on_client_join_fn)(uint32_t client_id, const char *name, uint8_t company);
typedef void (*otc_on_client_leave_fn)(uint32_t client_id);
void otc_server_set_callbacks(otc_on_client_join_fn on_join, otc_on_client_leave_fn on_leave);

/* Cluster seed — set before otc_server_init_ex with cluster enabled.
 * Format: "host:port" (e.g. "127.0.0.1:7900"). Pass null to clear. */
void otc_server_set_cluster_seed(const char *seed);

/* Admin action FFI — broadcast / kick / ban */
uint32_t otc_server_broadcast(const char *message);  /* returns count of recipients */
int  otc_server_kick(uint32_t client_id);            /* 1=found, 0=not found, -1=no engine */
int  otc_server_ban(uint32_t client_id);              /* 1=found, 0=not found, -1=no engine */

uint32_t otc_server_active_clients(void);
uint32_t otc_server_frame(void);
const char *otc_server_metrics_prometheus(void);
int otc_server_snapshot_now(void);
void otc_server_shutdown(void);
const char *otc_version(void);

#ifdef __cplusplus
}
#endif
