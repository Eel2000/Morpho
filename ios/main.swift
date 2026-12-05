import UIKit

/// Shows the frames Rust draws. Frames run on a `CADisplayLink` that is
/// paused whenever the app has nothing new to show, so an idle app costs no
/// CPU. Skia draws on the CPU into `pixels`; the Metal surface replaces the
/// copy later (docs/hosts.md).
final class MorphoView: UIView {
    /// The one view Rust's frame requests reach.
    static weak var current: MorphoView?

    private var link: CADisplayLink?
    private var pixels: [UInt8] = []
    private var activeTouch: UITouch?

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = false
        backgroundColor = .white
        layer.contentsGravity = .topLeft
        MorphoView.current = self
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.isPaused = true
        link.add(to: .main, forMode: .common)
        self.link = link
        morpho_create { MorphoView.current?.requestFrame() }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func requestFrame() {
        link?.isPaused = false
    }

    private var scale: CGFloat { window?.screen.scale ?? UIScreen.main.scale }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.contentsScale = scale
        morpho_resize(Float(bounds.width), Float(bounds.height), Float(scale))
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        let i = safeAreaInsets
        morpho_safe_area(Float(i.left), Float(i.top), Float(i.right), Float(i.bottom))
    }

    @objc private func tick() {
        guard morpho_needs_frame() else {
            link?.isPaused = true
            return
        }
        let width = Int(bounds.width * scale)
        let height = Int(bounds.height * scale)
        guard width > 0, height > 0 else { return }
        let rowBytes = width * 4
        if pixels.count != rowBytes * height {
            pixels = [UInt8](repeating: 0, count: rowBytes * height)
        }
        let drawn = pixels.withUnsafeMutableBufferPointer {
            morpho_render($0.baseAddress, Int32(width), Int32(height), rowBytes)
        }
        guard drawn else { return }
        let info = CGBitmapInfo.byteOrder32Little.rawValue
            | CGImageAlphaInfo.premultipliedFirst.rawValue
        let image: CGImage? = pixels.withUnsafeMutableBytes { buf in
            CGContext(data: buf.baseAddress, width: width, height: height,
                      bitsPerComponent: 8, bytesPerRow: rowBytes,
                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info)?
                .makeImage()
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.contents = image
        CATransaction.commit()
    }

    // One finger drives taps and scrolling, like the Android host.
    private func send(_ phase: Int32, _ touch: UITouch) {
        let p = touch.location(in: self)
        morpho_touch(phase, Float(p.x), Float(p.y))
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard activeTouch == nil, let t = touches.first else { return }
        activeTouch = t
        send(0, t)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = activeTouch, touches.contains(t) { send(1, t) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = activeTouch, touches.contains(t) {
            send(2, t)
            activeTouch = nil
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = activeTouch, touches.contains(t) {
            send(3, t)
            activeTouch = nil
        }
    }
}

final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        let controller = UIViewController()
        controller.view = MorphoView(frame: window.bounds)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        self.window = window
        return true
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(AppDelegate.self))
