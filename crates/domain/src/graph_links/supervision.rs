//! Local supervision groups and the bounded notice delivered to their target.
use super::{Endpoint, Error, Result, Rule, View, message::inline_name};
use std::collections::BTreeMap;
use uuid::Uuid;

const INTRO: &str = "あなたは Sodashitsu の監督役です。配下の一覧\n";
const COMMANDS: &str = "\n全構成と現在の実行の識別子は `sodactl graph show --json --url URL` で確認できます。\n状態は `sodactl agent get --workspace UUID --pane UUID --run UUID --url URL` で読み取れます。\nキー入力は `sodactl agent send-keys PANE KEY --url URL` を使います。管理操作には現在の `SODA_SESSION` が必要です。URL は認証済みの接続先を指定してください。機器の表示名から操作先は決まりません。";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Group {
    members: BTreeMap<Endpoint, Uuid>,
    paused: bool,
}

impl Group {
    /// The subordinate pane IDs and the configured supervision link for each.
    pub fn members(&self) -> &BTreeMap<Endpoint, Uuid> {
        &self.members
    }

    pub fn paused(&self) -> bool {
        self.paused
    }
}

impl View<'_> {
    pub fn supervision_groups(&self) -> BTreeMap<Endpoint, Group> {
        let mut groups = BTreeMap::new();
        for link in self
            .links
            .iter()
            .filter(|link| matches!(link.rule, Rule::Supervise {}))
        {
            let (from, to) = (link.from, link.to);
            let group = groups.entry(to).or_insert_with(|| Group {
                members: BTreeMap::new(),
                paused: true,
            });
            group.members.insert(from, link.id);
            group.paused &= self.paused || link.paused;
        }
        groups
    }
}

pub struct MemberSummary<'a> {
    pub pane: Uuid,
    pub label: &'a str,
    pub kind: Option<&'a str>,
    /// Relative location and, where known, machine identity; display only.
    pub context: &'a str,
}

pub fn notice(members: &[MemberSummary<'_>], budget: usize) -> Result<String> {
    if members.is_empty() {
        return Err(Error::Invalid);
    }
    let mut text = String::from(INTRO);
    let smallest = text.len() + omission(members.len()).len() + COMMANDS.len();
    if budget < smallest {
        return Err(Error::Limit);
    }
    for (index, member) in members.iter().enumerate() {
        let row = member.row();
        let later = members.len() - index - 1;
        let remaining_note = (later > 0).then(|| omission(later));
        let with_row = text.len() + row.len() + COMMANDS.len();
        if with_row + remaining_note.as_ref().map_or(0, String::len) > budget {
            text.push_str(&omission(later + 1));
            break;
        }
        text.push_str(&row);
    }
    text.push_str(COMMANDS);
    Ok(text)
}

fn omission(count: usize) -> String {
    format!("ほか {count} 件は一覧表示で確認できます。\n")
}

impl MemberSummary<'_> {
    fn row(&self) -> String {
        let pane = self.pane.to_string();
        let label = inline_name(self.label);
        let label = label.trim();
        let kind = self.kind.map(inline_name).unwrap_or_default();
        let kind = kind.trim();
        let label = if label.is_empty() { &pane[..8] } else { label };
        let kind = if kind.is_empty() {
            "エージェント未検出"
        } else {
            kind
        };
        let context = inline_name(self.context);
        format!("{label}（pane {pane}・{kind}・{}）\n", context.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_reuses_single_line_names_and_only_advertises_current_cli() {
        let pane = Uuid::from_u128(1);
        let another = Uuid::from_u128(2);
        let text = notice(
            &[
                MemberSummary {
                    pane,
                    label: "実装\x1b[31m\n\t担当\x1b[0m",
                    kind: Some("codex"),
                    context: "手元",
                },
                MemberSummary {
                    pane: another,
                    label: "\n\t",
                    kind: None,
                    context: "手元",
                },
            ],
            16 * 1024,
        )
        .unwrap();
        assert!(text.contains(&format!("実装 担当（pane {pane}・codex・手元）\n")));
        assert!(text.contains(&format!(
            "00000000（pane {another}・エージェント未検出・手元）\n"
        )));
        assert!(text.contains("sodactl graph show --json --url URL"));
        assert!(text.contains("sodactl agent get --workspace UUID --pane UUID --run UUID"));
        assert!(text.contains("sodactl agent send-keys PANE KEY --url URL"));
        assert!(!text.contains(['\x1b', '\r', '\t']));
    }

    #[test]
    fn machine_context_is_one_line_and_keeps_identity() {
        let pane = Uuid::from_u128(4);
        let machine = Uuid::from_u128(5);
        let context = format!("機器 bad\n\x1b[31mname {machine}");
        let text = notice(
            &[MemberSummary {
                pane,
                label: "worker",
                kind: None,
                context: &context,
            }],
            16384,
        )
        .unwrap();
        assert!(text.contains(&format!("機器 bad name {machine}")));
        assert!(!text.contains('\x1b'));
        assert!(text.contains("認証済みの接続先"));
    }

    #[test]
    fn notice_preserves_whole_utf8_rows_and_reserves_omissions_and_cli_in_the_budget() {
        let large = "舵".repeat(100);
        let rows = [
            MemberSummary {
                pane: Uuid::from_u128(1),
                label: "先頭",
                kind: Some("claude"),
                context: "手元",
            },
            MemberSummary {
                pane: Uuid::from_u128(2),
                label: &large,
                kind: None,
                context: "手元",
            },
        ];
        let budget = INTRO.len() + rows[0].row().len() + omission(1).len() + COMMANDS.len();
        let abbreviated = notice(&rows, budget).unwrap();
        assert_eq!(abbreviated.len(), budget);
        assert!(abbreviated.contains("先頭"));
        assert!(!abbreviated.contains('舵'));
        assert!(abbreviated.contains(&omission(1)));
        assert!(abbreviated.ends_with(COMMANDS));
        assert_eq!(notice(&rows, INTRO.len()), Err(Error::Limit));
    }
}
