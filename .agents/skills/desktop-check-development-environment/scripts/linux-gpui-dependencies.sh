#!/bin/sh
# Linux双架构构建依赖入口；只使用既有apt/rustup，不安装新包管理器或静默绕过sudo。
set -eu
mode=check
target=
framework=gpui
while [ "$#" -gt 0 ]; do
    case "$1" in
        --check-only) mode=check ;;
        --install) mode=install ;;
        --target) shift; target=${1:?--target需要Rust目标三元组} ;;
        --framework) shift; framework=${1:?--framework需要nsh或gpui} ;;
        *) printf '未知参数：%s\n' "$1" >&2; exit 2 ;;
    esac
    shift
done
case "$framework" in
    nsh) libraries='gtk4' ;;
    gpui) libraries='fontconfig freetype2 xkbcommon xkbcommon-x11 wayland-client x11 x11-xcb xcb' ;;
    *) printf '不支持的桌面框架：%s\n' "$framework" >&2; exit 2 ;;
esac
case "$target" in
    aarch64-unknown-linux-gnu) arch=arm64; tuple=aarch64-linux-gnu; compiler_package=aarch64-linux-gnu ;;
    x86_64-unknown-linux-gnu) arch=amd64; tuple=x86_64-linux-gnu; compiler_package=x86-64-linux-gnu ;;
    *) printf '仅支持aarch64-unknown-linux-gnu或x86_64-unknown-linux-gnu\n' >&2; exit 2 ;;
esac
[ "$(uname -s)" = Linux ] || { printf '需要Linux宿主\n' >&2; exit 2; }
command -v dpkg >/dev/null && command -v apt-get >/dev/null || { printf '自动安装仅适用于既有Debian/Ubuntu apt宿主\n' >&2; exit 2; }
native_arch=$(dpkg --print-architecture)
case "$native_arch" in arm64|amd64) ;; *) printf '不支持的宿主架构\n' >&2; exit 2 ;; esac
effective_uid=$(id -u)

# 权限由真实交互终端处理；不使用sudo -S、缓存密码或调整系统权限。
as_root() {
    if [ "$effective_uid" -eq 0 ]; then "$@"; else sudo -- "$@"; fi
}

if [ "$mode" = install ]; then
    if [ "$native_arch" != "$arch" ] && ! dpkg --print-foreign-architectures | awk -v expected="$arch" '$0 == expected {found=1} END {exit !found}'; then
        as_root /usr/bin/dpkg --add-architecture "$arch"
    fi
    as_root apt-get update
    set -- build-essential pkg-config curl binutils tar dpkg-dev dbus-daemon "gcc-$compiler_package" "g++-$compiler_package"
    if [ "$framework" = nsh ]; then
        set -- "$@" "libgtk-4-dev:$arch"
        if [ "$native_arch" != "$arch" ]; then set -- "$@" "libgtk-4-dev:$native_arch"; fi
    else
        set -- "$@" "libfontconfig1-dev:$arch" "libfreetype-dev:$arch" "libxkbcommon-dev:$arch" "libxkbcommon-x11-dev:$arch" \
            "libwayland-dev:$arch" "libx11-dev:$arch" "libx11-xcb-dev:$arch" "libxcb1-dev:$arch"
    fi
    as_root apt-get install -y "$@"
    # 整个入口被sudo/pkexec提权时不能把root的Rust状态冒充原用户，也不猜测其HOME或身份。
    if [ "$effective_uid" -ne 0 ]; then rustup target add "$target"; fi
fi

# 检查真实编译器及目标pkg-config目录，不允许把宿主头文件冒充交叉目标依赖。
missing=0
for tool in "$tuple-gcc" "$tuple-g++" pkg-config readelf tar dpkg-deb dbus-daemon; do
    if command -v "$tool" >/dev/null 2>&1; then printf 'linux.tool.%s=present\n' "$tool";
    else printf 'linux.tool.%s=missing\n' "$tool"; missing=1; fi
done
if [ "$effective_uid" -eq 0 ]; then
    printf 'linux.rust.target=pending-original-user\n'
    printf 'linux.status=pending-original-user\n'
    printf 'linux.next.command=rustup target add %s\n' "$target"
    printf '请退出管理员上下文，在原用户终端执行上述命令，再用本入口 --check-only --target %s 复探。\n' "$target"
    missing=1
else
    for tool in rustup cargo rustc; do
        if command -v "$tool" >/dev/null 2>&1; then printf 'linux.tool.%s=present\n' "$tool";
        else printf 'linux.tool.%s=missing\n' "$tool"; missing=1; fi
    done
    if ! rustup target list --installed | awk -v expected="$target" '$0 == expected {found=1} END {exit !found}'; then
        printf 'linux.rust.target=missing\n'; missing=1
    else printf 'linux.rust.target=%s\n' "$target"; fi
fi
for library in $libraries; do
    if version=$(PKG_CONFIG_SYSROOT_DIR=/ PKG_CONFIG_LIBDIR="/usr/lib/$tuple/pkgconfig:/usr/share/pkgconfig" PKG_CONFIG_PATH= pkg-config --modversion "$library" 2>/dev/null); then
        printf 'linux.library.%s=%s\n' "$library" "$version"
        if [ "$library" = gtk4 ] && ! dpkg --compare-versions "$version" ge 4.14; then
            printf 'linux.library.gtk4=requires-4.14-or-later\n'; missing=1
        fi
    else printf 'linux.library.%s=missing\n' "$library"; missing=1; fi
done
printf 'linux.target=%s\n' "$target"
[ "$missing" -eq 0 ] || exit 20
