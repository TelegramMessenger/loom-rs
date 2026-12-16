use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use loom_page::{Value, json};

struct Editor {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    page: String,
    asked: usize,
}

fn field<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(value, |value, name| match (value, name.parse::<usize>()) {
        (Value::List(items), Ok(at)) => items.get(at).unwrap_or(&Value::Null),
        _ => value.as_record().and_then(|r| r.get(name)).unwrap_or(&Value::Null),
    })
}

impl Editor {
    fn open(page: &Path) -> Editor {
        let mut server = Command::new(env!("CARGO_BIN_EXE_loom-server"));
        let mut server = server.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let input = server.stdin.take().unwrap();
        let output = BufReader::new(server.stdout.take().unwrap());
        let page = page.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
        let page = format!("file:///{}", page.trim_start_matches('/').replace(':', "%3A"));
        Editor { server, input, output, page, asked: 0 }
    }

    fn send(&mut self, body: &str) {
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.input.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let length = line.trim().strip_prefix("Content-Length: ").unwrap().parse().unwrap();
        self.output.read_line(&mut line).unwrap();
        let mut body = vec![0; length];
        self.output.read_exact(&mut body).unwrap();
        json::read(&body, 1 << 20, 64, false).unwrap()
    }

    fn ask(&mut self, method: &str, line: usize, character: usize) -> Value {
        self.asked += 1;
        let place = format!(r#""position":{{"line":{line},"character":{character}}}"#);
        let parameters = format!(r#"{{"textDocument":{{"uri":"{}"}},{place}}}"#, self.page);
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":{},"method":"{method}","params":{parameters}}}"#, self.asked));
        loop {
            let answer = self.receive();
            if field(&answer, "id").as_int() == Some(self.asked as i64) {
                return field(&answer, "result").clone();
            }
        }
    }

    fn tell(&mut self, text: &str, first: bool) {
        let mut quoted = String::new();
        for c in text.chars() {
            match c {
                '"' | '\\' => quoted.extend(['\\', c]),
                '\n' => quoted += "\\n",
                '\r' => quoted += "\\r",
                c => quoted.push(c),
            }
        }
        let uri = &self.page;
        let body = if first {
            format!(r#""textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","text":"{quoted}"}}}}"#)
        } else {
            let document = format!(r#""textDocument":{{"uri":"{uri}","version":2}}"#);
            format!(r#""textDocument/didChange","params":{{{document},"contentChanges":[{{"text":"{quoted}"}}]}}"#)
        };
        self.send(&format!(r#"{{"jsonrpc":"2.0","method":{body}}}"#));
    }

    fn mistakes(&mut self) -> Value {
        loop {
            let message = self.receive();
            let method = field(&message, "method").as_str() == Some("textDocument/publishDiagnostics");
            if method && field(&message, "params.uri").as_str() == Some(&self.page) {
                return field(&message, "params.diagnostics").clone();
            }
        }
    }
}

#[test]
fn an_editor_is_served() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../windows/presenter/app/Views/Notifications.loom");
    let text = std::fs::read_to_string(&page).unwrap().replace("\r\n", "\n").trim_end().to_owned();
    let lines = text.lines().count();
    let mut editor = Editor::open(&page);
    let about = editor.ask("initialize", 0, 0);
    assert_eq!(field(&about, "capabilities.hoverProvider"), &Value::Bool(true));
    editor.tell(&text, true);
    assert_eq!(editor.mistakes(), Value::list(vec![]));

    editor.tell(&format!("{text}\nText(l10n(\"\").pad"), false);
    let mistakes = editor.mistakes();
    assert_eq!(field(&mistakes, "0.severity").as_int(), Some(1));
    assert!(field(&mistakes, "0.range.start.line").as_int() >= Some(lines as i64));

    let keys = editor.ask("textDocument/completion", lines, 11);
    let labels: Vec<&str> = keys.as_list().unwrap().iter().filter_map(|i| field(i, "label").as_str()).collect();
    assert!(labels.contains(&"InAppSounds"), "{labels:?}");

    let (line, character) =
        text.lines().enumerate().find_map(|(i, l)| l.find("SettingsCheckBox(").map(|at| (i, at))).unwrap();
    let hover = editor.ask("textDocument/hover", line, character + 3);
    assert!(field(&hover, "contents.value").as_str().unwrap().contains("component SettingsCheckBox("));
    assert_eq!(field(&hover, "range.start.character").as_int(), Some(character as i64));
    let definition = editor.ask("textDocument/definition", line, character + 3);
    assert!(field(&definition, "uri").as_str().unwrap().ends_with("Pages/unigram.prelude.loom"));
    assert!(field(&definition, "range.start.line").as_int() > Some(0));

    editor.tell(&text, false);
    assert_eq!(editor.mistakes(), Value::list(vec![]));
    assert_eq!(editor.ask("textDocument/nothing", 0, 0), Value::Null);
    editor.ask("shutdown", 0, 0);
    editor.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(editor.server.wait().unwrap().success());
}
