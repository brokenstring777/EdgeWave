use super::*;

fn rail(side: PanelSide) -> RectF {
    RectF {
        x: if side == PanelSide::Left { 0.0 } else { 316.0 },
        y: 100.0,
        w: 44.0,
        h: 600.0,
    }
}

#[test]
fn rail_bubble_mirrors_geometry_and_syncs_wave_offset() {
    let left = compute_rail_bubble_rect(rail(PanelSide::Left), 400.0, 6.0, PanelSide::Left, 360.0, 800.0);
    let right = compute_rail_bubble_rect(rail(PanelSide::Right), 400.0, -6.0, PanelSide::Right, 360.0, 800.0);
    assert!((left.w - 36.0).abs() < 1e-4 && (left.h - 36.0).abs() < 1e-4);
    assert!((left.x + left.w * 0.5 - 58.0).abs() < 1e-4);
    assert!((right.x + right.w * 0.5 - 302.0).abs() < 1e-4);
    assert!((left.x - (360.0 - right.x - right.w)).abs() < 1e-4);
    assert!((left.y - 382.0).abs() < 1e-4);
}

#[test]
fn rail_bubble_clamps_to_vertical_rail_and_window_edges() {
    let top = compute_rail_bubble_rect(rail(PanelSide::Left), 5.0, 0.0, PanelSide::Left, 360.0, 800.0);
    let bottom = compute_rail_bubble_rect(rail(PanelSide::Left), 790.0, 0.0, PanelSide::Left, 360.0, 800.0);
    assert!((top.y - 100.0).abs() < 1e-4);
    assert!((bottom.y + bottom.h - 700.0).abs() < 1e-4);
    let narrow = compute_rail_bubble_rect(rail(PanelSide::Left), 400.0, 6.0, PanelSide::Left, 60.0, 800.0);
    assert!(narrow.x >= 0.0 && narrow.x + narrow.w <= 60.0);
}

#[test]
fn rail_bubble_fades_in_out_and_settles_without_frames() {
    let mut bubble = RailBubbleState::new();
    let first = bubble.tick(0.05, true, "W", false);
    assert!(first.animating && first.changed);
    assert!((bubble.alpha() - 0.5).abs() < 1e-4);
    let done = bubble.tick(0.05, true, "W", false);
    assert!(!done.animating && done.changed);
    assert_eq!(bubble.label(), "W");
    assert!((bubble.alpha() - 1.0).abs() < 1e-4);
    assert!(!bubble.tick(0.016, true, "W", false).animating);

    let out_mid = bubble.tick(0.07, false, "W", false);
    assert!(out_mid.animating && out_mid.changed);
    assert!((bubble.alpha() - 0.5).abs() < 1e-4);
    let out_end = bubble.tick(0.07, false, "W", false);
    assert!(!out_end.animating && out_end.changed);
    assert!(bubble.alpha() <= f32::EPSILON);
    let idle = bubble.tick(0.25, false, "W", false);
    assert!(!idle.animating && !idle.changed);
}

#[test]
fn rail_bubble_reduce_motion_switches_instantly_and_supports_all_labels() {
    let mut bubble = RailBubbleState::new();
    for (idx, (slot, expected)) in [(0, "★"), (23, "W"), (27, "#")].into_iter().enumerate() {
        let out = bubble.tick(0.0, true, rail_bubble_label(slot), true);
        assert!(!out.animating);
        if idx == 0 {
            assert!(out.changed);
        }
        assert!((bubble.alpha() - 1.0).abs() < 1e-4);
        assert_eq!(bubble.label(), expected);
    }
    let hide = bubble.tick(0.0, false, "W", true);
    assert!(!hide.animating && hide.changed);
    assert!(bubble.alpha() <= f32::EPSILON);
    assert!(!bubble.is_visible());
}

