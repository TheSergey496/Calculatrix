//! The one rounding/formatting policy. Shown text is always valid input for `calc-parser`,
//! which is what makes chaining and copying lossless at the configured precision.

use calc_domain::Precision;

/// The one rounding policy. Ten significant-looking decimals by default; `precision` decides.
///
/// Magnitudes outside the human window use scientific notation with the same number of
/// decimal places in the mantissa. Trailing zeros are stripped, so `0.1+0.2` reads `0.3`.
/// Rounding is half-to-even, matching the platform formatter. Output is always valid input
/// for `calc-parser`, which is what makes chaining and copying lossless *at this precision*.
#[must_use]
pub fn format_real(value: f64, precision: Precision) -> String {
    if value.is_nan() {
        return "undefined".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-\u{221e}".to_string()
        } else {
            "\u{221e}".to_string()
        };
    }

    let places = usize::from(precision.decimals());
    let magnitude = value.abs();
    if magnitude > 0.0 && (magnitude >= 1e15 || magnitude < 1e-9) {
        let raw = format!("{value:.places$e}");
        if let Some((mantissa, exponent)) = raw.split_once('e') {
            let mantissa = trim_decimal_zeros(mantissa);
            let exponent: i32 = exponent.parse().unwrap_or(0);
            return format!("{mantissa}e{exponent}");
        }
        return raw;
    }

    let trimmed = trim_decimal_zeros(&format!("{value:.places$}"));
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed
    }
}

/// The value the user actually sees, as a number. Everything downstream — the stored answer,
/// the chained expression, the copied answer — uses this, so what is shown is what computes.
#[must_use]
pub fn round_real(value: f64, precision: Precision) -> f64 {
    format_real(value, precision)
        .parse::<f64>()
        .unwrap_or(value)
}

fn trim_decimal_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}
