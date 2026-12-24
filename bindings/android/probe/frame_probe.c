/* Generic bounded headless frame demonstration. No Android or JVM dependency. */
#include "frame_probe.h"
#include <gibson.h>
#include <stdlib.h>
#include <string.h>

static void u16le(uint8_t *p, uint16_t n) {
    p[0] = (uint8_t)n;
    p[1] = (uint8_t)(n >> 8);
}

static int color(uint8_t *p, gibson_color_t c) {
    if (c.color_type < GIBSON_COLOR_RESET || c.color_type > GIBSON_COLOR_RGB) return -2;
    p[0] = (uint8_t)c.color_type;
    p[1] = c.r;
    p[2] = c.g;
    p[3] = c.b;
    return 0;
}

int gbp_frame(int cols, int rows, int key, uint8_t **out, size_t *out_len) {
    gibson_context_t *ctx = NULL;
    gibson_node_t *node = NULL;
    gibson_cell_t *cells = NULL;
    uint8_t *packet = NULL;
    size_t count, written = 0, at = GBP_HEADER_LEN;
    uint16_t actual_cols = 0, actual_rows = 0;
    int rc = -2, accepted = 0;
    if (!out || !out_len) return -1;
    *out = NULL;
    *out_len = 0;
    if (cols < 1 || cols > GBP_MAX_COLS || rows < 1 || rows > GBP_MAX_ROWS ||
        (key != 0 && key != 'A' && key != 'B')) return -1;
    if (gibson_abi_version() != GIBSON_ABI_VERSION) return -2;
    count = (size_t)cols * (size_t)rows;
    cells = calloc(count, sizeof(*cells));
    packet = malloc(GBP_HEADER_LEN + count * (GBP_RECORD_LEN + GBP_MAX_GLYPH));
    if (!cells || !packet) goto done;
#define GBP_CHECK(call) do { if ((call) != GIBSON_OK) goto done; } while (0)
    GBP_CHECK(gibson_create_headless_context(GIBSON_MODE_FULLSCREEN,
                                            (uint16_t)cols, (uint16_t)rows, &ctx));
    if (key) {
        gibson_event_t ev = {0}, reply = {0};
        uint32_t kind = 0;
        ev.event_type = GIBSON_EVENT_KEY;
        ev.key_code = (uint32_t)key;
        GBP_CHECK(gibson_push_event_kind(ctx, &ev, GIBSON_KEY_KIND_CHAR));
        GBP_CHECK(gibson_poll_event_kind(ctx, 0, &reply, &kind));
        if (reply.event_type != GIBSON_EVENT_KEY || reply.key_code != (uint32_t)key ||
            kind != GIBSON_KEY_KIND_CHAR) goto done;
        accepted = (int)reply.key_code;
    }
    /* Fixture contains a wide CJK glyph and a 25-byte family ZWJ cluster.
       It is rendered by Gibson, not assembled as a mock framebuffer. */
    const char *text = accepted == 'B' ? "GIBSON B 界 👨‍👩‍👧‍👦" :
                       accepted == 'A' ? "GIBSON A 界 👨‍👩‍👧‍👦" :
                                         "GIBSON - 界 👨‍👩‍👧‍👦";
    gibson_style_t style = {0};
    style.fg.color_type = GIBSON_COLOR_RGB;
    style.fg.r = 70; style.fg.g = 220; style.fg.b = 140;
    style.bg.color_type = GIBSON_COLOR_RGB;
    style.bg.r = 12; style.bg.g = 16; style.bg.b = 20;
    style.bold = 1;
    GBP_CHECK(gibson_node_text(text, &style, GIBSON_WRAP_NONE, &node));
    /* Valid non-null arguments: FFI takes ownership even if a panic interrupts it. */
    {
        gibson_node_t *moved = node;
        node = NULL;
        GBP_CHECK(gibson_set_root_node(ctx, moved));
    }
    GBP_CHECK(gibson_render(ctx));
    GBP_CHECK(gibson_get_frame_size(ctx, &actual_cols, &actual_rows));
    if (actual_cols != (uint16_t)cols || actual_rows != (uint16_t)rows) goto done;
    GBP_CHECK(gibson_get_frame_cells(ctx, 0, 0, cells, count, &written));
    if (written != count) goto done;
    memcpy(packet, "GBP1", 4);
    u16le(packet + 4, actual_cols);
    u16le(packet + 6, actual_rows);
    packet[8] = (uint8_t)accepted;
    for (size_t i = 0; i < count; ++i) {
        const gibson_cell_t *c = &cells[i];
        uint8_t full[GBP_MAX_GLYPH];
        const uint8_t *glyph = c->glyph;
        size_t length = c->glyph_len;
        if (length > GIBSON_CELL_GLYPH_CAP || c->width > 2 ||
            c->is_continuation > 1 || c->transparent > 1) goto done;
        if (c->_reserved[0]) {
            GBP_CHECK(gibson_get_frame_cell_glyph(ctx, (uint16_t)(i % (size_t)cols),
                                               (uint16_t)(i / (size_t)cols),
                                               full, sizeof(full), &length));
            if (length > sizeof(full)) goto done; /* refuse, never silently truncate */
            glyph = full;
        }
        packet[at] = c->width;
        packet[at + 1] = (uint8_t)(c->is_continuation | (c->transparent << 1));
        if (color(packet + at + 2, c->style.fg) || color(packet + at + 6, c->style.bg)) goto done;
        packet[at + 10] = (uint8_t)((!!c->style.bold) | ((!!c->style.dim) << 1) |
                            ((!!c->style.italic) << 2) | ((!!c->style.underline) << 3) |
                            ((!!c->style.reverse) << 4));
        u16le(packet + at + 11, (uint16_t)length);
        memcpy(packet + at + GBP_RECORD_LEN, glyph, length);
        at += GBP_RECORD_LEN + length;
    }
    *out = packet;
    *out_len = at;
    packet = NULL;
    rc = 0;
done:
    if (node) gibson_node_free(node);
    if (ctx) gibson_destroy_context(ctx);
    free(cells);
    free(packet);
    return rc;
#undef GBP_CHECK
}
