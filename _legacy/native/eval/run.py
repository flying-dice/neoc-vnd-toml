"""Prepare blind documentation packets and score submitted Luau offline."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
TASKS = json.loads((HERE / "tasks.json").read_text())
DOC_SETS = ("readme", "declarations", "combined")
HOST = ROOT / "host/target/release/toml-test-host"
RULES = """You have one attempt. You may use Luau language knowledge and the files in this packet.
Work offline. Leave links unopened. Do not inspect the source, tests, other packets, or runtime.
Submit answer.luau that requires the module and returns the requested function.
Submit notes.md citing a section or declaration supporting each API decision. Identify anything
you guessed or could not find. If you cannot implement the task, submit the notes anyway.
"""


def digest(data):
    return hashlib.sha256(data).hexdigest()


def member(archive, name):
    entry = archive.getmember(name)
    if not entry.isfile():
        raise ValueError(f"Expected a regular file: {name}")
    return archive.extractfile(entry).read()


def prepare(args):
    docs = {}
    if args.docs in ("readme", "combined"):
        docs["README.md"] = (ROOT / "README.md").read_bytes()
    with tarfile.open(args.archive) as release:
        manifest = json.loads(member(release, "manifest.json"))
        if args.docs in ("declarations", "combined"):
            docs["toml.d.luau"] = member(release, "toml.d.luau")
    prompt = (RULES + "\n## Task\n\n" + TASKS[args.task] + "\n").encode()
    record = dict(task=args.task, docs=args.docs, version=manifest["version"],
                  archiveSha256=digest(args.archive.read_bytes()), promptSha256=digest(prompt),
                  docSha256={name: digest(data) for name, data in docs.items()})
    args.packet.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.packet, "x", zipfile.ZIP_DEFLATED) as packet:
        packet.writestr("TASK.md", prompt)
        packet.writestr("assignment.json", json.dumps(record, indent=2))
        for name, data in docs.items():
            packet.writestr(name, data)
    print(args.packet)


def grade(args):
    with zipfile.ZipFile(args.packet) as packet:
        record = json.loads(packet.read("assignment.json"))
    task = record["task"]
    if task not in TASKS or record["archiveSha256"] != digest(args.archive.read_bytes()):
        raise SystemExit("Assignment and release must match")
    answer = args.answer.read_text() if args.answer else None
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with tarfile.open(args.archive) as release:
            name = {"linux": "toml.so", "darwin": "toml.dylib"}[sys.platform]
            (work / name).write_bytes(member(release, name))
        env = dict(os.environ, LUA_CPATH=str(work / ("?" + Path(name).suffix)))
        script = work / "check.luau"
        cmd = [HOST, "--allow-toml", script]
        cases = (HERE / "cases" / f"{task}.luau").read_text()
        harness = "local cases = (function()\n" + cases + "\nend)()\n"
        script.write_text(harness + "for name in pairs(cases) do print(name) end")
        names = sorted(subprocess.check_output(cmd, cwd=work, env=env, text=True, timeout=10).splitlines())
        if not names:
            raise SystemExit("No held-out checks discovered")
        results = {}
        for name in names:
            if answer is None:
                results[name] = "abstained"
                continue
            script.write_text(harness + "local answer = (function()\n" + answer + "\nend)()\n"
                              + f'cases[{json.dumps(name)}](answer)\nprint("check complete")\n')
            try:
                result = subprocess.run(cmd, cwd=work, env=env, text=True, capture_output=True, timeout=5)
                passed = result.returncode == 0 and result.stdout.splitlines()[-1:] == ["check complete"]
                results[name] = "pass" if passed else "fail"
            except subprocess.TimeoutExpired:
                results[name] = "timeout"
    passed = sum(outcome == "pass" for outcome in results.values())
    report = dict(assignment=record, participant=args.participant, cases=results, passed=passed,
                  total=len(results), taskPassed=passed == len(results),
                  answerSha256=digest(answer.encode()) if answer is not None else None,
                  notes=args.notes.read_text(), evidenceReview="pending")
    print(json.dumps(report, indent=2))
    return 0 if report["taskPassed"] else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    create = commands.add_parser("prepare")
    create.add_argument("--task", choices=TASKS, required=True)
    create.add_argument("--docs", choices=DOC_SETS, required=True)
    score = commands.add_parser("grade")
    score.add_argument("--participant", required=True, help="Anonymous reader ID or model and run ID")
    score.add_argument("--answer", type=Path, help="Omit for a documented abstention")
    score.add_argument("--notes", type=Path, required=True)
    for command in (create, score):
        command.add_argument("--archive", type=Path, required=True)
        command.add_argument("--packet", type=Path, required=True)
    args = parser.parse_args()
    return prepare(args) if args.command == "prepare" else grade(args)


if __name__ == "__main__":
    sys.exit(main())
