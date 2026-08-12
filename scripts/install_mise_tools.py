#!/usr/bin/env python3
"""Install repository-owned mise tools without going through a shell."""

from pathlib import Path
import subprocess
import sys
import tomllib


REPO_ROOT = Path(__file__).resolve().parents[1]


def selectors() -> list[str]:
    with (REPO_ROOT / "mise.toml").open("rb") as mise_file:
        mise_config = tomllib.load(mise_file)
    with (REPO_ROOT / "rust-toolchain.toml").open("rb") as toolchain_file:
        toolchain_config = tomllib.load(toolchain_file)

    tools = mise_config.get("tools", {})
    result = [f"{tool}@{version}" for tool, version in tools.items()]
    result.append(f"rust@{toolchain_config['toolchain']['channel']}")
    return result


def main() -> int:
    return subprocess.run(
        ["mise", "install", "--locked", *selectors()],
        cwd=REPO_ROOT,
        check=False,
    ).returncode


if __name__ == "__main__":
    sys.exit(main())
