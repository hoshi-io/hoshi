import UIKit

/// The app's own theme, kept natively because the first frames come before the page can say it.
enum AppTheme {
  private static let key = "app_theme"

  /// The page has painted its own background, so the webview can let the video through.
  static var pageReady = false

  static var current: String {
    get { UserDefaults.standard.string(forKey: key) ?? "dark" }
    set { UserDefaults.standard.set(newValue, forKey: key) }
  }

  static var statusBarStyle: UIStatusBarStyle { current == "light" ? .darkContent : .lightContent }

  // Same as --background in layout.css
  static var background: UIColor {
    switch current {
    case "light": return .white
    case "oled": return .black
    default: return UIColor(white: 10.0 / 255.0, alpha: 1)
    }
  }
}
