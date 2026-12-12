import Foundation
import LoomCompiler
import LoomCore

func fnv(_ s: String) -> String {
    var h: UInt64 = 0xcbf29ce484222325
    for b in s.utf8 {
        h ^= UInt64(b)
        h = h &* 0x100000001b3
    }
    return String(h, radix: 16)
}

struct Failure: Error { let text: String }

var libraries = LoomLibraries.standard.merged(with: LoomLibraries())
var prelude: String?

func compile(_ source: String) -> Result<String, Failure> {
    var warnings: [CompileError] = []
    do {
        let doc = try LoomCompiler.compile(source, prelude: prelude, libraries: libraries, trust: .app, warnings: { warnings.append($0) })
        return .success(dump(doc, warnings: warnings))
    } catch let error as CompileError {
        return .failure(Failure(text: "\(error.line):\(error.column) \(error.message)"))
    } catch {
        return .failure(Failure(text: "0:0 \(error)"))
    }
}

func outcome(_ source: String) -> String {
    switch compile(source) {
    case let .success(text): return "ok " + fnv(text)
    case let .failure(error): return error.text
    }
}

var arguments = Array(CommandLine.arguments.dropFirst())
if arguments.first == "--standard" {
    try! ManifestOut.write(LoomLibraries.standard, to: arguments[1])
    exit(0)
}
let folder = arguments.removeFirst()
while arguments.first == "--library" {
    libraries.declare(try! Manifest.load(arguments[1]))
    arguments.removeFirst(2)
}
if arguments.first == "--prelude" {
    prelude = try! String(contentsOfFile: arguments[1], encoding: .utf8)
    arguments.removeFirst(2)
}
for path in arguments {
    let source = try! String(contentsOfFile: path, encoding: .utf8)
    var out: [String] = []
    switch compile(source) {
    case let .success(text): out.append(text)
    case let .failure(error): out.append("error " + error.text)
    }
    let lines = source.unicodeScalars.split(separator: "\n", omittingEmptySubsequences: false).map { String(String.UnicodeScalarView($0)) }
    for n in 0..<lines.count {
        let head = lines[0..<n].joined(separator: "\n")
        let scalars = Array(lines[n].unicodeScalars)
        var half = String.UnicodeScalarView()
        half.append(contentsOf: scalars[0..<(scalars.count / 2)])
        out.append("half \(n): " + outcome(head + (n > 0 ? "\n" : "") + String(half)))
        var rest = lines
        rest.remove(at: n)
        out.append("drop \(n): " + outcome(rest.joined(separator: "\n")))
    }
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    try! (out.joined(separator: "\n") + "\n").write(toFile: folder + "/" + name + ".dump", atomically: true, encoding: .utf8)
}
