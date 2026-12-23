use crate::error::{invalid, Result};

/// Converts a human decimal into a token's base units: `"1.50"` is `"1500000"` with 6 decimals.
///
/// Exact. Refuses a malformed amount, and more fractional digits than the token has: truncating
/// them would send a different amount than the caller wrote.
pub fn to_base_units(human: &str, decimals: u32) -> Result<String> {
    let text = human.trim();
    let (whole, frac) = match text.split_once('.') {
        Some((whole, frac)) if is_digits(frac) => (whole, frac),
        Some(_) => return invalid(format!("amount {human:?} is not a decimal number")),
        None => (text, ""),
    };
    if !is_digits(whole) {
        return invalid(format!("amount {human:?} is not a decimal number"));
    }
    let decimals = decimals as usize;
    if frac.len() > decimals {
        return invalid(format!(
            "amount {text} has {} decimal places, but this token has {decimals}",
            frac.len()
        ));
    }
    let digits = format!("{whole}{frac:0<decimals$}");
    let trimmed = digits.trim_start_matches('0');
    Ok(if trimmed.is_empty() { "0" } else { trimmed }.to_owned())
}

/// Converts base units into a human decimal: `"1500000"` is `"1.5"` with 6 decimals.
///
/// Trailing zeros are dropped. Anything but a non-negative integer is returned as it is.
pub fn format_amount(base: &str, decimals: u32) -> String {
    let text = base.trim();
    if !is_digits(text) {
        return base.to_owned();
    }
    let decimals = decimals as usize;
    let padded = format!("{text:0>width$}", width = decimals + 1);
    let (whole, frac) = padded.split_at(padded.len() - decimals);
    match frac.trim_end_matches('0') {
        "" => whole.to_owned(),
        frac => format!("{whole}.{frac}"),
    }
}

pub(crate) fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}
