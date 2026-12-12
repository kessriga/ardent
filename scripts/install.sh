#!/bin/sh
set -eu

builtins="markdown rust markdown-task yaml datetime"
driver_name=ardent-install-driver

build_driver() {
    cargo install --offline --locked --no-track --quiet --path "$checkout/crates/ardent-cli/install-driver" \
        --target-dir "$work/driver-build" --root "$work/driver"
    driver=$work/driver/bin/$driver_name
}

find_install_root() {
    root=${1:-${CARGO_INSTALL_ROOT:-}}
    if [ -n "$root" ]; then
        return
    fi
    # This standalone crate inherits the CLI's Cargo configuration. Without --force, Cargo preserves an existing probe.
    if cargo install --offline --locked --no-track --color never --config term.quiet=false \
        --path "$checkout/crates/ardent-cli/install-driver" --target-dir "$work/driver-build" > "$work/probe.log" 2>&1
    then
        probe=$(sed -nE 's/^[[:space:]]*Installing ((.*\/)?bin\/ardent-install-driver)$/\1/p' "$work/probe.log")
        touch "$work/owns-probe"
    else
        # shellcheck disable=SC2016 # Cargo quotes both paths with literal backticks.
        probe=$(sed -nE 's/^error: binary `ardent-install-driver` already exists in destination `((.*\/)?bin\/ardent-install-driver)`$/\1/p' "$work/probe.log")
    fi
    if [ -z "$probe" ]; then
        cat "$work/probe.log" >&2
        echo "Cargo did not identify its installation directory" >&2
        exit 1
    fi
    root=${probe%bin/ardent-install-driver}
    root=${root:-.}
}

remove_own_probe() {
    if [ -f "$work/owns-probe" ] && [ ! -L "$bin/$driver_name" ] && cmp -s "$bin/$driver_name" "$driver"; then
        rm -f "$bin/$driver_name"
    fi
}

restore_binary() {
    saved=$stage/ardent.old
    if [ ! -e "$saved" ] && [ ! -L "$saved" ]; then
        rm -f "$bin/ardent"
    elif [ -L "$saved" ] && [ -L "$bin/ardent" ] && [ "$(readlink "$saved")" = "$(readlink "$bin/ardent")" ]; then
        return
    elif [ "$saved" -ef "$bin/ardent" ]; then
        return
    elif [ "$copied" = yes ] && [ ! -L "$saved" ] && [ ! -L "$bin/ardent" ] && cmp -s "$saved" "$bin/ardent"; then
        return
    else
        mv -f "$saved" "$bin/ardent"
    fi
}

rollback() {
    if [ -n "$stage" ]; then
        if [ "$phase" = binary ]; then
            restore_binary || return 1
        fi
        if [ "$phase" = packages ] || [ "$phase" = binary ]; then
            for name in $builtins; do
                if [ ! -e "$stage/$name" ]; then
                    mv "$packages/$name" "$stage/$name" || return 1
                fi
                if [ -e "$backup.$name" ] || [ -L "$backup.$name" ]; then
                    mv "$backup.$name" "$packages/$name" || return 1
                fi
            done
        fi
        if [ "$phase" = committed ]; then
            for name in $builtins; do
                if ! rm -rf "$backup.$name"; then
                    echo "ardent: previous installation files require manual cleanup at $backup.$name" >&2
                fi
            done
        fi
        rm -rf "$stage"
    fi
}

publish() {
    umask "$1"
    root=$2
    checkout=$3
    work=$4
    driver=$work/driver/bin/$driver_name
    bin=$root/bin
    packages=$bin/plugins
    stage=
    phase=staging
    copied=no
    trap rollback EXIT
    trap 'exit 1' HUP INT TERM
    remove_own_probe
    if [ -L "$packages" ]; then
        echo "refusing to replace packages in a linked directory: $packages" >&2
        exit 1
    fi
    if [ ! -d "$packages" ]; then
        mkdir "$packages"
        "$driver" package-root-access "$bin" "$packages"
    fi
    if ! (umask 077 && mkdir "$packages/.ardent-installing"); then
        echo "cannot stage packages at $packages/.ardent-installing; move the interrupted installation aside and retry" >&2
        exit 1
    fi
    stage=$packages/.ardent-installing
    if [ -f "$bin/ardent" ] || [ -L "$bin/ardent" ]; then
        # Cargo replaces executables by rename. A hard link preserves the original owner and inode.
        if ! ln -P "$bin/ardent" "$stage/ardent.old" 2>/dev/null; then
            cp -pP "$bin/ardent" "$stage/ardent.old"
            copied=yes
        fi
    elif [ -e "$bin/ardent" ]; then
        echo "cannot replace $bin/ardent: expected an executable" >&2
        exit 1
    fi
    for name in $builtins; do
        cp -R "$checkout/plugins/$name" "$stage/$name"
        "$driver" package-access "$packages" "$stage/$name"
    done
    # The marker records a unique sibling prefix. Linux permits renaming a foreign 0755 directory within its parent.
    marker=$(mktemp "$stage/.ardent-retired.XXXXXXXX")
    backup=$packages/${marker##*/}
    for name in $builtins; do
        if [ -e "$backup.$name" ] || [ -L "$backup.$name" ]; then
            echo "cannot back up $name: $backup.$name already exists" >&2
            exit 1
        fi
    done
    phase=packages
    for name in $builtins; do
        if [ -e "$packages/$name" ] || [ -L "$packages/$name" ]; then
            mv "$packages/$name" "$backup.$name"
        fi
        mv "$stage/$name" "$packages/$name"
    done
    phase=binary
    cargo install --locked --path "$checkout/crates/ardent-cli" --force --root "$root"
    "$driver" package-access "$bin" "$bin/ardent"
    phase=committed
}

prepare_tracking() (
    if [ -f "$root/.crates.toml" ] && [ -f "$root/.crates2.json" ]; then
        return
    fi
    stage=$(mktemp -d "$root/.ardent-cargo.XXXXXXXX")
    trap 'rm -rf "$stage"' EXIT
    cargo install --list --root "$stage" >/dev/null
    "$driver" publish-tracking "$root" "$stage"
)

main() {
    work=$(mktemp -d "${TMPDIR:-/tmp}/ardent-install.XXXXXXXX")
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    if [ "${1:-}" = --checkout ]; then
        checkout=.
        shift
    else
        curl -fsSL https://codeload.github.com/kessriga/ardent/tar.gz/refs/heads/main -o "$work/source.tar.gz"
        mkdir "$work/source"
        tar -xzf "$work/source.tar.gz" -C "$work/source" --strip-components=1
        checkout=$work/source
    fi
    build_driver
    find_install_root "${1:-}"
    case "$root" in /*) ;; *) root=$PWD/$root ;; esac
    mkdir -p "$root"
    sharing=$("$driver" prepare-bin "$root")
    if [ "$sharing" = shared ]; then
        prepare_tracking
    fi
    root=$(cd "$root" && pwd -P)
    original_umask=$(umask)
    (umask 022 && exec "$driver" install-lock "$root/bin" "$checkout/scripts/install.sh" --install "$original_umask" "$root" "$checkout" "$work")
}

install() {
    root=$2
    checkout=$3
    work=$4
    "$work/driver/bin/$driver_name" release-lock "$root/bin" "$checkout/scripts/install.sh" --publish "$@"
    umask "$1"
    "$root/bin/ardent" plugin refresh-bundled
}

if [ "${1:-}" = --install ]; then
    shift
    install "$@"
elif [ "${1:-}" = --publish ]; then
    shift
    publish "$@"
else
    main "$@"
fi
