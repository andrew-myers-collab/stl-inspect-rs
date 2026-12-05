//! Number text in the style of C `%.9g`, the format the original prints.
//!
//! Rust has no `%g`, so this module builds it from `{:e}` and `{:.N}`.

/// Format with 9 significant digits, trailing zeros removed, `-0` printed as `0`.
pub fn num(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    // The exponent after rounding to 9 significant digits picks the style.
    let sci = format!("{:.8e}", x);
    let epos = match sci.find('e') {
        Some(p) => p,
        None => return sci,
    };
    let exp: i32 = sci[epos + 1..].parse().unwrap_or(0);
    if exp < -4 || exp >= 9 {
        let mant = strip_zeros(&sci[..epos]);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", mant, sign, exp.abs())
    } else {
        let decimals = (8 - exp) as usize;
        strip_zeros(&format!("{:.*}", decimals, x))
    }
}

/// JSON number: `null` for NaN and infinity.
pub fn jnum(x: f64) -> String {
    if x.is_finite() {
        num(x)
    } else {
        "null".to_string()
    }
}

fn strip_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_c_percent_g_with_9_digits() {
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(10.0), "10");
        assert_eq!(num(600.0), "600");
        assert_eq!(num(1000.0 / 3.0), "333.333333");
        assert_eq!(num(200.0_f64.sqrt()), "14.1421356");
        assert_eq!(num(86.0_f64.sqrt()), "9.2736185");
        assert_eq!(num(1.0 / 25.4), "0.0393700787");
        assert_eq!(num(-2.5), "-2.5");
        assert_eq!(num(123456789.0), "123456789");
        assert_eq!(num(1234567890.0), "1.23456789e+09");
        assert_eq!(num(1e16), "1e+16");
        assert_eq!(num(1e-5), "1e-05");
        assert_eq!(num(0.0001), "0.0001");
        assert_eq!(jnum(f64::NAN), "null");
        assert_eq!(jnum(25.4), "25.4");
    }
}
