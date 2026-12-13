#!/usr/bin/env bash
# Read-only hardware discovery for the Roland SH-201 on Linux (native or WSL 2).
#
# Reports how the kernel sees the SH-201 (USB 0582:00ad): descriptors,
# interfaces, bound drivers, ALSA cards, MIDI ports and audio streams.
# When asked, it also talks to the synth, but only with read-only messages:
# a MIDI Identity Request and Roland RQ1 data requests. A guard refuses
# anything else, so the script can never send DT1 (data set) or change the
# synth's memory.
#
# Run it with sudo or as root for a complete descriptor dump and kernel log.
# The full procedure is in docs/hardware-session-1.md.
set -euo pipefail

readonly VID=0582 PID=00ad

usage() {
  cat <<'EOF'
Usage: hw-discovery.sh [options]

  --self-test           check the message builder and the safety guard, then exit
  --load-module         load snd-usb-audio first (needs root; useful in WSL)
  --port hw:X,Y,Z       ALSA rawmidi port to use instead of auto-detection
  --no-identity         do not send the Identity Request
  --backup              read all 32 user patches with RQ1 (read-only)
  --panel-capture SECS  record incoming MIDI for SECS seconds while you use the panel
  --audio-test          play a test tone through the SH-201 and record 5 seconds
  --out DIR             capture folder (default: the repository's captures/ folder)
EOF
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out_base="$(cd "$script_dir/.." && pwd)/captures"
load_module=false
port=""
identity=true
backup=false
panel_secs=0
audio_test=false
self_test=false

while (($# > 0)); do
  case $1 in
    --self-test) self_test=true ;;
    --load-module) load_module=true ;;
    --port) port=${2:?"--port needs a value"}; shift ;;
    --no-identity) identity=false ;;
    --backup) backup=true ;;
    --panel-capture) panel_secs=${2:?"--panel-capture needs a number of seconds"}; shift ;;
    --audio-test) audio_test=true ;;
    --out) out_base=${2:?"--out needs a folder"}; shift ;;
    -h | --help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

if ! [[ $panel_secs =~ ^[0-9]+$ ]]; then
  echo "--panel-capture needs a whole number of seconds" >&2
  exit 2
fi

# --- SysEx: builder and safety guard ---------------------------------------

# Prints a Roland RQ1 (data request) for the SH-201, model ID 00 00 16.
# Usage: rq1 DEVICE_ID ADDR1 ADDR2 ADDR3 ADDR4 SIZE1 SIZE2 SIZE3 SIZE4
rq1() {
  local dev=$1 sum=0 byte
  shift
  for byte in "$@"; do sum=$((sum + byte)); done
  printf 'F0 41 %02X 00 00 16 11' "$dev"
  for byte in "$@"; do printf ' %02X' "$byte"; done
  printf ' %02X F7' $(((128 - sum % 128) % 128))
}

# True only for the two read-only message types this script may send:
# an Identity Request, or an SH-201 RQ1.
is_read_only_message() {
  local hex=${1^^}
  local b='[0-7][0-9A-F]'
  local identity_re="^F0 7E $b 06 01 F7$"
  local rq1_re="^F0 41 $b 00 00 16 11( $b){9} F7$"
  [[ $hex =~ $identity_re || $hex =~ $rq1_re ]]
}

