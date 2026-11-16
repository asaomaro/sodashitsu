# 決定記録

## D1: package-formatの着地後も現在の導入管理を継続する
- 背景: 59f20d2で作成/検査sliceがlocal deliverしたが親T7は未完了。ユーザーは確認が必要な場合以外の自律継続とtask local commitを繰り返し承認している。
- 決定: full/autonomousでcurrent install/list/enable/disable/remove・起動前整合性の要件から進める。researchで単一の真実/FS所有/host接点と規模を確認し、大きければtasks前に独立sliceへ分ける。
- 理由/影響: 旧Nodeの台帳/初回引継ぎを実装する理由はない。元repo/固定参照/実環境不変更、途中push無し。配布物の署名やOS隔離、全payloadの常時監視は対象外で、残サービス/OS/性能は親へ残す。charter/backlog出自無し。

## D2: current登録を唯一の管理元とする
- 決定: Entryへoptionalな現在package参照を追加し、別plugins台帳は作らない。通常の未管理Entryは正規機能。保管headerは検証材料で、登録の権威ではない。
- 代替案: 別台帳と登録の二重更新は二つのcommit/復旧調停を要するため不採用。archiveだけの保管と毎起動再展開は起動IO/常駐コストを増やすため不採用。
- 決定: UUID別のprivate artifactを準備し、最終登録CASだけをpublic commitとする。準備後のファイルは失敗時にも保持し、JSONで配置状態を明記する。登録有無不明のcodeを自動削除しない。removeもcode/dataを保持する。
- 決定: package→hostの既存依存を保ち、serverにContext付き検証resolverを置く。既定resolverはmanagedを拒否する。通常登録は従来のcurrent実行経路を使う。
- 規模: 31–35製品file見込み。高結合なので親tasksで二つのsubtaskへ分割し、親で実server結合検証を行う。子1着地で停止しない。

## D3: 親T3は統合test/review/deliver工程で消化する
- 親codingは作らず、子の受入範囲を親実結合の受入に転用しない。tasks.md T3のチェックは実証と着地後に更新する。

## D4: 家族の結合受入後はlocal deliverしT7 servicesへ進む
- 背景: 両子review済み、親の実SDK/CLI/server/current grant2件・served Vue58・committed外部全21smokeとfresh final R1指摘0件が揃った。mainには本家族のfeature commitsが未着地で、事後記録モードではない。
- 決定: パッケージ導入管理sliceをlocal commitで着地し、次のnative拡張表示/service routingの要件・調査を開始する。T7全体は未完了。
- 理由/影響: remoteは未設定、tracker none・backlog出自なし。ユーザーの最後に履歴維持pushという既承認指示に従い、途中push/PRも追加確認も行わない。他OS/正式性能はT11であり本workの合格へ含めない。macro tasksとprogressへ実証参照を反映する。
