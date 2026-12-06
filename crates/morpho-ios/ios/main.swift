import UIKit

// The app's Swift side: its only job is to hand the window scene to Rust
// (`morpho_start`), which creates the window, the view controller and the
// Metal-backed view (docs/hosts.md §3). Apps can still set up SDKs here.

/// The C protocol this template speaks; must equal `morpho_ios::PROTOCOL_VERSION`.
private let protocolVersion: Int32 = 2

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession,
               options connectionOptions: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let rust = morpho_start(Unmanaged.passUnretained(scene).toOpaque())
        precondition(rust == protocolVersion,
                     "Morpho version mismatch: the Swift template speaks protocol \(protocolVersion), "
                     + "the Rust library speaks \(rust). Rebuild the app.")
    }
}

final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = SceneDelegate.self
        return config
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(AppDelegate.self))
