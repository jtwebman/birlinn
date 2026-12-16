import 'package:material_ui/material_ui.dart';

void main() =>
    runApp(const MaterialApp(debugShowCheckedModeBanner: false, home: Shelf()));

const titles = [
  'Salt and Stars',
  'The Long Crossing',
  'A Quiet Island',
  'Paper Moons',
  'North of June',
  'The Last Orchard',
  'Wild Harbour',
  'Blue Hour',
];
const authors = [
  'Ada Reed',
  'Evan Grey',
  'Lina Park',
  'James Bell',
  'Mina Hart',
  'Owen Lee',
  'Ria Moss',
  'Leo Wells',
];
const covers = [
  Color(0xff1b645b),
  Color(0xff934839),
  Color(0xff344b79),
  Color(0xff6e426d),
];
const teal = Color(0xff07594f);
const ink = Color(0xff112f39);
const muted = Color(0xff536872);

class Book {
  Book(this.id)
    : title = titles[id % 8],
      author = authors[id % 8],
      read = id % 4 == 0;
  final int id;
  final String title, author;
  bool read;
}

class Shelf extends StatefulWidget {
  const Shelf({super.key});
  @override
  State<Shelf> createState() => _ShelfState();
}

class _ShelfState extends State<Shelf> {
  final books = List.generate(10000, Book.new);
  final list = ScrollController();
  int filter = 0, finished = 2500;
  String query = '';
  late List<Book> visible = books;

  @override
  void dispose() {
    list.dispose();
    super.dispose();
  }

  void update({bool reset = true}) {
    if (reset && list.hasClients) list.jumpTo(0);
    setState(() {
      visible = filter == 0 && query.isEmpty
          ? books
          : books
                .where(
                  (b) =>
                      (filter == 0 || b.read == (filter == 2)) &&
                      (query.isEmpty ||
                          b.title.toLowerCase().contains(query) ||
                          b.author.toLowerCase().contains(query)),
                )
                .toList();
    });
  }

  Widget tab(int i, String name) {
    final active = filter == i;
    return Expanded(
      child: Semantics(
        selected: active,
        button: true,
        child: InkWell(
          onTap: () {
            FocusScope.of(context).unfocus();
            filter = i;
            update();
          },
          child: Container(
            height: 48,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: active ? teal : const Color(0xffe2eee9),
              borderRadius: BorderRadius.circular(12),
            ),
            child: Text(
              name,
              style: TextStyle(
                fontSize: 15,
                fontWeight: FontWeight.w600,
                color: active ? Colors.white : teal,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget book(Book b) {
    void toggle() {
      b.read = !b.read;
      finished += b.read ? 1 : -1;
      update(reset: false);
    }

    return Semantics(
      label: '${b.id + 1}. ${b.title}, ${b.author}',
      button: true,
      checked: b.read,
      onTap: toggle,
      excludeSemantics: true,
      child: InkWell(
        onTap: toggle,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4),
          child: Row(
            spacing: 14,
            children: [
              Container(
                width: 46,
                height: 58,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  border: const Border(left: BorderSide(color: ink, width: 5)),
                  color: covers[b.id % 4],
                  borderRadius: BorderRadius.circular(6),
                ),
                child: Text(
                  '${b.id + 1}',
                  style: const TextStyle(
                    color: Colors.white,
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              Expanded(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: 4,
                  children: [
                    Text(
                      b.title,
                      style: const TextStyle(
                        fontSize: 17,
                        fontWeight: FontWeight.w700,
                        color: ink,
                      ),
                    ),
                    Text(
                      b.author,
                      style: const TextStyle(fontSize: 14, color: muted),
                    ),
                  ],
                ),
              ),
              Text(
                b.read ? 'Read' : 'To read',
                style: TextStyle(
                  fontSize: 14,
                  fontWeight: FontWeight.w600,
                  color: b.read ? teal : muted,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    backgroundColor: const Color(0xfff8faf9),
    body: SafeArea(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(20, 16, 20, 0),
        child: Column(
          spacing: 12,
          children: [
            SizedBox(
              height: 40,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text(
                    'Reading list',
                    style: TextStyle(
                      fontSize: 28,
                      fontWeight: FontWeight.w700,
                      color: ink,
                    ),
                  ),
                  Text(
                    '$finished read',
                    style: const TextStyle(
                      fontSize: 15,
                      fontWeight: FontWeight.w600,
                      color: teal,
                    ),
                  ),
                ],
              ),
            ),
            SizedBox(
              height: 50,
              child: TextField(
                onChanged: (value) {
                  query = value.trim().toLowerCase();
                  update();
                },
                decoration: InputDecoration(
                  hintText: 'Search books',
                  filled: true,
                  fillColor: Colors.white,
                  contentPadding: const EdgeInsets.symmetric(horizontal: 14),
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
              ),
            ),
            Row(
              spacing: 8,
              children: [tab(0, 'All'), tab(1, 'To read'), tab(2, 'Finished')],
            ),
            Expanded(
              child: visible.isEmpty
                  ? const Text('No matching books')
                  : ListView.builder(
                      controller: list,
                      itemExtent: 80,
                      itemCount: visible.length,
                      itemBuilder: (_, i) => book(visible[i]),
                    ),
            ),
          ],
        ),
      ),
    ),
  );
}
