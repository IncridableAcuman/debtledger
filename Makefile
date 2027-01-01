.PHONY: db api web test test-backend build lint docker

db:            ## Start dev Postgres (127.0.0.1:5434)
	docker compose up -d

api:           ## Run the API on :8090 (reads backend/.env)
	cd backend && cargo run

web:           ## Run the Vite dev server on :5173 (proxies /api -> :8090)
	cd frontend && npm run dev

test: test-backend  ## Run all tests
	cd frontend && npm run build

test-backend:  ## Unit + integration tests (needs `make db`)
	cd backend && cargo test

lint:
	cd backend && cargo clippy --all-targets -- -D warnings
	cd frontend && npm run lint

build:
	cd frontend && npm run build
	cd backend && cargo build --release

docker:        ## Build the production image
	docker build -t qarzdaftar .
