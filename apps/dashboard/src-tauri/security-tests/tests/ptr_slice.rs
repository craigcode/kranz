use glib::{prelude::*, Object, PtrSlice};

#[test]
fn truncate_keeps_prefix_and_releases_only_removed_items() {
    let first = Object::new::<Object>();
    let last = Object::new::<Object>();
    let kept = first.downgrade();
    let removed = last.downgrade();
    let mut slice = PtrSlice::new();
    slice.push(first);
    slice.push(last);

    slice.truncate(3);
    assert_eq!(slice.len(), 2);
    assert!(removed.upgrade().is_some());
    slice.truncate(1);
    assert_eq!(slice.len(), 1);
    assert_eq!(slice[0], kept.upgrade().unwrap());
    assert!(removed.upgrade().is_none());

    slice.truncate(0);
    assert!(kept.upgrade().is_none());
    assert!(slice.is_empty());
    slice.push(Object::new::<Object>());
    assert!(slice.pop().is_some());
    assert!(slice.is_empty());
}
