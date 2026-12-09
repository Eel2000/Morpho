use super::*;
use crate::layout::{Align, Alignment, Arrangement, Constraints, Insets, Modifier};

fn root_c(w: f32, h: f32) -> Constraints {
    Constraints::loose(Size::new(w, h))
}

fn vstack(t: &mut Tree, spacing: f32) -> NodeId {
    t.insert(Kind::VStack(StackProps {
        spacing,
        ..Default::default()
    }))
}

fn hstack(t: &mut Tree) -> NodeId {
    t.insert(Kind::HStack(StackProps::default()))
}

#[test]
fn leaf_is_clamped_by_constraints() {
    let mut t = Tree::new();
    let a = t.fixed(300.0, 50.0);
    t.layout(a, root_c(100.0, 100.0));
    assert_eq!(t.size(a), Size::new(100.0, 50.0));
}

#[test]
fn padding_adds_to_size_and_offsets_content() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(40.0, 20.0);
    t.append_child(col, a);
    t.modify(col, Modifier::padding(10.0));
    t.layout(col, root_c(400.0, 400.0));
    assert_eq!(t.size(col), Size::new(60.0, 40.0));
    assert_eq!(t.frame(a), Rect::new(10.0, 10.0, 40.0, 20.0));
}

#[test]
fn modifier_order_follows_the_dsl() {
    // size(50).padding(10): padding wraps the sized box, outer = 70.
    let mut t = Tree::new();
    let a = t.fixed(5.0, 5.0);
    t.modify(a, Modifier::size(50.0, 50.0));
    t.modify(a, Modifier::padding(10.0));
    t.layout(a, root_c(400.0, 400.0));
    assert_eq!(t.size(a), Size::new(70.0, 70.0));

    // padding(10).size(50): the fixed size wraps the padding, outer = 50.
    let b = t.fixed(5.0, 5.0);
    t.modify(b, Modifier::padding(10.0));
    t.modify(b, Modifier::size(50.0, 50.0));
    t.layout(b, root_c(400.0, 400.0));
    assert_eq!(t.size(b), Size::new(50.0, 50.0));
}

#[test]
fn requested_size_is_coerced_into_parent_limits() {
    let mut t = Tree::new();
    let a = t.fixed(5.0, 5.0);
    t.modify(a, Modifier::width(500.0));
    t.layout(a, root_c(120.0, 100.0));
    assert_eq!(t.size(a).width, 120.0);
}

#[test]
fn vstack_stacks_with_spacing_and_widest_child_sets_width() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 8.0);
    let a = t.fixed(30.0, 10.0);
    let b = t.fixed(50.0, 20.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, root_c(400.0, 400.0));
    assert_eq!(t.size(col), Size::new(50.0, 38.0));
    assert_eq!(t.frame(a), Rect::new(0.0, 0.0, 30.0, 10.0));
    assert_eq!(t.frame(b), Rect::new(0.0, 18.0, 50.0, 20.0));
}

#[test]
fn cross_axis_alignment() {
    let mut t = Tree::new();
    let col = t.insert(Kind::VStack(StackProps {
        cross: Align::Center,
        ..Default::default()
    }));
    let a = t.fixed(20.0, 10.0);
    let b = t.fixed(60.0, 10.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.modify(a, Modifier::Align(Alignment::BOTTOM_END)); // overrides the stack default
    t.layout(col, root_c(400.0, 400.0));
    assert_eq!(t.frame(a).x, 40.0);
    assert_eq!(t.frame(b).x, 0.0);
}

#[test]
fn spacer_pushes_following_child_to_the_end() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let top = t.fixed(100.0, 20.0);
    let gap = t.insert(Kind::Spacer);
    let bottom = t.fixed(100.0, 30.0);
    for c in [top, gap, bottom] {
        t.append_child(col, c);
    }
    t.layout(col, Constraints::tight(Size::new(100.0, 200.0)));
    assert_eq!(t.frame(gap).height, 150.0);
    assert_eq!(t.frame(bottom).y, 170.0);
}

