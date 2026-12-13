// SPDX-License-Identifier: MIT
/*
 * refenc: one-shot file compressor over the pinned upstream Brotli encoder
 * library that exposes every public encoder parameter on the command line.
 * Benchmark tooling only. Parameters not given on the command line are left
 * unset so the encoder applies its own defaults.
 *
 * Usage: refenc [options] INPUT OUTPUT
 *   -q N, --quality N            0..11
 *   --lgwin N                    10..24 (up to 30 with --large-window)
 *   --lgblock N                  16..24 (0 = encoder default)
 *   --mode N|generic|text|font   0|1|2
 *   --size-hint N                total input size hint in bytes
 *   --disable-lcm                disable literal context modeling
 *   --npostfix N                 0..3
 *   --ndirect N                  0..(15<<npostfix) in steps of (1<<npostfix)
 *   --large-window               enable large window brotli
 *   --stream-offset N            bytes already processed by another instance
 *   --api stream|oneshot         BrotliEncoderCompressStream (default) or
 *                                BrotliEncoderCompress (ignores most params)
 * Prints the compressed size in bytes on stdout.
 */
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <brotli/encode.h>

typedef struct {
  const char* name;
  BrotliEncoderParameter id;
  int has_value;
  uint32_t value;
} Param;

static int read_file(const char* path, uint8_t** data, size_t* len) {
  FILE* f = fopen(path, "rb");
  if (!f) return 0;
  size_t cap = 1 << 16, n = 0;
  uint8_t* buf = (uint8_t*)malloc(cap);
  if (!buf) { fclose(f); return 0; }
  for (;;) {
    if (n == cap) {
      cap *= 2;
      uint8_t* nb = (uint8_t*)realloc(buf, cap);
      if (!nb) { free(buf); fclose(f); return 0; }
      buf = nb;
    }
    size_t r = fread(buf + n, 1, cap - n, f);
    if (r == 0) break;
    n += r;
  }
  int err = ferror(f);
  fclose(f);
  if (err) { free(buf); return 0; }
  *data = buf;
  *len = n;
  return 1;
}

static void usage(void) {
  fputs("usage: refenc [-q N] [--lgwin N] [--lgblock N] [--mode generic|text|font]\n"
        "              [--size-hint N] [--disable-lcm] [--npostfix N] [--ndirect N]\n"
        "              [--large-window] [--stream-offset N] [--api stream|oneshot]\n"
        "              INPUT OUTPUT\n", stderr);
}

