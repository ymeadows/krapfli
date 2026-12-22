# Releasing and packaging

One set of binaries is built per release, and every package manager ships those same files.

| Where | Name | How it is published |
| --- | --- | --- |
| GitHub release | archives, `.deb`, `.rpm`, `.apk` | `release.yml` drafts it, a maintainer publishes it |
| crates.io | `krapfli-cli` and the library crates | `publish.yml`, trusted publishing |
| npm | `krapfli`, `vite-plugin-krapfli`, `krapfli-webpack-plugin`, `@ymeadows/krapfli-*` (binaries) | `publish.yml` stages, a maintainer approves with 2FA |
| PyPI | `krapfli` | `publish.yml`, trusted publishing |
| Container | `ghcr.io/ymeadows/krapfli` | `publish.yml` |
| Homebrew | `ymeadows/tap/krapfli` | the [tap](https://github.com/ymeadows/homebrew-tap) checks for a new release every hour |

## Making a release

1. Run `packaging/set_version.py X.Y.Z`, update `CHANGELOG.md`, and merge.
2. Run `extended.yml` on that commit. If the build or packaging changed, also do a dry run:
   `gh workflow run release.yml --ref main -f dry-run-tag=vX.Y.Z`.
3. Tag it and push the tag: `git tag -a vX.Y.Z -m "krapfli X.Y.Z" && git push origin vX.Y.Z`.
4. When `release.yml` finishes, review the draft release and publish it. This cannot be undone:
   releases are immutable, and registries never accept the same version twice.
5. When `publish.yml` finishes, approve the seven staged packages on npmjs.com.

If a registry job fails, fix the cause and run it again with
`gh workflow run publish.yml --ref vX.Y.Z`. Versions that are already published are skipped.
To update Homebrew without waiting for the hour, run
`gh workflow run update.yml --repo ymeadows/homebrew-tap`.

## Security design

- **SLSA v1 Build Level 3.** `build.yml` is an isolated reusable workflow on GitHub-hosted
  runners. The jobs that compile code have no signing permission, nothing is cached, and the
  signed provenance names `build.yml` and the tag.
- **Verify before use.** `publish.yml` and the Homebrew tap build nothing. They check the
  provenance of every file (`download_verified.sh`) before they pass it on.
- **No stored registry tokens.** crates.io, npm, and PyPI trust `publish.yml` in a named GitHub
  environment, and the environments accept only `v*` tags.
- **A person approves npm.** The workflow can only stage a version there, so control of this
  repository alone cannot change what npm users install.
- **Immutable releases and tags.** A published release's files and tag cannot be replaced.
- **TUF.** The signatures are Sigstore signatures, and Sigstore's trust root is distributed and
  rotated with [The Update Framework](https://theupdateframework.io/). krapfli has no TUF
  repository of its own, because none of these package managers would consult it.

The binaries are not notarized by Apple, and the `.deb`, `.rpm`, and `.apk` files carry no
package signature. Verify those with `gh attestation verify`.

## One-time setup

- **Allowed actions:** the repository runs only the actions listed under Settings, Actions,
  General. The three that only `publish.yml` uses are listed by commit, so when Dependabot updates
  one of them, update its entry too. Otherwise GitHub refuses to start the workflow
  ("startup failure"), and the dry run does not catch that.
- **npm:** create the `ymeadows` organization, run `npm login`, then `packaging/bootstrap_npm.sh`
  in a terminal window.
  After the first release, set each package's publishing access to "Require two-factor
  authentication and disallow tokens".
- **PyPI:** add a pending trusted publisher: project `krapfli`, owner `ymeadows`, repository
  `krapfli`, workflow `publish.yml`, environment `pypi`.
- **crates.io:** the first version of each crate needs a token. From the release tag, run
  `cargo publish --workspace --locked`, then revoke the token. In each crate's settings, add a
  trusted publisher (`ymeadows`, `krapfli`, `publish.yml`, environment `crates-io`) and require
  trusted publishing.
- **Container:** after the first push, make the package public in its GitHub settings.
