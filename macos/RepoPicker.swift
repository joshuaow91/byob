import AppKit
import SwiftUI

enum DesktopApp: String, Codable {
    case claude
    case codex
}

struct PickerInput: Decodable {
    let launcher: String
    let root: String?
    let app: DesktopApp?
    let favorites: [String]
    let defaults: [String]
}

struct Repository: Decodable, Identifiable {
    let name: String
    let path: String
    var id: String { path }
}

struct PickerResult: Encodable {
    let root: String?
    let app: DesktopApp?
    let project_name: String
    let reuse_worktrees: Bool
    let selected: [String]
    let favorites: [String]
}

// Avoid the State macro on SDKs whose standalone Swift toolchain lacks SwiftUIMacros.
private typealias PickerState<Value> = SwiftUI.State<Value>

struct RepoPicker: View {
    let input: PickerInput
    let finish: (PickerResult) -> Void
    @PickerState private var root: String?
    @PickerState private var app: DesktopApp?
    @PickerState private var repos: [Repository] = []
    @PickerState private var favorites: Set<String>
    @PickerState private var selected: Set<String> = []
    @PickerState private var query = ""
    @PickerState private var projectName = ""
    @PickerState private var reuseWorktrees = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    private let mint = Color(red: 0.53, green: 0.92, blue: 0.82)
    private var accent: Color { scheme == .dark ? mint : Color(red: 0.03, green: 0.39, blue: 0.34) }
    private var surface: Color { Color.primary.opacity(scheme == .dark ? 0.055 : 0.035) }
    private var border: Color { Color.primary.opacity(scheme == .dark ? 0.11 : 0.10) }
    private var name: String { projectName.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var validName: Bool {
        name.unicodeScalars.contains { $0.isASCII && CharacterSet.alphanumerics.contains($0) }
            && !name.contains("/") && !name.contains("\\")
            && !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }
    private var canContinue: Bool { validName && !selected.isEmpty && app != nil }
    @PickerState private var loading = false
    @PickerState private var loadError = ""

    init(input: PickerInput, finish: @escaping (PickerResult) -> Void) {
        self.input = input
        _root = State(initialValue: input.root)
        _app = State(initialValue: input.app)
        _favorites = State(initialValue: Set(input.favorites))
        self.finish = finish
    }

    var body: some View {
        let matches = repos.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
        let pinned = matches.filter { favorites.contains($0.path) }
        let other = matches.filter { !favorites.contains($0.path) }

        VStack(alignment: .leading, spacing: 14) {
            header
            HStack(spacing: 10) {
                appButton(.claude, title: "Claude", icon: "sun.max", tint: .orange)
                appButton(.codex, title: "Codex", icon: "terminal", tint: accent)
            }
            field("Project name", icon: "square.and.pencil", text: $projectName)
            if !projectName.isEmpty && !validName {
                Text("Use a name with letters or numbers and no slashes.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            Picker("Worktrees", selection: $reuseWorktrees) {
                Text("Create fresh").tag(false)
                Text("Use existing").tag(true)
            }
            .pickerStyle(.segmented)
            .controlSize(.large)
            field("Search repositories", icon: "magnifyingglass", text: $query)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) {
                    if !pinned.isEmpty {
                        sectionTitle("Favorites")
                        ForEach(pinned, content: row)
                    }
                    if !other.isEmpty {
                        sectionTitle("Repositories")
                        ForEach(other, content: row)
                    }
                    if loading {
                        ProgressView("Looking for repositories…").padding(12)
                    } else if !loadError.isEmpty {
                        Text(loadError).foregroundStyle(.secondary).padding(12)
                    } else if matches.isEmpty && root != nil {
                        Text(query.isEmpty ? "No Git repositories in this folder" : "No matching repositories")
                            .foregroundStyle(.secondary)
                            .padding(12)
                    }
                }
                .padding(6)
            }
            .background(Color.primary.opacity(0.025), in: RoundedRectangle(cornerRadius: 15))
            footer
        }
        .padding(.horizontal, 22)
        .padding(.top, 36)
        .padding(.bottom, 18)
        .frame(minWidth: 450, minHeight: 548)
        .background { glass }
        .onAppear { if let root { load(root) } }
    }

