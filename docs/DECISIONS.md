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

## Ochiq savollar (Product Owner)
- Tariflar: bepul/standart/pro farqi nima bo'ladi (xaridorlar soni, xodimlar soni, SMS limiti)? Hozir faqat belgi sifatida saqlanadi.
- SMS provayder (Eskiz, Play Mobile...) — kerak bo'lsa tanlov. Telegram bajarildi (D11–D13).
- Avans (qarzdan ortiq to'lov) kerakmi?
