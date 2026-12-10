//! Formats, checks and calculations of text fields and dropdowns (Prepare form, ADR 0041):
//! read from, and written as, the `AF…` calls Acrobat writes in a field's format,
//! keystroke, validate and calculate scripts (`/AA /F`, `/K`, `/V`, `/C`), so Acrobat's own
//! Format, Validate and Calculate tabs show what Lectrix made, and the form's calculation
//! order (`/AcroForm /CO`) kept in step. Anything else in those scripts is a custom script,
//! shown and kept as it is.

use mupdf::pdf::{PdfDocument, PdfObject};

use super::tree::remove_ref;
use super::{acro_form, field_of, full_name, name_of, object_number, text_of, widgets_of};
use crate::error::{Error, Result};
use crate::objects;

/// Where a number's currency symbol goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CurrencyPlace {
    #[default]
    Before,
    BeforeSpace,
    After,
    AfterSpace,
}

/// A number format (`AFNumber_Format`).
#[derive(Debug, Clone, PartialEq)]
pub struct NumberFormat {
    /// Digits after the decimal mark, 0 to 10.
    pub decimals: u8,
    /// Acrobat's separator style: 0 "1,234.56", 1 "1234.56", 2 "1.234,56", 3 "1234,56",
    /// 4 "1'234.56".
    pub separator: u8,
    /// Negative numbers in parentheses.
    pub parentheses: bool,
    /// Negative numbers in red.
    pub red: bool,
    /// The currency symbol, empty for none.
    pub currency: String,
    pub currency_place: CurrencyPlace,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat {
            decimals: 2,
            separator: 0,
            parentheses: false,
            red: false,
            currency: String::new(),
            currency_place: CurrencyPlace::Before,
        }
    }
}

/// One of Acrobat's special formats (`AFSpecial_Format`), or an arbitrary mask
/// (`AFSpecial_KeystrokeEx`: 9 a digit, A a letter, O a letter or digit, X any character,
/// anything else itself).
#[derive(Debug, Clone, PartialEq)]
pub enum SpecialFormat {
    ZipCode,
    ZipCode4,
    Phone,
    Ssn,
    Mask(String),
}

/// How a field shows its value, and what it accepts as typed.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldFormat {
    #[default]
    None,
    Number(NumberFormat),
    Percent {
        decimals: u8,
        separator: u8,
    },
    /// A date format ("mm/dd/yyyy", `AFDate_FormatEx`).
    Date(String),
    /// A time format ("HH:MM", `AFTime_FormatEx`).
    Time(String),
    Special(SpecialFormat),
    /// Scripts of the field's own, either empty.
    Custom {
        format: String,
        keystroke: String,
    },
}

/// What a field checks a value against after it is typed.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldValidation {
    #[default]
    None,
    /// At least `min` and at most `max`, each when given (`AFRange_Validate`).
    Range {
        min: Option<f64>,
        max: Option<f64>,
    },
    Custom(String),
}

/// What a simple calculation does with the values of the fields it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcOp {
    Sum,
    Product,
    Average,
    Min,
    Max,
}

impl CalcOp {
    fn code(self) -> &'static str {
        match self {
            CalcOp::Sum => "SUM",
            CalcOp::Product => "PRD",
            CalcOp::Average => "AVG",
            CalcOp::Min => "MIN",
            CalcOp::Max => "MAX",
        }
    }

    fn of(code: &str) -> Option<CalcOp> {
        Some(match code {
            "SUM" => CalcOp::Sum,
            "PRD" => CalcOp::Product,
            "AVG" => CalcOp::Average,
            "MIN" => CalcOp::Min,
            "MAX" => CalcOp::Max,
            _ => return None,
        })
    }
}

/// How a field's value is calculated from others'.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldCalculation {
    #[default]
    None,
    /// The sum, product… of the values of the fields named (`AFSimple_Calculate`).
    Simple {
        op: CalcOp,
        fields: Vec<String>,
    },
    /// Acrobat's simplified field notation ("Price * Quantity").
    Notation(String),
    Custom(String),
}

/// Acrobat's four time formats, by `AFTime_Format`'s index.
pub const TIME_FORMATS: [&str; 4] = ["HH:MM", "h:MM tt", "HH:MM:ss", "h:MM:ss tt"];

/// Acrobat's old date formats, by `AFDate_Format`'s index.
const OLD_DATE_FORMATS: [&str; 14] = [
    "m/d",
    "m/d/yy",
    "mm/dd/yy",
    "mm/yy",
    "d-mmm",
    "d-mmm-yy",
    "dd-mmm-yy",
    "yy-mm-dd",
    "mmm-yy",
    "mmmm-yy",
    "mmm d, yyyy",
    "mmmm d, yyyy",
    "m/d/yy h:MM tt",
    "m/d/yy HH:MM",
];

/// The markers around simplified field notation in a calculate script, as Acrobat writes
/// them.
const NOTATION_START: &str = "/** BVCALC ";
const NOTATION_END: &str = " EVCALC **/";

// ----- reading JavaScript calls -----

/// An argument of a call, as far as Lectrix reads it.
#[derive(Debug, Clone, PartialEq)]
enum Arg {
    Str(String),
    Num(f64),
    Bool(bool),
    List(Vec<Arg>),
}

