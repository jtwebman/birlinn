//! In-memory data and queries. No UI or platform dependencies.
pub const TITLES: [&str; 8] = [
    "Salt and Stars",
    "The Long Crossing",
    "A Quiet Island",
    "Paper Moons",
    "North of June",
    "The Last Orchard",
    "Wild Harbour",
    "Blue Hour",
];
pub const AUTHORS: [&str; 8] = [
    "Ada Reed",
    "Evan Grey",
    "Lina Park",
    "James Bell",
    "Mina Hart",
    "Owen Lee",
    "Ria Moss",
    "Leo Wells",
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Unread,
    Finished,
}

pub struct Book {
    pub title: &'static str,
    pub author: &'static str,
    pub read: bool,
}

pub struct Library {
    pub books: Vec<Book>,
    pub visible: Vec<usize>,
    pub filter: Filter,
    pub finished: usize,
    pub revision: u64,
}

impl Default for Library {
    fn default() -> Self {
        let count = if cfg!(feature = "sample-library") {
            10_000
        } else {
            TITLES.len()
        };
        Self {
            books: (0..count)
                .map(|i| Book {
                    title: TITLES[i % TITLES.len()],
                    author: AUTHORS[i % AUTHORS.len()],
                    read: i % 4 == 0,
                })
                .collect(),
            visible: (0..count).collect(),
            filter: Filter::All,
            finished: count.div_ceil(4),
            revision: 0,
        }
    }
}

// Keep ASCII case folding local to the comparison so each row can borrow its text.
fn contains_query(text: &str, query: &str) -> bool {
    query.is_empty()
        || text
            .as_bytes()
            .windows(query.len())
            .any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
}

impl Library {
    pub fn search(&mut self, query: &str, filter: Filter) {
        self.filter = filter;
        let q = query.trim();
        self.visible.clear();
        for (i, book) in self.books.iter().enumerate() {
            if match filter {
                Filter::All => true,
                Filter::Unread => !book.read,
                Filter::Finished => book.read,
            } && (contains_query(book.title, q) || contains_query(book.author, q))
            {
                self.visible.push(i);
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn toggle(&mut self, i: usize) {
        // A queued row event can outlive the list it came from.
        let Some(book) = self.books.get_mut(i) else {
            return;
        };
        book.read = !book.read;
        if book.read {
            self.finished += 1
        } else {
            self.finished -= 1
        }
        if self.filter != Filter::All {
            self.visible.retain(|id| *id != i);
        }
        self.revision = self.revision.wrapping_add(1);
    }
}
