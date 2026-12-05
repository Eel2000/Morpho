import UIKit
import os

/// The C protocol this host speaks; must equal `morpho_ios::PROTOCOL_VERSION`.
private let protocolVersion: Int32 = 1

private let log = Logger(subsystem: Bundle.main.bundleIdentifier ?? "dev.morpho", category: "Morpho")

/// Shows the frames Rust draws (docs/hosts.md). Frames run on a
/// `CADisplayLink` that is paused whenever the app has nothing new to show,
/// so an idle app costs no CPU. Skia draws on the CPU into `pixels`; the
/// Metal surface replaces the copy later.
final class MorphoView: UIView {
    /// The view Rust's frame requests reach.
    static weak var current: MorphoView?

    private var link: CADisplayLink?
    private var activeTouch: UITouch?

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = false
        backgroundColor = .white
        layer.contentsGravity = .topLeft
        MorphoView.current = self

        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.isPaused = true
        if #available(iOS 15.0, *) {
            // Up to 120 Hz on ProMotion screens (needs CADisableMinimumFrameDurationOnPhone).
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 120, preferred: 120)
        }
        link.add(to: .main, forMode: .common)
        self.link = link

        let rust = morpho_create(
            { MorphoView.current?.requestFrame() },
            { message in
                let text = message.map { String(cString: $0) } ?? ""
                log.error("\(text, privacy: .public)")
            })
        precondition(rust == protocolVersion,
                     "Morpho version mismatch: the Swift host speaks protocol \(protocolVersion), "
                     + "the Rust library speaks \(rust). Rebuild the app.")
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func requestFrame() {
        link?.isPaused = false
    }

    private var scale: CGFloat { window?.screen.scale ?? traitCollection.displayScale }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.contentsScale = scale
        morpho_resize(Float(bounds.width), Float(bounds.height), Float(scale))
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setNeedsLayout()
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
        // A new buffer each frame: the CGImage keeps it, and Core Animation
        // may read it after this returns, so it must never be drawn into again.
        var pixels = Data(count: rowBytes * height)
        let drawn = pixels.withUnsafeMutableBytes { buf in
            morpho_render(buf.baseAddress?.assumingMemoryBound(to: UInt8.self),
                          Int32(width), Int32(height), rowBytes)
        }
        guard drawn, let provider = CGDataProvider(data: pixels as CFData) else { return }
        let info = CGBitmapInfo(rawValue: CGBitmapInfo.byteOrder32Little.rawValue
            | CGImageAlphaInfo.premultipliedFirst.rawValue)
        let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                            bytesPerRow: rowBytes, space: CGColorSpaceCreateDeviceRGB(),
                            bitmapInfo: info, provider: provider, decode: nil,
                            shouldInterpolate: false, intent: .defaultIntent)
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

    /// Cancels a touch the system took over (a home swipe, an alert), in
    /// case UIKit never delivered its end.
    func cancelTouch() {
        if let t = activeTouch {
            send(3, t)
            activeTouch = nil
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let old = activeTouch, old.phase == .ended || old.phase == .cancelled {
            cancelTouch()
        }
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

/// Full-screen Morpho content. Dark status bar text: app content is light
/// until theming lands (as on Android).
final class MorphoViewController: UIViewController {
    override func loadView() {
        view = MorphoView(frame: UIScreen.main.bounds)
    }

    override var preferredStatusBarStyle: UIStatusBarStyle { .darkContent }
}

final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        window.rootViewController = MorphoViewController()
        window.makeKeyAndVisible()
        self.window = window
        return true
    }

    func applicationDidBecomeActive(_ application: UIApplication) {
        morpho_lifecycle(0)
        MorphoView.current?.requestFrame()
    }

    func applicationWillResignActive(_ application: UIApplication) {
        MorphoView.current?.cancelTouch()
        morpho_lifecycle(1)
    }

    func applicationDidEnterBackground(_ application: UIApplication) {
        morpho_lifecycle(2)
    }

    func applicationWillEnterForeground(_ application: UIApplication) {
        morpho_lifecycle(1)
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(AppDelegate.self))
