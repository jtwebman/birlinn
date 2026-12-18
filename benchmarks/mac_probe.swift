// Launch one macOS reading list, time its first window and content, then sum the memory of the
// processes it is responsible for. Prints one JSON object. Built and driven by apple.py.
//
// usage: mac_probe APP_BUNDLE [SETTLE_SECONDS]
import AppKit
import CoreGraphics
import Darwin
import Foundation

typealias Capture = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
typealias Responsible = @convention(c) (pid_t) -> pid_t
// CGWindowListCreateImage is unavailable to Swift since the macOS 15 SDK but still exported.
let capture = unsafeBitCast(dlsym(dlopen(nil, RTLD_NOW), "CGWindowListCreateImage"), to: Capture.self)
let responsible = unsafeBitCast(
    dlsym(dlopen("/usr/lib/system/libquarantine.dylib", RTLD_NOW), "responsibility_get_pid_responsible_for_pid"),
    to: Responsible.self)

func ms(since start: UInt64) -> Double { Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6 }

// The selected filter tab and the read count use #07594F in every app. Sample every other
// pixel and allow for colour management and antialiasing.
func tealPixels(_ image: CGImage) -> Int {
    let width = image.width, height = image.height
    var data = [UInt8](repeating: 0, count: width * height * 4)
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    guard let context = CGContext(data: &data, width: width, height: height, bitsPerComponent: 8,
                                  bytesPerRow: width * 4, space: space,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return 0 }
    context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
    var count = 0
    for y in stride(from: 0, to: height, by: 2) {
        for x in stride(from: 0, to: width, by: 2) {
            let i = (y * width + x) * 4
            if abs(Int(data[i]) - 0x07) < 14 && abs(Int(data[i + 1]) - 0x59) < 14
                && abs(Int(data[i + 2]) - 0x4F) < 14 { count += 1 }
        }
    }
    return count
}

func windows(of pid: pid_t) -> [CGWindowID] {
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    return list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid
        && ($0[kCGWindowLayer as String] as? Int) == 0 }
        .compactMap { ($0[kCGWindowNumber as String] as? NSNumber)?.uint32Value }
}

func footprint(_ pid: pid_t) -> UInt64 {
    var info = rusage_info_v4()
    let ok = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    return ok == 0 ? info.ri_phys_footprint : 0
}

func family(_ app: pid_t) -> [pid_t] {
    var pids = [pid_t](repeating: 0, count: 8192)
    let n = Int(proc_listallpids(&pids, Int32(pids.count * MemoryLayout<pid_t>.size)))
    return pids.prefix(max(n, 0)).filter { $0 == app || ($0 > 0 && responsible($0) == app) }
}

let args = CommandLine.arguments
guard args.count >= 2 else { FileHandle.standardError.write("usage: mac_probe APP [SETTLE]\n".data(using: .utf8)!); exit(2) }
let settle = args.count > 2 ? Double(args[2])! : 3
// Launch through LaunchServices like Finder or the Dock. A child of this process would make the
// terminal responsible for the app and its helpers, which hides WebKit's memory.
let config = NSWorkspace.OpenConfiguration()
config.createsNewApplicationInstance = true
let launched = DispatchSemaphore(value: 0)
var app: NSRunningApplication?
let start = DispatchTime.now().uptimeNanoseconds
NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: args[1]), configuration: config) { running, error in
    app = running
    if let error { FileHandle.standardError.write("\(error)\n".data(using: .utf8)!) }
    launched.signal()
}
launched.wait()
guard let app else { exit(1) }
let pid = app.processIdentifier
var window: Double?, content: Double?
while content == nil && ms(since: start) < 20_000 && !app.isTerminated {
    for id in windows(of: pid) {
        window = window ?? ms(since: start)
        let options: UInt32 = (1 << 0) | (1 << 4)  // bounds ignore framing, nominal resolution
        if let image = capture(.null, 1 << 3, id, options)?.takeRetainedValue(),  // including window
           tealPixels(image) > 400 {
            content = ms(since: start)
        }
    }
    if content == nil { usleep(2_000) }
}
Thread.sleep(forTimeInterval: settle)
let members = family(pid)
let result: [String: Any] = [
    "window_ms": window ?? NSNull(), "content_ms": content ?? NSNull(),
    "footprint_bytes": members.reduce(UInt64(0)) { $0 + footprint($1) },
    "app_footprint_bytes": footprint(pid), "processes": members.count]
app.forceTerminate()
while !app.isTerminated && kill(pid, 0) == 0 { usleep(10_000) }
print(String(data: try JSONSerialization.data(withJSONObject: result), encoding: .utf8)!)
