use super::*;

fn id(number: u128) -> Uuid {
    Uuid::from_u128(number)
}

fn member(workspace: u128, panes: &[u128]) -> Member {
    Member {
        workspace_id: id(workspace),
        panes: panes.iter().copied().map(id).collect(),
    }
}

fn positions(points: &[(u128, f64, f64)]) -> Positions {
    points
        .iter()
        .map(|&(pane, x, y)| (id(pane), Point { x, y }))
        .collect()
}

fn workspace(id_number: u128) -> FrameId<'static> {
    FrameId::Workspace(id(id_number))
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn nested() -> [Top; 2] {
    [
        Top::Worktree {
            key: "r:local".into(),
            members: vec![member(1, &[11]), member(2, &[21])],
        },
        Top::Workspace(member(3, &[31])),
    ]
}

#[test]
fn rectangles_match_the_fixed_typescript_frame_oracle() {
    let topology = nested();
    let placed = positions(&[(11, 40.0, 60.0), (21, 360.0, 60.0), (31, 40.0, 400.0)]);
    let worktree = FrameId::Worktree("r:local");
    assert_eq!(
        frames(&topology, &placed),
        [
            Frame {
                id: worktree,
                parent: None,
                rect: rect(0.0, -20.0, 680.0, 200.0),
            },
            Frame {
                id: workspace(1),
                parent: Some(worktree),
                rect: rect(20.0, 20.0, 320.0, 140.0),
            },
            Frame {
                id: workspace(2),
                parent: Some(worktree),
                rect: rect(340.0, 20.0, 320.0, 140.0),
            },
            Frame {
                id: workspace(3),
                parent: None,
                rect: rect(20.0, 360.0, 320.0, 140.0),
            },
        ]
    );
    assert!(overlap_areas(&topology, &placed, 0.0).is_empty());
    assert_eq!(
        overlap_areas(&topology, &placed, 20.0),
        BTreeMap::from([((workspace(1), workspace(2)), 3_200.0)])
    );
}

#[test]
fn frame_pairs_include_siblings_and_top_levels_without_comparing_children_with_parents() {
    let topology = nested();
    let original = positions(&[(11, 40.0, 60.0), (21, 360.0, 60.0), (31, 40.0, 400.0)]);
    let siblings_overlap = positions(&[(11, 40.0, 60.0), (21, 340.0, 60.0), (31, 40.0, 400.0)]);
    assert_eq!(
        overlap_increases(&topology, &original, &siblings_overlap),
        [OverlapIncrease {
            first: workspace(1),
            second: workspace(2),
            before: 0.0,
            after: 2_800.0,
        }]
    );
    let larger = positions(&[(11, 40.0, 60.0), (21, 330.0, 60.0), (31, 40.0, 400.0)]);
    assert_eq!(
        overlap_increases(&topology, &siblings_overlap, &larger),
        [OverlapIncrease {
            first: workspace(1),
            second: workspace(2),
            before: 2_800.0,
            after: 4_200.0,
        }]
    );
    assert!(overlap_increases(&topology, &larger, &siblings_overlap).is_empty());
    assert!(overlap_increases(&topology, &larger, &larger).is_empty());
    let external = positions(&[(11, 40.0, 60.0), (21, 360.0, 60.0), (31, 40.0, 140.0)]);
    assert_eq!(
        overlap_increases(&topology, &original, &external),
        [OverlapIncrease {
            first: workspace(3),
            second: FrameId::Worktree("r:local"),
            before: 0.0,
            after: 25_600.0,
        }]
    );
}

#[test]
fn only_current_bounded_panes_contribute_to_frames() {
    let topology = [
        Top::Workspace(member(1, &[11, 12, 13, 14, 15])),
        Top::Worktree {
            key: "r:empty".into(),
            members: vec![member(2, &[21])],
        },
    ];
    let placed = positions(&[
        (11, -1_000_000.0, 0.125),
        (12, f64::NAN, 7.0),
        (13, 1_000_000.125, 1.0),
        (14, 20.0, f64::NEG_INFINITY),
        (15, -999_760.0, 120.125),
        (99, 100.0, 100.0),
    ]);
    assert!(frames(&topology, &Positions::new()).is_empty());
    assert_eq!(
        frames(&topology, &placed),
        [Frame {
            id: workspace(1),
            parent: None,
            rect: rect(-1_000_020.0, -39.875, 480.0, 260.0),
        }]
    );
}

