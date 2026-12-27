use super::*;

#[test]
fn deadzone_threshold_distinguishes_7_9_from_8_0_dip() {
    let origin = (100.0, 200.0);
    assert!(!DragSession::exceeds_threshold(origin, (100.0, 207.9)));
    assert!(!DragSession::exceeds_threshold(origin, (107.9, 200.0)));
    assert!(DragSession::exceeds_threshold(origin, (100.0, 208.0)));
    assert!(DragSession::exceeds_threshold(origin, (108.0, 200.0)));
    // 对角移动：hypot(6.0, 5.1) ≈ 7.87 < 8.0；hypot(6.0, 5.3) ≈ 8.01 >= 8.0
    assert!(!DragSession::exceeds_threshold(origin, (106.0, 205.1)));
    assert!(DragSession::exceeds_threshold(origin, (106.0, 205.3)));
}

#[test]
fn insertion_slot_handles_top_middle_bottom_and_empty() {
    assert_eq!(compute_insertion_slot(&[], 42.0), (0, 42.0));

    let rows = [(100.0, 40.0), (140.0, 40.0), (180.0, 40.0)];
    // 最顶：高于首行中线 120
    assert_eq!(compute_insertion_slot(&rows, 80.0), (0, 100.0));
    assert_eq!(compute_insertion_slot(&rows, 119.9), (0, 100.0));
    // 第一条缝隙：首行中线 120 <= y < 第二行中线 160
    assert_eq!(compute_insertion_slot(&rows, 120.0), (1, 140.0));
    assert_eq!(compute_insertion_slot(&rows, 159.9), (1, 140.0));
    // 第二条缝隙：第二行中线 160 <= y < 第三行中线 200
    assert_eq!(compute_insertion_slot(&rows, 160.0), (2, 180.0));
    // 最底：>= 第三行中线 200
    assert_eq!(compute_insertion_slot(&rows, 200.0), (3, 220.0));
    assert_eq!(compute_insertion_slot(&rows, 999.0), (3, 220.0));
}

#[test]
fn insertion_slot_uses_midpoint_of_gap_between_rows() {
    let rows = [(10.0, 30.0), (50.0, 30.0)];
    // 缝隙在 40.0 与 50.0 之间，中点 45.0
    assert_eq!(compute_insertion_slot(&rows, 30.0), (1, 45.0));
}

#[test]
fn effective_move_rejects_self_and_adjacent_slots() {
    assert!(!is_effective_move(0, 0));
    assert!(!is_effective_move(0, 1));
    assert!(is_effective_move(0, 2));
    assert!(is_effective_move(0, 3));

    assert!(is_effective_move(2, 0));
    assert!(is_effective_move(2, 1));
    assert!(!is_effective_move(2, 2));
    assert!(!is_effective_move(2, 3));
}

#[test]
fn cross_zone_drag_is_rejected() {
    let fav = DragZone::Favorites;
    let folder = DragZone::Folders;
    let g1 = DragZone::AppGroupItems {
        group_id: "g1".to_string(),
    };
    let g2 = DragZone::AppGroupItems {
        group_id: "g2".to_string(),
    };

    assert!(is_same_drag_zone(&fav, Some(&DragZone::Favorites)));
    assert!(!is_same_drag_zone(&fav, Some(&folder)));
    assert!(!is_same_drag_zone(&fav, Some(&g1)));
    assert!(!is_same_drag_zone(&g1, Some(&g2)));
    assert!(!is_same_drag_zone(&folder, None));
}

#[test]
fn build_reorder_command_produces_anchor_names_and_rejects_noops() {
    let items = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    assert_eq!(
        build_reorder_command(&DragZone::Favorites, &items, 0, 1),
        None
    );
    assert_eq!(
        build_reorder_command(&DragZone::Favorites, &items, 0, 2),
        Some(ReorderCommand::Favorite {
            source_name: "A".to_string(),
            before_name: Some("C".to_string()),
            source_id: None,
            before_id: None,
        })
    );
    assert_eq!(
        build_reorder_command(&DragZone::Folders, &items, 0, 3),
        Some(ReorderCommand::Folder {
            source_id: "A".to_string(),
            before_id: None,
        })
    );
    assert_eq!(
        build_reorder_command(
            &DragZone::AppGroupItems {
                group_id: "grp".to_string()
            },
            &items,
            2,
            0
        ),
        Some(ReorderCommand::AppGroupMember {
            group_id: "grp".to_string(),
            source_name: "C".to_string(),
            before_name: Some("A".to_string()),
            source_index: Some(2),
            before_index: Some(0),
        })
    );
    // 越界拒绝
    assert_eq!(
        build_reorder_command(&DragZone::Favorites, &items, 3, 0),
        None
    );
    assert_eq!(
        build_reorder_command(&DragZone::Favorites, &items, 0, 4),
        None
    );
}

#[test]
fn reorder_vec_relative_preserves_hidden_items_and_rejects_invalid_moves() {
    let mut list = vec!["H1", "A", "H2", "B", "H3", "C"];
    // 将 A 移至 C 之前
    assert!(reorder_vec_relative(
        &mut list,
        |s| *s == "A",
        Some(|s: &&str| *s == "C")
    ));
    assert_eq!(list, vec!["H1", "H2", "B", "H3", "A", "C"]);

    // 将 A 移至末尾
    assert!(reorder_vec_relative(&mut list, |s| *s == "A", None::<fn(&&str) -> bool>));
    assert_eq!(list, vec!["H1", "H2", "B", "H3", "C", "A"]);

    // 再次移至末尾为无操作
    assert!(!reorder_vec_relative(&mut list, |s| *s == "A", None::<fn(&&str) -> bool>));

    // 未知源或未知锚点不改动原数组
    assert!(!reorder_vec_relative(
        &mut list,
        |s| *s == "MISSING",
        Some(|s: &&str| *s == "B")
    ));
    assert!(!reorder_vec_relative(
        &mut list,
        |s| *s == "B",
        Some(|s: &&str| *s == "MISSING")
    ));
    assert!(!reorder_vec_relative(
        &mut list,
        |s| *s == "B",
        Some(|s: &&str| *s == "B")
    ));
    assert_eq!(list, vec!["H1", "H2", "B", "H3", "C", "A"]);
}
