# QarzDaftar — project instructions

Digital debt ledger ("qarz daftari") SaaS for Uzbek shops. UI copy is Uzbek (Latin). Read `README.md`,
`docs/DECISIONS.md`, `docs/ROADMAP.md` first.

## Stack
Backend `backend/`: Rust, Axum 0.8, Tokio, SQLx 0.8 (runtime queries, no compile-time DB), migrations in
`backend/migrations` (embedded, applied on startup — every schema change is a NEW migration file).
Frontend `frontend/`: React 19 + TS, Vite, Tailwind v4 (tokens in `src/index.css`), TanStack Query, React Router.
All HTTP via `src/lib/api.ts`; offline queue in `src/lib/offline.ts`.

## Non-negotiable rules
1. Ledger writes go ONLY through `backend/src/ledger.rs` (one DB tx, customer row `FOR UPDATE`, audit record).
2. Ledger rows are immutable (DB trigger). Corrections = reversal rows. Never UPDATE/DELETE amounts.
3. Every tenant query filters by `shop_id` from the JWT — never trust a shop id from the client.
4. Money = integer so'm (`i64`/BIGINT), never floats. Quantities = NUMERIC(12,3); line totals computed server-side.
5. Owner-only: reports, staff, audit, reversal, archive, share token. Sellers see only their own journal.
6. Public statement never exposes notes or staff names.
7. Every state change writes an `audit_logs` row.

## Commands
`make db` (Postgres 127.0.0.1:5434) · `make api` (:8090) · `make web` (:5173) · `make test-backend` · `make lint`.
Rust toolchain: `source ~/.cargo/env`. Commit and push incrementally:
`git push git@github.com:IncridableAcuman/debtledger.git main`.
