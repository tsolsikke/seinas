# release のスクリプト(tools/release-standalone.sh、tools/release-fbdev.sh)が使う手続き。`. tools/release-lib.sh` で読む。
#
# 読む側は `set -eu` で動かす。/bin/sh(dash)には pipefail が無く、パイプの途中の失敗は set -e で止まらないので、
# 止めたい手順はパイプでつながない。

# 作業ツリーに変更が無いことを確かめる。あれば止まる(終わりの値 1)。変更が残っていると、どのソースから作ったかが
# 分からなくなる。
release_require_clean() {
    if [ -n "$(git status --porcelain)" ]; then
        echo "作業ツリーに変更があります。コミットするか、元に戻してから作ってください。" >&2
        exit 1
    fi
}

# 作業ツリーに変更が無く、HEAD が origin の main と同じであることを確かめる。違えば止まる(終わりの値 1)。
# release のタグは GitHub にあるコミットに付けるので、push する前のコミットからは、release に使うものを作らない。
release_require_pushed() {
    release_require_clean
    head=$(git rev-parse HEAD)
    if ! remote=$(git ls-remote --exit-code origin refs/heads/main); then
        echo "origin の main を読めませんでした。つながるかを確かめてから作ってください。" >&2
        exit 1
    fi
    remote=${remote%%	*}
    if [ "$head" != "$remote" ]; then
        echo "HEAD($head)が origin の main($remote)と違います。push してから作ってください。" >&2
        exit 1
    fi
}

# 前に作った SHA256SUMS(ディレクトリ $1 = release-assets/<タグ> の中)を、作り直す前に隣の
# <タグ>.SHA256SUMS.previous へ取っておく。前のものが無ければ、空のファイルにする。
release_keep_sums() {
    mkdir -p "$(dirname "$1")"
    if [ -f "$1/SHA256SUMS" ]; then
        cp "$1/SHA256SUMS" "$1.SHA256SUMS.previous"
    else
        : > "$1.SHA256SUMS.previous"
    fi
}

# 今の SHA256SUMS を、取っておいたものと見比べて、結果を書く。違っても止めない(コミットが違えば、違ってよい)。
release_compare_sums() {
    if [ ! -s "$1.SHA256SUMS.previous" ]; then
        echo "SHA256SUMS:前に作ったものは無い(もう一度作ると、ここで見比べる)"
    elif cmp -s "$1.SHA256SUMS.previous" "$1/SHA256SUMS"; then
        echo "SHA256SUMS:前に作ったものと同じ"
    else
        echo "SHA256SUMS:前に作ったものと違う:"
        diff "$1.SHA256SUMS.previous" "$1/SHA256SUMS" || true
    fi
}

# SHA256SUMS のどの値も、文書 $2 の表に、ファイルの名前と同じ行で書いてあるかを見て、結果を書く。違っても止めない
# (表は、作った後に書く)。
release_compare_doc() {
    missing=""
    while read -r sum file; do
        grep -q "\`$file\`.*\`$sum\`" "$2" || missing="$missing $file"
    done < "$1/SHA256SUMS"
    if [ -z "$missing" ]; then
        echo "SHA256SUMS:$2 の表と同じ"
    else
        echo "SHA256SUMS:$2 の表に無いか、違うもの:$missing"
    fi
}

# `dir` の下のディレクトリ `name` を、`dir/name.tar.gz` にまとめる。中身の並びと日時をそろえ、同じ中身なら同じ
# アーカイブになるようにする。tar と gzip をパイプでつながないので、どちらが失敗しても止まる。
release_pack() {
    tar -C "$1" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@0" -cf "$1/$2.tar" "$2"
    gzip -n "$1/$2.tar"
}
