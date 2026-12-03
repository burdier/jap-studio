#!/usr/bin/env bash
# Run in an environment with git, CMake, make, and a C/C++ compiler. Does not install globally.
set -euo pipefail
sampler_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
sampler_prefix="$sampler_root/.local/sfizz"
sampler_source="$sampler_root/.local/sfizz-source"
sampler_build="$sampler_root/.local/sfizz-build"
sampler_revision=4e70dc0bef53b41f2853ed46e26f5911114c92d0 # sfizz 1.2.3, BSD-2-Clause
if [[ ! -d "$sampler_source/.git" ]]; then
    git clone --depth 1 --branch 1.2.3 https://github.com/sfztools/sfizz.git "$sampler_source"
fi
if [[ "$(git -C "$sampler_source" rev-parse HEAD)" != "$sampler_revision" ]]; then
    echo 'The sfizz checkout does not match the pinned revision; use a clean directory.' >&2
    exit 1
fi
git -C "$sampler_source" submodule update --init --recursive --depth 1
cmake_extra=()
if [[ "$(uname -s)" == "Darwin" && "$(uname -m)" == "arm64" ]]; then
    # sfizz 1.2.3's CMake matches `arm.*` and passes 32-bit ARM flags on macOS arm64;
    # AppleClang 17+ also rejects old `Base::template fn(...)` calls in bundled atomic_queue.
    cmake_extra+=(
        -DPROJECT_SYSTEM_PROCESSOR=aarch64
        -DCMAKE_OSX_DEPLOYMENT_TARGET=12.0
        -DCMAKE_CXX_FLAGS="-Wno-missing-template-arg-list-after-template-kw"
    )
fi
cmake -S "$sampler_source" -B "$sampler_build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$sampler_prefix" -DSFIZZ_JACK=OFF -DSFIZZ_RENDER=OFF \
    -DSFIZZ_TESTS=OFF -DSFIZZ_SHARED=ON -DSFIZZ_GIT_SUBMODULE_CHECK=OFF \
    "${cmake_extra[@]}"
cmake --build "$sampler_build" --target sfizz_shared -j "${HAY_BUILD_JOBS:-2}"
mkdir -p "$sampler_prefix/lib" "$sampler_prefix/licenses"
shopt -s nullglob
shared_libs=(
    "$sampler_build"/library/lib/libsfizz.so*
    "$sampler_build"/library/lib/libsfizz*.dylib
)
if [[ ${#shared_libs[@]} -eq 0 ]]; then
    echo "No built sfizz shared library found in $sampler_build/library/lib" >&2
    exit 1
fi
cp -a "${shared_libs[@]}" "$sampler_prefix/lib/"
cp "$sampler_source/LICENSE" "$sampler_prefix/licenses/sfizz.txt"
cp "$sampler_source/README.md" "$sampler_prefix/licenses/README.md"
echo "sfizz installed for Hay at $sampler_prefix"
