//! Reads `include/loom.h` and `include/views/loom.h` and generates both sides of the check of each: a C file that
//! reports the header's sizes, offsets and constants, and Rust code that reports the same of `loom_engine::ffi` or
//! `loom_engine::ffi::views` and names every type and function the header declares, with the type Rust must give it.
//! The parser knows only the forms loom.h uses, and stops on anything else.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct CType {
    constant: bool,
    base: String,
    stars: usize,
}

#[derive(Debug)]
enum Member {
    Field { name: String, ty: CType, array: Option<usize> },
    Callback { name: String, ret: CType, params: Vec<CType> },
    Union { name: String, members: Vec<Member> },
    Struct { name: String, members: Vec<Member> },
}

#[derive(Default)]
struct Header {
    constants: Vec<String>,
    aliases: Vec<(String, CType)>,
    opaque: BTreeSet<String>,
    structs: Vec<(String, Vec<Member>)>,
    functions: Vec<(String, CType, Vec<CType>)>,
}

struct Parser {
    tokens: Vec<String>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> &str {
        self.tokens.get(self.at).map_or("", String::as_str)
    }

    fn next(&mut self) -> String {
        let token = self.tokens.get(self.at).cloned().unwrap_or_else(|| panic!("loom.h ends too soon"));
        self.at += 1;
        token
    }

    fn expect(&mut self, token: &str) {
        let found = self.next();
        assert_eq!(found, token, "loom.h: expected `{token}`, found `{found}` at token {}", self.at);
    }

    fn done(&self) -> bool {
        self.at >= self.tokens.len()
    }

    fn ty(&mut self) -> CType {
        let constant = self.peek() == "const";
        if constant {
            self.next();
        }
        let base = self.next();
        assert!(is_name(&base), "loom.h: `{base}` is not a type");
        let mut stars = 0;
        while self.peek() == "*" {
            self.next();
            stars += 1;
        }
        assert_ne!(self.peek(), "const", "loom.h: a const pointer is not handled");
        CType { constant, base, stars }
    }

    fn params(&mut self) -> Vec<CType> {
        self.expect("(");
        let mut params = Vec::new();
        if self.peek() == "void" && self.tokens[self.at + 1] == ")" {
            self.next();
        }
        while self.peek() != ")" {
            let mut ty = self.ty();
            if is_name(self.peek()) {
                self.next();
            }
            if self.peek() == "[" {
                self.next();
                self.next();
                self.expect("]");
                ty.stars += 1;
            }
            params.push(ty);
            if self.peek() == "," {
                self.next();
            }
        }
        self.expect(")");
        params
    }

    fn members(&mut self) -> Vec<Member> {
        self.expect("{");
        let mut members = Vec::new();
        while self.peek() != "}" {
            if self.peek() == "union" || self.peek() == "struct" {
                let union = self.next() == "union";
                let inner = self.members();
                let name = self.next();
                self.expect(";");
                members.push(if union {
                    Member::Union { name, members: inner }
                } else {
                    Member::Struct { name, members: inner }
                });
                continue;
            }
            let ty = self.ty();
            if self.peek() == "(" {
                self.next();
                self.expect("*");
                let name = self.next();
                self.expect(")");
                let params = self.params();
                self.expect(";");
                members.push(Member::Callback { name, ret: ty, params });
                continue;
            }
            loop {
                let mut field = ty.clone();
                while self.peek() == "*" {
                    self.next();
                    field.stars += 1;
                }
                let name = self.next();
                let mut array = None;
                if self.peek() == "[" {
                    self.next();
                    array = Some(self.next().parse().expect("loom.h: an array without a number"));
                    self.expect("]");
                }
                members.push(Member::Field { name, ty: field, array });
                if self.next() == ";" {
                    break;
                }
            }
        }
        self.expect("}");
        members
    }
}

fn is_name(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
}

