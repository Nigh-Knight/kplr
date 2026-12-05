#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# != 2 || $1 != --approved-project || -z $2 ]]; then
  echo 'Deployment changes a Cloudflare account. After explicit approval and project selection:' >&2
  echo '  bash scripts/deploy-pages.sh --approved-project YOUR_PROJECT_NAME' >&2
  echo 'This script does not create projects or buy a domain.' >&2
  exit 2
fi
project=$2
[[ $project =~ ^[a-z0-9][a-z0-9-]*$ ]] || { echo 'Invalid project name' >&2; exit 2; }
wrangler --version
bash scripts/build-web.sh
python3 scripts/check-bundle.py
wrangler pages deploy dist --project-name "$project" --branch rebuild
