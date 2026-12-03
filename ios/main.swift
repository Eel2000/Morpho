import UIKit

/// A view that asks Rust for a frame and shows it. M0 draws with Skia's CPU
/// raster path; the Metal surface replaces this in milestone M1i.
final class MorphoView: UIView {
    override func draw(_ rect: CGRect) {
        let scale = window?.screen.scale ?? UIScreen.main.scale
        let width = Int(bounds.width * scale)
        let height = Int(bounds.height * scale)
        guard width > 0, height > 0, let ctx = UIGraphicsGetCurrentContext() else { return }

        let count = width * height * 4
        var pixels = [UInt8](repeating: 0, count: count)
        guard pixels.withUnsafeMutableBufferPointer({
            morpho_render_bgra(Int32(width), Int32(height), $0.baseAddress, count)
        }) else { return }

        let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
        let image: CGImage? = pixels.withUnsafeMutableBytes { buf in
            CGContext(data: buf.baseAddress, width: width, height: height, bitsPerComponent: 8,
                      bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info)?
                .makeImage()
        }
        if let image {
            ctx.draw(image, in: bounds)
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        setNeedsDisplay()
    }
}

final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        let controller = UIViewController()
        controller.view = MorphoView()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        self.window = window
        return true
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(AppDelegate.self))
