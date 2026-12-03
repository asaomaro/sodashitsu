# 構造設計: ペインの表示面を配置し、端末と併用する

## アーキテクチャ概要

表示の作成と認可は既存のRust経路を通す。Vueのペインで、購読した現在面とローカル設定を合成して配置を決める。本文を表示する対象は既存のDisplayClientへ渡し、端末はレイアウト計算から受け取る実領域でfitする。 [仕様](design.md) [調査の実装アンカー](research.md#影響範囲と実装アンカー)

```mermaid
flowchart LR
  A[実ペインのCLI・通常拡張] --> B[共有Set検査とModel]
  B --> C[Brokerの現在面・発行順・認可]
  C -->|現行metadata| D[DisplayClient]
  D --> E[PaneViewの通常面の選別]
  D --> P[AppPrimary・AppViewHostの既存経路]
  E --> F[ペインの配置コントローラー]
  S[Origin内の配置設定] <--> F
  U[メニュー・トレイ・タブ・つまみ・浮動操作] --> F
  F --> G[純粋な割付け・浮動rect計算]
  G -->|現在本文を出す面| H[通常面のホスト]
  H <-->|現在のrenderer・本文の寿命| D
  G -->|実領域| T[同じTerminalPaneのResizeObserverとfit]
```

## コンポーネント / モジュール

| 責務 | 配置先と既存経路 |
| --- | --- |
| 作者指定と発行順 | `crates/display/src/{types,wire,model}.rs` と `crates/sodactl/src/pane_display.rs` で型・検査を共用する。Rustの管理購読は `runtime/displays/mod.rs` の現在indexと `delivery.rs` を使う。ペインCLIと通常拡張のSet成功を同じ `State::installed` に集める。 [調査 A1・A2](research.md#影響範囲と実装アンカー) |
| 設定と現在画面 | Vueのローカル `WorkspaceSession` がOriginの配置設定ストアを一つ持つ。新規の `web/src/display-layout-preferences.ts` が現行形式のcodec、上限、設定キー単位の読取・確定・消去、`storage`取込と失敗状態を持つ。設定UIのローカル欄と通常面のコントローラーはこの同じストアを使う。ローカルを離れると現画面の購読・下書きを廃止する。 [WorkspaceSession](../../../web/src/components/WorkspaceSession.vue#L359) [調査 F12・F13](research.md#判明した事実) |
| 配置の解決 | `PaneView` の `ordinaryFaces` の出力をペインの配置コントローラーに渡す。コントローラーは `display-pane-layout.ts` の純粋計算へ、作者指定と設定、明示選択、実測寸法、入力中の下書きを渡す。純粋計算が同側/コンパクト選択、実効位置と寸法、本文の可視性を返す。浮動も同じ入力と端末実領域で丸める。 [PaneView](../../../web/src/components/PaneView.vue#L21) [通常面の選別](../../../web/src/app-views.ts#L34) |
| 操作とフォーカス | 通常面のホスト・メニュー・トレイ・タブ・つまみ・浮動窓は、同じコントローラーへ現在の操作入口と操作意図を渡す。コントローラーが下書き・確定・取消と戻り先を所有する。スクリプトiframeへの入力資格、trustedイベントとpaneごとの冷却は既存の `DisplayFocus` が所有する。 [DisplaySurface](../../../web/src/components/DisplaySurface.vue) [DisplayFocus](../../../web/src/display-focus.ts#L20) |
| 本文と端末 | `DisplayClient` が一つのrendererを現在の購読・面・版へ登録する。通常面のホストは配置から本文を出す資格を受け取り、`DisplayFrame` はその資格でattachする。appの主面・明示ビューはこれまでのattach経路を使う。`TerminalPane` はpaneとrunを維持し、既存ResizeObserverの実測と現在runの入力検査を使う。 [DisplayClient](../../../web/src/display-client.ts#L155) [TerminalPane](../../../web/src/components/TerminalPane.vue#L144) |

## インターフェース / データモデル

- Rustでは通常面の初期位置を同じSet/List/購読metadataの任意値として渡す。Brokerの現在indexに `Target` と内部発行順を対にして保持する。成功したSetで新IDにだけ順序を割り当て、版更新で保持する。現在の版が閉鎖されたとき、同じロック内でindexと順序を取り除く。最大64個の現在面が順序の全件で、閉鎖済みのIDは保持しない。次の内部連番が上限に達したら、現在の順を保って上限64件を詰め直し、新IDを末尾に加える。Set失敗では発行順も変えず、Modelの成功後に順序決定だけが失敗する経路を作らない。購読の配列だけを発行順にし、既存の対象・版の送信フェンスとlistの名前順を保つ。公開IDはUUIDのまま扱う。 [State::installed / removed](../../../crates/server/src/runtime/displays/mod.rs#L72) [現行上限](../../../crates/display/src/limits.rs#L10)
- 設定キーは面 `[pane, ownerRun, kind, name]` と側 `[pane, ownerRun, side]`。Origin内のcurrentキーに保持し、設定読取時に表示IDと版を当て直す。操作・フォーカスの下書きは接続世代・購読・pane・表示ID/版・作者runと操作開始時の入口を持つ。つまみ操作は選択面も捕捉する。設定キーは作者runを照合して再作成を復元するために使う。操作を確定する資格は現在の対象から取得する。 [仕様のデータ構造](design.md#インターフェース--データ構造) [決定 D3](decisions.md#d3-配置の記憶を現在の作者runまでに限定する)
- 配置の入力は発行順の現在面、位置・開閉・側寸法とrectの有効値、側ごととペイン全体の明示選択、paneとセルの実測。出力は通常面ごとの実効枠と本文表示の可否、同側・コンパクトのタブ、トレイ、端末の領域。たたみ、同側の非選択、空間不足を識別できる形で返す。ワイドは側ごと、コンパクトは全方向と浮動を含むペイン全体から、開いている現在の明示選択を優先し、発行順で補う。コンパクトでの明示選択は該当する側とペイン全体を更新する。自動の選択・縮小・非表示は設定や明示選択に書き戻さない。 [仕様の通常操作](design.md#配置と通常操作)
- ワイドの対向面の寸法配分は一次照合した `fitAxis` の手順を用い、大きい側から縮小して同値は左・上から扱い、収まらなければ左・上を一時非表示にする。ドロップ候補の同距離は `dockZoneAt` の上・下・左・右の順を使う。浮動の初期幅は `defaultFloatRect` に沿って作者sizeと領域の6割の大きい方、高さは領域の6割とし、両方を実領域へ丸める。狭幅ではRustの420pxの縦並び経路を保つ。 [調査 F4〜F8](research.md#判明した事実)
- 通常面のホストのkeyは表示IDとし、同じレンダラーが継続する配置変更は安定したDOM内の位置だけを変える。本文の資格は現在購読・版と可視性の組に限定し、renderer instanceはenableのたびに新たに割り当てる。メタデータだけの面も設定・トレイと結果表示で扱える。appの主面・明示ビューをこの資格計算に含めない。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
  participant U as 表示操作・計測
  participant L as 通常面の配置コントローラーとホスト
  participant C as DisplayClient
  participant B as Brokerの既存購読
  alt 操作・計測
    U->>L: 現在対象を照合して確定、または再計算
  else 版交代・廃止などのmetadata更新
    B-->>C: 更新済みの現在metadata
    C->>L: 旧版の資格を失効させて再計算
  end
  opt 本文表示が終わった旧rendererがある
    L->>C: 通常面の旧本文資格を失効
    C->>C: 旧renderer操作停止・read取消
    opt 同じ購読・版でreadyを申請済み
      C->>B: 現在購読のclosedを先に処理
      B-->>C: 旧登録・配信を無効化
    end
  end
  opt 表示する現在面に新rendererが必要
    L->>C: 現在購読・版に新rendererをattach
    C->>B: 現在版の本文を取得
    C->>B: 旧closedの処理後に新ready
    B-->>C: 現在版の登録結果
    C->>C: 一致するrendererにだけ本文を反映
  end
```

- 最初の本文資格は設定・選別・配置の解決後に発行する。通常面が隠れたら描画の後始末を待たず旧資格を失効させる。表示資格を継続する位置・サイズだけの変更では、この解放と再取得を省く。rendererの遅いイベント、本文応答、ready、作者データは現在資格を再照合する。レイアウトから本文の取得枠を増やさない。 [本文の処理キュー](../../../web/src/display-client.ts#L190)
- 図の `closed` が必要なのは同じ購読・版でreadyを送信し得たとき。受理応答の `registered:false` は登録が既に無い場合も含む。版交代・面の廃止・購読失効はサーバーの現在性で旧登録を外す。同版の閉鎖確認が不明な場合は、現接続の購読を失効させて現在metadataから再解決するまで新readyを許さない。サーバーは以前の未送信配信を無効化し、既に送ったデータは順序付きの管理接続で新readyの反映より前に処理する。旧rendererの資格解放後はデータを捨て、送信済み配信の枠回収には既存のACKを使う。 [登録と配信キュー](../../../crates/server/src/runtime/displays/view.rs#L196) [登録API](../../../crates/server/src/runtime/displays/view_api.rs#L127)
- ドラフト開始で既存の現在性に結び付け、操作中のキーとポインターの送信先をコントローラーが保つ。確定直前に対象と選択の生存を同期的に再照合し、該当設定だけを書き、配置を再計算する。取消・捕捉喪失・版や購読の交代・modal開始ではドラフトを破棄する。焦点を持っていた操作の終了時は生存する元の入口を優先し、必要なときだけ同じpaneの見出し、トレイ、pane見出しへ戻す。端末へ焦点を明示的に戻す場合は、選択runと描画済み端末を再照合する。

## 設計判断

- 本文の存在をVueのDOMだけで判断すると、非選択のiframeが外れるまで旧入力が生きる。現在の本文資格を通知してからホストを切り替え、サーバーのgrant・隔離・冷却と既存の回収順を使う。端末の同一性は状態保持で再現する必要がないよう、配置と独立した同じTerminalPaneで保つ。
- ブラウザーの位置調整は利用者固有のため、同じ購読を持つ他画面へサーバー設定として配らない。作者runの識別子で復元し、ワークスペースを選び直しただけで捨てない。現在の遠隔画面では配置のストアも本文も結線せず、Linux WebViewでは共有Vueの配置と端末の操作を確認する。 [仕様の対象範囲](design.md#対象範囲)

## tasks への申し送り

1. **作者が指定して通常面を出す。** CLI・SDK共通契約、発行順の有界index、管理metadataの厳密な受け渡し。Rustの共有検査・所有・順序を独立点検する。
2. **四辺と帯を選び、たたんで配置を再利用する。** 設定codec・優先・狭幅、通常面の配置と基本操作、本文資格・端末寸法を一つの動く経路にする。保存、選択計算とrenderer回収を独立点検する。
3. **浮動とドラッグ・キーボード操作から端末へ戻る。** 既存の配置コントローラーにドラフト・確定・取消、浮動geometry、フォーカスを結線する。操作資格と端末入力の境界を独立点検する。
4. **配布入口で一連操作を検証する。** 実CLI/SDK・ChromiumとLinux GTK/Wry、隔離した実PTY・固定assets、所有と入力・本文寿命の負の対照を組み合わせる。利用文書も更新し、コミット済みの外部worktreeでの起動とcross・最終独立レビューへ渡す。 [実入口の調査](research.md#影響範囲と実装アンカー)