run_self_test() {
  local failures=0 result
  check() { # description actual expected
    if [[ $2 == "$3" ]]; then
      echo "ok   - $1"
    else
      echo "FAIL - $1: got '$2', expected '$3'"
      failures=$((failures + 1))
    fi
  }
  # Worked examples from Roland's SH-201 MIDI Implementation, the community
  # bank-dump file and the mido documentation.
  check "RQ1 temporary patch" "$(rq1 0x10 0x10 0 0 0 0 0 0x15 0x42)" \
    "F0 41 10 00 00 16 11 10 00 00 00 00 00 15 42 19 F7"
  check "RQ1 user patch 1" "$(rq1 0x10 0x20 0 0 0 0 0 0x15 0x42)" \
    "F0 41 10 00 00 16 11 20 00 00 00 00 00 15 42 09 F7"
  check "RQ1 user patch 32" "$(rq1 0x10 0x20 0x1F 0 0 0 0 0x15 0x42)" \
    "F0 41 10 00 00 16 11 20 1F 00 00 00 00 15 42 6A F7"
  check "RQ1 user patch 3, delay block" "$(rq1 0x10 0x20 0x02 0x03 0 0 0 0 0x05)" \
    "F0 41 10 00 00 16 11 20 02 03 00 00 00 00 05 56 F7"
  check "RQ1 user patch 1, common block" "$(rq1 0x10 0x20 0 0 0 0 0 0 0x21)" \
    "F0 41 10 00 00 16 11 20 00 00 00 00 00 00 21 3F F7"

  if is_read_only_message "F0 7E 7F 06 01 F7"; then result=allowed; else result=refused; fi
  check "guard allows the Identity Request" "$result" allowed
  if is_read_only_message "$(rq1 0x10 0x20 0 0 0 0 0 0x15 0x42)"; then result=allowed; else result=refused; fi
  check "guard allows an RQ1" "$result" allowed
  # DT1 example from the MIDI Implementation: Temporary Patch Reverb Size = 1.
  if is_read_only_message "F0 41 10 00 00 16 12 10 00 04 02 00 6A F7"; then result=allowed; else result=refused; fi
  check "guard refuses a DT1" "$result" refused
  if is_read_only_message "C0 05"; then result=allowed; else result=refused; fi
  check "guard refuses a Program Change" "$result" refused
  if is_read_only_message "F0 41 10 00 00 16 11 20 00 00 00 00 00 15 42 09 F7 F0 41 10 00 00 16 12 10 00 04 02 00 6A F7"; then result=allowed; else result=refused; fi
  check "guard refuses an RQ1 followed by a DT1" "$result" refused

  if ((failures == 0)); then
    echo "Self-test passed."
  else
    echo "Self-test failed: $failures check(s)."
    return 1
  fi
}

# --- Helpers ----------------------------------------------------------------

section() { printf '\n=== %s ===\n' "$1"; }

read_attr() { # sysfs file -> its content, or "-"
  if [[ -r $1 ]]; then tr -d '\n' <"$1"; else printf -- '-'; fi
}

hex_bytes() { # file -> "F0 7E ..." in upper case
  od -An -v -tx1 "$1" | tr -s ' \n' '  ' | sed 's/^ *//; s/ *$//' | tr 'a-f' 'A-F'
}

# Prints "messages=N dt1=N bad_checksums=N bytes=N" for a file of raw SysEx.
syx_stats() {
  od -An -v -tu1 "$1" | awk '
    { for (i = 1; i <= NF; i++) b[n++] = $i }
    END {
      msgs = 0; dt1 = 0; bad = 0
      for (i = 0; i < n; i++) {
        if (b[i] != 240) continue
        start = i
        for (j = i + 1; j < n && b[j] != 247; j++) ;
        if (j >= n) break
        msgs++
        # SH-201 DT1: F0 41 dev 00 00 16 12 <address> <data> <checksum> F7
        if (j - start >= 9 && b[start+1] == 65 && b[start+3] == 0 && b[start+4] == 0 &&
            b[start+5] == 22 && b[start+6] == 18) {
          dt1++; s = 0
          for (k = start + 7; k < j; k++) s += b[k]
          if (s % 128 != 0) bad++
        }
        i = j
      }
      printf "messages=%d dt1=%d bad_checksums=%d bytes=%d\n", msgs, dt1, bad, n
    }'
}