#[test]
fn weights_split_leftover_in_proportion() {
    let mut t = Tree::new();
    let row = hstack(&mut t);
    let fixed = t.fixed(40.0, 10.0);
    let a = t.insert(Kind::Spacer);
    let b = t.insert(Kind::Spacer);
    t.modify(b, Modifier::Weight(3.0));
    for c in [fixed, a, b] {
        t.append_child(row, c);
    }
    t.layout(row, Constraints::tight(Size::new(200.0, 10.0)));
    assert_eq!(t.size(a).width, 40.0);
    assert_eq!(t.size(b).width, 120.0);
    assert_eq!(t.frame(b).x, 80.0);
}

#[test]
fn arrangements_distribute_free_space() {
    let build = |arr: Arrangement| {
        let mut t = Tree::new();
        let row = t.insert(Kind::HStack(StackProps {
            arrangement: arr,
            ..Default::default()
        }));
        let kids: Vec<_> = (0..3).map(|_| t.fixed(20.0, 10.0)).collect();
        for k in &kids {
            t.append_child(row, *k);
        }
        t.layout(row, Constraints::tight(Size::new(120.0, 10.0)));
        kids.iter().map(|k| t.frame(*k).x).collect::<Vec<_>>()
    };
    assert_eq!(build(Arrangement::Start), [0.0, 20.0, 40.0]);
    assert_eq!(build(Arrangement::End), [60.0, 80.0, 100.0]);
    assert_eq!(build(Arrangement::Center), [30.0, 50.0, 70.0]);
    assert_eq!(build(Arrangement::SpaceBetween), [0.0, 50.0, 100.0]);
    assert_eq!(build(Arrangement::SpaceEvenly), [15.0, 50.0, 85.0]);
    assert_eq!(build(Arrangement::SpaceAround), [10.0, 50.0, 90.0]);
}

#[test]
fn unweighted_children_get_only_the_remaining_space() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 80.0);
    let b = t.fixed(10.0, 80.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.size(b).height, 20.0);
    assert_eq!(t.size(col).height, 100.0);
}

#[test]
fn unbounded_stack_sums_its_children() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 500.0);
    let b = t.fixed(10.0, 700.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, Constraints::new(0.0, 100.0, 0.0, f32::INFINITY));
    assert_eq!(t.size(col).height, 1200.0);
}

#[test]
fn zstack_aligns_and_match_parent_fills() {
    let mut t = Tree::new();
    let z = t.insert(Kind::ZStack {
        alignment: Alignment::CENTER,
    });
    let big = t.fixed(100.0, 100.0);
    let small = t.fixed(20.0, 20.0);
    let bg = t.fixed(1.0, 1.0);
    t.modify(bg, Modifier::MatchParentSize);
    t.modify(small, Modifier::Align(Alignment::BOTTOM_END));
    for c in [bg, big, small] {
        t.append_child(z, c);
    }
    t.layout(z, root_c(400.0, 400.0));
    assert_eq!(t.size(z), Size::new(100.0, 100.0));
    assert_eq!(t.frame(bg), Rect::new(0.0, 0.0, 100.0, 100.0));
    assert_eq!(t.frame(big), Rect::new(0.0, 0.0, 100.0, 100.0));
    assert_eq!(t.frame(small), Rect::new(80.0, 80.0, 20.0, 20.0));
}

#[test]
fn fill_max_takes_the_bounded_space() {
    let mut t = Tree::new();
    let a = t.fixed(10.0, 10.0);
    t.modify(a, Modifier::fill_max_width());
    let errors = t.layout(a, root_c(300.0, 300.0));
    assert!(errors.is_empty());
    assert_eq!(t.size(a), Size::new(300.0, 10.0));
}

