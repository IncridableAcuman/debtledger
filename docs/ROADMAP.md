# Bosqichlar

| Bosqich | Holat | Izoh |
|---|---|---|
| M1 Arxitektura, DB, autentifikatsiya | ✅ | Axum + SQLx, migratsiyalar, Argon2id, JWT + refresh rotatsiya, rate limit |
| M2 Do'konlar va foydalanuvchilar | ✅ | Ro'yxatdan o'tish, sotuvchilar, super admin, do'konni to'xtatish |
| M3 Xaridorlar | ✅ | CRUD, qidiruv, filtr, saralash, arxiv |
| M4 Qarz yozish va mahsulotlar | ✅ | Summa yoki mahsulotlar, muddat |
| M5 To'lovlar va hisob-kitob | ✅ | To'lov turlari, bekor qilish, parallel yozuvlarga chidamli |
| M6 Dashboard va hisobotlar | ✅ | Kunlik/haftalik/oylik, to'lov turlari, top qarzdorlar |
| M7 PDF, Excel, audit | ✅ | Chop etish/PDF, CSV eksport, audit jurnali, elektron chek |
| Offline (PWA) | ✅ | Service worker + navbat + idempotentlik |
| M8 Telegram | ✅ | Bot: ulanish, qarz/to'lov xabarlari, muddati o'tgan eslatma, /balans /tarix, egaga kunlik hisobot |
| M8 SMS | ⏳ | Provayder tanlovi kerak (DECISIONS) |
| M9 Testing, security, deployment | ✅ | 31 backend test (11 unit + 20 integratsion), 21 Playwright E2E, GitHub Actions CI (5 bosqich), OpenAPI 3.1 (`docs/openapi.yaml`), backup + tiklashni tekshirish skriptlari (`docs/BACKUP_RESTORE.md`), xavfsizlik tahlili va tuzatishlar (`docs/SECURITY.md`) |
| M10 Production: Render + Neon | ✅ | `render.yaml` Blueprint, Neon TLS (rustls), serverless uchun pool sozlamalari va ishga tushishda qayta urinish, `PORT`/SIGTERM, HSTS, so'rov timeout, statik kesh, Render uchun mijoz IP, `docs/DEPLOY_RENDER.md` |
| Keyingi | ⏳ | CI birinchi marta GitHub'da ishga tushganda natijani tekshirish; bir nechta replika kerak bo'lsa — rate limit uchun umumiy xotira (Redis) va Telegram webhook (D12) |
