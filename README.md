![jq-rust](banners/jq-rust.png)

# jq-rust

A `jq` that just works on Windows: one native `jq.exe`, no PHP, WSL or Git Bash `PATH` tricks. Same flags and exit codes as jq, the jq language implemented by the [jaq](https://github.com/01mf02/jaq) engine, plus YAML, TOML, XML and CSV input and output.

```console
> echo {"user":{"name":"Sam","roles":["admin","dev"]}} | jq ".user.roles[]"
"admin"
"dev"
```

It replaces [jq-cli](https://github.com/jeffersongoncalves/jq-cli), the PHP version: same command, no runtime to install, starts in milliseconds.

## Install

**Scoop**

```console
scoop bucket add jq-rust https://github.com/jeffersongoncalves/jq-rust
scoop install jq-rust
```

**Download**: grab the zip for your machine from [Releases](https://github.com/jeffersongoncalves/jq-rust/releases) (`x86_64-pc-windows-msvc` for most PCs, `aarch64-pc-windows-msvc` for ARM), unzip `jq.exe` into a folder on your `PATH`. Linux (static musl) and macOS builds are there too.

**Cargo**

```console
cargo install jeffersongoncalves-jq-rust
```

## Windows niceties

- **Quotes**: CMD has no single quotes, so copy-pasted `jq '.a'` usually breaks. jq-rust drops a pair of single quotes around the filter (and around `--argjson` values), so the Unix examples work as written. With double quotes, write inner quotes as `\"`; for anything long, put the program in a file and use `-f`.
- **Windows PowerShell 5.1** drops double quotes and splits on spaces inside arguments it passes to any program, so `jq -n '"a b"'` arrives broken (the official jq has the same problem). Use PowerShell 7.3+, where this is fixed, or `-f program.jq`. Piping data in works fine; set `$OutputEncoding = [Text.UTF8Encoding]::new()` first if it has non-ASCII text.
- **Encodings**: files that start with a UTF-8 BOM, or are UTF-16 (what PowerShell 5's `>` writes), are read correctly. CRLF line endings are fine everywhere.
- **Colours** work in the Windows console; `-M` or `NO_COLOR=1` turns them off.

## Usage

```text
jq [OPTIONS] FILTER [FILES...]
```

Without files, jq reads stdin (streamed, so `tail -f`-style NDJSON works). Several files form one input stream, like jq: `input`, `inputs` and `--slurp` span all of them.

```console
:: pretty-print
jq . data.json

:: raw strings
echo {"name":"Sam"} | jq -r ".name"

:: map and sum
echo [1,2,3,4] | jq "map(.*2) | add"

:: variables
jq -n --arg who world "\"hello \($who)\""

:: YAML in, JSON out (the format comes from the extension, or --from)
jq ".services | keys" docker-compose.yml

:: JSON in, YAML out
jq --to yaml . package.json
```

| Option | |
|--------|--|
| `-n`, `--null-input` | `null` is the only input |
| `-R`, `--raw-input` | each line is a string; with `-s` the whole input is one string |
| `-s`, `--slurp` | all inputs in one array |
| `--from FORMAT` | `json`, `yaml`, `toml`, `xml`, `csv`, `tsv`, `cbor`, `raw` |
| `-r`, `--raw-output` | strings without quotes |
| `-j`, `--join-output` | like `-r`, no newline between outputs |
| `--raw-output0` | like `-r`, NUL after each output |
| `-a`, `--ascii-output` | non-ASCII as `\uXXXX` |
| `-c`, `--compact-output` | one line per value |
| `-S`, `--sort-keys` | sorted object keys |
| `-C` / `-M` | force colours / no colours |
| `--tab`, `--indent N` | indentation (0 to 7 spaces) |
| `--seq` | RS character before each output |
| `--to FORMAT` | output format, same names as `--from` |
| `-f`, `--from-file` | the filter argument is a file holding the program |
| `--arg NAME VALUE` | `$NAME` is a string |
| `--argjson NAME JSON` | `$NAME` is parsed JSON |
| `--slurpfile NAME FILE` | `$NAME` is the array of JSON values in FILE |
| `--rawfile NAME FILE` | `$NAME` is FILE's contents |
| `--args` / `--jsonargs` | remaining arguments go to `$ARGS.positional` as strings / JSON |
| `-e`, `--exit-status` | exit status from the last output (below) |

`$ENV`, `$ARGS`, `env`, `input`, `inputs`, `input_filename`, `halt`, `halt_error`, `limit`, `getpath`, regexes, `@base64`/`@csv`/`@tsv`/`@sh`/`@uri`/`@html`, dates and the rest of jq's builtins come from jaq; see [jaq's notes](https://github.com/01mf02/jaq#differences-between-jq-and-jaq) for the few places where the language itself differs.

### Exit codes

| Code | |
|------|--|
| 0 | success |
| 1 | `-e` and the last output was `false` or `null` |
| 2 | usage error, a file could not be read, or invalid input data |
| 3 | the program does not compile |
| 4 | `-e` and there was no output |
| 5 | an uncaught error; like jq, that input is abandoned and the next one runs |

`halt_error` exits with its own code.

### Differences from jq

- `--stream`, `--seq` input, `-L`/modules from files and `$__loc__` are not supported.
- `input_filename` is the file name when there is exactly one input file, `null` otherwise.
- Error messages say where (`(at <stdin>)`) but not the line.
- `jq --version` prints `jq-rust <version>`.

## Development

```console
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release      # target/release/jq(.exe)
```

Releases: bump `version` in `Cargo.toml`, commit, then push a tag with the same version (`git tag 0.2.0 && git push origin 0.2.0`). The workflow builds every target, publishes the release with all archives, and updates the Scoop manifest.

## License

MIT. See [LICENSE.md](LICENSE.md). The jq language engine is [jaq](https://github.com/01mf02/jaq) by Michael Färber, also MIT.
