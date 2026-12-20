#!/bin/sh
# musl向けの静的ライブラリ(libpixman-1.a と libxkbcommon.a)を、バージョンを固定してソースから作る。
#
# 使い方:
#     tools/build-musl-libs.sh               # 取って、作る
#     tools/build-musl-libs.sh --fetch-only  # ソースを取って SHA-256 を確かめるだけ(作らない)
#
# 要るもの: musl-gcc(musl-tools)、meson、ninja、bison、curl、sha256sum、tar、xz
# できるもの: target/musl-libs/lib/libpixman-1.a、target/musl-libs/lib/libxkbcommon.a
#
# 取ったソースは target/musl-src に置き、次からはそれを使う(CI はここをキャッシュする)。配布元は、上から順に試す。
# どこから取っても、ソースは決まったバージョンで、SHA-256が合わなければ使わない。CPU向けの最適化の指定(-march=nativeなど)は
# 付けないので、できるコードはx86-64の基本の命令(SSE2まで)が前提になる。
# pixmanは、実行時にCPUを調べてMMX・SSE2・SSSE3の速い処理を選ぶ。0.42.2にはAVX2の処理は無い。
set -eu

PIXMAN_VERSION=0.42.2
PIXMAN_FILE="pixman-${PIXMAN_VERSION}.tar.gz"
PIXMAN_URLS="https://www.cairographics.org/releases/$PIXMAN_FILE
https://www.x.org/releases/individual/lib/$PIXMAN_FILE
https://xorg.freedesktop.org/releases/individual/lib/$PIXMAN_FILE"
PIXMAN_SHA256=ea1480efada2fd948bc75366f7c349e1c96d3297d09a3fe62626e38e234a625e

XKBCOMMON_VERSION=1.6.0
XKBCOMMON_FILE="libxkbcommon-${XKBCOMMON_VERSION}.tar.xz"
XKBCOMMON_URLS="https://xkbcommon.org/download/$XKBCOMMON_FILE
https://ftp.osuosl.org/pub/blfs/conglomeration/libxkbcommon/$XKBCOMMON_FILE
http://archive.ubuntu.com/ubuntu/pool/main/libx/libxkbcommon/libxkbcommon_${XKBCOMMON_VERSION}.orig.tar.xz"
XKBCOMMON_SHA256=0edc14eccdd391514458bc5f5a4b99863ed2d651e4dd761a90abf4f46ef99c2b

fetch_only=false
case "$#:${1-}" in
    0:) ;;
    1:--fetch-only) fetch_only=true ;;
    *) echo "usage: tools/build-musl-libs.sh [--fetch-only]" >&2; exit 2 ;;
esac

root=$(cd "$(dirname "$0")/.." && pwd)
sources="$root/target/musl-src"
prefix="$root/target/musl-libs"
work="$prefix/build"
mkdir -p "$sources" "$work"

# ファイル $1 の SHA-256 が $2 か。
sha256_is() {
    echo "$2  $1" | sha256sum --check --status 2> /dev/null
}

# ファイル $1(SHA-256 は $2)を、配布元 $3(1 行に 1 つ)から取り、target/musl-src に置く。もうあって、SHA-256 が
# 合えば取らない。合わなければ(壊れていれば)取り直す。
fetch() {
    file="$sources/$1"
    if sha256_is "$file" "$2"; then
        return 0
    fi
    for url in $3; do
        # 配布元の接続が切れたり、つながらなかったりすることがある(CI で 3 回あった)。つながらない配布元で長く
        # 待たないように、つなぐ時間に上限を置き、2 回まで試し直してから、次の配布元へ移る。
        if ! curl --fail --location --silent --show-error --connect-timeout 20 --max-time 300 \
            --retry 2 --retry-all-errors --retry-delay 2 --output "$file.part" "$url"; then
            echo "build-musl-libs.sh: $url から取れませんでした" >&2
        elif ! sha256_is "$file.part" "$2"; then
            echo "build-musl-libs.sh: $url の SHA-256 が違います" >&2
        else
            mv "$file.part" "$file"
            return 0
        fi
    done
    rm -f "$file.part"
    echo "build-musl-libs.sh: $1 を、どの配布元からも取れませんでした" >&2
    return 1
}

fetch "$PIXMAN_FILE" "$PIXMAN_SHA256" "$PIXMAN_URLS"
fetch "$XKBCOMMON_FILE" "$XKBCOMMON_SHA256" "$XKBCOMMON_URLS"
if $fetch_only; then
    exit 0
fi

# mesonに、musl-gccでx86-64のLinux向けに作ることを伝える。
cat > "$work/musl-cross.ini" <<CROSS
[binaries]
c = 'musl-gcc'
ar = 'ar'
strip = 'strip'

[host_machine]
system = 'linux'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'

[built-in options]
# ライブラリに、作った環境のパス(__FILE__ など)が入らないようにする。
c_args = ['-ffile-prefix-map=$work=/build', '-ffile-prefix-map=$root=/seinas']
CROSS

# 共通の設定。静的ライブラリだけを作る。静的PIEにリンクできるよう、位置独立のコードにする。
configure() {
    src=$1
    shift
    rm -rf "$src/build-musl"
    meson setup "$src/build-musl" "$src" \
        --cross-file "$work/musl-cross.ini" \
        --prefix "$prefix" \
        --libdir lib \
        --buildtype release \
        --default-library static \
        -Db_staticpic=true \
        "$@"
    ninja -C "$src/build-musl" install
}

rm -rf "$work/pixman-$PIXMAN_VERSION" "$work/libxkbcommon-$XKBCOMMON_VERSION"

tar -xf "$sources/$PIXMAN_FILE" -C "$work"
configure "$work/pixman-$PIXMAN_VERSION" \
    -Dtests=disabled \
    -Dgtk=disabled \
    -Dlibpng=disabled \
    -Dopenmp=disabled \
    -Dgnuplot=false \
    -Dtimers=false

tar -xf "$sources/$XKBCOMMON_FILE" -C "$work"
configure "$work/libxkbcommon-$XKBCOMMON_VERSION" \
    -Denable-tools=false \
    -Denable-x11=false \
    -Denable-docs=false \
    -Denable-wayland=false \
    -Denable-xkbregistry=false \
    -Denable-bash-completion=false \
    -Dxkb-config-root=/usr/share/X11/xkb \
    -Dxkb-config-extra-path=/etc/xkb \
    -Dx-locale-root=/usr/share/X11/locale

# ライセンス文を、ライブラリの隣に置いておく(配布物に同梱するときの元になる)。
mkdir -p "$prefix/licenses"
cp "$work/pixman-$PIXMAN_VERSION/COPYING" "$prefix/licenses/pixman-$PIXMAN_VERSION.COPYING"
cp "$work/libxkbcommon-$XKBCOMMON_VERSION/LICENSE" "$prefix/licenses/libxkbcommon-$XKBCOMMON_VERSION.LICENSE"

echo "できたもの:"
ls -l "$prefix/lib/libpixman-1.a" "$prefix/lib/libxkbcommon.a"