fn tokenize(source: &str, header: &mut Header) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut skipping = false;
    for line in source.lines() {
        let line = line.split("//").next().unwrap().trim();
        if let Some(directive) = line.strip_prefix('#') {
            let words: Vec<&str> = directive.split_whitespace().collect();
            match words.as_slice() {
                ["ifdef", "__cplusplus"] => skipping = true,
                ["endif"] => skipping = false,
                ["define", name, _] => header.constants.push(name.to_string()),
                ["pragma", "once"] | ["include", _] => {}
                _ => panic!("loom.h: `#{directive}` is not handled"),
            }
            continue;
        }
        if skipping {
            continue;
        }
        let mut chars = line.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else if c.is_ascii_alphanumeric() || c == '_' {
                let mut word = String::new();
                while let Some(&c) = chars.peek().filter(|c| c.is_ascii_alphanumeric() || **c == '_') {
                    word.push(c);
                    chars.next();
                }
                tokens.push(word);
            } else {
                assert!("{}()[];,*=".contains(c), "loom.h: `{c}` is not handled");
                tokens.push(c.to_string());
                chars.next();
            }
        }
    }
    tokens
}

fn parse(source: &str) -> Header {
    let mut header = Header::default();
    let tokens = tokenize(source, &mut header);
    let mut parser = Parser { tokens, at: 0 };
    let mut defined = BTreeSet::new();
    while !parser.done() {
        match parser.peek() {
            "typedef" => {
                parser.next();
                if parser.peek() == "struct" {
                    parser.next();
                    let name = parser.next();
                    if parser.peek() == "{" {
                        let members = parser.members();
                        parser.expect(&name);
                        defined.insert(name.clone());
                        header.structs.push((name, members));
                    } else {
                        parser.expect(&name);
                        header.opaque.insert(name);
                    }
                } else {
                    let ty = parser.ty();
                    let name = parser.next();
                    header.aliases.push((name, ty));
                }
                parser.expect(";");
            }
            "struct" => {
                parser.next();
                let name = parser.next();
                let members = parser.members();
                parser.expect(";");
                defined.insert(name.clone());
                header.structs.push((name, members));
            }
            "enum" => {
                parser.next();
                parser.expect("{");
                while parser.peek() != "}" {
                    header.constants.push(parser.next());
                    if parser.peek() == "=" {
                        parser.next();
                        parser.next();
                    }
                    if parser.peek() == "," {
                        parser.next();
                    }
                }
                parser.expect("}");
                parser.expect(";");
            }
            _ => {
                let ret = parser.ty();
                let name = parser.next();
                let params = parser.params();
                parser.expect(";");
                header.functions.push((name, ret, params));
            }
        }
    }
    header.opaque.retain(|name| !defined.contains(name));
    header
}

fn rust_name(name: &str) -> String {
    if name == "as" { "as_".to_string() } else { name.to_string() }
}

fn pascal(name: &str) -> String {
    name.split('_').map(|part| part[..1].to_uppercase() + &part[1..]).collect()
}

fn rust_type(ty: &CType) -> String {
    let base = match ty.base.as_str() {
        "void" if ty.stars == 0 => "()",
        "void" => "c_void",
        "bool" => "bool",
        "char" => "c_char",
        "uint8_t" => "u8",
        "uint32_t" => "u32",
        "uint64_t" => "u64",
        "int64_t" => "i64",
        "size_t" => "usize",
        "double" => "f64",
        other => other,
    };
    let mut result = base.to_string();
    for level in 0..ty.stars {
        let kind = if level == 0 && ty.constant { "*const" } else { "*mut" };
        result = format!("{kind} {result}");
    }
    result
}

fn rust_function(ret: &CType, params: &[CType]) -> String {
    let params: Vec<String> = params.iter().map(rust_type).collect();
    let ret = rust_type(ret);
    let ret = if ret == "()" { String::new() } else { format!(" -> {ret}") };
    format!("unsafe extern \"C\" fn({}){ret}", params.join(", "))
}

struct Output {
    c: String,
    rust_entries: String,
    rust_types: String,
}

fn entry(output: &mut Output, name: &str, c: &str, rust: &str) {
    writeln!(output.c, "    {{ \"{name}\", (long long)({c}) }},").unwrap();
    writeln!(output.rust_entries, "        (\"{name}\", ({rust}) as i128),").unwrap();
}

// Where a struct's members are: in which outermost struct, at which C path, and how Rust reaches them.
struct Place<'a> {
    outer: &'a str,
    owner: String,
    c_path: String,
    rust_offset: String,
    rust_access: String,
    union: bool,
}

