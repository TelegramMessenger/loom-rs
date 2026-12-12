import Foundation

func fnv(_ s: String) -> String {
    var h: UInt64 = 0xcbf29ce484222325
    for b in s.utf8 {
        h ^= UInt64(b)
        h = h &* 0x100000001b3
    }
    return String(h, radix: 16)
}

func parse(_ source: String) -> Result<FileAST, CompileError> {
    do {
        var lexer = Lexer(source)
        var parser = Parser(try lexer.tokens(), recordsViewSpans: true)
        return .success(try parser.file())
    } catch let error as CompileError {
        return .failure(error)
    } catch {
        fatalError("\(error)")
    }
}

func outcome(_ source: String) -> String {
    switch parse(source) {
    case let .success(file): return "ok " + fnv(dump(file))
    case let .failure(error): return "\(error.line):\(error.column) \(error.message)"
    }
}

let arguments = CommandLine.arguments.dropFirst()
let folder = arguments.first!
for path in arguments.dropFirst() {
    let source = try! String(contentsOfFile: path, encoding: .utf8)
    var out: [String] = []
    switch parse(source) {
    case let .success(file): out.append(dump(file))
    case let .failure(error): out.append("error \(error.line):\(error.column) \(error.message)")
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
    try! (out.joined(separator: "\n") + "\n").write(toFile: folder + "/" + URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent + ".ast", atomically: true, encoding: .utf8)
}
