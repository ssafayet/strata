// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use rune::DragOperation;
use strata_components::contract::dnd::{DragPayload, DropActions};

use super::{item, outside};

#[test]
fn a_drag_leaves_the_window_at_its_edges() {
    let size = Some((800, 600));
    assert!(!outside(size, [0.0, 0.0]));
    assert!(!outside(size, [799.5, 599.5]));
    for at in [[-1.0, 10.0], [10.0, -0.5], [800.0, 10.0], [10.0, 600.0]] {
        assert!(outside(size, at), "{at:?}");
    }
    // Before the window has a size, nothing is outside it.
    assert!(!outside(None, [-50.0, -50.0]));
}

#[test]
fn the_system_drag_carries_local_files_with_the_actions_the_drag_allows() {
    let uris = vec![
        "file:///Users/ana/a.txt".to_owned(),
        "file:///Users/ana/My%20Films".to_owned(),
    ];
    let both = item(&DragPayload::new(Vec::new(), uris.clone())).expect("local files");
    assert_eq!(
        both.paths(),
        [
            PathBuf::from("/Users/ana/a.txt"),
            PathBuf::from("/Users/ana/My Films")
        ]
    );
    assert!(both.offers(DragOperation::Copy) && both.offers(DragOperation::Move));
    assert!(!both.offers(DragOperation::Link));
    assert!(both.drops_within_app());

    let copy = item(&DragPayload::new(Vec::new(), uris.clone()).actions(DropActions::COPY))
        .expect("a copy");
    assert!(copy.offers(DragOperation::Copy) && !copy.offers(DragOperation::Move));
    let link = item(&DragPayload::new(Vec::new(), uris.clone()).actions(DropActions::LINK))
        .expect("a link");
    assert!(link.offers(DragOperation::Link) && !link.offers(DragOperation::Copy));

    // Nothing to allow, or a file other apps cannot reach, keeps the drag in the window.
    assert!(item(&DragPayload::new(Vec::new(), uris.clone()).actions(DropActions::NONE)).is_none());
    let remote = vec![uris[0].clone(), "sftp://host/home/ana/b.txt".to_owned()];
    assert!(item(&DragPayload::new(Vec::new(), remote)).is_none());
    assert!(item(&DragPayload::new(Vec::new(), Vec::new())).is_none());
}
