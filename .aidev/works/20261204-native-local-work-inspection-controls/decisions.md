# 決定記録

## D1: 明示された全移行の継続指示から通常の参照入口を進める

前workの監査で、T9.04.workspaceの具体的な残りが規約・スキル候補/本体/付属資料の通常CLI/TUI参照と確認できた。全移行を自律続行するユーザー方針とRust AGENTSに従い、同じ利用単位でfull/autonomousを起こす。実アカウント、遠隔、OS間の追加方針はこのworkに混ぜない。チャーターは存在しない。

## D2: 要件の入口ごとの意味を先に分け、調査を挟む

CLIの別コマンド列/応答相関とTUIの画面遷移/ACK/読取取消を区別した。requirements doccheck R1 should2は修正、R2追加nit1もAC4へ最小追記した。上限に従いR3を追加せずcross/fresh finalへ渡す。現在のHTTP契約と共有型、候補の所有/PJ ABA/遅い返信適用、通常入力の一次照合が必要なのでresearchを挟み、既存実装の再利用方法をdesign前に固める。

## D3: 既存APIで参照とクライアント採用を分ける

既存core/通常HTTPの探索・所有・期限をそのまま使い、CLI/TUIは公開DTOに依存する。TUIは元の実management接続で取得する前後のglobal Source stampと実Document/PJ・run・画面の照合を一つのread jobに束縛する。問い合わせ中の無関係なdomain変更でも保守的に取消すことを案内し、アイドルをまたぐcatalogueの監視にしない。一時state_read WS自体はSourceを進めないことをrootが実配布で3回確認した。追加のserver check APIやFS scanner、mutable workの保存/下書き管理を作らず、read-only UIは1catalogue/1本文/1readだけを持つ。heartbeatで本文を再描画・複製しない。

## D4: 設計承認と任意architectureの判定

Design doccheck R1 should3を記録してから最小修正し、R2は0件。11AC全てに入力の出所と実現方法が対応する。既存server/coreの責務とDTOを変更せず、既存CLI dispatchとTUI overlay/job/復帰の構造内で参照操作を追加する。新しい依存方向・共有部品抽出・永続データモデルはなく、状態と相関の詳細もdesignで確定したため、独立architecture工程は挟まず3利用単位taskへ進む。一般的なファイル数で再分割しない。

## D5: 利用単位の3タスクを承認して番号順に実装する

3task・11/11AC被覆、tasks doccheck R1 should2の最小修正後R2は0件。CLI/TUIは既存APIを使い独立に実装できるが、rootの検証中にsourceが動かないよう番号順に編集担当を止めて実行する。T1/T2を個別点検、T3の試験/手順はcrossとfresh finalにまとめる。小さいsubworkへ分割しない。

## D6: T2内の編集範囲を分担して結果採用と表示を整える

T2は一つの利用単位のまま、Terraが新規参照画面module、rootが既存Signals/dispatch/入力と復帰の結線を担当した。編集範囲は重ねず、全著者STOP後にrootが実行する。セルフレビューで二重stamp判定を最終採用へ集約し、現intentの拒否を有限Errorにする一方、旧intentはUIを変えない。Error中の所有交代も一度退役して明示更新で現ownerを取り直す。部分結果を固定footerへ、ID/フラグ/出所を行先頭へ移し、選択行の横scrollを使う。work_unsupportedも旧catalogue退役対象として確認する。追加work/taskへの分割や新しいserver責務はない。

## D7: T3の実装と工程ごとの受入を区別する

T3のcheckboxは正式smoke入口・固定pairの結合fixture・利用者手順/USAGEを揃え、初回結合を検証した段階で更新する。コミット済み別worktree正式smokeはtest工程、fresh finalはreview工程、strictとmain統合はdeliver工程で消化し、それまでAC6/全体進捗を受入済みにしない。新しいサブtaskは作らない。T3セルフレビューでPJ交換後もHOME由来example候補は残るのでNo matchesを期待せず実Listを確認する試験へ、UTF8末尾を復帰後に送る独立ケースも追加した。

## D8: 履歴を維持して着地し、main統合後に段階を加算する

T1/T2/T3はそれぞれ8a412f23/676c7a34/e820bb9fでlocal commit・GitHub push済み。実装を本workで一度だけ計数するため規模は分岐点main5ccaff04から全task累積（工程成果物除外）で24 files/3059 insertions/16 deletionsとした。Fresh final R1は0件、正式外部smokeも通過。明示user/Rust AGENTSに従いPRは作らずstrict後にno-ffでmainへmerge/pushする。workspace段階はその記録が成立した後にmetadata follow-upでacceptedへ更新し、他段階/基準定義を変えない。
