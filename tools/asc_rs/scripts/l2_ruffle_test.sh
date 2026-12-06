#!/bin/sh
# This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
# compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
# Apache Software Foundation (ASF) under the Apache License, Version 2.0;
# see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
#
# The L2 command for asc-corpus: runs one Ruffle regression test on the copy
# asc-corpus made of it (our ABC swapped into its committed SWF).
#
#   cargo test -p tests --test tests --no-run    # prints the test binary
#   asc-corpus --l2-cmd "tools/asc_rs/scripts/l2_ruffle_test.sh <test binary>"
#
# The copy is found under its parent directory (--root-dir) by its directory
# name, and the committed (swapped) SWF is used as is (use-precompiled), so
# nothing recompiles it. The test passes only if it ran and passed: an
# ignored test (e.g. no renderer) is not L2.
set -eu
bin=${1:?usage: l2_ruffle_test.sh <ruffle regression test binary>}
: "${ASC_CORPUS_DIR:?run from asc-corpus --l2-cmd (ASC_CORPUS_DIR is not set)}"
case $bin in
/*) ;;
*) bin=$(pwd)/$bin ;;
esac
root=$(dirname "$ASC_CORPUS_DIR")
name=$(basename "$ASC_CORPUS_DIR")
case $root in
*' '*)
    echo "l2_ruffle_test.sh: RUFFLE_TEST_OPTS cannot hold a path with spaces: $root" >&2
    exit 2
    ;;
esac
# The test binary runs from the tests crate, as under `cargo test`.
cd "$(dirname "$0")/../../../tests"
out=$(RUFFLE_TEST_OPTS="--root-dir $root --compile-mode use-precompiled" \
    "$bin" --exact "$name" 2>&1) || {
    printf '%s\n' "$out" >&2
    exit 1
}
printf '%s\n' "$out"
printf '%s\n' "$out" | grep -Eq 'test result: ok\. [1-9][0-9]* passed'
