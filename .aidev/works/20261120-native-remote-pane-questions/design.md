# 設計 · SSH接続先のペイン質問

## 通る経路と既存実装

Bの実PTY内の `sodactl ask` を、Bの既存のローカルソケット・ペイン作者・質問Brokerで受ける。AでBを表示した通常ログインの画面は、現在の接続先スコープのWSからBのTerminalClient realmを使う。BのWSが、現在の質問Brokerへ画面を登録する。操作元Aに質問・回答の保存を加えない。フォーム入力のUIは現行の `QuestionScreen` と質問ダイアログを使う。TypeScript版の接続先を表示する画面と一覧のみの接続の区別を引き継ぐ。 [実装位置と参照元](research.md)

```mermaid
sequenceDiagram
    participant CLI as Bの実ペインのsodactl
    participant B as Bの質問Broker
    participant A as Aの接続先スコープ
    participant UI as Aのブラウザーで選んだBの画面
    UI->>A: question_subscribe
    A->>B: SSHの現行TerminalClient WS
    CLI->>B: pane.sockの現在ペインとフォーム
    B-->>A: questions_changedと現在のフォーム
    A-->>UI: 同じ接続先スコープの通知と本文
    UI->>A: 既存question_respondでID・runと回答
    A->>B: 同じTerminalClient WSで転送
    B-->>CLI: 最初の有効な確定結果
```

## 接続の許可と寿命

- `crates/machines/src/control.rs` と `web/src/machine-model.ts` の現行機能に `pane-questions-v1` を加える。選択した接続先でこの機能がある場合にBを表示する `WorkspaceSession` が既存の質問画面を使う。一覧・summaryは画面の登録を持たない。接続先を切り替えた際の既存のセッション再生成と、WSの接続・切断に合わせる。
- BのWSが `QuestionSubscribe` を受けると、通常のlocal、またはBで現在有効なTerminalClient actorとそのactorの実接続資格の組だけを受理する。既存のprivate bridgeで発行した型を使い、ブラウザー要求からrole・A/BのID・actorを受けない。他のbridge上のメソッドの拒否を保つ。登録は既存Brokerで数える。CLIの新規受付で正規の接続資格と現在のattachを調べ、最後の画面が閉じた後は非同期の登録回収を待たず `no_screen` を返す。
- B以外からの回答を名前で移し替えない。Bの公開済み質問 `id` と元PTYの `run_id`、同じBrokerの画面と接続を照合する。通常の既存DTOを使う。Bのactorが閉じたら、そのattachで作った画面を失効させる。resume後に論理realmの認証データが等しくても、旧actorと旧WSは復帰しない。Aでスコープが変わった画面は旧購読をリセットする。
- Bの `Bridge::Actor` のattachの確認を短い同期処理に保持できる形にする。回線の読み書き待ち、通知、フォームのデコードはガードの外で行う。実効果直前に、質問状態と元run、接続のactor、現行の `ConnectionGrant` とAuthを照合する。作用の同期区間は質問状態→attach→ClientsとAuth→元runとする。元runや認証を確かめた後に別領域へ再入しない。公開と受け付け済みの回答自体は、後から切断されても再実行しない。

- Aの往路と復路は選択したScopeのpinを使い、ログイン所有者、設定世代、Bの実行instance、actorのattachと物理接続を束ねる。往路の有界muxの物理書込みを既存 `SendFence::physical_write` と `Pin::with_held_scope` での再照合に置く。復路はブラウザーへの同期transport受付で `Pin::with_held_connection` を使い、締切と切断を待つ間にガードを保持しない。選択を切り替えて破棄したAのpinやログアウト後の資格から新しく送信しない。Bがすでに確定した回答は切断後にも有効とする。

## 制限と表示

- Aの対象ブラウザーWSとBの現在TerminalClient WSでは、RPC全体を現行の `questions::RESPOND_BYTES`（回答48KiBと256バイトの包み）までに制限する。Aの中継は16KiBを超えたメッセージを有界の既存JSON解析で識別し、厳密な `question_respond` にだけ追加枠を認める。Bはメソッド別の上限に加え、回答オブジェクトそのものを48KiBに制限する。16KiBの端末入力、他WSメソッドの個別の上限、レートとCSPは維持する。AのBから受ける既存状態データの上限は維持する。フォーム・各欄・回答全体の検証、最初の有効な結果、期限、CLI切断、元run終了はBの既存実装を使う。
- 表示と入力の割り付けは既存ダイアログに従う。ブラウザーが通常の端末画面で有効なときに質問を提示し、別のモーダルの操作中は既存の保留表示を使う。操作・取消・閉じる・キーボード・フォーカス復帰は現在のローカル質問と同じ。フォームの送信操作は端末の入力経路を通さない。
- 画面の再接続では現在の一覧を再取得する。回答のローカルキャッシュや自動再送は作らない。元の質問が期限内で保留中なら、現在のBの画面から答えられる。先に確定した結果がCLIへ送られた後に画面側の応答が失われても、同じ質問の確定を繰り返さない。

## 検証

- AC1. 実OpenSSHのA/Bと二つのブラウザー表示、summaryの有界接続を使う。Bの実CLIには通常ログインの情報を入れない。ブラウザーが受信したフォーム、DOM、送信した応答、CLIの値を照合し、Aの固有の質問はAにだけ出ることを確認する。2欄に各5,000文字の回答を通し、上限超過は送れないか拒否され、保留中の質問に現在の画面から有効な値で答えられる。追加枠で大きな端末入力または他のメソッドを送って拒否し、実端末へ入力バイトが届かないことを確認する。
- AC2. 未確定時のA/B切替とSSH切断、旧actor・旧run・未知の質問ID、切断後の通常ログイン失効を確認する。新しい接続で保留中の質問を読み、同じCLIの結果を1回確認する。確定応答だけを落とす試験ではCLIの結果を維持し、次の画面から同じIDを再確定できない。
- AC3. Bの表示を選ぶ前に一覧だけの接続で `no_screen` を観測する。最後のB画面のみを切断・失効した直後も、登録の非同期回収を待たない入口で `no_screen` を確認する。元run終端、CLIだけの切断、期限、取消で保留表示が消えることと、受け取れる場合のCLIの理由を確かめる。Aの通常質問、Bの端末表示と入力も確認する。
