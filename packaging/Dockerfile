# SPDX-License-Identifier: MIT
# Built by .github/workflows/publish.yml from the static binaries of the GitHub release, one
# per architecture in linux/amd64 and linux/arm64. The image holds nothing else.
FROM scratch
ARG TARGETARCH
COPY linux/${TARGETARCH}/ /
USER 65532:65532
WORKDIR /work
ENTRYPOINT ["/krapfli"]
