#!/usr/bin/env bash
set -euo pipefail
# The host controller uses only the runner's standard library. Don't fetch a
# host toolchain or dependencies. The gate itself uses Go pinned in the image.
export GO111MODULE=off GOTOOLCHAIN=local
if [[ -n ${PUBLISHED_IMAGE:-} ]]; then
    [[ $PUBLISHED_IMAGE =~ ^ghcr\.io/epicblackwolfz/scarlett-rs-ci@sha256:[a-f0-9]{64}$ ]]
    docker pull --platform linux/amd64 "$PUBLISHED_IMAGE"
    image=$PUBLISHED_IMAGE
else
    image=$(go run ./tools/quality/cmd/ci-image/main.go "${IMAGE_MODE:-select}")
fi
seconds=$(( $(date +%s) - CI_JOB_START ))
size=$(docker image inspect "$image" --format '{{.Size}}')
printf 'Image %s, %s bytes; setup to verify: **%ss**\n' "$image" "$size" "$seconds" | tee -a "$GITHUB_STEP_SUMMARY"
go run ./tools/quality/cmd/ci-image/main.go verify "$image"