check_tools() {
  local missing=() tool
  for tool in lsusb amidi aplay arecord speaker-test od awk timeout; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
  done
  if ((${#missing[@]} > 0)); then
    echo "Missing tools: ${missing[*]}"
    echo "Install them with: sudo apt install usbutils alsa-utils"
    return 1
  fi
}

usb_device_path() {
  local dev
  for dev in /sys/bus/usb/devices/*; do
    [[ -r $dev/idVendor && -r $dev/idProduct ]] || continue
    if [[ $(<"$dev/idVendor") == "$VID" && $(<"$dev/idProduct") == "$PID" ]]; then
      echo "$dev"
      return 0
    fi
  done
  return 1
}

print_usb_device() {
  local dev=$1
  echo "sysfs path:      $dev"
  echo "Product:         $(read_attr "$dev/manufacturer") $(read_attr "$dev/product")"
  echo "Device class:    $(read_attr "$dev/bDeviceClass")/$(read_attr "$dev/bDeviceSubClass")/$(read_attr "$dev/bDeviceProtocol")"
  echo "Release (bcd):   $(read_attr "$dev/bcdDevice")"
  echo "Speed (Mbit/s):  $(read_attr "$dev/speed")"
  echo "Configurations:  $(read_attr "$dev/bNumConfigurations")"
}

list_interfaces() {
  local dev=$1 intf driver
  printf '%-10s %-5s %-16s %-10s %s\n' Interface Alt Class/Sub/Proto Endpoints Driver
  for intf in "$dev/$(basename "$dev")":*; do
    [[ -d $intf ]] || continue
    driver="(none)"
    if [[ -L $intf/driver ]]; then driver=$(basename "$(readlink "$intf/driver")"); fi
    printf '%-10s %-5s %-16s %-10s %s\n' \
      "$(read_attr "$intf/bInterfaceNumber")" "$(read_attr "$intf/bAlternateSetting")" \
      "$(read_attr "$intf/bInterfaceClass")/$(read_attr "$intf/bInterfaceSubClass")/$(read_attr "$intf/bInterfaceProtocol")" \
      "$(read_attr "$intf/bNumEndpoints")" "$driver"
  done
}

# Finds the ALSA card number through sysfs, because /proc/asound is not
# available on every kernel (the WSL 2 kernel has no ALSA procfs).
find_alsa_card() {
  local card dev
  for card in /sys/class/sound/card*; do
    [[ -e $card/device ]] || continue
    # The card's device is a USB interface; its parent is the USB device.
    dev=$(readlink -f "$card/device")
    if [[ $(read_attr "$dev/../idVendor") == "$VID" && $(read_attr "$dev/../idProduct") == "$PID" ]]; then
      echo "${card##*card}"
      return 0
    fi
  done
  return 1
}

# --- Talking to the synth (read-only) -----------------------------------------

device_id=$((0x10)) # documented default; replaced by the Identity Reply

# Sends one read-only message and stores whatever comes back.
# Usage: request HEX OUTFILE IDLE_SECONDS
request() {
  local hex=$1 file=$2 idle=$3
  if ! is_read_only_message "$hex"; then
    echo "Refusing to send '$hex': only Identity Requests and RQ1 are allowed." >&2
    exit 3
  fi
  timeout $((idle + 10)) amidi -p "$port" -S "$hex" -r "$file" -t "$idle" >/dev/null 2>&1 || true
}

identity_request() {
  local file="$out/identity-reply.syx" hex
  local reply_re='F0 7E ([0-7][0-9A-F]) 06 02 41'
  request "F0 7E 7F 06 01 F7" "$file" 2
  hex=$(hex_bytes "$file")
  echo "Identity reply: ${hex:-(none)}"
  if [[ $hex =~ $reply_re ]]; then
    device_id=$((16#${BASH_REMATCH[1]}))
    printf 'Device ID: %02X\n' "$device_id"
  else
    printf 'No identity reply; using the documented device ID %02X (HW-UNVERIFIED).\n' "$device_id"
  fi
}

backup_user_patches() {
  local n file t0 t1
  mkdir -p "$out/backup"
  echo "Reading the 32 user patches with RQ1 (read-only). This takes about a minute."
  for n in $(seq 0 31); do
    file=$(printf '%s/backup/user-%02d.syx' "$out" $((n + 1)))
    t0=$(date +%s.%N)
    request "$(rq1 "$device_id" 0x20 "$n" 0 0 0 0 0x15 0x42)" "$file" 1
    t1=$(date +%s.%N)
    printf 'user %02d: %s, %s s including the 1 s idle timeout\n' $((n + 1)) \
      "$(syx_stats "$file")" "$(awk -v a="$t0" -v b="$t1" 'BEGIN { printf "%.2f", b - a }')"
  done
  cat "$out"/backup/user-*.syx >"$out/backup/all-user-patches.syx"
  echo "All user patches: $(syx_stats "$out/backup/all-user-patches.syx")"
  echo "The backup stays on this computer: captures/ is ignored by git."
}

panel_capture() {
  local secs=$1
  echo "For the next $secs seconds: turn a few knobs, move a slider and press some buttons on the SH-201."
  timeout "$secs" amidi -p "$port" -d >"$out/panel-capture.txt" 2>&1 || true
  echo "Captured $(grep -c . "$out/panel-capture.txt" || true) lines in panel-capture.txt."
}

audio_test() {
  local card=$1 heard=""
  if [[ ! -t 0 ]]; then
    echo "Audio test skipped: it needs an interactive terminal."
    return 0
  fi
  echo "Turn the SH-201's volume DOWN first: the test tone can be loud in headphones."
  read -r -p "Press Enter to play a 440 Hz test tone through the SH-201 (left, then right)... " _ || true
  timeout 15 speaker-test -D "plughw:$card,0" -c 2 -t sine -f 440 -l 1 >"$out/speaker-test.txt" 2>&1 || true
  read -r -p "Did you hear the tone on the left and on the right? [y/n] " heard || true
  echo "Heard the test tone: ${heard:-no answer}"
  read -r -p "Press Enter, then play a few notes on the SH-201 for 5 seconds... " _ || true
  timeout 10 arecord -D "plughw:$card,0" -f cd -d 5 "$out/recording.wav" >"$out/arecord.txt" 2>&1 || true
  echo "Recording saved as recording.wav. Listen on this computer with: aplay $out/recording.wav"
}

# --- Main -------------------------------------------------------------------------

main() {
  section "System"
  echo "Date:        $(date -Is)"
  echo "Kernel:      $(uname -r)"
  echo "OS:          $(grep -m1 '^PRETTY_NAME=' /etc/os-release | cut -d= -f2 | tr -d '"')"
  if grep -qi microsoft /proc/sys/kernel/osrelease 2>/dev/null; then
    echo "Environment: WSL 2"
  else
    echo "Environment: native Linux"
  fi
  if ((EUID != 0)); then
    echo "Note: not running as root, so lsusb -v and dmesg may be incomplete. Re-run with sudo for full output."
  fi
  check_tools || return 1

  if $load_module; then
    if ((EUID == 0)); then
      modprobe snd-usb-audio && echo "Loaded snd-usb-audio." && sleep 2
    else
      echo "--load-module needs root; skipped."
    fi
  fi

  section "USB device $VID:$PID"
  local dev
  if ! dev=$(usb_device_path); then
    echo "SH-201 not found. Check the cable and power. In WSL, attach it first with usbipd (see docs/hardware-session-1.md)."
    return 0
  fi
  print_usb_device "$dev"
  lsusb -v -d "$VID:$PID" >"$out/lsusb-v.txt" 2>&1 || true
  echo "Full descriptor dump: lsusb-v.txt"

  section "Interfaces and bound drivers"
  list_interfaces "$dev"

  section "Kernel log (USB and sound)"
  if dmesg >/dev/null 2>&1; then
    dmesg | grep -iE 'usb|snd|sh-201' | tail -n 40 || true
  else
    echo "(dmesg is not readable; run with sudo)"
  fi

  section "ALSA"
  cat /proc/asound/cards 2>/dev/null || echo "(/proc/asound is not available on this kernel)"
  echo "--- amidi -l"
  amidi -l 2>&1 || true
  echo "--- aplay -l"
  aplay -l 2>&1 || true
  echo "--- arecord -l"
  arecord -l 2>&1 || true

  local card="" stream
  if card=$(find_alsa_card); then
    echo "The SH-201 is ALSA card $card."
    for stream in /proc/asound/card"$card"/stream*; do
      [[ -r $stream ]] || continue
      echo "--- $stream"
      cat "$stream"
    done
    if [[ -z $port && -e /dev/snd/midiC${card}D0 ]]; then port="hw:$card,0,0"; fi
  else
    card=""
    echo "No ALSA card for the SH-201: snd-usb-audio did not bind (in WSL, try --load-module as root)."
  fi

  if [[ -n $port ]]; then
    section "MIDI on $port (read-only)"
    if $identity; then identity_request; fi
    if $backup; then backup_user_patches; fi
    if ((panel_secs > 0)); then panel_capture "$panel_secs"; fi
  else
    echo "No MIDI port found; MIDI tests skipped."
  fi

  if $audio_test; then
    section "Audio test"
    if [[ -n $card ]]; then audio_test "$card"; else echo "No ALSA card; audio test skipped."; fi
  fi
}

if $self_test; then
  run_self_test
  exit $?
fi

out="$out_base/$(date +%Y%m%d-%H%M%S)-linux"
mkdir -p "$out"
status=0
main 2>&1 | tee "$out/report.txt" || status=$?
if [[ -n ${SUDO_USER:-} ]]; then chown -R "$SUDO_USER": "$out"; fi
echo "Capture saved in $out"
exit "$status"
