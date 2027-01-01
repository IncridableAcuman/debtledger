# Zaxira nusxa (backup) va tiklash

Ikki skript: `scripts/backup.sh` (zaxira) va `scripts/restore_verify.sh` (zaxirani **alohida** bazaga
tiklab, yaroqliligini tekshirish). Ikkalasi ham parolni kodda saqlamaydi: hammasi muhit
o'zgaruvchilari orqali.

> **Neon (production, Render):** asosiy himoya — Neon point-in-time restore va branch'lar; bu skriptlar
> esa Neon'dan tashqarida mustaqil nusxa uchun. Neon URL'ini `BACKUP_DATABASE_URL`ga bering
> (`?sslmode=require` hisobga olinadi). Batafsil: [`DEPLOY_RENDER.md`](DEPLOY_RENDER.md#3-zaxira-va-tiklash-neon).

## 1. Zaxira nusxa olish

```bash
# Production (Docker Compose): pg_dump DB konteynerining ichida ishlaydi — versiya mos, port ochish shart emas
BACKUP_COMPOSE_FILE=deploy/docker-compose.prod.yml BACKUP_DIR=/var/backups/qarzdaftar make backup

# To'g'ridan-to'g'ri ulanish (URL yoki standart PGHOST/PGUSER/PGPASSWORD/PGDATABASE, ~/.pgpass)
BACKUP_DATABASE_URL=postgres://qarz:***@127.0.0.1:5434/qarzdaftar make backup

make backup-list        # ro'yxat, hajm, checksum holati
```

| O'zgaruvchi | Standart | Ma'nosi |
|---|---|---|
| `BACKUP_DATABASE_URL` / `DATABASE_URL` | — | Ulanish URL'i (skript uni libpq o'zgaruvchilariga ajratadi — parol buyruq qatorida ko'rinmaydi) |
| `BACKUP_COMPOSE_FILE`, `BACKUP_COMPOSE_SERVICE`, `BACKUP_DB_USER`, `BACKUP_DB_NAME` | —, `db`, `qarz`, `qarzdaftar` | Compose konteyneri ichida `pg_dump` |
| `BACKUP_DIR` | `./backups` | Zaxiralar papkasi (0700, fayllar 0600) |
| `BACKUP_RETENTION_DAYS` | `14` | Shundan eski zaxiralar o'chiriladi… |
| `BACKUP_KEEP_MIN` | `7` | …lekin eng yangi N tasi har doim qoladi |

Skript nima qiladi:
1. `pg_dump --format=custom` → `qarzdaftar_<db>_<UTC vaqt>.dump.partial`.
2. Xatoni aniqlaydi: `pg_dump` chiqish kodi, bo'sh fayl, `pg_restore --list` bilan arxivni o'qib ko'radi va
   `transactions`, `customers`, `audit_logs`, `_sqlx_migrations` ma'lumotlari borligini tekshiradi.
3. Faqat shundan keyin faylni asl nomiga o'tkazadi va `.sha256` yozadi.
4. Natijani `BACKUP_DIR/backup.log` ga yozadi (`START`/`OK`/`FAILED`/`RETENTION`/`DONE`).
5. Retention: faqat `BACKUP_DIR` ichidagi (pastki papkalarsiz) `qarzdaftar_*.dump` fayllar; eng yangi
   `BACKUP_KEEP_MIN` tasi hech qachon o'chirilmaydi. Bir vaqtda faqat bitta zaxira jarayoni (`flock`).

Muvaffaqiyatli `pg_dump` zaxira tiklanishini kafolatlamaydi — shuning uchun 2-bo'limdagi tekshiruvni
muntazam bajaring.

### Cron (kuniga bir marta, 03:30)

```cron
30 3 * * * cd /opt/qarzdaftar && BACKUP_COMPOSE_FILE=deploy/docker-compose.prod.yml BACKUP_DIR=/var/backups/qarzdaftar scripts/backup.sh >/dev/null 2>&1 || echo "QarzDaftar backup FAILED" | mail -s backup admin@example.uz
```

Zaxiralarni serverdan tashqariga ham ko'chiring (masalan, boshqa serverga `rsync` yoki shifrlangan
obyekt xotirasi). Zaxira fayli barcha xaridorlar va qarzlar ma'lumotini o'z ichiga oladi — uni maxfiy
saqlang.

