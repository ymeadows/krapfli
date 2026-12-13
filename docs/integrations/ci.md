# Continuous integration (GitHub Actions)

Two things make CI fast: not rebuilding the `krapfli` binary on every run, and keeping the
compression cache between runs. The cache is content-addressed (SHA-256 of the file, krapfli
version, effort), so entries stay valid across commits, and only files that changed are recompressed.
A restored cache is not trusted: every entry is decoded and compared to its source file before it is
used, so a tampered or corrupt cache costs a recompression, not a bad deploy. Leave `verify` at its
default (on) in CI.

```yaml
name: build
on: [push]

jobs:
  build:
    runs-on: ubuntu-latest
    env:
      # Pin the krapfli revision you tested. Change it to upgrade.
      KRAPFLI_REV: 0000000000000000000000000000000000000000
    steps:
      - uses: actions/checkout@v4

      - uses: actions/setup-node@v4
        with:
          node-version: 22
          cache: npm

      - name: Cache the krapfli binary
        id: krapfli-bin
        uses: actions/cache@v4
        with:
          path: ~/.cargo/bin/krapfli
          key: krapfli-bin-${{ runner.os }}-${{ env.KRAPFLI_REV }}

      - name: Install krapfli
        if: steps.krapfli-bin.outputs.cache-hit != 'true'
        run: cargo install --locked --git https://github.com/ymeadows/krapfli --rev "$KRAPFLI_REV" krapfli-cli

      - name: Cache compressed output
        uses: actions/cache@v4
        with:
          path: node_modules/.cache/krapfli
          key: krapfli-${{ runner.os }}-${{ hashFiles('package-lock.json') }}-${{ github.sha }}
          restore-keys: |
            krapfli-${{ runner.os }}-${{ hashFiles('package-lock.json') }}-
            krapfli-${{ runner.os }}-

      - run: npm ci
      - run: npm run build   # runs the Vite or webpack plugin, or krapfli-dir
```

Notes:

- The cache key ends in `github.sha` on purpose. `actions/cache` never overwrites an existing key, so
  a key that depended only on the lockfile hash would keep the first run's cache forever and never
  save entries for new or changed files. A unique key saves a fresh cache each run, and
  `restore-keys` restores the most recent one that matches the prefix.
- The lockfile hash is in the key so that a dependency update (which usually changes bundled output
  in bulk) starts a new cache lineage, while `restore-keys` still falls back to the older one.
- Because entries are content-addressed, stale entries are harmless but accumulate. GitHub evicts old
  caches on its own. Delete the cache from the Actions UI if it grows too large.
- Use the same effort in CI as in the cache, since effort is part of the key.
- `cargo install` needs a Rust toolchain and a C compiler. GitHub's Ubuntu runners include both at
  the time of writing, but check the runner image documentation. If the build fails on toolchain
  version, add a Rust setup step.
- On other CI systems, cache `node_modules/.cache/krapfli` and `~/.cargo/bin/krapfli` the same way.
  Or set `cacheDir` to a path your CI already preserves.
- Compressing is the slowest build step. Consider effort 1 on pull requests and effort 5 on release builds.
