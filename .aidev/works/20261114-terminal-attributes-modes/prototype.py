"""Research-only owned copies. Never mutate production/registry/frozen sources."""
from pathlib import Path
import shutil, json, hashlib, sys, subprocess
w=Path(__file__).resolve().parent
root=w.parents[2]
up=Path('/home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/vte-0.15.0')
harness = len(sys.argv) == 1
vendor = (w/'probe/vendor') if harness else Path(sys.argv[1]).resolve()
if (vendor.is_relative_to(root) and not vendor.is_relative_to(w)) or vendor.is_relative_to(up.parent) or vendor.is_relative_to(Path('/workspaces/sodashitsu-main-live-assistant-agents')):
    raise SystemExit('protected prototype destination')
if vendor.exists():raise SystemExit('prototype exists; refusing overwrite')
vendor.mkdir()
base = 'd7cd8e1'
for source_path, package in [('crates/terminal','terminal'),('third_party/alacritty_terminal','alacritty_terminal')]:
    names=subprocess.check_output(['git','-C',str(root),'ls-tree','-rz','--name-only',base,'--',source_path]).split(b'\0')
    for name in names:
        if not name:continue
        relative=Path(name.decode()).relative_to(source_path)
        destination=vendor/package/relative
        destination.parent.mkdir(parents=True,exist_ok=True)
        destination.write_bytes(subprocess.check_output(['git','-C',str(root),'show',base+':'+name.decode()]))
(vendor/'vte').mkdir();shutil.copytree(up/'src',vendor/'vte/src')
for p in up.iterdir():
 if p.is_file() and (p.name in ['Cargo.toml','Cargo.toml.orig','README.md'] or p.name.startswith('LICENSE')):shutil.copyfile(p,vendor/'vte'/p.name)
def replace(p,old,new):
 s=p.read_text();assert s.count(old)==1,(p,old,s.count(old));p.write_text(s.replace(old,new,1))
if harness:
    manifest=w/'probe/Cargo.toml'
    if 'path = "../../../../crates/terminal"' in manifest.read_text():
        replace(manifest,'path = "../../../../crates/terminal"','path = "vendor/terminal"')
    if '[workspace.package]' not in manifest.read_text():
        with manifest.open('a') as f:f.write('\n[workspace.package]\nversion="0.1.0"\nedition="2024"\nrust-version="1.100"\npublish=false\n[workspace.dependencies]\nserde_json="=1.0.154"\n')
replace(vendor/'terminal/Cargo.toml','../../third_party/alacritty_terminal','../alacritty_terminal')
replace(vendor/'alacritty_terminal/Cargo.toml','[dependencies.vte]\n','[dependencies.vte]\npath = "../vte"\n')
p=vendor/'vte/src/ansi.rs'
replace(p,'pub trait Handler {','''pub trait Handler {
    fn xterm_sgr(&mut self, _params: &[u16]) -> bool { false }
    fn xterm_soft_reset(&mut self) {}
''')
replace(p,'    while let Some(param) = params.next() {', '    while let Some(param) = params.next() {\n        if handler.xterm_sgr(param) { continue; }')
replace(p,"            ('p', [b'$']) => {","            ('p', [b'!']) => handler.xterm_soft_reset(),\n            ('p', [b'$']) => {")
p=vendor/'alacritty_terminal/src/term/cell.rs'
replace(p,'pub struct Flags: u16','pub struct Flags: u32')
replace(p,'        const ALL_UNDERLINES','        const BLINK = 1 << 15;\n        const OVERLINE = 1 << 16;\n        const ALL_UNDERLINES')
p=vendor/'alacritty_terminal/src/term/mod.rs'
replace(p,'        const NONE                    = 0;','        const REVERSE_WRAP = 1 << 23;\n        const NONE                    = 0;')
replace(p,'    compatibility_width: Option<fn(char) -> Option<usize>>,','    compatibility_width: Option<fn(char) -> Option<usize>>,\n    compatibility_extensions: bool,')
replace(p,'            compatibility_width: None,','            compatibility_width: None,\n            compatibility_extensions: false,')
replace(p,'    pub fn set_compatibility_width(', '    pub fn set_compatibility_extensions(&mut self, enabled: bool) { self.compatibility_extensions = enabled; }\n    pub fn set_compatibility_width(')
replace(p,'    fn set_private_mode(&mut self, mode: PrivateMode) {','''    fn set_private_mode(&mut self, mode: PrivateMode) {
        if self.compatibility_extensions && matches!(mode, PrivateMode::Unknown(45)) { self.mode.insert(TermMode::REVERSE_WRAP); return; }
''')
replace(p,'    fn unset_private_mode(&mut self, mode: PrivateMode) {','''    fn unset_private_mode(&mut self, mode: PrivateMode) {
        if self.compatibility_extensions && matches!(mode, PrivateMode::Unknown(45)) { self.mode.remove(TermMode::REVERSE_WRAP); return; }
''')
replace(p,'    fn terminal_attribute(&mut self, attr: Attr) {','''    fn xterm_sgr(&mut self, params: &[u16]) -> bool {
        if !self.compatibility_extensions { return false; }
        let Some(&value) = params.first() else { return false; };
        match value {
            0 => self.terminal_attribute(Attr::Reset),
            5 => self.grid.cursor.template.flags.insert(Flags::BLINK),
            21 => self.terminal_attribute(Attr::DoubleUnderline),
            25 => self.grid.cursor.template.flags.remove(Flags::BLINK),
            53 => self.grid.cursor.template.flags.insert(Flags::OVERLINE),
            55 => self.grid.cursor.template.flags.remove(Flags::OVERLINE),
            _ => return false,
        }
        true
    }
    fn xterm_soft_reset(&mut self) {
        if !self.compatibility_extensions { return; }
        self.scroll_region = Line(0)..Line(self.screen_lines() as i32);
        self.grid.cursor.template = Cell::default();
        self.grid.cursor.charsets = Default::default();
        self.grid.saved_cursor = Default::default();
        self.active_charset = Default::default();
        self.cursor_style = None;
        self.mode.remove(TermMode::APP_CURSOR | TermMode::APP_KEYPAD | TermMode::BRACKETED_PASTE | TermMode::ORIGIN | TermMode::INSERT | TermMode::FOCUS_IN_OUT | TermMode::REVERSE_WRAP);
        self.mode.insert(TermMode::SHOW_CURSOR | TermMode::LINE_WRAP);
        self.mark_fully_damaged();
    }
    fn terminal_attribute(&mut self, attr: Attr) {''')
