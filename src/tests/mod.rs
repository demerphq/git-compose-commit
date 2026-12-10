use super::*;
use std::ffi::OsString;

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn message(values: &[&str]) -> String {
    compose(args(values)).unwrap().0
}

#[test]
fn formats_subject_and_wrapped_text() {
    assert_eq!(
        message(&[
            "--compose-text",
            "A paragraph with   extra spaces that should become one line.",
            "--compose-subject=Make output readable",
        ]),
        "Make output readable\n\nA paragraph with extra spaces that should become one line.\n"
    );
}

#[test]
fn wraps_long_text_at_the_commit_margin() {
    let text = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
    let wrapped = wrap_paragraph(text);
    assert!(wrapped
        .lines()
        .all(|line| line.chars().count() <= WRAP_WIDTH));
    assert_eq!(wrapped.replace('\n', " "), text);
}

#[test]
fn renders_aligned_ascii_table() {
    assert_eq!(
        message(&[
            "--compose-th=Name,State",
            "--compose-tr=cache,ready",
            "--compose-tr=worker,waiting",
        ]),
        "+--------+---------+\n| Name   | State   |\n+--------+---------+\n| cache  | ready   |\n| worker | waiting |\n+--------+---------+\n"
    );
}

#[test]
fn renders_semicolon_separated_table_rows() {
    assert_eq!(
        message(&["--table-head=A,B", "--table-rows=x,y;long,z"]),
        "+------+---+\n| A    | B |\n+------+---+\n| x    | y |\n| long | z |\n+------+---+\n"
    );
}

#[test]
fn renders_horizontal_chart_with_scaling_and_alignment() {
    assert_eq!(
        message(&["--hbar-chart=float=left;width=10;data=test:10,reading:20",]),
        "test    | ##### 10\nreading | ########## 20\n"
    );
}

#[test]
fn keeps_positive_horizontal_values_visible_after_scaling() {
    assert_eq!(
        message(&["--hbar-chart=float=left;width=4;data=large:100,small:1"]),
        "large | #### 100\nsmall | # 1\n"
    );
}

#[test]
fn renders_horizontal_flow_chart_as_a_box_chain() {
    assert_eq!(
        message(&["--hflow-chart=float=left;data=Parse,Validate,Commit"]),
        concat!(
            "+----------+     +----------+     +----------+\n",
            "|  Parse   | --> | Validate | --> |  Commit  |\n",
            "+----------+     +----------+     +----------+\n",
        )
    );
}

#[test]
fn horizontal_flow_chart_boxes_align_across_all_rows() {
    let rendered = message(&["--hflow-chart=float=left;data=Parse,Validate,Commit"]);
    let lines = rendered.lines().collect::<Vec<_>>();
    let border_starts = lines[0]
        .match_indices("+----------+")
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let label_starts = lines[1]
        .match_indices('|')
        .step_by(2)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    assert_eq!(border_starts, label_starts);
    assert_eq!(lines[0], lines[2]);
}

#[test]
fn renders_vertical_flow_chart_as_a_box_chain() {
    assert_eq!(
        message(&["--vflow-chart=float=left;data=Parse,Validate"]),
        concat!(
            "+----------+\n",
            "|  Parse   |\n",
            "+----------+\n",
            "      |\n",
            "      v\n",
            "+----------+\n",
            "| Validate |\n",
            "+----------+\n",
        )
    );
}

#[test]
fn flow_chart_requires_data_clause_when_configured_and_two_boxes() {
    assert!(compose(args(&["--hflow-chart=float=right;Parse,Validate"]))
        .unwrap_err()
        .contains("requires data= when chart settings are specified"));
    assert_eq!(
        compose(args(&["--vflow-chart=only"])).unwrap_err(),
        "--vflow-chart requires at least two boxes"
    );
}

