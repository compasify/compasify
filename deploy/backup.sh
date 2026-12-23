#!/bin/sh
# Back up the database and uploaded files of the Docker Compose stack.
# Usage: deploy/backup.sh [directory]   (default: ../compasify-backups next to this repository)
set -eu
umask 077

cd "$(dirname "$0")/.."
target_root=${1:-../compasify-backups}
name=compasify-$(date +%Y%m%d-%H%M%S)
partial=$target_root/.$name.partial
final=$target_root/$name

mkdir -p "$partial"
trap 'rm -rf "$partial"' EXIT
trap 'exit 1' HUP INT TERM

echo "Dumping the database..."
docker compose exec -T postgres sh -c 'pg_dump -Fc -U "$POSTGRES_USER" -d "$POSTGRES_DB"' > "$partial/database.dump"
# Installed apps can own database roles, which pg_dump leaves out.
docker compose exec -T postgres sh -c 'pg_dumpall --roles-only --no-role-passwords -U "$POSTGRES_USER"' > "$partial/roles.sql"

# After the database, so every file the dump refers to is already on disk.
echo "Archiving uploaded files..."
docker compose run --rm --no-deps -T app tar -C /app/storage -czf - . > "$partial/storage.tar.gz"
gzip -t "$partial/storage.tar.gz"

(cd "$partial" && sha256sum database.dump roles.sql storage.tar.gz > SHA256SUMS)
mv "$partial" "$final"

echo "Backup written to $final"
echo
echo "Keep a copy of APP_KEY somewhere else, such as your password manager. It is not in this"
echo "backup, and without it the saved SMTP, LDAP, OIDC and integration credentials cannot be read."