fn members(output: &mut Output, place: &Place, items: &[Member]) {
    let outer = place.outer;
    for member in items {
        let c_name = match member {
            Member::Field { name, .. }
            | Member::Callback { name, .. }
            | Member::Union { name, .. }
            | Member::Struct { name, .. } => name,
        };
        let name = rust_name(c_name);
        let c_member = if place.c_path.is_empty() { c_name.clone() } else { format!("{}.{c_name}", place.c_path) };
        let offset = if place.union {
            place.rust_offset.clone()
        } else {
            format!("{} + offset_of!({}, {name})", place.rust_offset, place.owner)
        };
        let access = format!("{}.{name}", place.rust_access);
        entry(output, &format!("offset {outer}.{c_member}"), &format!("offsetof({outer}, {c_member})"), &offset);
        match member {
            Member::Field { ty, array, .. } => {
                let rust = rust_type(ty);
                let rust = array.map_or(rust.clone(), |count| format!("[{rust}; {count}]"));
                writeln!(output.rust_types, "        let _: &{rust} = &{access};").unwrap();
            }
            Member::Callback { ret, params, .. } => {
                writeln!(output.rust_types, "        let _: &Option<{}> = &{access};", rust_function(ret, params))
                    .unwrap();
            }
            Member::Union { members: inner, .. } | Member::Struct { members: inner, .. } => {
                let ty = format!("{outer}{}", pascal(c_name));
                writeln!(output.rust_types, "        let _: &{ty} = &{access};").unwrap();
                entry(
                    output,
                    &format!("size {outer}.{c_member}"),
                    &format!("sizeof((({outer}*)0)->{c_member})"),
                    &format!("size_of::<{ty}>()"),
                );
                let inner_place = Place {
                    outer,
                    owner: ty,
                    c_path: c_member,
                    rust_offset: offset,
                    rust_access: access,
                    union: matches!(member, Member::Union { .. }),
                };
                members(output, &inner_place, inner);
            }
        }
    }
}

