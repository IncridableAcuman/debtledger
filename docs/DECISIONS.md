# Qarorlar

| # | Sana | Qaror | Izoh |
|---|---|---|---|
| D1 | 2027-01-01 | **SaaS** (variant B): istalgan do'kon ro'yxatdan o'tadi | Ma'lumotlar `shop_id` bilan ajratilgan; har bir so'rov do'kon bo'yicha filtrlanadi |
| D2 | 2027-01-01 | Xaridor uchun **maxfiy havola** (faqat ko'rish), alohida kabinet/login yo'q | 2 va 3-savolning (B/C) eng sodda birikmasi: havolani Telegram/SMS orqali do'kon o'zi yuboradi. Avtomatik Telegram/SMS — M8 |
| D3 | 2027-01-01 | Qarz **summa yoki mahsulotlar** bilan (variant C) | Mahsulot katalogi yo'q — nomi erkin yoziladi |
| D4 | 2027-01-01 | **Offline rejim** (variant B): PWA + qurilmadagi navbat | Idempotentlik `client_id` orqali. Offline holatda xaridorlar ro'yxati keshdan olinadi; yangi xaridor qo'shish offline ishlamaydi |
| D5 | 2027-01-01 | Pul — butun so'm (`BIGINT`), tiyin yo'q | Chakana savdoda tiyin ishlatilmaydi |
| D6 | 2027-01-01 | Operatsiyalar o'zgarmas; tuzatish faqat egasi tomonidan «bekor qilish» yozuvi bilan | DB trigger ham himoya qiladi |
| D7 | 2027-01-01 | To'lov joriy qarzdan oshmasligi kerak | Oldindan to'lov (avans) hozircha yo'q. Qarzni bekor qilish natijasida manfiy qoldiq («ortiqcha to'lov») bo'lishi mumkin |
| D8 | 2027-01-01 | Bitta foydalanuvchi — bitta do'kon | Bir nechta do'kon egasi uchun kelajakda do'kon almashtirish qo'shiladi |
| D9 | 2027-01-01 | PDF — brauzerning chop etish/«PDF sifatida saqlash» orqali; Excel — CSV | Server tomonida PDF generatsiya keyinroq kerak bo'lsa qo'shiladi |
| D10 | 2027-01-01 | Muddati o'tganlik FIFO bo'yicha hisoblanadi | To'lov eng eski qarzni birinchi yopadi |
| D11 | 2027-01-01 | Telegram: bitta platforma boti, xaridor **o'zi Start bosib** ulanadi | Rozilik (opt-in) shart; `/stop` va bloklash uzadi. Havola = `c_<share_token>`, shuning uchun havolani yangilash eski Telegram havolasini ham bekor qiladi |
| D12 | 2027-01-01 | Long polling (webhook emas) | Ochiq URL shart emas; bitta server nusxasi uchun. Bir nechta replika bo'lsa — webhook'ga o'tish kerak |
| D13 | 2027-01-01 | Avtomatik eslatma 10:00–20:00 (Toshkent), har N kunda (standart 3); qo'lda eslatma soatiga 1 marta | Spamdan himoya |
| D14 | 2027-01-01 | Har bir autentifikatsiyalangan so'rovda foydalanuvchi, a'zolik, rol va do'kon holati DB'dan qayta tekshiriladi | O'chirilgan sotuvchi yoki to'xtatilgan do'kon 15 daqiqa kutmasdan darhol bloklanadi. Narxi — so'rov boshiga bitta PK so'rovi (SECURITY S1) |
| D15 | 2027-01-01 | Refresh token qayta ishlatilsa (30 s dan keyin) foydalanuvchining barcha seanslari yopiladi | OWASP tavsiyasi. 30 s — ikki tab bir vaqtda yangilaganda yolg'on signalni oldini olish uchun; frontend tablar o'rtasida yangilashni Web Locks bilan navbatga qo'yadi (S2) |
| D16 | 2027-01-01 | Cheklov oshganda **429** `too_many_requests` (login uchun avval 400 edi) | API o'zgarishi: to'g'ri HTTP semantikasi; frontend xabarni baribir ko'rsatadi, boshqa mijozlar yo'q. IP limitlari: login+ro'yxat 30/15 daq, ochiq havola 120/daq; Caddy ortida `TRUST_PROXY=true` (S3) |
| D17 | 2027-01-01 | Parol o'zgartirilganda barcha seanslar yopiladi, foydalanuvchi qayta kiradi | Yo'qolgan qurilmani chiqarib yuborishning yagona yo'li (S4) |
| D18 | 2027-01-01 | Ledger o'zgarmasligi barcha ustunlar va `transaction_items` ga kengaytirildi (migratsiya 0003) | Ledger modeli o'zgarmadi — faqat himoya kuchaytirildi (S7) |
| D19 | 2027-01-01 | E2E testlar API bergan tayyor build'da, alohida `*_e2e` bazada ishlaydi; baza o'chirilmaydi | Har bir test o'z do'konini yaratadi, shuning uchun eski test ma'lumotlari zararsiz; skript faqat lokal `*_e2e` bazaga ulanadi |
| D20 | 2027-01-01 | Production: **Render** (Blueprint, bitta Docker web service, Frankfurt) + **Neon** Postgres (AWS Frankfurt) | Barcha holat Postgres'da, fayl saqlash yo'q — Disk/S3 kerak emas. Bitta instansiya (D12, xotiradagi limitlar). Direct Neon endpoint; pooled bo'lsa migratsiyalar `DATABASE_MIGRATION_URL` orqali. Deploy faqat CI yashil bo'lsa (`checksPass`). Compose + Caddy muqobil sifatida qoladi |
| D21 | 2027-01-01 | Render'da mijoz IP: `X-Forwarded-For` o'ngdan 2-yozuv (`TRUST_PROXY_HOPS=2`); `True-Client-IP` faqat jonli sinovdan keyin (`CLIENT_IP_HEADER`) | Render XFF'ni tozalamaydi, faqat qo'shadi. Sarlavhalar xatti-harakati Render/Cloudflare'ning rasmiy hujjatida yo'q, shuning uchun soxtalashtirib bo'lmaydigan yo'l standart, tekshirish tartibi DEPLOY_RENDER.md'da |

## Ochiq savollar (Product Owner)
- Tariflar: bepul/standart/pro farqi nima bo'ladi (xaridorlar soni, xodimlar soni, SMS limiti)? Hozir faqat belgi sifatida saqlanadi.
- SMS provayder (Eskiz, Play Mobile...) — kerak bo'lsa tanlov. Telegram bajarildi (D11–D13).
- Avans (qarzdan ortiq to'lov) kerakmi?