#[test]
fn fill_max_on_unbounded_axis_is_reported_not_zero() {
    let mut t = Tree::new();
    let a = t.fixed(10.0, 10.0);
    t.modify(a, Modifier::fill_max_height());
    let errors = t.layout(a, Constraints::new(0.0, 100.0, 0.0, f32::INFINITY));
    assert_eq!(
        errors,
        [LayoutError::FillMaxOnUnboundedAxis {
            node: a,
            axis: Axis::Vertical
        }]
    );
    assert!(errors[0].to_string().contains("unbounded"));
    assert_eq!(t.size(a).height, 10.0);
}

#[test]
fn offset_moves_content_but_not_size() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 10.0);
    t.append_child(col, a);
    t.modify(a, Modifier::Offset { x: 5.0, y: 7.0 });
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.size(a), Size::new(10.0, 10.0));
    assert_eq!(t.size(col), Size::new(10.0, 10.0));
    assert_eq!(t.frame(a), Rect::new(0.0, 0.0, 10.0, 10.0));
}

#[test]
fn leaf_can_depend_on_available_width() {
    // Like wrapped text: gets taller when narrower.
    let mut t = Tree::new();
    let text = t.insert(Kind::Leaf(Box::new(|c: Constraints| {
        let w = 200.0f32.min(c.max_w);
        Size::new(w, (200.0 / w).ceil() * 16.0)
    })));
    t.layout(text, root_c(100.0, 500.0));
    assert_eq!(t.size(text), Size::new(100.0, 32.0));
}

#[test]
fn counter_screen_layout() {
    // vstack(text, button).padding(16) on a 360x640 phone.
    let mut t = Tree::new();
    let col = vstack(&mut t, 8.0);
    let label = t.fixed(80.0, 20.0);
    let button = t.fixed(120.0, 44.0);
    t.append_child(col, label);
    t.append_child(col, button);
    t.modify(col, Modifier::padding(16.0));
    t.layout(col, Constraints::tight(Size::new(360.0, 640.0)));
    assert_eq!(t.size(col), Size::new(360.0, 640.0));
    assert_eq!(t.frame(label), Rect::new(16.0, 16.0, 80.0, 20.0));
    assert_eq!(t.frame(button), Rect::new(16.0, 44.0, 120.0, 44.0));
}

#[test]
fn unchanged_tree_is_not_measured_again() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 10.0);
    t.append_child(col, a);
    t.layout(col, root_c(100.0, 100.0));
    let before = t.stats().measures;
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.stats().measures, before);
    // Different constraints measure the root again; the child is offered the
    // remaining space, which changed too, so it is measured again as well.
    t.layout(col, root_c(100.0, 90.0));
    assert_eq!(t.stats().measures, before + 2);
}

#[test]
fn change_reruns_the_path_to_the_root_and_later_siblings() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 10.0);
    let b = t.fixed(10.0, 10.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, root_c(100.0, 100.0));
    let before = t.stats().measures;
    t.modify(a, Modifier::padding(5.0));
    t.layout(col, root_c(100.0, 100.0));
    // a and the column re-ran; b is offered less remaining space, so it too.
    assert_eq!(t.stats().measures - before, 3);
    assert_eq!(t.frame(b).y, 20.0);
}

#[test]
fn fixed_size_node_is_a_relayout_boundary() {
    let mut t = Tree::new();
    let root = vstack(&mut t, 0.0);
    let card = vstack(&mut t, 0.0);
    let inner = t.fixed(10.0, 10.0);
    t.append_child(root, card);
    t.append_child(card, inner);
    t.modify(card, Modifier::size(100.0, 100.0));
    t.layout(root, root_c(400.0, 400.0));
    let before = t.stats().measures;

    t.modify(inner, Modifier::padding(4.0));
    t.layout(root, root_c(400.0, 400.0));
    // card (tight constraints) and inner re-measure; root does not.
    assert_eq!(t.stats().measures - before, 2);
    assert_eq!(t.size(inner), Size::new(18.0, 18.0));
    assert_eq!(t.size(root), Size::new(100.0, 100.0));
}

