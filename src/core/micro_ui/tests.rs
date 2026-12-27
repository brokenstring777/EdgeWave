use super::*;
use crate::core::layout::effective_rail_list_gap_dip;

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
    let left_mid = compute_rail_bubble_rect(rail(PanelSide::Left), 400.0, 0.0, PanelSide::Left, 360.0, 800.0);
    let right_mid = compute_rail_bubble_rect(rail(PanelSide::Right), 400.0, 0.0, PanelSide::Right, 360.0, 800.0);
    assert!((left_mid.w - 32.0).abs() < 1e-4 && (left_mid.h - 32.0).abs() < 1e-4);
    assert!((left_mid.x + left_mid.w * 0.5 - 63.0).abs() < 1e-4);
    assert!((right_mid.x + right_mid.w * 0.5 - 297.0).abs() < 1e-4);
    assert!((left_mid.y - 384.0).abs() < 1e-4);
    assert!((right_mid.y - 384.0).abs() < 1e-4);

    let left = compute_rail_bubble_rect(rail(PanelSide::Left), 400.0, 6.0, PanelSide::Left, 360.0, 800.0);
    let right = compute_rail_bubble_rect(rail(PanelSide::Right), 400.0, -6.0, PanelSide::Right, 360.0, 800.0);
    assert!((left.x + left.w * 0.5 - 63.0).abs() < 1e-4);
    assert!((right.x + right.w * 0.5 - 297.0).abs() < 1e-4);
}

fn rects_overlap(a: RectF, b: RectF) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

#[test]
fn rail_bubble_never_overlaps_rail_row_or_icon_at_max_wave_offsets() {
    use crate::core::layout::LayoutFrame;
    let apps = vec!["a1".to_string(), "a2".to_string()];
    for side in [PanelSide::Left, PanelSide::Right] {
        let gap = effective_rail_list_gap_dip(side, true);
        let frame = LayoutFrame::compute_with_gap(
            360.0,
            800.0,
            side,
            5,
            true,
            0.0,
            &apps,
            &[],
            0.0,
            None,
            false,
            false,
            gap,
        );
        let row = &frame.rows[0];
        let slot_y = row.rect.y + row.rect.h * 0.5;
        for wave_offset in [-6.0_f32, 0.0, 6.0] {
            let bubble = compute_rail_bubble_rect_with_gap(
                frame.rail_rect,
                slot_y,
                wave_offset,
                side,
                360.0,
                800.0,
                gap,
            );
            assert!(
                !rects_overlap(bubble, frame.rail_rect),
                "bubble overlapped rail: side={side:?} offset={wave_offset} bubble={bubble:?} rail={:?}",
                frame.rail_rect
            );
            assert!(
                !rects_overlap(bubble, row.icon_rect),
                "bubble overlapped icon: side={side:?} offset={wave_offset} bubble={bubble:?} icon={:?}",
                row.icon_rect
            );
            assert!(
                !rects_overlap(bubble, row.text_rect),
                "bubble overlapped text: side={side:?} offset={wave_offset} bubble={bubble:?} text={:?}",
                row.text_rect
            );
            match side {
                PanelSide::Left => {
                    assert!(!rects_overlap(bubble, row.rect));
                    assert!(bubble.x >= frame.rail_rect.x + frame.rail_rect.w + 3.0 - 1e-4);
                    assert!(bubble.x + bubble.w <= row.rect.x - 3.0 + 1e-4);
                }
                PanelSide::Right => {
                    assert!(!rects_overlap(bubble, row.rect));
                    assert!(bubble.x >= row.rect.x + row.rect.w + 2.0);
                    assert!(bubble.x >= row.rect.x + row.rect.w + 3.0 - 1e-4);
                    assert!(bubble.x + bubble.w <= frame.rail_rect.x - 3.0 + 1e-4);
                }
            }
        }
    }
}

#[test]
fn rail_bubble_scale_pop_and_smooth_y_settle_without_spinning() {
    let mut bubble = RailBubbleState::new();
    assert!((bubble.scale(false) - RAIL_BUBBLE_SCALE_MIN).abs() < 1e-4);
    assert!((bubble.scale(true) - 1.0).abs() < 1e-4);

    // 首次出现立即吸附目标 Y，避免从窗口顶部飞入
    let first = bubble.tick_at(0.10, true, "A", Some(200.0), false);
    assert!(!first.animating);
    assert!((bubble.display_y().unwrap() - 200.0).abs() < 1e-4);
    assert!((bubble.scale(false) - 1.0).abs() < 1e-4);

    // 移动目标 Y 时平滑过渡并在收敛后停止动画帧
    let moving = bubble.tick_at(0.016, true, "W", Some(400.0), false);
    assert!(moving.animating && moving.changed);
    let mid_y = bubble.display_y().unwrap();
    assert!(mid_y > 200.0 && mid_y < 400.0);

    let mut settled = false;
    for _ in 0..40 {
        if !bubble.tick_at(0.016, true, "W", Some(400.0), false).animating {
            settled = true;
            break;
        }
    }
    assert!(settled);
    assert!((bubble.display_y().unwrap() - 400.0).abs() < 1e-4);

    // reduce_motion 下 Y 与缩放立即直达终值
    let reduced = bubble.tick_at(0.0, true, "Z", Some(620.0), true);
    assert!(!reduced.animating);
    assert!((bubble.display_y().unwrap() - 620.0).abs() < 1e-4);
    assert!((bubble.scale(true) - 1.0).abs() < 1e-4);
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
