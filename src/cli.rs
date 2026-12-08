//! Command-line parsing, jq-style: short flags combine (`-rc`), options may come
//! after the filter, `--` ends options. Adapted from jaq's `cli.rs` (MIT).
use jaq_all::fmts::Format;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default)]
pub struct Cli {
    pub from: Option<Format>,
    pub to: Option<Format>,
    pub null_input: bool,
    pub slurp: bool,
    pub compact: bool,
    pub join: bool,
    pub ascii: bool,
    pub sort_keys: bool,
    pub color: Option<bool>,
    pub tab: bool,
    pub indent: Option<usize>,
    pub seq: bool,
    pub exit_status: bool,
    pub from_file: bool,
    /// `$name` bindings, in order: `--arg`, `--argjson`, `--slurpfile`, `--rawfile`.
    pub named: Vec<(String, Named)>,
    pub filter: Option<String>,
    pub files: Vec<PathBuf>,
    pub positional: Vec<Positional>,
    pub version: bool,
    pub help: bool,
}

#[derive(Debug)]
pub enum Named {
    Str(String),
    Json(String),
    SlurpFile(PathBuf),
    RawFile(PathBuf),
}

#[derive(Debug)]
pub enum Positional {
    Str(String),
    Json(String),
}

#[derive(Clone, Copy)]
enum Mode {
    Files,
    Args,
    JsonArgs,
}

pub type Args = std::vec::IntoIter<OsString>;

impl Cli {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut cli = Self::default();
        let mut mode = Mode::Files;
        let mut args: Args = args.into_iter().collect::<Vec<_>>().into_iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("-") => cli.positional(mode, arg)?,
                Some(s) if s.starts_with("--") => cli.long(&mut mode, &s[2..], &mut args)?,
                Some(s) if s.starts_with('-') && !is_number(s) => {
                    for c in s[1..].chars() {
                        cli.short(c)?;
                    }
                }
                _ => cli.positional(mode, arg)?,
            }
        }
        Ok(cli)
    }

    fn positional(&mut self, mode: Mode, arg: OsString) -> Result<(), String> {
        if self.filter.is_none() {
            let filter = utf8(arg)?;
            self.filter = Some(if self.from_file {
                filter
            } else {
                strip_single_quotes(&filter).to_string()
            });
            return Ok(());
        }
        match mode {
            Mode::Files => self.files.push(arg.into()),
            Mode::Args => self.positional.push(Positional::Str(utf8(arg)?)),
            Mode::JsonArgs => self.positional.push(Positional::Json(utf8(arg)?)),
        }
        Ok(())
    }

    fn long(&mut self, mode: &mut Mode, name: &str, args: &mut Args) -> Result<(), String> {
        match name {
            "" => {
                for arg in args.by_ref() {
                    self.positional(*mode, arg)?;
                }
            }
            "null-input" => self.short('n')?,
            "raw-input" => self.short('R')?,
            "slurp" => self.short('s')?,
            "raw-output" => self.short('r')?,
            "raw-output0" => self.to = Some(Format::Raw0),
            "join-output" => self.short('j')?,
            "compact-output" => self.short('c')?,
            "ascii-output" => self.short('a')?,
            "sort-keys" => self.short('S')?,
            "color-output" => self.short('C')?,
            "monochrome-output" => self.short('M')?,
            "exit-status" => self.short('e')?,
            "from-file" => self.short('f')?,
            "version" => self.short('V')?,
            "help" => self.short('h')?,
            "tab" => self.tab = true,
            "seq" => self.seq = true,
            "indent" => {
                let n = value(args, "--indent")?;
                let n: usize = n.parse().map_err(|_| "--indent takes a number")?;
                if n > 7 {
                    return Err("--indent takes a number between 0 and 7".into());
                }
                self.indent = Some(n);
            }
            "from" => self.from = Some(format(args, "--from")?),
            "to" => self.to = Some(format(args, "--to")?),
            "arg" => {
                let (k, v) = key_value(args, "--arg")?;
                self.named.push((k, Named::Str(utf8(v)?)));
            }
            "argjson" => {
                let (k, v) = key_value(args, "--argjson")?;
                let v = utf8(v)?;
                self.named
                    .push((k, Named::Json(strip_single_quotes(&v).to_string())));
            }
            "slurpfile" => {
                let (k, v) = key_value(args, "--slurpfile")?;
                self.named.push((k, Named::SlurpFile(v.into())));
            }
            "rawfile" => {
                let (k, v) = key_value(args, "--rawfile")?;
                self.named.push((k, Named::RawFile(v.into())));
            }
            "args" => *mode = Mode::Args,
            "jsonargs" => *mode = Mode::JsonArgs,
            _ => return Err(format!("unknown option: --{name}")),
        }
        Ok(())
    }

    fn short(&mut self, c: char) -> Result<(), String> {
        match c {
            'n' => self.null_input = true,
            'R' => self.from = Some(Format::Raw),
            's' => self.slurp = true,
            'r' => {
                self.to.get_or_insert(Format::Raw);
            }
            'j' => {
                self.join = true;
                self.to.get_or_insert(Format::Raw);
            }
            'c' => self.compact = true,
            'a' => self.ascii = true,
            'S' => self.sort_keys = true,
            'C' => self.color = Some(true),
            'M' => self.color = Some(false),
            'e' => self.exit_status = true,
            'f' => self.from_file = true,
            'V' => self.version = true,
            'h' => self.help = true,
            _ => return Err(format!("unknown option: -{c}")),
        }
        Ok(())
    }
}

