import Foundation
import LoomCore

struct Manifest: Decodable {
    struct Function: Decodable {
        struct Parameter: Decodable {
            let name: String
            let type: String
            let nullable: Bool
        }

        let name: String
        let parameters: [String]
        let parameterDetails: [Parameter]?
        let optional: Int
        let kind: String
        let access: String
        let summary: String
        let permission: String?
        let returnType: String?
        let examples: [String]?
    }

    let name: String
    let summary: String
    let functions: [Function]

    static func load(_ path: String) throws -> LoomLibrary {
        let manifest = try JSONDecoder().decode(Self.self, from: Data(contentsOf: URL(fileURLWithPath: path)))
        let functions = manifest.functions.map { function -> LoomFunction in
            let kind: LoomFunction.Kind = switch function.kind {
            case "source": .source
            case "action": .action
            case "async": .async
            default: .pure
            }
            let access = LoomAccess.allCases.first { $0.name == function.access }!
            let types = function.parameterDetails.flatMap { details in
                details.map(\.name) == function.parameters ? details.map { $0.type + ($0.nullable ? "?" : "") } : nil
            } ?? []
            return LoomFunction(function.name, function.parameters, parameterTypes: types, optional: function.optional,
                                kind: kind, access: access, returnType: function.returnType, permission: function.permission,
                                example: function.examples?.first, summary: function.summary)
        }
        return LoomLibrary(name: manifest.name, summary: manifest.summary, functions: functions)
    }
}

struct ManifestOut: Encodable {
    struct Function: Encodable {
        let name: String
        let parameters: [String]
        let optional: Int
        let kind: String
        let access: String
        let summary: String
    }

    let name: String
    let summary: String
    let functions: [Function]

    static func write(_ libraries: LoomLibraries, to folder: String) throws {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        for library in libraries.libraries.values {
            let functions = library.functions.map { f -> Function in
                let kind = switch f.kind {
                case .pure: "pure"
                case .action: "action"
                case .source: "source"
                case .async: "async"
                }
                return Function(name: f.name, parameters: f.parameters, optional: f.optional, kind: kind, access: f.access.name, summary: f.summary)
            }
            let data = try encoder.encode(ManifestOut(name: library.name, summary: library.summary, functions: functions))
            try data.write(to: URL(fileURLWithPath: folder).appendingPathComponent(library.name + ".json"))
        }
    }
}
