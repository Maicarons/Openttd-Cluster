/* Minimal host that links otc_ffi without full OpenTTD.
 * Proves staticlib symbols resolve on this toolchain.
 */
#include <stdio.h>
#include <stdint.h>
#include "../otc_ffi.h"

int main(void) {
    otc_init_logging("info");
    printf("version=%s\n", otc_version());
    if (otc_server_init(23979, 23977, "link-smoke", 1) != 0) {
        fprintf(stderr, "otc_server_init failed\n");
        return 1;
    }
    for (int i = 0; i < 5; i++) {
        uint32_t f = otc_server_on_frame();
        printf("frame=%u clients=%u\n", f, otc_server_active_clients());
    }
    const char *m = otc_server_metrics_prometheus();
    if (m) {
        printf("--- metrics head ---\n%.200s\n", m);
    }
    otc_server_shutdown();
    printf("link-smoke ok\n");
    return 0;
}
