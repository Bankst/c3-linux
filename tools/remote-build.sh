#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Run build.sh on another host over SSH, or get its output.
#
#   BUILD_HOST=<host> tools/remote-build.sh start [--public] [--keys <file>] [--unit <file>]
#       [--sign <key>] [--trust <file.pub>]...
#   BUILD_HOST=<host> tools/remote-build.sh status
#   BUILD_HOST=<host> tools/remote-build.sh fetch <local-out-dir>
#
# start:  send the files of the repository (also the changes that are not
#         committed) to $BUILD_DIR/src on the host, then start build.sh
#         there in the background. The log is $BUILD_DIR/build.log. The
#         key, unit and trust files and the signing key (<key>.key and
#         <key>.pub, build.sh --sign) go to the host with the sources.
# status: show the end of the log.
# fetch:  copy the image of the last run, its update bundle (when there is
#         one) and their .sha256 files.
# Env: BUILD_HOST  the SSH host (required, no default)
#      BUILD_DIR   the folder on the host, relative to its home folder
#                  (default build/c3-linux)
#      SKIP        given to build.sh
set -eu
[ $# -ge 1 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
: "${BUILD_HOST:?set BUILD_HOST}"
BD=${BUILD_DIR:-build/c3-linux}
REPO=$(cd "$(dirname "$0")/.." && pwd)
cmd=$1
shift
case $cmd in
start)
	ARGS=
	ssh "$BUILD_HOST" "rm -rf $BD/src $BD/in && mkdir -p $BD/src $BD/in $BD/work $BD/out"
	while [ $# -gt 0 ]; do
		case "$1" in
		--public) ARGS="$ARGS --public"; shift;;
		--keys|--unit)
			[ $# -ge 2 ] && [ -s "$2" ] || { echo "ERROR: $1 needs a file" >&2; exit 2; }
			f=${1#--}
			ssh "$BUILD_HOST" "cat > $BD/in/$f" < "$2"
			ARGS="$ARGS $1 in/$f"; shift 2;;
		--trust)
			[ $# -ge 2 ] && [ -s "$2" ] || { echo "ERROR: $1 needs a file" >&2; exit 2; }
			f=trust/$(basename "$2")
			ssh "$BUILD_HOST" "mkdir -p $BD/in/trust && cat > $BD/in/$f" < "$2"
			ARGS="$ARGS --trust in/$f"; shift 2;;
		--sign)
			[ $# -ge 2 ] && [ -s "$2.key" ] && [ -s "$2.pub" ] || { echo "ERROR: --sign needs <key>.key and <key>.pub" >&2; exit 2; }
			k=$(basename "$2")
			ssh "$BUILD_HOST" "umask 077 && cat > $BD/in/$k.key" < "$2.key"
			ssh "$BUILD_HOST" "cat > $BD/in/$k.pub" < "$2.pub"
			ARGS="$ARGS --sign in/$k"; shift 2;;
		*) echo "ERROR: unknown option $1" >&2; exit 2;;
		esac
	done
	echo "== send the repository"
	(cd "$REPO" && git ls-files -z -c -o --exclude-standard | tar -c --null -T -) |
		ssh "$BUILD_HOST" "tar -x -C $BD/src"
	ssh -n "$BUILD_HOST" "cd $BD && SKIP='${SKIP:-}' setsid -f sh src/build.sh$ARGS work out > build.log 2>&1 < /dev/null"
	echo "== started, see: BUILD_HOST=$BUILD_HOST $0 status"
	;;
status)
	ssh "$BUILD_HOST" "tail -n 30 $BD/build.log"
	;;
fetch)
	[ $# -eq 1 ] || { echo "ERROR: give the local output folder" >&2; exit 2; }
	mkdir -p "$1"
	f=$(ssh "$BUILD_HOST" "cd $BD/out && ls -t c3-linux-*.img.zst | head -n 1")
	[ -n "$f" ] || { echo "ERROR: no image on the host" >&2; exit 1; }
	scp -q "$BUILD_HOST:$BD/out/$f" "$BUILD_HOST:$BD/out/$f.sha256" "$1/"
	(cd "$1" && sha256sum -c "$f.sha256")
	b=${f%.img.zst}.c3up
	if ssh -n "$BUILD_HOST" "test -s $BD/out/$b"; then
		scp -q "$BUILD_HOST:$BD/out/$b" "$BUILD_HOST:$BD/out/$b.sha256" "$1/"
		(cd "$1" && sha256sum -c "$b.sha256")
	fi
	;;
*)
	echo "ERROR: unknown command $cmd" >&2; exit 2;;
esac
