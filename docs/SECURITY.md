# Security review (M9-6, 2027-01-01)

Code-level review of the backend, frontend and deployment config. Passing tests are not a claim that
the application is secure: this documents what was checked, what was found and what remains.

Severity: **High** (exploitable, real impact) · **Medium** · **Low** · **Info** (verified OK / accepted).
Status: **Fixed** (with the verifying test) · **Accepted** (documented trade-off) · **Open**.

## Findings

| # | Sev. | Area | Location | Finding | Impact | Fix | Status / verification |
|---|---|---|---|---|---|---|---|
| S1 | High | AuthZ | `backend/src/auth.rs` (`AuthUser` extractor) | Access JWT was trusted until expiry; nothing re-checked the DB. | A deactivated seller, or the members of a suspended shop, kept full API access for up to 15 minutes. | Every authenticated request re-checks user active, membership, role and shop status (one PK lookup); mismatch → 401. | Fixed · `tests/security.rs::deactivated_seller_is_locked_out_immediately`, `suspended_shop_tokens_stop_working`; E2E #14 |
| S2 | Medium | Auth | `backend/src/routes/auth.rs` (`refresh`) | Rotation revoked the old refresh token, but reuse of a rotated token was not detected. | A stolen refresh token stays usable after the victim's next rotation; the thief keeps a parallel session. | `replaced_at` column (migration 0003); presenting a rotated token after a 30 s grace period revokes **all** sessions of the user and writes `auth.refresh_token_reuse` to the audit log. Grace period avoids false alarms from simultaneous refreshes. | Fixed · `refresh_token_reuse_revokes_all_sessions`, existing `refresh_token_rotation` |
| S3 | Medium | Auth / abuse | `routes/auth.rs`, `routes/public.rs`, `ratelimit.rs` | Login was limited per phone only; registration and the public statement had no limit. | Password spraying across many phones, mass registrations, unthrottled statement-token guessing (192-bit tokens make guessing infeasible, but it still costs DB work). | Per-IP fixed-window limits: login+register 30 / 15 min, public statement 120 / min (configurable). Client IP = TCP peer, or right-most `X-Forwarded-For` only when `TRUST_PROXY=true` (set for Caddy). Limited requests → **429 `too_many_requests`** (login-per-phone lock also changed 400 → 429). | Fixed · `public_statement_and_auth_are_rate_limited_per_ip`, `login_is_limited_per_phone_with_429`, unit tests in `ratelimit.rs` |
| S4 | Medium | Auth | `routes/shop.rs` (`change_password`) | Password change kept all existing sessions. | Changing the password after a device is lost/stolen did not lock that device out. Current-password check was not rate limited. | Revoke all refresh tokens of the user; UI logs out and asks to log in with the new password. Current-password attempts limited (10 / 15 min). | Fixed · `password_change_revokes_sessions` |
| S5 | Medium | Financial integrity | `backend/src/ledger.rs` | Idempotency key was checked **before** taking the customer row lock. | Two concurrent replays of one offline operation (e.g. two tabs syncing) → the second got 409; the UI showed it as "rejected" although it was recorded, inviting a duplicate manual entry. | Lock the customer row first, then look up `client_id` (replays serialize on the lock). | Fixed · `concurrent_replays_of_one_client_id_return_the_same_row` (failed before the fix) |
| S6 | Medium | Offline integrity | `frontend/src/lib/offline.ts` | (a) Any non-network error during sync — including 401 (session expired), 429 and 5xx — permanently marked the queued operation as rejected. (b) Each tab kept its own copy of the queue and wrote it back whole, so two tabs could overwrite each other's queued operations. (c) Operations queued by one user could be replayed under another user's session on a shared device. | Silent loss of offline-recorded debts/payments. | Only definitive 4xx rejections mark an operation as rejected; every change re-reads localStorage and tabs sync via the `storage` event; operations carry `user_id` and only that user's session sends them. Refresh is serialized across tabs with the Web Locks API. | Fixed · E2E #21 (fails with the old logic), #18–#20 |
| S7 | Low | Ledger immutability | `migrations/0001_init.sql` trigger | The trigger guarded amount/kind/owner/time but not `note`, `payment_method`, `due_date`, `reverses_id`, `client_id`, `created_by`; product lines (`transaction_items`) were not protected. | A DB-level actor (or a future code bug) could rewrite ledger metadata without detection. | Migration 0003: trigger compares every column (only `reversed` FALSE→TRUE allowed); new trigger blocks UPDATE/DELETE on `transaction_items`. | Fixed · `ledger_rows_and_items_cannot_be_rewritten`; restore verification re-checks the trigger |
| S8 | Low | Headers | `backend/src/lib.rs` | No Content-Security-Policy / Permissions-Policy; API responses cacheable. | Weaker XSS containment (tokens, offline queue in memory/localStorage); financial JSON could be stored by caches. | CSP (`default-src 'self'`, no inline scripts, `frame-ancestors 'none'`), Permissions-Policy, `Cache-Control: no-store` on `/api`. HSTS is set by Caddy. | Fixed · `security_headers_are_set`; E2E suite runs under the CSP |
| S9 | Low | Accessibility | `frontend/src/pages/NewPayment.tsx` | Payment-method buttons were inside a `<label>`; the first button's accessible name was the whole group text. | Screen readers announced the wrong method. | `role="group"` with a heading, `aria-pressed` on the buttons. | Fixed · E2E #8 |