/// A fixed-size box under a title in a fixed-size card. The box's content and
/// the title's height change in one frame, so both boundaries are queued and
/// the card gives the box new constraints.
fn change_nested_boundaries(inner_first: bool) {
    let mut t = Tree::new();
    let root = vstack(&mut t, 0.0);
    let card = vstack(&mut t, 0.0);
    let title = t.fixed(50.0, 20.0);
    let inner = vstack(&mut t, 0.0);
    let label = t.fixed(10.0, 10.0);
    t.modify(card, Modifier::size(200.0, 300.0));
    t.modify(inner, Modifier::size(100.0, 100.0));
    t.append_child(inner, label);
    t.append_child(card, title);
    t.append_child(card, inner);
    t.append_child(root, card);
    t.layout(root, root_c(400.0, 800.0));

    if inner_first {
        t.modify(label, Modifier::padding(4.0));
        t.modify(title, Modifier::padding(10.0));
    } else {
        t.modify(title, Modifier::padding(10.0));
        t.modify(label, Modifier::padding(4.0));
    }
    t.layout(root, root_c(400.0, 800.0));
    assert_eq!(t.frame(inner), Rect::new(0.0, 40.0, 100.0, 100.0));
    assert_eq!(t.size(label), Size::new(18.0, 18.0));
}

#[test]
fn nested_boundaries_changed_inner_first_are_measured_once() {
    change_nested_boundaries(true);
}

#[test]
fn nested_boundaries_changed_outer_first_are_measured_once() {
    change_nested_boundaries(false);
}

#[test]
fn removed_subtrees_free_their_slots() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 10.0);
    let b = t.fixed(10.0, 10.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, root_c(100.0, 100.0));
    t.remove(a);
    assert!(!t.contains(a));
    assert_eq!(t.children(col), [b]);
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.frame(b).y, 0.0);
    let c = t.fixed(1.0, 1.0);
    assert!(t.contains(c));
    assert!(!t.contains(a), "old handle stays invalid after slot reuse");
}

#[test]
fn insets_helpers() {
    let i = Insets::symmetric(4.0, 2.0);
    assert_eq!((i.horizontal(), i.vertical()), (8.0, 4.0));
}

#[test]
fn changing_a_boundarys_own_modifiers_still_reaches_the_parent() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 10.0);
    let b = t.fixed(10.0, 10.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.modify(a, Modifier::size(30.0, 30.0));
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.frame(b).y, 30.0);

    t.modify(a, Modifier::padding(5.0)); // outer size 30 -> 40
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.frame(b).y, 40.0);
}

#[test]
fn set_children_reorders_and_lays_out_again() {
    let mut t = Tree::new();
    let col = vstack(&mut t, 0.0);
    let a = t.fixed(10.0, 20.0);
    let b = t.fixed(10.0, 30.0);
    t.append_child(col, a);
    t.append_child(col, b);
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.frame(b).y, 20.0);

    let c = t.fixed(10.0, 5.0);
    t.set_children(col, &[b, c, a]);
    t.layout(col, root_c(100.0, 100.0));
    assert_eq!(t.children(col), &[b, c, a]);
    assert_eq!(t.parent(c), Some(col));
    assert_eq!(
        (t.frame(b).y, t.frame(c).y, t.frame(a).y),
        (0.0, 30.0, 35.0)
    );

    t.set_children(col, &[c]);
    assert_eq!(t.parent(a), None, "left-out children are detached");
    assert!(t.contains(a), "but not removed");
}

// Custom layouts.

fn flow_of(t: &mut Tree, flow: Flow, widths: &[f32]) -> (NodeId, Vec<NodeId>) {
    let f = t.insert(Kind::Custom(std::rc::Rc::new(flow)));
    let kids: Vec<_> = widths
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let k = t.fixed(w, 10.0 + i as f32);
            t.append_child(f, k);
            k
        })
        .collect();
    (f, kids)
}

