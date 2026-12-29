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
    fn address(page: &Path) -> String {
        let page = page.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
        format!("file:///{}", page.trim_start_matches('/').replace(':', "%3A"))
    }

    fn open(page: &Path) -> Editor {
        let mut server = Command::new(env!("CARGO_BIN_EXE_loom-server"));
        let mut server = server.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let input = server.stdin.take().unwrap();
        let output = BufReader::new(server.stdout.take().unwrap());
        Editor { server, input, output, page: Editor::address(page), asked: 0 }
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
    let typed = text.lines().count() - 1;
    let mut editor = Editor::open(&page);
    let about = editor.ask("initialize", 0, 0);
    assert_eq!(field(&about, "capabilities.hoverProvider"), &Value::Bool(true));
    editor.tell(&text, true);
    assert_eq!(editor.mistakes(), Value::list(vec![]));

    let open = text.strip_suffix("\n}").unwrap();
    editor.tell(&format!("{open}\nText(l10n(\"\").pad\n}}"), false);
    let mistakes = editor.mistakes();
    assert_eq!(field(&mistakes, "0.severity").as_int(), Some(1));
    assert!(field(&mistakes, "0.range.start.line").as_int() >= Some(typed as i64));

    let keys = editor.ask("textDocument/completion", typed, 11);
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

#[test]
fn two_open_pages_do_not_contradict_each_other_about_a_name() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("one-advice");
    std::fs::create_dir_all(&folder).unwrap();
    let [parts, a, b] = ["parts.loom", "a.loom", "b.loom"].map(|name| folder.join(name));
    let page = |own: &str| {
        format!("// converted\nimport \"./parts.loom\"\ncomponent Page {{\n{own}    Text(\"\\(Size)\")\n}}\n")
    };
    let texts = [page("    let size = 1\n"), page("")];
    std::fs::write(&parts, "// converted\nlet Size = 1\n").unwrap();
    std::fs::write(&a, &texts[0]).unwrap();
    std::fs::write(&b, &texts[1]).unwrap();
    let mut editor = Editor::open(&b);
    editor.ask("initialize", 0, 0);
    editor.tell(&texts[1], true);
    editor.page = Editor::address(&a);
    editor.tell(&texts[0], true);
    editor.page = Editor::address(&parts);
    loop {
        let told = editor.mistakes();
        let told = told.as_list().unwrap();
        let messages: Vec<&str> = told.iter().map(|one| field(one, "message").as_str().unwrap()).collect();
        if messages.iter().any(|one| one.ends_with("since `size` is taken")) {
            assert_eq!(messages.len(), 1, "{messages:?}");
            break;
        }
    }
    editor.ask("shutdown", 0, 0);
    editor.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(editor.server.wait().unwrap().success());
}

#[test]
fn a_converted_page_is_served() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/language/first.loom");
    let mut editor = Editor::open(&page);
    let text = "// converted
type Step { id: int, title: string }
component Page {
    state steps: [Step] = []
    Text(\"\\(steps.count())\").opacity(1).opacity(0.5)
}";
    editor.ask("initialize", 0, 0);
    editor.tell(text, true);
    let mistakes = editor.mistakes();
    let message = field(&mistakes, "0.message").as_str().unwrap();
    assert!(message.ends_with("\nLeave one out"), "{message}");
    assert_eq!(field(&mistakes, "0.relatedInformation.0.location.uri").as_str(), Some(editor.page.as_str()));
    assert_eq!(field(&mistakes, "0.relatedInformation.0.location.range.start.line").as_int(), Some(4));

    let hover = editor.ask("textDocument/hover", 4, 14);
    assert_eq!(field(&hover, "contents.value").as_str(), Some("```loom\nstate steps: [Step]\n```"));
    let definition = editor.ask("textDocument/definition", 4, 14);
    assert_eq!(field(&definition, "range.start.line").as_int(), Some(3));
    assert_eq!(field(&definition, "range.start.character").as_int(), Some(10));

    editor
        .tell(&text.replace("Text(\"\\(steps.count())\").opacity(1).opacity(0.5)", "Text(\"a\").foreground(w"), false);
    let offered = editor.ask("textDocument/completion", 4, 26);
    let white = offered.as_list().unwrap().iter().find(|item| field(item, "label").as_str() == Some(".white")).unwrap();
    assert_eq!(field(white, "filterText").as_str(), Some("white"));
    assert_eq!(field(white, "textEdit.range.start.character").as_int(), Some(25));
    editor.ask("shutdown", 0, 0);
    editor.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(editor.server.wait().unwrap().success());
}
