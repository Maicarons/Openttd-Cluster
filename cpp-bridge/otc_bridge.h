#pragma once
#include <stdint.h>

bool OtcServerStart(uint16_t game_port, uint16_t admin_port, const char *name);
bool OtcServerStartDefault(const char *name);
bool OtcServerStartEx(uint16_t game_port, uint16_t admin_port, const char *name,
                      uint16_t metrics_port, bool cluster, uint16_t cluster_port,
                      const char *snapshot_dir);
void OtcServerOnFrame();
uint32_t OtcServerActiveClients();
void OtcServerStop();

/* Admin actions (exposed for JGRPP patch or test harness) */
uint32_t OtcServerBroadcast(const char *message);
int  OtcServerKick(uint32_t client_id);
int  OtcServerBan(uint32_t client_id);
