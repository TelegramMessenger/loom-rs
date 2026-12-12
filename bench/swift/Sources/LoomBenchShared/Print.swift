import LoomCore

public func esc(_ s: String) -> String {
    var o = "\""
    for u in s.unicodeScalars {
        if u.value >= 0x20, u.value < 0x7f, u != "\"", u != "\\" {
            o.unicodeScalars.append(u)
        } else {
            o += "\\u{" + String(u.value, radix: 16) + "}"
        }
    }
    return o + "\""
}

public func val(_ v: Value) -> String {
    switch v {
    case .null: return "null"
    case let .bool(b): return b ? "true" : "false"
    case let .int(i): return "\(i)"
    case let .double(d): return "d" + String(d.bitPattern, radix: 16)
    case let .string(s): return esc(s)
    case let .list(items): return "[" + items.map(val).joined(separator: " ") + "]"
    case let .record(r): return "{" + r.map { "\(esc($0.key)): \(val($0.value))" }.joined(separator: " ") + "}"
    case let .spans(s): return "(spans \(esc(s.string)) \(val(s.asValueList())))"
    }
}

public func fnv(_ s: String) -> String {
    var h: UInt64 = 0xcbf29ce484222325
    for b in s.utf8 {
        h ^= UInt64(b)
        h = h &* 0x100000001b3
    }
    return String(h, radix: 16)
}
