//! Helper format tampilan: Rupiah dan tanggal.

/// `1250000` menjadi `Rp 1.250.000`, dan `-50000` menjadi `-Rp 50.000`.
pub fn rupiah(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    if amount < 0 { format!("-Rp {grouped}") } else { format!("Rp {grouped}") }
}

/// `2026-12-01` menjadi `01/12/2026`.
pub fn tanggal(date: &str) -> String {
    match date.split('-').collect::<Vec<_>>().as_slice() {
        [year, month, day] => format!("{day}/{month}/{year}"),
        _ => date.to_owned(),
    }
}

/// Apakah teks berformat tanggal `YYYY-MM-DD` yang masuk akal.
pub fn is_valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |range: std::ops::Range<usize>| date.get(range).and_then(|part| part.parse::<u32>().ok());
    matches!(
        (number(0..4), number(5..7), number(8..10)),
        (Some(year), Some(month), Some(day)) if year >= 1900 && (1..=12).contains(&month) && (1..=31).contains(&day)
    )
}

/// Teks yang sudah di-trim, atau `None` bila kosong.
pub fn filled(value: Option<String>) -> Option<String> {
    value.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Alamat kembali yang aman untuk redirect: hanya path di aplikasi ini (diawali satu `/`).
/// Alamat lain, misalnya `https://situs-lain` atau `//situs-lain`, diganti dengan `/`
/// agar parameter `back` tidak bisa dipakai untuk mengarahkan user ke luar (open redirect).
pub fn safe_return_url(back: Option<&str>) -> String {
    match back {
        Some(url)
            if url.starts_with('/')
                && !url.starts_with("//")
                && !url.contains('\\')
                && !url.chars().any(char::is_control)
                && url.len() <= 2000 =>
        {
            url.to_owned()
        }
        _ => "/".to_owned(),
    }
}
