#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
binary="$repo_root/target/release/magicbookartd"
lut="$repo_root/windows-color-profiles/AL6DBB4724800255_display_factory_calibration_P3.xml"

if [ "${1:-}" = --lut-only ]; then
	if [ "$#" -ne 1 ]; then
		printf 'usage: %s --lut-only\n' "$0" >&2
		exit 2
	fi
	exec "$binary" drm-direct-test --lut "$lut" --lut-only
fi

mode=${1:-corrected}
if [ "$#" -gt 0 ]; then
	shift
fi
image=${1:-"$HOME/Pictures/BG-HonorP3.png"}

case "$mode" in
	original|corrected) ;;
	*)
		printf 'mode must be original or corrected\n' >&2
		exit 2
		;;
esac

if [ "$#" -gt 1 ]; then
	printf 'usage: %s [original|corrected] [image.png] | --lut-only\n' "$0" >&2
	exit 2
fi

for path in "$binary" "$lut" "$image"; do
	if [ ! -f "$path" ]; then
		printf 'file not found: %s\n' "$path" >&2
		exit 1
	fi
done

exec "$binary" drm-direct-test --lut "$lut" --image "$image" --mode "$mode"
