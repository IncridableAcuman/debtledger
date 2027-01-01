use crate::error::{AppError, AppResult};

/// Normalise an Uzbek phone number to 998XXXXXXXXX. Accepts +998..., 998..., or 9-digit local.
pub fn phone(raw: &str) -> AppResult<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let normalized = match digits.len() {
        9 => format!("998{digits}"),
        12 if digits.starts_with("998") => digits,
        _ => return Err(AppError::bad("Telefon raqami noto'g'ri (masalan: +998 90 123 45 67)")),
    };
    Ok(normalized)
}

pub fn optional_phone(raw: Option<&str>) -> AppResult<Option<String>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => Ok(Some(phone(p)?)),
        None => Ok(None),
    }
}

pub fn required(value: &str, field: &str, max: usize) -> AppResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(AppError::bad(format!("{field} kiritilishi shart")));
    }
    if v.chars().count() > max {
        return Err(AppError::bad(format!("{field} juda uzun (maksimal {max} belgi)")));
    }
    Ok(v.to_string())
}

pub fn optional(value: Option<&str>, field: &str, max: usize) -> AppResult<Option<String>> {
    match value.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) if v.chars().count() > max => {
            Err(AppError::bad(format!("{field} juda uzun (maksimal {max} belgi)")))
        }
        Some(v) => Ok(Some(v.to_string())),
        None => Ok(None),
    }
}

pub fn password(p: &str) -> AppResult<()> {
    if p.chars().count() < 8 {
        return Err(AppError::bad("Parol kamida 8 belgidan iborat bo'lishi kerak"));
    }
    if p.len() > 128 {
        return Err(AppError::bad("Parol juda uzun"));
    }
    Ok(())
}

/// Max single amount: 10 billion so'm — guards against typos and overflow.
pub const MAX_AMOUNT: i64 = 10_000_000_000;

pub fn amount(a: i64) -> AppResult<i64> {
    if a <= 0 {
        return Err(AppError::bad("Summa musbat bo'lishi kerak"));
    }
    if a > MAX_AMOUNT {
        return Err(AppError::bad("Summa juda katta"));
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_normalization() {
        assert_eq!(phone("+998 90 123-45-67").unwrap(), "998901234567");
        assert_eq!(phone("901234567").unwrap(), "998901234567");
        assert!(phone("12345").is_err());
        assert!(phone("7901234567890").is_err());
    }

    #[test]
    fn amount_bounds() {
        assert!(amount(0).is_err());
        assert!(amount(-5).is_err());
        assert!(amount(MAX_AMOUNT + 1).is_err());
        assert_eq!(amount(79_000).unwrap(), 79_000);
    }
}
