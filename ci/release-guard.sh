#!/bin/bash
set -eu
# Installed outside the checkout by the runner administrator.
test "$GITHUB_REPOSITORY" = jagajaga/rr-diagnostics
test "$GITHUB_REF" = refs/heads/main
test "$GITHUB_EVENT_NAME" = push
test "$GITHUB_WORKFLOW_REF" = jagajaga/rr-diagnostics/.github/workflows/release.yml@refs/heads/main
test "$(id -un)" = rr-ci
