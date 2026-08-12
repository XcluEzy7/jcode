set dotenv-load := false
set export := true

import 'just/dev.just'
import 'just/quality.just'
import 'just/test.just'
import 'just/ci.just'
import 'just/custom.just'
import 'just/release.just'

default:
    @just --list

setup:
    @command -v mise >/dev/null || { echo "mise is required: https://mise.jdx.dev" >&2; exit 1; }
    @python3 scripts/install_mise_tools.py
    @mise exec -- prek install --hook-type pre-commit --hook-type pre-push
    @cargo metadata --locked --format-version 1 >/dev/null
    @just custom-check
    @just custom-doctor
