#!/bin/sh
# push の後に、コミットの CI が終わるまで待ち、成功したかを確かめる(docs/push-checks.md)。
#
# 使い方:
#     tools/ci-wait.sh              # HEAD の CI を待つ
#     tools/ci-wait.sh <コミット>   # そのコミットの CI を待つ(例: tools/ci-wait.sh origin/main、tools/ci-wait.sh 66104bd)
#
# コミットは、git rev-parse が読める形なら何でもよい(ブランチ・タグ・短い hash)。手元に無いコミットは、
# 先に git fetch しておく。いくつかのコミットを 1 回で push したときは、CI は先頭のコミットにだけ付くので、先頭を渡す。
#
# 見るのは、push で動いた CI(ci.yml)だけ。同じコミットの pull request の CI は見ない。run ができるまで、5 分待つ
# (環境変数 SEINAS_CI_WAIT_SECONDS で変えられる)。
# gh(GitHub CLI)を使う。CI が落ちたら、終わりの値 1 で、落ちたジョブと記録の見方を出す。落ちたらすぐ直し、
# 直せないときは revert してから報告する。
set -eu

if [ $# -gt 1 ] || { [ $# -eq 1 ] && [ -z "$1" ]; }; then
    echo "usage: tools/ci-wait.sh [<commit>]" >&2
    exit 2
fi
if ! sha=$(git rev-parse --verify --quiet "${1:-HEAD}^{commit}"); then
    echo "ci-wait.sh: ${1:-HEAD} はコミットとして読めません(手元に無ければ git fetch してください)" >&2
    exit 2
fi
if ! gh api --silent "repos/{owner}/{repo}/commits/$sha" 2> /dev/null; then
    echo "ci-wait.sh: $sha は GitHub にありません(push したか、GitHub につながるかを確かめてください)" >&2
    exit 1
fi

# push の直後は、まだ run が作られていないことがある。
limit=${SEINAS_CI_WAIT_SECONDS:-300}
waited=0
while :; do
    run=$(gh run list --commit "$sha" --workflow ci.yml --event push --limit 1 \
        --json databaseId --jq '.[0].databaseId // empty')
    [ -z "$run" ] || break
    if [ "$waited" -ge "$limit" ]; then
        echo "ci-wait.sh: $sha の CI が、$limit 秒待っても見つかりません(後のコミットと一緒に push したなら、先頭のコミットを渡してください)" >&2
        exit 1
    fi
    [ "$waited" -ne 0 ] || echo "CI の run ができるのを待っています(最長 $limit 秒)。" >&2
    sleep 5
    waited=$((waited + 5))
done

started=$(date +%s)
if gh run watch "$run" --exit-status > /dev/null; then
    echo "CI(run $run、${sha%"${sha#???????}"})は成功しました($(( $(date +%s) - started )) 秒待った)。"
    gh run view "$run" --json jobs --jq '.jobs[] | "  " + .name + ": " + .conclusion'
else
    echo "CI(run $run)が落ちました。すぐ直すか、直せなければ revert してください。" >&2
    gh run view "$run" --json jobs --jq '.jobs[] | "  " + .name + ": " + .conclusion' >&2
    echo "記録:gh run view $run --log-failed" >&2
    exit 1
fi
