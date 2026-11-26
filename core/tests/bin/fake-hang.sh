#!/bin/sh
# Streams some text, then never finishes.
printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"text","text":"In short: you are in a Venus period"}]}}'
sleep 60
