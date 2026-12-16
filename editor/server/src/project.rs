use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use loom_compiler::libraries::{Libraries, Library};
use loom_page::json;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    pub prelude: Option<PathBuf>,
    pub strings: Option<PathBuf>,
    pub libraries: Vec<PathBuf>,
    pub pixels: bool,
}

#[derive(Default)]
pub struct Files {
    pub open: HashMap<PathBuf, String>,
}

impl Files {
    pub fn read(&self, path: &Path) -> Option<String> {
        self.open.get(&key(path)).cloned().or_else(|| fs::read_to_string(path).ok())
    }

    fn exists(&self, path: &Path) -> bool {
        self.open.contains_key(&key(path)) || path.is_file()
    }

    pub fn project(&self, page: &Path) -> Project {
        for folder in page.ancestors().skip(1) {
            let settings = folder.join("loom.json");
            if let Some(project) = fs::read(&settings).ok().and_then(|text| from_settings(folder, &text)) {
                return project;
            }
            let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
            let mut projects: Vec<PathBuf> = files.filter(|p| p.extension().is_some_and(|e| e == "csproj")).collect();
            projects.sort();
            for path in projects {
                if let Some(project) = fs::read_to_string(path).ok().and_then(|text| from_project(folder, &text)) {
                    return project;
                }
            }
        }
        Project { root: page.parent().map(Path::to_path_buf).unwrap_or_default(), ..Project::default() }
    }

    pub fn module(&self, project: &Project, importer: &Path, path: &str) -> Result<PathBuf, String> {
        let file = clean(&importer.parent().unwrap_or(Path::new("")).join(path));
        if !key(&file).starts_with(key(&project.root)) {
            return Err("the module path leaves the source folder".into());
        }
        if self.exists(&file) { Ok(file) } else { Err(format!("there is no {}", file.display())) }
    }
}

impl Project {
    pub fn libraries(&self) -> Libraries {
        let mut libraries = Libraries::standard();
        for path in &self.libraries {
            let library = fs::read_to_string(path).ok().and_then(|text| Library::from_json(&text).ok());
            if let Some(library) = library {
                libraries.declare(library);
            }
        }
        libraries
    }

    pub fn keys(&self) -> Vec<(String, String)> {
        let text = self.strings.as_ref().and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default();
        let mut out = Vec::new();
        for entry in text.split("<string ").skip(1) {
            let Some((_, rest)) = entry.split_once("name=\"") else { continue };
            let Some((name, rest)) = rest.split_once('"') else { continue };
            let value = rest.split_once('>').and_then(|(_, r)| r.split_once("</string>")).map_or("", |(v, _)| v);
            out.push((name.to_owned(), value.to_owned()));
        }
        out
    }
}

pub fn key(path: &Path) -> PathBuf {
    if cfg!(windows) { PathBuf::from(path.to_string_lossy().to_lowercase()) } else { path.to_path_buf() }
}

pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => _ = out.pop(),
            other => out.push(other),
        }
    }
    out
}

fn from_settings(folder: &Path, text: &[u8]) -> Option<Project> {
    let value = json::read(text, 1 << 12, 8, false)?;
    let settings = value.as_record()?;
    let path = |name: &str| settings.get(name).and_then(|v| v.as_str()).map(|p| clean(&folder.join(p)));
    let libraries = settings.get("libraries").and_then(|v| v.as_list()).unwrap_or_default();
    Some(Project {
        root: path("root").unwrap_or_else(|| folder.to_path_buf()),
        prelude: path("prelude"),
        strings: path("strings"),
        libraries: libraries.iter().filter_map(|v| v.as_str()).map(|p| clean(&folder.join(p))).collect(),
        pixels: settings.get("pixels").is_some_and(|v| v.is_truthy()),
    })
}

fn from_project(folder: &Path, text: &str) -> Option<Project> {
    let path = |name: &str| {
        let (_, rest) = text.split_once(&format!("<{name}>"))?;
        let (value, _) = rest.split_once(&format!("</{name}>"))?;
        let value = value.replace("$(MSBuildProjectDirectory)", ".").replace("$(MSBuildThisFileDirectory)", "./");
        let value = if cfg!(windows) { value } else { value.replace('\\', "/") };
        (!value.contains("$(")).then(|| clean(&folder.join(value.trim())))
    };
    let uses = text.contains("<LoomPage ") || text.contains("<LoomPrelude>");
    uses.then(|| Project {
        root: path("LoomRoot").unwrap_or_else(|| folder.to_path_buf()),
        prelude: path("LoomPrelude"),
        strings: path("LoomStrings"),
        ..Project::default()
    })
}

pub fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let (host, rest) = rest.split_at(rest.find('/')?);
    let mut bytes = Vec::with_capacity(rest.len());
    let mut given = rest.bytes();
    while let Some(b) = given.next() {
        if b != b'%' {
            bytes.push(b);
            continue;
        }
        let mut digit = || (given.next()? as char).to_digit(16);
        bytes.push((digit()? * 16 + digit()?) as u8);
    }
    let text = String::from_utf8(bytes).ok()?;
    if !cfg!(windows) {
        return Some(clean(Path::new(&text)));
    }
    let text = text.replace('/', "\\");
    if !host.is_empty() && host != "localhost" {
        return Some(clean(Path::new(&format!("\\\\{host}{text}"))));
    }
    Some(clean(Path::new(text.trim_start_matches('\\'))))
}

pub fn uri_of(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(match text.as_bytes() {
        [b'/', b'/', ..] => "file:",
        [b'/', ..] => "file://",
        _ => "file:///",
    });
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_paths() {
        let there = if cfg!(windows) { "c:\\My code\\é.loom" } else { "/c:/My code/é.loom" };
        assert_eq!(path_of("file:///c%3A/My%20code/x/../%C3%A9.loom"), Some(PathBuf::from(there)));
        assert_eq!(path_of(&uri_of(Path::new(there))), Some(PathBuf::from(there)));
        assert_eq!(path_of("untitled:1"), None);
    }

    #[test]
    fn a_project_says_where_its_files_are() {
        let folder = Path::new(if cfg!(windows) { "C:\\app" } else { "/app" });
        let text = "<Project><LoomPrelude>Pages\\p.loom</LoomPrelude><LoomStrings>$(Here)s.xml</LoomStrings></Project>";
        let project = from_project(folder, text).unwrap();
        assert_eq!(project.prelude, Some(folder.join("Pages").join("p.loom")));
        assert_eq!((project.root, project.strings), (folder.to_path_buf(), None));
        assert!(from_project(folder, "<Project />").is_none());
        let project = from_settings(folder, br#"{"prelude": "../p.loom", "pixels": true}"#).unwrap();
        assert_eq!(project.prelude, Some(folder.parent().unwrap().join("p.loom")));
        assert!(project.pixels);
    }
}
