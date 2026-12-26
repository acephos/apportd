#!/bin/bash
# Tests and builds apportd-yt (with lane/blood):
#   duo run -m 2 --get youtube/apportd-yt -- youtube/build.sh
# `youtube/build.sh test` only tests.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
blood=$(command -v blood || echo ~/.blood/bin/blood)
mkdir -p .work/y .work/l
rm -f .work/?/*.blood
cp ./*.blood .work/y/
cp ../../doomscroller/lane/blood/*.blood .work/l/
echo 'Workspace { members: ["l", "y"] }' > .work/workspace.blood
cd .work
"$blood" test
[[ ${1:-} != test ]] || exit 0
"$blood" build yt.main --release --opt s --strip-blame -o apportd-yt
strip apportd-yt
mv apportd-yt ../apportd-yt
ls -l ../apportd-yt
