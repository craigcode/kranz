use glib::{prelude::*, Object, PtrSlice, Slice};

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

#[test]
fn from_empty_slice_with_or_without_capacity_is_valid_empty_ptr_slice() {
    let empty: PtrSlice<Object> = Slice::new().into();
    assert!(empty.is_empty());

    let reserved: PtrSlice<Object> = Slice::with_capacity(8).into();
    assert!(reserved.is_empty());
}

#[test]
fn clear_releases_items_and_preserves_null_termination() {
    let obj = Object::new::<Object>();
    let weak = obj.downgrade();
    let mut slice = PtrSlice::new();
    slice.push(obj);
    slice.clear();
    assert!(slice.is_empty());
    assert!(weak.upgrade().is_none());
    assert!(unsafe { (*slice.as_ptr()).is_null() });
}

#[test]
#[should_panic(expected = "capacity overflow")]
fn reserve_rejects_overflowing_additional_capacity() {
    let mut slice = PtrSlice::<Object>::new();
    slice.reserve(usize::MAX);
}
