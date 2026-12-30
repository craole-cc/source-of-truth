#!/bin/sh
#DOC Update the checkout, stop the local app, then pull and restart the published stack.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"

case ${1:-} in
--help | -h)
  printf '%s\n' 'Usage: .deploy'
  printf '%s\n' 'Update the checkout (fast-forward only, clean tree required), stop any local app instance holding the public port, then pull the published app image, restart the Compose stack, and wait until the public server answers. Nothing is stopped unless the update succeeds.'
  exit 0
  ;;
'')
  ;;
*)
  printf '%s\n' 'Usage: .deploy' >&2
  exit 2
  ;;
esac

command -v docker >/dev/null 2>&1 || {
  printf '%s\n' 'deploy: docker is not on PATH' >&2
  exit 1
}
command -v git >/dev/null 2>&1 || {
  printf '%s\n' 'deploy: git is not on PATH; nothing was stopped' >&2
  exit 1
}

cd "${PRJ_ROOT}"
public_port=${APP_PUBLIC_PORT:-4261}
health_url="http://127.0.0.1:${public_port}/"

# Safety gates run before anything is stopped: a checkout that cannot
# be updated cleanly leaves the running stack and local app untouched.
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || {
  printf '%s\n' 'deploy: the checkout is not a git work tree; nothing was stopped' >&2
  exit 1
}
uncommitted=$(git status --porcelain --untracked-files=no)
if [ -n "${uncommitted}" ]; then
  printf '%s\n' 'deploy: the checkout has uncommitted changes; commit or stash them first. Nothing was stopped.' >&2
  printf '%s\n' "${uncommitted}" >&2
  exit 1
fi

printf '%s\n' 'Updating the checkout...'
before=$(git rev-parse --short HEAD)
git pull --ff-only || {
  printf '%s\n' 'deploy: the checkout could not be fast-forwarded; nothing was stopped' >&2
  exit 1
}
after=$(git rev-parse --short HEAD)
if [ "${before}" = "${after}" ]; then
  printf 'Checkout already up to date (%s).\n' "${after}"
else
  printf 'Updated checkout: %s -> %s.\n' "${before}" "${after}"
fi

printf '%s\n' 'Stopping any local app instance...'
scripts_dir=${PRJ_SCRIPTS:-${PRJ_ROOT}/build}
"${scripts_dir}/web.sh" --stop || {
  printf '%s\n' 'deploy: the local app could not be stopped; the Compose stack was left untouched' >&2
  exit 1
}

printf '%s\n' 'Pulling the published app image...'
docker compose pull

printf '%s\n' 'Stopping the Compose stack...'
docker compose down --remove-orphans

printf '%s\n' "Waiting for port ${public_port} to free..."
attempts=0
while curl -s -o /dev/null --max-time 2 "${health_url}"; do
  attempts=$((attempts + 1))
  if [ "${attempts}" -ge 30 ]; then
    printf '%s\n' "deploy: port ${public_port} is still in use." \
      'Stop whatever is listening (the local app was already asked to stop), then re-run .deploy.' \
      'Current listener on the port:' >&2
    ss -tlnp "( sport = :${public_port} )" >&2 2>/dev/null || true
    exit 1
  fi
  sleep 1
done

printf '%s\n' 'Starting the Compose stack...'
docker compose up -d

printf '%s\n' "Waiting for ${health_url} to answer..."
attempts=0
until curl -fsS -o /dev/null --max-time 5 "${health_url}"; do
  attempts=$((attempts + 1))
  if [ "${attempts}" -ge 36 ]; then
    printf '%s\n' "deploy: ${health_url} did not answer after 180s; inspect with: docker compose logs --tail=50 app" >&2
    exit 1
  fi
  sleep 5
done

docker compose ps
printf '%s\n' "Deployed: ${health_url}"
