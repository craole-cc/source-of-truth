#!/bin/sh
#DOC Pull the published image and recreate the Compose stack (stop, wait for the port, start, health-check).
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"

case ${1:-} in
--help | -h)
  printf '%s\n' 'Usage: .deploy'
  printf '%s\n' 'Pull the published app image, stop the Compose stack, wait for the public port to free, start it again, and wait until the public server answers.'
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

cd "${PRJ_ROOT}"
public_port=${APP_PUBLIC_PORT:-4261}
health_url="http://127.0.0.1:${public_port}/"

printf '%s\n' 'Pulling the published app image...'
docker compose pull

printf '%s\n' 'Stopping the Compose stack...'
docker compose down --remove-orphans

printf '%s\n' "Waiting for port ${public_port} to free..."
attempts=0
while curl -s -o /dev/null --max-time 2 "${health_url}"; do
  attempts=$((attempts + 1))
  if [ "${attempts}" -ge 30 ]; then
    printf '%s\n' "deploy: port ${public_port} is still in use after stopping the stack." \
      'If a local .serve or .dev instance is running, stop it first; the Compose public port needs it free.' \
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