int main(int argc, char** argv) {
  Param params[] = {
    {"quality", BROTLI_PARAM_QUALITY, 0, 0},
    {"lgwin", BROTLI_PARAM_LGWIN, 0, 0},
    {"lgblock", BROTLI_PARAM_LGBLOCK, 0, 0},
    {"mode", BROTLI_PARAM_MODE, 0, 0},
    {"size_hint", BROTLI_PARAM_SIZE_HINT, 0, 0},
    {"disable_lcm", BROTLI_PARAM_DISABLE_LITERAL_CONTEXT_MODELING, 0, 0},
    {"npostfix", BROTLI_PARAM_NPOSTFIX, 0, 0},
    {"ndirect", BROTLI_PARAM_NDIRECT, 0, 0},
    {"large_window", BROTLI_PARAM_LARGE_WINDOW, 0, 0},
    {"stream_offset", BROTLI_PARAM_STREAM_OFFSET, 0, 0},
  };
  enum { P_Q, P_LGWIN, P_LGBLOCK, P_MODE, P_HINT, P_LCM, P_NPF, P_NDIR, P_LW, P_OFF };
  int oneshot = 0;
  const char* in_path = NULL;
  const char* out_path = NULL;

  for (int i = 1; i < argc; i++) {
    const char* a = argv[i];
    int idx = -1;
    int flag = 0;
    if (!strcmp(a, "-q") || !strcmp(a, "--quality")) idx = P_Q;
    else if (!strcmp(a, "--lgwin")) idx = P_LGWIN;
    else if (!strcmp(a, "--lgblock")) idx = P_LGBLOCK;
    else if (!strcmp(a, "--mode")) idx = P_MODE;
    else if (!strcmp(a, "--size-hint")) idx = P_HINT;
    else if (!strcmp(a, "--disable-lcm")) { idx = P_LCM; flag = 1; }
    else if (!strcmp(a, "--npostfix")) idx = P_NPF;
    else if (!strcmp(a, "--ndirect")) idx = P_NDIR;
    else if (!strcmp(a, "--large-window")) { idx = P_LW; flag = 1; }
    else if (!strcmp(a, "--stream-offset")) idx = P_OFF;
    else if (!strcmp(a, "--api")) {
      if (++i >= argc) { usage(); return 2; }
      if (!strcmp(argv[i], "oneshot")) oneshot = 1;
      else if (!strcmp(argv[i], "stream")) oneshot = 0;
      else { usage(); return 2; }
      continue;
    } else if (a[0] == '-' && a[1] != 0) { usage(); return 2; }
    else {
      if (!in_path) in_path = a;
      else if (!out_path) out_path = a;
      else { usage(); return 2; }
      continue;
    }
    if (flag) {
      params[idx].has_value = 1;
      params[idx].value = 1;
      continue;
    }
    if (++i >= argc) { usage(); return 2; }
    const char* v = argv[i];
    uint32_t val;
    if (idx == P_MODE && !strcmp(v, "generic")) val = BROTLI_MODE_GENERIC;
    else if (idx == P_MODE && !strcmp(v, "text")) val = BROTLI_MODE_TEXT;
    else if (idx == P_MODE && !strcmp(v, "font")) val = BROTLI_MODE_FONT;
    else {
      char* end = NULL;
      errno = 0;
      unsigned long long x = strtoull(v, &end, 10);
      if (errno || !end || *end || x > 0xFFFFFFFFull) {
        fprintf(stderr, "refenc: bad value '%s' for %s\n", v, a);
        return 2;
      }
      val = (uint32_t)x;
    }
    params[idx].has_value = 1;
    params[idx].value = val;
  }
  if (!in_path || !out_path) { usage(); return 2; }

  uint8_t* in = NULL;
  size_t in_len = 0;
  if (!read_file(in_path, &in, &in_len)) {
    fprintf(stderr, "refenc: cannot read %s\n", in_path);
    return 1;
  }

  uint8_t* out = NULL;
  size_t out_len = 0;

  if (oneshot) {
    int q = params[P_Q].has_value ? (int)params[P_Q].value : BROTLI_DEFAULT_QUALITY;
    int w = params[P_LGWIN].has_value ? (int)params[P_LGWIN].value : BROTLI_DEFAULT_WINDOW;
    int m = params[P_MODE].has_value ? (int)params[P_MODE].value : BROTLI_DEFAULT_MODE;
    out_len = BrotliEncoderMaxCompressedSize(in_len);
    if (out_len == 0) out_len = in_len + 1024;
    out = (uint8_t*)malloc(out_len);
    if (!out) { fputs("refenc: out of memory\n", stderr); return 1; }
    if (!BrotliEncoderCompress(q, w, (BrotliEncoderMode)m, in_len, in, &out_len, out)) {
      fputs("refenc: BrotliEncoderCompress failed\n", stderr);
      return 1;
    }
  } else {
    BrotliEncoderState* s = BrotliEncoderCreateInstance(NULL, NULL, NULL);
    if (!s) { fputs("refenc: out of memory\n", stderr); return 1; }
    /* Large window must be set before lgwin so lgwin > 24 is accepted. */
    static const int order[] = {P_LW, P_Q, P_MODE, P_LGWIN, P_LGBLOCK, P_HINT,
                                P_LCM, P_NPF, P_NDIR, P_OFF};
    for (size_t k = 0; k < sizeof(order) / sizeof(order[0]); k++) {
      Param* p = &params[order[k]];
      if (!p->has_value) continue;
      if (!BrotliEncoderSetParameter(s, p->id, p->value)) {
        fprintf(stderr, "refenc: parameter %s=%u rejected\n", p->name, p->value);
        return 1;
      }
    }
    size_t cap = BrotliEncoderMaxCompressedSize(in_len);
    if (cap == 0) cap = in_len + (in_len >> 2) + 1024;
    cap += 1024;
    out = (uint8_t*)malloc(cap);
    if (!out) { fputs("refenc: out of memory\n", stderr); return 1; }
    size_t avail_in = in_len;
    const uint8_t* next_in = in;
    size_t avail_out = cap;
    uint8_t* next_out = out;
    size_t total = 0;
    if (!BrotliEncoderCompressStream(s, BROTLI_OPERATION_FINISH, &avail_in, &next_in,
                                     &avail_out, &next_out, &total)) {
      fputs("refenc: BrotliEncoderCompressStream failed\n", stderr);
      return 1;
    }
    if (avail_in != 0 || !BrotliEncoderIsFinished(s)) {
      fputs("refenc: output buffer too small\n", stderr);
      return 1;
    }
    out_len = (size_t)(next_out - out);
    BrotliEncoderDestroyInstance(s);
  }

  FILE* f = fopen(out_path, "wb");
  if (!f) { fprintf(stderr, "refenc: cannot write %s\n", out_path); return 1; }
  if (out_len && fwrite(out, 1, out_len, f) != out_len) {
    fputs("refenc: write failed\n", stderr);
    fclose(f);
    return 1;
  }
  if (fclose(f) != 0) { fputs("refenc: close failed\n", stderr); return 1; }
  printf("%zu\n", out_len);
  free(in);
  free(out);
  return 0;
}
