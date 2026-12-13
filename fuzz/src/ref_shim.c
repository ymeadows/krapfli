// SPDX-License-Identifier: MIT
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <brotli/decode.h>

/* Returns 1 on success, 0 on error (including trailing input and truncation),
   2 if the output would exceed out_cap. Large-window streams are rejected
   (krapfli rejects them by design). */
int krapfli_ref_decode(const uint8_t* in, size_t in_len, uint8_t* out,
                       size_t out_cap, size_t* out_len, int* err_code) {
  BrotliDecoderState* s = BrotliDecoderCreateInstance(NULL, NULL, NULL);
  if (!s) return 0;
  size_t avail_in = in_len;
  const uint8_t* next_in = in;
  size_t avail_out = out_cap;
  uint8_t* next_out = out;
  int ret = 0;
  *err_code = 0;
  for (;;) {
    BrotliDecoderResult r = BrotliDecoderDecompressStream(
        s, &avail_in, &next_in, &avail_out, &next_out, NULL);
    if (r == BROTLI_DECODER_RESULT_SUCCESS) {
      ret = (avail_in == 0) ? 1 : 0;
      if (!ret) *err_code = 1000;
      break;
    } else if (r == BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT) {
      ret = 2;
      break;
    } else if (r == BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT) {
      ret = 0;
      *err_code = 1001;
      break;
    } else {
      *err_code = (int)BrotliDecoderGetErrorCode(s);
      ret = 0;
      break;
    }
  }
  *out_len = out_cap - avail_out;
  BrotliDecoderDestroyInstance(s);
  return ret;
}

#include "../../third_party/brotli-upstream/c/common/transform.h"
#include "../../third_party/brotli-upstream/c/common/dictionary.h"

/* Applies reference transform `idx` to dictionary word (len, index); returns
   the output length, or -1 for an invalid reference. */
int krapfli_ref_transform(int len, int index, int idx, uint8_t* dst) {
  const BrotliDictionary* d = BrotliGetDictionary();
  const BrotliTransforms* t = BrotliGetTransforms();
  if (len < 4 || len > 24) return -1;
  if (index >= (1 << d->size_bits_by_length[len])) return -1;
  if (idx >= t->num_transforms) return -1;
  const uint8_t* word = &d->data[d->offsets_by_length[len] + index * len];
  return BrotliTransformDictionaryWord(dst, word, len, t, idx);
}

#include "../../third_party/brotli-upstream/c/common/context.h"
int krapfli_ref_context(int mode, int p1, int p2) {
  ContextLut lut = BROTLI_CONTEXT_LUT((ContextType)mode);
  return BROTLI_CONTEXT(p1, p2, lut);
}