**Versiya:** `pg_dump` N-versiyada yaratgan arxivni faqat `pg_restore` ≥ N o'qiydi. Compose rejimi server
bilan bir xil versiyadan foydalanadi.

## 2. Tiklashni tekshirish (restore verification)

```bash
RESTORE_DATABASE_URL=postgres://qarz:***@127.0.0.1:5434/qarzdaftar_restore_verify make restore-verify
# yoki aniq fayl:
RESTORE_DATABASE_URL=... scripts/restore_verify.sh /var/backups/qarzdaftar/qarzdaftar_qarzdaftar_20270101T033000Z.dump
```

Xavfsizlik: maqsad bazaning nomi `_restore_verify` bilan tugashi shart va u ilova bazasidan
(`DATABASE_URL`/`BACKUP_DATABASE_URL`) farq qilishi kerak — aks holda skript ishlamaydi. Skript faqat shu
bazani qayta yaratadi va tekshiruvdan keyin o'chiradi (`RESTORE_KEEP=1` — qoldirish).

Tekshiruvlar:

| Guruh | Tekshiruv |
|---|---|
| Fayl | `.sha256` mos kelishi |
| Sxema | asosiy jadvallar, barcha migratsiyalar muvaffaqiyatli, o'zgarmaslik triggerlari, FIFO view, `local_today()` |
| Bog'lanishlar | operatsiya do'koni = xaridor do'koni; xaridor → do'kon; muallif mavjud; mahsulot qatorlari faqat qarzda |
| Ledger | xaridor balansi = operatsiyalar delta yig'indisi; summa > 0 va delta ishorasi to'g'ri; mahsulotli qarz summasi = qatorlar yig'indisi; har bir bekor qilish bekor qilingan yozuvni aks ettiradi va aksincha (aynan bitta); tiklangan bazada trigger o'zgartirishni bloklaydi |
| Audit | har bir qarz/to'lov va bekor qilishning audit yozuvi bor |

Natija: `RESTORE VERIFICATION PASSED` (chiqish kodi 0) yoki `FAILED` (1) va qaysi tekshiruv buzilgani.

## 3. Haqiqiy tiklash (avariya holatida)

1. Ilovani to'xtating: `docker compose -f deploy/docker-compose.prod.yml stop app`.
2. Tiklanadigan faylni avval `make restore-verify` bilan tekshiring.
3. Yangi bo'sh baza yarating va tiklang (eski bazani o'chirmasdan, nomini o'zgartirib saqlab qo'ying):
   ```bash
   docker compose -f deploy/docker-compose.prod.yml exec -T db psql -U qarz -d postgres \
     -c 'ALTER DATABASE qarzdaftar RENAME TO qarzdaftar_old_20270101' -c 'CREATE DATABASE qarzdaftar'
   docker compose -f deploy/docker-compose.prod.yml exec -T db \
     pg_restore -U qarz -d qarzdaftar --no-owner --exit-on-error < backups/qarzdaftar_....dump
   ```
4. Ilovani ishga tushiring (`start app`), tizimga kirib, balanslarni tekshiring. Eski baza kerak
   bo'lmasligiga ishonch hosil qilgandan keyingina uni o'chiring.

## 4. Tekshirilgan natija (M9, 2027-01-01)

Lokal izolyatsiyalangan Postgres 17 da (`qarzdaftar_e2e` — 174 do'kon, 208 operatsiya, 591 audit yozuvi;
`qarzdaftar_test`): zaxira → tiklash → barcha 17 tekshiruv PASS. Compose rejimi ham tekshirildi.
Salbiy holatlar: buzilgan fayl (checksum), noto'g'ri parol (`FAILED`, yarim fayl qolmaydi), xavfli maqsad
nomi va ilova bazasiga teng nom (rad etildi), qo'lda buzilgan balans / bekor qilish bayrog'i / o'chirilgan
audit yozuvi (har biri FAIL sifatida topildi), retention (eng yangi N tasi va begona fayllar saqlanadi).
