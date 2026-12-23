#!/usr/bin/env bash
# Compiles the binding into bindings/java/build and checks it, without a window: 0 when all is right.
exec bash "$(dirname "$0")/run.sh" Check
