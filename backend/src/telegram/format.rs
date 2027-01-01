//! Message formatting helpers (Telegram HTML parse mode).

use chrono::NaiveDate;

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 12500000 -> "12 500 000 so'm"
pub fn som(n: i64) -> String {
    format!("{} so'm", group(n))
}

pub fn group(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

pub fn date(d: NaiveDate) -> String {
    d.format("%d.%m.%Y").to_string()
}

pub fn method_label(m: &str) -> &'static str {
    match m {
        "cash" => "naqd pul",
        "card" => "plastik karta",
        "transfer" => "bank o'tkazmasi",
        _ => "boshqa",
    }
}

/// "2.000" -> "2", "1.500" -> "1.5"
pub fn qty(q: &rust_decimal::Decimal) -> String {
    q.normalize().to_string()
}

pub fn balance_line(balance: i64) -> String {
    if balance > 0 {
        format!("Joriy qarzingiz: <b>{}</b>", som(balance))
    } else if balance < 0 {
        format!("Ortiqcha to'lov: <b>{}</b>", som(-balance))
    } else {
        "Qarzingiz yo'q ✅".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(som(0), "0 so'm");
        assert_eq!(som(79000), "79 000 so'm");
        assert_eq!(som(12500000), "12 500 000 so'm");
        assert_eq!(group(-1500), "-1 500");
    }

    #[test]
    fn escapes_html() {
        assert_eq!(esc("<b>A&B</b>"), "&lt;b&gt;A&amp;B&lt;/b&gt;");
    }
}
