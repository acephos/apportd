#!/bin/bash
# Tests and builds the server: duo run -m 2 --get server/apportd-server -- server/build.sh, in the project's folder.
# `server/build.sh test` only tests. It is made of this folder and of what it shares with Doomscroller's server, which
# stands in the doomscroller repo beside this one.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
blood=$(command -v blood || echo ~/.blood/bin/blood)
mkdir -p .work/a .work/l
rm -f .work/?/*.blood
cp ./*.blood .work/a/
cp ../../doomscroller/lane/blood/*.blood .work/l/
echo 'Workspace { members: ["l", "a"] }' > .work/workspace.blood
cd .work
"$blood" test
[[ ${1:-} != test ]] || exit 0
# --strip-blame leaves out where in the source a check stopped it; build without it to know.
"$blood" build apportd.main --release --opt s --strip-blame -o apportd-server
strip apportd-server
mv apportd-server ../apportd-server
ls -l ../apportd-server
