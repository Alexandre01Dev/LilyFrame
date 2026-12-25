import CLilyFrameEmbed
import Foundation

/// A call that failed: its status, and the library's sentence about it.
public struct LilyFrameError: LocalizedError, CustomStringConvertible {
    public struct Status: RawRepresentable, Hashable, Sendable {
        public let rawValue: UInt32
        public init(rawValue: UInt32) { self.rawValue = rawValue }

        /// The native library was not found, or could not be loaded.
        public static let noLibrary = Status(rawValue: .max)
        public static let invalidArgument = Status(rawValue: LFE_INVALID_ARGUMENT)
        /// A script for a site when the page there is another's (`run`).
        public static let nothing = Status(rawValue: LFE_NOTHING)
        public static let timeout = Status(rawValue: LFE_TIMEOUT)
        /// The page has been closed.
        public static let invalidView = Status(rawValue: LFE_INVALID_VIEW)
        public static let unsupported = Status(rawValue: LFE_UNSUPPORTED)
        public static let loadFailed = Status(rawValue: LFE_LOAD_FAILED)
        /// A fault inside the library ended the page.
        public static let panic = Status(rawValue: LFE_PANIC)
        public static let tooMany = Status(rawValue: LFE_TOO_MANY)
        public static let abiMismatch = Status(rawValue: LFE_ABI_MISMATCH)
        public static let alreadySet = Status(rawValue: LFE_ALREADY_SET)
        /// The page belongs to the thread of its first update, and this is another.
        public static let wrongThread = Status(rawValue: LFE_WRONG_THREAD)
        /// Called from inside a wake or a function that a page is calling, or while the page runs.
        public static let busy = Status(rawValue: LFE_BUSY)
        /// The page's function that was called failed: the message says why, and where.
        public static let callFailed = Status(rawValue: LFE_CALL_FAILED)
    }

    public let status: Status
    public let message: String

    public var description: String { "\(message) (status \(status.rawValue))" }
    public var errorDescription: String? { description }
}

/// The native library: found and loaded once, for the life of the process.
enum Library {
    private static let lock = NSLock()
    private static var loaded: (file: URL, functions: lilyframe_functions)?

    static func functions(from given: URL? = nil) throws -> lilyframe_functions {
        lock.lock()
        defer { lock.unlock() }
        if let loaded {
            if let given, given != loaded.file {
                throw LilyFrameError(status: .alreadySet, message: "the library is loaded already, from \(loaded.file.path)")
            }
            return loaded.functions
        }
        let places = places(given)
        guard let file = places.first(where: isFile) else {
            let looked = places.map(\.path).joined(separator: ", ")
            let message = "the LilyFrame library is not there: looked for \(looked) (bindings/build.sh makes it)"
            throw LilyFrameError(status: .noLibrary, message: message)
        }
        let functions = try load(file)
        loaded = (file, functions)
        return functions
    }

    /// Where the library may be, the likeliest first.
    static func places(_ given: URL?) -> [URL] {
        let name = "liblilyframe_embed.dylib"
        let told = ProcessInfo.processInfo.environment["LILYFRAME_EMBED"].map { URL(fileURLWithPath: $0) }
        let program = Bundle.main.executableURL?.resolvingSymlinksInPath().deletingLastPathComponent()
        var places = [given, told] + [Bundle.main.privateFrameworksURL, program].map { $0?.appendingPathComponent(name) }
        #if DEBUG
        // (Never in an application that ships: its user's machine may have something else at that path.)
        let package = (0..<3).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
        places.append(package.deletingLastPathComponent().appendingPathComponent("lib/\(name)"))
        #endif
        return places.compactMap { $0 }
    }

    private static func isFile(_ url: URL) -> Bool {
        var folder: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &folder) && !folder.boolValue
    }

    static func load(_ file: URL) throws -> lilyframe_functions {
        let functions = UnsafeMutablePointer<lilyframe_functions>.allocate(capacity: 1)
        defer { functions.deallocate() }
        var abi: UInt32 = 0
        if let why = lilyframe_load(file.path, functions, &abi) {
            throw LilyFrameError(status: .noLibrary, message: "\(file.path): \(String(cString: why))")
        }
        guard abi == LFE_ABI_VERSION else {
            let message = "\(file.path): the library has ABI \(abi), this package is made for ABI \(LFE_ABI_VERSION)"
            throw LilyFrameError(status: .abiMismatch, message: message)
        }
        return functions.pointee
    }
}
