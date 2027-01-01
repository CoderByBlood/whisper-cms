#!/bin/sh
# The only things that the reference tests need the rights of an administrator for, on the reference machine: to open the
# port of the site to one address, to close it, and to see the heads of the packets that go through it. An administrator
# puts this file there as `/usr/local/sbin/reference-port`, owned by root, and lets the user of the tests run it with
# `sudo` (docs/contributing/engineering-standards.md). So a change here has no effect there until an administrator copies it.
set -eu
PATH=/usr/sbin:/usr/bin:/sbin:/bin
port=8443
timer=reference-close

opened=/run/reference-port

# Closes the port to whom it is open, if to anyone.
shut() {
  if [ -f "$opened" ]; then
    ufw delete allow from "$(cat "$opened")" to any port "$port" proto tcp
    rm "$opened"
  fi
}

case "${1-}" in
open)
  # Four numbers, so that nothing else reaches the firewall, and none that stands for many computers.
  case "${2-}" in
  '' | 0* | *[!0-9.]* | *.*.*.*.* | *..* | *.) address= ;;
  *.*.*.*) address=$2 ;;
  *) address= ;;
  esac
  if [ -z "$address" ]; then
    echo "not one address" >&2
    exit 2
  fi
  # To one address at a time. Should nobody close it, it is closed after a quarter of an hour.
  shut
  systemctl stop "$timer.timer" 2>/dev/null || true
  systemd-run --quiet --on-active=15min --unit="$timer" /usr/local/sbin/reference-port close
  printf '%s' "$address" >"$opened"
  ufw allow from "$address" to any port "$port" proto tcp
  ;;
close)
  shut
  systemctl stop "$timer.timer" 2>/dev/null || true
  ;;
packets)
  # The heads of all packets until the input ends, which hold no text of anybody. They are sent only then, so that
  # sending them takes nothing from the server.
  device=$(ip route show default | sed 's/.* dev \([^ ]*\).*/\1/')
  file=$(mktemp -p /dev/shm)
  told=$(mktemp -p /dev/shm)
  trap 'rm -f "$file" "$told"' EXIT
  tcpdump -i "$device" -s 90 -B 32768 --time-stamp-precision=nano -w - "tcp port $port" >"$file" 2>"$told" &
  while ! grep -q "listening on" "$told"; do
    kill -0 $!
    sleep 0.02
  done
  echo seeing
  cat >/dev/null
  # `tcpdump` is told of packets a second or more after they came, and forgets those that it was not told of yet.
  sleep 3
  kill -INT $!
  wait $! || true
  # A packet that was missed would make a wrong time.
  grep -q "^0 packets dropped by kernel" "$told"
  cat "$file"
  ;;
*)
  echo "open ADDRESS, close, or packets" >&2
  exit 2
  ;;
esac
