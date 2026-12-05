#!/usr/bin/env bash
# Wrapper kept for release.yml: the sidecar build lives in scripts/prepare-sidecar.mts (#1660), which runs the same on
# Linux, macOS and Windows. Usage: scripts/prepare-sidecar.sh [target-triple | --dev]
set -euo pipefail
exec node "$(dirname "$0")/prepare-sidecar.mts" "$@"