#[test]
fn initial_placement_matches_the_fixed_typescript_cell_oracle() {
    let topology = [
        Top::Workspace(member(1, &[11, 12, 13])),
        Top::Workspace(member(2, &[21])),
        Top::Workspace(member(3, &[31])),
    ];
    let mut actual = Positions::new();
    for (workspace, pane) in [(1, 11), (1, 12), (1, 13), (2, 21), (3, 31)] {
        let result = place_node(&topology, &actual, id(workspace)).unwrap();
        assert_eq!(result.translation, None);
        actual.insert(id(pane), result.position);
    }
    assert_eq!(
        actual,
        positions(&[
            (11, 40.0, 60.0),
            (12, 280.0, 60.0),
            (13, 40.0, 180.0),
            (21, 40.0, -100.0),
            (31, 40.0, -260.0),
        ])
    );
    assert!(overlap_areas(&topology, &actual, 0.0).is_empty());
}

#[test]
fn only_a_trapped_workspace_moves_and_its_relative_positions_match_the_oracle() {
    let topology = [
        Top::Workspace(member(1, &[11, 12, 13])),
        Top::Workspace(member(2, &[21, 22])),
        Top::Workspace(member(3, &[31, 32])),
    ];
    let original = positions(&[
        (11, 40.0, 60.0),
        (12, 280.0, 60.0),
        (21, 520.0, 60.0),
        (22, 520.0, 420.0),
        (31, 40.0, 220.0),
        (32, 280.0, 220.0),
    ]);
    let placement = place_node(&topology, &original, id(1)).unwrap();
    assert_eq!(placement.position, Point { x: -220.0, y: 60.0 });
    let translation = placement.translation.unwrap();
    assert_eq!(translation.scope, workspace(1));
    assert_eq!(
        translation.offset,
        Point {
            x: -260.0,
            y: -120.0
        }
    );
    let mut after = original.clone();
    for pane in [id(11), id(12)] {
        let point = after.get_mut(&pane).unwrap();
        *point = point.by(translation.offset);
    }
    after.insert(id(13), placement.position);
    assert_eq!(after[&id(12)].x - after[&id(11)].x, 240.0);
    assert_eq!(after[&id(12)].y, after[&id(11)].y);
    assert!(overlap_increases(&topology, &original, &after).is_empty());
    assert_eq!(&after[&id(21)], &original[&id(21)]);
    assert_eq!(&after[&id(31)], &original[&id(31)]);
}

#[test]
fn relocating_from_a_boundary_checks_final_coordinates_and_reports_no_space() {
    let lone = [Top::Workspace(member(1, &[11, 12]))];
    let edge = positions(&[(11, 1_000_000.0, 1_000_000.0)]);
    let result = place_node(&lone, &edge, id(1)).unwrap();
    let delta = result.translation.unwrap().offset;
    assert!(result.position.is_bounded());
    let moved = edge[&id(11)].by(delta);
    assert!(moved.is_bounded());
    assert_eq!(moved.rect().overlap(result.position.rect(), 0.0), 0.0);

    let full = [
        Top::Workspace(member(1, &[11, 12])),
        Top::Workspace(member(2, &[21])),
    ];
    let blockers = positions(&[
        (11, -1_000_000.0, -1_000_000.0),
        (12, 1_000_000.0, 1_000_000.0),
    ]);
    assert_eq!(
        place_node(&full, &blockers, id(2)),
        Err(PlacementError::NoSpace)
    );
    assert_eq!(
        place_node(&full, &blockers, id(3)),
        Err(PlacementError::UnknownWorkspace)
    );
}