fn generate(header: &Header, prefix: &str) -> Output {
    let mut output = Output { c: String::new(), rust_entries: String::new(), rust_types: String::new() };
    output.c.push_str("#include <stddef.h>\n#include \"loom.h\"\n\n");
    output.c.push_str("typedef struct LoomAbiEntry { const char* name; long long value; } LoomAbiEntry;\n\n");
    output.c.push_str("static const LoomAbiEntry entries[] = {\n");

    for name in &header.constants {
        entry(&mut output, &format!("const {name}"), name, name);
    }
    for (name, ty) in &header.aliases {
        writeln!(output.rust_types, "        let _: Option<{name}> = None::<{}>;", rust_type(ty)).unwrap();
    }
    for name in &header.opaque {
        writeln!(output.rust_types, "        let _: Option<&{name}> = None;").unwrap();
    }
    for (name, items) in &header.structs {
        entry(&mut output, &format!("size {name}"), &format!("sizeof({name})"), &format!("size_of::<{name}>()"));
        entry(&mut output, &format!("align {name}"), &format!("_Alignof({name})"), &format!("align_of::<{name}>()"));
        writeln!(
            output.rust_types,
            "    }}
}}

#[allow(non_snake_case, unused_unsafe)]
fn check_{name}(value: &{name}) {{
    unsafe {{"
        )
        .unwrap();
        let place = Place {
            outer: name,
            owner: name.clone(),
            c_path: String::new(),
            rust_offset: "0".to_string(),
            rust_access: "value".to_string(),
            union: false,
        };
        members(&mut output, &place, items);
    }
    for (name, ret, params) in &header.functions {
        writeln!(output.rust_types, "        let _: {} = loom_engine::{name};", rust_function(ret, params)).unwrap();
    }

    output.c.push_str("};\n\nconst LoomAbiEntry* ");
    writeln!(output.c, "{prefix}_entries(size_t* count) {{").unwrap();
    output.c.push_str("    *count = sizeof(entries) / sizeof(entries[0]);\n    return entries;\n}\n\n");
    output.c.push_str("typedef void (*LoomAbiFunction)(void);\n\nstatic const LoomAbiFunction functions[] = {\n");
    for (name, _, _) in &header.functions {
        writeln!(output.c, "    (LoomAbiFunction)&{name},").unwrap();
    }
    output.c.push_str("};\n\nsize_t ");
    writeln!(output.c, "{prefix}_function_count(void) {{\n    size_t count = 0;").unwrap();
    output.c.push_str("    for (size_t i = 0; i < sizeof(functions) / sizeof(functions[0]); ++i) {\n");
    output.c.push_str("        count += functions[i] != NULL;\n    }\n    return count;\n}\n");
    output
}

fn compiler(header: &Path) -> cc::Build {
    let mut build = cc::Build::new();
    build.include(header).warnings(true).extra_warnings(true).warnings_into_errors(true);
    build
}

fn declared(header: &Header) -> BTreeMap<&str, String> {
    let structs = header.structs.iter().map(|(name, members)| (name.as_str(), format!("{members:?}")));
    let aliases = header.aliases.iter().map(|(name, ty)| (name.as_str(), format!("{ty:?}")));
    let opaque = header.opaque.iter().map(|name| (name.as_str(), String::new()));
    let constants = header.constants.iter().map(|name| (name.as_str(), String::new()));
    let functions = header.functions.iter().map(|(name, ret, params)| (name.as_str(), format!("{ret:?} {params:?}")));
    structs.chain(aliases).chain(opaque).chain(constants).chain(functions).collect()
}

fn names(name: &str, header: &Header, views: &Header, picked: impl Fn(Option<&String>, &String) -> bool) -> String {
    let header = declared(header);
    let views = declared(views);
    let names: Vec<&str> =
        views.iter().filter(|(name, is)| picked(header.get(*name), is)).map(|(name, _)| *name).collect();
    format!("pub const {name}: &[&str] = &{names:?};\n")
}

fn check(include: &Path, prefix: &str) -> (Header, PathBuf) {
    let header_path = include.join("loom.h");
    println!("cargo::rerun-if-changed={}", header_path.display());

    let header = parse(&fs::read_to_string(&header_path).unwrap());
    let output = generate(&header, prefix);
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    let abi_c = out.join(format!("{prefix}.c"));
    fs::write(&abi_c, &output.c).unwrap();
    let rust = format!(
        "pub fn rust_entries() -> Vec<(&'static str, i128)> {{\n    vec![\n{}    ]\n}}\n\n\
         #[allow(dead_code, clippy::all)]\npub unsafe fn types() {{\n    unsafe {{\n{}    }}\n}}\n\n\
         pub const FUNCTION_COUNT: usize = {};\n",
        output.rust_entries,
        output.rust_types,
        header.functions.len()
    );
    fs::write(out.join(format!("{prefix}.rs")), rust).unwrap();

    let c_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("c");
    let (c_name, cpp_name) = (format!("{prefix}_header_c"), format!("{prefix}_header_cpp"));

    let mut strict_c = compiler(include);
    strict_c.std("c11").flag_if_supported("-Wpedantic").define("HEADER", c_name.as_str());
    strict_c.file(c_dir.join("header.c")).compile(&c_name);

    let mut strict_cpp = compiler(include);
    strict_cpp.cpp(true).std("c++17").flag_if_supported("-Wpedantic").define("HEADER", cpp_name.as_str());
    strict_cpp.file(c_dir.join("header.cpp")).compile(&cpp_name);

    (header, abi_c)
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let include = manifest.join("../../include");
    let c_dir = manifest.join("c");
    println!("cargo::rerun-if-changed=c");

    let (header, abi_c) = check(&include, "loom_abi");
    compiler(&include).std("c11").file(abi_c).file(c_dir.join("port.c")).compile("loom_abi_c");

    let include = include.join("views");
    let (views, abi_c) = check(&include, "loom_views");
    let mut c = compiler(&include);
    c.std("c11").file(abi_c);
    for file in ["link.c", "view.c", "drawing.c"] {
        c.file(c_dir.join(file));
    }
    c.compile("loom_views_c");

    let different = names("DIFFERENT", &header, &views, |other, is| other.is_some_and(|other| other != is))
        + &names("ONLY_IN_VIEWS", &header, &views, |other, _| other.is_none())
        + &names("NOT_IN_VIEWS", &views, &header, |other, _| other.is_none());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("different.rs"), different).unwrap();
}
