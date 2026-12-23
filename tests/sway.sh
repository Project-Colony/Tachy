#!/bin/bash
# One complete trip on a real desktop: Sway without a screen, the programs of
# wl-clipboard, and wtype for the keyboard. Everything lives in a new folder.
#
#   tests/sway.sh target/debug/tachy [PICTURES]
#
# PICTURES is a folder for pictures of the screen, taken with grim.
set -euo pipefail

tachy=$(realpath "$1")
pictures=${2:+$(realpath "$2")}
root=$(mktemp -d)
mkdir -m 700 "$root/run" "$root/home"
cleanup() {
  code=$?
  if [ "$code" -ne 0 ]; then
    tail -n 30 "$root/sway.log" "$root/home/.local/share/Colony/Tachy/"*.log || true
  fi
  # shellcheck disable=SC2046
  kill $(jobs -p) 2>/dev/null || true
  wait || true
  rm -rf "$root"
}
trap cleanup EXIT
fail() { echo "FAILED: $*" >&2; exit 1; }
until_true() {
  for _ in $(seq 100); do
    if eval "$2"; then return; fi
    sleep 0.1
  done
  fail "$1"
}
closed() {
  until_true "the hand closes" '! kill -0 "$hand" 2> /dev/null'
  wait "$hand" || fail "the hand ended with an error"
}
picture() { [ -z "$pictures" ] || grim "$pictures/$1.png"; }

export HOME=$root/home XDG_RUNTIME_DIR=$root/run LANG=C.UTF-8
unset WAYLAND_DISPLAY DISPLAY XDG_CONFIG_HOME XDG_DATA_HOME HYPRLAND_INSTANCE_SIGNATURE
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
echo 'output HEADLESS-1 resolution 1920x1080 position 0 0 bg #1d2433 solid_color' > "$root/config"
sway -c "$root/config" > "$root/sway.log" 2>&1 &
until_true "sway starts" 'compgen -G "$XDG_RUNTIME_DIR/wayland-?" > /dev/null'
WAYLAND_DISPLAY=$(basename "$(compgen -G "$XDG_RUNTIME_DIR/wayland-?" | head -n 1)")
SWAYSOCK=$(compgen -G "$XDG_RUNTIME_DIR/sway-ipc.*" | head -n 1)
export WAYLAND_DISPLAY SWAYSOCK

# A keyboard that stays: the seat has none, and each wtype takes its own away.
wtype -s 170000 &

"$tachy" daemon 2> /dev/null &
until_true "the daemon follows the clipboard" '"$tachy" status > /dev/null 2>&1'
"$tachy" status
cards() { "$tachy" list --json --content | jq "$1"; }

printf 'the first text\n' | wl-copy
until_true "a text becomes a card" '[ "$(cards length)" = 1 ]'
wl-copy --type image/png < "$(dirname "$0")/../assets/screenshots/hand.png"
until_true "a picture becomes a card" '[ "$(cards length)" = 2 ]'
# As password managers mark it. Older versions of wl-copy have no --sensitive.
wl-copy --type x-kde-passwordManagerHint secret
until_true "a secret is seen" '[ "$("$tachy" status --json | jq -r .last_copy.reason)" = secret ]'
[ "$(cards length)" = 2 ] || fail "the secret was kept"

"$tachy" toggle 2> /dev/null &
hand=$!
until_true "the hand opens" '[ "$("$tachy" status --json | jq ".openings_ms | length")" = 1 ]'
sleep 1
picture sway-hand
# The picture is the first card. The next one is the text.
wtype -k Right
sleep 0.5
# Whether the band covers the middle of the screen, which has the colour of the
# background when it does not.
is_high() { [ "$(grim -g '10,400 1x1' -t ppm - | tail -c 3 | od -An -tx1 | tr -d ' ')" != 1d2433 ]; }
if is_high; then fail "the band is high from the start"; fi
wtype -k Up
until_true "the band is higher" is_high
sleep 1
picture sway-close-up
wtype -k Down
until_true "the band is low again" '! is_high'
picture sway-hand-again
wtype -k Return
closed
[ "$(wl-paste --no-newline)" = "$(printf 'the first text\n')" ] || fail "the card is not on the clipboard"

# A text from another program goes into the one that is being written.
printf 'pasted, then ' | wl-copy
until_true "the second text becomes a card" '[ "$(cards length)" = 3 ]'
"$tachy" toggle 2> /dev/null &
hand=$!
until_true "the hand opens for the editor" '[ "$("$tachy" status --json | jq ".openings_ms | length")" = 2 ]'
sleep 1
wtype -M ctrl -k e -m ctrl
until_true "the editor is there" is_high
sleep 1
wtype -M ctrl -k v -m ctrl
sleep 1
picture sway-pasted
wtype -M ctrl -k Return -m ctrl
until_true "the changed text becomes a card" '[ "$(cards length)" = 4 ]'
[ "$(cards '.[0].text')" = '"pasted, then the first text\n"' ] || fail "the paste gave $(cards '.[0].text')"
"$tachy" toggle
closed

# A picture outlives the program that copied it.
wl-copy --foreground --type image/png < "$(dirname "$0")/../assets/screenshots/first-launch.png" &
copier=$!
until_true "the second picture becomes a card" '[ "$(cards length)" = 5 ]'
kill "$copier"
until_true "the picture comes back" 'wl-paste --list-types | grep -q x-tachy-offer'
wl-paste --type image/png | cmp - "$(dirname "$0")/../assets/screenshots/first-launch.png"

"$tachy" toggle 2> /dev/null &
hand=$!
until_true "the hand opens again" '[ "$("$tachy" status --json | jq ".openings_ms | length")" = 3 ]'
sleep 1
wtype -M shift -k Delete -m shift
until_true "a card is deleted" '[ "$(cards length)" = 4 ]'
sleep 1
picture sway-deleted
wtype -M ctrl -k z -m ctrl
until_true "the card comes back" '[ "$(cards length)" = 5 ]'
"$tachy" toggle
closed
"$tachy" status

# Two copies in a pile come back in their order. Sway has no way to paste, so the
# clipboard tells it.
left() { "$tachy" status --json | jq '.pile.left'; }
"$tachy" collect
printf 'one' | wl-copy
until_true "the first copy joins the pile" '[ "$(left)" = 1 ]'
printf 'two' | wl-copy
until_true "the second copy joins the pile" '[ "$(left)" = 2 ]'
sleep 1
picture sway-pile
"$tachy" next
[ "$(wl-paste --no-newline)" = one ] || fail "the pile gave $(wl-paste)"
"$tachy" next
[ "$(wl-paste --no-newline)" = two ] || fail "the pile gave $(wl-paste)"
[ "$(left)" = null ] || fail "the pile is not over"

# Both are lifted and joined: the last copy, then the one before.
"$tachy" toggle 2> /dev/null &
hand=$!
until_true "the hand opens for two cards" '[ "$("$tachy" status --json | jq ".openings_ms | length")" = 4 ]'
sleep 1
wtype -k Home
wtype -M shift -k Right -m shift
sleep 1
picture sway-lifted
wtype -k Return
closed
[ "$(wl-paste --no-newline)" = "$(printf 'two\none')" ] || fail "the lifted cards gave $(wl-paste)"

"$tachy" forget 10m
[ "$(cards length)" = 0 ] || fail "cards of the last minutes are left"
until_true "the clipboard is empty" '! wl-paste --list-types > /dev/null 2>&1'
echo "Everything worked."
