#!/bin/sh
# A scripted stand-in for Stockfish used by tests/stockfish.rs. It speaks just enough UCI:
#   fake_uci.sh <recording> <mode> <log> <delay>
# <recording>  a file of engine output (crates/coach-core/tests/fixtures/uci/*.txt) printed on `go`
# <mode>       ok | hang | die | die_once:<marker file>  (die_once exits on the first `go` ever)
# <log>        a file that gets this process's id appended when it starts, or -;
#              every line received is appended to <log>.in
# <delay>      seconds to sleep before answering `go`, or -
# <recording> may instead be `map:<file>`: lines of `<fen><TAB><engine line>;<engine line>...`; `go`
#              then answers with the lines of the position it was last given (no <mode> effects)
rec="$1"; mode="$2"; log="$3"; delay="$4"
[ "$log" != "-" ] && echo "$$" >> "$log"
while IFS= read -r line; do
  [ "$log" != "-" ] && echo "$line" >> "$log.in"
  case "$line" in
    uci) echo "id name FakeUci"; echo "uciok" ;;
    "position fen "*) fen="${line#position fen }" ;;
    isready) echo "readyok" ;;
    go*)
      case "$mode" in
        hang) exec sleep 30 ;;
        die) exit 1 ;;
        die_once:*)
          marker="${mode#die_once:}"
          if [ ! -e "$marker" ]; then : > "$marker"; exit 1; fi ;;
      esac
      [ "$delay" != "-" ] && sleep "$delay"
      case "$rec" in
        map:*) grep -F "$fen	" "${rec#map:}" | head -1 | cut -f2- | tr ';' '\n' ;;
        *) cat "$rec" ;;
      esac ;;
    quit) exit 0 ;;
  esac
done