    private var glass: some View {
        ZStack {
            if reduceTransparency {
                Color(nsColor: .windowBackgroundColor)
            } else {
                WindowGlass()
                Color(nsColor: .windowBackgroundColor).opacity(scheme == .dark ? 0.55 : 0.44)
                RadialGradient(
                    colors: [accent.opacity(scheme == .dark ? 0.18 : 0.10), .clear],
                    center: .topLeading,
                    startRadius: 0,
                    endRadius: 410
                )
                LinearGradient(
                    stops: [.init(color: .white.opacity(0.16), location: 0),
                            .init(color: .clear, location: 0.42)],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
            }
        }
        .overlay(alignment: .top) {
            LinearGradient(colors: [.clear, .white.opacity(0.44), .clear],
                           startPoint: .leading, endPoint: .trailing)
                .frame(height: 1)
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }

    private var header: some View {
        HStack(spacing: 11) {
            Image(systemName: "square.stack.3d.up")
                .font(.system(size: 19, weight: .semibold))
                .foregroundStyle(accent)
                .frame(width: 41, height: 41)
                .background(accent.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
                .accessibilityHidden(true)
            Text("New session")
                .font(.system(size: 24, weight: .semibold, design: .rounded))
            Spacer(minLength: 8)
            Button(action: chooseFolder) {
                Label(root.map { URL(fileURLWithPath: $0).lastPathComponent } ?? "Choose folder…",
                      systemImage: "folder")
                    .lineLimit(1)
                    .font(.system(size: 13, weight: .medium))
                    .padding(.horizontal, 12)
                    .frame(minHeight: 39)
                    .background(surface, in: Capsule())
                    .overlay { Capsule().strokeBorder(border) }
            }
            .buttonStyle(.plain)
            .help(root ?? "Choose where your repositories are stored")
            .accessibilityLabel("Change repository folder")
        }
    }

    private func appButton(_ choice: DesktopApp, title: String, icon: String, tint: Color) -> some View {
        let active = app == choice
        let shape = RoundedRectangle(cornerRadius: 14)
        return Button { app = choice } label: {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 17, weight: .medium))
                    .foregroundStyle(tint)
                    .frame(width: 32, height: 32)
                    .background(tint.opacity(0.12), in: RoundedRectangle(cornerRadius: 9))
                Text(title).font(.system(size: 15, weight: .semibold))
                Spacer()
                Image(systemName: active ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(active ? accent : Color.secondary.opacity(0.48))
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 54)
            .background(active ? accent.opacity(0.11) : surface, in: shape)
            .overlay { shape.strokeBorder(active ? accent.opacity(0.55) : border) }
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private func field(_ title: String, icon: String, text: Binding<String>) -> some View {
        let shape = RoundedRectangle(cornerRadius: 11)
        return HStack(spacing: 10) {
            Image(systemName: icon)
                .foregroundStyle(.secondary)
                .frame(width: 17)
                .accessibilityHidden(true)
            TextField(title, text: text)
                .textFieldStyle(.plain)
                .accessibilityLabel(title)
        }
        .padding(.horizontal, 12)
        .frame(minHeight: 40)
        .background(surface, in: shape)
        .overlay { shape.strokeBorder(border) }
    }

    private func sectionTitle(_ label: String) -> some View {
        Text(label)
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 8)
            .padding(.top, 4)
            .accessibilityAddTraits(.isHeader)
    }

    private func row(_ repo: Repository) -> some View {
        let isPinned = favorites.contains(repo.path)
        let isSelected = selected.contains(repo.path)
        let shape = RoundedRectangle(cornerRadius: 10)
        return HStack(spacing: 3) {
            Toggle(isOn: Binding(
                get: { selected.contains(repo.path) },
                set: { enabled in
                    if enabled { selected.insert(repo.path) }
                    else { selected.remove(repo.path) }
                }
            )) {
                Label(repo.name, systemImage: "arrow.triangle.branch")
                    .lineLimit(1)
                    .font(.system(size: 13, weight: .medium))
            }
            .toggleStyle(RepoToggleStyle(accent: accent))
            Button {
                if isPinned { favorites.remove(repo.path) }
                else { favorites.insert(repo.path) }
            } label: {
                Image(systemName: isPinned ? "star.fill" : "star")
                    .foregroundStyle(isPinned ? accent : Color.secondary)
                    .frame(width: 40, height: 40)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(isPinned ? "Unpin" : "Pin") \(repo.name)")
            .help(isPinned ? "Remove from favorites" : "Add to favorites")
        }
        .background(isSelected ? accent.opacity(0.10) : .clear, in: shape)
        .overlay { shape.strokeBorder(isSelected ? accent.opacity(0.32) : .clear).allowsHitTesting(false) }
    }

    private var footer: some View {
        HStack(spacing: 12) {
            Text("\(selected.count) selected")
                .font(.callout.monospacedDigit())
                .foregroundStyle(.secondary)
            Spacer()
            Button("Cancel") { complete([]) }
                .keyboardShortcut(.cancelAction)
                .controlSize(.large)
                .buttonStyle(.borderless)
            Button { complete(selected) } label: {
                Label("Continue", systemImage: "arrow.right")
                    .font(.system(size: 14, weight: .semibold))
                    .frame(minWidth: 114, minHeight: 44)
                    .padding(.horizontal, 12)
                    .foregroundStyle(canContinue ? Color(red: 0.05, green: 0.20, blue: 0.18) : Color.secondary)
                    .background(canContinue ? mint : surface, in: RoundedRectangle(cornerRadius: 13))
            }
            .buttonStyle(.plain)
            .keyboardShortcut(.defaultAction)
            .disabled(!canContinue)
        }
    }

    private func complete(_ selection: Set<String>) {
        finish(PickerResult(
            root: root,
            app: app,
            project_name: name,
            reuse_worktrees: reuseWorktrees,
            selected: selection.sorted(),
            favorites: favorites.sorted()
        ))
    }

    private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        if let root { panel.directoryURL = URL(fileURLWithPath: root) }
        panel.begin { result in
            if result == .OK, let url = panel.url { load(url.path) }
        }
    }

    private func load(_ folder: String) {
        root = folder
        repos = []
        selected = []
        query = ""
        loadError = ""
        loading = true
        let launcher = input.launcher
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try listRepositories(in: folder, using: launcher) }
            DispatchQueue.main.async {
                guard root == folder else { return }
                loading = false
                switch result {
                case .success(let entries):
                    repos = entries
                    selected = Set(entries.map(\.path)).intersection(input.defaults)
                case .failure:
                    loadError = "Could not read this folder. Choose another folder or check access."
                }
            }
        }
    }

}

