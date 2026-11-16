# 要件: 現在パッケージの導入管理と実行前の整合性確認

## 背景 / 課題
native親T7でRust/Node SDK、現在manifest/containerとpack/inspectが完了した（package-format着地59f20d2）。配布物を実行先へ安全に導入し、無効の登録として管理する機能はまだない。利用者はRust backend/通常JS拡張はNode/Rust拡張対応、新規利用向けで旧形式/初回引継ぎ不要、aidevで全task自律継続・各task local commit・最後に履歴をそのままpushを承認済み。charter.mdは存在しない。本workは親T7のcurrent install/list/enable/disable/removeと起動前検証に対応する。

## 目的 / ゴール
利用者が現在の配布物をuserまたはproject範囲へ導入し、内容・対象環境・整合性を確認したうえで明示的に実行を認められる状態にする。台帳と登録が食い違ったり、改変・不完全な導入物や別scopeのコードが再起動/有効化で動いたりせず、失敗・取消・結果不明でも実IOと後処理の所有を失わない。

## ユーザーストーリー
- US1: 利用者として、Rust/Nodeの現在配布物を明示scopeへ導入し、無効のまま内容を一覧で確認したい。導入だけでコードが動かず、自分で判断してから有効化するため。（AC1, AC2, AC3）
- US2: 利用者として、有効/無効と登録削除を操作したい。制作データや無関係な登録を壊さず、停止や更新の結果を追えるため。（AC3, AC4, AC5）
- US3: 保守者として、導入コードの整合性・scope/現在承認を実起動経路でも確認したい。手動再起動や設定再読込で安全な検証が迂回されないため。（AC5, AC6, AC7）
- US4: 作者/利用者として、失敗・中断・競合の結果と制限を知りたい。不明な処理を再送したり、登録済みかもしれないコードを消したりせず復旧判断を行うため。（AC4, AC7, AC8）

## スコープ
### 対象
- 現在`.sodaplugin`のlocal install/list/enable/disable/remove。user state-dirとproject-dirを明示し、同時指定/混同を拒否する。
- Rust/nativeとNodeの必要ファイルの配置・実行bit・対象環境、導入metadata/台帳と現在登録の整合した反映。導入は無効、プロジェクト承認は別の現在の実画面操作。
- 現在管理中の導入物への更新/再導入・無関係/手動変更の登録との競合、削除時のコード・制作データ保持と通常server再起動後の管理。
- 有効化および実起動（通常開始/再起動/設定再読込を含む）での整合性/対象/scope確認。無効化・停止が破損導入物でも利用者の意図として扱えること。
- CLIのJSON/終了コード・有限な受付/IO/metadata・取消/期限/commit/後処理、最小限必要な現行DTO/APIの更新、実Node/Rust/server/現在grantでの結合検証、恒久smokeと手順。
### 対象外
- 業務service routing、残るworkspace/agent/remote/CLI-TUI/desktop/media・全体Vue/OS/正式性能の完成。親T7以降に未完了として残す。
- 旧plugins.json/manifest/bundle/Node保存形式のreaderや救済・初回引継ぎ/自動コンバーター。本体に互換分岐を含めない。
- registry/network取得・npm/依存の自動導入・任意install/build hook、作者署名/OS sandbox、拡張へ管理資格情報/画面grantの付与。
- 全fileを常時hashするbackground監視、起動後の外部改変の封じ込め。検査時点の整合性とOSの隔離を混同しない。
- 他OS実機/正式PSS/CPU/latency受入。本workでは検証できた範囲だけを報告する。

