# REST API

Full machine-readable contract: [`openapi.yaml`](openapi.yaml) (OpenAPI 3.1, validated by `make openapi-lint`,
which also checks it against the backend's route table). This page is the short overview.

Base: `/api`. JSON. Auth: `Authorization: Bearer <access_token>`; refresh token — httpOnly cookie `qd_refresh`
(path `/api/auth`). Errors: `{ "error": { "code": "bad_request|unauthorized|forbidden|not_found|conflict|too_many_requests|internal", "message": "..." } }`.
Request-decoding errors (malformed JSON, missing fields) are plain text with 400/415/422.
Money = integer so'm. Dates = `YYYY-MM-DD`, timestamps = RFC 3339 UTC.

Roles: 🔓 public · 👤 any shop member · 👑 owner · 🛡 super admin

## Auth
| | Method | Path | Body / notes |
|---|---|---|---|
|🔓| POST | `/auth/register` | `{shop_name, full_name, phone, password}` → session; creates shop + owner |
|🔓| POST | `/auth/login` | `{phone, password}` → session. 10 failed attempts / 15 min per phone → 429; 30 login+register requests / 15 min per IP → 429 |
|🔓| POST | `/auth/refresh` | cookie → session (rotates refresh token; re-presenting a rotated token after 30 s revokes all of the user's sessions) |
|🔓| POST | `/auth/logout` | revokes refresh token |
|👤| GET | `/auth/me` | `{user, shop, role}` |

Session: `{access_token, user: {id, full_name, phone, is_super_admin}, shop: {id, name, address, phone, plan, is_active} | null, role: "owner"|"seller"|null}`

## Customers
|  | Method | Path | Notes |
|---|---|---|---|
|👤| GET | `/customers?q=&filter=all\|debtors\|overdue\|archived&sort=recent\|balance_desc\|balance_asc\|name&limit=&offset=` | `{items, total}` |
|👤| POST | `/customers` | `{full_name, phone?, address?, note?}` (phone unique per shop) |
|👤| GET | `/customers/{id}` | + `total_debt`, `total_paid`, `share_token` (owner only) |
|👤| PATCH | `/customers/{id}` | same body as create |
|👤| GET | `/customers/{id}/transactions` | full history, newest first, with items |
|👑| POST | `/customers/{id}/archive` / `/restore` | archive requires balance = 0 |
|👑| POST | `/customers/{id}/share-token` | regenerate public link |

## Ledger
|  | Method | Path | Body |
|---|---|---|---|
|👤| POST | `/transactions/debt` | `{customer_id, amount?, items?: [{name, quantity, unit?, unit_price}], note?, due_date?, client_id?}` — amount or items required; if both, amount must equal items' sum |
|👤| POST | `/transactions/payment` | `{customer_id, amount, method: cash\|card\|transfer\|other, note?, client_id?}` — must not exceed balance |
|👑| POST | `/transactions/{id}/reverse` | `{reason}` — adds a `reversal` row, marks original `reversed` |
|👤| GET | `/transactions/{id}` | with items |
|👤| GET | `/transactions?kind=&from=&to=&created_by=&limit=&offset=` | sellers: own only |

`client_id` (UUID) is an idempotency key: re-sending the same request returns the existing transaction.

## Dashboard, reports, admin
|  | Method | Path |
|---|---|---|
|👤| GET | `/dashboard` → `{stats, recent}` |
|👑| GET | `/reports/summary?from=&to=&group=day\|week\|month` |
|👑| GET | `/reports/export/transactions.csv?from=&to=` · `/reports/export/customers.csv` (`;`-separated, UTF-8 BOM) |
|👑| GET/POST | `/staff` (`{full_name, phone, password}`) · DELETE `/staff/{user_id}` · POST `/staff/{user_id}/password` |
|👑| PUT | `/shop` `{name, address?, phone?}` |
|👤| POST | `/shop/password` `{current_password, new_password}` — revokes all of the user's sessions |
|👑| GET | `/audit-logs?limit=&offset=` |
|🛡| GET | `/admin/stats` · `/admin/shops` · PATCH `/admin/shops/{id}` `{is_active?, plan?}` |
|🔓| GET | `/public/statement/{token}` — customer's read-only statement (no notes/staff names); 120 req/min per IP |

## Telegram
|  | Method | Path | Notes |
|---|---|---|---|
|👤| GET | `/telegram/status` | `{enabled, bot_username, linked}` |
|👤| POST | `/telegram/link` | `{url}` — one-time deep link (15 min) linking the caller's Telegram (daily summary) |
|👤| DELETE | `/telegram/link` | unlink own Telegram |
|👤| POST | `/customers/{id}/telegram/remind` | send a reminder now (max once/hour per customer) |
|👑| DELETE | `/customers/{id}/telegram` | disconnect customer's Telegram |
|👑| PUT | `/shop/telegram` | `{notify_transactions, reminders_enabled, reminder_days (1–30), daily_summary}` |

Customer DTOs include `telegram_linked`; the owner's customer detail has `telegram_url`
(`https://t.me/<bot>?start=c_<share_token>`). Bot commands: `/start`, `/balans`, `/tarix`, `/stop`.

## Sessions and access checks

Every authenticated request re-validates the token's user, shop membership, role and shop status in the
database: a deactivated seller or a suspended shop gets `401` immediately (not after the 15-minute token
lifetime). Responses under `/api` carry `Cache-Control: no-store`.