impl Arg {
    fn num(&self) -> Option<f64> {
        match self {
            Arg::Num(n) => Some(*n),
            Arg::Str(s) => s.trim().parse().ok(),
            Arg::Bool(b) => Some(f64::from(u8::from(*b))),
            Arg::List(_) => None,
        }
    }

    fn small(&self, max: u8) -> Option<u8> {
        let n = self.num()?;
        (n.fract() == 0.0 && (0.0..=f64::from(max)).contains(&n)).then_some(n as u8)
    }

    fn truth(&self) -> Option<bool> {
        match self {
            Arg::Bool(b) => Some(*b),
            Arg::Num(n) => Some(*n != 0.0),
            Arg::Str(s) => Some(!s.is_empty()),
            Arg::List(_) => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Arg::Str(s) => Some(s),
            _ => None,
        }
    }
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Lexer<'_> {
    fn skip_space(&mut self) {
        while self.chars.peek().is_some_and(|c| c.is_whitespace()) {
            self.chars.next();
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip_space();
        if self.chars.peek() == Some(&c) {
            self.chars.next();
            true
        } else {
            false
        }
    }

    fn word(&mut self) -> String {
        self.skip_space();
        let mut out = String::new();
        while let Some(&c) = self.chars.peek() {
            if c.is_alphanumeric() || c == '_' || c == '$' || c == '.' || c == '-' || c == '+' {
                out.push(c);
                self.chars.next();
            } else {
                break;
            }
        }
        out
    }

    fn string(&mut self, quote: char) -> Option<String> {
        let mut out = String::new();
        loop {
            let c = self.chars.next()?;
            if c == quote {
                return Some(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            let e = self.chars.next()?;
            match e {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'v' => out.push('\u{b}'),
                '0' => out.push('\0'),
                'u' | 'x' => {
                    let len = if e == 'u' { 4 } else { 2 };
                    let hex: String = (0..len).filter_map(|_| self.chars.next()).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                '\n' => {}
                other => out.push(other),
            }
        }
    }

    /// The arguments up to `close`, which the opening bracket came before.
    fn args(&mut self, close: char) -> Option<Vec<Arg>> {
        let mut out = Vec::new();
        if self.eat(close) {
            return Some(out);
        }
        loop {
            out.push(self.arg()?);
            if self.eat(close) {
                return Some(out);
            }
            if !self.eat(',') {
                return None;
            }
        }
    }

    fn arg(&mut self) -> Option<Arg> {
        self.skip_space();
        match *self.chars.peek()? {
            q @ ('"' | '\'') => {
                self.chars.next();
                self.string(q).map(Arg::Str)
            }
            '[' => {
                self.chars.next();
                self.args(']').map(Arg::List)
            }
            _ => {
                let word = self.word();
                match word.as_str() {
                    "true" => Some(Arg::Bool(true)),
                    "false" => Some(Arg::Bool(false)),
                    "new" => {
                        if self.word() != "Array" || !self.eat('(') {
                            return None;
                        }
                        self.args(')').map(Arg::List)
                    }
                    _ => word
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .map(Arg::Num),
                }
            }
        }
    }
}

/// `code` read as one call of a function, `Name(args);` and nothing else: its name and
/// arguments, or `None`.
fn single_call(code: &str) -> Option<(String, Vec<Arg>)> {
    let mut lexer = Lexer {
        chars: code.chars().peekable(),
    };
    lexer.skip_space();
    let mut name = String::new();
    while let Some(&c) = lexer.chars.peek() {
        if c.is_ascii_alphanumeric() || c == '_' {
            name.push(c);
            lexer.chars.next();
        } else {
            break;
        }
    }
    if name.is_empty() || !lexer.eat('(') {
        return None;
    }
    let args = lexer.args(')')?;
    lexer.eat(';');
    lexer.skip_space();
    lexer.chars.next().is_none().then_some((name, args))
}

// ----- writing JavaScript -----

/// `s` as a JavaScript string literal in double quotes; with `escape_all`, every character
/// but a space as `\uXXXX`, as Acrobat writes currency symbols.
fn js_string(s: &str, escape_all: bool) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            ' ' => out.push(' '),
            _ if escape_all => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number as a JavaScript literal: "100", "0.5".
fn js_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

// ----- a field's scripts -----

/// The JavaScript of the field's trigger `key` (`F`, `K`, `V`, `C`): on the field, else on
/// the widget, else inherited from the nodes above the field.
fn script(widget: &PdfObject, key: &str) -> Result<Option<String>> {
    let field = field_of(widget)?;
    for node in [&field, widget] {
        if let Some(code) = trigger_script(node.get_dict("AA")?.as_ref(), key)? {
            return Ok(Some(code));
        }
    }
    trigger_script(field.get_dict_inheritable("AA")?.as_ref(), key)
}

fn trigger_script(aa: Option<&PdfObject>, key: &str) -> Result<Option<String>> {
    let Some(aa) = aa else { return Ok(None) };
    if !aa.is_dict()? {
        return Ok(None);
    }
    let Some(action) = aa.get_dict(key)? else {
        return Ok(None);
    };
    if !action.is_dict()? || name_of(&action, "S")?.as_deref() != Some(b"JavaScript") {
        return Ok(None);
    }
    Ok(match action.get_dict("JS")? {
        Some(js) => text_of(&js)?.filter(|t| !t.trim().is_empty()),
        None => None,
    })
}

/// Sets the field's trigger `key` to run `code`, or takes it out (`None`). Written on the
/// field, where Acrobat writes these triggers; the same trigger on a widget of its own,
/// which would hide the field's from MuPDF, goes.
fn set_script(doc: &PdfDocument, widget: &PdfObject, key: &str, code: Option<&str>) -> Result<()> {
    let mut field = field_of(widget)?;
    let field_num = object_number(&field)?;
    for w in widgets_of(&field)? {
        if object_number(&w)? == field_num && field_num.is_some() {
            continue;
        }
        let mut w = w;
        if let Some(mut aa) = w.get_dict("AA")?
            && aa.is_dict()?
            && aa.get_dict(key)?.is_some()
        {
            aa.dict_delete(key)?;
            if aa.dict_len()? == 0 {
                w.dict_delete("AA")?;
            }
        }
    }
    match code {
        Some(code) => {
            let mut aa = objects::child_dict(doc, &mut field, "AA")?;
            let mut action = doc.new_dict()?;
            action.dict_put("S", PdfObject::new_name("JavaScript")?)?;
            action.dict_put("JS", objects::text_string(doc, code)?)?;
            aa.dict_put(key, action)?;
        }
        None => {
            if let Some(mut aa) = field.get_dict("AA")?
                && aa.is_dict()?
            {
                if aa.get_dict(key)?.is_some() {
                    aa.dict_delete(key)?;
                }
                if aa.dict_len()? == 0 {
                    field.dict_delete("AA")?;
                }
            }
        }
    }
    Ok(())
}

/// What a field's scripts make of it: its format, validation and calculation.
pub fn read(widget: &PdfObject) -> Result<(FieldFormat, FieldValidation, FieldCalculation)> {
    let format = read_format(
        script(widget, "F")?.as_deref(),
        script(widget, "K")?.as_deref(),
    );
    let validation = read_validation(script(widget, "V")?.as_deref());
    let calculation = read_calculation(script(widget, "C")?.as_deref());
    Ok((format, validation, calculation))
}

fn read_format(f: Option<&str>, k: Option<&str>) -> FieldFormat {
    if f.is_none() && k.is_none() {
        return FieldFormat::None;
    }
    let custom = || FieldFormat::Custom {
        format: f.unwrap_or_default().to_owned(),
        keystroke: k.unwrap_or_default().to_owned(),
    };
    let fc = f.and_then(single_call);
    let kc = k.and_then(single_call);
    // The keystroke script is the format's own (any arguments) or none.
    let keyed = |names: &[&str]| match (k, &kc) {
        (None, _) => true,
        (Some(_), Some((n, _))) => names.contains(&n.as_str()),
        _ => false,
    };
    let Some((name, args)) = fc else {
        // A mask is a keystroke script alone.
        if f.is_none()
            && let Some((name, args)) = &kc
            && name == "AFSpecial_KeystrokeEx"
            && let [mask] = args.as_slice()
            && let Some(mask) = mask.text()
        {
            return FieldFormat::Special(SpecialFormat::Mask(mask.to_owned()));
        }
        return custom();
    };
    let read = match name.as_str() {
        "AFNumber_Format" if keyed(&["AFNumber_Keystroke"]) => number_format(&args),
        "AFPercent_Format" if keyed(&["AFPercent_Keystroke"]) => match args.as_slice() {
            [d, s, ..] => {
                d.small(10)
                    .zip(s.small(4))
                    .map(|(decimals, separator)| FieldFormat::Percent {
                        decimals,
                        separator,
                    })
            }
            _ => None,
        },
        "AFDate_FormatEx" if keyed(&["AFDate_KeystrokeEx", "AFDate_Keystroke"]) => {
            match args.as_slice() {
                [fmt] => fmt
                    .text()
                    .filter(|t| !t.is_empty())
                    .map(|t| FieldFormat::Date(t.to_owned())),
                _ => None,
            }
        }
        "AFDate_Format" if keyed(&["AFDate_KeystrokeEx", "AFDate_Keystroke"]) => {
            match args.as_slice() {
                [i] => i
                    .small(13)
                    .map(|i| FieldFormat::Date(OLD_DATE_FORMATS[usize::from(i)].to_owned())),
                _ => None,
            }
        }
        "AFTime_FormatEx" if keyed(&["AFTime_Keystroke", "AFTime_KeystrokeEx"]) => {
            match args.as_slice() {
                [fmt] => fmt
                    .text()
                    .filter(|t| !t.is_empty())
                    .map(|t| FieldFormat::Time(t.to_owned())),
                _ => None,
            }
        }
        "AFTime_Format" if keyed(&["AFTime_Keystroke", "AFTime_KeystrokeEx"]) => {
            match args.as_slice() {
                [i] => i
                    .small(3)
                    .map(|i| FieldFormat::Time(TIME_FORMATS[usize::from(i)].to_owned())),
                _ => None,
            }
        }
        "AFSpecial_Format" if keyed(&["AFSpecial_Keystroke"]) => match args.as_slice() {
            [i] => i.small(3).map(|i| {
                FieldFormat::Special(match i {
                    0 => SpecialFormat::ZipCode,
                    1 => SpecialFormat::ZipCode4,
                    2 => SpecialFormat::Phone,
                    _ => SpecialFormat::Ssn,
                })
            }),
            _ => None,
        },
        _ => None,
    };
    read.unwrap_or_else(custom)
}

fn number_format(args: &[Arg]) -> Option<FieldFormat> {
    let [decimals, separator, negative, _style, currency, before, ..] = args else {
        return None;
    };
    let negative = negative.small(3)?;
    let before = before.truth()?;
    let raw = currency.text()?;
    let symbol = raw.trim();
    let spaced = symbol.len() != raw.len() && !symbol.is_empty();
    Some(FieldFormat::Number(NumberFormat {
        decimals: decimals.small(10)?,
        separator: separator.small(4)?,
        parentheses: negative >= 2,
        red: negative % 2 == 1,
        currency: symbol.to_owned(),
        currency_place: match (before, spaced) {
            (true, false) => CurrencyPlace::Before,
            (true, true) => CurrencyPlace::BeforeSpace,
            (false, false) => CurrencyPlace::After,
            (false, true) => CurrencyPlace::AfterSpace,
        },
    }))
}

fn read_validation(v: Option<&str>) -> FieldValidation {
    let Some(v) = v else {
        return FieldValidation::None;
    };
    if let Some((name, args)) = single_call(v)
        && name == "AFRange_Validate"
        && let [lo_on, lo, hi_on, hi] = args.as_slice()
        && let (Some(lo_on), Some(hi_on)) = (lo_on.truth(), hi_on.truth())
    {
        let bound = |on: bool, n: &Arg| if on { n.num() } else { Some(0.0) };
        if let (Some(min), Some(max)) = (bound(lo_on, lo), bound(hi_on, hi)) {
            return FieldValidation::Range {
                min: lo_on.then_some(min),
                max: hi_on.then_some(max),
            };
        }
    }
    FieldValidation::Custom(v.to_owned())
}

fn read_calculation(c: Option<&str>) -> FieldCalculation {
    let Some(c) = c else {
        return FieldCalculation::None;
    };
    if let Some(start) = c.find(NOTATION_START.trim_end())
        && let Some(len) = c[start..].find(NOTATION_END.trim_start())
    {
        let inner = &c[start + NOTATION_START.trim_end().len()..start + len];
        return FieldCalculation::Notation(inner.trim().to_owned());
    }
    if let Some((name, args)) = single_call(c)
        && name == "AFSimple_Calculate"
        && let [op, fields] = args.as_slice()
        && let Some(op) = op.text().and_then(CalcOp::of)
    {
        let names: Option<Vec<String>> = match fields {
            Arg::List(items) => items.iter().map(|i| i.text().map(str::to_owned)).collect(),
            // Acrobat's list in a string: names separated by commas.
            Arg::Str(s) => Some(
                s.split(',')
                    .map(|n| n.trim().to_owned())
                    .filter(|n| !n.is_empty())
                    .collect(),
            ),
            _ => None,
        };
        if let Some(fields) = names {
            return FieldCalculation::Simple { op, fields };
        }
    }
    FieldCalculation::Custom(c.to_owned())
}

// ----- writing -----

/// The format and keystroke scripts of a format, as Acrobat writes them.
fn format_scripts(format: &FieldFormat) -> Result<(Option<String>, Option<String>)> {
    let both = |f: String, k: String| Ok((Some(f), Some(k)));
    match format {
        FieldFormat::None => Ok((None, None)),
        FieldFormat::Number(n) => {
            if n.decimals > 10 || n.separator > 4 {
                return Err(Error::InvalidArgument("not a number format".into()));
            }
            let negative = u8::from(n.parentheses) * 2 + u8::from(n.red);
            let symbol = n.currency.trim();
            let (currency, before) = if symbol.is_empty() {
                (String::new(), true)
            } else {
                match n.currency_place {
                    CurrencyPlace::Before => (symbol.to_owned(), true),
                    CurrencyPlace::BeforeSpace => (format!("{symbol} "), true),
                    CurrencyPlace::After => (symbol.to_owned(), false),
                    CurrencyPlace::AfterSpace => (format!(" {symbol}"), false),
                }
            };
            let args = format!(
                "({}, {}, {negative}, 0, {}, {before});",
                n.decimals,
                n.separator,
                js_string(&currency, true)
            );
            both(
                format!("AFNumber_Format{args}"),
                format!("AFNumber_Keystroke{args}"),
            )
        }
        FieldFormat::Percent {
            decimals,
            separator,
        } => {
            if *decimals > 10 || *separator > 4 {
                return Err(Error::InvalidArgument("not a percentage format".into()));
            }
            let args = format!("({decimals}, {separator});");
            both(
                format!("AFPercent_Format{args}"),
                format!("AFPercent_Keystroke{args}"),
            )
        }
        FieldFormat::Date(f) => {
            let f = f.trim();
            if f.is_empty() {
                return Err(Error::InvalidArgument(
                    "a date format needs some text".into(),
                ));
            }
            let quoted = js_string(f, false);
            both(
                format!("AFDate_FormatEx({quoted});"),
                format!("AFDate_KeystrokeEx({quoted});"),
            )
        }
        FieldFormat::Time(f) => {
            let f = f.trim();
            if f.is_empty() {
                return Err(Error::InvalidArgument(
                    "a time format needs some text".into(),
                ));
            }
            let index = TIME_FORMATS.iter().position(|t| *t == f).unwrap_or(0);
            both(
                format!("AFTime_FormatEx({});", js_string(f, false)),
                format!("AFTime_Keystroke({index});"),
            )
        }
        // An empty mask takes anything (it is typed after it is picked).
        FieldFormat::Special(SpecialFormat::Mask(mask)) => Ok((
            None,
            Some(format!(
                "AFSpecial_KeystrokeEx({});",
                js_string(mask, false)
            )),
        )),
        FieldFormat::Special(s) => {
            let index = match s {
                SpecialFormat::ZipCode => 0,
                SpecialFormat::ZipCode4 => 1,
                SpecialFormat::Phone => 2,
                _ => 3,
            };
            both(
                format!("AFSpecial_Format({index});"),
                format!("AFSpecial_Keystroke({index});"),
            )
        }
        FieldFormat::Custom { format, keystroke } => {
            let some = |s: &str| (!s.trim().is_empty()).then(|| s.to_owned());
            Ok((some(format), some(keystroke)))
        }
    }
}

/// Gives the field of `widget` the format `format` (its format and keystroke scripts).
pub(crate) fn write_format(
    doc: &PdfDocument,
    widget: &PdfObject,
    format: &FieldFormat,
) -> Result<()> {
    let (f, k) = format_scripts(format)?;
    set_script(doc, widget, "F", f.as_deref())?;
    set_script(doc, widget, "K", k.as_deref())
}

/// Gives the field of `widget` the validation `validation` (its validate script).
pub(crate) fn write_validation(
    doc: &PdfDocument,
    widget: &PdfObject,
    validation: &FieldValidation,
) -> Result<()> {
    let code = match validation {
        FieldValidation::None => None,
        FieldValidation::Range { min, max } => {
            if min.is_some_and(|v| !v.is_finite())
                || max.is_some_and(|v| !v.is_finite())
                || matches!((min, max), (Some(a), Some(b)) if a > b)
            {
                return Err(Error::Calculation(
                    "The smallest value can’t be more than the largest.".into(),
                ));
            }
            Some(format!(
                "AFRange_Validate({}, {}, {}, {});",
                min.is_some(),
                js_number(min.unwrap_or(0.0)),
                max.is_some(),
                js_number(max.unwrap_or(0.0))
            ))
        }
        FieldValidation::Custom(code) => (!code.trim().is_empty()).then(|| code.clone()),
    };
    set_script(doc, widget, "V", code.as_deref())
}

/// Gives the field of `widget` the calculation `calculation` (its calculate script) and
/// keeps the form's calculation order in step: a field that calculates is in it (at its
/// end, when it wasn't), one that doesn't is not. `checked`: a simple calculation or a
/// notation that names a field the form doesn't have, or the field itself, is refused (a
/// notation that can't be read always is).
pub(crate) fn write_calculation(
    doc: &PdfDocument,
    widget: &PdfObject,
    calculation: &FieldCalculation,
    checked: bool,
) -> Result<()> {
    let own = full_name(&field_of(widget)?)?;
    let names = if checked {
        field_names(doc)?
    } else {
        Vec::new()
    };
    let known = |name: &str| {
        !checked
            || names.iter().any(|n| {
                n == name
                    || n.strip_prefix(name)
                        .is_some_and(|rest| rest.starts_with('.'))
            })
    };
    let code = match calculation {
        FieldCalculation::None => None,
        FieldCalculation::Simple { op, fields } => {
            if let Some(missing) = fields.iter().find(|f| !known(f)) {
                return Err(Error::Calculation(format!(
                    "No field is named “{missing}”."
                )));
            }
            if checked && fields.contains(&own) {
                return Err(Error::Calculation(
                    "A field can’t be calculated from its own value: leave it out of the calculation.".into(),
                ));
            }
            let list: Vec<String> = fields.iter().map(|f| js_string(f, false)).collect();
            Some(format!(
                "AFSimple_Calculate(\"{}\", new Array ({}));",
                op.code(),
                list.join(", ")
            ))
        }
        FieldCalculation::Notation(sfn) => {
            let expression = notation_script(sfn, |name| {
                if !known(name) {
                    Err(Error::Calculation(format!(
                        "No field is named “{name}”. A backslash goes before a space or a sign in a name: Unit\\ Price."
                    )))
                } else if checked && name == own {
                    Err(Error::Calculation(
                        "A field can’t be calculated from its own value: leave it out of the calculation.".into(),
                    ))
                } else {
                    Ok(())
                }
            })?;
            Some(format!(
                "{NOTATION_START}{}{NOTATION_END}\nevent.value = {expression};",
                sfn.trim()
            ))
        }
        FieldCalculation::Custom(code) => (!code.trim().is_empty()).then(|| code.clone()),
    };
    set_script(doc, widget, "C", code.as_deref())?;
    set_in_order(doc, &field_of(widget)?, code.is_some())
}

/// Puts `field` at the end of the form's calculation order, or takes it out of it.
fn set_in_order(doc: &PdfDocument, field: &PdfObject, on: bool) -> Result<()> {
    let (Some(num), Some(mut form)) = (object_number(field)?, acro_form(doc)?) else {
        return Ok(());
    };
    if on {
        let mut order = objects::child_array(doc, &mut form, "CO")?;
        let present = objects::array_items(&order)?
            .iter()
            .any(|i| object_number(i).ok().flatten() == Some(num));
        if !present {
            order.array_push(field.clone())?;
        }
    } else if let Some(mut order) = form.get_dict("CO")? {
        remove_ref(&mut order, num)?;
        if order.is_array()? && order.len()? == 0 {
            form.dict_delete("CO")?;
        }
    }
    Ok(())
}

/// The form's calculation order: the object numbers of the fields in `/AcroForm /CO`.
pub fn calculation_order(doc: &PdfDocument) -> Result<Vec<u32>> {
    let Some(order) = acro_form(doc)?.and_then(|f| f.get_dict("CO").ok().flatten()) else {
        return Ok(Vec::new());
    };
    if !order.is_array()? {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in objects::array_items(&order)? {
        if let Some(n) = object_number(&item)?
            && !out.contains(&n)
        {
            out.push(n);
        }
    }
    Ok(out)
}

/// Puts the fields `ids` (object numbers) of the calculation order in this order, in the
/// places they held; the rest keep theirs.
pub(crate) fn set_calculation_order(doc: &PdfDocument, ids: &[u32]) -> Result<()> {
    let Some(mut order) = acro_form(doc)?.and_then(|f| f.get_dict("CO").ok().flatten()) else {
        return Ok(());
    };
    let items = objects::array_items(&order)?;
    let numbers: Vec<Option<u32>> = items
        .iter()
        .map(|i| object_number(i).ok().flatten())
        .collect();
    let places: Vec<usize> = numbers
        .iter()
        .enumerate()
        .filter(|(_, n)| n.is_some_and(|n| ids.contains(&n)))
        .map(|(i, _)| i)
        .collect();
    let ordered: Vec<PdfObject> = ids
        .iter()
        .filter_map(|id| {
            numbers
                .iter()
                .position(|n| *n == Some(*id))
                .map(|i| items[i].clone())
        })
        .collect();
    if ordered.len() != places.len() {
        return Err(Error::InvalidArgument(
            "the order names fields that don't calculate".into(),
        ));
    }
    for (place, item) in places.into_iter().zip(ordered) {
        order.array_put(i32::try_from(place).unwrap_or(0), item)?;
    }
    Ok(())
}

/// Every terminal field's full name.
fn field_names(doc: &PdfDocument) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let Some(top) = acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten()) else {
        return Ok(out);
    };
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let name = full_name(&field_of(&widget)?)?;
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    Ok(out)
}

/// The fields whose calculations name `old`, given `new` in its place: simple calculations
/// and notations (custom scripts are the author's). Called after a field is renamed.
pub(crate) fn rename_in_calculations(doc: &PdfDocument, old: &str, new: &str) -> Result<()> {
    if old == new {
        return Ok(());
    }
    let mut done = Vec::new();
    let Some(top) = acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten()) else {
        return Ok(());
    };
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let field = field_of(&widget)?;
            let num = object_number(&field)?;
            if num.is_some() && done.contains(&num) {
                continue;
            }
            done.push(num);
            let renamed = match read_calculation(script(&widget, "C")?.as_deref()) {
                FieldCalculation::Simple { op, fields } if fields.iter().any(|f| f == old) => {
                    let fields = fields
                        .into_iter()
                        .map(|f| if f == old { new.to_owned() } else { f })
                        .collect();
                    FieldCalculation::Simple { op, fields }
                }
                FieldCalculation::Notation(sfn) => match rename_in_notation(&sfn, old, new) {
                    Some(sfn) => FieldCalculation::Notation(sfn),
                    None => continue,
                },
                _ => continue,
            };
            // A field renamed into its own calculation keeps the old script.
            if write_calculation(doc, &widget, &renamed, false).is_err() {
                continue;
            }
        }
    }
    Ok(())
}

