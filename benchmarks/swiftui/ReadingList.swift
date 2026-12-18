// The 10,000-book reading list in SwiftUI for iOS and macOS. Mirrors flutter/main.dart.
import SwiftUI

let titles = ["Salt and Stars", "The Long Crossing", "A Quiet Island", "Paper Moons",
              "North of June", "The Last Orchard", "Wild Harbour", "Blue Hour"]
let authors = ["Ada Reed", "Evan Grey", "Lina Park", "James Bell",
               "Mina Hart", "Owen Lee", "Ria Moss", "Leo Wells"]
let covers = [0x1b645b, 0x934839, 0x344b79, 0x6e426d].map(rgb)
let teal = rgb(0x07594f), ink = rgb(0x112f39), muted = rgb(0x536872)

func rgb(_ hex: Int) -> Color {
    Color(red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255,
          blue: Double(hex & 255) / 255)
}

struct Book: Identifiable {
    let id: Int
    var read: Bool
    var title: String { titles[id % 8] }
    var author: String { authors[id % 8] }
}

@main
struct ReadingList: App {
    var body: some Scene {
        WindowGroup("Reading list") { Shelf() }
        #if os(macOS)
        .defaultSize(width: 680, height: 760)
        #endif
    }
}

struct Shelf: View {
    @State private var books = (0..<10_000).map { Book(id: $0, read: $0 % 4 == 0) }
    @State private var filter = 0
    @State private var query = ""

    var finished: Int { books.lazy.filter(\.read).count }
    var visible: [Book] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        if filter == 0 && q.isEmpty { return books }
        return books.filter {
            (filter == 0 || $0.read == (filter == 2)) &&
            (q.isEmpty || $0.title.lowercased().contains(q) || $0.author.lowercased().contains(q))
        }
    }

    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Text("Reading list").font(.system(size: 28, weight: .bold)).foregroundStyle(ink)
                Spacer()
                Text(verbatim: "\(finished) read").font(.system(size: 15, weight: .semibold)).foregroundStyle(teal)
            }
            .frame(height: 40)
            TextField("Search books", text: $query, prompt: Text("Search books"))
                .textFieldStyle(.plain)
                .padding(.horizontal, 14)
                .frame(height: 50)
                .background(.white, in: RoundedRectangle(cornerRadius: 12))
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(muted.opacity(0.5)))
            HStack(spacing: 8) {
                ForEach(Array(["All", "To read", "Finished"].enumerated()), id: \.offset) { i, name in
                    Button { filter = i } label: {
                        Text(name).font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(filter == i ? .white : teal)
                            .frame(maxWidth: .infinity, minHeight: 48)
                            .background(filter == i ? teal : rgb(0xe2eee9),
                                        in: RoundedRectangle(cornerRadius: 12))
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(filter == i ? .isSelected : [])
                }
            }
            let rows = visible
            if rows.isEmpty {
                Text("No matching books").frame(maxHeight: .infinity, alignment: .top)
            } else {
                ScrollViewReader { proxy in
                    List(rows) { book in row(book) }
                        .listStyle(.plain)
                        .scrollContentBackground(.hidden)
                        .onChange(of: filter) { proxy.scrollTo(rows.first?.id) }
                        .onChange(of: query) { proxy.scrollTo(rows.first?.id) }
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, 16)
        .background(rgb(0xf8faf9))
    }

    func row(_ book: Book) -> some View {
        Button { books[book.id].read.toggle() } label: {
            HStack(spacing: 14) {
                Text("\(book.id + 1)").font(.system(size: 12, weight: .semibold)).foregroundStyle(.white)
                    .frame(width: 46, height: 58)
                    .background(covers[book.id % 4], in: RoundedRectangle(cornerRadius: 6))
                    .overlay(alignment: .leading) { ink.frame(width: 5) }
                VStack(alignment: .leading, spacing: 4) {
                    Text(book.title).font(.system(size: 17, weight: .bold)).foregroundStyle(ink)
                    Text(book.author).font(.system(size: 14)).foregroundStyle(muted)
                }
                Spacer()
                Text(book.read ? "Read" : "To read").font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(book.read ? teal : muted)
            }
            .padding(.horizontal, 4)
            .frame(height: 80)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .listRowInsets(EdgeInsets())
        .listRowSeparator(.hidden)
        .listRowBackground(Color.clear)
        .accessibilityLabel("\(book.id + 1). \(book.title), \(book.author)")
        .accessibilityValue(book.read ? "Read" : "To read")
    }
}
