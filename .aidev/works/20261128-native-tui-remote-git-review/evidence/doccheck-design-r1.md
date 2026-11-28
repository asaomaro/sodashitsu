CHECK: findings
FINDINGS: 2
- [must] AC-I5のスクロール入力とEsc後から復帰描画までの入力隔離を検証手順で観測できない。実PTYログの照合は閲覧中のキー・ブラケット貼付けと復帰後の識別キーだけを指定しており、スクロールと復帰途中に送った入力の照合が抜けている。 — 根拠: design.md:70、design.md:88 [conv:-]
- [should] Git要求が失敗したときのrun確認の有無が定まらない。HTTPの手順はPOST成功後に限ってPJ・runを照合し、振る舞いはGit要求の後にrunを確認すると記載する。AC3の後続照会で照会自体が失敗した場合に、旧表示を維持する条件が読み分かれる。 — 根拠: design.md:39、design.md:52、design.md:81 [conv:-]