// ----- simplified field notation -----

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(String),
    Name(String),
    Op(char),
}

const OPERATORS: &str = "+-*/()";

/// The notation's tokens: numbers, field names (a backslash keeps the character after it
/// in a name: `Unit\ Price`) and the operators.
fn tokens(sfn: &str) -> Result<Vec<Tok>> {
    let mut out = Vec::new();
    let mut chars = sfn.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if OPERATORS.contains(c) {
            chars.next();
            out.push(Tok::Op(c));
            continue;
        }
        let mut word = String::new();
        let mut escaped = false;
        while let Some(&c) = chars.peek() {
            if c == '\\' {
                chars.next();
                match chars.next() {
                    Some(n) => word.push(n),
                    None => {
                        return Err(Error::Calculation(
                            "A backslash at the end of the calculation has nothing after it."
                                .into(),
                        ));
                    }
                }
                escaped = true;
            } else if c.is_whitespace() || OPERATORS.contains(c) {
                break;
            } else {
                word.push(c);
                chars.next();
            }
        }
        let numeric = !escaped
            && word.chars().all(|c| c.is_ascii_digit() || c == '.')
            && word.chars().filter(|c| *c == '.').count() <= 1
            && word.chars().any(|c| c.is_ascii_digit());
        out.push(if numeric {
            Tok::Num(word)
        } else {
            Tok::Name(word)
        });
    }
    Ok(out)
}

