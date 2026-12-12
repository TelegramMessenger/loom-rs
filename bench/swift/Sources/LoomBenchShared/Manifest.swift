import Foundation
import LoomCore

public struct Manifest: Decodable {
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

    public static func load(_ path: String) throws -> LoomLibrary {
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

