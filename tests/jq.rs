//! Runs the built `jq` binary. Cases ported from the PHP jq-cli suite.
use std::io::Write;
use std::process::{Command, Stdio};

struct Out {
    out: String,
    err: String,
    code: i32,
}

fn jq(args: &[&str], stdin: &str) -> Out {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jq"))
        .args(args)
        .env_remove("NO_COLOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    Out {
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(o.stderr).unwrap(),
        code: o.status.code().unwrap(),
    }
}

fn lines(args: &[&str], stdin: &str) -> Vec<String> {
    let o = jq(args, stdin);
    assert_eq!(o.code, 0, "{args:?} failed: {}", o.err);
    o.out.lines().map(String::from).collect()
}

#[test]
fn language() {
    let cases: &[(&str, &str, &[&str])] = &[
        (".", r#"{"a":1}"#, &[r#"{"a":1}"#]),
        (".a", r#"{"a":1,"b":2}"#, &["1"]),
        (".a.b", r#"{"a":{"b":42}}"#, &["42"]),
        (".a.b?", r#"{"a":null}"#, &["null"]),
        (".[1]", "[10,20,30]", &["20"]),
        (".[-1]", "[10,20,30]", &["30"]),
        (".[1:3]", "[1,2,3,4,5]", &["[2,3]"]),
        (".[0:3]", r#""hello""#, &[r#""hel""#]),
        (".[]", "[1,2,3]", &["1", "2", "3"]),
        (".[]", r#"{"a":1,"b":2}"#, &["1", "2"]),
        ("..", r#"{"a":[1]}"#, &[r#"{"a":[1]}"#, "[1]", "1"]),
        (".a | .b", r#"{"a":{"b":5}}"#, &["5"]),
        (".a, .b", r#"{"a":1,"b":2}"#, &["1", "2"]),
        ("[.[] | . * 2]", "[1,2,3]", &["[2,4,6]"]),
        ("{x: .a, y: 2}", r#"{"a":1}"#, &[r#"{"x":1,"y":2}"#]),
        ("{a, b}", r#"{"a":1,"b":2,"c":3}"#, &[r#"{"a":1,"b":2}"#]),
        (
            "{(.k): .v}",
            r#"{"k":"name","v":"sam"}"#,
            &[r#"{"name":"sam"}"#],
        ),
        (r#""\(.a)-\(.b)""#, r#"{"a":1,"b":2}"#, &[r#""1-2""#]),
        (".a + .b", r#"{"a":2,"b":3}"#, &["5"]),
        (".a + .b", r#"{"a":"x","b":"y"}"#, &[r#""xy""#]),
        (
            ".a + .b",
            r#"{"a":{"x":1},"b":{"y":2}}"#,
            &[r#"{"x":1,"y":2}"#],
        ),
        (r#". - ["b"]"#, r#"["a","b","c","b"]"#, &[r#"["a","c"]"#]),
        (".a > .b", r#"{"a":3,"b":2}"#, &["true"]),
        (r#".a // "def""#, r#"{"b":1}"#, &[r#""def""#]),
        (
            r#"if . > 2 then "big" else "small" end"#,
            "3",
            &[r#""big""#],
        ),
        (r#"try error("boom") catch ."#, "null", &[r#""boom""#]),
        (".[]?", "5", &[]),
        ("reduce .[] as $x (0; . + $x)", "[1,2,3,4]", &["10"]),
        ("[foreach .[] as $x (0; . + $x)]", "[1,2,3]", &["[1,3,6]"]),
        (". as [$a, $b] | $a + $b", "[10,20]", &["30"]),
        (". as {a: $x} | $x", r#"{"a":7}"#, &["7"]),
        ("length", r#""héllo""#, &["5"]),
        ("keys", r#"{"b":1,"a":2}"#, &[r#"["a","b"]"#]),
        ("map(. + 1)", "[1,2,3]", &["[2,3,4]"]),
        ("[range(1;4)]", "null", &["[1,2,3]"]),
        (
            "sort_by(.x)",
            r#"[{"x":3},{"x":1}]"#,
            &[r#"[{"x":1},{"x":3}]"#],
        ),
        ("group_by(.)", "[1,1,2]", &["[[1,1],[2]]"]),
        ("unique", "[3,1,2,1,3]", &["[1,2,3]"]),
        ("flatten", "[1,[2,[3]]]", &["[1,2,3]"]),
        (
            "with_entries(.value += 1)",
            r#"{"a":1,"b":2}"#,
            &[r#"{"a":2,"b":3}"#],
        ),
        (r#"join(",")"#, r#"["a","b","c"]"#, &[r#""a,b,c""#]),
        (
            "[.[] | type]",
            r#"[1,"a",null,[],{}]"#,
            &[r#"["number","string","null","array","object"]"#],
        ),
        ("[limit(2; .[])]", "[1,2,3,4]", &["[1,2]"]),
        (".a |= . + 1", r#"{"a":1}"#, &[r#"{"a":2}"#]),
        ("del(.a)", r#"{"a":1,"b":2}"#, &[r#"{"b":2}"#]),
        ("[paths]", r#"{"a":{"b":1}}"#, &[r#"[["a"],["a","b"]]"#]),
        (
            r#"setpath(["a","b"]; 9)"#,
            r#"{"a":{"b":1}}"#,
            &[r#"{"a":{"b":9}}"#],
        ),
        (r#"[match("l"; "g") | .offset]"#, r#""hello""#, &["[2,3]"]),
        (
            r#"capture("(?<x>[a-z]+)")"#,
            r#""abc""#,
            &[r#"{"x":"abc"}"#],
        ),
        (r#"gsub("l"; "L")"#, r#""hello""#, &[r#""heLLo""#]),
        ("@base64 | @base64d", r#""hi""#, &[r#""hi""#]),
        ("@csv", r#"[1,"a",true]"#, &[r#""1,\"a\",true""#]),
        (
            "sort",
            r#"[null, true, 1, "a", [], {}, false]"#,
            &[r#"[null,false,true,1,"a",[],{}]"#],
        ),
    ];
    for (filter, input, want) in cases {
        assert_eq!(lines(&["-c", filter], input), *want, "filter {filter}");
    }
}

#[test]
fn input_streams() {
    assert_eq!(lines(&[". + 1"], "1 2 3"), ["2", "3", "4"]);
    assert_eq!(lines(&[".x"], "{\"x\":1}\r\n{\"x\":2}\r\n"), ["1", "2"]);
    assert_eq!(lines(&["-s", "add"], "1 2 3"), ["6"]);
    assert_eq!(lines(&["-R", "."], "a\r\nb\n"), [r#""a""#, r#""b""#]);
    assert_eq!(lines(&["-Rs", "length"], "ab\ncd"), ["5"]);
    let pulled = jq(&["-c", "[., input]"], "1 2 3"); // 3 has no partner: jq errors
    assert_eq!(
        (pulled.out.as_str(), pulled.code),
        (
            "[1,2]
", 5
        )
    );
    assert!(
        pulled.err.contains("error (at <stdin>): No more inputs"),
        "{}",
        pulled.err
    );
    assert_eq!(lines(&["-c", "[inputs]"], "1 2 3 4"), ["[2,3,4]"]);
    assert_eq!(lines(&["."], "\u{feff}[1]"), ["[", "  1", "]"]);
}

#[test]
fn files_form_one_stream() {
    let dir = std::env::temp_dir().join(format!("jq-rust-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.json");
    let b = dir.join("b.json");
    let y = dir.join("c.yaml");
    std::fs::write(&a, b"\xEF\xBB\xBF1").unwrap();
    // PowerShell 5 `>` writes UTF-16LE with a BOM
    let utf16: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain("2".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    std::fs::write(&b, utf16).unwrap();
    std::fs::write(&y, "x: 3\n").unwrap();
    let (a, b, y) = (
        a.to_str().unwrap(),
        b.to_str().unwrap(),
        y.to_str().unwrap(),
    );

    assert_eq!(lines(&["-c", "-s", ".", a, b], ""), ["[1,2]"]);
    assert_eq!(lines(&["-c", "[., input]", a, b], ""), ["[1,2]"]);
    assert_eq!(lines(&[".x", y], ""), ["3"]);
    assert_eq!(
        lines(&["-n", "--slurpfile", "v", a, "$v"], ""),
        ["[", "  1", "]"]
    );
    std::fs::remove_dir_all(dir).unwrap();

    let missing = jq(&[".", "does-not-exist.json"], "");
    assert_eq!(missing.code, 2);
    assert!(missing.err.contains("Could not open"), "{}", missing.err);
}

#[test]
fn output_options() {
    assert_eq!(jq(&["-r", ".name"], r#"{"name":"Sam"}"#).out, "Sam\n");
    assert_eq!(jq(&["-j", ".[]"], r#"["a","b"]"#).out, "ab");
    assert_eq!(
        jq(&["-a", "-c", "."], r#"["é😀"]"#).out,
        "[\"\\u00e9\\ud83d\\ude00\"]\n"
    );
    assert_eq!(
        jq(&["-S", "-c", "."], r#"{"b":1,"a":2}"#).out,
        "{\"a\":2,\"b\":1}\n"
    );
    assert_eq!(jq(&["--tab", "."], "[1]").out, "[\n\t1\n]\n");
    assert_eq!(jq(&["--indent", "1", "."], "[1]").out, "[\n 1\n]\n");
    assert_eq!(jq(&["--indent", "0", "."], "[1, 2]").out, "[1,2]\n");
    assert_eq!(jq(&["--seq", "-c", "."], "1").out, "\u{1e}1\n");
    assert_eq!(
        jq(&["--to", "yaml", ".a"], r#"{"a":{"b":1}}"#).out,
        "---\nb: 1\n...\n"
    );
}

#[test]
fn ascii_with_raw_output() {
    let input = r#"["café", "line\n2", "plain", "a\u0000b", 3]"#;
    let expected = r#""caf\u00e9"
"line\n2"
"plain"
"a\u0000b"
3
"#;
    for flag in ["-ra", "-ar"] {
        let result = jq(&[flag, ".[]"], input);
        assert_eq!(result.code, 0);
        assert_eq!(result.out, expected);
    }
    let joined = jq(&["-ja", ".[]"], input);
    assert_eq!(joined.code, 0);
    assert_eq!(joined.out, expected.replace('\n', ""));
    let nul = jq(&["-a", "--raw-output0", ".[]"], input);
    assert_eq!(nul.code, 0);
    assert_eq!(nul.out, expected.replace('\n', "\0"));

    let string = r#""café""#;
    let escaped = r#""caf\u00e9""#;
    for (flags, separator) in [
        (vec!["-raC", "."], "\n"),
        (vec!["-jaC", "."], ""),
        (vec!["--raw-output0", "-aC", "."], "\0"),
    ] {
        let result = jq(&flags, string);
        assert_eq!(result.code, 0);
        assert_eq!(result.out, format!("{escaped}{separator}"));
    }
}

#[test]
fn arguments() {
    assert_eq!(lines(&["-n", "--arg", "x", "v", "$x"], ""), [r#""v""#]);
    assert_eq!(
        lines(&["-n", "--argjson", "x", "{\"a\":1}", "$x.a"], ""),
        ["1"]
    );
    assert_eq!(
        lines(&["-n", "--argjson", "x", "'[2]'", "$x[0]"], ""),
        ["2"]
    );
    assert_eq!(
        lines(&["-nc", "$ARGS.positional", "--args", "a", "b"], ""),
        [r#"["a","b"]"#]
    );
    assert_eq!(
        lines(&["-nc", "$ARGS.positional", "--jsonargs", "1", "{}"], ""),
        ["[1,{}]"]
    );
    assert_eq!(
        lines(&["-nc", "--arg", "k", "v", "$ARGS.named"], ""),
        [r#"{"k":"v"}"#]
    );
    assert_eq!(lines(&["-n", "$ENV.JQ_RUST_TEST"], "").len(), 1);
    // CMD passes single quotes through
    assert_eq!(lines(&["'.a'"], r#"{"a":1}"#), ["1"]);
    assert_eq!(lines(&["-n", "-1"], ""), ["-1"]);
}

#[test]
fn exit_codes() {
    assert_eq!(jq(&["-e", ".a"], "{}").code, 1);
    assert_eq!(jq(&["-e", "empty"], "{}").code, 4);
    assert_eq!(jq(&["-e", ".a"], r#"{"a":1}"#).code, 0);
    assert_eq!(jq(&["--bogus"], "").code, 2);

    let compile = jq(&[".["], "{}");
    assert_eq!(compile.code, 3);
    assert!(compile.err.contains("error"), "{}", compile.err);

    let input = jq(&["."], "{bad json");
    assert_eq!(input.code, 2, "{}", input.err);

    // an uncaught error skips that input and goes on with the next one
    let runtime = jq(&[".a"], r#"1 {"a":2}"#);
    assert_eq!(runtime.code, 5);
    assert_eq!(runtime.out, "2\n");
    assert!(
        runtime.err.to_lowercase().contains("cannot index"),
        "{}",
        runtime.err
    );

    assert_eq!(jq(&["-n", "halt_error(7)"], "").code, 7);
}