/// A field name as the notation writes it, with a backslash before what would end it.
fn notation_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_whitespace() || OPERATORS.contains(c) || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The notation with field `old` named `new`, or `None` when it doesn't name it (or can't
/// be read).
fn rename_in_notation(sfn: &str, old: &str, new: &str) -> Option<String> {
    let toks = tokens(sfn).ok()?;
    if !toks.iter().any(|t| *t == Tok::Name(old.to_owned())) {
        return None;
    }
    let parts: Vec<String> = toks
        .into_iter()
        .map(|t| match t {
            Tok::Num(n) => n,
            Tok::Name(n) if n == old => notation_name(new),
            Tok::Name(n) => notation_name(&n),
            Tok::Op(c) => c.to_string(),
        })
        .collect();
    Some(parts.join(" ").replace("( ", "(").replace(" )", ")"))
}

/// The JavaScript expression simplified field notation stands for, as Acrobat translates
/// it: each field's value through `AFMakeNumber`. `check` judges each field name.
fn notation_script(sfn: &str, check: impl Fn(&str) -> Result<()>) -> Result<String> {
    let toks = tokens(sfn)?;
    if toks.is_empty() {
        return Err(Error::Calculation(
            "Write the calculation: field names with + − * / between them.".into(),
        ));
    }
    let mut parser = Notation {
        toks: &toks,
        at: 0,
        out: String::new(),
        check: &check,
    };
    parser.expression()?;
    if let Some(t) = toks.get(parser.at) {
        return Err(Error::Calculation(match t {
            Tok::Op(')') => "The calculation has a closing bracket too many.".into(),
            _ => format!("The calculation needs a sign before “{}”.", show(t)),
        }));
    }
    Ok(parser.out)
}

