"""Compare public Genshin app lockfiles to GGScanner's reviewed revisions (Python 3.11+)."""

import json
from pathlib import Path
import re
import sys
import tomllib
from urllib.request import urlopen


MANIFEST = Path(__file__).resolve().parents[1] / "docs/capture-upstreams.json"
APPS = {
    "konkers/irminsul": ("konkers/auto-artifactarium", "auto-artifactarium"),
    "Moongazer-Project/Moongazer": ("tawan475/teyvat.me-capture", "teyvatme-core"),
}


def load_lock(app: str) -> str:
    url = f"https://raw.githubusercontent.com/{app}/main/Cargo.lock"
    limit = 2 * 1024 * 1024
    with urlopen(url, timeout=15) as response:
        data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError("oversized lockfile")
    return data.decode("utf-8")


def revision(lock: str, repo: str, name: str) -> str:
    entries = [p for p in tomllib.loads(lock)["package"] if p["name"] == name]
    if len(entries) != 1:
        raise ValueError(f"expected exactly one {name} package")
    source = entries[0]["source"]
    match = re.fullmatch(
        rf"git\+https://github\.com/{re.escape(repo)}(?:\.git)?(?:\?[^#]+)?#([a-f0-9]{{40}})",
        source,
    )
    if not match:
        raise ValueError(f"unexpected {name} source or missing commit")
    return match[1]


def main() -> int:
    try:
        sources = json.loads(MANIFEST.read_text(encoding="utf-8"))["sources"]
        reviewed = {s["repository"]: s["reviewed_revision"] for s in sources}
        if len(reviewed) != len(sources):
            raise ValueError("duplicate reviewed repository")
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"UNVERIFIED manifest: {error}", file=sys.stderr)
        return 2

    status = 0
    for app, (repo, name) in APPS.items():
        try:
            expected = reviewed[repo]
            if not re.fullmatch("[a-f0-9]{40}", expected):
                raise ValueError("invalid reviewed revision")
            actual = revision(load_lock(app), repo, name)
        except (OSError, ValueError, KeyError, TypeError) as error:
            print(f"UNVERIFIED {app}: {error}", file=sys.stderr)
            status = 2
            continue
        if actual == expected:
            print(f"MATCH {app} uses {repo}@{actual}")
        else:
            print(f"REVIEW {app} uses {repo}@{actual} (reviewed {expected})")
            status = max(status, 1)
    return status


if __name__ == "__main__":
    sys.exit(main())
