//! `jq` for Windows (and everywhere else): jq's command line on top of the jaq engine.
mod cli;

use cli::{Cli, Named, Positional};
use jaq_all::data::{self, Ctx, Data, Runner};
use jaq_all::fmts::write::{self, Writer, with_stdout};
use jaq_all::fmts::{Format, read};
use jaq_all::jaq_core::{ValT, Vars};
use jaq_all::jaq_std::input::RcIter;
use jaq_all::json::Val;
use jaq_all::json::write::{Pp, Styles};
use jaq_all::load::FileReportsDisp;
use std::io::{self, BufRead, IsTerminal, Write};
use std::process::ExitCode;

const USAGE: &str = "Use jq --help for help with command-line options.";

/// Exit code and message (empty when already reported).
struct Fail(u8, String);

impl Fail {
    fn usage(msg: impl Into<String>) -> Self {
        Self(2, format!("{}\n{USAGE}", msg.into()))
    }
}

fn main() -> ExitCode {
    match main_cli() {
        Ok(code) => ExitCode::from(code),
        Err(Fail(code, msg)) => {
            if !msg.is_empty() {
                eprintln!("jq: error: {msg}");
            }
            ExitCode::from(code)
        }
    }
}

fn main_cli() -> Result<u8, Fail> {
    let cli = Cli::parse(std::env::args_os().skip(1)).map_err(Fail::usage)?;
    if cli.version {
        println!("jq-rust {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    if cli.help {
        print!("{}", include_str!("help.txt"));
        return Ok(0);
    }
    run(&cli)
}

fn run(cli: &Cli) -> Result<u8, Fail> {
    let code = match &cli.filter {
        Some(path) if cli.from_file => std::fs::read_to_string(path)
            .map_err(|e| Fail(2, format!("Could not open {path}: {e}")))?,
        Some(filter) => filter.clone(),
        // jq runs `.` when it has data to work on and prints usage otherwise.
        None if cli.files.is_empty() && io::stdin().is_terminal() => {
            return Err(Fail::usage("no filter given"));
        }
        None => ".".into(),
    };

    let (names, values): (Vec<String>, Vec<Val>) = binds(cli)?.into_iter().unzip();
    let jq_defs = jaq_all::jaq_core::load::parse(include_str!("defs.jq"), |p| p.defs())
        .expect("defs.jq parses");
    let defs = jaq_all::defs().chain(jq_defs);
    let filter = jaq_all::compile_with(&code, defs, data::funs(), &names).map_err(|reports| {
        for report in &reports {
            eprint!("{}", FileReportsDisp::new(report));
        }
        Fail(3, "compile error".into())
    })?;

    let color = cli.color.unwrap_or_else(|| {
        io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
    }) && enable_ansi();
    let styles = match (color, std::env::var("JQ_COLORS")) {
        (false, _) => Styles::default(),
        (true, Ok(spec)) => Styles::ansi().parse(&spec),
        (true, Err(_)) => Styles::ansi(),
    };
    let to = cli.to.unwrap_or_default();
    let indent = if cli.tab {
        "\t".into()
    } else {
        " ".repeat(cli.indent.unwrap_or(2))
    };
    let compact = cli.compact || cli.indent == Some(0);
    let writer = Writer {
        format: to,
        join: cli.join,
        pp: Pp {
            indent: (!compact).then_some(indent),
            sort_keys: cli.sort_keys,
            styles,
            sep_space: !compact || matches!(to, Format::Yaml),
        },
    };
    let runner = Runner {
        null_input: cli.null_input,
        color_err: false,
        writer,
    };

    // Inputs: stdin is streamed (NDJSON logs, `tail -f`); files are loaded and,
    // like jq, form one stream, so `input`/`inputs` and `--slurp` span all of them.
    let stdin = io::stdin();
    let text: String;
    let files: Vec<(Format, _)>;
    let texts: Vec<&str>;
    let (label, inputs): (String, Box<dyn Iterator<Item = io::Result<Val>>>) =
        if cli.files.is_empty() {
            let fmt = cli.from.unwrap_or_default();
            let mut lock = stdin.lock();
            if lock.fill_buf().is_ok_and(|b| b.starts_with(BOM)) {
                lock.consume(BOM.len());
            }
            text =
                read::read_string(fmt, lock).map_err(|e| Fail(2, format!("(at <stdin>): {e}")))?;
            (
                "<stdin>".into(),
                read::read(fmt, stdin.lock(), &text, cli.slurp),
            )
        } else {
            files = cli
                .files
                .iter()
                .map(|path| {
                    let fmt = cli
                        .from
                        .or_else(|| Format::determine(path))
                        .unwrap_or_default();
                    let bytes = read::load_file(path)
                        .map_err(|e| Fail(2, format!("Could not open {}: {e}", path.display())))?;
                    Ok((fmt, decode(bytes)))
                })
                .collect::<Result<_, Fail>>()?;
            texts = files
                .iter()
                .map(|(fmt, bytes)| read::bytes_str(*fmt, bytes))
                .collect::<io::Result<_>>()
                .map_err(|e| Fail(2, e.to_string()))?;
            let label = cli
                .files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let all = files
                .iter()
                .zip(&texts)
                .flat_map(|((fmt, bytes), s)| read::parse(*fmt, bytes, s, false));
            let inputs: Box<dyn Iterator<Item = _>> = match (cli.slurp, cli.from) {
                (true, Some(Format::Raw)) => {
                    let raw: Vec<u8> = files.iter().flat_map(|(_, b)| b.iter().copied()).collect();
                    Box::new(std::iter::once(Ok(Val::utf8_str(raw))))
                }
                (true, _) => Box::new(std::iter::once(all.collect())),
                (false, _) => Box::new(all),
            };
            (label, inputs)
        };

    let input_filename = match &cli.files[..] {
        [one] => Val::from(one.display().to_string()),
        _ => Val::Null,
    };
    let inputs = RcIter::new(
        Box::new(inputs.map(|r| r.map_err(|e| e.to_string()))) as Box<dyn Iterator<Item = _>>
    );
    let data = Data {
        runner: &runner,
        lut: &filter.lut,
        input_filename: &input_filename,
        inputs: &inputs,
    };
    let ctx = Ctx::new(&data, Vars::new(values));
    let null = RcIter::new(Box::new(std::iter::once(Ok(Val::Null))) as Box<dyn Iterator<Item = _>>);

    let mut status = 0;
    let mut last = None;
    let result = with_stdout(&mut io::stdout(), |out| -> io::Result<()> {
        for input in if cli.null_input { &null } else { data.inputs } {
            let input = match input {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("jq: error (at {label}): {e}");
                    status = 2;
                    break;
                }
            };
            // Like jq, an uncaught error abandons the current input and moves on.
            for output in filter.id.run((ctx.clone(), input)) {
                match output {
                    Ok(v) => {
                        last = Some(v.as_bool());
                        emit(out, cli, &runner.writer, &v)?;
                    }
                    Err(exn) => match exn.get_err() {
                        Ok(err) => {
                            // jq prints a string error as is, anything else as JSON
                            match err.into_val() {
                                Val::TStr(s) | Val::BStr(s) => {
                                    eprintln!(
                                        "jq: error (at {label}): {}",
                                        String::from_utf8_lossy(&s)
                                    )
                                }
                                v => eprintln!("jq: error (at {label}) (not a string): {v}"),
                            }
                            status = 5;
                            break;
                        }
                        Err(exn) => {
                            out.flush()?;
                            std::process::exit(exn.get_halt().unwrap_or(5));
                        }
                    },
                }
            }
        }
        out.flush()
    });
    match result {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
        Err(e) => return Err(Fail(2, e.to_string())),
        Ok(()) => {}
    }

    Ok(match (status, cli.exit_status, last) {
        (0, true, None) => 4,
        (0, true, Some(false)) => 1,
        (status, _, _) => status,
    })
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Drop a UTF-8 BOM and convert UTF-16 (what PowerShell 5's `>` writes) to UTF-8.
fn decode<B: AsRef<[u8]> + From<Vec<u8>>>(bytes: B) -> B {
    let b = bytes.as_ref();
    if let Some(rest) = b.strip_prefix(BOM) {
        return B::from(rest.to_vec());
    }
    let utf16 = |be: bool| -> Option<Vec<u8>> {
        let units = b[2..].chunks_exact(2).map(|c| {
            let c = [c[0], c[1]];
            if be {
                u16::from_be_bytes(c)
            } else {
                u16::from_le_bytes(c)
            }
        });
        Some(
            char::decode_utf16(units)
                .collect::<Result<String, _>>()
                .ok()?
                .into_bytes(),
        )
    };
    let converted = match b {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        _ => None,
    };
    converted.map_or(bytes, B::from)
}

fn emit(out: &mut dyn Write, cli: &Cli, writer: &Writer, v: &Val) -> io::Result<()> {
    if cli.seq {
        out.write_all(b"\x1e")?;
    }
    if !cli.ascii {
        return write::write(out, writer, v);
    }
    let mut buf = Vec::new();
    if matches!(writer.format, Format::Raw | Format::Raw0)
        && matches!(v, Val::TStr(_) | Val::BStr(_))
    {
        let mut pp = writer.pp.clone();
        pp.styles = Styles::default();
        jaq_all::json::write::write(&mut buf, &pp, 0, v)?;
        if matches!(writer.format, Format::Raw0) {
            buf.push(0);
        } else if !writer.join {
            buf.push(b'\n');
        }
    } else {
        write::write(&mut buf, writer, v)?;
    }
    out.write_all(ascii(&String::from_utf8_lossy(&buf)).as_bytes())
}

/// `-a`: every non-ASCII character as `\uXXXX` (surrogate pairs above U+FFFF).
fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

/// `$name` variables plus `$ARGS` and `$ENV`, in the order the compiler gets them.
fn binds(cli: &Cli) -> Result<Vec<(String, Val)>, Fail> {
    let json = |s: &str, what: &str| {
        read::json::parse_single(s.as_bytes())
            .map_err(|e| Fail::usage(format!("invalid JSON text passed to {what}: {e}")))
    };
    let file = |path: &std::path::Path| -> Result<_, Fail> {
        read::load_file(path)
            .map(decode)
            .map_err(|e| Fail(2, format!("Could not open {}: {e}", path.display())))
    };

    let mut named = Vec::new();
    for (name, value) in &cli.named {
        let value = match value {
            Named::Str(s) => Val::from(s.clone()),
            Named::Json(s) => json(s, "--argjson")?,
            Named::RawFile(p) => Val::utf8_str(file(p)?),
            Named::SlurpFile(p) => read::json::parse_many(&file(p)?)
                .collect::<Result<Val, _>>()
                .map_err(|e| Fail(2, format!("{}: {e}", p.display())))?,
        };
        named.push((name.clone(), value));
    }

    let positional = cli
        .positional
        .iter()
        .map(|p| match p {
            Positional::Str(s) => Ok(Val::from(s.clone())),
            Positional::Json(s) => json(s, "--jsonargs"),
        })
        .collect::<Result<Val, _>>()?;
    let key = |k: &str| Val::from(k.to_string());
    let args = Val::obj(
        [
            (key("positional"), positional),
            (
                key("named"),
                Val::obj(named.iter().map(|(k, v)| (key(k), v.clone())).collect()),
            ),
        ]
        .into_iter()
        .collect(),
    );
    let env = Val::obj(
        std::env::vars()
            .map(|(k, v)| (Val::from(k), Val::from(v)))
            .collect(),
    );
    named.push(("ARGS".into(), args));
    named.push(("ENV".into(), env));
    Ok(named)
}

/// Colours need virtual-terminal processing on the Windows console.
#[cfg(windows)]
fn enable_ansi() -> bool {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: plain console API calls on this process's own stdout handle.
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        GetConsoleMode(handle, &mut mode) != 0
            && SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
fn enable_ansi() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_escapes_bmp_and_astral() {
        assert_eq!(ascii("\"héllo 😀\""), "\"h\\u00e9llo \\ud83d\\ude00\"");
    }

    #[test]
    fn decode_strips_bom_and_converts_utf16() {
        assert_eq!(decode(b"\xEF\xBB\xBF{}".to_vec()), b"{}");
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("{\"é\":1}".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(le), "{\"é\":1}".as_bytes());
        assert_eq!(decode(b"[1]".to_vec()), b"[1]");
    }
}