#[test]
fn scroll_cue_fades_in_holds_without_animation_then_fades_out() {
    let mut cue = ListScrollCueState::new();
    assert_eq!(cue.phase(), ListScrollCuePhase::Hidden);
    assert!(!cue.note_scroll(400.0, false));
    assert_eq!(cue.phase(), ListScrollCuePhase::FadeIn);
    let mid = cue.tick(0.05, false);
    assert!(mid.animating && !mid.entered_hold);
    assert!(cue.alpha(false) > 0.5);
    let hold = cue.tick(0.05, false);
    assert!(!hold.animating && hold.entered_hold && !hold.dismissed);
    assert!(cue.is_holding());
    assert!((cue.alpha(false) - 1.0).abs() < 1e-4);
    let silent = cue.tick(0.50, false);
    assert!(!silent.animating && !silent.entered_hold && !silent.dismissed);
    assert!(cue.begin_fade_out(false));
    let out_mid = cue.tick(0.125, false);
    assert!(out_mid.animating && !out_mid.dismissed);
    assert!(cue.alpha(false) < 0.5);
    let out_end = cue.tick(0.125, false);
    assert!(!out_end.animating && out_end.dismissed);
    assert!(cue.is_hidden());
    assert!(cue.alpha(false) <= f32::EPSILON);
}

#[test]
fn scroll_cue_continuous_scroll_renews_hold_and_resumes_without_jump() {
    let mut cue = ListScrollCueState::new();
    cue.note_scroll(400.0, false);
    cue.tick(0.10, false);
    assert!(cue.is_holding());
    assert!(cue.note_scroll(400.0, false));
    assert!(cue.is_holding());
    assert!(!cue.tick(0.25, false).animating);
    assert!(cue.begin_fade_out(false));
    cue.tick(0.125, false);
    let alpha_before = cue.alpha(false);
    assert!(!cue.note_scroll(400.0, false));
    assert_eq!(cue.phase(), ListScrollCuePhase::FadeIn);
    assert!((cue.alpha(false) - alpha_before).abs() < 1e-4);
    assert!(cue.tick(0.12, false).entered_hold);
}

#[test]
fn scroll_cue_rejects_non_scrollable_and_reduce_motion_skips_fades() {
    let mut cue = ListScrollCueState::new();
    assert!(!cue.note_scroll(0.0, false));
    assert!(!cue.note_scroll(0.5, false));
    assert!(cue.is_hidden());
    assert!(compute_list_scroll_cue_rect(
        RectF { x: 40.0, y: 100.0, w: 288.0, h: 400.0 },
        PanelSide::Left,
        0.0,
        0.0,
    )
    .is_none());

    let mut reduced = ListScrollCueState::new();
    assert!(reduced.note_scroll(400.0, true));
    assert!(reduced.is_holding());
    assert!((reduced.alpha(true) - 1.0).abs() < 1e-4);
    let hold = reduced.tick(0.5, true);
    assert!(!hold.animating && !hold.entered_hold);
    assert!(!reduced.begin_fade_out(true));
    assert!(reduced.is_hidden());
    assert!(reduced.alpha(true) <= f32::EPSILON);
}

#[test]
fn scroll_cue_geometry_mirrors_sides_and_clamps_thumb_height() {
    let left_clip = RectF { x: 40.0, y: 100.0, w: 288.0, h: 400.0 };
    let right_clip = RectF { x: 32.0, y: 100.0, w: 288.0, h: 400.0 };
    let top = compute_list_scroll_cue_rect(left_clip, PanelSide::Left, 0.0, 400.0).expect("cue");
    let mid = compute_list_scroll_cue_rect(left_clip, PanelSide::Left, 200.0, 400.0).expect("cue");
    let end = compute_list_scroll_cue_rect(left_clip, PanelSide::Left, 400.0, 400.0).expect("cue");
    assert!((top.w - 2.5).abs() < 1e-4);
    assert!((top.h - 194.0).abs() < 1e-3);
    assert!((top.y - 106.0).abs() < 1e-3);
    assert!((mid.y - 203.0).abs() < 1e-3);
    assert!((end.y - 300.0).abs() < 1e-3);
    assert!((top.x - 323.5).abs() < 1e-4);
    let right = compute_list_scroll_cue_rect(right_clip, PanelSide::Right, 0.0, 400.0).expect("cue");
    assert!((right.x - 34.0).abs() < 1e-4);
    let tiny = compute_list_scroll_cue_rect(left_clip, PanelSide::Left, 0.0, 1_000_000.0).expect("cue");
    assert!((tiny.h - 20.0).abs() < 1e-4);
    let near_max = compute_list_scroll_cue_rect(left_clip, PanelSide::Left, 0.0, 0.6).expect("cue");
    assert!(near_max.h <= 388.0 && near_max.h > 387.0);
}
