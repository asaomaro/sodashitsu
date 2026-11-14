#!/usr/bin/env python3
"""Generate only the frozen Node Unicode table, without running Node in Rust."""
import json
from pathlib import Path
fixture = json.loads(Path('fixtures/extensions/config-approval.json').read_text())
assert fixture['runtime']['unicode'] == '17.0'
ranges = fixture['forbiddenRanges']
assert len(ranges) == 746
assert all(0 <= a <= b <= 0x10ffff for a,b in ranges)
assert all(ranges[i-1][1] < ranges[i][0] for i in range(1,len(ranges)))
text = '''//! Generated from the original hasForbiddenChars (Node Unicode 17.0).
//! Regenerate with the work's generate-unicode.py; do not use a different
//! Unicode version silently. The source hashes live in config-approval.json.
const FORBIDDEN: &[(u32, u32)] = &[
'''
text += ''.join(f'    (0x{a:x}, 0x{b:x}),\n' for a,b in ranges)
text += '''];
pub fn has_forbidden_units(units: &[u16]) -> bool {
    char::decode_utf16(units.iter().copied()).any(|decoded| match decoded {
        Err(_) => true,
        Ok(ch) => {
            let cp = u32::from(ch);
            let index = FORBIDDEN.partition_point(|&(start, _)| start <= cp);
            index > 0 && cp <= FORBIDDEN[index - 1].1
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_codepoint_matches_the_frozen_oracle() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../../fixtures/extensions/config-approval.json")).unwrap();
        assert_eq!(fixture["runtime"]["unicode"], "17.0");
        let ranges: Vec<(u32,u32)> = fixture["forbiddenRanges"].as_array().unwrap().iter().map(|r| (r[0].as_u64().unwrap() as u32,r[1].as_u64().unwrap() as u32)).collect();
        let mut index = 0;
        for cp in 0..=0x10ffff {
            while index < ranges.len() && ranges[index].1 < cp {index += 1;}
            let expected = index < ranges.len() && ranges[index].0 <= cp;
            let mut buffer=[0u16;2];
            let units=if let Some(ch)=char::from_u32(cp) {ch.encode_utf16(&mut buffer)} else {buffer[0]=cp as u16;&mut buffer[..1]};
            assert_eq!(has_forbidden_units(units),expected,"U+{cp:04X}");
        }
        assert!(!has_forbidden_units(&[]));
        assert!(!has_forbidden_units(&[32]));
        assert!(has_forbidden_units(&[0x200b]));
    }
}
'''
Path('crates/extension-host/src/config/unicode.rs').write_text(text)
