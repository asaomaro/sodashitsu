# 決定記録

## D1 — 許可された担当の起動・前面観測を一つの利用操作として進める

23種の対話起動、既存TUIグラフの候補、同じ担当の観測・命名・通常表示を同一workで対応する。APIやproviderごとにworkを細分化しない。初期要件の「全種で入力待ちを必ず確認」を、一次照合P11/P12の根拠に合わせ、種別の観測と証拠のある状態・確認不能に分けてから独立点検R1を行った。フック/会話報告3種と通常task5種の能力は増やさない。

## D2 — 既存の証拠・所有と配布形態を調査する

Typed kindが起動・process/画面・命名・graph・厳密decoderへ波及するためresearchを実施。rootが固定TSの実装と全追加manifest、Nativeの出力型、公式配布資料を直接照合した。Qwen30行と現行24行上限、Node/Python等のwrapper、TSの不一致idleとNativeの明示証拠の差を設計の前に明らかにした。担当が調査を再発明せず既存のrenderer・入力・保存・fixtureへ差分を載せる。

## D3 — Webグラフで新規ペインを追加する操作は次の一利用単位へ残す

固定TSのGraphAddFormは実在し、Native LocalGraphには相当操作がないことをrootが確認。T13.03.other-controlsの未受入へ対応させる。今回の対話起動23種と既存TUIフォームの更新後に、新規ペイン作成・起動・任意の監督線設定までをまとめたVueの独立した利用操作として継続する。欠落を「移植不要な新機能」として扱わず、単一APIごとのworkにも分けない。

## D4 — 既存の所有と依存の向きの中で設計する

protocolの閉じた種別と既存の対話起動・観測・命名・graph経路を揃える。PTYは既存の有限な証拠を返す境界を使い、高層protocolへ依存しない。新しい所有者・保存・IPC・新crateは作らず、既存の実spawn/入力受領と失効を維持できるため、別のarchitecture成果物は作らない。Qwenの同画面の追加行は既存のセル/列/バイト予算内に限り、入力欄captureの意味を維持する。これは方針の自律決定で、利用者判断を必要とする変更はない。

## D5 — Pi/Hermesの既知title書換えを設計前提に含める

design内部点検R1は指摘0だったが、rootが公式実装と短命の私有Node実験で、起動後にscript引数が消える場合を確認した（P18）。初期のscript前提を補正し、Pi/NodeとHermes/Pythonだけの有限なruntime・既定title・一致comm・同予算内EOFの組として推定する。後続非空引数や未確認末尾をtitle単独と誤認せず、scriptが残る形ではeval/moduleや後続任意文字列を根拠にしない。種類の推定は配布元の証明や通常grantの代替ではなく、新しい操作権限を与えない。全kindへ一般化するtitle判定・生argv公開・追加の追跡基盤は作らない。設計承認前の差分を独立再確認する。

## D6 — T1内の編集責任を分け、共通ABIを先に固定する

3タスクの分割を変えず、T1のprotocol/起動情報/観測型の担当と、server/CLI/TUIへの最小型伝播の担当を別のTerra mediumへ割り当てた。共有ABIはAgentKindのALL/parse/as_str/executable/label、graph KindのShell/Agentとagent/as_str、23件・重複拒否の候補型に固定してから下流へ渡した。ソースの所有パスは排他とし、全作者が編集を止めてからrootがfmt・型確認・限定試験を実行する。内部のCoreEngineからの通常型変換は旧wire/config/保存形式の互換層ではない。点検とcommitはT1全体で一回にまとめる。
