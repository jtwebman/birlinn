#[allow(unexpected_cfgs)]
#[path = "../../cli/reading-list/src/domain/mod.rs"]
mod domain;

use domain::{Filter, Library};

pub fn check(data: &[u8]) {
    let mut app = Library::default();
    for step in data.chunks(9).take(32) {
        let op = step[0];
        if op & 1 == 0 {
            let id = usize::from(op >> 1);
            let before = (app.revision, app.finished);
            let prior = app.books.get(id).map(|b| b.read);
            app.toggle(id);
            if let Some(read) = prior {
                assert_ne!(app.books[id].read, read);
            } else {
                assert_eq!(before, (app.revision, app.finished));
            }
        } else {
            let filter = match op % 3 {
                0 => Filter::All,
                1 => Filter::Unread,
                _ => Filter::Finished,
            };
            let text = String::from_utf8_lossy(&step[1..]);
            app.search(&text, filter);
            let q = text.trim().to_ascii_lowercase();
            let expected = app.books.iter().enumerate().filter_map(|(i, b)| {
                let matches = b.title.to_ascii_lowercase().contains(&q)
                    || b.author.to_ascii_lowercase().contains(&q);
                let include = match filter {
                    Filter::All => true,
                    Filter::Unread => !b.read,
                    Filter::Finished => b.read,
                };
                (include && matches).then_some(i)
            });
            assert!(app.visible.iter().copied().eq(expected));
        }
        assert_eq!(app.finished, app.books.iter().filter(|b| b.read).count());
        assert!(app.visible.iter().all(|&i| i < app.books.len()));
    }
}
