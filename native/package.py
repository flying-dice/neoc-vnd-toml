"""Build, unpack, and verify a release archive for this machine's target."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="Verify that a release tag matches the crate version")
    args = parser.parse_args()
    os.chdir(ROOT)
    version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
    if args.tag and args.tag != f"v{version}":
        parser.error(f"expected v{version}, got {args.tag}")
    target = next(line.split()[1] for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
                  if line.startswith("host: "))
    ext = {"linux": "so", "darwin": "dylib"}[sys.platform]
    check = subprocess.check_call
    check(["cargo", "build", "--locked", "--release", "--lib", "--target", target, "--target-dir", "target"])
    defs = subprocess.check_output(["cargo", "run", "--quiet", "--locked", "--no-default-features",
                                    "--example", "declarations"])
    if defs != Path("types/toml.d.luau").read_bytes():
        raise SystemExit("Generated declarations differ from types/toml.d.luau")
    check(["cargo", "build", "--locked", "--release", "--manifest-path", "host/Cargo.toml", "--target-dir", "host/target"])
    host = ROOT / "host/target/release/toml-test-host"

    packages = {p["name"]: p for p in tomllib.loads(Path("Cargo.lock").read_text())["package"]}
    manifest = dict(name="toml", version=version, target=target, library=f"toml.{ext}", declarations="toml.d.luau",
                    mlua=packages["mlua"]["version"], luauSource=packages["luau0-src"]["version"],
                    mluaIr=packages["mlua-ir"]["source"])
    # Read the marker from the built library itself. The host refuses a marker that differs from
    # the ABI in its own lockfile, so this also checks that host and module pin the same versions.
    built = ROOT / f"target/{target}/release/libtoml.{ext}"
    manifest["abi"] = subprocess.check_output([host, "--module-abi", built], text=True).strip()
    dist = ROOT / "target/dist"
    dist.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dist) as scratch:
        stage = Path(scratch)
        lib = stage / manifest["library"]
        shutil.copy2(built, lib)
        (stage / "toml.d.luau").write_bytes(defs)
        (stage / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        archive = stage / f"toml-{version}-{target}.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            for name in (lib.name, "toml.d.luau", "manifest.json"):
                path = stage / name
                info = tar.gettarinfo(str(path), arcname=name)
                info.mode = 0o755 if name == lib.name else 0o644
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                with path.open("rb") as contents:
                    tar.addfile(info, contents)
        install = stage / "install"
        with tarfile.open(archive) as tar:
            tar.extractall(install, filter="data")
        test_env = dict(os.environ, LUA_CPATH=f"{install}/?.{ext}")
        check([host, "--allow-toml", "bdd/tests/transfer.luau"], env=test_env)
        check(["./checks/docstrings.sh", install / "toml.d.luau"], env=test_env)
        check(["luau-lsp", "analyze", "--platform=standard", "--formatter=plain",
               f"--definitions:@toml={install}/toml.d.luau", "checks/types.luau"])
        checksum = stage / (archive.name + ".sha256")
        checksum.write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
        archive.replace(dist / archive.name)
        checksum.replace(dist / checksum.name)
        print(dist / archive.name)


if __name__ == "__main__":
    main()
