#!/usr/bin/env bash
# Installs what the videos of the site need on an Ubuntu runner of the Pages build (#2014), run at the
# repository root after `pnpm install`: ffmpeg and Playwright's Chromium with its system libraries for
# `pnpm videos:app` (#2012). The tools of `pnpm videos:console` (vhs, ttyd and the release binaries, #2013) are
# added here by that issue, so the `pre-build` input of pages.yml stays one call of this script.
set -euo pipefail

sudo apt-get update
sudo apt-get install -y --no-install-recommends ffmpeg
pnpm exec playwright install --with-deps chromium
