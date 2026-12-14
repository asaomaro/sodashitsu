use gtk::{
    gdk_pixbuf::{InterpType, Pixbuf},
    prelude::*,
};
use sodashitsu_desktop_assistant::{
    materials::{MaterialStore, is_valid_material_id},
    portrait_catalog::{ARTWORKS as CATALOG, Character},
    preferences::PortraitPreferences,
};
use std::{io::Cursor, process::ExitCode};

pub(super) struct Artwork {
    character: Character,
    bytes: &'static [u8],
    source_size: (i32, i32),
    frame: (i32, i32, i32, i32),
}

// The first entry is the desktop default. Frames follow the original built-in catalog.
const ARTWORKS: [Artwork; 4] = [
    Artwork {
        character: Character::CaptainFemale,
        bytes: include_bytes!("../../assets/captain-female.png"),
        source_size: (1024, 1536),
        frame: (133, 6, 732, 1521),
    },
    Artwork {
        character: Character::CaptainMale,
        bytes: include_bytes!("../../assets/captain-male.png"),
        source_size: (1024, 1536),
        frame: (105, 22, 735, 1501),
    },
    Artwork {
        character: Character::CaptainRobot,
        bytes: include_bytes!("../../assets/captain-robot.png"),
        source_size: (1145, 1374),
        frame: (150, 10, 870, 1359),
    },
    Artwork {
        character: Character::SodashitsuIcon,
        bytes: include_bytes!("../../assets/sodashitsu-icon.svg"),
        source_size: (256, 256),
        // The SVG renders its 64-unit viewBox at four pixels per unit.
        frame: (6, 6, 244, 244),
    },
];

impl Artwork {
    pub(super) fn name(&self) -> &'static str {
        CATALOG
            .iter()
            .find(|(id, _, _)| *id == self.character)
            .expect("catalog artwork")
            .2
    }
}

const USAGE: &str = "Usage: soda-desktop-assistant portrait [--live [--url http://IP:PORT]] [--character ID | --material ID] [--size N]";

