#!/usr/bin/env bash
# Builds and tests the engine the way one app builds its Rust code.
#   RUST     the app's compiler
#   APP      tdesktop or unigram, for the app's release settings
#   TESTS    targets the tests run on, here
#   TARGETS  targets the app ships, built into a combined library and a DLL
#   STD      "build" when a target needs Rust's standard library built from source, as Windows 7 does
set -euo pipefail

if ! command -v rustup >/dev/null; then
    case "$(uname -s)" in
        MINGW* | MSYS*)
            arch=$([ "$(uname -m)" = aarch64 ] || [ "$PROCESSOR_ARCHITECTURE" = ARM64 ] && echo aarch64 || echo x86_64)
            curl -sSfL -o rustup-init.exe "https://static.rust-lang.org/rustup/dist/$arch-pc-windows-msvc/rustup-init.exe"
            ./rustup-init.exe -y --profile minimal --default-toolchain none
            rm rustup-init.exe
            ;;
        *) curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none ;;
    esac
    export PATH="$HOME/.cargo/bin:$PATH"
fi

components=()
[ "${STD:-}" = build ] && components=(--component rust-src)
targets=()
for target in $TESTS $TARGETS; do
    case "$target" in *-win7-*) ;; *) targets+=(--target "$target") ;; esac
done
# macOS has bash 3.2, which calls an empty array unset.
rustup toolchain install "$RUST" --profile minimal ${components[@]+"${components[@]}"} ${targets[@]+"${targets[@]}"}
rustc "+$RUST" --version

case "$APP" in
    tdesktop) profile=(--config "profile.release.opt-level='z'") ;;
    unigram) profile=(--config "profile.release.opt-level=3") ;;
    *) echo "unknown app $APP" >&2; exit 1 ;;
esac
profile+=(--config "profile.release.lto='thin'" --config "profile.release.codegen-units=1" --config "profile.release.panic='unwind'")

for target in $TESTS; do
    echo "::group::Tests, $target"
    RUSTFLAGS="-D warnings" cargo "+$RUST" test --locked --workspace --target "$target"
    echo "::endgroup::"
done

for target in $TARGETS; do
    echo "::group::Library, $target"
    if [ "${STD:-}" = build ]; then
        # The standard library is compiled here too, so its warnings must not fail the build.
        RUSTC_BOOTSTRAP=1 cargo "+$RUST" rustc --locked -p loom-umbrella --lib --release \
            --crate-type staticlib --crate-type cdylib --target "$target" -Z build-std=std,panic_abort "${profile[@]}"
    else
        RUSTFLAGS="-D warnings" cargo "+$RUST" rustc --locked -p loom-umbrella --lib --release \
            --crate-type staticlib --crate-type cdylib --target "$target" "${profile[@]}"
    fi
    ls -l "target/$target/release" | grep -E 'loom_umbrella\.(dll|lib)$|libloom_umbrella\.(a|so|dylib)$'
    echo "::endgroup::"
done
