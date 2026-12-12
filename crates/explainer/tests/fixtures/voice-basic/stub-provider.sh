#!/bin/sh
# Test stand-in for a voice provider. Reads the JSON request on stdin; for the speech role it
# writes a sine tone (300 ms per word) to "out", and it returns word times for the text.
# Settings it understands: call_log (a file that gets one line per call), no_words (speech
# returns audio only), fail (exit 1). Values are plain strings, so sed is enough here.
req=$(cat)
field() { printf '%s' "$req" | sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p"; }
role=$(field role)
text=$(field text)
out=$(field out)
log=$(field call_log)
[ -n "$log" ] && echo "$role $text" >> "$log"
case "$req" in *'"fail":true'*) echo "stub failure" >&2; exit 1 ;; esac
n=$(printf '%s' "$text" | wc -w | tr -d ' ')
if [ "$role" = speech ]; then
  ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:sample_rate=16000:duration=$(awk "BEGIN{print $n*0.3}")" -ac 1 -c:a pcm_s16le -f wav "$out" || exit 1
  audio=$out
else
  audio=$(printf '%s' "$req" | sed -n 's/.*"audio":"\([^"]*\)".*/\1/p')
fi
words=$(printf '%s' "$text" | awk '{for(i=1;i<=NF;i++){printf "%s{\"word\":\"%s\",\"start_ms\":%d,\"end_ms\":%d}", (i>1?",":""), $i, (i-1)*300, i*300-20}}')
case "$req" in
  *'"no_words":true'*) [ "$role" = speech ] && { printf '{"audio":"%s"}\n' "$audio"; exit 0; } ;;
esac
printf '{"audio":"%s","words":[%s]}\n' "$audio" "$words"
