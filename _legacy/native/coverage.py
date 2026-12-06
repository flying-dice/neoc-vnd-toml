"""Check Rust unit-test line coverage for the shipping module source."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent

def rustc(*args):
    return subprocess.check_output(["rustc", *args], text=True).strip()

def main():
    triple = next(line.split()[1] for line in rustc("-vV").splitlines() if line.startswith("host: "))
    tools = Path(rustc("--print", "sysroot")) / "lib/rustlib" / triple / "bin"
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, RUSTFLAGS="-C instrument-coverage",
                   LLVM_PROFILE_FILE=f"{tmp}/module-%p-%m.profraw")
        args = ["cargo", "test", "--locked", "--no-default-features", "--lib",
                "--target-dir", "target/coverage", "--no-run", "--message-format=json"]
        build = subprocess.check_output(args, env=env, cwd=ROOT, text=True)
        records = (json.loads(line) for line in build.splitlines())
        exe = next(r["executable"] for r in records if r.get("executable") and r["profile"]["test"])
        subprocess.run([exe], env=env, cwd=ROOT, check=True)
        profile = Path(tmp) / "module.profdata"
        subprocess.run([tools / "llvm-profdata", "merge", "-sparse", *Path(tmp).glob("*.profraw"),
                        "-o", profile], check=True)
        sources = sorted(p.resolve() for p in (ROOT / "src").rglob("*.rs") if p != ROOT / "src/tests.rs")
        report = subprocess.check_output([tools / "llvm-cov", "export", exe, "--summary-only",
                                          f"--instr-profile={profile}", *sources], text=True)
        files = {Path(f["filename"]): f["summary"]["lines"] for f in json.loads(report)["data"][0]["files"]}
        for source in sources:
            lines = files[source]
            print(f"{source.relative_to(ROOT)} line coverage: {lines['covered']}/{lines['count']}")
            if not lines["count"] or lines["covered"] != lines["count"]:
                subprocess.run([tools / "llvm-cov", "show", exe, f"--instr-profile={profile}", source], check=True)
                raise SystemExit(1)

if __name__ == "__main__":
    main()
