#!/bin/sh
# Answers, then leaves a child holding stdout open and exits.
sleep 61 &
printf '%s\n' '{"type":"result","subtype":"success","is_error":false,"result":"Venus, then Saturn.","usage":{}}'
