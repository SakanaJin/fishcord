# Database configuration (override via CLI or .env)
-include .env
export

DB_USER ?= fishuser
DB_PASS ?= fish
DB_NAME ?= fishcord
DB_HOST ?= localhost
DB_PORT ?= 5432

DATABASE_URL ?= postgres://$(DB_USER):$(DB_PASS)@$(DB_HOST):$(DB_PORT)/$(DB_NAME)
export DATABASE_URL

.PHONY: db-setup db-teardown db-reset migrate-up entity-gen

## Create the PostgreSQL user and database
db-setup:
	@echo "Creating user '$(DB_USER)' and database '$(DB_NAME)'..."
	@sudo -u postgres psql -tc "SELECT 1 FROM pg_roles WHERE rolname = '$(DB_USER)'" | grep -q 1 || \
		sudo -u postgres psql -c "CREATE USER $(DB_USER) WITH PASSWORD '$(DB_PASS)';"
	@sudo -u postgres psql -tc "SELECT 1 FROM pg_database WHERE datname = '$(DB_NAME)'" | grep -q 1 || \
		sudo -u postgres psql -c "CREATE DATABASE $(DB_NAME) OWNER $(DB_USER);"
	@echo "Database setup complete."

## Drop the database (forcing active connections closed) and remove the user
db-teardown:
	@echo "Dropping database '$(DB_NAME)' and user '$(DB_USER)'..."
	@sudo -u postgres psql -c "DROP DATABASE IF EXISTS $(DB_NAME) WITH (FORCE);"
	@sudo -u postgres psql -c "DROP USER IF EXISTS $(DB_USER);"
	@echo "Database teardown complete."

## Wipe the database, recreate it, and run SeaORM migrations
db-reset: db-teardown db-setup migrate-up entity-gen
	@echo "Database reset complete."

## Run SeaORM migrations
migrate-up:
	sea-orm-cli migrate up

## Regenerate SeaORM entities
entity-gen:
	sea-orm-cli generate entity -o src/entities --experimental-preserve-user-modifications

runb:
	cargo run --bin fishcord-backend

gen:
	@echo cargo run --bin fishy -- gen -e example@example.com