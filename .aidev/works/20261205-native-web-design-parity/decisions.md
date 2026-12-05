# 判断記録

- D1 (2026-12-05): 利用者の追加指示により、再構成Vueを必ず維持するという前提は撤回。既存Vueと依存制御の解析を先行し、既存が優れる領域は既存実装を採用する。単なるCSS差替えでは完了としない。
- D2: full/autonomous。既存全画面/入力/接続制御に関わるためlightではない。UIの実装開始は比較に基づく採否が出てから。必要な候補判断のみ利用者へ提示する。
- D3: 旧workspace-organizationのT1は01c7aea5として保持。T2の未コミットCLI/TUI/Webは編集停止・現状保持し、独自WorkspaceOrganization画面をそのまま完成させない。後続の解析で既存sidebar/menuとの接続へ再割当する。未完了を完了へ書き換えない。
- D4: 外観の基準と機能解析の初期固定sourceは /workspaces/sodashitsu-main-live-assistant-agents HEAD176b20258b2082fa92b70abebc07e08e3023caef。参照元はread-only。利用者の稼働版HEADとの差は別途確認して記録する。

- D5: 20利用単位のsource/control比較を docs/migration/frontend-audit.md に集約。shellだけのCSS差替えを退け、既存Vueの画面/制御を採用する。nativeの結果分類/run/所有/期限等は接続境界で保持する。採用予定の旧Vueが旧state/旧共有tab移行等を含む場合、それらは除去し現役機能だけを再利用する。
- D6: 稼働TS作業フォルダのHEAD27d6075は10/18で固定source176b2025(11/13)の祖先。現役基準を古いHEADへ戻さず、固定sourceを継続。未コミットsourceは対象にしない。

- D7: sourceのConnectionPort.login成功後connectを呼ぶ順と、native Client.login内でstartする順が違う。接続を二重起動しないよう、通常認証処理の分離など最小の接続修正をT2で行う。接続済み扱いの架空権限やconstant no-opで迂回しない。

- D8: T7の正式な全ケース/画像比較はtest工程で一度実施する。T7 codingは配布候補・整理・fixture/手順準備であり、正式PASS前に全ACを受入へしない。T1の候補は選定/理由/未決定状態まで確定し、本採用は回答を待つ。

- D9: nativeのpane起動はruntime/panes/owner.rs::prepare_startでLiveConfig::defaultを使用。scrollbackの取得元はterminal::LiveConfigで、PTY queueのLimitsではない。browser-contextはその実構成値とversion/OS/取得可能なhostnameだけを通常cookieで提供し、サイズ権限を作らない。

- D10: T2の中間候補は通常productionを切替えず、隔離loopback HTTP配信/proxyで既存Vueから実native認証/API/WS/PTYを検証する。Rust埋込配布からの正式全経路・画素比較はD8どおりT7/testへ集約し、各taskごとにserverを再コンパイルしない。T2の限定PASSを正式配布や全機能同等性と混同しない。
- D11: T2独立点検R2で非選択paneの再表示時resize欠落を検出。2round上限は増やさず、修正と限定回帰を行い、未再点検部分を明記してfresh finalで判定する。

- D12: T3の作成時cwd/shellはstartupとliveの所有がサーバにあるため、policy-based terminal-launch current APIを単一作成intentとして追加する。明示cwd/shellの既存APIは現役利用なので維持。backend新3moduleと登録部、graph_worktreesのpanes内可視性拡張を対象へ追加する。原典解析で欠落が判明したためであり、別UIや旧wireの互換処理は追加しない。frontendを途中READYで固定後、backendへ直列に移る。

- D13: 共有設定の内部表現は、Field enumの閉じたキー集合と項目別の型/複合構造/上限検証を持つopaque Valuesを採用する。Deserialize時に検証し、未検証の内部mapは公開しない。未知key/valueを保存する旧SharedPrefs passthroughではない。型ごとの大量のRustフィールド宣言を再実装するより、既存Vueの複合設定との境界を小さく維持できるため。原典比較で不足したassistantの2テーマを補い、ACTIONS/NAVIGATE全IDの一致、CSS20項目・rowtokens・commandID・tabbar型をrootが確認した。

- D14 (利用者追補): 「再発明したvueで、既存のvue側に不具合が解消出来ているものがあれば取り込んで」に従い、F5/AC8と利用単位のT8を現在workへ追加する。元画面採用を続け、実証できる改善を逆移植する一つのまとまりとし、欠陥ごとにworkを増やさない。T8はT1から独立着手、対象をT3のadapter/settingsファイルと分離。T7着地にはT8も必要。移行全体の67行・重み・受入率は変更しない。

- D15: 既存ConfirmDialogへcurrent管理APIのinspect結果と一回限りwitnessを保持し、確認時のlayout/run/接続・対象を照合する。Vueのreactive storeを通る能力値はUI境界でmarkRawにする。観測していないreturn historyはnoneとしてdomain通常fallbackを使い、架空のproofを作らない。選択していたpaneが消えた時だけ既存repairViewへnative focusを渡す。関連worktree一括close/非表示対象は未接続として明示拒否しT3完了とはしない。元画面の見た目を維持し、閉鎖の影響は同じ確認ダイアログ内に表示する。
