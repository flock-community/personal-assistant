//! Reads a Transaction file the user drops on the Finance page (ADR 0074): CAMT.053, or a CSV of a bank the assistant
//! has a CSV profile for. The format is detected from the bytes. A refusal names a line, a column or an element, never
//! a value from the file, because the file is Personal Data.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use pa_application::port::outbound::{
    FileRefusal, TransactionFile, TransactionFileFormat, TransactionFileReader,
};
use pa_domain::money::{TransactionFields, normalize_iban, parse_amount};
use quick_xml::Reader;
use quick_xml::events::Event;

/// The reader of every format the assistant knows.
pub struct TransactionFiles;

impl TransactionFileReader for TransactionFiles {
    fn read(&self, bytes: &[u8]) -> Result<TransactionFile, FileRefusal> {
        let text = decode(bytes);
        let text = text.trim_start_matches('\u{feff}');
        if text.trim_start().starts_with('<') {
            return read_camt053(text);
        }
        read_csv(text)
    }
}

/// UTF-8, or else Windows-1252, which older bank exports use.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

fn malformed(reason: impl Into<String>) -> FileRefusal {
    FileRefusal::Malformed(reason.into())
}

// --- CAMT.053 --------------------------------------------------------------------------------------------------------

/// One `Ntry` as it is read, before it is checked.
#[derive(Default)]
struct Entry {
    amount: Option<String>,
    currency: Option<String>,
    credit: Option<bool>,
    booked: Option<String>,
    value_date: Option<String>,
    account_servicer_reference: Option<String>,
    entry_reference: Option<String>,
    creditor_name: Option<String>,
    debtor_name: Option<String>,
    creditor_iban: Option<String>,
    debtor_iban: Option<String>,
    unstructured: Vec<String>,
    additional_info: Option<String>,
    bank_code: Option<String>,
}

/// Reads the entries of every statement (`Stmt`) of a bank-to-customer statement (`BkToCstmrStmt`), ignoring
/// namespaces, so the versions 02 to 13 of the format read alike.
fn read_camt053(text: &str) -> Result<TransactionFile, FileRefusal> {
    // Text is not trimmed piece by piece: the spaces around an entity reference belong to the value. A value is
    // trimmed whole when its element ends.
    let mut reader = Reader::from_str(text);
    let mut path: Vec<String> = Vec::new();
    let mut statement_found = false;
    let mut ibans: BTreeSet<String> = BTreeSet::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut entry: Option<Entry> = None;
    // Text of one element can come in pieces around an entity reference.
    let mut text_buffer = String::new();
    loop {
        let event = reader.read_event().map_err(|_| malformed("the XML is not well formed"))?;
        match event {
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_string();
                if name == "BkToCstmrStmt" {
                    statement_found = true;
                }
                if name == "Ntry" && parent(&path) == Some("Stmt") {
                    entry = Some(Entry::default());
                }
                if name == "Amt"
                    && parent(&path) == Some("Ntry")
                    && let Some(entry) = entry.as_mut()
                {
                    entry.currency = start.try_get_attribute("Ccy").ok().flatten().and_then(|a| {
                        a.normalized_value(quick_xml::XmlVersion::default()).ok().map(|v| v.into_owned())
                    });
                }
                path.push(name);
                text_buffer.clear();
            }
            Event::Text(content) => text_buffer.push_str(&content.xml10_content()),
            Event::CData(content) => text_buffer.push_str(&content),
            Event::GeneralRef(reference) => {
                if let Ok(Some(c)) = reference.resolve_char_ref() {
                    text_buffer.push(c);
                } else {
                    match reference.xml10_content().as_ref() {
                        "amp" => text_buffer.push('&'),
                        "lt" => text_buffer.push('<'),
                        "gt" => text_buffer.push('>'),
                        "quot" => text_buffer.push('"'),
                        "apos" => text_buffer.push('\''),
                        _ => {}
                    }
                }
            }
            Event::End(_) => {
                let value = text_buffer.trim().to_string();
                text_buffer.clear();
                let names: Vec<&str> = path.iter().map(String::as_str).collect();
                if let Some(entry) = entry.as_mut() {
                    take_entry_value(entry, &names, value.clone());
                } else if names.ends_with(&["Stmt", "Acct", "Id", "IBAN"]) && !value.is_empty() {
                    ibans.insert(normalize_iban(&value));
                }
                if names.last() == Some(&"Ntry") && parent(&path[..path.len() - 1]) == Some("Stmt") {
                    entries.extend(entry.take());
                }
                path.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !statement_found {
        return Err(FileRefusal::UnknownFormat);
    }
    if ibans.len() > 1 {
        return Err(FileRefusal::SeveralAccounts);
    }
    let bookings = entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| entry_fields(index + 1, entry))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TransactionFile { format: TransactionFileFormat::Camt053, iban: ibans.into_iter().next(), bookings })
}

