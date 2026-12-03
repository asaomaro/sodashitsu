use gtk::{
    gdk_pixbuf::{InterpType, Pixbuf},
    prelude::*,
};
use std::{io::Cursor, process::ExitCode};

pub(super) struct Artwork {
    id: &'static str,
    pub(super) name: &'static str,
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

const USAGE: &str = "Usage: soda-desktop-assistant portrait [--live [--url http://IP:PORT]] [--character ID] [--size N]";

struct Options<'a> {
    artwork: &'static Artwork,
    size: i32,
    live: bool,
    url: Option<&'a str>,
}
impl<'a> Options<'a> {
    fn parse(flags: &'a [String]) -> Result<Self, &'static str> {
        let mut selected = None;
        let mut size = None;
        let mut live = false;
        let mut url = None;
        let mut index = 0;
        while index < flags.len() {
            let flag = flags[index].as_str();
            if flag == "--live" {
                if live {
                    return Err(USAGE);
                }
                live = true;
                index += 1;
                continue;
            }
            if !matches!(flag, "--url" | "--character" | "--size") {
                return Err(USAGE);
            }
            let value = flags
                .get(index + 1)
                .filter(|v| !v.starts_with("--"))
                .ok_or(USAGE)?;
            match flag {
                "--url" if url.is_none() => url = Some(value.as_str()),
                "--character" if selected.is_none() => {
                    selected = Some(
                        ARTWORKS
                            .iter()
                            .find(|a| a.id == value)
                            .ok_or("unknown built-in portrait ID")?,
                    )
                }
                "--size" if size.is_none() => {
                    size = Some(
                        value
                            .parse::<i32>()
                            .ok()
                            .filter(|v| (64..=512).contains(v))
                            .ok_or("portrait size must be an integer from 64 to 512")?,
                    )
                }
                _ => return Err(USAGE),
            }
            index += 2;
        }
        if !live && url.is_some() {
            return Err(USAGE);
        }
        Ok(Self {
            artwork: selected.unwrap_or(&ARTWORKS[0]),
            size: size.unwrap_or(192),
            live,
            url,
        })
    }
}

pub(super) fn portrait(artwork: &Artwork, size: i32) -> Option<Pixbuf> {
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
    let options = match Options::parse(flags) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let (artwork, size) = (options.artwork, options.size);
    if options.live {
        let endpoint = match super::endpoint(options.url) {
            Ok(endpoint) => endpoint,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        return super::live_portrait_window::run(artwork, size, endpoint);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| (*s).to_owned()).collect()
    }
    #[test]
    fn portrait_options_accept_order_and_reject_invalid_combinations() {
        let flags = args(&[
            "--size",
            "512",
            "--url",
            "http://127.0.0.1:1234",
            "--live",
            "--character",
            "captain-robot",
        ]);
        let parsed = Options::parse(&flags).unwrap();
        assert!(parsed.live);
        assert_eq!(parsed.size, 512);
        assert_eq!(parsed.artwork.id, "captain-robot");
        assert_eq!(parsed.url, Some("http://127.0.0.1:1234"));
        for flags in [
            vec!["--live", "--live"],
            vec!["--url", "http://127.0.0.1:1"],
            vec!["--live", "--url"],
            vec!["--size"],
            vec!["--character", "--live"],
            vec!["--unknown"],
            vec!["--size", "64", "--size", "64"],
            vec!["--live", "--url", "a", "--url", "b"],
        ] {
            assert!(
                matches!(Options::parse(&args(&flags)), Err(USAGE)),
                "{flags:?}"
            );
        }
        assert!(Options::parse(&args(&["--size", "63"])).is_err());
        assert!(Options::parse(&args(&["--character", "unknown"])).is_err());
        let defaults = Options::parse(&[]).unwrap();
        assert!(!defaults.live);
        assert_eq!(defaults.size, 192);
    }
}
