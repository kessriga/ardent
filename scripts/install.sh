#!/bin/sh
set -eu

builtins="markdown rust"

install_binary() {
    set -- --locked --path "$checkout/crates/ardent-cli" --force --color never --config term.quiet=false "$@"
    # Cargo reports the final bin path after applying its install.root configuration.
    (cargo install "$@" && touch "$work/cargo-ok") 2>&1 | tee "$work/cargo.log" >&2
    [ -f "$work/cargo-ok" ] || return 1
    executable=$(awk '/^[[:space:]]*(Installing|Replacing) / {
        sub(/^[[:space:]]*(Installing|Replacing) /, "")
        sub(/\r$/, "")
        if (/\.exe$/) gsub(/\\/, "/")
        if (/\/bin\/ardent(\.exe)?$/) path = $0
    } END { print path }' "$work/cargo.log")
    if [ -z "$executable" ] || [ ! -x "$executable" ]; then
        echo "Cargo did not report the installed ardent executable" >&2
        return 1
    fi
}

cleanup() {
    if [ -n "$stage" ]; then
        if [ "$publishing" = yes ]; then
            for name in $builtins; do
                if [ ! -e "$stage/$name" ]; then
                    mv "$packages/$name" "$stage/$name" || return 1
                fi
                if [ -e "$stage/$name.old" ] || [ -L "$stage/$name.old" ]; then
                    mv "$stage/$name.old" "$packages/$name" || return 1
                fi
            done
        fi
        rm -rf "$stage"
    fi
    if [ -n "$guard" ]; then
        rm -f "$guard/pid"
        rmdir "$guard"
    fi
    rm -rf "$work"
}

lock_account() {
    # Cargo reveals the destination only after replacing the binary. Serialize before calling it.
    account_dir=${HOME:-${XDG_CONFIG_HOME:-}}
    if [ -z "$account_dir" ] || [ ! -d "$account_dir" ]; then
        echo "cannot locate the user directory for the installation lock" >&2
        exit 1
    fi
    lock=$account_dir/.ardent-installing
    if ! (umask 077 && mkdir "$lock"); then
        echo "cannot acquire $lock; if its installer has stopped, move the lock directory aside and retry" >&2
        exit 1
    fi
    guard=$lock
    echo "$$" > "$guard/pid"
}

publish_release() {
    packages=${executable%/*}/plugins
    if [ -L "$packages" ]; then
        echo "refusing to replace packages in a linked directory: $packages" >&2
        exit 1
    fi
    mkdir -p "$packages"
    # Claim the staging directory before either rename so two installers cannot interleave them.
    if ! (umask 077 && mkdir "$packages/.ardent-installing"); then
        echo "cannot stage packages at $packages/.ardent-installing; if no installer is running, move it aside and retry" >&2
        exit 1
    fi
    stage=$packages/.ardent-installing
    for name in $builtins; do
        cp -R "$checkout/plugins/$name" "$stage/$name"
    done
    publishing=yes
    for name in $builtins; do
        if [ -e "$packages/$name" ] || [ -L "$packages/$name" ]; then
            mv "$packages/$name" "$stage/$name.old"
        fi
        mv "$stage/$name" "$packages/$name"
    done
    publishing=no
}

main() {
    work=$(mktemp -d "${TMPDIR:-/tmp}/ardent-install.XXXXXXXX")
    stage=
    guard=
    publishing=no
    trap cleanup EXIT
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
    lock_account
    if [ -n "${1:-}" ]; then
        install_binary --root "$1"
    else
        install_binary
    fi

    publish_release
    for name in $builtins; do
        "$executable" plugin install "$name"
    done
}

main "$@"