/// CMD and PowerShell 5 pass `'.foo'` through with the quotes, and no jq program
/// starts with `'`, so copy-pasted Unix examples work as written.
pub fn strip_single_quotes(s: &str) -> &str {
    match s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        Some(inner) => inner,
        None => s,
    }
}

/// `-1` is a filter (or a JSON argument), not a flag.
fn is_number(s: &str) -> bool {
    s[1..].starts_with(|c: char| c.is_ascii_digit())
}

fn utf8(s: OsString) -> Result<String, String> {
    s.into_string().map_err(|s| format!("invalid UTF-8: {s:?}"))
}

fn value(args: &mut Args, flag: &str) -> Result<String, String> {
    utf8(args.next().ok_or(format!("{flag} takes a value"))?)
}

fn key_value(args: &mut Args, flag: &str) -> Result<(String, OsString), String> {
    let key = value(args, flag)?;
    let val = args
        .next()
        .ok_or(format!("{flag} takes a name and a value"))?;
    Ok((key, val))
}

fn format(args: &mut Args, flag: &str) -> Result<Format, String> {
    let name = value(args, flag)?;
    Format::parse(&name).ok_or(format!(
        "{flag}: unknown format {name:?} (one of: {})",
        Format::ALL
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::parse(args.iter().map(OsString::from)).unwrap()
    }

    #[test]
    fn combined_flags_and_trailing_options() {
        let cli = parse(&["-rc", ".a", "file.json", "-S"]);
        assert!(cli.compact && cli.sort_keys && matches!(cli.to, Some(Format::Raw)));
        assert_eq!(cli.filter.as_deref(), Some(".a"));
        assert_eq!(cli.files, [PathBuf::from("file.json")]);
    }

    #[test]
    fn single_quotes_from_cmd_are_stripped() {
        assert_eq!(parse(&["'.a | .b'"]).filter.as_deref(), Some(".a | .b"));
        assert_eq!(parse(&["\"'\""]).filter.as_deref(), Some("\"'\""));
    }

    #[test]
    fn args_and_jsonargs() {
        let cli = parse(&["-n", "$ARGS", "--args", "a", "--jsonargs", "1"]);
        assert!(
            matches!(&cli.positional[..], [Positional::Str(a), Positional::Json(b)] if a == "a" && b == "1")
        );
    }

    #[test]
    fn negative_number_is_a_filter() {
        assert_eq!(parse(&["-1"]).filter.as_deref(), Some("-1"));
    }

    #[test]
    fn unknown_flag_fails() {
        assert!(Cli::parse(["--nope"].map(OsString::from)).is_err());
        assert!(Cli::parse(["--indent", "9"].map(OsString::from)).is_err());
    }
}