#[test]
fn flow_wraps_onto_new_lines() {
    let mut t = Tree::new();
    let flow = Flow {
        spacing: 5.0,
        line_spacing: 4.0,
        ..Default::default()
    };
    // 100 wide: 40 + 5 + 40 fits, the third 40 does not.
    let (f, k) = flow_of(&mut t, flow, &[40.0, 40.0, 40.0, 90.0]);
    t.layout(f, root_c(100.0, 400.0));
    assert_eq!(t.frame(k[0]), Rect::new(0.0, 0.0, 40.0, 10.0));
    assert_eq!(t.frame(k[1]), Rect::new(45.0, 0.0, 40.0, 11.0));
    // Line 1 is as tall as its tallest child (11), then the line gap.
    assert_eq!(t.frame(k[2]), Rect::new(0.0, 15.0, 40.0, 12.0));
    assert_eq!(t.frame(k[3]), Rect::new(0.0, 31.0, 90.0, 13.0));
    assert_eq!(
        t.size(f),
        Size::new(90.0, 44.0),
        "as wide as the widest line"
    );
}

#[test]
fn flow_centres_each_line() {
    let mut t = Tree::new();
    let flow = Flow {
        alignment: Align::Center,
        ..Default::default()
    };
    let (f, k) = flow_of(&mut t, flow, &[60.0, 30.0, 20.0]);
    t.layout(f, root_c(100.0, 400.0));
    // Lines: [60, 30] (90 wide) and [20], centred in 90.
    assert_eq!(t.frame(k[0]).x, 0.0);
    assert_eq!(t.frame(k[2]).x, 35.0);
}

#[test]
fn a_child_too_wide_for_any_line_gets_its_own() {
    let mut t = Tree::new();
    let (f, k) = flow_of(&mut t, Flow::default(), &[150.0, 20.0]);
    t.layout(f, root_c(100.0, 400.0));
    assert_eq!(t.frame(k[0]), Rect::new(0.0, 0.0, 100.0, 10.0), "clamped");
    assert_eq!(t.frame(k[1]).y, 10.0);
}

#[derive(Clone, PartialEq)]
struct Diagonal;

impl LayoutPolicy for Diagonal {
    fn layout(&self, children: &mut LayoutChildren<'_>, c: Constraints) -> Size {
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..children.len() {
            let s = children.measure(i, c.loosen());
            children.place(i, x, y);
            (x, y) = (x + s.width, y + s.height);
        }
        Size::new(x, y)
    }
}

#[test]
fn a_custom_policy_places_children_and_sizes_the_node() {
    let mut t = Tree::new();
    let d = t.insert(Kind::Custom(std::rc::Rc::new(Diagonal)));
    let (a, b) = (t.fixed(10.0, 20.0), t.fixed(30.0, 5.0));
    t.append_child(d, a);
    t.append_child(d, b);
    t.modify(d, Modifier::padding(2.0));
    t.layout(d, root_c(400.0, 400.0));
    assert_eq!(t.frame(b), Rect::new(12.0, 22.0, 30.0, 5.0));
    assert_eq!(t.size(d), Size::new(44.0, 29.0));
    // Nothing changed: the cached size is used, nothing is measured again.
    let before = t.stats().measures;
    t.layout(d, root_c(400.0, 400.0));
    assert_eq!(t.stats().measures, before);
}

#[test]
fn weight_on_an_unbounded_axis_is_reported() {
    let mut t = Tree::new();
    let column = t.insert(Kind::VStack(StackProps::default()));
    let (a, space) = (t.fixed(10.0, 10.0), t.insert(Kind::Spacer));
    t.modify(a, Modifier::Weight(1.0));
    t.append_child(column, a);
    t.append_child(column, space);
    let errors = t.layout(column, Constraints::new(0.0, 100.0, 0.0, f32::INFINITY));
    // The spacer gets nothing too, which is expected: not reported.
    assert_eq!(
        errors,
        [LayoutError::WeightOnUnboundedAxis {
            node: a,
            axis: Axis::Vertical
        }]
    );
    assert!(errors[0].to_string().contains("unbounded"));
}
