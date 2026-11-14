"""Measure this interleaved work without counting its delivered dependency twice.
Only reads Git and working files; temporary merge/diff never changes Git's index.
"""
from pathlib import Path
import json
import re
import subprocess
import tempfile
import tomllib

WORK = Path(__file__).resolve().parent
ROOT = WORK.parents[2]
BASE, DEP_BASE, DEP_END = "af0e820", "f3defea", "36bd2ef"
COMMITS = ["f9bf048", "024948b", "dc09bc5", "f3defea", "c128a94", "70253b4", "29e437d"]
REPORT = WORK / "delivery-scope.json"

def git(*args):
    return subprocess.check_output(["git", "-C", str(ROOT), *args])

def content(revision, path):
    result = subprocess.run(["git", "-C", str(ROOT), "show", f"{revision}:{path}"],
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    return result.stdout if result.returncode == 0 else b""

def blocks(data):
    parts = re.split(rb"(?m)(?=^\[\[package\]\]\n)", data)
    result = {}
    for block in parts[1:]:
        package = tomllib.loads(block.decode())["package"][0]
        result[(package["name"], package["version"], package.get("source"))] = (package, block)
    return parts[0], result

def dependency_only_lock(original, ancestor, dependency):
    header, own = blocks(original)
    _, before = blocks(ancestor)
    _, after = blocks(dependency)
    # This dependency only added packages. Refuse to guess if that changes.
    for key in before.keys() & after.keys():
        assert before[key][0] == after[key][0], ("unexpected dependency package mutation", key)
    for key in before.keys() - after.keys():
        own.pop(key, None)
    for key in after.keys() - before.keys():
        own[key] = after[key]
    assert own.keys() <= after.keys()
    return header + b"".join(own[key][1] for key in after if key in own)

paths = set()
for commit in COMMITS:
    paths.update(git("diff-tree", "--no-commit-id", "--name-only", "-r", commit).decode().splitlines())
REPORT.touch(exist_ok=True)
if not REPORT.read_bytes():
    REPORT.write_text("{}\n")
paths.update(str(path.relative_to(ROOT)) for path in WORK.rglob("*") if path.is_file())
rows = []
with tempfile.TemporaryDirectory(prefix="soda-delivery-scope-") as directory:
    temporary = Path(directory)
    for path in sorted(paths):
        original = content(BASE, path)
        ancestor, dependency = content(DEP_BASE, path), content(DEP_END, path)
        before = original
        if ancestor != dependency:
            if path == "Cargo.lock":
                before = dependency_only_lock(original, ancestor, dependency)
            elif dependency.startswith(ancestor):
                before = original + dependency[len(ancestor):]
            else:
                for name, value in [("ours", original), ("ancestor", ancestor), ("dependency", dependency)]:
                    (temporary / name).write_bytes(value)
                merged = subprocess.run(["git", "merge-file", "-p", str(temporary/"ours"),
                                         str(temporary/"ancestor"), str(temporary/"dependency")], stdout=subprocess.PIPE)
                assert merged.returncode == 0, ("dependency merge conflict", path)
                before = merged.stdout
        after = (ROOT / path).read_bytes() if (ROOT / path).is_file() else b""
        if before == after:
            continue
        (temporary / "before").write_bytes(before)
        (temporary / "after").write_bytes(after)
        diff = subprocess.run(["git", "diff", "--no-index", "--numstat", "--no-renames",
                               str(temporary/"before"), str(temporary/"after")], stdout=subprocess.PIPE)
        assert diff.returncode == 1
        added, removed, _ = diff.stdout.decode().split("\t", 2)
        assert added != "-" and removed != "-"
        rows.append({"path": path, "insertions": int(added), "deletions": int(removed)})
report = {"base": BASE, "dependency_base": DEP_BASE, "dependency_end": DEP_END,
          "commits": COMMITS, "files_changed": len(rows),
          "insertions": sum(row["insertions"] for row in rows),
          "deletions": sum(row["deletions"] for row in rows), "files": rows}
REPORT.write_text(json.dumps(report, ensure_ascii=False, separators=(",", ":")) + "\n")
print(json.dumps({key: report[key] for key in ["files_changed", "insertions", "deletions"]}))
