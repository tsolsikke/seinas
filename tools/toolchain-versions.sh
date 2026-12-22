#!/bin/sh
# musl の静的ビルドで実際に使う道具のバージョンを書き出す。CI のログと手元の出力を並べて比べるためのもの。
#
# 使い方:
#     tools/toolchain-versions.sh
#
# 書き出すもの: rustc と cargo、Rust がリンクに使う cc と、その先の ld、musl-gcc とその中の gcc、
# C のライブラリを作る ar・meson・ninja、それらの deb パッケージのバージョン。
# 無い道具は「(なし)」と書き、失敗では終わらない。
set -u
export LC_ALL=C

show() {
    label=$1
    shift
    out=$("$@" 2>/dev/null | head -n 1)
    echo "$label: ${out:-(なし)}"
}

show "rustc" rustc --version
rustc -vV 2>/dev/null | grep -E '^(commit-hash|LLVM version):' | sed 's/^/  /'
show "cargo" cargo --version
# x86_64-unknown-linux-musl のリンクは、rustc が cc(gcc のドライバ)を呼び、その先は binutils の ld になる。
show "cc" cc --version
show "cc の実体" readlink -f "$(command -v cc)"
show "cc が使う ld" cc -print-prog-name=ld
show "ld" ld --version
# musl-gcc は、x86_64-linux-gnu-gcc(REALGCC で変えられる)を呼ぶだけのスクリプト。
show "musl-gcc の exec 行" grep -E '^exec ' "$(command -v musl-gcc)"
show "musl-gcc の gcc" musl-gcc --version
show "ar" ar --version
show "meson" meson --version
show "ninja" ninja --version

echo "deb パッケージ:"
dpkg-query -W -f='  ${Package} ${Version}\n' \
    gcc-13 gcc-13-x86-64-linux-gnu cpp-13 libgcc-13-dev binutils binutils-x86-64-linux-gnu \
    musl musl-dev musl-tools meson ninja-build bison libc6-dev 2>/dev/null || true
