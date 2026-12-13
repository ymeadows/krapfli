# Conformance suites not imported yet

Only one suite is imported so far: the Google Brotli test data in `google-brotli/` (see its
`SOURCE.txt` and `LICENSE`). `docs/development/PROJECT_REQUIREMENTS.md` section 8.3 asks for more,
and a skipped vector needs a written reason, so this file is that record. It is also a to-do list
for contributors.

The licenses below are what the upstream projects are generally known to use. They were NOT
checked against a pinned commit here. Before importing anything, pin a commit, read the license
file in that commit, and record both in a `SOURCE.txt` next to the vectors (as `google-brotli/`
does).

| Suite | License (verify before import) | Why it is not imported yet |
| --- | --- | --- |
| dropbox/rust-brotli and rust-brotli-decompressor test data | BSD-3-Clause or MIT (dual) | Not fetched. Nobody has chosen the files to copy or pinned a commit. |
| andybalholm/brotli test vectors (Go) | MIT | Not fetched. This is the second independent implementation the requirements name; it also needs a decision on how to run the Go decoder in CI. |
| Web Platform Tests for Brotli content encoding | BSD-3-Clause for most files (some W3C-licensed) | Those tests drive a browser or server rather than supply byte vectors. Extracting vectors needs design work. The one-time browser decode check noted in the README is a manual substitute. |
| RFC 7932 example streams | IETF Trust legal provisions (RFC text); code components are Revised BSD | The RFC has few complete example streams. Nobody has hand-built and cross-checked a set yet. |
| OSS-Fuzz regression inputs (google/brotli and others) | Per project; the inputs live in OSS-Fuzz storage, not a repository | There is no public access path that was tried, and krapfli has no OSS-Fuzz integration yet (see `SECURITY.md`). |

What importing a suite should include, from the requirements: every valid vector decodes to its
expected output with krapfli's decoder, every invalid vector is rejected, and every valid vector's
decoded content round-trips through the encoder at each effort preset and decodes with the
reference decoder.
