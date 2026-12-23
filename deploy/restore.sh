#!/bin/sh
# Replace the database and uploaded files of the Docker Compose stack with a backup.
# Usage: deploy/restore.sh <backup directory> --yes
set -eu

if [ "$#" -ne 2 ] || [ "$2" != "--yes" ]; then
    echo "Usage: deploy/restore.sh <backup directory> --yes" >&2
    echo "This replaces all current data. Run deploy/backup.sh first if you may need it." >&2
    exit 64
fi

backup=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."

echo "Checking the backup..."
(cd "$backup" && sha256sum -c SHA256SUMS)

docker compose up -d --wait postgres redis
docker compose stop app worker scheduler reverb

echo "Restoring the database..."
# Roles that already exist are reported as errors here and left as they are.
docker compose exec -T postgres sh -c 'psql -q -U "$POSTGRES_USER" -d postgres' < "$backup/roles.sql"
# Restore beside the current database, so a failed restore leaves the current one in place.
docker compose exec -T postgres sh -c '
    dropdb --if-exists --force -U "$POSTGRES_USER" "${POSTGRES_DB}_restore" &&
    createdb -U "$POSTGRES_USER" "${POSTGRES_DB}_restore"'
docker compose exec -T postgres sh -c '
    pg_restore --exit-on-error -U "$POSTGRES_USER" -d "${POSTGRES_DB}_restore"' < "$backup/database.dump"

echo "Restoring uploaded files..."
docker compose run --rm --no-deps -T --user root app sh -c '
    set -e
    rm -rf /app/storage/.restore
    mkdir /app/storage/.restore
    tar -C /app/storage/.restore -xzf -
    find /app/storage -mindepth 1 -maxdepth 1 ! -name .restore -exec rm -rf {} +
    find /app/storage/.restore -mindepth 1 -maxdepth 1 -exec mv {} /app/storage/ \;
    rmdir /app/storage/.restore
    chown -R compasify:compasify /app/storage' < "$backup/storage.tar.gz"

docker compose exec -T postgres sh -c '
    dropdb --if-exists --force -U "$POSTGRES_USER" "$POSTGRES_DB" &&
    psql -q -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d postgres \
        -c "ALTER DATABASE \"${POSTGRES_DB}_restore\" RENAME TO \"$POSTGRES_DB\""'
# Queued jobs, sessions and cached values describe the replaced database.
docker compose exec -T redis redis-cli FLUSHALL

docker compose up -d
echo "Restore finished. Everyone has to sign in again."
echo "APP_KEY must be the key this backup was made with, or saved credentials cannot be read."
