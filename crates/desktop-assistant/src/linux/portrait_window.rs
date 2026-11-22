struct Artwork {
    id: &'static str,
    name: &'static str,
    bytes: &'static [u8],
    source_size: (i32, i32),
    frame: (i32, i32, i32, i32),
}

// The first entry is the desktop default. Frames follow the original built-in catalog.
const ARTWORKS: [Artwork; 4] = [
    Artwork {
        id: "captain-female",
        name: "女性船長",
        bytes: include_bytes!("../../assets/captain-female.png"),
        source_size: (1024, 1536),
        frame: (133, 6, 732, 1521),
    },
    Artwork {
        id: "captain-male",
        name: "男性船長",
        bytes: include_bytes!("../../assets/captain-male.png"),
        source_size: (1024, 1536),
        frame: (105, 22, 735, 1501),
    },
    Artwork {
        id: "captain-robot",
        name: "ロボット船長",
        bytes: include_bytes!("../../assets/captain-robot.png"),
        source_size: (1145, 1374),
        frame: (150, 10, 870, 1359),
    },
    Artwork {
        id: "sodashitsu-icon",
        name: "操舵室アイコン",
        bytes: include_bytes!("../../assets/sodashitsu-icon.svg"),
        source_size: (256, 256),
        // The SVG renders its 64-unit viewBox at four pixels per unit.
        frame: (6, 6, 244, 244),
    },
];