replace(p,'            Attr::Foreground(color) => cursor.template.fg = color,','''            Attr::BlinkSlow if self.compatibility_extensions => cursor.template.flags.insert(Flags::BLINK),
            Attr::CancelBlink if self.compatibility_extensions => cursor.template.flags.remove(Flags::BLINK),
            Attr::Foreground(color) => cursor.template.fg = color,''')
replace(p,'        self.grid.cursor = self.grid.saved_cursor.clone();','''        let current_extra = self.grid.cursor.template.extra.clone();
        self.grid.cursor = self.grid.saved_cursor.clone();
        if self.compatibility_extensions { self.grid.cursor.template.extra = current_extra; self.grid.cursor.input_needs_wrap = false; }''')
replace(p,'        trace!("Backspace");','''        trace!("Backspace");
        if self.compatibility_extensions && self.mode.contains(TermMode::REVERSE_WRAP) {
            let point = self.grid.cursor.point;
            if self.grid.cursor.input_needs_wrap {
                self.grid.cursor.input_needs_wrap = false;
            } else if point.column > Column(0) {
                self.grid.cursor.point.column -= 1;
            } else if point.line > self.scroll_region.start && point.line < self.scroll_region.end
                && self.grid[Line(point.line.0 - 1)][self.last_column()].flags.contains(Flags::WRAPLINE) {
                let last = self.last_column();
                self.grid[Line(point.line.0 - 1)][last].flags.remove(Flags::WRAPLINE);
                self.grid.cursor.point.line -= 1;
                self.grid.cursor.point.column = last;
                if self.grid[self.grid.cursor.point].flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    self.grid.cursor.point.column -= 1;
                }
            }
            self.mark_fully_damaged();
            return;
        }''')
p=vendor/'terminal/src/lib.rs'
replace(p,'        term.set_compatibility_width(match config.width {','        term.set_compatibility_extensions(true);\n        term.set_compatibility_width(match config.width {')
p=vendor/'terminal/src/view.rs'
replace(p,'    pub bold: bool,','    pub blink: bool,\n    pub overline: bool,\n    pub bold: bool,')
replace(p,'    pub native_flags: u16,','    pub native_flags: u32,')
replace(p,'            bold: c.flags.contains(Flags::BOLD),','            blink: c.flags.contains(Flags::BLINK),\n            overline: c.flags.contains(Flags::OVERLINE),\n            bold: c.flags.contains(Flags::BOLD),')
replace(p,'            underline: c.flags.intersects(Flags::ALL_UNDERLINES),','            underline: c.flags.intersects(Flags::ALL_UNDERLINES) || c.hyperlink().is_some(),')
if harness:
    p=w/'probe/src/main.rs'
    if 'a.underline,false,a.inverse,a.hidden,a.strikethrough,false' in p.read_text():
        replace(p,'a.underline,false,a.inverse,a.hidden,a.strikethrough,false','a.underline,a.blink,a.inverse,a.hidden,a.strikethrough,a.overline')
    (w/'prototype-sources.json').write_text(json.dumps({str(p.relative_to(vendor)):hashlib.sha256(p.read_bytes()).hexdigest() for p in vendor.rglob('*') if p.is_file()},indent=2)+'\n')
