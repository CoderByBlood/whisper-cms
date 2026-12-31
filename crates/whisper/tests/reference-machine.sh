# What the reference machine does for the tests whose visitors are on another computer: these send it over SSH, after a
# line that sets its arguments. It opens the port of the site to one address only.
set -eu
port=8443
rule() { ufw "$@" from "$address" to any port "$port" proto tcp; }

case "$1" in
address)
  # Where the visitors come from, as this machine sees it.
  echo "${SSH_CONNECTION%% *}"
  ;;
open)
  address=$2
  # Should nobody close it, it is closed after a quarter of an hour.
  systemctl stop reference-close.timer 2>/dev/null || true
  systemd-run --quiet --on-active=15min --unit=reference-close \
    ufw delete allow from "$address" to any port "$port" proto tcp
  rule allow
  ;;
close)
  address=$2
  rule delete allow
  systemctl stop reference-close.timer 2>/dev/null || true
  ;;
site)
  # Serves until its input ends. `/tmp` is memory on some systems, and a site is on a disk.
  exec su - timing -c "cd whisper-cms/crates/whisper
    test=\$(ls -t ../../target/release/build/whisper/*/out/it-* | grep -v '\\.d\$' | head -1)
    FULL_SITE_FOR='$2' FULL_SITE_AT='0.0.0.0:$port' TMPDIR=/var/tmp exec \"\$test\" --exact --ignored --nocapture \
      full_site_reference::the_site_is_served_until_the_visitors_are_done"
  ;;
packets)
  # The heads of all packets of so many seconds, which hold no text of anybody.
  device=$(ip route show default | sed 's/.* dev \([^ ]*\).*/\1/')
  exec timeout --preserve-status "$2" tcpdump -i "$device" -s 90 -B 32768 --time-stamp-precision=nano -w - \
    "tcp port $port"
  ;;
use)
  # What the server and the whole machine use for so many seconds.
  id=$(pgrep -x whisper | head -1)
  memory() {
    awk '/^VmHWM/ { most = $2 } /^VmRSS/ { all = $2 } /^RssAnon/ { own = $2 }
      END { printf "%d MB, %d of them its own; at most %d MB", all / 1024, own / 1024, most / 1024 }' "/proc/$id/status"
  }
  server() { awk '{ print $14 + $15 }' "/proc/$id/stat"; }
  machine() { awk '/^cpu / { print $5 + $6, $9 }' /proc/stat; }
  echo 5 >"/proc/$id/clear_refs"
  echo "memory of whisper before: $(memory)"
  before="$(server) $(machine)"
  sleep "$2"
  echo "$before $(server) $(machine) $2 $(nproc) $(getconf CLK_TCK)" | awk '{
    all = $7 * $8 * $9
    printf "processors: whisper %.0f %%, everything %.0f %%, taken by other machines %.1f %%\n",
      ($4 - $1) * 100 / all, 100 - ($5 - $2) * 100 / all, ($6 - $3) * 100 / all }'
  echo "memory of whisper: $(memory)"
  free -m | awk '/^Mem/ { printf "memory of the whole machine: %d of %d MB\n", $3, $2 }'
  ;;
esac
