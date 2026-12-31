# What the reference machine does for the tests whose visitors are on another computer: these send it over SSH, after a
# line that sets its arguments. It runs as an ordinary user, with whom `whisper` runs too. Only `reference-port.sh` has
# more rights.
set -eu
exec 3<&0
port=8443
folder=/var/tmp/reference-site

case "$1" in
address)
  # Where the visitors come from, as this machine sees it.
  echo "${SSH_CONNECTION%% *}"
  ;;
open | close | packets)
  exec sudo -n /usr/local/sbin/reference-port "$@"
  ;;
run)
  # Runs the test $2, which is ignored elsewhere, until its input ends. $3 is the visitors' computer, if it matters.
  # `/tmp` is memory on some systems, and a site is on a disk.
  cd "$HOME/whisper-cms/crates/whisper"
  # Some tests build extensions, and a login over SSH does not know where `cargo` is.
  export PATH="$HOME/.cargo/bin:$PATH"
  test=$(ls -t ../../target/release/build/whisper/*/out/it-* | grep -v '\.d$' | head -1)
  FULL_SITE_FOR=${3-} FULL_SITE_AT="0.0.0.0:$port" TMPDIR=/var/tmp exec "$test" --exact --ignored --nocapture "$2"
  ;;
clear)
  rm -rf "$folder"
  mkdir "$folder"
  ;;
keep)
  # A server that was just ended may still be ending.
  while pgrep -x whisper >/dev/null; do sleep 0.05; done
  ;;
serve)
  # `whisper` with all arguments but three, for the site that was copied to the folder, until the input ends: with the
  # key $2, and the settings $4, in which the site is at $3.
  WHISPER_SECRETS_KEY=$2
  from=$3
  settings=$4
  shift 4
  while pgrep -x whisper >/dev/null; do sleep 0.05; done
  printf '%s' "$settings" >"$folder/settings.toml"
  for file in settings.toml hostile-gitconfig site/repository/.git/config site/repository/config; do
    if [ -f "$folder/$file" ]; then sed -i "s|$from|$folder|g" "$folder/$file"; fi
  done
  cd "$folder"
  env -i PATH="$PATH" HOME="$folder/home" NO_COLOR=1 \
    GIT_CONFIG_GLOBAL="$folder/hostile-gitconfig" WHISPER_SECRETS_KEY="$WHISPER_SECRETS_KEY" \
    "$HOME"/whisper-cms/target/release/whisper "$@" </dev/null &
  server=$!
  # It may also end by itself, and then says why.
  { cat; kill -KILL "$server"; } <&3 >/dev/null 2>&1 &
  wait "$server" || true
  ;;
branch)
  for repository in "$folder/origin" "$folder/site/repository"; do
    git -C "$repository" update-ref refs/heads/main "$2"
  done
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
