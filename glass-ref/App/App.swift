import SwiftUI

@main
struct GlassRefApp: App {
    var body: some Scene { WindowGroup { Root() } }
}

// Hard edges, text and strong colours behind the glass, the same on every run, so bending, blur and tint can be measured.
struct Backdrop: View {
    let colours: [Color] = [.red, .orange, .yellow, .green, .cyan, .blue, .purple, .pink]
    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                ForEach(0..<40, id: \.self) { i in
                    ZStack {
                        if i % 4 == 3 { Color.black } else { colours[i % colours.count] }
                        HStack(spacing: 10) {
                            ForEach(0..<12, id: \.self) { _ in Rectangle().fill(.white).frame(width: 4) }
                        }.opacity(i % 2 == 0 ? 1 : 0)
                        Text(i % 2 == 0 ? "" : "Row \(i) the quick brown fox 0123456789").font(.headline).foregroundStyle(.white)
                    }.frame(height: 44)
                }
            }
        }.ignoresSafeArea()
    }
}

struct Root: View {
    var body: some View {
        TabView {
            Tab("Home", systemImage: "house.fill") { Page(name: "Home") }
            Tab("Library", systemImage: "square.stack.fill") { Page(name: "Library") }
            Tab("Search", systemImage: "magnifyingglass") { Page(name: "Search") }
            Tab("Settings", systemImage: "gearshape.fill") { Controls() }
        }
    }
}

struct Page: View {
    let name: String
    var body: some View {
        NavigationStack {
            Backdrop()
                .navigationTitle(name)
                .toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Menu {
                            Button("Play next", systemImage: "text.line.first.and.arrowtriangle.forward") {}
                            Button("Add to playlist", systemImage: "plus") {}
                            Button("Share", systemImage: "square.and.arrow.up") {}
                            Button("Delete", systemImage: "trash", role: .destructive) {}
                        } label: { Image(systemName: "ellipsis") }.accessibilityIdentifier("more")
                    }
                }
        }
    }
}

struct Controls: View {
    @State var on = false
    @State var level = 0.4
    @State var pick = 0
    var body: some View {
        ZStack {
            Backdrop()
            VStack(spacing: 22) {
                Toggle("Switch", isOn: $on).accessibilityIdentifier("switch")
                Slider(value: $level).accessibilityIdentifier("slider")
                Picker("Sort", selection: $pick) {
                    Text("Recent").tag(0)
                    Text("Name").tag(1)
                    Text("Artist").tag(2)
                }.pickerStyle(.segmented).accessibilityIdentifier("sort")
                Button("Glass button") {}.buttonStyle(.glass).accessibilityIdentifier("glass")
                Button("Prominent") {}.buttonStyle(.glassProminent).accessibilityIdentifier("prominent")
                Text("A glass panel").padding(28).glassEffect(.regular, in: .rect(cornerRadius: 28))
                Text("Clear glass").padding(28).glassEffect(.clear, in: .rect(cornerRadius: 28))
            }.padding(24).foregroundStyle(.white)
        }
    }
}