## Verified, no change needed

| Area | Check | Result |
|---|---|---|
| Passwords | Argon2id (argon2 crate defaults: m=19 MiB, t=2, p=1 — OWASP minimum), random salt, constant-ish time for unknown phones (dummy verify) | OK |
| JWT | HS256 only (`Validation::default`), `exp` validated, secret from env (min 16 chars; production example uses `openssl rand -base64 48`) | OK |
| Refresh cookie | `HttpOnly`, `SameSite=Strict`, `Path=/api/auth`, `Secure` in production (Dockerfile + compose), stored as SHA-256 hash, 30-day expiry | OK |
| CSRF | API authenticates with a bearer header (not sent cross-site automatically); the only cookie is `SameSite=Strict` and scoped to `/api/auth`; CORS allows only configured origins (none in production, same origin) | OK |
| Tenant isolation / IDOR | Every tenant query filters by `shop_id` from the token; objects of other shops return 404 (`tests/api.rs::shops_are_isolated`) | OK |
| Roles | Owner-only endpoints use `require_owner` (reports, staff, audit, reversal, archive, share token); sellers' journal and dashboard are forced to their own rows (`seller_permissions`, E2E #15–#16) | OK |
| Super admin | Created from env only; `/admin/*` requires the flag; suspending a shop revokes its sessions | OK |
| Ledger | One DB transaction per write, customer row `FOR UPDATE`, payment ≤ balance (20 parallel payments test), reversal once only and never of a reversal, amounts ≤ 10 bn so'm, integer money | OK |
| Public statement | 192-bit random token, revocable (rotation invalidates old link and Telegram deep link), 404 for suspended shops, no notes / staff names / ids / phone of the customer (E2E #17) | OK. No expiry by design (D2) |
| CSV export | `;`-separated, quoted, formula-injection prefixes neutralised (E2E #13) | OK |
| Errors | Internal errors logged server-side, generic message to clients | OK |
| Docker | Multi-stage build, runtime as non-root uid 10001, DB not published in production, secrets only via `deploy/.env.prod` (git-ignored) | OK |
| Logs | Request URIs (which contain statement tokens) are only traced at DEBUG; default filter is INFO; Caddy access log not enabled | OK |

## Accepted / open

| # | Sev. | Item | Reason / recommendation |
|---|---|---|---|
| A1 | Low | Registration reveals whether a phone is registered (409). | Inherent to self-service signup; now rate limited per IP. |
| A2 | Low | Rate limits are in-memory (per process). | Correct for the single-instance deployment (see D12). Use a shared store (Redis) before running several replicas. |
| A3 | Low | Offline queue and cached customer list live in `localStorage` (readable by any script on the origin). | Required for offline mode (D4). Mitigated by CSP (no inline/third-party scripts). Customer cache is cleared on logout. |
| A4 | Info | Statement tokens do not expire. | Product decision D2 (customer keeps one link); the owner can revoke it at any time. |
| A5 | Info | ~~No application-level request timeout.~~ | Fixed: `tower_http::timeout` answers 408 after 60 s (the app is exposed directly on Render, without Caddy). HSTS is also set by the app when `COOKIE_SECURE=true`. |
| A6 | Low | Client IP on Render depends on undocumented edge behaviour. | Default: right-most-minus-one `X-Forwarded-For` entry (`TRUST_PROXY_HOPS=2`) — client-written entries are further left and never used. `CLIENT_IP_HEADER` (e.g. `true-client-ip`) is opt-in and must be verified live first (Cloudflare documents that `True-Client-IP` can be spoofed unless the zone adds it). Code guards: unconfigured headers ignored; duplicated / comma-joined edge header ignored; XFF shorter than the hop count falls back to the TCP peer; `X-Forwarded-For`/`Forwarded` refused as `CLIENT_IP_HEADER`. Tests: `ratelimit::tests::edge_header_spoofing_is_rejected`, `tests/security.rs` (4 spoofing tests). Login is also limited per phone, independent of IP. |
