use super::LocaleFormats;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FormatError {
    InvalidLocale,
    InvalidDate,
    InvalidCurrency,
    Unavailable,
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidLocale => "invalid locale tag",
            Self::InvalidDate => "invalid Gregorian date",
            Self::InvalidCurrency => "expected a currency with known minor units",
            Self::Unavailable => "formatting data unavailable",
        })
    }
}
impl std::error::Error for FormatError {}

/// Use a region-specific tag, such as `en-GB`, even if the catalog only has `en`.
pub struct Formats {
    #[cfg(not(target_arch = "wasm32"))]
    locale: icu_locale::Locale,
    #[cfg(target_arch = "wasm32")]
    locale: String,
    pub numbers: LocaleFormats,
}

impl Formats {
    pub fn new(tag: &str) -> Result<Self, FormatError> {
        #[cfg(not(target_arch = "wasm32"))]
        let locale = tag.parse().map_err(|_| FormatError::InvalidLocale)?;
        #[cfg(target_arch = "wasm32")]
        let locale = canonical_locale(tag).map_err(|_| FormatError::InvalidLocale)?;
        Ok(Self {
            locale,
            numbers: LocaleFormats::new(tag),
        })
    }

    /// A Gregorian calendar date with no clock or timezone conversion.
    #[cfg(feature = "dates")]
    pub fn date(&self, year: i32, month: u8, day: u8) -> Result<String, FormatError> {
        if !(1..=9999).contains(&year) {
            return Err(FormatError::InvalidDate);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use icu_calendar::{Date, Gregorian};
            use icu_datetime::{FixedCalendarDateTimeFormatter, fieldsets::YMD};
            let date =
                Date::try_new_gregorian(year, month, day).map_err(|_| FormatError::InvalidDate)?;
            let fmt = FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new(
                self.locale.clone().into(),
                YMD::medium(),
            )
            .map_err(|_| FormatError::Unavailable)?;
            Ok(fmt.format(&date).to_string())
        }
        #[cfg(target_arch = "wasm32")]
        date_label(&self.locale, year, month, day).map_err(|_| FormatError::InvalidDate)
    }

    /// Format signed minor units. For example, 1234 means USD 12.34, JPY 1234
    /// or KWD 1.234. No floating point or currency conversion is involved.
    #[cfg(feature = "currency")]
    pub fn currency(&self, minor: i64, code: &str) -> Result<String, FormatError> {
        let code = code.to_ascii_uppercase();
        let digits = iso_currency::Currency::from_code(&code)
            .and_then(|currency| currency.exponent())
            .ok_or(FormatError::InvalidCurrency)?;
        let mut amount = format!(
            "{:0width$}",
            minor.unsigned_abs(),
            width = digits as usize + 1
        );
        if digits > 0 {
            amount.insert(amount.len() - digits as usize, '.');
        }
        if minor < 0 {
            amount.insert(0, '-');
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use icu_experimental::dimension::currency::{
                CurrencyType, formatter::CurrencyFormatter,
            };
            let iso = code
                .parse::<CurrencyType>()
                .map_err(|_| FormatError::InvalidCurrency)?;
            let fmt = CurrencyFormatter::try_new_symbol(
                self.locale.clone().into(),
                iso,
                Default::default(),
            )
            .map_err(|_| FormatError::Unavailable)?;
            let value = amount.parse().map_err(|_| FormatError::Unavailable)?;
            Ok(fmt.format_fixed_decimal(&value).to_string())
        }
        #[cfg(target_arch = "wasm32")]
        money_label(&self.locale, &code, &amount, digits as u8)
            .map_err(|_| FormatError::Unavailable)
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(
    inline_js = "export function canonical_locale(tag) { return Intl.getCanonicalLocales(tag)[0] }"
)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn canonical_locale(tag: &str) -> Result<String, JsValue>;
}

#[cfg(all(target_arch = "wasm32", feature = "dates"))]
#[wasm_bindgen(inline_js = r#"
export function date_label(locale, year, month, day) {
    const date = new Date(0)
    date.setUTCFullYear(year, month - 1, day)
    if (date.getUTCFullYear() !== year || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day)
        throw new RangeError('Invalid date')
    return new Intl.DateTimeFormat(locale, {calendar: 'gregory', dateStyle: 'medium', timeZone: 'UTC'}).format(date)
}"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn date_label(locale: &str, year: i32, month: u8, day: u8) -> Result<String, JsValue>;
}

#[cfg(all(target_arch = "wasm32", feature = "currency"))]
#[wasm_bindgen(inline_js = r#"
export function money_label(locale, currency, amount, digits) {
    return new Intl.NumberFormat(locale, {
        style: 'currency', currency, minimumFractionDigits: digits, maximumFractionDigits: digits
    }).format(amount)
}"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn money_label(
        locale: &str,
        currency: &str,
        amount: &str,
        digits: u8,
    ) -> Result<String, JsValue>;
}

#[cfg(all(test, feature = "dates", feature = "currency"))]
mod tests {
    use super::*;

    #[test]
    fn region_and_calendar_rules() {
        let us = Formats::new("en-US").unwrap();
        let de = Formats::new("de-DE").unwrap();
        assert_eq!(us.numbers.integer(12345), "12,345");
        assert_eq!(de.numbers.decimal(12345.5, 2), "12.345,5");
        assert_eq!(us.date(2024, 2, 29).unwrap(), "Feb 29, 2024");
        assert_ne!(de.date(2024, 2, 29), us.date(2024, 2, 29));
        assert_eq!(us.date(2023, 2, 29), Err(FormatError::InvalidDate));
        assert!(Formats::new("invalid!").is_err());
    }

    #[test]
    fn money_is_exact_and_currency_controls_the_scale() {
        let us = Formats::new("en-US").unwrap();
        assert_eq!(us.currency(1234, "usd").unwrap(), "$12.34");
        assert_eq!(us.currency(-1, "USD").unwrap(), "-$0.01");
        assert!(us.currency(1234, "JPY").unwrap().ends_with("1,234"));
        assert!(us.currency(1234, "KWD").unwrap().ends_with("1.234"));
        assert_eq!(
            us.currency(i64::MAX, "USD").unwrap(),
            "$92,233,720,368,547,758.07"
        );
        assert_eq!(us.currency(10, "ZZZ"), Err(FormatError::InvalidCurrency));
        let de = Formats::new("de-DE").unwrap();
        assert!(de.currency(123456, "EUR").unwrap().starts_with("1.234,56"));
    }
}
