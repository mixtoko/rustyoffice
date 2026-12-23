#!/bin/sh
# Writes docs/guide.md and docs/guide.es.md from the guide of the program
# (crates/app/i18n/guide/), with the names of the menus as the interface has them. The test
# that does it is the one that fails when they are behind.
set -e
cd "$(dirname "$0")/.."
RUSTYOFFICE_WRITE_GUIDE=1 cargo test -p app "$@" ui::guide::tests::documentation_is_up_to_date
