use gtk::{
    gdk_pixbuf::{InterpType, Pixbuf},
    prelude::*,
};
use std::{io::Cursor, process::ExitCode};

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

fn options(flags: &[String]) -> Result<(&'static Artwork, i32), &'static str> {
    let mut selected = None;
    let mut size = None;
    for pair in flags.chunks(2) {
        match pair {
            [flag, id] if flag == "--character" && selected.is_none() => {
                selected = Some(
                    ARTWORKS
                        .iter()
                        .find(|artwork| artwork.id == id)
                        .ok_or("unknown built-in portrait ID")?,
                );
            }
            [flag, value] if flag == "--size" && size.is_none() => {
                size = Some(
                    value
                        .parse::<i32>()
                        .ok()
                        .filter(|value| (64..=512).contains(value))
                        .ok_or("portrait size must be an integer from 64 to 512")?,
                );
            }
            _ => return Err("Usage: soda-desktop-assistant portrait [--character ID] [--size N]"),
        }
    }
    Ok((selected.unwrap_or(&ARTWORKS[0]), size.unwrap_or(192)))
}

fn portrait(artwork: &Artwork, size: i32) -> Option<Pixbuf> {
    let source = Pixbuf::from_read(Cursor::new(artwork.bytes)).ok()?;
    if (source.width(), source.height()) != artwork.source_size {
        return None;
    }
    let (x, y, width, height) = artwork.frame;
    let longest = width.max(height);
    let scaled = |side| (size * side + longest / 2) / longest;
    source.new_subpixbuf(x, y, width, height).scale_simple(
        scaled(width),
        scaled(height),
        InterpType::Bilinear,
    )
}

pub(super) fn run(flags: &[String]) -> ExitCode {
    let (artwork, size) = match options(flags) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let Some(pixbuf) = portrait(artwork, size) else {
        eprintln!("could not load the built-in portrait");
        return ExitCode::from(1);
    };

    let window = gtk::Window::builder()
        .title("操舵室の立ち絵")
        .resizable(false)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 12);
    layout.set_border_width(12);
    let image = gtk::Image::from_pixbuf(Some(&pixbuf));
    image.set_halign(gtk::Align::Center);
    if let Some(accessible) = image.accessible() {
        accessible.set_name(artwork.name);
    }
    layout.pack_start(&image, false, false, 0);
    let close = gtk::Button::with_label("閉じる");
    let owner = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = owner.upgrade() {
            window.close();
        }
    });
    layout.pack_start(&close, false, false, 0);
    window.add(&layout);
    window.connect_destroy(|_| gtk::main_quit());
    window.show_all();
    gtk::main();
    ExitCode::SUCCESS
}