## 機能要件
- 配布物の形式/hash/過不足/パスと対象環境を検証してから配置・現在登録へ進む。symlink/特殊ファイル/競合/不正metadataを拒否し、ユーザーが指定していないpathや既存導入物を上書きしない。
- installはmetadata/登録/配置の対応を保ち、コード/hookを実行せず無効にする。必要なNode runtimeは通常の現在起動方針を使い、nativeは宣言された対象環境を確認する。配布物の検証値は作者認証や実行許可とは呼ばない。
- listは欠落/無効/破損/未検証を区別できるmetadataを返す。read-only一覧だけで新しいstate/projectディレクトリや登録を作ったり、コードを起動したりしない。毎回の一覧で全payloadの無条件走査を要求しない。
- enableは現在導入物の整合性を確認して登録を有効へ更新し、projectの承認を自動付与しない。disableはコードが壊れていても明示された無効化を妨げず、removeは自分が管理する登録だけを外し、コード/制作データを自動削除しない。
- 同idの無関係/手動変更の登録を上書きしない。別の編集者やserver/UIによる現在登録更新との競合を検知し、無関係なEntry/順/権限を保持する。更新で新しいコードを導入した場合は再び無効で、projectは現在digestに対する再承認が必要。
- 実ホストのstart/restart/enable/reloadで検証が迂回されず、現在user/project/root/承認と実runの権限を維持する。未提供の検証を固定trueのadapterで代用しない。通常の未管理登録を旧形式と呼んだり、変換したりしない。
- 取消/期限/通信・出力損失でもaccepted IO/公開済み・結果不明の登録/後処理を追跡する。配置済みでも未登録の残りと公開された登録を区別し、登録が不明なコードをcleanupで消さない。自動再送をしない。

## 非機能要件 / 制約
full/autonomous aidev、root実装/一次照合、独立contextはdoccheck/重要task/cross/fresh final。taskごとのlocal commit/途中push・PR無し。元repo/固定参照/稼働server/PTY/実state・実資格情報不変更、private fixture/state/HOME/portだけを使う。current形式だけを扱い、NodeはJS拡張に維持する。保存のowner・bounded worker・target identity/leaseを再利用し、数十fileを超えそうなら要件/調査後に低結合sliceへ分割する。encoded budgetとheap/PSS、通常の保存/更新と旧版移行を混同しない。

## 完了条件（受け入れ基準）
- [ ] AC1: 現在Rust/nativeとNodeの実配布物を明示user/project範囲へ導入でき、宣言file/bit/対象/metadataと現在登録が対応し、導入時は無効でコード/hookを実行しない。
- [ ] AC2: 一覧/読取は空/導入済/無効/破損/未検証を区別する有限metadataを返し、readだけでstate/登録/コード実行を生まない。
- [ ] AC3: 有効化/無効化/登録削除と新コードの更新が機能し、既定無効/コード・制作データ保持/project別途承認を守る。破損による停止不能を避ける。
- [ ] AC4: 同idの無関係/手動編集や同時編集・file/target/metadata競合、IO失敗/取消/期限/commit/cleanupでデータを失わず、配置/登録/不明/未回収を実状態とJSON/終了コードで区別できる。
- [ ] AC5: 実ホストの開始/再起動/有効化/再読込で改変/欠落/不完全・対象不一致・別rootの導入物を実行せず、現在の権限/承認・失効とscopeを維持する。管理操作の資格情報や偽の画面grantを拡張へ渡さない。
- [ ] AC6: 現在の通常登録/SDK/user-project管理と正常なserver再起動、必要なDTO/UI表示を壊さず、旧形式reader/初回handoff/compat adapterを追加しない。
- [ ] AC7: strict/static/scoped純粋/実IO/実CLI・Rust/Node実server/必要な画面・committed外部smoke、重要task/cross/fresh finalと修正負対照を通し、未検証OS/性能等を明記する。
- [ ] AC8: 導入/確認/有効化/停止/削除/更新・競合と不明時の手順を揃え、台帳/親進捗へ証拠を反映し、残るservice routing等へ止まらず継続する。

## 未確定事項 / 確認したいこと
台帳と現在登録の単一の真実、段階的file配置とpublic登録のcommit/cleanup、低コストmetadata読取と実起動前検証の接点、依存cycleを生まないhost/package接続をrootがresearchで確認する。既承認方針内の選択は自律で行い、実装方式は調査後に決める。GUIを増設するのではなく、既存現在管理の境界と表示を維持するために必要な接点だけを扱う。