struct Options<'a> {
    character: Option<Character>,
    material: Option<&'a str>,
    size: Option<i32>,
    live: bool,
    url: Option<&'a str>,
}
impl<'a> Options<'a> {
    fn parse(flags: &'a [String]) -> Result<Self, &'static str> {
        let mut selected = None;
        let mut material = None;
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
            if !matches!(flag, "--url" | "--character" | "--material" | "--size") {
                return Err(USAGE);
            }
            let value = flags
                .get(index + 1)
                .filter(|v| !v.starts_with("--"))
                .ok_or(USAGE)?;
            match flag {
                "--url" if url.is_none() => url = Some(value.as_str()),
                "--character" if selected.is_none() => {
                    selected = Some(Character::parse(value).ok_or("unknown built-in portrait ID")?)
                }
                "--material" if material.is_none() => {
                    if !is_valid_material_id(value) {
                        return Err("invalid material ID");
                    }
                    material = Some(value.as_str());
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
        if (!live && url.is_some())
            || (selected.is_some() && material.is_some())
            || (live && material.is_some())
        {
            return Err(USAGE);
        }
        Ok(Self {
            character: selected,
            material,
            size,
            live,
            url,
        })
    }

    fn resolve(&self, saved: &PortraitPreferences) -> (&'static Artwork, i32) {
        let character = self.character.unwrap_or(saved.character);
        (
            ARTWORKS
                .iter()
                .find(|artwork| artwork.character == character)
                .expect("catalog artwork"),
            self.size.unwrap_or(saved.size),
        )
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

fn custom_portrait_pixbuf(bytes: Vec<u8>, size: i32) -> Option<Pixbuf> {
    let source = Pixbuf::from_read(Cursor::new(bytes)).ok()?;
    let (width, height) = (i64::from(source.width()), i64::from(source.height()));
    if width <= 0 || height <= 0 {
        return None;
    }
    let longest = width.max(height);
    let size = i64::from(size);
    let scaled =
        |side: i64| ((size * side + longest / 2) / longest).clamp(1, i64::from(i32::MAX)) as i32;
    source.scale_simple(scaled(width), scaled(height), InterpType::Bilinear)
}

pub(super) fn run(flags: &[String]) -> ExitCode {
    let options = match Options::parse(flags) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let preferences = match super::load_preferences() {
        Ok(preferences) => Some(preferences),
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };
    let saved_portrait = preferences
        .as_ref()
        .map(|p| p.portrait.clone())
        .unwrap_or_default();
    let (artwork, size) = options.resolve(&saved_portrait);
    if options.live {
        let endpoint = match options.url {
            Some(url) => super::endpoint(Some(url)),
            None => preferences
                .as_ref()
                .ok_or("could not read desktop settings")
                .and_then(|p| {
                    p.server_origin
                        .ok_or("use --url or save the desktop connection address in settings")
                }),
        };
        let endpoint = match endpoint {
            Ok(endpoint) => endpoint,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        return super::live_portrait_window::run(
            artwork,
            size,
            endpoint,
            saved_portrait.reduced_motion,
            preferences
                .as_ref()
                .map(|p| p.appearance.clone())
                .unwrap_or_default(),
        );
    }
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let custom_choice = if let Some(id) = options.material {
        match MaterialStore::for_current_user().and_then(|s| s.load(id)) {
            Ok((meta, bytes)) => Some((meta.label, bytes)),
            Err(err) => {
                eprintln!("could not load custom material {id}: {err}");
                return ExitCode::from(2);
            }
        }
    } else if options.character.is_none() {
        saved_portrait.custom_material.as_deref().and_then(|id| {
            match MaterialStore::for_current_user().and_then(|s| s.load(id)) {
                Ok((meta, bytes)) => Some((meta.label, bytes)),
                Err(err) => {
                    eprintln!("saved custom material {id} unavailable ({err}); falling back to built-in portrait");
                    None
                }
            }
        })
    } else {
        None
    };

    let (pixbuf, accessible_name) = if let Some((label, bytes)) = custom_choice {
        match custom_portrait_pixbuf(bytes, size) {
            Some(pb) => (pb, label),
            None => {
                if options.material.is_some() {
                    eprintln!("could not decode custom material image");
                    return ExitCode::from(2);
                }
                let Some(pb) = portrait(artwork, size) else {
                    eprintln!("could not load the built-in portrait");
                    return ExitCode::from(1);
                };
                (pb, artwork.name().to_owned())
            }
        }
    } else {
        let Some(pb) = portrait(artwork, size) else {
            eprintln!("could not load the built-in portrait");
            return ExitCode::from(1);
        };
        (pb, artwork.name().to_owned())
    };

    let window = gtk::Window::builder()
        .title("操舵室の立ち絵")
        .resizable(false)
        .build();
    let appearance = preferences
        .as_ref()
        .map(|p| p.appearance.clone())
        .unwrap_or_default();
    super::settings_window::apply_appearance(&window, &appearance);
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 12);
    layout.set_border_width(12);
    let image = gtk::Image::from_pixbuf(Some(&pixbuf));
    image.set_halign(gtk::Align::Center);
    if let Some(accessible) = image.accessible() {
        accessible.set_name(&accessible_name);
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
        assert_eq!(parsed.size, Some(512));
        assert_eq!(parsed.character, Some(Character::CaptainRobot));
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
            vec!["--character", "captain-robot", "--material", "mat-1"],
            vec!["--live", "--material", "mat-1"],
        ] {
            assert!(
                matches!(Options::parse(&args(&flags)), Err(USAGE)),
                "{flags:?}"
            );
        }
        assert!(Options::parse(&args(&["--size", "63"])).is_err());
        assert!(Options::parse(&args(&["--character", "unknown"])).is_err());
        assert!(Options::parse(&args(&["--material", "../escape"])).is_err());
        let mat_flags = args(&["--material", "mat-01_ok", "--size", "128"]);
        let mat = Options::parse(&mat_flags).unwrap();
        assert_eq!(mat.material, Some("mat-01_ok"));
        assert_eq!(mat.size, Some(128));
        let defaults = Options::parse(&[]).unwrap();
        assert!(!defaults.live);
        let saved = PortraitPreferences {
            character: Character::CaptainMale,
            size: 250,
            reduced_motion: true,
            custom_material: None,
        };
        assert_eq!(defaults.resolve(&saved).0.character, Character::CaptainMale);
        assert_eq!(defaults.resolve(&saved).1, 250);
        let partial_flags = args(&["--size", "64"]);
        let partial = Options::parse(&partial_flags).unwrap();
        assert_eq!(partial.resolve(&saved).0.character, Character::CaptainMale);
        assert_eq!(partial.resolve(&saved).1, 64);
    }
}
