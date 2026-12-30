import SwiftUI
import UIKit

struct GameModesView: View {
    @Binding var requestedProfile: String
    @Environment(\.dismiss) private var dismiss
    @AppStorage("vanilla.release") private var previous = ""
    @State private var needsCompanion = false
    @State private var failure: String?
    @State private var instances: [NativeInstance] = []

    private final class Resources {}
    private static let releases: [String] = {
        guard let file = Bundle(for: Resources.self).url(forResource: "vanilla-releases", withExtension: "txt"),
              let content = try? String(contentsOf: file, encoding: .utf8) else { return [] }
        return content.split(separator: "\n").map(String.init)
    }()

    var body: some View {
        NavigationStack {
            List {
                Section {
                    profile("regular", "Horizon", "Your usual worlds and add-ons")
                    profile("clean", "Clean Horizon", "Separate worlds with add-ons off")
                    ForEach(instances) { instance in
                        profile(instance.key, instance.name, "Separate worlds, settings and packs")
                    }
                } header: {
                    Label("Native Horizon", systemImage: "bolt.slash")
                } footer: {
                    Text(requestedProfile == GameFolder.activeKey
                         ? "Runs without JIT. Reopen Horizon after switching profiles."
                         : "Close Horizon in the app switcher and reopen it to apply your choice.")
                }
                Section {
                    if Self.releases.isEmpty {
                        Text("The release list is missing. Reinstall this build.")
                    }
                    ForEach(Self.releases, id: \.self) { id in
                        Button { openJava(id) } label: {
                            HStack {
                                Text("Minecraft \(id)")
                                Spacer()
                                if previous == id {
                                    Text("Last selected").font(.caption).foregroundStyle(.secondary)
                                }
                                Image(systemName: "arrow.up.forward.app")
                            }
                        }
                    }
                } header: {
                    Label("Vanilla Java", systemImage: "cup.and.saucer")
                } footer: {
                    Text("The Horizon Vanilla companion uses JIT for Java Edition. Installed versions support offline names. Each version keeps its own worlds.")
                }
            }
            .task { instances = await NativeInstance.list() }
            .navigationTitle("Game mode")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .alert("Set up Vanilla Java", isPresented: $needsCompanion) {
                Button("Get the iOS package") {
                    open("https://github.com/mxsynry/cracked-horizon/releases")
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Sign and install Horizon Vanilla from Install-Horizon-iOS.zip, then choose your Java release again.")
            }
            .alert("Couldn't change mode", isPresented: Binding(
                get: { failure != nil }, set: { if !$0 { failure = nil } }
            )) { Button("OK", role: .cancel) {} } message: { Text(failure ?? "") }
        }
    }

    private func profile(_ key: String, _ title: String, _ detail: String) -> some View {
        Button {
            do {
                try GameFolder.select(key)
                requestedProfile = key
                if key == GameFolder.activeKey { dismiss() }
            } catch { failure = error.localizedDescription }
        } label: {
            HStack {
                VStack(alignment: .leading) {
                    Text(title)
                    Text(detail).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                if requestedProfile == key { Image(systemName: "checkmark") }
            }
        }
        .accessibilityAddTraits(requestedProfile == key ? .isSelected : [])
    }

    private func openJava(_ id: String) {
        guard Self.releases.contains(id), let url = URL(string: "horizonvanilla://play/\(id)") else { return }
        UIApplication.shared.open(url, options: [:]) { opened in
            if opened {
                previous = id
                dismiss()
            } else {
                needsCompanion = true
            }
        }
    }

    private func open(_ address: String) {
        guard let url = URL(string: address) else { return }
        UIApplication.shared.open(url, options: [:]) { ok in
            if !ok { failure = "Couldn't open the app or download page on this device." }
        }
    }
}
