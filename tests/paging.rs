use birlinn::paging::Pager;

#[test]
fn prefetches_once_at_the_threshold_and_stops_at_the_end() {
    let mut pager = Pager::default();
    let initial = pager.request(0..0, 0, 3).unwrap();
    assert!(pager.is_loading());
    assert!(pager.request(0..0, 0, 3).is_none());
    assert!(pager.finish(initial, Some(20)));
    assert!(pager.request(0..0, 20, 100).is_none());
    assert!(pager.request(1..16, 20, 3).is_none());
    let next = pager.request(7..17, 20, 3).unwrap();
    assert_eq!(next.cursor(), Some(&20));
    assert!(pager.request(10..20, 20, 3).is_none());
    assert!(pager.finish(next, None));
    assert!(pager.is_exhausted());
    assert!(pager.request(10..20, 20, 3).is_none());
}

#[test]
fn a_new_query_ignores_out_of_order_completions() {
    let mut pager = Pager::<String>::default();
    let old = pager.request(0..0, 0, 0).unwrap();
    pager.reset();
    let current = pager.request(0..0, 0, 0).unwrap();
    assert!(!pager.finish(old.clone(), Some("stale".into())));
    assert!(!pager.fail(old));
    assert!(pager.is_loading());
    assert!(pager.finish(current, None));
    pager.reset();
    assert!(pager.request(0..0, 0, 0).is_some());
}

#[test]
fn error_or_repeated_cursor_needs_explicit_retry() {
    let mut pager = Pager::default();
    let first = pager.request(0..0, 0, 0).unwrap();
    assert!(pager.finish(first, Some(10)));
    let second = pager.request(0..10, 10, 0).unwrap();
    assert!(pager.fail(second));
    assert!(pager.failed());
    assert!(pager.request(0..10, 10, 0).is_none());
    let retry = pager.retry().unwrap();
    assert_eq!(retry.cursor(), Some(&10));
    assert!(!pager.finish(retry, Some(10)));
    assert!(pager.failed());
    let retry = pager.retry().unwrap();
    assert!(pager.finish(retry, None));
    assert!(pager.retry().is_none());
}
