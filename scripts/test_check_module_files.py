#!/usr/bin/env python3
"""Tests for Jujutsu repository discovery in the module-file guardrail."""

from __future__ import annotations

import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_module_files as checker  # noqa: E402


def write_executable(directory: Path, name: str, body: str) -> None:
    path = directory / name
    path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


class RepositoryDiscoveryTests(unittest.TestCase):
    def test_jj_repository_uses_root_and_file_list(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir) / "repo"
            bin_dir = Path(temp_dir) / "bin"
            root.mkdir()
            bin_dir.mkdir()
            write_executable(
                bin_dir,
                "jj",
                """
                if [ "$1" = "root" ]; then
                    printf '%s\\n' "$REPO_ROOT"
                elif [ "$1" = "file" ] && [ "$2" = "list" ]; then
                    printf 'src/main.rs\\nREADME.md\\n'
                else
                    exit 1
                fi
                """,
            )

            with patch.dict(
                os.environ,
                {"PATH": str(bin_dir), "REPO_ROOT": str(root)},
                clear=False,
            ):
                self.assertEqual(root, checker.repo_root_from_jj())
                self.assertEqual([root / "src/main.rs"], checker.tracked_rust_files(root))

    def test_jj_repository_reports_command_failures(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir) / "repo"
            bin_dir = Path(temp_dir) / "bin"
            root.mkdir()
            bin_dir.mkdir()
            write_executable(bin_dir, "jj", "exit 1")

            with patch.dict(
                os.environ,
                {"PATH": str(bin_dir), "REPO_ROOT": str(root)},
                clear=False,
            ):
                with self.assertRaisesRegex(RuntimeError, "Jujutsu command failed"):
                    checker.repo_root_from_jj()

    def test_repository_discovery_reports_missing_jj(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            with patch.dict(os.environ, {"PATH": temp_dir}, clear=False):
                with self.assertRaisesRegex(RuntimeError, "jj is required"):
                    checker.repo_root_from_jj()


if __name__ == "__main__":
    unittest.main()