fn parent(path: &[String]) -> Option<&str> {
    path.last().map(String::as_str)
}

/// Keeps the value of the element at `names` (from the root) for the entry it is in.
fn take_entry_value(entry: &mut Entry, names: &[&str], value: String) {
    if value.is_empty() {
        return;
    }
    let at = |tail: &[&str]| names.ends_with(tail);
    // The parts of an entry, from the `Ntry` down.
    let within = names.iter().position(|n| *n == "Ntry").map(|i| &names[i..]).unwrap_or(&[]);
    match within {
        ["Ntry", "Amt"] => entry.amount = Some(value),
        ["Ntry", "CdtDbtInd"] => entry.credit = Some(value == "CRDT"),
        ["Ntry", "BookgDt", "Dt" | "DtTm"] => entry.booked = Some(value),
        ["Ntry", "ValDt", "Dt" | "DtTm"] => entry.value_date = Some(value),
        ["Ntry", "AcctSvcrRef"] => entry.account_servicer_reference = Some(value),
        ["Ntry", "NtryRef"] => entry.entry_reference = Some(value),
        ["Ntry", "AddtlNtryInf"] => entry.additional_info = Some(value),
        ["Ntry", "BkTxCd", "Prtry", "Cd"] => entry.bank_code = Some(value),
        _ if within.starts_with(&["Ntry", "NtryDtls", "TxDtls"]) => {
            // The first party of each kind wins: a batch entry lists several transactions.
            if at(&["RltdPties", "Cdtr", "Nm"]) || at(&["RltdPties", "Cdtr", "Pty", "Nm"]) {
                entry.creditor_name.get_or_insert(value);
            } else if at(&["RltdPties", "Dbtr", "Nm"]) || at(&["RltdPties", "Dbtr", "Pty", "Nm"]) {
                entry.debtor_name.get_or_insert(value);
            } else if at(&["RltdPties", "CdtrAcct", "Id", "IBAN"]) {
                entry.creditor_iban.get_or_insert(value);
            } else if at(&["RltdPties", "DbtrAcct", "Id", "IBAN"]) {
                entry.debtor_iban.get_or_insert(value);
            } else if at(&["RmtInf", "Ustrd"]) {
                entry.unstructured.push(value);
            }
        }
        _ => {}
    }
}

fn entry_fields(number: usize, entry: Entry) -> Result<TransactionFields, FileRefusal> {
    let refuse = |element: &str| malformed(format!("entry {number}: `{element}` is missing or not valid"));
    let magnitude =
        entry.amount.as_deref().and_then(parse_amount).filter(|a| *a >= 0).ok_or_else(|| refuse("Amt"))?;
    let credit = entry.credit.ok_or_else(|| refuse("CdtDbtInd"))?;
    let booked = entry.booked.as_deref().and_then(camt_day).ok_or_else(|| refuse("BookgDt"))?;
    // Money in comes from the debtor; money out goes to the creditor.
    let (name, iban) = if credit {
        (entry.debtor_name, entry.debtor_iban)
    } else {
        (entry.creditor_name, entry.creditor_iban)
    };
    let description = if entry.unstructured.is_empty() {
        entry.additional_info.unwrap_or_default()
    } else {
        entry.unstructured.join(" ")
    };
    Ok(TransactionFields {
        booked,
        value_date: entry.value_date.as_deref().and_then(camt_day),
        amount_cents: if credit { magnitude } else { -magnitude },
        currency: entry.currency.unwrap_or_default().to_uppercase(),
        counterparty_name: name,
        counterparty_iban: iban.map(|i| normalize_iban(&i)),
        description,
        kind: entry.bank_code,
        balance_after_cents: None,
        bank_reference: entry.account_servicer_reference.or(entry.entry_reference),
    })
}

