# Production: Render + Neon

Arxitektura: **Render** (bitta Docker web service: Rust API + tayyor frontend, HTTPS Render'da) →
**Neon** (PostgreSQL). Ilovaning butun holati — do'konlar, xaridorlar, operatsiyalar, audit, Telegram
ulanishlari, refresh tokenlar — Neon'da. Fayl saqlash (upload, rasm, disk) yo'q, shuning uchun Render
Disk yoki S3 kerak emas. Offline navbat faqat foydalanuvchi qurilmasida (brauzer `localStorage`) turadi.

```
brauzer / Telegram ──HTTPS──> Render (frankfurt) ──TLS──> Neon (aws-eu-central-1)
```

## 1. Neon

1. [console.neon.tech](https://console.neon.tech) → **New project**:
   - Postgres versiyasi: **17** (dev va CI bilan bir xil).
   - Region: Render servisi bilan **bir joyda** bo'lishi shart (har bir SQL so'rov ~1 ms; okean orqali
     ~100 ms, bitta API so'rovida bir nechta SQL bor). Juftliklar: Neon `aws-eu-central-1` ↔ Render
     `frankfurt`; Neon `aws-us-east-2` ↔ Render `ohio`. `render.yaml`dagi `region` shunga mos bo'lsin —
     Render regionini keyin o'zgartirib bo'lmaydi.
   - Database nomi: masalan `qarzdaftar`.
2. **Connect** → **Connection pooling: o'chiq** (direct endpoint) → connection string'ni nusxalang:
   ```
   postgresql://OWNER:PAROL@ep-xxxx-xxxx.eu-central-1.aws.neon.tech/qarzdaftar?sslmode=require&channel_binding=require
   ```
   `sslmode=require` shart (ilova rustls bilan TLS qiladi). `channel_binding` SQLx'da qo'llab-quvvatlanmaydi —
   logda `ignoring unrecognized connect parameter` ogohlantirishi chiqadi, bu zararsiz; xohlasangiz URL'dan
   olib tashlang.
3. Sxema yaratish shart emas: ilova ishga tushganda migratsiyalarni o'zi qo'llaydi (`backend/migrations`).
   Neon'dagi egasi (owner) roli bunga yetarli — superuser kerak emas, kengaytmalar ishlatilmaydi.
4. Tavsiyalar (Neon → project settings):
   - **Scale to zero**: ilova har 5 daqiqada fon vazifalarini bajaradi (Telegram eslatmalari), shuning
     uchun compute baribir deyarli uyg'oq turadi. Uyqudan uyg'onish bir necha soniya — pool 30 s kutadi va
     ishga tushishda ulanishni 10 marta qayta urinadi, ya'ni ikkala holat ham ishlaydi.
   - **History / point-in-time restore** muddatini tarifingiz ruxsat bergan eng uzun qilib qo'ying (3-bo'lim).
   - Kerak bo'lsa **Protected branch** (`main` branch'ni tasodifiy o'chirishdan himoya).

### Pooled (PgBouncer) endpoint kerakmi?
Yo'q, bitta instansiya va `DATABASE_MAX_CONNECTIONS=10` bo'lsa direct endpoint eng oddiy va xavfsiz yo'l.
Agar keyinchalik pooled URL (`-pooler` host) ishlatsangiz:

| O'zgaruvchi | Qiymat |
|---|---|
| `DATABASE_URL` | pooled URL (`ep-xxxx-pooler...`) |
| `DATABASE_MIGRATION_URL` | direct URL (pooler'siz) |

Sabab: SQLx migratsiyalari sessiya darajasidagi advisory lock oladi, transaction-mode PgBouncer ortida bu
ishonchli emas. `DATABASE_MIGRATION_URL` berilsa, migratsiyalar alohida to'g'ridan-to'g'ri ulanishda bajariladi.

## 2. Render (Blueprint)

Repo ildizida [`render.yaml`](../render.yaml) bor.

1. Kodni GitHub'ga push qiling (Render shu repodan build qiladi).
2. [dashboard.render.com](https://dashboard.render.com) → **New → Blueprint** → repo'ni tanlang →
   Render `render.yaml`ni o'qiydi va quyidagilarni so'raydi (faqat birinchi yaratishda):

   | O'zgaruvchi | Nima yoziladi |
   |---|---|
   | `DATABASE_URL` | Neon direct URL (1-bo'lim) |
   | `PUBLIC_URL` | `https://qarzdaftar.onrender.com` yoki o'z domeningiz `https://qarzdaftar.uz` (oxirida `/`siz) |
   | `SUPER_ADMIN_PHONE` | `998901234567` |
   | `SUPER_ADMIN_PASSWORD` | kuchli parol (parol menejerida saqlang) |
   | `TELEGRAM_BOT_TOKEN` | @BotFather tokeni yoki bo'sh |

   `JWT_SECRET` avtomatik yaratiladi (256 bit). Qolganlari `render.yaml`da.
3. **Apply** → birinchi build ~10–15 daqiqa (Rust release + frontend). Logda:
   ```
   QarzDaftar API listening on http://0.0.0.0:10000
   Telegram bot @... polling for updates
   ```
4. Tekshiring: `https://<servis>.onrender.com/api/health` → `{"status":"ok"}`, so'ng super admin bilan kiring.

### Blueprint nimani belgilaydi
- **Docker runtime**, region `frankfurt`, **bitta instansiya** (rate limit xotirada va Telegram long polling
  faqat bitta jarayonda bo'lishi kerak — D12). Tarif ko'rsatilmagan → eng kichik pullik instansiya
  (doim yoqiq). **Free tarifni tanlamang**: u uxlab qoladi va Telegram xabarlari/eslatmalari to'xtaydi.
- `healthCheckPath: /api/health` — yangi versiya sog'lom bo'lgandagina trafik unga o'tadi (zero-downtime).
  Deploy paytida bir necha soniya ikki nusxa birga ishlaydi; Telegram `getUpdates` 409 qaytaradi va bot
  5 soniyada qayta urinadi — bu kutilgan holat.
- `autoDeployTrigger: checksPass` — `main`ga push qilinganda GitHub Actions CI yashil bo'lgandan keyingina
  deploy bo'ladi. Faqat hujjat/skript o'zgarishlari (`buildFilter`) deploy qilmaydi.
- SIGTERM → server yangi ulanishlarni qabul qilmaydi va joriy so'rovlarni tugatadi
  (`maxShutdownDelaySeconds: 60`, har bir so'rov 60 s timeout).
- Xavfsizlik: `COOKIE_SECURE=true` (refresh cookie faqat HTTPS), HSTS, CSP va boshqa sarlavhalarni
  ilovaning o'zi qo'yadi (Caddy shart emas).
- Mijoz IP (per-IP limitlar): `TRUST_PROXY=true`, `TRUST_PROXY_HOPS=2`. Render `X-Forwarded-For`ni
  tozalamaydi, faqat qo'shadi; kuzatilgan shakli `<mijoz>, <Cloudflare edge>`. Ilova o'ngdan 2-yozuvni oladi,
  chapdagi (klient yozishi mumkin bo'lgan) yozuvlar e'tiborga olinmaydi. Bu Render yoki Cloudflare'ning
  **rasmiy hujjatida yozilmagan** — birinchi deploydan keyin pastdagi sinov bilan tasdiqlang.

### Mijoz IP'ni tekshirish (birinchi deploydan keyin, majburiy)
1. Environment → `DEBUG_CLIENT_IP=true` → Save (qayta deploy).
2. O'z kompyuteringizdan (haqiqiy IP'ingizni bilgan holda, masalan `curl -s https://api.ipify.org`):
   ```bash
   U=https://<servis>.onrender.com/api/auth/login
   curl -s -o /dev/null -X POST $U -H 'Content-Type: application/json' -d '{"phone":"998900000001","password":"x"}'
   curl -s -o /dev/null -X POST $U -H 'Content-Type: application/json' -d '{"phone":"998900000001","password":"x"}' \
     -H 'X-Forwarded-For: 198.51.100.7' -H 'True-Client-IP: 198.51.100.8' -H 'CF-Connecting-IP: 198.51.100.9'
   ```
3. Render → Logs → `client ip debug` qatorlari. Ikkala so'rovda ham `resolved` **sizning haqiqiy IP'ingiz**
   bo'lishi kerak, `198.51.100.x` emas. Bundan tashqari:
   - `x_forwarded_for` 2-so'rovda `["198.51.100.7, <siz>, <edge>"]` shaklida bo'lsa — `TRUST_PROXY_HOPS=2` to'g'ri.
     Zanjir uzunroq bo'lsa (ichki proxy qo'shilgan), hops'ni shunga moslang.
   - `true_client_ip` 2-so'rovda `198.51.100.8` emas, balki sizning IP'ingiz bo'lsa — edge bu sarlavhani
     qayta yozadi. Faqat shu holda `CLIENT_IP_HEADER=true-client-ip` qo'yish mumkin (ixtiyoriy). Agar u
     `198.51.100.8` bo'lsa yoki ikkita qiymat bo'lsa — **hech qachon** yoqmang.
4. `DEBUG_CLIENT_IP=false` ga qaytaring (loglarga IP yozilmasin).

Kod darajasidagi himoya (sinovdan qat'i nazar): sozlanmagan sarlavhalar (`CF-Connecting-IP`, `X-Real-IP`,
`True-Client-IP`) hech qachon o'qilmaydi; `CLIENT_IP_HEADER` ikki marta kelsa yoki vergulli ro'yxat bo'lsa
e'tiborsiz qoldiriladi; `X-Forwarded-For` hops'dan qisqa bo'lsa TCP peer ishlatiladi; `CLIENT_IP_HEADER`
sifatida `X-Forwarded-For`/`Forwarded` berilsa ilova ishga tushmaydi. Login, bundan tashqari, telefon raqami
bo'yicha ham cheklangan (IP'dan mustaqil) — `tests/security.rs` va `ratelimit.rs` testlari.

Custom domen'ni o'z Cloudflare hisobingizda **proxied (to'q sariq bulut)** qilmang — DNS only. Aks holda
oldida ikkinchi Cloudflare qatlami paydo bo'ladi va zanjir shakli o'zgaradi (qaytadan tekshirish kerak).

### O'z domeningiz
Render → servis → **Settings → Custom Domains** → `qarzdaftar.uz` qo'shing → ko'rsatilgan DNS yozuvlarini
(`CNAME`/`A`) domen provayderida kiriting → sertifikat avtomatik. Keyin `PUBLIC_URL`ni yangi domenga
o'zgartiring (Environment → Save → qayta deploy). Domen sozlanganda `render.yaml`ga
`domains: [qarzdaftar.uz]` qo'shib, uni Blueprint orqali boshqarish ham mumkin.

### Keyingi o'zgarishlar
- Kod: `main`ga push → CI → avtomatik deploy.
- `sync: false` o'zgaruvchilar Blueprint sync'da qayta so'ralmaydi — ularni **Environment** bo'limida
  o'zgartiring. `render.yaml`dagi `value:` o'zgarishlari sync bilan qo'llanadi.
- Sxema: faqat **yangi** migratsiya fayli (`backend/migrations/000N_*.sql`); deployda avtomatik qo'llanadi.
  Migratsiya xato bersa yangi versiya ishga tushmaydi va eski versiya trafikni qabul qilishda davom etadi.
  Xavfli migratsiyadan oldin Neon'da branch yarating (3-bo'lim).

## 3. Zaxira va tiklash (Neon)

1. **Point-in-time restore (asosiy)**: Neon WAL tarixini saqlaydi. Neon → **Restore** → `main` branch'ni
   kerakli vaqtga qaytarish yoki shu vaqtdan yangi branch yaratish. Saqlash muddati Neon tarifiga bog'liq.
2. **Branch — xavfli o'zgarishdan oldin**: Neon → Branches → `main`dan branch (bir zumda, nusxa ko'chirmaydi).
   Muammo bo'lsa branch'ga qaytasiz.
3. **Mustaqil `pg_dump` (tavsiya etiladi)**: Neon hisobi yoki loyiha yo'qolsa ham ma'lumot qolishi uchun,
   boshqa joyda (o'z serveringiz/kompyuteringiz) kunlik zaxira:
   ```bash
   # pg_dump versiyasi >= 17 bo'lishi kerak
   BACKUP_DATABASE_URL='postgresql://OWNER:PAROL@ep-xxxx.eu-central-1.aws.neon.tech/qarzdaftar?sslmode=require' \
   BACKUP_DIR=/var/backups/qarzdaftar scripts/backup.sh
   ```
   Skript URL'dagi `sslmode`ni hisobga oladi. Tiklanishini tekshirish: `make restore-verify`
   (batafsil: [`BACKUP_RESTORE.md`](BACKUP_RESTORE.md)).

Tiklashdan keyin ilovani qayta ishga tushiring (Render → **Manual Deploy → Restart**), shunda pool yangi
ulanishlar ochadi.

## 4. Muhit o'zgaruvchilari (to'liq ro'yxat)

| O'zgaruvchi | Render'da | Ma'nosi |
|---|---|---|
| `DATABASE_URL` | so'raladi | Neon URL, `sslmode=require` |
| `DATABASE_MIGRATION_URL` | ixtiyoriy | Faqat pooled `DATABASE_URL` bilan: direct URL |
| `DATABASE_MAX_CONNECTIONS` | `10` | Pool hajmi (Neon compute limitidan ancha kam) |
| `JWT_SECRET` | generatsiya | ≥16 belgi; almashtirilsa hamma qayta kiradi |
| `PORT` | `10000` | Tinglash porti (`0.0.0.0:$PORT`); `BIND_ADDR` berilsa u ustun |
| `PUBLIC_URL` | so'raladi | Telegram xabarlaridagi havolalar uchun |
| `SUPER_ADMIN_PHONE` / `SUPER_ADMIN_PASSWORD` | so'raladi | Ishga tushishda yaratiladi (mavjud bo'lsa parol o'zgarmaydi) |
| `TELEGRAM_BOT_TOKEN` | so'raladi | Bo'sh → Telegram o'chiq |
| `COOKIE_SECURE` | `true` | Refresh cookie `Secure` + HSTS |
| `TRUST_PROXY` | `true` | Mijoz IP'ni proxy sarlavhalaridan olish |
| `TRUST_PROXY_HOPS` | `2` | `X-Forwarded-For`da o'ngdan nechta ishonchli proxy (Render: mijoz, edge) |
| `CLIENT_IP_HEADER` | o'rnatilmagan | Faqat jonli sinovdan keyin: edge qayta yozadigan bitta-qiymatli sarlavha |
| `DEBUG_CLIENT_IP` | `false` | Vaqtincha: proxy sarlavhalari va aniqlangan IP'ni loglash |
| `AUTH_RATE_LIMIT_PER_IP` / `PUBLIC_RATE_LIMIT_PER_IP` | standart | 30 / 15 daq va 120 / daq |
| `RUST_LOG` | `info,...` | Log darajasi |
| `CORS_ORIGINS` | kerak emas | Frontend va API bitta domenda |

## 5. Ishga tushirishdan oldingi tekshiruv ro'yxati

- [ ] Neon: Frankfurt, Postgres 17, direct URL, `sslmode=require`; PITR muddati sozlangan.
- [ ] Render: Blueprint yaratildi, free tarif emas, bitta instansiya, health check yashil.
- [ ] `SUPER_ADMIN_PASSWORD` kuchli; birinchi kirishdan keyin ham env'da qoladi (promote uchun) — kerak
      bo'lmasa o'chirib qo'yish mumkin, foydalanuvchi bazada qoladi.
- [ ] `PUBLIC_URL` to'g'ri domen; Telegram botda `/start` va xaridor havolasi ishlaydi.
- [ ] «Mijoz IP'ni tekshirish» bajarildi: soxta sarlavhalar `resolved`ni o'zgartirmaydi; `DEBUG_CLIENT_IP` yana `false`.
- [ ] Login 30 marta noto'g'ri urinishdan keyin **faqat shu IP** bloklanadi (boshqa tarmoqdan kirish ishlaydi).
- [ ] Mustaqil `pg_dump` cron'i sozlangan va `make restore-verify` bir marta muvaffaqiyatli o'tgan.
- [ ] GitHub'da `main` branch protection + CI majburiy (shunda `checksPass` ma'noga ega).
