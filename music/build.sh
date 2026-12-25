#!/bin/bash
# Tests and builds apportd-music:
#   duo run -m 2 --get music/apportd-music -- music/build.sh
# `music/build.sh test` only tests.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
blood=$(command -v blood || echo ~/.blood/bin/blood)
mkdir -p .work/m .work/l
rm -f .work/?/*.blood
cp ./*.blood .work/m/
cp ../../doomscroller/lane/blood/*.blood .work/l/
echo 'Workspace { members: ["l", "m"] }' > .work/workspace.blood
cd .work
"$blood" test
[[ ${1:-} != test ]] || exit 0
"$blood" build music.main --release --opt s --strip-blame -o apportd-music
strip apportd-music
mv apportd-music ../apportd-music
ls -l ../apportd-music
