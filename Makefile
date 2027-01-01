.PHONY: db api web test test-backend test-e2e build lint fmt openapi-lint docker backup backup-list restore-verify check

db:            ## Start dev Postgres (127.0.0.1:5434)
	docker compose up -d

api:           ## Run the API on :8090 (reads backend/.env)
	cd backend && cargo run

web:           ## Run the Vite dev server on :5173 (proxies /api -> :8090)
	cd frontend && npm run dev

test: test-backend  ## Backend tests + frontend build
	cd frontend && npm run build

test-backend:  ## Unit + integration tests (needs `make db`)
	cd backend && cargo test

test-e2e:      ## Playwright E2E against an isolated qarzdaftar_e2e DB (needs `make db`)
	cd frontend && npm run build && npx playwright test

fmt:           ## Format Rust code
	cd backend && cargo fmt

lint:          ## rustfmt check + clippy -D warnings + oxlint + e2e typecheck
	cd backend && cargo fmt --check
	cd backend && cargo clippy --all-targets -- -D warnings
	cd frontend && npm run lint && npm run typecheck:e2e

openapi-lint:  ## Validate docs/openapi.yaml and check it matches the backend routes
	npx --yes @redocly/cli@2.19.1 lint --config docs/redocly.yaml docs/openapi.yaml
	python3 -I scripts/openapi_routes_check.py

build:
	cd frontend && npm run build
	cd backend && cargo build --release

docker:        ## Build the production image
	docker build -t qarzdaftar .

backup:        ## pg_dump backup (see docs/BACKUP_RESTORE.md for configuration)
	scripts/backup.sh

backup-list:   ## List backups with checksum status
	scripts/backup.sh --list

restore-verify: ## Restore newest backup into $$RESTORE_DATABASE_URL (*_restore_verify) and verify it
	scripts/restore_verify.sh $(DUMP)

check: lint openapi-lint test-backend test-e2e  ## Everything CI runs except the Docker build
