#ifndef GIBSON_ANDROID_FRAME_PROBE_H
#define GIBSON_ANDROID_FRAME_PROBE_H

#include <stddef.h>
#include <stdint.h>

/* Experimental demo format, NOT the public Gibson ABI. No retained native handle. */
#define GBP_MAX_COLS 80
#define GBP_MAX_ROWS 40
#define GBP_MAX_GLYPH 128
#define GBP_HEADER_LEN 9
#define GBP_RECORD_LEN 13
#define GBP_MAX_OUTPUT (GBP_HEADER_LEN + GBP_MAX_COLS * GBP_MAX_ROWS * (GBP_RECORD_LEN + GBP_MAX_GLYPH))

/* Returns 0 on success or -1 on bounded argument error, -2 on native failure.
   On success caller owns *out and releases it with free(). */
int gbp_frame(int cols, int rows, int key, uint8_t **out, size_t *out_len);

#endif