#[test]
fn parses_operation_style_flowchart_nodes_and_settings() {
    let diagram =
        parse_flow_diagram_options("direction=horizontal;float=right;nodesep=0.6;ranksep=1.2")
            .unwrap();
    assert_eq!(diagram.direction, "LR");
    assert_eq!(diagram.alignment, ChartAlignment::Right);
    assert_eq!(diagram.node_sep, 0.6);
    assert_eq!(diagram.rank_sep, 1.2);
    assert_eq!(
        parse_flow_node("check:Has value?", FlowNodeShape::Decision).unwrap(),
        ("check".to_owned(), "Has value?".to_owned())
    );
    assert_eq!(escape_dot_label(r#"Has "value"?"#), r#"Has \"value\"?"#);
    assert_eq!(
        parse_flow_edges("start -> check [label=\"valid\"]").unwrap(),
        vec![FlowEdge {
            from: "start".to_owned(),
            to: "check".to_owned(),
            label: Some("valid".to_owned()),
        }]
    );
    assert_eq!(parse_flow_edges("start -> check -> save").unwrap().len(), 2);
}

#[test]
fn rejects_bad_flowchart_ids_and_edges() {
    assert!(parse_flow_node("bad-id:Label", FlowNodeShape::Box).is_err());
    assert_eq!(
        parse_flow_node("end:Label", FlowNodeShape::Box).unwrap().0,
        "end"
    );
    assert!(parse_flow_edges("start to finish").is_err());
    assert!(parse_flow_diagram_options("direction=diagonal").is_err());
    assert!(parse_flow_diagram_options("nodesep=0").is_err());
}

#[test]
fn flowchart_nodes_get_ascii_shapes_and_edges_stay_ascii() {
    let input = "\n+-------+\n| Start |\n+-------+\n+--------+\n| Valid? |\n+--------+";
    let nodes = vec![
        FlowNode {
            id: "start".into(),
            label: "Start".into(),
            shape: FlowNodeShape::Terminal,
        },
        FlowNode {
            id: "valid".into(),
            label: "Valid?".into(),
            shape: FlowNodeShape::Decision,
        },
    ];
    assert_eq!(
        style_flow_nodes(input, &nodes),
        "\n(-------)\n( Start )\n(-------)\n/--------\\\n| Valid? |\n\\--------/"
    );
    assert_eq!(to_ascii_diagram("┌─┐\n│▼│\n└─┘"), "+-+\n|v|\n+-+");
}

fn layout_graph(
    nodes: &[(&str, &str, f64, f64)],
    edges: &[(usize, usize, Option<&str>)],
) -> hascii::model::LayoutGraph {
    use hascii::model::{BBox, Edge, LayoutGraph, Node, NodeShape, Point, RankDir};
    LayoutGraph {
        bb: BBox {
            x_min: 0.0,
            y_min: 0.0,
            x_max: 200.0,
            y_max: 500.0,
        },
        nodes: nodes
            .iter()
            .enumerate()
            .map(|(gvid, (name, label, x, y))| Node {
                gvid,
                name: (*name).into(),
                label: (*label).into(),
                center: Point { x: *x, y: *y },
                width_pts: 60.0,
                height_pts: 36.0,
                shape: NodeShape::Box,
                fillcolor: None,
            })
            .collect(),
        edges: edges
            .iter()
            .enumerate()
            .map(|(gvid, (tail_idx, head_idx, label))| Edge {
                gvid,
                tail_idx: *tail_idx,
                head_idx: *head_idx,
                label: label.map(|label| format!(" {label} ")),
                label_pos: None,
                arrow_end: None,
                arrow_start: None,
                control_points: Vec::new(),
            })
            .collect(),
        subgraphs: Vec::new(),
        rankdir: RankDir::TB,
    }
}

#[test]
fn vertical_flowchart_layout_ignores_graphviz_coordinate_drift() {
    let edges = [
        (0, 1, None),
        (1, 2, None),
        (2, 3, Some("yes")),
        (2, 4, Some("no")),
        (3, 5, None),
        (4, 5, None),
    ];
    // node centres as reported by graphviz 16.1.0, in points
    let graphviz_16 = layout_graph(
        &[
            ("start", "Start", 89.0, 469.5),
            ("read", "Read input", 89.0, 360.5),
            ("valid", "Valid?", 89.0, 251.5),
            ("save", "Save", 27.0, 127.0),
            ("reject", "Report error", 153.0, 127.0),
            ("done", "Done", 89.0, 18.0),
        ],
        &edges,
    );
    // the same ranks and ordering with the drifted spacing of another release
    let drifted = layout_graph(
        &[
            ("start", "Start", 80.0, 430.0),
            ("read", "Read input", 80.0, 330.0),
            ("valid", "Valid?", 80.0, 210.0),
            ("save", "Save", 30.0, 110.0),
            ("reject", "Report error", 141.0, 110.0),
            ("done", "Done", 85.0, 20.0),
        ],
        &edges,
    );

    let rendered = render_vertical_layout(&graphviz_16, 0.8, 1.0).expect("layered graph");
    assert_eq!(
        render_vertical_layout(&drifted, 0.8, 1.0).as_deref(),
        Some(rendered.as_str())
    );

    let rendered = to_ascii_diagram(&rendered);
    let lines = rendered.lines().collect::<Vec<_>>();
    let fork = lines
        .iter()
        .position(|line| line.contains("| yes"))
        .expect("labelled branch");
    assert_eq!(lines[fork - 1], "    +---------+---------+");
    assert_eq!(lines[fork], "    | yes               | no");
    assert_eq!(
        lines
            .iter()
            .filter(|line| **line == "    +---------+---------+")
            .count(),
        2,
        "fork and merge should be symmetric"
    );
}

#[test]
fn horizontal_flowchart_layout_ignores_graphviz_coordinate_drift() {
    let edges = [
        (0, 1, None),
        (1, 2, Some("yes")),
        (1, 3, Some("no")),
        (2, 4, None),
        (3, 4, None),
    ];
    let mut graph = layout_graph(
        &[
            ("start", "Start", 27.0, 72.0),
            ("valid", "Valid?", 130.0, 72.0),
            ("save", "Save", 260.0, 126.0),
            ("reject", "Report error", 260.0, 18.0),
            ("done", "Done", 380.0, 72.0),
        ],
        &edges,
    );
    graph.rankdir = hascii::model::RankDir::LR;
    let mut drifted = layout_graph(
        &[
            ("start", "Start", 30.0, 80.0),
            ("valid", "Valid?", 150.0, 75.0),
            ("save", "Save", 300.0, 140.0),
            ("reject", "Report error", 300.0, 10.0),
            ("done", "Done", 420.0, 70.0),
        ],
        &edges,
    );
    drifted.rankdir = hascii::model::RankDir::LR;

    let rendered = render_horizontal_layout(&graph, 0.5, 0.5);
    assert_eq!(render_horizontal_layout(&drifted, 0.5, 0.5), rendered);
    let rendered = to_ascii_diagram(&rendered);
    let rows = rendered.lines().collect::<Vec<_>>();
    let row_of = |label: &str| rows.iter().position(|row| row.contains(label)).unwrap();
    assert_eq!(
        row_of("Valid?") - row_of("Save"),
        row_of("Report error") - row_of("Valid?"),
        "branches should sit symmetrically about the decision"
    );
}

#[test]
fn vertical_flowchart_layout_declines_rank_skipping_edges() {
    let graph = layout_graph(
        &[
            ("a", "A", 50.0, 300.0),
            ("b", "B", 20.0, 200.0),
            ("c", "C", 50.0, 100.0),
        ],
        &[(0, 1, None), (1, 2, None), (0, 2, None)],
    );
    assert_eq!(render_vertical_layout(&graph, 0.8, 1.0), None);
}

#[test]
fn renders_speech_and_thought_bubbles_with_each_speaker() {
    assert_eq!(
        message(&["--bubble=speaker=cat;style=voice;speaker-side=below;bubble-side=center;phrase=Mooooo;float=left"]),
        concat!(
            " .------.\n",
            "( Mooooo )\n",
            " '------'\n",
            "     \\\n",
            "   /\\_/\\\n",
            "  ( o.o )\n",
            "   > ^ <\n",
        )
    );
    let dog = message(&["--bubble=speaker=dog;style=voice;phrase=Mooooo;float=left"]);
    assert!(dog.contains("(    @\\___"));
    let person = message(&[
        "--bubble=speaker=stick-figure;style=voice;speaker-side=below;bubble-side=center;phrase=Hello;float=left",
    ]);
    assert!(person.contains("    O\n"));
    assert!(person.contains("   /|\\\n"));

    let thought = message(&[
        "--bubble=speaker=cat;style=thought;speaker-side=below;bubble-side=center;phrase=Hmm;float=left",
    ]);
    assert!(thought.contains("   O\n   o\n   .\n"));
}

#[test]
fn bubble_alignment_supports_left_center_and_right() {
    let left = message(&["--bubble=speaker=cat;style=voice;speaker-side=below;bubble-side=center;phrase=Hi;float=left"]);
    let centered = message(&["--bubble=speaker=cat;style=voice;speaker-side=below;bubble-side=center;phrase=Hi;float=center"]);
    let right = message(&["--bubble=speaker=cat;style=voice;speaker-side=below;bubble-side=center;phrase=Hi;float=right"]);
    assert!(left.starts_with(" .--."));
    assert!(centered.starts_with(&format!("{} .--.", " ".repeat(32))));
    assert!(right.starts_with(&format!("{} .--.", " ".repeat(65))));
}

#[test]
fn short_speech_bubble_sits_above_cat() {
    assert_eq!(
        message(&["--bubble=speaker=cat;style=voice;phrase=Hi;speaker-side=below;bubble-side=center;float=left"]),
        concat!(
            " .--.\n",
            "( Hi )\n",
            " '--'\n",
            "   \\\n",
            " /\\_/\\\n",
            "( o.o )\n",
            " > ^ <\n",
        )
    );
}

#[test]
fn bubble_speaker_can_sit_to_either_side() {
    assert_eq!(
        message(&["--bubble=speaker=cat;style=voice;phrase=Hi;speaker-side=left;bubble-side=center;float=left"]),
        concat!(
            " /\\_/\\       .--.\n",
            "( o.o ) <-- ( Hi )\n",
            " > ^ <       '--'\n",
        )
    );
    assert!(
        message(&["--bubble=speaker=cat;style=voice;phrase=Hi;speaker-side=right;bubble-side=center;float=left"])
            .contains("( Hi ) --> ( o.o )")
    );
}

#[test]
fn side_speech_bubble_keeps_avatar_in_one_column() {
    let rendered =
        message(&["--bubble=speaker=cat;style=voice;phrase=Hi;speaker-side=right;float=left"]);
    let lines = rendered.lines().collect::<Vec<_>>();
    let head = lines.iter().find(|line| line.contains("/\\_/\\")).unwrap();
    let face = lines.iter().find(|line| line.contains("( o.o )")).unwrap();
    let feet = lines.iter().find(|line| line.contains("> ^ <")).unwrap();
    assert_eq!(
        head.find("/\\_/\\").unwrap() - 1,
        face.find("( o.o )").unwrap()
    );
    assert_eq!(
        feet.find("> ^ <").unwrap() - 1,
        face.find("( o.o )").unwrap()
    );
}

#[test]
fn multiline_bubble_keeps_right_hand_avatar_in_one_column() {
    let rendered = message(&[
        "--wrap-width=30",
        "--bubble=speaker=cat;style=thought;speaker-side=right;phrase=hello world there;float=left",
    ]);
    let lines = rendered.lines().collect::<Vec<_>>();
    let head = lines.iter().find(|line| line.contains("/\\_/\\")).unwrap();
    let face = lines.iter().find(|line| line.contains("( o.o )")).unwrap();
    let feet = lines.iter().find(|line| line.contains("> ^ <")).unwrap();
    assert_eq!(
        head.find("/\\_/\\").unwrap() - 1,
        face.find("( o.o )").unwrap()
    );
    assert_eq!(
        feet.find("> ^ <").unwrap() - 1,
        face.find("( o.o )").unwrap()
    );
}

#[test]
fn bubble_defaults_above_speaker_and_fits_message_margin() {
    let phrase = "You can't make things up and expect the computer to understand what you mean!";
    for speaker in ["cat", "dog", "stick-figure"] {
        for style in ["voice", "thought"] {
            for side in ["left", "center", "right"] {
                for alignment in ["left", "center", "right"] {
                    let rendered = message(&[format!(
                        "--bubble=speaker={speaker};style={style};bubble-side={side};float={alignment};phrase={phrase}"
                    )
                    .as_str()]);
                    let avatar = bubble_avatar(match speaker {
                        "cat" => BubbleSpeaker::Cat,
                        "dog" => BubbleSpeaker::Dog,
                        _ => BubbleSpeaker::StickFigure,
                    });
                    let phrase_row = rendered.find("You can't").unwrap();
                    let avatar_row = rendered.rfind(avatar[0]).unwrap();
                    assert!(phrase_row < avatar_row, "{rendered}");
                    assert!(
                        rendered
                            .lines()
                            .all(|line| line.chars().count() <= WRAP_WIDTH),
                        "{speaker} {style} {side} {alignment}: {rendered}"
                    );
                }
            }
        }
    }
}

#[test]
fn below_bubbles_fit_a_narrow_message_margin() {
    for speaker in ["cat", "dog", "stick-figure"] {
        for side in ["left", "center", "right"] {
            for style in ["speech", "thought"] {
                let rendered = message(&[
                    "--wrap-width=20",
                    format!(
                        "--bubble=speaker={speaker};style={style};phrase=one two three four five six;bubble-side={side};float=left"
                    )
                    .as_str(),
                ]);
                assert!(
                    rendered.lines().all(|line| line.chars().count() <= 20),
                    "{speaker} {side} {style}: {rendered}"
                );
            }
        }
    }
}

#[test]
fn speech_bubble_has_one_pointer_below_the_frame() {
    let rendered = message(&[
        "--bubble=speaker=dog;style=voice;speaker-side=below;bubble-side=left;float=left;phrase=You can't make things up and expect the computer to understand what you mean!",
    ]);
    let lines = rendered.lines().collect::<Vec<_>>();
    let frame_bottom = lines.iter().position(|line| line.contains("'---")).unwrap();
    assert_eq!(lines[frame_bottom + 1].trim(), "\\");
    assert!(lines[frame_bottom + 2].contains("/ \\__"));
}

#[test]
fn speech_pointer_aims_at_the_speakers_head() {
    for (side, mark) in [("left", '\\'), ("center", '\\'), ("right", '/')] {
        let rendered = message(&[format!(
            "--bubble=speaker=cat;style=speech;phrase=Hi;speaker-side=below;bubble-side={side};float=left"
        )
        .as_str()]);
        let lines = rendered.lines().collect::<Vec<_>>();
        let pointer = lines.iter().find(|line| line.contains(mark)).unwrap();
        let face = lines.iter().find(|line| line.contains("( o.o )")).unwrap();
        assert_eq!(pointer.find(mark), face.find('.'), "{side}: {rendered}");
    }
}

#[test]
fn bubble_side_shifts_the_bubble_over_the_speaker() {
    let left = message(&[
        "--bubble=speaker=stick-figure;style=voice;phrase=Hi;speaker-side=below;bubble-side=left;float=left",
    ]);
    let center = message(&[
        "--bubble=speaker=stick-figure;style=voice;phrase=Hi;speaker-side=below;bubble-side=center;float=left",
    ]);
    let right = message(&[
        "--bubble=speaker=stick-figure;style=voice;phrase=Hi;speaker-side=below;bubble-side=right;float=left",
    ]);
    let offset = |rendered: &str| {
        let bubble_x = rendered
            .lines()
            .find(|line| line.contains("( Hi )"))
            .unwrap()
            .find('(')
            .unwrap();
        let head_x = rendered
            .lines()
            .find(|line| line.trim() == "O")
            .unwrap()
            .find('O')
            .unwrap();
        bubble_x as isize - head_x as isize
    };
    assert!(offset(&left) < offset(&center));
    assert!(offset(&center) < offset(&right));
}

#[test]
fn bubble_requires_speaker_and_phrase() {
    assert_eq!(
        compose(args(&["--bubble=speaker=cat"])).unwrap_err(),
        "--bubble requires phrase=..."
    );
    assert_eq!(
        compose(args(&["--bubble=speaker=fox;phrase=Hello"])).unwrap_err(),
        "--bubble speaker must be cat, dog, stick-figure, cow, robot, owl, dragon, penguin, duck, or ghost"
    );
    assert!(message(&["--bubble=phrase=Hello"]).contains("Hello"));
}

#[test]
fn additional_bubble_speakers_render_and_fit() {
    for speaker in ["cow", "robot", "owl", "dragon", "penguin", "duck", "ghost"] {
        for side in ["below", "left", "right"] {
            for style in ["speech", "thought"] {
                for position in ["left", "center", "right"] {
                    let option = format!(
                        "--bubble=speaker={speaker};style={style};phrase=Hi;speaker-side={side};bubble-side={position};float=left"
                    );
                    let rendered = message(&["--wrap-width=20", &option]);
                    assert!(rendered.contains("Hi"), "{speaker} {side}: {rendered}");
                    assert!(
                        rendered.lines().all(|line| display_width(line) <= 20),
                        "{speaker} {side} {style} {position}: {rendered}"
                    );
                }
            }
        }
    }
}

#[test]
fn unicode_palettes_and_sparklines_are_opt_in() {
    let table = message(&[
        "--charset=unicode",
        "--table-head=Item,Value",
        "--table-row=猫,2",
    ]);
    assert!(table.starts_with("┌"));
    assert!(table.contains("│ 猫"));
    let ascii = message(&["--sparkline=float=left;label=Load;data=-2,0,2"]);
    assert_eq!(ascii, "Load: .+@\n");
    let unicode = message(&["--charset=unicode", "--sparkline=float=left;data=-2,0,2"]);
    assert_eq!(unicode, "▁▅█\n");
    assert_eq!(
        message(&["--sparkline=float=left;label=Load;min=-10;max=10;endpoints=true;data=-10,0,10"]),
        "Load: .+@ (-10 -> 10)\n"
    );
    assert_eq!(message(&["--sparkline=float=left;data=3,3,3"]), "+++\n");
    for option in [
        "--sparkline=NaN,1",
        "--sparkline=min=0;data=-1,2",
        "--charset=auto",
    ] {
        assert!(compose(args(&[option])).is_err(), "{option}");
    }
    assert!(compose(args(&[
        "--wrap-width=20",
        "--sparkline=1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21"
    ]))
    .is_err());
}

#[test]
fn progress_and_checklists_render_and_validate() {
    assert_eq!(
        message(&["--progress=float=left;label=Migration;width=5;value=40%"]),
        "Migration: [##...] 40%\n"
    );
    assert_eq!(
        message(&[
            "--charset=unicode",
            "--progress=float=left;width=5;value=2/5"
        ]),
        "[██░░░] 40%\n"
    );
    assert_eq!(
        message(&[
            "--checklist-item=done:Schema",
            "--checklist-item=todo:Backfill"
        ]),
        "[x] Schema\n[ ] Backfill\n"
    );
    // Plain text is a todo item, colon and all.
    assert_eq!(
        message(&["--checklist-item=Backfill", "--checklist-item=Note: later"]),
        "[ ] Backfill\n[ ] Note: later\n"
    );
    assert!(compose(args(&["--checklist-item=todo: "])).is_err());
    for value in ["101%", "1/0", "-1%", "NaN%"] {
        assert!(compose(args(&[&format!("--progress={value}")])).is_err());
    }
}

#[test]
fn banners_and_badges_respect_width_and_charset() {
    assert_eq!(
        message(&["--banner=text=Hi;style=box;width=8;float=left"]),
        "+------+\n|  Hi  |\n+------+\n"
    );
    assert_eq!(
        message(&[
            "--charset=unicode",
            "--banner=text=Hi;style=box;width=8;float=left"
        ]),
        "┌──────┐\n│  Hi  │\n└──────┘\n"
    );
    assert_eq!(
        message(&["--badges=labels=PERF,TESTED;float=left"]),
        "[ PERF ] [ TESTED ]\n"
    );
    assert_eq!(
        message(&["--badges=labels=A,B;style=boxed;float=left"]),
        "+---+ +---+\n| A | | B |\n+---+ +---+\n"
    );
    assert!(compose(args(&["--banner=text=too wide;style=box;width=4"])).is_err());
    assert!(compose(args(&["--badges=labels=A,,B"])).is_err());
}

#[test]
fn fortunes_are_opt_in_and_seeded() {
    let first = message(&["--rand-seed=42", "--fortune=random"]);
    assert_eq!(first, message(&["--rand-seed=42", "--fortune=random"]));
    let explicit = message(&["--rand-seed=42", "--fortune=2"]);
    assert!(explicit.contains("One more cache"));
    assert!(compose(args(&["--fortune=0"])).is_err());
    assert!(compose(args(&["--fortune=7"])).is_err());
}

#[test]
fn stamps_have_named_art_and_optional_labels() {
    for name in [
        "approved",
        "warning",
        "tests",
        "achievement",
        "bug",
        "rip",
        "deprecated",
        "performance",
    ] {
        let option = format!("--stamp=name={name};label=Done;float=left");
        let output = message(&[&option]);
        assert!(output.contains("Done"), "{name}: {output}");
        assert!(output.lines().count() >= 2);
    }
    assert!(message(&["--stamp=name=rip;float=left"]).contains("|RIP|"));
    assert!(compose(args(&["--stamp=unknown"])).is_err());
}

#[test]
fn bubble_accepts_plain_text_with_random_defaults() {
    for phrase in ["Hello there", "x=1; this is text", "speaker: hello"] {
        let options = format!("--bubble={phrase}");
        let output = message(&["--rand-seed=42", &options]);
        assert!(output.contains(phrase), "{output}");
    }
    assert_eq!(
        message(&["--rand-seed=42", "--bubble=Hello there"]),
        message(&["--rand-seed=42", "--bubble=phrase=Hello there"]),
    );
    assert_eq!(
        compose(args(&["--bubble=   "])).unwrap_err(),
        "--bubble phrase cannot be empty"
    );
    assert_eq!(
        compose(args(&["--bubble=speaker=cat;unknown=value;phrase=Hi"])).unwrap_err(),
        "--bubble has unknown option 'unknown'"
    );
}

#[test]
fn unicode_display_columns_align_messages_and_diagrams() {
    assert_eq!(wrap_paragraph_at("猫 猫 猫", 6), "猫 猫\n猫");
    assert_eq!(
        wrap_paragraph_at("e\u{301} e\u{301}", 3),
        "e\u{301} e\u{301}"
    );

    let table = message(&[
        "--table-head=Name,Value",
        "--table-row=猫,yes",
        "--table-row=e\u{301},no",
    ]);
    for line in table.lines() {
        assert_eq!(display_width(line), 16, "{line}");
    }

    let chart = message(&["--hflow-chart=float=left;data=猫,e\u{301}"]);
    let widths: Vec<_> = chart.lines().map(display_width).collect();
    assert!(widths.iter().all(|width| *width == widths[0]), "{chart}");

    let bubble =
        message(&["--bubble=speaker=cat;style=speech;phrase=猫;speaker-side=right;float=left"]);
    let face = bubble
        .lines()
        .find(|line| line.contains("( o.o )"))
        .unwrap();
    let head = bubble
        .lines()
        .find(|line| line.contains("/\\_/\\"))
        .unwrap();
    assert_eq!(
        display_width(&face[..face.find("( o.o )").unwrap()]),
        display_width(&head[..head.find("/\\_/\\").unwrap()]) - 1
    );
}

#[test]
fn branching_flowchart_aligns_unicode_labels() {
    for direction in ["horizontal", "vertical"] {
        let chart = message(&[
            &format!("--flow-chart=direction={direction};float=left"),
            "--flow-terminal=start:猫",
            "--flow-decision=check:e\u{301}?",
            "--flow-node=done:好的",
            "--flow-edge=start -> check",
            "--flow-edge=check -> done [label=\"猫\"]",
        ]);
        let lines: Vec<_> = chart.lines().collect();
        for label in ["猫", "e\u{301}?", "好的"] {
            let row = lines
                .iter()
                .position(|line| line.contains(label) && (line.contains('|') || line.contains('(')))
                .unwrap();
            let label_start = lines[row].find(label).unwrap();
            let left = lines[row][..label_start].rfind(['|', '(']).unwrap();
            let after_label = label_start + label.len();
            let right = after_label + lines[row][after_label..].find(['|', ')']).unwrap();
            let left_col = display_width(&lines[row][..left]);
            let right_col = display_width(&lines[row][..right]);
            assert_eq!(
                lines[row - 1].chars().nth(left_col),
                Some(if label == "猫" {
                    '('
                } else if label == "e\u{301}?" {
                    '/'
                } else {
                    '+'
                }),
                "{chart}"
            );
            assert_eq!(
                lines[row - 1].chars().nth(right_col),
                Some(if label == "猫" {
                    ')'
                } else if label == "e\u{301}?" {
                    '\\'
                } else {
                    '+'
                }),
                "{chart}"
            );
        }
        assert!(chart.contains("猫"));
    }
    let zero_width = message(&[
        "--flow-chart=direction=horizontal;float=left",
        "--flow-node=start:\u{301}",
        "--flow-node=done:Done",
        "--flow-edge=start -> done",
    ]);
    let widths: Vec<_> = zero_width.lines().map(display_width).collect();
    assert!(
        widths.iter().all(|width| *width == widths[0]),
        "{zero_width}"
    );
    let unicode = message(&[
        "--charset=unicode",
        "--flow-chart=direction=horizontal;float=left",
        "--flow-node=start:A+B",
        "--flow-node=done:猫",
        "--flow-edge=start -> done",
    ]);
    assert!(unicode.contains("│ A+B │"), "{unicode}");
    assert!(unicode.contains("▶│ 猫 │"), "{unicode}");
    let widths: Vec<_> = unicode.lines().map(display_width).collect();
    assert!(widths.iter().all(|width| *width == widths[0]), "{unicode}");
}

#[test]
fn random_seed_reproduces_choices_and_is_not_forwarded_to_git() {
    let first = compose(args(&[
        "--rand-seed",
        "12345",
        "--bubble=phrase=Hello",
        "--allow-empty",
    ]))
    .unwrap();
    let second = compose(args(&[
        "--bubble=phrase=Hello",
        "--allow-empty",
        "--compose-rand-seed=12345",
    ]))
    .unwrap();
    assert_eq!(first, second);
    assert_eq!(first.1, args(&["--allow-empty"]));
}

#[test]
fn rejects_invalid_and_duplicate_random_seeds() {
    assert_eq!(
        compose(args(&["--rand-seed=nope"])).unwrap_err(),
        "--rand-seed must be an unsigned integer"
    );
    assert_eq!(
        compose(args(&["--rand-seed=1", "--compose-rand-seed=2"])).unwrap_err(),
        "--rand-seed may only be specified once"
    );
}

#[test]
fn renders_fields_callouts_and_custom_wrap_width() {
    assert_eq!(
        message(&[
            "--wrap-width=32",
            "--text=A long paragraph that will wrap at the requested margin.",
            "--field=Backend:sqlite",
            "--field=Endpoint:https://example.test/api/path",
            "--note=Keep existing configuration files compatible with this change.",
            "--warning=This migration removes the old index after validation.",
        ]),
        concat!(
            "A long paragraph that will wrap\n",
            "at the requested margin.\n\n",
            "Backend : sqlite\n",
            "Endpoint: https://example.test/api/path\n\n",
            "Note: Keep existing\n",
            "      configuration files\n",
            "      compatible with this\n",
            "      change.\n\n",
            "Warning: This migration removes\n",
            "         the old index after\n",
            "         validation.\n",
        )
    );
}

#[test]
fn rejects_invalid_wrap_width_and_field_syntax() {
    assert_eq!(
        compose(args(&["--wrap-width=19"])).unwrap_err(),
        "--wrap-width must be an integer from 20 to 256"
    );
    assert_eq!(
        compose(args(&["--field=missing-separator"])).unwrap_err(),
        "--field requires KEY:VALUE"
    );
    assert_eq!(
        compose(args(&["--wrap-width=72", "--compose-wrap-width=80"])).unwrap_err(),
        "--wrap-width may only be specified once"
    );
}

#[test]
fn parses_toml_user_defaults_and_rejects_duplicate_keys() {
    let path = std::env::temp_dir().join(format!(
        "git-compose-commit-config-{}-{}.toml",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(
        &path,
        concat!(
            "# User formatting defaults\n",
            "wrap_width = 68\n",
            "rand_seed = 123\n",
            "bubble_speaker = \"cat\"\n",
            "bubble_style = \"thought\"\n",
            "bubble_speaker_side = \"below\"\n",
            "bubble_side = \"center\"\n",
            "bubble_float = \"left\"\n",
        ),
    )
    .expect("write config fixture");
    let config = load_config_from(&path).expect("parse config fixture");
    assert_eq!(config.wrap_width, Some(68));
    assert_eq!(config.rand_seed, Some(123));
    assert_eq!(config.bubble_speaker, Some(BubbleSpeaker::Cat));
    assert_eq!(config.bubble_style, Some(BubbleStyle::Thought));
    assert_eq!(config.bubble_speaker_side, Some(SpeakerSide::Below));
    assert_eq!(config.bubble_side, Some(BubbleSide::Center));
    assert_eq!(config.bubble_float, Some(ChartAlignment::Left));

    std::fs::write(&path, "wrap_width = 68\nwrap_width = 72\n")
        .expect("write duplicate key fixture");
    let error = load_config_from(&path).unwrap_err();
    assert!(error.contains("duplicate setting wrap_width"));
    std::fs::remove_file(path).expect("remove config fixture");
}

#[test]
fn renders_vertical_chart_with_height_and_default_center_alignment() {
    assert_eq!(
        message(&["--vbar-chart=height=4;data=test:10,reading:20,writing:1"]),
        concat!(
            "                      20 |            #\n",
            "                         |            #\n",
            "                         |    #       #\n",
            "                         |    #       #       #\n",
            "                       0 +------------------------\n",
            "                            test   reading writing\n",
        )
    );
}

#[test]
fn bare_chart_data_defaults_to_centering() {
    assert_eq!(
        message(&["--hbar-chart=test:1,reading:2"]),
        concat!(
            "                  test    | ############ 1\n",
            "                  reading | ######################## 2\n",
        )
    );
}

#[test]
fn rejects_chart_with_fewer_than_two_data_items() {
    assert_eq!(
        compose(args(&["--vbar-chart=test:1"])).unwrap_err(),
        "--vbar-chart requires at least two data items"
    );
    assert!(compose(args(&["--hbar-chart=height=4;data=test:1,read:2"]))
        .unwrap_err()
        .contains("uses width= for its bar scale"));
    assert!(compose(args(&["--vbar-chart=height=4;test:1,read:2"]))
        .unwrap_err()
        .contains("requires data= when chart settings are specified"));
}

#[test]
fn supports_unprefixed_message_and_footer_aliases() {
    assert_eq!(
        message(&[
            "--subject=Alias support",
            "--text=See [#1] for context.",
            "--line=Refs: #2",
            "--footer-1=Additional context",
        ]),
        "Alias support\n\nSee [#1] for context.\n\nRefs: #2\n\n[#1] Additional context\n"
    );
}

#[test]
fn default_list_is_numbered_and_nested_list_can_return_to_parent() {
    assert_eq!(
        message(&[
            "--compose-list-item=first",
            "--compose-list-item=second",
            "--compose-list=bullets",
            "--compose-list-item=nested",
            "--compose-list-end",
            "--compose-list-item=third",
        ]),
        "1. first\n2. second\n  * nested\n3. third\n"
    );
}

#[test]
fn numlist_and_bullets_aliases_select_list_styles() {
    assert_eq!(
        message(&[
            "--numlist",
            "--list-item=first",
            "--bullets",
            "--list-item=nested",
            "--list-end",
            "--compose-list-item=second",
        ]),
        "1. first\n  * nested\n2. second\n"
    );
}

#[test]
fn outputs_aligned_footers_and_ignores_backtick_references() {
    assert_eq!(
        message(&[
            "--compose-text=See `[#9]` and [#1] for details.",
            "--compose-footer-1=This explanation is intentionally long enough to wrap across multiple lines cleanly.",
        ]),
        "See `[#9]` and [#1] for details.\n\n[#1] This explanation is intentionally long enough to wrap across\n     multiple lines cleanly.\n"
    );
}

#[test]
fn rejects_missing_and_unreferenced_footers() {
    assert!(compose(args(&["--compose-text=Missing [#2] hook"]))
        .unwrap_err()
        .contains("no matching --compose-footer-2"));

    assert!(compose(args(&[
        "--compose-footer-2=orphan",
        "--compose-text=no reference",
    ]))
    .unwrap_err()
    .contains("no matching [#2] reference"));
}

#[test]
fn preserves_git_arguments_and_path_separator() {
    let (_, git_args) = compose(args(&[
        "--compose-subject",
        "subject",
        "--all",
        "--",
        "--compose-text",
    ]))
    .unwrap();
    assert_eq!(git_args, args(&["--all", "--", "--compose-text"]));
}

fn text_message(values: &[&str]) -> String {
    compose_for(args(values), Tool::Text).unwrap().0
}

fn text_error(values: &[&str]) -> String {
    compose_for(args(values), Tool::Text).unwrap_err()
}

#[test]
fn bullet_char_changes_bullets_and_checklists() {
    assert_eq!(
        message(&[
            "--bullet-char=-",
            "--bullets",
            "--list-item=a",
            "--checklist-item=done:b"
        ]),
        "- a\n\n- [x] b\n"
    );
    // Without it, plain output keeps its historical markers.
    assert_eq!(
        message(&["--bullets", "--list-item=a", "--checklist-item=done:b"]),
        "* a\n\n[x] b\n"
    );
    assert!(compose(args(&["--bullet-char=x"])).is_err());
}

#[test]
fn commit_wrapping_never_starts_a_line_with_a_hash() {
    let wrapped = message(&[
        "--wrap-width=20",
        "--text=a fix that closes issue #1234 today",
    ]);
    assert_eq!(wrapped, "a fix that closes\nissue #1234 today\n");
}

#[test]
fn text_only_options_are_rejected_by_the_commit_tool() {
    for option in [
        "--heading=1:x",
        "--code=x",
        "--code-file=x",
        "--code-lang=x",
        "--format=markdown",
        "--compose-heading=1:x",
    ] {
        let name = option.split('=').next().unwrap();
        assert_eq!(
            compose(args(&[option])).unwrap_err(),
            format!("{name} is only available in cli-compose-text")
        );
    }
    assert_eq!(
        compose(args(&["--wrap-width=0"])).unwrap_err(),
        "--wrap-width must be an integer from 20 to 256"
    );
}

#[test]
fn headings_and_code_blocks() {
    assert_eq!(
        text_message(&[
            "--heading=2:Layer 1",
            "--code-lang=rust",
            "--code=let x = \"```\";"
        ]),
        "## Layer 1\n\n````rust\nlet x = \"```\";\n````\n"
    );
    assert_eq!(
        text_message(&["--format=pod", "--heading=3:Name", "--code=a\n\nb\n"]),
        "=head3 Name\n\n    a\n\n    b\n"
    );
    assert!(text_error(&["--heading=7:x"]).contains("level from 1 to 6"));
    assert!(text_error(&["--heading=x"]).contains("LEVEL:TEXT"));
    assert_eq!(
        text_error(&["--code-lang=sh", "--text=x"]),
        "--code-lang must be followed by --code or --code-file"
    );
    assert_eq!(
        text_error(&["--code-lang=sh"]),
        "--code-lang must be followed by --code or --code-file"
    );
}

#[test]
fn no_wrap_joins_paragraphs() {
    let long = "word ".repeat(40);
    assert_eq!(
        text_message(&["--wrap-width=0", &format!("--text={long}")]),
        format!("{}\n", long.trim_end())
    );
}

#[test]
fn markdown_format_renders_markdown_structures() {
    assert_eq!(
        text_message(&[
            "--format=markdown",
            "--wrap-width=30",
            "--numlist",
            "--list-item=first",
            "--bullets",
            "--list-item=nested under the number",
            "--list-end",
            "--checklist-item=todo:task with enough words to wrap around",
            "--th=A,B",
            "--tr=x|y,z",
            "--text=See [#1].",
            "--note=Mind it.",
            "--footer-1=The footnote.",
        ]),
        "1. first\n   - nested under the number\n\n\
- [ ] task with enough words\n  to wrap around\n\n\
| A    | B   |\n|------|-----|\n| x\\|y | z   |\n\n\
See [^1].\n\n**Note:** Mind it.\n\n[^1]: The footnote.\n"
    );
}

#[test]
fn markdown_wrapping_keeps_spans_and_avoids_list_markers() {
    let out = text_message(&[
        "--format=markdown",
        "--wrap-width=24",
        "--text=Use `cargo test --all` and see [the guide](https://example.com/guide) - or not.",
    ]);
    assert_eq!(
        out,
        // The link is wider than the margin; the dash stays on its line
        // rather than starting the next one as a list item.
        "Use `cargo test --all`\nand see\n[the guide](https://example.com/guide) -\nor not.\n"
    );
}

#[test]
fn pod_format_renders_pod_structures() {
    assert_eq!(
        text_message(&[
            "--format=pod",
            "--bullets",
            "--list-item=one",
            "--numlist",
            "--list-item=inner",
            "--list-end",
            "--warning=Careful.",
            "--field=Key:value",
            "--sparkline=float=left;data=1,2,3",
        ]),
        "=over 4\n\n=item *\n\none\n\n=over 4\n\n=item 1.\n\ninner\n\n=back\n\n=back\n\n\
B<Warning:> Careful.\n\n    Key: value\n\n    .+@\n"
    );
}

#[test]
fn config_sets_bullet_char_and_text_format() {
    let dir = std::env::temp_dir().join(format!("compose-config-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    fs::write(&path, "bullet_char = \"-\"\nformat = \"pod\"\n").unwrap();
    let config = load_config_from(&path).unwrap();
    assert_eq!(config.bullet_char, Some('-'));
    assert_eq!(config.format, Some(Format::Pod));
    fs::write(&path, "format = \"html\"\n").unwrap();
    assert!(load_config_from(&path)
        .unwrap_err()
        .contains("plain, markdown or pod"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn table_cells_escape_commas_and_semicolons() {
    assert_eq!(
        parse_table_rows(r"a\,b,c\;d;e,f\g"),
        vec![vec!["a,b", "c;d"], vec!["e", r"f\g"]]
    );
    assert_eq!(
        message(&["--table-head=A,B", r"--table-row=1\,000,x\;y"]),
        "+-------+-----+\n| A     | B   |\n+-------+-----+\n| 1,000 | x;y |\n+-------+-----+\n"
    );
}
