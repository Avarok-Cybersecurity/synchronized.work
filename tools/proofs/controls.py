"""Changes one line at a time and checks that the named test then fails.

    controls.py <shard> <shards>

Every test passes unchanged first. A control counts only if its change was applied, the test ran
and failed (a build error or a timeout does not count), and the file was restored.
"""
import hashlib
import json
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
LIMIT_S = 1200


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def cargo_test(package, tests):
    names = [part for test in tests for part in ("--test", test)]
    run = subprocess.run(
        ["cargo", "test", "--locked", "-p", package, *names],
        cwd=ROOT, capture_output=True, text=True, timeout=LIMIT_S,
    )
    return run.returncode, run.stdout + run.stderr


def check(control):
    path = ROOT / control["file"]
    before, text = sha(path), path.read_text()
    if control["from"] not in text:
        return "NOT APPLIED", ""
    try:
        path.write_text(text.replace(control["from"], control["to"]))
        if sha(path) == before:
            return "NOT APPLIED", ""
        code, out = cargo_test(control["package"], [control["test"]])
        failed = [l.split()[1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
        if code == 0:
            verdict = "DID NOT FAIL"
        elif not failed:
            verdict = "NO TEST FAILED"
        else:
            verdict = "failed as expected"
    except subprocess.TimeoutExpired:
        verdict, failed, out = "TIMED OUT", [], ""
    finally:
        path.write_text(text)
    if sha(path) != before:
        return "NOT RESTORED", ""
    detail = ", ".join(failed) if failed else out[-3000:]
    return verdict, detail


def main():
    shard, shards = int(sys.argv[1]), int(sys.argv[2])
    controls = json.loads((ROOT / "tools/proofs/controls.json").read_text())
    mine = [c for i, c in enumerate(controls) if i % shards == shard]
    only = os.environ.get("CONTROLS")
    mine = [c for c in mine if not only or c["id"] in only.split()]
    for package in sorted({c["package"] for c in mine}):
        tests = sorted({c["test"] for c in mine if c["package"] == package})
        code, out = cargo_test(package, tests)
        if code != 0:
            sys.exit(f"{package} {tests} does not pass unchanged:\n{out[-6000:]}")
        print(f"unchanged: {package} {' '.join(tests)} pass", flush=True)
    rows, bad = [], 0
    for c in mine:
        verdict, detail = check(c)
        good = verdict == "failed as expected"
        bad += not good
        said = f"applied, {verdict}, restored" if good else verdict
        print(f"{c['id']} {c['test']}: {said}: {detail}", flush=True)
        rows.append(f"| {c['id']} | `{c['file']}` | {c['test']} | {said} |")
    clean = subprocess.run(["git", "diff", "--quiet"], cwd=ROOT).returncode == 0
    print(f"{len(mine) - bad} of {len(mine)} controls hold; tree unchanged: {clean}")
    table = ["| control | file | test | result |", "|---|---|---|---|", *rows, ""]
    pathlib.Path(os.environ["GITHUB_STEP_SUMMARY"]).write_text("\n".join(table))
    sys.exit(1 if bad or not clean or not mine else 0)


main()
