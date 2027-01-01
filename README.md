# QarzDaftar

Oziq-ovqat va savdo do'konlari uchun **elektron qarz daftari** (SaaS). Qog'oz daftar o'rniga:
har bir xaridorning alohida hisob varag'i, qarz va to'lovlar avtomatik hisoblanadi, hech bir yozuv
o'chirilmaydi, internet bo'lmasa ham ishlaydi.

**Stack:** Rust (Axum, Tokio, SQLx) · PostgreSQL (production: Neon) · React + TypeScript (Vite, Tailwind CSS v4, TanStack Query) · Docker · Render

## Imkoniyatlar

| Modul | Nima qiladi |
|---|---|
| Ro'yxatdan o'tish | Istalgan do'kon o'zi ro'yxatdan o'tadi (SaaS); har bir do'kon ma'lumoti `shop_id` bilan ajratilgan |
| Dashboard | Umumiy qarz, bugungi qarz/to'lov, qarzdorlar soni, muddati o'tgan qarzlar, oxirgi operatsiyalar |
| Xaridorlar | Qidiruv (ism/telefon), filtr (qarzdor, muddati o'tgan, arxiv), saralash, profil, tarix |
| Qarz yozish | Umumiy summa **yoki** mahsulotlar (nom, miqdor, birlik, narx) bilan; to'lash muddati |
| To'lov | To'liq yoki qisman; naqd / karta / o'tkazma / boshqa; qarzdan oshib ketishga yo'l qo'yilmaydi |
| Tuzatish | Operatsiya o'chirilmaydi — do'kon egasi sabab ko'rsatib **bekor qilish** yozuvini qo'shadi |
| Xaridor havolasi | Xaridor maxfiy havola orqali o'z qarzi va tarixini ko'radi (login shart emas, faqat ko'rish) |
| Chek | Har bir qarz/to'lov uchun chop etiladigan elektron chek (PDF sifatida saqlash mumkin) |
| Hisobotlar | Kunlik/haftalik/oylik, to'lov turlari, eng katta qarzdorlar; Excel (CSV) eksport |
| Xodimlar | Egasi sotuvchi qo'shadi, parolini tiklaydi, o'chiradi |
| Audit | Kim, qachon, qanday amal bajargani |
| Offline | Internet yo'qligida qarz/to'lov qurilmada saqlanadi va aloqa tiklanganda yuboriladi (takrorlanmaydi) |
| Telegram bot | Xaridor havola orqali ulanadi va har bir qarz/to'lov haqida xabar oladi; muddati o'tgan qarz eslatmasi; `/balans`, `/tarix`; egasiga kunlik hisobot |
| Super admin | Barcha do'konlar, tariflar, do'konni to'xtatish, platforma statistikasi |

### Rollar
- **Super Admin** — platforma (`SUPER_ADMIN_PHONE`/`SUPER_ADMIN_PASSWORD` orqali yaratiladi).
- **Do'kon egasi** — hammasi: hisobotlar, xodimlar, audit, bekor qilish, arxivlash, xaridor havolasi.
- **Sotuvchi** — xaridor qo'shadi, qarz yozadi, to'lov oladi; operatsiyalar jurnalida faqat o'zinikini ko'radi.

## Ishga tushirish (development)

Talablar: Docker, Rust (rustup), Node 20+.

```bash
make db                      # Postgres: 127.0.0.1:5434 (qarzdaftar + qarzdaftar_test)
cp backend/.env.example backend/.env
make api                     # API: http://127.0.0.1:8090 (migratsiyalar avtomatik)
cd frontend && npm install && cd ..
make web                     # UI: http://localhost:5173
```

Super admin (dev): `+998 90 000 00 00` / `admin12345` (`backend/.env` da o'zgartiring).

## Telegram botni ulash

1. Telegram'da [@BotFather](https://t.me/BotFather) → `/newbot` → nom va username bering → **token** oling.
2. `backend/.env` ga yozing: `TELEGRAM_BOT_TOKEN=123456:ABC...` (production'da `PUBLIC_URL=https://sizning-domen.uz` ham).
3. API'ni qayta ishga tushiring — logda `Telegram bot @... polling for updates` chiqadi.
4. Xaridor profilida «Telegram havolasini yuborish» → xaridor havolani ochib **Start** bosadi → ulandi.
5. Sozlamalar → Telegram bot: xabar turlari, eslatma oralig'i va o'z hisobingizni ulash (kunlik hisobot uchun).

Bot long polling bilan ishlaydi — ochiq IP yoki webhook kerak emas. Xabarlar faqat xaridor o'zi «Start» bosgandan
keyin yuboriladi; `/stop` yoki botni bloklash ulanishni uzadi. Guruh chatlariga hech narsa yuborilmaydi.

## Testlar va tekshiruvlar

```bash
make test-backend   # 11 unit + 20 integratsion test (haqiqiy Postgres; Telegram — mock server bilan)
make test-e2e       # 21 ta Playwright E2E (brauzer + haqiqiy API + alohida qarzdaftar_e2e bazasi)
make lint           # rustfmt --check + clippy -D warnings + oxlint + e2e typecheck
make openapi-lint   # docs/openapi.yaml validatsiyasi + backend marshrutlari bilan moslik
make check          # yuqoridagilarning hammasi (CI'dagi kabi, Docker'dan tashqari)
```

Integratsion testlar: qarz/to'lov/bekor qilish oqimi va DB darajasida o'zgarmaslik, offline takror
yuborishda (shu jumladan parallel) dublikat yo'qligi, 20 ta parallel to'lovda qoldiq manfiy bo'lmasligi,
do'konlar izolyatsiyasi, sotuvchi huquqlari, xaridor havolasi, muddati o'tgan qarzlar, refresh token
rotatsiyasi va qayta ishlatishni aniqlash, o'chirilgan sotuvchi/to'xtatilgan do'kon tokenlari, IP bo'yicha
cheklovlar, xavfsizlik sarlavhalari, hisobot va CSV.

E2E (`frontend/e2e`): kirish/chiqish, xaridor qo'shish/qidirish/arxivlash, summa va mahsulotli qarz,
qisman va ortiqcha to'lov, tarix, bekor qilish, hisobot, CSV, xodim huquqlari, faqat egasi sahifalari,
sotuvchi cheklovlari, ochiq hisob varag'i, offline yozish, avtomatik sinxronlash, dublikatdan himoya,
sessiya tugaganda navbat saqlanishi. API o'zi tayyor frontend build'ini beradi (productiondagi kabi).

CI (`.github/workflows/ci.yml`, push `main` va PR): fmt/clippy/unit → Postgres bilan integratsion testlar
→ frontend lint/build → Playwright → Docker image va compose validatsiyasi; parallel ravishda OpenAPI.

## Production

**Asosiy: Render + Neon.** Repo ildizidagi [`render.yaml`](render.yaml) Blueprint: Render → New →
Blueprint → repo → Neon `DATABASE_URL` va bir nechta sirni kiritasiz. Butun ma'lumot Neon Postgres'da
(fayl saqlash yo'q). To'liq qo'llanma, zaxira (Neon PITR + `pg_dump`) va tekshiruv ro'yxati:
[`docs/DEPLOY_RENDER.md`](docs/DEPLOY_RENDER.md).

**Muqobil: o'z serveringiz** (Docker Compose + Caddy + Postgres):

```bash
cp deploy/.env.prod.example deploy/.env.prod   # DOMAIN, parollar, JWT_SECRET
docker compose -f deploy/docker-compose.prod.yml --env-file deploy/.env.prod up -d --build
```

Bitta image: Rust API + tayyor frontend (`STATIC_DIR`), oldida Caddy (avtomatik HTTPS).

Zaxira nusxa: `BACKUP_COMPOSE_FILE=deploy/docker-compose.prod.yml make backup`, tiklashni tekshirish:
`make restore-verify` — batafsil [`docs/BACKUP_RESTORE.md`](docs/BACKUP_RESTORE.md).

## Arxitektura qisqacha

- `backend/src/ledger.rs` — qarz/to'lov/bekor qilish yoziladigan **yagona** joy. Har bir yozuv bitta DB
  tranzaksiyasida, xaridor qatori `FOR UPDATE` bilan qulflanadi; `customers.balance` keshi va
  `transactions.balance_after` shu yerda yangilanadi.
- `transactions` jadvali o'zgarmas: trigger summani o'zgartirish va o'chirishni bloklaydi.
- Pul — `BIGINT` so'm (butun son), miqdor — `NUMERIC(12,3)`; qator summasi serverda hisoblanadi.
- Muddati o'tgan qarz: to'lovlar eng eski qarzdan boshlab yopiladi (FIFO, `customer_unpaid_debts` view).
- Vaqt zonasi: Asia/Tashkent ("bugun", kunlik hisobotlar).
- Auth: Argon2id, 15 daqiqalik JWT (xotirada; har so'rovda foydalanuvchi/do'kon holati DB'da qayta
  tekshiriladi), 30 kunlik refresh token (httpOnly cookie, hash, rotatsiya, qayta ishlatilsa barcha seanslar
  yopiladi), login/ro'yxatdan o'tish va ochiq havola IP bo'yicha cheklangan. Xavfsizlik tahlili:
  [`docs/SECURITY.md`](docs/SECURITY.md).

Batafsil: [`docs/openapi.yaml`](docs/openapi.yaml) (OpenAPI 3.1), [`docs/API.md`](docs/API.md),
[`docs/DECISIONS.md`](docs/DECISIONS.md), [`docs/ROADMAP.md`](docs/ROADMAP.md),
[`docs/SECURITY.md`](docs/SECURITY.md), [`docs/BACKUP_RESTORE.md`](docs/BACKUP_RESTORE.md),
[`docs/DEPLOY_RENDER.md`](docs/DEPLOY_RENDER.md).