fn show(t: &Tok) -> String {
    match t {
        Tok::Num(n) | Tok::Name(n) => n.clone(),
        Tok::Op(c) => c.to_string(),
    }
}

struct Notation<'a> {
    toks: &'a [Tok],
    at: usize,
    out: String,
    check: &'a dyn Fn(&str) -> Result<()>,
}

impl Notation<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn expression(&mut self) -> Result<()> {
        self.term()?;
        while let Some(Tok::Op(c @ ('+' | '-'))) = self.peek() {
            let c = *c;
            self.at += 1;
            self.out.push_str(&format!(" {c} "));
            self.term()?;
        }
        Ok(())
    }

    fn term(&mut self) -> Result<()> {
        self.factor()?;
        while let Some(Tok::Op(c @ ('*' | '/'))) = self.peek() {
            let c = *c;
            self.at += 1;
            self.out.push_str(&format!(" {c} "));
            self.factor()?;
        }
        Ok(())
    }

    fn factor(&mut self) -> Result<()> {
        let Some(t) = self.peek().cloned() else {
            return Err(Error::Calculation(
                "The calculation ends with a sign: a field name or a number goes after it.".into(),
            ));
        };
        self.at += 1;
        match t {
            Tok::Num(n) => self.out.push_str(&n),
            Tok::Name(name) => {
                (self.check)(&name)?;
                self.out.push_str(&format!(
                    "AFMakeNumber(getField({}).value)",
                    js_string(&name, false)
                ));
            }
            Tok::Op('-') => {
                self.out.push('-');
                self.factor()?;
            }
            Tok::Op('(') => {
                self.out.push('(');
                self.expression()?;
                if self.peek() != Some(&Tok::Op(')')) {
                    return Err(Error::Calculation(
                        "The calculation has a bracket that isn’t closed.".into(),
                    ));
                }
                self.at += 1;
                self.out.push(')');
            }
            Tok::Op(c) => {
                return Err(Error::Calculation(format!(
                    "The calculation has “{c}” where a field name or a number goes."
                )));
            }
        }
        Ok(())
    }
}

