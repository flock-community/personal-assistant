//! The user's Money accounts and their Transactions (ADR 0074). They are Personal Data and never Facts: no Transaction
//! enters Recall, the Notebook or Backstory. Amounts are signed integers in minor units (cents); no float holds money.

use std::collections::HashMap;
use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest, Sha256};

use crate::model::MoneyAccountId;

/// What a Money account holds. A loan, a mortgage and a credit card hold debt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccountKind {
    Checking,
    Savings,
    Investments,
    Pension,
    Crypto,
    Property,
    Loan,
    Mortgage,
    CreditCard,
}

impl AccountKind {
    pub const ALL: [AccountKind; 9] = [
        Self::Checking,
        Self::Savings,
        Self::Investments,
        Self::Pension,
        Self::Crypto,
        Self::Property,
        Self::Loan,
        Self::Mortgage,
        Self::CreditCard,
    ];

    /// The name stored and sent on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Savings => "savings",
            Self::Investments => "investments",
            Self::Pension => "pension",
            Self::Crypto => "crypto",
            Self::Property => "property",
            Self::Loan => "loan",
            Self::Mortgage => "mortgage",
            Self::CreditCard => "credit-card",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    /// Its balance counts as negative in the Net worth.
    pub fn holds_debt(self) -> bool {
        matches!(self, Self::Loan | Self::Mortgage | Self::CreditCard)
    }
}

/// Where a Money account's data comes from. One account has exactly one, so a Transaction never arrives twice under
/// two keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AccountSource {
    /// Transaction files the user drops on the Finance page.
    TransactionFiles,
    /// The Extension with this id (ADR 0078).
    Extension(String),
    /// A Manual account: the user gives its Balance entries (ADR 0075).
    User,
}

impl AccountSource {
    const EXTENSION_PREFIX: &'static str = "extension:";

    /// The text stored for the source.
    pub fn encode(&self) -> String {
        match self {
            Self::TransactionFiles => "files".into(),
            Self::Extension(id) => format!("{}{id}", Self::EXTENSION_PREFIX),
            Self::User => "user".into(),
        }
    }

    pub fn decode(text: &str) -> Option<Self> {
        match text {
            "files" => Some(Self::TransactionFiles),
            "user" => Some(Self::User),
            other => other
                .strip_prefix(Self::EXTENSION_PREFIX)
                .filter(|id| !id.is_empty())
                .map(|id| Self::Extension(id.into())),
        }
    }
}

/// A place where the user holds money or debt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoneyAccount {
    pub id: MoneyAccountId,
    pub name: String,
    pub kind: AccountKind,
    /// An ISO 4217 code in upper case, such as `EUR`.
    pub currency: String,
    /// Upper case with no spaces, as `normalize_iban` makes it.
    pub iban: Option<String>,
    pub bank: Option<String>,
    pub source: AccountSource,
    /// The id of its counterpart at the Connector, for an account an Extension feeds (ADR 0078).
    pub external_id: Option<String>,
    /// The balance its Extension read last, in minor units.
    pub balance_cents: Option<i64>,
    /// When its newest data arrived: every answer from its Transactions says how fresh they are.
    pub data_arrived: Option<DateTime<Utc>>,
}

/// The user's setup of one Transactions Extension (ADR 0078): the same for every bank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankSyncSettings {
    /// The user's switch.
    pub on: bool,
    /// The user confirmed what the Extension reads.
    pub confirmed: bool,
    pub interval_minutes: u32,
}

impl BankSyncSettings {
    pub const DEFAULT_INTERVAL_MINUTES: u32 = 15;
    pub const INTERVAL_RANGE: std::ops::RangeInclusive<u32> = 5..=1440;
}

impl Default for BankSyncSettings {
    fn default() -> Self {
        Self { on: false, confirmed: false, interval_minutes: Self::DEFAULT_INTERVAL_MINUTES }
    }
}

