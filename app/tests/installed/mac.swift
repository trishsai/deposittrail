// Uses the installed Mac app the way an owner does, through the accessibility interface, and
// photographs its window.
//
//   swiftc -O -o mac tests/installed/mac.swift && ./mac <process id> <output folder> [reopened]
//
// Start the app with DEPOSITTRAIL_DATA_DIR set to an empty folder. The program that runs this needs
// permission for Accessibility and Screen Recording. The screen must not be locked.
import ApplicationServices
import Cocoa

let args = CommandLine.arguments
guard args.count >= 3, let pid = pid_t(args[1]) else { fatalError("mac <process id> <output folder> [reopened]") }
let out = args[2]
try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
func stop(_ why: String) -> Never { print("FAILED: \(why)"); photo("failed"); exit(1) }

guard AXIsProcessTrusted() else { print("No accessibility permission here, so the app was not used."); exit(3) }
let app = AXUIElementCreateApplication(pid)
AXUIElementSetMessagingTimeout(app, 10)

func value(_ e: AXUIElement, _ key: String) -> AnyObject? {
  var v: AnyObject?
  return AXUIElementCopyAttributeValue(e, key as CFString, &v) == .success ? v : nil
}
func text(_ e: AXUIElement, _ key: String) -> String { value(e, key) as? String ?? "" }
func children(_ e: AXUIElement) -> [AXUIElement] { value(e, "AXChildren") as? [AXUIElement] ?? [] }
func names(_ e: AXUIElement) -> [String] { ["AXTitle", "AXDescription", "AXValue"].map { text(e, $0) } }

/// The first element in reading order that fits, inside the window only. The menu bar is not read.
func find(_ fits: (AXUIElement) -> Bool) -> AXUIElement? {
  var stack = Array((value(app, "AXWindows") as? [AXUIElement] ?? []).reversed())
  while let e = stack.popLast() {
    if fits(e) { return e }
    stack.append(contentsOf: children(e).reversed())
  }
  return nil
}
func wait(_ what: String, _ seconds: Double = 20, _ fits: (AXUIElement) -> Bool) -> AXUIElement {
  let end = Date().addingTimeInterval(seconds)
  while Date() < end {
    if let e = find(fits) { return e }
    usleep(200_000)
  }
  stop("\(what) did not appear")
}
func button(_ name: String, _ seconds: Double = 20) -> AXUIElement {
  wait("The button \"\(name)\"", seconds) { ["AXButton", "AXLink"].contains(text($0, "AXRole")) && names($0).contains(name) }
}
func press(_ name: String, _ seconds: Double = 20) {
  let e = button(name, seconds)
  guard AXUIElementPerformAction(e, kAXPressAction as CFString) == .success else { stop("\"\(name)\" could not be pressed") }
}
/// The heading at the top of the screen: the first of its level in the window.
func heading() -> String {
  func words(_ e: AXUIElement) -> String {
    let own = text(e, "AXValue")
    return own.isEmpty ? children(e).map(words).joined(separator: " ") : own
  }
  guard let h = find({ text($0, "AXRole") == "AXHeading" && (value($0, "AXValue") as? Int) == 1 }) else { return "" }
  let inside = children(h).map(words).joined(separator: " ").split(whereSeparator: \.isWhitespace).joined(separator: " ")
  return inside.isEmpty ? text(h, "AXTitle") : inside
}
func photo(_ name: String) {
  let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
  let mine = list.first { ($0[kCGWindowOwnerPID as String] as? pid_t) == pid && ($0[kCGWindowName as String] as? String) == "DepositTrail" }
  let p = Process()
  p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
  p.arguments = ["-x", "-o"] + (mine.map { ["-l", "\($0[kCGWindowNumber as String]!)"] } ?? []) + ["\(out)/\(name).png"]
  try? p.run()
  p.waitUntilExit()
}

if args.contains("reopened") {
  _ = button("Overview", 60)
  sleep(3)
  print("reopened with its records: \(heading())")
  exit(0)
}

_ = button("Look around the sample bakery", 60)
sleep(3)
photo("welcome")
let began = Date()
press("Look around the sample bakery")
_ = button("Overview", 180)
print(String(format: "sample loaded, seconds: %.1f", Date().timeIntervalSince(began)))
sleep(3)

let sections = [
  "Overview", "Money in", "Money out", "Cash calendar", "Fee X-ray", "Receivables", "Subscriptions", "Disputes",
  "Records and imports", "Settings",
]
for theme in ["light", "dark"] {
  if theme == "dark" {
    press("Switch to dark")
    _ = button("Switch to light")
    sleep(2)
  }
  for s in sections {
    press(s)
    sleep(2)
    let h = heading()
    if h.isEmpty { stop("\(s) has no heading") }
    if theme == "light" { print("  \(s): \(h)") }
    photo("\(theme)-\(s.lowercased().replacingOccurrences(of: " ", with: "-"))")
  }
}
print("every section opened, in light and in dark")
