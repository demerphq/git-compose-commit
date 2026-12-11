"""Local tests for packaging and installers. No network or publication."""
import os
from pathlib import Path
import platform
import re
import subprocess
import tarfile
import tempfile
import tomllib
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
BINARY = ROOT / "target/debug/git-compose-commit"
TEXT_BINARY = ROOT / "target/debug/cli-compose-text"
TARGETS = [
    "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin", "aarch64-apple-darwin", "x86_64-pc-windows-msvc",
]


class DistributionTests(unittest.TestCase):
    def test_documented_skill_synchronization(self):
        guide = (ROOT / "docs/agents.md").read_text()
        section = guide.split("## Synchronize skill directories", 1)[1]
        script = re.search(r"```sh\n(.*?)\n```", section, re.S).group(1)
        env = {**os.environ, "PATH": str(ROOT / "target/debug") + os.pathsep + os.environ["PATH"]}
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            files = list((Path(tmp) / ".claude/skills").glob("*/SKILL.md"))
            self.assertEqual(len(files), 3)
            self.assertTrue(all(path.with_name(".clias").is_file() for path in files))
            before = {path: path.read_bytes() for path in files}
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(before, {path: path.read_bytes() for path in files})

            # The same version is left alone, so a local edit survives a rerun.
            files[0].write_bytes(b"local change")
            before[files[0]] = b"local change"
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(before, {path: path.read_bytes() for path in files})

            files[0].with_name(".clias").unlink()
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(before, {path: path.read_bytes() for path in files})
        with tempfile.TemporaryDirectory() as tmp:
            existing = Path(tmp) / ".claude/skills/cli-edit-text/SKILL.md"
            existing.parent.mkdir(parents=True)
            existing.write_text("keep this")
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(existing.read_text(), "keep this")
            self.assertEqual(list((Path(tmp) / ".claude/skills").glob("*/SKILL.md")), [existing])

            backup = existing.parent.rename(Path(tmp) / "prior-installation")
            result = subprocess.run(["sh", "-c", script], cwd=tmp, env={**env, "HOME": tmp}, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(existing.with_name(".clias").is_file())
            self.assertEqual((backup / "SKILL.md").read_text(), "keep this")

    def test_documented_removal_of_retired_skills(self):
        guide = (ROOT / "docs/agents.md").read_text()
        section = guide.split("## Remove retired skills", 1)[1]
        script = re.search(r"```sh\n(.*?)\n```", section, re.S).group(1)
        ours = "github.com/demerphq/git-compose-commit 1\n"
        with tempfile.TemporaryDirectory() as tmp:
            skills = Path(tmp) / ".claude/skills"
            for name, marker in [("cli-compose-bubbles", ours), ("cli-compose-documents", ours),
                                 ("cli-compose-text", ours), ("cli-edit-text", ours),
                                 ("cli-compose-lists", None),
                                 ("cli-compose-tables", "example.com/other 1\n")]:
                (skills / name).mkdir(parents=True)
                if marker:
                    (skills / name / ".clias").write_text(marker)
            result = subprocess.run(["sh", "-c", script], env={**os.environ, "HOME": tmp},
                                    capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(sorted(path.name for path in skills.iterdir()),
                             ["cli-compose-lists", "cli-compose-tables", "cli-compose-text", "cli-edit-text"])

    def test_artifacts_and_shell_installer(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dist = root / "releases" / ("v" + VERSION)
            for target in TARGETS:
                subprocess.run(["python3", "scripts/package-release.py", "--version", VERSION,
                                "--target", target, "--binary", str(BINARY),
                                "--text-binary", str(TEXT_BINARY), "--out", str(dist)],
                               cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
            subprocess.run(["python3", "scripts/validate-release.py", str(dist)],
                           cwd=ROOT, check=True, capture_output=True)
            tar_path = dist / f"git-compose-commit-v{VERSION}-x86_64-unknown-linux-musl.tar.gz"
            zip_path = dist / f"git-compose-commit-v{VERSION}-x86_64-pc-windows-msvc.zip"
            with tarfile.open(tar_path) as archive:
                tar_readme = archive.extractfile("README.md").read()
                tar_notices = archive.extractfile("THIRD-PARTY-LICENSES.txt").read()
            with zipfile.ZipFile(zip_path) as archive:
                zip_readme = archive.read("README.md")
                zip_notices = archive.read("THIRD-PARTY-LICENSES.txt")
            for readme in (tar_readme, zip_readme):
                self.assertIn(b"brew install demerphq/tap/git-compose-commit", readme)
                self.assertNotIn(b"Before the first release", readme)
            clias_license = (ROOT / "src/clias.LICENSE").read_text().encode()
            for notices in (tar_notices, zip_notices):
                self.assertIn(clias_license, notices)
            formula = subprocess.run(["python3", "scripts/render-homebrew.py", str(dist)],
                                     cwd=ROOT, check=True, capture_output=True, text=True).stdout
            self.assertEqual(formula.count("sha256 "), 4)
            if platform.system() != "Linux" or platform.machine() != "x86_64":
                self.skipTest("shell installer smoke test needs Linux x86-64")
            dest = root / "bin"
            env = {**os.environ, "GIT_COMPOSE_COMMIT_RELEASE_BASE": (root / "releases").as_uri(),
                   "GIT_COMPOSE_COMMIT_INSTALL_DIR": str(dest)}
            command = ["sh", "scripts/install.sh", "v" + VERSION]
            subprocess.run(command, cwd=ROOT, env=env, check=True, capture_output=True)
            installed = dest / "git-compose-commit"
            self.assertEqual(installed.read_bytes(), BINARY.read_bytes())
            self.assertEqual((dest / "cli-compose-text").read_bytes(), TEXT_BINARY.read_bytes())
            conflict = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True)
            self.assertNotEqual(conflict.returncode, 0)
            self.assertIn("use --force", conflict.stderr)
            self.assertEqual(installed.read_bytes(), BINARY.read_bytes())
            subprocess.run(command + ["--force"], cwd=ROOT, env=env, check=True, capture_output=True)

            partial = root / "partial"
            partial.mkdir()
            (partial / "git-compose-commit").write_bytes(b"existing")
            partial_env = {**env, "GIT_COMPOSE_COMMIT_INSTALL_DIR": str(partial)}
            conflict = subprocess.run(command, cwd=ROOT, env=partial_env, capture_output=True)
            self.assertNotEqual(conflict.returncode, 0)
            self.assertEqual((partial / "git-compose-commit").read_bytes(), b"existing")
            self.assertFalse((partial / "cli-compose-text").exists())

            link_dir = root / "links"
            link_dir.mkdir()
            (link_dir / "git-compose-commit").symlink_to(partial / "git-compose-commit")
            link_env = {**env, "GIT_COMPOSE_COMMIT_INSTALL_DIR": str(link_dir)}
            linked = subprocess.run(command + ["--force"], cwd=ROOT, env=link_env, capture_output=True)
            self.assertNotEqual(linked.returncode, 0)
            self.assertEqual((partial / "git-compose-commit").read_bytes(), b"existing")

            installed.write_bytes(b"old git")
            (dest / "cli-compose-text").write_bytes(b"old text")
            shim_dir = root / "shim"
            shim_dir.mkdir()
            shim = shim_dir / "mv"
            shim.write_text('#!/bin/sh\ncase "$*" in *new-cli-compose-text*) exit 1;; esac\nexec /bin/mv "$@"\n')
            shim.chmod(0o755)
            failure_env = {**env, "PATH": str(shim_dir) + os.pathsep + env["PATH"]}
            failed_upgrade = subprocess.run(command + ["--force"], cwd=ROOT, env=failure_env, capture_output=True)
            self.assertNotEqual(failed_upgrade.returncode, 0)
            self.assertEqual(installed.read_bytes(), b"old git")
            self.assertEqual((dest / "cli-compose-text").read_bytes(), b"old text")
            subprocess.run(command + ["--force"], cwd=ROOT, env=env, check=True, capture_output=True)
            archive = dist / f"git-compose-commit-v{VERSION}-x86_64-unknown-linux-musl.tar.gz"
            archive.write_bytes(archive.read_bytes() + b"tampered")
            invalid = subprocess.run(["python3", "scripts/validate-release.py", str(dist)],
                                     cwd=ROOT, capture_output=True)
            self.assertNotEqual(invalid.returncode, 0)
            failure = subprocess.run(command + ["--force"], cwd=ROOT, env=env, capture_output=True, text=True)
            self.assertNotEqual(failure.returncode, 0)
            self.assertIn("Checksum mismatch", failure.stderr)
            self.assertEqual(installed.read_bytes(), BINARY.read_bytes())

    def test_extractor_rejects_traversal(self):
        paths = b"5 1\na/oneX"
        prefix = b"AGENT-USAGE/1\n"
        with tempfile.TemporaryDirectory() as tmp:
            for stream in [prefix + b"6 1\na/../xX0 0\n",
                           prefix + b"5 10\na/oneshort",
                           prefix + paths + paths + b"0 0\n",
                           prefix + paths + b"0 0\nextra"]:
                result = subprocess.run(["python3", "scripts/extract-agent-skills.py", tmp],
                                        cwd=ROOT, input=stream, capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(any(Path(tmp).iterdir()))

    def test_extractor_accepts_header_line_endings_and_preserves_binary(self):
        payload = b"\x00\r\n\xff\n"
        for ending in (b"\n", b"\r\n", b"\r"):
            with self.subTest(ending=ending), tempfile.TemporaryDirectory() as tmp:
                stream = ending.join([b"AGENT-USAGE/1", b"6 5", b"tool/x" + payload + b"0 0", b""])
                result = subprocess.run(["python3", "scripts/extract-agent-skills.py", tmp],
                                        cwd=ROOT, input=stream, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual((Path(tmp) / "tool/x").read_bytes(), payload)


if __name__ == "__main__":
    unittest.main()