/// One booking on a Money account, as it is kept.
#[derive(Clone, PartialEq, Eq)]
pub struct Transaction {
    pub account: MoneyAccountId,
    /// Unique within the account (see `keyed`).
    pub key: String,
    pub fields: TransactionFields,
}

/// What a Transaction file or an Extension says about one booking, before it has a Transaction key.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TransactionFields {
    pub booked: NaiveDate,
    pub value_date: Option<NaiveDate>,
    /// Signed: money out is negative.
    pub amount_cents: i64,
    pub currency: String,
    /// Text written by someone other than the user.
    pub counterparty_name: Option<String>,
    pub counterparty_iban: Option<String>,
    /// Text written by someone other than the user.
    pub description: String,
    /// The kind as the bank names it, such as `iDEAL` or `DBIT`.
    pub kind: Option<String>,
    pub balance_after_cents: Option<i64>,
    /// The bank's own reference for the booking, when it gives one: the CAMT.053 `AcctSvcrRef` or `NtryRef`, or the
    /// id an Extension reads.
    pub bank_reference: Option<String>,
}

// A Transaction is Personal Data: a derived Debug would put a description or a counterparty into a log line or a test
// failure message. Only the shape is shown.
impl fmt::Debug for TransactionFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransactionFields").field("booked", &self.booked).finish_non_exhaustive()
    }
}

impl fmt::Debug for Transaction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transaction")
            .field("account", &self.account)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Gives each booking of one file, or of one read of an Extension, its Transaction key, in the order given:
///
/// - `ref:` and the bank's reference, when the booking has one;
/// - otherwise `hash:`, a hash of the booking date, the amount, the currency, the counterparty IBAN and the
///   description, then `:` and the number of earlier bookings in the same batch with the same hash. Two equal payments
///   on one day keep two keys, and a second import of the same days gives the same keys again.
pub fn keyed(account: MoneyAccountId, bookings: Vec<TransactionFields>) -> Vec<Transaction> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    bookings
        .into_iter()
        .map(|fields| {
            let key = match fields.bank_reference.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
                Some(reference) => format!("ref:{reference}"),
                None => {
                    let hash = booking_hash(&fields);
                    let count = seen.entry(hash.clone()).or_default();
                    let key = format!("hash:{hash}:{count}");
                    *count += 1;
                    key
                }
            };
            Transaction { account, key, fields }
        })
        .collect()
}

