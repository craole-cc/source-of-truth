#!/bin/sh
#DOC Install Source of Truth on this machine and open the vault setup wizard.
set -eu

repo_url="https://github.com/craole-cc/source-of-truth.git"
dest="${VAULT_HOME:-$HOME/source-of-truth}"
name=""
path=""
source=""
seed=""
url=""
owner=""
namespace=""
repository=""

usage() {
  printf 'usage: install.sh [--name NAME] [--path FOLDER] [--source local|clone|github|gitlab|drive]\n' >&2
  printf '                 [--seed auto|yes|no] [--url URL] [--owner OWNER] [--namespace NS] [--repository REPO]\n' >&2
}

while [ "$#" -gt 0 ]; do
  case "$1" in
  --name)
    name="${2:?--name needs a value}"; shift 2
    ;;
  --path)
    path="${2:?--path needs a value}"; shift 2
    ;;
  --source)
    source="${2:?--source needs a value}"; shift 2
    ;;
  --seed)
    seed="${2:?--seed needs a value}"; shift 2
    ;;
  --url)
    url="${2:?--url needs a value}"; shift 2
    ;;
  --owner)
    owner="${2:?--owner needs a value}"; shift 2
    ;;
  --namespace)
    namespace="${2:?--namespace needs a value}"; shift 2
    ;;
  --repository)
    repository="${2:?--repository needs a value}"; shift 2
    ;;
  -h | --help)
    usage; exit 0
    ;;
  *)
    usage; exit 2
    ;;
  esac
done

# Hand the choices to the in-app wizard; unset choices keep wizard defaults.
[ -n "$name" ] && export VAULT_SETUP_NAME="$name"
[ -n "$source" ] && export VAULT_SETUP_SOURCE="$source"
[ -n "$seed" ] && export VAULT_SETUP_SEED="$seed"
[ -n "$url" ] && export VAULT_SETUP_URL="$url"
[ -n "$owner" ] && export VAULT_SETUP_OWNER="$owner"
[ -n "$namespace" ] && export VAULT_SETUP_NAMESPACE="$namespace"
[ -n "$repository" ] && export VAULT_SETUP_REPOSITORY="$repository"
if [ -n "$path" ]; then
  export VAULT_SETUP_PATH="$path"
elif [ "$source" = "drive" ]; then
  export VAULT_SETUP_PATH="$HOME/Google Drive/My Drive/${name:-notes}"
fi

# Supplied choices mean "set up a vault with these defaults". They are
# offered in the browser wizard only when no terminal is available.
setup_requested=false
if [ -n "$name" ] || [ -n "$path" ] || [ -n "$source" ] || [ -n "$seed" ] || [ -n "$url" ] || [ -n "$owner" ] || [ -n "$namespace" ] || [ -n "$repository" ]; then
  setup_requested=true
fi

if [ -d "$dest/.git" ]; then
  git -C "$dest" pull --quiet --ff-only
else
  git clone --quiet "$repo_url" "$dest"
fi

# Register the sourceoftruth:// scheme handler so the website's
# "Open the local app" button launches this install next time.
applications_dir="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
if [ -d "$applications_dir" ] && [ -f "$dest/app.desktop" ]; then
  cp "$dest/app.desktop" "$applications_dir/sourceoftruth.desktop"
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$applications_dir" >/dev/null 2>&1 || true
  fi
fi

cd "$dest"
export PRJ_ROOT="$dest"

# Terminal setup is interactive too: when a terminal is available
# (including when this script arrived over a pipe, where stdin is the
# script stream rather than the user), run the CLI setup prompts on
# /dev/tty with the supplied choices as defaults before opening the
# app. Without a terminal, the same choices prefill the browser wizard.
if [ "$setup_requested" = true ] && [ -r /dev/tty ] && [ -w /dev/tty ]; then
  if command -v nix >/dev/null 2>&1; then
    nix develop --command cargo run --quiet --locked -p cli -- --setup </dev/tty >/dev/tty 2>/dev/tty
  else
    if command -v direnv >/dev/null 2>&1; then
      direnv allow >/dev/null 2>&1 || true
    fi
    cargo run --quiet --locked -p cli -- --setup </dev/tty >/dev/tty 2>/dev/tty
  fi
fi

if command -v nix >/dev/null 2>&1; then
  if [ -r /dev/tty ]; then
    exec nix develop --command build/web.sh --browser </dev/tty
  fi
  exec nix develop --command build/web.sh --browser
fi
if command -v direnv >/dev/null 2>&1; then
  direnv allow >/dev/null 2>&1 || true
fi
if [ -r /dev/tty ]; then
  exec build/web.sh --browser </dev/tty
fi
exec build/web.sh --browser
