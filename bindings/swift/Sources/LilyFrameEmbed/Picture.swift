import CLilyFrameEmbed
import CoreGraphics
import Foundation
import IOSurface

extension LilyFrame {
    /// What is known of a picture.
    public struct Frame: Equatable, Sendable {
        /// Larger for a later picture; 0 is no picture.
        public var number: UInt64 = 0
        /// Its pixels.
        public var width = 0, height = 0
        /// Bytes from a row to the next.
        public var stride = 0
        /// Its pixels per point.
        public var scale: CGFloat = 1
        /// What changed since the picture the application had, in the picture's pixels; the whole of it when its size changed.
        public var dirty: [CGRect] = []

        init() {}

        init(_ raw: lfe_frame) {
            (number, width, height) = (raw.number, Int(raw.width), Int(raw.height))
            (stride, scale) = (Int(raw.stride), CGFloat(raw.scale))
            dirty = withUnsafeBytes(of: raw.dirty) { bytes in
                bytes.bindMemory(to: lfe_rect.self).prefix(Int(raw.dirty_count)).map {
                    CGRect(x: Int($0.x), y: Int($0.y), width: Int($0.width), height: Int($0.height))
                }
            }
        }
    }

    /// A picture held without a copy: BGRA, premultiplied, sRGB, unchanged while this object lives, whatever the page does,
    /// also after its end. Metal, OpenGL and Core Animation read it where it is. Four at most at a time: hold one or two, and
    /// let one go once the graphics card has finished reading it.
    public final class Surface: @unchecked Sendable {
        public let surface: IOSurfaceRef
        public let frame: Frame
        private let token: UInt64
        private let release: @convention(c) (UInt64) -> UInt32

        init?(_ raw: lfe_frame, release: @escaping @convention(c) (UInt64) -> UInt32) {
            guard let surface = raw.surface else {
                _ = release(raw.token)
                return nil
            }
            self.surface = Unmanaged<IOSurfaceRef>.fromOpaque(surface).takeUnretainedValue()
            (frame, token, self.release) = (Frame(raw), raw.token, release)
        }

        deinit { _ = release(token) }
    }

    /// The application's own copy of a page's newest picture, brought up to date by `refresh`.
    public struct Picture: Sendable {
        let view: lfe_view
        public internal(set) var frame = Frame()
        /// `frame.height` rows of `frame.stride` bytes at least, the top one first: BGRA, premultiplied, sRGB.
        public internal(set) var pixels: [UInt8] = []

        public init() { self.init(view: 0) }
        init(view: lfe_view) { self.view = view }
    }
}