// ----- Acrobat's functions where MuPDF's differ -----

/// Lectrix's versions of Acrobat's form functions where MuPDF's differ (ADR 0041), run
/// once a document's scripts are on. `document_scripts` is the text of the document's own
/// document-level scripts: a function they define themselves is left as they made it.
pub(crate) fn prelude(document_scripts: &str) -> String {
    const SOURCE: &str = include_str!("aform.js");
    const FUNCTIONS: [&str; 5] = [
        "AFNumber_Format",
        "AFNumber_Keystroke",
        "AFPercent_Format",
        "AFSimple_Calculate",
        "AFSpecial_KeystrokeEx",
    ];
    let kept: Vec<String> = FUNCTIONS
        .iter()
        .filter(|f| {
            document_scripts.contains(&format!("function {f}"))
                || document_scripts.contains(&format!("{f}="))
                || document_scripts.contains(&format!("{f} ="))
        })
        .map(|f| format!("{f}: true"))
        .collect();
    format!("{SOURCE}({{{}}});\n", kept.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_single_calls() {
        assert_eq!(
            single_call("AFNumber_Format(2, 0, 0, 0, \"\\u20ac \", true);"),
            Some((
                "AFNumber_Format".into(),
                vec![
                    Arg::Num(2.0),
                    Arg::Num(0.0),
                    Arg::Num(0.0),
                    Arg::Num(0.0),
                    Arg::Str("€ ".into()),
                    Arg::Bool(true)
                ]
            ))
        );
        assert_eq!(
            single_call("AFSimple_Calculate(\"SUM\", new Array (\"a\", \"b.c\"));"),
            Some((
                "AFSimple_Calculate".into(),
                vec![
                    Arg::Str("SUM".into()),
                    Arg::List(vec![Arg::Str("a".into()), Arg::Str("b.c".into())])
                ]
            ))
        );
        assert_eq!(
            single_call("AFDate_FormatEx('dd.mm.yyyy')").map(|c| c.1),
            Some(vec![Arg::Str("dd.mm.yyyy".into())])
        );
        assert_eq!(single_call("AFNumber_Format(2); event.value = 1;"), None);
        assert_eq!(single_call("event.value = 1;"), None);
    }

    #[test]
    fn formats_round_trip() {
        let formats = [
            FieldFormat::Number(NumberFormat {
                decimals: 2,
                separator: 2,
                parentheses: true,
                red: true,
                currency: "€".into(),
                currency_place: CurrencyPlace::AfterSpace,
            }),
            FieldFormat::Number(NumberFormat::default()),
            FieldFormat::Percent {
                decimals: 1,
                separator: 4,
            },
            FieldFormat::Date("dd.mm.yyyy".into()),
            FieldFormat::Time("h:MM tt".into()),
            FieldFormat::Special(SpecialFormat::Phone),
            FieldFormat::Special(SpecialFormat::Mask("999-AAA".into())),
            FieldFormat::Custom {
                format: "event.value = 'x';".into(),
                keystroke: String::new(),
            },
        ];
        for f in formats {
            let (fs, ks) = format_scripts(&f).unwrap();
            assert_eq!(
                read_format(fs.as_deref(), ks.as_deref()),
                f,
                "{fs:?} {ks:?}"
            );
        }
    }

    #[test]
    fn writes_what_acrobat_writes() {
        let (f, k) = format_scripts(&FieldFormat::Number(NumberFormat {
            currency: "$".into(),
            ..NumberFormat::default()
        }))
        .unwrap();
        assert_eq!(
            f.unwrap(),
            "AFNumber_Format(2, 0, 0, 0, \"\\u0024\", true);"
        );
        assert_eq!(
            k.unwrap(),
            "AFNumber_Keystroke(2, 0, 0, 0, \"\\u0024\", true);"
        );
        let (f, k) = format_scripts(&FieldFormat::Time("HH:MM:ss".into())).unwrap();
        assert_eq!(f.unwrap(), "AFTime_FormatEx(\"HH:MM:ss\");");
        assert_eq!(k.unwrap(), "AFTime_Keystroke(2);");
    }

    #[test]
    fn a_keystroke_of_its_own_makes_a_custom_format() {
        assert!(matches!(
            read_format(
                Some("AFNumber_Format(2, 0, 0, 0, \"\", true);"),
                Some("myCheck();")
            ),
            FieldFormat::Custom { .. }
        ));
        assert_eq!(
            read_format(Some("AFDate_Format(2);"), None),
            FieldFormat::Date("mm/dd/yy".into())
        );
    }

    #[test]
    fn reads_validations_and_calculations() {
        assert_eq!(
            read_validation(Some("AFRange_Validate(true, 0, false, 100);")),
            FieldValidation::Range {
                min: Some(0.0),
                max: None
            }
        );
        assert_eq!(
            read_calculation(Some("AFSimple_Calculate(\"AVG\", \"a, b\");")),
            FieldCalculation::Simple {
                op: CalcOp::Average,
                fields: vec!["a".into(), "b".into()]
            }
        );
        assert_eq!(
            read_calculation(Some(
                "/** BVCALC Price * Qty EVCALC **/ event.value=AFMakeNumber(getField(\"Price\").value)*AFMakeNumber(getField(\"Qty\").value)"
            )),
            FieldCalculation::Notation("Price * Qty".into())
        );
        assert!(matches!(
            read_calculation(Some("event.value = 3;")),
            FieldCalculation::Custom(_)
        ));
    }

    #[test]
    fn translates_notation() {
        let ok = |_: &str| Ok(());
        assert_eq!(
            notation_script("(Unit\\ Price + 2.5) * -Qty / items.1", ok).unwrap(),
            "(AFMakeNumber(getField(\"Unit Price\").value) + 2.5) * -AFMakeNumber(getField(\"Qty\").value) / AFMakeNumber(getField(\"items.1\").value)"
        );
        for bad in ["a +", "(a + b", "a b", "a + b)", "", "* a"] {
            assert!(notation_script(bad, ok).is_err(), "{bad}");
        }
        assert!(
            notation_script("a + b", |n| if n == "b" {
                Err(Error::Calculation("no".into()))
            } else {
                Ok(())
            })
            .is_err()
        );
        assert_eq!(
            rename_in_notation("(a + Unit\\ Price)*2", "a", "new a").as_deref(),
            Some("(new\\ a + Unit\\ Price) * 2")
        );
        assert_eq!(rename_in_notation("b + c", "a", "x"), None);
    }

    #[test]
    fn prelude_keeps_what_the_document_defines() {
        let p = prelude("function AFSimple_Calculate(a, b) {}");
        assert!(p.trim_end().ends_with("({AFSimple_Calculate: true});"));
        assert!(prelude("").trim_end().ends_with("({});"));
    }
}
