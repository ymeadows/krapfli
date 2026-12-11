# Third-party notices

## Google Brotli C encoder (v1.2.1)

- Location: `crates/krapfli-cref/vendor/brotli/` (optional, isolated crate `krapfli-cref`)
- Upstream: https://github.com/google/brotli, tag v1.2.1, commit db24a98aed38a16de78cc05ca15cdd8dc2a0d92d
- Contents: unmodified `c/common`, `c/enc`, and four public headers from `c/include/brotli`. The decoder is not included. See `crates/krapfli-cref/VENDORED.md` for the file list and SHA-256 hashes.
- Purpose: produces the baseline encoding that krapfli output is compared against. It is not part of the krapfli encoder itself.
- License: MIT

```
Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

