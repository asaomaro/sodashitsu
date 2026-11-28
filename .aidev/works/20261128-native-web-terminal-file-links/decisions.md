# 決定記録

## D1：親T13.01の残りを次の利用単位としてfull/autonomousで進める

- 背景: 利用者は全移行タスクをaidevで自律継続し、各task local commit、最後までpushしない方針を指定している。先行のlocal/SSH複数ファイル転送は8a4f29d2で着地した。
- 決定: 出力パス/OSC8fileから実体を開く・取得し、同一マシンの確認可能な元パスを使う一連操作を一つのfull workにする。共有server/SSH/Vue/OS起動/有界取得のためlightにしない。同じfeature branchとローカル履歴を維持する。
- 理由・代替案: APIや層ごとに別workへ細分しない。親の明示未完項目と現物のsafeLink(HTTP/Sのみ)を照合し、既受入のコピーを再実装しない。
- 影響: dependenciesは先行work。requirements/research/design等の上流はSol medium、実装/テスト/独立code reviewはTerra medium。rootが原典照合・承認・state/metrics・commitを所有する。charterは存在せず、利用者判断を要する新しい製品方針の変更はない。

## D2：原典で裏づけのない利用制限を要件に持ち込まない

- 背景: 上流準備メモにはnative入口での同一実体立証必須、一般Web一律download、管理パス一律拒否などの未照合案があった。rootは固定TSのFileTransfer/FileAccess/FileOpenerと案内を直接読んだ。
- 決定: auto/local/remoteと通常Webでのlocal opener、local dir open、SSH常時remoteを参照する。元パスはURI・実在・種類/サイズの対応により判断し、不成立は内容があれば既存コピー、URIだけなら拒否を案内する。
- 理由・代替案: 端末文字列は候補であり権限ではないが、通常認証と現在の対象・OSユーザーの権限を別途確認する。原典未照合案を新規の証明基盤や不要な利用制限の根拠にしない。
- 影響: researchで現行Rustのgrant/cwd/FDstream/accepted effectを照合し、具体的な安全境界と上限・原典との差をdesignで確定する。旧Nodeの形式や遷移癖を再現しない。


## D3：URIだけのローカルディレクトリも元パス利用の受入に含める

- 背景: requirements独立第1回は対象とAC4の不一致を1件指摘。rootが直接読んだ固定TS FileTransfer.localPathsは、内容Fileがない場合も確認済みdirのパスを返す。
- 決定: 同一マシンの実在file/dirのURI全件対応をAC4の成功条件に含め、内容付きでは通常fileの件数・順序・種類・size照合を必要とする。内容を持たないURIの確認失敗は未確認pathを貼らない。
- 理由・代替案: 元パスを渡すこととフォルダ内容を送ることを混同せず、原典の一連操作を適切な利用単位で扱う。
- 影響: 第2回の文書独立点検で再確認する。rootは受付前の取消/失効と受付済み効果の要件も相互参照し、AC3とAC-I4の順序を明示した。


## D4：重複するドロップ条件をAC4へ一元化してresearchへ進む

- 背景: requirements第2回の独立点検は、AC4の修正に対してスコープの旧重複条件が追随しない不整合を1件指摘した。
- 決定: スコープをAC4参照へ最小修正し、2巡の上限で再点検を増やさずrequirementsを承認する。条件自体はD3と同じで新しい製品判断を増やさない。
- 理由・代替案: 一元化したACをdesign/tasks/testの入力にし、同じ条件を複数箇所で更新する手戻りを避ける。
- 影響: 原典/現在Rust/HTTP download/OS opener/キーボードUIに未確定があり、researchを自動実施する。第2回が0件だったと記録せず、designと最後のfresh reviewにこの最小修正を引き継ぐ。
