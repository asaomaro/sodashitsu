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
