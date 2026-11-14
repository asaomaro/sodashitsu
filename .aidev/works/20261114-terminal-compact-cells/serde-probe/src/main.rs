use alacritty_terminal::{term::cell::{Cell,Flags,Hyperlink},vte::ansi::{Color,NamedColor,Rgb}};
use serde_json::{json,Value};
fn main(){
 let mut cases:Vec<Value>=Vec::new();
 let mut add=|name:String,c:Cell|cases.push(json!({"name":name,"cell":c}));
 add("default".into(),Cell::default());
 let named=[NamedColor::Black,NamedColor::Red,NamedColor::Green,NamedColor::Yellow,NamedColor::Blue,NamedColor::Magenta,NamedColor::Cyan,NamedColor::White,NamedColor::BrightBlack,NamedColor::BrightRed,NamedColor::BrightGreen,NamedColor::BrightYellow,NamedColor::BrightBlue,NamedColor::BrightMagenta,NamedColor::BrightCyan,NamedColor::BrightWhite,NamedColor::Foreground,NamedColor::Background,NamedColor::Cursor,NamedColor::DimBlack,NamedColor::DimRed,NamedColor::DimGreen,NamedColor::DimYellow,NamedColor::DimBlue,NamedColor::DimMagenta,NamedColor::DimCyan,NamedColor::DimWhite,NamedColor::BrightForeground,NamedColor::DimForeground];
 for color in named{let c=Cell{c:'漢',fg:Color::Named(color),bg:Color::Named(color),..Cell::default()};add(format!("named-{color:?}"),c);}
 for i in 0..=255u8{let c=Cell{c:'🫠',fg:Color::Indexed(i),bg:Color::Indexed(255-i),..Cell::default()};add(format!("indexed-{i}"),c);}
 for n in [0,1,127,254,255]{let c=Cell{c:'\u{10ffff}',fg:Color::Spec(Rgb{r:n,g:255-n,b:127}),bg:Color::Spec(Rgb{r:255-n,g:n,b:0}),..Cell::default()};add(format!("rgb-{n}"),c);}
 for bit in 0..32{let c=Cell{flags:Flags::from_bits_retain(1u32<<bit),..Cell::default()};add(format!("flag-bit-{bit}"),c);}
 for flags in [u32::MAX,0x55555555,0xaaaaaaaa]{let c=Cell{c:'\0',flags:Flags::from_bits_retain(flags),..Cell::default()};add(format!("flags-{flags:x}"),c);}
 let mut extra=Cell::default();extra.push_zerowidth('\u{301}');extra.push_zerowidth('\u{308}');extra.set_underline_color(Some(Color::Indexed(255)));extra.set_hyperlink(Some(Hyperlink::new(Some("fixed-id"),"https://example.test/漢字".to_owned())));add("all-extra".into(),extra.clone());
 extra.clear_wide();add("empty-marks-with-link".into(),extra.clone());extra.set_hyperlink(None);extra.set_underline_color(None);add("cleared-extra".into(),extra);
 let mut empty=Cell::default();empty.push_zerowidth('x');empty.clear_wide();add("some-empty-extra".into(),empty);
 println!("{}",serde_json::to_string_pretty(&json!({"kind":"owned native Cell logical serde baseline before compact representation","cases":cases})).unwrap());
}
