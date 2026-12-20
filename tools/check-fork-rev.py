#!/usr/bin/env python3
"""Cargo.toml の [patch.crates-io] が指す fork の rev を、GitHub から取れることを確かめる。

使い方:
    python3 tools/check-fork-rev.py [--manifest <Cargo.toml>]

手元の cargo のキャッシュ(~/.cargo/git)に rev があると、fork を push していなくても、手元のビルドとテストは通り、
CI だけが落ちる。そこで、手元のキャッシュを使わずに、空の bare リポジトリへ rev を fetch し、その tree が、cargo が
手元で使っているチェックアウトと同じことを確かめる。

ネットワークを使う。終わりの値:0 は全部取れて同じ、1 は取れないか違う、2 は使い方の誤り。
tools/pre-push.sh の full の段が動かす(rev を変えると、いつも full の段になる)。
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(*command, cwd=None):
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    return subprocess.run(command, cwd=cwd, env=env, text=True, capture_output=True)


def fork_tree(url, rev):
    """`url` から `rev` を空の bare リポジトリへ取り、その tree を返す。取れなければ理由を添えて ValueError。"""
    with tempfile.TemporaryDirectory(prefix="seinas-fork-") as directory:
        run("git", "init", "--quiet", "--bare", directory)
        fetched = run("git", "fetch", "--quiet", "--depth", "1", url, rev, cwd=directory)
        if fetched.returncode != 0:
            raise ValueError(fetched.stderr.strip())
        return run("git", "rev-parse", f"{rev}^{{tree}}", cwd=directory).stdout.strip()


def local_checkout(manifest, name):
    """cargo が `name` に使っている、手元のチェックアウトのディレクトリ。"""
    metadata = run("cargo", "metadata", "--locked", "--offline", "--format-version", "1",
                   "--manifest-path", manifest)
    if metadata.returncode != 0:
        raise ValueError(metadata.stderr.strip())
    for package in json.loads(metadata.stdout)["packages"]:
        if package["name"] == name and (package["source"] or "").startswith("git+"):
            return os.path.dirname(package["manifest_path"])
    raise ValueError(f"cargo metadata に、git から取った {name} がありません")


def check(manifest, name, url, rev):
    """1 つの fork を確かめる。問題があれば、その説明を返す。"""
    if not re.fullmatch(r"[0-9a-f]{40}", rev or ""):
        return f"rev は 40 桁の hash で固定してください: {rev!r}"
    try:
        remote = fork_tree(url, rev)
    except ValueError as error:
        return (f"{url} から {rev} を取れません。fork を先に push してください"
                f"(ネットワークの不調でないかも見てください)。\n     {error}")
    try:
        directory = local_checkout(manifest, name)
    except ValueError as error:
        return str(error)
    head = run("git", "rev-parse", "HEAD", "HEAD^{tree}", cwd=directory).stdout.split()
    if head != [rev, remote]:
        return f"手元のチェックアウト({directory}、{head})が、fork の {rev}(tree {remote})と違います"
    if run("git", "diff", "--quiet", "HEAD", cwd=directory).returncode != 0:
        return f"手元のチェックアウト({directory})に、変更が残っています"
    print(f"{name}: {rev[:8]} を {url} から取れました(tree {remote[:8]} は、手元と同じ)")
    return None


def main():
    parser = argparse.ArgumentParser(add_help=True)
    parser.add_argument("--manifest", default=os.path.join(ROOT, "Cargo.toml"))
    manifest = parser.parse_args().manifest
    with open(manifest, "rb") as file:
        patches = tomllib.load(file).get("patch", {}).get("crates-io", {})
    failed = False
    for name, patch in patches.items():
        if "git" in patch:
            problem = check(manifest, name, patch["git"], patch.get("rev"))
        else:
            problem = "git と rev の形ではありません(path の形ではコミットしない)"
        if problem:
            print(f"{name}: {problem}", file=sys.stderr)
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
