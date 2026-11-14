"""Research-only owned copy: test narrow API hooks, not a shipping fork."""
from pathlib import Path
import shutil, hashlib, json, sys
w=Path(__file__).resolve().parent
upstream=Path('/home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/alacritty_terminal-0.26.0')
def patch_term(original):
    s=original
    s=s.replace('    inactive_grid: Grid<Cell>,','    inactive_grid: Grid<Cell>,\n    compatibility_width: Option<fn(char) -> Option<usize>>,',1)
    s=s.replace('        Term {\n            inactive_grid,','        Term {\n            compatibility_width: None,\n            inactive_grid,',1)
    s=s.replace('        let width = match c.width() {','        let width = match self.compatibility_width.map_or_else(|| c.width(), |width| width(c)) {',1)
    s=s.replace('''    /// Resize terminal to new dimensions.
    pub fn resize<S: Dimensions>(&mut self, size: S) {''','''    pub fn set_compatibility_width(&mut self, width: fn(char) -> Option<usize>) { self.compatibility_width = Some(width); }
    pub fn inactive_grid(&self) -> &Grid<Cell> { &self.inactive_grid }
    /// Resize terminal to new dimensions.
    pub fn resize<S: Dimensions>(&mut self, size: S) { self.resize_with_reflow(size, true); }
    pub fn resize_with_reflow<S: Dimensions>(&mut self, size: S, reflow: bool) {''',1)
    s=s.replace('    pub fn resize_with_reflow<S: Dimensions>(&mut self, size: S, reflow: bool) {\n        let old_cols', '    pub fn resize_with_reflow<S: Dimensions>(&mut self, size: S, reflow: bool) {\n        let compatibility_cursor_x = self.grid.cursor.point.column.0 + usize::from(self.grid.cursor.input_needs_wrap);\n        let compatibility_inactive_x = self.inactive_grid.cursor.point.column.0 + usize::from(self.inactive_grid.cursor.input_needs_wrap);\n        let old_cols', 1)
    s=s.replace('self.grid.resize(!is_alt, num_lines, num_cols);','self.grid.resize(!is_alt && reflow, num_lines, num_cols);',1).replace('self.inactive_grid.resize(is_alt, num_lines, num_cols);','self.inactive_grid.resize(is_alt && reflow, num_lines, num_cols);',1)
    s=s.replace('        self.inactive_grid.resize(is_alt && reflow, num_lines, num_cols);', '        self.inactive_grid.resize(is_alt && reflow, num_lines, num_cols);\n        if !reflow {\n            self.grid.cursor.point.column = Column(compatibility_cursor_x.min(num_cols - 1));\n            self.grid.cursor.input_needs_wrap = false;\n            self.inactive_grid.cursor.point.column = Column(compatibility_inactive_x.min(num_cols - 1));\n            self.inactive_grid.cursor.input_needs_wrap = false;\n        }',1)
    assert s != original
    return s
def main():
    owned=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else w/'probe/vendor/alacritty_terminal'
    reference=Path('/workspaces/sodashitsu-main-live-assistant-agents')
    if owned.is_relative_to(upstream) or owned.is_relative_to(reference):
        raise SystemExit('protected source destination')
    if owned.exists():
        raise SystemExit('owned prototype already exists; do not overwrite')
    owned.mkdir(parents=True)
    shutil.copytree(upstream/'src',owned/'src')
    for f in upstream.iterdir():
        if f.is_file() and (f.name in ['Cargo.toml','Cargo.toml.orig','README.md'] or f.name.startswith('LICENSE')):
            shutil.copyfile(f,owned/f.name)
    original=(upstream/'src/term/mod.rs').read_text()
    body=patch_term(original)
    (owned/'src/term/mod.rs').write_text(body)
    if len(sys.argv)==1:
        (w/'evidence/kernel-probe-source.json').write_text(json.dumps({'upstream':str(upstream),'owned':str(owned),'note':'Research-only prototype: opt-in width/inactive-read/non-reflow cursor hooks. Default native behavior unchanged. No production workspace changes.','original_term_sha256':hashlib.sha256(original.encode()).hexdigest(),'prototype_term_sha256':hashlib.sha256(body.encode()).hexdigest()},indent=2)+'\n')
if __name__=='__main__': main()
