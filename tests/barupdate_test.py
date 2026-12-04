#!/usr/bin/env python3
"""barupdate_test.py: elements/scripts/barupdate.sh, the bar's own updates, on scratch repositories:
an "upstream" (a bare repository) and a bar folder cloned from it, as an install is. Every answer of
`check` (none, current, behind, changed, failed) and `pull` (a fast-forward only; never over changes or
commits of its own; a failure told in a notification when asked). Nothing outside a temporary folder
is touched: the script is copied into each bar folder, and a stand-in notify-send writes to a file."""
import os, shutil, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
SCRIPT = HERE / "elements/scripts/barupdate.sh"
NEWS = HERE / "elements/scripts/whatsnew.py"
# git's own variables (a hook's) would steer every git command here into the repository being committed
for k in subprocess.run(["git", "rev-parse", "--local-env-vars"], capture_output=True, text=True).stdout.split():
    os.environ.pop(k, None)

fails = 0
def check(name, ok, got=""):
    global fails
    if not ok:
        fails += 1
        print(f"FAIL {name}: {got!r}")

with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    env = {**os.environ, "HOME": str(tmp), "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t",
           "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t", "PATH": f"{tmp / 'bin'}:{os.environ['PATH']}"}
    (tmp / "bin").mkdir()
    notes = tmp / "notes.txt"
    fake = tmp / "bin/notify-send"
    fake.write_text(f'#!/bin/sh\nprintf "%s|" "$@" >> "{notes}"; echo >> "{notes}"\n')
    fake.chmod(0o755)

    def git(*a, cwd):
        r = subprocess.run(["git", *a], cwd=cwd, env=env, capture_output=True, text=True)
        assert r.returncode == 0, (a, r.stderr)
        return r.stdout.strip()

    def run(folder, *args):
        return subprocess.run(["sh", str(folder / "elements/scripts/barupdate.sh"), *args], env=env,
                              capture_output=True, text=True, timeout=120).stdout

    # the upstream, with a first version holding the script
    up, work = tmp / "up.git", tmp / "work"
    git("init", "-q", "--bare", "-b", "main", str(up), cwd=tmp)
    git("clone", "-q", str(up), str(work), cwd=tmp)
    (work / "elements/scripts").mkdir(parents=True)
    shutil.copy(SCRIPT, work / "elements/scripts/barupdate.sh")
    shutil.copy(NEWS, work / "elements/scripts/whatsnew.py")
    (work / "CHANGELOG.md").write_text("# Changelog\n\n## Unreleased\n\n- **An old one**: from before.\n")
    (work / "a.txt").write_text("1\n")
    git("add", "-A", cwd=work); git("commit", "-q", "-m", "first", cwd=work); git("push", "-q", "origin", "main", cwd=work)

    def publish(subject):
        (work / "a.txt").write_text((work / "a.txt").read_text() + subject + "\n")
        git("commit", "-q", "-am", subject, cwd=work); git("push", "-q", "origin", "main", cwd=work)
        return git("rev-parse", "HEAD", cwd=work)

    bar = tmp / "bar"
    git("clone", "-q", str(up), str(bar), cwd=tmp)

    # no git at all, and a branch with no upstream
    plain = tmp / "plain"
    shutil.copytree(bar, plain, ignore=shutil.ignore_patterns(".git"))
    check("not a checkout: none", run(plain, "check").strip() == "none", run(plain, "check"))
    git("checkout", "-q", "-b", "own", cwd=bar)
    check("no upstream: none", run(bar, "check").strip() == "none", run(bar, "check"))
    git("checkout", "-q", "main", cwd=bar)

    check("nothing new: current", run(bar, "check").strip() == "current", run(bar, "check"))
    publish("Second: something better")
    publish("Third: and more")
    out = run(bar, "check").splitlines()
    check("behind: count and newest", out[:1] == ["behind 2 " + git("rev-parse", "HEAD", cwd=work)], out)
    check("behind: the subjects, newest first", out[1:] == ["Third: and more", "Second: something better"], out)
    check("check changes nothing in the folder", git("rev-parse", "HEAD", cwd=bar) != git("rev-parse", "origin/main", cwd=bar))

    # changes of its own: told as changed, and a pull refuses (and says so in a notification)
    (bar / "a.txt").write_text("mine\n")
    check("changes of its own: changed", run(bar, "check").startswith("changed 2 "), run(bar, "check"))
    out = run(bar, "pull", "--failed", "Didn't go")
    check("pull refuses over changes", out.startswith("failed ") and (bar / "a.txt").read_text() == "mine\n", out)
    check("…and tells it", notes.exists() and notes.read_text().startswith("-a|ostrobar|-i|dialog-warning|Didn't go|"),
          notes.read_text() if notes.exists() else "")
    git("checkout", "-q", "--", "a.txt", cwd=bar)

    # commits of its own: changed, no pull
    (bar / "b.txt").write_text("mine\n")
    git("add", "b.txt", cwd=bar); git("commit", "-q", "-m", "mine", cwd=bar)
    check("commits of its own: changed", run(bar, "check").startswith("changed 2 "), run(bar, "check"))
    check("pull refuses over own commits", run(bar, "pull").startswith("failed "), run(bar, "pull"))
    git("reset", "-q", "--hard", "HEAD~1", cwd=bar)

    # an untracked file of its own (a generated one, say) doesn't stop it
    (bar / "untracked.txt").write_text("x\n")
    check("pull: fast-forward", run(bar, "pull").strip() == "ok", run(bar, "pull"))
    check("pull: at the upstream", git("rev-parse", "HEAD", cwd=bar) == git("rev-parse", "HEAD", cwd=work))
    check("after the pull: current", run(bar, "check").strip() == "current", run(bar, "check"))
    check("pull with nothing new: ok", run(bar, "pull").strip() == "ok")

    # the server out of reach: failed, with git's words
    git("remote", "set-url", "origin", str(tmp / "gone.git"), cwd=bar)
    out = run(bar, "check")
    check("unreachable: failed", out.startswith("failed ") and len(out.strip()) > len("failed "), out)
    git("remote", "set-url", "origin", str(up), cwd=bar)

    # what's new from the changelog: its new entries' headlines in the check, in full from whatsnew.py
    before = git("rev-parse", "HEAD", cwd=bar)
    log = work / "CHANGELOG.md"
    log.write_text(log.read_text().replace("## Unreleased\n\n", "## Unreleased\n\n"
        "- **A new thing**: it does more, see [the guide](docs/guide.md#start)\n  and [the web](https://example.org).\n\n"
        "- A plain one without bold words. More text.\n\n"))
    git("commit", "-q", "-am", "Feature: the commit subject", cwd=work); git("push", "-q", "origin", "main", cwd=work)
    out = run(bar, "check").splitlines()
    check("what's new: the changelog's headlines, not the subjects", out[1:] == ["A new thing", "A plain one without bold words."], out)
    def news(*a):
        return subprocess.run(["python3", str(bar / "elements/scripts/whatsnew.py"), "--dir", str(bar), *a],
                              env=env, capture_output=True, text=True).stdout
    full = news("HEAD", "@{u}")
    check("what's new in full: both entries, not the old one", "it does more" in full and "plain one" in full and "old one" not in full, full)
    check("what's new: a doc's link to the file in the bar's folder", f"(file://{bar.resolve()}/docs/guide.md#start)" in full, full)
    check("what's new: a web link stays", "(https://example.org)" in full, full)
    run(bar, "pull")
    check("what's new after the update (from the old commit)", news(before, "HEAD", "--headlines").splitlines() == ["A new thing", "A plain one without bold words."])
    check("what's new backwards: nothing", news("HEAD", before).strip() == "", news("HEAD", before))

print(f"barupdate: {'ok' if not fails else str(fails) + ' failed'}")
sys.exit(1 if fails else 0)
