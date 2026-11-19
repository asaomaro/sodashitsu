# 調査 — 別マシン起動依頼の専用通信契約

- Node版 docs/plugin-agents.md と packages/server/src/work/WorkAgentRequests.ts の claim、validate が、Aに明示承認を求め、Bに現在の依頼と作業先を置く分担を示す。AはBで受理した依頼ID・作業先・種類を確認して受け取る。
- Rustの crates/machines/src/control.rs はOpenSSH上のブリッジ制御で Http、Ws、Summary のチャネルを区別する。受け口と能力広告は crates/server/src/runtime/bridge/link.rs と service.rs にある。本作業で追加する契約には、Bの実際の処理が完成したときに広告する能力名を定める。
- crates/tasks/src/extension_operator.rs は、対象の完全UUID、相対ファイル名、拡張、現行依頼の公開Summaryと最大4件のページを定める。運ぶ表示項目とID相関にこの契約を使う。
- crates/protocol/src/pane_invocation.rs は32バイトの能力値を厳密な小文字のhex64文字として表現できる。今回の引受値は別の用途の型で保持し、既存ペインや現行のローカル依頼の資格へ渡せないようにする。
- crates/tasks/src/codec.rs はJSONの重複、深さ、ノード、必須のキーとバイト数を確認できる。指示の上限は既存のタスクで64KiB。制御文字の最大JSONエスケープ6倍と包絡分を見込んで、専用引受応答の上限を定める。一般の一覧は現在の64KiBの範囲を使う。

Aの通常登録と接続、Bの物理Actor、依頼元の資格とスナップショットの所有、専用チャネルを実際に使う入口はいずれもサーバー側の次工程で扱う。今回の試験では、現行の厳密入力、既存ブリッジ制御での種別、確定した表示データと秘密の境界を検証する。
