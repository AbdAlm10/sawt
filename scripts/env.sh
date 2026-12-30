# Project-local toolchain: nothing is installed system-wide.   usage: . scripts/env.sh
R="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -W 2>/dev/null || pwd)"
export RUSTUP_HOME="$R/.toolchain/rustup" CARGO_HOME="$R/.toolchain/cargo"
U="$(cygpath -u "$R")/.toolchain"
export PATH="$U/cargo/bin:$U/gcc/ucrt64/bin:$PATH:/c/Program Files/nodejs"
