#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

static void (*wake_host)(void);
static int pending;

static int answer(const char *text, uint8_t **out, size_t *out_len) {
    *out_len = strlen(text);
    *out = malloc(*out_len);
    memcpy(*out, text, *out_len);
    return 0;
}

uint32_t lf_plugin_abi_version(void) { return 1; }

void lf_plugin_init(void (*wake)(void)) { wake_host = wake; }

int32_t lf_plugin_call(const uint8_t *op, size_t op_len,
                       const uint8_t *arg, size_t arg_len,
                       uint8_t **out, size_t *out_len) {
    char text[512];
    if (op_len == 5 && memcmp(op, "greet", 5) == 0) {
        snprintf(text, sizeof text, "Hello %.*s", (int)arg_len, (const char *)arg);
        return answer(text, out, out_len);
    }
    if (op_len == 4 && memcmp(op, "info", 4) == 0)
        return answer("{\"name\":\"hello\"}", out, out_len);
    if (op_len == 4 && memcmp(op, "tick", 4) == 0) {
        pending = 1;
        wake_host();
        return 0;
    }
    return -1;
}

int32_t lf_plugin_poll(uint8_t **out, size_t *out_len) {
    if (!pending) return 0;
    pending = 0;
    return answer("{\"ticks\":1}", out, out_len);
}

void lf_plugin_free(uint8_t *ptr, size_t len) { (void)len; free(ptr); }
