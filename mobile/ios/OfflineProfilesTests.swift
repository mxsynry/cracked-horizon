import Foundation

@main
struct OfflineProfilesTests {
    static func main() throws {
        let fm = FileManager.default
        let base = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let clean = base.appendingPathComponent("clean-horizon")
        let suite = "dev.horizon.tests." + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer {
            defaults.removePersistentDomain(forName: suite)
            try? fm.removeItem(at: base)
        }
        try fm.createDirectory(at: clean, withIntermediateDirectories: true)
        let save = base.appendingPathComponent("world.dat")
        try Data([1, 2, 3]).write(to: save)
        let file = base.appendingPathComponent("horizon-player.txt")
        try "name:Player12345\n".write(to: file, atomically: true, encoding: .utf8)
        var regular = OfflineProfiles(folder: base, defaults: defaults)
        precondition(regular.active == "Player12345")
        for invalid in ["", "First Last", "\n", "0123456789abcdefg", "é"] {
            precondition(!OfflineProfiles.valid(invalid))
        }
        try regular.select("Birch")
        try regular.select("Birch")
        let stored = try String(contentsOf: file, encoding: .utf8)
        precondition(stored == "name:Birch\n")
        var independent = OfflineProfiles(folder: clean, defaults: defaults)
        precondition(independent.names.isEmpty)
        try independent.select("Cedar")
        var reloaded = OfflineProfiles(folder: base, defaults: defaults)
        precondition(reloaded.active == "Birch" && reloaded.names == ["Player12345", "Birch"])
        try reloaded.remove("Birch")
        precondition(reloaded.active == "Player12345")
        try reloaded.remove("Player12345")
        precondition(reloaded.names.isEmpty && !fm.fileExists(atPath: file.path))
        let saved = try Data(contentsOf: save)
        precondition(saved == Data([1, 2, 3]))
        precondition(OfflineProfiles(folder: clean, defaults: defaults).active == "Cedar")
    }
}