fn booking_hash(fields: &TransactionFields) -> String {
    let mut hasher = Sha256::new();
    for part in [
        fields.booked.to_string(),
        fields.amount_cents.to_string(),
        fields.currency.to_uppercase(),
        fields.counterparty_iban.as_deref().map(normalize_iban).unwrap_or_default(),
        fields.description.split_whitespace().collect::<Vec<_>>().join(" "),
    ] {
        hasher.update(part.as_bytes());
        // A separator no field holds, so ("ab", "c") and ("a", "bc") hash apart.
        hasher.update([0x1f]);
    }
    hasher.finalize().iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// An IBAN in upper case with no spaces.
pub fn normalize_iban(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase()
}

/// An ISO 4217 code: three ASCII letters, returned in upper case.
pub fn currency_code(text: &str) -> Option<String> {
    let code = text.trim().to_uppercase();
    (code.len() == 3 && code.chars().all(|c| c.is_ascii_uppercase())).then_some(code)
}

/// A decimal amount as minor units (two decimals), with either `.` or `,` as the decimal sign and the other one, a
/// space or `'` between thousands: `-1.234,56`, `1,234.56`, `12.5`, `+3`, `-0,99`. None for anything else, and for an
/// amount with more than two decimals, which would need rounding.
pub fn parse_amount(text: &str) -> Option<i64> {
    let text: String = text.trim().chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\'')).collect();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(&text)),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    // The decimal sign is the last `.` or `,` when one to two digits follow it and it is the only one of its kind;
    // every other sign separates thousands.
    let decimal_at = digits.rfind(['.', ',']).filter(|&at| {
        let sign = digits.as_bytes()[at] as char;
        let after = digits.len() - at - 1;
        (1..=2).contains(&after) && digits.matches(sign).count() == 1
    });
    let (whole, fraction) = match decimal_at {
        Some(at) => (&digits[..at], &digits[at + 1..]),
        None => (digits, ""),
    };
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let units: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let cents: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.parse().ok()?,
    };
    let total = units.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -total } else { total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn booking(day: u32, cents: i64, description: &str) -> TransactionFields {
        TransactionFields {
            booked: NaiveDate::from_ymd_opt(2026, 11, day).unwrap(),
            amount_cents: cents,
            currency: "EUR".into(),
            description: description.into(),
            ..TransactionFields::default()
        }
    }

    #[test]
    fn amounts_read_with_either_decimal_sign() {
        assert_eq!(parse_amount("-1.234,56"), Some(-123_456));
        assert_eq!(parse_amount("1,234.56"), Some(123_456));
        assert_eq!(parse_amount("12.5"), Some(1250));
        assert_eq!(parse_amount("+3"), Some(300));
        assert_eq!(parse_amount("-0,99"), Some(-99));
        assert_eq!(parse_amount("1.234"), Some(123_400));
        assert_eq!(parse_amount("1 234,00"), Some(123_400));
        assert_eq!(parse_amount("0.001"), Some(100), "three digits after a sign separate thousands");
        assert_eq!(parse_amount(""), None);
        assert_eq!(parse_amount("12 EUR"), None);
        assert_eq!(parse_amount("-"), None);
    }

    #[test]
    fn a_bank_reference_is_the_key() {
        let mut fields = booking(3, -450, "Coffee");
        fields.bank_reference = Some(" 2026110300001 ".into());
        let keyed = keyed(MoneyAccountId::mint(), vec![fields]);
        assert_eq!(keyed[0].key, "ref:2026110300001");
    }

    #[test]
    fn two_equal_payments_keep_two_keys_and_a_second_read_gives_the_same_keys() {
        let account = MoneyAccountId::mint();
        let file =
            || vec![booking(3, -450, "Coffee"), booking(3, -450, "Coffee"), booking(4, -450, "Coffee")];
        let first: Vec<String> = keyed(account, file()).into_iter().map(|t| t.key).collect();
        let again: Vec<String> = keyed(account, file()).into_iter().map(|t| t.key).collect();
        assert_eq!(first, again);
        assert_ne!(first[0], first[1]);
        assert!(first[0].ends_with(":0") && first[1].ends_with(":1") && first[2].ends_with(":0"));
    }

    #[test]
    fn spacing_in_a_description_or_an_iban_does_not_change_the_key() {
        let account = MoneyAccountId::mint();
        let mut a = booking(3, -450, "Albert  Heijn 1234");
        a.counterparty_iban = Some("nl91 abna 0417 1643 00".into());
        let mut b = booking(3, -450, "Albert Heijn 1234");
        b.counterparty_iban = Some("NL91ABNA0417164300".into());
        assert_eq!(keyed(account, vec![a])[0].key, keyed(account, vec![b])[0].key);
    }

    #[test]
    fn a_source_survives_its_encoding() {
        for source in
            [AccountSource::TransactionFiles, AccountSource::User, AccountSource::Extension("acme".into())]
        {
            assert_eq!(AccountSource::decode(&source.encode()), Some(source));
        }
        assert_eq!(AccountSource::decode("extension:"), None);
        assert_eq!(AccountSource::decode("bank"), None);
    }

    #[test]
    fn a_kind_survives_its_name() {
        for kind in AccountKind::ALL {
            assert_eq!(AccountKind::parse(kind.as_str()), Some(kind));
        }
        assert!(AccountKind::Mortgage.holds_debt());
        assert!(!AccountKind::Savings.holds_debt());
    }

    #[test]
    fn a_debug_line_holds_no_description() {
        let line = format!("{:?}", keyed(MoneyAccountId::mint(), vec![booking(3, -450, "Secret shop")]));
        assert!(!line.contains("Secret"), "{line}");
    }
}