#[test]
fn edge_candidates_are_bounded_and_use_signed_ties_after_combining_axes() {
    let approved = candidates::ordered_points(vec![20.0, -20.0], vec![20.0, -20.0]);
    assert_eq!(
        approved,
        [
            Point { x: -20.0, y: -20.0 },
            Point { x: 20.0, y: -20.0 },
            Point { x: -20.0, y: 20.0 },
            Point { x: 20.0, y: 20.0 },
        ]
    );
    let mut input: Vec<_> = (0..100).rev().map(f64::from).collect();
    input.extend([f64::NAN, -0.0, 1.0, -1.0]);
    let limited = candidates::ordered_points(input, vec![0.0]);
    assert_eq!(limited.len(), 64);
    assert_eq!(limited[0], Point { x: 0.0, y: 0.0 });
    assert_eq!(limited[1], Point { x: -1.0, y: 0.0 });
    assert_eq!(limited[63], Point { x: 62.0, y: 0.0 });
    assert_eq!(candidates::snap(-10.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(candidates::snap(-30.0), -20.0);
}

#[test]
fn drop_uses_one_correction_for_all_requested_nodes_and_preserves_fractional_offsets() {
    let topology = [
        Top::Workspace(member(1, &[11])),
        Top::Workspace(member(2, &[21, 22])),
    ];
    let saved = positions(&[(11, 100.0, 100.0), (21, 700.0, 100.0), (22, 700.0, 300.0)]);
    let requested = positions(&[(21, 100.375, 100.625), (22, 100.375, 300.625)]);
    let corrected = resolve_drop(&topology, &saved, &requested).unwrap();
    assert_eq!(
        corrected,
        positions(&[(21, 100.375, 260.625), (22, 100.375, 460.625)])
    );
    let mut after = saved.clone();
    after.extend(&corrected);
    assert!(overlap_increases(&topology, &saved, &after).is_empty());
    assert_eq!(corrected[&id(22)].y - corrected[&id(21)].y, 200.0);
    assert_eq!(corrected[&id(22)].x, corrected[&id(21)].x);
    assert_eq!(after[&id(11)], saved[&id(11)]);
}

#[test]
fn symmetric_drops_choose_smaller_signed_y_and_do_not_expand_worktree_sibling_overlap() {
    let topology = [
        Top::Workspace(member(1, &[11])),
        Top::Workspace(member(2, &[21])),
    ];
    let original = positions(&[(11, 100.0, 100.0), (21, 700.0, 100.0)]);
    let centered = positions(&[(21, 100.0, 100.0)]);
    assert_eq!(
        resolve_drop(&topology, &original, &centered).unwrap(),
        positions(&[(21, 100.0, -60.0)])
    );

    let topology = nested();
    let touching = positions(&[(11, 40.0, 60.0), (21, 360.0, 60.0), (31, 40.0, 400.0)]);
    let overlaps_sibling = positions(&[(21, 340.0, 60.0)]);
    assert_eq!(
        resolve_drop(&topology, &touching, &overlaps_sibling).unwrap(),
        positions(&[(21, 360.0, 60.0)])
    );
}

#[test]
fn intended_drop_is_kept_under_existing_overlap_when_no_pair_grows() {
    let topology = [
        Top::Workspace(member(1, &[11])),
        Top::Workspace(member(2, &[21])),
        Top::Workspace(member(3, &[31])),
    ];
    let saved = positions(&[(11, 100.0, 100.0), (21, 160.0, 100.0), (31, 0.0, 900.0)]);
    let requested = positions(&[(21, 160.5, 100.125), (31, -1_000_000.0, 1_000_000.0)]);
    assert_eq!(
        resolve_drop(&topology, &saved, &requested).unwrap(),
        requested
    );
}

#[test]
fn invalid_or_gone_targets_are_rejected_before_considering_the_drop() {
    let topology = [Top::Workspace(member(1, &[11, 12]))];
    let original = positions(&[(11, 40.0, 60.0), (12, 280.0, 60.0)]);
    for coordinate in [f64::NAN, f64::INFINITY, 1_000_000.125] {
        let invalid = positions(&[(11, -500.0, -600.0), (12, coordinate, 700.0)]);
        assert_eq!(
            resolve_drop(&topology, &original, &invalid),
            Err(DropError::InvalidPosition)
        );
    }
    let gone = positions(&[(11, -500.0, -600.0), (13, 400.0, 600.0)]);
    assert_eq!(
        resolve_drop(&topology, &original, &gone),
        Err(DropError::UnknownPane)
    );

    let blocked_topology = [
        Top::Workspace(member(1, &[11, 12])),
        Top::Workspace(member(2, &[21])),
    ];
    let blockers = positions(&[
        (11, -1_000_000.0, -1_000_000.0),
        (12, 1_000_000.0, 1_000_000.0),
    ]);
    let requested = positions(&[(21, 0.0, 0.0)]);
    assert_eq!(
        resolve_drop(&blocked_topology, &blockers, &requested),
        Err(DropError::NoSpace)
    );
}

#[test]
fn jointly_moved_workspaces_cannot_create_a_new_overlap_between_themselves() {
    let topology = [
        Top::Workspace(member(1, &[11])),
        Top::Workspace(member(2, &[21])),
    ];
    let original = positions(&[(11, 0.0, 0.0), (21, 800.0, 0.0)]);
    let requested = positions(&[(11, 100.0, 80.0), (21, 300.0, 80.0)]);
    // A common correction cannot separate these two requests.
    assert_eq!(
        resolve_drop(&topology, &original, &requested),
        Err(DropError::NoSpace)
    );
    let side_by_side = positions(&[(11, 100.0, 80.0), (21, 500.0, 80.0)]);
    assert_eq!(
        resolve_drop(&topology, &original, &side_by_side).unwrap(),
        side_by_side
    );
}
