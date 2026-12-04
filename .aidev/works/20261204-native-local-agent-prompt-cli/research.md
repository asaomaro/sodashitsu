# 調査: 通常担当への指示送信の結線

## 調査の問い
- Q1: 通常CLIの権限で既存のprotected本文入力を再利用できるか。
- Q2: 送信の結果と任意待機の意味を混同せず、共有入力にどこまで影響するか。

## 判明した事実
- F1: root一次照合[primary-notes P1–P6](primary-notes.md)。agent_send_keysはordinary socketの対象と物理agentを再確認するが、KeySequenceは本文ではない。PromptInputの既存所有者は本文/貼付/CRと結果を追跡する。
- F2: `panes/owner.rs::PromptAuthority/PromptVerification::finish/review_output` はprotected text、空composer、paste framing、CRを1秒遅らせた分割書込、手入力/停止・出力変化時の取消を同じ所有者で扱う。`panes/desktop_conversation.rs::State::desktop_prompt` が現在の実使用例。
- F3: `panes/work_binding.rs::BindingScope::notice_actor/publish_run` と `owner.rs::BindingRun::notice_actor` がownerの現在proofとRunSendGateを取得する。`owner/observation.rs::PinnedActor::current` が実foregroundとprocess imageを照合する。
- F4: `crates/pty/src/linux/mod.rs::PendingInput::expected_bytes` でframingも含む受領総byte数を取得可能。新しいPTY書込エンジンは不要。`owner.rs::PromptVerification::finish` はenqueue後のreceiptも既存PendingInputに所有させる。
- F5: `agent_monitor.rs` は状態未知を成功とせず初回instanceを固定するが、即時idleを成功とする通常waitなのでpromptwaitの活動条件をそのまま代用できない。typed Reply/時刻/selector等は再利用候補。

## 影響範囲
新しいtyped protocol requestとclient Method、server WS入口とordinary権限のHub/owner結線、CLI操作と限定試験。既存protected promptの共有ownerに触れるため、その分岐/権限/取消の関連回帰を実施する。保存・Vue・PTY本体・旧互換には変更を広げない。

## 実現性 / リスク
既存のLocal以外の権限を流用しなくても、新しいordinary権限をPromptAuthorityへ追加できる。実装は入力grantの寿命とlock順序、full/partial/unknownの結果相関を壊さないことが重要。実アカウント/モデルや全描画バリエーションは未検証で、fixtureで証明した範囲として記録する。

## 実装アンカー
- A1: `protocol::agent_keys::{Target,Reply,Outcome}` / `server/runtime/ws/agent_keys.rs::{Pending,start}` — native送信の型とordinary admission。新本文wireを追加する起点。
- A2: `server/runtime/panes/agent_keys.rs::Hub::agent_send_keys` / `work_binding.rs::BindingScope` — caller/run/物理actorを再確認する起点。
- A3: `server/runtime/panes/owner.rs::{PromptAuthority,PromptInput,PromptVerification::finish}` / `desktop_conversation.rs::State::desktop_prompt` — protected inputと結果の所有を再利用する起点。
- A4: `sodactl/src/{agent_keys,agent_monitor,graph_reads}.rs` — 初回対象解決・self防止・送信結果・有限観測。

## 実装時の注意
ordinary keysをtext用の巨大KeySequenceへ変換しない。machine/scheduled/desktopの権限を普通sessionへ開放しない。既存editable_composerのfilled判定は到達可能であり、誤った初期指摘を製品修正として扱わない。新機能全guardの変異を義務化しない。

## designへの申し送り
新Local権限を既存PromptInputへ結線する案を具体化する。全書込ACK後に活動を新たに観測した場合だけ状態到達を判断し、未観測を成功と推測しない。送信不明/部分後は自動再送しない。実装と既存共有部の限定検証を一task、正式fixture/文書を一taskとすることを優先する。
