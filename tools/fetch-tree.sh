#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Get a source tree at the base commit of a REV file and apply the patches
# of the folder of the REV file (patches/*.patch, in name order).
#
#   tools/fetch-tree.sh <rev-file> <dir>
#
# <rev-file>  uboot/UBOOT_REV or kernel/KERNEL_REV (url=, branch=, commit=)
# <dir>       the folder for the tree. A tree that has the base commit
#             already is reset to it, so the script needs no new fetch.
# The patches become commits with fixed committer data, so the same base
# and the same patches always give the same commit hashes.
# Env: TREE_URL  another URL for the fork (default: url= of the REV file)
set -eu
[ $# -eq 2 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
REVF=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
DIR=$2
PATCHES=$(dirname "$REVF")/patches
URL=${TREE_URL:-$(sed -n 's/^url=//p' "$REVF")}
REV=$(sed -n 's/^commit=//p' "$REVF")
BRANCH=$(sed -n 's/^branch=//p' "$REVF")
[ -n "$REV" ] || { echo "ERROR: no commit= in $REVF" >&2; exit 1; }
[ -n "$URL" ] || { echo "ERROR: no url= in $REVF" >&2; exit 1; }

mkdir -p "$DIR"
if git -C "$DIR" cat-file -e "$REV^{commit}" 2>/dev/null; then
	echo "== $DIR has $REV"
else
	echo "== fetch $URL $REV ($BRANCH)"
	git -C "$DIR" init -q
	git -C "$DIR" fetch -q --depth 1 "$URL" "$REV"
fi
git -C "$DIR" -c advice.detachedHead=false checkout -q --force "$REV"
git -C "$DIR" clean -q -f -d
n=0
for p in "$PATCHES"/*.patch; do
	[ -e "$p" ] || continue
	GIT_COMMITTER_NAME=build GIT_COMMITTER_EMAIL=build@localhost \
		git -C "$DIR" -c commit.gpgsign=false am -q --committer-date-is-author-date "$p" ||
		{ git -C "$DIR" am --abort 2>/dev/null; echo "ERROR: $p does not apply" >&2; exit 1; }
	n=$((n + 1))
done
echo "== $DIR: $(git -C "$DIR" log -1 --format='%h %s') ($n patches on $(echo "$REV" | cut -c1-12))"