/// A `Dt` (`2026-11-03`) or the day of a `DtTm` (`2026-11-03T10:15:00+01:00`).
fn camt_day(text: &str) -> Option<NaiveDate> {
    text.get(..10)?.parse().ok()
}

// --- CSV -------------------------------------------------------------------------------------------------------------

/// How the CSV of one bank is read: the names its header gives each column, in lower case. A field with no names is
/// not in that bank's export. A new bank needs a new profile in `PROFILES`, and no new code.
pub struct CsvProfile {
    pub name: &'static str,
    pub date: &'static [&'static str],
    pub value_date: &'static [&'static str],
    pub amount: &'static [&'static str],
    /// A column that says whether the amount goes out, for a bank that writes every amount without a sign.
    pub direction: &'static [&'static str],
    /// The values of `direction` that mean money out, in lower case.
    pub out: &'static [&'static str],
    pub currency: &'static [&'static str],
    pub account: &'static [&'static str],
    pub counterparty_iban: &'static [&'static str],
    pub counterparty_name: &'static [&'static str],
    /// Every one of these columns the file has, joined with a space; at least one must be there.
    pub description: &'static [&'static str],
    pub kind: &'static [&'static str],
    pub balance: &'static [&'static str],
    /// The bank's own unique reference of a booking, which becomes its Transaction key.
    pub reference: &'static [&'static str],
    /// Columns that tell this bank's export apart from others with the same required ones.
    pub marks: &'static [&'static str],
}

const NONE: &[&str] = &[];

/// The CSV the bunq app exports.
pub const BUNQ: CsvProfile = CsvProfile {
    name: "bunq",
    date: &["date"],
    value_date: &["interest date"],
    amount: &["amount"],
    direction: NONE,
    out: NONE,
    currency: NONE,
    account: &["account"],
    counterparty_iban: &["counterparty"],
    counterparty_name: &["name"],
    description: &["description"],
    kind: NONE,
    balance: &["balance"],
    reference: NONE,
    marks: &["interest date", "counterparty"],
};

/// The CSV of ING in the Netherlands ("Af Bij" export): amounts without a sign, and a column that says "Af" or "Bij".
pub const ING: CsvProfile = CsvProfile {
    name: "ing",
    date: &["datum"],
    value_date: NONE,
    amount: &["bedrag (eur)"],
    direction: &["af bij"],
    out: &["af", "debit"],
    currency: NONE,
    account: &["rekening"],
    counterparty_iban: &["tegenrekening"],
    counterparty_name: &["naam / omschrijving"],
    description: &["mededelingen"],
    kind: &["mutatiesoort"],
    balance: &["saldo na mutatie"],
    reference: NONE,
    marks: &["af bij"],
};

/// The CSV of Rabobank: signed amounts, a sequence number for each booking, and up to three description columns.
pub const RABOBANK: CsvProfile = CsvProfile {
    name: "rabobank",
    date: &["datum"],
    value_date: &["rentedatum"],
    amount: &["bedrag"],
    direction: NONE,
    out: NONE,
    currency: &["munt"],
    account: &["iban/bban"],
    counterparty_iban: &["tegenrekening iban/bban"],
    counterparty_name: &["naam tegenpartij"],
    description: &["omschrijving-1", "omschrijving-2", "omschrijving-3"],
    kind: &["code"],
    balance: &["saldo na trn"],
    reference: &["volgnr"],
    marks: &["volgnr", "iban/bban"],
};

/// Every bank whose CSV the assistant reads. The columns were written from the banks' exports as we know them; each
/// profile's test file is made up in that shape, and a real export is the check. Banks not listed here read through
/// CAMT.053, which most banks in the EU export.
pub const PROFILES: &[&CsvProfile] = &[&BUNQ, &ING, &RABOBANK];

const DATE_FORMATS: &[&str] = &["%Y-%m-%d", "%d-%m-%Y", "%d/%m/%Y", "%Y/%m/%d", "%d.%m.%Y", "%Y%m%d"];