struct RepoToggleStyle: ToggleStyle {
    let accent: Color

    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack(spacing: 10) {
                Image(systemName: configuration.isOn ? "checkmark.square.fill" : "square")
                    .font(.system(size: 17, weight: .medium))
                    .foregroundStyle(configuration.isOn ? accent : Color.secondary)
                    .accessibilityHidden(true)
                configuration.label
                Spacer(minLength: 0)
            }
            .padding(.leading, 10)
            .frame(minHeight: 41)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(configuration.isOn ? "Selected" : "Not selected")
        .accessibilityAddTraits(configuration.isOn ? .isSelected : [])
    }
}

struct WindowGlass: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.material = .hudWindow
        view.blendingMode = .behindWindow
        view.state = .active
        return view
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {}
}

func listRepositories(in folder: String, using launcher: String) throws -> [Repository] {
    let task = Process()
    task.executableURL = URL(fileURLWithPath: launcher)
    task.arguments = ["_list-repos", folder]
    let output = Pipe()
    task.standardOutput = output
    try task.run()
    let result = output.fileHandleForReading.readDataToEndOfFile()
    task.waitUntilExit()
    guard task.terminationStatus == 0 else { throw CocoaError(.fileReadUnknown) }
    return try JSONDecoder().decode([Repository].self, from: result)
}

do {
    let input = try JSONDecoder().decode(PickerInput.self, from: FileHandle.standardInput.readDataToEndOfFile())
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 556, height: 700),
        styleMask: [.titled, .resizable, .fullSizeContentView],
        backing: .buffered,
        defer: false
    )
    window.title = "New BYOB Session"
    window.titleVisibility = .hidden
    window.titlebarAppearsTransparent = true
    window.isOpaque = false
    window.backgroundColor = .clear
    window.isMovableByWindowBackground = true
    window.contentView = NSHostingView(rootView: RepoPicker(input: input) { result in
        do {
            let data = try JSONEncoder().encode(result)
            FileHandle.standardOutput.write(data)
            exit(0)
        } catch {
            FileHandle.standardError.write(Data("\(error)\n".utf8))
            exit(1)
        }
    })
    window.minSize = NSSize(width: 450, height: 548)
    window.center()
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    withExtendedLifetime(window) { app.run() }
} catch {
    FileHandle.standardError.write(Data("\(error)\n".utf8))
    exit(1)
}