fn read_csv(text: &str) -> Result<TransactionFile, FileRefusal> {
    let first_line = text.lines().next().ok_or(FileRefusal::UnknownFormat)?;
    let delimiter =
        (*b";,\t").into_iter().max_by_key(|&d| first_line.matches(d as char).count()).unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let header: Vec<String> = reader
        .headers()
        .map_err(|_| FileRefusal::UnknownFormat)?
        .iter()
        .map(|h| h.trim().trim_matches('"').to_lowercase())
        .collect();
    let column = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));
    let profile = PROFILES
        .iter()
        .find(|p| {
            column(p.date).is_some()
                && column(p.amount).is_some()
                && p.description.iter().any(|d| column(&[d]).is_some())
                && p.marks.iter().all(|m| header.iter().any(|h| h == m))
        })
        .ok_or(FileRefusal::UnknownFormat)?;
    let date = column(profile.date).unwrap_or_default();
    let amount = column(profile.amount).unwrap_or_default();
    let descriptions: Vec<usize> = profile.description.iter().filter_map(|d| column(&[d])).collect();
    let mut ibans: BTreeSet<String> = BTreeSet::new();
    let mut bookings = Vec::new();
    for (index, record) in reader.records().enumerate() {
        // The header is line 1.
        let line = index + 2;
        let record = record.map_err(|_| malformed(format!("line {line} could not be read")))?;
        if record.iter().all(str::is_empty) {
            continue;
        }
        let cell =
            |at: Option<usize>| at.and_then(|i| record.get(i)).map(str::trim).filter(|v| !v.is_empty());
        let refuse = |name: &str| malformed(format!("line {line}: column `{name}` is missing or not valid"));
        let booked = cell(Some(date)).and_then(csv_day).ok_or_else(|| refuse(profile.date[0]))?;
        let mut amount_cents =
            cell(Some(amount)).and_then(parse_amount).ok_or_else(|| refuse(profile.amount[0]))?;
        if !profile.direction.is_empty() {
            let direction = cell(column(profile.direction))
                .map(str::to_lowercase)
                .ok_or_else(|| refuse(profile.direction[0]))?;
            if profile.out.contains(&direction.as_str()) {
                amount_cents = -amount_cents.abs();
            } else {
                amount_cents = amount_cents.abs();
            }
        }
        if let Some(account) = cell(column(profile.account)) {
            ibans.insert(normalize_iban(account));
        }
        let description: Vec<&str> = descriptions.iter().filter_map(|&at| cell(Some(at))).collect();
        bookings.push(TransactionFields {
            booked,
            value_date: cell(column(profile.value_date)).and_then(csv_day),
            amount_cents,
            // Empty when the export names no currency: the account's currency is meant.
            currency: cell(column(profile.currency)).map(str::to_uppercase).unwrap_or_default(),
            counterparty_name: cell(column(profile.counterparty_name)).map(String::from),
            counterparty_iban: cell(column(profile.counterparty_iban)).map(normalize_iban),
            description: description.join(" "),
            kind: cell(column(profile.kind)).map(String::from),
            balance_after_cents: cell(column(profile.balance)).and_then(parse_amount),
            bank_reference: cell(column(profile.reference)).map(String::from),
        });
    }
    if ibans.len() > 1 {
        return Err(FileRefusal::SeveralAccounts);
    }
    Ok(TransactionFile {
        format: TransactionFileFormat::Csv(profile.name),
        iban: ibans.into_iter().next(),
        bookings,
    })
}

fn csv_day(text: &str) -> Option<NaiveDate> {
    // A date with a time keeps its day.
    let day = text.split([' ', 'T']).next()?;
    DATE_FORMATS.iter().find_map(|format| NaiveDate::parse_from_str(day, format).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two profiles that both match one header would read a file by whichever comes first.
    #[test]
    fn no_two_profiles_have_the_same_name_or_could_read_each_others_header() {
        for (i, a) in PROFILES.iter().enumerate() {
            for b in &PROFILES[i + 1..] {
                assert_ne!(a.name, b.name);
                let header_of_a: Vec<&str> = [a.date, a.amount, a.description, a.marks, a.direction]
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect();
                let b_reads_it = b.marks.iter().all(|m| header_of_a.contains(m))
                    && b.date.iter().any(|d| header_of_a.contains(d))
                    && b.amount.iter().any(|d| header_of_a.contains(d));
                assert!(!b_reads_it, "{} could read a file of {}", b.name, a.name);
            }
        }
    }
}
